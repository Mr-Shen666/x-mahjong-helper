//! Four-player win evaluation and public scoring API.
#[cfg(test)]
mod tests;
mod tiles;
mod waits;
mod yakuman;

use crate::game_state::snapshot::MeldSnapshot;
use crate::schema::HoraScoreInfo;
use anyhow::{Context, Result};
use riichienv_core::hand_evaluator::HandEvaluator;
use riichienv_core::parser::tid_to_mjai;
pub use riichienv_core::score::Score;
use riichienv_core::state::GameState;
use riichienv_core::types::{Conditions, WinResult, Wind};
use tiles::tid34_to_mjai;
pub use waits::{evaluate_tenpai_waits_majsoul_4p, TenpaiWaitPoint};
pub(crate) use waits::{OfferedWin, WaitRules, WaitScoreCache};
use yakuman::{first_draw_yakuman, majsoul_yakuman_multiplier, yakuman_points};

fn normal_points(result: &WinResult, tsumo: bool, dealer: bool) -> u32 {
    if !tsumo {
        result.ron_agari
    } else if dealer {
        result.tsumo_agari_ko.saturating_mul(3)
    } else {
        result
            .tsumo_agari_oya
            .saturating_add(result.tsumo_agari_ko.saturating_mul(2))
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
/// the live engine sets it, and `game_state::chankan` deliberately leaves it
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
            points: yakuman_points(dealer, multiple, state.honba.into()),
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
        let multiple = majsoul_yakuman_multiplier(&closed_13, &snap_melds, win_34, is_tsumo, false);
        let dealer = actor == state.oya;
        return Some(HoraScoreInfo {
            points: yakuman_points(dealer, multiple, state.honba.into()),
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
    let points = normal_points(&result, is_tsumo, actor == state.oya);
    Some(HoraScoreInfo {
        points,
        han: result.han,
        fu: result.fu,
        yakuman: result.yakuman,
        win_tile: tid_to_mjai(win_tile_136),
    })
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
