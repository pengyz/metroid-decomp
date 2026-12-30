//! `sim` 测试 part 1（原 `crates/game-core/src/sim.rs` 测试按原顺序切分）。

use super::*;

#[test]
fn modern_state_resets_when_room_load_finishes() {
    let mut sim = require_sim();
    for tick in 0..=400 {
        tick_with(&mut sim, case_001_held(tick));
    }
    {
        let player = sim.player_mut().expect("进入游戏后玩家应存在");
        player.modern_pose = game_domain::ModernPose::Crouching;
        player.modern_aim = game_domain::ModernAim::DiagonalUp;
        player.diagonal_aim_state = game_domain::DiagonalAim::Up;
        player.modern_crouch_timer = 3;
    }
    sim.finish_room_load(9);
    let player = sim.player().expect("换房后玩家应存在");
    assert_eq!(player.modern_pose, game_domain::ModernPose::Standing);
    assert_eq!(player.modern_aim, game_domain::ModernAim::Forward);
    assert_eq!(player.diagonal_aim_state, game_domain::DiagonalAim::None);
    assert_eq!(player.modern_crouch_timer, 0);
}

#[test]
fn modern_rules_and_input_default_off_and_round_trip() {
    let mut sim = require_sim();
    assert_eq!(sim.modern_rules(), game_domain::ModernRules::off());
    assert_eq!(sim.modern_input(), game_domain::ModernInput::default());
    sim.set_modern_rules(game_domain::ModernRules::phase1());
    sim.set_modern_input(game_domain::ModernInput { diagonal_aim: true });
    assert_eq!(sim.modern_rules(), game_domain::ModernRules::phase1());
    assert!(sim.modern_input().diagonal_aim);
}

#[test]
fn password_justin_case_restores_norfair_at_oracle_frames() {
    let source = include_str!("../../../../../cases/case-password-justin.txt");
    let schedule = parse_case_buttons(source, 2600);
    let mut sim = require_sim();
    let mut game_event_frame = None;
    let mut restore_area_seen = false;
    for frame in 1..=2600u32 {
        let events = sim.tick(&InputFrame {
            held: schedule[frame as usize],
            player2: Buttons::none(),
        });
        if frame == 503 {
            assert_eq!(sim.title_routine(), 23, "f503 仍应处于密码屏装载");
        }
        if frame == 504 {
            assert_eq!(sim.title_routine(), 24, "f504 应进入密码输入屏");
        }
        if frame == 1188 {
            assert_eq!(sim.title_routine(), 24);
        }
        if frame == 1190 {
            assert_eq!(sim.world().area.raw(), 1, "f1190 应已写入 Norfair 区域");
            assert_eq!(sim.title_routine(), 24);
            restore_area_seen = true;
        }
        if events
            .iter()
            .any(|event| matches!(event, GameEvent::GameModeChanged { mode: Mode::Game }))
        {
            game_event_frame = Some(frame);
        }
    }
    assert!(restore_area_seen);
    assert_eq!(game_event_frame, Some(1196), "oracle f1196 进入游戏模式");
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.world().area.raw(), 1);
    assert_eq!(sim.contract_room_number(), 255);
    let player = sim.player().expect("f2600 玩家应已创建");
    assert_eq!(player.health.energy, 300, "SamusInit 初始血量 30（语义 300）");
    assert_eq!(player.position.x, 128);
    assert_eq!(player.position.y, 110, "Norfair 起始 y=$8C? 契约投影 y=110");
    assert_eq!(player.gear_from_abilities(), 127, "JUSTIN BAILEY gear=7F");
    assert_eq!(player.missiles, 255);
    // 11 个导弹罐（55）+ Kraid/Ridley 各 +75 → 205（当前导弹仍密码原值 FF）。
    assert_eq!(player.max_missiles, 205);
    assert_eq!(player.energy_tank_count, 5);
    // Task6 起 SamusAge 在 GameEngine 且 frame_count%256==0 时递增：
    // 密码恢复值 [255;4] 后经过 f1793/f2049/f2305/f2561 四次更新，低字节 255→3。
    assert_eq!(sim.samus_age(), [3, 255, 255, 255]);
    assert!(sim.just_in_bailey());
    assert_eq!(sim.progress().kraid_status(), 129);
    assert_eq!(sim.progress().ridley_status(), 130);
    assert!(!sim.item_history().is_empty(), "JUSTIN BAILEY 历史位图应展开");
    assert_eq!(sim.title_routine(), 24, "合法密码直达游戏后 TitleRoutine 保持 24");
}

#[test]
fn valid_password_restore_timing_matches_oracle_password_justin() {
    let mut sim = require_sim();
    sim.flow.set_service_phase(TitlePhase::EnterPassword);
    assert_eq!(sim.title_routine(), 24);

    let start = Buttons {
        start: true,
        ..Buttons::none()
    };
    // START 消费拍只登记校验（旧 asm 下一 tick 执行）。
    assert!(tick_with(&mut sim, start).is_empty());
    assert_eq!(sim.title_routine(), 24);
    // 下一 tick 校验通过并挂起恢复，再下一 tick（START+2）应用世界状态。
    assert!(tick_with(&mut sim, Buttons::none()).is_empty());
    assert!(sim.pending_password.is_some());
    assert!(tick_with(&mut sim, Buttons::none()).is_empty());
    assert_eq!(sim.progress.kraid_status(), 0);
    assert_eq!(sim.world.area.raw(), 0);
    // START+8 才切 Game（f1196）；期间 TitleRoutine 保持 24。
    let mut switch_tick = None;
    for step in 4..=12 {
        let events = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.title_routine(), 24);
        if events
            .iter()
            .any(|event| matches!(event, GameEvent::GameModeChanged { mode: Mode::Game }))
        {
            switch_tick = Some(step);
        }
    }
    // tick 1=START 消费，tick 9=START+8 切 Game（对应 oracle f1188→f1196）。
    assert_eq!(switch_tick, Some(9));
    assert_eq!(sim.mode(), Mode::Game);
    // 进入过渡 10 tick 后在 START+19（f1207）建立玩家：health=300、位置 (128, area y)。
    for _ in 0..11 {
        tick_with(&mut sim, Buttons::none());
    }
    let player = sim.player().expect("密码恢复后应建立玩家");
    assert_eq!(player.health.energy, 300);
    assert_eq!(player.position.x, 128);
    assert_eq!(player.position.y, 176);
    assert_eq!(player.energy_tank_count, 0);
}

#[test]
fn task2_new_game_start_resets_password_state_and_world_area() {
    let mut sim = require_sim();
    sim.samus_age = [1, 2, 3, 4];
    sim.just_in_bailey = true;
    sim.nar_active = true;
    sim.world.area = AreaId::from_raw(1);
    sim.world.viewport = crate::world::start_viewport_for(1);
    let direction = sim.world.viewport.direction;
    sim.world.scroll = crate::scroll::ScrollRuntime::new(direction);
    sim.item_history.push(game_domain::ItemId::new(ItemKind::Bombs, 1, 2));
    sim.progress.record_boss_defeated(StatueKind::Kraid);

    sim.pending_mode_switch = true;
    tick_with(&mut sim, Buttons::none());

    assert_eq!(sim.world().area, AreaId::from_raw(0));
    assert_eq!(sim.samus_age(), [0; 4]);
    assert!(!sim.just_in_bailey());
    // NAR 是会话级状态：旧 InitializeStats 不清 NARPASSWORD，只有 InitializeAfterReset 清。
    assert!(sim.nar_active());
    assert_eq!(sim.room.room, START_ROOM);
    assert!(sim.item_history().is_empty());
    assert!(!sim.progress().is_defeated(StatueKind::Kraid));
    assert_eq!(sim.mode(), Mode::Game);
}

#[test]
fn task2_nar_password_session_flag_survives_mode_switch() {
    let mut sim = require_sim();
    sim.flow.set_service_phase(TitlePhase::EnterPassword);
    let mut chars = [63u8; 24];
    chars[..16].copy_from_slice(&[23, 10, 27, 25, 10, 28, 28, 32, 24, 27, 13, 0, 0, 0, 0, 0]);
    sim.flow.set_password_chars(PasswordChars(chars));
    let start = Buttons {
        start: true,
        ..Buttons::none()
    };
    // START 消费拍登记校验；下一拍校验返回 RestoreNarGame 并置 NAR。
    tick_with(&mut sim, start);
    tick_with(&mut sim, Buttons::none());
    assert!(sim.nar_active());
    // 后续 pending_mode_switch → 进入过渡不应把 NAR 清掉。
    for _ in 0..12 {
        tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.mode(), Mode::Game);
    assert!(sim.nar_active());
}

