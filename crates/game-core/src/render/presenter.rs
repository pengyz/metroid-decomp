//! `Presenter` 端口（#382 迁移第①步，零行为变化）。
//!
//! 规格：`docs/design/nes-boundary-isolation.md` §2.2。本步只定义 trait 与一个
//! **包装现有渲染路径**的默认实现；调用方仍可直接调 `render::render_frame`，
//! shell 未改动，输出逐字节不变（见本文件单测）。
//!
//! 默认实现不持有逻辑状态，只把 `Snapshot` 当只读输入；渲染输入（`RenderState`、
//! 调色板、sprite 字节流）由调用方显式传入，避免在端口层新增全局读点。

use crate::render::snapshot::Snapshot;
use crate::render::{render_frame, FrameBuffer};
use crate::state::RenderState;

/// VBlank/精灵状态语义位（本步恒 false：来源是 PPU 状态寄存器的两位，
/// 本步尚未从渲染层接出；不得据此做逻辑决策）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoStatus {
    pub sprite_zero_hit: bool,
    pub sprite_overflow: bool,
}

/// 一次呈现的报告（零行为：只记录帧号与绘制项计数）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresentReport {
    pub frame_no: u64,
    pub drew_items: u32,
    pub status: VideoStatus,
}

/// 呈现端口：逻辑侧只依赖它，不依赖具体渲染实现。
pub trait Presenter {
    fn present(&mut self, snap: &Snapshot) -> PresentReport;
    fn video_status(&self) -> VideoStatus;
}

/// 只吃 `Snapshot` 的默认实现（#386）：渲染输入全部来自快照的 `RenderInputs`，
/// 不持有 `Manager`、不读 `mem.render`、不回读 OAM 影子。
pub struct SnapshotPresenter {
    /// 最近一次呈现的帧缓冲（与旧路径同型）。
    pub out: FrameBuffer,
    pub status: VideoStatus,
}

impl Default for SnapshotPresenter {
    fn default() -> Self {
        Self {
            out: FrameBuffer::new(),
            status: VideoStatus::default(),
        }
    }
}

impl Presenter for SnapshotPresenter {
    fn present(&mut self, snap: &Snapshot) -> PresentReport {
        let r = &snap.render;
        self.out = render_frame(&r.state, &r.bg_palette, &r.sprite_palette, &r.sprite_bytes);
        PresentReport {
            frame_no: snap.frame.frame_no,
            drew_items: snap.enemies.iter().filter(|e| e.active).count() as u32,
            status: self.status,
        }
    }

    fn video_status(&self) -> VideoStatus {
        self.status
    }
}

/// 默认实现：包装现有 `render_frame`（旧路径），不改变任何字节。
pub struct LegacyFramePresenter<'a> {
    /// 现有渲染面（`frame/render.rs` 的 `RenderState`）。
    pub render: &'a RenderState,
    /// 背景调色板（16 项语义色号）。
    pub bg_palette: &'a [u8; 16],
    /// 精灵调色板（16 项语义色号）。
    pub sprite_palette: &'a [u8; 16],
    /// 精灵字节流（调用方从现有 shadow 面导出；本端口不解释其结构）。
    pub sprite_bytes: &'a [u8],
    /// 最近一次呈现的帧缓冲（`FrameBuffer` 与旧路径同型）。
    pub out: FrameBuffer,
    pub status: VideoStatus,
}

impl<'a> LegacyFramePresenter<'a> {
    pub fn new(
        render: &'a RenderState,
        bg_palette: &'a [u8; 16],
        sprite_palette: &'a [u8; 16],
        sprite_bytes: &'a [u8],
    ) -> Self {
        Self {
            render,
            bg_palette,
            sprite_palette,
            sprite_bytes,
            out: FrameBuffer::new(),
            status: VideoStatus::default(),
        }
    }
}

impl Presenter for LegacyFramePresenter<'_> {
    fn present(&mut self, snap: &Snapshot) -> PresentReport {
        // 与旧路径完全相同的调用；本端口只记录快照帧号。
        self.out = render_frame(self.render, self.bg_palette, self.sprite_palette, self.sprite_bytes);
        PresentReport {
            frame_no: snap.frame.frame_no,
            drew_items: snap.enemies.iter().filter(|e| e.active).count() as u32,
            status: self.status,
        }
    }

    fn video_status(&self) -> VideoStatus {
        self.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::snapshot::{EnemyView, FrameClock, Snapshot};

    #[test]
    fn presenter_matches_legacy_render_bytes() {
        let render = RenderState::default();
        let bg = [0x0Fu8; 16];
        let fg = [0x0Fu8; 16];
        let sprites = [0u8; 256];
        let legacy = render_frame(&render, &bg, &fg, &sprites);
        let mut presenter = LegacyFramePresenter::new(&render, &bg, &fg, &sprites);
        let snap = Snapshot {
            frame: FrameClock {
                frame_no: 7,
                vblank_seq: 7,
                lag_skipped: false,
            },
            ..Snapshot::default()
        };
        let report = presenter.present(&snap);
        assert_eq!(presenter.out, legacy, "默认实现必须与旧渲染逐字节一致");
        assert_eq!(report.frame_no, 7);
        assert_eq!(report.drew_items, 0);
        assert_eq!(report.status, VideoStatus::default());
    }

    #[test]
    fn drew_items_counts_active_slots() {
        let render = RenderState::default();
        let bg = [0x0Fu8; 16];
        let fg = [0x0Fu8; 16];
        let sprites = [0u8; 256];
        let mut presenter = LegacyFramePresenter::new(&render, &bg, &fg, &sprites);
        let mut snap = Snapshot::default();
        snap.enemies[2] = EnemyView {
            slot: 2,
            active: true,
            ..EnemyView::default()
        };
        snap.enemies[5] = EnemyView {
            slot: 5,
            active: true,
            ..EnemyView::default()
        };
        let report = presenter.present(&snap);
        assert_eq!(report.drew_items, 2);
    }
}
