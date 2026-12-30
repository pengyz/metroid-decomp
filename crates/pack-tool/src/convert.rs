//! NES 房间内容 → `ContentPack` 转换器（Task 3）。
//!
//! 输入为已就绪的 `game-data` 资产包（ROM 解码结果）；输出为
//! `game_core::content::ContentPack`（纯值模型，不接入运行时）。
//! `game-data` 保持独立（不依赖 `game-core`）；本工具同时消费两边的公共 API。
//! 旧解码路径（`content::load_room_layout` / `room::RoomState::load`）保留作
//! Task 4 等价证明的参考。

use std::collections::BTreeMap;

use game_core::content::{
    self, AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, CellSpecials, ContentPack, ConversionReport,
    DoorEdge, DoorTemplate, ElevatorEdge, ElevatorRecord, OpenEdge, PowerUpSpawn, RoomCellRef, RoomDefinition,
    RoomGraph, RoomInstance, RoomObject, RoomType, SpecialSpawn, TileCell, TourianSpawn, UnresolvedReason,
    CONTENT_SCHEMA_VERSION, DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y, DOOR_RIGHT_PIXEL_X,
};
use game_core::room::{decode_door_info, decode_elevator_info};
use game_core::{AreaId, DoorSide, ElevatorDestination, ItemKind, RoomKey, ScrollDirection};
use game_data::area::items::SpecialItem;
use game_data::assets;

/// 区域显示名（现代命名；NES 数据无名字字段）。
pub const AREA_NAMES: [&str; 5] = ["Brinstar", "Norfair", "Kraid", "Tourian", "Ridley"];
/// 区域数量。
pub const AREA_COUNT: usize = 5;
/// 世界地图/地图格的边长。
pub const MAP_SIDE: usize = 32;

/// 历史遗留电梯条目的原始类型字节（`$81`，"from Brinstar"）。
const LEGACY_ELEVATOR_RAW: u8 = 129;
/// 结局电梯原始类型字节（`$8F`）。
const ENDING_ELEVATOR_RAW: u8 = 143;
/// NES ROM 身份锚点（数据源完整性；不参与内容内容 checksum）。
pub const NES_ROM_SHA256: &str = "e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6";

