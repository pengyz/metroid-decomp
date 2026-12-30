//! 电梯十态与区域切换（阶段 2 S2 Task 5 / WP-S2.5）。
//!
//! 语义来源：`docs/spec/stage2-slice2-world-presentation.md` §4.4（R-ELEV-1..4）与
//! 旧核心 `crates/legacy-core/src/world/elevator.rs`（冻结，只作对照；现行行为以 ROM
//! `refs/m1disasm/SRC/prg7_engine.asm` 为准）。本模块不引入音频与结局演出：
//! `0x8F` 只登记明确结局请求，由 S5 消费。

use crate::{AbilitySet, Buttons, InputIntent, ScrollDirection};

use crate::player::{Player, HALF_WIDTH};
use crate::room::RoomState;
use crate::scroll::ScrollState;

pub use crate::solid::{ElevatorSolid, ELEVATOR_HALF_HEIGHT, ELEVATOR_HALF_WIDTH};

/// 电梯槽初始横坐标（旧 `Elevator.x=$80`）。
pub const ELEVATOR_START_X: u8 = 128;
/// 电梯槽初始/到站纵坐标（旧 `Elevator.y=$83`）。
pub const ELEVATOR_START_Y: u8 = 131;
/// 乘客居中后的玩家纵坐标（旧 `Samus.y=112`）。
pub const PLAYER_CENTER_Y: i32 = 112;
/// 下行滚动触发阈值（旧 `Samus.y-ScrollY >= $84`）。
pub const SCROLL_DOWN_TRIGGER: u8 = 132;
/// 上行滚动触发阈值（旧 `Samus.y-ScrollY < $64`）。
pub const SCROLL_UP_TRIGGER: u8 = 100;
/// 淡出/淡入计时器初值（旧 `Timer1 <- $40`）。
pub const FADE_TIMER: u8 = 64;
/// 电梯到达淡入结束时显示帧（旧 `Elevator.animFrame <- $23`）。
pub const ELEVATOR_FRAME: u8 = 35;
/// 乘客正面动画（旧 `SamusFront` 动画号）。
pub const PLAYER_FRONT_ANIM: u8 = 4;
/// 调色板固定值阈值：旧 `InArea >= $12`（即区域编号 >= 2，Kraid/Tourian/Ridley）时
/// `PaletteDataPending` 固定为 1。
pub const SPECIAL_AREA_THRESHOLD: u8 = 2;
/// 电梯类型位：上行标记（`ElevatorType & $80`）。
pub const UPWARD_BIT: u8 = 128;
/// 电梯类型等于此值表示进入结局梯（`ElevatorType == $8F`）。
pub const ENDING_ELEVATOR_TYPE: u8 = 143;

const ELEVATOR_FADE_OUT_RESET: u8 = 93;
const ELEVATOR_FADE_OUT: u8 = 80;
const ELEVATOR_FADE_IN_RESET: u8 = 122;
const ELEVATOR_FADE_IN: u8 = 110;
const PLAYER_FADE_OUT_RESET: u8 = 78;
const PLAYER_FADE_OUT: u8 = 65;
const PLAYER_FADE_IN_RESET: u8 = 107;
const PLAYER_FADE_IN: u8 = 95;
const SCREEN_HEIGHT: u8 = 240;

/// 电梯槽运行时语义状态（对应旧 `Elevator` 对象槽的语义投影）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevatorRuntime {
    /// 类型字节语义：bit7=上行，`143`=结局，低半字节=下行目的区。
    pub elevator_type: u8,
    /// 当前状态（十态之一）。
    pub phase: ElevatorPhase,
    /// 电梯中心 x。
    pub position_x: u8,
    /// 电梯中心 y。
    pub position_y: u8,
    /// 电梯当前所显示页（垂直环绕时翻转；S2 呈现以语义页投影）。
    pub page: u8,
    /// 纵向速度（本状态机不使用重力；保留语义字段）。
    pub speed_y: u8,
    /// 电梯动画重置索引。
    pub anim_reset: u8,
    /// 电梯动画当前索引。
    pub anim_index: u8,
    /// 电梯动画延迟。
    pub anim_delay: u8,
    /// 电梯当前显示帧。
    pub anim_frame: u8,
    /// 乘客动画重置索引。
    pub passenger_anim_reset: u8,
    /// 乘客动画当前索引。
    pub passenger_anim_index: u8,
    /// 状态计时器（旧 `Timer1`）。
    pub timer: u8,
}

impl ElevatorRuntime {
    /// 由类型字节构造初始 Idle 电梯（旧 `load_elevator`：`y=$83`、`x=$80`、
    /// `animFrame=$23`、`status=1`）。
    #[must_use]
    pub fn new(elevator_type: u8, page: u8) -> Self {
        Self {
            elevator_type,
            phase: ElevatorPhase::Idle,
            position_x: ELEVATOR_START_X,
            position_y: ELEVATOR_START_Y,
            page,
            speed_y: 0,
            anim_reset: 0,
            anim_index: 0,
            anim_delay: 0,
            anim_frame: ELEVATOR_FRAME,
            passenger_anim_reset: 0,
            passenger_anim_index: 0,
            timer: 0,
        }
    }

