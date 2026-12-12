use super::*;

fn pl(
    seat: u8,
    tehai: Vec<&str>,
    melds: Vec<MeldSnapshot>,
    river: Vec<DiscardEntry>,
) -> PlayerSnapshot {
    PlayerSnapshot {
        seat,
        tehai: tehai.iter().map(|s| (*s).to_string()).collect(),
        melds,
        river,
        score: 25_000,
        riichi_declared: false,
        riichi_stage: false,
        double_riichi: false,
        riichi_declaration_index: None,
        drawn_tile: None,
    }
}

fn discard(tile: &str, tedashi: bool, is_riichi: bool) -> DiscardEntry {
    DiscardEntry {
        tile: tile.into(),
        tedashi,
        is_riichi,
        called: false,
    }
}

#[test]
fn mjai_translation_table() {
    assert_eq!(mjai_to_mahgen("1m"), "1m");
    assert_eq!(mjai_to_mahgen("5mr"), "0m");
    assert_eq!(mjai_to_mahgen("5pr"), "0p");
    assert_eq!(mjai_to_mahgen("5sr"), "0s");
    assert_eq!(mjai_to_mahgen("E"), "1z");
    assert_eq!(mjai_to_mahgen("S"), "2z");
    assert_eq!(mjai_to_mahgen("W"), "3z");
    assert_eq!(mjai_to_mahgen("N"), "4z");
    assert_eq!(mjai_to_mahgen("P"), "5z");
    assert_eq!(mjai_to_mahgen("F"), "6z");
    assert_eq!(mjai_to_mahgen("C"), "7z");
    assert_eq!(mjai_to_mahgen("?"), "0z");
}

