//! 现代地图投影：把内容包的房间图与已探索位图投影为“房间语义”地图。
//!
//! 一个房间组 = 通过 `RoomGraph::open_edges` 连通、相邻格之间没有门边且共享边界存在
//! 可通行 tile 对的屏幕格集合；门、电梯和跨区连接断开房间组。区域名称、特殊房（起点/电梯/Boss/存档/地图/道具）
//! 与已获道具计数由内容包和 `Progress` 派生；这里不读 ROM，也不依赖呈现层。

use std::collections::{HashMap, HashSet};

use crate::ability::AbilitySet;
use crate::content::{ContentPack, ModernObject, RoomObject, RoomType};
use crate::ids::AreaId;
use crate::progress::Progress;
use crate::scroll::ScrollDirection;
use crate::world::{MapCell, Minimap};

/// 现代地图每格边长（像素）；HUD 与暂停地图共用。
pub const MODERN_MAP_CELL_PX: u16 = 16;
/// 能力总位数（用于 UI 的已获能力计数）。
pub const ABILITY_TOTAL: u8 = 9;

/// Enemy `special_attributes` bit 6 marks a boss encounter.
const BOSS_SPECIAL_ATTRIBUTE: u8 = 64;

/// 房间组的显示类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapRoomKind {
    Normal,
    Start,
    Elevator,
    Boss,
    Save,
    Map,
    Item,
}

impl MapRoomKind {
    /// 特殊房标记字符；普通房为空。
    #[must_use]
    pub const fn marker(self) -> &'static str {
        match self {
            Self::Normal => "",
            Self::Start => "S",
            Self::Elevator => "E",
            Self::Boss => "B",
            Self::Save => "R",
            Self::Map => "M",
            Self::Item => "I",
        }
    }
}

/// 一个房间组的投影。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModernMapRoom {
    /// 房间组覆盖的屏幕格（行优先）。
    pub cells: Vec<MapCell>,
    /// 至少有一格已探索（或当前位于该组）即视为已探索。
    pub explored: bool,
    /// 隐藏房间（道具房）；未探索时不显示。
    pub hidden: bool,
    /// 房间类别。
    pub kind: MapRoomKind,
    /// 当前所在房间组。
    pub current: bool,
    /// 特殊房标记的精确地图格；普通房为空。
    pub marker: Option<MapCell>,
}

impl ModernMapRoom {
    /// 该组是否包含指定屏幕格。
    #[must_use]
    pub fn contains(&self, cell: MapCell) -> bool {
        self.cells.contains(&cell)
    }

    /// 用于绘制特殊房标记的代表格。
    #[must_use]
    pub fn marker_cell(&self) -> Option<MapCell> {
        self.marker
    }

    /// 该组是否应在当前地图上显示（隐藏且未探索的房间不显示）。
    #[must_use]
    pub fn visible(&self) -> bool {
        self.explored || !self.hidden
    }
}

/// 现代地图投影。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModernMapProjection {
    /// 区域。
    pub area: AreaId,
    /// 区域显示名（内容包 authored）。
    pub area_name: String,
    /// 房间组。
    pub rooms: Vec<ModernMapRoom>,
    /// 当前屏幕格。
    pub current: Option<MapCell>,
    /// 已获得能量罐数。
    pub energy_tanks: u8,
    /// 已获得导弹罐数。
    pub missile_tanks: u8,
    /// 已获得能力。
    pub abilities: AbilitySet,
}

impl ModernMapProjection {
    /// 当前区域某格所属的房间组。
    #[must_use]
    pub fn room_at(&self, cell: MapCell) -> Option<&ModernMapRoom> {
        self.rooms.iter().find(|room| room.contains(cell))
    }

    /// 当前所在房间组。
    #[must_use]
    pub fn current_room(&self) -> Option<&ModernMapRoom> {
        self.rooms.iter().find(|room| room.current)
    }

    /// 已获能力数量。
    #[must_use]
    pub fn ability_count(&self) -> u8 {
        u8::try_from(self.abilities.bits().count_ones()).unwrap_or(ABILITY_TOTAL)
    }
}

/// 由进度与内容包投影现代地图。
#[must_use]
pub fn project_modern_map(
    pack: &ContentPack,
    progress: &Progress,
    area: AreaId,
    current: Option<MapCell>,
) -> Option<ModernMapProjection> {
    let mut projection = project_internal(pack, &progress.minimap, area, current)?;
    projection.energy_tanks = progress.energy_tanks;
    projection.missile_tanks = progress.missile_tanks;
    projection.abilities = progress.abilities;
    Some(projection)
}

