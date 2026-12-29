//! Ripper 家族（I/II）AI。

use super::ai::AiOutcome;
use super::framework::{init_active_anim_index, AiCall};
use super::state::EnemyRunError;

fn ripper(call: &mut AiCall<'_, '_>, active_delay: u8, resting_delay: u8) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let slot = &mut call.enemies[call.slot_id];
    if slot.status != 3 {
        init_active_anim_index(area, slot, true);
    }
    Ok(AiOutcome::decide(active_delay, resting_delay))
}

pub(super) fn ai_ripper_i(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    ripper(call, 6, 8)
}

pub(super) fn ai_ripper_ii(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    ripper(call, 3, 3)
}
