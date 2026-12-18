//! 敌人公共移动：加速积分与移动指令串解码、逐像素移动。
//!
//! 语义对应 `EnemyMove 07:F800` / `EnemyGetDelta...` / `EnemyMovementPtrs`；
//! 旧核心只作为行为线索，本实现不依赖 `game-core`。

use game_data::assets;

use super::state::EnemyRunError;
use super::state::EnemySlot;
use super::EnemyFrameContext;

fn delta_y_from_acceleration(slot: &mut EnemySlot) -> i8 {
    let accel = slot.accel_y;
    let mut sub = slot.union06;
    let mut sp = slot.speed_y;
    if accel >= 0 {
        let t = u16::from(sub) + u16::from(accel as u8);
        sub = t as u8;
        sp = sp.wrapping_add((t >> 8) as u8 as i8);
    } else {
        let a = (accel as u8).wrapping_neg();
        let t = i16::from(sub) - i16::from(a);
        sub = t as u8;
        if t < 0 {
            sp = sp.wrapping_sub(1);
        }
    }
    if i16::from(sp).abs() >= 14 {
        sub = 0;
        sp = if sp < 0 { -14 } else { 14 };
    }
    let (nsub, carry) = slot.subpixel_y.overflowing_add(sub);
    slot.subpixel_y = nsub;
    slot.union06 = sub;
    slot.speed_y = sp;
    sp.wrapping_add(i8::from(carry))
}

fn delta_x_from_acceleration(slot: &mut EnemySlot) -> i8 {
    let accel = slot.accel_x;
    let mut sub = slot.speed_subpixel_x;
    let t = u16::from(sub).wrapping_add(accel as i8 as i16 as u16);
    sub = t as u8;
    let mut sp = i16::from(slot.speed_x as i8).wrapping_add((t >> 8) as u8 as i8 as i16);
    let abs_pair = ((if sp < 0 { -sp } else { sp }) as u16) << 8 | u16::from(sub);
    if abs_pair >= (14u16 << 8) {
        sub = 0;
        sp = if sp < 0 { -14 } else { 14 };
    }
    let (nsub, carry) = slot.subpixel_x.overflowing_add(sub);
    slot.subpixel_x = nsub;
    slot.speed_subpixel_x = sub;
    slot.speed_x = sp as i8;
    (sp as i8).wrapping_add(i8::from(carry))
}

fn delta_y_sign_mag(speed: u8) -> i8 {
    let mag = i16::from((speed >> 4) & 7);
    let v = if speed & 128 != 0 { -mag } else { mag };
    v as i8
}

fn delta_x_packed(speed: u8) -> i8 {
    let mag = i16::from(speed & 7);
    let v = if speed & 8 != 0 { -mag } else { mag };
    v as i8
}

