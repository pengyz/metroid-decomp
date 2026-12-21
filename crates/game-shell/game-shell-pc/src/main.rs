//! game-shell-pc 可执行入口（PC 壳主环——win/linux/mac）。
//!
//! 用法：`game-shell-pc [--scale N] [--fps N] [--frames N]`
//! 无窗口验收：`--headless [--script FILE] [--state-out FILE] [--shot-frames 1,100] [--shot-dir DIR]`。
//! 单帧 RAM 注入（只做一次 `write_ram`，用于把已证实的输入条件摆到位）：`--poke 700:0x58=2`。
//! 窗口逐帧输入面观测（#196）：`--input-trace FILE` 落 CSV `frame,joy1,status,routine,room`
//! ——joy1=本帧传给引擎的按键字、status=$0300、routine=$001E；非 headless 路径专用。
//! 启动定位（只摆房号/MapPos/坐标，让引擎自己按载房判据装载；不是 `--poke`）：
//! `--start-room 0x1E [--start-map 19,14] [--start-pos 0x20,0x20] [--start-frame 60]`。
//! 注：重制=Rust 逻辑移植（非模拟器）——**运行不需 ROM**（rom/ 仅验证轨用（BYO-ROM））。

use game_platform::runtime::run_game;

fn main() {
    let mut scale = 2usize;
    let mut fps = 60u32;
    let mut frames: Option<u64> = None;
    let mut headless = false;
    let mut script_path: Option<String> = None;
    // #279：TAS 调度表（`.sched`，与 rust_screenshot --schedule 同格式）直接吃进本壳，
    // 用 `--trace lag --trace-out` 得到 TAS 路径上的逐拍 work 真值。
    let mut tas_sched_path: Option<String> = None;
    let mut state_out: Option<String> = None;
    let mut shot_dir: Option<String> = None;
    let mut shot_frames: Vec<u64> = Vec::new();
    let mut wram_out: Option<String> = None;
    let mut poke_specs: Vec<String> = Vec::new();
    let mut start_room_spec: Option<String> = None;
    // #510：rom 模式（DrawRoom 按对象边界交出）。默认 off。
    let mut room_draw_mode_rom = false;
    let mut start_map_spec: Option<String> = None;
    let mut start_pos_spec: Option<String> = None;
    let mut start_area: Option<u8> = None;
    let mut start_frame: u64 = 60;
    let mut start_pos_frame: Option<u64> = None;
    let mut start_preset_spec: Option<String> = None;
    // #182：可观测面。`--trace lag` 需要配 `--trace-out FILE`；不是环境变量开关
    // （AGENTS.md §3.8 禁 env 钩子），值由命令行显式传入。
    let mut trace_kind: Option<String> = None;
    let mut trace_out: Option<String> = None;
    // #196：窗口（非 headless）逐帧输入面观测。`--input-trace FILE` 落 CSV：
    // frame,joy1,status（joy1=本帧传给引擎的位形，status=$0300 Samus 状态）。
    // 显式参数、非环境变量（AGENTS.md §3.8），不改变游戏行为。
    let mut input_trace: Option<String> = None;
    let mut trace_frames = false;
    let mut present_dirty = false;
    // #204：lag oracle 帧表 sidecar（默认不传=不启用；显式参数，非环境变量）。
    // 校验由本进程做：文件可读、lag_frames 升序、且必须等于编译进二进制的窗口表，
    // 否则退出非零（不静默跳过）。
    let mut lag_oracle_path: Option<String> = None;
    // #234：离线出声与寄存器写流落盘（headless 与 --script 一起用；与窗口实时同合成路径）。
    let mut audio_dump: Option<String> = None;
    let mut audio_log: Option<String> = None;
    // 阶段 0 契约观测导出（WP0.4）：全部显式参数，非环境变量开关（AGENTS.md §3.8）。
    let mut contract_observe: Option<String> = None;
    let mut contract_out: Option<String> = None;
    let mut contract_mapping_version: Option<String> = None;
    let mut contract_build: Option<String> = None;
    let mut contract_scenarios: Option<String> = None;
    let mut contract_shots: Option<String> = None;
    // 阶段 1：内核路径选择（缺省 legacy = 既有旧核心行为，完全不改）。
    let mut kernel = String::from("legacy");
    // 显式记录 legacy 专用落盘参数是否出现（modern 路径显式拒绝，不静默忽略）。
    let mut legacy_arg: Option<&'static str> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--scale" => scale = args.next().and_then(|v| v.parse().ok()).unwrap_or(2),
            "--fps" => fps = args.next().and_then(|v| v.parse().ok()).unwrap_or(60),
            "--frames" => frames = args.next().and_then(|v| v.parse().ok()),
            "--headless" => headless = true,
            "--script" => script_path = args.next(),
            "--tas-sched" => tas_sched_path = args.next(),
            "--state-out" => state_out = args.next(),
            "--shot-dir" => shot_dir = args.next(),
            "--wram-out" => {
                legacy_arg = Some("--wram-out");
                wram_out = args.next();
            }
            "--poke" => poke_specs.push(args.next().unwrap_or_default()),
            "--start-room" => start_room_spec = args.next(),
            "--room-draw-mode" => {
                let v = args.next().unwrap_or_default();
                match v.as_str() {
                    "off" => room_draw_mode_rom = false,
                    "rom" => room_draw_mode_rom = true,
                    other => {
                        eprintln!("--room-draw-mode 只接受 off|rom（收到 {other:?}）");
                        std::process::exit(2);
                    }
                }
            }
            "--start-map" => start_map_spec = args.next(),
            "--start-pos" => start_pos_spec = args.next(),
            "--start-area" => {
                let raw = args.next().unwrap_or_default();
                match raw.trim().parse::<u8>() {
                    Ok(v) if v <= 4 => start_area = Some(v),
                    _ => {
                        eprintln!("--start-area 只接受 0=Brinstar 1=Norfair 2=Kraid 3=Tourian 4=Ridley（收到 {raw:?}）");
                        std::process::exit(2);
                    }
                }
            }
            "--start-preset" => start_preset_spec = args.next(),
            "--trace" => trace_kind = args.next(),
            "--input-trace" => input_trace = args.next(),
            // 【#283】逐帧耗时诊断：p50/p95/p99/最大 + 超预算帧数（只观测，不改行为）。
            "--trace-frames" => trace_frames = true,
            "--present-dirty" => present_dirty = true,
            "--lag-oracle" => lag_oracle_path = args.next(),
            "--trace-out" => trace_out = args.next(),
            "--audio-dump" => audio_dump = args.next(),
            "--audio-log" => audio_log = args.next(),
            "--contract-observe" => contract_observe = args.next(),
            "--contract-out" => contract_out = args.next(),
            "--contract-mapping-version" => contract_mapping_version = args.next(),
            "--contract-build" => contract_build = args.next(),
            "--contract-scenarios" => contract_scenarios = args.next(),
            "--contract-shots" => contract_shots = args.next(),
            "--kernel" => {
                let v = args.next().unwrap_or_default();
                match v.as_str() {
                    "legacy" | "modern" => kernel = v,
                    other => {
                        eprintln!("--kernel 只接受 legacy|modern（收到 {other:?}）");
                        std::process::exit(2);
                    }
                }
            }
            "--start-pos-frame" => {
                start_pos_frame =
                    Some(args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
                        eprintln!("--start-pos-frame 需要正整数帧号");
                        std::process::exit(2);
                    }))
            }
            "--start-frame" => {
                start_frame = args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
                    eprintln!("--start-frame 需要正整数帧号");
                    std::process::exit(2);
                })
            }
            "--shot-frames" => {
                let spec = args.next().unwrap_or_default();
                for part in spec.split(',').filter(|s| !s.trim().is_empty()) {
                    match part.trim().parse::<u64>() {
                        Ok(v) => shot_frames.push(v),
                        Err(_) => {
                            eprintln!("--shot-frames 里有非整数帧号: {part:?}");
                            std::process::exit(2);
                        }
                    }
                }
            }
            "--help" | "-h" => {
                println!("game-shell-pc [--scale N] [--fps N] [--frames N]");
                println!("  --headless --script FILE [--state-out FILE] [--shot-frames a,b] [--shot-dir DIR]
  --headless --tas-sched FILE      # TAS 调度表（rust_screenshot --schedule 同格式）");
                println!(
                    "  --start-room 0x1E [--start-map X,Y] [--start-pos X,Y] [--start-frame N]"
                );
                println!(
                    "  --start-preset bridge-tourian   # 双 Boss 已死+石像已抬+桥房（Room2B）起点"
                );
                println!("  --trace lag --trace-out FILE    # 逐帧工作量计费明细（JSONL，仅 --headless）");
                println!(
                    "  --trace rom --trace-out FILE    # 逐帧 ROM 入口计数 + 六槽 data05（#233）"
                );
                println!("  --trace-frames                 # 逐帧耗时 p50/p95/p99/最大 + 超预算帧数（#283 诊断）");
                println!("  --present-dirty                # 窗口 present 仅在帧内容变化时转换/提交（#536，默认关）");
                println!("  --audio-dump out.wav [--audio-log regs.jsonl]  # 离线出声：APU 合成落 WAV + 逐帧寄存器写流（#234，需 --headless）");
                println!(
                    "  --contract-observe ID --contract-out FILE --contract-mapping-version HEX [--contract-build LABEL] [--contract-scenarios FILE]  # 阶段 0 契约观测导出（需 --headless 与 --script/--tas-sched）"
                );
                println!(
                    "  --kernel legacy|modern           # 内核路径（缺省 legacy；modern=阶段 1 新内核，需 --headless）"
                );
                println!(
                    "  --contract-shots DIR             # 契约检查点截图（仅 --kernel modern + --contract-observe + --contract-out）"
                );
                return;
            }
            other => {
                eprintln!("未知参数: {other}（--help 看用法）");
                std::process::exit(2);
            }
        }
    }

    let audio_out_path: Option<std::path::PathBuf> =
        audio_dump.clone().map(std::path::PathBuf::from);
    let audio_log_path: Option<std::path::PathBuf> =
        audio_log.clone().map(std::path::PathBuf::from);
    // 资产包（ROM 派生数据的唯一载体；见 docs/spec/data-code-separation.md）。
    // 缺包 ⇒ 打印生成命令后退出——绝不静默回落到内置副本。
    if let Err(e) = game_core::pack::init_from_env() {
        eprintln!("[pack] 资产包加载失败：{e}");
        eprintln!("[pack] 生成：cargo run -p pack-tool -- extract --rom \"rom/Metroid (USA).nes\" --out assets/metroid.pack");
        std::process::exit(3);
    }

    let mut driver = game_shell_pc::CoreDriver::new();
    if room_draw_mode_rom {
        driver
            .engine
            .set_room_draw_mode(game_core::world::RoomDrawMode::ObjectBudget(1));
    }
    if let Some(path) = &lag_oracle_path {
        match load_lag_oracle_sidecar(path) {
            Ok(frames) => {
                let compiled = game_core::frame::lag_oracle_table::frames();
                if frames.as_slice() != compiled {
                    eprintln!(
                        "[lag-oracle] {path} 的 lag_frames 与编译进二进制的窗口表不一致\n\
                         文件: {:?}\n二进制: {:?}",
                        frames, compiled
                    );
                    std::process::exit(2);
                }
                driver.enable_lag_oracle();
                eprintln!(
                    "[lag-oracle] 已启用编译期窗口表（{} 帧，来源 {path}）",
                    frames.len()
                );
            }
            Err(e) => {
                eprintln!("[lag-oracle] 读不到/解析失败 {path}：{e}");
                std::process::exit(2);
            }
        }
    }

    // #234：`--audio-dump/--audio-log` 只在无窗口脚本径实现；窗口模式传了却不生效就是
    // 「静默无文件」的假证据，故显式拒绝（与 --trace 同纪律：要么成对生效，要么直接报错）。
    if !headless && (audio_out_path.is_some() || audio_log_path.is_some()) {
        eprintln!("--audio-dump/--audio-log 需要配 --headless --script（离线导出径）");
        std::process::exit(2);
    }
    if contract_observe.is_none()
        && (contract_out.is_some()
            || contract_mapping_version.is_some()
            || contract_build.is_some()
            || contract_scenarios.is_some()
            || contract_shots.is_some())
    {
        eprintln!("--contract-out/--contract-mapping-version/--contract-build/--contract-scenarios/--contract-shots 需要 --contract-observe");
        std::process::exit(2);
    }
    if contract_observe.is_some() && !headless {
        eprintln!("--contract-observe 需要 --headless");
        std::process::exit(2);
    }
    if kernel == "modern" && !headless {
        eprintln!("--kernel modern 需要 --headless");
        std::process::exit(2);
    }
    if contract_shots.is_some()
        && (kernel != "modern" || contract_observe.is_none() || contract_out.is_none())
    {
        eprintln!(
            "--contract-shots 需要 --kernel modern 且同时提供 --contract-observe 与 --contract-out"
        );
        std::process::exit(2);
    }
    // 无窗口验收径：脚本化按键 + 逐帧状态 CSV + 指定帧 PPM（#102 可玩构建回归命令）。
    if headless {
        if script_path.is_some() && tas_sched_path.is_some() {
            eprintln!("--script 与 --tas-sched 只能二选一（两者都提供逐帧键形）");
            std::process::exit(2);
        }
        let script = match (&script_path, &tas_sched_path) {
            (Some(p), _) => match std::fs::read_to_string(p) {
                Ok(text) => match game_shell_pc::script::Script::parse(&text) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("[script] {p} 解析失败：{e}");
                        std::process::exit(2);
                    }
                },
                Err(e) => {
                    eprintln!("[script] 读不到 {p}：{e}");
                    std::process::exit(2);
                }
            },
            (None, Some(p)) => match std::fs::read_to_string(p) {
                Ok(text) => match game_shell_pc::script::parse_tas_sched(&text) {
                    Ok((s, n)) => {
                        if frames.is_none() && n > 0 {
                            frames = Some(n);
                        }
                        println!(
                            "[tas-sched] {p}：{} 个单帧键形，frames={n}",
                            s.windows().len()
                        );
                        s
                    }
                    Err(e) => {
                        eprintln!("[tas-sched] {p} 解析失败：{e}");
                        std::process::exit(2);
                    }
                },
                Err(e) => {
                    eprintln!("[tas-sched] 读不到 {p}：{e}");
                    std::process::exit(2);
                }
            },
            (None, None) => game_shell_pc::script::Script::default(),
        };
        let mut pokes = Vec::new();
        for spec in &poke_specs {
            match game_shell_pc::script::parse_poke(spec) {
                Ok(p) => pokes.push(p),
                Err(e) => {
                    eprintln!("[poke] {spec:?} 解析失败：{e}");
                    std::process::exit(2);
                }
            }
        }
        let parse_pair_opt = |spec: Option<&str>, flag: &str| -> Option<(u8, u8)> {
            match spec {
                None => None,
                Some(p) => match game_shell_pc::script::parse_pair(p) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        eprintln!("[start] {flag} {p:?} 解析失败：{e}");
                        std::process::exit(2);
                    }
                },
            }
        };
        // 预设展开成同一套 StartRoom：预设给的字段优先，显式参数覆盖（便于在预设上调坐标）。
        let preset = match start_preset_spec.as_deref() {
            None => None,
            Some(name) => match game_shell_pc::script::parse_preset(name) {
                Ok(p) => {
                    println!(
                        "[start] 预设 {}：房 {:#04X} MapPos {}/{} 坐标 {:#04X}/{:#04X} area={} fixtures={}",
                        p.name, p.room, p.map.0, p.map.1, p.pos.map(|(x, _)| x).unwrap_or(0xFF), p.pos.map(|(_, y)| y).unwrap_or(0xFF), p.area, p.fixtures.len()
                    );
                    Some(p)
                }
                Err(e) => {
                    eprintln!("[start] {e}");
                    std::process::exit(2);
                }
            },
        };
        let start = if start_room_spec.is_none()
            && start_pos_spec.is_none()
            && start_map_spec.is_none()
            && start_area.is_none()
            && preset.is_none()
        {
            None
        } else {
            let room = match start_room_spec.as_deref() {
                None => preset.map(|p| p.room),
                Some(spec) => match game_shell_pc::script::parse_room(spec) {
                    Ok(r) => Some(r),
                    Err(e) => {
                        eprintln!("[start] {e}");
                        std::process::exit(2);
                    }
                },
            };
            let map = parse_pair_opt(start_map_spec.as_deref(), "--start-map")
                .or_else(|| preset.map(|p| p.map));
            let pos = parse_pair_opt(start_pos_spec.as_deref(), "--start-pos")
                .or_else(|| preset.and_then(|p| p.pos));
            Some(game_shell_pc::script::StartRoom {
                frame: start_frame,
                room,
                map,
                pos,
                area: start_area.or_else(|| preset.map(|p| p.area)),
                pos_frame: start_pos_frame,
                fixtures: preset.map(|p| p.fixtures).unwrap_or(&[]),
                auto_start: true, // 任何 --start-* 都要自己推进开场：没有 START 时引擎停在标题，写态不生效
            })
        };
        // #182：`--trace` 只接受 `lag`；与 `--trace-out` 必须成对出现（缺一个直接报错，
        // 不静默降级——静默会让「以为采到了」变成假证据）。
        let (lag_path, rom_path): (Option<std::path::PathBuf>, Option<std::path::PathBuf>) =
            match trace_kind.as_deref() {
                None => {
                    if trace_out.is_some() {
                        eprintln!("--trace-out 需要配 --trace lag|rom");
                        std::process::exit(2);
                    }
                    (None, None)
                }
                Some("lag") => match trace_out.as_deref() {
                    Some(p) => (Some(std::path::PathBuf::from(p)), None),
                    None => {
                        eprintln!("--trace lag 需要 --trace-out FILE");
                        std::process::exit(2);
                    }
                },
                Some("rom") => match trace_out.as_deref() {
                    Some(p) => (None, Some(std::path::PathBuf::from(p))),
                    None => {
                        eprintln!("--trace rom 需要 --trace-out FILE");
                        std::process::exit(2);
                    }
                },
                Some(other) => {
                    eprintln!("未知 --trace 类型: {other:?}（支持 lag|rom）");
                    std::process::exit(2);
                }
            };
        let n = frames.unwrap_or(600);
        let state_out = state_out.as_deref().map(std::path::Path::new);
        let shot_dir = shot_dir.as_deref().map(std::path::Path::new);
        if kernel == "modern" {
            let legacy_only = !pokes.is_empty()
                || start.is_some()
                || state_out.is_some()
                || shot_dir.is_some()
                || !shot_frames.is_empty()
                || legacy_arg.is_some()
                || lag_oracle_path.is_some()
                || room_draw_mode_rom;
            if legacy_only {
                eprintln!(
                    "--kernel modern 不支持 legacy 专用参数（--poke/--start-*/--state-out/--shot-*/--wram-out/--lag-oracle/--room-draw-mode）"
                );
                std::process::exit(2);
            }
            let (observer, provisions) = match contract_observe.as_deref() {
                None => (None, Vec::new()),
                Some(id) => {
                    if script_path.is_none() && tas_sched_path.is_none() {
                        eprintln!("--contract-observe 需要 --script 或 --tas-sched 输入调度");
                        std::process::exit(2);
                    }
                    let out = match contract_out.as_deref() {
                        Some(p) => p,
                        None => {
                            eprintln!("--contract-observe 需要 --contract-out PATH");
                            std::process::exit(2);
                        }
                    };
                    let mapping_version = match contract_mapping_version.as_deref() {
                        Some(v) if game_shell_pc::contract::is_hex64(v) => v.to_string(),
                        Some(v) => {
                            eprintln!(
                                "--contract-mapping-version 需要 64 位十六进制（收到 {v:?}）"
                            );
                            std::process::exit(2);
                        }
                        None => {
                            eprintln!("--contract-observe 需要 --contract-mapping-version 64hex");
                            std::process::exit(2);
                        }
                    };
                    let scenarios = contract_scenarios
                        .as_deref()
                        .unwrap_or(game_shell_pc::contract::DEFAULT_SCENARIOS_PATH);
                    let spec = match game_shell_pc::contract::load_scenario(
                        std::path::Path::new(scenarios),
                        id,
                    ) {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[contract] 场景加载失败：{e}");
                            std::process::exit(2);
                        }
                    };
                    let input_sha = match game_shell_pc::contract::file_sha256(
                        std::path::Path::new(&spec.file),
                    ) {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[contract] 输入文件哈希失败：{e}");
                            std::process::exit(2);
                        }
                    };
                    let build = contract_build
                        .clone()
                        .unwrap_or_else(|| "unknown".to_string());
                    let provisions = spec.provisions.clone();
                    match game_shell_pc::modern::ModernObserver::create(
                        spec,
                        &mapping_version,
                        &build,
                        &input_sha,
                        std::path::Path::new(out),
                        contract_shots.as_deref().map(std::path::Path::new),
                    ) {
                        Ok(o) => (Some(o), provisions),
                        Err(e) => {
                            eprintln!("[contract] 创建观测输出失败：{e}");
                            std::process::exit(2);
                        }
                    }
                }
            };
            match game_shell_pc::modern::run_scripted_modern_with_audio(
                &script,
                n,
                &provisions,
                observer,
                audio_out_path.as_deref(),
                audio_log_path.as_deref(),
            ) {
                Ok(frames) => {
                    println!("game-shell-pc headless (modern): {frames} 帧");
                }
                Err(e) => {
                    eprintln!("[modern] 运行/落盘失败：{e}");
                    std::process::exit(2);
                }
            }
            return;
        }
        let contract_observer = match contract_observe.as_deref() {
            None => None,
            Some(id) => {
                if script_path.is_none() && tas_sched_path.is_none() {
                    eprintln!("--contract-observe 需要 --script 或 --tas-sched 输入调度");
                    std::process::exit(2);
                }
                let out = match contract_out.as_deref() {
                    Some(p) => p,
                    None => {
                        eprintln!("--contract-observe 需要 --contract-out PATH");
                        std::process::exit(2);
                    }
                };
                let mapping_version = match contract_mapping_version.as_deref() {
                    Some(v) if game_shell_pc::contract::is_hex64(v) => v.to_string(),
                    Some(v) => {
                        eprintln!("--contract-mapping-version 需要 64 位十六进制（收到 {v:?}）");
                        std::process::exit(2);
                    }
                    None => {
                        eprintln!("--contract-observe 需要 --contract-mapping-version 64hex");
                        std::process::exit(2);
                    }
                };
                let scenarios = contract_scenarios
                    .as_deref()
                    .unwrap_or(game_shell_pc::contract::DEFAULT_SCENARIOS_PATH);
                let spec = match game_shell_pc::contract::load_scenario(
                    std::path::Path::new(scenarios),
                    id,
                ) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("[contract] 场景加载失败：{e}");
                        std::process::exit(2);
                    }
                };
                let input_sha =
                    match game_shell_pc::contract::file_sha256(std::path::Path::new(&spec.file)) {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("[contract] 输入文件哈希失败：{e}");
                            std::process::exit(2);
                        }
                    };
                let build = contract_build
                    .clone()
                    .unwrap_or_else(|| "unknown".to_string());
                match game_shell_pc::contract::ContractObserver::create(
                    spec,
                    mapping_version,
                    build,
                    input_sha,
                    std::path::Path::new(out),
                ) {
                    Ok(o) => Some(o),
                    Err(e) => {
                        eprintln!("[contract] 创建观测输出失败：{e}");
                        std::process::exit(2);
                    }
                }
            }
        };
        let mut contract_observer = contract_observer;
        let result = match contract_observer.as_mut() {
            Some(obs) => {
                let mut on_frame =
                    |driver: &mut game_shell_pc::CoreDriver, frame: u32| -> std::io::Result<()> {
                        obs.observe(&mut driver.engine.mem, frame)
                    };
                game_shell_pc::script::run_scripted_observed(
                    &mut driver,
                    &script,
                    n,
                    state_out,
                    &shot_frames,
                    shot_dir,
                    &pokes,
                    start.as_ref(),
                    lag_path.as_deref(),
                    rom_path.as_deref(),
                    audio_out_path.as_deref(),
                    audio_log_path.as_deref(),
                    &mut on_frame,
                )
            }
            None => game_shell_pc::script::run_scripted(
                &mut driver,
                &script,
                n,
                state_out,
                &shot_frames,
                shot_dir,
                &pokes,
                start.as_ref(),
                lag_path.as_deref(),
                rom_path.as_deref(),
                audio_out_path.as_deref(),
                audio_log_path.as_deref(),
            ),
        };
        if let Some(obs) = contract_observer.take() {
            if let Err(e) = obs.finish() {
                eprintln!("[contract] 写入完成失败：{e}");
                std::process::exit(2);
            }
        }
        match result {
            Ok(r) => {
                if let Some(p) = wram_out.as_deref() {
                    let mut text = String::new();
                    for a in 0x6000u16..0x6800 {
                        text.push_str(&format!("{:02X}", driver.engine.debug_view().read_wram(a)));
                        if a % 0x20 == 0x1F {
                            text.push('\n');
                        }
                    }
                    if let Err(e) = std::fs::write(p, text) {
                        eprintln!("[headless] 写 {p} 失败：{e}");
                        std::process::exit(1);
                    }
                }
                println!(
                    "game-shell-pc headless: {} 帧；房间/地图格变化 {} 次：{:?}",
                    r.frames,
                    r.states.len(),
                    r.states
                );
                if let Some(ok) = r.pos {
                    if ok {
                        println!("[start] 坐标已落笔并站稳");
                    } else {
                        eprintln!(
                            "[start] 坐标没有被落成：落笔后 {} 帧内被出生点/物理覆盖或载房一直忙（检查 --start-room/--start-map 是否一致、坐标是否在碰撞体内）",
                            game_shell_pc::script::POS_DEADLINE_FRAMES
                        );
                        std::process::exit(8);
                    }
                }
                if let Some((room, accepted)) = r.start_room {
                    if accepted {
                        println!("[start] 房号 {room:#04X} 已被引擎装载");
                    } else {
                        eprintln!(
                            "[start] 房间号不被接受：引擎在 {} 帧内没有装载 {room:#04X}（检查 --start-frame 是否落在进游戏之后、--start-map 是否与该房号一致）",
                            r.frames
                        );
                        std::process::exit(7);
                    }
                }
            }
            Err(e) => {
                eprintln!("[headless] 运行/落盘失败：{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let mut shell = match game_shell_pc::PcShell::new("Metroid (Rust remake)", scale, fps) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("开窗失败: {e}");
            std::process::exit(1);
        }
    };
    if present_dirty {
        shell.set_present_dirty_only(true);
    }
    // 实时出声：接系统播放器（aplay 读本壳合成的 44.1k mono PCM）。缺设备只提示，
    // 不影响画面/输入/存档；无设备时 `PcAudio` 仍写 PCM 缓冲（离线 WAV 路径不变）。
    match start_live_playback(&mut shell.audio) {
        Some(player) => {
            eprintln!("[audio] 实时播放已启用（{player}, S16_LE/44100/mono）")
        }
        None => eprintln!(
            "[audio] 未找到可用播放器（aplay/paplay/pw-cat），本次静默运行；\
             安装 alsa-utils 或 pipewire-pulse 即可出声"
        ),
    }
    let n = match input_trace.as_deref() {
        None if trace_frames => {
            use game_platform::runtime::GameDriver as _;
            use game_platform::{
                AudioSink as _, FrameClock as _, InputSource as _, PlatformShell as _,
                VideoSink as _,
            };
            use std::time::Instant;
            let mut scratch: Vec<(u16, u8)> = Vec::with_capacity(64);
            let mut times: Vec<u128> = Vec::new();
            let mut n = 0u64;
            let mut steps: Vec<u128> = Vec::new();
            // #529：把一帧拆成 events / input / step(模拟+渲染到 CPU 缓冲) / audio(drain+mix) /
            // present / vsync 等待 六段，逐段给 p50/p95/p99，避免只看总 fps。
            let mut t_events: Vec<u128> = Vec::new();
            let mut t_input: Vec<u128> = Vec::new();
            let mut t_audio: Vec<u128> = Vec::new();
            let mut t_present: Vec<u128> = Vec::new();
            let mut t_wait: Vec<u128> = Vec::new();
            while frames.map_or(true, |m| n < m) {
                let t0 = Instant::now();
                // 与 runtime::run_frame 同序，只把 driver.step 单独计时（vsync 睡眠不混入）。
                if !shell.video().pump_events() {
                    break;
                }
                t_events.push(t0.elapsed().as_micros());
                let i0 = Instant::now();
                let (joy1, joy2) = shell.input().poll();
                t_input.push(i0.elapsed().as_micros());
                let s0 = Instant::now();
                driver.step(joy1.bits, joy2.bits);
                steps.push(s0.elapsed().as_micros());
                scratch.clear();
                driver.drain_apu(&mut scratch);
                let a0 = Instant::now();
                {
                    let audio = shell.audio();
                    for &(a, v) in scratch.iter() {
                        audio.write_reg(a, v);
                    }
                    audio.frame_boundary();
                }
                t_audio.push(a0.elapsed().as_micros());
                let frame = driver.video_frame();
                let p0 = Instant::now();
                shell.video().present(frame);
                t_present.push(p0.elapsed().as_micros());
                let w0 = Instant::now();
                shell.clock().wait_next();
                t_wait.push(w0.elapsed().as_micros());
                times.push(t0.elapsed().as_micros());
                n += 1;
            }
            eprintln!("[perf] events(pump)分布：");
            report_frame_times(&mut t_events);
            eprintln!("[perf] input(poll)分布：");
            report_frame_times(&mut t_input);
            eprintln!("[perf] step(仅模拟+渲染)分布：");
            report_frame_times(&mut steps);
            eprintln!("[perf] audio(drain+mix)分布：");
            report_frame_times(&mut t_audio);
            eprintln!("[perf] present(提交)分布：");
            report_frame_times(&mut t_present);
            eprintln!("[perf] vsync 等待分布：");
            report_frame_times(&mut t_wait);
            eprintln!("[perf] 整帧（含 vsync 等待）：");
            report_frame_times(&mut times);
            n
        }
        None => run_game(&mut driver, &mut shell, frames),
        Some(path) => {
            use game_platform::runtime::run_frame;
            use std::io::Write as _;
            let f = std::fs::File::create(path).unwrap_or_else(|e| {
                eprintln!("[input-trace] 建 {path} 失败：{e}");
                std::process::exit(2);
            });
            let mut out = std::io::BufWriter::new(f);
            let mut scratch: Vec<(u16, u8)> = Vec::with_capacity(64);
            let mut n = 0u64;
            writeln!(out, "frame,joy1,status,routine,room").ok();
            while frames.map_or(true, |m| n < m) {
                if !run_frame(&mut driver, &mut shell, &mut scratch) {
                    break;
                }
                n += 1;
                let joy = driver.engine.debug_view().joy1();
                let status = driver.engine.debug_view().read_ram(0x0300);
                let routine = driver
                    .engine
                    .debug_view()
                    .read_ram(game_core::ram_map::MAIN_ROUTINE);
                let room = driver.engine.debug_view().read_ram(0x0079);
                writeln!(out, "{n},{joy:02X},{status:02X},{routine:02X},{room:02X}").ok();
                // 逐帧落盘：窗口实跑时的观测必须是实时的（否则 BufWriter 每 8KB
                // 才刷一次，排查时看起来像"卡住"）。
                let _ = out.flush();
            }
            out.flush().ok();
            n
        }
    };
    println!("game-shell-pc: {n} 帧后退出");
}

