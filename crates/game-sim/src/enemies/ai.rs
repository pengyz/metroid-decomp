//! 敌人 AI 分派。Task 2 落地公共边界语义（Remove / Rts95Cb / Boss / NullPointer）；
//! 各敌人行为模块由本模块统一分发。

use game_data::assets;
use game_data::enemy::{enemy_ai, EnemyAi};

use super::animation::{init_active_anim_index, init_resting_anim_index};
use super::movement::{
    apply_speed_to_position, apply_speed_to_position_parts, delta_x_from_acceleration,
    delta_y_from_acceleration, enemy_move_one_pixel_down, enemy_move_one_pixel_left,
    enemy_move_one_pixel_right, enemy_move_one_pixel_up, OnePixelOutcome,
};
use super::state::{
    EnemyBehavior, EnemyRunError, EnemySlot, SkreeProjectileSlot, SKREE_PROJECTILE_SLOT_COUNT,
};
use super::EnemyFrameContext;
use super::{boss, dragon, metroid, multiviola, polyp, rinka, swooper, BossCounters};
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

/// 区分 Boss 家族（S5 边界）与普通 AI。
#[must_use]
pub fn is_boss(ai: EnemyAi) -> bool {
    matches!(
        ai,
        EnemyAi::Kraid
            | EnemyAi::KraidLint
            | EnemyAi::KraidNail
            | EnemyAi::Ridley
            | EnemyAi::RidleyFireball
    )
}

fn hopping_anim(area: u8, ceiling: bool) -> u8 {
    match (area, ceiling) {
        (4, false) => 66,
        (4, true) => 72,
        (_, false) => 9,
        (_, true) => 15,
    }
}

pub(crate) fn flip_after_displacement(area: u8, slot: &mut EnemySlot, right_anim: u8, left_anim: u8) {
    let mut distance = slot.jump_displacement;
    let negative = if !slot.contact_response.is_bounce() {
        slot.contact_response.rests_on_upper_or_left()
    } else {
        distance & 128 != 0
    };
    if negative {
        distance = distance.wrapping_neg();
    }
    if distance < 8 {
        init_resting_anim_index(area, slot);
        return;
    }
    if distance >= 16 {
        return;
    }
    let index = if slot.behavior.facing() != 0 {
        left_anim
    } else {
        right_anim
    };
    if index != slot.reset_anim_index {
        slot.anim_index = index.wrapping_sub(1);
        slot.reset_anim_index = index;
        slot.anim_delay = 0;
    }
}

fn sidehopper_like(
    area: u8,
    slot: &mut EnemySlot,
    ceiling: bool,
) -> Result<AiOutcome, EnemyRunError> {
    let anim = hopping_anim(area, ceiling);
    if slot.status != 3 {
        flip_after_displacement(area, slot, anim, anim);
    }
    Ok(AiOutcome::decide(6, 8))
}

fn waver(area: u8, slot: &mut EnemySlot) -> Result<AiOutcome, EnemyRunError> {
    if slot.status != 3 {
        flip_after_displacement(area, slot, 33, 30);
    }
    Ok(AiOutcome::decide(6, 8))
}

fn rio(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>, pre_ai_status: u8) -> AiOutcome {
    match pre_ai_status {
        1 => return AiOutcome::no_move(8),
        3 => return AiOutcome::no_move_no_anim(),
        _ => {}
    }
    slot.accel_y = -128;
    if slot.speed_y >= 0 && slot.behavior.target_in_range {
        let distance = slot.y.wrapping_sub(ctx.player_y);
        let absolute = if distance & 128 != 0 {
            distance.wrapping_neg()
        } else {
            distance
        };
        if absolute < 16 {
            slot.accel_y = 0;
        }
    }
    AiOutcome::full(3)
}

