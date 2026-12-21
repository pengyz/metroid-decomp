//! 敌人公共状态机：Resting/Active/Explode/Frozen/Pickup/Hurt 的前置块、
//! ForceSpeed、距离阈值、激活与公共三入口。

use game_data::assets;
use game_domain::sound::SfxId;

use super::ai::{run_ai, AiOutcome, AiTail};
use super::animation::{
    advance_enemy_animation, init_active_anim_index, init_resting_anim_index,
    update_contact_response,
};
use super::state::{EnemyRunError, EnemySlot};
use super::visibility::is_object_visible;
use super::{EnemyFrameContext, EnemyPool};
use crate::player::Player;

/// 公共尾件入口（`UpdateEnemyCommon_Decide` 三分支）。
pub enum CommonTail {
    Full,
    NoMove,
    NoMoveNoAnim,
}

const STATUS_EXPLODE: u8 = 3;
const STATUS_FROZEN: u8 = 4;
const STATUS_PICKUP: u8 = 5;
const STATUS_HURT: u8 = 6;
const WEAPON_ACTION_WAVE: u8 = 2;
const WEAPON_ACTION_ICE: u8 = 3;
const WEAPON_ACTION_MISSILE: u8 = 11;
const WEAPON_ACTION_SCREW_ATTACK: u8 = 129;
const FRAME_NONE: u8 = 247;
const PICKUP_TYPE_TABLE: [u8; 8] = [128, 129, 137, 128, 129, 137, 129, 137];

/// 当前区对应的 PRG bank（`BankTable 07:CA30` 减 1）。
const AREA_ROM_WINDOWS: [usize; 5] = [1, 2, 4, 3, 5];

pub(crate) fn area_rom_window(area: u8) -> usize {
    AREA_ROM_WINDOWS
        .get(usize::from(area))
        .copied()
        .unwrap_or(1)
}

fn enemy_type_is_metroid(area: u8, enemy_type: u8) -> bool {
    // `LoadTableAt977B`：`lda L977B,y / asl`，因此 `and #$20` 测的是原始字节 bit4。
    assets::enemy_facing(area)
        .get(usize::from(enemy_type & 63))
        .copied()
        .unwrap_or(0)
        & 16
        != 0
}

/// `DrawEnemy` 在行为侧需要保留的状态语义：
/// 空帧 `$F7` 不触碰半径与可见标志；`place==1` 递增 chunky 计时，到 25
/// 触发 `EnemyCompleteDeath` 并跳过本帧半径/可见性更新。
/// 返回 `true` 表示本帧触发了 `EnemyCompleteDeath`。
pub(crate) fn draw_enemy_state(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    if slot.anim_frame == FRAME_NONE {
        return false;
    }
    let frame = slot.anim_frame;
    let frame_index = usize::from(frame & 127) + if frame & 128 != 0 { 128 } else { 0 };
    let Some((offset, length)) = assets::enemy_frame_off(area, frame_index) else {
        return false;
    };
    let frames = assets::enemy_frames(area);
    let offset = offset as usize;
    let control = frames.get(offset).copied().unwrap_or(0);
    if control & 15 == 1 {
        let next = slot.chunky_explosion_timer().wrapping_add(1);
        slot.set_chunky_explosion_timer(next);
        if next == 25 {
            return true;
        }
    }
    if length > 2 {
        if let (Some(&radius_y), Some(&radius_x)) = (frames.get(offset + 1), frames.get(offset + 2))
        {
            slot.radius_y = radius_y;
            slot.radius_x = radius_x;
        }
    }
    slot.behavior.visible = is_object_visible(
        slot.x,
        slot.y,
        slot.radius_x,
        slot.name_table_page,
        ctx.name_table_control,
        ctx.scroll_direction,
        ctx.scroll_x,
        ctx.scroll_y,
    );
    false
}

fn no_move_no_anim(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
    preserve_is_hit: bool,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    let completed = if pool.enemies[slot_id].status != 0 {
        draw_enemy_state(area, &mut pool.enemies[slot_id], ctx)
    } else {
        false
    };
    if completed {
        complete_enemy_death(pool, slot_id, ctx, player)?;
    }
    let slot = &mut pool.enemies[slot_id];
    if !preserve_is_hit {
        slot.is_hit = 0;
    }
    slot.weapon_action = 0;
    Ok(())
}

fn finish_tail(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
    tail: CommonTail,
    active_delay: u8,
    resting_delay: u8,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    match tail {
        CommonTail::NoMoveNoAnim => no_move_no_anim(pool, slot_id, ctx, player, false),
        CommonTail::NoMove => {
            {
                let slot = &mut pool.enemies[slot_id];
                advance_enemy_animation(area, slot, resting_delay, slot_id as u8)?;
            }
            no_move_no_anim(pool, slot_id, ctx, player, false)
        }
        CommonTail::Full => {
            let moved = {
                let slot = &mut pool.enemies[slot_id];
                advance_enemy_animation(area, slot, active_delay, slot_id as u8)?;
                super::movement::enemy_move(area, slot, ctx)?
            };
            if moved {
                no_move_no_anim(pool, slot_id, ctx, player, false)?;
            }
            Ok(())
        }
    }
}

fn decide_tail(pre_ai_status: u8) -> CommonTail {
    match pre_ai_status {
        1 => CommonTail::NoMove,
        3 => CommonTail::NoMoveNoAnim,
        _ => CommonTail::Full,
    }
}

fn finish_ai_tail(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
    pre_ai_status: u8,
    outcome: AiOutcome,
) -> Result<(), EnemyRunError> {
    let tail = match outcome.tail {
        AiTail::Skip => return Ok(()),
        AiTail::Decide => decide_tail(pre_ai_status),
        AiTail::NoMove => CommonTail::NoMove,
        AiTail::NoMoveNoAnim => CommonTail::NoMoveNoAnim,
        AiTail::Full => CommonTail::Full,
    };
    finish_tail(
        pool,
        slot_id,
        ctx,
        player,
        tail,
        outcome.active_anim_delay,
        outcome.resting_anim_delay,
    )
}

/// `UpdateEnemy_Pickup 07:F483` 接触奖励：`animFrame` 决定掉落类型，`enemy_type`
/// 非零表示 Metroid 掉落（S3 掉落生成时写 0 或 32）。
fn settle_pickup_reward(frame: u8, enemy_type: u8, player: &mut Player) {
    if frame == 128 {
        let add = if enemy_type != 0 { 30 } else { 2 };
        let (sum, carry) = player.missiles.overflowing_add(add);
        player.missiles = if carry || sum >= player.max_missiles {
            player.max_missiles
        } else {
            sum
        };
        return;
    }
    let health_change = if enemy_type != 0 {
        3u16 << 8
    } else if frame == 129 {
        80
    } else {
        2u16 << 8
    };
    player.add_health_bcd(health_change);
}

fn pickup_drop_allowed(
    pool: &mut EnemyPool,
    player_max_missiles: u8,
    frame: u8,
    l968b: u8,
) -> bool {
    if frame == 128 {
        let max = pool.pickup_missile_qty_max;
        let cur = pool.pickup_missile_qty_cur;
        if max == cur || player_max_missiles == 0 {
            return false;
        }
        pool.pickup_missile_qty_cur = cur.wrapping_add(1);
        true
    } else {
        let max = pool.pickup_energy_qty_max;
        let cur = pool.pickup_energy_qty_cur;
        if max == cur {
            return false;
        }
        pool.pickup_energy_qty_cur = cur.wrapping_add(1);
        frame != 137 || (l968b & 1) != 0
    }
}

fn reset_tourian_pickup_quota(pool: &mut EnemyPool) {
    pool.pickup_missile_qty_max = 1;
    pool.pickup_energy_qty_max = 1;
    pool.pickup_missile_qty_cur = 0;
    pool.pickup_energy_qty_cur = 0;
}

