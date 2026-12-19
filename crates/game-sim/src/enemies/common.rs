//! 敌人公共状态机：Resting/Active/Explode/Frozen/Pickup/Hurt 的前置块、
//! ForceSpeed、距离阈值、激活与公共三入口。

use game_data::assets;

use super::ai::{run_ai, AiOutcome, AiTail};
use super::animation::{
    advance_enemy_animation, init_active_anim_index, init_resting_anim_index,
    update_contact_response,
};
use super::state::{EnemyBehavior, EnemyRunError, EnemySlot};
use super::visibility::is_object_visible;
use super::{EnemyFrameContext, EnemyPool};
use crate::player::Player;

/// 公共尾件入口（`UpdateEnemyCommon_Decide` 三分支）。
pub enum CommonTail {
    Full,
    NoMove,
    NoMoveNoAnim,
}

fn no_move_no_anim(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    // UpdateEnemyCommon 只在 status != 0 时调用 DrawEnemy；DrawEnemy 对空帧 247
    // 只清 object control，不触碰可见标志；其它帧用 IsObjectVisible 覆盖可见标志。
    if slot.status != 0 {
        if slot.anim_frame != 247 {
            let visible = is_object_visible(
                slot.x,
                slot.y,
                slot.radius_x,
                slot.name_table_page,
                ctx.name_table_control,
                ctx.scroll_direction,
                ctx.scroll_x,
                ctx.scroll_y,
            );
            slot.behavior.visible = visible;
        }
    }
    slot.is_hit = 0;
    slot.weapon_action = 0;
}

fn finish_tail(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: u8,
    tail: CommonTail,
    active_delay: u8,
    resting_delay: u8,
) -> Result<(), EnemyRunError> {
    match tail {
        CommonTail::NoMoveNoAnim => {
            no_move_no_anim(slot, ctx);
            Ok(())
        }
        CommonTail::NoMove => {
            advance_enemy_animation(area, slot, resting_delay, slot_id)?;
            no_move_no_anim(slot, ctx);
            Ok(())
        }
        CommonTail::Full => {
            advance_enemy_animation(area, slot, active_delay, slot_id)?;
            if super::movement::enemy_move(area, slot, ctx)? {
                no_move_no_anim(slot, ctx);
            }
            Ok(())
        }
    }
}

fn decide_tail(pre_ai_status: u8) -> CommonTail {
    match pre_ai_status {
        1 => CommonTail::NoMove,
        3 => CommonTail::NoMoveNoAnim,
        _ => CommonTail::Full,
    }
}

fn finish_ai_tail(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: usize,
    pre_ai_status: u8,
    outcome: AiOutcome,
) -> Result<(), EnemyRunError> {
    let tail = match outcome.tail {
        AiTail::Skip => return Ok(()),
        AiTail::Decide => decide_tail(pre_ai_status),
        AiTail::NoMove => CommonTail::NoMove,
        AiTail::NoMoveNoAnim => CommonTail::NoMoveNoAnim,
        AiTail::Full => CommonTail::Full,
    };
    finish_tail(
        area,
        slot,
        ctx,
        slot_id as u8,
        tail,
        outcome.active_anim_delay,
        outcome.resting_anim_delay,
    )
}

fn force_speed_x_axis(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>, attribs: u8, area: u8) {
    slot.behavior.facing_left = false;
    let facing_left = if ctx.scroll_direction.code() & 2 != 0
        && (slot.name_table_page ^ ctx.player_name_table_page) & 1 != 0
    {
        (slot.name_table_page ^ ctx.name_table_control) & 1
    } else {
        u8::from(slot.x >= ctx.player_x)
    };
    slot.behavior.facing_left = facing_left != 0;
    if (facing_left != 0) == (slot.speed_x < 0) {
        return;
    }
    if attribs & 32 != 0 {
        return;
    }
    let table = assets::enemy_facing(area)[usize::from(slot.enemy_type & 15)];
    let mut c_in = 1u8;
    if table & 64 != 0 {
        let s = slot.speed_subpixel_x;
        slot.speed_subpixel_x = s.wrapping_neg();
        c_in = u8::from(s == 0);
    }
    let v = (slot.speed_x as u8).wrapping_neg().wrapping_sub(1 - c_in);
    slot.speed_x = v as i8;
}

