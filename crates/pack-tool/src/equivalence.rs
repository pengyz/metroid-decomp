//! Task 4 `content-equivalence`：NES 旧解码路径与 Task 3 `ContentPack` 转换器的字段级等价证明。
//!
//! 参考侧（D_nes）独立地从 `game-data::assets` 与原始房间/结构流过扫描重算：
//! tile/palette 网格与特项由本模块独立解码；对象顺序与 `raw_record_index`
//! 由本模块独立的 `parse_room` 对象段扫描得出，并与离线 `reference` 旧模板解码交叉校验。
//! 比较覆盖 5 区域 × 32×32 地图格、193 房间定义、实例与逐格特项、门/电梯/开放边、
//! 区域头、资产表与转换报告数值统计；`notes` 为人类可读日志，不参与等价比较。
//!
//! 没有 ROM/资产包时由门禁显式 SKIP；本模块的 synthetic fixture 不依赖 ROM，常跑。

use std::collections::BTreeMap;

use game_core::content::{
    AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, CellSpecials, ContentPack, ConversionReport,
    DoorEdge, DoorTemplate, ElevatorEdge, ElevatorRecord, EnemySpawn, OpenEdge, PipeBugHoleSpawn, PowerUpSpawn,
    RoomCellRef, RoomDefinition, RoomGraph, RoomInstance, RoomObject, RoomType, SpecialSpawn, StatueSpawn, TileCell,
    TourianSpawn, UnresolvedReason, CONTENT_SCHEMA_VERSION, DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y, DOOR_RIGHT_PIXEL_X,
};
use game_core::hash::sha256_hex;
use game_core::room::{RoomDoor, RoomElevator};
use game_core::{AreaId, DoorKind, DoorSide, ElevatorDestination, ItemKind, RoomKey, ScrollDirection, StatueKind};
use game_data::area::items::SpecialItem;
use game_data::assets;

const AREA_COUNT: usize = 5;
const AREA_NAMES: [&str; AREA_COUNT] = ["Brinstar", "Norfair", "Kraid", "Tourian", "Ridley"];
const MAP_SIDE: usize = 32;
const LEGACY_ELEVATOR_RAW: u8 = 129;
const ENDING_ELEVATOR_RAW: u8 = 143;
const NES_ROM_SHA256: &str = "e6e6b7014685adae447ebb3833242815747bc1e5df83ade79f693fb67cf565b6";

/// 等价器独立门解码（不使用转换器/reference 的共享实现，避免同义反复）。
fn eq_decode_door_info(info: u8) -> RoomDoor {
    let side = if info & 16 != 0 {
        DoorSide::Left
    } else {
        DoorSide::Right
    };
    let kind = match info & 3 {
        0 => DoorKind::Red,
        1 => DoorKind::Blue,
        2 => DoorKind::Missile,
        _ => DoorKind::BlueWithMusicSwap,
    };
    RoomDoor { side, kind }
}

/// 等价器独立电梯解码（不使用转换器/reference 的共享实现，避免同义反复）。
fn eq_decode_elevator_info(info: u8) -> RoomElevator {
    let upward = info & 128 != 0;
    let destination = if info == 143 {
        ElevatorDestination::Ending
    } else if upward {
        let area = if info == 132 { 1 } else { 0 };
        ElevatorDestination::Area(AreaId::from_raw(area))
    } else {
        ElevatorDestination::Area(AreaId::from_raw(info & 15))
    };
    RoomElevator { destination, upward }
}
const MAX_DIFFS: usize = 50;

/// 旧解码路径（D_nes）独立重算出的参考内容包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencePack {
    /// 区域定义（从 AreaHeader + WorldMap 起点格重算）。
    pub areas: Vec<AreaDefinition>,
    /// 各区域地图网格（raw 房间号 + 逐格实例）。
    pub grids: Vec<AreaMapGrid>,
    /// 房间定义（模板：tiles + 对象段）。
    pub rooms: Vec<RoomDefinition>,
    /// 各区域 RoomPtrs 数量（与 `convert` 的越界判定一致）。
    pub room_counts: Vec<usize>,
    /// 资产表（NES 旧素材；v2 全局资产表）。
    pub assets: Vec<AssetRef>,
}

/// 字段级比较结果（确定性顺序；`diffs` 截断到 `MAX_DIFFS`，`diff_count` 记录总数）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareOutcome {
    /// 前若干条差异（截断）。
    pub diffs: Vec<String>,
    /// 差异总数。
    pub diff_count: usize,
}

/// `content-equivalence` 报告（写入 `--report` JSON，也可用于基线）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquivalenceReport {
    /// 是否等价（无差异 + synthetic fixture 通过）。
    pub ok: bool,
    /// 比较项总数（实体级粗粒度计数）。
    pub comparisons: usize,
    /// 差异数。
    pub diff_count: usize,
    /// 差异摘录（最多 `MAX_DIFFS` 条）。
    pub diffs: Vec<String>,
    /// ContentPack checksum。
    pub checksum: String,
    /// schema 版本。
    pub schema_version: u32,
    /// 房间定义数。
    pub rooms: usize,
    /// 实例数。
    pub instances: usize,
    /// 门边数。
    pub door_edges: usize,
    /// 电梯边数。
    pub elevator_edges: usize,
    /// 开放边数。
    pub open_edges: usize,
    /// legacy_quirk 电梯边数。
    pub legacy_quirks: usize,
    /// 未解析边数。
    pub unresolved_edges: usize,
    /// 各区域越界房号格数。
    pub out_of_range_cells: BTreeMap<u8, usize>,
    /// synthetic fixture 是否通过。
    pub synthetic_ok: bool,
}

