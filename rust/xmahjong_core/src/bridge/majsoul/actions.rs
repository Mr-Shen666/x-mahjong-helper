//! Live action envelopes, decision windows and shared MJAI event ordering.

use super::{
    MajsoulBridge, ParsedMessage, ACTION_AN_GANG_ADD_GANG, ACTION_BA_BEI, ACTION_CHI_PENG_GANG,
    ACTION_DEAL_TILE, ACTION_DISCARD_TILE, ACTION_HULE, ACTION_LIU_JU, ACTION_NEW_ROUND,
    ACTION_NO_TILE,
};
use crate::{
    autoplay::budget::{BudgetSource, TimeBudget},
    schema::MjaiEvent,
};
use serde_json::Value as JsonValue;
use std::time::Instant;
use tracing::warn;

impl MajsoulBridge {
    pub(super) fn handle_action_prototype(&mut self, msg: &ParsedMessage) -> Vec<MjaiEvent> {
        let action_name = msg.payload.get("name").and_then(JsonValue::as_str);
        let action_data = msg.payload.get("data");
        let (Some(action_name), Some(action_data)) = (action_name, action_data) else {
            warn!(
                target: "akagi::bridge::majsoul",
                "ActionPrototype payload missing name/data: {}", msg.payload
            );
            return Vec::new();
        };

        self.publish_action_budget(self.extract_budget(action_name, action_data));
        self.apply_action(action_name, action_data)
    }

    pub(super) fn apply_action(
        &mut self,
        action_name: &str,
        action_data: &JsonValue,
    ) -> Vec<MjaiEvent> {
        let pending_reach = match action_name {
            // Ron on the declaration tile voids riichi.
            ACTION_HULE => {
                self.pending_reach_accepted = None;
                None
            }
            // An unexpected consecutive discard leaves the queue untouched.
            ACTION_DISCARD_TILE => None,
            _ => self.pending_reach_accepted.take(),
        };

        let result = match action_name {
            ACTION_NEW_ROUND => self.build_start_kyoku(action_data),
            ACTION_DEAL_TILE => self.build_tsumo(action_data),
            ACTION_DISCARD_TILE => self.build_dahai(action_data),
            ACTION_CHI_PENG_GANG => self.build_chi_peng_gang(action_data),
            ACTION_AN_GANG_ADD_GANG => self.build_an_gang_add_gang(action_data),
            ACTION_NO_TILE => self.build_no_tile(action_data),
            ACTION_LIU_JU => self.build_liu_ju(action_data),
            ACTION_HULE => self.build_hule(action_data),
            ACTION_BA_BEI => self.build_kita(action_data),
            _ => return Vec::new(),
        };
        let events = match result {
            Ok(events) => events,
            Err(e) => {
                warn!(
                    target: "akagi::bridge::majsoul",
                    "{action_name} → mjai conversion failed: {e:#}"
                );
                Vec::new()
            }
        };

        match pending_reach {
            Some(actor) => {
                let mut combined = Vec::with_capacity(events.len() + 1);
                combined.push(MjaiEvent::ReachAccepted { actor });
                combined.extend(events);
                combined
            }
            None => events,
        }
    }

    /// Spectators and unseated reconnects share the playing flow's slot.
    /// Only game boundaries may reset it before a seat has been resolved.
    pub(super) fn publish_action_budget(&self, budget: Option<TimeBudget>) {
        if self.seat.is_some() {
            self.store_budget(budget);
        }
    }

    pub(super) fn store_budget(&self, budget: Option<TimeBudget>) {
        if let Some(slot) = &self.time_budget {
            if let Ok(mut guard) = slot.write() {
                *guard = budget;
            }
        }
    }

    /// Pull a `TimeBudget` out of `data.operation` if the operation list is
    /// addressed to our seat. `operation` is emitted as `null` for actions
    /// without one (`skip_default_fields(false)` serialization), hence the
    /// `as_object` guard. Wire unit is milliseconds.
    pub(super) fn extract_budget(&self, action_name: &str, data: &JsonValue) -> Option<TimeBudget> {
        self.time_budget.as_ref()?;
        let op = data.get("operation")?.as_object()?;
        let seat = op.get("seat").and_then(JsonValue::as_u64)?;
        if Some(seat) != self.seat.map(u64::from) {
            return None;
        }
        let source = match action_name {
            ACTION_NEW_ROUND => BudgetSource::NewRound,
            ACTION_DEAL_TILE => BudgetSource::DealTile,
            ACTION_DISCARD_TILE => BudgetSource::DiscardTile,
            ACTION_CHI_PENG_GANG => BudgetSource::ChiPengGang,
            // Chankan (ron on kakan / kokushi on ankan) and 3p 胡拔北
            // windows also carry an operation for our seat.
            ACTION_AN_GANG_ADD_GANG => BudgetSource::AnGangAddGang,
            ACTION_BA_BEI => BudgetSource::BaBei,
            _ => return None,
        };
        let fixed_ms = op.get("time_fixed").and_then(JsonValue::as_u64)?;
        // A zero base time means the semantics are unknown (possibly an
        // unlimited-thinking room). Treat as "no budget" rather than
        // producing a zero-width window that would floor every delay.
        if fixed_ms == 0 {
            return None;
        }
        let add_ms = op.get("time_add").and_then(JsonValue::as_u64).unwrap_or(0);
        Some(TimeBudget {
            fixed_ms: u32::try_from(fixed_ms).unwrap_or(u32::MAX),
            add_ms: u32::try_from(add_ms).unwrap_or(u32::MAX),
            opened_at: Instant::now(),
            source,
        })
    }
}
