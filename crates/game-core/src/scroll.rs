//! 滚屏、相机与房间切换语义（阶段 2 S2 Task 3）。
//!
//! 语义参照：`docs/spec/stage2-slice2-world-presentation.md` §4.2 R-SCROLL、旧核心
//! `world/camera/scroll.rs` 与 ROM `ScrollLeft/Right/Up/Down`、`CheckUpdateNameTable`、
//! `ToggleNameTable`、`GetRoomNum`。本模块只处理视口语义、列/行流计数与邻房切换请求；
//! 像素/名表/PPU 细节留在呈现与适配边界。
//!
//! 约定：`Viewport.scroll_x`/`scroll_y` 是视野像素偏移，`map_x`/`map_y` 是世界图格坐标；
//! 二者由本模块的滚动规则同步维护。到世界图边界或空房（`0xFF`）时回滚并不滚动。

use crate::map::world_room_number_in;
use crate::AreaId;

/// 横向左滚动触发阈值：玩家屏幕 x 小于该值（旧 `SamusScrX < 0x71`）。
pub const SCROLL_LEFT_TRIGGER: u8 = 113;
/// 横向右滚动触发阈值：玩家屏幕 x 达到该值（旧 `SamusScrX >= 0x8F`）。
pub const SCROLL_RIGHT_TRIGGER: u8 = 143;
/// 屏幕像素高度（旧 `SCRN_VY` 一屏高）。
pub const SCREEN_HEIGHT: u8 = 240;
/// 左侧有门时的像素滚动阻挡位（旧 `ScrollBlock` 左门位）。
pub const SCROLL_BLOCK_LEFT: u8 = 1;
/// 右侧有门时的像素滚动阻挡位（旧 `ScrollBlock` 右门位）。
pub const SCROLL_BLOCK_RIGHT: u8 = 2;

/// 滚屏运行态（除视口外的相机状态；语义化表示旧 `TempScrollDir`/名表页/流计数）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollRuntime {
    /// 已完成的列流方向（旧 `TempScrollDir`，防重流）。
    pub temp_direction: ScrollDirection,
    /// 当前显示页（语义化旧名表页选择；翻页时 0↔1）。
    pub display_page: u8,
    /// 已触发的列流次数（旧 `UpdateNameTable` 列写调用计数，供测试/诊断）。
    pub columns_streamed: u32,
    /// 已触发的行流次数（旧竖滚行写调用计数）。
    pub rows_streamed: u32,
    /// 到边界已加载但尚未由 `Sim` 切到房间内容的新房号（每 tick 至多一个）。
    pub pending_room: Option<u8>,
    /// 名表门挡字（旧 `$6C ScrollBlockOnNameTable3` / `$6D ScrollBlockOnNameTable0`），
    /// 按「名表页 ^ 1」索引：滚屏检查读 `scroll_blocks[(display_page & 1) ^ 1]`
    /// （旧 `GetRoomNum 07:E720` 的 `y = (PPUCTRL_ZP & 3 == 0) ? 1 : 0`），门出生在页
    /// `nt` 时置 `scroll_blocks[nt ^ 1]`（旧 `LoadDoor 07:EB8C`）。
    /// bit0=左侧门、bit1=右侧门；仅阻挡行走滚屏，不阻挡门过渡滚屏。
    pub scroll_blocks: [u8; 2],
}

impl ScrollRuntime {
    /// 以初始滚动方向创建：`temp_direction` 取当前房间滚动方向（旧 `EndOfRoom`
    /// 在初始载房后写 `TempScrollDir←ScrollDir`）。
    #[must_use]
    pub fn new(direction: ScrollDirection) -> Self {
        Self {
            temp_direction: direction,
            display_page: 0,
            columns_streamed: 0,
            rows_streamed: 0,
            pending_room: None,
            scroll_blocks: [0; 2],
        }
    }
}

impl Default for ScrollRuntime {
    fn default() -> Self {
        Self::new(ScrollDirection::Left)
    }
}

/// 滚屏状态：视口 + 运行态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollState {
    /// 所属区域（地图格房号查询按本区域网格；默认起始区）。
    pub area: AreaId,
    /// 当前视口语义。
    pub viewport: Viewport,
    /// 相机运行态。
    pub runtime: ScrollRuntime,
}

impl Default for ScrollState {
    fn default() -> Self {
        Self {
            area: AreaId::start(),
            viewport: Viewport::default(),
            runtime: ScrollRuntime::default(),
        }
    }
}

