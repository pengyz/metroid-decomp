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

use crate::elevator::{ElevatorSolid, ELEVATOR_HALF_HEIGHT, ELEVATOR_HALF_WIDTH};
use crate::scroll::ScrollState;
use game_data::assets;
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

/// Q8.8 有符号速度的字节对（高字节整数部、低字节小数部）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fixed {
    int: u8,
    frac: u8,
}

impl Fixed {
    pub const ZERO: Self = Self { int: 0, frac: 0 };

    /// 以整数像素构造 Q8.8 速度（小数部为 0）。
    pub fn from_int(int: i8) -> Self {
        Self {
            int: int as u8,
            frac: 0,
        }
    }

    /// 以二补码 Q8.8 的 `(int, frac)` 构造；值 = `int + frac/256`（`frac` 恒为正小数部）。
    /// 例：`Fixed::new(2, 205)` = +2.8008；负向等值用 `Fixed::new(-3, 51)` = −2.8008。
    pub const fn new(int: i8, frac: u8) -> Self {
        Self { int: int as u8, frac }
    }

    /// 原始 Q8.8 有符号值（`int_part()*256 + frac`），供小数余量累计使用。
    pub fn q8(self) -> i16 {
        self.int_part() as i16 * 256 + i16::from(self.frac)
    }

    /// 有符号整数部（像素/tick 的整数部分）。
    pub fn int_part(&self) -> i32 {
        i32::from(self.int as i8)
    }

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

/// 开火方向（现代扩展 5 方向；类型定义在 `game-domain` 供渲染层复用）。
pub type FireDirection = game_domain::ShotDirection;

/// 现代瞄准表所需的姿态分组（spec §4.4）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AimPose {
    Standing,
    Running,
    Crouching,
    Air,
}

/// 现代瞄准纯函数（spec §4.4 / MZM `SamusAimCannon` 语义）。
/// 返回 `(ModernAim, DiagonalAim)` 由调用方回写。
#[allow(clippy::too_many_arguments)]
pub fn resolve_modern_aim(
    pose: AimPose,
    up: bool,
    down: bool,
    forward_held: bool,
    diagonal_aim: bool,
    current_aim: ModernAim,
    diagonal_aim_state: DiagonalAim,
    crouch_timer: u8,
) -> (ModernAim, DiagonalAim) {
    if diagonal_aim {
        if down {
            return (ModernAim::DiagonalDown, DiagonalAim::Down);
        }
        if diagonal_aim_state == DiagonalAim::None || diagonal_aim_state == DiagonalAim::Up || up {
            return (ModernAim::DiagonalUp, DiagonalAim::Up);
        }
        // DiagonalAim::Down 且未按 up：松开 down 仍保持斜下，不回落前向。
        return (ModernAim::DiagonalDown, diagonal_aim_state);
    }
    let aim = match pose {
        AimPose::Standing => {
            if up && crouch_timer == 0 {
                ModernAim::Up
            } else {
                ModernAim::Forward
            }
        }
        AimPose::Running => {
            if up {
                ModernAim::DiagonalUp
            } else if down {
                ModernAim::DiagonalDown
            } else {
                ModernAim::Forward
            }
        }
        AimPose::Crouching => ModernAim::Forward,
        AimPose::Air => {
            if up && forward_held {
                ModernAim::DiagonalUp
            } else if up {
                ModernAim::Up
            } else if down && forward_held {
                ModernAim::DiagonalDown
            } else if down {
                ModernAim::Down
            } else if forward_held {
                ModernAim::Forward
            } else if current_aim != ModernAim::Up && current_aim != ModernAim::Down {
                ModernAim::Forward
            } else {
                current_aim
            }
        }
    };
    (aim, DiagonalAim::None)
}

/// 现代瞄准方向 → 开火方向（spec §4.5）。
pub fn fire_direction_for_aim(aim: ModernAim) -> FireDirection {
    match aim {
        ModernAim::Forward => FireDirection::Forwards,
        ModernAim::Up => FireDirection::Upwards,
        ModernAim::DiagonalUp => FireDirection::DiagonalUp,
        ModernAim::DiagonalDown => FireDirection::DiagonalDown,
        ModernAim::Down => FireDirection::Downwards,
    }
}

/// 旧 handler 相位（位移前）捕获的开火意图；由 `Sim` 交给武器系统。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireRequest {
    pub direction: FireDirection,
    pub facing: Facing,
    pub origin: Position,
}

/// 旧 handler 相位（位移前）捕获的放炸弹意图。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaceBombRequest {
    pub origin: Position,
}

/// 单个 tick 的玩家输出。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayerTick {
    pub events: Vec<PlayerEvent>,
    pub fire: Option<FireRequest>,
    pub place_bomb: Option<PlaceBombRequest>,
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
mod tests {
    use super::*;
    use crate::input::InputDecoder;
    use game_domain::{InputIntent, RoomCell, TileRef};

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

    #[test]
    fn elevator_top_is_solid_for_fall_and_downward_move() {
        // 旧 `SamusCollisionWithSolidEntities 07:D976` 电梯段 `@isSamusOnTop`：
        // `dy+1 == 电梯radiusY(4) + Samus.radiusY(15)` → `SamusOnElevator` 非 0；
        // `VertAccelerate 07:E37A` 不起落、`MoveSamusDown 07:E4A3` 不向下移动。
        let layout = room_with_passable(|_, _| true);
        let elevator = ElevatorSolid {
            position_x: 128,
            position_y: 131,
        };
        let supported = RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: Some(elevator),
        };
        let unsupported = RoomCollision {
            elevator: None,
            ..supported
        };

        // 对照：无电梯时空房起落。
        let mut falling = Player::new_ready();
        falling.physics_active = true;
        falling.position = Position { x: 128, y: 113 };
        let _ = falling.tick_with_room(&InputIntent::default(), unsupported);
        assert_eq!(falling.accel_y, FALL_ACCEL, "无电梯支撑时应起落");

