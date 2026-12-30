//! 玩家语义状态值对象。

use crate::ability::AbilitySet;

/// 玩家动作状态（10 态；S1 实现 0..8 中 Standing/Running/Jumping/Rolling/AimingUp/JumpingAimingUp/Dead/Exploding，
/// EnteringDoor/Elevator 仅保留枚举格，S2 才产生）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerAction {
    #[default]
    Standing,
    Running,
    Jumping,
    Rolling,
    AimingUp,
    EnteringDoor,
    JumpingAimingUp,
    Dead,
    Exploding,
    Elevator,
}

impl PlayerAction {
    /// 全部 10 个动作态（契约合法名一一对应）。
    pub const ALL: [PlayerAction; 10] = [
        PlayerAction::Standing,
        PlayerAction::Running,
        PlayerAction::Jumping,
        PlayerAction::Rolling,
        PlayerAction::AimingUp,
        PlayerAction::EnteringDoor,
        PlayerAction::JumpingAimingUp,
        PlayerAction::Dead,
        PlayerAction::Exploding,
        PlayerAction::Elevator,
    ];

    /// 是否处于死亡链（Dead / Exploding）。
    pub const fn is_dead_like(self) -> bool {
        matches!(self, PlayerAction::Dead | PlayerAction::Exploding)
    }

    /// 是否可响应操控输入（S1 无 EnteringDoor/Elevator 产生，仍按不可控处理）。
    pub const fn is_controllable(self) -> bool {
        !self.is_dead_like() && !matches!(self, PlayerAction::EnteringDoor | PlayerAction::Elevator)
    }

    /// 契约 `player.action` 字符串。
    pub const fn contract_name(self) -> &'static str {
        match self {
            PlayerAction::Standing => "standing",
            PlayerAction::Running => "running",
            PlayerAction::Jumping => "jumping",
            PlayerAction::Rolling => "rolling",
            PlayerAction::AimingUp => "aiming_up",
            PlayerAction::EnteringDoor => "entering_door",
            PlayerAction::JumpingAimingUp => "jumping_aiming_up",
            PlayerAction::Dead => "dead",
            PlayerAction::Exploding => "exploding",
            PlayerAction::Elevator => "elevator",
        }
    }

    /// 契约字符串→动作态（不含 `"other"` 兜底）。
    pub fn from_contract_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|a| a.contract_name() == name)
    }
}

/// 伤害源语义（决定击退方向与闪烁 quirk；调用方属 S2/S3，S1 提供入口与单测）。
///
/// 旧 `$0073`（knockback_is_bomb）语义：`EnemyBody`/`EnemyProjectile` 置 0xFF（bit7→闪烁）；
/// `SkreeProjectile` 置 `same_column ? 0 : 1`（bit7=0→不闪烁）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageSource {
    EnemyBody { same_column: bool, from_left: bool },
    EnemyProjectile { from_left: bool },
    SkreeProjectile { same_column: bool, from_left: bool },
}

/// 朝向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Facing {
    #[default]
    Left,
    Right,
}

/// 房间内世界坐标（像素；原点在房间左上角）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

/// 生命值（语义能量单位，不是机器字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Health {
    pub energy: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ten_actions_are_distinct_and_round_trip() {
        let mut seen = Vec::new();
        for action in PlayerAction::ALL {
            assert!(!seen.contains(&action), "duplicate action {action:?}");
            seen.push(action);
            let name = action.contract_name();
            assert_eq!(PlayerAction::from_contract_name(name), Some(action));
        }
        assert_eq!(seen.len(), 10);
        assert_eq!(PlayerAction::from_contract_name("other"), None);
        assert_eq!(PlayerAction::from_contract_name(""), None);
    }

    #[test]
    fn contract_names_match_spec() {
        assert_eq!(PlayerAction::Standing.contract_name(), "standing");
        assert_eq!(PlayerAction::Running.contract_name(), "running");
        assert_eq!(PlayerAction::Jumping.contract_name(), "jumping");
        assert_eq!(PlayerAction::Rolling.contract_name(), "rolling");
        assert_eq!(PlayerAction::AimingUp.contract_name(), "aiming_up");
        assert_eq!(PlayerAction::EnteringDoor.contract_name(), "entering_door");
        assert_eq!(PlayerAction::JumpingAimingUp.contract_name(), "jumping_aiming_up");
        assert_eq!(PlayerAction::Dead.contract_name(), "dead");
        assert_eq!(PlayerAction::Exploding.contract_name(), "exploding");
        assert_eq!(PlayerAction::Elevator.contract_name(), "elevator");
    }

    #[test]
    fn dead_like_and_controllable_classification() {
        let expected: [(PlayerAction, bool, bool); 10] = [
            (PlayerAction::Standing, false, true),
            (PlayerAction::Running, false, true),
            (PlayerAction::Jumping, false, true),
            (PlayerAction::Rolling, false, true),
            (PlayerAction::AimingUp, false, true),
            (PlayerAction::EnteringDoor, false, false),
            (PlayerAction::JumpingAimingUp, false, true),
            (PlayerAction::Dead, true, false),
            (PlayerAction::Exploding, true, false),
            (PlayerAction::Elevator, false, false),
        ];
        assert_eq!(expected.len(), PlayerAction::ALL.len());
        for (action, dead_like, controllable) in expected {
            assert_eq!(action.is_dead_like(), dead_like, "{action:?}");
            assert_eq!(action.is_controllable(), controllable, "{action:?}");
        }
    }

    #[test]
    fn first_three_actions_keep_existing_order() {
        assert_eq!(PlayerAction::ALL[0], PlayerAction::Standing);
        assert_eq!(PlayerAction::ALL[1], PlayerAction::Running);
        assert_eq!(PlayerAction::ALL[2], PlayerAction::Jumping);
        assert_eq!(PlayerAction::default(), PlayerAction::Standing);
    }
}

