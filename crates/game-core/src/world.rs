//! 世界状态容器（阶段 2 S2 Task 1 占位）。
//!
//! 现阶段只承载起始区域/房间与默认视口/门/电梯/HUD 语义；房间载入、滚屏、
//! 门/电梯状态机在后续 Task 中逐步填充，S1 行为保持不变。

use crate::{DoorState, ElevatorDestination, ElevatorState, Hud, RoomKey, ScrollDirection, Viewport};

use crate::content::{START_AREA, START_ROOM};
use crate::scroll::ScrollRuntime;

pub use crate::map::{world_room_number, world_room_number_in, EMPTY_ROOM_CELL, WORLD_MAP_COLUMNS, WORLD_MAP_ROWS};

/// 从指定区域的 `(map_x, map_y)` 沿滚动方向移动到相邻地图格并查房号。
///
/// 方向语义：Left/Right 改列，Up/Down 改行；越界或空房返回 `None`。
#[must_use]
pub fn neighbor_room_in(area: u8, map_x: u8, map_y: u8, direction: ScrollDirection) -> Option<u8> {
    let (next_x, next_y) = match direction {
        ScrollDirection::Left => (map_x.checked_sub(1)?, map_y),
        ScrollDirection::Right => (map_x.checked_add(1)?, map_y),
        ScrollDirection::Up => (map_x, map_y.checked_sub(1)?),
        ScrollDirection::Down => (map_x, map_y.checked_add(1)?),
    };
    world_room_number_in(area, next_x, next_y)
}

/// 相邻世界图格房号（历史签名；新代码请用 [`neighbor_room_in`]）。
#[must_use]
pub fn neighbor_room(map_x: u8, map_y: u8, direction: ScrollDirection) -> Option<u8> {
    neighbor_room_in(0, map_x, map_y, direction)
}

fn start_viewport() -> Viewport {
    start_viewport_for(START_AREA)
}

/// 指定区域的进入视口：地图起点坐标取区域头，方向默认向左、滚动 0。
#[must_use]
pub fn start_viewport_for(area: u8) -> Viewport {
    let pack_start = crate::content::installed_content_pack().and_then(|pack| {
        let area_id = AreaId::from_raw(area);
        pack.areas
            .iter()
            .find(|definition| definition.area == area_id)
            .map(|definition| definition.start_cell)
    });
    let (map_x, map_y) = if let Some(start) = pack_start {
        start
    } else if game_data::assets::ensure_ready() {
        let header = game_data::assets::area_header(area);
        (header.map_x, header.map_y)
    } else {
        (0, 0)
    };
    Viewport {
        scroll_x: 0,
        scroll_y: 0,
        map_x,
        map_y,
        direction: ScrollDirection::Left,
    }
}

/// 新内核世界运行状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldState {
    /// 当前区域。
    pub area: AreaId,
    /// 当前房间身份；`Sim::new` 已预载起始房内容，故开局即报告起始房
    /// （`None` 仅表示尚未建立世界状态）。
    pub room: Option<RoomKey>,
    /// 当前视口。
    pub viewport: Viewport,
    /// 当前门状态（占位；门系统实现后填充）。
    pub door: Option<DoorState>,
    /// 电梯状态。
    pub elevator: ElevatorState,
    /// HUD 语义状态。
    pub hud: Hud,
    /// 滚屏运行态（除 `viewport` 外的相机运行态；Task 3 起由 `Sim` 维护）。
    pub scroll: ScrollRuntime,
}

impl WorldState {
    /// 起始世界状态：位于起始房间、默认视口、空电梯/HUD。
    #[must_use]
    pub fn new() -> Self {
        let area = AreaId::from_raw(START_AREA);
        Self {
            area,
            room: Some(RoomKey::new(area, START_ROOM)),
            viewport: start_viewport(),
            door: None,
            elevator: ElevatorState::new(ElevatorDestination::Area(area)),
            hud: Hud::default(),
            scroll: ScrollRuntime::new(ScrollDirection::Left),
        }
    }
}