impl EquivalenceReport {
    /// 序列化为带缩进的确定性 JSON 报告。
    #[must_use]
    pub fn to_json(&self) -> String {
        let out_of_range: BTreeMap<String, usize> = self
            .out_of_range_cells
            .iter()
            .map(|(area, count)| (area.to_string(), *count))
            .collect();
        serde_json::json!({
            "ok": self.ok,
            "comparisons": self.comparisons,
            "diff_count": self.diff_count,
            "diffs": self.diffs,
            "checksum": self.checksum,
            "schema_version": self.schema_version,
            "rooms": self.rooms,
            "instances": self.instances,
            "door_edges": self.door_edges,
            "elevator_edges": self.elevator_edges,
            "open_edges": self.open_edges,
            "legacy_quirks": self.legacy_quirks,
            "unresolved_edges": self.unresolved_edges,
            "out_of_range_cells": out_of_range,
            "synthetic_ok": self.synthetic_ok,
        })
        .to_string()
    }
}

struct DiffCollector {
    diffs: Vec<String>,
    count: usize,
}

impl DiffCollector {
    fn new() -> Self {
        Self {
            diffs: Vec::new(),
            count: 0,
        }
    }

    fn add(&mut self, message: String) {
        self.count += 1;
        if self.diffs.len() < MAX_DIFFS {
            self.diffs.push(message);
        }
    }

    fn merge(&mut self, messages: Vec<String>) {
        for message in messages {
            self.add(message);
        }
    }

    fn into_outcome(self) -> CompareOutcome {
        CompareOutcome {
            diffs: self.diffs,
            diff_count: self.count,
        }
    }
}

fn has_assets() -> bool {
    assets::ensure_ready()
}

struct ObjectScanSummary {
    object_door_count: usize,
    elevator_record_count: usize,
}

fn independent_room_objects(area: u8, room: u8) -> Result<(Vec<RoomObject>, ObjectScanSummary), String> {
    let streams = assets::room_streams(area).ok_or_else(|| format!("区域 {area}: room_streams 不可用"))?;
    let stream = *streams
        .get(usize::from(room))
        .ok_or_else(|| format!("区域 {area} 房间 {room}: 房间流越界"))?;
    let (room_def, _) =
        game_data::parse_room(stream).ok_or_else(|| format!("区域 {area} 房间 {room}: parse_room 失败"))?;
    let mut objects = Vec::new();
    let mut index = 0usize;
    let mut record_index = 0u32;
    let mut statue_seen = false;
    let mut summary = ObjectScanSummary {
        object_door_count: 0,
        elevator_record_count: 0,
    };
    while let Some(&first) = room_def.tail.get(index) {
        if first == 255 {
            break;
        }
        let kind = first & 15;
        let stride = match kind {
            1 => 3,
            2 => 2,
            3 => 3,
            4 => 2,
            5 => 5,
            6 => 1,
            7 => 3,
            _ => break,
        };
        let info = room_def.tail.get(index + 1).copied().unwrap_or(0);
        let third = room_def.tail.get(index + 2).copied().unwrap_or(0);
        match kind {
            1 => objects.push(RoomObject::Enemy(EnemySpawn {
                slot: first >> 4,
                enemy_type: info & 63,
                special_attributes: info & 192,
                pixel_x: i32::from((third << 4) | 12),
                pixel_y: i32::from((third & 240) | 8),
            })),
            2 => {
                let door = eq_decode_door_info(info);
                let pixel_x = match door.side {
                    DoorSide::Left => DOOR_LEFT_PIXEL_X,
                    DoorSide::Right => DOOR_RIGHT_PIXEL_X,
                };
                objects.push(RoomObject::Door(DoorTemplate {
                    side: door.side,
                    lock_kind: door.kind,
                    pixel_x,
                    pixel_y: DOOR_PIXEL_Y,
                    raw_record_index: record_index,
                }));
                summary.object_door_count += 1;
            }
            4 => summary.elevator_record_count += 1,
            6 => {
                if !statue_seen {
                    statue_seen = true;
                    objects.push(RoomObject::Statue(StatueSpawn {
                        kind: StatueKind::Kraid,
                    }));
                    objects.push(RoomObject::Statue(StatueSpawn {
                        kind: StatueKind::Ridley,
                    }));
                }
            }
            7 => objects.push(RoomObject::PipeBugHole(PipeBugHoleSpawn {
                enemy_slot: first & 240,
                enemy_type: info,
                pixel_x: i32::from(third << 4),
                pixel_y: i32::from((third & 240) | 8),
            })),
            _ => {}
        }
        index += stride;
        record_index += 1;
    }
    Ok((objects, summary))
}

fn check_objects_against_reference(
    old_objects: &[RoomObject],
    objects: &[RoomObject],
    object_door_count: usize,
    area: u8,
    room: u8,
) -> Result<(), String> {
    fn enemies(objects: &[RoomObject]) -> Vec<&EnemySpawn> {
        objects
            .iter()
            .filter_map(|object| match object {
                RoomObject::Enemy(spawn) => Some(spawn),
                _ => None,
            })
            .collect()
    }
    fn pipe_bugs(objects: &[RoomObject]) -> Vec<&PipeBugHoleSpawn> {
        objects
            .iter()
            .filter_map(|object| match object {
                RoomObject::PipeBugHole(spawn) => Some(spawn),
                _ => None,
            })
            .collect()
    }
    fn statues(objects: &[RoomObject]) -> Vec<&StatueSpawn> {
        objects
            .iter()
            .filter_map(|object| match object {
                RoomObject::Statue(spawn) => Some(spawn),
                _ => None,
            })
            .collect()
    }
    fn doors(objects: &[RoomObject]) -> Vec<&DoorTemplate> {
        objects
            .iter()
            .filter_map(|object| match object {
                RoomObject::Door(door) => Some(door),
                _ => None,
            })
            .collect()
    }
    if enemies(objects) != enemies(old_objects) {
        return Err(format!("区域 {area} 房间 {room}: 独立扫描敌记录与旧模板不一致"));
    }
    if pipe_bugs(objects) != pipe_bugs(old_objects) {
        return Err(format!("区域 {area} 房间 {room}: 独立扫描管道虫记录与旧模板不一致"));
    }
    if statues(objects) != statues(old_objects) {
        return Err(format!("区域 {area} 房间 {room}: 独立扫描雕像与旧模板不一致"));
    }
    let scanned_doors = doors(objects);
    if scanned_doors.len() != object_door_count {
        return Err(format!(
            "区域 {area} 房间 {room}: 对象段门数 scanned={} 与旧模板门数 {} 不一致",
            scanned_doors.len(),
            object_door_count
        ));
    }
    if scanned_doors != doors(old_objects) {
        return Err(format!("区域 {area} 房间 {room}: 独立扫描门与旧模板不一致"));
    }
    Ok(())
}

