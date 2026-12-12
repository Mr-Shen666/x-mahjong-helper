//! Ownership of the model event queue and the current decision.
use super::{
    wire::{annotate_call_options, WireOp},
    BotCandidateUi,
};
use crate::schema::MjaiEvent;

#[derive(Default)]
pub(super) struct PrismState {
    pub ready: bool,
    pub candidates: Vec<BotCandidateUi>,
    pub forced: bool,
    pub sequence: u64,
    events: Vec<MjaiEvent>,
}

impl PrismState {
    fn clear_decision(&mut self) {
        self.candidates.clear();
        self.forced = false;
    }

    pub fn set_ready(&mut self, ready: bool) {
        self.ready = ready;
        if !ready {
            self.events.clear();
            self.clear_decision();
        }
    }

    pub fn observe(&mut self, event: &MjaiEvent) {
        if matches!(
            event,
            MjaiEvent::StartGame { .. } | MjaiEvent::StartKyoku { .. }
        ) {
            self.events.clear();
        }
        self.events.push(event.clone());
        if !matches!(
            event,
            MjaiEvent::Dora { .. } | MjaiEvent::ReachAccepted { .. } | MjaiEvent::None
        ) {
            self.clear_decision();
        }
    }

    pub fn take_events(&mut self, seat: Option<u8>) -> String {
        if self.events.is_empty() {
            return String::new();
        }
        serde_json::json!({"seat": seat, "events": std::mem::take(&mut self.events)}).to_string()
    }

    pub fn submit(&mut self, json: &str, forced: bool, ops: &[WireOp]) {
        if !self.ready {
            return;
        }
        let Ok(mut candidates) = serde_json::from_str::<Vec<BotCandidateUi>>(json) else {
            return;
        };
        annotate_call_options(ops, &mut candidates);
        self.forced = forced && !candidates.is_empty();
        if !candidates.is_empty() {
            self.sequence = self.sequence.wrapping_add(1);
        }
        self.candidates = candidates;
    }
}
