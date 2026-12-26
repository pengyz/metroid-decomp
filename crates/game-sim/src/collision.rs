//! 碰撞相位（`CollisionDetection 07:F034` 的语义投影）。
//!
//! 只负责判定并写命中标志（`weapon_action`/`is_hit`），不在此调用 React；
//! React 由下一帧 `common::update_slot` 在 Resting/Active/Frozen 开头执行。

use game_data::assets;
use game_domain::{DamageSource, DoorSide, GameEvent, ProjectileState};

use crate::door::DoorSystem;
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
const SAMUS_HIT_DAMAGE: u8 = 32;
const SAMUS_HIT_DIRECTION: u8 = 8;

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

/// 一帧碰撞对 Samus 的待结算结果（旧 `Samus.isHit`/`SamusHurt010F`/`HealthChange` 的语义聚合）。
#[derive(Default)]
struct PendingSamusHit {
    is_hit: u8,
    health_change: u16,
    /// 炸弹命中时记录 `SamusKnockbackIsBomb = (DistX != 0)`；其余命中不写。
    bomb_knockback_horizontal: Option<bool>,
}

impl PendingSamusHit {
    /// `SetSamusIsHitByEnemy`（`dist_hi << 3`）与 `SetHealthChangeToAreaEnemyDamage`。
    fn add_damage(&mut self, hit_flags: u8, area_damage: u16) {
        self.is_hit |= hit_flags;
        self.health_change = area_damage;
    }

    /// `KnockSamusBackIfCollided`：写方向位并按 `ClearHealthChange` 清零待扣血。
    fn add_bomb(&mut self, hit_flags: u8, horizontal: bool) {
        self.is_hit |= hit_flags;
        self.health_change = 0;
        self.bomb_knockback_horizontal = Some(horizontal);
    }

    /// 门碰撞只有 `SetSamusIsHitFlagsY` 直接 OR 低 3 位（原版 bug：无 bit5，不扣血/不击退）。
    fn add_door(&mut self, low_flags: u8) {
        self.is_hit |= low_flags;
    }
}