/// 某屏幕格所属房间组的全部屏幕格（进入房间后写探索记录用）。
#[must_use]
pub fn room_cells_for_cell(pack: &ContentPack, area: AreaId, cell: MapCell) -> Vec<MapCell> {
    let minimap = Minimap::new();
    project_internal(pack, &minimap, area, Some(cell))
        .and_then(|projection| projection.room_at(cell).map(|room| room.cells.clone()))
        .unwrap_or_else(|| vec![cell])
}

fn project_internal(
    pack: &ContentPack,
    minimap: &Minimap,
    area: AreaId,
    current: Option<MapCell>,
) -> Option<ModernMapProjection> {
    let area_def = pack.areas.iter().find(|definition| definition.area == area)?;
    let grid = pack.grids.iter().find(|grid| grid.area == area)?;

    let mut cells = Vec::new();
    let mut cell_room: HashMap<MapCell, u8> = HashMap::new();
    let mut cell_specials: HashMap<MapCell, &crate::content::CellSpecials> = HashMap::new();
    for cell in &grid.cells {
        let Some(instance) = cell.instance.as_ref() else {
            continue;
        };
        let map_cell = MapCell::new(u16::from(instance.cell.map_x), u16::from(instance.cell.map_y));
        cells.push(map_cell);
        cell_room.insert(map_cell, instance.room.index);
        cell_specials.insert(map_cell, &instance.specials);
    }
    if cells.is_empty() {
        return None;
    }
    cells.sort();
    let index: HashMap<MapCell, usize> = cells.iter().enumerate().map(|(i, cell)| (*cell, i)).collect();

    let mut parent: Vec<usize> = (0..cells.len()).collect();
    fn find(parent: &mut [usize], mut value: usize) -> usize {
        while parent[value] != value {
            parent[value] = parent[parent[value]];
            value = parent[value];
        }
        value
    }
    fn union(parent: &mut [usize], left: usize, right: usize) {
        let left = find(parent, left);
        let right = find(parent, right);
        if left != right {
            parent[right] = left;
        }
    }

    let elevator_cells = elevator_cells(pack, area);
    let boss_canonical = boss_canonical_cells(pack, area, grid);
    let mut break_pairs: HashSet<(MapCell, MapCell)> = HashSet::new();
    for edge in &pack.graph.door_edges {
        if edge.source.area != area {
            continue;
        }
        let Some(target) = edge.target else { continue };
        if target.area != area {
            continue;
        }
        let source = MapCell::new(u16::from(edge.source.map_x), u16::from(edge.source.map_y));
        let target = MapCell::new(u16::from(target.map_x), u16::from(target.map_y));
        if index.contains_key(&source) && index.contains_key(&target) {
            break_pairs.insert((source, target));
            break_pairs.insert((target, source));
        }
    }
    for edge in &pack.graph.elevator_edges {
        if edge.source.area != area {
            continue;
        }
        let Some(target) = edge.target else { continue };
        if target.area != area {
            continue;
        }
        let source = MapCell::new(u16::from(edge.source.map_x), u16::from(edge.source.map_y));
        let target = MapCell::new(u16::from(target.map_x), u16::from(target.map_y));
        if index.contains_key(&source) && index.contains_key(&target) {
            break_pairs.insert((source, target));
            break_pairs.insert((target, source));
        }
    }
    for edge in &pack.graph.open_edges {
        if edge.source.area != area {
            continue;
        }
        let Some(target) = edge.target else { continue };
        if target.area != area {
            continue;
        }
        let source = MapCell::new(u16::from(edge.source.map_x), u16::from(edge.source.map_y));
        let target = MapCell::new(u16::from(target.map_x), u16::from(target.map_y));
        let (Some(&source_index), Some(&target_index)) = (index.get(&source), index.get(&target)) else {
            continue;
        };
        if break_pairs.contains(&(source, target)) {
            continue;
        }
        if elevator_cells.contains(&source) || elevator_cells.contains(&target) {
            continue;
        }
        if !open_edge_connected(pack, area, &cell_room, source, target, edge.direction) {
            continue;
        }
        union(&mut parent, source_index, target_index);
    }

    let mut group_cells: HashMap<usize, Vec<MapCell>> = HashMap::new();
    for (i, cell) in cells.iter().enumerate() {
        let root = find(&mut parent, i);
        group_cells.entry(root).or_default().push(*cell);
    }

    let mut rooms = Vec::with_capacity(group_cells.len());
    for mut group in group_cells.into_values() {
        group.sort();
        let room_indices: HashSet<u8> = group.iter().filter_map(|cell| cell_room.get(cell).copied()).collect();
        let mut kind = MapRoomKind::Normal;
        let mut found_boss = false;
        let mut found_elevator = false;
        let mut found_start = false;
        let mut found_save = false;
        let mut found_map = false;
        let mut found_item = false;
        let mut start_marker = None;
        let mut elevator_marker = None;
        let mut boss_marker = None;
        let mut save_marker = None;
        let mut map_marker = None;
        let mut item_marker = None;
        for index in &room_indices {
            if let Some(definition) = pack.room(crate::ids::RoomKey::new(area, *index)) {
                match definition.room_type {
                    RoomType::Save => found_save = true,
                    RoomType::Map => found_map = true,
                    _ => {}
                }
                for object in &definition.modern_objects {
                    match object {
                        ModernObject::SaveStation { .. } => found_save = true,
                        ModernObject::MapStation { .. } => found_map = true,
                    }
                }
            }
            if let Some(canonical) = boss_canonical.get(index) {
                if group.contains(canonical) {
                    found_boss = true;
                    boss_marker = Some(*canonical);
                }
            }
        }
        for cell in &group {
            if let Some(specials) = cell_specials.get(cell) {
                if !specials.power_ups.is_empty() {
                    found_item = true;
                    item_marker.get_or_insert(*cell);
                }
                if specials
                    .tourian
                    .iter()
                    .any(|spawn| matches!(spawn, crate::content::TourianSpawn::MotherBrain))
                {
                    found_boss = true;
                    boss_marker.get_or_insert(*cell);
                }
            }
            if elevator_cells.contains(cell) {
                found_elevator = true;
                elevator_marker.get_or_insert(*cell);
            }
            if let Some(index) = cell_room.get(cell) {
                if let Some(definition) = pack.room(crate::ids::RoomKey::new(area, *index)) {
                    match definition.room_type {
                        RoomType::Save => {
                            found_save = true;
                            save_marker.get_or_insert(*cell);
                        }
                        RoomType::Map => {
                            found_map = true;
                            map_marker.get_or_insert(*cell);
                        }
                        _ => {}
                    }
                    for object in &definition.modern_objects {
                        match object {
                            ModernObject::SaveStation { .. } => {
                                found_save = true;
                                save_marker.get_or_insert(*cell);
                            }
                            ModernObject::MapStation { .. } => {
                                found_map = true;
                                map_marker.get_or_insert(*cell);
                            }
                        }
                    }
                }
            }
        }
        let start_cell = MapCell::new(u16::from(area_def.start_cell.0), u16::from(area_def.start_cell.1));
        if group.contains(&start_cell) {
            found_start = true;
            start_marker = Some(start_cell);
        }
        if found_boss {
            kind = MapRoomKind::Boss;
        } else if found_elevator {
            kind = MapRoomKind::Elevator;
        } else if found_start {
            kind = MapRoomKind::Start;
        } else if found_save {
            kind = MapRoomKind::Save;
        } else if found_map {
            kind = MapRoomKind::Map;
        } else if found_item {
            kind = MapRoomKind::Item;
        }
        // NES 没有独立的隐藏房元数据；本切片把非 Start 的特殊物品房定义为“隐藏房”。
        let hidden = found_item && !found_start;
        let marker = match kind {
            MapRoomKind::Start => start_marker,
            MapRoomKind::Elevator => elevator_marker,
            MapRoomKind::Boss => boss_marker.or_else(|| group.first().copied()),
            MapRoomKind::Save => save_marker,
            MapRoomKind::Map => map_marker,
            MapRoomKind::Item => item_marker,
            MapRoomKind::Normal => None,
        };
        let is_current = current.is_some_and(|cell| group.contains(&cell));
        let explored = is_current
            || group
                .iter()
                .any(|cell| minimap.is_explored(area, MapCell::new(cell.x, cell.y)));
        rooms.push(ModernMapRoom {
            cells: group,
            explored,
            hidden,
            kind,
            current: is_current,
            marker,
        });
    }
    rooms.sort_by_key(|room| room.cells.first().copied());

    Some(ModernMapProjection {
        area,
        area_name: area_def.name.trim().to_owned(),
        rooms,
        current,
        energy_tanks: 0,
        missile_tanks: 0,
        abilities: AbilitySet::empty(),
    })
}

