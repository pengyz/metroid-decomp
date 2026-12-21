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

/// 默认场景清单（相对当前工作目录 = 仓库根）。
pub const DEFAULT_SCENARIOS_PATH: &str = "data/contract/scenarios.json";
/// 契约 schema 版本（与 `tools/contract/schema.py` 一致）。
pub const SCHEMA_VERSION: &str = "presentation-contract-v1";
/// 观测 profile（保真期固定）。
pub const PROFILE: &str = "fidelity";
/// 事件产生顺序固定：与 `tools/contract/oracle_adapter.py::_EVENT_ORDER` 逐项相同。
pub(crate) const EVENT_ORDER: [&str; 15] = [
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
];

/// 阶段 0/1 legacy 内核支持的 11 个事件（新 4 个为 `--kernel modern` 扩展）。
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

/// 本实现支持的观察字段（阶段 0/1 9 个 + 阶段 2 S1 10 个 + 阶段 2 S2 7 个 + S5 5 个）。
const OBSERVED_FIELDS: [&str; 40] = [
    "flow.mode",
    "flow.title_routine",
    "flow.ending_kind",
    "flow.at_ending",
    "player.health",
    "player.position_x",
    "player.position_y",
    "player.action",
    "player.facing",
    "player.gear",
    "player.energy_tanks",
    "player.missiles",
    "player.max_missiles",
    "player.missile_mode",
    "player.invulnerable",
    "player.projectile_0",
    "player.projectile_1",
    "player.projectile_2",
    "world.area",
    "world.room",
    "world.scroll_x",
    "world.scroll_y",
    "world.scroll_direction",
    "world.map_x",
    "world.map_y",
    "world.door_entry_status",
    "world.door_scroll_status",
    "world.kraid_status",
    "world.ridley_status",
    "world.bridge_spawned",
    "world.mother_brain_status",
    "world.end_timer",
    "enemy.slots",
    "enemy.projectile_slots",
    "enemy.explosions",
    "enemy.skree_projectiles",
    "enemy.mellows",
    "enemy.pipe_bug_holes",
    "item.history",
    "item.power_up_slots",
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

// ---- 最小 JSON 解析器（仅场景清单需要的子集；不支持浮点） ----

/// 最小 JSON 值。
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }
    pub fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }
    fn err<T>(&self, msg: &str) -> Result<T, String> {
        Err(format!("JSON 解析错误（字节偏移 {}）：{msg}", self.pos))
    }
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.pos += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        match self.peek() {
            None => self.err("意外的输入结束"),
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::Str),
            Some(b't') => self.parse_literal("true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some(b'n') => self.parse_literal("null", JsonValue::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_number(),
            Some(c) => self.err(&format!("非法字符 {:?}", c as char)),
        }
    }
    fn parse_literal(&mut self, lit: &str, value: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(value)
        } else {
            self.err(&format!("期望 {lit}"))
        }
    }
    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if matches!(self.peek(), Some(b'.') | Some(b'e') | Some(b'E')) {
            return self.err("不支持浮点数（只接受 i64 整数）");
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "数字不是合法 UTF-8".to_string())?;
        text.parse::<i64>()
            .map(JsonValue::Num)
            .map_err(|_| format!("非法整数: {text:?}（字节偏移 {start}）"))
    }
    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return self.err("期望字符串");
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return self.err("字符串未闭合");
            };
            self.pos += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(e) = self.peek() else {
                        return self.err("转义序列未完成");
                    };
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.parse_unicode_escape()?),
                        other => return self.err(&format!("未知转义 \\{}", other as char)),
                    }
                }
                c if c < 0x20 => return self.err("字符串含未转义控制字符"),
                c => {
                    // UTF-8 多字节序列原样拼接。
                    let start = self.pos - 1;
                    let width = if c < 0x80 {
                        1
                    } else if c >> 5 == 0b110 {
                        2
                    } else if c >> 4 == 0b1110 {
                        3
                    } else if c >> 3 == 0b11110 {
                        4
                    } else {
                        return self.err("非法 UTF-8 字节");
                    };
                    if start + width > self.bytes.len() {
                        return self.err("UTF-8 序列被截断");
                    }
                    let s = std::str::from_utf8(&self.bytes[start..start + width])
                        .map_err(|_| "非法 UTF-8".to_string())?;
                    out.push_str(s);
                    self.pos = start + width;
                }
            }
        }
    }
    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let hex = |p: &mut Parser<'a>| -> Result<u32, String> {
            if p.pos + 4 > p.bytes.len() {
                return Err("\\u 转义未完成".to_string());
            }
            let s = std::str::from_utf8(&p.bytes[p.pos..p.pos + 4])
                .map_err(|_| "\\u 转义非法".to_string())?;
            let v = u32::from_str_radix(s, 16).map_err(|_| format!("\\u 转义非法: {s}"))?;
            p.pos += 4;
            Ok(v)
        };
        let hi = hex(self)?;
        let value = if (0xD800..=0xDBFF).contains(&hi) {
            if self.pos + 6 > self.bytes.len() || &self.bytes[self.pos..self.pos + 2] != b"\\u" {
                return self.err("高位代理项缺低位代理项");
            }
            self.pos += 2;
            let lo = hex(self)?;
            if !(0xDC00..=0xDFFF).contains(&lo) {
                return self.err("低位代理项非法");
            }
            0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
        } else {
            hi
        };
        char::from_u32(value).ok_or_else(|| format!("非法码点 U+{value:04X}"))
    }
    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return self.err("数组元素后应为 , 或 ]"),
            }
        }
    }
    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return self.err("对象键后应为 :");
            }
            self.pos += 1;
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return self.err("对象成员后应为 , 或 }"),
            }
        }
    }
}

