//! NES 呈现层的**无依赖**基座：OAM 页与其类型视图。
//!
//! 迁移依据 `docs/design/nes-boundary-isolation.md` §2（P1）：呈现层要能被方向门
//! 卡住，必须不依赖逻辑侧（`game-core`）。本 crate 只持纯值类型与页语义，
//! 与 Manager 的接线、`NesMapped` 投影、诊断入口留在 `game-core` 的适配文件。
pub mod gfx;
pub mod oam_shadow;
pub mod ppu;
pub mod vram;

pub use gfx::gfx_id;
