//! 领域事件（只描述阶段 1 需要观测的语义事实）。

use crate::mode::Mode;
use crate::player::Health;

/// 模拟产生的事件（顺序即产生顺序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEvent {
    GameModeChanged { mode: Mode },
    PlayerJumped,
    PlayerShot,
    PlayerBeamFired,
    PlayerMissileFired,
    PlayerBombPlaced,
    PlayerDamaged { health: Health },
    PlayerDied,
    EnemyKilled { enemy_type: u8 },
    ItemCollected { total: u32 },
    EndingReached { ending_kind: u8 },
    PasswordSubmitted { accepted: bool },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_player_events_construct_and_match() {
        let events = [
            GameEvent::GameModeChanged { mode: Mode::Game },
            GameEvent::PlayerJumped,
            GameEvent::PlayerShot,
            GameEvent::PlayerBeamFired,
            GameEvent::PlayerMissileFired,
            GameEvent::PlayerBombPlaced,
            GameEvent::PlayerDamaged {
                health: Health { energy: 280 },
            },
            GameEvent::PlayerDied,
            GameEvent::EnemyKilled { enemy_type: 5 },
            GameEvent::ItemCollected { total: 3 },
            GameEvent::EndingReached { ending_kind: 2 },
            GameEvent::PasswordSubmitted { accepted: true },
        ];
        assert_eq!(events.len(), 12);
        assert_eq!(events[0], GameEvent::GameModeChanged { mode: Mode::Game });
        assert_eq!(events[1], GameEvent::PlayerJumped);
        assert_eq!(events[2], GameEvent::PlayerShot);
        assert_eq!(events[3], GameEvent::PlayerBeamFired);
        assert_eq!(events[4], GameEvent::PlayerMissileFired);
        assert_eq!(events[5], GameEvent::PlayerBombPlaced);
        assert_eq!(
            events[6],
            GameEvent::PlayerDamaged {
                health: Health { energy: 280 }
            }
        );
        assert_eq!(events[7], GameEvent::PlayerDied);
        assert_eq!(events[8], GameEvent::EnemyKilled { enemy_type: 5 });
        assert_eq!(events[9], GameEvent::ItemCollected { total: 3 });
        assert_eq!(events[10], GameEvent::EndingReached { ending_kind: 2 });
        assert_eq!(events[11], GameEvent::PasswordSubmitted { accepted: true });
        assert_ne!(GameEvent::PlayerBeamFired, GameEvent::PlayerMissileFired);
        assert_ne!(
            GameEvent::EnemyKilled { enemy_type: 5 },
            GameEvent::EnemyKilled { enemy_type: 6 }
        );
        assert_ne!(
            GameEvent::PlayerDamaged {
                health: Health { energy: 280 }
            },
            GameEvent::PlayerDamaged {
                health: Health { energy: 300 }
            }
        );
        assert_ne!(
            GameEvent::PasswordSubmitted { accepted: true },
            GameEvent::PasswordSubmitted { accepted: false }
        );
        assert_ne!(
            GameEvent::EndingReached { ending_kind: 1 },
            GameEvent::EndingReached { ending_kind: 2 }
        );
    }
}
