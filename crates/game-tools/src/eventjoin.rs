// 双端事件 join：FCEUX exec/watch 事件 CSV 与 Rust trace JSONL 按 (frame, addr, slot) 对齐。
// 输入契约：
//   FCEUX/任一侧事件 CSV：表头 frame,kind,pc,addr,value（kind: exec|write|read）
//   Rust trace（两类，自动识别）：
//     a) 事件行 {"f":N,"kind":"exec","pc":0xF345,"addr":0xF345,"value":k}
//     b) 计数器行 {"f":N,"f345":k,...} 或 {"f":N,"slots":[{"data05":v},...]}：
//        - f345 → exec@0xF345 一次值 k；slots[i].data05 → write@(0x0400+16i+5)
// 所有行入内存前做「帧号非递减」检查；CSV 列数/表头/数字坏均指到行号报错。
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const EVENT_HEADER: &str = "frame,kind,pc,addr,value";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub frame: u32,
    pub kind: String,
    pub pc: u32,
    pub addr: u32,
    pub value: u32,
}

#[derive(Debug)]
pub struct ParseError {
    pub path: String,
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.path, self.line, self.message)
    }
}

fn num(s: &str, what: &str, path: &Path, line: usize) -> Result<u32, ParseError> {
    let t = s.trim();
    let parsed = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(h, 16)
    } else {
        t.parse::<u32>()
    };
    parsed.map_err(|e| ParseError {
        path: path.display().to_string(),
        line,
        message: format!("{what} 非数字 {t:?}: {e}"),
    })
}

fn check_order(events: &[Event], path: &Path) -> Result<(), ParseError> {
    for w in events.windows(2) {
        if w[1].frame < w[0].frame {
            return Err(ParseError {
                path: path.display().to_string(),
                line: 0,
                message: format!("帧号乱序：f{} 出现在 f{} 之后（要求非递减）", w[1].frame, w[0].frame),
            });
        }
    }
    Ok(())
}

pub fn read_events_csv(path: &Path) -> Result<Vec<Event>, ParseError> {
    let text = fs::read_to_string(path).map_err(|e| ParseError {
        path: path.display().to_string(),
        line: 0,
        message: e.to_string(),
    })?;
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if line.trim().is_empty() {
            continue;
        }
        if i == 0 {
            if line.trim() != EVENT_HEADER {
                return Err(ParseError {
                    path: path.display().to_string(),
                    line: n,
                    message: format!("表头应为 {EVENT_HEADER:?}，实际 {line:?}"),
                });
            }
            continue;
        }
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() != 5 {
            return Err(ParseError {
                path: path.display().to_string(),
                line: n,
                message: format!("列数 {} ≠ 5（缺列/多列）", cols.len()),
            });
        }
        out.push(Event {
            frame: num(cols[0], "frame", path, n)?,
            kind: cols[1].trim().to_string(),
            pc: num(cols[2], "pc", path, n)?,
            addr: num(cols[3], "addr", path, n)?,
            value: num(cols[4], "value", path, n)?,
        });
    }
    check_order(&out, path)?;
    Ok(out)
}

