use serde::{Deserialize, Serialize};

/// Supported web-playable platforms in Akagi Android.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    #[default]
    Majsoul,
    Tenhou,
}

impl Platform {
    pub fn subdir(self) -> &'static str {
        match self {
            Platform::Majsoul => "majsoul",
            Platform::Tenhou => "tenhou",
        }
    }

    pub fn from_str_id(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "tenhou" => Platform::Tenhou,
            _ => Platform::Majsoul,
        }
    }
}