/// #204：读 lag oracle sidecar（纯文件解析，不碰 frame/ 判定语义）。
/// 契约：JSON 内必须有 `movie_sha256` 与 `trace_sha256` 两个 64 位 hex 串、
/// `lag_frames` 为升序整数数组；否则返回错误（调用方 fail-loud 退出非零）。
fn load_lag_oracle_sidecar(path: &str) -> Result<Vec<u32>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    for key in ["movie_sha256", "trace_sha256"] {
        let pat = format!("\"{key}\"");
        let at = text.find(&pat).ok_or(format!("缺字段 {key}"))?;
        let rest = text[at + pat.len()..].trim_start();
        let rest = rest.strip_prefix(':').unwrap_or(rest).trim_start();
        let rest = rest
            .strip_prefix('"')
            .ok_or(format!("字段 {key} 不是字符串"))?;
        let end = rest.find('"').ok_or(format!("字段 {key} 未闭合"))?;
        let v = &rest[..end];
        if v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("字段 {key} 不是 64 位 hex：{v:?}"));
        }
    }
    game_core::frame::lag_oracle_table::sidecar_frames(&text)
        .map_err(|e| format!("lag_frames 非法：{e:?}"))
        .and_then(|f| {
            if f.is_empty() {
                Err("lag_frames 为空".into())
            } else {
                Ok(f)
            }
        })
}