/// `EnemyCompleteDeath 07:DCF5`（含 `@SkipChunkyExplosion` 行为；chunky 计时由调用方决定是否跳过）。
pub fn complete_enemy_death(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    if area == 3 {
        let enemy_type = pool.enemies[slot_id].enemy_type;
        if enemy_type == 2 || enemy_type == 4 {
            pool.enemies[slot_id].status = 0;
            return Ok(());
        }
    }
    let is_tourian = area == 3;
    if pool.enemies[slot_id].prev_status & 64 != 0 {
        let kind = match area & 15 {
            2 => Some(game_domain::StatueKind::Kraid),
            4 => Some(game_domain::StatueKind::Ridley),
            _ => None,
        };
        let already = kind.is_some_and(|kind| {
            let index = if kind == game_domain::StatueKind::Kraid {
                0
            } else {
                1
            };
            pool.boss_defeated[index] || pool.pending_boss_defeats.contains(&kind)
        });
        if !already {
            let (sum, carry) = player.missiles.overflowing_add(75);
            player.missiles = if carry { 255 } else { sum };
            let (sum, carry) = player.max_missiles.overflowing_add(75);
            player.max_missiles = if carry { 255 } else { sum };
        }
        if !is_tourian {
            if let Some(kind) = kind {
                if !already {
                    pool.pending_boss_defeats.push(kind);
                }
                pool.mini_boss_kill_delay = area & 15;
            }
        }
        if is_tourian {
            // 07:DD75 的 `bne LDD5B` 直接进入 Tourian 配额复位/重试路径，
            // 不经过 Pickup 状态/type/timer 覆盖（Tourian 无小Boss，此组合实际不可达）。
            // 原版 Temp00（L968B 缓存）此时未刷新；按 0 处理大能量门，保持行为确定性。
            reset_tourian_pickup_quota(pool);
            let r = ctx.rng.random_number_1;
            let frame = PICKUP_TYPE_TABLE[usize::from(r & 7)];
            pool.enemies[slot_id].anim_frame = frame;
            if pickup_drop_allowed(pool, player.max_missiles, frame, 0) {
                return Ok(());
            }
            reset_tourian_pickup_quota(pool);
            if !pickup_drop_allowed(pool, player.max_missiles, frame, 0) {
                pool.enemies[slot_id].status = 0;
            }
            return Ok(());
        }
        pool.enemies[slot_id].status = 0;
        return Ok(());
    }
    let orig_type = pool.enemies[slot_id].enemy_type;
    let l968b = assets::rom_table_968b(area_rom_window(area), orig_type);
    let metroid = enemy_type_is_metroid(area, orig_type);
    {
        let slot = &mut pool.enemies[slot_id];
        slot.enemy_type = if metroid { 32 } else { 0 };
        slot.status = STATUS_PICKUP;
        slot.state_timer = 96;
    }
    let r = ctx.rng.random_number_1;
    if r < 16 && !is_tourian {
        pool.enemies[slot_id].status = 0;
        return Ok(());
    }
    if r < 16 {
        reset_tourian_pickup_quota(pool);
    }
    let frame = PICKUP_TYPE_TABLE[usize::from(r & 7)];
    pool.enemies[slot_id].anim_frame = frame;
    if pickup_drop_allowed(pool, player.max_missiles, frame, l968b) {
        return Ok(());
    }
    if !is_tourian {
        pool.enemies[slot_id].status = 0;
        return Ok(());
    }
    reset_tourian_pickup_quota(pool);
    if !pickup_drop_allowed(pool, player.max_missiles, frame, l968b) {
        // BUG-094：原版此处对“重试仍失败”无出口（无限循环）。Stage A 按旧 core/规格截断并登记
        // docs/bug-ledger.md；不复刻挂死。
        pool.enemies[slot_id].status = 0;
    }
    Ok(())
}

/// `ExplodeEnemy 07:F611`：进入 Explode、可能的 regular-beam 直接死亡、死亡动画与爆炸槽。
/// `special_attributes_entry` 必须是命中入口保存高两位（扣到 0 时槽内字段已被 Hurt 分支改写）。
pub fn explode_enemy(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
    special_attributes_entry: u8,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    pool.enemies[slot_id].status = STATUS_EXPLODE;
    let regular_beam_skip =
        special_attributes_entry & 64 == 0 && pool.enemies[slot_id].weapon_action < 2;
    if regular_beam_skip {
        complete_enemy_death(pool, slot_id, ctx, player)?;
    }
    {
        let slot = &mut pool.enemies[slot_id];
        let facing = slot.behavior.facing();
        let death_index = (((slot.enemy_type & 31) << 1) | facing) & 31;
        let anim = assets::enemy_death_anim(area)
            .get(usize::from(death_index))
            .copied()
            .unwrap_or(0);
        slot.reset_anim_index = anim;
        slot.anim_index = anim;
        slot.anim_delay = 0;
        slot.set_chunky_explosion_timer(0);
    }
    if let Some(index) = pool.explosions.iter().position(|slot| slot.status == 0) {
        let anim = assets::explosion_anim(area);
        let quantity = if special_attributes_entry & 64 != 0 {
            3
        } else {
            0
        };
        let (y, x, page) = {
            let slot = &pool.enemies[slot_id];
            (slot.y, slot.x, slot.name_table_page)
        };
        let slot = &mut pool.explosions[index];
        slot.status = 1;
        slot.reset_anim_index = anim;
        slot.anim_index = anim;
        slot.anim_delay = 0;
        slot.delay = 10;
        slot.quantity = quantity;
        slot.y = y;
        slot.x = x;
        slot.name_table_page = page;
    }
    Ok(())
}

/// `EnemyReactToSamusProjectile 07:F4C9`（命中进入下一帧 Resting/Active/Frozen 状态时调用）。
pub fn react_to_player_projectile(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    if pool.enemies[slot_id].is_hit & 32 == 0 {
        return Ok(());
    }
    let enemy_type = pool.enemies[slot_id].enemy_type;
    let status = pool.enemies[slot_id].status;
    let weapon_action = pool.enemies[slot_id].weapon_action;
    let special = pool.enemies[slot_id].special_attributes;
    let metroid = enemy_type_is_metroid(area, enemy_type);
    let miniboss = special & 64 != 0;
    if weapon_action == WEAPON_ACTION_ICE && !miniboss && status != STATUS_FROZEN {
        {
            let slot = &mut pool.enemies[slot_id];
            slot.prev_status = status;
            slot.status = STATUS_FROZEN;
            slot.state_timer = 64;
        }
        if metroid {
            pool.enemies[slot_id].health = 5;
            pool.metroid_latch[slot_id] = 0;
            pool.metroid_on_samus = false;
        }
        return Ok(());
    }
    if pool.enemies[slot_id].health == 255 {
        pool.pending_sfx.push(if metroid {
            SfxId::MetroidHit
        } else {
            SfxId::Metal
        });
        if !metroid {
            let slot = &mut pool.enemies[slot_id];
            slot.is_hit = 0;
            slot.weapon_action = 0;
        }
        return Ok(());
    }
    // 旧 `EnemyReactToSamusProjectile@notFreezingProjectile`：先播受击音效；
    // Metroid 非导弹 / 非 Metroid 被导弹或螺旋秒杀都保留这次受击音。
    let hurt_sfx = if miniboss {
        SfxId::BossHitLead1
    } else {
        match assets::rom_table_968b(area_rom_window(area), enemy_type) & 12 {
            0 | 4 => SfxId::EnemyHit,
            8 => SfxId::BigEnemyHit,
            _ => SfxId::MetroidHit,
        }
    };
    pool.pending_sfx.push(hurt_sfx);
    if metroid && weapon_action != WEAPON_ACTION_MISSILE {
        pool.pending_sfx.push(SfxId::MetroidHit);
        return Ok(());
    }
    {
        let slot = &mut pool.enemies[slot_id];
        let base = if slot.status == STATUS_FROZEN {
            slot.prev_status
        } else {
            slot.status
        };
        slot.prev_status = base | slot.special_attributes;
    }
    if !miniboss
        && !metroid
        && (weapon_action == WEAPON_ACTION_MISSILE || weapon_action == WEAPON_ACTION_SCREW_ATTACK)
    {
        return explode_enemy(pool, slot_id, ctx, player, special);
    }
    let damage_count = {
        let y_reg = if miniboss || metroid {
            pool.enemies[slot_id].enemy_type
        } else {
            weapon_action
        };
        if y_reg == WEAPON_ACTION_WAVE {
            2
        } else if miniboss && weapon_action == WEAPON_ACTION_MISSILE {
            4
        } else {
            1
        }
    };
    {
        let slot = &mut pool.enemies[slot_id];
        slot.status = STATUS_HURT;
        slot.special_attributes = if miniboss { 3 } else { 10 };
        for _ in 0..damage_count {
            slot.health = slot.health.wrapping_sub(1);
            if slot.health == 0 {
                break;
            }
        }
    }
    if pool.enemies[slot_id].health == 0 {
        explode_enemy(pool, slot_id, ctx, player, special)
    } else {
        Ok(())
    }
}

