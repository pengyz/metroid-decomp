//! Sidehopper 家族（地面/天花板）AI。

use super::ai::AiOutcome;
use super::framework::{flip_after_displacement, AiCall};
use super::state::{EnemyRunError, EnemySlot};

fn hopping_anim(area: u8, ceiling: bool) -> u8 {
    match (area, ceiling) {
        (4, false) => 66,
        (4, true) => 72,
        (_, false) => 9,
        (_, true) => 15,
    }
}

fn sidehopper_like(area: u8, slot: &mut EnemySlot, ceiling: bool) -> Result<AiOutcome, EnemyRunError> {
    let anim = hopping_anim(area, ceiling);
    if slot.status != 3 {
        flip_after_displacement(area, slot, anim, anim);
    }
    Ok(AiOutcome::decide(6, 8))
}

pub(super) fn ai_sidehopper_floor(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    sidehopper_like(call.area, &mut call.enemies[call.slot_id], false)
}

pub(super) fn ai_sidehopper_ceiling(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    sidehopper_like(call.area, &mut call.enemies[call.slot_id], true)
}
