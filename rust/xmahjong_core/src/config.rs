use serde::{Deserialize, Serialize};

/// Supported web-playable platform (fixed to Mahjong Soul CN).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    #[default]
    Majsoul,
}

impl Platform {
    pub fn subdir(self) -> &'static str {
        "majsoul"
    }

    pub fn from_str_id(_s: &str) -> Self {
        Platform::Majsoul
    }
}
