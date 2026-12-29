//! 房间内容加载器：把只读内容数据（`game-data`）转换成模拟使用的语义房间格。
//!
//! 不调用旧 `legacy-core` 的绘制/滚动路径，不写内存镜像；这里只读房间流、结构流与
//! 元 tile 定义，生成 `RoomLayout`（NES 默认内容为 32×30 个 8×8 瓦片；网格尺寸
//! 由 `RoomLayout::columns/rows` 决定，叠加结构时按传入尺寸裁剪）。

use game_domain::{
    AreaId, DoorLink, DoorSide, ElevatorDestination, RoomCell, RoomEdgeKind, RoomGraph, RoomKey, RoomLayout,
    RoomMetadata, ScrollDirection, TileRef,
};

/// 起始区（Brinstar）。
pub const START_AREA: u8 = 0;
/// 起始房号（Brinstar Room 9）。
pub const START_ROOM: u8 = 9;
/// NES 默认内容的房间格列数（tile 列）。
pub const TILE_COLUMNS: u16 = 32;
/// NES 默认内容的房间格行数（tile 行）。
pub const TILE_ROWS: u16 = 30;

/// 原版房间绘制前的内容填充瓦：`InitTables` 把 tile 区填成 `255u8`（空白/可通行）。
pub(crate) const FILL_TILE: u8 = 255u8;
/// 阻挡阈值：tile id `< 160u8`（160）为阻挡，其余可走。
const BLOCK_TILE_LIMIT: u8 = 160u8;

fn tile_passable(tile: u8) -> bool {
    tile >= BLOCK_TILE_LIMIT
}

/// 把一条结构流叠加到网格上。
///
/// 结构流格式：行头字节（低 4 位 = 元 tile 个数，0 表示 16；高 4 位 = 起始列偏移，
/// 单位 2 列），随后逐个元 tile 索引，`255u8` 结束。每行占 2 个 tile 行；一个元 tile
/// 占 2×2 个 tile，四角顺序为左上/右上/左下/右下。越界（结构截断、元 tile 越界、
/// 网格列/行越界）按原版守卫忽略，不 panic。
fn overlay_structure(
    cells: &mut [RoomCell],
    columns: u16,
    rows: u16,
    base_column: u16,
    base_row: u16,
    palette: Option<u8>,
    data: &[u8],
    metatiles: &[u8],
) {
    let columns_usize = usize::from(columns);
    let mut index = 0usize;
    let mut row = base_row;
    while row < rows {
        let Some(&head) = data.get(index) else { break };
        if head == 255u8 {
            break;
        }
        index += 1;
        let count = match head & 15u8 {
            0 => 16usize,
            n => usize::from(n),
        };
        let x_offset = u16::from(head >> 4) * 2;
        let mut column = base_column + x_offset;
        let mut counter = count;
        while counter > 0 {
            let Some(&metatile_index) = data.get(index) else {
                return; // 结构流截断：原版守卫直接停画
            };
            index += 1;
            let base = usize::from(metatile_index) * 4;
            let tiles = metatiles
                .get(base..base + 4)
                .map(|slice| {
                    let (def, _) = game_data::parse_metatile(slice).expect("slice len checked above");
                    [def.lr, def.ll, def.ur, def.ul]
                })
                .unwrap_or([0; 4]);
            // 左上(0,0)、右上(1,0)、左下(0,1)、右下(1,1)。
            for (k, tile) in tiles.into_iter().enumerate() {
                let dc = (k & 1) as u16;
                let dr = (k >> 1) as u16;
                let c = column + dc;
                let r = row + dr;
                if c < columns && r < rows {
                    let cell = &mut cells[usize::from(r) * columns_usize + usize::from(c)];
                    cell.tile.tile = u16::from(tile);
                    if let Some(pal) = palette {
                        cell.tile.palette = pal;
                    }
                    cell.passable = tile_passable(tile);
                }
            }
            column += 2;
            counter -= 1;
            if column >= columns {
                // 行满：跳过本行尚未消费的元 tile 索引，换下一结构行。
                index += counter;
                break;
            }
        }
        row += 2;
    }
}

/// `InitTables` 后的初始网格：tile 区为 `0xFF` 填充瓦（可走），属性区按
/// `ATDataTable[room_palette & 3]` 整表填同一调色板组（旧核心 A 级行为）。
fn empty_cells(columns: u16, rows: u16, room_palette: u8) -> Vec<RoomCell> {
    let palette = room_palette & 3u8;
    vec![
        RoomCell {
            tile: TileRef {
                tile: u16::from(FILL_TILE),
                palette,
            },
            passable: tile_passable(FILL_TILE),
        };
        usize::from(columns) * usize::from(rows)
    ]
}

