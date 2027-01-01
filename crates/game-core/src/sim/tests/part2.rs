//! `sim` 测试 part 2（原 `crates/game-core/src/sim.rs` 测试按原顺序切分）。

use super::*;
use crate::ModernButton;

#[test]
fn task7_enemy_killed_event_uses_frame_boundary_status_transition() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        let _ = tick_with(&mut sim, case_001_held(tick));
    }
    // Missile 击杀：React 直接进入 Explode，帧边界产生 enemy_killed（旧 type）。
    let slot = &mut sim.enemies.enemies[4];
    slot.status = 2;
    slot.delay = 0;
    slot.is_hit = 32;
    slot.weapon_action = 11;
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events
        .iter()
        .any(|event| matches!(event, GameEvent::EnemyKilled { enemy_type: 5 })));
    assert_eq!(sim.enemy_slots()[4].status, 3);
}

#[test]
fn task7_regular_beam_direct_death_does_not_emit_enemy_killed() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        let _ = tick_with(&mut sim, case_001_held(tick));
    }
    // RandomNumbers 在本 tick 开头步进（+25）；预置 236 使本 tick 使用 5。
    sim.rng.random_number_1 = 236;
    let slot = &mut sim.enemies.enemies[4];
    slot.status = 2;
    slot.delay = 0;
    slot.health = 1;
    slot.special_attributes = 0;
    slot.is_hit = 32;
    slot.weapon_action = 1;
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events
        .iter()
        .any(|event| matches!(event, GameEvent::EnemyKilled { .. })));
    assert_eq!(sim.enemy_slots()[4].status, 0);
}

#[test]
fn task7_pickup_quota_initialization_matches_asm_rules() {
    let mut pool = EnemyPool::new();
    pool.initialize_pickup_quota_on_door_entry(43);
    assert_eq!(pool.pickup_missile_qty_max, 11);
    assert_eq!(pool.pickup_missile_qty_cur, 0);
    assert_eq!(pool.pickup_energy_qty_max, 86);
    assert_eq!(pool.pickup_energy_qty_cur, 0);
    let mut pool = EnemyPool::new();
    pool.initialize_pickup_quota_at_game_start(1);
    assert_eq!(pool.pickup_missile_qty_max, 47);
    assert_eq!(pool.pickup_energy_qty_max, 47);
    let mut pool = EnemyPool::new();
    pool.initialize_pickup_quota_at_game_start(16);
    assert_eq!(pool.pickup_missile_qty_max, 39);
    assert_eq!(pool.pickup_energy_qty_max, 39);
}

#[test]
fn room_load_window_ignores_inputs_until_settle() {
    let mut sim = require_sim();
    let mut frozen_at = None;
    for tick in 1..=900u32 {
        let mut held = case_001_held(tick);
        if tick >= 802 {
            held.right = true;
        }
        let _ = tick_with(&mut sim, held);
        if sim.room_load_window_remaining() > 0 {
            frozen_at = Some(tick);
            break;
        }
    }
    let frozen_at = frozen_at.expect("滚动跨房应打开载房窗");
    assert!(sim.room_load_window_remaining() > 0);
    // 统一载入窗：触发拍之后是 pre_freeze 拍冻结 + 完成拍（载房，只兑现触发拍挂起
    // 的水平像素）+ 末冻拍（清窗、不移动）。窗口内任何输入都不得产生事件；
    // 末冻拍玩家不得移动。此处 route 的首窗（room 20，pre_freeze=0）完成拍即兑现
    // 挂起像素，故玩家位置变化只允许发生在完成拍。
    let mut completed = false;
    while sim.room_load_window_remaining() > 0 {
        let remaining_before = sim.room_load_window_remaining();
        let before_tick = sim.player().expect("玩家").position;
        let events = tick_with(
            &mut sim,
            Buttons {
                right: true,
                jump: true,
                shoot: true,
                down: true,
                ..Buttons::none()
            },
        );
        assert!(events.is_empty(), "载房窗期间输入不应产生事件（frozen_at {frozen_at}）");
        if remaining_before == 1 {
            // 末冻拍：窗在此拍清除，玩家不得移动。
            assert_eq!(
                sim.player().expect("玩家").position,
                before_tick,
                "载房窗末冻拍玩家不应移动（frozen_at {frozen_at}）"
            );
            completed = true;
        }
    }
    assert!(completed, "载房窗应走到末冻拍（frozen_at {frozen_at}）");
}

#[test]
fn task4_red_door_open_writes_history_and_emits_item_collected_once() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    sim.enemies.clear_for_room();
    sim.doors = DoorSystem::new_with_history(
        &[RoomDoor {
            side: crate::DoorSide::Right,
            kind: crate::DoorKind::Red,
        }],
        0,
        12,
        7,
        &sim.item_history,
    );
    sim.doors.update_all(&mut sim.room, 128, 0, 0);
    let hit = crate::weapons::DoorHit::new(Position { x: 232, y: 84 }, crate::weapons::DoorHitKind::Missile, 0);
    for tick in 0..5u32 {
        sim.doors.apply_weapon_hits(&[hit], &sim.room.layout);
        sim.doors.update_all(&mut sim.room, 128, 0, tick + 1);
    }
    assert_eq!(sim.doors.doors()[0].phase, 3);
    let mut guard = 0u32;
    while sim.doors.doors()[0].anim_index < sim.doors.doors()[0].anim_reset {
        sim.doors.update_all(&mut sim.room, 128, 0, 20 + guard);
        guard += 1;
        assert!(guard < 50);
    }
    let events = tick_with(&mut sim, Buttons::none());
    assert_eq!(
        sim.item_history().entries(),
        &[crate::ItemId::new(ItemKind::MissileDoor, 12, 7)]
    );
    assert_eq!(sim.doors.doors()[0].phase, 0);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, GameEvent::ItemCollected { total: 1 }))
            .count(),
        1
    );
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events
        .iter()
        .any(|event| matches!(event, GameEvent::ItemCollected { .. })));
    // Task6：门开写入的历史跨区域/跨房间持久。
    sim.switch_area(AreaId::from_raw(1));
    assert_eq!(
        sim.item_history().entries(),
        &[crate::ItemId::new(ItemKind::MissileDoor, 12, 7)]
    );
}

#[test]
fn task7_door_hit_is_consumed_by_same_tick_door_update() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    sim.enemies.clear_for_room();
    sim.doors = DoorSystem::new(
        &[RoomDoor {
            side: crate::DoorSide::Right,
            kind: crate::DoorKind::Blue,
        }],
        0,
        12,
        7,
    );
    sim.doors.update_all(&mut sim.room, 128, 0, 0);
    assert_eq!(sim.doors.doors()[0].phase, 2);
    assert_eq!(sim.room.layout.cell(29, 10).map(|cell| cell.tile.tile), Some(78));
    let mut projectile = Projectile::empty();
    projectile.state = ProjectileState::NormalBeam;
    projectile.position = Position { x: 232, y: 84 };
    // 上一 tick 的 `ObjDrawFrame` 已把 onScreen 置 1（在屏内）。
    projectile.on_screen = true;
    sim.weapons.projectiles[0] = projectile;
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(
        sim.doors.doors()[0].phase,
        3,
        "门命中应在相位②写入门槽，并被同帧相位⑫ Doors 消费"
    );
    assert_eq!(sim.doors.doors()[0].hp, 80);
}

#[test]
fn task7_simultaneous_enemy_explodes_emit_events_in_slot_order() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    sim.enemies.clear_for_room();
    for (slot, enemy_type) in [(0usize, 4u8), (1usize, 5u8)] {
        let enemy = &mut sim.enemies.enemies[slot];
        enemy.status = 2;
        enemy.enemy_type = enemy_type;
        enemy.health = 1;
        enemy.behavior.visible = true;
        enemy.is_hit = 32;
        enemy.weapon_action = 11;
        enemy.anim_frame = 247;
    }
    let events = tick_with(&mut sim, Buttons::none());
    let killed: Vec<u8> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::EnemyKilled { enemy_type } => Some(*enemy_type),
            _ => None,
        })
        .collect();
    assert_eq!(killed, vec![4, 5]);
}

