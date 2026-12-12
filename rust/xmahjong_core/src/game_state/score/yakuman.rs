//! Mahjong Soul yakuman stacking and first-draw rules.
use super::tiles::mjai_to_tid34_and_aka;
use crate::game_state::snapshot::{MeldKind, MeldSnapshot};

pub(super) fn yakuman_points(dealer: bool, multiple: u32, honba: u32) -> u32 {
    let base = if dealer { 48_000 } else { 32_000 };
    base * multiple + 300 * honba
}

/// Exact Mahjong Soul CN 4-player yakuman multiplier (handles double yakuman:
/// 四暗刻单骑, 国士无双十三面, 纯正九莲宝灯, 大四喜, and additive yakuman stacking;
/// returns 1 for kazoe yakuman).
pub(super) fn majsoul_yakuman_multiplier(
    closed_13: &[u8; 34],
    melds: &[MeldSnapshot],
    win_34: u8,
    is_tsumo: bool,
    first_turn: bool,
) -> u32 {
    let mut ym: u32 = 0;
    if is_tsumo && first_turn {
        ym += 1;
    }

    let is_menzen = melds.iter().all(|m| matches!(m.kind, MeldKind::Ankan));
    let mut closed_14 = *closed_13;
    closed_14[win_34 as usize] += 1;

    // 1. Kokushi Musou / Kokushi 13-way wait (2x in Majsoul CN)
    const YAOCHU: [usize; 13] = [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33];
    if melds.is_empty()
        && closed_14.iter().sum::<u8>() == 14
        && YAOCHU.iter().all(|&i| closed_14[i] >= 1)
        && closed_14
            .iter()
            .enumerate()
            .all(|(i, &c)| c == 0 || YAOCHU.contains(&i))
    {
        if YAOCHU.iter().all(|&i| closed_13[i] == 1) {
            return ym + 2;
        }
        return ym + 1;
    }

    // 2. Chuuren Poutou / Junsei Chuuren Poutou (9-way wait = 2x in Majsoul CN)
    if melds.is_empty() && closed_14.iter().sum::<u8>() == 14 {
        for suit in 0..3 {
            let base = suit * 9;
            let suit_sum: u8 = closed_14[base..base + 9].iter().sum();
            if suit_sum == 14
                && closed_14[base] >= 3
                && closed_14[base + 8] >= 3
                && (1..8).all(|k| closed_14[base + k] >= 1)
            {
                let pure_9_wait = closed_13[base] == 3
                    && closed_13[base + 8] == 3
                    && (1..8).all(|k| closed_13[base + k] == 1);
                ym += if pure_9_wait { 2 } else { 1 };
            }
        }
    }

    // 3. Suuankou / Suuankou Tanki (2x in Majsoul CN)
    if is_menzen {
        let ankan_count = melds.len();
        let closed_trips_13 = closed_13.iter().filter(|&&c| c == 3).count();
        let closed_ones_13 = closed_13.iter().filter(|&&c| c == 1).count();
        let closed_other_13 = closed_13
            .iter()
            .filter(|&&c| c != 0 && c != 1 && c != 3)
            .count();
        if ankan_count + closed_trips_13 == 4
            && closed_ones_13 == 1
            && closed_other_13 == 0
            // `closed_13` is always the pre-win 3k+1 closed hand (on both ron and tsumo),
            // so the lone tanki wait tile sits in `closed_13` at count 1. Requiring `== 1`
            // prevents composite hands (e.g. `PPP FFF CCC 222m 3m` winning on `4m` as
            // `234m + 22m`, which is single-yakuman Daisangen only) from falsely matching
            // Suuankou Tanki.
            && closed_13[win_34 as usize] == 1
        {
            ym += 2;
        } else if is_tsumo {
            let closed_trips_14 = closed_14.iter().filter(|&&c| c == 3).count();
            let closed_pairs_14 = closed_14.iter().filter(|&&c| c == 2).count();
            let closed_other_14 = closed_14
                .iter()
                .filter(|&&c| c != 0 && c != 2 && c != 3)
                .count();
            if ankan_count + closed_trips_14 == 4 && closed_pairs_14 == 1 && closed_other_14 == 0 {
                ym += 1;
            }
        }
    }

    // Build total 34-counts across closed_14 + melds (cap each meld at 3 for set-type checks)
    let mut total_sets = closed_14;
    for m in melds {
        match m.kind {
            MeldKind::Chi => {
                for t in &m.tiles {
                    if let Some((idx, _)) = mjai_to_tid34_and_aka(t) {
                        total_sets[idx as usize] += 1;
                    }
                }
            }
            MeldKind::Pon | MeldKind::Daiminkan | MeldKind::Ankan | MeldKind::Kakan => {
                if let Some(first) = m.tiles.first() {
                    if let Some((idx, _)) = mjai_to_tid34_and_aka(first) {
                        total_sets[idx as usize] += 3;
                    }
                }
            }
        }
    }

    // 4. Daisuushi (2x in Majsoul CN) / Shousuushi (1x)
    let wind_trips = (27..=30).filter(|&i| total_sets[i] >= 3).count();
    let wind_pairs = (27..=30).filter(|&i| total_sets[i] == 2).count();
    if wind_trips == 4 {
        ym += 2;
    } else if wind_trips == 3 && wind_pairs == 1 {
        ym += 1;
    }

    // 5. Daisangen (1x)
    if (31..=33).all(|i| total_sets[i] >= 3) {
        ym += 1;
    }

    // 6. Tsuuiisou (1x)
    if (0..27).all(|i| total_sets[i] == 0) {
        ym += 1;
    }

    // 7. Ryuuiisou (1x)
    const GREEN: [usize; 6] = [19, 20, 21, 23, 25, 32];
    if total_sets
        .iter()
        .enumerate()
        .all(|(i, &c)| c == 0 || GREEN.contains(&i))
    {
        ym += 1;
    }

    // 8. Chinroutou (1x)
    const ROUTOU: [usize; 6] = [0, 8, 9, 17, 18, 26];
    if total_sets
        .iter()
        .enumerate()
        .all(|(i, &c)| c == 0 || ROUTOU.contains(&i))
    {
        ym += 1;
    }

    // 9. Suukantsu (1x)
    let kan_count = melds
        .iter()
        .filter(|m| {
            matches!(
                m.kind,
                MeldKind::Daiminkan | MeldKind::Ankan | MeldKind::Kakan
            )
        })
        .count();
    if kan_count == 4 {
        ym += 1;
    }

    ym.max(1)
}

/// On tenhou, Mahjong Soul treats whichever tile gives the highest score as the
/// draw. On chiihou, the non-dealer's actual first draw determines the wait.
pub(super) fn first_draw_yakuman(full_hand: &[u8; 34], drawn: u8, dealer: bool) -> u32 {
    full_hand
        .iter()
        .enumerate()
        .filter(|&(i, &count)| count > 0 && (dealer || i == usize::from(drawn)))
        .map(|(i, _)| {
            let mut before = *full_hand;
            before[i] -= 1;
            majsoul_yakuman_multiplier(&before, &[], i as u8, true, true)
        })
        .max()
        .unwrap_or(1)
}
