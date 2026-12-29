//! Dragon 敌人行为。

use super::ai::AiOutcome;
use super::animation::init_active_anim_index;
use super::framework::AiCall;
use super::projectile::spawn_en_projectile_from_shooter;
use super::state::{EnemyRunError, EnemySlot, ENEMY_PROJECTILE_SLOT_COUNT};
use super::EnemyFrameContext;

const STATUS_RESTING: u8 = 1;
const STATUS_ACTIVE: u8 = 2;
const STATUS_EXPLODE: u8 = 3;

fn init_anim_index(slot: &mut EnemySlot, index: u8) {
    slot.reset_anim_index = index;
    slot.anim_index = index;
    slot.anim_delay = 0;
}

pub(super) fn dragon(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    enemy_projectiles: &mut [EnemySlot; ENEMY_PROJECTILE_SLOT_COUNT],
    pending_sfx: &mut Vec<game_domain::sound::SfxId>,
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
        let _ = spawn_en_projectile_from_shooter(slot, enemy_projectiles, STATUS_ACTIVE, 0, 3, [67, 71], ctx);
        pending_sfx.push(game_domain::sound::SfxId::SpitFlame);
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

pub(super) fn ai_dragon(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let ctx = call.ctx;
    let slot = &mut call.enemies[call.slot_id];
    dragon(area, slot, ctx, call.enemy_projectiles, call.pending_sfx)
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
        let mut pending = Vec::new();
        ctx.rng.random_number_1 = 0;
        let outcome = dragon(1, &mut slot, &ctx, &mut projectiles, &mut pending).unwrap();
        assert_eq!(projectiles[0].status, 0);
        assert_eq!(slot.reset_anim_index, 0);
        assert_eq!(outcome.tail, super::super::ai::AiTail::Decide);
        assert_eq!(outcome.active_anim_delay, 1);
        assert!(pending.is_empty());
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
        let mut pending2 = Vec::new();
        let _ = dragon(1, &mut slot2, &ctx2, &mut projectiles2, &mut pending2).unwrap();
        assert_eq!(projectiles2[0].status, STATUS_ACTIVE);
        assert_eq!(pending2, vec![game_domain::sound::SfxId::SpitFlame]);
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
        let _ = dragon(1, &mut slot, &ctx, &mut projectiles, &mut Vec::new()).unwrap();
        assert_eq!(slot.reset_anim_index, 73);
        let mut resting = EnemySlot::default();
        resting.status = STATUS_RESTING;
        let _ = dragon(1, &mut resting, &ctx, &mut projectiles, &mut Vec::new()).unwrap();
        assert_eq!(resting.y, 232);
    }
}
