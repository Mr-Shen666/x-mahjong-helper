//! Score projected waits once per hand and apply visibility on each snapshot.
use super::{
    normal_points,
    tiles::{alloc_tile_136, mjai_to_tid34_and_aka, snapshot_meld_to_ri, tid34_to_mjai},
    yakuman::{first_draw_yakuman, majsoul_yakuman_multiplier, yakuman_points},
};
use crate::game_state::snapshot::{GameStateSnapshot, MeldKind, MeldSnapshot};
use riichienv_core::{
    hand_evaluator::HandEvaluator,
    types::{Conditions, Wind},
};

/// Real-time Ron and Tsumo points for one tenpai wait tile under Mahjong Soul CN 4-player rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenpaiWaitPoint {
    pub tile: String,
    pub left: u8,
    pub ron_points: Option<u32>,
    pub tsumo_points: Option<u32>,
}

fn wind_from_bakaze(bakaze: &str) -> Wind {
    match bakaze {
        "E" => Wind::from(0),
        "S" => Wind::from(1),
        "W" => Wind::from(2),
        "N" => Wind::from(3),
        _ => Wind::from(0),
    }
}

/// Extra yaku known for the tile currently offered for a win. Other wait rows
/// continue to describe ordinary wins after the projected discard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OfferedWin {
    pub tile: String,
    pub tsumo: bool,
    pub ippatsu: bool,
    pub last_tile: bool,
    pub kan: bool,
    pub first_turn: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WaitRules {
    pub riichi: bool,
    pub double_riichi: bool,
    pub ippatsu: bool,
    pub offered: Option<OfferedWin>,
}

#[derive(PartialEq, Eq)]
struct WaitScoreKey {
    hand: Vec<String>,
    melds: Vec<MeldSnapshot>,
    dora: Vec<String>,
    seat_wind: u8,
    round_wind: String,
    honba: u8,
    rules: WaitRules,
}

#[derive(Default)]
pub(crate) struct WaitScoreCache {
    scores: Option<(WaitScoreKey, Vec<TenpaiWaitPoint>)>,
}

impl WaitScoreCache {
    pub fn evaluate(
        &mut self,
        snap: &GameStateSnapshot,
        seat: u8,
        hand: &[String],
        rules: WaitRules,
    ) -> Vec<TenpaiWaitPoint> {
        let Some(player) = snap.players.get(seat as usize) else {
            return Vec::new();
        };
        let seat_wind = (seat + 4 - snap.oya) % 4;
        let valid = self.scores.as_ref().is_some_and(|(key, _)| {
            key.hand == hand
                && key.melds == player.melds
                && key.dora == snap.dora_markers
                && key.seat_wind == seat_wind
                && key.round_wind == snap.bakaze
                && key.honba == snap.honba
                && key.rules == rules
        });
        if !valid {
            let key = WaitScoreKey {
                hand: hand.to_vec(),
                melds: player.melds.clone(),
                dora: snap.dora_markers.clone(),
                seat_wind,
                round_wind: snap.bakaze.clone(),
                honba: snap.honba,
                rules,
            };
            let rows = score_waits(&key);
            self.scores = Some((key, rows));
        }
        let (key, rows) = self.scores.as_ref().unwrap();
        if rows.is_empty() {
            return Vec::new();
        }
        visible_waits(snap, seat, rows, key.rules.offered.as_ref())
    }
}

fn visible_waits(
    snap: &GameStateSnapshot,
    seat: u8,
    rows: &[TenpaiWaitPoint],
    offered: Option<&OfferedWin>,
) -> Vec<TenpaiWaitPoint> {
    // 1. Count all visible physical tiles on the table (zero double-counting).
    let mut visible_34 = [0u8; 34];
    let mut visible_aka = [false; 3];
    let mut mark_visible = |s: &str| {
        if let Some((idx, is_aka)) = mjai_to_tid34_and_aka(s) {
            visible_34[idx as usize] = visible_34[idx as usize].saturating_add(1);
            if is_aka {
                visible_aka[(idx / 9) as usize] = true;
            }
        }
    };

    for t in &snap.players[seat as usize].tehai {
        mark_visible(t);
    }
    for p in &snap.players {
        for m in &p.melds {
            for t in &m.tiles {
                mark_visible(t);
            }
        }
        for d in &p.river {
            if !d.called {
                mark_visible(&d.tile);
            }
        }
    }
    for d in &snap.dora_markers {
        mark_visible(d);
    }

    rows.iter()
        .filter_map(|row| {
            let (idx, red) = mjai_to_tid34_and_aka(&row.tile)?;
            let left = 4u8.saturating_sub(visible_34[idx as usize]);
            let mut remaining = left;
            if matches!(idx, 4 | 13 | 22) {
                let red_left = u8::from(left > 0 && !visible_aka[(idx / 9) as usize]);
                remaining = if red { red_left } else { left - red_left };
                // Keep the winning five visible even once its last copy is on the table.
                if remaining == 0
                    && (red || left > 0)
                    && !offered.is_some_and(|win| win.tile == row.tile)
                {
                    return None;
                }
            }
            Some(TenpaiWaitPoint {
                left: remaining,
                ..row.clone()
            })
        })
        .collect()
}

pub fn evaluate_tenpai_waits_majsoul_4p(
    snap: &GameStateSnapshot,
    seat: u8,
    hand_13_mjai: &[String],
    assume_riichi: bool,
    assume_double_riichi: bool,
) -> Vec<TenpaiWaitPoint> {
    WaitScoreCache::default().evaluate(
        snap,
        seat,
        hand_13_mjai,
        WaitRules {
            riichi: assume_riichi,
            double_riichi: assume_double_riichi,
            ..Default::default()
        },
    )
}

