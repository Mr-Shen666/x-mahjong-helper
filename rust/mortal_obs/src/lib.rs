#![allow(dead_code, clippy::all)]

pub mod algo;
pub mod array;
pub mod chi_type;
pub mod consts;
pub mod hand;
pub mod macros;
pub mod mjai;
pub mod rankings;
pub mod state;
pub mod tile;
pub mod vec_ops;

pub fn ensure_tables_init() {
    algo::shanten::ensure_init();
    algo::agari::ensure_init();
}
