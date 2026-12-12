use super::*;

/// Ankan: schedules dora 即乗り (before rinshan). Consumed includes red.
#[test]
fn action_an_gang_add_gang_ankan() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    let msg = action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 3, "tiles": "5m" }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Ankan { actor, consumed } => {
            assert_eq!(*actor, 1);
            assert_eq!(consumed, &["5mr", "5m", "5m", "5m"].map(String::from));
        }
        other => panic!("expected Ankan, got {other:?}"),
    }
    assert_eq!(bridge.dora_timing, Some(DoraTiming::PendingBeforeRinshan));
}

/// Kakan: schedules dora 後乗り; pai is the new tile, consumed is the
/// existing 3 from the pon.
#[test]
fn action_an_gang_add_gang_kakan() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let msg = action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 0, "type": 2, "tiles": "0p" }),
    );
    match &bridge.dispatch(&msg)[0] {
        MjaiEvent::Kakan {
            actor,
            pai,
            consumed,
        } => {
            assert_eq!(*actor, 0);
            assert_eq!(pai, "5pr");
            // New tile is the red, so existing 3 are normal.
            assert_eq!(consumed, &["5p", "5p", "5p"].map(String::from));
        }
        other => panic!("expected Kakan, got {other:?}"),
    }
    assert_eq!(bridge.dora_timing, Some(DoraTiming::PendingAfterRinshan));
}

/// Ankan flow end-to-end: ankan → ActionDealTile must produce
/// `[Dora, Tsumo]` in that order (即乗り).
#[test]
fn ankan_then_rinshan_emits_dora_before_tsumo() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    bridge.doras = vec!["E".to_string()];

    // Ankan of 1z (E).
    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 3, "tiles": "1z" }),
    ));

    // Rinshan deal carries the new dora marker.
    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 1, "tile": "5p", "doras": ["1z", "2z"] }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Dora { dora_marker } => assert_eq!(dora_marker, "S"),
        other => panic!("expected Dora first, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 1);
            assert_eq!(pai, "5p");
        }
        other => panic!("expected Tsumo second, got {other:?}"),
    }
    assert!(bridge.dora_timing.is_none());
    assert!(bridge.deferred_doras.is_empty());
}

/// Daiminkan flow as the live server sends it: the rinshan
/// ActionDealTile does NOT carry the new marker; the grown `doras`
/// array rides the declarer's next ActionDiscardTile. The dora must
/// still flip before the dahai event (後乗り).
#[test]
fn daiminkan_then_rinshan_then_discard_emits_dora_before_dahai() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    bridge.doras = vec!["E".to_string()];

    bridge.dispatch(&action_msg(
        ACTION_CHI_PENG_GANG,
        json!({
            "seat": 2,
            "type": 2,
            "tiles": ["7s", "7s", "7s", "7s"],
            "froms": [2, 2, 2, 0],
        }),
    ));

    // Rinshan: tsumo only — the server hasn't revealed the marker yet.
    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 2, "tile": "9p", "doras": ["1z"] }),
    ));
    assert_eq!(events.len(), 1);
    match &events[0] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 2);
            assert_eq!(pai, "9p");
        }
        other => panic!("expected single Tsumo, got {other:?}"),
    }
    assert!(bridge.deferred_doras.is_empty());
    assert!(bridge.dora_timing.is_none());

    // The discard carries the reveal: dora first, then dahai.
    let events = bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "9p", "moqie": true, "doras": ["1z", "3z"] }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Dora { dora_marker } => assert_eq!(dora_marker, "W"),
        other => panic!("expected Dora first, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Dahai {
            actor,
            pai,
            tsumogiri,
        } => {
            assert_eq!(*actor, 2);
            assert_eq!(pai, "9p");
            assert!(*tsumogiri);
        }
        other => panic!("expected Dahai second, got {other:?}"),
    }
    assert!(bridge.deferred_doras.is_empty());
    assert_eq!(bridge.doras, vec!["E".to_string(), "W".to_string()]);
}

/// Kakan follows the same 後乗り timing as daiminkan (reveal rides
/// the declarer's discard, flips before the dahai event).
#[test]
fn kakan_then_rinshan_then_discard_emits_dora_before_dahai() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.doras = vec!["E".to_string()];

    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 0, "type": 2, "tiles": "5m" }),
    ));

    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 0, "tile": "1p" }),
    ));
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], MjaiEvent::Tsumo { .. }));
    assert!(bridge.deferred_doras.is_empty());

    let events = bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "1p", "moqie": true, "doras": ["1z", "4z"] }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Dora { dora_marker } => assert_eq!(dora_marker, "N"),
        other => panic!("expected Dora first, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::Dahai { .. }));
}

