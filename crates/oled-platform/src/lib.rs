pub mod ambient;
pub mod ddc;
pub mod dimming;
pub mod display;
pub mod fps;
pub mod game;
pub mod hardware;
pub mod obs;
pub mod startup;
pub mod steam;
pub mod temperatures;
pub mod update;

use oled_core::{FpsSnapshot, GameContext, HardwareMetrics};
use obs::ObsSnapshot;

#[derive(Clone, Debug, Default)]
pub struct LiveSnapshot {
    pub metrics: HardwareMetrics,
    pub history: Vec<HardwareMetrics>,
    pub fps: FpsSnapshot,
    pub game: GameContext,
    pub obs: ObsSnapshot,
    /// Monotonic snapshot revision; bumped on every worker publish so the
    /// renderer can tell whether data changed without deep comparison.
    pub generation: u64,
}
