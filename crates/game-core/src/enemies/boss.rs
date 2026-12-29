//! Kraid / Ridley 家族 AI（阶段 2 S5 Task 4）。
//!
//! 旧 `kraid.asm` / `ridley.asm` 的语义实现：Boss 本体驻留槽 0，手部弹体
//! （Lint/Nail/Fireball）占用主敌槽 1..5。伤害、无敌、生成门与击杀结算沿用
//! 公共框架；本模块只负责 AI 行为（槽管理、发射节奏、弹体初始化/移动/自删）。

use game_data::assets;
#[cfg(test)]
use game_data::enemy::EnemyAi;

use super::ai::AiOutcome;
use super::animation::advance_enemy_animation;
use super::common::draw_enemy_state;
use super::framework::{flip_after_displacement, AiCall};
use super::movement::{apply_speed_to_position_parts, enemy_move, movement_delta_for_slot};
use super::state::{EnemyRunError, EnemySlot, ENEMY_SLOT_COUNT};
use super::BossCounters;
use super::EnemyFrameContext;

const PROJECTILE_TYPE: [u8; 5] = [9, 9, 9, 10, 10];
const PROJECTILE_OFFSET_Y: [i8; 5] = [-11, -3, 5, -10, -2];
const LINT_COUNTER_RESET: u8 = 128;
const NAIL_COUNTER_RESET: u8 = 96;
const FIREBALL_COUNTER_RESET: u8 = 96;
const RIDLEY_FIREBALL_MIN_DISTANCE: u8 = 32;

fn common_jump_0e(area: u8, slot: &mut EnemySlot, lookup_type: u8) {
    // `LoadTableAt977B` shifts the table byte left into carry and `ROR` puts
    // that carry into bit 7, so the axis is the original bit 7. The remaining
    // tables are indexed by the full type.
    let facing = assets::enemy_facing(area)
        .get(usize::from(lookup_type & 63))
        .copied()
        .unwrap_or(0);
    slot.behavior.vertical_facing_axis = facing & 128 != 0;
    let table_index = usize::from(lookup_type);
    slot.delay = assets::enemy_init_delay(area).get(table_index).copied().unwrap_or(0);
    slot.state_timer = assets::enemy_force_speed_delay(area)
        .get(table_index)
        .copied()
        .unwrap_or(0);
    let mut health = assets::enemy_health(area).get(table_index).copied().unwrap_or(0);
    if slot.special_attributes & 128 != 0 {
        health = health.wrapping_shl(1);
    }
    slot.health = health;
}

fn kraid_projectile_resting(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
) {
    let kraid_behavior = enemies[0].behavior;
    enemies[slot_id].behavior = kraid_behavior;
    enemies[slot_id].enemy_type = PROJECTILE_TYPE[slot_id - 1];
    let off_y = PROJECTILE_OFFSET_Y[slot_id - 1];
    let facing = usize::from(kraid_behavior.facing_left);
    let off_x = assets::kraid_projectile_offset_x()
        .get((slot_id - 1) * 2 + facing)
        .copied()
        .unwrap_or(0) as i8;
    let (ok, ny, nx, nhi) = {
        let kraid = &enemies[0];
        apply_speed_to_position_parts(kraid, off_y, off_x, ctx)
    };
    if !ok {
        return;
    }
    if enemies[slot_id].status == 0 {
        enemies[slot_id].status = 1;
    }
    enemies[slot_id].y = ny;
    enemies[slot_id].x = nx;
    enemies[slot_id].name_table_page = nhi & 1;
}

fn kraid_projectile_remove_and_resting(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
) {
    enemies[slot_id].status = 0;
    enemies[slot_id].special_attributes = 0;
    let old_type = enemies[slot_id].enemy_type;
    common_jump_0e(area, &mut enemies[slot_id], old_type);
    kraid_projectile_resting(area, enemies, slot_id, ctx);
}

fn kraid_update_projectile(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
) {
    if enemies[slot_id].status == 0 {
        kraid_projectile_remove_and_resting(area, enemies, slot_id, ctx);
        return;
    }
    let ty = enemies[slot_id].enemy_type;
    if ty != 9 && ty != 10 {
        return;
    }
    if !enemies[slot_id].behavior.visible {
        kraid_projectile_remove_and_resting(area, enemies, slot_id, ctx);
        return;
    }
    let d = enemies[slot_id].status.wrapping_sub(1);
    if d == 0 {
        kraid_projectile_resting(area, enemies, slot_id, ctx);
        return;
    }
    if d == 2 {
        kraid_projectile_remove_and_resting(area, enemies, slot_id, ctx);
        return;
    }
    if d != 3 {
        return;
    }
    if enemies[slot_id].prev_status != 1 {
        return;
    }
    kraid_projectile_resting(area, enemies, slot_id, ctx);
}

