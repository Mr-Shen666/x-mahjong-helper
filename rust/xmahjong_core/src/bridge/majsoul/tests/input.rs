use super::*;

#[test]
fn log_reports_are_ignored_cleanly_on_android() {
    let mut bridge = MajsoulBridge::new(None, None);
    let payload = json!({
        "a": 1_000, "d": 1234, "m": 0, "t": 0, "g": 0, "x": 1, "y": 2, "z": 0,
        "e": 300, "f": 600, "uuid": "fake-game-uuid", "c": {"device_id": "fake"}, "v": 1
    });
    assert!(bridge.dispatch(&req(METHOD_LOG_REPORT, payload)).is_empty());
    assert!(bridge
        .dispatch(&resp(METHOD_LOG_REPORT, json!({})))
        .is_empty());
}

/// Autoplay tells a click that registered from one the UI swallowed by
/// watching for the client's own uplink command. Both input methods
/// must count, and only the uplink: a response coming back is not the
/// client accepting anything.
#[test]
fn input_commands_are_counted_for_click_verification() {
    let watch: crate::autoplay::verify::SharedInputWatch = Default::default();
    let mut bridge = MajsoulBridge::new(None, None).with_input_watch(Some(watch.clone()));
    let ticket = watch.ticket();

    let events = bridge.dispatch(&req(
        METHOD_INPUT_OPERATION,
        json!({ "type": 1, "tile": "1m" }),
    ));
    assert!(events.is_empty(), "an input command is not an mjai event");
    assert!(watch.sent_since(ticket), "a discard must count");

    let ticket = watch.ticket();
    bridge.dispatch(&req(METHOD_INPUT_CHI_PENG_GANG, json!({ "type": 1 })));
    assert!(watch.sent_since(ticket), "a call must count");

    // The server's acknowledgement is not the client sending an input.
    let ticket = watch.ticket();
    bridge.dispatch(&resp(METHOD_INPUT_OPERATION, json!({})));
    assert!(!watch.sent_since(ticket));
}

/// The client acts on its own when a decision window runs out, and
/// stamps that with `timeuse: 1000000`. Counting it would report a
/// retry as having registered at the exact moment the press
/// demonstrably failed — the one case the check exists to catch.
#[test]
fn the_clients_own_timeout_action_is_not_a_click() {
    let watch: crate::autoplay::verify::SharedInputWatch = Default::default();
    let mut bridge = MajsoulBridge::new(None, None).with_input_watch(Some(watch.clone()));

    let ticket = watch.ticket();
    bridge.dispatch(&req(
        METHOD_INPUT_CHI_PENG_GANG,
        json!({ "cancel_operation": true, "index": 0, "timeuse": 1_000_000, "type": 0 }),
    ));
    assert!(
        !watch.sent_since(ticket),
        "a timed-out window is not a press"
    );

    // The explicit auto flag, where the message carries one.
    bridge.dispatch(&req(
        METHOD_INPUT_OPERATION,
        json!({ "auto_operation": true, "timeuse": 3, "type": 1, "tile": "1m" }),
    ));
    assert!(!watch.sent_since(ticket), "an auto action is not a press");

    // A human-scale think time still counts.
    bridge.dispatch(&req(
        METHOD_INPUT_CHI_PENG_GANG,
        json!({ "cancel_operation": true, "index": 0, "timeuse": 2, "type": 0 }),
    ));
    assert!(watch.sent_since(ticket));
}

/// A riichi and a plain discard of the same tile are both
/// `inputOperation`; only the op type separates them. Autoplay needs
/// that separation because a riichi plan whose declaration press was
/// lost still sends the discard, and presence alone would read as
/// success.
#[test]
fn a_riichi_is_distinguished_from_a_plain_discard() {
    let watch: crate::autoplay::verify::SharedInputWatch = Default::default();
    let mut bridge = MajsoulBridge::new(None, None).with_input_watch(Some(watch.clone()));

    let ticket = watch.ticket();
    bridge.dispatch(&req(
        METHOD_INPUT_OPERATION,
        json!({ "type": 1, "tile": "4z", "moqie": false, "timeuse": 7 }),
    ));
    assert!(watch.sent_since(ticket), "the discard was sent");
    assert!(!watch.reach_since(ticket), "but it declared nothing");

    let ticket = watch.ticket();
    bridge.dispatch(&req(
        METHOD_INPUT_OPERATION,
        json!({ "type": 7, "tile": "4z", "moqie": false, "timeuse": 5 }),
    ));
    assert!(watch.reach_since(ticket), "type 7 is the declaration");

    // A call is not a riichi either, whatever its own type number.
    let ticket = watch.ticket();
    bridge.dispatch(&req(
        METHOD_INPUT_CHI_PENG_GANG,
        json!({ "type": 7, "index": 0, "timeuse": 2 }),
    ));
    assert!(watch.sent_since(ticket) && !watch.reach_since(ticket));
}

/// An own-turn window that runs out is answered by the client with a
/// tsumogiri stamped with a plausible `timeuse` and *no*
/// `auto_operation` flag — on the wire it is indistinguishable from a
/// pressed tile, so `is_client_initiated` rightly lets it through. It
/// must still not satisfy the button-press proof standard: a plan that
/// clicked only action buttons (e.g. an ankan) never presses a tile,
/// so a plain discard cannot mean its press landed.
#[test]
fn a_turn_timeout_tsumogiri_is_a_discard_not_a_button_press() {
    let watch: crate::autoplay::verify::SharedInputWatch = Default::default();
    let mut bridge = MajsoulBridge::new(None, None).with_input_watch(Some(watch.clone()));

    let ticket = watch.ticket();
    // The exact shape of the offending frame.
    bridge.dispatch(&req(
        METHOD_INPUT_OPERATION,
        json!({
            "auto_operation": false, "cancel_operation": false,
            "moqie": true, "tile": "4m", "timeuse": 5, "type": 1
        }),
    ));
    assert!(watch.sent_since(ticket), "it is a real input command");
    assert!(
        !watch.non_discard_since(ticket),
        "but a plain discard cannot prove an action-button press"
    );

    // A call — what a landed claim press actually produces — does.
    let ticket = watch.ticket();
    bridge.dispatch(&req(
        METHOD_INPUT_CHI_PENG_GANG,
        json!({ "type": 2, "index": 0, "timeuse": 3 }),
    ));
    assert!(watch.non_discard_since(ticket));
}

/// Without a watch attached (the state the bridge is in on the MITM
/// path) the same frames must still parse harmlessly.
#[test]
fn input_commands_are_harmless_without_a_watch() {
    let mut bridge = MajsoulBridge::new(None, None);
    let events = bridge.dispatch(&req(METHOD_INPUT_OPERATION, json!({ "type": 1 })));
    assert!(events.is_empty());
}
