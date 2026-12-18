//! 阶段 1 组合内核：标题 → 开始 → 第一房间（WP1.2/WP1.3 Task 6）。
//!
//! 语义来源：`docs/spec/modern-kernel-foundation.md` §4.1–§4.5 与 oracle
//! `boot-title-start` / `case-001` 时间线（f310/f350 START、f351 模式切换、
//! f362 玩家就绪、f802 起响应输入）。时间线完全由 [`TitleFlow`] 与
//! [`Player`] 组合表达，本模块只负责按 oracle 对齐的 tick 顺序调度。
//!
//! 本模块确定性、无 I/O、无平台依赖；房间内容在 [`Sim::new`] 时一次性加载。

use game_domain::{
    AbilitySet, Buttons, ElevatorDestination, ElevatorPhase, GameEvent, InputFrame, Mode,
    PlayerAction, RoomLayout,
};

use crate::content::{room_load_freeze_ticks, START_AREA, START_ROOM};
use crate::door::DoorSystem;
use crate::elevator::ElevatorSystem;
use crate::flow::{FlowOutcome, TitleFlow, TitlePhase};
use crate::input::InputDecoder;
use crate::player::{Player, PlayerEvent};
use crate::projectile::Projectile;
use crate::room::RoomState;
use crate::scroll::ScrollState;
use crate::weapons::WeaponSystem;
use crate::world::WorldState;

/// 模式切换后进入房间的过渡 tick 数（f352..=f361，共 10 tick）。
const GAME_ENTERING_TICKS: u32 = 10;
/// 玩家就绪后的开场控制锁 tick 数（f362..=f801，共 440 tick）。
const INTRO_LOCK_TICKS: u32 = 440;
/// 载房工作量模型使用的 RoomRAM 数据页基址（旧两页对已校准房间结果一致）。
const ROOM_LOAD_DATA_BASE: u16 = 24576;

/// 载房冻结窗（邻房请求触发后，按旧 `iter_bogged` 语义跨越的 tick）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoomLoadWindow {
    remaining_ticks: u8,
    target_room: u8,
    /// 门过渡滚屏触发载房：旧 core 的两次 ScrollDoor 调用被载房窗拆开，重活恢复拍执行挂起的第二次调用。
    door_scroll_split: bool,
    split_step: u8,
}

/// 流程级结局请求（阶段 2 S1：死亡动画结束后请求 GameOver；S5 消费）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    GameOverRequest,
    EndingRequest,
}

/// 阶段 1/2 组合模拟内核。
#[derive(Debug, Clone)]
pub struct Sim {
    mode: Mode,
    flow: TitleFlow,
    player: Option<Player>,
    room: RoomState,
    world: WorldState,
    doors: DoorSystem,
    elevators: ElevatorSystem,
    weapons: WeaponSystem,
    /// 已写回 `RoomState` 的 `WeaponSystem.destroyed_tiles` 前缀长度（按房/页作用域应用）。
    applied_weapon_destroyed: usize,
    pending_mode_switch: bool,
    entering_remaining: u32,
    intro_lock_remaining: u32,
    decoder: InputDecoder,
    prev_held: Buttons,
    tick_count: u32,
    room_load_window: Option<RoomLoadWindow>,
}

impl Sim {
    /// 从起始房间内容创建模拟；内容缺失（资产包未就绪/解析失败）返回 `None`。
    pub fn new() -> Option<Self> {
        let mut world = WorldState::new();
        let room = RoomState::load(
            START_AREA,
            START_ROOM,
            world.viewport.map_x,
            world.viewport.map_y,
            world.viewport.direction,
        )?;
        let doors = DoorSystem::new(
            &room.doors,
            room.active_page(),
            world.viewport.map_x,
            world.viewport.map_y,
        );
        let elevators = ElevatorSystem::new(&room, world.scroll.display_page);
        elevators.sync_world(&mut world);
        Some(Self {
            mode: Mode::Title,
            flow: TitleFlow::new(),
            player: None,
            room,
            world,
            doors,
            elevators,
            weapons: WeaponSystem::new(),
            applied_weapon_destroyed: 0,
            pending_mode_switch: false,
            entering_remaining: 0,
            intro_lock_remaining: 0,
            decoder: InputDecoder::new(),
            prev_held: Buttons::none(),
            tick_count: 0,
            room_load_window: None,
        })
    }

    /// 当前顶层模式。
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// 玩家当前语义状态；尚未就绪/尚未创建时为 `None`。
    pub fn player(&self) -> Option<&Player> {
        self.player.as_ref()
    }

    /// 玩家当前语义状态（可变；仅供壳层 `provisions` 边界写入，仿真 tick 不借此绕行）。
    pub fn player_mut(&mut self) -> Option<&mut Player> {
        self.player.as_mut()
    }

    /// 当前房间语义格（只读）。
    pub fn room_layout(&self) -> &RoomLayout {
        &self.room.layout
    }

    /// 当前房间内容状态（只读；S2 Task 2 起由 `Sim` 持有）。
    pub fn room_state(&self) -> &RoomState {
        &self.room
    }

    /// 世界语义状态（只读；S2 Task 1 起由 `Sim` 持有，S1 行为不变）。
    pub fn world(&self) -> &WorldState {
        &self.world
    }

    /// `world()` 的带状态名别名（计划接口名，保持兼容）。
    pub fn world_state(&self) -> &WorldState {
        &self.world
    }

    /// 当前 HUD 语义状态：以 `world.hud` 为基，玩家存在时同步其能量/导弹语义。
    ///
    /// S2 尚无能量罐/逃生计时事件源，`energy_tanks` 与 `escape_timer` 保持世界侧输入值。
    pub fn hud(&self) -> game_domain::Hud {
        let mut hud = self.world.hud;
        if let Some(player) = self.player.as_ref() {
            hud.health = player.health.energy;
            hud.missiles = player.missiles;
            hud.max_missiles = player.max_missiles;
        }
        hud
    }

    /// 当前视野横向像素偏移（`world.scroll_x` 投影源）。
    pub fn scroll_x(&self) -> u8 {
        self.world.viewport.scroll_x
    }

    /// 当前视野纵向像素偏移（`world.scroll_y` 投影源）。
    pub fn scroll_y(&self) -> u8 {
        self.world.viewport.scroll_y
    }

    /// 当前世界图横向坐标（`world.map_x` 投影源）。
    pub fn map_x(&self) -> u8 {
        self.world.viewport.map_x
    }

    /// 当前世界图纵向坐标（`world.map_y` 投影源）。
    pub fn map_y(&self) -> u8 {
        self.world.viewport.map_y
    }

    /// 当前滚动方向（`world.scroll_direction` 投影源）。
    pub fn scroll_direction(&self) -> game_domain::ScrollDirection {
        self.world.viewport.direction
    }

    /// 门系统（只读；S2 Task 4 起由 `Sim` 持有）。
    pub fn door_system(&self) -> &DoorSystem {
        &self.doors
    }

    /// 电梯系统（只读；S2 Task 5 起由 `Sim` 持有）。
    pub fn elevator_system(&self) -> &ElevatorSystem {
        &self.elevators
    }

    /// 电梯系统可变访问（呈现/测试构造语义状态；生产逻辑仍走 `tick`）。
    pub fn elevator_system_mut(&mut self) -> &mut ElevatorSystem {
        &mut self.elevators
    }

