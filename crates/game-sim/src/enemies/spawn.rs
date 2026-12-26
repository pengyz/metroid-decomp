//! 房间敌人/管道虫生成与 `DestroyEnemies` 清槽语义。

use game_data::assets;

use super::state::{
    ContactResponse, EnemyExplosionSlot, EnemySlot, MellowHandlerSlot, MellowSlot, PipeBugHoleSlot,
    SkreeProjectileSlot, ENEMY_EXPLOSION_SLOT_COUNT, ENEMY_SLOT_COUNT, MELLOW_SLOT_COUNT,
    SKREE_PROJECTILE_SLOT_COUNT,
};
use super::{EnemyFrameContext, EnemyPool, EnemyRunError};
use crate::room::{RoomPipeBugHoleRecord, RoomState};

const PIPE_BUG_HOLE_EMPTY: u8 = 255;
const STATUS_RESTING: u8 = 1;

fn clear_enemy_extra(slot: &mut EnemySlot) {
    slot.status = 0;
    slot.enemy_type = 0;
    slot.name_table_page = 0;
    slot.anim_frame = 0;
    slot.anim_index = 0;
    slot.anim_delay = 0;
    slot.reset_anim_index = 0;
    slot.radius_x = 0;
    slot.radius_y = 0;
    slot.subpixel_y = 0;
    slot.subpixel_x = 0;
    slot.accel_y = 0;
    slot.accel_x = 0;
    slot.reserved = 0;
    slot.jump_displacement = 0;
    slot.contact_response = ContactResponse::default();
}

fn clear_explosion_extra(slot: &mut EnemyExplosionSlot) {
    slot.status = 0;
    slot.radius_y = 0;
    slot.radius_x = 0;
    slot.anim_frame = 0;
    slot.anim_delay = 0;
    slot.reset_anim_index = 0;
    slot.anim_index = 0;
    slot.name_table_page = 0;
}

impl EnemyPool {
    /// 进房 `DestroyEnemies 07:C8BB`：清 Extra 256 字节与页 `$97-$DE` 池。
    ///
    /// En 本体（`$0400`）的残留字段保留，供契约按原版编码空槽；PipeBugHole 池不在
    /// `DestroyEnemies` 的清除范围内（由房间 type7 记录与名表删除规则处理）。
    pub fn clear_for_room(&mut self) {
        for slot in &mut self.enemies {
            clear_enemy_extra(slot);
        }
        for slot in &mut self.enemy_projectiles {
            clear_enemy_extra(slot);
        }
        for slot in &mut self.explosions {
            clear_explosion_extra(slot);
        }
        self.skree_projectiles = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        self.drawn_explosions = [false; ENEMY_EXPLOSION_SLOT_COUNT];
        self.drawn_skree_projectiles = [false; SKREE_PROJECTILE_SLOT_COUNT];
        self.mellows = [MellowSlot::default(); MELLOW_SLOT_COUNT];
        self.mellow_handler = MellowHandlerSlot::default();
        self.metroid_latch = [0; super::ENEMY_SLOT_COUNT];
        self.metroid_on_samus = false;
    }

    /// 房间对象 type1 记录的敌人初始化（`LoadEnemy`）。
    ///
    /// 槽占用规则为原版 `status!=0 && 可见标志!=0`；miniboss 门禁读取
    /// `ctx.kraid_statue_status`（非零则跳过整条，零则置 `kraid_ridley_present`）。
    pub fn load_room_enemies(
        &mut self,
        room: &RoomState,
        ctx: &mut EnemyFrameContext<'_>,
    ) -> Result<(), EnemyRunError> {
        self.load_enemy_records(&room.enemies, ctx)
    }

    /// 按给定记录集加载敌人；供邻房切换使用（`other_enemies` 尚未激活成当前页）。
    pub fn load_enemy_records(
        &mut self,
        records: &[crate::room::RoomEnemyRecord],
        ctx: &mut EnemyFrameContext<'_>,
    ) -> Result<(), EnemyRunError> {
        let area = ctx.area;
        let name_table_page = (ctx.name_table_control ^ ctx.scroll_direction.code()) & 1;
        for record in records {
            let index = usize::from(record.slot);
            if index >= ENEMY_SLOT_COUNT {
                return Err(EnemyRunError::RecordSlotOutOfRange(record.slot));
            }
            self.init_enemy_slot(
                index,
                area,
                record.special_attributes | record.enemy_type,
                record.y,
                record.x,
                name_table_page,
                ctx,
            );
        }
        Ok(())
    }

