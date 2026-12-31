use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_game-pc")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("game_pc_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&str]) -> Output {
    Command::new(bin()).args(args).output().unwrap()
}

/// 测试夹具缓存中的 dev 内容包目录，供显式 `--content` 使用。
fn content_bundle() -> &'static Path {
    static BUNDLE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BUNDLE.get_or_init(|| game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败"))
}

#[test]
fn help_prints_usage_and_exits_zero() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("game-pc"));
    assert!(text.contains("--headless"));
    assert!(text.contains("不支持 legacy 参数"));
}

#[test]
fn headless_audio_writes_wav_and_log() {
    let dir = temp_dir("audio");
    let wav = dir.join("out.wav");
    let log = dir.join("log.jsonl");
    let script = dir.join("script.txt");
    fs::write(&script, "310-311 START\n350-351 START\n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "400",
        "--script",
        script.to_str().unwrap(),
        "--audio-dump",
        wav.to_str().unwrap(),
        "--audio-log",
        log.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let bytes = fs::read(&wav).unwrap();
    assert!(bytes.len() > 44);
    assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 44_100);
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
    assert!(
        bytes[44..]
            .chunks_exact(2)
            .any(|c| i16::from_le_bytes([c[0], c[1]]) != 0),
        "WAV 不应全静音"
    );
    let lines: Vec<String> = fs::read_to_string(&log).unwrap().lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 400);
    assert!(lines[0].starts_with("{\"frame\":1,\"writes\":["));
    assert!(lines[0].len() > "{\"frame\":1,\"writes\":[]}".len(), "首帧应有寄存器写");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_script_routes_p1_and_p2() {
    let dir = temp_dir("script");
    let script = dir.join("script.txt");
    fs::write(&script, "310-311 START\n350-351 START\n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "400",
        "--script",
        script.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    // P2 列同样被路由（无 P2 按键时为 NONE，不报错）。
    fs::write(&script, "310-311 START A\n330-331 NONE A+UP\n").unwrap();
    let out2 = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "400",
        "--script",
        script.to_str().unwrap(),
    ]);
    assert!(
        out2.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out2.stderr)
    );
    // game-app 层已有 `session_delivers_second_player_to_pause_password_path` 锁定 P2 路由；
    // 此处锁定 game-pc CLI 接受 P1+P2 脚本且不吞掉脚本参数。
    assert!(String::from_utf8_lossy(&out2.stdout).contains("script.txt"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn legacy_and_unknown_args_are_rejected() {
    for bad in [
        ["--poke", "700:0x58=2"],
        ["--kernel", "legacy"],
        ["--start-room", "0x1E"],
        ["--contract-out", "/tmp/x"],
    ] {
        let out = run(&bad);
        assert_eq!(out.status.code(), Some(2), "args={bad:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("game-pc"));
    }
}

#[test]
fn index_face_writes_surface_and_meta() {
    let dir = temp_dir("index");
    let out = run(&[
        "--headless",
        "--content",
        content_bundle().to_str().unwrap(),
        "--index-face",
        dir.to_str().unwrap(),
        "--index-case",
        "verify",
        "--frames",
        "4",
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let p = fs::read(dir.join("verify.p")).unwrap();
    assert_eq!(p.len(), 4 * 256 * 224);
    let meta = fs::read_to_string(dir.join("verify.meta.json")).unwrap();
    assert!(meta.contains("\"frames\": 4"));
    assert!(meta.contains("\"surface_from\": 2"));
    assert!(meta.contains("\"surface_to\": 5"));
    assert!(meta.contains("\"width\": 256"));
    assert!(meta.contains("\"height\": 224"));
    assert!(meta.contains("\"y_first\": 8"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_option_values_are_rejected() {
    for bad in ["--script", "--tas-sched", "--audio-dump", "--audio-log"] {
        let out = run(&[bad]);
        assert_eq!(out.status.code(), Some(2), "option={bad}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("需要一个值"));
    }
}
