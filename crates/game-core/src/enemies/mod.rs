//! 阶段 2 S3 敌人与投射物的公共框架。
//!
//! 房间对象解析依赖 `room` 模块，Sim 相位接入由后续 Task 完成；本模块先提供
//! 可独立测试的语义槽、确定性随机数、公共状态机、可见性、移动/动画与 AI 分派。

pub mod ai;
pub mod animation;
pub mod boss;
pub mod common;
pub mod crawler;
pub mod dragon;
pub mod explosions;
pub mod framework;
pub mod geometry;
pub mod mellow;
pub mod metroid;
pub mod movement;
pub mod multiviola;
pub mod pipe_bug;
pub mod pipe_bug_holes;
pub mod polyp;
pub mod projectile;
pub mod registry;
pub mod rinka;
pub mod rio;
pub mod ripper;
pub mod sidehopper;
pub mod skree;
pub mod spawn;
pub mod squeept;
pub mod status;
pub use status::EnemyStatus;
pub mod state;
pub mod swooper;
pub mod visibility;
pub mod waver;

use crate::{sound::SfxId, ScrollDirection, StatueKind};

use crate::player::Player;

pub use state::{
    ContactResponse, EnemyBehavior, EnemyExplosionSlot, EnemyProjectileSlot, EnemyRunError, EnemySlot,
    MellowHandlerSlot, MellowSlot, PipeBugHoleSlot, RngState, SkreeProjectileSlot, ENEMY_EXPLOSION_SLOT_COUNT,
    ENEMY_PROJECTILE_SLOT_COUNT, ENEMY_SLOT_COUNT, MELLOW_SLOT_COUNT, PIPE_BUG_HOLE_SLOT_COUNT,
    SKREE_PROJECTILE_SLOT_COUNT,
};

/// 敌人公共框架每帧所需的输入（语义值，不携带平台/存储细节）。
#[derive(Debug)]
pub struct EnemyFrameContext<'a> {
    /// 当前区域码（`0..=4` 的顺序为 Brinstar/Norfair/Kraid/Tourian/Ridley。
    pub area: u8,
    /// 当前房间号（语义值，供后续 AI 使用）。
    pub room: u8,
    pub player_x: u8,
    pub player_y: u8,
    pub player_name_table_page: u8,
    pub frame_count: u8,
    /// 当前滚动方向码 0..=3（Up/Down/Left/Right）。
    pub scroll_direction: ScrollDirection,
    pub scroll_x: u8,
    pub scroll_y: u8,
    /// 当前名表控制影子（`PPUCTRL` 语义值，仅用于对象名表比较）。
    pub name_table_control: u8,
    /// 当前房间静态网格（移动碰撞使用）。
    pub layout: &'a crate::RoomLayout,
    /// 当前活动网格对应的显示页（0/1，与 `RoomState::active_page` 一致）。
    pub active_layout_page: u8,
    /// 另一显示页的静态网格（滚屏换房后保留前一页，供跨页敌人碰撞使用）。
    pub other_layout: Option<&'a crate::RoomLayout>,
    /// 确定性随机数（与 Sim/Task 7 共享同一状态）。
    pub rng: &'a mut RngState,
    /// 雕像状态（0=未击败，供 miniboss 门禁用）。
    pub kraid_statue_status: u8,
    /// 是否曾载入过 Kraid/Ridley 小 Boss（供 Sim 读取）。
    pub kraid_ridley_present: bool,
    /// 旧版 `EndTimer+1` 的高字节（正常为 `0xFF`；非 `0xFF` 表示逃逸计时进行中）。
    pub end_timer_high_byte: u8,
}

/// Kraid/Ridley 手部弹体的发射节奏计数器（语义状态，随新游戏清空）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BossCounters {
    pub kraid_lint: u8,
    pub kraid_nail: u8,
    pub ridley_fireball: u8,
}

