//! 敌人 AI 公共入口：构建共享上下文并转交注册表分派。
//!
//! 各敌人行为位于对应垂直切片模块（`skree.rs`、`polyp.rs`、……），
//! 共享机制位于 `framework.rs`，本模块不按敌人种类堆叠分派。

use game_data::enemy::enemy_ai;

use super::framework::AiCall;
use super::registry;
use super::state::{EnemyRunError, EnemySlot, SkreeProjectileSlot, SKREE_PROJECTILE_SLOT_COUNT};
use super::{BossCounters, EnemyFrameContext};
use crate::player::Player;

/// AI 执行完后进入哪条公共尾件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiTail {
    /// `UpdateEnemyCommon_Decide`：按 `EnemyStatusPreAI` 选择 NoMove / NoMoveNoAnim / Full。
    Decide,
    /// `UpdateEnemyCommon_noMove`：推进动画 + 清标志。
    NoMove,
    /// `UpdateEnemyCommon_noMoveNoAnim`：不推进动画 + 清标志。
    NoMoveNoAnim,
    /// `UpdateEnemyCommon`：动画 + 移动 + 清标志。
    Full,
    /// 直接返回（RemoveEnemy / Rts95Cb / 特殊早退）。
    Skip,
}

/// AI 执行完后的公共分派结果。
///
/// 动画延迟通道对应原版 `$00`（Active）与 `$01`（Resting）的临时量：
/// `Full`/`Decide` 的 active 路径用 `active_anim_delay`，`NoMove`/`Decide`
/// 的 resting 路径用 `resting_anim_delay`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiOutcome {
    pub tail: AiTail,
    pub active_anim_delay: u8,
    pub resting_anim_delay: u8,
}

impl AiOutcome {
    pub const fn decide(active_anim_delay: u8, resting_anim_delay: u8) -> Self {
        Self {
            tail: AiTail::Decide,
            active_anim_delay,
            resting_anim_delay,
        }
    }

    pub const fn no_move(delay: u8) -> Self {
        Self {
            tail: AiTail::NoMove,
            active_anim_delay: 0,
            resting_anim_delay: delay,
        }
    }

    pub const fn no_move_no_anim() -> Self {
        Self {
            tail: AiTail::NoMoveNoAnim,
            active_anim_delay: 0,
            resting_anim_delay: 0,
        }
    }

    pub const fn full(delay: u8) -> Self {
        Self {
            tail: AiTail::Full,
            active_anim_delay: delay,
            resting_anim_delay: 0,
        }
    }

    pub const fn skip() -> Self {
        Self {
            tail: AiTail::Skip,
            active_anim_delay: 0,
            resting_anim_delay: 0,
        }
    }
}

