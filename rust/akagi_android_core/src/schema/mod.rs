pub mod mjai;

pub use mjai::{GameEndReason, GameMeta, MjaiEvent};

pub mod history {
    pub use super::{MatchInfo, Platform};
}

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

/// Stand-in for content withheld from shareable logs.
pub const WITHHELD: &str = "<withheld>";

/// Bridge's structured view of a parsed frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedFrame {
    pub method: String,
    pub args: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Majsoul,
    Tenhou,
    RiichiCity,
    HoloMahjong,
    Mjai,
    Unknown,
}

#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "platform", rename_all = "snake_case")]
pub enum MatchInfo {
    Majsoul {
        #[serde(default)]
        game_uuid: Option<String>,
        #[serde(default)]
        mode_id: Option<u32>,
        #[serde(default)]
        room_id: Option<u32>,
        #[serde(default)]
        contest_uid: Option<u32>,
    },
    Tenhou {
        #[serde(default)]
        log_id: Option<String>,
        #[serde(default)]
        go_type: Option<u32>,
        #[serde(default)]
        lobby: Option<u32>,
    },
    RiichiCity {
        #[serde(default)]
        room_id: Option<String>,
        #[serde(default)]
        stage_type: Option<u32>,
        #[serde(default)]
        game_play: Option<u32>,
        #[serde(default)]
        classify_id: Option<String>,
    },
    HoloMahjong {
        #[serde(default)]
        room_id: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoraScoreInfo {
    pub points: u32,
    pub han: u32,
    pub fu: u32,
    pub yakuman: bool,
    pub win_tile: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotifyLevel {
    Info,
    Success,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    pub level: NotifyLevel,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default)]
    pub sticky: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Notification {
    pub fn info(title: impl Into<String>) -> Self {
        Self::new(NotifyLevel::Info, title)
    }
    pub fn success(title: impl Into<String>) -> Self {
        Self::new(NotifyLevel::Success, title)
    }
    pub fn warn(title: impl Into<String>) -> Self {
        Self::new(NotifyLevel::Warn, title)
    }
    pub fn error(title: impl Into<String>) -> Self {
        Self::new(NotifyLevel::Error, title)
    }
    fn new(level: NotifyLevel, title: impl Into<String>) -> Self {
        Self {
            level,
            title: title.into(),
            body: None,
            sticky: false,
            id: None,
        }
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    pub fn sticky(mut self) -> Self {
        self.sticky = true;
        self
    }
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
}
