//! Draws, discards, north extractions and dora reveal order.

use super::{tile::ms_to_mjai, DoraTiming, MajsoulBridge, UNKNOWN_TILE};
use crate::schema::{mjai::Actor, MjaiEvent};
use anyhow::{bail, Context, Result};
use serde_json::Value as JsonValue;
use tracing::warn;

impl MajsoulBridge {
    /// `ActionDealTile` → mjai `tsumo`. Server omits the `tile` field for
    /// other players' draws (we don't see what they got), so an empty /
    /// missing tile becomes `"?"`. Our own draws carry the real tile.
    ///
    /// When this deal is the rinshan after an ankan, the new dora marker
    /// arrives in `data.doras` and flips before the tsumo (即乗り). For
    /// kakan/daiminkan the live server withholds the marker until the kan
    /// declarer's next discard (`build_dahai` picks it up there); if it
    /// nevertheless shows up on the rinshan deal, it is deferred to the
    /// commit event per 後乗り (see `DoraTiming`).
    pub(super) fn build_tsumo(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let self_seat = self.seat.context("seat unresolved at ActionDealTile")?;
        let actor = data.get("seat").and_then(JsonValue::as_u64).unwrap_or(0) as Actor;
        let tile_raw = data.get("tile").and_then(JsonValue::as_str).unwrap_or("");
        let pai = if actor == self_seat && !tile_raw.is_empty() {
            ms_to_mjai(tile_raw)?.to_string()
        } else {
            UNKNOWN_TILE.into()
        };

        let mut new_markers = self.consume_new_doras(data)?;
        let timing = self.dora_timing.take();
        let mut events = Vec::with_capacity(new_markers.len() + 1);

        match timing {
            Some(DoraTiming::PendingAfterRinshan) => {
                // Kakan/daiminkan: 後乗り — rinshan tsumo first. Markers
                // usually arrive with the upcoming discard instead, but if
                // this deal already carries them, hold them for the commit.
                self.deferred_doras.append(&mut new_markers);
            }
            Some(DoraTiming::PendingBeforeRinshan) => {
                // Ankan: 即乗り — flip dora, then rinshan tsumo.
                if new_markers.is_empty() {
                    warn!(
                        target: "akagi::bridge::majsoul",
                        "rinshan deal after ankan missing new dora marker"
                    );
                }
                for dora_marker in new_markers {
                    events.push(MjaiEvent::Dora { dora_marker });
                }
            }
            None => {
                // Unexpected dora bump outside a kan flow. Fall back to
                // emitting it before tsumo (Akagi-style) and warn so the
                // protocol drift is visible in logs.
                for dora_marker in new_markers {
                    warn!(
                        target: "akagi::bridge::majsoul",
                        "new dora marker {dora_marker} without preceding kan; emitting before tsumo"
                    );
                    events.push(MjaiEvent::Dora { dora_marker });
                }
            }
        }
        events.push(MjaiEvent::Tsumo { actor, pai });
        Ok(events)
    }

