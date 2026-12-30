//! 玩家动作 / 物理 / 受击死亡语义（阶段 2 S1 / WP2.1 Task 3）。
//!
//! 语义来源：`docs/spec/stage2-slice1-player-weapons.md` §4.1–§4.6、
//! `docs/spec/modern-kernel-foundation.md` §4.3–§4.4，以及旧核心动作处理链
//! `crates/legacy-core/src/samus/{handler,physics,health_change,death}.rs`
//! （旧核心冻结，只作对照，本模块不依赖旧核心）。
//!
//! 本模块不出现任何机器内存概念：坐标是世界坐标像素，速度是 Q8.8 小数值，
//! 能力是 `AbilitySet` 语义位集；开火/放炸弹以请求（`FireRequest` /
//! `PlaceBombRequest`）返回，由 `Sim` 交给武器系统。

use game_domain::save::PlayerSnapshot;
use game_domain::{
    AbilitySet, Buttons, DamageSource, DiagonalAim, Facing, Health, InputIntent, ModernAim, ModernInput, ModernPose,
    ModernRules, PlayerAction, Position, RoomLayout, ScrollDirection,
};

use crate::scroll::ScrollState;
use crate::solid::{ElevatorSolid, ELEVATOR_HALF_HEIGHT, ELEVATOR_HALF_WIDTH};
use game_data::assets;

mod fixed;
mod modern;

pub use fixed::Fixed;
pub use modern::{
    fire_direction_for_aim, resolve_modern_aim, AimPose, FireDirection, FireRequest, PlaceBombRequest, PlayerTick,
};
/// 水平加速度（Q8.8/256 单位）。
pub const RUN_ACCEL: i8 = 48;
/// 地面最大速度源（限幅 = 16 × 24 / 256 = 1.5 px/tick）。
pub const MAX_SPEED_GROUND: u8 = 24;
/// 空中最大速度源（限幅 = 16 × 18 / 256 = 1.125 px/tick）。
pub const MAX_SPEED_AIR: u8 = 18;
/// 竖直加速度（普通跳跃/重力，Q8.8/256 单位）。
pub const GRAVITY: i8 = 24;
/// 高跳能力下的起跳竖直加速度（旧 `gear & 0x02` 时写 0x12）。
pub const HIGH_JUMP_GRAVITY: i8 = 18;
/// `vert_accelerate` 起落时的下落加速度。
pub const FALL_ACCEL: i8 = 26;
/// 玩家半宽（像素）。
pub const HALF_WIDTH: u8 = 4;
/// 玩家半高（像素）。
pub const HALF_HEIGHT: u8 = 15;
/// 屏幕高度（像素，旧 `SCRN_VY`）；竖直坐标环绕的模数（`ApplySpeedToPosition`、
/// `MoveSamusUp/Down` 的 y 回绕都以它为模）。
pub const SCREEN_HEIGHT: u8 = 240;
/// 下滚触发阈值：屏幕 y（旧 `SamusScrY`）达到该值后尝试 `ScrollDown`（旧 `$84` = 132）。
pub const SCROLL_DOWN_EDGE: u8 = 132;
/// 上滚触发阈值：屏幕 y 低于该值后尝试 `ScrollUp`（旧 `$66` = 102）。
pub const SCROLL_UP_EDGE: u8 = 102;
/// 碰撞点 Y 环绕的模 256 修正量（旧 `$0F` = 15）：首点借位减、末点 `>=240` 时加。
pub const WRAP_OFFSET: u8 = 15;
/// 滚球态半高（旧 OAM/帧数据 `$0301`：球态实况 radiusY=8；站立 15）。
pub const ROLL_HALF_HEIGHT: u8 = 8;
/// 现代下蹲半高：MZM 蹲姿块 23px 高（`sSamusHitboxData` CROUCHED TOP -23/BOTTOM 0）
/// 在对称半径引擎里的等价半径 `2*11+1 = 23`。
pub const CROUCH_HALF_HEIGHT: u8 = 11;
/// 现代下蹲中心相对站姿中心的下移量（4px）：配合 `CROUCH_HALF_HEIGHT` 得到
/// 顶 `y-7`（比站姿 `y-15` 低 8px）、底 `y+15`（脚底不动），对齐 MZM 蹲姿命中盒。
const CROUCH_CENTER_SHIFT: u8 = 4;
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

/// 无敌 i 帧起始值（旧 `$0070=0x32`）。
pub const HIT_INVULNERABLE_FRAMES: u8 = 50;
/// 受击后竖直速度整数部写入值（旧 `$0308=0xFD`，即 -3）。
pub const HIT_KNOCKBACK_VELOCITY_Y: i8 = -3;
/// 受击后竖直加速度写入值（旧 `$0314=0x38`，即 56）。
pub const HIT_KNOCKBACK_ACCEL_Y: i8 = 56;
/// 岩浆判定阈值（旧 `IsSamusInLava 07:E25D`：`lda #$D8; cmp Samus.y` 的
/// `$D8`）——横滚房且 Samus.y > 216 视为在岩浆（不论底部是否真有岩浆）。
pub const LAVA_UPPER_Y_LIMIT: u8 = 216;
/// 岩浆中每 tick 写入的无敌帧（旧 `LavaAndMoveCheck 07:E282` 的 `#$32`）。
pub const LAVA_INVULNERABLE_FRAMES: u8 = 50;
/// 岩浆每次伤害的 BCD 数值（旧 `LavaAndMoveCheck 07:E2A0` 的 `HealthChange=#7`）。
pub const LAVA_DAMAGE_BCD: u16 = 7;
/// 死亡（Dead）阶段可见爆炸帧计数上限（旧 `ObjectCounter` 0→0x19）。
/// `ObjDrawFrame 07:DE4A` 的 Samus place7 特例只在可见爆炸帧递增，达到 25
/// 时写 `status=sa_Dead2`、`animDelay=0x28` 并清 `ObjectCntrl`（该帧不画）。
pub const DEATH_DEAD_FRAMES: u8 = 25;
/// 爆炸（Exploding，旧 `sa_Dead2`）持续帧数（旧 `animDelay=0x28`，每帧 `dec`）。
pub const DEATH_EXPLODING_FRAMES: u8 = 40;
/// 旧 `ObjAnim_SamusExplode` 动画索引（`ObjectAnimIndexTbl` 索引 50 → 表 `[53, 0xFF]`）。
const ANIM_SAMUS_EXPLODE: u8 = 50;
/// 旧 `ObjFrame_SamusExplode` 帧号（`place=7`，6 个爆炸精灵，帧数据带 `$FC` 偏移）。
const SAMUS_EXPLODE_FRAME: u8 = 53;
/// 旧 `_id_FrameNone`：`animFrame` 取此值时 `ObjDrawFrame` 走 `ClearObjectCntrl`。
const FRAME_NONE: u8 = 247;
/// 低血蜂鸣语义阈值（旧 `CheckHealthBeep`：high==0 或 high==1&&low<0x70 → <150? 见语义）。
const LOW_HEALTH_BEEP_THRESHOLD: u16 = 170;

/// 正面站姿（`ObjAnim_SamusFront` = 4；表值 `obj_anim_index_tbl()[4]` = 7）。
/// 开场/无输入站立时保持此动画；旧 `SamusStand` 无输入路径不改 `animResetIndex`。
const ANIM_FRONT: u8 = 4;
const ANIM_STAND: u8 = 7;
const ANIM_RUN: u8 = 0;
const ANIM_RUN_POINT_UP: u8 = 55;
const ANIM_JUMP: u8 = 12;
const ANIM_SALTO: u8 = 14;
const ANIM_JUMP_POINT_UP: u8 = 53;
const ANIM_POINT_UP: u8 = 39;
const ANIM_ROLL: u8 = 22;
/// `ObjAnim_SamusRunJump`（`ObjectAnimIndexTbl` 索引 19 = `[SamusRun0, SamusSalto0]`）：
/// `SetSamusRoll 07:D0B5` 进入滚球时把 `animIndex` 置此（不是 `ANIM_ROLL`），
/// 于是无转向的滚球在 `UpdateObjAnim` 走到 `animResetIndex=22` 前先读 run/jump 帧表。
const ANIM_RUN_JUMP: u8 = 19;
/// 开火姿态动画索引（`ObjectAnimIndexTbl` 标签；旧 `FireSamusProjectile` /
/// `SamusRun_Fire` / `SamusJump_CheckFire`）：
/// - `ObjAnim_SamusStandFire`(9)：站立/上指火，`SetSamusNextAnim` 置 `animIndex`；
/// - `ObjAnim_SamusRunFire`(34)：地面跑火，`SamusRun_Fire` 直接写 `animIndex`；
/// - `ObjAnim_SamusJumpFire`(32)：空中火，`SetSamusAnim`（reset=index、delay=0）；
/// - `ObjAnim_SamusPntUpFire`(38)：站立上指火；
/// - `ObjAnim_SamusJumpPntUpFire`(52)：空中上指火。
const ANIM_STAND_FIRE: u8 = 9;
const ANIM_JUMP_FIRE: u8 = 32;
const ANIM_RUN_FIRE: u8 = 34;
/// `SamusRun_Fire 07:CDF6` 上指跑火表（按 `(animIndex-animResetIndex)&3` 取）：
/// `RunPntUpFire3(63)/RunPntUpFire1(59)/RunPntUpFire2(61)/RunPntUpFire3(63)`。
const ANIM_RUN_POINT_UP_FIRE_TABLE: [u8; 4] = [63, 59, 61, 63];
const ANIM_POINT_UP_FIRE: u8 = 38;
const ANIM_JUMP_POINT_UP_FIRE: u8 = 52;

/// 玩家在单个 tick 产生的事件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEvent {
    /// Standing 起跳沿（`player_jumped`）；跑跳/上指跳不产生。
    Jumped,
    /// 发射键按下沿（`player_shot`）；每 tick 至多一次。
    /// Phase 2 S1 起由武器系统在拿到 `FireRequest` 后生成；玩家本身不推此事件。
    Shot,
    /// 新光束投射物生成（`player_beam_fired`）；武器系统使用。
    BeamFired,
    /// 新导弹生成（`player_missile_fired`）；武器系统使用。
    MissileFired,
    /// 炸弹落槽（`player_bomb_placed`）；武器系统使用。
    BombPlaced,
    /// 受击、扣血后（`player_damaged`）。
    Damaged { health: Health },
    /// 判死进入 Dead（`player_died`）。
    Died,
}

/// 玩家语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub action: PlayerAction,
    pub facing: Facing,
    pub position: Position,
    pub health: Health,
    pub abilities: AbilitySet,
    /// 已获得能量罐数（0..=6），决定满血上限 999+1000×count。
    pub energy_tank_count: u8,
    pub missiles: u8,
    pub max_missiles: u8,
    pub missile_mode: bool,
    pub invulnerable_frames: u8,
    /// 剧情逃逸无敌（旧 `SubtractHealth` 的 EndTimer 运行/MB 已击破守卫）。
    pub story_invulnerable: bool,
    pub knockback_dir: Option<Facing>,
    pub knockback_flicker: bool,
    /// 上一拍碰撞已扣血、待下一拍物理开头应用的受击（旧 `Samus.isHit & $20` +
    /// `CheckHealthStatus 07:CDFA`）：击退初速/重力/50 帧无敌/无敌方向在下一拍的
    /// `tick_invulnerability` 应用（原版 `SamusJump` 先做可变跳截断、随后
    /// `SetSamusData` 里的 `CheckHealthStatus` 才写 speedY/accelY 并紧接移动）。
    hit_pending: bool,
    pub death_frame_counter: u8,
    /// 旧 `ObjectCounter`：Samus 爆炸动画 place7 的可见帧计数（1..24）。
    /// 只在「可见的爆炸帧」（`anim_frame == SAMUS_EXPLODE_FRAME` 且未被
    /// 受击闪烁隐藏）递增；达到 25 时 `apply_explode_draw` 切到 `Exploding`
    /// （旧 `sa_Dead2`）并置 `animDelay=0x28`。
    pub explode_draw_counter: u8,
    /// 死期受击帧（旧 `CheckHealthStatus` 的受击分支里 `IsSamusDead` 命中，
    /// 跳过 i-frame 递减与闪烁）：本 tick `apply_invincibility_blink` 被抑制。
    suppress_invincibility_blink: bool,
    pub low_health_beep: bool,
    pub on_elevator: bool,
    /// 旧 `SamusInLava`：上一拍 `LavaAndMoveCheck 07:E269` 写的岩浆状态，
    /// 影响垂直/水平位移减半（`SamusMoveVertically/Horizontally`）与岩浆中再跳。
    pub in_lava: bool,
    /// 本 tick 的 `FrameCount`（旧 `$2D`；`Sim` 在玩家 tick 前同步，独立单测默认 0）。
    frame_count: u8,
    /// 本 tick 岩浆 `FrameCount & 3 == 0` 的跳跃音效请求（`LavaAndMoveCheck 07:E28E`）。
    lava_sound_requested: bool,
    /// 本 tick 岩浆伤害产生的玩家事件（`LavaAndMoveCheck → SubtractHealth`），
    /// 由 `tick_with_room` 末尾并入 `PlayerTick.events`。
    lava_events: Vec<PlayerEvent>,
    /// 门通道瓦语义（旧 `SamusDoorData`：0=无、1=通道 A、2=通道 B）。
    pub door_data: u8,
    /// 旧 `SamusDoorDir` $4E：进门时水平移动方向（+1 右 / −1 左），与朝向无关。
    /// 由 `step_physics` 按本 tick 的 dx 在 `door_data != 0` 时记录
    /// （旧 `SamusMoveHorizontally 07:E315-07:E362`：移动循环结束后按方向写
    /// `SamusDoorDir`，右 0 / 左 1）。
    pub door_direction: i8,
    /// 旧 `$0301` 半径语义：站立/常规 15、滚球 8；入滚帧末仍写站立帧 15，T+1 物理
    /// 仍用 15、帧末写球帧 8，T+2 起物理用 8；起身探测临时 +8（16）仅本 tick 生效。
    radius_y: u8,
    physics_active: bool,
    /// 玩家所在页的滚屏/相机状态（由 `Sim` 每 tick 同步；独立单测默认为起始状态）。
    scroll: ScrollState,
    /// 载房冻结窗期间，水平移动像素挂起（旧 `load_consumed_frame` 语义）。
    load_consumed_frame: bool,
    /// 冻结窗内挂起的水平像素总量（窗口末一次兑现；旧 `deferred_horz_px`）。
    load_deferred_horz_px: i16,
    /// 竖向滚屏 y 回绕（0↔239）累计奇偶：`Sim` 用 `((x>>8)&1) ^ 本标记` 定玩家所在
    /// 显示页（旧 `ToggleSamusHi`：仅竖滚方向回绕时翻转页位；横滚房间 y 回绕不翻页）。
    vertical_page_flip: bool,
    velocity_x: Fixed,
    velocity_y: Fixed,
    accel_x: i8,
    accel_y: i8,
    subpixel_x: u8,
    subpixel_y: u8,
    jump_displacement: u8,
    max_speed_source: u8,
    anim_reset: u8,
    anim_index: u8,
    anim_delay: u8,
    /// 当前显示帧号（旧 `animFrame $0303`；由 `advance_animation_sequence` 写入）。
    anim_frame: u8,
    on_ground: bool,
    /// 本帧 `SetSamusStand` 且水平加速度为 0 时的脚步音效请求（Sim 读取）。
    footstep_requested: bool,
    /// 旧 `WalkSoundDelay`：Running 地面帧递减，0→9 并请求 SamusWalk。
    walk_sound_delay: u8,
    /// 本帧 Running 地面走音效请求（`WalkSoundDelay` 触发）。
    walk_sound_requested: bool,
    /// 本帧跳跃音效请求（站立/跑跳/上指跳均触发；不受 `PlayerEvent::Jumped` 范围限制）。
    jump_sound_requested: bool,
    death_complete: bool,
    /// 现代规则集（瞬态；由 Sim 每 tick 注入，默认关闭）。
    modern_rules: ModernRules,
    /// 现代输入（瞬态；独立于 `Buttons`，默认 false）。
    modern_input: ModernInput,
    /// 现代姿态（瞬态，不进入存档与 `PlayerAction` 词表）。
    pub modern_pose: ModernPose,
    /// 现代瞄准方向（瞬态，供开火与渲染读取）。
    pub modern_aim: ModernAim,
    /// 对角瞄准键锁定状态（瞬态，对齐 MZM `diagonalAim`）。
    pub diagonal_aim_state: DiagonalAim,
    /// 下蹲站起计时器（瞬态）。
    pub modern_crouch_timer: u8,
}

