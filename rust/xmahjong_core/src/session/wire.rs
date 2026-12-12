use super::{strip_aka, BotCandidateUi, HelperSession};

#[derive(Debug, Clone)]
pub(super) struct WireOp {
    pub(super) op_name: String,
    pub(super) combinations: Vec<Vec<String>>,
}

impl HelperSession {
    /// Encode a raw Mahjong Soul Lobby Request frame for `.lq.Lobby.matchGame`.
    /// Format: `[0x02, msg_id_lo, msg_id_hi, Wrapper(".lq.Lobby.matchGame", ReqJoinMatchQueue)]`.
    pub fn build_match_game_frame(
        &self,
        mode_id: u32,
        msg_id: u16,
        fallback_version: &str,
    ) -> Vec<u8> {
        let ver = if !self.client_version_string.is_empty() {
            self.client_version_string.as_str()
        } else {
            fallback_version
        };
        let mut req = Vec::new();
        // field 1: uint32 match_mode = 1
        req.push(0x08);
        encode_varint(&mut req, mode_id as u64);
        // field 2: string client_version_string = 2
        if !ver.is_empty() {
            req.push(0x12);
            encode_varint(&mut req, ver.len() as u64);
            req.extend_from_slice(ver.as_bytes());
        }

        let method = b".lq.Lobby.matchGame";
        let mut wrapper = Vec::with_capacity(method.len() + req.len() + 12);
        // field 1: string name = 1
        wrapper.push(0x0a);
        encode_varint(&mut wrapper, method.len() as u64);
        wrapper.extend_from_slice(method);
        // field 2: bytes data = 2
        wrapper.push(0x12);
        encode_varint(&mut wrapper, req.len() as u64);
        wrapper.extend_from_slice(&req);

        let mut frame = Vec::with_capacity(3 + wrapper.len());
        frame.push(0x02); // MessageType::Request
        frame.push((msg_id & 0xff) as u8);
        frame.push(((msg_id >> 8) & 0xff) as u8);
        frame.extend_from_slice(&wrapper);
        frame
    }

