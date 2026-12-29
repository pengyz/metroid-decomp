//! 应用层 UI 叠加与活动状态（P0-5/P0-6 扩展缝）。
//!
//! 本模块只做「可见帧上的叠加绘制」与只读活动状态；不改变 sim tick，
//! 不触碰 NES 默认渲染路径（默认关闭，由启动参数显式开启）。

use game_domain::MapProjection;
use game_domain::MAP_GRID;
use game_platform::PadState;

/// 活动状态（P0-6：探索/暂停/房间过渡）。
///
/// 暂停由 `Sim` 的 NES `PauseMode` 驱动；房间过渡由 sim 的载房冻结窗/门滚动状态
/// 派生；UI 层只镜像这些只读状态用于绘制/输入路由，不额外冻结或推进模拟 tick。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Activity {
    /// 正常探索。
    #[default]
    Explore,
    /// 暂停界面（Start 触发的 PauseMode；未打开大地图）。
    Paused,
    /// 暂停界面的大地图（暂停中按 M 键切换；输入路由屏蔽 START 退出）。
    Map,
    /// 房间/门过渡（载房冻结窗或门滚动进行中）。
    DoorTransition,
}

impl Activity {
    /// 由 `Sim::paused()` 镜像活动状态。
    #[must_use]
    pub fn from_paused(paused: bool) -> Self {
        if paused {
            Self::Paused
        } else {
            Self::Explore
        }
    }

    /// 由暂停标志、房间过渡标志与暂停大地图开关派生活动状态（过渡优先于暂停）。
    #[must_use]
    pub fn observe(paused: bool, in_room_transition: bool, map_open: bool) -> Self {
        if in_room_transition {
            Self::DoorTransition
        } else if paused && map_open {
            Self::Map
        } else if paused {
            Self::Paused
        } else {
            Self::Explore
        }
    }

    /// 是否处于暂停活动（含暂停大地图）。
    #[must_use]
    pub fn is_paused(self) -> bool {
        matches!(self, Self::Paused | Self::Map)
    }

    /// 是否处于暂停大地图活动。
    #[must_use]
    pub fn is_map(self) -> bool {
        matches!(self, Self::Map)
    }

    /// 是否处于房间/门过渡活动。
    #[must_use]
    pub fn is_transitioning(self) -> bool {
        matches!(self, Self::DoorTransition)
    }
}

/// 应用层输入路由：Map 状态下屏蔽 START，避免地图打开时直接退出暂停
/// （需先用 M 键关闭地图再按 START 恢复）；其余活动原样透传手柄位形。
#[must_use]
pub fn route_pad_input(activity: Activity, joy1: u8, joy2: u8) -> (u8, u8) {
    if activity.is_map() {
        (joy1 & !PadState::START, joy2)
    } else {
        (joy1, joy2)
    }
}

/// 地图叠加开关（默认关闭：不改变现有像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapOverlay {
    /// 启用实时小地图（HUD 角落）与暂停大地图。
    pub enabled: bool,
}

const EXPLORED_COLOR: [u8; 3] = [136, 136, 136];
const CURRENT_COLOR: [u8; 3] = [255, 224, 64];
const PAUSE_BACKDROP: [u8; 3] = [16, 16, 24];
const SAVED_FEEDBACK_COLOR: [u8; 3] = [64, 224, 96];
const LOADED_FEEDBACK_COLOR: [u8; 3] = [96, 160, 255];
const FAILED_FEEDBACK_COLOR: [u8; 3] = [255, 80, 80];
const FEEDBACK_BACKDROP: [u8; 3] = [16, 16, 24];

/// 存档/读档反馈类型（反馈以无文字像素块显示在左上角，持续 `FEEDBACK_FRAMES` 帧）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFeedbackKind {
    /// 保存成功（绿色）。
    Saved,
    /// 读取成功（蓝色）。
    Loaded,
    /// 保存/读取失败或无存档（红色）。
    Failed,
}

/// 短暂显示的存档/读档反馈；不进入 sim 状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveFeedback {
    /// 反馈类型。
    pub kind: SaveFeedbackKind,
    /// 剩余显示帧数。
    pub remaining_frames: u8,
}

impl SaveFeedback {
    /// 默认反馈帧数（约 0.5 秒 @60Hz）。
    pub const DEFAULT_FRAMES: u8 = 30;

