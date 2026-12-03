// 槽级时间线 CLI（本卡实现；独立于既有骨架 bin，逻辑在 ../slottimeline.rs）。
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/slottimeline.rs"));

const USAGE: &str = "slot-timeline：FCEUX dump 与 Rust state 的逐帧逐槽对照，并指认首个翻转点\n\n用法:\n  slot-timeline --dump <rams*.bin> --rust <state.jsonl> [选项]\n\n选项:\n  --slots a-b     槽范围（默认 0-7）\n  --range a-b     帧范围（默认 1-<dump 帧数>）\n  --diff-only     只输出两侧都有值且不等的行\n  --csv <file>    导出 CSV（frame,slot,field,addr,emu,rust,diff）\n  --max-window N  首个翻转窗口前后帧数（默认 2）\n  --fail-on-diff  发现差值时退出码 1（默认 0）
  --rust-phase N  比较 emu f 与 rust f-N（默认 0；#327 的 anchor_phase_lag 口径用 1）\n\n退出码: 0 成功；1 有差值且传了 --fail-on-diff；2 参数/输入错误。\n";

fn die(msg: &str) -> ! {
    eprintln!("slot-timeline: {msg}\n\n{USAGE}");
    std::process::exit(2);
}

fn parse_range(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('-')?;
    let a: u32 = a.parse().ok()?;
    let b: u32 = b.parse().ok()?;
    if a == 0 || b < a {
        return None;
    }
    Some((a, b))
}

pub fn main() {
    std::process::exit(cli(std::env::args().skip(1).collect()));
}

pub fn cli(args: Vec<String>) -> i32 {
    let mut dump: Option<String> = None;
    let mut rust: Option<String> = None;
    let mut slots = (0u8, 7u8);
    let mut range: Option<(u32, u32)> = None;
    let mut diff_only = false;
    let mut csv_out: Option<String> = None;
    let mut max_window: u32 = 2;
    let mut fail_on_diff = false;
    let mut rust_phase: u32 = 0;
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return 0;
            }
            "--dump" => dump = Some(args.next().unwrap_or_else(|| die("--dump 缺参数"))),
            "--rust" => rust = Some(args.next().unwrap_or_else(|| die("--rust 缺参数"))),
            "--slots" => {
                let v = args.next().unwrap_or_else(|| die("--slots 缺参数"));
                let (a, b) = v.split_once('-').unwrap_or_else(|| die("--slots 需 a-b"));
                let a: u8 = a.parse().unwrap_or_else(|_| die("--slots 起点不是数字"));
                let b: u8 = b.parse().unwrap_or_else(|_| die("--slots 终点不是数字"));
                if a > b || b > 15 {
                    die("--slots 需 0<=a<=b<=15");
                }
                slots = (a, b);
            }
            "--range" => {
                let v = args.next().unwrap_or_else(|| die("--range 缺参数"));
                range = Some(parse_range(&v).unwrap_or_else(|| die("--range 需 a-b（1<=a<=b）")));
            }
            "--diff-only" => diff_only = true,
            "--csv" => csv_out = Some(args.next().unwrap_or_else(|| die("--csv 缺参数"))),
            "--max-window" => {
                max_window = args
                    .next()
                    .unwrap_or_else(|| die("--max-window 缺参数"))
                    .parse()
                    .unwrap_or_else(|_| die("--max-window 需数字"));
            }
            "--rust-phase" => {
                rust_phase = args
                    .next()
                    .unwrap_or_else(|| die("--rust-phase 缺参数"))
                    .parse()
                    .unwrap_or_else(|_| die("--rust-phase 需非负整数"));
            }
            "--fail-on-diff" => fail_on_diff = true,
            other => die(&format!("未知参数 {other}")),
        }
    }
    let dump_path = dump.unwrap_or_else(|| die("缺 --dump"));
    let rust_path = rust.unwrap_or_else(|| die("缺 --rust"));
    let bytes = std::fs::read(&dump_path).unwrap_or_else(|e| die(&format!("读 {dump_path}: {e}")));
    let dump_frames = parse_dump(&bytes).unwrap_or_else(|e| die(&e));
    let text = std::fs::read_to_string(&rust_path)
        .unwrap_or_else(|e| die(&format!("读 {rust_path}: {e}")));
    let states = parse_state_jsonl(&text).unwrap_or_else(|e| die(&e));
    let (start, end) = range.unwrap_or((1, dump_frames.len() as u32));
    if end as usize > dump_frames.len() {
        die(&format!(
            "--range 终点 {end} 超过 dump 帧数 {}",
            dump_frames.len()
        ));
    }
    let matrix = build_matrix(
        &dump_frames,
        &states,
        slots.0..=slots.1,
        start,
        end,
        diff_only,
        rust_phase,
    );
    println!(
        "dump={} 帧={}  rust 行={} 槽={}-{} 帧范围={}-{}",
        dump_path, matrix.emu_frames, matrix.rust_frames, slots.0, slots.1, start, end
    );
    if !matrix.missing_rust.is_empty() {
        println!("rust 缺帧 {} 帧（不计差）", matrix.missing_rust.len());
    }
    let mut diffs = 0usize;
    for r in &matrix.rows {
        if r.diff() {
            diffs += 1;
        }
        let fmt = |v: Option<u8>| v.map(|x| format!("{x:02X}")).unwrap_or_else(|| "NA".into());
        println!(
            "f{} slot{} {:<6} {:#06x} emu={} rust={}{}",
            r.frame,
            r.slot,
            r.field,
            r.addr,
            fmt(r.emu),
            fmt(r.rust),
            if r.diff() { "  DIFF" } else { "" }
        );
    }
    match first_flip(&matrix) {
        Some(ff) => {
            let lo = ff.frame.saturating_sub(max_window).max(start);
            let hi = (ff.frame + max_window).min(end);
            println!("\n首个翻转: f{}（窗口 f{}–f{}）", ff.frame, lo, hi);
            for r in &ff.window {
                let fmt =
                    |v: Option<u8>| v.map(|x| format!("{x:02X}")).unwrap_or_else(|| "NA".into());
                println!(
                    "  f{} slot{} {:<6} {:#06x} emu={} rust={}",
                    r.frame,
                    r.slot,
                    r.field,
                    r.addr,
                    fmt(r.emu),
                    fmt(r.rust)
                );
            }
            println!("该帧差值行 {} 条", ff.entries.len());
        }
        None => println!("\n首个翻转: 无（范围内两侧都有值的行全部相等）"),
    }
    if let Some(path) = csv_out {
        std::fs::write(&path, csv(&matrix.rows))
            .unwrap_or_else(|e| die(&format!("写 {path}: {e}")));
        println!("CSV 已写 {path}（{} 行）", matrix.rows.len());
    }
    if fail_on_diff && diffs > 0 {
        return 1;
    }
    0
}