fn open_edge_connected(
    pack: &ContentPack,
    area: AreaId,
    cell_room: &HashMap<MapCell, u8>,
    source: MapCell,
    target: MapCell,
    direction: ScrollDirection,
) -> bool {
    let (Some(source_room), Some(target_room)) = (
        cell_room
            .get(&source)
            .and_then(|index| pack.room(crate::ids::RoomKey::new(area, *index))),
        cell_room
            .get(&target)
            .and_then(|index| pack.room(crate::ids::RoomKey::new(area, *index))),
    ) else {
        return false;
    };
    let source_width = usize::from(source_room.width_tiles);
    let source_height = usize::from(source_room.height_tiles);
    let target_width = usize::from(target_room.width_tiles);
    let target_height = usize::from(target_room.height_tiles);
    match direction {
        ScrollDirection::Right | ScrollDirection::Left => {
            let (source_column, target_column) = if direction == ScrollDirection::Right {
                (source_width.saturating_sub(1), 0)
            } else {
                (0, target_width.saturating_sub(1))
            };
            (0..source_height.min(target_height)).any(|row| {
                let source_tile = source_room.tiles.get(row * source_width + source_column);
                let target_tile = target_room.tiles.get(row * target_width + target_column);
                matches!((source_tile, target_tile), (Some(left), Some(right)) if left.passable && right.passable)
            })
        }
        ScrollDirection::Down | ScrollDirection::Up => {
            let (source_row, target_row) = if direction == ScrollDirection::Down {
                (source_height.saturating_sub(1), 0)
            } else {
                (0, target_height.saturating_sub(1))
            };
            (0..source_width.min(target_width)).any(|column| {
                let source_tile = source_room.tiles.get(source_row * source_width + column);
                let target_tile = target_room.tiles.get(target_row * target_width + column);
                matches!((source_tile, target_tile), (Some(left), Some(right)) if left.passable && right.passable)
            })
        }
    }
}

