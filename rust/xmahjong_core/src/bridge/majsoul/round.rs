//! Round setup, wins, draws and score changes.

use super::{
    tile::{compare_pai, ms_to_mjai},
    MajsoulBridge, TEHAI_SIZE, TSUMO_TEHAI_SIZE, UNKNOWN_TILE,
};
use crate::schema::{mjai::Actor, MjaiEvent};
use anyhow::{bail, Context, Result};
use serde_json::Value as JsonValue;
use tracing::info;

impl MajsoulBridge {
    /// Convert one Majsoul `ActionNewRound` payload into `start_kyoku`
    /// (followed by `tsumo` for the dealer's first draw — known tile when
    /// we're the dealer, `"?"` when we aren't).
    ///
    /// The seat must already be resolved via the prior `authGame` exchange;
    /// otherwise we have no way to know which tehai slot to fill in.
    ///
    /// Resets per-kyoku dora-tracking state so stale `deferred_doras` from
    /// a previous kyoku can't bleed into this one.
    pub(super) fn build_start_kyoku(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let seat = self.seat.context("seat unresolved at ActionNewRound")?;

        // Missing protobuf uint fields default to 0 in the JSON payload.
        let chang = data.get("chang").and_then(JsonValue::as_u64).unwrap_or(0) as usize;
        let ju = data.get("ju").and_then(JsonValue::as_u64).unwrap_or(0) as u8;
        let ben = data.get("ben").and_then(JsonValue::as_u64).unwrap_or(0) as u8;
        let liqibang = data
            .get("liqibang")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0) as u8;

        let bakaze: String = match chang {
            0 => "E",
            1 => "S",
            2 => "W",
            3 => "N",
            other => bail!("invalid chang value: {other}"),
        }
        .into();

        let dora_marker = data
            .get("doras")
            .and_then(JsonValue::as_array)
            .and_then(|a| a.first())
            .and_then(JsonValue::as_str)
            .context("ActionNewRound missing doras[0]")?;
        let dora_marker = ms_to_mjai(dora_marker)?.to_string();

        let scores = parse_scores(data)?;

        let tiles_raw = data
            .get("tiles")
            .and_then(JsonValue::as_array)
            .context("ActionNewRound missing tiles")?;
        let my_tiles: Vec<String> = tiles_raw
            .iter()
            .map(|v| {
                v.as_str()
                    .context("non-string tile in ActionNewRound.tiles")
                    .and_then(|s| ms_to_mjai(s).map(|t| t.to_string()))
            })
            .collect::<Result<Vec<_>>>()?;

        let oya = ju;
        let n = self.num_players as usize;
        let mut tehais: Vec<Vec<String>> = (0..n)
            .map(|_| vec![UNKNOWN_TILE.to_string(); TEHAI_SIZE])
            .collect();

        let tsumo_event = match my_tiles.len() {
            TEHAI_SIZE => {
                // Non-dealer: our 13 tiles fill our row; dealer's first draw
                // is unknown to us.
                let mut my_row = my_tiles.clone();
                my_row.sort_by(|a, b| compare_pai(a, b));
                fill_seat_row(&mut tehais, seat, my_row)?;
                if oya == seat {
                    bail!("dealer must receive 14 tiles, got 13");
                }
                MjaiEvent::Tsumo {
                    actor: oya,
                    pai: UNKNOWN_TILE.into(),
                }
            }
            TSUMO_TEHAI_SIZE => {
                // Dealer: first 13 tiles → our tehai (sorted), 14th tile is
                // the dealer's opening tsumo.
                if oya != seat {
                    bail!("non-dealer must receive 13 tiles, got 14");
                }
                let mut my_row: Vec<String> = my_tiles[..TEHAI_SIZE].to_vec();
                my_row.sort_by(|a, b| compare_pai(a, b));
                let tsumo_pai = my_tiles[TEHAI_SIZE].clone();
                fill_seat_row(&mut tehais, seat, my_row)?;
                MjaiEvent::Tsumo {
                    actor: seat,
                    pai: tsumo_pai,
                }
            }
            n => bail!("unexpected tile count {n} in ActionNewRound (expected 13 or 14)"),
        };

