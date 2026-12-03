use crate::analysis::{
    data::point::{open_ron_point_with_dora, RON_POINT_DAMA, RON_POINT_RIICHI},
    result::{AnalysisResult, HandState},
    snapshot_adapter::to_player_info,
};
use crate::bridge::{Bridge, Direction, MajsoulBridge, TenhouBridge};
use crate::config::Platform;
use crate::game_state::{convert, snapshot::GameStateSnapshot, tracker::GameTracker};
use crate::mortal_adapter::MortalAdapter;
use crate::schema::MjaiEvent;
use native_bot::engine::{BotAction, Engine};
use serde::Serialize;
use std::collections::HashMap;
use tracing::{debug, info, warn};

/// Serialized AI action recommendation shown in the Android HUD.
#[derive(Debug, Clone, Serialize)]
pub struct BotCandidateUi {
    /// Action type: "dahai", "reach", "pon", "chi", "daiminkan", "ankan", "kakan", "hora", "kyushu", "kita", "pass"
    pub action: String,
    /// Primary tile (mjai string like "5mr", "3p", "E"), if applicable.
    pub tile: Option<String>,
    /// Consumed tiles for calls (pon/chi/kan).
    pub consumed: Vec<String>,
    /// Softmax probability in 0.0..=100.0 (percent).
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
    pub agari_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscardOptionUi {
    pub tile: String,
    pub shanten: i8,
    pub waits_total: u32,
    pub avg_agari_rate: f64,
    pub mixed_round_point: f64,
    pub deal_in_risk: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpponentUi {
    pub seat: u8,
    pub relative_seat: String,
    pub score: i32,
    pub is_riichi: bool,
    pub tenpai_rate: f64,
    /// Estimated winning (ron/tsumo) point for this opponent.
    pub expected_point: i32,
}

/// Complete HUD snapshot returned to Android Kotlin as JSON.
#[derive(Debug, Clone, Serialize)]
pub struct HudPayload {
    pub platform: String,
    pub in_game: bool,
    pub game_ended: bool,
    pub decision_seq: u64,
    pub lobby_ws_id: Option<u32>,
    pub status: String,
    pub frames_seen: u64,
    pub events_seen: u64,
    pub num_players: u8,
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
    pub avg_agari_rate: Option<f64>,
    pub dama_point: Option<f64>,
    pub riichi_point: Option<f64>,
    pub mixed_round_point: Option<f64>,
    pub waits_total: Option<u32>,
    pub waits: Vec<WaitUi>,
    pub best_attack_discard: Option<String>,
    pub best_defence_discard: Option<String>,
    pub discard_options: Vec<DiscardOptionUi>,
    pub bot_ready: bool,
    pub bot_forced: bool,
    pub model_name: String,
    pub bot_candidates: Vec<BotCandidateUi>,
    pub opponents: Vec<OpponentUi>,
}

pub struct AkagiSession {
    platform: Platform,
    /// Independent protocol bridge per WebSocket flow id (prevents Lobby WS and Game WS
    /// message ids from colliding in MajsoulBridge).
    bridges: HashMap<u32, Box<dyn Bridge>>,
    tracker: GameTracker,
    bot: Option<Engine>,
    mortal: Option<MortalAdapter>,
    mortal_enabled: bool,
    model_name: String,
    last_snapshot: Option<GameStateSnapshot>,
    last_analysis: Option<AnalysisResult>,
    last_candidates: Vec<BotCandidateUi>,
    last_forced: bool,
    wire_ops: Vec<WireOp>,
    lobby_ws_id: Option<u32>,
    client_version_string: String,
    decision_seq: u64,
    game_ended: bool,
    frames_seen: u64,
    events_seen: u64,
    status: String,
}

impl AkagiSession {
    pub fn new(platform: Platform) -> Self {
        Self {
            platform,
            bridges: HashMap::new(),
            tracker: GameTracker::new(),
            bot: None,
            mortal: None,
            mortal_enabled: true,
            model_name: "style_reach_high".to_string(),
            last_snapshot: None,
            last_analysis: None,
            last_candidates: Vec::new(),
            last_forced: false,
            wire_ops: Vec::new(),
            lobby_ws_id: None,
            client_version_string: String::new(),
            decision_seq: 0,
            game_ended: false,
            frames_seen: 0,
            events_seen: 0,
            status: format!("等待{}对局开始…", platform_label(platform)),
        }
    }

    pub fn set_mortal_enabled(&mut self, enabled: bool) {
        self.mortal_enabled = enabled;
        if !enabled {
            self.mortal = None;
            self.model_name = "akagi-native".to_string();
        } else {
            self.model_name = "style_reach_high".to_string();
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
        if let Some(mortal) = self.mortal.as_mut() {
            if let Some((tile, tsumogiri)) = mortal.decode_reach_va(va) {
                if let Some(top) = self.last_candidates.first_mut() {
                    if top.action == "reach" {
                        top.tile = Some(tile);
                        top.tsumogiri = tsumogiri;
                    }
                }
            }
            self.decision_seq = self.decision_seq.wrapping_add(1);
        }
        self.hud_json()
    }

    /// Encode a raw Mahjong Soul Lobby Request frame for `.lq.Lobby.matchGame`.
    /// Format: `[0x02, msg_id_lo, msg_id_hi, Wrapper(".lq.Lobby.matchGame", ReqJoinMatchQueue)]`.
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
        let mut req = Vec::new();
        // field 1: uint32 match_mode = 1
        req.push(0x08);
        encode_varint(&mut req, mode_id as u64);
        // field 2: string client_version_string = 2
        if !ver.is_empty() {
            req.push(0x12);
            encode_varint(&mut req, ver.len() as u64);
            req.extend_from_slice(ver.as_bytes());
        }

        let method = b".lq.Lobby.matchGame";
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
}

fn annotate_call_options(wire_ops: &[WireOp], cands: &mut [BotCandidateUi]) {
    for cand in cands.iter_mut() {
        if !matches!(cand.action.as_str(), "chi" | "pon" | "ankan" | "kakan") {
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
        // Match exact consumed tiles (sorted) against Majsoul's wire combination list
        let mut want: Vec<String> = cand.consumed.clone();
        want.sort();
        let exact = wire_op.combinations.iter().position(|comb| {
            let mut c = comb.clone();
            c.sort();
            c == want
        });
        let idx = exact.or_else(|| {
            let mut want_deaka: Vec<String> = want
                .iter()
                .map(|t| t.strip_suffix('r').unwrap_or(t).to_string())
                .collect();
            want_deaka.sort();
            wire_op.combinations.iter().position(|comb| {
                let mut c: Vec<String> = comb
                    .iter()
                    .map(|t| t.strip_suffix('r').unwrap_or(t).to_string())
                    .collect();
                c.sort();
                c == want_deaka
            })
        });
        cand.call_option_idx = idx.or(Some(0));
    }
}

impl AkagiSession {

    fn make_bridge(platform: Platform) -> Box<dyn Bridge> {
        match platform {
            Platform::Majsoul => Box::new(MajsoulBridge::new(None, None)),
            Platform::Tenhou => Box::new(TenhouBridge::new(None, None)),
        }
    }

    pub fn switch_platform(&mut self, platform: Platform) {
        if self.platform != platform {
            self.platform = platform;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.bridges.clear();
        self.tracker = GameTracker::new();
        self.bot = None;
        self.mortal = None;
        self.last_snapshot = None;
        self.last_analysis = None;
        self.last_candidates.clear();
        self.last_forced = false;
        self.wire_ops.clear();
        self.decision_seq = 0;
        self.game_ended = false;
        self.frames_seen = 0;
        self.events_seen = 0;
        self.status = format!("等待{}对局开始…", platform_label(self.platform));
    }

    /// Feed a raw WebSocket frame captured from the Android WebView for a specific WebSocket `ws_id`.
    /// Returns `true` if the HUD state changed and the UI should re-render.
    pub fn feed_frame(&mut self, ws_id: u32, direction: Direction, data: &[u8]) -> bool {
        self.frames_seen += 1;
        let platform = self.platform;
        let parsed = {
            let bridge = self
                .bridges
                .entry(ws_id)
                .or_insert_with(|| Self::make_bridge(platform));
            bridge.parse(direction, data)
        };

        // Capture Lobby WS id, client_version_string, and exact Majsoul wire operation_list
        if let Some(ref pf) = parsed.parsed {
            self.observe_parsed_frame(ws_id, pf);
        }

        if parsed.events.is_empty() {
            return false;
        }

        let mut changed = false;
        for ev in parsed.events {
            self.process_mjai_event(ev);
            changed = true;
        }
        changed
    }

    fn observe_parsed_frame(&mut self, ws_id: u32, pf: &crate::schema::ParsedFrame) {
        if pf.method.starts_with(".lq.Lobby.") {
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
            let op_obj = pf
                .args
                .get("payload")
                .and_then(|p| p.get("data"))
                .and_then(|d| d.get("operation"));
            if let Some(op) = op_obj.and_then(|o| o.as_object()) {
                let op_seat = op.get("seat").and_then(|s| s.as_u64()).map(|s| s as u8);
                let our_seat = self
                    .last_snapshot
                    .as_ref()
                    .and_then(|s| s.our_seat)
                    .or_else(|| self.mortal.as_ref().map(|m| m.seat()))
                    .or_else(|| self.bot.as_ref().map(|b| b.seat()));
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
                    self.wire_ops = parsed_ops;
                }
            }
        }
    }

    fn process_mjai_event(&mut self, ev: MjaiEvent) {
        self.events_seen += 1;

        // Initialise or reset the AI engine on StartGame.
        // 4p uses Mortal v4 (style_reach_high.onnx) when enabled; 3p uses native_bot 3p.
        if let MjaiEvent::StartGame {
            id, num_players, ..
        } = &ev
        {
            if let Some(seat) = *id {
                let np = if *num_players == 3 { 3 } else { 4 };
                if np == 4 && self.mortal_enabled {
                    self.mortal = Some(MortalAdapter::new(seat));
                    self.bot = None;
                    self.model_name = "style_reach_high".to_string();
                    self.status = format!("Mortal style_reach_high 已就绪 (4麻 · 座位{seat})");
                    info!("Mortal v4 adapter initialized for seat={seat}");
                } else {
                    self.mortal = None;
                    match native_bot::defaults::engine(np, seat) {
                        Ok(engine) => {
                            info!("Akagi native_bot initialized: {np}p seat={seat}");
                            self.bot = Some(engine);
                            self.model_name = if np == 3 {
                                "akagi-native3p".to_string()
                            } else {
                                "akagi-native4p".to_string()
                            };
                            self.status = format!("内置模型已就绪 ({np}麻 · 座位{seat})");
                        }
                        Err(e) => {
                            warn!("Failed to initialize native_bot: {e:#}");
                            self.bot = None;
                            self.status = format!("内置模型加载失败: {e}");
                        }
                    }
                }
            } else {
                self.bot = None;
                self.mortal = None;
                self.status = "观战模式（仅分析牌效）".to_string();
            }
            self.last_candidates.clear();
            self.last_forced = false;
            self.game_ended = false;
        }

        if matches!(ev, MjaiEvent::EndGame { .. }) {
            self.last_candidates.clear();
            self.last_forced = false;
            self.wire_ops.clear();
            self.game_ended = true;
            self.status = "对局已结束".to_string();
        }

        if matches!(ev, MjaiEvent::StartKyoku { .. }) {
            self.last_candidates.clear();
            self.last_forced = false;
            self.game_ended = false;
        }

        // 1. Update GameTracker
        if let Err(e) = self.tracker.handle(&ev) {
            debug!("GameTracker handle error: {e:#}");
        }

        // 1b. Mid-game reconnect / resume guard: if StartKyoku arrives while our bot/mortal
        // wasn't initialized (e.g. app restarted mid-match), lazy-initialize from tracker seat.
        if matches!(ev, MjaiEvent::StartKyoku { .. })
            && self.mortal.is_none()
            && self.bot.is_none()
        {
            if let Some(snap) = self.tracker.snapshot() {
                if let Some(seat) = snap.our_seat {
                    let np = if snap.num_players == 3 { 3 } else { 4 };
                    if np == 4 && self.mortal_enabled {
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
                        self.status = format!("Mortal 已自动恢复 (4麻 · 座位{seat})");
                    } else if let Ok(engine) = native_bot::defaults::engine(np, seat) {
                        self.bot = Some(engine);
                        self.model_name = if np == 3 {
                            "akagi-native3p".to_string()
                        } else {
                            "akagi-native4p".to_string()
                        };
                        self.status = format!("内置模型已自动恢复 ({np}麻 · 座位{seat})");
                    }
                }
            }
        }

        // 2a. Feed Mortal v4 adapter (4p)
        if let Some(mortal) = self.mortal.as_mut() {
            let needs_infer = mortal.feed(&ev);
            if needs_infer {
                // Clear stale candidates immediately so HUD never flickers old recommendations
                self.last_candidates.clear();
                self.last_forced = false;
            } else if is_own_action(&ev, mortal.seat()) {
                self.last_candidates.clear();
                self.last_forced = false;
                self.wire_ops.clear();
            }
        }

        // 2b. Feed native_bot engine (3p or fallback)
        if let Ok(Some(ri_ev)) = convert::to_riichienv(&ev) {
            if let Some(engine) = self.bot.as_mut() {
                engine.feed(ri_ev);
                match engine.decide() {
                    Ok(Some(decision)) => {
                        self.last_forced = decision.forced;
                        let mut cands: Vec<BotCandidateUi> = decision
                            .candidates
                            .into_iter()
                            .map(|(act, prob)| bot_action_to_ui(act, prob))
                            .collect();
                        annotate_call_options(&self.wire_ops, &mut cands);
                        self.last_candidates = cands;
                        self.decision_seq = self.decision_seq.wrapping_add(1);
                    }
                    Ok(None) => {
                        if is_own_action(&ev, engine.seat()) {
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
        }

        // 3. Snapshot + Analysis
        if let Some(snap) = self.tracker.snapshot() {
            if let Some(seat) = snap.our_seat {
                if let Ok(info) = to_player_info(&snap, seat) {
                    let size = info.hand_size();
                    if matches!(size, 4 | 5 | 7 | 8 | 10 | 11 | 13 | 14) {
                        self.last_analysis = Some(crate::analysis::analyze(&info));
                    }
                }
            }
            self.last_snapshot = Some(snap);
        }
    }

    pub fn hud_payload(&self) -> HudPayload {
        let snap = self.last_snapshot.as_ref();
        let analysis = self.last_analysis.as_ref();

        let (
            in_game,
            num_players,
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
                let drawn = our_player.and_then(|p| p.drawn_tile.clone());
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
                    !s.is_done && !self.game_ended,
                    s.num_players,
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
                4,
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

        // Prefer exact Majsoul wire OptionalOperationList (works for both 4p and 3p and matches
        // the actual on-screen buttons); fall back to Mortal's ActionCandidate for Tenhou.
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

        let mut shanten = None;
        let mut is_furiten = false;
        let mut avg_agari_rate = None;
        let mut dama_point = None;
        let mut riichi_point = None;
        let mut mixed_round_point = None;
        let mut waits_total = None;
        let mut waits = Vec::new();
        let mut best_attack_discard = None;
        let mut best_defence_discard = None;
        let mut discard_options = Vec::new();

        if let Some(a) = analysis {
            shanten = Some(a.shanten);
            best_attack_discard = a.best_attack_discard.clone();
            best_defence_discard = a.best_defence_discard.clone();

            match a.state {
                HandState::Wait13 => {
                    if let Some(h13) = &a.hand13 {
                        is_furiten = h13.is_furiten;
                        avg_agari_rate = Some(h13.avg_agari_rate);
                        dama_point = Some(h13.dama_point);
                        riichi_point = Some(h13.riichi_point);
                        mixed_round_point = Some(h13.mixed_round_point);
                        waits_total = Some(h13.waits_total);
                        waits = h13
                            .waits
                            .iter()
                            .map(|w| WaitUi {
                                tile: w.tile.clone(),
                                left: w.left,
                                agari_rate: w.agari_rate,
                            })
                            .collect();
                    }
                }
                HandState::Discard14 => {
                    if let Some(h14) = &a.hand14 {
                        for cand in h14.maintain.iter().take(5) {
                            let risk = crate::analysis::tile::Tile34::from_mjai(&cand.discard)
                                .and_then(|t| a.mixed_risk.get(t.0 as usize).copied());
                            discard_options.push(DiscardOptionUi {
                                tile: cand.discard.clone(),
                                shanten: cand.result.shanten,
                                waits_total: cand.result.waits_total,
                                avg_agari_rate: cand.result.avg_agari_rate,
                                mixed_round_point: cand.result.mixed_round_point,
                                deal_in_risk: risk,
                            });
                        }
                        if let Some(first) = h14.maintain.first() {
                            is_furiten = first.result.is_furiten;
                            avg_agari_rate = Some(first.result.avg_agari_rate);
                            dama_point = Some(first.result.dama_point);
                            riichi_point = Some(first.result.riichi_point);
                            mixed_round_point = Some(first.result.mixed_round_point);
                            waits_total = Some(first.result.waits_total);
                            waits = first
                                .result
                                .waits
                                .iter()
                                .map(|w| WaitUi {
                                    tile: w.tile.clone(),
                                    left: w.left,
                                    agari_rate: w.agari_rate,
                                })
                                .collect();
                        }
                    }
                }
            }
        }

        let mut opponents = match (snap, analysis) {
            (Some(s), Some(a)) => a
                .opponents
                .iter()
                .map(|opp| {
                    let p = s.players.get(opp.seat as usize);
                    let score = p.map(|pl| pl.score).unwrap_or(25000);
                    let expected_point = estimate_opponent_point(s, opp.seat, opp.is_riichi);
                    OpponentUi {
                        seat: opp.seat,
                        relative_seat: relative_seat_label(s.our_seat, opp.seat, s.num_players),
                        score,
                        is_riichi: opp.is_riichi,
                        tenpai_rate: opp.tenpai_rate,
                        expected_point,
                    }
                })
                .collect(),
            (Some(s), None) => s
                .players
                .iter()
                .filter(|p| Some(p.seat) != s.our_seat)
                .map(|p| OpponentUi {
                    seat: p.seat,
                    relative_seat: relative_seat_label(s.our_seat, p.seat, s.num_players),
                    score: p.score,
                    is_riichi: p.riichi_declared,
                    tenpai_rate: 0.0,
                    expected_point: estimate_opponent_point(s, p.seat, p.riichi_declared),
                })
                .collect(),
            _ => Vec::new(),
        };
        if let Some(our) = our_seat {
            let np = num_players.max(3);
            opponents.sort_by_key(|o| (o.seat + np - our) % np);
        }

        HudPayload {
            platform: self.platform.subdir().to_string(),
            in_game,
            game_ended: self.game_ended,
            decision_seq: self.decision_seq,
            lobby_ws_id: self.lobby_ws_id,
            status: self.status.clone(),
            frames_seen: self.frames_seen,
            events_seen: self.events_seen,
            num_players,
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
            avg_agari_rate,
            dama_point,
            riichi_point,
            mixed_round_point,
            waits_total,
            waits,
            best_attack_discard,
            best_defence_discard,
            discard_options,
            bot_ready: self.mortal.is_some() || self.bot.is_some(),
            bot_forced: self.last_forced,
            model_name: self.model_name.clone(),
            bot_candidates: self.last_candidates.clone(),
            opponents,
        }
    }

    pub fn hud_json(&self) -> String {
        serde_json::to_string(&self.hud_payload()).unwrap_or_else(|_| "{}".to_string())
    }
}

fn platform_label(p: Platform) -> &'static str {
    match p {
        Platform::Majsoul => "雀魂",
        Platform::Tenhou => "天凤",
    }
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

fn bot_action_to_ui(act: BotAction, prob: f32) -> BotCandidateUi {
    let prob_pct = (prob * 100.0).clamp(0.0, 100.0);
    let make = |action: &str, tile: Option<String>, consumed: Vec<String>, tsumogiri: bool| {
        BotCandidateUi {
            action: action.into(),
            tile,
            consumed,
            prob_pct,
            tsumogiri,
            call_option_idx: None,
            call_option_count: 0,
        }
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
        BotAction::Kita => make("kita", Some("N".into()), Vec::new(), false),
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
        11 => "kita",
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

fn relative_seat_label(our_seat: Option<u8>, seat: u8, num_players: u8) -> String {
    let Some(our) = our_seat else {
        return format!("座{seat}");
    };
    let np = num_players.max(3);
    let rel = (seat + np - our) % np;
    if np == 3 {
        match rel {
            1 => "下家".into(),
            2 => "上家".into(),
            _ => format!("座{seat}"),
        }
    } else {
        match rel {
            1 => "下家".into(),
            2 => "对家".into(),
            3 => "上家".into(),
            _ => format!("座{seat}"),
        }
    }
}

/// Estimate an opponent's expected winning point based on riichi, melds, visible dora,
/// dealer (oya) status, and honba.
fn estimate_opponent_point(snap: &GameStateSnapshot, seat: u8, is_riichi: bool) -> i32 {
    let Some(p) = snap.players.get(seat as usize) else {
        return 5200;
    };

    // Count visible dora in opponent's melds & kita
    let dora_tiles: Vec<String> = snap
        .dora_markers
        .iter()
        .filter_map(|m| next_dora_tile(m))
        .collect();
    let mut visible_dora: u32 = 0;
    for meld in &p.melds {
        for t in &meld.tiles {
            if t.ends_with('r') {
                visible_dora += 1;
            }
            let norm = t.strip_suffix('r').unwrap_or(t);
            visible_dora += dora_tiles.iter().filter(|d| d.as_str() == norm).count() as u32;
        }
    }
    visible_dora += p.kita_tiles.len() as u32;

    let mut base = if is_riichi {
        let mut pt = RON_POINT_RIICHI;
        if p.double_riichi {
            pt *= 1.35;
        }
        if visible_dora > 0 {
            pt *= 1.3_f64.powi(visible_dora.min(4) as i32);
        }
        pt
    } else if !p.melds.is_empty() {
        open_ron_point_with_dora(visible_dora)
    } else {
        RON_POINT_DAMA
    };

    if seat == snap.oya {
        base *= 1.5;
    }

    // Cap at sanbaiman-level realistic estimate and add honba bonus
    let cap = if seat == snap.oya { 36000.0 } else { 24000.0 };
    let total = base.min(cap) + (snap.honba as f64) * 300.0;
    ((total / 100.0).round() as i32) * 100
}

fn next_dora_tile(indicator: &str) -> Option<String> {
    let base = indicator.strip_suffix('r').unwrap_or(indicator);
    Some(match base {
        "E" => "S".into(),
        "S" => "W".into(),
        "W" => "N".into(),
        "N" => "E".into(),
        "P" => "F".into(),
        "F" => "C".into(),
        "C" => "P".into(),
        s if s.len() == 2 => {
            let b = s.as_bytes();
            let next_num = if b[0] == b'9' { b'1' } else { b[0] + 1 };
            format!("{}{}", next_num as char, b[1] as char)
        }
        _ => return None,
    })
}
