//! Thin wrappers over `riichienv_core::score` and `HandEvaluator`.
//!
//! The intent is to give the rest of Akagi (and eventually IPC commands)
//! a stable surface that doesn't leak the upstream crate's exact types.
//! When riichienv tweaks its API in a future bump, this is the only
//! file that has to change.

use anyhow::{Context, Result};
use riichienv_core::hand_evaluator::HandEvaluator;
use riichienv_core::parser::tid_to_mjai;
pub use riichienv_core::score::Score;
use riichienv_core::state::GameState;
use riichienv_core::types::{Conditions, Meld as RiMeld, MeldType as RiMeldType, Wind};

use crate::game_state::snapshot::{GameStateSnapshot, MeldKind, MeldSnapshot};
use crate::schema::HoraScoreInfo;

/// Map a tile index in 34-space (0..34) to the mjai string. Unlike
/// `riichienv_core::parser::tid_to_mjai` (which works in 136-space and
/// turns the red-five sentinels 16/52/88 into `"5mr"`), this never
/// emits red-five suffixes — `get_waits_u8` returns 34-space indices
/// where reds aren't distinguished.
fn tid34_to_mjai(idx: u8) -> String {
    const HONORS: [&str; 7] = ["E", "S", "W", "N", "P", "F", "C"];
    if idx < 27 {
        let suit = ["m", "p", "s"][(idx / 9) as usize];
        format!("{}{}", (idx % 9) + 1, suit)
    } else {
        HONORS[(idx - 27) as usize].to_string()
    }
}

/// Calculate hand score for a given (han, fu, oya?, tsumo?, honba, num_players) tuple.
///
/// `num_players` is 3 for sanma or 4 for yonma. Affects honba payment splits
/// and (in 3p) tsumo payer count.
pub fn calculate_score(
    han: u8,
    fu: u8,
    is_oya: bool,
    is_tsumo: bool,
    honba: u32,
    num_players: u8,
) -> Score {
    riichienv_core::score::calculate_score(han, fu, is_oya, is_tsumo, honba, num_players)
}

