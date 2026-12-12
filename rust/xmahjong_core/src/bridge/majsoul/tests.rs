use super::*;

mod dora;
mod game;
mod input;
mod melds;
mod restore;
mod round_start;
mod settlement;
mod shareable;
mod turns;

fn req(method: &str, payload: JsonValue) -> ParsedMessage {
    ParsedMessage {
        msg_type: MessageType::Request,
        msg_id: Some(1),
        method_name: Arc::from(method),
        payload,
    }
}

fn resp(method: &str, payload: JsonValue) -> ParsedMessage {
    ParsedMessage {
        msg_type: MessageType::Response,
        msg_id: Some(1),
        method_name: Arc::from(method),
        payload,
    }
}

fn action_msg(name: &str, data: JsonValue) -> ParsedMessage {
    ParsedMessage {
        msg_type: MessageType::Notify,
        msg_id: None,
        method_name: Arc::from(METHOD_ACTION_PROTOTYPE),
        payload: json!({ "step": 1, "name": name, "data": data }),
    }
}

fn new_round_msg(data: JsonValue) -> ParsedMessage {
    action_msg(ACTION_NEW_ROUND, data)
}
