use super::*;

fn start_game() -> AkagiEvent {
    AkagiEvent::StartGame {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        kyoku_first: None,
        aka_flag: None,
        id: Some(0),
        num_players: 4,
        game_meta: None,
    }
}

fn start_kyoku(oya: u8) -> AkagiEvent {
    // 13 tiles per hand, garbage-but-parseable.
    let one_hand: Vec<String> = (0..13).map(|_| "1m".into()).collect();
    AkagiEvent::StartKyoku {
        bakaze: "E".into(),
        dora_marker: "2m".into(),
        kyoku: 1,
        honba: 0,
        kyotaku: 0,
        oya,
        scores: vec![25_000, 25_000, 25_000, 25_000],
        tehais: vec![
            one_hand.clone(),
            one_hand.clone(),
            one_hand.clone(),
            one_hand,
        ],
        num_players: 4,
        catch_up: 0,
    }
}

/// Seat 0 holds a real hand — two 1m to pon with, and a 3m4m run — while
/// the other three are the `?` the bridge feeds for hands we cannot see.
fn start_kyoku_with_our_hand() -> AkagiEvent {
    let ours: Vec<String> = [
        "1m", "1m", "3m", "4m", "7m", "8m", "9m", "1p", "2p", "3p", "E", "E", "S",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let hidden: Vec<String> = (0..13).map(|_| "?".into()).collect();
    AkagiEvent::StartKyoku {
        bakaze: "E".into(),
        dora_marker: "2m".into(),
        kyoku: 1,
        honba: 0,
        kyotaku: 0,
        oya: 0,
        scores: vec![25_000, 25_000, 25_000, 25_000],
        tehais: vec![ours, hidden.clone(), hidden.clone(), hidden],
        num_players: 4,
        catch_up: 0,
    }
}

fn dahai(actor: u8, pai: &str) -> AkagiEvent {
    AkagiEvent::Dahai {
        actor,
        pai: pai.into(),
        tsumogiri: false,
    }
}

#[test]
fn tracker_starts_empty() {
    let t = GameTracker::new();
    assert!(t.snapshot().is_none());
    assert!(t.state().is_none());
}

/// With no game and no seat the engine has nothing to say, and saying so
/// matters: consumers fall back to their own policy on `None` rather than
/// treating it as "cannot act" and going quiet for the whole session.
#[test]
fn can_act_has_no_opinion_before_a_game() {
    assert_eq!(GameTracker::new().our_seat_can_act(), None);

    let mut t = GameTracker::new();
    t.handle(&AkagiEvent::StartGame {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        kyoku_first: None,
        aka_flag: None,
        id: None, // observer / replay: no seat of ours
        num_players: 4,
        game_meta: None,
    })
    .unwrap();
    assert_eq!(t.our_seat_can_act(), None, "no seat, no opinion");
}

/// Our own draw is a decision — there is at minimum a discard to choose.
#[test]
fn can_act_on_our_own_draw() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku_with_our_hand()).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "5s".into(),
    })
    .unwrap();
    assert_eq!(t.our_seat_can_act(), Some(true));
}

/// Regression (Hora answered with a pass press): a discard we hold no
/// claim on is not ours to answer. The engine may still be in its
/// response phase — another seat's claim puts it there, and it hands
/// every seat a `Pass` while it is — so "the legal set is non-empty" is
/// not the test; having something other than that pass is.
#[test]
fn cannot_act_on_an_opponent_discard_we_have_no_claim_on() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku_with_our_hand()).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 1,
        pai: "9p".into(),
    })
    .unwrap();
    t.handle(&dahai(1, "9p")).unwrap();
    assert_eq!(
        t.our_seat_can_act(),
        Some(false),
        "no chi from toimen, no pon, no ron"
    );
}

/// The other half: a discard we *can* pon is a decision, so the bot is
/// asked about that one and only that one.
#[test]
fn can_act_on_a_discard_we_can_claim() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku_with_our_hand()).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 1,
        pai: "1m".into(),
    })
    .unwrap();
    t.handle(&dahai(1, "1m")).unwrap();
    assert_eq!(t.our_seat_can_act(), Some(true), "two 1m in hand — pon");
}