#[test]
fn task2_password_seed_steps_rng_before_reading_nibble() {
    let mut sim = require_sim();
    let mut expected = sim.rng;
    loop {
        expected.step();
        if expected.random_number_1 & 15 != 0 {
            break;
        }
    }
    let seed = sim.next_password_seed();
    assert_eq!(seed, expected.random_number_1 & 15);
    assert_eq!(sim.rng, expected);
}

#[test]
fn task2_password_export_applies_motherbrain_penalty() {
    let mut sim = require_sim();
    for kind in [
        ItemKind::Zebetite1,
        ItemKind::Zebetite2,
        ItemKind::Zebetite3,
        ItemKind::Zebetite4,
        ItemKind::Zebetite5,
        ItemKind::MotherBrain,
    ] {
        sim.item_history.push(game_domain::ItemId::new(kind, 0, 0));
    }
    sim.item_history
        .push(game_domain::ItemId::new(ItemKind::MissileDoor, 3, 7));

    let data = sim.progress_password_data();
    assert_eq!(data.unique_item_bits[7], 0, "PB7 应被惩罚清零");
    assert_eq!(
        data.unique_item_bits[6] & 252,
        0,
        "PB6 高位（导弹门/Zebetite）应被惩罚清零"
    );
}

#[test]
fn elevator_ride_action_ignores_movement_and_fire_inputs() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    let player = sim.player_mut().expect("f801 后玩家应已就绪");
    player.begin_elevator_ride();
    let before = player.position;
    let events = tick_with(
        &mut sim,
        Buttons {
            right: true,
            jump: true,
            shoot: true,
            ..Buttons::none()
        },
    );
    assert!(events.is_empty(), "Elevator 动作期间不应产生玩家/射击事件");
    let player = sim.player().expect("玩家仍在");
    assert_eq!(player.action, PlayerAction::Elevator);
    assert_eq!(player.position, before);
}

#[test]
fn elevator_transition_switches_area_without_reloading_room() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    assert_eq!(sim.world().area, AreaId::from_raw(0));
    let before_viewport = sim.world().viewport;
    let before_room = sim.room_state().room;
    sim.world.viewport.direction = game_domain::ScrollDirection::Down;
    let preserved_viewport = sim.world().viewport;
    let mut runtime = crate::elevator::ElevatorRuntime::new(2, 0);
    runtime.phase = ElevatorPhase::Transition;
    sim.elevators.elevator = Some(runtime);
    // 旧 `ElevatorD8BF`/`DestroyEnemies 07:C8BB` 不清 `DoorEntryStatus($0056)`，
    // 换区前上一段滚屏留下的 5 到站仍为 5。
    sim.set_door_entry_status(5);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.world().area, AreaId::from_raw(2));
    assert_eq!(sim.door_entry_status(), 5, "电梯换区不得清 DoorEntryStatus($0056)");
    sim.set_door_entry_status(0);
    assert_eq!(
        sim.world().viewport,
        preserved_viewport,
        "换区不得重置行程中的视口/滚动方向"
    );
    assert_eq!(sim.world().viewport.scroll_x, before_viewport.scroll_x);
    assert_eq!(sim.world().viewport.scroll_y, before_viewport.scroll_y);
    assert_eq!(
        sim.room_state().area,
        AreaId::from_raw(0),
        "换区不重载房间：旧区域房数据保留（ElevatorD8BF 不调 AreaInit/MoreInit）"
    );
    assert_eq!(sim.room_state().room, before_room, "换区不重载房间");
    assert_eq!(sim.room_state().key().area, AreaId::from_raw(0));
    assert_eq!(sim.elevator_phase(), ElevatorPhase::FadeIn);
    assert_eq!(sim.world().elevator.phase, ElevatorPhase::FadeIn);
    assert_eq!(sim.world().room, Some(sim.room_state().key()));

    // 到站后沿用保留的 Down 方向继续竖滚，不能被重置成 Left。
    sim.player_mut().unwrap().action = PlayerAction::Elevator;
    sim.world.viewport.scroll_y = 53;
    let mut stop = crate::elevator::ElevatorRuntime::new(2, 0);
    stop.phase = ElevatorPhase::Stop;
    stop.position_y = 131;
    sim.elevators.elevator = Some(stop);
    let mut runtime_scroll = sim.world.scroll.clone();
    runtime_scroll.temp_direction = game_domain::ScrollDirection::Down;
    sim.world.scroll = runtime_scroll;
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.elevator_phase(), ElevatorPhase::Stop);
    assert_eq!(sim.world().viewport.direction, game_domain::ScrollDirection::Down);
    assert_eq!(sim.world().viewport.scroll_y, 54, "换区后到站竖滚继续生效");

    sim.world.viewport.scroll_y = 0;
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.elevator_phase(), ElevatorPhase::Idle);
    assert_eq!(sim.elevators.elevator.as_ref().unwrap().elevator_type, 130);
    assert_eq!(sim.world().viewport.direction, game_domain::ScrollDirection::Down);
}

#[test]
fn elevator_ending_transition_exposes_ending_outcome_without_switching_area() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    let mut runtime = crate::elevator::ElevatorRuntime::new(143, 0);
    runtime.phase = ElevatorPhase::Transition;
    sim.elevators.elevator = Some(runtime);
    let _ = tick_with(&mut sim, Buttons::none());
    assert!(sim.ending_requested());
    assert_eq!(sim.outcome(), Some(Outcome::EndingRequest));
    assert_eq!(sim.at_ending(), 1);
    assert_eq!(sim.title_routine(), 29);
    assert_eq!(sim.title_phase(), TitlePhase::Ending);
    assert_eq!(sim.world().area, AreaId::from_raw(0));
    assert_eq!(sim.elevator_phase(), ElevatorPhase::Transition);
}

#[test]
fn place_room_starts_door_scroll_into_target_room() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    let old_layout = sim.room_state().layout.clone();
    let old_room = sim.world().room;
    assert!(old_room.is_some());
    assert!(sim.place_room(0, 20, 15, 11, 64, 128));
    // 夹具注入语义：活动页仍是旧房布局，目标房还没装（原版 `SetupRoom`
    // 要在下一拍 `ScrollDoor` 的 `CheckUpdateNameTable` 里才跑）。
    assert_eq!(sim.room_state().layout, old_layout);
    assert!(sim.room_state().other_layout.is_none());
    assert_eq!(sim.room_state().active_page(), 0);
    assert_eq!(sim.world().room, old_room);
    assert_eq!(sim.world().viewport.map_x, 15);
    assert_eq!(sim.world().viewport.map_y, 11);
    assert_eq!(sim.scroll_x(), 2);
    assert_eq!(sim.scroll_direction(), game_domain::ScrollDirection::Right);
    assert_eq!(sim.world().scroll.display_page, 0);
    assert_eq!(sim.world().scroll.pending_room, Some(20));
    assert_eq!(sim.door_entry_status(), 1);
    let player = sim.player().expect("玩家存在");
    // 玩家页对齐目标房页 1（`ToggleSamusHi 07:E249` 语义）：x 低字节 64、高页位 1。
    assert_eq!(player.position.x, 64 + 256);
    assert_eq!(player.position.y, 128);
    assert_eq!(player.name_table_page(), 1);
    assert_eq!(player.action, PlayerAction::Standing);
    // 下一拍 `ScrollDoor` 第一次调用把 scroll_x 2→3，随后让出本拍（载房窗）。
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 3);
    assert!(sim.room_state().other_layout.is_none());
    assert_eq!(sim.room_state().layout, old_layout);
    // 完成拍：`finish_room_load` + 第二次 `ScrollDoor`（3→4），目标房进目标页
    // 并成为活动页（玩家已在目标页 1，`target_page == page` → `activate_page(1)`）。
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 4);
    let target_layout = RoomState::load(0, 20, 15, 11, game_domain::ScrollDirection::Right)
        .expect("room 20 存在")
        .layout;
    assert_eq!(sim.room_state().active_page(), 1);
    assert_eq!(sim.room_state().layout, target_layout);
    assert_eq!(
        sim.room_state().other_layout.as_ref(),
        Some(&old_layout),
        "旧房布局留在页 0"
    );
    assert_eq!(
        sim.world().room,
        Some(game_domain::RoomKey::new(game_domain::AreaId::from_raw(0), 20))
    );
    // 末冻拍清窗，之后每个 tick 两次 ScrollRight（2px/帧）。
    tick_with(&mut sim, Buttons::none());
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 6);
    // 回绕后 DoOneDoorScroll(5)：ScrollDir 翻成 Up、DoorEntry 置 5、显示页翻转。
    for _ in 0..125 {
        tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.scroll_x(), 0);
    assert_eq!(sim.world().scroll.display_page, 1);
    assert_eq!(sim.scroll_direction(), game_domain::ScrollDirection::Up);
    assert_eq!(sim.door_entry_status(), 5);
    assert_eq!(sim.room_state().layout, target_layout);
    // 夹具 +140 帧写回横向方向（observer 侧约定）。
    sim.set_scroll_direction(game_domain::ScrollDirection::Left);
    assert_eq!(sim.scroll_direction(), game_domain::ScrollDirection::Left);
    // 缺失房间数据：false 且不改状态。
    assert!(!sim.place_room(0, 250, 0, 0, 0, 0));
    assert_eq!(sim.world().viewport.map_x, 15);
    assert_eq!(sim.world().room.unwrap().index, 20);
}

