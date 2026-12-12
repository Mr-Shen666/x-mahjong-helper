use super::*;

/// Real ActionNoTile sample (1 human in tenpai, 3 noten) →
/// `[ryukyoku{deltas:[3000,-1000,-1000,-1000]}, end_kyoku]`.
#[test]
fn action_no_tile_emits_ryukyoku_with_deltas_then_end_kyoku() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(
        ACTION_NO_TILE,
        json!({
            "gameend": false,
            "liujumanguan": false,
            "players": [],
            "scores": [{
                "delta_scores": [3000, -1000, -1000, -1000],
                "old_scores": [25000, 17300, 32700, 25000],
                "seat": 0,
            }],
        }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Ryukyoku { deltas } => {
            assert_eq!(*deltas, Some(vec![3000, -1000, -1000, -1000]));
        }
        other => panic!("expected Ryukyoku first, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::EndKyoku));
}

/// Multiple `scores` entries (e.g. tenpai redistribution + nagashi
/// mangan in the same frame) must be summed per seat.
#[test]
fn action_no_tile_sums_multiple_score_entries() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(
        ACTION_NO_TILE,
        json!({
            "scores": [
                { "delta_scores": [1000, -500, 0, -500] },
                { "delta_scores": [500, 1500, -1000, -1000] },
            ],
        }),
    ));
    match &events[0] {
        MjaiEvent::Ryukyoku { deltas } => {
            assert_eq!(*deltas, Some(vec![1500, 1000, -1000, -1500]));
        }
        other => panic!("expected Ryukyoku, got {other:?}"),
    }
}

