//! Calls, kan declarations and red-five composition.

use super::{tile::ms_to_mjai, DoraTiming, MajsoulBridge};
use crate::schema::{mjai::Actor, MjaiEvent};
use anyhow::{bail, Context, Result};
use serde_json::Value as JsonValue;
use tracing::warn;

// ChiPengGang.type
const CHI_PENG_GANG_CHI: u64 = 0;
const CHI_PENG_GANG_PENG: u64 = 1;
const CHI_PENG_GANG_GANG: u64 = 2;

// AnGangAddGang.type
const AN_GANG_ADD_GANG_AN: u64 = 3;
const AN_GANG_ADD_GANG_ADD: u64 = 2;

impl MajsoulBridge {
    /// `ActionChiPengGang` → `chi` / `pon` / `daiminkan`. `froms[i]`
    /// identifies whose discard supplied tile `tiles[i]`; the sole
    /// non-actor seat is the meld's `target`, its tile is `pai`, and the
    /// remaining tiles are `consumed`.
    pub(super) fn build_chi_peng_gang(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let actor = data
            .get("seat")
            .and_then(JsonValue::as_u64)
            .context("ActionChiPengGang missing seat")? as Actor;
        let kind = data
            .get("type")
            .and_then(JsonValue::as_u64)
            .context("ActionChiPengGang missing type")?;
        let tiles = data
            .get("tiles")
            .and_then(JsonValue::as_array)
            .context("ActionChiPengGang missing tiles")?;
        let froms = data
            .get("froms")
            .and_then(JsonValue::as_array)
            .context("ActionChiPengGang missing froms")?;
        if tiles.len() != froms.len() {
            bail!(
                "ActionChiPengGang tiles/froms length mismatch: {} vs {}",
                tiles.len(),
                froms.len()
            );
        }

        let mut target = actor;
        let mut pai = String::new();
        let mut consumed: Vec<String> = Vec::new();
        for (idx, from) in froms.iter().enumerate() {
            let from_seat =
                from.as_u64()
                    .context("ActionChiPengGang.froms[i] not a uint")? as Actor;
            let tile_raw = tiles[idx]
                .as_str()
                .context("ActionChiPengGang.tiles[i] not a string")?;
            let tile = ms_to_mjai(tile_raw)?.to_string();
            if from_seat == actor {
                consumed.push(tile);
            } else {
                target = from_seat;
                pai = tile;
            }
        }
        if target == actor {
            bail!("ActionChiPengGang: no foreign seat in froms");
        }
        if pai.is_empty() {
            bail!("ActionChiPengGang: target tile not found");
        }

        let event = match kind {
            CHI_PENG_GANG_CHI => {
                if self.num_players == 3 {
                    // Sanma has no chi. Majsoul shouldn't send it for 3p
                    // tables but log loudly and drop if it does, rather than
                    // propagate a malformed mjai stream.
                    warn!(
                        target: "akagi::bridge::majsoul",
                        "received ActionChiPengGang(chi) in 3p flow; dropping (data={data})"
                    );
                    return Ok(Vec::new());
                }
                if consumed.len() != 2 {
                    bail!("chi expects 2 consumed tiles, got {}", consumed.len());
                }
                let consumed: [String; 2] = consumed
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("chi consumed array conversion failed"))?;
                MjaiEvent::Chi {
                    actor,
                    target,
                    pai,
                    consumed,
                }
            }
            CHI_PENG_GANG_PENG => {
                if consumed.len() != 2 {
                    bail!("pon expects 2 consumed tiles, got {}", consumed.len());
                }
                let consumed: [String; 2] = consumed
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("pon consumed array conversion failed"))?;
                if let Some(slot) = self.pon_melds.get_mut(actor as usize) {
                    slot.push([pai.clone(), consumed[0].clone(), consumed[1].clone()]);
                }
                MjaiEvent::Pon {
                    actor,
                    target,
                    pai,
                    consumed,
                }
            }
            CHI_PENG_GANG_GANG => {
                if consumed.len() != 3 {
                    bail!("daiminkan expects 3 consumed tiles, got {}", consumed.len());
                }
                let consumed: [String; 3] = consumed
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("daiminkan consumed array conversion failed"))?;
                // 後乗り: dora is flipped after the rinshan tsumo, before
                // the next dahai.
                self.dora_timing = Some(DoraTiming::PendingAfterRinshan);
                MjaiEvent::Daiminkan {
                    actor,
                    target,
                    pai,
                    consumed,
                }
            }
            other => bail!("unknown ActionChiPengGang.type: {other}"),
        };
        Ok(vec![event])
    }

    /// `ActionAnGangAddGang` → `ankan` (type 3) or `kakan` (type 2). The
    /// `tiles` field is a single tile string (not a list) — for ankan it
    /// names the four-of-a-kind, for kakan it names the new tile being
    /// added on top of an existing pon.
    ///
    /// The payload has a `doras` field; live servers deliver kan reveals
    /// on later messages instead, but it is consumed here defensively so
    /// a marker arriving this early is neither lost nor double-emitted:
    /// for ankan it flips right after the `ankan` event (即乗り), for
    /// kakan it is deferred to the commit event (後乗り).
    pub(super) fn build_an_gang_add_gang(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let actor = data
            .get("seat")
            .and_then(JsonValue::as_u64)
            .context("ActionAnGangAddGang missing seat")? as Actor;
        let kind = data
            .get("type")
            .and_then(JsonValue::as_u64)
            .context("ActionAnGangAddGang missing type")?;
        let tile_raw = data
            .get("tiles")
            .and_then(JsonValue::as_str)
            .context("ActionAnGangAddGang.tiles not a string")?;
        let pai = ms_to_mjai(tile_raw)?.to_string();

        let mut new_markers = self.consume_new_doras(data)?;
        let mut events = Vec::with_capacity(new_markers.len() + 1);
        match kind {
            AN_GANG_ADD_GANG_AN => {
                let consumed = ankan_consumed(&pai);
                events.push(MjaiEvent::Ankan { actor, consumed });
                if new_markers.is_empty() {
                    // 即乗り: the reveal rides the upcoming rinshan deal.
                    self.dora_timing = Some(DoraTiming::PendingBeforeRinshan);
                } else {
                    // Reveal already delivered with the kan itself.
                    for dora_marker in new_markers {
                        events.push(MjaiEvent::Dora { dora_marker });
                    }
                }
            }
            AN_GANG_ADD_GANG_ADD => {
                let normal = pai.trim_end_matches('r');
                let recorded = self.pon_melds.get_mut(actor as usize).and_then(|slot| {
                    let pos = slot
                        .iter()
                        .position(|m| m[0].trim_end_matches('r') == normal)?;
                    let mut tiles = slot.swap_remove(pos);
                    // Canonical mjai order places any red five first (e.g. `["5mr", "5m", "5m"]`).
                    tiles.sort_by_key(|t| !t.ends_with('r'));
                    Some(tiles)
                });
                let consumed = recorded.unwrap_or_else(|| kakan_consumed(&pai));
                // 後乗り: dora flips after rinshan tsumo, before dahai.
                self.deferred_doras.append(&mut new_markers);
                self.dora_timing = Some(DoraTiming::PendingAfterRinshan);
                events.push(MjaiEvent::Kakan {
                    actor,
                    pai,
                    consumed,
                });
            }
            other => bail!("unknown ActionAnGangAddGang.type: {other}"),
        }
        // Both kan types expose a tile another seat may rob:
        //   - kakan → 搶槓 (chankan).
        //   - ankan → 国士無双搶暗槓 (only kokushi can rob; the server
        //     would only emit `ActionHule` in that valid case anyway, so
        //     unconditional tracking is safe).
        // A ron on an earlier discard can never arrive *after* a kan: the
        // discard's ron window closes when the kan is declared, so any
        // `discard → kan → hule` sequence is a robbing-the-kan win whose
        // target is the kan actor. Updating unconditionally is therefore
        // correct — no overwrite hazard exists.
        self.last_revealed_tile_actor = Some(actor);
        Ok(events)
    }
}