    /// 房间特项 handler 1 `SpawnMapEnemy 07:EDF8`：把一条 Squeept 记录装入敌人槽。
    ///
    /// 特项记录 `[it_Type][args[0]][args[1]]` 被原版当作 `GetEnemyData 07:EB0C`
    /// 的 squeept 记录直接读取：槽号 = `item_type` 高半字节，`args[0]` 为原始敌型
    /// （高 2 位 special，低 6 位类型），`args[1]` 位置字节 `yyyyxxxx`。
    pub fn spawn_map_enemy(
        &mut self,
        slot: u8,
        enemy_type: u8,
        position: u8,
        ctx: &mut EnemyFrameContext<'_>,
    ) -> Result<(), EnemyRunError> {
        let index = usize::from(slot);
        if index >= ENEMY_SLOT_COUNT {
            return Err(EnemyRunError::RecordSlotOutOfRange(slot));
        }
        let name_table_page = (ctx.name_table_control ^ ctx.scroll_direction.code()) & 1;
        self.init_enemy_slot(
            index,
            ctx.area,
            enemy_type,
            (position & 240) | 8,
            (position << 4) | 12,
            name_table_page,
            ctx,
        );
        Ok(())
    }

    /// `LoadEnemy` 核心：槽占用检查 + `GetEnemyType` + `LEB4D` + 初始朝向/延迟/生命。
    ///
    /// 普通房间敌录与 Squeept 特项共用（两者在原版走同一段 `GetEnemyData`）。
    #[allow(clippy::too_many_arguments)]
    fn init_enemy_slot(
        &mut self,
        index: usize,
        area: u8,
        enemy_raw_type: u8,
        y: u8,
        x: u8,
        name_table_page: u8,
        ctx: &mut EnemyFrameContext<'_>,
    ) {
        let slot = &mut self.enemies[index];
        if slot.status != 0 && slot.behavior.visible {
            return;
        }
        let special = enemy_raw_type & 192;
        // GetEnemyType 先写 specialAttribs，再做 miniboss 存活门禁。
        slot.special_attributes = special;
        if special & 64 != 0 {
            if ctx.kraid_statue_status != 0 {
                return;
            }
            ctx.kraid_ridley_present = true;
        }
        let enemy_type = enemy_raw_type & 63;
        slot.enemy_type = enemy_type;
        slot.y = y;
        slot.x = x;
        slot.status = STATUS_RESTING;
        slot.is_hit = 0;
        slot.name_table_page = name_table_page;
        let table_index = usize::from(enemy_type);
        let facing = assets::enemy_facing(area)[table_index];
        slot.behavior.vertical_facing_axis = facing & 128 != 0;
        slot.delay = assets::enemy_init_delay(area)[table_index];
        slot.state_timer = assets::enemy_force_speed_delay(area)[table_index];
        let mut health = assets::enemy_health(area)[table_index];
        if special & 128 != 0 {
            health = health.wrapping_shl(1);
        }
        slot.health = health;
    }

    /// 进房按记录集重建全部敌人池（换区/游戏开始，对应 DestroyEnemies 路径）。
    pub fn load_room_records(
        &mut self,
        enemies: &[crate::room::RoomEnemyRecord],
        pipe_bug_holes: &[RoomPipeBugHoleRecord],
        ctx: &mut EnemyFrameContext<'_>,
    ) -> Result<(), EnemyRunError> {
        self.clear_for_room();
        self.load_enemy_records(enemies, ctx)?;
        for record in pipe_bug_holes {
            self.spawn_pipe_bug_hole(record, ctx);
        }
        Ok(())
    }

