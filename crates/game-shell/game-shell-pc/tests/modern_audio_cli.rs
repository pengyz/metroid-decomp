use std::process::Command;

#[test]
fn modern_cli_accepts_audio_dump_and_log() {
    let bin = env!("CARGO_BIN_EXE_game-shell-pc");
    let stem = format!("modern-cli-audio-{}", std::process::id());
    let wav = std::env::temp_dir().join(format!("{stem}.wav"));
    let log = std::env::temp_dir().join(format!("{stem}.jsonl"));
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&log);
    let output = Command::new(bin)
        .args([
            "--kernel",
            "modern",
            "--headless",
            "--frames",
            "3",
            "--audio-dump",
            wav.to_str().unwrap(),
            "--audio-log",
            log.to_str().unwrap(),
        ])
        .output()
        .expect("启动 game-shell-pc 失败");
    assert!(
        output.status.success(),
        "modern CLI 音频参数失败: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = std::fs::read_to_string(&log).expect("缺 audio-log");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "{\"frame\":1,\"writes\":[[\"0x4017\",192]]}");
    assert!(std::fs::metadata(&wav).expect("缺 audio-dump").len() > 44);
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&log);
}