/// Mjai uses one red-five token (`5mr`/`5pr`/`5sr`) and three normals when a
/// red is in the kan. `pai` may itself be either form. Returns 4 tiles with
/// at most one red five, placed at index 0 when present.
fn ankan_consumed(pai: &str) -> [String; 4] {
    let normal = pai.trim_end_matches('r').to_string();
    let mut out = std::array::from_fn(|_| normal.clone());
    if pai_has_red_form(&normal) {
        out[0] = format!("{normal}r");
    }
    out
}

/// Same shape as `ankan_consumed`, but for the 3 tiles already in the
/// existing pon. The kan'd tile (`pai`) is the new addition and reported
/// separately on the `kakan` event.
/// Build the 3 `consumed` tiles for a kakan (加杠).
///
/// `pai` is the **new** tile being added on top of the existing pon.
/// `consumed` is the pon's original 3 tiles, which we must reconstruct
/// from tile identity alone (the server doesn't re-send them).
///
/// Red-five handling: the pon's tiles are whatever the player held when
/// they called pon.  We only know the tile identity from `pai`; we cannot
/// know whether the pon contained a red five.  The safest assumption that
/// avoids a spurious phantom dora is to **mirror** the new tile:
///   - If the new tile is a red five, the pon likely used the remaining
///     three non-red copies → consumed = [5m, 5m, 5m].
///   - If the new tile is a plain five, the pon may contain a red copy
///     → consumed = [5mr, 5m, 5m] (one red, two plain).
///
/// This matches the existing `ankan_consumed` convention and avoids
/// over-reporting dora when the new tile itself is already red.
fn kakan_consumed(pai: &str) -> [String; 3] {
    let normal = pai.trim_end_matches('r').to_string();
    let mut out: [String; 3] = std::array::from_fn(|_| normal.clone());
    // Only inject a red copy into consumed when the new tile is NOT red;
    // if the new tile is already the red five, the pon held no reds.
    if pai_has_red_form(&normal) && !pai.ends_with('r') {
        out[0] = format!("{normal}r");
    }
    // When the new tile IS the red five, all three consumed tiles stay as
    // the plain form — no change needed; `out` is already all `normal`.
    out
}