/// 玩家静态碰撞所需的两页房间布局。
///
/// 横向滚动时 8px 对齐查撞点可能环绕到 256 边界另一侧；旧核心在该情形翻转名表页
/// （`Temp0B_PositionHi`），因此需要当前页与另一页布局（`RoomLayout` 语义投影）。
#[derive(Clone, Copy)]
struct RoomCollision<'a> {
    layout: &'a RoomLayout,
    other_layout: Option<&'a RoomLayout>,
    /// 当前激活页（0/1）；与玩家 `name_table_page()` 不同时，查撞基页取 `other_layout`。
    active_page: u8,
    /// 本 tick 竖向移动新触发换房时使用的新房间布局（Up/Down 邻房）。
    /// 旧 `MoveSamusUp/Down` 内 `ScrollUp/Down → CheckUpdateNameTable → SetupRoom →
    /// DrawRoom (07:EAAA)` 同步重绘目标页，同一次迭代后续横向移动读取新房间瓦片。
    scroll_up_layout: Option<&'a RoomLayout>,
    scroll_down_layout: Option<&'a RoomLayout>,
    /// 旧 `SamusCollisionWithSolidEntities 07:D976` 电梯段：电梯实体面几何。
    /// `None` 表示本帧无电梯（旧 `Elevator.status == 0`）。
    elevator: Option<ElevatorSolid>,
}

impl Player {
    /// 本帧是否请求了一次 `SetSamusStand` 脚步音（`SamusAccelX==0` 路径）。
    pub fn take_footstep(&mut self) -> bool {
        std::mem::take(&mut self.footstep_requested)
    }

    /// 本帧是否请求了一次 Running `WalkSoundDelay` 行走音。
    pub fn take_walk_sound(&mut self) -> bool {
        std::mem::take(&mut self.walk_sound_requested)
    }

    /// 取出本 tick 的跳跃音效请求（站立/跑跳/上指跳均触发；
    /// `PlayerEvent::Jumped` 的契约范围保持不变）。
    pub fn take_jump_sound(&mut self) -> bool {
        std::mem::take(&mut self.jump_sound_requested)
    }

    /// 取出本 tick 岩浆跳跃音效请求（旧 `LavaAndMoveCheck 07:E28E` 的 `SFX_SamusJump`）。
    pub fn take_lava_sound(&mut self) -> bool {
        std::mem::take(&mut self.lava_sound_requested)
    }

    /// 同步本 tick 的 `FrameCount`（旧 `$2D`；由 `Sim` 在玩家 tick 前调用）。
    pub fn set_frame_count(&mut self, frame_count: u8) {
        self.frame_count = frame_count;
    }

    /// 旧 `SamusInLava` 只读访问（测试/观测用）。
    pub fn in_lava(&self) -> bool {
        self.in_lava
    }

    /// 当前跳跃已上升像素计数（旧 `SamusJumpDsplcmnt $030F`；观测/测试用）。
    pub fn jump_displacement(&self) -> u8 {
        self.jump_displacement
    }

    /// 当前竖直速度整数部（旧 `Samus.speedY $0308`，MSB 置位=向上；观测/测试用）。
    pub fn velocity_y_int(&self) -> i8 {
        self.velocity_y.int_byte() as i8
    }

    #[cfg(test)]
    pub(crate) fn walk_sound_delay(&self) -> u8 {
        self.walk_sound_delay
    }

    /// 旧地面分支判据 `SamusAccelY==0`（不等同于帧末 on_ground）。
    pub fn vertical_accel_zero(&self) -> bool {
        self.accel_y == 0
    }

    /// 就绪初态（原版 Begin）：(128,176)、energy 300、Standing、Right；物理尚未激活。
    pub fn new_ready() -> Self {
        Self {
            action: PlayerAction::Standing,
            facing: Facing::Right,
            position: Position { x: START_X, y: START_Y },
            health: Health { energy: START_ENERGY },
            abilities: AbilitySet::empty(),
            energy_tank_count: 0,
            missiles: 0,
            max_missiles: 0,
            missile_mode: false,
            invulnerable_frames: 0,
            story_invulnerable: false,
            knockback_dir: None,
            knockback_flicker: false,
            hit_pending: false,
            death_frame_counter: 0,
            low_health_beep: false,
            on_elevator: false,
            in_lava: false,
            frame_count: 0,
            lava_sound_requested: false,
            lava_events: Vec::new(),
            door_data: 0,
            door_direction: 1,
            radius_y: HALF_HEIGHT,
            physics_active: false,
            scroll: ScrollState::default(),
            load_consumed_frame: false,
            load_deferred_horz_px: 0,
            vertical_page_flip: false,
            velocity_x: Fixed::ZERO,
            velocity_y: Fixed::ZERO,
            accel_x: 0,
            accel_y: 0,
            subpixel_x: 0,
            subpixel_y: 0,
            jump_displacement: 0,
            max_speed_source: MAX_SPEED_GROUND,
            // 旧 `SamusIntro`：开场显示正面站姿（`ObjAnim_SamusFront` = 4 →
            // `animFrame` 7）；无输入站立时保持，直到首次有输入才转侧身站姿。
            anim_reset: ANIM_FRONT,
            anim_index: ANIM_FRONT,
            anim_delay: 0,
            anim_frame: assets::obj_anim_index_tbl()[usize::from(ANIM_FRONT)],
            on_ground: false,
            footstep_requested: false,
            jump_sound_requested: false,
            walk_sound_delay: 0,
            walk_sound_requested: false,
            explode_draw_counter: 0,
            suppress_invincibility_blink: false,
            death_complete: false,
            modern_rules: ModernRules::off(),
            modern_input: ModernInput::default(),
            modern_pose: ModernPose::Standing,
            modern_aim: ModernAim::Forward,
            diagonal_aim_state: DiagonalAim::None,
            modern_crouch_timer: 0,
        }
    }

    /// 导出可持久化玩家快照（P0-4 存档底层）。只含语义状态，不含本 tick 事件请求。
    /// 现代下蹲为瞬态姿态、不入存档：快照按站立中心导出（撤销中心下移），读档复位为站姿。
    #[must_use]
    pub fn export_snapshot(&self) -> PlayerSnapshot {
        let position = if self.modern_pose == ModernPose::Crouching {
            Position {
                x: self.position.x,
                y: self.position.y - i32::from(CROUCH_CENTER_SHIFT),
            }
        } else {
            self.position
        };
        PlayerSnapshot {
            position,
            action: self.action,
            facing: self.facing,
            energy: self.health.energy,
            energy_tank_count: self.energy_tank_count,
            abilities: self.abilities,
            missiles: self.missiles,
            max_missiles: self.max_missiles,
            missile_mode: self.missile_mode,
            invulnerable_frames: self.invulnerable_frames,
            story_invulnerable: self.story_invulnerable,
            knockback_dir: self.knockback_dir,
            knockback_flicker: self.knockback_flicker,
            hit_pending: self.hit_pending,
            death_frame_counter: self.death_frame_counter,
            explode_draw_counter: self.explode_draw_counter,
            suppress_invincibility_blink: self.suppress_invincibility_blink,
            low_health_beep: self.low_health_beep,
            on_elevator: self.on_elevator,
            in_lava: self.in_lava,
            door_data: self.door_data,
            door_direction: self.door_direction,
            radius_y: self.radius_y,
            physics_active: self.physics_active,
            load_consumed_frame: self.load_consumed_frame,
            load_deferred_horz_px: self.load_deferred_horz_px,
            vertical_page_flip: self.vertical_page_flip,
            velocity_x_int: self.velocity_x.int,
            velocity_x_frac: self.velocity_x.frac,
            velocity_y_int: self.velocity_y.int,
            velocity_y_frac: self.velocity_y.frac,
            accel_x: self.accel_x,
            accel_y: self.accel_y,
            subpixel_x: self.subpixel_x,
            subpixel_y: self.subpixel_y,
            jump_displacement: self.jump_displacement,
            max_speed_source: self.max_speed_source,
            anim_reset: self.anim_reset,
            anim_index: self.anim_index,
            anim_delay: self.anim_delay,
            anim_frame: self.anim_frame,
            on_ground: self.on_ground,
            walk_sound_delay: self.walk_sound_delay,
            death_complete: self.death_complete,
            frame_count: self.frame_count,
        }
    }

    /// 从快照导入玩家状态（P0-4 读档底层）。校验门通道/方向字段合法性；
    /// 非法时不动现有状态并返回 false。本 tick 事件请求会被清空。
    pub fn import_snapshot(&mut self, snapshot: &PlayerSnapshot) -> bool {
        if snapshot.door_data > 2 || (snapshot.door_direction != 1 && snapshot.door_direction != -1) {
            return false;
        }
        self.position = snapshot.position;
        self.action = snapshot.action;
        self.facing = snapshot.facing;
        self.health.energy = snapshot.energy;
        self.energy_tank_count = snapshot.energy_tank_count;
        self.abilities = snapshot.abilities;
        self.missiles = snapshot.missiles;
        self.max_missiles = snapshot.max_missiles;
        self.missile_mode = snapshot.missile_mode;
        self.invulnerable_frames = snapshot.invulnerable_frames;
        self.story_invulnerable = snapshot.story_invulnerable;
        self.knockback_dir = snapshot.knockback_dir;
        self.knockback_flicker = snapshot.knockback_flicker;
        self.hit_pending = snapshot.hit_pending;
        self.death_frame_counter = snapshot.death_frame_counter;
        self.explode_draw_counter = snapshot.explode_draw_counter;
        self.suppress_invincibility_blink = snapshot.suppress_invincibility_blink;
        self.low_health_beep = snapshot.low_health_beep;
        self.on_elevator = snapshot.on_elevator;
        self.in_lava = snapshot.in_lava;
        self.door_data = snapshot.door_data;
        self.door_direction = snapshot.door_direction;
        self.radius_y = snapshot.radius_y;
        self.physics_active = snapshot.physics_active;
        self.load_consumed_frame = snapshot.load_consumed_frame;
        self.load_deferred_horz_px = snapshot.load_deferred_horz_px;
        self.vertical_page_flip = snapshot.vertical_page_flip;
        self.velocity_x = Fixed {
            int: snapshot.velocity_x_int,
            frac: snapshot.velocity_x_frac,
        };
        self.velocity_y = Fixed {
            int: snapshot.velocity_y_int,
            frac: snapshot.velocity_y_frac,
        };
        self.accel_x = snapshot.accel_x;
        self.accel_y = snapshot.accel_y;
        self.subpixel_x = snapshot.subpixel_x;
        self.subpixel_y = snapshot.subpixel_y;
        self.jump_displacement = snapshot.jump_displacement;
        self.max_speed_source = snapshot.max_speed_source;
        self.anim_reset = snapshot.anim_reset;
        self.anim_index = snapshot.anim_index;
        self.anim_delay = snapshot.anim_delay;
        self.anim_frame = snapshot.anim_frame;
        self.on_ground = snapshot.on_ground;
        self.walk_sound_delay = snapshot.walk_sound_delay;
        self.death_complete = snapshot.death_complete;
        self.frame_count = snapshot.frame_count;
        self.footstep_requested = false;
        self.walk_sound_requested = false;
        self.jump_sound_requested = false;
        self.lava_sound_requested = false;
        self.lava_events.clear();
        true
    }

    /// 物理是否已激活（原版 Begin 初态结束，进入可操控物理）。
    pub fn is_ready(&self) -> bool {
        self.physics_active
    }

    /// 死亡链（Exploding 满 40 帧）是否已完成、可向上层给出结束请求。
    pub fn game_over_requested(&self) -> bool {
        self.death_complete
    }