    /// 当前类型是否上行。
    #[must_use]
    pub const fn is_upward(&self) -> bool {
        self.elevator_type & UPWARD_BIT != 0
    }

    /// 当前类型的目的地（`$8F` 为结局请求；否则上行仅 `$84` 去 Norfair，其余落 Brinstar；
    /// 下行取低半字节区）。
    #[must_use]
    pub fn destination(&self) -> ElevatorDestination {
        decode_destination(self.elevator_type)
    }
}

/// 由类型字节解析目的地（语义对齐旧 `elev_D8BF` 的目的区分支）。
#[must_use]
pub fn decode_destination(elevator_type: u8) -> ElevatorDestination {
    if elevator_type == ENDING_ELEVATOR_TYPE {
        return ElevatorDestination::Ending;
    }
    if elevator_type & UPWARD_BIT != 0 {
        let area = if elevator_type == 132 { 1 } else { 0 };
        ElevatorDestination::Area(AreaId::from_raw(area))
    } else {
        ElevatorDestination::Area(AreaId::from_raw(elevator_type & 15))
    }
}

/// 电梯系统（Sim 持有）：运行时状态、调色板/NMI 语义影子与待处理换区。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElevatorSystem {
    /// 当前房间的电梯槽；`None` 表示无电梯内容。
    pub elevator: Option<ElevatorRuntime>,
    /// 区域调色板切换位。
    pub palette_toggle: u8,
    /// 换区帧内 SelectSamusPalette 之前的调色板请求（旧 `PaletteDataPending` 的帧内写入；
    /// 由显示同步在帧末消费，不保留为帧末可观测值）。
    pub palette_request: u8,
    /// 帧末可观测的 `PaletteDataPending`：显示同步消费请求后，由 `SelectSamusPalette`
    /// 覆写为 `2 + ((missile_mode << 1) | varia_suit)`。
    pub palette_pending: u8,
    /// 屏幕开关语义影子（淡入时为真）。
    pub screen_enabled: bool,
    /// 等待显示同步的语义标记（旧 `NMI_STATUS`，仅在换区后置位）。
    pub display_sync_pending: u8,
    /// 是否已登记结局请求（`0x8F` 电梯）。
    pub ending_requested: bool,
    /// 等待 Sim 消费的目标区域。
    pub pending_area: Option<AreaId>,
    /// 帧计数（供呈现隔帧绘制判定）。
    pub frame_count: u32,
}

impl ElevatorSystem {
    /// 从房间内容构造电梯系统；调色板切换位取当前区域表值（越界回退旧表默认 1）。
    #[must_use]
    pub fn new(room: &RoomState, page: u8) -> Self {
        let palette_toggle = game_data::assets::area_pal_toggle(room.area.raw()).unwrap_or(1);
        let elevator = room
            .elevator_types
            .first()
            .copied()
            .map(|t| ElevatorRuntime::new(t, page));
        Self {
            elevator,
            palette_toggle,
            palette_request: 0,
            palette_pending: 0,
            screen_enabled: true,
            display_sync_pending: 0,
            ending_requested: false,
            pending_area: None,
            frame_count: 0,
        }
    }

    /// 当前阶段；无电梯时为 `Empty`。
    #[must_use]
    pub fn phase(&self) -> ElevatorPhase {
        self.elevator.as_ref().map_or(ElevatorPhase::Empty, |e| e.phase)
    }

    /// 当前目的地；无电梯时为 `None`。
    #[must_use]
    pub fn destination(&self) -> Option<ElevatorDestination> {
        self.elevator.as_ref().map(ElevatorRuntime::destination)
    }

    /// 取走并清空待消费的目的区域。
    pub fn take_pending_area(&mut self) -> Option<AreaId> {
        self.pending_area.take()
    }

    /// 玩家物理用的电梯实体面；无电梯时 `None`（旧 `Elevator.status == 0` 直接退出）。
    #[must_use]
    pub fn solid(&self) -> Option<ElevatorSolid> {
        self.elevator
            .as_ref()
            .filter(|elevator| elevator.phase != ElevatorPhase::Empty)
            .map(|elevator| ElevatorSolid {
                position_x: elevator.position_x,
                position_y: elevator.position_y,
            })
    }

    /// 以当前运行时状态同步 `WorldState.elevator`（语义投影）。
    pub fn sync_world(&self, world: &mut crate::world::WorldState) {
        if let Some(elevator) = self.elevator.as_ref() {
            world.elevator.phase = elevator.phase;
            world.elevator.destination = elevator.destination();
        } else {
            world.elevator.phase = ElevatorPhase::Empty;
            world.elevator.destination = ElevatorDestination::Area(world.area);
        }
    }

    /// 房间切换后按新房间内容重建电梯槽（旧 `load_elevator` 语义：槽存在则 Idle 初始态）。
    ///
    /// 电梯主动运行期间（非 `Empty`/`Idle` 相位）不应调用本方法，避免打断十态进程。
    pub fn reload_for_room(&mut self, room: &RoomState, page: u8) {
        self.elevator = room
            .elevator_types
            .first()
            .copied()
            .map(|elevator_type| ElevatorRuntime::new(elevator_type, page));
    }

