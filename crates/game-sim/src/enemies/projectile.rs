//! 敌弹池（EnProjectiles，6 槽）：`SpawnEnProjectile 07:F870` 与
//! `UpdateEnProjectile 07:F949` 的语义投影。

use game_data::assets;

use super::animation::advance_enemy_animation;
use super::movement::apply_speed_to_position_parts;
use super::state::{EnemyBehavior, EnemyRunError, EnemySlot};
use super::{EnemyFrameContext, EnemyPool, ENEMY_PROJECTILE_SLOT_COUNT};

const SPAWN_SPEED_X: [i8; 2] = [2, -2];

fn animation_delay_one(area: u8, slot: &mut EnemySlot, slot_id: u8) -> Result<(), EnemyRunError> {
    advance_enemy_animation(area, slot, 1, slot_id)?;
    Ok(())
}

/// `SpawnEnProjectile 07:F870`：找不到空槽或任一前置门失败返回 false。
pub fn spawn_en_projectile(
    pool: &mut EnemyPool,
    shooter_slot: u8,
    expected_status: u8,
    movement_id: u8,
    anim_table_index: u8,
    anim_index_pair: [u8; 2],
    ctx: &EnemyFrameContext<'_>,
) -> bool {
    let shooter_idx = usize::from(shooter_slot);
    if shooter_idx >= pool.enemies.len() {
        return false;
    }
    spawn_en_projectile_from_shooter(
        &mut pool.enemies[shooter_idx],
        &mut pool.enemy_projectiles,
        expected_status,
        movement_id,
        anim_table_index,
        anim_index_pair,
        ctx,
    )
}

/// 与 [`spawn_en_projectile`] 相同的 `SpawnEnProjectile` 语义，但把射手槽与敌弹池
/// 分开传入，供 AI 在已可变借用当前敌槽时调用。
#[allow(clippy::too_many_arguments)]
pub fn spawn_en_projectile_from_shooter(
    shooter: &mut EnemySlot,
    enemy_projectiles: &mut [EnemySlot; ENEMY_PROJECTILE_SLOT_COUNT],
    expected_status: u8,
    movement_id: u8,
    anim_table_index: u8,
    anim_index_pair: [u8; 2],
    ctx: &EnemyFrameContext<'_>,
) -> bool {
    if anim_table_index >= 4 {
        return false;
    }
    let shooter_state = *shooter;
    if !shooter_state.behavior.target_in_range
        || expected_status & shooter_state.status == 0
        || (expected_status & 128 != 0 && shooter_state.jump_displacement != 0)
    {
        return false;
    }
    let Some(projectile_idx) = enemy_projectiles.iter().position(|slot| slot.status == 0) else {
        return false;
    };

    let facing = u8::from(shooter_state.behavior.facing_left);
    let rising = assets::en_projectile_rising_anim(ctx.area);
    let Some(&anim) = rising.get(usize::from((anim_table_index * 2 + facing) & 15)) else {
        return false;
    };
    let offset_y = assets::en_projectile_pos_offset_y(ctx.area)[usize::from(anim_table_index)];
    let offset_x = assets::en_projectile_pos_offset_x(ctx.area)
        [usize::from((anim_table_index * 2 + facing) & 15)];

    let mut projectile = enemy_projectiles[projectile_idx];
    projectile.is_hit = 0;
    projectile.radius_y = 2;
    projectile.radius_x = 2;
    projectile.behavior.visible = true;
    projectile.anim_delay = 0;
    projectile.reset_anim_index = anim;
    projectile.anim_index = anim;
    projectile.status = 1;
    projectile.speed_x = SPAWN_SPEED_X[usize::from(facing)];
    projectile.speed_y = 0;
    if anim_table_index >= 2 {
        projectile.movement_pattern = (movement_id.wrapping_mul(2).wrapping_add(facing)) & 7;
        projectile.status = 2;
        projectile.delay = 0;
        projectile.anim_delay = 0;
        projectile.movement_index = 0;
    }

    // F8F8 是子程；返回后外层无条件执行 SetEnProjectilePosition：
    // 对射手坐标施加 offset；无论 ApplySpeedToPosition 成败都写回环绕后的结果。
    let (_, new_y, new_x, new_name_table_page) =
        apply_speed_to_position_parts(&shooter_state, offset_y as i8, offset_x as i8, ctx);
    projectile.y = new_y;
    projectile.x = new_x;
    projectile.name_table_page = new_name_table_page & 1;
    enemy_projectiles[projectile_idx] = projectile;

    if expected_status & 64 != 0 {
        shooter.anim_index = anim_index_pair[usize::from(facing)];
        shooter.anim_delay = 0;
    }
    true
}