/// 由旧解码路径重建参考内容包（D_nes）。需要 ROM 派生的资产包。
pub fn build_reference_from_assets() -> Result<ReferencePack, String> {
    if !has_assets() {
        return Err(
            "资产包未就绪：先运行 `cargo run -p pack-tool -- extract --rom \"rom/Metroid (USA).nes\" --out assets/metroid.pack`"
                .to_string(),
        );
    }
    let world_map = assets::world_map();
    if world_map.len() != MAP_SIDE * MAP_SIDE {
        return Err(format!("world_map 长度 {} != {}", world_map.len(), MAP_SIDE * MAP_SIDE));
    }
    let mut areas = Vec::with_capacity(AREA_COUNT);
    let mut grids = Vec::with_capacity(AREA_COUNT);
    let mut rooms = Vec::new();
    let mut room_counts = Vec::with_capacity(AREA_COUNT);

    for area_index in 0..AREA_COUNT {
        let raw_area = area_index as u8;
        let area = AreaId::from_raw(raw_area);
        let header = assets::area_header(raw_area);
        let items = assets::items(raw_area);
        let room_count = assets::room_streams(raw_area).map_or(0, |streams| streams.len());
        room_counts.push(room_count);

        let mut room_objects: Vec<Vec<RoomObject>> = Vec::with_capacity(room_count);
        let mut room_object_door_counts: Vec<usize> = Vec::with_capacity(room_count);
        for room_index in 0..room_count {
            let room_raw = u8::try_from(room_index).map_err(|_| format!("区域 {raw_area}: 房间序号溢出"))?;
            let (objects, summary) = independent_room_objects(raw_area, room_raw)?;
            if summary.elevator_record_count > 0 {
                return Err(format!(
                    "区域 {raw_area} 房间 {room_raw}: 对象段出现 kind4 电梯记录，转换器当前未覆盖"
                ));
            }
            let old_objects = crate::reference::template_objects(raw_area, room_raw)
                .ok_or_else(|| format!("旧模板解码失败：区域 {raw_area} 房间 {room_raw}"))?;
            check_objects_against_reference(&old_objects, &objects, summary.object_door_count, raw_area, room_raw)?;
            room_objects.push(objects);
            room_object_door_counts.push(summary.object_door_count);
        }

        let mut grid = AreaMapGrid::empty(area, MAP_SIDE as u8, MAP_SIDE as u8);
        for y in 0..MAP_SIDE {
            for x in 0..MAP_SIDE {
                let raw_room = world_map[y * MAP_SIDE + x];
                let instance = if raw_room == 255 {
                    None
                } else if usize::from(raw_room) < room_count {
                    let specials = reference_specials(
                        items,
                        raw_area,
                        raw_room,
                        x as u8,
                        y as u8,
                        room_object_door_counts[usize::from(raw_room)],
                    )?;
                    Some(RoomInstance {
                        cell: RoomCellRef::new(area, x as u8, y as u8),
                        room: RoomKey::new(area, raw_room),
                        specials,
                    })
                } else {
                    None
                };
                if !grid.set_cell(x as u8, y as u8, raw_room, instance) {
                    return Err(format!("区域 {raw_area}: 地图格 ({x},{y}) 写入失败"));
                }
            }
        }

        let start_raw = grid
            .cell(header.map_x, header.map_y)
            .map_or(255, |cell| cell.raw_room_number);
        areas.push(AreaDefinition {
            area,
            name: AREA_NAMES[area_index].to_string(),
            start_cell: (header.map_x, header.map_y),
            start_room: RoomKey::new(area, start_raw),
            music_flag: header.music_flag,
            enemy_damage: header.enemy_damage,
            item_rooms: header.item_rooms,
            samus_y: header.samus_y,
        });

        for room_index in 0..room_count {
            let room_raw = u8::try_from(room_index).map_err(|_| format!("区域 {raw_area}: 房间序号溢出"))?;
            let layout = reference_tile_layout(raw_area, room_raw)
                .ok_or_else(|| format!("区域 {raw_area} 房间 {room_raw}: 参考 tile 解码失败"))?;
            let objects = room_objects[room_index].clone();
            rooms.push(RoomDefinition {
                key: RoomKey::new(area, room_raw),
                width_tiles: REFERENCE_TILE_COLUMNS,
                height_tiles: REFERENCE_TILE_ROWS,
                tiles: layout.tiles,
                base_palette: layout.base_palette,
                tileset: Some(0),
                room_type: if room_raw == start_raw {
                    RoomType::Start
                } else {
                    RoomType::Normal
                },
                music: None,
                effect: None,
                objects,
                modern_objects: Vec::new(),
            });
        }
        grids.push(grid);
    }

    let rom_sha256 = NES_ROM_SHA256.to_string();
    let mut content_assets = Vec::new();
    let gfx = assets::gfx_data();
    content_assets.push(AssetRef {
        id: game_core::content::NES_TILESET_ASSET_ID,
        name: "nes.tileset.0".to_string(),
        kind: AssetKind::Tileset,
        sha256: sha256_hex(gfx),
        byte_len: gfx.len() as u32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: rom_sha256.clone(),
        },
        license: None,
        attribution: None,
    });
    for bank in 0..AREA_COUNT {
        let stream = assets::palette_stream(bank, 0).unwrap_or(&[]);
        content_assets.push(AssetRef {
            id: game_core::content::NES_PALETTE_ASSET_ID_BASE + bank as u16,
            name: format!("nes.palette.{bank}"),
            kind: AssetKind::Palette,
            sha256: sha256_hex(stream),
            byte_len: stream.len() as u32,
            source: AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha256.clone(),
            },
            license: None,
            attribution: None,
        });
    }
    let sprites = assets::sprite_data();
    content_assets.push(AssetRef {
        id: game_core::content::NES_SPRITES_ASSET_ID,
        name: "nes.sprites".to_string(),
        kind: AssetKind::SpritePage,
        sha256: sha256_hex(sprites),
        byte_len: sprites.len() as u32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: rom_sha256.clone(),
        },
        license: None,
        attribution: None,
    });
    let gfx_info = assets::gfx_info();
    content_assets.push(AssetRef {
        id: game_core::content::NES_GFX_INFO_ASSET_ID,
        name: "nes.gfxinfo".to_string(),
        kind: AssetKind::Other,
        sha256: sha256_hex(gfx_info),
        byte_len: gfx_info.len() as u32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: rom_sha256.clone(),
        },
        license: None,
        attribution: None,
    });
    for area in 0..AREA_COUNT {
        let blob = assets::enemy_sprites_blob(area as u8);
        content_assets.push(AssetRef {
            id: game_core::content::NES_ENEMY_SPRITES_ASSET_ID_BASE + area as u16,
            name: format!("nes.enemy_sprites.{area}"),
            kind: AssetKind::SpritePage,
            sha256: sha256_hex(blob),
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
        content_assets.push(AssetRef {
            id,
            name: name.to_string(),
            kind,
            sha256: sha256_hex(bytes),
            byte_len: bytes.len() as u32,
            source: AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha256.clone(),
            },
            license: None,
            attribution: None,
        });
    }
    content_assets.sort_by_key(|asset| asset.id);

    Ok(ReferencePack {
        areas,
        grids,
        rooms,
        room_counts,
        assets: content_assets,
    })
}

