use super::*;
use crate::game_state::snapshot::GameStateSnapshot;

/// Build a closed-hand GameState where seat `actor` is in chiitoitsu
/// tenpai for `8s` (tile id 100, 34-space index 25). Used by the
/// `evaluate_hora_4p_*` tests below — we set `drawn_tile` (tsumo) or
/// `last_discard` (ron) to a second copy of 8s (id 101) after running
/// `start_kyoku`-equivalent setup.
///
/// Tile IDs are in 136-space; we pick the lowest copy of each tile to
/// keep things deterministic and avoid red-five sentinels (16/52/88).
/// Encoding cheat-sheet: `id / 4` gives the 34-space index — manzu 0-8
/// (1m..9m), pinzu 9-17 (1p..9p), souzu 18-26 (1s..9s), honors 27-33.
/// So 100/4=25 is 8s, not 7s.
///
/// Pushes one fake non-actor discard so the `tsumo_first_turn`
/// workaround in `evaluate_hora_4p` evaluates to `false` — these tests
/// want to exercise mid-round chiitoitsu scoring, not tenhou/chiihou
/// yakuman. (See `evaluate_hora_4p_tsumo_first_turn_*` for tests that
/// actually exercise the first-turn path.)
fn chiitoitsu_state(actor: u8, oya: u8) -> GameState {
    let rule = riichienv_core::rule::GameRule::default_tenhou();
    // Seeded, like `chiitoitsu_state_3p`: `GameState::new` runs
    // `_initialize_round`, which shuffles a wall and flips dora — none of
    // which these tests want a say in.
    let mut s = GameState::new(0, true, Some(42), 0, rule);
    s.oya = oya;
    s.round_wind = 0; // East
    s.honba = 0;
    s.riichi_sticks = 0;
    s.is_first_turn = false;

    // `_initialize_round` also *deals*, which leaves the dealer's first draw
    // sitting in `drawn_tile`. Every test below supplies its own winning
    // tile, so that stray one is never wanted — and it is actively harmful:
    // `evaluate_hora_4p` reads `drawn_tile` as the winning tile, so a dealt
    // tile that happened to be an 8s completed this fixture's chiitoitsu
    // wait and made `evaluate_hora_4p_returns_none_when_no_win_tile` fail.
    // Unseeded, that was a ~3%-per-run coin flip in CI (#194).
    s.drawn_tile = None;
    s.last_discard = None;

    // 11m 22m 33p 44p 66s 77s + tenpai-on-8s (13 tiles).
    let hand = vec![
        0, 1, // 1m 1m
        4, 5, // 2m 2m
        44, 45, // 3p 3p
        48, 49, // 4p 4p
        92, 93, // 6s 6s
        96, 97,  // 7s 7s
        100, // 8s (lone — chiitoitsu wait)
    ];
    s.players[actor as usize].hand = hand;

    // Push a sentinel discard from a different seat so the first-turn
    // workaround sees a non-empty river somewhere and skips
    // tenhou/chiihou.
    let other = (actor + 1) % 4;
    s.players[other as usize].discards.push(0); // 1m

    s
}

#[test]
fn evaluate_hora_4p_tsumo_chiitoitsu_dealer() {
    // Dealer (oya=0) tsumo on 8s, chiitoitsu shape. Closed hand →
    // chiitoitsu (2 han) + menzen tsumo (1 han) at the very least.
    // Score must be a positive multiple of 100 with han ≥ 1.
    let mut s = chiitoitsu_state(0, 0);
    s.drawn_tile = Some(101); // 8s (second copy)
    s.players[0].hand.push(101);

    let info = evaluate_hora_4p(&s, 0, true).expect("winning shape");
    assert!(info.han >= 1, "han = {}", info.han);
    assert!(info.points > 0, "points = {}", info.points);
    assert!(info.points.is_multiple_of(100), "points = {}", info.points);
}