    /// `ActionDiscardTile` → mjai `dahai`. `moqie` (default false) maps
    /// directly to `tsumogiri`. `seat` defaults to 0 — Majsoul omits it
    /// for the dealer's first discard.
    ///
    /// Kan dora (後乗り): after a kakan/daiminkan the live server reveals
    /// the new marker by growing this message's `doras` array — the
    /// rinshan deal does *not* carry it. Any markers found here (plus any
    /// deferred from the rinshan deal) are emitted *before* the dahai
    /// event, matching the mjai state machine (tsumo → dora → dahai).
    ///
    /// Riichi: when `is_liqi` (or `is_wliqi`, double riichi) is set, a
    /// `reach` event precedes the `dahai` and `pending_reach_accepted` is
    /// queued for the *next* action — the mjai spec puts `reach_accepted`
    /// only after the declaration tile passes through (i.e. before the
    /// next tsumo / chi / pon / daiminkan), and a ron on that tile voids
    /// the riichi.
    pub(super) fn build_dahai(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let actor = data.get("seat").and_then(JsonValue::as_u64).unwrap_or(0) as Actor;
        let tile_raw = data
            .get("tile")
            .and_then(JsonValue::as_str)
            .context("ActionDiscardTile missing tile")?;
        if tile_raw.is_empty() {
            bail!("ActionDiscardTile.tile is empty");
        }
        let pai = ms_to_mjai(tile_raw)?.to_string();
        let tsumogiri = data
            .get("moqie")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        let is_riichi = data
            .get("is_liqi")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false)
            || data
                .get("is_wliqi")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);

        let mut events = self.commit_doras(data, 2)?;
        if is_riichi {
            events.push(MjaiEvent::Reach { actor, pai: None });
        }
        events.push(MjaiEvent::Dahai {
            actor,
            pai,
            tsumogiri,
        });
        if is_riichi {
            self.pending_reach_accepted = Some(actor);
        }
        self.last_revealed_tile_actor = Some(actor);
        Ok(events)
    }

    /// Compare `data.doras` against `self.doras`. If the server array has
    /// grown, return every newly appended entry (mjai-mapped, in reveal
    /// order) and sync `self.doras` to the full server array. Returns an
    /// empty vec when nothing is new.
    ///
    /// Syncing the full tail (not just the last entry) matters: the local
    /// list must never fall behind the server's, otherwise a later payload
    /// whose array hasn't grown would still compare longer and re-emit a
    /// stale marker (the double-`9m` in issue #244).
    ///
    /// The already-seen prefix is also validated. Indicators flip in dead
    /// wall slot order, so the server array should only ever *extend*
    /// what we've reported; a rewritten prefix means that assumption
    /// broke, and since mjai cannot retract an emitted marker the best we
    /// can do is warn and adopt the server's tail going forward.
    pub(super) fn consume_new_doras(&mut self, data: &JsonValue) -> Result<Vec<String>> {
        let arr = match data.get("doras").and_then(JsonValue::as_array) {
            Some(a) => a,
            None => return Ok(Vec::new()),
        };
        if arr.is_empty() {
            return Ok(Vec::new());
        }
        let mapped = arr
            .iter()
            .map(|entry| {
                entry
                    .as_str()
                    .context("doras entry not a string")
                    .and_then(|raw| ms_to_mjai(raw).map(|t| t.to_string()))
            })
            .collect::<Result<Vec<String>>>()?;

        let prefix_len = self.doras.len().min(mapped.len());
        if self.doras[..prefix_len] != mapped[..prefix_len] {
            warn!(
                target: "akagi::bridge::majsoul",
                "server dora array {mapped:?} does not extend the markers reported so far {local:?}; \
                 adopting the server tail (already-emitted markers cannot be retracted)",
                local = self.doras
            );
        }
        if mapped.len() <= self.doras.len() {
            return Ok(Vec::new());
        }
        let new_markers = mapped[self.doras.len()..].to_vec();
        self.doras = mapped;
        Ok(new_markers)
    }

    /// `ActionBaBei` (3p 北抜き / nukidora) → mjai `kita`.
    ///
    /// Captured Majsoul payload (3p AI room, 2026-04-29):
    ///
    /// ```json
    /// {"data":{"doras":[],"moqie":false,"seat":0,"tile_state":0,
    ///          "tingpais":[],"zhenting":false},
    ///  "name":"ActionBaBei","step":2}
    /// ```
    ///
    /// Notes:
    /// - No `tile` field — kita is always the North tile, so we hardcode
    ///   `pai = "N"` per the mjai 3p extension.
    /// - `doras: []` — kita itself does NOT flip a new dora indicator
    ///   (Tenhou rule, confirmed live). The array is still checked: after
    ///   a kakan/daiminkan the declarer may pull North instead of
    ///   discarding, and that babei is then the commit event carrying the
    ///   kan's 後乗り reveal — emitted before the `kita` event, together
    ///   with any marker deferred from the rinshan deal.
    /// - `last_revealed_tile_actor` is updated so a follow-up ron-on-kita
    ///   (chankan-style) gets the correct `target` in `build_hule`.
    ///
    /// Outside 3p tables Majsoul should never emit this; if it does, log
    /// a warning but still emit so the data isn't silently lost.
    pub(super) fn build_kita(&mut self, data: &JsonValue) -> Result<Vec<MjaiEvent>> {
        let actor = data
            .get("seat")
            .and_then(JsonValue::as_u64)
            .context("ActionBaBei missing seat")? as Actor;
        if self.num_players != 3 {
            warn!(
                target: "akagi::bridge::majsoul",
                "ActionBaBei received in {}p flow (expected 3p): {data}",
                self.num_players
            );
        }
        let mut events = self.commit_doras(data, 1)?;
        self.last_revealed_tile_actor = Some(actor);
        events.push(MjaiEvent::Kita {
            actor,
            pai: Some("N".to_string()),
        });
        Ok(events)
    }

    /// Both a discard and a north extraction reveal deferred kan markers
    /// before any newly reported ones and before the action itself.
    fn commit_doras(
        &mut self,
        data: &JsonValue,
        following_events: usize,
    ) -> Result<Vec<MjaiEvent>> {
        let mut markers = std::mem::take(&mut self.deferred_doras);
        markers.extend(self.consume_new_doras(data)?);
        let mut events = Vec::with_capacity(markers.len() + following_events);
        events.extend(
            markers
                .into_iter()
                .map(|dora_marker| MjaiEvent::Dora { dora_marker }),
        );
        Ok(events)
    }
}
