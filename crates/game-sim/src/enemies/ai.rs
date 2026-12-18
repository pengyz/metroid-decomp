//! 敌人 AI 分派。Task 2 只落地公共边界语义（Remove / Rts95Cb / Boss / NullPointer）；
//! 普通 AI 家族由 Task 3 与 Task 5 接入。

use game_data::enemy::{enemy_ai, EnemyAi};

use super::state::{EnemyRunError, EnemySlot};

/// AI 执行完后的公共分派结果。
///
/// `enters_decide` 为假时（`RemoveEnemy` / `Rts95Cb`）函数直接返回，不再进入
/// `UpdateEnemyCommon_Decide` 的动画/移动/清标志尾件。动画延迟通道由 Task 3/5
/// 的各 AI 家族填入（对应原版 `$00/$01`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AiOutcome {
    pub enters_decide: bool,
    pub active_anim_delay: u8,
    pub resting_anim_delay: u8,
}

/// 区分 Boss 家族（S5 边界）与普通 AI。
#[must_use]
pub fn is_boss(ai: EnemyAi) -> bool {
    matches!(
        ai,
        EnemyAi::Kraid
            | EnemyAi::KraidLint
            | EnemyAi::KraidNail
            | EnemyAi::Ridley
            | EnemyAi::RidleyFireball
    )
}

/// 按 `area` 与槽 `enemy_type` 分派一次 AI。未实现分支返回 `AiMissing`。
pub fn run_ai(area: u8, enemy_type: u8, slot: &mut EnemySlot) -> Result<AiOutcome, EnemyRunError> {
    let ai = enemy_ai(area, enemy_type)?;
    match ai {
        EnemyAi::Remove => {
            slot.status = 0;
            Ok(AiOutcome::default())
        }
        EnemyAi::Rts95Cb => Ok(AiOutcome::default()),
        EnemyAi::NullPointer => Err(EnemyRunError::NullPointer { area, enemy_type }),
        ai if is_boss(ai) => Err(EnemyRunError::Unsupported(ai)),
        ai => Err(EnemyRunError::AiMissing(ai)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::EnemyStatus;

    #[test]
    fn remove_and_rts_stub_are_boundary_only() {
        let mut slot = EnemySlot::default();
        slot.status = EnemyStatus::Active.code();
        // Norfair type 3 是 RemoveEnemy。
        let outcome = run_ai(1, 3, &mut slot).unwrap();
        assert!(!outcome.enters_decide);
        assert_eq!(slot.status, EnemyStatus::NoEnemy.code());
        // Kraid type 2 是 RTS_95CB 空操作。
        let mut slot2 = EnemySlot::default();
        slot2.status = EnemyStatus::Active.code();
        slot2.health = 9;
        let outcome = run_ai(2, 2, &mut slot2).unwrap();
        assert!(!outcome.enters_decide);
        assert_eq!(slot2.status, EnemyStatus::Active.code());
        assert_eq!(slot2.health, 9);
    }

    #[test]
    fn boss_null_and_missing_are_distinct_errors() {
        let mut slot = EnemySlot::default();
        assert_eq!(
            run_ai(0, 11, &mut slot).unwrap_err(),
            EnemyRunError::NullPointer {
                area: 0,
                enemy_type: 11
            }
        );
        assert_eq!(
            run_ai(2, 8, &mut slot).unwrap_err(),
            EnemyRunError::Unsupported(EnemyAi::Kraid)
        );
        assert_eq!(
            run_ai(0, 0, &mut slot).unwrap_err(),
            EnemyRunError::AiMissing(EnemyAi::SidehopperFloor)
        );
        assert_eq!(
            run_ai(5, 0, &mut slot).unwrap_err(),
            EnemyRunError::InvalidArea(5)
        );
        assert_eq!(
            run_ai(0, 64 | 16, &mut slot).unwrap_err(),
            EnemyRunError::InvalidType(16)
        );
    }
}
