//! 敌人公共移动：加速积分、移动指令串、逐像素移动与失败处理器。
//!
//! 语义对应 `EnemyMove 07:F8058`、`EnemyGetDeltaY/X`、
//! `EnemyMoveOnePixel*` 与 `EnemyIfMoveFailed*`（`areas_common.asm`）。
//! 旧核心只作为线索；本实现不依赖 `game-core`。

use game_data::assets;

use super::state::{ContactResponse, EnemyBehavior, EnemyRunError, EnemySlot};
use super::EnemyFrameContext;

/// 单像素移动结果；`Wrapped` 对应原版 `$00=1`（屏幕边界回绕失败），
/// `Blocked` 对应 `$00=0`（瓦片阻挡）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnePixelOutcome {
    Moved,
    Blocked,
    Wrapped,
}

impl OnePixelOutcome {
    #[must_use]
    pub fn is_moved(self) -> bool {
        matches!(self, Self::Moved)
    }
}

fn first_bg_point_x(pos_x: u8, dist_x: u8, name_table_page: u8, scroll_dir: u8) -> (u8, u8) {
    let col = pos_x.wrapping_sub(dist_x);
    let negative = dist_x & 128 != 0;
    let borrow = pos_x < dist_x;
    let adjust = if negative { !borrow } else { borrow };
    if adjust && scroll_dir & 2 != 0 {
        (col, name_table_page ^ 1)
    } else {
        (col, name_table_page)
    }
}

fn first_bg_point_y(pos_y: u8, dist_y: u8, name_table_page: u8, scroll_dir: u8) -> (u8, u8) {
    let row = pos_y.wrapping_sub(dist_y);
    let negative = dist_y & 128 != 0;
    let borrow = pos_y < dist_y;
    let adjust = if negative {
        !borrow || row >= 240
    } else {
        borrow
    };
    if adjust {
        let row2 = if negative {
            row.wrapping_add(16)
        } else {
            row.wrapping_sub(16)
        };
        let name_table_page_2 = if scroll_dir & 2 == 0 {
            name_table_page ^ 1
        } else {
            name_table_page
        };
        (row2, name_table_page_2)
    } else {
        (row, name_table_page)
    }
}

fn next_point_y(row: u8, offset: u8, name_table_page: u8, scroll_dir: u8) -> (u8, u8) {
    let (r, carry) = row.overflowing_add(offset);
    if carry || r >= 240 {
        let r2 = r.wrapping_add(16);
        let name_table_page_2 = if scroll_dir & 2 == 0 {
            name_table_page ^ 1
        } else {
            name_table_page
        };
        (r2, name_table_page_2)
    } else {
        (r, name_table_page)
    }
}

fn next_point_x(col: u8, offset: u8, name_table_page: u8, scroll_dir: u8) -> (u8, u8) {
    let (c, carry) = col.overflowing_add(offset);
    if carry && scroll_dir & 2 != 0 {
        (c, name_table_page ^ 1)
    } else {
        (c, name_table_page)
    }
}

fn vertical_span_cols(x: u8, rx: u8) -> (u8, u32) {
    let left = x.wrapping_sub(rx);
    let left_rem = left & 7;
    let mut n: u32 = u32::from(left_rem != 0);
    let right_rem = 0u8.wrapping_sub(left_rem) & 7;
    let diameter = u16::from(rx) << 1;
    let (span0, borrow) = diameter.overflowing_sub(u16::from(right_rem));
    let span = if borrow { span0.wrapping_add(8) } else { span0 };
    n += u32::from(span >> 3);
    if span & 7 != 0 {
        n += 1;
    }
    (left, n)
}

fn horizontal_span_rows(y: u8, ry: u8) -> (u8, u32) {
    let top = y.wrapping_sub(ry);
    let top_rem = top & 7;
    let mut n: u32 = u32::from(top_rem != 0);
    let bottom_rem = 0u8.wrapping_sub(top_rem) & 7;
    let diameter = u16::from(ry) << 1;
    let (span0, borrow) = diameter.overflowing_sub(u16::from(bottom_rem));
    let span = if borrow { span0.wrapping_add(8) } else { span0 };
    n += u32::from(span >> 3);
    if span & 7 != 0 {
        n += 1;
    }
    (top, n)
}

fn collision_point_ok(ctx: &EnemyFrameContext<'_>, row: u8, col: u8, page: u8) -> bool {
    let layout = if page & 1 == ctx.active_layout_page & 1 {
        ctx.layout
    } else {
        ctx.other_layout.unwrap_or(ctx.layout)
    };
    layout.is_passable(u16::from(col >> 3), u16::from(row >> 3))
}

fn check_vertical(slot: &EnemySlot, ctx: &EnemyFrameContext<'_>, dist_y: u8) -> bool {
    if slot.radius_x == 0 {
        return true;
    }
    // EnemyCheckMoveVertical 在 CalculateFirstBGCollisionPoint 之后用
    // `(position_y - dist_y) & 7` 判断：非块界时直接返回“无碰撞”（carry set）。
    if slot.y.wrapping_sub(dist_y) & 7 != 0 {
        return true;
    }
    let sd = ctx.scroll_direction.code();
    let (mut row, name_table_page_0) = first_bg_point_y(slot.y, dist_y, slot.name_table_page, sd);
    let (_left, n) = vertical_span_cols(slot.x, slot.radius_x);
    let (mut col, mut hi_eff) = first_bg_point_x(slot.x, slot.radius_x, name_table_page_0, sd);
    for i in 0..n {
        if !collision_point_ok(ctx, row, col, hi_eff) {
            return false;
        }
        if i + 1 < n {
            let (r2, h2) = next_point_y(row, 0, hi_eff, sd);
            let (c2, h3) = next_point_x(col, 8, h2, sd);
            row = r2;
            col = c2;
            hi_eff = h3;
        }
    }
    true
}