/// Evaluate a 4-player ron/tsumo claim by `actor` against the live engine
/// state. Returns `None` when the actor's hand isn't a winning shape, when
/// the winning tile can't be inferred from `state` (no recent
/// discard / draw), or when `actor` is out of bounds.
///
/// The actor's hand is taken from `state.players[actor].hand` (136-space),
/// melds from `state.players[actor].melds`. The winning tile is
/// `state.last_discard.1` for ron and `state.drawn_tile` for tsumo. Dora
/// indicators come from `state.wall.dora_indicators`; ura dora is left
/// empty (only revealed after the platform accepts the win).
///
/// `Conditions` mirrors how `state/mod.rs` builds them on real wins:
/// haitei/houtei from `wall.drawable_count` + `is_rinshan_flag`,
/// rinshan from `is_rinshan_flag`, ippatsu from `players[actor].ippatsu_cycle`,
/// chankan from `pending_kan.is_some()` (ron only).
///
/// Known gap: `pending_kan` is never set on the tracker's replay path — only
/// the live engine sets it, and `native_bot::chankan` deliberately leaves it
/// unset when it opens the chankan window (nothing would clear it before the
/// next start_kyoku, so setting it would tag every later ron of the hand as a
/// chankan). Net effect: a chankan ron's preview under-reports by the chankan
/// han (and, in the riichi-into-chankan corner, the ippatsu han too — the
/// tracker's ippatsu patch retires the window on the kakan event before the
/// chankan check runs; see `tracker.rs`).
///
/// `tsumo_first_turn` (tenhou/chiihou) is derived from observable state
/// rather than `state.is_first_turn` — riichienv-core 0.4.8's mjai-event
/// handler initializes that flag to `true` on `start_kyoku` and never
/// resets it on `Dahai` (only the replay-mode `apply_log_action` does), so
/// trusting it would classify every menzen tsumo as
/// tenhou/chiihou yakuman.
pub fn evaluate_hora_4p(state: &GameState, actor: u8, is_tsumo: bool) -> Option<HoraScoreInfo> {
    let actor_idx = actor as usize;
    if actor_idx >= state.players.len() {
        return None;
    }
    let player = &state.players[actor_idx];

    let win_tile_136 = if is_tsumo {
        state.drawn_tile?
    } else {
        // last_discard is (actor, tile) — second slot is the tile.
        state.last_discard.map(|(_, t)| t)?
    };

    let evaluator = HandEvaluator::new(player.hand.clone(), player.melds.clone());

    let first_turn =
        is_tsumo && player.discards.is_empty() && state.players.iter().all(|p| p.melds.is_empty());

    let conditions = Conditions {
        tsumo: is_tsumo,
        riichi: player.riichi_declared,
        double_riichi: player.double_riichi_declared,
        ippatsu: player.ippatsu_cycle,
        haitei: is_tsumo && state.wall.drawable_count == 0 && !state.is_rinshan_flag,
        houtei: !is_tsumo && state.wall.drawable_count == 0 && !state.is_rinshan_flag,
        rinshan: is_tsumo && state.is_rinshan_flag,
        // Always false on the replay path — see "Known gap" in the doc above.
        chankan: !is_tsumo && state.pending_kan.is_some(),
        tsumo_first_turn: first_turn,
        player_wind: Wind::from((actor + 4 - state.oya) % 4),
        round_wind: Wind::from(state.round_wind),
        riichi_sticks: state.riichi_sticks,
        honba: state.honba as u32,
        kita_count: 0,
        is_sanma: false,
        num_players: 4,
    };

    let result = evaluator.calc(
        win_tile_136,
        state.wall.dora_indicators.clone(),
        Vec::new(),
        Some(conditions),
    );
    if !result.is_win {
        return None;
    }
    if first_turn {
        let mut full_hand = evaluator.hand.counts;
        let win = win_tile_136 / 4;
        if full_hand.iter().sum::<u8>() == 13 {
            full_hand[win as usize] += 1;
        }
        let dealer = actor == state.oya;
        let multiple = first_draw_yakuman(&full_hand, win, dealer);
        return Some(HoraScoreInfo {
            points: (if dealer { 48_000 } else { 32_000 }) * multiple
                + 300 * u32::from(state.honba),
            han: 13 * multiple,
            fu: result.fu,
            yakuman: true,
            win_tile: tid_to_mjai(win_tile_136),
        });
    }
    if result.yakuman {
        let mut closed_13 = evaluator.hand.counts;
        let win_34 = win_tile_136 / 4;
        // On tsumo `player.hand` holds 3k+2 tiles (already including `drawn_tile`);
        // peel one copy of `win_34` so `majsoul_yakuman_multiplier` always receives
        // the pre-win 3k+1 closed hand on both tsumo and ron.
        if player.hand.len() % 3 == 2 {
            closed_13[win_34 as usize] = closed_13[win_34 as usize].saturating_sub(1);
        }
        let snap_melds: Vec<MeldSnapshot> = player.melds.iter().map(MeldSnapshot::from).collect();
        let multiple =
            majsoul_yakuman_multiplier(&closed_13, &snap_melds, win_34, is_tsumo, false);
        let dealer = actor == state.oya;
        return Some(HoraScoreInfo {
            points: (if dealer { 48_000 } else { 32_000 }) * multiple
                + 300 * u32::from(state.honba),
            han: if multiple > 1 {
                13 * multiple
            } else {
                result.han
            },
            fu: result.fu,
            yakuman: true,
            win_tile: tid_to_mjai(win_tile_136),
        });
    }
    let points = if is_tsumo {
        let oya_seat = state.oya;
        if actor == oya_seat {
            // Dealer tsumo: each of 3 ko pays `tsumo_agari_ko`.
            result.tsumo_agari_ko.saturating_mul(3)
        } else {
            // Non-dealer tsumo: 1 oya pay + 2 ko pays.
            result
                .tsumo_agari_oya
                .saturating_add(result.tsumo_agari_ko.saturating_mul(2))
        }
    } else {
        result.ron_agari
    };
    Some(HoraScoreInfo {
        points,
        han: result.han,
        fu: result.fu,
        yakuman: result.yakuman,
        win_tile: tid_to_mjai(win_tile_136),
    })
}

/// Real-time Ron and Tsumo points for one tenpai wait tile under Mahjong Soul CN 4-player rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenpaiWaitPoint {
    pub tile: String,
    pub left: u8,
    pub ron_points: Option<u32>,
    pub tsumo_points: Option<u32>,
}