const REFERENCE_TILE_COLUMNS: u16 = 32;
const REFERENCE_TILE_ROWS: u16 = 30;
const REFERENCE_FILL_TILE: u16 = 255;
const REFERENCE_BLOCK_TILE_LIMIT: u16 = 160;

struct ReferenceTileLayout {
    tiles: Vec<TileCell>,
    base_palette: u8,
}

/// 独立于转换器/`content::load_room_layout` 的 tile/palette 参考解码：
/// 直接解析原始房间结构流与 metatile 表，复现旧房间绘制语义（fill + 结构叠加）。
fn reference_tile_layout(area: u8, room: u8) -> Option<ReferenceTileLayout> {
    if !assets::ensure_ready() {
        return None;
    }
    let stream = *assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    let structures = assets::structures(area)?;
    let metatiles = assets::metatile_defs(area)?;
    let base_palette = room_def.base_attr;
    let fill_palette = base_palette & 3;
    let columns = usize::from(REFERENCE_TILE_COLUMNS);
    let rows = usize::from(REFERENCE_TILE_ROWS);
    let mut tiles = vec![
        TileCell::new(
            REFERENCE_FILL_TILE,
            fill_palette,
            REFERENCE_FILL_TILE >= REFERENCE_BLOCK_TILE_LIMIT
        );
        columns * rows
    ];
    for object in &room_def.objects {
        let Some(data) = structures.get(usize::from(object.struct_idx)) else {
            continue;
        };
        let overrides_palette = object.attr != base_palette;
        let palette = object.attr & 3;
        let mut index = 0usize;
        let mut row = usize::from(object.pos >> 4) * 2;
        let base_column = usize::from(object.pos & 15) * 2;
        while row < rows {
            let Some(&head) = data.get(index) else { break };
            if head == 0xff {
                break;
            }
            index += 1;
            let count = match head & 15 {
                0 => 16usize,
                n => usize::from(n),
            };
            let mut column = base_column + usize::from(head >> 4) * 2;
            let mut remaining = count;
            while remaining > 0 {
                let Some(&metatile_index) = data.get(index) else {
                    // 结构流截断：旧解码器直接停画。
                    index = data.len();
                    break;
                };
                index += 1;
                let base = usize::from(metatile_index) * 4;
                let tiles4 = metatiles
                    .get(base..base + 4)
                    .map(|slice| {
                        let (def, _) = game_data::parse_metatile(slice).expect("slice len checked above");
                        [def.lr, def.ll, def.ur, def.ul]
                    })
                    .unwrap_or([0; 4]);
                for (k, &tile_id) in tiles4.iter().enumerate() {
                    let c = column + (k & 1);
                    let r = row + (k >> 1);
                    if c < columns && r < rows {
                        let cell = &mut tiles[r * columns + c];
                        let tile_u16 = u16::from(tile_id);
                        *cell = TileCell::new(
                            tile_u16,
                            if overrides_palette { palette } else { cell.palette },
                            tile_u16 >= REFERENCE_BLOCK_TILE_LIMIT,
                        );
                    }
                }
                column += 2;
                remaining -= 1;
                if column >= columns {
                    index += remaining;
                    break;
                }
            }
            row += 2;
        }
    }
    Some(ReferenceTileLayout { tiles, base_palette })
}

fn reference_specials(
    items: &[SpecialItem],
    area: u8,
    room: u8,
    map_x: u8,
    map_y: u8,
    _object_door_count: usize,
) -> Result<CellSpecials, String> {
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
                let decoded = eq_decode_elevator_info(raw_type);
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
                let door = eq_decode_door_info(item.args[0]);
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
    let _ = (area, room);
    Ok(specials)
}

fn resolve_cell_reference(
    grid: &AreaMapGrid,
    x: u8,
    y: u8,
    room_count: usize,
) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
    if x >= grid.width || y >= grid.height {
        return (None, Some(UnresolvedReason::OutOfBounds));
    }
    let Some(cell) = grid.cell(x, y) else {
        return (None, Some(UnresolvedReason::OutOfBounds));
    };
    if cell.raw_room_number == 255 {
        return (None, Some(UnresolvedReason::EmptyCell));
    }
    if let Some(instance) = &cell.instance {
        return (Some(instance.cell), None);
    }
    if usize::from(cell.raw_room_number) >= room_count {
        (None, Some(UnresolvedReason::OutOfRangeRoom))
    } else {
        (None, Some(UnresolvedReason::NoInstance))
    }
}

