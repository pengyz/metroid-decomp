//! Task 5 普通 AI 家族 B：Swooper/Geruta/Holtz、Multiviola、Dragon、Polyp、
//! Metroid、Rinka 与 Tourian 特例。

use game_data::assets;

use super::ai::AiOutcome;
use super::animation::init_active_anim_index;
use super::movement::apply_speed_to_position_parts;
use super::projectile::spawn_en_projectile_from_shooter;
use super::state::{EnemyBehavior, EnemyRunError, EnemySlot, ENEMY_PROJECTILE_SLOT_COUNT};
use super::EnemyFrameContext;
use crate::player::Player;

const STATUS_RESTING: u8 = 1;
const STATUS_ACTIVE: u8 = 2;
const STATUS_EXPLODE: u8 = 3;
const STATUS_FROZEN: u8 = 4;
const STATUS_HURT: u8 = 6;

const METROID_REPEL_SPEED: [i8; 2] = [-8, 8];
const METROID_ACCEL: [i8; 4] = [48, -48, 96, -96];
const METROID_MAX_SPEED: [u8; 2] = [2, 4];
const METROID_ANIM_BEAT: u8 = 15;

fn init_anim_index(slot: &mut EnemySlot, index: u8) {
    slot.reset_anim_index = index;
    slot.anim_index = index;
    slot.anim_delay = 0;
}

fn swooper_change_type(area: u8, slot: &mut EnemySlot, new_type: u8) {
    slot.enemy_type = new_type;
    let saved_health = slot.health;
    // CommonJump_0E: the behavior flag byte is shifted left (original bit7 into carry),
    // L977B[new_type] << 1 is loaded (carry = its bit7), then the byte is rotated right.
    // Net effect: bit7 <- L977B bit7, bits6..0 unchanged.
    let facing = assets::enemy_facing(area)[usize::from(new_type)];
    slot.behavior.vertical_facing_axis = facing & 128 != 0;
    let index = usize::from(new_type);
    slot.delay = assets::enemy_init_delay(area)[index];
    slot.state_timer = assets::enemy_force_speed_delay(area)[index];
    let mut health = assets::enemy_health(area)[index];
    if slot.special_attributes & 128 != 0 {
        health = health.wrapping_shl(1);
    }
    slot.health = health;
    slot.health = saved_health;
}

fn update_swooper_anim(area: u8, slot: &mut EnemySlot) {
    if slot.status != STATUS_ACTIVE {
        return;
    }
    let (idle, swooping) = if area == 1 { (34, 37) } else { (29, 32) };
    slot.reset_anim_index = if slot.speed_y < 0 { idle } else { swooping };
}

pub(super) fn swooper_00(area: u8, slot: &mut EnemySlot) -> Result<AiOutcome, EnemyRunError> {
    if slot.status == STATUS_RESTING && slot.behavior.target_in_range {
        swooper_change_type(area, slot, 1);
    }
    update_swooper_anim(area, slot);
    Ok(AiOutcome::decide(3, 8))
}

pub(super) fn swooper_01(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    if pre_ai_status == STATUS_RESTING {
        return Ok(AiOutcome::no_move(8));
    }
    if pre_ai_status == STATUS_EXPLODE {
        return Ok(AiOutcome::no_move_no_anim());
    }
    if slot.status == STATUS_RESTING {
        swooper_change_type(area, slot, 0);
        return Ok(AiOutcome::no_move(8));
    }
    slot.accel_y = -128;
    if slot.speed_y >= 0 && slot.behavior.target_in_range {
        let dy = slot.y.wrapping_sub(ctx.player_y);
        let abs_dy = if dy & 128 != 0 { dy.wrapping_neg() } else { dy };
        if abs_dy < 16 {
            slot.accel_y = 0;
        }
    }
    update_swooper_anim(area, slot);
    Ok(AiOutcome::full(3))
}

pub(super) fn multiviola(area: u8, slot: &mut EnemySlot) -> Result<AiOutcome, EnemyRunError> {
    if slot.status == STATUS_ACTIVE {
        init_active_anim_index(area, slot, true);
    }
    Ok(AiOutcome::decide(2, 2))
}