    /// `DeleteOffscreenRoomSprites`（`07:EC9B`）中敌人/派生池部分：
    /// 即将进入视野的名表（`nt=(PPCTRL^ScrollDir)&1`）上不可见的旧对象清除。
    /// 只清状态并保留槽内残留，对应原版 `status←0`/`$FF` 写入。
    pub fn delete_offscreen_room_sprites(&mut self, target_name_table: u8) {
        for slot in &mut self.enemies {
            if (target_name_table ^ slot.name_table_page) & 1 == 0 && !slot.behavior.visible {
                slot.status = 0;
            }
        }
        for mellow in &mut self.mellows {
            if (target_name_table ^ mellow.name_table_page) & 1 == 0 {
                mellow.status = 0;
            }
        }
        for hole in &mut self.pipe_bug_holes {
            if (target_name_table ^ hole.name_table_page) & 1 == 0 {
                hole.status = 255;
            }
        }
    }

    /// 滚屏进房只把记录装入空闲槽位；已占用（status!=0 且 visible）的敌人保留。
    ///
    /// `DeleteOffscreenRoomSprites`（`07:EC9B`）由调用方在特项生成（`ScanForItems
    /// 07:ED98`）之前显式执行，以保持 `DeleteOffscreen → ScanForItems → LoadEnemy`
    /// 的原版顺序：否则这里再删一次会把刚由特项生成的 mellow/Squeept 清掉。
    pub fn load_room_records_preserving_existing(
        &mut self,
        enemies: &[crate::room::RoomEnemyRecord],
        pipe_bug_holes: &[RoomPipeBugHoleRecord],
        ctx: &mut EnemyFrameContext<'_>,
    ) -> Result<(), EnemyRunError> {
        self.load_enemy_records(enemies, ctx)?;
        for record in pipe_bug_holes {
            self.spawn_pipe_bug_hole(record, ctx);
        }
        Ok(())
    }

    /// 房间对象 type7 记录的 PipeBugHole 初始化（`LoadPipeBugHole 07:EC57`）。
    pub fn spawn_pipe_bug_hole(
        &mut self,
        record: &RoomPipeBugHoleRecord,
        ctx: &EnemyFrameContext<'_>,
    ) {
        for slot in self.pipe_bug_holes.iter_mut().rev() {
            if slot.status == PIPE_BUG_HOLE_EMPTY {
                slot.enemy_slot = record.enemy_slot;
                slot.status = record.enemy_type;
                slot.y = record.y;
                slot.x = record.x;
                slot.name_table_page = (ctx.name_table_control ^ ctx.scroll_direction.code()) & 1;
                return;
            }
        }
    }

    /// 房间载入时按出现顺序应用 type1 与 type7 记录。
    pub fn load_room_objects(
        &mut self,
        room: &RoomState,
        ctx: &mut EnemyFrameContext<'_>,
    ) -> Result<(), EnemyRunError> {
        self.load_room_enemies(room, ctx)?;
        for record in &room.pipe_bug_holes {
            self.spawn_pipe_bug_hole(record, ctx);
        }
        Ok(())
    }
}

