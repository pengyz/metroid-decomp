//! `player` 测试 part 2（原 `crates/game-core/src/player.rs` 测试按原顺序切分）。

use super::*;

#[test]
fn dead_hit_tick_suppresses_blink_and_even_frames_hide_without_counting() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.apply_damage(
        768,
        DamageSource::EnemyBody {
            same_column: false,
            from_left: true,
        },
    );
    let mut prev = Buttons::none();
    // 第一死期 tick：受击分支（hit_pending）走 `IsSamusDead` 跳过闪烁。
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
    assert_eq!(player.invulnerable_frames, HIT_INVULNERABLE_FRAMES);
    // 即便 FC 为偶，被抑制的 tick 也不写 0xF7（例：NES f42075 animFrame=53）。
    player.apply_invincibility_blink(0);
    assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
    player.apply_explode_draw();
    assert_eq!(player.explode_draw_counter, 1);

    // 2026-12-26 下一 tick：非受击帧 CheckHealthStatus 递减并闪烁（FC 偶 → 0xF7），
    // 隐藏帧不递增 ObjectCounter（探针 f42077：counter 保持 2、animFrame=247）。
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
    player.apply_invincibility_blink(0);
    assert_eq!(player.animation_frame(), 247);
    player.apply_explode_draw();
    assert_eq!(player.explode_draw_counter, 1);

    // 下一次 UpdateObjAnim(1) 重新写 frame 53（animDelay 被闪烁清零后取新帧）。
    let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
    player.apply_invincibility_blink(1);
    player.apply_explode_draw();
    assert_eq!(player.explode_draw_counter, 2);
}

#[test]
fn explode_draw_stays_clear_outside_visible_explosion_frame() {
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.apply_damage(
        768,
        DamageSource::EnemyBody {
            same_column: false,
            from_left: true,
        },
    );
    assert_eq!(player.action, PlayerAction::Dead);
    // 死亡当拍 animFrame 仍为死前帧（此处 7），不递增计数。
    player.apply_explode_draw();
    assert_eq!(player.explode_draw_counter, 0);
    assert_eq!(player.action, PlayerAction::Dead);
}

#[test]
fn death_timeline_explodes_then_requests_game_over_and_resets() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.physics_active = true;
    let events = player.apply_damage(
        768,
        DamageSource::EnemyBody {
            same_column: false,
            from_left: true,
        },
    );
    assert_eq!(events.len(), 2);
    assert_eq!(events[1], PlayerEvent::Died);
    assert_eq!(player.action, PlayerAction::Dead);
    assert_eq!(player.death_frame_counter, 0);
    assert!(!player.game_over_requested());
    // 旧 `SetSamusExplode 07:CC8B`：animReset=animIndex=50（SamusExplode），
    // animDelay=0、ObjectCounter=0；animFrame 保留死前值（此处仍为正面站姿帧 7）。
    assert_eq!(player.animation_reset_index(), ANIM_SAMUS_EXPLODE);
    assert_eq!(player.explode_draw_counter, 0);
    assert_eq!(player.animation_frame(), 7);
    assert_eq!(player.jump_displacement, 80);

    let mut prev = Buttons::none();
    let held_right = right_only();
    // Dead 阶段每 tick：`UpdateObjAnim(1)` 写 frame 53；place7 可见帧递增
    // `ObjectCounter`；到第 25 个可见爆炸帧切 `Exploding`（旧 `sa_Dead2`）。
    // 这里用奇数 FrameCount 调闪烁（不隐藏），模拟无闪烁的连续可见帧。
    for i in 1..=24 {
        let tick = player.tick(&edge_intent(held_right, &mut prev), &layout);
        assert!(tick.events.is_empty());
        assert_eq!(player.action, PlayerAction::Dead, "dead tick {i}");
        assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
        player.apply_invincibility_blink(1);
        player.apply_explode_draw();
        assert_eq!(player.explode_draw_counter, i as u8);
    }
    // 输入不生效：位置不变。
    assert_eq!(player.position, Position { x: 128, y: 176 });
    let tick = player.tick(&edge_intent(held_right, &mut prev), &layout);
    assert!(tick.events.is_empty());
    player.apply_invincibility_blink(1);
    player.apply_explode_draw();
    assert_eq!(player.action, PlayerAction::Exploding);
    assert_eq!(player.death_frame_counter, 0);
    assert_eq!(player.animation_frame(), SAMUS_EXPLODE_FRAME);
    assert_eq!(player.anim_delay, DEATH_EXPLODING_FRAMES);
    assert!(player
        .apply_damage(16, DamageSource::EnemyProjectile { from_left: true })
        .is_empty());

    // Exploding（旧 SamusDead2）持续 40 tick：前 39 tick 未完成，第 40 tick 完成请求。
    for i in 1..=39 {
        let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        assert!(tick.events.is_empty());
        assert_eq!(player.action, PlayerAction::Exploding);
        assert_eq!(player.death_frame_counter, i as u8);
        assert!(!player.game_over_requested(), "explode tick {i}");
    }
    let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert!(tick.events.is_empty());
    assert_eq!(player.action, PlayerAction::Exploding);
    assert_eq!(player.death_frame_counter, 40);
    assert!(player.game_over_requested());
    // 完成后再 tick 不溢出、不重复请求/事件。
    let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert!(tick.events.is_empty());
    assert_eq!(player.death_frame_counter, 40);
    assert!(player.game_over_requested());

    // 重置：新生命初值。
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL).with(AbilitySet::BOMBS);
    player.missiles = 3;
    player.max_missiles = 5;
    player.missile_mode = true;
    player.facing = Facing::Left;
    player.on_elevator = true;
    player.reset_to_new_life();
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(player.facing, Facing::Right);
    assert_eq!(player.position, Position { x: 128, y: 176 });
    assert_eq!(player.health, Health { energy: 300 });
    assert_eq!(player.abilities, AbilitySet::empty());
    assert_eq!((player.missiles, player.max_missiles), (0, 0));
    assert!(!player.missile_mode);
    assert_eq!(player.invulnerable_frames, 0);
    assert_eq!(player.knockback_dir, None);
    assert!(!player.knockback_flicker);
    assert_eq!(player.death_frame_counter, 0);
    assert_eq!(player.explode_draw_counter, 0);
    assert!(!player.low_health_beep);
    assert!(!player.is_ready());
    assert!(!player.on_elevator);
    assert!(!player.game_over_requested());
    assert_eq!(player.velocity_x.int_byte(), 0);
    assert_eq!(player.velocity_y.int_byte(), 0);
}

#[test]
fn high_jump_uses_lower_gravity_and_rises_higher() {
    let layout = floor_room();
    let run_jump = |with_high_jump: bool| -> (i8, i32, i32) {
        let mut player = Player::new_ready();
        if with_high_jump {
            player.abilities = AbilitySet::empty().with(AbilitySet::HIGH_JUMP);
        }
        let mut prev = Buttons::none();
        // 激活并落稳。
        let _ = player.tick(
            &edge_intent(
                Buttons {
                    shoot: true,
                    ..Buttons::none()
                },
                &mut prev,
            ),
            &layout,
        );
        for _ in 0..5 {
            let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
        }
        assert_eq!(player.position.y, 177);
        let jump = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let _ = player.tick(&edge_intent(jump, &mut prev), &layout);
        let accel_after_jump = player.accel_y;
        let mut min_y = player.position.y;
        for _ in 0..200 {
            let _ = player.tick(&edge_intent(jump, &mut prev), &layout);
            min_y = min_y.min(player.position.y);
        }
        (accel_after_jump, min_y, player.position.y)
    };
    let (normal_accel, normal_min, normal_end) = run_jump(false);
    let (high_accel, high_min, high_end) = run_jump(true);
    assert_eq!(normal_accel, GRAVITY);
    assert_eq!(high_accel, HIGH_JUMP_GRAVITY);
    assert!(
        high_min < normal_min,
        "high jump should rise higher: {high_min} vs {normal_min}"
    );
    assert_eq!(normal_end, 177);
    assert_eq!(high_end, 177);
}

