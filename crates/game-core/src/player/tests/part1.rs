//! `player` 测试 part 1（原 `crates/game-core/src/player.rs` 测试按原顺序切分）。

use super::*;

#[test]
fn elevator_top_is_solid_for_fall_and_downward_move() {
    // 旧 `SamusCollisionWithSolidEntities 07:D976` 电梯段 `@isSamusOnTop`：
    // `dy+1 == 电梯radiusY(4) + Samus.radiusY(15)` → `SamusOnElevator` 非 0；
    // `VertAccelerate 07:E37A` 不起落、`MoveSamusDown 07:E4A3` 不向下移动。
    let layout = room_with_passable(|_, _| true);
    let elevator = ElevatorSolid {
        position_x: 128,
        position_y: 131,
    };
    let supported = RoomCollision {
        layout: &layout,
        other_layout: None,
        active_page: 0,
        scroll_up_layout: None,
        scroll_down_layout: None,
        elevator: Some(elevator),
    };
    let unsupported = RoomCollision {
        elevator: None,
        ..supported
    };

    // 对照：无电梯时空房起落。
    let mut falling = Player::new_ready();
    falling.physics_active = true;
    falling.position = Position { x: 128, y: 113 };
    let _ = falling.tick_with_room(&InputIntent::default(), unsupported);
    assert_eq!(falling.accel_y, FALL_ACCEL, "无电梯支撑时应起落");

    // 站电梯顶：不起落、不下移、不下落。
    let mut standing = Player::new_ready();
    standing.physics_active = true;
    standing.position = Position { x: 128, y: 113 };
    let _ = standing.tick_with_room(&InputIntent::default(), supported);
    assert_eq!(standing.accel_y, 0, "站电梯顶不得启动下落");
    assert_eq!(standing.position.y, 113, "站电梯顶不得向下移动");
    assert!(standing.on_ground);
}

#[test]
fn new_ready_is_still_until_control_input_activates_physics() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    assert_eq!(player.position, Position { x: 128, y: 176 });
    assert_eq!(player.health, Health { energy: 300 });
    assert_eq!(player.action, PlayerAction::Standing);
    assert!(!player.is_ready());
    let produced = run_frames(&mut player, &layout, 362, 371, |_| Buttons::none());
    assert!(produced.is_empty());
    assert_eq!(player.position, Position { x: 128, y: 176 });
    // 首个操控输入（射击）激活物理；事件帧 y 仍 176，随后落到 y=177 并稳定。
    let hold = Buttons {
        shoot: true,
        ..Buttons::none()
    };
    let mut prev = Buttons::none();
    let tick = player.tick(&edge_intent(hold, &mut prev), &layout);
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Right,
            origin: Position { x: 128, y: 176 },
        })
    );
    assert!(tick.events.is_empty());
    assert!(player.is_ready());
    assert_eq!(player.position, Position { x: 128, y: 176 });
    let produced = run_frames(&mut player, &layout, 372, 385, |_| Buttons::none());
    assert!(produced.is_empty());
    assert_eq!(player.position, Position { x: 128, y: 177 });
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn start_and_select_do_not_activate_physics() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &layout, 362, 380, |frame| {
        if (362..=365).contains(&frame) {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else if (370..=373).contains(&frame) {
            Buttons {
                select: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        }
    });
    assert!(!player.is_ready());
    assert_eq!(player.position, Position { x: 128, y: 176 });
    assert_eq!(player.action, PlayerAction::Standing);
    // 首个操控输入才激活物理：right 让玩家就绪并开始移动。
    let _ = run_frames(&mut player, &layout, 381, 420, |_| right_only());
    assert!(player.is_ready());
    assert!(player.position.x > 128);
}

#[test]
fn walk_matches_s1_oracle_trajectory() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut snapshots = std::collections::BTreeMap::new();
    let mut prev = Buttons::none();
    for frame in 362..=900 {
        let held = if (802..=810).contains(&frame) {
            right_only()
        } else {
            Buttons::none()
        };
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        assert_eq!(tick.fire, None);
        assert!(
            tick.events.is_empty(),
            "unexpected events at frame {frame}: {:?}",
            tick.events
        );
        if matches!(frame, 800 | 805 | 810 | 900) {
            snapshots.insert(frame, (player.position.x, player.position.y));
        }
    }
    assert_eq!(snapshots[&800], (128, 176));
    assert_eq!(snapshots[&805], (129, 177));
    assert_eq!(snapshots[&810], (134, 177));
    assert_eq!(snapshots[&900], (134, 177));

    // 连续按住右到 850：无滚动模型里 x 随输入前进到 194。
    // A 级证据：oracle 850 为 191，差的 3 px 来自旧核心滚动/载房窗
    // （physics.rs:1725-1750 `defer_if_load_consumed` 吞掉 x 递增；oracle
    // f817 x=143 停、f819 x=145 停），阶段 1 明确不实现滚动/房间切换。
    let mut long = Player::new_ready();
    run_frames(&mut long, &layout, 362, 801, |_| Buttons::none());
    let mut prev = Buttons::none();
    for frame in 802..=850 {
        let held = right_only();
        long.tick(&edge_intent(held, &mut prev), &layout);
        if frame == 850 {
            assert_eq!(long.position, Position { x: 194, y: 177 });
        }
    }
}