/// Defensive: if a kakan's marker nevertheless arrives already on the
/// rinshan deal (older captures suggested this shape), it must be
/// deferred to the dahai — and the discard's own unchanged `doras`
/// array must not double-emit it.
#[test]
fn kakan_dora_on_rinshan_deal_is_deferred_until_dahai() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.doras = vec!["E".to_string()];

    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 0, "type": 2, "tiles": "5m" }),
    ));

    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 0, "tile": "1p", "doras": ["1z", "4z"] }),
    ));
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], MjaiEvent::Tsumo { .. }));
    assert_eq!(bridge.deferred_doras, vec!["N".to_string()]);

    let events = bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "1p", "moqie": true, "doras": ["1z", "4z"] }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Dora { dora_marker } => assert_eq!(dora_marker, "N"),
        other => panic!("expected Dora first, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::Dahai { .. }));
    assert!(bridge.deferred_doras.is_empty());
}

/// Regression for issue #244 (reported via #243): East 1 with three
/// kans — kakan hatsu, ankan 1p, kakan North. Real wire shape: kan
/// reveals ride the declarer's ActionDiscardTile, ankan's rides the
/// rinshan ActionDealTile. The old code dropped the kakan reveals and
/// re-emitted a stale marker (`9m` twice, `5m`/`5p` never). The full
/// event-kind sequence is pinned so ordering regressions relative to
/// tsumo/dahai are caught here too.
#[test]
fn issue_244_multiple_kans_emit_correct_dora_sequence() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(3);
    bridge.doras = vec!["8p".to_string()];
    let mut emitted: Vec<String> = Vec::new();
    let mut collect = |evs: Vec<MjaiEvent>| {
        for e in evs {
            emitted.push(match &e {
                MjaiEvent::Dora { dora_marker } => format!("dora:{dora_marker}"),
                MjaiEvent::Tsumo { .. } => "tsumo".into(),
                MjaiEvent::Dahai { .. } => "dahai".into(),
                MjaiEvent::Ankan { .. } => "ankan".into(),
                MjaiEvent::Kakan { .. } => "kakan".into(),
                other => format!("{other:?}"),
            });
        }
    };

    // Kakan hatsu by seat 2; reveal (5m) rides the discard.
    collect(bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 2, "type": 2, "tiles": "6z" }),
    )));
    collect(bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 2, "tile": "" }),
    )));
    collect(bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "1z", "moqie": true, "doras": ["8p", "5m"] }),
    )));

    // Ankan 1p by seat 0; reveal (9m) rides the rinshan deal.
    collect(bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 0, "type": 3, "tiles": "1p" }),
    )));
    collect(bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 0, "tile": "", "doras": ["8p", "5m", "9m"] }),
    )));
    collect(bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "2z", "moqie": true }),
    )));

    // Kakan North by seat 3; rinshan deal repeats the unchanged
    // 3-entry array (this used to re-emit a stale 9m), reveal (5p)
    // rides the discard.
    collect(bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 3, "type": 2, "tiles": "4z" }),
    )));
    collect(bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 3, "tile": "5p", "doras": ["8p", "5m", "9m"] }),
    )));
    collect(bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 3, "tile": "5p", "moqie": true, "doras": ["8p", "5m", "9m", "5p"] }),
    )));

    assert_eq!(
        emitted,
        vec![
            // kakan hatsu: reveal flips before the declarer's dahai
            "kakan", "tsumo", "dora:5m", "dahai", //
            // ankan 1p: reveal flips before the rinshan tsumo
            "ankan", "dora:9m", "tsumo", "dahai", //
            // kakan North: unchanged deal array must not re-emit 9m
            "kakan", "tsumo", "dora:5p", "dahai",
        ],
        "mjai event sequence must match the game's reveals and spec ordering"
    );
    assert_eq!(
        bridge.doras,
        vec![
            "8p".to_string(),
            "5m".to_string(),
            "9m".to_string(),
            "5p".to_string()
        ]
    );
}

/// Consecutive kans by one declarer with no discard in between:
/// kakan (reveal still pending) → rinshan → ankan → rinshan. Both
/// flips arrive together on the ankan's rinshan deal in slot order —
/// the pending kakan marker first, then the ankan's, both before the
/// tsumo. The following discard's unchanged array adds nothing.
#[test]
fn consecutive_kans_flush_both_markers_at_ankan_rinshan() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.doras = vec!["E".to_string()];

    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 2, "tiles": "5m" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 1, "tile": "" }),
    ));
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], MjaiEvent::Tsumo { .. }));

    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 3, "tiles": "9s" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 1, "tile": "", "doras": ["1z", "4z", "5z"] }),
    ));
    assert_eq!(events.len(), 3);
    match (&events[0], &events[1]) {
        (
            MjaiEvent::Dora { dora_marker: first },
            MjaiEvent::Dora {
                dora_marker: second,
            },
        ) => {
            assert_eq!(first, "N");
            assert_eq!(second, "P");
        }
        other => panic!("expected two Dora events first, got {other:?}"),
    }
    assert!(matches!(events[2], MjaiEvent::Tsumo { .. }));

    let events = bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "1m", "moqie": true, "doras": ["1z", "4z", "5z"] }),
    ));
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], MjaiEvent::Dahai { .. }));
    assert_eq!(
        bridge.doras,
        vec!["E".to_string(), "N".to_string(), "P".to_string()]
    );
}

