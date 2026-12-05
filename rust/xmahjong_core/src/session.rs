use crate::analysis::{shanten::shanten_from_counts, snapshot_adapter::hand_from_tehai};
use crate::autoplay::budget::{self, SharedTimeBudget};
use crate::bridge::{majsoul::parser as ms_parser, Bridge, Direction, MajsoulBridge};
use crate::config::Platform;
use crate::game_state::{
    convert,
    score::{OfferedWin, WaitRules, WaitScoreCache},
    snapshot::GameStateSnapshot,
    tracker::GameTracker,
};
use crate::mortal_adapter::{MortalAdapter, SecondPassUpdate};
use crate::schema::MjaiEvent;
use native_bot::engine::{BotAction, Engine};
use serde::Serialize;
use std::collections::HashMap;
use tracing::{debug, info, warn};

/// Serialized AI action recommendation shown in the Android HUD.
#[derive(Debug, Clone, Serialize)]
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

#[derive(Debug, Clone)]
struct WireOp {
    op_name: String,
    combinations: Vec<Vec<String>>,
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
    pub decision_seq: u64,
    pub lobby_ws_id: Option<u32>,
    pub budget_ms: Option<u32>,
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

pub struct HelperSession {
    /// Independent protocol bridge per WebSocket flow id (prevents Lobby WS and Game WS
    /// message ids from colliding in MajsoulBridge).
    bridges: HashMap<u32, Box<dyn Bridge>>,
    tracker: GameTracker,
    bot: Option<Engine>,
    mortal: Option<MortalAdapter>,
    mortal_enabled: bool,
    model_name: String,
    last_snapshot: Option<GameStateSnapshot>,
    wait_cache: std::cell::RefCell<WaitScoreCache>,
    offered_win: Option<OfferedWin>,
    last_shanten: Option<i8>,
    last_candidates: Vec<BotCandidateUi>,
    last_forced: bool,
    wire_ops: Vec<WireOp>,
    time_budget: SharedTimeBudget,
    pending_furiten_on_pass: bool,
    temp_furiten: bool,
    riichi_furiten: bool,
    lobby_ws_id: Option<u32>,
    client_version_string: String,
    decision_seq: u64,
    game_ended: bool,
    frames_seen: u64,
    events_seen: u64,
    status: String,
}

impl HelperSession {
    pub fn new(_platform: Platform) -> Self {
        Self {
            bridges: HashMap::new(),
            tracker: GameTracker::new(),
            bot: None,
            mortal: None,
            mortal_enabled: true,
            model_name: "style_reach_high".to_string(),
            last_snapshot: None,
            wait_cache: Default::default(),
            offered_win: None,
            last_shanten: None,
            last_candidates: Vec::new(),
            last_forced: false,
            wire_ops: Vec::new(),
            time_budget: budget::new_shared(),
            pending_furiten_on_pass: false,
            temp_furiten: false,
            riichi_furiten: false,
            lobby_ws_id: None,
            client_version_string: String::new(),
            decision_seq: 0,
            game_ended: false,
            frames_seen: 0,
            events_seen: 0,
            status: "等待雀魂国服四人麻将对局…".to_string(),
        }
    }

    pub fn set_mortal_enabled(&mut self, enabled: bool) {
        self.mortal_enabled = enabled;
        if !enabled {
            self.mortal = None;
            self.model_name = "xmh-native4p".to_string();
            // If Mortal failed to load after a 4p match already started, spin up fallback bot immediately
            if self.bot.is_none() && !self.game_ended {
                if let Some(seat) = self.tracker.our_seat() {
                    if let Ok(engine) = native_bot::defaults::engine(4, seat) {
                        self.bot = Some(engine);
                        self.status = format!("内置模型已就绪 (座位{seat})");
                    }
                }
            }
        } else {
            self.model_name = "style_reach_high".to_string();
        }
    }

    pub fn close_ws(&mut self, ws_id: u32) {
        self.bridges.remove(&ws_id);
        if self.lobby_ws_id == Some(ws_id) {
            self.lobby_ws_id = None;
        }
    }

    pub fn take_mortal_obs(&mut self) -> Option<Vec<f32>> {
        self.mortal.as_mut().and_then(|m| m.take_pending_obs())
    }

    pub fn take_reach_obs(&mut self) -> Option<Vec<f32>> {
        self.mortal
            .as_mut()
            .and_then(|m| m.take_pending_reach_obs())
    }

    pub fn submit_mortal_output(&mut self, va: &[f32]) -> String {
        let decoded = self.mortal.as_mut().map(|mortal| {
            let (cands, forced) = mortal.decode_va(va);
            let pending_reach = mortal.has_pending_reach_obs();
            (cands, forced, pending_reach)
        });
        if let Some((mut cands, forced, pending_reach)) = decoded {
            if !cands.is_empty() {
                annotate_call_options(&self.wire_ops, &mut cands);
                self.last_candidates = cands;
                self.last_forced = forced;
                // If a 2nd-pass Reach discard inference is queued, hold decision_seq until
                // submit_reach_output finishes so AutoPlay never acts before 2nd pass completes.
                if !pending_reach {
                    self.decision_seq = self.decision_seq.wrapping_add(1);
                }
            }
        }
        self.hud_json()
    }