#[test]
fn evaluate_hora_4p_ron_chiitoitsu_non_dealer() {
    // Non-dealer (oya=1) ron on 8s discarded by seat 1. Chiitoitsu → 2 han.
    // riichienv stores last_discard as (actor, tile) — discarder first.
    let mut s = chiitoitsu_state(0, 1);
    s.last_discard = Some((1, 101)); // discarder = seat 1, tile = 8s

    let info = evaluate_hora_4p(&s, 0, false).expect("winning shape");
    assert!(info.han >= 2, "han = {}", info.han);
    assert!(info.fu >= 20, "fu = {}", info.fu);
    assert!(info.points > 0, "points = {}", info.points);
    assert_eq!(info.win_tile, "8s", "win tile must come from tile slot");
}

/// Regression: `evaluate_hora_4p` previously read `last_discard.0` as
/// the win tile, but riichienv stores it as `(actor, tile)`. With seat
/// 1 discarding 8s, the bug extracted seat=1 → win_tile_34=0 → "1m",
/// the hand-evaluator failed to find a winning shape, and the function
/// returned `None`. The frontend then showed no score for ron actions.
#[test]
fn evaluate_hora_4p_ron_uses_tile_not_discarder_seat() {
    let mut s = chiitoitsu_state(0, 1);
    // Discarder seat (1) and the tile (8s = 101) deliberately differ.
    // If we ever regress to reading the actor slot, win_tile_34 would
    // be 0 (1m) and we'd get None back.
    s.last_discard = Some((1, 101));
    let info = evaluate_hora_4p(&s, 0, false)
        .expect("winning shape — tile slot must be read for the ron tile");
    assert_eq!(info.win_tile, "8s");
}

/// Regression: every menzen tsumo used to score as tenhou/chiihou
/// yakuman (32000 non-dealer / 48000 dealer) because riichienv-core
/// 0.4.8's `apply_mjai_event` initializes `is_first_turn = true` on
/// `start_kyoku` and never flips it back to `false` (only the
/// replay-mode `apply_log_action` does). We now derive the first-turn
/// condition from `players[].discards` + `players[].melds` instead of
/// trusting the stuck flag.
#[test]
fn evaluate_hora_4p_tsumo_not_first_turn_when_actor_has_discarded() {
    // Non-dealer (seat 0, oya=1) chiitoitsu tsumo on 7s. The actor's
    // own river is non-empty, so it can't possibly be chiihou.
    let mut s = chiitoitsu_state(0, 1);
    s.players[0].discards.push(0); // actor has already discarded
    s.is_first_turn = true; // simulate the riichienv flag being stuck
    s.drawn_tile = Some(101);
    s.players[0].hand.push(101);

    let info = evaluate_hora_4p(&s, 0, true).expect("winning shape");
    assert!(!info.yakuman, "must not score as chiihou yakuman");
    assert!(
        info.points < 32_000,
        "non-dealer mid-round chiitoitsu tsumo cannot reach 32000 — got {}",
        info.points,
    );
}

/// Tenhou/chiihou should still apply when the state genuinely shows a
/// first-turn tsumo: nobody has discarded or called yet.
#[test]
fn evaluate_hora_4p_tsumo_first_turn_triggers_chiihou() {
    // chiitoitsu_state pushes a sentinel discard for the workaround;
    // strip every river so the workaround sees a true first turn.
    let mut s = chiitoitsu_state(0, 1);
    for p in &mut s.players {
        p.discards.clear();
    }
    s.drawn_tile = Some(101);
    s.players[0].hand.push(101);

    let info = evaluate_hora_4p(&s, 0, true).expect("winning shape");
    assert!(info.yakuman, "non-dealer first-turn tsumo is chiihou");
    // Chiihou (single yakuman) non-dealer = 16000 + 8000*2 = 32000.
    assert_eq!(info.points, 32_000);
}