/// 全部敌人语义池。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnemyPool {
    pub enemies: [EnemySlot; ENEMY_SLOT_COUNT],
    pub enemy_projectiles: [EnemyProjectileSlot; ENEMY_PROJECTILE_SLOT_COUNT],
    pub explosions: [EnemyExplosionSlot; ENEMY_EXPLOSION_SLOT_COUNT],
    pub skree_projectiles: [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    /// 本拍爆炸槽是否真的执行了 `DrawEnemy`（等价 OAM 阴影：移除槽的当拍
    /// NES 仍画最后有效帧，下一拍才停画；冻结拍不更新，保留上一拍 OAM）。
    pub drawn_explosions: [bool; ENEMY_EXPLOSION_SLOT_COUNT],
    /// 本拍 Skree 弹槽是否真的执行了 `ObjDrawFrame`。
    pub drawn_skree_projectiles: [bool; SKREE_PROJECTILE_SLOT_COUNT],
    pub mellows: [MellowSlot; MELLOW_SLOT_COUNT],
    pub mellow_handler: MellowHandlerSlot,
    pub pipe_bug_holes: [PipeBugHoleSlot; PIPE_BUG_HOLE_SLOT_COUNT],
    /// Metroid 六槽吸附进度（`$77F8-$77FD` 的语义状态）。
    pub metroid_latch: [u8; ENEMY_SLOT_COUNT],
    /// 原版 `MetroidOnSamus` 标志。
    pub metroid_on_samus: bool,
    /// 本房导弹掉落配额上限（`MissilePickupQtyMax $93`）。
    pub pickup_missile_qty_max: u8,
    /// 本房导弹掉落配额当前值（`MissilePickupQtyCur $95`）。
    pub pickup_missile_qty_cur: u8,
    /// 本房能量掉落配额上限（`EnergyPickupQtyMax $94`）。
    pub pickup_energy_qty_max: u8,
    /// 本房能量掉落配额当前值（`EnergyPickupQtyCur $96`）。
    pub pickup_energy_qty_cur: u8,
    /// 本次敌相位中完成的小 Boss 击败事件（Kraid/Ridley），由 Sim 消费并写入进度。
    pub pending_boss_defeats: Vec<StatueKind>,
    /// 小 Boss 击杀延时语义值（旧 `MiniBossKillDelayFlag = InArea & $0F`；Kraid=2/Ridley=4）。
    pub mini_boss_kill_delay: u8,
    /// 进入本帧前已经击败的 Boss 快照（Kraid/Ridley），避免重复结算 +75/状态。
    pub boss_defeated: [bool; 2],
    /// Boss 手部弹体发射计数器。
    pub boss_counters: BossCounters,
    /// 本帧待消费的玩法音效（语义 ID，不含硬件细节）。
    pub pending_sfx: Vec<SfxId>,
}

impl Default for EnemyPool {
    fn default() -> Self {
        Self::new()
    }
}

impl EnemyPool {
    /// 取走本帧累积的玩法音效请求。
    pub fn take_pending_sfx(&mut self) -> Vec<SfxId> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// 空池。
    #[must_use]
    pub fn new() -> Self {
        Self {
            enemies: [EnemySlot::default(); ENEMY_SLOT_COUNT],
            enemy_projectiles: [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT],
            explosions: [EnemyExplosionSlot::default(); ENEMY_EXPLOSION_SLOT_COUNT],
            skree_projectiles: [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT],
            drawn_explosions: [false; ENEMY_EXPLOSION_SLOT_COUNT],
            drawn_skree_projectiles: [false; SKREE_PROJECTILE_SLOT_COUNT],
            mellows: [MellowSlot::default(); MELLOW_SLOT_COUNT],
            mellow_handler: MellowHandlerSlot::default(),
            pipe_bug_holes: [PipeBugHoleSlot {
                status: 255,
                enemy_slot: 0,
                y: 0,
                x: 0,
                name_table_page: 0,
            }; PIPE_BUG_HOLE_SLOT_COUNT],
            metroid_latch: [0; ENEMY_SLOT_COUNT],
            metroid_on_samus: false,
            pickup_missile_qty_max: 0,
            pickup_missile_qty_cur: 0,
            pickup_energy_qty_max: 0,
            pickup_energy_qty_cur: 0,
            pending_boss_defeats: Vec::new(),
            mini_boss_kill_delay: 0,
            boss_defeated: [false; 2],
            boss_counters: BossCounters::default(),
            pending_sfx: Vec::new(),
        }
    }

