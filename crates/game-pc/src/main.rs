//! game-pc —— 现代（Stage B）产品入口：窗口或 headless 运行现代内核。
//!
//! 用法：`game-pc [--content PATH] [--scale N(1..=4)] [--fps N] [--frames N] [--script FILE | --tas-sched FILE] [--borderless] [--topmost]`
//!       `game-pc --headless [--content PATH] [--frames N] [--script FILE | --tas-sched FILE] [--audio-dump WAV] [--audio-log JSONL] [--viewport WxH | --widescreen] [--screenshot FILE]`
//!       `game-pc --headless --index-face DIR [--content PATH] [--index-case NAME] [--frames N] [--tas-sched FILE]`
//!       `game-pc [--content PATH]` 加载并安装编译后的内容包（dev bundle 目录或 release `.pak`）；
//!       `--content` 默认自动发现，显式传入时作为覆盖项；内容包资产是产品入口的 NES 图形/投影资产来源（game-render-nes
//!       内部仍保留未安装时的 game-data 测试/过渡回退）。
//!
//! 本入口不接受旧 legacy 专用参数（--poke/--start-*/--kernel/--state-out/--wram-out/
//! --lag-oracle/--room-draw-mode/--shot-* 等；旧 game-oracle 宿主已随 Task 8 退役）；
//! 契约采集用 game-contract。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use game_app::input_log::{parse_input_log, InputRecord, InputReset};
use game_app::script::{parse_tas_sched, ResetCommand, Script};
use game_app::{
    check_slot, crop_visible_rgb, MapOverlay, ModernInput, PauseKeyHints, PauseMenuItem, SaveError, SaveStorage,
    SimSession, ViewportGeometry, NES_VIEWPORT, SAVE_SLOT_COUNT, WIDESCREEN_VIEWPORT,
};
use game_audio_apu::{tone_write_register, Apu};
use game_platform::{AudioSink, FrameClock, InputSource, PlatformShell, VideoSink};
use game_render_modern::{install_content_assets, ModernRenderer, ModernSceneProjection};
use game_render_nes::present::NesRenderer;
use game_shell_pc::{CompiledInputBindings, InputConfig, PcShell, PcWindowOptions, UiSettings};

const DEFAULT_SCALE: usize = 2;
const DEFAULT_FPS: u32 = 60;
const DEFAULT_HEADLESS_FRAMES: u64 = 60;

fn usage() -> &'static str {
    "用法: game-pc [--content PATH] [--scale N] [--fps N] [--frames N] [--script FILE | --tas-sched FILE]\n\
     \x20     [--viewport 256x224|384x224 | --widescreen] [--borderless] [--topmost]\n\
     \x20     game-pc --headless [--content PATH] [--frames N] [--script FILE | --tas-sched FILE] [--audio-dump WAV] [--audio-log JSONL] [--viewport WxH | --widescreen] [--screenshot FILE] [--record-dir DIR [--record-every N]]\n\
     \x20     game-pc --headless --index-face DIR [--content PATH] [--index-case NAME] [--frames N] [--tas-sched FILE]\n\
     --content PATH 可选覆盖：加载 dev bundle 目录或 release .pak；默认自动查找 exe 旁/安装数据目录/cwd 下的 content.pak、content/content.pak、content/dev、data/dev（含 target/content）。\n\
     现代内核产品入口（Stage B）。窗口模式无需 --headless；headless 默认 60 帧。\n\
     窗口模式支持脚本输入；headless 忽略 --scale/--fps，但 --viewport/--widescreen 与 config.json 的 settings.widescreen 生效（CLI 显式参数优先）。\n\
     --screenshot FILE 仅 headless：在最终帧写出可见视口 PNG（与窗口 F12 相同裁剪；现代默认 384x224，--viewport 256x224 可回到 NES 视口）。\n\
     --record-dir DIR 仅 headless：逐帧/序列截图输出目录（从第 1 帧起每 --record-every N 帧写 DIR/frame-<帧号6位>.png，默认每 1 帧；不能与 --index-face 同用）。\n\
     --record-every N 配合 --record-dir 的采样间隔（正整数，默认 1）。\n\
     --record-input FILE 仅 headless：逐帧记录实际输入到 JSONL（frame/lag/reset/pad1/pad2/diagonal_aim；不能与 --replay-input 或 --index-face 同用）。\n\
     --replay-input FILE 仅 headless：从 JSONL 逐帧回放输入（不能与 --script/--tas-sched/--record-input/--index-face 同用；未指定 --frames 时按日志长度运行）。\n\
     --viewport WxH 指定可见窗口（仅 256x224 或 384x224），--widescreen 等价 384x224；未指定时取 config.json 的 settings.widescreen（现代默认开启，即 384x224），设置菜单 WIDESCREEN 项可运行时切换（窗口重建）并写回配置
     --borderless 无系统边框；--topmost 窗口置顶（仅 Windows/macOS 生效，Linux 忽略；均仅窗口模式）
     （游戏画面从连续世界取邻格房间布局填充扩展的 128 像素；标题/菜单等非游戏画面仍为 NES 原尺寸）；\n\
     逻辑帧缓冲高度恒 240（256x224→256x240 帧缓冲、384x224→384x240 帧缓冲），窗口显示裁剪后的可见窗口。\n\
     --index-face 固定输出 NES 可见窗 256×224（帧缓冲 256×240 的 y=8..=231），仅支持 NES 视口；\n\
     该诊断路径仍使用 NES 保真渲染后端，其余路径默认使用现代渲染后端。\n\
     --map-overlay 强制启用实时小地图与暂停大地图叠加（仅窗口模式；默认值来自 config.json 的
     settings.map_overlay（现代默认开启）；本次强制开启后在设置菜单保存时按有效状态写回；小地图按每区域
     32×32 已探索屏幕格位图显示，并高亮当前屏幕格）。
     现代玩家动作（下蹲/斜向瞄准/空中向下射击）为无条件语义；对角瞄准键：键盘左 Shift 或右 Alt 按住。
     --data-dir DIR 用户数据目录：未显式指定的 --config/--save-dir/--screenshot-dir 默认落在 DIR 下（DIR/config.json、DIR/saves、DIR/screenshots）；显式参数优先。不读 HOME/XDG 环境变量（no-env-hooks 纪律）。
     --save-dir DIR 存档目录（默认 ./saves，受 no-env-hooks 纪律不读 HOME 环境变量）；--save-slot N 存档槽 0..=2（覆盖 config.json 的 settings.save_slot；未指定时取配置值，缺省 0；若随后在设置菜单修改存档槽，将按有效状态写回 settings.save_slot）；
     窗口模式 F5 保存当前游戏内状态、F9 读取（无存档/损坏时提示并保持当前状态）。
     --screenshot-dir DIR 窗口模式 F12 截图 PNG 输出目录（默认 ./screenshots；文件名 screenshot-<帧号>.png，仅窗口模式）。
     --scale N 窗口缩放（1..=4，默认 2 或 config.json settings.scale；覆盖配置并可在设置菜单 SCALE 项循环切换并实时重建窗口）；
     --config PATH 输入配置 JSON（默认 ./config.json；含键位绑定与 settings（map_overlay/hud_text/save_slot/volume/scale/widescreen）；文件不存在时使用默认值）；
     --rebind ACTION=KEY 重绑定一个动作并原子写回配置（可重复；动作 a,b,select,start,up,down,left,right,save,load,map_toggle,diagonal_aim_1,diagonal_aim_2；
     例如 --rebind a=Q --rebind start=Space；键位冲突/未知键会报错且不写文件；Escape 保留为窗口退出键不可重绑定）。
     窗口默认键位：方向键移动、X=A、Z=B、Enter=Start（暂停）、RightShift=Select、Esc 退出。
     --index-face DIR 把每帧调色板索引面（256×224，NES 颜色索引 p 面）写入 DIR/<case>.p + <case>.meta.json\n\
     （face 号 = 该帧处理后的 tick+1，即 FCEUX 像素帧编号；surface_from=2、surface_to=frames+1），\n\
     供 tools/title_intro_diff.py 与 FCEUX 逐帧对拍；仅 --headless 支持。\n\
     不支持 legacy 参数（--poke/--start-*/--kernel 等）。\n\
     注：运行不需 ROM（资产包已编译导入）；rom/ 仅验证轨使用。"
}

fn fail(msg: impl AsRef<str>) -> ! {
    eprintln!("{}", msg.as_ref());
    std::process::exit(2);
}

fn area_renderer(area: u8) -> io::Result<ModernRenderer> {
    let assets = game_app::installed_content_assets()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "现代渲染器初始化失败（内容包资产未安装）"))?;
    ModernRenderer::for_area_with_assets(&assets, area).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "现代渲染器初始化失败（内容包缺少 NES 图形资产）",
        )
    })
}

fn create_session() -> io::Result<SimSession> {
    install_nes_content_assets()?;
    let renderer = area_renderer(0)?;
    SimSession::new(
        Box::new(renderer),
        Box::new(ModernSceneProjection::new()),
        Box::new(Apu::new()),
    )
    .ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "modern Sim 初始化失败（起始房间内容/资产包未就绪）",
        )
    })
}

fn install_nes_content_assets() -> io::Result<()> {
    let assets = game_app::installed_content_assets()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "内容包资产未安装"))?;
    if install_content_assets(&assets) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "内容包缺少或损坏 NES 图形/投影资产（id0、id1..=18）",
        ))
    }
}

/// `--index-face` 诊断专用：NES 调色板索引面仍由保真后端提供。
fn create_session_nes() -> io::Result<SimSession> {
    install_nes_content_assets()?;
    let renderer = NesRenderer::new()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "NES 诊断渲染器初始化失败（资产未就绪）"))?;
    SimSession::new(
        Box::new(renderer),
        Box::new(ModernSceneProjection::new()),
        Box::new(Apu::new()),
    )
    .ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "NES 诊断会话初始化失败（起始房间内容/资产包未就绪）",
        )
    })
}

