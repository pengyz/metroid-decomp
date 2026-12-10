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

#[cfg(test)]
mod tests {
    use super::*;

    /// 抽壳前后逐值等价指纹：FNV-1a 64 覆盖 mirror∈{false,true} × nt_plus1∈0..=255。
    /// 期望值由迁移前实现（`game-core/src/present_nes/render.rs` @79deed2e^ 的
    /// `nt_offset_with`）离线枚举算出——若两版任一差异，指纹必变。
    #[test]
    fn nt_offset_table_matches_pre_migration_fingerprint() {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for mirror in [false, true] {
            for x in 0u16..=255 {
                let off = nt_offset_with(x as u8, mirror) as u16;
                for b in off.to_le_bytes() {
                    h ^= b as u64;
                    h = h.wrapping_mul(0x0000_0100_0000_01b3);
                }
            }
        }
        assert_eq!(h, 0xa753_c6d2_d290_9b25, "nt_offset_with 表指纹改变");
        assert_eq!(nt_offset(2), 0x400);
        assert_eq!(nt_offset(3), 0);
    }
}