    /// 站顶判定（旧 `SamusOnElevator`）：调用方按玩家物理前坐标提供。
    ///
    /// 旧 `SamusCollisionWithSolidEntities 07:D976` 在 `UpdateSamus` 的逐像素移动前
    /// 检测（`MoveSamusDown` 先碰撞、后加一像素），`UpdateElevator 07:D7B3` 在本 tick
    /// 稍后读取 `SamusOnElevator`。因此本 tick 落到顶面时，下一 tick 才触发。
    #[must_use]
    pub fn player_is_on_top(&self, player: &Player, scroll_y: u8) -> bool {
        self.elevator
            .as_ref()
            .is_some_and(|elevator| is_player_on_top(elevator, player, scroll_y))
    }

    /// 推进一个 tick 的电梯行为（站顶判定使用当前玩家坐标，供单测/独立状态机推进）。
    ///
    /// 调用序对齐旧核心：本 tick 玩家物理之后（`SamusElevator` 的逐像素位移在旧
    /// `UpdateSamus` 内、`Elevator` 状态机在旧 `UpdateElevator` 内）：
    /// 站顶判定 → 按十态推进 → 换区/结局只登记请求，房间/区域重载由 `Sim` 消费。
    pub fn update(&mut self, player: &mut Player, scroll: &mut ScrollState, intent: &InputIntent) {
        let on_top = self.player_is_on_top(player, scroll.viewport.scroll_y as u8);
        self.update_with_on_top(player, scroll, intent, on_top);
    }

    /// 带显式站顶判定的推进（`Sim` 传入玩家物理前坐标算出的 `on_top`）。
    pub fn update_with_on_top(
        &mut self,
        player: &mut Player,
        scroll: &mut ScrollState,
        intent: &InputIntent,
        on_top: bool,
    ) {
        self.frame_count = self.frame_count.wrapping_add(1);
        self.display_sync_pending = 0;
        let Some(elevator) = self.elevator.as_mut() else {
            return;
        };
        player.on_elevator = on_top && elevator.phase != ElevatorPhase::Empty;

        match elevator.phase {
            ElevatorPhase::Empty => {}
            ElevatorPhase::Idle => {
                if !on_top {
                    return;
                }
                let button = if elevator.is_upward() {
                    intent.held.up
                } else {
                    intent.held.down
                };
                if !button {
                    return;
                }
                player.begin_elevator_ride();
                set_elevator_player_x(player);
                player.position.y = PLAYER_CENTER_Y;
                elevator.anim_delay = 0;
                elevator.anim_reset = 0;
                elevator.anim_index = 0;
                elevator.speed_y = 0;
                elevator.phase = ElevatorPhase::ScrollXToCenter;
            }
            ElevatorPhase::ScrollXToCenter => {
                if scroll.viewport.scroll_x == 0 {
                    let code = scroll.viewport.direction.code() & 1;
                    scroll.viewport.direction = if code == 0 {
                        ScrollDirection::Up
                    } else {
                        ScrollDirection::Down
                    };
                    elevator.phase = ElevatorPhase::DepartureMove;
                    return;
                }
                set_elevator_player_x(player);
                let delta = elevator.position_x.wrapping_sub(scroll.viewport.scroll_x as u8);
                if delta & UPWARD_BIT != 0 {
                    let _ = scroll.scroll_right();
                } else {
                    let _ = scroll.scroll_left();
                }
            }
            ElevatorPhase::DepartureMove | ElevatorPhase::ArrivalMove => {
                move_player_with_elevator(player, scroll, elevator.is_upward());
                move_elevator_one(elevator);
            }
            ElevatorPhase::ScrollY => {
                if scroll.viewport.scroll_y != 0 {
                    if elevator.is_upward() {
                        let _ = scroll.scroll_up();
                    } else {
                        let _ = scroll.scroll_down();
                    }
                    return;
                }
                set_fade_out(elevator);
                elevator.phase = ElevatorPhase::FadeOut;
                elevator.timer = FADE_TIMER;
            }
            ElevatorPhase::FadeOut => {
                elevator.phase = ElevatorPhase::Transition;
            }
            ElevatorPhase::Transition => {
                let type_byte = elevator.elevator_type;
                if type_byte == ENDING_ELEVATOR_TYPE {
                    self.ending_requested = true;
                    return;
                }
                let destination = decode_destination(type_byte);
                let new_area = match destination {
                    ElevatorDestination::Area(area) => area.raw(),
                    ElevatorDestination::Ending => {
                        self.ending_requested = true;
                        return;
                    }
                };
                self.palette_toggle ^= 7;
                // 旧 `ElevatorD8BF` 先写 PaletteDataPending 供本帧 NMI 消费，随后同帧
                // `SelectSamusPalette` 按装备覆写；公开字段保留帧末可观测值。
                self.palette_request = if new_area >= SPECIAL_AREA_THRESHOLD {
                    1
                } else {
                    self.palette_toggle
                };
                self.display_sync_pending = 1;
                self.palette_pending = selected_palette_pending(player);
                self.screen_enabled = true;
                if let ElevatorDestination::Area(area) = destination {
                    self.pending_area = Some(area);
                }
                set_fade_in(elevator);
                elevator.phase = ElevatorPhase::FadeIn;
                elevator.timer = FADE_TIMER;
            }
            ElevatorPhase::FadeIn => {
                elevator.anim_frame = ELEVATOR_FRAME;
                elevator.passenger_anim_reset = PLAYER_FRONT_ANIM;
                elevator.passenger_anim_index = PLAYER_FRONT_ANIM;
                elevator.phase = ElevatorPhase::ArrivalMove;
            }
            ElevatorPhase::Stop => {
                if scroll.viewport.scroll_y != 0 {
                    if elevator.is_upward() {
                        let _ = scroll.scroll_up();
                    } else {
                        let _ = scroll.scroll_down();
                    }
                    return;
                }
                player.finish_elevator_ride(&intent.held);
                elevator.phase = ElevatorPhase::Idle;
                elevator.elevator_type ^= UPWARD_BIT;
                if !elevator.is_upward() {
                    let code = scroll.viewport.direction.code() ^ 3;
                    scroll.viewport.direction = ScrollDirection::from_code(code).unwrap_or(ScrollDirection::Left);
                }
            }
        }
    }
}

