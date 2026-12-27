//! GFX 加载族（#487：实现迁入 `game-present-nes::gfx_impl`；本文件只保留 re-export、
//! `Manager` 端口接线与核心侧测试）。
//!
//! 反向依赖清单见 `docs/findings/present-nes-batch3.md` §2。

pub use game_present_nes::gfx_id;
pub use game_present_nes::gfx_impl::*;

use crate::state::Manager;

game_present_nes::impl_gfx_mem!(Manager);

use crate::ram_map::{JUST_IN_BAILEY, PPUCTRL_ZP};
#[cfg(test)]

mod tests {
    use super::*;

    /// InitTitleGFX boot 面：末件 Solid_1FC0 描述子终态（$00=回切 CurrentBank=0/
    /// $01-$06=entry22[1..6]）+$FF 增量位清。
    #[test]
    fn init_title_gfx_boot_final_descriptor() {
        let mut m = Manager::default();
        init_title_gfx(&mut m);
        assert_eq!(m.read_ram(0x0000), 0); // 回切 CurrentBank=0
        assert_eq!(
            [
                m.read_ram(1),
                m.read_ram(2),
                m.read_ram(3),
                m.read_ram(4),
                m.read_ram(5),
                m.read_ram(6)
            ],
            [0x80, 0x99, 0xC0, 0x1F, 0x00, 0x00] // entry22 src/dest/**size 消耗归零**（B 案修）
        );
        assert_eq!(m.read_ram(PPUCTRL_ZP) & 0x04, 0); // 增量位清
    }

    /// #487 地址常量与 core ram_map 同步（两处定义一处校验，防漂移）。
    #[test]
    fn gfx_addr_consts_match_ram_map() {
        use crate::ram_map as r;
        assert_eq!(game_present_nes::gfx_impl::CURRENT_BANK, r::CURRENT_BANK);
        assert_eq!(game_present_nes::gfx_impl::JUST_IN_BAILEY, r::JUST_IN_BAILEY);
        assert_eq!(game_present_nes::gfx_impl::MMC1CTRL_ZP, r::MMC1CTRL_ZP);
        assert_eq!(game_present_nes::gfx_impl::PPUCTRL_ZP, r::PPUCTRL_ZP);
        assert_eq!(game_present_nes::gfx_impl::SWITCH_UPPER, r::SWITCH_UPPER);
    }

    /// GFXInfo 表 8 项钉死（**独立对 ROM**——prg[0x1C6E0+id*7] 提取值，`extract.rs` 的 gfx 提取
    /// --check 同源核）；防同源弱化（A7）：表值损坏必红。
    #[test]
    fn pin_gfx_info_table_rom_truth() {
        // (id, bank, src, dest, size)——ROM 提取自证（2026-10-23 实测原文）
        let truth: [(u8, u8, u16, u16, u16); 8] = [
            (0, 6, 0x8000, 0x0000, 0x09A0),
            (20, 6, 0x89A0, 0x0C00, 0x0100),
            (21, 6, 0x8BE0, 0x1400, 0x0500),
            (22, 6, 0x9980, 0x1FC0, 0x0040),
            (23, 6, 0xB4C0, 0x1000, 0x0400),
            (24, 6, 0xB4C0, 0x0A00, 0x00A0),
            (25, 6, 0x9980, 0x0FC0, 0x0040),
            (27, 6, 0x90E0, 0x0000, 0x07B0),
        ];
        for (id, bank, src, dest, size) in truth {
            let e = gfx_info(id);
            assert_eq!(e[0], bank, "id{id} bank");
            assert_eq!(u16::from_le_bytes([e[1], e[2]]), src, "id{id} src");
            assert_eq!(u16::from_le_bytes([e[3], e[4]]), dest, "id{id} dest");
            assert_eq!(u16::from_le_bytes([e[5], e[6]]), size, "id{id} size");
            assert_eq!(gfx_block(id).len() as u16, size, "id{id} 烘焙块长==描述子 size");
        }
    }

    /// CopyGFXBlock CHR 写面（task-13 首件）：load_gfx(TITLE) ⇒ chr[$1400..$1900]==烘焙块
    /// （全逐字节）+ 邻域不越界（$13FF/$1900 不动）+ $05/$06 消耗终态 0/0。
    #[test]
    fn copy_gfx_block_fills_chr_via_ppu() {
        let mut m = Manager::default();
        load_gfx(&mut m, 21); // TITLE（dest=$1400 size=$0500）
        let block = gfx_block(21);
        assert_eq!(&m.render.chr[0x1400..0x1400 + block.len()], block, "CHR 载面全逐字节");
        assert_eq!(m.render.chr[0x13FF], 0x00, "下界不越界");
        assert_eq!(m.render.chr[0x1400 + block.len()], 0x00, "上界不越界");
        assert_eq!((m.read_ram(0x0005), m.read_ram(0x0006)), (0, 0), "size 消耗终态");
    }

    /// InitTitleGFX 七件载面（boot 序 JustInBailey=0）：各块 dest 区全对 + 无重叠互污。
    #[test]
    fn init_title_gfx_loads_all_blocks() {
        let mut m = Manager::default();
        init_title_gfx(&mut m);
        for id in [21u8, 0, 20, 23, 24, 25, 22] {
            let e = gfx_info(id);
            let dest = u16::from_le_bytes([e[3], e[4]]) as usize;
            let block = gfx_block(id);
            assert_eq!(
                &m.render.chr[dest..dest + block.len()],
                block,
                "id{id} dest=${dest:04X} 载面"
            );
        }
    }
}
