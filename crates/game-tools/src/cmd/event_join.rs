//! event-join：按 (帧, 地址) 把 FCEUX 页与 Rust iram 的同一字段变化逐帧 join。
use std::path::PathBuf;

use crate::{emu_byte, iram_byte, join_series, slot_data05_addr};

const USAGE: &str = "event-join：双端逐帧事件对照\n\n用法:\n  event-join --emu <frames.jsonl> --rust <state.jsonl> --addr 0x0405 [--start F] [--end F] [--json]\n  或 --slot 0..5（等价 --addr 0x0405+16*slot）\n\n输出:\n  对齐事件数、不匹配明细（帧/地址/两侧值，缺侧为 null）。\n";

fn die(msg: &str) -> ! {
    eprintln!("event-join: {msg}\n\n{USAGE}");
    std::process::exit(2);
}

pub fn run(args: Vec<String>) -> i32 {
    let mut emu: Option<PathBuf> = None;
    let mut rust: Option<PathBuf> = None;
    let mut addr: Option<u16> = None;
    let mut start: u32 = 0;
    let mut end: u32 = u32::MAX;
    let mut json = false;
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return 0;
            }
            "--emu" => emu = Some(PathBuf::from(args.next().unwrap_or_else(|| die("--emu 缺值")))),
            "--rust" => rust = Some(PathBuf::from(args.next().unwrap_or_else(|| die("--rust 缺值")))),
            "--addr" => {
                let v = args.next().unwrap_or_else(|| die("--addr 缺值"));
                let s = v.trim_start_matches("0x").trim_start_matches("$");
                addr = Some(u16::from_str_radix(s, 16).unwrap_or_else(|_| die("--addr 需十六进制")));
            }
            "--slot" => {
                let v = args.next().unwrap_or_else(|| die("--slot 缺值"));
                let s = v.parse::<u8>().unwrap_or_else(|_| die("--slot 需 0..5"));
                if s > 5 {
                    die("--slot 需 0..5");
                }
                addr = Some(slot_data05_addr(s));
            }
            "--start" => {
                let v = args.next().unwrap_or_else(|| die("--start 缺值"));
                start = v.parse().unwrap_or_else(|_| die("--start 需非负整数"));
            }
            "--end" => {
                let v = args.next().unwrap_or_else(|| die("--end 缺值"));
                end = v.parse().unwrap_or_else(|_| die("--end 需非负整数"));
            }
            "--json" => json = true,
            other => die(&format!("未知参数 {other}")),
        }
    }
    let emu_path = emu.unwrap_or_else(|| die("缺 --emu"));
    let rust_path = rust.unwrap_or_else(|| die("缺 --rust"));
    let addr = addr.unwrap_or_else(|| die("缺 --addr 或 --slot"));
    let emu_rows = crate::read_emu_frames(&emu_path).unwrap_or_else(|e| die(&e.to_string()));
    let rust_rows = crate::read_state_jsonl(&rust_path).unwrap_or_else(|e| die(&e.to_string()));
    let emu_series: Vec<(u32, u16, u8)> = emu_rows
        .iter()
        .filter(|r| r.f >= start && r.f <= end)
        .filter_map(|r| emu_byte(r, addr).map(|v| (r.f, addr, v)))
        .collect();
    let rust_series: Vec<(u32, u16, u8)> = rust_rows
        .iter()
        .filter(|r| r.f >= start && r.f <= end)
        .filter_map(|r| iram_byte(r, addr).map(|v| (r.f, addr, v)))
        .collect();
    let report = join_series(&emu_series, &rust_series);
    if json {
        let o = serde_json::json!({
            "addr": format!("${addr:04X}"),
            "start": start, "end": if end==u32::MAX {serde_json::Value::Null} else {serde_json::json!(end)},
            "matched": report.matched,
            "mismatched": report.mismatched.iter().map(|m| serde_json::json!({
                "frame":m.frame,"addr":format!("${:04X}",m.addr),"emu":m.emu,"rust":m.rust
            })).collect::<Vec<_>>(),
        });
        println!("{o}");
    } else {
        println!("地址 ${addr:04X}：对齐 {} 条，不匹配 {} 条", report.matched, report.mismatched.len());
        for m in report.mismatched.iter().take(50) {
            println!("  f{} ${:04X} emu={:?} rust={:?}", m.frame, m.addr, m.emu, m.rust);
        }
        if report.mismatched.len() > 50 {
            println!("  …（只显示前 50 条）");
        }
    }
    if !report.mismatched.is_empty() {
        std::process::exit(1);
    }
    0
}