/// 解析最小 JSON 子集（对象/数组/字符串/整数/bool/null；浮点报错）。
pub fn parse_json(text: &str) -> Result<JsonValue, String> {
    let mut p = Parser::new(text);
    let v = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!(
            "JSON 解析错误：末尾有多余内容（字节偏移 {}）",
            p.pos
        ));
    }
    Ok(v)
}

// ---- 场景规格与观测 ----

/// 场景 `provisions` 条目：在本地帧 `frame` 的 `tick` 之前写入语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provision {
    pub frame: u32,
    pub name: String,
    pub value: i64,
}

/// Rust 侧读取的场景规格（`scenario_case` 帧范围须由规范化的场景清单显式给出）。
#[derive(Debug, Clone)]
pub struct ScenarioSpec {
    pub id: String,
    pub file: String,
    pub kind: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub frames: u32,
    pub pre_roll_frames: u32,
    pub build: String,
    pub observe_fields: Vec<String>,
    pub observe_events: Vec<String>,
    /// 检查点帧（场景帧号，1-based）；契约截图诊断用。
    pub checkpoints: Vec<u32>,
    /// 场景 `provisions`（本地帧 tick 前写入的语义状态；仅 `--kernel modern` 消费）。
    pub provisions: Vec<Provision>,
}

fn required_str<'a>(obj: &'a JsonValue, key: &str, ctx: &str) -> Result<&'a str, String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{ctx} 缺字符串字段 {key}"))
}

fn required_u32(obj: &JsonValue, key: &str, ctx: &str) -> Result<u32, String> {
    let value = obj
        .get(key)
        .ok_or_else(|| format!("{ctx} 缺整数字段 {key}"))?;
    match value {
        JsonValue::Num(n) if *n >= 0 && *n <= u32::MAX as i64 => Ok(*n as u32),
        _ => Err(format!("{ctx} 字段 {key} 必须是非负整数")),
    }
}

fn string_list(obj: &JsonValue, key: &str, ctx: &str) -> Result<Vec<String>, String> {
    let arr = obj
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{ctx} 缺字符串数组 {key}"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (i, item) in arr.iter().enumerate() {
        let s = item
            .as_str()
            .ok_or_else(|| format!("{ctx} 的 {key}[{i}] 必须是字符串"))?;
        out.push(s.to_string());
    }
    Ok(out)
}

