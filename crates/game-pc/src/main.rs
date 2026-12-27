//! game-pc —— 现代（Stage B）产品入口：窗口或 headless 运行现代内核。
//!
//! 用法：`game-pc [--scale N] [--fps N] [--frames N] [--script FILE | --tas-sched FILE]`
//!       `game-pc --headless [--frames N] [--script FILE | --tas-sched FILE] [--audio-dump WAV] [--audio-log JSONL]`
//!       `game-pc --headless --index-face DIR [--index-case NAME] [--frames N] [--tas-sched FILE]`
//!
//! 本入口不接受 legacy 专用参数（--poke/--start-*/--kernel/--state-out/--wram-out/
//! --lag-oracle/--room-draw-mode/--shot-* 等）；legacy 对拍用 game-oracle 的旧宿主，
//! 契约采集用 game-contract。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use game_app::script::{parse_tas_sched, ResetCommand, Script};
use game_app::SimSession;
use game_audio_apu::{tone_write_register, Apu};
use game_platform::{AudioSink, FrameClock, InputSource, PlatformShell, VideoSink};
use game_present_nes::present::NesRenderer;
use game_present_nes::NesSceneProjection;
use game_shell_pc::PcShell;

const DEFAULT_SCALE: usize = 2;
const DEFAULT_FPS: u32 = 60;
const DEFAULT_HEADLESS_FRAMES: u64 = 60;

fn usage() -> &'static str {
    "用法: game-pc [--scale N] [--fps N] [--frames N] [--script FILE | --tas-sched FILE]\n\
     \x20     game-pc --headless [--frames N] [--script FILE | --tas-sched FILE] [--audio-dump WAV] [--audio-log JSONL]\n\
     \x20     game-pc --headless --index-face DIR [--index-case NAME] [--frames N] [--tas-sched FILE]\n\
     现代内核产品入口（Stage B）。窗口模式无需 --headless；headless 默认 60 帧。\n\
     窗口模式支持脚本输入；headless 忽略 --scale/--fps。\n\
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

fn area_renderer(area: u8) -> io::Result<NesRenderer> {
    NesRenderer::for_area(area)
        .or_else(NesRenderer::new)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "modern 渲染器初始化失败（资产未就绪）"))
}

fn create_session() -> io::Result<SimSession> {
    let renderer = NesRenderer::new()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "modern 渲染器初始化失败（资产未就绪）"))?;
    SimSession::new(
        Box::new(renderer),
        Box::new(NesSceneProjection::new()),
        Box::new(Apu::new()),
    )
    .ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "modern Sim 初始化失败（起始房间内容/资产包未就绪）",
        )
    })
}

struct CliArgs {
    headless: bool,
    scale: usize,
    fps: u32,
    frames: Option<u64>,
    script_path: Option<String>,
    tas_sched_path: Option<String>,
    audio_dump: Option<String>,
    audio_log: Option<String>,
    index_face: Option<String>,
    index_case: String,
}