#[test]
fn place_room_waits_for_intro_lock_before_scrolling() {
    let mut sim = require_sim();
    for tick in 1..=799u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    assert!(sim.intro_lock_remaining > 0, "放置时开场锁尚未结束");
    assert!(sim.place_room(0, 21, 16, 11, 64, 176));
    // 原版 `SamusIntro` 未结束时不会进 `GameEngine` 的 `ScrollDoor`：
    // 800/801 不滚、不建窗，锁继续递减。
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 2);
    assert!(sim.room_load_window.is_none());
    assert!(sim.room_state().other_layout.is_none());
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 2);
    assert!(sim.room_load_window.is_none());
    assert_eq!(sim.intro_lock_remaining, 0);
    // f802 首个 GameEngine tick：ScrollDoor 把 scroll_x 2→3 后让出本拍并建窗。
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 3);
    assert!(sim.room_load_window.is_some());
    assert!(sim.room_state().other_layout.is_none());
    // 载房窗期间再次放置被拒绝，旧窗与视口保持不变（P1-2）。
    assert!(!sim.place_room(0, 20, 15, 11, 64, 128));
    assert_eq!(sim.world().viewport.map_x, 16);
    assert_eq!(sim.scroll_x(), 3);
    assert_eq!(sim.room_load_window.as_ref().map(|w| w.target_room), Some(21));
    // 803 pre_freeze=1 冻结；804 完成拍：finish_room_load + 第二次 ScrollDoor（3→4）。
    tick_with(&mut sim, Buttons::none());
    assert!(sim.room_state().other_layout.is_none());
    tick_with(&mut sim, Buttons::none());
    assert!(sim.room_state().other_layout.is_some());
    assert_eq!(sim.scroll_x(), 4);
    assert_eq!(
        sim.world().room,
        Some(game_domain::RoomKey::new(game_domain::AreaId::from_raw(0), 21))
    );
}

#[test]
fn place_room_switches_area_without_reloading_same_number_room() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    assert_eq!(sim.world().area, game_domain::AreaId::from_raw(0));
    assert_eq!(
        sim.world().room,
        Some(game_domain::RoomKey::new(game_domain::AreaId::from_raw(0), 9))
    );
    let old_layout = sim.room_state().layout.clone();
    let old_room = sim.world().room;
    let old_doors = sim.room_state().doors.clone();
    // 放标记：跨区放置只按 `DestroyEnemies 07:C8BB` 清敌人侧槽位。
    sim.enemies.enemies[0].status = 1;
    sim.enemies.enemy_projectiles[0].status = 1;
    sim.enemies.metroid_latch = [1; 6];
    sim.enemies.metroid_on_samus = true;
    sim.kraid_ridley_present = true;

    // 目标区缺该房：拒绝且不改状态（不得 panic）。
    assert!(!sim.place_room(1, 250, 20, 11, 64, 176));
    assert_eq!(sim.world().area, game_domain::AreaId::from_raw(0));
    assert_eq!(sim.world().room, old_room);

    // area 0 起始房 9 → area 1 room 21：不复用 switch_area；placement 路径
    // 旧房布局/门/房间号都保持到 pan 完成（switch_area 现在也只换区不载房）。
    assert!(sim.place_room(1, 21, 20, 11, 64, 176));
    assert_eq!(sim.world().area, game_domain::AreaId::from_raw(1));
    assert_eq!(sim.room_state().area, game_domain::AreaId::from_raw(0));
    assert_eq!(sim.room_state().layout, old_layout);
    assert_eq!(sim.room_state().doors, old_doors);
    assert_eq!(sim.world().room, old_room);
    assert!(sim.room_state().other_layout.is_none());
    assert_eq!(sim.enemies.enemies[0].status, 0);
    assert_eq!(sim.enemies.enemy_projectiles[0].status, 0);
    assert_eq!(sim.enemies.metroid_latch, [0; 6]);
    assert!(!sim.enemies.metroid_on_samus);
    assert!(sim.kraid_ridley_present, "DestroyEnemies 不清 KraidRidleyPresent");

    // 载房窗完成后目标房按新区域（area 1）装入另一页（目标房数据可带
    // pre_freeze 冻结拍，循环等待窗口完成拍）。
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.scroll_x(), 3);
    assert!(sim.room_state().other_layout.is_none());
    for _ in 0..8 {
        if sim.room_state().other_layout.is_some() {
            break;
        }
        tick_with(&mut sim, Buttons::none());
    }
    assert!(sim.room_state().other_layout.is_some(), "载房窗应完成目标房装载");
    assert_eq!(sim.room_state().area, game_domain::AreaId::from_raw(1));
    assert_eq!(
        sim.world().room,
        Some(game_domain::RoomKey::new(game_domain::AreaId::from_raw(1), 21))
    );
    let target = RoomState::load(1, 21, 20, 11, game_domain::ScrollDirection::Right).expect("area 1 room 21 存在");
    // 玩家页对齐目标页（1）→ 目标房成为活动布局，旧房留 other_layout。
    assert_eq!(sim.room_state().active_page(), 1);
    assert_eq!(sim.room_state().layout, target.layout);
    assert_eq!(sim.room_state().other_layout.as_ref(), Some(&old_layout));
}

#[test]
fn task6_elevator_ending_enters_ending_mode_and_emits_once() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    let events = trigger_fake_ending_elevator(&mut sim);
    assert!(!events
        .iter()
        .any(|event| matches!(event, GameEvent::GameModeChanged { mode: Mode::Ending })));
    let reached: Vec<u8> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::EndingReached { ending_kind } => Some(*ending_kind),
            _ => None,
        })
        .collect();
    assert_eq!(reached, vec![0]);
    assert_eq!(sim.mode(), Mode::Game, "触发帧仍是 game 轴");
    assert_eq!(sim.at_ending(), 1);
    assert_eq!(sim.title_routine(), 29);
    assert_eq!(sim.title_phase(), TitlePhase::Ending);
    assert_eq!(sim.ending_kind(), 0);
    assert_eq!(sim.ending_stage(), Some(EndingStage::LoadEndGfx));
    assert_eq!(sim.outcome(), Some(Outcome::EndingRequest));
    // 下一 tick CheckBankSwitch 切 ending，段0 同帧执行。
    let switch_events = tick_with(&mut sim, Buttons::none());
    assert!(switch_events
        .iter()
        .any(|event| matches!(event, GameEvent::GameModeChanged { mode: Mode::Ending })));
    assert!(!switch_events
        .iter()
        .any(|event| matches!(event, GameEvent::EndingReached { .. })));
    assert_eq!(sim.mode(), Mode::Ending);
    assert_eq!(sim.ending_stage(), Some(EndingStage::ShowEndSamus));
    // 后续帧不再重复 EndingReached。
    let mut later_events = Vec::new();
    for _ in 0..20 {
        later_events.extend(tick_with(&mut sim, Buttons::none()));
    }
    assert!(
        !later_events
            .iter()
            .any(|event| matches!(event, GameEvent::EndingReached { .. })),
        "EndingReached 只在首次进入结局时产生"
    );
    assert_eq!(sim.mode(), Mode::Ending);
    assert_eq!(sim.ending_stage(), Some(EndingStage::ShowEndSamus));
}

#[test]
fn task6_ending_color_eight_calculates_password_with_seed() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    let _ = trigger_fake_ending_elevator(&mut sim);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.mode(), Mode::Ending);
    sim.tick_count = 992; // 992 % 32 == 0
    {
        let ending = sim.ending.as_mut().expect("结局状态");
        ending.stage = EndingStage::EndSamusFlash;
        ending.color_counter = 7;
        ending.timer3 = 100;
    }
    let rng_before = sim.rng.random_number_1;
    let events = tick_with(&mut sim, Buttons::none());
    assert!(events.is_empty());
    let ending = sim.ending.as_ref().expect("结局状态");
    assert_eq!(ending.color_counter, 8);
    assert!(ending.password_chars.is_some(), "段2 ColorCnt==8 应计算密码");
    assert_ne!(
        sim.rng.random_number_1, rng_before,
        "CalculatePassword 应消耗一次随机数种子"
    );
    for _ in 0..32 {
        tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.ending.as_ref().expect("结局状态").color_counter, 9);
}

