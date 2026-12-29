//! PipeBug 敌人 AI。

use super::ai::AiOutcome;
use super::framework::{apply_speed_to_position, delta_x_from_acceleration, delta_y_from_acceleration, AiCall};
use super::state::EnemyRunError;

pub(super) fn ai_pipe_bug(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let ctx = call.ctx;
    let slot = &mut call.enemies[call.slot_id];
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
            slot.speed_x = if slot.behavior.facing_left { -speed } else { speed };
        }
    }
    if slot.behavior.half_rate_skip || slot.status != 2 {
        return Ok(AiOutcome::no_move(3));
    }
    let dy = delta_y_from_acceleration(slot);
    let dx = delta_x_from_acceleration(slot);
    if !apply_speed_to_position(slot, dy, dx, ctx) {
        slot.status = 0;
        return Ok(AiOutcome::skip());
    }
    Ok(AiOutcome::no_move(3))
}
