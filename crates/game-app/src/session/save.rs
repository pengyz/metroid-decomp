//! 会话存档：快照构造、恢复与存储槽读写。

use game_core::Camera;
use game_core::{check_slot, MapCell, Mode, RunState, SaveError, SaveSnapshotV3, SaveStorage, SaveWorldData};

use super::SimSession;

impl SimSession {
    /// 当前状态的可持久化快照（仅游戏内稳定态：房间/玩家存在且不在载房/门过渡/
    /// 电梯运行/等待计时/入场锁/Tourian 逃逸计时中）。
    pub fn snapshot(&self) -> Option<SaveSnapshotV3> {
        if !self.sim.is_stable_for_snapshot() {
            return None;
        }
        let player = self.sim.player()?;
        let world = self.sim.world();
        let room = world.room?;
        let progress = self.sim.progress();
        Some(SaveSnapshotV3::from_parts(
            SaveWorldData {
                kraid_status: progress.kraid_status(),
                ridley_status: progress.ridley_status(),
                bridge_spawned: progress.bridge_spawned(),
                item_history: self.sim.item_history().entries().to_vec(),
                missile_tanks: self.progress.missile_tanks,
                minimap: self.progress.minimap.clone(),
                legacy_explored: Vec::new(),
            },
            RunState {
                area: world.area,
                room,
                map_x: world.viewport.map_x,
                map_y: world.viewport.map_y,
                scroll_x: world.viewport.scroll_x,
                scroll_y: world.viewport.scroll_y,
                display_page: world.scroll.display_page,
                direction: world.viewport.direction,
                scroll_blocks: world.scroll.scroll_blocks,
                paused: self.sim.paused(),
                player: player.export_snapshot(),
                camera_x: self.camera.position_x,
                camera_y: self.camera.position_y,
            },
        ))
    }

    /// 从快照恢复会话（重建仿真房间/玩家/相机/进度；失败不改状态）。
    pub fn restore_snapshot(&mut self, snapshot: &SaveSnapshotV3) -> bool {
        if !self.sim.restore_snapshot(snapshot) {
            return false;
        }
        self.progress.minimap = snapshot.world.minimap.clone();
        self.progress.abilities = snapshot.run.player.abilities;
        self.progress.energy_tanks = snapshot.run.player.energy_tank_count;
        self.progress.missile_tanks = snapshot.world.missile_tanks;
        self.camera = Camera::new(snapshot.run.camera_x, snapshot.run.camera_y);
        self.map_open = false;
        // v1/v2 旧档的探索房间列表迁移：房号 → 该房号在世界图中的全部屏幕格，
        // 按房间所属区域写入各自的小地图（旧档的 `explored` 列表跨区累积）。
        // 每个区域各自以已有位图为准：该区位图非空时不再从旧房间列表扩张。
        let area = snapshot.run.area;
        for room in &snapshot.world.legacy_explored {
            if snapshot.world.minimap.cells(room.area).next().is_some() {
                continue;
            }
            for map_y in 0..game_core::world::WORLD_MAP_ROWS {
                for map_x in 0..game_core::world::WORLD_MAP_COLUMNS {
                    if game_core::world::world_room_number_in(room.area.raw(), map_x, map_y) == Some(room.index) {
                        self.progress
                            .minimap_mut()
                            .mark(room.area, MapCell::new(u16::from(map_x), u16::from(map_y)));
                    }
                }
            }
        }
        self.progress.minimap_mut().mark(
            area,
            MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y)),
        );
        true
    }

    /// 保存到存储槽位。
    pub fn save_to(&self, storage: &mut dyn SaveStorage, slot: u8) -> Result<(), SaveError> {
        check_slot(slot)?;
        let snapshot = match self.snapshot() {
            Some(snapshot) => snapshot,
            None if self.sim.mode() != Mode::Game => {
                return Err(SaveError::Storage("尚未进入游戏内，无法保存".to_string()));
            }
            None => return Err(SaveError::Storage("当前处于房间过渡或特殊状态，无法保存".to_string())),
        };
        storage.save_slot(slot, &snapshot.encode())
    }

    /// 从存储槽位读取并恢复；槽位不存在返回 `Ok(false)`。
    pub fn load_from(&mut self, storage: &mut dyn SaveStorage, slot: u8) -> Result<bool, SaveError> {
        check_slot(slot)?;
        let Some(bytes) = storage.load_slot(slot)? else {
            return Ok(false);
        };
        let snapshot = SaveSnapshotV3::decode(&bytes)?;
        if self.restore_snapshot(&snapshot) {
            Ok(true)
        } else {
            Err(SaveError::Storage("存档房间数据不可用".to_string()))
        }
    }
}
