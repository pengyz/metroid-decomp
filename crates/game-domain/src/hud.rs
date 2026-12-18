//! HUD 语义模型：生命、导弹、能量罐与逃生计时的显示输入。
//!
//! 本类型只保存渲染 HUD 所需的语义值；像素/精灵/布局属呈现层。

/// HUD 状态语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hud {
    /// 当前生命值。
    pub health: u16,
    /// 当前导弹数。
    pub missiles: u8,
    /// 导弹上限。
    pub max_missiles: u8,
    /// 能量罐数量。
    pub energy_tanks: u8,
    /// 逃生计时剩余；`None` 表示不显示逃生计时。
    pub escape_timer: Option<u16>,
}

#[cfg(test)]
mod tests {
    use super::Hud;

    #[test]
    fn default_hud_is_empty_zeroed_state() {
        let hud = Hud::default();
        assert_eq!(hud.health, 0);
        assert_eq!(hud.missiles, 0);
        assert_eq!(hud.max_missiles, 0);
        assert_eq!(hud.energy_tanks, 0);
        assert_eq!(hud.escape_timer, None);
    }

    #[test]
    fn hud_carries_semantic_fields_independently() {
        let hud = Hud {
            health: 999,
            missiles: 15,
            max_missiles: 20,
            energy_tanks: 4,
            escape_timer: Some(120),
        };
        assert_eq!(hud.health, 999);
        assert_eq!(hud.missiles, 15);
        assert_eq!(hud.max_missiles, 20);
        assert_eq!(hud.energy_tanks, 4);
        assert_eq!(hud.escape_timer, Some(120));

        let without_timer = Hud {
            escape_timer: None,
            ..hud
        };
        assert_eq!(without_timer.escape_timer, None);
        assert_eq!(without_timer.health, 999);
    }
}