impl ScrollState {
    /// 设置两页名表门挡字（`[0]=名表页 0 的阻挡、[1]=名表页 1 的阻挡`）。
    pub fn set_scroll_blocks(&mut self, blocks: [u8; 2]) {
        self.runtime.scroll_blocks = blocks;
    }

    /// 取两页名表门挡字。
    #[must_use]
    pub fn scroll_blocks(&self) -> [u8; 2] {
        self.runtime.scroll_blocks
    }

    /// 当前显示页的门挡字（`GetRoomNum 07:E720` 的 `ScrollBlockOnNameTable3,y`，
    /// `y = (PPUCTRL_ZP ^ 1) & 1 = display_page ^ 1`）。
    #[must_use]
    fn active_scroll_blocks(&self) -> u8 {
        self.runtime.scroll_blocks[usize::from((self.runtime.display_page & 1) ^ 1)]
    }

    /// 左向像素滚动是否被门阻挡。
    #[must_use]
    pub fn left_blocked(&self) -> bool {
        self.active_scroll_blocks() & SCROLL_BLOCK_LEFT != 0
    }

    /// 右向像素滚动是否被门阻挡。
    #[must_use]
    pub fn right_blocked(&self) -> bool {
        self.active_scroll_blocks() & SCROLL_BLOCK_RIGHT != 0
    }

    /// 以给定视口创建滚屏状态（起始区）；初始 `temp_direction` 取视口方向。
    #[must_use]
    pub fn new(viewport: Viewport) -> Self {
        Self::new_in_area(AreaId::start(), viewport)
    }

    /// 以指定区域和视口创建滚屏状态。
    #[must_use]
    pub fn new_in_area(area: AreaId, viewport: Viewport) -> Self {
        Self {
            area,
            runtime: ScrollRuntime::new(viewport.direction),
            viewport,
        }
    }

    /// 由视口与既有运行态组合（起始区；历史签名）。
    #[must_use]
    pub fn from_parts(viewport: Viewport, runtime: ScrollRuntime) -> Self {
        Self::from_parts_in_area(AreaId::start(), viewport, runtime)
    }

    /// 由区域、视口与既有运行态组合（`Sim` 每 tick 同步用）。
    #[must_use]
    pub fn from_parts_in_area(area: AreaId, viewport: Viewport, runtime: ScrollRuntime) -> Self {
        Self {
            area,
            viewport,
            runtime,
        }
    }

    /// 取走本 tick 的邻房加载请求。
    pub fn take_pending_room(&mut self) -> Option<u8> {
        self.runtime.pending_room.take()
    }

    /// 玩家横向像素通过碰撞后调用（右）：`ScrX = (x & 255) - ScrollX ≥ 143` 时滚 1px。
    ///
    /// 与旧 `move_samus_right` 顺序一致：滚动在真正的 `x += 1` 之前发生；滚动成功/失败
    /// 都不影响玩家本像素的前进（失败只体现为 `ScrollX` 不变，ScrX 派生值自然 +1）。
    /// 返回 `true` 表示本次调用新触发了房间载入（`pending_room` 由无到有），
    /// 即旧 `ScrollRight` 内 `SetupRoom` 跨帧让当前像素的 `inc Samus.x` 延后。
    pub fn on_right_pixel(&mut self, position_x: i32) -> bool {
        let x = (position_x & 255) as u8;
        let scr_x = x.wrapping_sub(self.viewport.scroll_x as u8);
        if scr_x >= SCROLL_RIGHT_TRIGGER {
            let was_pending = self.runtime.pending_room.is_some();
            let _ = self.scroll_right();
            return !was_pending && self.runtime.pending_room.is_some();
        }
        false
    }

    /// 玩家横向像素通过碰撞后调用（左）：`ScrX < 113` 时滚 1px。
    /// 返回 `true` 含义同 [`Self::on_right_pixel`]。
    pub fn on_left_pixel(&mut self, position_x: i32) -> bool {
        let x = (position_x & 255) as u8;
        let scr_x = x.wrapping_sub(self.viewport.scroll_x as u8);
        if scr_x < SCROLL_LEFT_TRIGGER {
            let was_pending = self.runtime.pending_room.is_some();
            let _ = self.scroll_left();
            return !was_pending && self.runtime.pending_room.is_some();
        }
        false
    }

