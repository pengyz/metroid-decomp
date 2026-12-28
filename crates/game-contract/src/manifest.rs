//! 契约清单 schema 与规范序列化（唯一实现；game-contract 使用；旧 game-oracle 已随 Task 8 退役）。

use std::path::Path;

/// 默认场景清单（相对当前工作目录 = 仓库根）。
pub const DEFAULT_SCENARIOS_PATH: &str = "data/contract/scenarios.json";
/// 契约 schema 版本（与 `tools/contract/schema.py` 一致）。
pub const SCHEMA_VERSION: &str = "presentation-contract-v1";
/// 观测 profile（保真期固定）。
pub const PROFILE: &str = "fidelity";
/// 事件产生顺序固定：与 `tools/contract/oracle_adapter.py::_EVENT_ORDER` 逐项相同。
pub const EVENT_ORDER: [&str; 15] = [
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

// 契约支持的全部 43 个观察字段（阶段 0/1 9 + 阶段 2 S1 10 + S2 7 + S5 5 + Task 12 3）。
/// 本实现支持的观察字段（阶段 0/1 9 个 + 阶段 2 S1 10 个 + 阶段 2 S2 7 个 + S5 5 个 + Task 12 3 个）。
pub const OBSERVED_FIELDS: [&str; 43] = [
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
    "world.samus_in_lava",
    "player.jump_displacement",
    "player.velocity_y",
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
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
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
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "数字不是合法 UTF-8".to_string())?;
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
                    let s =
                        std::str::from_utf8(&self.bytes[start..start + width]).map_err(|_| "非法 UTF-8".to_string())?;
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
            let s = std::str::from_utf8(&p.bytes[p.pos..p.pos + 4]).map_err(|_| "\\u 转义非法".to_string())?;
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
        return Err(format!("JSON 解析错误：末尾有多余内容（字节偏移 {}）", p.pos));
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
    /// 逐帧截图区间（本地帧闭区间，1-based）；`checkpoints ∪ shot_range` 为截图帧。
    pub shot_range: Option<(u32, u32)>,
    /// 场景 `provisions`（本地帧 tick 前写入的语义状态；由 game-contract 现代运行器消费）。
    pub provisions: Vec<Provision>,
}

impl ScenarioSpec {
    /// 该本地帧是否截图：`checkpoints ∪ shot_range`。
    pub fn wants_shot(&self, frame: u32) -> bool {
        self.checkpoints.contains(&frame) || matches!(self.shot_range, Some((from, to)) if (from..=to).contains(&frame))
    }
}

fn required_str<'a>(obj: &'a JsonValue, key: &str, ctx: &str) -> Result<&'a str, String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{ctx} 缺字符串字段 {key}"))
}

