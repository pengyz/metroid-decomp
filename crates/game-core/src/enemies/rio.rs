//! Rio 敌人 AI。

use super::ai::AiOutcome;
use super::framework::AiCall;
use super::state::{EnemyRunError, EnemySlot};
use super::EnemyFrameContext;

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

pub(super) fn ai_rio(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let slot = &mut call.enemies[call.slot_id];
    Ok(rio(slot, call.ctx, call.pre_ai_status))
}
