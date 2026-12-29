//! Squeept 敌人 AI。

use game_data::assets;
use game_data::enemy::EnemyAi;

use super::ai::AiOutcome;
use super::framework::{apply_speed_to_position_parts, delta_y_from_acceleration, AiCall};
use super::state::EnemyRunError;

pub(super) fn ai_squeept(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let ctx = call.ctx;
    let pre_ai_status = call.pre_ai_status;
    let slot = &mut call.enemies[call.slot_id];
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
