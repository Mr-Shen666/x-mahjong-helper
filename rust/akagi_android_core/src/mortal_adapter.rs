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
/// producing exact `(1012, 34)` float32 observations and decoding the 47-float `(V, A[46])`
/// ONNX output of `style_reach_high.pth` back into ranked `BotCandidateUi` recommendations.
pub struct MortalAdapter {
    state: PlayerState,
    seat: u8,
    pending_obs: Option<Vec<f32>>,
    last_mask: [bool; ACTION_SPACE],
}

impl MortalAdapter {
    pub fn new(seat: u8) -> Self {
        mortal_obs::ensure_tables_init();
        Self {
            state: PlayerState::new(seat),
            seat,
            pending_obs: None,
            last_mask: [false; ACTION_SPACE],
        }
    }

    pub fn seat(&self) -> u8 {
        self.seat
    }

    /// Feed an Akagi `MjaiEvent` into Mortal's `PlayerState`.
    /// Returns `true` if Mortal has a new decision point ready for ONNX inference.
    pub fn feed(&mut self, ev: &MjaiEvent) -> bool {
        let Some(mortal_ev) = convert_to_mortal_event(ev) else {
            return false;
        };

        match self.state.update(&mortal_ev) {
            Ok(cans) => {
                if cans.can_act() {
                    let (obs, mask) = self.state.encode_obs(4, false);
                    let mut mask_arr = [false; ACTION_SPACE];
                    for (i, &b) in mask.iter().take(ACTION_SPACE).enumerate() {
                        mask_arr[i] = b;
                    }
                    let obs_flat = obs
                        .as_slice()
                        .map(|s| s.to_vec())
                        .unwrap_or_else(|| obs.iter().copied().collect());
                    self.pending_obs = Some(obs_flat);
                    self.last_mask = mask_arr;
                    true
                } else {
                    self.pending_obs = None;
                    false
                }
            }
            Err(e) => {
                debug!("mortal PlayerState::update skipped event: {e:#}");
                false
            }
        }
    }

    pub fn has_pending_obs(&self) -> bool {
        self.pending_obs.is_some()
    }

    pub fn take_pending_obs(&mut self) -> Option<Vec<f32>> {
        self.pending_obs.take()
    }

    /// Returns the Majsoul action button names currently offered to our seat.
    /// In Majsoul, whenever ANY action button (including own-turn Riichi / Zimo / Kan / Kyushu)
    /// is shown, the rightmost slot `ACTIONS[0]` is ALWAYS the "跳过" (Pass) button.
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
    pub fn decode_va(&self, va: &[f32]) -> (Vec<BotCandidateUi>, bool) {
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

    /// Pick the best legal tile to discard when declaring Riichi, using Mortal's
    /// advantage logits `a[0..37]` filtered to legal tenpai-producing discards.
    fn pick_riichi_discard(&self, a: &[f32]) -> (Option<String>, bool) {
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
                }
            }
            37 => {
                let (reach_tile, tsumogiri) = self.pick_riichi_discard(a);
                BotCandidateUi {
                    action: "reach".into(),
                    tile: reach_tile,
                    consumed: Vec::new(),
                    prob_pct,
                    tsumogiri,
                }
            }
            38..=40 => BotCandidateUi {
                action: "chi".into(),
                tile: last_tile,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
            },
            41 => BotCandidateUi {
                action: "pon".into(),
                tile: last_tile,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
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
                    tile: kan_tile,
                    consumed: Vec::new(),
                    prob_pct,
                    tsumogiri: false,
                }
            }
            43 => BotCandidateUi {
                action: "hora".into(),
                tile: None,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
            },
            44 => BotCandidateUi {
                action: "kyushu".into(),
                tile: None,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
            },
            _ => BotCandidateUi {
                action: "pass".into(),
                tile: None,
                consumed: Vec::new(),
                prob_pct,
                tsumogiri: false,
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