/// Any open meld anywhere on the table breaks first-turn yakuman.
#[test]
fn evaluate_hora_4p_tsumo_first_turn_blocked_by_any_meld() {
    use riichienv_core::types::{Meld, MeldType};
    let mut s = chiitoitsu_state(0, 1);
    for p in &mut s.players {
        p.discards.clear();
    }
    // A pon by some other seat — calls have happened, so chiihou is off.
    s.players[2].melds.push(Meld {
        meld_type: MeldType::Pon,
        tiles: vec![0, 1, 2],
        opened: true,
        from_who: -1,
        called_tile: Some(0),
    });
    s.drawn_tile = Some(101);
    s.players[0].hand.push(101);

    let info = evaluate_hora_4p(&s, 0, true).expect("winning shape");
    assert!(!info.yakuman, "calls present → no chiihou");
}

#[test]
fn evaluate_hora_4p_returns_none_when_not_a_win() {
    // Default GameState has empty hands → not a winning shape.
    let rule = riichienv_core::rule::GameRule::default_tenhou();
    let mut s = GameState::new(0, true, None, 0, rule);
    s.drawn_tile = Some(0);
    assert!(evaluate_hora_4p(&s, 0, true).is_none());
}

#[test]
fn evaluate_hora_4p_returns_none_when_no_win_tile() {
    // Winning shape in hand but `drawn_tile` is None and `last_discard`
    // is None — we can't infer the winning tile.
    let s = chiitoitsu_state(0, 0);
    // Pin the premise, don't just assume it. This test spent its whole life
    // asserting a conclusion that rested on a fixture which quietly handed
    // it a dealt `drawn_tile`; the assertion below only held while that tile
    // happened not to complete the hand (#194).
    assert!(
        s.drawn_tile.is_none() && s.last_discard.is_none(),
        "the fixture must carry no winning tile, or this test proves nothing"
    );
    assert!(evaluate_hora_4p(&s, 0, true).is_none());
    assert!(evaluate_hora_4p(&s, 0, false).is_none());
}

#[test]
fn evaluate_hora_4p_returns_none_for_oob_actor() {
    let mut s = chiitoitsu_state(0, 0);
    s.drawn_tile = Some(101);
    assert!(evaluate_hora_4p(&s, 99, true).is_none());
}

#[test]
fn ron_3han_30fu_non_dealer_no_honba() {
    let s = calculate_score(3, 30, false, false, 0, 4);
    // 30 fu × 2^(2+3) = 960 base; non-dealer ron = ceil_100(960*4) = 3900.
    assert_eq!(s.total, 3900);
    assert_eq!(s.pay_ron, 3900);
}

#[test]
fn mangan_dealer_tsumo() {
    // 5 han = mangan; dealer tsumo = 4000 from each ko = 12000.
    let s = calculate_score(5, 30, true, true, 0, 4);
    assert_eq!(s.total, 12_000);
    assert_eq!(s.pay_tsumo_ko, 4_000);
}

#[test]
fn honba_adds_300_to_ron_4p() {
    let base = calculate_score(2, 30, false, false, 0, 4);
    let with_honba = calculate_score(2, 30, false, false, 1, 4);
    // 4p ron honba = 300 added to ron pay + total.
    assert_eq!(with_honba.total, base.total + 300);
    assert_eq!(with_honba.pay_ron, base.pay_ron + 300);
}

#[test]
fn waits_finds_chiitoitsu_tanki() {
    // 6 pairs + a lone 7m → chiitoitsu tenpai on 7m. Standard
    // interpretations also yield 1m and 4m via overlapping runs
    // (11+234+234+567+56 waits on 4m, etc.), so assert membership
    // rather than exact equality.
    let waits = waits_for("1122334455667m").unwrap();
    assert!(waits.contains(&"7m".into()), "got {waits:?}");
}

#[test]
fn waits_returns_empty_for_non_tenpai() {
    // Random shanten ≥ 1 hand.
    let waits = waits_for("123456789m12345p").unwrap();
    assert!(waits.is_empty());
}

