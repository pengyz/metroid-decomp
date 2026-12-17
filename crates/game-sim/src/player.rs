//! 玩家移动 / 跳跃 / 射击语义与静态碰撞（阶段 1 竖切，WP1.3 Task 5）。
//!
//! 语义来源：`docs/spec/modern-kernel-foundation.md` §4.3–§4.4、
//! `docs/spec/samus-movement.md`，与旧核心证明级积分器
//! `crates/game-core/src/samus/integrators.rs` / 物理 / 动作处理链。
//! 本模块不出现任何机器内存概念：坐标是世界坐标像素，速度是 Q8.8 小数值。

use game_domain::{Buttons, Facing, Health, PlayerAction, Position, RoomLayout};

/// 水平加速度（Q8.8/256 单位）。
pub const RUN_ACCEL: i8 = 48;
/// 地面最大速度源（限幅 = 16 × 24 / 256 = 1.5 px/tick）。
pub const MAX_SPEED_GROUND: u8 = 24;
/// 空中最大速度源（限幅 = 16 × 18 / 256 = 1.125 px/tick）。
pub const MAX_SPEED_AIR: u8 = 18;
/// 竖直加速度（重力，Q8.8/256 单位）。
pub const GRAVITY: i8 = 24;
/// `vert_accelerate` 起落时的下落加速度。
pub const FALL_ACCEL: i8 = 26;
/// 玩家半宽（像素）。
pub const HALF_WIDTH: u8 = 4;
/// 玩家半高（像素）。
pub const HALF_HEIGHT: u8 = 15;
/// 起跳竖直初速整数部（-4，即 -1024/256 px/tick）。
pub const JUMP_INITIAL_INT: i8 = -4;
/// 变高跳截止阈值（向上逐像素位移达到该值后才允许截断）。
pub const VARIABLE_JUMP_THRESHOLD: u8 = 32;
/// 起始位置 x。
pub const START_X: i32 = 128;
/// 起始位置 y。
pub const START_Y: i32 = 176;
/// 起始能量（语义单位，不是机器字节）。
pub const START_ENERGY: u16 = 300;

const ANIM_STAND: u8 = 7;
const ANIM_RUN: u8 = 0;
const ANIM_RUN_POINT_UP: u8 = 55;
const ANIM_JUMP: u8 = 12;
const ANIM_SALTO: u8 = 32;
const ANIM_JUMP_POINT_UP: u8 = 53;

/// Q8.8 有符号速度的字节对（高字节整数部、低字节小数部）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Fixed {
    int: u8,
    frac: u8,
}

impl Fixed {
    const ZERO: Self = Self { int: 0, frac: 0 };

    fn clear(&mut self) {
        self.int = 0;
        self.frac = 0;
    }

    fn is_negative(&self) -> bool {
        self.int & 128 != 0
    }

    fn int_byte(&self) -> u8 {
        self.int
    }

    fn frac_byte(&self) -> u8 {
        self.frac
    }

    /// 只写整数部，保留小数部（`SetSamusJump` / 空中水平控制只写整数部）。
    fn set_int(&mut self, int: i8) {
        self.int = int as u8;
    }
}

/// 玩家在单个 tick 产生的事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEvent {
    /// Standing 起跳沿（`player_jumped`）；跑跳不产生。
    Jumped,
    /// 发射键按下沿（`player_shot`）；每 tick 至多一次。
    Shot,
}

/// 玩家语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub action: PlayerAction,
    pub facing: Facing,
    pub position: Position,
    pub health: Health,
    velocity_x: Fixed,
    velocity_y: Fixed,
    accel_x: i8,
    accel_y: i8,
    subpixel_x: u8,
    subpixel_y: u8,
    jump_displacement: u8,
    max_speed_source: u8,
    anim_reset: u8,
    on_ground: bool,
    physics_active: bool,
}

impl Player {
    /// 就绪初态（原版 Begin）：(128,176)、energy 300、Standing；物理尚未激活。
    pub fn new_ready() -> Self {
        Self {
            action: PlayerAction::Standing,
            facing: Facing::Right,
            position: Position {
                x: START_X,
                y: START_Y,
            },
            health: Health {
                energy: START_ENERGY,
            },
            velocity_x: Fixed::ZERO,
            velocity_y: Fixed::ZERO,
            accel_x: 0,
            accel_y: 0,
            subpixel_x: 0,
            subpixel_y: 0,
            jump_displacement: 0,
            max_speed_source: MAX_SPEED_GROUND,
            anim_reset: ANIM_STAND,
            on_ground: false,
            physics_active: false,
        }
    }

    /// 物理是否已激活（原版 Begin 初态结束，进入可操控物理）。
    pub fn is_ready(&self) -> bool {
        self.physics_active
    }