/// `EnemyForceSpeedTowardsSamus`（`07:F6B9`）的语义实现。
pub fn force_speed(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    let t = usize::from(slot.enemy_type & 15);
    let attribs = assets::enemy_force_attribs(area)[t];
    if slot.status == 2 && attribs & 2 == 0 {
        return;
    }
    let d = slot.state_timer;
    if d.wrapping_sub(1) != 0 {
        slot.state_timer = d.wrapping_sub(1);
        return;
    }
    slot.state_timer = assets::enemy_force_speed_delay(area)[t];
    if attribs & 128 != 0 {
        force_speed_x_axis(slot, ctx, attribs, area);
    }
    slot.behavior.facing_up = false;
    let vertical_scroll = ctx.scroll_direction.code() < 2;
    let en_under =
        if vertical_scroll && (slot.name_table_page ^ ctx.player_name_table_page) & 1 != 0 {
            (slot.name_table_page ^ ctx.name_table_control) & 1 != 0
        } else {
            slot.y >= ctx.player_y
        };
    if en_under {
        slot.behavior.facing_up = true;
    }
    let face_up = slot.behavior.facing_up;
    if face_up != (slot.speed_y < 0) && attribs & 32 == 0 {
        let table = assets::enemy_facing(area)[t];
        let mut c_in = 1u8;
        if table & 64 != 0 {
            let s = slot.speed_subpixel_y();
            slot.set_speed_subpixel_y(s.wrapping_neg());
            c_in = u8::from(s == 0);
        }
        let v = (slot.speed_y as u8).wrapping_neg().wrapping_sub(1 - c_in);
        slot.speed_y = v as i8;
    }
}

/// `UpdateEnemy_EnData05DistanceToSamusThreshold`（`07:F75B`）。
pub fn distance_threshold(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    slot.behavior.activation_allowed = true;
    slot.behavior.target_in_range = true;
    let t = usize::from(slot.enemy_type & 15);
    let thr = assets::enemy_distance_threshold(area)[t];
    if thr == 0 {
        return;
    }
    if !slot.behavior.visible {
        slot.behavior.activation_allowed = false;
        slot.behavior.target_in_range = false;
        return;
    }
    let threshold = thr & 127;
    let (sam_pos, en_pos) = if slot.behavior.vertical_facing_axis {
        (ctx.player_y, slot.y)
    } else {
        (ctx.player_x, slot.x)
    };
    let sam = (((ctx.player_name_table_page & 1) << 7) | (sam_pos >> 1)) as u8;
    let en = (((slot.name_table_page & 1) << 7) | (en_pos >> 1)) as u8;
    let diff = en.wrapping_sub(sam);
    let abs = if (diff as i8) < 0 {
        diff.wrapping_neg()
    } else {
        diff
    };
    if (abs >> 3) >= threshold {
        if thr & 128 != 0 {
            slot.behavior.activation_allowed = false;
        } else {
            slot.behavior.target_in_range = false;
        }
    }
}

