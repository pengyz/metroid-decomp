//! `player` 测试 part 3（原 `crates/game-core/src/player.rs` 测试按原顺序切分）。

use super::*;

#[test]
fn import_snapshot_rejects_invalid_door_fields_without_mutation() {
    let mut player = Player::new_ready();
    let before = player.export_snapshot();
    let mut bad = before.clone();
    bad.door_data = 3;
    assert!(!player.import_snapshot(&bad));
    assert_eq!(player.export_snapshot(), before);
    let mut bad = before.clone();
    bad.door_direction = 0;
    assert!(!player.import_snapshot(&bad));
    assert_eq!(player.export_snapshot(), before);
}

// ---- Phase 1 M2 Task 3：现代下蹲状态机 ----

#[test]
fn modern_crouch_enters_from_standing_on_changed_down() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
    assert_eq!(player.modern_crouch_timer, 0);
    assert_eq!(player.action, PlayerAction::Standing);
    // 保持按住 down 不站起、不变形。
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn modern_crouch_enters_from_aiming_up_on_changed_down() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::AimingUp);
    let down_while_up = Buttons {
        up: true,
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down_while_up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn modern_running_with_down_does_not_crouch() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    for _ in 0..6 {
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    }
    assert_eq!(player.action, PlayerAction::Running);
    let right_down = Buttons {
        right: true,
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(right_down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.action, PlayerAction::Running);
}

#[test]
fn modern_crouch_stands_up_on_changed_up_and_respects_diagonal_lock() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);

    // 斜下锁定（DiagonalAim::Down）时按上不站起。
    player.diagonal_aim_state = DiagonalAim::Down;
    player.modern_aim = ModernAim::DiagonalDown;
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);

    // 无锁定时按上站起：按 MZM `SamusSetPose` timer=6，先回到 Standing，6 帧后才 AimingUp。
    player.diagonal_aim_state = DiagonalAim::None;
    player.modern_aim = ModernAim::Forward;
    prev = Buttons::none();
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.modern_crouch_timer, 6);
    assert_eq!(player.action, PlayerAction::Standing);
    for expected in (1..=5u8).rev() {
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, expected);
        assert_eq!(player.action, PlayerAction::Standing);
    }
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_crouch_timer, 0);
    assert_eq!(player.action, PlayerAction::AimingUp);
}

#[test]
fn modern_crouch_timer_stands_on_seventh_held_tick() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    for tick in 1..=6u8 {
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
        assert_eq!(player.modern_pose, ModernPose::Crouching, "tick {tick} 仍应下蹲");
        assert_eq!(player.modern_crouch_timer, tick, "tick {tick} 计时");
    }
    let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    // MZM `SamusStanding` 每帧递减 `timer`：站起时保留计时值（6），随后逐帧回 0，
    // 站起后短时窗口内不会立刻正上瞄准。
    assert_eq!(player.modern_crouch_timer, 6);
}

#[test]
fn modern_crouch_timer_resets_when_forward_released() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    for _ in 0..2 {
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    }
    assert_eq!(player.modern_crouch_timer, 2);
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_crouch_timer, 0);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
}

#[test]
fn modern_crouch_jump_requires_headroom() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    let jump = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(jump, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.action, PlayerAction::Jumping);
    assert!(tick.events.contains(&PlayerEvent::Jumped));

    // 低天花板（真实地面蹲姿中心 y=181 → 站立中心 y=177、站立盒顶 162 所在行 20 固实）阻止蹲跳。
    let low = modern_low_ceiling_room();
    let mut blocked = modern_player(ModernRules::phase1());
    blocked.position = Position { x: 128, y: 181 };
    blocked.modern_pose = ModernPose::Crouching;
    blocked.action = PlayerAction::Standing;
    let mut prev = Buttons::none();
    let tick = blocked.tick(&edge_intent(jump, &mut prev), &low);
    assert_eq!(blocked.modern_pose, ModernPose::Crouching);
    assert_eq!(blocked.action, PlayerAction::Standing);
    assert!(!tick.events.contains(&PlayerEvent::Jumped));
}