        info!(
            target: "akagi::bridge::majsoul",
            "start_kyoku bakaze={bakaze} kyoku={kyoku} oya={oya} honba={ben} kyotaku={liqibang}",
            kyoku = oya + 1,
        );

        // Fresh kyoku — reset dora + riichi + discard bookkeeping.
        self.doras = vec![dora_marker.clone()];
        self.dora_timing = None;
        self.deferred_doras.clear();
        self.last_revealed_tile_actor = None;
        self.pending_reach_accepted = None;
        for slot in &mut self.pon_melds {
            slot.clear();
        }

        Ok(vec![
            MjaiEvent::StartKyoku {
                bakaze,
                dora_marker,
                kyoku: oya + 1,
                honba: ben,
                kyotaku: liqibang,
                oya,
                scores,
                tehais,
                num_players: self.num_players,
                catch_up: 0,
            },
            tsumo_event,
        ])
    }

    /// `ActionNoTile` (荒牌流局, exhaustive draw) → `[ryukyoku{deltas},
    /// end_kyoku]`. The mjai spec text only mentions ryukyoku for
    /// 九種九牌, but libriichi/Mortal use the same event for noten
    /// payments and carry the deltas in the optional `deltas` field; we
    /// follow that convention so downstream stat code can attribute the
    /// payment correctly.
    ///
    /// `data.scores[]` is an array of `NoTileScoreInfo` — each entry
    /// carries its own `delta_scores` array sized to `num_players`. Multiple
    /// entries can occur (rare — e.g. tenpai redistribution + nagashi mangan
    /// in the same frame); the bridge sums them per seat.
    pub(super) fn build_no_tile(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let deltas = sum_delta_scores(data, self.num_players)?;
        Ok(vec![MjaiEvent::Ryukyoku { deltas }, MjaiEvent::EndKyoku])
    }

    /// `ActionHule` (胡牌) → one `hora` per entry in `data.hules[]`,
    /// followed by `end_kyoku`.
    ///
    /// Per mjai semantics:
    /// - `actor = hule.seat`.
    /// - `target = actor` when `hule.zimo` (self-tsumo); otherwise the
    ///   discarder, which mjai requires us to track ourselves —
    ///   `HuleInfo` doesn't carry it. We use `self.last_revealed_tile_actor` set by
    ///   the most recent `build_dahai`.
    /// - `deltas = data.delta_scores` (top-level, the round's net point
    ///   change). For multi-ron we attach the same total to each `hora`
    ///   event; the consumer can dedupe if it cares (Mortal-style stats
    ///   only count points once anyway).
    /// - `ura_markers = hule.li_doras` when `hule.liqi` is true (riichi
    ///   reveals the ura), else `None`. An empty `li_doras` array under
    ///   `liqi=true` still becomes `Some(vec![])` so consumers can tell
    ///   "had a riichi but no ura markers" from "no riichi".
    pub(super) fn build_hule(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let hules = data
            .get("hules")
            .and_then(JsonValue::as_array)
            .context("ActionHule missing hules")?;
        if hules.is_empty() {
            bail!("ActionHule with empty hules");
        }
        let deltas = data
            .get("delta_scores")
            .and_then(JsonValue::as_array)
            .map(|a| parse_deltas(a))
            .transpose()?;

        let mut events = Vec::with_capacity(hules.len() + 1);
        for hule in hules {
            let actor = hule
                .get("seat")
                .and_then(JsonValue::as_u64)
                .context("HuleInfo missing seat")? as Actor;
            let zimo = hule
                .get("zimo")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
            let target = if zimo {
                actor
            } else {
                self.last_revealed_tile_actor
                    .context("ron win without preceding tile-revealing action")?
            };
            let liqi = hule
                .get("liqi")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
            let ura_markers = if liqi {
                let arr = hule
                    .get("li_doras")
                    .and_then(JsonValue::as_array)
                    .map(|a| -> Result<Vec<String>> {
                        a.iter()
                            .map(|v| {
                                v.as_str()
                                    .context("li_doras entry not a string")
                                    .and_then(|s| ms_to_mjai(s).map(String::from))
                            })
                            .collect()
                    })
                    .transpose()?
                    .unwrap_or_default();
                Some(arr)
            } else {
                None
            };
            events.push(MjaiEvent::Hora {
                actor,
                target,
                deltas: deltas.clone(),
                ura_markers,
            });
        }
        events.push(MjaiEvent::EndKyoku);
        Ok(events)
    }

    /// `ActionLiuJu` (途中流局, abortive draw) → `[ryukyoku, end_kyoku]`
    /// without deltas. Covers 九種九牌 / 四風連打 / 四家立直 / 四開槓 /
    /// 三家和了 (4p) and 九種九牌 / 四開槓 (3p — sufuurenta and suucha
    /// riichi need 4 players and don't apply to sanma).
    ///
    /// The proto carries `ActionLiuJu.type: uint32` for the abortive cause
    /// but no enum exists in `liqi.proto`. Both Akagi-Python and AkagiNG
    /// ignore the field entirely and emit a generic ryukyoku. We follow
    /// suit until real captures of each type value arrive — at that point
    /// we can surface a `reason` field on `MjaiEvent::Ryukyoku`.
    pub(super) fn build_liu_ju(&mut self, _data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        Ok(vec![
            MjaiEvent::Ryukyoku { deltas: None },
            MjaiEvent::EndKyoku,
        ])
    }
}

