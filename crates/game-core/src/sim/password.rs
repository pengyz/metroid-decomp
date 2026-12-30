//! `Sim` 的存档快照恢复与密码/世界恢复方法（原 `sim.rs` 内搬出的稳定职责块）。

use super::*;

impl Sim {
    /// 由存档快照重建游戏内会话（P0-4）：按快照恢复区域/房间/玩家/相机与房间系统。
    ///
    /// 只恢复语义快照字段（房间、玩家位置/动作/朝向/能量/能力/导弹、相机偏移、
    /// 显示页与方向）；房间瞬态（敌人/门/弹幕/计时器）按新载入房间重置。
    /// 快照 `room.area` 必须等于 `area`、目标房间数据须可用；失败返回 `false`
    /// 且不修改当前状态。
    pub fn restore_snapshot(&mut self, snapshot: &game_domain::SaveSnapshotV3) -> bool {
        if snapshot.run.room.area != snapshot.run.area {
            return false;
        }
        if snapshot.run.scroll_x > u16::from(u8::MAX)
            || snapshot.run.scroll_y >= u16::from(crate::scroll::SCREEN_HEIGHT)
            || snapshot.run.display_page > 1
        {
            return false;
        }
        let area = snapshot.run.area;
        let room_no = snapshot.run.room.index;
        let direction = snapshot.run.direction;
        let Some(room_state) = RoomState::load(area.raw(), room_no, snapshot.run.map_x, snapshot.run.map_y, direction)
        else {
            return false;
        };
        let mut player = Player::new_ready();
        if !player.import_snapshot(&snapshot.run.player) {
            return false;
        }
        // 现代瞬态姿态不进入存档：读档后复位为站姿/前向/无锁定。
        player.reset_modern_state();
        player.set_modern_rules(self.modern_rules);
        player.set_modern_input(self.modern_input);
        self.mode = Mode::Game;
        self.flow = TitleFlow::new();
        self.pending_mode_switch = false;
        self.pending_password = None;
        self.restored_player = None;
        self.pending_go_password = false;
        self.pending_title_switch = false;
        self.pending_prepare_game_over = false;
        self.wait_timer = None;
        self.entering_remaining = 0;
        self.intro_lock_remaining = 0;
        self.intro_lock_total = 0;
        self.intro_lock_elapsed = 0;
        self.intro_timer_delay = 0;
        self.timer_delay = 0;
        self.paused = snapshot.run.paused;
        self.hold_enemy_frame_increment = false;
        self.room_load_window = None;
        self.world.area = area;
        self.world.viewport = game_domain::Viewport {
            scroll_x: snapshot.run.scroll_x,
            scroll_y: snapshot.run.scroll_y,
            map_x: snapshot.run.map_x,
            map_y: snapshot.run.map_y,
            direction,
        };
        self.world.scroll = crate::scroll::ScrollRuntime::new(direction);
        self.world.scroll.display_page = snapshot.run.display_page;
        self.world.scroll.scroll_blocks = snapshot.run.scroll_blocks;
        self.world.door = None;
        self.room = room_state;
        self.world.room = Some(snapshot.run.room);
        let viewport = self.world.viewport;
        let runtime = self.world.scroll.clone();
        player.set_scroll_state(ScrollState::from_parts(viewport, runtime));
        self.player = Some(player);
        self.progress = ProgressState::new();
        self.progress
            .restore_statuses(snapshot.world.kraid_status, snapshot.world.ridley_status);
        if snapshot.world.bridge_spawned {
            self.progress.spawn_bridge();
        }
        let mut item_history = ItemHistory::new();
        for id in &snapshot.world.item_history {
            item_history.push(*id);
        }
        self.item_history = item_history;
        self.statues.load(
            &self.room.statues,
            &mut self.progress,
            self.world.scroll.display_page,
            direction,
        );
        self.power_ups = PickupSystem::new();
        self.drawn_items = [PowerUpSlot::empty(); 2];
        self.drawn_frame_count = 255;
        self.update_item_room_music_for_room(room_no);
        let name_table = (self.world.scroll.display_page ^ direction.code()) & 1;
        self.power_ups.spawn_for_entry(
            &self.room.special_items,
            snapshot.run.map_x,
            snapshot.run.map_y,
            name_table,
            &self.item_history,
        );
        self.doors = DoorSystem::new_with_history(
            &self.room.doors,
            self.room.active_page(),
            snapshot.run.map_x,
            snapshot.run.map_y,
            &self.item_history,
        );
        let initial_doors = self.room.doors.clone();
        self.reset_scroll_blocks_for_doors(name_table, &initial_doors);
        let enemy_records = self.room.enemies.clone();
        let pipe_records = self.room.pipe_bug_holes.clone();
        self.load_records_into_pool(&enemy_records, &pipe_records, true);
        let elevator_page = (self.world.scroll.display_page ^ direction.code()) & 1;
        self.elevators = ElevatorSystem::new(&self.room, elevator_page);
        self.elevators.sync_world(&mut self.world);
        self.weapons = WeaponSystem::new();
        self.tile_blasts = TileBlastSystem::default();
        self.enemies.reset_boss_counters();
        self.tourian.reset();
        self.ending_elevator_marked = false;
        self.pending_ending_switch = false;
        self.ending = None;
        self.mother_brain_status = 0;
        self.end_timer_high_byte = 255;
        self.draw_scroll = DrawScroll {
            scroll_x: snapshot.run.scroll_x as u8,
            scroll_y: snapshot.run.scroll_y as u8,
            display_page: self.world.scroll.display_page,
        };
        self.reload_tourian_for_room();
        // 门滚动块与 Tourian 逃逸无敌派生值在重建流程中被重置/同步；
        // 读档后再按快照恢复玩家侧值（Tourian 逃逸状态是瞬态不入快照，
        // 下一次 tick 会再次由 Tourian 派生）。
        self.world.scroll.scroll_blocks = snapshot.run.scroll_blocks;
        if let Some(player) = self.player.as_mut() {
            let viewport = self.world.viewport;
            let runtime = self.world.scroll.clone();
            player.set_scroll_state(ScrollState::from_parts(viewport, runtime));
            player.set_story_invulnerable(snapshot.run.player.story_invulnerable);
        }
        self.reset_sound();
        self.prev_title_routine = self.flow.routine();
        true
    }

