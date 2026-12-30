//! 敌人语义状态（阶段 2 S3）。

/// 敌人槽的七种语义状态（对应原版七态，取值 0..=6）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyStatus {
    NoEnemy,
    Resting,
    Active,
    Explode,
    Frozen,
    Pickup,
    Hurt,
}

impl EnemyStatus {
    /// 全部七种状态，按原版编码顺序。
    pub const ALL: [EnemyStatus; 7] = [
        EnemyStatus::NoEnemy,
        EnemyStatus::Resting,
        EnemyStatus::Active,
        EnemyStatus::Explode,
        EnemyStatus::Frozen,
        EnemyStatus::Pickup,
        EnemyStatus::Hurt,
    ];

    /// 从原版状态码映射；0..=6 以外返回 `None`。
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::NoEnemy),
            1 => Some(Self::Resting),
            2 => Some(Self::Active),
            3 => Some(Self::Explode),
            4 => Some(Self::Frozen),
            5 => Some(Self::Pickup),
            6 => Some(Self::Hurt),
            _ => None,
        }
    }

    /// 状态码。
    pub const fn code(self) -> u8 {
        match self {
            Self::NoEnemy => 0,
            Self::Resting => 1,
            Self::Active => 2,
            Self::Explode => 3,
            Self::Frozen => 4,
            Self::Pickup => 5,
            Self::Hurt => 6,
        }
    }

    /// 语义名称（小写下划线）。
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoEnemy => "no_enemy",
            Self::Resting => "resting",
            Self::Active => "active",
            Self::Explode => "explode",
            Self::Frozen => "frozen",
            Self::Pickup => "pickup",
            Self::Hurt => "hurt",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EnemyStatus;

    #[test]
    fn enemy_status_round_trips_all_seven_codes() {
        assert_eq!(EnemyStatus::ALL.len(), 7);
        for (code, status) in EnemyStatus::ALL.into_iter().enumerate() {
            assert_eq!(status.code(), code as u8);
            assert_eq!(EnemyStatus::from_code(code as u8), Some(status));
        }
        for code in 7..=u8::MAX {
            assert_eq!(EnemyStatus::from_code(code), None);
        }
    }

    #[test]
    fn enemy_status_names_are_unique() {
        let mut names: Vec<&str> = EnemyStatus::ALL.iter().map(|s| s.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 7);
        assert_eq!(EnemyStatus::NoEnemy.name(), "no_enemy");
        assert_eq!(EnemyStatus::Hurt.name(), "hurt");
    }
}
