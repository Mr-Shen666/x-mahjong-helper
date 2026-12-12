//! Decode reconnect history and publish only its final decision window.

use super::{parser, MajsoulBridge};
use crate::schema::MjaiEvent;
use serde_json::Value as JsonValue;
use std::time::{Duration, Instant};
use tracing::{info, warn};

impl MajsoulBridge {
    /// Replay a `GameRestore` carried by a `.lq.FastTest.syncGame` /
    /// `.lq.FastTest.enterGame` response. Majsoul sends this right after
    /// `authGame` when a client reconnects to an in-progress match;
    /// `game_restore.actions[]` is the full action log of the current kyoku
    /// (from `ActionNewRound` up to the present moment). Replaying each action
    /// through the normal per-action path rebuilds the mjai stream so the
    /// engine / bot / UI recover the in-progress hand.
    ///
    /// Each entry is an `ActionPrototype { name, data, step }`. Unlike the live
    /// `.lq.ActionPrototype` notify, the embedded `data` is plain base64
    /// protobuf with no XOR. Once decoded, both paths call `apply_action`
    /// so pending riichi and dora state carry over into live play.
    ///
    /// No `start_game` is emitted — the preceding `authGame` already did that
    /// (the single reset point for the downstream tracker / bot / autoplay). The
    /// leading `ActionMJStart` has no handler and is a no-op, as is any other
    /// unrecognised action. The `snapshot` field is intentionally ignored;
    /// replaying the actions reconstructs the full state.
    pub(super) fn handle_game_restore(&mut self, payload: &JsonValue) -> Vec<MjaiEvent> {
        let is_end = payload
            .get("is_end")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let step = payload.get("step").and_then(JsonValue::as_u64);
        let actions = payload
            .pointer("/game_restore/actions")
            .and_then(JsonValue::as_array);
        let Some(actions) = actions.filter(|a| !a.is_empty()) else {
            // First-entry `enterGame` (or a finished game) carries no replay
            // actions — nothing to reconstruct.
            info!(
                target: "akagi::bridge::majsoul",
                "GameRestore with no actions to replay (step={step:?} is_end={is_end})"
            );
            return Vec::new();
        };
        info!(
            target: "akagi::bridge::majsoul",
            "replaying {} GameRestore actions (step={step:?} is_end={is_end})",
            actions.len()
        );

        // Replayed operations must not clobber the live budget slot with
        // historical windows; only the final state of the replay matters.
        let mut final_budget = None;

        let mut events = Vec::new();
        for action in actions {
            let Some(name) = action.get("name").and_then(JsonValue::as_str) else {
                warn!(
                    target: "akagi::bridge::majsoul",
                    "GameRestore action missing name: {action}"
                );
                continue;
            };
            let Some(b64) = action.get("data").and_then(JsonValue::as_str) else {
                warn!(
                    target: "akagi::bridge::majsoul",
                    "GameRestore action {name} missing data string"
                );
                continue;
            };
            let decoded = match parser::decode_restore_action(name, b64) {
                Ok(decoded) => decoded,
                Err(e) => {
                    warn!(
                        target: "akagi::bridge::majsoul",
                        "failed to decode GameRestore action {name}: {e:#}"
                    );
                    continue;
                }
            };
            final_budget = self.extract_budget(name, &decoded);
            events.extend(self.apply_action(name, &decoded));
        }

        // Commit the decision window left open at the end of the replay
        // (if any), backdating `opened_at` by the server-reported time
        // already consumed in that window. The unit of
        // `passed_waiting_time` is not confirmed (observed values 13–60);
        // seconds is assumed. Over-estimating elapsed time only makes the
        // delay model act sooner — it can never cause an overtime.
        let passed = payload
            .pointer("/game_restore/passed_waiting_time")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        let committed = final_budget.map(|mut b| {
            b.opened_at = Instant::now()
                .checked_sub(Duration::from_secs(passed))
                .unwrap_or_else(Instant::now);
            b
        });
        self.publish_action_budget(committed);
        events
    }
}