struct CliArgs {
    headless: bool,
    scale: usize,
    scale_explicit: bool,
    fps: u32,
    frames: Option<u64>,
    script_path: Option<String>,
    tas_sched_path: Option<String>,
    audio_dump: Option<String>,
    audio_log: Option<String>,
    screenshot: Option<String>,
    record_dir: Option<std::path::PathBuf>,
    record_every: u64,
    record_input: Option<std::path::PathBuf>,
    replay_input: Option<std::path::PathBuf>,
    index_face: Option<String>,
    index_case: String,
    viewport: Option<ViewportGeometry>,
    map_overlay: MapOverlay,
    content: Option<std::path::PathBuf>,
    save_dir: std::path::PathBuf,
    save_slot: Option<u8>,
    screenshot_dir: std::path::PathBuf,
    config: std::path::PathBuf,
    rebinds: Vec<String>,
    borderless: bool,
    topmost: bool,
}

fn parse_args() -> CliArgs {
    parse_args_from(std::env::args().skip(1))
}

fn parse_args_from(mut args: impl Iterator<Item = String>) -> CliArgs {
    let mut headless = false;
    let mut scale = DEFAULT_SCALE;
    let mut scale_explicit = false;
    let mut fps = DEFAULT_FPS;
    let mut frames: Option<u64> = None;
    let mut script_path = None;
    let mut tas_sched_path = None;
    let mut audio_dump = None;
    let mut audio_log = None;
    let mut screenshot = None;
    let mut record_dir: Option<std::path::PathBuf> = None;
    let mut record_every: u64 = 1;
    let mut record_every_explicit = false;
    let mut record_input: Option<std::path::PathBuf> = None;
    let mut replay_input: Option<std::path::PathBuf> = None;
    let mut index_face = None;
    let mut index_case = String::from("modern");
    let mut viewport: Option<ViewportGeometry> = None;
    let mut widescreen = false;
    let mut map_overlay = MapOverlay::default();
    let mut content: Option<std::path::PathBuf> = None;
    let mut data_dir: Option<std::path::PathBuf> = None;
    let mut save_dir = std::path::PathBuf::from("saves");
    let mut save_dir_explicit = false;
    let mut save_slot: Option<u8> = None;
    let mut screenshot_dir = std::path::PathBuf::from("screenshots");
    let mut screenshot_dir_explicit = false;
    let mut config = std::path::PathBuf::from("config.json");
    let mut config_explicit = false;
    let mut rebinds: Vec<String> = Vec::new();
    let mut borderless = false;
    let mut topmost = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            "--headless" => headless = true,
            "--scale" => {
                scale = match args.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n)
                        if (usize::from(game_app::ui::SCALE_MIN)..=usize::from(game_app::ui::SCALE_MAX))
                            .contains(&n) =>
                    {
                        n
                    }
                    _ => fail(format!(
                        "--scale 需要 {}..={} 的整数",
                        game_app::ui::SCALE_MIN,
                        game_app::ui::SCALE_MAX
                    )),
                };
                scale_explicit = true;
            }
            "--fps" => {
                fps = match args.next().and_then(|v| v.parse::<u32>().ok()) {
                    Some(n) if n > 0 => n,
                    _ => fail("--fps 需要正整数"),
                }
            }
            "--frames" => {
                frames = match args.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) if n > 0 => Some(n),
                    _ => fail("--frames 需要正整数"),
                }
            }
            "--script" => {
                script_path = Some(args.next().unwrap_or_else(|| fail("--script 需要一个值")));
            }
            "--tas-sched" => {
                tas_sched_path = Some(args.next().unwrap_or_else(|| fail("--tas-sched 需要一个值")));
            }
            "--audio-dump" => {
                audio_dump = Some(args.next().unwrap_or_else(|| fail("--audio-dump 需要一个值")));
            }
            "--audio-log" => {
                audio_log = Some(args.next().unwrap_or_else(|| fail("--audio-log 需要一个值")));
            }
            "--screenshot" => {
                screenshot = Some(args.next().unwrap_or_else(|| fail("--screenshot 需要一个文件路径")));
            }
            "--record-dir" => {
                let value = args.next().unwrap_or_else(|| fail("--record-dir 需要一个目录"));
                if value.is_empty() {
                    fail("--record-dir 需要非空目录");
                }
                record_dir = Some(std::path::PathBuf::from(value));
            }
            "--record-every" => {
                record_every = match args.next().and_then(|v| v.parse::<u64>().ok()) {
                    Some(n) if n > 0 => n,
                    _ => fail("--record-every 需要正整数"),
                };
                record_every_explicit = true;
            }
            "--record-input" => {
                let value = args.next().unwrap_or_else(|| fail("--record-input 需要一个文件路径"));
                if value.is_empty() {
                    fail("--record-input 需要非空文件路径");
                }
                record_input = Some(std::path::PathBuf::from(value));
            }
            "--replay-input" => {
                let value = args.next().unwrap_or_else(|| fail("--replay-input 需要一个文件路径"));
                if value.is_empty() {
                    fail("--replay-input 需要非空文件路径");
                }
                replay_input = Some(std::path::PathBuf::from(value));
            }
            "--viewport" => {
                let value = args.next().unwrap_or_else(|| fail("--viewport 需要一个值，如 256x224"));
                match parse_viewport_arg(&value) {
                    Ok(geometry) => viewport = Some(geometry),
                    Err(msg) => fail(msg),
                }
            }
            "--widescreen" => {
                widescreen = true;
            }
            "--map-overlay" => {
                map_overlay.enabled = true;
            }
            "--content" => {
                content = Some(std::path::PathBuf::from(
                    args.next()
                        .unwrap_or_else(|| fail("--content 需要一个目录或 .pak 文件")),
                ));
            }
            "--data-dir" => {
                let value = args.next().unwrap_or_else(|| fail("--data-dir 需要一个目录"));
                if value.is_empty() {
                    fail("--data-dir 需要非空目录");
                }
                data_dir = Some(std::path::PathBuf::from(value));
            }
            "--save-dir" => {
                save_dir = std::path::PathBuf::from(args.next().unwrap_or_else(|| fail("--save-dir 需要一个目录")));
                save_dir_explicit = true;
            }
            "--save-slot" => {
                save_slot = Some(match args.next().and_then(|v| v.parse::<u8>().ok()) {
                    Some(n) if n < SAVE_SLOT_COUNT => n,
                    _ => fail(format!("--save-slot 需要 0..={}", SAVE_SLOT_COUNT - 1)),
                });
            }
            "--screenshot-dir" => {
                screenshot_dir =
                    std::path::PathBuf::from(args.next().unwrap_or_else(|| fail("--screenshot-dir 需要一个目录")));
                screenshot_dir_explicit = true;
            }
            "--config" => {
                config = std::path::PathBuf::from(args.next().unwrap_or_else(|| fail("--config 需要一个配置文件路径")));
                config_explicit = true;
            }
            "--rebind" => {
                rebinds.push(args.next().unwrap_or_else(|| fail("--rebind 需要 ACTION=KEY")));
            }
            "--borderless" => borderless = true,
            "--topmost" => topmost = true,
            "--index-face" => {
                index_face = Some(args.next().unwrap_or_else(|| fail("--index-face 需要一个目录")));
            }
            "--index-case" => {
                index_case = args.next().unwrap_or_else(|| fail("--index-case 需要一个名字"));
                if index_case.is_empty()
                    || !index_case
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                    || index_case == "."
                    || index_case == ".."
                {
                    fail("--index-case 只接受文件名安全字符（字母/数字/._-）");
                }
            }
            other => fail(format!(
                "game-pc 未知/不支持的参数: {other}（契约采集请用 game-contract）"
            )),
        }
    }
    if script_path.is_some() && tas_sched_path.is_some() {
        fail("--script 与 --tas-sched 只能二选一");
    }
    if (audio_dump.is_some() || audio_log.is_some()) && !headless {
        fail("--audio-dump/--audio-log 仅支持 --headless（窗口模式请用实时音频）");
    }
    if screenshot.is_some() && !headless {
        fail("--screenshot 仅支持 --headless（窗口模式 F12 截图请用 --screenshot-dir）");
    }
    if record_dir.is_some() && !headless {
        fail("--record-dir 仅支持 --headless（窗口模式 F12 截图请用 --screenshot-dir）");
    }
    if record_every_explicit && record_dir.is_none() {
        fail("--record-every 需要配合 --record-dir");
    }
    if record_dir.is_some() && index_face.is_some() {
        fail("--record-dir 不能与 --index-face 同时使用");
    }
    if (record_input.is_some() || replay_input.is_some()) && !headless {
        fail("--record-input/--replay-input 仅支持 --headless");
    }
    if record_input.is_some() && replay_input.is_some() {
        fail("--record-input 与 --replay-input 只能二选一");
    }
    if replay_input.is_some() && (script_path.is_some() || tas_sched_path.is_some()) {
        fail("--replay-input 不能与 --script/--tas-sched 同时使用");
    }
    if (record_input.is_some() || replay_input.is_some()) && index_face.is_some() {
        fail("--record-input/--replay-input 不能与 --index-face 同时使用");
    }
    if index_face.is_some() && !headless {
        fail("--index-face 仅支持 --headless");
    }
    if map_overlay.enabled && headless {
        fail("--map-overlay 仅支持窗口模式（headless 没有 RGB 可见帧）");
    }
    if (borderless || topmost) && headless {
        fail("--borderless/--topmost 仅支持窗口模式");
    }
    if screenshot_dir_explicit && headless {
        fail("--screenshot-dir 仅支持窗口模式（F12 截图需要可见窗口）");
    }
    if index_face.is_none() && index_case != "modern" {
        fail("--index-case 需要配合 --index-face 使用");
    }
    if viewport.is_some() && widescreen {
        fail("--viewport 与 --widescreen 只能二选一");
    }
    let viewport = if widescreen {
        Some(WIDESCREEN_VIEWPORT)
    } else {
        viewport
    };
    if let Some(base) = &data_dir {
        if !config_explicit {
            config = base.join("config.json");
        }
        if !save_dir_explicit {
            save_dir = base.join("saves");
        }
        if !screenshot_dir_explicit {
            screenshot_dir = base.join("screenshots");
        }
    }
    CliArgs {
        headless,
        scale,
        scale_explicit,
        fps,
        frames,
        script_path,
        tas_sched_path,
        audio_dump,
        audio_log,
        screenshot,
        record_dir,
        record_every,
        record_input,
        replay_input,
        index_face,
        index_case,
        viewport,
        map_overlay,
        content,
        save_dir,
        save_slot,
        screenshot_dir,
        config,
        rebinds,
        borderless,
        topmost,
    }
}

