//! 地图投影（P0-5 / S3 Task 9）：世界数据 → 每区地图格。
//!
//! 两条路径：`project_world_map` 直接投影 `WorldData`（地图网格 + 屏幕级探索位图）；
//! `project_area_map` 保留旧房间图/占位投影到 S6 迁移完成。本模块不读取 ROM、
//! 不复制 MZM 数据，也不修改地形/房间布局。显示语义为二态（已探索/未探索）加当前格高亮。

use game_domain::ids::{AreaId, RoomKey};
use game_domain::room_graph::RoomGraph;
use game_domain::world::MapCell;

use crate::room::{CellCoord, WorldData};

/// 地图格网格边长（与 MZM `MINIMAP_SIZE=32` 的信息架构一致；不复制其数据）。
pub const MAP_GRID: u16 = 32;

/// 一个区域的地图投影：只含已探索房间声明的格子 + 当前房间格。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapProjection {
    /// 投影所属区域。
    pub area: AreaId,
    /// 已探索房间的地图格（按房间图节点顺序，去重）。
    pub explored: Vec<MapCell>,
    /// 当前房间的地图格（若当前房间声明了地图格）。
    pub current: Option<MapCell>,
    /// 是否使用占位投影（该区内容包未声明任何地图格时的 row-major 占位布局）。
    pub fallback: bool,
}

impl MapProjection {
    /// 该格是否属于已探索房间。
    #[must_use]
    pub fn is_explored(&self, cell: MapCell) -> bool {
        self.explored.contains(&cell)
    }

    /// 该格是否为当前房间格。
    #[must_use]
    pub fn is_current(&self, cell: MapCell) -> bool {
        self.current == Some(cell)
    }

    /// 该格在显示时应被点亮（已探索或当前房间；当前房间即使尚未记入已探索也要高亮）。
    #[must_use]
    pub fn is_visible(&self, cell: MapCell) -> bool {
        self.is_explored(cell) || self.is_current(cell)
    }
}

/// 把世界数据投影为某区域的地图格（S3 Task 9）。
///
/// - `explored` 来自屏幕级探索位图 `WorldData.explored`，只保留地图网格上存在
///   房间实例的格（按 row-major 顺序去重）；
/// - `current` 由调用方给出当前屏幕格，仅当该格在地图网格上有实例时设置；
/// - 地图网格为空（无任何实例）时 `fallback = true`（占位布局；默认 NES 世界图
///   511 格实例派生后 `fallback = false`）。
#[must_use]
pub fn project_world_map(world: &WorldData, current: Option<CellCoord>) -> MapProjection {
    let mut projection = MapProjection {
        area: world.area,
        explored: Vec::new(),
        current: None,
        fallback: world.map.is_empty(),
    };
    for cell in world.explored.cells() {
        if world.map.cell(cell).is_some() {
            let map_cell = cell.to_world_cell();
            if !projection.explored.contains(&map_cell) {
                projection.explored.push(map_cell);
            }
        }
    }
    if let Some(cell) = current {
        if world.map.cell(cell).is_some() {
            projection.current = Some(cell.to_world_cell());
        }
    }
    projection
}

