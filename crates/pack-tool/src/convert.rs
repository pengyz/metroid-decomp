//! NES 房间内容 → `ContentPack` 转换器（Task 3）。
//!
//! 输入为已就绪的 `game-data` 资产包（ROM 解码结果）；输出为
//! `game_core::content::ContentPack`（纯值模型，不接入运行时）。
//! `game-data` 保持独立（不依赖 `game-core`）；本工具同时消费两边的公共 API。
//! 转换器读取 NES 内容的旧参考解码位于本 crate 的 `reference` 模块（仅离线工具使用；
//! 运行时 `game-core` 不依赖）。

use crate::graph::build_room_graph;
pub use crate::graph::{door_target, is_legacy_quirk_elevator, make_door_edge, resolve_cell_target};
use crate::reference::{decode_door_info, decode_elevator_info, template_objects, tile_layout};
#[cfg(test)]
use game_core::content::UnresolvedReason;
use game_core::content::{
    AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, CellSpecials, ContentPack, ConversionReport,
    DoorTemplate, ElevatorRecord, PowerUpSpawn, RoomCellRef, RoomDefinition, RoomInstance, RoomType, SpecialSpawn,
    TileCell, TourianSpawn, CONTENT_SCHEMA_VERSION, DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y, DOOR_RIGHT_PIXEL_X,
};
use game_core::{AreaId, DoorSide, ItemKind, RoomKey};
use game_data::area::items::SpecialItem;
use game_data::assets;

