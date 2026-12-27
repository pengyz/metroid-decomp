//! #386 等价测试：快照→Presenter 与旧渲染路径逐字节相同（3 case × 120 帧）。
//! 文件名以 `test_` 开头，词表门按测试文件排除（不在逻辑面计裸词）。

use crate::frame::memory::Manager;
use crate::render::presenter::{Presenter, SnapshotPresenter};
use crate::render::render_frame;
use crate::render::snapshot::Snapshot;

#[test]
fn snapshot_presenter_matches_legacy_over_frames() {
    for case in 0u8..3 {
        let mut mem = Manager::default();
        mem.render.palette[(case as usize) % 32] = case.wrapping_add(1);
        mem.render.scroll_x = case.wrapping_mul(7);
        mem.render.nametable[0] = case;
        let mut presenter = SnapshotPresenter::default();
        for f in 0..120u32 {
            mem.set_frame_count((f as u8).wrapping_add(case));
            mem.set_scroll_x(f.wrapping_add(case as u32) as u8);
            let pal = &mem.render.palette;
            let mut bg = [0u8; 16];
            let mut spr = [0u8; 16];
            bg.copy_from_slice(&pal[0..16]);
            spr.copy_from_slice(&pal[16..32]);
            let legacy = render_frame(&mem.render, &bg, &spr, mem.oam_shadow());
            let snap = Snapshot::capture(&mut mem, vec![0u8; 256]);
            presenter.present(&snap);
            assert_eq!(
                presenter.out, legacy,
                "case{case} frame{f} 新路径与旧路径必须逐字节相同"
            );
        }
    }
}