    /// 推进一个 tick，返回该 tick 产生的事件。
    pub fn tick(
        &mut self,
        held: &Buttons,
        prev_held: &Buttons,
        layout: &RoomLayout,
    ) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        if !self.physics_active {
            if !has_control_input(held) {
                return events;
            }
            self.physics_active = true;
        }
        let change = change_buttons(held, prev_held);
        match self.action {
            PlayerAction::Standing => self.tick_standing(held, &change, layout, &mut events),
            PlayerAction::Running => self.tick_running(held, &change, layout, &mut events),
            PlayerAction::Jumping => self.tick_jumping(held, &change, layout, &mut events),
            _ => {}
        }
        events
    }

    fn tick_standing(
        &mut self,
        held: &Buttons,
        change: &Buttons,
        layout: &RoomLayout,
        events: &mut Vec<PlayerEvent>,
    ) {
        if has_control_input(held) {
            self.set_stand_pose();
            self.update_facing(held);
            let moving = held.left || held.right;
            if moving {
                self.action = PlayerAction::Running;
            }
            let jump = change.jump;
            if jump {
                self.action = PlayerAction::Jumping;
            }
            // 物理在 JumpEngine 末尾 set_samus_jump 之前执行：起跳事件 tick 无垂直位移。
            self.step_physics(layout);
            if jump {
                events.push(PlayerEvent::Jumped);
                self.apply_jump_velocity();
            }
            if change.shoot {
                events.push(PlayerEvent::Shot);
            }
            if !jump && moving {
                self.set_run_pose();
            }
        } else {
            self.step_physics(layout);
        }
    }

    fn tick_running(
        &mut self,
        held: &Buttons,
        change: &Buttons,
        layout: &RoomLayout,
        events: &mut Vec<PlayerEvent>,
    ) {
        if self.accel_y != 0 {
            self.tick_running_air(held, change, layout, events);
        } else {
            self.tick_running_ground(held, change, layout, events);
        }
    }

    fn tick_running_ground(
        &mut self,
        held: &Buttons,
        change: &Buttons,
        layout: &RoomLayout,
        events: &mut Vec<PlayerEvent>,
    ) {
        self.accel_x = match self.facing {
            Facing::Right => RUN_ACCEL,
            Facing::Left => -RUN_ACCEL,
        };
        let wanted_anim = if held.up { ANIM_RUN_POINT_UP } else { ANIM_RUN };
        if wanted_anim != self.anim_reset {
            self.anim_reset = wanted_anim;
            self.step_physics(layout);
            return;
        }
        if change.jump {
            self.apply_jump_velocity();
            self.max_speed_source = MAX_SPEED_AIR;
            self.step_physics(layout);
            return;
        }
        if change.shoot {
            events.push(PlayerEvent::Shot);
        }
        if !(held.left || held.right) {
            self.set_stand_pose();
            self.step_physics(layout);
            return;
        }
        let new_facing = if held.right {
            Facing::Right
        } else {
            Facing::Left
        };
        if new_facing != self.facing {
            self.facing = new_facing;
            self.set_run_pose();
        }
        self.step_physics(layout);
    }

    fn tick_running_air(
        &mut self,
        held: &Buttons,
        change: &Buttons,
        layout: &RoomLayout,
        events: &mut Vec<PlayerEvent>,
    ) {
        // 空中径动画：下落/上升/变高跳截止，再 run→jump 动画切换（仅空中径）。
        if !self.velocity_y.is_negative() {
            if self.jump_displacement < 24 {
                self.anim_reset = ANIM_JUMP;
            }
        } else if self.jump_displacement >= 24 {
            if self.anim_reset != ANIM_SALTO {
                self.anim_reset = ANIM_SALTO;
            }
            if self.jump_displacement >= VARIABLE_JUMP_THRESHOLD {
                if held.up {
                    self.anim_reset = ANIM_JUMP_POINT_UP;
                }
                if !held.jump {
                    self.clear_vertical();
                }
            }
        }
        if self.anim_reset == ANIM_RUN {
            self.anim_reset = ANIM_JUMP;
        }
        // 空中水平移动控制（跑动空中加速）
        if held.right {
            if self.facing != Facing::Right {
                self.facing = Facing::Right;
                if self.anim_reset == ANIM_SALTO {
                    self.anim_reset = ANIM_SALTO;
                }
                self.anim_reset = ANIM_JUMP;
            }
            self.accel_x = RUN_ACCEL;
        } else if held.left {
            if self.facing != Facing::Left {
                self.facing = Facing::Left;
                self.anim_reset = ANIM_JUMP;
            }
            self.accel_x = -RUN_ACCEL;
        } else {
            if self.anim_reset == ANIM_JUMP && self.accel_y != 0 && self.accel_y >= 0 {
                self.accel_x = 0;
                self.velocity_x.clear();
            }
        }
        if change.shoot {
            events.push(PlayerEvent::Shot);
        }
        self.step_physics(layout);
    }

    fn tick_jumping(
        &mut self,
        held: &Buttons,
        change: &Buttons,
        layout: &RoomLayout,
        events: &mut Vec<PlayerEvent>,
    ) {
        if self.velocity_y.is_negative()
            && self.jump_displacement >= VARIABLE_JUMP_THRESHOLD
            && !held.jump
        {
            self.clear_vertical();
        }
        // 空中水平控制：直接写速度整数部（不清小数部）。
        if held.right {
            if self.facing != Facing::Right {
                self.facing = Facing::Right;
            }
            self.velocity_x.set_int(1);
        } else if held.left {
            if self.facing != Facing::Left {
                self.facing = Facing::Left;
            }
            self.velocity_x.set_int(-1);
        } else {
            self.velocity_x.set_int(0);
        }
        if held.up {
            self.anim_reset = ANIM_JUMP_POINT_UP;
        }
        if change.shoot {
            events.push(PlayerEvent::Shot);
        }
        // 落地判据：落地清重力后本 tick 回站立（或回跑动由下一 tick 地面径处理）。
        if self.accel_y == 0 {
            self.set_stand_pose();
        }
        self.step_physics(layout);
    }

    fn step_physics(&mut self, layout: &RoomLayout) {
        // 原版 vert_accelerate：accel_y==0 时先重置最大速度源，再按下方碰撞点决定是否起落。
        if self.accel_y == 0 {
            self.max_speed_source = MAX_SPEED_GROUND;
            if self.check_move_down(layout) {
                self.accel_y = FALL_ACCEL;
            }
        }
        let dy = int_y(
            &mut self.velocity_y,
            &mut self.subpixel_y,
            self.accel_y as u8,
        ) as i8;
        let steps = dy.unsigned_abs();
        let going_down = dy >= 0;
        for _ in 0..steps {
            let y_now = (self.position.y & 255) as u8;
            if going_down {
                if y_now.wrapping_add(HALF_HEIGHT) & 7 == 0 && !self.check_move_down(layout) {
                    self.clear_vertical();
                    self.accel_y = 0;
                    break;
                }
            } else if y_now.wrapping_sub(HALF_HEIGHT) & 7 == 0 && !self.check_move_up(layout) {
                let si = self.velocity_y.int_byte();
                let sf = self.velocity_y.frac_byte();
                let carry = si & 1;
                self.velocity_y.int = (si >> 1) | 128;
                self.velocity_y.frac = (sf >> 1) | (carry << 7);
                break;
            }
            if going_down {
                self.position.y += 1;
                self.jump_displacement = self.jump_displacement.wrapping_sub(1);
            } else {
                self.position.y -= 1;
                self.jump_displacement = self.jump_displacement.wrapping_add(1);
            }
        }
        let max_src = self.max_speed_source;
        let dx = int_x(
            &mut self.velocity_x,
            &mut self.subpixel_x,
            self.accel_x as u8,
            max_src,
        ) as i8;
        if dx != 0 {
            let right = dx >= 1;
            for _ in 0..dx.unsigned_abs() {
                let moved = if right {
                    self.try_move_right(layout)
                } else {
                    self.try_move_left(layout)
                };
                if !moved {
                    if self.accel_y != 0 {
                        break;
                    }
                    self.set_stand_pose();
                    break;
                }
            }
        }
        self.on_ground = self.accel_y == 0 && !self.check_move_down(layout);
    }

    fn apply_jump_velocity(&mut self) {
        self.anim_reset = ANIM_JUMP;
        self.jump_displacement = 0;
        self.velocity_y.set_int(JUMP_INITIAL_INT);
        self.accel_y = GRAVITY;
    }

    fn clear_vertical(&mut self) {
        self.velocity_y.clear();
    }

    fn clear_horizontal(&mut self) {
        self.velocity_x.clear();
        self.accel_x = 0;
    }

    fn set_stand_pose(&mut self) {
        self.clear_horizontal();
        self.action = PlayerAction::Standing;
        self.anim_reset = ANIM_STAND;
    }

    fn set_run_pose(&mut self) {
        self.anim_reset = if self.anim_reset == ANIM_STAND {
            ANIM_RUN
        } else {
            ANIM_RUN_POINT_UP
        };
        self.accel_x = match self.facing {
            Facing::Right => RUN_ACCEL,
            Facing::Left => -RUN_ACCEL,
        };
    }

    fn update_facing(&mut self, held: &Buttons) {
        if held.right {
            self.facing = Facing::Right;
        } else if held.left {
            self.facing = Facing::Left;
        }
    }

    // ---- 静态碰撞（语义等价于旧核心 object_check_move_* 链，无名表页/房间切换） ----

    fn point_passable(&self, check_y: u8, check_x: u8, layout: &RoomLayout) -> bool {
        let row = u16::from(check_y >> 3);
        let col = u16::from(check_x >> 3);
        layout.is_passable(col, row)
    }

    fn check_move_down(&self, layout: &RoomLayout) -> bool {
        let y = (self.position.y & 255) as u8;
        let x = (self.position.x & 255) as u8;
        let mut check_y = y.wrapping_add(HALF_HEIGHT);
        if check_y & 7 != 0 {
            return true;
        }
        if y >= 0u8.wrapping_sub(HALF_HEIGHT) || check_y >= 240 {
            check_y = check_y.wrapping_add(16);
        }
        let (left, n) = vertical_span_cols(x, HALF_WIDTH);
        for i in 0..n {
            let col = left.wrapping_add((i as u8).wrapping_mul(8));
            if !self.point_passable(check_y, col, layout) {
                return false;
            }
        }
        true
    }

    fn check_move_up(&self, layout: &RoomLayout) -> bool {
        let y = (self.position.y & 255) as u8;
        let x = (self.position.x & 255) as u8;
        let check_y = y.wrapping_sub(HALF_HEIGHT).wrapping_sub(8);
        let dist_up = HALF_HEIGHT.wrapping_add(8);
        let mut check_y_adj = check_y;
        if y < dist_up {
            check_y_adj = check_y.wrapping_sub(16);
        }
        if check_y & 7 != 0 {
            return true;
        }
        let (left, n) = vertical_span_cols(x, HALF_WIDTH);
        for i in 0..n {
            let col = left.wrapping_add((i as u8).wrapping_mul(8));
            if !self.point_passable(check_y_adj, col, layout) {
                return false;
            }
        }
        true
    }

    fn check_move_horizontal(&self, x: u8, dist: u8, layout: &RoomLayout) -> bool {
        let y = (self.position.y & 255) as u8;
        let check_x = x.wrapping_sub(dist);
        let (top, n) = horizontal_span_rows(y, HALF_HEIGHT);
        for i in 0..n {
            let row = top.wrapping_add((i as u8).wrapping_mul(8));
            if !self.point_passable(row, check_x, layout) {
                return false;
            }
        }
        true
    }

    fn try_move_right(&mut self, layout: &RoomLayout) -> bool {
        let x = (self.position.x & 255) as u8;
        if x.wrapping_add(HALF_WIDTH) & 7 == 0
            && !self.check_move_horizontal(x, 0u8.wrapping_sub(HALF_WIDTH), layout)
        {
            return false;
        }
        self.position.x += 1;
        true
    }

    fn try_move_left(&mut self, layout: &RoomLayout) -> bool {
        let x = (self.position.x & 255) as u8;
        if x.wrapping_sub(HALF_WIDTH) & 7 == 0
            && !self.check_move_horizontal(x, HALF_WIDTH.wrapping_add(8), layout)
        {
            return false;
        }
        self.position.x -= 1;
        true
    }
}

