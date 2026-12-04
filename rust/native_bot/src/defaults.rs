//! Bundled default model weights + a convenience engine constructor.
//!
//! The trained `.safetensors` are embedded directly into the binary so the
//! built-in bot needs no external files at runtime.

use crate::engine::Engine;

/// 4-player weights (fallback engine when Mortal ONNX is unavailable).
pub const WEIGHTS_4P: &[u8] = include_bytes!("../weights/akagi4p.safetensors");

/// Build a 4-player [`Engine`] seated at `seat`, using the bundled default weights.
pub fn engine(num_players: u8, seat: u8) -> anyhow::Result<Engine> {
    anyhow::ensure!(num_players == 4, "only 4-player mahjong is supported");
    Engine::new(WEIGHTS_4P.to_vec(), 4, seat)
}
