//! Majsoul protocol bridge.
//!
//! Wire format (see `parser.rs` for full layout):
//!   `[type byte] [msg_id u16 LE?] [Wrapper protobuf] ...`
//!
//! Type byte: 1=Notify, 2=Request, 3=Response. Request/Response carry a
//! little-endian u16 message id at offset 1..3; Notify does not.
//!
//! Each WebSocket flow has its own id sequence and pending request map, so
//! create one `MajsoulBridge` per connection.

mod actions;
mod game;
mod melds;
pub mod parser;
mod restore;
mod round;
pub mod tile;
mod turns;

use super::{Bridge, Direction, ParseResult};
use crate::{
    autoplay::budget::SharedTimeBudget,
    config::Platform,
    logger::{FlowLogger, Session},
    schema::{mjai::Actor, MjaiEvent},
};
use chrono::Local;
use game::{parse_game_end_standings, stable_game_id};
use parser::{LiqiParser, MessageType, ParsedMessage};
use serde_json::{json, Value as JsonValue};
use std::sync::Arc;
use tracing::{info, warn};

const METHOD_AUTH_GAME: &str = ".lq.FastTest.authGame";
const METHOD_ACTION_PROTOTYPE: &str = ".lq.ActionPrototype";
const METHOD_NOTIFY_GAME_END_RESULT: &str = ".lq.NotifyGameEndResult";
const METHOD_NOTIFY_GAME_TERMINATE: &str = ".lq.NotifyGameTerminate";
/// Reconnect replay: both responses carry a `GameRestore { actions[] }` of the
/// current kyoku. See `handle_game_restore`.
const METHOD_SYNC_GAME: &str = ".lq.FastTest.syncGame";
/// The two uplink calls that mean "the client accepted an input": every
/// discard, call, win and pass goes out as one of them. Watched so autoplay
/// can tell a click that registered from one the UI swallowed.
const METHOD_INPUT_OPERATION: &str = ".lq.FastTest.inputOperation";
const METHOD_INPUT_CHI_PENG_GANG: &str = ".lq.FastTest.inputChiPengGang";
#[cfg(test)]
const METHOD_LOG_REPORT: &str = ".lq.Lobby.logReport";
/// `timeuse` the client stamps on an action it took by itself rather than
/// on one the player made — a decision window that ran out, or an auto
/// setting. Observed as exactly this value on both input methods.
const TIMEUSE_CLIENT_AUTO: u64 = 1_000_000;
const METHOD_ENTER_GAME: &str = ".lq.FastTest.enterGame";

/// Messages whose content may go into the shareable logs. Check a message
/// carries no credentials before adding it: `ReqAuthGame` has `token`, so only
/// the `authGame` response is here.
fn is_shareable(kind: &MessageType, method: &str) -> bool {
    matches!(
        (kind, method),
        (MessageType::Response, METHOD_AUTH_GAME)
            | (
                MessageType::Request | MessageType::Response,
                METHOD_SYNC_GAME
                    | METHOD_ENTER_GAME
                    | METHOD_INPUT_OPERATION
                    | METHOD_INPUT_CHI_PENG_GANG
            )
            | (
                MessageType::Notify,
                METHOD_ACTION_PROTOTYPE
                    | METHOD_NOTIFY_GAME_END_RESULT
                    | METHOD_NOTIFY_GAME_TERMINATE
            )
    )
}

const ACTION_NEW_ROUND: &str = "ActionNewRound";
const ACTION_DEAL_TILE: &str = "ActionDealTile";
const ACTION_DISCARD_TILE: &str = "ActionDiscardTile";
const ACTION_CHI_PENG_GANG: &str = "ActionChiPengGang";
const ACTION_AN_GANG_ADD_GANG: &str = "ActionAnGangAddGang";
const ACTION_HULE: &str = "ActionHule";
const ACTION_NO_TILE: &str = "ActionNoTile";
const ACTION_LIU_JU: &str = "ActionLiuJu";
const ACTION_BA_BEI: &str = "ActionBaBei";