    /// 剧情强制死亡（旧 TimeBombExploded 直接写 `sa_Dead2`，绕过 SubtractHealth 无敌守卫）。
    pub fn force_death(&mut self) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        if self.action.is_dead_like() {
            return events;
        }
        self.reset_modern_state();
        let old_energy = self.health.energy;
        self.health.energy = 0;
        self.begin_samus_explode_death();
        if old_energy > 0 {
            events.push(PlayerEvent::Damaged {
                health: Health { energy: 0 },
            });
        }
        events.push(PlayerEvent::Died);
        events
    }

    /// 旧 `SubtractHealth` 死亡分支 → `SetSamusExplode 07:CC8B`：
    /// `jumpDisplcmnt=$50`、`animResetIndex=animIndex=50`（`ObjAnim_SamusExplode`，
    /// 表 `[53, 0xFF]`）、`animDelay=0`、`ObjectCounter=0`；`animFrame` 保留死前值。
    /// `status` 写 `sa_Dead`（`action=Dead`），随后由 `SamusDead → SetSamusData(1)`
    /// 每 tick 推进动画并在可见爆炸帧递增 `ObjectCounter`。
    fn begin_samus_explode_death(&mut self) {
        self.action = PlayerAction::Dead;
        self.death_frame_counter = 0;
        self.death_complete = false;
        self.anim_reset = ANIM_SAMUS_EXPLODE;
        self.anim_index = ANIM_SAMUS_EXPLODE;
        self.anim_delay = 0;
        self.jump_displacement = 80;
        self.explode_draw_counter = 0;
        self.suppress_invincibility_blink = false;
        self.reset_modern_state();
    }

    /// 剧情强制爆炸死亡（旧 TimeBomb 归零直接 `sa_Exploding`，不进 25 帧 Dead 等待）。
    pub fn force_explosion_death(&mut self) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        if self.action.is_dead_like() {
            return events;
        }
        let old_energy = self.health.energy;
        self.health.energy = 0;
        self.action = PlayerAction::Exploding;
        self.death_frame_counter = 0;
        self.death_complete = false;
        self.reset_modern_state();
        if old_energy > 0 {
            events.push(PlayerEvent::Damaged {
                health: Health { energy: 0 },
            });
        }
        events.push(PlayerEvent::Died);
        events
    }

    /// 重置为新生命初态（`reset_to_new_life` 语义：`SamusInit`+`SamusIntro`→`sa_Begin`）。
    /// 设置滚屏状态（`Sim` 在每 tick 进入玩家物理前同步波口/相机运行态）。
    pub fn set_scroll_state(&mut self, scroll: ScrollState) {
        self.scroll = scroll;
    }

    /// 当前滚屏状态（只读）。
    pub fn scroll_state(&self) -> &ScrollState {
        &self.scroll
    }

    /// 标记/清除载房冻结窗（旧 `load_consumed_frame` 语义投影）。
    pub fn set_load_consumed_frame(&mut self, frozen: bool) {
        self.load_consumed_frame = frozen;
    }

    /// 窗末兑现挂起的水平像素（旧 `apply_deferred_horz_px`），并清空累计。
    pub fn apply_deferred_horz_px(&mut self) {
        if self.load_deferred_horz_px != 0 {
            self.position.x += i32::from(self.load_deferred_horz_px);
            self.load_deferred_horz_px = 0;
        }
    }

    /// 当前挂起的水平像素（只读诊断/测试）。
    #[must_use]
    pub fn deferred_horizontal_pixel(&self) -> i16 {
        self.load_deferred_horz_px
    }

    /// 竖向滚屏 y 回绕累计奇偶（旧 `ToggleSamusHi`：竖滚方向 y 0↔239 时翻转）。
    #[must_use]
    pub fn vertical_page_flip(&self) -> bool {
        self.vertical_page_flip
    }

    /// 旧 `Samus.radiusY`（碰撞盒半径；TileBlast 复活碰撞用）。
    #[must_use]
    pub fn radius_y(&self) -> u8 {
        self.radius_y
    }

    /// 旧 `Samus.hi`：Samus 所在显示页（0/1）。横向 256 边界翻转（绝对 x 高位奇偶）
    /// 异或竖滚 y 回绕累计奇偶（旧 `ToggleSamusHi`）。
    pub fn name_table_page(&self) -> u8 {
        (((self.position.x >> 8) & 1) as u8) ^ u8::from(self.vertical_page_flip)
    }

    /// 旧 `stop_vert_movement`：清除纵向速度与加速度（出门恢复动作时调用）。
    pub fn stop_vertical_movement(&mut self) {
        self.velocity_y = Fixed::ZERO;
        self.accel_y = 0;
        self.jump_displacement = 0;
    }

    /// 旧 `StopVertMovement 07:D147`：只清 `speedY` 与 `SamusSpeedSubPixelY`（即纵向速度的整数
    /// 与子像素两部分），**不清 `SamusAccelY` 与 `SamusJumpDsplcmnt`**。门退出 `SamusDoor 07:D3E7`
    /// 只用这个语义——出门后若仍在空中（`accel_y != 0`），下一拍进入空中径而非地面径。
    pub fn stop_vertical_speed(&mut self) {
        self.velocity_y = Fixed::ZERO;
    }

    /// 当前碰撞半高（旧 `Samus.radiusY` 语义投影；滚球/起身帧时序由物理维护）。
    /// 当前动画表的复位序号（旧 `animResetIndex`；呈现层据此读取精灵帧表）。
    #[must_use]
    pub fn animation_reset_index(&self) -> u8 {
        self.anim_reset
    }

    /// 当前动画帧号（旧 `animFrame $0303`；呈现层据此查 `OBJ_FRAME_PTR_TABLE`）。
    #[must_use]
    pub fn animation_frame(&self) -> u8 {
        self.anim_frame
    }

    /// 旧 `CheckHealthStatus 07:CDFA` 的受击闪烁：`SamusKnockbackIsBomb77`
    /// 最高位置位（非炸弹/击退路径的受击）且 `FrameCount` 为偶数时，清
    /// `animDelay` 并把 `animFrame` 置 `_id_FrameNone`（0xF7）——该拍
    /// `ObjDrawFrame` 走 `ClearObjectCntrl`，Samus 精灵不绘制。
    pub fn apply_invincibility_blink(&mut self, frame_count: u8) {
        // 旧 `CheckHealthStatus 07:CDFA`：受击分支（`isHit & $20 != 0`）写完
        // 无敌/击退后 `jsr IsSamusDead; bne @endIf_A; jmp CheckHealthBeep`——
        // 死期受击帧跳过 `@endIf_A`（i-frame 递减与闪烁都不执行）；
        // `SamusDead2` 每帧只 `dec animDelay`，不走 `SetSamusData`/`CheckHealthStatus`。
        if self.suppress_invincibility_blink || self.action == PlayerAction::Exploding {
            return;
        }
        if self.knockback_flicker && frame_count & 1 == 0 {
            self.anim_delay = 0;
            self.anim_frame = FRAME_NONE;
        }
    }

    /// 旧 `ObjDrawFrame 07:DE4A` 的 Samus 爆炸 place7 特例（`IsSamus && place==7`）：
    /// 可见的爆炸帧（`animFrame=53`，未由 `_id_FrameNone` 隐藏）使 `ObjectCounter`
    /// 递增；达到 `0x19`（25）那帧写 `status=sa_Dead2`、`animDelay=0x28`，并
    /// `pla pla; jmp ClearObjectCntrl`（该帧不画，转 `Exploding` 后不再写 OAM）。
    pub fn apply_explode_draw(&mut self) {
        if self.action != PlayerAction::Dead || self.anim_frame != SAMUS_EXPLODE_FRAME {
            return;
        }
        if self.explode_draw_counter < DEATH_DEAD_FRAMES {
            self.explode_draw_counter += 1;
        }
        if self.explode_draw_counter >= DEATH_DEAD_FRAMES {
            self.action = PlayerAction::Exploding;
            self.death_frame_counter = 0;
            self.death_complete = false;
            self.anim_delay = DEATH_EXPLODING_FRAMES;
        }
    }

    /// 注入现代规则集（由 Sim 每 tick 在玩家 tick 前调用）。
    pub fn set_modern_rules(&mut self, rules: ModernRules) {
        self.modern_rules = rules;
    }

    /// 当前现代规则集。
    pub fn modern_rules(&self) -> ModernRules {
        self.modern_rules
    }

    /// 注入现代输入（由 Sim 每 tick 在玩家 tick 前调用）。
    pub fn set_modern_input(&mut self, input: ModernInput) {
        self.modern_input = input;
    }

    /// 当前现代输入。
    pub fn modern_input(&self) -> ModernInput {
        self.modern_input
    }

    /// 复位现代瞬态姿态/瞄准/锁定/计时（不改变规则集与输入）。
    /// 离开下蹲时先撤销中心下移，避免站姿碰撞盒嵌入地面。
    pub fn reset_modern_state(&mut self) {
        if self.modern_pose == ModernPose::Crouching {
            self.position.y -= i32::from(CROUCH_CENTER_SHIFT);
        }
        self.modern_pose = ModernPose::Standing;
        self.modern_aim = ModernAim::Forward;
        self.diagonal_aim_state = DiagonalAim::None;
        self.modern_crouch_timer = 0;
    }

    /// 空中现代瞄准（`Jumping`/`JumpingAimingUp`）：按 spec §4.4 空中行解析并应用
    /// `air_down_aim`（向下/斜下）与 `diagonal_aim`（斜向/按住分支）两个开关掩码。
    /// 返回是否启用现代空中瞄准；关闭时保持 `Forward`（NES 默认行为）。
    fn modern_air_aim(&mut self, held: &Buttons) -> bool {
        let diagonal = self.modern_rules.diagonal_aim_active();
        let down_aim = self.modern_rules.air_down_aim_active();
        if !diagonal && !down_aim {
            self.modern_aim = ModernAim::Forward;
            self.diagonal_aim_state = DiagonalAim::None;
            return false;
        }
        let forward_held = match self.facing {
            Facing::Right => held.right,
            Facing::Left => held.left,
        };
        let (mut aim, state) = resolve_modern_aim(
            AimPose::Air,
            held.up,
            held.down,
            forward_held,
            diagonal && self.modern_input.diagonal_aim,
            self.modern_aim,
            self.diagonal_aim_state,
            self.modern_crouch_timer,
        );
        if !down_aim {
            match aim {
                ModernAim::Down | ModernAim::DiagonalDown => aim = ModernAim::Forward,
                _ => {}
            }
        }
        if !diagonal {
            match aim {
                ModernAim::DiagonalUp => aim = if held.up { ModernAim::Up } else { ModernAim::Forward },
                ModernAim::DiagonalDown => aim = if down_aim { ModernAim::Down } else { ModernAim::Forward },
                _ => {}
            }
        }
        self.modern_aim = aim;
        self.diagonal_aim_state = if diagonal { state } else { DiagonalAim::None };
        true
    }

    /// 当前碰撞半高：现代下蹲使用 23px 高的对称等价半径 11（配合中心下移 4px）；
    /// 其余沿用旧 `radius_y`（站立 15 / 滚球 8，逐帧数据维护）。
    pub fn collision_half_height(&self) -> u8 {
        if self.modern_rules.crouch_active() && self.modern_pose == ModernPose::Crouching {
            CROUCH_HALF_HEIGHT
        } else {
            self.radius_y
        }
    }

    /// 从蹲姿检查站起/起跳所需的站立半高（旧站立 `radius_y` = 15）。
    /// 调用方需按站立中心（蹲姿中心上移 `CROUCH_CENTER_SHIFT`）做上方净空检查。
    pub fn standing_clearance_half_height(&self) -> u8 {
        HALF_HEIGHT
    }

    /// `IsScrewAttackActive`（07:CD9C）的语义投影：仅 `Running`（旧 `sa_Run`）成立；
    /// 须持有 Screw Attack，处于 Salto 动画，或处于普通跳跃动画且 y 速度向上；
    /// 且最后 `cmp Samus.animIndex` 要求 `animResetIndex < animIndex`（帧序列已推进）。
    #[must_use]
    pub fn screw_attack_active(&self) -> bool {
        if self.action != PlayerAction::Running || !self.abilities.has(AbilitySet::SCREW_ATTACK) {
            return false;
        }
        let in_screw_anim =
            self.anim_reset == ANIM_SALTO || (self.anim_reset == ANIM_JUMP && self.velocity_y.is_negative());
        in_screw_anim && self.anim_reset < self.anim_index
    }

    #[cfg(test)]
    pub(crate) fn force_vertical_page_flip_for_test(&mut self, flipped: bool) {
        self.vertical_page_flip = flipped;
    }

    /// 旧 `ToggleSamusHi 07:E249`：Samus 纵坐标回绕时翻转第 9 位页位。
    pub(crate) fn toggle_vertical_page_flip(&mut self) {
        self.vertical_page_flip = !self.vertical_page_flip;
    }

    #[cfg(test)]
    pub(crate) fn force_physics_active_for_test(&mut self) {
        self.physics_active = true;
    }

    #[cfg(test)]
    pub(crate) fn force_anim_state_for_test(&mut self, reset: u8, index: u8) {
        self.anim_reset = reset;
        self.anim_index = index;
        self.anim_delay = 0;
    }

    /// `UpdateObjAnim 07:DC8F`：delay 非零时递减并在非零时返回；归零（或本来为零）
    /// 时写入本次 handler 的帧延迟 A，取 `ObjectAnimIndexTbl[animIndex]`；遇到 0xFF
    /// 则回到 `animResetIndex` 重取（等价于旧 `SetSamusAnim` 只改 reset，旧动画
    /// 排空到尾帧才切换；`SetSamusNextAnim` 直接同时写 index/reset）。
    fn advance_animation_sequence(&mut self, frame_delay: u8) {
        if self.anim_delay != 0 {
            self.anim_delay -= 1;
            if self.anim_delay != 0 {
                return;
            }
        }
        self.anim_delay = frame_delay;
        let table = assets::obj_anim_index_tbl();
        let mut index = self.anim_index;
        loop {
            let Some(&frame) = table.get(usize::from(index)) else {
                return;
            };
            if frame != 255 {
                self.anim_frame = frame;
                self.anim_index = index.wrapping_add(1);
                return;
            }
            index = self.anim_reset;
        }
    }

    /// 旧 `SetSamusAnim`（07:CF6B）：重置点与当前索引同设、延迟清零，
    /// 下一次 `UpdateObjAnim` 立即取新动画首帧（`animIndex` 起点 = `animResetIndex`）。
    fn set_samus_anim(&mut self, reset: u8) {
        self.anim_reset = reset;
        self.anim_index = reset;
        self.anim_delay = 0;
    }

    fn set_jump_animation(&mut self, reset: u8) {
        self.anim_reset = reset;
        self.anim_index = reset.wrapping_sub(1);
        self.anim_delay = 4;
    }

    /// 电梯启动（旧 `elev_idle` 触发）：进入 `Elevator` 动作并清除运动量。
    /// 旧 `ElevatorIdle 07:D7D1` 同时 `SetSamusAnim(ObjAnim_SamusFront)`：
    /// 乘梯全程用正面站姿（与开场 SamusIntro 同款），按上/方向键不改变动作。
    pub fn begin_elevator_ride(&mut self) {
        self.action = PlayerAction::Elevator;
        self.stop_vertical_movement();
        self.velocity_x = Fixed::ZERO;
        self.accel_x = 0;
        self.subpixel_x = 0;
        self.subpixel_y = 0;
        self.on_elevator = true;
        self.physics_active = true;
        self.reset_modern_state();
        self.set_samus_anim(ANIM_FRONT);
    }

    /// 电梯到站（旧 `elev_stop` 的 `set_samus_stand`）：恢复可操控站立姿态，
    /// 清水平/纵向运动量并按按住 UP 选上指姿态（`AimingUp` 或 `Standing`）。
    pub fn finish_elevator_ride(&mut self, held: &Buttons) {
        self.stop_vertical_movement();
        self.velocity_x = Fixed::ZERO;
        self.accel_x = 0;
        self.subpixel_x = 0;
        self.subpixel_y = 0;
        self.jump_displacement = 0;
        self.on_ground = true;
        self.physics_active = true;
        self.reset_modern_state();
        if held.up {
            self.action = PlayerAction::AimingUp;
            self.anim_reset = ANIM_POINT_UP;
        } else {
            self.action = PlayerAction::Standing;
            self.anim_reset = ANIM_STAND;
        }
    }

    /// 碰撞点可通行瓦的门通道语义采样：仅可通行瓦（tile>=160）写入
    /// 8px 对齐的水平碰撞检查；同时对每个查撞点写 door_data（旧 IsWalkableTile 语义）。
    /// 通行瓦：160→1、161→2、其余→0；撞到固实瓦清 0 并返回 false。
    ///
    /// 逐点环绕（旧 `CalculateFirstBGCollisionPoint` / `CalculateNextBGCollisionPoint`）：
    /// - 首点 Y = y - radius_y；借位（y < radius_y）时再 -0x0F（即 -16），竖滚房翻页；
    /// - 逐点 Y += 8；Y >= 240 时 Y += 15（mod 256），竖滚房（ScrollDir&2==0）翻页；
    ///   横滚房不翻页（同页 row 0/1）。
    /// - 竖滚房未写行（row 30/31，FCEUX 填充 0xFF）恒可通行。
    /// - 横滚房 x 边界穿越（`wrapped`）时基页取另一名表页（ToggleSamusHi）。
    fn check_move_horizontal_door(&mut self, x: u8, dist: u8, wrapped: bool, room: RoomCollision<'_>) -> bool {
        let horizontal = matches!(
            self.scroll.viewport.direction,
            ScrollDirection::Left | ScrollDirection::Right
        );
        let vertical = !horizontal;
        // 基页 = 玩家当前名表页（`Samus.hi`）；与激活页不同（本 tick 竖滚/横滚已翻页，
        // `apply_scroll_after_tick` 尚未同步）或横滚查撞点绕 x 边界时取另一页。
        let name_page_flip = self.name_table_page() != room.active_page;
        let base_flipped = name_page_flip ^ (wrapped && horizontal);
        let other_layout = room.other_layout.unwrap_or(room.layout);
        let y = (self.position.y & 255) as u8;
        let radius_y = self.collision_half_height();
        let check_x = x.wrapping_sub(dist);
        // 首点 Y：y - radius_y；借位（y < radius_y）时再 -0x0F 并竖滚翻页。
        let mut y_point = y.wrapping_sub(radius_y);
        let mut flipped = false;
        if y < radius_y {
            y_point = y_point.wrapping_sub(WRAP_OFFSET);
            if vertical {
                flipped = true;
            }
        }
        // 点数同 `GetNumBlocksToCheck`（以 y-radius_y 的余数计）。
        let (_, n) = horizontal_span_rows(y, radius_y);
        for _ in 0..n {
            // 基页由 `base_flipped` 决定，逐点 Y 环绕翻页与之异或（不可只按 `flipped`
            // 选择，否则基页已是另一页时回到本页会读错页：f3043 基页 = Samus.hi 1，
            // 末点环绕后应读页 0 的 0x600D=01）。
            let layout = if base_flipped ^ flipped {
                other_layout
            } else {
                room.layout
            };
            let row = u16::from(y_point >> 3);
            let Some(tile) = tile_at(layout, u16::from(check_x >> 3), row) else {
                // 原版 RoomRAM 的行 30/31 不被 DrawRoom 写入，FCEUX 启动填充 0xFF
                // （实测 $63C0-$63FF / $67C0-$67FF 两页恒为 0xFF）→ 可通行。
                self.door_data = 0;
                y_point = advance_horizontal_point(y_point, vertical, &mut flipped);
                continue;
            };
            if tile < 160 {
                self.door_data = 0;
                return false;
            }
            self.door_data = match tile {
                160 => 1,
                161 => 2,
                _ => 0,
            };
            y_point = advance_horizontal_point(y_point, vertical, &mut flipped);
        }
        true
    }

    pub fn reset_to_new_life(&mut self) {
        let rules = self.modern_rules;
        let input = self.modern_input;
        *self = Self::new_ready();
        self.modern_rules = rules;
        self.modern_input = input;
    }

    /// 设置/清除剧情逃逸无敌（由 Sim 按 Tourian EndTimer/MB 状态同步）。
    pub fn set_story_invulnerable(&mut self, invulnerable: bool) {
        self.story_invulnerable = invulnerable;
    }

    /// 设置语义能量（契约 `provisions.health` 边界写入；0..=9999，越界夹取）。
    pub fn set_energy(&mut self, energy: u16) {
        self.health = Health {
            energy: energy.min(9999),
        };
        self.low_health_beep = self.health.energy < LOW_HEALTH_BEEP_THRESHOLD;
    }

    /// 已获得能量罐数（0..=6）。
    #[must_use]
    pub fn energy_tank_count(&self) -> u8 {
        self.energy_tank_count
    }

    /// 设置能量罐数（越界夹到 0..=6）。
    pub fn set_energy_tank_count(&mut self, count: u8) {
        self.energy_tank_count = count.min(6);
    }

    /// 获得一个能量罐：罐数不足 6 时加一，并回满当前罐数对应的生命。
    pub fn collect_energy_tank(&mut self) {
        if self.energy_tank_count < 6 {
            self.energy_tank_count += 1;
        }
        let full_health = 999 + 1000 * u16::from(self.energy_tank_count);
        self.set_energy(full_health);
    }

    /// 按语义 BCD 增量回血，遵循原版逐字节 BCD 加与能量罐上限。
    ///
    /// `amount_bcd` 为 BCD 编码的增量（如小能量 0x0050、大能量 0x0200）；
    /// 低字节 BCD 加的进位进入高字节低半字节，高字节的进位丢弃；超过满血上限时
    /// 回落为 `(999 + 1000×tank_count)` 对应的满血值。
    pub fn add_health_bcd(&mut self, amount_bcd: u16) {
        let health_bcd = energy_to_bcd(self.health.energy);
        let (low, carry) = bcd_add((health_bcd & 255) as u8, (amount_bcd & 255) as u8, false);
        let (high, _) = bcd_add((health_bcd >> 8) as u8, (amount_bcd >> 8) as u8, carry);
        let max_high = (self.energy_tank_count << 4) | 15;
        let (high, low) = if max_high >= high {
            (high, low)
        } else {
            (max_high & 249, 153)
        };
        let result = bcd_to_energy(u16::from(low) | (u16::from(high) << 8));
        self.set_energy(result);
    }

    /// 增加当前导弹与上限（各饱和到 255；不扣当前弹）。
    pub fn add_to_max_missiles(&mut self, amount: u8) {
        self.missiles = self.missiles.saturating_add(amount);
        self.max_missiles = self.max_missiles.saturating_add(amount);
    }

    /// 设置能力集合（契约 `provisions.gear` 由边界按 ROM gear 位映射后写入）。
    pub fn set_abilities(&mut self, abilities: AbilitySet) {
        self.abilities = abilities;
    }

    /// 由语义能力集合导出旧 `$6878` gear 原始字节（契约投影/`provisions` 边界的唯一映射）。
    ///
    /// 位序（ROM gear）：BOMBS=1、HIGH_JUMP=2、LONG_BEAM=4、SCREW_ATTACK=8、
    /// MORPH_BALL=16、VARIA_SUIT=32、WAVE_BEAM=64、ICE_BEAM=128；
    /// `MISSILES` 无 gear 位，不映射（由 `missiles`/`max_missiles` 表达）。
    pub fn gear_from_abilities(&self) -> u8 {
        let mut gear = 0u8;
        let mapping = [
            (AbilitySet::BOMBS, 1u8),
            (AbilitySet::HIGH_JUMP, 2),
            (AbilitySet::LONG_BEAM, 4),
            (AbilitySet::SCREW_ATTACK, 8),
            (AbilitySet::MORPH_BALL, 16),
            (AbilitySet::VARIA_SUIT, 32),
            (AbilitySet::WAVE_BEAM, 64),
            (AbilitySet::ICE_BEAM, 128),
        ];
        for (ability, bit) in mapping {
            if self.abilities.has(ability) {
                gear |= bit;
            }
        }
        gear
    }

    /// 设置导弹数量（契约 `provisions.missiles` 边界写入）。
    pub fn set_missiles(&mut self, missiles: u8) {
        self.missiles = missiles;
    }

    /// 设置最大导弹数量（契约 `provisions.max_missiles` 边界写入）。
    pub fn set_max_missiles(&mut self, max_missiles: u8) {
        self.max_missiles = max_missiles;
    }

    /// 设置导弹模式（契约 `provisions.missile_mode` 边界写入）。
    pub fn set_missile_mode(&mut self, missile_mode: bool) {
        self.missile_mode = missile_mode;
    }

    /// 推进一个 tick，返回该 tick 的事件与开火/放炸弹请求。
    pub fn tick(&mut self, intent: &InputIntent, layout: &RoomLayout) -> PlayerTick {
        self.tick_with_room(
            intent,
            RoomCollision {
                layout,
                other_layout: None,
                active_page: 0,
                scroll_up_layout: None,
                scroll_down_layout: None,
                elevator: None,
            },
        )
    }

    /// 带另一显示页布局的 tick（`Sim` 横向滚动房间碰撞使用）。
    pub fn tick_with_other_layout(
        &mut self,
        intent: &InputIntent,
        layout: &RoomLayout,
        other_layout: Option<&RoomLayout>,
        active_page: u8,
    ) -> PlayerTick {
        self.tick_with_room(
            intent,
            RoomCollision {
                layout,
                other_layout,
                active_page,
                scroll_up_layout: None,
                scroll_down_layout: None,
                elevator: None,
            },
        )
    }

    /// 带竖向滚动候选邻房布局的 tick：若本 tick 竖向移动新触发换房
    /// （`pending_room` 由无到有），同 tick 后续碰撞改用对应邻房布局。
    /// Sim 在玩家位于竖滚边界（`scroll_y==0` 且 y 达 `SCROLL_UP/DOWN_EDGE`）时预加载。
    pub fn tick_with_other_layout_and_scroll(
        &mut self,
        intent: &InputIntent,
        layout: &RoomLayout,
        other_layout: Option<&RoomLayout>,
        active_page: u8,
        scroll_up_layout: Option<&RoomLayout>,
        scroll_down_layout: Option<&RoomLayout>,
    ) -> PlayerTick {
        self.tick_with_other_layout_scroll_and_elevator(
            intent,
            layout,
            other_layout,
            active_page,
            scroll_up_layout,
            scroll_down_layout,
            None,
        )
    }

    /// 同 `tick_with_other_layout_and_scroll`，并带本 tick 的电梯实体面
    /// （旧 `SamusCollisionWithSolidEntities 07:D976` 电梯段；`Sim` 使用）。
    pub fn tick_with_other_layout_scroll_and_elevator(
        &mut self,
        intent: &InputIntent,
        layout: &RoomLayout,
        other_layout: Option<&RoomLayout>,
        active_page: u8,
        scroll_up_layout: Option<&RoomLayout>,
        scroll_down_layout: Option<&RoomLayout>,
        elevator: Option<ElevatorSolid>,
    ) -> PlayerTick {
        self.tick_with_room(
            intent,
            RoomCollision {
                layout,
                other_layout,
                active_page,
                scroll_up_layout,
                scroll_down_layout,
                elevator,
            },
        )
    }

    /// 竖向滚动触发换房后，把本 tick 后续碰撞所用的房间布局切到邻房。
    /// NES 目标页 = `GetNameTableAtScrollDir 07:EB85` = `(PPUCTRL_ZP ^ ScrollDir) & 1`；
    /// 竖滚时该页等于活动页，`finish_room_load` 随后用 `install_loaded_neighbor`
    /// 交换两页内容，等价于 `layout=new, other_layout=Some(old), active_page=target_page`。
    fn room_after_vertical_scroll<'a>(&self, room: RoomCollision<'a>, new_layout: &'a RoomLayout) -> RoomCollision<'a> {
        let target_page = (self.scroll.runtime.display_page ^ self.scroll.viewport.direction.code()) & 1;
        if target_page == room.active_page || target_page == self.name_table_page() {
            RoomCollision {
                layout: new_layout,
                other_layout: Some(room.layout),
                active_page: target_page,
                scroll_up_layout: room.scroll_up_layout,
                scroll_down_layout: room.scroll_down_layout,
                elevator: room.elevator,
            }
        } else {
            room
        }
    }

    fn tick_with_room(&mut self, intent: &InputIntent, room: RoomCollision<'_>) -> PlayerTick {
        let mut out = PlayerTick::default();
        self.suppress_invincibility_blink = false;
        self.footstep_requested = false;
        self.walk_sound_requested = false;
        self.jump_sound_requested = false;
        self.lava_sound_requested = false;
        if self.action.is_dead_like() {
            self.tick_death();
            self.apply_anim_frame_radii();
            return out;
        }
        let held = &intent.held;
        if !self.physics_active {
            if !has_control_input(held) {
                return out;
            }
            self.physics_active = true;
        }
        if !self.modern_rules.crouch_active() {
            // 规则关闭时不保留现代瞬态（防御性复位，不影响 NES 路径）。
            if self.modern_pose == ModernPose::Crouching {
                self.reset_modern_state();
            }
        } else if self.modern_pose == ModernPose::Crouching {
            self.tick_modern_crouch(intent, room, &mut out);
            out.events.extend(std::mem::take(&mut self.lava_events));
            self.apply_anim_frame_radii();
            return out;
        } else if self.accel_y == 0
            && matches!(self.action, PlayerAction::Standing | PlayerAction::AimingUp)
            && intent.changed.down
            && (self.diagonal_aim_state == DiagonalAim::None || self.modern_aim == ModernAim::DiagonalDown)
        {
            self.enter_modern_crouch(room);
            // 进入下蹲的同一帧也处理开火边沿（MZM `SamusStanding` 先判
            // `hasNewProjectile` 返回 `SPOSE_SHOOTING_AND_CROUCHING`）。
            if fire_triggered(intent) {
                out.fire = Some(FireRequest {
                    direction: FireDirection::Forwards,
                    facing: self.facing,
                    origin: self.layout_position(),
                });
                self.anim_index = ANIM_STAND_FIRE;
                self.anim_delay = 0;
            }
            out.events.extend(std::mem::take(&mut self.lava_events));
            self.apply_anim_frame_radii();
            return out;
        }
        match self.action {
            PlayerAction::Standing => self.tick_standing(intent, room, &mut out),
            PlayerAction::Running => self.tick_running(intent, room, &mut out),
            PlayerAction::Jumping | PlayerAction::JumpingAimingUp => self.tick_jumping(intent, room, &mut out),
            PlayerAction::Rolling => self.tick_rolling(intent, room, &mut out),
            PlayerAction::AimingUp => self.tick_aiming_up(intent, room, &mut out),
            PlayerAction::Elevator => {
                // 旧 `SamusElevator 07:D423`：电梯移动/居中/滚动相位只在奇数 FrameCount
                // 帧调 `AnimDrawObject`→`UpdateObjAnim`（其余相位每帧）。乘梯期间动作
                // 固定 `Elevator`，任何方向键/开火输入都不改姿态（仅到站按 up 才上指）。
                if self.frame_count & 1 == 1 {
                    self.advance_animation_sequence(1);
                }
            }
            PlayerAction::EnteringDoor | PlayerAction::Dead | PlayerAction::Exploding => {}
        }
        out.events.extend(std::mem::take(&mut self.lava_events));
        self.apply_anim_frame_radii();
        out
    }

    /// `ObjDrawFrame 07:DE4A`：每帧末把当前动画帧数据第六字节 radiusY 写回
    /// `Objects.0.radiusY`（帧号 >= 252 的控制码不写半径）。Samus 的弓身滚球
    /// 序列 `Run0`(15)→`Salto0`(15)→`Roll0`(8) 约 8 帧后才把半径缩到 8。
    fn apply_anim_frame_radii(&mut self) {
        if let Some(radius_y) = assets::obj_frame_radius_y(self.anim_frame) {
            self.radius_y = radius_y;
        }
    }

    // ---- 动作处理（旧 handler 纯语义重建） ----

    fn tick_standing(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let change = &intent.changed;
        // MZM `SamusStanding`：每帧递减 `timer`（站起后的短时窗口内不立刻正上瞄准）。
        if self.modern_crouch_timer != 0 {
            self.modern_crouch_timer -= 1;
        }
        let modern_aim_active = self.modern_rules.diagonal_aim_active();
        if modern_aim_active {
            let (aim, state) = resolve_modern_aim(
                AimPose::Standing,
                held.up,
                held.down,
                false,
                self.modern_input.diagonal_aim,
                self.modern_aim,
                self.diagonal_aim_state,
                self.modern_crouch_timer,
            );
            self.modern_aim = aim;
            self.diagonal_aim_state = state;
        } else {
            self.modern_aim = ModernAim::Forward;
        }
        let up_aim = if modern_aim_active {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        if has_control_input(held) {
            self.set_stand_pose();
            self.update_facing(held);
            let moving = held.left || held.right;
            // 旧 `SamusStand`：首部 `set_samus_stand_no_footstep` 在 `held.up` 时即置
            // status=4（AimingUp，即使无 `changed.up` 边沿）；`held&(DOWN|LEFT|RIGHT)`
            // 非 0 时掩码覆盖（DOWN 且不能滚 → 尾派发失败回 Standing）。
            // ROM 07:CC36 `SamusStand`：DOWN 无条件把目标 status 置 3（Rolling），
            // 是否保留由物理后尾 `SetSamusRoll`（07:D0B5）按 `MORPH && accel_y==0`
            // 判定；目标选择阶段不得预判 `can_enter_roll()`，否则落地帧会晚 1 帧。
            // 现代规则关闭 NES 的「按住 down 直接滚球」路径：开启后只有蹲姿再按 down 且持有
            // 变形球才变形（`changed.down` 边沿进入下蹲由 `tick_with_room` 入口处理）。
            let down_roll = held.down && !self.modern_rules.enabled;
            let target = if moving {
                PlayerAction::Running
            } else if down_roll {
                PlayerAction::Rolling
            } else if up_aim {
                PlayerAction::AimingUp
            } else {
                PlayerAction::Standing
            };
            let jump = change.jump;
            if fire_triggered(intent) {
                let direction = if modern_aim_active {
                    fire_direction_for_aim(self.modern_aim)
                } else if held.up {
                    FireDirection::Upwards
                } else {
                    FireDirection::Forwards
                };
                out.fire = Some(FireRequest {
                    direction,
                    facing: self.facing,
                    origin: self.layout_position(),
                });
                // 旧 `FireSamusProjectile` / `FireSamusProjectileUpwards` 尾
                // `SetSamusNextAnim(ObjAnim_SamusStandFire=9 / ObjAnim_SamusPntUpFire=38)`：
                // `animIndex` 置开火帧动画、`animDelay=0`（随后 `SetSamusData(4)` 立即取帧）。
                self.anim_index = if up_aim { ANIM_POINT_UP_FIRE } else { ANIM_STAND_FIRE };
                self.anim_delay = 0;
            }
            // 旧 `SamusStand` 在状态分派（SetSamusRun/Jump/Roll）前调用
            // `SetSamusData(4)` → UpdateObjAnim(4)。
            self.advance_animation_sequence(4);
            if jump {
                self.action = PlayerAction::Jumping;
            } else {
                self.action = target;
            }
            // 物理在旧 handler 末尾 `JumpEngine` 之前执行（SetSamusData→LavaAndMoveCheck→
            // SamusMoveHorizontally）：`CheckStopHorzMvmt 07:E365` 在横向被墙挡住且
            // accel_y==0、status!=Roll 时 `jmp SetSamusStand` 把状态改回 Standing（例如
            // 受击无敌帧的水平击退被墙挡住）。旧 `SamusStand` 尾按读回的 `status` 走
            // JumpEngine，因此状态被改回后起跳请求自然取消（12-27 探针 f1060 实测）。
            self.step_physics(held, room);
            if jump {
                if self.action == PlayerAction::Jumping {
                    self.jump_sound_requested = true;
                    out.events.push(PlayerEvent::Jumped);
                    self.apply_jump_velocity();
                    self.action = PlayerAction::Jumping;
                }
            } else {
                match self.action {
                    PlayerAction::Running => {
                        self.set_run_pose();
                        self.action = PlayerAction::Running;
                    }
                    PlayerAction::Rolling => {
                        // 旧 `SamusStand` 尾 `JumpEngine` → `SetSamusRoll`（`07:D0B5`）：
                        // 必须物理后 `SamusAccelY == 0` 才保留滚球；否则 `status=0`（Standing）。
                        if self.can_enter_roll() {
                            self.set_roll_pose();
                        } else {
                            self.action = PlayerAction::Standing;
                            self.anim_reset = ANIM_STAND;
                        }
                    }
                    PlayerAction::AimingUp => self.set_aiming_pose(),
                    _ => {
                        self.action = PlayerAction::Standing;
                        self.anim_reset = ANIM_STAND;
                    }
                }
            }
        } else {
            self.advance_animation_sequence(4);
            self.step_physics(held, room);
        }
    }

    /// 进入现代下蹲（瞬态姿态）：清空水平速度并推进一帧物理。
    /// `diagonal_aim_state` 不在此清除（由瞄准状态机按 diag 键松开/ Morph 清零）。
    fn enter_modern_crouch(&mut self, room: RoomCollision<'_>) {
        self.modern_pose = ModernPose::Crouching;
        self.modern_crouch_timer = 0;
        self.modern_aim = ModernAim::Forward;
        self.set_stand_pose();
        self.advance_animation_sequence(4);
        // 蹲姿中心下移 4px（脚底不动：底 y+11 = 站姿底 y+15）。
        self.position.y += i32::from(CROUCH_CENTER_SHIFT);
        self.step_physics(&Buttons::none(), room);
    }

    /// 从下蹲站起（按上站起或计时站起）：保持面向输入并执行一帧站立物理。
    fn stand_from_crouch(&mut self, held: &Buttons, room: RoomCollision<'_>) {
        // 中心回到站立位置（顶 y-15、底 y+15）。
        self.position.y -= i32::from(CROUCH_CENTER_SHIFT);
        self.modern_pose = ModernPose::Standing;
        // MZM `SamusSetPose(SPOSE_STANDING)`：前 pose 为 CROUCHING / SHOOTING_AND_CROUCHING
        // 时置 `timer=6`（`refs/mzm/src/samus.c:2240-2247`），站起后 6 帧内不立刻正上瞄准；
        // `SamusStanding` 每帧先递减（`:4100-4101`）再 `SamusAimCannon`（`:3034`）。
        self.modern_crouch_timer = 6;
        let modern_aim_active = self.modern_rules.diagonal_aim_active();
        if modern_aim_active {
            let (aim, state) = resolve_modern_aim(
                AimPose::Standing,
                held.up,
                held.down,
                false,
                self.modern_input.diagonal_aim,
                self.modern_aim,
                self.diagonal_aim_state,
                self.modern_crouch_timer,
            );
            self.modern_aim = aim;
            self.diagonal_aim_state = state;
        } else {
            self.modern_aim = ModernAim::Forward;
        }
        let up_aim = if modern_aim_active {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        if up_aim {
            self.set_aiming_pose();
        } else {
            self.set_stand_pose();
        }
        self.advance_animation_sequence(4);
        self.step_physics(held, room);
    }

    /// 现代下蹲状态机（MZM `SamusCrouching` 语义，见 spec §4.3）。
    /// 顺序：跳跃 → 站起 → 变形 → 瞄准 → 开火 → 转向 → 站起计时。
    fn tick_modern_crouch(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let change = &intent.changed;
        // 净空按站立中心（蹲姿中心上移 4px）+ 站立盒顶行几何重叠检查（不走 NES 8px 对齐门）。
        let standing_y = self.position.y - i32::from(CROUCH_CENTER_SHIFT);
        let blocked = self.modern_standing_clearance_blocked(room, standing_y);

        // 1. 蹲跳：上方净空才起跳。
        if change.jump && !blocked {
            self.position.y = standing_y;
            self.modern_pose = ModernPose::Standing;
            self.modern_aim = ModernAim::Forward;
            self.modern_crouch_timer = 0;
            self.set_stand_pose();
            self.advance_animation_sequence(4);
            self.action = PlayerAction::Jumping;
            self.step_physics(&Buttons::none(), room);
            if self.action == PlayerAction::Jumping {
                self.jump_sound_requested = true;
                out.events.push(PlayerEvent::Jumped);
                self.apply_jump_velocity();
                self.action = PlayerAction::Jumping;
            }
            return;
        }

        // 2. 站起：上按边沿 + 上方净空 + 未被斜下锁定。
        if change.up
            && !blocked
            && (self.diagonal_aim_state == DiagonalAim::None || self.modern_aim == ModernAim::DiagonalUp)
        {
            self.stand_from_crouch(held, room);
            return;
        }

        // 3. 变形：下按边沿 + Morph 能力 + 未被斜上锁定。
        if change.down
            && self.abilities.has(AbilitySet::MORPH_BALL)
            && (self.diagonal_aim_state == DiagonalAim::None || self.modern_aim == ModernAim::DiagonalDown)
        {
            self.position.y = standing_y;
            self.modern_pose = ModernPose::Standing;
            self.modern_aim = ModernAim::Forward;
            self.modern_crouch_timer = 0;
            self.advance_animation_sequence(4);
            self.action = PlayerAction::Rolling;
            self.step_physics(&Buttons::none(), room);
            if self.can_enter_roll() {
                self.set_roll_pose();
            } else {
                self.action = PlayerAction::Standing;
                self.anim_reset = ANIM_STAND;
            }
            return;
        }

        // 4. 瞄准：按 `resolve_modern_aim` 的 Crouching 行更新（禁正上；diag 键按住时
        //    允许斜向；无 diag 时统一 Forward）。
        let modern_aim_active = self.modern_rules.diagonal_aim_active();
        if modern_aim_active {
            let (aim, state) = resolve_modern_aim(
                AimPose::Crouching,
                held.up,
                held.down,
                false,
                self.modern_input.diagonal_aim,
                self.modern_aim,
                self.diagonal_aim_state,
                self.modern_crouch_timer,
            );
            self.modern_aim = aim;
            self.diagonal_aim_state = state;
        } else {
            self.modern_aim = ModernAim::Forward;
        }

        // 5. 开火：按当前 `ModernAim` 映射方向。
        if fire_triggered(intent) {
            let direction = if modern_aim_active {
                fire_direction_for_aim(self.modern_aim)
            } else {
                FireDirection::Forwards
            };
            out.fire = Some(FireRequest {
                direction,
                facing: self.facing,
                origin: self.layout_position(),
            });
            self.anim_index = ANIM_STAND_FIRE;
            self.anim_delay = 0;
        }

        // 6. 转向：反向键翻转面向并保持下蹲；MZM `SamusTurningAroundAndCrouching` 不改
        //    `timer`（不重置也不递增），转向这一 tick 跳过站起计时。
        let turned = if held.right && self.facing == Facing::Left {
            self.facing = Facing::Right;
            true
        } else if held.left && self.facing == Facing::Right {
            self.facing = Facing::Left;
            true
        } else {
            false
        };

        // 7. 站起计时：按住面向前进方向且上方净空时递增，>5 的下一个检查帧站起；
        //    天花阻挡不递增，未按面向前进方向清零。
        let forward_held = match self.facing {
            Facing::Right => held.right,
            Facing::Left => held.left,
        };
        if !turned {
            if forward_held {
                if !blocked {
                    if self.modern_crouch_timer > 5 {
                        self.stand_from_crouch(held, room);
                        return;
                    }
                    self.modern_crouch_timer += 1;
                }
            } else {
                self.modern_crouch_timer = 0;
            }
        }

        self.advance_animation_sequence(4);
        self.step_physics(&Buttons::none(), room);
    }

    fn tick_running(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        if self.accel_y != 0 {
            self.tick_running_air(intent, room, out);
        } else {
            self.tick_running_ground(intent, room, out);
        }
    }

    fn tick_running_ground(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let change = &intent.changed;
        let modern_aim_active = self.modern_rules.diagonal_aim_active();
        if modern_aim_active {
            let (aim, state) = resolve_modern_aim(
                AimPose::Running,
                held.up,
                held.down,
                false,
                self.modern_input.diagonal_aim,
                self.modern_aim,
                self.diagonal_aim_state,
                self.modern_crouch_timer,
            );
            self.modern_aim = aim;
            self.diagonal_aim_state = state;
        } else {
            self.modern_aim = ModernAim::Forward;
        }
        let up_aim = if modern_aim_active {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        self.accel_x = match self.facing {
            Facing::Right => RUN_ACCEL,
            Facing::Left => -RUN_ACCEL,
        };
        let wanted_anim = if up_aim { ANIM_RUN_POINT_UP } else { ANIM_RUN };
        if wanted_anim != self.anim_reset {
            // 旧 `SamusRun_SetAnim`：`jsr SetSamusAnim`（reset=index、delay=0）后
            // 本 tick 仅走物理（3 帧延迟语义）。
            self.set_samus_anim(wanted_anim);
            self.step_physics(held, room);
            self.advance_animation_sequence(3);
            return;
        }
        // 旧 `SamusRun` 地面径：动画切换已早返回后，先 `walk_sound_tick`，
        // 再处理跳跃/开火/停步/转身；停步帧本拍仍递减，转身帧在本拍递减后重载 9。
        self.walk_sound_delay = self.walk_sound_delay.wrapping_sub(1);
        if self.walk_sound_delay == 0 {
            self.walk_sound_delay = 9;
            self.walk_sound_requested = true;
        }
        if change.jump {
            // 跑跳：无 `player_jumped` 事件，动作保持 Running。
            // 旧 `SetSamusJump` 后跳 `SetSamusData_3FrameAnimDelay`：UpdateObjAnim(3)
            // 将 delay=4 递减为 3 且本 tick 不切帧。
            self.jump_sound_requested = true;
            self.apply_jump_velocity();
            self.max_speed_source = MAX_SPEED_AIR;
            self.action = PlayerAction::Running;
            self.step_physics(held, room);
            self.advance_animation_sequence(3);
            return;
        }
        if fire_triggered(intent) {
            let direction = if modern_aim_active {
                fire_direction_for_aim(self.modern_aim)
            } else if held.up {
                FireDirection::Upwards
            } else {
                FireDirection::Forwards
            };
            out.fire = Some(FireRequest {
                direction,
                facing: self.facing,
                origin: self.layout_position(),
            });
            // 旧 `SamusRun_Fire 07:CDD7`：非上指时 `FireSamusProjectileForwards`
            // 先置 `animIndex=StandFire(9)`、`animDelay=0`，随后 `SamusRun_Fire` 直接写
            // `animIndex=ObjAnim_SamusRunFire(34)`。上指时 `FireSamusProjectileUpwards`
            // 对 `Samus.status==sa_Run(1)` 直接 `rts`（`prg7_engine.asm:3952-3961`），
            // 不改动画；此处 `animIndex` 仍是进入开火前的相位。上指再按
            // `(animIndex-animResetIndex)&3` 查 `RunPntUpFire3/1/2/3` 表（`07:CDF6`）。
            if up_aim {
                let phase = self.anim_index.wrapping_sub(self.anim_reset) & 3;
                self.anim_index = ANIM_RUN_POINT_UP_FIRE_TABLE[usize::from(phase)];
                self.anim_delay = 0;
            } else {
                self.anim_index = ANIM_RUN_FIRE;
                self.anim_delay = 0;
            }
        }
        if !(held.left || held.right) {
            // 旧 `SamusRun` → `SetSamusStand_NoFootstep`：停步不播脚步音（本拍 walk tick 已执行）。
            self.settle_to_stand(held, false);
            self.step_physics(held, room);
            self.advance_animation_sequence(3);
            return;
        }
        let new_facing = if held.right { Facing::Right } else { Facing::Left };
        if new_facing != self.facing {
            self.facing = new_facing;
            self.set_run_pose();
        }
        self.step_physics(held, room);
        self.advance_animation_sequence(3);
    }

    fn tick_running_air(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let modern_air = self.modern_air_aim(held);
        let pointing_up = if modern_air {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        // 空中径动画：下落/上升/变高跳截止，再 run→jump 动画切换（仅空中径）。
        if !self.velocity_y.is_negative() {
            if self.jump_displacement < 24 {
                self.anim_reset = ANIM_JUMP;
            }
        } else if self.jump_displacement >= 24 {
            // `SamusRun 07:CCDD-CCE5`：animResetIndex == ObjAnim_SamusJumpFire 时跳过写 Salto
            // （空中开火那一拍之后仍保留 JumpFire，否则会提前转 Salto 并跳过空中转向）。
            if self.anim_reset != ANIM_JUMP_FIRE {
                self.anim_reset = ANIM_SALTO;
            }
            if self.jump_displacement >= VARIABLE_JUMP_THRESHOLD {
                if pointing_up {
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
        // 旧 `SamusRun 07:CD0E-07:CD40`：岩浆中空中按跳跃可再跳（`SetSamusJump` +
        // `SamusHorzSpeedMax=$12` + `SetSamusData(3)`；D4 保真保留原版 quirk）。
        if self.in_lava && intent.changed.jump {
            self.jump_sound_requested = true;
            self.apply_jump_velocity();
            self.max_speed_source = MAX_SPEED_AIR;
            self.step_physics(held, room);
            self.advance_animation_sequence(3);
            return;
        }
        // 空中水平移动控制（旧 `SamusRun_CheckHorzMovementMidair`）：
        // 按方向键先设 accel（`SetSamusRunAccel`）；仍在 Salto 动画时只设 accel，
        // 不改朝向/动画（`cmp #ObjAnim_SamusSalto; beq exit`）；否则写 `SamusDir`
        // 并把动画切到 `ObjAnim_SamusJump`（`Table06+1,x`）。
        let pressed = if held.right {
            Some(Facing::Right)
        } else if held.left {
            Some(Facing::Left)
        } else {
            None
        };
        if let Some(facing) = pressed {
            self.accel_x = match facing {
                Facing::Right => RUN_ACCEL,
                Facing::Left => -RUN_ACCEL,
            };
            if self.anim_reset != ANIM_SALTO {
                self.facing = facing;
                // 旧 `SamusRun_CheckHorzMovementMidair`：`stx SamusDir; lda
                // Table06+1,x; jmp SetSamusAnim`（reset=index=Jump、delay=0）。
                self.set_samus_anim(ANIM_JUMP);
            }
        } else if self.anim_reset == ANIM_JUMP && self.accel_y != 0 && self.accel_y >= 0 {
            self.accel_x = 0;
            self.velocity_x.clear();
        }
        if fire_triggered(intent) {
            // 空中开火按动画位判定（`anim_reset_index==0x35`→向上），不读 held.up。
            // 现代空中瞄准开启时按当前 `ModernAim` 映射方向。
            let direction = if modern_air {
                fire_direction_for_aim(self.modern_aim)
            } else if self.anim_reset == ANIM_JUMP_POINT_UP {
                FireDirection::Upwards
            } else {
                FireDirection::Forwards
            };
            out.fire = Some(FireRequest {
                direction,
                facing: self.facing,
                origin: self.layout_position(),
            });
            // 旧 `SamusJump_CheckFire 07:D09C`：上指 → `FireSamusProjectileUpwards`
            // （`SetSamusNextAnim(ObjAnim_SamusJumpPntUpFire=52)`）；否则
            // `SetSamusAnim(ObjAnim_SamusJumpFire=32)`（reset=index=32、delay=0）。
            if direction == FireDirection::Upwards {
                self.anim_index = ANIM_JUMP_POINT_UP_FIRE;
                self.anim_delay = 0;
            } else {
                self.set_samus_anim(ANIM_JUMP_FIRE);
            }
        }
        self.step_physics(held, room);
        self.advance_animation_sequence(2);
    }

    fn tick_jumping(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let modern_air = self.modern_air_aim(held);
        let pointing_up = if modern_air {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        if self.action == PlayerAction::Jumping && pointing_up {
            self.action = PlayerAction::JumpingAimingUp;
            self.anim_reset = ANIM_JUMP_POINT_UP;
        }
        if self.velocity_y.is_negative() && self.jump_displacement >= VARIABLE_JUMP_THRESHOLD && !held.jump {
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
        if self.anim_reset == ANIM_JUMP_POINT_UP && self.action == PlayerAction::JumpingAimingUp {
            // 0x35 保持到落地（松 UP 不改变）。
        }
        if fire_triggered(intent) {
            let direction = if modern_air {
                fire_direction_for_aim(self.modern_aim)
            } else if self.anim_reset == ANIM_JUMP_POINT_UP {
                FireDirection::Upwards
            } else {
                FireDirection::Forwards
            };
            out.fire = Some(FireRequest {
                direction,
                facing: self.facing,
                origin: self.layout_position(),
            });
            // 旧 `SamusJump` → `jsr SamusJump_CheckFire`（07:D09C）：
            // 上指 → `SetSamusNextAnim(ObjAnim_SamusJumpPntUpFire=52)`；
            // 否则 `SetSamusAnim(ObjAnim_SamusJumpFire=32)`（reset=index=32、delay=0）。
            if direction == FireDirection::Upwards {
                self.anim_index = ANIM_JUMP_POINT_UP_FIRE;
                self.anim_delay = 0;
            } else {
                self.set_samus_anim(ANIM_JUMP_FIRE);
            }
        }
        // 旧 `SamusJump 07:D030-07:D03B`：在岩浆中按跳跃可再次起跳（`SetSamusJump`，
        // D4 保真保留原版 quirk），并跳过本拍的落地回站立判定。
        if self.in_lava && intent.changed.jump {
            self.jump_sound_requested = true;
            self.apply_jump_velocity();
        } else if self.accel_y == 0 {
            // 落地判据：上一 tick 的 accel_y 已归零 → 回站立/上指（落地后 q 状态不残留）。
            self.settle_to_stand(held, true);
        }
        self.step_physics(held, room);
        self.advance_animation_sequence(3);
    }

    fn tick_aiming_up(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let change = &intent.changed;
        if self.modern_crouch_timer != 0 {
            self.modern_crouch_timer -= 1;
        }
        let modern_aim_active = self.modern_rules.diagonal_aim_active();
        if modern_aim_active {
            let (aim, state) = resolve_modern_aim(
                AimPose::Standing,
                held.up,
                held.down,
                false,
                self.modern_input.diagonal_aim,
                self.modern_aim,
                self.diagonal_aim_state,
                self.modern_crouch_timer,
            );
            self.modern_aim = aim;
            self.diagonal_aim_state = state;
        } else {
            self.modern_aim = ModernAim::Forward;
        }
        let up_aim = if modern_aim_active {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        let mut target = if up_aim {
            PlayerAction::AimingUp
        } else {
            PlayerAction::Standing
        };
        // 旧 SamusPntUp：方向掩码 left/right/down（right 优先）。
        if held.right {
            self.facing = Facing::Right;
            target = PlayerAction::Running;
        } else if held.left {
            self.facing = Facing::Left;
            target = PlayerAction::Running;
        } else if held.down && !self.modern_rules.enabled {
            // 同 `SamusStand`：`SamusPntUp`（07:D198）尾经 `SetSamusRoll` 07:D0B5；
            // 先无条件置目标 Rolling，物理后由后置门 `can_enter_roll()` 决定。
            // 现代规则开启后地面 down 不再直接进入 NES 滚球（须先下蹲再按 down）。
            target = PlayerAction::Rolling;
        }
        let jump = change.jump;
        if fire_triggered(intent) {
            let direction = if modern_aim_active {
                fire_direction_for_aim(self.modern_aim)
            } else if held.up {
                FireDirection::Upwards
            } else {
                FireDirection::Forwards
            };
            out.fire = Some(FireRequest {
                direction,
                facing: self.facing,
                origin: self.layout_position(),
            });
            // 旧 `SamusPntUp` 火分支：上指 `SetSamusNextAnim(ObjAnim_SamusPntUpFire=38)`，
            // 否则 `SetSamusNextAnim(ObjAnim_SamusStandFire=9)`（delay=0）。
            self.anim_index = if up_aim { ANIM_POINT_UP_FIRE } else { ANIM_STAND_FIRE };
            self.anim_delay = 0;
        }
        if jump {
            target = if modern_aim_active && !up_aim {
                PlayerAction::Jumping
            } else {
                PlayerAction::JumpingAimingUp
            };
        }
        // 旧 `SamusPntUp 07:D198`：先 `SetSamusData(4)`，尾 `lda Samus.status; jsr JumpEngine`
        //（`refs/m1disasm/SRC/prg7_engine.asm:3737-3800`）。物理中撞墙
        // `CheckStopHorzMvmt → SetSamusStand` 会把 status 改回 0/4，因此这里按物理后的
        // `self.action` 分派而非 `target`（同 Standing 的起跳取消，BUG-116）。
        self.advance_animation_sequence(4);
        self.action = target;
        self.step_physics(held, room);
        match self.action {
            PlayerAction::Running => {
                self.set_run_pose();
                self.action = PlayerAction::Running;
            }
            PlayerAction::Rolling => {
                // `SamusPntUp` 尾同样经 `SetSamusRoll`：物理后 `accel_y == 0` 才保留滚球。
                if self.can_enter_roll() {
                    self.set_roll_pose();
                } else {
                    self.action = PlayerAction::Standing;
                    self.anim_reset = ANIM_STAND;
                }
            }
            PlayerAction::JumpingAimingUp => {
                self.jump_sound_requested = true;
                self.apply_jump_velocity();
                // 旧 SetSamusJumpPntUp：reset=JumpPntUp, index=reset-1, delay=4。
                self.set_jump_animation(ANIM_JUMP_POINT_UP);
                self.action = PlayerAction::JumpingAimingUp;
            }
            PlayerAction::AimingUp => self.set_aiming_pose(),
            _ => {
                if !held.up {
                    // 旧 SamusPntUp：UP 松开 → status=0；物理后在 JumpEngine 尾
                    // 走 SetSamusStand（清水平速度、站立动画）。
                    self.settle_to_stand(held, true);
                } else {
                    // UP 仍按但无法进入滚球（无 MORPH/空中）：旧 set_samus_roll 失败仅写 status=0。
                    self.action = PlayerAction::Standing;
                    self.anim_reset = ANIM_STAND;
                }
            }
        }
    }

    fn tick_rolling(&mut self, intent: &InputIntent, room: RoomCollision<'_>, out: &mut PlayerTick) {
        let held = &intent.held;
        let change = &intent.changed;
        // 起身：仅 `(changed.up || changed.jump) && !held.down` 时尝试（旧 `SamusRoll`：
        // 先 `radiusY += 8`（8→16）并保留到本 tick 物理链，帧末球/站帧重写回 8/15）。
        if (change.up || change.jump) && !held.down {
            self.radius_y = self.radius_y.wrapping_add(8);
            if self.check_move_up(room) {
                // 旧 `SamusRoll` 起身：`-$0B` 经 `ApplySpeedToPosition 07:FD8F` 施加到 y
                // （模 240 环绕；竖滚房越界翻页，横滚房越界整次位移失败）。
                self.apply_speed_to_position_y(-11);
                self.settle_to_stand(held, true);
                // 旧 SamusRoll 起身：SetSamusStand → dec animIndex (BUG) → anim delay 4。
                self.anim_index = self.anim_index.wrapping_sub(1);
                self.clear_vertical();
                self.step_physics(held, room);
                self.advance_animation_sequence(4);
                return;
            }
        }
        // 转向：仅 changed.right / changed.left（right 优先）。
        // 旧 `SamusRoll 07:D0E1` `Lx032`：`Joy1Change` 最低变化位 < DOWN（即右/左）时
        // `SetSamusAnim(ObjAnim_SamusRoll)`（reset=index=22、delay=0）→ 本 tick 立即
        // 切球帧（否则要等 `animIndex=19` 的 run 帧表走完才回滚球帧，迟 3 帧）。
        if change.right || change.left {
            if change.right {
                self.facing = Facing::Right;
            } else {
                self.facing = Facing::Left;
            }
            self.set_samus_anim(ANIM_ROLL);
        }
        self.accel_x = match self.facing {
            Facing::Right => RUN_ACCEL,
            Facing::Left => -RUN_ACCEL,
        };
        if !(held.left || held.right) {
            self.accel_x = 0;
            self.velocity_x.clear();
        }
        // 炸弹放置门只在 Rolling 路径求值（请求在物理前捕获）。
        if fire_triggered(intent)
            && self.abilities.has(AbilitySet::BOMBS)
            && self.velocity_y.int_byte() == 0
            && !self.on_elevator
        {
            out.place_bomb = Some(PlaceBombRequest {
                origin: self.layout_position(),
            });
        }
        self.step_physics(held, room);
        // 动作/动画已在进入滚球时置好（`set_roll_pose`）；物理撞墙时由
        // `step_physics` 的 Rolling 分支清横向保持 Rolling，此处不覆盖 action，
        // 否则会掩盖 Rolling/非 Rolling 的 `check_stop_horz_mvmt` 差异。
        // 旧 `ObjDrawFrame 07:DE4A` 每帧末按当前动画帧数据写回 radiusY：
        // 入球后 SamusRoll 的 Run0/Salto0 帧半径仍为 15，取到 Roll0 帧（约 8 帧后）
        // 才变 8，物理下一 tick 起用 8 下落。帧末写回在 `tick_with_room` 末尾统一做。
        self.advance_animation_sequence(2);
    }

    fn tick_death(&mut self) {
        match self.action {
            PlayerAction::Dead => {
                // 旧 `SamusDead 07:D41A`：`lda #$01; jmp SetSamusData` →
                // `UpdateObjAnim(1)`（`SamusExplode` 表 `[53, 0xFF]`，每帧写
                // `animFrame=53`、`animDelay=1`）→ `CheckHealthStatus`（死期
                // 仍递减 i-frame；受击帧跳过递减/闪烁）→ `ObjDrawFrame`
                // （place7 计数在 `apply_explode_draw`）。
                self.advance_animation_sequence(1);
                self.tick_invulnerability();
            }
            PlayerAction::Exploding => {
                // 旧 `SamusDead2 07:D41F`：每帧 `dec Samus.animDelay`。
                if self.death_frame_counter < DEATH_EXPLODING_FRAMES {
                    self.death_frame_counter += 1;
                }
                if self.death_frame_counter >= DEATH_EXPLODING_FRAMES {
                    self.death_complete = true;
                }
            }
            _ => {}
        }
    }

    /// 直接按 BCD 扣血（`SubtractHealth` 的 Metroid 吸附伤害路径）：不检查无敌帧、不设置
    /// 击退与无敌字段，但保留死亡判定、Varia 半伤与事件语义。
    pub fn apply_direct_health_change_bcd(&mut self, amount_bcd: u16) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        if self.action.is_dead_like() || self.story_invulnerable || amount_bcd == 0 {
            return events;
        }
        let old_energy = self.health.energy;
        let old_energy_bcd = energy_to_bcd(old_energy);
        let (old_low_byte, old_high_byte) = (old_energy_bcd as u8, (old_energy_bcd >> 8) as u8);
        let mut amount_low_byte = amount_bcd as u8;
        let mut amount_high_byte = (amount_bcd >> 8) as u8;
        if self.abilities.has(AbilitySet::VARIA_SUIT) {
            let carry = amount_high_byte & 1 != 0;
            amount_low_byte >>= 1;
            amount_high_byte >>= 1;
            if carry {
                amount_low_byte = 79u8.wrapping_add(amount_low_byte).wrapping_add(1);
            }
        }
        let (result_low_byte, borrow0) = bcd_sub(old_low_byte, amount_low_byte);
        let (result_high_byte, borrow1) = bcd_sub(old_high_byte, amount_high_byte.wrapping_add(u8::from(borrow0)));
        let zero_health = (result_low_byte & 240) == 0 && result_high_byte == 0;
        let dead = zero_health || borrow1;
        if dead {
            self.health.energy = 0;
            self.begin_samus_explode_death();
            if old_energy > 0 {
                events.push(PlayerEvent::Damaged {
                    health: Health { energy: 0 },
                });
            }
            events.push(PlayerEvent::Died);
        } else {
            let result_bcd = u16::from_le_bytes([result_low_byte, result_high_byte]);
            self.health.energy = bcd_to_energy(result_bcd);
            self.low_health_beep = self.health.energy < LOW_HEALTH_BEEP_THRESHOLD;
            events.push(PlayerEvent::Damaged { health: self.health });
        }
        events
    }

    /// 受击入口：BCD 扣血、无敌/击退/闪烁字段、判死（`R-DM`/`R-DT`）。
    pub fn apply_damage(&mut self, amount_bcd: u16, source: DamageSource) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        if self.action.is_dead_like()
            || self.story_invulnerable
            || self.invulnerable_frames > 0
            || self.hit_pending
            || amount_bcd == 0
        {
            return events;
        }
        let old_energy = self.health.energy;
        let old_energy_bcd = energy_to_bcd(old_energy);
        let (old_low_byte, old_high_byte) = (old_energy_bcd as u8, (old_energy_bcd >> 8) as u8);
        let mut amount_low_byte = amount_bcd as u8;
        let mut amount_high_byte = (amount_bcd >> 8) as u8;
        if self.abilities.has(AbilitySet::VARIA_SUIT) {
            // 旧 subtract_health 半伤：字节移位；低字节若高字节奇数则 0x4F+amount_low_byte+1。
            let carry = amount_high_byte & 1 != 0;
            amount_low_byte >>= 1;
            amount_high_byte >>= 1;
            if carry {
                amount_low_byte = 79u8.wrapping_add(amount_low_byte).wrapping_add(1);
            }
        }
        let (result_low_byte, borrow0) = bcd_sub(old_low_byte, amount_low_byte);
        let (result_high_byte, borrow1) = bcd_sub(old_high_byte, amount_high_byte.wrapping_add(u8::from(borrow0)));
        let zero_health = (result_low_byte & 240) == 0 && result_high_byte == 0;
        let dead = zero_health || borrow1;

        // 受击字段（旧 CheckHealthStatus 07:CDFA）：扣血当拍只记 `Samus.isHit`；
        // speedY=FD/accelY=38/无敌 50 帧/方向在下一拍物理开头应用（见 `hit_pending`）。
        self.hit_pending = true;
        match source {
            DamageSource::EnemyBody {
                same_column: _,
                from_left,
            } => {
                self.knockback_dir = Some(if from_left { Facing::Right } else { Facing::Left });
                self.knockback_flicker = true;
            }
            DamageSource::EnemyProjectile { from_left } => {
                self.knockback_dir = Some(if from_left { Facing::Left } else { Facing::Right });
                self.knockback_flicker = true;
            }
            DamageSource::SkreeProjectile { same_column, from_left } => {
                self.knockback_dir = if same_column {
                    None
                } else {
                    Some(if from_left { Facing::Right } else { Facing::Left })
                };
                // `UpdateSkreeProjectile 07:FBEC`（内部在 07:FC4A/07:FC4B 调 `KnockSamusBackIfCollided`）
                // 在 `CollisionDetection 07:F034` 之前写 0/1，随后 `CollisionDetection`
                // 开头把 `SamusKnockbackIsBomb($73)` 重置为 `$FF`；下一帧
                // `CheckHealthStatus 07:CDFA` 拷贝到 `$77`，bit7 置位 → 偶数帧隐藏 Samus
                //（闪烁）。与敌人本体/弹在 `CollisionDetection` 内碰撞后就地写 0/1 不同。
                self.knockback_flicker = true;
            }
        }
        if dead {
            self.health.energy = 0;
            self.begin_samus_explode_death();
            if old_energy > 0 {
                events.push(PlayerEvent::Damaged {
                    health: Health { energy: 0 },
                });
            }
            events.push(PlayerEvent::Died);
        } else {
            let result_bcd = u16::from_le_bytes([result_low_byte, result_high_byte]);
            self.health.energy = bcd_to_energy(result_bcd);
            self.low_health_beep = self.health.energy < LOW_HEALTH_BEEP_THRESHOLD;
            events.push(PlayerEvent::Damaged { health: self.health });
        }
        events
    }

    /// `KnockSamusBackIfCollided 07:F311` 的无 HP 伤害击退（炸弹/门碰撞）。
    ///
    /// 旧链写 `SamusHurt=$E0` 与 `Samus.isHit` 方向位；这里直接复用 `CheckHealthStatus`
    /// 的受击面语义：50 帧无敌、上抛初速、垂直加速度，以及当 `dist_x!=0` 时的
    /// 水平击退方向。`SamusKnockbackIsBomb` 为 0（同列）时只做垂直击退。
    pub fn apply_bomb_knockback(&mut self, horizontal: bool, from_left: bool) {
        // 旧 `KnockSamusBackIfCollided 07:F311` 只写 `SamusHurt`/`Samus.isHit`；
        // 击退速度/无敌同样延迟到下一拍 `CheckHealthStatus`（`tick_invulnerability`）。
        self.hit_pending = true;
        self.knockback_dir = if horizontal {
            Some(if from_left { Facing::Right } else { Facing::Left })
        } else {
            None
        };
        self.knockback_flicker = false;
    }

    // ---- 物理 ----

    fn step_physics(&mut self, held: &Buttons, mut room: RoomCollision<'_>) {
        self.tick_invulnerability();
        // 旧 `SetSamusData 07:CD6D`：`CheckHealthStatus` 后调 `LavaAndMoveCheck 07:E269`，
        // 随后落入 `SamusMoveVertically 07:E2A9`（本函数后续部分）。
        self.lava_and_move_check();
        let pending_before = self.scroll.runtime.pending_room;
        // 原版 vert_accelerate：accel_y==0 时先重置最大速度源，再按下方碰撞点决定是否起落。
        if self.accel_y == 0 {
            self.max_speed_source = MAX_SPEED_GROUND;
            let y_now = (self.position.y & 255) as u8;
            // 旧 `VertAccelerate 07:E37A`（:7396）：`SamusCollisionWithSolidEntities` 判定
            // 站在电梯顶（`SamusOnElevator`）时不起落（`@dontStartFalling`）。
            if self.check_move_down(room) && !self.standing_on_elevator(y_now, room) {
                self.accel_y = FALL_ACCEL;
            }
        }
        let ry = self.collision_half_height();
        let dy = int_y(&mut self.velocity_y, &mut self.subpixel_y, self.accel_y as u8) as i8;
        // 旧 `SamusMoveVertically 07:E2A9`：在岩浆中向上位移减半（`lsr`），
        // 向下位移减为四分之一（`lsr; lsr`）；减为 0 则不移动直接进横向。
        let steps = if self.in_lava {
            if dy < 0 {
                dy.unsigned_abs() >> 1
            } else {
                dy.unsigned_abs() >> 2
            }
        } else {
            dy.unsigned_abs()
        };
        let going_down = dy >= 0;
        // 旧 `SamusMoveVertically`（07:E2A9）：`SamusScrY = (Samus.y - ScrollY) mod 256`
        // 每 tick 开头只算一次，之后作为独立累积量随像素移动/滚屏成功与否更新。
        let mut scr_y = ((self.position.y & 255) as u8).wrapping_sub(self.scroll.viewport.scroll_y as u8);
        let mut landed_no_ball = false;
        for _ in 0..steps {
            let y_now = (self.position.y & 255) as u8;
            if going_down {
                // 旧 `MoveSamusDown 07:E4A3`（:7599）：瓦片对齐检查后，
                // `SamusCollisionWithSolidEntities` 的站顶（`SamusOnElevator`）也挡住下移；
                // `Samus.status == sa_Elevator` 时跳过该检查（乘梯中）。
                if (y_now.wrapping_add(ry) & 7 == 0 && !self.check_move_down(room))
                    || self.standing_on_elevator(y_now, room)
                {
                    // 旧 `SamusMoveVertically` @loop_down（07:E2E3）：滚球落地且
                    // speedY 字节部 ≥ 2 时弹起——`lsr speedY`（carry=bit0）、
                    // `beq @landingNoBounce`、`ror vsubY` 后对 16 位
                    // (speedY, vsubY) 取负；accel_y 与 subY 保留，不置 landed、
                    // 不播脚步，随后仍走横向移动。
                    if self.action == PlayerAction::Rolling {
                        let si = self.velocity_y.int_byte();
                        let half = si >> 1;
                        if half != 0 {
                            let carry = si & 1;
                            let sf = self.velocity_y.frac_byte();
                            let frac_after = (sf >> 1) | (carry << 7);
                            self.velocity_y.int = 0u8.wrapping_sub(half).wrapping_sub(u8::from(frac_after != 0));
                            self.velocity_y.frac = 0u8.wrapping_sub(frac_after);
                            break;
                        }
                    }
                    self.clear_vertical();
                    self.accel_y = 0;
                    // 旧 `SamusMoveVertically` @landingNoBall：非滚球落地无条件播 SamusWalk。
                    if self.action != PlayerAction::Rolling {
                        landed_no_ball = true;
                    }
                    break;
                }
            } else if y_now.wrapping_sub(ry) & 7 == 0 && !self.check_move_up(room) {
                let si = self.velocity_y.int_byte();
                let sf = self.velocity_y.frac_byte();
                let carry = si & 1;
                self.velocity_y.int = (si >> 1) | 128;
                self.velocity_y.frac = (sf >> 1) | (carry << 7);
                break;
            }
            if going_down {
                // 旧 `MoveSamusDown`（07:E4A3）：`SamusScrY >= $84` 时尝试 `ScrollDown`；
                // 滚动成功（carry clear）则不加 scr_y，失败/未达阈值才 `inc SamusScrY`。
                if scr_y >= SCROLL_DOWN_EDGE {
                    if !self.scroll.scroll_down() {
                        scr_y = scr_y.wrapping_add(1);
                    } else if pending_before.is_none() && self.scroll.runtime.pending_room.is_some() {
                        if let Some(layout) = room.scroll_down_layout {
                            room = self.room_after_vertical_scroll(room, layout);
                        }
                    }
                } else {
                    scr_y = scr_y.wrapping_add(1);
                }
                // 旧 `MoveSamusDown`：y==239 时（`ScrollDir&2==0`）`ToggleSamusHi` 并回绕到 0。
                if self.position.y == 239 {
                    self.position.y = 0;
                    if matches!(
                        self.scroll.viewport.direction,
                        ScrollDirection::Up | ScrollDirection::Down
                    ) {
                        self.vertical_page_flip = !self.vertical_page_flip;
                    }
                } else {
                    self.position.y += 1;
                }
                self.jump_displacement = self.jump_displacement.wrapping_sub(1);
            } else {
                // 旧 `MoveSamusUp`（07:E457）：`SamusScrY < $66` 时尝试 `ScrollUp`；
                // 滚动成功（carry clear）则不减 scr_y，失败/未达阈值才 `dec SamusScrY`。
                if scr_y < SCROLL_UP_EDGE {
                    if !self.scroll.scroll_up() {
                        scr_y = scr_y.wrapping_sub(1);
                    } else if pending_before.is_none() && self.scroll.runtime.pending_room.is_some() {
                        if let Some(layout) = room.scroll_up_layout {
                            room = self.room_after_vertical_scroll(room, layout);
                        }
                    }
                } else {
                    scr_y = scr_y.wrapping_sub(1);
                }
                // 旧 `MoveSamusUp`：y==0 时（`ScrollDir&2==0`）`ToggleSamusHi` 并回绕到 239。
                if self.position.y == 0 {
                    self.position.y = 239;
                    if matches!(
                        self.scroll.viewport.direction,
                        ScrollDirection::Up | ScrollDirection::Down
                    ) {
                        self.vertical_page_flip = !self.vertical_page_flip;
                    }
                } else {
                    self.position.y -= 1;
                }
                self.jump_displacement = self.jump_displacement.wrapping_add(1);
            }
        }
        if landed_no_ball {
            self.footstep_requested = true;
        }
        let max_src = self.max_speed_source;
        let dx = int_x(&mut self.velocity_x, &mut self.subpixel_x, self.accel_x as u8, max_src) as i8;
        // 旧 `SamusMoveHorizontally 07:E31A`：岩浆中水平位移减半（`lsr`），
        // 减为 0 直接退出（不写 `SamusDoorDir`）。
        let dx_steps = if self.in_lava {
            dx.unsigned_abs() >> 1
        } else {
            dx.unsigned_abs()
        };
        if dx_steps != 0 {
            let right = dx >= 1;
            for _ in 0..dx_steps {
                let moved = if right {
                    self.try_move_right(room)
                } else {
                    self.try_move_left(room)
                };
                if !moved {
                    if self.accel_y != 0 {
                        break;
                    }
                    if self.action == PlayerAction::Rolling {
                        // 旧 `CheckStopHorzMvmt`：`status==Roll` 直接返回终止环（不清
                        // 速度/加速度）；滚球只在无左右输入时清横向速度（旧 `SamusRoll`）。
                        break;
                    }
                    self.settle_to_stand(held, true);
                    break;
                }
            }
        }
        // 旧 `SamusMoveHorizontally`：移动循环结束后若 `SamusDoorData` 非 0，
        // 以移动方向写 `SamusDoorDir`（右 0 / 左 1），与 `Samus.facing` 无关。
        if dx_steps != 0 && self.door_data != 0 {
            self.door_direction = if dx > 0 { 1 } else { -1 };
        }
        let y_now = (self.position.y & 255) as u8;
        self.on_ground = self.accel_y == 0 && (!self.check_move_down(room) || self.standing_on_elevator(y_now, room));
    }

    /// 旧 `LavaAndMoveCheck 07:E269`（由 `SetSamusData 07:CD6D` 在 `CheckHealthStatus`
    /// 之后调用，返回后落入 `SamusMoveVertically 07:E2A9`）：
    /// - `Samus.status == sa_Elevator(9)` 仍检查岩浆；`>= sa_Dead(7)`（Dead/Dead2/Begin）
    ///   直接返回（`07:E274`）。
    /// - `IsSamusInLava 07:E25D`：仅横滚房（`ScrollDir >= 2`）且 `Samus.y > $D8(216)`。
    /// - 在岩浆：`SamusKnockbackDir=$FF`（不击退）、清 `HealthChange`、写
    ///   `SamusInvincibleDelay=$32`、`FrameCount & 3 == 0` 播 `SFX_SamusJump`；
    ///   伤害 `(FrameCount >> 1) & 3 == 0` 时 `HealthChange=$07` 并 `SubtractHealth`，
    ///   有 Varia 时仅奇数 FrameCount 触发（`lsr` 进位）且由 `SubtractHealth` 半伤。
    /// - 写回 `SamusInLava`（0/1）。
    fn lava_and_move_check(&mut self) {
        if self.action.is_dead_like() {
            return;
        }
        let horizontal = matches!(
            self.scroll.viewport.direction,
            ScrollDirection::Left | ScrollDirection::Right
        );
        let in_lava = horizontal && (self.position.y & 255) as u8 > LAVA_UPPER_Y_LIMIT;
        if in_lava {
            // 旧 `LavaAndMoveCheck 07:E27B`：`sty SamusKnockbackDir`（Y=$FF → 无敌帧内不水平击退）。
            self.knockback_dir = None;
            // 旧 `07:E282`：`lda #$32; sta SamusInvincibleDelay`。
            self.invulnerable_frames = LAVA_INVULNERABLE_FRAMES;
            // 旧 `07:E286-07:E28C`：`FrameCount & 3 == 0` 播跳跃 SFX。
            if self.frame_count & 3 == 0 {
                self.lava_sound_requested = true;
            }
            // 旧 `07:E290-07:E29D`：`lda FrameCount; lsr; and #$03; bne skip`；
            // 有 Varia 时 `bcc skip`（用 `lsr` 的进位，即仅奇数帧）。
            if (self.frame_count >> 1) & 3 == 0 {
                let varia = self.abilities.has(AbilitySet::VARIA_SUIT);
                let odd_frame = self.frame_count & 1 != 0;
                if !varia || odd_frame {
                    let events = self.apply_direct_health_change_bcd(LAVA_DAMAGE_BCD);
                    self.lava_events.extend(events);
                }
            }
        }
        // 旧 `ylE2A4`/`ylE2A7`：`ldy #$00; iny; sty SamusInLava`（0/1）。
        self.in_lava = in_lava;
    }

    /// 旧 `CheckHealthStatus` 的无击退/无敌衰减部分（每 tick 物理链开头）。
    fn tick_invulnerability(&mut self) {
        // 旧 `CheckHealthStatus`：受击标记在 handler 末尾结算——写 50 帧无敌、
        // 上抛初速 -3、受击重力 56，然后统一走下面的递减与水平击退（delay=49）。
        if self.hit_pending {
            self.hit_pending = false;
            self.velocity_y.set_int(HIT_KNOCKBACK_VELOCITY_Y);
            self.accel_y = HIT_KNOCKBACK_ACCEL_Y;
            self.invulnerable_frames = HIT_INVULNERABLE_FRAMES;
            if self.action.is_dead_like() {
                // 旧 CheckHealthStatus 受击分支末 `jsr IsSamusDead; bne @endIf_A;
                // jmp CheckHealthBeep`：死期跳过 @endIf_A（递减与闪烁）直接清 isHit。
                self.suppress_invincibility_blink = true;
                self.low_health_beep = self.health.energy < LOW_HEALTH_BEEP_THRESHOLD;
                return;
            }
        }
        let delay = self.invulnerable_frames;
        if delay != 0 {
            self.invulnerable_frames = delay - 1;
            if let Some(dir) = self.knockback_dir {
                let a = delay >> 4;
                let skip = a < 3 && self.accel_x != 0;
                if !skip {
                    if a < 3 {
                        self.velocity_x.clear();
                    }
                    self.velocity_x
                        .set_int(if dir == Facing::Left { -(a as i8) } else { a as i8 });
                }
            }
            if self.invulnerable_frames == 0 {
                // 旧 `CheckHealthStatus 07:CDFA`：`$77`（`KnockbackIsBomb77`）在受击时写入后
                // 不再清除；闪烁判定在本分支（递减到 0 的末拍）仍会执行，故这里只清击退
                // 方向，不提前清闪烁标志——下一拍 `delay==0` 走 else 分支再清。
                self.knockback_dir = None;
            }
        } else {
            self.knockback_dir = None;
            self.knockback_flicker = false;
        }
        self.low_health_beep = self.health.energy < LOW_HEALTH_BEEP_THRESHOLD;
    }

    fn apply_jump_velocity(&mut self) {
        // 进入 Jumping 姿态：按 MZM `SamusSetPose` 重置 `timer=0`。
        self.modern_crouch_timer = 0;
        self.set_jump_animation(ANIM_JUMP);
        self.jump_displacement = 0;
        self.velocity_y.set_int(JUMP_INITIAL_INT);
        self.accel_y = if self.abilities.has(AbilitySet::HIGH_JUMP) {
            HIGH_JUMP_GRAVITY
        } else {
            GRAVITY
        };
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
        // 旧 `SetSamusStand_NoFootstep` → `SetSamusAnim(SamusStand)`：
        // reset=index、delay=0（本 tick 的 `advance_animation_sequence(4)`
        // 立即取 `table[7]=8` 侧身站姿）。
        self.set_samus_anim(ANIM_STAND);
    }

    /// 旧 `ApplySpeedToPosition 07:FD8F` 的 y 分量（无边界惩罚检查之外的通用位移）：
    /// y 结果按屏幕高度 240 取模环绕（`y + speed - 240` / `y + speed + 240`）；
    /// 横滚方向（`ScrollDir&2 != 0`）越界视为移动失败：`Temp08_PositionY` 不被写回
    /// → y 不动；竖滚方向越界则 `inc Temp0B_PositionHi`（翻页，对应
    /// `vertical_page_flip`）。
    fn apply_speed_to_position_y(&mut self, speed: i8) -> bool {
        let vertical = matches!(
            self.scroll.viewport.direction,
            ScrollDirection::Up | ScrollDirection::Down
        );
        if speed == 0 {
            return true;
        }
        let height = i32::from(SCREEN_HEIGHT);
        let y = i32::from(self.position.y as u8);
        let next = y + i32::from(speed);
        if (0..height).contains(&next) {
            self.position.y = next;
            return true;
        }
        // 越界：原版按 240 取模后，横滚房直接判失败、竖滚房翻页。
        if !vertical {
            return false;
        }
        self.position.y = if next >= height { next - height } else { next + height };
        self.vertical_page_flip = !self.vertical_page_flip;
        true
    }

    fn settle_to_stand(&mut self, held: &Buttons, play_footstep: bool) {
        // 姿态切换按 MZM `SamusCopyData` 重置 `timer=0`。
        self.modern_crouch_timer = 0;
        // 落地/停步回到 Standing/AimingUp：按 MZM LANDING/STANDING 行重算当前帧现代瞄准，
        // 避免空中 Down/DiagonalDown 瞬态残留一帧（verifier-p1-m5 P2）。
        let modern_aim_active = self.modern_rules.diagonal_aim_active();
        if modern_aim_active {
            let (aim, state) = resolve_modern_aim(
                AimPose::Standing,
                held.up,
                held.down,
                false,
                self.modern_input.diagonal_aim,
                self.modern_aim,
                self.diagonal_aim_state,
                0,
            );
            self.modern_aim = aim;
            self.diagonal_aim_state = state;
        } else {
            self.modern_aim = ModernAim::Forward;
        }
        // 旧 `SetSamusStand`：SamusAccelX==0 时播一次 SamusWalk 脚步音；
        // `SetSamusStand_NoFootstep` 路径（Running 停步）显式关掉。
        if play_footstep && self.accel_x == 0 {
            self.footstep_requested = true;
        }
        self.clear_horizontal();
        self.anim_delay = 0;
        let aim_up = if modern_aim_active {
            self.modern_aim == ModernAim::Up
        } else {
            held.up
        };
        if aim_up {
            self.set_aiming_pose();
        } else {
            self.action = PlayerAction::Standing;
            // 旧 `SetSamusStand_NoFootstep` → `SetSamusAnim(SamusStand)`。
            self.set_samus_anim(ANIM_STAND);
        }
    }

    fn set_aiming_pose(&mut self) {
        self.modern_crouch_timer = 0;
        self.action = PlayerAction::AimingUp;
        // 旧 `SetSamusPntUp` → `SetSamusAnim(SamusPntUp)`（reset=index、delay=0）。
        self.set_samus_anim(ANIM_POINT_UP);
    }

    fn set_run_pose(&mut self) {
        // 姿态切换按 MZM `SamusCopyData` 重置 `timer=0`。
        self.modern_crouch_timer = 0;
        // 旧 `SetSamusRun 07:CC98`：每次进入 Running / Running 中转身均重载
        // `WalkSoundDelay=9`；若此前 `animResetIndex` 既非 `SamusStand`(7) 也非
        // `SamusPntUp`(39)（即从跑动/空中转入，含转身）→
        // `SetSamusNextAnim(ObjAnim_SamusFront=4)`（正面转身帧，`animDelay=0`）。
        self.walk_sound_delay = 9;
        if self.anim_reset != ANIM_STAND && self.anim_reset != ANIM_POINT_UP {
            self.anim_index = ANIM_FRONT;
            self.anim_delay = 0;
        }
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

    /// 进入滚球帧末（旧 `SetSamusRoll`）：只改动作/动画/加速；不立即改 `radius_y`
    /// （帧末半径仍由站立帧写回 15；`tick_rolling` 首帧末才写 8）。
    fn set_roll_pose(&mut self) {
        self.reset_modern_state();
        self.action = PlayerAction::Rolling;
        self.anim_reset = ANIM_ROLL;
        // 旧 `SetSamusRoll 07:D0B5`：`animResetIndex=ObjAnim_SamusRoll(22)`，
        // `animIndex=ObjAnim_SamusRunJump(19)`（`animDelay` 不动）。
        self.anim_index = ANIM_RUN_JUMP;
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

    fn can_enter_roll(&self) -> bool {
        self.abilities.has(AbilitySet::MORPH_BALL) && self.accel_y == 0
    }

    // ---- 静态碰撞（语义等价于旧核心 object_check_move_* 链，无名表页/房间切换） ----

    fn layout_position(&self) -> Position {
        Position {
            x: self.position.x & 255,
            y: self.position.y & 255,
        }
    }

    fn point_passable(&self, check_y: u8, check_x: u8, layout: &RoomLayout) -> bool {
        let row = u16::from(check_y >> 3);
        let col = u16::from(check_x >> 3);
        layout.is_passable(col, row)
    }

    fn vertical_collision_layout<'a>(&self, wrapped: bool, room: RoomCollision<'a>) -> &'a RoomLayout {
        if wrapped {
            room.other_layout.unwrap_or(room.layout)
        } else {
            room.layout
        }
    }

    /// 旧 `SamusCollisionWithSolidEntities 07:D976` 电梯段的 `@isSamusOnTop`：
    /// 玩家与电梯顶面重叠 1 像素（`dy+1 == 电梯 radiusY + 玩家 radiusY`）且横向中心距
    /// 在半径和以内。乘梯中（`sa_Elevator`）`MoveSamusDown` 等跳过实体碰撞（07:E4B3）。
    /// 旧 `ObjectCheckMoveDown 07:E7AD`：脚下瓦片是否可通行（未 8px 对齐时旧
    /// `VertAccelerate 07:E37A` 也会调用 `SamusCollisionWithSolidEntities`）。
    /// 旧引擎在脚下为实心瓦时跳过实体碰撞（不判定电梯顶/冻结敌）。
    pub fn check_move_down_with_layouts(
        &self,
        layout: &RoomLayout,
        other_layout: Option<&RoomLayout>,
        active_page: u8,
        scroll_up_layout: Option<&RoomLayout>,
        scroll_down_layout: Option<&RoomLayout>,
    ) -> bool {
        self.check_move_down(RoomCollision {
            layout,
            other_layout,
            active_page,
            scroll_up_layout,
            scroll_down_layout,
            elevator: None,
        })
    }

    fn standing_on_elevator(&self, y_now: u8, room: RoomCollision<'_>) -> bool {
        if self.action == PlayerAction::Elevator {
            return false;
        }
        let Some(elevator) = room.elevator else {
            return false;
        };
        let player_y = y_now.wrapping_sub(self.scroll.viewport.scroll_y as u8);
        let dy = elevator.position_y.wrapping_sub(player_y);
        if u16::from(dy) + 1 != u16::from(ELEVATOR_HALF_HEIGHT) + u16::from(self.collision_half_height()) {
            return false;
        }
        let player_x = (self.position.x & 255) as u8;
        player_x.abs_diff(elevator.position_x) <= ELEVATOR_HALF_WIDTH + HALF_WIDTH
    }

    fn check_move_down(&self, room: RoomCollision<'_>) -> bool {
        let y = (self.position.y & 255) as u8;
        let x = (self.position.x & 255) as u8;
        let ry = self.collision_half_height();
        let mut check_y = y.wrapping_add(ry);
        if check_y & 7 != 0 {
            return true;
        }
        let y_wrapped = y >= 0u8.wrapping_sub(ry) || check_y >= 240;
        if y_wrapped {
            check_y = check_y.wrapping_add(16);
        }
        // 旧 `ObjectCheckMoveVertical`：横滚房 x<rx 落到左邻名表页；
        // 竖滚房 y 越界回卷落到下邻页。横滚房只改行号、不换页；竖滚房
        // 左界只回绕列号、不换页。
        let horizontal = matches!(
            self.scroll.viewport.direction,
            ScrollDirection::Left | ScrollDirection::Right
        );
        let name_page_flip = self.name_table_page() != room.active_page;
        // 旧 `CheckMoveVertical 07:E7BD` + `CalculateFirst/NextBGCollisionPoint`：
        // 首个块若左界借位（横滚房 x<rx）换到下一页；随后每个 `X += 8` 进位
        // 只在横滚房再换一页（`inc Temp0B_PositionHi`）——所以跨 256 边界的
        // 两个块可能各在不同页（不可用一个 `wrapped` 统一取页）。
        let base_flipped = name_page_flip ^ (if horizontal { x < HALF_WIDTH } else { y_wrapped });
        let (left, n) = vertical_span_cols(x, HALF_WIDTH);
        for i in 0..n {
            let col = left.wrapping_add((i as u8).wrapping_mul(8));
            let carry = u16::from(left) + (i as u16) * 8 >= 256;
            let flipped = base_flipped ^ (horizontal && carry);
            let layout = self.vertical_collision_layout(flipped, room);
            if !self.point_passable(check_y, col, layout) {
                return false;
            }
        }
        true
    }

    fn check_move_up(&self, room: RoomCollision<'_>) -> bool {
        self.check_move_up_with_radius(room, self.collision_half_height())
    }

    /// 现代下蹲的站立净空检查（MZM `SamusCheckCollisionAbove(standing top)`）：
    /// 站立盒顶行 = `standing_y - HALF_HEIGHT`；与蹲姿盒顶（`standing_y - 7`）相差
    /// 恰好 8px，所以站立盒顶所在瓦片行不会与蹲姿盒重叠。按几何顶行与水平盒
    /// （`HALF_WIDTH`）逐列判可通行，不走 NES 的 `& 7` 对齐门（真实地面站姿
    /// y=floor_top-15 恒为 y≡1 mod 8，对齐门会恒放行）。
    fn modern_standing_clearance_blocked(&self, room: RoomCollision<'_>, standing_y: i32) -> bool {
        let x = (self.position.x & 255) as u8;
        let horizontal = matches!(
            self.scroll.viewport.direction,
            ScrollDirection::Left | ScrollDirection::Right
        );
        let name_page_flip = self.name_table_page() != room.active_page;
        let top = standing_y - i32::from(HALF_HEIGHT);
        let row = top.div_euclid(8);
        let y_wrapped = row < 0;
        let check_y = row.rem_euclid(32) as u8 * 8;
        let base_flipped = name_page_flip ^ (if horizontal { x < HALF_WIDTH } else { y_wrapped });
        let (left, n) = vertical_span_cols(x, HALF_WIDTH);
        for i in 0..n {
            let col = left.wrapping_add((i as u8).wrapping_mul(8));
            let carry = u16::from(left) + (i as u16) * 8 >= 256;
            let flipped = base_flipped ^ (horizontal && carry);
            let layout = self.vertical_collision_layout(flipped, room);
            if u16::from(check_y >> 3) >= layout.rows {
                // 出界行按既有引擎语义（FCEUX 填充 0xFF）视为可通行。
                continue;
            }
            if !self.point_passable(check_y, col, layout) {
                return true;
            }
        }
        false
    }

    /// 上方净空检查：按给定半高判定（现代站起/蹲跳用站立半高 `HALF_HEIGHT`）。
    fn check_move_up_with_radius(&self, room: RoomCollision<'_>, radius: u8) -> bool {
        self.check_move_up_from(room, self.position.y, radius)
    }

    fn check_move_up_from(&self, room: RoomCollision<'_>, y_abs: i32, radius: u8) -> bool {
        let y = (y_abs & 255) as u8;
        let x = (self.position.x & 255) as u8;
        let check_y = y.wrapping_sub(radius).wrapping_sub(8);
        let dist_up = radius.wrapping_add(8);
        let mut check_y_adj = check_y;
        let y_wrapped = y < dist_up;
        if y_wrapped {
            check_y_adj = check_y.wrapping_sub(16);
        }
        if check_y & 7 != 0 {
            return true;
        }
        let horizontal = matches!(
            self.scroll.viewport.direction,
            ScrollDirection::Left | ScrollDirection::Right
        );
        let name_page_flip = self.name_table_page() != room.active_page;
        // 同 `check_move_down`：逐块按借位/进位换页（`CheckMoveVertical` 的 X 环绕）。
        let base_flipped = name_page_flip ^ (if horizontal { x < HALF_WIDTH } else { y_wrapped });
        let (left, n) = vertical_span_cols(x, HALF_WIDTH);
        for i in 0..n {
            let col = left.wrapping_add((i as u8).wrapping_mul(8));
            let carry = u16::from(left) + (i as u16) * 8 >= 256;
            let flipped = base_flipped ^ (horizontal && carry);
            let layout = self.vertical_collision_layout(flipped, room);
            if !self.point_passable(check_y_adj, col, layout) {
                return false;
            }
        }
        true
    }

    fn try_move_right(&mut self, room: RoomCollision<'_>) -> bool {
        let x = (self.position.x & 255) as u8;
        let wrapped = x.overflowing_add(HALF_WIDTH).1;
        if x.wrapping_add(HALF_WIDTH) & 7 == 0
            && !self.check_move_horizontal_door(x, 0u8.wrapping_sub(HALF_WIDTH), wrapped, room)
        {
            return false;
        }
        // 旧 `MoveSamusRight`：碰撞检查通过后、x 推进前按屏幕 x 触发滚屏。
        // 挂起像素仍按虚拟 x 推进 ScrX（旧 `SamusScrX` 每像素 +1，不随 x 写回延后）。
        let virtual_x = self.position.x + i32::from(self.load_deferred_horz_px);
        // 只有横向滚屏自身新触发载入才把本像素的 x 推进挂起；竖滚已置 pending 时
        // 横向像素仍按正常顺序 `inc Samus.x`（`SamusMoveHorizontally` 在竖移之后）。
        if self.scroll.on_right_pixel(virtual_x) {
            self.load_consumed_frame = true;
        }
        if self.load_consumed_frame {
            self.load_deferred_horz_px = self.load_deferred_horz_px.saturating_add(1);
        } else {
            self.position.x += 1;
        }
        true
    }

    fn try_move_left(&mut self, room: RoomCollision<'_>) -> bool {
        let x = (self.position.x & 255) as u8;
        let wrapped = x.overflowing_sub(HALF_WIDTH.wrapping_add(8)).1;
        if x.wrapping_sub(HALF_WIDTH) & 7 == 0
            && !self.check_move_horizontal_door(x, HALF_WIDTH.wrapping_add(8), wrapped, room)
        {
            return false;
        }
        // 旧 `MoveSamusLeft`：碰撞检查通过后、x 推进前按屏幕 x 触发滚屏。
        // 挂起像素仍按虚拟 x 推进 ScrX（旧 `SamusScrX` 每像素 +1，不随 x 写回延后）。
        let virtual_x = self.position.x + i32::from(self.load_deferred_horz_px);
        if self.scroll.on_left_pixel(virtual_x) {
            self.load_consumed_frame = true;
        }
        if self.load_consumed_frame {
            self.load_deferred_horz_px = self.load_deferred_horz_px.saturating_sub(1);
        } else {
            self.position.x -= 1;
        }
        true
    }
}

fn tile_at(layout: &RoomLayout, column: u16, row: u16) -> Option<u16> {
    if column >= layout.columns || row >= layout.rows {
        return None;
    }
    let index = usize::from(row) * usize::from(layout.columns) + usize::from(column);
    layout.cells.get(index).map(|cell| cell.tile.tile)
}

/// 输入是否含任一控制输入（START/SELECT 不算；阶段 1 物理激活语义）。
fn has_control_input(held: &Buttons) -> bool {
    held.left || held.right || held.up || held.down || held.jump || held.shoot
}

/// 开火触发：`(changed | retrig) & shoot`。
fn fire_triggered(intent: &InputIntent) -> bool {
    intent.changed.shoot || intent.retrig.shoot
}

/// 语义能量 0..=9999 ↔ BCD u16（300→0x0300，6999→0x6999）。
fn energy_to_bcd(energy: u16) -> u16 {
    let ones = energy % 10;
    let tens = (energy / 10) % 10;
    let hundreds = (energy / 100) % 10;
    let thousands = (energy / 1000) % 10;
    (thousands << 12) | (hundreds << 8) | (tens << 4) | ones
}

/// BCD u16 → 语义能量。
fn bcd_to_energy(bcd: u16) -> u16 {
    let thousands = (bcd >> 12) & 15;
    let hundreds = (bcd >> 8) & 15;
    let tens = (bcd >> 4) & 15;
    let ones = bcd & 15;
    thousands * 1000 + hundreds * 100 + tens * 10 + ones
}

/// 字节 BCD 加法：半字节十进制加（低半字节带进位入），返回（结果字节, 向下一字节的进位）。
fn bcd_add(a: u8, b: u8, carry_in: bool) -> (u8, bool) {
    let a_lo = a & 15;
    let b_lo = b & 15;
    let low_sum = a_lo + b_lo + u8::from(carry_in);
    let (sum_lo, carry_lo) = if low_sum >= 10 { (low_sum - 10, 1) } else { (low_sum, 0) };
    let a_hi = (a >> 4) & 15;
    let b_hi = (b >> 4) & 15;
    let hi_sum = a_hi + b_hi + carry_lo;
    let (sum_hi, carry_hi) = if hi_sum >= 10 {
        (hi_sum - 10, true)
    } else {
        (hi_sum, false)
    };
    (((sum_hi & 15) << 4) | (sum_lo & 15), carry_hi)
}

/// 字节 BCD 减法：低半字节向高半字节借位，返回（结果字节, 借出到下一字节）。
fn bcd_sub(a: u8, b: u8) -> (u8, bool) {
    let a_lo = a & 15;
    let b_lo = b & 15;
    let (d_lo, borrow_lo) = if a_lo >= b_lo {
        (a_lo - b_lo, 0)
    } else {
        (a_lo + 10 - b_lo, 1)
    };
    let a_hi = (a >> 4) & 15;
    let b_hi = ((b >> 4) & 15) + borrow_lo;
    let (d_hi, borrow_hi) = if a_hi >= b_hi {
        (a_hi - b_hi, false)
    } else {
        (a_hi + 10 - b_hi, true)
    };
    (((d_hi & 15) << 4) | (d_lo & 15), borrow_hi)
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
    velocity.int = velocity.int.wrapping_add(sign_ext).wrapping_add(u8::from(c));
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

/// `CalculateNextBGCollisionPoint` 的 Y 步进：+8；>=240 时再 +15（模 256），
/// 竖滚房翻页；返回新 Y 点（横滚房 `flipped` 不变）。
fn advance_horizontal_point(mut y_point: u8, vertical: bool, flipped: &mut bool) -> u8 {
    y_point = y_point.wrapping_add(8);
    if y_point >= 240 {
        y_point = y_point.wrapping_add(WRAP_OFFSET);
        if vertical {
            *flipped = !*flipped;
        }
    }
    y_point
}

#[cfg(test)]
#[cfg(test)]
mod tests;
