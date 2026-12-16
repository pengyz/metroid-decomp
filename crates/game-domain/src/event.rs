//! 领域事件（只描述阶段 1 需要观测的语义事实）。

use crate::mode::Mode;

/// 模拟产生的事件（顺序即产生顺序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEvent {
    GameModeChanged { mode: Mode },
    PlayerJumped,
    PlayerShot,
}
