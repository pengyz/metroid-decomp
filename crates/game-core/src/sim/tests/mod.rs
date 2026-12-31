//! `sim` 模块测试：公共 helper 与顺序切分的子测试模块。

use super::*;
use crate::room::RoomDoor;
use crate::{AreaId, DamageSource, Health, PlayerAction, Position, ProjectileState};

fn require_sim() -> Sim {
    Sim::new().expect("测试前置失败：起始房间内容未就绪（ensure_ready=false）")
}

fn area0_start() -> (u8, u8) {
    crate::content::installed_area_definition(0)
        .expect("area 0 definition 应由测试内容包提供")
        .start_cell
}

fn case_001_held(tick: u32) -> Buttons {
    if tick == 310 || tick == 350 {
        Buttons {
            start: true,
            ..Buttons::none()
        }
    } else {
        Buttons::none()
    }
}

fn tick_with(sim: &mut Sim, held: Buttons) -> Vec<GameEvent> {
    sim.tick(&InputFrame {
        held,
        player2: Buttons::none(),
    })
}

fn active_sfx_ids(sim: &Sim) -> Vec<SfxId> {
    sim.sound
        .slot_ids
        .iter()
        .flat_map(|slots| slots.iter().flatten().copied())
        .collect()
}

fn item_id_from_data(index: usize) -> crate::ItemId {
    let word = game_data::assets::item_data_at(index).expect("ItemData 条目存在");
    let low = (word & 255) as u8;
    let high = (word >> 8) as u8;
    let kind = ItemKind::try_from_u8(high >> 2).expect("ItemData kind 合法");
    let map_x = ((low >> 5) & 7) | ((high & 3) << 3);
    let map_y = low & 31;
    crate::ItemId::new(kind, map_x, map_y)
}

fn parse_case_buttons(source: &str, end_frame: u32) -> Vec<Buttons> {
    let mut schedule = vec![Buttons::none(); end_frame as usize + 1];
    let action = |name: &str| match name {
        "start" => Some(Buttons {
            start: true,
            ..Buttons::none()
        }),
        "select" => Some(Buttons {
            select: true,
            ..Buttons::none()
        }),
        "a" => Some(Buttons {
            jump: true,
            ..Buttons::none()
        }),
        "b" => Some(Buttons {
            shoot: true,
            ..Buttons::none()
        }),
        "left" => Some(Buttons {
            left: true,
            ..Buttons::none()
        }),
        "right" => Some(Buttons {
            right: true,
            ..Buttons::none()
        }),
        "up" => Some(Buttons {
            up: true,
            ..Buttons::none()
        }),
        "down" => Some(Buttons {
            down: true,
            ..Buttons::none()
        }),
        _ => None,
    };
    for line in source.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts[0] == "press" && parts.len() == 3 {
            if let (Ok(frame), Some(button)) = (parts[1].parse::<u32>(), action(parts[2])) {
                if (frame as usize) < schedule.len() {
                    schedule[frame as usize] = button;
                }
            }
        } else if parts[0] == "press_every" && parts.len() == 4 {
            let period: u32 = parts[1].parse().unwrap();
            let mut range = parts[2].split('-');
            let start: u32 = range.next().unwrap().parse().unwrap();
            let end: u32 = range.next().unwrap().parse().unwrap();
            if let Some(button) = action(parts[3]) {
                let mut frame = start;
                while frame <= end {
                    if (frame as usize) < schedule.len() {
                        schedule[frame as usize] = button;
                    }
                    frame += period;
                }
            }
        }
    }
    schedule
}

fn boot_to_active_game(sim: &mut Sim) {
    for tick in 1..=801u32 {
        tick_with(sim, case_001_held(tick));
    }
}

fn trigger_fake_ending_elevator(sim: &mut Sim) -> Vec<GameEvent> {
    let mut runtime = crate::elevator::ElevatorRuntime::new(143, 0);
    runtime.phase = ElevatorPhase::Transition;
    sim.elevators.elevator = Some(runtime);
    tick_with(sim, Buttons::none())
}

fn door_route_held(frame: u32) -> Buttons {
    let mut held = Buttons::none();
    if matches!(frame, 310 | 311 | 350 | 351) {
        held.start = true;
    }
    if (802..=1170).contains(&frame) {
        held.right = true;
    }
    if (1172..=1215).contains(&frame) {
        held.jump = true;
    }
    if (1204..=1215).contains(&frame) || (1230..=1500).contains(&frame) {
        held.right = true;
    }
    if frame == 1280 {
        held.shoot = true;
    }
    held
}

fn ready_game_core() -> Sim {
    let mut sim = require_sim();
    for tick in 1..=802u32 {
        tick_with(&mut sim, case_001_held(tick));
    }
    assert_eq!(sim.mode(), Mode::Game);
    assert!(sim.player().is_some());
    sim
}

fn music_started_on(sim: &mut Sim, held: Buttons) -> Option<MusicId> {
    let _ = tick_with(sim, held);
    sim.sound_frame().and_then(|frame| frame.music_started)
}

mod part1;
mod part2;