pub(super) fn dragon(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    enemy_projectiles: &mut [EnemySlot; ENEMY_PROJECTILE_SLOT_COUNT],
) -> Result<AiOutcome, EnemyRunError> {
    let status = slot.status;
    if status == STATUS_RESTING {
        slot.y = 232;
    }
    let active = status == STATUS_ACTIVE;
    if !active {
        if status != STATUS_EXPLODE {
            init_active_anim_index(area, slot, true);
        }
        return Ok(AiOutcome::decide(1, 1));
    }
    if slot.movement_instruction() == 0 || slot.jump_displacement != 0 {
        if status != STATUS_EXPLODE {
            init_active_anim_index(area, slot, true);
        }
        return Ok(AiOutcome::decide(1, 1));
    }
    let phase = ctx.frame_count & 31;
    if phase == 0 {
        if ctx.rng.random_number_1 & 3 == 0 {
            return Ok(AiOutcome::decide(1, 1));
        }
        let _ = spawn_en_projectile_from_shooter(
            slot,
            enemy_projectiles,
            STATUS_ACTIVE,
            0,
            3,
            [67, 71],
            ctx,
        );
        let facing = usize::from(u8::from(slot.behavior.facing_left));
        init_anim_index(slot, [67, 71][facing]);
        return Ok(AiOutcome::decide(1, 1));
    }
    if phase >= 15 {
        let facing = usize::from(u8::from(slot.behavior.facing_left));
        init_anim_index(slot, [69, 73][facing]);
    }
    Ok(AiOutcome::decide(1, 1))
}

pub(super) fn polyp(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    enemy_projectiles: &mut [EnemySlot; ENEMY_PROJECTILE_SLOT_COUNT],
) -> Result<AiOutcome, EnemyRunError> {
    slot.radius_x = 0;
    slot.radius_y = 0;
    slot.behavior = EnemyBehavior {
        target_in_range: true,
        ..EnemyBehavior::default()
    };
    let sum = (slot_id as u16) + u16::from(ctx.frame_count);
    let carry = u8::from(sum > 255);
    let phase = if area == 1 {
        let slot_shifted = (slot_id as u8).wrapping_shl(6);
        (sum as u8).wrapping_add(slot_shifted).wrapping_add(carry) & 71
    } else {
        (sum as u8) & 7
    };
    if phase != 0 {
        return Ok(AiOutcome::skip());
    }
    let rng = ctx.rng.random_number_1;
    slot.behavior = EnemyBehavior {
        target_in_range: true,
        facing_left: rng & 1 != 0,
        ..EnemyBehavior::default()
    };
    let movement = (rng >> 1) & 3;
    if movement == 0 {
        return Ok(AiOutcome::skip());
    }
    let _ = spawn_en_projectile_from_shooter(slot, enemy_projectiles, 3, movement, 2, [0, 0], ctx);
    Ok(AiOutcome::skip())
}

fn clamp_axis(speed: i8, sub: u8, max: u8) -> (i8, u8) {
    let magnitude_low = if speed < 0 {
        0u8.wrapping_sub(speed as u8)
            .wrapping_sub(u8::from(sub != 0))
    } else {
        speed as u8
    };
    if magnitude_low >= max {
        (
            if speed < 0 {
                max.wrapping_neg() as i8
            } else {
                max as i8
            },
            0,
        )
    } else {
        (speed, sub)
    }
}

fn metroid_accel(kind: u8, sign_bit: bool) -> i8 {
    let index = usize::from(((kind << 1) | u8::from(sign_bit)) & 3);
    METROID_ACCEL[index]
}

fn metroid_repel_speed(accel: i8) -> i8 {
    METROID_REPEL_SPEED[((accel as u8 >> 7) & 1) as usize]
}