/// 按 `area` 与槽 `enemy_type` 分派一次 AI。未实现分支返回 `AiMissing`。
#[allow(clippy::too_many_arguments)]
pub fn run_ai(
    area: u8,
    enemies: &mut [EnemySlot; super::ENEMY_SLOT_COUNT],
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    pre_ai_status: u8,
    skree_projectiles: &mut [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    enemy_projectiles: &mut [EnemySlot; super::ENEMY_PROJECTILE_SLOT_COUNT],
    metroid_latch: &mut [u8; super::ENEMY_SLOT_COUNT],
    metroid_on_samus: &mut bool,
    player: &mut Player,
    boss_counters: &mut BossCounters,
    pending_sfx: &mut Vec<game_domain::sound::SfxId>,
) -> Result<AiOutcome, EnemyRunError> {
    let ai = enemy_ai(area, enemies[slot_id].enemy_type)?;
    let mut call = AiCall {
        ai,
        area,
        enemies,
        slot_id,
        ctx,
        pre_ai_status,
        skree_projectiles,
        enemy_projectiles,
        metroid_latch,
        metroid_on_samus,
        player,
        boss_counters,
        pending_sfx,
    };
    registry::dispatch(ai, &mut call)
}

#[cfg(test)]
mod tests {
    use super::super::state::EnemyBehavior;
    use super::*;
    use game_data::assets;
    use game_data::enemy::EnemyAi;

    fn run_ai_test(
        area: u8,
        slot: &mut EnemySlot,
        ctx: &EnemyFrameContext<'_>,
        id: usize,
        pre: u8,
        skree: &mut [super::super::SkreeProjectileSlot; 4],
    ) -> Result<AiOutcome, EnemyRunError> {
        let mut projectiles = [EnemySlot::default(); super::super::ENEMY_PROJECTILE_SLOT_COUNT];
        let mut latch = [0u8; super::super::ENEMY_SLOT_COUNT];
        let mut on_samus = false;
        let mut player = crate::player::Player::new_ready();
        let mut enemies = [EnemySlot::default(); super::super::ENEMY_SLOT_COUNT];
        enemies[id] = *slot;
        let mut boss_counters = BossCounters::default();
        let result = run_ai(
            area,
            &mut enemies,
            ctx,
            id,
            pre,
            skree,
            &mut projectiles,
            &mut latch,
            &mut on_samus,
            &mut player,
            &mut boss_counters,
            &mut Vec::new(),
        );
        *slot = enemies[id];
        result
    }
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef { tile: 200, palette: 0 },
                    passable: true,
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(layout: &'a RoomLayout, rng: &'a mut super::super::RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 0,
            room: 0,
            player_x: 128,
            player_y: 176,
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

    fn call<'a>(
        area: u8,
        slot: &mut EnemySlot,
        ctx: &'a EnemyFrameContext<'a>,
        skree: &mut [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    ) -> Result<AiOutcome, EnemyRunError> {
        let id = 0;
        run_ai_test(area, slot, ctx, id, slot.status, skree)
    }

    #[test]
    fn tourian_special_returns_no_move_with_delay_one() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let mut ctx = context(&layer, &mut rng);
        ctx.area = 3;
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.enemy_type = 2;
        slot.status = 2;
        let outcome = run_ai_test(3, &mut slot, &ctx, 0, 2, &mut skree).unwrap();
        assert_eq!(outcome.tail, AiTail::NoMove);
        assert_eq!(outcome.resting_anim_delay, 1);
    }

    #[test]
    fn all_non_boss_table_entries_are_implemented() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                let ai = game_data::enemy::enemy_ai(area, enemy_type).unwrap();
                let mut slot = EnemySlot::default();
                slot.enemy_type = enemy_type;
                slot.status = 2;
                slot.behavior = EnemyBehavior {
                    target_in_range: true,
                    ..EnemyBehavior::default()
                };
                slot.health = 60;
                let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
                let result = run_ai_test(area, &mut slot, &ctx, 0, 2, &mut skree);
                match ai {
                    EnemyAi::NullPointer => {
                        assert_eq!(result.unwrap_err(), EnemyRunError::NullPointer { area, enemy_type })
                    }
                    _ => assert!(
                        result.is_ok(),
                        "area {area} type {enemy_type} ai {ai:?} should be implemented"
                    ),
                }
            }
        }
    }

    #[test]
    fn remove_and_rts_stub_are_boundary_only() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 3;
        let outcome = call(1, &mut slot, &ctx, &mut skree).unwrap();
        // Norfair type 3 是 RemoveEnemy。
        assert_eq!(outcome.tail, AiTail::Skip);
        assert_eq!(slot.status, 0);
        let mut slot2 = EnemySlot::default();
        slot2.status = 2;
        slot2.enemy_type = 2;
        slot2.health = 9;
        let outcome = call(2, &mut slot2, &ctx, &mut skree).unwrap();
        assert_eq!(outcome.tail, AiTail::Skip);
        assert_eq!(slot2.status, 2);
        assert_eq!(slot2.health, 9);
    }

    #[test]
    fn boss_null_and_missing_are_distinct_errors() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.enemy_type = 11;
        assert_eq!(
            call(0, &mut slot, &ctx, &mut skree).unwrap_err(),
            EnemyRunError::NullPointer {
                area: 0,
                enemy_type: 11
            }
        );
        for (area, enemy_type) in [(2u8, 8u8), (2, 9), (2, 10), (4, 9), (4, 10)] {
            let mut slot = EnemySlot::default();
            slot.enemy_type = enemy_type;
            slot.status = 2;
            assert!(call(area, &mut slot, &ctx, &mut skree).is_ok());
        }
        slot.enemy_type = 48;
        assert_eq!(
            call(0, &mut slot, &ctx, &mut skree).unwrap_err(),
            EnemyRunError::InvalidType(48)
        );
    }

    #[test]
    fn sidehopper_writes_delays_and_flips_animation() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 0;
        slot.behavior = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.jump_displacement = 8;
        slot.reset_anim_index = 0;
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::decide(6, 8));
        assert_eq!(slot.reset_anim_index, 9);
        assert_eq!(slot.anim_index, 8);
        assert_eq!(slot.anim_delay, 0);
    }

    #[test]
    fn waver_uses_distinct_left_and_right_animations() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 2;
        slot.behavior = EnemyBehavior::default();
        slot.jump_displacement = 9;
        let _ = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(slot.reset_anim_index, 33);
        slot.behavior = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.jump_displacement = 9;
        let _ = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(slot.reset_anim_index, 30);
    }

    #[test]
    fn skree_spawns_four_projectiles_and_keeps_full_tail() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 4;
        slot.y = 100;
        slot.x = 120;
        slot.name_table_page = 1;
        slot.set_movement_instruction(17);
        slot.jump_displacement = 1;
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::full(2));
        assert_eq!(slot.status, 0);
        assert_eq!(slot.jump_displacement, 0);
        for projectile in &skree {
            assert_eq!(projectile.die_delay, 10);
            assert_eq!(projectile.y, 100);
            assert_eq!(projectile.x, 120);
            assert_eq!(projectile.name_table_page, 1);
        }
    }

    #[test]
    fn rio_sets_gravity_and_alignment() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 6;
        slot.y = 170;
        slot.speed_y = 0;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::full(3));
        assert_eq!(slot.accel_y, 0);
    }

    #[test]
    fn pipe_bug_chooses_horizontal_speed_after_falling() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 7;
        slot.speed_x = 0;
        slot.accel_y = 127;
        slot.speed_y = 0;
        slot.behavior = EnemyBehavior::default();
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(3));
        assert_eq!(slot.speed_x, 4);
        assert_eq!(slot.speed_y, 0);
        assert_eq!(slot.accel_y, 0);
    }

    #[test]
    fn ripper_i_and_ii_use_no_init_offset_and_delays() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 3;
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::decide(6, 8));
        slot.status = 2;
        slot.enemy_type = 2;
        let outcome = call(1, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::decide(3, 3));
    }

    #[test]
    fn crawler_gate_and_resting_anim_delay() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 5;
        slot.y = 100;
        slot.x = 100;
        // slot0, frame_count=0 -> gate 0: anim delay 3, no movement.
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(3));
        assert_eq!((slot.x, slot.y), (100, 100));
        // frame_count=2 -> gate 1; pre_ai=Resting area0 -> delay 8.
        let mut ctx2 = context(&layer, &mut rng);
        ctx2.frame_count = 2;
        slot.status = 1;
        let outcome = run_ai_test(0, &mut slot, &ctx2, 0, 1, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(8));
    }

    #[test]
    fn squeept_sets_jump_or_fall_animation_and_clamps_lava() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let mut ctx = context(&layer, &mut rng);
        ctx.area = 1;
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 11;
        slot.y = 240;
        slot.speed_y = 0;
        slot.accel_y = 64;
        let outcome = call(1, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(2));
        assert_eq!(slot.y, 232);
        assert!(slot.behavior.rest_requested);
    }
    #[test]
    fn ripper_i_does_not_flip_animation_on_residual_jump_displacement() {
        let _ = assets::ensure_ready();
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 3;
        slot.behavior = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.jump_displacement = 9;
        let outcome = call(0, &mut slot, &ctx, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::decide(6, 8));
        let expected = assets::enemy_active_anim(0)[(3 * 2) + 1];
        assert_eq!(slot.reset_anim_index, expected);
        assert_eq!(slot.anim_index, expected);
        assert_eq!(slot.anim_delay, 0);
        assert_ne!(slot.reset_anim_index, 9);
    }

    #[test]
    fn squeept_jumping_and_falling_animation_reset() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let mut ctx = context(&layer, &mut rng);
        ctx.area = 1;
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 11;
        slot.y = 100;
        slot.speed_y = -1;
        slot.accel_y = 1;
        slot.set_speed_subpixel_y(127);
        let outcome = run_ai_test(1, &mut slot, &ctx, 0, 2, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(2));
        assert_eq!(slot.reset_anim_index, 29);
        slot.status = 2;
        slot.y = 100;
        slot.speed_y = 0;
        slot.accel_y = 64;
        slot.set_speed_subpixel_y(0);
        let outcome = run_ai_test(1, &mut slot, &ctx, 0, 2, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(2));
        assert_eq!(slot.reset_anim_index, 32);
    }

    #[test]
    fn pre_ai_status_drives_early_tail_even_when_status_differs() {
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.enemy_type = 4;
        slot.status = 2;
        let outcome = run_ai_test(0, &mut slot, &ctx, 0, 1, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(8));
        let outcome = run_ai_test(0, &mut slot, &ctx, 0, 3, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move_no_anim());
        let mut slot2 = EnemySlot::default();
        slot2.enemy_type = 6;
        slot2.status = 2;
        let outcome = run_ai_test(0, &mut slot2, &ctx, 0, 3, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move_no_anim());
    }

    #[test]
    fn skree_landing_delay_and_crawler_lava_turn() {
        let _ = assets::ensure_ready();
        let layer = layout();
        let mut rng = super::super::RngState::new();
        let ctx = context(&layer, &mut rng);
        let mut skree = [SkreeProjectileSlot::default(); SKREE_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.enemy_type = 4;
        slot.status = 2;
        slot.set_movement_instruction(15);
        let outcome = run_ai_test(0, &mut slot, &ctx, 0, 2, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::full(2));
        assert_eq!(slot.jump_displacement, 58);
        let mut ctx2 = context(&layer, &mut rng);
        ctx2.frame_count = 2;
        let mut crawler = EnemySlot::default();
        crawler.enemy_type = 5;
        crawler.status = 2;
        crawler.y = 228;
        crawler.x = 100;
        crawler.movement_pattern = 1;
        crawler.behavior = EnemyBehavior::default();
        let outcome = run_ai_test(0, &mut crawler, &ctx2, 0, 2, &mut skree).unwrap();
        assert_eq!(outcome, AiOutcome::no_move(3));
        assert!(crawler.behavior.facing_left);
        assert_eq!(crawler.movement_pattern, 0);
    }
}