/// Real captured 3p `ActionNoTile` payload (1 tenpai / 2 noten).
/// `delta_scores: [2000, -1000, -1000]` → length-3 deltas, no padding.
/// Tenpai pool 2000 split per the mjai 3p extension.
#[test]
fn action_no_tile_three_player_real_payload() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    let events = bridge.dispatch(&action_msg(
        ACTION_NO_TILE,
        json!({
            "gameend": false,
            "hules_history": [],
            "liujumanguan": false,
            "players": [
                {
                    "already_hule": false,
                    "hand": ["2p","2p","2p","5p","6p","7p","8p","9p","4s","0s","6s","8s","8s"],
                    "tingpai": true,
                    "tings": [
                        { "tile": "7p", "fu": 40, "fu_zimo": 30 },
                        { "tile": "4p", "fu": 40, "fu_zimo": 30 },
                    ],
                },
                { "already_hule": false, "hand": [], "tingpai": false, "tings": [] },
                { "already_hule": false, "hand": [], "tingpai": false, "tings": [] },
            ],
            "scores": [{
                "delta_scores": [2000, -1000, -1000],
                "doras": [],
                "old_scores": [35000, 35000, 35000],
                "seat": 0,
            }],
        }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Ryukyoku { deltas } => {
            assert_eq!(*deltas, Some(vec![2000, -1000, -1000]));
        }
        other => panic!("expected Ryukyoku, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::EndKyoku));
}

/// 3p ryukyoku: `delta_scores` arrives with 3 entries; emitted mjai
/// `deltas` keeps native length 3 (no padding).
#[test]
fn action_no_tile_three_player_deltas_native_length() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    let events = bridge.dispatch(&action_msg(
        ACTION_NO_TILE,
        json!({
            "scores": [{ "delta_scores": [2000, -1000, -1000] }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Ryukyoku { deltas } => {
            assert_eq!(*deltas, Some(vec![2000, -1000, -1000]));
        }
        other => panic!("expected Ryukyoku, got {other:?}"),
    }
}

/// Empty / missing `scores` → `deltas: None`.
#[test]
fn action_no_tile_without_scores_emits_no_deltas() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(ACTION_NO_TILE, json!({})));
    match &events[0] {
        MjaiEvent::Ryukyoku { deltas } => assert!(deltas.is_none()),
        other => panic!("expected Ryukyoku, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::EndKyoku));
}

/// `ActionLiuJu` (any abortive type) → `[ryukyoku{None}, end_kyoku]`.
/// No point redistribution.
#[test]
fn action_liu_ju_emits_ryukyoku_no_deltas_then_end_kyoku() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(ACTION_LIU_JU, json!({ "type": 1, "seat": 0 })));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Ryukyoku { deltas } => assert!(deltas.is_none()),
        other => panic!("expected Ryukyoku, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::EndKyoku));
}

/// Riichi declared on the very last possible turn, then the round
/// immediately ends in ryukyoku — `reach_accepted` must still be
/// emitted (declaration tile passed through, no ron) before the
/// terminal events.
#[test]
fn reach_accepted_drains_before_no_tile_ryukyoku() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "9p", "is_liqi": true }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_NO_TILE,
        json!({ "scores": [{ "delta_scores": [-1500, -1500, 0, -1500] }] }),
    ));
    assert_eq!(events.len(), 3);
    match &events[0] {
        MjaiEvent::ReachAccepted { actor } => assert_eq!(*actor, 2),
        other => panic!("expected ReachAccepted first, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::Ryukyoku { .. }));
    assert!(matches!(events[2], MjaiEvent::EndKyoku));
    assert!(bridge.pending_reach_accepted.is_none());
}

/// Real ActionHule sample (single ron, non-riichi): seat 3 rons off
/// seat 2's discard. Expected: `[Hora{actor:3, target:2, deltas, no
/// ura}, EndKyoku]`.
#[test]
fn action_hule_ron_emits_hora_then_end_kyoku() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    // Simulate seat 2 having just discarded.
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "0p" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [0, 0, -2000, 2000],
            "old_scores": [25000, 25000, 25000, 25000],
            "scores": [25000, 25000, 23000, 27000],
            "hules": [{
                "seat": 3,
                "zimo": false,
                "liqi": false,
                "hu_tile": "0p",
                "li_doras": [],
            }],
        }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Hora {
            actor,
            target,
            deltas,
            ura_markers,
        } => {
            assert_eq!(*actor, 3);
            assert_eq!(*target, 2);
            assert_eq!(*deltas, Some(vec![0, 0, -2000, 2000]));
            assert!(ura_markers.is_none(), "no riichi → no ura_markers");
        }
        other => panic!("expected Hora first, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::EndKyoku));
}

/// Self-tsumo win: actor == target, deltas applies to self & all
/// payers, no ura when no riichi.
#[test]
fn action_hule_tsumo_actor_equals_target() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [4000, -2000, -1000, -1000],
            "hules": [{ "seat": 0, "zimo": true, "liqi": false }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Hora {
            actor,
            target,
            deltas,
            ura_markers,
        } => {
            assert_eq!(*actor, 0);
            assert_eq!(*target, 0);
            assert_eq!(*deltas, Some(vec![4000, -2000, -1000, -1000]));
            assert!(ura_markers.is_none());
        }
        other => panic!("expected Hora, got {other:?}"),
    }
}

/// Riichi win surfaces ura markers from `li_doras` (mjai-mapped).
#[test]
fn action_hule_riichi_win_emits_ura_markers() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "1m" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [0, 0, -8000, 8000],
            "hules": [{
                "seat": 3,
                "zimo": false,
                "liqi": true,
                "li_doras": ["7z", "0s"],
            }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Hora { ura_markers, .. } => {
            assert_eq!(
                ura_markers.as_deref(),
                Some(&["C".to_string(), "5sr".to_string()][..]),
            );
        }
        other => panic!("expected Hora, got {other:?}"),
    }
}

/// Riichi win with `li_doras: []` still produces `Some(vec![])` so
/// consumers can tell apart "had riichi but no ura" from "no riichi".
#[test]
fn action_hule_riichi_with_empty_li_doras_is_some_empty() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "1m" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [0, 0, -1000, 1000],
            "hules": [{ "seat": 3, "zimo": false, "liqi": true, "li_doras": [] }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Hora { ura_markers, .. } => {
            assert_eq!(ura_markers.as_deref(), Some(&[][..]));
        }
        other => panic!("expected Hora, got {other:?}"),
    }
}

