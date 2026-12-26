//! 敌人爆炸子槽（4 个 8 字节槽）的更新语义（`UpdateEnemyExplosion 07:FAB4`）。

use game_data::assets;

use super::animation::advance_explosion_animation;
use super::movement::apply_speed_to_position_parts;
use super::state::{EnemyExplosionSlot, EnemyRunError, EnemySlot, ENEMY_EXPLOSION_SLOT_COUNT};
use super::visibility::is_object_visible;
use super::{EnemyFrameContext, EnemyPool};

const EXPLOSION_MOVEMENT_TABLE: [u8; 8] = [0, 0, 12, 28, 16, 240, 240, 8];
/// `DrawEnemy` 写 `EnExplosion.data05` 的可见位（bit1）。
const VISIBILITY_BIT: u8 = 2;
/// `DrawEnemy` 先清 bit1、再按 IsObjectVisible 置位（`and #$FD`）。
const VISIBILITY_CLEAR_MASK: u8 = !VISIBILITY_BIT;
/// `_id_FrameNone`：空帧时 DrawEnemy 走 ClearObjectCntrl，不写可见位。
const FRAME_NONE: u8 = 247;

fn update_one(
    area: u8,
    slot: &mut EnemyExplosionSlot,
    ctx: &EnemyFrameContext<'_>,
    slot_id: u8,
) -> Result<(), EnemyRunError> {
    slot.delay = slot.delay.wrapping_sub(1);
    if slot.delay == 0 {
        slot.delay = 12;
        slot.quantity = slot.quantity.wrapping_sub(1);
        if slot.quantity == 0 || slot.quantity & 128 != 0 {
            slot.status = 0;
        }
    }
    if slot.delay == 9 {
        let index = usize::from(slot.quantity.wrapping_mul(2));
        let speed_y = EXPLOSION_MOVEMENT_TABLE.get(index).copied().unwrap_or(0);
        let speed_x = EXPLOSION_MOVEMENT_TABLE
            .get(index + 1)
            .copied()
            .unwrap_or(0);
        let temp = EnemySlot {
            y: slot.y,
            x: slot.x,
            name_table_page: slot.name_table_page,
            speed_y: speed_y as i8,
            speed_x: speed_x as i8,
            ..EnemySlot::default()
        };
        let (ok, new_y, new_x, new_name_table_page) =
            apply_speed_to_position_parts(&temp, speed_y as i8, speed_x as i8, ctx);
        // asm 在失败清 status 后仍落入 LoadEnemyPositionFromTemp：写回 Temp。
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
        if !ok {
            slot.status = 0;
        }
    }
    let _ = advance_explosion_animation(area, slot, 3, slot_id)?;
    if slot.anim_frame != FRAME_NONE {
        // 旧 `DrawEnemy 07:DD8B`：读取帧流字节 1/2 写入 radiusY/radiusX，
        // 再以该 radiusX 调 `IsObjectVisible 07:DFDF` 写 visible 位。
        let frame = slot.anim_frame;
        let frame_index = usize::from(frame & 127) + if frame & 128 != 0 { 128 } else { 0 };
        if let Some((offset, length)) = assets::enemy_frame_off(area, frame_index) {
            if length > 2 {
                let frames = assets::enemy_frames(area);
                let offset = offset as usize;
                if let (Some(&radius_y), Some(&radius_x)) =
                    (frames.get(offset + 1), frames.get(offset + 2))
                {
                    slot.radius_y = radius_y;
                    slot.radius_x = radius_x;
                }
            }
        }
        let visible = is_object_visible(
            slot.x,
            slot.y,
            slot.radius_x,
            slot.name_table_page,
            ctx.name_table_control,
            ctx.scroll_direction,
            ctx.scroll_x,
            ctx.scroll_y,
        );
        let visible_bit = if visible { VISIBILITY_BIT } else { 0 };
        slot.sprite_control = (slot.sprite_control & VISIBILITY_CLEAR_MASK) | visible_bit;
    }
    Ok(())
}

