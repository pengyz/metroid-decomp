//! 敌人共享框架：槽位/动画计时/移动碰撞/可见性/弹幕池的公共入口。
//!
//! 各敌人垂直切片模块（`skree.rs`、`polyp.rs`、……）通过本模块访问共享机制，
//! 只在本模块内保留跨敌人语义，不再按敌人种类堆叠分派。

use game_data::enemy::EnemyAi;
use game_domain::sound::SfxId;

use super::ai::AiOutcome;
use super::state::{
    EnemyRunError, EnemySlot, SkreeProjectileSlot, ENEMY_PROJECTILE_SLOT_COUNT, ENEMY_SLOT_COUNT,
    SKREE_PROJECTILE_SLOT_COUNT,
};
use super::{BossCounters, EnemyFrameContext};
use crate::player::Player;

pub(crate) use super::animation::{init_active_anim_index, init_resting_anim_index};
pub(crate) use super::movement::{
    apply_speed_to_position, apply_speed_to_position_parts, delta_x_from_acceleration, delta_y_from_acceleration,
    enemy_move_one_pixel_down, enemy_move_one_pixel_left, enemy_move_one_pixel_right, enemy_move_one_pixel_up,
    OnePixelOutcome,
};
#[allow(unused_imports)]
pub(crate) use super::visibility::is_object_visible;

/// 一次敌人 AI 分派所需的全部共享上下文。
///
/// 处理器按需借用其中的字段；未使用的字段由注册表调用者持有。
pub struct AiCall<'a, 'b> {
    pub ai: EnemyAi,
    pub area: u8,
    pub enemies: &'a mut [EnemySlot; ENEMY_SLOT_COUNT],
    pub slot_id: usize,
    pub ctx: &'a EnemyFrameContext<'b>,
    pub pre_ai_status: u8,
    pub skree_projectiles: &'a mut [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    pub enemy_projectiles: &'a mut [EnemySlot; ENEMY_PROJECTILE_SLOT_COUNT],
    pub metroid_latch: &'a mut [u8; ENEMY_SLOT_COUNT],
    pub metroid_on_samus: &'a mut bool,
    pub player: &'a mut Player,
    pub boss_counters: &'a mut BossCounters,
    pub pending_sfx: &'a mut Vec<SfxId>,
}

impl<'a, 'b> AiCall<'a, 'b> {
    /// 当前槽的只读引用。
    pub fn slot(&self) -> &EnemySlot {
        &self.enemies[self.slot_id]
    }

    /// 当前槽的可变引用。
    pub fn slot_mut(&mut self) -> &mut EnemySlot {
        &mut self.enemies[self.slot_id]
    }
}

/// 位移结束后按距离阈值切换跳跃动画（Sidehopper/Waver 共用）。
pub(crate) fn flip_after_displacement(area: u8, slot: &mut EnemySlot, right_anim: u8, left_anim: u8) {
    let mut distance = slot.jump_displacement;
    let negative = if !slot.contact_response.is_bounce() {
        slot.contact_response.rests_on_upper_or_left()
    } else {
        distance & 128 != 0
    };
    if negative {
        distance = distance.wrapping_neg();
    }
    if distance < 8 {
        init_resting_anim_index(area, slot);
        return;
    }
    if distance >= 16 {
        return;
    }
    let index = if slot.behavior.facing() != 0 {
        left_anim
    } else {
        right_anim
    };
    if index != slot.reset_anim_index {
        slot.anim_index = index.wrapping_sub(1);
        slot.reset_anim_index = index;
        slot.anim_delay = 0;
    }
}

/// 公共边界 AI：Tourian 特殊槽返回 `NoMove(1)`。
pub(crate) fn tourian_special_ai(_call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    Ok(AiOutcome::no_move(1))
}

/// 公共边界 AI：`Remove` 槽直接释放并跳过公共尾件。
pub(crate) fn remove_ai(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    call.enemies[call.slot_id].status = 0;
    Ok(AiOutcome::skip())
}

/// 公共边界 AI：`Rts95Cb` 直接返回（跳过公共尾件）。
pub(crate) fn rts95cb_ai(_call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    Ok(AiOutcome::skip())
}

/// 公共边界 AI：空路由指针 fail-loud。
pub(crate) fn null_pointer_ai(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    Err(EnemyRunError::NullPointer {
        area: call.area,
        enemy_type: call.enemies[call.slot_id].enemy_type,
    })
}
