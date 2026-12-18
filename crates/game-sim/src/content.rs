//! 房间内容加载器：把只读内容数据（`game-data`）转换成模拟使用的语义房间格。
//!
//! 不调用旧 `game-core` 的绘制/滚动路径，不写内存镜像；这里只读房间流、结构流与
//! 元 tile 定义，生成 `RoomLayout`（32×30 个 8×8 瓦片）。

use game_domain::{RoomCell, RoomLayout, TileRef};

/// 起始区（Brinstar）。
pub const START_AREA: u8 = 0;
/// 起始房号（Brinstar Room 9）。
pub const START_ROOM: u8 = 9;
/// 房间格列数（tile 列）。
pub const TILE_COLUMNS: u16 = 32;
/// 房间格行数（tile 行）。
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
    base_column: u16,
    base_row: u16,
    palette: Option<u8>,
    data: &[u8],
    metatiles: &[u8],
) {
    let columns = usize::from(TILE_COLUMNS);
    let mut index = 0usize;
    let mut row = base_row;
    while row < TILE_ROWS {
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
                    let (def, _) =
                        game_data::parse_metatile(slice).expect("slice len checked above");
                    [def.lr, def.ll, def.ur, def.ul]
                })
                .unwrap_or([0; 4]);
            // 左上(0,0)、右上(1,0)、左下(0,1)、右下(1,1)。
            for (k, tile) in tiles.into_iter().enumerate() {
                let dc = (k & 1) as u16;
                let dr = (k >> 1) as u16;
                let c = column + dc;
                let r = row + dr;
                if c < TILE_COLUMNS && r < TILE_ROWS {
                    let cell = &mut cells[usize::from(r) * columns + usize::from(c)];
                    cell.tile.tile = u16::from(tile);
                    if let Some(pal) = palette {
                        cell.tile.palette = pal;
                    }
                    cell.passable = tile_passable(tile);
                }
            }
            column += 2;
            counter -= 1;
            if column & 31u16 == 0 {
                // 行满：跳过本行尚未消费的元 tile 索引，换下一结构行。
                index += counter;
                break;
            }
            if column >= TILE_COLUMNS {
                index += counter;
                break;
            }
        }
        row += 2;
    }
}

/// `InitTables` 后的初始网格：tile 区为 `0xFF` 填充瓦（可走），属性区按
/// `ATDataTable[room_palette & 3]` 整表填同一调色板组（旧核心 A 级行为）。
fn empty_cells(room_palette: u8) -> Vec<RoomCell> {
    let palette = room_palette & 3u8;
    vec![
        RoomCell {
            tile: TileRef {
                tile: u16::from(FILL_TILE),
                palette,
            },
            passable: tile_passable(FILL_TILE),
        };
        usize::from(TILE_COLUMNS) * usize::from(TILE_ROWS)
    ]
}

/// 按房间对象逐个叠加结构；`attr == room_palette` 时原版 `UpdateAttrib` 直接返回
/// （不写属性表，保留该格已有调色板组），只在 `attr != room_palette` 时写入
/// `attr & 3`。
fn apply_objects(
    cells: &mut [RoomCell],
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
        overlay_structure(cells, base_column, base_row, palette, data, metatiles);
    }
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

    let mut cells = empty_cells(room_palette);
    apply_objects(
        &mut cells,
        &room_def.objects,
        structures,
        metatiles,
        room_palette,
    );

    Some(RoomLayout {
        columns: TILE_COLUMNS,
        rows: TILE_ROWS,
        cells,
        palette: room_palette,
    })
}

