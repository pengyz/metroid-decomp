//! 世界状态容器（阶段 2 S2 Task 1 占位）。
//!
//! 现阶段只承载起始区域/房间与默认视口/门/电梯/HUD 语义；房间载入、滚屏、
//! 门/电梯状态机在后续 Task 中逐步填充，S1 行为保持不变。

use game_domain::{AreaId, DoorState, ElevatorDestination, ElevatorState, Hud, RoomKey, ScrollDirection, Viewport};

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
    use super::{start_viewport_for, world_room_number, WorldState};
    use crate::content::{START_AREA, START_ROOM};
    use game_domain::{AreaId, ElevatorDestination, ElevatorPhase, Hud, RoomKey, ScrollDirection};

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