/// 玩家是否站在电梯顶面（旧 `collide_object_slots` + `is_samus_on_top_effect` 的语义几何）：
/// 屏幕坐标下中心 y 差 = 电梯半高 + 玩家半径 - 1（`dy+1 == radius_sum`），且横向中心距在
/// 半径和以内；电梯必须在玩家下方（`dist_y` 无高位方向位）。玩家 y 为世界绝对坐标，
/// 这里用 `scroll_y` 折算到电梯的屏幕坐标。
#[must_use]
pub fn is_player_on_top(elevator: &ElevatorRuntime, player: &Player, scroll_y: u8) -> bool {
    let player_y = player.position.y.wrapping_sub(i32::from(scroll_y)) as u8;
    let player_x = (player.position.x & 255) as u8;
    let dy = elevator.position_y.wrapping_sub(player_y);
    if u16::from(dy) + 1 != u16::from(ELEVATOR_HALF_HEIGHT) + u16::from(player.collision_half_height()) {
        return false;
    }
    // 旧 `CheckCollisionOfXSlotAndYSlot 07:F1FA`：X/Y 槽 hi 字节不等（`Temp0B ^ Temp0A`）
    // → 距离高位非零 → 不碰撞（横滚房间比较 x 侧 hi、竖滚房间比较 y 侧 hi，均取两对象
    // 的 `hi`，即 `GetXSlotPosition_Common 07:F17F` 的 `(obj.hi ^ PPUCTRL_ZP) & 1`）。
    // sim 里玩家侧即 `Samus.hi`（`Player::name_table_page`），电梯侧即 `Elevator.page`。
    if (elevator.page ^ player.name_table_page()) & 1 != 0 {
        return false;
    }
    player_x.abs_diff(elevator.position_x) <= ELEVATOR_HALF_WIDTH + HALF_WIDTH
}

/// 旧 `SelectSamusPalette` 的帧末 `PaletteDataPending` 公式：
/// `2 + ((missile_mode << 1) | varia_suit)`（no-suit 族偏移在 S2 范围外）。
#[must_use]
pub fn selected_palette_pending(player: &Player) -> u8 {
    let varia = u8::from(player.abilities.has(AbilitySet::VARIA_SUIT));
    let missile = u8::from(player.missile_mode);
    2u8.wrapping_add((missile << 1) | varia)
}

fn move_elevator_one(elevator: &mut ElevatorRuntime) {
    let y = if elevator.is_upward() {
        let mut y = elevator.position_y;
        if y == 0 {
            elevator.page ^= 1;
            y = SCREEN_HEIGHT;
        }
        y = y.wrapping_sub(1);
        y
    } else {
        let mut y = elevator.position_y.wrapping_add(1);
        if y == SCREEN_HEIGHT {
            elevator.page ^= 1;
            y = 0;
        }
        y
    };
    elevator.position_y = y;
    if y == ELEVATOR_START_Y {
        elevator.phase = match elevator.phase {
            ElevatorPhase::DepartureMove => ElevatorPhase::ScrollY,
            ElevatorPhase::ArrivalMove => ElevatorPhase::Stop,
            other => other,
        };
    }
}

/// 旧 `SamusElevator`：电梯移动期间乘客同步逐像素位移，并在屏幕阈值越界时驱动摄像
/// 机滚动（下行 `>=132` → scroll_down；上行 `<100` → scroll_up；先滚后移）。

/// 旧 `ElevatorIdle 07:D7F0` / `ElevatorScrollXToCenter 07:D82E`：`Samus.x = $80`
/// 只写低 8 位，`Samus.hi` 不变。本模型 `name_table_page = name_table_page()` 由
/// x 第 9 位与 `vertical_page_flip` 合成，因此必须保留 x 的第 9 位。
fn set_elevator_player_x(player: &mut Player) {
    let page_bit = player.position.x & (1 << 8);
    player.position.x = page_bit | i32::from(ELEVATOR_START_X);
}

