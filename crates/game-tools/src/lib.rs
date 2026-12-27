//! 观察面工具 Rust 基座：共享 IO（2KB/帧 dump、`state.jsonl`、FCEUX 事件 CSV）
//! 与三个子命令的分析内核。所有解析 fail-loud：坏输入带文件名/行号/原因，绝不静默跳过。
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::Path;

pub mod cmd;
pub mod eventjoin;

pub type Result<T> = std::result::Result<T, ToolError>;

/// 2KB/帧 dump 的固定帧宽。
pub const FRAME_BYTES: usize = 2048;
/// `rust.state.jsonl` 的 `w.iram` 覆盖 `$0100-$07FF`。
pub const IRAM_FIRST: u16 = 0x0100;
pub const IRAM_BYTES: usize = 1792;
/// FCEUX `frames.jsonl` 的 `w.ens` 页覆盖 `$0400-$04FF`。
pub const PAGE_FIRST: u16 = 0x0400;
pub const PAGE_BYTES: usize = 256;

#[derive(Debug)]
pub enum ToolError {
    Io { path: String, source: String },
    Parse { path: String, line: usize, message: String },
    BadInput(String),
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolError::Io { path, source } => write!(f, "读取失败 {path}: {source}"),
            ToolError::Parse { path, line, message } => write!(f, "解析失败 {path}:{line}: {message}"),
            ToolError::BadInput(m) => write!(f, "输入不合法: {m}"),
        }
    }
}
impl std::error::Error for ToolError {}

fn io_err(path: &Path, e: std::io::Error) -> ToolError {
    ToolError::Io {
        path: path.display().to_string(),
        source: e.to_string(),
    }
}

/// 读 2KB/帧的原始 dump（字节数必须是 2048 的整数倍且非空）。
pub fn read_frame_dump(path: &Path) -> Result<Vec<Vec<u8>>> {
    let bytes = fs::read(path).map_err(|e| io_err(path, e))?;
    if bytes.is_empty() {
        return Err(ToolError::BadInput(format!("{}: 空 dump", path.display())));
    }
    if bytes.len() % FRAME_BYTES != 0 {
        return Err(ToolError::BadInput(format!(
            "{}: 长度 {} 不是 {FRAME_BYTES} 的整数倍",
            path.display(),
            bytes.len()
        )));
    }
    Ok(bytes.chunks(FRAME_BYTES).map(|c| c.to_vec()).collect())
}

/// Rust `state.jsonl` 的一行（只保留比较面需要的字段）。
#[derive(Debug, Clone)]
pub struct StateRow {
    pub f: u32,
    pub iram: Vec<u8>,
    pub zp: Vec<u8>,
}

/// FCEUX `frames.jsonl` 的一行：`w.ens` 为 `$0400-$04FF` 的 256B 页。
#[derive(Debug, Clone)]
pub struct EmuFrame {
    pub f: u32,
    pub page: Vec<u8>,
}

fn hex_bytes(path: &Path, line: usize, what: &str, hex: &str, expect: usize) -> Result<Vec<u8>> {
    if hex.len() != expect * 2 {
        return Err(ToolError::Parse {
            path: path.display().to_string(),
            line,
            message: format!(
                "{what} 长度 {} ≠ 期望 {expect} 字节（hex {}）",
                hex.len() / 2,
                hex.len()
            ),
        });
    }
    let mut out = Vec::with_capacity(expect);
    for i in (0..hex.len()).step_by(2) {
        let b = u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| ToolError::Parse {
            path: path.display().to_string(),
            line,
            message: format!("{what} 非十六进制: {e}"),
        })?;
        out.push(b);
    }
    Ok(out)
}

/// 读 Rust `state.jsonl`（每行 `{"f":N,"w":{"zp":hex,"iram":hex,...}}`）。
pub fn read_state_jsonl(path: &Path) -> Result<Vec<StateRow>> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let mut rows = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line_no = idx + 1;
        if line.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line).map_err(|e| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: format!("非法 JSON: {e}"),
        })?;
        let f = v.get("f").and_then(|x| x.as_u64()).ok_or_else(|| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: "缺字段 f".into(),
        })? as u32;
        let w = v.get("w").ok_or_else(|| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: "缺字段 w".into(),
        })?;
        let iram_hex = w.get("iram").and_then(|x| x.as_str()).ok_or_else(|| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: "缺字段 w.iram".into(),
        })?;
        let iram = hex_bytes(path, line_no, "w.iram", iram_hex, IRAM_BYTES)?;
        let zp_hex = w.get("zp").and_then(|x| x.as_str()).unwrap_or("");
        let zp = if zp_hex.is_empty() {
            Vec::new()
        } else {
            hex_bytes(path, line_no, "w.zp", zp_hex, zp_hex.len() / 2)?
        };
        rows.push(StateRow { f, iram, zp });
    }
    Ok(rows)
}