fn required_u32(obj: &JsonValue, key: &str, ctx: &str) -> Result<u32, String> {
    let value = obj.get(key).ok_or_else(|| format!("{ctx} 缺整数字段 {key}"))?;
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

fn parse_provisions(sc: &JsonValue, ctx: &str, end_frame: u32, kind: &str) -> Result<Vec<Provision>, String> {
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
            _ => return Err(format!("{ctx} 的 provisions[{i}].frame 必须是 1..={end_frame} 的整数")),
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
            // 门过渡状态（旧 $0056 DoorEntryStatus）：pan 结束残留 5，过门场景可显式写回 0。
            // 只允许低值 0..=5；原版 bit7（$81..=$84）过门中段标记不在本 provision 范围。
            "door_entry_status" => (0..=5).contains(&value),
            // 雕像/进度状态（旧 $687B/$687C KraidStatueStatus/RidleyStatueStatus）：
            // 0 未击败、1/2 已击败闪烁、bit7 已抬升。
            "kraid_status" | "ridley_status" => (0..=255).contains(&value),
            // 分段验证放置组：room 触发按键位常规路径装载目标房间（须与
            // map_x/map_y 同帧成组）；player_x/player_y/direction/area 可省略，
            // area 缺省=当前区（0..=4：Brinstar/Norfair/Kraid/Tourian/Ridley）。
            "area" => (0..=4).contains(&value),
            "room" | "player_x" | "player_y" => (0..=255).contains(&value),
            "map_x" | "map_y" => (0..=31).contains(&value),
            "direction" => (0..=3).contains(&value),
            _ => {
                return Err(format!(
                    "{ctx} 的 provisions[{i}].name 未知: {name:?}（允许 gear/missiles/max_missiles/health/missile_mode/door_entry_status/kraid_status/ridley_status/area/room/map_x/map_y/player_x/player_y/direction）"
                ))
            }
        };
        if !ok {
            return Err(format!("{ctx} 的 provisions[{i}].value={value} 超出 {name} 的合法范围"));
        }
        if seen.iter().any(|(f, n)| *f == frame && *n == name) {
            return Err(format!("{ctx} 的 provisions 重复条目（frame={frame}, name={name}）"));
        }
        seen.push((frame, name.clone()));
        out.push(Provision { frame, name, value });
    }
    const PLACEMENT: [&str; 7] = ["area", "room", "map_x", "map_y", "player_x", "player_y", "direction"];
    for provision in &out {
        if !PLACEMENT.contains(&provision.name.as_str()) {
            continue;
        }
        if !out.iter().any(|q| q.frame == provision.frame && q.name == "room") {
            return Err(format!(
                "{ctx} 的 provisions（frame={}, name={}）须与 room 同帧成组",
                provision.frame, provision.name
            ));
        }
    }
    let mut room_frames: Vec<u32> = out.iter().filter(|p| p.name == "room").map(|p| p.frame).collect();
    room_frames.sort_unstable();
    for pair in room_frames.windows(2) {
        if pair[1] - pair[0] < 141 {
            return Err(format!(
                "{ctx} 的 provisions room 放置组间隔 {} 帧（frame={}→{}）< 141（pan+方向写回窗口内禁止第二组）",
                pair[1] - pair[0],
                pair[0],
                pair[1]
            ));
        }
    }
    // 同帧 room 组本身写 $0056=1（见 oracle_driver.provision_fixtures），再给
    // door_entry_status 会静默覆盖，必须拒绝。
    for provision in out.iter().filter(|p| p.name == "room") {
        if out
            .iter()
            .any(|q| q.frame == provision.frame && q.name == "door_entry_status")
        {
            return Err(format!(
                "{ctx} 的 provisions 同帧（frame={}）不得同时含 room 与 door_entry_status",
                provision.frame
            ));
        }
    }
    for provision in out.iter().filter(|p| p.name == "room") {
        for need in ["map_x", "map_y"] {
            if !out.iter().any(|q| q.frame == provision.frame && q.name == need) {
                return Err(format!(
                    "{ctx} 的 provisions（frame={}）的 room 组须同时给出 {need}",
                    provision.frame
                ));
            }
        }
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
                _ => return Err(format!("{ctx} 的 oracle_alignment.pre_roll_frames 必须是非负整数")),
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
    let shot_range = match sc.get("shot_range") {
        None => None,
        Some(arr) => {
            let Some(items) = arr.as_array() else {
                return Err(format!("{ctx} 的 shot_range 必须是 [from_frame,to_frame] 数组"));
            };
            if items.len() != 2 {
                return Err(format!("{ctx} 的 shot_range 必须恰有两个整数元素"));
            }
            let mut bounds = [0u32; 2];
            for (i, item) in items.iter().enumerate() {
                match item {
                    JsonValue::Num(n) if *n >= 1 && *n <= frames as i64 => {
                        bounds[i] = *n as u32;
                    }
                    _ => return Err(format!("{ctx} 的 shot_range[{i}] 必须是 1..={frames} 的整数")),
                }
            }
            if bounds[0] > bounds[1] {
                return Err(format!("{ctx} 的 shot_range from_frame 必须 <= to_frame"));
            }
            Some((bounds[0], bounds[1]))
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
        shot_range,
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
    let bytes = std::fs::read(path).map_err(|e| format!("读不到输入文件 {}：{e}", path.display()))?;
    Ok(game_domain::hash::sha256_hex(&bytes))
}

/// 64 位十六进制（mapping_version 等）校验。
pub fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

// ---- 规范序列化 ----

pub fn json_string(s: &str) -> String {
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
pub fn header_line(spec: &ScenarioSpec, mapping_version: &str, build: &str, input_sha256: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn provisions(json: &str) -> Result<Vec<Provision>, String> {
        let sc = parse_json(&format!(r#"{{"provisions":{json}}}"#)).expect("json");
        parse_provisions(&sc, "测试场景", 100, "scenario_case")
    }

    #[test]
    fn door_entry_status_provision_accepts_0_to_5_and_rejects_other() {
        let ok = provisions(
            r#"[{"frame":10,"name":"door_entry_status","value":0},{"frame":20,"name":"door_entry_status","value":5}]"#,
        )
        .unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].frame, 10);
        assert_eq!(ok[0].value, 0);
        assert_eq!(ok[1].value, 5);
        for bad in ["-1", "6"] {
            let err = provisions(&format!(r#"[{{"frame":10,"name":"door_entry_status","value":{bad}}}]"#)).unwrap_err();
            assert!(err.contains("超出"), "{err}");
        }
    }

    #[test]
    fn statue_status_provision_accepts_0_to_255_and_rejects_other() {
        let ok = provisions(
            r#"[{"frame":10,"name":"kraid_status","value":1},{"frame":20,"name":"ridley_status","value":130},{"frame":30,"name":"kraid_status","value":129}]"#,
        )
        .unwrap();
        assert_eq!(ok.len(), 3);
        assert_eq!(ok[0].value, 1);
        assert_eq!(ok[1].value, 130);
        assert_eq!(ok[2].value, 129);
        for name in ["kraid_status", "ridley_status"] {
            for bad in ["-1", "256"] {
                let err = provisions(&format!(r#"[{{"frame":10,"name":"{name}","value":{bad}}}]"#)).unwrap_err();
                assert!(err.contains("超出"), "{err}");
            }
        }
    }

    #[test]
    fn door_entry_status_conflicts_with_room_group_same_frame() {
        let err = provisions(
            r#"[{"frame":10,"name":"room","value":21},{"frame":10,"name":"map_x","value":16},{"frame":10,"name":"map_y","value":11},{"frame":10,"name":"door_entry_status","value":0}]"#,
        )
        .unwrap_err();
        assert!(err.contains("door_entry_status"), "{err}");
        // 不同帧合法（pan 后显式清 entry）。
        let ok = provisions(
            r#"[{"frame":10,"name":"room","value":21},{"frame":10,"name":"map_x","value":16},{"frame":10,"name":"map_y","value":11},{"frame":60,"name":"door_entry_status","value":0}]"#,
        )
        .unwrap();
        assert_eq!(ok.len(), 4);
    }

    #[test]
    fn area_provision_accepts_0_to_4_and_rejects_other() {
        for value in [0, 4] {
            let ok = provisions(&format!(
                r#"[{{"frame":10,"name":"area","value":{value}}},{{"frame":10,"name":"room","value":21}},{{"frame":10,"name":"map_x","value":20}},{{"frame":10,"name":"map_y","value":11}}]"#
            ))
            .unwrap();
            assert_eq!(ok.len(), 4);
            assert_eq!(ok[0].name, "area");
            assert_eq!(ok[0].value, i64::from(value));
        }
        for bad in ["-1", "5"] {
            let err = provisions(&format!(r#"[{{"frame":10,"name":"area","value":{bad}}}]"#)).unwrap_err();
            assert!(err.contains("超出"), "{err}");
        }
    }

    #[test]
    fn area_provision_requires_room_group_same_frame() {
        let err = provisions(r#"[{"frame":10,"name":"area","value":1}]"#).unwrap_err();
        assert!(err.contains("同帧成组"), "{err}");
        // 与 room 同帧但缺 map_x/map_y 也拒绝。
        let err =
            provisions(r#"[{"frame":10,"name":"area","value":1},{"frame":10,"name":"room","value":21}]"#).unwrap_err();
        assert!(err.contains("map_x"), "{err}");
        // area 缺省（仅 room 组）仍合法：缺省=当前区。
        let ok = provisions(
            r#"[{"frame":10,"name":"room","value":21},{"frame":10,"name":"map_x","value":16},{"frame":10,"name":"map_y","value":11}]"#,
        )
        .unwrap();
        assert_eq!(ok.len(), 3);
    }
}