/// 加载第一房间的语义房间格。
pub fn load_start_room_layout() -> Option<RoomLayout> {
    load_room_layout(START_AREA, START_ROOM)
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
        overlay_structure(&mut cells, 30, 0, Some(2), &data, &metatiles);
        assert_eq!(cells[30].tile.tile, 1);
        assert_eq!(cells[31].tile.tile, 2);
        assert_eq!(cells[62].tile.tile, 3);
        assert_eq!(cells[63].tile.tile, 4);
        // 越界列 32 不写（无索引 panic）。
        let truncated = [2u8, 0u8]; // 2 个但只有 1 个索引
        overlay_structure(&mut cells, 30, 0, Some(2), &truncated, &metatiles);
        assert_eq!(cells[30].tile.tile, 1);
        assert_eq!(cells[31].tile.tile, 2);
        // 结构流越界（pos 行超出 30 行）不 panic 且不改其他格。
        let before = cells.clone();
        overlay_structure(&mut cells, 0, 60, Some(0), &[1u8, 0u8], &metatiles);
        assert_eq!(cells, before);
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
            let cells = empty_cells(room_palette);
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
        let mut cells = empty_cells(1u8);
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
        apply_objects(&mut cells, &objects, &[&d0[..], &d1[..]], &metatiles, 1u8);
        assert_eq!(cells[0].tile.tile, 20);
        assert_eq!(cells[0].tile.palette, 0);
        assert_eq!(cells[32].tile.tile, 22);
        assert_eq!(cells[32].tile.palette, 0);
    }

    #[test]
    fn different_attribute_palette_is_masked_to_two_bits() {
        let mut cells = empty_cells(3u8);
        let d = [1u8, 0u8, 255u8];
        let metatiles = [10u8, 11, 12, 13];
        let objects = [game_data::RoomObject {
            pos: 0u8,
            struct_idx: 0,
            attr: 53u8,
        }];
        apply_objects(&mut cells, &objects, &[&d[..]], &metatiles, 3u8);
        assert_eq!(cells[0].tile.palette, 1u8);
        assert_eq!(cells[1].tile.palette, 1u8);
        assert_eq!(cells[32].tile.palette, 1u8);
        assert_eq!(cells[33].tile.palette, 1u8);
    }

    #[test]
    fn out_of_range_structure_index_is_skipped_and_later_objects_apply() {
        let before = empty_cells(1u8);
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
        apply_objects(&mut cells, &objects, &[&d[..]], &metatiles, 1u8);
        // 越界对象不改任何格；其后的合法对象仍按原版继续处理。
        assert_eq!(cells[0], before[0]);
        assert_eq!(cells[1], before[1]);
        assert_eq!(cells[2 * 32].tile.tile, 10u16);
    }

    #[test]
    fn truncated_metatile_stream_stops_without_panic() {
        let mut cells = empty_cells(0u8);
        let metatiles = [10u8, 11, 12, 13, 20, 21, 22, 23];
        // 声明 2 个元 tile，但只有 1 个索引：第二个索引缺失时停止绘制。
        overlay_structure(&mut cells, 0, 0, Some(2), &[2u8, 0u8], &metatiles);
        assert_eq!(cells[0].tile.tile, 10);
        assert_eq!(cells[1].tile.tile, 11);
        assert_eq!(cells[32].tile.tile, 12);
        assert_eq!(cells[33].tile.tile, 13);
        assert_eq!(cells[2].tile.tile, u16::from(FILL_TILE));
        assert_eq!(cells[34].tile.tile, u16::from(FILL_TILE));
        // 列基址整块越界时同样不写任何格、不 panic。
        let before = cells.clone();
        overlay_structure(&mut cells, 40, 0, Some(2), &[1u8, 4u8], &metatiles);
        assert_eq!(cells, before);
    }

    #[test]
    fn room9_palette_grid_matches_old_room_ram_attrib_table() {
        require_assets();
        let layout = load_start_room_layout().expect("起始房应能加载");
        // 旧核心 `r25_attr_probe::room9_attrib_table` 的实测输出
        // （select_room_ram; $0068=3; init_tables; draw_room(9)）的 64 字节属性表。
        let attr: [u8; 64] = [
            85, 85, 85, 85, 85, 85, 85, 85, 253, 255, 255, 255, 253, 255, 255, 255, 255, 255, 255,
            255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
            255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 51, 0, 0, 0, 255,
            255, 255, 255, 255, 255, 255, 255, 255, 255,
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
}