    /// 清空 Boss 发射计数器（新游戏/密码恢复）。
    pub fn reset_boss_counters(&mut self) {
        self.boss_counters = BossCounters::default();
    }

    /// 取走本帧新增的小 Boss 击败记录（Sim 用来写入持久进度）。
    pub fn take_pending_boss_defeats(&mut self) -> Vec<StatueKind> {
        std::mem::take(&mut self.pending_boss_defeats)
    }

    /// 门入场时按 `SamusEnterDoor` 语义重算本房掉落配额。
    ///
    /// `missile_max = r & 15`，`energy_max = (r & 15) * 2 + 64`，当前计数清零。
    pub fn initialize_pickup_quota_on_door_entry(&mut self, random_number_1: u8) {
        let low = random_number_1 & 15;
        self.pickup_missile_qty_max = low;
        self.pickup_missile_qty_cur = 0;
        self.pickup_energy_qty_max = (low << 1) | 64;
        self.pickup_energy_qty_cur = 0;
    }

    /// 游戏启动时（尚无门入场）的初始配额：Brinstar 为 39，其它区域 47。
    pub fn initialize_pickup_quota_at_game_start(&mut self, area_raw: u8) {
        // 旧 `InArea & #$0F == 0` 选 Brinstar 的 39；其余区域 47。
        let initial = if area_raw & 15 == 0 { 39 } else { 47 };
        self.pickup_missile_qty_max = initial;
        self.pickup_energy_qty_max = initial;
        self.pickup_missile_qty_cur = 0;
        self.pickup_energy_qty_cur = 0;
    }

    /// 生成一枚敌弹（`SpawnEnProjectile 07:F870`）。
    pub fn spawn_en_projectile(
        &mut self,
        shooter_slot: u8,
        expected_status: u8,
        movement_id: u8,
        anim_table_index: u8,
        anim_index_pair: [u8; 2],
        ctx: &EnemyFrameContext<'_>,
    ) -> bool {
        projectile::spawn_en_projectile(
            self,
            shooter_slot,
            expected_status,
            movement_id,
            anim_table_index,
            anim_index_pair,
            ctx,
        )
    }

    /// Skree 爆裂时向 4 个弹槽写入固定延迟与位置。
    pub fn spawn_skree_burst(&mut self, x: u8, y: u8, name_table_page: u8) {
        skree::spawn_skree_burst(&mut self.skree_projectiles, x, y, name_table_page);
    }