#[test]
fn standing_held_up_without_edge_enters_aiming_up_like_old_core() {
    // A 级实测（旧核心 `handler.rs:1309`→`set_samus_stand_no_footstep` held.UP→
    // status=4；尾 `st<5` 分派 `SetSamusPntUp`→status=4）：Standing 下按住 UP
    // 即使 `changed.up` 无边沿也进入 AimingUp（探针结果 status=4/anim=0x27）。
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.y = 177;
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let tick = player.tick(&plain_intent(up, Buttons::none()), &layout);
    assert!(tick.fire.is_none());
    assert_eq!(player.action, PlayerAction::AimingUp);
    assert_eq!(player.anim_reset, ANIM_POINT_UP);

    // DOWN 掩码优先且不能滚（无 MORPH）→ 尾派发失败回 Standing，不是 AimingUp。
    let mut no_morph = Player::new_ready();
    no_morph.physics_active = true;
    no_morph.position.y = 177;
    let down_up = Buttons {
        up: true,
        down: true,
        ..Buttons::none()
    };
    let _ = no_morph.tick(&plain_intent(down_up, down_up), &layout);
    assert_eq!(no_morph.action, PlayerAction::Standing);
    assert_eq!(no_morph.anim_reset, ANIM_STAND);
}

#[test]
fn aiming_up_down_uses_post_physics_roll_gate_without_one_frame_gap() {
    let layout = floor_room();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let mut dec = InputDecoder::new();
    // `SamusPntUp` 与 `SamusStand` 同构：tick 开始时 accel_y!=0 但物理本 tick
    // 落地清 0 时，后置 `can_enter_roll()` 必须当帧转 Rolling（不得预筛为 Standing）。
    let mut landing = Player::new_ready();
    landing.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    landing.action = PlayerAction::AimingUp;
    landing.physics_active = true;
    landing.position.y = 177;
    landing.accel_y = FALL_ACCEL;
    landing.velocity_y.set_int(1);
    let intent = dec.decode(down);
    let _ = landing.tick(&intent, &layout);
    assert_eq!(landing.accel_y, 0, "tick 内物理落地清 accel_y");
    assert_eq!(landing.action, PlayerAction::Rolling);

    // 无 MORPH：DOWN 目标为 Rolling，但物理后后置门不成立必须回 Standing
    //（防删 `tick_aiming_up` 后置门却仍 pass 的盲区）。
    let mut no_morph = Player::new_ready();
    no_morph.action = PlayerAction::AimingUp;
    no_morph.physics_active = true;
    no_morph.position.y = 177;
    let mut dec2 = InputDecoder::new();
    let intent2 = dec2.decode(down);
    let _ = no_morph.tick(&intent2, &layout);
    assert_eq!(no_morph.action, PlayerAction::Standing);
    assert_eq!(no_morph.anim_reset, ANIM_STAND);
}

#[test]
fn rolling_radius_follows_old_frame_data_lag() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    player.physics_active = true;
    player.position.y = 177;
    let mut dec = InputDecoder::new();
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    let _ = decoder_tick(&mut player, &layout, &mut dec, down);
    assert_eq!(player.action, PlayerAction::Rolling);
    assert_eq!(player.radius_y, HALF_HEIGHT);
    let _ = decoder_tick(&mut player, &layout, &mut dec, down);
    assert_eq!(player.position.y, 177);
    assert_eq!(player.accel_y, 0);
    assert!(player.on_ground);
    // 入球后 SamusRoll 依次取 Run0(15)/Salto0(15) 帧，帧末取到 Roll0(8)
    // 才缩半径：T=进入滚球首 tick，T+8 帧末半径变 8（与 NES SamusRoll 一致）。
    assert_eq!(player.radius_y, HALF_HEIGHT);
    let mut ticks = 0;
    while player.radius_y != ROLL_HALF_HEIGHT && ticks < 20 {
        let _ = decoder_tick(&mut player, &layout, &mut dec, down);
        ticks += 1;
    }
    assert_eq!(ticks, 7, "T+2 后再 7 拍帧末取到 Roll0");
    assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
    for _ in 0..40 {
        let _ = decoder_tick(&mut player, &layout, &mut dec, down);
    }
    assert_eq!(player.position.y, 184);
    assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
    assert_eq!(player.action, PlayerAction::Rolling);
}

#[test]
fn invulnerability_and_knockback_run_through_tick_before_physics() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.y = 177;
    player.invulnerable_frames = 50;
    player.knockback_dir = Some(Facing::Right);
    player.knockback_flicker = true;
    let none = plain_intent(Buttons::none(), Buttons::none());
    let _ = player.tick(&none, &layout);
    assert_eq!(player.invulnerable_frames, 49);
    assert_eq!(player.position.x, 129);
    assert!(player.velocity_x.int_byte() > 0);
    for _ in 0..49 {
        let _ = player.tick(&none, &layout);
    }
    assert_eq!(player.invulnerable_frames, 0);
    assert_eq!(player.knockback_dir, None);
    // 旧 `CheckHealthStatus`：i-frame 1→0 的末拍仍执行闪烁判定（`$77` 不清）；
    // 下一拍 `delay==0` 才不再闪烁。
    assert!(player.knockback_flicker);
    let _ = player.tick(&none, &layout);
    assert!(!player.knockback_flicker);
}

#[test]
fn iframe_knockback_blocked_by_wall_cancels_standing_jump() {
    // A 级（vjump 探针 f1060）：受击 i-frame 水平击退撞墙时 `CheckStopHorzMvmt 07:E365`
    // 在 accel_y==0、status!=Roll 时 `jmp SetSamusStand` 把 status 从 sa_Jump 改回
    // Standing；SamusStand 尾 `JumpEngine` 按读回的 status 分派 → 起跳被取消（D4 保真）。
    let layout = wall_room(12);
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.x = 92;
    player.position.y = 177;
    player.invulnerable_frames = 22;
    player.knockback_dir = Some(Facing::Right);
    player.knockback_flicker = true;
    let pressed = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let intent = plain_intent(pressed, pressed);
    let tick = player.tick(&intent, &layout);
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(player.position.x, 92);
    assert!(!tick.events.contains(&PlayerEvent::Jumped));
    assert!(!player.jump_sound_requested);
}

#[test]
fn iframe_knockback_blocked_by_wall_cancels_aiming_up_jump() {
    // A 级（SamusPntUp 07:D198 尾 JumpEngine 同样按物理后 status 分派，任务复核
    // verifier-task9 P1）：上指状态被墙挡住击退时起跳同样取消，不发声、不跳。
    let layout = wall_room(12);
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.x = 92;
    player.position.y = 177;
    player.action = PlayerAction::AimingUp;
    player.invulnerable_frames = 22;
    player.knockback_dir = Some(Facing::Right);
    player.knockback_flicker = true;
    let pressed = Buttons {
        up: true,
        jump: true,
        ..Buttons::none()
    };
    let intent = plain_intent(pressed, pressed);
    let tick = player.tick(&intent, &layout);
    assert_eq!(player.action, PlayerAction::AimingUp);
    assert_eq!(player.position.x, 92);
    assert!(!tick.events.contains(&PlayerEvent::Jumped));
}