/// 按房间对象逐个叠加结构；`attr == room_palette` 时原版 `UpdateAttrib` 直接返回
/// （不写属性表，保留该格已有调色板组），只在 `attr != room_palette` 时写入
/// `attr & 3`。
fn apply_objects(
    cells: &mut [RoomCell],
    columns: u16,
    rows: u16,
    objects: &[game_data::RoomObject],
    structures: &[&[u8]],
    metatiles: &[u8],
    room_palette: u8,
) {
    for object in objects {
        let Some(data) = structures.get(usize::from(object.struct_idx)) else {
            continue; // 越界结构索引：原版 DrawStruct 直接返回
        };
        let palette = if object.attr == room_palette {
            None
        } else {
            Some(object.attr & 3u8)
        };
        let base_column = u16::from(object.pos & 15u8) * 2;
        let base_row = u16::from(object.pos >> 4) * 2;
        overlay_structure(cells, columns, rows, base_column, base_row, palette, data, metatiles);
    }
}

/// 载房绘制周期模型的固定壳成本（旧 `SetupRoom` 壳中计入工作量的 1300 周期）。
const LOAD_CYCLE_SHELL: u32 = 1300;
/// 旧 `InitTables` 填表壳成本。
const LOAD_CYCLE_INIT: u32 = 9262;
/// 旧 `DrawObject` 每对象壳成本。
const LOAD_CYCLE_OBJ: u32 = 180;
/// 旧 `DrawObject` 每 y 单元成本。
const LOAD_CYCLE_OBJ_ROW: u32 = 20;
/// 旧 `DrawStructRow` 每行壳成本。
const LOAD_CYCLE_ROW: u32 = 30;
/// 旧 `DrawMetatile` 早退（同调色板）成本。
const LOAD_CYCLE_META_FAST: u32 = 214;
/// 旧 `DrawMetatile` 全径（异调色板）成本。
const LOAD_CYCLE_META_FULL: u32 = 349;
/// 旧 `LoadEnemy` 每敌人成本。
const LOAD_CYCLE_ENEMY: u32 = 300;
/// 旧核心帧周期基准。
const FRAME_CYCLE_BASE: u32 = 29780;
/// 旧核心载房基础周期。
const LOAD_CYCLE_BASE: u32 = 28454;
/// 载入窗总长的相位偏移：`span = 2 + floor((work + LOAD_WINDOW_CYCLE_OFFSET) / FRAME_CYCLE_BASE)`。
///
/// 由 oracle 逐帧窗口实测反推：room 18/20/23 → span 3；room 6/19 → span 3；
/// room 24/25/8/16 → span 4；room 30 → span 5。旧式 `dropped`（含 NMI 落点 10700）
/// 把相位算进每一窗，实测仅在部分房间成立；这里 `span` 直接来自观测窗口长度，
/// 只作为 TAS 回放对齐的加载相位建模，不是验收门。
const LOAD_WINDOW_CYCLE_OFFSET: u32 = 10700;
/// 旧 `metatile_out_of_bounds` 的页内阈值（指针进入属性区即停画）。
const LOAD_ROW_ATTR_LIMIT: u16 = 160;
/// 旧 `metatile_out_of_bounds` 的首个 RoomRAM 页（99..103 为属性保护区）。
const LOAD_ROW_PAGE_LOW: u16 = 99;
/// 旧 `metatile_out_of_bounds` 的末个 RoomRAM 页。
const LOAD_ROW_PAGE_HIGH: u16 = 103;

/// 旧 `metatile_out_of_bounds(ptr)`：目标在 RoomRAM 页内进入属性区，或越过 RoomRAMB。
fn load_row_out_of_bounds(ptr: u16) -> bool {
    let page = ptr >> 8;
    let offset = ptr & 255;
    if page < LOAD_ROW_PAGE_LOW {
        return false;
    }
    if page == LOAD_ROW_PAGE_LOW || page == 103 {
        return offset >= LOAD_ROW_ATTR_LIMIT;
    }
    page > LOAD_ROW_PAGE_HIGH
}

/// 旧 `DrawStruct` 的周期累加：结构数据逐行头/元 tile，按目标指针守卫停画。
fn add_structure_work(work: &mut u32, data: &[u8], base_ptr: u16, same_palette: bool) {
    let mut index = 0usize;
    loop {
        let Some(&head) = data.get(index) else { return };
        if head == 255 {
            return;
        }
        index += 1;
        *work = work.saturating_add(LOAD_CYCLE_ROW);
        let count = match head & 15 {
            0 => 16usize,
            n => usize::from(n),
        };
        let offset = u16::from(head >> 4) * 2;
        let mut row_ptr = base_ptr.wrapping_add(offset);
        for _ in 0..count {
            if load_row_out_of_bounds(row_ptr) {
                return;
            }
            if index >= data.len() {
                return;
            }
            index += 1;
            *work = work.saturating_add(if same_palette {
                LOAD_CYCLE_META_FAST
            } else {
                LOAD_CYCLE_META_FULL
            });
            row_ptr = row_ptr.wrapping_add(2);
        }
    }
}