fn reference_door_target(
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
            let (target, unresolved) = resolve_cell_reference(grid, target_x, y, room_count);
            (target, if target.is_some() { None } else { unresolved })
        }
        None => (None, Some(UnresolvedReason::OutOfBounds)),
    }
}

fn reference_door_edge(
    source: RoomCellRef,
    template: &DoorTemplate,
    target: Option<RoomCellRef>,
    unresolved: Option<UnresolvedReason>,
) -> DoorEdge {
    let (target_side, arrival_pixel) = match target {
        Some(_) => {
            let opposite = match template.side {
                DoorSide::Left => DoorSide::Right,
                DoorSide::Right => DoorSide::Left,
            };
            let arrival_x = match opposite {
                DoorSide::Left => DOOR_LEFT_PIXEL_X,
                DoorSide::Right => DOOR_RIGHT_PIXEL_X,
            };
            (Some(opposite), Some((arrival_x, DOOR_PIXEL_Y)))
        }
        None => (None, None),
    };
    DoorEdge {
        source,
        side: template.side,
        pixel_position: (template.pixel_x, template.pixel_y),
        lock_kind: template.lock_kind,
        target,
        target_side,
        arrival_pixel,
        raw_record_index: template.raw_record_index,
        unresolved: if target.is_some() { None } else { unresolved },
    }
}

fn reference_is_legacy_quirk(area_raw: u8, map_x: u8, map_y: u8, raw_type: u8) -> bool {
    raw_type == LEGACY_ELEVATOR_RAW
        && ((area_raw == 1 && map_x == 22 && map_y == 11) || (area_raw == 2 && map_x == 7 && map_y == 18))
}

