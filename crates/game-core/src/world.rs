//! 世界状态容器（阶段 2 S2 Task 1 占位）。
//!
//! 现阶段只承载起始区域/房间与默认视口/门/电梯/HUD 语义；房间载入、滚屏、
//! 门/电梯状态机在后续 Task 中逐步填充，S1 行为保持不变。

use game_domain::{AreaId, DoorState, ElevatorDestination, ElevatorState, Hud, RoomKey, ScrollDirection, Viewport};
use game_engine::{AreaMapGrid, CellCoord, RoomDefinitionKey, RoomInstance};

use crate::content::{START_AREA, START_ROOM};
use crate::scroll::ScrollRuntime;

/// 世界图列数（1 列 = 一张房间名表所在柱）。
pub const WORLD_MAP_COLUMNS: u8 = 32;
/// 世界图行数。
pub const WORLD_MAP_ROWS: u8 = 32;
/// 世界图中的空房标记。
pub const EMPTY_ROOM_CELL: u8 = 255;

/// 查询世界图格 `(map_x, map_y)` 的房间号；越界或空房（`0xFF`）返回 `None`。
///
/// 原版 `GetRoomNum` 以 `map_y * 32 + map_x` 查 `WorldMap`；越界索引按 S2 规格
/// 作为无房处理，不进入相邻行。
#[must_use]
pub fn world_room_number(map_x: u8, map_y: u8) -> Option<u8> {
    if !game_data::assets::ensure_ready() {
        return None;
    }
    if map_x >= WORLD_MAP_COLUMNS || map_y >= WORLD_MAP_ROWS {
        return None;
    }
    let index = usize::from(map_y) * usize::from(WORLD_MAP_COLUMNS) + usize::from(map_x);
    let room = *game_data::assets::world_map().get(index)?;
    if room == EMPTY_ROOM_CELL {
        None
    } else {
        Some(room)
    }
}

/// 把 NES 世界图（32×32）派生为该区域的 `AreaMapGrid`。
///
/// 每格恰有一个房号时生成一个 `RoomInstance { cell, definition: { area, index: room } }`；
/// 空房（`0xFF`）留空，越界永远为空。共享的 32×32 世界图由内容数据提供。
#[must_use]
pub fn area_map_grid(area: AreaId) -> AreaMapGrid {
    let mut grid = AreaMapGrid::empty();
    for map_y in 0..WORLD_MAP_ROWS {
        for map_x in 0..WORLD_MAP_COLUMNS {
            let Some(room) = world_room_number(map_x, map_y) else {
                continue;
            };
            let cell = CellCoord::new(map_x, map_y);
            grid.set(
                cell,
                Some(RoomInstance {
                    cell,
                    definition: RoomDefinitionKey::new(area, room),
                }),
            );
        }
    }
    grid
}

/// 从 `(map_x, map_y)` 沿滚动方向移动到相邻世界图格并查房号。
///
/// 方向语义：Left/Right 改列，Up/Down 改行；越界或空房返回 `None`。
#[must_use]
pub fn neighbor_room(map_x: u8, map_y: u8, direction: ScrollDirection) -> Option<u8> {
    let (next_x, next_y) = match direction {
        ScrollDirection::Left => (map_x.checked_sub(1)?, map_y),
        ScrollDirection::Right => (map_x.checked_add(1)?, map_y),
        ScrollDirection::Up => (map_x, map_y.checked_sub(1)?),
        ScrollDirection::Down => (map_x, map_y.checked_add(1)?),
    };
    world_room_number(next_x, next_y)
}

fn start_viewport() -> Viewport {
    start_viewport_for(START_AREA)
}

/// 指定区域的进入视口：地图起点坐标取区域头，方向默认向左、滚动 0。
#[must_use]
pub fn start_viewport_for(area: u8) -> Viewport {
    let (map_x, map_y) = if game_data::assets::ensure_ready() {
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
    use super::{area_map_grid, start_viewport_for, world_room_number, WorldState};
    use crate::content::{START_AREA, START_ROOM};
    use game_domain::{AreaId, ElevatorDestination, ElevatorPhase, Hud, RoomKey, ScrollDirection};
    use game_engine::{project_world_map, CellCoord, WorldData};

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
    fn area_map_grid_derives_default_world_map() {
        assert!(game_data::assets::ensure_ready(), "测试前置失败：内容资源包未就绪");
        let area = AreaId::from_raw(START_AREA);
        let grid = area_map_grid(area);
        assert_eq!(grid.width, 32);
        assert_eq!(grid.height, 32);
        let instances: Vec<_> = grid.instances().collect();
        assert_eq!(instances.len(), 511, "默认世界图 511 个非空房格");
        let distinct: std::collections::BTreeSet<u8> = instances.iter().map(|i| i.definition.index).collect();
        assert_eq!(distinct.len(), 47, "47 个不同房号");
        assert_eq!(
            instances.iter().filter(|i| i.definition.index == 6).count(),
            44,
            "房号 6 占 44 格"
        );
        for instance in &instances {
            assert_eq!(instance.definition.area, area);
            assert_eq!(grid.cell(instance.cell), Some(&**instance));
            assert_eq!(
                world_room_number(instance.cell.map_x, instance.cell.map_y),
                Some(instance.definition.index)
            );
        }
        assert_eq!(grid.cell(CellCoord::new(23, 21)), None, "0xFF 空房");
        assert_eq!(grid.cell(CellCoord::new(32, 0)), None, "越界");
        assert_eq!(grid.cell(CellCoord::new(0, 32)), None, "越界");
        let viewport = start_viewport_for(START_AREA);
        assert_eq!((viewport.map_x, viewport.map_y), (3, 14), "start_viewport_for 仍正确");
    }

    #[test]
    fn area_map_grid_marks_definition_for_every_area() {
        assert!(game_data::assets::ensure_ready(), "测试前置失败：内容资源包未就绪");
        let area = AreaId::from_raw(2);
        let grid = area_map_grid(area);
        let count = grid.instances().count();
        assert_eq!(count, 511);
        assert!(grid.instances().all(|instance| instance.definition.area == area));
    }

    #[test]
    fn world_data_projection_covers_default_world_map() {
        assert!(game_data::assets::ensure_ready(), "测试前置失败：内容资源包未就绪");
        let area = AreaId::from_raw(START_AREA);
        let mut world = WorldData::new(area, area_map_grid(area));
        let cells: Vec<_> = world.map.instances().map(|instance| instance.cell).collect();
        assert_eq!(cells.len(), 511);
        for cell in &cells {
            world.mark_explored(*cell);
        }
        let viewport = start_viewport_for(START_AREA);
        let current = CellCoord::new(viewport.map_x, viewport.map_y);
        let projection = project_world_map(&world, Some(current));
        assert!(!projection.fallback, "默认 NES 世界图有 511 个实例，非占位回退");
        assert_eq!(projection.explored.len(), 511, "511 格投影 = 默认世界图全部实例格");
        assert_eq!(projection.current, Some(current.to_world_cell()));
        assert!(projection.is_explored(current.to_world_cell()));
    }
}
