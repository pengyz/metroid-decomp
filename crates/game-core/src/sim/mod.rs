//! 阶段 1 组合内核：标题 → 开始 → 第一房间（WP1.2/WP1.3 Task 6）。
//!
//! 语义来源：`docs/spec/modern-kernel-foundation.md` §4.1–§4.5 与 oracle
//! `boot-title-start` / `case-001` 时间线（f310/f350 START、f351 模式切换、
//! f362 玩家就绪、f802 起响应输入）。时间线完全由 [`TitleFlow`] 与
//! [`Player`] 组合表达，本模块只负责按 oracle 对齐的 tick 顺序调度。
//!
//! 本模块确定性、无 I/O、无平台依赖；房间内容在 [`Sim::new`] 时一次性加载。

use crate::{
    AbilitySet, Buttons, DamageSource, ElevatorDestination, ElevatorPhase, GameEvent, InputFrame, InputIntent,
    ItemHistory, ItemKind, Mode, PasswordChars, PasswordCodec, PasswordData, PlayerAction, Position, PowerUpSlot,
    ProgressState, RoomLayout, StatueKind,
};

use crate::collision;
use crate::content::{START_AREA, START_ROOM};
use crate::door::DoorSystem;
use crate::elevator::{selected_palette_pending, ElevatorSystem};
use crate::ending::{update_samus_age, EndingAction, EndingStage, EndingState};
use crate::enemies::{
    self, EnemyExplosionSlot, EnemyFrameContext, EnemyPool, EnemySlot, MellowSlot, PipeBugHoleSlot, RngState,
    SkreeProjectileSlot,
};
use crate::flow::{FlowOutcome, TitleFlow, TitlePhase};
use crate::input::InputDecoder;
use crate::password::PasswordRestore;
use crate::pickup::PickupSystem;
use crate::player::{Player, PlayerEvent, SCROLL_DOWN_EDGE, SCROLL_UP_EDGE};
use crate::projectile::Projectile;
use crate::room::{RoomDoor, RoomEnemyRecord, RoomPipeBugHoleRecord, RoomSpecialSpawn, RoomState};
use crate::scroll::ScrollState;
use crate::sound::sfx::request_slot;
use crate::sound::{MusicId, SfxId, SoundEngine, SoundFrame, SoundRequest};
use crate::statues::StatueSystem;
use crate::tile_blast::TileBlastSystem;
use crate::tourian::{
    TourianContext, TourianSystem, END_TIMER_INACTIVE_HIGH, MOTHER_BRAIN_CONTACT_DAMAGE, TOURIAN_AREA,
};
use crate::weapons::{TourianWeaponHit, WeaponSystem};
use crate::world::WorldState;

/// 模式切换后进入房间的过渡 tick 数（f352..=f361，共 10 tick）。
mod password;

const GAME_ENTERING_TICKS: u32 = 10;
/// 开场控制锁的计时器节拍：原版 `Timer3` 每 10 帧减 1（初始 44 单位）。
const INTRO_TIMER_PRESCALER: u32 = 10;
/// 开场控制锁的固定尾数（`44 × 10 - 8`：Timer3 归零拍仍属 SamusIntro，
/// 下一帧才进入 GameEngine；8 来自玩家就绪拍 `TimerDelay` 的基准相位）。
const INTRO_LOCK_BASE_TICKS: u32 = 432;
/// 玩家就绪帧到 `TimerDelay` 相位的偏移（就绪帧 + 6 对 10 取模）。
const INTRO_READY_PHASE_OFFSET: u32 = 6;
/// 现代房间切换的固定预冻结拍数（去 NES 保真：不再按 NES 载房工作量/lag 推导）。
const MODERN_ROOM_LOAD_PRE_FREEZE_TICKS: u8 = 0;

/// 跳跃缓冲可起跳条件：玩家已就绪、地面加速为 0、非蹲姿，且当前动作允许起跳
/// （站立/奔跑/上指瞄准；对应原版可缓冲的跳跃入口）。
fn can_buffer_jump(player: &Player) -> bool {
    player.is_ready()
        && player.vertical_accel_zero()
        && player.modern_pose != crate::ModernPose::Crouching
        && matches!(
            player.action,
            PlayerAction::Standing | PlayerAction::Running | PlayerAction::AimingUp
        )
}

/// 旧 `DoorScrollBlocks`（右=2/左=1）：房间门的侧位按位或，供名表门挡字置位。
fn door_scroll_block_bits(doors: &[RoomDoor]) -> u8 {
    let mut bits = 0u8;
    for door in doors {
        bits |= match door.side {
            crate::DoorSide::Left => crate::scroll::SCROLL_BLOCK_LEFT,
            crate::DoorSide::Right => crate::scroll::SCROLL_BLOCK_RIGHT,
        };
    }
    bits
}

/// 载房冻结窗（邻房请求触发后，按旧 `iter_bogged` 语义跨越的 tick）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoomLoadWindow {
    remaining_ticks: u8,
    target_room: u8,
    /// 门过渡滚屏触发载房：旧 core 的两次 ScrollDoor 调用被载房窗拆开，重活恢复拍执行挂起的第二次调用。
    door_scroll_split: bool,
    split_step: u8,
    /// 触发拍之后、完成拍之前的纯冻结拍数（`span - 3`，由 oracle 窗口长度反推）。
    split_pre_freeze: u8,
    /// 门滚屏触发时已在触发拍相位①前完成房间装填（NES SetupRoom 在 UpdateWorld 之前）；
    /// 完成拍不再重复装填/补洞相位，仅保留窗口拍数与挂起的第二次 ScrollDoor。
    room_loaded_early: bool,
}

/// 密码校验通过后、进入游戏前的待应用恢复状态。
#[derive(Debug, Clone)]
struct PendingPasswordRestore {
    restore: PasswordRestore,
    apply_delay: u32,
    switch_delay: u32,
}

/// 流程级结局请求（阶段 2 S1：死亡动画结束后请求 GameOver；S5 消费）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    GameOverRequest,
    EndingRequest,
}

/// 主程序下一阶段（等待计时结束后进入）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainStage {
    GameEngine,
    PrepareGameOver,
}

/// WaitTimer 状态：`frames_remaining` 以 Timer3 单位计数。
///
/// 旧版 `Timer3` 不是本状态机私有的 10 帧预分频，而由全局 `TimerDelay` 每
/// 10 帧重载时统一递减（`UpdateTimer`）；因此 `advance` 接收本帧是否发生
/// `Timer3` 递减，不保存局部相位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitTimerState {
    pub frames_remaining: u8,
    pub next: MainStage,
}

impl WaitTimerState {
    pub fn new(frames_remaining: u8, next: MainStage) -> Self {
        Self { frames_remaining, next }
    }

    /// 推进 1 帧；仅在全局 `Timer3` 递减帧扣减计时单位，返回是否完成。
    fn advance(&mut self, timer3_decrement: bool) -> bool {
        if timer3_decrement && self.frames_remaining > 0 {
            self.frames_remaining -= 1;
        }
        self.frames_remaining == 0
    }
}

/// 敌人/玩家投射物绘制所用的滚动快照（见 `Sim::draw_scroll`）。
///
/// 旧 `UpdateWorld` 中 `UpdateAllEnemies`、`UpdateSamusProjectiles` 早于
/// `UpdateSamus`（其内移动/滚屏）；敌人与玩家投射物按滚动更新前的
/// `ScrollX/ScrollY` 计算屏幕坐标，而 NMI 用 tick 末新值写 PPU 滚动寄存器，
/// 故滚动变化拍精灵相对背景偏移 1px。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrawScroll {
    /// 旧 `ScrollX`（`ScrollDoor` 之后、玩家 tick 之前）。
    pub scroll_x: u8,
    /// 旧 `ScrollY`。
    pub scroll_y: u8,
    /// 旧显示页（`PPUCTRL` 位 0 的选择）。
    pub display_page: u8,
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
    enemies: EnemyPool,
    tourian: TourianSystem,
    item_history: ItemHistory,
    progress: ProgressState,
    power_ups: PickupSystem,
    statues: StatueSystem,
    rng: RngState,
    kraid_ridley_present: bool,
    /// 瓦片爆/复原子系统（13 槽，`UpdateAllTileBlasts 07:FE1B`；跨房保留）。
    tile_blasts: TileBlastSystem,
    pending_mode_switch: bool,
    /// 密码恢复：等待应用世界状态并在延迟后切换 Game。
    pending_password: Option<PendingPasswordRestore>,
    /// 密码恢复后、待玩家对象创建时应用的玩家数据。
    restored_player: Option<PasswordRestore>,
    /// NAR 密码是否已激活（校验短路/恢复跳过数据）。
    nar_active: bool,
    /// 游戏年龄（密码可导出/恢复的 4 字节语义值）。
    samus_age: [u8; 4],
    /// JustInBailey 外观标记。
    just_in_bailey: bool,
    entering_remaining: u32,
    intro_lock_remaining: u32,
    /// 开场锁总时长（ready 拍冻结；`432 + timer_delay`，TAS 438 / 标准 440）。
    intro_lock_total: u32,
    /// 开场锁已过 tick 数（ready 拍 = 0；完成拍 = total-1；进引擎后 = total）。
    intro_lock_elapsed: u32,
    /// 就绪拍快照的 `TimerDelay($29)`（0..=9；决定开场 Timer3 相位）。
    intro_timer_delay: u8,
    decoder: InputDecoder,
    prev_held: Buttons,
    /// 现代输入按下沿解码器（跳跃缓冲用；独立于 NES `InputDecoder`）。
    modern_edges: crate::modern_input::EdgeDecoder,
    /// 现代输入缓冲（6 帧窗口；当前只消费 `ModernButton::Jump`）。
    input_buffer: crate::modern_input::InputBuffer,
    tick_count: u32,
    /// 全局 `TimerDelay($29)` 相位（0..=9）；旧 `UpdateTimer` 每帧递减，归零
    /// 时重载 9 并同拍递减 `Timer3/2/1`。仅 Game 正常迭代推进（载房冻结窗跳过）。
    timer_delay: u8,
    enemy_frame_count: u8,
    /// 上电/软复位后的 boot 等待帧：旧主循环尚未开始迭代，FrameCount 保持 0xFF。
    enemy_clock_boot_frames: u8,
    /// 本 tick 旧主循环未完成一次迭代（boot 等待 / GameInit 等待 / 载房冻结窗），
    /// 末尾不递增 FrameCount。
    hold_enemy_frame_increment: bool,
    room_load_window: Option<RoomLoadWindow>,
    /// 本 tick 敌人/玩家投射物绘制滚动（见 `DrawScroll` 说明）。
    draw_scroll: DrawScroll,
    /// 最近一次 `UpdateWorld` 绘制写入 OAM 阴影的道具槽快照。
    ///
    /// 旧 `UpdateAllPowerUps 07:DB37` 先把道具写进 OAM（`ObjDrawFrame`），**之后**
    /// 才判 `AreObjectsTouching` 并清 `PowerUps.type`（`07:DB42` 起；`LDBE3`）；
    /// `WaitTimer`/暂停/`PrepareGameOver`/载房窗等冻结拍不跑 `UpdateWorld`，NMI 仍每帧
    /// DMA 旧 OAM 阴影，所以球（连同调色板属性相位）保留到下一次重写。`view.rs`
    /// 的道具投影与 `draw_frame_count` 都消费此快照。
    drawn_items: [PowerUpSlot; 2],
    /// 上述绘制快照对应的 NES `FrameCount` 投影（旧 `$2D`；OAM attr 调色板/闪烁用）。
    drawn_frame_count: u8,
    /// MotherBrainStatus 语义值（旧 `$0098`；S5 Task5 填充，Task3 仅消费 ==`$0A` 分支）。
    mother_brain_status: u8,
    /// EndTimer 高字节（旧 `$010B`；`$FF` 表示未启动/非逃逸，Task5 填充）。
    end_timer_high_byte: u8,
    /// WaitTimer（PowerUpDelay/MiniBossKillDelay/死亡等待）。
    wait_timer: Option<WaitTimerState>,
    /// PauseMode 冻结标志。
    paused: bool,
    /// PauseMode 触发 GoPassword 的第一拍；下一拍执行 GoPassword 切换。
    pending_go_password: bool,
    /// BankSwitch 拍：下一 tick 从 Game 切到标题轴（GoPassword 或 GameOver）。
    pending_title_switch: bool,
    /// MainRoutine=PrepareGameOver 已排队，下一 tick 执行（设置 GameOver 轴与待切换）。
    pending_prepare_game_over: bool,
    /// 上一 tick 的 TitleRoutine 投影（供 `password_submitted` 检测）。
    prev_title_routine: u8,
    /// `$8F` 结局电梯已登记（避免重复 AtEnding 递增）。
    ending_elevator_marked: bool,
    /// 结局电梯触发后的 BankSwitch 拍：下一 tick 才切 `Mode::Ending` 并投影 GameModeChanged。
    pending_ending_switch: bool,
    /// EndGame 语义状态（进入结局后为 `Some`，Restart 后清空）。
    ending: Option<EndingState>,
    /// 本帧 Tourian 玻璃命中请求（`$98` 导弹；几何 C-04 未反解，保留给 TileBlast 消费者）。
    last_tourian_glass_hits: Vec<Position>,
    /// 声音引擎（每 tick 末尾推进一次，输出语义写流）。
    sound: SoundEngine,
    /// 最近一帧声音输出。
    sound_frame: Option<SoundFrame>,
    /// 最近一次 tick 的三路音效占用（`take_sound_frame` 后仍可供观测）。
    last_sfx_used: [u8; 3],
    /// 待按旧 `CheckHealthStatus` 节拍（伤害后两帧）触发的 SamusHit（tick 到期值）。
    pending_samus_hits: Vec<u32>,
    /// 独立现代输入层（Phase 1；默认 false）。
    modern_input: crate::ModernInput,
}

/// 将玩家语义事件映射为 SFX（S6 Task5：触发映射集中于此，不写寄存器）。
fn player_event_sfx(event: PlayerEvent, abilities: AbilitySet) -> Vec<SfxId> {
    let mut out = Vec::new();
    match event {
        // 跳跃音效由 `Player::take_jump_sound()` 提供（站立/跑跳/上指跳都触发；
        // 旧 `SamusJump` 事件本身只覆盖站立跳，契约不变）。
        PlayerEvent::Jumped => {}
        PlayerEvent::BeamFired => {
            // 旧 samus_fire：Wave 先置 SQ1 bit0，Ice 后置 bit4；scan_sound_flags 从 MSB
            // 扫描，因此同时持有时先播 IceBeam，其次 Wave，再次 Long/Short。
            let id = if abilities.has(AbilitySet::ICE_BEAM) {
                SfxId::IceBeam
            } else if abilities.has(AbilitySet::WAVE_BEAM) {
                SfxId::WaveBeam
            } else if abilities.has(AbilitySet::LONG_BEAM) {
                SfxId::LongRangeShot
            } else {
                SfxId::ShortRangeShot
            };
            out.push(id);
        }
        PlayerEvent::MissileFired => out.push(SfxId::MissileLaunch),
        PlayerEvent::BombPlaced => out.push(SfxId::BombLaunch1),
        PlayerEvent::Damaged { .. } => out.push(SfxId::SamusHit),
        PlayerEvent::Died => out.push(SfxId::SamusDie),
        PlayerEvent::Shot => {}
    }
    out
}

/// 旧 `AreaMusicFlag`（`$95CD`）到现代 `MusicId` 的语义映射（区乐）。
fn area_music_id(flag: u8) -> MusicId {
    match flag {
        1 => MusicId::Brinstar,
        8 => MusicId::Norfair,
        16 => MusicId::Kraid,
        64 => MusicId::Tourian,
        128 => MusicId::Ridley,
        _ => MusicId::Brinstar,
    }
}

