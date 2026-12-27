//! frozen-replay：帧对齐回放的 CLI 骨架（本卡只做参数与计划校验，执行器在后续卡接入）。
use std::path::PathBuf;

const USAGE: &str = "frozen-replay：按调度表回放（骨架）\n\n用法:\n  frozen-replay --sched <file> [--frames N] [--start F] [--json]\n\n调度表（与 tools/scenario_run.py 的 .sched DSL 一致）:\n  name <slug>\n  frames <N>\n  joy  <帧号> <两位十六进制>\n  joy2 <帧号> <两位十六进制>\n  # 开头为注释，空行忽略；joy/joy2 各自帧号严格递增。\n\n本骨架只读取并核对调度表（头字段、行格式、递增），不执行游戏；执行链路在后续卡接入。\n";

fn die(msg: &str) -> ! {
    eprintln!("frozen-replay: {msg}\n\n{USAGE}");
    std::process::exit(2);
}

pub fn run(args: Vec<String>) -> i32 {
    let mut sched: Option<PathBuf> = None;
    let mut frames: Option<u32> = None;
    let mut start: u32 = 1;
    let mut json = false;
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return 0;
            }
            "--sched" => sched = Some(PathBuf::from(args.next().unwrap_or_else(|| die("--sched 缺值")))),
            "--frames" => {
                let v = args.next().unwrap_or_else(|| die("--frames 缺值"));
                frames = Some(v.parse().unwrap_or_else(|_| die("--frames 需正整数")));
            }
            "--start" => {
                let v = args.next().unwrap_or_else(|| die("--start 缺值"));
                start = v.parse().unwrap_or_else(|_| die("--start 需正整数"));
            }
            "--json" => json = true,
            other => die(&format!("未知参数 {other}")),
        }
    }
    let path = sched.unwrap_or_else(|| die("缺 --sched"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| die(&format!("读 {}: {e}", path.display())));
    let p = crate::parse_sched(&text).unwrap_or_else(|e| die(&format!("{}: {e}", path.display())));
    if let Some(n) = frames {
        if n != p.frames {
            die(&format!("--frames {n} 与调度表头 frames {} 不一致", p.frames));
        }
    }
    if p.frames < start {
        die(&format!("--start {start} 大于调度表 frames {}", p.frames));
    }
    if json {
        println!(
            "{}",
            serde_json::json!({"sched": path.display().to_string(), "name": p.name, "frames": p.frames, "joy_lines": p.joy_lines, "joy2_lines": p.joy2_lines, "last_joy": p.last_joy_frame, "last_joy2": p.last_joy2_frame, "start": start})
        );
    } else {
        println!(
            "调度表 {}：name={} frames={} joy={} 行 joy2={} 行（执行器未接入，本骨架只校验）",
            path.display(),
            p.name,
            p.frames,
            p.joy_lines,
            p.joy2_lines
        );
    }
    0
}
