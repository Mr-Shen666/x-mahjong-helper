use super::*;
use crate::autoplay::budget::{BudgetSource, TimeBudget};
use std::time::Instant;

/// Full `.lq.FastTest.syncGame` response captured from a real mid-game
/// reconnect (4p; our account at seat 3; 32 replay actions; East-1, no
/// melds/riichi/kan). This is exactly the JSON the parser produces for the
/// response — each action `data` is still base64 (decoded during replay).
const SYNC_GAME_SAMPLE: &str = r#"{"game_restore":{"actions":[{"data":"","name":"ActionMJStart","step":0},{"data":"CAAQABgAIgI0cCICMW0iAjNwIgI0eiICN3oiAjZ6IgIwcCICM3MiAjBtIgI0cyICMXMiAjlzIgIyejIMqMMBqMMBqMMBqMMBQABYAGhFcgIxenoCCAB6AggBegIIAnoCCAOaAUA1NWQ2NzQ3MTRjNjAzODFhNGJjOTJmYzBmOWIwNWVjNDU4OWZlMzI0NTQ4OWVmOGY3NTc5NTVmMzIzZWIzZTE1qgFAYzFmNmY1YTQwOGFjMzgyZGEyZGE1MTA3OTUzYmUzYTg1N2M5OTdmNGNkMjg2M2JlZjczY2M3ZjE3MDllMDA4Mw==","name":"ActionNewRound","step":1},{"data":"CAASAjR6GAAoADAASAA=","name":"ActionDiscardTile","step":2},{"data":"CAEYRDgA","name":"ActionDealTile","step":3},{"data":"CAESAjJwGAAoATAASAA=","name":"ActionDiscardTile","step":4},{"data":"CAIYQzgA","name":"ActionDealTile","step":5},{"data":"CAISAjlwGAAoADAASAA=","name":"ActionDiscardTile","step":6},{"data":"CAMSAjdwGEIiDAgDEgIIASAAKOCnEjgA","name":"ActionDealTile","step":7},{"data":"CAMSAjd6GAAoADAASAA=","name":"ActionDiscardTile","step":8},{"data":"CAAYQTgA","name":"ActionDealTile","step":9},{"data":"CAASAjN6GAAoATAASAA=","name":"ActionDiscardTile","step":10},{"data":"CAEYQDgA","name":"ActionDealTile","step":11},{"data":"CAESAjR6GAAoADAASAA=","name":"ActionDiscardTile","step":12},{"data":"CAIYPzgA","name":"ActionDealTile","step":13},{"data":"CAISAjRwGAAiEwgDEgkIAhIFM3B8MHAgACjgpxIoATAASAA=","name":"ActionDiscardTile","step":14},{"data":"CAMSAjZ6GD4iDAgDEgIIASAAKOCnEjgA","name":"ActionDealTile","step":15},{"data":"CAMSAjR6GAAoADAASAA=","name":"ActionDiscardTile","step":16},{"data":"CAAYPTgA","name":"ActionDealTile","step":17},{"data":"CAASAjV6GAAoADAASAA=","name":"ActionDiscardTile","step":18},{"data":"CAEYPDgA","name":"ActionDealTile","step":19},{"data":"CAESAjNzGAAoATAASAA=","name":"ActionDiscardTile","step":20},{"data":"CAIYOzgA","name":"ActionDealTile","step":21},{"data":"CAISAjlzGAAoADAASAA=","name":"ActionDiscardTile","step":22},{"data":"CAMSAjRtGDoiDAgDEgIIASAAKOCnEjgA","name":"ActionDealTile","step":23},{"data":"CAMSAjFtGAAoADAASAA=","name":"ActionDiscardTile","step":24},{"data":"CAAYOTgA","name":"ActionDealTile","step":25},{"data":"CAASAjd6GAAoADAASAA=","name":"ActionDiscardTile","step":26},{"data":"CAEYODgA","name":"ActionDealTile","step":27},{"data":"CAESAjZ6GAAiEwgDEgkIAxIFNnp8NnogACjgpxIoADAASAA=","name":"ActionDiscardTile","step":28},{"data":"CAIYNzgA","name":"ActionDealTile","step":29},{"data":"CAISAjF6GAAoADAASAA=","name":"ActionDiscardTile","step":30},{"data":"CAMSAjdzGDYiDAgDEgIIASAAKOCnEjgA","name":"ActionDealTile","step":31}],"game_state":1,"last_pause_time_ms":0,"passed_waiting_time":16,"start_time":0},"is_end":false,"step":32}"#;