fn move_player_with_elevator(player: &mut Player, scroll: &mut ScrollState, upward: bool) {
    let y = (player.position.y & 255) as u8;
    let screen_y = y.wrapping_sub(scroll.viewport.scroll_y as u8);
    if upward {
        if screen_y < SCROLL_UP_TRIGGER {
            let _ = scroll.scroll_up();
        }
        let mut y = y;
        if y == 0 {
            // 旧 `SamusElevator 07:D468`：y==0 回绕 239 时 `ToggleSamusHi` 翻页。
            player.toggle_vertical_page_flip();
            y = SCREEN_HEIGHT;
        }
        player.position.y = i32::from(y.wrapping_sub(1));
    } else {
        if screen_y >= SCROLL_DOWN_TRIGGER {
            let _ = scroll.scroll_down();
        }
        let mut y = y.wrapping_add(1);
        if y == SCREEN_HEIGHT {
            // 旧 `SamusElevator 07:D442`：y==239 回绕 0 时 `ToggleSamusHi` 翻页。
            player.toggle_vertical_page_flip();
            y = 0;
        }
        player.position.y = i32::from(y);
    }
}

fn set_fade_out(elevator: &mut ElevatorRuntime) {
    elevator.anim_reset = ELEVATOR_FADE_OUT_RESET;
    elevator.anim_index = ELEVATOR_FADE_OUT;
    elevator.anim_delay = 0;
    elevator.passenger_anim_reset = PLAYER_FADE_OUT_RESET;
    elevator.passenger_anim_index = PLAYER_FADE_OUT;
}

fn set_fade_in(elevator: &mut ElevatorRuntime) {
    elevator.anim_reset = ELEVATOR_FADE_IN_RESET;
    elevator.anim_index = ELEVATOR_FADE_IN;
    elevator.anim_delay = 0;
    elevator.passenger_anim_reset = PLAYER_FADE_IN_RESET;
    elevator.passenger_anim_index = PLAYER_FADE_IN;
}

/// 无输入意图但需要构造 update 调用时的便利函数。
#[must_use]
pub fn no_input_intent() -> InputIntent {
    InputIntent::default()
}