fn try_launch_kraid_projectile(
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    counter: &mut u8,
    reset_value: u8,
    expected_low: u8,
    slots: &[usize],
    ctx: &EnemyFrameContext<'_>,
) {
    let mut value = *counter;
    if value == 0 {
        value = reset_value;
        *counter = value;
    }
    if ctx.frame_count & 2 != 0 {
        return;
    }
    value = value.wrapping_sub(1);
    *counter = value;

    let shifted = value.wrapping_shl(1);
    if shifted & 128 != 0 || shifted & 15 != expected_low {
        return;
    }
    for &slot_id in slots {
        if enemies[slot_id].status == 1 {
            enemies[slot_id].delay = 8;
            return;
        }
    }
    *counter = value.wrapping_add(1);
}

fn kraid_ai(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    counters: &mut BossCounters,
    ctx: &EnemyFrameContext<'_>,
) -> AiOutcome {
    let status = enemies[0].status;
    if status <= 2 {
        for slot_id in (1..=5).rev() {
            kraid_update_projectile(area, enemies, slot_id, ctx);
        }
        try_launch_kraid_projectile(
            enemies,
            &mut counters.kraid_lint,
            LINT_COUNTER_RESET,
            10,
            &[1, 2, 3],
            ctx,
        );
        try_launch_kraid_projectile(enemies, &mut counters.kraid_nail, NAIL_COUNTER_RESET, 0, &[4, 5], ctx);
    } else if status == 3 || status == 5 {
        for slot_id in 1..=5 {
            enemies[slot_id].status = 0;
        }
    }
    AiOutcome::decide(10, 8)
}

fn kraid_projectile_bg_collide_or_apply_speed(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    let norfair = area == 1;
    let status_bit0 = slot.status & 1 != 0;
    if !norfair || status_bit0 {
        let row = usize::from(slot.y >> 3);
        let col = usize::from(slot.x >> 3);
        let solid = match ctx.layout.cell(col as u16, row as u16) {
            Some(cell) => cell.tile.tile < 160,
            None => true,
        };
        if solid {
            return false;
        }
    }
    let (ok, ny, nx, page) = apply_speed_to_position_parts(slot, slot.speed_y, slot.speed_x, ctx);
    if ok {
        slot.y = ny;
        slot.x = nx;
        slot.name_table_page = page & 1;
    }
    ok
}

fn kraid_lint_ai(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
) -> AiOutcome {
    {
        let slot = &mut enemies[slot_id];
        if !slot.behavior.visible || slot.status == 3 {
            slot.status = 0;
        } else if !slot.behavior.half_rate_skip && slot.status == 2 {
            let (dy, dx) = movement_delta_for_slot(area, slot);
            slot.speed_y = dy;
            slot.speed_x = dx;
            if !kraid_projectile_bg_collide_or_apply_speed(area, slot, ctx) {
                slot.status = 3;
            }
        }
    }
    AiOutcome::no_move(1)
}

fn try_launch_ridley_fireball(
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    counters: &mut BossCounters,
    ctx: &EnemyFrameContext<'_>,
) {
    let mut value = counters.ridley_fireball;
    if value == 0 {
        value = FIREBALL_COUNTER_RESET;
        counters.ridley_fireball = value;
    }
    if ctx.frame_count & 2 != 0 {
        return;
    }
    value = value.wrapping_sub(1);
    counters.ridley_fireball = value;

    let shifted = value.wrapping_shl(1);
    if shifted & 128 != 0 || shifted & 15 != 10 {
        return;
    }
    for slot_id in (1..=5).rev() {
        let available = {
            let target = &enemies[slot_id];
            target.status == 0 || !target.behavior.visible
        };
        if !available {
            continue;
        }
        let ridley_behavior = enemies[0].behavior;
        let facing_left = ridley_behavior.facing_left;
        let (ok, ny, nx, page) = apply_speed_to_position_parts(&enemies[0], -8, if facing_left { -8 } else { 8 }, ctx);
        if !ok {
            return;
        }
        let target = &mut enemies[slot_id];
        target.behavior = ridley_behavior;
        target.special_attributes = 0;
        target.enemy_type = 10;
        target.status = 1;
        target.y = ny;
        target.x = nx;
        target.name_table_page = page & 1;
        common_jump_0e(ctx.area, target, 10);
        return;
    }
    counters.kraid_lint = counters.kraid_lint.wrapping_add(1);
}