#[test]
fn modern_crouch_stand_up_and_timer_blocked_by_low_ceiling() {
    let low = modern_low_ceiling_room();
    let mut player = modern_player(ModernRules::phase1());
    player.position = Position { x: 128, y: 181 };
    player.modern_pose = ModernPose::Crouching;
    player.action = PlayerAction::Standing;
    let mut prev = Buttons::none();
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &low);
    assert_eq!(player.modern_pose, ModernPose::Crouching, "低天花板阻止按上站起");

    // 按住面向前进方向时计时不递增（blocked 短路）。
    let mut player = modern_player(ModernRules::phase1());
    player.position = Position { x: 128, y: 181 };
    player.modern_pose = ModernPose::Crouching;
    player.action = PlayerAction::Standing;
    let mut prev = Buttons::none();
    let _ = player.tick(&edge_intent(right_only(), &mut prev), &low);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.modern_crouch_timer, 0);
}

#[test]
fn modern_crouch_morphs_only_with_morph_ball_and_second_down() {
    let layout = floor_room();
    // 持变形球：再次按下 down → Rolling。
    let mut with_morph = modern_player(ModernRules::phase1());
    with_morph.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = with_morph.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(with_morph.modern_pose, ModernPose::Crouching);
    let _ = with_morph.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    let _ = with_morph.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(with_morph.action, PlayerAction::Rolling);
    assert_eq!(with_morph.modern_pose, ModernPose::Standing);

    // 无变形球：再次按下 down 不 Rolling，保持下蹲。
    let mut without_morph = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let _ = without_morph.tick(&edge_intent(down, &mut prev), &layout);
    let _ = without_morph.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    let _ = without_morph.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(without_morph.action, PlayerAction::Standing);
    assert_eq!(without_morph.modern_pose, ModernPose::Crouching);
}

#[test]
fn modern_crouch_turns_facing_and_stays_crouching() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    let left = Buttons {
        left: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(left, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.facing, Facing::Left);
}

#[test]
fn modern_crouch_forbids_up_aim_and_fires_forward() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    // 斜下锁定阻止站起；同帧开火保持向前（不因 up 变成正上）。
    player.diagonal_aim_state = DiagonalAim::Down;
    player.modern_aim = ModernAim::DiagonalDown;
    let up_shoot = Buttons {
        up: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(up_shoot, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Right,
            origin: Position { x: 128, y: 181 },
        })
    );
}

#[test]
fn modern_crouch_entry_fires_on_same_frame_edge() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Right,
            origin: Position { x: 128, y: 181 },
        })
    );
}

#[test]
fn modern_enabled_without_crouch_disables_nes_down_roll() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules {
        enabled: true,
        crouch: false,
        diagonal_aim: false,
        air_down_aim: false,
    });
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn modern_diagonal_aim_only_disables_nes_down_roll() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules {
        enabled: true,
        crouch: false,
        diagonal_aim: true,
        air_down_aim: false,
    });
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn modern_rules_off_keeps_nes_down_roll_behavior() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::off());
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.action, PlayerAction::Rolling);
}

#[test]
fn modern_state_resets_on_death_respawn_elevator_and_roll() {
    let dirty = |player: &mut Player| {
        player.action = PlayerAction::Standing;
        player.position.y += i32::from(CROUCH_CENTER_SHIFT);
        player.modern_pose = ModernPose::Crouching;
        player.modern_aim = ModernAim::DiagonalUp;
        player.diagonal_aim_state = DiagonalAim::Up;
        player.modern_crouch_timer = 4;
    };
    let assert_clean = |player: &Player, label: &str| {
        assert_eq!(player.modern_pose, ModernPose::Standing, "{label}: pose");
        assert_eq!(player.modern_aim, ModernAim::Forward, "{label}: aim");
        assert_eq!(player.diagonal_aim_state, DiagonalAim::None, "{label}: diagonal");
        assert_eq!(player.modern_crouch_timer, 0, "{label}: timer");
    };

    let mut player = modern_player(ModernRules::phase1());
    dirty(&mut player);
    player.reset_to_new_life();
    assert_clean(&player, "reset_to_new_life");
    assert_eq!(player.modern_rules(), ModernRules::phase1(), "重开保留规则集");

    dirty(&mut player);
    let _ = player.force_death();
    assert_clean(&player, "force_death");

    dirty(&mut player);
    let _ = player.force_explosion_death();
    assert_clean(&player, "force_explosion_death");

    dirty(&mut player);
    player.begin_elevator_ride();
    assert_clean(&player, "begin_elevator_ride");

    dirty(&mut player);
    player.finish_elevator_ride(&Buttons::none());
    assert_clean(&player, "finish_elevator_ride");

    dirty(&mut player);
    player.set_roll_pose();
    assert_clean(&player, "set_roll_pose");
}

