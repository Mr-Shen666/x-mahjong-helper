pub mod budget;
pub mod tenhou_state;
pub mod verify;

pub use verify::InputKind;

pub mod majsoul {
    pub mod calibration {
        use serde_json::Value;
        use std::time::Instant;

        #[derive(Debug, Clone)]
        pub struct LogReportSample;

        impl LogReportSample {
            pub fn from_payload(
                _payload: &Value,
                _game_id: Option<String>,
                _now: Instant,
            ) -> Option<Self> {
                None
            }
        }
    }
}
