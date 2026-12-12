use super::*;

#[test]
fn first_discard_riichi_tracks_live_points() {
    let mut session = HelperSession::new();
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
    session.process_mjai_event(draw(1, "5pr"), None);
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
    let mut session = HelperSession::new();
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
fn annotate_call_options_merges_ankan_and_kakan_popup_slots() {
    let wire_ops = vec![
        WireOp {
            op_name: "ankan".into(),
            combinations: vec![vec!["2m".into(); 4]],
        },
        WireOp {
            op_name: "kakan".into(),
            combinations: vec![vec!["5mr".into(), "5m".into(), "5m".into(), "5m".into()]],
        },
    ];
    let mut cands = vec![BotCandidateUi {
        action: "kakan".into(),
        tile: Some("5m".into()),
        consumed: vec!["5m".into()],
        prob_pct: 92.0,
        tsumogiri: false,
        call_option_idx: None,
        call_option_count: 0,
    }];
    wire::annotate_call_options(&wire_ops, &mut cands);
    assert_eq!(cands[0].call_option_count, 2);
    assert_eq!(cands[0].call_option_idx, Some(1));
}

#[test]
fn match_requires_correlated_success_response() {
    let mut session = HelperSession::new();
    session.process_mjai_event(MjaiEvent::end_game(), None);
    assert!(session.hud_payload().game_ended);
    assert!(!session.hud_payload().match_queuing);

    let frame = session.build_match_game_frame(9, 42, "web-0.11.219");
    let changed = session.feed_frame(7, Direction::Up, &frame);
    assert!(changed);
    let hud = session.hud_payload();
    assert!(hud.match_pending);
    assert!(!hud.match_queuing);
    let success = [3, 42, 0, 18, 0];
    assert!(!session.feed_frame(8, Direction::Down, &success));
    assert!(session.hud_payload().match_pending);
    assert!(session.feed_frame(7, Direction::Down, &success));
    assert!(session.hud_payload().match_queuing);
    assert!(!session.hud_payload().match_pending);
    assert_eq!(hud.lobby_ws_id, Some(7));
}

#[test]
fn rejected_match_does_not_queue_or_restart() {
    let mut session = HelperSession::new();
    session.process_mjai_event(MjaiEvent::end_game(), None);
    let frame = session.build_match_game_frame(9, 42, "web-test");
    session.feed_frame(7, Direction::Up, &frame);
    // ResCommon.error.code = 5
    assert!(session.feed_frame(7, Direction::Down, &[3, 42, 0, 18, 4, 10, 2, 8, 5]));
    let hud = session.hud_payload();
    assert!(!hud.match_pending && !hud.match_queuing && !hud.game_ended);
    assert!(hud.status.contains("5"));
}

#[test]
fn cancelled_match_ignores_late_success() {
    let mut session = HelperSession::new();
    let frame = session.build_match_game_frame(9, 42, "web-test");
    session.feed_frame(7, Direction::Up, &frame);
    let mut cancel = vec![2, 43, 0, 10, 21];
    cancel.extend_from_slice(b".lq.Lobby.cancelMatch");
    cancel.extend_from_slice(&[18, 0]);
    assert!(session.feed_frame(7, Direction::Up, &cancel));
    session.feed_frame(7, Direction::Down, &[3, 42, 0, 18, 0]);
    let hud = session.hud_payload();
    assert!(!hud.match_pending && !hud.match_queuing);
}

#[test]
fn reset_discards_queued_events_but_keeps_the_loaded_model() {
    let mut session = HelperSession::new();
    session.set_prism_ready(true);
    session.prism.observe(&MjaiEvent::None);
    session.reset();
    assert!(session.prism.ready);
    assert!(session.take_prism_events().is_empty());
    assert_eq!(session.prism.sequence, 0);
    assert_eq!(session.frames_seen, 0);
}
