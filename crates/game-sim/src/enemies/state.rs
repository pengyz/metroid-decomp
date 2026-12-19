//! 敌人槽与辅助池的语义状态（阶段 2 S3 Task 2）。
//!
//! 字段顺序对应规格 §3.1 的语义布局：`EnemySlot` 合并原版 `En`/`EnExtra` 两个
//! 16 字节面；`+6` 的三名（`chunkyExplosionTimer` / `movementInstrIndex` /
//! `speedSubPixelY`）是同一字节的别名，由 `shared_work_byte` 单字段保存，经方法按语义读写。

use game_data::enemy::EnemyAi;
use game_domain::EnemyStatus;

/// 敌槽数量（规格 §3.1）。
pub const ENEMY_SLOT_COUNT: usize = 6;
/// 敌弹槽数量（相对槽 0..5，绝对槽 6..11）。
pub const ENEMY_PROJECTILE_SLOT_COUNT: usize = 6;
/// 爆炸子槽数量（绝对槽 12..15 内的 4 个 8 字节子槽）。
pub const ENEMY_EXPLOSION_SLOT_COUNT: usize = 4;
/// Skree 弹槽数量。
pub const SKREE_PROJECTILE_SLOT_COUNT: usize = 4;
/// Mellow 槽数量。
pub const MELLOW_SLOT_COUNT: usize = 4;
/// PipeBugHole 槽数量。
pub const PIPE_BUG_HOLE_SLOT_COUNT: usize = 4;

/// 原版敌人行为标志字节的语义化表示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnemyBehavior {
    /// 水平朝向：true 表示朝左。
    pub facing_left: bool,
    /// 可见标志（绘制路径按可见性检查结果写回）。
    pub visible: bool,
    /// 垂直朝向：true 表示朝上。
    pub facing_up: bool,
    /// 距离阈值判定的激活门（Resting→Active 读取）。
    pub activation_allowed: bool,
    /// 距离阈值判定的近距门（敌弹生成、Swooper 等读取）。
    pub target_in_range: bool,
    /// 请求在本帧进入静息状态（TriggerResting）。
    pub rest_requested: bool,
    /// 30FPS 奇偶帧跳过相位。
    pub half_rate_skip: bool,
    /// 朝向轴：true 时朝向取 `facing_up`，否则取 `facing_left`。
    pub vertical_facing_axis: bool,
}

impl EnemyBehavior {
    /// 当前朝向位（0/1），按 `vertical_facing_axis` 选择垂直或水平位。
    #[must_use]
    pub const fn facing(&self) -> u8 {
        if self.vertical_facing_axis {
            self.facing_up as u8
        } else {
            self.facing_left as u8
        }
    }

    /// 从原版行为标志字节拆出语义字段（ROM 装载/契约边界用）。
    #[must_use]
    pub const fn from_byte(byte: u8) -> Self {
        Self {
            facing_left: byte & 1 != 0,
            visible: byte & 2 != 0,
            facing_up: byte & 4 != 0,
            activation_allowed: byte & 8 != 0,
            target_in_range: byte & 16 != 0,
            rest_requested: byte & 32 != 0,
            half_rate_skip: byte & 64 != 0,
            vertical_facing_axis: byte & 128 != 0,
        }
    }

    /// 拼回原版行为标志字节（契约投影/测试边界用）。
    #[must_use]
    pub const fn into_byte(self) -> u8 {
        (self.facing_left as u8)
            | (self.visible as u8) << 1
            | (self.facing_up as u8) << 2
            | (self.activation_allowed as u8) << 3
            | (self.target_in_range as u8) << 4
            | (self.rest_requested as u8) << 5
            | (self.half_rate_skip as u8) << 6
            | (self.vertical_facing_axis as u8) << 7
    }
}

/// 接触失败时的移动响应策略（由 `L977B` 的高两位推导）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ContactResponse(u8);

impl ContactResponse {
    /// 由朝向/参数表的 `L977B` 字节推导（`(byte << 4) & 0xC0`）。
    #[must_use]
    pub const fn from_facing_table_byte(byte: u8) -> Self {
        Self(byte.wrapping_shl(4) & 192)
    }

    /// 反弹：两侧接触都反弹。
    #[must_use]
    pub const fn is_bounce(self) -> bool {
        self.0 == 0
    }

    /// 在下/右接触时进入静息，上/左接触时半速。
    #[must_use]
    pub const fn rests_on_lower_or_right(self) -> bool {
        self.0 != 0 && self.0 & 128 == 0
    }

    /// 在上/左接触时进入静息，下/右接触时半速。
    #[must_use]
    pub const fn rests_on_upper_or_left(self) -> bool {
        self.0 & 128 != 0
    }

    /// 恢复原始字节（契约/测试边界用）。
    #[must_use]
    pub const fn into_byte(self) -> u8 {
        self.0
    }

    /// 由原始字节构造（契约/测试边界用）。
    #[must_use]
    pub const fn from_byte(raw: u8) -> Self {
        Self(raw)
    }
}

/// 单个敌槽的完整语义状态（`En` + `EnExtra` 合并）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnemySlot {
    pub status: u8,
    pub enemy_type: u8,
    pub x: u8,
    pub y: u8,
    pub name_table_page: u8,
    pub health: u8,
    pub behavior: EnemyBehavior,
    pub movement_pattern: u8,
    pub movement_index: u8,
    /// `En`+6 的共享工作字节：爆炸计时 / 移动串指令指针 / 加速子像素 Y（经语义访问器读写）。
    pub(crate) shared_work_byte: u8,
    pub delay: u8,
    pub state_timer: u8,
    pub prev_status: u8,
    pub weapon_action: u8,
    pub special_attributes: u8,
    pub is_hit: u8,
    pub anim_frame: u8,
    pub anim_index: u8,
    pub anim_delay: u8,
    pub reset_anim_index: u8,
    pub radius_x: u8,
    pub radius_y: u8,
    pub speed_x: i8,
    pub speed_y: i8,
    pub speed_subpixel_x: u8,
    pub subpixel_y: u8,
    pub subpixel_x: u8,
    pub accel_y: i8,
    pub accel_x: i8,
    pub jump_displacement: u8,
    pub contact_response: ContactResponse,
    pub reserved: u8,
}

