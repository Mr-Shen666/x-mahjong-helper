use super::*;
use crate::logger::FlowLogger;
use parser::encode_frame;
use tempfile::TempDir;

fn bridge_with_flow_log(tmp: &TempDir) -> MajsoulBridge {
    let log = FlowLogger::new(tmp.path(), "majsoul", "flow.log", "test").unwrap();
    MajsoulBridge::new(Some(Arc::new(log)), None)
}

fn flow_log(tmp: &TempDir) -> String {
    std::fs::read_to_string(tmp.path().join("majsoul/flow.log")).unwrap()
}

/// Regression: the authGame request carries the game-server token, and
/// its full payload used to go to the flow log and the inspector.
#[test]
fn auth_game_request_is_consumed_but_withheld() {
    let tmp = TempDir::new().unwrap();
    let mut b = bridge_with_flow_log(&tmp);
    let frame = encode_frame(
        MessageType::Request,
        7,
        METHOD_AUTH_GAME,
        "lq.ReqAuthGame",
        json!({ "account_id": 1001, "token": "fake-game-token", "game_uuid": "fake-uuid" }),
    );
    let r = b.parse(Direction::Up, &frame);
    assert!(!r.shareable);
    assert_eq!(b.account_id, Some(1001), "the bridge still reads it");
    let log = flow_log(&tmp);
    assert!(!log.contains("fake-game-token"), "flow log: {log}");
    assert!(log.contains(WITHHELD_JSON) && log.contains(METHOD_AUTH_GAME));
}

#[test]
fn lobby_login_is_withheld() {
    let tmp = TempDir::new().unwrap();
    let mut b = bridge_with_flow_log(&tmp);
    let frame = encode_frame(
        MessageType::Request,
        1,
        ".lq.Lobby.login",
        "lq.ReqLogin",
        json!({ "account": "fake@example.invalid", "password": "fake-password" }),
    );
    let r = b.parse(Direction::Up, &frame);
    assert!(!r.shareable);
    assert!(r.parsed.is_some(), "the full view still goes to sensitive/");
    let log = flow_log(&tmp);
    assert!(!log.contains("fake-password") && !log.contains("fake@example.invalid"));
}

#[test]
fn gameplay_messages_are_shareable() {
    let tmp = TempDir::new().unwrap();
    let mut b = bridge_with_flow_log(&tmp);
    let auth = encode_frame(
        MessageType::Request,
        7,
        METHOD_AUTH_GAME,
        "lq.ReqAuthGame",
        json!({ "account_id": 1001 }),
    );
    b.parse(Direction::Up, &auth);
    let resp = encode_frame(
        MessageType::Response,
        7,
        METHOD_AUTH_GAME,
        "lq.ResAuthGame",
        json!({ "seat_list": [1001, 1002, 1003, 1004] }),
    );
    assert!(b.parse(Direction::Down, &resp).shareable);
    let terminate = encode_frame(
        MessageType::Notify,
        0,
        METHOD_NOTIFY_GAME_TERMINATE,
        "lq.NotifyGameTerminate",
        json!({ "reason": "fake-reason" }),
    );
    assert!(b.parse(Direction::Down, &terminate).shareable);
    assert!(flow_log(&tmp).contains("fake-reason"));
}

#[test]
fn unparseable_frames_are_withheld() {
    let mut b = MajsoulBridge::new(None, None);
    assert!(!b.parse(Direction::Down, &[9, 9, 9]).shareable);
}

const WITHHELD_JSON: &str = "\"<withheld>\"";
