//! Crawler 敌人 AI。

use game_data::assets;
use game_data::enemy::EnemyAi;

use super::ai::AiOutcome;
use super::framework::{
    enemy_move_one_pixel_down, enemy_move_one_pixel_left, enemy_move_one_pixel_right, enemy_move_one_pixel_up, AiCall,
    OnePixelOutcome,
};
use super::state::{EnemyRunError, EnemySlot};
use super::EnemyFrameContext;

fn crawler_move_index(index: usize, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) -> OnePixelOutcome {
    match index {
        0 | 5 => enemy_move_one_pixel_right(slot, ctx),
        1 | 4 => enemy_move_one_pixel_left(slot, ctx),
        2 | 3 => enemy_move_one_pixel_down(slot, ctx),
        _ => enemy_move_one_pixel_up(slot, ctx),
    }
}

fn crawler_reorient(area: u8, slot: &mut EnemySlot) -> Result<(), EnemyRunError> {
    let table = assets::crawler_anim_table(area).ok_or(EnemyRunError::AiMissing(EnemyAi::Crawler))?;
    let orientation = slot.movement_pattern & 3;
    let direction = u8::from(slot.behavior.facing_left);
    let index = ((usize::from(orientation) * 2) + usize::from(direction)) & 7;
    let value = *table.get(index).ok_or(EnemyRunError::AiMissing(EnemyAi::Crawler))?;
    slot.reset_anim_index = value;
    slot.anim_index = value;
    slot.anim_delay = 0;
    Ok(())
}

fn crawler_outside_corner(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) -> Result<(), EnemyRunError> {
    let orientation = slot.movement_pattern & 3;
    let next_orientation = orientation.wrapping_add(1) & 3;
    let direction = u8::from(slot.behavior.facing_left);
    let index = ((usize::from(next_orientation) * 2) + usize::from(direction)) & 7;
    if crawler_move_index(index, slot, ctx).is_moved() {
        slot.movement_pattern = next_orientation;
        crawler_reorient(area, slot)?;
    }
    Ok(())
}

fn crawler(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    pre_ai_status: u8,
) -> Result<AiOutcome, EnemyRunError> {
    let slot_address = (slot_id as u8).wrapping_mul(16);
    let gate = ((slot_address >> 3)
        .wrapping_add((slot_address >> 2) & 1)
        .wrapping_add(ctx.frame_count)
        >> 1)
        & 3;
    if gate == 0 {
        return Ok(AiOutcome::no_move(3));
    }
    if pre_ai_status == 1 {
        if area == 0 || area == 2 {
            return Ok(AiOutcome::no_move(8));
        }
        return Ok(AiOutcome::no_move(pre_ai_status));
    }
    if pre_ai_status == 3 {
        return Ok(AiOutcome::no_move_no_anim());
    }
    if slot.status == 3 {
        return Ok(AiOutcome::no_move(3));
    }
    let orientation = slot.movement_pattern & 3;
    let direction = u8::from(slot.behavior.facing_left);
    let lava_y = if area == 1 || area == 4 { 235 } else { 228 };
    if orientation == 1 && slot.y == lava_y {
        slot.behavior.facing_left = !slot.behavior.facing_left;
        slot.movement_pattern = 3;
        crawler_outside_corner(area, slot, ctx)?;
        return Ok(AiOutcome::no_move(3));
    }
    let index = ((usize::from(orientation) * 2) + usize::from(direction)) & 7;
    let outcome = crawler_move_index(index, slot, ctx);
    if !outcome.is_moved() {
        if outcome == OnePixelOutcome::Wrapped {
            slot.behavior.facing_left = !slot.behavior.facing_left;
        } else {
            slot.movement_pattern = slot.movement_pattern.wrapping_sub(1) & 3;
            crawler_reorient(area, slot)?;
        }
    }
    crawler_outside_corner(area, slot, ctx)?;
    Ok(AiOutcome::no_move(3))
}

pub(super) fn ai_crawler(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let slot = &mut call.enemies[call.slot_id];
    crawler(call.area, slot, call.ctx, call.slot_id, call.pre_ai_status)
}
