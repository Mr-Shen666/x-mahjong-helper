pub mod majsoul;
pub mod tenhou;

pub use majsoul::MajsoulBridge;
pub use tenhou::TenhouBridge;

use crate::schema::{MjaiEvent, ParsedFrame};
pub use crate::schema::WITHHELD;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Up => "up",
            Direction::Down => "down",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ParseResult {
    pub events: Vec<MjaiEvent>,
    pub parsed: Option<ParsedFrame>,
    pub shareable: bool,
}

impl ParseResult {
    pub fn empty() -> Self {
        Self::default()
    }
    pub fn just_events(events: Vec<MjaiEvent>) -> Self {
        Self {
            events,
            ..Self::default()
        }
    }
}

pub fn shown(shareable: bool, content: &serde_json::Value) -> &dyn std::fmt::Display {
    if shareable {
        content
    } else {
        &WITHHELD
    }
}

pub trait Bridge: Send {
    fn parse(&mut self, direction: Direction, content: &[u8]) -> ParseResult;
    fn build(&mut self, command: &MjaiEvent) -> Option<Vec<u8>>;
}