/// 单测构造用：从类型字节与玩家位置构造一个电梯并触发一次计时（仅测试辅助）。
#[cfg(test)]
pub(crate) fn test_buttons(up: bool, down: bool) -> Buttons {
    Buttons {
        up,
        down,
        ..Buttons::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::HALF_HEIGHT;
    use crate::scroll::ScrollState;
    use crate::{PlayerAction, Viewport};

    fn test_system(elevator_type: u8) -> ElevatorSystem {
        ElevatorSystem {
            elevator: Some(ElevatorRuntime::new(elevator_type, 0)),
            palette_toggle: 0,
            palette_request: 0,
            palette_pending: 0,
            screen_enabled: true,
            display_sync_pending: 0,
            ending_requested: false,
            pending_area: None,
            frame_count: 0,
        }
    }

    fn scroll_at(map_x: u8, map_y: u8, direction: ScrollDirection) -> ScrollState {
        ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 0,
            map_x,
            map_y,
            direction,
        })
    }

    fn idle_intent(up: bool, down: bool) -> InputIntent {
        let mut intent = InputIntent::default();
        intent.held = test_buttons(up, down);
        intent
    }

    fn standing_on(elevator: &ElevatorRuntime, scroll_y: u8) -> Player {
        let mut player = Player::new_ready();
        player.position.x = i32::from(elevator.position_x);
        let y = elevator.position_y.wrapping_sub(ELEVATOR_HALF_HEIGHT + HALF_HEIGHT - 1);
        player.position.y = i32::from(y) + i32::from(scroll_y);
        player
    }

    #[test]
    fn decode_destination_matches_type_encoding() {
        assert_eq!(decode_destination(143), ElevatorDestination::Ending);
        assert_eq!(decode_destination(132), ElevatorDestination::Area(AreaId::from_raw(1)));
        for t in [128u8, 129, 130, 131, 133, 255] {
            assert_eq!(
                decode_destination(t),
                ElevatorDestination::Area(AreaId::from_raw(0)),
                "type={t}"
            );
        }
        for t in 0u8..=4 {
            assert_eq!(decode_destination(t), ElevatorDestination::Area(AreaId::from_raw(t)));
        }
    }

    #[test]
    fn idle_starts_only_when_on_top_and_pressing_matching_direction() {
        let mut system = test_system(132);
        let mut scroll = scroll_at(3, 14, ScrollDirection::Left);
        let mut player = standing_on(system.elevator.as_ref().unwrap(), 0);
        system.update(&mut player, &mut scroll, &idle_intent(false, true));
        assert_eq!(system.phase(), ElevatorPhase::Idle, "上行梯不响应下键");
        assert_eq!(player.action, PlayerAction::Standing);
        let elevator = system.elevator.clone().unwrap();
        // 不在顶面不触发。
        let mut off_top = Player::new_ready();
        off_top.position.x = i32::from(elevator.position_x);
        off_top.position.y = i32::from(elevator.position_y);
        system.update(&mut off_top, &mut scroll, &idle_intent(true, false));
        assert_eq!(system.phase(), ElevatorPhase::Idle, "不在顶面不启动");
        // 正确方向触发。
        system.update(&mut player, &mut scroll, &idle_intent(true, false));
        assert_eq!(system.phase(), ElevatorPhase::ScrollXToCenter);
        assert_eq!(player.action, PlayerAction::Elevator);
        assert_eq!((player.position.x, player.position.y), (128, 112));

        let mut down = test_system(1);
        let mut down_scroll = scroll_at(3, 14, ScrollDirection::Left);
        let mut down_player = standing_on(down.elevator.as_ref().unwrap(), 0);
        down.update(&mut down_player, &mut down_scroll, &idle_intent(true, false));
        assert_eq!(down.phase(), ElevatorPhase::Idle, "下行梯不响应上键");
        down.update(&mut down_player, &mut down_scroll, &idle_intent(false, true));
        assert_eq!(down.phase(), ElevatorPhase::ScrollXToCenter);
    }

    #[test]
    fn on_top_check_uses_screen_y_not_world_y() {
        let system = test_system(132);
        let elevator = system.elevator.as_ref().unwrap();
        let mut player = standing_on(elevator, 0);
        assert!(is_player_on_top(elevator, &player, 0));
        assert!(!is_player_on_top(elevator, &player, 5), "世界 y 需要按 scroll_y 折算");
        player.position.x = i32::from(elevator.position_x + ELEVATOR_HALF_WIDTH + HALF_WIDTH + 1);
        assert!(!is_player_on_top(elevator, &player, 0), "横向超出半径和");
    }

    #[test]
    fn scroll_x_to_center_moves_camera_then_selects_vertical_direction() {
        let mut system = test_system(132);
        let elevator = system.elevator.as_mut().unwrap();
        elevator.phase = ElevatorPhase::ScrollXToCenter;
        let mut player = Player::new_ready();
        player.position.x = 10;
        let mut scroll = ScrollState::new(Viewport {
            scroll_x: 1,
            scroll_y: 0,
            map_x: 5,
            map_y: 7,
            direction: ScrollDirection::Left,
        });
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(scroll.viewport.scroll_x, 0);
        assert_eq!(system.phase(), ElevatorPhase::ScrollXToCenter);
        assert_eq!(player.position.x, 128);
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(system.phase(), ElevatorPhase::DepartureMove);
        assert_eq!(scroll.viewport.direction, ScrollDirection::Up);

        let mut right = test_system(132);
        right.elevator.as_mut().unwrap().phase = ElevatorPhase::ScrollXToCenter;
        let mut right_scroll = scroll_at(5, 7, ScrollDirection::Right);
        right.update(&mut player, &mut right_scroll, &IdleOrNone::intent());
        assert_eq!(right.phase(), ElevatorPhase::DepartureMove);
        assert_eq!(right_scroll.viewport.direction, ScrollDirection::Down);
    }

    struct IdleOrNone;
    impl IdleOrNone {
        fn intent() -> InputIntent {
            InputIntent::default()
        }
    }

    #[test]
    fn departure_move_moves_player_and_elevator_then_enters_scroll_y() {
        let mut system = test_system(132);
        let elevator = system.elevator.as_mut().unwrap();
        elevator.phase = ElevatorPhase::DepartureMove;
        elevator.position_y = 132;
        let mut player = Player::new_ready();
        player.position.x = 128;
        player.position.y = 150;
        let mut scroll = scroll_at(5, 7, ScrollDirection::Up);
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(player.position.y, 149);
        assert_eq!(system.elevator.as_ref().unwrap().position_y, 131);
        assert_eq!(system.phase(), ElevatorPhase::ScrollY);
    }

    #[test]
    fn scroll_y_continues_scrolling_and_sets_fade_animations_at_zero() {
        let mut system = test_system(132);
        system.elevator.as_mut().unwrap().phase = ElevatorPhase::ScrollY;
        let mut player = Player::new_ready();
        let mut scroll = ScrollState::new(Viewport {
            scroll_x: 0,
            scroll_y: 10,
            map_x: 5,
            map_y: 7,
            direction: ScrollDirection::Up,
        });
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(scroll.viewport.scroll_y, 9);
        assert_eq!(system.phase(), ElevatorPhase::ScrollY);

        scroll.viewport.scroll_y = 0;
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        let e = system.elevator.as_ref().unwrap();
        assert_eq!(e.anim_reset, ELEVATOR_FADE_OUT_RESET);
        assert_eq!(e.anim_index, ELEVATOR_FADE_OUT);
        assert_eq!(e.passenger_anim_reset, PLAYER_FADE_OUT_RESET);
        assert_eq!(e.passenger_anim_index, PLAYER_FADE_OUT);
        assert_eq!(system.phase(), ElevatorPhase::FadeOut);
        assert_eq!(e.timer, FADE_TIMER);
    }

    #[test]
    fn fade_out_to_transition_to_fade_in_then_arrival_and_stop() {
        let mut system = test_system(132);
        system.elevator.as_mut().unwrap().phase = ElevatorPhase::FadeOut;
        let mut player = Player::new_ready();
        let mut scroll = scroll_at(5, 7, ScrollDirection::Up);
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(system.phase(), ElevatorPhase::Transition);

        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        let e = system.elevator.as_ref().unwrap();
        assert_eq!(system.palette_toggle, 7);
        assert_eq!(
            system.palette_request, 7,
            "Norfair(1)<2 的 Select 前请求用 PaletteToggle"
        );
        assert_eq!(system.palette_pending, 2, "帧末经 SelectSamusPalette 覆写（无装备=2）");
        assert_eq!(system.display_sync_pending, 1);
        assert!(system.screen_enabled);
        assert_eq!(system.pending_area, Some(AreaId::from_raw(1)));
        assert_eq!(e.anim_reset, ELEVATOR_FADE_IN_RESET);
        assert_eq!(e.anim_index, ELEVATOR_FADE_IN);
        assert_eq!(e.passenger_anim_reset, PLAYER_FADE_IN_RESET);
        assert_eq!(e.passenger_anim_index, PLAYER_FADE_IN);
        assert_eq!(system.phase(), ElevatorPhase::FadeIn);
        assert_eq!(e.timer, FADE_TIMER);

        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        let e = system.elevator.as_ref().unwrap();
        assert_eq!(e.anim_frame, ELEVATOR_FRAME);
        assert_eq!(e.passenger_anim_reset, PLAYER_FRONT_ANIM);
        assert_eq!(e.passenger_anim_index, PLAYER_FRONT_ANIM);
        assert_eq!(system.phase(), ElevatorPhase::ArrivalMove);

        system.elevator.as_mut().unwrap().position_y = 132;
        player.position.y = 150;
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(system.phase(), ElevatorPhase::Stop);
        let e = system.elevator.as_ref().unwrap();
        assert_eq!(e.position_y, 131);

        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(system.phase(), ElevatorPhase::Idle);
        assert_eq!(system.elevator.as_ref().unwrap().elevator_type, 4);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(scroll.viewport.direction, ScrollDirection::Right);
        assert_eq!(
            system.destination(),
            Some(ElevatorDestination::Area(AreaId::from_raw(4)))
        );
    }

    #[test]
    fn frame_end_palette_pending_applies_select_formula_with_gear() {
        let mut system = test_system(2);
        system.elevator.as_mut().unwrap().phase = ElevatorPhase::Transition;
        let mut player = Player::new_ready();
        player.abilities = player.abilities.with(AbilitySet::VARIA_SUIT);
        player.missile_mode = true;
        let mut scroll = scroll_at(5, 7, ScrollDirection::Down);
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(system.palette_request, 1);
        assert_eq!(system.palette_pending, 5);
        assert_eq!(system.palette_pending, selected_palette_pending(&player));

        let mut plain = test_system(2);
        plain.elevator.as_mut().unwrap().phase = ElevatorPhase::Transition;
        let mut plain_player = Player::new_ready();
        let mut plain_scroll = scroll_at(5, 7, ScrollDirection::Down);
        plain.update(&mut plain_player, &mut plain_scroll, &IdleOrNone::intent());
        assert_eq!(plain.palette_pending, 2);
    }

    #[test]
    fn transition_uses_fixed_palette_for_special_areas_and_ending_sets_request() {
        let mut system = test_system(2);
        system.elevator.as_mut().unwrap().phase = ElevatorPhase::Transition;
        let mut player = Player::new_ready();
        let mut scroll = scroll_at(5, 7, ScrollDirection::Down);
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        assert_eq!(system.palette_request, 1, "Kraid(2) Select 前请求固定 1");
        assert_eq!(system.palette_pending, 2, "帧末经 SelectSamusPalette 覆写（无装备=2）");
        assert_eq!(system.pending_area, Some(AreaId::from_raw(2)));
        assert_eq!(system.phase(), ElevatorPhase::FadeIn);

        let mut ending = test_system(143);
        ending.elevator.as_mut().unwrap().phase = ElevatorPhase::Transition;
        let mut ending_scroll = scroll_at(5, 7, ScrollDirection::Down);
        ending.update(&mut player, &mut ending_scroll, &IdleOrNone::intent());
        assert!(ending.ending_requested);
        assert_eq!(ending.pending_area, None);
        assert_eq!(ending.palette_toggle, 0);
        assert_eq!(ending.phase(), ElevatorPhase::Transition);
    }

    #[test]
    fn downward_stop_flips_type_but_keeps_direction_when_arriving_upward() {
        let mut system = test_system(1);
        system.elevator.as_mut().unwrap().phase = ElevatorPhase::Stop;
        let mut player = Player::new_ready();
        let mut scroll = scroll_at(5, 7, ScrollDirection::Down);
        system.update(&mut player, &mut scroll, &IdleOrNone::intent());
        let e = system.elevator.as_ref().unwrap();
        assert_eq!(e.elevator_type, 129);
        assert_eq!(system.phase(), ElevatorPhase::Idle);
        assert_eq!(scroll.viewport.direction, ScrollDirection::Down, "上行落点不翻转方向");
    }

    #[test]
    fn empty_system_reports_empty_and_reloads_room_elevator() {
        let mut system = ElevatorSystem::new(
            &RoomState {
                area: AreaId::from_raw(0),
                room: 0,
                layout: crate::RoomLayout {
                    columns: 32,
                    rows: 30,
                    cells: Vec::new(),
                    palette: 0,
                },
                doors: Vec::new(),
                elevators: Vec::new(),
                elevator_types: Vec::new(),
                enemies: Vec::new(),
                pipe_bug_holes: Vec::new(),
                special_items: Vec::new(),
                special_spawns: Vec::new(),
                statues: Vec::new(),
                palette_change: None,
                destroyed_tiles: Vec::new(),
                other_layout: None,
                other_doors: Vec::new(),
                other_enemies: Vec::new(),
                other_pipe_bug_holes: Vec::new(),
                other_special_items: Vec::new(),
                other_special_spawns: Vec::new(),
                other_tourian_items: Vec::new(),
                tourian_items: Vec::new(),
                other_statues: Vec::new(),
                other_elevators: Vec::new(),
                other_elevator_types: Vec::new(),
                other_palette_change: None,
                other_destroyed_tiles: Vec::new(),
                active_page: 0,
                layout_cell: crate::MapCell::new(0, 0),
                other_layout_cell: None,
            },
            0,
        );
        assert_eq!(system.phase(), ElevatorPhase::Empty);
        assert_eq!(system.destination(), None);
        system.elevator = Some(ElevatorRuntime::new(132, 0));
        assert_eq!(system.phase(), ElevatorPhase::Idle);
        assert_eq!(
            system.destination(),
            Some(ElevatorDestination::Area(AreaId::from_raw(1)))
        );
    }
}

