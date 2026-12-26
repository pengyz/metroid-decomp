//! Mellow/Memu 特殊物品小敌（4 槽 + handler）的语义投影。

use game_data::assets;

use super::movement::apply_speed_to_position_parts;
use super::state::{
    EnemyRunError, EnemySlot, MellowHandlerSlot, MellowSlot, RngState, MELLOW_SLOT_COUNT,
};
use super::{EnemyFrameContext, EnemyPool};

const MELLOW_SPEED_TABLE: [u8; 5] = [2, 254, 1, 255, 2];

fn advance_handler_animation(
    area: u8,
    handler: &mut MellowHandlerSlot,
    frame_delay: u8,
) -> Result<bool, EnemyRunError> {
    if handler.anim_delay != 0 {
        let next = handler.anim_delay - 1;
        handler.anim_delay = next;
        if next != 0 {
            return Ok(false);
        }
    }
    handler.anim_delay = frame_delay;
    let table = assets::enemy_anim_table(area);
    for _ in 0..16 {
        let value = table
            .get(usize::from(handler.anim_index))
            .copied()
            .unwrap_or(255);
        if value == 255 {
            handler.anim_index = handler.reset_anim_index;
            continue;
        }
        handler.anim_frame = value;
        handler.anim_index = handler.anim_index.wrapping_add(1);
        return Ok(true);
    }
    Err(EnemyRunError::BrokenAnimation {
        slot: 15,
        index: handler.anim_index,
    })
}

fn explode_if_touched(slot: &mut MellowSlot) {
    if slot.is_hit & 4 != 0 {
        slot.status = 3;
    }
}

fn check_if_samus_in_range(slot: &mut MellowSlot, ctx: &EnemyFrameContext<'_>) {
    slot.attack_timer = 0;
    let diff = ctx.player_x.wrapping_sub(slot.x);
    let (direction, distance) = if diff & 128 != 0 {
        (1u8, diff.wrapping_neg())
    } else {
        (0u8, diff)
    };
    if distance >= 16 {
        return;
    }
    slot.attack_state = direction;
    slot.status = 2;
}

fn attack_samus(
    slot: &mut MellowSlot,
    handler: &mut MellowHandlerSlot,
    ctx: &EnemyFrameContext<'_>,
) {
    if slot.attack_state < 2 && slot.y >= ctx.player_y {
        slot.attack_state |= 2;
    }
    let speed_x = if slot.attack_state & 1 != 0 { 255 } else { 1 };
    let speed_y = if slot.attack_state & 2 != 0 { 253 } else { 4 };
    slot.attack_timer = slot.attack_timer.wrapping_add(1);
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
    if ok {
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
        handler.name_table_page = new_name_table_page & 1;
    } else {
        slot.attack_state |= 2;
    }
    if slot.attack_timer >= 80 {
        slot.status = 1;
    }
}

fn flap_around(
    slot: &mut MellowSlot,
    handler: &mut MellowHandlerSlot,
    slot_id: u8,
    random: &mut u8,
    ctx: &EnemyFrameContext<'_>,
) {
    let sum = random.wrapping_add(slot_id);
    *random = sum >> 1;
    let index = usize::from(sum & 3);
    let mut speed_y = MELLOW_SPEED_TABLE[index] as i8;
    let speed_x = MELLOW_SPEED_TABLE[index + 1] as i8;
    let screen_y = slot.y.wrapping_sub(ctx.scroll_y);
    if screen_y < 32 {
        speed_y = 2;
    } else if screen_y >= 128 {
        speed_y = -2;
    }
    let temp = EnemySlot {
        y: slot.y,
        x: slot.x,
        name_table_page: slot.name_table_page,
        speed_y,
        speed_x,
        ..EnemySlot::default()
    };
    let (_, new_y, new_x, new_name_table_page) =
        apply_speed_to_position_parts(&temp, speed_y, speed_x, ctx);
    slot.y = new_y;
    slot.x = new_x;
    slot.name_table_page = new_name_table_page & 1;
    handler.name_table_page = new_name_table_page & 1;
}

fn update_mellow(
    area: u8,
    slot: &mut MellowSlot,
    handler: &mut MellowHandlerSlot,
    slot_id: u8,
    random: &mut u8,
    ctx: &EnemyFrameContext<'_>,
) -> Result<bool, EnemyRunError> {
    match slot.status {
        0 => {}
        1 => {
            explode_if_touched(slot);
            check_if_samus_in_range(slot, ctx);
            flap_around(slot, handler, slot_id, random, ctx);
        }
        2 => {
            explode_if_touched(slot);
            attack_samus(slot, handler, ctx);
        }
        3 => {
            slot.status = 0;
            let _ = area;
            return Ok(true);
        }
        other => return Err(EnemyRunError::InvalidType(other)),
    }
    let _ = area;
    Ok(false)
}