    pub fn submit_reach_output(&mut self, va: &[f32]) -> String {
        let update = self
            .mortal
            .as_mut()
            .and_then(|mortal| mortal.decode_second_pass_va(va));
        if self.mortal.is_some() {
            match update {
                Some(SecondPassUpdate::Reach { tile, tsumogiri }) => {
                    if let Some(top) = self.last_candidates.first_mut() {
                        if top.action == "reach" {
                            top.tile = Some(tile);
                            top.tsumogiri = tsumogiri;
                        }
                    }
                }
                Some(SecondPassUpdate::Kan {
                    action,
                    tile,
                    consumed,
                }) => {
                    if let Some(top) = self.last_candidates.first_mut() {
                        top.action = action;
                        top.tile = Some(tile);
                        top.consumed = consumed;
                    }
                    annotate_call_options(&self.wire_ops, &mut self.last_candidates);
                }
                None => {}
            }
            // Always advance decision_seq even when 2nd-pass ONNX failed (falls back to 1st-pass choice)
            self.decision_seq = self.decision_seq.wrapping_add(1);
        }
        self.hud_json()
    }

    /// Encode a raw Mahjong Soul Lobby Request frame for `.lq.Lobby.startUnifiedMatch`.
    /// Format: `[0x02, msg_id_lo, msg_id_hi, Wrapper(".lq.Lobby.startUnifiedMatch", ReqStartUnifiedMatch)]`.
    /// Modern Majsoul deprecated `.lq.Lobby.matchGame` (returns error 1306); ranked 4p queues
    /// use `.lq.Lobby.startUnifiedMatch` with `match_sid = "1:<mode_id>"`.
    pub fn build_match_game_frame(
        &self,
        mode_id: u32,
        msg_id: u16,
        fallback_version: &str,
    ) -> Vec<u8> {
        let ver = if !self.client_version_string.is_empty() {
            self.client_version_string.as_str()
        } else {
            fallback_version
        };
        let match_sid = format!("1:{mode_id}");
        let mut req = Vec::new();
        // field 1: string match_sid = 1
        req.push(0x0a);
        encode_varint(&mut req, match_sid.len() as u64);
        req.extend_from_slice(match_sid.as_bytes());
        // field 2: string client_version_string = 2
        if !ver.is_empty() {
            req.push(0x12);
            encode_varint(&mut req, ver.len() as u64);
            req.extend_from_slice(ver.as_bytes());
        }

        let method = b".lq.Lobby.startUnifiedMatch";
        let mut wrapper = Vec::with_capacity(method.len() + req.len() + 12);
        // field 1: string name = 1
        wrapper.push(0x0a);
        encode_varint(&mut wrapper, method.len() as u64);
        wrapper.extend_from_slice(method);
        // field 2: bytes data = 2
        wrapper.push(0x12);
        encode_varint(&mut wrapper, req.len() as u64);
        wrapper.extend_from_slice(&req);

        let mut frame = Vec::with_capacity(3 + wrapper.len());
        frame.push(0x02); // MessageType::Request
        frame.push((msg_id & 0xff) as u8);
        frame.push(((msg_id >> 8) & 0xff) as u8);
        frame.extend_from_slice(&wrapper);
        frame
    }

    pub fn reset(&mut self) {
        self.bridges.clear();
        self.tracker = GameTracker::new();
        self.wait_cache = Default::default();
        self.offered_win = None;
        self.bot = None;
        self.mortal = None;
        self.last_snapshot = None;
        self.last_shanten = None;
        self.last_candidates.clear();
        self.last_forced = false;
        self.wire_ops.clear();
        if let Ok(mut guard) = self.time_budget.write() {
            *guard = None;
        }
        self.pending_furiten_on_pass = false;
        self.temp_furiten = false;
        self.riichi_furiten = false;
        self.decision_seq = 0;
        self.game_ended = false;
        self.frames_seen = 0;
        self.events_seen = 0;
        self.status = "等待雀魂国服四人麻将对局…".to_string();
    }