#[test]
fn last_invincibility_tick_still_hides_samus_on_even_frame_count() {
    let mut player = Player::new_ready();
    player.knockback_flicker = true;
    player.invulnerable_frames = 1;
    player.tick_invulnerability();
    assert_eq!(player.invulnerable_frames, 0);
    assert!(player.knockback_flicker);
    player.anim_frame = 40;
    player.anim_delay = 3;
    player.apply_invincibility_blink(96);
    assert_eq!(player.animation_frame(), 247);
    assert_eq!(player.anim_delay, 0);
    // 下一拍 delay 已为 0：清闪烁标志，不再隐藏。
    player.tick_invulnerability();
    assert!(!player.knockback_flicker);
    player.anim_frame = 40;
    player.anim_delay = 3;
    player.apply_invincibility_blink(98);
    assert_eq!(player.animation_frame(), 40);
    assert_eq!(player.anim_delay, 3);
}

#[test]
fn rolling_into_horizontal_wall_keeps_rolling_and_preserves_momentum() {
    let layout = wall_room(20);
    let mut player = Player::new_ready();
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    player.physics_active = true;
    player.position.y = 177;
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut player,
        &layout,
        &mut dec,
        Buttons {
            down: true,
            ..Buttons::none()
        },
    );
    let right_down = Buttons {
        down: true,
        right: true,
        ..Buttons::none()
    };
    for _ in 0..120 {
        let _ = decoder_tick(&mut player, &layout, &mut dec, right_down);
    }
    assert_eq!(player.action, PlayerAction::Rolling);
    let stopped_x = player.position.x;
    assert_eq!(stopped_x, 156, "wall at col20 stops rolling center at x=156");
    assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
    // 旧 `CheckStopHorzMvmt` 对 Rolling 仅终止环，不清速度/加速度。
    assert_eq!(player.velocity_x.int, 1);
    assert_eq!(player.velocity_x.frac, 128);
    assert_eq!(player.accel_x, RUN_ACCEL);
    for _ in 0..20 {
        let _ = decoder_tick(&mut player, &layout, &mut dec, right_down);
    }
    assert_eq!(player.action, PlayerAction::Rolling);
    assert_eq!(player.position.x, stopped_x);
    assert_eq!(player.radius_y, ROLL_HALF_HEIGHT);
    assert_eq!(player.velocity_x.int, 1);
    assert_eq!(player.velocity_x.frac, 128);
    assert_eq!(player.accel_x, RUN_ACCEL);
}

#[test]
fn low_health_beep_threshold_updates_through_tick() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.y = 177;
    let none = plain_intent(Buttons::none(), Buttons::none());
    for (energy, expected) in [(170u16, false), (169, true), (160, true), (150, true), (1, true)] {
        player.health = Health { energy };
        let _ = player.tick(&none, &layout);
        assert_eq!(player.low_health_beep, expected, "energy={energy}");
    }
}

#[test]
fn energy_tank_count_collects_up_to_six_and_refills() {
    let mut player = Player::new_ready();
    assert_eq!(player.energy_tank_count(), 0);
    player.set_energy(300);

    player.collect_energy_tank();
    assert_eq!(player.energy_tank_count(), 1);
    assert_eq!(player.health.energy, 1999);

    for expected in 2u8..=6 {
        player.collect_energy_tank();
        assert_eq!(player.energy_tank_count(), expected);
        assert_eq!(player.health.energy, 999 + 1000 * u16::from(expected));
    }
    player.collect_energy_tank();
    assert_eq!(player.energy_tank_count(), 6);
    assert_eq!(player.health.energy, 6999);
}

#[test]
fn energy_tank_count_setter_clamps_to_six() {
    let mut player = Player::new_ready();
    player.set_energy_tank_count(9);
    assert_eq!(player.energy_tank_count(), 6);
    player.set_energy_tank_count(3);
    assert_eq!(player.energy_tank_count(), 3);
}

#[test]
fn add_health_bcd_matches_bytewise_decimal_semantics() {
    let mut player = Player::new_ready();
    player.set_energy(300);
    player.set_energy_tank_count(0);

    player.add_health_bcd(80);
    assert_eq!(player.health.energy, 350);
    player.add_health_bcd(512);
    assert_eq!(player.health.energy, 550);
    player.add_health_bcd(768);
    assert_eq!(player.health.energy, 850);

    // 0 罐满血 999；高字节比较超过上限时回落到 0x0999。
    player.set_energy(990);
    player.add_health_bcd(512);
    assert_eq!(player.health.energy, 999);

    // 低字节 BCD 加得 0x45 并带进位，高字节 0x09 + 0x00 + 进位 = 0x10；
    // 0 罐上限 0x0F 小于 0x10，按旧 AddHealth 回落到满血 999。
    player.set_energy(995);
    player.add_health_bcd(80);
    assert_eq!(player.health.energy, 999);
}

#[test]
fn add_health_bcd_respects_tank_cap_and_updates_beep() {
    let mut player = Player::new_ready();
    player.set_energy_tank_count(5);
    player.set_energy(5900);
    player.add_health_bcd(512);
    assert_eq!(player.health.energy, 5999);

    player.set_energy_tank_count(6);
    player.set_energy(6900);
    player.add_health_bcd(512);
    assert_eq!(player.health.energy, 6999);

    // 低字节 0x60 + 0x50 进位进入高字节：0x0160 + 0x0050 → 0x0210（210）。
    player.set_energy(160);
    player.add_health_bcd(80);
    assert_eq!(player.health.energy, 210);
    assert!(!player.low_health_beep);
}

#[test]
fn add_to_max_missiles_saturates_current_and_max() {
    let mut player = Player::new_ready();
    player.set_missiles(0);
    player.set_max_missiles(0);
    player.add_to_max_missiles(5);
    assert_eq!((player.missiles, player.max_missiles), (5, 5));

    player.set_missiles(250);
    player.set_max_missiles(250);
    player.add_to_max_missiles(75);
    assert_eq!((player.missiles, player.max_missiles), (255, 255));

    player.set_missiles(0);
    player.set_max_missiles(10);
    player.add_to_max_missiles(5);
    assert_eq!((player.missiles, player.max_missiles), (5, 15));
}