/// 解析并应用 `--rebind ACTION=KEY` 列表；任一失败返回错误且不保存。
fn apply_rebinds(config: &mut InputConfig, rebinds: &[String]) -> Result<(), String> {
    for spec in rebinds {
        let Some((action, key)) = spec.split_once('=') else {
            return Err(format!("--rebind 需要 ACTION=KEY 形式，得到 {spec:?}"));
        };
        config.rebind(action, key)?;
    }
    Ok(())
}

fn window_options(borderless: bool, topmost: bool) -> PcWindowOptions {
    PcWindowOptions { borderless, topmost }
}

fn parse_viewport_arg(value: &str) -> Result<ViewportGeometry, String> {
    match ViewportGeometry::parse(value) {
        Some(geometry) if geometry == NES_VIEWPORT || geometry == WIDESCREEN_VIEWPORT => Ok(geometry),
        _ => Err("--viewport 仅支持 256x224 或 384x224".to_string()),
    }
}

fn parse_script(
    script_path: &Option<String>,
    tas_path: &Option<String>,
    frames: &mut Option<u64>,
) -> io::Result<Script> {
    match (script_path, tas_path) {
        (Some(p), _) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| io::Error::new(e.kind(), format!("[script] 读不到 {p}：{e}")))?;
            Script::parse(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, format!("[script] {p} 解析失败：{e}")))
        }
        (None, Some(p)) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| io::Error::new(e.kind(), format!("[tas-sched] 读不到 {p}：{e}")))?;
            let (script, n) = parse_tas_sched(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, format!("[tas-sched] {p} 解析失败：{e}")))?;
            if frames.is_none() && n > 0 {
                *frames = Some(n);
            }
            Ok(script)
        }
        (None, None) => Ok(Script::default()),
    }
}

fn write_audio_log_line(sink: &mut BufWriter<File>, frame: u64, session: &SimSession) -> io::Result<()> {
    let writes = session.last_sound_writes();
    let items: Vec<String> = writes
        .iter()
        .map(|w| {
            let (addr, value) = tone_write_register(*w);
            format!("[\"{addr:#06X}\",{value}]")
        })
        .collect();
    let events: Vec<String> = session
        .last_audio_events()
        .iter()
        .map(game_app::audio_log::audio_event_json)
        .collect();
    writeln!(
        sink,
        "{{\"frame\":{frame},\"writes\":[{}],\"events\":[{}]}}",
        items.join(","),
        events.join(",")
    )
}

fn write_wav(path: &Path, pcm: &[i16]) -> io::Result<()> {
    let mut f = BufWriter::new(File::create(path)?);
    let data_len = (pcm.len() * 2) as u32;
    let rate = game_shell_pc::SAMPLE_RATE;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 2).to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for s in pcm {
        f.write_all(&s.to_le_bytes())?;
    }
    f.flush()
}

/// 按音量档位（0..=VOLUME_MAX）缩放 PCM：最高档=100%，0=静音（整数截断）。
/// 档位上限来自 `game_app::ui::VOLUME_MAX`（与配置/UI/会话共享，由跨 crate 测试守护）。
fn scale_pcm(samples: &mut [i16], volume: u8) {
    let max = i32::from(game_app::ui::VOLUME_MAX);
    let gain = i32::from(volume.min(game_app::ui::VOLUME_MAX));
    if gain == max {
        return;
    }
    for sample in samples {
        *sample = (i32::from(*sample) * gain / max) as i16;
    }
}

fn run_headless(
    frames: Option<u64>,
    script_path: Option<String>,
    tas_path: Option<String>,
    audio_dump: Option<String>,
    audio_log: Option<String>,
    screenshot: Option<String>,
    record_dir: Option<std::path::PathBuf>,
    record_every: u64,
    record_input: Option<std::path::PathBuf>,
    replay_input: Option<std::path::PathBuf>,
    index_face: Option<String>,
    index_case: &str,
    viewport: ViewportGeometry,
    volume: u8,
) -> io::Result<()> {
    let mut n = frames;
    let replay_records = if let Some(path) = replay_input.as_deref() {
        let text = std::fs::read_to_string(path)
            .map_err(|e| io::Error::new(e.kind(), format!("[replay-input] 读不到 {}：{e}", path.display())))?;
        let records = parse_input_log(&text).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("[replay-input] {} 解析失败：{e}", path.display()),
            )
        })?;
        if let Some(limit) = n {
            if limit > records.len() as u64 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("[replay-input] --frames {limit} 超过输入日志长度 {}", records.len()),
                ));
            }
        } else {
            n = Some(records.len() as u64);
        }
        Some(records)
    } else {
        None
    };
    let script = if replay_records.is_some() {
        Script::default()
    } else {
        parse_script(&script_path, &tas_path, &mut n)?
    };
    let n = n.unwrap_or(DEFAULT_HEADLESS_FRAMES);
    let mut session = if index_face.is_some() {
        create_session_nes()?
    } else {
        create_session()?
    };
    session.set_viewport(viewport);
    session.set_volume(volume);
    let mut pcm: Vec<i16> = Vec::new();
    let mut samples = Vec::new();
    let mut log_sink = match audio_log.as_deref() {
        Some(p) => Some(BufWriter::new(File::create(p)?)),
        None => None,
    };
    let mut input_sink = match record_input.as_deref() {
        Some(p) => Some(BufWriter::new(File::create(p)?)),
        None => None,
    };
    let mut index_dir: Option<std::path::PathBuf> = None;
    let mut index_raw: Vec<u8> = Vec::new();
    if let Some(p) = index_face.as_deref() {
        let dir = Path::new(p).to_path_buf();
        std::fs::create_dir_all(&dir)?;
        index_dir = Some(dir);
    }
    for frame in 1..=n {
        if let Some(records) = replay_records.as_deref() {
            let record = &records[(frame - 1) as usize];
            if let Some(reset) = record.reset {
                match reset {
                    InputReset::Soft => session.sim_mut().reset_soft(),
                    InputReset::PowerOn => session.sim_mut().reset_power_on(),
                }
            }
            if record.lag {
                session.lag_frame();
            } else {
                session.set_modern_input(ModernInput {
                    diagonal_aim: record.diagonal_aim,
                });
                let _ = session.step_pad(record.pad1, record.pad2);
            }
        } else {
            let reset = script.reset_at(frame);
            match reset {
                Some(ResetCommand::Soft) => session.sim_mut().reset_soft(),
                Some(ResetCommand::PowerOn) => session.sim_mut().reset_power_on(),
                None => {}
            }
            let lag = script.is_lag(frame);
            let modern_input = script.modern_input_at(frame);
            let (p1, p2) = script.pads_at(frame);
            if lag {
                session.lag_frame();
            } else {
                session.set_modern_input(modern_input);
                let _ = session.step_pad(p1.bits, p2.bits);
            }
            if let Some(sink) = input_sink.as_mut() {
                let record = InputRecord {
                    frame,
                    lag,
                    reset: reset.map(InputReset::from_command),
                    pad1: p1.bits,
                    pad2: p2.bits,
                    diagonal_aim: modern_input.diagonal_aim,
                };
                writeln!(sink, "{}", record.to_json_line())?;
            }
        }
        if let Some(sink) = log_sink.as_mut() {
            write_audio_log_line(sink, frame, &session)?;
        }
        session.take_audio(&mut samples);
        if audio_dump.is_some() {
            scale_pcm(&mut samples, session.volume());
            pcm.extend_from_slice(&samples);
        }
        samples.clear();
        if index_dir.is_some() {
            // 像素帧 face = 该帧处理后的 tick+1（FCEUX 在下一帧 NMI 才 flush 本帧
            // 写入的调色板/OAM/VRAM 缓冲；见 findings/title-intro-baseline.md §6）。
            let Some(index_px) = session.render_index() else {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "--index-face：当前渲染器不支持调色板索引面",
                ));
            };
            let start = 8usize * 256;
            let end = 231usize * 256 + 256;
            if index_px.len() != 256 * 240 || end > index_px.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "--index-face：索引面尺寸不是 256×240",
                ));
            }
            index_raw.extend_from_slice(&index_px[start..end]);
        }
        if let Some(dir) = record_dir.as_deref() {
            if (frame - 1) % record_every == 0 {
                let rgb = session.render().to_vec();
                let visible = crop_visible_rgb(&rgb, viewport).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "--record-dir：视口裁剪失败（帧缓冲尺寸不匹配）",
                    )
                })?;
                let path = dir.join(format!("frame-{frame:06}.png"));
                write_png_file(
                    &path,
                    &visible,
                    usize::from(viewport.width),
                    usize::from(viewport.height),
                )?;
            }
        }
    }
    if let Some(dir) = record_dir.as_deref() {
        println!("game-pc: 已保存序列截图到 {}", dir.display());
    }
    if let Some(path) = screenshot.as_deref() {
        let rgb = session.render().to_vec();
        let visible = crop_visible_rgb(&rgb, viewport).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "--screenshot：视口裁剪失败（帧缓冲尺寸不匹配）",
            )
        })?;
        write_png_file(
            Path::new(path),
            &visible,
            usize::from(viewport.width),
            usize::from(viewport.height),
        )?;
        println!("game-pc: 已保存截图 {path}");
    }
    if let Some(mut sink) = input_sink {
        sink.flush()?;
    }
    if let Some(mut sink) = log_sink {
        sink.flush()?;
    }
    if let Some(path) = audio_dump.as_deref() {
        write_wav(Path::new(path), &pcm)?;
    }
    if let Some(dir) = index_dir.as_deref() {
        let from = 2u64;
        let to = n + 1;
        std::fs::write(dir.join(format!("{index_case}.p")), &index_raw)?;
        let meta = format!(
            "{{\n  \"schema\": \"modern-index-face-v1\",\n  \"case\": \"{index_case}\",\n  \"frames\": {n},\n  \"surface_from\": {from},\n  \"surface_to\": {to},\n  \"width\": 256,\n  \"height\": 224,\n  \"y_first\": 8\n}}\n"
        );
        std::fs::write(dir.join(format!("{index_case}.meta.json")), meta)?;
        println!(
            "game-pc index-face: {index_case} → {}（face {from}..={to}）",
            dir.display()
        );
    }
    let input_label = if let Some(path) = script_path.as_deref().or(tas_path.as_deref()) {
        format!("{path:?}")
    } else if let Some(path) = replay_input.as_deref() {
        format!("回放 {path:?}")
    } else {
        "None".to_string()
    };
    println!("game-pc headless (modern): {n} 帧；输入{input_label}");
    Ok(())
}

