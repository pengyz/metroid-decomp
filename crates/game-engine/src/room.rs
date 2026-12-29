//! 房间定义/实例与区域地图网格（语义层，规则无关）。
//!
//! `RoomDefinition` 是布局模板（同一房号可被多个屏幕格复用）；
//! `RoomInstance` 是地图网格上的一个屏幕实例，指向其定义。
//! `AreaMapGrid` 是按 32×32 世界格组织的房间实例表；
//! `WorldData` 把某区域的地图网格与已探索格集合放在一起。

use game_domain::ids::{AreaId, RoomKey};
use game_domain::room::RoomLayout;
use game_domain::world::MapCell;

/// 地图网格边长（与 MZM `MINIMAP_SIZE=32` 的信息架构一致；不复制其数据）。
pub const AREA_MAP_GRID_SIZE: u8 = 32;

/// 房间定义身份：区域 + 区域内房号（布局模板的键）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoomDefinitionKey {
    /// 所属区域。
    pub area: AreaId,
    /// 区域内房间序号（模板编号）。
    pub index: u8,
}

impl RoomDefinitionKey {
    /// 构造定义键。
    #[must_use]
    pub const fn new(area: AreaId, index: u8) -> Self {
        Self { area, index }
    }

    /// 从 `RoomKey` 取定义键（同一 `(area, index)`）。
    #[must_use]
    pub const fn from_room_key(key: RoomKey) -> Self {
        Self {
            area: key.area,
            index: key.index,
        }
    }
}

/// 房间定义：布局模板（同一定义可被多个屏幕实例引用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomDefinition {
    /// 定义键。
    pub key: RoomDefinitionKey,
    /// 布局模板。
    pub layout: RoomLayout,
}

/// 地图网格坐标（屏幕格，每区 32×32 内）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CellCoord {
    /// 横向格号。
    pub map_x: u8,
    /// 纵向格号。
    pub map_y: u8,
}

impl CellCoord {
    /// 构造网格坐标。
    #[must_use]
    pub const fn new(map_x: u8, map_y: u8) -> Self {
        Self { map_x, map_y }
    }

    /// 转为领域层的世界格坐标（无损：`u8` 提升为 `u16`）。
    #[must_use]
    pub const fn to_world_cell(self) -> MapCell {
        MapCell::new(self.map_x as u16, self.map_y as u16)
    }

    /// 由领域层世界格坐标转换（超出 `u8` 范围的坐标返回 `None`）。
    #[must_use]
    pub fn from_world_cell(cell: MapCell) -> Option<Self> {
        let x = u8::try_from(cell.x).ok()?;
        let y = u8::try_from(cell.y).ok()?;
        Some(Self { map_x: x, map_y: y })
    }
}

/// 地图网格上的一个屏幕实例：该格被哪个房间定义占据。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoomInstance {
    /// 所在网格坐标。
    pub cell: CellCoord,
    /// 指向的房间定义键。
    pub definition: RoomDefinitionKey,
}

/// 某区域的世界地图网格：32×32 格，每格可选一个屏幕实例。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaMapGrid {
    /// 网格宽度（格数）。
    pub width: u8,
    /// 网格高度（格数）。
    pub height: u8,
    /// row-major 实例表（`width * height` 项，空位为 `None`）。
    pub cells: Vec<Option<RoomInstance>>,
}

impl AreaMapGrid {
    /// 新建空网格（`width`×`height`，全部为 `None`）。
    ///
    /// 区域世界图网格边长上限为 [`AREA_MAP_GRID_SIZE`]（32）：行位图
    /// [`Explored`] 每行用 `u32` 存 bit，超过 32 格无法表示。
    #[must_use]
    pub fn new(width: u8, height: u8) -> Self {
        assert!(
            width <= AREA_MAP_GRID_SIZE && height <= AREA_MAP_GRID_SIZE,
            "区域地图网格边长不能超过 {AREA_MAP_GRID_SIZE}：{width}x{height}"
        );
        let len = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            cells: vec![None; len],
        }
    }

    /// 默认 32×32 空网格。
    #[must_use]
    pub fn empty() -> Self {
        Self::new(AREA_MAP_GRID_SIZE, AREA_MAP_GRID_SIZE)
    }

    /// 网格坐标是否在边界内。
    #[must_use]
    pub fn contains(&self, cell: CellCoord) -> bool {
        cell.map_x < self.width && cell.map_y < self.height
    }

    fn index(&self, cell: CellCoord) -> Option<usize> {
        if !self.contains(cell) {
            return None;
        }
        Some(usize::from(cell.map_y) * usize::from(self.width) + usize::from(cell.map_x))
    }

    /// 读某格的屏幕实例（越界或空格返回 `None`）。
    #[must_use]
    pub fn cell(&self, cell: CellCoord) -> Option<&RoomInstance> {
        self.index(cell).and_then(|index| self.cells[index].as_ref())
    }

    /// 写入某格的屏幕实例（越界返回 `false` 且不修改）。
    pub fn set(&mut self, cell: CellCoord, instance: Option<RoomInstance>) -> bool {
        let Some(index) = self.index(cell) else {
            return false;
        };
        self.cells[index] = instance;
        true
    }

    /// 是否没有任何实例。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(Option::is_none)
    }

    /// 遍历所有非空实例（row-major 顺序）。
    pub fn instances(&self) -> impl Iterator<Item = &RoomInstance> {
        self.cells.iter().filter_map(Option::as_ref)
    }
}

