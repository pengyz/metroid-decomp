//! PPU 地址面的**纯函数**与调色板常量（无逻辑侧依赖，P1 乙批）。
//!
//! 地址分域语义锚：`write_data`（`$0000-$1FFF` CHR / `$2000-$2FFF` 名表 /
//! `$3F00-$3FFF` 调色板），见 `legacy-core/src/present_nes/ppu.rs` 的消费端与
//! asm `WriteScroll`/`VRAMStructWriteData` 的寄存器写序。

/// 调色板常量（值真源在 `game-data`；本层只 re-export，避免两侧各存一份）。
pub use game_data::render::render_data::NES_PALETTE;

/// PPU 地址分域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PpuAddrSpace {
    /// `$0000-$1FFF`：CHR / 图案表。
    Chr,
    /// `$2000-$2FFF`：名表（含镜像由调用方处理）。
    Nametable,
    /// `$3F00-$3FFF`：调色板。
    Palette,
    /// 其余（$3000-$3EFF 等）。
    Other,
}

/// 分域（纯）。
pub fn classify(addr: u16) -> PpuAddrSpace {
    match addr {
        0x0000..=0x1FFF => PpuAddrSpace::Chr,
        0x2000..=0x2FFF => PpuAddrSpace::Nametable,
        0x3F00..=0x3FFF => PpuAddrSpace::Palette,
        _ => PpuAddrSpace::Other,
    }
}

/// 调色板索引：`(addr-$3F00) & 0x1F`（16 色镜像）。
pub fn palette_index(addr: u16) -> Option<usize> {
    if classify(addr) == PpuAddrSpace::Palette {
        Some(((addr - 0x3F00) as usize) & 0x1F)
    } else {
        None
    }
}

/// $2006 双写合成（hi/lo flip-flop 的纯语义）。
pub fn ppuaddr_compose(prev: u16, byte: u8, is_hi: bool) -> u16 {
    if is_hi {
        (prev & 0x00FF) | ((byte as u16) << 8)
    } else {
        (prev & 0xFF00) | byte as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_and_indexes() {
        assert_eq!(classify(0x1FFF), PpuAddrSpace::Chr);
        assert_eq!(classify(0x2000), PpuAddrSpace::Nametable);
        assert_eq!(classify(0x3F05), PpuAddrSpace::Palette);
        assert_eq!(classify(0x3000), PpuAddrSpace::Other);
        assert_eq!(palette_index(0x3F12), Some(0x12));
        assert_eq!(palette_index(0x2000), None);
        assert_eq!(ppuaddr_compose(0x1234, 0xAB, true), 0xAB34);
        assert_eq!(ppuaddr_compose(0x1234, 0xCD, false), 0x12CD);
    }
}

/// boot 初值面（Power-on RAM：NT0 段 0x400←0、CHR 0x2000←0）的**纯切片**实现。
///
/// 语义锚：`LoadGameData ; 07:CA72` 的 boot 初值面；消费端在
/// `legacy-core/src/present_nes/ppu.rs::fill_render_state`（对 `RenderState` 的
/// 两段缓冲原地清零）。逻辑侧类型 `RenderState` 留在 core，这里只收切片，
/// 保证本 crate 零逻辑依赖。
pub fn clear_boot_render_state(nametable: &mut [u8], chr: &mut [u8]) {
    nametable.iter_mut().take(0x400).for_each(|b| *b = 0);
    chr.iter_mut().take(0x2000).for_each(|b| *b = 0);
}

/// 游戏写径（填充 RenderState.nametable/CHR）——boot 初值面。
/// 纯清零语义复用 `clear_boot_render_state`；`room_id` 保留参数。
pub fn fill_render_state<V: crate::render::RenderView + ?Sized>(rs: &mut V, room_id: u8) {
    let _ = room_id;
    rs.clear_boot_state();
}
