//! modern-only headless 契约采集二进制（替代 shell modern 路径的参数应用）。

use std::path::{Path, PathBuf};

use game_app::script::{parse_tas_sched, Script};
use game_contract::manifest::{file_sha256, is_hex64, load_scenario, DEFAULT_SCENARIOS_PATH};
use game_contract::observer::ModernObserver;
use game_contract::runner::run_scripted_modern_with_audio;

fn fail(msg: impl AsRef<str>) -> ! {
    eprintln!("{}", msg.as_ref());
    std::process::exit(2);
}

fn main() {
    let mut headless = false;
    let mut content_path: Option<String> = None;
    let mut script_path: Option<String> = None;
    let mut tas_sched_path: Option<String> = None;
    let mut frames: Option<u64> = None;
    let mut audio_dump: Option<String> = None;
    let mut audio_log: Option<String> = None;
    let mut contract_observe: Option<String> = None;
    let mut contract_out: Option<String> = None;
    let mut contract_mapping_version: Option<String> = None;
    let mut contract_build: Option<String> = None;
    let mut contract_scenarios: Option<String> = None;
    let mut contract_shots: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--headless" => headless = true,
            "--content" => match args.next() {
                Some(v) if !v.is_empty() && !v.starts_with('-') => content_path = Some(v),
                _ => fail("--content 需要内容包路径（目录含 content.json 或 .pak）"),
            },
            "--script" => script_path = args.next(),
            "--tas-sched" => tas_sched_path = args.next(),
            "--frames" => {
                frames = match args.next() {
                    Some(v) => match v.parse::<u64>() {
                        Ok(n) if n > 0 => Some(n),
                        _ => fail("--frames 需要正整数"),
                    },
                    None => fail("--frames 缺数值"),
                }
            }
            "--audio-dump" => audio_dump = args.next(),
            "--audio-log" => audio_log = args.next(),
            "--contract-observe" => contract_observe = args.next(),
            "--contract-out" => contract_out = args.next(),
            "--contract-mapping-version" => contract_mapping_version = args.next(),
            "--contract-build" => contract_build = args.next(),
            "--contract-scenarios" => contract_scenarios = args.next(),
            "--contract-shots" => contract_shots = args.next(),
            other => fail(format!("game-contract 未知参数: {other}")),
        }
    }

    if contract_observe.is_some()
        || contract_out.is_some()
        || contract_mapping_version.is_some()
        || contract_build.is_some()
        || contract_scenarios.is_some()
        || contract_shots.is_some()
    {
        if contract_observe.is_none() {
            fail("--contract-out/--contract-mapping-version/--contract-build/--contract-scenarios/--contract-shots 需要 --contract-observe");
        }
        if contract_out.is_none() {
            fail("--contract-observe 需要 --contract-out PATH");
        }
        if script_path.is_none() && tas_sched_path.is_none() {
            fail("--contract-observe 需要 --script 或 --tas-sched 输入调度");
        }
        match contract_mapping_version.as_deref() {
            Some(v) if is_hex64(v) => {}
            Some(v) => fail(format!("--contract-mapping-version 需要 64 位十六进制（收到 {v:?}）")),
            None => fail("--contract-observe 需要 --contract-mapping-version 64hex"),
        }
        if contract_shots.is_some() && contract_out.is_none() {
            fail("--contract-shots 需要 --contract-observe 与 --contract-out");
        }
    }
    let _ = headless;

    if let Some(content) = content_path.as_deref() {
        if let Err(err) = game_app::install_content_pack_from_path(Path::new(content)) {
            fail(format!("[content] 内容包加载失败：{err}"));
        }
        let assets = game_app::installed_content_assets()
            .unwrap_or_else(|| fail("[content] 内容包资产未安装：内容包加载未完成或失败"));
        if !game_render_modern::install_content_assets(&assets) {
            fail("[content] 内容包缺少或损坏 NES 图形/投影资产（id0、id1..=18）");
        }
    }

    if script_path.is_some() && tas_sched_path.is_some() {
        fail("--script 与 --tas-sched 只能二选一（两者都提供逐帧键形）");
    }
    let script = match (&script_path, &tas_sched_path) {
        (Some(p), _) => match std::fs::read_to_string(p) {
            Ok(text) => match Script::parse(&text) {
                Ok(s) => s,
                Err(e) => fail(format!("[script] {p} 解析失败：{e}")),
            },
            Err(e) => fail(format!("[script] 读不到 {p}：{e}")),
        },
        (None, Some(p)) => match std::fs::read_to_string(p) {
            Ok(text) => match parse_tas_sched(&text) {
                Ok((s, n)) => {
                    if frames.is_none() && n > 0 {
                        frames = Some(n);
                    }
                    s
                }
                Err(e) => fail(format!("[tas-sched] {p} 解析失败：{e}")),
            },
            Err(e) => fail(format!("[tas-sched] 读不到 {p}：{e}")),
        },
        (None, None) => Script::default(),
    };
    let frames = frames.unwrap_or(600);

    let (observer, provisions) = match contract_observe.as_deref() {
        None => (None, Vec::new()),
        Some(id) => {
            let out = PathBuf::from(contract_out.clone().unwrap_or_default());
            let mapping_version = contract_mapping_version.clone().unwrap_or_default();
            let scenarios = contract_scenarios.as_deref().unwrap_or(DEFAULT_SCENARIOS_PATH);
            let spec = match load_scenario(Path::new(scenarios), id) {
                Ok(s) => s,
                Err(e) => fail(format!("[contract] 场景加载失败：{e}")),
            };
            let input_sha = match file_sha256(Path::new(&spec.file)) {
                Ok(s) => s,
                Err(e) => fail(format!("[contract] 输入文件哈希失败：{e}")),
            };
            let build = contract_build.clone().unwrap_or_else(|| "unknown".to_string());
            let observer = match ModernObserver::create(
                spec.clone(),
                &mapping_version,
                &build,
                &input_sha,
                &out,
                contract_shots.as_deref().map(Path::new),
            ) {
                Ok(o) => o,
                Err(e) => fail(format!("[contract] 创建观测输出失败：{e}")),
            };
            (Some(observer), spec.provisions)
        }
    };

    match run_scripted_modern_with_audio(
        &script,
        frames,
        &provisions,
        observer,
        audio_dump.as_deref().map(Path::new),
        audio_log.as_deref().map(Path::new),
    ) {
        Ok(n) => println!("game-contract headless (modern): {n} 帧"),
        Err(e) => fail(format!("[contract] 运行/落盘失败：{e}")),
    }
}