    /// 右滚 1px；返回是否成功（`true` 表示 ScrollX 前进 / 已进入新图格）。
    ///
    /// 语义对齐旧 `ScrollRight`：方向翻转为右（原为左且 ScrollX!=0 时 MapPosX+=1）；
    /// `ScrollX==0` 时查世界图右邻格，无房（`0xFF`/越界）则保持 MapPosX 并返回 `false`；
    /// 成功则写目标房号到 `pending_room`、`temp_direction=Right`；`ScrollX` 加 1，回绕 0
    /// 翻显示页；最后触发流检查。
    pub fn scroll_right(&mut self) -> bool {
        let dir = self.viewport.direction;
        if dir != ScrollDirection::Right {
            if dir != ScrollDirection::Left {
                return false; // 竖滚不能横滚
            }
            self.viewport.direction = ScrollDirection::Right;
            if self.viewport.scroll_x != 0 {
                self.viewport.map_x = self.viewport.map_x.wrapping_add(1);
            }
        }
        if self.viewport.scroll_x == 0 {
            if self.right_blocked() {
                return false;
            }
            let next_map_x = self.viewport.map_x.wrapping_add(1);
            let Some(room) = world_room_number_in(self.area.raw(), next_map_x, self.viewport.map_y) else {
                return false;
            };
            self.viewport.map_x = next_map_x;
            self.runtime.pending_room = Some(room);
            self.runtime.temp_direction = ScrollDirection::Right;
        }
        // NES 页语义：横向偏移在 0..=255 内回绕（255→0 时翻显示页）。
        let scroll_x = (self.viewport.scroll_x + 1) & u16::from(u8::MAX);
        self.viewport.scroll_x = scroll_x;
        if scroll_x == 0 {
            self.toggle_display_page();
        }
        self.check_update_name_table();
        true
    }

    /// 左滚 1px；语义对齐旧 `ScrollLeft`（边界成功时 MapPosX-=1、翻显示页、写 pending）。
    pub fn scroll_left(&mut self) -> bool {
        let dir = self.viewport.direction;
        if dir != ScrollDirection::Left {
            if dir != ScrollDirection::Right {
                return false; // 竖滚不能横滚
            }
            self.viewport.direction = ScrollDirection::Left;
            if self.viewport.scroll_x != 0 {
                self.viewport.map_x = self.viewport.map_x.wrapping_sub(1);
            }
        }
        if self.viewport.scroll_x == 0 {
            if self.left_blocked() {
                return false;
            }
            let next_map_x = self.viewport.map_x.wrapping_sub(1);
            let Some(room) = world_room_number_in(self.area.raw(), next_map_x, self.viewport.map_y) else {
                return false;
            };
            self.viewport.map_x = next_map_x;
            self.runtime.pending_room = Some(room);
            self.runtime.temp_direction = ScrollDirection::Left;
            self.toggle_display_page();
        }
        self.viewport.scroll_x = self.viewport.scroll_x.wrapping_sub(1) & u16::from(u8::MAX);
        self.check_update_name_table();
        true
    }

    /// 上滚 1px；语义对齐旧 `ScrollUp`（边界成功时 MapPosY-=1、翻显示页、ScrollY=239）。
    pub fn scroll_up(&mut self) -> bool {
        let dir = self.viewport.direction;
        if dir != ScrollDirection::Up {
            if dir != ScrollDirection::Down {
                return false; // 横滚不能竖滚
            }
            self.viewport.direction = ScrollDirection::Up;
            if self.viewport.scroll_y != 0 {
                self.viewport.map_y = self.viewport.map_y.wrapping_sub(1);
            }
        }
        if self.viewport.scroll_y == 0 {
            let next_map_y = self.viewport.map_y.wrapping_sub(1);
            let Some(room) = world_room_number_in(self.area.raw(), self.viewport.map_x, next_map_y) else {
                return false;
            };
            self.viewport.map_y = next_map_y;
            self.runtime.pending_room = Some(room);
            self.runtime.temp_direction = ScrollDirection::Up;
            self.toggle_display_page();
            self.viewport.scroll_y = u16::from(SCREEN_HEIGHT - 1);
        } else {
            self.viewport.scroll_y = self.viewport.scroll_y.wrapping_sub(1);
        }
        self.check_update_name_table();
        true
    }

    /// 下滚 1px；语义对齐旧 `ScrollDown`（边界成功时 MapPosY+=1 不翻页；239→0 时翻页）。
    pub fn scroll_down(&mut self) -> bool {
        let dir = self.viewport.direction;
        if dir != ScrollDirection::Down {
            if dir != ScrollDirection::Up {
                return false; // 横滚不能竖滚
            }
            self.viewport.direction = ScrollDirection::Down;
            if self.viewport.scroll_y != 0 {
                self.viewport.map_y = self.viewport.map_y.wrapping_add(1);
            }
        }
        if self.viewport.scroll_y == 0 {
            let next_map_y = self.viewport.map_y.wrapping_add(1);
            let Some(room) = world_room_number_in(self.area.raw(), self.viewport.map_x, next_map_y) else {
                return false;
            };
            self.viewport.map_y = next_map_y;
            self.runtime.pending_room = Some(room);
            self.runtime.temp_direction = ScrollDirection::Down;
        }
        // NES 页语义：纵向偏移在 0..=239 内回绕（239 下一像素为 0 并已翻显示页）。
        let mut scroll_y = self.viewport.scroll_y;
        if scroll_y == u16::from(SCREEN_HEIGHT - 1) {
            self.toggle_display_page();
            scroll_y = 255;
        }
        self.viewport.scroll_y = scroll_y.wrapping_add(1) & u16::from(u8::MAX);
        self.check_update_name_table();
        true
    }

