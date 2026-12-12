use super::*;
use crate::schema::MatchInfo;

#[test]
fn auth_game_resolves_seat_and_names() {
    let mut bridge = MajsoulBridge::new(None, None);

    // Req captures account_id, no events yet.
    let events = bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 12345 })));
    assert!(events.is_empty());
    assert_eq!(bridge.account_id, Some(12345));
    assert_eq!(bridge.seat, None);

    // Res shape mirrors a real authGame response against AI: one human in
    // `players`, three robots referenced only by id in `seat_list`.
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "players": [{ "account_id": 12345, "nickname": "player_a" }],
            "seat_list": [1, 3, 12345u64, 2],
        }),
    ));
    assert_eq!(bridge.seat, Some(2));
    assert_eq!(events.len(), 1);
    match &events[0] {
        MjaiEvent::StartGame {
            id,
            names,
            num_players,
            ..
        } => {
            assert_eq!(*id, Some(2));
            assert_eq!(*num_players, 4);
            assert_eq!(
                names,
                &vec![
                    "".to_string(),
                    "".to_string(),
                    "player_a".to_string(),
                    "".to_string()
                ]
            );
        }
        other => panic!("expected StartGame, got {other:?}"),
    }
    assert_eq!(bridge.num_players, 4);
}

#[test]
fn auth_game_carries_private_length_and_reconnect_metadata() {
    let mut bridge = MajsoulBridge::new(None, None);
    let game_uuid = "230723-test-game-uuid";
    bridge.dispatch(&req(
        METHOD_AUTH_GAME,
        json!({ "account_id": 100, "game_uuid": game_uuid }),
    ));
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "game_config": {
                "category": 2,
                "meta": { "mode_id": 12 },
                "mode": { "mode": 2 }
            },
            "players": [
                { "account_id": 100, "nickname": "me" }
            ],
            "seat_list": [100u64, 1u64, 2u64, 3u64]
        }),
    ));
    match &events[0] {
        MjaiEvent::StartGame { game_meta, .. } => {
            let meta = game_meta.as_ref().expect("Mahjong Soul metadata");
            assert_eq!(meta.game_id, Some(stable_game_id(game_uuid)));
            assert_eq!(meta.match_mode, Some(2));
            match &meta.match_info {
                Some(MatchInfo::Majsoul {
                    game_uuid: uuid,
                    mode_id,
                    room_id,
                    contest_uid,
                }) => {
                    assert_eq!(uuid.as_deref(), Some(game_uuid));
                    assert_eq!(*mode_id, Some(12));
                    assert_eq!(*room_id, None);
                    assert_eq!(*contest_uid, None);
                }
                other => panic!("expected Majsoul match_info, got {other:?}"),
            }
        }
        other => panic!("expected StartGame, got {other:?}"),
    }
    assert!(serde_json::to_value(&events[0])
        .unwrap()
        .get("game_meta")
        .is_none());
}

#[test]
fn names_filled_for_four_human_players() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 100 })));
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "players": [
                { "account_id": 100, "nickname": "alice" },
                { "account_id": 200, "nickname": "bob" },
                { "account_id": 300, "nickname": "carol" },
                { "account_id": 400, "nickname": "dave" },
            ],
            "seat_list": [200u64, 100u64, 400u64, 300u64],
        }),
    ));
    match &events[0] {
        MjaiEvent::StartGame { id, names, .. } => {
            assert_eq!(*id, Some(1));
            assert_eq!(
                names,
                &vec![
                    "bob".to_string(),
                    "alice".to_string(),
                    "dave".to_string(),
                    "carol".to_string(),
                ]
            );
        }
        other => panic!("expected StartGame, got {other:?}"),
    }
}

/// Real captured 3p authGame response (single human + 2 robots, AI casual
/// match `mode_id=0`). Verifies (a) num_players resolves to 3 from
/// `seat_list.len()`, (b) emitted names array is length 3 with the human
/// nickname at the right seat, (c) seat resolves to the human's index in
/// the seat_list. `mode_id=0` is normal for AI rooms (only ranked sanma
/// rooms use 21/22/26) — bridge logs it but doesn't gate on it.
#[test]
fn three_player_real_auth_game_payload() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 12345 })));
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "game_config": {
                "category": 1,
                "meta": { "contest_uid": 0, "mode_id": 0, "room_id": 33123 },
                "mode": { "ai": true, "mode": 12 }
            },
            "players": [{ "account_id": 12345, "nickname": "player_a" }],
            "robots": [
                { "account_id": 1, "nickname": "" },
                { "account_id": 2, "nickname": "" },
            ],
            "seat_list": [2u64, 12345u64, 1u64],
        }),
    ));
    assert_eq!(bridge.seat, Some(1));
    assert_eq!(bridge.num_players, 3);
    match &events[0] {
        MjaiEvent::StartGame {
            id,
            names,
            num_players,
            game_meta,
            ..
        } => {
            assert_eq!(*id, Some(1));
            assert_eq!(*num_players, 3);
            assert_eq!(
                names,
                &vec!["".to_string(), "player_a".to_string(), "".to_string()]
            );
            // Zero-valued meta ids mean "not applicable" and are dropped;
            // the friendly/AI room number is kept as-is.
            match &game_meta.as_ref().expect("game meta").match_info {
                Some(MatchInfo::Majsoul {
                    mode_id,
                    room_id,
                    contest_uid,
                    ..
                }) => {
                    assert_eq!(*mode_id, None);
                    assert_eq!(*room_id, Some(33123));
                    assert_eq!(*contest_uid, None);
                }
                other => panic!("expected Majsoul match_info, got {other:?}"),
            }
        }
        other => panic!("expected StartGame, got {other:?}"),
    }
}

