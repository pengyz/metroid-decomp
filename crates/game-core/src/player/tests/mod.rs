//! `player` 模块测试：公共 helper 与顺序切分的子测试模块。

use super::*;
use crate::input::InputDecoder;
use crate::{InputIntent, RoomCell, TileRef};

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

/// 阶段 1 单测的历史「边沿」输入意图（等价旧 `change_buttons` 语义；含 B 沿）。
fn edge_intent(held: Buttons, prev: &mut Buttons) -> InputIntent {
    let changed = Buttons {
        left: held.left && !prev.left,
        right: held.right && !prev.right,
        up: held.up && !prev.up,
        down: held.down && !prev.down,
        jump: held.jump && !prev.jump,
        shoot: held.shoot && !prev.shoot,
        start: held.start && !prev.start,
        select: held.select && !prev.select,
    };
    *prev = held;
    InputIntent {
        held,
        changed,
        retrig: Buttons::none(),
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
        let intent = edge_intent(held, &mut prev);
        let tick = player.tick(&intent, layout);
        if !tick.events.is_empty() {
            produced.push((frame, tick.events));
        }
    }
    produced
}

// ---- 阶段 1 回归测试（接口适配：tick 返回 PlayerTick；开火改断言请求） ----

fn layout_for_left() -> RoomLayout {
    room_with_passable(|row, col| row < 24 && col != 14)
}

// ---- 阶段 2 S1 Task 3 新语义测试 ----

fn decoder_tick(player: &mut Player, layout: &RoomLayout, decoder: &mut InputDecoder, held: Buttons) -> PlayerTick {
    let intent = decoder.decode(held);
    player.tick(&intent, layout)
}

fn plain_intent(held: Buttons, changed: Buttons) -> InputIntent {
    InputIntent {
        held,
        changed,
        retrig: Buttons::none(),
    }
}

impl Player {
    fn vel_y_zero_for_test(&mut self) {
        self.velocity_y.clear();
    }
}

/// 弹跳单测用房间：地面在 row 26（y=208），使 y=200 的滚球玩家上方
/// （row 24/25）为空、下方碰撞点（row 26）实心；x 落点可自由右移。
fn bounce_room() -> RoomLayout {
    room_with_passable(|row, _| row < 26)
}

/// 给 `step_physics` 单测设置「屏幕 x 不再触发滚屏」的相机（同既有
/// 横向门测试：scroll_x=148 ⇒ 触发阈值 143 之前不滚屏）。
fn pin_camera(player: &mut Player, scroll_x: u8, direction: ScrollDirection) {
    let mut scroll = player.scroll_state().clone();
    scroll.viewport.scroll_x = u16::from(scroll_x);
    scroll.viewport.direction = direction;
    player.set_scroll_state(scroll);
}

fn modern_player() -> Player {
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position = Position { x: 128, y: 177 };
    player
}

/// 现代语义进入滚球：站立→下蹲（首次 DOWN 边沿）→落地→第二次 DOWN 边沿变形。
fn enter_modern_roll(player: &mut Player, layout: &RoomLayout, decoder: &mut InputDecoder) {
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = decoder_tick(player, layout, decoder, down);
    for _ in 0..10 {
        let _ = decoder_tick(player, layout, decoder, Buttons::none());
    }
    let _ = decoder_tick(player, layout, decoder, down);
}

fn modern_low_ceiling_room() -> RoomLayout {
    // 行 20 固实作为低天花板（真实站立 y=177 的站立盒顶 162 所在行）；
    // 行 21..23 可通行（蹲姿高度），行 24 起为地面。
    room_with_passable(|row, _| row != 20 && row < 24)
}

mod part1;
mod part2;
mod part3;