/// 文件系统存档存储：`<dir>/slot-<N>.mdsv`（原始快照字节，不解释载荷）。
struct FileSaveStorage {
    dir: std::path::PathBuf,
}

impl FileSaveStorage {
    fn new(dir: std::path::PathBuf) -> Self {
        Self { dir }
    }

    fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    fn path(&self, slot: u8) -> std::path::PathBuf {
        self.dir.join(format!("slot-{slot}.mdsv"))
    }
}

impl SaveStorage for FileSaveStorage {
    fn load_slot(&mut self, slot: u8) -> Result<Option<Vec<u8>>, SaveError> {
        check_slot(slot)?;
        match std::fs::read(self.path(slot)) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(SaveError::Storage(e.to_string())),
        }
    }

    fn save_slot(&mut self, slot: u8, bytes: &[u8]) -> Result<(), SaveError> {
        check_slot(slot)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| SaveError::Storage(e.to_string()))?;
        let path = self.path(slot);
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes).map_err(|e| SaveError::Storage(e.to_string()))?;
        std::fs::rename(&tmp, &path).map_err(|e| SaveError::Storage(e.to_string()))?;
        Ok(())
    }

    fn list_slots(&mut self) -> Result<Vec<u8>, SaveError> {
        let mut slots = Vec::new();
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(slots),
            Err(e) => return Err(SaveError::Storage(e.to_string())),
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(rest) = name.strip_prefix("slot-").and_then(|n| n.strip_suffix(".mdsv")) else {
                continue;
            };
            if let Ok(slot) = rest.parse::<u8>() {
                if check_slot(slot).is_ok() && format!("slot-{slot}.mdsv") == name {
                    slots.push(slot);
                }
            }
        }
        slots.sort_unstable();
        Ok(slots)
    }

    fn delete_slot(&mut self, slot: u8) -> Result<(), SaveError> {
        check_slot(slot)?;
        match std::fs::remove_file(self.path(slot)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(SaveError::Storage(e.to_string())),
        }
    }
}

fn pause_key_hints(config: &InputConfig) -> PauseKeyHints {
    PauseKeyHints {
        resume: config.bindings.start.clone(),
        save: config.bindings.save.clone(),
        load: config.bindings.load.clone(),
    }
}

fn resolve_save_slot(cli_slot: Option<u8>, config_slot: u8) -> Result<u8, String> {
    let slot = cli_slot.unwrap_or(config_slot);
    if slot >= SAVE_SLOT_COUNT {
        return Err(format!("设置 save_slot={slot} 超出范围 0..={}", SAVE_SLOT_COUNT - 1));
    }
    Ok(slot)
}

/// 解析窗口初始缩放：显式 CLI 值优先，否则使用配置值（两者均已校验 1..=4）。
fn resolve_initial_scale(cli_scale: Option<u8>, config_scale: u8) -> u8 {
    cli_scale.unwrap_or(config_scale)
}

/// 由 CLI 视口与配置宽屏开关得出初始视口（CLI 显式 `--viewport`/`--widescreen` 优先）。
fn resolve_initial_viewport(cli_viewport: Option<ViewportGeometry>, config_widescreen: bool) -> ViewportGeometry {
    cli_viewport.unwrap_or(if config_widescreen {
        WIDESCREEN_VIEWPORT
    } else {
        NES_VIEWPORT
    })
}

/// 由已解析的 CLI 参数与配置档位得出窗口初始缩放（CLI 显式 `--scale` 优先）。
fn initial_scale_from_args(args: &CliArgs, config_scale: u8) -> u8 {
    resolve_initial_scale(args.scale_explicit.then_some(args.scale as u8), config_scale)
}

/// 判断是否需要按会话的新缩放档位重建窗口；相同档位不重建。
fn scale_change(current: u8, desired: u8) -> Option<u8> {
    (desired != current).then_some(desired)
}

/// 窗口实际像素尺寸（视口逻辑尺寸 × 缩放档位，与 `PcShell::with_frame_options` 一致）。
fn window_pixel_size(viewport: ViewportGeometry, scale: u8) -> (usize, usize) {
    (
        usize::from(viewport.width) * usize::from(scale),
        usize::from(viewport.height) * usize::from(scale),
    )
}

fn apply_save_current(session: &mut SimSession, storage: &mut FileSaveStorage) {
    let slot = session.save_slot();
    apply_save(session, storage, slot);
}

fn apply_load_current(session: &mut SimSession, storage: &mut FileSaveStorage) {
    let slot = session.save_slot();
    apply_load(session, storage, slot);
}

fn apply_save(session: &mut SimSession, storage: &mut FileSaveStorage, save_slot: u8) {
    match session.save_to(storage, save_slot) {
        Ok(()) => {
            println!("game-pc: 已保存存档槽 {save_slot} → {}", storage.dir().display());
            session.notify_saved();
        }
        Err(e) => {
            eprintln!("game-pc: 保存失败：{e}");
            session.notify_failed();
        }
    }
}

fn apply_load(session: &mut SimSession, storage: &mut FileSaveStorage, save_slot: u8) {
    match session.load_from(storage, save_slot) {
        Ok(true) => {
            println!("game-pc: 已读取存档槽 {save_slot}");
            session.notify_loaded();
        }
        Ok(false) => {
            eprintln!("game-pc: 存档槽 {save_slot} 不存在");
            session.notify_failed();
        }
        Err(e) => {
            eprintln!("game-pc: 读取失败：{e}");
            session.notify_failed();
        }
    }
}

fn screenshot_path(dir: &Path, step: u64) -> std::path::PathBuf {
    dir.join(format!("screenshot-{step:06}.png"))
}

/// 把 RGB 帧写为 PNG 文件（8-bit RGB；父目录不存在时创建）。
fn write_png_file(path: &Path, rgb: &[u8], width: usize, height: usize) -> io::Result<()> {
    if width == 0 || height == 0 || rgb.len() != width * height * 3 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "截图尺寸与 RGB 缓冲不一致"));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(path)?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let to_io = |e: png::EncodingError| io::Error::new(io::ErrorKind::Other, e);
    let mut writer = encoder.write_header().map_err(to_io)?;
    writer.write_image_data(rgb).map_err(to_io)?;
    writer.finish().map_err(to_io)?;
    Ok(())
}

/// 把当前可见 RGB 帧写为 PNG（8-bit RGB；目录不存在时创建）。
fn write_screenshot(dir: &Path, step: u64, rgb: &[u8], width: usize, height: usize) -> io::Result<std::path::PathBuf> {
    let path = screenshot_path(dir, step);
    write_png_file(&path, rgb, width, height)?;
    Ok(path)
}

/// 把界面开关写入配置；脚本/TAS 模式只取走标志不落盘，保持确定性。
fn persist_settings(
    changed: bool,
    map_overlay: bool,
    hud_text: bool,
    save_slot: u8,
    volume: u8,
    scale: u8,
    widescreen: bool,
    input_config: &mut InputConfig,
    config_path: &Path,
    has_script: bool,
) -> Result<(), String> {
    if !changed || has_script {
        return Ok(());
    }
    input_config.settings = UiSettings {
        map_overlay,
        hud_text,
        save_slot,
        volume,
        scale: scale.clamp(game_app::ui::SCALE_MIN, game_app::ui::SCALE_MAX),
        widescreen,
    };
    input_config.save_atomic(config_path)
}

fn persist_settings_if_changed(
    session: &mut SimSession,
    input_config: &mut InputConfig,
    config_path: &Path,
    has_script: bool,
) -> Result<(), String> {
    let changed = session.take_settings_changed();
    let result = persist_settings(
        changed,
        session.map_overlay_enabled(),
        session.hud_text_enabled(),
        session.save_slot(),
        session.volume(),
        session.scale(),
        session.widescreen(),
        input_config,
        config_path,
        has_script,
    );
    if result.is_err() {
        session.mark_settings_changed();
    }
    result
}

