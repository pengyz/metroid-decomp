//! slot-timeline：给出敌槽 data05 bit6 的首个翻转帧（FCEUX 页 / Rust iram 双端可选）。
use std::path::PathBuf;

use crate::{emu_byte, first_bit6_flip, iram_byte, slot_data05_addr, EmuFrame, StateRow};

const USAGE: &str = "slot-timeline：敌槽 data05 bit6 首个翻转\n\n用法:\n  slot-timeline --emu <frames.jsonl> [--rust <state.jsonl>] [--slot 0..5] [--start F] [--json]\n\n输入:\n  --emu   FCEUX frames.jsonl（w.ens = $0400-$04FF 页）\n  --rust  Rust state.jsonl（w.iram = $0100-$07FF）\n\n输出:\n  每侧首翻帧/槽/地址/旧值→新值；--json 给机器读。\n";

fn die(msg: &str) -> ! {
    eprintln!("slot-timeline: {msg}\n\n{USAGE}");
    std::process::exit(2);
}

pub fn run(args: Vec<String>) -> i32 {
    let mut emu: Option<PathBuf> = None;
    let mut rust: Option<PathBuf> = None;
    let mut slot: Option<u8> = None;
    let mut start: u32 = 0;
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
            "--slot" => {
                let v = args.next().unwrap_or_else(|| die("--slot 缺值"));
                let s = v.parse::<u8>().unwrap_or_else(|_| die("--slot 需 0..5"));
                if s > 5 {
                    die("--slot 需 0..5");
                }
                slot = Some(s);
            }
            "--start" => {
                let v = args.next().unwrap_or_else(|| die("--start 缺值"));
                start = v.parse().unwrap_or_else(|_| die("--start 需非负整数"));
            }
            "--json" => json = true,
            other => die(&format!("未知参数 {other}")),
        }
    }
    let emu_path = emu.unwrap_or_else(|| die("缺 --emu"));
    let emu_rows = crate::read_emu_frames(&emu_path).unwrap_or_else(|e| die(&e.to_string()));
    let emu_series: Vec<(u32, u16, u8)> = emu_rows
        .iter()
        .filter(|r: &&EmuFrame| r.f >= start)
        .flat_map(|r| {
            (0..6u8)
                .filter(|s| slot.map(|x| x == *s).unwrap_or(true))
                .filter_map(|s| {
                    let addr = slot_data05_addr(s);
                    emu_byte(r, addr).map(|v| (r.f, addr, v))
                })
        })
        .collect();
    let emu_flip = first_bit6_flip(emu_series, slot);

    let rust_flip = rust.map(|p| {
        let rows = crate::read_state_jsonl(&p).unwrap_or_else(|e| die(&e.to_string()));
        let series: Vec<(u32, u16, u8)> = rows
            .iter()
            .filter(|r: &&StateRow| r.f >= start)
            .flat_map(|r| {
                (0..6u8)
                    .filter(|s| slot.map(|x| x == *s).unwrap_or(true))
                    .filter_map(|s| {
                        let addr = slot_data05_addr(s);
                        iram_byte(r, addr).map(|v| (r.f, addr, v))
                    })
            })
            .collect();
        first_bit6_flip(series, slot)
    }).flatten();

    if json {
        let o = serde_json::json!({
            "emu": emu_flip.as_ref().map(|f| serde_json::json!({"frame":f.frame,"slot":f.slot,"addr":format!("${:04X}",f.addr),"from":f.from,"to":f.to})),
            "rust": rust_flip.as_ref().map(|f| serde_json::json!({"frame":f.frame,"slot":f.slot,"addr":format!("${:04X}",f.addr),"from":f.from,"to":f.to})),
        });
        println!("{o}");
    } else {
        for (name, flip) in [("emu", &emu_flip), ("rust", &rust_flip)] {
            match flip {
                Some(f) => println!("{name}: 首翻 f{} slot{} ${:04X} {:#04X}→{:#04X}", f.frame, f.slot, f.addr, f.from, f.to),
                None => println!("{name}: 无翻转（起点 start={start}）"),
            }
        }
    }
    0
}
