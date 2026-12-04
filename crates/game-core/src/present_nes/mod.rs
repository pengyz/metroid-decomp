//! NES 呈现层（present-nes）：渲染、OAM 写序、PPU/VRAM 的**唯一实现**。
//!
//! 迁移证据见 docs/design/nes-boundary-isolation.md §2（P1）。逻辑侧只经 `render::Snapshot`
//! 与 `render::Presenter` 消费；本模块不依赖逻辑侧任何可变入口（OAM 只写 `OamShadow`）。
pub mod enemy_sprite;
pub mod gfx;
pub mod oam;
pub mod oam_shadow;
pub mod ppu;
pub mod render;
pub mod vram;
