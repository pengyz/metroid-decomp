//! 现代瞄准纯函数与开火/放炸弹请求（原 `player.rs` 现代段，拆分自 `player` 模块）。

use crate::{Facing, Position};

use super::PlayerEvent;

/// 开火方向（现代扩展 5 方向；类型定义见本模块 `ShotDirection`）。
pub type FireDirection = crate::ShotDirection;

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
            // NES `SamusRun_SetAnim`：跑动时按 UP 直接切到 NES 上指动画
            // `ObjAnim_SamusRunPntUp`（帧 64-66），不是现代斜向 overlay。
            if up {
                ModernAim::Up
            } else if down {
                ModernAim::DiagonalDown
            } else {
                ModernAim::Forward
            }
        }
        AimPose::Crouching => ModernAim::Forward,
        AimPose::Air => {
            // NES 空中上指是完整上举动画（`ObjAnim_SamusJumpPntUp`，帧 54-57）；
            // 水平方向键不把它改成现代斜向 overlay。
            if up {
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

/// 独立现代输入层（默认 false；不修改 `Buttons`/`InputFrame`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModernInput {
    /// 对角瞄准键（键盘左 Shift / 右 Alt）是否按住。
    pub diagonal_aim: bool,
}

/// 现代姿态（瞬态，不进入 `PlayerAction` 词表与存档）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModernPose {
    #[default]
    Standing,
    Crouching,
}

/// 对角瞄准键的锁定状态（瞬态，对应 MZM `gSamusWeaponInfo.diagonalAim`）。
/// `None`：未锁定；`Up`：diagonal+up 锁定斜上；`Down`：diagonal+down 锁定斜下（松开 down 仍保持）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagonalAim {
    #[default]
    None,
    Up,
    Down,
}

/// 投射物飞行方向（Phase 1 现代开火；`game-core` 以 `FireDirection` 别名沿用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShotDirection {
    #[default]
    Forwards,
    Upwards,
    DiagonalUp,
    DiagonalDown,
    Downwards,
}

/// 现代瞄准方向（瞬态，供开火与渲染读取）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModernAim {
    #[default]
    Forward,
    Up,
    DiagonalUp,
    DiagonalDown,
    Down,
}

#[cfg(test)]
mod domain_tests {
    use super::*;

    #[test]
    fn modern_input_defaults_off() {
        let input = ModernInput::default();
        assert!(!input.diagonal_aim);
    }

    #[test]
    fn modern_pose_and_aim_defaults() {
        assert_eq!(ModernPose::default(), ModernPose::Standing);
        assert_eq!(ModernAim::default(), ModernAim::Forward);
        assert_ne!(ModernAim::Forward, ModernAim::Up);
        assert_ne!(ModernAim::Up, ModernAim::DiagonalUp);
        assert_ne!(ModernAim::DiagonalUp, ModernAim::DiagonalDown);
        assert_ne!(ModernAim::DiagonalDown, ModernAim::Down);
    }

    #[test]
    fn diagonal_aim_defaults_none() {
        assert_eq!(DiagonalAim::default(), DiagonalAim::None);
    }
}