fn try_becoming_active(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> Result<(), EnemyRunError> {
    let new_delay = slot.delay.wrapping_sub(1);
    slot.delay = new_delay;
    if new_delay != 0 {
        return Ok(());
    }
    if !slot.behavior.activation_allowed {
        slot.delay = slot.delay.wrapping_add(1);
        return Ok(());
    }
    slot.status = 2;
    init_active_anim_index(area, slot, false);
    let t = usize::from(slot.enemy_type & 15);
    let base = usize::from(assets::enemy_movement_choice_offset(area)[t]);
    let choices = assets::enemy_movement_choices(area);
    let mask = choices[base];
    let pick = ((ctx.frame_count ^ ctx.rng.random_number_1) & mask) as usize;
    slot.movement_index = choices.get(base + 1 + pick).copied().unwrap_or(0);
    if assets::enemy_facing(area)[t] & 64 != 0 {
        let window = assets::en_accel_speed_window(area);
        let mi = usize::from(slot.movement_index);
        let at = |offset: usize| window.get(offset + mi).copied().unwrap_or(0);
        slot.set_speed_subpixel_y(0);
        slot.speed_subpixel_x = 0;
        slot.accel_y = at(0) as i8;
        slot.accel_x = at(20) as i8;
        slot.speed_y = at(40) as i8;
        slot.speed_x = at(60) as i8;
        let no_flip = assets::enemy_force_attribs(area)[t] & 32 != 0;
        let facing_table = assets::enemy_facing(area)[t];
        let flip = if !slot.behavior.vertical_facing_axis {
            slot.behavior.facing_left
        } else {
            slot.behavior.facing_up
        };
        if flip {
            // flipSpeedAndAccel：加速度无条件取负；只有 L968B bit5==0 时才继续
            // flipSpeed（速度/子像素取负，且子像素仅当 L977B raw bit6 置时翻转）。
            if !slot.behavior.vertical_facing_axis {
                slot.accel_x = slot.accel_x.wrapping_neg();
                if !no_flip {
                    if facing_table & 64 != 0 {
                        let s = slot.speed_subpixel_x;
                        slot.speed_subpixel_x = s.wrapping_neg();
                    }
                    let carry_in = u8::from(facing_table & 64 == 0 || slot.speed_subpixel_x == 0);
                    slot.speed_x = (slot.speed_x as u8)
                        .wrapping_neg()
                        .wrapping_sub(1 - carry_in) as i8;
                }
            } else {
                slot.accel_y = slot.accel_y.wrapping_neg();
                if !no_flip {
                    if facing_table & 64 != 0 {
                        let s = slot.speed_subpixel_y();
                        slot.set_speed_subpixel_y(s.wrapping_neg());
                    }
                    let carry_in = u8::from(facing_table & 64 == 0 || slot.speed_subpixel_y() == 0);
                    slot.speed_y = (slot.speed_y as u8)
                        .wrapping_neg()
                        .wrapping_sub(1 - carry_in) as i8;
                }
            }
        }
    }
    slot.behavior.rest_requested = false;
    Ok(())
}

fn remove_if_in_lava(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    if ctx.scroll_direction.code() < 2 {
        return;
    }
    if slot.y >= 236 {
        slot.status = 0;
    }
}

/// 执行单个槽的一个帧（七态分派 + 公共尾件），`pre_ai_status` 是分派前快照。
pub fn update_slot(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
    player: &mut Player,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    let EnemyPool {
        enemies,
        enemy_projectiles,
        skree_projectiles,
        metroid_latch,
        metroid_on_samus,
        ..
    } = pool;
    let slot = &mut enemies[slot_id];
    match pre_ai_status {
        0 => Ok(()),
        1 => {
            if !slot.behavior.half_rate_skip {
                slot.jump_displacement = 0;
                slot.set_speed_subpixel_y(0);
                slot.movement_pattern = 0;
                force_speed(area, slot, ctx);
                distance_threshold(area, slot, ctx);
                init_resting_anim_index(area, slot);
                update_contact_response(area, slot);
                if slot.delay != 0 {
                    try_becoming_active(area, slot, ctx)?;
                }
            }
            let outcome = run_ai(
                area,
                slot,
                ctx,
                slot_id,
                pre_ai_status,
                skree_projectiles,
                enemy_projectiles,
                metroid_latch,
                metroid_on_samus,
                player,
            )?;
            finish_ai_tail(area, slot, ctx, slot_id, pre_ai_status, outcome)
        }
        2 => {
            if !slot.behavior.half_rate_skip {
                if slot.behavior.rest_requested {
                    let t = usize::from(slot.enemy_type);
                    slot.delay = assets::enemy_init_delay(area)[t];
                    slot.status = slot.status.wrapping_sub(1);
                } else {
                    force_speed(area, slot, ctx);
                    distance_threshold(area, slot, ctx);
                    remove_if_in_lava(slot, ctx);
                }
            }
            let outcome = run_ai(
                area,
                slot,
                ctx,
                slot_id,
                pre_ai_status,
                skree_projectiles,
                enemy_projectiles,
                metroid_latch,
                metroid_on_samus,
                player,
            )?;
            finish_ai_tail(area, slot, ctx, slot_id, pre_ai_status, outcome)
        }
        3 => {
            let outcome = run_ai(
                area,
                slot,
                ctx,
                slot_id,
                pre_ai_status,
                skree_projectiles,
                enemy_projectiles,
                metroid_latch,
                metroid_on_samus,
                player,
            )?;
            finish_ai_tail(area, slot, ctx, slot_id, pre_ai_status, outcome)
        }
        4 => {
            // Task 6 note: once Frozen calls React, React may set status to Explode.
            // Asm passes A = status (3) as the active animation delay in that path;
            // unify that delay source when React is wired in Task 6.
            if slot.status == 3 {
                finish_tail(area, slot, ctx, slot_id as u8, CommonTail::Full, 0, 0)
            } else {
                if ctx.frame_count & 7 == 0 {
                    let next = slot.state_timer.wrapping_sub(1);
                    slot.state_timer = next;
                    if next == 0 {
                        let prev = slot.prev_status;
                        slot.status = prev & 63;
                        let t = usize::from(slot.enemy_type & 15);
                        slot.state_timer = assets::enemy_force_speed_delay(area)[t];
                    }
                }
                finish_tail(
                    area,
                    slot,
                    ctx,
                    slot_id as u8,
                    CommonTail::NoMoveNoAnim,
                    0,
                    0,
                )
            }
        }
        5 => {
            if ctx.frame_count & 3 == 0 {
                let next = slot.state_timer.wrapping_sub(1);
                slot.state_timer = next;
                if next == 0 {
                    slot.status = 0;
                }
            }
            finish_tail(
                area,
                slot,
                ctx,
                slot_id as u8,
                CommonTail::NoMoveNoAnim,
                0,
                0,
            )
        }
        6 => {
            let next = slot.special_attributes.wrapping_sub(1);
            slot.special_attributes = next;
            if next == 0 {
                let prev = slot.prev_status;
                slot.special_attributes = prev & 192;
                slot.status = prev & 63;
            }
            finish_tail(
                area,
                slot,
                ctx,
                slot_id as u8,
                CommonTail::NoMoveNoAnim,
                0,
                0,
            )
        }
        _ => {
            slot.status = 0;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::{EnemySlot, RngState};
    use crate::room::RoomState;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef {
                        tile: 0,
                        palette: 0
                    },
                    passable: true
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(layout: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 2,
            room: 0,
            player_x: 0,
            player_y: 0,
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
        }
    }

    #[test]
    fn bit6_parity_formula_preserves_other_bits() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.frame_count = 0;
        let mut pool = EnemyPool::new();
        pool.enemies[0].behavior = EnemyBehavior {
            vertical_facing_axis: true,
            target_in_range: true,
            activation_allowed: true,
            facing_up: true,
            visible: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[1].behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[5].behavior = EnemyBehavior {
            half_rate_skip: true,
            ..EnemyBehavior::default()
        };
        // 空槽 status=0 仍更新 bit6。
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(
            pool.enemies[0].behavior,
            EnemyBehavior {
                facing_left: true,
                visible: true,
                facing_up: true,
                activation_allowed: true,
                target_in_range: true,
                rest_requested: false,
                half_rate_skip: false,
                vertical_facing_axis: true,
            },
            "slot0 parity 0"
        );
        assert_eq!(
            pool.enemies[1].behavior,
            EnemyBehavior {
                half_rate_skip: true,
                vertical_facing_axis: true,
                ..EnemyBehavior::default()
            },
            "slot1 parity 1"
        );
        assert_eq!(
            pool.enemies[5].behavior,
            EnemyBehavior {
                half_rate_skip: true,
                ..EnemyBehavior::default()
            },
            "slot5 parity (5^0)&1=1"
        );
    }

    #[test]
    fn invisible_slot_double_returns_before_bit6_and_ai() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.scroll_direction = ScrollDirection::Right;
        c.scroll_x = 100;
        let mut pool = EnemyPool::new();
        pool.enemies[1].status = 1;
        pool.enemies[1].x = 50;
        pool.enemies[1].radius_x = 8;
        pool.enemies[1].behavior = EnemyBehavior::default();
        pool.enemies[1].enemy_type = 2;
        pool.enemies[1].delay = 5;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert!(!pool.enemies[1].behavior.half_rate_skip, "不可见跳过 bit6");
        assert_eq!(pool.enemies[1].delay, 5);
    }

    #[test]
    fn resting_bit6_blocks_preblock_but_rts_still_has_no_tail() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.frame_count = 1; // slot0 parity 1 => bit6 set
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 1;
        pool.enemies[0].enemy_type = 2; // Kraid type2 = Rts95Cb
        pool.enemies[0].behavior = EnemyBehavior {
            half_rate_skip: true,
            ..EnemyBehavior::default()
        }; // no visible latch
        pool.enemies[0].is_hit = 9;
        pool.enemies[0].weapon_action = 7;
        pool.enemies[0].delay = 9;
        pool.enemies[0].set_speed_subpixel_y(7);
        pool.enemies[0].reset_anim_index = 0;
        pool.enemies[0].anim_index = 0;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[0].delay, 9, "bit6 set skips Resting preblock");
        assert_eq!(pool.enemies[0].speed_subpixel_y(), 7);
        assert!(
            !pool.enemies[0].behavior.visible,
            "Rts does not enter Decide/DrawEnemy"
        );
        assert_eq!(pool.enemies[0].is_hit, 9, "Rts does not run common tail");
        assert_eq!(pool.enemies[0].weapon_action, 7);
    }

    #[test]
    fn active_norfair_remove_clears_status_without_common_tail() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 1;
        c.frame_count = 1; // slot0 parity 1 => bit6 set, skipping Active preblock
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 2;
        pool.enemies[0].enemy_type = 3; // Norfair type3 = RemoveEnemy
        pool.enemies[0].x = 100;
        pool.enemies[0].radius_x = 8;
        pool.enemies[0].behavior = EnemyBehavior {
            half_rate_skip: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].is_hit = 9;
        pool.enemies[0].weapon_action = 7;
        pool.enemies[0].reset_anim_index = 0;
        pool.enemies[0].anim_index = 0;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[0].status, 0, "RemoveEnemy clears status");
        assert_eq!(
            pool.enemies[0].is_hit, 9,
            "RemoveEnemy does not run common tail"
        );
        assert_eq!(pool.enemies[0].weapon_action, 7);
        assert!(
            !pool.enemies[0].behavior.visible,
            "RemoveEnemy does not set visible latch"
        );
    }

    #[test]
    fn no_move_no_anim_visibility_latch_and_empty_frame() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.scroll_x = 100;
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.x = 20;
        slot.y = 20;
        slot.radius_x = 4;
        slot.behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        }; // currently "visible", but offscreen must clear
        slot.is_hit = 3;
        super::no_move_no_anim(&mut slot, &c);
        assert!(!slot.behavior.visible, "offscreen clears visibility");
        assert_eq!(slot.is_hit, 0);
        slot.behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        slot.anim_frame = 247;
        slot.is_hit = 3;
        super::no_move_no_anim(&mut slot, &c);
        assert!(slot.behavior.visible, "247 keeps visibility untouched");
        assert_eq!(slot.is_hit, 0);
    }

    #[test]
    fn finish_tail_uses_active_and_resting_animation_delays() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let c = context(&layout, &mut rng);
        let active = assets::enemy_active_anim(0);
        let ty = (0..16u8)
            .find(|t| active[usize::from(*t) * 2] != 255)
            .expect("valid active anim");
        let mut slot = EnemySlot::default();
        slot.enemy_type = ty;
        slot.anim_index = 0;
        slot.anim_delay = 0;
        super::finish_tail(0, &mut slot, &c, 0, CommonTail::NoMove, 7, 3).unwrap();
        assert_eq!(slot.anim_delay, 3, "NoMove uses resting delay");
        // Active Full tail: reset with a valid active frame and delay 0
        slot.anim_index = assets::enemy_active_anim(0)[usize::from(ty) * 2] as u8;
        slot.anim_delay = 0;
        slot.status = 2;
        super::finish_tail(0, &mut slot, &c, 0, CommonTail::Full, 7, 3).unwrap();
        assert_eq!(slot.anim_delay, 7, "Full uses active delay");
    }

    #[test]
    fn status_at_least_7_clears_slot_without_ai() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[3].status = 99;
        pool.enemies[3].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[3].enemy_type = 0;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[3].status, 0);
    }

    #[test]
    fn force_speed_y_vertical_room_different_nametable_uses_hi_xor_control() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 0;
        c.scroll_direction = ScrollDirection::Up;
        c.name_table_control = 1;
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.enemy_type = 0;
        slot.name_table_page = 0;
        slot.state_timer = 1;
        slot.speed_y = 0;
        force_speed(0, &mut slot, &c);
        // vertical room, different nametable (player_name_table_page=0): (name_table_page ^ control)&1 = 1 -> under
        assert!(slot.behavior.facing_up);
        slot.behavior.facing_up = false;
        slot.state_timer = 1;
        slot.name_table_page = 1;
        force_speed(0, &mut slot, &c);
        assert!(!slot.behavior.facing_up);
    }

    #[test]
    fn try_becoming_active_negates_accel_even_when_l968b_bit5_blocks_speed_flip() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let windows = assets::en_accel_speed_window(0);
        let _ = windows;
        let mut chosen = None;
        'outer: for area in 0..5u8 {
            let attrs = assets::enemy_force_attribs(area);
            let facing = assets::enemy_facing(area);
            let choices = assets::enemy_movement_choices(area);
            let offsets = assets::enemy_movement_choice_offset(area);
            let window = assets::en_accel_speed_window(area);
            for enemy_type in 0..16u8 {
                let t = usize::from(enemy_type);
                if attrs[t] & 32 == 0 || facing[t] & 64 == 0 {
                    continue;
                }
                let base = usize::from(offsets[t]);
                let mask = choices[base];
                let mut mi = None;
                for pick in 0..=mask {
                    let idx = choices
                        .get(base + 1 + usize::from(pick))
                        .copied()
                        .unwrap_or(0);
                    let ax = window.get(20 + usize::from(idx)).copied().unwrap_or(0);
                    let sx = window.get(60 + usize::from(idx)).copied().unwrap_or(0);
                    if ax != 0 {
                        mi = Some((idx, ax, sx));
                        break;
                    }
                }
                if let Some((idx, ax, sx)) = mi {
                    chosen = Some((area, enemy_type, base, mask, idx, ax, sx));
                    break 'outer;
                }
            }
        }
        let (area, enemy_type, base, mask, _idx, ax, sx) =
            chosen.expect("attrs bit5 + facing bit6 + nonzero accel/speed combo");
        let layout_cell = layout;
        let mut rng = RngState::new();
        // pick a frame_count/random_number_1 pair that selects the found movement index? Use mask=0 if single.
        let mut c = context(&layout_cell, &mut rng);
        c.area = area;
        c.frame_count = 0;
        // Ensure the chosen index is selected by the choice table: re-check chosen mi.
        let choices = assets::enemy_movement_choices(area);
        let compile_ok = (0..=mask).any(|pick| {
            choices
                .get(base + 1 + usize::from(pick))
                .copied()
                .unwrap_or(0)
                == _idx
        });
        assert!(compile_ok);
        // Find random_number_1 whose pick yields _idx
        let pick_needed = (0..=mask)
            .find(|p| {
                choices
                    .get(base + 1 + usize::from(*p))
                    .copied()
                    .unwrap_or(0)
                    == _idx
            })
            .unwrap();
        rng.random_number_1 = pick_needed;
        let c2 = context(&layout_cell, &mut rng);
        let mut c = c2;
        c.area = area;
        c.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.enemy_type = enemy_type;
        slot.behavior = EnemyBehavior {
            activation_allowed: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.delay = 1;
        try_becoming_active(area, &mut slot, &c).unwrap();
        assert_eq!(slot.status, 2);
        assert_eq!(
            slot.accel_x,
            (ax as i8).wrapping_neg(),
            "accel flips regardless of L968B bit5"
        );
        assert_eq!(
            slot.speed_x, sx as i8,
            "speed stays when L968B bit5 blocks flip"
        );
    }

    #[test]
    fn force_speed_respects_bit_and_sets_facing() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.player_x = 10;
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.enemy_type = 0;
        slot.x = 50;
        slot.state_timer = 1;
        slot.speed_x = 0;
        slot.behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        }; // vertical? force_speed bit7 set means horizontal? table bit7 = axis; choose x axis via attribs?
           // Use type 0: attribs may not enable bit7 x-axis; just ensure y-axis facing bit2 is set.
        force_speed(2, &mut slot, &c);
        assert!(slot.behavior.facing_up, "y==player_y is under (carry set)");
        assert_eq!(slot.state_timer, assets::enemy_force_speed_delay(2)[0]);
    }

    #[test]
    fn distance_threshold_zero_does_not_clear() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut found = false;
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                if assets::enemy_distance_threshold(area)[usize::from(enemy_type)] != 0 {
                    continue;
                }
                found = true;
                let mut slot = EnemySlot::default();
                slot.enemy_type = enemy_type;
                slot.behavior = EnemyBehavior {
                    visible: true,
                    ..EnemyBehavior::default()
                };
                slot.x = 200;
                c.area = area;
                c.player_x = 0;
                distance_threshold(area, &mut slot, &c);
                assert!(
                    slot.behavior.activation_allowed && slot.behavior.target_in_range,
                    "threshold 0 leaves both range gates set"
                );
            }
        }
        assert!(found, "at least one enemy type has threshold 0");
    }

    #[test]
    fn distance_threshold_clears_low_bit_or_high_bit_by_threshold_bit7() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut found = 0u8;
        let mut tested = 0usize;
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                let thr = assets::enemy_distance_threshold(area)[usize::from(enemy_type)];
                if thr == 0 || (thr & 127) == 0 || (thr & 127) > 15 {
                    continue;
                }
                let bit = if thr & 128 != 0 { 8u8 } else { 16u8 };
                if found & bit != 0 {
                    continue;
                }
                found |= bit;
                tested += 1;
                let mut slot = EnemySlot::default();
                slot.enemy_type = enemy_type;
                slot.behavior = EnemyBehavior {
                    visible: true,
                    ..EnemyBehavior::default()
                };
                slot.x = 255;
                slot.name_table_page = 0;
                c.area = area;
                c.player_x = 0;
                c.player_name_table_page = 0;
                distance_threshold(area, &mut slot, &c);
                let gate = |behavior: EnemyBehavior| {
                    if thr & 128 != 0 {
                        behavior.activation_allowed
                    } else {
                        behavior.target_in_range
                    }
                };
                assert!(!gate(slot.behavior), "far enemy clears masked range gate");
                slot.behavior = EnemyBehavior {
                    visible: true,
                    ..EnemyBehavior::default()
                };
                slot.x = 0;
                distance_threshold(area, &mut slot, &c);
                assert!(gate(slot.behavior), "near enemy keeps masked range gate");
                if found == 12 {
                    break;
                }
            }
            if found == 12 {
                break;
            }
        }
        assert!(tested > 0, "expected at least one non-zero threshold type");
    }

    #[test]
    fn room_load_clear_is_integrated() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 0;
        let room = RoomState::load(0, 9, 12, 7, ScrollDirection::Right).unwrap();
        let mut pool = EnemyPool::new();
        pool.clear_for_room();
        pool.load_room_objects(&room, &mut c).unwrap();
        assert_eq!(pool.enemies[4].status, 1);
        assert_eq!(pool.enemies[5].status, 1);
        assert_eq!(pool.enemies[0].status, 0);
    }
}