fn has_control_input(held: &Buttons) -> bool {
    held.left || held.right || held.up || held.down || held.jump || held.shoot
}

fn change_buttons(held: &Buttons, prev: &Buttons) -> Buttons {
    Buttons {
        left: held.left && !prev.left,
        right: held.right && !prev.right,
        up: held.up && !prev.up,
        down: held.down && !prev.down,
        jump: held.jump && !prev.jump,
        shoot: held.shoot && !prev.shoot,
        start: held.start && !prev.start,
        select: held.select && !prev.select,
    }
}

/// 垂直积分（与旧 `int_y` 同语义的 Q8.8 实现）。
fn int_y(velocity: &mut Fixed, subpixel: &mut u8, accel: u8) -> u8 {
    let (f, c) = velocity.frac.overflowing_add(accel);
    velocity.frac = f;
    let (i, _) = velocity.int.overflowing_add(u8::from(c));
    velocity.int = i;
    if velocity.int & 128 == 0 {
        if velocity.int >= 5 {
            velocity.int = 5;
            velocity.frac = 0;
        }
    } else {
        let c_cmp = u8::from(velocity.frac == 0);
        let a = 0u8.wrapping_sub(velocity.int).wrapping_sub(1 - c_cmp);
        if a >= 6 {
            velocity.int = 250;
            velocity.frac = 0;
        }
    }
    let (p, c1) = subpixel.overflowing_add(velocity.frac);
    *subpixel = p;
    velocity.int.wrapping_add(u8::from(c1))
}