#[test]
fn jump_matches_s1_oracle_trajectory() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut snapshots = std::collections::BTreeMap::new();
    let mut events_at = std::collections::BTreeMap::new();
    let mut prev = Buttons::none();
    for frame in 362..=960 {
        let held = if frame == 900 {
            Buttons {
                jump: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        if !tick.events.is_empty() {
            events_at.insert(frame, tick.events);
        }
        if matches!(frame, 900 | 901 | 920 | 960) {
            snapshots.insert(frame, (player.position.x, player.position.y));
        }
    }
    assert_eq!(events_at.get(&900), Some(&vec![PlayerEvent::Jumped]));
    assert_eq!(events_at.len(), 1);
    assert_eq!(snapshots[&900], (128, 176));
    assert_eq!(snapshots[&901], (128, 172));
    assert_eq!(snapshots[&920], (128, 147));
    assert_eq!(snapshots[&960], (128, 177));
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn variable_jump_cut_differs_from_held_jump() {
    let layout = floor_room();
    // 按住 A 完整跳 vs 起跳后松开 A（变高跳截断）：记录最高点（最小 y）。
    let mut held_player = Player::new_ready();
    let mut released_player = Player::new_ready();
    let mut held_min = i32::MAX;
    let mut released_min = i32::MAX;
    let mut held_prev = Buttons::none();
    let mut released_prev = Buttons::none();
    for frame in 362..=1300 {
        let mut held = Buttons::none();
        held.jump = (900..=960).contains(&frame);
        let mut released = Buttons::none();
        // 松键发生在上升且位移达到 32 之后的若干 tick。
        released.jump = (900..=910).contains(&frame);
        held_player.tick(&edge_intent(held, &mut held_prev), &layout);
        released_player.tick(&edge_intent(released, &mut released_prev), &layout);
        held_min = held_min.min(held_player.position.y);
        released_min = released_min.min(released_player.position.y);
    }
    assert!(
        held_min < released_min,
        "held jump should rise higher: {held_min} vs {released_min}"
    );
    assert!(released_player.jump_displacement != 0);
    assert!(held_player.position.y == 177 && released_player.position.y == 177);
}

#[test]
fn variable_jump_cuts_exactly_at_32_pixels_of_rise() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    // 先以射击激活物理并落到 y=177，避免激活 tick 的残留小数部跳过阈值 32。
    let _ = run_frames(&mut player, &layout, 362, 362, |_| Buttons {
        shoot: true,
        ..Buttons::none()
    });
    let _ = run_frames(&mut player, &layout, 363, 899, |_| Buttons::none());
    assert_eq!(player.position, Position { x: 128, y: 177 });
    let _ = run_frames(&mut player, &layout, 900, 909, |_| Buttons {
        jump: true,
        ..Buttons::none()
    });
    assert_eq!(player.position.y, 145);
    assert_eq!(player.jump_displacement, 32);
    // f910 松开 jump：位移恰为 32（>= 阈值）时本 tick 截断上升速度，最高点停在 145。
    let mut prev = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    assert!(tick.events.is_empty());
    assert_eq!(player.position.y, 145);
    let _ = run_frames(&mut player, &layout, 911, 1000, |_| Buttons::none());
    assert_eq!(player.position.y, 177);
}

#[test]
fn running_jump_does_not_emit_jumped_and_lands_back_to_running() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut jumped = false;
    let mut prev = Buttons::none();
    for frame in 362..=1000 {
        let mut held = Buttons::none();
        if (800..=1000).contains(&frame) {
            held.right = true;
        }
        if frame == 880 {
            held.jump = true;
        }
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        if tick.events.iter().any(|e| matches!(e, PlayerEvent::Jumped)) {
            jumped = true;
        }
        if frame == 900 {
            assert!(!jumped, "running jump must not emit Jumped");
        }
        if frame == 914 {
            // 有方向（按住右）跑跳落地：就在落地 tick 回 Running，而非等到下一 tick。
            assert_eq!((player.position.y, player.action), (177, PlayerAction::Running));
        }
    }
    assert!(!jumped);
    assert_eq!(player.action, PlayerAction::Running);
    assert_eq!(player.facing, Facing::Right);
    assert!(player.position.x > 137);
}

#[test]
fn jump_displacement_is_pixel_count_and_not_cleared_on_landing() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &layout, 362, 899, |_| Buttons::none());
    let held = Buttons {
        jump: true,
        ..Buttons::none()
    };
    let mut prev = Buttons::none();
    let tick = player.tick(&edge_intent(held, &mut prev), &layout);
    assert_eq!(tick.events, vec![PlayerEvent::Jumped]);
    assert_eq!(player.jump_displacement, 0);
    let _ = run_frames(&mut player, &layout, 901, 970, |_| Buttons::none());
    assert_eq!(player.position.y, 177);
    assert_ne!(player.jump_displacement, 0, "landing does not clear jump_displacement");
}

#[test]
fn shoot_request_only_on_press_and_gravity_settles() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    // 先以 edge 意图保持安静到 949（模拟阶段 1 的静止玩家，尚未激活物理）。
    let mut prev = Buttons::none();
    for _ in 0..1 {
        let _ = player.tick(&edge_intent(Buttons::none(), &mut prev), &layout);
    }
    let held = Buttons {
        shoot: true,
        ..Buttons::none()
    };
    let tick = player.tick(&edge_intent(held, &mut prev), &layout);
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Right,
            origin: Position { x: 128, y: 176 },
        })
    );
    assert!(tick.events.is_empty());
    assert_eq!(player.position, Position { x: 128, y: 176 });
    // 按住不重复发射（无 retrig 的 edge 驱动下）。
    for frame in 951..=960 {
        let tick = player.tick(&edge_intent(held, &mut prev), &layout);
        assert_eq!(tick.fire, None, "frame {frame}");
        assert!(tick.events.is_empty());
    }
    assert_eq!(player.position, Position { x: 128, y: 177 });
}

#[test]
fn holding_shoot_retriggers_fire_request_after_32_then_every_8() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut decoder = InputDecoder::new();
    let held = Buttons {
        shoot: true,
        ..Buttons::none()
    };
    // 按下 tick：changed.shoot=True → 请求。
    let first = player.tick(&decoder.decode(held), &layout);
    assert!(first.fire.is_some());
    // 稳定按住：31 个无变化 tick 不请求；第 32 个无变化 tick retrig → 请求。
    for frame in 1..=31 {
        let tick = player.tick(&decoder.decode(held), &layout);
        assert_eq!(tick.fire, None, "frame {frame}");
    }
    let retrig = player.tick(&decoder.decode(held), &layout);
    assert!(retrig.fire.is_some(), "32 帧后首次 retrig 请求");
    // 此后周期 8：7 帧静默、第 8 帧请求（共 3 轮）。
    for period in 1..=3 {
        for frame in 1..=7 {
            let tick = player.tick(&decoder.decode(held), &layout);
            assert_eq!(tick.fire, None, "period {period} frame {frame}");
        }
        let tick = player.tick(&decoder.decode(held), &layout);
        assert!(tick.fire.is_some(), "period {period} 第 8 帧请求");
    }
}