fn mjai_to_tid34_and_aka(mjai: &str) -> Option<(u8, bool)> {
    let is_red = mjai.ends_with('r');
    let base = if is_red { &mjai[..mjai.len() - 1] } else { mjai };
    let idx = match base {
        "E" => 27,
        "S" => 28,
        "W" => 29,
        "N" => 30,
        "P" => 31,
        "F" => 32,
        "C" => 33,
        s if s.len() == 2 => {
            let b = s.as_bytes();
            if !(b'1'..=b'9').contains(&b[0]) {
                return None;
            }
            let num = b[0] - b'1';
            let suit = match b[1] {
                b'm' => 0,
                b'p' => 9,
                b's' => 18,
                _ => return None,
            };
            suit + num
        }
        _ => return None,
    };
    Some((idx, is_red && matches!(idx, 4 | 13 | 22)))
}

fn alloc_tile_136(mjai: &str, next_non_aka_off: &mut [u8; 34]) -> Option<u8> {
    let (idx, is_aka) = mjai_to_tid34_and_aka(mjai)?;
    if is_aka {
        return Some(idx * 4);
    }
    let slot = &mut next_non_aka_off[idx as usize];
    let off = (*slot).min(3);
    *slot = (*slot + 1).min(3);
    Some(idx * 4 + off)
}

