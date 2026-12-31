//! NES 呈现层的**无依赖**基座：OAM 页与其类型视图。
//!
//! 迁移依据 `docs/design/nes-boundary-isolation.md` §2（P1）：呈现层要能被方向门
//! 卡住，必须不依赖逻辑侧（`game-core`）。本 crate 只持纯值类型与页语义，
//! 与 Manager 的接线、`NesMapped` 投影、诊断入口留在 `legacy-core` 的适配文件。
pub mod gfx;
mod modern_frames;
pub mod oam_impl;
pub mod oam_shadow;
pub mod ppu;
pub mod present;
pub mod render;
pub mod scene;
pub mod title;

pub use scene::NesSceneProjection;
pub mod vram;

pub use gfx::gfx_id;

pub mod content_assets;
pub mod gfx_impl;

pub use content_assets::install_content_assets;

// （`impl_gfx_mem!`/`unported!` 宏已随 NES 完备性/旧逻辑退役删除；GFX 端口由渲染后端自身实现。）
