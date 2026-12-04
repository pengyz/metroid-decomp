//! OAM 影子页适配层：类型在 `game-present-nes`，`NesMapped` 投影与 `Manager`
//! 取页入口留在逻辑侧（内在方法只能在 `game-core` 定义）。
//!
//! 迁移依据 `docs/design/nes-boundary-isolation.md` §2（P1）：呈现层基座不依赖
//! 逻辑侧；本文件只做接线，证据（`SpriteRAM ; 06:0200` 为 256 B 页）见新 crate 文档。

pub use game_present_nes::oam_shadow::{OamEntry, OamShadow, OAM_BASE, OAM_LEN, OAM_SLOTS, OAM_STRIDE};

use crate::memmap::nesmap::{NesMapped, NesSpan, SpanKey};

impl NesMapped for OamShadow {
    const DISCRIMINATOR: Option<u16> = None;

    /// 一段 256 B `Owner`（`$0200-$02FF`）——asm 侧就是一整页 `SpriteRAM`。
    const SPANS: &'static [(NesSpan, SpanKey)] =
        &[(NesSpan::value(OAM_BASE, OAM_LEN as u16), SpanKey::Owner)];

    fn project(&self, out: &mut crate::memmap::storage::NesImage) {
        let base = (OAM_BASE & 0x7FF) as usize;
        out.ram[base..base + OAM_LEN].copy_from_slice(self.page());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Manager;

    /// 写径/读径都落 typed；字节面不持有 OAM 副本，投影同源；槽视图按 4 B 编址。
    #[test]
    fn oam_page_is_typed_and_projected() {
        let mut m = Manager::default();
        m.write_ram(0x0200, 0x2F);
        m.write_ram(0x0201, 0x18);
        m.write_ram(0x0202, 0x21);
        m.write_ram(0x0203, 0x40);
        assert_eq!(m.read_ram(0x0200), 0x2F);
        assert_eq!(m.read_ram(0x02FF), 0x00);
        assert_eq!(m.ram()[0x0200], 0, "字节面不持有 typed 字节");
        let e = m.oam_shadow_entry(0);
        assert_eq!((e.y, e.tile, e.attr, e.x), (0x2F, 0x18, 0x21, 0x40));
        let img = m.snapshot_nes();
        assert_eq!(&img.ram[0x200..0x204], &[0x2F, 0x18, 0x21, 0x40]);
        assert_eq!(img.ram[0x2FF], 0);
        assert_eq!(m.oam_shadow()[0], 0x2F);
    }

    /// `restore_mss` 回灌后整页 typed 与字节输入一致、storage 清零。
    #[test]
    fn oam_page_is_restored_and_cleared_from_mss() {
        let mut ram = vec![0u8; 0x800];
        ram[0x0200] = 0x12;
        ram[0x02FF] = 0xF0;
        let wram = vec![0u8; 0x2000];
        let m = Manager::restore_mss(&ram, &wram, crate::state::Registers::default());
        assert_eq!(m.oam_shadow()[0x00], 0x12);
        assert_eq!(m.oam_shadow()[0xFF], 0xF0);
        assert_eq!(m.ram()[0x0200], 0, "typed 格在 storage 清零");
        assert_eq!(m.ram()[0x02FF], 0);
    }

    /// 整页填充 = `ClearSpriteRam` 的 `$F0` 形态；槽编号跨 64 回绕。
    #[test]
    fn oam_page_clear_and_slot_wrap() {
        let mut o = OamShadow::default();
        o.clear(0xF0);
        assert!(o.page().iter().all(|&b| b == 0xF0));
        o.set_entry(0, OamEntry::from_bytes([1, 2, 3, 4]));
        assert_eq!(o.entry(0).to_bytes(), [1, 2, 3, 4]);
        assert_eq!(o.entry(OAM_SLOTS).to_bytes(), [1, 2, 3, 4], "槽号按 64 回绕");
    }
}

impl crate::state::Manager {
    /// OAM 整页（`$0200-$02FF`）typed 视图——渲染腿/对拍腿的唯一取页入口。
    pub fn oam_shadow(&self) -> &[u8; OAM_LEN] {
        self.oam.page()
    }

    /// 【#386】精灵页的 typed 取页入口（渲染输入装配用；本层为词表豁免层）。
    pub fn sprite_page_typed(&self) -> &[u8; OAM_LEN] {
        self.oam_shadow()
    }

    /// 单槽语义视图（调试/装配用；生产写径走 `write_ram`）。
    pub fn oam_shadow_entry(&self, slot: usize) -> OamEntry {
        self.oam.entry(slot)
    }
}
