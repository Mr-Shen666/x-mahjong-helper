use super::{strip_aka, HelperSession};
use crate::game_state::score::WaitRules;
use serde::{Deserialize, Serialize};

/// Serialized AI action recommendation shown in the Android HUD.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct BotCandidateUi {
    /// Action type: "dahai", "reach", "pon", "chi", "daiminkan", "ankan", "kakan", "hora", "kyushu", "pass"
    pub action: String,
    /// Primary tile (mjai string like "5mr", "3p", "E"), if applicable.
    pub tile: Option<String>,
    /// Consumed tiles for calls (pon/chi/kan).
    pub consumed: Vec<String>,
    /// Softmax weight in 0.0..=100.0.
    pub prob_pct: f32,
    /// Whether this discard is tsumogiri (for dahai / reach).
    pub tsumogiri: bool,
    /// Secondary popup index for multi-option Chi/Pon/Ankan/Kakan (0-based), if >1 options exist.
    pub call_option_idx: Option<usize>,
    /// Total secondary popup options for Chi/Pon/Ankan/Kakan.
    pub call_option_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct WaitUi {
    pub tile: String,
    pub left: u8,
    pub ron_points: Option<u32>,
    pub tsumo_points: Option<u32>,
}

/// Complete HUD snapshot returned to Android Kotlin as JSON.
#[derive(Debug, Clone, Serialize)]
pub struct HudPayload {
    pub in_game: bool,
    pub game_ended: bool,
    pub match_pending: bool,
    pub match_queuing: bool,
    pub decision_seq: u64,
    pub lobby_ws_id: Option<u32>,
    pub status: String,
    pub frames_seen: u64,
    pub events_seen: u64,
    pub our_seat: Option<u8>,
    pub bakaze: String,
    pub kyoku: u8,
    pub honba: u8,
    pub kyotaku: u32,
    pub turn_count: u32,
    pub dora_markers: Vec<String>,
    pub hand_tiles: Vec<String>,
    pub drawn_tile: Option<String>,
    pub available_ops: Vec<String>,
    pub our_score: Option<i32>,
    pub shanten: Option<i8>,
    pub is_furiten: bool,
    pub waits: Vec<WaitUi>,
    pub bot_ready: bool,
    pub bot_forced: bool,
    pub model_name: String,
    pub bot_candidates: Vec<BotCandidateUi>,
}

impl HelperSession {
    pub fn hud_payload(&self) -> HudPayload {
        let snap = self.last_snapshot.as_ref();

        let (
            in_game,
            our_seat,
            bakaze,
            kyoku,
            honba,
            kyotaku,
            turn_count,
            dora_markers,
            our_score,
            hand_tiles,
            drawn_tile,
        ) = match snap {
            Some(s) => {
                let our_player = s
                    .our_seat
                    .and_then(|seat| s.players.get(seat as usize));
                let score = our_player.map(|p| p.score);
                // In Mahjong Soul, the dealer's initial 14-tile deal is sorted all together
                // in slots 0..13 with NO separated drawn-tile gap (TSUMO_SPACE).
                let is_dealer_opening = s.our_seat == Some(s.oya)
                    && our_player.is_some_and(|p| p.tehai.len() == 14)
                    && s.players
                        .iter()
                        .all(|p| p.river.is_empty() && p.melds.is_empty());
                let drawn = if is_dealer_opening {
                    None
                } else {
                    our_player.and_then(|p| p.drawn_tile.clone())
                };
                let mut hand = our_player.map(|p| p.tehai.clone()).unwrap_or_default();
                if let Some(ref d) = drawn {
                    if hand.len() % 3 == 2 {
                        if let Some(pos) = hand.iter().rposition(|t| t == d) {
                            hand.remove(pos);
                        }
                    }
                }
                hand.sort_by_key(|t| majsoul_tile_sort_key(t));
                (
                    !s.is_done && !self.game_ended && s.num_players == 4,
                    s.our_seat,
                    s.bakaze.clone(),
                    s.kyoku,
                    s.honba,
                    s.kyotaku,
                    s.turn_count,
                    s.dora_markers.clone(),
                    score,
                    hand,
                    drawn,
                )
            }
            None => (
                false,
                None,
                "E".into(),
                1,
                0,
                0,
                0,
                Vec::new(),
                None,
                Vec::new(),
                None,
            ),
        };

        let available_ops = if !self.wire_ops.is_empty() {
            let mut ops: Vec<String> = self.wire_ops.iter().map(|w| w.op_name.clone()).collect();
            if !ops.is_empty() && !ops.iter().any(|o| o == "pass") {
                ops.push("pass".into());
            }
            ops
        } else {
            self.hud_rules
                .as_ref()
                .map(|m| m.available_ops())
                .unwrap_or_default()
        };

        let (is_furiten, waits) = if in_game {
            self.compute_tenpai_waits(snap, our_seat, drawn_tile.as_deref())
        } else {
            (false, Vec::new())
        };

        let shanten = if !waits.is_empty() {
            Some(self.last_shanten.unwrap_or(0).min(0))
        } else {
            self.last_shanten
        };

        HudPayload {
            in_game,
            game_ended: self.game_ended,
            match_pending: self.pending_match.is_some(),
            match_queuing: self.match_queuing,
            decision_seq: self.prism.sequence,
            lobby_ws_id: self.lobby_ws_id,
            status: self.status.clone(),
            frames_seen: self.frames_seen,
            events_seen: self.events_seen,
            our_seat,
            bakaze,
            kyoku,
            honba,
            kyotaku,
            turn_count,
            dora_markers,
            hand_tiles,
            drawn_tile,
            available_ops,
            our_score,
            shanten,
            is_furiten,
            waits,
            bot_ready: self.prism.ready && self.hud_rules.is_some(),
            bot_forced: self.prism.forced,
            model_name: "Epsilon-Prism v760".to_string(),
            bot_candidates: self.prism.candidates.clone(),
        }
    }

