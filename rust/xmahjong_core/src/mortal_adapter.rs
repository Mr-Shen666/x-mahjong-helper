use crate::schema::MjaiEvent;
use crate::session::BotCandidateUi;
use mortal_obs::consts::ACTION_SPACE;
use mortal_obs::mjai::Event as MortalEvent;
use mortal_obs::state::PlayerState;
use mortal_obs::tile::Tile;
use tracing::debug;

/// Softmax temperature over Mortal Q-values for HUD display percentages.
const DISPLAY_TEMP: f32 = 0.10;

/// Maintains a pure-Rust Mortal v4 `PlayerState` (from `libriichi`) for 4-player games,
/// producing exact `(1012, 34)` float32 observations, decoding the 47-float `(V, A[46])`
/// ONNX output of `model_v4_20240308_best_min.pth` (Mortal v4), and supporting true 2-pass Mortal inference
/// for optimal Riichi discard selection when multiple tenpai discards exist.
pub struct MortalAdapter {
    state: PlayerState,
    seat: u8,
    pending_decision: bool,
    last_mask: [bool; ACTION_SPACE],
    pending_reach_obs: Option<(Vec<f32>, [bool; ACTION_SPACE])>,
}

impl MortalAdapter {
    pub fn new(seat: u8) -> Self {
        mortal_obs::ensure_tables_init();
        Self {
            state: PlayerState::new(seat),
            seat,
            pending_decision: false,
            last_mask: [false; ACTION_SPACE],
            pending_reach_obs: None,
        }
    }

    pub fn seat(&self) -> u8 {
        self.seat
    }

    /// Feed an Akagi `MjaiEvent` into Mortal's `PlayerState`.
    /// Returns true when Mortal has a new decision for this seat.
    pub fn feed(&mut self, ev: &MjaiEvent) -> bool {
        let Some(mortal_ev) = convert_to_mortal_event(ev) else {
            return false;
        };

        self.pending_reach_obs = None;

        self.pending_decision = match self.state.update(&mortal_ev) {
            Ok(cans) => cans.can_act(),
            Err(e) => {
                debug!("mortal PlayerState::update skipped event: {e:#}");
                false
            }
        };
        if self.pending_decision {
            self.last_mask = self.state.action_mask(false);
        }
        self.pending_decision
    }

    /// Resolve the surviving decision after all events in the frame have been applied.
    pub fn take_forced_candidate(&mut self) -> Option<BotCandidateUi> {
        if !self.pending_decision {
            return None;
        }
        let mut allowed = self.last_mask.iter().enumerate().filter(|(_, ok)| **ok);
        let (idx, _) = allowed.next()?;
        // Reach includes a discard choice, which may need a second inference.
        if allowed.next().is_some() || idx == 37 {
            return None;
        }
        self.pending_decision = false;
        Some(self.action_idx_to_ui(idx, 100.0, &[]))
    }

    pub fn has_pending_obs(&self) -> bool {
        self.pending_decision
    }

    pub fn take_pending_obs(&mut self) -> Option<Vec<f32>> {
        if !std::mem::take(&mut self.pending_decision) {
            return None;
        }
        // Simple2DArray builds the observation in a contiguous row-major Vec.
        Some(
            self.state
                .encode_features(4, false)
                .into_raw_vec_and_offset()
                .0,
        )
    }

    pub fn has_pending_reach_obs(&self) -> bool {
        self.pending_reach_obs.is_some()
    }

    pub fn take_pending_reach_obs(&mut self) -> Option<Vec<f32>> {
        self.pending_reach_obs.as_ref().map(|(obs, _)| obs.clone())
    }

    pub fn can_win(&self, tsumo: bool) -> bool {
        let cans = self.state.last_cans();
        if tsumo {
            cans.can_tsumo_agari
        } else {
            cans.can_ron_agari
        }
    }

    pub fn is_furiten(&self) -> bool {
        self.state.at_furiten()
    }