#[test]
fn provisions_setters_update_semantic_state_and_gear_mapping() {
    let mut player = Player::new_ready();
    assert_eq!(player.gear_from_abilities(), 0);
    assert_eq!(player.health.energy, 300);

    player.set_energy(999);
    assert_eq!(player.health.energy, 999);
    assert!(!player.low_health_beep);
    player.set_energy(170);
    assert_eq!(player.health.energy, 170);
    assert!(!player.low_health_beep);
    player.set_energy(169);
    assert_eq!(player.health.energy, 169);
    assert!(player.low_health_beep);
    player.set_energy(1500);
    assert_eq!(player.health.energy, 1500);
    assert!(!player.low_health_beep);
    player.set_energy(12_000);
    assert_eq!(player.health.energy, 9999);

    let bits = [
        (AbilitySet::BOMBS, 1u8),
        (AbilitySet::HIGH_JUMP, 2),
        (AbilitySet::LONG_BEAM, 4),
        (AbilitySet::SCREW_ATTACK, 8),
        (AbilitySet::MORPH_BALL, 16),
        (AbilitySet::VARIA_SUIT, 32),
        (AbilitySet::WAVE_BEAM, 64),
        (AbilitySet::ICE_BEAM, 128),
    ];
    for (ability, gear_bit) in bits {
        let mut p = Player::new_ready();
        p.set_abilities(AbilitySet::empty().with(ability));
        assert_eq!(p.gear_from_abilities(), gear_bit, "ability={ability:?}");
    }
    let mut all = Player::new_ready();
    let mut set = AbilitySet::empty();
    for (ability, _) in bits {
        set = set.with(ability);
    }
    // MISSILES 无 gear 位，不应影响 gear 投影。
    let mut missiles_only = Player::new_ready();
    missiles_only.set_abilities(AbilitySet::empty().with(AbilitySet::MISSILES));
    assert_eq!(missiles_only.gear_from_abilities(), 0);
    all.set_abilities(set.with(AbilitySet::MISSILES));
    assert_eq!(all.gear_from_abilities(), 255);

    all.set_missiles(3);
    all.set_max_missiles(6);
    all.set_missile_mode(true);
    assert_eq!(all.missiles, 3);
    assert_eq!(all.max_missiles, 6);
    assert!(all.missile_mode);
    all.reset_to_new_life();
    assert_eq!(all.missiles, 0);
    assert_eq!(all.max_missiles, 0);
    assert!(!all.missile_mode);
    assert_eq!(all.abilities, AbilitySet::empty());
}

#[test]
fn screw_attack_requires_animation_index_past_reset() {
    let mut player = Player::new_ready();
    player.action = PlayerAction::Running;
    player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
    player.force_anim_state_for_test(ANIM_SALTO, ANIM_SALTO);
    assert!(!player.screw_attack_active(), "animIndex 尚未越过 reset 不激活");
    player.force_anim_state_for_test(ANIM_SALTO, ANIM_SALTO + 1);
    assert!(player.screw_attack_active());
    player.force_anim_state_for_test(ANIM_JUMP, ANIM_JUMP + 1);
    assert!(!player.screw_attack_active(), "中性跳跃且未上升");
}

#[test]
fn running_jump_with_direction_starts_jump_animation_immediately() {
    // ASM：起跳拍 `SetSamusJump`（reset=Jump、index=Jump-1 过渡帧、delay=4→3）
    // → 空中第一 tick 按住方向：`SamusRun_CheckHorzMovementMidair` 中
    // `lda SamusAccelY; bmi`（重力值 0x18/0x12 为正，永不成立）不拦截 →
    // `stx SamusDir; lda Table06+1,x; jmp SetSamusAnim`（reset=index=Jump、
    // delay=0）→ `SetSamusData` 的 `UpdateObjAnim(2)` 取 `ObjectAnimIndexTbl[12]`=16
    // 并 index+1（13）→ 上升中且 index > reset → `IsScrewAttackActive` 激活。
    let layout = floor_room();
    let mut player = Player::new_ready();
    player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
    let mut prev = Buttons::none();
    for _ in 0..8 {
        let held = Buttons {
            right: true,
            ..Buttons::none()
        };
        player.tick(&edge_intent(held, &mut prev), &layout);
    }
    assert_eq!(player.action, PlayerAction::Running);

    let jump_held = Buttons {
        right: true,
        jump: true,
        ..Buttons::none()
    };
    player.tick(&edge_intent(jump_held, &mut prev), &layout);
    assert_eq!(player.action, PlayerAction::Running);
    assert_eq!(player.anim_reset, ANIM_JUMP);
    assert_eq!(player.anim_index, ANIM_JUMP - 1);
    assert_eq!(player.anim_delay, 3);
    assert!(
        !player.screw_attack_active(),
        "起跳拍仍处于 Jump-1 过渡且 index < reset，不应激活螺旋攻击"
    );

    // 空中第一 tick：方向键 + 上升 → SetSamusAnim(Jump) 立即切到 Jump 帧。
    player.tick(&edge_intent(jump_held, &mut prev), &layout);
    assert_eq!(player.anim_reset, ANIM_JUMP);
    assert_eq!(player.anim_index, ANIM_JUMP + 1);
    assert_eq!(player.anim_delay, 2);
    assert!(
        player.screw_attack_active(),
        "上升中 index(13) > reset(12) 应激活螺旋攻击（ASM IsScrewAttackActive）"
    );
}

#[test]
fn vertical_wrap_collision_checks_other_page_layout() {
    // 横滚房左缘 x<8：向下查撞点落在左邻名表页（旧 ObjectCheckMoveVertical /
    // CalculateFirstBGCollisionPoint x−rx 借位⇒hi 翻页）。本页可走、邻页下方固实
    // 必须阻挡；缺失翻页会导致 100% TAS f567 起误落地/误坠落。
    let active = room_with_passable(|_, _| true);
    let other = room_with_passable(|row, column| !(row == 16 && column == 31));
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.x = 2;
    player.position.y = 113;
    let mut scroll = player.scroll_state().clone();
    scroll.viewport.direction = ScrollDirection::Left;
    scroll.viewport.scroll_x = 146;
    player.set_scroll_state(scroll);
    let mut prev = Buttons::none();
    let intent = edge_intent(Buttons::none(), &mut prev);
    player.tick_with_other_layout(&intent, &active, Some(&other), 0);
    assert_eq!(player.position.y, 113, "横向滚动左缘查撞必须读另一页布局");
}