        // 站电梯顶：不起落、不下移、不下落。
        let mut standing = Player::new_ready();
        standing.physics_active = true;
        standing.position = Position { x: 128, y: 113 };
        let _ = standing.tick_with_room(&InputIntent::default(), supported);
        assert_eq!(standing.accel_y, 0, "站电梯顶不得启动下落");
        assert_eq!(standing.position.y, 113, "站电梯顶不得向下移动");
        assert!(standing.on_ground);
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
        let mut prev = Buttons::none();
        let tick = player.tick(&edge_intent(hold, &mut prev), &layout);
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Right,
                origin: Position { x: 128, y: 176 },
            })
        );
        assert!(tick.events.is_empty());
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
            let tick = player.tick(&edge_intent(held, &mut prev), &layout);
            assert_eq!(tick.fire, None);
            assert!(
                tick.events.is_empty(),
                "unexpected events at frame {frame}: {:?}",
                tick.events
            );
            if matches!(frame, 800 | 805 | 810 | 900) {
                snapshots.insert(frame, (player.position.x, player.position.y));
            }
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
            long.tick(&edge_intent(held, &mut prev), &layout);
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
            let tick = player.tick(&edge_intent(held, &mut prev), &layout);
            if !tick.events.is_empty() {
                events_at.insert(frame, tick.events);
            }
            if matches!(frame, 900 | 901 | 920 | 960) {
                snapshots.insert(frame, (player.position.x, player.position.y));
            }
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
            held_player.tick(&edge_intent(held, &mut held_prev), &layout);
            released_player.tick(&edge_intent(released, &mut released_prev), &layout);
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
        let mut prev = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert!(tick.events.is_empty());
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
            let tick = player.tick(&edge_intent(held, &mut prev), &layout);
            if tick.events.iter().any(|e| matches!(e, PlayerEvent::Jumped)) {
                jumped = true;
            }
            if frame == 900 {
                assert!(!jumped, "running jump must not emit Jumped");
            }
            if frame == 914 {
                // 有方向（按住右）跑跳落地：就在落地 tick 回 Running，而非等到下一 tick。
                assert_eq!((player.position.y, player.action), (177, PlayerAction::Running));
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
        let mut prev = Buttons::none();
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        assert_eq!(tick.events, vec![PlayerEvent::Jumped]);
        assert_eq!(player.jump_displacement, 0);
        let _ = run_frames(&mut player, &layout, 901, 970, |_| Buttons::none());
        assert_eq!(player.position.y, 177);
        assert_ne!(player.jump_displacement, 0, "landing does not clear jump_displacement");
    }

    #[test]
    fn shoot_request_only_on_press_and_gravity_settles() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        // 先以 edge 意图保持安静到 949（模拟阶段 1 的静止玩家，尚未激活物理）。
        let mut prev = Buttons::none();
        for _ in 0..1 {
            let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        }
        let held = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Right,
                origin: Position { x: 128, y: 176 },
            })
        );
        assert!(tick.events.is_empty());
        assert_eq!(player.position, Position { x: 128, y: 176 });
        // 按住不重复发射（无 retrig 的 edge 驱动下）。
        for frame in 951..=960 {
            let tick = player.tick(&edge_intent(held, &mut prev), &layout);
            assert_eq!(tick.fire, None, "frame {frame}");
            assert!(tick.events.is_empty());
        }
        assert_eq!(player.position, Position { x: 128, y: 177 });
    }

    #[test]
    fn holding_shoot_retriggers_fire_request_after_32_then_every_8() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut decoder = InputDecoder::new();
        let held = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        // 按下 tick：changed.shoot=True → 请求。
        let first = player.tick(&decoder.decode(held), &layout);
        assert!(first.fire.is_some());
        // 稳定按住：31 个无变化 tick 不请求；第 32 个无变化 tick retrig → 请求。
        for frame in 1..=31 {
            let tick = player.tick(&decoder.decode(held), &layout);
            assert_eq!(tick.fire, None, "frame {frame}");
        }
        let retrig = player.tick(&decoder.decode(held), &layout);
        assert!(retrig.fire.is_some(), "32 帧后首次 retrig 请求");
        // 此后周期 8：7 帧静默、第 8 帧请求（共 3 轮）。
        for period in 1..=3 {
            for frame in 1..=7 {
                let tick = player.tick(&decoder.decode(held), &layout);
                assert_eq!(tick.fire, None, "period {period} frame {frame}");
            }
            let tick = player.tick(&decoder.decode(held), &layout);
            assert!(tick.fire.is_some(), "period {period} 第 8 帧请求");
        }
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
            player.tick(&edge_intent(held, &mut prev), &layout);
            min_y = min_y.min(player.position.y);
        }
        assert!(min_y >= 167, "ceiling should block upward movement, min y {min_y}");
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
        let mut prev = Buttons::none();
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        assert!(tick.fire.is_some());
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
            let _ = player.tick(&edge_intent(held, &mut prev), &layout);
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
        let _ = run_frames(&mut player, &layout_for_left(), 802, 810, |_| Buttons {
            left: true,
            ..Buttons::none()
        });
        assert_eq!(player.position, Position { x: 124, y: 177 });
        let _ = left_layout;
    }

    fn layout_for_left() -> RoomLayout {
        room_with_passable(|row, col| row < 24 && col != 14)
    }

    // ---- 阶段 2 S1 Task 3 新语义测试 ----

    fn decoder_tick(player: &mut Player, layout: &RoomLayout, decoder: &mut InputDecoder, held: Buttons) -> PlayerTick {
        let intent = decoder.decode(held);
        player.tick(&intent, layout)
    }

    #[test]
    fn standing_running_fire_uses_pre_turn_facing_and_pre_physics_origin() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut decoder = InputDecoder::new();
        // 第一 tick：right+shoot 同按（old 空）→ Standing 先更新 facing 再捕获开火。
        let first = decoder_tick(
            &mut player,
            &layout,
            &mut decoder,
            Buttons {
                left: true,
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            first.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Left,
                origin: Position { x: 128, y: 176 },
            })
        );
        assert_eq!(player.facing, Facing::Left);
        assert_eq!(player.action, PlayerAction::Running);

        // 重新以右跑并落地稳定。
        let mut p2 = Player::new_ready();
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(&mut p2, &layout, &mut dec, right_only());
        for _ in 0..30 {
            let _ = decoder_tick(&mut p2, &layout, &mut dec, right_only());
        }
        assert_eq!(p2.action, PlayerAction::Running);
        assert_eq!(p2.facing, Facing::Right);
        assert!(p2.position.x > 128);
        // 同 tick 新按 left + B：先以旧朝向 Right 求开火，再转向 Left。
        let before = p2.position;
        let left_shoot = Buttons {
            left: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = decoder_tick(&mut p2, &layout, &mut dec, left_shoot);
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Right,
                origin: before,
            })
        );
        assert_eq!(p2.facing, Facing::Left);
        // Run 地面开火请求用转向前的朝向，而物理仍按转向后朝向/速度执行。
        assert_eq!(tick.events, Vec::<PlayerEvent>::new());
    }

    #[test]
    fn running_ground_up_fire_uses_phase_table_and_keeps_anim_reset() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut decoder = InputDecoder::new();
        let right = Buttons {
            right: true,
            ..Buttons::none()
        };
        for _ in 0..31 {
            let _ = decoder_tick(&mut player, &layout, &mut decoder, right);
        }
        assert_eq!(player.action, PlayerAction::Running);
        assert_eq!(player.accel_y, 0);
        // 进入 RunPntUp：set_samus_anim(55) + advance(3) → 帧 64、index 56、delay 3
        // （FCEUX `/tmp/p3_ram/p3.ram.txt` f1294）。
        let up = Buttons {
            right: true,
            up: true,
            ..Buttons::none()
        };
        let _ = decoder_tick(&mut player, &layout, &mut decoder, up);
        assert_eq!(player.anim_reset, ANIM_RUN_POINT_UP);
        assert_eq!(player.anim_index, 56);
        assert_eq!(player.anim_frame, 64);
        assert_eq!(player.anim_delay, 3);

        // 跑动上指开火：FireSamusProjectileUpwards 在 status=sa_Run(1) 时直接 rts，
        // 不先写 StandFire(9)；相位取进入开火前的 animIndex(56)−animReset(55)=1
        // → 表[1]=59(RunPntUpFire1) → UpdateObjAnim(3) 取帧 70、index 60。
        // （FCEUX f1295：frame=70 delay=3 reset=55 index=60。）
        let up_fire = Buttons {
            right: true,
            up: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = decoder_tick(&mut player, &layout, &mut decoder, up_fire);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Upwards));
        assert_eq!(player.anim_reset, ANIM_RUN_POINT_UP);
        assert_eq!(player.anim_index, 60);
        assert_eq!(player.anim_frame, 70);
        assert_eq!(player.anim_delay, 3);
    }

    #[test]
    fn running_ground_up_fire_phase_table_matches_cdf6() {
        let layout = floor_room();
        for (phase, expected_frame, expected_next_index) in [(0u8, 72u8, 64u8), (1, 70, 60), (2, 71, 62), (3, 72, 64)] {
            let mut player = Player::new_ready();
            player.action = PlayerAction::Running;
            player.anim_reset = ANIM_RUN_POINT_UP;
            player.anim_index = ANIM_RUN_POINT_UP + phase;
            player.anim_delay = 0;
            let mut prev = Buttons {
                right: true,
                up: true,
                ..Buttons::none()
            };
            let intent = edge_intent(
                Buttons {
                    right: true,
                    up: true,
                    shoot: true,
                    ..Buttons::none()
                },
                &mut prev,
            );
            let _tick = player.tick(&intent, &layout);
            assert_eq!(player.anim_reset, ANIM_RUN_POINT_UP, "phase {phase}");
            assert_eq!(player.anim_frame, expected_frame, "phase {phase}");
            assert_eq!(player.anim_index, expected_next_index, "phase {phase}");
            assert_eq!(player.anim_delay, 3, "phase {phase}");
        }
    }

    #[test]
    fn running_ground_fire_without_up_uses_run_fire_animation() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut decoder = InputDecoder::new();
        let right = Buttons {
            right: true,
            ..Buttons::none()
        };
        for _ in 0..31 {
            let _ = decoder_tick(&mut player, &layout, &mut decoder, right);
        }
        assert_eq!(player.action, PlayerAction::Running);
        assert_eq!(player.accel_y, 0);
        assert_eq!(player.anim_reset, ANIM_RUN);
        let right_fire = Buttons {
            right: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = decoder_tick(&mut player, &layout, &mut decoder, right_fire);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Forwards));
        // 非上指：FireSamusProjectileForwards 先置 StandFire(9) 后 SamusRun_Fire 写 34，
        // UpdateObjAnim(3) 取帧 12、index 35。
        assert_eq!(player.anim_reset, ANIM_RUN);
        assert_eq!(player.anim_index, 35);
        assert_eq!(player.anim_frame, 12);
        assert_eq!(player.anim_delay, 3);
    }

    #[test]
    fn ground_fire_respects_up_held_but_air_fire_uses_animation_state() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut decoder = InputDecoder::new();
        // Standing + UP + B：向上开火（地面按 held.up）。
        let tick = decoder_tick(
            &mut player,
            &layout,
            &mut decoder,
            Buttons {
                up: true,
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Upwards,
                facing: Facing::Right,
                origin: Position { x: 128, y: 176 },
            })
        );
        assert_eq!(player.action, PlayerAction::AimingUp);

        // 空中 Running：低空下落（disp<24→ANIM_JUMP）即使按住 UP，B 仍向前（不读 held.up）。
        let mut air = Player::new_ready();
        air.physics_active = true;
        air.action = PlayerAction::Running;
        air.accel_y = GRAVITY;
        air.velocity_y.set_int(2);
        air.jump_displacement = 10;
        air.anim_reset = ANIM_JUMP;
        let mut dec = InputDecoder::new();
        let before = air.position;
        let tick = decoder_tick(
            &mut air,
            &layout,
            &mut dec,
            Buttons {
                up: true,
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Right,
                origin: before,
            })
        );

        // 空中 Running 保持 0x35（下落 disp>=24）→ B 向上。
        let mut air35 = Player::new_ready();
        air35.physics_active = true;
        air35.action = PlayerAction::Running;
        air35.accel_y = GRAVITY;
        air35.velocity_y.set_int(1);
        air35.jump_displacement = 24;
        air35.anim_reset = ANIM_JUMP_POINT_UP;
        let mut dec = InputDecoder::new();
        let tick = decoder_tick(
            &mut air35,
            &layout,
            &mut dec,
            Buttons {
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Upwards));
    }

    #[test]
    fn aiming_up_to_jumping_aiming_up_keeps_up_fire_after_release_and_settles() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut dec = InputDecoder::new();
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        // 按 UP 进入 AimingUp 并落地。
        for _ in 0..20 {
            let _ = decoder_tick(&mut player, &layout, &mut dec, up);
        }
        assert_eq!(player.action, PlayerAction::AimingUp);
        assert_eq!(player.position.y, 177);

        // AimingUp 按 B：向上（ground held.up）。
        let tick = decoder_tick(
            &mut player,
            &layout,
            &mut dec,
            Buttons {
                up: true,
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Upwards,
                facing: Facing::Right,
                origin: Position { x: 128, y: 177 },
            })
        );

        // 按住 UP+跳：JumpingAimingUp（无 Jumped 事件），anim 0x35。
        let tick = decoder_tick(
            &mut player,
            &layout,
            &mut dec,
            Buttons {
                up: true,
                jump: true,
                ..Buttons::none()
            },
        );
        assert!(!tick.events.contains(&PlayerEvent::Jumped));
        assert_eq!(player.action, PlayerAction::JumpingAimingUp);
        assert_eq!(player.anim_reset, ANIM_JUMP_POINT_UP);

        // 空中松开 UP（仍按跳）：保持 0x35；再按 B 仍向上（不读 held.up）。
        for _ in 0..3 {
            let _ = decoder_tick(
                &mut player,
                &layout,
                &mut dec,
                Buttons {
                    jump: true,
                    ..Buttons::none()
                },
            );
        }
        assert_eq!(player.action, PlayerAction::JumpingAimingUp);
        assert_eq!(player.anim_reset, ANIM_JUMP_POINT_UP);
        let before = player.position;
        let tick = decoder_tick(
            &mut player,
            &layout,
            &mut dec,
            Buttons {
                jump: true,
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Upwards,
                facing: Facing::Right,
                origin: before,
            })
        );

        // 松手落地：UP 不按 → Standing。
        for _ in 0..300 {
            let _ = decoder_tick(&mut player, &layout, &mut dec, Buttons::none());
        }
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(player.position.y, 177);
    }

    #[test]
    fn aiming_up_release_keeps_physics_then_settles_to_standing() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        let mut decoder = InputDecoder::new();
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        for _ in 0..20 {
            let _ = player.tick(&decoder.decode(up), &layout);
        }
        assert_eq!(player.action, PlayerAction::AimingUp);
        assert_eq!(player.position.y, 177);
        player.velocity_x.set_int(2); // 本 tick 物理先按旧速度走
        let tick = player.tick(&decoder.decode(Buttons::none()), &layout);
        assert!(tick.events.is_empty());
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(player.anim_reset, ANIM_STAND);
        assert_eq!(player.velocity_x.int_byte(), 0);
        assert_eq!(player.accel_x, 0);
    }

    #[test]
    fn rolling_requires_morph_ball_and_ground_and_can_get_up() {
        let layout = floor_room();
        // 无 MORPH：DOWN 不进入滚球。
        let mut no_morph = Player::new_ready();
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut no_morph,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
        assert_eq!(no_morph.action, PlayerAction::Standing);

        // 空中（accel_y!=0）：即使有 MORPH 也不进入滚球。
        let mut air = Player::new_ready();
        air.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        air.physics_active = true;
        air.accel_y = GRAVITY;
        air.velocity_y.set_int(-1);
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut air,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
        assert_ne!(air.action, PlayerAction::Rolling);

        // 有 MORPH 且在地面：按 DOWN 当帧先走物理（旧 `SamusStand` → `SetSamusData` →
        // 尾 `SetSamusRoll` 需物理后 `accel_y==0`）；new_ready 在 y=176 起跳首帧会进入下落，
        // 落地（y=177）后的下一帧才真正 Rolling。
        let mut roll = Player::new_ready();
        roll.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut dec = InputDecoder::new();
        let first = decoder_tick(
            &mut roll,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
        assert_eq!(roll.action, PlayerAction::Standing);
        assert!(first.place_bomb.is_none());
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        // 前 4 tick（f803–f806）仍在起落/首帧未落地，目标 Rolling 经物理后门退回 Standing。
        for _ in 0..4 {
            let _ = decoder_tick(&mut roll, &layout, &mut dec, down);
            assert_eq!(roll.action, PlayerAction::Standing);
        }
        // 第 5 tick（f807）物理在本 tick 落到 y=177 并清 accel_y：后置门当帧即 Rolling
        // （ROM 07:CC36→SetSamusRoll 07:D0B5；oracle f806 standing / f807 rolling）。
        let _ = decoder_tick(&mut roll, &layout, &mut dec, down);
        assert_eq!(roll.action, PlayerAction::Rolling);
        assert_eq!(roll.position.y, 177);
        assert_eq!(roll.anim_reset, ANIM_ROLL);
        // 滚球中左右移动：面向 Right（DOWN 首 tick 后 facing 默认 Right，但按 left/right 变化）。
        for _ in 0..10 {
            let _ = decoder_tick(
                &mut roll,
                &layout,
                &mut dec,
                Buttons {
                    down: true,
                    right: true,
                    ..Buttons::none()
                },
            );
        }
        // 滚球半高 radiusY=8：地面停驻在 y=184（站立半高 15 时为 177）。
        for _ in 0..40 {
            let _ = decoder_tick(
                &mut roll,
                &layout,
                &mut dec,
                Buttons {
                    down: true,
                    right: true,
                    ..Buttons::none()
                },
            );
        }
        let rolled_x = roll.position.x;
        assert!(rolled_x > 128);
        assert_eq!(roll.position.y, 184, "球态 radiusY=8 → 地面中心 y=184");
        assert_eq!(roll.radius_y, ROLL_HALF_HEIGHT);
        assert_eq!(roll.action, PlayerAction::Rolling);

        // 起身：松开 DOWN 按 JUMP（changed.jump && !held.down）→ 抬升 11px 并回 Standing。
        let before = roll.position;
        let tick = decoder_tick(
            &mut roll,
            &layout,
            &mut dec,
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );
        assert_eq!(roll.action, PlayerAction::Standing);
        assert_eq!(roll.position.y, before.y - 11);
        assert!(tick.events.is_empty());

        // 起身探测受阻：y=184、临时半径 16（8+8）⇒ 测试点 y-16-8=160（row20）
        // 对齐且固实 → 不起身（保持滚球，本 tick 末半径写回 8）。
        let blocked_layout = room_with_passable(|row, _| row != 20);
        let mut blocked = Player::new_ready();
        blocked.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        blocked.physics_active = true;
        blocked.action = PlayerAction::Rolling;
        blocked.radius_y = ROLL_HALF_HEIGHT;
        // 滚球态动画帧为 Roll*（radiusY=8）：帧末 `apply_anim_frame_radii` 会写回 8。
        blocked.force_anim_state_for_test(ANIM_ROLL, ANIM_ROLL);
        blocked.position = Position { x: 128, y: 184 };
        blocked.vel_y_zero_for_test();
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut blocked,
            &blocked_layout,
            &mut dec,
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );
        assert_eq!(blocked.action, PlayerAction::Rolling);
        assert_eq!(blocked.radius_y, ROLL_HALF_HEIGHT);

        // 8px 对齐门：临时半径 16 时撞点 y-24=151 非对齐 ⇒ 不取瓦（即便 row18 固实也起身）。
        let unaligned_layout = room_with_passable(|row, _| row != 18);
        let mut unaligned = Player::new_ready();
        unaligned.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        unaligned.physics_active = true;
        unaligned.action = PlayerAction::Rolling;
        unaligned.radius_y = ROLL_HALF_HEIGHT;
        unaligned.position = Position { x: 128, y: 175 };
        unaligned.vel_y_zero_for_test();
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut unaligned,
            &unaligned_layout,
            &mut dec,
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );
        assert_eq!(unaligned.action, PlayerAction::Standing);
        assert_eq!(unaligned.position.y, 164);
        assert_eq!(unaligned.radius_y, HALF_HEIGHT);
    }

    #[test]
    fn rolling_unroll_wraps_y_modulo_240_in_vertical_rooms_and_fails_in_horizontal_rooms() {
        // 旧 `SamusRoll` 起身：`-$0B` 经 `ApplySpeedToPosition 07:FD8F`。
        let layout = room_with_passable(|_, _| true);

        // 竖滚房（ScrollDir=Up）：y=1 → 1-11 下溢，再 -0x10 → y=230，Temp0B_PositionHi
        // 递增（翻页，vertical_page_flip 翻转）。oracle f3552：O y=230（I 旧实现 mod 256=246）。
        let mut p = Player::new_ready();
        p.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        p.physics_active = true;
        p.action = PlayerAction::Rolling;
        p.radius_y = ROLL_HALF_HEIGHT;
        p.position = Position { x: 128, y: 1 };
        p.scroll.viewport.direction = ScrollDirection::Up;
        p.vel_y_zero_for_test();
        let flip_before = p.vertical_page_flip();
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut p,
            &layout,
            &mut dec,
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );
        assert_eq!(p.action, PlayerAction::Standing);
        assert_eq!(p.position.y, 230);
        assert_ne!(p.vertical_page_flip(), flip_before);

        // 横滚房（ScrollDir=Right）：越界视为移动失败（Temp08 不写回）→ y 不变、不翻页。
        let mut q = Player::new_ready();
        q.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        q.physics_active = true;
        q.action = PlayerAction::Rolling;
        q.radius_y = ROLL_HALF_HEIGHT;
        q.position = Position { x: 128, y: 1 };
        q.scroll.viewport.direction = ScrollDirection::Right;
        q.vel_y_zero_for_test();
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut q,
            &layout,
            &mut dec,
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );
        assert_eq!(q.action, PlayerAction::Standing);
        assert_eq!(q.position.y, 1);
    }

    #[test]
    fn bomb_placement_gate_only_on_rolling_path() {
        let layout = floor_room();
        let base = AbilitySet::empty().with(AbilitySet::MORPH_BALL).with(AbilitySet::BOMBS);

        // Standing+DOWN+B 同 tick：照常开火、进入滚球，但不放置炸弹（无 place_bomb）。
        let mut p = Player::new_ready();
        p.abilities = base;
        let mut dec = InputDecoder::new();
        let down_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = decoder_tick(&mut p, &layout, &mut dec, down_shoot);
        assert!(tick.fire.is_some());
        assert_eq!(tick.place_bomb, None);
        // 物理后 SetSamusRoll 门：首帧从 y=176 下落，暂为 Standing；落地帧（第 5 tick）当帧滚球。
        assert_eq!(p.action, PlayerAction::Standing);
        let down_held = Buttons {
            down: true,
            ..Buttons::none()
        };
        for _ in 0..4 {
            let _ = decoder_tick(&mut p, &layout, &mut dec, down_held);
            assert_eq!(p.action, PlayerAction::Standing);
        }
        let _ = decoder_tick(&mut p, &layout, &mut dec, down_held);
        assert_eq!(p.action, PlayerAction::Rolling);

        // 稳定到滚球地面（radiusY=8 → y=184）。
        for _ in 0..40 {
            let _ = decoder_tick(
                &mut p,
                &layout,
                &mut dec,
                Buttons {
                    down: true,
                    ..Buttons::none()
                },
            );
        }
        assert_eq!(p.position.y, 184);
        // Rolling 中按下 B：无论 abilities 与否，place_bomb 由 Rolling 路径门决定。
        let before = p.position;
        let tick = decoder_tick(&mut p, &layout, &mut dec, down_shoot);
        assert_eq!(tick.place_bomb, Some(PlaceBombRequest { origin: before }));
        assert_eq!(tick.fire, None, "滚球中不开光束");

        // 无 BOMBS：不发放置请求也不开火。
        let mut no_bombs = Player::new_ready();
        no_bombs.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(&mut no_bombs, &layout, &mut dec, down_shoot);
        for _ in 0..40 {
            let _ = decoder_tick(
                &mut no_bombs,
                &layout,
                &mut dec,
                Buttons {
                    down: true,
                    ..Buttons::none()
                },
            );
        }
        let tick = decoder_tick(&mut no_bombs, &layout, &mut dec, down_shoot);
        assert_eq!(tick.place_bomb, None);
        assert_eq!(tick.fire, None);

        // on_elevator=true 门：无放置请求。
        let mut elev = Player::new_ready();
        elev.abilities = base;
        elev.on_elevator = true;
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(&mut elev, &layout, &mut dec, down_shoot);
        for _ in 0..40 {
            let _ = decoder_tick(
                &mut elev,
                &layout,
                &mut dec,
                Buttons {
                    down: true,
                    ..Buttons::none()
                },
            );
        }
        let tick = decoder_tick(&mut elev, &layout, &mut dec, down_shoot);
        assert_eq!(tick.place_bomb, None);

        // 物理前 speed_y 整数部非 0：无放置请求。
        let mut moving = Player::new_ready();
        moving.abilities = base;
        moving.physics_active = true;
        moving.action = PlayerAction::Rolling;
        moving.radius_y = ROLL_HALF_HEIGHT;
        moving.position = Position { x: 128, y: 184 };
        moving.velocity_y.set_int(1);
        let mut dec = InputDecoder::new();
        let tick = decoder_tick(
            &mut moving,
            &layout,
            &mut dec,
            Buttons {
                shoot: true,
                ..Buttons::none()
            },
        );
        assert_eq!(tick.place_bomb, None);
    }

    #[test]
    fn direct_health_change_ignores_invulnerability_but_keeps_varia_and_death() {
        let mut p = Player::new_ready();
        p.invulnerable_frames = 50;
        p.health.energy = 300;
        let events = p.apply_direct_health_change_bcd(4);
        assert_eq!(p.health.energy, 296);
        assert_eq!(p.invulnerable_frames, 50);
        assert_eq!(events, vec![PlayerEvent::Damaged { health: p.health }]);

        let mut varia = Player::new_ready();
        varia.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
        varia.health.energy = 300;
        let _ = varia.apply_direct_health_change_bcd(4);
        assert_eq!(varia.health.energy, 298);

        let mut dead = Player::new_ready();
        dead.health.energy = 3;
        let events = dead.apply_direct_health_change_bcd(4);
        assert_eq!(dead.action, PlayerAction::Dead);
        assert_eq!(dead.health.energy, 0);
        assert!(events.contains(&PlayerEvent::Died));
    }

    #[test]
    fn damage_sources_bcd_varia_and_events() {
        // 普通受击：300 - 0x80 = 220。
        let mut p = Player::new_ready();
        let events = p.apply_damage(
            128,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true,
            },
        );
        assert_eq!(
            events,
            vec![PlayerEvent::Damaged {
                health: Health { energy: 220 }
            }]
        );
        assert_eq!(p.health.energy, 220);
        // 受击速度/无敌延迟到下一拍物理开头（旧 CheckHealthStatus）。
        assert_eq!(p.invulnerable_frames, 0);
        assert_eq!(p.knockback_dir, Some(Facing::Right));
        assert!(p.knockback_flicker);
        assert_eq!(p.velocity_y.int_byte(), 0);
        assert_eq!(p.accel_y, 0);
        assert!(!p.low_health_beep);
        p.tick_invulnerability();
        assert_eq!(p.invulnerable_frames, 49);
        assert_eq!(p.velocity_y.int_byte(), HIT_KNOCKBACK_VELOCITY_Y as u8);
        assert_eq!(p.accel_y, HIT_KNOCKBACK_ACCEL_Y);
        // 无敌期间忽略。
        assert!(p
            .apply_damage(16, DamageSource::EnemyProjectile { from_left: true })
            .is_empty());
        assert_eq!(p.health.energy, 220);

        // VARIA 半伤：300 - 0x40 = 260；768 半伤 = 0x0150 → 150。
        let mut varia = Player::new_ready();
        varia.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
        let _ = varia.apply_damage(
            128,
            DamageSource::EnemyBody {
                same_column: true,
                from_left: false,
            },
        );
        assert_eq!(varia.health.energy, 260);
        assert_eq!(varia.knockback_dir, Some(Facing::Left));

        let mut varia_odd = Player::new_ready();
        varia_odd.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
        let _ = varia_odd.apply_damage(
            768,
            DamageSource::EnemyBody {
                same_column: true,
                from_left: true,
            },
        );
        assert_eq!(varia_odd.health.energy, 150);

        // 三源方向/闪烁。
        let source_cases = [
            (
                DamageSource::EnemyBody {
                    same_column: true,
                    from_left: true,
                },
                Some(Facing::Right),
                true,
            ),
            (
                DamageSource::EnemyBody {
                    same_column: false,
                    from_left: false,
                },
                Some(Facing::Left),
                true,
            ),
            (
                DamageSource::EnemyProjectile { from_left: true },
                Some(Facing::Left),
                true,
            ),
            (
                DamageSource::EnemyProjectile { from_left: false },
                Some(Facing::Right),
                true,
            ),
            (
                DamageSource::SkreeProjectile {
                    same_column: true,
                    from_left: true,
                },
                None,
                true,
            ),
            (
                DamageSource::SkreeProjectile {
                    same_column: false,
                    from_left: true,
                },
                Some(Facing::Right),
                true,
            ),
            (
                DamageSource::SkreeProjectile {
                    same_column: false,
                    from_left: false,
                },
                Some(Facing::Left),
                true,
            ),
        ];
        for (source, dir, flicker) in source_cases {
            let mut target = Player::new_ready();
            let _ = target.apply_damage(16, source);
            assert_eq!(target.knockback_dir, dir, "source {source:?}");
            assert_eq!(target.knockback_flicker, flicker, "source {source:?}");
        }

        // 死亡 quirk：<0x10 结果也判死（20 - 11 → 9 无借位仍死）。
        let mut quirk = Player::new_ready();
        quirk.health.energy = 20;
        let events = quirk.apply_damage(
            17,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true,
            },
        );
        assert_eq!(quirk.health.energy, 0);
        assert_eq!(quirk.action, PlayerAction::Dead);
        assert_eq!(
            events,
            vec![
                PlayerEvent::Damaged {
                    health: Health { energy: 0 }
                },
                PlayerEvent::Died
            ]
        );

        // 借位死亡：50 - 0x80 → 借位，死。
        let mut borrow = Player::new_ready();
        borrow.health.energy = 50;
        let events = borrow.apply_damage(128, DamageSource::EnemyProjectile { from_left: true });
        assert_eq!(borrow.health.energy, 0);
        assert_eq!(borrow.action, PlayerAction::Dead);
        assert_eq!(events.last(), Some(&PlayerEvent::Died));
        // 死后伤害忽略。
        assert!(borrow
            .apply_damage(16, DamageSource::EnemyProjectile { from_left: true })
            .is_empty());

        // 0 伤害不产生受击反应。
        let mut zero = Player::new_ready();
        assert!(zero
            .apply_damage(
                0,
                DamageSource::EnemyBody {
                    same_column: false,
                    from_left: true
                }
            )
            .is_empty());
        assert_eq!(zero.invulnerable_frames, 0);
    }

    #[test]
    fn invulnerability_decrements_and_pushes_velocity_on_old_schedule() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        // 激活并稳定落地（accel_x=0）。
        let _ = run_frames(&mut player, &layout, 362, 362, |_| Buttons {
            shoot: true,
            ..Buttons::none()
        });
        let _ = run_frames(&mut player, &layout, 363, 390, |_| Buttons::none());
        assert_eq!(player.position.y, 177);
        assert_eq!(player.accel_x, 0);

        let _ = player.apply_damage(
            16,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true,
            },
        );
        // 受击无敌延迟到下一拍物理开头（旧 CheckHealthStatus）：当拍仍 0。
        assert_eq!(player.invulnerable_frames, 0);
        // 直接驱动无敌衰减语义，避免 `int_x` 的 MAX_SPEED_GROUND 限幅掩盖调度。
        let mut pushed = Vec::new();
        for _ in 0..50 {
            player.tick_invulnerability();
            pushed.push(player.velocity_x.int_byte());
        }
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(player.knockback_dir, None);
        // 旧 CheckHealthStatus：末拍（1→0）仍执行闪烁判定，下一拍才停。
        assert!(player.knockback_flicker);
        player.tick_invulnerability();
        assert!(!player.knockback_flicker);
        // 延迟值 50..1 对应 a=delay>>4：3×3、2×16、1×16、0×15。
        let mut expected = Vec::new();
        expected.extend(std::iter::repeat_n(3u8, 3));
        expected.extend(std::iter::repeat_n(2u8, 16));
        expected.extend(std::iter::repeat_n(1u8, 16));
        expected.extend(std::iter::repeat_n(0u8, 15));
        assert_eq!(pushed, expected);

        // a<3 且 accel_x!=0 → 跳过推速写入。
        let mut accel = Player::new_ready();
        accel.physics_active = true;
        accel.invulnerable_frames = 40;
        accel.knockback_dir = Some(Facing::Right);
        accel.accel_x = RUN_ACCEL;
        accel.velocity_x.set_int(7);
        accel.tick_invulnerability();
        assert_eq!(accel.velocity_x.int_byte(), 7, "a=2<3 且 accel_x!=0 跳过");
        assert_eq!(accel.invulnerable_frames, 39);

        // a<3 且 accel_x==0 → 清速度后写入推速 a。
        let mut clear = Player::new_ready();
        clear.physics_active = true;
        clear.invulnerable_frames = 40;
        clear.knockback_dir = Some(Facing::Right);
        clear.accel_x = 0;
        clear.velocity_x = Fixed { int: 7, frac: 0 };
        clear.tick_invulnerability();
        assert_eq!(clear.velocity_x.int_byte(), 2);
        assert_eq!(clear.velocity_x.frac_byte(), 0);

        // 左向推速取负。
        let mut left = Player::new_ready();
        left.physics_active = true;
        left.invulnerable_frames = 50;
        left.knockback_dir = Some(Facing::Left);
        left.tick_invulnerability();
        assert_eq!(left.velocity_x.int_byte() as i8, -3);
    }

    #[test]
    fn dead_hit_tick_suppresses_blink_and_even_frames_hide_without_counting() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.apply_damage(
            768,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true,
            },
        );
        let mut prev = Buttons::none();
        // 第一死期 tick：受击分支（hit_pending）走 `IsSamusDead` 跳过闪烁。
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
        assert_eq!(player.invulnerable_frames, HIT_INVULNERABLE_FRAMES);
        // 即便 FC 为偶，被抑制的 tick 也不写 0xF7（例：NES f42075 animFrame=53）。
        player.apply_invincibility_blink(0);
        assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
        player.apply_explode_draw();
        assert_eq!(player.explode_draw_counter, 1);

        // 2026-12-26 下一 tick：非受击帧 CheckHealthStatus 递减并闪烁（FC 偶 → 0xF7），
        // 隐藏帧不递增 ObjectCounter（探针 f42077：counter 保持 2、animFrame=247）。
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
        player.apply_invincibility_blink(0);
        assert_eq!(player.animation_frame(), 247);
        player.apply_explode_draw();
        assert_eq!(player.explode_draw_counter, 1);

        // 下一次 UpdateObjAnim(1) 重新写 frame 53（animDelay 被闪烁清零后取新帧）。
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
        player.apply_invincibility_blink(1);
        player.apply_explode_draw();
        assert_eq!(player.explode_draw_counter, 2);
    }

    #[test]
    fn explode_draw_stays_clear_outside_visible_explosion_frame() {
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.apply_damage(
            768,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true,
            },
        );
        assert_eq!(player.action, PlayerAction::Dead);
        // 死亡当拍 animFrame 仍为死前帧（此处 7），不递增计数。
        player.apply_explode_draw();
        assert_eq!(player.explode_draw_counter, 0);
        assert_eq!(player.action, PlayerAction::Dead);
    }

    #[test]
    fn death_timeline_explodes_then_requests_game_over_and_resets() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.physics_active = true;
        let events = player.apply_damage(
            768,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true,
            },
        );
        assert_eq!(events.len(), 2);
        assert_eq!(events[1], PlayerEvent::Died);
        assert_eq!(player.action, PlayerAction::Dead);
        assert_eq!(player.death_frame_counter, 0);
        assert!(!player.game_over_requested());
        // 旧 `SetSamusExplode 07:CC8B`：animReset=animIndex=50（SamusExplode），
        // animDelay=0、ObjectCounter=0；animFrame 保留死前值（此处仍为正面站姿帧 7）。
        assert_eq!(player.animation_reset_index(), ANIM_SAMUS_EXPLODE);
        assert_eq!(player.explode_draw_counter, 0);
        assert_eq!(player.animation_frame(), 7);
        assert_eq!(player.jump_displacement, 80);

        let mut prev = Buttons::none();
        let held_right = right_only();
        // Dead 阶段每 tick：`UpdateObjAnim(1)` 写 frame 53；place7 可见帧递增
        // `ObjectCounter`；到第 25 个可见爆炸帧切 `Exploding`（旧 `sa_Dead2`）。
        // 这里用奇数 FrameCount 调闪烁（不隐藏），模拟无闪烁的连续可见帧。
        for i in 1..=24 {
            let tick = player.tick(&edge_intent(held_right, &mut prev), &layout);
            assert!(tick.events.is_empty());
            assert_eq!(player.action, PlayerAction::Dead, "dead tick {i}");
            assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
            player.apply_invincibility_blink(1);
            player.apply_explode_draw();
            assert_eq!(player.explode_draw_counter, i as u8);
        }
        // 输入不生效：位置不变。
        assert_eq!(player.position, Position { x: 128, y: 176 });
        let tick = player.tick(&edge_intent(held_right, &mut prev), &layout);
        assert!(tick.events.is_empty());
        player.apply_invincibility_blink(1);
        player.apply_explode_draw();
        assert_eq!(player.action, PlayerAction::Exploding);
        assert_eq!(player.death_frame_counter, 0);
        assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
        assert_eq!(player.anim_delay, DEATH_EXPLODING_FRAMES);
        assert!(player
            .apply_damage(16, DamageSource::EnemyProjectile { from_left: true })
            .is_empty());

        // Exploding（旧 SamusDead2）持续 40 tick：前 39 tick 未完成，第 40 tick 完成请求。
        for i in 1..=39 {
            let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
            assert!(tick.events.is_empty());
            assert_eq!(player.action, PlayerAction::Exploding);
            assert_eq!(player.death_frame_counter, i as u8);
            assert!(!player.game_over_requested(), "explode tick {i}");
        }
        let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert!(tick.events.is_empty());
        assert_eq!(player.action, PlayerAction::Exploding);
        assert_eq!(player.death_frame_counter, 40);
        assert!(player.game_over_requested());
        // 完成后再 tick 不溢出、不重复请求/事件。
        let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert!(tick.events.is_empty());
        assert_eq!(player.death_frame_counter, 40);
        assert!(player.game_over_requested());

        // 重置：新生命初值。
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL).with(AbilitySet::BOMBS);
        player.missiles = 3;
        player.max_missiles = 5;
        player.missile_mode = true;
        player.facing = Facing::Left;
        player.on_elevator = true;
        player.reset_to_new_life();
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(player.facing, Facing::Right);
        assert_eq!(player.position, Position { x: 128, y: 176 });
        assert_eq!(player.health, Health { energy: 300 });
        assert_eq!(player.abilities, AbilitySet::empty());
        assert_eq!((player.missiles, player.max_missiles), (0, 0));
        assert!(!player.missile_mode);
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(player.knockback_dir, None);
        assert!(!player.knockback_flicker);
        assert_eq!(player.death_frame_counter, 0);
        assert_eq!(player.explode_draw_counter, 0);
        assert!(!player.low_health_beep);
        assert!(!player.is_ready());
        assert!(!player.on_elevator);
        assert!(!player.game_over_requested());
        assert_eq!(player.velocity_x.int_byte(), 0);
        assert_eq!(player.velocity_y.int_byte(), 0);
    }

    #[test]
    fn high_jump_uses_lower_gravity_and_rises_higher() {
        let layout = floor_room();
        let run_jump = |with_high_jump: bool| -> (i8, i32, i32) {
            let mut player = Player::new_ready();
            if with_high_jump {
                player.abilities = AbilitySet::empty().with(AbilitySet::HIGH_JUMP);
            }
            let mut prev = Buttons::none();
            // 激活并落稳。
            let _ = player.tick(
                &edge_intent(
                    Buttons {
                        shoot: true,
                        ..Buttons::none()
                    },
                    &mut prev,
                ),
                &layout,
            );
            for _ in 0..5 {
                let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
            }
            assert_eq!(player.position.y, 177);
            let jump = Buttons {
                jump: true,
                ..Buttons::none()
            };
            let _ = player.tick(&edge_intent(jump, &mut prev), &layout);
            let accel_after_jump = player.accel_y;
            let mut min_y = player.position.y;
            for _ in 0..200 {
                let _ = player.tick(&edge_intent(jump, &mut prev), &layout);
                min_y = min_y.min(player.position.y);
            }
            (accel_after_jump, min_y, player.position.y)
        };
        let (normal_accel, normal_min, normal_end) = run_jump(false);
        let (high_accel, high_min, high_end) = run_jump(true);
        assert_eq!(normal_accel, GRAVITY);
        assert_eq!(high_accel, HIGH_JUMP_GRAVITY);
        assert!(
            high_min < normal_min,
            "high jump should rise higher: {high_min} vs {normal_min}"
        );
        assert_eq!(normal_end, 177);
        assert_eq!(high_end, 177);
    }

    fn plain_intent(held: Buttons, changed: Buttons) -> InputIntent {
        InputIntent {
            held,
            changed,
            retrig: Buttons::none(),
        }
    }

    #[test]
    fn standing_held_up_without_edge_enters_aiming_up_like_old_core() {
        // A 级实测（旧核心 `handler.rs:1309`→`set_samus_stand_no_footstep` held.UP→
        // status=4；尾 `st<5` 分派 `SetSamusPntUp`→status=4）：Standing 下按住 UP
        // 即使 `changed.up` 无边沿也进入 AimingUp（探针结果 status=4/anim=0x27）。
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.y = 177;
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let tick = player.tick(&plain_intent(up, Buttons::none()), &layout);
        assert!(tick.fire.is_none());
        assert_eq!(player.action, PlayerAction::AimingUp);
        assert_eq!(player.anim_reset, ANIM_POINT_UP);

        // DOWN 掩码优先且不能滚（无 MORPH）→ 尾派发失败回 Standing，不是 AimingUp。
        let mut no_morph = Player::new_ready();
        no_morph.physics_active = true;
        no_morph.position.y = 177;
        let down_up = Buttons {
            up: true,
            down: true,
            ..Buttons::none()
        };
        let _ = no_morph.tick(&plain_intent(down_up, down_up), &layout);
        assert_eq!(no_morph.action, PlayerAction::Standing);
        assert_eq!(no_morph.anim_reset, ANIM_STAND);
    }

    #[test]
    fn aiming_up_down_uses_post_physics_roll_gate_without_one_frame_gap() {
        let layout = floor_room();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let mut dec = InputDecoder::new();
        // `SamusPntUp` 与 `SamusStand` 同构：tick 开始时 accel_y!=0 但物理本 tick
        // 落地清 0 时，后置 `can_enter_roll()` 必须当帧转 Rolling（不得预筛为 Standing）。
        let mut landing = Player::new_ready();
        landing.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        landing.action = PlayerAction::AimingUp;
        landing.physics_active = true;
        landing.position.y = 177;
        landing.accel_y = FALL_ACCEL;
        landing.velocity_y.set_int(1);
        let intent = dec.decode(down);
        let _ = landing.tick(&intent, &layout);
        assert_eq!(landing.accel_y, 0, "tick 内物理落地清 accel_y");
        assert_eq!(landing.action, PlayerAction::Rolling);

        // 无 MORPH：DOWN 目标为 Rolling，但物理后后置门不成立必须回 Standing
        //（防删 `tick_aiming_up` 后置门却仍 pass 的盲区）。
        let mut no_morph = Player::new_ready();
        no_morph.action = PlayerAction::AimingUp;
        no_morph.physics_active = true;
        no_morph.position.y = 177;
        let mut dec2 = InputDecoder::new();
        let intent2 = dec2.decode(down);
        let _ = no_morph.tick(&intent2, &layout);
        assert_eq!(no_morph.action, PlayerAction::Standing);
        assert_eq!(no_morph.anim_reset, ANIM_STAND);
    }

    #[test]
    fn rolling_radius_follows_old_frame_data_lag() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        player.physics_active = true;
        player.position.y = 177;
        let mut dec = InputDecoder::new();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = decoder_tick(&mut player, &layout, &mut dec, down);
        assert_eq!(player.action, PlayerAction::Rolling);
        assert_eq!(player.radius_y, HALF_HEIGHT);
        let _ = decoder_tick(&mut player, &layout, &mut dec, down);
        assert_eq!(player.position.y, 177);
        assert_eq!(player.accel_y, 0);
        assert!(player.on_ground);
        // 入球后 SamusRoll 依次取 Run0(15)/Salto0(15) 帧，帧末取到 Roll0(8)
        // 才缩半径：T=进入滚球首 tick，T+8 帧末半径变 8（与 NES SamusRoll 一致）。
        assert_eq!(player.radius_y, HALF_HEIGHT);
        let mut ticks = 0;
        while player.radius_y != ROLL_HALF_HEIGHT && ticks < 20 {
            let _ = decoder_tick(&mut player, &layout, &mut dec, down);
            ticks += 1;
        }
        assert_eq!(ticks, 7, "T+2 后再 7 拍帧末取到 Roll0");
        assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
        for _ in 0..40 {
            let _ = decoder_tick(&mut player, &layout, &mut dec, down);
        }
        assert_eq!(player.position.y, 184);
        assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
        assert_eq!(player.action, PlayerAction::Rolling);
    }

    #[test]
    fn invulnerability_and_knockback_run_through_tick_before_physics() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.y = 177;
        player.invulnerable_frames = 50;
        player.knockback_dir = Some(Facing::Right);
        player.knockback_flicker = true;
        let none = plain_intent(Buttons::none(), Buttons::none());
        let _ = player.tick(&none, &layout);
        assert_eq!(player.invulnerable_frames, 49);
        assert_eq!(player.position.x, 129);
        assert!(player.velocity_x.int_byte() > 0);
        for _ in 0..49 {
            let _ = player.tick(&none, &layout);
        }
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(player.knockback_dir, None);
        // 旧 `CheckHealthStatus`：i-frame 1→0 的末拍仍执行闪烁判定（`$77` 不清）；
        // 下一拍 `delay==0` 才不再闪烁。
        assert!(player.knockback_flicker);
        let _ = player.tick(&none, &layout);
        assert!(!player.knockback_flicker);
    }

    #[test]
    fn iframe_knockback_blocked_by_wall_cancels_standing_jump() {
        // A 级（vjump 探针 f1060）：受击 i-frame 水平击退撞墙时 `CheckStopHorzMvmt 07:E365`
        // 在 accel_y==0、status!=Roll 时 `jmp SetSamusStand` 把 status 从 sa_Jump 改回
        // Standing；SamusStand 尾 `JumpEngine` 按读回的 status 分派 → 起跳被取消（D4 保真）。
        let layout = wall_room(12);
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.x = 92;
        player.position.y = 177;
        player.invulnerable_frames = 22;
        player.knockback_dir = Some(Facing::Right);
        player.knockback_flicker = true;
        let pressed = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let intent = plain_intent(pressed, pressed);
        let tick = player.tick(&intent, &layout);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(player.position.x, 92);
        assert!(!tick.events.contains(&PlayerEvent::Jumped));
        assert!(!player.jump_sound_requested);
    }

    #[test]
    fn iframe_knockback_blocked_by_wall_cancels_aiming_up_jump() {
        // A 级（SamusPntUp 07:D198 尾 JumpEngine 同样按物理后 status 分派，任务复核
        // verifier-task9 P1）：上指状态被墙挡住击退时起跳同样取消，不发声、不跳。
        let layout = wall_room(12);
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.x = 92;
        player.position.y = 177;
        player.action = PlayerAction::AimingUp;
        player.invulnerable_frames = 22;
        player.knockback_dir = Some(Facing::Right);
        player.knockback_flicker = true;
        let pressed = Buttons {
            up: true,
            jump: true,
            ..Buttons::none()
        };
        let intent = plain_intent(pressed, pressed);
        let tick = player.tick(&intent, &layout);
        assert_eq!(player.action, PlayerAction::AimingUp);
        assert_eq!(player.position.x, 92);
        assert!(!tick.events.contains(&PlayerEvent::Jumped));
    }

    #[test]
    fn last_invincibility_tick_still_hides_samus_on_even_frame_count() {
        let mut player = Player::new_ready();
        player.knockback_flicker = true;
        player.invulnerable_frames = 1;
        player.tick_invulnerability();
        assert_eq!(player.invulnerable_frames, 0);
        assert!(player.knockback_flicker);
        player.anim_frame = 40;
        player.anim_delay = 3;
        player.apply_invincibility_blink(96);
        assert_eq!(player.animation_frame(), 247);
        assert_eq!(player.anim_delay, 0);
        // 下一拍 delay 已为 0：清闪烁标志，不再隐藏。
        player.tick_invulnerability();
        assert!(!player.knockback_flicker);
        player.anim_frame = 40;
        player.anim_delay = 3;
        player.apply_invincibility_blink(98);
        assert_eq!(player.animation_frame(), 40);
        assert_eq!(player.anim_delay, 3);
    }

    #[test]
    fn rolling_into_horizontal_wall_keeps_rolling_and_preserves_momentum() {
        let layout = wall_room(20);
        let mut player = Player::new_ready();
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        player.physics_active = true;
        player.position.y = 177;
        let mut dec = InputDecoder::new();
        let _ = decoder_tick(
            &mut player,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
        let right_down = Buttons {
            down: true,
            right: true,
            ..Buttons::none()
        };
        for _ in 0..120 {
            let _ = decoder_tick(&mut player, &layout, &mut dec, right_down);
        }
        assert_eq!(player.action, PlayerAction::Rolling);
        let stopped_x = player.position.x;
        assert_eq!(stopped_x, 156, "wall at col20 stops rolling center at x=156");
        assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
        // 旧 `CheckStopHorzMvmt` 对 Rolling 仅终止环，不清速度/加速度。
        assert_eq!(player.velocity_x.int, 1);
        assert_eq!(player.velocity_x.frac, 128);
        assert_eq!(player.accel_x, RUN_ACCEL);
        for _ in 0..20 {
            let _ = decoder_tick(&mut player, &layout, &mut dec, right_down);
        }
        assert_eq!(player.action, PlayerAction::Rolling);
        assert_eq!(player.position.x, stopped_x);
        assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
        assert_eq!(player.velocity_x.int, 1);
        assert_eq!(player.velocity_x.frac, 128);
        assert_eq!(player.accel_x, RUN_ACCEL);
    }

    #[test]
    fn low_health_beep_threshold_updates_through_tick() {
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.y = 177;
        let none = plain_intent(Buttons::none(), Buttons::none());
        for (energy, expected) in [(170u16, false), (169, true), (160, true), (150, true), (1, true)] {
            player.health = Health { energy };
            let _ = player.tick(&none, &layout);
            assert_eq!(player.low_health_beep, expected, "energy={energy}");
        }
    }

    #[test]
    fn energy_tank_count_collects_up_to_six_and_refills() {
        let mut player = Player::new_ready();
        assert_eq!(player.energy_tank_count(), 0);
        player.set_energy(300);

        player.collect_energy_tank();
        assert_eq!(player.energy_tank_count(), 1);
        assert_eq!(player.health.energy, 1999);

        for expected in 2u8..=6 {
            player.collect_energy_tank();
            assert_eq!(player.energy_tank_count(), expected);
            assert_eq!(player.health.energy, 999 + 1000 * u16::from(expected));
        }
        player.collect_energy_tank();
        assert_eq!(player.energy_tank_count(), 6);
        assert_eq!(player.health.energy, 6999);
    }

    #[test]
    fn energy_tank_count_setter_clamps_to_six() {
        let mut player = Player::new_ready();
        player.set_energy_tank_count(9);
        assert_eq!(player.energy_tank_count(), 6);
        player.set_energy_tank_count(3);
        assert_eq!(player.energy_tank_count(), 3);
    }

    #[test]
    fn add_health_bcd_matches_bytewise_decimal_semantics() {
        let mut player = Player::new_ready();
        player.set_energy(300);
        player.set_energy_tank_count(0);

        player.add_health_bcd(80);
        assert_eq!(player.health.energy, 350);
        player.add_health_bcd(512);
        assert_eq!(player.health.energy, 550);
        player.add_health_bcd(768);
        assert_eq!(player.health.energy, 850);

        // 0 罐满血 999；高字节比较超过上限时回落到 0x0999。
        player.set_energy(990);
        player.add_health_bcd(512);
        assert_eq!(player.health.energy, 999);

        // 低字节 BCD 加得 0x45 并带进位，高字节 0x09 + 0x00 + 进位 = 0x10；
        // 0 罐上限 0x0F 小于 0x10，按旧 AddHealth 回落到满血 999。
        player.set_energy(995);
        player.add_health_bcd(80);
        assert_eq!(player.health.energy, 999);
    }

    #[test]
    fn add_health_bcd_respects_tank_cap_and_updates_beep() {
        let mut player = Player::new_ready();
        player.set_energy_tank_count(5);
        player.set_energy(5900);
        player.add_health_bcd(512);
        assert_eq!(player.health.energy, 5999);

        player.set_energy_tank_count(6);
        player.set_energy(6900);
        player.add_health_bcd(512);
        assert_eq!(player.health.energy, 6999);

        // 低字节 0x60 + 0x50 进位进入高字节：0x0160 + 0x0050 → 0x0210（210）。
        player.set_energy(160);
        player.add_health_bcd(80);
        assert_eq!(player.health.energy, 210);
        assert!(!player.low_health_beep);
    }

    #[test]
    fn add_to_max_missiles_saturates_current_and_max() {
        let mut player = Player::new_ready();
        player.set_missiles(0);
        player.set_max_missiles(0);
        player.add_to_max_missiles(5);
        assert_eq!((player.missiles, player.max_missiles), (5, 5));

        player.set_missiles(250);
        player.set_max_missiles(250);
        player.add_to_max_missiles(75);
        assert_eq!((player.missiles, player.max_missiles), (255, 255));

        player.set_missiles(0);
        player.set_max_missiles(10);
        player.add_to_max_missiles(5);
        assert_eq!((player.missiles, player.max_missiles), (5, 15));
    }

    #[test]
    fn provisions_setters_update_semantic_state_and_gear_mapping() {
        let mut player = Player::new_ready();
        assert_eq!(player.gear_from_abilities(), 0);
        assert_eq!(player.health.energy, 300);

        player.set_energy(999);
        assert_eq!(player.health.energy, 999);
        assert!(!player.low_health_beep);
        player.set_energy(170);
        assert_eq!(player.health.energy, 170);
        assert!(!player.low_health_beep);
        player.set_energy(169);
        assert_eq!(player.health.energy, 169);
        assert!(player.low_health_beep);
        player.set_energy(1500);
        assert_eq!(player.health.energy, 1500);
        assert!(!player.low_health_beep);
        player.set_energy(12_000);
        assert_eq!(player.health.energy, 9999);

        let bits = [
            (AbilitySet::BOMBS, 1u8),
            (AbilitySet::HIGH_JUMP, 2),
            (AbilitySet::LONG_BEAM, 4),
            (AbilitySet::SCREW_ATTACK, 8),
            (AbilitySet::MORPH_BALL, 16),
            (AbilitySet::VARIA_SUIT, 32),
            (AbilitySet::WAVE_BEAM, 64),
            (AbilitySet::ICE_BEAM, 128),
        ];
        for (ability, gear_bit) in bits {
            let mut p = Player::new_ready();
            p.set_abilities(AbilitySet::empty().with(ability));
            assert_eq!(p.gear_from_abilities(), gear_bit, "ability={ability:?}");
        }
        let mut all = Player::new_ready();
        let mut set = AbilitySet::empty();
        for (ability, _) in bits {
            set = set.with(ability);
        }
        // MISSILES 无 gear 位，不应影响 gear 投影。
        let mut missiles_only = Player::new_ready();
        missiles_only.set_abilities(AbilitySet::empty().with(AbilitySet::MISSILES));
        assert_eq!(missiles_only.gear_from_abilities(), 0);
        all.set_abilities(set.with(AbilitySet::MISSILES));
        assert_eq!(all.gear_from_abilities(), 255);

        all.set_missiles(3);
        all.set_max_missiles(6);
        all.set_missile_mode(true);
        assert_eq!(all.missiles, 3);
        assert_eq!(all.max_missiles, 6);
        assert!(all.missile_mode);
        all.reset_to_new_life();
        assert_eq!(all.missiles, 0);
        assert_eq!(all.max_missiles, 0);
        assert!(!all.missile_mode);
        assert_eq!(all.abilities, AbilitySet::empty());
    }

    #[test]
    fn screw_attack_requires_animation_index_past_reset() {
        let mut player = Player::new_ready();
        player.action = PlayerAction::Running;
        player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
        player.force_anim_state_for_test(ANIM_SALTO, ANIM_SALTO);
        assert!(!player.screw_attack_active(), "animIndex 尚未越过 reset 不激活");
        player.force_anim_state_for_test(ANIM_SALTO, ANIM_SALTO + 1);
        assert!(player.screw_attack_active());
        player.force_anim_state_for_test(ANIM_JUMP, ANIM_JUMP + 1);
        assert!(!player.screw_attack_active(), "中性跳跃且未上升");
    }

    #[test]
    fn running_jump_with_direction_starts_jump_animation_immediately() {
        // ASM：起跳拍 `SetSamusJump`（reset=Jump、index=Jump-1 过渡帧、delay=4→3）
        // → 空中第一 tick 按住方向：`SamusRun_CheckHorzMovementMidair` 中
        // `lda SamusAccelY; bmi`（重力值 0x18/0x12 为正，永不成立）不拦截 →
        // `stx SamusDir; lda Table06+1,x; jmp SetSamusAnim`（reset=index=Jump、
        // delay=0）→ `SetSamusData` 的 `UpdateObjAnim(2)` 取 `ObjectAnimIndexTbl[12]`=16
        // 并 index+1（13）→ 上升中且 index > reset → `IsScrewAttackActive` 激活。
        let layout = floor_room();
        let mut player = Player::new_ready();
        player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
        let mut prev = Buttons::none();
        for _ in 0..8 {
            let held = Buttons {
                right: true,
                ..Buttons::none()
            };
            player.tick(&edge_intent(held, &mut prev), &layout);
        }
        assert_eq!(player.action, PlayerAction::Running);

        let jump_held = Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        };
        player.tick(&edge_intent(jump_held, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::Running);
        assert_eq!(player.anim_reset, ANIM_JUMP);
        assert_eq!(player.anim_index, ANIM_JUMP - 1);
        assert_eq!(player.anim_delay, 3);
        assert!(
            !player.screw_attack_active(),
            "起跳拍仍处于 Jump-1 过渡且 index < reset，不应激活螺旋攻击"
        );

        // 空中第一 tick：方向键 + 上升 → SetSamusAnim(Jump) 立即切到 Jump 帧。
        player.tick(&edge_intent(jump_held, &mut prev), &layout);
        assert_eq!(player.anim_reset, ANIM_JUMP);
        assert_eq!(player.anim_index, ANIM_JUMP + 1);
        assert_eq!(player.anim_delay, 2);
        assert!(
            player.screw_attack_active(),
            "上升中 index(13) > reset(12) 应激活螺旋攻击（ASM IsScrewAttackActive）"
        );
    }

    #[test]
    fn vertical_wrap_collision_checks_other_page_layout() {
        // 横滚房左缘 x<8：向下查撞点落在左邻名表页（旧 ObjectCheckMoveVertical /
        // CalculateFirstBGCollisionPoint x−rx 借位⇒hi 翻页）。本页可走、邻页下方固实
        // 必须阻挡；缺失翻页会导致 100% TAS f567 起误落地/误坠落。
        let active = room_with_passable(|_, _| true);
        let other = room_with_passable(|row, column| !(row == 16 && column == 31));
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.x = 2;
        player.position.y = 113;
        let mut scroll = player.scroll_state().clone();
        scroll.viewport.direction = ScrollDirection::Left;
        scroll.viewport.scroll_x = 146;
        player.set_scroll_state(scroll);
        let mut prev = Buttons::none();
        let intent = edge_intent(Buttons::none(), &mut prev);
        player.tick_with_other_layout(&intent, &active, Some(&other), 0);
        assert_eq!(player.position.y, 113, "横向滚动左缘查撞必须读另一页布局");
    }

    #[test]
    fn horizontal_collision_wraps_points_across_y_240_onto_other_page_in_vertical_rooms() {
        // 旧 CalculateFirstBGCollisionPoint / CalculateNextBGCollisionPoint：
        // 首点 Y = y - radius_y，借位再 -0x0F；逐点 Y += 8，Y>=240 时 Y += 15 并
        // 竖滚房翻页（横滚房不翻页）。f3043：y=237, ry=15, x=116 → 点 222/230/238/246(→5)，
        // 末点在另一页 row 0；f3157：y=238 → 点 223/231/239/247(→6)/255(→14)，跨 row0/1。
        // 本页行 27..29 可走、另一页 row 0 实心 → 必须阻挡。
        let active = room_with_passable(|_, _| true);
        let other = room_with_passable(|row, column| !(row == 0 && column == 12));
        let mut player = Player::new_ready();
        player.radius_y = 15;
        player.position = Position { x: 93, y: 237 };
        player.scroll.viewport.direction = ScrollDirection::Up;
        let room = RoomCollision {
            layout: &active,
            other_layout: Some(&other),
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        // 左移查撞：dist=12 → check_x=81（列 10）；点 222/230/238 行 27..29 本页可走，
        // 点 246→5 落另一页 row 0 列 10（可走）→ 通过。
        let other_row0_col12_solid = room_with_passable(|row, column| !(row == 0 && column == 12));
        let pass_room = RoomCollision {
            layout: &active,
            other_layout: Some(&other_row0_col12_solid),
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        assert!(
            player.check_move_horizontal_door(93, 12, false, pass_room),
            "竖滚房 Y 环绕落另一页 row 0 列 10 可走"
        );
    }

    #[test]
    fn horizontal_collision_y_wrap_blocks_on_other_page_row_zero_in_vertical_room() {
        // f3043：y=237, ry=15, x=116 → check_x=104（列 13）；点 222/230/238 本页可走，
        // 点 246 → Y'=5 落另一页 row 0 列 13 → 实心 → 必须阻挡。
        let active = room_with_passable(|_, _| true);
        let other = room_with_passable(|row, column| !(row == 0 && column == 13));
        let mut player = Player::new_ready();
        player.radius_y = 15;
        player.position = Position { x: 116, y: 237 };
        player.scroll.viewport.direction = ScrollDirection::Up;
        let room = RoomCollision {
            layout: &active,
            other_layout: Some(&other),
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        assert!(
            !player.check_move_horizontal_door(116, 12, false, room),
            "Y 环绕点落另一页 row 0 实心列必须阻挡"
        );
        // 另一页 row 0 可走、row 1 实心：f3157 型（点 255→14 落 row 1）。
        let other_row1 = room_with_passable(|row, column| !(row == 1 && column == 13));
        let room_row1 = RoomCollision {
            layout: &active,
            other_layout: Some(&other_row1),
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        let mut player2 = Player::new_ready();
        player2.radius_y = 15;
        player2.position = Position { x: 116, y: 238 };
        player2.scroll.viewport.direction = ScrollDirection::Up;
        assert!(
            !player2.check_move_horizontal_door(116, 12, false, room_row1),
            "点 255→14 落另一页 row 1 实心列必须阻挡"
        );
    }

    #[test]
    fn horizontal_collision_y_wrap_does_not_flip_page_in_horizontal_rooms() {
        // 横滚房 ScrollDir&2 != 0：Y 环绕不翻页，读本页 row 0/1（与竖滚房相反）。
        let active = room_with_passable(|row, column| !(row == 0 && column == 13));
        let other = room_with_passable(|_, _| true);
        let mut player = Player::new_ready();
        player.radius_y = 8;
        player.position = Position { x: 116, y: 238 };
        player.scroll.viewport.direction = ScrollDirection::Right;
        let room = RoomCollision {
            layout: &active,
            other_layout: Some(&other),
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        // y=238, ry=8：top=230 → 点 230（row28）、238（row29）、246→5（row0 本页列 13 实心）→ 阻挡。
        assert!(
            !player.check_move_horizontal_door(116, 12, false, room),
            "横滚房 Y 环绕读本页 row 0"
        );
    }

    #[test]
    fn horizontal_wrap_collision_checks_other_page_layout() {
        let active = room_with_passable(|_, _| true);
        let other = room_with_passable(|row, column| !((23..26).contains(&row) && column == 31));
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position.x = 4;
        player.position.y = 192;
        let mut scroll = player.scroll_state().clone();
        scroll.viewport.direction = ScrollDirection::Left;
        scroll.viewport.scroll_x = 148;
        player.set_scroll_state(scroll);
        let mut prev = Buttons::none();
        let held = Buttons {
            left: true,
            ..Buttons::none()
        };
        let intent = edge_intent(held, &mut prev);
        player.tick_with_other_layout(&intent, &active, Some(&other), 0);
        assert_eq!(player.position.x, 4, "横向滚动环绕查撞必须读另一页布局并挡住左墙");
    }

    impl Player {
        fn vel_y_zero_for_test(&mut self) {
            self.velocity_y.clear();
        }
    }

    #[test]
    fn animation_frame_tracks_selected_animation_table_entry() {
        let mut player = Player::new_ready();
        let table = assets::obj_anim_index_tbl();
        // reset=index=ANIM_SALTO（14）：advance 取表下一项（index 14→15→16）。
        player.force_anim_state_for_test(ANIM_SALTO, ANIM_SALTO);
        player.advance_animation_sequence(0);
        assert_eq!(player.animation_frame(), table[usize::from(ANIM_SALTO)]);
        player.advance_animation_sequence(0);
        assert_eq!(player.animation_frame(), table[usize::from(ANIM_SALTO) + 1]);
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

    #[test]
    fn task7_rolling_landing_bounces_like_oracle_f983() {
        // A 级实测（`/tmp/t7_extra_raw.jsonl`，100% TAS 逐帧）：
        // f982 y=199 x=187 speedY=2 vsubY=190 subY=118 accY=26 jumpD=138
        //      speedX=1 subX=176 secX=128 accX=48 max=24；
        // f983 y=200 x=189 speedY=254 vsubY=148 subY=78 accY=26 jumpD=137。
        // 旧 `SamusMoveVertically 07:E2E3`：滚球落地且 speedY≥2 时
        // `lsr speedY; ror vsubY` 后对 16 位速度取负，保留 accel_y 与 subY。
        let layout = bounce_room();
        let mut player = Player::new_ready();
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        player.physics_active = true;
        player.action = PlayerAction::Rolling;
        player.radius_y = ROLL_HALF_HEIGHT;
        player.position = Position { x: 187, y: 199 };
        player.velocity_y = Fixed { int: 2, frac: 190 };
        player.subpixel_y = 118;
        player.accel_y = 26;
        player.jump_displacement = 138;
        player.velocity_x = Fixed { int: 1, frac: 128 };
        player.subpixel_x = 176;
        player.accel_x = 48;
        player.max_speed_source = 24;
        player.facing = Facing::Right;
        pin_camera(&mut player, 148, ScrollDirection::Right);
        let room = RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.action, PlayerAction::Rolling);
        assert_eq!(player.position, Position { x: 189, y: 200 });
        assert_eq!(player.velocity_y, Fixed { int: 254, frac: 148 });
        assert_eq!(player.subpixel_y, 78);
        assert_eq!(player.accel_y, 26);
        assert_eq!(player.jump_displacement, 137);
        assert_eq!(player.velocity_x, Fixed { int: 1, frac: 128 });
        assert_eq!(player.subpixel_x, 48);
        assert!(!player.take_footstep(), "滚球弹起不得触发落地脚步");
    }

    #[test]
    fn task7_rolling_landing_with_small_speed_stays_down() {
        // speedY 字节 < 2（`lsr; beq @landingNoBounce`）：不弹起，清竖直速度/加速度。
        let layout = bounce_room();
        let room = RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };

        // 字节部为 1：dy=1，落地停住。
        let mut player = Player::new_ready();
        player.action = PlayerAction::Rolling;
        player.radius_y = ROLL_HALF_HEIGHT;
        player.position = Position { x: 128, y: 200 };
        player.velocity_y = Fixed { int: 1, frac: 0 };
        player.subpixel_y = 0;
        player.accel_y = 26;
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.position, Position { x: 128, y: 200 });
        assert_eq!(player.velocity_y, Fixed::ZERO);
        assert_eq!(player.accel_y, 0);
        assert_eq!(player.subpixel_y, 26);
        assert!(!player.take_footstep());

        // 字节部为 0、但速度进位使 dy=1（frac=200, subpixel=100, accel=26）：
        // 仍走落地停住；subpixel 余数 70 原样保留。
        let mut player = Player::new_ready();
        player.action = PlayerAction::Rolling;
        player.radius_y = ROLL_HALF_HEIGHT;
        player.position = Position { x: 128, y: 200 };
        player.velocity_y = Fixed { int: 0, frac: 200 };
        player.subpixel_y = 100;
        player.accel_y = 26;
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.position, Position { x: 128, y: 200 });
        assert_eq!(player.velocity_y, Fixed::ZERO);
        assert_eq!(player.accel_y, 0);
        assert_eq!(player.subpixel_y, 70);
        assert!(!player.take_footstep());
    }

    #[test]
    fn task7_non_rolling_landing_keeps_stop_and_footstep() {
        // 非滚球落地分支不变：清竖直速度/加速度，并置 `landed_no_ball` 脚步请求。
        let layout = bounce_room();
        let mut player = Player::new_ready();
        player.action = PlayerAction::Standing;
        player.position = Position { x: 128, y: 193 };
        player.velocity_y = Fixed { int: 2, frac: 0 };
        player.subpixel_y = 0;
        player.accel_y = 26;
        let room = RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.position, Position { x: 128, y: 193 });
        assert_eq!(player.velocity_y, Fixed::ZERO);
        assert_eq!(player.accel_y, 0);
        assert!(player.take_footstep(), "非滚球落地仍须播落地脚步");
    }

    #[test]
    fn task7_upward_blocked_still_halves_velocity_and_stays_in_place() {
        // 向上被挡分支不变：`lsr speedY; ror vsubY` 半速反弹、y 不前进。
        let layout = room_with_passable(|row, _| row < 22);
        let mut player = Player::new_ready();
        player.action = PlayerAction::Jumping;
        player.radius_y = ROLL_HALF_HEIGHT;
        player.position = Position { x: 128, y: 192 };
        player.velocity_y = Fixed { int: 253, frac: 0 };
        player.subpixel_y = 0;
        player.accel_y = 24;
        let room = RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.position, Position { x: 128, y: 192 });
        assert_eq!(player.velocity_y, Fixed { int: 254, frac: 140 });
        assert_eq!(player.accel_y, 24);
        assert!(!player.take_footstep());
    }

    #[test]
    fn invincibility_blink_hides_samus_on_even_frame_count_only() {
        let mut player = Player::new_ready();
        player.knockback_flicker = true;
        player.anim_delay = 5;
        let frame_before = player.animation_frame();
        // 奇数 FrameCount：不隐藏，动画状态不动。
        player.apply_invincibility_blink(97);
        assert_eq!(player.animation_frame(), frame_before);
        assert_eq!(player.anim_delay, 5);
        // 偶数 FrameCount：清 animDelay 并写 `_id_FrameNone`(0xF7)。
        player.apply_invincibility_blink(96);
        assert_eq!(player.animation_frame(), 247);
        assert_eq!(player.anim_delay, 0);
        // 无闪烁标志（炸弹/碰撞路径）时即使偶帧也不隐藏。
        let mut bombed = Player::new_ready();
        bombed.knockback_flicker = false;
        let frame = bombed.animation_frame();
        bombed.apply_invincibility_blink(96);
        assert_eq!(bombed.animation_frame(), frame);
    }

    #[test]
    fn vertical_scroll_trigger_uses_neighbor_layout_for_same_tick_horizontal_collision() {
        // 旧 `MoveSamusDown` → `ScrollDown 07:E519` → `CheckUpdateNameTable 07:E54A`
        // → `SetupRoom 07:EA2B` → `DrawRoom 07:EAAA` 在竖向移动内同步完成，同迭代
        // 后随横向移动读取新房间瓦片（A 级 f10005 room 8→6 丢 1px 根因）。
        assert!(game_data::assets::ensure_ready(), "资产包未就绪");
        let world = game_data::assets::world_map();
        let cell = (0..31u8)
            .flat_map(|y| (0..32u8).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let i = usize::from(y) * 32 + usize::from(x);
                world[i] != 255 && world[i + 32] != 255
            })
            .expect("世界图应有带下方邻房的格子");
        let old_layout = room_with_passable(|_, _| false);
        let new_layout = room_with_passable(|_, _| true);
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.action = PlayerAction::Running;
        player.position = Position { x: 284, y: 223 };
        player.velocity_x = Fixed { int: 1, frac: 0 };
        player.subpixel_x = 0;
        player.accel_x = 0;
        player.velocity_y = Fixed { int: 1, frac: 0 };
        player.subpixel_y = 0;
        player.accel_y = 0;
        player.scroll.viewport.map_x = cell.0;
        player.scroll.viewport.map_y = cell.1;
        player.scroll.viewport.scroll_y = 0;
        player.scroll.viewport.direction = ScrollDirection::Down;
        let room = RoomCollision {
            layout: &old_layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: Some(&new_layout),
            elevator: None,
        };
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.position.y, 224, "竖移 1px");
        assert!(player.scroll_state().runtime.pending_room.is_some());
        assert_eq!(player.position.x, 285, "换房同 tick 横向移动用新房间布局");
    }

    #[test]
    fn vertical_scroll_multi_pixel_speed_switches_collision_layout_within_tick() {
        // 竖直速度 int=2 从 scr_y=131 起步，第 2 像素跨过 Down 阈值 $84（132）触发换房，
        // 同 tick 后续横向移动必须立刻用新房间布局（审查 P0-2 回归）。
        assert!(game_data::assets::ensure_ready(), "资产包未就绪");
        let world = game_data::assets::world_map();
        let cell = (0..31u8)
            .flat_map(|y| (0..32u8).map(move |x| (x, y)))
            .find(|&(x, y)| {
                let i = usize::from(y) * 32 + usize::from(x);
                world[i] != 255 && world[i + 32] != 255
            })
            .expect("世界图应有带下方邻房的格子");
        let old_layout = room_with_passable(|_, _| false);
        let new_layout = room_with_passable(|_, _| true);
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.action = PlayerAction::Running;
        player.position = Position { x: 284, y: 131 };
        player.velocity_x = Fixed { int: 1, frac: 0 };
        player.subpixel_x = 0;
        player.accel_x = 0;
        player.velocity_y = Fixed { int: 2, frac: 0 };
        player.subpixel_y = 0;
        player.accel_y = 0;
        player.scroll.viewport.map_x = cell.0;
        player.scroll.viewport.map_y = cell.1;
        player.scroll.viewport.scroll_y = 0;
        player.scroll.viewport.direction = ScrollDirection::Down;
        let room = RoomCollision {
            layout: &old_layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: Some(&new_layout),
            elevator: None,
        };
        player.step_physics(&Buttons::none(), room);
        assert_eq!(player.position.y, 133, "竖移 2px");
        assert!(player.scroll_state().runtime.pending_room.is_some());
        assert_eq!(player.position.x, 285, "跨阈值同 tick 横向移动用新房间布局");

        // 对照：未提供邻房布局时仍按旧布局碰撞，横向像素被挡。
        let mut blocked = Player::new_ready();
        blocked.physics_active = true;
        blocked.action = PlayerAction::Running;
        blocked.position = Position { x: 284, y: 131 };
        blocked.velocity_x = Fixed { int: 1, frac: 0 };
        blocked.subpixel_x = 0;
        blocked.accel_x = 0;
        blocked.velocity_y = Fixed { int: 1, frac: 0 };
        blocked.subpixel_y = 0;
        blocked.accel_y = 0;
        blocked.scroll.viewport.map_x = cell.0;
        blocked.scroll.viewport.map_y = cell.1;
        blocked.scroll.viewport.scroll_y = 0;
        blocked.scroll.viewport.direction = ScrollDirection::Down;
        let room = RoomCollision {
            layout: &old_layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        blocked.step_physics(&Buttons::none(), room);
        assert_eq!(blocked.position.y, 132);
        assert_eq!(blocked.position.x, 284, "未传入邻房布局时保持旧行为");
    }

    #[test]
    fn lava_requires_horizontal_scroll_and_bottom_band() {
        // 旧 `IsSamusInLava 07:E25D`：ScrollDir 0/1（竖滚房）直接返回不在岩浆；
        // 横滚房且 `Samus.y > 0xD8` 才在岩浆里；`LavaAndMoveCheck 07:E269` 写
        // `SamusInvincibleDelay=$32` 与 `SamusKnockbackDir=$FF`（不击退）。
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position = Position { x: 128, y: 217 };
        player.scroll.viewport.direction = ScrollDirection::Left;
        player.set_frame_count(2);
        player.lava_and_move_check();
        assert!(player.in_lava(), "横滚房 y>0xD8 触发岩浆");
        assert_eq!(player.invulnerable_frames, LAVA_INVULNERABLE_FRAMES);
        assert_eq!(player.knockback_dir, None, "岩浆不设置水平击退方向");

        player.position.y = 216;
        player.lava_and_move_check();
        assert!(!player.in_lava(), "y==0xD8 不触发岩浆");

        player.position.y = 220;
        player.scroll.viewport.direction = ScrollDirection::Up;
        player.lava_and_move_check();
        assert!(!player.in_lava(), "竖滚房（上）不触发岩浆");
        player.scroll.viewport.direction = ScrollDirection::Down;
        player.lava_and_move_check();
        assert!(!player.in_lava(), "竖滚房（下）不触发岩浆");

        player.scroll.viewport.direction = ScrollDirection::Right;
        player.lava_and_move_check();
        assert!(player.in_lava(), "横滚房（右）同样触发岩浆");

        let mut wrapped = Player::new_ready();
        wrapped.physics_active = true;
        wrapped.position = Position { x: 128, y: 256 + 220 };
        wrapped.scroll.viewport.direction = ScrollDirection::Left;
        wrapped.set_frame_count(2);
        wrapped.lava_and_move_check();
        assert!(wrapped.in_lava(), "y 高位按低 8 位判断");
    }

    #[test]
    fn lava_damage_follows_frame_count_cadence_and_varia_halving() {
        // 旧 `LavaAndMoveCheck 07:E290-E29D`：`(FrameCount>>1)&3==0` 才扣 7 BCD；
        // 有 Varia 时 `lsr` 进位（仅奇数帧触发）并由 `SubtractHealth` 半伤（7→3）。
        let damage_tick = |frame_count: u8, varia: bool| -> Player {
            let mut player = Player::new_ready();
            player.physics_active = true;
            player.position = Position { x: 128, y: 220 };
            player.scroll.viewport.direction = ScrollDirection::Left;
            if varia {
                player.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
            }
            player.set_frame_count(frame_count);
            player.lava_and_move_check();
            player
        };

        for frame_count in [0u8, 1, 8, 9] {
            let player = damage_tick(frame_count, false);
            assert_eq!(player.health, Health { energy: 293 }, "FC={frame_count} 无 Varia 扣 7");
            assert_eq!(player.invulnerable_frames, LAVA_INVULNERABLE_FRAMES);
            assert!(
                matches!(player.lava_events.last(), Some(PlayerEvent::Damaged { .. })),
                "岩浆伤害应产出 Damaged 事件"
            );
        }
        assert_eq!(damage_tick(2, false).health, Health { energy: 300 }, "FC=2 不扣血");
        assert!(damage_tick(0, false).lava_sound_requested, "FC 0 播跳跃 SFX");
        assert!(!damage_tick(1, false).lava_sound_requested, "FC 1 不播跳跃 SFX");

        for frame_count in [1u8, 9] {
            let player = damage_tick(frame_count, true);
            assert_eq!(player.health, Health { energy: 297 }, "FC={frame_count} Varia 扣 3");
        }
        assert_eq!(
            damage_tick(0, true).health,
            Health { energy: 300 },
            "Varia 偶数帧不扣血"
        );
        assert_eq!(
            damage_tick(8, true).health,
            Health { energy: 300 },
            "Varia 偶数帧不扣血"
        );
    }

    #[test]
    fn lava_halves_vertical_and_horizontal_displacement() {
        let layout = room_with_passable(|_, _| true);
        let room = || RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };

        // 向下：非岩浆 5px；岩浆里 `>>2` 得 1px。
        let mut dry_down = Player::new_ready();
        dry_down.physics_active = true;
        dry_down.position = Position { x: 128, y: 200 };
        dry_down.scroll.viewport.direction = ScrollDirection::Left;
        dry_down.velocity_y = Fixed { int: 5, frac: 0 };
        dry_down.accel_y = 0;
        dry_down.step_physics(&Buttons::none(), room());
        assert!(!dry_down.in_lava());
        assert_eq!(dry_down.position.y, 205, "非岩浆下落 5px");

        let mut wet_down = Player::new_ready();
        wet_down.physics_active = true;
        wet_down.position = Position { x: 128, y: 220 };
        wet_down.scroll.viewport.direction = ScrollDirection::Left;
        wet_down.velocity_y = Fixed { int: 5, frac: 0 };
        wet_down.accel_y = 0;
        wet_down.step_physics(&Buttons::none(), room());
        assert!(wet_down.in_lava());
        assert_eq!(wet_down.position.y, 221, "岩浆下落 5>>2=1px");

        // 向上：非岩浆 4px；岩浆里 `>>1` 得 2px。
        let mut dry_up = Player::new_ready();
        dry_up.physics_active = true;
        dry_up.position = Position { x: 128, y: 200 };
        dry_up.scroll.viewport.direction = ScrollDirection::Left;
        dry_up.velocity_y = Fixed { int: 252, frac: 0 };
        dry_up.accel_y = 0;
        dry_up.step_physics(&Buttons::none(), room());
        assert_eq!(dry_up.position.y, 196, "非岩浆上升 4px");

        let mut wet_up = Player::new_ready();
        wet_up.physics_active = true;
        wet_up.position = Position { x: 128, y: 220 };
        wet_up.scroll.viewport.direction = ScrollDirection::Left;
        wet_up.velocity_y = Fixed { int: 252, frac: 0 };
        wet_up.accel_y = 0;
        wet_up.step_physics(&Buttons::none(), room());
        assert!(wet_up.in_lava());
        assert_eq!(wet_up.position.y, 218, "岩浆上升 4>>1=2px");

        // 水平：非岩浆 2px；岩浆里 `>>1` 得 1px（`accel_y!=0` 保留 max_speed_source）。
        let mut dry_x = Player::new_ready();
        dry_x.physics_active = true;
        dry_x.position = Position { x: 128, y: 200 };
        dry_x.scroll.viewport.direction = ScrollDirection::Left;
        dry_x.velocity_x = Fixed { int: 2, frac: 0 };
        dry_x.accel_x = 0;
        dry_x.accel_y = 1;
        dry_x.max_speed_source = 64;
        dry_x.step_physics(&Buttons::none(), room());
        assert_eq!(dry_x.position.x, 130, "非岩浆水平 2px");

        let mut wet_x = Player::new_ready();
        wet_x.physics_active = true;
        wet_x.position = Position { x: 128, y: 220 };
        wet_x.scroll.viewport.direction = ScrollDirection::Left;
        wet_x.in_lava = true;
        wet_x.velocity_x = Fixed { int: 2, frac: 0 };
        wet_x.accel_x = 0;
        wet_x.accel_y = 1;
        wet_x.max_speed_source = 64;
        wet_x.step_physics(&Buttons::none(), room());
        assert!(wet_x.in_lava());
        assert_eq!(wet_x.position.x, 129, "岩浆水平 2>>1=1px");
    }

    #[test]
    fn lava_rejump_quirk_restarts_jump_in_jumping_and_running() {
        // 旧 `SamusJump 07:D030-07:D03B` / `SamusRun 07:CD0E-07:CD40`：岩浆中
        // 按跳可再次起跳（`SetSamusJump`），且跳过本拍落地回站立判定（D4 保留 quirk）。
        let layout = room_with_passable(|_, _| true);
        let room = || RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: None,
        };
        let jump_changed = plain_intent(
            Buttons {
                jump: true,
                ..Buttons::none()
            },
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );

        // Jumping 态：在岩浆里按跳 → 再次起跳（y 因位移减半只上升 2px）。
        let mut jumping = Player::new_ready();
        jumping.physics_active = true;
        jumping.action = PlayerAction::Jumping;
        jumping.position = Position { x: 128, y: 220 };
        jumping.scroll.viewport.direction = ScrollDirection::Left;
        jumping.in_lava = true;
        let _ = jumping.tick_with_room(&jump_changed, room());
        assert_eq!(jumping.action, PlayerAction::Jumping);
        assert!(jumping.take_jump_sound(), "岩浆再跳应播跳跃 SFX");
        assert_eq!(jumping.position.y, 218, "再跳上升 4>>1=2px");

        // 对照：不在岩浆时 Jumping 态不触发再跳，accel_y==0 → 回站立。
        let mut dry = Player::new_ready();
        dry.physics_active = true;
        dry.action = PlayerAction::Jumping;
        dry.position = Position { x: 128, y: 200 };
        dry.scroll.viewport.direction = ScrollDirection::Left;
        dry.in_lava = false;
        dry.accel_y = 0;
        let _ = dry.tick_with_room(&jump_changed, room());
        assert_eq!(dry.action, PlayerAction::Standing, "非岩浆按跳不触发再跳");

        // Running 态（空中径）：岩浆里按跳 → 再跳并切 MAX_SPEED_AIR。
        let mut running = Player::new_ready();
        running.physics_active = true;
        running.action = PlayerAction::Running;
        running.position = Position { x: 128, y: 220 };
        running.scroll.viewport.direction = ScrollDirection::Left;
        running.in_lava = true;
        running.accel_y = FALL_ACCEL;
        let _ = running.tick_with_room(&jump_changed, room());
        assert!(running.take_jump_sound(), "岩浆空中再跳应播跳跃 SFX");
        assert_eq!(running.position.y, 218, "再跳上升 4>>1=2px");
        assert_eq!(running.max_speed_source, MAX_SPEED_AIR);
    }
    #[test]
    fn elevator_ride_keeps_front_standing_pose_and_ignores_up_until_stop() {
        // 旧 `ElevatorIdle 07:D7D1`：乘梯启动置 `SetSamusAnim(ObjAnim_SamusFront)`；
        // `SamusElevator 07:D423`：移动相位只在奇数 FrameCount 帧调 `UpdateObjAnim`，
        // 方向键/开火不改动作；到站 `ElevatorStop`→`SetSamusStand` 按 up 才上指。
        let layout = room_with_passable(|_, _| true);
        let elevator = ElevatorSolid {
            position_x: 128,
            position_y: 131,
        };
        let room = RoomCollision {
            layout: &layout,
            other_layout: None,
            active_page: 0,
            scroll_up_layout: None,
            scroll_down_layout: None,
            elevator: Some(elevator),
        };
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position = Position { x: 128, y: 113 };
        // 先置非正面动画（侧向站立），使 begin_elevator_ride 的 SetSamusAnim(Front)
        // 可被观察到；否则初始即 Front 时本断言无判别力。
        player.set_samus_anim(ANIM_STAND);
        assert_eq!(player.animation_reset_index(), ANIM_STAND);
        player.begin_elevator_ride();
        assert_eq!(player.action, PlayerAction::Elevator);
        assert_eq!(player.animation_reset_index(), ANIM_FRONT);
        assert_eq!(player.anim_index, ANIM_FRONT);
        assert_eq!(player.anim_delay, 0);

        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let shoot = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let mut prev = Buttons::none();
        let intent = edge_intent(up, &mut prev);
        // 奇数 FrameCount 帧推进动画 → 取 SamusFront 单帧 7、animIndex 前进、delay=1；
        // 输入 up 不改动作。
        player.set_frame_count(1);
        let _ = player.tick_with_room(&intent, room);
        assert_eq!(player.action, PlayerAction::Elevator);
        assert_eq!(player.animation_frame(), 7);
        assert_eq!(player.anim_index, ANIM_FRONT.wrapping_add(1), "奇数帧应推进走表");
        assert_eq!(player.anim_delay, 1);
        // 偶数帧 `lsr; bcc RTS` 不推进：走表位置与 delay 不变。
        player.set_frame_count(2);
        let _ = player.tick_with_room(&intent, room);
        assert_eq!(player.animation_frame(), 7);
        assert_eq!(player.anim_index, ANIM_FRONT.wrapping_add(1));
        assert_eq!(player.anim_delay, 1);
        assert_eq!(player.action, PlayerAction::Elevator);
        // 同时按住 shoot 也不改动作（乘梯期间无发射/无动作分派）。
        let mut prev2 = Buttons::none();
        let intent2 = edge_intent(shoot, &mut prev2);
        player.set_frame_count(3);
        let _ = player.tick_with_room(&intent2, room);
        assert_eq!(player.action, PlayerAction::Elevator);
        assert_eq!(player.animation_frame(), 7);

        // 到站 `ElevatorStop`：按 up → AimingUp/ANIM_POINT_UP；否则 Stand/ANIM_STAND。
        let mut arrived = player.clone();
        arrived.finish_elevator_ride(&up);
        assert_eq!(arrived.action, PlayerAction::AimingUp);
        assert_eq!(arrived.animation_reset_index(), ANIM_POINT_UP);
        let mut arrived_plain = player;
        arrived_plain.finish_elevator_ride(&Buttons::none());
        assert_eq!(arrived_plain.action, PlayerAction::Standing);
        assert_eq!(arrived_plain.animation_reset_index(), ANIM_STAND);
    }

    #[test]
    fn export_import_snapshot_round_trips_all_persisted_fields() {
        let mut player = Player::new_ready();
        player.action = PlayerAction::Rolling;
        player.facing = Facing::Left;
        player.position = Position { x: 321, y: 222 };
        player.health.energy = 777;
        player.energy_tank_count = 3;
        player.abilities = AbilitySet::MISSILES;
        player.missiles = 11;
        player.max_missiles = 55;
        player.missile_mode = true;
        player.invulnerable_frames = 42;
        player.story_invulnerable = true;
        player.knockback_dir = Some(Facing::Right);
        player.knockback_flicker = true;
        player.hit_pending = true;
        player.death_frame_counter = 9;
        player.explode_draw_counter = 13;
        player.suppress_invincibility_blink = true;
        player.low_health_beep = true;
        player.on_elevator = true;
        player.in_lava = true;
        player.door_data = 2;
        player.door_direction = -1;
        player.radius_y = 7;
        player.physics_active = true;
        player.load_consumed_frame = true;
        player.load_deferred_horz_px = -21;
        player.vertical_page_flip = true;
        player.velocity_x = Fixed { int: 3, frac: 200 };
        player.velocity_y = Fixed { int: 250, frac: 7 };
        player.accel_x = -5;
        player.accel_y = 6;
        player.subpixel_x = 12;
        player.subpixel_y = 34;
        player.jump_displacement = 45;
        player.max_speed_source = 2;
        player.anim_reset = 4;
        player.anim_index = 5;
        player.anim_delay = 6;
        player.anim_frame = 7;
        player.on_ground = false;
        player.walk_sound_delay = 8;
        player.death_complete = true;
        player.frame_count = 99;
        player.footstep_requested = true;
        player.walk_sound_requested = true;
        player.jump_sound_requested = true;
        let snapshot = player.export_snapshot();

        let mut restored = Player::new_ready();
        assert!(restored.import_snapshot(&snapshot));
        assert_eq!(restored.export_snapshot(), snapshot);
        assert!(!restored.take_footstep());
        assert!(!restored.take_walk_sound());
        assert!(!restored.take_jump_sound());
    }

    #[test]
    fn import_snapshot_rejects_invalid_door_fields_without_mutation() {
        let mut player = Player::new_ready();
        let before = player.export_snapshot();
        let mut bad = before.clone();
        bad.door_data = 3;
        assert!(!player.import_snapshot(&bad));
        assert_eq!(player.export_snapshot(), before);
        let mut bad = before.clone();
        bad.door_direction = 0;
        assert!(!player.import_snapshot(&bad));
        assert_eq!(player.export_snapshot(), before);
    }

    // ---- Phase 1 M2 Task 3：现代下蹲状态机 ----

    fn modern_player(rules: ModernRules) -> Player {
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position = Position { x: 128, y: 177 };
        player.set_modern_rules(rules);
        player
    }

    fn modern_low_ceiling_room() -> RoomLayout {
        // 行 20 固实作为低天花板（真实站立 y=177 的站立盒顶 162 所在行）；
        // 行 21..23 可通行（蹲姿高度），行 24 起为地面。
        room_with_passable(|row, _| row != 20 && row < 24)
    }

    #[test]
    fn modern_crouch_enters_from_standing_on_changed_down() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
        assert_eq!(player.modern_crouch_timer, 0);
        assert_eq!(player.action, PlayerAction::Standing);
        // 保持按住 down 不站起、不变形。
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn modern_crouch_enters_from_aiming_up_on_changed_down() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::AimingUp);
        let down_while_up = Buttons {
            up: true,
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down_while_up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn modern_running_with_down_does_not_crouch() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        for _ in 0..6 {
            let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        }
        assert_eq!(player.action, PlayerAction::Running);
        let right_down = Buttons {
            right: true,
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(right_down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.action, PlayerAction::Running);
    }

    #[test]
    fn modern_crouch_stands_up_on_changed_up_and_respects_diagonal_lock() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);

        // 斜下锁定（DiagonalAim::Down）时按上不站起。
        player.diagonal_aim_state = DiagonalAim::Down;
        player.modern_aim = ModernAim::DiagonalDown;
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);

        // 无锁定时按上站起：按 MZM `SamusSetPose` timer=6，先回到 Standing，6 帧后才 AimingUp。
        player.diagonal_aim_state = DiagonalAim::None;
        player.modern_aim = ModernAim::Forward;
        prev = Buttons::none();
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.modern_crouch_timer, 6);
        assert_eq!(player.action, PlayerAction::Standing);
        for expected in (1..=5u8).rev() {
            let _ = player.tick(&edge_intent(up, &mut prev), &layout);
            assert_eq!(player.modern_crouch_timer, expected);
            assert_eq!(player.action, PlayerAction::Standing);
        }
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, 0);
        assert_eq!(player.action, PlayerAction::AimingUp);
    }

    #[test]
    fn modern_crouch_timer_stands_on_seventh_held_tick() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        for tick in 1..=6u8 {
            let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
            assert_eq!(player.modern_pose, ModernPose::Crouching, "tick {tick} 仍应下蹲");
            assert_eq!(player.modern_crouch_timer, tick, "tick {tick} 计时");
        }
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        // MZM `SamusStanding` 每帧递减 `timer`：站起时保留计时值（6），随后逐帧回 0，
        // 站起后短时窗口内不会立刻正上瞄准。
        assert_eq!(player.modern_crouch_timer, 6);
    }

    #[test]
    fn modern_crouch_timer_resets_when_forward_released() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        for _ in 0..2 {
            let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        }
        assert_eq!(player.modern_crouch_timer, 2);
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, 0);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
    }

    #[test]
    fn modern_crouch_jump_requires_headroom() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        let jump = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(jump, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.action, PlayerAction::Jumping);
        assert!(tick.events.contains(&PlayerEvent::Jumped));

        // 低天花板（真实地面蹲姿中心 y=181 → 站立中心 y=177、站立盒顶 162 所在行 20 固实）阻止蹲跳。
        let low = modern_low_ceiling_room();
        let mut blocked = modern_player(ModernRules::phase1());
        blocked.position = Position { x: 128, y: 181 };
        blocked.modern_pose = ModernPose::Crouching;
        blocked.action = PlayerAction::Standing;
        let mut prev = Buttons::none();
        let tick = blocked.tick(&edge_intent(jump, &mut prev), &low);
        assert_eq!(blocked.modern_pose, ModernPose::Crouching);
        assert_eq!(blocked.action, PlayerAction::Standing);
        assert!(!tick.events.contains(&PlayerEvent::Jumped));
    }

    #[test]
    fn modern_crouch_stand_up_and_timer_blocked_by_low_ceiling() {
        let low = modern_low_ceiling_room();
        let mut player = modern_player(ModernRules::phase1());
        player.position = Position { x: 128, y: 181 };
        player.modern_pose = ModernPose::Crouching;
        player.action = PlayerAction::Standing;
        let mut prev = Buttons::none();
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &low);
        assert_eq!(player.modern_pose, ModernPose::Crouching, "低天花板阻止按上站起");

        // 按住面向前进方向时计时不递增（blocked 短路）。
        let mut player = modern_player(ModernRules::phase1());
        player.position = Position { x: 128, y: 181 };
        player.modern_pose = ModernPose::Crouching;
        player.action = PlayerAction::Standing;
        let mut prev = Buttons::none();
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &low);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.modern_crouch_timer, 0);
    }

    #[test]
    fn modern_crouch_morphs_only_with_morph_ball_and_second_down() {
        let layout = floor_room();
        // 持变形球：再次按下 down → Rolling。
        let mut with_morph = modern_player(ModernRules::phase1());
        with_morph.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = with_morph.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(with_morph.modern_pose, ModernPose::Crouching);
        let _ = with_morph.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        let _ = with_morph.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(with_morph.action, PlayerAction::Rolling);
        assert_eq!(with_morph.modern_pose, ModernPose::Standing);

        // 无变形球：再次按下 down 不 Rolling，保持下蹲。
        let mut without_morph = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let _ = without_morph.tick(&edge_intent(down, &mut prev), &layout);
        let _ = without_morph.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        let _ = without_morph.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(without_morph.action, PlayerAction::Standing);
        assert_eq!(without_morph.modern_pose, ModernPose::Crouching);
    }

    #[test]
    fn modern_crouch_turns_facing_and_stays_crouching() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        let left = Buttons {
            left: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(left, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.facing, Facing::Left);
    }

    #[test]
    fn modern_crouch_forbids_up_aim_and_fires_forward() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        // 斜下锁定阻止站起；同帧开火保持向前（不因 up 变成正上）。
        player.diagonal_aim_state = DiagonalAim::Down;
        player.modern_aim = ModernAim::DiagonalDown;
        let up_shoot = Buttons {
            up: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(up_shoot, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Right,
                origin: Position { x: 128, y: 181 },
            })
        );
    }

    #[test]
    fn modern_crouch_entry_fires_on_same_frame_edge() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::Forwards,
                facing: Facing::Right,
                origin: Position { x: 128, y: 181 },
            })
        );
    }

    #[test]
    fn modern_enabled_without_crouch_disables_nes_down_roll() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules {
            enabled: true,
            crouch: false,
            diagonal_aim: false,
            air_down_aim: false,
        });
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn modern_diagonal_aim_only_disables_nes_down_roll() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules {
            enabled: true,
            crouch: false,
            diagonal_aim: true,
            air_down_aim: false,
        });
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn modern_rules_off_keeps_nes_down_roll_behavior() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::off());
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.action, PlayerAction::Rolling);
    }

    #[test]
    fn modern_state_resets_on_death_respawn_elevator_and_roll() {
        let dirty = |player: &mut Player| {
            player.action = PlayerAction::Standing;
            player.position.y += i32::from(CROUCH_CENTER_SHIFT);
            player.modern_pose = ModernPose::Crouching;
            player.modern_aim = ModernAim::DiagonalUp;
            player.diagonal_aim_state = DiagonalAim::Up;
            player.modern_crouch_timer = 4;
        };
        let assert_clean = |player: &Player, label: &str| {
            assert_eq!(player.modern_pose, ModernPose::Standing, "{label}: pose");
            assert_eq!(player.modern_aim, ModernAim::Forward, "{label}: aim");
            assert_eq!(player.diagonal_aim_state, DiagonalAim::None, "{label}: diagonal");
            assert_eq!(player.modern_crouch_timer, 0, "{label}: timer");
        };

        let mut player = modern_player(ModernRules::phase1());
        dirty(&mut player);
        player.reset_to_new_life();
        assert_clean(&player, "reset_to_new_life");
        assert_eq!(player.modern_rules(), ModernRules::phase1(), "重开保留规则集");

        dirty(&mut player);
        let _ = player.force_death();
        assert_clean(&player, "force_death");

        dirty(&mut player);
        let _ = player.force_explosion_death();
        assert_clean(&player, "force_explosion_death");

        dirty(&mut player);
        player.begin_elevator_ride();
        assert_clean(&player, "begin_elevator_ride");

        dirty(&mut player);
        player.finish_elevator_ride(&Buttons::none());
        assert_clean(&player, "finish_elevator_ride");

        dirty(&mut player);
        player.set_roll_pose();
        assert_clean(&player, "set_roll_pose");
    }

    // ---- Phase 1 M2 Task 4：蹲姿碰撞/受击高度 ----

    #[test]
    fn modern_crouch_hitbox_matches_mzm_top_and_keeps_feet() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        assert_eq!(player.collision_half_height(), HALF_HEIGHT);
        assert_eq!(player.standing_clearance_half_height(), HALF_HEIGHT);
        let standing_y = player.position.y;
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.radius_y, HALF_HEIGHT, "radius_y 不因现代下蹲改变");
        assert_eq!(player.collision_half_height(), CROUCH_HALF_HEIGHT);
        assert_eq!(player.standing_clearance_half_height(), HALF_HEIGHT);
        let crouched_y = player.position.y;
        assert_eq!(crouched_y, standing_y + i32::from(CROUCH_CENTER_SHIFT));
        // 对称半径映射：顶 (y+4)-11 = y-7（比站立 y-15 低 8px），底 (y+4)+11 = y+15（脚底不动）。
        assert_eq!(crouched_y - i32::from(CROUCH_HALF_HEIGHT), standing_y - 7);
        assert_eq!(
            crouched_y + i32::from(CROUCH_HALF_HEIGHT),
            standing_y + i32::from(HALF_HEIGHT)
        );
        // 蹲姿保持多帧不因半径变小而下坠（check_move_down 走蹲姿高度 11）。
        for _ in 0..5 {
            let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        }
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.position.y, crouched_y, "蹲姿脚底保持贴地");
        // 站起后中心/半径恢复。
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.position.y, standing_y);
        assert_eq!(player.collision_half_height(), HALF_HEIGHT);
    }

    #[test]
    fn modern_crouch_rules_off_restores_standing_height() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        // 关闭规则：下一 tick 复位现代姿态并恢复站立中心。
        player.set_modern_rules(ModernRules::off());
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.position.y, 177);
        assert_eq!(player.collision_half_height(), HALF_HEIGHT);
    }

    #[test]
    fn modern_crouch_jump_and_morph_restore_standing_center() {
        let layout = floor_room();
        // 蹲跳：同 tick 中心回到站立位置（净空按站立高度检查）。
        let mut jumper = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = jumper.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(jumper.position.y, 181);
        let jump = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let _ = jumper.tick(&edge_intent(jump, &mut prev), &layout);
        assert_eq!(jumper.action, PlayerAction::Jumping);
        assert_eq!(jumper.position.y, 177);
        assert_eq!(jumper.collision_half_height(), HALF_HEIGHT);

        // 蹲姿变形：中心回到站立位置后进入滚球流程。
        let mut morphing = modern_player(ModernRules::phase1());
        morphing.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut prev = Buttons::none();
        let _ = morphing.tick(&edge_intent(down, &mut prev), &layout);
        let _ = morphing.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        let _ = morphing.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(morphing.action, PlayerAction::Rolling);
        assert_eq!(morphing.position.y, 177);
    }

    #[test]
    fn modern_crouch_low_ceiling_blocks_with_standing_clearance() {
        let low = modern_low_ceiling_room();
        let mut player = modern_player(ModernRules::phase1());
        // 真实地面蹲姿中心 y=181（站立中心 y=177、站立盒顶 162 所在行 20 固实）。
        player.position = Position { x: 128, y: 181 };
        player.modern_pose = ModernPose::Crouching;
        player.action = PlayerAction::Standing;
        let mut prev = Buttons::none();
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &low);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.position.y, 181, "被天花板阻止站起时不回退中心");
        // 同一蹲姿位置蹲跳被站立净空挡住。
        let mut prev = Buttons::none();
        let jump = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(jump, &mut prev), &low);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn modern_airborne_standing_does_not_enter_crouch() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.action = PlayerAction::Standing;
        player.position.y = 150;
        player.accel_y = FALL_ACCEL;
        player.on_ground = false;
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_ne!(player.action, PlayerAction::Rolling);
    }

    #[test]
    fn modern_held_down_without_edge_does_not_enter_nes_roll() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        // 首 tick 前已按住 down、没有 changed.down 边沿：不进入下蹲，也不得直接 NES 滚球。
        let intent = InputIntent {
            held: down,
            changed: Buttons::none(),
            retrig: Buttons::none(),
        };
        let _ = player.tick(&intent, &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.action, PlayerAction::Standing);
    }

    #[test]
    fn modern_crouch_turn_preserves_timer_without_increment() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        for _ in 0..2 {
            let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        }
        assert_eq!(player.facing, Facing::Right);
        assert_eq!(player.modern_crouch_timer, 2);
        // 反向转向：timer 不重置也不递增（MZM 转身下蹲态不碰 timer）。
        let left = Buttons {
            left: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(left, &mut prev), &layout);
        assert_eq!(player.facing, Facing::Left);
        assert_eq!(player.modern_crouch_timer, 2);
        // 下一 tick 继续按住新前向：timer 继续递增。
        let _ = player.tick(&edge_intent(left, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, 3);
    }

    #[test]
    fn modern_rolling_in_air_keeps_forward_aim() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.action = PlayerAction::Rolling;
        player.position.y = 150;
        player.accel_y = FALL_ACCEL;
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let intent = InputIntent {
            held: down,
            changed: Buttons::none(),
            retrig: Buttons::none(),
        };
        let tick = player.tick(&intent, &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert!(tick.fire.is_none());
    }

    #[test]
    fn modern_crouch_snapshot_stays_standing_radius_and_center() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.position.y, 181);
        let snapshot = player.export_snapshot();
        assert_eq!(snapshot.position.y, 177, "快照按站立中心保存");
        assert_eq!(snapshot.radius_y, HALF_HEIGHT);
        // 读档到新玩家：站姿、站立中心、半径 15。
        let mut restored = Player::new_ready();
        restored.import_snapshot(&snapshot);
        assert_eq!(restored.position.y, 177);
        assert_eq!(restored.radius_y, HALF_HEIGHT);
        assert_eq!(restored.modern_pose, ModernPose::Standing);
        assert_eq!(restored.collision_half_height(), HALF_HEIGHT);
    }

    #[test]
    fn modern_fixed_new_encodes_twos_complement_q8() {
        assert_eq!(Fixed::new(2, 205).q8(), 717);
        assert_eq!(Fixed::new(-3, 51).q8(), -717);
        assert_eq!(Fixed::from_int(4).q8(), 1024);
        assert_eq!(Fixed::from_int(-4).q8(), -1024);
        assert_eq!(Fixed::new(2, 205).int_part(), 2);
        assert_eq!(Fixed::new(-3, 51).int_part(), -3);
    }

    #[test]
    fn modern_aim_table_matches_spec_rows() {
        use AimPose::*;
        // diagonal 按住分支（任意姿态）：down → 斜下；否则 state None/Up 或 up → 斜上；
        // state Down 且未按 up → 保持斜下。
        assert_eq!(
            resolve_modern_aim(
                Standing,
                false,
                true,
                false,
                true,
                ModernAim::Forward,
                DiagonalAim::None,
                0
            ),
            (ModernAim::DiagonalDown, DiagonalAim::Down)
        );
        assert_eq!(
            resolve_modern_aim(
                Crouching,
                false,
                true,
                false,
                true,
                ModernAim::Forward,
                DiagonalAim::Up,
                0
            ),
            (ModernAim::DiagonalDown, DiagonalAim::Down)
        );
        assert_eq!(
            resolve_modern_aim(
                Standing,
                false,
                false,
                false,
                true,
                ModernAim::Forward,
                DiagonalAim::None,
                0
            ),
            (ModernAim::DiagonalUp, DiagonalAim::Up)
        );
        assert_eq!(
            resolve_modern_aim(
                Standing,
                false,
                false,
                false,
                true,
                ModernAim::DiagonalUp,
                DiagonalAim::Up,
                0
            ),
            (ModernAim::DiagonalUp, DiagonalAim::Up)
        );
        assert_eq!(
            resolve_modern_aim(
                Standing,
                true,
                false,
                false,
                true,
                ModernAim::DiagonalDown,
                DiagonalAim::Down,
                0
            ),
            (ModernAim::DiagonalUp, DiagonalAim::Up)
        );
        assert_eq!(
            resolve_modern_aim(
                Standing,
                false,
                false,
                false,
                true,
                ModernAim::DiagonalDown,
                DiagonalAim::Down,
                0
            ),
            (ModernAim::DiagonalDown, DiagonalAim::Down)
        );
        // diagonal 未按住：state 归 None，按姿态行判定。
        assert_eq!(
            resolve_modern_aim(
                Standing,
                true,
                false,
                false,
                false,
                ModernAim::DiagonalUp,
                DiagonalAim::Up,
                0
            ),
            (ModernAim::Up, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(Standing, true, false, false, false, ModernAim::Up, DiagonalAim::None, 1),
            (ModernAim::Forward, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Standing,
                false,
                false,
                false,
                false,
                ModernAim::Up,
                DiagonalAim::None,
                0
            ),
            (ModernAim::Forward, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Running,
                true,
                false,
                false,
                false,
                ModernAim::Forward,
                DiagonalAim::None,
                0
            ),
            (ModernAim::DiagonalUp, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Running,
                false,
                true,
                false,
                false,
                ModernAim::Forward,
                DiagonalAim::None,
                0
            ),
            (ModernAim::DiagonalDown, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Running,
                false,
                false,
                false,
                false,
                ModernAim::DiagonalDown,
                DiagonalAim::None,
                0
            ),
            (ModernAim::Forward, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Crouching,
                true,
                false,
                false,
                false,
                ModernAim::Up,
                DiagonalAim::None,
                0
            ),
            (ModernAim::Forward, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Crouching,
                false,
                true,
                false,
                false,
                ModernAim::DiagonalDown,
                DiagonalAim::None,
                0
            ),
            (ModernAim::Forward, DiagonalAim::None)
        );
        // 空中行（仅纯函数覆盖，接线留给 Task 7）。
        assert_eq!(
            resolve_modern_aim(Air, true, false, true, false, ModernAim::Forward, DiagonalAim::None, 0),
            (ModernAim::DiagonalUp, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(Air, true, false, false, false, ModernAim::Forward, DiagonalAim::None, 0),
            (ModernAim::Up, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(Air, false, true, true, false, ModernAim::Forward, DiagonalAim::None, 0),
            (ModernAim::DiagonalDown, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(Air, false, true, false, false, ModernAim::Forward, DiagonalAim::None, 0),
            (ModernAim::Down, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Air,
                false,
                false,
                true,
                false,
                ModernAim::DiagonalDown,
                DiagonalAim::None,
                0
            ),
            (ModernAim::Forward, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(
                Air,
                false,
                false,
                false,
                false,
                ModernAim::DiagonalUp,
                DiagonalAim::None,
                0
            ),
            (ModernAim::Forward, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(Air, false, false, false, false, ModernAim::Up, DiagonalAim::None, 0),
            (ModernAim::Up, DiagonalAim::None)
        );
        assert_eq!(
            resolve_modern_aim(Air, false, false, false, false, ModernAim::Down, DiagonalAim::None, 0),
            (ModernAim::Down, DiagonalAim::None)
        );
        // 开火方向映射。
        assert_eq!(fire_direction_for_aim(ModernAim::Forward), FireDirection::Forwards);
        assert_eq!(fire_direction_for_aim(ModernAim::Up), FireDirection::Upwards);
        assert_eq!(fire_direction_for_aim(ModernAim::DiagonalUp), FireDirection::DiagonalUp);
        assert_eq!(
            fire_direction_for_aim(ModernAim::DiagonalDown),
            FireDirection::DiagonalDown
        );
        assert_eq!(fire_direction_for_aim(ModernAim::Down), FireDirection::Downwards);
    }

    #[test]
    fn modern_standing_up_aims_up_and_timer_delays_it_after_standing() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::AimingUp);
        assert_eq!(player.modern_aim, ModernAim::Up);
        // timer>0 时按上不立刻正上瞄准（MZM `SamusStanding`/`SamusAimCannon`）。
        player.modern_crouch_timer = 2;
        prev = Buttons::none();
        let tick = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(tick.fire, None, "此 tick 未按开火键");
        // 计时归零后重新按上 → 正上瞄准。
        for _ in 0..3 {
            prev = Buttons::none();
            let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        }
        let tick = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Up);
        assert_eq!(player.action, PlayerAction::AimingUp);
        let _ = tick;
    }

    #[test]
    fn modern_running_up_and_down_aim_diagonally() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        for _ in 0..6 {
            let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        }
        assert_eq!(player.action, PlayerAction::Running);
        let right_up = Buttons {
            right: true,
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(right_up, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
        assert_eq!(player.action, PlayerAction::Running);
        let right_down = Buttons {
            right: true,
            down: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(right_down, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        assert_eq!(player.action, PlayerAction::Running);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        let _ = tick;
        // 松开上下 → 回前向。
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
    }

    #[test]
    fn modern_diagonal_hold_latches_and_releases() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.set_modern_input(ModernInput { diagonal_aim: true });
        let mut prev = Buttons::none();
        // 按住 diag（无 down）→ 斜上，state Up。
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::Up);
        // diag+down → 斜下，state Down；松开 down 仍保持斜下。
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
        // 松开 diag → state None 并回前向。
        player.set_modern_input(ModernInput { diagonal_aim: false });
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
    }

    #[test]
    fn modern_crouch_diagonal_aim_fires_diagonally_down() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        // 蹲姿 + diag 按住 + down + 开火 → 斜下开火；state Down。
        player.set_modern_input(ModernInput { diagonal_aim: true });
        let down_diag_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_diag_shoot, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
        assert_eq!(
            tick.fire,
            Some(FireRequest {
                direction: FireDirection::DiagonalDown,
                facing: Facing::Right,
                origin: Position { x: 128, y: 181 },
            })
        );
        // 松开 down 仍按住 diag → 保持斜下（不回落 Forward）。
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
        // 松开 diag → 前向。
        player.set_modern_input(ModernInput { diagonal_aim: false });
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
    }

    #[test]
    fn modern_aiming_up_with_held_down_does_not_enter_nes_roll() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        let up_down = Buttons {
            up: true,
            down: true,
            ..Buttons::none()
        };
        // 站起瞬间 timer=6：6 帧内保持 Standing（不立刻 AimingUp），也不得进 NES Rolling。
        let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.modern_crouch_timer, 6);
        assert_eq!(player.action, PlayerAction::Standing);
        for expected in (1..=5u8).rev() {
            let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
            assert_eq!(player.modern_crouch_timer, expected);
            assert_eq!(player.action, PlayerAction::Standing);
            assert_eq!(player.modern_pose, ModernPose::Standing);
        }
        // timer 归零后进入 AimingUp；继续按住 up+down（无 changed.down 边沿）
        // 不得经 `tick_aiming_up` 直接进 NES Rolling。
        let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, 0);
        assert_eq!(player.action, PlayerAction::AimingUp);
        for _ in 0..4 {
            let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
            assert_eq!(player.action, PlayerAction::AimingUp);
            assert_eq!(player.modern_pose, ModernPose::Standing);
        }
    }

    #[test]
    fn modern_landing_with_held_up_and_down_does_not_roll() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
        player.action = PlayerAction::Jumping;
        player.position.y = 150;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let up_down = Buttons {
            up: true,
            down: true,
            ..Buttons::none()
        };
        let mut landed = false;
        for _ in 0..120 {
            let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
            assert_ne!(player.action, PlayerAction::Rolling, "落地按住 up+down 不应滚球");
            if player.accel_y == 0 && player.position.y == 177 {
                landed = true;
            }
        }
        assert!(landed, "应能落回地面");
    }

    #[test]
    fn modern_running_air_aims_down_and_fires_downwards() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.action = PlayerAction::Running;
        player.position.y = 80;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let down_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Down);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Downwards));
        assert_eq!(player.action, PlayerAction::Running);
    }

    #[test]
    fn modern_landing_resets_air_aim_before_standing() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.action = PlayerAction::Jumping;
        player.position.y = 80;
        player.accel_y = 0;
        player.velocity_y = Fixed::from_int(1);
        player.modern_aim = ModernAim::DiagonalDown;
        let mut prev = Buttons::none();
        // accel_y == 0 且无输入：落地 settle_to_stand 后不得残留空中斜下瞄准。
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(player.modern_aim, ModernAim::Forward);
    }

    #[test]
    fn modern_jumping_air_aim_matrix_and_fire() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.action = PlayerAction::Jumping;
        player.position.y = 80;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Down);
        let down_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::Jumping);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Downwards));
        // 松开 shoot 再按 down+right+shoot → 斜下开火。
        let down_right = Buttons {
            down: true,
            right: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down_right, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        let down_right_shoot = Buttons {
            down: true,
            right: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_right_shoot, &mut prev), &layout);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::DiagonalDown));
        // up+right+shoot → 斜上（动作保持 Jumping，不进 JumpingAimingUp）。
        let up_right = Buttons {
            up: true,
            right: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up_right, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
        let up_right_shoot = Buttons {
            up: true,
            right: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(up_right_shoot, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::Jumping);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::DiagonalUp));
        // up 单独 → Up + JumpingAimingUp。
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Up);
        assert_eq!(player.action, PlayerAction::JumpingAimingUp);
        let up_shoot = Buttons {
            up: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(up_shoot, &mut prev), &layout);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Upwards));
        // diagonal 按住 → 斜上（state Up）。
        player.set_modern_input(ModernInput { diagonal_aim: true });
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
        assert_eq!(player.diagonal_aim_state, DiagonalAim::Up);
        // 松开 diag → 回前向。
        player.set_modern_input(ModernInput { diagonal_aim: false });
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
    }

    #[test]
    fn modern_jumping_aiming_up_fires_diagonal_down_and_down() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        player.action = PlayerAction::JumpingAimingUp;
        player.anim_reset = ANIM_JUMP_POINT_UP;
        player.position.y = 80;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let down_right_shoot = Buttons {
            down: true,
            right: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_right_shoot, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::JumpingAimingUp);
        assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::DiagonalDown));
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        let down_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Down);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Downwards));
    }

    #[test]
    fn modern_air_aim_feature_masks_and_default_legacy() {
        let layout = floor_room();
        // 仅 air_down_aim：down→Down，up+forward 不产生斜上（回 Up）。
        let mut player = modern_player(ModernRules {
            enabled: true,
            crouch: false,
            diagonal_aim: false,
            air_down_aim: true,
        });
        player.action = PlayerAction::Jumping;
        player.position.y = 80;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Down);
        let up_right = Buttons {
            up: true,
            right: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up_right, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Up);
        // 仅 diagonal_aim（air_down_aim 关闭）：down 不生效（Forward），up+forward → DiagonalUp。
        let mut player = modern_player(ModernRules {
            enabled: true,
            crouch: false,
            diagonal_aim: true,
            air_down_aim: false,
        });
        player.action = PlayerAction::Jumping;
        player.position.y = 80;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        let _ = player.tick(&edge_intent(up_right, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
        // 默认关闭：空中 down 保持旧行为（Forward 开火）。
        let mut player = modern_player(ModernRules::off());
        player.action = PlayerAction::Jumping;
        player.position.y = 80;
        player.accel_y = FALL_ACCEL;
        player.velocity_y = Fixed::from_int(1);
        let mut prev = Buttons::none();
        let down_shoot = Buttons {
            down: true,
            shoot: true,
            ..Buttons::none()
        };
        let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Forwards));
    }

    #[test]
    fn modern_stand_from_crouch_sets_mzm_timer_six_and_delays_up_aim() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        // 蹲着按 up（进入时 timer=0）：按 MZM `SamusSetPose(SPOSE_STANDING)` 置 timer=6。
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.modern_crouch_timer, 6);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(player.action, PlayerAction::Standing);
        // 继续按住 up：`SamusStanding` 每帧先递减再瞄准，6 帧后才允许正上。
        for expected in (1..=5u8).rev() {
            let _ = player.tick(&edge_intent(up, &mut prev), &layout);
            assert_eq!(player.modern_crouch_timer, expected);
            assert_eq!(player.modern_aim, ModernAim::Forward);
            assert_eq!(player.action, PlayerAction::Standing);
        }
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, 0);
        assert_eq!(player.modern_aim, ModernAim::Up);
        assert_eq!(player.action, PlayerAction::AimingUp);
    }

    #[test]
    fn modern_crouch_timer_stand_from_forward_hold_also_resets_six() {
        let layout = floor_room();
        let mut player = modern_player(ModernRules::phase1());
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        // 按住前进方向 2 tick 使 timer=2，然后按上站起：timer 被重置为 6。
        for _ in 0..2 {
            let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        }
        assert_eq!(player.modern_crouch_timer, 2);
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.modern_crouch_timer, 6);
        assert_eq!(player.modern_aim, ModernAim::Forward);
    }

    #[test]
    fn modern_standing_clearance_treats_out_of_bounds_rows_passable() {
        // 行 3 为地面（24..31），其余行可通行；站立中心 y=9（顶 -6 → 行 -1 → 行 31 出界）。
        let layout = room_with_passable(|row, _| row != 3);
        let mut player = modern_player(ModernRules::phase1());
        player.position = Position { x: 128, y: 9 };
        let mut prev = Buttons::none();
        let down = Buttons {
            down: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(down, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching);
        let up = Buttons {
            up: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Standing);
        assert_eq!(player.position.y, 9);
    }
}