fn run_window(
    scale: u8,
    fps: u32,
    frames: Option<u64>,
    script_path: Option<String>,
    tas_path: Option<String>,
    mut viewport: ViewportGeometry,
    map_overlay: MapOverlay,
    save_dir: std::path::PathBuf,
    save_slot: u8,
    screenshot_dir: std::path::PathBuf,
    bindings: CompiledInputBindings,
    pause_hints: PauseKeyHints,
    borderless: bool,
    topmost: bool,
    config_path: &Path,
    input_config: &mut InputConfig,
) -> io::Result<()> {
    let mut n = frames;
    let script = parse_script(&script_path, &tas_path, &mut n)?;
    let has_script = script_path.is_some() || tas_path.is_some();
    let mut session = create_session()?;
    session.set_viewport(viewport);
    session.set_map_overlay_enabled(map_overlay.enabled || input_config.settings.map_overlay);
    session.set_hud_text_enabled(input_config.settings.hud_text);
    session.set_save_slot(save_slot);
    session.set_volume(input_config.settings.volume);
    session.set_scale(scale);
    session.set_pause_key_hints(pause_hints);
    #[cfg(target_os = "linux")]
    if topmost {
        eprintln!("[window] --topmost 在 Linux/minifb 0.27 下不生效（仅 Windows/macOS 支持）；继续运行");
    }
    let mut current_scale = scale;
    let mut shell = PcShell::with_frame_options(
        "Metroid (modern)",
        usize::from(current_scale),
        fps,
        usize::from(viewport.width),
        usize::from(viewport.height),
        window_options(borderless, topmost),
    )?;
    shell.input().set_bindings(bindings);
    if !shell.audio.start_live() {
        eprintln!("[audio] 未找到实时播放设备（aplay），仅静音运行");
    }
    let mut renderer = area_renderer(0)?;
    let mut renderer_area = 0u8;
    let mut scratch = Vec::new();
    let mut storage = FileSaveStorage::new(save_dir);
    let mut step_count = 0u64;
    loop {
        if let Some(limit) = n {
            if step_count >= limit {
                break;
            }
        }
        if !shell.video().pump_events() {
            break;
        }
        if shell.input().pressed_save() {
            apply_save_current(&mut session, &mut storage);
        }
        if shell.input().pressed_map_toggle() && session.map_overlay_enabled() {
            session.toggle_map();
        }
        if shell.input().pressed_load() {
            apply_load_current(&mut session, &mut storage);
        }
        step_count += 1;
        if has_script && script.is_lag(step_count) {
            // 原版慢帧：状态保持、输入丢弃，仅合成一帧音频并重绘当前画面。
            session.lag_frame();
        } else {
            if has_script {
                match script.reset_at(step_count) {
                    Some(ResetCommand::Soft) => session.sim_mut().reset_soft(),
                    Some(ResetCommand::PowerOn) => session.sim_mut().reset_power_on(),
                    None => {}
                }
            }
            let (j1, j2) = if has_script {
                session.set_modern_input(script.modern_input_at(step_count));
                let (p1, p2) = script.pads_at(step_count);
                (p1.bits, p2.bits)
            } else {
                let diagonal_aim = shell.input().diagonal_aim_held();
                session.set_modern_input(ModernInput { diagonal_aim });
                let (p1, p2) = shell.input().poll();
                (p1.bits, p2.bits)
            };
            let _ = session.step_pad(j1, j2);
        }
        if let Some(action) = session.take_pause_menu_action() {
            // 脚本/TAS 回放必须保持确定性：取走动作但不执行宿主磁盘存档/读档。
            if !has_script {
                match action {
                    PauseMenuItem::Save => apply_save_current(&mut session, &mut storage),
                    PauseMenuItem::Load => apply_load_current(&mut session, &mut storage),
                    PauseMenuItem::Settings => {}
                }
            }
        }
        if let Err(error) = persist_settings_if_changed(&mut session, input_config, config_path, has_script) {
            eprintln!("game-pc: 保存设置失败：{error}");
        }
        let next_scale = scale_change(current_scale, session.scale());
        let next_viewport = session.viewport();
        let viewport_changed = next_viewport != viewport;
        if next_scale.is_some() || viewport_changed {
            if let Some(next_scale) = next_scale {
                current_scale = next_scale;
            }
            if viewport_changed {
                viewport = next_viewport;
            }
            let (window_width, window_height) = window_pixel_size(viewport, current_scale);
            if viewport_changed {
                println!(
                    "game-pc: 宽屏视口 {}（窗口 {}×{}，缩放 {current_scale}x）",
                    if session.widescreen() { "开" } else { "关" },
                    window_width,
                    window_height
                );
            } else {
                println!("game-pc: 窗口缩放 {current_scale}x（{window_width}×{window_height}）");
            }
            shell = PcShell::with_frame_options(
                "Metroid (modern)",
                usize::from(current_scale),
                fps,
                usize::from(viewport.width),
                usize::from(viewport.height),
                window_options(borderless, topmost),
            )?;
            shell.input().set_bindings(bindings);
            if !shell.audio.start_live() {
                eprintln!("[audio] 窗口缩放/视口重建后未找到实时播放设备（aplay），仅静音运行");
            }
        }
        session.take_audio(&mut scratch);
        scale_pcm(&mut scratch, session.volume());
        shell.audio().push_frame(&scratch);
        scratch.clear();
        let area = session.sim().world().area.raw();
        if area != renderer_area {
            renderer = area_renderer(area)?;
            renderer_area = area;
        }
        let frame = session.render_with(&mut renderer);
        let visible = crop_visible_rgb(frame, viewport)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "视口裁剪失败：帧缓冲尺寸不匹配"))?;
        if shell.input().pressed_screenshot() {
            match write_screenshot(
                &screenshot_dir,
                step_count,
                &visible,
                usize::from(viewport.width),
                usize::from(viewport.height),
            ) {
                Ok(path) => println!("game-pc: 已保存截图 {}", path.display()),
                Err(e) => eprintln!("game-pc: 截图失败：{e}"),
            }
        }
        shell.video().present(&visible);
        shell.clock().wait_next();
    }
    println!("game-pc window (modern): {step_count} 帧");
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContentCandidateKind {
    File,
    Directory,
}

fn push_content_candidate(
    candidates: &mut Vec<(PathBuf, ContentCandidateKind)>,
    path: PathBuf,
    kind: ContentCandidateKind,
) {
    if !candidates.iter().any(|(candidate, _)| candidate == &path) {
        candidates.push((path, kind));
    }
}

fn push_content_file(candidates: &mut Vec<(PathBuf, ContentCandidateKind)>, path: PathBuf) {
    push_content_candidate(candidates, path, ContentCandidateKind::File);
}

fn push_content_dir(candidates: &mut Vec<(PathBuf, ContentCandidateKind)>, path: PathBuf) {
    push_content_candidate(candidates, path, ContentCandidateKind::Directory);
}

/// 默认内容包候选：所有 release `.pak` 先于所有 dev bundle，同作用域内按 exe → 父目录 → cwd 排列。
fn content_candidates(exe_dir: Option<&Path>, cwd: Option<&Path>) -> Vec<(PathBuf, ContentCandidateKind)> {
    let mut candidates = Vec::new();

    if let Some(dir) = exe_dir {
        push_content_file(&mut candidates, dir.join("content.pak"));
        push_content_file(&mut candidates, dir.join("content").join("content.pak"));
        push_content_file(&mut candidates, dir.join("data").join("content.pak"));
        if let Some(parent) = dir.parent() {
            push_content_file(&mut candidates, parent.join("content.pak"));
            push_content_file(&mut candidates, parent.join("content").join("content.pak"));
            push_content_file(
                &mut candidates,
                parent.join("share").join("game-pc").join("content.pak"),
            );
        }
    }
    if let Some(dir) = cwd {
        push_content_file(&mut candidates, dir.join("target").join("content").join("content.pak"));
        push_content_file(&mut candidates, dir.join("content.pak"));
        push_content_file(&mut candidates, dir.join("content").join("content.pak"));
        push_content_file(&mut candidates, dir.join("data").join("content.pak"));
    }
    if let Some(dir) = exe_dir {
        push_content_dir(&mut candidates, dir.join("content").join("dev"));
        push_content_dir(&mut candidates, dir.join("data").join("dev"));
        if let Some(parent) = dir.parent() {
            push_content_dir(&mut candidates, parent.join("content").join("dev"));
            push_content_dir(&mut candidates, parent.join("share").join("game-pc").join("dev"));
        }
    }
    if let Some(dir) = cwd {
        push_content_dir(&mut candidates, dir.join("target").join("content").join("dev"));
        push_content_dir(&mut candidates, dir.join("content").join("dev"));
        push_content_dir(&mut candidates, dir.join("data").join("dev"));
    }
    candidates
}

fn resolve_content_path(explicit: Option<&Path>, exe_dir: Option<&Path>, cwd: Option<&Path>) -> Option<PathBuf> {
    explicit.map(Path::to_path_buf).or_else(|| {
        content_candidates(exe_dir, cwd)
            .into_iter()
            .find(|(path, kind)| match kind {
                ContentCandidateKind::File => path.is_file(),
                ContentCandidateKind::Directory => path.is_dir(),
            })
            .map(|(path, _)| path)
    })
}