#[allow(clippy::too_many_arguments)]
pub(super) fn metroid(
    _area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    pre_ai_status: u8,
    metroid_latch: &mut [u8; super::ENEMY_SLOT_COUNT],
    metroid_on_samus: &mut bool,
    player: &mut Player,
) -> Result<AiOutcome, EnemyRunError> {
    if ctx.end_timer_high_byte.wrapping_add(1) != 0 {
        slot.status = 0;
    }
    if slot.behavior.half_rate_skip || slot.status == STATUS_EXPLODE {
        return Ok(AiOutcome::decide(METROID_ANIM_BEAT, METROID_ANIM_BEAT));
    }
    let mut latch = metroid_latch[slot_id];
    if latch == 0 {
        let kind = slot.movement_index & 1;
        let max = METROID_MAX_SPEED[usize::from(kind)];
        let (speed_y, sub_y) = clamp_axis(slot.speed_y, slot.speed_subpixel_y(), max);
        slot.speed_y = speed_y;
        slot.set_speed_subpixel_y(sub_y);
        let (speed_x, sub_x) = clamp_axis(slot.speed_x, slot.speed_subpixel_x, max);
        slot.speed_x = speed_x;
        slot.speed_subpixel_x = sub_x;

        slot.accel_x = metroid_accel(kind, slot.behavior.facing_left);
        slot.accel_y = metroid_accel(kind, slot.behavior.facing_up);
        if slot.status == STATUS_FROZEN {
            if slot.health.wrapping_add(1) == 0 {
                slot.health = 5;
            }
        } else {
            slot.health = 255;
        }
    }
    if pre_ai_status == STATUS_HURT && slot.status != STATUS_HURT {
        slot.status = STATUS_FROZEN;
    }
    if slot.is_hit & 32 != 0 {
        // A hit only releases the latch when it is the 5th valid bomb hit
        // (or when no latch was present in the first place). Non-bomb
        // weapons and frames with FrameCount.bit1 set skip straight to the
        // latch update path and must not clear latch/isHit/velocity.
        let mut release = latch == 0;
        if latch != 0 {
            let weapon = slot.weapon_action;
            if (weapon == 7 || weapon == 10) && ctx.frame_count & 2 == 0 {
                latch = latch.wrapping_add(16);
                metroid_latch[slot_id] = latch;
                if latch & 112 == 80 {
                    slot.prev_status = STATUS_ACTIVE | slot.special_attributes;
                    slot.status = STATUS_HURT;
                    slot.special_attributes = 32;
                    slot.state_timer = 1;
                    release = true;
                }
            }
        }
        if release {
            slot.is_hit = 0;
            metroid_latch[slot_id] = 0;
            latch = 0;
            slot.set_speed_subpixel_y(0);
            slot.speed_subpixel_x = 0;
            slot.speed_y = metroid_repel_speed(slot.accel_y);
            slot.speed_x = metroid_repel_speed(slot.accel_x);
        }
    }
    if latch == 0 && slot.is_hit & 4 != 0 {
        latch = (slot.speed_x as u8 & 128) | 1;
        slot.speed_y = 0;
        slot.speed_x = 0;
        slot.speed_subpixel_x = 0;
        slot.set_speed_subpixel_y(0);
        slot.accel_x = 0;
        slot.accel_y = 0;
        metroid_latch[slot_id] = latch;
    } else if latch == 0 {
        metroid_latch[slot_id] = 0;
    }
    if latch != 0 {
        let counter = latch & 15;
        if counter != 12 {
            latch = latch.wrapping_add(1);
            metroid_latch[slot_id] = latch;
        }
        let table = assets::metroid_latch_offset_y();
        let offset_index = (counter.saturating_sub(1) as usize) & 15;
        let offset_y = table.get(offset_index).copied().unwrap_or(0) as i8;
        let mut offset_x = 12u8.wrapping_sub(counter);
        if latch & 128 == 0 {
            offset_x = 0u8.wrapping_sub(offset_x);
        }
        let mut samus_position = EnemySlot::default();
        samus_position.y = ctx.player_y;
        samus_position.x = ctx.player_x;
        samus_position.name_table_page = ctx.player_name_table_page;
        let (_, new_y, new_x, new_name_table_page) =
            apply_speed_to_position_parts(&samus_position, offset_y, offset_x as i8, ctx);
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
    }
    if slot.status == STATUS_EXPLODE {
        metroid_latch[slot_id] = 0;
    }
    let mut all_latch = 0u8;
    for latch_value in metroid_latch.iter() {
        all_latch |= *latch_value;
    }
    let drain = all_latch & 12 == 12 && player.health.energy != 0;
    // SubtractHealth refuses damage while the escape timer runs
    // (EndTimer+1 != 0xFF); the MotherBrainStatus guard is not modeled
    // until S5 and is tracked as an explicit gap.
    if drain && ctx.end_timer_high_byte == 255 {
        let _ = player.apply_direct_health_change_bcd(4);
    }
    *metroid_on_samus = drain;
    Ok(AiOutcome::decide(METROID_ANIM_BEAT, METROID_ANIM_BEAT))
}

