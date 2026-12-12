mod hud;
mod prism;
mod wire;

pub use hud::{BotCandidateUi, HudPayload, WaitUi};
use wire::WireOp;

use crate::analysis::{shanten::shanten_from_counts, snapshot_adapter::hand_from_tehai};
use crate::bridge::{Bridge, Direction, MajsoulBridge};
use crate::game_state::{
    score::{OfferedWin, WaitScoreCache},
    snapshot::GameStateSnapshot,
    tracker::GameTracker,
};
use crate::hud_rules::HudRules;
use crate::schema::MjaiEvent;
use std::collections::HashMap;
use tracing::debug;

pub struct HelperSession {
    /// Independent protocol bridge per WebSocket flow id (prevents Lobby WS and Game WS
    /// message ids from colliding in MajsoulBridge).
    bridges: HashMap<u32, Box<dyn Bridge>>,
    tracker: GameTracker,
    hud_rules: Option<HudRules>,
    prism: prism::PrismState,
    last_snapshot: Option<GameStateSnapshot>,
    wait_cache: std::cell::RefCell<WaitScoreCache>,
    offered_win: Option<OfferedWin>,
    last_shanten: Option<i8>,
    wire_ops: Vec<WireOp>,
    lobby_ws_id: Option<u32>,
    client_version_string: String,
    game_ended: bool,
    pending_match: Option<(u32, u64)>,
    match_queuing: bool,
    frames_seen: u64,
    events_seen: u64,
    status: String,
}

impl Default for HelperSession {
    fn default() -> Self {
        Self::new()
    }
}

impl HelperSession {
    pub fn new() -> Self {
        Self {
            bridges: HashMap::new(),
            tracker: GameTracker::new(),
            hud_rules: None,
            prism: Default::default(),
            last_snapshot: None,
            wait_cache: Default::default(),
            offered_win: None,
            last_shanten: None,
            wire_ops: Vec::new(),
            lobby_ws_id: None,
            client_version_string: String::new(),
            game_ended: false,
            pending_match: None,
            match_queuing: false,
            frames_seen: 0,
            events_seen: 0,
            status: "等待雀魂国服四人麻将对局…".to_string(),
        }
    }

    pub fn set_prism_ready(&mut self, ready: bool) {
        self.prism.set_ready(ready);
        if !ready {
            self.status = "Epsilon-Prism v760 不可用".to_string();
        } else if self.hud_rules.is_some() {
            self.status = "Epsilon-Prism v760 已就绪".to_string();
        }
    }

    pub fn take_prism_events(&mut self) -> String {
        self.prism.take_events(self.tracker.our_seat())
    }

    pub fn submit_prism_candidates(&mut self, json: &str, forced: bool) -> String {
        self.prism.submit(json, forced, &self.wire_ops);
        self.hud_json()
    }

    pub fn reset(&mut self) {
        let ready = self.prism.ready;
        *self = Self::new();
        self.prism.ready = ready;
    }

    /// Feed a raw WebSocket frame captured from the Android WebView for a specific WebSocket `ws_id`.
    /// Returns `true` if the HUD state changed and the UI should re-render.
    pub fn feed_frame(&mut self, ws_id: u32, direction: Direction, data: &[u8]) -> bool {
        self.frames_seen += 1;
        let parsed = {
            let bridge = self
                .bridges
                .entry(ws_id)
                .or_insert_with(|| Box::new(MajsoulBridge::new(None, None)));
            bridge.parse(direction, data)
        };

        let (wire_win, hud_changed) = match parsed.parsed.as_ref() {
            Some(pf) => self.observe_parsed_frame(ws_id, pf),
            None => (None, false),
        };

        if parsed.events.is_empty() {
            return hud_changed;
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

    fn process_mjai_event(&mut self, ev: MjaiEvent, wire_win: Option<bool>) -> bool {
        self.events_seen += 1;
        self.prism.observe(&ev);
        let was_ippatsu = self
            .tracker
            .our_seat()
            .and_then(|seat| self.tracker.state()?.players.get(seat as usize))
            .is_some_and(|p| p.ippatsu_cycle);
        self.offered_win = None;

        if let MjaiEvent::StartGame {
            id, num_players, ..
        } = &ev
        {
            self.wait_cache = Default::default();
            self.last_shanten = None;
            self.wire_ops.clear();
            self.game_ended = false;
            self.pending_match = None;
            self.match_queuing = false;

            if *num_players == 3 {
                self.hud_rules = None;
                self.last_snapshot = None;
                self.status = "仅支持四人麻将".to_string();
                let _ = self.tracker.handle(&ev);
                return false;
            }

            if let Some(seat) = *id {
                self.hud_rules = Some(HudRules::new(seat));
                self.status = if self.prism.ready {
                    format!("Epsilon-Prism v760 已就绪 (座位{seat})")
                } else {
                    "Epsilon-Prism v760 未就绪".to_string()
                };
            } else {
                self.hud_rules = None;
                self.status = "观战模式".to_string();
            }
        }

        if let MjaiEvent::EndGame { reason, .. } = &ev {
            self.wire_ops.clear();
            self.game_ended = *reason == crate::schema::GameEndReason::Confirmed;
            self.pending_match = None;
            self.match_queuing = false;
            self.status = "对局已结束".to_string();
        }

        if let MjaiEvent::StartKyoku { num_players, .. } = &ev {
            self.wait_cache = Default::default();
            self.game_ended = false;
            self.pending_match = None;
            self.match_queuing = false;
            if *num_players == 3 {
                self.hud_rules = None;
                self.last_snapshot = None;
                self.status = "仅支持四人麻将".to_string();
                return false;
            }
        }

        if let Err(e) = self.tracker.handle(&ev) {
            debug!("GameTracker handle error: {e:#}");
        }

        // Mid-game reconnect / resume guard (4p only)
        if matches!(ev, MjaiEvent::StartKyoku { .. }) && self.hud_rules.is_none() {
            if let Some(seat) = self.tracker.our_seat() {
                let mut adapter = HudRules::new(seat);
                let synth = MjaiEvent::StartGame {
                    names: vec![String::new(); 4],
                    kyoku_first: None,
                    aka_flag: Some(true),
                    id: Some(seat),
                    num_players: 4,
                    game_meta: None,
                };
                adapter.feed(&synth);
                self.hud_rules = Some(adapter);
            }
        }

        if let Some(rules) = self.hud_rules.as_mut() {
            if !rules.feed(&ev) && is_own_action(&ev, rules.seat()) {
                self.wire_ops.clear();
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
                    || self.hud_rules.as_ref().is_some_and(|m| m.can_win(tsumo));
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

pub(super) fn strip_aka(tile: &str) -> &str {
    tile.strip_suffix('r').unwrap_or(tile)
}

#[cfg(test)]
mod tests;