// ---- Phase 1 M2 Task 4：蹲姿碰撞/受击高度 ----

#[test]
fn modern_crouch_hitbox_matches_mzm_top_and_keeps_feet() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    assert_eq!(player.collision_half_height(), HALF_HEIGHT);
    assert_eq!(player.standing_clearance_half_height(), HALF_HEIGHT);
    let standing_y = player.position.y;
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.radius_y, HALF_HEIGHT, "radius_y 不因现代下蹲改变");
    assert_eq!(player.collision_half_height(), CROUCH_HALF_HEIGHT);
    assert_eq!(player.standing_clearance_half_height(), HALF_HEIGHT);
    let crouched_y = player.position.y;
    assert_eq!(crouched_y, standing_y + i32::from(CROUCH_CENTER_SHIFT));
    // 对称半径映射：顶 (y+4)-11 = y-7（比站立 y-15 低 8px），底 (y+4)+11 = y+15（脚底不动）。
    assert_eq!(crouched_y - i32::from(CROUCH_HALF_HEIGHT), standing_y - 7);
    assert_eq!(
        crouched_y + i32::from(CROUCH_HALF_HEIGHT),
        standing_y + i32::from(HALF_HEIGHT)
    );
    // 蹲姿保持多帧不因半径变小而下坠（check_move_down 走蹲姿高度 11）。
    for _ in 0..5 {
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    }
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.position.y, crouched_y, "蹲姿脚底保持贴地");
    // 站起后中心/半径恢复。
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.position.y, standing_y);
    assert_eq!(player.collision_half_height(), HALF_HEIGHT);
}

#[test]
fn modern_crouch_rules_off_restores_standing_height() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    // 关闭规则：下一 tick 复位现代姿态并恢复站立中心。
    player.set_modern_rules(ModernRules::off());
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.position.y, 177);
    assert_eq!(player.collision_half_height(), HALF_HEIGHT);
}

#[test]
fn modern_crouch_jump_and_morph_restore_standing_center() {
    let layout = floor_room();
    // 蹲跳：同 tick 中心回到站立位置（净空按站立高度检查）。
    let mut jumper = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = jumper.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(jumper.position.y, 181);
    let jump = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let _ = jumper.tick(&edge_intent(jump, &mut prev), &layout);
    assert_eq!(jumper.action, PlayerAction::Jumping);
    assert_eq!(jumper.position.y, 177);
    assert_eq!(jumper.collision_half_height(), HALF_HEIGHT);

    // 蹲姿变形：中心回到站立位置后进入滚球流程。
    let mut morphing = modern_player(ModernRules::phase1());
    morphing.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut prev = Buttons::none();
    let _ = morphing.tick(&edge_intent(down, &mut prev), &layout);
    let _ = morphing.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    let _ = morphing.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(morphing.action, PlayerAction::Rolling);
    assert_eq!(morphing.position.y, 177);
}

#[test]
fn modern_crouch_low_ceiling_blocks_with_standing_clearance() {
    let low = modern_low_ceiling_room();
    let mut player = modern_player(ModernRules::phase1());
    // 真实地面蹲姿中心 y=181（站立中心 y=177、站立盒顶 162 所在行 20 固实）。
    player.position = Position { x: 128, y: 181 };
    player.modern_pose = ModernPose::Crouching;
    player.action = PlayerAction::Standing;
    let mut prev = Buttons::none();
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &low);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.position.y, 181, "被天花板阻止站起时不回退中心");
    // 同一蹲姿位置蹲跳被站立净空挡住。
    let mut prev = Buttons::none();
    let jump = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(jump, &mut prev), &low);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn modern_airborne_standing_does_not_enter_crouch() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.action = PlayerAction::Standing;
    player.position.y = 150;
    player.accel_y = FALL_ACCEL;
    player.on_ground = false;
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_ne!(player.action, PlayerAction::Rolling);
}