const TEHAI_SIZE: usize = 13;
const TSUMO_TEHAI_SIZE: usize = 14;
const UNKNOWN_TILE: &str = "?";

/// Dora-flip scheduling for kan declarations. Mjai distinguishes ankan
/// (即乗り — dora flips *before* the rinshan tsumo) from kakan/daiminkan
/// (後乗り — dora flips *after* the rinshan tsumo, just before the next
/// dahai).
///
/// On the wire the live server matches this split: an ankan's new marker
/// arrives with the rinshan `ActionDealTile.doras`, while a kakan /
/// daiminkan marker is withheld until the kan declarer commits a tile —
/// it rides the grown `doras` array of that `ActionDiscardTile` (or
/// `ActionBaBei` in 3p). This state only schedules markers that arrive
/// *early* (i.e. already present on the rinshan deal, which older
/// captures suggested for open kans): `PendingAfterRinshan` holds them
/// back so they still flip just before the commit event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DoraTiming {
    /// Ankan just declared. The next `ActionDealTile` carries the new dora
    /// marker — emit `dora` *before* the rinshan `tsumo`.
    PendingBeforeRinshan,
    /// Kakan or daiminkan just declared. The next `ActionDealTile` still
    /// emits `tsumo` first; any marker it already carries is held back and
    /// flipped just before the next `dahai`.
    PendingAfterRinshan,
}

/// Per-flow Majsoul state. Holds the liqi parser and the game state mirror
/// needed to emit mjai events.
///
/// `account_id` is captured from the outbound `authGame` request; `seat` is
/// resolved on the matching response by indexing into `seat_list`. Once the
/// seat is known the bridge emits `start_game` with `id = seat` so downstream
/// bots know which seat is theirs.
///
/// `session`, when supplied, lets the bridge rotate a fresh
/// `<session>/majsoul/majsoul_<ts>.mjai.jsonl` file every time a new
/// `start_game` event is emitted. Each subsequent emitted `MjaiEvent` is
/// appended as one JSON line to that file.
pub struct MajsoulBridge {
    parser: LiqiParser,
    flow_log: Option<Arc<FlowLogger>>,
    session: Option<Arc<Session>>,
    mjai_log: Option<Arc<FlowLogger>>,
    account_id: Option<u64>,
    game_id: Option<u64>,
    /// Raw `ReqAuthGame.game_uuid` — the paifu identifier, persisted into
    /// history's `MatchInfo` so the frontend can link to the replay.
    /// `game_id` above stays the FNV hash used for reconnect detection.
    game_uuid: Option<String>,
    seat: Option<Actor>,
    /// Mjai-mapped dora indicators seen so far this kyoku. Compared
    /// against the `doras` array that any action payload may carry
    /// (`ActionDealTile`, `ActionDiscardTile`, `ActionAnGangAddGang`,
    /// `ActionBaBei`) to detect newly revealed markers.
    doras: Vec<String>,
    /// Pending kan-dora timing, set by meld actions and consumed by
    /// `build_tsumo` / `build_dahai`.
    dora_timing: Option<DoraTiming>,
    /// Mjai-mapped dora markers held for emission immediately before the
    /// next commit event — `dahai`, or `kita` in 3p (kakan / daiminkan
    /// flow).
    deferred_doras: Vec<String>,
    /// Seat of the actor whose most recent action *revealed* a tile that
    /// another seat could ron — i.e. the legitimate `target` for a hora.
    /// Updated by:
    ///
    /// - `ActionDiscardTile` — normal ron.
    /// - `ActionAnGangAddGang(kakan)` — 搶槓 (chankan).
    /// - `ActionAnGangAddGang(ankan)` — 国士無双 robbing an ankan
    ///   (Majsoul-specific rule; only valid for kokushi musou).
    /// - `ActionBaBei` (3p) — 胡拔北; will be wired when 3p support lands.
    ///
    /// `HuleInfo` doesn't carry the target seat itself, so without this
    /// tracking a ron on a kan / babei would attribute the win to the
    /// wrong player. Reset at every `start_kyoku`.
    last_revealed_tile_actor: Option<Actor>,
    /// Exact 3-tile sets (`[pai, consumed0, consumed1]`) recorded when any seat
    /// calls `ActionChiPengGang(pon)` in the current kyoku. Consumed on a later
    /// `ActionAnGangAddGang(kakan)` so `MjaiEvent::Kakan.consumed` reflects the
    /// actual red-five composition (including 0-aka / 2-aka custom rooms) rather
    /// than guessing from the newly added 4th tile alone.
    pon_melds: [Vec<[String; 3]>; 4],
    /// Seat that just declared riichi via `ActionDiscardTile.is_liqi`.
    /// Drained as a `reach_accepted` event prepended to the *next* action
    /// (per mjai state machine: declaration tile must pass through before
    /// the seat is debited 1000 points). Cleared without emission if the
    /// next action is `ActionHule` — a ron on the declaration tile voids
    /// the riichi.
    pending_reach_accepted: Option<Actor>,
    /// 3 (sanma) or 4 (yonma). Resolved from `seat_list.len()` on the
    /// `authGame` response. Defaults to 4 so per-flow code that runs before
    /// auth (none today, but be defensive) sees a sane value.
    num_players: u8,
    /// Shared slot for the server's per-decision-window time budget
    /// (`operation.time_fixed` / `time_add`, both ms). `None` when the
    /// autoplay context isn't wired (MITM path, tests).
    time_budget: Option<SharedTimeBudget>,
    /// Counter of the client's own uplink input commands, shared with the
    /// autoplay manager for click verification (see `autoplay::verify`).
    /// `None` when the autoplay context isn't wired (MITM path, tests).
    input_watch: Option<crate::autoplay::verify::SharedInputWatch>,
}