/// 3-player table: `seat_list` is length 3, names array stays length 3
/// (no padding to 4), and `num_players` is stamped on the StartGame event.
#[test]
fn three_player_seat_list_emits_length_three_names_and_num_players() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 50 })));
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "players": [{ "account_id": 50, "nickname": "me" }],
            "seat_list": [1, 50u64, 2],
        }),
    ));
    match &events[0] {
        MjaiEvent::StartGame {
            id,
            names,
            num_players,
            ..
        } => {
            assert_eq!(*id, Some(1));
            assert_eq!(*num_players, 3);
            assert_eq!(
                names,
                &vec!["".to_string(), "me".to_string(), "".to_string()]
            );
        }
        other => panic!("expected StartGame, got {other:?}"),
    }
    assert_eq!(bridge.num_players, 3);
}

#[test]
fn auth_game_response_without_request_warns_and_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({ "seat_list": [1, 2, 3, 4] }),
    ));
    assert!(events.is_empty());
    assert_eq!(bridge.seat, None);
}

#[test]
fn auth_game_account_id_not_in_seat_list_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 999 })));
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({ "seat_list": [1, 2, 3, 4] }),
    ));
    assert!(events.is_empty());
    assert_eq!(bridge.seat, None);
}

#[test]
fn unrelated_methods_pass_through() {
    let mut bridge = MajsoulBridge::new(None, None);
    let events = bridge.dispatch(&req(
        ".lq.Lobby.heatbeat",
        json!({ "no_operation_counter": 0 }),
    ));
    assert!(events.is_empty());
}

/// Each `start_game` event should land in a freshly-opened
/// `majsoul_<ts>.mjai.jsonl` file under `<session>/majsoul/`. The
/// previous game's file must NOT receive subsequent events.
#[test]
fn start_game_rotates_mjai_log_and_appends_event() {
    use crate::logger::FlowLogger;
    use std::fs;
    use std::time::Duration;

    let tmp = tempfile::tempdir().unwrap();
    let mut bridge = MajsoulBridge::new(None, None);

    // Manually install a "first game" log to simulate what
    // rotate_mjai_log would have done — without needing a full Session.
    let first = Arc::new(
        FlowLogger::new(tmp.path(), "majsoul", "majsoul_first.mjai.jsonl", "first").unwrap(),
    );
    bridge.mjai_log = Some(first);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 1 })));
    let events = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "players": [{ "account_id": 1, "nickname": "p1" }],
            "seat_list": [1u64, 2, 3, 4],
        }),
    ));
    assert_eq!(events.len(), 1);
    bridge.write_mjai(&events);

    // Now simulate a second game on the same flow: rotate, then write.
    // Sleep > 1ms so the timestamp differs (filename includes millis).
    std::thread::sleep(Duration::from_millis(2));
    let second = Arc::new(
        FlowLogger::new(tmp.path(), "majsoul", "majsoul_second.mjai.jsonl", "second").unwrap(),
    );
    bridge.mjai_log = Some(second);
    bridge.dispatch(&req(METHOD_AUTH_GAME, json!({ "account_id": 2 })));
    let events2 = bridge.dispatch(&resp(
        METHOD_AUTH_GAME,
        json!({
            "players": [{ "account_id": 2, "nickname": "p2" }],
            "seat_list": [5u64, 2u64, 6, 7],
        }),
    ));
    bridge.write_mjai(&events2);

    let first_content =
        fs::read_to_string(tmp.path().join("majsoul/majsoul_first.mjai.jsonl")).unwrap();
    let second_content =
        fs::read_to_string(tmp.path().join("majsoul/majsoul_second.mjai.jsonl")).unwrap();

    // First file: exactly one start_game with id=0 (account 1 at index 0).
    let first_lines: Vec<&str> = first_content.lines().collect();
    assert_eq!(first_lines.len(), 1, "first file should have one line");
    assert!(first_lines[0].contains(r#""type":"start_game""#));
    assert!(first_lines[0].contains(r#""id":0"#));
    assert!(first_lines[0].contains(r#""p1""#));

    // Second file: exactly one start_game with id=1 (account 2 at index 1).
    let second_lines: Vec<&str> = second_content.lines().collect();
    assert_eq!(second_lines.len(), 1, "second file should have one line");
    assert!(second_lines[0].contains(r#""type":"start_game""#));
    assert!(second_lines[0].contains(r#""id":1"#));
    assert!(second_lines[0].contains(r#""p2""#));

    // First file must not have leaked the second game's data.
    assert!(!first_content.contains(r#""p2""#));
}

/// `rotate_mjai_log` is a no-op when no session is wired (parse-only mode).
#[test]
fn rotate_without_session_is_noop() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.rotate_mjai_log();
    assert!(bridge.mjai_log.is_none());
}