#[test]
fn horizontal_collision_wraps_points_across_y_240_onto_other_page_in_vertical_rooms() {
    // 旧 CalculateFirstBGCollisionPoint / CalculateNextBGCollisionPoint：
    // 首点 Y = y - radius_y，借位再 -0x0F；逐点 Y += 8，Y>=240 时 Y += 15 并
    // 竖滚房翻页（横滚房不翻页）。f3043：y=237, ry=15, x=116 → 点 222/230/238/246(→5)，
    // 末点在另一页 row 0；f3157：y=238 → 点 223/231/239/247(→6)/255(→14)，跨 row0/1。
    // 本页行 27..29 可走、另一页 row 0 实心 → 必须阻挡。
    let active = room_with_passable(|_, _| true);
    let other = room_with_passable(|row, column| !(row == 0 && column == 12));
    let mut player = Player::new_ready();
    player.radius_y = 15;
    player.position = Position { x: 93, y: 237 };
    player.scroll.viewport.direction = ScrollDirection::Up;
    let room = RoomCollision {
        layout: &active,
        other_layout: Some(&other),
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    // 左移查撞：dist=12 → check_x=81（列 10）；点 222/230/238 行 27..29 本页可走，
    // 点 246→5 落另一页 row 0 列 10（可走）→ 通过。
    let other_row0_col12_solid = room_with_passable(|row, column| !(row == 0 && column == 12));
    let pass_room = RoomCollision {
        layout: &active,
        other_layout: Some(&other_row0_col12_solid),
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    assert!(
        player.check_move_horizontal_door(93, 12, false, pass_room),
        "竖滚房 Y 环绕落另一页 row 0 列 10 可走"
    );
}

#[test]
fn horizontal_collision_y_wrap_blocks_on_other_page_row_zero_in_vertical_room() {
    // f3043：y=237, ry=15, x=116 → check_x=104（列 13）；点 222/230/238 本页可走，
    // 点 246 → Y'=5 落另一页 row 0 列 13 → 实心 → 必须阻挡。
    let active = room_with_passable(|_, _| true);
    let other = room_with_passable(|row, column| !(row == 0 && column == 13));
    let mut player = Player::new_ready();
    player.radius_y = 15;
    player.position = Position { x: 116, y: 237 };
    player.scroll.viewport.direction = ScrollDirection::Up;
    let room = RoomCollision {
        layout: &active,
        other_layout: Some(&other),
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    assert!(
        !player.check_move_horizontal_door(116, 12, false, room),
        "Y 环绕点落另一页 row 0 实心列必须阻挡"
    );
    // 另一页 row 0 可走、row 1 实心：f3157 型（点 255→14 落 row 1）。
    let other_row1 = room_with_passable(|row, column| !(row == 1 && column == 13));
    let room_row1 = RoomCollision {
        layout: &active,
        other_layout: Some(&other_row1),
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    let mut player2 = Player::new_ready();
    player2.radius_y = 15;
    player2.position = Position { x: 116, y: 238 };
    player2.scroll.viewport.direction = ScrollDirection::Up;
    assert!(
        !player2.check_move_horizontal_door(116, 12, false, room_row1),
        "点 255→14 落另一页 row 1 实心列必须阻挡"
    );
}

#[test]
fn horizontal_collision_y_wrap_does_not_flip_page_in_horizontal_rooms() {
    // 横滚房 ScrollDir&2 != 0：Y 环绕不翻页，读本页 row 0/1（与竖滚房相反）。
    let active = room_with_passable(|row, column| !(row == 0 && column == 13));
    let other = room_with_passable(|_, _| true);
    let mut player = Player::new_ready();
    player.radius_y = 8;
    player.position = Position { x: 116, y: 238 };
    player.scroll.viewport.direction = ScrollDirection::Right;
    let room = RoomCollision {
        layout: &active,
        other_layout: Some(&other),
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    // y=238, ry=8：top=230 → 点 230（row28）、238（row29）、246→5（row0 本页列 13 实心）→ 阻挡。
    assert!(
        !player.check_move_horizontal_door(116, 12, false, room),
        "横滚房 Y 环绕读本页 row 0"
    );
}

#[test]
fn horizontal_wrap_collision_checks_other_page_layout() {
    let active = room_with_passable(|_, _| true);
    let other = room_with_passable(|row, column| !((23..26).contains(&row) && column == 31));
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position.x = 4;
    player.position.y = 192;
    let mut scroll = player.scroll_state().clone();
    scroll.viewport.direction = ScrollDirection::Left;
    scroll.viewport.scroll_x = 148;
    player.set_scroll_state(scroll);
    let mut prev = Buttons::none();
    let held = Buttons {
        left: true,
        ..Buttons::none()
    };
    let intent = edge_intent(held, &mut prev);
    player.tick_with_other_layout(&intent, &active, Some(&other), 0);
    assert_eq!(player.position.x, 4, "横向滚动环绕查撞必须读另一页布局并挡住左墙");
}

#[test]
fn animation_frame_tracks_selected_animation_table_entry() {
    let mut player = Player::new_ready();
    let table = assets::obj_anim_index_tbl();
    // reset=index=ANIM_SALTO（14）：advance 取表下一项（index 14→15→16）。
    player.force_anim_state_for_test(ANIM_SALTO, ANIM_SALTO);
    player.advance_animation_sequence(0);
    assert_eq!(player.animation_frame(), table[usize::from(ANIM_SALTO)]);
    player.advance_animation_sequence(0);
    assert_eq!(player.animation_frame(), table[usize::from(ANIM_SALTO) + 1]);
}

#[test]
fn task7_rolling_landing_bounces_like_oracle_f983() {
    // A 级实测（`/tmp/t7_extra_raw.jsonl`，100% TAS 逐帧）：
    // f982 y=199 x=187 speedY=2 vsubY=190 subY=118 accY=26 jumpD=138
    //      speedX=1 subX=176 secX=128 accX=48 max=24；
    // f983 y=200 x=189 speedY=254 vsubY=148 subY=78 accY=26 jumpD=137。
    // 旧 `SamusMoveVertically 07:E2E3`：滚球落地且 speedY≥2 时
    // `lsr speedY; ror vsubY` 后对 16 位速度取负，保留 accel_y 与 subY。
    let layout = bounce_room();
    let mut player = Player::new_ready();
    player.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    player.physics_active = true;
    player.action = PlayerAction::Rolling;
    player.radius_y = ROLL_HALF_HEIGHT;
    player.position = Position { x: 187, y: 199 };
    player.velocity_y = Fixed { int: 2, frac: 190 };
    player.subpixel_y = 118;
    player.accel_y = 26;
    player.jump_displacement = 138;
    player.velocity_x = Fixed { int: 1, frac: 128 };
    player.subpixel_x = 176;
    player.accel_x = 48;
    player.max_speed_source = 24;
    player.facing = Facing::Right;
    pin_camera(&mut player, 148, ScrollDirection::Right);
    let room = RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.action, PlayerAction::Rolling);
    assert_eq!(player.position, Position { x: 189, y: 200 });
    assert_eq!(player.velocity_y, Fixed { int: 254, frac: 148 });
    assert_eq!(player.subpixel_y, 78);
    assert_eq!(player.accel_y, 26);
    assert_eq!(player.jump_displacement, 137);
    assert_eq!(player.velocity_x, Fixed { int: 1, frac: 128 });
    assert_eq!(player.subpixel_x, 48);
    assert!(!player.take_footstep(), "滚球弹起不得触发落地脚步");
}

#[test]
fn task7_rolling_landing_with_small_speed_stays_down() {
    // speedY 字节 < 2（`lsr; beq @landingNoBounce`）：不弹起，清竖直速度/加速度。
    let layout = bounce_room();
    let room = RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };

    // 字节部为 1：dy=1，落地停住。
    let mut player = Player::new_ready();
    player.action = PlayerAction::Rolling;
    player.radius_y = ROLL_HALF_HEIGHT;
    player.position = Position { x: 128, y: 200 };
    player.velocity_y = Fixed { int: 1, frac: 0 };
    player.subpixel_y = 0;
    player.accel_y = 26;
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.position, Position { x: 128, y: 200 });
    assert_eq!(player.velocity_y, Fixed::ZERO);
    assert_eq!(player.accel_y, 0);
    assert_eq!(player.subpixel_y, 26);
    assert!(!player.take_footstep());

    // 字节部为 0、但速度进位使 dy=1（frac=200, subpixel=100, accel=26）：
    // 仍走落地停住；subpixel 余数 70 原样保留。
    let mut player = Player::new_ready();
    player.action = PlayerAction::Rolling;
    player.radius_y = ROLL_HALF_HEIGHT;
    player.position = Position { x: 128, y: 200 };
    player.velocity_y = Fixed { int: 0, frac: 200 };
    player.subpixel_y = 100;
    player.accel_y = 26;
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.position, Position { x: 128, y: 200 });
    assert_eq!(player.velocity_y, Fixed::ZERO);
    assert_eq!(player.accel_y, 0);
    assert_eq!(player.subpixel_y, 70);
    assert!(!player.take_footstep());
}

#[test]
fn task7_non_rolling_landing_keeps_stop_and_footstep() {
    // 非滚球落地分支不变：清竖直速度/加速度，并置 `landed_no_ball` 脚步请求。
    let layout = bounce_room();
    let mut player = Player::new_ready();
    player.action = PlayerAction::Standing;
    player.position = Position { x: 128, y: 193 };
    player.velocity_y = Fixed { int: 2, frac: 0 };
    player.subpixel_y = 0;
    player.accel_y = 26;
    let room = RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.position, Position { x: 128, y: 193 });
    assert_eq!(player.velocity_y, Fixed::ZERO);
    assert_eq!(player.accel_y, 0);
    assert!(player.take_footstep(), "非滚球落地仍须播落地脚步");
}

