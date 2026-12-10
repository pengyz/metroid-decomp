//! NES 渲染纯函数（第一批抽壳）：零 game-core 依赖的名表偏移与帧缓冲别名。
//!
//! 出自 `crates/game-core/src/present_nes/render.rs`（#493），行为逐字节不变；
//! game-core 该文件改为 re-export。

pub fn nt_offset(nt_plus1: u8) -> usize {
    nt_offset_with(nt_plus1, false)
}

/// 名表逻辑页→物理 2KB 内偏移（`MirrorCntrl($FA)` bit3 决定排布，A 级锚
/// `constants_ram.asm:811-813` + `prg7_engine.asm:1250-1290 SetPPUMirror`）。
///
/// - `mirror=false`（bit3 清 = asm 注释的 "vertical mirroring"，横滚房）：
///   NT0→A、NT1→B、NT2→A、NT3→B（`$2000≡$2800`）——本仓既有行为。
/// - `mirror=true`（bit3 置 = "horizontal mirroring"，竖滚房）：
///   NT0→A、NT1→A、NT2→B、NT3→B（`$2000≡$2400`）——emu 实测
///   `a1_r00` 的 ppu.hex 四页 `p0==p1`、`p2==p3` 即此排布。
pub fn nt_offset_with(nt_plus1: u8, mirror: bool) -> usize {
    let nt = nt_plus1.wrapping_sub(1) as usize;
    if mirror {
        ((nt >> 1) & 1) * 0x400
    } else {
        (nt & 1) * 0x400
    }
}


/// 帧缓冲：256×240×RGB（与旧路径同型）。
pub type FrameBuffer = Vec<u8>;