    /// Returns the Majsoul action button names currently offered to our seat.
    /// In Majsoul, whenever ANY action button is shown, slot 0 is always "pass".
    pub fn available_ops(&self) -> Vec<String> {
        let c = self.state.last_cans();
        let mut ops = Vec::new();
        if c.can_chi() {
            ops.push("chi".into());
        }
        if c.can_pon {
            ops.push("pon".into());
        }
        if c.can_ankan {
            ops.push("ankan".into());
        }
        if c.can_daiminkan {
            ops.push("daiminkan".into());
        }
        if c.can_kakan {
            ops.push("kakan".into());
        }
        if c.can_riichi {
            ops.push("reach".into());
        }
        if c.can_tsumo_agari {
            ops.push("zimo".into());
        }
        if c.can_ron_agari {
            ops.push("ron".into());
        }
        if c.can_ryukyoku {
            ops.push("kyushu".into());
        }
        if !ops.is_empty() || c.can_pass() {
            ops.push("pass".into());
        }
        ops
    }

    /// Decode Mortal v4 ONNX output (`va`: 47 floats = `[V, A_0..A_45]`) using the
    /// legal action mask from the latest decision point, returning top-3 candidates.
    /// If the top recommendation is `Reach` and multiple legal tenpai discards exist,
    /// prepares a second-pass `pending_reach_obs` so Kotlin can run exact Mortal v4
    /// post-Reach discard inference.
    pub fn decode_va(&mut self, va: &[f32]) -> (Vec<BotCandidateUi>, bool) {
        self.pending_reach_obs = None;
        if va.len() < 1 + ACTION_SPACE {
            return (Vec::new(), false);
        }
        let v = va[0];
        let a = &va[1..1 + ACTION_SPACE];

        let mut legal_indices = Vec::new();
        let mut a_sum = 0.0_f32;
        for (i, &allowed) in self.last_mask.iter().enumerate() {
            if allowed {
                legal_indices.push(i);
                a_sum += a[i];
            }
        }

        if legal_indices.is_empty() {
            return (Vec::new(), false);
        }

        let forced = legal_indices.len() == 1;
        let a_mean = a_sum / (legal_indices.len() as f32);

        let mut scored: Vec<(usize, f32)> = legal_indices
            .iter()
            .map(|&i| (i, v + a[i] - a_mean))
            .collect();
        scored.sort_by(|x, y| y.1.total_cmp(&x.1));

        // If #1 choice is Reach (37) and >= 2 tenpai discards exist, queue exact 2nd-pass obs
        if scored[0].0 == 37 && self.state.last_cans().can_discard {
            let mut tenpai_cands = self.state.discard_candidates_with_unconditional_tenpai_aka();
            if !tenpai_cands.iter().any(|&ok| ok) {
                tenpai_cands = self.state.discard_candidates_aka();
            }
            if tenpai_cands.iter().filter(|&&ok| ok).count() >= 2 {
                let mut reach_state = self.state.clone();
                if reach_state
                    .update(&MortalEvent::Reach { actor: self.seat })
                    .is_ok()
                {
                    let (obs, mask) = reach_state.encode_obs(4, false);
                    let mut mask_arr = [false; ACTION_SPACE];
                    for (i, &b) in mask.iter().take(ACTION_SPACE).enumerate() {
                        mask_arr[i] = b;
                    }
                    let obs_flat = obs
                        .as_slice()
                        .map(|s| s.to_vec())
                        .unwrap_or_else(|| obs.iter().copied().collect());
                    self.pending_reach_obs = Some((obs_flat, mask_arr));
                }
            }
        }

        // Softmax over legal Q-values for clean HUD probability bars
        let max_q = scored[0].1;
        let exps: Vec<f32> = scored
            .iter()
            .map(|(_, q)| ((q - max_q) / DISPLAY_TEMP).exp())
            .collect();
        let sum_exp: f32 = exps.iter().sum::<f32>().max(1e-6);

        let candidates = scored
            .iter()
            .zip(exps.iter())
            .take(3)
            .map(|(&(idx, _), &e)| {
                let prob_pct = ((e / sum_exp) * 100.0).clamp(0.0, 100.0);
                self.action_idx_to_ui(idx, prob_pct, a)
            })
            .collect();

        (candidates, forced)
    }