    /// Feed a raw WebSocket frame captured from the Android WebView for a specific WebSocket `ws_id`.
    /// Returns `true` if the HUD state changed and the UI should re-render.
    pub fn feed_frame(&mut self, ws_id: u32, direction: Direction, data: &[u8]) -> bool {
        self.frames_seen += 1;
        let parsed = {
            let shared_budget = self.time_budget.clone();
            let bridge = self.bridges.entry(ws_id).or_insert_with(|| {
                Box::new(MajsoulBridge::new(None, None).with_time_budget(Some(shared_budget)))
            });
            bridge.parse(direction, data)
        };

        // Capture Lobby WS id, client_version_string, and exact Majsoul wire operation_list
        let wire_win = parsed
            .parsed
            .as_ref()
            .and_then(|pf| self.observe_parsed_frame(ws_id, pf));

        if parsed.events.is_empty() {
            return false;
        }

        let opponent_draw_only = parsed.events.len() == 1
            && matches!(
                &parsed.events[0], MjaiEvent::Tsumo { actor, .. }
                    if self.tracker.our_seat().is_some_and(|seat| seat != *actor)
            );
        let mut refresh = false;
        for ev in parsed.events {
            refresh = self.process_mjai_event(ev, wire_win);
        }

        // Run fallback native_bot decision ONCE after the frame's event batch finishes
        // (avoids 50x redundant inferences during GameRestore reconnect replay).
        let bot_decision = self.bot.as_mut().map(|engine| engine.decide());
        if let Some(res) = bot_decision {
            match res {
                Ok(Some(decision)) => {
                    self.last_forced = decision.forced;
                    let mut cands: Vec<BotCandidateUi> = decision
                        .candidates
                        .into_iter()
                        .filter_map(|(act, prob)| bot_action_to_ui(act, prob))
                        .collect();
                    let native_win = cands.iter().any(|c| c.action == "hora");
                    if native_win && self.offered_win.is_none() {
                        if let (Some(seat), Some(state)) =
                            (self.tracker.our_seat(), self.tracker.state())
                        {
                            let is_tsumo = state.current_player == seat
                                && matches!(
                                    state.phase,
                                    riichienv_core::action::Phase::WaitAct
                                );
                            let tile = if is_tsumo {
                                state.drawn_tile.map(riichienv_core::parser::tid_to_mjai)
                            } else {
                                state
                                    .last_discard
                                    .map(|(_, t)| riichienv_core::parser::tid_to_mjai(t))
                            };
                            if let Some(tile) = tile {
                                self.offered_win = Some(OfferedWin {
                                    tile,
                                    tsumo: is_tsumo,
                                    kan: is_tsumo && state.is_rinshan_flag,
                                    ippatsu: state.players[seat as usize].ippatsu_cycle,
                                    last_tile: state.wall.drawable_count == 0,
                                    first_turn: is_tsumo
                                        && state.players[seat as usize].discards.is_empty()
                                        && state.players.iter().all(|p| p.melds.is_empty()),
                                });
                            }
                        }
                    }
                    annotate_call_options(&self.wire_ops, &mut cands);
                    self.last_candidates = cands;
                    self.decision_seq = self.decision_seq.wrapping_add(1);
                }
                Ok(None) => {
                    if self.tracker.our_seat_can_act() != Some(true) {
                        self.last_candidates.clear();
                        self.last_forced = false;
                        self.wire_ops.clear();
                    }
                }
                Err(e) => {
                    warn!("native_bot decide error: {e:#}");
                }
            }
        }

        if let Some(candidate) = self.mortal.as_mut().and_then(|m| m.take_forced_candidate()) {
            self.last_candidates = vec![candidate];
            annotate_call_options(&self.wire_ops, &mut self.last_candidates);
            self.last_forced = true;
            self.decision_seq = self.decision_seq.wrapping_add(1);
        }
        if opponent_draw_only {
            if let (Some(snapshot), Some(state)) =
                (self.last_snapshot.as_mut(), self.tracker.state())
            {
                snapshot.update_opponent_draw(state);
                return true;
            }
        }
        if refresh {
            self.refresh_snapshot();
        }
        true
    }