fn ridley_fireball_decide(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
) -> Result<(), EnemyRunError> {
    let slot = &mut enemies[slot_id];
    match pre_ai_status {
        1 => {
            advance_enemy_animation(area, slot, 2, slot_id as u8)?;
        }
        3 => {}
        _ => {
            advance_enemy_animation(area, slot, 2, slot_id as u8)?;
            if !enemy_move(area, slot, ctx)? {
                return Ok(());
            }
        }
    }
    if slot.status != 0 {
        let _ = draw_enemy_state(area, slot, ctx);
    }
    slot.is_hit = 0;
    slot.weapon_action = 0;
    Ok(())
}

fn ridley_fireball_ai(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    let before = enemies[slot_id].behavior.facing_left;
    ridley_fireball_decide(area, enemies, slot_id, ctx, pre_ai_status)?;
    let slot = &mut enemies[slot_id];
    if slot.behavior.facing_left != before {
        slot.status = 0;
        return Ok(AiOutcome::skip());
    }
    if slot.behavior.facing_left {
        return Ok(AiOutcome::skip());
    }
    let px = ctx.player_x;
    let ex = slot.x;
    if ex >= px && ex.wrapping_sub(px) >= RIDLEY_FIREBALL_MIN_DISTANCE {
        slot.status = 0;
    }
    Ok(AiOutcome::skip())
}

fn ridley_ai(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    counters: &mut BossCounters,
    ctx: &EnemyFrameContext<'_>,
) -> AiOutcome {
    let status = enemies[0].status;
    if status <= 2 {
        flip_after_displacement(area, &mut enemies[0], 4, 5);
        try_launch_ridley_fireball(enemies, counters, ctx);
    } else if status == 3 || status == 5 {
        for slot_id in 1..=5 {
            enemies[slot_id].status = 0;
        }
    }
    AiOutcome::decide(3, 3)
}

/// Boss 家族 AI 分派入口（仅测试保留；生产路径经 `registry` 直连各 boss handler）。
#[cfg(test)]
pub fn run_boss_ai(
    area: u8,
    enemies: &mut [EnemySlot; ENEMY_SLOT_COUNT],
    slot_id: usize,
    ai: EnemyAi,
    ctx: &EnemyFrameContext<'_>,
    counters: &mut BossCounters,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    match ai {
        EnemyAi::Kraid => Ok(kraid_ai(area, enemies, counters, ctx)),
        EnemyAi::Ridley => Ok(ridley_ai(area, enemies, counters, ctx)),
        EnemyAi::KraidLint | EnemyAi::KraidNail => Ok(kraid_lint_ai(area, enemies, slot_id, ctx)),
        EnemyAi::RidleyFireball => ridley_fireball_ai(area, enemies, slot_id, ctx, pre_ai_status),
        _ => Err(EnemyRunError::AiMissing(ai)),
    }
}

pub(super) fn ai_kraid(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    Ok(kraid_ai(call.area, call.enemies, call.boss_counters, call.ctx))
}

pub(super) fn ai_ridley(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    Ok(ridley_ai(call.area, call.enemies, call.boss_counters, call.ctx))
}

pub(super) fn ai_kraid_lint(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    Ok(kraid_lint_ai(call.area, call.enemies, call.slot_id, call.ctx))
}