#[test]
fn task3_power_up_pickup_emits_one_item_collected_and_clears_slot() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.room_load_window = None;
    let row = (24u8 & 248) >> 3;
    let column = 24u8 >> 3;
    let cell = usize::from(row) * usize::from(sim.room.layout.columns) + usize::from(column);
    sim.room.layout.cells[cell].passable = true;
    let mut player = Player::new_ready();
    player.position = Position { x: 24, y: 24 };
    sim.player = Some(player);
    let name_table = (sim.world.scroll.display_page ^ sim.world.viewport.direction.code()) & 1;
    sim.power_ups = PickupSystem::new();
    let records = [
        crate::room::RoomPowerUpRecord {
            kind: ItemKind::Bombs,
            map_x: sim.world.viewport.map_x,
            map_y: sim.world.viewport.map_y,
            x: 24,
            y: 24,
        },
        crate::room::RoomPowerUpRecord {
            kind: ItemKind::MorphBall,
            map_x: sim.world.viewport.map_x,
            map_y: sim.world.viewport.map_y,
            x: 24,
            y: 24,
        },
    ];
    sim.power_ups.spawn_for_entry(
        &records,
        sim.world.viewport.map_x,
        sim.world.viewport.map_y,
        name_table,
        &sim.item_history,
    );
    let events = tick_with(&mut sim, Buttons::none());
    let totals: Vec<u32> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::ItemCollected { total } => Some(*total),
            _ => None,
        })
        .collect();
    assert_eq!(totals, vec![2]);
    assert_eq!(sim.item_history().len(), 2);
    assert!(sim.player().is_some_and(|player| {
        player.abilities.has(AbilitySet::BOMBS) && player.abilities.has(AbilitySet::MORPH_BALL)
    }));
    assert!(sim.power_up_slots().iter().all(|slot| slot.kind.is_none()));
    assert_eq!(
        sim.pickups().power_up_delay(),
        0,
        "Sim 应在 PowerUps 相位后消费 PowerUpDelayFlag"
    );
}
#[test]
fn drawn_items_persist_through_pickup_wait_timer_freeze() {
    let mut sim = ready_game_core();
    // 放一个 MorphBall 在玩家脚下：本拍 `UpdateAllPowerUps 07:DB37` 先写 OAM 再判拾取清槽。
    let row = (24u8 & 248) >> 3;
    let column = 24u8 >> 3;
    let cell = usize::from(row) * usize::from(sim.room.layout.columns) + usize::from(column);
    sim.room.layout.cells[cell].passable = true;
    let mut player = Player::new_ready();
    player.position = Position { x: 24, y: 24 };
    sim.player = Some(player);
    let name_table = (sim.world.scroll.display_page ^ sim.world.viewport.direction.code()) & 1;
    sim.power_ups = PickupSystem::new();
    let records = [crate::room::RoomPowerUpRecord {
        kind: ItemKind::MorphBall,
        map_x: sim.world.viewport.map_x,
        map_y: sim.world.viewport.map_y,
        x: 24,
        y: 24,
    }];
    sim.power_ups.spawn_for_entry(
        &records,
        sim.world.viewport.map_x,
        sim.world.viewport.map_y,
        name_table,
        &sim.item_history,
    );
    let draw_fc = sim.enemy_frame_count;
    let _ = tick_with(&mut sim, Buttons::none());
    // 拾取拍：槽已清、WaitTimer 已启动，但 OAM 阴影保留本拍绘制（球在拾取拍仍显示）。
    assert!(sim.power_up_slots().iter().all(|slot| slot.kind.is_none()));
    assert_eq!(sim.drawn_items()[0].kind, Some(ItemKind::MorphBall));
    assert_eq!(sim.drawn_frame_count(), draw_fc);
    assert!(sim.wait_timer().is_some(), "PowerUpDelayFlag 应进入 WaitTimer");
    // 冻结拍：OAM 阴影槽与绘制拍 FC 保持，FrameCount 仍递增（旧主循环 inc 语义）。
    // 即使当前房间布局在冻结期变为实心（如载房切图），快照也不得被重新裁剪。
    sim.room.layout.cells[cell].passable = false;
    let enemy_fc = sim.enemy_frame_count;
    for _ in 0..20 {
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.drawn_items()[0].kind, Some(ItemKind::MorphBall));
        assert_eq!(sim.drawn_frame_count(), draw_fc);
    }
    assert_eq!(sim.enemy_frame_count, enemy_fc.wrapping_add(20));
    // WaitTimer 结束拍仍冻结；下一拍 UpdateWorld 重写 OAM 才清球、FC 快照追上。
    let mut guard = 0;
    while sim.wait_timer().is_some() {
        let _ = tick_with(&mut sim, Buttons::none());
        guard += 1;
        assert!(guard < 400, "WaitTimer 应在 24×10 拍内结束");
        assert_eq!(sim.drawn_items()[0].kind, Some(ItemKind::MorphBall));
    }
    assert_eq!(sim.drawn_items()[0].kind, Some(ItemKind::MorphBall));
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.drawn_items()[0].kind, None);
    assert_eq!(sim.drawn_frame_count(), sim.enemy_frame_count.wrapping_sub(1));
}
#[test]
fn task5_bridge_application_and_boss_respawn_gate() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.player = Some(Player::new_ready());
    sim.world.area = AreaId::from_raw(0);
    sim.room = RoomState::load(0, 43, 0, 0, crate::ScrollDirection::Left).expect("Room2B");
    sim.world.room = Some(crate::RoomKey::new(sim.world.area, 43));
    sim.doors = DoorSystem::new_with_history(
        &sim.room.doors,
        sim.room.active_page(),
        sim.world.viewport.map_x,
        sim.world.viewport.map_y,
        &sim.item_history,
    );
    sim.progress.record_boss_defeated(crate::StatueKind::Kraid);
    sim.progress.record_boss_defeated(crate::StatueKind::Ridley);
    sim.progress.mark_raised(crate::StatueKind::Kraid);
    sim.progress.mark_raised(crate::StatueKind::Ridley);
    sim.statues.load(
        &sim.room.statues,
        &mut sim.progress,
        sim.world.scroll.display_page,
        sim.world.viewport.direction,
    );
    let _ = tick_with(&mut sim, Buttons::none());
    assert!(sim.progress().bridge_spawned());
    assert_eq!(sim.statues().status(), 3);
    // 桥不在生成拍立即铺实心：NES `UpdateAllStatues_Bridge 07:DADA` 只占 8 个
    // routine=3 的 TileBlast 槽（routine 3/type 4/delay=y*2），之后逐块复原
    // （`UpdateAllTileBlasts 07:FE1B`）写 row16..17 cols10..25。
    assert!(sim.room.layout.is_passable(10, 16));
    assert!(sim.room.layout.is_passable(25, 16));
    let mut bridge_guard = 0;
    while sim.room.layout.is_passable(25, 16) {
        let _ = tick_with(&mut sim, Buttons::none());
        bridge_guard += 1;
        assert!(bridge_guard < 400, "桥应在 TileBlast 复原后铺满");
    }
    for column in 10..=25u16 {
        assert!(!sim.room.layout.is_passable(column, 16), "col {column}");
        assert!(!sim.room.layout.is_passable(column, 17), "col {column} row17");
    }

    let records = [RoomEnemyRecord {
        slot: 0,
        enemy_type: 2,
        special_attributes: 64,
        y: 24,
        x: 24,
    }];
    let mut defeated = require_sim();
    defeated.world.area = AreaId::from_raw(2);
    defeated.progress.record_boss_defeated(crate::StatueKind::Kraid);
    defeated.load_records_into_pool(&records, &[], true);
    assert_eq!(defeated.enemies.enemies[0].status, 0);
    assert!(!defeated.kraid_ridley_present);
    let mut fresh = require_sim();
    fresh.world.area = AreaId::from_raw(2);
    fresh.load_records_into_pool(&records, &[], true);
    assert_ne!(fresh.enemies.enemies[0].status, 0);
    assert!(fresh.kraid_ridley_present);
}
#[test]
fn task5_unmatched_beam_registers_statue_hit() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.player = Some(Player::new_ready());
    sim.world.area = AreaId::from_raw(0);
    sim.room = RoomState::load(0, 43, 0, 0, crate::ScrollDirection::Left).expect("Room2B");
    sim.world.room = Some(crate::RoomKey::new(sim.world.area, 43));
    sim.doors = DoorSystem::new_with_history(
        &sim.room.doors,
        sim.room.active_page(),
        sim.world.viewport.map_x,
        sim.world.viewport.map_y,
        &sim.item_history,
    );
    sim.progress.record_boss_defeated(crate::StatueKind::Kraid);
    sim.statues.load(
        &sim.room.statues,
        &mut sim.progress,
        sim.world.scroll.display_page,
        sim.world.viewport.direction,
    );
    let (col, row) = (20usize, 10usize);
    let index = row * usize::from(sim.room.layout.columns) + col;
    sim.room.layout.cells[index].tile.tile = 78;
    sim.room.layout.cells[index].passable = false;
    let mut projectile = Projectile::empty();
    projectile.state = ProjectileState::NormalBeam;
    projectile.position = Position {
        x: (col as i32) * 8,
        y: (row as i32) * 8,
    };
    projectile.on_screen = true;
    sim.weapons.projectiles[0] = projectile;
    let _ = tick_with(&mut sim, Buttons::none());
    let kraid = sim
        .statues()
        .slot(crate::StatueKind::Kraid)
        .expect("Kraid statue active");
    assert_eq!(kraid.y, 95, "unmatched beam should consume as one statue hit");
    assert_eq!(kraid.is_hit, 0, "StartRaising clears is_hit every exit");
    // N6 回归：显示页切换不应重新 load 雕像（否则抬升中的 y/is_hit 丢）。
    sim.player.as_mut().expect("player").position.x = 300;
    let scroll = sim.player.as_ref().expect("player").scroll_state().clone();
    sim.apply_scroll_after_tick(scroll, false);
    let kraid = sim
        .statues()
        .slot(crate::StatueKind::Kraid)
        .expect("Kraid statue active");
    assert_eq!(kraid.y, 95, "page activation must not reload statues");
}