#[test]
fn task6_samus_age_only_updates_in_active_game_engine() {
    let mut sim = require_sim();
    sim.samus_age = [9, 0, 0, 0];
    sim.tick_count = 256;
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.samus_age(), [9, 0, 0, 0], "标题模式不递增年龄");

    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    sim.samus_age = [0; 4];
    sim.tick_count = 256;
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.samus_age(), [1, 0, 0, 0]);

    sim.wait_timer = Some(WaitTimerState::new(24, MainStage::GameEngine));
    sim.tick_count = 512;
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.samus_age(), [1, 0, 0, 0], "WaitTimer 冻结期间不递增年龄");
    sim.wait_timer = None;

    let events = trigger_fake_ending_elevator(&mut sim);
    assert!(events
        .iter()
        .any(|event| matches!(event, GameEvent::EndingReached { .. })));
    sim.tick_count = 1024;
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.samus_age(), [1, 0, 0, 0], "结局模式不递增年龄");
}

#[test]
fn task6_restart_after_ending_clears_progress_but_keeps_gear_and_just_in_bailey() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    sim.just_in_bailey = true;
    sim.samus_age = [9, 8, 7, 6];
    sim.item_history.push(game_domain::ItemId::new(ItemKind::Bombs, 1, 2));
    sim.progress.record_boss_defeated(StatueKind::Kraid);
    sim.player_mut().expect("玩家应存在").set_abilities(
        AbilitySet::empty()
            .with(AbilitySet::BOMBS)
            .with(AbilitySet::HIGH_JUMP)
            .with(AbilitySet::MORPH_BALL)
            .with(AbilitySet::VARIA_SUIT),
    );
    sim.flow.set_display_password(PasswordChars([7u8; 24]));
    let _ = trigger_fake_ending_elevator(&mut sim);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.ending_kind(), 4, "JIB 段 0 初始 EndingType=4");
    sim.ending.as_mut().expect("结局状态").stage = EndingStage::Restart;

    let events = tick_with(
        &mut sim,
        Buttons {
            start: true,
            ..Buttons::none()
        },
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, GameEvent::GameModeChanged { mode: Mode::Game })),
        "Restart 的 GameModeChanged 应延迟到下一 tick"
    );
    assert_eq!(sim.mode(), Mode::Ending);
    assert_eq!(sim.ending_state(), None);
    assert_eq!(sim.ending_kind(), 0);
    let restart_events = tick_with(&mut sim, Buttons::none());
    assert!(restart_events
        .iter()
        .any(|event| matches!(event, GameEvent::GameModeChanged { mode: Mode::Game })));
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.ending_state(), None);
    assert_eq!(sim.ending_kind(), 0);
    assert_eq!(sim.at_ending(), 0);
    assert_eq!(sim.samus_age(), [0; 4]);
    for index in [0usize, 6, 11, 24, 26] {
        assert!(
            sim.item_history().contains(&item_id_from_data(index)),
            "Restart 应按 gear 回填 item {index} 的历史"
        );
    }
    assert_eq!(sim.item_history().len(), 5);
    assert!(!sim.progress().is_defeated(StatueKind::Kraid));
    assert!(sim.just_in_bailey());

    for _ in 0..12 {
        tick_with(&mut sim, Buttons::none());
    }
    let player = sim.player().expect("Restart 过渡后玩家应创建");
    assert_eq!(player.gear_from_abilities(), 1 | 2 | 16 | 32, "Restart 保留装备 gear");
    assert_eq!(player.health.energy, 300);
    assert_eq!(player.missiles, 0);
    assert_eq!(player.max_missiles, 0);
    assert_eq!(player.energy_tank_count, 0);
    assert!(sim.just_in_bailey());
}

#[test]
fn task10_ending_credits_scroll_projects_world_scroll_y() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    let room_scroll_y = sim.scroll_y();
    let _ = trigger_fake_ending_elevator(&mut sim);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.mode(), Mode::Ending);
    let credits_scroll = room_scroll_y ^ 85;
    sim.ending.as_mut().expect("结局状态").scroll_y = credits_scroll;
    assert_eq!(sim.ending_state().expect("结局状态").scroll_y, credits_scroll);
    assert_eq!(
        sim.scroll_y(),
        credits_scroll,
        "EndGame 期间 world.scroll_y 应为 credits 的 $FC ScrollY（known-gap 17 对拍字段）"
    );
}

#[test]
fn task6_restart_screw_attack_history_checks_morph_ball_gear_bug() {
    let mut sim = require_sim();
    boot_to_active_game(&mut sim);
    sim.player_mut()
        .expect("玩家应存在")
        .set_abilities(AbilitySet::empty().with(AbilitySet::SCREW_ATTACK));
    let _ = trigger_fake_ending_elevator(&mut sim);
    let _ = tick_with(&mut sim, Buttons::none());
    sim.ending.as_mut().expect("结局状态").stage = EndingStage::Restart;
    tick_with(
        &mut sim,
        Buttons {
            start: true,
            ..Buttons::none()
        },
    );
    let _ = tick_with(&mut sim, Buttons::none());
    assert!(
        sim.item_history().is_empty(),
        "仅有 ScrewAttack 时，旧 bug 检查 MorphBall 位不成立，不应写回 item26"
    );
}

#[test]
fn new_starts_in_title_power_on_with_start_room_layout() {
    let sim = require_sim();
    assert_eq!(sim.mode(), Mode::Title);
    assert_eq!(sim.title_phase(), TitlePhase::PowerOn);
    assert_eq!(sim.tick_count(), 0);
    assert!(sim.player().is_none());
    assert_eq!(sim.room_layout().columns, 32);
    assert_eq!(sim.room_layout().rows, 30);
    assert_eq!(sim.room_layout().cells.len(), 32 * 30);
}

#[test]
fn world_state_starts_at_start_room_and_does_not_change_s1_start_state() {
    let sim = require_sim();
    let area = game_domain::AreaId::from_raw(0);
    assert_eq!(sim.world().area, area);
    assert_eq!(sim.world().room, Some(game_domain::RoomKey::new(area, 9)));
    let header = game_data::assets::area_header(0);
    assert_eq!(sim.world().viewport.map_x, header.map_x);
    assert_eq!(sim.world().viewport.map_y, header.map_y);
    assert_eq!(sim.world().viewport.direction, game_domain::ScrollDirection::Left);
    assert_eq!(sim.world().door, None);
    assert_eq!(sim.world_state(), sim.world());
    assert_eq!(sim.room_state().key(), game_domain::RoomKey::new(area, 9));
    assert_eq!(sim.world().hud, game_domain::Hud::default());
    assert_eq!(sim.mode(), Mode::Title);
    assert!(sim.player().is_none());
}

#[test]
fn tick_claims_tile_blast_and_animates_to_passable_tile() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    sim.player = Some(Player::new_ready());
    sim.room_load_window = None;
    let page = sim.room_state().active_page();
    // 取起始房 (4,4)-(5,5) 作为 2x2 大瓦目标，强制置成 Brinstar 可炸瓦 128。
    for (column, row) in [(4u16, 4u16), (5, 4), (4, 5), (5, 5)] {
        let index = usize::from(row) * usize::from(sim.room.layout.columns) + usize::from(column);
        sim.room.layout.cells[index].tile.tile = 128;
        sim.room.layout.cells[index].passable = false;
    }
    sim.weapons
        .tile_blast_claims
        .push(crate::tile_blast::TileBlastClaim::new(4, 4, page, 128, 0));
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.tile_blasts.slots[crate::tile_blast::SLOT_COUNT - 1].routine, 2);
    assert_eq!(sim.tile_blasts.slots[crate::tile_blast::SLOT_COUNT - 1].anim_frame, 6);
    assert_eq!(sim.tile_blasts.slots[crate::tile_blast::SLOT_COUNT - 1].delay, 80);
    assert!(!sim.room_layout().is_passable(4, 4), "炸开首帧应仍为固实瓦");
    let _ = tick_with(&mut sim, Buttons::none());
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.tile_blasts.slots[crate::tile_blast::SLOT_COUNT - 1].anim_frame, 7);
    let _ = tick_with(&mut sim, Buttons::none());
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.tile_blasts.slots[crate::tile_blast::SLOT_COUNT - 1].anim_frame, 0);
    assert_eq!(
        sim.room_layout().cell(4, 4).expect("格").tile.tile,
        u16::from(crate::content::FILL_TILE)
    );
    assert!(sim.room_layout().is_passable(4, 4), "空瓦帧应可通行");
    let _ = tick_with(&mut sim, Buttons::none());
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.tile_blasts.slots[crate::tile_blast::SLOT_COUNT - 1].routine, 3);
}