/// `UpdateAllEnemyExplosions 07:FA9D`：4 个子槽依次更新（status==0 跳过）。
pub fn update_enemy_explosions(
    pool: &mut EnemyPool,
    ctx: &EnemyFrameContext<'_>,
) -> Result<(), EnemyRunError> {
    for slot_id in 0..ENEMY_EXPLOSION_SLOT_COUNT {
        if pool.explosions[slot_id].status == 0 {
            // 旧 `UpdateAllEnemyExplosions` 跳过 status==0 槽，不绘制。
            pool.drawn_explosions[slot_id] = false;
            continue;
        }
        update_one(ctx.area, &mut pool.explosions[slot_id], ctx, slot_id as u8)?;
        // 旧 `UpdateEnemyExplosion 07:FAB4`：即便 `RemoveEnemy` 已把 status 清 0，
        // 末尾仍 `jmp AnimDrawEnemy`；animFrame 非 `FrameNone` 即写 OAM。
        pool.drawn_explosions[slot_id] =
            pool.explosions[slot_id].anim_frame != FRAME_NONE;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::RngState;
    use game_data::assets;
    use game_domain::{RoomCell, RoomLayout, ScrollDirection, TileRef};

    fn grid() -> RoomLayout {
        RoomLayout {
            columns: 64,
            rows: 64,
            cells: vec![
                RoomCell {
                    tile: TileRef {
                        tile: 0,
                        palette: 0
                    },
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
            player_x: 0,
            player_y: 0,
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
    fn delay_zero_reloads_and_decrements_quantity() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.explosions[0].status = 1;
        pool.explosions[0].delay = 1;
        pool.explosions[0].quantity = 2;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[0].delay, 12);
        assert_eq!(pool.explosions[0].quantity, 1);
        assert_eq!(pool.explosions[0].status, 1);
    }

    #[test]
    fn quantity_zero_removes_but_animation_still_advances() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.explosions[0].status = 1;
        pool.explosions[0].delay = 1;
        pool.explosions[0].quantity = 1;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[0].status, 0);
        assert_eq!(pool.explosions[0].delay, 12);
        assert_eq!(pool.explosions[0].anim_delay, 3);
        // 移除当拍旧 asm 仍 `jmp AnimDrawEnemy`，应标记为已绘制；下一拍槽被跳过。
        assert!(pool.drawn_explosions[0]);
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert!(!pool.drawn_explosions[0]);
    }

    #[test]
    fn delay_nine_applies_movement_by_quantity() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.explosions[0].status = 1;
        pool.explosions[0].delay = 10;
        pool.explosions[0].quantity = 1;
        pool.explosions[0].x = 100;
        pool.explosions[0].y = 50;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[0].delay, 9);
        assert_eq!(pool.explosions[0].x, 128);
        assert_eq!(pool.explosions[0].y, 62);
        assert_eq!(pool.explosions[0].status, 1);
    }

    #[test]
    fn apply_failure_still_writes_temp_after_removal() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        // 竖滚房（Up）：Y 成功写入 Temp，X 越界失败 → RemoveEnemy 后仍写回 Temp。
        let ctx = EnemyFrameContext {
            area: 0,
            room: 0,
            player_x: 0,
            player_y: 0,
            player_name_table_page: 0,
            frame_count: 0,
            scroll_direction: ScrollDirection::Up,
            scroll_x: 0,
            scroll_y: 0,
            name_table_control: 0,
            layout: &grid,
            rng: &mut rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
            active_layout_page: 0,
            other_layout: None,
        };
        let mut pool = EnemyPool::new();
        pool.explosions[0].status = 1;
        pool.explosions[0].delay = 10;
        pool.explosions[0].quantity = 1;
        pool.explosions[0].x = 250;
        pool.explosions[0].y = 10;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[0].status, 0);
        assert_eq!(pool.explosions[0].y, 22, "Y 轴已成功写入 Temp");
        assert_eq!(pool.explosions[0].x, 250, "失败 X 轴不写回");
    }

    #[test]
    fn status_zero_slots_are_ignored() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.explosions[3].status = 0;
        pool.explosions[3].delay = 1;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[3].delay, 1);
    }

    #[test]
    fn visible_bit_tracks_is_object_visible_and_preserves_other_bits() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut pool = EnemyPool::new();
        pool.explosions[0].status = 1;
        pool.explosions[0].delay = 10;
        pool.explosions[0].x = 100;
        pool.explosions[0].y = 50;
        pool.explosions[0].radius_x = 8;
        pool.explosions[0].sprite_control = 64;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[0].sprite_control, 66);
        pool.explosions[0].delay = 10;
        pool.explosions[0].x = 0;
        pool.explosions[0].sprite_control = 66;
        update_enemy_explosions(&mut pool, &ctx).unwrap();
        assert_eq!(pool.explosions[0].sprite_control, 64);
    }
}