#[test]
fn task6_energy_tank_history_and_progress_survive_area_switch() {
    let mut sim = require_sim();
    let mut player = Player::new_ready();
    player.set_abilities(AbilitySet::BOMBS.union(AbilitySet::LONG_BEAM));
    player.set_energy_tank_count(2);
    sim.player = Some(player);
    sim.item_history.push(crate::ItemId::new(ItemKind::Bombs, 1, 2));
    sim.progress.record_boss_defeated(StatueKind::Kraid);
    sim.progress.mark_raised(StatueKind::Kraid);

    sim.switch_area(AreaId::from_raw(1));

    assert_eq!(sim.world().area, AreaId::from_raw(1));
    assert_eq!(sim.energy_tank_count(), 2);
    assert_eq!(sim.item_history().len(), 1);
    assert!(sim
        .player()
        .is_some_and(|player| player.abilities.has(AbilitySet::BOMBS.union(AbilitySet::LONG_BEAM))));
    assert!(sim.progress().is_raised(StatueKind::Kraid));
}

#[test]
fn task6_new_game_reset_clears_progress_history_tanks_and_delay() {
    let mut sim = require_sim();
    let mut player = Player::new_ready();
    player.collect_energy_tank();
    assert_eq!(player.energy_tank_count(), 1);
    sim.player = Some(player);
    assert_eq!(sim.energy_tank_count(), 1);
    sim.item_history.push(crate::ItemId::new(ItemKind::Bombs, 1, 2));
    sim.progress.record_boss_defeated(StatueKind::Kraid);
    sim.enemies.mini_boss_kill_delay = 2;

    sim.pending_mode_switch = true;
    let events = tick_with(&mut sim, Buttons::none());

    assert_eq!(sim.mode(), Mode::Game);
    assert!(events
        .iter()
        .any(|event| matches!(event, GameEvent::GameModeChanged { .. })));
    assert_eq!(sim.energy_tank_count(), 0);
    assert_eq!(sim.item_history().len(), 0);
    assert!(!sim.progress().is_defeated(StatueKind::Kraid));
    assert_eq!(sim.mini_boss_kill_delay(), 0);
    assert!(sim.player().is_none());
}

#[test]
fn task6_normal_tick_steps_rng_once() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.room_load_window = None;
    sim.enemy_clock_boot_frames = 0;
    sim.player = Some(Player::new_ready());
    let before = (sim.rng.random_number_1, sim.rng.random_number_2);

    let _ = tick_with(&mut sim, Buttons::none());

    assert_eq!(
        (sim.rng.random_number_1, sim.rng.random_number_2),
        (before.0.wrapping_add(25), before.1.wrapping_add(95))
    );
}

#[test]
fn task6_item_room_music_clears_when_entering_finishes() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 1;
    sim.player = None;
    sim.power_ups.set_item_room_music(1);

    let _ = tick_with(&mut sim, Buttons::none());

    assert_eq!(sim.entering_remaining, 0);
    assert_eq!(sim.pickups().item_room_music(), 0);
}

#[test]
fn vertical_scroll_preload_covers_multi_pixel_speed_window() {
    let mut sim = ready_game_core();
    let cell = (0..31u8)
        .flat_map(|y| (0..32u8).map(move |x| (x, y)))
        .find(|&(x, y)| {
            crate::world::world_room_number(x, y).is_some() && crate::world::world_room_number(x, y + 1).is_some()
        })
        .expect("世界图应有带下方邻房的格子");
    {
        let player = sim.player.as_mut().expect("玩家");
        let mut state = player.scroll_state().clone();
        state.viewport.map_x = cell.0;
        state.viewport.map_y = cell.1;
        state.viewport.direction = crate::ScrollDirection::Down;
        state.viewport.scroll_y = 0;
        player.set_scroll_state(state);
        player.position.y = 125; // scr_y=125，距 Down 阈值 132 还有 7 像素
    }
    let (_, down) = vertical_scroll_preload_layouts(sim.world.area.raw(), sim.player().unwrap().scroll_state(), 125);
    assert!(down.is_none(), "超过 6 像素提前量不预加载");
    {
        let player = sim.player.as_mut().expect("玩家");
        player.position.y = 126; // scr_y=126，速度 2 可在同 tick 内跨过 132
    }
    let (_, down) = vertical_scroll_preload_layouts(sim.world.area.raw(), sim.player().unwrap().scroll_state(), 126);
    assert!(down.is_some(), "6 像素提前量内应预加载下邻房布局");
}

#[test]
fn task3_delay_flags_start_wait_timer_and_freeze_world() {
    let mut sim = ready_game_core();
    // 旧 UpdateTimer：Timer3 在全局 TimerDelay 归零重载（0→9）的拍递减。
    // 本测试直接设定起始相位为 7，使 WaitTimer 启动后 timer_delay==6，
    // 与 FCEUX 100% TAS f685 拾取时的共享时基一致。
    sim.timer_delay = 7;
    sim.enemies.mini_boss_kill_delay = 2;
    sim.power_ups.force_power_up_delay(1);
    let held_right = Buttons {
        right: true,
        ..Buttons::none()
    };
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.timer_delay, 6);
    let timer = sim.wait_timer().expect("延时旗应启动 WaitTimer");
    assert_eq!(timer.frames_remaining, 24);
    assert_eq!(timer.next, MainStage::GameEngine);
    assert_eq!(sim.enemies.mini_boss_kill_delay, 0);
    assert_eq!(sim.pickups().power_up_delay(), 0);

    let x = sim.player().expect("玩家").position.x;
    let rng_before = (sim.rng.random_number_1, sim.rng.random_number_2);
    let tick_before = sim.tick_count();
    let frame_before = sim.enemy_frame_count;
    // 起始 timer_delay=6：第 7 拍才发生第一次 Timer3 递减（24→23）；
    // 24 次递减中最后一次在第 7 + 23*10 = 237 拍，届时 WaitTimer 归零。
    for _ in 0..236 {
        let _ = tick_with(&mut sim, held_right);
    }
    assert_eq!(sim.player().expect("玩家").position.x, x, "等待期间世界冻结");
    assert_eq!(sim.tick_count(), tick_before + 236);
    assert_eq!(sim.enemy_frame_count, frame_before.wrapping_add(236));
    assert_eq!(
        (sim.rng.random_number_1, sim.rng.random_number_2),
        (
            rng_before.0.wrapping_add(236u8.wrapping_mul(25)),
            rng_before.1.wrapping_add(236u8.wrapping_mul(95))
        )
    );
    assert_eq!(sim.wait_timer().expect("尚未结束").frames_remaining, 1);
    let _ = tick_with(&mut sim, held_right);
    assert!(sim.wait_timer().is_none());
    assert_eq!(sim.player().expect("玩家").position.x, x, "Timer3 归零该拍仍冻结");
    let _ = tick_with(&mut sim, held_right);
    assert_ne!(
        sim.player().expect("玩家").action,
        PlayerAction::Standing,
        "下一拍恢复 GameEngine"
    );
    for _ in 0..8 {
        let _ = tick_with(&mut sim, held_right);
    }
    assert!(sim.player().expect("玩家").position.x > x, "恢复后正常移动");
}

