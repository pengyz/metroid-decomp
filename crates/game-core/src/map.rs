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

/// 查询世界图格 `(map_x, map_y)` 的房间号；越界或空房（`0xFF`）返回 `None`。
///
/// 原版 `GetRoomNum` 以 `map_y * 32 + map_x` 查 `WorldMap`；越界索引按 S2 规格
/// 作为无房处理，不进入相邻行。
#[must_use]
pub fn world_room_number(map_x: u8, map_y: u8) -> Option<u8> {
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