#[test]
fn modern_held_down_without_edge_does_not_enter_nes_roll() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    // 首 tick 前已按住 down、没有 changed.down 边沿：不进入下蹲，也不得直接 NES 滚球。
    let intent = InputIntent {
        held: down,
        changed: Buttons::none(),
        retrig: Buttons::none(),
    };
    let _ = player.tick(&intent, &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn modern_crouch_turn_preserves_timer_without_increment() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    for _ in 0..2 {
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    }
    assert_eq!(player.facing, Facing::Right);
    assert_eq!(player.modern_crouch_timer, 2);
    // 反向转向：timer 不重置也不递增（MZM 转身下蹲态不碰 timer）。
    let left = Buttons {
        left: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(left, &mut prev), &layout);
    assert_eq!(player.facing, Facing::Left);
    assert_eq!(player.modern_crouch_timer, 2);
    // 下一 tick 继续按住新前向：timer 继续递增。
    let _ = player.tick(&edge_intent(left, &mut prev), &layout);
    assert_eq!(player.modern_crouch_timer, 3);
}

#[test]
fn modern_rolling_in_air_keeps_forward_aim() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.action = PlayerAction::Rolling;
    player.position.y = 150;
    player.accel_y = FALL_ACCEL;
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let intent = InputIntent {
        held: down,
        changed: Buttons::none(),
        retrig: Buttons::none(),
    };
    let tick = player.tick(&intent, &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert!(tick.fire.is_none());
}

#[test]
fn modern_crouch_snapshot_stays_standing_radius_and_center() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.position.y, 181);
    let snapshot = player.export_snapshot();
    assert_eq!(snapshot.position.y, 177, "快照按站立中心保存");
    assert_eq!(snapshot.radius_y, HALF_HEIGHT);
    // 读档到新玩家：站姿、站立中心、半径 15。
    let mut restored = Player::new_ready();
    restored.import_snapshot(&snapshot);
    assert_eq!(restored.position.y, 177);
    assert_eq!(restored.radius_y, HALF_HEIGHT);
    assert_eq!(restored.modern_pose, ModernPose::Standing);
    assert_eq!(restored.collision_half_height(), HALF_HEIGHT);
}

#[test]
fn modern_fixed_new_encodes_twos_complement_q8() {
    assert_eq!(Fixed::new(2, 205).q8(), 717);
    assert_eq!(Fixed::new(-3, 51).q8(), -717);
    assert_eq!(Fixed::from_int(4).q8(), 1024);
    assert_eq!(Fixed::from_int(-4).q8(), -1024);
    assert_eq!(Fixed::new(2, 205).int_part(), 2);
    assert_eq!(Fixed::new(-3, 51).int_part(), -3);
}