#[test]
fn horizontal_wall_stops_at_block_boundary_and_deceleration_returns_to_standing() {
    let layout = wall_room(17);
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &layout, 362, 799, |_| Buttons::none());
    let produced = run_frames(&mut player, &layout, 800, 900, |_| right_only());
    assert!(produced.is_empty());
    // 8px 对齐门：首次 x+rx 对齐于 x=132 查撞点列 17（x=136）固实，停在 132。
    assert_eq!(player.position.x, 132);
    assert_eq!(player.position.y, 177);
    // 无输入回 Standing 并清速度。
    let _ = run_frames(&mut player, &layout, 901, 920, |_| Buttons::none());
    assert_eq!(player.action, PlayerAction::Standing);
    let x_before = player.position.x;
    let _ = run_frames(&mut player, &layout, 921, 930, |_| Buttons::none());
    assert_eq!(player.position.x, x_before);
}

#[test]
fn turning_reverses_horizontal_velocity() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &layout, 362, 799, |_| Buttons::none());
    let _ = run_frames(&mut player, &layout, 800, 830, |_| right_only());
    let peak = player.position.x;
    assert!(peak > 128);
    let _ = run_frames(&mut player, &layout, 831, 880, |_| Buttons {
        left: true,
        ..Buttons::none()
    });
    assert_eq!(player.facing, Facing::Left);
    assert!(player.position.x < peak);
    let _ = run_frames(&mut player, &layout, 881, 900, |_| Buttons::none());
    assert_eq!(player.action, PlayerAction::Standing);
}

#[test]
fn ceiling_and_floor_block_vertical_movement() {
    let layout = ceiling_room();
    let mut player = Player::new_ready();
    // 先以一次射击激活物理并落地，再在 900 起跳测天花板。
    let _ = run_frames(&mut player, &layout, 362, 400, |frame| {
        if frame == 362 {
            Buttons {
                shoot: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        }
    });
    assert_eq!(player.position.y, 177, "floor stops fall");
    let mut prev = Buttons::none();
    let mut min_y = i32::MAX;
    for frame in 401..=1000 {
        let held = if frame == 900 {
            Buttons {
                jump: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        player.tick(&edge_intent(held, &mut prev), &layout);
        min_y = min_y.min(player.position.y);
    }
    assert!(min_y >= 167, "ceiling should block upward movement, min y {min_y}");
    assert_eq!(player.position.y, 177, "lands back on floor");
}

#[test]
fn unaligned_fall_pixel_does_not_query_collision() {
    // 行 23/24 均固实：y=176 时检查点 y+15=191 未对齐，不查 row23 而落到 177；
    // 到 y=177 时 y+15=192 对齐 row24 才受阻停住。若误查 row23 会永远停在 176。
    let layout = room_with_passable(|row, _| row < 23);
    let mut player = Player::new_ready();
    let held = Buttons {
        shoot: true,
        ..Buttons::none()
    };
    let mut prev = Buttons::none();
    let tick = player.tick(&edge_intent(held, &mut prev), &layout);
    assert!(tick.fire.is_some());
    assert_eq!(player.position.y, 176);
    let _ = run_frames(&mut player, &layout, 1, 15, |_| Buttons::none());
    assert_eq!(player.position.y, 177);
}

#[test]
fn unaligned_rise_pixel_does_not_query_collision() {
    // 行 18 起固实。起跳仅当 y-15 对齐（y=175）时才查撞并停在 y=175；
    // 若在未对齐的 y=177 就查撞会完全不出脚（min_y 停在 177）。
    let layout = room_with_passable(|row, _| row < 18);
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &layout, 362, 400, |frame| {
        if frame == 362 {
            Buttons {
                shoot: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        }
    });
    assert_eq!(player.position.y, 177);
    let mut prev = Buttons::none();
    let mut min_y = player.position.y;
    for frame in 401..=500 {
        let held = if frame == 450 {
            Buttons {
                jump: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        let _ = player.tick(&edge_intent(held, &mut prev), &layout);
        min_y = min_y.min(player.position.y);
    }
    assert_eq!(min_y, 175);
}

#[test]
fn unaligned_horizontal_pixels_do_not_query_collision() {
    // 右：仅 col16 固实。x=128 时 x+4=132 未与列边对齐，第一个对齐查询在 x=132
    // 查 col17（可通行），故玩家在不在对齐边时平安穿过 col16 到 x=164。
    let right_layout = room_with_passable(|row, col| row < 24 && col != 16);
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &right_layout, 802, 830, |_| right_only());
    assert_eq!(player.position, Position { x: 164, y: 177 });

    // 左：仅 col14 固实。x=128 时 x-4=124 未对齐，走到 x=124（对齐）才查 col14 受阻停下。
    let left_layout = room_with_passable(|row, col| row < 24 && col != 14);
    let mut player = Player::new_ready();
    let _ = run_frames(&mut player, &layout_for_left(), 802, 810, |_| Buttons {
        left: true,
        ..Buttons::none()
    });
    assert_eq!(player.position, Position { x: 124, y: 177 });
    let _ = left_layout;
}

#[test]
fn standing_running_fire_uses_pre_turn_facing_and_pre_physics_origin() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut decoder = InputDecoder::new();
    // 第一 tick：right+shoot 同按（old 空）→ Standing 先更新 facing 再捕获开火。
    let first = decoder_tick(
        &mut player,
        &layout,
        &mut decoder,
        Buttons {
            left: true,
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(
        first.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Left,
            origin: Position { x: 128, y: 176 },
        })
    );
    assert_eq!(player.facing, Facing::Left);
    assert_eq!(player.action, PlayerAction::Running);

    // 重新以右跑并落地稳定。
    let mut p2 = Player::new_ready();
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(&mut p2, &layout, &mut dec, right_only());
    for _ in 0..30 {
        let _ = decoder_tick(&mut p2, &layout, &mut dec, right_only());
    }
    assert_eq!(p2.action, PlayerAction::Running);
    assert_eq!(p2.facing, Facing::Right);
    assert!(p2.position.x > 128);
    // 同 tick 新按 left + B：先以旧朝向 Right 求开火，再转向 Left。
    let before = p2.position;
    let left_shoot = Buttons {
        left: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = decoder_tick(&mut p2, &layout, &mut dec, left_shoot);
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Right,
            origin: before,
        })
    );
    assert_eq!(p2.facing, Facing::Left);
    // Run 地面开火请求用转向前的朝向，而物理仍按转向后朝向/速度执行。
    assert_eq!(tick.events, Vec::<PlayerEvent>::new());
}

#[test]
fn running_ground_up_fire_uses_phase_table_and_keeps_anim_reset() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut decoder = InputDecoder::new();
    let right = Buttons {
        right: true,
        ..Buttons::none()
    };
    for _ in 0..31 {
        let _ = decoder_tick(&mut player, &layout, &mut decoder, right);
    }
    assert_eq!(player.action, PlayerAction::Running);
    assert_eq!(player.accel_y, 0);
    // 进入 RunPntUp：set_samus_anim(55) + advance(3) → 帧 64、index 56、delay 3
    // （FCEUX `/tmp/p3_ram/p3.ram.txt` f1294）。
    let up = Buttons {
        right: true,
        up: true,
        ..Buttons::none()
    };
    let _ = decoder_tick(&mut player, &layout, &mut decoder, up);
    assert_eq!(player.anim_reset, ANIM_RUN_POINT_UP);
    assert_eq!(player.anim_index, 56);
    assert_eq!(player.anim_frame, 64);
    assert_eq!(player.anim_delay, 3);

    // 跑动上指开火：FireSamusProjectileUpwards 在 status=sa_Run(1) 时直接 rts，
    // 不先写 StandFire(9)；相位取进入开火前的 animIndex(56)−animReset(55)=1
    // → 表[1]=59(RunPntUpFire1) → UpdateObjAnim(3) 取帧 70、index 60。
    // （FCEUX f1295：frame=70 delay=3 reset=55 index=60。）
    let up_fire = Buttons {
        right: true,
        up: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = decoder_tick(&mut player, &layout, &mut decoder, up_fire);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Upwards));
    assert_eq!(player.anim_reset, ANIM_RUN_POINT_UP);
    assert_eq!(player.anim_index, 60);
    assert_eq!(player.anim_frame, 70);
    assert_eq!(player.anim_delay, 3);
}