impl MajsoulBridge {
    pub fn new(flow_log: Option<Arc<FlowLogger>>, session: Option<Arc<Session>>) -> Self {
        Self {
            parser: LiqiParser::new(),
            flow_log,
            session,
            mjai_log: None,
            account_id: None,
            game_id: None,
            game_uuid: None,
            seat: None,
            doras: Vec::new(),
            dora_timing: None,
            deferred_doras: Vec::new(),
            last_revealed_tile_actor: None,
            pon_melds: Default::default(),
            pending_reach_accepted: None,
            num_players: 4,
            time_budget: None,
            input_watch: None,
        }
    }

    /// Install the shared time-budget slot (builder-style; used by
    /// `bridge::for_platform`).
    pub fn with_time_budget(mut self, slot: Option<SharedTimeBudget>) -> Self {
        self.time_budget = slot;
        self
    }

    /// Install the shared input-command counter (builder-style; used by
    /// `bridge::for_platform`).
    pub fn with_input_watch(
        mut self,
        watch: Option<crate::autoplay::verify::SharedInputWatch>,
    ) -> Self {
        self.input_watch = watch;
        self
    }

    /// Open a fresh `majsoul_<ts>.mjai.jsonl` in the platform subdir and
    /// install it as the current mjai log. No-op when no session is wired.
    fn rotate_mjai_log(&mut self) {
        let Some(session) = &self.session else { return };
        let ts = Local::now().format("%Y%m%d-%H%M%S%.3f").to_string();
        let file_name = format!("majsoul_{ts}.mjai.jsonl");
        let label = format!("majsoul mjai {ts}");
        match session.flow_logger(Platform::Majsoul.subdir(), &file_name, label) {
            Ok(log) => {
                info!(
                    target: "akagi::bridge::majsoul",
                    "opened mjai log {file_name}"
                );
                self.mjai_log = Some(log);
            }
            Err(e) => {
                warn!(
                    target: "akagi::bridge::majsoul",
                    "failed to open mjai log {file_name}: {e:#}"
                );
                self.mjai_log = None;
            }
        }
    }