/// A hand that has ended leaves nothing to choose. The bot still answers
/// the round's closing events — that is how it learns the hand is over —
/// and autoplay tells those answers from real decisions by asking here.
#[test]
fn cannot_act_once_the_hand_is_over() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku_with_our_hand()).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 1,
        pai: "1m".into(),
    })
    .unwrap();
    t.handle(&dahai(1, "1m")).unwrap();
    assert_eq!(t.our_seat_can_act(), Some(true), "two 1m in hand — pon");
    // Another seat's ron takes the tile we could have called.
    t.handle(&AkagiEvent::Hora {
        actor: 2,
        target: 1,
        deltas: Some(vec![0, -7_700, 7_700, 0]),
        ura_markers: None,
    })
    .unwrap();
    assert_eq!(t.our_seat_can_act(), Some(false), "after the ron");
    t.handle(&AkagiEvent::EndKyoku).unwrap();
    assert_eq!(t.our_seat_can_act(), Some(false), "after end_kyoku");

    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku_with_our_hand()).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "5s".into(),
    })
    .unwrap();
    assert_eq!(t.our_seat_can_act(), Some(true), "our draw");
    t.handle(&AkagiEvent::Ryukyoku {
        deltas: Some(vec![0; 4]),
    })
    .unwrap();
    assert_eq!(t.our_seat_can_act(), Some(false), "after an abortive draw");
}

/// Our own discard hands the window to everyone else.
#[test]
fn cannot_act_on_our_own_discard() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku_with_our_hand()).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "5s".into(),
    })
    .unwrap();
    t.handle(&dahai(0, "5s")).unwrap();
    assert_eq!(t.our_seat_can_act(), Some(false));
}

/// Drive a kyoku to just after seat 1 kakans the 5s it pon'd earlier.
/// `our_hand` seeds our seat (0); opponents' hands stay hidden exactly
/// as the bridge feeds them.
fn drive_to_kakan(our_hand: &[&str]) -> GameTracker {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    let ours: Vec<String> = our_hand.iter().map(|s| s.to_string()).collect();
    let hidden: Vec<String> = (0..13).map(|_| "?".into()).collect();
    t.handle(&AkagiEvent::StartKyoku {
        bakaze: "E".into(),
        dora_marker: "2m".into(),
        kyoku: 1,
        honba: 0,
        kyotaku: 0,
        oya: 0,
        scores: vec![25_000, 25_000, 25_000, 25_000],
        tehais: vec![ours, hidden.clone(), hidden.clone(), hidden.clone()],
        num_players: 4,
        catch_up: 0,
    })
    .unwrap();
    // Seat 2 throws a 5s; seat 1 pons it.
    t.handle(&AkagiEvent::Tsumo {
        actor: 2,
        pai: "?".into(),
    })
    .unwrap();
    t.handle(&dahai(2, "5s")).unwrap();
    t.handle(&AkagiEvent::Pon {
        actor: 1,
        target: 2,
        pai: "5s".into(),
        consumed: ["5s".into(), "5s".into()],
    })
    .unwrap();
    // Turn order reaches seat 1 again; it draws the last 5s and kakans.
    // Hidden seats draw `?`; our own draw and every discard are real —
    // that is exactly what the bridge feeds.
    for (actor, draw, discard) in [(1u8, "?", "1z"), (2, "?", "3z"), (3, "?", "4z")] {
        t.handle(&AkagiEvent::Tsumo {
            actor,
            pai: draw.into(),
        })
        .unwrap();
        t.handle(&dahai(actor, discard)).unwrap();
    }
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "2z".into(),
    })
    .unwrap();
    t.handle(&dahai(0, "2z")).unwrap();
    t.handle(&AkagiEvent::Tsumo {
        actor: 1,
        pai: "5s".into(),
    })
    .unwrap();
    t.handle(&AkagiEvent::Kakan {
        actor: 1,
        pai: "5s".into(),
        consumed: ["5s".into(), "5s".into(), "5s".into()],
    })
    .unwrap();
    t
}

/// Regression (2026-08-22, West 1): an opponent's kakan that completes
/// our hand must surface as a real decision window — `can_act` true and
/// a legal Ron — not as engine silence that leaves the bot unasked and
/// autoplay with nothing to click until a human takes the ron.
#[test]
fn can_act_on_a_kakan_we_can_rob() {
    // Menzen tanyao waiting on 5s (`234m 567m 234p 567p 5s`).
    let t = drive_to_kakan(&[
        "2m", "3m", "4m", "5m", "6m", "7m", "2p", "3p", "4p", "5p", "6p", "7p", "5s",
    ]);
    assert_eq!(t.our_seat_can_act(), Some(true));

    let legal = t.state().unwrap()._get_legal_actions_internal(0);
    assert!(
        legal
            .iter()
            .any(|a| a.action_type == riichienv_core::action::ActionType::Ron),
        "the robbed 5s must be a legal ron (legal: {legal:?})"
    );
    assert_eq!(
        t.snapshot().unwrap().phase,
        crate::game_state::snapshot::Phase::WaitResponse
    );
}