fn parse_args() -> CliArgs {
    let mut headless = false;
    let mut scale = DEFAULT_SCALE;
    let mut fps = DEFAULT_FPS;
    let mut frames: Option<u64> = None;
    let mut script_path = None;
    let mut tas_sched_path = None;
    let mut audio_dump = None;
    let mut audio_log = None;
    let mut index_face = None;
    let mut index_case = String::from("modern");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--help" | "-h" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            "--headless" => headless = true,
            "--scale" => {
                scale = match args.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) if n > 0 => n,
                    _ => fail("--scale 需要正整数"),
                }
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
                "game-pc 未知/不支持的参数: {other}（legacy 参数请用 game-oracle --bin game-shell-pc；契约采集请用 game-contract）"
            )),
        }
    }
    if script_path.is_some() && tas_sched_path.is_some() {
        fail("--script 与 --tas-sched 只能二选一");
    }
    if (audio_dump.is_some() || audio_log.is_some()) && !headless {
        fail("--audio-dump/--audio-log 仅支持 --headless（窗口模式请用实时音频）");
    }
    if index_face.is_some() && !headless {
        fail("--index-face 仅支持 --headless");
    }
    if index_face.is_none() && index_case != "modern" {
        fail("--index-case 需要配合 --index-face 使用");
    }
    CliArgs {
        headless,
        scale,
        fps,
        frames,
        script_path,
        tas_sched_path,
        audio_dump,
        audio_log,
        index_face,
        index_case,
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
    writeln!(sink, "{{\"frame\":{frame},\"writes\":[{}]}}", items.join(","))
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

fn run_headless(
    frames: Option<u64>,
    script_path: Option<String>,
    tas_path: Option<String>,
    audio_dump: Option<String>,
    audio_log: Option<String>,
    index_face: Option<String>,
    index_case: &str,
) -> io::Result<()> {
    let mut n = frames;
    let script = parse_script(&script_path, &tas_path, &mut n)?;
    let n = n.unwrap_or(DEFAULT_HEADLESS_FRAMES);
    let mut session = create_session()?;
    let mut pcm: Vec<i16> = Vec::new();
    let mut samples = Vec::new();
    let mut log_sink = match audio_log.as_deref() {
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
        match script.reset_at(frame) {
            Some(ResetCommand::Soft) => session.sim_mut().reset_soft(),
            Some(ResetCommand::PowerOn) => session.sim_mut().reset_power_on(),
            None => {}
        }
        if script.is_lag(frame) {
            session.lag_frame();
        } else {
            let (p1, p2) = script.pads_at(frame);
            let _ = session.step_pad(p1.bits, p2.bits);
        }
        if let Some(sink) = log_sink.as_mut() {
            write_audio_log_line(sink, frame, &session)?;
        }
        session.take_audio(&mut samples);
        if audio_dump.is_some() {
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
    println!("game-pc headless (modern): {n} 帧；输入{:?}", script_path.or(tas_path));
    Ok(())
}

fn run_window(
    scale: usize,
    fps: u32,
    frames: Option<u64>,
    script_path: Option<String>,
    tas_path: Option<String>,
) -> io::Result<()> {
    let mut n = frames;
    let script = parse_script(&script_path, &tas_path, &mut n)?;
    let has_script = script_path.is_some() || tas_path.is_some();
    let mut session = create_session()?;
    let mut shell = PcShell::new("Metroid (modern)", scale, fps)?;
    if !shell.audio.start_live() {
        eprintln!("[audio] 未找到实时播放设备（aplay），仅静音运行");
    }
    let mut renderer = area_renderer(0)?;
    let mut renderer_area = 0u8;
    let mut scratch = Vec::new();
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
                let (p1, p2) = script.pads_at(step_count);
                (p1.bits, p2.bits)
            } else {
                let (p1, p2) = shell.input().poll();
                (p1.bits, p2.bits)
            };
            let _ = session.step_pad(j1, j2);
        }
        session.take_audio(&mut scratch);
        shell.audio().push_frame(&scratch);
        scratch.clear();
        let area = session.sim().world().area.raw();
        if area != renderer_area {
            renderer = area_renderer(area)?;
            renderer_area = area;
        }
        let frame = session.render_with(&mut renderer);
        shell.video().present(frame);
        shell.clock().wait_next();
    }
    println!("game-pc window (modern): {step_count} 帧");
    Ok(())
}

fn main() {
    let args = parse_args();
    let r = if args.headless {
        run_headless(
            args.frames,
            args.script_path,
            args.tas_sched_path,
            args.audio_dump,
            args.audio_log,
            args.index_face,
            &args.index_case,
        )
    } else {
        run_window(args.scale, args.fps, args.frames, args.script_path, args.tas_sched_path)
    };
    if let Err(e) = r {
        eprintln!("game-pc: {e}");
        std::process::exit(1);
    }
}
