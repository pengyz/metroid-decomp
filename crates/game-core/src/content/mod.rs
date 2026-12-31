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

    #[test]
    fn start_room_layout_dimensions() {
        let layout = load_start_room_layout().expect("起始房应能加载");
        assert_eq!(layout.columns, 32);
        assert_eq!(layout.rows, 30);
        assert_eq!(layout.cells.len(), 960);
    }

    #[test]
    fn start_room_geometry_matches_oracle_floor() {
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
        assert!(load_room_layout(0, 255u8).is_none());
        assert!(load_room_layout(0, 47).is_none());
        assert!(load_room_layout(255u8, 9).is_none());
    }

    #[test]
    fn room9_palette_grid_matches_old_room_ram_attrib_table() {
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
}