/// 特项 handler 3 `SpawnMellows 07:EE63`：按原版进位链在 4 个 Mellow 槽中生成，
/// 并把 handler 动画索引/状态置为 `AreaMellowAnimIndex` / 1。
///
/// 槽遍历顺序 X=24,16,8,0（槽 3→0）：`MellowRandomNumber = RandomNumber1 +
/// FrameCount`（入口进位 0）；槽 3 的 ADC 进位 = 该和的进位，槽 2/1/0 的进位 = 1
/// （`sbc #8` 无借位）。每槽 `y=(X+random+carry)&0x7F`，`x=(y+RandomNumber2+进位)`，
/// 末尾 `rol MellowRandomNumber`（进位 = x 加法的进位）。已占用槽（status!=0）
/// 不写字段也不消耗随机数；`name_table_page` 即 `GetNameTableAtScrollDir` 的
/// `(PPUCTRL_ZP ^ ScrollDir) & 1`。
pub fn spawn_mellows(
    pool: &mut EnemyPool,
    area: u8,
    frame_count: u8,
    rng: &RngState,
    name_table_page: u8,
) {
    let first = u16::from(rng.random_number_1) + u16::from(frame_count);
    let mut random = first as u8;
    let mut carry_in = u8::from(first > u16::from(u8::MAX));
    for slot_id in (0..MELLOW_SLOT_COUNT).rev() {
        let offset = (slot_id as u8) * 8;
        if pool.mellows[slot_id].status == 0 {
            let y_total = u16::from(offset) + u16::from(random) + u16::from(carry_in);
            let carry = u8::from(y_total > u16::from(u8::MAX));
            let y = (y_total as u8) & 127;
            let x_total = u16::from(y) + u16::from(rng.random_number_2) + u16::from(carry);
            let carry_x = u8::from(x_total > u16::from(u8::MAX));
            let slot = &mut pool.mellows[slot_id];
            slot.y = y;
            slot.x = x_total as u8;
            slot.name_table_page = name_table_page & 1;
            slot.status = 1;
            random = (random << 1) | carry_x;
        }
        // 循环 `txa; sec; sbc #8; tax; bpl`：下一槽 ADC 进位恒为 1（无借位）。
        carry_in = 1;
    }
    let anim_index = assets::mellow_anim_index(area);
    pool.mellow_handler.reset_anim_index = anim_index;
    pool.mellow_handler.anim_index = anim_index;
    pool.mellow_handler.status = 1;
}