/// If the local list somehow falls several markers behind, every
/// missing entry is emitted in order and the list fully resyncs.
#[test]
fn consume_new_doras_emits_all_missing_markers() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.doras = vec!["E".to_string()];

    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 0, "tile": "1p", "doras": ["1z", "2z", "3z"] }),
    ));
    // No kan pending → warn-and-emit-before-tsumo path.
    assert_eq!(events.len(), 3);
    match (&events[0], &events[1]) {
        (
            MjaiEvent::Dora { dora_marker: first },
            MjaiEvent::Dora {
                dora_marker: second,
            },
        ) => {
            assert_eq!(first, "S");
            assert_eq!(second, "W");
        }
        other => panic!("expected two Dora events first, got {other:?}"),
    }
    assert!(matches!(events[2], MjaiEvent::Tsumo { .. }));
    assert_eq!(
        bridge.doras,
        vec!["E".to_string(), "S".to_string(), "W".to_string()]
    );
}

/// Defensive: an ankan whose ActionAnGangAddGang already carries the
/// grown `doras` array flips right after the ankan event, and the
/// rinshan deal repeating the same array must not double-emit.
#[test]
fn ankan_dora_on_kan_message_emits_once() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    bridge.doras = vec!["E".to_string()];

    let events = bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 3, "tiles": "1z", "doras": ["1z", "2z"] }),
    ));
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0], MjaiEvent::Ankan { .. }));
    match &events[1] {
        MjaiEvent::Dora { dora_marker } => assert_eq!(dora_marker, "S"),
        other => panic!("expected Dora after Ankan, got {other:?}"),
    }
    assert!(bridge.dora_timing.is_none());

    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 1, "tile": "5p", "doras": ["1z", "2z"] }),
    ));
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], MjaiEvent::Tsumo { .. }));
}

/// 3p: after a kakan the declarer may pull North instead of
/// discarding — the babei is then the commit event carrying the kan's
/// reveal, which must flip before the kita event.
#[test]
fn kakan_then_babei_emits_dora_before_kita() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    bridge.doras = vec!["E".to_string()];

    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 2, "tiles": "5m" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_DEAL_TILE,
        json!({ "seat": 1, "tile": "" }),
    ));
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], MjaiEvent::Tsumo { .. }));

    let events = bridge.dispatch(&action_msg(
        ACTION_BA_BEI,
        json!({ "seat": 1, "moqie": false, "doras": ["1z", "4z"], "tingpais": [], "zhenting": false, "tile_state": 0 }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Dora { dora_marker } => assert_eq!(dora_marker, "N"),
        other => panic!("expected Dora first, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Kita { actor, .. } => assert_eq!(*actor, 1),
        other => panic!("expected Kita second, got {other:?}"),
    }
    assert!(bridge.deferred_doras.is_empty());
}

#[test]
fn deferred_and_new_markers_precede_discard_or_kita_exactly_once() {
    for action in [ACTION_DISCARD_TILE, ACTION_BA_BEI] {
        let mut bridge = MajsoulBridge::default();
        bridge.seat = Some(0);
        bridge.num_players = 3;
        bridge.doras = vec!["E".into(), "S".into()];
        bridge.deferred_doras = vec!["S".into()];

        let data = json!({"seat": 1, "tile": "1p", "doras": ["1z","2z","3z"]});
        let events = bridge.dispatch(&action_msg(action, data.clone()));
        let [MjaiEvent::Dora { dora_marker: first }, MjaiEvent::Dora {
            dora_marker: second,
        }, last] = events.as_slice()
        else {
            panic!("unexpected {action} events: {events:?}");
        };
        assert_eq!((first.as_str(), second.as_str()), ("S", "W"));
        match action {
            ACTION_DISCARD_TILE => assert!(matches!(last, MjaiEvent::Dahai { actor: 1, .. })),
            _ => assert!(matches!(last, MjaiEvent::Kita { actor: 1, .. })),
        }
        let next = bridge.dispatch(&action_msg(ACTION_DEAL_TILE, data));
        assert!(matches!(next.as_slice(), [MjaiEvent::Tsumo { .. }]));
    }
}
