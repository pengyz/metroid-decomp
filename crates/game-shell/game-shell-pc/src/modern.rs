//! 阶段 1 新内核（`--kernel modern`）的壳层适配与契约观测（WP1.2/WP1.3）。
//!
//! 语义来源：`docs/spec/modern-kernel-foundation.md` §4、§7.2；本模块只消费
//! `game-sim::Sim` 的语义状态与事件，不直接读旧 `game-core` 运行态，也不出现
//! NES 地址/寄存器。输入位形（`PadState`）→ 领域 `Buttons` 的位映射与契约
//! `BUTTON_BITS` 一致：right=bit0、left=bit1、down=bit2、up=bit3、start=bit4、
//! select=bit5、shoot=bit6、jump=bit7。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use game_present::{Rgb, Scene, Sprite, TileGrid, TileRef};

use game_domain::event::GameEvent;
use game_domain::input::{Buttons, InputFrame};
use game_domain::mode::Mode;
use game_platform::PadState;
use game_sim::sim::Sim;

use crate::contract::{header_line, json_string, local_frame, ScenarioSpec};
use crate::script::Script;

/// 壳层位形→领域意图按键（与契约 `BUTTON_BITS` 同一位序）。
pub fn buttons_from_pad(pad: PadState) -> Buttons {
    Buttons {
        right: pad.bits & PadState::RIGHT != 0,
        left: pad.bits & PadState::LEFT != 0,
        down: pad.bits & PadState::DOWN != 0,
        up: pad.bits & PadState::UP != 0,
        start: pad.bits & PadState::START != 0,
        select: pad.bits & PadState::SELECT != 0,
        shoot: pad.bits & PadState::B != 0,
        jump: pad.bits & PadState::A != 0,
    }
}

/// 顶层模式→契约 `flow.mode` 字符串。
pub fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Title => "title",
        Mode::Game => "game",
        Mode::Ending => "ending",
    }
}

/// 语义能量（十进制 0..=999）→契约 `player.health` 原始两字节小端值
/// （BCD：高位字节=百位、低位字节=十位<<4|个位；energy 300 → 0x0300 = 768）。
pub fn health_raw(energy: u16) -> u16 {
    let hundreds = (energy / 100) % 10;
    let tens = (energy / 10) % 10;
    let ones = energy % 10;
    (hundreds << 8) | (tens << 4) | ones
}

fn supported_field(field: &str) -> bool {
    matches!(
        field,
        "flow.mode" | "player.health" | "player.position_x" | "player.position_y"
    )
}

fn supported_event(event: &str) -> bool {
    matches!(event, "game_mode_changed" | "player_jumped" | "player_shot")
}

/// 现代内核契约观测器（语义投影，规范 JSONL）。
pub struct ModernObserver {
    spec: ScenarioSpec,
    out: BufWriter<File>,
    shots_dir: Option<PathBuf>,
}

impl ModernObserver {
    /// 创建观测输出并写规范 header。仅支持阶段 1 语义投影的字段与事件；
    /// 场景声明其它字段/事件时显式报错（不静默丢观测项）。
    pub fn create(
        spec: ScenarioSpec,
        mapping_version: &str,
        build: &str,
        input_sha256: &str,
        out_path: &Path,
        shots_dir: Option<&Path>,
    ) -> io::Result<Self> {
        for f in &spec.observe_fields {
            if !supported_field(f) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("--kernel modern 不支持观察字段 {f:?}"),
                ));
            }
        }
        for e in &spec.observe_events {
            if !supported_event(e) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("--kernel modern 不支持观察事件 {e:?}"),
                ));
            }
        }
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut out = BufWriter::new(File::create(out_path)?);
        let header = header_line(&spec, mapping_version, build, input_sha256);
        out.write_all(header.as_bytes())?;
        out.write_all(b"\n")?;
        if let Some(dir) = shots_dir {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            spec,
            out,
            shots_dir: shots_dir.map(Path::to_path_buf),
        })
    }

    /// 记录一帧：调度帧经 `local_frame` 映射（范围外跳过）；state 只写声明字段并按键排序，
    /// 事件按 `Sim` 产生顺序过滤声明项。
    pub fn observe(&mut self, sim: &Sim, events: &[GameEvent], sched_frame: u32) -> io::Result<()> {
        let Some(frame) = local_frame(&self.spec, sched_frame) else {
            return Ok(());
        };
        let state = state_json(&self.spec, sim);
        let events = events_json(&self.spec, events);
        writeln!(
            self.out,
            "{{\"events\":[{}],\"frame\":{},\"kind\":\"frame\",\"state\":{}}}",
            events.join(","),
            frame,
            state
        )?;
        if let Some(dir) = &self.shots_dir {
            if self.spec.checkpoints.contains(&frame) {
                use game_present::Renderer;
                let renderer = game_present_nes::present::NesRenderer::new().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        "截图渲染器初始化失败（game-data 资产未就绪）",
                    )
                })?;
                let scene = build_scene(sim);
                let shot = renderer.render(&scene);
                let path = dir.join(format!("{}-f{}.rgb", self.spec.id, frame));
                std::fs::write(&path, &shot.rgb)?;
            }
        }
        Ok(())
    }

    /// 收尾（flush）。
    pub fn finish(mut self) -> io::Result<()> {
        self.out.flush()
    }
}

