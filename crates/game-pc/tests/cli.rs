use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use game_shell_pc::input_config::{InputConfig, INPUT_CONFIG_SCALE_LEVELS, INPUT_CONFIG_VOLUME_LEVELS};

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

fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(bin()).current_dir(dir).args(args).output().unwrap()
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
    assert!(text.contains("--borderless"));
    assert!(text.contains("--topmost"));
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
    assert!(
        lines
            .iter()
            .all(|line| line.contains("\"events\":[") && line.ends_with("]}")),
        "每帧应带语义事件字段"
    );
    let event_lines: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|line| !line.ends_with("\"events\":[]}"))
        .collect();
    assert_eq!(event_lines.len(), 2, "仅开场与开始游戏两帧应有语义事件");
    assert!(
        event_lines[0]
            .contains("\"events\":[{\"kind\":\"music_init\",\"id\":11},{\"kind\":\"music_started\",\"id\":11}]"),
        "开场应记录 music_init/music_started 语义事件"
    );
    assert!(
        event_lines[1]
            .contains("\"events\":[{\"kind\":\"music_init\",\"id\":8},{\"kind\":\"music_started\",\"id\":8}]"),
        "开始游戏应记录 music_init/music_started 语义事件"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn volume_constants_are_in_sync_across_crates() {
    assert_eq!(INPUT_CONFIG_VOLUME_LEVELS, game_app::ui::VOLUME_LEVELS);
    assert_eq!(game_app::ui::VOLUME_LEVELS, 5);
    assert_eq!(InputConfig::default().settings.volume, game_app::ui::VOLUME_MAX);
    assert_eq!(game_app::ui::volume_percent(0), 0);
    assert_eq!(game_app::ui::volume_percent(1), 25);
    assert_eq!(game_app::ui::volume_percent(2), 50);
    assert_eq!(game_app::ui::volume_percent(3), 75);
    assert_eq!(game_app::ui::volume_percent(4), 100);
    assert_eq!(game_app::ui::volume_percent(9), 100, "越界档位按最高档换算");
}

#[test]
fn scale_constants_are_in_sync_across_crates() {
    assert_eq!(INPUT_CONFIG_SCALE_LEVELS, game_app::ui::SCALE_LEVELS);
    assert_eq!(game_app::ui::SCALE_LEVELS, 4);
    assert_eq!(InputConfig::default().settings.scale, game_app::ui::SCALE_DEFAULT);
    assert_eq!(game_app::ui::SCALE_DEFAULT, 2);
}

#[test]
fn scale_cli_rejects_invalid_values() {
    for bad in ["0", "5", "abc", "-1"] {
        let out = run(&["--scale", bad]);
        assert_eq!(out.status.code(), Some(2), "value={bad}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("--scale 需要 1..=4 的整数"), "stderr={stderr}");
    }
    let out = run(&["--scale"]);
    assert_eq!(out.status.code(), Some(2), "缺少值应以 exit 2 失败");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--scale 需要 1..=4 的整数"), "stderr={stderr}");
}

#[test]
fn scale_cli_is_accepted_without_rewriting_config_in_headless_mode() {
    let dir = temp_dir("scale-override");
    let config = dir.join("config.json");
    let mut cfg = InputConfig::default();
    cfg.settings.scale = 1;
    cfg.save_atomic(&config).unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--config",
        config.to_str().unwrap(),
        "--scale",
        "4",
        "--headless",
        "--frames",
        "1",
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let loaded = InputConfig::load_or_default(&config).unwrap();
    assert_eq!(loaded.settings.scale, 1, "headless 运行不得改写配置中的 scale");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_volume_zero_silences_wav_and_keeps_audio_log() {
    let dir = temp_dir("volume");
    let script = dir.join("script.txt");
    fs::write(&script, "310-311 START\n350-351 START\n").unwrap();
    let wav4 = dir.join("v4.wav");
    let log4 = dir.join("v4.jsonl");
    let wav0 = dir.join("v0.wav");
    let log0 = dir.join("v0.jsonl");
    let config4 = dir.join("v4.json");
    let config0 = dir.join("v0.json");
    let mut cfg = InputConfig::default();
    assert_eq!(cfg.settings.volume, 4);
    cfg.save_atomic(&config4).unwrap();
    cfg.settings.volume = 0;
    cfg.save_atomic(&config0).unwrap();
    let run_one = |config: &Path, wav: &Path, log: &Path| {
        let out = run(&[
            "--content",
            content_bundle().to_str().unwrap(),
            "--config",
            config.to_str().unwrap(),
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
    };
    run_one(&config4, &wav4, &log4);
    run_one(&config0, &wav0, &log0);
    let full = fs::read(&wav4).unwrap();
    assert!(full[44..]
        .chunks_exact(2)
        .any(|c| i16::from_le_bytes([c[0], c[1]]) != 0));
    let silent = fs::read(&wav0).unwrap();
    assert!(silent[44..].len() == full[44..].len());
    assert!(
        silent[44..]
            .chunks_exact(2)
            .all(|c| i16::from_le_bytes([c[0], c[1]]) == 0),
        "volume=0 应为全静音 WAV"
    );
    assert_eq!(
        fs::read(&log4).unwrap(),
        fs::read(&log0).unwrap(),
        "--audio-log 是增益前寄存器流，不随音量变化"
    );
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
fn screenshot_dir_is_window_only_and_requires_value() {
    let out = run(&["--headless", "--screenshot-dir", "/tmp/verifier-shot-check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("仅支持窗口模式"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run(&["--screenshot-dir"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("需要一个目录"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn f12_is_not_rebindable() {
    let dir = temp_dir("f12-reserved");
    let config = dir.join("config.json");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "1",
        "--config",
        config.to_str().unwrap(),
        "--rebind",
        "start=F12",
    ]);
    assert!(!out.status.success(), "F12 为截图保留键，不得重绑");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("截图保留键"), "stderr={stderr}");
    assert!(!config.exists(), "失败的重绑定不得写出配置");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn borderless_and_topmost_are_window_only() {
    for flag in ["--borderless", "--topmost"] {
        let out = run(&["--headless", flag]);
        assert_eq!(out.status.code(), Some(2), "flag={flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("仅支持窗口模式"),
            "stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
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
    let out = run(&["--data-dir"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--data-dir 需要一个目录"), "stderr={stderr}");
}

#[test]
fn config_rebind_persists_and_invalid_rebind_leaves_file_unchanged() {
    let dir = temp_dir("input-config");
    let config = dir.join("config.json");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "1",
        "--config",
        config.to_str().unwrap(),
        "--rebind",
        "a=Q",
        "--rebind",
        "save=S",
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let text = fs::read_to_string(&config).expect("重绑定应写出配置");
    assert!(
        text.contains("\"schema_version\": 1"),
        "配置应带 schema_version: {text}"
    );
    assert!(text.contains("\"a\": \"Q\""), "配置应保存 a=Q: {text}");
    assert!(text.contains("\"save\": \"S\""), "配置应保存 save=S: {text}");

    let before = fs::read(&config).unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "1",
        "--config",
        config.to_str().unwrap(),
        "--rebind",
        "b=Q",
    ]);
    assert!(!out.status.success(), "冲突重绑定必须失败");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("按键绑定冲突"), "stderr={stderr}");
    assert_eq!(fs::read(&config).unwrap(), before, "失败的重绑定不得改写配置");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn data_dir_sets_default_config_location_and_explicit_config_wins() {
    let dir = temp_dir("data-dir");
    let data = dir.join("userdata");
    let out = run_in(
        &dir,
        &[
            "--content",
            content_bundle().to_str().unwrap(),
            "--headless",
            "--frames",
            "1",
            "--data-dir",
            data.to_str().unwrap(),
            "--rebind",
            "save=S",
        ],
    );
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let config = data.join("config.json");
    let text = fs::read_to_string(&config).expect("--data-dir 下应写出 config.json");
    assert!(text.contains("\"save\": \"S\""), "配置应保存 save=S: {text}");
    assert!(!dir.join("config.json").exists(), "不得在 cwd 另写 config.json");

    let other = dir.join("other.json");
    let out = run_in(
        &dir,
        &[
            "--content",
            content_bundle().to_str().unwrap(),
            "--headless",
            "--frames",
            "1",
            "--data-dir",
            data.to_str().unwrap(),
            "--config",
            other.to_str().unwrap(),
            "--rebind",
            "save=L",
        ],
    );
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let other_text = fs::read_to_string(&other).expect("显式 --config 应优先");
    assert!(other_text.contains("\"save\": \"L\""), "other={other_text}");
    assert_eq!(
        fs::read_to_string(&config).unwrap(),
        text,
        "显式 --config 不应改写 --data-dir 下的 config.json"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn data_dir_rejects_empty_value() {
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "1",
        "--data-dir",
        "",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--data-dir 需要非空目录"), "stderr={stderr}");
}

#[test]
fn invalid_config_file_is_reported_and_help_lists_input_options() {
    let dir = temp_dir("input-config-bad");
    let config = dir.join("bad.json");
    fs::write(&config, "not json").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "1",
        "--config",
        config.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("解析输入配置"), "stderr={stderr}");

    let help = run(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("--config PATH"));
    assert!(text.contains("--rebind ACTION=KEY"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn partial_rebind_failure_does_not_write_and_missing_content_does_not_create_config() {
    let dir = temp_dir("input-config-partial");
    let config = dir.join("config.json");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "1",
        "--config",
        config.to_str().unwrap(),
        "--rebind",
        "save=T",
        "--rebind",
        "b=X",
    ]);
    assert!(!out.status.success(), "同一命令中后一个重绑定冲突必须失败");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("按键绑定冲突"), "stderr={stderr}");
    assert!(!config.exists(), "失败的多重绑定不得写出配置");

    let config2 = dir.join("never.json");
    let missing_content = dir.join("missing-content");
    let out = run(&[
        "--content",
        missing_content.to_str().unwrap(),
        "--config",
        config2.to_str().unwrap(),
        "--rebind",
        "a=Q",
    ]);
    assert!(!out.status.success(), "显式不存在的 --content 必须失败");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("读取内容包"), "stderr={stderr}");
    assert!(!config2.exists(), "内容包加载失败时不得写出配置");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_slot_rejects_out_of_range_and_non_numeric() {
    let out = run(&["--save-slot", "3"]);
    assert_eq!(out.status.code(), Some(2), "越界存档槽应 fail 退出码 2");
    assert!(String::from_utf8_lossy(&out.stderr).contains("--save-slot 需要 0..=2"));
    let out = run(&["--save-slot", "abc"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--save-slot 需要 0..=2"));
}

fn decode_png_rgb(path: &Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    (info.width, info.height, buf[..info.buffer_size()].to_vec())
}

#[test]
fn headless_screenshot_writes_default_widescreen_visible_viewport_png() {
    let dir = temp_dir("screenshot-default");
    let script = dir.join("script.txt");
    let shot = dir.join("shot.png");
    fs::write(&script, "310-311 START\n350-351 START\n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "400",
        "--script",
        script.to_str().unwrap(),
        "--screenshot",
        shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("已保存截图"),
        "应报告截图路径"
    );
    let (width, height, rgb) = decode_png_rgb(&shot);
    assert_eq!((width, height), (384, 224), "现代默认应使用宽屏可见视口");
    assert_eq!(rgb.len(), 384 * 224 * 3);
    assert!(rgb.chunks_exact(3).any(|pixel| pixel != [0, 0, 0]), "截图不应全黑");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_widescreen_screenshot_uses_wide_visible_size() {
    let dir = temp_dir("screenshot-wide");
    let script = dir.join("script.txt");
    let shot = dir.join("wide.png");
    fs::write(&script, "310-311 START\n350-351 START\n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "900",
        "--widescreen",
        "--script",
        script.to_str().unwrap(),
        "--screenshot",
        shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let (width, height, rgb) = decode_png_rgb(&shot);
    assert_eq!((width, height), (384, 224));
    assert_eq!(rgb.len(), 384 * 224 * 3);
    assert!(rgb.chunks_exact(3).any(|pixel| pixel != [0, 0, 0]), "宽屏截图不应全黑");
    let (width, height) = (width as usize, height as usize);
    let right_non_black = (0..height)
        .flat_map(|y| (256..width).map(move |x| (x, y)))
        .any(|(x, y)| {
            let i = (y * width + x) * 3;
            rgb[i..i + 3] != [0, 0, 0]
        });
    assert!(right_non_black, "宽屏右侧 128 列应渲染超出 NES 256 像素页的世界内容");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_screenshot_honors_config_widescreen_and_cli_viewport_overrides() {
    let dir = temp_dir("screenshot-config-wide");
    let script = dir.join("script.txt");
    let config = dir.join("config.json");
    fs::write(&script, "310-311 START\n350-351 START\n").unwrap();
    let mut cfg = InputConfig::default();
    cfg.settings.widescreen = false;
    cfg.save_atomic(&config).unwrap();

    let wide_shot = dir.join("wide-config.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--config",
        config.to_str().unwrap(),
        "--headless",
        "--frames",
        "900",
        "--script",
        script.to_str().unwrap(),
        "--screenshot",
        wide_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let (width, height, _) = decode_png_rgb(&wide_shot);
    assert_eq!(
        (width, height),
        (256, 224),
        "显式 settings.widescreen=false 应关闭现代默认宽屏"
    );

    let wide_override_shot = dir.join("wide-override.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--config",
        config.to_str().unwrap(),
        "--headless",
        "--frames",
        "900",
        "--widescreen",
        "--script",
        script.to_str().unwrap(),
        "--screenshot",
        wide_override_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let (width, height, _) = decode_png_rgb(&wide_override_shot);
    assert_eq!((width, height), (384, 224), "显式 --widescreen 应覆盖配置关闭");
    let loaded = InputConfig::load_or_default(&config).unwrap();
    assert!(!loaded.settings.widescreen, "headless 运行不得改写配置中的 widescreen");

    cfg.settings.widescreen = true;
    cfg.save_atomic(&config).unwrap();
    let nes_override_shot = dir.join("nes-override.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--config",
        config.to_str().unwrap(),
        "--headless",
        "--frames",
        "900",
        "--viewport",
        "256x224",
        "--script",
        script.to_str().unwrap(),
        "--screenshot",
        nes_override_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let (width, height, _) = decode_png_rgb(&nes_override_shot);
    assert_eq!((width, height), (256, 224), "显式 --viewport 应覆盖现代默认宽屏");
    let loaded = InputConfig::load_or_default(&config).unwrap();
    assert!(loaded.settings.widescreen, "显式 --viewport 也不得改写配置");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_screenshot_draws_pause_menu_overlay() {
    let dir = temp_dir("screenshot-pause");
    let script = dir.join("script.txt");
    let shot = dir.join("paused.png");
    fs::write(&script, "310-311 START\n350-351 START\n850-851 START\n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "852",
        "--viewport",
        "256x224",
        "--script",
        script.to_str().unwrap(),
        "--screenshot",
        shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let (width, height, rgb) = decode_png_rgb(&shot);
    assert_eq!((width, height), (256, 224));
    let pixel = |x: usize, y: usize| -> [u8; 3] {
        let i = (y * 256 + x) * 3;
        [rgb[i], rgb[i + 1], rgb[i + 2]]
    };
    // PAUSED 标题在 (93,72) scale=2；P 字形行 1 列 4 为白，其左侧为背景。
    assert_eq!(pixel(101, 74), [255, 255, 255], "PAUSED 标题字形应为白色");
    assert_eq!(pixel(101, 72), [16, 16, 24], "标题字形上方应为背景色");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_record_writes_sequence_pngs_on_every_n_frames() {
    let dir = temp_dir("record-sequence");
    let shots = dir.join("record");
    let final_shot = dir.join("final.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "401",
        "--viewport",
        "256x224",
        "--record-dir",
        shots.to_str().unwrap(),
        "--record-every",
        "400",
        "--screenshot",
        final_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("已保存序列截图"),
        "应报告序列截图目录"
    );
    let first = shots.join("frame-000001.png");
    let last = shots.join("frame-000401.png");
    assert!(first.exists(), "第 1 帧应保存");
    assert!(!shots.join("frame-000002.png").exists(), "间隔 400 不应保存第 2 帧");
    assert!(last.exists(), "第 401 帧应保存");
    let mut names: Vec<String> = fs::read_dir(&shots)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["frame-000001.png".to_owned(), "frame-000401.png".to_owned()],
        "间隔 400 的 401 帧应恰写首末两帧"
    );
    // 注：SimSession::render 会推进存档反馈计时（headless 当前无存档触发路径），
    // 因此逐帧记录与末尾 --screenshot 的逐字节一致依赖该前提；若未来 headless 支持存档需重新评估。
    let (width, height, _) = decode_png_rgb(&first);
    assert_eq!((width, height), (256, 224));
    let (width, height, rgb) = decode_png_rgb(&last);
    assert_eq!((width, height), (256, 224));
    assert!(
        rgb.chunks_exact(3).any(|pixel| pixel != [0, 0, 0]),
        "末帧序列截图不应全黑"
    );
    assert_eq!(
        fs::read(&last).unwrap(),
        fs::read(&final_shot).unwrap(),
        "序列末帧应与最终帧 --screenshot 逐字节一致（逐帧渲染不改变 sim 状态）"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn record_flags_reject_invalid_or_window_modes() {
    let dir = temp_dir("record-reject");
    let shots = dir.join("record");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--record-dir",
        shots.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--record-dir 仅支持 --headless"), "stderr={stderr}");
    assert!(!shots.exists(), "被拒绝时不应创建目录");

    let out = run(&["--headless", "--record-dir"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--record-dir 需要一个目录"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(&["--headless", "--record-dir", ""]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--record-dir 需要非空目录"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(&["--headless", "--record-every", "2"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--record-every 需要配合 --record-dir"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(&[
        "--headless",
        "--record-dir",
        shots.to_str().unwrap(),
        "--record-every",
        "0",
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--record-every 需要正整数"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(&[
        "--headless",
        "--record-dir",
        shots.to_str().unwrap(),
        "--index-face",
        dir.join("index").to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--record-dir 不能与 --index-face 同时使用"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn screenshot_flag_requires_headless() {
    let dir = temp_dir("screenshot-window-reject");
    let shot = dir.join("shot.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--screenshot",
        shot.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--screenshot 仅支持 --headless"), "stderr={stderr}");
    assert!(!shot.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_record_input_logs_exact_inputs_and_replay_matches() {
    let dir = temp_dir("input-record-replay");
    let script = dir.join("script.txt");
    let input_log = dir.join("inputs.jsonl");
    let rec_shot = dir.join("rec.png");
    let rec_wav = dir.join("rec.wav");
    let rec_audio = dir.join("rec.audio.jsonl");
    fs::write(&script, "1-2 RIGHT\n310-311 START\n350-351 START\n360-365 UP+DIAG\n").unwrap();

    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "405",
        "--script",
        script.to_str().unwrap(),
        "--record-input",
        input_log.to_str().unwrap(),
        "--screenshot",
        rec_shot.to_str().unwrap(),
        "--audio-dump",
        rec_wav.to_str().unwrap(),
        "--audio-log",
        rec_audio.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let lines: Vec<String> = fs::read_to_string(&input_log)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(lines.len(), 405, "每帧应写一行输入记录");
    assert_eq!(
        lines[0],
        "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":1,\"pad2\":0,\"diagonal_aim\":false}"
    );
    assert_eq!(
        lines[309],
        "{\"frame\":310,\"lag\":false,\"reset\":null,\"pad1\":16,\"pad2\":0,\"diagonal_aim\":false}"
    );
    assert_eq!(
        lines[359],
        "{\"frame\":360,\"lag\":false,\"reset\":null,\"pad1\":8,\"pad2\":0,\"diagonal_aim\":true}"
    );

    // 回放不显式给 --frames 时按日志长度运行，并复现与实时运行逐字节相同的输出。
    let rep_shot = dir.join("rep.png");
    let rep_wav = dir.join("rep.wav");
    let rep_audio = dir.join("rep.audio.jsonl");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        input_log.to_str().unwrap(),
        "--screenshot",
        rep_shot.to_str().unwrap(),
        "--audio-dump",
        rep_wav.to_str().unwrap(),
        "--audio-log",
        rep_audio.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        fs::read_to_string(&rep_audio).unwrap().lines().count(),
        405,
        "回放帧数应取自输入日志长度"
    );
    assert_eq!(
        fs::read(&rep_shot).unwrap(),
        fs::read(&rec_shot).unwrap(),
        "截图应逐字节一致"
    );
    assert_eq!(
        fs::read(&rep_wav).unwrap(),
        fs::read(&rec_wav).unwrap(),
        "音频应逐字节一致"
    );
    assert_eq!(
        fs::read_to_string(&rep_audio).unwrap(),
        fs::read_to_string(&rec_audio).unwrap(),
        "音频日志应逐字节一致"
    );

    // 显式 --frames 小于日志长度时只回放前缀。
    let short_audio = dir.join("short.audio.jsonl");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "10",
        "--replay-input",
        input_log.to_str().unwrap(),
        "--audio-log",
        short_audio.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read_to_string(&short_audio).unwrap().lines().count(), 10);

    // --frames 超过日志长度应拒绝。
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "406",
        "--replay-input",
        input_log.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("超过输入日志长度"), "stderr={stderr}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_record_input_preserves_lag_and_reset_frames() {
    let dir = temp_dir("input-lag-reset");
    let sched = dir.join("demo.sched");
    let input_log = dir.join("inputs.jsonl");
    let rec_audio = dir.join("rec.audio.jsonl");
    fs::write(&sched, "name demo\nframes 10\njoy 1 01\ncmd 3 01\nlag 4\n").unwrap();

    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--tas-sched",
        sched.to_str().unwrap(),
        "--record-input",
        input_log.to_str().unwrap(),
        "--audio-log",
        rec_audio.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let lines: Vec<String> = fs::read_to_string(&input_log)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(lines.len(), 10);
    assert_eq!(
        lines[0],
        "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":1,\"pad2\":0,\"diagonal_aim\":false}"
    );
    assert_eq!(
        lines[2],
        "{\"frame\":3,\"lag\":false,\"reset\":\"soft\",\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}"
    );
    assert_eq!(
        lines[3],
        "{\"frame\":4,\"lag\":true,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}"
    );

    let rep_audio = dir.join("rep.audio.jsonl");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        input_log.to_str().unwrap(),
        "--audio-log",
        rep_audio.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        fs::read_to_string(&rep_audio).unwrap(),
        fs::read_to_string(&rec_audio).unwrap(),
        "含 reset/lag 的日志回放应与录制运行音频日志一致"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_replay_reset_and_diagonal_aim_are_observable() {
    let dir = temp_dir("input-observable");

    // 1) 中途软复位必须可观测（标题期复位无差异，不能证明回放分支生效）。
    let sched = dir.join("reset.sched");
    fs::write(
        &sched,
        "name reset\nframes 450\njoy 310 10\njoy 312 0\njoy 350 10\njoy 352 0\ncmd 400 01\n",
    )
    .unwrap();
    let log = dir.join("reset.jsonl");
    let rec_audio = dir.join("rec.audio.jsonl");
    let rec_shot = dir.join("rec.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--tas-sched",
        sched.to_str().unwrap(),
        "--record-input",
        log.to_str().unwrap(),
        "--audio-log",
        rec_audio.to_str().unwrap(),
        "--screenshot",
        rec_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let log_text = fs::read_to_string(&log).unwrap();
    assert!(
        log_text.lines().nth(399).unwrap().contains("\"reset\":\"soft\""),
        "frame 400 must record soft reset"
    );

    let rep_audio = dir.join("rep.audio.jsonl");
    let rep_shot = dir.join("rep.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
        "--audio-log",
        rep_audio.to_str().unwrap(),
        "--screenshot",
        rep_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read(&rep_shot).unwrap(), fs::read(&rec_shot).unwrap());
    assert_eq!(
        fs::read_to_string(&rep_audio).unwrap(),
        fs::read_to_string(&rec_audio).unwrap()
    );

    let log_no_reset = dir.join("reset-no-reset.jsonl");
    let modified: Vec<String> = log_text
        .lines()
        .map(|line| {
            if line.contains("\"frame\":400,") {
                line.replace("\"reset\":\"soft\"", "\"reset\":null")
            } else {
                line.to_string()
            }
        })
        .collect();
    fs::write(&log_no_reset, modified.join("\n") + "\n").unwrap();
    let no_reset_audio = dir.join("no-reset.audio.jsonl");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        log_no_reset.to_str().unwrap(),
        "--audio-log",
        no_reset_audio.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(
        fs::read_to_string(&no_reset_audio).unwrap(),
        fs::read_to_string(&rec_audio).unwrap(),
        "mid-game reset must be observable in replay output"
    );

    // 2) 过 intro lock 后的对角瞄准必须可观测。
    let script = dir.join("diag.txt");
    fs::write(&script, "1-2 RIGHT\n310-311 START\n350-351 START\n900-950 RIGHT+DIAG\n").unwrap();
    let diag_log = dir.join("diag.jsonl");
    let diag_shot = dir.join("diag.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--frames",
        "950",
        "--script",
        script.to_str().unwrap(),
        "--record-input",
        diag_log.to_str().unwrap(),
        "--screenshot",
        diag_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    let diag_text = fs::read_to_string(&diag_log).unwrap();
    assert!(
        diag_text.lines().nth(899).unwrap().contains("\"diagonal_aim\":true"),
        "frame 900 must record diagonal aim"
    );
    let diag_rep_shot = dir.join("diag-rep.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        diag_log.to_str().unwrap(),
        "--screenshot",
        diag_rep_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(fs::read(&diag_rep_shot).unwrap(), fs::read(&diag_shot).unwrap());

    let diag_no_diag = dir.join("diag-no-diag.jsonl");
    let modified: Vec<String> = diag_text
        .lines()
        .map(|line| line.replace("\"diagonal_aim\":true", "\"diagonal_aim\":false"))
        .collect();
    fs::write(&diag_no_diag, modified.join("\n") + "\n").unwrap();
    let no_diag_shot = dir.join("diag-no-diag.png");
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        diag_no_diag.to_str().unwrap(),
        "--screenshot",
        no_diag_shot.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr={}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(
        fs::read(&no_diag_shot).unwrap(),
        fs::read(&diag_shot).unwrap(),
        "diagonal aim must be observable after intro lock"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn input_log_flags_reject_invalid_combinations_and_bad_logs() {
    let dir = temp_dir("input-reject");
    let log = dir.join("inputs.jsonl");

    for flag in ["--record-input", "--replay-input"] {
        let out = run(&[
            "--content",
            content_bundle().to_str().unwrap(),
            flag,
            log.to_str().unwrap(),
        ]);
        assert_eq!(out.status.code(), Some(2), "flag={flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("--record-input/--replay-input 仅支持 --headless"),
            "flag={flag} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    for flag in ["--record-input", "--replay-input"] {
        let out = run(&["--headless", flag]);
        assert_eq!(out.status.code(), Some(2), "flag={flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("需要一个文件路径"),
            "flag={flag} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        let out = run(&["--headless", flag, ""]);
        assert_eq!(out.status.code(), Some(2), "flag={flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("需要非空文件路径"),
            "flag={flag} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let out = run(&[
        "--headless",
        "--record-input",
        log.to_str().unwrap(),
        "--replay-input",
        log.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("只能二选一"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let script = dir.join("script.txt");
    fs::write(&script, "1-2 START\n").unwrap();
    let out = run(&[
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
        "--script",
        script.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("不能与 --script/--tas-sched 同时使用"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let sched = dir.join("demo.sched");
    fs::write(&sched, "name demo\nframes 2\njoy 1 01\n").unwrap();
    let out = run(&[
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
        "--tas-sched",
        sched.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("不能与 --script/--tas-sched 同时使用"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    for flag in ["--record-input", "--replay-input"] {
        let out = run(&[
            "--headless",
            flag,
            log.to_str().unwrap(),
            "--index-face",
            dir.join("index").to_str().unwrap(),
        ]);
        assert_eq!(out.status.code(), Some(2), "flag={flag}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("不能与 --index-face 同时使用"),
            "flag={flag} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 空日志 / 损坏 JSON / 帧号不连续，均应在读取阶段失败。
    fs::write(&log, " \n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("解析失败") && stderr.contains("输入日志为空"),
        "stderr={stderr}"
    );

    fs::write(&log, "not json\n").unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("解析失败"));

    fs::write(
        &log,
        "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}\n{\"frame\":3,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false}\n",
    )
    .unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("帧号应为 2"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    fs::write(
        &log,
        "{\"frame\":1,\"lag\":false,\"reset\":null,\"pad1\":0,\"pad2\":0,\"diagonal_aim\":false,\"frame\":1}\n",
    )
    .unwrap();
    let out = run(&[
        "--content",
        content_bundle().to_str().unwrap(),
        "--headless",
        "--replay-input",
        log.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("重复字段"),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}