/// A kakan our hand has no claim on is the engine saying "not yours" —
/// same as an unclaimable discard.
#[test]
fn cannot_act_on_a_kakan_we_cannot_rob() {
    // Same shape but waiting on 8s.
    let t = drive_to_kakan(&[
        "2m", "3m", "4m", "5m", "6m", "7m", "2p", "3p", "4p", "5p", "6p", "7p", "8s",
    ]);
    assert_eq!(t.our_seat_can_act(), Some(false));
}

#[test]
fn start_game_constructs_state() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    let snap = t.snapshot().expect("snapshot after start_game");
    assert_eq!(snap.players.len(), 4);
    assert_eq!(snap.bakaze, "E");
    // Constructor seeded each player with the rule's starting score.
    for p in &snap.players {
        assert!(p.score > 0);
    }
}

#[test]
fn start_kyoku_propagates_oya_and_scores() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku(2)).unwrap();
    let snap = t.snapshot().unwrap();
    assert_eq!(snap.oya, 2);
    assert_eq!(snap.honba, 0);
    for p in &snap.players {
        assert_eq!(p.score, 25_000);
    }
}

#[test]
fn none_event_is_skipped() {
    let mut t = GameTracker::new();
    // No state yet → handle(None) shouldn't panic or construct anything.
    t.handle(&AkagiEvent::None).unwrap();
    assert!(t.state().is_none());
}

#[test]
fn second_start_game_resets_state() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku(3)).unwrap();
    let first = t.snapshot().unwrap();
    assert_eq!(first.oya, 3);

    // New game with default oya=0 from constructor.
    t.handle(&start_game()).unwrap();
    let second = t.snapshot().unwrap();
    assert_eq!(second.oya, 0, "fresh state defaults to oya=0");
}

fn start_game_with_seat(seat: Option<u8>) -> AkagiEvent {
    AkagiEvent::StartGame {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        kyoku_first: None,
        aka_flag: None,
        id: seat,
        num_players: 4,
        game_meta: None,
    }
}

#[test]
fn start_game_replaces_our_seat_each_time() {
    let mut t = GameTracker::new();
    // First game — seat 0.
    t.handle(&start_game_with_seat(Some(0))).unwrap();
    assert_eq!(t.our_seat(), Some(0));

    // Second game — seat 2 (different table position).
    t.handle(&start_game_with_seat(Some(2))).unwrap();
    assert_eq!(t.our_seat(), Some(2), "must adopt new seat");

    // Third game — observer/replay mode, no perspective tag.
    // Stale Some(2) MUST NOT carry over.
    t.handle(&start_game_with_seat(None)).unwrap();
    assert_eq!(
        t.our_seat(),
        None,
        "untagged start_game must clear stale seat"
    );

    // Fourth game — back to seat 1.
    t.handle(&start_game_with_seat(Some(1))).unwrap();
    assert_eq!(t.our_seat(), Some(1));
}

/// Regression (issue #149): `riichienv-core 0.4.8` grows a hidden seat's
/// `hand` every turn — `Tsumo` pushes the unknown drawn tile but the
/// following `Dahai` removes by matching the *known* discard, which never
/// matches, so nothing is removed. The snapshot must reconstruct the
/// concealed count (`seat_tehai`) so an opponent never shows > 13 backs.
#[test]
fn opponent_tehai_count_does_not_grow() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap(); // observer = seat 0 (start_game id=0)
    t.handle(&start_kyoku(0)).unwrap();

    // Seat 1 (a hidden opponent) draws an unknown tile and discards a known
    // one, several times — the exact path that inflates the engine's hand.
    for _ in 0..6 {
        t.handle(&AkagiEvent::Tsumo {
            actor: 1,
            pai: "?".into(),
        })
        .unwrap();
        t.handle(&AkagiEvent::Dahai {
            actor: 1,
            pai: "3p".into(),
            tsumogiri: true,
        })
        .unwrap();
    }

    // Precondition: the underlying engine hand really did inflate.
    assert!(
        t.state().unwrap().players[1].hand.len() > 13,
        "engine hand should be inflated by unmatched discards"
    );

    let snap = t.snapshot().unwrap();
    // …but the snapshot stays at the true concealed size (no melds → 13).
    assert_eq!(snap.players[1].tehai.len(), 13);
    // The observer's own hand is untouched (engine tracks it correctly).
    assert_eq!(snap.players[0].tehai.len(), 13);
}

