//! 每区敌人类型→AI 路由（阶段 2 S3）。
//!
//! 证据：`refs/m1disasm/SRC/prg{1..5}_*.asm` 的 `ChooseEnemyAIRoutine` 表
//! （`0N:95E5`），每区 16 项 `EnemyAi` 跳表。`EnemyAi` 只是语义路由标签，
//! 对应 AI 实现按 Task 3/5 逐步落地；Boss 项必须 fail-loud（S5 边界）。

/// 每区 `ChooseEnemyAIRoutine` 的语义路由标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyAi {
    SidehopperFloor,
    SidehopperCeiling,
    Waver,
    RipperI,
    RipperII,
    Skree,
    Crawler,
    Rio,
    PipeBug,
    Squeept,
    Swooper00,
    Swooper01,
    Multiviola,
    Dragon,
    Polyp,
    Metroid,
    Rinka,
    TourianSpecial,
    Kraid,
    KraidLint,
    KraidNail,
    Ridley,
    RidleyFireball,
    Remove,
    Rts95Cb,
    NullPointer,
}

/// AI 路由查询失败（区号或 etype 超出五区 16 项表；不 panic）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnemyAiError {
    InvalidArea(u8),
    InvalidType(u8),
}

const BRINSTAR: [EnemyAi; 16] = [
    EnemyAi::SidehopperFloor,
    EnemyAi::SidehopperCeiling,
    EnemyAi::Waver,
    EnemyAi::RipperI,
    EnemyAi::Skree,
    EnemyAi::Crawler,
    EnemyAi::Rio,
    EnemyAi::PipeBug,
    EnemyAi::Kraid,
    EnemyAi::KraidLint,
    EnemyAi::KraidNail,
    EnemyAi::NullPointer,
    EnemyAi::NullPointer,
    EnemyAi::NullPointer,
    EnemyAi::NullPointer,
    EnemyAi::NullPointer,
];

const NORFAIR: [EnemyAi; 16] = [
    EnemyAi::Swooper00,
    EnemyAi::Swooper01,
    EnemyAi::RipperII,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Crawler,
    EnemyAi::PipeBug,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Squeept,
    EnemyAi::Multiviola,
    EnemyAi::Dragon,
    EnemyAi::Polyp,
    EnemyAi::Remove,
];

const TOURIAN: [EnemyAi; 16] = [
    EnemyAi::Metroid,
    EnemyAi::Metroid,
    EnemyAi::TourianSpecial,
    EnemyAi::Remove,
    EnemyAi::Rinka,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Remove,
];

const KRAID: [EnemyAi; 16] = [
    EnemyAi::SidehopperFloor,
    EnemyAi::SidehopperCeiling,
    EnemyAi::Rts95Cb,
    EnemyAi::RipperI,
    EnemyAi::Skree,
    EnemyAi::Crawler,
    EnemyAi::Rts95Cb,
    EnemyAi::PipeBug,
    EnemyAi::Kraid,
    EnemyAi::KraidLint,
    EnemyAi::KraidNail,
    EnemyAi::Rts95Cb,
    EnemyAi::Rts95Cb,
    EnemyAi::Rts95Cb,
    EnemyAi::Rts95Cb,
    EnemyAi::Rts95Cb,
];

const RIDLEY: [EnemyAi; 16] = [
    EnemyAi::Swooper00,
    EnemyAi::Swooper01,
    EnemyAi::SidehopperFloor,
    EnemyAi::SidehopperCeiling,
    EnemyAi::Remove,
    EnemyAi::Remove,
    EnemyAi::Crawler,
    EnemyAi::PipeBug,
    EnemyAi::Remove,
    EnemyAi::Ridley,
    EnemyAi::RidleyFireball,
    EnemyAi::Remove,
    EnemyAi::Multiviola,
    EnemyAi::Remove,
    EnemyAi::Polyp,
    EnemyAi::Remove,
];

fn table(area: u8) -> &'static [EnemyAi; 16] {
    match area & 15 {
        0 => &BRINSTAR,
        1 => &NORFAIR,
        2 => &KRAID,
        3 => &TOURIAN,
        4 => &RIDLEY,
        _ => unreachable!("enemy_ai 已校验 area"),
    }
}

/// 按区与敌人类型（低 6 位）返回 AI 路由；无效区号/etype 返回错误而非 panic。
pub fn enemy_ai(area: u8, enemy_type: u8) -> Result<EnemyAi, EnemyAiError> {
    let area = area & 15;
    if area > 4 {
        return Err(EnemyAiError::InvalidArea(area));
    }
    let enemy_type = enemy_type & 63;
    if enemy_type >= 16 {
        return Err(EnemyAiError::InvalidType(enemy_type));
    }
    Ok(table(area)[usize::from(enemy_type)])
}

#[cfg(test)]
mod tests {
    use super::{enemy_ai, EnemyAi, EnemyAiError};

