//! Resolve seats and game identity, and convert final standings to seat order.

use super::MajsoulBridge;
use crate::schema::{mjai::Actor, GameMeta, MatchInfo, MjaiEvent};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use tracing::{info, warn};

impl MajsoulBridge {
    pub(super) fn handle_auth_game_response(&mut self, payload: &JsonValue) -> Vec<MjaiEvent> {
        let Some(account_id) = self.account_id else {
            warn!(
                target: "akagi::bridge::majsoul",
                "authGame response received without prior request — cannot resolve seat"
            );
            return Vec::new();
        };
        let Some(seat_list) = payload.get("seat_list").and_then(JsonValue::as_array) else {
            warn!(
                target: "akagi::bridge::majsoul",
                "authGame response missing seat_list: {payload}"
            );
            return Vec::new();
        };
        let position = seat_list
            .iter()
            .position(|v| v.as_u64() == Some(account_id));
        let Some(seat) = position else {
            warn!(
                target: "akagi::bridge::majsoul",
                "account_id {account_id} not found in seat_list {seat_list:?}"
            );
            return Vec::new();
        };
        let seat = seat as Actor;
        self.seat = Some(seat);
        // 3p tables produce length-3 seat_list; 4p length-4. Anything else
        // would be a protocol surprise — clamp into [3, 4] but log loudly.
        let detected = seat_list.len() as u8;
        if detected != 3 && detected != 4 {
            warn!(
                target: "akagi::bridge::majsoul",
                "unexpected seat_list length {detected}; defaulting num_players=4"
            );
            self.num_players = 4;
        } else {
            self.num_players = detected;
        }
        let meta_u32 = |key: &str| {
            payload
                .pointer(&format!("/game_config/meta/{key}"))
                .and_then(JsonValue::as_u64)
                .and_then(|value| u32::try_from(value).ok())
                .filter(|&value| value != 0)
        };
        let mode_id = meta_u32("mode_id");
        let room_id = meta_u32("room_id");
        let contest_uid = meta_u32("contest_uid");
        let match_mode = payload
            .pointer("/game_config/mode/mode")
            .and_then(JsonValue::as_u64)
            .and_then(|value| u8::try_from(value).ok());
        let names = names_from_payload(payload, seat_list);
        info!(
            target: "akagi::bridge::majsoul",
            "seat resolved: account_id={account_id} seat={seat} num_players={np} mode_id={mode_id:?} match_mode={match_mode:?} names={names:?}",
            np = self.num_players,
        );
        vec![MjaiEvent::StartGame {
            names,
            kyoku_first: None,
            aka_flag: None,
            id: Some(seat),
            num_players: self.num_players,
            game_meta: Some(GameMeta {
                game_id: self.game_id,
                match_mode,
                match_info: Some(MatchInfo::Majsoul {
                    game_uuid: self.game_uuid.clone(),
                    mode_id,
                    room_id,
                    contest_uid,
                }),
            }),
        }]
    }
}

pub(super) fn stable_game_id(game_uuid: &str) -> u64 {
    // FNV-1a gives a compact, stable reconnect key for the recorder's dedup.
    // The raw UUID is kept separately on the bridge and persisted via
    // `MatchInfo` into the local history index (never uploaded).
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in game_uuid.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// `result.players` is ordered by placement and each row carries its absolute
/// seat plus the raw final score (`part_point_1`). Convert both to seat order.
pub(super) fn parse_game_end_standings(
    payload: &JsonValue,
    num_players: u8,
) -> Option<(Vec<i32>, Vec<u8>)> {
    let n = usize::from(num_players);
    if !(3..=4).contains(&n) {
        return None;
    }
    let players = payload.pointer("/result/players")?.as_array()?;
    if players.len() != n {
        return None;
    }

    let mut scores = vec![None; n];
    let mut ranks = vec![None; n];
    for (rank0, player) in players.iter().enumerate() {
        let seat = usize::try_from(player.get("seat")?.as_u64()?).ok()?;
        let score = i32::try_from(player.get("part_point_1")?.as_i64()?).ok()?;
        if seat >= n || scores[seat].is_some() {
            return None;
        }
        scores[seat] = Some(score);
        ranks[seat] = Some((rank0 + 1) as u8);
    }
    Some((
        scores.into_iter().collect::<Option<Vec<_>>>()?,
        ranks.into_iter().collect::<Option<Vec<_>>>()?,
    ))
}

/// Resolve seat → display name via `payload.players[]` (account_id → nickname).
/// Robot seats are absent from `players` (they live under `robots[]` without
/// a nickname), so they get an empty string. Returned `Vec` length matches
/// `seat_list.len()` (3 for sanma, 4 for yonma).
fn names_from_payload(payload: &JsonValue, seat_list: &[JsonValue]) -> Vec<String> {
    let mut nick: HashMap<u64, String> = HashMap::new();
    if let Some(players) = payload.get("players").and_then(JsonValue::as_array) {
        for p in players {
            if let (Some(id), Some(name)) = (
                p.get("account_id").and_then(JsonValue::as_u64),
                p.get("nickname").and_then(JsonValue::as_str),
            ) {
                nick.insert(id, name.to_string());
            }
        }
    }
    seat_list
        .iter()
        .map(|v| {
            v.as_u64()
                .and_then(|id| nick.get(&id).cloned())
                .unwrap_or_default()
        })
        .collect()
}
