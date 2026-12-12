//! `GameTracker` — observer-mode wrapper around `riichienv_core::state::GameState`.
//!
//! Subscribes to [`crate::event_bus::MjaiBus`], translates each
//! `schema::MjaiEvent` into a `riichienv` event, and feeds it through
//! `apply_mjai_event` so the engine maintains a live snapshot of the
//! game (hands, melds, river, scores, dora indicators, phase).
//!
//! # Lifecycle
//!
//! - On the first `StartGame`, a fresh `GameState` is constructed (the
//!   constructor calls `_initialize_round(0, round_wind=0, 0, 0, ...)`,
//!   so we get East 1 set up by default).
//! - On every subsequent `StartGame`, we drop and reconstruct — full
//!   reset, since `apply_mjai_event(StartGame)` only clears legal-action
//!   stale state and not scores/honba.
//! - All other events go through `apply_mjai_event`, which handles
//!   `StartKyoku` (round reset), tile draws/discards, melds, and round
//!   end.
//! - `MjaiEvent::None` (Akagi-only sentinel for bot replies) is skipped
//!   silently in `convert::to_riichienv`.
//!
//! # Concurrent access
//!
//! `spawn` returns an `Arc<Mutex<GameTracker>>` so future IPC commands
//! can pull a snapshot without going through a separate bus. The IPC
//! layer is intentionally not wired in this round — the tracker is
//! ready to be exposed when the frontend needs it.

use crate::game_state::convert;
use crate::game_state::score::evaluate_hora_4p;
use crate::game_state::snapshot::GameStateSnapshot;
use crate::schema::{HoraScoreInfo, MjaiEvent as AkagiEvent};
use anyhow::Result;
use riichienv_core::rule::GameRule;
use riichienv_core::state::legal_actions::GameStateLegalActions;
use riichienv_core::state::GameState;
use tracing::warn;

pub struct GameTracker {
    state: Option<GameState>,
    rule: GameRule,
    /// The bot's own seat, captured from `start_game.id`.
    our_seat: Option<u8>,
    /// Total events fed since process start. Useful for "is the bridge
    /// alive?" checks; not reset on game boundaries.
    pub events_seen: u64,
}

impl GameTracker {
    pub fn new() -> Self {
        Self {
            state: None,
            rule: GameRule::default_tenhou(),
            our_seat: None,
            events_seen: 0,
        }
    }

    /// Drive one event through the engine. `Ok(())` even when the event
    /// is a no-op (e.g. `MjaiEvent::None`) — the only error path is a
    /// JSON conversion failure, which means a malformed event.
    pub fn handle(&mut self, ev: &AkagiEvent) -> Result<()> {
        self.events_seen += 1;

        if let AkagiEvent::StartGame {
            id, num_players, ..
        } = ev
        {
            if *num_players == 3 {
                warn!("tracker: 3-player mahjong is not supported; ignoring match");
                self.state = None;
                self.our_seat = None;
                return Ok(());
            }
            self.state = Some(GameState::new(0, true, None, 0, self.rule));
            self.our_seat = *id;
        }

        // riichienv-core's `apply_mjai_event(Dahai)` pushes the tile onto
        // `discards` but leaves the parallel `discard_from_hand` /
        // `discard_is_riichi` arrays empty. Capture the bits we need
        // pre-apply so we can patch them on after.
        let dahai_patch = if let AkagiEvent::Dahai {
            actor, tsumogiri, ..
        } = ev
        {
            self.state.as_ref().and_then(|s| {
                let actor = *actor as usize;
                s.players
                    .get(actor)
                    .map(|p| (actor, !*tsumogiri, p.riichi_stage))
            })
        } else {
            None
        };

        let opponent_kakan = match (ev, self.our_seat) {
            (AkagiEvent::Kakan { actor, pai, .. }, Some(seat)) if *actor != seat => {
                Some((*actor, pai.clone(), seat))
            }
            _ => None,
        };

        let Some(ri) = convert::to_riichienv(ev)? else {
            return Ok(()); // Skipped (e.g. MjaiEvent::None).
        };

        if let Some(s) = self.state.as_mut() {
            // MJAI replay does not derive double riichi or the replacement-draw flag.
            match ev {
                AkagiEvent::Reach { actor, .. } => {
                    let uninterrupted = s.players.iter().all(|p| p.melds.is_empty());
                    if let Some(p) = s.players.get_mut(*actor as usize) {
                        p.double_riichi_declared = uninterrupted && p.discards.is_empty();
                    }
                }
                AkagiEvent::Ankan { .. }
                | AkagiEvent::Kakan { .. }
                | AkagiEvent::Daiminkan { .. } => {
                    s.is_after_kan = true;
                }
                AkagiEvent::Tsumo { .. } => {
                    s.is_rinshan_flag = std::mem::take(&mut s.is_after_kan);
                }
                _ => {}
            }
            s.apply_mjai_event(ri);
            if let Some((actor, tedashi, was_riichi_commit)) = dahai_patch {
                if let Some(p) = s.players.get_mut(actor) {
                    let n = p.discards.len();
                    if p.discard_from_hand.len() < n {
                        p.discard_from_hand.push(tedashi);
                    }
                    if p.discard_is_riichi.len() < n {
                        p.discard_is_riichi.push(was_riichi_commit);
                    }
                    if was_riichi_commit && p.riichi_declaration_index.is_none() {
                        p.riichi_declaration_index = Some(n - 1);
                    }
                }
            }
            apply_ippatsu_patch_4p(s, ev);
            if let Some((actor, target)) = meld_target(ev) {
                if let Some(m) = s.players.get_mut(actor).and_then(|p| p.melds.last_mut()) {
                    m.from_who = target;
                }
            }
            if let Some((actor, pai, seat)) = &opponent_kakan {
                super::chankan::open_on_kakan(s, *actor, pai, *seat);
            }
        }
        Ok(())
    }

