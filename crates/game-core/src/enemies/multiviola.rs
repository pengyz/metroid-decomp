//! Multiviola 敌人行为。

use game_data::assets;

use super::ai::AiOutcome;
use super::animation::init_active_anim_index;
use super::framework::AiCall;
use super::state::{EnemyRunError, EnemySlot};

const STATUS_ACTIVE: u8 = 2;

pub(super) fn multiviola(area: u8, slot: &mut EnemySlot) -> Result<AiOutcome, EnemyRunError> {
    if slot.status == STATUS_ACTIVE {
        init_active_anim_index(area, slot, true);
    }
    Ok(AiOutcome::decide(2, 2))
}

pub(super) fn ai_multiviola(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let slot = &mut call.enemies[call.slot_id];
    multiviola(area, slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::EnemyBehavior;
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
}