/// Rust trace：接受事件行或计数器行（见文件头注释）。
pub fn read_rust_trace(path: &Path) -> Result<Vec<Event>, ParseError> {
    let text = fs::read_to_string(path).map_err(|e| ParseError {
        path: path.display().to_string(),
        line: 0,
        message: e.to_string(),
    })?;
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        if line.trim().is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line).map_err(|e| ParseError {
            path: path.display().to_string(),
            line: n,
            message: format!("JSON 解析失败: {e}"),
        })?;
        let frame = v
            .get("f")
            .or_else(|| v.get("frame"))
            .and_then(|x| x.as_u64())
            .ok_or_else(|| ParseError {
                path: path.display().to_string(),
                line: n,
                message: "缺字段 f/frame".into(),
            })? as u32;
        let mut pushed = false;
        if let (Some(kind), Some(addr)) = (v.get("kind"), v.get("addr")) {
            out.push(Event {
                frame,
                kind: kind.as_str().unwrap_or("event").to_string(),
                pc: v.get("pc").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                addr: addr.as_u64().unwrap_or(0) as u32,
                value: v.get("value").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            });
            pushed = true;
        }
        if let Some(k) = v.get("f345").and_then(|x| x.as_u64()) {
            out.push(Event {
                frame,
                kind: "exec".into(),
                pc: 0xF345,
                addr: 0xF345,
                value: k as u32,
            });
            pushed = true;
        }
        if let Some(slots) = v.get("slots").and_then(|x| x.as_array()) {
            for (idx, s) in slots.iter().enumerate() {
                if let Some(d5) = s.get("data05").and_then(|x| x.as_u64()) {
                    out.push(Event {
                        frame,
                        kind: "write".into(),
                        pc: 0,
                        addr: 0x0405 + 16 * idx as u32,
                        value: d5 as u32,
                    });
                    pushed = true;
                }
            }
        }
        if !pushed {
            return Err(ParseError {
                path: path.display().to_string(),
                line: n,
                message: "未识别行：需 kind+addr，或 f345，或 slots[].data05".into(),
            });
        }
    }
    check_order(&out, path)?;
    Ok(out)
}

pub fn slot_of(addr: u32) -> Option<u32> {
    (0x0400..=0x045F).contains(&addr).then(|| (addr - 0x0400) / 16)
}

#[derive(Default, Debug)]
pub struct Stat {
    pub count: u32,
    pub first: u32,
    pub last: u32,
    pub last_value: u32,
}

pub fn stats(events: &[Event], addr: u32) -> Option<Stat> {
    let mut st: Option<Stat> = None;
    for e in events
        .iter()
        .filter(|e| e.addr == addr)
        .filter(|e| e.kind != "exec" || e.value > 0)
    {
        st = Some(match st {
            None => Stat {
                count: 1,
                first: e.frame,
                last: e.frame,
                last_value: e.value,
            },
            Some(mut s) => {
                s.count += 1;
                s.last = e.frame;
                s.last_value = e.value;
                s
            }
        });
    }
    st
}

/// 逐帧对照：仅保留两侧至少一侧有事件的帧。
pub fn join_by_frame(emu: &[Event], rust: &[Event], addr: u32) -> Vec<(u32, Option<u32>, Option<u32>)> {
    let mut map: BTreeMap<u32, (Option<u32>, Option<u32>)> = BTreeMap::new();
    for e in emu.iter().filter(|e| e.addr == addr) {
        map.entry(e.frame).or_default().0 = Some(e.value);
    }
    for e in rust.iter().filter(|e| e.addr == addr) {
        map.entry(e.frame).or_default().1 = Some(e.value);
    }
    map.into_iter().map(|(f, (a, b))| (f, a, b)).collect()
}

pub fn write_output_csv(path: &Path, rows: &[(u32, u32, Option<u32>, String, String, String)]) -> std::io::Result<()> {
    let mut s = String::from("frame,addr,slot,emu,rust,note\n");
    for (f, a, slot, e, r, note) in rows {
        let slot = slot.map(|x| x.to_string()).unwrap_or_default();
        s.push_str(&format!("{f},0x{a:04X},{slot},{e},{r},{note}\n"));
    }
    fs::write(path, s)
}

// ---- CLI（`event-join` 子命令；独立 bin 与 game-tools 转发入口共用） ----
const HELP: &str = "event-join：双端事件 join\n\
用法: --fceux-events <csv> --rust-trace <jsonl> [--addrs f345,0405,...] [--from F] [--to F] [--csv out.csv]\n\
FCEUX 事件 CSV 表头: frame,kind,pc,addr,value（kind: exec|write|read）\n\
Rust trace JSONL: {f,kind,pc,addr,value} 或 {f,f345,...} / {f,slots:[{data05}]}\n\
退出码: 0 成功 / 2 输入或参数错误";

fn die(msg: &str) -> i32 {
    eprintln!("event-join: {msg}\n\n{HELP}");
    2
}