    /// Decode the second-pass post-Reach ONNX output (`va`: 47 floats) to select the
    /// exact Mortal v4 Riichi declaration discard tile.
    pub fn decode_reach_va(&mut self, va: &[f32]) -> Option<(String, bool)> {
        let (_, reach_mask) = self.pending_reach_obs.take()?;
        if va.len() < 1 + ACTION_SPACE {
            return None;
        }
        let a = &va[1..1 + ACTION_SPACE];
        let best_idx = (0..=36)
            .filter(|&i| reach_mask[i])
            .max_by(|&i, &j| a[i].total_cmp(&a[j]))?;
        let tile = Tile::try_from(best_idx).ok()?.to_string();
        let tsumogiri = self
            .state
            .last_self_tsumo()
            .is_some_and(|t| t.as_usize() == best_idx);
        Some((tile, tsumogiri))
    }

    /// Fallback single-pass Riichi discard selector (used when only 1 tenpai discard exists
    /// or before 2nd-pass inference completes).
    fn pick_riichi_discard_fallback(&self, a: &[f32]) -> (Option<String>, bool) {
        if !self.state.last_cans().can_discard {
            return (None, false);
        }
        let mut cands = self.state.discard_candidates_with_unconditional_tenpai_aka();
        if !cands.iter().any(|&ok| ok) {
            cands = self.state.discard_candidates_aka();
        }
        let best_idx = cands
            .iter()
            .enumerate()
            .filter(|&(_, &ok)| ok)
            .max_by(|&(i, _), &(j, _)| a[i].total_cmp(&a[j]))
            .map(|(i, _)| i);
        let Some(idx) = best_idx else {
            return (None, false);
        };
        let tile = Tile::try_from(idx).ok().map(|t| t.to_string());
        let tsumogiri = self
            .state
            .last_self_tsumo()
            .is_some_and(|t| t.as_usize() == idx);
        (tile, tsumogiri)
    }

    /// Compute the exact 2 tiles consumed from our hand for Chi (Low=38, Mid=39, High=40),
    /// preferring red-5 when held (matching Mortal's exact behavior).
    fn chi_consumed(&self, idx: usize) -> Vec<String> {
        let Some(pai) = self.state.last_kawa_tile() else {
            return Vec::new();
        };
        let base = pai.deaka().as_usize();
        if base >= 27 {
            return Vec::new();
        }
        let suit_offset = (base / 9) * 9;
        let num = base % 9; // 0..8 representing 1..9
        let pair_nums: Option<(usize, usize)> = match idx {
            38 if num + 2 <= 8 => Some((num + 1, num + 2)), // ChiLow
            39 if num >= 1 && num + 1 <= 8 => Some((num - 1, num + 1)), // ChiMid
            40 if num >= 2 => Some((num - 2, num - 1)),     // ChiHigh
            _ => None,
        };
        let Some((n1, n2)) = pair_nums else {
            return Vec::new();
        };
        let akas = self.state.akas_in_hand();
        let suit_idx = base / 9;
        let fmt_tile = |n: usize| -> String {
            let tid = suit_offset + n;
            if n == 4 && akas[suit_idx] {
                let red_tid = 34 + suit_idx;
                Tile::try_from(red_tid)
                    .map(|t| t.to_string())
                    .unwrap_or_default()
            } else {
                Tile::try_from(tid)
                    .map(|t| t.to_string())
                    .unwrap_or_default()
            }
        };
        vec![fmt_tile(n1), fmt_tile(n2)]
    }

    /// Compute the exact 2 tiles consumed from our hand for Pon (41), preferring red-5.
    fn pon_consumed(&self) -> Vec<String> {
        let Some(pai) = self.state.last_kawa_tile() else {
            return Vec::new();
        };
        let base = pai.deaka().as_usize();
        let normal = Tile::try_from(base)
            .map(|t| t.to_string())
            .unwrap_or_default();
        if base < 27 && base % 9 == 4 {
            let suit_idx = base / 9;
            if self.state.akas_in_hand()[suit_idx] {
                let red = Tile::try_from(34 + suit_idx)
                    .map(|t| t.to_string())
                    .unwrap_or_else(|_| normal.clone());
                return vec![red, normal];
            }
        }
        vec![normal.clone(), normal]
    }