    /// 翻显示页（旧 `ToggleNameTable`：`PPUCTRL ^= 3` 的名表页语义投影）。
    fn toggle_display_page(&mut self) {
        self.runtime.display_page ^= 1;
    }

    /// 检查是否在本帧触发列/行流（旧 `CheckUpdateNameTable` 的流门部分）。
    ///
    /// 语义：竖滚方向（Up/Down）阈值为 Down=0 / Up=7，横滚（Left/Right）为 Right=0 /
    /// Left=7；`ScrollX/Y & 7` 匹配阈值且 `direction == temp_direction` 才触发流。
    /// 房间加载尚未被 `Sim` 消费（`pending_room.is_some()`）时跳过本轮（对应旧载房任务
    /// 未竟时 `RoomNumber != 0xFF` 的早退）。
    pub fn check_update_name_table(&mut self) {
        if self.runtime.pending_room.is_some() {
            return;
        }
        let dir = self.viewport.direction;
        match dir {
            ScrollDirection::Up | ScrollDirection::Down => {
                let threshold: u8 = if dir == ScrollDirection::Down { 0 } else { 7 };
                if (self.viewport.scroll_y & 7) != u16::from(threshold) {
                    return;
                }
                if dir != self.runtime.temp_direction {
                    return;
                }
                self.runtime.rows_streamed = self.runtime.rows_streamed.saturating_add(1);
            }
            ScrollDirection::Left | ScrollDirection::Right => {
                let threshold: u8 = if dir == ScrollDirection::Right { 0 } else { 7 };
                if (self.viewport.scroll_x & 7) != u16::from(threshold) {
                    return;
                }
                if dir != self.runtime.temp_direction {
                    return;
                }
                self.runtime.columns_streamed = self.runtime.columns_streamed.saturating_add(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::world_room_number;

    fn require_assets() {
        assert!(
            game_data::assets::ensure_ready(),
            "测试前置失败：内容资源包未就绪（ensure_ready=false）"
        );
    }

    fn find_horizontal_pair(with_left: bool) -> (u8, u8) {
        require_assets();
        for map_y in 4..28u8 {
            for map_x in 1..31u8 {
                let current = world_room_number(map_x, map_y);
                if current.is_none() {
                    continue;
                }
                if world_room_number(map_x + 1, map_y).is_some()
                    && world_room_number(map_x - 1, map_y).is_some() == with_left
                {
                    return (map_x, map_y);
                }
            }
        }
        panic!("找不到满足条件的水平相邻房间格（with_left={with_left}）");
    }

    fn find_vertical_pair() -> (u8, u8) {
        require_assets();
        for map_y in 1..31u8 {
            for map_x in 4..28u8 {
                if world_room_number(map_x, map_y).is_some()
                    && world_room_number(map_x, map_y - 1).is_some()
                    && world_room_number(map_x, map_y + 1).is_some()
                {
                    return (map_x, map_y);
                }
            }
        }
        panic!("找不到上下都有房间的世界图格");
    }

    fn state_at(map_x: u8, map_y: u8, direction: ScrollDirection) -> ScrollState {
        ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 0,
            map_x,
            map_y,
            direction,
        })
    }

    #[test]
    fn right_scroll_boundary_enters_neighbor_room_and_advances_scroll() {
        let (map_x, map_y) = find_horizontal_pair(false);
        let next_room = world_room_number(map_x + 1, map_y).expect("右邻房必须存在");
        let mut state = state_at(map_x, map_y, ScrollDirection::Left);
        assert!(state.scroll_right(), "右邻房存在时右滚应成功");
        assert_eq!(state.viewport.direction, ScrollDirection::Right);
        assert_eq!(state.viewport.map_x, map_x + 1);
        assert_eq!(state.viewport.scroll_x, 1);
        assert_eq!(state.take_pending_room(), Some(next_room));
        assert_eq!(state.runtime.temp_direction, ScrollDirection::Right);
        assert_eq!(state.runtime.display_page, 0);
    }

    #[test]
    fn left_scroll_boundary_without_neighbor_rolls_back_map_and_scroll() {
        let (map_x, map_y) = find_horizontal_pair(true);
        let mut state = state_at(map_x, map_y, ScrollDirection::Left);
        assert!(state.scroll_left(), "左邻房存在时左滚应成功，后续用失败构造需另找格");
        // 重新用无左邻格（左边界）验证失败回滚。
        require_assets();
        let mut found = None;
        'outer: for y in 4..28u8 {
            for x in 1..31u8 {
                if world_room_number(x, y).is_some() && world_room_number(x - 1, y).is_none() {
                    found = Some((x, y));
                    break 'outer;
                }
            }
        }
        let (fail_x, fail_y) = found.expect("世界图应存在左边界格");
        let mut fail = state_at(fail_x, fail_y, ScrollDirection::Left);
        assert!(!fail.scroll_left(), "左边界无房时左滚应失败");
        assert_eq!(fail.viewport.map_x, fail_x);
        assert_eq!(fail.viewport.scroll_x, 0);
        assert_eq!(fail.take_pending_room(), None);
        assert_eq!(fail.viewport.direction, ScrollDirection::Left);
    }

    #[test]
    fn left_scroll_boundary_success_wraps_scroll_and_toggles_display_page() {
        let (map_x, map_y) = find_horizontal_pair(true);
        let left_room = world_room_number(map_x - 1, map_y).expect("左邻房必须存在");
        let mut state = state_at(map_x, map_y, ScrollDirection::Left);
        assert!(state.scroll_left());
        assert_eq!(state.viewport.map_x, map_x - 1);
        assert_eq!(state.viewport.scroll_x, 255);
        // 边界同帧已 SWAP 页且写新方向；邻房加载未被消费前不触发列流（旧 RoomNumber!=0xFF 早退）。
        assert_eq!(state.runtime.columns_streamed, 0, "pending 未消费前不应流列");
        assert_eq!(state.take_pending_room(), Some(left_room));
        assert_eq!(state.runtime.display_page, 1);
        assert_eq!(state.runtime.temp_direction, ScrollDirection::Left);
    }

    #[test]
    fn left_column_stream_kicks_after_pending_consumed_at_aligned_scroll() {
        let (map_x, map_y) = find_horizontal_pair(true);
        let mut state = state_at(map_x, map_y, ScrollDirection::Left);
        assert!(state.scroll_left());
        assert_eq!(state.viewport.scroll_x, 255);
        assert_eq!(state.runtime.columns_streamed, 0);
        assert!(state.take_pending_room().is_some());
        // 255→247 共 8 次左滚；到 247 时 ScrollX&7==7 触发列流。
        for _ in 0..8 {
            assert!(state.scroll_left());
        }
        assert_eq!(state.viewport.scroll_x, 247);
        assert_eq!(state.runtime.columns_streamed, 1);
    }

    #[test]
    fn direction_flip_with_nonzero_scroll_adjusts_map_without_room_load() {
        let (map_x, map_y) = find_horizontal_pair(false);
        let mut state = ScrollState::new(Viewport {
            scroll_x: 5,
            scroll_y: 0,
            map_x,
            map_y,
            direction: ScrollDirection::Left,
        });
        assert!(state.scroll_right());
        assert_eq!(state.viewport.direction, ScrollDirection::Right);
        assert_eq!(state.viewport.map_x, map_x + 1);
        assert_eq!(state.viewport.scroll_x, 6);
        assert_eq!(state.take_pending_room(), None);
        assert_eq!(state.runtime.temp_direction, ScrollDirection::Left);
        assert_eq!(state.runtime.columns_streamed, 0);
    }

    #[test]
    fn right_column_stream_kicks_on_aligned_scroll_with_matching_temp_direction() {
        let (map_x, map_y) = find_horizontal_pair(false);
        let mut state = state_at(map_x, map_y, ScrollDirection::Left);
        assert!(state.scroll_right());
        // 模拟 Sim 在 tick 之后消费了邻房加载请求。
        assert!(state.take_pending_room().is_some());
        for _ in 0..6 {
            assert!(state.scroll_right());
        }
        assert_eq!(state.viewport.scroll_x, 7);
        assert_eq!(state.runtime.columns_streamed, 0, "右滚阈值仅在 ScrollX&7==0 触发");
        assert!(state.scroll_right());
        assert_eq!(state.viewport.scroll_x, 8);
        assert_eq!(state.runtime.columns_streamed, 1);
    }

    #[test]
    fn column_stream_waits_for_matching_temp_direction() {
        let (map_x, map_y) = find_horizontal_pair(false);
        let mut state = ScrollState::new(Viewport {
            scroll_x: 7,
            scroll_y: 0,
            map_x,
            map_y,
            direction: ScrollDirection::Right,
        });
        state.runtime.temp_direction = ScrollDirection::Left;
        assert!(state.scroll_right());
        assert_eq!(state.viewport.scroll_x, 8);
        assert_eq!(state.runtime.columns_streamed, 0);
        state.runtime.temp_direction = ScrollDirection::Right;
        assert!(state.scroll_right());
        // scroll_x=9 不是 8 的倍数；继续到 16 才流。
        for _ in 0..7 {
            assert!(state.scroll_right());
        }
        assert_eq!(state.viewport.scroll_x, 16);
        assert_eq!(state.runtime.columns_streamed, 1);
    }

    #[test]
    fn vertical_down_boundary_increments_map_and_scroll() {
        let (map_x, map_y) = find_vertical_pair();
        let next_room = world_room_number(map_x, map_y + 1).expect("下邻房存在");
        let mut state = state_at(map_x, map_y, ScrollDirection::Down);
        assert!(state.scroll_down());
        assert_eq!(state.viewport.map_y, map_y + 1);
        assert_eq!(state.viewport.scroll_y, 1);
        assert_eq!(state.take_pending_room(), Some(next_room));
        assert_eq!(state.runtime.display_page, 0);
        assert_eq!(state.runtime.temp_direction, ScrollDirection::Down);
    }

    #[test]
    fn vertical_up_boundary_decrements_map_and_wraps_scroll() {
        let (map_x, map_y) = find_vertical_pair();
        let up_room = world_room_number(map_x, map_y - 1).expect("上邻房存在");
        let mut state = state_at(map_x, map_y, ScrollDirection::Up);
        assert!(state.scroll_up());
        assert_eq!(state.viewport.map_y, map_y - 1);
        assert_eq!(state.viewport.scroll_y, 239);
        assert_eq!(state.take_pending_room(), Some(up_room));
        assert_eq!(state.runtime.display_page, 1);
        assert_eq!(state.runtime.temp_direction, ScrollDirection::Up);
    }

    #[test]
    fn scroll_down_wrap_toggles_display_page_and_resets_scroll_y() {
        let (map_x, map_y) = find_vertical_pair();
        let mut state = ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 239,
            map_x,
            map_y,
            direction: ScrollDirection::Down,
        });
        assert!(state.scroll_down());
        assert_eq!(state.viewport.scroll_y, 0);
        assert_eq!(state.runtime.display_page, 1);
        assert_eq!(state.viewport.map_y, map_y);
    }

    #[test]
    fn horizontal_and_vertical_directions_are_mutually_exclusive() {
        let mut horizontal = ScrollState::new(Viewport {
            scroll_x: 5,
            scroll_y: 3,
            map_x: 10,
            map_y: 10,
            direction: ScrollDirection::Right,
        });
        assert!(!horizontal.scroll_up());
        assert!(!horizontal.scroll_down());
        assert_eq!(horizontal.viewport.scroll_x, 5);
        assert_eq!(horizontal.viewport.scroll_y, 3);
        assert_eq!(horizontal.viewport.map_x, 10);
        assert_eq!(horizontal.viewport.map_y, 10);
        let mut vertical = ScrollState::new(Viewport {
            scroll_x: 5,
            scroll_y: 3,
            map_x: 10,
            map_y: 10,
            direction: ScrollDirection::Down,
        });
        assert!(!vertical.scroll_left());
        assert!(!vertical.scroll_right());
        assert_eq!(vertical.viewport.scroll_x, 5);
        assert_eq!(vertical.viewport.map_x, 10);
    }

    #[test]
    fn player_pixel_triggers_scroll_only_at_thresholds() {
        let (left_map_x, left_map_y) = find_horizontal_pair(true);
        let mut left = state_at(left_map_x, left_map_y, ScrollDirection::Left);
        left.on_right_pixel(142);
        assert_eq!(left.viewport.scroll_x, 0, "ScrX=142 不应右滚");
        left.on_right_pixel(143);
        assert_eq!(left.viewport.scroll_x, 1, "ScrX=143 应右滚 1px");
        left.on_left_pixel(113);
        // 右滚后在 ScrX=112 处左滚会翻转方向并按旧规则回退 MapPosX 1 格。
        assert_eq!(left.viewport.map_x, left_map_x);
        assert_eq!(left.viewport.scroll_x, 0);
        assert_eq!(left.viewport.direction, ScrollDirection::Left);
        // 用新的左边界状态测左触发阈值 113（不含）：ScrX=112 触发。
        let mut left2 = state_at(left_map_x, left_map_y, ScrollDirection::Left);
        left2.viewport.scroll_x = 0;
        left2.on_left_pixel(113);
        assert_eq!(left2.viewport.scroll_x, 0, "ScrX=113 不应左滚");
        left2.on_left_pixel(112);
        assert_eq!(left2.viewport.scroll_x, 255, "ScrX=112 应左滚 1px");
    }
    #[test]
    fn row_stream_thresholds_and_direction_gate_depend_on_down_up() {
        let (map_x, map_y) = find_vertical_pair();

        let mut down = ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 7,
            map_x,
            map_y,
            direction: ScrollDirection::Down,
        });
        assert!(down.scroll_down());
        assert_eq!(down.viewport.scroll_y, 8);
        assert_eq!(down.runtime.rows_streamed, 1, "向下行流阈值为 ScrollY&7==0");

        let mut up = ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 8,
            map_x,
            map_y,
            direction: ScrollDirection::Up,
        });
        assert!(up.scroll_up());
        assert_eq!(up.viewport.scroll_y, 7);
        assert_eq!(up.runtime.rows_streamed, 1, "向上行流阈值为 ScrollY&7==7");

        let mut mismatched = ScrollState::from_parts(
            Viewport {
                scroll_x: 0,
                scroll_y: 7,
                map_x,
                map_y,
                direction: ScrollDirection::Down,
            },
            ScrollRuntime::new(ScrollDirection::Up),
        );
        assert!(mismatched.scroll_down());
        assert_eq!(mismatched.viewport.scroll_y, 8);
        assert_eq!(mismatched.runtime.rows_streamed, 0, "滚流方向须等于 TempScrollDir");
    }

    #[test]
    fn vertical_direction_flip_with_nonzero_scroll_adjusts_map_without_room_load() {
        let (map_x, map_y) = find_vertical_pair();
        let mut state = ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 5,
            map_x,
            map_y,
            direction: ScrollDirection::Up,
        });
        assert!(state.scroll_down());
        assert_eq!(state.viewport.direction, ScrollDirection::Down);
        assert_eq!(state.viewport.map_y, map_y + 1);
        assert_eq!(state.viewport.scroll_y, 6);
        assert_eq!(state.take_pending_room(), None);
        assert_eq!(state.runtime.temp_direction, ScrollDirection::Up);
        assert_eq!(state.runtime.rows_streamed, 0);
    }

    #[test]
    fn scroll_block_gate_blocks_only_boundary_room_load() {
        let (map_x, map_y) = find_horizontal_pair(false);
        let mut state = state_at(map_x, map_y, ScrollDirection::Left);
        // display_page=0 的检查读索引 `(0 ^ 1) = 1`（旧 `GetRoomNum` 的
        // `y = (PPUCTRL_ZP & 3 == 0) ? 1 : 0`），门挡字放在索引 1。
        state.set_scroll_blocks([0, SCROLL_BLOCK_RIGHT]);
        assert!(!state.scroll_right(), "右侧门挡应阻止边界滚屏/邻房请求");
        assert_eq!(state.viewport.map_x, map_x);
        assert_eq!(state.viewport.scroll_x, 0);
        assert_eq!(state.take_pending_room(), None);
        // 非边界滚动不受门挡影响（ScrollX!=0 时不查邻房/门挡）。
        let mut scrolling = ScrollState::new(Viewport {
            scroll_x: 5,
            scroll_y: 0,
            map_x,
            map_y,
            direction: ScrollDirection::Right,
        });
        scrolling.set_scroll_blocks([0, SCROLL_BLOCK_RIGHT]);
        assert!(scrolling.scroll_right());
        assert_eq!(scrolling.viewport.scroll_x, 6);
        assert_eq!(scrolling.take_pending_room(), None);
        // 清除门挡后边界可正常请求邻房。
        state.set_scroll_blocks([0, 0]);
        assert!(state.scroll_right());
        assert_eq!(state.viewport.scroll_x, 1);
        assert_eq!(state.viewport.map_x, map_x + 1);
        assert!(state.take_pending_room().is_some());
    }

    #[test]
    fn scroll_block_gate_reads_the_current_display_page() {
        let (map_x, map_y) = find_horizontal_pair(false);
        // display_page=0 → 读索引 1：索引 0 的门挡不挡边界滚屏。
        let mut state = state_at(map_x, map_y, ScrollDirection::Right);
        state.runtime.display_page = 0;
        state.set_scroll_blocks([SCROLL_BLOCK_RIGHT, 0]);
        assert!(state.scroll_right(), "display_page=0 只读索引 1，索引 0 的门挡不挡");
        // display_page=1 → 读索引 0：同一门挡字挡住边界滚屏。
        let mut state = state_at(map_x, map_y, ScrollDirection::Right);
        state.runtime.display_page = 1;
        state.set_scroll_blocks([SCROLL_BLOCK_RIGHT, 0]);
        assert!(!state.scroll_right(), "display_page=1 读索引 0，右门挡应阻止边界滚屏");
    }
}