fn projectile_page(
    projectile: &crate::projectile::Projectile,
    ctx: &EnemyFrameContext<'_>,
) -> u8 {
    // 旧 `MakeRoomRAMPtr 07:E96A`/`CheckCollision` 用对象自己的 `hi` 选名表页；
    // 玩家弹跨 256 边界回绕时 `name_table_page` 翻转，碰撞也随该页。
    normalized_name_table_page(projectile.name_table_page, ctx.name_table_control)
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
/// 门（4 门槽高→低）→ 6 个敌槽（5→0，先玩家弹再 Samus）→
/// 6 个敌弹槽（0→5 升序）→ 3 个玩家炸弹槽（2→0 递减，仅 BombExplode，无 HP 的击退）。
/// 命中只写方向/命中标志并累积 `Samus.isHit` 与 `HealthChange`，末尾统一结算
/// （旧 `SubtractHealth` / `CheckHealthStatus` 语义）；Skree 由
/// `enemies::skree::update_skree_projectiles` 自行处理，不在此重复。
///
/// `wa_Unknown7`（旧 status 7）与 `wa_BombExplode`（旧 status 0x0A）在新
/// `ProjectileState` 中合并为 `BombExplode`，两者在 React/伤害判定中语义相同。
pub fn resolve_collisions(
    ctx: &EnemyFrameContext<'_>,
    pool: &mut EnemyPool,
    weapons: &mut WeaponSystem,
    doors: &DoorSystem,
    player: &mut Player,
    events: &mut Vec<GameEvent>,
) -> Result<(), EnemyRunError> {
    let area = ctx.area;
    let scroll_dir = ctx.scroll_direction.code();
    let samus = samus_slot(ctx);
    let area_damage = assets::area_header(area).enemy_damage;
    let frame_invincible = player.invulnerable_frames != 0;
    // 旧 `IsSamusDead 07:CE84`：Z 置位 = `status` 为 `sa_Dead`/`sa_Dead2`/`sa_Begin(0xFF)`。
    // 现代 `Begin` 初态由 `Player::physics_active == false` 表示（`new_ready`/`reset_to_new_life`）。
    // 原版在该态跳过 mellow/门/敌人/敌弹/炸弹与 Samus 的接触检测（例如开场未操作前不会被
    // 尚未离开的旧房残留敌人伤到）。
    let frame_dead = player.action.is_dead_like() || !player.is_ready();
    let screw_active = player.screw_attack_active();
    let player_radius_y = player.collision_half_height();
    let mut pending = PendingSamusHit::default();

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

        if !frame_dead && !frame_invincible {
            let collision = check_collision_of_slots(
                mellow_slot,
                samus,
                player_radius_y.wrapping_add(4),
                HALF_WIDTH.wrapping_add(8),
                scroll_dir,
            );
            if !collision.no_overlap {
                if screw_active {
                    let mellow = &mut pool.mellows[mellow_id];
                    mellow.is_hit = ((mellow.is_hit & 248) | collision.dist_hi) ^ 3;
                } else {
                    // Mellow 接触走敌 `@hurtSamus`（A=$C0，bit7 置 => 总伤）。
                    pending.add_damage(collision.dist_hi << 3, area_damage);
                }
            }
        }

        for proj_id in 0..weapons.projectiles.len() {
            let projectile = &weapons.projectiles[proj_id];
            let Some(_) = projectile_weapon_action(projectile.state) else {
                continue;
            };
            let proj_slot = projectile_slot(projectile, projectile_page(projectile, ctx));
            let collision = check_collision_of_slots(
                mellow_slot,
                proj_slot,
                projectile.radius_y.wrapping_add(4),
                projectile.radius_x.wrapping_add(8),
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

    // Doors <-> Samus（旧门对象槽高→低；门 radiusY/radiusX 从未被门逻辑写入、
    // 仅作为对象槽残留 RAM 参与 CheckCollision，故这里按 0 半径处理。原版
    // `CollisionDetectionDoor_KnockSamusBackIfCollided` 只 OR 低 3 位到 Samus.isHit，
    // 无 bit5、不扣血、不击退，也不检查无敌帧。）
    let mut door_slots: Vec<(u8, &crate::door::DoorRuntime)> = doors
        .pages()
        .iter()
        .flat_map(|page| page.iter())
        .filter(|door| door.phase == 2)
        .map(|door| (door.slot, door))
        .collect();
    door_slots.sort_by(|left, right| right.0.cmp(&left.0));
    if !frame_dead {
        for (_, door) in door_slots {
            let door_x = match door.side {
                DoorSide::Left => 16,
                DoorSide::Right => 240,
            };
            let door_slot = (
                104,
                door_x,
                normalized_name_table_page(door.page, ctx.name_table_control),
            );
            let collision =
                check_collision_of_slots(door_slot, samus, player_radius_y, HALF_WIDTH, scroll_dir);
            if !collision.no_overlap {
                pending.add_door(collision.dist_hi);
            }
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
                let proj_slot = projectile_slot(projectile, projectile_page(projectile, ctx));
                let collision = check_collision_of_slots(
                    enemy_slot,
                    proj_slot,
                    enemy_radius_y.wrapping_add(projectile.radius_y),
                    enemy_radius_x.wrapping_add(projectile.radius_x),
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

        if frame_invincible || frame_dead {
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

        if screw_active {
            let slot = &mut pool.enemies[slot_id];
            slot.weapon_action = WEAPON_ACTION_SCREW_ATTACK;
            slot.is_hit |= enemy_dist_hi << 3;
            continue;
        }
        if status >= STATUS_FROZEN {
            continue;
        }
        let enemy_type = pool.enemies[slot_id].enemy_type;
        let l968b =
            assets::rom_table_968b(crate::enemies::common::area_rom_window(area), enemy_type);
        if enemy_type & 128 == 0 && l968b & 16 != 0 {
            continue;
        }
        pending.add_damage(collision.dist_hi << 3, area_damage);
    }

    // Enemy projectiles <-> Samus（旧循环 0→5 升序）
    for proj_id in 0..pool.enemy_projectiles.len() {
        let status = pool.enemy_projectiles[proj_id].status;
        if status == 0 || status == STATUS_PICKUP {
            continue;
        }
        if frame_invincible || frame_dead {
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
        if screw_active {
            continue;
        }
        pending.add_damage((collision.dist_hi ^ 3) << 3, area_damage);
    }

    // Bomb explosions <-> Samus（旧循环 2→0 递减；无 HP 伤害，仅击退）
    if !frame_dead {
        for proj_id in (0..weapons.projectiles.len()).rev() {
            let projectile = &weapons.projectiles[proj_id];
            if projectile.state == ProjectileState::Exploding
                || projectile.state == ProjectileState::BombPlaced
                || projectile.state == ProjectileState::BombCountdown
            {
                continue;
            }
            if projectile.state != ProjectileState::BombExplode {
                continue;
            }
            let proj_slot = projectile_slot(projectile, projectile_page(projectile, ctx));
            let collision = check_collision_of_slots(
                proj_slot,
                samus,
                projectile.radius_y.wrapping_add(player_radius_y),
                projectile.radius_x.wrapping_add(HALF_WIDTH),
                scroll_dir,
            );
            if collision.no_overlap {
                continue;
            }
            pending.add_bomb(collision.dist_hi << 3, collision.dist_x != 0);
        }
    }

    // 旧 SubtractHealth + CheckHealthStatus：末尾统一结算（同帧多源只扣一次血；
    // 炸弹命中清零待扣血并改走击退路径）。
    if let Some(horizontal) = pending.bomb_knockback_horizontal {
        let from_left = pending.is_hit & SAMUS_HIT_DIRECTION != 0;
        player.apply_bomb_knockback(horizontal, from_left);
    } else if pending.is_hit & SAMUS_HIT_DAMAGE != 0 && pending.health_change != 0 {
        let player_events = player.apply_damage(
            pending.health_change,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: pending.is_hit & SAMUS_HIT_DIRECTION != 0,
            },
        );
        push_player_events(events, player_events);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::common::explode_enemy;
    use crate::enemies::state::{EnemyBehavior, EnemySlot, RngState};
    use crate::room::RoomDoor;
    use game_domain::AbilitySet;
    use game_domain::{
        DoorKind, PlayerAction, Position, RoomCell, RoomLayout, ScrollDirection, TileRef,
    };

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
            active_layout_page: 0,
            other_layout: None,
        }
    }

    fn doors() -> DoorSystem {
        DoorSystem::new(&[], 0, 0, 0)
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

    /// 已激活物理的玩家（原版非 `sa_Begin` 态，接触检测参与）。
    fn active_player() -> Player {
        let mut player = Player::new_ready();
        player.force_physics_active_for_test();
        player
    }

    fn screw_player() -> Player {
        let mut player = active_player();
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
        let mut player = active_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        // X=Enemy, Y=Samus, dx=-4 => dist_hi=5, dist_hi^3=6。
        assert_eq!(pool.enemies[0].is_hit, 6);
        assert_eq!(pool.enemies[0].weapon_action, 0);
        assert_eq!(
            pool.enemies[0].status, 2,
            "collision must not React in place"
        );
        assert_eq!(player.health.energy, 220);
        // 受击无敌/击退延迟到下一拍物理开头（旧 CheckHealthStatus）；本拍只记待应用。
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(
            events,
            vec![GameEvent::PlayerDamaged {
                health: game_domain::Health { energy: 220 }
            }]
        );
    }

    #[test]
    fn begin_state_player_is_skipped_by_enemy_contact_like_is_samus_dead() {
        // 旧 `IsSamusDead 07:CE84`：`status == sa_Begin(0xFF)` 时 Z 置位，敌人↔Samus
        // 接触检测被跳过（现代 Begin 初态 = `physics_active == false`）。
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[0] = enemy(124, 176, 2, ty);
        let mut weapons = WeaponSystem::new();
        let mut player = Player::new_ready();
        assert!(!player.is_ready());
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(pool.enemies[0].is_hit, 0);
        assert_eq!(player.health.energy, 300);
        assert!(events.is_empty());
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
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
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
        let mut player = active_player();
        player.position = Position { x: 20, y: 20 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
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
        let mut player = active_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        // X=Samus, Y=Projectile: dx=128-132<0 => dist_hi=5。
        assert_eq!(pool.enemy_projectiles[0].is_hit, 5);
        assert_eq!(player.health.energy, 220);
        // 受击无敌/击退延迟到下一拍物理开头（旧 CheckHealthStatus）；本拍只记待应用。
        assert_eq!(player.invulnerable_frames, 0);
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
        let mut player = active_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(player.health.energy, 220);
        assert_eq!(
            pool.mellows[2].is_hit, 0,
            "non-screw Mellow contact only hurts Samus"
        );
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
        let mut player2 = active_player();
        player2.position = Position { x: 20, y: 20 };
        let mut events2 = Vec::new();
        resolve_collisions(
            &ctx2,
            &mut pool2,
            &mut weapons2,
            &doors(),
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
        let mut player = active_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(player.health.energy, 300);
        // 受击无敌/击退延迟到下一拍物理开头（旧 CheckHealthStatus）；本拍只记待应用。
        assert_eq!(player.invulnerable_frames, 0);
        assert!(events.is_empty());
    }

    #[test]
    fn same_frame_multiple_enemy_projectiles_damage_once() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let mut pool = EnemyPool::new();
        for proj_id in 0..2 {
            let mut proj = enemy(132, 176, 2, 0);
            proj.radius_x = 2;
            proj.radius_y = 2;
            pool.enemy_projectiles[proj_id] = proj;
        }
        let mut weapons = WeaponSystem::new();
        let mut player = active_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(
            player.health.energy, 220,
            "same-frame hits deduct one area damage"
        );
        // 受击无敌/击退延迟到下一拍物理开头（旧 CheckHealthStatus）；本拍只记待应用。
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(
            events,
            vec![GameEvent::PlayerDamaged {
                health: game_domain::Health { energy: 220 }
            }]
        );
        assert_eq!(pool.enemy_projectiles[0].is_hit, 5);
        assert_eq!(pool.enemy_projectiles[1].is_hit, 5);
    }

    #[test]
    fn bomb_after_enemy_contact_clears_damage_and_uses_bomb_knockback() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 128, 176);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[0] = enemy(124, 176, 2, ty);
        let mut weapons = WeaponSystem::new();
        weapons.projectiles[0].state = ProjectileState::BombExplode;
        weapons.projectiles[0].position = Position { x: 128, y: 176 };
        let mut player = active_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(
            player.health.energy, 300,
            "bomb collision clears HealthChange"
        );
        // 受击无敌/击退延迟到下一拍物理开头（旧 CheckHealthStatus）；本拍只记待应用。
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(player.knockback_dir, None, "same x => vertical knockback");
        assert!(!player.knockback_flicker);
        assert!(events.is_empty());
    }

    #[test]
    fn screw_attack_marks_enemy_projectile_without_damage() {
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
        let mut player = screw_player();
        player.position = Position { x: 128, y: 176 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(pool.enemy_projectiles[0].is_hit, 5);
        assert_eq!(player.health.energy, 300);
        assert_eq!(player.invulnerable_frames, 0);
        assert!(events.is_empty());
    }

    #[test]
    fn pickup_enemy_skips_player_projectile_collision() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 20, 20);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[0] = enemy(124, 176, STATUS_PICKUP, ty);
        let mut weapons = WeaponSystem::new();
        weapons.projectiles[0].state = ProjectileState::NormalBeam;
        weapons.projectiles[0].position = Position { x: 128, y: 176 };
        let mut player = active_player();
        player.position = Position { x: 20, y: 20 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors(),
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(pool.enemies[0].weapon_action, 0);
        assert_eq!(pool.enemies[0].is_hit, 0);
        assert!(!weapons.projectiles[0].pending_enemy_hit);
        assert!(events.is_empty());
    }

    #[test]
    fn door_touch_keeps_hp_and_no_knockback() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 16, 104);
        let mut doors = DoorSystem::new(
            &[RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::Blue,
            }],
            0,
            0,
            0,
        );
        doors.doors_mut()[0].phase = 2;
        let mut pool = EnemyPool::new();
        let mut weapons = WeaponSystem::new();
        let mut player = active_player();
        player.position = Position { x: 16, y: 104 };
        let mut events = Vec::new();
        resolve_collisions(
            &ctx,
            &mut pool,
            &mut weapons,
            &doors,
            &mut player,
            &mut events,
        )
        .unwrap();
        assert_eq!(player.health.energy, 300);
        assert_eq!(player.invulnerable_frames, 0);
        assert_eq!(player.knockback_dir, None);
        assert!(events.is_empty());
    }

    #[test]
    fn explode_enemy_from_explode_does_not_emit_enemy_killed() {
        let _ = assets::ensure_ready();
        let layout = layout();
        let mut rng = RngState::new();
        let ctx = context(&layout, &mut rng, 20, 20);
        let ty = damaging_enemy_type(0);
        let mut pool = EnemyPool::new();
        pool.enemies[0] = enemy(124, 176, STATUS_EXPLODE, ty);
        pool.enemies[0].weapon_action = 0;
        let mut player = active_player();
        explode_enemy(&mut pool, 0, &ctx, &mut player, 0).unwrap();
    }
}