#[test]
fn task7_upward_blocked_still_halves_velocity_and_stays_in_place() {
    // 向上被挡分支不变：`lsr speedY; ror vsubY` 半速反弹、y 不前进。
    let layout = room_with_passable(|row, _| row < 22);
    let mut player = Player::new_ready();
    player.action = PlayerAction::Jumping;
    player.radius_y = ROLL_HALF_HEIGHT;
    player.position = Position { x: 128, y: 192 };
    player.velocity_y = Fixed { int: 253, frac: 0 };
    player.subpixel_y = 0;
    player.accel_y = 24;
    let room = RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.position, Position { x: 128, y: 192 });
    assert_eq!(player.velocity_y, Fixed { int: 254, frac: 140 });
    assert_eq!(player.accel_y, 24);
    assert!(!player.take_footstep());
}

#[test]
fn invincibility_blink_hides_samus_on_even_frame_count_only() {
    let mut player = Player::new_ready();
    player.knockback_flicker = true;
    player.anim_delay = 5;
    let frame_before = player.animation_frame();
    // 奇数 FrameCount：不隐藏，动画状态不动。
    player.apply_invincibility_blink(97);
    assert_eq!(player.animation_frame(), frame_before);
    assert_eq!(player.anim_delay, 5);
    // 偶数 FrameCount：清 animDelay 并写 `_id_FrameNone`(0xF7)。
    player.apply_invincibility_blink(96);
    assert_eq!(player.animation_frame(), 247);
    assert_eq!(player.anim_delay, 0);
    // 无闪烁标志（炸弹/碰撞路径）时即使偶帧也不隐藏。
    let mut bombed = Player::new_ready();
    bombed.knockback_flicker = false;
    let frame = bombed.animation_frame();
    bombed.apply_invincibility_blink(96);
    assert_eq!(bombed.animation_frame(), frame);
}

#[test]
fn vertical_scroll_trigger_uses_neighbor_layout_for_same_tick_horizontal_collision() {
    // 旧 `MoveSamusDown` → `ScrollDown 07:E519` → `CheckUpdateNameTable 07:E54A`
    // → `SetupRoom 07:EA2B` → `DrawRoom 07:EAAA` 在竖向移动内同步完成，同迭代
    // 后随横向移动读取新房间瓦片（A 级 f10005 room 8→6 丢 1px 根因）。
    assert!(game_data::assets::ensure_ready(), "资产包未就绪");
    let world = game_data::assets::world_map();
    let cell = (0..31u8)
        .flat_map(|y| (0..32u8).map(move |x| (x, y)))
        .find(|&(x, y)| {
            let i = usize::from(y) * 32 + usize::from(x);
            world[i] != 255 && world[i + 32] != 255
        })
        .expect("世界图应有带下方邻房的格子");
    let old_layout = room_with_passable(|_, _| false);
    let new_layout = room_with_passable(|_, _| true);
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.action = PlayerAction::Running;
    player.position = Position { x: 284, y: 223 };
    player.velocity_x = Fixed { int: 1, frac: 0 };
    player.subpixel_x = 0;
    player.accel_x = 0;
    player.velocity_y = Fixed { int: 1, frac: 0 };
    player.subpixel_y = 0;
    player.accel_y = 0;
    player.scroll.viewport.map_x = cell.0;
    player.scroll.viewport.map_y = cell.1;
    player.scroll.viewport.scroll_y = 0;
    player.scroll.viewport.direction = ScrollDirection::Down;
    let room = RoomCollision {
        layout: &old_layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: Some(&new_layout),
        elevator: None,
    };
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.position.y, 224, "竖移 1px");
    assert!(player.scroll_state().runtime.pending_room.is_some());
    assert_eq!(player.position.x, 285, "换房同 tick 横向移动用新房间布局");
}