fn reference_elevator_edge(
    grids: &[AreaMapGrid],
    room_counts: &[usize],
    source: RoomCellRef,
    record: &ElevatorRecord,
) -> ElevatorEdge {
    let ending = record.raw_type == ENDING_ELEVATOR_RAW;
    let legacy_quirk = reference_is_legacy_quirk(source.area.raw(), source.map_x, source.map_y, record.raw_type);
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
                let (target, unresolved) = resolve_cell_reference(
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

fn reference_open_edge(
    grid: &AreaMapGrid,
    source: RoomCellRef,
    direction: ScrollDirection,
    room_count: usize,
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
            let (target, unresolved) = resolve_cell_reference(grid, target_x, target_y, room_count);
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

/// 由参考包独立重算期望的 RoomGraph（边序与转换器一致）。
#[must_use]
pub fn expected_graph(reference: &ReferencePack) -> RoomGraph {
    let room_index: BTreeMap<RoomKey, &RoomDefinition> = reference.rooms.iter().map(|room| (room.key, room)).collect();
    let mut graph = RoomGraph::default();
    for (area_index, grid) in reference.grids.iter().enumerate() {
        let room_count = reference.room_counts.get(area_index).copied().unwrap_or(0);
        for y in 0..grid.height {
            for x in 0..grid.width {
                let Some(instance) = grid.instance(x, y) else {
                    continue;
                };
                let cell = instance.cell;
                let Some(definition) = room_index.get(&instance.room) else {
                    continue;
                };
                for object in &definition.objects {
                    if let RoomObject::Door(template) = object {
                        let (target, unresolved) = reference_door_target(grid, x, y, template.side, room_count);
                        graph
                            .door_edges
                            .push(reference_door_edge(cell, template, target, unresolved));
                    }
                }
                for template in &instance.specials.special_doors {
                    let (target, unresolved) = reference_door_target(grid, x, y, template.side, room_count);
                    graph
                        .door_edges
                        .push(reference_door_edge(cell, template, target, unresolved));
                }
                for record in &instance.specials.elevators {
                    graph.elevator_edges.push(reference_elevator_edge(
                        &reference.grids,
                        &reference.room_counts,
                        cell,
                        record,
                    ));
                }
                for direction in ScrollDirection::ALL {
                    graph
                        .open_edges
                        .push(reference_open_edge(grid, cell, direction, room_count));
                }
            }
        }
    }
    graph
}

fn reference_report(reference: &ReferencePack, graph: &RoomGraph) -> ConversionReport {
    let mut instances = 0usize;
    let mut out_of_range_cells = BTreeMap::new();
    for (area_index, grid) in reference.grids.iter().enumerate() {
        let room_count = reference.room_counts.get(area_index).copied().unwrap_or(0);
        for cell in &grid.cells {
            if cell.instance.is_some() {
                instances += 1;
            } else if cell.raw_room_number != 255 && usize::from(cell.raw_room_number) >= room_count {
                *out_of_range_cells.entry(area_index as u8).or_insert(0) += 1;
            }
        }
    }
    let legacy_quirks = graph.elevator_edges.iter().filter(|edge| edge.legacy_quirk).count();
    let unresolved_edges = graph.door_edges.iter().filter(|edge| edge.unresolved.is_some()).count()
        + graph
            .elevator_edges
            .iter()
            .filter(|edge| edge.unresolved.is_some())
            .count()
        + graph.open_edges.iter().filter(|edge| edge.unresolved.is_some()).count();
    ConversionReport {
        rooms_converted: reference.rooms.len(),
        instances,
        out_of_range_cells,
        unresolved_edges,
        legacy_quirks,
        notes: Vec::new(),
    }
}

fn reseal(pack: &mut ContentPack) {
    pack.reseal();
}

fn compare_edges<T: PartialEq + std::fmt::Debug>(
    label: &str,
    got: &[T],
    expected: &[T],
    collector: &mut DiffCollector,
) {
    if got == expected {
        return;
    }
    if got.len() != expected.len() {
        collector.add(format!("{label} len {} != {}", got.len(), expected.len()));
    }
    let mut shown = 0usize;
    for (index, (a, b)) in got.iter().zip(expected).enumerate() {
        if a != b {
            collector.add(format!("{label}[{index}] mismatch: got {a:?} expected {b:?}"));
            shown += 1;
            if shown >= 5 {
                break;
            }
        }
    }
}

/// 逐字段比较转换结果与参考包（确定性错误清单）。
pub fn compare_pack_detailed(pack: &ContentPack, reference: &ReferencePack) -> CompareOutcome {
    let mut collector = DiffCollector::new();

    if pack.schema_version != CONTENT_SCHEMA_VERSION {
        collector.add(format!(
            "schema_version {} != {CONTENT_SCHEMA_VERSION}",
            pack.schema_version
        ));
    }
    if let Err(errors) = pack.validate() {
        collector.merge(errors);
    }
    let recomputed = pack.canonical_checksum();
    if pack.checksum != recomputed {
        collector.add(format!(
            "checksum mismatch: got {} expected {recomputed}",
            pack.checksum
        ));
    }
    if !pack.frames.is_empty() {
        collector.add(format!("frames expected empty, got {}", pack.frames.len()));
    }

    if pack.areas.len() != reference.areas.len() {
        collector.add(format!("areas len {} != {}", pack.areas.len(), reference.areas.len()));
    }
    for (index, (got, expected)) in pack.areas.iter().zip(&reference.areas).enumerate() {
        if got != expected {
            collector.add(format!("areas[{index}] mismatch: got {got:?} expected {expected:?}"));
        }
    }

    if pack.grids.len() != reference.grids.len() {
        collector.add(format!("grids len {} != {}", pack.grids.len(), reference.grids.len()));
    }
    for (grid, expected_grid) in pack.grids.iter().zip(&reference.grids) {
        let area = expected_grid.area.raw();
        if grid.area != expected_grid.area {
            collector.add(format!("grid[{area}] area {:?} != {:?}", grid.area, expected_grid.area));
        }
        if grid.width != expected_grid.width || grid.height != expected_grid.height {
            collector.add(format!(
                "grid[{area}] size {}x{} != {}x{}",
                grid.width, grid.height, expected_grid.width, expected_grid.height
            ));
        }
        if grid.cells.len() != expected_grid.cells.len() {
            collector.add(format!(
                "grid[{area}] cells len {} != {}",
                grid.cells.len(),
                expected_grid.cells.len()
            ));
            continue;
        }
        for y in 0..expected_grid.height {
            for x in 0..expected_grid.width {
                let (Some(got), Some(expected)) = (grid.cell(x, y), expected_grid.cell(x, y)) else {
                    collector.add(format!("grid[{area}] cell ({x},{y}) missing"));
                    continue;
                };
                if got.raw_room_number != expected.raw_room_number {
                    collector.add(format!(
                        "grid[{area}] cell ({x},{y}) raw {} != {}",
                        got.raw_room_number, expected.raw_room_number
                    ));
                }
                match (&got.instance, &expected.instance) {
                    (None, None) => {}
                    (Some(got_instance), Some(expected_instance)) => {
                        if got_instance.cell != expected_instance.cell {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) instance cell {:?} != {:?}",
                                got_instance.cell, expected_instance.cell
                            ));
                        }
                        if got_instance.room != expected_instance.room {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) instance room {:?} != {:?}",
                                got_instance.room, expected_instance.room
                            ));
                        }
                        let g = &got_instance.specials;
                        let e = &expected_instance.specials;
                        if g.special_doors != e.special_doors {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) special_doors {:?} != {:?}",
                                g.special_doors, e.special_doors
                            ));
                        }
                        if g.power_ups != e.power_ups {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) power_ups {:?} != {:?}",
                                g.power_ups, e.power_ups
                            ));
                        }
                        if g.special_spawns != e.special_spawns {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) special_spawns {:?} != {:?}",
                                g.special_spawns, e.special_spawns
                            ));
                        }
                        if g.elevators != e.elevators {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) elevators {:?} != {:?}",
                                g.elevators, e.elevators
                            ));
                        }
                        if g.tourian != e.tourian {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) tourian {:?} != {:?}",
                                g.tourian, e.tourian
                            ));
                        }
                        if g.palette_change != e.palette_change {
                            collector.add(format!(
                                "grid[{area}] cell ({x},{y}) palette_change {} != {}",
                                g.palette_change, e.palette_change
                            ));
                        }
                    }
                    (got_some, expected_some) => {
                        collector.add(format!(
                            "grid[{area}] cell ({x},{y}) instance presence {} != {}",
                            got_some.is_some(),
                            expected_some.is_some()
                        ));
                    }
                }
            }
        }
    }

    if pack.rooms.len() != reference.rooms.len() {
        collector.add(format!("rooms len {} != {}", pack.rooms.len(), reference.rooms.len()));
    }
    for (got, expected) in pack.rooms.iter().zip(&reference.rooms) {
        if got.key != expected.key {
            collector.add(format!("room key {:?} != {:?}", got.key, expected.key));
            continue;
        }
        if got.width_tiles != expected.width_tiles || got.height_tiles != expected.height_tiles {
            collector.add(format!(
                "room {:?} size {}x{} != {}x{}",
                got.key, got.width_tiles, got.height_tiles, expected.width_tiles, expected.height_tiles
            ));
        }
        if got.tiles.len() != expected.tiles.len() {
            collector.add(format!(
                "room {:?} tiles len {} != {}",
                got.key,
                got.tiles.len(),
                expected.tiles.len()
            ));
        } else {
            let mut shown = 0usize;
            for (index, (a, b)) in got.tiles.iter().zip(&expected.tiles).enumerate() {
                if a != b {
                    let width = usize::from(expected.width_tiles).max(1);
                    collector.add(format!(
                        "room {:?} tile ({},{}) got {:?} expected {:?}",
                        got.key,
                        index % width,
                        index / width,
                        a,
                        b
                    ));
                    shown += 1;
                    if shown >= 5 {
                        break;
                    }
                }
            }
        }
        if got.base_palette != expected.base_palette {
            collector.add(format!(
                "room {:?} base_palette {} != {}",
                got.key, got.base_palette, expected.base_palette
            ));
        }
        if got.tileset != expected.tileset {
            collector.add(format!(
                "room {:?} tileset {:?} != {:?}",
                got.key, got.tileset, expected.tileset
            ));
        }
        if got.room_type != expected.room_type {
            collector.add(format!(
                "room {:?} room_type {:?} != {:?}",
                got.key, got.room_type, expected.room_type
            ));
        }
        if got.music != expected.music {
            collector.add(format!(
                "room {:?} music {:?} != {:?}",
                got.key, got.music, expected.music
            ));
        }
        if got.effect != expected.effect {
            collector.add(format!(
                "room {:?} effect {:?} != {:?}",
                got.key, got.effect, expected.effect
            ));
        }
        if got.objects != expected.objects {
            collector.add(format!(
                "room {:?} objects {:?} != {:?}",
                got.key, got.objects, expected.objects
            ));
        }
        if got.modern_objects != expected.modern_objects {
            collector.add(format!(
                "room {:?} modern_objects {:?} != {:?}",
                got.key, got.modern_objects, expected.modern_objects
            ));
        }
    }

    if pack.assets != reference.assets {
        collector.add("assets table mismatch".to_string());
    }

    let graph = expected_graph(reference);
    compare_edges("door_edges", &pack.graph.door_edges, &graph.door_edges, &mut collector);
    compare_edges(
        "elevator_edges",
        &pack.graph.elevator_edges,
        &graph.elevator_edges,
        &mut collector,
    );
    compare_edges("open_edges", &pack.graph.open_edges, &graph.open_edges, &mut collector);

    collector.into_outcome()
}