    pub(super) fn observe_parsed_frame(
        &mut self,
        ws_id: u32,
        pf: &crate::schema::ParsedFrame,
    ) -> (Option<bool>, bool) {
        let mut hud_changed = false;
        if let Some(ver) = pf
            .args
            .get("payload")
            .and_then(|p| p.get("client_version_string"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            self.client_version_string = ver.to_string();
        }
        if pf.method.starts_with(".lq.Lobby.") && self.lobby_ws_id != Some(ws_id) {
            self.lobby_ws_id = Some(ws_id);
        }

        let kind = pf.args.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        match pf.method.as_str() {
            ".lq.Lobby.matchGame"
            | ".lq.Lobby.startUnifiedMatch"
            | ".lq.Lobby.matchShiLian" => {
                if let Some(id) = pf.args.get("msg_id").and_then(|v| v.as_u64()) {
                    let key = (ws_id, id);
                    if kind == "REQUEST" && !self.match_queuing {
                        self.pending_match = Some(key);
                        self.status = "等待匹配确认…".to_string();
                        hud_changed = true;
                    } else if kind == "RESPONSE" && self.pending_match == Some(key) {
                        self.pending_match = None;
                        let code = pf.args.pointer("/payload/error/code")
                            .and_then(|v| v.as_u64()).unwrap_or(0);
                        self.match_queuing = code == 0;
                        self.status = if self.match_queuing {
                            "正在匹配下一把…".to_string()
                        } else {
                            self.game_ended = false;
                            format!("匹配失败（{code}），请手动匹配")
                        };
                        hud_changed = true;
                    }
                }
            }
            ".lq.Lobby.cancelMatch"
            | ".lq.Lobby.cancelQueue"
            | ".lq.Lobby.cancelUnifiedMatch" if kind == "REQUEST" => {
                if self.pending_match.is_some() || self.match_queuing || self.game_ended {
                    self.pending_match = None;
                    self.match_queuing = false;
                    self.game_ended = false;
                    self.status = "已取消匹配".to_string();
                    hud_changed = true;
                }
            }
            ".lq.NotifyMatchGameStart" | ".lq.FastTest.authGame" => {
                if self.pending_match.is_some() || self.match_queuing || self.game_ended {
                    self.pending_match = None;
                    self.match_queuing = false;
                    self.game_ended = false;
                    hud_changed = true;
                }
            }
            _ => {}
        }

        if pf.method == ".lq.ActionPrototype" {
            let op_obj = pf
                .args
                .get("payload")
                .and_then(|p| p.get("data"))
                .and_then(|d| d.get("operation"));
            if let Some(op) = op_obj.and_then(|o| o.as_object()) {
                let op_seat = op.get("seat").and_then(|s| s.as_u64()).map(|s| s as u8);
                let our_seat = self
                    .last_snapshot
                    .as_ref()
                    .and_then(|s| s.our_seat)
                    .or_else(|| self.hud_rules.as_ref().map(|m| m.seat()));
                if op_seat.is_some() && (our_seat.is_none() || op_seat == our_seat) {
                    let mut parsed_ops = Vec::new();
                    if let Some(list) = op.get("operation_list").and_then(|l| l.as_array()) {
                        for item in list {
                            let Some(code) = item.get("type").and_then(|t| t.as_u64()) else {
                                continue;
                            };
                            let Some(name) = majsoul_op_code_to_name(code as u32) else {
                                continue;
                            };
                            let mut combs = Vec::new();
                            if let Some(arr) = item.get("combination").and_then(|c| c.as_array()) {
                                for s in arr.iter().filter_map(|v| v.as_str()) {
                                    let tiles: Vec<String> = s
                                        .split('|')
                                        .filter(|part| !part.is_empty())
                                        .map(ms_tile_str_to_mjai)
                                        .collect();
                                    if !tiles.is_empty() {
                                        combs.push(tiles);
                                    }
                                }
                            }
                            parsed_ops.push(WireOp {
                                op_name: name.to_string(),
                                combinations: combs,
                            });
                        }
                    }
                    let win = parsed_ops.iter().find_map(|op| match op.op_name.as_str() {
                        "zimo" => Some(true),
                        "ron" => Some(false),
                        _ => None,
                    });
                    self.wire_ops = parsed_ops;
                    return (win, hud_changed);
                }
            }
        }
        (None, hud_changed)
    }
}

pub(super) fn annotate_call_options(wire_ops: &[WireOp], cands: &mut [BotCandidateUi]) {
    for cand in cands.iter_mut() {
        match cand.action.as_str() {
            "chi" | "pon" => {
                let Some(wire_op) = wire_ops.iter().find(|w| w.op_name == cand.action) else {
                    continue;
                };
                let count = wire_op.combinations.len();
                cand.call_option_count = count;
                if count <= 1 {
                    cand.call_option_idx = if count == 1 { Some(0) } else { None };
                    continue;
                }
                let mut want: Vec<String> = cand.consumed.clone();
                want.sort();
                let exact = wire_op.combinations.iter().position(|comb| {
                    let mut c = comb.clone();
                    c.sort();
                    c == want
                });
                let idx = exact.or_else(|| {
                    let mut want_deaka: Vec<String> =
                        want.iter().map(|t| strip_aka(t).to_string()).collect();
                    want_deaka.sort();
                    wire_op.combinations.iter().position(|comb| {
                        let mut c: Vec<String> =
                            comb.iter().map(|t| strip_aka(t).to_string()).collect();
                        c.sort();
                        c == want_deaka
                    })
                });
                cand.call_option_idx = idx.or(Some(0));
            }
            "ankan" | "kakan" => {
                // Mahjong Soul merges self-turn ankan (type 4) and kakan (type 6) into one
                // "杠" button whose secondary popup lists all kan combinations in wire order.
                let merged: Vec<&Vec<String>> = wire_ops
                    .iter()
                    .filter(|w| matches!(w.op_name.as_str(), "ankan" | "kakan"))
                    .flat_map(|w| w.combinations.iter())
                    .collect();
                let count = merged.len();
                cand.call_option_count = count;
                if count <= 1 {
                    cand.call_option_idx = if count == 1 { Some(0) } else { None };
                    continue;
                }
                let target_base = cand
                    .tile
                    .as_deref()
                    .or_else(|| cand.consumed.first().map(String::as_str))
                    .map(strip_aka);
                let idx = target_base.and_then(|want_base| {
                    merged.iter().position(|comb| {
                        comb.first()
                            .is_some_and(|first| strip_aka(first) == want_base)
                    })
                });
                cand.call_option_idx = idx.or(Some(0));
            }
            _ => {}
        }
    }
}

fn majsoul_op_code_to_name(code: u32) -> Option<&'static str> {
    Some(match code {
        2 => "chi",
        3 => "pon",
        4 => "ankan",
        5 => "daiminkan",
        6 => "kakan",
        7 => "reach",
        8 => "zimo",
        9 => "ron",
        10 => "kyushu",
        _ => return None,
    })
}

fn ms_tile_str_to_mjai(s: &str) -> String {
    match s {
        "0m" => "5mr".into(),
        "0p" => "5pr".into(),
        "0s" => "5sr".into(),
        "1z" => "E".into(),
        "2z" => "S".into(),
        "3z" => "W".into(),
        "4z" => "N".into(),
        "5z" => "P".into(),
        "6z" => "F".into(),
        "7z" => "C".into(),
        other => other.to_string(),
    }
}

fn encode_varint(buf: &mut Vec<u8>, mut value: u64) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.push(byte);
        if value == 0 {
            break;
        }
    }
}