#[test]
fn task3_death_waits_40_frames_then_prepares_game_over_with_password_screen() {
    let mut sim = ready_game_core();
    let player = sim.player.as_mut().expect("玩家");
    let events = player.apply_damage(
        768,
        DamageSource::SkreeProjectile {
            same_column: false,
            from_left: true,
        },
    );
    assert!(events.contains(&PlayerEvent::Died));
    // Dead 49 tick 后切 Exploding（本场景；受击 i-frame 偶帧闪烁 → 25 个可见爆炸帧
    // 需 48/49 tick，随死期 FrameCount 相位而定）。
    for _ in 0..48 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.player().expect("玩家").action, PlayerAction::Exploding);
    for _ in 0..39 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    let events = tick_with(&mut sim, Buttons::none());
    assert_eq!(events.iter().filter(|e| matches!(e, GameEvent::PlayerDied)).count(), 0);
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.wait_timer().expect("死亡等待").frames_remaining, 4);
    assert_eq!(sim.wait_timer().expect("死亡等待").next, MainStage::PrepareGameOver);
    // Timer3 由全局 TimerDelay 相位驱动：首个递减发生在 $29 归零后的
    // 重载拍（原 UpdateTimer 语义），之后每 10 帧一次。
    let first_decrement = if sim.timer_delay == 0 {
        1
    } else {
        sim.timer_delay as usize + 1
    };
    for _ in 0..(first_decrement + 30 - 1) {
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.mode(), Mode::Game);
        assert!(sim.wait_timer().is_some());
    }
    // WaitTimer 到期拍：只写 MainRoutine=PrepareGameOver，仍在 Game。
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Game);
    assert!(sim.wait_timer().is_none());
    assert!(sim.pending_prepare_game_over);
    // PrepareGameOver 拍：TitleRoutine=$1C 可与 GameMode=game 共存一拍。
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.title_routine(), 28);
    // CheckBankSwitch 拍：切标题轴，标题轴执行 GameOver 例程 → $19(25)。
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Title);
    assert_eq!(sim.title_routine(), 25);
    for _ in 0..160 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.title_routine(), 26, "160 帧后进入 WaitForStart");
}

#[test]
fn task3_mother_brain_status_0a_skips_40_frame_death_wait() {
    let mut sim = ready_game_core();
    sim.mother_brain_status = 10;
    let player = sim.player.as_mut().expect("玩家");
    let _ = player.apply_damage(
        768,
        DamageSource::SkreeProjectile {
            same_column: false,
            from_left: true,
        },
    );
    // Dead 49 tick 后切 Exploding（本场景；受击 i-frame 偶帧闪烁 → 25 个可见爆炸帧
    // 需 48/49 tick，随死期 FrameCount 相位而定）。
    for _ in 0..48 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.player().expect("玩家").action, PlayerAction::Exploding);
    for _ in 0..39 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    // 死亡完成拍（D）：直接队列 PrepareGameOver，不启动 40 帧 WaitTimer。
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Game);
    assert!(sim.wait_timer().is_none());
    assert!(sim.pending_prepare_game_over);
    // D+1 PrepareGameOver：routine=28，仍 GameMode=game。
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.title_routine(), 28);
    // D+2 CheckBankSwitch：切标题轴并执行 GameOver→$19。
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Title);
    assert_eq!(sim.title_routine(), 25);
}

#[test]
fn task3_pause_freezes_world_and_resumes_same_tick_on_start_edge() {
    let mut sim = ready_game_core();
    let start = Buttons {
        start: true,
        ..Buttons::none()
    };
    let _ = tick_with(&mut sim, start);
    assert!(sim.paused());
    let x = sim.player().expect("玩家").position.x;
    let rng_before = (sim.rng.random_number_1, sim.rng.random_number_2);
    let tick_before = sim.tick_count();
    let _ = tick_with(&mut sim, Buttons::none());
    for _ in 0..4 {
        let _ = tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
    }
    assert_eq!(sim.player().expect("玩家").position.x, x);
    assert_eq!(sim.tick_count(), tick_before + 5);
    assert_eq!(sim.rng.random_number_1, rng_before.0.wrapping_add(5 * 25));
    let _ = tick_with(
        &mut sim,
        Buttons {
            start: true,
            right: true,
            ..Buttons::none()
        },
    );
    assert!(!sim.paused());
    assert_ne!(
        sim.player().expect("玩家").action,
        PlayerAction::Standing,
        "恢复同帧执行 GameEngine"
    );
    for _ in 0..8 {
        let _ = tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
    }
    assert!(sim.player().expect("玩家").position.x > x);
}

#[test]
fn task3_pause_go_password_requires_second_controller_combo_and_ff_end_timer() {
    let mut sim = ready_game_core();
    let _ = tick_with(
        &mut sim,
        Buttons {
            start: true,
            ..Buttons::none()
        },
    );
    assert!(sim.paused());
    sim.end_timer_high_byte = 254;
    let p2_combo = InputFrame {
        held: Buttons::none(),
        player2: Buttons {
            jump: true,
            up: true,
            ..Buttons::none()
        },
    };
    let _ = sim.tick(&p2_combo);
    assert!(sim.paused());
    assert!(!sim.pending_go_password);
    sim.end_timer_high_byte = 255;
    let _ = sim.tick(&p2_combo);
    assert!(!sim.paused());
    assert!(sim.pending_go_password);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(
        sim.title_routine(),
        25,
        "GoPassword 拍 TitleRoutine=$19 与 GameMode=game 共存"
    );
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.mode(), Mode::Title);
    assert_eq!(
        sim.title_routine(),
        26,
        "GoPassword 不设 Timer3，直接密码展示后 WaitForStart"
    );
}

#[test]
fn task3_wait_timer_ignores_pause_and_go_password_inputs() {
    let mut sim = ready_game_core();
    sim.enemies.mini_boss_kill_delay = 1;
    let _ = tick_with(&mut sim, Buttons::none());
    assert!(sim.wait_timer().is_some());
    let _ = tick_with(
        &mut sim,
        Buttons {
            start: true,
            ..Buttons::none()
        },
    );
    assert!(!sim.paused());
    assert!(sim.wait_timer().is_some());
    let input = InputFrame {
        held: Buttons {
            start: true,
            ..Buttons::none()
        },
        player2: Buttons {
            jump: true,
            up: true,
            ..Buttons::none()
        },
    };
    let _ = sim.tick(&input);
    assert!(!sim.pending_go_password);
    assert_eq!(sim.mode(), Mode::Game);
}
#[test]
fn task3_password_submitted_internal_event_follows_title_routine_rule() {
    let mut sim = require_sim();
    sim.prev_title_routine = 25;
    sim.mode = Mode::Title;
    sim.flow.set_service_phase(TitlePhase::EnterPassword);
    let mut events = Vec::new();
    sim.record_password_submission(&mut events);
    assert_eq!(events, vec![GameEvent::PasswordSubmitted { accepted: false }]);

    let mut sim = require_sim();
    sim.prev_title_routine = 25;
    sim.mode = Mode::Game;
    sim.flow.set_service_phase(TitlePhase::WaitForStart);
    let mut events = Vec::new();
    sim.record_password_submission(&mut events);
    assert_eq!(events, vec![GameEvent::PasswordSubmitted { accepted: true }]);
}
#[test]
fn task5_escape_invulnerability_blocks_player_damage() {
    let mut sim = ready_game_core();
    sim.tourian.end_timer_high = 153;
    sim.sync_player_story_invulnerability();
    let health_before = sim.player().expect("玩家").health;
    assert!(sim.player().expect("玩家").story_invulnerable);
    let events = sim.player_mut().expect("玩家").apply_damage(
        MOTHER_BRAIN_CONTACT_DAMAGE,
        DamageSource::SkreeProjectile {
            same_column: false,
            from_left: true,
        },
    );
    assert!(events.is_empty());
    assert_eq!(sim.player().expect("玩家").health, health_before);
}

#[test]
fn task5_reload_preserves_global_timer_and_reset_clears_it() {
    let mut sim = ready_game_core();
    sim.tourian.end_timer_low = 18;
    sim.tourian.end_timer_high = 52;
    sim.reload_tourian_for_room();
    assert_eq!(sim.tourian.end_timer_low, 18);
    assert_eq!(sim.tourian.end_timer_high, 52);
    sim.reset_new_game_world();
    assert_eq!(sim.tourian.end_timer_low, 0);
    assert_eq!(sim.tourian.end_timer_high, END_TIMER_INACTIVE_HIGH);
}

