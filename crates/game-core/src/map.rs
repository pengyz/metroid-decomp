// 世界图格到房间号的查询（原版 `GetRoomNum`）。
//
// 独立于 `world`（世界状态容器）与 `scroll`（滚屏运行时），避免两个模块互相依赖；
// 原路径仍由 `world` 模块重导出。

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

// ---- 自 game-engine 合并（D0.1）：小地图投影 ----
// 小地图投影：每区域 32×32 已探索位图 → 显示用已探索格集合。
//
// 地图语义对齐 MZM：每个区域只有一张 32×32 已访问位图（`Minimap`）与当前位置；
// 不引入房间定义/房间实例/世界网格等中间抽象。本模块不读取 ROM、不复制 MZM 数据，
// 也不修改地形/房间布局。显示语义为二态（已探索/未探索）加当前格高亮。

use game_domain::ids::AreaId;
use game_domain::world::{MapCell, Minimap};

/// 地图格网格边长（与 MZM `MINIMAP_SIZE=32` 的信息架构一致；不复制其数据）。
pub const MAP_GRID: u16 = 32;

/// 一个区域的小地图投影：已探索屏幕格 + 当前屏幕格。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapProjection {
    /// 投影所属区域。
    pub area: AreaId,
    /// 已探索的屏幕格（行优先，去重）。
    pub explored: Vec<MapCell>,
    /// 当前屏幕格（若提供）。
    pub current: Option<MapCell>,
}

impl MapProjection {
    /// 该格是否已探索。
    #[must_use]
    pub fn is_explored(&self, cell: MapCell) -> bool {
        self.explored.contains(&cell)
    }

    /// 该格是否为当前格。
    #[must_use]
    pub fn is_current(&self, cell: MapCell) -> bool {
        self.current == Some(cell)
    }

    /// 该格在显示时应被点亮（已探索或当前格；当前格即使尚未记入已探索也要高亮）。
    #[must_use]
    pub fn is_visible(&self, cell: MapCell) -> bool {
        self.is_explored(cell) || self.is_current(cell)
    }
}

/// 把小地图位图投影为某区域的显示模型。
///
/// `explored` 直接取该区域位图中所有已置位屏幕格（行优先）；`current` 由调用方给出。
#[must_use]
pub fn project_minimap(minimap: &Minimap, area: AreaId, current: Option<MapCell>) -> MapProjection {
    MapProjection {
        area,
        explored: minimap.cells(area).collect(),
        current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_cell(x: u16, y: u16) -> MapCell {
        MapCell::new(x, y)
    }

    #[test]
    fn projection_keeps_only_explored_cells_for_the_area() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(1);
        minimap.mark(area, assert_cell(3, 4));
        minimap.mark(AreaId::from_raw(2), assert_cell(3, 4));
        let p = project_minimap(&minimap, area, None);
        assert_eq!(p.area, area);
        assert_eq!(p.explored, vec![assert_cell(3, 4)]);
        assert!(p.is_explored(assert_cell(3, 4)));
        assert!(!p.is_explored(assert_cell(4, 4)));
        assert!(p.current.is_none());
        assert!(p.is_visible(assert_cell(3, 4)));
        assert!(!p.is_visible(assert_cell(4, 4)));
    }

    #[test]
    fn projection_highlights_current_even_before_it_is_marked_explored() {
        let minimap = Minimap::new();
        let area = AreaId::from_raw(1);
        let p = project_minimap(&minimap, area, Some(assert_cell(4, 4)));
        assert!(p.explored.is_empty());
        assert_eq!(p.current, Some(assert_cell(4, 4)));
        assert!(p.is_current(assert_cell(4, 4)));
        assert!(p.is_visible(assert_cell(4, 4)));
    }

    #[test]
    fn projection_of_empty_minimap_is_empty() {
        let minimap = Minimap::new();
        for area in 0..8u8 {
            let p = project_minimap(&minimap, AreaId::from_raw(area), None);
            assert!(p.explored.is_empty());
            assert!(p.current.is_none());
            assert!(!p.is_visible(assert_cell(0, 0)));
        }
    }

    #[test]
    fn projection_current_can_be_unexplored_cell() {
        let minimap = Minimap::new();
        let p = project_minimap(&minimap, AreaId::from_raw(0), Some(assert_cell(31, 31)));
        assert!(p.explored.is_empty());
        assert!(p.is_current(assert_cell(31, 31)));
        assert!(p.is_visible(assert_cell(31, 31)));
        assert!(!p.is_explored(assert_cell(31, 31)));
    }

    #[test]
    fn projection_full_area_has_1024_cells() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(4);
        for y in 0..32u16 {
            for x in 0..32u16 {
                minimap.mark(area, assert_cell(x, y));
            }
        }
        let p = project_minimap(&minimap, area, Some(assert_cell(5, 5)));
        assert_eq!(p.explored.len(), 1024);
        assert!(p.is_explored(assert_cell(31, 31)));
        assert!(p.is_explored(assert_cell(0, 0)));
    }

    #[test]
    fn projection_current_is_some_only_when_requested() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(1);
        minimap.mark(area, assert_cell(2, 2));
        let p = project_minimap(&minimap, area, None);
        assert!(p.current.is_none());
        assert!(!p.is_current(assert_cell(2, 2)));
        assert!(p.is_visible(assert_cell(2, 2)));
    }

    #[test]
    fn projection_is_row_major_for_explored_cells() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(1);
        minimap.mark(area, assert_cell(4, 5));
        minimap.mark(area, assert_cell(2, 3));
        let p = project_minimap(&minimap, area, Some(assert_cell(4, 5)));
        assert_eq!(p.explored, vec![assert_cell(2, 3), assert_cell(4, 5)]);
    }

    #[test]
    fn projection_ignores_other_area_cells() {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(1);
        minimap.mark(area, assert_cell(1, 0));
        minimap.mark(area, assert_cell(1, 1));
        minimap.mark(AreaId::from_raw(2), assert_cell(3, 3));
        let p = project_minimap(&minimap, area, Some(assert_cell(1, 1)));
        assert_eq!(p.explored, vec![assert_cell(1, 0), assert_cell(1, 1)]);
        assert_eq!(p.current, Some(assert_cell(1, 1)));
        assert!(!p.is_visible(assert_cell(3, 3)));
    }
}
