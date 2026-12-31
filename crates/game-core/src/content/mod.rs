//! 内容模型的运行时视图：把已安装的 `ContentPack` 房间定义投影为语义房间格。
//!
//! 规则内核的唯一运行时内容源是 `ContentPack`；旧的 NES 房间流解码已迁至离线
//! `pack-tool` 参考实现（转换与等价校验用），运行时不读取旧资产布局。

pub mod format;
pub mod pack_format;
pub mod runtime;

pub use format::*;
pub use runtime::{install_content_pack, installed_content_pack, is_content_pack_installed};

use crate::{AreaId, RoomCell, RoomKey, RoomLayout, TileRef};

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

/// 由房间定义构造运行时语义房间格（尺寸/格数不一致返回 `None`）。
pub(crate) fn layout_from_definition(def: &RoomDefinition) -> Option<RoomLayout> {
    let columns = def.width_tiles;
    let rows = def.height_tiles;
    if columns == 0 || rows == 0 {
        return None;
    }
    let expected = usize::from(columns) * usize::from(rows);
    if def.tiles.len() != expected {
        return None;
    }
    let cells = def
        .tiles
        .iter()
        .map(|t| RoomCell {
            tile: TileRef {
                tile: t.tile_id,
                palette: t.palette,
            },
            passable: t.passable,
        })
        .collect();
    Some(RoomLayout {
        columns,
        rows,
        cells,
        palette: def.base_palette,
    })
}

/// 运行中已安装内容包的指定区域定义（未安装/该区不存在返回 `None`）。
#[must_use]
pub fn installed_area_definition(area: u8) -> Option<AreaDefinition> {
    let pack = installed_content_pack()?;
    let area_id = AreaId::from_raw(area);
    pack.areas.iter().find(|definition| definition.area == area_id).cloned()
}

/// 运行中已安装内容包的房间格（不触碰旧 `game-data` 资产）。
pub(crate) fn load_room_layout_from_pack(pack: &ContentPack, area: u8, room: u8) -> Option<RoomLayout> {
    let key = RoomKey::new(AreaId::from_raw(area), room);
    pack.room(key).and_then(layout_from_definition)
}

/// 加载指定区/房号的语义房间格；未安装内容包、索引不存在或投影失败返回 `None`。
pub fn load_room_layout(area: u8, room: u8) -> Option<RoomLayout> {
    let pack = installed_content_pack()?;
    load_room_layout_from_pack(&pack, area, room)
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
    fn room_definition_layout_projection_round_trips_pack_layout() {
        // 过渡期旧 NES loader 已删；保留 RoomDefinition 语义模型投影到
        // RoomLayout 的往返投影一致性（逐 tile）。
        require_assets();
        let old = load_room_layout(0, 9).expect("起始房内容包应能加载");
        let definition = RoomDefinition {
            key: RoomKey::new(AreaId::from_raw(0), 9),
            width_tiles: old.columns,
            height_tiles: old.rows,
            tiles: old
                .cells
                .iter()
                .map(|cell| TileCell {
                    tile_id: cell.tile.tile,
                    palette: cell.tile.palette,
                    passable: cell.passable,
                    collision_type: None,
                    behavior_type: None,
                })
                .collect(),
            base_palette: old.palette,
            tileset: Some(0),
            room_type: RoomType::Start,
            music: None,
            effect: None,
            objects: Vec::new(),
            modern_objects: Vec::new(),
        };
        let projected = layout_from_definition(&definition).expect("房间定义应可投影");
        assert_eq!(projected, old, "RoomDefinition 投影必须逐格保持旧布局");
    }

    #[test]
    fn missing_room_or_area_returns_none() {
        require_assets();
        assert!(load_room_layout(0, 255u8).is_none());
        assert!(load_room_layout(0, 47).is_none());
        assert!(load_room_layout(255u8, 9).is_none());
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
}