/// 转换结果（运行内容包 + 独立转换报告；报告不进入运行时 ContentPack）。
pub fn convert_from_assets() -> Result<(ContentPack, ConversionReport), String> {
    if !assets::ensure_ready() {
        return Err(
            "game-data 资产包未就绪：先运行 `cargo run -p pack-tool -- extract --rom <rom> --out assets/metroid.pack`"
                .to_string(),
        );
    }
    let world_map = assets::world_map();
    if world_map.len() != MAP_SIDE * MAP_SIDE {
        return Err(format!(
            "world_map 长度 {} 与 32×32={} 不符",
            world_map.len(),
            MAP_SIDE * MAP_SIDE
        ));
    }
    let mut room_counts = [0usize; AREA_COUNT];
    for (index, count) in room_counts.iter_mut().enumerate() {
        let streams = assets::room_streams(index as u8).ok_or_else(|| format!("区域 {index}: 缺少 room_streams"))?;
        *count = streams.len();
    }

    let mut areas = Vec::with_capacity(AREA_COUNT);
    let mut grids = Vec::with_capacity(AREA_COUNT);
    let mut rooms = Vec::new();
    let mut report = ConversionReport::default();

    for raw_area in 0..AREA_COUNT {
        let raw = raw_area as u8;
        let area = AreaId::from_raw(raw);
        let header = assets::area_header(raw);
        let items = assets::items(raw);
        let room_count = room_counts[raw_area];
        let mut grid = AreaMapGrid::empty(area, MAP_SIDE as u8, MAP_SIDE as u8);
        for y in 0..MAP_SIDE {
            for x in 0..MAP_SIDE {
                let raw_room = world_map[y * MAP_SIDE + x];
                let instance = if raw_room == 255 {
                    None
                } else if usize::from(raw_room) < room_count {
                    Some(RoomInstance {
                        cell: RoomCellRef::new(area, x as u8, y as u8),
                        room: RoomKey::new(area, raw_room),
                        specials: convert_specials_for_cell(items, x as u8, y as u8),
                    })
                } else {
                    *report.out_of_range_cells.entry(raw).or_insert(0) += 1;
                    None
                };
                let _ = grid.set_cell(x as u8, y as u8, raw_room, instance);
            }
        }
        let start_raw = grid
            .cell(header.map_x, header.map_y)
            .map_or(255, |cell| cell.raw_room_number);
        if start_raw == 255 || usize::from(start_raw) >= room_count {
            return Err(format!(
                "区域 {raw}: 起始格 ({}, {}) 无有效房间（raw={start_raw}，房数 {room_count}）",
                header.map_x, header.map_y
            ));
        }
        areas.push(AreaDefinition {
            area,
            name: AREA_NAMES[raw_area].to_string(),
            start_cell: (header.map_x, header.map_y),
            start_room: RoomKey::new(area, start_raw),
            music_flag: header.music_flag,
            enemy_damage: header.enemy_damage,
            item_rooms: header.item_rooms,
            samus_y: header.samus_y,
        });
        for room_index in 0..room_count {
            let room_u8 = u8::try_from(room_index).map_err(|_| format!("区域 {raw}: 房间数 {room_count} 超出 u8"))?;
            let layout = content::load_room_layout(raw, room_u8)
                .ok_or_else(|| format!("区域 {raw} 房间 {room_u8}: load_room_layout 失败"))?;
            let tiles = layout
                .cells
                .iter()
                .map(|cell| TileCell::new(cell.tile.tile, cell.tile.palette, cell.passable))
                .collect();
            let objects = game_core::room::room_template_objects(raw, room_u8)
                .ok_or_else(|| format!("区域 {raw} 房间 {room_u8}: room_template_objects 失败"))?;
            let room_type = if room_u8 == start_raw {
                RoomType::Start
            } else {
                RoomType::Normal
            };
            rooms.push(RoomDefinition {
                key: RoomKey::new(area, room_u8),
                width_tiles: layout.columns,
                height_tiles: layout.rows,
                tiles,
                base_palette: layout.palette,
                tileset: None,
                room_type,
                music: None,
                effect: None,
                objects,
                modern_objects: Vec::new(),
            });
        }
        report.rooms_converted += room_count;
        report.instances += grid.cells.iter().filter(|cell| cell.instance.is_some()).count();
        grids.push(grid);
    }

    let room_index: BTreeMap<RoomKey, &RoomDefinition> = rooms.iter().map(|room| (room.key, room)).collect();
    let mut graph = RoomGraph::default();

    for (area_index, grid) in grids.iter().enumerate() {
        let room_count = room_counts[area_index];
        for y in 0..MAP_SIDE {
            for x in 0..MAP_SIDE {
                let Some(instance) = grid.instance(x as u8, y as u8) else {
                    continue;
                };
                let cell = instance.cell;
                let definition = room_index.get(&instance.room).ok_or_else(|| {
                    format!(
                        "区域 {area_index} 格 ({x},{y}) 引用了缺失的房间定义 {:?}",
                        instance.room
                    )
                })?;

                for object in &definition.objects {
                    if let RoomObject::Door(template) = object {
                        let (target, unresolved) = door_target(grid, x as u8, y as u8, template.side, room_count);
                        graph
                            .door_edges
                            .push(make_door_edge(cell, &template, target, unresolved));
                    }
                }
                for template in &instance.specials.special_doors {
                    let (target, unresolved) = door_target(grid, x as u8, y as u8, template.side, room_count);
                    graph
                        .door_edges
                        .push(make_door_edge(cell, template, target, unresolved));
                }
                for record in &instance.specials.elevators {
                    graph
                        .elevator_edges
                        .push(make_elevator_edge(&grids, &room_counts, cell, record));
                }
                for direction in ScrollDirection::ALL {
                    graph.open_edges.push(make_open_edge(grid, cell, direction, room_count));
                }
            }
        }
    }

    report.legacy_quirks = graph.elevator_edges.iter().filter(|edge| edge.legacy_quirk).count();
    report.unresolved_edges = graph.door_edges.iter().filter(|edge| edge.unresolved.is_some()).count()
        + graph
            .elevator_edges
            .iter()
            .filter(|edge| edge.unresolved.is_some())
            .count()
        + graph.open_edges.iter().filter(|edge| edge.unresolved.is_some()).count();
    report.notes = vec![
        "room_type 派生：起始格所在房间为 Start，其余碰到的派生规则尚未细化（Task 5/规格 §4.6）".to_string(),
        "房间流对象段历史扫描仅出现 kind 1/2/6/7（无 kind 4 电梯对象）；电梯全部来自特项表".to_string(),
        "legacy_quirk 电梯仅保留原始记录，不构成正常可乘连接".to_string(),
    ];

    let rom_sha256 = NES_ROM_SHA256.to_string();
    let mut assets_vec = Vec::new();
    let gfx = assets::gfx_data();
    assets_vec.push(AssetRef {
        id: 0,
        name: "nes.tileset.0".to_string(),
        kind: AssetKind::Tileset,
        sha256: game_core::hash::sha256_hex(gfx),
        byte_len: gfx.len() as u32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: rom_sha256.clone(),
        },
        license: None,
        attribution: None,
    });
    for bank in 0..AREA_COUNT {
        let stream = assets::palette_stream(bank, 0).unwrap_or(&[]);
        assets_vec.push(AssetRef {
            id: 1 + bank as u16,
            name: format!("nes.palette.{bank}"),
            kind: AssetKind::Palette,
            sha256: game_core::hash::sha256_hex(stream),
            byte_len: stream.len() as u32,
            source: AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha256.clone(),
            },
            license: None,
            attribution: None,
        });
    }
    let sprites = assets::sprite_data();
    assets_vec.push(AssetRef {
        id: 6,
        name: "nes.sprites".to_string(),
        kind: AssetKind::SpritePage,
        sha256: game_core::hash::sha256_hex(sprites),
        byte_len: sprites.len() as u32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: rom_sha256.clone(),
        },
        license: None,
        attribution: None,
    });
    assets_vec.sort_by_key(|asset| asset.id);

    let mut pack = ContentPack {
        schema_version: CONTENT_SCHEMA_VERSION,
        areas,
        grids,
        rooms,
        graph,
        assets: assets_vec,
        checksum: String::new(),
    };
    pack.reseal();
    if !pack.verify_checksum() {
        return Err("转换结果 canonical checksum 自检失败".to_string());
    }
    pack.validate()
        .map_err(|errors| format!("转换结果未通过 validate(): {}", errors.join("; ")))?;
    Ok((pack, report))
}