/// 读 FCEUX `frames.jsonl`（每行 `{"f":N,"w":{"ens":hex256}}`）。
pub fn read_emu_frames(path: &Path) -> Result<Vec<EmuFrame>> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let mut rows = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line_no = idx + 1;
        if line.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line).map_err(|e| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: format!("非法 JSON: {e}"),
        })?;
        let f = v.get("f").and_then(|x| x.as_u64()).ok_or_else(|| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: "缺字段 f".into(),
        })? as u32;
        let ens = v
            .get("w")
            .and_then(|w| w.get("ens"))
            .and_then(|x| x.as_str())
            .ok_or_else(|| ToolError::Parse {
                path: path.display().to_string(),
                line: line_no,
                message: "缺字段 w.ens".into(),
            })?;
        let page = hex_bytes(path, line_no, "w.ens", ens, PAGE_BYTES)?;
        rows.push(EmuFrame { f, page });
    }
    Ok(rows)
}

/// FCEUX Lua 事件 CSV 的一行；表头必须逐字 `frame,kind,pc,addr,value`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub frame: u32,
    pub kind: String,
    pub pc: u16,
    pub addr: u16,
    pub value: u8,
}

pub const EVENT_CSV_HEADER: &str = "frame,kind,pc,addr,value";

pub fn read_event_csv(path: &Path) -> Result<Vec<Event>> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let mut lines = text.lines().enumerate();
    let (_, header) = lines
        .next()
        .ok_or_else(|| ToolError::BadInput(format!("{}: 空 CSV", path.display())))?;
    if header.trim() != EVENT_CSV_HEADER {
        return Err(ToolError::Parse {
            path: path.display().to_string(),
            line: 1,
            message: format!("表头应为 {EVENT_CSV_HEADER:?}，实际 {header:?}"),
        });
    }
    let mut out = Vec::new();
    for (idx, line) in lines {
        let line_no = idx + 1;
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() != 5 {
            return Err(ToolError::Parse {
                path: path.display().to_string(),
                line: line_no,
                message: format!("列数 {} ≠ 5", cols.len()),
            });
        }
        let num = |s: &str, what: &str| -> Result<u32> {
            s.trim().parse::<u32>().map_err(|e| ToolError::Parse {
                path: path.display().to_string(),
                line: line_no,
                message: format!("{what} 非数字 {s:?}: {e}"),
            })
        };
        let value = u8::try_from(num(cols[4], "value")?).map_err(|_| ToolError::Parse {
            path: path.display().to_string(),
            line: line_no,
            message: "value 超出 u8".into(),
        })?;
        out.push(Event {
            frame: num(cols[0], "frame")?,
            kind: cols[1].trim().to_string(),
            pc: u16::try_from(num(cols[2], "pc")?)
                .map_err(|_| ToolError::BadInput(format!("{}:{line_no}: pc 超出 u16", path.display())))?,
            addr: u16::try_from(num(cols[3], "addr")?)
                .map_err(|_| ToolError::BadInput(format!("{}:{line_no}: addr 超出 u16", path.display())))?,
            value,
        });
    }
    Ok(out)
}

/// 读 `data/status/divergence_fields.json` 的地址→字段名表（4 位十六进制键）。
pub fn load_field_names(path: &Path) -> Result<HashMap<u16, String>> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| ToolError::Parse {
        path: path.display().to_string(),
        line: 1,
        message: format!("非法 JSON: {e}"),
    })?;
    let fields = v
        .get("fields")
        .and_then(|x| x.as_object())
        .ok_or_else(|| ToolError::BadInput(format!("{}: 缺 fields 对象", path.display())))?;
    let mut out = HashMap::new();
    for (k, val) in fields {
        let addr = u16::from_str_radix(k, 16)
            .map_err(|e| ToolError::BadInput(format!("{}: 键 {k:?} 非十六进制: {e}", path.display())))?;
        let name = val.get("name").and_then(|x| x.as_str()).unwrap_or(k);
        out.insert(addr, name.to_string());
    }
    Ok(out)
}