    /// 电梯换区：只登记新区域数据并重载同序号房间；滚动、地图坐标、房间号保持行程状态。
    ///
    /// 语义对齐旧 `elev_D8BF`（`InArea`/`CopyAreaPointers`/`DestroyEnemies` 的可观察部分）：
    /// 不执行 `more_init` 的视口/地图重置，也不清 Samus 武器系统；音频/演出/结局留给 S5。
    /// 标题 START 新游戏：重置区域/视口/房间/历史/进度/雕像/拾取/门/电梯与密码恢复态。
    ///
    /// NAR 密码激活是会话级状态（旧 `InitializeStats` 不清 `NARPASSWORD`，仅在
    /// `InitializeAfterReset` 清），因此这里不重置 `nar_active`。
    pub(super) fn reset_new_game_world(&mut self) {
        self.samus_age = [0; 4];
        self.just_in_bailey = false;
        let area_idx = START_AREA;
        let area = game_domain::AreaId::from_raw(area_idx);
        self.world.area = area;
        let viewport = crate::world::start_viewport_for(area_idx);
        self.world.viewport = viewport;
        self.world.scroll = crate::scroll::ScrollRuntime::new(viewport.direction);
        self.world.door = None;
        let room_no = START_ROOM;
        if let Some(room) = RoomState::load(area_idx, room_no, viewport.map_x, viewport.map_y, viewport.direction) {
            self.room = room;
            self.world.room = Some(game_domain::RoomKey::new(area, room_no));
        } else {
            self.world.room = None;
        }
        self.progress = ProgressState::new();
        self.item_history = ItemHistory::new();
        self.statues.load(
            &self.room.statues,
            &mut self.progress,
            self.world.scroll.display_page,
            viewport.direction,
        );
        self.power_ups = PickupSystem::new();
        // 新一局尚未跑 `UpdateWorld`：旧 OAM 阴影快照作废（Title/Entering 不消费，
        // 入局后首个 `UpdateWorld` 重写）。
        self.drawn_items = [PowerUpSlot::empty(); 2];
        self.drawn_frame_count = 255;
        self.update_item_room_music_for_room(room_no);
        let name_table = (self.world.scroll.display_page ^ viewport.direction.code()) & 1;
        self.power_ups.spawn_for_entry(
            &self.room.special_items,
            viewport.map_x,
            viewport.map_y,
            name_table,
            &self.item_history,
        );
        self.doors = DoorSystem::new_with_history(
            &self.room.doors,
            self.room.active_page(),
            viewport.map_x,
            viewport.map_y,
            &self.item_history,
        );
        let initial_doors = self.room.doors.clone();
        self.reset_scroll_blocks_for_doors(name_table, &initial_doors);
        let enemy_records = self.room.enemies.clone();
        let pipe_records = self.room.pipe_bug_holes.clone();
        self.load_records_into_pool(&enemy_records, &pipe_records, true);
        let elevator_page = (self.world.scroll.display_page ^ self.world.viewport.direction.code()) & 1;
        self.elevators = ElevatorSystem::new(&self.room, elevator_page);
        self.elevators.sync_world(&mut self.world);
        self.weapons = WeaponSystem::new();
        self.tile_blasts = TileBlastSystem::default();
        self.room_load_window = None;
        self.timer_delay = 0;
        self.intro_lock_total = 0;
        self.intro_lock_elapsed = 0;
        self.intro_timer_delay = 0;
        self.wait_timer = None;
        self.paused = false;
        self.pending_go_password = false;
        self.pending_title_switch = false;
        self.pending_prepare_game_over = false;
        self.mother_brain_status = 0;
        self.end_timer_high_byte = 255;
        self.enemies.reset_boss_counters();
        self.tourian.reset();
        self.ending_elevator_marked = false;
        self.pending_ending_switch = false;
        self.ending = None;
        self.reload_tourian_for_room();
        self.prev_title_routine = self.flow.routine();
        self.reset_sound();
    }