/// 将某一地图格的特项表条目转换为 `CellSpecials`。
pub fn convert_specials_for_cell(items: &[SpecialItem], map_x: u8, map_y: u8) -> CellSpecials {
    let mut specials = CellSpecials::default();
    for (index, item) in items.iter().enumerate() {
        if item.map_x != map_x || item.map_y != map_y {
            continue;
        }
        match item.item_type & 15 {
            1 => specials.special_spawns.push(SpecialSpawn::MapEnemy {
                slot: (item.item_type & 240) >> 4,
                enemy_type: item.args[0],
                position: item.args[1],
            }),
            2 => {
                if let Some(kind) = ItemKind::try_from_u8(item.args[0]) {
                    let pos = item.args[1];
                    specials.power_ups.push(PowerUpSpawn {
                        kind,
                        pixel_x: i32::from(((pos & 15) << 4) | 8),
                        pixel_y: i32::from((pos & 240) | 8),
                    });
                }
            }
            3 => specials.special_spawns.push(SpecialSpawn::Mellows),
            4 => {
                let raw_type = item.args[0];
                let decoded = decode_elevator_info(raw_type);
                specials.elevators.push(ElevatorRecord {
                    raw_type,
                    upward: decoded.upward,
                    destination: decoded.destination,
                    raw_record_index: index as u32,
                });
            }
            5 => {
                let byte = item.args[0];
                specials.tourian.push(TourianSpawn::Cannon {
                    instruction_list: item.item_type >> 4,
                    pixel_x: i32::from((byte << 4) | 7),
                    pixel_y: i32::from((byte & 240) | 7),
                });
            }
            6 => specials.tourian.push(TourianSpawn::MotherBrain),
            7 => specials.tourian.push(TourianSpawn::Zebetite {
                slot: (item.item_type & 240) >> 4,
            }),
            8 => specials.tourian.push(TourianSpawn::RinkaSpawner {
                spawner: item.item_type >> 4,
            }),
            9 => {
                let door = decode_door_info(item.args[0]);
                let pixel_x = match door.side {
                    DoorSide::Left => DOOR_LEFT_PIXEL_X,
                    DoorSide::Right => DOOR_RIGHT_PIXEL_X,
                };
                specials.special_doors.push(DoorTemplate {
                    side: door.side,
                    lock_kind: door.kind,
                    pixel_x,
                    pixel_y: DOOR_PIXEL_Y,
                    raw_record_index: index as u32,
                });
            }
            10 => specials.palette_change = true,
            _ => {}
        }
    }
    specials
}

/// 解析目标格：越界 / 空房 / 越界房号 / 无实例 / 有效实例。
pub fn resolve_cell_target(
    grid: &AreaMapGrid,
    x: u8,
    y: u8,
    room_count: usize,
) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
    grid.resolve_cell_target(x, y, |raw| usize::from(raw) < room_count)
}

