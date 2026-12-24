//! game-pc —— 现代（Stage B）产品入口：窗口或 headless 运行现代内核。
//!
//! 用法：`game-pc [--scale N] [--fps N] [--frames N] [--script FILE | --tas-sched FILE]`
//!       `game-pc --headless [--frames N] [--script FILE | --tas-sched FILE] [--audio-dump WAV] [--audio-log JSONL]`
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
     现代内核产品入口（Stage B）。窗口模式无需 --headless；headless 默认 60 帧。\n\
     窗口模式支持脚本输入；headless 忽略 --scale/--fps。\n\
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
    .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "modern Sim 初始化失败（起始房间内容/资产包未就绪）"))
}

fn parse_args() -> (bool, usize, u32, Option<u64>, Option<String>, Option<String>, Option<String>, Option<String>) {
    let mut headless = false;
    let mut scale = DEFAULT_SCALE;
    let mut fps = DEFAULT_FPS;
    let mut frames: Option<u64> = None;
    let mut script_path = None;
    let mut tas_sched_path = None;
    let mut audio_dump = None;
    let mut audio_log = None;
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
    (headless, scale, fps, frames, script_path, tas_sched_path, audio_dump, audio_log)
}

fn parse_script(script_path: &Option<String>, tas_path: &Option<String>, frames: &mut Option<u64>) -> io::Result<Script> {
    match (script_path, tas_path) {
        (Some(p), _) => {
            let text = std::fs::read_to_string(p).map_err(|e| io::Error::new(e.kind(), format!("[script] 读不到 {p}：{e}")))?;
            Script::parse(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, format!("[script] {p} 解析失败：{e}")))
        }
        (None, Some(p)) => {
            let text = std::fs::read_to_string(p).map_err(|e| io::Error::new(e.kind(), format!("[tas-sched] 读不到 {p}：{e}")))?;
            let (script, n) = parse_tas_sched(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, format!("[tas-sched] {p} 解析失败：{e}")))?;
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
    }
    if let Some(mut sink) = log_sink {
        sink.flush()?;
    }
    if let Some(path) = audio_dump.as_deref() {
        write_wav(Path::new(path), &pcm)?;
    }
    println!("game-pc headless (modern): {n} 帧；输入{:?}", script_path.or(tas_path));
    Ok(())
}

fn run_window(scale: usize, fps: u32, frames: Option<u64>, script_path: Option<String>, tas_path: Option<String>) -> io::Result<()> {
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
    let (headless, scale, fps, frames, script_path, tas_path, audio_dump, audio_log) = parse_args();
    let r = if headless {
        run_headless(frames, script_path, tas_path, audio_dump, audio_log)
    } else {
        run_window(scale, fps, frames, script_path, tas_path)
    };
    if let Err(e) = r {
        eprintln!("game-pc: {e}");
        std::process::exit(1);
    }
}