    /// 密码恢复：把区域/房间/道具历史/进度/雕像项载入（玩家对象在进入过渡结束时创建）。
    pub(super) fn apply_password_world_restore(&mut self, restore: &PasswordRestore) {
        self.reset_sound();
        let area_idx = restore.area_index();
        self.timer_delay = 0;
        self.intro_lock_total = 0;
        self.intro_lock_elapsed = 0;
        self.intro_timer_delay = 0;
        self.wait_timer = None;
        self.paused = false;
        self.pending_go_password = false;
        self.pending_title_switch = false;
        self.pending_prepare_game_over = false;
        self.mother_brain_status = 0;
        self.end_timer_high_byte = 255;
        self.tile_blasts = TileBlastSystem::default();
        let area = game_domain::AreaId::from_raw(area_idx);
        self.world.area = area;
        let viewport = crate::world::start_viewport_for(area_idx);
        self.world.viewport = viewport;
        self.world.scroll = crate::scroll::ScrollRuntime::new(viewport.direction);
        self.world.door = None;
        let room_no = if area_idx == START_AREA { START_ROOM } else { 2 };
        if let Some(room) = RoomState::load(area_idx, room_no, viewport.map_x, viewport.map_y, viewport.direction) {
            self.room = room;
            self.world.room = Some(game_domain::RoomKey::new(area, room_no));
            self.progress = restore.progress;
            self.item_history = restore.item_history.clone();
            self.statues.load(
                &self.room.statues,
                &mut self.progress,
                self.world.scroll.display_page,
                viewport.direction,
            );
            self.power_ups.clear_all();
            // 旧 InitializeGame 调 ClearRAM_33_DF（清 `$33-$DF`，含 `$79 ItemRoomMusicStatus`）
            // 并按起始房号走 GetRoomNum；先显式清状态，避免沿用恢复前物品房曲状态。
            self.power_ups.clear_item_room_music();
            self.update_item_room_music_for_room(room_no);
            let name_table = (self.world.scroll.display_page ^ viewport.direction.code()) & 1;
            self.power_ups.spawn_for_entry(
                &self.room.special_items,
                viewport.map_x,
                viewport.map_y,
                name_table,
                &self.item_history,
            );
            self.doors = DoorSystem::new_with_history(
                &self.room.doors,
                self.room.active_page(),
                viewport.map_x,
                viewport.map_y,
                &self.item_history,
            );
            let initial_doors = self.room.doors.clone();
            self.reset_scroll_blocks_for_doors(name_table, &initial_doors);
            let enemy_records = self.room.enemies.clone();
            let pipe_records = self.room.pipe_bug_holes.clone();
            self.load_records_into_pool(&enemy_records, &pipe_records, true);
            let elevator_page = (self.world.scroll.display_page ^ self.world.viewport.direction.code()) & 1;
            self.elevators = ElevatorSystem::new(&self.room, elevator_page);
            self.elevators.sync_world(&mut self.world);
        } else {
            self.progress = restore.progress;
            self.item_history = restore.item_history.clone();
            self.world.room = None;
        }
        self.samus_age = restore.samus_age;
        self.just_in_bailey = restore.just_in_bailey;
        self.enemies.reset_boss_counters();
        self.tourian.reset();
        self.ending_elevator_marked = false;
        self.pending_ending_switch = false;
        self.ending = None;
        // 密码恢复后同样等入局首个 `UpdateWorld` 才重写 OAM 阴影。
        self.drawn_items = [PowerUpSlot::empty(); 2];
        self.drawn_frame_count = 255;
        self.reload_tourian_for_room();
    }