// ---- 自 game-domain::scroll 合并（D0.2 概念所有权重构） ----
// 滚动与视口语义类型。
//
// 视口记录当前视野在房间内/世界图中的位置与滚动方向；具体像素呈现由呈现层负责。
// 方向码到语义方向的映射只在装载/契约边界使用。

/// 滚动方向。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScrollDirection {
    Up,
    Down,
    #[default]
    Left,
    Right,
}

impl ScrollDirection {
    /// 四个方向（与既有方向码 0/1/2/3 的顺序一致）。
    pub const ALL: [ScrollDirection; 4] = [
        ScrollDirection::Up,
        ScrollDirection::Down,
        ScrollDirection::Left,
        ScrollDirection::Right,
    ];

    /// 由边界方向码还原；超出 0..=3 返回 `None`。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(ScrollDirection::Up),
            1 => Some(ScrollDirection::Down),
            2 => Some(ScrollDirection::Left),
            3 => Some(ScrollDirection::Right),
            _ => None,
        }
    }

    /// 投影为边界方向码（0..=3）。
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            ScrollDirection::Up => 0,
            ScrollDirection::Down => 1,
            ScrollDirection::Left => 2,
            ScrollDirection::Right => 3,
        }
    }
}

/// 视口状态：滚屏偏移、世界图房间格坐标与滚动方向。
///
/// `scroll_x`/`scroll_y` 是当前视野的像素级偏移，`map_x`/`map_y` 是 32×32 世界图坐标；
/// 二者不变量由滚屏/切房规则维护，彼此独立存储。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Viewport {
    /// 横向视野偏移（世界像素，u16 以便未来宽于 256px 的房间；NES 规则仍维护 0..=255 页语义）。
    pub scroll_x: u16,
    /// 纵向视野偏移（世界像素，u16 以便未来高于 240px 的房间；NES 规则仍维护 0..=239 页语义）。
    pub scroll_y: u16,
    /// 世界图横向坐标。
    pub map_x: u8,
    /// 世界图纵向坐标。
    pub map_y: u8,
    /// 当前滚动方向。
    pub direction: ScrollDirection,
}

