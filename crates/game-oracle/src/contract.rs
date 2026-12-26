//! 实现侧边界观测导出（阶段 0 契约，WP0.4）。
//!
//! 规格：`docs/spec/presentation-contract.md` §4.2–§4.5、§6.2。
//! 本模块只调用 `game-core` 的语义访问器与具名常量，不出现 NES 裸地址、不读
//! `observation_map.json`；地址隔离边界内聚在 `game-core` 的访问器实现里。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use game_core::enemy::state::EnemyStatus;
use game_core::samus::state::SamusStatus;
use game_core::state::Manager;

/// 标题相位：密码输入/校验失败/结局（`title/bridge.rs:200-233`、`ending` 入口）。
const TITLE_ROUTINE_PASSWORD_ENTRY: u8 = 0x19;
const TITLE_ROUTINE_PASSWORD_FAILED: u8 = 0x18;
const TITLE_ROUTINE_ENDING: u8 = 0x1D;

/// 阶段 0/1 legacy 内核支持的 11 个事件（新 4 个为历史 modern 扩展）。
const LEGACY_EVENT_ORDER: [&str; 11] = [
    "ending_reached",
    "game_mode_changed",
    "area_changed",
    "room_entered",
    "player_jumped",
    "player_shot",
    "player_died",
    "enemy_killed",
    "item_collected",
    "sfx_triggered",
    "password_submitted",
];

/// legacy 内核（`ContractObserver`）支持的观察字段（不含阶段 2 S1 扩展）。
const LEGACY_OBSERVED_FIELDS: [&str; 9] = [
    "flow.mode",
    "flow.title_routine",
    "flow.ending_kind",
    "flow.at_ending",
    "player.health",
    "player.position_x",
    "player.position_y",
    "world.area",
    "world.room",
];

// 契约 manifest/schema/JSON/规范 header 的唯一实现已迁到 `game-contract`。
pub use game_contract::manifest::{
    file_sha256, header_line, is_hex64, json_string, load_scenario, local_frame, parse_json,
    JsonValue, Provision, ScenarioSpec, DEFAULT_SCENARIOS_PATH, EVENT_ORDER, OBSERVED_FIELDS,
    PROFILE, SCHEMA_VERSION,
};
// ---- 观测快照与事件检测 ----

#[derive(Debug, Clone)]
struct Snapshot {
    mode: &'static str,
    title_routine: u8,
    ending_kind: u8,
    at_ending: bool,
    health: u16,
    x: u8,
    y: u8,
    status: u8,
    area: u8,
    room: u8,
    projectiles: [u8; 3],
    enemy_status: [u8; 6],
    enemy_type: [u8; 6],
    item_total: u16,
    /// `NumberOfUniqueItems` 原始字节计数（事件触发按原始字节增长，见 oracle_adapter）。
    item_raw: u8,
    sfx_used: [u8; 3],
}

fn snapshot(mem: &mut Manager) -> Snapshot {
    let game_mode = mem.game_mode();
    let title_routine = mem.title_routine();
    let mode = if game_mode == 0 {
        "game"
    } else if title_routine == 0x1D {
        "ending"
    } else {
        "title"
    };
    let (health, x, y, status) = {
        let s = mem.samus();
        (s.health(), s.x(), s.y(), s.status_raw())
    };
    let ending_kind = mem.ending_kind();
    let at_ending = mem.at_ending();
    let area = mem.in_area_raw() & 0x0F;
    let room = mem.room_number();
    let projectiles = [
        mem.samus_projectile_status(0).unwrap_or(0),
        mem.samus_projectile_status(1).unwrap_or(0),
        mem.samus_projectile_status(2).unwrap_or(0),
    ];
    let mut enemy_status = [0u8; 6];
    let mut enemy_type = [0u8; 6];
    for slot in 0..6u8 {
        let e = mem.enemy(slot);
        enemy_status[slot as usize] = e.status_raw();
        enemy_type[slot as usize] = e.enemy_type();
    }
    let item_raw = mem.unique_item_count();
    let item_total = (item_raw / 2) as u16;
    let sfx_used = [
        mem.sfx_channel_used(0),
        mem.sfx_channel_used(1),
        mem.sfx_channel_used(2),
    ];
    Snapshot {
        mode,
        title_routine,
        ending_kind,
        at_ending,
        health,
        x,
        y,
        status,
        area,
        room,
        projectiles,
        enemy_status,
        enemy_type,
        item_total,
        item_raw,
        sfx_used,
    }
}

