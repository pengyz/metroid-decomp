//! 碰撞相位（`CollisionDetection 07:F034` 的语义投影）。
//!
//! 只负责判定并写命中标志（`weapon_action`/`is_hit`），不在此调用 React；
//! React 由下一帧 `common::update_slot` 在 Resting/Active/Frozen 开头执行。

use game_data::assets;
use game_domain::{DamageSource, GameEvent, ProjectileState};

use crate::enemies::geometry::{check_collision_of_slots, normalized_name_table_page};
use crate::enemies::{EnemyFrameContext, EnemyPool, EnemyRunError};
use crate::player::{Player, PlayerEvent, HALF_WIDTH};
use crate::weapons::WeaponSystem;

const STATUS_EXPLODE: u8 = 3;
const STATUS_FROZEN: u8 = 4;
const STATUS_PICKUP: u8 = 5;
const WEAPON_ACTION_NORMAL_BEAM: u8 = 1;
const WEAPON_ACTION_WAVE_BEAM: u8 = 2;
const WEAPON_ACTION_ICE_BEAM: u8 = 3;
const WEAPON_ACTION_BOMB_EXPLODE: u8 = 10;
const WEAPON_ACTION_MISSILE: u8 = 11;
const WEAPON_ACTION_SCREW_ATTACK: u8 = 129;
/// 玩家弹的固定碰撞半径（`InitBullet 07:D2EB`：radiusY=radiusX=2）。
const PLAYER_PROJECTILE_RADIUS: u8 = 2;

/// 旧 `SamusProjectiles.0.status` 兼容码；`None` 表示不参与碰撞。
fn projectile_weapon_action(state: ProjectileState) -> Option<u8> {
    match state {
        ProjectileState::NormalBeam => Some(WEAPON_ACTION_NORMAL_BEAM),
        ProjectileState::WaveBeam => Some(WEAPON_ACTION_WAVE_BEAM),
        ProjectileState::IceBeam => Some(WEAPON_ACTION_ICE_BEAM),
        ProjectileState::BombExplode => Some(WEAPON_ACTION_BOMB_EXPLODE),
        ProjectileState::Missile => Some(WEAPON_ACTION_MISSILE),
        _ => None,
    }
}

fn push_player_events(events: &mut Vec<GameEvent>, player_events: Vec<PlayerEvent>) {
    for event in player_events {
        match event {
            PlayerEvent::Damaged { health } => {
                events.push(GameEvent::PlayerDamaged { health });
            }
            PlayerEvent::Died => events.push(GameEvent::PlayerDied),
            _ => {}
        }
    }
}

fn samus_slot(ctx: &EnemyFrameContext<'_>) -> (u8, u8, u8) {
    (
        ctx.player_y,
        ctx.player_x,
        normalized_name_table_page(ctx.player_name_table_page, ctx.name_table_control),
    )
}

fn apply_enemy_body_damage(
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
    events: &mut Vec<GameEvent>,
    dist_hi: u8,
    dist_x: u8,
) {
    let player_events = player.apply_damage(
        assets::area_header(ctx.area).enemy_damage,
        DamageSource::EnemyBody {
            same_column: dist_x == 0,
            from_left: dist_hi & 1 != 0,
        },
    );
    push_player_events(events, player_events);
}

fn apply_enemy_projectile_damage(
    ctx: &EnemyFrameContext<'_>,
    player: &mut Player,
    events: &mut Vec<GameEvent>,
    dist_hi: u8,
) {
    let player_events = player.apply_damage(
        assets::area_header(ctx.area).enemy_damage,
        DamageSource::EnemyProjectile {
            from_left: dist_hi & 1 != 0,
        },
    );
    push_player_events(events, player_events);
}

fn projectile_page(ctx: &EnemyFrameContext<'_>) -> u8 {
    // 玩家弹没有独立 hi 字段：与 Samus 同页（S1 的 Objects 页位）。
    normalized_name_table_page(ctx.player_name_table_page, ctx.name_table_control)
}

fn projectile_slot(projectile: &crate::projectile::Projectile, page: u8) -> (u8, u8, u8) {
    (
        projectile.position.y as u8,
        projectile.position.x as u8,
        page,
    )
}