    fn observe_parsed_frame(
        &mut self,
        ws_id: u32,
        pf: &crate::schema::ParsedFrame,
    ) -> Option<bool> {
        if pf.method.starts_with(".lq.Lobby.") || pf.method.starts_with(".lq.Route.") {
            self.lobby_ws_id = Some(ws_id);
            if let Some(ver) = pf
                .args
                .get("payload")
                .and_then(|p| p.get("client_version_string"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                self.client_version_string = ver.to_string();
            }
        }

        if pf.method == ".lq.ActionPrototype" {
            let op_val = pf
                .args
                .get("payload")
                .and_then(|p| p.get("data"))
                .and_then(|d| d.get("operation"));
            if let Some(op_val) = op_val {
                return self.extract_operation_wire_ops(op_val);
            }
        } else if pf.method == ".lq.FastTest.syncGame" || pf.method == ".lq.FastTest.enterGame" {
            // Reconnect GameRestore: extract operation_list from the final replayed action
            if let Some(last_action) = pf
                .args
                .pointer("/payload/game_restore/actions")
                .and_then(|a| a.as_array())
                .and_then(|arr| arr.last())
            {
                if let (Some(name), Some(b64)) = (
                    last_action.get("name").and_then(|v| v.as_str()),
                    last_action.get("data").and_then(|v| v.as_str()),
                ) {
                    if let Ok(decoded) = ms_parser::decode_restore_action(name, b64) {
                        if let Some(op_val) = decoded.get("operation") {
                            return self.extract_operation_wire_ops(op_val);
                        }
                    }
                }
            }
        }
        None
    }

    fn extract_operation_wire_ops(&mut self, op_val: &serde_json::Value) -> Option<bool> {
        let op = op_val.as_object()?;
        let op_seat = op.get("seat").and_then(|s| s.as_u64()).map(|s| s as u8);
        let our_seat = self
            .last_snapshot
            .as_ref()
            .and_then(|s| s.our_seat)
            .or_else(|| self.mortal.as_ref().map(|m| m.seat()))
            .or_else(|| self.bot.as_ref().map(|b| b.seat()))
            .or_else(|| self.tracker.our_seat());
        if op_seat.is_some() && (our_seat.is_none() || op_seat == our_seat) {
            let mut parsed_ops = Vec::new();
            if let Some(list) = op.get("operation_list").and_then(|l| l.as_array()) {
                for item in list {
                    let Some(code) = item.get("type").and_then(|t| t.as_u64()) else {
                        continue;
                    };
                    let Some(name) = majsoul_op_code_to_name(code as u32) else {
                        continue;
                    };
                    let mut combs = Vec::new();
                    if let Some(arr) = item.get("combination").and_then(|c| c.as_array()) {
                        for s in arr.iter().filter_map(|v| v.as_str()) {
                            let tiles: Vec<String> = s
                                .split('|')
                                .filter(|part| !part.is_empty())
                                .map(ms_tile_str_to_mjai)
                                .collect();
                            if !tiles.is_empty() {
                                combs.push(tiles);
                            }
                        }
                    }
                    parsed_ops.push(WireOp {
                        op_name: name.to_string(),
                        combinations: combs,
                    });
                }
            }
            let win = parsed_ops.iter().find_map(|op| match op.op_name.as_str() {
                "zimo" => Some(true),
                "ron" => Some(false),
                _ => None,
            });
            self.wire_ops = parsed_ops;
            return win;
        }
        None
    }

    fn process_mjai_event(&mut self, ev: MjaiEvent, wire_win: Option<bool>) -> bool {
        self.events_seen += 1;
        if std::mem::take(&mut self.pending_furiten_on_pass) {
            let our_seat = self.tracker.our_seat();
            let won = matches!(&ev, MjaiEvent::Hora { actor, .. } if Some(*actor) == our_seat);
            if !won {
                self.temp_furiten = true;
                let in_riichi = our_seat
                    .and_then(|seat| self.tracker.state()?.players.get(seat as usize))
                    .is_some_and(|p| p.riichi_declared || p.riichi_stage);
                if in_riichi {
                    self.riichi_furiten = true;
                }
            }
        }
        let was_ippatsu = self
            .tracker
            .our_seat()
            .and_then(|seat| self.tracker.state()?.players.get(seat as usize))
            .is_some_and(|p| p.ippatsu_cycle);
        self.offered_win = None;

        // Initialise or reset the AI engine on StartGame (4-player Mahjong Soul CN only).
        if let MjaiEvent::StartGame {
            id, num_players, ..
        } = &ev
        {
            self.wait_cache = Default::default();
            self.last_candidates.clear();
            self.last_forced = false;
            self.last_shanten = None;
            self.wire_ops.clear();
            self.pending_furiten_on_pass = false;
            self.temp_furiten = false;
            self.riichi_furiten = false;
            self.game_ended = false;

            if *num_players == 3 {
                self.mortal = None;
                self.bot = None;
                self.last_snapshot = None;
                self.status = "仅支持四人麻将".to_string();
                let _ = self.tracker.handle(&ev);
                return false;
            }

            if let Some(seat) = *id {
                if self.mortal_enabled {
                    self.mortal = Some(MortalAdapter::new(seat));
                    self.bot = None;
                    self.model_name = "style_reach_high".to_string();
                    self.status = format!("Mortal style_reach_high 已就绪 (座位{seat})");
                    info!("Mortal v4 adapter initialized for seat={seat}");
                } else {
                    self.mortal = None;
                    match native_bot::defaults::engine(4, seat) {
                        Ok(engine) => {
                            info!("XMahjong native_bot 4p fallback initialized: seat={seat}");
                            self.bot = Some(engine);
                            self.model_name = "xmh-native4p".to_string();
                            self.status = format!("内置模型已就绪 (座位{seat})");
                        }
                        Err(e) => {
                            warn!("Failed to initialize native_bot: {e:#}");
                            self.bot = None;
                            self.status = format!("模型加载失败: {e}");
                        }
                    }
                }
            } else {
                self.bot = None;
                self.mortal = None;
                self.status = "观战模式".to_string();
            }
        }

        if matches!(ev, MjaiEvent::EndGame { .. }) {
            self.last_candidates.clear();
            self.last_forced = false;
            self.wire_ops.clear();
            self.game_ended = true;
            self.status = "对局已结束".to_string();
        }

        if let MjaiEvent::StartKyoku { num_players, .. } = &ev {
            self.wait_cache = Default::default();
            self.last_candidates.clear();
            self.last_forced = false;
            self.wire_ops.clear();
            self.pending_furiten_on_pass = false;
            self.temp_furiten = false;
            self.riichi_furiten = false;
            self.game_ended = false;
            if *num_players == 3 {
                self.mortal = None;
                self.bot = None;
                self.last_snapshot = None;
                self.status = "仅支持四人麻将".to_string();
                return false;
            }
        }

        // 1. Update GameTracker (4p only)
        if let Err(e) = self.tracker.handle(&ev) {
            debug!("GameTracker handle error: {e:#}");
        }

        // 1b. Mid-game reconnect / resume guard (4p only)
        if matches!(ev, MjaiEvent::StartKyoku { .. }) && self.mortal.is_none() && self.bot.is_none()
        {
            if let Some(seat) = self.tracker.our_seat() {
                if self.mortal_enabled {
                    let mut adapter = MortalAdapter::new(seat);
                    let synth = MjaiEvent::StartGame {
                        names: vec![String::new(); 4],
                        kyoku_first: None,
                        aka_flag: Some(true),
                        id: Some(seat),
                        num_players: 4,
                        game_meta: None,
                    };
                    adapter.feed(&synth);
                    self.mortal = Some(adapter);
                    self.model_name = "style_reach_high".to_string();
                    self.status = format!("Mortal 已自动恢复 (座位{seat})");
                } else if let Ok(engine) = native_bot::defaults::engine(4, seat) {
                    self.bot = Some(engine);
                    self.model_name = "xmh-native4p".to_string();
                    self.status = format!("内置模型已自动恢复 (座位{seat})");
                }
            }
        }

        // 2a. Feed Mortal v4 adapter (4p)
        if let Some(mortal) = self.mortal.as_mut() {
            if mortal.feed(&ev) {
                // Clear stale candidates immediately so HUD never flickers old recommendations
                self.last_candidates.clear();
                self.last_forced = false;
            } else if !mortal.can_act() {
                // Window closed (by our own move, opponent Pon/Ron preemption, or round end)
                self.last_candidates.clear();
                self.last_forced = false;
                self.wire_ops.clear();
            }
        }

        // 2b. Feed 4p fallback engine state (decision runs once per frame in `feed_frame`)
        if let Some(engine) = self.bot.as_mut() {
            if let Ok(Some(ri_ev)) = convert::to_riichienv(&ev) {
                engine.feed(ri_ev);
            }
        }

        // Track temporary & post-riichi furiten independently for fallback mode parity
        if let (Some(seat), Some(state)) = (
            self.tracker.our_seat().filter(|&s| s < 4),
            self.tracker.state(),
        ) {
            match &ev {
                MjaiEvent::Dahai { actor, .. } if *actor == seat => {
                    if !state.players[seat as usize].riichi_declared {
                        self.temp_furiten = false;
                    }
                }
                MjaiEvent::Dahai { actor, pai, .. }
                | MjaiEvent::Kakan { actor, pai, .. }
                    if *actor != seat =>
                {
                    let p = &state.players[seat as usize];
                    let eval = riichienv_core::hand_evaluator::HandEvaluator::new(
                        p.hand.clone(),
                        p.melds.clone(),
                    );
                    let target_base = strip_aka(pai);
                    let passed_on_wait = eval.get_waits_u8().into_iter().any(|w| {
                        const HONORS: [&str; 7] = ["E", "S", "W", "N", "P", "F", "C"];
                        let w_str = if w < 27 {
                            format!("{}{}", (w % 9) + 1, ["m", "p", "s"][(w / 9) as usize])
                        } else if w < 34 {
                            HONORS[(w - 27) as usize].to_string()
                        } else {
                            String::new()
                        };
                        w_str == target_base
                    });
                    if passed_on_wait {
                        // Furiten only takes effect if we pass on this claimable tile (resolved on next event)
                        self.pending_furiten_on_pass = true;
                    }
                }
                _ => {}
            }
        }

        let seat = self.tracker.our_seat();
        if let (Some(seat), Some(state)) = (seat.filter(|&seat| seat < 4), self.tracker.state()) {
            let offered = match &ev {
                MjaiEvent::Tsumo { actor, pai } if *actor == seat => {
                    Some((pai, true, state.is_rinshan_flag))
                }
                MjaiEvent::Dahai { actor, pai, .. } if *actor != seat => Some((pai, false, false)),
                MjaiEvent::Kakan { actor, pai, .. } if *actor != seat => Some((pai, false, true)),
                MjaiEvent::Ankan { actor, consumed } if *actor != seat => {
                    Some((&consumed[0], false, true))
                }
                _ => None,
            };
            if let Some((tile, tsumo, kan)) = offered {
                let can_win = wire_win == Some(tsumo)
                    || self.mortal.as_ref().is_some_and(|m| m.can_win(tsumo));
                if can_win {
                    self.offered_win = Some(OfferedWin {
                        tile: tile.clone(),
                        tsumo,
                        kan,
                        ippatsu: was_ippatsu,
                        last_tile: state.wall.drawable_count == 0,
                        first_turn: tsumo
                            && state.players[seat as usize].discards.is_empty()
                            && state.players.iter().all(|p| p.melds.is_empty()),
                    });
                }
            }
        }
        true
    }

    fn refresh_snapshot(&mut self) {
        let Some(snap) = self.tracker.snapshot() else {
            self.last_snapshot = None;
            self.last_shanten = None;
            return;
        };
        let prev = self
            .last_snapshot
            .as_ref()
            .filter(|old| old.our_seat == snap.our_seat);
        if let Some(seat) = snap.our_seat {
            if let Some(me) = snap.players.get(seat as usize) {
                if self.last_shanten.is_none()
                    || prev
                        .and_then(|p| p.players.get(seat as usize))
                        .is_none_or(|old| old.tehai != me.tehai)
                {
                    self.last_shanten = hand_from_tehai(&me.tehai).ok().and_then(|(hand, _)| {
                        match me.tehai.len() {
                            1 => Some(0),
                            2 => Some(if hand.contains(&2) { -1 } else { 0 }),
                            size @ (4 | 5 | 7 | 8 | 10 | 11 | 13 | 14) => {
                                Some(shanten_from_counts(&hand, (size / 3) as u8))
                            }
                            _ => None,
                        }
                    });
                }
            }
        } else {
            self.last_shanten = None;
        }
        self.last_snapshot = Some(snap);
    }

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
                // Separate drawn tile from closed hand and sort closed hand in exact Majsoul UI order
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
            self.mortal
                .as_ref()
                .map(|m| m.available_ops())
                .unwrap_or_default()
        };