impl EnemySlot {
    /// 读取语义状态码；7..=255 返回 `None`（原版 `RemoveEnemy` 分支）。
    #[must_use]
    pub fn status_enum(&self) -> Option<EnemyStatus> {
        EnemyStatus::from_code(self.status)
    }

    /// 写入语义状态码。
    pub fn set_status(&mut self, status: EnemyStatus) {
        self.status = status.code();
    }

    /// `+6` 的串指令语义别名。
    #[must_use]
    pub const fn movement_instruction(&self) -> u8 {
        self.shared_work_byte
    }

    /// 写 `+6` 的串指令语义别名。
    pub fn set_movement_instruction(&mut self, value: u8) {
        self.shared_work_byte = value;
    }

    /// `+6` 的爆炸计时语义别名。
    #[must_use]
    pub const fn chunky_explosion_timer(&self) -> u8 {
        self.shared_work_byte
    }

    /// 写 `+6` 的爆炸计时语义别名。
    pub fn set_chunky_explosion_timer(&mut self, value: u8) {
        self.shared_work_byte = value;
    }

    /// `+6` 的加速纵向子像素语义别名。
    #[must_use]
    pub const fn speed_subpixel_y(&self) -> u8 {
        self.shared_work_byte
    }

    /// 写 `+6` 的加速纵向子像素语义别名。
    pub fn set_speed_subpixel_y(&mut self, value: u8) {
        self.shared_work_byte = value;
    }
}

/// 敌弹槽与普通敌槽共享同一 32 字段语义布局。
pub type EnemyProjectileSlot = EnemySlot;

/// 爆炸子槽（4 × 8 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnemyExplosionSlot {
    pub status: u8,
    pub y: u8,
    pub x: u8,
    pub sprite_control: u8,
    pub delay: u8,
    pub quantity: u8,
    pub radius_y: u8,
    pub radius_x: u8,
    pub anim_frame: u8,
    pub anim_delay: u8,
    pub reset_anim_index: u8,
    pub anim_index: u8,
    pub name_table_page: u8,
}

/// Skree 爆体弹槽（4 × 4 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkreeProjectileSlot {
    pub die_delay: u8,
    pub y: u8,
    pub x: u8,
    pub name_table_page: u8,
}

/// Mellow 小敌槽（4 × 8 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MellowSlot {
    pub status: u8,
    pub y: u8,
    pub x: u8,
    pub name_table_page: u8,
    pub attack_state: u8,
    pub attack_timer: u8,
    pub is_hit: u8,
}

/// Mellow 的 handler 槽（原版 En 槽 F / Extra `$6BE4`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MellowHandlerSlot {
    pub status: u8,
    pub anim_frame: u8,
    pub anim_delay: u8,
    pub reset_anim_index: u8,
    pub anim_index: u8,
    pub name_table_page: u8,
}

/// 管道虫重生点槽（4 × 8 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PipeBugHoleSlot {
    /// `$FF` 为空；低 4 位为待生成敌型，bit7 为 strong 标记。
    pub status: u8,
    /// 目标敌槽的字节偏移（原版值 0..=80，步长 16）。
    pub enemy_slot: u8,
    pub y: u8,
    pub x: u8,
    pub name_table_page: u8,
}

/// 确定性随机数状态（原版 `$2E/$2F` 两个字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RngState {
    pub random_number_1: u8,
    pub random_number_2: u8,
}

impl Default for RngState {
    fn default() -> Self {
        Self::new()
    }
}

impl RngState {
    /// 原版初始种子：`$11/$FF`。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            random_number_1: 17,
            random_number_2: 255,
        }
    }

    /// 每帧步进：`random_number_1 += 25`、`random_number_2 += 95`（8 位回绕）。
    pub fn step(&mut self) {
        self.random_number_1 = self.random_number_1.wrapping_add(25);
        self.random_number_2 = self.random_number_2.wrapping_add(95);
    }
}

/// 敌人公共框架/房间载入/契约运行时的失败（不 panic、不静默）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnemyRunError {
    /// 区域码非法（合法 0..=4，低 4 位）。
    InvalidArea(u8),
    /// etype 低位越界（>= 16）。
    InvalidType(u8),
    /// 该 AI 家族尚未实现（Task 3/5 填充）。
    AiMissing(EnemyAi),
    /// Boss 家族属于 S5 范围，当前版本显式拒绝。
    Unsupported(EnemyAi),
    /// 空指针 AI 路由（原版硬崩）必须 fail-loud。
    NullPointer { area: u8, enemy_type: u8 },
    /// 动画索引在 16 次回绕内仍找不到有效帧。
    BrokenAnimation { slot: u8, index: u8 },
    /// 房间敌人记录槽号超出 0..=5。
    RecordSlotOutOfRange(u8),
}

impl From<game_data::enemy::routing::EnemyAiError> for EnemyRunError {
    fn from(value: game_data::enemy::routing::EnemyAiError) -> Self {
        match value {
            game_data::enemy::routing::EnemyAiError::InvalidArea(area) => Self::InvalidArea(area),
            game_data::enemy::routing::EnemyAiError::InvalidType(enemy_type) => {
                Self::InvalidType(enemy_type)
            }
        }
    }
}
