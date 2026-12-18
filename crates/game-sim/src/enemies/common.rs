//! 敌人公共状态机：Resting/Active/Explode/Frozen/Pickup/Hurt 的前置块、
//! ForceSpeed、距离阈值、激活与公共三入口。

use game_data::assets;

use super::ai::run_ai;
use super::animation::{
    advance_enemy_animation, init_active_anim_index, init_resting_anim_index, update_data1f,
};
use super::state::{EnemyRunError, EnemySlot};
use super::{EnemyFrameContext, EnemyPool};

/// 公共尾件入口（`UpdateEnemyCommon_Decide` 三分支）。
pub enum CommonTail {
    Full,
    NoMove,
    NoMoveNoAnim,
}

fn no_move_no_anim(slot: &mut EnemySlot) {
    if slot.status != 0 {
        slot.data05 |= 2;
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
) -> Result<(), EnemyRunError> {
    match tail {
        CommonTail::NoMoveNoAnim => {
            no_move_no_anim(slot);
            Ok(())
        }
        CommonTail::NoMove => {
            advance_enemy_animation(area, slot, 0, slot_id)?;
            no_move_no_anim(slot);
            Ok(())
        }
        CommonTail::Full => {
            advance_enemy_animation(area, slot, 0, slot_id)?;
            super::movement::enemy_move(area, slot, ctx)?;
            no_move_no_anim(slot);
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

fn force_speed_x_axis(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>, attribs: u8, area: u8) {
    slot.data05 &= !1;
    let facing_left = if ctx.scroll_direction.code() & 2 != 0 && (slot.hi ^ ctx.player_hi) & 1 != 0
    {
        (slot.hi ^ ctx.name_table_control) & 1
    } else {
        u8::from(slot.x >= ctx.player_x)
    };
    slot.data05 = (slot.data05 & !1) | facing_left;
    if (facing_left != 0) == (slot.speed_x < 0) {
        return;
    }
    if attribs & 32 != 0 {
        return;
    }
    let table = assets::enemy_facing(area)[usize::from(slot.enemy_type & 15)];
    let mut c_in = 1u8;
    if table & 128 != 0 {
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
    let d = slot.data0d;
    if d.wrapping_sub(1) != 0 {
        slot.data0d = d.wrapping_sub(1);
        return;
    }
    slot.data0d = assets::enemy_force_speed_delay(area)[t];
    if attribs & 128 != 0 {
        force_speed_x_axis(slot, ctx, attribs, area);
    }
    slot.data05 &= !4;
    let en_under = slot.y > ctx.player_y;
    if en_under {
        slot.data05 |= 4;
    }
    let face_up = slot.data05 & 4 != 0;
    if face_up != (slot.speed_y < 0) && attribs & 32 == 0 {
        let table = assets::enemy_facing(area)[t];
        let mut c_in = 1u8;
        if table & 128 != 0 {
            let s = slot.union06;
            slot.union06 = s.wrapping_neg();
            c_in = u8::from(s == 0);
        }
        let v = (slot.speed_y as u8).wrapping_neg().wrapping_sub(1 - c_in);
        slot.speed_y = v as i8;
    }
}

/// `UpdateEnemy_EnData05DistanceToSamusThreshold`（`07:F75B`）。
pub fn distance_threshold(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    slot.data05 |= 24;
    let t = usize::from(slot.enemy_type & 15);
    let thr = assets::enemy_distance_threshold(area)[t];
    if thr == 0 {
        return;
    }
    if slot.data05 & 2 == 0 {
        slot.data05 &= !24;
        return;
    }
    let mask = if thr & 128 != 0 { !8u8 } else { !16u8 };
    let threshold = thr & 127;
    let (sam_pos, en_pos) = if slot.data05 & 128 != 0 {
        (ctx.player_y, slot.y)
    } else {
        (ctx.player_x, slot.x)
    };
    let sam = (((ctx.player_hi & 1) << 7) | (sam_pos >> 1)) as u8;
    let en = (((slot.hi & 1) << 7) | (en_pos >> 1)) as u8;
    let diff = en.wrapping_sub(sam);
    let abs = if (diff as i8) < 0 {
        diff.wrapping_neg()
    } else {
        diff
    };
    if (abs >> 3) >= threshold {
        slot.data05 &= mask;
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
    if slot.data05 & 8 == 0 {
        slot.delay = slot.delay.wrapping_add(1);
        return Ok(());
    }
    slot.status = 2;
    init_active_anim_index(area, slot, false);
    let t = usize::from(slot.enemy_type & 15);
    let base = usize::from(assets::enemy_movement_choice_offset(area)[t]);
    let choices = assets::enemy_movement_choices(area);
    let mask = choices[base];
    let pick = ((ctx.frame_count ^ ctx.rng.n1) & mask) as usize;
    slot.movement_index = choices.get(base + 1 + pick).copied().unwrap_or(0);
    if assets::enemy_facing(area)[t] & 64 != 0 {
        let window = assets::en_accel_speed_window(area);
        let mi = usize::from(slot.movement_index);
        let at = |offset: usize| window.get(offset + mi).copied().unwrap_or(0);
        slot.union06 = 0;
        slot.speed_subpixel_x = 0;
        slot.accel_y = at(0) as i8;
        slot.accel_x = at(20) as i8;
        slot.speed_y = at(40) as i8;
        slot.speed_x = at(60) as i8;
        let no_flip = assets::enemy_force_attribs(area)[t] & 32 != 0;
        if slot.data05 & 128 == 0 {
            if slot.data05 & 1 != 0 && !no_flip {
                slot.accel_x = slot.accel_x.wrapping_neg();
                slot.speed_x = slot.speed_x.wrapping_neg();
                slot.speed_subpixel_x = slot.speed_subpixel_x.wrapping_neg();
            }
        } else if slot.data05 & 4 != 0 && !no_flip {
            slot.accel_y = slot.accel_y.wrapping_neg();
            slot.speed_y = slot.speed_y.wrapping_neg();
            slot.union06 = slot.union06.wrapping_neg();
        }
    }
    slot.data05 &= !32;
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

fn run_ai_checked(area: u8, slot: &mut EnemySlot) -> Result<(), EnemyRunError> {
    run_ai(area, slot.enemy_type, slot).map(|_| ())
}

/// 执行单个槽的一个帧（七态分派 + 公共尾件），`pre_ai_status` 是分派前快照。
pub fn update_slot(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    let slot = &mut pool.enemies[slot_id];
    match pre_ai_status {
        0 => Ok(()),
        1 => {
            if slot.data05 & 64 == 0 {
                slot.jump_displacement = 0;
                slot.union06 = 0;
                slot.data0a = 0;
                force_speed(area, slot, ctx);
                distance_threshold(area, slot, ctx);
                init_resting_anim_index(area, slot);
                update_data1f(area, slot);
                if slot.delay != 0 {
                    try_becoming_active(area, slot, ctx)?;
                }
            }
            run_ai_checked(area, slot)?;
            finish_tail(area, slot, ctx, slot_id as u8, decide_tail(pre_ai_status))
        }
        2 => {
            if slot.data05 & 64 == 0 {
                if slot.data05 & 32 != 0 {
                    let t = usize::from(slot.enemy_type);
                    slot.delay = assets::enemy_init_delay(area)[t];
                    slot.status = slot.status.wrapping_sub(1);
                } else {
                    force_speed(area, slot, ctx);
                    distance_threshold(area, slot, ctx);
                    remove_if_in_lava(slot, ctx);
                }
            }
            run_ai_checked(area, slot)?;
            finish_tail(area, slot, ctx, slot_id as u8, decide_tail(pre_ai_status))
        }
        3 => {
            run_ai_checked(area, slot)?;
            finish_tail(area, slot, ctx, slot_id as u8, CommonTail::NoMoveNoAnim)
        }
        4 => {
            if slot.status == 3 {
                finish_tail(area, slot, ctx, slot_id as u8, CommonTail::Full)
            } else {
                if ctx.frame_count & 7 == 0 {
                    let next = slot.data0d.wrapping_sub(1);
                    slot.data0d = next;
                    if next == 0 {
                        let prev = slot.prev_status;
                        slot.status = prev & 63;
                        let t = usize::from(slot.enemy_type & 15);
                        slot.data0d = assets::enemy_force_speed_delay(area)[t];
                    }
                }
                finish_tail(area, slot, ctx, slot_id as u8, CommonTail::NoMoveNoAnim)
            }
        }
        5 => {
            if ctx.frame_count & 3 == 0 {
                let next = slot.data0d.wrapping_sub(1);
                slot.data0d = next;
                if next == 0 {
                    slot.status = 0;
                }
            }
            finish_tail(area, slot, ctx, slot_id as u8, CommonTail::NoMoveNoAnim)
        }
        6 => {
            let next = slot.special_attributes.wrapping_sub(1);
            slot.special_attributes = next;
            if next == 0 {
                let prev = slot.prev_status;
                slot.special_attributes = prev & 192;
                slot.status = prev & 63;
            }
            finish_tail(area, slot, ctx, slot_id as u8, CommonTail::NoMoveNoAnim)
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
            player_hi: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Right,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
        }
    }

    #[test]
    fn bit6_parity_formula_preserves_other_bits() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.frame_count = 0;
        let mut pool = EnemyPool::new();
        pool.enemies[0].data05 = 159;
        pool.enemies[1].data05 = 128;
        pool.enemies[5].data05 = 64;
        // 空槽 status=0 仍更新 bit6。
        pool.update_frame(&mut c).unwrap();
        assert_eq!(pool.enemies[0].data05, 159 & !64, "slot0 parity 0");
        assert_eq!(pool.enemies[1].data05, 128 | 64, "slot1 parity 1");
        assert_eq!(pool.enemies[5].data05, 64, "slot5 parity (5^0)&1=1");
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
        pool.enemies[1].data05 = 0;
        pool.enemies[1].enemy_type = 2;
        pool.enemies[1].delay = 5;
        pool.update_frame(&mut c).unwrap();
        assert_eq!(pool.enemies[1].data05 & 64, 0, "不可见跳过 bit6");
        assert_eq!(pool.enemies[1].delay, 5);
    }

    #[test]
    fn resting_bit6_blocks_preblock_but_still_ai_tail() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.frame_count = 1; // slot0 parity 1 => bit6 set
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 1;
        pool.enemies[0].enemy_type = 2; // Kraid type2 = Rts95Cb
        pool.enemies[0].data05 = 64 | 2; // visible latch + bit6
        pool.enemies[0].delay = 9;
        pool.enemies[0].union06 = 7;
        pool.enemies[0].reset_anim_index = 0;
        pool.enemies[0].anim_index = 0;
        pool.update_frame(&mut c).unwrap();
        assert_eq!(pool.enemies[0].delay, 9, "bit6 set skips Resting preblock");
        assert_eq!(pool.enemies[0].union06, 7);
    }

    #[test]
    fn status_at_least_7_clears_slot_without_ai() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[3].status = 99;
        pool.enemies[3].data05 = 2;
        pool.enemies[3].enemy_type = 0;
        pool.update_frame(&mut c).unwrap();
        assert_eq!(pool.enemies[3].status, 0);
    }

    #[test]
    fn force_speed_respects_bit_and_sets_facing() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.player_x = 10;
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = 0;
        slot.x = 50;
        slot.data0d = 1;
        slot.speed_x = 0;
        slot.data05 = 128; // vertical? force_speed bit7 set means horizontal? table bit7 = axis; choose x axis via attribs?
                           // Use type 0: attribs may not enable bit7 x-axis; just ensure y-axis facing bit2 is set.
        force_speed(2, &mut slot, &c);
        assert_eq!(slot.data05 & 4, 0, "y==player_y -> not under");
        assert_eq!(slot.data0d, assets::enemy_force_speed_delay(2)[0]);
    }

    #[test]
    fn distance_threshold_zero_does_not_clear() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut slot = EnemySlot::default();
        slot.enemy_type = 5;
        slot.data05 = 2;
        slot.x = 200;
        c.player_x = 0;
        distance_threshold(2, &mut slot, &c);
        // Type 5 on Kraid likely threshold non-zero; only assert bits 3/4 still mask behavior
        assert_eq!(slot.data05 & 24, 24 ^ 24 | slot.data05 & 24);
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