fn parse_provisions(
    sc: &JsonValue,
    ctx: &str,
    end_frame: u32,
    kind: &str,
) -> Result<Vec<Provision>, String> {
    let Some(arr) = sc.get("provisions") else {
        return Ok(Vec::new());
    };
    let Some(items) = arr.as_array() else {
        return Err(format!("{ctx} 的 provisions 必须是数组"));
    };
    if kind == "movie_slice" && !items.is_empty() {
        return Err(format!("{ctx} 是 movie_slice，provisions 必须为空或省略"));
    }
    let mut out = Vec::with_capacity(items.len());
    let mut seen: Vec<(u32, String)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let Some(fields) = item.as_object() else {
            return Err(format!("{ctx} 的 provisions[{i}] 必须是对象"));
        };
        for (key, _) in fields {
            if !matches!(key.as_str(), "frame" | "name" | "value") {
                return Err(format!(
                    "{ctx} 的 provisions[{i}] 含未知字段 {key:?}（只允许 frame/name/value）"
                ));
            }
        }
        let frame_value = item
            .get("frame")
            .ok_or_else(|| format!("{ctx} 的 provisions[{i}] 缺整数字段 frame"))?;
        let frame = match frame_value {
            JsonValue::Num(n) if *n >= 1 && *n <= end_frame as i64 => *n as u32,
            _ => {
                return Err(format!(
                    "{ctx} 的 provisions[{i}].frame 必须是 1..={end_frame} 的整数"
                ))
            }
        };
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{ctx} 的 provisions[{i}].name 必须是字符串"))?
            .to_string();
        let value = match item.get("value") {
            Some(JsonValue::Num(n)) => *n,
            _ => return Err(format!("{ctx} 的 provisions[{i}].value 必须是整数")),
        };
        let ok = match name.as_str() {
            "gear" | "missiles" | "max_missiles" => (0..=255).contains(&value),
            "health" => (0..=999).contains(&value),
            "missile_mode" => (0..=1).contains(&value),
            _ => {
                return Err(format!(
                    "{ctx} 的 provisions[{i}].name 未知: {name:?}（允许 gear/missiles/max_missiles/health/missile_mode）"
                ))
            }
        };
        if !ok {
            return Err(format!(
                "{ctx} 的 provisions[{i}].value={value} 超出 {name} 的合法范围"
            ));
        }
        if seen.iter().any(|(f, n)| *f == frame && *n == name) {
            return Err(format!(
                "{ctx} 的 provisions 重复条目（frame={frame}, name={name}）"
            ));
        }
        seen.push((frame, name.clone()));
        out.push(Provision { frame, name, value });
    }
    Ok(out)
}