fn main() {
    let args = parse_args();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf));
    let cwd = std::env::current_dir().ok();
    let Some(path) = resolve_content_path(args.content.as_deref(), exe_dir.as_deref(), cwd.as_deref()) else {
        eprintln!(
            "game-pc: 未找到默认内容包（已查找 exe 旁/安装数据目录/cwd 下的 content.pak、content/content.pak、content/dev、data/dev）；\
             请先构建内容包或显式传入 --content PATH（dev bundle 目录或 release .pak）"
        );
        std::process::exit(1);
    };
    match game_app::install_content_pack_from_path(&path) {
        Ok(pack) => {
            if let Err(e) = install_nes_content_assets() {
                eprintln!("game-pc: {e}");
                std::process::exit(1);
            }
            println!(
                "game-pc: 已安装内容包 {} (rooms={}, schema={})",
                path.display(),
                pack.rooms.len(),
                pack.schema_version
            );
        }
        Err(e) => {
            eprintln!("game-pc: {e}");
            std::process::exit(1);
        }
    }
    let mut input_config = match InputConfig::load_or_default(&args.config) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("game-pc: {error}");
            std::process::exit(1);
        }
    };
    if !args.rebinds.is_empty() {
        if let Err(error) = apply_rebinds(&mut input_config, &args.rebinds) {
            eprintln!("game-pc: {error}");
            std::process::exit(1);
        }
        if let Err(error) = input_config.save_atomic(&args.config) {
            eprintln!("game-pc: {error}");
            std::process::exit(1);
        }
    }
    let cli_scale = args.scale_explicit.then_some(args.scale as u8);
    let initial_scale = initial_scale_from_args(&args, input_config.settings.scale);
    if let Some(scale) = cli_scale {
        input_config.settings.scale = scale;
    }
    let bindings = match input_config.compile() {
        Ok(bindings) => bindings,
        Err(error) => {
            eprintln!("game-pc: 输入配置无效：{error}");
            std::process::exit(1);
        }
    };
    let initial_viewport = if args.index_face.is_some() && args.viewport.is_none() {
        // 索引面诊断固定 NES 256x224；现代默认宽屏不应让该诊断路径失效。
        NES_VIEWPORT
    } else {
        resolve_initial_viewport(args.viewport, input_config.settings.widescreen)
    };
    if let Some(viewport) = args.viewport {
        input_config.settings.widescreen = viewport == WIDESCREEN_VIEWPORT;
    }
    if args.index_face.is_some() && initial_viewport != NES_VIEWPORT {
        fail("--index-face 仅支持 256x224 视口（索引面固定 256×224，请用 --viewport 256x224）");
    }
    let pause_hints = pause_key_hints(&input_config);
    let save_slot = match resolve_save_slot(args.save_slot, input_config.settings.save_slot) {
        Ok(slot) => slot,
        Err(error) => {
            eprintln!("game-pc: {error}");
            std::process::exit(1);
        }
    };
    let r = if args.headless {
        run_headless(
            args.frames,
            args.script_path,
            args.tas_sched_path,
            args.audio_dump,
            args.audio_log,
            args.screenshot,
            args.record_dir,
            args.record_every,
            args.record_input,
            args.replay_input,
            args.index_face,
            &args.index_case,
            initial_viewport,
            input_config.settings.volume,
        )
    } else {
        run_window(
            initial_scale,
            args.fps,
            args.frames,
            args.script_path,
            args.tas_sched_path,
            initial_viewport,
            args.map_overlay,
            args.save_dir,
            save_slot,
            args.screenshot_dir,
            bindings,
            pause_hints,
            args.borderless,
            args.topmost,
            &args.config,
            &mut input_config,
        )
    };
    if let Err(e) = r {
        eprintln!("game-pc: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_shell_pc::INPUT_CONFIG_SAVE_SLOT_COUNT;

    /// 安装 API 只支持启动时单线程调用；同进程测试串行化全局安装。
    static TEST_INSTALL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn content_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("metroid-content-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建内容发现测试目录");
        dir
    }

    #[test]
    fn default_content_discovers_exe_sibling_dev_bundle_and_prefers_release_pack() {
        let root = content_test_dir("exe");
        let exe_dir = root.join("install").join("bin");
        let cwd = root.join("work");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();

        assert_eq!(resolve_content_path(None, Some(&exe_dir), Some(&cwd)), None);

        let dev = root.join("install").join("content").join("dev");
        std::fs::create_dir_all(&dev).unwrap();
        assert_eq!(resolve_content_path(None, Some(&exe_dir), Some(&cwd)), Some(dev));

        let pak = root.join("install").join("content.pak");
        std::fs::write(&pak, b"pack").unwrap();
        assert_eq!(
            resolve_content_path(None, Some(&exe_dir), Some(&cwd)),
            Some(pak),
            "release .pak 应优先于 dev bundle"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_content_discovers_cwd_bundles_and_explicit_content_overrides() {
        let root = content_test_dir("cwd");
        let exe_dir = root.join("install").join("bin");
        let cwd = root.join("work");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();

        let target_dev = cwd.join("target").join("content").join("dev");
        std::fs::create_dir_all(&target_dev).unwrap();
        assert_eq!(
            resolve_content_path(None, Some(&exe_dir), Some(&cwd)),
            Some(target_dev.clone())
        );

        std::fs::remove_dir_all(&target_dev).unwrap();
        let cwd_dev = cwd.join("content").join("dev");
        std::fs::create_dir_all(&cwd_dev).unwrap();
        assert_eq!(resolve_content_path(None, Some(&exe_dir), Some(&cwd)), Some(cwd_dev));

        let explicit = root.join("does-not-exist.pak");
        assert_eq!(
            resolve_content_path(Some(&explicit), Some(&exe_dir), Some(&cwd)),
            Some(explicit.clone()),
            "显式 --content 必须覆盖自动发现（存在性交给 loader 报错）"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_content_ignores_wrong_candidate_types() {
        let root = content_test_dir("types");
        let exe_dir = root.join("install").join("bin");
        let cwd = root.join("work");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();

        let wrong_pak = root.join("install").join("content.pak");
        std::fs::create_dir_all(&wrong_pak).unwrap();
        let dev = root.join("install").join("content").join("dev");
        std::fs::create_dir_all(&dev).unwrap();
        assert_eq!(
            resolve_content_path(None, Some(&exe_dir), Some(&cwd)),
            Some(dev),
            "名为 content.pak 的目录应被跳过，继续查找 dev bundle"
        );
        let _ = std::fs::remove_dir_all(&root);

        let root = content_test_dir("types-dev-file");
        let exe_dir = root.join("install").join("bin");
        let cwd = root.join("work");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        let wrong_dev = exe_dir.join("content").join("dev");
        std::fs::create_dir_all(wrong_dev.parent().unwrap()).unwrap();
        std::fs::write(&wrong_dev, b"not a bundle").unwrap();
        let cwd_dev = cwd.join("content").join("dev");
        std::fs::create_dir_all(&cwd_dev).unwrap();
        assert_eq!(
            resolve_content_path(None, Some(&exe_dir), Some(&cwd)),
            Some(cwd_dev),
            "名为 dev 的文件应被跳过，继续查找 dev bundle 目录"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_content_prefers_release_pack_over_dev_bundle_across_scopes() {
        let root = content_test_dir("release-vs-dev");
        let exe_dir = root.join("install").join("bin");
        let cwd = root.join("work");
        std::fs::create_dir_all(&exe_dir).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        let exe_dev = exe_dir.join("content").join("dev");
        std::fs::create_dir_all(&exe_dev).unwrap();
        let parent_pak = root.join("install").join("content.pak");
        std::fs::write(&parent_pak, b"pack").unwrap();
        assert_eq!(
            resolve_content_path(None, Some(&exe_dir), Some(&cwd)),
            Some(parent_pak),
            "跨作用域也应由 release .pak 优先于 dev bundle"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn persist_settings_writes_config_and_skips_script_mode() {
        let path = std::env::temp_dir().join(format!("metroid-settings-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut config = InputConfig::default();

        persist_settings(false, true, false, 0, 4, 2, false, &mut config, &path, false).unwrap();
        assert!(!path.exists(), "未修改设置不应创建配置");
        persist_settings(true, true, false, 0, 4, 2, false, &mut config, &path, true).unwrap();
        assert!(!path.exists(), "脚本/TAS 模式不应写配置");

        persist_settings(true, true, false, 1, 2, 3, true, &mut config, &path, false).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert!(loaded.settings.map_overlay);
        assert!(!loaded.settings.hud_text);
        assert_eq!(loaded.settings.save_slot, 1);
        assert_eq!(loaded.settings.volume, 2);
        assert_eq!(loaded.settings.scale, 3);
        assert!(loaded.settings.widescreen);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn persist_settings_if_changed_integrates_session_settings_menu() {
        use game_platform::PadState;
        let _guard = TEST_INSTALL_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
        game_app::install_content_pack_from_path(&bundle).expect("安装测试内容包失败");
        let mut session = create_session().expect("modern session");
        for frame in 1..=801u64 {
            let pad = if frame == 310 || frame == 350 {
                PadState::START
            } else {
                0
            };
            session.step_pad(pad, 0);
        }
        assert!(session.game_mode().in_game(), "801 帧后应进入游戏");
        session.step_pad(PadState::START, 0);
        assert!(session.activity().is_paused(), "START 应进入暂停");

        // 暂停菜单：UP 选 SETTINGS → A 进入 → A 切 MAP OVERLAY → DOWN → A 切 HUD TEXT
        // → DOWN → A 切 SAVE SLOT。
        session.step_pad(0, 0);
        session.step_pad(PadState::UP, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::DOWN, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::DOWN, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        assert!(session.map_overlay_enabled());
        assert!(!session.hud_text_enabled());
        assert_eq!(session.save_slot(), 1);

        let path = std::env::temp_dir().join(format!("metroid-settings-session-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut config = InputConfig::default();
        persist_settings_if_changed(&mut session, &mut config, &path, false).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert!(loaded.settings.map_overlay, "MAP OVERLAY 切换应写回配置");
        assert!(!loaded.settings.hud_text, "HUD TEXT 切换应写回配置");
        assert_eq!(loaded.settings.save_slot, 1, "SAVE SLOT 切换应写回配置");
        assert!(!session.take_settings_changed(), "保存后不应残留 dirty 标志");

        // 脚本/TAS 模式：回到 HUD TEXT 再切换，配置写回被跳过但运行状态生效。
        session.step_pad(0, 0);
        session.step_pad(PadState::UP, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        persist_settings_if_changed(&mut session, &mut config, &path, true).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert!(!loaded.settings.hud_text, "脚本模式不应把新设置落盘");
        assert_eq!(loaded.settings.save_slot, 1, "脚本模式不应把存档槽落盘");
        assert!(session.hud_text_enabled(), "脚本模式下运行状态仍应切换");

        // 再切到 VOLUME：4 → 0，并以非脚本模式写回配置。
        session.step_pad(0, 0);
        session.step_pad(PadState::DOWN, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::DOWN, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        assert_eq!(session.volume(), 0, "VOLUME 应从 4 回绕到 0");
        persist_settings_if_changed(&mut session, &mut config, &path, false).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded.settings.volume, 0, "VOLUME 切换应写回配置");
        assert!(loaded.settings.hud_text, "非脚本模式应写回当前有效 HUD 状态");

        // 再切到 SCALE：2 → 3，并写回配置（覆盖从会话菜单到落盘的完整链路）。
        session.step_pad(0, 0);
        session.step_pad(PadState::DOWN, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        assert_eq!(session.scale(), 3, "SCALE 应从 2 切到 3");
        persist_settings_if_changed(&mut session, &mut config, &path, false).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert_eq!(loaded.settings.scale, 3, "SCALE 切换应写回配置");

        // 再切到 WIDESCREEN：OFF → ON，视口变宽屏并写回配置。
        session.step_pad(0, 0);
        session.step_pad(PadState::DOWN, 0);
        session.step_pad(0, 0);
        session.step_pad(PadState::A, 0);
        assert!(session.widescreen(), "WIDESCREEN 应从 OFF 切到 ON");
        assert_eq!(session.viewport(), WIDESCREEN_VIEWPORT);
        persist_settings_if_changed(&mut session, &mut config, &path, false).unwrap();
        let loaded = InputConfig::load_or_default(&path).unwrap();
        assert!(loaded.settings.widescreen, "WIDESCREEN 切换应写回配置");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resolve_initial_viewport_prefers_cli_and_falls_back_to_config() {
        assert_eq!(resolve_initial_viewport(None, false), NES_VIEWPORT);
        assert_eq!(resolve_initial_viewport(None, true), WIDESCREEN_VIEWPORT);
        assert_eq!(
            resolve_initial_viewport(Some(NES_VIEWPORT), true),
            NES_VIEWPORT,
            "显式 --viewport 应覆盖配置宽屏"
        );
        assert_eq!(
            resolve_initial_viewport(Some(WIDESCREEN_VIEWPORT), false),
            WIDESCREEN_VIEWPORT,
            "显式 --widescreen 应覆盖配置关闭"
        );
        let modern = InputConfig::default();
        assert!(modern.settings.map_overlay, "现代默认应开启地图叠加");
        assert!(modern.settings.widescreen, "现代默认应开启宽屏");
        assert_eq!(
            resolve_initial_viewport(None, modern.settings.widescreen),
            WIDESCREEN_VIEWPORT,
            "未传视口参数时应按现代默认进入宽屏"
        );
    }

    #[test]
    fn scale_helpers_report_window_pixels_and_transitions() {
        assert_eq!(resolve_initial_scale(None, 1), 1);
        assert_eq!(resolve_initial_scale(Some(4), 1), 4);

        assert_eq!(scale_change(2, 2), None, "同档位不应触发窗口重建");
        assert_eq!(scale_change(2, 3), Some(3));
        assert_eq!(scale_change(4, 1), Some(1));

        assert_eq!(window_pixel_size(NES_VIEWPORT, 2), (512, 448));
        assert_eq!(window_pixel_size(NES_VIEWPORT, 3), (768, 672));
        assert_eq!(window_pixel_size(NES_VIEWPORT, 4), (1024, 896));
        assert_eq!(window_pixel_size(NES_VIEWPORT, 1), (256, 224));
        assert_eq!(window_pixel_size(WIDESCREEN_VIEWPORT, 2), (768, 448));
    }

    #[test]
    fn scale_pcm_applies_volume_levels_with_truncation() {
        let mut full = vec![100i16, -100, 32767, -32768];
        scale_pcm(&mut full, 4);
        assert_eq!(full, vec![100, -100, 32767, -32768], "4=100% 应保持原样");

        let mut half = vec![100i16, -100, 3, -3];
        scale_pcm(&mut half, 2);
        assert_eq!(half, vec![50, -50, 1, -1], "2=50% 应整数截断");

        let mut silent = vec![100i16, -32768, i16::MAX];
        scale_pcm(&mut silent, 0);
        assert_eq!(silent, vec![0, 0, 0], "0=静音");

        let mut over = vec![100i16];
        scale_pcm(&mut over, 9);
        assert_eq!(over, vec![100], "越界档位按 VOLUME_MAX 处理（防御）");

        let mut at_max = vec![100i16, -100, 12345];
        scale_pcm(&mut at_max, game_app::ui::VOLUME_MAX);
        assert_eq!(at_max, vec![100, -100, 12345], "最高档应保持原样");

        for (volume, expected) in [(1u8, 25i16), (3, 75)] {
            let mut samples = vec![100i16, -100, 1, -1];
            scale_pcm(&mut samples, volume);
            let factor = i32::from(volume);
            let check: Vec<i16> = [100i16, -100, 1, -1]
                .iter()
                .map(|s| (i32::from(*s) * factor / 4) as i16)
                .collect();
            assert_eq!(samples, check);
            assert_eq!(samples[0], expected, "1 档/3 档应按整数截断");
        }

        let mut empty: Vec<i16> = Vec::new();
        scale_pcm(&mut empty, 2);
        assert!(empty.is_empty(), "空切片不应 panic");

        let mut large = vec![i16::MIN, i16::MAX];
        scale_pcm(&mut large, 3);
        assert_eq!(large, vec![-24_576, 24_575], "大值按 trunc(sample*3/4)");
    }

    #[test]
    fn resolve_save_slot_prefers_cli_and_validates_config() {
        assert_eq!(resolve_save_slot(None, 0), Ok(0));
        assert_eq!(resolve_save_slot(None, 2), Ok(2));
        assert_eq!(resolve_save_slot(Some(2), 0), Ok(2), "CLI --save-slot 应覆盖配置值");
        assert_eq!(resolve_save_slot(Some(0), 2), Ok(0), "CLI --save-slot 0 应覆盖配置 2");
        let err = resolve_save_slot(None, 3).unwrap_err();
        assert!(err.contains("save_slot=3"), "{err}");
        assert_eq!(
            INPUT_CONFIG_SAVE_SLOT_COUNT, SAVE_SLOT_COUNT,
            "shell 与 core 存档槽常量必须一致"
        );
    }

    #[test]
    fn parse_args_save_slot_defaults_none_and_accepts_valid_value() {
        let default = parse_args_from(std::iter::empty());
        assert_eq!(default.save_slot, None);
        let parsed = parse_args_from(["--save-slot".to_string(), "2".to_string()].into_iter());
        assert_eq!(parsed.save_slot, Some(2));
    }

    #[test]
    fn parse_args_scale_defaults_to_config_and_tracks_explicit_override() {
        let default = parse_args_from(std::iter::empty());
        assert!(!default.scale_explicit);
        assert_eq!(default.scale, DEFAULT_SCALE);
        assert_eq!(initial_scale_from_args(&default, 1), 1, "无 --scale 时取配置档位");
        let parsed = parse_args_from(["--scale".to_string(), "3".to_string()].into_iter());
        assert!(parsed.scale_explicit);
        assert_eq!(parsed.scale, 3);
        assert_eq!(initial_scale_from_args(&parsed, 1), 3, "显式 --scale 覆盖配置档位");
    }

    #[test]
    fn apply_save_and_load_current_use_session_save_slot() {
        use game_platform::PadState;
        let _guard = TEST_INSTALL_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
        game_app::install_content_pack_from_path(&bundle).expect("安装测试内容包失败");
        let mut session = create_session().expect("modern session");
        for frame in 1..=801u64 {
            let pad = if frame == 310 || frame == 350 {
                PadState::START
            } else {
                0
            };
            session.step_pad(pad, 0);
        }
        assert!(session.game_mode().in_game());
        session.set_save_slot(2);
        let dir = std::env::temp_dir().join(format!("metroid-save-slot-current-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut storage = FileSaveStorage::new(dir.clone());
        apply_save_current(&mut session, &mut storage);
        assert_eq!(storage.list_slots().unwrap(), vec![2], "保存应写入会话当前槽位 2");
        let saved_energy = session.sim().player().expect("player").health.energy;
        let changed = if saved_energy > 100 {
            saved_energy - 100
        } else {
            saved_energy + 50
        };
        session.sim_mut().player_mut().expect("player").health.energy = changed;
        apply_load_current(&mut session, &mut storage);
        assert_eq!(
            session.sim().player().expect("player").health.energy,
            saved_energy,
            "读档应恢复槽 2 快照状态（区分硬编码槽 0 的失败）"
        );
        assert_eq!(session.save_slot(), 2, "读档后仍使用会话当前槽位");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_session_uses_modern_renderer_and_nes_diagnostic_exposes_index_face() {
        let _guard = TEST_INSTALL_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
        game_app::install_content_pack_from_path(&bundle).expect("安装测试内容包失败");
        let mut modern = create_session().expect("modern session");
        let mut nes = create_session_nes().expect("nes diagnostic session");
        for frame in 1..=400u64 {
            let start = frame == 310 || frame == 350;
            let pad = if start { game_platform::PadState::START } else { 0 };
            modern.step_pad(pad, 0);
            nes.step_pad(pad, 0);
        }
        assert!(
            modern.render_index().is_none(),
            "默认会话必须使用不提供 NES 索引面的现代渲染器"
        );
        assert!(nes.render_index().is_some(), "NES 诊断会话必须仍提供索引面");
    }

    #[test]
    fn parse_args_and_window_options_carry_borderless_and_topmost() {
        let args = parse_args_from(["--borderless", "--topmost"].into_iter().map(String::from));
        assert!(args.borderless);
        assert!(args.topmost);
        let opts = window_options(args.borderless, args.topmost);
        assert!(opts.borderless);
        assert!(opts.topmost);
        let defaults = parse_args_from(std::iter::empty());
        assert!(!defaults.borderless);
        assert!(!defaults.topmost);
        let opts = window_options(defaults.borderless, defaults.topmost);
        assert!(!opts.borderless);
        assert!(!opts.topmost);
    }

    #[test]
    fn pause_key_hints_follow_rebound_bindings() {
        let mut config = InputConfig::default();
        apply_rebinds(
            &mut config,
            &["start=Space".to_string(), "save=F6".to_string(), "load=F7".to_string()],
        )
        .expect("合法重绑定应成功");
        let hints = pause_key_hints(&config);
        assert_eq!(hints.resume, "Space");
        assert_eq!(hints.save, "F6");
        assert_eq!(hints.load, "F7");
        assert_eq!(hints.hint_lines(), ["SPACE RESUME", "F6 SAVE", "F7 LOAD"]);
    }

    #[test]
    fn apply_rebinds_updates_bindings_and_rejects_malformed_or_conflicting_specs() {
        let mut config = InputConfig::default();
        apply_rebinds(&mut config, &["a=Q".to_string(), "start=Space".to_string()]).expect("合法重绑定应成功");
        assert_eq!(config.bindings.a, "Q");
        assert_eq!(config.bindings.start, "Space");
        config.compile().expect("重绑定后配置仍应合法");

        let malformed = apply_rebinds(&mut config, &["not_a_pair".to_string()]).unwrap_err();
        assert!(malformed.contains("ACTION=KEY"), "错误应说明格式: {malformed}");
        let conflict = apply_rebinds(&mut config, &["a=Z".to_string()]).unwrap_err();
        assert!(conflict.contains("按键绑定冲突"), "错误应说明冲突: {conflict}");
        assert_eq!(config.bindings.a, "Q", "失败的重绑定不应改动配置");
    }

    #[test]
    fn viewport_argument_accepts_only_nes_and_widescreen() {
        assert_eq!(parse_viewport_arg("256x224"), Ok(NES_VIEWPORT));
        assert_eq!(parse_viewport_arg("384x224"), Ok(WIDESCREEN_VIEWPORT));
        assert!(parse_viewport_arg("384x240").is_err());
        assert!(parse_viewport_arg("384X224").is_err());
        assert!(parse_viewport_arg("0x224").is_err());
        assert!(parse_viewport_arg("foo").is_err());
    }

    #[test]
    fn file_save_storage_round_trips_and_ignores_unknown_files() {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-save-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut storage = FileSaveStorage::new(dir.clone());
        assert!(storage.list_slots().expect("空目录列出空槽位").is_empty());
        assert_eq!(storage.load_slot(0).expect("空槽位可读"), None);
        storage.save_slot(0, b"abc").expect("写入槽位 0");
        std::fs::write(dir.join("slot-9.tmp"), b"tmp").expect("写临时文件");
        std::fs::write(dir.join("notes.txt"), b"x").expect("写无关文件");
        assert_eq!(storage.load_slot(0).expect("读取槽位 0"), Some(b"abc".to_vec()));
        assert_eq!(storage.list_slots().expect("列出槽位"), vec![0]);
        storage.delete_slot(0).expect("删除槽位 0");
        assert_eq!(storage.load_slot(0).expect("删除后可读"), None);
        storage.delete_slot(0).expect("重复删除幂等");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_slots_ignores_out_of_range_and_non_canonical_names() {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-save-list-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建目录");
        std::fs::write(dir.join("slot-9.mdsv"), b"x").expect("写越界槽");
        std::fs::write(dir.join("slot-00.mdsv"), b"x").expect("写非规范槽");
        std::fs::write(dir.join("slot-1.mdsv"), b"x").expect("写合法槽");
        let mut storage = FileSaveStorage::new(dir.clone());
        assert_eq!(storage.list_slots().expect("列出槽位"), vec![1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_save_file_is_rejected_without_changing_session() {
        let _guard = TEST_INSTALL_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
        game_app::install_content_pack_from_path(&bundle).expect("安装测试内容包失败");
        let mut session = create_session().expect("创建会话失败");
        let dir = std::env::temp_dir().join(format!("metroid-decomp-save-corrupt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建目录");
        std::fs::write(dir.join("slot-0.mdsv"), b"not a save").expect("写损坏文件");
        let mut storage = FileSaveStorage::new(dir.clone());
        assert!(session.load_from(&mut storage, 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_screenshot_encodes_rgb_png() {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-shot-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rgb = vec![10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];
        let path = write_screenshot(&dir, 42, &rgb, 2, 2).expect("写截图");
        assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("screenshot-000042.png"));
        let decoder = png::Decoder::new(std::io::BufReader::new(File::open(&path).expect("打开截图")));
        let mut reader = decoder.read_info().expect("读 PNG 头");
        let mut buf = vec![0u8; reader.output_buffer_size().expect("输出缓冲大小")];
        let info = reader.next_frame(&mut buf).expect("解码截图");
        assert_eq!((info.width, info.height), (2, 2));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(&buf[..info.buffer_size()], rgb.as_slice());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_screenshot_rejects_mismatched_buffer() {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-shot-bad-{}", std::process::id()));
        let err = write_screenshot(&dir, 1, &[1, 2, 3], 2, 2).expect_err("尺寸不匹配应拒绝");
        assert!(err.to_string().contains("尺寸"), "{err}");
        let err = write_screenshot(&dir, 1, &[], 0, 2).expect_err("零宽应拒绝");
        assert!(err.to_string().contains("尺寸"), "{err}");
        let err = write_screenshot(&dir, 1, &[], 2, 0).expect_err("零高应拒绝");
        assert!(err.to_string().contains("尺寸"), "{err}");
        let file = dir.join("not-a-dir");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, b"x").unwrap();
        let err = write_screenshot(&file, 1, &[1, 2, 3], 1, 1).expect_err("目录不可创建应失败");
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists, "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_screenshot_supports_widescreen_width() {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-shot-wide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rgb = vec![7u8; 384 * 224 * 3];
        let path = write_screenshot(&dir, 7, &rgb, 384, 224).expect("宽视口截图");
        let decoder = png::Decoder::new(std::io::BufReader::new(File::open(&path).expect("打开截图")));
        let mut reader = decoder.read_info().expect("读 PNG 头");
        let mut buf = vec![0u8; reader.output_buffer_size().expect("输出缓冲大小")];
        let info = reader.next_frame(&mut buf).expect("解码截图");
        assert_eq!((info.width, info.height), (384, 224));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_args_carries_screenshot_dir() {
        let args = parse_args_from(["--screenshot-dir", "shots"].into_iter().map(String::from));
        assert_eq!(args.screenshot_dir, std::path::PathBuf::from("shots"));
        let defaults = parse_args_from(std::iter::empty());
        assert_eq!(defaults.screenshot_dir, std::path::PathBuf::from("screenshots"));
    }

    #[test]
    fn parse_args_carries_record_options() {
        let args = parse_args_from(
            ["--headless", "--record-dir", "recs", "--record-every", "2"]
                .into_iter()
                .map(String::from),
        );
        assert_eq!(args.record_dir, Some(std::path::PathBuf::from("recs")));
        assert_eq!(args.record_every, 2);
        let defaults = parse_args_from(std::iter::empty());
        assert_eq!(defaults.record_dir, None);
        assert_eq!(defaults.record_every, 1);
    }

    #[test]
    fn parse_args_data_dir_sets_default_paths_and_explicit_overrides_win() {
        let args = parse_args_from(["--data-dir", "/tmp/metroid-data"].into_iter().map(String::from));
        assert_eq!(args.config, std::path::PathBuf::from("/tmp/metroid-data/config.json"));
        assert_eq!(args.save_dir, std::path::PathBuf::from("/tmp/metroid-data/saves"));
        assert_eq!(
            args.screenshot_dir,
            std::path::PathBuf::from("/tmp/metroid-data/screenshots")
        );
        let overridden = parse_args_from(
            [
                "--data-dir",
                "/tmp/metroid-data",
                "--config",
                "/x/cfg.json",
                "--save-dir",
                "/y/saves",
                "--screenshot-dir",
                "/z/shots",
            ]
            .into_iter()
            .map(String::from),
        );
        assert_eq!(overridden.config, std::path::PathBuf::from("/x/cfg.json"));
        assert_eq!(overridden.save_dir, std::path::PathBuf::from("/y/saves"));
        assert_eq!(overridden.screenshot_dir, std::path::PathBuf::from("/z/shots"));
        let explicit_first = parse_args_from(
            [
                "--config",
                "/x/cfg.json",
                "--save-dir",
                "/y/saves",
                "--data-dir",
                "/tmp/metroid-data",
            ]
            .into_iter()
            .map(String::from),
        );
        assert_eq!(explicit_first.config, std::path::PathBuf::from("/x/cfg.json"));
        assert_eq!(explicit_first.save_dir, std::path::PathBuf::from("/y/saves"));
        assert_eq!(
            explicit_first.screenshot_dir,
            std::path::PathBuf::from("/tmp/metroid-data/screenshots")
        );
        let defaults = parse_args_from(std::iter::empty());
        assert_eq!(defaults.config, std::path::PathBuf::from("config.json"));
        assert_eq!(defaults.save_dir, std::path::PathBuf::from("saves"));
        assert_eq!(defaults.screenshot_dir, std::path::PathBuf::from("screenshots"));
    }
}