fn run_ai_for_slot(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
    player: &mut Player,
) -> Result<AiOutcome, EnemyRunError> {
    let post_react_status = pool.enemies[slot_id].status;
    let outcome = {
        let EnemyPool {
            enemies,
            enemy_projectiles,
            skree_projectiles,
            metroid_latch,
            metroid_on_samus,
            boss_counters,
            pending_sfx,
            ..
        } = pool;
        run_ai(
            ctx.area,
            enemies,
            ctx,
            slot_id,
            pre_ai_status,
            skree_projectiles,
            enemy_projectiles,
            metroid_latch,
            metroid_on_samus,
            player,
            boss_counters,
            pending_sfx,
        )
    };
    match outcome {
        Ok(outcome) => Ok(outcome),
        // CompleteDeath 会把 type 改写为 0/$20；$20 的 AI 表下标在旧核心中为 Null（no-op）。
        Err(EnemyRunError::InvalidType(_))
            if post_react_status == 0 || post_react_status == STATUS_PICKUP =>
        {
            Ok(AiOutcome::skip())
        }
        Err(error) => Err(error),
    }
}

fn force_speed_x_axis(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>, attribs: u8, area: u8) {
    slot.behavior.facing_left = false;
    let facing_left = if ctx.scroll_direction.code() & 2 != 0
        && (slot.name_table_page ^ ctx.player_name_table_page) & 1 != 0
    {
        (slot.name_table_page ^ ctx.name_table_control) & 1
    } else {
        u8::from(slot.x >= ctx.player_x)
    };
    slot.behavior.facing_left = facing_left != 0;
    if (facing_left != 0) == (slot.speed_x < 0) {
        return;
    }
    if attribs & 32 != 0 {
        return;
    }
    let table = assets::enemy_facing(area)[usize::from(slot.enemy_type & 15)];
    let mut c_in = 1u8;
    if table & 64 != 0 {
        let s = slot.speed_subpixel_x;
        slot.speed_subpixel_x = s.wrapping_neg();
        c_in = u8::from(s == 0);
    }
    let v = (slot.speed_x as u8).wrapping_neg().wrapping_sub(1 - c_in);
    slot.speed_x = v as i8;
}

/// `EnemyForceSpeedTowardsSamus`（`07:F6B9`）的语义实现。
pub fn force_speed(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    let t = usize::from(slot.enemy_type & 15);
    let attribs = assets::enemy_force_attribs(area)[t];
    if slot.status == 2 && attribs & 2 == 0 {
        return;
    }
    let d = slot.state_timer;
    if d.wrapping_sub(1) != 0 {
        slot.state_timer = d.wrapping_sub(1);
        return;
    }
    slot.state_timer = assets::enemy_force_speed_delay(area)[t];
    if attribs & 128 != 0 {
        force_speed_x_axis(slot, ctx, attribs, area);
    }
    slot.behavior.facing_up = false;
    let vertical_scroll = ctx.scroll_direction.code() < 2;
    let en_under =
        if vertical_scroll && (slot.name_table_page ^ ctx.player_name_table_page) & 1 != 0 {
            (slot.name_table_page ^ ctx.name_table_control) & 1 != 0
        } else {
            slot.y >= ctx.player_y
        };
    if en_under {
        slot.behavior.facing_up = true;
    }
    let face_up = slot.behavior.facing_up;
    if face_up != (slot.speed_y < 0) && attribs & 32 == 0 {
        let table = assets::enemy_facing(area)[t];
        let mut c_in = 1u8;
        if table & 64 != 0 {
            let s = slot.speed_subpixel_y();
            slot.set_speed_subpixel_y(s.wrapping_neg());
            c_in = u8::from(s == 0);
        }
        let v = (slot.speed_y as u8).wrapping_neg().wrapping_sub(1 - c_in);
        slot.speed_y = v as i8;
    }
}

/// `UpdateEnemy_EnData05DistanceToSamusThreshold`（`07:F75B`）。
pub fn distance_threshold(area: u8, slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    slot.behavior.activation_allowed = true;
    slot.behavior.target_in_range = true;
    let t = usize::from(slot.enemy_type & 15);
    let thr = assets::enemy_distance_threshold(area)[t];
    if thr == 0 {
        return;
    }
    if !slot.behavior.visible {
        slot.behavior.activation_allowed = false;
        slot.behavior.target_in_range = false;
        return;
    }
    let threshold = thr & 127;
    let (sam_pos, en_pos) = if slot.behavior.vertical_facing_axis {
        (ctx.player_y, slot.y)
    } else {
        (ctx.player_x, slot.x)
    };
    let sam = (((ctx.player_name_table_page & 1) << 7) | (sam_pos >> 1)) as u8;
    let en = (((slot.name_table_page & 1) << 7) | (en_pos >> 1)) as u8;
    let diff = en.wrapping_sub(sam);
    let abs = if (diff as i8) < 0 {
        diff.wrapping_neg()
    } else {
        diff
    };
    if (abs >> 3) >= threshold {
        if thr & 128 != 0 {
            slot.behavior.activation_allowed = false;
        } else {
            slot.behavior.target_in_range = false;
        }
    }
}

fn try_becoming_active(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
) -> Result<bool, EnemyRunError> {
    let new_delay = slot.delay.wrapping_sub(1);
    slot.delay = new_delay;
    if new_delay != 0 {
        return Ok(false);
    }
    if !slot.behavior.activation_allowed {
        slot.delay = slot.delay.wrapping_add(1);
        return Ok(false);
    }
    slot.status = 2;
    init_active_anim_index(area, slot, false);
    let t = usize::from(slot.enemy_type & 15);
    let base = usize::from(assets::enemy_movement_choice_offset(area)[t]);
    let choices = assets::enemy_movement_choices(area);
    let mask = choices[base];
    let pick = ((ctx.frame_count ^ ctx.rng.random_number_1) & mask) as usize;
    slot.movement_index = choices.get(base + 1 + pick).copied().unwrap_or(0);
    if assets::enemy_facing(area)[t] & 64 != 0 {
        let window = assets::en_accel_speed_window(area);
        let mi = usize::from(slot.movement_index);
        let at = |offset: usize| window.get(offset + mi).copied().unwrap_or(0);
        slot.set_speed_subpixel_y(0);
        slot.speed_subpixel_x = 0;
        slot.accel_y = at(0) as i8;
        slot.accel_x = at(20) as i8;
        slot.speed_y = at(40) as i8;
        slot.speed_x = at(60) as i8;
        let no_flip = assets::enemy_force_attribs(area)[t] & 32 != 0;
        let facing_table = assets::enemy_facing(area)[t];
        let flip = if !slot.behavior.vertical_facing_axis {
            slot.behavior.facing_left
        } else {
            slot.behavior.facing_up
        };
        if flip {
            // flipSpeedAndAccel：加速度无条件取负；只有 L968B bit5==0 时才继续
            // flipSpeed（速度/子像素取负，且子像素仅当 L977B raw bit6 置时翻转）。
            if !slot.behavior.vertical_facing_axis {
                slot.accel_x = slot.accel_x.wrapping_neg();
                if !no_flip {
                    if facing_table & 64 != 0 {
                        let s = slot.speed_subpixel_x;
                        slot.speed_subpixel_x = s.wrapping_neg();
                    }
                    let carry_in = u8::from(facing_table & 64 == 0 || slot.speed_subpixel_x == 0);
                    slot.speed_x = (slot.speed_x as u8)
                        .wrapping_neg()
                        .wrapping_sub(1 - carry_in) as i8;
                }
            } else {
                slot.accel_y = slot.accel_y.wrapping_neg();
                if !no_flip {
                    if facing_table & 64 != 0 {
                        let s = slot.speed_subpixel_y();
                        slot.set_speed_subpixel_y(s.wrapping_neg());
                    }
                    let carry_in = u8::from(facing_table & 64 == 0 || slot.speed_subpixel_y() == 0);
                    slot.speed_y = (slot.speed_y as u8)
                        .wrapping_neg()
                        .wrapping_sub(1 - carry_in) as i8;
                }
            }
        }
    }
    slot.behavior.rest_requested = false;
    Ok(true)
}