fn state_json(spec: &ScenarioSpec, sim: &Sim) -> String {
    let player = sim.player();
    let mut pairs: Vec<(String, String)> = Vec::with_capacity(spec.observe_fields.len());
    for field in &spec.observe_fields {
        let value = match field.as_str() {
            "flow.mode" => json_string(mode_name(sim.mode())),
            "player.health" => {
                let raw = player.map(|p| health_raw(p.health.energy)).unwrap_or(0);
                raw.to_string()
            }
            "player.position_x" => player.map(|p| p.position.x).unwrap_or(0).to_string(),
            "player.position_y" => player.map(|p| p.position.y).unwrap_or(0).to_string(),
            _ => unreachable!("ModernObserver::create 已校验观察字段"),
        };
        pairs.push((field.clone(), value));
    }
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let body: Vec<String> = pairs
        .into_iter()
        .map(|(k, v)| format!("{}:{}", json_string(&k), v))
        .collect();
    format!("{{{}}}", body.join(","))
}

fn events_json(spec: &ScenarioSpec, events: &[GameEvent]) -> Vec<String> {
    let mut out = Vec::new();
    for ev in events {
        let (id, data) = match ev {
            GameEvent::GameModeChanged { mode } => (
                "game_mode_changed",
                format!("{{\"mode\":{}}}", json_string(mode_name(*mode))),
            ),
            GameEvent::PlayerJumped => ("player_jumped", "{\"player_status\":2}".to_string()),
            GameEvent::PlayerShot => ("player_shot", "{}".to_string()),
            GameEvent::PlayerBeamFired => ("player_beam_fired", "{}".to_string()),
            GameEvent::PlayerMissileFired => ("player_missile_fired", "{}".to_string()),
            GameEvent::PlayerBombPlaced => ("player_bomb_placed", "{}".to_string()),
            GameEvent::PlayerDamaged { health } => (
                "player_damaged",
                format!("{{\"health\":{}}}", health_raw(health.energy)),
            ),
            GameEvent::PlayerDied => ("player_died", "{}".to_string()),
        };
        if !spec.observe_events.iter().any(|e| e == id) {
            continue;
        }
        out.push(format!(
            "{{\"data\":{},\"type\":{}}}",
            data,
            json_string(id)
        ));
    }
    out
}

/// 用现有 `Script`（`--script`/`--tas-sched` 解析结果）驱动 `Sim`，逐帧回调观测器；
/// `Sim::new()` 内容/资产未就绪时返回 Err（调用方退 2）。
pub fn run_scripted_modern(
    script: &Script,
    frames: u64,
    mut observer: Option<ModernObserver>,
) -> io::Result<u64> {
    let mut sim = Sim::new().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "modern Sim 初始化失败（起始房间内容/资产包未就绪）",
        )
    })?;
    for frame in 1..=frames {
        let pad = script.pad_at(frame);
        let held = buttons_from_pad(pad);
        let events = sim.tick(&InputFrame { held });
        if let Some(obs) = observer.as_mut() {
            let sched_frame = u32::try_from(frame)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "帧号超出 u32 范围"))?;
            obs.observe(&sim, &events, sched_frame)?;
        }
    }
    if let Some(obs) = observer {
        obs.finish()?;
    }
    Ok(frames)
}