    /// 保存成功反馈。
    #[must_use]
    pub fn saved() -> Self {
        Self {
            kind: SaveFeedbackKind::Saved,
            remaining_frames: Self::DEFAULT_FRAMES,
        }
    }

    /// 读取成功反馈。
    #[must_use]
    pub fn loaded() -> Self {
        Self {
            kind: SaveFeedbackKind::Loaded,
            remaining_frames: Self::DEFAULT_FRAMES,
        }
    }

    /// 失败反馈。
    #[must_use]
    pub fn failed() -> Self {
        Self {
            kind: SaveFeedbackKind::Failed,
            remaining_frames: Self::DEFAULT_FRAMES,
        }
    }

    /// 是否仍在显示。
    #[must_use]
    pub fn active(&self) -> bool {
        self.remaining_frames > 0
    }

    /// 消耗一帧。
    pub fn tick(&mut self) {
        self.remaining_frames = self.remaining_frames.saturating_sub(1);
    }

    fn color(&self) -> [u8; 3] {
        match self.kind {
            SaveFeedbackKind::Saved => SAVED_FEEDBACK_COLOR,
            SaveFeedbackKind::Loaded => LOADED_FEEDBACK_COLOR,
            SaveFeedbackKind::Failed => FAILED_FEEDBACK_COLOR,
        }
    }
}

/// RGB 帧上的叠加绘制错误（尺寸不匹配）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayError {
    /// 帧缓冲长度不是 `width*height*3`。
    BadFrameLength,
    /// 宽度或高度为 0。
    EmptyFrame,
}

impl std::fmt::Display for OverlayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadFrameLength => write!(f, "帧缓冲长度与宽高不匹配"),
            Self::EmptyFrame => write!(f, "帧宽高不能为 0"),
        }
    }
}

impl std::error::Error for OverlayError {}

fn check_frame(frame: &[u8], width: u16, height: u16) -> Result<(), OverlayError> {
    let w = usize::from(width);
    let h = usize::from(height);
    if w == 0 || h == 0 {
        return Err(OverlayError::EmptyFrame);
    }
    if frame.len() != w.saturating_mul(h).saturating_mul(3) {
        return Err(OverlayError::BadFrameLength);
    }
    Ok(())
}

fn plot(frame: &mut [u8], width: usize, height: usize, x: usize, y: usize, color: [u8; 3]) {
    if x >= width || y >= height {
        return;
    }
    let idx = (y * width + x) * 3;
    if idx + 3 <= frame.len() {
        frame[idx..idx + 3].copy_from_slice(&color);
    }
}

fn fill_rect(frame: &mut [u8], width: usize, height: usize, x: usize, y: usize, w: usize, h: usize, color: [u8; 3]) {
    for py in y..y.saturating_add(h).min(height) {
        for px in x..x.saturating_add(w).min(width) {
            plot(frame, width, height, px, py, color);
        }
    }
}

/// 在地图格绘制位置画一个地图格方块；返回是否成功画到任意像素。
fn draw_map_cell(
    frame: &mut [u8],
    width: usize,
    height: usize,
    projection: &MapProjection,
    cell_x: usize,
    cell_y: usize,
    origin_x: usize,
    origin_y: usize,
    cell_px: usize,
) -> usize {
    let grid = usize::from(MAP_GRID);
    let mut drawn = 0usize;
    for gy in 0..grid {
        for gx in 0..grid {
            let cell = game_domain::MapCell::new(gx as u16, gy as u16);
            if !projection.is_visible(cell) {
                continue;
            }
            let color = if projection.is_current(cell) {
                CURRENT_COLOR
            } else {
                EXPLORED_COLOR
            };
            let px = origin_x + gx * cell_px;
            let py = origin_y + gy * cell_px;
            // 至少要有一个像素落在帧内才计数。
            if px < width && py < height {
                fill_rect(frame, width, height, px, py, cell_px, cell_px, color);
                drawn += 1;
            }
        }
    }
    let _ = (cell_x, cell_y);
    drawn
}

/// 在可见帧上绘制实时小地图（HUD 角落；只画已探索/当前房间格）。
///
/// `origin_x/origin_y` 为地图 32×32 网格左上角在帧内的像素坐标，
/// `cell_px` 为每格边长（像素）。返回实际画出的格数。
pub fn draw_minimap(
    frame: &mut [u8],
    width: u16,
    height: u16,
    projection: &MapProjection,
    origin_x: u16,
    origin_y: u16,
    cell_px: u16,
) -> Result<usize, OverlayError> {
    check_frame(frame, width, height)?;
    let cell_px = usize::from(cell_px.max(1));
    Ok(draw_map_cell(
        frame,
        usize::from(width),
        usize::from(height),
        projection,
        0,
        0,
        usize::from(origin_x),
        usize::from(origin_y),
        cell_px,
    ))
}

