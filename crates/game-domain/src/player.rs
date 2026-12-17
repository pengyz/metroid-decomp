//! 玩家语义状态值对象。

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
        Self::ALL
            .iter()
            .copied()
            .find(|a| a.contract_name() == name)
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
        assert_eq!(
            PlayerAction::JumpingAimingUp.contract_name(),
            "jumping_aiming_up"
        );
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