/// Parse `data.scores` into a `Vec<i32>` of native length (3 for sanma, 4 for
/// yonma). No padding — the wire format reflects the table's actual seat count.
fn parse_scores(data: &JsonValue) -> Result<Vec<i32>> {
    let arr = data
        .get("scores")
        .and_then(JsonValue::as_array)
        .context("ActionNewRound missing scores")?;
    arr.iter()
        .map(|v| {
            v.as_i64()
                .context("non-integer score")?
                .try_into()
                .context("score out of i32 range")
        })
        .collect()
}

/// Place a 13-tile row into `tehais[seat]`. Errors if `seat` is out of range
/// for the supplied tehais Vec or the row isn't exactly 13 tiles long.
fn fill_seat_row(tehais: &mut [Vec<String>], seat: Actor, row: Vec<String>) -> Result<()> {
    if (seat as usize) >= tehais.len() {
        bail!("seat {seat} out of range");
    }
    if row.len() != TEHAI_SIZE {
        bail!(
            "expected {TEHAI_SIZE} tiles for seat row, got {}",
            row.len()
        );
    }
    tehais[seat as usize] = row;
    Ok(())
}

/// Parse a JSON array of integers into `Vec<i32>` of native length.
fn parse_deltas(arr: &[JsonValue]) -> Result<Vec<i32>> {
    arr.iter()
        .map(|v| {
            v.as_i64()
                .context("delta_scores entry not an integer")?
                .try_into()
                .context("delta_scores entry out of i32 range")
        })
        .collect()
}

/// Sum every `delta_scores` array under `data.scores[]` into a single
/// `Vec<i32>` sized to `num_players`. Returns `None` when no entries are
/// present (no point change — kept distinguishable from an explicit all-zero
/// delta). Each entry's length is expected to match `num_players`; entries
/// shorter than that are zero-extended (defensive — Majsoul should always
/// emit the right length).
fn sum_delta_scores(data: &JsonValue, num_players: u8) -> Result<Option<Vec<i32>>> {
    let arr = match data.get("scores").and_then(JsonValue::as_array) {
        Some(a) if !a.is_empty() => a,
        _ => return Ok(None),
    };
    let n = num_players as usize;
    let mut total = vec![0i32; n];
    for entry in arr {
        let deltas = match entry.get("delta_scores").and_then(JsonValue::as_array) {
            Some(d) => d,
            None => continue,
        };
        for (i, v) in deltas.iter().take(n).enumerate() {
            let val: i32 = v
                .as_i64()
                .context("non-integer delta_scores entry")?
                .try_into()
                .context("delta_scores out of i32 range")?;
            total[i] = total[i].saturating_add(val);
        }
    }
    Ok(Some(total))
}