#[test]
fn vertical_scroll_multi_pixel_speed_switches_collision_layout_within_tick() {
    // 竖直速度 int=2 从 scr_y=131 起步，第 2 像素跨过 Down 阈值 $84（132）触发换房，
    // 同 tick 后续横向移动必须立刻用新房间布局（审查 P0-2 回归）。
    assert!(game_data::assets::ensure_ready(), "资产包未就绪");
    let world = game_data::assets::world_map();
    let cell = (0..31u8)
        .flat_map(|y| (0..32u8).map(move |x| (x, y)))
        .find(|&(x, y)| {
            let i = usize::from(y) * 32 + usize::from(x);
            world[i] != 255 && world[i + 32] != 255
        })
        .expect("世界图应有带下方邻房的格子");
    let old_layout = room_with_passable(|_, _| false);
    let new_layout = room_with_passable(|_, _| true);
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.action = PlayerAction::Running;
    player.position = Position { x: 284, y: 131 };
    player.velocity_x = Fixed { int: 1, frac: 0 };
    player.subpixel_x = 0;
    player.accel_x = 0;
    player.velocity_y = Fixed { int: 2, frac: 0 };
    player.subpixel_y = 0;
    player.accel_y = 0;
    player.scroll.viewport.map_x = cell.0;
    player.scroll.viewport.map_y = cell.1;
    player.scroll.viewport.scroll_y = 0;
    player.scroll.viewport.direction = ScrollDirection::Down;
    let room = RoomCollision {
        layout: &old_layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: Some(&new_layout),
        elevator: None,
    };
    player.step_physics(&Buttons::none(), room);
    assert_eq!(player.position.y, 133, "竖移 2px");
    assert!(player.scroll_state().runtime.pending_room.is_some());
    assert_eq!(player.position.x, 285, "跨阈值同 tick 横向移动用新房间布局");

    // 对照：未提供邻房布局时仍按旧布局碰撞，横向像素被挡。
    let mut blocked = Player::new_ready();
    blocked.physics_active = true;
    blocked.action = PlayerAction::Running;
    blocked.position = Position { x: 284, y: 131 };
    blocked.velocity_x = Fixed { int: 1, frac: 0 };
    blocked.subpixel_x = 0;
    blocked.accel_x = 0;
    blocked.velocity_y = Fixed { int: 1, frac: 0 };
    blocked.subpixel_y = 0;
    blocked.accel_y = 0;
    blocked.scroll.viewport.map_x = cell.0;
    blocked.scroll.viewport.map_y = cell.1;
    blocked.scroll.viewport.scroll_y = 0;
    blocked.scroll.viewport.direction = ScrollDirection::Down;
    let room = RoomCollision {
        layout: &old_layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    blocked.step_physics(&Buttons::none(), room);
    assert_eq!(blocked.position.y, 132);
    assert_eq!(blocked.position.x, 284, "未传入邻房布局时保持旧行为");
}

#[test]
fn lava_requires_horizontal_scroll_and_bottom_band() {
    // 旧 `IsSamusInLava 07:E25D`：ScrollDir 0/1（竖滚房）直接返回不在岩浆；
    // 横滚房且 `Samus.y > 0xD8` 才在岩浆里；`LavaAndMoveCheck 07:E269` 写
    // `SamusInvincibleDelay=$32` 与 `SamusKnockbackDir=$FF`（不击退）。
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position = Position { x: 128, y: 217 };
    player.scroll.viewport.direction = ScrollDirection::Left;
    player.set_frame_count(2);
    player.lava_and_move_check();
    assert!(player.in_lava(), "横滚房 y>0xD8 触发岩浆");
    assert_eq!(player.invulnerable_frames, LAVA_INVULNERABLE_FRAMES);
    assert_eq!(player.knockback_dir, None, "岩浆不设置水平击退方向");

    player.position.y = 216;
    player.lava_and_move_check();
    assert!(!player.in_lava(), "y==0xD8 不触发岩浆");

    player.position.y = 220;
    player.scroll.viewport.direction = ScrollDirection::Up;
    player.lava_and_move_check();
    assert!(!player.in_lava(), "竖滚房（上）不触发岩浆");
    player.scroll.viewport.direction = ScrollDirection::Down;
    player.lava_and_move_check();
    assert!(!player.in_lava(), "竖滚房（下）不触发岩浆");

    player.scroll.viewport.direction = ScrollDirection::Right;
    player.lava_and_move_check();
    assert!(player.in_lava(), "横滚房（右）同样触发岩浆");

    let mut wrapped = Player::new_ready();
    wrapped.physics_active = true;
    wrapped.position = Position { x: 128, y: 256 + 220 };
    wrapped.scroll.viewport.direction = ScrollDirection::Left;
    wrapped.set_frame_count(2);
    wrapped.lava_and_move_check();
    assert!(wrapped.in_lava(), "y 高位按低 8 位判断");
}

#[test]
fn lava_damage_follows_frame_count_cadence_and_varia_halving() {
    // 旧 `LavaAndMoveCheck 07:E290-E29D`：`(FrameCount>>1)&3==0` 才扣 7 BCD；
    // 有 Varia 时 `lsr` 进位（仅奇数帧触发）并由 `SubtractHealth` 半伤（7→3）。
    let damage_tick = |frame_count: u8, varia: bool| -> Player {
        let mut player = Player::new_ready();
        player.physics_active = true;
        player.position = Position { x: 128, y: 220 };
        player.scroll.viewport.direction = ScrollDirection::Left;
        if varia {
            player.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
        }
        player.set_frame_count(frame_count);
        player.lava_and_move_check();
        player
    };

    for frame_count in [0u8, 1, 8, 9] {
        let player = damage_tick(frame_count, false);
        assert_eq!(player.health, Health { energy: 293 }, "FC={frame_count} 无 Varia 扣 7");
        assert_eq!(player.invulnerable_frames, LAVA_INVULNERABLE_FRAMES);
        assert!(
            matches!(player.lava_events.last(), Some(PlayerEvent::Damaged { .. })),
            "岩浆伤害应产出 Damaged 事件"
        );
    }
    assert_eq!(damage_tick(2, false).health, Health { energy: 300 }, "FC=2 不扣血");
    assert!(damage_tick(0, false).lava_sound_requested, "FC 0 播跳跃 SFX");
    assert!(!damage_tick(1, false).lava_sound_requested, "FC 1 不播跳跃 SFX");

    for frame_count in [1u8, 9] {
        let player = damage_tick(frame_count, true);
        assert_eq!(player.health, Health { energy: 297 }, "FC={frame_count} Varia 扣 3");
    }
    assert_eq!(
        damage_tick(0, true).health,
        Health { energy: 300 },
        "Varia 偶数帧不扣血"
    );
    assert_eq!(
        damage_tick(8, true).health,
        Health { energy: 300 },
        "Varia 偶数帧不扣血"
    );
}

#[test]
fn lava_halves_vertical_and_horizontal_displacement() {
    let layout = room_with_passable(|_, _| true);
    let room = || RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };

    // 向下：非岩浆 5px；岩浆里 `>>2` 得 1px。
    let mut dry_down = Player::new_ready();
    dry_down.physics_active = true;
    dry_down.position = Position { x: 128, y: 200 };
    dry_down.scroll.viewport.direction = ScrollDirection::Left;
    dry_down.velocity_y = Fixed { int: 5, frac: 0 };
    dry_down.accel_y = 0;
    dry_down.step_physics(&Buttons::none(), room());
    assert!(!dry_down.in_lava());
    assert_eq!(dry_down.position.y, 205, "非岩浆下落 5px");

    let mut wet_down = Player::new_ready();
    wet_down.physics_active = true;
    wet_down.position = Position { x: 128, y: 220 };
    wet_down.scroll.viewport.direction = ScrollDirection::Left;
    wet_down.velocity_y = Fixed { int: 5, frac: 0 };
    wet_down.accel_y = 0;
    wet_down.step_physics(&Buttons::none(), room());
    assert!(wet_down.in_lava());
    assert_eq!(wet_down.position.y, 221, "岩浆下落 5>>2=1px");

    // 向上：非岩浆 4px；岩浆里 `>>1` 得 2px。
    let mut dry_up = Player::new_ready();
    dry_up.physics_active = true;
    dry_up.position = Position { x: 128, y: 200 };
    dry_up.scroll.viewport.direction = ScrollDirection::Left;
    dry_up.velocity_y = Fixed { int: 252, frac: 0 };
    dry_up.accel_y = 0;
    dry_up.step_physics(&Buttons::none(), room());
    assert_eq!(dry_up.position.y, 196, "非岩浆上升 4px");

    let mut wet_up = Player::new_ready();
    wet_up.physics_active = true;
    wet_up.position = Position { x: 128, y: 220 };
    wet_up.scroll.viewport.direction = ScrollDirection::Left;
    wet_up.velocity_y = Fixed { int: 252, frac: 0 };
    wet_up.accel_y = 0;
    wet_up.step_physics(&Buttons::none(), room());
    assert!(wet_up.in_lava());
    assert_eq!(wet_up.position.y, 218, "岩浆上升 4>>1=2px");

    // 水平：非岩浆 2px；岩浆里 `>>1` 得 1px（`accel_y!=0` 保留 max_speed_source）。
    let mut dry_x = Player::new_ready();
    dry_x.physics_active = true;
    dry_x.position = Position { x: 128, y: 200 };
    dry_x.scroll.viewport.direction = ScrollDirection::Left;
    dry_x.velocity_x = Fixed { int: 2, frac: 0 };
    dry_x.accel_x = 0;
    dry_x.accel_y = 1;
    dry_x.max_speed_source = 64;
    dry_x.step_physics(&Buttons::none(), room());
    assert_eq!(dry_x.position.x, 130, "非岩浆水平 2px");

    let mut wet_x = Player::new_ready();
    wet_x.physics_active = true;
    wet_x.position = Position { x: 128, y: 220 };
    wet_x.scroll.viewport.direction = ScrollDirection::Left;
    wet_x.in_lava = true;
    wet_x.velocity_x = Fixed { int: 2, frac: 0 };
    wet_x.accel_x = 0;
    wet_x.accel_y = 1;
    wet_x.max_speed_source = 64;
    wet_x.step_physics(&Buttons::none(), room());
    assert!(wet_x.in_lava());
    assert_eq!(wet_x.position.x, 129, "岩浆水平 2>>1=1px");
}

