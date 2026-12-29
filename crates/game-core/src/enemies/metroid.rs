//! Metroid 敌人行为。

use game_data::assets;

use super::ai::AiOutcome;
use super::framework::AiCall;
use super::movement::apply_speed_to_position_parts;
use super::state::{EnemyRunError, EnemySlot};
use super::EnemyFrameContext;
use crate::player::Player;

const STATUS_ACTIVE: u8 = 2;
const STATUS_EXPLODE: u8 = 3;
const STATUS_FROZEN: u8 = 4;
const STATUS_HURT: u8 = 6;
const METROID_REPEL_SPEED: [i8; 2] = [-8, 8];
const METROID_ACCEL: [i8; 4] = [48, -48, 96, -96];
const METROID_MAX_SPEED: [u8; 2] = [2, 4];
const METROID_ANIM_BEAT: u8 = 15;

fn clamp_axis(speed: i8, sub: u8, max: u8) -> (i8, u8) {
    let magnitude_low = if speed < 0 {
        0u8.wrapping_sub(speed as u8).wrapping_sub(u8::from(sub != 0))
    } else {
        speed as u8
    };
    if magnitude_low >= max {
        (if speed < 0 { max.wrapping_neg() as i8 } else { max as i8 }, 0)
    } else {
        (speed, sub)
    }
}

fn metroid_accel(kind: u8, sign_bit: bool) -> i8 {
    let index = usize::from(((kind << 1) | u8::from(sign_bit)) & 3);
    METROID_ACCEL[index]
}

fn metroid_repel_speed(accel: i8) -> i8 {
    METROID_REPEL_SPEED[((accel as u8 >> 7) & 1) as usize]
}