fn check_horizontal(slot: &EnemySlot, ctx: &EnemyFrameContext<'_>, dist_x: u8) -> bool {
    if slot.radius_y == 0 {
        return true;
    }
    // CheckMoveHorizontal: `(position_x - dist_x) & 7 != 0` ⇒ 直接“无碰撞”。
    if slot.x.wrapping_sub(dist_x) & 7 != 0 {
        return true;
    }
    let sd = ctx.scroll_direction.code();
    let (col, name_table_page_0) = first_bg_point_x(slot.x, dist_x, slot.name_table_page, sd);
    let (mut row, mut hi_eff) = first_bg_point_y(slot.y, slot.radius_y, name_table_page_0, sd);
    let (_top, n) = horizontal_span_rows(slot.y, slot.radius_y);
    for i in 0..n {
        if !collision_point_ok(ctx, row, col, hi_eff) {
            return false;
        }
        if i + 1 < n {
            let (r2, h2) = next_point_y(row, 8, hi_eff, sd);
            let (_c2, h3) = next_point_x(col, 0, h2, sd);
            row = r2;
            hi_eff = h3;
        }
    }
    true
}

fn enemy_check_move_up(slot: &EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    check_vertical(slot, ctx, slot.radius_y.wrapping_add(8))
}

fn enemy_check_move_down(slot: &EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    check_vertical(slot, ctx, 0u8.wrapping_sub(slot.radius_y))
}

fn enemy_check_move_left(slot: &EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    check_horizontal(slot, ctx, slot.radius_x.wrapping_add(8))
}

fn enemy_check_move_right(slot: &EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    check_horizontal(slot, ctx, 0u8.wrapping_sub(slot.radius_x))
}

fn other_name_table_index(name_table_page: u8, ctrl: u8) -> u8 {
    (name_table_page ^ ctrl) & 1
}

/// `sec/clc + ror hi + ror lo`：16 位右移一位，`carry_in` 补进 hi 的 bit7，
/// hi 的 bit0 补进 lo 的 bit7（`EnemyIfMoveFailedUp/Down` 的 `$80D8`/`$810F`）。
fn ror16(high_byte: u8, low_byte: u8, carry_in: bool) -> (u8, u8) {
    let value = ((high_byte as u16) << 8) | u16::from(low_byte);
    let rotated = (value >> 1) | if carry_in { 1u16 << 15 } else { 0 };
    ((rotated >> 8) as u8, rotated as u8)
}

fn neg16(high_byte: u8, low_byte: u8) -> (u8, u8) {
    let new_low_byte = 0u8.wrapping_sub(low_byte);
    let borrow = u8::from(low_byte != 0);
    let new_high_byte = 0u8.wrapping_sub(high_byte).wrapping_sub(borrow);
    (new_high_byte, new_low_byte)
}

fn bounce_vertical(slot: &mut EnemySlot, facing_bits: u8, force_attributes: u8) {
    if force_attributes & 32 != 0 {
        return;
    }
    slot.behavior.facing_up = !slot.behavior.facing_up;
    slot.accel_y = slot.accel_y.wrapping_neg();
    if force_attributes & 32 != 0 {
        return;
    }
    if facing_bits & 64 != 0 {
        let (high_byte, low_byte) = neg16(slot.speed_y as u8, slot.speed_subpixel_y());
        slot.speed_y = high_byte as i8;
        slot.set_speed_subpixel_y(low_byte);
    } else {
        slot.speed_y = (slot.speed_y as u8).wrapping_neg() as i8;
    }
}

fn bounce_horizontal(slot: &mut EnemySlot, facing_bits: u8, force_attributes: u8) {
    if force_attributes & 32 != 0 {
        return;
    }
    slot.behavior.facing_left = !slot.behavior.facing_left;
    slot.accel_x = slot.accel_x.wrapping_neg();
    if force_attributes & 32 != 0 {
        return;
    }
    if facing_bits & 64 != 0 {
        let (high_byte, low_byte) = neg16(slot.speed_x as u8, slot.speed_subpixel_x);
        slot.speed_x = high_byte as i8;
        slot.speed_subpixel_x = low_byte;
    } else {
        slot.speed_x = (slot.speed_x as u8).wrapping_neg() as i8;
    }
}

fn move_failed_vertical(slot: &mut EnemySlot, up: bool, facing_bits: u8, force_attributes: u8) {
    if slot.behavior.vertical_facing_axis {
        bounce_vertical(slot, facing_bits, force_attributes);
        return;
    }
    if facing_bits & 64 == 0 {
        if facing_bits & 2 != 0 {
            slot.behavior.facing_up = !slot.behavior.facing_up;
        }
        return;
    }
    if slot.contact_response.is_bounce() {
        bounce_vertical(slot, facing_bits, force_attributes);
        return;
    }
    if slot.contact_response.rests_on_lower_or_right() {
        if up {
            let (high_byte, low_byte) = ror16(slot.speed_y as u8, slot.speed_subpixel_y(), true);
            slot.speed_y = high_byte as i8;
            slot.set_speed_subpixel_y(low_byte);
        } else {
            slot.behavior.rest_requested = true;
            slot.accel_y = 0;
            if facing_bits & 2 != 0 {
                slot.behavior.facing_up = !slot.behavior.facing_up;
            }
        }
        return;
    }
    if up {
        slot.behavior.rest_requested = true;
        slot.accel_y = 0;
        slot.speed_y = 0;
        slot.set_speed_subpixel_y(0);
    } else {
        let (high_byte, low_byte) = ror16(slot.speed_y as u8, slot.speed_subpixel_y(), false);
        slot.speed_y = high_byte as i8;
        slot.set_speed_subpixel_y(low_byte);
    }
}