    fn action_idx_to_ui(&self, idx: usize, prob_pct: f32, a: &[f32]) -> BotCandidateUi {
        let last_tile = self.state.last_kawa_tile().map(|t| t.to_string());
        match idx {
            0..=36 => {
                let tile = Tile::try_from(idx)
                    .map(|t| t.to_string())
                    .unwrap_or_else(|_| idx.to_string());
                let tsumogiri = self
                    .state
                    .last_self_tsumo()
                    .is_some_and(|t| t.as_usize() == idx);
                BotCandidateUi {
                    action: "dahai".into(),
                    tile: Some(tile),
                    consumed: Vec::new(),
                    prob_pct,
                    tsumogiri,
                    call_option_idx: None,
                    call_option_count: 0,
                }
            }
            37 => {
                let (reach_tile, tsumogiri) = self.pick_riichi_discard_fallback(a);
                BotCandidateUi {
                    action: "reach".into(),
                    tile: reach_tile,
                    consumed: Vec::new(),
                    prob_pct,
                    tsumogiri,
                    call_option_idx: None,
                    call_option_count: 0,
                }
            }
            38..=40 => BotCandidateUi {
                action: "chi".into(),
                tile: last_tile,
                consumed: self.chi_consumed(idx),
                prob_pct,
                tsumogiri: false,
                call_option_idx: None,
                call_option_count: 0,
            },
            41 => BotCandidateUi {
                action: "pon".into(),
                tile: last_tile,
                consumed: self.pon_consumed(),
                prob_pct,
                tsumogiri: false,
                call_option_idx: None,
                call_option_count: 0,
            },
            42 => {
                let cans = self.state.last_cans();
                let act = if cans.can_ankan {
                    "ankan"
                } else if cans.can_kakan {
                    "kakan"
                } else {
                    "daiminkan"
                };
                let kan_tile = if cans.can_ankan {
                    self.state
                        .ankan_candidates()
                        .first()
                        .map(|t| t.to_string())
                } else if cans.can_kakan {
                    self.state
                        .kakan_candidates()
                        .first()
                        .map(|t| t.to_string())
                } else {
                    last_tile
                };
                BotCandidateUi {
                    action: act.into(),
                    tile: kan_tile.clone(),
                    consumed: kan_tile.into_iter().collect(),
                    prob_pct,
                    tsumogiri: false,
                    call_option_idx: None,
                    call_option_count: 0,
                }
            }
            43 => {
                let win_tile = if self.state.last_cans().can_tsumo_agari {
                    self.state.last_self_tsumo().map(|t| t.to_string())
                } else {
                    last_tile
                };
                BotCandidateUi {
                    action: "hora".into(),
                    tile: win_tile,
                    consumed: Vec::new(),
                    prob_pct,
                    tsumogiri: false,
                    call_option_idx: None,
                    call_option_count: 0,
                }
            }
            44 => BotCandidateUi {
                action: "kyushu".into(),
                tile: None,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
                call_option_idx: None,
                call_option_count: 0,
            },
            _ => BotCandidateUi {
                action: "pass".into(),
                tile: None,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
                call_option_idx: None,
                call_option_count: 0,
            },
        }
    }
}

fn convert_to_mortal_event(ev: &MjaiEvent) -> Option<MortalEvent> {
    match ev {
        MjaiEvent::None => return None,
        MjaiEvent::EndKyoku => return Some(MortalEvent::EndKyoku),
        MjaiEvent::EndGame { .. } => return Some(MortalEvent::EndGame),
        MjaiEvent::StartGame { names, .. } => {
            let mut arr: [String; 4] = Default::default();
            for (i, n) in names.iter().take(4).enumerate() {
                arr[i] = n.clone();
            }
            return Some(MortalEvent::StartGame {
                names: arr,
                seed: None,
            });
        }
        _ => {}
    }
    let val = serde_json::to_value(ev).ok()?;
    serde_json::from_value::<MortalEvent>(val).ok()
}