/// `UpdateAllMellows 07:FC65`：handler 决定本帧是否处理 4 个 Mellow 槽。
pub fn update_mellows(
    pool: &mut EnemyPool,
    ctx: &EnemyFrameContext<'_>,
) -> Result<(), EnemyRunError> {
    if pool.mellow_handler.status == 0 {
        return Ok(());
    }
    let area_anim_index = assets::mellow_anim_index(ctx.area);
    if pool.mellow_handler.reset_anim_index != area_anim_index {
        pool.mellow_handler.status = 0;
        return Ok(());
    }
    let _ = advance_handler_animation(ctx.area, &mut pool.mellow_handler, 3)?;
    let mut random = ctx.rng.random_number_1;
    for slot_id in (0..MELLOW_SLOT_COUNT).rev() {
        let (mellows, handler) = (&mut pool.mellows, &mut pool.mellow_handler);
        let exploded = update_mellow(
            ctx.area,
            &mut mellows[slot_id],
            handler,
            slot_id as u8,
            &mut random,
            ctx,
        )?;
        if exploded {
            pool.pending_sfx.push(game_domain::sound::SfxId::EnemyHit);
        }
        mellows[slot_id].is_hit &= 248;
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

    fn context<'a>(
        grid: &'a RoomLayout,
        rng: &'a mut RngState,
        player_x: u8,
        player_y: u8,
    ) -> EnemyFrameContext<'a> {
        EnemyFrameContext {
            area: 0,
            room: 0,
            player_x,
            player_y,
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

    fn active_pool(area: u8) -> EnemyPool {
        let mut pool = EnemyPool::new();
        pool.mellow_handler.status = 1;
        pool.mellow_handler.reset_anim_index = assets::mellow_anim_index(area);
        pool.mellows[0].status = 1;
        pool.mellows[0].x = 100;
        pool.mellows[0].y = 60;
        pool
    }

    #[test]
    fn handler_status_zero_skips_and_mismatch_removes() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng, 100, 100);
        let mut pool = EnemyPool::new();
        pool.mellows[0].status = 1;
        pool.mellows[0].x = 100;
        pool.mellows[0].y = 60;
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].status, 1, "无 handler 时不处理");

        pool.mellow_handler.status = 1;
        pool.mellow_handler.reset_anim_index = 42;
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellow_handler.status, 0);
        assert_eq!(pool.mellows[0].status, 1);
    }

    #[test]
    fn resting_mellow_starts_attack_near_samus_with_direction_and_timer_zero() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng, 110, 100);
        let mut pool = active_pool(0);
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].status, 2);
        assert_eq!(pool.mellows[0].attack_state, 0);
        assert_eq!(pool.mellows[0].attack_timer, 0);
        // isHit 高 5 位每帧清除
        assert_eq!(pool.mellows[0].is_hit & 248, 0);
    }

    #[test]
    fn attack_samus_moves_until_timer_80_and_bounces_into_floor() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng, 100, 50);
        let mut pool = active_pool(0);
        pool.mellows[0].status = 2;
        pool.mellows[0].attack_state = 0;
        pool.mellows[0].attack_timer = 79;
        // attack_state=0, y>=Samus.y(50) -> |=2 => up (-3), x right +1
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].status, 1);
        assert_eq!(pool.mellows[0].attack_state & 2, 2);
        assert_eq!(pool.mellows[0].y, 57);
        assert_eq!(pool.mellows[0].x, 101);

        // 触击标记把 Resting 状态转为 Explode 下一帧（先置 3，远处不会
        // 被 CheckIfSamusInRange 覆盖为 Active），Explode 再清槽
        pool.mellows[0].status = 1;
        pool.mellows[0].is_hit = 4;
        pool.mellows[0].x = 0;
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].status, 3);
        pool.mellows[0].is_hit = 0;
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].status, 0);
    }

    #[test]
    fn task5_mellow_explode_queues_enemy_hit_sfx() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng, 200, 100);
        let mut pool = active_pool(0);
        pool.mellows[0].status = 3;
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].status, 0);
        assert!(pool.take_pending_sfx().contains(&game_domain::sound::SfxId::EnemyHit));
    }

    #[test]
    fn flap_around_uses_rng_table_and_top_boundary_forces_down() {
        let _ = assets::ensure_ready();
        let grid = grid();
        let mut rng = RngState::new();
        rng.random_number_1 = 0;
        let ctx = context(&grid, &mut rng, 200, 100);
        let mut pool = active_pool(0);
        pool.mellows[0].x = 100;
        pool.mellows[0].y = 10; // screen y < 32 -> force +2
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].y, 12);
        assert_eq!(pool.mellows[0].x, 98);

        pool.mellows[0].y = 200;
        pool.mellows[0].x = 100;
        let ctx = context(&grid, &mut rng, 200, 100);
        update_mellows(&mut pool, &ctx).unwrap();
        assert_eq!(pool.mellows[0].y, 198, "屏幕 y>=128 时强制 -2");
        assert_eq!(pool.mellows[0].x, 98);
    }

    #[test]
    fn spawn_mellows_follows_nes_carry_chain_and_sets_handler() {
        let _ = assets::ensure_ready();
        let mut pool = EnemyPool::new();
        let rng = RngState {
            random_number_1: 200,
            random_number_2: 100,
        };
        spawn_mellows(&mut pool, 0, 100, &rng, 1);
        // R1+FC=300 → MellowRandomNumber=44、槽3进位=1；槽2/1/0 进位=1。
        assert_eq!((pool.mellows[3].y, pool.mellows[3].x), (69, 169));
        assert_eq!((pool.mellows[2].y, pool.mellows[2].x), (105, 205));
        assert_eq!((pool.mellows[1].y, pool.mellows[1].x), (57, 157));
        assert_eq!((pool.mellows[0].y, pool.mellows[0].x), (97, 197));
        for slot in &pool.mellows {
            assert_eq!(slot.status, 1);
            assert_eq!(slot.name_table_page, 1);
        }
        assert_eq!(pool.mellow_handler.status, 1);
        assert_eq!(
            pool.mellow_handler.reset_anim_index,
            assets::mellow_anim_index(0)
        );
        assert_eq!(pool.mellow_handler.anim_index, assets::mellow_anim_index(0));
    }

    #[test]
    fn spawn_mellows_skips_occupied_slot_without_consuming_random() {
        let _ = assets::ensure_ready();
        let mut pool = EnemyPool::new();
        pool.mellows[2].status = 5;
        pool.mellows[2].x = 77;
        let rng = RngState {
            random_number_1: 200,
            random_number_2: 100,
        };
        spawn_mellows(&mut pool, 0, 100, &rng, 0);
        assert_eq!((pool.mellows[3].y, pool.mellows[3].x), (69, 169));
        assert_eq!(pool.mellows[2].status, 5, "已占用槽不写");
        assert_eq!(pool.mellows[2].x, 77);
        assert_eq!((pool.mellows[1].y, pool.mellows[1].x), (97, 197));
        assert_eq!((pool.mellows[0].y, pool.mellows[0].x), (49, 149));
    }
}
