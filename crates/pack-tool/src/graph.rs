//! 房间图（`RoomGraph`）统一重建（Task 4.5）。
//!
//! NES 转换（`convert.rs`）与内容编译（`build.rs`）共用同一套边生成规则：
//! 门边（对象段门 + 逐格特项门）、电梯边（11 条特项电梯，含 legacy_quirk/ending）、
//! 开放过渡边（四方向候选）。目标解析统一走 `resolve_cell_target` 分类：
//! 越界 → OutOfBounds；实例 → Ok；raw==255 → EmptyCell；raw!=255 无实例且该区存在
//! 该 index 房间 → NoInstance；否则 → OutOfRangeRoom。

use std::collections::{BTreeMap, BTreeSet};

use game_core::content::{
    AreaMapGrid, DoorEdge, DoorTemplate, ElevatorEdge, ElevatorRecord, OpenEdge, RoomCellRef, RoomDefinition,
    RoomGraph, RoomObject, UnresolvedReason, DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y, DOOR_RIGHT_PIXEL_X,
};
use game_core::{AreaId, DoorSide, ElevatorDestination, RoomKey, ScrollDirection};

/// 历史遗留电梯条目的原始类型字节（`$81`，"from Brinstar"）。
pub const LEGACY_ELEVATOR_RAW: u8 = 129;
/// 结局电梯原始类型字节（`$8F`）。
pub const ENDING_ELEVATOR_RAW: u8 = 143;

/// 解析目标格（统一 resolver 规则）。
pub fn resolve_cell_target(
    grid: &AreaMapGrid,
    x: u8,
    y: u8,
    room_exists: impl Fn(u8) -> bool,
) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
    grid.resolve_cell_target(x, y, room_exists)
}

/// 解析门在相邻格（同区）的目标实例。
pub fn door_target(
    grid: &AreaMapGrid,
    x: u8,
    y: u8,
    side: DoorSide,
    room_exists: impl Fn(u8) -> bool,
) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
    let target_x = match side {
        DoorSide::Left => x.checked_sub(1),
        DoorSide::Right => x.checked_add(1),
    };
    match target_x {
        Some(target_x) => {
            let (target, unresolved) = resolve_cell_target(grid, target_x, y, room_exists);
            (target, if target.is_some() { None } else { unresolved })
        }
        None => (None, Some(UnresolvedReason::OutOfBounds)),
    }
}

/// 构造门边（目标存在时换侧并给出到达像素参考点）。
pub fn make_door_edge(
    source: RoomCellRef,
    template: &DoorTemplate,
    target: Option<RoomCellRef>,
    unresolved: Option<UnresolvedReason>,
) -> DoorEdge {
    let target_side = target.map(|_| match template.side {
        DoorSide::Left => DoorSide::Right,
        DoorSide::Right => DoorSide::Left,
    });
    let arrival_pixel = target_side.map(|side| {
        let x = match side {
            DoorSide::Left => DOOR_LEFT_PIXEL_X,
            DoorSide::Right => DOOR_RIGHT_PIXEL_X,
        };
        (x, DOOR_PIXEL_Y)
    });
    DoorEdge {
        source,
        side: template.side,
        pixel_position: (template.pixel_x, template.pixel_y),
        lock_kind: template.lock_kind,
        target,
        target_side,
        arrival_pixel,
        raw_record_index: template.raw_record_index,
        unresolved,
    }
}

/// 是否为两条历史遗留 "from Brinstar" 电梯（Norfair(22,11) / Kraid(7,18) `$81`）。
#[must_use]
pub fn is_legacy_quirk_elevator(area_raw: u8, map_x: u8, map_y: u8, raw_type: u8) -> bool {
    raw_type == LEGACY_ELEVATOR_RAW
        && ((area_raw == 1 && map_x == 22 && map_y == 11) || (area_raw == 2 && map_x == 7 && map_y == 18))
}

