//! Swooper/Geruta/Holtz 敌人行为。

use game_data::assets;

use super::ai::AiOutcome;
use super::framework::AiCall;
use super::state::{EnemyRunError, EnemySlot};
use super::EnemyFrameContext;

const STATUS_RESTING: u8 = 1;
const STATUS_ACTIVE: u8 = 2;
const STATUS_EXPLODE: u8 = 3;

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

pub(super) fn ai_swooper_00(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let slot = &mut call.enemies[call.slot_id];
    swooper_00(area, slot)
}

pub(super) fn ai_swooper_01(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let ctx = call.ctx;
    let pre_ai_status = call.pre_ai_status;
    let slot = &mut call.enemies[call.slot_id];
    swooper_01(area, slot, ctx, pre_ai_status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::EnemyBehavior;
    use crate::enemies::state::RngState;
    use crate::enemies::EnemyFrameContext;
    use game_domain::{RoomLayout, ScrollDirection};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: Vec::new(),
            palette: 0,
        }
    }

    fn context<'a>(area: u8, layout: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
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
            active_layout_page: 0,
            other_layout: None,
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
}