#[test]
fn is_tenpai_consistent_with_waits() {
    let hand = "1122334455667m";
    assert!(is_tenpai(hand).unwrap());
    assert!(!waits_for(hand).unwrap().is_empty());
}

/// Regression for the Tenhou hora-points mismatch (issue: dealer
/// riichi+ippatsu+dora+aka was scored as 8300 instead of 12600). Drives
/// the live `GameTracker` (replay path through `apply_mjai_event`) to
/// reproduce the exact state at bot-decision time, then evaluates the
/// hora score. Pre-fix the test fails with `han=3, points=8300` because
/// riichienv-core 0.4.8's `apply_mjai_event(ReachAccepted)` doesn't set
/// `ippatsu_cycle = true`; the tracker now patches that lifecycle.
#[test]
fn evaluate_hora_after_replay_counts_ippatsu_for_dealer_ron() {
    use crate::game_state::tracker::GameTracker;
    use crate::schema::MjaiEvent as E;

    let mut t = GameTracker::new();
    t.handle(&E::StartGame {
        names: vec!["a".into(), "b".into(), "c".into(), "d".into()],
        kyoku_first: None,
        aka_flag: None,
        id: Some(0),
        num_players: 4,
        game_meta: None,
    })
    .unwrap();
    t.handle(&E::StartKyoku {
        bakaze: "E".into(),
        dora_marker: "9p".into(),
        kyoku: 1,
        honba: 2,
        kyotaku: 0,
        oya: 0,
        scores: vec![36_000, 28_000, 28_000, 28_000],
        tehais: vec![
            [
                "C", "6p", "4m", "3p", "8s", "3m", "2p", "1m", "N", "P", "9p", "W", "7p",
            ]
            .iter()
            .map(|s| (*s).into())
            .collect(),
            vec!["?".into(); 13],
            vec!["?".into(); 13],
            vec!["?".into(); 13],
        ],
        num_players: 4,
        catch_up: 0,
    })
    .unwrap();

    // Each row: (actor, drawn_tile, dahai_tile). Tsumogiri inferred from
    // equality; non-actor draws use "?" since the bridge feeds the
    // observer perspective.
    let turns: &[(u8, &str, &str)] = &[
        (0, "C", "W"),
        (1, "?", "6s"),
        (2, "?", "2s"),
        (3, "?", "7m"),
        (0, "E", "N"),
        (1, "?", "8p"),
        (2, "?", "P"),
        (3, "?", "6s"),
        (0, "3p", "1m"),
        (1, "?", "3s"),
        (2, "?", "3m"),
        (3, "?", "6s"),
        (0, "8s", "9p"),
        (1, "?", "3m"),
        (2, "?", "S"),
        (3, "?", "2p"),
        (0, "5sr", "P"),
        (1, "?", "E"),
        (2, "?", "4s"),
        (3, "?", "W"),
        (0, "1s", "1s"),
        (1, "?", "4p"),
        (2, "?", "2s"),
        (3, "?", "7m"),
        (0, "7m", "7m"),
        (1, "?", "8s"),
        (2, "?", "2m"),
        (3, "?", "3p"),
        (0, "1p", "3p"),
        (1, "?", "9m"),
        (2, "?", "4s"),
        (3, "?", "3s"),
        (0, "5p", "E"),
        (1, "?", "1m"),
        (2, "?", "S"),
        (3, "?", "F"),
        (0, "7s", "5sr"),
        (1, "?", "9p"),
        (2, "?", "8m"),
        (3, "?", "5m"),
    ];
    for &(actor, draw, dahai) in turns {
        t.handle(&E::Tsumo {
            actor,
            pai: draw.into(),
        })
        .unwrap();
        t.handle(&E::Dahai {
            actor,
            pai: dahai.into(),
            tsumogiri: draw == dahai,
        })
        .unwrap();
    }

    // Reach + reach-discard 7s + reach_accepted for actor 0.
    t.handle(&E::Tsumo {
        actor: 0,
        pai: "8s".into(),
    })
    .unwrap();
    t.handle(&E::Reach {
        actor: 0,
        pai: None,
    })
    .unwrap();
    t.handle(&E::Dahai {
        actor: 0,
        pai: "7s".into(),
        tsumogiri: false,
    })
    .unwrap();
    t.handle(&E::ReachAccepted { actor: 0 }).unwrap();

    // One full go-around inside the ippatsu window: actor 1 then actor 2
    // discards 5mr (the ron tile).
    t.handle(&E::Tsumo {
        actor: 1,
        pai: "?".into(),
    })
    .unwrap();
    t.handle(&E::Dahai {
        actor: 1,
        pai: "S".into(),
        tsumogiri: false,
    })
    .unwrap();
    t.handle(&E::Tsumo {
        actor: 2,
        pai: "?".into(),
    })
    .unwrap();
    t.handle(&E::Dahai {
        actor: 2,
        pai: "5mr".into(),
        tsumogiri: false,
    })
    .unwrap();

    let info = t.evaluate_hora(0, false).expect("winning shape");
    // Pre-fix: (han=3, fu=40, points=8300) — ippatsu missing on replay.
    // Post-fix: dealer mangan 12000 + 2*300 honba = 12600.
    assert_eq!(
        (info.han, info.fu, info.points, info.win_tile.as_str()),
        (4, 40, 12_600, "5mr"),
        "riichi+ippatsu+dora+aka dealer ron must score 12600 with honba=2",
    );
}