/// 竖滚边界前预加载上/下邻房布局（左右布局在相位①/②已按房间加载）。
///
/// 旧 `MoveSamusUp/Down` 内 `ScrollUp/Down → CheckUpdateNameTable → SetupRoom
/// 07:EA2B → DrawRoom 07:EAAA` 同步重绘目标页，同一 tick 后续横向移动就读取
/// 新房间瓦片。本 tick 竖直速度整数部最大 6（向上 6/向下 5，`int_y` 限幅），
/// 阈值可在同 tick 多像素循环内跨越，故提前 6 像素预加载邻房布局，让
/// `step_physics` 在 `pending_room` 新置位后立刻切换碰撞布局。
fn vertical_scroll_preload_layouts(
    area: u8,
    state: &crate::scroll::ScrollState,
    scr_y: u8,
) -> (Option<RoomLayout>, Option<RoomLayout>) {
    const SCROLL_PRELOAD_MARGIN: u8 = 6;
    let vertical = matches!(
        state.viewport.direction,
        crate::ScrollDirection::Up | crate::ScrollDirection::Down
    );
    if !(vertical && state.viewport.scroll_y == 0 && state.runtime.pending_room.is_none()) {
        return (None, None);
    }
    let map_x = state.viewport.map_x;
    let map_y = state.viewport.map_y;
    let up = if scr_y < SCROLL_UP_EDGE.saturating_add(SCROLL_PRELOAD_MARGIN) {
        crate::world::world_room_number_in(area, map_x, map_y.wrapping_sub(1))
            .and_then(|room| crate::content::load_room_layout(area, room))
    } else {
        None
    };
    let down = if scr_y >= SCROLL_DOWN_EDGE.saturating_sub(SCROLL_PRELOAD_MARGIN) {
        crate::world::world_room_number_in(area, map_x, map_y.wrapping_add(1))
            .and_then(|room| crate::content::load_room_layout(area, room))
    } else {
        None
    };
    (up, down)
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
        let item_history = ItemHistory::new();
        let mut progress = ProgressState::new();
        let mut statues = StatueSystem::new();
        statues.load(
            &room.statues,
            &mut progress,
            world.scroll.display_page,
            world.viewport.direction,
        );
        let doors = DoorSystem::new_with_history(
            &room.doors,
            room.active_page(),
            world.viewport.map_x,
            world.viewport.map_y,
            &item_history,
        );
        // 旧 `MoreInit 07:C81D` 双清 + `LoadDoor 07:EB8C` 置位。
        world.scroll.scroll_blocks[usize::from((room.active_page() & 1) ^ 1)] |= door_scroll_block_bits(&room.doors);
        // 旧 `SpawnElevatorRoutine 07:EC09`：`Elevator.hi = GetNameTableAtScrollDir()
        // = (PPUCTRL_ZP ^ ScrollDir) & 1`。
        let elevator_page = (world.scroll.display_page ^ world.viewport.direction.code()) & 1;
        let elevators = ElevatorSystem::new(&room, elevator_page);
        elevators.sync_world(&mut world);
        let mut enemies = EnemyPool::new();
        enemies.initialize_pickup_quota_at_game_start(START_AREA);
        let mut power_ups = PickupSystem::new();
        let name_table = (world.scroll.display_page ^ world.viewport.direction.code()) & 1;
        power_ups.spawn_for_entry(
            &room.special_items,
            world.viewport.map_x,
            world.viewport.map_y,
            name_table,
            &item_history,
        );
        let mut tourian = TourianSystem::new();
        tourian.load_items(&room.tourian_items, &item_history, name_table);
        let mut rng = RngState::new();
        // `ScanForItems 07:ED98` 的 handler 3 `SpawnMellows` 先于房间敌录。
        for spawn in &room.special_spawns {
            if matches!(spawn, RoomSpecialSpawn::Mellows) {
                enemies::mellow::spawn_mellows(&mut enemies, START_AREA, 0, &rng, name_table);
            }
        }
        let kraid_ridley_present = {
            let mut ctx = EnemyFrameContext {
                area: START_AREA,
                room: START_ROOM,
                player_x: 128,
                player_y: 176,
                player_name_table_page: 0,
                frame_count: 0,
                scroll_direction: world.viewport.direction,
                scroll_x: world.viewport.scroll_x as u8,
                scroll_y: world.viewport.scroll_y as u8,
                name_table_control: world.scroll.display_page,
                layout: &room.layout,
                rng: &mut rng,
                kraid_statue_status: statue_status_for_area(&progress, START_AREA),
                kraid_ridley_present: false,
                end_timer_high_byte: 255,
                active_layout_page: room.active_page(),
                other_layout: room.other_layout.as_ref(),
            };
            for spawn in &room.special_spawns {
                if let RoomSpecialSpawn::MapEnemy {
                    slot,
                    enemy_type,
                    position,
                } = *spawn
                {
                    enemies.spawn_map_enemy(slot, enemy_type, position, &mut ctx).ok()?;
                }
            }
            enemies.load_room_objects(&room, &mut ctx).ok()?;
            ctx.kraid_ridley_present
        };
        let draw_scroll = DrawScroll {
            scroll_x: world.viewport.scroll_x as u8,
            scroll_y: world.viewport.scroll_y as u8,
            display_page: world.scroll.display_page,
        };
        Some(Self {
            mode: Mode::Title,
            flow: TitleFlow::new(),
            player: None,
            room,
            world,
            doors,
            elevators,
            weapons: WeaponSystem::new(),
            enemies,
            tourian,
            item_history,
            progress,
            power_ups,
            statues,
            rng,
            kraid_ridley_present,
            tile_blasts: TileBlastSystem::default(),
            pending_mode_switch: false,
            pending_password: None,
            restored_player: None,
            nar_active: false,
            samus_age: [0; 4],
            just_in_bailey: false,
            entering_remaining: 0,
            intro_lock_remaining: 0,
            intro_lock_total: 0,
            intro_lock_elapsed: 0,
            intro_timer_delay: 0,
            decoder: InputDecoder::new(),
            prev_held: Buttons::none(),
            modern_edges: crate::modern_input::EdgeDecoder::new(),
            input_buffer: crate::modern_input::InputBuffer::new(crate::modern_input::DEFAULT_BUFFER_FRAMES),
            tick_count: 0,
            timer_delay: 0,
            // 旧 RAM 上电/复位后 FrameCount 初值为 0xFF；boot 初始化完成后
            // 主循环首次迭代末尾才 INC 为 0（FCEUX f1..f16 保持 0xFF，f17 起递增）。
            enemy_frame_count: 255,
            enemy_clock_boot_frames: 16,
            hold_enemy_frame_increment: false,
            room_load_window: None,
            draw_scroll,
            drawn_items: [PowerUpSlot::empty(); 2],
            drawn_frame_count: 255,
            mother_brain_status: 0,
            end_timer_high_byte: 255,
            wait_timer: None,
            paused: false,
            pending_go_password: false,
            pending_title_switch: false,
            pending_prepare_game_over: false,
            prev_title_routine: TitleFlow::new().routine(),
            ending_elevator_marked: false,
            pending_ending_switch: false,
            ending: None,
            last_tourian_glass_hits: Vec::new(),
            sound: SoundEngine::new(),
            sound_frame: None,
            last_sfx_used: [0; 3],
            pending_samus_hits: Vec::new(),
            modern_input: crate::ModernInput::default(),
        })
    }

    /// 当前顶层模式。
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// 设置独立现代输入层（Phase 1；默认 false）。
    pub fn set_modern_input(&mut self, input: crate::ModernInput) {
        self.modern_input = input;
    }

    /// 当前独立现代输入层。
    pub fn modern_input(&self) -> crate::ModernInput {
        self.modern_input
    }

    /// 玩家当前语义状态；尚未就绪/尚未创建时为 `None`。
    pub fn player(&self) -> Option<&Player> {
        self.player.as_ref()
    }

    /// 玩家当前语义状态（可变；仅供壳层 `provisions` 边界写入，仿真 tick 不借此绕行）。
    pub fn player_mut(&mut self) -> Option<&mut Player> {
        self.player.as_mut()
    }

    /// 道具历史（只读）。
    pub fn item_history(&self) -> &ItemHistory {
        &self.item_history
    }

    /// 两个 PowerUp 槽（只读）。
    pub fn power_up_slots(&self) -> &[PowerUpSlot; 2] {
        self.power_ups.slots()
    }

    /// 拾取系统（只读）。
    pub fn pickups(&self) -> &PickupSystem {
        &self.power_ups
    }

    /// 进度语义（只读；S4 Task5 扩使用）。
    /// 设置一座 Boss 雕像的进度状态（分段验证 provision：`$687B/$687C` 语义）。
    pub fn set_statue_status(&mut self, kind: StatueKind, status: u8) {
        self.progress.set_status(kind, status);
    }

    pub fn progress(&self) -> &ProgressState {
        &self.progress
    }

    /// 当前房间的雕像系统状态。
    #[must_use]
    pub fn statues(&self) -> &StatueSystem {
        &self.statues
    }

    /// 小 Boss 击杀延时语义值（Kraid=2/Ridley=4；S5 消费）。
    #[must_use]
    pub fn mini_boss_kill_delay(&self) -> u8 {
        self.enemies.mini_boss_kill_delay
    }

    /// 玩家能量罐数量（0..=6；玩家尚未创建时为 0）。
    #[must_use]
    pub fn energy_tank_count(&self) -> u8 {
        self.player.as_ref().map_or(0, Player::energy_tank_count)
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
    pub fn hud(&self) -> crate::Hud {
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
        self.world.viewport.scroll_x as u8
    }

    /// 当前视野纵向像素偏移（`world.scroll_y` 投影源）。
    ///
    /// EndGame（结局/职员表）期间，原版同一 `$FC ScrollY` 变量用作 credits 滚动量
    /// （`crates/game-core/src/ending.rs` 的 `EndingState::scroll_y`，v1 段
    /// `RollCredits` 每 4 帧 +1），此处按模式切换到该投影。
    pub fn scroll_y(&self) -> u8 {
        if self.mode == Mode::Ending {
            if let Some(ending) = &self.ending {
                return ending.scroll_y;
            }
        }
        self.world.viewport.scroll_y as u8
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
    pub fn scroll_direction(&self) -> crate::ScrollDirection {
        self.world.viewport.direction
    }

    /// 本 tick 敌人/玩家投射物绘制滚动（见 `DrawScroll` 说明）。
    pub fn draw_scroll(&self) -> DrawScroll {
        self.draw_scroll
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

    /// 普通敌人六槽（只读，供契约投影）。
    pub fn enemy_slots(&self) -> &[EnemySlot; enemies::ENEMY_SLOT_COUNT] {
        &self.enemies.enemies
    }

    /// 敌弹六槽（只读）。
    pub fn enemy_projectile_slots(&self) -> &[EnemySlot; enemies::ENEMY_PROJECTILE_SLOT_COUNT] {
        &self.enemies.enemy_projectiles
    }

    /// 敌人爆炸四槽（只读）。
    pub fn enemy_explosions(&self) -> &[EnemyExplosionSlot; enemies::ENEMY_EXPLOSION_SLOT_COUNT] {
        &self.enemies.explosions
    }

    /// 本拍爆炸槽是否写入了 OAM（`DrawEnemy` 阴影；移除当拍仍为 true，冻结拍保留）。
    pub fn drawn_enemy_explosions(&self) -> &[bool; enemies::ENEMY_EXPLOSION_SLOT_COUNT] {
        &self.enemies.drawn_explosions
    }

    /// 本拍 Skree 弹槽是否写入了 OAM（`ObjDrawFrame` 阴影）。
    pub fn drawn_enemy_skree_projectiles(&self) -> &[bool; enemies::SKREE_PROJECTILE_SLOT_COUNT] {
        &self.enemies.drawn_skree_projectiles
    }

    /// Skree 投射物四槽（只读）。
    pub fn enemy_skree_projectiles(&self) -> &[SkreeProjectileSlot; enemies::SKREE_PROJECTILE_SLOT_COUNT] {
        &self.enemies.skree_projectiles
    }

    /// Mellow 四槽（只读）。
    pub fn enemy_mellows(&self) -> &[MellowSlot; enemies::MELLOW_SLOT_COUNT] {
        &self.enemies.mellows
    }

    /// PipeBugHole 四槽（只读）。
    pub fn enemy_pipe_bug_holes(&self) -> &[PipeBugHoleSlot; enemies::PIPE_BUG_HOLE_SLOT_COUNT] {
        &self.enemies.pipe_bug_holes
    }

    /// 敌人池（只读；诊断/测试）。
    pub fn enemy_pool(&self) -> &EnemyPool {
        &self.enemies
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
        self.room_load_window.map_or(0, |window| window.remaining_ticks)
    }

    /// 标题/开始流程当前相位。
    pub fn title_phase(&self) -> TitlePhase {
        self.flow.phase()
    }

    /// 进入游戏的剩余 tick（`GAME_ENTERING_TICKS` 起递减；玩家就绪后为 0）。
    pub fn entering_remaining(&self) -> u32 {
        self.entering_remaining
    }

    /// 开场锁剩余 tick（进引擎前 >0）。
    pub fn intro_lock_remaining(&self) -> u32 {
        self.intro_lock_remaining
    }

    /// 开场锁总时长（ready 拍冻结；进引擎前 >0）。
    pub fn intro_lock_total(&self) -> u32 {
        self.intro_lock_total
    }

    /// 开场锁已过 tick 数（ready 拍 = 0；完成拍 = total-1；进引擎后 = total）。
    pub fn intro_lock_elapsed(&self) -> u32 {
        self.intro_lock_elapsed
    }

    /// 就绪拍快照的 `TimerDelay($29)`（0..=9）。
    pub fn intro_timer_delay(&self) -> u8 {
        self.intro_timer_delay
    }

    /// 开场 `Timer3` 语义值（`44 - min(44, (elapsed + 9 - delay) / 10)`；44..=0）。
    pub fn intro_timer(&self) -> u8 {
        let elapsed = self.intro_lock_elapsed;
        let delay = u32::from(self.intro_timer_delay);
        let decrement = (elapsed + 9 - delay) / INTRO_TIMER_PRESCALER;
        (44 - decrement.min(44)) as u8
    }

    /// 开始菜单进入后的 tick 数（进入拍 = 0；非 StartMenu 时为 0）。
    pub fn menu_age(&self) -> u32 {
        self.flow.menu_age()
    }

    /// 开始菜单是否已确认（START 沿且选择 Start）。
    pub fn menu_confirmed(&self) -> bool {
        self.flow.menu_confirmed()
    }

    /// 开始菜单当前是否选中 CONTINUE（否则 START）。
    pub fn continue_selected(&self) -> bool {
        self.flow.continue_selected()
    }

    /// 旧 `TitleRoutine` 语义投影（255=未进标题，0..=30=标题状态）。
    pub fn title_routine(&self) -> u8 {
        self.flow.routine()
    }

    /// 结局标记（旧 `AtEnding` 语义：`0` 未进入、`1` 已经结局电梯触发）。
    pub fn at_ending(&self) -> u8 {
        self.tourian.at_ending
    }

    /// 当前 `EndingType` 投影（未进入结局/重启后为 0）。
    pub fn ending_kind(&self) -> u8 {
        self.ending.as_ref().map_or(0, |ending| ending.ending_kind)
    }

    /// 当前 EndGame 阶段投影。
    pub fn ending_stage(&self) -> Option<EndingStage> {
        self.ending.as_ref().map(|ending| ending.stage)
    }

    /// EndGame 语义状态（只读；诊断/测试）。
    pub fn ending_state(&self) -> Option<&EndingState> {
        self.ending.as_ref()
    }

    /// 本帧被导弹命中的 Tourian 玻璃位置（等待 TileBlast/几何消费者处理）。
    #[must_use]
    pub fn last_tourian_glass_hits(&self) -> &[Position] {
        &self.last_tourian_glass_hits
    }

    /// NAR 特殊密码是否已激活。
    pub fn nar_active(&self) -> bool {
        self.nar_active
    }

    /// 游戏年龄（4 字节低字节在前；密码导出/恢复语义值）。
    pub fn samus_age(&self) -> [u8; 4] {
        self.samus_age
    }

    /// JustInBailey 外观标记。
    pub fn just_in_bailey(&self) -> bool {
        self.just_in_bailey
    }

    /// 已推进的 tick 数（从 0 开始，每次 [`Sim::tick`] 加 1）。
    pub fn tick_count(&self) -> u32 {
        self.tick_count
    }

    /// 软复位：回到开机标题初始语义状态（清空会话态，不保留密码恢复进度）。
    ///
    /// 等价于旧 `InitializeAfterReset` 之后的新会话；输入回放的 cmd bit0 使用它。
    pub fn reset_soft(&mut self) {
        *self = Self::new().expect("Sim 复位失败：起始房间资产不可用");
    }

    /// 硬复位（上电）：完整重建开机初始语义状态。
    pub fn reset_power_on(&mut self) {
        *self = Self::new().expect("Sim 复位失败：起始房间资产不可用");
    }

    /// 放置型换区（`area` provision / 原版 `DestroyEnemies 07:C8BB` 语义）。
    ///
    /// 只置 `world.area` 并按原版 `DestroyEnemies` 清空敌人池（含
    /// `EnsExtra` 槽状态、`MetroidOnSamus` 与 MetroidLatch，见
    /// `EnemyPool::clear_for_room`）；保持当前房布局、门、PowerUp、音乐、
    /// 雕像门与行进上下文不变，目标房由随后 pan 的 `finish_room_load` 按
    /// 新区域装载。**不复用 `switch_area`**：后者按 `ElevatorD8BF 07:D8BF` 语义只换区
    /// （清敌池 + 切音乐 + Tourian 特项刷新），同样不载房，但会处理音乐/调色板状态；
    /// placement 路径不改音乐。
    pub fn switch_area_placement(&mut self, area: crate::AreaId) {
        self.world.area = area;
        // `DestroyEnemies 07:C8BB`（`refs/m1disasm/SRC/prg7_engine.asm:1948-1965`）：
        // 清敌人槽与 `EnsExtra` 全槽、`MetroidOnSamus`，并清 MetroidLatch。
        self.enemies.clear_for_room();
    }

    /// 场景夹具（分段验证）：「把角色放到任意地图位置」——复刻原版夹具注入的
    /// 状态/页/方向/实体落点与 pan 启动节奏（保留开场 `SamusIntro` 锁、不立即
    /// `finish_room_load`：开场锁结束后的首个 GameEngine tick 由 `ScrollDoor`
    /// 推进 ScrollX 2→3 并让出本拍，随后载入窗下一拍 `finish_room_load` 并补
    /// 第二次 `ScrollDoor`，再一拍末冻拍）。同区路径现代首个世界 tick 仍比原版晚 1 拍，
    /// 为 known-gap（跨区夹具方向相反、差 4–5 拍，见已知差 6）；原版 130 帧（含
    /// `SetupRoom` 的 `$5A` F0..F4 链）的其余细节
    /// 见 `docs/findings/placement-provision-known-gaps.md`。
    ///
    /// `tools/movie_ref/room_sweep.py` 的放置夹具写四字节触发门滚屏过渡：
    /// `$005A=room`、`$0049=3`（`ScrollDir=Right`）、`$00FD=2`（`ScrollX`）、
    /// `$0056=1`（`DoorEntryStatus`），再写地图格 `$004F/$0050` 与玩家坐标
    /// `$030C=0/$030D/$030E`；之后完全由原版流程推进：
    /// `ScrollDoor 07:E1F1` → `ScrollRight 07:E6D2` 每迭代 2px 推进 `ScrollX`，
    /// 目标房经 `SelectRoomRAM 07:EA05`/`DrawRoom 07:EAAA` 画进
    /// `GetNameTableAtScrollDir=(PPUCTRL_ZP^ScrollDir)&1` 页（注入时 = 1），
    /// 旧房布局留在页 0；回绕翻显示页后 `DoOneDoorScroll 07:E22C` 把 `ScrollDir`
    /// 翻成 Up 并置 `DoorEntryStatus=5` 结束 pan（夹具在 +140 帧再写回横向方向）。
    /// pan 期间玩家仍是站立态（`sa_Stand 07:CC36` 无输入走 `ExitSub`，不跑物理）。
    /// 原版过门时 `MoveOutDoor 07:D3F7` 在 `Samus.x` 回绕 255↔0 时调
    /// `ToggleSamusHi 07:E249`，使 `Samus.hi` 与目标房所在页（
    /// `GetNameTableAtScrollDir 07:EB85` = `(PPUCTRL_ZP ^ ScrollDir) & 1`，注入时
    /// `PPUCTRL_ZP=0`、方向 Right ⇒ 页 1）对齐；这里同样把玩家页置到目标页
    /// （保留 `display_page`；`name_table_page()` = x 页位 ^ `vertical_page_flip`），
    /// 否则玩家与房间敌人/布局分处两页（Samus 不绘制、子弹/接触不命中，见
    /// `docs/findings/placement-provision-known-gaps.md` 已知差 3）。
    ///
    /// 所以这里**不瞬时切房**：活动页保持当前房布局（`room_state().room` 不变，
    /// 碰撞瓦片仍是旧房页），只预置视口 `scroll_x=2`、方向 Right、待载目标房与
    /// `DoorEntryStatus=1`；目标房在门滚触发后的载入窗完成拍装进目标页
    /// （`load_neighbor` → 实体/门/道具/特项/瓦片爆清目标页）；`finish_room_load`
    /// 同时置 `world.room`、切房间音乐与 `statues`。
    ///
    /// 允许跨区放置（`area` 与当前区不同时按 `DestroyEnemies 07:C8BB` 语义
    /// 清敌池/`MetroidOnSamus`，见 [`Self::switch_area_placement`]，目标房由
    /// pan 的 `finish_room_load` 从 `world.area` 装载）；目标房数据缺失或
    /// 当前不在游戏内（无活动房间/玩家）时返回 `false` 且不改状态。
    /// `progress`/`item_history`/玩家能力能量保持（可先用其它 provisions
    /// 设置）；速度保持（建议放在静止站立点）。
    pub fn place_room(&mut self, area: u8, room: u8, map_x: u8, map_y: u8, x: i32, y: i32) -> bool {
        let area_id = crate::AreaId::from_raw(area);
        if self.mode != Mode::Game
            || self.player.is_none()
            || self.world.room.is_none()
            || self.room_load_window.is_some()
            || self.world.scroll.pending_room.is_some()
        {
            return false;
        }
        // 夹具只写房号与滚屏字节，目标房数据须在（先验证再改状态）。
        if RoomState::load(area, room, map_x, map_y, crate::ScrollDirection::Right).is_none() {
            return false;
        }
        if self.world.area != area_id {
            self.switch_area_placement(area_id);
        }
        let right = crate::ScrollDirection::Right;
        self.paused = false;
        self.pending_go_password = false;
        self.pending_title_switch = false;
        self.pending_prepare_game_over = false;
        self.wait_timer = None;
        self.entering_remaining = 0;
        // 夹具写 `$005A=room`：原版 `CheckUpdateNameTable → SetupRoom` 在首次
        // `ScrollDoor → ScrollRight/Left` 调用里才载房（`07:E54A`），故这里只留下
        // 待载房号，等该拍窗口完成拍 `finish_room_load`。`intro_lock_remaining`
        // 保持原值：原版 `SamusIntro` 尚未结束时不会进 `GameEngine` 的 ScrollDoor。
        self.world.viewport = crate::Viewport {
            scroll_x: 2,
            scroll_y: 0,
            map_x,
            map_y,
            direction: right,
        };
        // 夹具不写 PPUCTRL：保留显示页（`(display_page ^ ScrollDir) & 1` 才与
        // 原版 DrawRoom 的目标页一致）。
        let display_page = self.world.scroll.display_page;
        self.world.scroll = crate::scroll::ScrollRuntime::new(right);
        self.world.scroll.display_page = display_page;
        self.world.scroll.pending_room = Some(room);
        self.world.door = None;
        let viewport = self.world.viewport;
        let runtime = self.world.scroll.clone();
        let target_page = (display_page ^ right.code()) & 1;
        {
            let player = self.player.as_mut().expect("player 已检查");
            // 对齐 `Samus.hi`：name_table_page() = x 页位 ^ vertical_page_flip。
            let page_bit = (player.name_table_page() ^ target_page) & 1;
            let x_page = ((player.position.x >> 8) & 1) as u8 ^ page_bit;
            player.position = Position {
                x: x.rem_euclid(256) + i32::from(x_page) * 256,
                y,
            };
            player.set_scroll_state(ScrollState::from_parts_in_area(area_id, viewport, runtime));
        }
        // `$0056=1`：`ScrollDoor 07:E1F1` 据此推进 pan（2px/帧 → 回绕结束）。
        self.doors.set_entry_status(1);
        true
    }

    /// 夹具注入：写 `DoorEntryStatus`（旧 `$0056`）。放置 pan 结束会残留 5
    /// （见 `tools/movie_ref/room_sweep.py` 与 `docs/findings/placement-provision-known-gaps.md`
    /// 已知差 2），过门场景可显式写回 0 解除阻塞；也可在门过渡前写 1..4 触发门滚。
    pub fn set_door_entry_status(&mut self, entry_status: u8) {
        self.doors.set_entry_status(entry_status);
    }

    /// 夹具注入：写 `ScrollDir`（旧 `$0049`；`EndOfRoom` 只写 `TempScrollDir`，
    /// 所以这里只改视口方向，`runtime.temp_direction` 保持原值——与注入的
    /// `$0049=3`/`+140` 写回同一语义）。
    pub fn set_scroll_direction(&mut self, direction: crate::ScrollDirection) {
        self.world.viewport.direction = direction;
        if let Some(player) = self.player.as_mut() {
            let mut state = player.scroll_state().clone();
            state.viewport.direction = direction;
            player.set_scroll_state(state);
        }
    }

    /// 当前 WaitTimer（只读）。
    pub fn wait_timer(&self) -> Option<WaitTimerState> {
        self.wait_timer
    }

    /// PauseMode 是否激活。
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// MotherBrainStatus 语义值（Task5 填充）。
    pub fn mother_brain_status(&self) -> u8 {
        self.mother_brain_status
    }

    /// EndTimer 高字节（`$FF`=未启动）。
    pub fn end_timer_high_byte(&self) -> u8 {
        self.end_timer_high_byte
    }

    /// 当前是否处于可快照的稳定态：游戏内、玩家/房间存在，且不在载房冻结窗、
    /// 门过渡、电梯运行、WaitTimer、开场进入/开场锁、Tourian 逃逸计时、
    /// MotherBrain 战斗/剧情状态或标题/密码转场待切换拍中。
    /// 这些瞬态/计时/战斗状态未纳入 `SaveSnapshotV4`，因此快照只接受稳定态。
    pub fn is_stable_for_snapshot(&self) -> bool {
        self.mode == Mode::Game
            && self.player.is_some()
            && self.world.room.is_some()
            && self.room_load_window_remaining() == 0
            && self.door_scroll_status() == 0
            && self.door_entry_status() == 0
            && matches!(self.elevators.phase(), ElevatorPhase::Empty | ElevatorPhase::Idle)
            && self.end_timer_high_byte == 255
            && self.wait_timer.is_none()
            && self.entering_remaining == 0
            && self.intro_lock_remaining == 0
            && self.mother_brain_status == 0
            && !self.pending_title_switch
            && !self.pending_go_password
            && !self.pending_prepare_game_over
    }

    /// Kraid 雕像/击败状态投影。
    pub fn kraid_status(&self) -> u8 {
        self.progress.kraid_status()
    }

    /// Ridley 雕像/击败状态投影。
    pub fn ridley_status(&self) -> u8 {
        self.progress.ridley_status()
    }

    /// 桥生成标记投影。
    pub fn bridge_spawned(&self) -> bool {
        self.progress.bridge_spawned()
    }

    /// EndTimer 两字节 BCD 原始值（低字节在低 8 位）。
    pub fn end_timer(&self) -> u16 {
        u16::from_le_bytes([self.tourian.end_timer_low, self.tourian.end_timer_high])
    }

    /// 最近一帧声音输出（尚未 tick 时为 `None`）。
    pub fn sound_frame(&self) -> Option<&SoundFrame> {
        self.sound_frame.as_ref()
    }

    /// 取走最近一帧声音输出。
    pub fn take_sound_frame(&mut self) -> Option<SoundFrame> {
        self.sound_frame.take()
    }

    /// 最近一帧三路音效占用（Lead1/Lead2/Wave）。
    pub fn sfx_used(&self) -> [u8; 3] {
        self.last_sfx_used
    }

    /// 向声音引擎提交语义请求（Task4 接线；玩法/流程触发由 Task5/6 接入）。
    pub fn submit_sound(&mut self, request: SoundRequest) {
        self.sound.submit(request);
    }

    /// 以语义 ID 提交一次 SFX 初始化请求。
    fn submit_sfx(&mut self, id: SfxId) {
        let (channel, _) = request_slot(id);
        self.submit_sound(SoundRequest::SfxInit { channel, id });
    }

    /// 提交一次音乐初始化请求（S6 Task6，语义请求不写寄存器）。
    fn submit_music(&mut self, id: MusicId) {
        self.submit_sound(SoundRequest::MusicInit(id));
    }

    /// 旧 `StartMusic`（`$D92C`）：上行电梯过渡或待播物品房音乐时播 ItemRoom，
    /// 否则播当前区域 BGM；ItemRoom 路径把状态置 `129`。
    fn start_music(&mut self, elevator_upward: bool) {
        let status = self.power_ups.item_room_music();
        let id = if elevator_upward || (status != 0 && status & 128 == 0) {
            self.power_ups.set_item_room_music(129);
            MusicId::ItemRoom
        } else {
            let flag = if let Some(area_def) = crate::content::installed_area_definition(self.world.area.raw()) {
                area_def.music_flag
            } else {
                match self.world.area.raw() {
                    0 => 1,
                    1 => 8,
                    2 => 16,
                    3 => 64,
                    4 => 128,
                    _ => 1,
                }
            };
            area_music_id(flag)
        };
        self.submit_music(id);
    }

    /// 旧 `GetRoomNum` 的 `ItemRoomMusicStatus` 更新：进入列表中的物品房置 1，
    /// 非物品房若原值非 0 则置 `128`（待下一次 `StartMusic` 回区乐）。
    fn update_item_room_music_for_room(&mut self, room_no: u8) {
        // 旧 GetRoomNum 对 `$FF` 未用房号直接返回，不修改 ItemRoomMusicStatus。
        if room_no == 255 {
            return;
        }
        let in_item_room = crate::content::installed_area_definition(self.world.area.raw())
            .is_some_and(|area_def| area_def.item_rooms.contains(&room_no));
        if in_item_room {
            self.power_ups.set_item_room_music(1);
        } else if self.power_ups.item_room_music() != 0 {
            self.power_ups.set_item_room_music(128);
        }
    }

    /// 旧 `SamusDoor` 完成后的音乐分支：待播物品曲/回区乐，以及 Kraid/Ridley
    /// 在场时的 Tourian BGM 请求。
    fn finish_door_music(&mut self) {
        let status = self.power_ups.item_room_music();
        if status != 0 {
            self.start_music(false);
            if status & 128 != 0 {
                self.power_ups.set_item_room_music(0);
            }
        }
        if self.kraid_ridley_present {
            self.submit_music(MusicId::Tourian);
            self.kraid_ridley_present = false;
            self.power_ups.set_item_room_music(128);
        }
    }

    /// 清空声音引擎与最近一帧输出（新游戏/密码恢复/模式切换）。
    fn reset_sound(&mut self) {
        self.sound = SoundEngine::new();
        self.sound_frame = None;
        self.last_sfx_used = [0; 3];
        self.pending_samus_hits.clear();
    }

    /// 旧 `UpdateTimer` 的 `TimerDelay` 步进；返回本帧是否发生 `Timer3` 递减。
    fn advance_timer_delay(&mut self) -> bool {
        if self.timer_delay == 0 {
            self.timer_delay = 9;
            true
        } else {
            self.timer_delay -= 1;
            false
        }
    }

    /// 当前敌方帧计数（与旧主循环 FrameCount 同语义的只读投影）。
    pub fn enemy_frame_count(&self) -> u8 {
        self.enemy_frame_count
    }

    /// OAM 阴影里的道具槽（最近一次 `UpdateAllPowerUps` 绘制拍快照；冻结拍保持）。
    pub fn drawn_items(&self) -> &[PowerUpSlot; 2] {
        &self.drawn_items
    }

    /// OAM 阴影绘制拍使用的 NES `FrameCount`；`WaitTimer`/暂停等冻结拍保持。
    pub fn drawn_frame_count(&self) -> u8 {
        self.drawn_frame_count
    }

    /// 当前确定性随机数状态（只读；用于契约/测试观测）。
    pub fn random_state(&self) -> (u8, u8) {
        (self.rng.random_number_1, self.rng.random_number_2)
    }

    /// 推进一个 tick，返回本 tick 产生的事件（产生顺序由规格 §4.6 固定）。
    pub fn tick(&mut self, input: &InputFrame) -> Vec<GameEvent> {
        let events = self.tick_world(input);
        if !self.hold_enemy_frame_increment {
            self.enemy_frame_count = self.enemy_frame_count.wrapping_add(1);
        }
        self.sound.beam_flags = self.weapons.has_beam_sfx;
        let frame = self.sound.tick(self.tick_count as u8);
        self.last_sfx_used = frame.sfx_used;
        self.sound_frame = Some(frame);
        events
    }

    fn tick_world(&mut self, input: &InputFrame) -> Vec<GameEvent> {
        let held = input.held;
        let mut events = Vec::new();
        let mut frame_sfx: Vec<SfxId> = Vec::new();
        let mut frame_silence = false;
        let mut schedule_samus_hit = false;
        let frame_item_history_before = self.item_history.len();
        let mut scroll_after_tick: Option<ScrollState> = None;
        let mut pending_elevator_area: Option<crate::AreaId> = None;
        let mut door_scroll_load_triggered = false;
        let mut door_scroll_split_pending = false;
        let mut door_completed = false;
        let mut power_up_picked = false;
        let mut game_engine_updated = false;
        // ① 输入意图每 tick 解码（含 Title 期），状态跨 Title→Game 连续维护。
        let intent = self.decoder.decode(held);
        // 现代输入按下沿与跳跃缓冲：仅在游戏内且玩家可控的活跃帧累积；暂停/标题/
        // 载房/切换/等待等非活跃帧清空缓冲，但仍跟踪按下沿，避免恢复后把已按住
        // 的跳键误判为新按下。
        let modern_edges = self.modern_edges.decode(held);
        let buffer_active = self.mode == Mode::Game
            && self.player.as_ref().is_some_and(Player::is_ready)
            && !self.paused
            && self.room_load_window.is_none()
            && self.entering_remaining <= 1
            && !self.pending_title_switch
            && !self.pending_prepare_game_over
            && self.wait_timer.is_none();
        if buffer_active {
            self.input_buffer.age();
            self.input_buffer.record(&modern_edges);
        } else {
            self.input_buffer.clear();
        }
        self.hold_enemy_frame_increment = false;
        // 默认绘制滚动 = tick 起始世界视口（无玩家分支/载房冻结窗）；有玩家时在
        // `ScrollDoor` 之后、玩家 tick 之前覆盖（见 `draw_scroll` 字段说明）。
        self.draw_scroll = DrawScroll {
            scroll_x: self.world.viewport.scroll_x as u8,
            scroll_y: self.world.viewport.scroll_y as u8,
            display_page: self.world.scroll.display_page,
        };
        // 旧主循环顶部 `RandomNumbers`（07:C000）在迭代逻辑之前步进；未完成迭代
        // （boot/GameInit 等待/载房冻结）三条路径均跳过。FrameCount 仍在迭代末尾递增。
        let iteration_hold = self.enemy_clock_boot_frames > 0
            || self.pending_mode_switch
            || (self.mode == Mode::Game && (self.room_load_window.is_some() || self.entering_remaining > 1));
        if iteration_hold {
            self.hold_enemy_frame_increment = true;
        } else {
            self.rng.step();
        }
        if self.enemy_clock_boot_frames > 0 {
            // FCEUX 实测 f1..f16 主循环尚未开始迭代：FrameCount 始终为 0xFF，
            // 直到 f17 首次迭代末尾 INC 为 0。
            self.enemy_clock_boot_frames -= 1;
            self.hold_enemy_frame_increment = true;
        }
        // BankSwitch 帧：GoPassword/GameOver 排队后从 Game 切入标题轴。
        // GoPassword 的 `$19` 投影已在 GoPassword 拍建立；GameOver 的 `$1C` 投影
        // 已在 PrepareGameOver 拍建立，本拍标题轴执行相应例程。
        if self.mode == Mode::Game && self.pending_title_switch {
            self.pending_title_switch = false;
            self.mode = Mode::Title;
            self.player = None;
            self.paused = false;
            self.reset_sound();
            push_event(&mut events, GameEvent::GameModeChanged { mode: Mode::Title });
        }
        // 结局电梯锁定后的 BankSwitch 拍：旧核心 `$8F` 电梯只设 TitleRoutine=$1D/AtEnding++，
        // GameMode 仍在下一帧 CheckBankSwitch 才切到 ending。
        if self.mode == Mode::Game && self.pending_ending_switch {
            self.pending_ending_switch = false;
            self.mode = Mode::Ending;
            self.reset_sound();
            self.submit_music(MusicId::End);
            self.prev_title_routine = self.flow.routine();
            push_event(&mut events, GameEvent::GameModeChanged { mode: Mode::Ending });
        }
        // 载房冻结窗：旧核心 `iter_bogged` 让出主循环；本 tick 不推进世界/玩家。
        // 统一窗口 = 触发拍（s）+ `pre_freeze` 拍冻结 + 完成拍（finish_room_load，
        // 门过渡在完成拍再做第二次 ScrollDoor + 重建滚动）+ 末冻拍（清窗，不移动）。
        if self.mode == Mode::Game && self.room_load_window.is_some() {
            // 载房冻结窗对应旧主循环让出（iter_bogged）的帧，FrameCount 不推进。
            self.hold_enemy_frame_increment = true;
            let window = self.room_load_window.as_ref().expect("room_load_window checked above");
            let step = window.split_step;
            let pre_freeze = window.split_pre_freeze;
            let target_room = window.target_room;
            let door_scroll_split = window.door_scroll_split;
            let room_loaded_early = window.room_loaded_early;
            if step < pre_freeze {
                let window = self.room_load_window.as_mut().expect("room_load_window checked above");
                window.split_step += 1;
                window.remaining_ticks = window.remaining_ticks.saturating_sub(1);
            } else if step == pre_freeze {
                {
                    let window = self.room_load_window.as_mut().expect("room_load_window checked above");
                    window.split_step += 1;
                    window.remaining_ticks = window.remaining_ticks.saturating_sub(1);
                }
                if !room_loaded_early {
                    self.finish_room_load(target_room);
                }
                if door_scroll_split {
                    // 门过渡滚屏触发：旧 core/ROM 的两次 ScrollDoor 调用被载房窗拆开——
                    // 触发拍只执行第一次调用，完成拍执行挂起的第二次调用，随后末冻拍后恢复。
                    // 以世界滚动状态为基准（其 pending 房间已在本窗开始拍消费），
                    // 避免沿用玩家缓存里残留的 pending 房间再次建窗。
                    let mut scroll = ScrollState::from_parts_in_area(
                        self.world.area,
                        self.world.viewport,
                        self.world.scroll.clone(),
                    );
                    if let Some(player) = self.player.as_ref() {
                        let screen_x = (player.position.x & 255) as u8;
                        self.doors.scroll_door(&mut scroll, screen_x);
                    }
                    if let Some(player) = self.player.as_mut() {
                        player.set_scroll_state(scroll.clone());
                    }
                    self.apply_scroll_after_tick(scroll, false);
                }
                // 载房完成拍：旧迭代在同帧先完成让出的房间装填再走完世界逻辑，
                // 相位 ⑯（PipeBugHole）在此拍也要执行一次（见 f6150 起整世界滞后 1 帧
                // 的根因：洞口槽的卸载/重生周期与 NES 差 1 拍，导致 half_rate_skip
                // 相位反转）。仅补该相位，不改窗口长度/末冻拍语义。
                if !room_loaded_early {
                    self.update_pipe_bug_holes_after_load();
                }
            } else {
                self.room_load_window = None;
            }
            self.prev_held = held;
            self.tick_count += 1;
            return events;
        }
        // 原版主循环每完成一次迭代才 inc FrameCount；他在本 tick 的世界/敌方逻辑
        // 结束之后（07:C0C5），所以 AI 读到的仍是上一拍末的 FrameCount，递增统一放到
        // `Sim::tick` 外壳里；boot/GameInit/载房冻结等未完成迭代的帧不递增。
        if self.mode == Mode::Ending && !self.pending_mode_switch {
            // EndGame：世界/敌人/武器/碰撞全部停更；仅 EndGame 状态机推进，
            // 并保留 FrameCount 递增、Timer3 语义与 RNG 步进。
            self.tick_ending(&intent, &mut events);
            self.prev_held = held;
            self.tick_count += 1;
            return events;
        }
        let mut timer3_decrement = false;
        if self.mode == Mode::Game {
            timer3_decrement = self.advance_timer_delay();
            self.sync_player_story_invulnerability();
            if self.pending_prepare_game_over {
                // PrepareGameOver 例程拍：只设置 TitleRoutine=$1C 与 BankSwitchPending，
                // GameMode 仍为 game；下一拍 CheckBankSwitch 才切标题轴。
                self.pending_prepare_game_over = false;
                self.flow.begin_game_over();
                self.pending_title_switch = true;
                self.finish_frozen_tick(held);
                return events;
            }
            if self.pending_go_password {
                // GoPassword 例程拍：TitleRoutine=$19 + BankSwitchPending，切轴在下一拍。
                self.pending_go_password = false;
                // 旧 GoPassword 写 SilenceMusic。
                self.submit_sound(SoundRequest::Silence(true));
                self.flow.begin_password_display(0);
                self.pending_title_switch = true;
                self.finish_frozen_tick(held);
                return events;
            }
            if let Some(mut timer) = self.wait_timer.take() {
                let finished = timer.advance(timer3_decrement);
                if finished {
                    if timer.next == MainStage::PrepareGameOver {
                        // WaitTimer 到期只写 MainRoutine=PrepareGameOver；下一拍执行 Setup。
                        self.pending_prepare_game_over = true;
                    } else if timer.next == MainStage::GameEngine {
                        // 旧 WaitTimer：NextRoutine!=4/6 才 StartMusic（恢复区/物品 BGM）。
                        self.start_music(false);
                    }
                } else {
                    self.wait_timer = Some(timer);
                }
                self.finish_frozen_tick(held);
                return events;
            }
            if self.paused {
                if intent.changed.start {
                    // PauseMode START 边沿恢复并同帧执行 GameEngine。
                    self.paused = false;
                    self.submit_sound(SoundRequest::Pause(false));
                } else if input.player2.jump && input.player2.up && self.end_timer_high_byte == 255 {
                    self.paused = false;
                    self.submit_sound(SoundRequest::Pause(false));
                    self.pending_go_password = true;
                    self.finish_frozen_tick(held);
                    return events;
                } else {
                    self.finish_frozen_tick(held);
                    return events;
                }
            } else if intent.changed.start
                && self.entering_remaining == 0
                && self.intro_lock_remaining == 0
                && self.player.is_some()
            {
                // GoMainRoutine 先 toggle GamePaused 再同帧派发 PauseMode：
                // START 与 Joy2 A+UP 同拍且 EndTimer 未启动时直接进入 GoPassword。
                if input.player2.jump && input.player2.up && self.end_timer_high_byte == 255 {
                    self.paused = false;
                    self.pending_go_password = true;
                } else {
                    self.paused = true;
                    self.submit_sound(SoundRequest::Pause(true));
                }
                self.finish_frozen_tick(held);
                return events;
            }
        }
        // 旧 `GameEngine 07:C92B`：`jsr ScrollDoor` ×2 发生在 `UpdateWorld 07:CB29` 之前；
        // 敌人/投射物本 tick 的 `IsObjectVisible` 与 `draw_scroll` 必须用 ScrollDoor 之后
        // 的滚动/显示页。玩家阶段（③）不再重复滚门。
        if self.mode == Mode::Game
            && self.entering_remaining == 0
            && self.intro_lock_remaining == 0
            && self.player.is_some()
        {
            let (triggered, split_pending) = self.apply_scroll_door_before_world();
            door_scroll_load_triggered = triggered;
            door_scroll_split_pending = split_pending;
        }
        // 旧 `ScrollDoor 07:E1F1`（在 `UpdateWorld` 之前）触发的滚屏：`ScrollLeft/Right`
        // → `CheckUpdateNameTable 07:E54A` → `SetupRoom 07:EA2B` 首次调用即
        // `DeleteOffscreenRoomSprites 07:EC9B`（清目标名表旧对象/洞槽），早于本 tick
        // 相位① 与相位⑯。这里在同一拍补做清屏，否则相位⑯ PipeBugHole 会在清屏前多 spawn 一次。
        if door_scroll_load_triggered {
            if let Some(player) = self.player.as_ref() {
                let state = player.scroll_state();
                let target_page = (state.runtime.display_page ^ state.viewport.direction.code()) & 1;
                self.enemies.delete_offscreen_room_sprites(target_page);
            }
            // NES `GameEngine 07:C92B` 的 `ScrollDoor`×2 在 `UpdateWorld 07:CB29` 之前，
            // `ScrollLeft/Right` → `CheckUpdateNameTable 07:E54A` → `SetupRoom 07:EA2B`
            // → `DrawRoom 07:EAAA` 的 `LoadEnemy 07:EB06` 先于同迭代 `UpdateAllEnemies 07:F345`。
            // 因此触发拍相位①前就要完成房间装填；否则新敌人会继承触发拍
            // `UpdateEnemy_UpdateEnData05Bit6 07:F3AA` 翻转后的槽残值（f8831 起 slot3/5 分叉）。
            self.load_room_at_door_scroll_trigger(door_scroll_split_pending);
        }
        // 分段验证夹具放置（`$005A=room` 预置）：原版在 `GameEngine` 的 `ScrollDoor`
        // 调用里经 `CheckUpdateNameTable 07:E54A → SetupRoom 07:EA2B` 同步载房，
        // 本迭代余下的 `UpdateWorld` 被让出（NES 804 拍载入敌人并补完本迭代）。
        // 门滚结果先回写世界，再按既有载房窗让出本拍；`door_scroll_split` 让完成拍
        // 补第二次 `ScrollDoor`（`$00FD` 3→4），与 NES 804 拍一致。
        if !door_scroll_load_triggered
            && self.mode == Mode::Game
            && self.entering_remaining == 0
            && self.intro_lock_remaining == 0
            && self.player.is_some()
        {
            if let Some(room) = self
                .player
                .as_ref()
                .and_then(|player| player.scroll_state().runtime.pending_room)
            {
                let mut scroll = self.player.as_ref().expect("player 已检查").scroll_state().clone();
                scroll.runtime.pending_room = None;
                self.world.viewport = scroll.viewport;
                self.world.scroll = scroll.runtime.clone();
                if let Some(player) = self.player.as_mut() {
                    player.set_scroll_state(scroll);
                }
                let pre_freeze = MODERN_ROOM_LOAD_PRE_FREEZE_TICKS;
                self.room_load_window = Some(RoomLoadWindow {
                    remaining_ticks: pre_freeze.saturating_add(2),
                    target_room: room,
                    door_scroll_split: true,
                    split_step: 0,
                    split_pre_freeze: pre_freeze,
                    room_loaded_early: false,
                });
                self.hold_enemy_frame_increment = true;
                self.finish_frozen_tick(held);
                return events;
            }
        }
        // ① UpdateAllEnemies：仅在 Game 正常可操作阶段（进入过渡与开场锁结束后）推进敌人。
        //    载房冻结窗在前文已提前 return，窗口内不推进敌人/RNG。
        let enemy_phases_active = self.mode == Mode::Game
            && self.entering_remaining == 0
            && self.intro_lock_remaining == 0
            && self.player.is_some();
        let mut enemy_status_before = [0u8; enemies::ENEMY_SLOT_COUNT];
        if enemy_phases_active {
            for (index, slot) in self.enemies.enemies.iter().enumerate() {
                enemy_status_before[index] = slot.status;
            }
            let health_before = self.player.as_ref().map(|player| player.health);
            let dead_before = self.player.as_ref().is_some_and(|player| player.action.is_dead_like());
            self.update_enemy_phase();
            frame_sfx.extend(self.enemies.take_pending_sfx());
            if let Some(player) = self.player.as_ref() {
                if health_before != Some(player.health) {
                    push_event(&mut events, GameEvent::PlayerDamaged { health: player.health });
                }
                if !dead_before && player.action.is_dead_like() {
                    push_event(&mut events, GameEvent::PlayerDied);
                }
            }
        }
        // ② 投射物更新先于玩家 tick：本 tick 新生成的弹不会在本 tick 移动。
        if let Some(player) = self.player.as_ref() {
            self.weapons.sync_from_player(player);
        }
        // `ScrollDoor` 已在阶段①之前写入玩家滚动状态（见上方）；这里用玩家滚动状态，
        // 保证投射物 `IsObjectVisible` 看到的是旧 `UpdateWorld` 时点的滚动/显示页。
        let (scroll_x, scroll_y, display_page, scroll_direction) = match self.player.as_ref() {
            Some(player) => {
                let state = player.scroll_state();
                (
                    state.viewport.scroll_x as u8,
                    state.viewport.scroll_y as u8,
                    state.runtime.display_page,
                    state.viewport.direction,
                )
            }
            None => (
                self.world.viewport.scroll_x as u8,
                self.world.viewport.scroll_y as u8,
                self.world.scroll.display_page,
                self.world.viewport.direction,
            ),
        };
        let projectile_context = crate::weapons::ProjectileContext {
            layout: &self.room.layout,
            other_layout: self.room.other_layout.as_ref(),
            active_page: self.room.active_page,
            scroll_x,
            scroll_y,
            display_page,
            scroll_direction,
        };
        self.weapons
            .update_projectiles_with_context(projectile_context, self.world.area.raw());
        self.apply_tourian_weapon_hits();
        frame_sfx.extend(self.weapons.take_pending_sfx());
        // 相位②：旧 `UpdateBullet_CollisionWithBG` 在本帧投射物更新中当帧写完门槽
        // `isHit`（prg7_engine.asm:4518/8240/8287）；相位⑫的 UpdateAllDoors 同帧消费它。
        if !self.weapons.door_hits.is_empty() {
            let door_hits = self.weapons.door_hits.clone();
            let unmatched = self.doors.apply_weapon_hits(&door_hits, &self.room.layout);
            if self.statues.is_active() {
                for position in unmatched {
                    self.statues.register_hit((position.x >> 3) as u8);
                }
            }
        }

        if self.pending_mode_switch {
            // ① 上 tick StartMenu 确认：本 tick 切到 Game；跳过 ②–③ 的递减/建玩家，
            //    仍执行 ④。事件发在切换 tick（f351）。
            self.pending_mode_switch = false;
            self.mode = Mode::Game;
            self.player = None;
            self.entering_remaining = GAME_ENTERING_TICKS;
            // FCEUX f19 切入 Game 的这拍主循环尚未完成（GameInit 等待），FrameCount 不增。
            self.hold_enemy_frame_increment = true;
            // 新游戏从标题开始：清空上一局的道具历史/进度/拾取槽/小 Boss 延时语义。
            // 密码恢复路径已在 apply_password_world_restore 建立对应状态，不在此清空。
            if self.restored_player.is_none() {
                self.reset_new_game_world();
            }
            self.enemies.mini_boss_kill_delay = 0;
            self.enemies.pending_boss_defeats.clear();
            self.enemies.boss_defeated = [false; 2];
            push_event(&mut events, GameEvent::GameModeChanged { mode: Mode::Game });
        } else if self.mode == Mode::Title {
            // ② 标题/开始状态机；确认意图在下一 tick 由 ① 执行。
            if self.pending_password.is_some() {
                let mut apply_restore = None;
                let mut switch_ready = false;
                if let Some(pending) = self.pending_password.as_mut() {
                    if pending.apply_delay > 0 {
                        pending.apply_delay -= 1;
                        if pending.apply_delay == 0 {
                            apply_restore = Some(pending.restore.clone());
                        }
                    } else if pending.switch_delay > 0 {
                        pending.switch_delay -= 1;
                        if pending.switch_delay == 0 {
                            switch_ready = true;
                        }
                    }
                }
                if let Some(restore) = apply_restore {
                    self.apply_password_world_restore(&restore);
                    self.restored_player = Some(restore);
                }
                if switch_ready {
                    self.pending_password = None;
                    self.pending_mode_switch = true;
                }
            } else {
                let title_phase_before = self.flow.phase();
                let outcome = self.flow.tick_intent(&intent, self.nar_active);
                if title_phase_before != TitlePhase::IntroBackground && self.flow.phase() == TitlePhase::IntroBackground
                {
                    // 旧 `DrawIntroBackground`（TitleRoutine=1）首拍请求开场曲。
                    self.submit_music(MusicId::Intro);
                }
                match outcome {
                    FlowOutcome::StartGame => self.pending_mode_switch = true,
                    FlowOutcome::RestoreGame(data) => {
                        self.pending_password = Some(PendingPasswordRestore {
                            restore: crate::password::restore_from_password(&data),
                            apply_delay: 1,
                            // START 消费拍后第 2 tick 应用恢复（f1190），第 8 tick 切 Game（f1196）。
                            switch_delay: 5,
                        });
                    }
                    FlowOutcome::RestoreNarGame => {
                        self.nar_active = true;
                        self.pending_mode_switch = true;
                    }
                    FlowOutcome::PasswordRejected => {
                        frame_sfx.push(SfxId::IncorrectPasswordLead1);
                    }
                    FlowOutcome::RequestPassword => {
                        let data = self.progress_password_data();
                        let seed = self.next_password_seed();
                        let chars = PasswordCodec::encode_with_seed(&data, seed);
                        self.flow.provide_display_password(chars);
                    }
                    FlowOutcome::None => {}
                }
            }
            self.record_password_submission(&mut events);
        } else if self.mode == Mode::Game {
            // ③ 进入房间过渡（f352..=f361 递减 10 次），随后在 f362 建玩家并启动
            //    开场控制锁（f362..=f801），f802 起才 tick 玩家。
            if self.entering_remaining > 0 {
                if self.entering_remaining > 1 {
                    // f20..f28：GameInit/RoomFadeIn 等待拍，旧主循环未完成一次迭代。
                    self.hold_enemy_frame_increment = true;
                }
                if self.entering_remaining == GAME_ENTERING_TICKS {
                    // f352 切到 Game 后 RAM 清零：契约 `player_damaged` 检测器把
                    // 65535→0 记为一次受伤（角色尚未创建）。
                    push_event(
                        &mut events,
                        GameEvent::PlayerDamaged {
                            health: crate::Health { energy: 0 },
                        },
                    );
                }
                self.entering_remaining -= 1;
                if self.entering_remaining == 0 {
                    // 旧 RoomFadeIn 完成时清 ItemRoomMusicStatus；音频切换本身留 S6。
                    self.power_ups.clear_item_room_music();
                }
            } else if self.player.is_none() {
                if let Some(restore) = self.restored_player.take() {
                    let mut player = Player::new_ready();
                    let area = self.world.area.raw();
                    let y = crate::content::installed_area_definition(area).map_or(176, |area_def| area_def.samus_y);
                    player.position.x = 128;
                    player.position.y = i32::from(y);
                    player.set_abilities(restore.abilities);
                    player.set_energy_tank_count(restore.energy_tanks);
                    player.set_max_missiles(restore.max_missiles);
                    player.set_missiles(restore.missiles);
                    self.samus_age = restore.samus_age;
                    self.just_in_bailey = restore.just_in_bailey;
                    self.player = Some(player);
                } else {
                    self.player = Some(Player::new_ready());
                }
                if let Some(player) = self.player.as_mut() {
                    player.set_modern_input(self.modern_input);
                }
                // BUG-095（原版 SamusInit 调用 SamusInitLoop 写入 PipeBugHoles 时误把
                // PipeBugHoles.1.y 当作 PipeBugHoles.3.status 写 $FF；见
                // prg7_engine.asm:1989）：Stage A 保真保留。
                self.enemies.pipe_bug_holes[1].y = 255;
                // 旧 `SamusInit`（07:C8D1）把 `EndTimer` 两字节都写 0xFF
                // （prg7_engine.asm:1992-1993）：oracle f30 起 $010A/$010B=FF/FF
                // （f1–f29 为 0/0 的 warm-up，不参与比较；在此处而非复位处写，
                // 保持复位后未就绪区语义与既有单测不变）。
                self.tourian.end_timer_low = END_TIMER_INACTIVE_HIGH;
                self.tourian.end_timer_high = END_TIMER_INACTIVE_HIGH;
                // 旧 `Timer3=44` 由全局 10 帧预分频 `TimerDelay` 驱动；相位取决于
                // 玩家就绪帧。FCEUX 实测就绪帧 f 的 `TimerDelay` 恒满足
                // `(f + 6) mod 10`（标准 START f362→8→440 tick 锁；100% TAS
                // START f9/f18→f30→6→438 tick 锁）。就绪本拍已过 `UpdateTimer`，
                // 锁从下一拍递减，故剩余 tick 数 = 432 + timer_delay。
                let ready_frame = self.tick_count + 1;
                let timer_delay = (ready_frame + INTRO_READY_PHASE_OFFSET) % INTRO_TIMER_PRESCALER;
                self.timer_delay = timer_delay as u8;
                self.intro_lock_remaining = INTRO_LOCK_BASE_TICKS + timer_delay;
                self.intro_lock_total = self.intro_lock_remaining;
                self.intro_lock_elapsed = 0;
                self.intro_timer_delay = timer_delay as u8;
                // 旧 `SamusInit` 写 SFXMultiInit |= 128：开场曲（MusicId::FadeIn）。
                self.submit_music(MusicId::FadeIn);
            }
            if self.player.is_some() && self.intro_lock_remaining > 0 {
                self.intro_lock_remaining -= 1;
                self.intro_lock_elapsed = self
                    .intro_lock_total
                    .saturating_sub(1)
                    .saturating_sub(self.intro_lock_remaining);
                if self.intro_lock_remaining == 0 {
                    // 旧 `SamusIntro 07:C9D7` Timer3==0：清 ItemRoomMusicStatus、StartMusic，
                    // 并 `jsr SelectSamusPalette`（07:C9DE）把开场淡入调色板切回按装备/导弹
                    // 模式选定的 Samus 调色板（07:CB73）。
                    self.power_ups.clear_item_room_music();
                    self.start_music(false);
                    if let Some(player) = self.player.as_ref() {
                        self.elevators.palette_request = selected_palette_pending(player);
                    }
                }
            } else if let Some(player) = self.player.as_mut() {
                game_engine_updated = true;
                self.intro_lock_elapsed = self.intro_lock_total;
                // ③ 玩家动作/物理，产生本 tick 的武器意图与玩家事件。
                // 门过渡滚屏与 `draw_scroll` 快照已在阶段①之前（旧 `GameEngine` 的
                // `ScrollDoor`）完成；此处不再重复。
                let was_entering = player.action == PlayerAction::EnteringDoor;
                let action_before = player.action;
                // 旧 `MoveSamusUp/Down` 内 `ScrollUp/Down → CheckUpdateNameTable →
                // SetupRoom 07:EA2B → DrawRoom 07:EAAA` 同步重绘目标页：竖滚新触发
                // 换房的同一迭代，后续横向移动就读取新房间瓦片。现代随后才在窗口
                // 完成拍 `finish_room_load`，故在竖滚边界预加载 Up/Down 邻房布局，
                // 让 `step_physics` 在 `pending_room` 新置位后立刻切换碰撞布局。
                let (scroll_up_layout, scroll_down_layout) = {
                    let state = player.scroll_state();
                    let scr_y = ((player.position.y & 255) as u8).wrapping_sub(state.viewport.scroll_y as u8);
                    vertical_scroll_preload_layouts(self.world.area.raw(), state, scr_y)
                };
                // 旧 `SamusCollisionWithSolidEntities 07:D976` 在 `UpdateSamus` 的逐像素
                // 移动前（`MoveSamusDown` 先碰撞后加一像素）测定 `SamusOnElevator`，
                // `UpdateElevator 07:D7B3` 随后读取该标志：站顶判定用玩家物理前坐标，
                // 故本 tick 落到顶面时下一 tick 才触发电梯。
                // 旧 `VertAccelerate 07:E37A`：脚下未对齐 8px 或 `ObjectCheckMoveDown`
                // 无碰撞（`check_move_down` 为真）时才调用 `SamusCollisionWithSolidEntities`
                // 判定电梯顶/冻结敌；站在实心瓦上跳过，`SamusOnElevator` 保持 0。
                let elevator_on_top_before_tick = self
                    .elevators
                    .player_is_on_top(player, player.scroll_state().viewport.scroll_y as u8)
                    && player.check_move_down_with_layouts(
                        &self.room.layout,
                        self.room.other_layout.as_ref(),
                        self.room.active_page(),
                        scroll_up_layout.as_ref(),
                        scroll_down_layout.as_ref(),
                    );
                // 旧 `SamusCollisionWithSolidEntities 07:D976` 电梯段：把电梯实体面传入
                // 玩家物理，站顶时挡住下移/不起落（落地后站梯顶不再下落滚屏）。
                let elevator_solid = self.elevators.solid();
                // 旧 `$2D FrameCount`：岩浆 `LavaAndMoveCheck 07:E269` 按它决定伤害/SFX 节奏，
                // 这里同步本 tick 的 FrameCount（与 `apply_invincibility_blink` 同源）。
                player.set_frame_count(self.enemy_frame_count);
                player.set_modern_input(self.modern_input);
                // 跳跃缓冲：缓冲窗口内按下过跳键且玩家当前可起跳时，为本 tick 的
                // 玩家输入合成一个跳跃按下沿（只影响玩家 tick，不改后续系统看到的 intent）。
                let mut player_intent = intent;
                if self.input_buffer.is_buffered(crate::modern_input::ModernButton::Jump) && can_buffer_jump(player) {
                    player_intent.held.jump = true;
                    player_intent.changed.jump = true;
                    player_intent.retrig.jump = true;
                }
                let player_tick = player.tick_with_other_layout_scroll_and_elevator(
                    &player_intent,
                    &self.room.layout,
                    self.room.other_layout.as_ref(),
                    self.room.active_page(),
                    scroll_up_layout.as_ref(),
                    scroll_down_layout.as_ref(),
                    elevator_solid,
                );
                if player.jump_requested() {
                    self.input_buffer.consume(crate::modern_input::ModernButton::Jump);
                }
                // 旧 `SetSamusData` 末尾 `CheckHealthStatus 07:CDFA`：受击 i-frames 的
                // 偶帧闪烁在此刻把 `Samus.animFrame` 置 `_id_FrameNone`（0xF7），
                // 本 tick 的 `ObjDrawFrame` 因而不写入 Samus 精灵。
                player.apply_invincibility_blink(self.enemy_frame_count);
                // 旧 `ObjDrawFrame 07:DE4A` 的 Samus 爆炸 place7 特例：可见爆炸帧
                // （`animFrame=53`）递增 `ObjectCounter`，到 25 切 `sa_Dead2`。
                player.apply_explode_draw();
                let mut player_events = player_tick.events;
                // ③ 处理本 tick 固定化的开火/炸弹放置请求（不重查 post-tick 状态）。
                if let Some(request) = player_tick.fire {
                    let missile_mode_before = player.missile_mode;
                    self.weapons.fire(request, player, &mut player_events);
                    if missile_mode_before && !player.missile_mode {
                        // 旧 `LaunchMissile`（07:D33E）：最后一发导弹 `dec MissileToggle`
                        // 后 `jmp SelectSamusPalette` 刷新 Samus 调色板。
                        self.elevators.palette_request = selected_palette_pending(player);
                    }
                }
                if let Some(request) = player_tick.place_bomb {
                    self.weapons.place_bomb(request, player, &mut player_events);
                }
                // 旧 `UpdateSamus` 内 `MoveSamusLeft/Right` → `ScrollLeft/Right` →
                // `CheckUpdateNameTable 07:E54A` → `SetupRoom 07:EA2B` 首拍即
                // `DeleteOffscreenRoomSprites 07:EC9B`：玩家走动触发滚屏越界的同一拍、
                // 相位③ 内清目标名表旧对象/洞槽（早于相位④-⑯）。未在此处清屏时，
                // 相位⑯ PipeBugHole 会在清屏前对旧洞槽多 spawn 一次（f5564 残留）。
                if !door_scroll_load_triggered && player.scroll_state().runtime.pending_room.is_some() {
                    let state = player.scroll_state();
                    let target_page = (state.runtime.display_page ^ state.viewport.direction.code()) & 1;
                    self.enemies.delete_offscreen_room_sprites(target_page);
                    // `SetupRoom 07:EA2B` → `DeleteOffscreenRoomSprites 07:EC9B` 同拍也清
                    // 目标名表的 TileBlast 槽（早于相位⑬ `UpdateAllTileBlasts`）。
                    self.tile_blasts.delete_offscreen_room_sprites(target_page);
                }
                // S6 Task5：把玩家动作/武器语义事件映射为 SFX 请求（不改变玩法分支）。
                for event in &player_events {
                    if matches!(event, PlayerEvent::Damaged { .. }) {
                        schedule_samus_hit = true;
                    } else {
                        frame_sfx.extend(player_event_sfx(*event, player.abilities));
                    }
                }
                if player.take_jump_sound() {
                    // 旧 SetSamusJump：仅 Running 状态（跑跳，status=1）先播 ScrewAttack；
                    // 站立跳 status=sa_Jump、UP+JUMP status=sa_PntJump 均跳过。
                    if action_before == PlayerAction::Running && player.abilities.has(AbilitySet::SCREW_ATTACK) {
                        frame_sfx.push(SfxId::ScrewAttack);
                    }
                    frame_sfx.push(SfxId::SamusJump);
                }
                if player.take_lava_sound() {
                    // 旧 `LavaAndMoveCheck 07:E28E`：`FrameCount & 3 == 0` 播 SFX_SamusJump。
                    frame_sfx.push(SfxId::SamusJump);
                }
                // 旧 SetSamusRoll：进入滚动动作的边沿。
                if action_before != PlayerAction::Rolling && player.action == PlayerAction::Rolling {
                    frame_sfx.push(SfxId::SamusBall);
                }
                // 旧 WalkSoundDelay 在 Player::tick_running_ground 按 SamusRun 帧序
                // （动画切换 early-return 跳过、停步帧先递减、转身 SetSamusRun 重载9）触发。
                if player.take_walk_sound() {
                    frame_sfx.push(SfxId::SamusWalk);
                }
                // 旧 SetSamusStand：SamusAccelX==0 时（落地/起身等路径）播 SamusWalk。
                if player.take_footstep() {
                    frame_sfx.push(SfxId::SamusWalk);
                }
                // 旧 CheckHealthBeep：BCD 能量低位 (<0x70 且高位 0/1) 即 <170，
                // 每 16 帧 Beep；死亡分支同样触发（无死亡排除）。
                if player.health.energy < 170 && self.tick_count & 15 == 0 {
                    frame_sfx.push(SfxId::Beep);
                }
                // ④ AreaRoutine：Tourian 区域每帧推进 Cannon/MotherBrain/EndTimer/Zebetite/Rinka；
                // 同时处理 MotherBrain 接触伤害与逃逸无敌/剧情死亡。
                if self.world.area.raw() & 15 == TOURIAN_AREA {
                    let sx = player.position.x as u8;
                    let sy = player.position.y as u8;
                    let page = player.name_table_page();
                    let mb_page = self.tourian.mother_brain_page;
                    let viewport = player.scroll_state().viewport;
                    let display_page = player.scroll_state().runtime.display_page;
                    let touch = self.tourian.mother_brain_touch_damage(sx, sy, page, mb_page);
                    if touch {
                        let touch_events = player.apply_damage(
                            MOTHER_BRAIN_CONTACT_DAMAGE,
                            DamageSource::EnemyBody {
                                same_column: false,
                                from_left: false,
                            },
                        );
                        for event in touch_events {
                            match event {
                                PlayerEvent::Damaged { .. } => schedule_samus_hit = true,
                                PlayerEvent::Died => frame_sfx.push(SfxId::SamusDie),
                                _ => {}
                            }
                            push_event(&mut events, map_player_event(event));
                        }
                    }
                    self.tourian.update_with_context(
                        &mut self.enemies,
                        &mut self.item_history,
                        TourianContext {
                            frame_count: self.tick_count,
                            scroll_x: viewport.scroll_x as u8,
                            scroll_y: viewport.scroll_y as u8,
                            scroll_direction: viewport.direction.code(),
                            display_page,
                            check_cannon_online: true,
                        },
                    );
                    frame_sfx.extend(self.tourian.take_pending_sfx());
                    if self.tourian.take_pending_silence() {
                        frame_silence = true;
                    }
                    if self.tourian.take_exit_door_spawn_request() {
                        let door_page = self.tourian.mother_brain_page;
                        let map_x = self.world.viewport.map_x;
                        let map_y = self.world.viewport.map_y;
                        let spawned = self
                            .doors
                            .spawn_dynamic_blue_door(&mut self.room, door_page, map_x, map_y);
                        if self.tourian.finish_exit_door_spawn(spawned) {
                            self.tourian.run_end_timer_tick_after_spawn(self.tick_count);
                        }
                    }
                    self.mother_brain_status = self.tourian.mother_brain_status;
                    self.end_timer_high_byte = self.tourian.end_timer_high;
                    player.set_story_invulnerable(self.tourian.escape_invulnerable());
                    if self.tourian.take_clear_enemies_request() {
                        for slot in self.enemies.enemies.iter_mut().take(6) {
                            slot.status = 0;
                        }
                        for slot in self.enemies.enemy_projectiles.iter_mut().take(6) {
                            slot.status = 0;
                        }
                    }
                    if self.tourian.take_death_complete() {
                        let death_events = player.force_explosion_death();
                        for event in death_events {
                            push_event(&mut events, map_player_event(event));
                        }
                    }
                }
                // ⑤ UpdateElevator：在玩家物理之后、敌人辅助池/门相位之前推进（旧相位 5）。
                let mut elevator_scroll = player.scroll_state().clone();
                self.elevators
                    .update_with_on_top(player, &mut elevator_scroll, &intent, elevator_on_top_before_tick);
                player.set_scroll_state(elevator_scroll);
                self.elevators.sync_world(&mut self.world);
                if self.elevators.ending_requested && !self.ending_elevator_marked {
                    // `$8F` 结局电梯成功：AtEnding++、TitleRoutine=$1D，进入 EndGame。
                    self.tourian.mark_ending_elevator();
                    self.flow.begin_ending();
                    self.ending_elevator_marked = true;
                    let ending = EndingState::new(self.just_in_bailey);
                    let ending_kind = ending.ending_kind;
                    self.ending = Some(ending);
                    self.pending_ending_switch = true;
                    self.prev_title_routine = self.flow.routine();
                    push_event(&mut events, GameEvent::EndingReached { ending_kind });
                }
                if let Some(area) = self.elevators.take_pending_area() {
                    pending_elevator_area = Some(area);
                }
                // ⑥ UpdateAllStatues：雕像升起与桥生成（S4 Task5）。
                let entry_status = self.doors.entry_status();
                let bridge_before = self.progress.bridge_spawned();
                self.statues
                    .update_all(&mut self.room, self.world.area.raw(), &mut self.progress, entry_status);
                frame_sfx.extend(self.statues.take_pending_sfx());
                if !bridge_before && self.progress.bridge_spawned() {
                    // 桥不立即铺实心：`UpdateAllStatues_Bridge 07:DADA` 只占槽 0..=7
                    // 写入 8 个 routine=3 的 TileBlast（delay=y*2、type=4），由本拍
                    // 相位⑬ `UpdateAllTileBlasts 07:FE1B` 起逐块复原写桥面。
                    self.tile_blasts.spawn_bridge(self.statues.hi(), self.world.area.raw());
                }
                // ⑦–⑩ 爆炸、Mellow、敌弹、Skree（Skree 碰撞在自己的更新相位内）。
                {
                    let scroll_state = player.scroll_state().clone();
                    let ctx = EnemyFrameContext {
                        area: self.world.area.raw(),
                        room: self.room.room,
                        player_x: player.position.x as u8,
                        player_y: player.position.y as u8,
                        player_name_table_page: player.name_table_page(),
                        frame_count: self.enemy_frame_count,
                        scroll_direction: scroll_state.viewport.direction,
                        scroll_x: scroll_state.viewport.scroll_x as u8,
                        scroll_y: scroll_state.viewport.scroll_y as u8,
                        name_table_control: scroll_state.runtime.display_page,
                        layout: &self.room.layout,
                        rng: &mut self.rng,
                        kraid_statue_status: statue_status_for_area(&self.progress, self.world.area.raw()),
                        kraid_ridley_present: self.kraid_ridley_present,
                        end_timer_high_byte: self.end_timer_high_byte,
                        active_layout_page: self.room.active_page(),
                        other_layout: self.room.other_layout.as_ref(),
                    };
                    if let Err(error) = enemies::explosions::update_enemy_explosions(&mut self.enemies, &ctx) {
                        panic!("阶段3爆炸槽相位失败: {error:?}");
                    }
                    if let Err(error) = enemies::mellow::update_mellows(&mut self.enemies, &ctx) {
                        panic!("阶段3 Mellow 相位失败: {error:?}");
                    }
                    frame_sfx.extend(self.enemies.take_pending_sfx());
                    if let Err(error) = enemies::projectile::update_enemy_projectiles(&mut self.enemies, &ctx) {
                        panic!("阶段3敌弹相位失败: {error:?}");
                    }
                    let skree_events = enemies::skree::update_skree_projectiles(
                        &mut self.enemies.skree_projectiles,
                        &mut self.enemies.drawn_skree_projectiles,
                        &ctx,
                        player,
                    );
                    for event in skree_events {
                        // 命中（含致死）在死亡帧仍进入 CheckHealthStatus 延迟队列；
                        // 致死在 SubtractHealth 本帧同时播放 SamusDie。
                        match event {
                            PlayerEvent::Damaged { .. } => schedule_samus_hit = true,
                            PlayerEvent::Died => frame_sfx.push(SfxId::SamusDie),
                            _ => {}
                        }
                        push_event(&mut events, map_player_event(event));
                    }
                }
                // ⑪ SamusEnterDoor：进门期间推进延迟/位移；否则检测通道瓦触发进门。
                if was_entering {
                    door_completed = self.doors.samus_door_handler(player);
                } else {
                    let mut scroll = player.scroll_state().clone();
                    if self.doors.samus_enter_door(player, &mut scroll) {
                        player.set_scroll_state(scroll);
                        self.enemies
                            .initialize_pickup_quota_on_door_entry(self.rng.random_number_1);
                    }
                }
                // ⑫ UpdateAllDoors：门槽状态机（七态）。
                let screen_x = (player.position.x & 255) as u8;
                let player_page = player.name_table_page();
                let frame_count = self.tick_count;
                self.doors
                    .update_all(&mut self.room, screen_x, player_page, frame_count);
                frame_sfx.extend(self.doors.take_pending_sfx());
                for item in self.doors.take_opened_history() {
                    self.item_history.push(item);
                }
                // ⑬ TileBlasts：先按 NES `IsBlastTile` 记录顺序占空槽（弹体相位②已记
                // claim），再推进 13 槽状态机（`UpdateAllTileBlasts 07:FE1B`）。动画帧
                // 经 `DrawTileBlast` 语义写对应页的房间格；命中 Samus 时伤害 0x50。
                for claim in std::mem::take(&mut self.weapons.tile_blast_claims) {
                    self.tile_blasts.claim(claim);
                }
                let scroll_direction = player.scroll_state().viewport.direction;
                let name_table_control = player.scroll_state().runtime.display_page;
                let mut tile_blast_events = Vec::new();
                self.tile_blasts.update_all(
                    &mut self.room,
                    player,
                    self.enemy_frame_count,
                    scroll_direction,
                    name_table_control,
                    &mut tile_blast_events,
                );
                for event in tile_blast_events {
                    match event {
                        PlayerEvent::Damaged { .. } => schedule_samus_hit = true,
                        PlayerEvent::Died => frame_sfx.push(SfxId::SamusDie),
                        _ => {}
                    }
                    push_event(&mut events, map_player_event(event));
                }
                // ⑭ CollisionDetection（Mellow/门/敌槽/敌弹/炸弹统一结算）。
                {
                    let scroll_state = player.scroll_state().clone();
                    let ctx = EnemyFrameContext {
                        area: self.world.area.raw(),
                        room: self.room.room,
                        player_x: player.position.x as u8,
                        player_y: player.position.y as u8,
                        player_name_table_page: player.name_table_page(),
                        frame_count: self.enemy_frame_count,
                        scroll_direction: scroll_state.viewport.direction,
                        scroll_x: scroll_state.viewport.scroll_x as u8,
                        scroll_y: scroll_state.viewport.scroll_y as u8,
                        name_table_control: scroll_state.runtime.display_page,
                        layout: &self.room.layout,
                        rng: &mut self.rng,
                        kraid_statue_status: statue_status_for_area(&self.progress, self.world.area.raw()),
                        kraid_ridley_present: self.kraid_ridley_present,
                        end_timer_high_byte: self.end_timer_high_byte,
                        active_layout_page: self.room.active_page(),
                        other_layout: self.room.other_layout.as_ref(),
                    };
                    let mut collision_events = Vec::new();
                    if let Err(error) = collision::resolve_collisions(
                        &ctx,
                        &mut self.enemies,
                        &mut self.weapons,
                        &self.doors,
                        player,
                        &mut collision_events,
                    ) {
                        panic!("阶段3碰撞相位失败: {error:?}");
                    }
                    for event in collision_events {
                        match event {
                            GameEvent::PlayerDamaged { .. } => schedule_samus_hit = true,
                            GameEvent::PlayerDied => frame_sfx.push(SfxId::SamusDie),
                            _ => {}
                        }
                        push_event(&mut events, event);
                    }
                }
                // ⑮ HUD 语义同步（碰撞结算后）。
                self.world.hud.health = player.health.energy;
                self.world.hud.missiles = player.missiles;
                self.world.hud.max_missiles = player.max_missiles;
                // ⑯ PipeBugHole 重生器。
                {
                    let scroll_state = player.scroll_state().clone();
                    let mut ctx = EnemyFrameContext {
                        area: self.world.area.raw(),
                        room: self.room.room,
                        player_x: player.position.x as u8,
                        player_y: player.position.y as u8,
                        player_name_table_page: player.name_table_page(),
                        frame_count: self.enemy_frame_count,
                        scroll_direction: scroll_state.viewport.direction,
                        scroll_x: scroll_state.viewport.scroll_x as u8,
                        scroll_y: scroll_state.viewport.scroll_y as u8,
                        name_table_control: scroll_state.runtime.display_page,
                        layout: &self.room.layout,
                        rng: &mut self.rng,
                        kraid_statue_status: statue_status_for_area(&self.progress, self.world.area.raw()),
                        kraid_ridley_present: self.kraid_ridley_present,
                        end_timer_high_byte: self.end_timer_high_byte,
                        active_layout_page: self.room.active_page(),
                        other_layout: self.room.other_layout.as_ref(),
                    };
                    let player_radius_y = player.collision_half_height();
                    if let Err(error) =
                        enemies::pipe_bug_holes::update_pipe_bug_holes(&mut self.enemies, &mut ctx, player_radius_y)
                    {
                        panic!("阶段3 PipeBugHole 相位失败: {error:?}");
                    }
                }
                // ⑰ CheckMissileToggle：帧尾 SELECT 模式切换（下一 tick 生效）。
                // 旧 07:DB17：翻转 `MissileToggle` 后 `jmp SelectSamusPalette`。
                let missile_mode_before_toggle = player.missile_mode;
                self.weapons.check_missile_toggle(&intent, player);
                if player.missile_mode != missile_mode_before_toggle {
                    self.elevators.palette_request = selected_palette_pending(player);
                }
                // 事件映射并按固定顺序插入。
                for event in player_events {
                    push_event(&mut events, map_player_event(event));
                }
                // ⑱ PowerUps：可见/触碰判定与拾取授予（旧 UpdateAllPowerUps 顺序）。
                {
                    // 旧 `UpdateAllPowerUps`：先把槽里的道具写进 OAM（先画），再判接触并
                    // 清槽（后判），且当拍 `FrameCount` 尚未在迭代末尾 inc。这里记录绘制拍
                    // 快照，冻结期（WaitTimer/暂停/载房窗）不重写，OAM 阴影语义得以保持。
                    // 快照只含当拍真正写入 OAM 的道具：类型存在且所在块可通行（旧
                    // `GetObjRoomRAMPtr` 读到属性 < $A0 时直接跳过不画）；投影层不得用
                    // 之后的房间布局重新裁剪这份 OAM 阴影。
                    let mut drawn = [PowerUpSlot::empty(); 2];
                    for (index, slot) in self.power_ups.slots().iter().enumerate() {
                        if slot.kind.is_none() {
                            continue;
                        }
                        let Some(layout) = self.room.layout_for_page(slot.name_table) else {
                            continue;
                        };
                        let column = u16::from(slot.x >> 3);
                        let row = u16::from((slot.y & 248) >> 3);
                        if layout.is_passable(column, row) {
                            drawn[index] = *slot;
                        }
                    }
                    self.drawn_items = drawn;
                    self.drawn_frame_count = self.enemy_frame_count;
                    let scroll_state = player.scroll_state().clone();
                    let picked = self.power_ups.update(
                        &self.room,
                        scroll_state.viewport,
                        scroll_state.runtime.display_page,
                        player,
                        &mut self.item_history,
                    );
                    // 旧静态 PowerUp 拾取不播 Energy/MissilePickup（那是敌人掉落
                    // `UpdateEnemy_Pickup` 的音效）；拾取成功请求 PowerUp BGM。
                    power_up_picked = !picked.is_empty();
                    if power_up_picked {
                        // 旧 `UpdateAllPowerUps 07:DBE3` 拾取成功：`jmp SelectSamusPalette`。
                        self.elevators.palette_request = selected_palette_pending(player);
                    }
                    // PowerUpDelayFlag/MiniBossKillDelayFlag 在 GameEngine 尾部消费并进入
                    // WaitTimer（Task3）；这里不即时清除。
                    if self.item_history.len() > frame_item_history_before {
                        push_event(
                            &mut events,
                            GameEvent::ItemCollected {
                                total: self.item_history.len() as u32,
                            },
                        );
                    }
                }
                // ⑲ TourianItems 属 S5：保留空操作边界。
                // 玩家物理内的滚屏结果本 tick 尾部回写世界并处理邻房/显示页切换。
                scroll_after_tick = Some(player.scroll_state().clone());
            }
        }
        if door_completed {
            self.finish_door_music();
        }
        if power_up_picked {
            self.submit_music(MusicId::PowerUp);
        }
        // 敌杀事件按帧边界状态转换（旧契约 `detect_enemy_killed`：非 Explode→Explode）。
        if enemy_phases_active {
            for index in 0..enemies::ENEMY_SLOT_COUNT {
                let slot = &self.enemies.enemies[index];
                if enemy_status_before[index] != 3 && slot.status == 3 {
                    push_event(
                        &mut events,
                        GameEvent::EnemyKilled {
                            enemy_type: slot.enemy_type,
                        },
                    );
                }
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
            self.apply_scroll_after_tick(scroll, door_scroll_split_pending);
        }
        if game_engine_updated && self.mode == Mode::Game {
            self.game_engine_tail();
            update_samus_age(&mut self.samus_age, self.tick_count as u8, true);
        }

        // ④ 玩法音效请求在音效引擎 tick 前提交。
        // 旧 CheckHealthStatus 在受击后帧检测，NMI 的 SoundEngine 再于其后消费；
        // 契约观测到的 SamusHit 相对受伤帧晚 2 帧，因此把所有伤害路径统一延迟两帧。
        if schedule_samus_hit {
            self.pending_samus_hits.push(self.tick_count.wrapping_add(2));
        }
        let now = self.tick_count;
        let mut due_samus_hits = 0usize;
        self.pending_samus_hits.retain(|&tick| {
            if tick <= now {
                due_samus_hits += 1;
                false
            } else {
                true
            }
        });
        for _ in 0..due_samus_hits {
            frame_sfx.push(SfxId::SamusHit);
        }
        for id in frame_sfx {
            self.submit_sfx(id);
        }
        if frame_silence {
            self.submit_sound(SoundRequest::Silence(true));
        }
        // ④ 记录本 tick 按住集合供下一 tick 检测按下沿，并累计 tick。
        self.prev_held = held;
        self.tick_count += 1;
        events
    }

    /// EndGame 每帧：只推进结局状态机；段 6 START 请求 Restart。
    fn tick_ending(&mut self, intent: &InputIntent, _events: &mut Vec<GameEvent>) {
        let (action, calculate_password) = {
            let Some(ending) = self.ending.as_mut() else {
                return;
            };
            let action = ending.advance(self.tick_count as u8, intent.held.start, &self.samus_age);
            self.just_in_bailey = ending.just_in_bailey;
            (action, ending.take_calculate_password_request())
        };
        if calculate_password {
            let data = self.progress_password_data();
            let seed = self.next_password_seed();
            let chars = PasswordCodec::encode_with_seed(&data, seed);
            if let Some(ending) = self.ending.as_mut() {
                ending.password_chars = Some(chars);
            }
        }
        if action == EndingAction::Restart {
            self.restart_after_ending();
        }
    }

    /// Restart（段 6 START）：按旧 `InitializeGame` 清密码/历史/年龄/区域/罐/导弹，
    /// 仅保留装备 gear 与 JustInBailey，然后经进入过渡路径回到 Game。
    fn restart_after_ending(&mut self) {
        let gear = self
            .player
            .as_ref()
            .map(|player| player.gear_from_abilities())
            .unwrap_or(0);
        let just_in_bailey = self.just_in_bailey;
        let mut data = PasswordData {
            gear,
            just_in_bailey,
            ..PasswordData::default()
        };
        // 旧 `Restart` 在清空 UniqueItemHistory 后按 SamusGear 回填 5 个
        // 密码位，再由 InitializeGame→LoadPasswordData 展开回历史：
        // MaruMari(item0←MorphBall)、Bombs(item6)、Varia(item11)、
        // HighJump(item24)、ScrewAttack(item26)。最后一项的检查在旧
        // asm 中仍是 MaruMari 位（原版 bug，Stage A 保真保留）。
        if gear & (1 << 4) != 0 {
            data.unique_item_bits[0] |= 1 << 0;
            data.unique_item_bits[3] |= 1 << 2;
        }
        if gear & (1 << 0) != 0 {
            data.unique_item_bits[0] |= 1 << 6;
        }
        if gear & (1 << 5) != 0 {
            data.unique_item_bits[1] |= 1 << 3;
        }
        if gear & (1 << 1) != 0 {
            data.unique_item_bits[3] |= 1 << 0;
        }
        let restore = crate::password::restore_from_password(&data);
        self.reset_new_game_world();
        self.apply_password_world_restore(&restore);
        self.just_in_bailey = just_in_bailey;
        self.restored_player = Some(restore);
        self.ending = None;
        self.ending_elevator_marked = false;
        self.flow.clear_password_state();
        // Restart 段 6 调 InitializeGame/设 BankSwitchPending：下一 tick 才切回 Game
        // （与结局入口延迟对称），复用 pending_mode_switch 的过渡与事件顺序。
        self.pending_mode_switch = true;
    }

    /// 契约 `password_submitted` 的标题服务态边沿：离开 `$19`(25) 到 `$18`(24) 记拒绝；
    /// 离开 `$19` 且当前已切到 Game（GameMode=0）记接受；其它路径不产生事件。
    fn record_password_submission(&mut self, events: &mut Vec<GameEvent>) {
        let routine = self.flow.routine();
        if self.prev_title_routine == 25 && routine != 25 {
            if routine == 24 {
                push_event(events, GameEvent::PasswordSubmitted { accepted: false });
            } else if self.mode == Mode::Game {
                push_event(events, GameEvent::PasswordSubmitted { accepted: true });
            }
        }
        self.prev_title_routine = routine;
    }

    /// 冻结帧尾部：只推进输入历史 / 总 tick 数（FrameCount），不推进世界；
    /// RNG 与 FrameCount 的“主循环迭代完成”递增统一放在 [`Sim::tick`] 外壳。
    fn finish_frozen_tick(&mut self, held: Buttons) {
        self.prev_held = held;
        self.tick_count += 1;
    }

    /// GameEngine 尾相位：消费 PowerUpDelay/MiniBossKillDelay 旗与死亡链。
    fn game_engine_tail(&mut self) {
        let power_up_delay = self.power_ups.consume_power_up_delay();
        let mini_boss_delay = self.enemies.mini_boss_kill_delay;
        if mini_boss_delay != 0 {
            self.enemies.mini_boss_kill_delay = 0;
            // 旧 MiniBoss 击杀路径（$DD75）播放 PowerUp 音乐。
            self.submit_music(MusicId::PowerUp);
        }
        let death_complete = self.player.as_ref().is_some_and(|player| player.game_over_requested());
        if death_complete {
            // 旧死亡链 Dead2/anim0 写 SilenceMusic。
            self.submit_sound(SoundRequest::Silence(true));
            if self.mother_brain_status == 10 {
                self.wait_timer = None;
                self.pending_prepare_game_over = true;
            } else {
                // Timer3=$04（4 × 10 帧）等待后 PrepareGameOver。
                self.wait_timer = Some(WaitTimerState::new(4, MainStage::PrepareGameOver));
            }
            return;
        }
        if (power_up_delay || mini_boss_delay != 0) && self.wait_timer.is_none() {
            // Timer3=$18（24 × 10 = 240 帧）后回 GameEngine。
            self.wait_timer = Some(WaitTimerState::new(24, MainStage::GameEngine));
        }
    }

    /// 相位 ①：推进六个敌人槽（含 React 与 AI）。
    fn update_enemy_phase(&mut self) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        self.enemies.boss_defeated = [
            self.progress.is_defeated(StatueKind::Kraid),
            self.progress.is_defeated(StatueKind::Ridley),
        ];
        let scroll_state = player.scroll_state().clone();
        let mut ctx = EnemyFrameContext {
            area: self.world.area.raw(),
            room: self.room.room,
            player_x: player.position.x as u8,
            player_y: player.position.y as u8,
            player_name_table_page: player.name_table_page(),
            frame_count: self.enemy_frame_count,
            scroll_direction: scroll_state.viewport.direction,
            scroll_x: scroll_state.viewport.scroll_x as u8,
            scroll_y: scroll_state.viewport.scroll_y as u8,
            name_table_control: scroll_state.runtime.display_page,
            layout: &self.room.layout,
            rng: &mut self.rng,
            kraid_statue_status: statue_status_for_area(&self.progress, self.world.area.raw()),
            kraid_ridley_present: self.kraid_ridley_present,
            end_timer_high_byte: self.end_timer_high_byte,
            active_layout_page: self.room.active_page(),
            other_layout: self.room.other_layout.as_ref(),
        };
        if let Err(error) = self.enemies.update_frame(&mut ctx, player) {
            panic!("阶段3敌人相位失败: {error:?}");
        }
        self.kraid_ridley_present = ctx.kraid_ridley_present;
        for kind in self.enemies.take_pending_boss_defeats() {
            self.progress.record_boss_defeated(kind);
        }
    }

    fn switch_area(&mut self, area: crate::AreaId) {
        // `ElevatorD8BF 07:D8BF`（`refs/m1disasm/SRC/prg7_engine.asm:4980`）/
        // `SwitchBank 07:CA23` / `InitBank3 07:C590`（`:1449-1473`）：只换区域指针
        // （`CopyAreaPointers 07:C8B0`）、清敌人槽（`DestroyEnemies 07:C8BB`，清
        // `$97-$DE` 含 MotherBrainStatus `$98`、`EnsExtra` 256B 与 Metroid latch，
        // 保留 En 本体与 pickup 数量）、切换区乐（`StartMusic`）；`InitBank3` 还执行
        // GameMode=0 / ScreenNmiOff / InitTourianGFX / NMIOn 并把 14 字节 `MetroidData`
        // 写入 `$77F0-$77FD`（Metroid 速度/加速度/上限/latch，Rust 侧
        // `enemies/metroid.rs` 以常量固定、latch 由 `clear_for_room` 清）。
        // 不调 `AreaInit 07:C801` / `MoreInit 07:C81D`，不载房、不改滚动、地图位置、
        // 房间号与门状态——后续真实滚屏的 `GetRoomNum`/`SetupRoom` 才按新区域房间指针表载房。
        // `reload_tourian_for_room()` 不是 `ElevatorD8BF` 的直接动作：它是为对齐
        // `DestroyEnemies` 清 `$97-$DE/EnsExtra` 的补足；当前电梯房不含 Tourian 特项，
        // 若未来 Tourian 特殊房带电梯，应改为纯清（不按 item_history 重建）。
        self.world.area = area;
        self.enemies.clear_for_room();
        self.reload_tourian_for_room();
        let upward = self.elevators.elevator.as_ref().is_some_and(|e| e.is_upward());
        self.start_music(upward);
    }

    /// 进房 `ScanForItems 07:ED98` 中立即写入敌人池的特项（handler 1 Squeept /
    /// handler 3 Mellow），按特项表顺序执行。
    fn spawn_enemy_specials(&mut self, spawns: &[RoomSpecialSpawn], name_table_page: u8) {
        if spawns.is_empty() {
            return;
        }
        let (player_x, player_y, player_page, scroll_state) = if let Some(player) = self.player.as_ref() {
            (
                player.position.x as u8,
                player.position.y as u8,
                player.name_table_page(),
                player.scroll_state().clone(),
            )
        } else {
            (
                128,
                176,
                0,
                ScrollState::from_parts_in_area(self.world.area, self.world.viewport, self.world.scroll.clone()),
            )
        };
        let area = self.world.area.raw();
        let frame_count = self.enemy_frame_count;
        let kraid_statue_status = statue_status_for_area(&self.progress, area);
        let mut kraid_ridley_present = self.kraid_ridley_present;
        for spawn in spawns {
            match *spawn {
                RoomSpecialSpawn::Mellows => {
                    enemies::mellow::spawn_mellows(&mut self.enemies, area, frame_count, &self.rng, name_table_page);
                }
                RoomSpecialSpawn::MapEnemy {
                    slot,
                    enemy_type,
                    position,
                } => {
                    let mut ctx = EnemyFrameContext {
                        area,
                        room: self.room.room,
                        player_x,
                        player_y,
                        player_name_table_page: player_page,
                        frame_count,
                        scroll_direction: scroll_state.viewport.direction,
                        scroll_x: scroll_state.viewport.scroll_x as u8,
                        scroll_y: scroll_state.viewport.scroll_y as u8,
                        name_table_control: scroll_state.runtime.display_page,
                        layout: &self.room.layout,
                        rng: &mut self.rng,
                        kraid_statue_status,
                        kraid_ridley_present,
                        end_timer_high_byte: self.end_timer_high_byte,
                        active_layout_page: self.room.active_page(),
                        other_layout: self.room.other_layout.as_ref(),
                    };
                    if let Err(error) = self.enemies.spawn_map_enemy(slot, enemy_type, position, &mut ctx) {
                        panic!("阶段3房间特项敌人装载失败: {error:?}");
                    }
                    kraid_ridley_present = ctx.kraid_ridley_present;
                }
            }
        }
        self.kraid_ridley_present = kraid_ridley_present;
    }

    /// 装载给定房间的敌人/管道虫记录；换区（DestroyEnemies）清槽，滚屏换房保留旧槽。
    fn load_records_into_pool(
        &mut self,
        records: &[RoomEnemyRecord],
        pipes: &[RoomPipeBugHoleRecord],
        clear_existing: bool,
    ) {
        let (player_x, player_y, player_page, scroll_state) = if let Some(player) = self.player.as_ref() {
            (
                player.position.x as u8,
                player.position.y as u8,
                player.name_table_page(),
                player.scroll_state().clone(),
            )
        } else {
            (
                128,
                176,
                0,
                ScrollState::from_parts_in_area(self.world.area, self.world.viewport, self.world.scroll.clone()),
            )
        };
        let mut ctx = EnemyFrameContext {
            area: self.world.area.raw(),
            room: self.room.room,
            player_x,
            player_y,
            player_name_table_page: player_page,
            frame_count: self.enemy_frame_count,
            scroll_direction: scroll_state.viewport.direction,
            scroll_x: scroll_state.viewport.scroll_x as u8,
            scroll_y: scroll_state.viewport.scroll_y as u8,
            name_table_control: scroll_state.runtime.display_page,
            layout: &self.room.layout,
            rng: &mut self.rng,
            kraid_statue_status: statue_status_for_area(&self.progress, self.world.area.raw()),
            kraid_ridley_present: self.kraid_ridley_present,
            end_timer_high_byte: self.end_timer_high_byte,
            active_layout_page: self.room.active_page(),
            other_layout: self.room.other_layout.as_ref(),
        };
        let result = if clear_existing {
            self.enemies.load_room_records(records, pipes, &mut ctx)
        } else {
            self.enemies
                .load_room_records_preserving_existing(records, pipes, &mut ctx)
        };
        if let Err(error) = result {
            panic!("阶段3房间敌人装载失败: {error:?}");
        }
        self.kraid_ridley_present = ctx.kraid_ridley_present;
    }

    /// 门过渡滚屏触发载房：NES `GameEngine 07:C92B` 的 `ScrollDoor`×2 在 `UpdateWorld` 前，
    /// `CheckUpdateNameTable 07:E54A → SetupRoom 07:EA2B → DrawRoom 07:EAAA`
    /// 的房间敌人装填（`LoadEnemy 07:EB06`）先于同迭代 `UpdateAllEnemies 07:F345`。
    /// 在触发拍相位①前完成装填，同时把窗口拍数/第二次 ScrollDoor 拆分语义保持不变。
    fn load_room_at_door_scroll_trigger(&mut self, split_scroll_pending: bool) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let scroll = player.scroll_state().clone();
        self.world.viewport = scroll.viewport;
        self.world.scroll = scroll.runtime.clone();
        let Some(room) = self.world.scroll.pending_room.take() else {
            return;
        };
        let pre_freeze = MODERN_ROOM_LOAD_PRE_FREEZE_TICKS;
        self.room_load_window = Some(RoomLoadWindow {
            remaining_ticks: pre_freeze.saturating_add(2),
            target_room: room,
            door_scroll_split: split_scroll_pending,
            split_step: 0,
            split_pre_freeze: pre_freeze,
            room_loaded_early: true,
        });
        // 玩家缓存里的 pending 房间已被本拍消费，清掉以免 tick 末尾再次建窗。
        if let Some(player) = self.player.as_mut() {
            let mut state = player.scroll_state().clone();
            state.runtime.pending_room = None;
            player.set_scroll_state(state);
        }
        self.finish_room_load(room);
    }

    /// 旧 `GameEngine 07:C92B` 的 `jsr ScrollDoor` ×2（在 `UpdateWorld 07:CB29` 之前）：
    /// 把世界滚动同步到玩家、计算门挡/门过渡滚屏（2px/帧、pending 门只滚一次），
    /// 并刷新本 tick 的 `draw_scroll` 快照。返回是否触发门滚屏载入
    /// （`door_scroll_load_triggered`）。
    fn apply_scroll_door_before_world(&mut self) -> (bool, bool) {
        let Some(player) = self.player.as_mut() else {
            return (false, false);
        };
        player.set_scroll_state(ScrollState::from_parts_in_area(
            self.world.area,
            self.world.viewport,
            self.world.scroll.clone(),
        ));
        // 门挡字（`$6C/$6D`）是装载/门出生路径维护的状态量（`LoadDoor 07:EB8C` 置位、
        // `DeleteOffscreenRoomSprites 07:EC9B` 掩码/清页），不在每拍按活动页门重算——
        // 旧实现「本房间有侧门就整面挡死」与 NES 按名表页判定不符（room 43 左门
        // 阻挡的是门所在名表页，不挡另一页的行走滚屏）。
        let screen_x = (player.position.x & 255) as u8;
        let mut scroll = player.scroll_state().clone();
        // `GameEngine 07:C92B` 每迭代无条件调两次 `ScrollDoor`：第一次可能只把竖向门滚屏
        // 切换到横向（`entry_status 3→1`），第二次才在 `ScrollX==0` 时触发邻房载入。
        // 返回 `(room_load_triggered, split_scroll_pending)`：
        // - 第一次调用触发 pending：本拍只滚一次，第二次 ScrollDoor 挂到载房完成拍执行
        //   （`window.door_scroll_split`，对齐 NES 让出拍后补那一次调用，f1570 场景）；
        // - 第二次调用才触发 pending：两次调用均已在本拍执行，不再挂起；
        // - 两处都要触发提前清屏+相位①前房间装填（f8831 场景）。
        let was_pending = scroll.runtime.pending_room.is_some();
        self.doors.scroll_door(&mut scroll, screen_x);
        let first_triggered = !was_pending && scroll.runtime.pending_room.is_some();
        let mut triggered = first_triggered;
        let mut split_pending = first_triggered;
        if !triggered && scroll.runtime.pending_room.is_none() {
            self.doors.scroll_door(&mut scroll, screen_x);
            let second_triggered = scroll.runtime.pending_room.is_some();
            triggered = second_triggered;
            split_pending = false;
        }
        self.draw_scroll = DrawScroll {
            scroll_x: scroll.viewport.scroll_x as u8,
            scroll_y: scroll.viewport.scroll_y as u8,
            display_page: scroll.runtime.display_page,
        };
        player.set_scroll_state(scroll);
        (triggered, split_pending)
    }

    /// 回写玩家物理内的滚屏结果：视口/运行态、邻房载房窗请求、玩家显示页切换。
    fn apply_scroll_after_tick(&mut self, scroll: ScrollState, door_scroll_load_triggered: bool) {
        self.world.viewport = scroll.viewport;
        self.world.scroll = scroll.runtime;
        if let Some(room) = self.world.scroll.pending_room.take() {
            let pre_freeze = MODERN_ROOM_LOAD_PRE_FREEZE_TICKS;
            self.room_load_window = Some(RoomLoadWindow {
                // 窗口内剩余拍数（完成拍 + 末冻拍 + 预冻结拍）；供测试/观测判断窗是否已 settle。
                remaining_ticks: pre_freeze.saturating_add(2),
                target_room: room,
                door_scroll_split: door_scroll_load_triggered,
                split_step: 0,
                split_pre_freeze: pre_freeze,
                room_loaded_early: false,
            });
            if let Some(player) = self.player.as_mut() {
                player.set_load_consumed_frame(true);
            }
            // 新邻房在冻结窗末加载；本 tick 不切换房间页。
            return;
        }
        if let Some(player) = self.player.as_ref() {
            // 玩家所在显示页 = 横坐标 256 边界奇偶（旧 x 8 位回绕翻页 / 绝对 x 高位的
            // 页语义投影）异或竖滚 y 回绕累计奇偶（旧 `ToggleSamusHi`）。
            let page = player.name_table_page();
            if self.room.activate_page(page) {
                self.doors.activate_page(self.room.active_page());
                self.reload_elevator_if_idle();
                self.reload_tourian_for_room();
            }
        }
    }

    /// 载房窗完成：加载邻房内容、兑现挂起的水平像素并同步显示页/门/电梯。
    /// 载房完成拍同迭代补走 NES `UpdateWorld` 的 ⑯ PipeBugHole 相位。
    ///
    /// 旧迭代在让出的房间装填后仍在同一迭代里走完世界逻辑（含 `UpdateAllPipeBugHoles`）；
    /// 窗口机器把完成拍之后的那一拍当作末冻拍让出，若此拍不补，洞口槽的「清槽→重生」
    /// 会比参照世界早 2 拍落定，与整体滞后 1 拍的世界错开 1 拍，使敌人
    /// `half_rate_skip`（`(slotIndex ^ FrameCount) & 1`）相位反转、Resting delay 提前
    /// 递减。仅补该相位，不改窗口长度与末冻拍语义。
    fn update_pipe_bug_holes_after_load(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let scroll_state = player.scroll_state().clone();
        let player_x = player.position.x as u8;
        let player_y = player.position.y as u8;
        let player_name_table_page = player.name_table_page();
        let player_radius_y = player.collision_half_height();
        let mut ctx = EnemyFrameContext {
            area: self.world.area.raw(),
            room: self.room.room,
            player_x,
            player_y,
            player_name_table_page,
            frame_count: self.enemy_frame_count,
            scroll_direction: scroll_state.viewport.direction,
            scroll_x: scroll_state.viewport.scroll_x as u8,
            scroll_y: scroll_state.viewport.scroll_y as u8,
            name_table_control: scroll_state.runtime.display_page,
            layout: &self.room.layout,
            rng: &mut self.rng,
            kraid_statue_status: statue_status_for_area(&self.progress, self.world.area.raw()),
            kraid_ridley_present: self.kraid_ridley_present,
            end_timer_high_byte: self.end_timer_high_byte,
            active_layout_page: self.room.active_page(),
            other_layout: self.room.other_layout.as_ref(),
        };
        if let Err(error) = enemies::pipe_bug_holes::update_pipe_bug_holes(&mut self.enemies, &mut ctx, player_radius_y)
        {
            panic!("阶段3 PipeBugHole 相位失败: {error:?}");
        }
    }

    /// 旧 `LoadDoor 07:EB8C`：门出生时把门侧位 OR 进门所在名表页的「另一页」门挡字
    /// （`ScrollBlockOnNameTable3[1^NT] |= DoorScrollBlocks[side]`，右=2/左=1）。
    fn add_door_scroll_blocks(&mut self, door_page: u8, doors: &[RoomDoor]) {
        let index = usize::from((door_page & 1) ^ 1);
        self.world.scroll.scroll_blocks[index] |= door_scroll_block_bits(doors);
    }

    /// 旧 `DeleteOffscreenRoomSprites 07:EC9B` ①⑤：房间装载前按 `ScrollDir` 掩码两页
    /// 门挡字（`UpdateDoorData 07:ED51`：`blocks[y] &= (ScrollDir - 1) ^ 3`）并清目标名表
    /// 页的门挡（`EraseScrollBlockOnNameTableAtScrollDir 07:ED5B`：`blocks[nt ^ 1] = 0`）。
    fn mask_and_erase_scroll_blocks_for_room_load(&mut self, target_page: u8, direction: crate::ScrollDirection) {
        let mask = (direction.code().wrapping_sub(1)) ^ 3;
        self.world.scroll.scroll_blocks[0] &= mask;
        self.world.scroll.scroll_blocks[1] &= mask;
        self.world.scroll.scroll_blocks[usize::from((target_page & 1) ^ 1)] = 0;
    }

    /// 把世界滚屏运行态里的门挡字同步给玩家缓存（`apply_scroll_door_before_world` 每拍
    /// 以世界为准回写，但装载拍同拍后续会读玩家缓存，需即时同步）。
    fn sync_scroll_blocks_to_player(&mut self) {
        let blocks = self.world.scroll.scroll_blocks;
        if let Some(player) = self.player.as_mut() {
            let mut state = player.scroll_state().clone();
            state.runtime.scroll_blocks = blocks;
            player.set_scroll_state(state);
        }
    }

    /// 初始化/电梯换区/存档恢复等直接建 `DoorSystem` 的入口：`MoreInit 07:C81D` 双清后
    /// 按新房间门重新置位（旧 `InitializeGame`/`MoreInit` + `LoadDoor`）。
    fn reset_scroll_blocks_for_doors(&mut self, door_page: u8, doors: &[RoomDoor]) {
        self.world.scroll.scroll_blocks = [0; 2];
        self.add_door_scroll_blocks(door_page, doors);
        self.sync_scroll_blocks_to_player();
    }

    fn finish_room_load(&mut self, room: u8) {
        let area = self.world.area;
        let viewport = self.world.viewport;
        assert!(
            self.room
                .load_neighbor_in_area(area.raw(), room, viewport.map_x, viewport.map_y, viewport.direction,),
            "阶段3房间切换失败: area={area:?} room={room} 房间数据不可用"
        );
        self.world.room = Some(crate::RoomKey::new(area, room));
        // 换房复位现代瞬态姿态（下蹲不跨房）。
        if let Some(player) = self.player.as_mut() {
            player.reset_modern_state();
        }
        self.update_item_room_music_for_room(room);
        let other_statues = self.room.other_statues.clone();
        self.statues.load(
            &other_statues,
            &mut self.progress,
            self.world.scroll.display_page,
            viewport.direction,
        );
        let name_table = (self.world.scroll.display_page ^ viewport.direction.code()) & 1;
        // NES `SetupRoom 07:EA2B` 顺序：`DeleteOffscreenRoomSprites 07:EC9B` →
        // `ScanForItems 07:ED98`（特项 handler 1/3 生成敌人池）→ 房间对象段
        // `EnemyLoop`。删除必须早于特项生成，否则会清掉刚生成的 mellow/Squeept；
        // 该删除原先藏在 `load_room_records_preserving_existing` 内，现已移到这里。
        let enemy_target_page = self.player.as_ref().map_or(name_table, |player| {
            let state = player.scroll_state();
            (state.runtime.display_page ^ state.viewport.direction.code()) & 1
        });
        self.enemies.delete_offscreen_room_sprites(enemy_target_page);
        // `DeleteOffscreenRoomSprites 07:EC9B` 的 TileBlast 分支：即将被 SetupRoom
        // 重绘页上的槽清空（`routine ← 0`），另一页槽保留。否则旧房间的爆/复活动画
        // 会写到新房间的页上（f6342 Rio 被复活动画写入的瓦片挡下）。
        self.tile_blasts.delete_offscreen_room_sprites(enemy_target_page);
        let special_spawns = self.room.other_special_spawns.clone();
        self.spawn_enemy_specials(&special_spawns, enemy_target_page);
        let special_items = self.room.other_special_items.clone();
        self.power_ups.spawn_for_entry(
            &special_items,
            viewport.map_x,
            viewport.map_y,
            name_table,
            &self.item_history,
        );
        // NES `GetNameTableAtScrollDir 07:EB85`：`(PPUCTRL_ZP ^ ScrollDir) & 1` 是
        // `SelectRoomRAM 07:EA05`/`DrawRoom 07:EAAA` 写入的页，也是门数据的页。
        // 竖滚（f10005 room 8→6）该页等于当前活动页，需用 `install_loaded_neighbor`
        // 交换两页内容但保持 active_page，使新房间成为活动布局；
        // 其余情况仅当玩家已翻到目标页时才切换（旧行为）。
        let target_page = name_table;
        // 旧 `DeleteOffscreenRoomSprites 07:EC9B`（`SetupRoom 07:EA2B` 内，`DrawRoom` 之前）：
        // 掩码两页门挡字并清目标名表页门挡。
        self.mask_and_erase_scroll_blocks_for_room_load(target_page, viewport.direction);
        let other_doors = self.room.other_doors.clone();
        self.doors.load_other_page_with_history(
            target_page,
            &other_doors,
            viewport.map_x,
            viewport.map_y,
            &self.item_history,
        );
        // 旧 `LoadDoor 07:EB8C`：新房间门出生后按门侧置位（`blocks[nt ^ 1] |= side`）。
        self.add_door_scroll_blocks(target_page, &other_doors);
        self.sync_scroll_blocks_to_player();
        let enemy_records = self.room.other_enemies.clone();
        let pipe_records = self.room.other_pipe_bug_holes.clone();
        self.load_records_into_pool(&enemy_records, &pipe_records, false);
        self.reload_elevator_if_idle();
        if let Some(player) = self.player.as_mut() {
            player.apply_deferred_horz_px();
            player.set_load_consumed_frame(false);
        }
        if let Some(player) = self.player.as_ref() {
            // 同 `apply_scroll_after_tick`：x 页奇偶异或竖滚 y 回绕累计奇偶。
            let page = player.name_table_page();
            let installed = if target_page == self.room.active_page() {
                self.room.install_loaded_neighbor(self.room.active_page())
            } else if target_page == page {
                self.room.activate_page(page)
            } else {
                false
            };
            if installed {
                self.doors.activate_page(self.room.active_page());
                self.reload_elevator_if_idle();
            }
        }
        self.reload_tourian_for_room();
    }

    /// 普通房间切换（门/滚屏换房）后按新房间内容重建电梯槽；电梯主动运行时不打断。
    fn reload_elevator_if_idle(&mut self) {
        if matches!(self.elevators.phase(), ElevatorPhase::Empty | ElevatorPhase::Idle) {
            let elevator_page = (self.world.scroll.display_page ^ self.world.viewport.direction.code()) & 1;
            self.elevators.reload_for_room(&self.room, elevator_page);
            self.elevators.sync_world(&mut self.world);
        }
    }
    /// 以当前房间特项与历史重建 Tourian 状态（房间/区域切换、重置、密码恢复时）。
    fn reload_tourian_for_room(&mut self) {
        let name_table = (self.world.scroll.display_page ^ self.world.viewport.direction.code()) & 1;
        self.tourian
            .load_items(&self.room.tourian_items, &self.item_history, name_table);
        self.sync_tourian_projection(true);
        self.sync_player_story_invulnerability();
    }

    /// 将 TourianSystem 的状态镜像到历史字段（测试/GoPassword 仍读镜像）。
    fn sync_tourian_projection(&mut self, force: bool) {
        if force || self.world.area.raw() & 15 == TOURIAN_AREA {
            self.mother_brain_status = self.tourian.mother_brain_status;
            self.end_timer_high_byte = self.tourian.end_timer_high;
        }
    }

    /// 把逃逸无敌同步给玩家（旧 SubtractHealth 四守卫）。
    fn sync_player_story_invulnerability(&mut self) {
        let invulnerable = self.tourian.escape_invulnerable();
        if let Some(player) = self.player.as_mut() {
            player.set_story_invulnerable(invulnerable);
        }
    }

    /// 消费武器本帧对 Tourian 玻璃/Zebetite/MotherBrain 的命中。
    fn apply_tourian_weapon_hits(&mut self) {
        self.last_tourian_glass_hits.clear();
        if self.world.area.raw() & 15 != TOURIAN_AREA {
            self.weapons.tourian_hits.clear();
            return;
        }
        let hits = std::mem::take(&mut self.weapons.tourian_hits);
        let page = (self.world.scroll.display_page ^ self.world.viewport.direction.code()) & 1;
        let layout = &self.room.layout;
        for hit in hits {
            match hit {
                TourianWeaponHit::Glass(position) => self.last_tourian_glass_hits.push(position),
                TourianWeaponHit::Zebetite(position) => {
                    let mut column = (position.x as u16) >> 3;
                    let row = (position.y as u16) >> 3;
                    if column & 1 == 1 {
                        column = column.saturating_sub(1);
                    }
                    let tile = if column < layout.columns && row < layout.rows {
                        layout
                            .cells
                            .get(usize::from(row) * usize::from(layout.columns) + usize::from(column))
                            .map_or(0, |cell| cell.tile.tile)
                    } else {
                        0
                    };
                    self.tourian
                        .register_zebetite_hit_at(position.x, position.y, page, tile);
                }
                TourianWeaponHit::MotherBrain(_) => self.tourian.register_mother_brain_hit(),
            }
        }
        self.sync_tourian_projection(true);
    }
}

fn statue_status_for_area(progress: &ProgressState, area: u8) -> u8 {
    match area & 15 {
        2 => progress.kraid_status(),
        4 => progress.ridley_status(),
        _ => 0,
    }
}

/// 把玩家事件映射为契约事件；未映射的事件不对外发布。
fn map_player_event(event: PlayerEvent) -> GameEvent {
    match event {
        PlayerEvent::Jumped => GameEvent::PlayerJumped,
        PlayerEvent::Shot => GameEvent::PlayerShot,
        PlayerEvent::BeamFired => GameEvent::PlayerBeamFired,
        PlayerEvent::MissileFired => GameEvent::PlayerMissileFired,
        PlayerEvent::BombPlaced => GameEvent::PlayerBombPlaced,
        PlayerEvent::Damaged { health } => GameEvent::PlayerDamaged { health },
        PlayerEvent::Died => GameEvent::PlayerDied,
    }
}

/// 同一 tick 内事件的固定顺序：模式切换 → 跳跃 → 射击。
fn event_rank(event: &GameEvent) -> u8 {
    match event {
        GameEvent::EndingReached { .. } => 0,
        GameEvent::GameModeChanged { .. } => 1,
        GameEvent::PlayerJumped => 2,
        GameEvent::PlayerShot => 3,
        GameEvent::PlayerBeamFired => 4,
        GameEvent::PlayerMissileFired => 5,
        GameEvent::PlayerBombPlaced => 6,
        GameEvent::PlayerDamaged { .. } => 7,
        GameEvent::PlayerDied => 8,
        GameEvent::EnemyKilled { .. } => 9,
        GameEvent::ItemCollected { .. } => 10,
        GameEvent::PasswordSubmitted { .. } => 11,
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
mod tests;