#[test]
fn hand_encoding_groups_by_suit() {
    let tiles: Vec<String> = ["1m", "2m", "3m", "5pr", "P", "E", "9s", "9s"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(encode_concat(&tiles), "123m0p99s15z");
}

#[test]
fn opponent_hand_renders_as_backs() {
    let p = pl(1, vec!["?"; 13], vec![], vec![]);
    assert_eq!(encode_hand(&p, Some(0)), "0000000000000z");
}

#[test]
fn observer_hand_renders_real_tiles() {
    let tiles: Vec<&str> = vec![
        "1m", "2m", "3m", "4m", "5m", "6m", "7m", "8m", "9m", "1p", "2p", "3p", "1s",
    ];
    let p = pl(0, tiles, vec![], vec![]);
    assert_eq!(encode_hand(&p, Some(0)), "123456789m123p1s");
}

fn chi_meld(called: &str, hand: &[&str], from_who: i8) -> MeldSnapshot {
    let mut tiles: Vec<String> = hand.iter().map(|s| (*s).into()).collect();
    tiles.push(called.into());
    MeldSnapshot {
        kind: MeldKind::Chi,
        tiles,
        from_who,
        called_tile: Some(called.into()),
    }
}

#[test]
fn chi_kamicha_called_tile_at_pos_1() {
    // Caller=seat 0 (E), from=seat 3 (N) → kamicha. Hand 2m+3m, called 1m.
    let m = chi_meld("1m", &["2m", "3m"], 3);
    assert_eq!(encode_meld(&m, 0, 4), "_123m");

    // Hand 1m+2m, called 3m from kamicha.
    let m = chi_meld("3m", &["1m", "2m"], 3);
    assert_eq!(encode_meld(&m, 0, 4), "_312m");

    // Hand 1m+3m, called 2m from kamicha.
    let m = chi_meld("2m", &["1m", "3m"], 3);
    assert_eq!(encode_meld(&m, 0, 4), "_213m");
}

#[test]
fn chi_toimen_called_tile_at_pos_2() {
    // Caller=seat 0, from=seat 2 → toimen. Hand 1m+2m, called 3m.
    // User's example: `1_32m`.
    let m = chi_meld("3m", &["1m", "2m"], 2);
    assert_eq!(encode_meld(&m, 0, 4), "1_32m");
}

#[test]
fn pon_position_per_call_side() {
    // Caller=seat 0. from_who=3 (kamicha) → pos 1.
    let m = MeldSnapshot {
        kind: MeldKind::Pon,
        tiles: vec!["1z".into(), "1z".into(), "1z".into()],
        from_who: 3,
        called_tile: Some("1z".into()),
    };
    assert_eq!(encode_meld(&m, 0, 4), "_111z");

    // Toimen → pos 2.
    let m2 = MeldSnapshot {
        from_who: 2,
        ..m.clone()
    };
    assert_eq!(encode_meld(&m2, 0, 4), "1_11z");

    // Shimocha → pos 3.
    let m3 = MeldSnapshot {
        from_who: 1,
        ..m.clone()
    };
    assert_eq!(encode_meld(&m3, 0, 4), "11_1z");
}

/// Regression (issue #153): `from_who` is the ABSOLUTE discarder seat, so
/// the rotation must be computed relative to the meld owner. The original
/// bug only showed for a non-zero caller (with caller 0 the relative and
/// absolute seat numbers coincide), so lock the caller-1 case here.
#[test]
fn pon_orientation_relative_to_nonzero_caller() {
    let base = MeldSnapshot {
        kind: MeldKind::Pon,
        tiles: vec!["1z".into(), "1z".into(), "1z".into()],
        from_who: 0,
        called_tile: Some("1z".into()),
    };
    // Caller = seat 1. kamicha of 1 is seat 0 → rotated left.
    let kamicha = MeldSnapshot {
        from_who: 0,
        ..base.clone()
    };
    assert_eq!(encode_meld(&kamicha, 1, 4), "_111z");
    // toimen of 1 is seat 3 → rotated middle.
    let toimen = MeldSnapshot {
        from_who: 3,
        ..base.clone()
    };
    assert_eq!(encode_meld(&toimen, 1, 4), "1_11z");
    // shimocha of 1 is seat 2 → rotated right.
    let shimocha = MeldSnapshot {
        from_who: 2,
        ..base.clone()
    };
    assert_eq!(encode_meld(&shimocha, 1, 4), "11_1z");
}

/// A claimed discard (`called = true`) is omitted from the rendered river
/// but the surrounding tiles render normally and in order.
#[test]
fn encode_river_skips_claimed_discards() {
    let river = vec![
        discard("1m", true, false),
        DiscardEntry {
            tile: "2m".into(),
            tedashi: true,
            is_riichi: false,
            called: true,
        },
        discard("3m", true, false),
    ];
    assert_eq!(encode_river(&river), "1m3m");
}

#[test]
fn daiminkan_shimocha_at_pos_4_not_3() {
    // Caller=seat 0, from=seat 1 → shimocha. Per mahgen, daiminkan
    // shimocha sits at the LAST position (pos 4), skipping pos 3.
    let m = MeldSnapshot {
        kind: MeldKind::Daiminkan,
        tiles: vec!["1z".into(); 4],
        from_who: 1,
        called_tile: Some("1z".into()),
    };
    assert_eq!(encode_meld(&m, 0, 4), "111_1z");

    let toimen = MeldSnapshot {
        from_who: 2,
        ..m.clone()
    };
    assert_eq!(encode_meld(&toimen, 0, 4), "1_111z");

    let kamicha = MeldSnapshot {
        from_who: 3,
        ..m.clone()
    };
    assert_eq!(encode_meld(&kamicha, 0, 4), "_1111z");
}

#[test]
fn ankan_sandwich() {
    let m = MeldSnapshot {
        kind: MeldKind::Ankan,
        tiles: vec!["1p".into(); 4],
        from_who: -1,
        called_tile: None,
    };
    assert_eq!(encode_meld(&m, 0, 4), "0z11p0z");
}

#[test]
fn kakan_position_inherits_pon_position() {
    // Caller=seat 0, original pon called from toimen (from_who=2) → pos 2.
    // Kakan structure: `5^5s` family with `^` at pos 2.
    let m = MeldSnapshot {
        kind: MeldKind::Kakan,
        tiles: vec!["5s".into(); 4],
        from_who: 2,
        called_tile: Some("5s".into()),
    };
    assert_eq!(encode_meld(&m, 0, 4), "5^55s");
}

#[test]
fn kakan_red_called_tile_uses_v0() {
    // Pon called the red 5s from toimen (so the rotated tile was the red).
    // After kakan, `v0` indicates bottom=red, top=normal.
    let m = MeldSnapshot {
        kind: MeldKind::Kakan,
        tiles: vec!["5s".into(), "5sr".into(), "5s".into(), "5s".into()],
        from_who: 2,
        called_tile: Some("5sr".into()),
    };
    assert_eq!(encode_meld(&m, 0, 4), "5v05s");
}

#[test]
fn kakan_red_added_tile_uses_v5() {
    // Pon called a normal 5p from kamicha (pos 1); kakan added the red.
    // `v5` indicates bottom=normal, top=red.
    let m = MeldSnapshot {
        kind: MeldKind::Kakan,
        tiles: vec!["5p".into(), "5p".into(), "5p".into(), "5pr".into()],
        from_who: 3,
        called_tile: Some("5p".into()),
    };
    assert_eq!(encode_meld(&m, 0, 4), "v555p");
}

#[test]
fn kakan_no_red_uses_caret() {
    let m = MeldSnapshot {
        kind: MeldKind::Kakan,
        tiles: vec!["5p".into(); 4],
        from_who: 3,
        called_tile: Some("5p".into()),
    };
    assert_eq!(encode_meld(&m, 0, 4), "^555p");
}

#[test]
fn river_markers_per_state() {
    let r = vec![
        discard("1m", true, false),  // tedashi
        discard("2m", false, false), // tsumogiri
        discard("3m", true, true),   // riichi via tedashi
        discard("4m", false, false), // tsumogiri
    ];
    assert_eq!(encode_river(&r), "1m^2m_3m^4m");
}

#[test]
fn river_riichi_via_tsumogiri_uses_v() {
    let r = vec![discard("E", false, true)];
    assert_eq!(encode_river(&r), "v1z");
}