/// 敌人槽 `slot` 的 `data05` 地址。
pub fn slot_data05_addr(slot: u8) -> u16 {
    PAGE_FIRST + 5 + 16 * slot as u16
}

/// 从 Rust 行取 IRAM 地址（`$0100-$07FF`）；越界返回 None（调用方决定是否报错）。
pub fn iram_byte(row: &StateRow, addr: u16) -> Option<u8> {
    if !(IRAM_FIRST..IRAM_FIRST + IRAM_BYTES as u16).contains(&addr) {
        return None;
    }
    row.iram.get((addr - IRAM_FIRST) as usize).copied()
}

/// 从 FCEUX 页取 `$0400-$04FF` 地址；越界返回 None。
pub fn emu_byte(row: &EmuFrame, addr: u16) -> Option<u8> {
    if !(PAGE_FIRST..PAGE_FIRST + PAGE_BYTES as u16).contains(&addr) {
        return None;
    }
    row.page.get((addr - PAGE_FIRST) as usize).copied()
}

/// 首个 bit6 翻转（同一侧、相邻两个已记录帧之间）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstFlip {
    pub frame: u32,
    pub slot: u8,
    pub addr: u16,
    pub from: u8,
    pub to: u8,
}

/// 在页序列里找首个 bit6 翻转；`slot` 限定单槽，`None`=0..6 全扫。
pub fn first_bit6_flip<'a, I>(frames: I, slot: Option<u8>) -> Option<FirstFlip>
where
    I: IntoIterator<Item = (u32, u16, u8)>,
{
    let mut prev: HashMap<u16, u8> = HashMap::new();
    let slots: Vec<u8> = match slot {
        Some(s) => vec![s],
        None => (0..6).collect(),
    };
    for (f, addr, val) in frames {
        // 只统计关心的槽地址，避免把其它变化当翻转。
        if !slots.iter().any(|s| slot_data05_addr(*s) == addr) {
            continue;
        }
        if let Some(p) = prev.insert(addr, val) {
            if (p ^ val) & 0x40 != 0 {
                return Some(FirstFlip {
                    frame: f,
                    slot: slots.iter().copied().find(|s| slot_data05_addr(*s) == addr).unwrap(),
                    addr,
                    from: p,
                    to: val,
                });
            }
        }
    }
    None
}

/// 双端事件 join：同一 (帧, 地址) 两侧都出现才算对齐；返回 (对齐数, 不匹配明细)。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct JoinReport {
    pub matched: usize,
    pub mismatched: Vec<JoinMismatch>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct JoinMismatch {
    pub frame: u32,
    pub addr: u16,
    pub emu: Option<u8>,
    pub rust: Option<u8>,
}

