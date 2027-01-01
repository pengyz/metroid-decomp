use std::process::Command;

#[test]
fn modern_cli_accepts_audio_dump_and_log() {
    let bin = env!("CARGO_BIN_EXE_game-contract");
    let stem = format!("modern-cli-audio-{}", std::process::id());
    let wav = std::env::temp_dir().join(format!("{stem}.wav"));
    let log = std::env::temp_dir().join(format!("{stem}.jsonl"));
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&log);
    let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
    let output = Command::new(bin)
        .args([
            "--content",
            bundle.to_str().expect("内容包路径不是 UTF-8"),
            "--headless",
            "--frames",
            "400",
            "--audio-dump",
            wav.to_str().unwrap(),
            "--audio-log",
            log.to_str().unwrap(),
        ])
        .output()
        .expect("启动 game-contract 失败");
    assert!(
        output.status.success(),
        "modern CLI 音频参数失败: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(&log).expect("缺 audio-log");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 400);
    assert_eq!(lines[0], "{\"frame\":1,\"writes\":[[\"0x4017\",192]],\"events\":[]}");
    let event_lines: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| !line.ends_with("\"events\":[]}"))
        .collect();
    assert_eq!(event_lines.len(), 1, "无 START 脚本时仅开场帧应有语义事件");
    assert!(
        event_lines[0]
            .contains("\"events\":[{\"kind\":\"music_init\",\"id\":11},{\"kind\":\"music_started\",\"id\":11}]"),
        "开场应记录 music_init/music_started 语义事件"
    );
    assert!(std::fs::metadata(&wav).expect("缺 audio-dump").len() > 44);
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&log);
}