    /// 当前电梯阶段。
    pub fn elevator_phase(&self) -> ElevatorPhase {
        self.elevators.phase()
    }

    /// 当前电梯目的地；无电梯时为 `None`。
    pub fn elevator_destination(&self) -> Option<ElevatorDestination> {
        self.elevators.destination()
    }

    /// 结局梯是否已登记结局请求（S5 消费；S2 只登记）。
    pub fn ending_requested(&self) -> bool {
        self.elevators.ending_requested
    }

    /// 旧 `DoorEntryStatus` 语义投影（门过渡内部状态）。
    pub fn door_entry_status(&self) -> u8 {
        self.doors.entry_status()
    }

    /// 旧 `DoorScrollStatus` 语义投影。
    pub fn door_scroll_status(&self) -> u8 {
        self.doors.scroll_status()
    }

    /// 当前 3 个投射物槽（只读）。
    pub fn projectiles(&self) -> &[Projectile; 3] {
        &self.weapons.projectiles
    }

    /// 玩家能力集合；玩家尚未创建时为 `None`。
    pub fn abilities(&self) -> Option<AbilitySet> {
        self.player.as_ref().map(|player| player.abilities)
    }

    /// 已被武器摧毁的可炸瓦片（语义格坐标，按发现顺序、去重）。
    pub fn destroyed_tiles(&self) -> &[(u8, u8)] {
        &self.weapons.destroyed_tiles
    }

    /// 流程级结局请求（S1：死亡动画结束后的 `GameOverRequest`）。
    pub fn outcome(&self) -> Option<Outcome> {
        if self.elevators.ending_requested {
            return Some(Outcome::EndingRequest);
        }
        self.player
            .as_ref()
            .filter(|player| player.game_over_requested())
            .map(|_| Outcome::GameOverRequest)
    }

    /// 契约 `world.room`（旧 RoomNumber $5A 语义）：标题为 0，游戏稳定态为 0xFF，
    /// 载房窗内为请求目标房号。中间游标帧不参与 S2 契约比较。
    pub fn contract_room_number(&self) -> u8 {
        if self.mode == Mode::Title {
            0
        } else {
            match self.room_load_window {
                Some(window) => window.target_room,
                None => 255,
            }
        }
    }

    /// 载房冻结窗剩余 tick（0 表示不在窗内；诊断/测试）。
    pub fn room_load_window_remaining(&self) -> u8 {
        self.room_load_window
            .map_or(0, |window| window.remaining_ticks)
    }

    /// 标题/开始流程当前相位。
    pub fn title_phase(&self) -> TitlePhase {
        self.flow.phase()
    }

    /// 已推进的 tick 数（从 0 开始，每次 [`Sim::tick`] 加 1）。
    pub fn tick_count(&self) -> u32 {
        self.tick_count
    }

