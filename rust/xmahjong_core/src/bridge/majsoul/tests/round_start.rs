use super::*;

/// Sample ActionNewRound payload from the user-supplied real Majsoul
/// frame: human player (us) at seat 2, ju=0 → dealer is seat 0 (a bot).
/// We're not the dealer, so we get exactly 13 tiles.
#[test]
fn action_new_round_non_dealer_emits_start_kyoku_then_unknown_tsumo() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(2);
    let msg = new_round_msg(json!({
        "doras": ["4s"],
        "left_tile_count": 69,
        "scores": [25000, 25000, 25000, 25000],
        "tiles": ["7p","3p","3s","1s","2z","2m","8m","6p","7m","5m","0s","6s","7z"],
    }));

    let events = bridge.dispatch(&msg);
    assert_eq!(events.len(), 2);

    match &events[0] {
        MjaiEvent::StartKyoku {
            bakaze,
            dora_marker,
            kyoku,
            honba,
            kyotaku,
            oya,
            scores,
            tehais,
            num_players,
            ..
        } => {
            assert_eq!(bakaze, "E");
            assert_eq!(dora_marker, "4s");
            assert_eq!(*kyoku, 1);
            assert_eq!(*honba, 0);
            assert_eq!(*kyotaku, 0);
            assert_eq!(*oya, 0);
            assert_eq!(*num_players, 4);
            assert_eq!(scores, &vec![25000, 25000, 25000, 25000]);
            // Other seats stay unknown.
            for s in [0, 1, 3] {
                assert!(tehais[s].iter().all(|t| t == "?"));
            }
            // Our row: 13 tiles, sorted, mapped (0s → 5sr, 2z → S, 7z → C).
            assert_eq!(
                tehais[2],
                vec!["2m", "5m", "7m", "8m", "3p", "6p", "7p", "1s", "3s", "5sr", "6s", "S", "C",]
                    .into_iter()
                    .map(String::from)
                    .collect::<Vec<_>>()
            );
        }
        other => panic!("expected StartKyoku, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 0); // dealer
            assert_eq!(pai, "?");
        }
        other => panic!("expected Tsumo, got {other:?}"),
    }
}

/// Same shape but with us as dealer (seat 0, ju=0). We get 14 tiles;
/// the 14th is our opening tsumo (kept raw, not sorted in).
#[test]
fn action_new_round_dealer_emits_start_kyoku_then_self_tsumo() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    let msg = new_round_msg(json!({
        "doras": ["1m"],
        "scores": [25000, 25000, 25000, 25000],
        "tiles": [
            "1m","2m","3m","4m","5m","6m","7m","8m","9m",
            "1p","2p","3p","4p",
            "0p"
        ],
    }));

    let events = bridge.dispatch(&msg);
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::StartKyoku {
            oya,
            tehais,
            dora_marker,
            ..
        } => {
            assert_eq!(*oya, 0);
            assert_eq!(dora_marker, "1m");
            // First 13 tiles, sorted (already in mjai order here).
            assert_eq!(
                tehais[0],
                ["1m", "2m", "3m", "4m", "5m", "6m", "7m", "8m", "9m", "1p", "2p", "3p", "4p",]
                    .map(String::from)
            );
            for s in [1, 2, 3] {
                assert!(tehais[s].iter().all(|t| t == "?"));
            }
        }
        other => panic!("expected StartKyoku, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 0);
            assert_eq!(pai, "5pr"); // 0p → red 5p
        }
        other => panic!("expected Tsumo, got {other:?}"),
    }
}

/// chang/ju/honba/liqibang explicit non-defaults are reflected verbatim.
#[test]
fn action_new_round_propagates_chang_ju_honba_liqibang() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(1);
    let msg = new_round_msg(json!({
        "chang": 1,
        "ju": 2,
        "ben": 3,
        "liqibang": 1,
        "doras": ["7m"],
        "scores": [24000, 26000, 25000, 25000],
        "tiles": ["1m","2m","3m","4m","5m","6m","7m","8m","9m","1p","2p","3p","4p"],
    }));
    let events = bridge.dispatch(&msg);
    match &events[0] {
        MjaiEvent::StartKyoku {
            bakaze,
            kyoku,
            honba,
            kyotaku,
            oya,
            scores,
            ..
        } => {
            assert_eq!(bakaze, "S");
            assert_eq!(*kyoku, 3); // ju + 1
            assert_eq!(*oya, 2);
            assert_eq!(*honba, 3);
            assert_eq!(*kyotaku, 1);
            assert_eq!(scores, &vec![24000, 26000, 25000, 25000]);
        }
        other => panic!("expected StartKyoku, got {other:?}"),
    }
}

