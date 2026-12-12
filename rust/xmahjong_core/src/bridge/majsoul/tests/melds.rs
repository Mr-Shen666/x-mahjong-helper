use super::*;

#[test]
fn kakan_uses_recorded_pon_red_five_composition() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);

    // 1. Plain pon of three normal 5m (e.g. 0-aka room), then kakan plain 5m:
    // must NOT fabricate a phantom 5mr.
    bridge.dispatch(&action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 2,
            "type": 1,
            "tiles": ["5m", "5m", "5m"],
            "froms": [2, 2, 1],
        }),
    ));
    let evs = bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 2, "type": 2, "tiles": "5m" }),
    ));
    match &evs[0] {
        MjaiEvent::Kakan {
            actor,
            pai,
            consumed,
        } => {
            assert_eq!(*actor, 2);
            assert_eq!(pai, "5m");
            assert_eq!(consumed, &["5m", "5m", "5m"].map(String::from));
        }
        other => panic!("expected Kakan, got {other:?}"),
    }

    // 2. Pon containing red 5p (`0p`), then kakan plain 5p:
    // records and emits canonical `["5pr", "5p", "5p"]`.
    bridge.dispatch(&action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 1,
            "type": 1,
            "tiles": ["5p", "0p", "5p"],
            "froms": [0, 1, 1],
        }),
    ));
    let evs = bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 2, "tiles": "5p" }),
    ));
    match &evs[0] {
        MjaiEvent::Kakan {
            actor,
            pai,
            consumed,
        } => {
            assert_eq!(*actor, 1);
            assert_eq!(pai, "5p");
            assert_eq!(consumed, &["5pr", "5p", "5p"].map(String::from));
        }
        other => panic!("expected Kakan, got {other:?}"),
    }
}

/// Pon by us on actor 1's discard. Three of the four entries in
/// `froms` are `actor`; the one foreign seat is the discarder.
#[test]
fn action_chi_peng_gang_emits_pon() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 2,
            "type": 1,
            "tiles": ["4m", "4m", "4m"],
            "froms": [2, 2, 1],
        }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Pon {
            actor,
            target,
            pai,
            consumed,
        } => {
            assert_eq!(*actor, 2);
            assert_eq!(*target, 1);
            assert_eq!(pai, "4m");
            assert_eq!(consumed, &["4m", "4m"].map(String::from));
        }
        other => panic!("expected Pon, got {other:?}"),
    }
    // pon doesn't schedule any kan-dora.
    assert!(bridge.dora_timing.is_none());
}

/// Chi from kamicha (seat 0 → seat 1). Carries red five in the run.
#[test]
fn action_chi_peng_gang_emits_chi_with_red() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    let msg = action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 1,
            "type": 0,
            "tiles": ["3m", "4m", "0m"],
            "froms": [0, 1, 1],
        }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Chi {
            actor,
            target,
            pai,
            consumed,
        } => {
            assert_eq!(*actor, 1);
            assert_eq!(*target, 0);
            assert_eq!(pai, "3m");
            assert_eq!(consumed, &["4m", "5mr"].map(String::from));
        }
        other => panic!("expected Chi, got {other:?}"),
    }
}

/// 3p tables must never see a chi event. If Majsoul somehow sends one,
/// drop it with a warning rather than propagating malformed mjai.
#[test]
fn action_chi_peng_gang_chi_dropped_in_three_player() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    bridge.num_players = 3;
    let msg = action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 1,
            "type": 0,
            "tiles": ["3m", "4m", "5m"],
            "froms": [0, 1, 1],
        }),
    );
    let events = bridge.dispatch(&msg);
    assert!(events.is_empty(), "chi must be dropped in 3p");
}

/// `ActionBaBei` (3p kita) → mjai `kita` event with hardcoded `pai = "N"`
/// (Majsoul omits the tile field; kita is always the North tile).
/// Real payload captured from a live 3p AI match.
#[test]
fn action_ba_bei_emits_kita_event() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    bridge.num_players = 3;
    let events = bridge.dispatch(&action_msg(
        ACTION_BA_BEI,
        json!({
            "doras": [],
            "moqie": false,
            "seat": 0,
            "tile_state": 0,
            "tingpais": [],
            "zhenting": false,
        }),
    ));
    assert_eq!(events.len(), 1);
    match &events[0] {
        MjaiEvent::Kita { actor, pai } => {
            assert_eq!(*actor, 0);
            assert_eq!(pai.as_deref(), Some("N"));
        }
        other => panic!("expected Kita, got {other:?}"),
    }
}

/// Kita updates `last_revealed_tile_actor` so a ron on the abstained
/// north tile (chankan-style search-the-kita) targets the abstainer in
/// the subsequent `ActionHule`.
#[test]
fn action_ba_bei_updates_last_revealed_tile_actor() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    bridge.num_players = 3;
    bridge.last_revealed_tile_actor = Some(99); // garbage to be overwritten
    bridge.dispatch(&action_msg(
        ACTION_BA_BEI,
        json!({ "seat": 0, "moqie": false, "doras": [], "tingpais": [], "zhenting": false, "tile_state": 0 }),
    ));
    assert_eq!(bridge.last_revealed_tile_actor, Some(0));
}

/// Kita does NOT flip a new dora marker (Tenhou rule). The bridge's
/// dora bookkeeping must stay untouched after a kita event.
#[test]
fn action_ba_bei_does_not_change_dora_state() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    bridge.doras = vec!["E".to_string()];
    bridge.dispatch(&action_msg(
        ACTION_BA_BEI,
        json!({ "seat": 1, "moqie": false, "doras": [], "tingpais": [], "zhenting": false, "tile_state": 0 }),
    ));
    assert_eq!(bridge.doras, vec!["E".to_string()]);
    assert!(bridge.dora_timing.is_none());
    assert!(bridge.deferred_doras.is_empty());
}

/// Riichi declaration tile passes through normally, then a kita
/// happens. `reach_accepted` must be drained before the kita event
/// (mjai state machine: declaration tile must pass through before any
/// non-Hule action).
#[test]
fn action_ba_bei_drains_pending_reach_accepted() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "5p", "is_liqi": true }),
    ));
    assert_eq!(bridge.pending_reach_accepted, Some(1));
    let events = bridge.dispatch(&action_msg(
        ACTION_BA_BEI,
        json!({ "seat": 2, "moqie": false, "doras": [], "tingpais": [], "zhenting": false, "tile_state": 0 }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::ReachAccepted { actor } => assert_eq!(*actor, 1),
        other => panic!("expected ReachAccepted first, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Kita { actor, .. } => assert_eq!(*actor, 2),
        other => panic!("expected Kita second, got {other:?}"),
    }
    assert!(bridge.pending_reach_accepted.is_none());
}

/// Daiminkan schedules dora 後乗り — flag must be set.
#[test]
fn action_chi_peng_gang_daiminkan_schedules_after_rinshan_dora() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 2,
            "type": 2,
            "tiles": ["7s", "7s", "7s", "7s"],
            "froms": [2, 2, 2, 0],
        }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Daiminkan {
            actor,
            target,
            pai,
            consumed,
        } => {
            assert_eq!(*actor, 2);
            assert_eq!(*target, 0);
            assert_eq!(pai, "7s");
            assert_eq!(consumed, &["7s", "7s", "7s"].map(String::from));
        }
        other => panic!("expected Daiminkan, got {other:?}"),
    }
    assert_eq!(bridge.dora_timing, Some(DoraTiming::PendingAfterRinshan));
}