#[test]
fn case_001_title_to_game_matches_oracle_timeline() {
    let mut sim = require_sim();
    let mut events_at: Vec<(u32, Vec<GameEvent>)> = Vec::new();
    for tick in 1..=400u32 {
        let events = tick_with(&mut sim, case_001_held(tick));
        if !events.is_empty() {
            events_at.push((tick, events.clone()));
        }
        match tick {
            100 => {
                assert_eq!(sim.mode(), Mode::Title);
                assert_eq!(sim.title_phase(), TitlePhase::IntroFade);
                assert!(sim.player().is_none());
            }
            300 => {
                assert_eq!(sim.mode(), Mode::Title);
                assert_eq!(sim.title_phase(), TitlePhase::TitleReady);
                assert!(sim.player().is_none());
            }
            350 => {
                assert_eq!(sim.mode(), Mode::Title);
                assert_eq!(sim.title_phase(), TitlePhase::StartMenu);
                assert!(sim.player().is_none());
                assert!(events.is_empty(), "StartGame 意图在下一 tick 才切换模式");
            }
            351 => {
                assert_eq!(sim.mode(), Mode::Game);
                assert!(sim.player().is_none());
            }
            361 => {
                assert_eq!(sim.mode(), Mode::Game);
                assert!(sim.player().is_none(), "tick 361 结束时玩家仍未创建");
            }
            362 => {
                let player = sim.player().expect("tick 362 玩家就绪");
                assert_eq!(player.action, PlayerAction::Standing);
                assert_eq!(player.health.energy, 300);
                assert_eq!(player.position, Position { x: 128, y: 176 });
                assert_eq!(sim.title_phase(), TitlePhase::StartMenu);
            }
            400 => {
                let player = sim.player().expect("玩家保持存在");
                assert_eq!(player.position, Position { x: 128, y: 176 });
            }
            _ => {}
        }
    }
    assert_eq!(
        events_at,
        vec![
            (351, vec![GameEvent::GameModeChanged { mode: Mode::Game }]),
            (
                352,
                vec![GameEvent::PlayerDamaged {
                    health: Health { energy: 0 }
                }]
            ),
        ],
        "进入 Game 的首帧先发模式事件，次帧由玩家创建前状态发 health 0 事件"
    );
    assert_eq!(sim.tick_count(), 400);
}

#[test]
fn title_ready_waits_without_start_or_timeout() {
    let mut sim = require_sim();
    for tick in 1..=400u32 {
        let events = tick_with(&mut sim, Buttons::none());
        assert!(events.is_empty(), "tick {tick} 不应产生事件");
        if tick >= 227 {
            assert_eq!(sim.title_phase(), TitlePhase::TitleReady, "tick {tick}");
            assert_eq!(sim.mode(), Mode::Title);
            assert!(sim.player().is_none());
        }
    }
    assert_eq!(sim.title_phase(), TitlePhase::TitleReady);
    assert_eq!(sim.tick_count(), 400);
}

#[test]
fn intro_lock_ignores_input_until_tick_802_then_walks_like_s1() {
    let mut sim = require_sim();
    let mut snapshots = Vec::new();
    for tick in 1..=900u32 {
        let mut held = case_001_held(tick);
        if (800..=810).contains(&tick) {
            held.right = true;
        }
        let events = tick_with(&mut sim, held);
        if tick == 351 {
            assert_eq!(events, vec![GameEvent::GameModeChanged { mode: Mode::Game }]);
        } else if tick == 352 {
            assert_eq!(
                events,
                vec![GameEvent::PlayerDamaged {
                    health: Health { energy: 0 }
                }]
            );
        } else {
            assert!(events.is_empty(), "tick {tick} 不应产生事件: {events:?}");
        }
        if matches!(tick, 362 | 400 | 801 | 804 | 805 | 810 | 900) {
            let player = sim.player().expect("玩家已就绪");
            snapshots.push((tick, (player.position.x, player.position.y, player.action)));
        }
    }
    assert_eq!(snapshots[0], (362, (128, 176, PlayerAction::Standing)));
    assert_eq!(snapshots[1], (400, (128, 176, PlayerAction::Standing)));
    assert_eq!(snapshots[2], (801, (128, 176, PlayerAction::Standing)));
    assert_eq!(snapshots[3], (804, (128, 176, PlayerAction::Running)));
    assert_eq!(snapshots[4], (805, (129, 177, PlayerAction::Running)));
    assert_eq!(snapshots[5], (810, (134, 177, PlayerAction::Running)));
    assert_eq!(snapshots[6], (900, (134, 177, PlayerAction::Standing)));
}

#[test]
fn intro_lock_timer_phase_matches_early_start_route() {
    // 100% TAS 路线：f9/f18 START、f420 起左；玩家 f30 就绪，TimerDelay 相位=6，
    // 锁 438 tick（FCEUX f468 Running、f469 位移）。标准 f362 就绪相位=8 → 440 tick。
    let mut sim = require_sim();
    let mut created = None;
    for tick in 1..=470u32 {
        let mut held = Buttons::none();
        if tick == 9 || tick == 18 {
            held.start = true;
        }
        if tick >= 420 {
            held.left = true;
        }
        let _ = tick_with(&mut sim, held);
        if sim.player().is_some() && created.is_none() {
            created = Some(tick);
        }
        if tick == 467 {
            let player = sim.player().expect("玩家已就绪");
            assert_eq!(player.position.x, 128);
            assert!(player.action != PlayerAction::Running);
        } else if tick == 468 {
            let player = sim.player().expect("玩家已就绪");
            assert_eq!(player.position.x, 128);
            assert_eq!(player.action, PlayerAction::Running);
        } else if tick == 469 {
            let player = sim.player().expect("玩家已就绪");
            assert_eq!(player.position.x, 127);
        }
    }
    assert_eq!(created, Some(30));
}

#[test]
fn jump_and_shoot_events_fire_at_tick_900_and_950() {
    let mut sim = require_sim();
    let mut events_at: Vec<(u32, Vec<GameEvent>)> = Vec::new();
    for tick in 1..=960u32 {
        let mut held = case_001_held(tick);
        if tick == 900 {
            held.jump = true;
        }
        if tick == 950 {
            held.shoot = true;
        }
        let events = tick_with(&mut sim, held);
        if !events.is_empty() {
            events_at.push((tick, events));
        }
        if tick == 900 {
            let player = sim.player().expect("玩家已就绪");
            assert_eq!(player.position.y, 176, "事件 tick 尚无垂直位移");
        }
        if tick == 960 {
            let player = sim.player().expect("玩家已就绪");
            assert_eq!(player.position.y, 177);
        }
    }
    assert_eq!(
        events_at,
        vec![
            (351, vec![GameEvent::GameModeChanged { mode: Mode::Game }]),
            (
                352,
                vec![GameEvent::PlayerDamaged {
                    health: Health { energy: 0 }
                }]
            ),
            (900, vec![GameEvent::PlayerJumped]),
            (950, vec![GameEvent::PlayerShot, GameEvent::PlayerBeamFired,],),
        ]
    );
    assert_eq!(sim.tick_count(), 960);
}