    fn expected_table(area: u8) -> [EnemyAi; 16] {
        match area {
            0 => [
                EnemyAi::SidehopperFloor,
                EnemyAi::SidehopperCeiling,
                EnemyAi::Waver,
                EnemyAi::RipperI,
                EnemyAi::Skree,
                EnemyAi::Crawler,
                EnemyAi::Rio,
                EnemyAi::PipeBug,
                EnemyAi::Kraid,
                EnemyAi::KraidLint,
                EnemyAi::KraidNail,
                EnemyAi::NullPointer,
                EnemyAi::NullPointer,
                EnemyAi::NullPointer,
                EnemyAi::NullPointer,
                EnemyAi::NullPointer,
            ],
            1 => [
                EnemyAi::Swooper00,
                EnemyAi::Swooper01,
                EnemyAi::RipperII,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Crawler,
                EnemyAi::PipeBug,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Squeept,
                EnemyAi::Multiviola,
                EnemyAi::Dragon,
                EnemyAi::Polyp,
                EnemyAi::Remove,
            ],
            2 => [
                EnemyAi::SidehopperFloor,
                EnemyAi::SidehopperCeiling,
                EnemyAi::Rts95Cb,
                EnemyAi::RipperI,
                EnemyAi::Skree,
                EnemyAi::Crawler,
                EnemyAi::Rts95Cb,
                EnemyAi::PipeBug,
                EnemyAi::Kraid,
                EnemyAi::KraidLint,
                EnemyAi::KraidNail,
                EnemyAi::Rts95Cb,
                EnemyAi::Rts95Cb,
                EnemyAi::Rts95Cb,
                EnemyAi::Rts95Cb,
                EnemyAi::Rts95Cb,
            ],
            3 => [
                EnemyAi::Metroid,
                EnemyAi::Metroid,
                EnemyAi::TourianSpecial,
                EnemyAi::Remove,
                EnemyAi::Rinka,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Remove,
            ],
            4 => [
                EnemyAi::Swooper00,
                EnemyAi::Swooper01,
                EnemyAi::SidehopperFloor,
                EnemyAi::SidehopperCeiling,
                EnemyAi::Remove,
                EnemyAi::Remove,
                EnemyAi::Crawler,
                EnemyAi::PipeBug,
                EnemyAi::Remove,
                EnemyAi::Ridley,
                EnemyAi::RidleyFireball,
                EnemyAi::Remove,
                EnemyAi::Multiviola,
                EnemyAi::Remove,
                EnemyAi::Polyp,
                EnemyAi::Remove,
            ],
            _ => unreachable!(),
        }
    }

    #[test]
    fn five_area_routing_tables_match_asm() {
        for area in 0..=4 {
            let expected = expected_table(area);
            for (enemy_type, ai) in expected.into_iter().enumerate() {
                assert_eq!(
                    enemy_ai(area, enemy_type as u8),
                    Ok(ai),
                    "{area}/{enemy_type}"
                );
            }
        }
    }

    #[test]
    fn area_order_anchors_follow_in_area_numbering() {
        // 区号=InArea&$0F：0=Brinstar,1=Norfair,2=Kraid,3=Tourian,4=Ridley。
        assert_eq!(enemy_ai(0, 0), Ok(EnemyAi::SidehopperFloor));
        assert_eq!(enemy_ai(1, 0), Ok(EnemyAi::Swooper00));
        assert_eq!(enemy_ai(2, 8), Ok(EnemyAi::Kraid));
        assert_eq!(enemy_ai(3, 0), Ok(EnemyAi::Metroid));
        assert_eq!(enemy_ai(3, 2), Ok(EnemyAi::TourianSpecial));
        assert_eq!(enemy_ai(4, 9), Ok(EnemyAi::Ridley));
        assert_eq!(enemy_ai(18, 8), Ok(EnemyAi::Kraid));
    }

    #[test]
    fn enemy_type_bit7_and_bit6_are_masked() {
        assert_eq!(enemy_ai(0, 128 | 64 | 5), Ok(EnemyAi::Crawler));
        assert_eq!(enemy_ai(1, 128 | 64 | 13), Ok(EnemyAi::Dragon));
    }

    #[test]
    fn invalid_area_or_type_returns_error_instead_of_panicking() {
        assert_eq!(enemy_ai(5, 0), Err(EnemyAiError::InvalidArea(5)));
        assert_eq!(enemy_ai(255, 0), Err(EnemyAiError::InvalidArea(15)));
        assert_eq!(enemy_ai(0, 16), Err(EnemyAiError::InvalidType(16)));
        assert_eq!(enemy_ai(0, 63), Err(EnemyAiError::InvalidType(63)));
        assert_eq!(enemy_ai(0, 64), Ok(EnemyAi::SidehopperFloor));
    }
}