/// `LoadTableAt977B`：`lda L977B,y / asl`，因此 `and #$20` 测的是原始字节 bit4。
pub(crate) fn is_metroid_type(area: u8, enemy_type: u8) -> bool {
    assets::enemy_facing(area)
        .get(usize::from(enemy_type & 63))
        .copied()
        .unwrap_or(0)
        & 16
        != 0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn metroid(
    _area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    pre_ai_status: u8,
    metroid_latch: &mut [u8; super::ENEMY_SLOT_COUNT],
    metroid_on_samus: &mut bool,
    player: &mut Player,
) -> Result<AiOutcome, EnemyRunError> {
    if ctx.end_timer_high_byte.wrapping_add(1) != 0 {
        slot.status = 0;
    }
    if slot.behavior.half_rate_skip || slot.status == STATUS_EXPLODE {
        return Ok(AiOutcome::decide(METROID_ANIM_BEAT, METROID_ANIM_BEAT));
    }
    let mut latch = metroid_latch[slot_id];
    if latch == 0 {
        let kind = slot.movement_index & 1;
        let max = METROID_MAX_SPEED[usize::from(kind)];
        let (speed_y, sub_y) = clamp_axis(slot.speed_y, slot.speed_subpixel_y(), max);
        slot.speed_y = speed_y;
        slot.set_speed_subpixel_y(sub_y);
        let (speed_x, sub_x) = clamp_axis(slot.speed_x, slot.speed_subpixel_x, max);
        slot.speed_x = speed_x;
        slot.speed_subpixel_x = sub_x;

        slot.accel_x = metroid_accel(kind, slot.behavior.facing_left);
        slot.accel_y = metroid_accel(kind, slot.behavior.facing_up);
        if slot.status == STATUS_FROZEN {
            if slot.health.wrapping_add(1) == 0 {
                slot.health = 5;
            }
        } else {
            slot.health = 255;
        }
    }
    if pre_ai_status == STATUS_HURT && slot.status != STATUS_HURT {
        slot.status = STATUS_FROZEN;
    }
    if slot.is_hit & 32 != 0 {
        // A hit only releases the latch when it is the 5th valid bomb hit
        // (or when no latch was present in the first place). Non-bomb
        // weapons and frames with FrameCount.bit1 set skip straight to the
        // latch update path and must not clear latch/isHit/velocity.
        let mut release = latch == 0;
        if latch != 0 {
            let weapon = slot.weapon_action;
            if (weapon == 7 || weapon == 10) && ctx.frame_count & 2 == 0 {
                latch = latch.wrapping_add(16);
                metroid_latch[slot_id] = latch;
                if latch & 112 == 80 {
                    slot.prev_status = STATUS_ACTIVE | slot.special_attributes;
                    slot.status = STATUS_HURT;
                    slot.special_attributes = 32;
                    slot.state_timer = 1;
                    release = true;
                }
            }
        }
        if release {
            slot.is_hit = 0;
            metroid_latch[slot_id] = 0;
            latch = 0;
            slot.set_speed_subpixel_y(0);
            slot.speed_subpixel_x = 0;
            slot.speed_y = metroid_repel_speed(slot.accel_y);
            slot.speed_x = metroid_repel_speed(slot.accel_x);
        }
    }
    if latch == 0 && slot.is_hit & 4 != 0 {
        latch = (slot.speed_x as u8 & 128) | 1;
        slot.speed_y = 0;
        slot.speed_x = 0;
        slot.speed_subpixel_x = 0;
        slot.set_speed_subpixel_y(0);
        slot.accel_x = 0;
        slot.accel_y = 0;
        metroid_latch[slot_id] = latch;
    } else if latch == 0 {
        metroid_latch[slot_id] = 0;
    }
    if latch != 0 {
        let counter = latch & 15;
        if counter != 12 {
            latch = latch.wrapping_add(1);
            metroid_latch[slot_id] = latch;
        }
        let table = assets::metroid_latch_offset_y();
        let offset_index = (counter.saturating_sub(1) as usize) & 15;
        let offset_y = table.get(offset_index).copied().unwrap_or(0) as i8;
        let mut offset_x = 12u8.wrapping_sub(counter);
        if latch & 128 == 0 {
            offset_x = 0u8.wrapping_sub(offset_x);
        }
        let mut samus_position = EnemySlot::default();
        samus_position.y = ctx.player_y;
        samus_position.x = ctx.player_x;
        samus_position.name_table_page = ctx.player_name_table_page;
        let (_, new_y, new_x, new_name_table_page) =
            apply_speed_to_position_parts(&samus_position, offset_y, offset_x as i8, ctx);
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
    }
    if slot.status == STATUS_EXPLODE {
        metroid_latch[slot_id] = 0;
    }
    let mut all_latch = 0u8;
    for latch_value in metroid_latch.iter() {
        all_latch |= *latch_value;
    }
    let drain = all_latch & 12 == 12 && player.health.energy != 0;
    // SubtractHealth refuses damage while the escape timer runs
    // (EndTimer+1 != 0xFF); the MotherBrainStatus guard is not modeled
    // until S5 and is tracked as an explicit gap.
    if drain && ctx.end_timer_high_byte == 255 {
        let _ = player.apply_direct_health_change_bcd(4);
    }
    *metroid_on_samus = drain;
    Ok(AiOutcome::decide(METROID_ANIM_BEAT, METROID_ANIM_BEAT))
}

pub(super) fn ai_metroid(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let area = call.area;
    let ctx = call.ctx;
    let slot_id = call.slot_id;
    let pre_ai_status = call.pre_ai_status;
    let slot = &mut call.enemies[slot_id];
    metroid(
        area,
        slot,
        ctx,
        slot_id,
        pre_ai_status,
        call.metroid_latch,
        call.metroid_on_samus,
        call.player,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::EnemyBehavior;
    use crate::enemies::state::RngState;
    use crate::enemies::EnemyFrameContext;
    use crate::player::Player;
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
    fn metroid_end_timer_removes_when_not_ff() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.end_timer_high_byte = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, 0);
    }

    #[test]
    fn metroid_freezes_and_sets_health_rules() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_HURT,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, STATUS_FROZEN);
        assert_eq!(slot.health, 255);
        slot.status = STATUS_ACTIVE;
        slot.health = 7;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.health, 255);
        slot.status = STATUS_FROZEN;
        slot.health = 255;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.health, 5);
    }

    #[test]
    fn metroid_bomb_latch_converts_to_hurt_and_repels() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        slot.accel_y = 96;
        slot.accel_x = 48;
        slot.is_hit = 32;
        slot.weapon_action = 7;
        slot.special_attributes = 0;
        let mut latch = [0u8; 6];
        latch[0] = 64;
        let mut on_samus = false;
        let mut player = Player::new_ready();
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, STATUS_HURT);
        assert_eq!(slot.prev_status, STATUS_ACTIVE);
        assert_eq!(slot.special_attributes, 32);
        assert_eq!(slot.state_timer, 1);
        assert_eq!(slot.is_hit, 0);
        assert_eq!(latch[0], 0);
        assert_eq!(slot.speed_y, -8);
        assert_eq!(slot.speed_x, -8);
    }

    #[test]
    fn metroid_repel_speed_uses_accel_bit7() {
        assert_eq!(metroid_repel_speed(96), -8);
        assert_eq!(metroid_repel_speed(-48), 8);
    }

    #[test]
    fn metroid_bomb_latch_needs_fifth_valid_hit() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        slot.is_hit = 32;
        slot.weapon_action = 7;
        let mut latch = [0u8; 6];
        latch[0] = 1;
        let mut on_samus = false;
        let mut player = Player::new_ready();
        for _ in 0..4 {
            let _ = metroid(
                3,
                &mut slot,
                &ctx,
                0,
                STATUS_ACTIVE,
                &mut latch,
                &mut on_samus,
                &mut player,
            )
            .unwrap();
            assert_eq!(slot.status, STATUS_ACTIVE);
            assert_eq!(slot.is_hit, 32);
            assert_ne!(latch[0], 0);
        }
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(slot.status, STATUS_HURT);
        assert_eq!(slot.is_hit, 0);
        assert_eq!(latch[0], 0);
    }

    #[test]
    fn metroid_invalid_latch_hit_goes_to_update_latch() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.frame_count = 0;
        let mut latch = [0u8; 6];
        latch[0] = 1;
        let mut on_samus = false;
        let mut player = Player::new_ready();
        for (weapon, frame_count) in [(1u8, 0u8), (7, 2)] {
            let mut slot = EnemySlot::default();
            slot.status = STATUS_ACTIVE;
            slot.behavior = EnemyBehavior {
                target_in_range: true,
                ..EnemyBehavior::default()
            };
            slot.health = 255;
            slot.is_hit = 32;
            slot.weapon_action = weapon;
            latch[0] = 1;
            ctx.frame_count = frame_count;
            let _ = metroid(
                3,
                &mut slot,
                &ctx,
                0,
                STATUS_ACTIVE,
                &mut latch,
                &mut on_samus,
                &mut player,
            )
            .unwrap();
            assert_eq!(slot.status, STATUS_ACTIVE);
            assert_eq!(slot.is_hit, 32);
            assert_ne!(latch[0], 0);
            assert_eq!(latch[0], 2);
        }
    }

    #[test]
    fn metroid_drain_respects_end_timer_guard() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        ctx.end_timer_high_byte = 0;
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        let mut latch = [12u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        player.health.energy = 300;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_eq!(player.health.energy, 300);
        assert!(on_samus);
    }

    #[test]
    fn metroid_attach_moves_with_offset_and_reports_drain() {
        let layer = layout();
        let mut rng = RngState::new();
        let mut ctx = context(3, &layer, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = STATUS_ACTIVE;
        slot.behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        slot.health = 255;
        slot.speed_x = -5;
        slot.is_hit = 4;
        let mut latch = [0u8; 6];
        let mut on_samus = false;
        let mut player = Player::new_ready();
        player.health.energy = 300;
        let before = player.health.energy;
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert_ne!(latch[0], 0);
        assert_eq!(latch[0] & 128, 128);
        assert_eq!(slot.x, 139);
        assert_eq!(latch[0] & 12, 0);
        assert!(!on_samus);
        assert_eq!(player.health.energy, before);
        slot.is_hit = 0;
        latch = [12; 6];
        let _ = metroid(
            3,
            &mut slot,
            &ctx,
            0,
            STATUS_ACTIVE,
            &mut latch,
            &mut on_samus,
            &mut player,
        )
        .unwrap();
        assert!(on_samus);
        assert!(player.health.energy < before);
    }
}