/// 从场景清单加载指定 id 的场景；Rust 侧不解析 DSL（scenario_case 的显式帧范围
/// 由 `capture-impl` 规范化后的清单给出），缺省/非法字段报错。
pub fn load_scenario(scenarios_path: &Path, id: &str) -> Result<ScenarioSpec, String> {
    let text = std::fs::read_to_string(scenarios_path)
        .map_err(|e| format!("读不到场景清单 {}：{e}", scenarios_path.display()))?;
    let root = parse_json(&text)?;
    let scenarios = root
        .get("scenarios")
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{} 缺 scenarios 数组", scenarios_path.display()))?;
    let sc = scenarios
        .iter()
        .find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id))
        .ok_or_else(|| format!("场景清单中没有 id={id}"))?;
    let ctx = format!("场景 {id}");
    let inp = sc.get("input").ok_or_else(|| format!("{ctx} 缺 input"))?;
    let kind = required_str(inp, "kind", &ctx)?;
    if kind != "scenario_case" && kind != "movie_slice" {
        return Err(format!("{ctx} 的 input.kind 非法: {kind}"));
    }
    let file = required_str(inp, "file", &ctx)?;
    if file.is_empty() {
        return Err(format!("{ctx} 的 input.file 不能为空"));
    }
    let start_frame = required_u32(inp, "start_frame", &ctx)?;
    let end_frame = required_u32(inp, "end_frame", &ctx)?;
    if start_frame < 1 || end_frame < start_frame {
        return Err(format!("{ctx} 的帧范围非法: {start_frame}..{end_frame}"));
    }
    let frames = end_frame - start_frame + 1;
    let observe_fields = string_list(sc, "observe_fields", &ctx)?;
    for f in &observe_fields {
        if !OBSERVED_FIELDS.contains(&f.as_str()) {
            return Err(format!("{ctx} 声明了本实现不支持的观察字段: {f}"));
        }
    }
    let observe_events = string_list(sc, "observe_events", &ctx)?;
    for e in &observe_events {
        if !EVENT_ORDER.contains(&e.as_str()) {
            return Err(format!("{ctx} 声明了本实现不支持的事件: {e}"));
        }
    }
    let pre_roll_frames = match sc.get("oracle_alignment") {
        None => 0,
        Some(align) => match align.get("pre_roll_frames") {
            None => 0,
            Some(v) => match v {
                JsonValue::Num(n) if *n >= 0 && *n <= u32::MAX as i64 => *n as u32,
                _ => {
                    return Err(format!(
                        "{ctx} 的 oracle_alignment.pre_roll_frames 必须是非负整数"
                    ))
                }
            },
        },
    };
    if kind == "movie_slice" && pre_roll_frames != 0 {
        return Err(format!(
            "{ctx} 是 movie_slice，oracle_alignment.pre_roll_frames 必须为 0"
        ));
    }
    let checkpoints = match sc.get("checkpoints") {
        None => Vec::new(),
        Some(arr) => {
            let Some(items) = arr.as_array() else {
                return Err(format!("{ctx} 的 checkpoints 必须是数组"));
            };
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                match item {
                    JsonValue::Num(n) if *n >= 0 && *n <= u32::MAX as i64 => out.push(*n as u32),
                    _ => return Err(format!("{ctx} 的 checkpoints[{i}] 必须是非负整数")),
                }
            }
            out
        }
    };
    let provisions = parse_provisions(sc, &ctx, end_frame, kind)?;
    let build = sc
        .get("build")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    Ok(ScenarioSpec {
        id: id.to_string(),
        file: file.to_string(),
        kind: kind.to_string(),
        start_frame,
        end_frame,
        frames,
        pre_roll_frames,
        build,
        observe_fields,
        observe_events,
        checkpoints,
        provisions,
    })
}

/// 调度帧（1-based）到本地观测帧（1..N）的映射；不在场景有效范围内返回 None。
pub fn local_frame(spec: &ScenarioSpec, sched_frame: u32) -> Option<u32> {
    match spec.kind.as_str() {
        "movie_slice" => {
            if sched_frame < spec.start_frame || sched_frame > spec.end_frame {
                None
            } else {
                Some(sched_frame - spec.start_frame + 1)
            }
        }
        "scenario_case" => {
            if sched_frame >= 1 && sched_frame <= spec.frames {
                Some(sched_frame)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// 输入文件（相对当前工作目录）的 SHA-256。
pub fn file_sha256(path: &Path) -> Result<String, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("读不到输入文件 {}：{e}", path.display()))?;
    Ok(game_domain::hash::sha256_hex(&bytes))
}

/// 64 位十六进制（mapping_version 等）校验。
pub fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---- 规范序列化 ----

pub(crate) fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 规范 header 行（键按字典序，无多余空白；字段与 `oracle_adapter.build_stream` 对齐）。
pub(crate) fn header_line(
    spec: &ScenarioSpec,
    mapping_version: &str,
    build: &str,
    input_sha256: &str,
) -> String {
    let alignment = format!("{{\"pre_roll_frames\":{}}}", spec.pre_roll_frames);
    let emitter = format!(
        "{{\"build\":{},\"kind\":\"impl\",\"tool\":\"game-shell-pc\"}}",
        json_string(build)
    );
    let input = format!(
        "{{\"end_frame\":{},\"file\":{},\"sha256\":{},\"source\":{},\"start_frame\":{}}}",
        spec.end_frame,
        json_string(&spec.file),
        json_string(input_sha256),
        json_string(&spec.kind),
        spec.start_frame
    );
    format!(
        "{{\"alignment\":{},\"emitter\":{},\"frames\":{},\"input\":{},\"kind\":\"header\",\"mapping_version\":{},\"profile\":{},\"scenario\":{},\"schema_version\":{}}}",
        alignment,
        emitter,
        spec.frames,
        input,
        json_string(mapping_version),
        json_string(PROFILE),
        json_string(&spec.id),
        json_string(SCHEMA_VERSION)
    )
}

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
            "../../../../data/contract/observation_map.json"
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
                crate::modern::supported_field(id),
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