#[test]
fn running_ground_up_fire_phase_table_matches_cdf6() {
    let layout = floor_room();
    for (phase, expected_frame, expected_next_index) in [(0u8, 72u8, 64u8), (1, 70, 60), (2, 71, 62), (3, 72, 64)] {
        let mut player = Player::new_ready();
        player.action = PlayerAction::Running;
        player.anim_reset = ANIM_RUN_POINT_UP;
        player.anim_index = ANIM_RUN_POINT_UP + phase;
        player.anim_delay = 0;
        let mut prev = Buttons {
            right: true,
            up: true,
            ..Buttons::none()
        };
        let intent = edge_intent(
            Buttons {
                right: true,
                up: true,
                shoot: true,
                ..Buttons::none()
            },
            &mut prev,
        );
        let _tick = player.tick(&intent, &layout);
        assert_eq!(player.anim_reset, ANIM_RUN_POINT_UP, "phase {phase}");
        assert_eq!(player.anim_frame, expected_frame, "phase {phase}");
        assert_eq!(player.anim_index, expected_next_index, "phase {phase}");
        assert_eq!(player.anim_delay, 3, "phase {phase}");
    }
}

#[test]
fn running_ground_fire_without_up_uses_run_fire_animation() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut decoder = InputDecoder::new();
    let right = Buttons {
        right: true,
        ..Buttons::none()
    };
    for _ in 0..31 {
        let _ = decoder_tick(&mut player, &layout, &mut decoder, right);
    }
    assert_eq!(player.action, PlayerAction::Running);
    assert_eq!(player.accel_y, 0);
    assert_eq!(player.anim_reset, ANIM_RUN);
    let right_fire = Buttons {
        right: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = decoder_tick(&mut player, &layout, &mut decoder, right_fire);
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Forwards));
    // 非上指：FireSamusProjectileForwards 先置 StandFire(9) 后 SamusRun_Fire 写 34，
    // UpdateObjAnim(3) 取帧 12、index 35。
    assert_eq!(player.anim_reset, ANIM_RUN);
    assert_eq!(player.anim_index, 35);
    assert_eq!(player.anim_frame, 12);
    assert_eq!(player.anim_delay, 3);
}

#[test]
fn ground_fire_respects_up_held_but_air_fire_uses_animation_state() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut decoder = InputDecoder::new();
    // Standing + UP + B：向上开火（地面按 held.up）。
    let tick = decoder_tick(
        &mut player,
        &layout,
        &mut decoder,
        Buttons {
            up: true,
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Upwards,
            facing: Facing::Right,
            origin: Position { x: 128, y: 176 },
        })
    );
    assert_eq!(player.action, PlayerAction::AimingUp);

    // 空中 Running：低空下落（disp<24→ANIM_JUMP）即使按住 UP，B 仍向前（不读 held.up）。
    let mut air = Player::new_ready();
    air.physics_active = true;
    air.action = PlayerAction::Running;
    air.accel_y = GRAVITY;
    air.velocity_y.set_int(2);
    air.jump_displacement = 10;
    air.anim_reset = ANIM_JUMP;
    let mut dec = InputDecoder::new();
    let before = air.position;
    let tick = decoder_tick(
        &mut air,
        &layout,
        &mut dec,
        Buttons {
            up: true,
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Forwards,
            facing: Facing::Right,
            origin: before,
        })
    );

    // 空中 Running 保持 0x35（下落 disp>=24）→ B 向上。
    let mut air35 = Player::new_ready();
    air35.physics_active = true;
    air35.action = PlayerAction::Running;
    air35.accel_y = GRAVITY;
    air35.velocity_y.set_int(1);
    air35.jump_displacement = 24;
    air35.anim_reset = ANIM_JUMP_POINT_UP;
    let mut dec = InputDecoder::new();
    let tick = decoder_tick(
        &mut air35,
        &layout,
        &mut dec,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(tick.fire.map(|f| f.direction), Some(FireDirection::Upwards));
}