fn enemy_become_pickup(slot: &mut EnemySlot) {
    slot.is_hit = 0;
    slot.status = 5;
}

fn enemy_become_pickup_if_hit(slot: &mut EnemySlot) {
    if slot.is_hit != 0 {
        enemy_become_pickup(slot);
    }
}

fn remove_enemy(slot: &mut EnemySlot) {
    slot.status = 0;
}

/// `EnemyBGCollideOrApplySpeed 07:FA1E` 的 applySpeed 部分：
/// 瓦检失败时原样返回 false 且不改位置；施速失败清 status=0，但仍写回 temp 坐标。
fn enemy_bg_collide_or_apply_speed(slot: &mut EnemySlot, ctx: &EnemyFrameContext<'_>) -> bool {
    let skip_tile = ctx.area == 1 && slot.status & 1 == 0;
    if !skip_tile {
        let solid = match ctx
            .layout
            .cell(u16::from(slot.x >> 3), u16::from(slot.y >> 3))
        {
            Some(cell) => cell.tile.tile < 160,
            None => true,
        };
        if solid {
            return false;
        }
    }
    let (ok, new_y, new_x, new_name_table_page) =
        apply_speed_to_position_parts(slot, slot.speed_y as i8, slot.speed_x as i8, ctx);
    // 即使施速失败而 RemoveEnemy，asm 仍会 LoadEnemyPositionFromTemp 写回 Temp
    // 中成功轴/已调整的坐标。
    slot.y = new_y;
    slot.x = new_x;
    slot.name_table_page = new_name_table_page & 1;
    if !ok {
        remove_enemy(slot);
        return false;
    }
    true
}

fn become_pickup_and_finish_animation(
    area: u8,
    slot: &mut EnemySlot,
    slot_id: u8,
) -> Result<(), EnemyRunError> {
    enemy_become_pickup(slot);
    animation_delay_one(area, slot, slot_id)
}

fn update_resting(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: u8,
) -> Result<(), EnemyRunError> {
    enemy_become_pickup_if_hit(slot);
    let applied = enemy_bg_collide_or_apply_speed(slot, ctx);
    if applied {
        return animation_delay_one(area, slot, slot_id);
    }
    if slot.status == 0 {
        return Ok(());
    }
    become_pickup_and_finish_animation(area, slot, slot_id)
}

fn sign_mag_y(byte: u8) -> i8 {
    let magnitude = ((byte >> 4) & 7) as i8;
    if byte & 128 != 0 {
        -magnitude
    } else {
        magnitude
    }
}

fn sign_mag_x(byte: u8) -> i8 {
    let magnitude = (byte & 7) as i8;
    if byte & 8 != 0 {
        -magnitude
    } else {
        magnitude
    }
}

fn string_byte(window: &[u8], offset: usize, index: u8) -> Option<u8> {
    window.get(offset.wrapping_add(usize::from(index))).copied()
}