#[test]
fn new_projectile_does_not_move_on_the_firing_tick_and_moves_on_the_next() {
    let mut sim = require_sim();
    for tick in 1..=949u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    // tick 950 按下 B：本 tick 先 update_projectiles（槽空无运动），再 Player::tick 产生
    // fire 请求并落槽——新弹同 tick 不移动（§4.6 帧序）。
    let events = tick_with(
        &mut sim,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(events, vec![GameEvent::PlayerShot, GameEvent::PlayerBeamFired]);
    assert_eq!(
        sim.projectiles()[0].state,
        ProjectileState::NormalBeam,
        "新弹应在 tick 950 生成"
    );
    assert_eq!(
        sim.projectiles()[0].position,
        Position { x: 136, y: 170 },
        "新弹生成 tick 不移动（起点=origin+偏移 (8,-6)）"
    );

    // tick 951：无输入；先 update_projectiles 使既有弹前进 +4。
    assert!(tick_with(&mut sim, Buttons::none()).is_empty());
    assert_eq!(
        sim.projectiles()[0].position,
        Position { x: 140, y: 170 },
        "下一 tick 才按速度移动"
    );
    assert_eq!(sim.projectiles()[0].state, ProjectileState::NormalBeam);
}

#[test]
fn missile_toggle_takes_effect_on_next_tick_and_blocks_non_slot_zero_fire() {
    let mut sim = require_sim();
    for tick in 1..=809u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    sim.player.as_mut().expect("玩家就绪").missiles = 2;
    sim.player.as_mut().expect("玩家就绪").max_missiles = 2;

    // tick 810：SELECT+B 同 tick。开火使用旧模式（非导弹），SELECT 只在帧尾翻转模式。
    let held = Buttons {
        select: true,
        shoot: true,
        ..Buttons::none()
    };
    let events = tick_with(&mut sim, held);
    assert_eq!(sim.projectiles()[0].state, ProjectileState::NormalBeam);
    assert!(sim.player().expect("玩家").missile_mode);
    assert_eq!(events, vec![GameEvent::PlayerShot, GameEvent::PlayerBeamFired]);

    // tick 811：松开；普通弹继续飞行。
    assert!(tick_with(&mut sim, Buttons::none()).is_empty());
    assert_eq!(sim.projectiles()[0].state, ProjectileState::NormalBeam);

    // tick 812：导弹模式已生效，但槽 0 被占、首空槽为槽 1 → ROM 07:D1F7 整次开火退出。
    let events = tick_with(
        &mut sim,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert!(events.is_empty(), "导弹模式下槽 0 被占不应发射任何弹: {events:?}");
    assert_eq!(sim.projectiles()[1].state, ProjectileState::Empty);

    // 清空槽 0 后重按：下一 tick 首空槽为槽 0 → 导弹（消耗 1 发，模式保持）。
    assert!(tick_with(&mut sim, Buttons::none()).is_empty());
    sim.weapons.projectiles[0] = Projectile::empty();
    let events = tick_with(
        &mut sim,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(sim.projectiles()[0].state, ProjectileState::Missile);
    assert_eq!(sim.player().expect("玩家").missiles, 1);
    assert!(sim.player().expect("玩家").missile_mode);
    assert_eq!(events, vec![GameEvent::PlayerShot, GameEvent::PlayerMissileFired]);
}

#[test]
fn samus_palette_request_follows_intro_and_missile_changes() {
    let mut sim = require_sim();
    // 开场锁完成前不触发 SamusIntro 的 SelectSamusPalette。
    for tick in 1..=800u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    assert_eq!(sim.elevator_system().palette_request, 0);

    // f801 开场淡入完成：SamusIntro 07:C9DE `jsr SelectSamusPalette`
    // （无装备、非导弹模式 → 2 = Palette01）。
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.elevator_system().palette_request, 2);

    // SELECT 切换导弹模式：CheckMissileToggle 07:DB17 尾 `jmp SelectSamusPalette`
    // （导弹模式 → 4 = Palette03）。
    let player = sim.player_mut().expect("玩家");
    player.missiles = 1;
    player.max_missiles = 1;
    tick_with(
        &mut sim,
        Buttons {
            select: true,
            ..Buttons::none()
        },
    );
    assert!(sim.player().expect("玩家").missile_mode);
    assert_eq!(sim.elevator_system().palette_request, 4);

    // 最后一发导弹：LaunchMissile 07:D33E 清 MissileToggle 后刷新调色板回 2。
    let events = tick_with(
        &mut sim,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert!(!sim.player().expect("玩家").missile_mode);
    assert_eq!(sim.elevator_system().palette_request, 2);
    assert!(events.contains(&GameEvent::PlayerMissileFired));
}

#[test]
fn death_timeline_exposes_game_over_outcome_after_explosion_frames() {
    let mut sim = require_sim();
    for tick in 1..=802u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    let player = sim.player.as_mut().expect("玩家就绪");
    let events = player.apply_damage(
        768,
        DamageSource::SkreeProjectile {
            same_column: false,
            from_left: true,
        },
    );
    assert!(events.contains(&PlayerEvent::Died));
    assert_eq!(player.action, PlayerAction::Dead);
    assert_eq!(sim.outcome(), None);

    // Dead 持续 49 tick 后切 Exploding：受击后的 i-frame 闪烁在偶数
    // FrameCount 隐藏 Samus（`CheckHealthStatus 07:CDFA` 置 animFrame=FrameNone），
    // `ObjectCounter` 只在可见帧递增（25 个可见爆炸帧 → 本场景 48/49 tick，随死期
    // FrameCount 偶数帧隐藏的相位而定；本测试为 49 tick）。
    for _ in 0..48 {
        tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.outcome(), None);
    }
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.player().expect("玩家").action, PlayerAction::Exploding);
    assert_eq!(sim.outcome(), None);

    // Exploding 持续 40 tick 后请求 GameOverRequest。
    for _ in 0..39 {
        tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.outcome(), None);
    }
    tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.outcome(), Some(Outcome::GameOverRequest));
}

#[test]
fn event_order_is_fixed_for_events_in_the_same_tick() {
    let mut events = Vec::new();
    push_event(&mut events, GameEvent::PlayerShot);
    push_event(&mut events, GameEvent::PlayerJumped);
    push_event(&mut events, GameEvent::GameModeChanged { mode: Mode::Game });
    assert_eq!(
        events,
        vec![
            GameEvent::GameModeChanged { mode: Mode::Game },
            GameEvent::PlayerJumped,
            GameEvent::PlayerShot,
        ]
    );
}

#[test]
fn deterministic_replay_produces_identical_events_and_state() {
    fn run() -> (
        Vec<(u32, Vec<GameEvent>)>,
        Vec<(Mode, TitlePhase, Option<(Position, u16)>)>,
    ) {
        let mut sim = Sim::new().expect("起始房间内容应可加载");
        let mut events = Vec::new();
        let mut states = Vec::new();
        for tick in 1..=960u32 {
            let mut held = case_001_held(tick);
            if (800..=820).contains(&tick) {
                held.right = true;
            }
            if tick == 900 {
                held.jump = true;
            }
            if tick == 950 {
                held.shoot = true;
            }
            let produced = tick_with(&mut sim, held);
            if !produced.is_empty() {
                events.push((tick, produced));
            }
            states.push((
                sim.mode(),
                sim.title_phase(),
                sim.player().map(|p| (p.position, p.health.energy)),
            ));
        }
        (events, states)
    }

    let first = run();
    let second = run();
    assert_eq!(first, second);
    assert_eq!(first.0.len(), 4);
}

#[test]
fn accessors_and_provisions_setters_reflect_semantic_state() {
    let mut sim = require_sim();
    assert!(sim.player().is_none());
    assert!(sim.abilities().is_none());
    assert!(sim.destroyed_tiles().is_empty());
    assert_eq!(sim.outcome(), None);
    assert!(sim
        .projectiles()
        .iter()
        .all(|projectile| projectile.state == ProjectileState::Empty));

    for tick in 1..=362u32 {
        let _ = tick_with(&mut sim, case_001_held(tick));
    }
    assert_eq!(sim.mode(), Mode::Game);
    assert_eq!(sim.abilities(), Some(AbilitySet::empty()));

    let player = sim.player_mut().expect("f362 玩家应已创建");
    player.set_energy(999);
    player.set_abilities(
        AbilitySet::empty()
            .with(AbilitySet::MISSILES)
            .with(AbilitySet::WAVE_BEAM)
            .with(AbilitySet::ICE_BEAM),
    );
    player.set_missiles(2);
    player.set_max_missiles(4);
    player.set_missile_mode(true);

    let player = sim.player().expect("玩家应仍在场");
    assert_eq!(player.health.energy, 999);
    assert!(!player.low_health_beep);
    assert_eq!(
        sim.abilities(),
        Some(
            AbilitySet::empty()
                .with(AbilitySet::MISSILES)
                .with(AbilitySet::WAVE_BEAM)
                .with(AbilitySet::ICE_BEAM)
        )
    );
    assert_eq!(player.gear_from_abilities(), 64 | 128);
    assert_eq!(player.missiles, 2);
    assert_eq!(player.max_missiles, 4);
    assert!(player.missile_mode);
    assert_eq!(sim.outcome(), None);
    assert!(sim
        .projectiles()
        .iter()
        .all(|projectile| projectile.state == ProjectileState::Empty));
}