fn make_elevator_edge<F: Fn(AreaId, u8) -> bool>(
    grids: &[AreaMapGrid],
    source: RoomCellRef,
    record: &ElevatorRecord,
    room_exists: &F,
) -> ElevatorEdge {
    let ending = record.raw_type == ENDING_ELEVATOR_RAW;
    let legacy_quirk = is_legacy_quirk_elevator(source.area.raw(), source.map_x, source.map_y, record.raw_type);
    let mut edge = ElevatorEdge {
        source,
        destination: record.destination,
        target_area: None,
        target_cell: None,
        target: None,
        upward: record.upward,
        ending,
        travel_screens: 2,
        legacy_quirk,
        raw_record_index: record.raw_record_index,
        unresolved: None,
    };
    if ending || legacy_quirk {
        return edge;
    }
    let destination_area = match record.destination {
        ElevatorDestination::Area(area) => area,
        ElevatorDestination::Ending => return edge,
    };
    edge.target_area = Some(destination_area);
    let target_y = if record.upward {
        source.map_y.checked_sub(2)
    } else {
        source.map_y.checked_add(2)
    };
    match target_y {
        Some(target_y) => {
            edge.target_cell = Some((source.map_x, target_y));
            if let Some(grid) = grids.iter().find(|grid| grid.area == destination_area) {
                let (target, unresolved) =
                    resolve_cell_target(grid, source.map_x, target_y, |raw| room_exists(destination_area, raw));
                edge.target = target;
                edge.unresolved = if target.is_some() { None } else { unresolved };
            } else {
                edge.unresolved = Some(UnresolvedReason::OutOfBounds);
            }
        }
        None => {
            edge.unresolved = Some(UnresolvedReason::OutOfBounds);
        }
    }
    edge
}

fn make_open_edge(
    grid: &AreaMapGrid,
    source: RoomCellRef,
    direction: ScrollDirection,
    room_exists: impl Fn(u8) -> bool,
) -> OpenEdge {
    let (dx, dy): (i8, i8) = match direction {
        ScrollDirection::Up => (0, -1),
        ScrollDirection::Down => (0, 1),
        ScrollDirection::Left => (-1, 0),
        ScrollDirection::Right => (1, 0),
    };
    let target_x = if dx < 0 {
        source.map_x.checked_sub(dx.unsigned_abs())
    } else {
        source.map_x.checked_add(dx as u8)
    };
    let target_y = if dy < 0 {
        source.map_y.checked_sub(dy.unsigned_abs())
    } else {
        source.map_y.checked_add(dy as u8)
    };
    match (target_x, target_y) {
        (Some(target_x), Some(target_y)) => {
            let (target, unresolved) = resolve_cell_target(grid, target_x, target_y, room_exists);
            OpenEdge {
                source,
                direction,
                target,
                target_cell: Some((target_x, target_y)),
                unresolved: if target.is_some() { None } else { unresolved },
            }
        }
        _ => OpenEdge {
            source,
            direction,
            target: None,
            target_cell: None,
            unresolved: Some(UnresolvedReason::OutOfBounds),
        },
    }
}

/// 统一重建 `RoomGraph`（按 grids 顺序、每格实例内对象段门 → 特项门 → 电梯 → 四方向开放边）。
///
/// `rooms` 用于判定目标格房号是否存在该区房间（resolver 的 NoInstance 分类）。
pub fn build_room_graph(grids: &[AreaMapGrid], rooms: &[RoomDefinition]) -> Result<RoomGraph, String> {
    let room_index: BTreeMap<RoomKey, &RoomDefinition> = rooms.iter().map(|room| (room.key, room)).collect();
    let keys: BTreeSet<RoomKey> = room_index.keys().copied().collect();
    let room_exists = |area: AreaId, raw: u8| keys.contains(&RoomKey::new(area, raw));
    let mut graph = RoomGraph::default();
    for grid in grids {
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(instance) = grid.instance(x, y) else {
                    continue;
                };
                let cell = instance.cell;
                let definition = room_index.get(&instance.room).ok_or_else(|| {
                    format!(
                        "区域 {:?} 格 ({x},{y}) 引用了缺失的房间定义 {:?}",
                        grid.area, instance.room
                    )
                })?;
                for object in &definition.objects {
                    if let RoomObject::Door(template) = object {
                        let (target, unresolved) =
                            door_target(grid, x, y, template.side, |raw| room_exists(grid.area, raw));
                        graph
                            .door_edges
                            .push(make_door_edge(cell, template, target, unresolved));
                    }
                }
                for template in &instance.specials.special_doors {
                    let (target, unresolved) =
                        door_target(grid, x, y, template.side, |raw| room_exists(grid.area, raw));
                    graph
                        .door_edges
                        .push(make_door_edge(cell, template, target, unresolved));
                }
                for record in &instance.specials.elevators {
                    graph
                        .elevator_edges
                        .push(make_elevator_edge(grids, cell, record, &room_exists));
                }
                for direction in ScrollDirection::ALL {
                    graph
                        .open_edges
                        .push(make_open_edge(grid, cell, direction, |raw| room_exists(grid.area, raw)));
                }
            }
        }
    }
    Ok(graph)
}