#[test]
fn aiming_up_to_jumping_aiming_up_keeps_up_fire_after_release_and_settles() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut dec = InputDecoder::new();
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    // 按 UP 进入 AimingUp 并落地。
    for _ in 0..20 {
        let _ = decoder_tick(&mut player, &layout, &mut dec, up);
    }
    assert_eq!(player.action, PlayerAction::AimingUp);
    assert_eq!(player.position.y, 177);

    // AimingUp 按 B：向上（ground held.up）。
    let tick = decoder_tick(
        &mut player,
        &layout,
        &mut dec,
        Buttons {
            up: true,
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Upwards,
            facing: Facing::Right,
            origin: Position { x: 128, y: 177 },
        })
    );

    // 按住 UP+跳：JumpingAimingUp（无 Jumped 事件），anim 0x35。
    let tick = decoder_tick(
        &mut player,
        &layout,
        &mut dec,
        Buttons {
            up: true,
            jump: true,
            ..Buttons::none()
        },
    );
    assert!(!tick.events.contains(&PlayerEvent::Jumped));
    assert_eq!(player.action, PlayerAction::JumpingAimingUp);
    assert_eq!(player.anim_reset, ANIM_JUMP_POINT_UP);

    // 空中松开 UP（仍按跳）：保持 0x35；再按 B 仍向上（不读 held.up）。
    for _ in 0..3 {
        let _ = decoder_tick(
            &mut player,
            &layout,
            &mut dec,
            Buttons {
                jump: true,
                ..Buttons::none()
            },
        );
    }
    assert_eq!(player.action, PlayerAction::JumpingAimingUp);
    assert_eq!(player.anim_reset, ANIM_JUMP_POINT_UP);
    let before = player.position;
    let tick = decoder_tick(
        &mut player,
        &layout,
        &mut dec,
        Buttons {
            jump: true,
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(
        tick.fire,
        Some(FireRequest {
            direction: FireDirection::Upwards,
            facing: Facing::Right,
            origin: before,
        })
    );

    // 松手落地：UP 不按 → Standing。
    for _ in 0..300 {
        let _ = decoder_tick(&mut player, &layout, &mut dec, Buttons::none());
    }
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(player.position.y, 177);
}

#[test]
fn aiming_up_release_keeps_physics_then_settles_to_standing() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    let mut decoder = InputDecoder::new();
    let up = Buttons {
        up: true,
        ..Buttons::none()
    };
    for _ in 0..20 {
        let _ = player.tick(&decoder.decode(up), &layout);
    }
    assert_eq!(player.action, PlayerAction::AimingUp);
    assert_eq!(player.position.y, 177);
    player.velocity_x.set_int(2); // 本 tick 物理先按旧速度走
    let tick = player.tick(&decoder.decode(Buttons::none()), &layout);
    assert!(tick.events.is_empty());
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(player.anim_reset, ANIM_STAND);
    assert_eq!(player.velocity_x.int_byte(), 0);
    assert_eq!(player.accel_x, 0);
}

