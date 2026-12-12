//! Minimal hand-representation and shanten calculation used by `HelperSession`.

pub mod hand;
pub mod shanten;
pub mod snapshot_adapter;
pub mod tile;

pub use hand::{Counts34, Meld34, Meld34Kind, OpponentInfo, PlayerInfo34};
pub use shanten::{shanten, shanten_from_counts, Shanten};
pub use tile::{Tile34, TILE_COUNT};