/// 水平积分（与旧 `int_x` 同语义的 Q8.8 实现）。
fn int_x(velocity: &mut Fixed, subpixel: &mut u8, accel: u8, max_src: u8) -> u8 {
    let lim_lo = max_src << 4;
    let lim_hi = max_src >> 4;
    let (f, c) = velocity.frac.overflowing_add(accel);
    velocity.frac = f;
    let sign_ext = if accel & 128 != 0 { 255u8 } else { 0u8 };
    velocity.int = velocity
        .int
        .wrapping_add(sign_ext)
        .wrapping_add(u8::from(c));
    let mut lim0 = lim_lo;
    let mut lim1 = lim_hi;
    let (speed_hi, speed_lo) = if velocity.int & 128 == 0 {
        (velocity.int, velocity.frac)
    } else {
        let neg_lo = 0u8.wrapping_sub(velocity.frac);
        let borrow = u8::from(velocity.frac == 0);
        let neg_hi = 0u8.wrapping_sub(velocity.int).wrapping_sub(1 - borrow);
        let new_lo = 0u8.wrapping_sub(lim_lo);
        let b2 = u8::from(lim_lo == 0);
        lim0 = new_lo;
        lim1 = 0u8.wrapping_sub(lim_hi).wrapping_sub(1 - b2);
        (neg_hi, neg_lo)
    };
    // 16 位无符号比较 |speed| >= limit（比较对象是正的 limit）。
    let c_lo = speed_lo >= lim_lo;
    let borrow = speed_hi < lim_hi || (speed_hi == lim_hi && !c_lo);
    if !borrow {
        velocity.frac = lim0;
        velocity.int = lim1;
    }
    let (p, c1) = subpixel.overflowing_add(velocity.frac);
    *subpixel = p;
    velocity.int.wrapping_add(u8::from(c1))
}