    /// 推进一个 tick，返回本 tick 产生的事件（产生顺序由规格 §4.6 固定）。
    pub fn tick(&mut self, input: &InputFrame) -> Vec<GameEvent> {
        let held = input.held;
        let mut events = Vec::new();
        let mut scroll_after_tick: Option<ScrollState> = None;
        let mut pending_elevator_area: Option<game_domain::AreaId> = None;
        let mut door_scroll_load_triggered = false;
        // ① 输入意图每 tick 解码（含 Title 期），状态跨 Title→Game 连续维护。
        let intent = self.decoder.decode(held);
        // 载房冻结窗：旧核心 `iter_bogged` 让出主循环；本 tick 不推进世界/玩家，
        // 最后一拍完成邻房加载并兑现挂起的水平像素。
        if self.mode == Mode::Game && self.room_load_window.is_some() {
            if self
                .room_load_window
                .as_ref()
                .is_some_and(|window| window.door_scroll_split)
            {
                // 门过渡滚屏触发的邻房载入：旧 core/ROM 的两次 ScrollDoor 调用被载房窗
                // 拆开——触发拍只执行第一次调用，冻结一拍后恢复拍执行挂起的第二次调用，
                // 再冻结一拍（共两个掉帧窗），之后恢复正常 GameEngine。
                let step = self
                    .room_load_window
                    .as_ref()
                    .expect("room_load_window checked above")
                    .split_step;
                match step {
                    0 => {
                        let window = self
                            .room_load_window
                            .as_mut()
                            .expect("room_load_window checked above");
                        window.split_step = 1;
                    }
                    1 => {
                        let window = self
                            .room_load_window
                            .as_mut()
                            .expect("room_load_window checked above");
                        let target_room = window.target_room;
                        window.split_step = 2;
                        window.remaining_ticks = 1;
                        self.finish_room_load(target_room);
                        // 以世界滚动状态为基准（其 pending 房间已在本窗开始拍消费），
                        // 避免沿用玩家缓存里残留的 pending 房间再次建窗。
                        let mut scroll =
                            ScrollState::from_parts(self.world.viewport, self.world.scroll.clone());
                        if let Some(player) = self.player.as_ref() {
                            let screen_x = (player.position.x & 255) as u8;
                            self.doors.scroll_door(&mut scroll, screen_x);
                        }
                        if let Some(player) = self.player.as_mut() {
                            player.set_scroll_state(scroll.clone());
                        }
                        self.apply_scroll_after_tick(scroll, false);
                    }
                    _ => {
                        self.room_load_window = None;
                    }
                }
                self.prev_held = held;
                self.tick_count += 1;
                return events;
            }
            let complete = {
                let window = self
                    .room_load_window
                    .as_mut()
                    .expect("room_load_window checked above");
                if window.remaining_ticks > 1 {
                    window.remaining_ticks -= 1;
                    false
                } else {
                    true
                }
            };
            if complete {
                let window = self
                    .room_load_window
                    .take()
                    .expect("room_load_window checked above");
                self.finish_room_load(window.target_room);
            }
            self.prev_held = held;
            self.tick_count += 1;
            return events;
        }
        // ② 投射物更新先于玩家 tick：本 tick 新生成的弹不会在本 tick 移动。
        if let Some(player) = self.player.as_ref() {
            self.weapons.sync_from_player(player);
        }
        self.weapons.update_projectiles(&self.room.layout);
        // 本 tick 新破坏的可炸瓦写回当前房间格（后续碰撞/呈现读同一负载）。
        // 只应用本 tick 新增的记录：武器记录跨房间累计，不能把旧房坐标重放进新房页。
        let applied = self
            .applied_weapon_destroyed
            .min(self.weapons.destroyed_tiles.len());
        let new_destroyed = self.weapons.destroyed_tiles[applied..].to_vec();
        self.applied_weapon_destroyed = self.weapons.destroyed_tiles.len();
        for (column, row) in new_destroyed {
            self.room.destroy_tile(column, row);
        }
        let door_hits = self.weapons.door_hits.clone();
        if !door_hits.is_empty() {
            self.doors.apply_weapon_hits(&door_hits, &self.room.layout);
        }

        if self.pending_mode_switch {
            // ① 上 tick StartMenu 确认：本 tick 切到 Game；跳过 ②–③ 的递减/建玩家，
            //    仍执行 ④。事件发在切换 tick（f351）。
            self.pending_mode_switch = false;
            self.mode = Mode::Game;
            self.player = None;
            self.entering_remaining = GAME_ENTERING_TICKS;
            push_event(&mut events, GameEvent::GameModeChanged { mode: Mode::Game });
        } else if self.mode == Mode::Title {
            // ② 标题/开始状态机；确认意图在下一 tick 由 ① 执行。
            if self.flow.tick(&held, &self.prev_held) == FlowOutcome::StartGame {
                self.pending_mode_switch = true;
            }
        } else if self.mode == Mode::Game {
            // ③ 进入房间过渡（f352..=f361 递减 10 次），随后在 f362 建玩家并启动
            //    开场控制锁（f362..=f801），f802 起才 tick 玩家。
            if self.entering_remaining > 0 {
                self.entering_remaining -= 1;
            } else if self.player.is_none() {
                self.player = Some(Player::new_ready());
                self.intro_lock_remaining = INTRO_LOCK_TICKS;
            }
            if self.player.is_some() && self.intro_lock_remaining > 0 {
                self.intro_lock_remaining -= 1;
            } else if let Some(player) = self.player.as_mut() {
                // ③ 玩家动作/物理，产生本 tick 的武器意图与玩家事件。
                // 滚屏/相机状态在本 tick 物理前同步（独立 Player 单测使用默认状态）。
                player.set_scroll_state(ScrollState::from_parts(
                    self.world.viewport,
                    self.world.scroll.clone(),
                ));
                // 门过渡滚屏每帧两次（2px/帧），先于本帧玩家与门状态机。
                // 门挡：当前房间左右门挡住跨房边界的像素滚屏（门过渡滚屏不受此挡）。
                let mut scroll_blocks = 0u8;
                if player.action != PlayerAction::EnteringDoor {
                    for door in self.doors.doors() {
                        match door.side {
                            game_domain::DoorSide::Left => {
                                scroll_blocks |= crate::scroll::SCROLL_BLOCK_LEFT;
                            }
                            game_domain::DoorSide::Right => {
                                scroll_blocks |= crate::scroll::SCROLL_BLOCK_RIGHT;
                            }
                        }
                    }
                }
                let mut scroll = player.scroll_state().clone();
                scroll.set_scroll_blocks(scroll_blocks);
                player.set_scroll_state(scroll);
                let screen_x = (player.position.x & 255) as u8;
                let mut scroll = player.scroll_state().clone();
                self.doors.scroll_door(&mut scroll, screen_x);
                if scroll.runtime.pending_room.is_some() {
                    door_scroll_load_triggered = true;
                } else {
                    self.doors.scroll_door(&mut scroll, screen_x);
                }
                player.set_scroll_state(scroll);
                let was_entering = player.action == PlayerAction::EnteringDoor;
                let player_tick = player.tick(&intent, &self.room.layout);
                let mut player_events = player_tick.events;
                // ④ 处理本 tick 固定化的开火/炸弹放置请求（不重查 post-tick 状态）。
                if let Some(request) = player_tick.fire {
                    self.weapons.fire(request, player, &mut player_events);
                }
                if let Some(request) = player_tick.place_bomb {
                    self.weapons.place_bomb(request, player, &mut player_events);
                }
                // ⑤ 帧尾 SELECT 导弹模式切换（下一 tick 生效）。
                self.weapons.check_missile_toggle(&intent, player);
                // 门内处理：进门期间推进延迟/位移；否则检测通道瓦触发进门（含居中续步）。
                if was_entering {
                    self.doors.samus_door_handler(player);
                } else {
                    let mut scroll = player.scroll_state().clone();
                    if self.doors.samus_enter_door(player, &mut scroll) {
                        player.set_scroll_state(scroll);
                    }
                }
                // UpdateAllDoors：门槽状态机（七态）。
                let screen_x = (player.position.x & 255) as u8;
                let player_page = ((player.position.x >> 8) & 1) as u8;
                let frame_count = self.tick_count;
                self.doors
                    .update_all(&mut self.room, screen_x, player_page, frame_count);
                // 电梯十态：本 tick 玩家物理之后推进（旧 UpdateElevator 在玩家/门链后）。
                let mut elevator_scroll = player.scroll_state().clone();
                self.elevators.update(player, &mut elevator_scroll, &intent);
                player.set_scroll_state(elevator_scroll);
                self.elevators.sync_world(&mut self.world);
                if let Some(area) = self.elevators.take_pending_area() {
                    pending_elevator_area = Some(area);
                }
                // ⑥ 事件映射并按固定顺序插入。
                for event in player_events {
                    let mapped = match event {
                        PlayerEvent::Jumped => GameEvent::PlayerJumped,
                        PlayerEvent::Shot => GameEvent::PlayerShot,
                        PlayerEvent::BeamFired => GameEvent::PlayerBeamFired,
                        PlayerEvent::MissileFired => GameEvent::PlayerMissileFired,
                        PlayerEvent::BombPlaced => GameEvent::PlayerBombPlaced,
                        PlayerEvent::Damaged { health } => GameEvent::PlayerDamaged { health },
                        PlayerEvent::Died => GameEvent::PlayerDied,
                    };
                    push_event(&mut events, mapped);
                }
                // ⑦ 玩家物理内的滚屏结果本 tick 尾部回写世界并处理邻房/显示页切换。
                scroll_after_tick = Some(player.scroll_state().clone());
            }
        }
        // HUD 呈现投影：把玩家能量/导弹语义同步到世界 HUD（不改变游戏逻辑）。
        if let Some(player) = self.player.as_ref() {
            self.world.hud.health = player.health.energy;
            self.world.hud.missiles = player.missiles;
            self.world.hud.max_missiles = player.max_missiles;
        }
        if let Some(area) = pending_elevator_area {
            self.switch_area(area);
        } else if let Some(scroll) = scroll_after_tick {
            self.apply_scroll_after_tick(scroll, door_scroll_load_triggered);
        }

        // ④ 记录本 tick 按住集合供下一 tick 检测按下沿，并累计 tick。
        self.prev_held = held;
        self.tick_count += 1;
        events
    }

    /// 电梯换区：只登记新区域数据并重载同序号房间；滚动、地图坐标、房间号保持行程状态。
    ///
    /// 语义对齐旧 `elev_D8BF`（`InArea`/`CopyAreaPointers`/`DestroyEnemies` 的可观察部分）：
    /// 不执行 `more_init` 的视口/地图重置，也不清 Samus 武器系统；音频/演出/结局留给 S5。
    fn switch_area(&mut self, area: game_domain::AreaId) {
        let raw = area.raw();
        // 旧 `ElevatorD8BF`/`CopyAreaPointers` 只换区域数据指针，不改滚动、地图位置与房间号；
        // 保持行程中的 scroll/map/room 上下文，仅按目标区域重载当前房间内容。
        let room_no = self.room.room;
        let viewport = self.world.viewport;
        self.world.area = area;
        if let Some(room) = RoomState::load(
            raw,
            room_no,
            viewport.map_x,
            viewport.map_y,
            viewport.direction,
        ) {
            self.room = room;
            self.world.room = Some(game_domain::RoomKey::new(area, room_no));
            self.doors = DoorSystem::new(
                &self.room.doors,
                self.room.active_page(),
                viewport.map_x,
                viewport.map_y,
            );
        }
        // `DestroyEnemies` 清的是敌人槽，不清 Samus 武器/投射物系统。
        self.elevators.sync_world(&mut self.world);
    }