/// 取移动串中的一个 pair 解码 Δy/Δx 与指令指针/延迟；返回 `(dy, dx)`.
fn movement_string_delta(area: u8, slot: &mut EnemySlot, can_up: bool, can_down: bool) -> (i8, i8) {
    if slot.data05 & 32 != 0 {
        return (0, 0);
    }
    let facing = if slot.data05 & 128 != 0 {
        (slot.data05 >> 2) & 1
    } else {
        slot.data05 & 1
    };
    let rolled = slot.movement_index.wrapping_shl(1) | facing;
    let idx = usize::from(rolled.wrapping_shl(1));
    let ptrs = assets::enemy_movement_ptrs(area);
    let ptr_full = ptrs
        .get(idx..idx + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .unwrap_or(0);
    let str_base = assets::enemy_movement_string_base(area);
    let str_off = usize::from(ptr_full.wrapping_sub(str_base));
    let strings = assets::enemy_movement_strings(area);
    let mut ii = slot.movement_instruction();
    let mut dly = slot.delay;
    for _ in 0..16 {
        let op = strings
            .get(str_off + usize::from(ii))
            .copied()
            .unwrap_or(255);
        if op >= 240 {
            match op {
                250 => {
                    slot.data05 |= 32;
                    slot.set_movement_instruction(ii);
                    slot.delay = dly;
                    return (0, 0);
                }
                251 => {
                    slot.set_movement_instruction(ii);
                    slot.delay = dly;
                    return (0, 0);
                }
                252 => {
                    let ok = check_surface(slot.data1f, can_up, can_down, true);
                    if ok {
                        ii = ii.wrapping_sub(2);
                    } else {
                        ii = ii.wrapping_add(1);
                        slot.data1f = 0;
                    }
                    continue;
                }
                253 => {
                    ii = ii.wrapping_add(1);
                    slot.jump_displacement = 0;
                    continue;
                }
                254 => {
                    ii = ii.wrapping_sub(2);
                    if check_surface(slot.data1f, can_up, can_down, false) {
                        continue;
                    }
                    slot.set_movement_instruction(ii);
                    slot.delay = dly;
                    return (0, 0);
                }
                _ => {
                    ii = 0;
                    continue;
                }
            }
        }
        if op.wrapping_sub(dly) == 0 {
            dly = 0;
            ii = ii.wrapping_add(2);
            continue;
        }
        dly = dly.wrapping_add(1);
        let packed = strings
            .get(str_off + usize::from(ii) + 1)
            .copied()
            .unwrap_or(0);
        slot.delay = dly;
        slot.set_movement_instruction(ii);
        return (delta_y_sign_mag(packed), delta_x_packed(packed));
    }
    slot.delay = dly;
    slot.set_movement_instruction(ii);
    (0, 0)
}

fn check_surface(data1f: u8, can_up: bool, can_down: bool, fc: bool) -> bool {
    let check_up = data1f & 128 != 0;
    let check_down = data1f & 64 != 0;
    if !check_up && !check_down {
        return fc;
    }
    let mut ok = true;
    if check_up {
        ok &= can_up;
    }
    if check_down {
        ok &= can_down;
    }
    ok
}

fn apply_axis(
    slot: &mut EnemySlot,
    delta: i8,
    vertical: bool,
    ctx: &EnemyFrameContext<'_>,
) -> bool {
    if delta == 0 {
        return true;
    }
    let step: i16 = if delta < 0 { -1 } else { 1 };
    let mut remaining = i16::from(delta).abs();
    while remaining > 0 {
        let (nx, ny) = if vertical {
            (slot.x, (i16::from(slot.y) + step).rem_euclid(256) as u8)
        } else {
            ((i16::from(slot.x) + step).rem_euclid(256) as u8, slot.y)
        };
        if vertical {
            // 向上出上屏 / 向下越过底边按原版回绕规则处理失败。
            if (step < 0 && slot.y == 0) || (step > 0 && slot.y == 239) {
                return false;
            }
            let row = u16::from((ny.wrapping_sub(slot.radius_y)) >> 4);
            let col = u16::from(slot.x >> 4);
            if !ctx.layout.is_passable(col, row) {
                return false;
            }
        } else {
            let col = u16::from((nx.wrapping_add(slot.radius_x)) >> 4);
            let row = u16::from(slot.y >> 4);
            if !ctx.layout.is_passable(col, row) {
                return false;
            }
        }
        if vertical {
            slot.y = ny;
            let flag = if slot.data05 & 128 != 0 {
                if step > 0 {
                    1u8
                } else {
                    255u8
                }
            } else {
                0
            };
            slot.jump_displacement = slot.jump_displacement.wrapping_add(flag);
        } else {
            slot.x = nx;
            let flag = if slot.data05 & 128 != 0 {
                if step < 0 {
                    1u8
                } else {
                    255u8
                }
            } else {
                0
            };
            slot.jump_displacement = slot.jump_displacement.wrapping_add(flag);
        }
        remaining -= 1;
    }
    true
}

/// 公共移动 `EnemyMove 07:F800` 的语义实现。
pub fn enemy_move(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> Result<(), EnemyRunError> {
    if slot.data05 & 64 != 0 || slot.status != 2 {
        return Ok(());
    }
    if slot.data05 & 32 != 0 {
        return Ok(());
    }
    let flags = assets::enemy_facing(area)[usize::from(slot.enemy_type & 63)];
    let (dy, dx) = if flags & 64 != 0 {
        let dy = delta_y_from_acceleration(slot);
        let dx = delta_x_from_acceleration(slot);
        (dy, dx)
    } else {
        movement_string_delta(area, slot, true, true)
    };
    let _ = apply_axis(slot, dy, true, ctx);
    let _ = apply_axis(slot, dx, false, ctx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::state::RngState;
    use super::super::EnemyFrameContext;
    use super::*;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 32,
            rows: 32,
            cells: vec![
                RoomCell {
                    tile: TileRef {
                        tile: 200,
                        palette: 0
                    },
                    passable: true
                };
                32 * 32
            ],
            palette: 0,
        }
    }

    fn ctx<'a>(layout: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 0,
            room: 9,
            player_x: 128,
            player_y: 176,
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
    fn motion_gates_status_and_bit6() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.y = 100;
        slot.speed_y = 8;
        enemy_move(0, &mut slot, &c).unwrap();
        assert_eq!(slot.y, 100);
        slot.status = 2;
        slot.data05 = 64;
        enemy_move(0, &mut slot, &c).unwrap();
        assert_eq!(slot.y, 100);
    }

    #[test]
    fn acceleration_integrates_and_moves_one_pixel_after_16_ticks() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        // 找一个使用加速路径的 (area, type)
        let mut found = None;
        for area in 0..5u8 {
            for t in 0..16u8 {
                if assets::enemy_facing(area)[usize::from(t)] & 64 != 0 {
                    found = Some((area, t));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let (area, t) = found.expect("at least one accel enemy type");
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = t;
        slot.y = 100;
        slot.data05 = 128; // vertical axis
        slot.accel_y = 1;
        slot.speed_y = 0;
        // 子像素面：union06+accel 溢出使 speed_y+1，subpixel_y 进位给出本帧 Δ=1。
        slot.union06 = 255;
        slot.subpixel_y = 255;
        enemy_move(area, &mut slot, &c).unwrap();
        assert!(
            slot.y > 100,
            "acceleration should yield a pixel: {}",
            slot.y
        );
    }

    #[test]
    fn movement_string_paused_at_resting_bit() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.data05 = 32;
        slot.y = 50;
        slot.speed_y = 4;
        enemy_move(0, &mut slot, &c).unwrap();
        assert_eq!(slot.y, 50);
    }
}