fn skree(
    slot: &mut EnemySlot,
    skree_projectiles: &mut [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    pre_ai_status: u8,
) -> AiOutcome {
    match pre_ai_status {
        1 => return AiOutcome::no_move(8),
        3 => return AiOutcome::no_move_no_anim(),
        _ => {}
    }
    let instruction = slot.movement_instruction();
    if instruction >= 17 {
        let next = slot.jump_displacement.wrapping_sub(1);
        slot.jump_displacement = next;
        if next == 0 {
            slot.status = 0;
            let y = slot.y;
            let x = slot.x;
            let name_table_page = slot.name_table_page;
            super::skree::spawn_skree_burst(skree_projectiles, x, y, name_table_page);
        }
    } else if instruction >= 15 {
        slot.jump_displacement = 58;
    }
    AiOutcome::full(2)
}

fn crawler_move_index(
    index: usize,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> OnePixelOutcome {
    match index {
        0 | 5 => enemy_move_one_pixel_right(slot, ctx),
        1 | 4 => enemy_move_one_pixel_left(slot, ctx),
        2 | 3 => enemy_move_one_pixel_down(slot, ctx),
        _ => enemy_move_one_pixel_up(slot, ctx),
    }
}

fn crawler_reorient(area: u8, slot: &mut EnemySlot) -> Result<(), EnemyRunError> {
    let table =
        assets::crawler_anim_table(area).ok_or(EnemyRunError::AiMissing(EnemyAi::Crawler))?;
    let orientation = slot.movement_pattern & 3;
    let direction = u8::from(slot.behavior.facing_left);
    let index = ((usize::from(orientation) * 2) + usize::from(direction)) & 7;
    let value = *table
        .get(index)
        .ok_or(EnemyRunError::AiMissing(EnemyAi::Crawler))?;
    slot.reset_anim_index = value;
    slot.anim_index = value;
    slot.anim_delay = 0;
    Ok(())
}

fn crawler_outside_corner(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> Result<(), EnemyRunError> {
    let orientation = slot.movement_pattern & 3;
    let next_orientation = orientation.wrapping_add(1) & 3;
    let direction = u8::from(slot.behavior.facing_left);
    let index = ((usize::from(next_orientation) * 2) + usize::from(direction)) & 7;
    if crawler_move_index(index, slot, ctx).is_moved() {
        slot.movement_pattern = next_orientation;
        crawler_reorient(area, slot)?;
    }
    Ok(())
}

fn crawler(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    let slot_address = (slot_id as u8).wrapping_mul(16);
    let gate = ((slot_address >> 3)
        .wrapping_add((slot_address >> 2) & 1)
        .wrapping_add(ctx.frame_count)
        >> 1)
        & 3;
    if gate == 0 {
        return Ok(AiOutcome::no_move(3));
    }
    if pre_ai_status == 1 {
        if area == 0 || area == 2 {
            return Ok(AiOutcome::no_move(8));
        }
        return Ok(AiOutcome::no_move(pre_ai_status));
    }
    if pre_ai_status == 3 {
        return Ok(AiOutcome::no_move_no_anim());
    }
    if slot.status == 3 {
        return Ok(AiOutcome::no_move(3));
    }
    let orientation = slot.movement_pattern & 3;
    let direction = u8::from(slot.behavior.facing_left);
    let lava_y = if area == 1 || area == 4 { 235 } else { 228 };
    if orientation == 1 && slot.y == lava_y {
        slot.behavior.facing_left = !slot.behavior.facing_left;
        slot.movement_pattern = 3;
        crawler_outside_corner(area, slot, ctx)?;
        return Ok(AiOutcome::no_move(3));
    }
    let index = ((usize::from(orientation) * 2) + usize::from(direction)) & 7;
    let outcome = crawler_move_index(index, slot, ctx);
    if !outcome.is_moved() {
        if outcome == OnePixelOutcome::Wrapped {
            slot.behavior.facing_left = !slot.behavior.facing_left;
        } else {
            slot.movement_pattern = slot.movement_pattern.wrapping_sub(1) & 3;
            crawler_reorient(area, slot)?;
        }
    }
    crawler_outside_corner(area, slot, ctx)?;
    Ok(AiOutcome::no_move(3))
}

fn pipe_bug(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) -> AiOutcome {
    if slot.status == 2 && slot.speed_x == 0 {
        if slot.accel_y == 0 {
            if ctx.player_y.wrapping_sub(slot.y) < 64 {
                slot.accel_y = 127;
            }
        } else if slot.speed_y >= 0 {
            slot.speed_y = 0;
            slot.set_speed_subpixel_y(0);
            slot.accel_y = 0;
            let speed: i8 = if area == 0 { 4 } else { 8 };
            slot.speed_x = if slot.behavior.facing_left {
                -speed
            } else {
                speed
            };
        }
    }
    if slot.behavior.half_rate_skip || slot.status != 2 {
        return AiOutcome::no_move(3);
    }
    let dy = delta_y_from_acceleration(slot);
    let dx = delta_x_from_acceleration(slot);
    if !apply_speed_to_position(slot, dy, dx, ctx) {
        slot.status = 0;
        return AiOutcome::skip();
    }
    AiOutcome::no_move(3)
}

fn squeept(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    if pre_ai_status == 1 {
        if slot.status == 3 {
            return Ok(AiOutcome::no_move(2));
        }
        if slot.status == 2 {
            let index = usize::from(slot.movement_index);
            let speed = *assets::squeept_speed_y(area)
                .get(index)
                .ok_or(EnemyRunError::AiMissing(EnemyAi::Squeept))? as i8;
            slot.speed_y = speed;
            slot.accel_y = 64;
            slot.set_speed_subpixel_y(0);
        }
    }
    if slot.status == 3 {
        return Ok(AiOutcome::no_move(2));
    }
    if pre_ai_status == 1 {
        return Ok(AiOutcome::no_move(2));
    }
    if pre_ai_status == 3 {
        return Ok(AiOutcome::no_move_no_anim());
    }
    let dy = delta_y_from_acceleration(slot);
    slot.reset_anim_index = if dy < 0 { 29 } else { 32 };
    let (ok, mut ny, nx, name_table_page) = apply_speed_to_position_parts(slot, dy, 0, ctx);
    if !ok || 232 < ny {
        ny = 232;
        slot.behavior.rest_requested = true;
    }
    slot.y = ny;
    slot.x = nx;
    // `LoadEnemyPositionFromTemp 07:FA49`：`lda Temp0B_PositionHi; and #$01; sta EnsExtra.0.hi,x`。
    slot.name_table_page = name_table_page & 1;
    Ok(AiOutcome::no_move(2))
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
    if is_boss(ai) {
        return boss::run_boss_ai(
            area,
            enemies,
            slot_id,
            ai,
            ctx,
            boss_counters,
            pre_ai_status,
        );
    }
    let slot = &mut enemies[slot_id];
    match ai {
        EnemyAi::SidehopperFloor => sidehopper_like(area, slot, false),
        EnemyAi::SidehopperCeiling => sidehopper_like(area, slot, true),
        EnemyAi::Waver => waver(area, slot),
        EnemyAi::RipperI => {
            if slot.status != 3 {
                init_active_anim_index(area, slot, true);
            }
            Ok(AiOutcome::decide(6, 8))
        }
        EnemyAi::RipperII => {
            if slot.status != 3 {
                init_active_anim_index(area, slot, true);
            }
            Ok(AiOutcome::decide(3, 3))
        }
        EnemyAi::Skree => Ok(skree(slot, skree_projectiles, pre_ai_status)),
        EnemyAi::Crawler => crawler(area, slot, ctx, slot_id, pre_ai_status),
        EnemyAi::Rio => Ok(rio(slot, ctx, pre_ai_status)),
        EnemyAi::PipeBug => Ok(pipe_bug(area, slot, ctx)),
        EnemyAi::Squeept => squeept(area, slot, ctx, pre_ai_status),
        EnemyAi::Swooper00 => swooper::swooper_00(area, slot),
        EnemyAi::Swooper01 => swooper::swooper_01(area, slot, ctx, pre_ai_status),
        EnemyAi::Multiviola => multiviola::multiviola(area, slot),
        EnemyAi::Dragon => dragon::dragon(area, slot, ctx, enemy_projectiles, pending_sfx),
        EnemyAi::Polyp => polyp::polyp(area, slot, ctx, slot_id, enemy_projectiles),
        EnemyAi::Metroid => metroid::metroid(
            area,
            slot,
            ctx,
            slot_id,
            pre_ai_status,
            metroid_latch,
            metroid_on_samus,
            player,
        ),
        EnemyAi::Rinka => rinka::rinka(slot, ctx, pre_ai_status),
        EnemyAi::TourianSpecial => Ok(AiOutcome::no_move(1)),
        EnemyAi::Remove => {
            slot.status = 0;
            Ok(AiOutcome::skip())
        }
        EnemyAi::Rts95Cb => Ok(AiOutcome::skip()),
        EnemyAi::NullPointer => Err(EnemyRunError::NullPointer {
            area,
            enemy_type: slot.enemy_type,
        }),
        ai => Err(EnemyRunError::AiMissing(ai)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    tile: TileRef {
                        tile: 200,
                        palette: 0,
                    },
                    passable: true,
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(
        layout: &'a RoomLayout,
        rng: &'a mut super::super::RngState,
    ) -> EnemyFrameContext<'a> {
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
                    EnemyAi::NullPointer => assert_eq!(
                        result.unwrap_err(),
                        EnemyRunError::NullPointer { area, enemy_type }
                    ),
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
        for (area, enemy_type) in [
            (2u8, 8u8),
            (2, 9),
            (2, 10),
            (4, 9),
            (4, 10),
        ] {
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