// ---- 自 game-domain::elevator 合并（D0.2 概念所有权重构） ----
// 电梯与区域切换语义类型。

use crate::ids::AreaId;

/// 电梯运行相位（与十态状态机一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ElevatorPhase {
    /// 0：空/退出子状态。
    #[default]
    Empty,
    /// 1：空闲等待玩家。
    Idle,
    /// 2：横向滚动到居中。
    ScrollXToCenter,
    /// 3：过渡前的竖移动。
    DepartureMove,
    /// 4：纵向滚动到目标偏移。
    ScrollY,
    /// 5：淡出。
    FadeOut,
    /// 6：跨区域切换核。
    Transition,
    /// 7：淡入。
    FadeIn,
    /// 8：过渡后的竖移动。
    ArrivalMove,
    /// 9：停止并换向。
    Stop,
}

impl ElevatorPhase {
    /// 十个相位（按状态机次序）。
    pub const ALL: [ElevatorPhase; 10] = [
        ElevatorPhase::Empty,
        ElevatorPhase::Idle,
        ElevatorPhase::ScrollXToCenter,
        ElevatorPhase::DepartureMove,
        ElevatorPhase::ScrollY,
        ElevatorPhase::FadeOut,
        ElevatorPhase::Transition,
        ElevatorPhase::FadeIn,
        ElevatorPhase::ArrivalMove,
        ElevatorPhase::Stop,
    ];
}

