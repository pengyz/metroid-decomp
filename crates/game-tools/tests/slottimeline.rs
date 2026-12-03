//! slot-timeline 三类输入契约（正常 / 缺帧 dump / 错长度 state）走真实二进制复跑。
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_slot_timeline")
}

fn write_state(path: &std::path::Path, frames: &[(u32, [u8; 256])]) {
    let mut s = String::new();
    for (f, page) in frames {
        let mut iram = vec![0u8; 1792];
        iram[0x300..0x400].copy_from_slice(page);
        let hex: String = iram.iter().map(|b| format!("{b:02x}")).collect();
        s.push_str(&format!("{{\"f\":{f},\"w\":{{\"iram\":\"{hex}\"}}}}\n"));
    }
    std::fs::write(path, s).unwrap();
}

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn reports_first_flip_and_window_on_normal_input() {
    let d = tempdir();
    let dump = d.path().join("rams.bin");
    let state = d.path().join("rust.state.jsonl");
    let mut bytes = Vec::new();
    for f in 1..=3u32 {
        let mut frame = [0u8; 2048];
        frame[0x405] = if f == 3 { 0x00 } else { 0x40 };
        bytes.extend_from_slice(&frame);
    }
    std::fs::write(&dump, &bytes).unwrap();
    let page = |v: u8| {
        let mut p = [0u8; 256];
        p[0x05] = v;
        p
    };
    write_state(&state, &[(1, page(0x40)), (2, page(0x40)), (3, page(0x40))]);
    let out = Command::new(bin())
        .args([
            "--dump",
            dump.to_str().unwrap(),
            "--rust",
            state.to_str().unwrap(),
        ])
        .args(["--slots", "0-0"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("首个翻转: f3"), "stdout={text}");
    assert!(
        text.contains("slot0 data05 0x0405 emu=00 rust=40"),
        "stdout={text}"
    );
}

#[test]
fn rejects_truncated_dump_as_missing_frames() {
    let d = tempdir();
    let dump = d.path().join("rams.bin");
    let state = d.path().join("rust.state.jsonl");
    std::fs::write(&dump, vec![0u8; 2048 + 100]).unwrap();
    write_state(&state, &[(1, [0u8; 256])]);
    let out = Command::new(bin())
        .args([
            "--dump",
            dump.to_str().unwrap(),
            "--rust",
            state.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("不是 2048 的整数倍"));
}

#[test]
fn rejects_bad_state_page_length_and_bad_json() {
    let d = tempdir();
    let dump = d.path().join("rams.bin");
    let state = d.path().join("rust.state.jsonl");
    std::fs::write(&dump, vec![0u8; 2048]).unwrap();
    std::fs::write(&state, "{\"f\":1,\"w\":{\"iram\":\"00\"}}\n").unwrap();
    let out = Command::new(bin())
        .args([
            "--dump",
            dump.to_str().unwrap(),
            "--rust",
            state.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("iram 长度"));
    std::fs::write(&state, "not json\n").unwrap();
    let out = Command::new(bin())
        .args([
            "--dump",
            dump.to_str().unwrap(),
            "--rust",
            state.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("JSON 解析失败"));
}

#[test]
fn csv_and_diff_only_reduce_rows() {
    let d = tempdir();
    let dump = d.path().join("rams.bin");
    let state = d.path().join("rust.state.jsonl");
    let csv = d.path().join("out.csv");
    std::fs::write(&dump, vec![0u8; 2048]).unwrap();
    let mut p = [0u8; 256];
    p[0x05] = 0x1A;
    write_state(&state, &[(1, p)]);
    let out = Command::new(bin())
        .args([
            "--dump",
            dump.to_str().unwrap(),
            "--rust",
            state.to_str().unwrap(),
        ])
        .args(["--slots", "0-0", "--diff-only", "--csv"])
        .arg(csv.to_str().unwrap())
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("首个翻转: f1"));
    let csv_text = std::fs::read_to_string(&csv).unwrap();
    assert!(csv_text.starts_with("frame,slot,field,addr,emu,rust,diff"));
    assert!(csv_text.contains(",0,data05,0x0405,0,26,1"));
}

#[test]
fn card_command_slot_timeline_hyphen_bin_uses_new_implementation() {
    // 卡面 checklist 第 1 条的命令名是 `slot-timeline`；旧骨架 bin 曾遮蔽新实现，这里钉死回归。
    let bin = env!("CARGO_BIN_EXE_slot-timeline");
    let d = tempdir();
    let dump = d.path().join("rams.bin");
    let state = d.path().join("rust.state.jsonl");
    std::fs::write(&dump, vec![0u8; 2048]).unwrap();
    let mut p = [0u8; 256];
    p[0x05] = 0x40;
    write_state(&state, &[(1, p)]);
    let out = Command::new(bin)
        .args(["--dump", dump.to_str().unwrap(), "--rust", state.to_str().unwrap()])
        .args(["--slots", "0-0", "--diff-only"])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("首个翻转: f1"));
}

#[test]
fn card_command_without_bin_flag_dispatches_to_new_implementation() {
    // 卡面 checklist 原句：`cargo run -p game-tools -- slot-timeline --dump …`
    // 走 default-run 的 main.rs 分派，必须与 --bin slot-timeline 同一实现。
    let bin = env!("CARGO_BIN_EXE_game-tools");
    let d = tempdir();
    let dump = d.path().join("rams.bin");
    let state = d.path().join("rust.state.jsonl");
    std::fs::write(&dump, vec![0u8; 2048]).unwrap();
    let mut p = [0u8; 256];
    p[0x05] = 0x40;
    write_state(&state, &[(1, p)]);
    let out = Command::new(bin)
        .arg("slot-timeline")
        .args(["--dump", dump.to_str().unwrap(), "--rust", state.to_str().unwrap()])
        .args(["--slots", "0-0", "--diff-only"])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("首个翻转: f1"));
}