/// 比较转换报告（只比数值统计；`notes` 为人类可读日志不参与）。
pub fn compare_report_detailed(actual: &ConversionReport, expected: &ConversionReport) -> CompareOutcome {
    let mut collector = DiffCollector::new();
    if actual.rooms_converted != expected.rooms_converted {
        collector.add(format!(
            "report.rooms_converted {} != {}",
            actual.rooms_converted, expected.rooms_converted
        ));
    }
    if actual.instances != expected.instances {
        collector.add(format!(
            "report.instances {} != {}",
            actual.instances, expected.instances
        ));
    }
    if actual.out_of_range_cells != expected.out_of_range_cells {
        collector.add(format!(
            "report.out_of_range_cells {:?} != {:?}",
            actual.out_of_range_cells, expected.out_of_range_cells
        ));
    }
    if actual.unresolved_edges != expected.unresolved_edges {
        collector.add(format!(
            "report.unresolved_edges {} != {}",
            actual.unresolved_edges, expected.unresolved_edges
        ));
    }
    if actual.legacy_quirks != expected.legacy_quirks {
        collector.add(format!(
            "report.legacy_quirks {} != {}",
            actual.legacy_quirks, expected.legacy_quirks
        ));
    }
    collector.into_outcome()
}

/// 逐字段比较转换结果与参考包，返回差异清单（最多 `MAX_DIFFS` 条）。
#[must_use]
pub fn compare_pack(pack: &ContentPack, reference: &ReferencePack) -> Vec<String> {
    compare_pack_detailed(pack, reference).diffs
}

/// 对真实资产做完整等价比较（与 synthetic fixture 一起构成门禁主体）。
pub fn check_equivalence_from_assets() -> Result<EquivalenceReport, String> {
    let reference = build_reference_from_assets()?;
    let (pack, actual_report) = crate::convert::convert_from_assets()?;
    let mut outcome = compare_pack_detailed(&pack, &reference);
    let expected = expected_graph(&reference);
    let report = reference_report(&reference, &expected);
    let report_outcome = compare_report_detailed(&actual_report, &report);
    if report_outcome.diff_count != 0 {
        outcome.diff_count += report_outcome.diff_count;
        outcome.diffs.extend(report_outcome.diffs);
    }
    let synthetic_ok = match run_synthetic_fixture() {
        Ok(()) => true,
        Err(error) => {
            return Err(format!("synthetic fixture 失败：{error}"));
        }
    };
    let comparisons = reference.areas.len()
        + reference.grids.iter().map(|grid| grid.cells.len()).sum::<usize>()
        + reference.rooms.len()
        + expected.door_edges.len()
        + expected.elevator_edges.len()
        + expected.open_edges.len()
        + 5
        + 3;
    Ok(EquivalenceReport {
        ok: outcome.diff_count == 0 && synthetic_ok,
        comparisons,
        diff_count: outcome.diff_count,
        diffs: outcome.diffs,
        checksum: pack.checksum,
        schema_version: pack.schema_version,
        rooms: reference.rooms.len(),
        instances: report.instances,
        door_edges: expected.door_edges.len(),
        elevator_edges: expected.elevator_edges.len(),
        open_edges: expected.open_edges.len(),
        legacy_quirks: report.legacy_quirks,
        unresolved_edges: report.unresolved_edges,
        out_of_range_cells: report.out_of_range_cells,
        synthetic_ok,
    })
}

fn synthetic_reference() -> ReferencePack {
    let area = AreaId::from_raw(0);
    let mut grid = AreaMapGrid::empty(area, 2, 2);
    let mut specials = CellSpecials::default();
    specials.elevators.push(ElevatorRecord {
        raw_type: 1,
        upward: false,
        destination: ElevatorDestination::Area(AreaId::from_raw(1)),
        raw_record_index: 0,
    });
    assert!(grid.set_cell(
        0,
        0,
        0,
        Some(RoomInstance {
            cell: RoomCellRef::new(area, 0, 0),
            room: RoomKey::new(area, 0),
            specials,
        })
    ));
    assert!(grid.set_cell(1, 0, 255, None));
    assert!(grid.set_cell(0, 1, 255, None));
    assert!(grid.set_cell(1, 1, 255, None));

    let room = RoomDefinition {
        key: RoomKey::new(area, 0),
        width_tiles: 32,
        height_tiles: 30,
        tiles: (0..960)
            .map(|index| TileCell::new((index % 5) as u16, (index % 2) as u8, index % 3 != 0))
            .collect(),
        base_palette: 1,
        tileset: None,
        room_type: RoomType::Start,
        music: None,
        effect: None,
        objects: vec![RoomObject::Door(DoorTemplate {
            side: DoorSide::Right,
            lock_kind: DoorKind::Red,
            pixel_x: DOOR_RIGHT_PIXEL_X,
            pixel_y: DOOR_PIXEL_Y,
            raw_record_index: 0,
        })],
        modern_objects: Vec::new(),
    };
    let area_definition = AreaDefinition {
        area,
        name: "Synthetic".to_string(),
        start_cell: (0, 0),
        start_room: RoomKey::new(area, 0),
        music_flag: 0,
        enemy_damage: 0,
        item_rooms: [0; 7],
        samus_y: 0,
    };
    let content_assets = vec![AssetRef {
        id: 0,
        name: "synthetic.tileset".to_string(),
        kind: AssetKind::Tileset,
        sha256: "00".repeat(32),
        byte_len: 32,
        source: AssetSource::GeneratedFromRom {
            rom_sha256: "11".repeat(32),
        },
        license: None,
        attribution: None,
    }];
    ReferencePack {
        areas: vec![area_definition],
        grids: vec![grid],
        rooms: vec![room],
        room_counts: vec![1],
        assets: content_assets,
    }
}