#[test]
fn tenhou_chooses_the_best_winning_tile_but_chiihou_uses_the_draw() {
    // In each hand the physical draw completes a single-yakuman wait.
    // Reassigning the drawn tile yields the double version, plus tenhou.
    let mut kokushi = [0; 34];
    for i in [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33] {
        kokushi[i] = 1;
    }
    kokushi[33] = 2;
    let mut nine_gates = [0; 34];
    nine_gates[..9].copy_from_slice(&[3, 1, 1, 1, 2, 1, 1, 1, 3]);
    let mut four_triplets = [0; 34];
    for i in [0, 10, 20, 31] {
        four_triplets[i] = 3;
    }
    four_triplets[32] = 2;
    for hand in [kokushi, nine_gates, four_triplets] {
        assert_eq!(first_draw_yakuman(&hand, 0, true), 3);
        assert_eq!(first_draw_yakuman(&hand, 0, false), 2);
    }
}

#[test]
fn tid34_covers_all_suits_and_honors() {
    assert_eq!(tid34_to_mjai(0), "1m");
    assert_eq!(tid34_to_mjai(8), "9m");
    assert_eq!(tid34_to_mjai(9), "1p");
    assert_eq!(tid34_to_mjai(17), "9p");
    assert_eq!(tid34_to_mjai(18), "1s");
    assert_eq!(tid34_to_mjai(26), "9s");
    assert_eq!(tid34_to_mjai(27), "E");
    assert_eq!(tid34_to_mjai(33), "C");
}