fn score_waits(key: &WaitScoreKey) -> Vec<TenpaiWaitPoint> {
    let hand_13_mjai = &key.hand;
    if hand_13_mjai.len() % 3 != 1 {
        return Vec::new();
    }
    // 2. Build 136-space hand + melds with exact aka-dora offsets (16/52/88).
    let mut next_non_aka_off = [0u8; 34];
    next_non_aka_off[4] = 1;
    next_non_aka_off[13] = 1;
    next_non_aka_off[22] = 1;

    let mut closed_13 = [0u8; 34];
    let mut hand_136 = Vec::with_capacity(hand_13_mjai.len());
    for s in hand_13_mjai {
        let Some(id136) = alloc_tile_136(s, &mut next_non_aka_off) else {
            return Vec::new();
        };
        closed_13[usize::from(id136 / 4)] += 1;
        hand_136.push(id136);
    }

    let mut ri_melds = Vec::with_capacity(key.melds.len());
    for m in &key.melds {
        let Some(rm) = snapshot_meld_to_ri(m, &mut next_non_aka_off) else {
            return Vec::new();
        };
        ri_melds.push(rm);
    }

    let evaluator = HandEvaluator::new(hand_136, ri_melds);

    let mut wait_34s: Vec<u8> = evaluator
        .get_waits_u8()
        .into_iter()
        .filter(|&t| (t as usize) < 34 && evaluator.full_hand.counts[t as usize] < 4)
        .collect();
    wait_34s.sort_unstable();
    wait_34s.dedup();
    if wait_34s.is_empty() {
        return Vec::new();
    }

    let dora_ind_136: Vec<u8> = key
        .dora
        .iter()
        .filter_map(|s| mjai_to_tid34_and_aka(s).map(|(idx, _)| idx * 4 + 1))
        .collect();

    let is_menzen = key.melds.iter().all(|m| matches!(m.kind, MeldKind::Ankan));
    let is_oya = key.seat_wind == 0;
    let player_wind = Wind::from(key.seat_wind);
    let round_wind = wind_from_bakaze(&key.round_wind);
    let honba = key.honba as u32;

    let score_probe = |win_136: u8, tsumo: bool| -> Option<u32> {
        let win_34 = win_136 / 4;
        let offered = key.rules.offered.as_ref().filter(|w| {
            w.tsumo == tsumo
                && mjai_to_tid34_and_aka(&w.tile) == Some((win_34, matches!(win_136, 16 | 52 | 88)))
        });
        let kan = offered.is_some_and(|w| w.kan);
        let last = !kan && offered.is_some_and(|w| w.last_tile);
        let first = tsumo && offered.is_some_and(|w| w.first_turn);
        let conditions = Conditions {
            tsumo,
            ippatsu: key.rules.ippatsu || offered.is_some_and(|w| w.ippatsu),
            houtei: !tsumo && last,
            haitei: tsumo && last,
            chankan: !tsumo && kan,
            rinshan: tsumo && kan,
            tsumo_first_turn: first,
            riichi: is_menzen && key.rules.riichi,
            double_riichi: is_menzen && key.rules.double_riichi,
            player_wind,
            round_wind,
            honba,
            num_players: 4,
            ..Conditions::default()
        };
        let result = evaluator.calc(win_136, dora_ind_136.clone(), Vec::new(), Some(conditions));
        if !result.is_win {
            return None;
        }
        let multiple = if first {
            let mut full_hand = closed_13;
            full_hand[win_34 as usize] += 1;
            first_draw_yakuman(&full_hand, win_34, is_oya)
        } else if result.yakuman {
            majsoul_yakuman_multiplier(&closed_13, &key.melds, win_34, tsumo, false)
        } else {
            return Some(normal_points(&result, tsumo, is_oya));
        };
        Some(yakuman_points(is_oya, multiple, honba))
    };

    let mut out = Vec::with_capacity(wait_34s.len() + 2);
    for t in wait_34s {
        let mut push = |tile, id| {
            let ron_points = score_probe(id, false);
            let tsumo_points = score_probe(id, true);
            out.push(TenpaiWaitPoint {
                tile,
                left: 0,
                ron_points,
                tsumo_points,
            });
        };
        if matches!(t, 4 | 13 | 22) {
            push(format!("{}r", tid34_to_mjai(t)), t * 4);
        }
        push(
            tid34_to_mjai(t),
            t * 4 + next_non_aka_off[t as usize].min(3),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_tile_bonus_only_applies_to_the_offered_color_and_win_method() {
        let mut key = WaitScoreKey {
            hand: "2m 3m 4m 2p 3p 4p 3s 4s 6p 7p 8p 9s 9s"
                .split_whitespace()
                .map(String::from)
                .collect(),
            melds: vec![],
            dora: vec!["F".into()],
            seat_wind: 1,
            round_wind: "E".into(),
            honba: 0,
            rules: WaitRules::default(),
        };
        let ordinary = score_waits(&key);
        assert_eq!(ordinary.len(), 3);
        for tsumo in [false, true] {
            key.rules.offered = Some(OfferedWin {
                tile: "5sr".into(),
                tsumo,
                ippatsu: false,
                last_tile: true,
                kan: false,
                first_turn: false,
            });
            let mut expected = ordinary.clone();
            let red = expected.iter_mut().find(|row| row.tile == "5sr").unwrap();
            if tsumo {
                red.tsumo_points = Some(5200);
            } else {
                red.ron_points = Some(3900);
            }
            assert_eq!(score_waits(&key), expected);
        }
    }
}