impl Default for WorldState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{start_viewport_for, world_room_number, WorldState};
    use crate::content::{START_AREA, START_ROOM};
    use crate::{AreaId, ElevatorDestination, ElevatorPhase, Hud, RoomKey, ScrollDirection};

    #[test]
    fn start_world_state_uses_start_room_and_area_start_viewport() {
        assert!(game_data::assets::ensure_ready(), "测试前置失败：内容资源包未就绪");
        let world = WorldState::new();
        let area = AreaId::from_raw(START_AREA);
        assert_eq!(world.area, area);
        assert_eq!(world.room, Some(RoomKey::new(area, START_ROOM)));
        // Task 2：起始视口落在区头给出的世界图格（Brinstar 为 (3,14)），方向 Left。
        let header = game_data::assets::area_header(START_AREA);
        assert_eq!(world.viewport.map_x, header.map_x);
        assert_eq!(world.viewport.map_y, header.map_y);
        assert_eq!(world.viewport.scroll_x, 0);
        assert_eq!(world.viewport.scroll_y, 0);
        assert_eq!(world.viewport.direction, ScrollDirection::Left);
        assert_eq!(world.door, None);
        assert_eq!(world.elevator.phase, ElevatorPhase::Empty);
        assert_eq!(world.elevator.destination, ElevatorDestination::Area(area));
        assert_eq!(world.hud, Hud::default());
    }

    #[test]
    fn default_matches_new() {
        assert_eq!(WorldState::default(), WorldState::new());
    }

    #[test]
    fn neighbor_room_follows_world_map_cell() {
        assert!(game_data::assets::ensure_ready(), "测试前置失败：内容资源包未就绪");
        let start = start_viewport_for(START_AREA);
        let right = super::neighbor_room(start.map_x, start.map_y, ScrollDirection::Right);
        let left = super::neighbor_room(start.map_x, start.map_y, ScrollDirection::Left);
        assert!(right.is_some() || left.is_some());
        assert_eq!(
            super::neighbor_room(0, 0, ScrollDirection::Left),
            None,
            "世界图左边界无邻格"
        );
        assert_eq!(
            super::neighbor_room(0, 0, ScrollDirection::Up),
            None,
            "世界图上边界无邻格"
        );
    }

    #[test]
    fn default_world_map_has_expected_room_cells() {
        assert!(game_data::assets::ensure_ready(), "测试前置失败：内容资源包未就绪");
        let mut non_empty = 0usize;
        let mut distinct = std::collections::BTreeSet::new();
        let mut room_six = 0usize;
        for map_y in 0..32u8 {
            for map_x in 0..32u8 {
                if let Some(room) = world_room_number(map_x, map_y) {
                    non_empty += 1;
                    distinct.insert(room);
                    if room == 6 {
                        room_six += 1;
                    }
                }
            }
        }
        assert_eq!(non_empty, 511, "默认世界图 511 个非空房格");
        assert_eq!(distinct.len(), 47, "47 个不同房号");
        assert_eq!(room_six, 44, "房号 6 占 44 格");
        assert_eq!(world_room_number(23, 21), None, "0xFF 空房");
        assert_eq!(world_room_number(32, 0), None, "越界");
        assert_eq!(world_room_number(0, 32), None, "越界");
        let viewport = start_viewport_for(START_AREA);
        assert_eq!((viewport.map_x, viewport.map_y), (3, 14), "start_viewport_for 正确");
    }
}

// ---- 自 game-domain::world 合并（D0.2 概念所有权重构） ----
// 世界空间：格坐标、范围与小地图探索位图。
//
// 领域层不认识屏幕坐标、视口几何、缩放；但持有世界格坐标（`MapCell`）与世界像素
// 滚动偏移（`Viewport.scroll_x`/`scroll_y`——相机/滚屏逻辑的输入，不是屏幕映射）。
// 一个格在保真呈现里对应原版的一个 16×16 单元；在现代呈现里对应多大、是否被裁切，
// 全部由呈现层决定。

use crate::ids::AreaId;

/// 小地图边长（每区域 32×32 屏幕格）。
pub const MINIMAP_SIZE: usize = 32;
/// 小地图可记录的区域数（每区域一张独立位图）。
pub const MINIMAP_AREAS: usize = 8;

/// 小地图探索位图：每区域 32×32 屏幕格，按行 `u32` 位图存储。
///
/// 地图语义对齐 MZM：每个区域有独立的 32×32 已访问位图（`visited[area][row]`），
/// 进入某屏幕格时置位；存档保存全部区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Minimap {
    visited: [[u32; MINIMAP_SIZE]; MINIMAP_AREAS],
}

impl Default for Minimap {
    fn default() -> Self {
        Self::new()
    }
}

