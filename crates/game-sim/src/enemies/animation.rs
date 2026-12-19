//! 敌人/爆炸共享的动画走表逻辑（`UpdateEnemyAnim 07:E094` 语义）。

use game_data::assets;

use super::state::{ContactResponse, EnemyBehavior, EnemyExplosionSlot, EnemyRunError, EnemySlot};

/// `type * 2 + facing` 的动画表索引（朝向轴选择由 `EnemyBehavior::facing` 提供）。
#[must_use]
pub fn type_times_two_plus_facing(enemy_type: u8, behavior: &EnemyBehavior) -> u8 {
    (enemy_type.wrapping_shl(1)) | behavior.facing()
}

/// 初始化休息动画（`InitRestingAnimIndex`）：reset 不同才重写三项。
///
/// 返回 `true` 表示发生了改写。
pub fn init_resting_anim_index(area: u8, slot: &mut EnemySlot) -> bool {
    let index = usize::from(type_times_two_plus_facing(slot.enemy_type, &slot.behavior) & 31);
    let new_reset = assets::enemy_resting_anim(area)[index];
    if slot.reset_anim_index == new_reset {
        return false;
    }
    slot.reset_anim_index = new_reset;
    slot.anim_index = new_reset;
    slot.anim_delay = 0;
    true
}

/// 初始化活动动画（`InitActiveAnimIndex`）；`no_init_offset` 时不应用偏移。
pub fn init_active_anim_index(area: u8, slot: &mut EnemySlot, no_init_offset: bool) -> bool {
    let index = usize::from(type_times_two_plus_facing(slot.enemy_type, &slot.behavior) & 31);
    let new_reset = assets::enemy_active_anim(area)[index];
    if slot.reset_anim_index == new_reset {
        return false;
    }
    slot.reset_anim_index = new_reset;
    slot.anim_index = new_reset;
    slot.anim_delay = 0;
    if !no_init_offset {
        let offset =
            assets::enemy_active_anim_init_offset(area)[usize::from(slot.enemy_type & 15)] & 127;
        slot.anim_index = new_reset.wrapping_sub(offset);
    }
    true
}

/// `UpdateEnData1F`：由参数表朝向字节推导接触响应（`L977B[type] << 4 & 192`）。
pub fn update_contact_response(area: u8, slot: &mut EnemySlot) {
    let facing = assets::enemy_facing(area)[usize::from(slot.enemy_type & 63)];
    slot.contact_response = ContactResponse::from_facing_table_byte(facing);
}

/// 走表推进敌人动画；`frame_delay` 为写入新帧后的延迟计数。
pub fn advance_enemy_animation(
    area: u8,
    slot: &mut EnemySlot,
    frame_delay: u8,
    slot_id: u8,
) -> Result<bool, EnemyRunError> {
    if slot.status == 5 {
        return Ok(false);
    }
    if slot.anim_delay != 0 {
        let next = slot.anim_delay - 1;
        slot.anim_delay = next;
        if next != 0 {
            return Ok(false);
        }
    }
    slot.anim_delay = frame_delay;
    let table = assets::enemy_anim_table(area);
    for _ in 0..16 {
        let index = usize::from(slot.anim_index);
        let value = table.get(index).copied().unwrap_or(255);
        if value == 255 {
            slot.anim_index = slot.reset_anim_index;
            continue;
        }
        slot.anim_frame = value;
        slot.anim_index = slot.anim_index.wrapping_add(1);
        return Ok(true);
    }
    Err(EnemyRunError::BrokenAnimation {
        slot: slot_id,
        index: slot.anim_index,
    })
}