/// Multi-ron (double): two `Hora` events then one `EndKyoku`. Same
/// total deltas attached to each.
#[test]
fn action_hule_double_ron_emits_two_hora_then_end_kyoku() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "5m" }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [-9000, 4000, 0, 5000],
            "hules": [
                { "seat": 1, "zimo": false, "liqi": false },
                { "seat": 3, "zimo": false, "liqi": false },
            ],
        }),
    ));
    assert_eq!(events.len(), 3);
    match &events[0] {
        MjaiEvent::Hora { actor, target, .. } => {
            assert_eq!(*actor, 1);
            assert_eq!(*target, 0);
        }
        other => panic!("expected Hora, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Hora { actor, target, .. } => {
            assert_eq!(*actor, 3);
            assert_eq!(*target, 0);
        }
        other => panic!("expected Hora, got {other:?}"),
    }
    assert!(matches!(events[2], MjaiEvent::EndKyoku));
}

/// Ron on the declaration tile: riichi voided, so no `reach_accepted`
/// prepended even though `pending_reach_accepted` was set by the
/// declarer's discard.
#[test]
fn action_hule_on_declaration_tile_voids_riichi() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 2, "tile": "1z", "is_liqi": true }),
    ));
    assert_eq!(bridge.pending_reach_accepted, Some(2));
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [0, 0, -8000, 8000],
            "hules": [{ "seat": 3, "zimo": false, "liqi": false, "hu_tile": "1z" }],
        }),
    ));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MjaiEvent::ReachAccepted { .. })),
        "ron on declaration tile must NOT emit reach_accepted"
    );
    assert!(bridge.pending_reach_accepted.is_none());
    // Still emits the hora and end_kyoku.
    assert!(events.iter().any(|e| matches!(e, MjaiEvent::Hora { .. })));
    assert!(events.iter().any(|e| matches!(e, MjaiEvent::EndKyoku)));
}

/// Ron without any preceding `dahai` is malformed (no discarder to
/// target). Skip with a warning instead of guessing.
#[test]
fn action_hule_ron_without_last_revealed_tile_actor_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [0, 0, -2000, 2000],
            "hules": [{ "seat": 3, "zimo": false }],
        }),
    ));
    assert!(events.is_empty());
}

/// 搶槓 (chankan): seat 1 declares kakan; seat 3 rons. Target must be
/// the kakan declarer (seat 1), not whoever happened to discard last.
#[test]
fn action_hule_chankan_targets_kakan_declarer() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    // Earlier in the round: seat 0 discarded (this should NOT be the
    // ron target if a kakan happens in between).
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "9m" }),
    ));
    // Seat 1 declares kakan on 5m.
    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 1, "type": 2, "tiles": "5m" }),
    ));
    assert_eq!(bridge.last_revealed_tile_actor, Some(1));

    // Seat 3 rons (chankan).
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [0, -8000, 0, 8000],
            "hules": [{ "seat": 3, "zimo": false, "liqi": false, "hu_tile": "5m" }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Hora { actor, target, .. } => {
            assert_eq!(*actor, 3);
            assert_eq!(*target, 1, "chankan target must be the kakan declarer");
        }
        other => panic!("expected Hora, got {other:?}"),
    }
}

/// 国士無双搶暗槓: seat 2 declares ankan; seat 0 (holding kokushi)
/// rons. Mjai target = ankan declarer.
#[test]
fn action_hule_kokushi_robs_ankan_targets_ankan_declarer() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 3, "tile": "9p" }),
    ));
    // Seat 2 declares ankan on East (1z → "E").
    bridge.dispatch(&action_msg(
        ACTION_AN_GANG_ADD_GANG,
        json!({ "seat": 2, "type": 3, "tiles": "1z" }),
    ));
    assert_eq!(bridge.last_revealed_tile_actor, Some(2));

    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [32000, 0, -32000, 0],
            "hules": [{
                "seat": 0,
                "zimo": false,
                "liqi": false,
                "hu_tile": "1z",
                "yiman": true,
            }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Hora { actor, target, .. } => {
            assert_eq!(*actor, 0);
            assert_eq!(*target, 2, "kokushi rob ankan: target = ankan declarer");
        }
        other => panic!("expected Hora, got {other:?}"),
    }
}