fn parse_cli(args: &[String]) -> Result<(PathBuf, PathBuf, Vec<u32>, u32, u32, Option<PathBuf>), String> {
    let mut fceux = None;
    let mut rust = None;
    let mut addrs = vec![0xF345u32, 0x0405, 0x0415, 0x0425, 0x0435, 0x0445, 0x0455];
    let mut from = 0u32;
    let mut to = u32::MAX;
    let mut csv = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let next = |i: usize| -> Result<&String, String> { args.get(i + 1).ok_or_else(|| format!("{a} 缺参数值")) };
        match a.as_str() {
            "--fceux-events" => {
                fceux = Some(PathBuf::from(next(i)?));
                i += 2;
            }
            "--rust-trace" => {
                rust = Some(PathBuf::from(next(i)?));
                i += 2;
            }
            "--addrs" => {
                addrs = next(i)?
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| {
                        let t = s.trim().trim_start_matches("0x").trim_start_matches('$');
                        u32::from_str_radix(t, 16).map_err(|e| format!("地址 {t:?}: {e}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                i += 2;
            }
            "--from" => {
                from = next(i)?.trim().parse().map_err(|e| format!("--from: {e}"))?;
                i += 2;
            }
            "--to" => {
                to = next(i)?.trim().parse().map_err(|e| format!("--to: {e}"))?;
                i += 2;
            }
            "--csv" => {
                csv = Some(PathBuf::from(next(i)?));
                i += 2;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("未知参数 {other:?}")),
        }
    }
    Ok((
        fceux.ok_or("缺 --fceux-events")?,
        rust.ok_or("缺 --rust-trace")?,
        addrs,
        from,
        to,
        csv,
    ))
}

pub fn cli(args: Vec<String>) -> i32 {
    let (fceux_path, rust_path, addrs, from, to, csv) = match parse_cli(&args) {
        Ok(v) => v,
        Err(e) => return die(&e),
    };
    let mut emu = match read_events_csv(&fceux_path) {
        Ok(v) => v,
        Err(e) => return die(&e.to_string()),
    };
    let mut rust = match read_rust_trace(&rust_path) {
        Ok(v) => v,
        Err(e) => return die(&e.to_string()),
    };
    emu.retain(|e| e.frame >= from && e.frame <= to);
    rust.retain(|e| e.frame >= from && e.frame <= to);

    println!("addr      side  slot  count  first  last   last_value");
    let mut rows: Vec<(u32, u32, Option<u32>, String, String, String)> = Vec::new();
    let mut had_mismatch = false;
    for &addr in &addrs {
        let slot = slot_of(addr);
        let slot_s = slot.map(|s| s.to_string()).unwrap_or_else(|| "-".into());
        for (side, events) in [("emu", &emu), ("rust", &rust)] {
            match stats(events, addr) {
                Some(s) => println!(
                    "0x{addr:04X}  {side:<4}  {slot_s:<4}  {:<6} {:<6} {:<6} {}",
                    s.count, s.first, s.last, s.last_value
                ),
                None => println!("0x{addr:04X}  {side:<4}  {slot_s:<4}  -      -      -      -"),
            }
        }
        for (f, a, b) in join_by_frame(&emu, &rust, addr) {
            let (note, keep) = match (a, b) {
                (Some(x), Some(y)) if x != y => ("value-mismatch", true),
                (Some(_), None) => ("emu-only", true),
                (None, Some(_)) => ("rust-only", true),
                _ => ("equal", false),
            };
            if keep {
                had_mismatch = true;
                println!("  f{f:<6} 0x{addr:04X} slot={slot_s} emu={a:?} rust={b:?} {note}");
            }
            rows.push((
                f,
                addr,
                slot,
                a.map(|x| x.to_string()).unwrap_or_default(),
                b.map(|x| x.to_string()).unwrap_or_default(),
                note.to_string(),
            ));
        }
    }
    if let Some(path) = csv {
        if let Err(e) = write_output_csv(&path, &rows) {
            return die(&format!("写 CSV 失败 {e}"));
        }
        println!("csv: {}", path.display());
    }
    if had_mismatch {
        1
    } else {
        0
    }
}