fn move_failed_horizontal(
    slot: &mut EnemySlot,
    right: bool,
    facing_bits: u8,
    force_attributes: u8,
) {
    if facing_bits & 64 == 0 {
        if facing_bits & 1 != 0 {
            slot.behavior.facing_left = !slot.behavior.facing_left;
        }
        return;
    }
    if !slot.behavior.vertical_facing_axis {
        bounce_horizontal(slot, facing_bits, force_attributes);
        return;
    }
    if slot.contact_response.is_bounce() {
        bounce_horizontal(slot, facing_bits, force_attributes);
        return;
    }
    if slot.contact_response.rests_on_lower_or_right() {
        if right {
            slot.behavior.rest_requested = true;
            slot.accel_x = 0;
        } else {
            let (high_byte, low_byte) = ror16(slot.speed_x as u8, slot.speed_subpixel_x, true);
            slot.speed_x = high_byte as i8;
            slot.speed_subpixel_x = low_byte;
        }
        return;
    }
    if right {
        let (high_byte, low_byte) = ror16(slot.speed_x as u8, slot.speed_subpixel_x, false);
        slot.speed_x = high_byte as i8;
        slot.speed_subpixel_x = low_byte;
    } else {
        slot.behavior.rest_requested = true;
        slot.accel_x = 0;
        slot.speed_x = 0;
        slot.speed_subpixel_x = 0;
    }
}

pub fn delta_y_from_acceleration(slot: &mut EnemySlot) -> i8 {
    let accel = slot.accel_y;
    let mut sub = slot.speed_subpixel_y();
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
    slot.set_speed_subpixel_y(sub);
    slot.speed_y = sp;
    sp.wrapping_add(i8::from(carry))
}