        // Compute real-time Ron & Tsumo points per wait tile when our player is in tenpai
        let mut is_furiten = false;
        let mut waits = Vec::new();
        if in_game {
            if let (Some(s), Some(seat)) = (snap, our_seat) {
                if let Some(our_player) = s.players.get(seat as usize) {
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
                        let top = self.last_candidates.first();
                        if !rules.riichi {
                            if let Some(c) =
                                top.filter(|c| matches!(c.action.as_str(), "reach" | "dahai"))
                            {
                                preview_discard = c.tile.as_deref();
                                rules.riichi = c.action == "reach";
                                rules.double_riichi = rules.riichi
                                    && our_player.river.is_empty()
                                    && s.players.iter().all(|p| p.melds.is_empty());
                                rules.offered = None;
                            }
                        }
                        if let Some(d) = preview_discard
                            .or(drawn_tile.as_deref())
                            .or(our_player.drawn_tile.as_deref())
                        {
                            hand = std::borrow::Cow::Owned(remove_one_tile(tehai, d));
                        }
                    }
                    let raw_waits = self.wait_cache.borrow_mut().evaluate(s, seat, &hand, rules);

                    if !raw_waits.is_empty() {
                        let river_furiten = raw_waits.iter().any(|w| {
                            let w_norm = strip_aka(&w.tile);
                            our_player
                                .river
                                .iter()
                                .any(|d| strip_aka(&d.tile) == w_norm)
                                || preview_discard.is_some_and(|pd| strip_aka(pd) == w_norm)
                        });
                        let mortal_furiten = (tehai.len() % 3 == 1 || our_player.riichi_declared)
                            && self.mortal.as_ref().is_some_and(|m| m.is_furiten());
                        let tracked_furiten = self.riichi_furiten
                            || (tehai.len() % 3 == 1 && self.temp_furiten);
                        is_furiten = river_furiten || mortal_furiten || tracked_furiten;

                        waits = raw_waits
                            .into_iter()
                            .map(|w| WaitUi {
                                tile: w.tile,
                                left: w.left,
                                ron_points: w.ron_points,
                                tsumo_points: w.tsumo_points,
                            })
                            .collect();
                    }
                }
            }
        }

