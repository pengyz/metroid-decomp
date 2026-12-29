//! 敌人 AI 注册表：敌人种类 → 垂直切片处理器。
//!
//! 新增敌人只需新增一个模块并在此登记一项；`ai.rs` 不再按敌人种类分派。

use game_data::enemy::EnemyAi;

use super::ai::AiOutcome;
use super::framework::{self, AiCall};
use super::state::EnemyRunError;
use super::{
    boss, crawler, dragon, metroid, multiviola, pipe_bug, polyp, rinka, rio, ripper, sidehopper, skree, squeept,
    swooper, waver,
};

/// 敌人 AI 处理器的统一签名。
pub type EnemyAiFn = for<'a, 'b> fn(&mut AiCall<'a, 'b>) -> Result<AiOutcome, EnemyRunError>;

/// 一款敌人 AI 的注册项。
pub struct EnemyEntry {
    pub ai: EnemyAi,
    pub handler: EnemyAiFn,
}

/// 全部已登记敌人的 AI 处理器表（按 `EnemyAi` 变体一一对应）。
pub const REGISTRY: [EnemyEntry; 26] = [
    EnemyEntry {
        ai: EnemyAi::SidehopperFloor,
        handler: sidehopper::ai_sidehopper_floor,
    },
    EnemyEntry {
        ai: EnemyAi::SidehopperCeiling,
        handler: sidehopper::ai_sidehopper_ceiling,
    },
    EnemyEntry {
        ai: EnemyAi::Waver,
        handler: waver::ai_waver,
    },
    EnemyEntry {
        ai: EnemyAi::RipperI,
        handler: ripper::ai_ripper_i,
    },
    EnemyEntry {
        ai: EnemyAi::RipperII,
        handler: ripper::ai_ripper_ii,
    },
    EnemyEntry {
        ai: EnemyAi::Skree,
        handler: skree::ai_skree,
    },
    EnemyEntry {
        ai: EnemyAi::Crawler,
        handler: crawler::ai_crawler,
    },
    EnemyEntry {
        ai: EnemyAi::Rio,
        handler: rio::ai_rio,
    },
    EnemyEntry {
        ai: EnemyAi::PipeBug,
        handler: pipe_bug::ai_pipe_bug,
    },
    EnemyEntry {
        ai: EnemyAi::Squeept,
        handler: squeept::ai_squeept,
    },
    EnemyEntry {
        ai: EnemyAi::Swooper00,
        handler: swooper::ai_swooper_00,
    },
    EnemyEntry {
        ai: EnemyAi::Swooper01,
        handler: swooper::ai_swooper_01,
    },
    EnemyEntry {
        ai: EnemyAi::Multiviola,
        handler: multiviola::ai_multiviola,
    },
    EnemyEntry {
        ai: EnemyAi::Dragon,
        handler: dragon::ai_dragon,
    },
    EnemyEntry {
        ai: EnemyAi::Polyp,
        handler: polyp::ai_polyp,
    },
    EnemyEntry {
        ai: EnemyAi::Metroid,
        handler: metroid::ai_metroid,
    },
    EnemyEntry {
        ai: EnemyAi::Rinka,
        handler: rinka::ai_rinka,
    },
    EnemyEntry {
        ai: EnemyAi::TourianSpecial,
        handler: framework::tourian_special_ai,
    },
    EnemyEntry {
        ai: EnemyAi::Kraid,
        handler: boss::ai_kraid,
    },
    EnemyEntry {
        ai: EnemyAi::KraidLint,
        handler: boss::ai_kraid_lint,
    },
    EnemyEntry {
        ai: EnemyAi::KraidNail,
        handler: boss::ai_kraid_lint,
    },
    EnemyEntry {
        ai: EnemyAi::Ridley,
        handler: boss::ai_ridley,
    },
    EnemyEntry {
        ai: EnemyAi::RidleyFireball,
        handler: boss::ai_ridley_fireball,
    },
    EnemyEntry {
        ai: EnemyAi::Remove,
        handler: framework::remove_ai,
    },
    EnemyEntry {
        ai: EnemyAi::Rts95Cb,
        handler: framework::rts95cb_ai,
    },
    EnemyEntry {
        ai: EnemyAi::NullPointer,
        handler: framework::null_pointer_ai,
    },
];

/// 查找某敌人的注册项。
#[must_use]
pub fn lookup(ai: EnemyAi) -> Option<&'static EnemyEntry> {
    REGISTRY.iter().find(|entry| entry.ai == ai)
}

/// 按 `EnemyAi` 分派一次 AI；未登记分支返回 `AiMissing`。
pub fn dispatch(ai: EnemyAi, call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    match lookup(ai) {
        Some(entry) => (entry.handler)(call),
        None => Err(EnemyRunError::AiMissing(ai)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::enemy::enemy_ai;

    #[test]
    fn every_enemy_ai_variant_is_registered() {
        // 从五区×16 项 `ChooseEnemyAIRoutine` 路由表反推生产可达的变体集合；
        // 路由表可达的变体未登记到 `REGISTRY` 时本测试会失败（仅加枚举变体而
        // 未进入任何路由表时不可达，本测试不检查）。
        let mut seen: Vec<EnemyAi> = Vec::new();
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                let ai = enemy_ai(area, enemy_type).expect("五区 16 项路由表");
                if !seen.contains(&ai) {
                    seen.push(ai);
                }
            }
        }
        assert_eq!(seen.len(), REGISTRY.len(), "路由表出现的变体数应与注册表项数一致");
        for ai in &seen {
            assert!(lookup(*ai).is_some(), "missing registry entry for {ai:?}");
        }
        for entry in REGISTRY {
            assert!(seen.contains(&entry.ai), "unexpected registry entry {:?}", entry.ai);
        }
    }

    #[test]
    fn every_area_type_route_resolves_through_registry() {
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                let ai = enemy_ai(area, enemy_type).unwrap();
                assert!(lookup(ai).is_some(), "area {area} type {enemy_type} -> {ai:?} missing");
            }
        }
    }
}