/// 把房间图投影为某区域的地图格。
///
/// - 节点声明了 `node.map == Some(cell)` 时使用声明坐标；
/// - 若该区所有节点都没有地图格声明（NES 默认内容包即如此），使用占位投影：
///   按房间图节点顺序 row-major 排入 `MAP_GRID × MAP_GRID` 网格
///   （`fallback = true`；这是占位布局，不是原版世界图坐标，关卡地图数据后续填充）；
/// - 只有 `explored` 里的房间才把格加入 `explored`；
/// - `current` 指向的房间（无论是否已在 `explored` 中）设置 `current`。
#[must_use]
pub fn project_area_map(
    graph: &RoomGraph,
    area: AreaId,
    explored: &[RoomKey],
    current: Option<RoomKey>,
) -> MapProjection {
    let has_declared = graph
        .nodes()
        .iter()
        .any(|node| node.key.area == area && node.map.is_some());
    let fallback = !has_declared;
    let mut projection = MapProjection {
        area,
        explored: Vec::new(),
        current: None,
        fallback,
    };
    let mut slot: u16 = 0;
    for node in graph.nodes() {
        if node.key.area != area {
            continue;
        }
        let cell = if has_declared {
            let Some(cell) = node.map else {
                continue;
            };
            cell
        } else {
            // 占位布局：32 列 row-major（超出 32×32 的节点不再放入网格）。
            let column = slot % MAP_GRID;
            let row = slot / MAP_GRID;
            slot = slot.saturating_add(1);
            if row >= MAP_GRID {
                continue;
            }
            MapCell::new(column, row)
        };
        if explored.contains(&node.key) && !projection.explored.contains(&cell) {
            projection.explored.push(cell);
        }
        if current == Some(node.key) {
            projection.current = Some(cell);
        }
    }
    projection
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::room_graph::RoomMetadata;
    use game_domain::world::MapCell;

    fn graph_with_cells() -> RoomGraph {
        let mut graph = RoomGraph::new();
        let area = AreaId::from_raw(1);
        let other = AreaId::from_raw(2);
        let mut a = RoomMetadata::normal(RoomKey::new(area, 0));
        a.map = Some(MapCell::new(3, 4));
        let mut b = RoomMetadata::normal(RoomKey::new(area, 1));
        b.map = Some(MapCell::new(4, 4));
        let mut c = RoomMetadata::normal(RoomKey::new(area, 2));
        c.map = None;
        let mut d = RoomMetadata::normal(RoomKey::new(other, 0));
        d.map = Some(MapCell::new(3, 4));
        graph.insert_room(a);
        graph.insert_room(b);
        graph.insert_room(c);
        graph.insert_room(d);
        graph
    }

    #[test]
    fn projection_keeps_only_explored_declared_cells_for_the_area() {
        let graph = graph_with_cells();
        let area = AreaId::from_raw(1);
        let explored = [RoomKey::new(area, 0), RoomKey::new(AreaId::from_raw(2), 0)];
        let p = project_area_map(&graph, area, &explored, None);
        assert_eq!(p.area, area);
        assert!(!p.fallback);
        assert_eq!(p.explored, vec![MapCell::new(3, 4)]);
        assert!(p.is_explored(MapCell::new(3, 4)));
        assert!(!p.is_explored(MapCell::new(4, 4)));
        assert!(p.current.is_none());
        assert!(p.is_visible(MapCell::new(3, 4)));
        assert!(!p.is_visible(MapCell::new(4, 4)));
    }

    #[test]
    fn projection_highlights_current_even_before_it_is_marked_explored() {
        let graph = graph_with_cells();
        let area = AreaId::from_raw(1);
        let current = RoomKey::new(area, 1);
        let p = project_area_map(&graph, area, &[], Some(current));
        assert!(p.explored.is_empty());
        assert_eq!(p.current, Some(MapCell::new(4, 4)));
        assert!(p.is_current(MapCell::new(4, 4)));
        assert!(p.is_visible(MapCell::new(4, 4)));
    }

    #[test]
    fn projection_ignores_rooms_without_map_metadata_and_other_areas() {
        let graph = graph_with_cells();
        let area = AreaId::from_raw(1);
        let explored = [
            RoomKey::new(area, 0),
            RoomKey::new(area, 1),
            RoomKey::new(area, 2),
            RoomKey::new(AreaId::from_raw(2), 0),
        ];
        let p = project_area_map(&graph, area, &explored, Some(RoomKey::new(area, 2)));
        assert_eq!(p.explored, vec![MapCell::new(3, 4), MapCell::new(4, 4)]);
        assert!(p.current.is_none());
    }

    #[test]
    fn projection_falls_back_to_row_major_grid_when_no_map_cells_declared() {
        let mut graph = RoomGraph::new();
        let area = AreaId::from_raw(1);
        graph.insert_room(RoomMetadata::normal(RoomKey::new(area, 0)));
        graph.insert_room(RoomMetadata::normal(RoomKey::new(area, 1)));
        graph.insert_room(RoomMetadata::normal(RoomKey::new(area, 2)));
        let p = project_area_map(&graph, area, &[RoomKey::new(area, 0)], Some(RoomKey::new(area, 2)));
        assert!(p.fallback);
        assert_eq!(p.explored, vec![MapCell::new(0, 0)]);
        assert_eq!(p.current, Some(MapCell::new(2, 0)));
    }

    #[test]
    fn projection_deduplicates_shared_map_cells() {
        let mut graph = RoomGraph::new();
        let area = AreaId::from_raw(1);
        let mut a = RoomMetadata::normal(RoomKey::new(area, 0));
        a.map = Some(MapCell::new(5, 5));
        let mut b = RoomMetadata::normal(RoomKey::new(area, 1));
        b.map = Some(MapCell::new(5, 5));
        graph.insert_room(a);
        graph.insert_room(b);
        let p = project_area_map(&graph, area, &[RoomKey::new(area, 0), RoomKey::new(area, 1)], None);
        assert_eq!(p.explored, vec![MapCell::new(5, 5)]);
    }

    fn world_with_cells() -> WorldData {
        use crate::room::{AreaMapGrid, RoomDefinitionKey, RoomInstance};
        let area = AreaId::from_raw(1);
        let mut map = AreaMapGrid::empty();
        for (x, y) in [(2, 3), (4, 5)] {
            let cell = CellCoord::new(x, y);
            assert!(map.set(
                cell,
                Some(RoomInstance {
                    cell,
                    definition: RoomDefinitionKey::new(area, 7),
                })
            ));
        }
        WorldData::new(area, map)
    }

    #[test]
    fn project_world_map_keeps_only_explored_instances_in_row_major_order() {
        let mut world = world_with_cells();
        world.mark_explored(CellCoord::new(4, 5));
        world.mark_explored(CellCoord::new(2, 3));
        world.mark_explored(CellCoord::new(9, 9)); // 无实例格：被 WorldData 忽略
        let projection = project_world_map(&world, Some(CellCoord::new(4, 5)));
        assert_eq!(projection.area, world.area);
        assert!(!projection.fallback);
        assert_eq!(projection.explored, vec![MapCell::new(2, 3), MapCell::new(4, 5)]);
        assert_eq!(projection.current, Some(MapCell::new(4, 5)));
        assert!(projection.is_current(MapCell::new(4, 5)));
        assert!(projection.is_explored(MapCell::new(2, 3)));
        assert!(!projection.is_visible(MapCell::new(3, 3)));
    }

    #[test]
    fn project_world_map_marks_empty_grid_as_fallback_and_ignores_unknown_current() {
        let area = AreaId::from_raw(2);
        let world = WorldData::empty(area);
        let projection = project_world_map(&world, Some(CellCoord::new(0, 0)));
        assert!(projection.fallback);
        assert!(projection.explored.is_empty());
        assert_eq!(projection.current, None);
        assert!(!projection.is_visible(MapCell::new(0, 0)));
    }
}