fn synthetic_pack(reference: &ReferencePack) -> (ContentPack, ConversionReport) {
    let graph = expected_graph(reference);
    let report = reference_report(reference, &graph);
    let mut pack = ContentPack {
        schema_version: CONTENT_SCHEMA_VERSION,
        areas: reference.areas.clone(),
        grids: reference.grids.clone(),
        rooms: reference.rooms.clone(),
        graph,
        assets: reference.assets.clone(),
        frames: Vec::new(),
        checksum: String::new(),
    };
    reseal(&mut pack);
    (pack, report)
}

fn assert_detected(label: &str, pack: &ContentPack, reference: &ReferencePack) -> Result<(), String> {
    let outcome = compare_pack_detailed(pack, reference);
    if outcome.diff_count == 0 {
        return Err(format!("负向扰动「{label}」未被 compare_pack 检出"));
    }
    Ok(())
}

/// 不依赖 ROM 的 synthetic fixture：基线等价 + 负向扰动必须全部被检出。
pub fn run_synthetic_fixture() -> Result<(), String> {
    let reference = synthetic_reference();
    let (pack, report) = synthetic_pack(&reference);
    pack.validate()
        .map_err(|errors| format!("synthetic fixture validate 失败：{}", errors.join("; ")))?;
    let outcome = compare_pack_detailed(&pack, &reference);
    if outcome.diff_count != 0 {
        return Err(format!(
            "synthetic fixture 基线比较出现差异：{}",
            outcome.diffs.join("; ")
        ));
    }
    let expected_report = report.clone();
    let report_baseline = compare_report_detailed(&report, &expected_report);
    if report_baseline.diff_count != 0 {
        return Err(format!(
            "synthetic fixture 报告基线比较出现差异：{}",
            report_baseline.diffs.join("; ")
        ));
    }

    let mut mutated = pack.clone();
    mutated.rooms[0].tiles[0].passable = !mutated.rooms[0].tiles[0].passable;
    reseal(&mut mutated);
    assert_detected("tile passable", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.grids[0].cells[0]
        .instance
        .as_mut()
        .expect("instance")
        .specials
        .power_ups
        .push(PowerUpSpawn {
            kind: game_core::ItemKind::try_from_u8(0).ok_or("ItemKind 0")?,
            pixel_x: 8,
            pixel_y: 8,
        });
    reseal(&mut mutated);
    assert_detected("special power-up", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.graph.door_edges[0].lock_kind = DoorKind::Blue;
    reseal(&mut mutated);
    assert_detected("door edge", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.graph.elevator_edges[0].legacy_quirk = true;
    reseal(&mut mutated);
    assert_detected("elevator edge", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.areas[0].enemy_damage = mutated.areas[0].enemy_damage.wrapping_add(1);
    reseal(&mut mutated);
    assert_detected("area header", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.assets[0].byte_len += 1;
    reseal(&mut mutated);
    assert_detected("asset length", &mutated, &reference)?;

    let mut mutated_report = report.clone();
    mutated_report.instances += 1;
    let report_outcome = compare_report_detailed(&mutated_report, &expected_report);
    if report_outcome.diff_count == 0 {
        return Err("负向扰动「report instances」未被 compare_report_detailed 检出".to_string());
    }

    let mut mutated = pack.clone();
    mutated.checksum = "0".repeat(64);
    assert_detected("checksum", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.graph.open_edges.pop();
    reseal(&mut mutated);
    assert_detected("missing open edge", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.rooms[0].tiles[0].palette ^= 1;
    reseal(&mut mutated);
    assert_detected("tile palette", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.grids[0].cells[0]
        .instance
        .as_mut()
        .expect("instance")
        .specials
        .elevators
        .clear();
    reseal(&mut mutated);
    assert_detected("delete special item", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.grids[0].cells[0]
        .instance
        .as_mut()
        .expect("instance")
        .specials
        .elevators[0]
        .raw_type = 130;
    reseal(&mut mutated);
    assert_detected("elevator raw_type", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.grids[0].cells[0].instance = None;
    reseal(&mut mutated);
    assert_detected("delete instance", &mutated, &reference)?;

    let mut mutated = pack.clone();
    mutated.grids[0].cells[1].raw_room_number = 200;
    reseal(&mut mutated);
    assert_detected("out-of-range raw", &mutated, &reference)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_fixture_passes_and_detects_perturbations() {
        run_synthetic_fixture().expect("synthetic fixture");
    }

    #[test]
    fn assets_equivalence_matches_when_assets_are_ready() {
        if !assets::ensure_ready() {
            return;
        }
        let report = check_equivalence_from_assets().expect("equivalence");
        assert!(report.ok, "diffs: {:?}", report.diffs);
        assert_eq!(report.diff_count, 0);
        assert_eq!(report.rooms, 193);
        assert_eq!(report.instances, 2278);
        assert_eq!(report.door_edges, 1386);
        assert_eq!(report.elevator_edges, 11);
        assert_eq!(report.legacy_quirks, 2);
        assert_eq!(report.out_of_range_cells.get(&1), Some(&1));
        assert_eq!(report.schema_version, CONTENT_SCHEMA_VERSION);
    }
}