/// 爆炸子槽的同款走表（不经过 Pickup 门）。
pub fn advance_explosion_animation(
    area: u8,
    slot: &mut EnemyExplosionSlot,
    frame_delay: u8,
    slot_id: u8,
) -> Result<bool, EnemyRunError> {
    if slot.anim_delay != 0 {
        let next = slot.anim_delay - 1;
        slot.anim_delay = next;
        if next != 0 {
            return Ok(false);
        }
    }
    slot.anim_delay = frame_delay;
    let table = assets::enemy_anim_table(area);
    for _ in 0..16 {
        let index = usize::from(slot.anim_index);
        let value = table.get(index).copied().unwrap_or(255);
        if value == 255 {
            slot.anim_index = slot.reset_anim_index;
            continue;
        }
        slot.anim_frame = value;
        slot.anim_index = slot.anim_index.wrapping_add(1);
        return Ok(true);
    }
    Err(EnemyRunError::BrokenAnimation {
        slot: slot_id,
        index: slot.anim_index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::EnemyStatus;

    #[test]
    fn facing_bit_uses_bit2_when_vertical() {
        let horizontal_left = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        };
        let vertical_up = EnemyBehavior {
            vertical_facing_axis: true,
            facing_up: true,
            ..EnemyBehavior::default()
        };
        let vertical_down = EnemyBehavior {
            vertical_facing_axis: true,
            facing_up: false,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        assert_eq!(horizontal_left.facing(), 1);
        assert_eq!(EnemyBehavior::default().facing(), 0);
        assert_eq!(vertical_up.facing(), 1);
        assert_eq!(vertical_down.facing(), 0);
        assert_eq!(type_times_two_plus_facing(5, &EnemyBehavior::default()), 10);
        assert_eq!(type_times_two_plus_facing(5, &vertical_up), 11);
    }

    #[test]
    fn update_contact_response_uses_facing_table_shift_four() {
        let _ = assets::ensure_ready();
        let mut slot = EnemySlot::default();
        slot.enemy_type = 0;
        update_contact_response(0, &mut slot);
        assert_eq!(slot.contact_response, ContactResponse::from_byte(64));
        slot.enemy_type = 6;
        update_contact_response(0, &mut slot);
        assert_eq!(slot.contact_response, ContactResponse::from_byte(192));
    }

    #[test]
    fn pickup_does_not_advance_and_broken_table_errors() {
        let mut slot = EnemySlot::default();
        slot.status = EnemyStatus::Pickup.code();
        slot.anim_index = 0;
        slot.anim_frame = 7;
        let result = advance_enemy_animation(0, &mut slot, 3, 0).unwrap();
        assert!(!result);
        assert_eq!(slot.anim_frame, 7);

        let table = assets::enemy_anim_table(0);
        let bad_index = table
            .iter()
            .position(|&b| b == 255)
            .expect("255 sentinel in anim table") as u8;
        let mut bad = EnemySlot::default();
        bad.reset_anim_index = bad_index;
        bad.anim_index = bad_index;
        let err = advance_enemy_animation(0, &mut bad, 3, 2).unwrap_err();
        assert_eq!(
            err,
            EnemyRunError::BrokenAnimation {
                slot: 2,
                index: bad_index
            }
        );
    }

    #[test]
    fn init_animation_resets_only_when_changed() {
        // 找一个 resting/active 表项不同的 type 以验证改写与“相同不写”分支。
        let resting = assets::enemy_resting_anim(0);
        let active = assets::enemy_active_anim(0);
        let enemy_type = (0..16u8)
            .find(|t| resting[usize::from(*t) * 2] != active[usize::from(*t) * 2])
            .expect("a type with distinct resting/active anim");
        let mut slot = EnemySlot::default();
        slot.enemy_type = enemy_type;
        slot.behavior = EnemyBehavior::default();
        assert!(init_resting_anim_index(0, &mut slot));
        let first_reset = slot.reset_anim_index;
        slot.anim_delay = 9;
        assert!(!init_resting_anim_index(0, &mut slot));
        assert_eq!(slot.anim_delay, 9, "reset 相同不清 delay");
        assert_eq!(slot.reset_anim_index, first_reset);
        assert!(init_active_anim_index(0, &mut slot, true));
        assert_eq!(slot.anim_index, slot.reset_anim_index);
        // 再次调用时 reset 相同则不会改写，即使 no_init_offset 不同。
        let before = slot.anim_index;
        assert!(!init_active_anim_index(0, &mut slot, false));
        assert_eq!(slot.anim_index, before);
    }
}