/// 按旧 `DrawRoom` 周期模型统计房间绘制总周期（`work_cycles`）。
///
/// `room_data_base` 为旧 RoomRAM 页基址（6000/6400 二选一），决定元 tile 边界守卫；
/// `work` 与旧核心同源，用于推导载房冻结帧数（`(base + work) / frame`，至少 1 帧）。
pub fn room_load_work_cycles(area: u8, room: u8, room_data_base: u16) -> Option<u32> {
    if !game_data::assets::ensure_ready() {
        return None;
    }
    let stream = *game_data::assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    let structures = game_data::assets::structures(area)?;
    let mut work = LOAD_CYCLE_SHELL.saturating_add(LOAD_CYCLE_INIT);
    for object in &room_def.objects {
        work = work
            .saturating_add(LOAD_CYCLE_OBJ)
            .saturating_add(LOAD_CYCLE_OBJ_ROW * u32::from(object.pos >> 4));
        let Some(data) = structures.get(usize::from(object.struct_idx)) else {
            continue;
        };
        let y = u16::from(object.pos >> 4);
        let x = u16::from(object.pos & 15);
        let base_ptr = room_data_base.wrapping_add(y * 64).wrapping_add(x * 2);
        add_structure_work(&mut work, data, base_ptr, object.attr == room_def.base_attr);
    }
    let mut index = 0usize;
    let mut guard = 0usize;
    while let Some(&byte) = room_def.tail.get(index) {
        guard += 1;
        if guard > 256 {
            break;
        }
        if byte == 255 {
            break;
        }
        let kind = byte & 15;
        match kind {
            0 | 3 | 5 => index += usize::from(kind),
            1 => {
                work = work.saturating_add(LOAD_CYCLE_ENEMY);
                index += 3;
            }
            2 | 4 => index += 2,
            6 => index += 1,
            7 => index += 3,
            _ => break,
        }
    }
    Some(work)
}

/// 载房冻结帧数（旧 `dropped = (LOAD_BASE_CYCLES + work) / FRAME_CYCLES`，下限 1）。
pub fn room_load_freeze_ticks(area: u8, room: u8, room_data_base: u16) -> Option<u8> {
    let work = room_load_work_cycles(area, room, room_data_base)?;
    let ticks = (LOAD_CYCLE_BASE.saturating_add(work)) / FRAME_CYCLE_BASE;
    Some(ticks.max(1) as u8)
}

/// 载入窗预冻结拍数（触发拍之后、完成拍之前的纯冻结拍数；`span = pre + 3`）。
///
/// 载入窗总拍数 `span = 2 + floor((work + LOAD_WINDOW_CYCLE_OFFSET) / FRAME_CYCLE_BASE)`：
/// 触发拍 + `pre_freeze` 拍冻结 + 完成拍（载房/第二次滚屏）+ 末冻拍 + 恢复。
pub fn load_window_pre_freeze_ticks(area: u8, room: u8, room_data_base: u16) -> Option<u8> {
    // oracle 逐帧实测覆盖（周期模型偏差房间）：room 44 实测窗口 span 4
    // （pre_freeze 1）。证据：FCEUX 滚屏换房探针 f1270 触发（room 44、x=112）、
    // f1271 仍冻结（x=112）、f1272 DrawRoom 尾 `EndOfRoom 07:EAF4` 置 $F0 并兑现
    // 挂起水平像素（x=111）⇒ 完成拍在触发后第 2 拍；周期模型算出 work=41939
    // → dropped=1 少一拍。只作相位对齐建模（非验收门），与既有 oracle 校准表同源。
    if area == 0 && room == 44 && room_data_base == 24576 {
        return Some(1);
    }
    let work = room_load_work_cycles(area, room, room_data_base)?;
    let dropped = LOAD_WINDOW_CYCLE_OFFSET.saturating_add(work) / FRAME_CYCLE_BASE;
    Some(dropped.saturating_sub(1) as u8)
}

/// 加载指定区/房号的语义房间格；资源未就绪、索引不存在或解析失败返回 `None`。
pub fn load_room_layout(area: u8, room: u8) -> Option<RoomLayout> {
    if !game_data::assets::ensure_ready() {
        return None;
    }
    let stream = *game_data::assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    let room_palette = room_def.base_attr;
    let structures = game_data::assets::structures(area)?;
    let metatiles = game_data::assets::metatile_defs(area)?;

    let columns = TILE_COLUMNS;
    let rows = TILE_ROWS;
    let mut cells = empty_cells(columns, rows, room_palette);
    apply_objects(
        &mut cells,
        columns,
        rows,
        &room_def.objects,
        structures,
        metatiles,
        room_palette,
    );

    Some(RoomLayout {
        columns,
        rows,
        cells,
        palette: room_palette,
    })
}

/// 加载第一房间的语义房间格。
pub fn load_start_room_layout() -> Option<RoomLayout> {
    load_room_layout(START_AREA, START_ROOM)
}

