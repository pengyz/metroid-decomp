//! Polyp 敌人行为。

use super::ai::AiOutcome;
use super::framework::AiCall;
use super::projectile::spawn_en_projectile_from_shooter;
use super::state::{EnemyBehavior, EnemyRunError, EnemySlot, ENEMY_PROJECTILE_SLOT_COUNT};
use super::EnemyFrameContext;

const STATUS_ACTIVE: u8 = 2;

pub(super) fn polyp(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    enemy_projectiles: &mut [EnemySlot; ENEMY_PROJECTILE_SLOT_COUNT],
) -> Result<AiOutcome, EnemyRunError> {
    slot.radius_x = 0;
    slot.radius_y = 0;
    slot.behavior = EnemyBehavior {
        target_in_range: true,
        ..EnemyBehavior::default()
    };
    let sum = (slot_id as u16) + u16::from(ctx.frame_count);
    let carry = u8::from(sum > 255);
    let phase = if area == 1 {
        let slot_shifted = (slot_id as u8).wrapping_shl(6);
        (sum as u8).wrapping_add(slot_shifted).wrapping_add(carry) & 71
    } else {
        (sum as u8) & 7
    };
    if phase != 0 {
        return Ok(AiOutcome::skip());
    }
    let rng = ctx.rng.random_number_1;
    slot.behavior = EnemyBehavior {
        target_in_range: true,
        facing_left: rng & 1 != 0,
        ..EnemyBehavior::default()
    };
    let movement = (rng >> 1) & 3;
    if movement == 0 {
        return Ok(AiOutcome::skip());
    }
    let _ = spawn_en_projectile_from_shooter(slot, enemy_projectiles, 3, movement, 2, [0, 0], ctx);
    Ok(AiOutcome::skip())
}

pub(super) fn ai_polyp(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let ctx = call.ctx;
    let slot_id = call.slot_id;
    let slot = &mut call.enemies[slot_id];
    polyp(area, slot, ctx, slot_id, call.enemy_projectiles)
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn polyp_norfair_gate_uses_adc_carry_and_resets_radius() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(1, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.radius_x = 4;
        slot.radius_y = 4;
        let mut projectiles = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let outcome = polyp(1, &mut slot, &ctx, 1, &mut projectiles).unwrap();
        assert_eq!(outcome.tail, super::super::ai::AiTail::Skip);
        assert_eq!(slot.radius_x, 0);
        assert_eq!(slot.radius_y, 0);
        assert_eq!(
            slot.behavior,
            EnemyBehavior {
                target_in_range: true,
                ..EnemyBehavior::default()
            }
        );
        assert_eq!(projectiles[0].status, 0);
        let mut slot2 = EnemySlot::default();
        slot2.status = STATUS_ACTIVE;
        ctx.frame_count = 0;
        ctx.rng.random_number_1 = 5;
        let mut projectiles2 = [EnemySlot::default(); ENEMY_PROJECTILE_SLOT_COUNT];
        let outcome2 = polyp(1, &mut slot2, &ctx, 0, &mut projectiles2).unwrap();
        assert_eq!(outcome2.tail, super::super::ai::AiTail::Skip);
        assert_eq!(
            slot2.behavior,
            EnemyBehavior {
                target_in_range: true,
                facing_left: true,
                ..EnemyBehavior::default()
            }
        );
        assert_eq!(projectiles2[0].status, STATUS_ACTIVE);
    }
}