#[test]
fn modern_aim_table_matches_spec_rows() {
    use AimPose::*;
    // diagonal 按住分支（任意姿态）：down → 斜下；否则 state None/Up 或 up → 斜上；
    // state Down 且未按 up → 保持斜下。
    assert_eq!(
        resolve_modern_aim(
            Standing,
            false,
            true,
            false,
            true,
            ModernAim::Forward,
            DiagonalAim::None,
            0
        ),
        (ModernAim::DiagonalDown, DiagonalAim::Down)
    );
    assert_eq!(
        resolve_modern_aim(
            Crouching,
            false,
            true,
            false,
            true,
            ModernAim::Forward,
            DiagonalAim::Up,
            0
        ),
        (ModernAim::DiagonalDown, DiagonalAim::Down)
    );
    assert_eq!(
        resolve_modern_aim(
            Standing,
            false,
            false,
            false,
            true,
            ModernAim::Forward,
            DiagonalAim::None,
            0
        ),
        (ModernAim::DiagonalUp, DiagonalAim::Up)
    );
    assert_eq!(
        resolve_modern_aim(
            Standing,
            false,
            false,
            false,
            true,
            ModernAim::DiagonalUp,
            DiagonalAim::Up,
            0
        ),
        (ModernAim::DiagonalUp, DiagonalAim::Up)
    );
    assert_eq!(
        resolve_modern_aim(
            Standing,
            true,
            false,
            false,
            true,
            ModernAim::DiagonalDown,
            DiagonalAim::Down,
            0
        ),
        (ModernAim::DiagonalUp, DiagonalAim::Up)
    );
    assert_eq!(
        resolve_modern_aim(
            Standing,
            false,
            false,
            false,
            true,
            ModernAim::DiagonalDown,
            DiagonalAim::Down,
            0
        ),
        (ModernAim::DiagonalDown, DiagonalAim::Down)
    );
    // diagonal 未按住：state 归 None，按姿态行判定。
    assert_eq!(
        resolve_modern_aim(
            Standing,
            true,
            false,
            false,
            false,
            ModernAim::DiagonalUp,
            DiagonalAim::Up,
            0
        ),
        (ModernAim::Up, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(Standing, true, false, false, false, ModernAim::Up, DiagonalAim::None, 1),
        (ModernAim::Forward, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Standing,
            false,
            false,
            false,
            false,
            ModernAim::Up,
            DiagonalAim::None,
            0
        ),
        (ModernAim::Forward, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Running,
            true,
            false,
            false,
            false,
            ModernAim::Forward,
            DiagonalAim::None,
            0
        ),
        (ModernAim::DiagonalUp, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Running,
            false,
            true,
            false,
            false,
            ModernAim::Forward,
            DiagonalAim::None,
            0
        ),
        (ModernAim::DiagonalDown, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Running,
            false,
            false,
            false,
            false,
            ModernAim::DiagonalDown,
            DiagonalAim::None,
            0
        ),
        (ModernAim::Forward, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Crouching,
            true,
            false,
            false,
            false,
            ModernAim::Up,
            DiagonalAim::None,
            0
        ),
        (ModernAim::Forward, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Crouching,
            false,
            true,
            false,
            false,
            ModernAim::DiagonalDown,
            DiagonalAim::None,
            0
        ),
        (ModernAim::Forward, DiagonalAim::None)
    );
    // 空中行（仅纯函数覆盖，接线留给 Task 7）。
    assert_eq!(
        resolve_modern_aim(Air, true, false, true, false, ModernAim::Forward, DiagonalAim::None, 0),
        (ModernAim::DiagonalUp, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(Air, true, false, false, false, ModernAim::Forward, DiagonalAim::None, 0),
        (ModernAim::Up, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(Air, false, true, true, false, ModernAim::Forward, DiagonalAim::None, 0),
        (ModernAim::DiagonalDown, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(Air, false, true, false, false, ModernAim::Forward, DiagonalAim::None, 0),
        (ModernAim::Down, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Air,
            false,
            false,
            true,
            false,
            ModernAim::DiagonalDown,
            DiagonalAim::None,
            0
        ),
        (ModernAim::Forward, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(
            Air,
            false,
            false,
            false,
            false,
            ModernAim::DiagonalUp,
            DiagonalAim::None,
            0
        ),
        (ModernAim::Forward, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(Air, false, false, false, false, ModernAim::Up, DiagonalAim::None, 0),
        (ModernAim::Up, DiagonalAim::None)
    );
    assert_eq!(
        resolve_modern_aim(Air, false, false, false, false, ModernAim::Down, DiagonalAim::None, 0),
        (ModernAim::Down, DiagonalAim::None)
    );
    // 开火方向映射。
    assert_eq!(fire_direction_for_aim(ModernAim::Forward), FireDirection::Forwards);
    assert_eq!(fire_direction_for_aim(ModernAim::Up), FireDirection::Upwards);
    assert_eq!(fire_direction_for_aim(ModernAim::DiagonalUp), FireDirection::DiagonalUp);
    assert_eq!(
        fire_direction_for_aim(ModernAim::DiagonalDown),
        FireDirection::DiagonalDown
    );
    assert_eq!(fire_direction_for_aim(ModernAim::Down), FireDirection::Downwards);
}

#[test]
fn modern_standing_up_aims_up_and_timer_delays_it_after_standing() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::AimingUp);
    assert_eq!(player.modern_aim, ModernAim::Up);
    // timer>0 时按上不立刻正上瞄准（MZM `SamusStanding`/`SamusAimCannon`）。
    player.modern_crouch_timer = 2;
    prev = Buttons::none();
    let tick = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(tick.fire, None, "此 tick 未按开火键");
    // 计时归零后重新按上 → 正上瞄准。
    for _ in 0..3 {
        prev = Buttons::none();
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    }
    let tick = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Up);
    assert_eq!(player.action, PlayerAction::AimingUp);
    let _ = tick;
}

#[test]
fn modern_running_up_and_down_aim_diagonally() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    for _ in 0..6 {
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    }
    assert_eq!(player.action, PlayerAction::Running);
    let right_up = Buttons {
        right: true,
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(right_up, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
    assert_eq!(player.action, PlayerAction::Running);
    let right_down = Buttons {
        right: true,
        down: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(right_down, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    assert_eq!(player.action, PlayerAction::Running);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    let _ = tick;
    // 松开上下 → 回前向。
    let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
}

#[test]
fn modern_diagonal_hold_latches_and_releases() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.set_modern_input(ModernInput { diagonal_aim: true });
    let mut prev = Buttons::none();
    // 按住 diag（无 down）→ 斜上，state Up。
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::Up);
    // diag+down → 斜下，state Down；松开 down 仍保持斜下。
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
    // 松开 diag → state None 并回前向。
    player.set_modern_input(ModernInput { diagonal_aim: false });
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
}

#[test]
fn modern_crouch_diagonal_aim_fires_diagonally_down() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    // 蹲姿 + diag 按住 + down + 开火 → 斜下开火；state Down。
    player.set_modern_input(ModernInput { diagonal_aim: true });
    let down_diag_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_diag_shoot, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::DiagonalDown,
            facing: Facing::Right,
            origin: Position { x: 128, y: 181 },
        })
    );
    // 松开 down 仍按住 diag → 保持斜下（不回落 Forward）。
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::Down);
    // 松开 diag → 前向。
    player.set_modern_input(ModernInput { diagonal_aim: false });
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
}