fn remove_if_in_lava(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) {
    if ctx.scroll_direction.code() < 2 {
        return;
    }
    if slot.y >= 236 {
        slot.status = 0;
    }
}

/// 执行单个槽的一个帧（七态分派 + 公共尾件），`pre_ai_status` 是分派前快照。
pub fn update_slot(
    pool: &mut EnemyPool,
    slot_id: usize,
    ctx: &EnemyFrameContext<'_>,
    pre_ai_status: u8,
    player: &mut Player,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    match pre_ai_status {
        0 => Ok(()),
        1 => {
            let mut pipe_activated = false;
            {
                let slot = &mut pool.enemies[slot_id];
                if !slot.behavior.half_rate_skip {
                    slot.jump_displacement = 0;
                    slot.set_speed_subpixel_y(0);
                    slot.movement_pattern = 0;
                    force_speed(area, slot, ctx);
                    distance_threshold(area, slot, ctx);
                    init_resting_anim_index(area, slot);
                    update_contact_response(area, slot);
                    if slot.delay != 0 {
                        pipe_activated = try_becoming_active(area, slot, ctx)?;
                    }
                }
            }
            if pipe_activated && pool.enemies[slot_id].enemy_type & 15 == 7 {
                pool.pending_sfx.push(SfxId::OutOfPipe);
            }
            react_to_player_projectile(pool, slot_id, ctx, player)?;
            let outcome = run_ai_for_slot(pool, slot_id, ctx, pre_ai_status, player)?;
            finish_ai_tail(pool, slot_id, ctx, player, pre_ai_status, outcome)
        }
        2 => {
            {
                let slot = &mut pool.enemies[slot_id];
                if !slot.behavior.half_rate_skip {
                    if slot.behavior.rest_requested {
                        let t = usize::from(slot.enemy_type);
                        slot.delay = assets::enemy_init_delay(area)[t];
                        slot.status = slot.status.wrapping_sub(1);
                    } else {
                        force_speed(area, slot, ctx);
                        distance_threshold(area, slot, ctx);
                        remove_if_in_lava(slot, ctx);
                    }
                }
            }
            react_to_player_projectile(pool, slot_id, ctx, player)?;
            let outcome = run_ai_for_slot(pool, slot_id, ctx, pre_ai_status, player)?;
            finish_ai_tail(pool, slot_id, ctx, player, pre_ai_status, outcome)
        }
        3 => {
            let outcome = run_ai_for_slot(pool, slot_id, ctx, pre_ai_status, player)?;
            finish_ai_tail(pool, slot_id, ctx, player, pre_ai_status, outcome)
        }
        4 => {
            react_to_player_projectile(pool, slot_id, ctx, player)?;
            if pool.enemies[slot_id].status == STATUS_EXPLODE {
                // asm `cmp #EnemyStatus_Explode` 的 A 随后被 UpdateEnemyAnim 用作 delay（3）。
                finish_tail(pool, slot_id, ctx, player, CommonTail::Full, 3, 0)
            } else {
                if ctx.frame_count & 7 == 0 {
                    let slot = &mut pool.enemies[slot_id];
                    let next = slot.state_timer.wrapping_sub(1);
                    slot.state_timer = next;
                    if next == 0 {
                        let prev = slot.prev_status;
                        slot.status = prev & 63;
                        let t = usize::from(slot.enemy_type & 15);
                        slot.state_timer = assets::enemy_force_speed_delay(area)[t];
                    }
                }
                finish_tail(pool, slot_id, ctx, player, CommonTail::NoMoveNoAnim, 0, 0)
            }
        }
        5 => {
            if pool.enemies[slot_id].is_hit & 36 != 0 {
                // `UpdateEnemy_Pickup 07:F483`：碰触时先 RemoveEnemy 再按 animFrame/type 结算；
                // 直接返回，不再走公共尾件（is_hit 留在已被移除的槽上）。
                let (frame, enemy_type) = {
                    let slot = &mut pool.enemies[slot_id];
                    slot.status = 0;
                    (slot.anim_frame, slot.enemy_type)
                };
                settle_pickup_reward(frame, enemy_type, player);
                // 旧 UpdateEnemy_Pickup：帧 128 播 MissilePickup，其他掉落播 EnergyPickup。
                pool.pending_sfx.push(if frame == 128 {
                    SfxId::MissilePickup
                } else {
                    SfxId::EnergyPickup
                });
                return Ok(());
            }
            if ctx.frame_count & 3 == 0 {
                let slot = &mut pool.enemies[slot_id];
                let next = slot.state_timer.wrapping_sub(1);
                slot.state_timer = next;
                if next == 0 {
                    slot.status = 0;
                }
            }
            // 无接触：闪烁/绘制后公共尾件清 is_hit（`UpdateEnemyCommon@clearIsHitFlags`）。
            no_move_no_anim(pool, slot_id, ctx, player, false)
        }
        6 => {
            let mut metroid_refreeze = false;
            {
                let slot = &mut pool.enemies[slot_id];
                let next = slot.special_attributes.wrapping_sub(1);
                slot.special_attributes = next;
                if next == 0 {
                    let prev = slot.prev_status;
                    slot.special_attributes = prev & 192;
                    slot.status = prev & 63;
                    metroid_refreeze = enemy_type_is_metroid(area, slot.enemy_type);
                }
            }
            if metroid_refreeze {
                let status_now = pool.enemies[slot_id].status;
                pool.enemies[slot_id].prev_status = status_now;
                pool.enemies[slot_id].status = STATUS_FROZEN;
            }
            finish_tail(pool, slot_id, ctx, player, CommonTail::NoMoveNoAnim, 0, 0)
        }
        _ => {
            pool.enemies[slot_id].status = 0;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::{EnemyBehavior, EnemySlot, RngState};
    use crate::room::RoomState;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn layout() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef {
                        tile: 0,
                        palette: 0
                    },
                    passable: true
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(layout: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 2,
            room: 0,
            player_x: 0,
            player_y: 0,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Right,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        }
    }

    #[test]
    fn bit6_parity_formula_preserves_other_bits() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.frame_count = 0;
        let mut pool = EnemyPool::new();
        pool.enemies[0].behavior = EnemyBehavior {
            vertical_facing_axis: true,
            target_in_range: true,
            activation_allowed: true,
            facing_up: true,
            visible: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[1].behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[5].behavior = EnemyBehavior {
            half_rate_skip: true,
            ..EnemyBehavior::default()
        };
        // 空槽 status=0 仍更新 bit6。
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(
            pool.enemies[0].behavior,
            EnemyBehavior {
                facing_left: true,
                visible: true,
                facing_up: true,
                activation_allowed: true,
                target_in_range: true,
                rest_requested: false,
                half_rate_skip: false,
                vertical_facing_axis: true,
            },
            "slot0 parity 0"
        );
        assert_eq!(
            pool.enemies[1].behavior,
            EnemyBehavior {
                half_rate_skip: true,
                vertical_facing_axis: true,
                ..EnemyBehavior::default()
            },
            "slot1 parity 1"
        );
        assert_eq!(
            pool.enemies[5].behavior,
            EnemyBehavior {
                half_rate_skip: true,
                ..EnemyBehavior::default()
            },
            "slot5 parity (5^0)&1=1"
        );
    }

    #[test]
    fn invisible_slot_double_returns_before_bit6_and_ai() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.scroll_direction = ScrollDirection::Right;
        c.scroll_x = 100;
        let mut pool = EnemyPool::new();
        pool.enemies[1].status = 1;
        pool.enemies[1].x = 50;
        pool.enemies[1].radius_x = 8;
        pool.enemies[1].behavior = EnemyBehavior::default();
        pool.enemies[1].enemy_type = 2;
        pool.enemies[1].delay = 5;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert!(!pool.enemies[1].behavior.half_rate_skip, "不可见跳过 bit6");
        assert_eq!(pool.enemies[1].delay, 5);
    }

    #[test]
    fn resting_bit6_blocks_preblock_but_rts_still_has_no_tail() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.frame_count = 1; // slot0 parity 1 => bit6 set
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 1;
        pool.enemies[0].enemy_type = 2; // Kraid type2 = Rts95Cb
        pool.enemies[0].behavior = EnemyBehavior {
            half_rate_skip: true,
            ..EnemyBehavior::default()
        }; // no visible latch
        pool.enemies[0].is_hit = 9;
        pool.enemies[0].weapon_action = 7;
        pool.enemies[0].delay = 9;
        pool.enemies[0].set_speed_subpixel_y(7);
        pool.enemies[0].reset_anim_index = 0;
        pool.enemies[0].anim_index = 0;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[0].delay, 9, "bit6 set skips Resting preblock");
        assert_eq!(pool.enemies[0].speed_subpixel_y(), 7);
        assert!(
            !pool.enemies[0].behavior.visible,
            "Rts does not enter Decide/DrawEnemy"
        );
        assert_eq!(pool.enemies[0].is_hit, 9, "Rts does not run common tail");
        assert_eq!(pool.enemies[0].weapon_action, 7);
    }

    #[test]
    fn active_norfair_remove_clears_status_without_common_tail() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 1;
        c.frame_count = 1; // slot0 parity 1 => bit6 set, skipping Active preblock
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 2;
        pool.enemies[0].enemy_type = 3; // Norfair type3 = RemoveEnemy
        pool.enemies[0].x = 100;
        pool.enemies[0].radius_x = 8;
        pool.enemies[0].behavior = EnemyBehavior {
            half_rate_skip: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].is_hit = 9;
        pool.enemies[0].weapon_action = 7;
        pool.enemies[0].reset_anim_index = 0;
        pool.enemies[0].anim_index = 0;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[0].status, 0, "RemoveEnemy clears status");
        assert_eq!(
            pool.enemies[0].is_hit, 9,
            "RemoveEnemy does not run common tail"
        );
        assert_eq!(pool.enemies[0].weapon_action, 7);
        assert!(
            !pool.enemies[0].behavior.visible,
            "RemoveEnemy does not set visible latch"
        );
    }

    #[test]
    fn no_move_no_anim_visibility_latch_and_empty_frame() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.scroll_x = 100;
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.x = 20;
        slot.y = 20;
        slot.radius_x = 4;
        slot.behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        }; // currently "visible", but offscreen must clear
        slot.is_hit = 3;
        let mut pool = EnemyPool::new();
        pool.enemies[0] = slot;
        let mut player = crate::player::Player::new_ready();
        super::no_move_no_anim(&mut pool, 0, &c, &mut player, false).unwrap();
        assert!(
            !pool.enemies[0].behavior.visible,
            "offscreen clears visibility"
        );
        assert_eq!(pool.enemies[0].is_hit, 0);
        pool.enemies[0].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].anim_frame = 247;
        pool.enemies[0].is_hit = 3;
        super::no_move_no_anim(&mut pool, 0, &c, &mut player, false).unwrap();
        assert!(
            pool.enemies[0].behavior.visible,
            "247 keeps visibility untouched"
        );
        assert_eq!(pool.enemies[0].is_hit, 0);
    }

    #[test]
    fn finish_tail_uses_active_and_resting_animation_delays() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let c = context(&layout, &mut rng);
        let active = assets::enemy_active_anim(0);
        let ty = (0..16u8)
            .find(|t| active[usize::from(*t) * 2] != 255)
            .expect("valid active anim");
        let mut pool = EnemyPool::new();
        pool.enemies[0].enemy_type = ty;
        pool.enemies[0].anim_index = 0;
        pool.enemies[0].anim_delay = 0;
        let mut player = crate::player::Player::new_ready();
        super::finish_tail(&mut pool, 0, &c, &mut player, CommonTail::NoMove, 7, 3).unwrap();
        assert_eq!(pool.enemies[0].anim_delay, 3, "NoMove uses resting delay");
        // Active Full tail: reset with a valid active frame and delay 0
        pool.enemies[0].anim_index = assets::enemy_active_anim(0)[usize::from(ty) * 2] as u8;
        pool.enemies[0].anim_delay = 0;
        pool.enemies[0].status = 2;
        super::finish_tail(&mut pool, 0, &c, &mut player, CommonTail::Full, 7, 3).unwrap();
        assert_eq!(pool.enemies[0].anim_delay, 7, "Full uses active delay");
    }

    #[test]
    fn status_at_least_7_clears_slot_without_ai() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        pool.enemies[3].status = 99;
        pool.enemies[3].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[3].enemy_type = 0;
        pool.update_frame(&mut c, &mut crate::player::Player::new_ready())
            .unwrap();
        assert_eq!(pool.enemies[3].status, 0);
    }

    #[test]
    fn force_speed_y_vertical_room_different_nametable_uses_hi_xor_control() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 0;
        c.scroll_direction = ScrollDirection::Up;
        c.name_table_control = 1;
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.enemy_type = 0;
        slot.name_table_page = 0;
        slot.state_timer = 1;
        slot.speed_y = 0;
        force_speed(0, &mut slot, &c);
        // vertical room, different nametable (player_name_table_page=0): (name_table_page ^ control)&1 = 1 -> under
        assert!(slot.behavior.facing_up);
        slot.behavior.facing_up = false;
        slot.state_timer = 1;
        slot.name_table_page = 1;
        force_speed(0, &mut slot, &c);
        assert!(!slot.behavior.facing_up);
    }

    #[test]
    fn try_becoming_active_negates_accel_even_when_l968b_bit5_blocks_speed_flip() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let windows = assets::en_accel_speed_window(0);
        let _ = windows;
        let mut chosen = None;
        'outer: for area in 0..5u8 {
            let attrs = assets::enemy_force_attribs(area);
            let facing = assets::enemy_facing(area);
            let choices = assets::enemy_movement_choices(area);
            let offsets = assets::enemy_movement_choice_offset(area);
            let window = assets::en_accel_speed_window(area);
            for enemy_type in 0..16u8 {
                let t = usize::from(enemy_type);
                if attrs[t] & 32 == 0 || facing[t] & 64 == 0 {
                    continue;
                }
                let base = usize::from(offsets[t]);
                let mask = choices[base];
                let mut mi = None;
                for pick in 0..=mask {
                    let idx = choices
                        .get(base + 1 + usize::from(pick))
                        .copied()
                        .unwrap_or(0);
                    let ax = window.get(20 + usize::from(idx)).copied().unwrap_or(0);
                    let sx = window.get(60 + usize::from(idx)).copied().unwrap_or(0);
                    if ax != 0 {
                        mi = Some((idx, ax, sx));
                        break;
                    }
                }
                if let Some((idx, ax, sx)) = mi {
                    chosen = Some((area, enemy_type, base, mask, idx, ax, sx));
                    break 'outer;
                }
            }
        }
        let (area, enemy_type, base, mask, _idx, ax, sx) =
            chosen.expect("attrs bit5 + facing bit6 + nonzero accel/speed combo");
        let layout_cell = layout;
        let mut rng = RngState::new();
        // pick a frame_count/random_number_1 pair that selects the found movement index? Use mask=0 if single.
        let mut c = context(&layout_cell, &mut rng);
        c.area = area;
        c.frame_count = 0;
        // Ensure the chosen index is selected by the choice table: re-check chosen mi.
        let choices = assets::enemy_movement_choices(area);
        let compile_ok = (0..=mask).any(|pick| {
            choices
                .get(base + 1 + usize::from(pick))
                .copied()
                .unwrap_or(0)
                == _idx
        });
        assert!(compile_ok);
        // Find random_number_1 whose pick yields _idx
        let pick_needed = (0..=mask)
            .find(|p| {
                choices
                    .get(base + 1 + usize::from(*p))
                    .copied()
                    .unwrap_or(0)
                    == _idx
            })
            .unwrap();
        rng.random_number_1 = pick_needed;
        let c2 = context(&layout_cell, &mut rng);
        let mut c = c2;
        c.area = area;
        c.frame_count = 0;
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.enemy_type = enemy_type;
        slot.behavior = EnemyBehavior {
            activation_allowed: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        slot.delay = 1;
        try_becoming_active(area, &mut slot, &c).unwrap();
        assert_eq!(slot.status, 2);
        assert_eq!(
            slot.accel_x,
            (ax as i8).wrapping_neg(),
            "accel flips regardless of L968B bit5"
        );
        assert_eq!(
            slot.speed_x, sx as i8,
            "speed stays when L968B bit5 blocks flip"
        );
    }

    #[test]
    fn force_speed_respects_bit_and_sets_facing() {
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.player_x = 10;
        let mut slot = EnemySlot::default();
        slot.status = 1;
        slot.enemy_type = 0;
        slot.x = 50;
        slot.state_timer = 1;
        slot.speed_x = 0;
        slot.behavior = EnemyBehavior {
            vertical_facing_axis: true,
            ..EnemyBehavior::default()
        }; // vertical? force_speed bit7 set means horizontal? table bit7 = axis; choose x axis via attribs?
           // Use type 0: attribs may not enable bit7 x-axis; just ensure y-axis facing bit2 is set.
        force_speed(2, &mut slot, &c);
        assert!(slot.behavior.facing_up, "y==player_y is under (carry set)");
        assert_eq!(slot.state_timer, assets::enemy_force_speed_delay(2)[0]);
    }

    #[test]
    fn distance_threshold_zero_does_not_clear() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut found = false;
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                if assets::enemy_distance_threshold(area)[usize::from(enemy_type)] != 0 {
                    continue;
                }
                found = true;
                let mut slot = EnemySlot::default();
                slot.enemy_type = enemy_type;
                slot.behavior = EnemyBehavior {
                    visible: true,
                    ..EnemyBehavior::default()
                };
                slot.x = 200;
                c.area = area;
                c.player_x = 0;
                distance_threshold(area, &mut slot, &c);
                assert!(
                    slot.behavior.activation_allowed && slot.behavior.target_in_range,
                    "threshold 0 leaves both range gates set"
                );
            }
        }
        assert!(found, "at least one enemy type has threshold 0");
    }

    #[test]
    fn distance_threshold_clears_low_bit_or_high_bit_by_threshold_bit7() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        let mut found = 0u8;
        let mut tested = 0usize;
        for area in 0..5u8 {
            for enemy_type in 0..16u8 {
                let thr = assets::enemy_distance_threshold(area)[usize::from(enemy_type)];
                if thr == 0 || (thr & 127) == 0 || (thr & 127) > 15 {
                    continue;
                }
                let bit = if thr & 128 != 0 { 8u8 } else { 16u8 };
                if found & bit != 0 {
                    continue;
                }
                found |= bit;
                tested += 1;
                let mut slot = EnemySlot::default();
                slot.enemy_type = enemy_type;
                slot.behavior = EnemyBehavior {
                    visible: true,
                    ..EnemyBehavior::default()
                };
                slot.x = 255;
                slot.name_table_page = 0;
                c.area = area;
                c.player_x = 0;
                c.player_name_table_page = 0;
                distance_threshold(area, &mut slot, &c);
                let gate = |behavior: EnemyBehavior| {
                    if thr & 128 != 0 {
                        behavior.activation_allowed
                    } else {
                        behavior.target_in_range
                    }
                };
                assert!(!gate(slot.behavior), "far enemy clears masked range gate");
                slot.behavior = EnemyBehavior {
                    visible: true,
                    ..EnemyBehavior::default()
                };
                slot.x = 0;
                distance_threshold(area, &mut slot, &c);
                assert!(gate(slot.behavior), "near enemy keeps masked range gate");
                if found == 12 {
                    break;
                }
            }
            if found == 12 {
                break;
            }
        }
        assert!(tested > 0, "expected at least one non-zero threshold type");
    }

    #[test]
    fn room_load_clear_is_integrated() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 0;
        let room = RoomState::load(0, 9, 12, 7, ScrollDirection::Right).unwrap();
        let mut pool = EnemyPool::new();
        pool.clear_for_room();
        pool.load_room_objects(&room, &mut c).unwrap();
        assert_eq!(pool.enemies[4].status, 1);
        assert_eq!(pool.enemies[5].status, 1);
        assert_eq!(pool.enemies[0].status, 0);
    }

    fn non_metroid_type(area: u8) -> u8 {
        let facing = assets::enemy_facing(area);
        (0..64u8)
            .find(|&t| facing[usize::from(t)] & 16 == 0 && !(area == 3 && (t == 2 || t == 4)))
            .expect("test area needs a non-metroid type")
    }

    fn task6_slot(pool: &mut EnemyPool, slot_id: usize, status: u8, enemy_type: u8, health: u8) {
        let slot = &mut pool.enemies[slot_id];
        slot.status = status;
        slot.enemy_type = enemy_type;
        slot.health = health;
        slot.anim_frame = FRAME_NONE;
        slot.reset_anim_index = 0;
        slot.anim_index = 0;
        slot.anim_delay = 0;
        slot.prev_status = 0;
        slot.special_attributes = 0;
        slot.is_hit = 0;
        slot.weapon_action = 0;
        slot.x = 44;
        slot.y = 33;
        slot.name_table_page = 0;
        slot.behavior = EnemyBehavior {
            visible: false,
            facing_left: true,
            ..EnemyBehavior::default()
        };
    }

    #[test]
    fn task6_ice_freezes_then_frozen_timer_restores_status() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 5);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = WEAPON_ACTION_ICE;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_FROZEN);
        assert_eq!(pool.enemies[0].prev_status, 2);
        assert_eq!(pool.enemies[0].state_timer, 64);
        assert_eq!(pool.enemies[0].health, 5);
        pool.enemies[0].is_hit = 0;
        pool.enemies[0].weapon_action = 0;
        let expected_delay = assets::enemy_force_speed_delay(2)[usize::from(ty & 15)];
        for step in 0..64u8 {
            c.frame_count = step.wrapping_mul(8);
            update_slot(&mut pool, 0, &c, STATUS_FROZEN, &mut player).unwrap();
        }
        assert_eq!(pool.enemies[0].status, 2);
        assert_eq!(pool.enemies[0].state_timer, expected_delay);
    }

    #[test]
    fn task6_metroid_rejects_non_missile_and_ice_clears_latch() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 3;
        let facing = assets::enemy_facing(3);
        let ty = (0..64u8)
            .find(|&t| facing[usize::from(t)] & 16 != 0)
            .expect("tourian metroid type");
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 5);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = 1;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, 2);
        assert_eq!(pool.enemies[0].health, 5);
        assert_eq!(pool.enemies[0].is_hit, 32);
        pool.enemies[0].weapon_action = WEAPON_ACTION_ICE;
        pool.metroid_latch[0] = 9;
        pool.metroid_on_samus = true;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_FROZEN);
        assert_eq!(pool.enemies[0].prev_status, 2);
        assert_eq!(pool.enemies[0].health, 5);
        assert_eq!(pool.metroid_latch[0], 0);
        assert!(!pool.metroid_on_samus);
    }

    #[test]
    fn task6_normal_beam_hurt_0a_restores_after_ten_ticks() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 3);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = 1;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_HURT);
        assert_eq!(pool.enemies[0].special_attributes, 10);
        assert_eq!(pool.enemies[0].prev_status, 2);
        assert_eq!(pool.enemies[0].health, 2);
        for _ in 0..10 {
            update_slot(&mut pool, 0, &c, STATUS_HURT, &mut player).unwrap();
        }
        assert_eq!(pool.enemies[0].status, 2);
        assert_eq!(pool.enemies[0].special_attributes, 0);
        assert_eq!(pool.enemies[0].health, 2);
    }

    #[test]
    fn task6_wave_and_miniboss_missile_damage_counts() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 5);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = WEAPON_ACTION_WAVE;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].health, 3, "wave beam hurts 2");
        assert_eq!(pool.enemies[0].special_attributes, 10);

        task6_slot(&mut pool, 0, 2, ty, 10);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = WEAPON_ACTION_MISSILE;
        pool.enemies[0].special_attributes = 64;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_HURT);
        assert_eq!(pool.enemies[0].health, 6, "miniboss missile hurts 4");
        assert_eq!(pool.enemies[0].special_attributes, 3);
        assert_eq!(pool.enemies[0].prev_status, 2 | 64);
    }

    #[test]
    fn task6_missile_explode_emits_enemy_killed_and_writes_explosion_slot() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 3);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = WEAPON_ACTION_MISSILE;
        pool.enemies[0].behavior.facing_left = true;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_EXPLODE);
        let facing = pool.enemies[0].behavior.facing();
        let expected =
            assets::enemy_death_anim(2)[(((ty & 31) as usize) << 1 | usize::from(facing)) & 31];
        assert_eq!(pool.enemies[0].anim_index, expected);
        assert_eq!(pool.enemies[0].reset_anim_index, expected);
        assert_eq!(pool.enemies[0].anim_delay, 0);
        assert_eq!(pool.enemies[0].chunky_explosion_timer(), 0);
        let explosion = pool.explosions[0];
        assert_eq!(explosion.status, 1);
        assert_eq!(explosion.delay, 10);
        assert_eq!(explosion.quantity, 0);
        assert_eq!(explosion.anim_index, assets::explosion_anim(2));
        assert_eq!(explosion.y, 33);
        assert_eq!(explosion.x, 44);
    }

    #[test]
    fn task6_regular_beam_skip_chunky_still_writes_anim_and_pickup() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.enemies[0].weapon_action = 1;
        pool.enemies[0].prev_status = 0;
        pool.pickup_energy_qty_max = 10;
        c.rng.random_number_1 = 17;
        explode_enemy(&mut pool, 0, &c, &mut player, 0).unwrap();
        // r&7=1 → 129 小能量；配额允许 → Pickup，type 被覆盖为 0。
        assert_eq!(pool.enemies[0].status, STATUS_PICKUP);
        assert_eq!(pool.enemies[0].enemy_type, 0);
        assert_eq!(pool.enemies[0].anim_frame, 129);
        assert_eq!(pool.enemies[0].state_timer, 96);
        assert_eq!(pool.pickup_energy_qty_cur, 1);
        let facing = pool.enemies[0].behavior.facing();
        let expected_death = assets::enemy_death_anim(2)[usize::from(facing) & 31];
        assert_eq!(pool.enemies[0].anim_index, expected_death);
        assert_eq!(pool.explosions[0].status, 1);
    }

    #[test]
    fn task6_complete_death_rng_and_quota_paths() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        // r < 16：非 Tourian 直接移除，不消耗配额。
        task6_slot(&mut pool, 0, 2, ty, 0);
        c.rng.random_number_1 = 5;
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, 0);
        // 导弹配额成功路径。
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.pickup_missile_qty_max = 5;
        pool.pickup_missile_qty_cur = 0;
        player.max_missiles = 10;
        c.rng.random_number_1 = 16;
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_PICKUP);
        assert_eq!(pool.enemies[0].anim_frame, 128);
        assert_eq!(pool.pickup_missile_qty_cur, 1);
        // 大能量需要 L968B bit0=1；bit0=0 失败且 cur 已递增。
        let rom_window = area_rom_window(2);
        let bad = (0..64u8)
            .find(|&t| {
                let facing = assets::enemy_facing(2);
                facing[usize::from(t)] & 16 == 0 && assets::rom_table_968b(rom_window, t) & 1 == 0
            })
            .expect("area needs a non-metroid type without l968b bit0");
        task6_slot(&mut pool, 0, 2, bad, 0);
        pool.pickup_energy_qty_max = 5;
        pool.pickup_energy_qty_cur = 0;
        c.rng.random_number_1 = 18; // r&7=2 → 137 大能量
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.pickup_energy_qty_cur, 1);
    }

    #[test]
    fn task6_miniboss_complete_death_adds_75_missiles_cap() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.enemies[0].prev_status = 64;
        player.missiles = 200;
        player.max_missiles = 200;
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(player.missiles, 255);
        assert_eq!(player.max_missiles, 255);
        assert_eq!(pool.enemies[0].status, 0);
    }

    #[test]
    fn task5_miniboss_complete_death_queues_boss_progress_and_delay_once() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.enemies[0].prev_status = 64;
        player.missiles = 0;
        player.max_missiles = 10;
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(player.missiles, 75);
        assert_eq!(player.max_missiles, 85);
        assert_eq!(pool.mini_boss_kill_delay, 2);
        // 同一帧/未消费前再次完成不重复 +75 或重复记录。
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.enemies[0].prev_status = 64;
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(player.missiles, 75);
        assert_eq!(player.max_missiles, 85);
        assert_eq!(
            pool.take_pending_boss_defeats(),
            vec![game_domain::StatueKind::Kraid]
        );
        // Ridley 区域写延迟 4，Tourian 不记录雕像击败。
        c.area = 4;
        let mut pool2 = EnemyPool::new();
        task6_slot(&mut pool2, 0, 4, ty, 0);
        pool2.enemies[0].prev_status = 64;
        complete_enemy_death(&mut pool2, 0, &c, &mut player).unwrap();
        assert_eq!(pool2.mini_boss_kill_delay, 4);
        assert_eq!(
            pool2.take_pending_boss_defeats(),
            vec![game_domain::StatueKind::Ridley]
        );
        c.area = 3;
        let mut pool3 = EnemyPool::new();
        task6_slot(&mut pool3, 0, 3, ty, 0);
        pool3.enemies[0].prev_status = 64;
        complete_enemy_death(&mut pool3, 0, &c, &mut player).unwrap();
        assert!(pool3.take_pending_boss_defeats().is_empty());
    }

    #[test]
    fn task6_tourian_pickup_retry_is_bounded_when_max_missiles_zero() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 3;
        let ty = non_metroid_type(3);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 0);
        player.max_missiles = 0;
        pool.pickup_missile_qty_max = 0;
        pool.pickup_missile_qty_cur = 0;
        c.rng.random_number_1 = 16; // 导弹 128
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.pickup_missile_qty_max, 1);
        assert_eq!(pool.pickup_missile_qty_cur, 0);
    }

    #[test]
    fn task6_tourian_pickup_retry_can_succeed_with_same_rng() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 3;
        let ty = non_metroid_type(3);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.pickup_energy_qty_max = 0;
        pool.pickup_energy_qty_cur = 0;
        pool.pickup_missile_qty_max = 0;
        pool.pickup_missile_qty_cur = 0;
        c.rng.random_number_1 = 17; // r&7=1 → 129 小能量
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_PICKUP);
        assert_eq!(pool.enemies[0].anim_frame, 129);
        assert_eq!(pool.pickup_energy_qty_max, 1);
        assert_eq!(pool.pickup_energy_qty_cur, 1);
        assert_eq!(pool.pickup_missile_qty_max, 1);
        assert_eq!(pool.pickup_missile_qty_cur, 0);
    }

    #[test]
    fn task6_tourian_miniboss_path_does_not_rewrite_pickup_fields() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 3;
        let ty = non_metroid_type(3);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, STATUS_EXPLODE, ty, 0);
        pool.enemies[0].prev_status = 64;
        pool.enemies[0].state_timer = 7;
        c.rng.random_number_1 = 17;
        complete_enemy_death(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_EXPLODE);
        assert_eq!(pool.enemies[0].enemy_type, ty);
        assert_eq!(pool.enemies[0].state_timer, 7);
        assert_eq!(pool.enemies[0].anim_frame, 129);
        assert_eq!(player.max_missiles, 75);
    }

    #[test]
    fn task6_frame_none_skips_draw_state_updates() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let c = context(&layout, &mut rng);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        let mut slot = EnemySlot::default();
        slot.status = 2;
        slot.anim_frame = FRAME_NONE;
        slot.behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        slot.radius_x = 5;
        slot.radius_y = 6;
        slot.is_hit = 32;
        slot.weapon_action = 2;
        pool.enemies[0] = slot;
        no_move_no_anim(&mut pool, 0, &c, &mut player, false).unwrap();
        assert_eq!(pool.enemies[0].radius_x, 5);
        assert_eq!(pool.enemies[0].radius_y, 6);
        assert!(pool.enemies[0].behavior.visible);
        assert_eq!(pool.enemies[0].is_hit, 0);
        assert_eq!(pool.enemies[0].weapon_action, 0);
    }

    #[test]
    fn task6_pickup_countdown_clears_is_hit_without_reward() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.missiles = 5;
        player.health.energy = 300;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].state_timer = 8;
        pool.enemies[0].is_hit = 8;
        for step in 0..8u8 {
            c.frame_count = step * 4;
            update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        }
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.enemies[0].is_hit, 0);
        assert_eq!(player.missiles, 5);
        assert_eq!(player.health.energy, 300);
    }

    #[test]
    fn task2_pickup_missile_rewards_clamp_to_current_max() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);

        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.missiles = 5;
        player.max_missiles = 6;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].anim_frame = 128;
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(player.missiles, 6);
        assert_eq!(player.max_missiles, 6);

        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.missiles = 40;
        player.max_missiles = 50;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].anim_frame = 128;
        pool.enemies[0].is_hit = 4;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.missiles, 42);

        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.missiles = 40;
        player.max_missiles = 50;
        task6_slot(&mut pool, 0, STATUS_PICKUP, 32, 0);
        pool.enemies[0].anim_frame = 128;
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.missiles, 50);
        assert_eq!(player.max_missiles, 50);
    }

    #[test]
    fn task2_pickup_energy_rewards_use_bcd_and_metroid_amount() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);

        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.health.energy = 300;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].anim_frame = 129;
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.health.energy, 350);

        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.health.energy = 100;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].anim_frame = 137;
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.health.energy, 300);

        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.health.energy = 100;
        task6_slot(&mut pool, 0, STATUS_PICKUP, 32, 0);
        pool.enemies[0].anim_frame = 137;
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.health.energy, 400);

        // 能量罐上限参与 AddHealth 夹取（2 罐满血 2999）。
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.set_energy_tank_count(2);
        player.health.energy = 2800;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].anim_frame = 137;
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.health.energy, 2999);
    }

    #[test]
    fn task2_pickup_reward_is_consumed_once_and_not_reapplied() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        player.health.energy = 300;
        task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
        pool.enemies[0].anim_frame = 129;
        pool.enemies[0].is_hit = 0;
        // 碰撞帧只置 is_hit；未接触时本帧不奖励（1 帧延迟）。
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.health.energy, 300);
        assert_eq!(pool.enemies[0].status, STATUS_PICKUP);
        // 下一帧 is_hit 置位后才结算。
        pool.enemies[0].is_hit = 32;
        update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
        assert_eq!(player.health.energy, 350);
        // 槽已移除，再跑一帧不再奖励。
        update_slot(&mut pool, 0, &c, 0, &mut player).unwrap();
        assert_eq!(player.health.energy, 350);
    }

    #[test]
    fn task6_frozen_react_to_explode_uses_full_tail_delay_three() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, STATUS_FROZEN, ty, 3);
        pool.enemies[0].prev_status = 2;
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = WEAPON_ACTION_MISSILE;
        update_slot(&mut pool, 0, &c, STATUS_FROZEN, &mut player).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_EXPLODE);
        assert_eq!(pool.enemies[0].anim_delay, 3);
    }

    #[test]
    fn task6_draw_enemy_chunky_25_completes_death() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let frames = assets::enemy_frames(2);
        let frame = (0..=255u8)
            .find(|&f| {
                let index = usize::from(f & 127) + if f & 128 != 0 { 128 } else { 0 };
                assets::enemy_frame_off(2, index)
                    .and_then(|(off, len)| {
                        (len > 0).then(|| frames.get(off as usize).copied().unwrap_or(0))
                    })
                    .map(|ctrl| ctrl & 15 == 1)
                    .unwrap_or(false)
            })
            .expect("area needs a place==1 enemy frame");
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 0);
        pool.enemies[0].anim_frame = frame;
        pool.pickup_energy_qty_max = 10;
        pool.pickup_energy_qty_cur = 0;
        c.rng.random_number_1 = 17;
        for expected in 1..=25u8 {
            no_move_no_anim(&mut pool, 0, &c, &mut player, false).unwrap();
            assert_eq!(pool.enemies[0].chunky_explosion_timer(), expected);
            if expected < 25 {
                assert_eq!(pool.enemies[0].status, 2);
            }
        }
        assert_eq!(pool.enemies[0].status, STATUS_PICKUP);
        assert_eq!(pool.enemies[0].anim_frame, 129);
        assert_eq!(pool.enemies[0].state_timer, 96);
    }

    #[test]
    fn task5_react_classifies_metal_boss_and_normal_hit_sfx() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        task6_slot(&mut pool, 0, 2, ty, 255);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = 1;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.take_pending_sfx(), vec![SfxId::Metal]);

        task6_slot(&mut pool, 0, 2, ty, 10);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = 1;
        pool.enemies[0].special_attributes = 64;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert!(pool.take_pending_sfx().contains(&SfxId::BossHitLead1));

        task6_slot(&mut pool, 0, 2, ty, 5);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = 1;
        pool.enemies[0].special_attributes = 0;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        let expected = match assets::rom_table_968b(area_rom_window(2), ty) & 12 {
            0 | 4 => SfxId::EnemyHit,
            8 => SfxId::BigEnemyHit,
            _ => SfxId::MetroidHit,
        };
        assert_eq!(pool.take_pending_sfx(), vec![expected]);

        // Missile/Screw 秒杀前仍先播受击音效（旧 `@notFreezingProjectile`）。
        for action in [WEAPON_ACTION_MISSILE, WEAPON_ACTION_SCREW_ATTACK] {
            task6_slot(&mut pool, 0, 2, ty, 1);
            pool.enemies[0].is_hit = 32;
            pool.enemies[0].weapon_action = action;
            pool.enemies[0].special_attributes = 0;
            react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
            assert!(pool.take_pending_sfx().contains(&expected));
        }

        // 非冻结 Metroid 被非导弹命中：先按表播受击音，再播 MetroidHit。
        let metroid_type = (0..64u8)
            .find(|&t| assets::enemy_facing(2).get(usize::from(t & 63)).copied().unwrap_or(0) & 16 != 0)
            .expect("area 2 needs a metroid type");
        let metroid_hurt = match assets::rom_table_968b(area_rom_window(2), metroid_type) & 12 {
            0 | 4 => SfxId::EnemyHit,
            8 => SfxId::BigEnemyHit,
            _ => SfxId::MetroidHit,
        };
        task6_slot(&mut pool, 0, 2, metroid_type, 5);
        pool.enemies[0].is_hit = 32;
        pool.enemies[0].weapon_action = 1;
        pool.enemies[0].special_attributes = 0;
        react_to_player_projectile(&mut pool, 0, &c, &mut player).unwrap();
        assert_eq!(pool.take_pending_sfx(), vec![metroid_hurt, SfxId::MetroidHit]);
    }

    #[test]
    fn task5_enemy_drop_pickup_sfx_matches_anim_frame() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 2;
        let ty = non_metroid_type(2);
        for (frame, expected) in [
            (128u8, SfxId::MissilePickup),
            (129u8, SfxId::EnergyPickup),
        ] {
            let mut pool = EnemyPool::new();
            let mut player = Player::new_ready();
            task6_slot(&mut pool, 0, STATUS_PICKUP, ty, 0);
            pool.enemies[0].anim_frame = frame;
            pool.enemies[0].is_hit = 32;
            update_slot(&mut pool, 0, &c, STATUS_PICKUP, &mut player).unwrap();
            assert_eq!(pool.take_pending_sfx(), vec![expected]);
        }
    }

    #[test]
    fn task5_enemy_type7_activation_queues_out_of_pipe() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let mut c = context(&layout, &mut rng);
        c.area = 0;
        let mut pool = EnemyPool::new();
        let mut player = Player::new_ready();
        pool.enemies[0].status = 1;
        pool.enemies[0].enemy_type = 7;
        pool.enemies[0].delay = 1;
        pool.enemies[0].behavior.activation_allowed = true;
        pool.enemies[0].behavior.target_in_range = true;
        update_slot(&mut pool, 0, &c, 1, &mut player).unwrap();
        assert_eq!(pool.take_pending_sfx(), vec![SfxId::OutOfPipe]);
    }
}