/// Real captured 3p `ActionHule` payload: seat 2 rons off seat 0
/// (riichi+haitei, dama with ura). `delta_scores: [-12000, 0, 13000]`
/// length 3, with the +1000 honba/riichi-stick bundled into the winner's
/// 13000. Verifies length-3 deltas, ura markers from `li_doras`.
#[test]
fn action_hule_three_player_real_ron_payload() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    // Seat 0 just discarded — sets last_revealed_tile_actor for the ron target.
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 0, "tile": "3s", "moqie": false }),
    ));
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "baopai": 0,
            "delta_scores": [-12000, 0, 13000],
            "doras": [],
            "old_scores": [35000, 35000, 34000],
            "scores": [23000, 35000, 47000],
            "wait_timeout": 0,
            "hules": [{
                "baida_changed": [],
                "baopai": 0,
                "baopai_seats": [],
                "count": 7,
                "dadian": 12000,
                "doras": ["6s"],
                "fans": [
                    { "id": 25, "val": 2 },
                    { "id": 2,  "val": 1 },
                    { "id": 33, "val": 2 },
                    { "id": 34, "val": 2 },
                ],
                "fu": 25,
                "hand": ["9m","9m","3p","3p","6p","6p","2s","2s","3s","5s","5s","9s","9s"],
                "hu_tile": "3s",
                "hu_tile_bai_da_changed": "",
                "li_doras": ["5p"],
                "lines": [],
                "liqi": true,
                "ming": [],
                "point_rong": 12000,
                "point_sum": 12000,
                "qinjia": false,
                "seat": 2,
                "yiman": false,
                "zimo": false,
            }],
        }),
    ));
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::Hora {
            actor,
            target,
            deltas,
            ura_markers,
        } => {
            assert_eq!(*actor, 2);
            assert_eq!(*target, 0);
            assert_eq!(*deltas, Some(vec![-12000, 0, 13000]));
            assert_eq!(ura_markers.as_deref(), Some(&["5p".to_string()][..]));
        }
        other => panic!("expected Hora, got {other:?}"),
    }
    assert!(matches!(events[1], MjaiEvent::EndKyoku));
}

/// **Ron on kita (搶北)** — Majsoul wire format: `ActionBaBei` followed
/// by `ActionHule` with `hu_tile: "4z"`, `zimo: false`. The ron's
/// `target` must attribute to the kita declarer (whoever set aside the
/// north tile), not whoever discarded last.
///
/// Confirmed against Akagi-Python and AkagiNG: no separate
/// "kita_chankan" message exists; the hule arrives in the normal
/// `ActionHule` slot. `build_kita` sets `last_revealed_tile_actor` so
/// `build_hule` picks up the kita declarer as `target` automatically.
/// `chankan` yaku is NOT awarded on ron-on-kita (Tenhou rule), but that
/// distinction is the bot's concern — the bridge just emits the events.
#[test]
fn ron_on_kita_targets_kita_declarer() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2); // observer is the ronner
    bridge.num_players = 3;
    // Earlier in the round seat 1 had discarded — must NOT be the ron target.
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "5p", "moqie": false }),
    ));
    // Seat 0 declares kita.
    bridge.dispatch(&action_msg(
        ACTION_BA_BEI,
        json!({ "seat": 0, "moqie": false, "doras": [], "tingpais": [], "zhenting": false, "tile_state": 0 }),
    ));
    assert_eq!(bridge.last_revealed_tile_actor, Some(0));
    // Seat 2 rons the kita tile (hu_tile = 4z = N).
    let events = bridge.dispatch(&action_msg(
        ACTION_HULE,
        json!({
            "delta_scores": [-8000, 0, 8000],
            "hules": [{
                "seat": 2,
                "zimo": false,
                "liqi": false,
                "hu_tile": "4z",
            }],
        }),
    ));
    match &events[0] {
        MjaiEvent::Hora { actor, target, .. } => {
            assert_eq!(*actor, 2);
            assert_eq!(*target, 0, "ron-on-kita target = kita declarer");
        }
        other => panic!("expected Hora, got {other:?}"),
    }
}