#[test]
fn modern_aiming_up_with_held_down_does_not_enter_nes_roll() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    let up_down = Buttons {
        up: true,
        down: true,
        ..Buttons::none()
    };
    // 站起瞬间 timer=6：6 帧内保持 Standing（不立刻 AimingUp），也不得进 NES Rolling。
    let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.modern_crouch_timer, 6);
    assert_eq!(player.action, PlayerAction::Standing);
    for expected in (1..=5u8).rev() {
        let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, expected);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(player.modern_pose, ModernPose::Standing);
    }
    // timer 归零后进入 AimingUp；继续按住 up+down（无 changed.down 边沿）
    // 不得经 `tick_aiming_up` 直接进 NES Rolling。
    let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
    assert_eq!(player.modern_crouch_timer, 0);
    assert_eq!(player.action, PlayerAction::AimingUp);
    for _ in 0..4 {
        let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
        assert_eq!(player.action, PlayerAction::AimingUp);
        assert_eq!(player.modern_pose, ModernPose::Standing);
    }
}

#[test]
fn modern_landing_with_held_up_and_down_does_not_roll() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    player.action = PlayerAction::Jumping;
    player.position.y = 150;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let up_down = Buttons {
        up: true,
        down: true,
        ..Buttons::none()
    };
    let mut landed = false;
    for _ in 0..120 {
        let _ = player.tick(&edge_intent(up_down, &mut prev), &layout);
        assert_ne!(player.action, PlayerAction::Rolling, "落地按住 up+down 不应滚球");
        if player.accel_y == 0 && player.position.y == 177 {
            landed = true;
        }
    }
    assert!(landed, "应能落回地面");
}

#[test]
fn modern_running_air_aims_down_and_fires_downwards() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.action = PlayerAction::Running;
    player.position.y = 80;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let down_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Down);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Downwards));
    assert_eq!(player.action, PlayerAction::Running);
}

#[test]
fn modern_landing_resets_air_aim_before_standing() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.action = PlayerAction::Jumping;
    player.position.y = 80;
    player.accel_y = 0;
    player.velocity_y = Fixed::from_int(1);
    player.modern_aim = ModernAim::DiagonalDown;
    let mut prev = Buttons::none();
    // accel_y == 0 且无输入：落地 settle_to_stand 后不得残留空中斜下瞄准。
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(player.modern_aim, ModernAim::Forward);
}

#[test]
fn modern_jumping_air_aim_matrix_and_fire() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.action = PlayerAction::Jumping;
    player.position.y = 80;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Down);
    let down_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::Jumping);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Downwards));
    // 松开 shoot 再按 down+right+shoot → 斜下开火。
    let down_right = Buttons {
        down: true,
        right: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down_right, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    let down_right_shoot = Buttons {
        down: true,
        right: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_right_shoot, &mut prev), &layout);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::DiagonalDown));
    // up+right+shoot → 斜上（动作保持 Jumping，不进 JumpingAimingUp）。
    let up_right = Buttons {
        up: true,
        right: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up_right, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
    let up_right_shoot = Buttons {
        up: true,
        right: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(up_right_shoot, &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::Jumping);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::DiagonalUp));
    // up 单独 → Up + JumpingAimingUp。
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Up);
    assert_eq!(player.action, PlayerAction::JumpingAimingUp);
    let up_shoot = Buttons {
        up: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(up_shoot, &mut prev), &layout);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Upwards));
    // diagonal 按住 → 斜上（state Up）。
    player.set_modern_input(ModernInput { diagonal_aim: true });
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::Up);
    // 松开 diag → 回前向。
    player.set_modern_input(ModernInput { diagonal_aim: false });
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
}