fn event_json(event_type: &str, data_json: &str) -> String {
    format!(
        "{{\"data\":{},\"type\":{}}}",
        data_json,
        json_string(event_type)
    )
}

fn detect_events(spec: &ScenarioSpec, prev: Option<&Snapshot>, cur: &Snapshot) -> Vec<String> {
    let declared = |eid: &str| spec.observe_events.iter().any(|e| e == eid);
    let mut out = Vec::new();
    for eid in EVENT_ORDER {
        if !declared(eid) {
            continue;
        }
        match eid {
            "ending_reached" => {
                let holds = |s: &Snapshot| s.title_routine == TITLE_ROUTINE_ENDING && s.at_ending;
                if holds(cur) && !prev.is_some_and(holds) {
                    out.push(event_json(
                        eid,
                        &format!("{{\"ending_kind\":{}}}", cur.ending_kind),
                    ));
                }
            }
            "game_mode_changed" => {
                if let Some(p) = prev {
                    if p.mode != cur.mode {
                        out.push(event_json(
                            eid,
                            &format!("{{\"mode\":{}}}", json_string(cur.mode)),
                        ));
                    }
                }
            }
            "area_changed" => {
                if let Some(p) = prev {
                    if p.area != cur.area {
                        out.push(event_json(eid, &format!("{{\"area\":{}}}", cur.area)));
                    }
                }
            }
            "room_entered" => {
                if let Some(p) = prev {
                    if p.room != cur.room && cur.mode == "game" {
                        out.push(event_json(
                            eid,
                            &format!("{{\"area\":{},\"room\":{}}}", cur.area, cur.room),
                        ));
                    }
                }
            }
            "player_jumped" => {
                if let Some(p) = prev {
                    let before = p.status;
                    let after = cur.status;
                    let in_jump = |s: u8| {
                        matches!(
                            SamusStatus::from_u8(s),
                            Some(SamusStatus::Jump | SamusStatus::JumpUp)
                        )
                    };
                    if !in_jump(before) && in_jump(after) {
                        out.push(event_json(eid, &format!("{{\"player_status\":{after}}}")));
                    }
                }
            }
            "player_shot" => {
                if let Some(p) = prev {
                    if (0..3).any(|slot| p.projectiles[slot] == 0 && cur.projectiles[slot] != 0) {
                        out.push(event_json(eid, "{}"));
                    }
                }
            }
            "player_died" => {
                if let Some(p) = prev {
                    let before = p.status;
                    let after = cur.status;
                    let is_dead = |s: u8| {
                        matches!(
                            SamusStatus::from_u8(s),
                            Some(SamusStatus::Dead | SamusStatus::Dead2)
                        )
                    };
                    if !is_dead(before) && is_dead(after) {
                        out.push(event_json(eid, "{}"));
                    }
                }
            }
            "enemy_killed" => {
                if let Some(p) = prev {
                    let explode = EnemyStatus::Explode;
                    for slot in 0..6 {
                        if EnemyStatus::from_byte(p.enemy_status[slot]) != explode
                            && EnemyStatus::from_byte(cur.enemy_status[slot]) == explode
                        {
                            out.push(event_json(
                                eid,
                                &format!("{{\"enemy_type\":{}}}", cur.enemy_type[slot]),
                            ));
                        }
                    }
                }
            }
            "item_collected" => {
                if let Some(p) = prev {
                    if cur.item_raw > p.item_raw {
                        out.push(event_json(
                            eid,
                            &format!("{{\"total\":{}}}", cur.item_total),
                        ));
                    }
                }
            }
            "sfx_triggered" => {
                if let Some(p) = prev {
                    for channel in 0..3 {
                        if p.sfx_used[channel] == 0 && cur.sfx_used[channel] != 0 {
                            out.push(event_json(eid, &format!("{{\"channel\":{}}}", channel + 1)));
                        }
                    }
                }
            }
            "password_submitted" => {
                if let Some(p) = prev {
                    let before = p.title_routine;
                    let after = cur.title_routine;
                    if before == TITLE_ROUTINE_PASSWORD_ENTRY && after != before {
                        if after == TITLE_ROUTINE_PASSWORD_FAILED {
                            out.push(event_json(eid, "{\"accepted\":false}"));
                        } else if cur.mode == "game" {
                            out.push(event_json(eid, "{\"accepted\":true}"));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn state_json(spec: &ScenarioSpec, cur: &Snapshot) -> String {
    let mut pairs: Vec<(String, String)> = Vec::with_capacity(spec.observe_fields.len());
    for fid in &spec.observe_fields {
        let value = match fid.as_str() {
            "flow.mode" => json_string(cur.mode),
            "flow.title_routine" => cur.title_routine.to_string(),
            "flow.ending_kind" => cur.ending_kind.to_string(),
            "flow.at_ending" => {
                if cur.at_ending {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            "player.health" => cur.health.to_string(),
            "player.position_x" => cur.x.to_string(),
            "player.position_y" => cur.y.to_string(),
            "player.status" => cur.status.to_string(),
            "world.area" => cur.area.to_string(),
            "world.room" => cur.room.to_string(),
            _ => unreachable!("load_scenario 已校验观察字段"),
        };
        pairs.push((fid.clone(), value));
    }
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let body: Vec<String> = pairs
        .into_iter()
        .map(|(key, value)| format!("{}:{}", json_string(&key), value))
        .collect();
    format!("{{{}}}", body.join(","))
}

/// 实现侧边界观测器：写规范 JSONL（header 行 + 每帧一行）。
pub struct ContractObserver {
    scenario: ScenarioSpec,
    out: BufWriter<File>,
    prev: Option<Snapshot>,
}

impl ContractObserver {
    /// 新建观测流并在 `out_path` 写入规范 header（文件覆盖）。
    pub fn create(
        scenario: ScenarioSpec,
        mapping_version: String,
        build: String,
        input_sha256: String,
        out_path: &Path,
    ) -> io::Result<Self> {
        for f in &scenario.observe_fields {
            if !LEGACY_OBSERVED_FIELDS.contains(&f.as_str()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("legacy 内核不支持观察字段 {f:?}（阶段 2 S1 扩展需 --kernel modern）"),
                ));
            }
        }
        for e in &scenario.observe_events {
            if !LEGACY_EVENT_ORDER.contains(&e.as_str()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("legacy 内核不支持观察事件 {e:?}（阶段 2 S1 扩展需 --kernel modern）"),
                ));
            }
        }
        if !scenario.provisions.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "legacy 内核不支持 provisions（需 --kernel modern）",
            ));
        }
        if let Some(parent) = out_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let file = File::create(out_path)?;
        let mut out = BufWriter::new(file);
        let build = if build.is_empty() {
            "unknown".to_string()
        } else {
            build
        };
        let header = header_line(&scenario, &mapping_version, &build, &input_sha256);
        out.write_all(header.as_bytes())?;
        out.write_all(b"\n")?;
        Ok(Self {
            scenario,
            out,
            prev: None,
        })
    }

    /// 观测调度帧 `sched_frame` 的帧末状态；不在本地帧范围内时跳过（不输出、不更新 prev）。
    pub fn observe(&mut self, mem: &mut Manager, sched_frame: u32) -> io::Result<()> {
        let Some(local) = local_frame(&self.scenario, sched_frame) else {
            return Ok(());
        };
        let cur = snapshot(mem);
        let events = detect_events(&self.scenario, self.prev.as_ref(), &cur);
        let state = state_json(&self.scenario, &cur);
        writeln!(
            self.out,
            "{{\"events\":[{}],\"frame\":{},\"kind\":\"frame\",\"state\":{}}}",
            events.join(","),
            local,
            state
        )?;
        self.prev = Some(cur);
        Ok(())
    }

    /// 刷出缓冲并关闭。
    pub fn finish(mut self) -> io::Result<()> {
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn spec_movie() -> ScenarioSpec {
        ScenarioSpec {
            id: "m".into(),
            file: "a".into(),
            kind: "movie_slice".into(),
            start_frame: 2,
            end_frame: 3,
            frames: 2,
            pre_roll_frames: 0,
            build: "b".into(),
            observe_fields: vec!["flow.mode".into()],
            observe_events: vec![],
            checkpoints: vec![],
            shot_range: None,
            provisions: vec![],
        }
    }

    fn spec_case() -> ScenarioSpec {
        ScenarioSpec {
            id: "c".into(),
            file: "f".into(),
            kind: "scenario_case".into(),
            start_frame: 1,
            end_frame: 4,
            frames: 4,
            pre_roll_frames: 0,
            build: "b".into(),
            observe_fields: vec![
                "flow.mode".into(),
                "world.area".into(),
                "player.health".into(),
            ],
            observe_events: EVENT_ORDER.iter().map(|s| s.to_string()).collect(),
            checkpoints: vec![2, 4],
            shot_range: None,
            provisions: vec![],
        }
    }

    #[test]
    fn parse_json_reads_manifest_subset() {
        let v = parse_json(
            r#"{"scenarios":[{"id":"x","input":{"kind":"scenario_case","file":"a","start_frame":1,"end_frame":3}}]}"#,
        )
        .unwrap();
        assert_eq!(v.get("scenarios").unwrap().as_array().unwrap().len(), 1);
        assert_eq!(
            v.get("scenarios").unwrap().as_array().unwrap()[0]
                .get("id")
                .unwrap()
                .as_str(),
            Some("x")
        );
        assert!(parse_json("{\"a\":1.5}").is_err());
        assert!(parse_json("{\"a\":}").is_err());
        assert_eq!(parse_json("\"a\\nb\"").unwrap().as_str(), Some("a\nb"));
    }

    #[test]
    fn event_order_matches_contract() {
        assert_eq!(
            EVENT_ORDER,
            [
                "ending_reached",
                "game_mode_changed",
                "area_changed",
                "room_entered",
                "player_jumped",
                "player_shot",
                "player_beam_fired",
                "player_missile_fired",
                "player_bomb_placed",
                "player_damaged",
                "player_died",
                "enemy_killed",
                "item_collected",
                "sfx_triggered",
                "password_submitted",
            ]
        );
    }

    #[test]
    fn header_and_frame_lines_are_canonical_and_local_frame() {
        let spec = spec_movie();
        assert_eq!(local_frame(&spec, 1), None);
        assert_eq!(local_frame(&spec, 2), Some(1));
        assert_eq!(local_frame(&spec, 3), Some(2));
        assert_eq!(local_frame(&spec, 4), None);
        let case = spec_case();
        assert_eq!(local_frame(&case, 0), None);
        assert_eq!(local_frame(&case, 1), Some(1));
        assert_eq!(local_frame(&case, 4), Some(4));
        assert_eq!(local_frame(&case, 5), None);
        let header = header_line(&spec, "ab".repeat(32).as_str(), "bld", &"cd".repeat(32));
        assert!(header.starts_with(
            "{\"alignment\":{\"pre_roll_frames\":0},\"emitter\":{\"build\":\"bld\",\"kind\":\"impl\",\"tool\":\"game-shell-pc\"},\"frames\":2,\"input\":{\"end_frame\":3,\"file\":\"a\",\"sha256\":"
        ), "{header}");
        assert!(header.ends_with(
            "\"mapping_version\":\"abababababababababababababababababababababababababababababababab\",\"profile\":\"fidelity\",\"scenario\":\"m\",\"schema_version\":\"presentation-contract-v1\"}"
        ));
        let mv = "ab".repeat(32);
        let sha = "cd".repeat(32);
        let header = header_line(&spec, &mv, "bld", &sha);
        assert!(header.contains(&format!("\"sha256\":\"{sha}\"")));
        let mut mem = Manager::default();
        mem.set_game_mode(1); // 默认零 RAM 是 game_mode==0；置非 0 才是标题态
        let state = state_json(&spec, &snapshot(&mut mem));
        assert_eq!(state, "{\"flow.mode\":\"title\"}");
    }

    #[test]
    fn observer_writes_header_and_local_frames() {
        let spec = spec_movie();
        let out = std::env::temp_dir().join(format!(
            "contract_observer_test_{}.jsonl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&out);
        let mut mem = Manager::default();
        let mv = "0".repeat(64);
        let sha = "1".repeat(64);
        let mut obs =
            ContractObserver::create(spec.clone(), mv.clone(), "bld".into(), sha.clone(), &out)
                .unwrap();
        obs.observe(&mut mem, 1).unwrap(); // 前缀：跳过
        obs.observe(&mut mem, 2).unwrap();
        obs.observe(&mut mem, 3).unwrap();
        obs.observe(&mut mem, 4).unwrap(); // 越界：跳过
        obs.finish().unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        let header = parse_json(lines[0]).unwrap();
        assert_eq!(header.get("kind").and_then(|v| v.as_str()), Some("header"));
        assert_eq!(header.get("frames").and_then(|v| v.as_i64()), Some(2));
        let f1 = parse_json(lines[1]).unwrap();
        assert_eq!(f1.get("frame").and_then(|v| v.as_i64()), Some(1));
        assert_eq!(f1.get("kind").and_then(|v| v.as_str()), Some("frame"));
        let f2 = parse_json(lines[2]).unwrap();
        assert_eq!(f2.get("frame").and_then(|v| v.as_i64()), Some(2));
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn load_scenario_parses_manifest_and_rejects_unknown_field() {
        let dir = std::env::temp_dir();
        let path: PathBuf = dir.join(format!(
            "contract_scenarios_test_{}.json",
            std::process::id()
        ));
        let body = r#"{"scenarios":[
            {"id":"ok","input":{"kind":"movie_slice","file":"f","start_frame":2,"end_frame":4},
             "observe_fields":["flow.mode"],"observe_events":["room_entered"],"checkpoints":[2,4]},
            {"id":"bad","input":{"kind":"movie_slice","file":"f","start_frame":1,"end_frame":1},
             "observe_fields":["flow.unknown"],"observe_events":[]},
            {"id":"badckpt","input":{"kind":"movie_slice","file":"f","start_frame":1,"end_frame":1},
             "observe_fields":["flow.mode"],"observe_events":[],"checkpoints":[true]}
        ]}"#;
        std::fs::write(&path, body).unwrap();
        let spec = load_scenario(&path, "ok").unwrap();
        assert_eq!(spec.frames, 3);
        assert_eq!(spec.pre_roll_frames, 0);
        assert_eq!(spec.build, "unknown");
        assert_eq!(spec.start_frame, 2);
        assert_eq!(spec.checkpoints, vec![2, 4]);
        assert!(load_scenario(&path, "bad").is_err());
        assert!(load_scenario(&path, "badckpt").is_err());
        assert!(load_scenario(&path, "missing").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_scenario_parses_and_validates_provisions() {
        let path: PathBuf = std::env::temp_dir().join(format!(
            "contract_scenarios_prov_{}.json",
            std::process::id()
        ));
        let body = r#"{"scenarios":[
            {"id":"ok","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":10},
             "observe_fields":["player.gear","player.projectile_0","player.action"],
             "observe_events":["player_beam_fired","player_damaged"],
             "provisions":[
               {"frame":3,"name":"gear","value":255},
               {"frame":3,"name":"health","value":300},
               {"frame":10,"name":"missile_mode","value":1},
               {"frame":10,"name":"max_missiles","value":255},
               {"frame":10,"name":"missiles","value":0}
             ]},
            {"id":"movieprov","input":{"kind":"movie_slice","file":"f","start_frame":1,"end_frame":2},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"gear","value":1}]},
            {"id":"f0","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":0,"name":"gear","value":1}]},
            {"id":"fend","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":5,"name":"gear","value":1}]},
            {"id":"boolv","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"gear","value":true}]},
            {"id":"range","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"health","value":1000}]},
            {"id":"unknown","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"lives","value":1}]},
            {"id":"unknownkey","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"gear","value":1,"extra":1}]},
            {"id":"gearout","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"gear","value":256}]},
            {"id":"missilesout","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"missiles","value":256}]},
            {"id":"maxout","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"max_missiles","value":256}]},
            {"id":"modeout","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[{"frame":1,"name":"missile_mode","value":2}]},
            {"id":"notobj","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[1]},
            {"id":"dup","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":[
               {"frame":1,"name":"gear","value":1},{"frame":1,"name":"gear","value":2}]},
            {"id":"notarr","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":4},
             "observe_fields":["player.gear"],"observe_events":[],
             "provisions":{"frame":1}}
        ]}"#;
        std::fs::write(&path, body).unwrap();
        let spec = load_scenario(&path, "ok").unwrap();
        assert_eq!(spec.provisions.len(), 5);
        assert_eq!(
            spec.provisions[0],
            Provision {
                frame: 3,
                name: "gear".into(),
                value: 255
            }
        );
        assert_eq!(spec.provisions[4].name, "missiles");
        for id in [
            "movieprov",
            "f0",
            "fend",
            "boolv",
            "range",
            "unknown",
            "unknownkey",
            "gearout",
            "missilesout",
            "maxout",
            "modeout",
            "notobj",
            "dup",
            "notarr",
        ] {
            let err = load_scenario(&path, id).unwrap_err();
            assert!(err.contains("provisions"), "{id}: {err}");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_scenario_rejects_overlapping_placement_groups() {
        let path: PathBuf = std::env::temp_dir().join(format!(
            "contract_scenarios_place_{}.json",
            std::process::id()
        ));
        let body = r#"{"scenarios":[
            {"id":"spaced","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":200},
             "observe_fields":["world.room"],"observe_events":[],
             "provisions":[
               {"frame":1,"name":"room","value":21},
               {"frame":1,"name":"map_x","value":16},
               {"frame":1,"name":"map_y","value":11},
               {"frame":142,"name":"room","value":20},
               {"frame":142,"name":"map_x","value":15},
               {"frame":142,"name":"map_y","value":11}]},
            {"id":"overlap","input":{"kind":"scenario_case","file":"f","start_frame":1,"end_frame":200},
             "observe_fields":["world.room"],"observe_events":[],
             "provisions":[
               {"frame":1,"name":"room","value":21},
               {"frame":1,"name":"map_x","value":16},
               {"frame":1,"name":"map_y","value":11},
               {"frame":141,"name":"room","value":20},
               {"frame":141,"name":"map_x","value":15},
               {"frame":141,"name":"map_y","value":11}]}
        ]}"#;
        std::fs::write(&path, body).unwrap();
        assert!(load_scenario(&path, "spaced").is_ok());
        let err = load_scenario(&path, "overlap").unwrap_err();
        assert!(err.contains("间隔"), "{err}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn legacy_observer_rejects_s2_fields_events_and_provisions() {
        let out = std::env::temp_dir().join(format!(
            "contract_legacy_reject_{}.jsonl",
            std::process::id()
        ));
        // 字段用例：必须清空新事件，否则会先被事件校验拦截。
        let mut spec = spec_case();
        spec.observe_fields = vec!["player.gear".into()];
        spec.observe_events = vec![];
        let e = ContractObserver::create(spec, "0".repeat(64), "b".into(), "1".repeat(64), &out)
            .err()
            .unwrap();
        assert!(e.to_string().contains("观察字段"), "{e}");
        assert!(e.to_string().contains("--kernel modern"), "{e}");
        let mut spec = spec_case();
        spec.observe_fields = vec!["world.scroll_x".into()];
        spec.observe_events = vec![];
        let e = ContractObserver::create(spec, "0".repeat(64), "b".into(), "1".repeat(64), &out)
            .err()
            .unwrap();
        assert!(e.to_string().contains("观察字段"), "{e}");
        assert!(e.to_string().contains("--kernel modern"), "{e}");
        // 事件用例：只声明一个阶段 2 新事件。
        let mut spec = spec_case();
        spec.observe_fields = vec!["flow.mode".into()];
        spec.observe_events = vec!["player_beam_fired".into()];
        let e = ContractObserver::create(spec, "0".repeat(64), "b".into(), "1".repeat(64), &out)
            .err()
            .unwrap();
        assert!(e.to_string().contains("观察事件"), "{e}");
        assert!(e.to_string().contains("--kernel modern"), "{e}");
        // provisions 用例：字段/事件均为 legacy 支持项。
        let mut spec = spec_case();
        spec.observe_fields = vec!["flow.mode".into()];
        spec.observe_events = vec![];
        spec.provisions = vec![Provision {
            frame: 2,
            name: "gear".into(),
            value: 3,
        }];
        let e = ContractObserver::create(spec, "0".repeat(64), "b".into(), "1".repeat(64), &out)
            .err()
            .unwrap();
        assert!(e.to_string().contains("provisions"), "{e}");
        assert!(e.to_string().contains("--kernel modern"), "{e}");
        let _ = std::fs::remove_file(&out);
    }

    fn base_snapshot() -> Snapshot {
        Snapshot {
            mode: "game",
            title_routine: 0x01,
            ending_kind: 0,
            at_ending: false,
            health: 0,
            x: 0,
            y: 0,
            status: SamusStatus::Stand.to_byte(),
            area: 0,
            room: 0,
            projectiles: [0; 3],
            enemy_status: [0; 6],
            enemy_type: [0; 6],
            item_total: 0,
            item_raw: 0,
            sfx_used: [0; 3],
        }
    }

    fn event_types(events: &[String]) -> Vec<String> {
        events
            .iter()
            .map(|e| {
                parse_json(e)
                    .unwrap()
                    .get("type")
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn room_entered_requires_game_mode_and_prev() {
        let spec = spec_case();
        let mut prev = base_snapshot();
        let mut cur = base_snapshot();
        cur.room = 9;
        // 同样 room 变化：标题模式下不产生 room_entered
        prev.mode = "title";
        cur.mode = "title";
        assert!(event_types(&detect_events(&spec, Some(&prev), &cur)).is_empty());
        prev.mode = "game";
        cur.mode = "game";
        assert_eq!(
            event_types(&detect_events(&spec, Some(&prev), &cur)),
            vec!["room_entered"]
        );
        // 首帧（无 prev）不触发 room_entered
        assert!(event_types(&detect_events(&spec, None, &cur)).is_empty());
    }

    #[test]
    fn enemy_killed_covers_last_slot_and_reports_type() {
        let spec = spec_case();
        let prev = base_snapshot();
        let mut cur = base_snapshot();
        cur.enemy_status[5] = EnemyStatus::Explode.to_byte();
        cur.enemy_type[5] = 0x42;
        let events = detect_events(&spec, Some(&prev), &cur);
        assert_eq!(event_types(&events), vec!["enemy_killed"]);
        let data = parse_json(&events[0]).unwrap().get("data").unwrap().clone();
        assert_eq!(data.get("enemy_type").and_then(|v| v.as_i64()), Some(0x42));
    }

    #[test]
    fn ending_reached_fires_on_first_frame_and_jump_uses_status_enum() {
        let spec = spec_case();
        let mut cur = base_snapshot();
        cur.title_routine = TITLE_ROUTINE_ENDING;
        cur.at_ending = true;
        assert!(event_types(&detect_events(&spec, None, &cur)).contains(&"ending_reached".into()));
        let prev = base_snapshot();
        let mut cur = base_snapshot();
        cur.status = SamusStatus::JumpUp.to_byte();
        assert_eq!(
            event_types(&detect_events(&spec, Some(&prev), &cur)),
            vec!["player_jumped"]
        );
        let mut cur = base_snapshot();
        cur.status = SamusStatus::Dead.to_byte();
        assert!(
            event_types(&detect_events(&spec, Some(&prev), &cur)).contains(&"player_died".into())
        );
    }

    #[test]
    fn observed_fields_match_observation_map_and_modern_supported() {
        let map = parse_json(include_str!(
            "../../../data/contract/observation_map.json"
        ))
        .unwrap();
        let fields = map.get("fields").and_then(|v| v.as_array()).unwrap();
        assert_eq!(fields.len(), OBSERVED_FIELDS.len());
        for field in fields {
            let id = field.get("id").and_then(|v| v.as_str()).unwrap();
            assert!(
                OBSERVED_FIELDS.contains(&id),
                "manifest field {id} missing from OBSERVED_FIELDS"
            );
            assert!(
                game_contract::observer::supported_field(id),
                "manifest field {id} unsupported by modern kernel"
            );
        }
    }

    #[test]
    fn item_collected_uses_raw_byte_increase() {
        let spec = spec_case();
        let mut prev = base_snapshot();
        let mut cur = base_snapshot();
        prev.item_raw = 2;
        prev.item_total = 1;
        cur.item_raw = 3;
        cur.item_total = 1;
        assert_eq!(
            event_types(&detect_events(&spec, Some(&prev), &cur)),
            vec!["item_collected"]
        );
    }
}