fn boss_canonical_cells(pack: &ContentPack, area: AreaId, grid: &crate::content::AreaMapGrid) -> HashMap<u8, MapCell> {
    let mut canonical = HashMap::new();
    for map_cell in &grid.cells {
        let Some(instance) = map_cell.instance.as_ref() else {
            continue;
        };
        let index = instance.room.index;
        if canonical.contains_key(&index) {
            continue;
        }
        let is_boss = pack
            .room(crate::ids::RoomKey::new(area, index))
            .is_some_and(|definition| {
                definition.objects.iter().any(|object| {
                    matches!(
                        object,
                        RoomObject::Enemy(enemy) if enemy.special_attributes & BOSS_SPECIAL_ATTRIBUTE != 0
                    )
                })
            });
        if is_boss {
            canonical.insert(
                index,
                MapCell::new(u16::from(instance.cell.map_x), u16::from(instance.cell.map_y)),
            );
        }
    }
    canonical
}

fn elevator_cells(pack: &ContentPack, area: AreaId) -> HashSet<MapCell> {
    let mut cells = HashSet::new();
    for edge in &pack.graph.elevator_edges {
        if edge.source.area == area {
            cells.insert(MapCell::new(u16::from(edge.source.map_x), u16::from(edge.source.map_y)));
        }
        if let Some(target) = edge.target {
            if target.area == area {
                cells.insert(MapCell::new(u16::from(target.map_x), u16::from(target.map_y)));
            }
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::installed_content_pack;

    fn projection() -> ModernMapProjection {
        let pack = installed_content_pack().expect("test content pack");
        project_modern_map(&pack, &Progress::new(), AreaId::from_raw(0), Some(MapCell::new(3, 14))).expect("projection")
    }

    #[test]
    fn projection_groups_cells_and_marks_current_room() {
        let projection = projection();
        assert!(!projection.area_name.is_empty());
        assert!(projection.rooms.len() > 1);
        let current = projection.current_room().expect("current room");
        assert!(current.current);
        assert!(current.contains(MapCell::new(3, 14)));
        assert!(current.cells.len() > 1, "open-edge grouping should merge cells");
    }

    #[test]
    fn projection_groups_open_edges_with_passable_border() {
        let projection = projection();
        let current = projection.current_room().expect("current room");
        assert_eq!(
            current.cells,
            vec![
                MapCell::new(2, 14),
                MapCell::new(3, 14),
                MapCell::new(4, 14),
                MapCell::new(5, 14),
            ],
            "rooms merge only across a passable shared border"
        );
        assert_eq!(current.kind, MapRoomKind::Start);
        assert!(
            !current.hidden,
            "the start room contains a power-up but is not a hidden item room"
        );
        assert_eq!(current.marker_cell(), Some(MapCell::new(3, 14)));
        assert!(current.visible(), "the start room is visible before exploration");
    }

    #[test]
    fn solid_room_border_does_not_merge() {
        let pack = installed_content_pack().expect("test content pack");
        let area = AreaId::from_raw(0);
        assert!(
            !room_cells_for_cell(&pack, area, MapCell::new(11, 1)).contains(&MapCell::new(11, 2)),
            "an open-edge candidate is not enough when the shared border has no passable pair"
        );
        assert!(
            !room_cells_for_cell(&pack, area, MapCell::new(13, 1)).contains(&MapCell::new(13, 2)),
            "solid shared borders must split adjacent rooms"
        );
    }

    #[test]
    fn projection_marks_power_up_room_hidden_until_explored() {
        let pack = installed_content_pack().expect("test content pack");
        let area = AreaId::from_raw(0);
        let grid = pack.grids.iter().find(|grid| grid.area == area).expect("grid");
        let (cell, _) = grid
            .cells
            .iter()
            .enumerate()
            .find_map(|(i, map_cell)| {
                let instance = map_cell.instance.as_ref()?;
                if instance.specials.power_ups.is_empty() {
                    return None;
                }
                let cell = MapCell::new(
                    u16::try_from(i % usize::from(grid.width)).ok()?,
                    u16::try_from(i / usize::from(grid.width)).ok()?,
                );
                let room = project_modern_map(&pack, &Progress::new(), area, None)
                    .expect("projection")
                    .room_at(cell)?
                    .clone();
                (room.kind == MapRoomKind::Item).then_some((cell, room))
            })
            .expect("an item room with a power-up");
        let hidden = project_modern_map(&pack, &Progress::new(), area, None)
            .expect("projection")
            .room_at(cell)
            .expect("item room")
            .clone();
        assert!(hidden.hidden);
        assert!(!hidden.visible());
        let mut progress = Progress::new();
        progress.minimap_mut().mark(area, cell);
        let explored = project_modern_map(&pack, &progress, area, None)
            .expect("projection")
            .room_at(cell)
            .expect("item room")
            .clone();
        assert!(explored.explored);
        assert!(explored.visible());

        let normal_cell = grid
            .cells
            .iter()
            .enumerate()
            .find_map(|(i, map_cell)| {
                let instance = map_cell.instance.as_ref()?;
                if !instance.specials.power_ups.is_empty() {
                    return None;
                }
                let cell = MapCell::new(
                    u16::try_from(i % usize::from(grid.width)).ok()?,
                    u16::try_from(i / usize::from(grid.width)).ok()?,
                );
                let room = project_modern_map(&pack, &Progress::new(), area, None)
                    .expect("projection")
                    .room_at(cell)?
                    .clone();
                (room.kind == MapRoomKind::Normal && !room.hidden).then_some(cell)
            })
            .expect("a normal room without a power-up");
        let normal = project_modern_map(&pack, &Progress::new(), area, None)
            .expect("projection")
            .room_at(normal_cell)
            .expect("normal room")
            .clone();
        assert!(!normal.hidden);
        assert!(normal.visible(), "normal unexplored rooms are visible");
    }

    #[test]
    fn boss_rooms_mark_only_the_canonical_cell() {
        let pack = installed_content_pack().expect("test content pack");
        let area = AreaId::from_raw(2);
        let projection = project_modern_map(&pack, &Progress::new(), area, None).expect("projection");
        let bosses: Vec<&ModernMapRoom> = projection
            .rooms
            .iter()
            .filter(|room| room.kind == MapRoomKind::Boss)
            .collect();
        assert_eq!(
            bosses.len(),
            1,
            "Kraid room definition is reused; only its canonical cell is a boss room"
        );
        assert!(bosses[0].contains(MapCell::new(26, 3)));
        assert_eq!(bosses[0].marker_cell(), Some(MapCell::new(26, 3)));
        let area = AreaId::from_raw(4);
        let projection = project_modern_map(&pack, &Progress::new(), area, None).expect("projection");
        let bosses: Vec<&ModernMapRoom> = projection
            .rooms
            .iter()
            .filter(|room| room.kind == MapRoomKind::Boss)
            .collect();
        assert_eq!(
            bosses.len(),
            1,
            "Ridley room definition is reused; only its canonical cell is a boss room"
        );
        assert!(bosses[0].contains(MapCell::new(9, 7)));
        assert_eq!(bosses[0].marker_cell(), Some(MapCell::new(9, 7)));
    }

    #[test]
    fn elevator_cells_do_not_merge_with_neighbors() {
        let pack = installed_content_pack().expect("test content pack");
        let area = AreaId::from_raw(0);
        let elevator = MapCell::new(22, 11);
        let group = room_cells_for_cell(&pack, area, elevator);
        assert!(group.contains(&elevator));
        assert!(
            !group.contains(&MapCell::new(22, 12)),
            "elevator must not merge into the shaft below"
        );
        let group = room_cells_for_cell(&pack, area, MapCell::new(7, 18));
        assert!(
            !group.contains(&MapCell::new(9, 19)),
            "elevator must not merge into the adjacent room"
        );
        let group = room_cells_for_cell(&pack, area, MapCell::new(3, 2));
        assert!(
            !group.contains(&MapCell::new(3, 3)),
            "elevator must not merge into the room below"
        );

        let ending = room_cells_for_cell(&pack, AreaId::from_raw(3), MapCell::new(1, 3));
        assert_eq!(ending, vec![MapCell::new(1, 3)], "ending elevator must be isolated");
        let legacy = room_cells_for_cell(&pack, AreaId::from_raw(1), MapCell::new(22, 11));
        assert_eq!(legacy, vec![MapCell::new(22, 11)], "legacy elevator must be isolated");
    }

    #[test]
    fn room_cells_for_cell_contains_its_group() {
        let pack = installed_content_pack().expect("test content pack");
        let cells = room_cells_for_cell(&pack, AreaId::from_raw(0), MapCell::new(3, 14));
        assert_eq!(
            cells,
            vec![
                MapCell::new(2, 14),
                MapCell::new(3, 14),
                MapCell::new(4, 14),
                MapCell::new(5, 14),
            ]
        );
    }

    #[test]
    fn only_the_area_start_cell_is_marked_start() {
        let pack = installed_content_pack().expect("test content pack");
        for area in 0..5 {
            let area = AreaId::from_raw(area);
            let area_def = pack
                .areas
                .iter()
                .find(|definition| definition.area == area)
                .expect("area");
            let grid = pack.grids.iter().find(|grid| grid.area == area).expect("grid");
            let projection = project_modern_map(&pack, &Progress::new(), area, None).expect("projection");
            let starts: Vec<&ModernMapRoom> = projection
                .rooms
                .iter()
                .filter(|room| room.kind == MapRoomKind::Start)
                .collect();
            let start_cell = MapCell::new(u16::from(area_def.start_cell.0), u16::from(area_def.start_cell.1));
            assert!(
                starts.len() <= 1,
                "at most the real start group may be Start in area {:?}",
                area
            );
            assert!(
                starts.iter().all(|room| room.contains(start_cell)),
                "only the group containing the real start cell may be Start in area {:?}",
                area
            );
            let start_group = projection.room_at(start_cell).expect("start group");
            if let Some(start) = starts.first() {
                assert_eq!(start.marker_cell(), Some(start_cell));
                assert!(!start.hidden, "the real start room is never hidden");
            } else {
                assert_eq!(
                    start_group.kind,
                    MapRoomKind::Elevator,
                    "areas 1-4 start at an elevator arrival cell; only area 0 has a standalone Start room"
                );
            }

            for room in &projection.rooms {
                let has_power_up = room.cells.iter().any(|cell| {
                    u8::try_from(cell.x)
                        .ok()
                        .zip(u8::try_from(cell.y).ok())
                        .and_then(|(x, y)| grid.cell(x, y))
                        .and_then(|map_cell| map_cell.instance.as_ref())
                        .is_some_and(|instance| !instance.specials.power_ups.is_empty())
                });
                if room.kind != MapRoomKind::Start && has_power_up {
                    assert!(room.hidden, "non-start power-up room must be hidden in area {:?}", area);
                }
            }
        }
    }

    #[test]
    fn area_room_group_counts_are_stable() {
        let pack = installed_content_pack().expect("test content pack");
        let counts: Vec<usize> = (0..5)
            .map(|area| {
                project_modern_map(&pack, &Progress::new(), AreaId::from_raw(area), None)
                    .expect("projection")
                    .rooms
                    .len()
            })
            .collect();
        assert_eq!(counts, vec![278, 283, 313, 210, 262]);
    }
}