#[test]
fn majsoul_tenpai_waits_distinguishes_red5_and_takame() {
    use crate::game_state::snapshot::{Phase, PlayerSnapshot};

    // Non-dealer (seat 1, oya 0), East 1, 0 honba, dora indicator 9z -> C (not in hand).
    // Hand: 234m 234p 34s 678p 99s -> waits on 2s (sanshoku+pinfu = 3 han) and 5s/5sr (pinfu = 1 han / +aka = 2 han).
    let tehai: Vec<String> = [
        "2m", "3m", "4m", "2p", "3p", "4p", "3s", "4s", "6p", "7p", "8p", "9s", "9s",
    ]
    .iter()
    .map(|s| (*s).to_string())
    .collect();
    let make_p = |seat: u8, t: Vec<String>| PlayerSnapshot {
        seat,
        tehai: t,
        melds: Vec::new(),
        river: Vec::new(),
        score: 25_000,
        riichi_declared: false,
        riichi_stage: false,
        double_riichi: false,
        riichi_declaration_index: None,
        drawn_tile: None,
    };
    let snap = GameStateSnapshot {
        bakaze: "E".into(),
        kyoku: 1,
        honba: 0,
        kyotaku: 0,
        oya: 0,
        current_player: 0,
        turn_count: 4,
        phase: Phase::WaitAct,
        is_done: false,
        num_players: 4,
        players: vec![
            make_p(0, vec!["?".into(); 13]),
            make_p(1, tehai.clone()),
            make_p(2, vec!["?".into(); 13]),
            make_p(3, vec!["?".into(); 13]),
        ],
        dora_markers: vec!["F".into()],
        our_seat: Some(1),
    };

    let waits = evaluate_tenpai_waits_majsoul_4p(&snap, 1, &tehai, false, false);
    // Expect 2s (x4), 5sr (x1), 5s (x3)
    assert_eq!(waits.len(), 3, "got {waits:?}");
    assert_eq!(waits[0].tile, "2s");
    assert_eq!(waits[0].left, 4);
    assert_eq!(waits[0].ron_points, Some(3900)); // Pinfu(1)+Sanshoku(2) 30fu = 3900
    assert_eq!(waits[0].tsumo_points, Some(5200)); // MenzenTsumo+Pinfu+Sanshoku 4han 20fu = 1300*2+2600 = 5200

    assert_eq!(waits[1].tile, "5sr");
    assert_eq!(waits[1].left, 1);
    assert_eq!(waits[1].ron_points, Some(2000)); // Pinfu(1)+Aka(1) 30fu = 2000
    assert_eq!(waits[1].tsumo_points, Some(2700)); // MenzenTsumo+Pinfu+Aka 3han 20fu = 700*2+1300 = 2700

    assert_eq!(waits[2].tile, "5s");
    assert_eq!(waits[2].left, 3);
    assert_eq!(waits[2].ron_points, Some(1000)); // Pinfu(1) 30fu = 1000
    assert_eq!(waits[2].tsumo_points, Some(1500)); // MenzenTsumo+Pinfu 2han 20fu = 400*2+700 = 1500
}