    /// Append every `MjaiEvent` in `events` as a JSON line to the current
    /// mjai log (if any).
    fn write_mjai(&self, events: &[MjaiEvent]) {
        let Some(log) = &self.mjai_log else { return };
        for ev in events {
            match serde_json::to_string(ev) {
                Ok(line) => log.writeln(&line),
                Err(e) => warn!(
                    target: "akagi::bridge::majsoul",
                    "failed to serialize MjaiEvent: {e:#}"
                ),
            }
        }
    }

    /// Translate `msg` into 0+ mjai events, mutating bridge state as needed.
    fn dispatch(&mut self, msg: &ParsedMessage) -> Vec<MjaiEvent> {
        match (&msg.msg_type, msg.method_name.as_ref()) {
            (MessageType::Request, METHOD_AUTH_GAME) => {
                self.account_id = msg.payload.get("account_id").and_then(JsonValue::as_u64);
                self.game_uuid = msg
                    .payload
                    .get("game_uuid")
                    .and_then(JsonValue::as_str)
                    .map(str::to_string);
                self.game_id = self.game_uuid.as_deref().map(stable_game_id);
                if self.account_id.is_none() {
                    warn!(
                        target: "akagi::bridge::majsoul",
                        "authGame request missing account_id"
                    );
                }
                Vec::new()
            }
            (MessageType::Response, METHOD_AUTH_GAME) => {
                // New game: whatever window the previous game left in the
                // budget slot is stale.
                self.store_budget(None);
                self.handle_auth_game_response(&msg.payload)
            }
            // The client only sends these once it has accepted an input,
            // so they are the proof an autoplay click landed. No mjai event
            // comes of them — the server's echo carries the game state.
            (MessageType::Request, METHOD_INPUT_OPERATION)
            | (MessageType::Request, METHOD_INPUT_CHI_PENG_GANG) => {
                if let Some(watch) = &self.input_watch {
                    if is_client_initiated(&msg.payload) {
                        watch.note_sent(input_kind(msg.method_name.as_ref(), &msg.payload));
                    }
                }
                Vec::new()
            }
            (MessageType::Notify, METHOD_ACTION_PROTOTYPE) => self.handle_action_prototype(msg),
            (MessageType::Response, METHOD_SYNC_GAME)
            | (MessageType::Response, METHOD_ENTER_GAME) => self.handle_game_restore(&msg.payload),
            (MessageType::Notify, METHOD_NOTIFY_GAME_END_RESULT) => {
                info!(
                    target: "akagi::bridge::majsoul",
                    "game ended: {}", msg.payload
                );
                self.store_budget(None);
                let (final_scores, final_ranks) =
                    parse_game_end_standings(&msg.payload, self.num_players)
                        .map(|(scores, ranks)| (Some(scores), Some(ranks)))
                        .unwrap_or((None, None));
                vec![MjaiEvent::confirmed_game(final_scores, final_ranks)]
            }
            (MessageType::Notify, METHOD_NOTIFY_GAME_TERMINATE) => {
                info!(
                    target: "akagi::bridge::majsoul",
                    "game terminated: {}", msg.payload
                );
                self.store_budget(None);
                vec![MjaiEvent::terminated_game()]
            }
            _ => Vec::new(),
        }
    }
}

/// `inputOperation` op types autoplay needs to tell apart. Anything else
/// (and every `inputChiPengGang`) counts as `Other` — presence is what
/// matters there, not identity. See `autoplay::verify::InputKind` for why
/// these two are singled out:
/// Riichi goes out as `inputOperation` with the reach op type; a plain
/// discard of the same tile is `type: 1`. Telling them apart is what lets
/// autoplay notice that a riichi declaration was lost while its discard
/// went through anyway.
const OP_TYPE_REACH: u64 = 7;
/// A plain discard. Distinguished because an own-turn window that expires
/// is answered by the client with a tsumogiri carrying a small, plausible
/// `timeuse` and no `auto_operation` flag — `is_client_initiated` cannot
/// filter it, so the discard kind lets the verifier refuse it as proof
/// that an action-button press landed.
const OP_TYPE_DISCARD: u64 = 1;

