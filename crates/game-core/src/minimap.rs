//! 小地图投影：每区 32×32 已探索位图 → 显示用格集合（D0.1 自 game-engine 并入）。
//!
//! 地图语义对齐 MZM：每区一张 32×32 已访问位图（`Minimap`）与当前位置；本模块不读取 ROM、
//! 不复制 MZM 数据，也不修改地形/房间布局。显示语义为二态（已探索/未探索）加当前格高亮。

// 每个区域只有一张 32×32 已访问位图（`Minimap`）与当前位置；本模块不读取 ROM、
// 不复制 MZM 数据，也不修改地形/房间布局。显示语义为二态（已探索/未探索）加当前格高亮。

use crate::ids::AreaId;
use crate::world::{MapCell, Minimap};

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