    pub fn hud_json(&self) -> String {
        serde_json::to_string(&self.hud_payload()).unwrap_or_else(|_| "{}".to_string())
    }

    fn compute_tenpai_waits(
        &self,
        snap: Option<&crate::game_state::snapshot::GameStateSnapshot>,
        our_seat: Option<u8>,
        drawn_tile: Option<&str>,
    ) -> (bool, Vec<WaitUi>) {
        let (Some(s), Some(seat)) = (snap, our_seat) else {
            return (false, Vec::new());
        };
        let Some(our_player) = s.players.get(seat as usize) else {
            return (false, Vec::new());
        };

        let tehai = &our_player.tehai;
        let mut preview_discard = None;
        let mut rules = WaitRules {
            riichi: our_player.riichi_declared || our_player.riichi_stage,
            double_riichi: our_player.double_riichi,
            ippatsu: tehai.len() % 3 == 1
                && self
                    .tracker
                    .state()
                    .is_some_and(|st| st.players[seat as usize].ippatsu_cycle),
            offered: self.offered_win.clone(),
        };
        let mut hand = std::borrow::Cow::Borrowed(tehai.as_slice());
        if tehai.len() % 3 == 2 {
            let top = self.prism.candidates.first();
            if !rules.riichi {
                if let Some(c) = top.filter(|c| matches!(c.action.as_str(), "reach" | "dahai")) {
                    preview_discard = c.tile.as_deref();
                    rules.riichi = c.action == "reach";
                    rules.double_riichi = rules.riichi
                        && our_player.river.is_empty()
                        && s.players.iter().all(|p| p.melds.is_empty());
                    rules.offered = None;
                }
            }
            if let Some(d) = preview_discard
                .or(drawn_tile)
                .or(our_player.drawn_tile.as_deref())
            {
                hand = std::borrow::Cow::Owned(remove_one_tile(tehai, d));
            }
        }
        let raw_waits = self.wait_cache.borrow_mut().evaluate(s, seat, &hand, rules);
        if raw_waits.is_empty() {
            return (false, Vec::new());
        }

        let river_furiten = raw_waits.iter().any(|w| {
            let w_norm = strip_aka(&w.tile);
            our_player
                .river
                .iter()
                .any(|d| strip_aka(&d.tile) == w_norm)
                || preview_discard.is_some_and(|pd| strip_aka(pd) == w_norm)
        });
        let rules_furiten = (tehai.len() % 3 == 1 || our_player.riichi_declared)
            && self.hud_rules.as_ref().is_some_and(|m| m.is_furiten());

        let waits = raw_waits
            .into_iter()
            .map(|w| WaitUi {
                tile: w.tile,
                left: w.left,
                ron_points: w.ron_points,
                tsumo_points: w.tsumo_points,
            })
            .collect();

        (river_furiten || rules_furiten, waits)
    }
}

fn remove_one_tile(tehai: &[String], target: &str) -> Vec<String> {
    let mut out = tehai.to_vec();
    if let Some(pos) = out.iter().rposition(|t| t == target) {
        out.remove(pos);
    } else if let Some(pos) = out.iter().rposition(|t| strip_aka(t) == strip_aka(target)) {
        out.remove(pos);
    }
    out
}

/// Sort key matching Mahjong Soul's exact hand tile display order:
/// 1m..4m, 5mr, 5m, 6m..9m, 1p..4p, 5pr, 5p, 6p..9p, 1s..4s, 5sr, 5s, 6s..9s, E, S, W, N, P, F, C.
fn majsoul_tile_sort_key(tile: &str) -> u16 {
    let is_red = tile.ends_with('r');
    let base = if is_red { &tile[..tile.len() - 1] } else { tile };
    let idx: u16 = match base {
        "E" => 27,
        "S" => 28,
        "W" => 29,
        "N" => 30,
        "P" => 31,
        "F" => 32,
        "C" => 33,
        s if s.len() == 2 => {
            let b = s.as_bytes();
            let num = (b[0].saturating_sub(b'1')) as u16;
            let suit_base = match b[1] {
                b'm' => 0,
                b'p' => 9,
                b's' => 18,
                _ => 40,
            };
            suit_base + num
        }
        _ => 99,
    };
    // Red 5 sits right before normal 5 in Majsoul hand sorting
    idx * 2 + if is_red { 0 } else { 1 }
}