#[test]
fn horizontal_walk_scrolls_at_right_threshold_loads_neighbor_and_swaps_page() {
    let mut sim = require_sim();
    // 开场：f310/f350 START → f351 Game → f362 player → f802 控制解锁。
    for tick in 1..=801u32 {
        let held = if tick == 310 || tick == 350 {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        let _ = tick_with(&mut sim, held);
    }
    let header = game_data::assets::area_header(0);
    let start_map = (sim.map_x(), sim.map_y());
    assert_eq!(start_map, (header.map_x, header.map_y));
    let start_layout = sim.room_layout().clone();
    let right_room = crate::world::world_room_number(header.map_x + 1, header.map_y).expect("起始房右邻房必须存在");
    let expected_next = RoomState::load(
        0,
        right_room,
        header.map_x + 1,
        header.map_y,
        game_domain::ScrollDirection::Right,
    )
    .expect("右邻房应能加载");

    let right = Buttons {
        right: true,
        ..Buttons::none()
    };
    let mut reached_scroll = false;
    let mut reached_swap = false;
    for _ in 0..800u32 {
        let _ = tick_with(&mut sim, right);
        let player = sim.player().expect("玩家应存在");
        if sim.scroll_x() > 0 && !reached_scroll {
            reached_scroll = true;
            assert_eq!(sim.scroll_direction(), game_domain::ScrollDirection::Right);
            assert_eq!(sim.map_x(), header.map_x + 1);
            assert_eq!(sim.contract_room_number(), right_room);
            assert_eq!(sim.room_layout(), &start_layout, "载房窗内旧房页仍承担碰撞");
            assert_eq!(sim.room_state().layout, start_layout);
        }
        if player.position.x >= 256 && !reached_swap {
            reached_swap = true;
            // 玩家绝对 x 越过 256 后进入邻房显示页，活动碰撞/房间格切到邻房。
            assert_eq!(sim.room_state().active_page(), 1);
            assert_eq!(sim.room_layout(), &expected_next.layout);
            assert_eq!(
                sim.world().room,
                Some(game_domain::RoomKey::new(AreaId::from_raw(0), right_room))
            );
            assert!(sim.scroll_x() > 0);
        }
        if reached_scroll && reached_swap {
            break;
        }
    }
    assert!(reached_scroll, "右行应触发滚屏并加载右邻房");
    assert!(reached_swap, "继续右行越过 256 像素后应切换显示页");
}
#[test]
fn walking_scroll_trigger_clears_target_page_tile_blasts() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        let held = if tick == 310 || tick == 350 {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        let _ = tick_with(&mut sim, held);
    }
    let right = Buttons {
        right: true,
        ..Buttons::none()
    };
    let mut checked = false;
    for _ in 0..800u32 {
        // 两页各放一个等待复原的槽（routine 3，不写布局）。
        for page in 0..2u8 {
            sim.tile_blasts.slots[usize::from(page)] = crate::tile_blast::TileBlastSlot {
                routine: 3,
                page,
                delay: 80,
                ..crate::tile_blast::TileBlastSlot::default()
            };
        }
        let _ = tick_with(&mut sim, right);
        let scroll = sim.player().expect("玩家应存在").scroll_state();
        if scroll.runtime.pending_room.is_some() {
            let target_page = (scroll.runtime.display_page ^ scroll.viewport.direction.code()) & 1;
            let other_page = target_page ^ 1;
            assert_eq!(
                sim.tile_blasts.slots[usize::from(target_page)].routine,
                0,
                "走动滚屏触发拍应清目标名表页的 TileBlast 槽"
            );
            assert_eq!(
                sim.tile_blasts.slots[usize::from(other_page)].routine,
                3,
                "另一页槽应保留"
            );
            checked = true;
            break;
        }
    }
    assert!(checked, "右行应触发走动滚屏");
}

#[test]
fn area_switch_keeps_room_and_tile_blasts() {
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    sim.world.viewport.direction = game_domain::ScrollDirection::Down;
    let mut runtime = crate::elevator::ElevatorRuntime::new(2, 0);
    runtime.phase = ElevatorPhase::Transition;
    sim.elevators.elevator = Some(runtime);
    for page in 0..2u8 {
        sim.tile_blasts.slots[usize::from(page)] = crate::tile_blast::TileBlastSlot {
            routine: 3,
            page,
            delay: 80,
            ..crate::tile_blast::TileBlastSlot::default()
        };
    }
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.world().area, game_domain::AreaId::from_raw(2));
    assert_eq!(sim.room_state().active_page(), 0, "换区不重载房间");
    assert_eq!(
        sim.tile_blasts.slots[0].routine, 3,
        "换区不清旧房间瓦片爆槽（ElevatorD8BF 不调 DeleteOffscreenRoomSprites）"
    );
    assert_eq!(sim.tile_blasts.slots[1].routine, 3, "另一页槽应保留");
}

#[test]
fn door_scroll_advances_two_pixels_per_tick_in_sim() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    let header = game_data::assets::area_header(0);
    sim.world.viewport.scroll_x = 240;
    sim.world.viewport.map_x = header.map_x;
    sim.world.viewport.map_y = header.map_y;
    sim.world.viewport.direction = game_domain::ScrollDirection::Right;
    let mut player = Player::new_ready();
    player.position.x = 200;
    player.door_data = 1;
    sim.player = Some(player);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.door_entry_status(), 129);
    for _ in 0..18 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.door_entry_status(), 1);
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(
        sim.scroll_x(),
        242,
        "门滚屏每 tick 两次 1px（2px/帧），缺少一次会被本断言捕获"
    );
}

#[test]
fn applying_scroll_after_tick_loads_neighbor_page_and_advances_door_page() {
    let mut sim = require_sim();
    sim.mode = Mode::Game;
    sim.entering_remaining = 0;
    sim.intro_lock_remaining = 0;
    let header = game_data::assets::area_header(0);
    let right_room = crate::world::world_room_number(header.map_x + 1, header.map_y).expect("起始房右邻房必须存在");
    let mut player = Player::new_ready();
    player.position.x = 300;
    sim.player = Some(player);
    sim.world.viewport.scroll_x = 44;
    sim.world.viewport.map_x = header.map_x + 1;
    sim.world.viewport.map_y = header.map_y;
    sim.world.viewport.direction = game_domain::ScrollDirection::Right;
    let mut runtime = crate::scroll::ScrollRuntime::new(game_domain::ScrollDirection::Right);
    runtime.pending_room = Some(right_room);
    let scroll = ScrollState::from_parts(sim.world.viewport, runtime);
    sim.apply_scroll_after_tick(scroll, false);
    assert!(sim.room_load_window_remaining() > 0, "邻房请求触发载房冻结窗");
    while sim.room_load_window_remaining() > 0 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    assert!(sim.room_state().other_layout.is_some(), "邻房内容应载入另一显示页");
    assert_eq!(
        sim.world().room,
        Some(game_domain::RoomKey::new(AreaId::from_raw(0), right_room))
    );
    assert_eq!(sim.room_state().active_page(), 1);
    assert_eq!(sim.door_system().active_page(), 1);
}

#[test]
fn door_scroll_room_load_window_interleaves_second_room_scroll_call() {
    let mut sim = require_sim();
    let mut observed = Vec::new();
    let mut entry_at_1456 = (0u8, 0u8, 0u8);
    for frame in 1..=1600u32 {
        let _ = tick_with(&mut sim, door_route_held(frame));
        if (1324..=1332).contains(&frame) {
            observed.push((frame, sim.scroll_x(), sim.map_x(), sim.contract_room_number()));
        }
        if frame == 1456 {
            entry_at_1456 = (
                sim.door_system().entry_status(),
                sim.scroll_x(),
                sim.door_system().scroll_status(),
            );
        }
    }
    assert_eq!(
        observed.iter().map(|(_, sx, _, _)| *sx).collect::<Vec<_>>(),
        vec![1, 1, 2, 2, 4, 6, 8, 10, 12],
        "门滚动首帧 +1、载房窗期间交替一拍后恢复 +2/帧"
    );
    assert!(observed.iter().all(|(_, _, map_x, _)| *map_x == 6));
    assert_eq!(entry_at_1456, (5, 0, 1));
    let player = sim.player().expect("玩家应仍在房间");
    assert_eq!(sim.contract_room_number(), 255);
    assert_eq!(sim.room_state().room, 24);
    assert_eq!((player.position.x & 255, player.position.y & 255), (53, 113));
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(sim.door_system().entry_status(), 0);
}

#[test]
fn entering_door_ignores_movement_jump_and_shot_inputs() {
    let mut sim = require_sim();
    let mut entered = false;
    for frame in 1..=1320u32 {
        let mut held = door_route_held(frame);
        if entered {
            held.right = true;
            held.jump = true;
            held.shoot = true;
            held.down = true;
        }
        let events = tick_with(&mut sim, held);
        if frame == 1305 {
            assert_eq!(sim.player().expect("玩家").action, PlayerAction::EnteringDoor);
            entered = true;
        }
        if entered {
            assert!(
                events.is_empty(),
                "门过渡期间输入不应产生事件（frame {frame}: {events:?}）"
            );
            assert_eq!(
                sim.player().expect("玩家").action,
                PlayerAction::EnteringDoor,
                "门过渡期间动作不应被输入改变（frame {frame}）"
            );
        }
    }
    assert!(entered);
}