/// 实时播放器回退链（#240）：PulseAudio/PipeWire 会话里默认设备常只经 `paplay` 可见，
/// 而 `aplay` 走 ALSA 默认设备可能落到另一声卡——所以有 Pulse 套接字时先试 `paplay`。
/// 每个候选都复用 `start_live_with` 注入缝（不读环境变量），命中即返回程序名。
fn start_live_playback(audio: &mut game_shell_pc::PcAudio) -> Option<&'static str> {
    // 【#249】低延迟参数：默认 buffer 实测 paplay≈2.5s / aplay≈0.59s；显式收窄到
    // ≤100ms（pactl 缓冲+信宿：paplay 45ms / aplay 92ms，见 findings §延迟表）。
    const APLAY: (&str, &[&str]) = (
        "aplay",
        &[
            "-q", "-t", "raw", "-f", "S16_LE", "-r", "44100", "-c", "1", "-B80000", "-F20000", "-",
        ],
    );
    const PAPLAY: (&str, &[&str]) = (
        "paplay",
        &[
            "--raw",
            "--rate=44100",
            "--channels=1",
            "--format=s16le",
            "--latency-msec=50",
        ],
    );
    const PWCAT: (&str, &[&str]) = (
        "pw-cat",
        &[
            "--playback",
            "--format=s16le",
            "--rate=44100",
            "--channels=1",
            "--latency=50ms",
            "-",
        ],
    );
    let order: [(&str, &[&str]); 3] = if pulse_socket_present() {
        [PAPLAY, APLAY, PWCAT]
    } else {
        [APLAY, PAPLAY, PWCAT]
    };
    for (program, args) in order {
        if audio.start_live_with(program, args) {
            return Some(program);
        }
    }
    None
}

/// 是否已有 PulseAudio/PipeWire 的 per-user 套接字（`/run/user/<uid>/pulse/native`）。
/// 只看文件系统，不读环境变量（AGENTS §3.8）。
/// 【#283】逐帧耗时分布报告（微秒）：p50/p95/p99/最大 + 超 16.7ms 帧数。
fn report_frame_times(times: &mut [u128]) {
    if times.is_empty() {
        eprintln!("[perf] 无帧数据");
        return;
    }
    times.sort_unstable();
    let pick = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    let budget = 16_666u128;
    let over = times.iter().filter(|&&t| t > budget).count();
    let sum: u128 = times.iter().sum();
    eprintln!(
        "[perf] frames={} p50={}us p95={}us p99={}us max={}us over16.7ms={} mean={}us",
        times.len(),
        pick(0.50),
        pick(0.95),
        pick(0.99),
        times[times.len() - 1],
        over,
        sum / times.len() as u128
    );
}

fn pulse_socket_present() -> bool {
    let Ok(entries) = std::fs::read_dir("/run/user") else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry.path().join("pulse/native").exists() || entry.path().join("pulse").is_dir()
    })
}