#[test]
fn task7_samus_init_initializes_end_timer_to_ffff_at_frame_30() {
    // 原版 `SamusInit`（`07:C8D1`，`stx EndTimer; stx EndTimer+1`）在首房
    // 创建玩家（f30）时写 $010A/$010B=FF。100% TAS 输入首帧软复位、
    // f9/f18 START 进游戏（`movies/lordtom-metroid-100p.inputlog`）。
    let mut sim = require_sim();
    let mut observed = Vec::new();
    for frame in 1..=30u32 {
        let held = if frame == 9 || frame == 18 {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        tick_with(&mut sim, held);
        observed.push(sim.end_timer());
    }
    // f1–f29 属 warm-up（现代复位后为 65280，原版 0/0；不参与比较），
    // 只断言 SamusInit 当帧 f30 起为 u16::MAX。
    assert_eq!(observed[29], u16::MAX, "f30 SamusInit 后 end_timer 应为 u16::MAX");
    assert_eq!(sim.end_timer(), u16::MAX);
}

#[test]
fn task5_force_explosion_death_skips_dead_wait() {
    let mut sim = ready_game_core();
    let player = sim.player_mut().expect("玩家");
    let events = player.force_explosion_death();
    assert_eq!(player.action, PlayerAction::Exploding);
    assert_eq!(player.health.energy, 0);
    assert!(events.contains(&PlayerEvent::Died));
}

#[test]
fn task5_sim_routes_tourian_weapon_hits_to_mother_brain() {
    let mut sim = ready_game_core();
    sim.world.area = AreaId::from_raw(3);
    sim.tourian.mother_brain_status = 1;
    sim.tourian.mother_brain_qty_hits = 0;
    sim.weapons
        .tourian_hits
        .push(TourianWeaponHit::MotherBrain(Position { x: 100, y: 128 }));
    sim.apply_tourian_weapon_hits();
    // 武器命中只置受击旗；Idle 状态（update）消费后才累计并进入 Hurt。
    assert_eq!(sim.tourian.mother_brain_is_hit, 1);
    assert_eq!(sim.tourian.mother_brain_qty_hits, 0);
    sim.tourian
        .update_with_context(&mut sim.enemies, &mut sim.item_history, TourianContext::default());
    assert_eq!(sim.tourian.mother_brain_qty_hits, 1);
    assert_eq!(sim.tourian.mother_brain_status, 2);
}

#[test]
fn task7_contract_accessors_project_progress_tourian_and_end_timer() {
    let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
    sim.progress.restore_statuses(129, 66);
    assert!(sim.progress.spawn_bridge());
    sim.tourian.mother_brain_status = 10;
    sim.tourian.end_timer_low = 52;
    sim.tourian.end_timer_high = 18;
    sim.sync_tourian_projection(true);
    assert_eq!(sim.kraid_status(), 129);
    assert_eq!(sim.ridley_status(), 66);
    assert!(sim.bridge_spawned());
    assert_eq!(sim.mother_brain_status(), 10);
    assert_eq!(sim.end_timer(), 4660);
}

#[test]
fn task4_sound_engine_ticks_each_frame_and_resets() {
    let mut sim = require_sim();
    let none = InputFrame {
        held: Buttons::none(),
        player2: Buttons::none(),
    };
    assert!(sim.sound_frame().is_none());
    let _ = sim.tick(&none);
    let first = sim.sound_frame().expect("每帧应有 SoundFrame").clone();
    assert_eq!(first.writes.first(), Some(&crate::sound::ToneWrite::FrameCounter(192)));
    assert!(sim.take_sound_frame().is_some());
    assert!(sim.sound_frame().is_none());
    sim.submit_sound(crate::sound::SoundRequest::SfxInit {
        channel: crate::sound::SfxChannel::Lead1,
        id: crate::sound::SfxId::SamusJump,
    });
    let _ = sim.tick(&none);
    assert_eq!(sim.sfx_used(), [1, 0, 0]);
    sim.reset_new_game_world();
    assert!(sim.sound_frame().is_none());
    assert_eq!(sim.sfx_used(), [0, 0, 0]);
}

#[test]
fn task6_title_intro_background_requests_intro_music_once() {
    let mut sim = require_sim();
    let mut intro_frames = Vec::new();
    for frame in 1..=20u32 {
        if music_started_on(&mut sim, Buttons::none()) == Some(MusicId::Intro) {
            intro_frames.push(frame);
        }
    }
    assert_eq!(intro_frames, vec![15], "旧 IntroBackground 首拍请求 Intro 曲");
}

#[test]
fn task6_new_game_plays_fade_in_then_area_music_after_intro_lock() {
    let mut sim = require_sim();
    let mut fade_in_frame = None;
    let mut brinstar_frame = None;
    for frame in 1..=802u32 {
        if let Some(started) = music_started_on(&mut sim, case_001_held(frame)) {
            match started {
                MusicId::FadeIn => fade_in_frame = Some(frame),
                MusicId::Brinstar => brinstar_frame = Some(frame),
                _ => {}
            }
        }
    }
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(fade_in_frame, Some(362), "SamusInit 开场曲");
    assert_eq!(brinstar_frame, Some(801), "SamusIntro 淡入完 StartMusic 区乐");
}

#[test]
fn task6_item_room_music_update_and_door_completion() {
    let mut sim = ready_game_core();
    let item_room = crate::content::installed_area_definition(sim.world.area.raw())
        .expect("area definition")
        .item_rooms
        .into_iter()
        .find(|room| *room != 255)
        .expect("Brinstar 至少有一个物品房号");
    sim.update_item_room_music_for_room(item_room);
    assert_eq!(sim.pickups().item_room_music(), 1);
    sim.update_item_room_music_for_room(0);
    assert_eq!(sim.pickups().item_room_music(), 128, "非物品房置 128 待回区乐");

    sim.finish_door_music();
    assert_eq!(sim.power_ups.item_room_music(), 0, "StartMusic 后清 128");
    assert_eq!(sim.sound.music_init_flags & 1, 1, "回区乐 Brinstar");

    sim.power_ups.set_item_room_music(1);
    sim.finish_door_music();
    assert_eq!(sim.power_ups.item_room_music(), 129);
    assert_eq!(sim.sound.music_init_flags & 32, 32, "ItemRoom 曲");

    sim.sound.music_init_flags = 0;
    sim.kraid_ridley_present = true;
    sim.finish_door_music();
    assert_eq!(sim.sound.music_init_flags & 64, 64, "Tourian 曲");
    assert_eq!(sim.pickups().item_room_music(), 128);
    assert!(!sim.kraid_ridley_present);
}

#[test]
fn task6_elevator_upward_forces_item_room_music_quirk() {
    let mut sim = ready_game_core();
    sim.power_ups.set_item_room_music(0);
    sim.start_music(true);
    assert_eq!(sim.power_ups.item_room_music(), 129);
    assert_eq!(sim.sound.music_init_flags & 32, 32, "上行电梯请求 ItemRoom");
    sim.sound.music_init_flags = 0;
    sim.start_music(false);
    assert_eq!(sim.sound.music_init_flags & 1, 1, "129 状态回区乐");
}

#[test]
fn task6_power_up_music_and_wait_timer_restores_area_music() {
    let mut sim = ready_game_core();
    sim.enemies.mini_boss_kill_delay = 2;
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(
        sim.sound_frame().and_then(|frame| frame.music_started),
        Some(MusicId::PowerUp)
    );
    assert_eq!(sim.wait_timer().expect("PowerUp 延时").frames_remaining, 24);
    let mut restored = false;
    for _ in 0..241 {
        let _ = tick_with(&mut sim, Buttons::none());
        if sim.sound_frame().and_then(|frame| frame.music_started) == Some(MusicId::Brinstar) {
            restored = true;
        }
    }
    assert!(restored, "WaitTimer 240 结束恢复区乐");
}

#[test]
fn task6_death_and_pause_submit_silence_and_pause_music() {
    let mut sim = ready_game_core();
    let start = Buttons {
        start: true,
        ..Buttons::none()
    };
    let _ = tick_with(&mut sim, start);
    assert!(sim.paused());
    assert!(sim.sound.pause_active, "进入 PauseMode 提交 Pause(true)");
    let _ = tick_with(&mut sim, Buttons::none());
    let frame = sim.sound_frame().expect("声音输出");
    assert!(!frame.writes.is_empty(), "暂停帧有平台写流");
    let _ = tick_with(&mut sim, start);
    assert!(!sim.paused());
    assert!(!sim.sound.pause_active, "恢复提交 Pause(false)");

    let mut dead = ready_game_core();
    let player = dead.player.as_mut().expect("玩家");
    let _ = player.apply_damage(
        768,
        DamageSource::SkreeProjectile {
            same_column: false,
            from_left: true,
        },
    );
    // Dead 49 tick（本场景；受击 i-frame 偶帧闪烁 → 48/49 tick 随死期相位）+ Exploding 40 tick 后请求 GameOver。
    for _ in 0..89 {
        let _ = tick_with(&mut dead, Buttons::none());
    }
    let frame = dead.sound_frame().expect("声音输出");
    assert!(
        frame.writes.contains(&crate::sound::ToneWrite::Lead1Control(16)) || dead.sound.music_cont_flags == 0,
        "Dead2 Silence 清空声音"
    );
}

#[test]
fn task6_ending_requests_end_music() {
    let mut sim = ready_game_core();
    sim.pending_ending_switch = true;
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.mode(), Mode::Ending);
    assert_eq!(
        sim.sound_frame().and_then(|frame| frame.music_started),
        Some(MusicId::End)
    );
}