pub fn delta_x_from_acceleration(slot: &mut EnemySlot) -> i8 {
    let accel = slot.accel_x;
    let mut sub = slot.speed_subpixel_x;
    let t = u16::from(sub).wrapping_add(accel as i8 as i16 as u16);
    sub = t as u8;
    let mut sp = i16::from(slot.speed_x).wrapping_add((t >> 8) as u8 as i8 as i16);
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

/// Kraid 手部弹体（Lint/Nail）的 `EnemyGetDeltaY/X` 语义。
///
/// 与 `enemy_move` 的指令推进相同，但只返回该帧的 `(dy, dx)`，不逐像素施移。
pub(crate) fn movement_delta_for_slot(area: u8, slot: &mut EnemySlot) -> (i8, i8) {
    if slot.behavior.rest_requested {
        return (0, 0);
    }
    let bytes = movement_string(area, slot);
    let mut ii = slot.movement_instruction();
    let mut dly = slot.delay;
    for _ in 0..16 {
        let op = bytes.get(usize::from(ii)).copied().unwrap_or(255);
        if op >= 240 {
            if op == 255 {
                ii = 0;
                continue;
            }
            return (0, 0);
        }
        if op == dly {
            dly = 0;
            ii = ii.wrapping_add(2);
            slot.delay = dly;
            slot.set_movement_instruction(ii);
            continue;
        }
        dly = dly.wrapping_add(1);
        let packed = bytes.get(usize::from(ii) + 1).copied().unwrap_or(0);
        slot.delay = dly;
        slot.set_movement_instruction(ii);
        return (delta_y_sign_mag(packed), delta_x_packed(packed));
    }
    (0, 0)
}

fn movement_string(area: u8, slot: &EnemySlot) -> &'static [u8] {
    let facing = slot.behavior.facing();
    let rolled = slot.movement_index.wrapping_shl(1) | facing;
    let idx = usize::from(rolled.wrapping_shl(1));
    let ptrs = assets::enemy_movement_ptrs(area);
    let ptr_full = ptrs
        .get(idx..idx + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .unwrap_or(0);
    let base = assets::enemy_movement_string_base(area);
    let off = usize::from(ptr_full.wrapping_sub(base));
    assets::enemy_movement_strings(area)
        .get(off..)
        .unwrap_or(&[])
}

fn enemy_facing_bits(area: u8, slot: &EnemySlot) -> u8 {
    assets::enemy_facing(area)
        .get(usize::from(slot.enemy_type & 63))
        .copied()
        .unwrap_or(0)
}

fn enemy_force_attributes(area: u8, slot: &EnemySlot) -> u8 {
    assets::enemy_force_attribs(area)
        .get(usize::from(slot.enemy_type & 15))
        .copied()
        .unwrap_or(0)
}

/// 解码移动串的 Y 方向指令；返回 `(dy, skip_all)`。
/// `skip_all=true` 对应 string opcode 251 的双 RTS（跳过 X 轴与公共尾件）。
fn decode_y_string(
    slot: &mut EnemySlot,
    bytes: &[u8],
    can_up: bool,
    can_down: bool,
    force_attributes: u8,
) -> (i8, bool) {
    let mut ii = slot.movement_instruction();
    let mut dly = slot.delay;
    for _ in 0..16 {
        let op = bytes.get(usize::from(ii)).copied().unwrap_or(255);
        if op < 240 {
            if op.wrapping_sub(dly) == 0 {
                dly = 0;
                ii = ii.wrapping_add(2);
                slot.delay = dly;
                slot.set_movement_instruction(ii);
                continue;
            }
            dly = dly.wrapping_add(1);
            let packed = bytes.get(usize::from(ii) + 1).copied().unwrap_or(0);
            slot.delay = dly;
            slot.set_movement_instruction(ii);
            return (delta_y_sign_mag(packed), false);
        }
        match op {
            250 => {
                slot.behavior.rest_requested = true;
                slot.accel_y = 0;
                return (0, false);
            }
            251 => return (0, true),
            252 => {
                let ok = if slot.contact_response.rests_on_upper_or_left() {
                    can_up
                } else if slot.contact_response.is_bounce() {
                    true
                } else {
                    can_down
                };
                if ok {
                    ii = ii.wrapping_sub(2);
                } else {
                    ii = ii.wrapping_add(1);
                    slot.contact_response = ContactResponse::default();
                }
                slot.set_movement_instruction(ii);
                continue;
            }
            253 => {
                ii = ii.wrapping_add(1);
                slot.jump_displacement = 0;
                slot.set_movement_instruction(ii);
                continue;
            }
            254 => {
                ii = ii.wrapping_sub(2);
                slot.set_movement_instruction(ii);
                let ok = if slot.contact_response.rests_on_upper_or_left() {
                    can_up
                } else if slot.contact_response.is_bounce() {
                    false
                } else {
                    can_down
                };
                if ok {
                    continue;
                }
                if force_attributes & 32 != 0 {
                    let previous = slot.behavior;
                    slot.behavior = EnemyBehavior {
                        facing_left: !previous.facing_left || force_attributes & 1 != 0,
                        visible: previous.visible || force_attributes & 2 != 0,
                        facing_up: !previous.facing_up || force_attributes & 4 != 0,
                        activation_allowed: previous.activation_allowed
                            || force_attributes & 8 != 0,
                        target_in_range: previous.target_in_range || force_attributes & 16 != 0,
                        rest_requested: false,
                        half_rate_skip: false,
                        vertical_facing_axis: false,
                    };
                }
                slot.behavior.rest_requested = true;
                slot.accel_y = 0;
                return (0, false);
            }
            _ => {
                ii = 0;
                slot.set_movement_instruction(ii);
                continue;
            }
        }
    }
    slot.delay = dly;
    slot.set_movement_instruction(ii);
    (0, false)
}

pub fn enemy_move_one_pixel_up(
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> OnePixelOutcome {
    let y = slot.y;
    if y.wrapping_sub(slot.radius_y) & 7 == 0 && !enemy_check_move_up(slot, ctx) {
        return OnePixelOutcome::Blocked;
    }
    if y == 0 {
        if ctx.scroll_direction.code() < 2 {
            if ctx.scroll_y == 0 {
                return OnePixelOutcome::Wrapped;
            }
            if other_name_table_index(slot.name_table_page, ctx.name_table_control) == 0 {
                return OnePixelOutcome::Wrapped;
            }
            slot.name_table_page ^= 1;
        }
        slot.y = 239;
    } else {
        slot.y = y.wrapping_sub(1);
    }
    if slot.y == slot.radius_y {
        let ok = ctx.scroll_y != 0
            && other_name_table_index(slot.name_table_page, ctx.name_table_control) != 0;
        if !ok {
            slot.y = y;
            return OnePixelOutcome::Wrapped;
        }
    }
    if !slot.behavior.vertical_facing_axis {
        slot.jump_displacement = slot.jump_displacement.wrapping_add(1);
    }
    OnePixelOutcome::Moved
}

pub fn enemy_move_one_pixel_down(
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> OnePixelOutcome {
    let y = slot.y;
    if y.wrapping_add(slot.radius_y) & 7 == 0 && !enemy_check_move_down(slot, ctx) {
        return OnePixelOutcome::Blocked;
    }
    if y == 239 {
        if ctx.scroll_direction.code() < 2 {
            if ctx.scroll_y == 0 {
                return OnePixelOutcome::Wrapped;
            }
            if other_name_table_index(slot.name_table_page, ctx.name_table_control) != 0 {
                return OnePixelOutcome::Wrapped;
            }
            slot.name_table_page ^= 1;
        }
        slot.y = 0;
    } else {
        slot.y = y.wrapping_add(1);
    }
    if slot.y.wrapping_add(slot.radius_y) == 239 {
        let ok = ctx.scroll_y != 0
            && other_name_table_index(slot.name_table_page, ctx.name_table_control) == 0;
        if !ok {
            slot.y = y;
            return OnePixelOutcome::Wrapped;
        }
    }
    if !slot.behavior.vertical_facing_axis {
        slot.jump_displacement = slot.jump_displacement.wrapping_sub(1);
    }
    OnePixelOutcome::Moved
}

pub fn enemy_move_one_pixel_left(
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> OnePixelOutcome {
    let x = slot.x;
    if x.wrapping_sub(slot.radius_x) & 7 == 0 && !enemy_check_move_left(slot, ctx) {
        return OnePixelOutcome::Blocked;
    }
    if x == 0 && ctx.scroll_direction.code() >= 2 {
        if ctx.scroll_x == 0 {
            return OnePixelOutcome::Wrapped;
        }
        if other_name_table_index(slot.name_table_page, ctx.name_table_control) == 0 {
            return OnePixelOutcome::Wrapped;
        }
        slot.name_table_page ^= 1;
    }
    let next_x = x.wrapping_sub(1);
    slot.x = next_x;
    if next_x == slot.radius_x {
        let ok = ctx.scroll_x != 0
            && other_name_table_index(slot.name_table_page, ctx.name_table_control) != 0;
        if !ok {
            slot.x = x;
            return OnePixelOutcome::Wrapped;
        }
    }
    if slot.behavior.vertical_facing_axis {
        slot.jump_displacement = slot.jump_displacement.wrapping_add(1);
    }
    OnePixelOutcome::Moved
}

pub fn enemy_move_one_pixel_right(
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> OnePixelOutcome {
    let x = slot.x;
    if x.wrapping_add(slot.radius_x) & 7 == 0 && !enemy_check_move_right(slot, ctx) {
        return OnePixelOutcome::Blocked;
    }
    let next_x = x.wrapping_add(1);
    slot.x = next_x;
    if next_x == 0 && ctx.scroll_direction.code() >= 2 {
        if ctx.scroll_x == 0
            || other_name_table_index(slot.name_table_page, ctx.name_table_control) != 0
        {
            slot.x = x;
            return OnePixelOutcome::Wrapped;
        }
        slot.name_table_page ^= 1;
    }
    if next_x.wrapping_add(slot.radius_x) == 255 {
        let ok = ctx.scroll_x != 0
            && other_name_table_index(slot.name_table_page, ctx.name_table_control) == 0;
        if !ok {
            slot.x = x;
            return OnePixelOutcome::Wrapped;
        }
    }
    if slot.behavior.vertical_facing_axis {
        slot.jump_displacement = slot.jump_displacement.wrapping_sub(1);
    }
    OnePixelOutcome::Moved
}

fn apply_axis(
    area: u8,
    slot: &mut EnemySlot,
    delta: i8,
    vertical: bool,
    ctx: &EnemyFrameContext<'_>,
) {
    let facing_bits = enemy_facing_bits(area, slot);
    let force_attributes = enemy_force_attributes(area, slot);
    let qty = delta.unsigned_abs();
    for _ in 0..qty {
        let outcome = match (vertical, delta < 0) {
            (true, true) => enemy_move_one_pixel_up(slot, ctx),
            (true, false) => enemy_move_one_pixel_down(slot, ctx),
            (false, true) => enemy_move_one_pixel_left(slot, ctx),
            (false, false) => enemy_move_one_pixel_right(slot, ctx),
        };
        if !outcome.is_moved() {
            if vertical {
                move_failed_vertical(slot, delta < 0, facing_bits, force_attributes);
            } else {
                move_failed_horizontal(slot, delta > 0, facing_bits, force_attributes);
            }
            break;
        }
    }
}

/// `ApplySpeedToPosition 07:FD8F` 的拆分版本：只计算 `(ok, ny, nx, name_table_page)`，不写回槽。
#[must_use]
pub fn apply_speed_to_position_parts(
    slot: &EnemySlot,
    dy: i8,
    dx: i8,
    ctx: &EnemyFrameContext<'_>,
) -> (bool, u8, u8, u8) {
    let horizontal = ctx.scroll_direction.code() & 2 != 0;
    let mut name_table_page = slot.name_table_page;
    let mut ny = slot.y;
    let mut nx = slot.x;
    if dy != 0 {
        let (v, carry) = slot.y.overflowing_add(dy as u8);
        if dy > 0 {
            if carry || v >= 240 {
                let adjusted = v.wrapping_add(16);
                if horizontal {
                    // 失败轴不写回 Temp：保留原 y 与 name_table_page。
                    return (false, ny, nx, name_table_page);
                }
                ny = adjusted;
                name_table_page = name_table_page.wrapping_add(1);
            } else {
                ny = v;
            }
        } else if !carry {
            let adjusted = v.wrapping_sub(16);
            if horizontal {
                return (false, ny, nx, name_table_page);
            }
            ny = adjusted;
            name_table_page = name_table_page.wrapping_add(1);
        } else {
            ny = v;
        }
    }
    if dx != 0 {
        let (v, carry) = slot.x.overflowing_add(dx as u8);
        if dx > 0 {
            if carry {
                if !horizontal {
                    // 失败轴不写回 Temp：保留原 x，但保留成功 Y 轴的 ny/name_table_page。
                    return (false, ny, nx, name_table_page);
                }
                nx = v;
                name_table_page = name_table_page.wrapping_add(1);
            } else {
                nx = v;
            }
        } else if !carry {
            if !horizontal {
                return (false, ny, nx, name_table_page);
            }
            nx = v;
            name_table_page = name_table_page.wrapping_add(1);
        } else {
            nx = v;
        }
    }
    (true, ny, nx, name_table_page)
}

/// `ApplySpeedToPosition 07:FD8F`：成功时一次性写回坐标与名表，失败不写回。
pub fn apply_speed_to_position(
    slot: &mut EnemySlot,
    dy: i8,
    dx: i8,
    ctx: &EnemyFrameContext<'_>,
) -> bool {
    let (ok, ny, nx, name_table_page) = apply_speed_to_position_parts(slot, dy, dx, ctx);
    if ok {
        slot.y = ny;
        slot.x = nx;
        // `LoadEnemyPositionFromTemp 07:FA49` 写回前 `and #$01`（Temp0B 的 inc 可到 2）。
        slot.name_table_page = name_table_page & 1;
    }
    ok
}

/// 公共移动 `EnemyMove 07:F8058` 的语义实现。
/// 返回 `false` 表示 0xFB 双 RTS 语义：调用方必须跳过公共尾件。
pub fn enemy_move(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> Result<bool, EnemyRunError> {
    if slot.behavior.half_rate_skip || slot.status != 2 {
        return Ok(true);
    }
    let flags = enemy_facing_bits(area, slot);
    let (dy, dx) = if flags & 64 != 0 {
        let dy = delta_y_from_acceleration(slot);
        let dx = delta_x_from_acceleration(slot);
        (dy, dx)
    } else if slot.behavior.rest_requested {
        // EnemyGetDeltaY/X 在读取 movement pointer 之前先检查 bit5：置位时两轴
        // 位移均为 0，且不推进指令/延迟（触发 Resting 的帧即不再移动）。
        (0, 0)
    } else {
        let bytes = movement_string(area, slot);
        let can_up = enemy_check_move_up(slot, ctx);
        let can_down = enemy_check_move_down(slot, ctx);
        let force_attributes = enemy_force_attributes(area, slot);
        let (dy, skip_all) = decode_y_string(slot, bytes, can_up, can_down, force_attributes);
        if skip_all {
            return Ok(false);
        }
        let packed = bytes
            .get(usize::from(slot.movement_instruction()) + 1)
            .copied()
            .unwrap_or(0);
        (dy, delta_x_packed(packed))
    };
    if dy != 0 {
        apply_axis(area, slot, dy, true, ctx);
    }
    if dx != 0 {
        apply_axis(area, slot, dx, false, ctx);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::super::state::RngState;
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
                    passable: true,
                };
                32 * 32
            ],
            palette: 0,
        }
    }

    fn ctx<'a>(lay: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 0,
            room: 9,
            player_x: 128,
            player_y: 176,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Right,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout: lay,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        }
    }

    #[test]
    fn motion_gates_status_and_bit6_but_not_bit5_for_accel() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut found = None;
        for area in 0..5u8 {
            for t in 0..64u8 {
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
        slot.speed_y = 4;
        slot.behavior = EnemyBehavior {
            rest_requested: true,
            ..EnemyBehavior::default()
        }; // bit5 置：只影响串路径，加速型仍移动
        enemy_move(area, &mut slot, &c).unwrap();
        assert_ne!(slot.y, 100, "bit5 must not block acceleration movement");
    }

    #[test]
    fn acceleration_integrates_and_moves_one_pixel_after_16_ticks() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut found = None;
        for area in 0..5u8 {
            for t in 0..64u8 {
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
        slot.behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        };
        slot.accel_y = 1;
        slot.speed_y = 0;
        slot.set_speed_subpixel_y(255);
        slot.subpixel_y = 255;
        enemy_move(area, &mut slot, &c).unwrap();
        assert!(slot.y > 100);
    }

    #[test]
    fn string_pair_delay_and_packed_delta() {
        let mut slot = EnemySlot::default();
        let bytes = [2u8, 17];
        let (dy, skip) = decode_y_string(&mut slot, &bytes, true, true, 0);
        assert_eq!((dy, skip), (1, false));
        assert_eq!(slot.delay, 1);
        assert_eq!(slot.movement_instruction(), 0);
        let (dy2, _) = decode_y_string(&mut slot, &bytes, true, true, 0);
        assert_eq!(dy2, 1);
        assert_eq!(slot.delay, 2);
    }

    #[test]
    fn string_fa_triggers_resting_and_clears_accel_y_without_moving_pointer() {
        let mut slot = EnemySlot::default();
        slot.delay = 5;
        slot.set_movement_instruction(0);
        slot.accel_y = 9;
        let bytes = [250u8];
        let out = decode_y_string(&mut slot, &bytes, true, true, 0);
        assert_eq!(out, (0, false));
        assert!(slot.behavior.rest_requested);
        assert_eq!(slot.accel_y, 0);
        assert_eq!(slot.delay, 5);
        assert_eq!(slot.movement_instruction(), 0);
    }

    #[test]
    fn string_fb_returns_skip_tail_flag() {
        let mut slot = EnemySlot::default();
        let bytes = [251u8];
        let out = decode_y_string(&mut slot, &bytes, true, true, 0);
        assert_eq!(out, (0, true));
    }

    #[test]
    fn string_fc_repeats_previous_pair_and_updates_instruction() {
        let mut slot = EnemySlot::default();
        slot.set_movement_instruction(2);
        slot.delay = 0;
        let bytes = [2u8, 17, 252];
        let (dy, skip) = decode_y_string(&mut slot, &bytes, true, true, 0);
        assert_eq!((dy, skip), (1, false));
        assert_eq!(slot.delay, 1);
        assert_eq!(slot.movement_instruction(), 0);
    }

    #[test]
    fn string_fe_failure_applies_force_attributes_mask_and_triggers_resting() {
        let mut slot = EnemySlot::default();
        slot.set_movement_instruction(2);
        slot.contact_response = ContactResponse::from_byte(128);
        slot.behavior = EnemyBehavior {
            activation_allowed: true,
            ..EnemyBehavior::default()
        };
        slot.accel_y = 7;
        let bytes = [0u8, 0, 254];
        let (dy, skip) = decode_y_string(&mut slot, &bytes, false, false, 32);
        assert_eq!((dy, skip), (0, false));
        assert_eq!(slot.movement_instruction(), 0);
        assert_eq!(slot.accel_y, 0);
        assert!(slot.contact_response.rests_on_upper_or_left());
        assert_eq!(
            slot.behavior,
            EnemyBehavior {
                facing_left: true,
                facing_up: true,
                activation_allowed: true,
                rest_requested: true,
                ..EnemyBehavior::default()
            }
        );
    }

    #[test]
    fn string_ff_restarts_from_zero() {
        let mut slot = EnemySlot::default();
        slot.set_movement_instruction(2);
        slot.delay = 0;
        let bytes = [2u8, 17, 255];
        let (dy, _) = decode_y_string(&mut slot, &bytes, true, true, 0);
        assert_eq!(dy, 1);
        assert_eq!(slot.movement_instruction(), 0);
    }

    #[test]
    fn one_pixel_up_wraps_and_switches_nametable_when_vertical_scroll_allows() {
        let lay = layout();
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        c.scroll_direction = ScrollDirection::Up;
        c.scroll_y = 10;
        c.name_table_control = 1;
        let mut slot = EnemySlot::default();
        slot.y = 0;
        slot.name_table_page = 0;
        slot.behavior = EnemyBehavior::default();
        assert_eq!(
            enemy_move_one_pixel_up(&mut slot, &c),
            OnePixelOutcome::Moved
        );
        assert_eq!(slot.y, 239);
        assert_eq!(slot.name_table_page, 1);
        assert_eq!(slot.jump_displacement, 1);
    }

    #[test]
    fn one_pixel_down_wraps_in_horizontal_room_without_name_table_shift() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut slot = EnemySlot::default();
        slot.y = 239;
        slot.name_table_page = 1;
        slot.behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        };
        assert_eq!(
            enemy_move_one_pixel_down(&mut slot, &c),
            OnePixelOutcome::Moved
        );
        assert_eq!(slot.y, 0);
        assert_eq!(slot.name_table_page, 1);
        assert_eq!(slot.jump_displacement, 0);
    }

    #[test]
    fn one_pixel_left_rolls_back_when_same_nametable_blocks_edge() {
        let lay = layout();
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        c.scroll_x = 40;
        c.name_table_control = 1;
        let mut slot = EnemySlot::default();
        slot.x = 9;
        slot.radius_x = 8;
        slot.name_table_page = 1;
        assert_eq!(
            enemy_move_one_pixel_left(&mut slot, &c),
            OnePixelOutcome::Wrapped
        );
        assert_eq!(slot.x, 9);
    }

    #[test]
    fn one_pixel_left_switches_nametable_and_wraps() {
        let lay = layout();
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        c.scroll_x = 40;
        c.name_table_control = 1;
        let mut slot = EnemySlot::default();
        slot.x = 0;
        slot.radius_x = 0;
        slot.name_table_page = 0;
        assert_eq!(
            enemy_move_one_pixel_left(&mut slot, &c),
            OnePixelOutcome::Moved
        );
        assert_eq!(slot.x, 255);
        assert_eq!(slot.name_table_page, 1);
    }

    #[test]
    fn one_pixel_right_rolls_back_on_wrap_with_different_nametable() {
        let lay = layout();
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        c.scroll_x = 40;
        c.name_table_control = 1;
        let mut slot = EnemySlot::default();
        slot.x = 255;
        slot.name_table_page = 0;
        assert_eq!(
            enemy_move_one_pixel_right(&mut slot, &c),
            OnePixelOutcome::Wrapped
        );
        assert_eq!(slot.x, 255);
        assert_eq!(slot.name_table_page, 0);
    }

    #[test]
    fn failed_vertical_half_speed_uses_sec_ror_and_clears_accel_on_rest() {
        let mut slot = EnemySlot::default();
        slot.contact_response = ContactResponse::from_byte(64);
        slot.behavior = EnemyBehavior::default();
        slot.speed_y = 16;
        slot.set_speed_subpixel_y(64);
        move_failed_vertical(&mut slot, true, 64, 0);
        // `sec; ror speedY; ror speedSubPixelY`：0x1040 → 0x8820（carry 补进高字节 bit7，
        // 高字节 bit0 补进低字节 bit7）。
        assert_eq!(slot.speed_y, -120);
        assert_eq!(slot.speed_subpixel_y(), 32);

        // `clc; ror speedY; ror speedSubPixelY`：1.0 → 0.5 的高字节 0、低字节 0x80。
        let mut slot = EnemySlot::default();
        slot.contact_response = ContactResponse::from_byte(192);
        slot.speed_y = 1;
        slot.set_speed_subpixel_y(0);
        move_failed_vertical(&mut slot, false, 64, 0);
        assert_eq!(slot.speed_y, 0);
        assert_eq!(slot.speed_subpixel_y(), 128);

        let mut slot = EnemySlot::default();
        slot.contact_response = ContactResponse::from_byte(64);
        slot.accel_y = 7;
        slot.speed_y = 7;
        move_failed_vertical(&mut slot, false, 66, 0);
        assert!(slot.behavior.rest_requested);
        assert!(slot.behavior.facing_up);
        assert_eq!(slot.accel_y, 0);
        assert_eq!(slot.speed_y, 7);
    }

    #[test]
    fn failed_vertical_string_flips_only_when_table_bit1_set() {
        let mut slot = EnemySlot::default();
        slot.behavior = EnemyBehavior::default();
        move_failed_vertical(&mut slot, true, 2, 0);
        assert!(slot.behavior.facing_up);
    }

    #[test]
    fn bounce_negates_accel_and_16bit_speed_unless_force_attributes_bit5_blocks() {
        let mut slot = EnemySlot::default();
        slot.behavior = EnemyBehavior::default();
        slot.accel_y = -4;
        slot.set_speed_subpixel_y(16);
        slot.speed_y = 32;
        bounce_vertical(&mut slot, 64, 0);
        assert!(slot.behavior.facing_up);
        assert_eq!(slot.accel_y, 4);
        assert_eq!(slot.speed_y as u8, 223);
        assert_eq!(slot.speed_subpixel_y(), 240);

        let mut slot = EnemySlot::default();
        slot.accel_y = -4;
        slot.speed_y = 32;
        bounce_vertical(&mut slot, 64, 32);
        assert_eq!(slot.accel_y, -4);
        assert_eq!(slot.speed_y, 32);
        assert_eq!(slot.behavior, EnemyBehavior::default());
    }

    #[test]
    fn right_failure_vertical_face_rests_and_clears_accel_x_without_zeroing_speed() {
        let mut slot = EnemySlot::default();
        slot.behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        };
        slot.contact_response = ContactResponse::from_byte(64);
        slot.accel_x = 5;
        slot.speed_x = 10;
        move_failed_horizontal(&mut slot, true, 64, 0);
        assert!(slot.behavior.rest_requested);
        assert_eq!(slot.accel_x, 0);
        assert_eq!(slot.speed_x, 10);
    }

    #[test]
    fn bg_point_helpers_follow_scroll_direction() {
        assert_eq!(first_bg_point_y(4, 16, 1, 0), (228, 0));
        assert_eq!(first_bg_point_y(4, 16, 1, 2), (228, 1));
        assert_eq!(first_bg_point_x(6, 16, 1, 3), (246, 0));
        assert_eq!(next_point_x(254, 8, 0, 3), (6, 1));
    }

    #[test]
    fn string_bit5_holds_position_instruction_and_delay() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut found = None;
        for area in 0..5u8 {
            for t in 0..64u8 {
                if assets::enemy_facing(area)[usize::from(t)] & 64 == 0 {
                    found = Some((area, t));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let (area, t) = found.expect("at least one string enemy type");
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.enemy_type = t;
        slot.y = 100;
        slot.x = 100;
        slot.behavior = EnemyBehavior {
            rest_requested: true,
            ..EnemyBehavior::default()
        };
        slot.set_movement_instruction(3);
        slot.delay = 7;
        enemy_move(area, &mut slot, &c).unwrap();
        assert_eq!(slot.y, 100);
        assert_eq!(slot.x, 100);
        assert_eq!(
            slot.movement_instruction(),
            3,
            "bit5 触发时不推进 movement instruction"
        );
        assert_eq!(slot.delay, 7, "bit5 触发时不推进 delay");
    }

    #[test]
    fn right_boundary_255_succeeds_only_when_other_name_table_matches() {
        let lay = layout();
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        c.scroll_x = 40;
        c.scroll_direction = ScrollDirection::Right;
        c.name_table_control = 0;
        let mut slot = EnemySlot::default();
        slot.x = 250;
        slot.radius_x = 4;
        slot.name_table_page = 0; // other = (0 ^ 0) & 1 = 0
        assert_eq!(
            enemy_move_one_pixel_right(&mut slot, &c),
            OnePixelOutcome::Moved
        );
        assert_eq!(slot.x, 251);
        let mut slot = EnemySlot::default();
        slot.x = 250;
        slot.radius_x = 4;
        slot.name_table_page = 1; // other = 1 -> fail and restore
        assert_eq!(
            enemy_move_one_pixel_right(&mut slot, &c),
            OnePixelOutcome::Wrapped
        );
        assert_eq!(slot.x, 250);
    }

    #[test]
    fn failed_up_boundary_restores_original_y() {
        let lay = layout();
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        c.scroll_y = 0;
        c.scroll_direction = ScrollDirection::Right;
        let mut slot = EnemySlot::default();
        slot.y = 9;
        slot.radius_y = 8;
        assert_eq!(
            enemy_move_one_pixel_up(&mut slot, &c),
            OnePixelOutcome::Wrapped
        );
        assert_eq!(slot.y, 9);
    }

    #[test]
    fn collision_checks_return_clear_when_axis_remainder_is_nonzero() {
        let mut lay = layout();
        for cell in &mut lay.cells {
            cell.passable = false;
        }
        let mut rng = RngState::new();
        let mut c = ctx(&lay, &mut rng);
        let mut slot = EnemySlot::default();
        slot.x = 100;
        slot.y = 5;
        slot.radius_x = 5;
        slot.radius_y = 8;
        assert!(enemy_check_move_up(&slot, &c), "非块界时直接无碰撞");
        slot.x = 5;
        slot.y = 100;
        slot.radius_x = 8;
        slot.radius_y = 5;
        assert!(enemy_check_move_right(&slot, &c), "非块界时直接无碰撞");
        c.scroll_direction = ScrollDirection::Right;
    }

    #[test]
    fn collision_selects_layout_by_slot_name_table_page() {
        let active = layout();
        let mut other = layout();
        for cell in &mut other.cells {
            cell.passable = false;
        }
        let mut rng = RngState::new();
        let mut c = ctx(&active, &mut rng);
        c.active_layout_page = 0;
        c.other_layout = Some(&other);
        let mut slot = EnemySlot::default();
        slot.x = 200;
        slot.y = 97;
        slot.radius_x = 8;
        slot.radius_y = 8;
        slot.name_table_page = 1;
        assert!(!enemy_check_move_left(&slot, &c), "异页探针读 other_layout");
        slot.name_table_page = 0;
        assert!(enemy_check_move_left(&slot, &c), "同页探针读 active layout");
    }

    #[test]
    fn apply_speed_to_position_masks_name_table_page_like_load_enemy_position_from_temp() {
        let lay = layout();
        let mut rng = RngState::new();
        let c = ctx(&lay, &mut rng);
        let mut slot = EnemySlot::default();
        slot.x = 252;
        slot.y = 100;
        slot.name_table_page = 1;
        // 横向房间右越界：Temp0B inc 1→2，NES 写回 `and #$01` → 0。
        assert!(apply_speed_to_position(&mut slot, 0, 8, &c));
        assert_eq!(slot.x, 4);
        assert_eq!(slot.name_table_page, 0);
    }
}