    /// 执行一帧敌人槽循环（槽 5→0，保留原版可见性/30FPS/空槽语义）。
    pub fn update_frame(&mut self, ctx: &mut EnemyFrameContext<'_>, player: &mut Player) -> Result<(), EnemyRunError> {
        for slot_id in (0..ENEMY_SLOT_COUNT).rev() {
            let status = self.enemies[slot_id].status;
            if status == 1 || status == 2 {
                let slot = &self.enemies[slot_id];
                let visible = if slot.behavior.visible {
                    true
                } else {
                    visibility::is_object_visible(
                        slot.x,
                        slot.y,
                        slot.radius_x,
                        slot.name_table_page,
                        ctx.name_table_control,
                        ctx.scroll_direction,
                        ctx.scroll_x,
                        ctx.scroll_y,
                    )
                };
                if !visible {
                    continue;
                }
            }
            let parity = ((slot_id as u8) ^ ctx.frame_count) & 1;
            self.enemies[slot_id].behavior.half_rate_skip = parity != 0;
            let pre_ai_status = self.enemies[slot_id].status;
            common::update_slot(self, slot_id, ctx, pre_ai_status, player)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::EnemySlot;
    use crate::{RoomCell, RoomLayout, TileRef};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef { tile: 0, palette: 0 },
                    passable: true,
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(grid: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 2,
            room: 1,
            player_x: 0,
            player_y: 0,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Right,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout: grid,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        }
    }

    #[test]
    fn update_frame_bit6_formula_and_ge7_remove_order() {
        let grid = layout();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 0;
        pool.enemies[5].status = 9;
        pool.enemies[5].behavior = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        };
        ctx.frame_count = 0;
        pool.update_frame(&mut ctx, &mut crate::player::Player::new_ready())
            .unwrap();
        assert!(!pool.enemies[0].behavior.half_rate_skip);
        // slot5 先按公式更新 half_rate_skip（保留其他行为位），再经分派移除。
        assert_eq!(pool.enemies[5].status, 0);
        assert_eq!(
            pool.enemies[5].behavior,
            EnemyBehavior {
                facing_left: true,
                half_rate_skip: true,
                ..EnemyBehavior::default()
            }
        );
    }

    #[test]
    fn invisible_slot_skips_bit6_preai_and_ai() {
        let grid = layout();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[2].status = 2;
        pool.enemies[2].x = 0;
        pool.enemies[2].behavior = EnemyBehavior::default();
        pool.enemies[2].is_hit = 7;
        ctx.frame_count = 0;
        ctx.scroll_x = 10;
        pool.update_frame(&mut ctx, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(
            pool.enemies[2].behavior,
            EnemyBehavior::default(),
            "不可见不得更新 half_rate_skip/可见位"
        );
        assert_eq!(pool.enemies[2].is_hit, 7, "不可见不得清 isHit");
    }

    #[test]
    fn resting_30fps_gate_holds_delay_and_active_branch_clears_is_hit() {
        let grid = layout();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 1;
        pool.enemies[0].enemy_type = 2; // Kraid type 2: Rts95Cb（Task2 已接边界 AI）
        pool.enemies[0].behavior = EnemyBehavior {
            activation_allowed: true,
            visible: true,
            ..EnemyBehavior::default()
        }; // 可见 + 允许激活
        pool.enemies[0].delay = 3;
        // slot0 在偶帧 bit6=0，delay 递减。
        pool.update_frame(&mut ctx, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[0].delay, 2);
        // 在奇帧 bit6=1，Resting 前置块被跳过，delay 不变。
        ctx.frame_count = 1;
        pool.update_frame(&mut ctx, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[0].delay, 2);
    }

    #[test]
    fn visible_active_slot_gets_visibility_latch_and_clears_hit_fields() {
        let grid = layout();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 4;
        pool.enemies[0].prev_status = 2;
        pool.enemies[0].state_timer = 200;
        pool.enemies[0].enemy_type = 2;
        pool.enemies[0].x = 10;
        pool.enemies[0].y = 10;
        pool.enemies[0].radius_x = 4;
        pool.enemies[0].behavior = EnemyBehavior::default();
        pool.enemies[0].is_hit = 5;
        pool.enemies[0].weapon_action = 9;
        pool.update_frame(&mut ctx, &mut crate::player::Player::new_ready())
            .unwrap();
        assert!(pool.enemies[0].behavior.visible);
        assert_eq!(pool.enemies[0].is_hit, 0);
        assert_eq!(pool.enemies[0].weapon_action, 0);
    }

    #[test]
    fn clear_for_room_keeps_enemy_body() {
        let mut pool = EnemyPool::new();
        pool.enemies[0] = EnemySlot::default();
        pool.enemies[0].status = 2;
        pool.enemies[0].x = 77;
        pool.pipe_bug_holes[0].status = 5;
        pool.clear_for_room();
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.enemies[0].x, 77);
        assert_eq!(pool.pipe_bug_holes[0].status, 5);
    }
}
