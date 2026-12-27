//! #194 整机观测：竖滚异名表跨屏可见性（合成状态，走真实逐帧管线）。
//!
//! 目的：把「改前/改后逐帧 `$030B onScreen` + OAM 槽」这一层证据补上——单测只证明判定
//! 函数分支，这里证明整帧 tick 后的状态字节与 OAM 页。
//!
//! 合成状态（ROM 契约下合法：`ScrollDir&2==0`、`y<ScrollY`、`hi≠PPUCTRL`）：
//! `ScrollDir=0`、`ScrollY=0xA0`、Samus y=0x90 (ScreenY=0xF0, 异名表 adj=0xE0)、
//! `SamusHi=1`、`PPUCTRL=0`。按 `07:DFF6 VertScrollCheck` 异名表 `radiusX+adj<0xF0`
//! ⇒ 4+0xE0=0xE4<0xF0 ⇒ 可见（`$030B=1`）。
use game_core::frame::FrameEngine;
use game_core::ram_map::{MAIN_ROUTINE, PPUCTRL_ZP, SAMUS_HI, SAMUS_X, SAMUS_Y, SCROLL_DIR, SCROLL_Y};

#[test]
fn engine_vertical_cross_screen_samus_visible() {
    let mut e = FrameEngine::new();
    // 与 shell auto_start 同形：9/18/60k 帧按 START，直到进 GameEngine。
    for f in 1..=900u64 {
        let mut bits = 0u8;
        if f == 9 || f == 18 || f % 60 == 0 {
            bits |= 0x10;
        }
        e.mem.joy1 = bits;
        e.tick_frame();
    }
    eprintln!(
        "[boot] routine={} room={:02X}",
        e.mem.read_ram(MAIN_ROUTINE),
        e.mem.read_ram(0x00EB)
    );
    let mut seen = Vec::new();
    for f in 901..=906u64 {
        e.mem.write_ram(SCROLL_DIR, 0);
        e.mem.write_ram(SCROLL_Y, 0xA0);
        e.mem.write_ram(SAMUS_Y, 0x90);
        e.mem.write_ram(SAMUS_HI, 1);
        e.mem.write_ram(PPUCTRL_ZP, 0);
        e.mem.write_ram(SAMUS_X, 0x80);
        e.mem.joy1 = 0;
        e.tick_frame();
        let on = e.mem.read_ram(0x030B);
        let y = e.mem.read_ram(SAMUS_Y);
        let sy = e.mem.read_ram(SCROLL_Y);
        let oam = e.mem.oam_shadow();
        let slot: Vec<(u8, u8, u8)> = (0..8).map(|k| (oam[k * 4], oam[k * 4 + 1], oam[k * 4 + 3])).collect();
        let live = oam.iter().filter(|b| **b != 0xFF).count();
        eprintln!(
            "[f{f}] routine={} onScreen={on} y={y:02X} scrollY={sy:02X} live_bytes={live} head={head:02X?}",
            e.mem.read_ram(MAIN_ROUTINE),
            head = &oam[0..16]
        );
        if f >= 903 {
            seen.push(on);
        }
    }
    assert!(
        seen.contains(&1),
        "竖滚异名表应判可见（$030B=1）；改前 X-only 实现恒判 0 ⇒ 红。seen={seen:?}"
    );
}