/// 屏幕级探索位图：每格 1 bit，按行存为 `u32`（每行最多 32 格，与 MZM 行位图可比）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explored {
    width: u8,
    height: u8,
    rows: Vec<u32>,
}

impl Explored {
    /// 新建空位图（`width`×`height`，`width` 不超过 32）。
    #[must_use]
    pub fn new(width: u8, height: u8) -> Self {
        debug_assert!(width <= 32, "行位图每行最多 32 格");
        Self {
            width,
            height,
            rows: vec![0; usize::from(height)],
        }
    }

    /// 位图宽度（格数）。
    #[must_use]
    pub fn width(&self) -> u8 {
        self.width
    }

    /// 位图高度（格数）。
    #[must_use]
    pub fn height(&self) -> u8 {
        self.height
    }

    /// 某格是否已探索（越界返回 `false`）。
    #[must_use]
    pub fn contains(&self, cell: CellCoord) -> bool {
        if cell.map_x >= self.width || cell.map_y >= self.height {
            return false;
        }
        let row = usize::from(cell.map_y);
        self.rows[row] & (1u32 << cell.map_x) != 0
    }

    /// 标记某格已探索（幂等；越界忽略）。返回是否为新标记。
    pub fn mark(&mut self, cell: CellCoord) -> bool {
        if cell.map_x >= self.width || cell.map_y >= self.height {
            return false;
        }
        let row = usize::from(cell.map_y);
        let bit = 1u32 << cell.map_x;
        let was_set = self.rows[row] & bit != 0;
        self.rows[row] |= bit;
        !was_set
    }

    /// 是否没有任何已探索格。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.iter().all(|row| *row == 0)
    }

    /// 按行位图（每项一行的 32-bit 字；低位对应较小 `map_x`）。
    #[must_use]
    pub fn rows(&self) -> &[u32] {
        &self.rows
    }

    /// 遍历所有已探索格（row-major 顺序）。
    pub fn cells(&self) -> impl Iterator<Item = CellCoord> + '_ {
        self.rows.iter().enumerate().flat_map(move |(y, row)| {
            let mut bits = *row;
            let mut x: u8 = 0;
            let mut out = Vec::new();
            while bits != 0 && x < self.width {
                if bits & 1 != 0 {
                    out.push(CellCoord::new(x, y as u8));
                }
                bits >>= 1;
                x += 1;
            }
            out.into_iter()
        })
    }
}

/// 某区域的世界数据：地图网格 + 已探索的屏幕格位图。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldData {
    /// 所属区域。
    pub area: AreaId,
    /// 该区域的地图网格。
    pub map: AreaMapGrid,
    /// 已探索的屏幕格位图。
    pub explored: Explored,
}

impl WorldData {
    /// 新建世界数据：给定地图网格，探索位图为空。
    #[must_use]
    pub fn new(area: AreaId, map: AreaMapGrid) -> Self {
        let explored = Explored::new(map.width, map.height);
        Self { area, map, explored }
    }

    /// 新建立即有 32×32 空网格的世界数据。
    #[must_use]
    pub fn empty(area: AreaId) -> Self {
        Self::new(area, AreaMapGrid::empty())
    }

    /// 该格是否已探索。
    #[must_use]
    pub fn is_explored(&self, cell: CellCoord) -> bool {
        self.explored.contains(cell)
    }

    /// 标记某格已探索（幂等；越界格忽略）。
    pub fn mark_explored(&mut self, cell: CellCoord) {
        if self.map.contains(cell) {
            self.explored.mark(cell);
        }
    }