        let shanten = if !waits.is_empty() {
            Some(self.last_shanten.unwrap_or(0).min(0))
        } else {
            self.last_shanten
        };

        let budget_ms = if in_game {
            self.time_budget
                .read()
                .ok()
                .and_then(|g| *g)
                .map(|b| {
                    b.fixed_ms
                        .saturating_add(b.add_ms)
                        .saturating_sub(b.elapsed_ms())
                })
        } else {
            None
        };

        HudPayload {
            in_game,
            game_ended: self.game_ended,
            decision_seq: self.decision_seq,
            lobby_ws_id: self.lobby_ws_id,
            budget_ms,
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
            bot_ready: self.mortal.is_some() || self.bot.is_some(),
            bot_forced: self.last_forced,
            model_name: self.model_name.clone(),
            bot_candidates: self.last_candidates.clone(),
        }
    }

    pub fn hud_json(&self) -> String {
        serde_json::to_string(&self.hud_payload()).unwrap_or_else(|_| "{}".to_string())
    }
}

fn annotate_call_options(wire_ops: &[WireOp], cands: &mut [BotCandidateUi]) {
    // Majsoul merges Ankan (type 4) and Kakan (type 6) into a single "杠" button & secondary popup
    let kan_combs: Vec<&Vec<String>> = wire_ops
        .iter()
        .filter(|w| w.op_name == "ankan" || w.op_name == "kakan")
        .flat_map(|w| w.combinations.iter())
        .collect();

    for cand in cands.iter_mut() {
        if matches!(cand.action.as_str(), "ankan" | "kakan") {
            let count = kan_combs.len();
            cand.call_option_count = count;
            if count <= 1 {
                cand.call_option_idx = if count == 1 { Some(0) } else { None };
                continue;
            }
            let want_base = cand
                .tile
                .as_deref()
                .or_else(|| cand.consumed.first().map(|s| s.as_str()))
                .map(strip_aka);
            let idx = want_base.and_then(|wb| {
                kan_combs.iter().position(|comb| {
                    comb.first().is_some_and(|first| strip_aka(first) == wb)
                })
            });
            cand.call_option_idx = idx.or(Some(0));
            continue;
        }

        if !matches!(cand.action.as_str(), "chi" | "pon") {
            continue;
        }
        let Some(wire_op) = wire_ops.iter().find(|w| w.op_name == cand.action) else {
            continue;
        };
        let count = wire_op.combinations.len();
        if count <= 1 {
            cand.call_option_count = count;
            cand.call_option_idx = if count == 1 { Some(0) } else { None };
            continue;
        }
        cand.call_option_count = count;
        let mut want: Vec<String> = cand.consumed.clone();
        want.sort();
        let exact = wire_op.combinations.iter().position(|comb| {
            let mut c = comb.clone();
            c.sort();
            c == want
        });
        let idx = exact.or_else(|| {
            let mut want_deaka: Vec<String> =
                want.iter().map(|t| strip_aka(t).to_string()).collect();
            want_deaka.sort();
            wire_op.combinations.iter().position(|comb| {
                let mut c: Vec<String> = comb.iter().map(|t| strip_aka(t).to_string()).collect();
                c.sort();
                c == want_deaka
            })
        });
        cand.call_option_idx = idx.or(Some(0));
    }
}

