//! 管道虫重生点槽（4 × 8 字节）的更新语义（`UpdateAllPipeBugHoles 07:FAF2`）。

use game_data::assets;

use super::geometry::{check_collision_of_slots, normalized_name_table_page};
use super::state::{EnemyBehavior, EnemyRunError, EnemySlot, PipeBugHoleSlot, PIPE_BUG_HOLE_SLOT_COUNT};
use super::{EnemyFrameContext, EnemyPool};
use crate::player::HALF_WIDTH;
use crate::room::RoomPipeBugHoleRecord;

const PIPE_BUG_HOLE_EMPTY: u8 = 255;

fn update_pipe_bug_hole(
    area: u8,
    hole: &PipeBugHoleSlot,
    target: &mut EnemySlot,
    ctx: &mut EnemyFrameContext<'_>,
    player_radius_y: u8,
) -> Result<(), EnemyRunError> {
    if hole.status == 255 {
        return Ok(());
    }
    if target.status != 0 && target.behavior.visible {
        return Ok(());
    }
    target.is_hit = 0;
    if target.enemy_type != 255 {
        target.enemy_type = 255;
        target.delay = 1;
        target.status = 0;
        return Ok(());
    }
    target.delay = target.delay.wrapping_sub(1);
    if target.delay != 0 {
        return Ok(());
    }

    // GetEnemyType：先写 specialAttribs，再做 bit6 小 Boss 存活门禁。
    let special = hole.status & 192;
    target.special_attributes = special;
    if special & 64 != 0 {
        if ctx.kraid_statue_status != 0 {
            return Ok(());
        }
        ctx.kraid_ridley_present = true;
    }
    let enemy_type = hole.status & 63;
    target.enemy_type = enemy_type;
    target.y = hole.y;
    target.x = hole.x;
    target.name_table_page = hole.name_table_page & 1;
    target.radius_x = 24;
    target.radius_y = 12;

    let proj_hi = normalized_name_table_page(target.name_table_page, ctx.name_table_control);
    let samus_hi = normalized_name_table_page(ctx.player_name_table_page, ctx.name_table_control);
    let collision = check_collision_of_slots(
        (target.y, target.x, proj_hi),
        (ctx.player_y, ctx.player_x, samus_hi),
        12u8.wrapping_add(player_radius_y),
        24u8.wrapping_add(HALF_WIDTH),
        ctx.scroll_direction.code(),
    );
    if !collision.no_overlap {
        return Ok(());
    }

    target.delay = 1;
    target.status = 1;
    let facing_bits = assets::enemy_facing(area)[usize::from(enemy_type)];
    target.behavior = EnemyBehavior {
        vertical_facing_axis: facing_bits & 128 != 0,
        facing_left: ctx.scroll_direction.code() & 1 != 0,
        ..EnemyBehavior::default()
    };
    target.delay = assets::enemy_init_delay(area)[usize::from(enemy_type)];
    target.state_timer = assets::enemy_force_speed_delay(area)[usize::from(enemy_type)];
    let mut health = assets::enemy_health(area)[usize::from(enemy_type)];
    if special & 128 != 0 {
        health = health.wrapping_shl(1);
    }
    target.health = health;
    Ok(())
}

/// `UpdateAllPipeBugHoles 07:FAF2`：只更新槽 3→1（槽 0 不更新的原版 quirk）。
pub fn update_pipe_bug_holes(
    pool: &mut EnemyPool,
    ctx: &mut EnemyFrameContext<'_>,
    player_radius_y: u8,
) -> Result<(), EnemyRunError> {
    for hole_id in (1..PIPE_BUG_HOLE_SLOT_COUNT).rev() {
        let hole = pool.pipe_bug_holes[hole_id];
        if hole.status == 255 {
            // asm 先查 status==FF 空槽再读 enemySlot。
            continue;
        }
        let offset = usize::from(hole.enemy_slot);
        let target_id = offset / 16;
        if offset % 16 != 0 || target_id >= pool.enemies.len() {
            return Err(EnemyRunError::RecordSlotOutOfRange(hole.enemy_slot));
        }
        update_pipe_bug_hole(ctx.area, &hole, &mut pool.enemies[target_id], ctx, player_radius_y)?;
    }
    Ok(())
}

/// 房间对象 type7 记录的 PipeBugHole 初始化（`LoadPipeBugHole 07:EC57`）。
pub fn spawn_pipe_bug_hole(pool: &mut EnemyPool, record: &RoomPipeBugHoleRecord, ctx: &EnemyFrameContext<'_>) {
    for slot in pool.pipe_bug_holes.iter_mut().rev() {
        if slot.status == PIPE_BUG_HOLE_EMPTY {
            slot.enemy_slot = record.enemy_slot;
            slot.status = record.enemy_type;
            slot.y = record.y;
            slot.x = record.x;
            slot.name_table_page = (ctx.name_table_control ^ ctx.scroll_direction.code()) & 1;
            return;
        }
    }
}