/// 对一对「帧→值」序列做逐帧 join（缺侧按 None 记不匹配，不做静默跳过）。
pub fn join_series(emu: &[(u32, u16, u8)], rust: &[(u32, u16, u8)]) -> JoinReport {
    let key = |&(f, a, _): &(u32, u16, u8)| (f, a);
    let emu_map: HashMap<(u32, u16), u8> = emu.iter().map(|e| (key(e), e.2)).collect();
    let rust_map: HashMap<(u32, u16), u8> = rust.iter().map(|e| (key(e), e.2)).collect();
    let mut frames: Vec<(u32, u16)> = emu_map.keys().copied().chain(rust_map.keys().copied()).collect();
    frames.sort_unstable();
    frames.dedup();
    let mut report = JoinReport::default();
    for (f, a) in frames {
        match (emu_map.get(&(f, a)), rust_map.get(&(f, a))) {
            (Some(x), Some(y)) if x == y => report.matched += 1,
            (x, y) => report.mismatched.push(JoinMismatch {
                frame: f,
                addr: a,
                emu: x.copied(),
                rust: y.copied(),
            }),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(content: &[u8], name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("game-tools-{}-{}", std::process::id(), name));
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(content).unwrap();
        p
    }

    #[test]
    fn frame_dump_accepts_2kb_multiple() {
        let p = tmp(&vec![0u8; 4096], "dump.bin");
        let frames = read_frame_dump(&p).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].len(), FRAME_BYTES);
    }

    #[test]
    fn frame_dump_rejects_odd_size_and_empty() {
        let p = tmp(&vec![0u8; 2049], "odd.bin");
        assert!(matches!(read_frame_dump(&p), Err(ToolError::BadInput(_))));
        let p = tmp(b"", "empty.bin");
        assert!(matches!(read_frame_dump(&p), Err(ToolError::BadInput(_))));
    }

    #[test]
    fn state_jsonl_reads_iram_and_rejects_bad_len() {
        let line = format!(
            "{{\"f\":5,\"w\":{{\"zp\":\"00\",\"iram\":\"{}\"}}}}",
            "ab".repeat(IRAM_BYTES)
        );
        let p = tmp(format!("{line}\n").as_bytes(), "state.jsonl");
        let rows = read_state_jsonl(&p).unwrap();
        assert_eq!(rows[0].f, 5);
        assert_eq!(iram_byte(&rows[0], 0x0405), Some(0xab));

        let bad = "{\"f\":1,\"w\":{\"iram\":\"00\"}}";
        let p = tmp(format!("{bad}\n").as_bytes(), "bad-state.jsonl");
        assert!(matches!(read_state_jsonl(&p), Err(ToolError::Parse { .. })));
    }

    #[test]
    fn emu_frames_and_event_csv_contracts() {
        let line = format!("{{\"f\":3,\"w\":{{\"ens\":\"{}\"}}}}", "11".repeat(PAGE_BYTES));
        let p = tmp(format!("{line}\n").as_bytes(), "emu.jsonl");
        let rows = read_emu_frames(&p).unwrap();
        assert_eq!(emu_byte(&rows[0], 0x0405), Some(0x11));

        let p = tmp(b"frame,kind,pc,addr,value\n7,write,50655,1032,255\n", "events.csv");
        let ev = read_event_csv(&p).unwrap();
        assert_eq!(ev[0].frame, 7);
        assert_eq!(ev[0].addr, 1032);

        let p = tmp(b"t,kind,pc,addr,value\n", "bad-events.csv");
        assert!(matches!(read_event_csv(&p), Err(ToolError::Parse { .. })));
    }

    #[test]
    fn field_map_reads_names_and_rejects_bad_key() {
        let p = tmp(br#"{"fields":{"0405":{"name":"EnemyData05_0"}}}"#, "fields.json");
        let m = load_field_names(&p).unwrap();
        assert_eq!(m.get(&0x0405).map(String::as_str), Some("EnemyData05_0"));
        let p = tmp(br#"{"fields":{"zz":{"name":"x"}}}"#, "bad-fields.json");
        assert!(matches!(load_field_names(&p), Err(ToolError::BadInput(_))));
    }

    #[test]
    fn first_flip_finds_slot_and_frame() {
        let a = slot_data05_addr(2);
        let samples = vec![(10, a, 0x00), (20, a, 0x40), (30, a, 0x00)];
        let flip = first_bit6_flip(samples, None).expect("flip");
        assert_eq!((flip.frame, flip.slot, flip.addr), (20, 2, a));
        assert!(first_bit6_flip(vec![(10, a, 0x00), (20, a, 0x00)], None).is_none());
    }

    #[test]
    fn join_counts_match_and_mismatch() {
        let emu = vec![(1, 0x0405, 0x00), (2, 0x0405, 0x40)];
        let rust = vec![(1, 0x0405, 0x00), (2, 0x0405, 0x00), (3, 0x0405, 0x40)];
        let r = join_series(&emu, &rust);
        assert_eq!(r.matched, 1);
        assert_eq!(r.mismatched.len(), 2);
        assert_eq!(r.mismatched[0].frame, 2);
        assert_eq!(r.mismatched[1].frame, 3);
    }
}

/// `scenario_run.py` 消费的 `.sched` 计划（`name`/`frames` 头 + `joy`/`joy2` 行）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedPlan {
    pub name: String,
    pub frames: u32,
    pub joy_lines: usize,
    pub joy2_lines: usize,
    pub last_joy_frame: Option<u32>,
    pub last_joy2_frame: Option<u32>,
}

