//! Skree 爆体弹池（4 槽 × 4 字节）与更新内碰撞。

use game_domain::DamageSource;

use super::ai::AiOutcome;
use super::framework::{apply_speed_to_position_parts, AiCall};
use super::geometry::{check_collision_of_slots, normalized_name_table_page};
use super::state::{EnemyRunError, EnemySlot, SkreeProjectileSlot, SKREE_PROJECTILE_SLOT_COUNT};
use super::EnemyFrameContext;
use crate::player::{Player, PlayerEvent};

const SKREE_SPEED_TABLE: [u8; 8] = [0, 251, 251, 254, 251, 2, 0, 5];

/// `SkreeBlowUp`：4 个 Skree 弹槽统一写入（dieDelay=10，位置同母体）。
pub fn spawn_skree_burst(
    projectiles: &mut [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    x: u8,
    y: u8,
    name_table_page: u8,
) {
    for slot in projectiles {
        slot.die_delay = 10;
        slot.y = y;
        slot.x = x;
        slot.name_table_page = name_table_page & 1;
    }
}

/// `UpdateAllSkreeProjectiles 07:FBDD`（槽 3→0）。
///
/// 命中返回的 `PlayerEvent` 由调用方转成 `GameEvent`。
pub fn update_skree_projectiles(
    projectiles: &mut [SkreeProjectileSlot; SKREE_PROJECTILE_SLOT_COUNT],
    drawn: &mut [bool; SKREE_PROJECTILE_SLOT_COUNT],
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
) -> Vec<PlayerEvent> {
    let mut out = Vec::new();
    for slot_id in (0..SKREE_PROJECTILE_SLOT_COUNT).rev() {
        let slot = &mut projectiles[slot_id];
        if slot.die_delay == 0 {
            drawn[slot_id] = false;
            continue;
        }
        slot.die_delay = slot.die_delay.wrapping_sub(1);
        let dy = SKREE_SPEED_TABLE[slot_id * 2] as i8;
        let dx = SKREE_SPEED_TABLE[slot_id * 2 + 1] as i8;
        let temp = EnemySlot {
            y: slot.y,
            x: slot.x,
            name_table_page: slot.name_table_page,
            ..EnemySlot::default()
        };
        let (ok, new_y, new_x, new_name_table_page) = apply_speed_to_position_parts(&temp, dy, dx, ctx);
        if !ok {
            slot.die_delay = 0;
            drawn[slot_id] = false;
            continue;
        }
        slot.y = new_y;
        slot.x = new_x;
        slot.name_table_page = new_name_table_page & 1;
        // 旧 `UpdateSkreeProjectile 07:FBEC`：ApplySpeed 成功后无条件
        // `animFrame=0x5A; jsr ObjDrawFrame`（dieDelay 由 1 减到 0 的当拍仍画）。
        drawn[slot_id] = true;

        if player.invulnerable_frames != 0 || player.screw_attack_active() {
            continue;
        }
        let proj_hi = normalized_name_table_page(slot.name_table_page, ctx.name_table_control);
        let samus_hi = normalized_name_table_page(ctx.player_name_table_page, ctx.name_table_control);
        let collision = check_collision_of_slots(
            (slot.y, slot.x, proj_hi),
            (ctx.player_y, ctx.player_x, samus_hi),
            4u8.wrapping_add(player.collision_half_height()),
            4u8.wrapping_add(crate::player::HALF_WIDTH),
            ctx.scroll_direction.code(),
        );
        if collision.no_overlap {
            continue;
        }
        let events = player.apply_damage(
            80,
            DamageSource::SkreeProjectile {
                same_column: collision.dist_x == 0,
                from_left: collision.dist_hi & 1 != 0,
            },
        );
        out.extend(events);
    }
    out
}

/// Skree 本体 AI：按移动指令倒计时爆裂并生成 4 枚弹体。
pub(super) fn ai_skree(call: &mut AiCall<'_, '_>) -> Result<AiOutcome, EnemyRunError> {
    let slot = &mut call.enemies[call.slot_id];
    match call.pre_ai_status {
        1 => return Ok(AiOutcome::no_move(8)),
        3 => return Ok(AiOutcome::no_move_no_anim()),
        _ => {}
    }
    let instruction = slot.movement_instruction();
    if instruction >= 17 {
        let next = slot.jump_displacement.wrapping_sub(1);
        slot.jump_displacement = next;
        if next == 0 {
            slot.status = 0;
            let y = slot.y;
            let x = slot.x;
            let name_table_page = slot.name_table_page;
            spawn_skree_burst(call.skree_projectiles, x, y, name_table_page);
        }
    } else if instruction >= 15 {
        slot.jump_displacement = 58;
    }
    Ok(AiOutcome::full(2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::RngState;
    use game_domain::PlayerAction;
    use game_domain::{AbilitySet, Facing, Position, RoomCell, RoomLayout, ScrollDirection, TileRef};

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
    fn burst_sets_four_slots_and_update_ticks_delay_and_speed() {
        let mut projectiles = [SkreeProjectileSlot::default(); 4];
        spawn_skree_burst(&mut projectiles, 50, 60, 1);
        assert!(projectiles
            .iter()
            .all(|s| s.die_delay == 10 && s.x == 50 && s.y == 60 && s.name_table_page == 1));

        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut player = Player::new_ready();
        player.position = Position { x: 0, y: 0 };
        let mut drawn = [false; SKREE_PROJECTILE_SLOT_COUNT];
        let events = update_skree_projectiles(&mut projectiles, &mut drawn, &ctx, &mut player);
        assert!(events.is_empty());
        assert!(projectiles.iter().all(|s| s.die_delay == 9));
        // slot0 speed (0,-5)
        assert_eq!(projectiles[0].x, 45);
        assert_eq!(projectiles[0].y, 60);
        // slot3 speed (0,+5)
        assert_eq!(projectiles[3].x, 55);
    }

    #[test]
    fn hitting_samus_uses_50_energy_bcd_and_knockback() {
        let mut projectiles = [SkreeProjectileSlot::default(); 4];
        projectiles[0].die_delay = 2;
        projectiles[0].x = 100;
        projectiles[0].y = 100;
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut player = Player::new_ready();
        player.position = Position { x: 100, y: 100 };
        player.action = PlayerAction::Running;
        // speed (-5 x) moves slot to x=95 (within radius 8 of Samus at 100)
        let mut drawn = [false; SKREE_PROJECTILE_SLOT_COUNT];
        let events = update_skree_projectiles(&mut projectiles, &mut drawn, &ctx, &mut player);
        assert_eq!(player.health.energy, 250);
        assert!(matches!(events.as_slice(), [PlayerEvent::Damaged { .. }]));
        assert_eq!(player.abilities, AbilitySet::empty());
        assert_eq!(player.knockback_dir, Some(Facing::Right));
        assert!(player.knockback_flicker);
    }

    #[test]
    fn screw_attack_blocks_skree_hit() {
        let mut projectiles = [SkreeProjectileSlot::default(); 4];
        projectiles[0].die_delay = 2;
        projectiles[0].x = 100;
        projectiles[0].y = 100;
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut player = Player::new_ready();
        player.position = Position { x: 100, y: 100 };
        player.action = PlayerAction::Running;
        player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
        player.force_anim_state_for_test(14, 15);
        let mut drawn = [false; SKREE_PROJECTILE_SLOT_COUNT];
        let events = update_skree_projectiles(&mut projectiles, &mut drawn, &ctx, &mut player);
        assert!(events.is_empty());
        assert_eq!(player.health.energy, 300);
    }

    #[test]
    fn last_die_delay_tick_still_draws_when_movement_succeeds() {
        let mut projectiles = [SkreeProjectileSlot::default(); 4];
        projectiles[0].die_delay = 1;
        projectiles[0].x = 100;
        projectiles[0].y = 100;
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut player = Player::new_ready();
        player.position = Position { x: 0, y: 0 };
        let mut drawn = [false; SKREE_PROJECTILE_SLOT_COUNT];
        update_skree_projectiles(&mut projectiles, &mut drawn, &ctx, &mut player);
        assert_eq!(projectiles[0].die_delay, 0);
        assert_eq!(projectiles[0].x, 95);
        assert!(drawn[0], "dieDelay 1→0 成功移动当拍仍应绘制 OAM");
        update_skree_projectiles(&mut projectiles, &mut drawn, &ctx, &mut player);
        assert!(!drawn[0]);
    }

    #[test]
    fn border_failure_clears_delay() {
        let mut projectiles = [SkreeProjectileSlot::default(); 4];
        // slot1：横滚房 y 下穿（1 + (-5) 借位）→ ApplySpeedToPosition 失败，
        // dieDelay 清 0，且失败轴 y 不写回。
        projectiles[1].die_delay = 5;
        projectiles[1].y = 1;
        projectiles[1].x = 200;
        let grid = grid();
        let mut rng = RngState::new();
        let ctx = context(&grid, &mut rng);
        let mut player = Player::new_ready();
        player.position = Position { x: 0, y: 0 };
        let mut drawn = [false; SKREE_PROJECTILE_SLOT_COUNT];
        update_skree_projectiles(&mut projectiles, &mut drawn, &ctx, &mut player);
        assert_eq!(projectiles[1].die_delay, 0);
        assert_eq!(projectiles[1].y, 1);
    }
}