#[test]
fn lava_rejump_quirk_restarts_jump_in_jumping_and_running() {
    // 旧 `SamusJump 07:D030-07:D03B` / `SamusRun 07:CD0E-07:CD40`：岩浆中
    // 按跳可再次起跳（`SetSamusJump`），且跳过本拍落地回站立判定（D4 保留 quirk）。
    let layout = room_with_passable(|_, _| true);
    let room = || RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: None,
    };
    let jump_changed = plain_intent(
        Buttons {
            jump: true,
            ..Buttons::none()
        },
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );

    // Jumping 态：在岩浆里按跳 → 再次起跳（y 因位移减半只上升 2px）。
    let mut jumping = Player::new_ready();
    jumping.physics_active = true;
    jumping.action = PlayerAction::Jumping;
    jumping.position = Position { x: 128, y: 220 };
    jumping.scroll.viewport.direction = ScrollDirection::Left;
    jumping.in_lava = true;
    let _ = jumping.tick_with_room(&jump_changed, room());
    assert_eq!(jumping.action, PlayerAction::Jumping);
    assert!(jumping.take_jump_sound(), "岩浆再跳应播跳跃 SFX");
    assert_eq!(jumping.position.y, 218, "再跳上升 4>>1=2px");

    // 对照：不在岩浆时 Jumping 态不触发再跳，accel_y==0 → 回站立。
    let mut dry = Player::new_ready();
    dry.physics_active = true;
    dry.action = PlayerAction::Jumping;
    dry.position = Position { x: 128, y: 200 };
    dry.scroll.viewport.direction = ScrollDirection::Left;
    dry.in_lava = false;
    dry.accel_y = 0;
    let _ = dry.tick_with_room(&jump_changed, room());
    assert_eq!(dry.action, PlayerAction::Standing, "非岩浆按跳不触发再跳");

    // Running 态（空中径）：岩浆里按跳 → 再跳并切 MAX_SPEED_AIR。
    let mut running = Player::new_ready();
    running.physics_active = true;
    running.action = PlayerAction::Running;
    running.position = Position { x: 128, y: 220 };
    running.scroll.viewport.direction = ScrollDirection::Left;
    running.in_lava = true;
    running.accel_y = FALL_ACCEL;
    let _ = running.tick_with_room(&jump_changed, room());
    assert!(running.take_jump_sound(), "岩浆空中再跳应播跳跃 SFX");
    assert_eq!(running.position.y, 218, "再跳上升 4>>1=2px");
    assert_eq!(running.max_speed_source, MAX_SPEED_AIR);
}
#[test]
fn elevator_ride_keeps_front_standing_pose_and_ignores_up_until_stop() {
    // 旧 `ElevatorIdle 07:D7D1`：乘梯启动置 `SetSamusAnim(ObjAnim_SamusFront)`；
    // `SamusElevator 07:D423`：移动相位只在奇数 FrameCount 帧调 `UpdateObjAnim`，
    // 方向键/开火不改动作；到站 `ElevatorStop`→`SetSamusStand` 按 up 才上指。
    let layout = room_with_passable(|_, _| true);
    let elevator = ElevatorSolid {
        position_x: 128,
        position_y: 131,
    };
    let room = RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: Some(elevator),
    };
    let mut player = Player::new_ready();
    player.physics_active = true;
    player.position = Position { x: 128, y: 113 };
    // 先置非正面动画（侧向站立），使 begin_elevator_ride 的 SetSamusAnim(Front)
    // 可被观察到；否则初始即 Front 时本断言无判别力。
    player.set_samus_anim(ANIM_STAND);
    assert_eq!(player.animation_reset_index(), ANIM_STAND);
    player.begin_elevator_ride();
    assert_eq!(player.action, PlayerAction::Elevator);
    assert_eq!(player.animation_reset_index(), ANIM_FRONT);
    assert_eq!(player.anim_index, ANIM_FRONT);
    assert_eq!(player.anim_delay, 0);

    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    let shoot = Buttons {
        shoot: true,
        ..Buttons::none()
    };
    let mut prev = Buttons::none();
    let intent = edge_intent(up, &mut prev);
    // 奇数 FrameCount 帧推进动画 → 取 SamusFront 单帧 7、animIndex 前进、delay=1；
    // 输入 up 不改动作。
    player.set_frame_count(1);
    let _ = player.tick_with_room(&intent, room);
    assert_eq!(player.action, PlayerAction::Elevator);
    assert_eq!(player.animation_frame(), 7);
    assert_eq!(player.anim_index, ANIM_FRONT.wrapping_add(1), "奇数帧应推进走表");
    assert_eq!(player.anim_delay, 1);
    // 偶数帧 `lsr; bcc RTS` 不推进：走表位置与 delay 不变。
    player.set_frame_count(2);
    let _ = player.tick_with_room(&intent, room);
    assert_eq!(player.animation_frame(), 7);
    assert_eq!(player.anim_index, ANIM_FRONT.wrapping_add(1));
    assert_eq!(player.anim_delay, 1);
    assert_eq!(player.action, PlayerAction::Elevator);
    // 同时按住 shoot 也不改动作（乘梯期间无发射/无动作分派）。
    let mut prev2 = Buttons::none();
    let intent2 = edge_intent(shoot, &mut prev2);
    player.set_frame_count(3);
    let _ = player.tick_with_room(&intent2, room);
    assert_eq!(player.action, PlayerAction::Elevator);
    assert_eq!(player.animation_frame(), 7);

    // 到站 `ElevatorStop`：按 up → AimingUp/ANIM_POINT_UP；否则 Stand/ANIM_STAND。
    let mut arrived = player.clone();
    arrived.finish_elevator_ride(&up);
    assert_eq!(arrived.action, PlayerAction::AimingUp);
    assert_eq!(arrived.animation_reset_index(), ANIM_POINT_UP);
    let mut arrived_plain = player;
    arrived_plain.finish_elevator_ride(&Buttons::none());
    assert_eq!(arrived_plain.action, PlayerAction::Standing);
    assert_eq!(arrived_plain.animation_reset_index(), ANIM_STAND);
}

#[test]
fn export_import_snapshot_round_trips_all_persisted_fields() {
    let mut player = Player::new_ready();
    player.action = PlayerAction::Rolling;
    player.facing = Facing::Left;
    player.position = Position { x: 321, y: 222 };
    player.health.energy = 777;
    player.energy_tank_count = 3;
    player.abilities = AbilitySet::MISSILES;
    player.missiles = 11;
    player.max_missiles = 55;
    player.missile_mode = true;
    player.invulnerable_frames = 42;
    player.story_invulnerable = true;
    player.knockback_dir = Some(Facing::Right);
    player.knockback_flicker = true;
    player.hit_pending = true;
    player.death_frame_counter = 9;
    player.explode_draw_counter = 13;
    player.suppress_invincibility_blink = true;
    player.low_health_beep = true;
    player.on_elevator = true;
    player.in_lava = true;
    player.door_data = 2;
    player.door_direction = -1;
    player.radius_y = 7;
    player.physics_active = true;
    player.load_consumed_frame = true;
    player.load_deferred_horz_px = -21;
    player.vertical_page_flip = true;
    player.velocity_x = Fixed { int: 3, frac: 200 };
    player.velocity_y = Fixed { int: 250, frac: 7 };
    player.accel_x = -5;
    player.accel_y = 6;
    player.subpixel_x = 12;
    player.subpixel_y = 34;
    player.jump_displacement = 45;
    player.max_speed_source = 2;
    player.anim_reset = 4;
    player.anim_index = 5;
    player.anim_delay = 6;
    player.anim_frame = 7;
    player.on_ground = false;
    player.walk_sound_delay = 8;
    player.death_complete = true;
    player.frame_count = 99;
    player.footstep_requested = true;
    player.walk_sound_requested = true;
    player.jump_sound_requested = true;
    let snapshot = player.export_snapshot();

    let mut restored = Player::new_ready();
    assert!(restored.import_snapshot(&snapshot));
    assert_eq!(restored.export_snapshot(), snapshot);
    assert!(!restored.take_footstep());
    assert!(!restored.take_walk_sound());
    assert!(!restored.take_jump_sound());
}
