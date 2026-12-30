//! 世界图（世界格到房间号）与小地图投影（每区 32×32 已探索位图 → 显示格集合）。
//!
//! 一块是原版 `GetRoomNum` 的查询（独立于 `world` 状态容器与 `scroll` 运行时，避免互相依赖；
//! 原路径仍由 `world` 模块重导出）；另一块是 2026-12-30 D0.1 自 game-engine 并入的小地图投影。

/// 世界图列数（1 列 = 一张房间名表所在柱）。
pub const WORLD_MAP_COLUMNS: u8 = 32;
/// 世界图行数。
pub const WORLD_MAP_ROWS: u8 = 32;
/// 世界图中的空房标记。
pub const EMPTY_ROOM_CELL: u8 = 255;

/// 指定区域的地图格原始房号（运行时内容包优先；否则走旧共享 `WorldMap` 资产）。
///
/// 越界或空房（`0xFF`）返回 `None`。旧资产路径下区域无关（NES 5 区共用同一张表）。
#[must_use]
pub fn world_room_number_in(area: u8, map_x: u8, map_y: u8) -> Option<u8> {
    if let Some(pack) = crate::content::installed_content_pack() {
        let area_id = crate::AreaId::from_raw(area);
        let cell = pack.grid(area_id)?.cell(map_x, map_y)?;
        return (cell.raw_room_number != EMPTY_ROOM_CELL).then_some(cell.raw_room_number);
    }
    if !game_data::assets::ensure_ready() {
        return None;
    }
    if map_x >= WORLD_MAP_COLUMNS || map_y >= WORLD_MAP_ROWS {
        return None;
    }
    let index = usize::from(map_y) * usize::from(WORLD_MAP_COLUMNS) + usize::from(map_x);
    let room = *game_data::assets::world_map().get(index)?;
    if room == EMPTY_ROOM_CELL {
        None
    } else {
        Some(room)
    }
}

/// 查询世界图格 `(map_x, map_y)` 的房间号（历史签名；旧资产路径下区域无关）。
///
/// 已安装运行时内容包时等价于 `world_room_number_in(0, map_x, map_y)`；
/// 新代码应优先使用 `world_room_number_in` 以便按当前区域查网格。
#[must_use]
pub fn world_room_number(map_x: u8, map_y: u8) -> Option<u8> {
    world_room_number_in(0, map_x, map_y)
}
