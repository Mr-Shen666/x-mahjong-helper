//! Convert between MJAI notation, 34 tile types and 136 physical tile IDs.
use crate::game_state::snapshot::{MeldKind, MeldSnapshot};
use riichienv_core::types::{Meld as RiMeld, MeldType as RiMeldType};

/// Map a tile index in 34-space (0..34) to the mjai string. Unlike
/// `riichienv_core::parser::tid_to_mjai` (which works in 136-space and
/// turns the red-five sentinels 16/52/88 into `"5mr"`), this never
/// emits red-five suffixes — `get_waits_u8` returns 34-space indices
/// where reds aren't distinguished.
pub(super) fn tid34_to_mjai(idx: u8) -> String {
    const HONORS: [&str; 7] = ["E", "S", "W", "N", "P", "F", "C"];
    if idx < 27 {
        let suit = ["m", "p", "s"][(idx / 9) as usize];
        format!("{}{}", (idx % 9) + 1, suit)
    } else {
        HONORS[(idx - 27) as usize].to_string()
    }
}

pub(super) fn mjai_to_tid34_and_aka(mjai: &str) -> Option<(u8, bool)> {
    let is_red = mjai.ends_with('r');
    let base = if is_red {
        &mjai[..mjai.len() - 1]
    } else {
        mjai
    };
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

pub(super) fn alloc_tile_136(mjai: &str, next_non_aka_off: &mut [u8; 34]) -> Option<u8> {
    let (idx, is_aka) = mjai_to_tid34_and_aka(mjai)?;
    if is_aka {
        return Some(idx * 4);
    }
    let slot = &mut next_non_aka_off[idx as usize];
    let off = (*slot).min(3);
    *slot = (*slot + 1).min(3);
    Some(idx * 4 + off)
}

pub(super) fn snapshot_meld_to_ri(
    m: &MeldSnapshot,
    next_non_aka_off: &mut [u8; 34],
) -> Option<RiMeld> {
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
                .find(|&id| {
                    id / 4 == c_idx && ((id % 4 == 0 && matches!(c_idx, 4 | 13 | 22)) == c_aka)
                })
                .or_else(|| tiles_136.iter().copied().find(|&id| id / 4 == c_idx))
        })
        .filter(|_| opened);
    Some(RiMeld::new(mt, tiles_136, opened, m.from_who, called_136))
}
