use crate::analysis::AnalysisResult;
use crate::schema::{MjaiEvent, Notification};
use tokio::sync::broadcast;

pub type MjaiBus = broadcast::Sender<MjaiEvent>;
pub type NotifyBus = broadcast::Sender<Notification>;
pub type AnalysisBus = broadcast::Sender<AnalysisResult>;

/// Event emitted after `GameTracker` has applied an `MjaiEvent`.
#[derive(Debug, Clone)]
pub struct TrackedEvent {
    pub event: MjaiEvent,
    pub can_act: Option<bool>,
}

pub fn mjai_bus() -> MjaiBus {
    broadcast::channel(256).0
}

pub fn post_tracker_bus() -> broadcast::Sender<TrackedEvent> {
    broadcast::channel(256).0
}

pub fn analysis_bus() -> AnalysisBus {
    broadcast::channel(64).0
}

pub fn notify_bus() -> NotifyBus {
    broadcast::channel(64).0
}