/// True if `pai` is a numbered 5 in m/p/s suits (the only tiles with a red
/// counterpart). Honors and non-fives never have a red form.
fn pai_has_red_form(pai: &str) -> bool {
    matches!(pai, "5m" | "5p" | "5s")
}

#[cfg(test)]
mod tests {
    #[test]
    fn ankan_consumed_with_red_five() {
        // Ankan of 5m: must contain exactly one 5mr (the only red 5m in
        // the wall) and three regular 5m.
        let consumed = super::ankan_consumed("5m");
        assert_eq!(consumed, ["5mr", "5m", "5m", "5m"].map(String::from));
        let consumed = super::ankan_consumed("5mr");
        assert_eq!(consumed, ["5mr", "5m", "5m", "5m"].map(String::from));
    }

    #[test]
    fn ankan_consumed_no_red_form() {
        let consumed = super::ankan_consumed("E");
        assert_eq!(consumed, ["E", "E", "E", "E"].map(String::from));
        let consumed = super::ankan_consumed("1p");
        assert_eq!(consumed, ["1p", "1p", "1p", "1p"].map(String::from));
    }

    #[test]
    fn kakan_consumed_red_handling() {
        // Adding normal 5m on top of an existing pon → the pon must
        // already contain the red.
        assert_eq!(
            super::kakan_consumed("5m"),
            ["5mr", "5m", "5m"].map(String::from)
        );
        // Adding the red 5m → existing pon was three normal 5m.
        assert_eq!(
            super::kakan_consumed("5mr"),
            ["5m", "5m", "5m"].map(String::from)
        );
        // Non-five tiles never have a red form.
        assert_eq!(
            super::kakan_consumed("9p"),
            ["9p", "9p", "9p"].map(String::from)
        );
    }
}