/// 区域显示名（现代命名；NES 数据无名字字段）。
pub const AREA_NAMES: [&str; 5] = ["Brinstar", "Norfair", "Kraid", "Tourian", "Ridley"];
/// 区域数量。
pub const AREA_COUNT: usize = 5;
/// 世界地图/地图格的边长。
pub const MAP_SIDE: usize = 32;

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
            let layout =
                tile_layout(raw, room_u8).ok_or_else(|| format!("区域 {raw} 房间 {room_u8}: 旧房间布局解码失败"))?;
            let tiles = layout
                .cells
                .iter()
                .map(|cell| TileCell::new(cell.tile.tile, cell.tile.palette, cell.passable))
                .collect();
            let objects = template_objects(raw, room_u8)
                .ok_or_else(|| format!("区域 {raw} 房间 {room_u8}: 旧房间对象模板解码失败"))?;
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
                tileset: Some(0),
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

    let graph = build_room_graph(&grids, &rooms)?;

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
        id: game_core::content::NES_TILESET_ASSET_ID,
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
            id: game_core::content::NES_PALETTE_ASSET_ID_BASE + bank as u16,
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
        id: game_core::content::NES_SPRITES_ASSET_ID,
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
    let gfx_info = assets::gfx_info();
    assets_vec.push(AssetRef {
        id: game_core::content::NES_GFX_INFO_ASSET_ID,
        name: "nes.gfxinfo".to_string(),
        kind: AssetKind::Other,
        sha256: game_core::hash::sha256_hex(gfx_info),
        byte_len: gfx_info.len() as u32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: rom_sha256.clone(),
        },
        license: None,
        attribution: None,
    });
    for area in 0..AREA_COUNT {
        let blob = assets::enemy_sprites_blob(area as u8);
        assets_vec.push(AssetRef {
            id: game_core::content::NES_ENEMY_SPRITES_ASSET_ID_BASE + area as u16,
            name: format!("nes.enemy_sprites.{area}"),
            kind: AssetKind::SpritePage,
            sha256: game_core::hash::sha256_hex(blob),
            byte_len: blob.len() as u32,
            source: AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha256.clone(),
            },
            license: None,
            attribution: None,
        });
    }
    for (id, name, kind, bytes) in [
        (
            game_core::content::NES_PAL_DATA_ASSET_ID,
            "nes.pal.data",
            AssetKind::Palette,
            assets::pal_data(),
        ),
        (
            game_core::content::NES_PAL_OFFS_ASSET_ID,
            "nes.pal.offs",
            AssetKind::Other,
            assets::pal_offs(),
        ),
        (
            game_core::content::NES_INTRO_SCREEN_ASSET_ID,
            "nes.intro_screen",
            AssetKind::Other,
            assets::vram_intro(),
        ),
        (
            game_core::content::NES_START_SCREEN_ASSET_ID,
            "nes.start_screen",
            AssetKind::Other,
            assets::vram_start_continue(),
        ),
        (
            game_core::content::NES_INTRO_STARS_DATA_ASSET_ID,
            "nes.intro_stars_data",
            AssetKind::Other,
            assets::intro_stars_data(),
        ),
        (
            game_core::content::NES_INTRO_STAR_PALETTES_ASSET_ID,
            "nes.intro_star_palettes",
            AssetKind::Palette,
            assets::intro_star_palettes(),
        ),
        (
            game_core::content::NES_RUNTIME_PACK_ASSET_ID,
            "nes.runtime_pack",
            AssetKind::Other,
            assets::runtime_pack_bytes(),
        ),
    ] {
        assets_vec.push(AssetRef {
            id,
            name: name.to_string(),
            kind,
            sha256: game_core::hash::sha256_hex(bytes),
            byte_len: bytes.len() as u32,
            source: AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha256.clone(),
            },
            license: None,
            attribution: None,
        });
    }
    assets_vec.sort_by_key(|asset| asset.id);

    let mut pack = ContentPack {
        schema_version: CONTENT_SCHEMA_VERSION,
        areas,
        grids,
        rooms,
        graph,
        assets: assets_vec,
        frames: Vec::new(),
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
            resolve_cell_target(&grid, 9, 9, |raw| usize::from(raw) < 50),
            (None, Some(UnresolvedReason::OutOfBounds))
        );
        assert_eq!(
            resolve_cell_target(&grid, 3, 3, |raw| usize::from(raw) < 50),
            (None, Some(UnresolvedReason::EmptyCell))
        );
        assert_eq!(
            resolve_cell_target(&grid, 2, 1, |raw| usize::from(raw) < 50),
            (None, Some(UnresolvedReason::OutOfRangeRoom))
        );
        assert_eq!(
            resolve_cell_target(&grid, 0, 0, |raw| usize::from(raw) < 50),
            (None, Some(UnresolvedReason::NoInstance))
        );
        assert_eq!(
            resolve_cell_target(&grid, 1, 1, |raw| usize::from(raw) < 50),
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
        let (target, unresolved) = door_target(&grid, 1, 0, DoorSide::Right, |raw| usize::from(raw) < 10);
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
            door_target(&grid, 0, 0, DoorSide::Left, |raw| usize::from(raw) < 10),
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
        assert_eq!(pack.assets.len(), 20);
        assert_eq!(pack.assets[0].id, 0);
        assert_eq!(pack.assets[0].kind, AssetKind::Tileset);
        assert_eq!(pack.assets[1].kind, AssetKind::Palette);
        assert_eq!(pack.assets[6].id, 6);
        assert_eq!(pack.assets[6].kind, AssetKind::SpritePage);
        assert_eq!(pack.assets[7].id, 7);
        assert_eq!(pack.assets[7].kind, AssetKind::Other);
        assert_eq!(pack.assets[7].name, "nes.gfxinfo");
        assert_eq!(pack.assets[8].id, 8);
        assert_eq!(pack.assets[8].name, "nes.enemy_sprites.0");
        assert_eq!(pack.assets[8].kind, AssetKind::SpritePage);
        assert_eq!(pack.assets[12].id, 12);
        assert_eq!(pack.assets[13].name, "nes.pal.data");
        assert_eq!(pack.assets[13].kind, AssetKind::Palette);
        assert_eq!(pack.assets[14].name, "nes.pal.offs");
        assert_eq!(pack.assets[18].name, "nes.intro_star_palettes");
        assert_eq!(pack.assets[18].kind, AssetKind::Palette);
        assert_eq!(pack.assets[19].id, 19);
        assert_eq!(pack.assets[19].name, "nes.runtime_pack");
        assert_eq!(pack.assets[19].kind, AssetKind::Other);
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