/// Resolve the bridge to seat 3 / 4 players via a real authGame exchange,
/// matching `SYNC_GAME_SAMPLE` (our account_id 12345 sits at `seat_list[3]`).
fn seated_for_sample() -> MajsoulBridge {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 12345 })));
    bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "players": [{ "account_id": 12345, "nickname": "player_a" }],
            "seat_list": [10u64, 20, 30, 12345u64],
        }),
    ));
    assert_eq!(bridge.seat, Some(3));
    assert_eq!(bridge.num_players, 4);
    bridge
}

/// A `.lq.FastTest.syncGame` response replays the whole in-progress kyoku
/// through the normal conversion path, rebuilding the mjai stream. Regression
/// for mid-game reconnect recovery (issue #147).
#[test]
fn sync_game_replays_in_progress_kyoku() {
    let mut bridge = seated_for_sample();
    let payload: JsonValue = serde_json::from_str(SYNC_GAME_SAMPLE).unwrap();
    let events = bridge.dispatch(&resp(METHOD_SYNC_GAME, payload));

    // 1 start_kyoku + 16 tsumo (dealer's opening draw + 15 draws) + 15 dahai.
    assert_eq!(events.len(), 32, "unexpected replay event count");

    // The replay must NOT emit start_game — that belongs to the preceding
    // authGame (the single downstream reset point).
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MjaiEvent::StartGame { .. })),
        "replay must not emit start_game"
    );
    // Exactly one start_kyoku, and it is the very first event.
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, MjaiEvent::StartKyoku { .. }))
            .count(),
        1
    );
    match &events[0] {
        MjaiEvent::StartKyoku {
            bakaze,
            kyoku,
            oya,
            honba,
            kyotaku,
            num_players,
            tehais,
            ..
        } => {
            assert_eq!(bakaze.as_str(), "E");
            assert_eq!(*kyoku, 1);
            assert_eq!(*oya, 0);
            assert_eq!(*honba, 0);
            assert_eq!(*kyotaku, 0);
            assert_eq!(*num_players, 4);
            // Our seat-3 tehai is fully known (13 real tiles, no "?"); the
            // restore actions decoded WITHOUT the XOR step.
            assert_eq!(tehais[3].len(), TEHAI_SIZE);
            assert!(tehais[3].iter().all(|t| t != UNKNOWN_TILE));
            // Opponents' hands stay hidden.
            assert!(tehais[0].iter().all(|t| t == UNKNOWN_TILE));
        }
        other => panic!("expected StartKyoku first, got {other:?}"),
    }
    // Dealer's opening draw is unknown to us.
    assert!(matches!(&events[1], MjaiEvent::Tsumo { actor: 0, pai } if pai == "?"));
    // First discard: seat 0 cuts 4z (= mjai "N"), tedashi.
    assert!(
        matches!(&events[2], MjaiEvent::Dahai { actor: 0, pai, tsumogiri: false } if pai == "N")
    );
    // Our own draw (step 7) carries the real tile 7p.
    assert!(events
        .iter()
        .any(|e| matches!(e, MjaiEvent::Tsumo { actor: 3, pai } if pai == "7p")));
    // Replay ends on our latest draw (step 31): 7s, known.
    assert!(matches!(events.last().unwrap(), MjaiEvent::Tsumo { actor: 3, pai } if pai == "7s"));

    let dahai = events
        .iter()
        .filter(|e| matches!(e, MjaiEvent::Dahai { .. }))
        .count();
    let tsumo = events
        .iter()
        .filter(|e| matches!(e, MjaiEvent::Tsumo { .. }))
        .count();
    assert_eq!(dahai, 15);
    assert_eq!(tsumo, 16);
}

/// A riichi declared on the LAST replayed action leaves `reach_accepted`
/// pending; it must be drained (prepended) onto the first subsequent *live*
/// action — identical to live semantics, proving the replay loop carries
/// `pending_reach_accepted` across the replay→live boundary.
#[test]
fn game_restore_riichi_drains_on_next_live_action() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);

    // GameRestore whose only action is a riichi discard by seat 1
    // (ActionDiscardTile{seat:1, tile:"5p", is_liqi:true}, plain base64).
    let restore = resp(
        METHOD_SYNC_GAME,
        json!({
            "game_restore": {
                "actions": [
                    { "name": "ActionDiscardTile", "data": "CAESAjVwGAE=", "step": 1 }
                ]
            },
            "is_end": false,
            "step": 2
        }),
    );
    let events = bridge.dispatch(&restore);
    assert!(matches!(&events[0], MjaiEvent::Reach { actor: 1, pai } if pai.is_none()));
    assert!(matches!(&events[1], MjaiEvent::Dahai { actor: 1, pai, .. } if pai == "5p"));
    assert_eq!(bridge.pending_reach_accepted, Some(1));

    // First live action after the replay drains the queued reach_accepted.
    let live = bridge.dispatch(&action_msg("ActionDealTile", json!({ "seat": 2 })));
    assert!(matches!(&live[0], MjaiEvent::ReachAccepted { actor: 1 }));
    assert!(matches!(&live[1], MjaiEvent::Tsumo { actor: 2, pai } if pai == "?"));
    assert_eq!(bridge.pending_reach_accepted, None);
}