/// 语义场景：`Sim` 的静态房间格→背景网格；有玩家时加一个占位精灵。
pub fn build_scene(sim: &Sim) -> Scene {
    let layout = sim.room_layout();
    let mut cells = Vec::with_capacity(layout.cells.len());
    for cell in &layout.cells {
        cells.push(TileRef {
            tile: cell.tile.tile,
            palette: cell.tile.palette,
        });
    }
    let background = TileGrid {
        columns: layout.columns,
        rows: layout.rows,
        cells,
    };
    let (palette_background, palette_sprite, backdrop) =
        game_present_nes::present::brinstar_room_palette().unwrap_or((
            [[Rgb::default(); 4]; 4],
            [[Rgb::default(); 4]; 4],
            Rgb::default(),
        ));
    let mut sprites = Vec::new();
    if let Some(player) = sim.player() {
        sprites.push(Sprite {
            x: player.position.x,
            y: player.position.y,
            tile: 0,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: false,
        });
    }
    Scene {
        background,
        sprites,
        palette_background,
        palette_sprite,
        backdrop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::mode::Mode;
    use std::path::PathBuf;

    fn spec_for_s1_title() -> ScenarioSpec {
        ScenarioSpec {
            id: "s1-title-start".to_string(),
            file: "cases/s1-title-start.txt".to_string(),
            kind: "scenario_case".to_string(),
            start_frame: 1,
            end_frame: 400,
            frames: 400,
            pre_roll_frames: 0,
            build: "test".to_string(),
            observe_fields: vec![
                "flow.mode".to_string(),
                "player.position_x".to_string(),
                "player.position_y".to_string(),
            ],
            observe_events: vec!["game_mode_changed".to_string()],
            checkpoints: vec![362, 400],
        }
    }

    #[test]
    fn buttons_from_pad_maps_all_bits() {
        let mut p = PadState { bits: 0 };
        p.bits = PadState::RIGHT
            | PadState::LEFT
            | PadState::DOWN
            | PadState::UP
            | PadState::START
            | PadState::SELECT
            | PadState::B
            | PadState::A;
        let b = buttons_from_pad(p);
        assert!(b.right && b.left && b.down && b.up && b.start && b.select && b.shoot && b.jump);
        assert_eq!(buttons_from_pad(PadState { bits: 0 }), Buttons::none());
    }

    #[test]
    fn health_raw_encodes_bcd_contract_value() {
        assert_eq!(health_raw(0), 0);
        assert_eq!(health_raw(99), 153);
        assert_eq!(health_raw(300), 768);
        assert_eq!(health_raw(256), 598);
    }

    #[test]
    fn mode_name_maps_contract_values() {
        assert_eq!(mode_name(Mode::Title), "title");
        assert_eq!(mode_name(Mode::Game), "game");
        assert_eq!(mode_name(Mode::Ending), "ending");
    }

    #[test]
    fn modern_observer_projects_title_start_timeline() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let out: PathBuf =
            std::env::temp_dir().join(format!("modern-observer-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&out);
        let obs = ModernObserver::create(
            spec_for_s1_title(),
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "test",
            "0000000000000000000000000000000000000000000000000000000000000000",
            &out,
            None,
        )
        .unwrap();
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        let mut observer = obs;
        let mut events_at_351 = Vec::new();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame { held });
            if frame == 351 {
                events_at_351 = events.clone();
            }
            observer.observe(&sim, &events, frame).unwrap();
        }
        observer.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 401);
        assert!(lines[0].contains("\"kind\":\"header\""));
        assert!(lines[0].contains(
            "\"emitter\":{\"build\":\"test\",\"kind\":\"impl\",\"tool\":\"game-shell-pc\"}"
        ));
        assert!(lines[100].contains(
            "\"state\":{\"flow.mode\":\"title\",\"player.position_x\":0,\"player.position_y\":0}"
        ));
        assert!(lines[350].contains("\"frame\":350,"));
        assert_eq!(lines[351].contains("\"type\":\"game_mode_changed\""), true);
        assert!(lines[351].contains("\"mode\":\"game\""));
        assert!(lines[362].contains("\"player.position_x\":128,\"player.position_y\":176"));
        assert_eq!(
            events_at_351,
            vec![GameEvent::GameModeChanged { mode: Mode::Game }]
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn build_scene_uses_room_grid_and_player_sprite() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = Sim::new().expect("Sim::new 需要资产包与起始房间内容");
        let title = build_scene(&sim);
        assert_eq!(title.background.columns, 32);
        assert_eq!(title.background.rows, 30);
        assert_eq!(title.background.cells.len(), 960);
        assert!(title.sprites.is_empty());
        let mut player = None;
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame { held });
            if frame == 362 {
                player = Some(build_scene(&sim));
            }
        }
        let scene = player.expect("f362 后应有玩家");
        assert_eq!(scene.sprites.len(), 1);
        assert_eq!((scene.sprites[0].x, scene.sprites[0].y), (128, 176));
        assert_eq!(
            scene.palette_background,
            build_scene(&sim).palette_background
        );
    }

    #[test]
    fn observer_writes_checkpoint_shots_only_when_requested() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "modern-shots-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let shots = dir.join("shots");
        let out = dir.join("impl.jsonl");
        std::fs::create_dir_all(&dir).unwrap();
        let spec = spec_for_s1_title();
        let mapping = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let sha = "0".repeat(64);
        let mut obs =
            ModernObserver::create(spec.clone(), mapping, "test", &sha, &out, Some(&shots))
                .unwrap();
        let mut sim = Sim::new().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame { held });
            obs.observe(&sim, &events, frame).unwrap();
        }
        obs.finish().unwrap();
        let first = std::fs::read(shots.join("s1-title-start-f362.rgb")).unwrap();
        assert_eq!(first.len(), 256 * 240 * 3);
        assert!(shots.join("s1-title-start-f400.rgb").exists());
        assert!(!shots.join("s1-title-start-f100.rgb").exists());
        // 确定性：再跑一次同帧截图字节一致。
        let out2 = dir.join("impl2.jsonl");
        let shots2 = dir.join("shots2");
        let mut obs =
            ModernObserver::create(spec, mapping, "test", &sha, &out2, Some(&shots2)).unwrap();
        let mut sim = Sim::new().unwrap();
        for frame in 1..=400u32 {
            let held = if frame == 310 || frame == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let events = sim.tick(&InputFrame { held });
            obs.observe(&sim, &events, frame).unwrap();
        }
        obs.finish().unwrap();
        assert_eq!(
            first,
            std::fs::read(shots2.join("s1-title-start-f362.rgb")).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