fn snapshot_meld_to_ri(m: &MeldSnapshot, next_non_aka_off: &mut [u8; 34]) -> Option<RiMeld> {
    let mt = match m.kind {
        MeldKind::Chi => RiMeldType::Chi,
        MeldKind::Pon => RiMeldType::Pon,
        MeldKind::Daiminkan => RiMeldType::Daiminkan,
        MeldKind::Ankan => RiMeldType::Ankan,
        MeldKind::Kakan => RiMeldType::Kakan,
    };
    let mut tiles_136 = Vec::with_capacity(m.tiles.len());
    for s in &m.tiles {
        tiles_136.push(alloc_tile_136(s, next_non_aka_off)?);
    }
    let opened = !matches!(m.kind, MeldKind::Ankan);
    let called_136 = m
        .called_tile
        .as_deref()
        .and_then(|ct| {
            let (c_idx, c_aka) = mjai_to_tid34_and_aka(ct)?;
            tiles_136
                .iter()
                .copied()
                .find(|&id| id / 4 == c_idx && ((id % 4 == 0 && matches!(c_idx, 4 | 13 | 22)) == c_aka))
                .or_else(|| tiles_136.iter().copied().find(|&id| id / 4 == c_idx))
        })
        .filter(|_| opened);
    Some(RiMeld::new(mt, tiles_136, opened, m.from_who, called_136))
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

/// Exact Mahjong Soul CN 4-player yakuman multiplier (handles double yakuman:
/// 四暗刻单骑, 国士无双十三面, 纯正九莲宝灯, 大四喜, and additive yakuman stacking;
/// returns 1 for kazoe yakuman).
fn majsoul_yakuman_multiplier(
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
        .filter(|m| matches!(m.kind, MeldKind::Daiminkan | MeldKind::Ankan | MeldKind::Kakan))
        .count();
    if kan_count == 4 {
        ym += 1;
    }

    ym.max(1)
}

/// On tenhou, Mahjong Soul treats whichever tile gives the highest score as the
/// draw. On chiihou, the non-dealer's actual first draw determines the wait.
fn first_draw_yakuman(full_hand: &[u8; 34], drawn: u8, dealer: bool) -> u32 {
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
        let Some((idx, _)) = mjai_to_tid34_and_aka(s) else {
            return Vec::new();
        };
        closed_13[idx as usize] += 1;
        let Some(id136) = alloc_tile_136(s, &mut next_non_aka_off) else {
            return Vec::new();
        };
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

    let score_probe = |win_136: u8, win_34: u8| -> (Option<u32>, Option<u32>) {
        let offered = key.rules.offered.as_ref().filter(|w| {
            mjai_to_tid34_and_aka(&w.tile) == Some((win_34, matches!(win_136, 16 | 52 | 88)))
        });
        let ron = offered.filter(|w| !w.tsumo);
        let tsumo = offered.filter(|w| w.tsumo);
        let cond_ron = Conditions {
            tsumo: false,
            ippatsu: key.rules.ippatsu || ron.is_some_and(|w| w.ippatsu),
            houtei: ron.is_some_and(|w| w.last_tile && !w.kan),
            chankan: ron.is_some_and(|w| w.kan),
            riichi: is_menzen && key.rules.riichi,
            double_riichi: is_menzen && key.rules.double_riichi,
            player_wind,
            round_wind,
            honba,
            num_players: 4,
            ..Conditions::default()
        };
        let res_ron = evaluator.calc(
            win_136,
            dora_ind_136.clone(),
            Vec::new(),
            Some(cond_ron),
        );
        let ron_pt = if res_ron.is_win {
            if res_ron.yakuman {
                let ym = majsoul_yakuman_multiplier(&closed_13, &key.melds, win_34, false, false);
                let base = if is_oya { 48_000 } else { 32_000 };
                Some(base * ym + 300 * honba)
            } else {
                Some(res_ron.ron_agari)
            }
        } else {
            None
        };

        let cond_tsumo = Conditions {
            tsumo: true,
            ippatsu: key.rules.ippatsu || tsumo.is_some_and(|w| w.ippatsu),
            haitei: tsumo.is_some_and(|w| w.last_tile && !w.kan),
            rinshan: tsumo.is_some_and(|w| w.kan),
            tsumo_first_turn: tsumo.is_some_and(|w| w.first_turn),
            riichi: is_menzen && key.rules.riichi,
            double_riichi: is_menzen && key.rules.double_riichi,
            player_wind,
            round_wind,
            honba,
            num_players: 4,
            ..Conditions::default()
        };
        let res_tsumo = evaluator.calc(
            win_136,
            dora_ind_136.clone(),
            Vec::new(),
            Some(cond_tsumo),
        );
        let tsumo_pt = if res_tsumo.is_win {
            if tsumo.is_some_and(|w| w.first_turn) || res_tsumo.yakuman {
                let ym = if tsumo.is_some_and(|w| w.first_turn) {
                    let mut full_hand = closed_13;
                    full_hand[win_34 as usize] += 1;
                    first_draw_yakuman(&full_hand, win_34, is_oya)
                } else {
                    majsoul_yakuman_multiplier(&closed_13, &key.melds, win_34, true, false)
                };
                let base = if is_oya { 48_000 } else { 32_000 };
                Some(base * ym + 300 * honba)
            } else if is_oya {
                Some(res_tsumo.tsumo_agari_ko.saturating_mul(3))
            } else {
                Some(
                    res_tsumo
                        .tsumo_agari_oya
                        .saturating_add(res_tsumo.tsumo_agari_ko.saturating_mul(2)),
                )
            }
        } else {
            None
        };

        (ron_pt, tsumo_pt)
    };

    let mut out = Vec::with_capacity(wait_34s.len() + 2);
    for t in wait_34s {
        let mut push = |tile, id| {
            let (ron_points, tsumo_points) = score_probe(id, t);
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

/// Tenpai check + waits for a hand string in `riichienv` MPSZ notation
/// (e.g. `"123m456p789s1122z"`, `"(p123m)456p789s1122z"` for melds).
///
/// Returns the wait list as mjai tile strings (`"1m"`, `"E"`, `"5pr"`),
/// or `Ok(vec![])` if the hand is not tenpai.
pub fn waits_for(hand_text: &str) -> Result<Vec<String>> {
    let evaluator = HandEvaluator::hand_from_text(hand_text)
        .with_context(|| format!("parse hand: {hand_text:?}"))?;
    if !evaluator.is_tenpai() {
        return Ok(Vec::new());
    }
    Ok(evaluator
        .get_waits_u8()
        .into_iter()
        .map(tid34_to_mjai)
        .collect())
}

/// Tenpai check only, when the wait list isn't needed.
pub fn is_tenpai(hand_text: &str) -> Result<bool> {
    let evaluator = HandEvaluator::hand_from_text(hand_text)
        .with_context(|| format!("parse hand: {hand_text:?}"))?;
    Ok(evaluator.is_tenpai())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!((ron_info.points, ron_info.han, ron_info.yakuman), (64_000, 26, true));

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
        assert_eq!((w1.ron_points, w1.tsumo_points), (Some(32_000), Some(32_000)));
        assert_eq!((w3.ron_points, w3.tsumo_points), (Some(96_000), Some(96_000)));
        assert_eq!((w4.ron_points, w4.tsumo_points), (Some(32_000), Some(32_000)));
    }
}