/// A first-entry `.lq.FastTest.enterGame` (or any response) with no replay
/// actions is a no-op — no events, no panic.
#[test]
fn enter_game_empty_restore_is_noop() {
    let mut bridge = seated_for_sample();
    // Empty actions array.
    let empty = bridge.dispatch(&resp(
        METHOD_ENTER_GAME,
        json!({ "game_restore": { "actions": [] }, "is_end": false, "step": 0 }),
    ));
    assert!(empty.is_empty());
    // Only the leading ActionMJStart (no handler) → still nothing.
    let mj_start_only = bridge.dispatch(&resp(
        METHOD_ENTER_GAME,
        json!({
            "game_restore": {
                "actions": [{ "name": "ActionMJStart", "data": "", "step": 0 }]
            }
        }),
    ));
    assert!(mj_start_only.is_empty());
    // Missing game_restore entirely.
    let missing = bridge.dispatch(&resp(METHOD_ENTER_GAME, json!({ "is_end": false })));
    assert!(missing.is_empty());
}

fn budget_bridge(seat: Actor) -> (MajsoulBridge, crate::autoplay::budget::SharedTimeBudget) {
    let slot = crate::autoplay::budget::new_shared();
    let mut bridge = MajsoulBridge::new(None, None).with_time_budget(Some(slot.clone()));
    bridge.seat = Some(seat);
    (bridge, slot)
}

/// An operation list addressed to our seat fills the shared budget
/// slot with the wire values (milliseconds).
#[test]
fn budget_written_from_our_seat_operation() {
    let (mut bridge, slot) = budget_bridge(2);
    bridge.dispatch(&action_msg(
        "ActionDealTile",
        json!({
            "seat": 2,
            "tile": "1m",
            "operation": { "seat": 2, "time_fixed": 5000, "time_add": 20000 },
        }),
    ));
    let b = slot.read().unwrap().expect("budget must be written");
    assert_eq!(b.fixed_ms, 5000);
    assert_eq!(b.add_ms, 20000);
    assert_eq!(b.source, crate::autoplay::budget::BudgetSource::DealTile);
    assert!(b.elapsed_ms() < 1000, "opened_at must be fresh");
}

/// An action with no operation list closes the window: the slot is
/// cleared, not left holding the previous window's budget.
#[test]
fn budget_cleared_when_no_operation() {
    let (mut bridge, slot) = budget_bridge(2);
    bridge.dispatch(&action_msg(
        "ActionDealTile",
        json!({
            "seat": 2,
            "tile": "1m",
            "operation": { "seat": 2, "time_fixed": 5000, "time_add": 0 },
        }),
    ));
    assert!(slot.read().unwrap().is_some());

    // Another seat draws; no operation for us. `operation` arrives as
    // JSON null on such frames (skip_default_fields(false)).
    bridge.dispatch(&action_msg(
        "ActionDealTile",
        json!({ "seat": 0, "tile": "", "operation": null }),
    ));
    assert!(
        slot.read().unwrap().is_none(),
        "slot must be cleared when no window is open"
    );
}

/// Defensive: an operation list addressed to a different seat (the
/// server never sends these today) must not be treated as our budget.
#[test]
fn budget_ignores_other_seat_operation() {
    let (mut bridge, slot) = budget_bridge(2);
    bridge.dispatch(&action_msg(
        "ActionDealTile",
        json!({
            "seat": 1,
            "tile": "",
            "operation": { "seat": 1, "time_fixed": 5000, "time_add": 0 },
        }),
    ));
    assert!(slot.read().unwrap().is_none());
}