/// Regression: `riichienv-core 0.4.8::apply_mjai_event(Dahai)` does not
/// populate `discard_from_hand` / `discard_is_riichi`, so the snapshot
/// fell back to defaults and the mahgen river rendered with no
/// tedashi/tsumogiri/riichi markers. We patch the parallel arrays
/// inside `handle()` — verify the snapshot exposes correct flags.
#[test]
fn dahai_marker_arrays_stay_in_sync() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku(0)).unwrap();

    // Tsumogiri 1m (drew 1m, immediate cut).
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "1m".into(),
    })
    .unwrap();
    t.handle(&AkagiEvent::Dahai {
        actor: 0,
        pai: "1m".into(),
        tsumogiri: true,
    })
    .unwrap();

    // Tedashi 1m (drew 2m, cut a 1m from hand).
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "2m".into(),
    })
    .unwrap();
    t.handle(&AkagiEvent::Dahai {
        actor: 0,
        pai: "1m".into(),
        tsumogiri: false,
    })
    .unwrap();

    // Riichi declaration — Reach event then Dahai commits riichi.
    t.handle(&AkagiEvent::Tsumo {
        actor: 0,
        pai: "3m".into(),
    })
    .unwrap();
    t.handle(&AkagiEvent::Reach {
        actor: 0,
        pai: None,
    })
    .unwrap();
    t.handle(&AkagiEvent::Dahai {
        actor: 0,
        pai: "1m".into(),
        tsumogiri: false,
    })
    .unwrap();

    let snap = t.snapshot().unwrap();
    let p0 = &snap.players[0];
    assert_eq!(p0.river.len(), 3, "three discards recorded");

    // 1: tsumogiri, no riichi
    assert!(!p0.river[0].tedashi);
    assert!(!p0.river[0].is_riichi);
    // 2: tedashi, no riichi
    assert!(p0.river[1].tedashi);
    assert!(!p0.river[1].is_riichi);
    // 3: tedashi + riichi commit
    assert!(p0.river[2].tedashi);
    assert!(p0.river[2].is_riichi);

    assert_eq!(p0.riichi_declaration_index, Some(2));
}

/// Regression (issue #153): `riichienv-core 0.4.8` drops the naki `target`
/// (stores the meld with `from_who = -1`) and never removes a claimed tile
/// from the discarder's `discards`. The tracker patches `from_who` back to
/// the real discarder, and the snapshot flags the claimed discard so the
/// rendered river hides it while the analysis-facing entry is retained.
#[test]
fn pon_records_discarder_and_hides_called_tile() {
    use crate::game_state::mahgen_view::MahgenView;

    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap(); // observer = seat 0
    t.handle(&start_kyoku(0)).unwrap();

    // Seat 2 (toimen of seat 0) discards 1m; seat 0 pons it. start_kyoku
    // deals everyone 13×1m, so seat 0 holds the two 1m it consumes.
    t.handle(&AkagiEvent::Tsumo {
        actor: 2,
        pai: "1m".into(),
    })
    .unwrap();
    t.handle(&AkagiEvent::Dahai {
        actor: 2,
        pai: "1m".into(),
        tsumogiri: true,
    })
    .unwrap();
    t.handle(&AkagiEvent::Pon {
        actor: 0,
        target: 2,
        pai: "1m".into(),
        consumed: ["1m".into(), "1m".into()],
    })
    .unwrap();

    let snap = t.snapshot().unwrap();

    // Fix 1: the meld records the real discarder (toimen = seat 2), not the
    // riichienv-core `-1` default that `call_side` renders as kamicha.
    assert_eq!(
        snap.players[0].melds[0].from_who, 2,
        "meld must record the discarder seat"
    );

    // Fix 2: seat 2's lone discard is flagged claimed but kept in the list
    // so the analysis engine still sees it as genbutsu.
    assert_eq!(snap.players[2].river.len(), 1);
    assert!(
        snap.players[2].river[0].called,
        "claimed discard is retained but flagged"
    );

    // The rendered strings reflect both fixes: pon rotated toward toimen
    // (middle slot), discarder's river empty.
    let view = MahgenView::from_snapshot(&snap);
    assert_eq!(
        view.players[0].melds[0], "1_11m",
        "pon rotated toward toimen"
    );
    assert_eq!(view.players[2].river, "", "claimed tile hidden from river");
}

#[test]
fn three_player_start_game_is_ignored() {
    let mut t = GameTracker::new();
    let ev = AkagiEvent::StartGame {
        names: vec!["a".into(), "b".into(), "c".into()],
        kyoku_first: None,
        aka_flag: None,
        id: Some(1),
        num_players: 3,
        game_meta: None,
    };
    t.handle(&ev).unwrap();
    assert!(t.state().is_none());
    assert!(t.snapshot().is_none());

    // Switch back to 4p: state initialized cleanly.
    t.handle(&start_game_with_seat(Some(2))).unwrap();
    assert!(t.state().is_some());
    assert_eq!(t.num_players(), Some(4));
}

#[test]
fn events_seen_counter_advances() {
    let mut t = GameTracker::new();
    t.handle(&start_game()).unwrap();
    t.handle(&start_kyoku(0)).unwrap();
    t.handle(&AkagiEvent::None).unwrap();
    assert_eq!(t.events_seen, 3);
}