fn vertical_span_cols(x: u8, rx: u8) -> (u8, u32) {
    let left = x.wrapping_sub(rx);
    let left_rem = left & 7;
    let mut n: u32 = if left_rem != 0 { 1 } else { 0 };
    let right_rem = 0u8.wrapping_sub(left_rem) & 7;
    let diameter = (rx as u16) << 1;
    let (span0, borrow) = diameter.overflowing_sub(right_rem as u16);
    let span = if borrow { span0.wrapping_add(8) } else { span0 };
    n += (span >> 3) as u32;
    if span & 7 != 0 {
        n += 1;
    }
    (left, n)
}

fn horizontal_span_rows(y: u8, ry: u8) -> (u8, u32) {
    let top = y.wrapping_sub(ry);
    let top_rem = top & 7;
    let mut n: u32 = if top_rem != 0 { 1 } else { 0 };
    let bottom_rem = 0u8.wrapping_sub(top_rem) & 7;
    let diameter = (ry as u16) << 1;
    let (span0, borrow) = diameter.overflowing_sub(bottom_rem as u16);
    let span = if borrow { span0.wrapping_add(8) } else { span0 };
    n += (span >> 3) as u32;
    if span & 7 != 0 {
        n += 1;
    }
    (top, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::{RoomCell, RoomLayout, TileRef};

    fn floor_room() -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let mut cells = Vec::new();
        for row in 0..rows {
            for _ in 0..columns {
                let passable = row < 24;
                cells.push(RoomCell {
                    tile: TileRef {
                        tile: if passable { 255 } else { 92 },
                        palette: 0,
                    },
                    passable,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    fn wall_room(wall_column: u16) -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let passable = row < 24 && column < wall_column;
                cells.push(RoomCell {
                    tile: TileRef {
                        tile: if passable { 255 } else { 92 },
                        palette: 0,
                    },
                    passable,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    fn room_with_passable(mut passable: impl FnMut(u16, u16) -> bool) -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let passable = passable(row, column);
                cells.push(RoomCell {
                    tile: TileRef {
                        tile: if passable { 255 } else { 92 },
                        palette: 0,
                    },
                    passable,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    fn ceiling_room() -> RoomLayout {
        let columns = 32u16;
        let rows = 30u16;
        let mut cells = Vec::new();
        for row in 0..rows {
            for _ in 0..columns {
                let passable = row < 18 || (19..24).contains(&row);
                cells.push(RoomCell {
                    tile: TileRef {
                        tile: if passable { 255 } else { 92 },
                        palette: 0,
                    },
                    passable,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    fn right_only() -> Buttons {
        Buttons {
            right: true,
            ..Buttons::none()
        }
    }

    fn run_frames(
        player: &mut Player,
        layout: &RoomLayout,
        from: u32,
        to: u32,
        input: impl Fn(u32) -> Buttons,
    ) -> Vec<(u32, Vec<PlayerEvent>)> {
        let mut prev = Buttons::none();
        let mut produced = Vec::new();
        for frame in from..=to {
            let held = input(frame);
            let events = player.tick(&held, &prev, layout);
            if !events.is_empty() {
                produced.push((frame, events));
            }
            prev = held;
        }
        produced
    }

    #[test]
    fn new_ready_is_still_until_control_input_activates_physics() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        assert_eq!(player.position, Position { x: 128, y: 176 });
        assert_eq!(player.health, Health { energy: 300 });
        assert_eq!(player.action, PlayerAction::Standing);
        assert!(!player.is_ready());
        let produced = run_frames(&mut player, &layout, 362, 371, |_| Buttons::none());
        assert!(produced.is_empty());
        assert_eq!(player.position, Position { x: 128, y: 176 });
        // 首个操控输入（射击）激活物理；事件帧 y 仍 176，随后落到 y=177 并稳定。
        let hold = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        assert_eq!(
            player.tick(&hold, &Buttons::none(), &layout),
            vec![PlayerEvent::Shot]
        );
        assert!(player.is_ready());
        assert_eq!(player.position, Position { x: 128, y: 176 });
        let produced = run_frames(&mut player, &layout, 372, 385, |_| Buttons::none());
        assert!(produced.is_empty());
        assert_eq!(player.position, Position { x: 128, y: 177 });
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn start_and_select_do_not_activate_physics() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &layout, 362, 380, |frame| {
            if (362..=365).contains(&frame) {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else if (370..=373).contains(&frame) {
                Buttons {
                    select: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            }
        });
        assert!(!player.is_ready());
        assert_eq!(player.position, Position { x: 128, y: 176 });
        assert_eq!(player.action, PlayerAction::Standing);
        // 首个操控输入才激活物理：right 让玩家就绪并开始移动。
        let _ = run_frames(&mut player, &layout, 381, 420, |_| right_only());
        assert!(player.is_ready());
        assert!(player.position.x > 128);
    }

    #[test]
    fn walk_matches_s1_oracle_trajectory() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut snapshots = std::collections::BTreeMap::new();
        let mut prev = Buttons::none();
        for frame in 362..=900 {
            let held = if (802..=810).contains(&frame) {
                right_only()
            } else {
                Buttons::none()
            };
            let events = player.tick(&held, &prev, &layout);
            assert!(
                events.is_empty(),
                "unexpected events at frame {frame}: {events:?}"
            );
            if matches!(frame, 800 | 805 | 810 | 900) {
                snapshots.insert(frame, (player.position.x, player.position.y));
            }
            prev = held;
        }
        assert_eq!(snapshots[&800], (128, 176));
        assert_eq!(snapshots[&805], (129, 177));
        assert_eq!(snapshots[&810], (134, 177));
        assert_eq!(snapshots[&900], (134, 177));

        // 连续按住右到 850：无滚动模型里 x 随输入前进到 194。
        // A 级证据：oracle 850 为 191，差的 3 px 来自旧核心滚动/载房窗
        // （physics.rs:1725-1750 `defer_if_load_consumed` 吞掉 x 递增；oracle
        // f817 x=143 停、f819 x=145 停），阶段 1 明确不实现滚动/房间切换。
        let mut long = Player::new_ready();
        run_frames(&mut long, &layout, 362, 801, |_| Buttons::none());
        let mut prev = Buttons::none();
        for frame in 802..=850 {
            let held = right_only();
            long.tick(&held, &prev, &layout);
            prev = held;
            if frame == 850 {
                assert_eq!(long.position, Position { x: 194, y: 177 });
            }
        }
    }

    #[test]
    fn jump_matches_s1_oracle_trajectory() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut snapshots = std::collections::BTreeMap::new();
        let mut events_at = std::collections::BTreeMap::new();
        let mut prev = Buttons::none();
        for frame in 362..=960 {
            let held = if frame == 900 {
                Buttons {
                    jump: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = player.tick(&held, &prev, &layout);
            if !events.is_empty() {
                events_at.insert(frame, events);
            }
            if matches!(frame, 900 | 901 | 920 | 960) {
                snapshots.insert(frame, (player.position.x, player.position.y));
            }
            prev = held;
        }
        assert_eq!(events_at.get(&900), Some(&vec![PlayerEvent::Jumped]));
        assert_eq!(events_at.len(), 1);
        assert_eq!(snapshots[&900], (128, 176));
        assert_eq!(snapshots[&901], (128, 172));
        assert_eq!(snapshots[&920], (128, 147));
        assert_eq!(snapshots[&960], (128, 177));
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn variable_jump_cut_differs_from_held_jump() {
        let layout = floor_room();
        // 按住 A 完整跳 vs 起跳后松开 A（变高跳截断）：记录最高点（最小 y）。
        let mut held_player = Player::new_ready();
        let mut released_player = Player::new_ready();
        let mut held_min = i32::MAX;
        let mut released_min = i32::MAX;
        let mut held_prev = Buttons::none();
        let mut released_prev = Buttons::none();
        for frame in 362..=1300 {
            let mut held = Buttons::none();
            held.jump = (900..=960).contains(&frame);
            let mut released = Buttons::none();
            // 松键发生在上升且位移达到 32 之后的若干 tick。
            released.jump = (900..=910).contains(&frame);
            held_player.tick(&held, &held_prev, &layout);
            released_player.tick(&released, &released_prev, &layout);
            held_prev = held;
            released_prev = released;
            held_min = held_min.min(held_player.position.y);
            released_min = released_min.min(released_player.position.y);
        }
        assert!(
            held_min < released_min,
            "held jump should rise higher: {held_min} vs {released_min}"
        );
        assert!(released_player.jump_displacement != 0);
        assert!(held_player.position.y == 177 && released_player.position.y == 177);
    }

    #[test]
    fn variable_jump_cuts_exactly_at_32_pixels_of_rise() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        // 先以射击激活物理并落到 y=177，避免激活 tick 的残留小数部跳过阈值 32。
        let _ = run_frames(&mut player, &layout, 362, 362, |_| Buttons {
            shoot: true,
            ..Buttons::none()
        });
        let _ = run_frames(&mut player, &layout, 363, 899, |_| Buttons::none());
        assert_eq!(player.position, Position { x: 128, y: 177 });
        let _ = run_frames(&mut player, &layout, 900, 909, |_| Buttons {
            jump: true,
            ..Buttons::none()
        });
        assert_eq!(player.position.y, 145);
        assert_eq!(player.jump_displacement, 32);
        // f910 松开 jump：位移恰为 32（>= 阈值）时本 tick 截断上升速度，最高点停在 145。
        let produced = player.tick(
            &Buttons::none(),
            &Buttons {
                jump: true,
                ..Buttons::none()
            },
            &layout,
        );
        assert!(produced.is_empty());
        assert_eq!(player.position.y, 145);
        let _ = run_frames(&mut player, &layout, 911, 1000, |_| Buttons::none());
        assert_eq!(player.position.y, 177);
    }

    #[test]
    fn running_jump_does_not_emit_jumped_and_lands_back_to_running() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut jumped = false;
        let mut prev = Buttons::none();
        for frame in 362..=1000 {
            let mut held = Buttons::none();
            if (800..=1000).contains(&frame) {
                held.right = true;
            }
            if frame == 880 {
                held.jump = true;
            }
            let events = player.tick(&held, &prev, &layout);
            if events.iter().any(|e| matches!(e, PlayerEvent::Jumped)) {
                jumped = true;
            }
            prev = held;
            if frame == 900 {
                assert!(!jumped, "running jump must not emit Jumped");
            }
            if frame == 914 {
                // 有方向（按住右）跑跳落地：就在落地 tick 回 Running，而非等到下一 tick。
                assert_eq!(
                    (player.position.y, player.action),
                    (177, PlayerAction::Running)
                );
            }
        }
        assert!(!jumped);
        assert_eq!(player.action, PlayerAction::Running);
        assert_eq!(player.facing, Facing::Right);
        assert!(player.position.x > 137);
    }

    #[test]
    fn jump_displacement_is_pixel_count_and_not_cleared_on_landing() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &layout, 362, 899, |_| Buttons::none());
        let held = Buttons {
            jump: true,
            ..Buttons::none()
        };
        assert_eq!(
            player.tick(&held, &Buttons::none(), &layout),
            vec![PlayerEvent::Jumped]
        );
        assert_eq!(player.jump_displacement, 0);
        let _ = run_frames(&mut player, &layout, 901, 970, |_| Buttons::none());
        assert_eq!(player.position.y, 177);
        assert_ne!(
            player.jump_displacement, 0,
            "landing does not clear jump_displacement"
        );
    }

    #[test]
    fn shoot_events_only_on_press_and_gravity_settles() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &layout, 362, 949, |_| Buttons::none());
        let held = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let events = player.tick(&held, &Buttons::none(), &layout);
        assert_eq!(events, vec![PlayerEvent::Shot]);
        assert_eq!(player.position, Position { x: 128, y: 176 });
        // 按住不重复发射
        let mut events_at = std::collections::BTreeMap::new();
        let mut prev = held;
        for frame in 951..=960 {
            let events = player.tick(&held, &prev, &layout);
            if !events.is_empty() {
                events_at.insert(frame, events);
            }
            prev = held;
            if frame == 953 {
                assert_eq!(player.position, Position { x: 128, y: 177 });
            }
        }
        assert!(events_at.is_empty());
        assert_eq!(player.position, Position { x: 128, y: 177 });
    }

    #[test]
    fn horizontal_wall_stops_at_block_boundary_and_deceleration_returns_to_standing() {
        let layout = wall_room(17);
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &layout, 362, 799, |_| Buttons::none());
        let produced = run_frames(&mut player, &layout, 800, 900, |_| right_only());
        assert!(produced.is_empty());
        // 8px 对齐门：首次 x+rx 对齐于 x=132 查撞点列 17（x=136）固实，停在 132。
        assert_eq!(player.position.x, 132);
        assert_eq!(player.position.y, 177);
        // 无输入回 Standing 并清速度。
        let _ = run_frames(&mut player, &layout, 901, 920, |_| Buttons::none());
        assert_eq!(player.action, PlayerAction::Standing);
        let x_before = player.position.x;
        let _ = run_frames(&mut player, &layout, 921, 930, |_| Buttons::none());
        assert_eq!(player.position.x, x_before);
    }

    #[test]
    fn turning_reverses_horizontal_velocity() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &layout, 362, 799, |_| Buttons::none());
        let _ = run_frames(&mut player, &layout, 800, 830, |_| right_only());
        let peak = player.position.x;
        assert!(peak > 128);
        let _ = run_frames(&mut player, &layout, 831, 880, |_| Buttons {
            left: true,
            ..Buttons::none()
        });
        assert_eq!(player.facing, Facing::Left);
        assert!(player.position.x < peak);
        let _ = run_frames(&mut player, &layout, 881, 900, |_| Buttons::none());
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn ceiling_and_floor_block_vertical_movement() {
        let layout = ceiling_room();
        let mut player = Player::new_ready();
        // 先以一次射击激活物理并落地，再在 900 起跳测天花板。
        let _ = run_frames(&mut player, &layout, 362, 400, |frame| {
            if frame == 362 {
                Buttons {
                    shoot: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            }
        });
        assert_eq!(player.position.y, 177, "floor stops fall");
        let mut prev = Buttons::none();
        let mut min_y = i32::MAX;
        for frame in 401..=1000 {
            let held = if frame == 900 {
                Buttons {
                    jump: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            player.tick(&held, &prev, &layout);
            prev = held;
            min_y = min_y.min(player.position.y);
        }
        assert!(
            min_y >= 167,
            "ceiling should block upward movement, min y {min_y}"
        );
        assert_eq!(player.position.y, 177, "lands back on floor");
    }

    #[test]
    fn unaligned_fall_pixel_does_not_query_collision() {
        // 行 23/24 均固实：y=176 时检查点 y+15=191 未对齐，不查 row23 而落到 177；
        // 到 y=177 时 y+15=192 对齐 row24 才受阻停住。若误查 row23 会永远停在 176。
        let layout = room_with_passable(|row, _| row < 23);
        let mut player = Player::new_ready();
        let held = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        assert_eq!(
            player.tick(&held, &Buttons::none(), &layout),
            vec![PlayerEvent::Shot]
        );
        assert_eq!(player.position.y, 176);
        let _ = run_frames(&mut player, &layout, 1, 15, |_| Buttons::none());
        assert_eq!(player.position.y, 177);
    }

    #[test]
    fn unaligned_rise_pixel_does_not_query_collision() {
        // 行 18 起固实。起跳仅当 y-15 对齐（y=175）时才查撞并停在 y=175；
        // 若在未对齐的 y=177 就查撞会完全不出脚（min_y 停在 177）。
        let layout = room_with_passable(|row, _| row < 18);
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &layout, 362, 400, |frame| {
            if frame == 362 {
                Buttons {
                    shoot: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            }
        });
        assert_eq!(player.position.y, 177);
        let mut prev = Buttons::none();
        let mut min_y = player.position.y;
        for frame in 401..=500 {
            let held = if frame == 450 {
                Buttons {
                    jump: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = player.tick(&held, &prev, &layout);
            prev = held;
            min_y = min_y.min(player.position.y);
        }
        assert_eq!(min_y, 175);
    }

    #[test]
    fn unaligned_horizontal_pixels_do_not_query_collision() {
        // 右：仅 col16 固实。x=128 时 x+4=132 未与列边对齐，第一个对齐查询在 x=132
        // 查 col17（可通行），故玩家在不在对齐边时平安穿过 col16 到 x=164。
        let right_layout = room_with_passable(|row, col| row < 24 && col != 16);
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &right_layout, 802, 830, |_| right_only());
        assert_eq!(player.position, Position { x: 164, y: 177 });

        // 左：仅 col14 固实。x=128 时 x-4=124 未对齐，走到 x=124（对齐）才查 col14 受阻停下。
        let left_layout = room_with_passable(|row, col| row < 24 && col != 14);
        let mut player = Player::new_ready();
        let _ = run_frames(&mut player, &left_layout, 802, 810, |_| Buttons {
            left: true,
            ..Buttons::none()
        });
        assert_eq!(player.position, Position { x: 124, y: 177 });
    }
}