fn input_kind(method: &str, payload: &JsonValue) -> crate::autoplay::InputKind {
    if method != METHOD_INPUT_OPERATION {
        return crate::autoplay::InputKind::Other;
    }
    match payload.get("type").and_then(JsonValue::as_u64) {
        Some(OP_TYPE_REACH) => crate::autoplay::InputKind::Reach,
        Some(OP_TYPE_DISCARD) => crate::autoplay::InputKind::Discard,
        _ => crate::autoplay::InputKind::Other,
    }
}

/// Whether an input command was the player's own press rather than the
/// client acting for them (auto-discard setting, or a decision window
/// that ran out). The latter must not count as proof a click landed.
fn is_client_initiated(payload: &JsonValue) -> bool {
    if payload
        .get("auto_operation")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false)
    {
        return false;
    }
    payload
        .get("timeuse")
        .and_then(JsonValue::as_u64)
        .is_none_or(|t| t < TIMEUSE_CLIENT_AUTO)
}

impl Default for MajsoulBridge {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl Bridge for MajsoulBridge {
    /// Parse a raw Majsoul WS binary frame, log the decoded message to the
    /// flow log (if any), and emit any resulting mjai events.
    fn parse(&mut self, direction: Direction, content: &[u8]) -> ParseResult {
        use crate::schema::ParsedFrame;
        match self.parser.parse(content) {
            Ok(msg) => {
                let kind = match msg.msg_type {
                    MessageType::Notify => "NOTIFY",
                    MessageType::Request => "REQUEST",
                    MessageType::Response => "RESPONSE",
                };
                let id_str = msg
                    .msg_id
                    .map(|i| format!("#{i}"))
                    .unwrap_or_else(|| "-".into());
                let shareable = is_shareable(&msg.msg_type, &msg.method_name);
                info!(
                    target: "akagi::bridge::majsoul",
                    "{} {kind} {id_str} {} {}",
                    direction.as_str(),
                    msg.method_name,
                    crate::bridge::shown(shareable, &msg.payload)
                );
                if let Some(log) = &self.flow_log {
                    let payload = if shareable {
                        msg.payload.clone()
                    } else {
                        json!(crate::bridge::WITHHELD)
                    };
                    let line = json!({
                        "ts": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                        "dir": direction.as_str(),
                        "type": kind,
                        "msg_id": msg.msg_id,
                        "method": msg.method_name.as_ref(),
                        "payload": payload,
                    });
                    log.writeln(&line.to_string());
                }
                // Build the inspector-facing parsed view BEFORE dispatch
                // consumes the payload — `dispatch` only borrows `&msg`,
                // so we can clone the bits we want and still let it run.
                let parsed = Some(ParsedFrame {
                    method: msg.method_name.to_string(),
                    args: json!({
                        "kind": kind,
                        "msg_id": msg.msg_id,
                        "payload": msg.payload.clone(),
                    }),
                });
                let events = self.dispatch(&msg);
                // Rotate before writing so the StartGame event itself lands
                // in the freshly-opened file, not the previous game's file.
                if events
                    .iter()
                    .any(|e| matches!(e, MjaiEvent::StartGame { .. }))
                {
                    self.rotate_mjai_log();
                }
                self.write_mjai(&events);
                ParseResult {
                    events,
                    parsed,
                    shareable,
                }
            }
            Err(e) => {
                warn!(
                    target: "akagi::bridge::majsoul",
                    "{} liqi parse failed (len={}): {e:#}",
                    direction.as_str(),
                    content.len()
                );
                if let Some(log) = &self.flow_log {
                    let line = json!({
                        "ts": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                        "dir": direction.as_str(),
                        "type": "PARSE_ERROR",
                        "len": content.len(),
                        "error": format!("{e:#}"),
                    });
                    log.writeln(&line.to_string());
                }
                ParseResult::empty()
            }
        }
    }

    fn build(&mut self, _command: &MjaiEvent) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests;
