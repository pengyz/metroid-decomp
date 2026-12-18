//! 敌人槽与辅助池的语义状态（阶段 2 S3 Task 2）。
//!
//! 字段顺序对应规格 §3.1 的语义布局：`EnemySlot` 合并原版 `En`/`EnExtra` 两个
//! 16 字节面；`+6` 的三名（`chunkyExplosionTimer` / `movementInstrIndex` /
//! `speedSubPixelY`）是同一字节的别名，由 `union06` 单字段保存，经方法按语义读写。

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

/// 单个敌槽的完整语义状态（`En` + `EnExtra` 合并）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnemySlot {
    pub status: u8,
    pub enemy_type: u8,
    pub x: u8,
    pub y: u8,
    pub hi: u8,
    pub health: u8,
    pub data05: u8,
    pub data0a: u8,
    pub movement_index: u8,
    /// `En`+6 的三名别名字节：`chunkyExplosionTimer` / `movementInstrIndex` / `speedSubPixelY`。
    pub union06: u8,
    pub delay: u8,
    pub data0d: u8,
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
    pub data1f: u8,
    pub spare1c: u8,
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
        self.union06
    }

    /// 写 `+6` 的串指令语义别名。
    pub fn set_movement_instruction(&mut self, value: u8) {
        self.union06 = value;
    }

    /// `+6` 的爆炸计时语义别名。
    #[must_use]
    pub const fn chunky_explosion_timer(&self) -> u8 {
        self.union06
    }

    /// 写 `+6` 的爆炸计时语义别名。
    pub fn set_chunky_explosion_timer(&mut self, value: u8) {
        self.union06 = value;
    }

    /// `+6` 的加速纵向子像素语义别名。
    #[must_use]
    pub const fn speed_subpixel_y(&self) -> u8 {
        self.union06
    }

    /// 写 `+6` 的加速纵向子像素语义别名。
    pub fn set_speed_subpixel_y(&mut self, value: u8) {
        self.union06 = value;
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
    pub data05: u8,
    pub delay: u8,
    pub quantity: u8,
    pub radius_y: u8,
    pub radius_x: u8,
    pub anim_frame: u8,
    pub anim_delay: u8,
    pub reset_anim_index: u8,
    pub anim_index: u8,
    pub hi: u8,
}

/// Skree 爆体弹槽（4 × 4 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkreeProjectileSlot {
    pub die_delay: u8,
    pub y: u8,
    pub x: u8,
    pub hi: u8,
}

/// Mellow 小敌槽（4 × 8 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MellowSlot {
    pub status: u8,
    pub y: u8,
    pub x: u8,
    pub hi: u8,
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
    pub hi: u8,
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
    pub hi: u8,
}

/// 确定性随机数状态（原版 `$2E/$2F` 两个字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RngState {
    pub n1: u8,
    pub n2: u8,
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
        Self { n1: 17, n2: 255 }
    }

    /// 每帧步进：`n1 += 25`、`n2 += 95`（8 位回绕）。
    pub fn step(&mut self) {
        self.n1 = self.n1.wrapping_add(25);
        self.n2 = self.n2.wrapping_add(95);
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