#[test]
fn task6_switch_area_requests_target_area_music() {
    let mut sim = ready_game_core();
    sim.switch_area(AreaId::from_raw(2));
    assert_eq!(sim.world.area.raw(), 2);
    assert_eq!(sim.sound.music_init_flags & 16, 16, "Kraid 区乐 flag 16");
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(
        sim.sound_frame().and_then(|frame| frame.music_started),
        Some(MusicId::Kraid)
    );
}

#[test]
fn task6_password_restore_clears_sound_and_restarts_area_music() {
    let mut sim = ready_game_core();
    let restore = crate::password::restore_from_password(&PasswordData::default());
    sim.power_ups.set_item_room_music(129);
    sim.apply_password_world_restore(&restore);
    assert!(sim.sound_frame().is_none(), "密码恢复重置声音引擎输出");
    assert_eq!(sim.sound.music_init_flags, 0);
    assert_eq!(sim.pickups().item_room_music(), 0);
    sim.restored_player = Some(restore);
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.player = None;
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(
        sim.sound_frame().and_then(|frame| frame.music_started),
        Some(MusicId::FadeIn),
        "恢复后 SamusInit 重播开场曲"
    );
    let mut area_music = None;
    for _ in 0..441 {
        let _ = tick_with(&mut sim, Buttons::none());
        if let Some(started) = sim.sound_frame().and_then(|frame| frame.music_started) {
            area_music = Some(started);
        }
    }
    assert_eq!(area_music, Some(MusicId::Brinstar), "开场锁结束后恢复区乐");
}

#[test]
fn task3_start_and_joy2_combo_same_tick_enters_go_password() {
    let mut sim = ready_game_core();
    let input = InputFrame {
        held: Buttons {
            start: true,
            ..Buttons::none()
        },
        player2: Buttons {
            jump: true,
            up: true,
            ..Buttons::none()
        },
    };
    let _ = sim.tick(&input);
    assert!(!sim.paused());
    assert!(sim.pending_go_password);
    assert_eq!(sim.mode(), Mode::Game);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.title_routine(), 25);
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events.contains(&GameEvent::GameModeChanged { mode: Mode::Title }));
    assert_eq!(sim.title_routine(), 26);
}

#[test]
fn task5_player_event_sfx_mapping_covers_beams_and_survival() {
    use crate::sound::SfxId;
    let none = AbilitySet::empty();
    assert!(player_event_sfx(PlayerEvent::Jumped, none).is_empty());
    assert!(player_event_sfx(PlayerEvent::Jumped, AbilitySet::SCREW_ATTACK).is_empty());
    assert_eq!(
        player_event_sfx(PlayerEvent::BeamFired, none),
        vec![SfxId::ShortRangeShot]
    );
    assert_eq!(
        player_event_sfx(PlayerEvent::BeamFired, AbilitySet::LONG_BEAM),
        vec![SfxId::LongRangeShot]
    );
    assert_eq!(
        player_event_sfx(PlayerEvent::BeamFired, AbilitySet::ICE_BEAM),
        vec![SfxId::IceBeam]
    );
    assert_eq!(
        player_event_sfx(
            PlayerEvent::BeamFired,
            AbilitySet::WAVE_BEAM.union(AbilitySet::ICE_BEAM)
        ),
        vec![SfxId::IceBeam]
    );
    assert_eq!(
        player_event_sfx(PlayerEvent::MissileFired, none),
        vec![SfxId::MissileLaunch]
    );
    assert_eq!(
        player_event_sfx(PlayerEvent::BombPlaced, none),
        vec![SfxId::BombLaunch1]
    );
    assert_eq!(
        player_event_sfx(
            PlayerEvent::Damaged {
                health: crate::player::Health { energy: 1 }
            },
            none
        ),
        vec![SfxId::SamusHit]
    );
    assert_eq!(player_event_sfx(PlayerEvent::Died, none), vec![SfxId::SamusDie]);
    assert!(player_event_sfx(PlayerEvent::Shot, none).is_empty());
}