#[test]
fn rolling_requires_morph_ball_and_ground_and_can_get_up() {
    let layout = floor_room();
    // 无 MORPH：DOWN 不进入滚球。
    let mut no_morph = Player::new_ready();
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut no_morph,
        &layout,
        &mut dec,
        Buttons {
            down: true,
            ..Buttons::none()
        },
    );
    assert_eq!(no_morph.action, PlayerAction::Standing);

    // 空中（accel_y!=0）：即使有 MORPH 也不进入滚球。
    let mut air = Player::new_ready();
    air.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    air.physics_active = true;
    air.accel_y = GRAVITY;
    air.velocity_y.set_int(-1);
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut air,
        &layout,
        &mut dec,
        Buttons {
            down: true,
            ..Buttons::none()
        },
    );
    assert_ne!(air.action, PlayerAction::Rolling);

    // 有 MORPH 且在地面：按 DOWN 当帧先走物理（旧 `SamusStand` → `SetSamusData` →
    // 尾 `SetSamusRoll` 需物理后 `accel_y==0`）；new_ready 在 y=176 起跳首帧会进入下落，
    // 落地（y=177）后的下一帧才真正 Rolling。
    let mut roll = Player::new_ready();
    roll.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut dec = InputDecoder::new();
    let first = decoder_tick(
        &mut roll,
        &layout,
        &mut dec,
        Buttons {
            down: true,
            ..Buttons::none()
        },
    );
    assert_eq!(roll.action, PlayerAction::Standing);
    assert!(first.place_bomb.is_none());
    let down = Buttons {
        down: true,
        ..Buttons::none()
    };
    // 前 4 tick（f803–f806）仍在起落/首帧未落地，目标 Rolling 经物理后门退回 Standing。
    for _ in 0..4 {
        let _ = decoder_tick(&mut roll, &layout, &mut dec, down);
        assert_eq!(roll.action, PlayerAction::Standing);
    }
    // 第 5 tick（f807）物理在本 tick 落到 y=177 并清 accel_y：后置门当帧即 Rolling
    // （ROM 07:CC36→SetSamusRoll 07:D0B5；oracle f806 standing / f807 rolling）。
    let _ = decoder_tick(&mut roll, &layout, &mut dec, down);
    assert_eq!(roll.action, PlayerAction::Rolling);
    assert_eq!(roll.position.y, 177);
    assert_eq!(roll.anim_reset, ANIM_ROLL);
    // 滚球中左右移动：面向 Right（DOWN 首 tick 后 facing 默认 Right，但按 left/right 变化）。
    for _ in 0..10 {
        let _ = decoder_tick(
            &mut roll,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                right: true,
                ..Buttons::none()
            },
        );
    }
    // 滚球半高 radiusY=8：地面停驻在 y=184（站立半高 15 时为 177）。
    for _ in 0..40 {
        let _ = decoder_tick(
            &mut roll,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                right: true,
                ..Buttons::none()
            },
        );
    }
    let rolled_x = roll.position.x;
    assert!(rolled_x > 128);
    assert_eq!(roll.position.y, 184, "球态 radiusY=8 → 地面中心 y=184");
    assert_eq!(roll.radius_y, ROLL_HALF_HEIGHT);
    assert_eq!(roll.action, PlayerAction::Rolling);

    // 起身：松开 DOWN 按 JUMP（changed.jump && !held.down）→ 抬升 11px 并回 Standing。
    let before = roll.position;
    let tick = decoder_tick(
        &mut roll,
        &layout,
        &mut dec,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert_eq!(roll.action, PlayerAction::Standing);
    assert_eq!(roll.position.y, before.y - 11);
    assert!(tick.events.is_empty());

    // 起身探测受阻：y=184、临时半径 16（8+8）⇒ 测试点 y-16-8=160（row20）
    // 对齐且固实 → 不起身（保持滚球，本 tick 末半径写回 8）。
    let blocked_layout = room_with_passable(|row, _| row != 20);
    let mut blocked = Player::new_ready();
    blocked.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    blocked.physics_active = true;
    blocked.action = PlayerAction::Rolling;
    blocked.radius_y = ROLL_HALF_HEIGHT;
    // 滚球态动画帧为 Roll*（radiusY=8）：帧末 `apply_anim_frame_radii` 会写回 8。
    blocked.force_anim_state_for_test(ANIM_ROLL, ANIM_ROLL);
    blocked.position = Position { x: 128, y: 184 };
    blocked.vel_y_zero_for_test();
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut blocked,
        &blocked_layout,
        &mut dec,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert_eq!(blocked.action, PlayerAction::Rolling);
    assert_eq!(blocked.radius_y, ROLL_HALF_HEIGHT);

    // 8px 对齐门：临时半径 16 时撞点 y-24=151 非对齐 ⇒ 不取瓦（即便 row18 固实也起身）。
    let unaligned_layout = room_with_passable(|row, _| row != 18);
    let mut unaligned = Player::new_ready();
    unaligned.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    unaligned.physics_active = true;
    unaligned.action = PlayerAction::Rolling;
    unaligned.radius_y = ROLL_HALF_HEIGHT;
    unaligned.position = Position { x: 128, y: 175 };
    unaligned.vel_y_zero_for_test();
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut unaligned,
        &unaligned_layout,
        &mut dec,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert_eq!(unaligned.action, PlayerAction::Standing);
    assert_eq!(unaligned.position.y, 164);
    assert_eq!(unaligned.radius_y, HALF_HEIGHT);
}

#[test]
fn rolling_unroll_wraps_y_modulo_240_in_vertical_rooms_and_fails_in_horizontal_rooms() {
    // 旧 `SamusRoll` 起身：`-$0B` 经 `ApplySpeedToPosition 07:FD8F`。
    let layout = room_with_passable(|_, _| true);

    // 竖滚房（ScrollDir=Up）：y=1 → 1-11 下溢，再 -0x10 → y=230，Temp0B_PositionHi
    // 递增（翻页，vertical_page_flip 翻转）。oracle f3552：O y=230（I 旧实现 mod 256=246）。
    let mut p = Player::new_ready();
    p.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    p.physics_active = true;
    p.action = PlayerAction::Rolling;
    p.radius_y = ROLL_HALF_HEIGHT;
    p.position = Position { x: 128, y: 1 };
    p.scroll.viewport.direction = ScrollDirection::Up;
    p.vel_y_zero_for_test();
    let flip_before = p.vertical_page_flip();
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut p,
        &layout,
        &mut dec,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert_eq!(p.action, PlayerAction::Standing);
    assert_eq!(p.position.y, 230);
    assert_ne!(p.vertical_page_flip(), flip_before);

    // 横滚房（ScrollDir=Right）：越界视为移动失败（Temp08 不写回）→ y 不变、不翻页。
    let mut q = Player::new_ready();
    q.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    q.physics_active = true;
    q.action = PlayerAction::Rolling;
    q.radius_y = ROLL_HALF_HEIGHT;
    q.position = Position { x: 128, y: 1 };
    q.scroll.viewport.direction = ScrollDirection::Right;
    q.vel_y_zero_for_test();
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(
        &mut q,
        &layout,
        &mut dec,
        Buttons {
            jump: true,
            ..Buttons::none()
        },
    );
    assert_eq!(q.action, PlayerAction::Standing);
    assert_eq!(q.position.y, 1);
}