#[test]
fn task7_initial_room_loads_crawlers_and_activates_after_intro_lock() {
    let mut sim = require_sim();
    let initial = sim.enemy_slots();
    assert_eq!(initial[4].status, 1);
    assert_eq!(initial[4].enemy_type, 5);
    assert_eq!((initial[4].x, initial[4].y), (188, 40));
    assert_eq!(initial[5].status, 1);
    assert_eq!(initial[5].enemy_type, 5);
    assert_eq!((initial[5].x, initial[5].y), (92, 40));
    assert_eq!(initial.iter().filter(|slot| slot.status != 0).count(), 2);
    assert_eq!(sim.enemy_pool().pickup_missile_qty_max, 39);
    assert_eq!(sim.enemy_pool().pickup_energy_qty_max, 39);
    assert_eq!(sim.enemy_pool().pickup_missile_qty_cur, 0);
    assert_eq!(sim.enemy_pool().pickup_energy_qty_cur, 0);

    for tick in 1..=801u32 {
        let _ = tick_with(&mut sim, case_001_held(tick));
    }
    assert_eq!(sim.enemy_slots()[4].status, 1, "开场控制锁/进入过渡期间敌人不应激活");
    assert_eq!(sim.enemy_slots()[5].status, 1);
    assert_eq!((sim.enemy_slots()[4].x, sim.enemy_slots()[5].x), (188, 92));

    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.enemy_slots()[4].status, 2, "f802 槽4应转 Active");
    assert_eq!((sim.enemy_slots()[4].x, sim.enemy_slots()[4].y), (188, 40));
    assert_eq!(sim.enemy_slots()[5].status, 1, "f802 槽5仍 Resting");
    assert_eq!((sim.enemy_slots()[5].x, sim.enemy_slots()[5].y), (92, 40));

    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.enemy_slots()[4].status, 2, "f803 槽4应转 Active");
    assert_eq!((sim.enemy_slots()[4].x, sim.enemy_slots()[4].y), (189, 40));
    assert_eq!(sim.enemy_slots()[5].status, 2);
    assert_eq!((sim.enemy_slots()[5].x, sim.enemy_slots()[5].y), (92, 40));
}

#[test]
fn task7_rng_steps_on_normal_ticks_and_not_in_room_load_window() {
    let mut sim = require_sim();
    let mut expected = RngState::new();
    for _ in 0..16 {
        let _ = tick_with(&mut sim, Buttons::none());
        assert_eq!(sim.rng.random_number_1, expected.random_number_1);
        assert_eq!(sim.rng.random_number_2, expected.random_number_2);
    }
    expected.step();
    let _ = tick_with(&mut sim, Buttons::none());
    assert_eq!(sim.rng.random_number_1, expected.random_number_1);
    assert_eq!(sim.rng.random_number_2, expected.random_number_2);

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
    assert!(frozen_at.is_some(), "滚动跨房应打开载房窗");
    // 触发拍后的窗口内（预冻结 / 完成 / 末冻拍）：RNG 不步进。
    // 完成拍会装载新房间敌人记录（合法变化）；末冻拍（remaining_before == 1）不得推进敌人。
    while sim.room_load_window_remaining() > 0 {
        let remaining_before = sim.room_load_window_remaining();
        let rng_before = sim.rng.clone();
        let slots_before: Vec<_> = sim
            .enemy_slots()
            .iter()
            .map(|slot| (slot.status, slot.x, slot.y))
            .collect();
        let _ = tick_with(
            &mut sim,
            Buttons {
                right: true,
                ..Buttons::none()
            },
        );
        assert_eq!(
            sim.rng.random_number_1, rng_before.random_number_1,
            "载房窗内 RNG 不得步进"
        );
        assert_eq!(
            sim.rng.random_number_2, rng_before.random_number_2,
            "载房窗内 RNG 不得步进"
        );
        if remaining_before == 1 {
            let slots_after: Vec<_> = sim
                .enemy_slots()
                .iter()
                .map(|slot| (slot.status, slot.x, slot.y))
                .collect();
            assert_eq!(slots_after, slots_before, "载房窗末冻拍不得推进敌人");
        }
    }
}

#[test]
fn task7_room_load_reloads_room_enemies_and_preserves_pickup_quota() {
    let mut sim = require_sim();
    sim.enemies.pickup_missile_qty_max = 18;
    sim.enemies.pickup_missile_qty_cur = 3;
    sim.enemies.pickup_energy_qty_max = 85;
    sim.enemies.pickup_energy_qty_cur = 4;
    // 空槽 1 写入非零 En 本体残留，验证 DestroyEnemies 只清 Extra。
    sim.enemies.enemies[1].x = 99;
    sim.enemies.enemies[1].y = 77;
    sim.enemies.enemies[1].speed_x = 37;
    sim.enemies.enemies[1].health = 9;
    let mut hit_window = false;
    for tick in 1..=900u32 {
        let mut held = case_001_held(tick);
        if tick >= 802 {
            held.right = true;
        }
        let _ = tick_with(&mut sim, held);
        if sim.room_load_window_remaining() > 0 {
            hit_window = true;
            break;
        }
    }
    assert!(hit_window, "应触发邻房载入窗");
    while sim.room_load_window_remaining() > 0 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.room_state().room, 20);
    // 滚屏进房 LoadEnemy 只填空闲槽：room20 的记录槽 2 装入 Skree；
    // 槽 4/5 被 room9 Crawler 占用且可见，保留旧敌；空槽 1 的 En 本体残留保留。
    let slots = sim.enemy_slots();
    assert_eq!(slots[2].status, 1);
    assert_eq!(slots[2].enemy_type, 4);
    assert_eq!((slots[2].x, slots[2].y, slots[2].name_table_page), (140, 56, 1));
    assert_eq!(slots[4].status, 2);
    assert_eq!(slots[4].enemy_type, 5);
    assert_eq!(slots[5].status, 2);
    assert_eq!(slots[5].enemy_type, 5);
    assert_eq!(slots[0].status, 0);
    assert_eq!(slots[1].status, 0);
    assert_eq!(slots[3].status, 0);
    assert_eq!(slots[1].x, 99);
    assert_eq!(slots[1].y, 77);
    assert_eq!(slots[1].speed_x, 37);
    assert_eq!(slots[1].health, 9);
    assert_eq!(sim.enemy_pool().pickup_missile_qty_max, 18);
    assert_eq!(sim.enemy_pool().pickup_missile_qty_cur, 3);
    assert_eq!(sim.enemy_pool().pickup_energy_qty_max, 85);
    assert_eq!(sim.enemy_pool().pickup_energy_qty_cur, 4);
}

#[test]
fn task7_switch_area_clears_enemy_slots_and_keeps_body_residue() {
    let mut sim = require_sim();
    let mut hit_window = false;
    for tick in 1..=900u32 {
        let mut held = case_001_held(tick);
        if tick >= 802 {
            held.right = true;
        }
        let _ = tick_with(&mut sim, held);
        if sim.room_load_window_remaining() > 0 {
            hit_window = true;
            break;
        }
    }
    assert!(hit_window);
    while sim.room_load_window_remaining() > 0 {
        let _ = tick_with(&mut sim, Buttons::none());
    }
    assert_eq!(sim.room_state().room, 20);
    sim.enemies.enemies[1].x = 77;
    sim.enemies.enemies[1].y = 88;
    sim.enemies.enemies[1].speed_x = 37;
    sim.enemies.pickup_missile_qty_max = 18;
    sim.enemies.pickup_missile_qty_cur = 3;
    sim.switch_area(game_domain::AreaId::from_raw(1));
    assert_eq!(sim.world().area, game_domain::AreaId::from_raw(1));
    assert_eq!(sim.room_state().room, 20, "换区不重载房间");
    // `DestroyEnemies 07:C8BB` 清 Extra 槽（status/type 等）；En 本体残留保留。
    let slots = sim.enemy_slots();
    for slot in slots {
        assert_eq!(slot.status, 0, "换区清敌人 Extra 槽");
        assert_eq!(slot.enemy_type, 0);
    }
    assert_eq!(sim.enemy_slots()[1].x, 77, "En 本体残留保留");
    assert_eq!(sim.enemy_slots()[1].y, 88);
    assert_eq!(sim.enemy_slots()[1].speed_x, 37);
    assert_eq!(sim.enemy_pool().pickup_missile_qty_max, 18);
    assert_eq!(sim.enemy_pool().pickup_missile_qty_cur, 3);
}

#[test]
fn elevator_area_switch_to_area_without_current_room_keeps_room_and_scroll() {
    // `ElevatorD8BF 07:D8BF`（`refs/m1disasm/SRC/prg7_engine.asm:4980`）：换区只切
    // 区域指针并清敌，不载房——Tourian（area 3）没有 Brinstar 当前房号，不得因按旧
    // 房号重载而 panic；room/scroll/map 上下文保留，敌人 Extra 槽清空。
    let mut sim = require_sim();
    for tick in 1..=801u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    let room_before = sim.room_state().room;
    let viewport_before = sim.world().viewport;
    let blocks_before = sim.world().scroll.scroll_blocks;
    sim.switch_area(AreaId::from_raw(3));
    assert_eq!(sim.world().area, AreaId::from_raw(3));
    assert_eq!(sim.room_state().room, room_before);
    assert_eq!(sim.world().viewport, viewport_before);
    assert_eq!(sim.world().scroll.scroll_blocks, blocks_before);
    for slot in sim.enemy_slots() {
        assert_eq!(slot.status, 0, "DestroyEnemies 清敌槽");
    }
}