/// `last_revealed_tile_actor` resets at start_kyoku — a ron in the new round must
/// not target a discarder from the previous round.
#[test]
fn start_kyoku_resets_last_revealed_tile_actor() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.last_revealed_tile_actor = Some(2);
    bridge.dispatch(&new_round_msg(json!({
        "doras": ["1m"],
        "scores": [25000, 25000, 25000, 25000],
        "tiles": [
            "1m","2m","3m","4m","5m","6m","7m","8m","9m",
            "1p","2p","3p","4p","0p"
        ],
    })));
    assert!(bridge.last_revealed_tile_actor.is_none());
}

/// Earlier reach_voided test used an empty `{}` ActionHule payload.
/// With proper hule support that returns Err (no hules); ensure
/// queue still gets cleared regardless of build success.
#[test]
fn reach_voided_by_ron_on_declaration_tile() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dispatch(&action_msg(
        ACTION_DISCARD_TILE,
        json!({ "seat": 1, "tile": "5m", "is_liqi": true }),
    ));
    assert_eq!(bridge.pending_reach_accepted, Some(1));
    let events = bridge.dispatch(&action_msg(ACTION_HULE, json!({})));
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, MjaiEvent::ReachAccepted { .. })),
        "no reach_accepted on ron of declaration tile"
    );
    assert!(bridge.pending_reach_accepted.is_none());
}

/// `NotifyGameEndResult` (top-level Notify, NOT ActionPrototype) →
/// `[EndGame]`. Standings remain private metadata; mjai JSON stays empty.
#[test]
fn notify_game_end_result_emits_end_game() {
    let mut bridge = MajsoulBridge::new(None, None);
    let msg = ParsedMessage {
        msg_type: MessageType::Notify,
        msg_id: None,
        method_name: Arc::from(METHOD_NOTIFY_GAME_END_RESULT),
        payload: json!({
            "result": {
                "players": [
                    { "seat": 1, "total_point":  33800, "part_point_1": 43800 },
                    { "seat": 3, "total_point":   4700, "part_point_1": 24700 },
                    { "seat": 0, "total_point":  -9500, "part_point_1": 20500 },
                    { "seat": 2, "total_point": -29000, "part_point_1": 11000 },
                ]
            }
        }),
    };
    let events = bridge.dispatch(&msg);
    assert_eq!(events.len(), 1);
    assert!(matches!(
        &events[0],
        MjaiEvent::EndGame {
            reason: crate::schema::GameEndReason::Confirmed,
            final_scores: Some(scores),
            final_ranks: Some(ranks),
        } if scores == &[20500, 43800, 11000, 24700]
            && ranks == &[3, 1, 4, 2]
    ));
    assert_eq!(
        serde_json::to_string(&events[0]).unwrap(),
        r#"{"type":"end_game"}"#
    );
}

#[test]
fn notify_game_terminate_emits_non_finalising_end_game() {
    let mut bridge = MajsoulBridge::new(None, None);
    let events = bridge.dispatch(&ParsedMessage {
        msg_type: MessageType::Notify,
        msg_id: None,
        method_name: Arc::from(METHOD_NOTIFY_GAME_TERMINATE),
        payload: json!({ "reason": "client left game" }),
    });
    assert_eq!(events, vec![MjaiEvent::terminated_game()]);
}

/// State must reset on a new kyoku — stray `deferred_doras` from the
/// previous round can't leak into the next.
#[test]
fn start_kyoku_resets_dora_state() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.dora_timing = Some(DoraTiming::PendingBeforeRinshan);
    bridge.deferred_doras = vec!["S".into()];

    bridge.dispatch(&new_round_msg(json!({
        "doras": ["1m"],
        "scores": [25000, 25000, 25000, 25000],
        "tiles": [
            "1m","2m","3m","4m","5m","6m","7m","8m","9m",
            "1p","2p","3p","4p","0p"
        ],
    })));
    assert!(bridge.dora_timing.is_none());
    assert!(bridge.deferred_doras.is_empty());
    assert_eq!(bridge.doras, vec!["1m".to_string()]);
}