fn strip_aka(tile: &str) -> &str {
    tile.strip_suffix('r').unwrap_or(tile)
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

fn is_own_action(ev: &MjaiEvent, seat: u8) -> bool {
    match ev {
        MjaiEvent::Dahai { actor, .. }
        | MjaiEvent::Reach { actor, .. }
        | MjaiEvent::Pon { actor, .. }
        | MjaiEvent::Chi { actor, .. }
        | MjaiEvent::Daiminkan { actor, .. }
        | MjaiEvent::Ankan { actor, .. }
        | MjaiEvent::Kakan { actor, .. }
        | MjaiEvent::Hora { actor, .. } => *actor == seat,
        _ => false,
    }
}

fn bot_action_to_ui(act: BotAction, prob: f32) -> Option<BotCandidateUi> {
    let prob_pct = (prob * 100.0).clamp(0.0, 100.0);
    let make = |action: &str, tile: Option<String>, consumed: Vec<String>, tsumogiri: bool| {
        Some(BotCandidateUi {
            action: action.into(),
            tile,
            consumed,
            prob_pct,
            tsumogiri,
            call_option_idx: None,
            call_option_count: 0,
        })
    };
    match act {
        BotAction::Dahai { pai, tsumogiri } => make("dahai", Some(pai), Vec::new(), tsumogiri),
        BotAction::Reach { pai } => make(
            "reach",
            if pai.is_empty() { None } else { Some(pai) },
            Vec::new(),
            false,
        ),
        BotAction::Pon { pai, consumed, .. } => make("pon", Some(pai), consumed, false),
        BotAction::Chi { pai, consumed, .. } => make("chi", Some(pai), consumed, false),
        BotAction::Daiminkan { pai, consumed, .. } => {
            make("daiminkan", Some(pai), consumed, false)
        }
        BotAction::Ankan { consumed } => {
            let first = consumed.first().cloned();
            make("ankan", first, consumed, false)
        }
        BotAction::Kakan { pai, consumed } => make("kakan", Some(pai), consumed, false),
        BotAction::Hora { .. } => make("hora", None, Vec::new(), false),
        BotAction::Kyushu => make("kyushu", None, Vec::new(), false),
        BotAction::Kita => None,
        BotAction::Pass => make("pass", None, Vec::new(), false),
    }
}

fn majsoul_op_code_to_name(code: u32) -> Option<&'static str> {
    Some(match code {
        2 => "chi",
        3 => "pon",
        4 => "ankan",
        5 => "daiminkan",
        6 => "kakan",
        7 => "reach",
        8 => "zimo",
        9 => "ron",
        10 => "kyushu",
        _ => return None,
    })
}

fn ms_tile_str_to_mjai(s: &str) -> String {
    match s {
        "0m" => "5mr".into(),
        "0p" => "5pr".into(),
        "0s" => "5sr".into(),
        "1z" => "E".into(),
        "2z" => "S".into(),
        "3z" => "W".into(),
        "4z" => "N".into(),
        "5z" => "P".into(),
        "6z" => "F".into(),
        "7z" => "C".into(),
        other => other.to_string(),
    }
}

fn encode_varint(buf: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if value == 0 {
            break;
        }
    }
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

#[cfg(test)]
mod power_and_scoring_tests {
    use super::*;