/// 解析门在相邻格（同区）的目标实例。
pub fn door_target(
    grid: &AreaMapGrid,
    x: u8,
    y: u8,
    side: DoorSide,
    room_count: usize,
) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
    let target_x = match side {
        DoorSide::Left => x.checked_sub(1),
        DoorSide::Right => x.checked_add(1),
    };
    match target_x {
        Some(target_x) => {
            let (target, unresolved) = resolve_cell_target(grid, target_x, y, room_count);
            (target, if target.is_some() { None } else { unresolved })
        }
        None => (None, Some(UnresolvedReason::OutOfBounds)),
    }
}

fn make_door_edge(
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

fn make_elevator_edge(
    grids: &[AreaMapGrid],
    room_counts: &[usize; AREA_COUNT],
    source: RoomCellRef,
    record: &ElevatorRecord,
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
            let index = usize::from(destination_area.raw());
            if let Some(grid) = grids.get(index) {
                let (target, unresolved) = resolve_cell_target(
                    grid,
                    source.map_x,
                    target_y,
                    room_counts.get(index).copied().unwrap_or(0),
                );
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

fn make_open_edge(grid: &AreaMapGrid, source: RoomCellRef, direction: ScrollDirection, room_count: usize) -> OpenEdge {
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
            let (target, unresolved) = resolve_cell_target(grid, target_x, target_y, room_count);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn item(map_x: u8, map_y: u8, item_type: u8, args: [u8; 3]) -> SpecialItem {
        SpecialItem {
            map_x,
            map_y,
            item_type,
            args,
        }
    }

    #[test]
    fn convert_specials_handles_all_record_types() {
        let items = vec![
            item(1, 2, 0x21, [5, 6, 0]),
            item(1, 2, 0x02, [0, 0x35, 0]),
            item(1, 2, 3, [0, 0, 0]),
            item(1, 2, 4, [1, 0, 0]),
            item(1, 2, 0x25, [0x3A, 0, 0]),
            item(1, 2, 6, [0, 0, 0]),
            item(1, 2, 0x37, [0, 0, 0]),
            item(1, 2, 0x48, [0, 0, 0]),
            item(1, 2, 9, [0xD1, 0, 0]),
            item(1, 2, 10, [0, 0, 0]),
            item(9, 9, 4, [1, 0, 0]),
        ];
        let specials = convert_specials_for_cell(&items, 1, 2);
        assert_eq!(specials.special_spawns.len(), 2);
        assert!(matches!(
            specials.special_spawns[0],
            SpecialSpawn::MapEnemy {
                slot: 2,
                enemy_type: 5,
                position: 6
            }
        ));
        assert!(matches!(specials.special_spawns[1], SpecialSpawn::Mellows));
        assert_eq!(specials.power_ups.len(), 1);
        assert_eq!(specials.power_ups[0].kind, ItemKind::try_from_u8(0).expect("kind"));
        assert_eq!(
            (specials.power_ups[0].pixel_x, specials.power_ups[0].pixel_y),
            (0x58, 0x38)
        );
        assert_eq!(specials.elevators.len(), 1);
        assert_eq!(specials.elevators[0].raw_type, 1);
        assert_eq!(specials.elevators[0].raw_record_index, 3);
        assert_eq!(specials.tourian.len(), 4);
        assert!(matches!(
            specials.tourian[0],
            TourianSpawn::Cannon {
                instruction_list: 2,
                pixel_x: 0xA7,
                pixel_y: 0x37
            }
        ));
        assert!(matches!(specials.tourian[1], TourianSpawn::MotherBrain));
        assert!(matches!(specials.tourian[2], TourianSpawn::Zebetite { slot: 3 }));
        assert!(matches!(specials.tourian[3], TourianSpawn::RinkaSpawner { spawner: 4 }));
        assert_eq!(specials.special_doors.len(), 1);
        assert_eq!(specials.special_doors[0].side, DoorSide::Left);
        assert_eq!(specials.special_doors[0].lock_kind, game_core::DoorKind::Blue);
        assert_eq!(specials.special_doors[0].raw_record_index, 8);
        assert!(specials.palette_change);
    }

    #[test]
    fn resolve_target_reports_each_unresolved_reason() {
        let area = AreaId::from_raw(0);
        let mut grid = AreaMapGrid::empty(area, 4, 4);
        let instance = RoomInstance {
            cell: RoomCellRef::new(area, 1, 1),
            room: RoomKey::new(area, 0),
            specials: CellSpecials::default(),
        };
        assert!(grid.set_cell(1, 1, 0, Some(instance)));
        assert!(grid.set_cell(2, 1, 200, None));
        assert!(grid.set_cell(0, 0, 7, None));
        assert_eq!(
            resolve_cell_target(&grid, 9, 9, 50),
            (None, Some(UnresolvedReason::OutOfBounds))
        );
        assert_eq!(
            resolve_cell_target(&grid, 3, 3, 50),
            (None, Some(UnresolvedReason::EmptyCell))
        );
        assert_eq!(
            resolve_cell_target(&grid, 2, 1, 50),
            (None, Some(UnresolvedReason::OutOfRangeRoom))
        );
        assert_eq!(
            resolve_cell_target(&grid, 0, 0, 50),
            (None, Some(UnresolvedReason::NoInstance))
        );
        assert_eq!(
            resolve_cell_target(&grid, 1, 1, 50),
            (Some(RoomCellRef::new(area, 1, 1)), None)
        );
    }

    #[test]
    fn door_target_and_side_swapping() {
        let area = AreaId::from_raw(0);
        let mut grid = AreaMapGrid::empty(area, 4, 4);
        for x in 0..4u8 {
            let instance = RoomInstance {
                cell: RoomCellRef::new(area, x, 0),
                room: RoomKey::new(area, 0),
                specials: CellSpecials::default(),
            };
            assert!(grid.set_cell(x, 0, 0, Some(instance)));
        }
        let (target, unresolved) = door_target(&grid, 1, 0, DoorSide::Right, 10);
        assert_eq!(target, Some(RoomCellRef::new(area, 2, 0)));
        assert_eq!(unresolved, None);
        let template = DoorTemplate {
            side: DoorSide::Right,
            lock_kind: game_core::DoorKind::Red,
            pixel_x: DOOR_RIGHT_PIXEL_X,
            pixel_y: DOOR_PIXEL_Y,
            raw_record_index: 0,
        };
        let edge = make_door_edge(RoomCellRef::new(area, 1, 0), &template, target, unresolved);
        assert_eq!(edge.target_side, Some(DoorSide::Left));
        assert_eq!(edge.arrival_pixel, Some((DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y)));
        assert_eq!(
            door_target(&grid, 0, 0, DoorSide::Left, 10),
            (None, Some(UnresolvedReason::OutOfBounds))
        );
    }

    #[test]
    fn convert_from_assets_builds_valid_pack() {
        if !assets::ensure_ready() {
            return;
        }
        let (pack, report) = convert_from_assets().expect("conversion");
        assert_eq!(pack.schema_version, CONTENT_SCHEMA_VERSION);
        assert_eq!(pack.areas.len(), 5);
        assert_eq!(pack.grids.len(), 5);
        assert_eq!(pack.rooms.len(), 193);
        assert_eq!(pack.graph.elevator_edges.len(), 11);
        assert_eq!(
            pack.graph
                .elevator_edges
                .iter()
                .filter(|edge| edge.legacy_quirk)
                .count(),
            2
        );
        assert_eq!(pack.graph.elevator_edges.iter().filter(|edge| edge.ending).count(), 1);
        assert_eq!(
            pack.graph
                .elevator_edges
                .iter()
                .filter(|edge| !edge.ending && !edge.legacy_quirk && edge.target.is_some())
                .count(),
            8
        );
        assert_eq!(report.instances, 2278);
        assert_eq!(report.out_of_range_cells.get(&0), None);
        assert_eq!(report.out_of_range_cells.get(&1), Some(&1));
        assert_eq!(report.out_of_range_cells.get(&2), Some(&50));
        assert_eq!(report.out_of_range_cells.get(&3), Some(&210));
        assert_eq!(report.out_of_range_cells.get(&4), Some(&16));
        assert!(pack.validate().is_ok());
        assert_eq!(pack.checksum.len(), 64);
        assert!(pack.verify_checksum());
        assert_eq!(pack.assets.len(), 7);
        assert_eq!(pack.assets[0].id, 0);
        assert_eq!(pack.assets[0].kind, AssetKind::Tileset);
        assert_eq!(pack.assets[1].kind, AssetKind::Palette);
        assert_eq!(pack.assets[6].id, 6);
        assert_eq!(pack.assets[6].kind, AssetKind::SpritePage);
        let (again, again_report) = convert_from_assets().expect("second conversion");
        assert_eq!(pack.checksum, again.checksum);
        assert_eq!(report, again_report);
    }

    #[test]
    fn legacy_quirk_elevator_is_classified_correctly() {
        assert!(is_legacy_quirk_elevator(1, 22, 11, 129));
        assert!(is_legacy_quirk_elevator(2, 7, 18, 129));
        assert!(!is_legacy_quirk_elevator(1, 22, 13, 129));
        assert!(!is_legacy_quirk_elevator(0, 22, 11, 129));
        assert!(!is_legacy_quirk_elevator(1, 22, 11, 1));
    }
}
