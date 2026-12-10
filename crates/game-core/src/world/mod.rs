//! `game-core::world` —— 世界域（房间/门——批量改写第二簇+第十四簇）。

pub(crate) mod statue;
pub(crate) mod door;
pub(crate) mod elevator;
pub(crate) mod end_timer;
pub(crate) mod room_load;
pub(crate) mod room_ram;
pub(crate) mod update;

/// UpdateAllPowerUps 的能力链测试入口（music 请求位回归用）。
pub use update::uw_all_power_ups;
pub(crate) mod camera;
pub(crate) mod object;
pub(crate) mod tile_blast;
pub(crate) mod object_globals;
pub(crate) mod scroll_blocks;
pub(crate) mod room_draw;
pub(crate) mod tourian_quota;

/// 房 5 门格到达性验收（#104）——测试面文件，不计入 `no-raw-addr` 生产面。
#[cfg(test)]
mod tests;

/// `frame → world` 端口第一批（#392）：frame 侧不再直接调 `world::update/room_load`
/// 的自由函数，统一经 `Manager` 上的 world 端口方法。方法体只做零行为转发。
impl crate::frame::Manager {
    pub(crate) fn world_scroll_door(&mut self) {
        update::scroll_door(self);
    }

    pub(crate) fn world_update_world(&mut self) {
        update::update_world(self);
    }

    pub(crate) fn world_more_init(&mut self) {
        room_load::more_init(self);
    }

    pub(crate) fn world_room_load_gate_step(&mut self) -> bool {
        room_load::room_load_gate_step(self)
    }

    pub(crate) fn world_apply_deferred_screen_on(&mut self) {
        room_load::apply_deferred_screen_on(self);
    }

    /// #392：等待片段端口。实现函数由 frame 注入，世界层只定义边界、不引入 PPU/NMI 词。
    pub(crate) fn world_screen_off_wait(mem: &mut crate::frame::Manager, wait: fn(&mut crate::frame::Manager)) {
        wait(mem);
    }

    pub(crate) fn world_object_global_addrs() -> impl Iterator<Item = u16> {
        crate::world::object_globals::ObjectGlobals::ADDRS.into_iter()
    }

    pub(crate) fn world_scroll_blocks_addrs() -> impl Iterator<Item = u16> {
        crate::world::scroll_blocks::ScrollBlocks::ADDRS.into_iter()
    }

    pub(crate) const WORLD_COLUMN_STREAM_CYCLES: u32 =
        crate::world::room_draw::COLUMN_STREAM_CYCLES;
    pub(crate) const WORLD_FRAME_CYCLES: u32 = crate::world::room_draw::FRAME_CYCLES;
}

// #510：壳层 rom 模式入口只需要模式枚举（模块本身仍 crate 私有）。
pub use room_draw::RoomDrawMode;