/// 新建空池：PipeBugHole 空槽状态为 255（`#FF` 空）。
pub const fn empty_pipe_bug_hole() -> PipeBugHoleSlot {
    PipeBugHoleSlot {
        status: PIPE_BUG_HOLE_EMPTY,
        enemy_slot: 0,
        y: 0,
        x: 0,
        name_table_page: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::EnemyBehavior;
    use crate::enemies::visibility::is_object_visible;
    use crate::room::RoomEnemyRecord;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection};

    fn test_layout() -> RoomLayout {
        RoomLayout {
            columns: 16,
            rows: 15,
            cells: vec![
                RoomCell {
                    tile: game_domain::TileRef {
                        tile: 0,
                        palette: 0
                    },
                    passable: true
                };
                16 * 15
            ],
            palette: 0,
        }
    }

    fn ctx<'a>(
        layout: &'a RoomLayout,
        rng: &'a mut super::super::RngState,
    ) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 0,
            room: 24,
            player_x: 0,
            player_y: 0,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Right,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        }
    }

    #[test]
    fn room_load_records_match_expected_counts() {
        let _ = game_data::assets::ensure_ready();
        let room24 = RoomState::load(0, 24, 6, 14, ScrollDirection::Right).expect("room24");
        assert_eq!(room24.enemies.len(), 3, "room24 3 条 type1");
        let slots: Vec<u8> = room24.enemies.iter().map(|r| r.slot).collect();
        assert_eq!(slots, vec![3, 0, 2]);
        assert_eq!(room24.enemies[1].special_attributes, 128, "槽0 tough");
        assert!(room24.enemies.iter().all(|r| r.enemy_type == 5));
        let room19 = RoomState::load(0, 19, 5, 14, ScrollDirection::Right).expect("room19");
        assert_eq!(room19.enemies.len(), 2);
        let room9 = RoomState::load(0, 9, 12, 7, ScrollDirection::Right).expect("room9");
        assert_eq!(room9.enemies.len(), 2);
        assert!(
            room9.enemies.iter().all(|r| r.enemy_type == 5),
            "room9 has two Crawler (type5) records"
        );
        let mut slots9: Vec<u8> = room9.enemies.iter().map(|r| r.slot).collect();
        slots9.sort_unstable();
        assert_eq!(slots9, vec![4, 5]);
    }

    #[test]
    fn load_room_enemies_initializes_slot_and_keeps_unwritten_fields() {
        let _ = game_data::assets::ensure_ready();
        let layout = test_layout();
        let mut rng = super::super::RngState::new();
        let room = RoomState::load(0, 24, 6, 14, ScrollDirection::Right).expect("room24");
        let mut c = ctx(&layout, &mut rng);
        c.name_table_control = 1;
        c.scroll_direction = ScrollDirection::Right;
        let mut pool = EnemyPool::new();
        pool.enemies[0].behavior = EnemyBehavior {
            half_rate_skip: true,
            facing_up: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].movement_index = 9;
        pool.enemies[0].x = 77;
        pool.load_room_enemies(&room, &mut c).unwrap();
        let slot0 = pool.enemies[0];
        assert_eq!(slot0.special_attributes, 128);
        assert_eq!(slot0.enemy_type, 5);
        assert_eq!(
            slot0.behavior,
            EnemyBehavior {
                vertical_facing_axis: assets::enemy_facing(0)[5] & 128 != 0,
                half_rate_skip: true,
                facing_up: true,
                facing_left: true,
                ..EnemyBehavior::default()
            },
            "load preserves semantic flags and rotates vertical facing axis from facing table"
        );
        assert_eq!(slot0.status, 1);
        assert_eq!(slot0.is_hit, 0);
        assert_eq!(slot0.movement_index, 9, "未写字段保留残留");
        assert_eq!(
            slot0.name_table_page, 0,
            "name_table_page=(1 ^ Right=3)&1=0"
        );
        assert_eq!(slot0.y, (80u8 & 240) | 8);
        assert_eq!(slot0.x, room.enemies[1].x);
        assert_eq!(slot0.health, assets::enemy_health(0)[5].wrapping_shl(1));
        assert_eq!(pool.enemies[2].status, 1);
        assert_eq!(pool.enemies[1].status, 0, "无槽1记录");
        assert_eq!(pool.enemies[4].status, 0, "未占用的槽保持空");
    }

    #[test]
    fn miniboss_special_is_written_before_statue_gate_skip() {
        let _ = game_data::assets::ensure_ready();
        let layout = test_layout();
        let mut rng = super::super::RngState::new();
        let mut room = RoomState::load(0, 24, 6, 14, ScrollDirection::Right).expect("room24");
        room.enemies.push(RoomEnemyRecord {
            slot: 1,
            enemy_type: 8,
            special_attributes: 64,
            y: 80,
            x: 60,
        });
        let mut c = ctx(&layout, &mut rng);
        c.kraid_statue_status = 1; // statue still alive -> skip after writing special
        let mut pool = EnemyPool::new();
        let before = pool.enemies[1].special_attributes;
        pool.load_room_enemies(&room, &mut c).unwrap();
        assert_eq!(pool.enemies[1].special_attributes, 64);
        assert_ne!(before, 64);
        assert_eq!(pool.enemies[1].status, 0, "miniboss skipped");
        assert!(!c.kraid_ridley_present);
    }

    #[test]
    fn clear_for_room_clears_extra_but_preserves_enemy_body() {
        let mut pool = EnemyPool::new();
        pool.enemies[2].status = 2;
        pool.enemies[2].x = 42;
        pool.enemies[2].y = 99;
        pool.enemies[2].health = 7;
        pool.enemies[2].behavior = EnemyBehavior {
            target_in_range: true,
            facing_up: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[2].enemy_type = 5;
        pool.enemies[2].radius_x = 8;
        pool.enemies[2].anim_frame = 3;
        pool.clear_for_room();
        let slot = pool.enemies[2];
        assert_eq!(slot.status, 0);
        assert_eq!(slot.radius_x, 0);
        assert_eq!(slot.anim_frame, 0);
        assert_eq!(slot.enemy_type, 0);
        assert_eq!(slot.x, 42, "En 本体残留保留");
        assert_eq!(slot.y, 99);
        assert_eq!(slot.health, 7);
        assert_eq!(
            slot.behavior,
            EnemyBehavior {
                target_in_range: true,
                facing_up: true,
                facing_left: true,
                ..EnemyBehavior::default()
            }
        );
    }

    #[test]
    fn load_room_records_reloads_enemies_and_pipes_and_preserves_body_residue() {
        let layout = test_layout();
        let mut rng = super::super::RngState::new();
        let mut c = ctx(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[0].x = 55;
        pool.enemies[0].y = 66;
        pool.enemies[0].speed_x = 7;
        pool.enemies[0].health = 3;
        let enemies = [RoomEnemyRecord {
            slot: 2,
            enemy_type: 4,
            special_attributes: 0,
            y: 40,
            x: 120,
        }];
        let pipes = [RoomPipeBugHoleRecord {
            enemy_slot: 16,
            enemy_type: 7,
            y: 30,
            x: 70,
        }];
        pool.load_room_records(&enemies, &pipes, &mut c)
            .expect("load_room_records");
        assert_eq!(pool.enemies[2].status, 1);
        assert_eq!(pool.enemies[2].enemy_type, 4);
        assert_eq!((pool.enemies[2].x, pool.enemies[2].y), (120, 40));
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.enemies[0].x, 55, "En 本体残留保留");
        assert_eq!(pool.enemies[0].y, 66);
        assert_eq!(pool.enemies[0].speed_x, 7);
        assert_eq!(pool.enemies[0].health, 3);
        assert_eq!(pool.pipe_bug_holes[3].status, 7);
        assert_eq!(pool.pipe_bug_holes[3].enemy_slot, 16);
        assert_eq!(pool.pipe_bug_holes[3].x, 70);
    }

    #[test]
    fn pipe_bug_hole_loads_into_last_empty_slot() {
        let layout = test_layout();
        let mut rng = super::super::RngState::new();
        let mut c = ctx(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes = [empty_pipe_bug_hole(); 4];
        let rec = RoomPipeBugHoleRecord {
            enemy_slot: 16,
            enemy_type: 7,
            y: 40,
            x: 80,
        };
        pool.spawn_pipe_bug_hole(&rec, &c);
        assert_eq!(pool.pipe_bug_holes[3].status, 7, "从槽3向前找空槽");
        assert_eq!(pool.pipe_bug_holes[3].enemy_slot, 16);
        assert_eq!(pool.pipe_bug_holes[3].x, 80);
    }

    #[test]
    fn visibility_helper_direct() {
        use game_domain::ScrollDirection;
        assert!(!is_object_visible(
            5,
            20,
            8,
            0,
            0,
            ScrollDirection::Right,
            3,
            0
        ));
        assert!(is_object_visible(
            20,
            20,
            1,
            0,
            0,
            ScrollDirection::Right,
            3,
            0
        ));
    }

    #[test]
    fn spawn_map_enemy_decodes_squeept_record_like_get_enemy_data() {
        let _ = game_data::assets::ensure_ready();
        let layout = test_layout();
        let mut rng = super::super::RngState::new();
        let mut c = ctx(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        // Norfair room44 特项：slot4 raw=139(0x8B: tough+type11)、pos=233(0xE9: y=0xE8,x=0x9C)。
        pool.spawn_map_enemy(4, 139, 233, &mut c)
            .expect("spawn_map_enemy");
        let slot = pool.enemies[4];
        assert_eq!(slot.status, 1);
        assert_eq!(slot.enemy_type, 11);
        assert_eq!(slot.special_attributes, 128);
        assert_eq!(slot.y, 232);
        assert_eq!(slot.x, 156);
        assert_eq!(slot.health, assets::enemy_health(0)[11].wrapping_shl(1));
    }
}