/// 执行一帧碰撞检测。
///
/// 顺序固定为：Mellow（槽 3→0，先与 Samus 再与 3 个玩家弹）→
/// 6 个敌槽（5→0，先玩家弹再 Samus）→ 6 个敌弹槽（与 Samus）→
/// 3 个玩家炸弹槽（仅 BombExplode，无 HP 的击退）。Skree 由
/// `enemies::skree::update_skree_projectiles` 自行处理，不在此重复。
pub fn resolve_collisions(
    ctx: &EnemyFrameContext<'_>,
    pool: &mut EnemyPool,
    weapons: &mut WeaponSystem,
    player: &mut Player,
    events: &mut Vec<GameEvent>,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    let scroll_dir = ctx.scroll_direction.code();
    let samus = samus_slot(ctx);
    let player_radius_y = player.collision_half_height();

    // Mellow <-> Samus / player projectiles
    for mellow_id in (0..pool.mellows.len()).rev() {
        let mellow_status = pool.mellows[mellow_id].status;
        if mellow_status == 0 || mellow_status == STATUS_EXPLODE {
            continue;
        }
        let mellow = &pool.mellows[mellow_id];
        let mellow_slot = (
            mellow.y,
            mellow.x,
            normalized_name_table_page(mellow.name_table_page, ctx.name_table_control),
        );

        if !player.action.is_dead_like() && player.invulnerable_frames == 0 {
            let collision = check_collision_of_slots(
                mellow_slot,
                samus,
                player_radius_y.wrapping_add(4),
                HALF_WIDTH.wrapping_add(8),
                scroll_dir,
            );
            if !collision.no_overlap {
                if player.screw_attack_active() {
                    let mellow = &mut pool.mellows[mellow_id];
                    mellow.is_hit =
                        ((mellow.is_hit & 248) | collision.dist_hi) ^ 3;
                } else {
                    // Mellow 接触走敌 `@hurtSamus`（A=$C0，bit7 置 => 总伤）。
                    apply_enemy_body_damage(
                        ctx,
                        player,
                        events,
                        collision.dist_hi,
                        collision.dist_x,
                    );
                }
            }
        }

        for proj_id in 0..weapons.projectiles.len() {
            let projectile = &weapons.projectiles[proj_id];
            let Some(_) = projectile_weapon_action(projectile.state) else {
                continue;
            };
            let proj_slot = projectile_slot(projectile, projectile_page(ctx));
            let collision = check_collision_of_slots(
                mellow_slot,
                proj_slot,
                PLAYER_PROJECTILE_RADIUS.wrapping_add(4),
                PLAYER_PROJECTILE_RADIUS.wrapping_add(8),
                scroll_dir,
            );
            if collision.no_overlap {
                continue;
            }
            weapons.mark_enemy_hit(proj_id);
            let mellow = &mut pool.mellows[mellow_id];
            mellow.is_hit = ((mellow.is_hit & 248) | collision.dist_hi) ^ 3;
        }
    }

    // Enemy slots <-> player projectiles / Samus
    for slot_id in (0..pool.enemies.len()).rev() {
        let status = pool.enemies[slot_id].status;
        if status == 0 || status == STATUS_EXPLODE {
            continue;
        }
        let enemy = &pool.enemies[slot_id];
        let enemy_slot = (
            enemy.y,
            enemy.x,
            normalized_name_table_page(enemy.name_table_page, ctx.name_table_control),
        );
        let enemy_radius_y = enemy.radius_y;
        let enemy_radius_x = enemy.radius_x;

        if status != STATUS_PICKUP {
            for proj_id in 0..weapons.projectiles.len() {
                let projectile = &weapons.projectiles[proj_id];
                let Some(weapon_action) = projectile_weapon_action(projectile.state) else {
                    continue;
                };
                let proj_slot = projectile_slot(projectile, projectile_page(ctx));
                let collision = check_collision_of_slots(
                    enemy_slot,
                    proj_slot,
                    enemy_radius_y.wrapping_add(PLAYER_PROJECTILE_RADIUS),
                    enemy_radius_x.wrapping_add(PLAYER_PROJECTILE_RADIUS),
                    scroll_dir,
                );
                if collision.no_overlap {
                    continue;
                }
                let hit_flags = (collision.dist_hi ^ 3) << 3;
                let slot = &mut pool.enemies[slot_id];
                slot.weapon_action = weapon_action;
                slot.is_hit |= hit_flags;
                weapons.mark_enemy_hit(proj_id);
            }
        }

        if player.invulnerable_frames != 0 || player.action.is_dead_like() {
            continue;
        }
        let collision = check_collision_of_slots(
            enemy_slot,
            samus,
            enemy_radius_y.wrapping_add(player_radius_y),
            enemy_radius_x.wrapping_add(HALF_WIDTH),
            scroll_dir,
        );
        if collision.no_overlap {
            continue;
        }
        let enemy_dist_hi = collision.dist_hi ^ 3;
        pool.enemies[slot_id].is_hit |= enemy_dist_hi;

        if player.screw_attack_active() {
            let slot = &mut pool.enemies[slot_id];
            slot.weapon_action = WEAPON_ACTION_SCREW_ATTACK;
            slot.is_hit |= enemy_dist_hi << 3;
            continue;
        }
        if status >= STATUS_FROZEN {
            continue;
        }
        let enemy_type = pool.enemies[slot_id].enemy_type;
        let l968b = assets::rom_table_968b(crate::enemies::common::area_rom_window(area), enemy_type);
        if enemy_type & 128 == 0 && l968b & 16 != 0 {
            continue;
        }
        apply_enemy_body_damage(ctx, player, events, collision.dist_hi, collision.dist_x);
    }

    // Enemy projectiles <-> Samus
    for proj_id in (0..pool.enemy_projectiles.len()).rev() {
        let status = pool.enemy_projectiles[proj_id].status;
        if status == 0 || status == STATUS_PICKUP {
            continue;
        }
        if player.invulnerable_frames != 0 || player.action.is_dead_like() {
            continue;
        }
        let proj = &pool.enemy_projectiles[proj_id];
        let proj_slot = (
            proj.y,
            proj.x,
            normalized_name_table_page(proj.name_table_page, ctx.name_table_control),
        );
        let collision = check_collision_of_slots(
            samus,
            proj_slot,
            player_radius_y.wrapping_add(proj.radius_y),
            HALF_WIDTH.wrapping_add(proj.radius_x),
            scroll_dir,
        );
        if collision.no_overlap {
            continue;
        }
        pool.enemy_projectiles[proj_id].is_hit |= collision.dist_hi;
        if player.screw_attack_active() {
            continue;
        }
        apply_enemy_projectile_damage(ctx, player, events, collision.dist_hi);
    }

    // Bomb explosions <-> Samus（无 HP 伤害，仅击退；`KnockSamusBackIfCollided`）
    if !player.action.is_dead_like() {
        for proj_id in 0..weapons.projectiles.len() {
            let projectile = &weapons.projectiles[proj_id];
            if projectile.state != ProjectileState::BombExplode {
                continue;
            }
            let proj_slot = projectile_slot(projectile, projectile_page(ctx));
            let collision = check_collision_of_slots(
                proj_slot,
                samus,
                PLAYER_PROJECTILE_RADIUS.wrapping_add(player_radius_y),
                PLAYER_PROJECTILE_RADIUS.wrapping_add(HALF_WIDTH),
                scroll_dir,
            );
            if collision.no_overlap {
                continue;
            }
            let from_left = collision.dist_hi & 1 != 0;
            let horizontal = collision.dist_x != 0;
            player.apply_bomb_knockback(horizontal, from_left);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::state::{EnemyBehavior, EnemySlot, RngState};
    use game_domain::AbilitySet;
    use game_domain::{
        PlayerAction, Position, RoomCell, RoomLayout, ScrollDirection, TileRef,
    };

    fn layout() -> RoomLayout {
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

    fn context<'a>(
        layout: &'a RoomLayout,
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
            layout,
            rng,
            kraid_statue_status: 0,
            kraid_ridley_present: false,
            end_timer_high_byte: 255,
        }
    }

    fn enemy(x: u8, y: u8, status: u8, enemy_type: u8) -> EnemySlot {
        EnemySlot {
            status,
            enemy_type,
            x,
            y,
            radius_x: 8,
            radius_y: 8,
            anim_frame: 247,
            behavior: EnemyBehavior {
                visible: true,
                ..EnemyBehavior::default()
            },
            ..EnemySlot::default()
        }
    }

    fn damaging_enemy_type(area: u8) -> u8 {
        let rom_window = crate::enemies::common::area_rom_window(area);
        (0..64u8)
            .find(|&t| {
                assets::enemy_facing(area)[usize::from(t)] & 16 == 0
                    && assets::rom_table_968b(rom_window, t) & 16 == 0
            })
            .expect("area needs a damageable non-metroid enemy type")
    }

    fn screw_player() -> Player {
        let mut player = Player::new_ready();
        player.action = PlayerAction::Running;
        player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
        player.force_anim_state_for_test(14, 15);
        player
    }

    #[test]
    fn enemy_touch_marks_flags_and_damages_without_reacting() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[0] = enemy(124, 176, 2, ty);
        let mut weapons = WeaponSystem::new();
        let mut player = Player::new_ready();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(&ctx, &mut pool, &mut weapons, &mut player, &mut events).unwrap();
        // X=Enemy, Y=Samus, dx=-4 => dist_hi=5, dist_hi^3=6。
        assert_eq!(pool.enemies[0].is_hit, 6);
        assert_eq!(pool.enemies[0].weapon_action, 0);
        assert_eq!(pool.enemies[0].status, 2, "collision must not React in place");
        assert_eq!(player.health.energy, 220);
        assert_eq!(player.invulnerable_frames, 50);
        assert_eq!(
            events,
            vec![GameEvent::PlayerDamaged {
                health: game_domain::Health { energy: 220 }
            }]
        );
    }

    #[test]
    fn frozen_enemy_marked_by_screw_is_not_damaged() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[0] = enemy(124, 176, STATUS_FROZEN, ty);
        let mut weapons = WeaponSystem::new();
        let mut player = screw_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(&ctx, &mut pool, &mut weapons, &mut player, &mut events).unwrap();
        assert_eq!(pool.enemies[0].status, STATUS_FROZEN);
        assert_eq!(pool.enemies[0].weapon_action, WEAPON_ACTION_SCREW_ATTACK);
        assert_eq!(pool.enemies[0].is_hit, 6 | (6 << 3));
        assert_eq!(player.health.energy, 300);
        assert!(events.is_empty());
    }

    #[test]
    fn normal_beam_hits_enemy_writes_weapon_action_and_pending_hit() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 20, 20);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[1] = enemy(124, 176, 2, ty);
        let mut weapons = WeaponSystem::new();
        weapons.projectiles[0].state = ProjectileState::NormalBeam;
        weapons.projectiles[0].position = Position { x: 128, y: 176 };
        let mut player = Player::new_ready();
        player.position = Position { x: 20, y: 20 };
        let mut events = Vec::new();
        resolve_collisions(&ctx, &mut pool, &mut weapons, &mut player, &mut events).unwrap();
        // X=Enemy, Y=Projectile: dx=-4 => dist_hi=5 => (5^3)<<3 = 48。
        assert_eq!(pool.enemies[1].weapon_action, WEAPON_ACTION_NORMAL_BEAM);
        assert_eq!(pool.enemies[1].is_hit, 48);
        assert_eq!(pool.enemies[1].status, 2);
        assert!(weapons.projectiles[0].pending_enemy_hit);
        assert!(events.is_empty());
    }

    #[test]
    fn enemy_projectile_touch_damages_samus_and_marks_projectile() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let mut pool = EnemyPool::new();
        let mut proj = enemy(132, 176, 2, 0);
        proj.radius_x = 2;
        proj.radius_y = 2;
        pool.enemy_projectiles[0] = proj;
        let mut weapons = WeaponSystem::new();
        let mut player = Player::new_ready();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(&ctx, &mut pool, &mut weapons, &mut player, &mut events).unwrap();
        // X=Samus, Y=Projectile: dx=128-132<0 => dist_hi=5。
        assert_eq!(pool.enemy_projectiles[0].is_hit, 5);
        assert_eq!(player.health.energy, 220);
        assert_eq!(player.invulnerable_frames, 50);
        assert_eq!(
            events,
            vec![GameEvent::PlayerDamaged {
                health: game_domain::Health { energy: 220 }
            }]
        );
    }

    #[test]
    fn mellow_touch_damages_samus_and_player_shot_marks_low_is_hit_bits() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let mut pool = EnemyPool::new();
        pool.mellows[2].status = 2;
        pool.mellows[2].x = 124;
        pool.mellows[2].y = 176;
        pool.mellows[2].is_hit = 0;
        let mut weapons = WeaponSystem::new();
        let mut player = Player::new_ready();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(&ctx, &mut pool, &mut weapons, &mut player, &mut events).unwrap();
        assert_eq!(player.health.energy, 220);
        assert_eq!(pool.mellows[2].is_hit, 0, "non-screw Mellow contact only hurts Samus");
        assert_eq!(pool.mellows[2].status, 2);

        // 第二帧：玩家远离 Samus，只验证 Mellow × 玩家弹。
        let ctx2 = context(&layout, &mut rng, 20, 20);
        let mut pool2 = EnemyPool::new();
        pool2.mellows[1].status = 2;
        pool2.mellows[1].x = 124;
        pool2.mellows[1].y = 176;
        let mut weapons2 = WeaponSystem::new();
        weapons2.projectiles[0].state = ProjectileState::WaveBeam;
        weapons2.projectiles[0].position = Position { x: 128, y: 176 };
        let mut player2 = Player::new_ready();
        player2.position = Position { x: 20, y: 20 };
        let mut events2 = Vec::new();
        resolve_collisions(
            &ctx2,
            &mut pool2,
            &mut weapons2,
            &mut player2,
            &mut events2,
        )
        .unwrap();
        assert_eq!(pool2.mellows[1].is_hit, 6);
        assert!(weapons2.projectiles[0].pending_enemy_hit);
        assert!(events2.is_empty());
        assert_eq!(player2.health.energy, 300);
    }

    #[test]
    fn bomb_explode_knocks_back_without_hp_damage() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let mut pool = EnemyPool::new();
        let mut weapons = WeaponSystem::new();
        weapons.projectiles[0].state = ProjectileState::BombExplode;
        weapons.projectiles[0].position = Position { x: 128, y: 176 };
        let mut player = Player::new_ready();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(&ctx, &mut pool, &mut weapons, &mut player, &mut events).unwrap();
        assert_eq!(player.health.energy, 300);
        assert_eq!(player.invulnerable_frames, 50);
        assert!(events.is_empty());
    }
}