    #[test]
    fn first_discard_riichi_tracks_live_points_and_forced_draws() {
        let mut session = HelperSession::new(Platform::Majsoul);
        let mut hands = vec![vec!["?".to_string(); 13]; 4];
        hands[1] = [
            "2m", "3m", "4m", "2p", "3p", "4p", "3s", "4s", "6p", "7p", "8p", "9s", "9s",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let draw = |actor, tile: &str| MjaiEvent::Tsumo {
            actor,
            pai: tile.into(),
        };
        let discard = |actor, tile: &str| MjaiEvent::Dahai {
            actor,
            pai: tile.into(),
            tsumogiri: true,
        };
        let start = MjaiEvent::StartGame {
            names: vec![String::new(); 4],
            kyoku_first: None,
            aka_flag: Some(true),
            id: Some(1),
            num_players: 4,
            game_meta: None,
        };
        let round = MjaiEvent::StartKyoku {
            bakaze: "E".into(),
            dora_marker: "F".into(),
            kyoku: 1,
            honba: 0,
            kyotaku: 0,
            oya: 0,
            scores: vec![25_000; 4],
            tehais: hands,
            num_players: 4,
            catch_up: 0,
        };
        for event in [
            start,
            round,
            draw(0, "?"),
            discard(0, "C"),
            draw(1, "N"),
            MjaiEvent::Reach {
                actor: 1,
                pai: None,
            },
            discard(1, "N"),
            MjaiEvent::ReachAccepted { actor: 1 },
        ] {
            session.process_mjai_event(event, None);
        }
        session.refresh_snapshot();
        let waits = session.hud_payload().waits;
        let normal = waits.iter().find(|w| w.tile == "5s").unwrap();
        assert_eq!(
            (normal.ron_points, normal.tsumo_points),
            (Some(7700), Some(8000))
        );

        session.process_mjai_event(draw(2, "?"), None);
        let state = session.tracker.state().unwrap();
        session
            .last_snapshot
            .as_mut()
            .unwrap()
            .update_opponent_draw(state);
        assert_eq!(session.last_snapshot, session.tracker.snapshot());

        session.process_mjai_event(discard(2, "5sr"), Some(false));
        session.refresh_snapshot();
        let waits = session.hud_payload().waits;
        let red = waits.iter().find(|w| w.tile == "5sr").unwrap();
        assert_eq!((red.left, red.ron_points), (0, Some(8000)));
        assert!(session
            .mortal
            .as_mut()
            .unwrap()
            .take_forced_candidate()
            .is_none()); // ron or pass

        session.process_mjai_event(draw(1, "5pr"), None);
        let mortal = session.mortal.as_mut().unwrap();
        let forced = mortal.take_forced_candidate().unwrap();
        assert_eq!(
            (forced.action.as_str(), forced.tile.as_deref()),
            ("dahai", Some("5pr"))
        );
        assert!(forced.tsumogiri);
        assert_eq!(forced.prob_pct, 100.0);
        assert!(mortal.take_pending_obs().is_none());

        session.process_mjai_event(discard(1, "5pr"), None);
        session.refresh_snapshot();
        let waits = session.hud_payload().waits;
        let normal = waits.iter().find(|w| w.tile == "5s").unwrap();
        assert_eq!(
            (normal.left, normal.ron_points, normal.tsumo_points),
            (3, Some(3900), Some(5200))
        );
        assert!(waits.iter().all(|w| w.tile != "5sr"));
    }

    #[test]
    fn dealer_opening_14_tiles_are_sorted_without_drawn_tile_gap() {
        let mut session = HelperSession::new(Platform::Majsoul);
        let mut hands = vec![vec!["?".to_string(); 13]; 4];
        hands[0] = [
            "1m", "4m", "6m", "2p", "3p", "5p", "8p", "1s", "4s", "9s", "E", "S", "W",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        for event in [
            MjaiEvent::StartGame {
                names: vec![String::new(); 4],
                kyoku_first: None,
                aka_flag: Some(true),
                id: Some(0),
                num_players: 4,
                game_meta: None,
            },
            MjaiEvent::StartKyoku {
                bakaze: "E".into(),
                dora_marker: "F".into(),
                kyoku: 1,
                honba: 0,
                kyotaku: 0,
                oya: 0,
                scores: vec![25_000; 4],
                tehais: hands,
                num_players: 4,
                catch_up: 0,
            },
            MjaiEvent::Tsumo {
                actor: 0,
                pai: "3m".into(),
            },
        ] {
            session.process_mjai_event(event, None);
        }
        session.refresh_snapshot();
        let hud = session.hud_payload();
        assert_eq!(hud.drawn_tile, None);
        assert_eq!(hud.hand_tiles.len(), 14);
        assert_eq!(hud.hand_tiles[1], "3m");
        assert_eq!(hud.hand_tiles[13], "W");
    }

    #[test]
    fn match_game_frame_encodes_start_unified_match() {
        let session = HelperSession::new(Platform::Majsoul);
        let frame = session.build_match_game_frame(9, 0x8001, "WebGL_2022-0.16.257");
        let mut parser = crate::bridge::majsoul::parser::LiqiParser::new();
        let parsed = parser.parse(&frame).expect("valid startUnifiedMatch frame");
        assert_eq!(parsed.method_name.as_ref(), ".lq.Lobby.startUnifiedMatch");
        assert_eq!(parsed.msg_id, Some(0x8001));
        assert_eq!(parsed.payload["match_sid"].as_str(), Some("1:9"));
        assert_eq!(
            parsed.payload["client_version_string"].as_str(),
            Some("WebGL_2022-0.16.257")
        );
    }
}