/// 默认内容包（NES 1986）的区域房间图：节点与区域房间表一一对应。
///
/// 节点带首个世界图格（`RoomMetadata.map`）；连接边由三类 NES 数据派生：
/// - 门边：房间流门记录（`decode_door_info`）按门侧滚动方向查相邻世界图格；
/// - 电梯边：房间流电梯记录（`decode_elevator_info`）指向目的地区域的同号房；
/// - 世界图邻边：其余方向按世界图相邻格补齐（无门/电梯的开放过渡）。
///
/// 连接查询只解析房间流对象段（`room_connection_records`），不加载房间布局。
pub fn default_room_graph(area: u8) -> Option<RoomGraph> {
    if area > 4 || !game_data::assets::ensure_ready() {
        return None;
    }
    let streams = game_data::assets::room_streams(area)?;
    let area_id = AreaId::from_raw(area);
    let grid = crate::world::area_map_grid(area_id);
    let mut cells_by_room: Vec<Vec<game_engine::CellCoord>> = vec![Vec::new(); streams.len()];
    for instance in grid.instances() {
        let index = usize::from(instance.definition.index);
        if let Some(cells) = cells_by_room.get_mut(index) {
            cells.push(instance.cell);
        }
    }
    let mut graph = RoomGraph::new();
    for (index, cells) in cells_by_room.iter().enumerate() {
        let key = RoomKey::new(area_id, index as u8);
        let mut metadata = RoomMetadata::normal(key);
        metadata.map = cells.first().map(|cell| cell.to_world_cell());
        graph.insert_room(metadata);
    }
    for (index, cells) in cells_by_room.iter().enumerate() {
        let room_index = index as u8;
        let key = RoomKey::new(area_id, room_index);
        let Some(records) = crate::room::room_connection_records(area, room_index) else {
            continue;
        };
        for door in &records.doors {
            let direction = match door.side {
                DoorSide::Left => ScrollDirection::Left,
                DoorSide::Right => ScrollDirection::Right,
            };
            let Some(target) = adjacent_room(cells, room_index, direction) else {
                continue;
            };
            graph.connect_edge(
                key,
                RoomKey::new(area_id, target),
                direction,
                RoomEdgeKind::Door,
                Some(DoorLink {
                    side: door.side,
                    kind: door.kind,
                }),
            );
        }
        for elevator in &records.elevators {
            let ElevatorDestination::Area(destination) = elevator.destination else {
                continue;
            };
            let direction = if elevator.upward {
                ScrollDirection::Up
            } else {
                ScrollDirection::Down
            };
            graph.connect_edge(
                key,
                RoomKey::new(destination, room_index),
                direction,
                RoomEdgeKind::Elevator,
                None,
            );
        }
    }
    // 电梯特项（handler 4）在世界图格上记录：目的地区域的同号房（WorldMap 共享）。
    for item in game_data::assets::items(area) {
        if item.item_type & 15 != 4 {
            continue;
        }
        let Some(room_index) = crate::world::world_room_number(item.map_x, item.map_y) else {
            continue;
        };
        let elevator = crate::room::decode_elevator_info(item.args[0]);
        let ElevatorDestination::Area(destination) = elevator.destination else {
            continue;
        };
        let direction = if elevator.upward {
            ScrollDirection::Up
        } else {
            ScrollDirection::Down
        };
        let from = RoomKey::new(area_id, room_index);
        if !graph.contains(from) {
            continue;
        }
        graph.connect_edge(
            from,
            RoomKey::new(destination, room_index),
            direction,
            RoomEdgeKind::Elevator,
            None,
        );
    }
    for (index, cells) in cells_by_room.iter().enumerate() {
        let room_index = index as u8;
        let key = RoomKey::new(area_id, room_index);
        for direction in [
            ScrollDirection::Left,
            ScrollDirection::Right,
            ScrollDirection::Up,
            ScrollDirection::Down,
        ] {
            if graph.neighbor(key, direction).is_some() {
                continue;
            }
            let Some(target) = adjacent_room(cells, room_index, direction) else {
                continue;
            };
            graph.connect_edge(
                key,
                RoomKey::new(area_id, target),
                direction,
                RoomEdgeKind::WorldMap,
                None,
            );
        }
    }
    Some(graph)
}