    /// 当前是否没有任何已探索格。
    #[must_use]
    pub fn explored_is_empty(&self) -> bool {
        self.explored.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::room::RoomLayout;

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 32,
            rows: 30,
            cells: Vec::new(),
            palette: 0,
        }
    }

    #[test]
    fn area_map_grid_stores_instances_per_cell() {
        let area = AreaId::from_raw(1);
        let key = RoomDefinitionKey::new(area, 7);
        let cell = CellCoord::new(5, 9);
        let instance = RoomInstance { cell, definition: key };
        let mut grid = AreaMapGrid::empty();
        assert!(grid.is_empty());
        assert!(grid.set(cell, Some(instance)));
        assert_eq!(grid.cell(cell), Some(&instance));
        assert_eq!(grid.instances().count(), 1);
        assert_eq!(grid.width, AREA_MAP_GRID_SIZE);
        assert_eq!(grid.height, AREA_MAP_GRID_SIZE);
    }

    #[test]
    fn empty_cell_is_none_and_out_of_bounds_is_rejected() {
        let mut grid = AreaMapGrid::new(4, 3);
        assert_eq!(grid.cell(CellCoord::new(0, 0)), None);
        assert!(grid.set(CellCoord::new(3, 2), None));
        let out = CellCoord::new(4, 0);
        assert!(!grid.set(
            out,
            Some(RoomInstance {
                cell: out,
                definition: RoomDefinitionKey::new(AreaId::from_raw(0), 1),
            })
        ));
        assert_eq!(grid.cell(CellCoord::new(9, 9)), None);
        assert!(!grid.contains(CellCoord::new(4, 3)));
        assert!(grid.contains(CellCoord::new(3, 2)));
    }

    #[test]
    fn world_data_starts_empty() {
        let area = AreaId::from_raw(2);
        let world = WorldData::empty(area);
        assert_eq!(world.area, area);
        assert!(world.map.is_empty());
        assert!(world.explored_is_empty());
        assert!(!world.is_explored(CellCoord::new(0, 0)));
    }

    #[test]
    fn mark_explored_is_idempotent_and_bounded_by_grid() {
        let area = AreaId::from_raw(2);
        let mut world = WorldData::new(area, AreaMapGrid::new(4, 4));
        let cell = CellCoord::new(3, 3);
        assert!(world.explored.mark(cell));
        assert!(!world.explored.mark(cell), "重复标记幂等");
        assert!(world.is_explored(cell));
        world.mark_explored(CellCoord::new(4, 0));
        assert_eq!(world.explored.cells().count(), 1, "越界格不进入探索位图");
    }

    #[test]
    fn explored_bitmap_layout_is_one_bit_per_cell() {
        let mut explored = Explored::new(32, 32);
        assert!(explored.is_empty());
        assert!(!explored.contains(CellCoord::new(31, 31)));
        assert!(explored.mark(CellCoord::new(0, 0)));
        assert!(explored.mark(CellCoord::new(31, 0)));
        assert!(explored.mark(CellCoord::new(5, 31)));
        assert_eq!(explored.rows()[0], 1u32 | (1u32 << 31));
        assert_eq!(explored.rows()[1], 0);
        assert_eq!(explored.rows()[31], 1u32 << 5);
        assert_eq!(explored.rows().len(), 32);
        assert_eq!(
            explored.cells().collect::<Vec<_>>(),
            vec![CellCoord::new(0, 0), CellCoord::new(31, 0), CellCoord::new(5, 31)]
        );
        // 32×32 边界：四角 + 最外侧坐标可标记，越界不可。
        for cell in [CellCoord::new(0, 31), CellCoord::new(31, 31), CellCoord::new(31, 1)] {
            assert!(explored.mark(cell));
            assert!(explored.contains(cell));
        }
        assert!(!explored.mark(CellCoord::new(32, 0)));
        assert!(!explored.mark(CellCoord::new(0, 32)));
        assert!(!explored.contains(CellCoord::new(32, 0)));
        assert!(!explored.contains(CellCoord::new(0, 32)));
    }

    #[test]
    fn cell_coord_round_trips_world_cell() {
        let cell = CellCoord::new(31, 17);
        let world = cell.to_world_cell();
        assert_eq!(world, MapCell::new(31, 17));
        assert_eq!(CellCoord::from_world_cell(world), Some(cell));
        assert_eq!(CellCoord::from_world_cell(MapCell::new(256, 0)), None);
    }

    #[test]
    #[should_panic(expected = "区域地图网格边长不能超过 32")]
    fn area_map_grid_rejects_more_than_world_map_size() {
        let _ = AreaMapGrid::new(AREA_MAP_GRID_SIZE + 1, AREA_MAP_GRID_SIZE);
    }

    #[test]
    fn room_definition_keeps_key_and_layout() {
        let area = AreaId::from_raw(3);
        let key = RoomDefinitionKey::new(area, 12);
        let definition = RoomDefinition { key, layout: layout() };
        assert_eq!(definition.key, key);
        assert_eq!(definition.layout.columns, 32);
        assert_eq!(RoomDefinitionKey::from_room_key(RoomKey::new(area, 12)), key);
    }
}