#[test]
fn bomb_placement_gate_only_on_rolling_path() {
    let layout = floor_room();
    let base = AbilitySet::empty().with(AbilitySet::MORPH_BALL).with(AbilitySet::BOMBS);

    // Standing+DOWN+B 同 tick：照常开火、进入滚球，但不放置炸弹（无 place_bomb）。
    let mut p = Player::new_ready();
    p.abilities = base;
    let mut dec = InputDecoder::new();
    let down_shoot = Buttons {
        down: true,
        shoot: true,
        ..Buttons::none()
    };
    let tick = decoder_tick(&mut p, &layout, &mut dec, down_shoot);
    assert!(tick.fire.is_some());
    assert_eq!(tick.place_bomb, None);
    // 物理后 SetSamusRoll 门：首帧从 y=176 下落，暂为 Standing；落地帧（第 5 tick）当帧滚球。
    assert_eq!(p.action, PlayerAction::Standing);
    let down_held = Buttons {
        down: true,
        ..Buttons::none()
    };
    for _ in 0..4 {
        let _ = decoder_tick(&mut p, &layout, &mut dec, down_held);
        assert_eq!(p.action, PlayerAction::Standing);
    }
    let _ = decoder_tick(&mut p, &layout, &mut dec, down_held);
    assert_eq!(p.action, PlayerAction::Rolling);

    // 稳定到滚球地面（radiusY=8 → y=184）。
    for _ in 0..40 {
        let _ = decoder_tick(
            &mut p,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
    }
    assert_eq!(p.position.y, 184);
    // Rolling 中按下 B：无论 abilities 与否，place_bomb 由 Rolling 路径门决定。
    let before = p.position;
    let tick = decoder_tick(&mut p, &layout, &mut dec, down_shoot);
    assert_eq!(tick.place_bomb, Some(PlaceBombRequest { origin: before }));
    assert_eq!(tick.fire, None, "滚球中不开光束");

    // 无 BOMBS：不发放置请求也不开火。
    let mut no_bombs = Player::new_ready();
    no_bombs.abilities = AbilitySet::empty().with(AbilitySet::MORPH_BALL);
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(&mut no_bombs, &layout, &mut dec, down_shoot);
    for _ in 0..40 {
        let _ = decoder_tick(
            &mut no_bombs,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
    }
    let tick = decoder_tick(&mut no_bombs, &layout, &mut dec, down_shoot);
    assert_eq!(tick.place_bomb, None);
    assert_eq!(tick.fire, None);

    // on_elevator=true 门：无放置请求。
    let mut elev = Player::new_ready();
    elev.abilities = base;
    elev.on_elevator = true;
    let mut dec = InputDecoder::new();
    let _ = decoder_tick(&mut elev, &layout, &mut dec, down_shoot);
    for _ in 0..40 {
        let _ = decoder_tick(
            &mut elev,
            &layout,
            &mut dec,
            Buttons {
                down: true,
                ..Buttons::none()
            },
        );
    }
    let tick = decoder_tick(&mut elev, &layout, &mut dec, down_shoot);
    assert_eq!(tick.place_bomb, None);

    // 物理前 speed_y 整数部非 0：无放置请求。
    let mut moving = Player::new_ready();
    moving.abilities = base;
    moving.physics_active = true;
    moving.action = PlayerAction::Rolling;
    moving.radius_y = ROLL_HALF_HEIGHT;
    moving.position = Position { x: 128, y: 184 };
    moving.velocity_y.set_int(1);
    let mut dec = InputDecoder::new();
    let tick = decoder_tick(
        &mut moving,
        &layout,
        &mut dec,
        Buttons {
            shoot: true,
            ..Buttons::none()
        },
    );
    assert_eq!(tick.place_bomb, None);
}

#[test]
fn direct_health_change_ignores_invulnerability_but_keeps_varia_and_death() {
    let mut p = Player::new_ready();
    p.invulnerable_frames = 50;
    p.health.energy = 300;
    let events = p.apply_direct_health_change_bcd(4);
    assert_eq!(p.health.energy, 296);
    assert_eq!(p.invulnerable_frames, 50);
    assert_eq!(events, vec![PlayerEvent::Damaged { health: p.health }]);

    let mut varia = Player::new_ready();
    varia.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
    varia.health.energy = 300;
    let _ = varia.apply_direct_health_change_bcd(4);
    assert_eq!(varia.health.energy, 298);

    let mut dead = Player::new_ready();
    dead.health.energy = 3;
    let events = dead.apply_direct_health_change_bcd(4);
    assert_eq!(dead.action, PlayerAction::Dead);
    assert_eq!(dead.health.energy, 0);
    assert!(events.contains(&PlayerEvent::Died));
}

#[test]
fn damage_sources_bcd_varia_and_events() {
    // 普通受击：300 - 0x80 = 220。
    let mut p = Player::new_ready();
    let events = p.apply_damage(
        128,
        DamageSource::EnemyBody {
            same_column: false,
            from_left: true,
        },
    );
    assert_eq!(
        events,
        vec![PlayerEvent::Damaged {
            health: Health { energy: 220 }
        }]
    );
    assert_eq!(p.health.energy, 220);
    // 受击速度/无敌延迟到下一拍物理开头（旧 CheckHealthStatus）。
    assert_eq!(p.invulnerable_frames, 0);
    assert_eq!(p.knockback_dir, Some(Facing::Right));
    assert!(p.knockback_flicker);
    assert_eq!(p.velocity_y.int_byte(), 0);
    assert_eq!(p.accel_y, 0);
    assert!(!p.low_health_beep);
    p.tick_invulnerability();
    assert_eq!(p.invulnerable_frames, 49);
    assert_eq!(p.velocity_y.int_byte(), HIT_KNOCKBACK_VELOCITY_Y as u8);
    assert_eq!(p.accel_y, HIT_KNOCKBACK_ACCEL_Y);
    // 无敌期间忽略。
    assert!(p
        .apply_damage(16, DamageSource::EnemyProjectile { from_left: true })
        .is_empty());
    assert_eq!(p.health.energy, 220);

    // VARIA 半伤：300 - 0x40 = 260；768 半伤 = 0x0150 → 150。
    let mut varia = Player::new_ready();
    varia.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
    let _ = varia.apply_damage(
        128,
        DamageSource::EnemyBody {
            same_column: true,
            from_left: false,
        },
    );
    assert_eq!(varia.health.energy, 260);
    assert_eq!(varia.knockback_dir, Some(Facing::Left));

    let mut varia_odd = Player::new_ready();
    varia_odd.abilities = AbilitySet::empty().with(AbilitySet::VARIA_SUIT);
    let _ = varia_odd.apply_damage(
        768,
        DamageSource::EnemyBody {
            same_column: true,
            from_left: true,
        },
    );
    assert_eq!(varia_odd.health.energy, 150);

    // 三源方向/闪烁。
    let source_cases = [
        (
            DamageSource::EnemyBody {
                same_column: true,
                from_left: true,
            },
            Some(Facing::Right),
            true,
        ),
        (
            DamageSource::EnemyBody {
                same_column: false,
                from_left: false,
            },
            Some(Facing::Left),
            true,
        ),
        (
            DamageSource::EnemyProjectile { from_left: true },
            Some(Facing::Left),
            true,
        ),
        (
            DamageSource::EnemyProjectile { from_left: false },
            Some(Facing::Right),
            true,
        ),
        (
            DamageSource::SkreeProjectile {
                same_column: true,
                from_left: true,
            },
            None,
            true,
        ),
        (
            DamageSource::SkreeProjectile {
                same_column: false,
                from_left: true,
            },
            Some(Facing::Right),
            true,
        ),
        (
            DamageSource::SkreeProjectile {
                same_column: false,
                from_left: false,
            },
            Some(Facing::Left),
            true,
        ),
    ];
    for (source, dir, flicker) in source_cases {
        let mut target = Player::new_ready();
        let _ = target.apply_damage(16, source);
        assert_eq!(target.knockback_dir, dir, "source {source:?}");
        assert_eq!(target.knockback_flicker, flicker, "source {source:?}");
    }

    // 死亡 quirk：<0x10 结果也判死（20 - 11 → 9 无借位仍死）。
    let mut quirk = Player::new_ready();
    quirk.health.energy = 20;
    let events = quirk.apply_damage(
        17,
        DamageSource::EnemyBody {
            same_column: false,
            from_left: true,
        },
    );
    assert_eq!(quirk.health.energy, 0);
    assert_eq!(quirk.action, PlayerAction::Dead);
    assert_eq!(
        events,
        vec![
            PlayerEvent::Damaged {
                health: Health { energy: 0 }
            },
            PlayerEvent::Died
        ]
    );

    // 借位死亡：50 - 0x80 → 借位，死。
    let mut borrow = Player::new_ready();
    borrow.health.energy = 50;
    let events = borrow.apply_damage(128, DamageSource::EnemyProjectile { from_left: true });
    assert_eq!(borrow.health.energy, 0);
    assert_eq!(borrow.action, PlayerAction::Dead);
    assert_eq!(events.last(), Some(&PlayerEvent::Died));
    // 死后伤害忽略。
    assert!(borrow
        .apply_damage(16, DamageSource::EnemyProjectile { from_left: true })
        .is_empty());

    // 0 伤害不产生受击反应。
    let mut zero = Player::new_ready();
    assert!(zero
        .apply_damage(
            0,
            DamageSource::EnemyBody {
                same_column: false,
                from_left: true
            }
        )
        .is_empty());
    assert_eq!(zero.invulnerable_frames, 0);
}

#[test]
fn invulnerability_decrements_and_pushes_velocity_on_old_schedule() {
    let layout = floor_room();
    let mut player = Player::new_ready();
    // 激活并稳定落地（accel_x=0）。
    let _ = run_frames(&mut player, &layout, 362, 362, |_| Buttons {
        shoot: true,
        ..Buttons::none()
    });
    let _ = run_frames(&mut player, &layout, 363, 390, |_| Buttons::none());
    assert_eq!(player.position.y, 177);
    assert_eq!(player.accel_x, 0);

    let _ = player.apply_damage(
        16,
        DamageSource::EnemyBody {
            same_column: false,
            from_left: true,
        },
    );
    // 受击无敌延迟到下一拍物理开头（旧 CheckHealthStatus）：当拍仍 0。
    assert_eq!(player.invulnerable_frames, 0);
    // 直接驱动无敌衰减语义，避免 `int_x` 的 MAX_SPEED_GROUND 限幅掩盖调度。
    let mut pushed = Vec::new();
    for _ in 0..50 {
        player.tick_invulnerability();
        pushed.push(player.velocity_x.int_byte());
    }
    assert_eq!(player.invulnerable_frames, 0);
    assert_eq!(player.knockback_dir, None);
    // 旧 CheckHealthStatus：末拍（1→0）仍执行闪烁判定，下一拍才停。
    assert!(player.knockback_flicker);
    player.tick_invulnerability();
    assert!(!player.knockback_flicker);
    // 延迟值 50..1 对应 a=delay>>4：3×3、2×16、1×16、0×15。
    let mut expected = Vec::new();
    expected.extend(std::iter::repeat_n(3u8, 3));
    expected.extend(std::iter::repeat_n(2u8, 16));
    expected.extend(std::iter::repeat_n(1u8, 16));
    expected.extend(std::iter::repeat_n(0u8, 15));
    assert_eq!(pushed, expected);

    // a<3 且 accel_x!=0 → 跳过推速写入。
    let mut accel = Player::new_ready();
    accel.physics_active = true;
    accel.invulnerable_frames = 40;
    accel.knockback_dir = Some(Facing::Right);
    accel.accel_x = RUN_ACCEL;
    accel.velocity_x.set_int(7);
    accel.tick_invulnerability();
    assert_eq!(accel.velocity_x.int_byte(), 7, "a=2<3 且 accel_x!=0 跳过");
    assert_eq!(accel.invulnerable_frames, 39);

    // a<3 且 accel_x==0 → 清速度后写入推速 a。
    let mut clear = Player::new_ready();
    clear.physics_active = true;
    clear.invulnerable_frames = 40;
    clear.knockback_dir = Some(Facing::Right);
    clear.accel_x = 0;
    clear.velocity_x = Fixed { int: 7, frac: 0 };
    clear.tick_invulnerability();
    assert_eq!(clear.velocity_x.int_byte(), 2);
    assert_eq!(clear.velocity_x.frac_byte(), 0);

    // 左向推速取负。
    let mut left = Player::new_ready();
    left.physics_active = true;
    left.invulnerable_frames = 50;
    left.knockback_dir = Some(Facing::Left);
    left.tick_invulnerability();
    assert_eq!(left.velocity_x.int_byte() as i8, -3);
}