    /// 密码展示：由当前语义进度导出 `PasswordData`（CalculatePassword 语义）。
    pub(super) fn progress_password_data(&self) -> PasswordData {
        let mut bits = [0u8; 8];
        for index in 0..59usize {
            let Some(word) = game_data::assets::item_data_at(index) else {
                continue;
            };
            let low = (word & 255) as u8;
            let high = (word >> 8) as u8;
            let Some(kind) = ItemKind::try_from_u8(high >> 2) else {
                continue;
            };
            let map_x = ((low >> 5) & 7) | ((high & 3) << 3);
            let map_y = low & 31;
            if self
                .item_history
                .contains(&game_domain::ItemId::new(kind, map_x, map_y))
            {
                bits[index / 8] |= 1 << (index % 8);
            }
        }
        // 旧 `CalculatePassword`：MotherBrain（ItemData 第 58 项，PB7 bit2）已击败时
        // 惩罚重置 Tourian/Zebetite/导弹门位：PasswordByte+7=0、PasswordByte+6 &= 3。
        if self
            .item_history
            .contains(&game_domain::ItemId::new(ItemKind::MotherBrain, 0, 0))
        {
            bits[7] = 0;
            bits[6] &= 3;
        }
        let (gear, missiles) = self
            .player
            .as_ref()
            .map_or((0, 0), |player| (player.gear_from_abilities(), player.missiles));
        PasswordData {
            unique_item_bits: bits,
            area: self.world.area.raw() & 63,
            gear,
            missiles,
            samus_age: self.samus_age,
            just_in_bailey: self.just_in_bailey,
            kraid_status: self.progress.kraid_status(),
            ridley_status: self.progress.ridley_status(),
        }
    }

    /// 密码展示种子：先 `RandomNumbers` 再取低 4 位，直到非 0（旧 asm `@loop_random`）。
    pub(super) fn next_password_seed(&mut self) -> u8 {
        loop {
            self.rng.step();
            let seed = self.rng.random_number_1 & 15;
            if seed != 0 {
                return seed;
            }
        }
    }
}