fn update_active(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: u8,
) -> Result<(), EnemyRunError> {
    enemy_become_pickup_if_hit(slot);
    let ptrs = assets::en_projectile_movement_ptrs(area);
    let pattern = slot.movement_pattern;
    let base = assets::en_projectile_move_str_base(area);
    let window = assets::en_projectile_move_str(area);
    let ptr_index = usize::from(pattern & 254);
    let word = match (ptrs.get(ptr_index), ptrs.get(ptr_index + 1)) {
        (Some(lo), Some(name_table_page)) => u16::from_le_bytes([*lo, *name_table_page]),
        _ => u16::from(base),
    };
    let offset = word.wrapping_sub(base) as usize;
    let mut index = slot.movement_index;
    loop {
        let Some(opcode) = string_byte(window, offset, index) else {
            break;
        };
        if opcode == 255 {
            slot.movement_index = 0;
            slot.delay = 0;
            index = 0;
            continue;
        }
        if opcode == slot.delay {
            index = index.wrapping_add(2);
            slot.movement_index = index;
            slot.delay = 0;
            continue;
        }
        slot.delay = slot.delay.wrapping_add(1);
        let packed = string_byte(window, offset, index.wrapping_add(1)).unwrap_or(0);
        let dy = sign_mag_y(packed);
        let mut dx = sign_mag_x(packed);
        if pattern & 1 != 0 {
            dx = dx.wrapping_neg();
        }
        slot.speed_y = dy;
        slot.speed_x = dx;
        if pattern >> 1 == 0 && dy > 0 {
            slot.reset_anim_index = assets::en_projectile_falling_anim_byte(area, pattern);
        }
        let applied = enemy_bg_collide_or_apply_speed(slot, ctx);
        if applied {
            return animation_delay_one(area, slot, slot_id);
        }
        if slot.status == 0 {
            return Ok(());
        }
        let splatter = assets::en_projectile_splatter_anim_byte(area, u8::from(pattern >> 1 != 0));
        slot.anim_delay = 0;
        slot.reset_anim_index = splatter;
        slot.anim_index = splatter;
        slot.status = 4;
        slot.delay = 10;
        return animation_delay_one(area, slot, slot_id);
    }
    // 不应到达：ascii 表尾 0xFF 会被重启回 0。保守返回当前动画收尾。
    animation_delay_one(area, slot, slot_id)
}

fn update_frozen(area: u8, slot: &mut EnemySlot, slot_id: u8) -> Result<(), EnemyRunError> {
    if slot.anim_frame != 247 {
        slot.delay = slot.delay.wrapping_sub(1);
        if slot.delay != 0 {
            return animation_delay_one(area, slot, slot_id);
        }
    }
    remove_enemy(slot);
    animation_delay_one(area, slot, slot_id)
}

fn update_pickup(area: u8, slot: &mut EnemySlot, slot_id: u8) -> Result<(), EnemyRunError> {
    remove_enemy(slot);
    let killed = assets::en_projectile_killed_anim(area);
    slot.anim_delay = 0;
    slot.reset_anim_index = killed;
    slot.anim_index = killed;
    animation_delay_one(area, slot, slot_id)
}

fn update_enemy_projectile(
    area: u8,
    slot: &mut EnemySlot,
    ctx: &EnemyFrameContext<'_>,
    pi: usize,
) -> Result<(), EnemyRunError> {
    if !slot.behavior.visible {
        remove_enemy(slot);
    }
    let slot_id = (6 + pi) as u8;
    match slot.status {
        0 | 3 => Ok(()),
        1 => update_resting(area, slot, ctx, slot_id),
        2 => update_active(area, slot, ctx, slot_id),
        4 => update_frozen(area, slot, slot_id),
        5 => update_pickup(area, slot, slot_id),
        other => Err(EnemyRunError::InvalidType(other)),
    }
}

/// `UpdateAllEnProjectiles 07:F93B`：槽 5→0 处理 6 个敌弹槽。
pub fn update_enemy_projectiles(
    pool: &mut EnemyPool,
    ctx: &EnemyFrameContext<'_>,
) -> Result<(), EnemyRunError> {
    for pi in (0..ENEMY_PROJECTILE_SLOT_COUNT).rev() {
        update_enemy_projectile(ctx.area, &mut pool.enemy_projectiles[pi], ctx, pi)?;
    }
    Ok(())
}