impl Minimap {
    /// 空小地图（所有区域未探索）。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            visited: [[0; MINIMAP_SIZE]; MINIMAP_AREAS],
        }
    }

    /// 由按行位图重建小地图（存档解码用）。
    #[must_use]
    pub const fn from_rows(rows: [[u32; MINIMAP_SIZE]; MINIMAP_AREAS]) -> Self {
        Self { visited: rows }
    }

    /// 按行位图（存档编码用）。
    #[must_use]
    pub const fn rows(&self) -> &[[u32; MINIMAP_SIZE]; MINIMAP_AREAS] {
        &self.visited
    }

    fn area_index(area: AreaId) -> Option<usize> {
        let index = usize::from(area.raw());
        (index < MINIMAP_AREAS).then_some(index)
    }

    fn cell_index(cell: MapCell) -> Option<(usize, usize)> {
        let x = usize::from(cell.x);
        let y = usize::from(cell.y);
        (x < MINIMAP_SIZE && y < MINIMAP_SIZE).then_some((x, y))
    }

    /// 标记某区域某屏幕格已探索；返回是否新置位。越界区域/格忽略。
    pub fn mark(&mut self, area: AreaId, cell: MapCell) -> bool {
        let Some(area_index) = Self::area_index(area) else {
            return false;
        };
        let Some((x, y)) = Self::cell_index(cell) else {
            return false;
        };
        let mask = 1u32 << x;
        if self.visited[area_index][y] & mask != 0 {
            return false;
        }
        self.visited[area_index][y] |= mask;
        true
    }

    /// 某区域某屏幕格是否已探索。
    #[must_use]
    pub fn is_explored(&self, area: AreaId, cell: MapCell) -> bool {
        let (Some(area_index), Some((x, y))) = (Self::area_index(area), Self::cell_index(cell)) else {
            return false;
        };
        self.visited[area_index][y] & (1u32 << x) != 0
    }

    /// 某区域已探索屏幕格（行优先：先 y 后 x）。
    pub fn cells(&self, area: AreaId) -> impl Iterator<Item = MapCell> + '_ {
        let rows = Self::area_index(area).map(|index| &self.visited[index]);
        (0..MINIMAP_SIZE).flat_map(move |y| {
            (0..MINIMAP_SIZE).filter_map(move |x| {
                let row = rows?[y];
                ((row & (1u32 << x)) != 0).then_some(MapCell::new(x as u16, y as u16))
            })
        })
    }

    /// 是否所有区域都未探索。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.visited.iter().all(|rows| rows.iter().all(|row| *row == 0))
    }

    /// 清空全部区域的探索位。
    pub fn clear(&mut self) {
        *self = Self::new();
    }
}

/// 世界格坐标（格为单位，原点在原版世界左上角）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MapCell {
    /// 横向格号。
    pub x: u16,
    /// 纵向格号。
    pub y: u16,
}

impl MapCell {
    /// 构造格坐标。
    #[must_use]
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }

    /// 原点。
    #[must_use]
    pub const fn origin() -> Self {
        Self::new(0, 0)
    }

    /// 平移（饱和，避免领域层溢出）。
    #[must_use]
    pub const fn shifted(self, dx: i32, dy: i32) -> Self {
        Self {
            x: clamp_add(self.x, dx),
            y: clamp_add(self.y, dy),
        }
    }
}

const fn clamp_add(base: u16, delta: i32) -> u16 {
    let v = base as i64 + delta as i64;
    if v < 0 {
        0
    } else if v > u16::MAX as i64 {
        u16::MAX
    } else {
        v as u16
    }
}

/// 世界范围（格为单位）。`width == 0 || height == 0` 表示空范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldExtent {
    /// 横向格数。
    pub width: u16,
    /// 纵向格数。
    pub height: u16,
}

impl WorldExtent {
    /// 构造范围。
    #[must_use]
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// 格总数（`u32` 以免 `u16` 相乘截断）。
    #[must_use]
    pub const fn cells(self) -> u32 {
        self.width as u32 * self.height as u32
    }

    /// 是否为空范围。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// 是否包含某格。
    #[must_use]
    pub const fn contains(self, cell: MapCell) -> bool {
        cell.x < self.width && cell.y < self.height
    }
}

#[cfg(test)]
mod domain_tests {
    use super::{MapCell, Minimap, WorldExtent, MINIMAP_AREAS, MINIMAP_SIZE};
    use crate::ids::AreaId;