pub(super) fn rinka(
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    let init_frame = slot.status == STATUS_ACTIVE && pre_ai_status == STATUS_RESTING;
    if init_frame {
        slot.accel_x = 0;
        slot.accel_y = 0;
        slot.subpixel_y = 0;
        slot.subpixel_x = 0;
        let mut dist_x = ctx.player_x.wrapping_sub(slot.x);
        if slot.behavior.facing_left {
            dist_x = 0u8.wrapping_sub(dist_x);
        }
        let mut dist_y = ctx.player_y.wrapping_sub(slot.y);
        if slot.behavior.facing_up {
            dist_y = 0u8.wrapping_sub(dist_y);
        }
        while dist_y | dist_x >= 32 {
            dist_y >>= 1;
            dist_x >>= 1;
        }
        let mut speed_y = (dist_y >> 4) as i8;
        let mut sub_y = dist_y << 4;
        let mut speed_x = (dist_x >> 4) as i8;
        let mut sub_x = dist_x << 4;
        if slot.behavior.facing_left {
            // 6502: lda #0 / sbc subpixel / sta / lda #0 / sbc speed.
            // The low-byte borrow propagates into the speed byte.
            let borrow = sub_x != 0;
            sub_x = 0u8.wrapping_sub(sub_x);
            speed_x = 0i8.wrapping_sub(speed_x);
            if borrow {
                speed_x = speed_x.wrapping_sub(1);
            }
        }
        if slot.behavior.facing_up {
            let borrow = sub_y != 0;
            sub_y = 0u8.wrapping_sub(sub_y);
            speed_y = 0i8.wrapping_sub(speed_y);
            if borrow {
                speed_y = speed_y.wrapping_sub(1);
            }
        }
        slot.speed_y = speed_y;
        slot.set_speed_subpixel_y(sub_y);
        slot.speed_x = speed_x;
        slot.speed_subpixel_x = sub_x;
    }
    if !slot.behavior.half_rate_skip {
        let (new_sub_y, carry_y) = slot.subpixel_y.overflowing_add(slot.speed_subpixel_y());
        slot.subpixel_y = new_sub_y;
        let delta_y = slot.speed_y.wrapping_add(carry_y as i8);
        let (new_sub_x, carry_x) = slot.subpixel_x.overflowing_add(slot.speed_subpixel_x);
        slot.subpixel_x = new_sub_x;
        let delta_x = slot.speed_x.wrapping_add(carry_x as i8);
        let (ok, new_y, new_x, new_name_table_page) =
            apply_speed_to_position_parts(slot, delta_y, delta_x, ctx);
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
        if !ok {
            slot.status = 0;
        }
    }
    Ok(AiOutcome::no_move(8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::RngState;
    use crate::enemies::EnemyFrameContext;
    use crate::player::Player;
    use game_domain::{RoomLayout, ScrollDirection};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: Vec::new(),
            palette: 0,
        }
    }

    fn context<'a>(
        area: u8,
        layout: &'a RoomLayout,
        rng: &'a mut RngState,
    ) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area,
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
        }
    }

    #[test]
    fn swooper_00_changes_type_only_when_resting_and_tough_and_keeps_health() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(1, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_RESTING;
        slot.enemy_type = 0;
        slot.behavior = EnemyBehavior {
            vertical_facing_axis: true,
            target_in_range: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.health = 3;
        slot.special_attributes = 128;
        let outcome = swooper_00(1, &mut slot).unwrap();
        assert_eq!(slot.enemy_type, 1);
        assert_eq!(slot.health, 3);
        assert_eq!(slot.delay, assets::enemy_init_delay(1)[1]);
        assert_eq!(slot.state_timer, assets::enemy_force_speed_delay(1)[1]);
        // Rotate flags left, load L977B[new_type] << 1 (carry = L977B bit7), rotate right:
        // the vertical facing axis comes from the facing table (Norfair type 1 = 0x4C -> 0),
        // the lower seven semantic flags are preserved.
        assert_eq!(
            slot.behavior,
            EnemyBehavior {
                target_in_range: true,
                facing_left: true,
                ..EnemyBehavior::default()
            }
        );
        assert_eq!(outcome.tail, AiOutcome::decide(3, 8).tail);
        assert_eq!(outcome.active_anim_delay, 3);
        assert_eq!(outcome.resting_anim_delay, 8);
        let _ = ctx;
    }

    #[test]
    fn swooper_01_pre_ai_retreats_and_stops_gravity_near_player() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(4, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.speed_y = 0;
        slot.y = 100;
        let outcome = swooper_01(4, &mut slot, &ctx, STATUS_RESTING).unwrap();
        assert_eq!(outcome.tail, super::super::ai::AiTail::NoMove);
        assert_eq!(outcome.resting_anim_delay, 8);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.speed_y = 0;
        slot.y = 170;
        let outcome = swooper_01(4, &mut slot, &ctx, STATUS_ACTIVE).unwrap();
        assert_eq!(slot.accel_y, 0);
        assert_eq!(slot.reset_anim_index, 32);
        assert_eq!(outcome.tail, super::super::ai::AiTail::Full);
        assert_eq!(outcome.active_anim_delay, 3);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.speed_y = 0;
        slot.y = 120;
        let _ = swooper_01(4, &mut slot, &ctx, STATUS_ACTIVE).unwrap();
        assert_eq!(slot.accel_y, -128);
        assert_eq!(slot.reset_anim_index, 32);
    }

    #[test]
    fn swooper_01_resting_reverts_to_type_zero_and_uses_no_move() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(1, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_RESTING;
        slot.enemy_type = 1;
        slot.health = 1;
        let outcome = swooper_01(1, &mut slot, &ctx, STATUS_ACTIVE).unwrap();
        assert_eq!(slot.enemy_type, 0);
        assert_eq!(slot.health, 1);
        assert_eq!(outcome.tail, super::super::ai::AiTail::NoMove);
        assert_eq!(outcome.resting_anim_delay, 8);
    }

    #[test]
    fn multiviola_refreshes_active_animation_without_init_offset() {
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.enemy_type = 4;
        slot.behavior = EnemyBehavior::default();
        slot.reset_anim_index = 0;
        let outcome = multiviola(1, &mut slot).unwrap();
        let expected = assets::enemy_active_anim(1)[usize::from(slot.enemy_type) * 2];
        assert_eq!(slot.reset_anim_index, expected);
        assert_eq!(outcome.tail, super::super::ai::AiTail::Decide);
        assert_eq!(outcome.active_anim_delay, 2);
        assert_eq!(outcome.resting_anim_delay, 2);
    }

    #[test]
    fn dragon_shoots_on_phase_zero_but_not_on_misfire() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(1, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.set_movement_instruction(1);
        slot.jump_displacement = 0;
        slot.x = 100;
        slot.y = 100;
        let mut projectiles = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        ctx.rng.random_number_1 = 0;
        let outcome = dragon(1, &mut slot, &ctx, &mut projectiles).unwrap();
        assert_eq!(projectiles[0].status, 0);
        assert_eq!(slot.reset_anim_index, 0);
        assert_eq!(outcome.tail, super::super::ai::AiTail::Decide);
        assert_eq!(outcome.active_anim_delay, 1);
        let mut rng2 = RngState::new();
        let mut ctx2 = context(1, &layer, &mut rng2);
        ctx2.rng.random_number_1 = 1;
        let mut slot2 = EnemySlot::default();
        slot2.status = STATUS_ACTIVE;
        slot2.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot2.set_movement_instruction(1);
        slot2.x = 100;
        slot2.y = 100;
        let mut projectiles2 = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let _ = dragon(1, &mut slot2, &ctx2, &mut projectiles2).unwrap();
        assert_eq!(projectiles2[0].status, STATUS_ACTIVE);
        assert_eq!(slot2.reset_anim_index, 67);
    }

    #[test]
    fn dragon_phase_prepares_and_resting_sinks() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(1, &layer, &mut rng);
        ctx.frame_count = 16;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.set_movement_instruction(1);
        slot.jump_displacement = 0;
        let mut projectiles = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let _ = dragon(1, &mut slot, &ctx, &mut projectiles).unwrap();
        assert_eq!(slot.reset_anim_index, 73);
        let mut resting = EnemySlot::default();
        resting.status = STATUS_RESTING;
        let _ = dragon(1, &mut resting, &ctx, &mut projectiles).unwrap();
        assert_eq!(resting.y, 232);
    }

    #[test]
    fn polyp_norfair_gate_uses_adc_carry_and_resets_radius() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(1, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.radius_x = 4;
        slot.radius_y = 4;
        let mut projectiles = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let outcome = polyp(1, &mut slot, &ctx, 1, &mut projectiles).unwrap();
        assert_eq!(outcome.tail, super::super::ai::AiTail::Skip);
        assert_eq!(slot.radius_x, 0);
        assert_eq!(slot.radius_y, 0);
        assert_eq!(
            slot.behavior,
            EnemyBehavior {
                target_in_range: true,
                ..EnemyBehavior::default()
            }
        );
        assert_eq!(projectiles[0].status, 0);
        let mut slot2 = EnemySlot::default();
        slot2.status = STATUS_ACTIVE;
        ctx.frame_count = 0;
        ctx.rng.random_number_1 = 5;
        let mut projectiles2 = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let outcome2 = polyp(1, &mut slot2, &ctx, 0, &mut projectiles2).unwrap();
        assert_eq!(outcome2.tail, super::super::ai::AiTail::Skip);
        assert_eq!(
            slot2.behavior,
            EnemyBehavior {
                target_in_range: true,
                facing_left: true,
                ..EnemyBehavior::default()
            }
        );
        assert_eq!(projectiles2[0].status, STATUS_ACTIVE);
    }

    #[test]
    fn rinka_normalizes_vector_and_applies_bidirectional_negation() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.x = 50;
        slot.y = 176;
        slot.name_table_page = 0;
        slot.speed_y = 7;
        slot.speed_subpixel_x = 9;
        let outcome = rinka(&mut slot, &ctx, STATUS_RESTING).unwrap();
        assert_eq!(slot.accel_x, 0);
        assert_eq!(slot.speed_y, 0);
        assert_eq!(slot.speed_x, 1);
        assert_eq!(slot.speed_subpixel_x, 48);
        assert_eq!(slot.subpixel_x, 48);
        assert_eq!(slot.x, 51);
        assert_eq!(outcome.tail, super::super::ai::AiTail::NoMove);
        assert_eq!(outcome.resting_anim_delay, 8);
    }

    #[test]
    fn rinka_facing_negates_speed_and_subpixel_twice() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.x = 50;
        slot.y = 176;
        slot.behavior = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.speed_y = 7;
        slot.speed_subpixel_x = 9;
        let _ = rinka(&mut slot, &ctx, STATUS_RESTING).unwrap();
        assert_eq!(slot.speed_x, -2);
        assert_eq!(slot.speed_subpixel_x, 160);
        assert_eq!(slot.subpixel_x, 160);
        assert_eq!(slot.x, 48);
    }

    #[test]
    fn metroid_end_timer_removes_when_not_ff() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.end_timer_high_byte = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, 0);
    }

    #[test]
    fn metroid_freezes_and_sets_health_rules() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_HURT,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, STATUS_FROZEN);
        assert_eq!(slot.health, 255);
        slot.status = STATUS_ACTIVE;
        slot.health = 7;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.health, 255);
        slot.status = STATUS_FROZEN;
        slot.health = 255;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.health, 5);
    }

    #[test]
    fn metroid_bomb_latch_converts_to_hurt_and_repels() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        slot.accel_y = 96;
        slot.accel_x = 48;
        slot.is_hit = 32;
        slot.weapon_action = 7;
        slot.special_attributes = 0;
        let mut latch = [0u8; 6];
        latch[0] = 64;
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, STATUS_HURT);
        assert_eq!(slot.prev_status, STATUS_ACTIVE);
        assert_eq!(slot.special_attributes, 32);
        assert_eq!(slot.state_timer, 1);
        assert_eq!(slot.is_hit, 0);
        assert_eq!(latch[0], 0);
        assert_eq!(slot.speed_y, -8);
        assert_eq!(slot.speed_x, -8);
    }

    #[test]
    fn metroid_repel_speed_uses_accel_bit7() {
        assert_eq!(metroid_repel_speed(96), -8);
        assert_eq!(metroid_repel_speed(-48), 8);
    }

    #[test]
    fn metroid_bomb_latch_needs_fifth_valid_hit() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        slot.is_hit = 32;
        slot.weapon_action = 7;
        let mut latch = [0u8; 6];
        latch[0] = 1;
        let mut on_samus = false;
        let mut player = Player::new_ready();
        for _ in 0..4 {
            let _ = metroid(
                3,
                &mut slot,
                &ctx,
                0,
                STATUS_ACTIVE,
                &mut latch,
                &mut on_samus,
                &mut player,
            )
            .unwrap();
            assert_eq!(slot.status, STATUS_ACTIVE);
            assert_eq!(slot.is_hit, 32);
            assert_ne!(latch[0], 0);
        }
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, STATUS_HURT);
        assert_eq!(slot.is_hit, 0);
        assert_eq!(latch[0], 0);
    }

    #[test]
    fn metroid_invalid_latch_hit_goes_to_update_latch() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut latch = [0u8; 6];
        latch[0] = 1;
        let mut on_samus = false;
        let mut player = Player::new_ready();
        for (weapon, frame_count) in [(1u8, 0u8), (7, 2)] {
            let mut slot = EnemySlot::default();
            slot.status = STATUS_ACTIVE;
            slot.behavior = EnemyBehavior {
                target_in_range: true,
                ..EnemyBehavior::default()
            };
            slot.health = 255;
            slot.is_hit = 32;
            slot.weapon_action = weapon;
            latch[0] = 1;
            ctx.frame_count = frame_count;
            let _ = metroid(
                3,
                &mut slot,
                &ctx,
                0,
                STATUS_ACTIVE,
                &mut latch,
                &mut on_samus,
                &mut player,
            )
            .unwrap();
            assert_eq!(slot.status, STATUS_ACTIVE);
            assert_eq!(slot.is_hit, 32);
            assert_ne!(latch[0], 0);
            assert_eq!(latch[0], 2);
        }
    }

    #[test]
    fn metroid_drain_respects_end_timer_guard() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.end_timer_high_byte = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        let mut latch = [12u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        player.health.energy = 300;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(player.health.energy, 300);
        assert!(on_samus);
    }

    #[test]
    fn metroid_attach_moves_with_offset_and_reports_drain() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        slot.speed_x = -5;
        slot.is_hit = 4;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        player.health.energy = 300;
        let before = player.health.energy;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_ne!(latch[0], 0);
        assert_eq!(latch[0] & 128, 128);
        assert_eq!(slot.x, 139);
        assert_eq!(latch[0] & 12, 0);
        assert!(!on_samus);
        assert_eq!(player.health.energy, before);
        slot.is_hit = 0;
        latch = [12; 6];
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert!(on_samus);
        assert!(player.health.energy < before);
    }

    #[test]
    fn tourian_special_and_non_boss_dispatch_never_return_ai_missing() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.rng.random_number_1 = 0;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let mut skree = [super::super::SkreeProjectileSlot::default(); 4];
        let mut projectiles = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let mut slot = EnemySlot::default();
        slot.enemy_type = 2;
        slot.status = STATUS_ACTIVE;
        let outcome = super::super::ai::run_ai(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut skree,
            &mut projectiles,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(outcome.tail, super::super::ai::AiTail::NoMove);
        assert_eq!(outcome.resting_anim_delay, 1);
    }
}