    /// 回写玩家物理内的滚屏结果：视口/运行态、邻房载房窗请求、玩家显示页切换。
    fn apply_scroll_after_tick(&mut self, scroll: ScrollState, door_scroll_load_triggered: bool) {
        self.world.viewport = scroll.viewport;
        self.world.scroll = scroll.runtime;
        if let Some(room) = self.world.scroll.pending_room.take() {
            let area = self.world.area.raw();
            let ticks = room_load_freeze_ticks(area, room, ROOM_LOAD_DATA_BASE).unwrap_or(1);
            self.room_load_window = Some(RoomLoadWindow {
                remaining_ticks: ticks,
                target_room: room,
                door_scroll_split: door_scroll_load_triggered,
                split_step: 0,
            });
            if let Some(player) = self.player.as_mut() {
                player.set_load_consumed_frame(true);
            }
            // 新邻房在冻结窗末加载；本 tick 不切换房间页。
            return;
        }
        if let Some(player) = self.player.as_ref() {
            // 玩家绝对像素 x 的 256 边界奇偶决定所在显示页（旧 hi 页语义投影）。
            let page = ((player.position.x >> 8) & 1) as u8;
            if self.room.activate_page(page) {
                self.doors.activate_page(self.room.active_page());
                self.reload_elevator_if_idle();
            }
        }
    }

    /// 载房窗完成：加载邻房内容、兑现挂起的水平像素并同步显示页/门/电梯。
    fn finish_room_load(&mut self, room: u8) {
        let area = self.world.area;
        let viewport = self.world.viewport;
        if self
            .room
            .load_neighbor(room, viewport.map_x, viewport.map_y, viewport.direction)
        {
            self.world.room = Some(game_domain::RoomKey::new(area, room));
            let other_page = self.room.active_page() ^ 1;
            let other_doors = self.room.other_doors.clone();
            self.doors
                .load_other_page(other_page, &other_doors, viewport.map_x, viewport.map_y);
            self.reload_elevator_if_idle();
        }
        if let Some(player) = self.player.as_mut() {
            player.apply_deferred_horz_px();
            player.set_load_consumed_frame(false);
        }
        if let Some(player) = self.player.as_ref() {
            let page = ((player.position.x >> 8) & 1) as u8;
            if self.room.activate_page(page) {
                self.doors.activate_page(self.room.active_page());
                self.reload_elevator_if_idle();
            }
        }
    }

    /// 普通房间切换（门/滚屏换房）后按新房间内容重建电梯槽；电梯主动运行时不打断。
    fn reload_elevator_if_idle(&mut self) {
        if matches!(
            self.elevators.phase(),
            ElevatorPhase::Empty | ElevatorPhase::Idle
        ) {
            self.elevators
                .reload_for_room(&self.room, self.world.scroll.display_page);
            self.elevators.sync_world(&mut self.world);
        }
    }
}

/// 同一 tick 内事件的固定顺序：模式切换 → 跳跃 → 射击。
fn event_rank(event: &GameEvent) -> u8 {
    match event {
        GameEvent::GameModeChanged { .. } => 0,
        GameEvent::PlayerJumped => 1,
        GameEvent::PlayerShot => 2,
        GameEvent::PlayerBeamFired => 3,
        GameEvent::PlayerMissileFired => 4,
        GameEvent::PlayerBombPlaced => 5,
        GameEvent::PlayerDamaged { .. } => 6,
        GameEvent::PlayerDied => 7,
        GameEvent::EnemyKilled { .. } => 8,
    }
}

