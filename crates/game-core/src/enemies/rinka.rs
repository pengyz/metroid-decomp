//! Rinka 敌人行为。

use super::ai::AiOutcome;
use super::framework::AiCall;
use super::movement::apply_speed_to_position_parts;
use super::state::{EnemyRunError, EnemySlot};
use super::EnemyFrameContext;

const STATUS_RESTING: u8 = 1;
const STATUS_ACTIVE: u8 = 2;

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
        let (ok, new_y, new_x, new_name_table_page) = apply_speed_to_position_parts(slot, delta_y, delta_x, ctx);
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
        if !ok {
            slot.status = 0;
        }
    }
    Ok(AiOutcome::no_move(8))
}

pub(super) fn ai_rinka(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let ctx = call.ctx;
    let pre_ai_status = call.pre_ai_status;
    let slot = &mut call.enemies[call.slot_id];
    rinka(slot, ctx, pre_ai_status)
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
    fn rinka_facing_up_negates_speed_y_with_low_byte_borrow() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.x = 128;
        slot.y = 146;
        slot.behavior = EnemyBehavior {
            facing_up: true,
            ..EnemyBehavior::default()
        };
        let _ = rinka(&mut slot, &ctx, STATUS_RESTING).unwrap();
        assert_eq!(slot.speed_y, -2);
        assert_eq!(slot.speed_subpixel_y(), 64);
        assert_eq!(slot.subpixel_y, 64);
        assert_eq!(slot.y, 144);
    }
}
