//! Shell 分层 Task4：legacy 宿主 bin 迁入 game-oracle 后的 CLI 兼容面。
//! 只通过真实二进制的显式启动参数验证（无环境变量钩子）。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT: AtomicU32 = AtomicU32::new(0);

fn temp_dir() -> PathBuf {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("metroid_legacy_cli_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn shell_bin() -> &'static str {
    env!("CARGO_BIN_EXE_game-shell-pc")
}

fn run(args: &[&str]) -> Output {
    Command::new(shell_bin())
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn headless_default_runs_and_reports_frames() {
    let out = run(&["--headless", "--frames", "3"]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("headless: 3 帧"), "stdout={stdout}");
}

#[test]
fn headless_script_accepts_press_windows() {
    let dir = temp_dir();
    let script = dir.join("mini.script");
    fs::write(&script, "1-2 START\n").unwrap();
    let shot_dir = dir.join("shots");
    let out = run(&[
        "--headless",
        "--frames",
        "3",
        "--script",
        script.to_str().unwrap(),
        "--shot-frames",
        "2",
        "--shot-dir",
        shot_dir.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(shot_dir.join("f00002.ppm").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_audio_dump_produces_nonzero_mono_wav() {
    let dir = temp_dir();
    let wav = dir.join("out.wav");
    let out = run(&["--headless", "--frames", "5", "--audio-dump", wav.to_str().unwrap()]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let bytes = fs::read(&wav).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert!(bytes.len() > 44);
    assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 1, "mono");
    assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 44_100);
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16, "16-bit");
    assert!(bytes[44..].iter().any(|b| *b != 0), "legacy 合成 PCM 必须非全零");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_audio_log_has_one_json_line_per_frame_and_boot_write() {
    let dir = temp_dir();
    let wav = dir.join("out.wav");
    let log = dir.join("out.jsonl");
    let out = run(&[
        "--headless",
        "--frames",
        "5",
        "--audio-dump",
        wav.to_str().unwrap(),
        "--audio-log",
        log.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    let text = fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[0].contains("\"frame\":1"));
    assert!(lines[0].contains("\"0x4011\""));
    assert!(lines[0].contains("\"0x4015\""));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_kernel_flag_is_still_accepted() {
    let out = run(&["--headless", "--frames", "2", "--kernel", "legacy"]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn modern_kernel_flag_is_rejected_with_pointer_to_game_contract() {
    let out = run(&["--headless", "--frames", "1", "--kernel", "modern"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("game-contract"), "stderr={stderr}");
}

#[test]
fn poke_flag_is_supported_on_legacy_host() {
    let out = run(&["--headless", "--frames", "1", "--poke", "1:0x0079=0"]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn contract_observe_with_scenario_input_still_runs() {
    let dir = temp_dir();
    let out_file = dir.join("impl.jsonl");
    let sched = dir.join("script.txt");
    fs::write(&sched, "1-2 NONE\n310-311 START\n350-351 START\n").unwrap();
    let out = run(&[
        "--headless",
        "--script",
        sched.to_str().unwrap(),
        "--frames",
        "400",
        "--contract-observe",
        "s1-title-start",
        "--contract-out",
        out_file.to_str().unwrap(),
        "--contract-mapping-version",
        "16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d",
        "--contract-build",
        "test",
        "--contract-scenarios",
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/contract/scenarios.json")
            .to_str()
            .unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(fs::read_to_string(&out_file).unwrap().lines().count() > 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apu_dump_bin_runs_after_audio_backend_move() {
    let dir = temp_dir();
    let sched = dir.join("mini.sched");
    let wav = dir.join("apu.wav");
    fs::write(&sched, "name t\nframes 120\njoy 30 00\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_apu_dump"))
        .args([
            "--schedule",
            sched.to_str().unwrap(),
            "--frames",
            "120",
            "--out",
            wav.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let bytes = fs::read(&wav).unwrap();
    assert!(bytes.len() > 44);
    assert!(bytes[44..].iter().any(|b| *b != 0));
    let _ = fs::remove_dir_all(&dir);
}
