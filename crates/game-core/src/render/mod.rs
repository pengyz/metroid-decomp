//! 渲染门面：实现已迁 `crate::present_nes`（P1 迁移，行为零变）。
//!
//! - `Snapshot`/`Presenter` 留在逻辑侧；
//! - 渲染/OAM 写序/PPU/VRAM/GFX/敌人精灵实现都在 `present_nes/`，这里只做再导出，
//!   旧路径 `crate::render::*` 全部照旧可用。

pub mod presenter;
pub mod snapshot;

pub use crate::present_nes::render::*;
pub use crate::present_nes::{enemy_sprite, gfx, oam, oam_shadow, ppu, vram};

#[cfg(test)]
#[path = "test_presenter_snapshot.rs"]
mod test_presenter_snapshot;