/// 解析 `.sched` DSL：`name <slug>`、`frames <N>`、`joy <帧> <两位hex>`、`joy2 <帧> <两位hex>`。
/// 校验：头两个字段各出现且仅一次；每类数据行帧号严格递增；hex 恰两位；空行与 `#` 注释忽略。
pub fn parse_sched(text: &str) -> Result<SchedPlan> {
    let mut name: Option<String> = None;
    let mut frames: Option<u32> = None;
    let mut last_joy: Option<u32> = None;
    let mut last_joy2: Option<u32> = None;
    let mut joy_lines = 0usize;
    let mut joy2_lines = 0usize;
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = l.split_whitespace().collect();
        match cols.as_slice() {
            ["name", slug] => {
                if name.replace((*slug).to_string()).is_some() {
                    return Err(ToolError::Parse {
                        path: "<sched>".into(),
                        line: line_no,
                        message: "重复的 name 行".into(),
                    });
                }
            }
            ["frames", n] => {
                let v: u32 = n.parse().map_err(|e| ToolError::Parse {
                    path: "<sched>".into(),
                    line: line_no,
                    message: format!("frames 非数字 {n:?}: {e}"),
                })?;
                if v == 0 {
                    return Err(ToolError::Parse {
                        path: "<sched>".into(),
                        line: line_no,
                        message: "frames 必须 > 0".into(),
                    });
                }
                if frames.replace(v).is_some() {
                    return Err(ToolError::Parse {
                        path: "<sched>".into(),
                        line: line_no,
                        message: "重复的 frames 行".into(),
                    });
                }
            }
            [kind @ ("joy" | "joy2"), f, hex] => {
                let frame: u32 = f.parse().map_err(|e| ToolError::Parse {
                    path: "<sched>".into(),
                    line: line_no,
                    message: format!("{kind} 帧号非数字 {f:?}: {e}"),
                })?;
                if hex.len() != 2 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(ToolError::Parse {
                        path: "<sched>".into(),
                        line: line_no,
                        message: format!("{kind} 按键需两位十六进制，实际 {hex:?}"),
                    });
                }
                let slot = if *kind == "joy" { &mut last_joy } else { &mut last_joy2 };
                if let Some(prev) = *slot {
                    if frame <= prev {
                        return Err(ToolError::Parse {
                            path: "<sched>".into(),
                            line: line_no,
                            message: format!("{kind} 帧号 {frame} 未严格递增（上一条 {prev}）"),
                        });
                    }
                }
                *slot = Some(frame);
                if *kind == "joy" {
                    joy_lines += 1
                } else {
                    joy2_lines += 1
                }
            }
            _ => {
                return Err(ToolError::Parse {
                    path: "<sched>".into(),
                    line: line_no,
                    message: format!("无法识别的行 {l:?}（只接受 name/frames/joy/joy2）"),
                });
            }
        }
    }
    let name = name.ok_or_else(|| ToolError::BadInput("sched 缺 name 头".into()))?;
    let frames = frames.ok_or_else(|| ToolError::BadInput("sched 缺 frames 头".into()))?;
    Ok(SchedPlan {
        name,
        frames,
        joy_lines,
        joy2_lines,
        last_joy_frame: last_joy,
        last_joy2_frame: last_joy2,
    })
}

#[cfg(test)]
mod sched_tests {
    use super::*;

    #[test]
    fn parses_real_dsl_with_joy_and_joy2() {
        let text = "name tas-x\nframes 2400\njoy 9 10\njoy 18 10\njoy2 22450 88\n";
        let p = parse_sched(text).unwrap();
        assert_eq!(p.name, "tas-x");
        assert_eq!(p.frames, 2400);
        assert_eq!((p.joy_lines, p.joy2_lines), (2, 1));
        assert_eq!(p.last_joy_frame, Some(18));
        assert_eq!(p.last_joy2_frame, Some(22450));
    }

    #[test]
    fn rejects_bad_hex_regression_and_unknown_line() {
        assert!(parse_sched("name a\nframes 10\njoy 5 1\n").is_err());
        assert!(parse_sched("name a\nframes 10\njoy 5 10\njoy 5 20\n").is_err());
        assert!(parse_sched("name a\nframes 10\nfoo 5 10\n").is_err());
        assert!(parse_sched("frames 10\n").is_err());
    }
}