/// 电梯去向。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElevatorDestination {
    /// 前往指定区域。
    Area(AreaId),
    /// 结局请求（后续切片消费）。
    Ending,
}

/// 电梯运行状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElevatorState {
    /// 当前相位。
    pub phase: ElevatorPhase,
    /// 目的地。
    pub destination: ElevatorDestination,
}

impl ElevatorState {
    /// 以目标目的地新建一个空相位电梯状态。
    #[must_use]
    pub const fn new(destination: ElevatorDestination) -> Self {
        Self {
            phase: ElevatorPhase::Empty,
            destination,
        }
    }
}

#[cfg(test)]
mod domain_tests {
    use super::{ElevatorDestination, ElevatorPhase, ElevatorState};
    use crate::ids::AreaId;

    #[test]
    fn all_ten_phases_are_distinct_and_ordered() {
        assert_eq!(
            ElevatorPhase::ALL,
            [
                ElevatorPhase::Empty,
                ElevatorPhase::Idle,
                ElevatorPhase::ScrollXToCenter,
                ElevatorPhase::DepartureMove,
                ElevatorPhase::ScrollY,
                ElevatorPhase::FadeOut,
                ElevatorPhase::Transition,
                ElevatorPhase::FadeIn,
                ElevatorPhase::ArrivalMove,
                ElevatorPhase::Stop,
            ]
        );
        assert_eq!(ElevatorPhase::ALL.len(), 10);
        for (index, phase) in ElevatorPhase::ALL.iter().enumerate() {
            for other in &ElevatorPhase::ALL[index + 1..] {
                assert_ne!(phase, other);
            }
        }
    }

    #[test]
    fn new_elevator_starts_empty_with_destination() {
        let destination = ElevatorDestination::Area(AreaId::from_raw(2));
        let elevator = ElevatorState::new(destination);
        assert_eq!(elevator.phase, ElevatorPhase::Empty);
        assert_eq!(elevator.destination, destination);
    }

    #[test]
    fn ending_destination_is_distinct_from_area() {
        assert_ne!(
            ElevatorDestination::Ending,
            ElevatorDestination::Area(AreaId::from_raw(4))
        );
    }
}
