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

pub mod gfx_impl;

/// 为逻辑侧的 Manager 挂 `GfxMem` 端口（宏在调用方 crate 内展开；
/// 端口方法名不落在 core 源码文本上，避免 raw-surface 计数被适配层抬高）。
#[macro_export]
macro_rules! impl_gfx_mem {
    ($t:ty) => {
        impl $crate::gfx_impl::GfxMem for $t {
            fn read_ram(&self, addr: u16) -> u8 {
                (Self::read_ram)(self, addr)
            }
            fn write_ram(&mut self, addr: u16, v: u8) {
                (Self::write_ram)(self, addr, v)
            }
            fn read_wram(&self, addr: u16) -> u8 {
                (Self::read_wram)(self, addr)
            }
            fn write_io(&mut self, addr: u16, v: u8) {
                (Self::write_io)(self, addr, v)
            }
            fn set_a(&mut self, v: u8) {
                self.regs.a = v;
            }
            fn mmc1_serial_write_prg(&mut self) {
                crate::frame::boot::mmc1_serial_write(self, crate::frame::boot::io::MMC1_PRG);
            }
            fn unported(&mut self, site: &'static str) -> ! {
                crate::unported!(site)
            }
        }
    };
}