#[test]
fn suuankou_tanki_scores_double_yakuman_on_ron_and_tsumo() {
    use crate::game_state::snapshot::{Phase, PlayerSnapshot};

    // 111m 222m 333p 444s 9p -> lone tanki wait on 9p (2x yakuman = 64000 non-dealer).
    let tehai: Vec<String> = [
        "1m", "1m", "1m", "2m", "2m", "2m", "3p", "3p", "3p", "4s", "4s", "4s", "9p",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let make_p = |seat: u8, t: Vec<String>| PlayerSnapshot {
        seat,
        tehai: t,
        melds: Vec::new(),
        river: Vec::new(),
        score: 25_000,
        riichi_declared: false,
        riichi_stage: false,
        double_riichi: false,
        riichi_declaration_index: None,
        drawn_tile: None,
    };
    let snap = GameStateSnapshot {
        bakaze: "E".into(),
        kyoku: 1,
        honba: 0,
        kyotaku: 0,
        oya: 0,
        current_player: 0,
        turn_count: 6,
        phase: Phase::WaitAct,
        is_done: false,
        num_players: 4,
        players: vec![
            make_p(0, vec!["?".into(); 13]),
            make_p(1, tehai.clone()),
            make_p(2, vec!["?".into(); 13]),
            make_p(3, vec!["?".into(); 13]),
        ],
        dora_markers: vec!["F".into()],
        our_seat: Some(1),
    };

    let waits = evaluate_tenpai_waits_majsoul_4p(&snap, 1, &tehai, false, false);
    assert_eq!(waits.len(), 1, "got {waits:?}");
    assert_eq!(waits[0].tile, "9p");
    assert_eq!(waits[0].ron_points, Some(64_000));
    assert_eq!(waits[0].tsumo_points, Some(64_000));

    // Verify live `evaluate_hora_4p` also scores both ron and tsumo as 2x yakuman.
    let mut s_ron = chiitoitsu_state(0, 1);
    s_ron.players[0].hand = vec![0, 1, 2, 4, 5, 6, 44, 45, 46, 84, 85, 86, 68]; // + 9p (68)
    s_ron.last_discard = Some((1, 69)); // 2nd copy of 9p
    let ron_info = evaluate_hora_4p(&s_ron, 0, false).expect("suuankou tanki ron");
    assert_eq!(
        (ron_info.points, ron_info.han, ron_info.yakuman),
        (64_000, 26, true)
    );

    let mut s_tsumo = chiitoitsu_state(0, 1);
    s_tsumo.players[0].hand = vec![0, 1, 2, 4, 5, 6, 44, 45, 46, 84, 85, 86, 68, 69];
    s_tsumo.drawn_tile = Some(69);
    // Before actor 0 has discarded, uninterrupted first draw stacks Chiihou (1x) + Suuankou Tanki (2x) = 3x.
    let chiihou_info = evaluate_hora_4p(&s_tsumo, 0, true).expect("chiihou + suuankou tanki");
    assert_eq!(
        (chiihou_info.points, chiihou_info.han, chiihou_info.yakuman),
        (96_000, 39, true)
    );
    // Mid-round (actor 0 has already discarded): pure Suuankou Tanki = 2x (64000).
    s_tsumo.players[0].discards.push(108);
    let tsumo_info = evaluate_hora_4p(&s_tsumo, 0, true).expect("suuankou tanki tsumo");
    assert_eq!(
        (tsumo_info.points, tsumo_info.han, tsumo_info.yakuman),
        (64_000, 26, true)
    );
}

#[test]
fn daisangen_sequence_wait_does_not_false_trigger_suuankou_tanki() {
    use crate::game_state::snapshot::{Phase, PlayerSnapshot};

    // PPP FFF CCC 222m 3m -> waits on 1m (1x Daisangen), 3m (1x Daisangen + 2x Suuankou Tanki = 3x),
    // and 4m (1x Daisangen: 222m + 3m + 4m = 234m + 22m, NOT Suuankou).
    let tehai: Vec<String> = [
        "P", "P", "P", "F", "F", "F", "C", "C", "C", "2m", "2m", "2m", "3m",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let make_p = |seat: u8, t: Vec<String>| PlayerSnapshot {
        seat,
        tehai: t,
        melds: Vec::new(),
        river: Vec::new(),
        score: 25_000,
        riichi_declared: false,
        riichi_stage: false,
        double_riichi: false,
        riichi_declaration_index: None,
        drawn_tile: None,
    };
    let snap = GameStateSnapshot {
        bakaze: "E".into(),
        kyoku: 1,
        honba: 0,
        kyotaku: 0,
        oya: 0,
        current_player: 0,
        turn_count: 6,
        phase: Phase::WaitAct,
        is_done: false,
        num_players: 4,
        players: vec![
            make_p(0, vec!["?".into(); 13]),
            make_p(1, tehai.clone()),
            make_p(2, vec!["?".into(); 13]),
            make_p(3, vec!["?".into(); 13]),
        ],
        dora_markers: vec!["9s".into()],
        our_seat: Some(1),
    };

    let waits = evaluate_tenpai_waits_majsoul_4p(&snap, 1, &tehai, false, false);
    let w1 = waits.iter().find(|w| w.tile == "1m").expect("1m wait");
    let w3 = waits.iter().find(|w| w.tile == "3m").expect("3m wait");
    let w4 = waits.iter().find(|w| w.tile == "4m").expect("4m wait");
    assert_eq!(
        (w1.ron_points, w1.tsumo_points),
        (Some(32_000), Some(32_000))
    );
    assert_eq!(
        (w3.ron_points, w3.tsumo_points),
        (Some(96_000), Some(96_000))
    );
    assert_eq!(
        (w4.ron_points, w4.tsumo_points),
        (Some(32_000), Some(32_000))
    );
}