pub(super) fn ai_ridley_fireball(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    ridley_fireball_ai(call.area, call.enemies, call.slot_id, call.ctx, call.pre_ai_status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::{EnemyBehavior, RngState};
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn room_layout(tile: u16) -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef { tile, palette: 0 },
                    passable: true,
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(layout: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 2,
            room: 0,
            player_x: 200,
            player_y: 100,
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

    fn slot(enemy_type: u8, status: u8, y: u8, x: u8) -> EnemySlot {
        EnemySlot {
            enemy_type,
            status,
            y,
            x,
            behavior: EnemyBehavior {
                visible: true,
                ..EnemyBehavior::default()
            },
            ..EnemySlot::default()
        }
    }

    #[test]
    fn kraid_launches_lint_on_shifted_counter_and_offset() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(8, 2, 100, 100);
        let mut counters = BossCounters {
            kraid_lint: 6,
            ..BossCounters::default()
        };
        let outcome = run_boss_ai(2, &mut enemies, 0, EnemyAi::Kraid, &ctx, &mut counters, 2).expect("kraid ai");
        assert_eq!(outcome, AiOutcome::decide(10, 8));
        assert_eq!(counters.kraid_lint, 5);
        assert_eq!(enemies[1].status, 1);
        assert_eq!(enemies[1].enemy_type, 9);
        assert_eq!(enemies[1].delay, 8);
        assert_ne!(enemies[1].x, 100);
    }

    #[test]
    fn kraid_counter_frame_gate_does_not_touch_counter() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let mut ctx = context(&room, &mut rng);
        ctx.frame_count = 2;
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(8, 2, 100, 100);
        let mut counters = BossCounters {
            kraid_lint: 6,
            ..BossCounters::default()
        };
        let _ = run_boss_ai(2, &mut enemies, 0, EnemyAi::Kraid, &ctx, &mut counters, 2).expect("kraid ai");
        assert_eq!(counters.kraid_lint, 6);
    }

    #[test]
    fn kraid_full_lint_slots_restore_counter() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(8, 2, 100, 100);
        for id in 1..=3 {
            enemies[id] = slot(9, 2, 80, 60 + id as u8);
        }
        let mut counters = BossCounters {
            kraid_lint: 6,
            ..BossCounters::default()
        };
        let _ = run_boss_ai(2, &mut enemies, 0, EnemyAi::Kraid, &ctx, &mut counters, 2).expect("kraid ai");
        assert_eq!(counters.kraid_lint, 6);
    }

    #[test]
    fn kraid_explode_clears_hand_slots_but_other_status_does_not() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(8, 3, 100, 100);
        for id in 1..=5 {
            enemies[id] = slot(9, 2, 80, 80);
        }
        let mut counters = BossCounters::default();
        let _ = run_boss_ai(2, &mut enemies, 0, EnemyAi::Kraid, &ctx, &mut counters, 3).expect("kraid ai");
        for id in 1..=5 {
            assert_eq!(enemies[id].status, 0);
        }
        enemies[0].status = 4;
        for id in 1..=5 {
            enemies[id].status = 2;
        }
        let _ = run_boss_ai(2, &mut enemies, 0, EnemyAi::Kraid, &ctx, &mut counters, 4).expect("kraid ai");
        for id in 1..=5 {
            assert_eq!(enemies[id].status, 2);
        }
    }

    #[test]
    fn kraid_lint_moves_from_movement_string_and_walls_explode_it() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[1] = slot(9, 2, 100, 100);
        enemies[1].movement_index = 14;
        let mut counters = BossCounters::default();
        let _ = run_boss_ai(2, &mut enemies, 1, EnemyAi::KraidLint, &ctx, &mut counters, 2).expect("lint ai");
        assert_eq!(enemies[1].status, 2);
        assert_eq!(enemies[1].x, 104);

        let solid = room_layout(0);
        let ctx = context(&solid, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[1] = slot(9, 2, 100, 100);
        enemies[1].movement_index = 14;
        let _ = run_boss_ai(2, &mut enemies, 1, EnemyAi::KraidLint, &ctx, &mut counters, 2).expect("lint ai");
        assert_eq!(enemies[1].status, 3);
        assert_eq!(enemies[1].x, 100);
    }

    #[test]
    fn kraid_lint_half_rate_skips_and_invisible_clears() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut counters = BossCounters::default();
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[1] = slot(9, 2, 100, 100);
        enemies[1].movement_index = 14;
        enemies[1].behavior.half_rate_skip = true;
        let _ = run_boss_ai(2, &mut enemies, 1, EnemyAi::KraidLint, &ctx, &mut counters, 2).expect("lint ai");
        assert_eq!(enemies[1].x, 100);
        assert_eq!(enemies[1].status, 2);
        enemies[1].behavior.visible = false;
        let _ = run_boss_ai(2, &mut enemies, 1, EnemyAi::KraidLint, &ctx, &mut counters, 2).expect("lint ai");
        assert_eq!(enemies[1].status, 0);
    }

    #[test]
    fn ridley_launches_fireball_with_facing_offset_and_counter_quirk() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let mut ctx = context(&room, &mut rng);
        ctx.area = 4;
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(9, 2, 100, 100);
        let mut counters = BossCounters {
            ridley_fireball: 6,
            ..BossCounters::default()
        };
        let _ = run_boss_ai(4, &mut enemies, 0, EnemyAi::Ridley, &ctx, &mut counters, 2).expect("ridley ai");
        assert_eq!(counters.ridley_fireball, 5);
        assert_eq!(enemies[5].status, 1);
        assert_eq!(enemies[5].enemy_type, 10);
        assert_eq!(enemies[5].y, 92);
        assert_eq!(enemies[5].x, 108);

        enemies[0].behavior.facing_left = true;
        enemies[5] = EnemySlot::default();
        counters.ridley_fireball = 6;
        let _ = run_boss_ai(4, &mut enemies, 0, EnemyAi::Ridley, &ctx, &mut counters, 2).expect("ridley ai");
        assert_eq!(enemies[5].x, 92);
        assert_eq!(enemies[5].y, 92);

        for id in 1..=5 {
            enemies[id] = slot(10, 2, 80, 80);
        }
        counters.ridley_fireball = 6;
        counters.kraid_lint = 0;
        let _ = run_boss_ai(4, &mut enemies, 0, EnemyAi::Ridley, &ctx, &mut counters, 2).expect("ridley ai");
        assert_eq!(counters.kraid_lint, 1);
        assert_eq!(counters.ridley_fireball, 5);
    }

    #[test]
    fn ridley_fireball_self_removes_only_to_right_of_player_beyond_32() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let mut ctx = context(&room, &mut rng);
        ctx.area = 4;
        ctx.player_x = 100;
        let mut counters = BossCounters::default();
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[1] = slot(10, 2, 50, 132);
        let _ = run_boss_ai(4, &mut enemies, 1, EnemyAi::RidleyFireball, &ctx, &mut counters, 3).expect("fireball ai");
        assert_eq!(enemies[1].status, 0);

        enemies[1] = slot(10, 2, 50, 131);
        let _ = run_boss_ai(4, &mut enemies, 1, EnemyAi::RidleyFireball, &ctx, &mut counters, 3).expect("fireball ai");
        assert_eq!(enemies[1].status, 2);

        enemies[1] = slot(10, 2, 50, 99);
        let _ = run_boss_ai(4, &mut enemies, 1, EnemyAi::RidleyFireball, &ctx, &mut counters, 3).expect("fireball ai");
        assert_eq!(enemies[1].status, 2);

        enemies[1] = slot(10, 2, 50, 180);
        enemies[1].behavior.facing_left = true;
        let _ = run_boss_ai(4, &mut enemies, 1, EnemyAi::RidleyFireball, &ctx, &mut counters, 3).expect("fireball ai");
        assert_eq!(enemies[1].status, 2);
    }

    #[test]
    fn ridley_fireball_uses_vertical_facing_axis_bit7() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let mut ctx = context(&room, &mut rng);
        ctx.area = 4;
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(9, 2, 100, 100);
        let mut counters = BossCounters {
            ridley_fireball: 6,
            ..BossCounters::default()
        };
        run_boss_ai(4, &mut enemies, 0, EnemyAi::Ridley, &ctx, &mut counters, 2).expect("ridley ai");
        let expected = assets::enemy_facing(4)[10] & 128 != 0;
        assert_eq!(enemies[5].behavior.vertical_facing_axis, expected);
    }

    #[test]
    fn kraid_lint_apply_speed_failure_does_not_commit_partial_position() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[1] = slot(9, 2, 238, 252);
        enemies[1].speed_y = 8;
        enemies[1].speed_x = 8;
        assert!(!kraid_projectile_bg_collide_or_apply_speed(2, &mut enemies[1], &ctx));
        assert_eq!(enemies[1].y, 238);
        assert_eq!(enemies[1].x, 252);
        assert_eq!(enemies[1].name_table_page, 0);
    }

    #[test]
    fn boss_counters_store_reset_value_even_on_frame_gate() {
        let room = room_layout(200);
        let mut rng = RngState::new();
        let mut ctx = context(&room, &mut rng);
        ctx.frame_count = 2;
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(9, 2, 100, 100);
        let mut counters = BossCounters::default();
        run_boss_ai(4, &mut enemies, 0, EnemyAi::Ridley, &ctx, &mut counters, 2).expect("ridley ai");
        assert_eq!(counters.ridley_fireball, 96);
    }

    #[test]
    fn ridley_and_kraid_are_implemented_ai_not_unsupported() {
        assert!(matches!(game_data::enemy::EnemyAi::Kraid, EnemyAi::Kraid));
        let room = room_layout(200);
        let mut rng = RngState::new();
        let ctx = context(&room, &mut rng);
        let mut enemies = [EnemySlot::default(); ENEMY_SLOT_COUNT];
        enemies[0] = slot(8, 2, 100, 100);
        let mut counters = BossCounters::default();
        assert!(run_boss_ai(2, &mut enemies, 0, EnemyAi::Kraid, &ctx, &mut counters, 2).is_ok());
    }
}