/// 新建空池：PipeBugHole 空槽状态为 255（`#FF` 空）。
pub const fn empty_pipe_bug_hole() -> PipeBugHoleSlot {
    PipeBugHoleSlot {
        status: PIPE_BUG_HOLE_EMPTY,
        enemy_slot: 0,
        y: 0,
        x: 0,
        name_table_page: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::RngState;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn grid() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef { tile: 0, palette: 0 },
                    passable: true,
                };
                64 * 64
            ],
            palette: 0,
        }
    }

    fn context<'a>(grid: &'a RoomLayout, rng: &'a mut RngState) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 0,
            room: 0,
            player_x: 200,
            player_y: 200,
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

    fn hole(status: u8, enemy_slot: u8) -> PipeBugHoleSlot {
        PipeBugHoleSlot {
            status,
            enemy_slot,
            y: 88,
            x: 100,
            name_table_page: 1,
        }
    }

    #[test]
    fn empty_hole_is_skipped_and_slot_zero_is_never_updated() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[1] = hole(255, 0);
        pool.enemies[0].enemy_type = 255;
        pool.enemies[0].delay = 0;
        let snapshot = pool.enemies[0];
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[0], snapshot);

        pool.pipe_bug_holes[0] = hole(5, 0);
        pool.enemies[0].enemy_type = 255;
        pool.enemies[0].delay = 1;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[0].delay, 1, "槽 0 永不更新");
    }

    #[test]
    fn occupied_visible_target_does_not_clear_hit() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[2] = hole(5, 16 * 2);
        pool.enemies[2].status = 2;
        pool.enemies[2].behavior = EnemyBehavior {
            visible: true,
            ..EnemyBehavior::default()
        };
        pool.enemies[2].is_hit = 7;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[2].is_hit, 7);
        assert_eq!(pool.enemies[2].status, 2);
    }

    #[test]
    fn empty_hole_with_invalid_enemy_slot_is_skipped() {
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[2].status = 255;
        pool.pipe_bug_holes[2].enemy_slot = 240;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
    }

    #[test]
    fn non_ff_target_type_is_cleared_then_spawn_after_delay() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[3] = hole(5, 0);
        pool.enemies[0].enemy_type = 3;
        pool.enemies[0].delay = 7;
        pool.enemies[0].is_hit = 9;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[0].enemy_type, 255);
        assert_eq!(pool.enemies[0].delay, 1);
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.enemies[0].is_hit, 0);

        pool.enemies[0].delay = 1;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        let target = pool.enemies[0];
        assert_eq!(target.status, 1);
        assert_eq!(target.enemy_type, 5);
        assert_eq!(target.y, 88);
        assert_eq!(target.x, 100);
        assert_eq!(target.name_table_page, 1);
        assert_eq!(target.radius_x, 24);
        assert_eq!(target.radius_y, 12);
        assert!(target.behavior.facing_left);
        assert!(!target.behavior.vertical_facing_axis);
        assert_eq!(target.delay, assets::enemy_init_delay(0)[5]);
        assert_eq!(target.state_timer, assets::enemy_force_speed_delay(0)[5]);
        assert_eq!(target.health, assets::enemy_health(0)[5]);
    }

    #[test]
    fn samus_overlap_aborts_spawn_after_copy() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        ctx.player_x = 100;
        ctx.player_y = 88;
        ctx.player_name_table_page = 1;
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[1] = hole(5, 0);
        pool.enemies[0].enemy_type = 255;
        pool.enemies[0].delay = 1;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[0].status, 0);
        assert_eq!(pool.enemies[0].enemy_type, 5);
        assert_eq!(pool.enemies[0].y, 88);
        assert_eq!(pool.enemies[0].x, 100);
        assert_eq!(pool.enemies[0].radius_x, 24);
    }

    #[test]
    fn tough_flag_doubles_health_and_sets_special() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[1] = hole(128 | 5, 0);
        pool.enemies[0].enemy_type = 255;
        pool.enemies[0].delay = 1;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        let target = pool.enemies[0];
        assert_eq!(target.special_attributes, 128);
        assert_eq!(target.health, assets::enemy_health(0)[5].wrapping_shl(1));
    }

    #[test]
    fn miniboss_gate_writes_special_before_skipping() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let mut ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.pipe_bug_holes[1] = hole(64 | 5, 0);
        pool.enemies[0].enemy_type = 255;
        pool.enemies[0].delay = 1;
        ctx.kraid_statue_status = 1;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[0].special_attributes, 64);
        assert_eq!(pool.enemies[0].enemy_type, 255, "Boss 存活时跳过该记录");
        assert_eq!(pool.enemies[0].status, 0);
        assert!(!ctx.kraid_ridley_present);

        ctx.kraid_statue_status = 0;
        ctx.player_x = 200;
        ctx.player_y = 200;
        pool.enemies[0].enemy_type = 255;
        pool.enemies[0].delay = 1;
        update_pipe_bug_holes(&mut pool, &mut ctx, crate::player::HALF_HEIGHT).unwrap();
        assert_eq!(pool.enemies[0].status, 1);
        assert!(ctx.kraid_ridley_present);
    }
}
