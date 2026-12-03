//! frozen-replay：帧对齐回放的 CLI 骨架（本卡只做参数与计划校验，执行器在后续卡接入）。
use std::path::PathBuf;

const USAGE: &str = "frozen-replay：按调度表回放（骨架）\n\n用法:\n  frozen-replay --sched <file> [--frames N] [--start F] [--json]\n\n调度表:\n  每行一条 `起始帧 结束帧 按键`（# 开头为注释，空行忽略）；按键为 NONE 或 A/B/UP/… 组合。\n\n本骨架只读取并核对调度表（帧号单调、格式合法），不执行游戏；执行链路在后续卡接入。\n";

fn die(msg: &str) -> ! {
    eprintln!("frozen-replay: {msg}\n\n{USAGE}");
    std::process::exit(2);
}

fn main() {
    let mut sched: Option<PathBuf> = None;
    let mut frames: Option<u32> = None;
    let mut start: u32 = 1;
    let mut json = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return;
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
    let mut plan: Vec<(u32, u32, String)> = Vec::new();
    let mut prev_end = 0u32;
    for (idx, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = l.split_whitespace().collect();
        if cols.len() < 3 {
            die(&format!("{}:{}: 需要 `起 止 按键`，实际 {l:?}", path.display(), idx + 1));
        }
        let a: u32 = cols[0].parse().unwrap_or_else(|_| die(&format!("{}:{}: 起始帧非整数", path.display(), idx + 1)));
        let b: u32 = cols[1].parse().unwrap_or_else(|_| die(&format!("{}:{}: 结束帧非整数", path.display(), idx + 1)));
        if b < a {
            die(&format!("{}:{}: 结束帧 {b} < 起始帧 {a}", path.display(), idx + 1));
        }
        if a < prev_end + 1 && prev_end > 0 {
            die(&format!("{}:{}: 段起点 {a} 与上一段终点 {prev_end} 重叠/逆序", path.display(), idx + 1));
        }
        prev_end = b;
        plan.push((a, b, cols[2..].join(" ")));
    }
    let total = plan.last().map(|(_, b, _)| *b).unwrap_or(0);
    if let Some(n) = frames {
        if n < total {
            die(&format!("--frames {n} 小于调度表最后帧 {total}"));
        }
    }
    if total < start {
        die(&format!("--start {start} 大于调度表最后帧 {total}"));
    }
    if json {
        println!("{}", serde_json::json!({"sched": path.display().to_string(), "segments": plan.len(), "last_frame": total, "start": start}));
    } else {
        println!("调度表 {}：{} 段，最后帧 {}（执行器未接入，本骨架只校验）", path.display(), plan.len(), total);
    }
}