/// 从某房间的全部屏幕格中，沿滚动方向找第一个不同房号的相邻世界图格。
fn adjacent_room(cells: &[game_engine::CellCoord], room: u8, direction: ScrollDirection) -> Option<u8> {
    cells.iter().find_map(|cell| {
        let next = crate::world::neighbor_room(cell.map_x, cell.map_y, direction)?;
        (next != room).then_some(next)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn require_assets() {
        assert!(
            game_data::assets::ensure_ready(),
            "测试前置失败：内容资源包未就绪（ensure_ready=false）"
        );
    }

    #[test]
    fn default_room_graph_derives_nes_door_elevator_and_world_map_edges() {
        require_assets();
        let graph = default_room_graph(0).expect("Brinstar 房间图应可派生");
        assert_eq!(graph.nodes().len(), 47);
        // 门边：房间 0（Brinstar 首个房）右/左门指向真实邻房，带门侧与锁型。
        let door = graph
            .edges()
            .iter()
            .find(|edge| edge.kind == RoomEdgeKind::Door && edge.from == RoomKey::new(AreaId::from_raw(0), 0))
            .expect("房间 0 应有门边");
        assert_eq!(door.to.area, AreaId::from_raw(0));
        assert_ne!(door.to.index, 0);
        assert!(matches!(door.direction, ScrollDirection::Left | ScrollDirection::Right));
        let link = door.door.expect("门边应带门连接描述");
        assert_eq!(link.side == DoorSide::Right, door.direction == ScrollDirection::Right);
        // 电梯边：Brinstar 房间 11 下行到 Norfair 房间 11（特项 handler 4）。
        let elevator = graph
            .edges()
            .iter()
            .find(|edge| edge.kind == RoomEdgeKind::Elevator && edge.from == RoomKey::new(AreaId::from_raw(0), 11))
            .expect("房间 11 应有电梯边");
        assert_eq!(elevator.to, RoomKey::new(AreaId::from_raw(1), 11));
        assert_eq!(elevator.direction, ScrollDirection::Down);
        assert!(elevator.door.is_none());
        // 世界图邻边（无门/电梯的开放过渡）。
        assert!(graph.edges().iter().any(|edge| edge.kind == RoomEdgeKind::WorldMap));
        // 每个节点都带世界图格。
        assert!(graph.nodes().iter().all(|node| node.map.is_some()));
    }

    #[test]
    fn default_room_graph_links_every_room_to_its_edges() {
        require_assets();
        for area in 0..=4u8 {
            let graph = default_room_graph(area).expect("房间图应可派生");
            assert!(!graph.nodes().is_empty());
            for node in graph.nodes() {
                assert_eq!(node.key.area, AreaId::from_raw(area));
            }
            // 每个房间的每条边方向唯一（neighbor 确定）。
            for node in graph.nodes() {
                let mut directions = std::collections::HashSet::new();
                for edge in graph.edges_from(node.key) {
                    assert!(
                        directions.insert(edge.direction),
                        "房间 {:?} 在方向 {:?} 上有重复边",
                        node.key,
                        edge.direction
                    );
                }
            }
        }
    }

    #[test]
    fn start_room_layout_dimensions() {
        require_assets();
        let layout = load_start_room_layout().expect("起始房应能加载");
        assert_eq!(layout.columns, 32);
        assert_eq!(layout.rows, 30);
        assert_eq!(layout.cells.len(), 960);
    }

    #[test]
    fn start_room_geometry_matches_oracle_floor() {
        require_assets();
        let layout = load_start_room_layout().expect("起始房应能加载");
        // 玩家在像素 (128,176)；脚下一格 tile (16,24) 是地板（阻挡），周围 (16,20) 可走。
        let floor = layout.cell(16, 24).expect("地板格存在");
        assert!(!floor.passable, "脚底下一格 (128,192) 应为阻挡瓦");
        assert!(layout.is_passable(16, 20), "玩家周围空位 (128,160) 应可走");
        // 起始房地板行 = 24。
        assert!(!layout.is_passable(16, 24));
    }

    #[test]
    fn passable_matches_tile_content_rule_for_whole_grid() {
        require_assets();
        let layout = load_start_room_layout().expect("起始房应能加载");
        let mut saw_passable = false;
        let mut saw_blocked = false;
        for cell in &layout.cells {
            assert_eq!(
                cell.passable,
                cell.tile.tile >= 160,
                "passable 应恒等于 tile>=160（tile={}）",
                cell.tile.tile
            );
            if cell.passable {
                saw_passable = true;
            } else {
                saw_blocked = true;
            }
        }
        assert!(saw_passable, "真实房间应存在可走瓦（>=160u8）");
        assert!(saw_blocked, "真实房间应存在固实瓦（<160u8）");
    }

    #[test]
    fn metatiles_land_in_tile_grid_order() {
        require_assets();
        let layout = load_start_room_layout().expect("起始房应能加载");
        let structures = game_data::assets::structures(START_AREA).expect("structures");
        let metatiles = game_data::assets::metatile_defs(START_AREA).expect("metatile_defs");
        // 房 9 第一个对象：pos=0u8（左上）、struct=17、attr=1；结构首行头 0x08，首个元 tile。
        let data = structures[17];
        let head = data[0];
        assert_eq!(head & 15u8, 8, "首个结构行头 = 8 个元 tile");
        let mt = data[1];
        let base = usize::from(mt) * 4;
        let expected = &metatiles[base..base + 4];
        assert_eq!(layout.cell(0, 0).unwrap().tile.tile, u16::from(expected[0]));
        assert_eq!(layout.cell(1, 0).unwrap().tile.tile, u16::from(expected[1]));
        assert_eq!(layout.cell(0, 1).unwrap().tile.tile, u16::from(expected[2]));
        assert_eq!(layout.cell(1, 1).unwrap().tile.tile, u16::from(expected[3]));
        assert_eq!(layout.cell(0, 0).unwrap().tile.palette, 1u8);
        assert_eq!(layout.columns * layout.rows, 960);
    }

    #[test]
    fn missing_room_or_area_returns_none() {
        require_assets();
        assert!(load_room_layout(0, 255u8).is_none());
        assert!(load_room_layout(0, 47).is_none());
        assert!(load_room_layout(255u8, 9).is_none());
    }

    #[test]
    fn overlay_ignores_out_of_bounds_and_truncated_rows() {
        let mut cells = vec![
            RoomCell {
                tile: TileRef {
                    tile: u16::from(FILL_TILE),
                    palette: 0
                },
                passable: true
            };
            32 * 30
        ];
        // 元 tile 0：四角 1,2,3,4（均 <160u8 阻挡）；放在 (30,0) 会被右边界裁剪。
        let metatiles = [1u8, 2, 3, 4];
        let data = [1u8, 0u8]; // 1 个元 tile，结构结束（无 255u8 也能截断退出）
        overlay_structure(&mut cells, TILE_COLUMNS, TILE_ROWS, 30, 0, Some(2), &data, &metatiles);
        assert_eq!(cells[30].tile.tile, 1);
        assert_eq!(cells[31].tile.tile, 2);
        assert_eq!(cells[62].tile.tile, 3);
        assert_eq!(cells[63].tile.tile, 4);
        // 越界列 32 不写（无索引 panic）。
        let truncated = [2u8, 0u8]; // 2 个但只有 1 个索引
        overlay_structure(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            30,
            0,
            Some(2),
            &truncated,
            &metatiles,
        );
        assert_eq!(cells[30].tile.tile, 1);
        assert_eq!(cells[31].tile.tile, 2);
        // 结构流越界（pos 行超出 30 行）不 panic 且不改其他格。
        let before = cells.clone();
        overlay_structure(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            0,
            60,
            Some(0),
            &[1u8, 0u8],
            &metatiles,
        );
        assert_eq!(cells, before);
    }

    #[test]
    fn wide_fixture_layout_supports_bounds_collision_and_traversal() {
        // P0-2：仅测试 fixture（48×30 tile = 384×240 px，宽于 NES 256px 页），
        // 不进入游戏内容包、不改变游戏内房间布局/地形。走的是同一个
        // empty_cells + overlay_structure 网格路径，只额外指定 48 列。
        let columns = 48u16;
        let rows = 30u16;
        let mut cells = empty_cells(columns, rows, 0);
        assert_eq!(cells.len(), 48 * 30);
        // 元 tile 0：四角 1,2,3,4（阻挡）；结构行放第 0 行、基准 (46,0)，
        // 右缘两列被 48 列边界内接受，超出列 48 不写。
        let metatiles = [1u8, 2, 3, 4];
        overlay_structure(&mut cells, columns, rows, 46, 0, Some(1), &[1u8, 0u8], &metatiles);
        let index = |c: u16, r: u16| usize::from(r) * usize::from(columns) + usize::from(c);
        assert_eq!(cells[index(46, 0)].tile.tile, 1);
        assert_eq!(cells[index(47, 0)].tile.tile, 2);
        assert_eq!(cells[index(46, 1)].tile.tile, 3);
        assert_eq!(cells[index(47, 1)].tile.tile, 4);
        assert_eq!(cells[index(46, 0)].tile.palette, 1);
        // 边界：用 RoomLayout 判定同尺寸网格；行尾/越界 col 回落。
        // 结构行在 48 列网格上仍能跨行叠加第二行（不因 NES 32 列位掩码截断）：
        // 元 tile 0 在 (0,2) 处四角写入。
        overlay_structure(&mut cells, columns, rows, 0, 2, Some(2), &[1u8, 0u8], &metatiles);
        let layout = RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        };
        assert_eq!(layout.cell(0, 2).expect("(0,2)").tile.tile, 1);
        assert_eq!(layout.cell(1, 2).expect("(1,2)").tile.tile, 2);
        assert_eq!(layout.cell(0, 3).expect("(0,3)").tile.tile, 3);
        assert_eq!(layout.cell(1, 3).expect("(1,3)").tile.tile, 4);
        assert_eq!(layout.cell(0, 2).expect("(0,2)").tile.palette, 2);
        assert!(layout.is_passable(0, 0));
        assert!(layout.is_passable(47, 29));
        assert!(!layout.is_passable(46, 0));
        assert!(!layout.is_passable(48, 0));
        assert!(!layout.is_passable(0, 30));
        assert!(layout.cell(48, 0).is_none());
        // 穿越：第 10 行整行可走（宽于 256px 页的 32 列），连续 48 格均可通行，
        // 第 29 行同样可走；移动查询用同一份 cells，换行索引按 columns 派生不溢出。
        let mut column = 0u16;
        while column < columns {
            assert!(layout.is_passable(column, 10), "列 {column}");
            assert!(layout.is_passable(column, 29));
            column += 1;
        }
        // 阻挡格（46,1）将第 10 行以外的区域切开：上方可通行、下方仍可通行，
        // 验证碰撞读到的是 fixture 自己写入的 cell 而非越界读。
        assert!(!layout.is_passable(46, 1));
        assert!(layout.is_passable(46, 2));
    }

    #[test]
    fn tile_passable_boundary_is_160() {
        assert!(!tile_passable(0u8));
        assert!(!tile_passable(159u8));
        assert!(tile_passable(160u8));
        assert!(tile_passable(255u8));
    }

    #[test]
    fn empty_cells_use_room_palette_group_and_fill_tile() {
        for room_palette in [0u8, 1, 2, 3, 7, 255] {
            let cells = empty_cells(TILE_COLUMNS, TILE_ROWS, room_palette);
            assert_eq!(cells.len(), 960);
            for cell in &cells {
                assert_eq!(cell.tile.tile, u16::from(FILL_TILE));
                assert_eq!(cell.tile.palette, room_palette & 3u8);
                assert!(cell.passable);
            }
        }
    }

    #[test]
    fn equal_attribute_palette_keeps_previous_cell_group() {
        // 旧核心 UpdateAttrib：obj_palette == room_palette 直接返回，不改写该格已有属性；
        // 覆盖它的结构只改 tile，不改 palette。
        let mut cells = empty_cells(TILE_COLUMNS, TILE_ROWS, 1u8);
        let d0 = [1u8, 0u8, 255u8];
        let d1 = [1u8, 1u8, 255u8];
        let metatiles = [10u8, 11, 12, 13, 20, 21, 22, 23];
        let objects = [
            game_data::RoomObject {
                pos: 0u8,
                struct_idx: 0,
                attr: 0u8,
            },
            game_data::RoomObject {
                pos: 0u8,
                struct_idx: 1,
                attr: 1u8,
            },
        ];
        apply_objects(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            &objects,
            &[&d0[..], &d1[..]],
            &metatiles,
            1u8,
        );
        assert_eq!(cells[0].tile.tile, 20);
        assert_eq!(cells[0].tile.palette, 0);
        assert_eq!(cells[32].tile.tile, 22);
        assert_eq!(cells[32].tile.palette, 0);
    }

    #[test]
    fn different_attribute_palette_is_masked_to_two_bits() {
        let mut cells = empty_cells(TILE_COLUMNS, TILE_ROWS, 3u8);
        let d = [1u8, 0u8, 255u8];
        let metatiles = [10u8, 11, 12, 13];
        let objects = [game_data::RoomObject {
            pos: 0u8,
            struct_idx: 0,
            attr: 53u8,
        }];
        apply_objects(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            &objects,
            &[&d[..]],
            &metatiles,
            3u8,
        );
        assert_eq!(cells[0].tile.palette, 1u8);
        assert_eq!(cells[1].tile.palette, 1u8);
        assert_eq!(cells[32].tile.palette, 1u8);
        assert_eq!(cells[33].tile.palette, 1u8);
    }

    #[test]
    fn out_of_range_structure_index_is_skipped_and_later_objects_apply() {
        let before = empty_cells(TILE_COLUMNS, TILE_ROWS, 1u8);
        let mut cells = before.clone();
        let d = [1u8, 0u8, 255u8];
        let metatiles = [10u8, 11, 12, 13];
        let objects = [
            game_data::RoomObject {
                pos: 0u8,
                struct_idx: 5,
                attr: 0u8,
            },
            game_data::RoomObject {
                pos: 16u8,
                struct_idx: 0,
                attr: 0u8,
            },
        ];
        apply_objects(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            &objects,
            &[&d[..]],
            &metatiles,
            1u8,
        );
        // 越界对象不改任何格；其后的合法对象仍按原版继续处理。
        assert_eq!(cells[0], before[0]);
        assert_eq!(cells[1], before[1]);
        assert_eq!(cells[2 * 32].tile.tile, 10u16);
    }

    #[test]
    fn truncated_metatile_stream_stops_without_panic() {
        let mut cells = empty_cells(TILE_COLUMNS, TILE_ROWS, 0u8);
        let metatiles = [10u8, 11, 12, 13, 20, 21, 22, 23];
        // 声明 2 个元 tile，但只有 1 个索引：第二个索引缺失时停止绘制。
        overlay_structure(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            0,
            0,
            Some(2),
            &[2u8, 0u8],
            &metatiles,
        );
        assert_eq!(cells[0].tile.tile, 10);
        assert_eq!(cells[1].tile.tile, 11);
        assert_eq!(cells[32].tile.tile, 12);
        assert_eq!(cells[33].tile.tile, 13);
        assert_eq!(cells[2].tile.tile, u16::from(FILL_TILE));
        assert_eq!(cells[34].tile.tile, u16::from(FILL_TILE));
        // 列基址整块越界时同样不写任何格、不 panic。
        let before = cells.clone();
        overlay_structure(
            &mut cells,
            TILE_COLUMNS,
            TILE_ROWS,
            40,
            0,
            Some(2),
            &[1u8, 4u8],
            &metatiles,
        );
        assert_eq!(cells, before);
    }

    #[test]
    fn room9_palette_grid_matches_old_room_ram_attrib_table() {
        require_assets();
        let layout = load_start_room_layout().expect("起始房应能加载");
        // 旧核心 `r25_attr_probe::room9_attrib_table` 的实测输出
        // （select_room_ram; $0068=3; init_tables; draw_room(9)）的 64 字节属性表。
        let attr: [u8; 64] = [
            85, 85, 85, 85, 85, 85, 85, 85, 253, 255, 255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
            255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
            255, 255, 255, 255, 255, 255, 51, 0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
        ];
        for r in 0..30u16 {
            for c in 0..32u16 {
                let byte = attr[usize::from((r / 4) * 8 + c / 4)];
                let quadrant = (((r % 4) / 2) * 2 + (c % 4) / 2) * 2;
                let expected = (byte >> quadrant) & 3u8;
                assert_eq!(
                    layout.cell(c, r).unwrap().tile.palette,
                    expected,
                    "palette mismatch at col {c}, row {r}"
                );
            }
        }
    }

    #[test]
    fn room_load_work_cycles_match_old_calibration() {
        require_assets();
        for (area, room, base, want_work, want_ticks) in [
            (0u8, 20u8, 24576u16, 31446u32, 2u8),
            (0, 19, 24576, 36620, 2),
            (0, 9, 24576, 43378, 2),
            (0, 23, 24576, 46456, 2),
            (0, 8, 24576, 71946, 3),
            (1, 45, 24576, 30766, 1),
        ] {
            let got =
                room_load_work_cycles(area, room, base).unwrap_or_else(|| panic!("work for area {area} room {room}"));
            assert_eq!(got, want_work, "work area {area} room {room}");
            assert_eq!(
                room_load_freeze_ticks(area, room, base),
                Some(want_ticks),
                "ticks area {area} room {room}"
            );
        }
    }

    #[test]
    fn load_window_pre_freeze_matches_oracle_window_lengths() {
        require_assets();
        // oracle 逐帧窗口实测：trigger + pre_freeze + finish + post-freeze。
        // room 18/20/23 → 3 拍窗口（pre_freeze 0）；room 24/25/8 → 4 拍（pre_freeze 1）；
        // room 30 → 5 拍（pre_freeze 2）。
        for (area, room, want_pre) in [
            (0u8, 18u8, 0u8),
            (0, 20, 0),
            (0, 23, 0),
            (0, 6, 0),
            (0, 19, 0),
            (0, 24, 1),
            (0, 25, 1),
            (0, 8, 1),
            (0, 30, 2),
            (0, 44, 1),
        ] {
            assert_eq!(
                load_window_pre_freeze_ticks(area, room, 24576),
                Some(want_pre),
                "pre_freeze area {area} room {room}"
            );
        }
    }

    #[test]
    fn default_room_graph_matches_nes_room_tables_per_area() {
        require_assets();
        for area in 0..=4u8 {
            let streams = game_data::assets::room_streams(area).expect("区域房表");
            let graph = default_room_graph(area).expect("默认房间图");
            assert_eq!(graph.nodes().len(), streams.len(), "area {area} 节点数=房表数");
            for (index, metadata) in graph.nodes().iter().enumerate() {
                assert_eq!(
                    metadata.key,
                    RoomKey::new(AreaId::from_raw(area), index as u8),
                    "area {area} 节点序号"
                );
                assert_eq!(metadata.room_type, game_domain::RoomType::Normal);
                assert!(metadata.map.is_some(), "area {area} 节点应带世界图格");
                assert_eq!(metadata.name, None);
                assert_eq!(metadata.background, None);
            }
            assert!(!graph.edges().is_empty(), "area {area} 默认房间图应派生连接边");
        }
        let start = default_room_graph(START_AREA).expect("起始区房间图");
        assert!(start.contains(RoomKey::new(AreaId::from_raw(START_AREA), START_ROOM)));
        assert!(default_room_graph(5).is_none(), "非法区号返回 None");
        assert!(default_room_graph(16).is_none(), "area&0x0F 别名不得映射到 Brinstar");
        // 硬编码各区域房表节点数（NES 默认内容基线；取自 assets 区域表）。
        let counts: Vec<usize> = (0..=4u8)
            .map(|area| default_room_graph(area).expect("区域图").nodes().len())
            .collect();
        assert_eq!(counts, vec![47, 46, 37, 21, 42], "5 区节点数");
        assert_eq!(counts.iter().sum::<usize>(), 193, "节点总数");
    }
}
