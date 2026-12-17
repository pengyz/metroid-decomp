//! 玩家投射物语义状态（阶段 2 S1）。

/// 单个投射物槽的语义状态（空槽/三系光束/爆炸/炸弹阶段/导弹）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectileState {
    #[default]
    Empty,
    NormalBeam,
    WaveBeam,
    IceBeam,
    Exploding,
    BombPlaced,
    BombCountdown,
    BombExplode,
    Missile,
}

impl ProjectileState {
    /// 全部 9 个语义状态。
    pub const ALL: [ProjectileState; 9] = [
        ProjectileState::Empty,
        ProjectileState::NormalBeam,
        ProjectileState::WaveBeam,
        ProjectileState::IceBeam,
        ProjectileState::Exploding,
        ProjectileState::BombPlaced,
        ProjectileState::BombCountdown,
        ProjectileState::BombExplode,
        ProjectileState::Missile,
    ];

    /// 契约 `player.projectile_*` 字符串（`"other"` 为边界兜底，不属于本枚举）。
    pub const fn contract_name(self) -> &'static str {
        match self {
            ProjectileState::Empty => "empty",
            ProjectileState::NormalBeam => "normal_beam",
            ProjectileState::WaveBeam => "wave_beam",
            ProjectileState::IceBeam => "ice_beam",
            ProjectileState::Exploding => "exploding",
            ProjectileState::BombPlaced => "bomb_placed",
            ProjectileState::BombCountdown => "bomb_countdown",
            ProjectileState::BombExplode => "bomb_explode",
            ProjectileState::Missile => "missile",
        }
    }

    /// 是否光束类（Normal / Wave / Ice）。
    pub const fn is_beam(self) -> bool {
        matches!(
            self,
            ProjectileState::NormalBeam | ProjectileState::WaveBeam | ProjectileState::IceBeam
        )
    }

    /// 是否炸弹类（放置/倒计时/爆炸）。
    pub const fn is_bomb(self) -> bool {
        matches!(
            self,
            ProjectileState::BombPlaced
                | ProjectileState::BombCountdown
                | ProjectileState::BombExplode
        )
    }

    /// 是否为空槽。
    pub const fn is_empty(self) -> bool {
        matches!(self, ProjectileState::Empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projectile_state_names_match_spec_and_are_unique() {
        let names: Vec<&str> = ProjectileState::ALL
            .iter()
            .map(|s| s.contract_name())
            .collect();
        assert_eq!(
            names,
            vec![
                "empty",
                "normal_beam",
                "wave_beam",
                "ice_beam",
                "exploding",
                "bomb_placed",
                "bomb_countdown",
                "bomb_explode",
                "missile",
            ]
        );
        for (i, a) in names.iter().enumerate() {
            for (j, b) in names.iter().enumerate() {
                assert_eq!(i == j, a == b, "name collision {a} vs {b}");
            }
        }
        assert_eq!(ProjectileState::default(), ProjectileState::Empty);
    }

    #[test]
    fn projectile_state_categories() {
        for st in ProjectileState::ALL {
            let (beam, bomb, empty) = match st {
                ProjectileState::NormalBeam
                | ProjectileState::WaveBeam
                | ProjectileState::IceBeam => (true, false, false),
                ProjectileState::BombPlaced
                | ProjectileState::BombCountdown
                | ProjectileState::BombExplode => (false, true, false),
                ProjectileState::Empty => (false, false, true),
                ProjectileState::Exploding | ProjectileState::Missile => (false, false, false),
            };
            assert_eq!(st.is_beam(), beam, "{st:?}");
            assert_eq!(st.is_bomb(), bomb, "{st:?}");
            assert_eq!(st.is_empty(), empty, "{st:?}");
        }
    }
}