// ---- PlayerSnapshot（D0.2 自 game-core::save 移入玩家概念，打破 player↔save 循环） ----

/// 玩家语义快照（不含 NES 内存字节）。
///
/// 覆盖可持久化的玩家状态：动作/朝向/位置/生命/能力、速度/子像素/物理标志、
/// 无敌/击退/死亡计数、门通道、动画与地面状态。瞬态事件请求
/// （脚步/行走/跳跃音效请求、岩浆事件列表）不保存。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSnapshot {
    /// 玩家世界位置。
    pub position: Position,
    /// 玩家动作态。
    pub action: PlayerAction,
    /// 玩家朝向。
    pub facing: Facing,
    /// 当前能量。
    pub energy: u16,
    /// 能量罐数。
    pub energy_tank_count: u8,
    /// 能力集合。
    pub abilities: AbilitySet,
    /// 当前导弹数。
    pub missiles: u8,
    /// 导弹上限。
    pub max_missiles: u8,
    /// 导弹模式（发射导弹而非普通弹）。
    pub missile_mode: bool,
    /// 无敌剩余帧。
    pub invulnerable_frames: u8,
    /// 剧情逃逸无敌。
    pub story_invulnerable: bool,
    /// 击退方向（None=无击退）。
    pub knockback_dir: Option<Facing>,
    /// 击退闪烁。
    pub knockback_flicker: bool,
    /// 上一拍碰撞扣血、待下一拍物理开头应用。
    pub hit_pending: bool,
    /// 死亡动画帧计数。
    pub death_frame_counter: u8,
    /// 爆炸动画可见帧计数。
    pub explode_draw_counter: u8,
    /// 死期受击帧：抑制无敌闪烁。
    pub suppress_invincibility_blink: bool,
    /// 低血量提示音状态。
    pub low_health_beep: bool,
    /// 是否在电梯上。
    pub on_elevator: bool,
    /// 是否处于岩浆状态。
    pub in_lava: bool,
    /// 门通道瓦语义（0=无、1=通道 A、2=通道 B）。
    pub door_data: u8,
    /// 进门水平移动方向（+1 右 / -1 左）。
    pub door_direction: i8,
    /// 纵向半径（站立 15 / 滚球 8）。
    pub radius_y: u8,
    /// 物理是否激活。
    pub physics_active: bool,
    /// 载房冻结窗期间水平移动挂起。
    pub load_consumed_frame: bool,
    /// 冻结窗内挂起的水平像素总量。
    pub load_deferred_horz_px: i16,
    /// 竖向滚屏 y 回绕累计奇偶（页翻转标记）。
    pub vertical_page_flip: bool,
    /// 水平速度整数部（Q8.8）。
    pub velocity_x_int: u8,
    /// 水平速度小数部（Q8.8）。
    pub velocity_x_frac: u8,
    /// 垂直速度整数部（Q8.8）。
    pub velocity_y_int: u8,
    /// 垂直速度小数部（Q8.8）。
    pub velocity_y_frac: u8,
    /// 水平加速度。
    pub accel_x: i8,
    /// 垂直加速度。
    pub accel_y: i8,
    /// 水平子像素累计。
    pub subpixel_x: u8,
    /// 垂直子像素累计。
    pub subpixel_y: u8,
    /// 跳跃位移余量。
    pub jump_displacement: u8,
    /// 最大速度来源。
    pub max_speed_source: u8,
    /// 动画重置索引。
    pub anim_reset: u8,
    /// 动画序列索引。
    pub anim_index: u8,
    /// 动画延迟计数。
    pub anim_delay: u8,
    /// 当前显示帧号。
    pub anim_frame: u8,
    /// 是否在地面。
    pub on_ground: bool,
    /// 行走音效延迟。
    pub walk_sound_delay: u8,
    /// 死亡动画是否完成。
    pub death_complete: bool,
    /// 本 tick 的 FrameCount（$2D 语义投影）。
    pub frame_count: u8,
}
