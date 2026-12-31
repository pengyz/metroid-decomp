//! NES 转换器使用的旧房间内容解码参考（Task 3/4.5）。
//!
//! 这些解码器只服务于离线内容转换与对照测试；运行时（`game-core`）不得调用。
//! 输入为已就绪的 `game-data` 资产包，输出为 `game_core` 的内容/语义值类型。

use game_core::content::{
    DoorTemplate, EnemySpawn, PipeBugHoleSpawn, RoomObject, StatueSpawn, DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y,
    DOOR_RIGHT_PIXEL_X,
};
use game_core::room::{RoomDoor, RoomElevator};
use game_core::{AreaId, DoorKind, DoorSide, ElevatorDestination, RoomCell, RoomLayout, StatueKind, TileRef};
use game_data::assets;

const ROOM_END: u8 = 255;
const TILE_COLUMNS: u16 = 32;
const TILE_ROWS: u16 = 30;
const FILL_TILE: u8 = 255;
const BLOCK_TILE_LIMIT: u8 = 160;

/// 解码门对象/特殊物品 9 的信息字节：bit4=侧（0 右/1 左），bit1-0=锁型。
#[must_use]
pub fn decode_door_info(info: u8) -> RoomDoor {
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

/// 解码电梯对象/特殊物品 4 的类型字节（`ElevatorType`）。
#[must_use]
pub fn decode_elevator_info(info: u8) -> RoomElevator {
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

fn tile_passable(tile: u8) -> bool {
    tile >= BLOCK_TILE_LIMIT
}

#[allow(clippy::too_many_arguments)]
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
                return;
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
                index += counter;
                break;
            }
        }
        row += 2;
    }
}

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
            continue;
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

/// 旧房间布局解码参考（fill + 结构叠加；NES 默认 32×30 tile）。
#[must_use]
pub fn tile_layout(area: u8, room: u8) -> Option<RoomLayout> {
    if !assets::ensure_ready() {
        return None;
    }
    let stream = *assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    let room_palette = room_def.base_attr;
    let structures = assets::structures(area)?;
    let metatiles = assets::metatile_defs(area)?;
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

/// 旧房间流对象段模板解码（保留对象顺序与 `raw_record_index`）。
#[must_use]
pub fn template_objects(area: u8, room: u8) -> Option<Vec<RoomObject>> {
    if !assets::ensure_ready() {
        return None;
    }
    let stream = *assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    let mut objects = Vec::new();
    let mut index = 0usize;
    let mut record_index = 0u32;
    let mut statue_seen = false;
    while let Some(&first) = room_def.tail.get(index) {
        if first == ROOM_END {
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
                let door = decode_door_info(info);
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
            }
            4 => {}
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
    Some(objects)
}