#[test]
fn modern_jumping_aiming_up_fires_diagonal_down_and_down() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    player.action = PlayerAction::JumpingAimingUp;
    player.anim_reset = ANIM_JUMP_POINT_UP;
    player.position.y = 80;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let down_right_shoot = Buttons {
        down: true,
        right: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_right_shoot, &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::JumpingAimingUp);
    assert_eq!(player.modern_aim, ModernAim::DiagonalDown);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::DiagonalDown));
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    let down_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Down);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Downwards));
}

#[test]
fn modern_air_aim_feature_masks_and_default_legacy() {
    let layout = floor_room();
    // 仅 air_down_aim：down→Down，up+forward 不产生斜上（回 Up）。
    let mut player = modern_player(ModernRules {
        enabled: true,
        crouch: false,
        diagonal_aim: false,
        air_down_aim: true,
    });
    player.action = PlayerAction::Jumping;
    player.position.y = 80;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Down);
    let up_right = Buttons {
        up: true,
        right: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up_right, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Up);
    // 仅 diagonal_aim（air_down_aim 关闭）：down 不生效（Forward），up+forward → DiagonalUp。
    let mut player = modern_player(ModernRules {
        enabled: true,
        crouch: false,
        diagonal_aim: true,
        air_down_aim: false,
    });
    player.action = PlayerAction::Jumping;
    player.position.y = 80;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    let _ = player.tick(&edge_intent(up_right, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::DiagonalUp);
    // 默认关闭：空中 down 保持旧行为（Forward 开火）。
    let mut player = modern_player(ModernRules::off());
    player.action = PlayerAction::Jumping;
    player.position.y = 80;
    player.accel_y = FALL_ACCEL;
    player.velocity_y = Fixed::from_int(1);
    let mut prev = Buttons::none();
    let down_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(down_shoot, &mut prev), &layout);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Forwards));
}

#[test]
fn modern_stand_from_crouch_sets_mzm_timer_six_and_delays_up_aim() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    // 蹲着按 up（进入时 timer=0）：按 MZM `SamusSetPose(SPOSE_STANDING)` 置 timer=6。
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.modern_crouch_timer, 6);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.action, PlayerAction::Standing);
    // 继续按住 up：`SamusStanding` 每帧先递减再瞄准，6 帧后才允许正上。
    for expected in (1..=5u8).rev() {
        let _ = player.tick(&edge_intent(up, &mut prev), &layout);
        assert_eq!(player.modern_crouch_timer, expected);
        assert_eq!(player.modern_aim, ModernAim::Forward);
        assert_eq!(player.action, PlayerAction::Standing);
    }
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_crouch_timer, 0);
    assert_eq!(player.modern_aim, ModernAim::Up);
    assert_eq!(player.action, PlayerAction::AimingUp);
}

#[test]
fn modern_crouch_timer_stand_from_forward_hold_also_resets_six() {
    let layout = floor_room();
    let mut player = modern_player(ModernRules::phase1());
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    // 按住前进方向 2 tick 使 timer=2，然后按上站起：timer 被重置为 6。
    for _ in 0..2 {
        let _ = player.tick(&edge_intent(right_only(), &mut prev), &layout);
    }
    assert_eq!(player.modern_crouch_timer, 2);
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.modern_crouch_timer, 6);
    assert_eq!(player.modern_aim, ModernAim::Forward);
}

#[test]
fn modern_standing_clearance_treats_out_of_bounds_rows_passable() {
    // 行 3 为地面（24..31），其余行可通行；站立中心 y=9（顶 -6 → 行 -1 → 行 31 出界）。
    let layout = room_with_passable(|row, _| row != 3);
    let mut player = modern_player(ModernRules::phase1());
    player.position = Position { x: 128, y: 9 };
    let mut prev = Buttons::none();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(down, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Crouching);
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let _ = player.tick(&edge_intent(up, &mut prev), &layout);
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.position.y, 9);
}