/// 生成一个敌弹槽的清空默认值（供测试/显式重置使用）。
#[must_use]
pub fn clear_projectile_slot(slot: &mut EnemySlot) {
    *slot = EnemySlot::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::RngState;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn grid(passable: bool) -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef {
                        tile: if passable { 160 } else { 0 },
                        palette: 0,
                    },
                    passable,
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn ctx<'a>(grid: &'a RoomLayout, rng: &'a mut RngState, area: u8) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area,
            room: 0,
            player_x: 100,
            player_y: 100,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Right,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout: grid,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        }
    }

    #[test]
    fn spawn_enforces_gates_and_full_slot_pool() {
        let _ = assets::ensure_ready();
        let layout = grid(true);
        let mut rng = RngState::new();
        let context = ctx(&layout, &mut rng, 0);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 2;
        pool.enemies[0].behavior = EnemyBehavior {
            facing_left: true,
            ..EnemyBehavior::default()
        }; // fails bit4 gate
        assert!(!spawn_en_projectile(
            &mut pool,
            0,
            2,
            0,
            2,
            [1, 2],
            &context
        ));
        pool.enemies[0].behavior = EnemyBehavior {
            target_in_range: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        assert!(!spawn_en_projectile(
            &mut pool,
            0,
            128,
            0,
            2,
            [1, 2],
            &context
        ));
        assert!(!spawn_en_projectile(
            &mut pool,
            99,
            2,
            0,
            2,
            [1, 2],
            &context
        ));
        pool.enemies[0].jump_displacement = 1;
        assert!(!spawn_en_projectile(
            &mut pool,
            0,
            128,
            0,
            2,
            [1, 2],
            &context
        ));
        pool.enemies[0].jump_displacement = 0;
        for slot in &mut pool.enemy_projectiles {
            slot.status = 1;
        }
        assert!(!spawn_en_projectile(
            &mut pool,
            0,
            2,
            0,
            2,
            [1, 2],
            &context
        ));
    }

    #[test]
    fn spawn_resting_still_sets_position_but_does_not_activate() {
        let _ = assets::ensure_ready();
        let layout = grid(true);
        let mut rng = RngState::new();
        let context = ctx(&layout, &mut rng, 0);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 2;
        pool.enemies[0].behavior = EnemyBehavior {
            target_in_range: true,
            facing_left: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].y = 100;
        pool.enemies[0].x = 80;
        pool.enemies[0].name_table_page = 1;
        pool.enemies[0].movement_pattern = 7;
        pool.enemy_projectiles[0].anim_frame = 9;
        assert!(spawn_en_projectile(
            &mut pool,
            0,
            2,
            0,
            0,
            [11, 22],
            &context
        ));
        let p = pool.enemy_projectiles[0];
        assert_eq!(p.status, 1);
        assert_eq!(p.movement_pattern, 0);
        assert_eq!(p.speed_x, -2);
        assert_eq!(p.speed_y, 0);
        assert_eq!(p.radius_x, 2);
        assert_eq!(p.radius_y, 2);
        assert!(p.behavior.visible);
        assert_eq!(p.anim_frame, 9, "生成动画索引不清 anim_frame");
        // 即使 anim<2 也已执行 SetEnProjectilePosition。
        assert_ne!((p.y, p.x), (100, 80));
        assert_eq!(pool.enemies[0].anim_index, 0);
    }

    #[test]
    fn spawn_active_sets_movement_pattern_position_speed_and_shooter_anim() {
        let _ = assets::ensure_ready();
        let layout = grid(true);
        let mut rng = RngState::new();
        let context = ctx(&layout, &mut rng, 0);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 2;
        pool.enemies[0].behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].y = 100;
        pool.enemies[0].x = 80;
        pool.enemies[0].name_table_page = 1;
        pool.enemies[0].anim_delay = 5;
        assert!(spawn_en_projectile(
            &mut pool,
            0,
            66,
            1,
            2,
            [77, 88],
            &context
        ));
        let p = pool.enemy_projectiles[0];
        assert_eq!(p.status, 2);
        assert_eq!(p.movement_pattern, (1 * 2) & 7);
        assert_eq!(p.speed_x, 2);
        assert_eq!(p.delay, 0);
        assert_eq!(p.anim_delay, 0);
        assert_eq!(p.movement_index, 0);
        assert_eq!(pool.enemies[0].anim_index, 77);
        assert_eq!(
            pool.enemies[0].anim_delay, 0,
            "SetEnAnimIndex 清射手 animDelay"
        );
    }

    #[test]
    fn update_missing_flag_removes_and_blocked_moves_to_pickup() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let passable = grid(true);
        let blocked = grid(false);
        let mut pool = EnemyPool::new();
        pool.enemy_projectiles[0].status = 1;
        pool.enemy_projectiles[0].behavior = EnemyBehavior::default();
        let context = ctx(&passable, &mut rng, 0);
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[0].status, 0);

        pool.enemy_projectiles[0] = EnemySlot::default();
        pool.enemy_projectiles[0].status = 1;
        pool.enemy_projectiles[0].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemy_projectiles[0].x = 37;
        pool.enemy_projectiles[0].y = 65;
        pool.enemy_projectiles[0].speed_y = 3;
        pool.enemy_projectiles[0].speed_x = 2;
        let context = ctx(&blocked, &mut rng, 0);
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[0].status, 5);
        assert_eq!(pool.enemy_projectiles[0].is_hit, 0);
        assert_eq!(
            (pool.enemy_projectiles[0].y, pool.enemy_projectiles[0].x),
            (65, 37),
            "瓦撞时不得提交临时位置"
        );

        // 可通行瓦但 ApplySpeedToPosition 失败（横滚房 y 下穿边界）：Remove，不提交位置。
        pool.enemy_projectiles[0] = EnemySlot::default();
        pool.enemy_projectiles[0].status = 1;
        pool.enemy_projectiles[0].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemy_projectiles[0].y = 1;
        pool.enemy_projectiles[0].x = 50;
        pool.enemy_projectiles[0].speed_y = -3;
        let context = ctx(&passable, &mut rng, 0);
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[0].status, 0);
        assert_eq!(
            (pool.enemy_projectiles[0].y, pool.enemy_projectiles[0].x),
            (1, 50),
            "回绕失败时不得提交临时位置"
        );
    }

    #[test]
    fn active_movement_string_updates_delay_speed_and_restarts() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let layout = grid(true);
        let context = ctx(&layout, &mut rng, 4);
        let mut pool = EnemyPool::new();
        pool.enemy_projectiles[0].status = 2;
        pool.enemy_projectiles[0].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemy_projectiles[0].movement_pattern = 0;
        pool.enemy_projectiles[0].x = 100;
        pool.enemy_projectiles[0].y = 100;
        let window = assets::en_projectile_move_str(4);
        let ptrs = assets::en_projectile_movement_ptrs(4);
        let base = assets::en_projectile_move_str_base(4);
        let offset = usize::from(u16::from_le_bytes([ptrs[0], ptrs[1]]).wrapping_sub(base));
        let duration = window[offset];
        let packed = window[offset + 1];
        pool.enemy_projectiles[0].delay = 0;
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[0].delay, 1);
        assert_eq!(pool.enemy_projectiles[0].speed_y, sign_mag_y(packed));
        assert_eq!(pool.enemy_projectiles[0].speed_x, sign_mag_x(packed));
        assert_eq!(pool.enemy_projectiles[0].movement_index, 0);
        assert_eq!(
            (pool.enemy_projectiles[0].y, pool.enemy_projectiles[0].x),
            (
                100u8.wrapping_add(sign_mag_y(packed) as u8),
                100u8.wrapping_add(sign_mag_x(packed) as u8)
            ),
            "非零速度必须在同帧经 ApplySpeedToPosition 落到坐标"
        );

        // delay 到达 duration → index 前进到下一条指令，delay 归零后重读。
        pool.enemy_projectiles[0].delay = duration;
        update_enemy_projectiles(&mut pool, &context).unwrap();
        let next = window[offset + 2];
        assert_eq!(pool.enemy_projectiles[0].movement_index, 2);
        if next == 255 {
            assert_eq!(pool.enemy_projectiles[0].delay, 0);
        } else {
            assert_eq!(pool.enemy_projectiles[0].delay, 1);
        }

        // 0xFF 重启：从串内 0xFF 处回到 index 0 并同帧读取首指令。
        let ff = (0..=255usize).find(|&i| window.get(offset + i).copied() == Some(255));
        if let Some(ff_index) = ff {
            pool.enemy_projectiles[0].movement_index = ff_index as u8;
            pool.enemy_projectiles[0].delay = 0;
            update_enemy_projectiles(&mut pool, &context).unwrap();
            assert_eq!(pool.enemy_projectiles[0].movement_index, 0);
            assert_eq!(pool.enemy_projectiles[0].delay, 1);
            assert_eq!(pool.enemy_projectiles[0].speed_y, sign_mag_y(packed));
        }
    }

    #[test]
    fn active_splatter_uses_zero_or_one_direction_for_high_movement_pattern() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let solid = grid(false);
        let context = ctx(&solid, &mut rng, 4);
        for pattern in [4u8, 6u8] {
            let mut pool = EnemyPool::new();
            pool.enemy_projectiles[0].status = 2;
            pool.enemy_projectiles[0].behavior = EnemyBehavior {
                visible: true,
                ..EnemyBehavior::default()
            };
            pool.enemy_projectiles[0].movement_pattern = pattern;
            pool.enemy_projectiles[0].x = 100;
            pool.enemy_projectiles[0].y = 100;
            let window = assets::en_projectile_move_str(4);
            let ptrs = assets::en_projectile_movement_ptrs(4);
            let base = assets::en_projectile_move_str_base(4);
            let ptr_index = usize::from(pattern & 254);
            let offset = usize::from(
                u16::from_le_bytes([ptrs[ptr_index], ptrs[ptr_index + 1]]).wrapping_sub(base),
            );
            let i = (0..=254usize)
                .find(|&i| {
                    window.get(offset + i).is_some_and(|&op| op != 255)
                        && window.get(offset + i + 1).is_some()
                })
                .expect("movement string has pair");
            pool.enemy_projectiles[0].movement_index = i as u8;
            pool.enemy_projectiles[0].delay = 0;
            update_enemy_projectiles(&mut pool, &context).unwrap();
            assert_eq!(
                pool.enemy_projectiles[0].reset_anim_index,
                assets::en_projectile_splatter_anim_byte(4, 1),
                "movement_pattern={pattern} 的 splatter 只能索引 1"
            );
        }
    }

    #[test]
    fn bg_wrap_failure_writes_back_temp_and_removes() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let passable = grid(true);
        let context = EnemyFrameContext {
            area: 0,
            room: 0,
            player_x: 100,
            player_y: 100,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Up,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout: &passable,
            rng: &mut rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        };
        let mut pool = EnemyPool::new();
        pool.enemy_projectiles[0].status = 1;
        pool.enemy_projectiles[0].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemy_projectiles[0].y = 10;
        pool.enemy_projectiles[0].x = 254;
        pool.enemy_projectiles[0].name_table_page = 0;
        pool.enemy_projectiles[0].speed_y = 1;
        pool.enemy_projectiles[0].speed_x = 5;
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[0].status, 0);
        assert_eq!(pool.enemy_projectiles[0].y, 11, "成功 Y 轴写回 Temp");
        assert_eq!(pool.enemy_projectiles[0].x, 254, "失败 X 轴保留原值");
    }

    #[test]
    fn spawn_horizontal_y_failure_keeps_original_y() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let layout = grid(true);
        let context = ctx(&layout, &mut rng, 0);
        let mut pool = EnemyPool::new();
        pool.enemies[0].status = 2;
        pool.enemies[0].behavior = EnemyBehavior {
            target_in_range: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[0].y = 1;
        pool.enemies[0].x = 80;
        // 找 offset_y 为负的 anim_table_index。
        let offsets = assets::en_projectile_pos_offset_y(0);
        let anim = offsets
            .iter()
            .position(|&v| (v as i8) < 0)
            .expect("至少一个负 offset_y");
        assert!(spawn_en_projectile(
            &mut pool,
            0,
            2,
            0,
            anim as u8,
            [0, 0],
            &context
        ));
        assert_eq!(pool.enemy_projectiles[0].y, 1, "横滚房 Y 失败轴保留原 y");
    }

    #[test]
    fn active_parses_movement_string_and_frozen_times_out() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let layout = grid(true);
        let context = ctx(&layout, &mut rng, 4);
        let mut pool = EnemyPool::new();
        pool.enemy_projectiles[1].status = 4;
        pool.enemy_projectiles[1].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemy_projectiles[1].anim_frame = 1;
        pool.enemy_projectiles[1].delay = 1;
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[1].status, 0);
    }

    #[test]
    fn pickup_removes_and_sets_killed_anim() {
        let _ = assets::ensure_ready();
        let mut rng = RngState::new();
        let layout = grid(true);
        let context = ctx(&layout, &mut rng, 2);
        let mut pool = EnemyPool::new();
        pool.enemy_projectiles[0].status = 5;
        pool.enemy_projectiles[0].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        update_enemy_projectiles(&mut pool, &context).unwrap();
        assert_eq!(pool.enemy_projectiles[0].status, 0);
        assert_eq!(
            pool.enemy_projectiles[0].reset_anim_index,
            assets::en_projectile_killed_anim(2)
        );
    }
}