/// 在可见帧上绘制暂停界面大地图（整屏居中 32×32 网格，二态灰/黑 + 当前房间高亮）。
///
/// 先铺深色底板覆盖当前画面，再画已探索格。返回画出的格数。
pub fn draw_pause_map(
    frame: &mut [u8],
    width: u16,
    height: u16,
    projection: &MapProjection,
) -> Result<usize, OverlayError> {
    check_frame(frame, width, height)?;
    let w = usize::from(width);
    let h = usize::from(height);
    for y in 0..h {
        for x in 0..w {
            plot(frame, w, h, x, y, PAUSE_BACKDROP);
        }
    }
    let margin = 16usize;
    let available = w.min(h).saturating_sub(margin);
    let cell_px = (available / usize::from(MAP_GRID)).max(1);
    let grid_px = cell_px * usize::from(MAP_GRID);
    let origin_x = (w.saturating_sub(grid_px)) / 2;
    let origin_y = (h.saturating_sub(grid_px)) / 2;
    Ok(draw_map_cell(
        frame, w, h, projection, 0, 0, origin_x, origin_y, cell_px,
    ))
}

/// 在可见帧左上角绘制存档/读档反馈块（12×12 底板 + 8×8 颜色块）。
pub fn draw_save_feedback(
    frame: &mut [u8],
    width: u16,
    height: u16,
    feedback: &SaveFeedback,
) -> Result<(), OverlayError> {
    check_frame(frame, width, height)?;
    let w = usize::from(width);
    let h = usize::from(height);
    fill_rect(frame, w, h, 4, 4, 12, 12, FEEDBACK_BACKDROP);
    fill_rect(frame, w, h, 6, 6, 8, 8, feedback.color());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::{project_area_map, AreaId, MapCell, RoomGraph, RoomKey, RoomMetadata};

    fn projection() -> MapProjection {
        let mut graph = RoomGraph::new();
        let area = AreaId::from_raw(0);
        let mut a = RoomMetadata::normal(RoomKey::new(area, 0));
        a.map = Some(MapCell::new(1, 1));
        let mut b = RoomMetadata::normal(RoomKey::new(area, 1));
        b.map = Some(MapCell::new(2, 1));
        graph.insert_room(a);
        graph.insert_room(b);
        project_area_map(&graph, area, &[RoomKey::new(area, 0)], Some(RoomKey::new(area, 1)))
    }

    fn pixel(frame: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
        let idx = (y * width + x) * 3;
        [frame[idx], frame[idx + 1], frame[idx + 2]]
    }

    #[test]
    fn activity_mirrors_pause_flag() {
        assert_eq!(Activity::from_paused(false), Activity::Explore);
        assert_eq!(Activity::from_paused(true), Activity::Paused);
        assert!(!Activity::Explore.is_paused());
        assert!(Activity::Paused.is_paused());
        assert_eq!(Activity::observe(false, false, false), Activity::Explore);
        assert_eq!(Activity::observe(true, false, false), Activity::Paused);
        assert_eq!(Activity::observe(true, false, true), Activity::Map);
        assert!(Activity::Map.is_map());
        assert!(Activity::Map.is_paused());
        assert_eq!(Activity::observe(false, true, true), Activity::DoorTransition);
        assert_eq!(Activity::observe(false, true, false), Activity::DoorTransition);
        assert_eq!(Activity::observe(true, true, true), Activity::DoorTransition);
        assert_eq!(
            route_pad_input(Activity::Map, PadState::START | PadState::RIGHT, PadState::SELECT),
            (PadState::RIGHT, PadState::SELECT)
        );
        assert_eq!(
            route_pad_input(Activity::Paused, PadState::START, 0),
            (PadState::START, 0)
        );
        assert_eq!(
            route_pad_input(Activity::Explore, PadState::START | PadState::A | PadState::LEFT, 3),
            (PadState::START | PadState::A | PadState::LEFT, 3)
        );
        assert!(Activity::DoorTransition.is_transitioning());
        assert!(!Activity::DoorTransition.is_paused());
    }

    #[test]
    fn save_feedback_draws_colored_block_and_counts_down() {
        let (w, h) = (32u16, 32u16);
        let mut frame = vec![0u8; 32 * 32 * 3];
        let mut feedback = SaveFeedback::saved();
        assert!(feedback.active());
        draw_save_feedback(&mut frame, w, h, &feedback).unwrap();
        assert_eq!(pixel(&frame, 32, 8, 8), SAVED_FEEDBACK_COLOR);
        assert_eq!(pixel(&frame, 32, 4, 4), FEEDBACK_BACKDROP);
        for _ in 0..SaveFeedback::DEFAULT_FRAMES {
            feedback.tick();
        }
        assert!(!feedback.active());
        let loaded = SaveFeedback::loaded();
        draw_save_feedback(&mut frame, w, h, &loaded).unwrap();
        assert_eq!(pixel(&frame, 32, 8, 8), LOADED_FEEDBACK_COLOR);
        let failed = SaveFeedback::failed();
        draw_save_feedback(&mut frame, w, h, &failed).unwrap();
        assert_eq!(pixel(&frame, 32, 8, 8), FAILED_FEEDBACK_COLOR);
        assert_eq!(
            draw_save_feedback(&mut vec![0u8; 4], 4, 4, &failed),
            Err(OverlayError::BadFrameLength)
        );
    }

    #[test]
    fn minimap_draws_explored_and_current_cells_only() {
        let (w, h) = (256u16, 224u16);
        let mut frame = vec![0u8; usize::from(w) * usize::from(h) * 3];
        let p = projection();
        // origin (0,0), 每格 1px：已探索 (1,1) 灰、当前 (2,1) 高亮、其他格不动。
        let drawn = draw_minimap(&mut frame, w, h, &p, 0, 0, 1).unwrap();
        assert_eq!(drawn, 2);
        assert_eq!(pixel(&frame, usize::from(w), 1, 1), EXPLORED_COLOR);
        assert_eq!(pixel(&frame, usize::from(w), 2, 1), CURRENT_COLOR);
        assert_eq!(pixel(&frame, usize::from(w), 0, 0), [0, 0, 0]);
    }

    #[test]
    fn minimap_clips_to_frame_bounds() {
        let (w, h) = (8u16, 8u16);
        let mut frame = vec![0u8; 8 * 8 * 3];
        let p = projection();
        // origin 很远：全部落在帧外 → 0 格被画出，且不 panic。
        let drawn = draw_minimap(&mut frame, w, h, &p, 100, 100, 4).unwrap();
        assert_eq!(drawn, 0);
        assert!(frame.iter().all(|&b| b == 0));
    }

    #[test]
    fn pause_map_paints_backdrop_and_centers_grid_with_current_highlight() {
        let (w, h) = (256u16, 224u16);
        let mut frame = vec![255u8; usize::from(w) * usize::from(h) * 3];
        let p = projection();
        let drawn = draw_pause_map(&mut frame, w, h, &p).unwrap();
        assert_eq!(drawn, 2);
        // 角落变成深色底板（不再保留原画面）。
        assert_eq!(pixel(&frame, usize::from(w), 0, 0), PAUSE_BACKDROP);
        // 计算居中网格位置：available=224-16=208，cell_px=6，grid=192，origin=(32,16)。
        let origin_x = 32usize;
        let origin_y = 16usize;
        assert_eq!(
            pixel(&frame, usize::from(w), origin_x + 6, origin_y + 6),
            EXPLORED_COLOR
        );
        assert_eq!(
            pixel(&frame, usize::from(w), origin_x + 12, origin_y + 6),
            CURRENT_COLOR
        );
        // 未探索格保持底板。
        assert_eq!(pixel(&frame, usize::from(w), origin_x, origin_y), PAUSE_BACKDROP);
    }

    #[test]
    fn minimap_rejects_bad_frame_geometry() {
        let p = projection();
        let mut bad = vec![0u8; 10];
        assert_eq!(
            draw_minimap(&mut bad, 4, 4, &p, 0, 0, 1),
            Err(OverlayError::BadFrameLength)
        );
        let mut empty = Vec::new();
        assert_eq!(
            draw_minimap(&mut empty, 0, 0, &p, 0, 0, 1),
            Err(OverlayError::EmptyFrame)
        );
    }
}
