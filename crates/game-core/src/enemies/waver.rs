//! Waver 敌人 AI。

use super::ai::AiOutcome;
use super::framework::{flip_after_displacement, AiCall};
use super::state::EnemyRunError;

pub(super) fn ai_waver(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let slot = &mut call.enemies[call.slot_id];
    if slot.status != 3 {
        flip_after_displacement(area, slot, 33, 30);
    }
    Ok(AiOutcome::decide(6, 8))
}