/// Real captured 3p `ActionNewRound` payload (East 1, honba 1, dealer at
/// seat 0 = user). Confirms the bridge handles a real 3p deal end-to-end:
/// length-3 scores, length-3 tehais, dealer's 14th tile becomes opening
/// tsumo. dora_marker `4z` → `N`. `left_tile_count` 54 = 108 − 14 dead
/// wall − 13×3 dealt − 1 dealer's first draw.
#[test]
fn action_new_round_three_player_real_payload() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    let msg = new_round_msg(json!({
        "al": false,
        "ben": 1,
        "chang": 0,
        "doras": ["4z"],
        "ju": 0,
        "left_tile_count": 54,
        "liqibang": 0,
        "scores": [37000, 34000, 34000],
        "tiles": ["7s","9m","6s","8s","1m","6p","9s","1p","5z","9s","8s","2s","4p","6p"],
        "tingpais0": [],
        "tingpais1": [],
    }));
    let events = bridge.dispatch(&msg);
    assert_eq!(events.len(), 2);
    match &events[0] {
        MjaiEvent::StartKyoku {
            bakaze,
            dora_marker,
            kyoku,
            honba,
            kyotaku,
            oya,
            scores,
            tehais,
            num_players,
            ..
        } => {
            assert_eq!(bakaze, "E");
            assert_eq!(dora_marker, "N");
            assert_eq!(*kyoku, 1);
            assert_eq!(*honba, 1);
            assert_eq!(*kyotaku, 0);
            assert_eq!(*oya, 0);
            assert_eq!(*num_players, 3);
            assert_eq!(scores, &vec![37000, 34000, 34000]);
            assert_eq!(tehais.len(), 3, "no phantom 4th seat");
            // Dealer's 13 tiles, sorted, mapped (5z → P). Note the
            // captured payload has TWO 6p (index 5 in tehai and index
            // 13 = opening tsumo), so the sorted tehai has one 6p, two
            // 8s and two 9s.
            assert_eq!(
                tehais[0],
                vec!["1m", "9m", "1p", "4p", "6p", "2s", "6s", "7s", "8s", "8s", "9s", "9s", "P",]
                    .into_iter()
                    .map(String::from)
                    .collect::<Vec<_>>()
            );
            for s in [1, 2] {
                assert!(tehais[s].iter().all(|t| t == "?"));
            }
        }
        other => panic!("expected StartKyoku, got {other:?}"),
    }
    match &events[1] {
        MjaiEvent::Tsumo { actor, pai } => {
            assert_eq!(*actor, 0);
            // 14th tile in payload (6p) is the dealer's opening tsumo.
            assert_eq!(pai, "6p");
        }
        other => panic!("expected Tsumo, got {other:?}"),
    }
}

/// Synthetic 3p table: native-length scores/tehais (no padding), with the
/// user as dealer. Slimmer fixture than the real-payload test above.
#[test]
fn action_new_round_three_player_emits_native_length() {
    let mut bridge = MajsoulBridge::new(None, None);
    bridge.seat = Some(0);
    bridge.num_players = 3;
    let msg = new_round_msg(json!({
        "doras": ["1m"],
        "scores": [35000, 35000, 35000],
        "tiles": [
            "1m","9m",
            "1p","2p","3p","4p","5p","6p","7p","8p","9p",
            "1s","2s","3s"
        ],
    }));
    let events = bridge.dispatch(&msg);
    match &events[0] {
        MjaiEvent::StartKyoku {
            scores,
            tehais,
            num_players,
            ..
        } => {
            assert_eq!(*num_players, 3);
            assert_eq!(scores, &vec![35000, 35000, 35000]);
            assert_eq!(tehais.len(), 3, "no phantom 4th seat");
            for hand in tehais {
                assert_eq!(hand.len(), 13);
            }
        }
        other => panic!("expected StartKyoku, got {other:?}"),
    }
}

/// Tile count mismatch with seat role must error out (no events emitted).
#[test]
fn action_new_round_seat_role_mismatch_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    // We say we're seat 0 but ju=1 (dealer is seat 1) and we got 14 tiles.
    bridge.seat = Some(0);
    let msg = new_round_msg(json!({
        "ju": 1,
        "doras": ["1m"],
        "scores": [25000, 25000, 25000, 25000],
        "tiles": [
            "1m","2m","3m","4m","5m","6m","7m","8m","9m",
            "1p","2p","3p","4p","5p"
        ],
    }));
    let events = bridge.dispatch(&msg);
    assert!(events.is_empty(), "mismatch should produce no events");
}

/// ActionNewRound before authGame (seat unresolved) must skip gracefully.
#[test]
fn action_new_round_before_seat_resolved_skips() {
    let mut bridge = MajsoulBridge::new(None, None);
    let msg = new_round_msg(json!({
        "doras": ["1m"],
        "scores": [25000, 25000, 25000, 25000],
        "tiles": ["1m","2m","3m","4m","5m","6m","7m","8m","9m","1p","2p","3p","4p"],
    }));
    let events = bridge.dispatch(&msg);
    assert!(events.is_empty());
}