    /// Snapshot of the current state. Returns `None` if no game has
    /// started yet.
    pub fn snapshot(&self) -> Option<GameStateSnapshot> {
        self.state
            .as_ref()
            .map(|s| GameStateSnapshot::from_state(s, self.our_seat))
    }

    /// The captured observer seat, or `None` if no `start_game.id` arrived.
    pub fn our_seat(&self) -> Option<u8> {
        self.our_seat
    }

    /// `Some(4)` if a 4-player game is in progress.
    pub fn num_players(&self) -> Option<u8> {
        self.state.as_ref().map(|_| 4)
    }

    /// Score a hypothetical hora by `actor` against the live 4-player engine state.
    pub fn evaluate_hora(&self, actor: u8, is_tsumo: bool) -> Option<HoraScoreInfo> {
        self.state
            .as_ref()
            .and_then(|s| evaluate_hora_4p(s, actor, is_tsumo))
    }

    /// Borrow the live 4-player engine state.
    pub fn state(&self) -> Option<&GameState> {
        self.state.as_ref()
    }

    pub fn our_seat_can_act(&self) -> Option<bool> {
        let seat = self.our_seat?;
        let s = self.state.as_ref()?;
        let legals = s._get_legal_actions_internal(seat);
        Some(is_decision(&legals))
    }
}

/// Whether a legal-action set is a choice our seat has to make.
///
/// Two sets are not. An empty one, obviously — the turn belongs to someone
/// else. And exactly `[Pass]`: the engine hands a `Pass` to every seat while
/// it is in its response phase, including the seats with nothing to claim,
/// so a lone pass is the engine saying "not yours" rather than offering a
/// decline.
fn is_decision(legals: &[riichienv_core::action::Action]) -> bool {
    legals
        .iter()
        .any(|a| a.action_type != riichienv_core::action::ActionType::Pass)
}

impl Default for GameTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// `(actor, target)` for the open melds that claim another seat's discard
/// (pon / chi / daiminkan), as `(seat index, discarder seat)`. Returns `None`
/// for every other event, including ankan / kakan (no external claim).
///
/// riichienv-core 0.4.8's `apply_mjai_event` ignores the mjai `target` field
/// and stores these melds with `from_who = -1`, which `mahgen_view::call_side`
/// treats as a kamicha default — so every open meld would render rotated to the
/// left regardless of who was called. The tracker re-applies `target` after
/// the event so the meld points at the real discarder.
fn meld_target(ev: &AkagiEvent) -> Option<(usize, i8)> {
    match ev {
        AkagiEvent::Pon { actor, target, .. }
        | AkagiEvent::Chi { actor, target, .. }
        | AkagiEvent::Daiminkan { actor, target, .. } => Some((*actor as usize, *target as i8)),
        _ => None,
    }
}

/// Maintain `players[].ippatsu_cycle` on the replay path.
///
/// `apply_mjai_event(ReachAccepted)` in riichienv-core 0.4.8 leaves
/// `ippatsu_cycle` untouched (only the live-engine `_accept_riichi` sets it
/// to `true`). Without this patch, ippatsu is never detected when scoring
/// against the tracker state — e.g. `evaluate_hora_4p` would miss the +1 han
/// and the frontend's "+N points" display under-reports a riichi-ippatsu
/// hand by exactly one fan band.
///
/// We mirror the live-engine ippatsu lifecycle:
/// - `ReachAccepted`: open the window for the actor.
/// - Any call (`Chi`/`Pon`/`Daiminkan`/`Ankan`/`Kakan`): close every player's
///   window (calls break ippatsu globally).
/// - `Dahai`: close the discarder's window. The actor's reach-tile dahai
///   fires *before* `ReachAccepted`, so this clear is a no-op on that one
///   event; on every subsequent own dahai (the player didn't tsumo on their
///   next own draw) it correctly retires the window.
fn apply_ippatsu_patch_4p(s: &mut GameState, ev: &AkagiEvent) {
    match ev {
        AkagiEvent::ReachAccepted { actor } => {
            if let Some(p) = s.players.get_mut(*actor as usize) {
                p.ippatsu_cycle = true;
            }
        }
        AkagiEvent::Dahai { actor, .. } => {
            if let Some(p) = s.players.get_mut(*actor as usize) {
                p.ippatsu_cycle = false;
            }
        }
        AkagiEvent::Chi { .. }
        | AkagiEvent::Pon { .. }
        | AkagiEvent::Daiminkan { .. }
        | AkagiEvent::Ankan { .. }
        | AkagiEvent::Kakan { .. } => {
            for p in &mut s.players {
                p.ippatsu_cycle = false;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
