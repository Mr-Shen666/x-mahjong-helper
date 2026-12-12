use super::*;

/// Other player's draw — server omits the tile field. We must emit
/// tsumo with pai = "?" rather than fabricating one.
#[test]
fn action_deal_tile_other_player_uses_unknown() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(
        ACTION_DEAL_TILE,
        json!({ "left_tile_count": 68, "seat": 1 }),
    );
    let events = bridge.dispatch(&msg);
    assert_eq!(events.len(), 1);
    match &events[0] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 1);
            assert_eq!(pai, "?");
        }
        other => panic!("expected Tsumo, got {other:?}"),
    }
}

/// Our own draw — server tells us the actual tile, mapped through
/// `ms_to_mjai`.
#[test]
fn action_deal_tile_self_uses_real_tile() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(
        ACTION_DEAL_TILE,
        json!({ "left_tile_count": 67, "seat": 2, "tile": "0p" }),
    );
    let events = bridge.dispatch(&msg);
    match &events[0] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 2);
            assert_eq!(pai, "5pr"); // 0p → red five
        }
        other => panic!("expected Tsumo, got {other:?}"),
    }
}

/// Even if the server somehow includes a tile addressed to a different
/// seat, we must not leak it — mjai sees `"?"` for non-self draws.
#[test]
fn action_deal_tile_ignores_tile_for_other_seat() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(ACTION_DEAL_TILE, json!({ "seat": 1, "tile": "5m" }));
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 1);
            assert_eq!(pai, "?");
        }
        other => panic!("expected Tsumo, got {other:?}"),
    }
}

/// Dealer's first discard: Majsoul omits the seat field (default 0).
/// `moqie` is also absent → tsumogiri = false.
#[test]
fn action_discard_tile_first_discard_defaults_to_seat_zero() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(ACTION_DISCARD_TILE, json!({ "tile": "9s" }));
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Dahai {
            actor,
            pai,
            tsumogiri,
        } => {
            assert_eq!(*actor, 0);
            assert_eq!(pai, "9s");
            assert!(!*tsumogiri);
        }
        other => panic!("expected Dahai, got {other:?}"),
    }
}

/// Tsumogiri (`moqie: true`) — drawn-and-immediately-discarded.
#[test]
fn action_discard_tile_tsumogiri_propagates() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(
        ACTION_DISCARD_TILE,
        json!({ "moqie": true, "seat": 1, "tile": "4z" }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Dahai {
            actor,
            pai,
            tsumogiri,
        } => {
            assert_eq!(*actor, 1);
            assert_eq!(pai, "N"); // 4z → N (north)
            assert!(*tsumogiri);
        }
        other => panic!("expected Dahai, got {other:?}"),
    }
}

/// Discard with `moqie:false` explicit — `tsumogiri` must be false.
#[test]
fn action_discard_tile_explicit_non_tsumogiri() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(
        ACTION_DISCARD_TILE,
        json!({ "moqie": false, "seat": 3, "tile": "0s" }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Dahai {
            actor,
            pai,
            tsumogiri,
        } => {
            assert_eq!(*actor, 3);
            assert_eq!(pai, "5sr"); // red 5s
            assert!(!*tsumogiri);
        }
        other => panic!("expected Dahai, got {other:?}"),
    }
}

/// ActionDealTile before authGame must skip — we can't decide self vs other.
#[test]
fn action_deal_tile_before_seat_resolved_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    let msg = action_msg(ACTION_DEAL_TILE, json!({ "seat": 1, "tile": "5m" }));
    assert!(bridge.dispatch(&msg).is_empty());
}

/// Discard with empty/missing tile must be skipped, not turned into a
/// `dahai("")` that would crash downstream.
#[test]
fn action_discard_tile_missing_tile_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    assert!(bridge
        .dispatch(&action_msg(ACTION_DISCARD_TILE, json!({})))
        .is_empty());
    assert!(bridge
        .dispatch(&action_msg(ACTION_DISCARD_TILE, json!({ "tile": "" })))
        .is_empty());
}

/// Riichi declaration: dahai with `is_liqi=true` produces
/// `[reach, dahai]` and queues a reach_accepted for the next action.
#[test]
fn discard_with_is_liqi_emits_reach_then_dahai_and_queues_accept() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let events = bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "1z", "moqie": false, "is_liqi": true }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Reach { actor, .. } => assert_eq!(*actor, 1),
        other => panic!("expected Reach first, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Dahai {
            actor,
            pai,
            tsumogiri,
        } => {
            assert_eq!(*actor, 1);
            assert_eq!(pai, "E");
            assert!(!*tsumogiri);
        }
        other => panic!("expected Dahai second, got {other:?}"),
    }
    assert_eq!(bridge.pending_reach_accepted, Some(1));
}

/// Double riichi: `is_wliqi` triggers the same flow as `is_liqi`.
#[test]
fn discard_with_is_wliqi_also_triggers_reach() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "9m", "moqie": true, "is_wliqi": true }),
    ));
    assert!(matches!(events[0], MjaiEvent::Reach { actor: 0, .. }));
    assert_eq!(bridge.pending_reach_accepted, Some(0));
}

/// Declaration tile passes through to next player's draw — mjai spec
/// requires `reach_accepted` *before* that next tsumo.
#[test]
fn reach_accepted_drains_before_next_tsumo() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "1z", "is_liqi": true }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 2, "tile": "5p" }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::ReachAccepted { actor } => assert_eq!(*actor, 1),
        other => panic!("expected ReachAccepted first, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Tsumo { actor, .. } => assert_eq!(*actor, 2),
        other => panic!("expected Tsumo second, got {other:?}"),
    }
    assert!(bridge.pending_reach_accepted.is_none());
}

/// Declaration tile gets called (chi/pon/daiminkan) — riichi is still
/// accepted, reach_accepted prepended to the call event.
#[test]
fn reach_accepted_drains_before_chi_pon_daiminkan() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "5m", "is_liqi": true }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 2,
            "type": 1,
            "tiles": ["5m", "5m", "5m"],
            "froms": [2, 2, 1],
        }),
    ));
    assert!(matches!(events[0], MjaiEvent::ReachAccepted { actor: 1 }));
    assert!(matches!(
        events[1],
        MjaiEvent::Pon {
            actor: 2,
            target: 1,
            ..
        }
    ));
}

/// New kyoku must clear any leftover reach state.
#[test]
fn start_kyoku_resets_pending_reach_accepted() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.pending_reach_accepted = Some(2);
    bridge.dispatch(&new_round_msg(json!({
        "doras": ["1m"],
        "scores": [25000, 25000, 25000, 25000],
        "tiles": [
            "1m","2m","3m","4m","5m","6m","7m","8m","9m",
            "1p","2p","3p","4p","0p"
        ],
    })));
    assert!(bridge.pending_reach_accepted.is_none());
}