    #[test]
    fn minimap_marks_cells_per_area_independently() {
        let mut minimap = Minimap::new();
        let area0 = AreaId::from_raw(0);
        let area1 = AreaId::from_raw(1);
        assert!(minimap.is_empty());
        assert!(minimap.mark(area0, MapCell::new(1, 2)));
        assert!(!minimap.mark(area0, MapCell::new(1, 2)), "重复标记幂等");
        assert!(minimap.is_explored(area0, MapCell::new(1, 2)));
        assert!(!minimap.is_explored(area1, MapCell::new(1, 2)), "区域位图独立");
        assert!(minimap.mark(area1, MapCell::new(1, 2)));
        assert!(minimap.is_explored(area1, MapCell::new(1, 2)));
        assert!(!minimap.is_empty());
    }

    #[test]
    fn minimap_cells_are_row_major() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(0);
        minimap.mark(area, MapCell::new(3, 1));
        minimap.mark(area, MapCell::new(1, 2));
        minimap.mark(area, MapCell::new(0, 0));
        let cells: Vec<_> = minimap.cells(area).collect();
        assert_eq!(cells, vec![MapCell::new(0, 0), MapCell::new(3, 1), MapCell::new(1, 2)]);
    }

    #[test]
    fn minimap_ignores_out_of_range_area_and_cell() {
        let mut minimap = Minimap::new();
        assert!(!minimap.mark(AreaId::from_raw(MINIMAP_AREAS as u8), MapCell::new(0, 0)));
        assert!(!minimap.mark(AreaId::from_raw(0), MapCell::new(MINIMAP_SIZE as u16, 0)));
        assert!(!minimap.mark(AreaId::from_raw(0), MapCell::new(0, MINIMAP_SIZE as u16)));
        assert!(minimap.is_empty());
        assert!(!minimap.is_explored(AreaId::from_raw(0), MapCell::new(0, 0)));
    }

    #[test]
    fn minimap_rows_round_trip() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(2);
        minimap.mark(area, MapCell::new(31, 5));
        let rows = *minimap.rows();
        assert_eq!(rows[2][5], 1u32 << 31);
        assert_eq!(Minimap::from_rows(rows), minimap);
        let mut cleared = minimap;
        cleared.clear();
        assert!(cleared.is_empty());
    }

    #[test]
    fn minimap_marks_every_cell_in_area_to_full_rows() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(3);
        for y in 0..MINIMAP_SIZE as u16 {
            for x in 0..MINIMAP_SIZE as u16 {
                minimap.mark(area, MapCell::new(x, y));
            }
        }
        assert_eq!(minimap.cells(area).count(), MINIMAP_SIZE * MINIMAP_SIZE);
        assert!(minimap.rows()[3].iter().all(|row| *row == u32::MAX));
        assert!(!minimap.is_empty());
    }

    #[test]
    fn minimap_areas_do_not_leak_into_each_other() {
        let mut minimap = Minimap::new();
        let area0 = AreaId::from_raw(0);
        let area7 = AreaId::from_raw(7);
        minimap.mark(area0, MapCell::new(0, 0));
        minimap.mark(area7, MapCell::new(31, 31));
        assert_eq!(minimap.cells(area0).collect::<Vec<_>>(), vec![MapCell::new(0, 0)]);
        assert_eq!(minimap.cells(area7).collect::<Vec<_>>(), vec![MapCell::new(31, 31)]);
        assert_eq!(minimap.cells(AreaId::from_raw(2)).count(), 0);
    }

    #[test]
    fn minimap_clear_resets_all_areas() {
        let mut minimap = Minimap::new();
        minimap.mark(AreaId::from_raw(0), MapCell::new(1, 1));
        minimap.mark(AreaId::from_raw(5), MapCell::new(2, 2));
        assert!(!minimap.is_empty());
        minimap.clear();
        assert!(minimap.is_empty());
        assert_eq!(minimap.cells(AreaId::from_raw(0)).count(), 0);
        assert_eq!(minimap.cells(AreaId::from_raw(5)).count(), 0);
    }

    #[test]
    fn cells_multiplies_without_truncation() {
        let e = WorldExtent::new(1000, 1000);
        assert_eq!(e.cells(), 1_000_000);
    }

    #[test]
    fn empty_extent_contains_nothing() {
        let e = WorldExtent::new(0, 10);
        assert!(e.is_empty());
        assert!(!e.contains(MapCell::origin()));
    }

    #[test]
    fn contains_is_half_open() {
        let e = WorldExtent::new(3, 2);
        assert!(e.contains(MapCell::new(2, 1)));
        assert!(!e.contains(MapCell::new(3, 1)));
        assert!(!e.contains(MapCell::new(0, 2)));
    }

    #[test]
    fn shifted_saturates_at_zero() {
        assert_eq!(MapCell::new(2, 3).shifted(-5, 1), MapCell::new(0, 4));
    }
}
