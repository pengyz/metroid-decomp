//! 能力集：玩家已获得的动作与装备。
//!
//! 能力是**领域**概念（「能变球」「能开红门」），不是按键或精灵状态；
//! 「怎么表现这个能力」属呈现与规则层。

/// 能力位集。位数足够覆盖本作全部能力，新增能力只需在此追加一位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AbilitySet(u16);

impl AbilitySet {
    /// 变形球。
    pub const MORPH_BALL: Self = Self(1 << 0);
    /// 导弹。
    pub const MISSILES: Self = Self(1 << 1);
    /// 炸弹。
    pub const BOMBS: Self = Self(1 << 2);
    /// 冰冻光束。
    pub const ICE_BEAM: Self = Self(1 << 3);
    /// 波动光束。
    pub const WAVE_BEAM: Self = Self(1 << 4);
    /// 长光束。
    pub const LONG_BEAM: Self = Self(1 << 5);
    /// 高跳。
    pub const HIGH_JUMP: Self = Self(1 << 6);
    /// 压力服（耐热）。
    pub const VARIA_SUIT: Self = Self(1 << 7);
    /// 螺旋攻击。
    pub const SCREW_ATTACK: Self = Self(1 << 8);

    /// 空集。
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// 是否含有某项能力。
    #[must_use]
    pub const fn has(self, ability: Self) -> bool {
        self.0 & ability.0 == ability.0
    }

    /// 加上某项能力（幂等）。
    #[must_use]
    pub const fn with(self, ability: Self) -> Self {
        Self(self.0 | ability.0)
    }

    /// 去掉某项能力（幂等）。
    #[must_use]
    pub const fn without(self, ability: Self) -> Self {
        Self(self.0 & !ability.0)
    }

    /// 并集。
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// 原始位图（存档与内容包对齐用）。
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// 由原始位图还原（存档迁移用）。
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }
}

#[cfg(test)]
mod tests {
    use super::AbilitySet;

    #[test]
    fn with_and_has_round_trip() {
        let set = AbilitySet::empty()
            .with(AbilitySet::MORPH_BALL)
            .with(AbilitySet::MISSILES);
        assert!(set.has(AbilitySet::MORPH_BALL));
        assert!(set.has(AbilitySet::MISSILES));
        assert!(!set.has(AbilitySet::BOMBS));
    }

    #[test]
    fn with_is_idempotent() {
        let once = AbilitySet::empty().with(AbilitySet::BOMBS);
        let twice = once.with(AbilitySet::BOMBS);
        assert_eq!(once, twice);
    }

    #[test]
    fn without_clears_only_requested_bit() {
        let set = AbilitySet::empty()
            .with(AbilitySet::ICE_BEAM)
            .with(AbilitySet::WAVE_BEAM)
            .without(AbilitySet::ICE_BEAM);
        assert!(!set.has(AbilitySet::ICE_BEAM));
        assert!(set.has(AbilitySet::WAVE_BEAM));
    }

    #[test]
    fn bits_round_trip() {
        let set = AbilitySet::empty()
            .with(AbilitySet::SCREW_ATTACK)
            .with(AbilitySet::VARIA_SUIT);
        assert_eq!(AbilitySet::from_bits(set.bits()), set);
    }

    #[test]
    fn union_keeps_both_sides() {
        let a = AbilitySet::empty().with(AbilitySet::MISSILES);
        let b = AbilitySet::empty().with(AbilitySet::BOMBS);
        let both = a.union(b);
        assert!(both.has(AbilitySet::MISSILES) && both.has(AbilitySet::BOMBS));
    }
}