#[test]
fn task5_player_jump_shoot_and_walk_route_semantic_sfx() {
    let mut sim = ready_game_core();
    let events = tick_with(
        &mut sim,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert!(events.contains(&GameEvent::PlayerJumped));
    assert!(active_sfx_ids(&sim).contains(&SfxId::SamusJump));

    let mut sim = ready_game_core();
    let events = tick_with(
        &mut sim,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert!(events.iter().any(|event| matches!(event, GameEvent::PlayerBeamFired)));
    assert!(active_sfx_ids(&sim).contains(&SfxId::ShortRangeShot));

    let mut sim = ready_game_core();
    let mut walk_fired = false;
    for _ in 0..32 {
        tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
        if active_sfx_ids(&sim).contains(&SfxId::SamusWalk) {
            walk_fired = true;
            break;
        }
    }
    assert!(walk_fired, "Running 应触发 SamusWalk 节拍");
}

#[test]
fn task5_running_turn_reloads_walk_delay_and_landing_plays_footstep() {
    let mut sim = ready_game_core();
    for _ in 0..8 {
        tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
    }
    assert_eq!(sim.player().expect("玩家").action, PlayerAction::Running);
    tick_with(
        &mut sim,
        Buttons {
            left: true,
            ..Buttons::none()
        },
    );
    assert_eq!(
        sim.player().expect("玩家").walk_sound_delay(),
        9,
        "Running 中转身 SetSamusRun 应重载延迟 9"
    );

    let mut sim = ready_game_core();
    tick_with(
        &mut sim,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    let mut landed = false;
    let mut footstep = false;
    for _ in 0..120 {
        tick_with(&mut sim, Buttons::none());
        if sim.player().expect("玩家").action == PlayerAction::Standing {
            landed = true;
            footstep = active_sfx_ids(&sim).contains(&SfxId::SamusWalk);
            break;
        }
    }
    assert!(landed);
    assert!(footstep, "落地 SetSamusStand 应触发 SamusWalk 脚步音");
}

#[test]
fn task5_running_jump_plays_screw_attack_but_standing_jump_does_not() {
    let mut sim = ready_game_core();
    sim.player_mut().expect("玩家").abilities = sim.player().expect("玩家").abilities.with(AbilitySet::SCREW_ATTACK);
    let events = tick_with(
        &mut sim,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert!(events.contains(&GameEvent::PlayerJumped));
    let active = active_sfx_ids(&sim);
    assert!(active.contains(&SfxId::SamusJump));
    assert!(
        !active.contains(&SfxId::ScrewAttack),
        "站立跳 status=sa_Jump 不满足旧 status==sa_Run 条件"
    );

    let mut sim = ready_game_core();
    sim.player_mut().expect("玩家").abilities = sim.player().expect("玩家").abilities.with(AbilitySet::SCREW_ATTACK);
    for _ in 0..10 {
        tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
    }
    assert_eq!(sim.player().expect("玩家").action, PlayerAction::Running);
    let _ = tick_with(
        &mut sim,
        Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        },
    );
    let active = active_sfx_ids(&sim);
    assert!(active.contains(&SfxId::ScrewAttack));
    assert!(active.contains(&SfxId::SamusJump));
}

#[test]
fn task5_up_jump_plays_jump_but_not_screw_attack() {
    let mut sim = ready_game_core();
    sim.player_mut().expect("玩家").abilities = sim.player().expect("玩家").abilities.with(AbilitySet::SCREW_ATTACK);
    tick_with(
        &mut sim,
        Buttons {
            up: true,
            ..Buttons::none()
        },
    );
    let _ = tick_with(
        &mut sim,
        Buttons {
            up: true,
            jump: true,
            ..Buttons::none()
        },
    );
    let active = active_sfx_ids(&sim);
    assert!(active.contains(&SfxId::SamusJump));
    assert!(
        !active.contains(&SfxId::ScrewAttack),
        "UP+JUMP status=sa_PntJump 跳过 ScrewAttack"
    );
}

#[test]
fn task5_running_jump_landing_with_direction_plays_walk_footstep() {
    let mut sim = ready_game_core();
    for _ in 0..10 {
        tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
    }
    tick_with(
        &mut sim,
        Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        },
    );
    let mut saw_air = false;
    let mut landed_with_sound = false;
    for _ in 0..240 {
        let was_air = !sim.player().expect("玩家").vertical_accel_zero();
        if was_air {
            saw_air = true;
        }
        tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
        if saw_air && was_air && sim.player().expect("玩家").vertical_accel_zero() {
            landed_with_sound = active_sfx_ids(&sim).contains(&SfxId::SamusWalk);
            break;
        }
    }
    assert!(landed_with_sound, "跑跳带方向落地应无条件播 SamusWalk");
}

#[test]
fn task5_skree_lethal_hit_plays_samus_die_sfx() {
    let mut sim = ready_game_core();
    {
        let player = sim.player_mut().expect("玩家");
        player.health.energy = 40;
        player.invulnerable_frames = 0;
    }
    let px = sim.player().expect("玩家").position.x as u8;
    let py = sim.player().expect("玩家").position.y as u8;
    // 槽 0 速度 (-5,0)，从 x+5 移动到 x 与玩家重叠。
    sim.enemies.skree_projectiles[0] = crate::enemies::state::SkreeProjectileSlot {
        die_delay: 2,
        y: py,
        x: px.wrapping_add(5),
        name_table_page: 0,
    };
    tick_with(&mut sim, Buttons::none());
    assert!(sim.player().expect("玩家").action.is_dead_like());
    let active = active_sfx_ids(&sim);
    assert!(active.contains(&SfxId::SamusDie));
    assert!(
        !active.contains(&SfxId::SamusHit),
        "死亡帧先播 SamusDie，SamusHit 延迟到 T+2"
    );
    tick_with(&mut sim, Buttons::none());
    assert!(!active_sfx_ids(&sim).contains(&SfxId::SamusHit));
    tick_with(&mut sim, Buttons::none());
    assert!(
        active_sfx_ids(&sim).contains(&SfxId::SamusHit),
        "致死 Skree 仍在 T+2 经 CheckHealthStatus 请求 SamusHit"
    );
}

#[test]
fn task7_skree_hit_plays_samus_hit_two_frames_after_damage() {
    let mut sim = ready_game_core();
    {
        let player = sim.player_mut().expect("玩家");
        player.health.energy = 768;
        player.invulnerable_frames = 0;
    }
    let px = sim.player().expect("玩家").position.x as u8;
    let py = sim.player().expect("玩家").position.y as u8;
    sim.enemies.skree_projectiles[0] = crate::enemies::state::SkreeProjectileSlot {
        die_delay: 2,
        y: py,
        x: px.wrapping_add(5),
        name_table_page: 0,
    };
    tick_with(&mut sim, Buttons::none());
    assert!(sim.player().expect("玩家").health.energy < 768);
    assert!(
        !active_sfx_ids(&sim).contains(&SfxId::SamusHit),
        "旧 CheckHealthStatus 在受伤后帧采样，现代与契约同样晚 2 帧"
    );
    tick_with(&mut sim, Buttons::none());
    assert!(!active_sfx_ids(&sim).contains(&SfxId::SamusHit));
    tick_with(&mut sim, Buttons::none());
    assert!(active_sfx_ids(&sim).contains(&SfxId::SamusHit));
}

#[test]
fn task5_low_health_beep_fires_on_sixteen_frame_grid() {
    // 旧 CheckHealthBeep：BCD 能量 < 170（0x0170）；169 触发，170 不触发。
    let mut sim = ready_game_core();
    sim.player_mut().expect("玩家").health.energy = 169;
    let mut beep = false;
    for _ in 0..20 {
        tick_with(&mut sim, Buttons::none());
        if active_sfx_ids(&sim).contains(&SfxId::Beep) {
            beep = true;
            break;
        }
    }
    assert!(beep, "169 能量应在 16 帧网格触发 Beep");

    let mut sim = ready_game_core();
    sim.player_mut().expect("玩家").health.energy = 170;
    let mut beep = false;
    for _ in 0..20 {
        tick_with(&mut sim, Buttons::none());
        if active_sfx_ids(&sim).contains(&SfxId::Beep) {
            beep = true;
            break;
        }
    }
    assert!(!beep, "170 能量不应触发 Beep");
}

#[test]
fn task5_static_tank_pickup_does_not_play_drop_pickup_sfx() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.room_load_window = None;
    let row = (24u8 & 248) >> 3;
    let column = 24u8 >> 3;
    let cell = usize::from(row) * usize::from(sim.room.layout.columns) + usize::from(column);
    sim.room.layout.cells[cell].passable = true;
    let mut player = Player::new_ready();
    player.position = Position { x: 24, y: 24 };
    sim.player = Some(player);
    let name_table = (sim.world.scroll.display_page ^ sim.world.viewport.direction.code()) & 1;
    sim.power_ups = PickupSystem::new();
    let records = [
        crate::room::RoomPowerUpRecord {
            kind: ItemKind::EnergyTank,
            map_x: sim.world.viewport.map_x,
            map_y: sim.world.viewport.map_y,
            x: 24,
            y: 24,
        },
        crate::room::RoomPowerUpRecord {
            kind: ItemKind::MissileTank,
            map_x: sim.world.viewport.map_x,
            map_y: sim.world.viewport.map_y,
            x: 24,
            y: 24,
        },
    ];
    sim.power_ups.spawn_for_entry(
        &records,
        sim.world.viewport.map_x,
        sim.world.viewport.map_y,
        name_table,
        &sim.item_history,
    );
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events
        .iter()
        .any(|event| matches!(event, GameEvent::ItemCollected { total: 2 })));
    let active = active_sfx_ids(&sim);
    assert!(!active.contains(&SfxId::EnergyPickup));
    assert!(!active.contains(&SfxId::MissilePickup));
}

#[test]
fn task5_password_rejected_queues_incorrect_password_sfx() {
    let mut sim = require_sim();
    sim.mode = Mode::Title;
    sim.flow.set_service_phase(TitlePhase::EnterPassword);
    let mut chars = [0u8; 24];
    chars[0] = 1;
    sim.flow.set_password_chars(PasswordChars::new(chars));
    let _ = tick_with(
        &mut sim,
        Buttons {
            start: true,
            ..Buttons::none()
        },
    );
    let _ = tick_with(&mut sim, Buttons::none());
    assert!(
        active_sfx_ids(&sim).contains(&SfxId::IncorrectPasswordLead1),
        "密码拒绝应提交 IncorrectPassword 请求"
    );
}
#[test]
fn task7_reset_soft_and_power_on_restore_boot_state() {
    let mut sim = require_sim();
    let none = InputFrame {
        held: Buttons::none(),
        player2: Buttons::none(),
    };
    let _ = sim.tick(&none);
    assert_eq!(sim.tick_count(), 1);
    sim.nar_active = true;
    sim.samus_age = [1, 2, 3, 4];
    sim.mode = Mode::Game;
    sim.progress.restore_statuses(129, 66);
    sim.pending_samus_hits.push(99);
    sim.submit_sound(SoundRequest::SfxInit {
        channel: crate::sound::SfxChannel::Lead1,
        id: SfxId::SamusJump,
    });
    sim.reset_soft();
    assert_eq!(sim.tick_count(), 0);
    assert_eq!(sim.mode(), Mode::Title);
    assert!(!sim.nar_active);
    assert_eq!(sim.samus_age, [0; 4]);
    assert_eq!(sim.kraid_status(), 0);
    assert_eq!(sim.ridley_status(), 0);
    assert!(sim.pending_samus_hits.is_empty());
    assert!(sim.sound_frame().is_none());
    assert_eq!(sim.sfx_used(), [0, 0, 0]);
    sim.mode = Mode::Game;
    sim.nar_active = true;
    sim.reset_power_on();
    assert_eq!(sim.mode(), Mode::Title);
    assert!(!sim.nar_active);
    assert_eq!(sim.tick_count(), 0);
}

#[test]
fn set_door_entry_status_writes_door_projection() {
    let mut sim = require_sim();
    for value in 0u8..=5 {
        sim.set_door_entry_status(value);
        assert_eq!(sim.door_entry_status(), value);
    }
}