#[cfg(test)]
mod domain_tests {
    use super::{ScrollDirection, Viewport};

    #[test]
    fn direction_codes_map_to_four_semantic_directions() {
        assert_eq!(ScrollDirection::from_code(0), Some(ScrollDirection::Up));
        assert_eq!(ScrollDirection::from_code(1), Some(ScrollDirection::Down));
        assert_eq!(ScrollDirection::from_code(2), Some(ScrollDirection::Left));
        assert_eq!(ScrollDirection::from_code(3), Some(ScrollDirection::Right));
        assert_eq!(ScrollDirection::from_code(4), None);
        assert_eq!(ScrollDirection::from_code(255), None);
    }

    #[test]
    fn direction_code_round_trips_for_all_directions() {
        for direction in ScrollDirection::ALL {
            assert_eq!(ScrollDirection::from_code(direction.code()), Some(direction));
        }
        assert_eq!(ScrollDirection::ALL.map(ScrollDirection::code), [0, 1, 2, 3]);
    }

    #[test]
    fn default_viewport_is_zeroed_and_left_direction() {
        let viewport = Viewport::default();
        assert_eq!(viewport.scroll_x, 0);
        assert_eq!(viewport.scroll_y, 0);
        assert_eq!(viewport.map_x, 0);
        assert_eq!(viewport.map_y, 0);
        assert_eq!(viewport.direction, ScrollDirection::Left);
    }

    #[test]
    fn viewport_keeps_axes_and_direction_independent() {
        let viewport = Viewport {
            scroll_x: 7,
            scroll_y: 3,
            map_x: 12,
            map_y: 4,
            direction: ScrollDirection::Right,
        };
        assert_eq!(viewport.scroll_x, 7);
        assert_eq!(viewport.map_x, 12);
        assert_eq!(viewport.scroll_y, 3);
        assert_eq!(viewport.map_y, 4);
        assert_eq!(viewport.direction, ScrollDirection::Right);
    }
}