/// 按固定顺序插入事件（同类型保持产生顺序）。
fn push_event(events: &mut Vec<GameEvent>, event: GameEvent) {
    let rank = event_rank(&event);
    let position = events
        .iter()
        .position(|existing| event_rank(existing) > rank)
        .unwrap_or(events.len());
    events.insert(position, event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::{AreaId, DamageSource, PlayerAction, Position, ProjectileState};

    fn require_sim() -> Sim {
        Sim::new().expect("测试前置失败：起始房间内容未就绪（ensure_ready=false）")
    }

    fn case_001_held(tick: u32) -> Buttons {
        if tick == 310 || tick == 350 {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        }
    }

    fn tick_with(sim: &mut Sim, held: Buttons) -> Vec<GameEvent> {
        sim.tick(&InputFrame { held })
    }

    #[test]
    fn elevator_ride_action_ignores_movement_and_fire_inputs() {
        let mut sim = require_sim();
        for tick in 1..=801u32 {
            tick_with(&mut sim, case_001_held(tick));
        }
        let player = sim.player_mut().expect("f801 后玩家应已就绪");
        player.begin_elevator_ride();
        let before = player.position;
        let events = tick_with(
            &mut sim,
            Buttons {
                right: true,
                jump: true,
                shoot: true,
                ..Buttons::none()
            },
        );
        assert!(events.is_empty(), "Elevator 动作期间不应产生玩家/射击事件");
        let player = sim.player().expect("玩家仍在");
        assert_eq!(player.action, PlayerAction::Elevator);
        assert_eq!(player.position, before);
    }

    #[test]
    fn elevator_transition_switches_area_and_reloads_room() {
        let mut sim = require_sim();
        for tick in 1..=801u32 {
            tick_with(&mut sim, case_001_held(tick));
        }
        assert_eq!(sim.world().area, AreaId::from_raw(0));
        let before_viewport = sim.world().viewport;
        let before_room = sim.room_state().room;
        sim.world.viewport.direction = game_domain::ScrollDirection::Down;
        let preserved_viewport = sim.world().viewport;
        let mut runtime = crate::elevator::ElevatorRuntime::new(2, 0);
        runtime.phase = ElevatorPhase::Transition;
        sim.elevators.elevator = Some(runtime);
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.world().area, AreaId::from_raw(2));
        assert_eq!(
            sim.world().viewport,
            preserved_viewport,
            "换区不得重置行程中的视口/滚动方向"
        );
        assert_eq!(sim.world().viewport.scroll_x, before_viewport.scroll_x);
        assert_eq!(sim.world().viewport.scroll_y, before_viewport.scroll_y);
        assert_eq!(sim.room_state().area, AreaId::from_raw(2));
        assert_eq!(
            sim.room_state().room,
            before_room,
            "换区按当前房间号重载目标区内容"
        );
        assert_eq!(sim.room_state().key().area, AreaId::from_raw(2));
        assert_eq!(sim.elevator_phase(), ElevatorPhase::FadeIn);
        assert_eq!(sim.world().elevator.phase, ElevatorPhase::FadeIn);
        assert_eq!(sim.world().room, Some(sim.room_state().key()));

        // 到站后沿用保留的 Down 方向继续竖滚，不能被重置成 Left。
        sim.player_mut().unwrap().action = PlayerAction::Elevator;
        sim.world.viewport.scroll_y = 53;
        let mut stop = crate::elevator::ElevatorRuntime::new(2, 0);
        stop.phase = ElevatorPhase::Stop;
        stop.position_y = 131;
        sim.elevators.elevator = Some(stop);
        let mut runtime_scroll = sim.world.scroll.clone();
        runtime_scroll.temp_direction = game_domain::ScrollDirection::Down;
        sim.world.scroll = runtime_scroll;
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.elevator_phase(), ElevatorPhase::Stop);
        assert_eq!(
            sim.world().viewport.direction,
            game_domain::ScrollDirection::Down
        );
        assert_eq!(sim.world().viewport.scroll_y, 54, "换区后到站竖滚继续生效");

        sim.world.viewport.scroll_y = 0;
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.elevator_phase(), ElevatorPhase::Idle);
        assert_eq!(sim.elevators.elevator.as_ref().unwrap().elevator_type, 130);
        assert_eq!(
            sim.world().viewport.direction,
            game_domain::ScrollDirection::Down
        );
    }

    #[test]
    fn elevator_ending_transition_exposes_ending_outcome_without_switching_area() {
        let mut sim = require_sim();
        for tick in 1..=801u32 {
            tick_with(&mut sim, case_001_held(tick));
        }
        let mut runtime = crate::elevator::ElevatorRuntime::new(143, 0);
        runtime.phase = ElevatorPhase::Transition;
        sim.elevators.elevator = Some(runtime);
        let _ = tick_with(&mut sim, Buttons::none());
        assert!(sim.ending_requested());
        assert_eq!(sim.outcome(), Some(Outcome::EndingRequest));
        assert_eq!(sim.world().area, AreaId::from_raw(0));
        assert_eq!(sim.elevator_phase(), ElevatorPhase::Transition);
    }

    #[test]
    fn new_starts_in_title_power_on_with_start_room_layout() {
        let sim = require_sim();
        assert_eq!(sim.mode(), Mode::Title);
        assert_eq!(sim.title_phase(), TitlePhase::PowerOn);
        assert_eq!(sim.tick_count(), 0);
        assert!(sim.player().is_none());
        assert_eq!(sim.room_layout().columns, 32);
        assert_eq!(sim.room_layout().rows, 30);
        assert_eq!(sim.room_layout().cells.len(), 32 * 30);
    }

    #[test]
    fn world_state_starts_at_start_room_and_does_not_change_s1_start_state() {
        let sim = require_sim();
        let area = game_domain::AreaId::from_raw(0);
        assert_eq!(sim.world().area, area);
        assert_eq!(sim.world().room, Some(game_domain::RoomKey::new(area, 9)));
        let header = game_data::assets::area_header(0);
        assert_eq!(sim.world().viewport.map_x, header.map_x);
        assert_eq!(sim.world().viewport.map_y, header.map_y);
        assert_eq!(
            sim.world().viewport.direction,
            game_domain::ScrollDirection::Left
        );
        assert_eq!(sim.world().door, None);
        assert_eq!(sim.world_state(), sim.world());
        assert_eq!(sim.room_state().key(), game_domain::RoomKey::new(area, 9));
        assert_eq!(sim.world().hud, game_domain::Hud::default());
        assert_eq!(sim.mode(), Mode::Title);
        assert!(sim.player().is_none());
    }

    #[test]
    fn tick_writes_weapon_destroyed_tiles_back_to_room_layout() {
        let mut sim = require_sim();
        let before = *sim.room_layout().cell(16, 24).expect("起始房 (16,24) 格");
        assert!(!before.passable, "前置：目标格应为阻挡瓦");
        // 直接向武器系统注入已破坏瓦坐标，验证 tick 写回当前房间格。
        sim.weapons.destroyed_tiles.push((16, 24));
        let _ = tick_with(&mut sim, Buttons::none());
        assert!(sim.room_state().layout.is_passable(16, 24));
        assert_eq!(
            sim.room_state().layout.cell(16, 24).expect("格").tile.tile,
            u16::from(crate::content::FILL_TILE)
        );
        assert_eq!(sim.room_state().destroyed_tiles, vec![(16, 24)]);
    }

    #[test]
    fn case_001_title_to_game_matches_oracle_timeline() {
        let mut sim = require_sim();
        let mut events_at: Vec<(u32, Vec<GameEvent>)> = Vec::new();
        for tick in 1..=400u32 {
            let events = tick_with(&mut sim, case_001_held(tick));
            if !events.is_empty() {
                events_at.push((tick, events.clone()));
            }
            match tick {
                100 => {
                    assert_eq!(sim.mode(), Mode::Title);
                    assert_eq!(sim.title_phase(), TitlePhase::IntroFade);
                    assert!(sim.player().is_none());
                }
                300 => {
                    assert_eq!(sim.mode(), Mode::Title);
                    assert_eq!(sim.title_phase(), TitlePhase::TitleReady);
                    assert!(sim.player().is_none());
                }
                350 => {
                    assert_eq!(sim.mode(), Mode::Title);
                    assert_eq!(sim.title_phase(), TitlePhase::StartMenu);
                    assert!(sim.player().is_none());
                    assert!(events.is_empty(), "StartGame 意图在下一 tick 才切换模式");
                }
                351 => {
                    assert_eq!(sim.mode(), Mode::Game);
                    assert!(sim.player().is_none());
                }
                361 => {
                    assert_eq!(sim.mode(), Mode::Game);
                    assert!(sim.player().is_none(), "tick 361 结束时玩家仍未创建");
                }
                362 => {
                    let player = sim.player().expect("tick 362 玩家就绪");
                    assert_eq!(player.action, PlayerAction::Standing);
                    assert_eq!(player.health.energy, 300);
                    assert_eq!(player.position, Position { x: 128, y: 176 });
                    assert_eq!(sim.title_phase(), TitlePhase::StartMenu);
                }
                400 => {
                    let player = sim.player().expect("玩家保持存在");
                    assert_eq!(player.position, Position { x: 128, y: 176 });
                }
                _ => {}
            }
        }
        assert_eq!(
            events_at.len(),
            1,
            "唯一事件应在 tick 351 发出: {events_at:?}"
        );
        assert_eq!(events_at[0].0, 351);
        assert_eq!(
            events_at[0].1,
            vec![GameEvent::GameModeChanged { mode: Mode::Game }]
        );
        assert_eq!(sim.tick_count(), 400);
    }

    #[test]
    fn title_ready_waits_without_start_or_timeout() {
        let mut sim = require_sim();
        for tick in 1..=400u32 {
            let events = tick_with(&mut sim, Buttons::none());
            assert!(events.is_empty(), "tick {tick} 不应产生事件");
            if tick >= 227 {
                assert_eq!(sim.title_phase(), TitlePhase::TitleReady, "tick {tick}");
                assert_eq!(sim.mode(), Mode::Title);
                assert!(sim.player().is_none());
            }
        }
        assert_eq!(sim.title_phase(), TitlePhase::TitleReady);
        assert_eq!(sim.tick_count(), 400);
    }

    #[test]
    fn intro_lock_ignores_input_until_tick_802_then_walks_like_s1() {
        let mut sim = require_sim();
        let mut snapshots = Vec::new();
        for tick in 1..=900u32 {
            let mut held = case_001_held(tick);
            if (800..=810).contains(&tick) {
                held.right = true;
            }
            let events = tick_with(&mut sim, held);
            if tick == 351 {
                assert_eq!(
                    events,
                    vec![GameEvent::GameModeChanged { mode: Mode::Game }]
                );
            } else {
                assert!(events.is_empty(), "tick {tick} 不应产生事件: {events:?}");
            }
            if matches!(tick, 362 | 400 | 801 | 804 | 805 | 810 | 900) {
                let player = sim.player().expect("玩家已就绪");
                snapshots.push((tick, (player.position.x, player.position.y, player.action)));
            }
        }
        assert_eq!(snapshots[0], (362, (128, 176, PlayerAction::Standing)));
        assert_eq!(snapshots[1], (400, (128, 176, PlayerAction::Standing)));
        assert_eq!(snapshots[2], (801, (128, 176, PlayerAction::Standing)));
        assert_eq!(snapshots[3], (804, (128, 176, PlayerAction::Running)));
        assert_eq!(snapshots[4], (805, (129, 177, PlayerAction::Running)));
        assert_eq!(snapshots[5], (810, (134, 177, PlayerAction::Running)));
        assert_eq!(snapshots[6], (900, (134, 177, PlayerAction::Standing)));
    }

    #[test]
    fn jump_and_shoot_events_fire_at_tick_900_and_950() {
        let mut sim = require_sim();
        let mut events_at: Vec<(u32, Vec<GameEvent>)> = Vec::new();
        for tick in 1..=960u32 {
            let mut held = case_001_held(tick);
            if tick == 900 {
                held.jump = true;
            }
            if tick == 950 {
                held.shoot = true;
            }
            let events = tick_with(&mut sim, held);
            if !events.is_empty() {
                events_at.push((tick, events));
            }
            if tick == 900 {
                let player = sim.player().expect("玩家已就绪");
                assert_eq!(player.position.y, 176, "事件 tick 尚无垂直位移");
            }
            if tick == 960 {
                let player = sim.player().expect("玩家已就绪");
                assert_eq!(player.position.y, 177);
            }
        }
        assert_eq!(
            events_at,
            vec![
                (351, vec![GameEvent::GameModeChanged { mode: Mode::Game }]),
                (900, vec![GameEvent::PlayerJumped]),
                (
                    950,
                    vec![GameEvent::PlayerShot, GameEvent::PlayerBeamFired,],
                ),
            ]
        );
        assert_eq!(sim.tick_count(), 960);
    }

    #[test]
    fn new_projectile_does_not_move_on_the_firing_tick_and_moves_on_the_next() {
        let mut sim = require_sim();
        for tick in 1..=949u32 {
            tick_with(&mut sim, case_001_held(tick));
        }
        // tick 950 按下 B：本 tick 先 update_projectiles（槽空无运动），再 Player::tick 产生
        // fire 请求并落槽——新弹同 tick 不移动（§4.6 帧序）。
        let events = tick_with(
            &mut sim,
            Buttons {
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            events,
            vec![GameEvent::PlayerShot, GameEvent::PlayerBeamFired]
        );
        assert_eq!(
            sim.projectiles()[0].state,
            ProjectileState::NormalBeam,
            "新弹应在 tick 950 生成"
        );
        assert_eq!(
            sim.projectiles()[0].position,
            Position { x: 136, y: 170 },
            "新弹生成 tick 不移动（起点=origin+偏移 (8,-6)）"
        );

        // tick 951：无输入；先 update_projectiles 使既有弹前进 +4。
        assert!(tick_with(&mut sim, Buttons::none()).is_empty());
        assert_eq!(
            sim.projectiles()[0].position,
            Position { x: 140, y: 170 },
            "下一 tick 才按速度移动"
        );
        assert_eq!(sim.projectiles()[0].state, ProjectileState::NormalBeam);
    }

    #[test]
    fn missile_toggle_takes_effect_on_next_tick_and_blocks_non_slot_zero_fire() {
        let mut sim = require_sim();
        for tick in 1..=809u32 {
            tick_with(&mut sim, case_001_held(tick));
        }
        sim.player.as_mut().expect("玩家就绪").missiles = 2;
        sim.player.as_mut().expect("玩家就绪").max_missiles = 2;

        // tick 810：SELECT+B 同 tick。开火使用旧模式（非导弹），SELECT 只在帧尾翻转模式。
        let held = Buttons {
            select: true,
            shoot: true,
            ..Buttons::none()
        };
        let events = tick_with(&mut sim, held);
        assert_eq!(sim.projectiles()[0].state, ProjectileState::NormalBeam);
        assert!(sim.player().expect("玩家").missile_mode);
        assert_eq!(
            events,
            vec![GameEvent::PlayerShot, GameEvent::PlayerBeamFired]
        );

        // tick 811：松开；普通弹继续飞行。
        assert!(tick_with(&mut sim, Buttons::none()).is_empty());
        assert_eq!(sim.projectiles()[0].state, ProjectileState::NormalBeam);

        // tick 812：导弹模式已生效，但槽 0 被占、首空槽为槽 1 → ROM 07:D1F7 整次开火退出。
        let events = tick_with(
            &mut sim,
            Buttons {
                shoot: true,
                ..Buttons::none()
            },
        );
        assert!(
            events.is_empty(),
            "导弹模式下槽 0 被占不应发射任何弹: {events:?}"
        );
        assert_eq!(sim.projectiles()[1].state, ProjectileState::Empty);

        // 清空槽 0 后重按：下一 tick 首空槽为槽 0 → 导弹（消耗 1 发，模式保持）。
        assert!(tick_with(&mut sim, Buttons::none()).is_empty());
        sim.weapons.projectiles[0] = Projectile::empty();
        let events = tick_with(
            &mut sim,
            Buttons {
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(sim.projectiles()[0].state, ProjectileState::Missile);
        assert_eq!(sim.player().expect("玩家").missiles, 1);
        assert!(sim.player().expect("玩家").missile_mode);
        assert_eq!(
            events,
            vec![GameEvent::PlayerShot, GameEvent::PlayerMissileFired]
        );
    }

    #[test]
    fn death_timeline_exposes_game_over_outcome_after_explosion_frames() {
        let mut sim = require_sim();
        for tick in 1..=802u32 {
            tick_with(&mut sim, case_001_held(tick));
        }
        let player = sim.player.as_mut().expect("玩家就绪");
        let events = player.apply_damage(
            768,
            DamageSource::SkreeProjectile {
                same_column: false,
                from_left: true,
            },
        );
        assert!(events.contains(&PlayerEvent::Died));
        assert_eq!(player.action, PlayerAction::Dead);
        assert_eq!(sim.outcome(), None);

        // Dead 持续 25 tick（第 25 tick 切 Exploding）。
        for _ in 0..24 {
            tick_with(&mut sim, Buttons::none());
            assert_eq!(sim.outcome(), None);
        }
        tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.player().expect("玩家").action, PlayerAction::Exploding);
        assert_eq!(sim.outcome(), None);

        // Exploding 持续 40 tick 后请求 GameOverRequest。
        for _ in 0..39 {
            tick_with(&mut sim, Buttons::none());
            assert_eq!(sim.outcome(), None);
        }
        tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.outcome(), Some(Outcome::GameOverRequest));
    }

    #[test]
    fn event_order_is_fixed_for_events_in_the_same_tick() {
        let mut events = Vec::new();
        push_event(&mut events, GameEvent::PlayerShot);
        push_event(&mut events, GameEvent::PlayerJumped);
        push_event(&mut events, GameEvent::GameModeChanged { mode: Mode::Game });
        assert_eq!(
            events,
            vec![
                GameEvent::GameModeChanged { mode: Mode::Game },
                GameEvent::PlayerJumped,
                GameEvent::PlayerShot,
            ]
        );
    }

    #[test]
    fn deterministic_replay_produces_identical_events_and_state() {
        fn run() -> (
            Vec<(u32, Vec<GameEvent>)>,
            Vec<(Mode, TitlePhase, Option<(Position, u16)>)>,
        ) {
            let mut sim = Sim::new().expect("起始房间内容应可加载");
            let mut events = Vec::new();
            let mut states = Vec::new();
            for tick in 1..=960u32 {
                let mut held = case_001_held(tick);
                if (800..=820).contains(&tick) {
                    held.right = true;
                }
                if tick == 900 {
                    held.jump = true;
                }
                if tick == 950 {
                    held.shoot = true;
                }
                let produced = tick_with(&mut sim, held);
                if !produced.is_empty() {
                    events.push((tick, produced));
                }
                states.push((
                    sim.mode(),
                    sim.title_phase(),
                    sim.player().map(|p| (p.position, p.health.energy)),
                ));
            }
            (events, states)
        }

        let first = run();
        let second = run();
        assert_eq!(first, second);
        assert_eq!(first.0.len(), 3);
    }

    #[test]
    fn accessors_and_provisions_setters_reflect_semantic_state() {
        let mut sim = require_sim();
        assert!(sim.player().is_none());
        assert!(sim.abilities().is_none());
        assert!(sim.destroyed_tiles().is_empty());
        assert_eq!(sim.outcome(), None);
        assert!(sim
            .projectiles()
            .iter()
            .all(|projectile| projectile.state == ProjectileState::Empty));

        for tick in 1..=362u32 {
            let _ = tick_with(&mut sim, case_001_held(tick));
        }
        assert_eq!(sim.mode(), Mode::Game);
        assert_eq!(sim.abilities(), Some(AbilitySet::empty()));

        let player = sim.player_mut().expect("f362 玩家应已创建");
        player.set_energy(999);
        player.set_abilities(
            AbilitySet::empty()
                .with(AbilitySet::MISSILES)
                .with(AbilitySet::WAVE_BEAM)
                .with(AbilitySet::ICE_BEAM),
        );
        player.set_missiles(2);
        player.set_max_missiles(4);
        player.set_missile_mode(true);

        let player = sim.player().expect("玩家应仍在场");
        assert_eq!(player.health.energy, 999);
        assert!(!player.low_health_beep);
        assert_eq!(
            sim.abilities(),
            Some(
                AbilitySet::empty()
                    .with(AbilitySet::MISSILES)
                    .with(AbilitySet::WAVE_BEAM)
                    .with(AbilitySet::ICE_BEAM)
            )
        );
        assert_eq!(player.gear_from_abilities(), 64 | 128);
        assert_eq!(player.missiles, 2);
        assert_eq!(player.max_missiles, 4);
        assert!(player.missile_mode);
        assert_eq!(sim.outcome(), None);
        assert!(sim
            .projectiles()
            .iter()
            .all(|projectile| projectile.state == ProjectileState::Empty));
    }

    #[test]
    fn horizontal_walk_scrolls_at_right_threshold_loads_neighbor_and_swaps_page() {
        let mut sim = require_sim();
        // 开场：f310/f350 START → f351 Game → f362 player → f802 控制解锁。
        for tick in 1..=801u32 {
            let held = if tick == 310 || tick == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = tick_with(&mut sim, held);
        }
        let header = game_data::assets::area_header(0);
        let start_map = (sim.map_x(), sim.map_y());
        assert_eq!(start_map, (header.map_x, header.map_y));
        let start_layout = sim.room_layout().clone();
        let right_room = crate::world::world_room_number(header.map_x + 1, header.map_y)
            .expect("起始房右邻房必须存在");
        let expected_next = RoomState::load(
            0,
            right_room,
            header.map_x + 1,
            header.map_y,
            game_domain::ScrollDirection::Right,
        )
        .expect("右邻房应能加载");

        let right = Buttons {
            right: true,
            ..Buttons::none()
        };
        let mut reached_scroll = false;
        let mut reached_swap = false;
        for _ in 0..800u32 {
            let _ = tick_with(&mut sim, right);
            let player = sim.player().expect("玩家应存在");
            if sim.scroll_x() > 0 && !reached_scroll {
                reached_scroll = true;
                assert_eq!(sim.scroll_direction(), game_domain::ScrollDirection::Right);
                assert_eq!(sim.map_x(), header.map_x + 1);
                assert_eq!(sim.contract_room_number(), right_room);
                assert_eq!(sim.room_layout(), &start_layout, "载房窗内旧房页仍承担碰撞");
                assert_eq!(sim.room_state().layout, start_layout);
            }
            if player.position.x >= 256 && !reached_swap {
                reached_swap = true;
                // 玩家绝对 x 越过 256 后进入邻房显示页，活动碰撞/房间格切到邻房。
                assert_eq!(sim.room_state().active_page(), 1);
                assert_eq!(sim.room_layout(), &expected_next.layout);
                assert_eq!(
                    sim.world().room,
                    Some(game_domain::RoomKey::new(AreaId::from_raw(0), right_room))
                );
                assert!(sim.scroll_x() > 0);
            }
            if reached_scroll && reached_swap {
                break;
            }
        }
        assert!(reached_scroll, "右行应触发滚屏并加载右邻房");
        assert!(reached_swap, "继续右行越过 256 像素后应切换显示页");
    }
    #[test]
    fn neighbor_page_does_not_inherit_old_room_destroyed_tile_and_can_be_destroyed() {
        let mut sim = require_sim();
        for tick in 1..=801u32 {
            let held = if tick == 310 || tick == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = tick_with(&mut sim, held);
        }
        let header = game_data::assets::area_header(0);
        let right_room = crate::world::world_room_number(header.map_x + 1, header.map_y)
            .expect("起始房右邻房必须存在");
        let neighbor = RoomState::load(
            0,
            right_room,
            header.map_x + 1,
            header.map_y,
            game_domain::ScrollDirection::Right,
        )
        .expect("右邻房应能加载");
        let start_layout = sim.room_layout().clone();
        let coord = (1..31u8)
            .flat_map(|column| (1..29u8).map(move |row| (column, row)))
            .find(|&(column, row)| {
                !start_layout.is_passable(u16::from(column), u16::from(row))
                    && !neighbor
                        .layout
                        .is_passable(u16::from(column), u16::from(row))
            })
            .expect("起始房与右邻房应有共同实心格");
        sim.weapons.destroyed_tiles.push(coord);
        let _ = tick_with(&mut sim, Buttons::none());
        assert!(sim
            .room_layout()
            .is_passable(u16::from(coord.0), u16::from(coord.1)));
        assert_eq!(sim.room_state().destroyed_tiles, vec![coord]);

        let right = Buttons {
            right: true,
            ..Buttons::none()
        };
        let mut reached_swap = false;
        for _ in 0..800u32 {
            let _ = tick_with(&mut sim, right);
            if sim.room_state().active_page() == 1 {
                reached_swap = true;
                break;
            }
        }
        assert!(reached_swap, "右行越过页边界后应切到邻房页");
        // 多推一个 tick：旧实现每 tick 全量重放 weapons.destroyed_tiles，会把旧房
        // 坐标重放进新房页；新实现只应用本 tick 新增记录，邻房必须保持完好。
        let _ = tick_with(&mut sim, Buttons::none());
        assert!(
            sim.room_state().destroyed_tiles.is_empty(),
            "邻房页不得继承旧房破坏记录"
        );
        assert!(
            !sim.room_layout()
                .is_passable(u16::from(coord.0), u16::from(coord.1)),
            "邻房同坐标实心格应保持完好"
        );
        sim.weapons.destroyed_tiles.push(coord);
        let _ = tick_with(&mut sim, Buttons::none());
        assert!(sim
            .room_layout()
            .is_passable(u16::from(coord.0), u16::from(coord.1)));
        assert_eq!(sim.room_state().destroyed_tiles, vec![coord]);
    }

    #[test]
    fn door_scroll_advances_two_pixels_per_tick_in_sim() {
        let mut sim = require_sim();
        sim.mode = Mode::Game;
        sim.entering_remaining = 0;
        sim.intro_lock_remaining = 0;
        let header = game_data::assets::area_header(0);
        sim.world.viewport.scroll_x = 240;
        sim.world.viewport.map_x = header.map_x;
        sim.world.viewport.map_y = header.map_y;
        sim.world.viewport.direction = game_domain::ScrollDirection::Right;
        let mut player = Player::new_ready();
        player.position.x = 200;
        player.door_data = 1;
        sim.player = Some(player);
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.door_entry_status(), 129);
        for _ in 0..18 {
            let _ = tick_with(&mut sim, Buttons::none());
        }
        assert_eq!(sim.door_entry_status(), 1);
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(
            sim.scroll_x(),
            242,
            "门滚屏每 tick 两次 1px（2px/帧），缺少一次会被本断言捕获"
        );
    }

    #[test]
    fn applying_scroll_after_tick_loads_neighbor_page_and_advances_door_page() {
        let mut sim = require_sim();
        sim.mode = Mode::Game;
        sim.entering_remaining = 0;
        sim.intro_lock_remaining = 0;
        let header = game_data::assets::area_header(0);
        let right_room = crate::world::world_room_number(header.map_x + 1, header.map_y)
            .expect("起始房右邻房必须存在");
        let mut player = Player::new_ready();
        player.position.x = 300;
        sim.player = Some(player);
        sim.world.viewport.scroll_x = 44;
        sim.world.viewport.map_x = header.map_x + 1;
        sim.world.viewport.map_y = header.map_y;
        sim.world.viewport.direction = game_domain::ScrollDirection::Right;
        let mut runtime = crate::scroll::ScrollRuntime::new(game_domain::ScrollDirection::Right);
        runtime.pending_room = Some(right_room);
        let scroll = ScrollState::from_parts(sim.world.viewport, runtime);
        sim.apply_scroll_after_tick(scroll, false);
        assert!(
            sim.room_load_window_remaining() > 0,
            "邻房请求触发载房冻结窗"
        );
        while sim.room_load_window_remaining() > 0 {
            let _ = tick_with(&mut sim, Buttons::none());
        }
        assert!(
            sim.room_state().other_layout.is_some(),
            "邻房内容应载入另一显示页"
        );
        assert_eq!(
            sim.world().room,
            Some(game_domain::RoomKey::new(AreaId::from_raw(0), right_room))
        );
        assert_eq!(sim.room_state().active_page(), 1);
        assert_eq!(sim.door_system().active_page(), 1);
    }

    fn door_route_held(frame: u32) -> Buttons {
        let mut held = Buttons::none();
        if matches!(frame, 310 | 311 | 350 | 351) {
            held.start = true;
        }
        if (802..=1170).contains(&frame) {
            held.right = true;
        }
        if (1172..=1215).contains(&frame) {
            held.jump = true;
        }
        if (1204..=1215).contains(&frame) || (1230..=1500).contains(&frame) {
            held.right = true;
        }
        if frame == 1280 {
            held.shoot = true;
        }
        held
    }

    #[test]
    fn door_scroll_room_load_window_interleaves_second_room_scroll_call() {
        let mut sim = require_sim();
        let mut observed = Vec::new();
        let mut entry_at_1456 = (0u8, 0u8, 0u8);
        for frame in 1..=1600u32 {
            let _ = tick_with(&mut sim, door_route_held(frame));
            if (1324..=1332).contains(&frame) {
                observed.push((
                    frame,
                    sim.scroll_x(),
                    sim.map_x(),
                    sim.contract_room_number(),
                ));
            }
            if frame == 1456 {
                entry_at_1456 = (
                    sim.door_system().entry_status(),
                    sim.scroll_x(),
                    sim.door_system().scroll_status(),
                );
            }
        }
        assert_eq!(
            observed.iter().map(|(_, sx, _, _)| *sx).collect::<Vec<_>>(),
            vec![1, 1, 2, 2, 4, 6, 8, 10, 12],
            "门滚动首帧 +1、载房窗期间交替一拍后恢复 +2/帧"
        );
        assert!(observed.iter().all(|(_, _, map_x, _)| *map_x == 6));
        assert_eq!(entry_at_1456, (5, 0, 1));
        let player = sim.player().expect("玩家应仍在房间");
        assert_eq!(sim.contract_room_number(), 255);
        assert_eq!(sim.room_state().room, 24);
        assert_eq!(
            (player.position.x & 255, player.position.y & 255),
            (53, 113)
        );
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(sim.door_system().entry_status(), 0);
    }

    #[test]
    fn entering_door_ignores_movement_jump_and_shot_inputs() {
        let mut sim = require_sim();
        let mut entered = false;
        for frame in 1..=1320u32 {
            let mut held = door_route_held(frame);
            if entered {
                held.right = true;
                held.jump = true;
                held.shoot = true;
                held.down = true;
            }
            let events = tick_with(&mut sim, held);
            if frame == 1305 {
                assert_eq!(
                    sim.player().expect("玩家").action,
                    PlayerAction::EnteringDoor
                );
                entered = true;
            }
            if entered {
                assert!(
                    events.is_empty(),
                    "门过渡期间输入不应产生事件（frame {frame}: {events:?}）"
                );
                assert_eq!(
                    sim.player().expect("玩家").action,
                    PlayerAction::EnteringDoor,
                    "门过渡期间动作不应被输入改变（frame {frame}）"
                );
            }
        }
        assert!(entered);
    }

    #[test]
    fn room_load_window_ignores_inputs_until_settle() {
        let mut sim = require_sim();
        let mut frozen_at = None;
        for tick in 1..=900u32 {
            let mut held = case_001_held(tick);
            if tick >= 802 {
                held.right = true;
            }
            let _ = tick_with(&mut sim, held);
            if sim.room_load_window_remaining() > 0 {
                frozen_at = Some(tick);
                break;
            }
        }
        let frozen_at = frozen_at.expect("滚动跨房应打开载房窗");
        let before = sim.player().expect("玩家").position;
        assert!(sim.room_load_window_remaining() > 0);
        let events = tick_with(
            &mut sim,
            Buttons {
                right: true,
                jump: true,
                shoot: true,
                down: true,
                ..Buttons::none()
            },
        );
        assert!(
            events.is_empty(),
            "载房窗期间输入不应产生事件（frozen_at {frozen_at}）"
        );
        assert_eq!(
            sim.player().expect("玩家").position,
            before,
            "载房窗期间玩家不应移动"
        );
    }
}