#[test]
fn snapshot_stability_rejects_runtime_transients() {
    let mut sim = require_sim();
    assert!(!sim.is_stable_for_snapshot(), "标题态不可快照");
    boot_to_active_game(&mut sim);
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.paused = false;
    sim.wait_timer = None;
    sim.end_timer_high_byte = 255;
    sim.set_door_entry_status(0);
    assert!(sim.is_stable_for_snapshot(), "稳定游戏态可快照");

    sim.elevators.elevator = Some(crate::elevator::ElevatorRuntime::new(0, 0));
    sim.elevators.elevator.as_mut().unwrap().phase = ElevatorPhase::FadeIn;
    assert!(!sim.is_stable_for_snapshot(), "电梯运行中不可快照");
    sim.elevators.elevator = None;

    sim.end_timer_high_byte = 128;
    assert!(!sim.is_stable_for_snapshot(), "Tourian 逃逸计时不可快照");
    sim.end_timer_high_byte = 255;

    sim.wait_timer = Some(WaitTimerState::new(5, MainStage::GameEngine));
    assert!(!sim.is_stable_for_snapshot(), "WaitTimer 不可快照");
    sim.wait_timer = None;

    sim.entering_remaining = 1;
    assert!(!sim.is_stable_for_snapshot(), "入场中不可快照");
    sim.entering_remaining = 0;

    sim.intro_lock_remaining = 1;
    assert!(!sim.is_stable_for_snapshot(), "开场锁中不可快照");
    sim.intro_lock_remaining = 0;

    sim.set_door_entry_status(1);
    assert!(!sim.is_stable_for_snapshot(), "门过渡不可快照");
    sim.set_door_entry_status(0);

    sim.room_load_window = Some(RoomLoadWindow {
        remaining_ticks: 1,
        target_room: 20,
        door_scroll_split: false,
        split_step: 0,
        split_pre_freeze: 0,
        room_loaded_early: false,
    });
    assert!(!sim.is_stable_for_snapshot(), "载房冻结窗不可快照");
    sim.room_load_window = None;

    sim.doors.set_scroll_status_for_test(1);
    assert!(!sim.is_stable_for_snapshot(), "门滚动不可快照");
    sim.doors.set_scroll_status_for_test(0);

    sim.mother_brain_status = 1;
    assert!(!sim.is_stable_for_snapshot(), "MotherBrain 战斗/剧情不可快照");
    sim.mother_brain_status = 0;

    sim.pending_title_switch = true;
    assert!(!sim.is_stable_for_snapshot(), "待切标题拍不可快照");
    sim.pending_title_switch = false;

    sim.pending_go_password = true;
    assert!(!sim.is_stable_for_snapshot(), "待切密码拍不可快照");
    sim.pending_go_password = false;

    sim.pending_prepare_game_over = true;
    assert!(!sim.is_stable_for_snapshot(), "待进入 GameOver 拍不可快照");
    sim.pending_prepare_game_over = false;

    assert!(sim.is_stable_for_snapshot());
}

/// 让玩家进入可控物理状态（`ready_game_core` 的 802 帧 setup 只按 START，`physics_active` 仍为 false）。
fn ready_game_core_with_physics() -> Sim {
    let mut sim = ready_game_core();
    let _ = tick_with(
        &mut sim,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert!(sim.player().expect("玩家").is_ready(), "一次控制输入后玩家应就绪");
    for _ in 0..120 {
        let player = sim.player().expect("玩家");
        if matches!(player.action, PlayerAction::Standing) && player.vertical_accel_zero() {
            return sim;
        }
        let _ = tick_with(&mut sim, Buttons::none());
    }
    panic!("玩家未在 120 帧内落到地面");
}

/// 基准：从就绪游戏态按跳，返回首次回到站立/奔跑且竖直加速为 0 的帧号。
fn standing_jump_landing_frame() -> u32 {
    let mut sim = ready_game_core_with_physics();
    let events = tick_with(
        &mut sim,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert!(events.contains(&GameEvent::PlayerJumped), "基准首帧应起跳");
    for frame in 2..=200u32 {
        let _ = tick_with(&mut sim, Buttons::none());
        let player = sim.player().expect("玩家已就绪");
        if matches!(player.action, PlayerAction::Standing | PlayerAction::Running) && player.vertical_accel_zero() {
            return frame;
        }
    }
    panic!("基准跳跃未在 200 帧内落地");
}

#[test]
fn jump_pressed_in_air_within_buffer_window_triggers_on_landing() {
    let landing = standing_jump_landing_frame();
    let press_frame = landing - 3;
    let mut sim = ready_game_core_with_physics();
    let events = tick_with(
        &mut sim,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert!(events.contains(&GameEvent::PlayerJumped));
    // 地面按跳本身会消费缓冲，不会在本次起跳后残留导致落地自动再跳。
    assert!(
        !sim.input_buffer.is_buffered(ModernButton::Jump),
        "物理就绪后的地面按跳应立即消费缓冲"
    );
    for frame in 2..=landing + 3 {
        let events = tick_with(
            &mut sim,
            Buttons {
                jump: frame == press_frame,
                ..Buttons::none()
            },
        );
        if frame < landing + 1 {
            assert!(
                !events.contains(&GameEvent::PlayerJumped),
                "第 {frame} 帧（落地前）不应再次起跳"
            );
        }
        if frame == landing + 1 {
            assert!(
                events.contains(&GameEvent::PlayerJumped),
                "缓冲按下后应在落地后的下一 tick 起跳"
            );
            assert_eq!(sim.player().expect("玩家").action, PlayerAction::Jumping);
            assert!(
                !sim.input_buffer.is_buffered(ModernButton::Jump),
                "缓冲触发起跳后应立即消费，不得残留"
            );
        }
    }
}

#[test]
fn jump_pressed_in_air_before_buffer_window_expires_does_not_trigger() {
    let landing = standing_jump_landing_frame();
    let press_frame = landing - 5;
    let mut sim = ready_game_core_with_physics();
    let events = tick_with(
        &mut sim,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert!(events.contains(&GameEvent::PlayerJumped));
    for frame in 2..=landing + 6 {
        let events = tick_with(
            &mut sim,
            Buttons {
                jump: frame == press_frame,
                ..Buttons::none()
            },
        );
        assert!(
            !events.contains(&GameEvent::PlayerJumped),
            "第 {frame} 帧不应出现缓冲起跳（窗口已过期）"
        );
    }
}

#[test]
fn pause_clears_buffered_jump_and_held_jump_does_not_retrigger_on_resume() {
    let mut sim = ready_game_core_with_physics();
    let jump = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let _ = tick_with(&mut sim, jump); // 地面起跳并消费缓冲
    let _ = tick_with(&mut sim, Buttons::none()); // 松开
    let _ = tick_with(&mut sim, jump); // 空中重新按下，进入缓冲
    assert!(sim.input_buffer.is_buffered(ModernButton::Jump), "空中按跳应进入缓冲");
    // 暂停帧一直按住跳键：缓冲清空，且边沿解码器保持跟踪按住状态。
    sim.paused = true;
    let _ = tick_with(&mut sim, jump);
    assert!(!sim.input_buffer.is_buffered(ModernButton::Jump), "暂停帧应清空缓冲");
    sim.paused = false;
    let _ = tick_with(&mut sim, jump);
    assert!(
        !sim.input_buffer.is_buffered(ModernButton::Jump),
        "恢复时按住键不应被当作新按下"
    );
}

#[test]
fn restore_snapshot_clears_buffered_jump() {
    let mut sim = ready_game_core_with_physics();
    let jump = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let _ = tick_with(&mut sim, jump); // 地面起跳并消费缓冲
    let _ = tick_with(&mut sim, Buttons::none()); // 松开
    let _ = tick_with(&mut sim, jump); // 空中重新按下，使缓冲处于非空状态
    assert!(sim.input_buffer.is_buffered(ModernButton::Jump));
    let area = sim.world.area;
    let room = sim.world.room.expect("有当前房间");
    let map_x = sim.world.viewport.map_x;
    let map_y = sim.world.viewport.map_y;
    let player = sim.player().expect("玩家").export_snapshot();
    let snapshot = crate::SaveSnapshotV4::from_parts(
        crate::SaveWorldData::default(),
        crate::RunState {
            area,
            room,
            map_x,
            map_y,
            paused: false,
            player,
            camera_x: 0,
            camera_y: 0,
        },
    );
    assert!(sim.restore_snapshot(&snapshot), "构造的稳定快照应可恢复");
    assert!(
        !sim.input_buffer.is_buffered(ModernButton::Jump),
        "读档后应清空跳跃缓冲"
    );
    let events = tick_with(&mut sim, Buttons::none());
    assert!(!events.contains(&GameEvent::PlayerJumped), "读档后不应因旧缓冲起跳");
}