/// Regression: a `GameRestore` replay must not clobber the live slot
/// with each historical window. Only the window still open at the end
/// of the replay is committed, with `opened_at` backdated by
/// `passed_waiting_time` so the delay model knows how much of the
/// window is already gone.
///
/// `SYNC_GAME_SAMPLE`'s final action (step 31) is our seat-3 draw
/// carrying `operation { seat: 3, time_fixed: 300000 }`, and the
/// restore reports `passed_waiting_time: 16`.
#[test]
fn game_restore_commits_only_final_window_backdated() {
    let slot = crate::autoplay::budget::new_shared();
    let mut bridge = seated_for_sample().with_time_budget(Some(slot.clone()));

    // Pretend a stale window from before the disconnect is in the slot.
    *slot.write().unwrap() = Some(TimeBudget {
        fixed_ms: 1,
        add_ms: 1,
        opened_at: Instant::now(),
        source: BudgetSource::DiscardTile,
    });

    let payload: JsonValue = serde_json::from_str(SYNC_GAME_SAMPLE).unwrap();
    bridge.dispatch(&resp(METHOD_SYNC_GAME, payload));

    let b = slot
        .read()
        .unwrap()
        .expect("final window must be committed");
    assert_eq!(b.fixed_ms, 300_000, "wire value of the final window");
    assert_eq!(b.source, BudgetSource::DealTile);
    assert!(
        b.elapsed_ms() >= 16_000,
        "opened_at must be backdated by passed_waiting_time (got {}ms)",
        b.elapsed_ms()
    );
    // A subsequent live action must immediately replace the replay window.
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({"seat":3, "tile":"7s"}),
    ));
    assert!(slot.read().unwrap().is_none());
}

/// Regression: chankan / babei windows (`ActionAnGangAddGang`,
/// `ActionBaBei`) carry an operation too — they must fill the slot,
/// not fall through and clear it.
#[test]
fn budget_covers_kan_and_babei_windows() {
    let (mut bridge, slot) = budget_bridge(2);
    bridge.dispatch(&action_msg(
        "ActionAnGangAddGang",
        json!({
            "seat": 0,
            "tiles": "1m",
            "type": 2,
            "operation": { "seat": 2, "time_fixed": 5000, "time_add": 0 },
        }),
    ));
    let b = slot
        .read()
        .unwrap()
        .expect("chankan window must fill the slot");
    assert_eq!(
        b.source,
        crate::autoplay::budget::BudgetSource::AnGangAddGang
    );
}

/// Regression: `time_fixed == 0` has unknown semantics (possibly an
/// unlimited room) — treat as no budget instead of creating a
/// zero-width window that floors every delay.
#[test]
fn budget_zero_fixed_time_means_no_budget() {
    let (mut bridge, slot) = budget_bridge(2);
    bridge.dispatch(&action_msg(
        "ActionDealTile",
        json!({
            "seat": 2,
            "tile": "1m",
            "operation": { "seat": 2, "time_fixed": 0, "time_add": 20000 },
        }),
    ));
    assert!(slot.read().unwrap().is_none());
}

/// New-game boundaries clear the slot: authGame response and
/// NotifyGameEndResult.
#[test]
fn budget_cleared_at_game_boundaries() {
    let (mut bridge, slot) = budget_bridge(2);
    bridge.dispatch(&action_msg(
        "ActionDealTile",
        json!({
            "seat": 2,
            "tile": "1m",
            "operation": { "seat": 2, "time_fixed": 5000, "time_add": 0 },
        }),
    ));
    assert!(slot.read().unwrap().is_some());
    bridge.dispatch(&ParsedMessage {
        msg_type: MessageType::Notify,
        msg_id: None,
        method_name: Arc::from(METHOD_NOTIFY_GAME_END_RESULT),
        payload: json!({ "result": {} }),
    });
    assert!(slot.read().unwrap().is_none());
}

#[test]
fn unseated_actions_and_replay_preserve_another_flows_window() {
    let (mut playing, slot) = budget_bridge(2);
    playing.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({
            "seat": 2, "tile": "1m", "operation": {"seat": 2, "time_fixed": 5000}
        }),
    ));
    let before = slot.read().unwrap().unwrap();
    let mut other = MajsoulBridge::new(None, None).with_time_budget(Some(slot.clone()));
    other.dispatch(&action_msg(ACTION_DEAL_TILE, json!({"seat": 1})));
    assert_eq!(slot.read().unwrap().unwrap().opened_at, before.opened_at);
    other.dispatch(&resp(
        METHOD_SYNC_GAME,
        serde_json::from_str(SYNC_GAME_SAMPLE).unwrap(),
    ));
    assert_eq!(slot.read().unwrap().unwrap().opened_at, before.opened_at);
}
