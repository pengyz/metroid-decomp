//! 现代契约采集运行器：game-app 装配 + 渲染/投影/音频后端注入。
//!
//! 渲染与场景投影均走现代后端（`game-render-modern`）；NES 后端仅保留 `--index-face` 诊断路径。

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use game_app::script::{ResetCommand, Script};
use game_app::SimSession;
use game_audio_apu::{tone_write_register, Apu, SAMPLE_RATE};
use game_render_modern::{install_content_assets, ModernRenderer, ModernSceneProjection};

use crate::manifest::Provision;
use crate::observer::{apply_provisions, ModernObserver};

fn screenshot_renderer(area: u8) -> io::Result<ModernRenderer> {
    let assets = game_app::installed_content_assets().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "game-contract 截图渲染器初始化失败（内容包资产未安装）",
        )
    })?;
    ModernRenderer::for_area_with_assets(&assets, area).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "game-contract 截图渲染器初始化失败（内容包缺少 NES 图形资产）",
        )
    })
}

/// 保证当前进程已安装内容包。
///
/// 装配层/二进制入口在启动前通过 `--content PATH` 安装；单元测试经
/// `game-data` 的测试夹具缓存安装。二者都不依赖旧 NES 房间解码回退。
pub fn ensure_content_pack() -> io::Result<()> {
    #[cfg(test)]
    {
        use std::sync::OnceLock;
        static INIT: OnceLock<Result<(), String>> = OnceLock::new();
        let result = INIT.get_or_init(|| {
            if game_core::content::is_content_pack_installed() {
                return Ok(());
            }
            let bundle = game_data::test_support::ensure_test_content_bundle()?;
            game_app::install_content_pack_from_path(&bundle)
                .map(|_| ())
                .map_err(|err| err.to_string())
        });
        if let Err(err) = result {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("game-contract 内容包初始化失败：{err}"),
            ));
        }
    }
    if game_core::content::is_content_pack_installed() {
        let assets = game_app::installed_content_assets().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "game-contract 内容包资产未安装：内容包加载未完成或失败",
            )
        })?;
        if install_content_assets(&assets) {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "game-contract 内容包缺少或损坏 NES 图形/投影资产（id0、id1..=18）",
            ))
        }
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "game-contract 未安装内容包：请通过 --content PATH 安装（或由测试夹具先安装）",
        ))
    }
}

fn create_session() -> io::Result<SimSession> {
    ensure_content_pack()?;
    let renderer = screenshot_renderer(0)?;
    SimSession::new(
        Box::new(renderer),
        Box::new(ModernSceneProjection::new()),
        Box::new(Apu::new()),
    )
    .ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "game-contract Sim 初始化失败（起始房间内容/资产包未就绪）",
        )
    })
}

/// 驱动现代仿真并逐帧回调观测器（无音频落盘）。
pub fn run_scripted_modern(
    script: &Script,
    frames: u64,
    provisions: &[Provision],
    observer: Option<ModernObserver>,
) -> io::Result<u64> {
    run_scripted_modern_with_audio(script, frames, provisions, observer, None, None)
}

/// 驱动现代仿真（P1+P2），按需写 WAV/逐帧 audio-log；`SoundFrame` 写流逐条对应。
pub fn run_scripted_modern_with_audio(
    script: &Script,
    frames: u64,
    provisions: &[Provision],
    mut observer: Option<ModernObserver>,
    audio_out: Option<&Path>,
    audio_log: Option<&Path>,
) -> io::Result<u64> {
    let mut session = create_session()?;
    let mut audio_log_sink: Option<BufWriter<File>> = match audio_log {
        Some(path) => Some(BufWriter::new(File::create(path)?)),
        None => None,
    };
    let mut pcm = Vec::new();
    for frame in 1..=frames {
        let sched_frame =
            u32::try_from(frame).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "帧号超出 u32 范围"))?;
        let (events, writes) = if script.is_lag(frame) {
            // 原版慢帧（FCEUX 实测主循环体跨帧）：该墙钟帧状态保持、输入丢弃、
            // 仅合成一帧音频；下一帧起恢复步进。
            session.lag_frame();
            (Vec::new(), Vec::new())
        } else {
            match script.reset_at(frame) {
                Some(ResetCommand::Soft) => session.sim_mut().reset_soft(),
                Some(ResetCommand::PowerOn) => session.sim_mut().reset_power_on(),
                None => {}
            }
            let (pad1, pad2) = script.pads_at(frame);
            apply_provisions(session.sim_mut(), provisions, sched_frame)?;
            let events = session.step_pad(pad1.bits, pad2.bits);
            let writes = session.last_sound_writes().to_vec();
            (events, writes)
        };
        let shot = match observer.as_ref() {
            Some(obs) if obs.needs_shot(sched_frame) => {
                let area = session.sim().world().area.raw();
                let mut shot_renderer = screenshot_renderer(area)?;
                Some(session.render_with(&mut shot_renderer).to_vec())
            }
            _ => None,
        };
        if let Some(obs) = observer.as_mut() {
            obs.observe(session.sim(), &events, sched_frame, shot.as_deref())?;
        }
        if let Some(sink) = audio_log_sink.as_mut() {
            let pairs: Vec<(u16, u8)> = writes.iter().map(|w| tone_write_register(*w)).collect();
            let items: Vec<String> = pairs
                .iter()
                .map(|(addr, value)| format!("[\"{addr:#06X}\",{value}]"))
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
            )?;
        }
        let mut samples = Vec::new();
        session.take_audio(&mut samples);
        if audio_out.is_some() {
            pcm.extend_from_slice(&samples);
        }
    }
    if let Some(obs) = observer {
        obs.finish()?;
    }
    if let Some(mut sink) = audio_log_sink {
        sink.flush()?;
    }
    if let Some(path) = audio_out {
        write_wav(path, &pcm)?;
    }
    Ok(frames)
}

fn write_wav(path: &Path, pcm: &[i16]) -> io::Result<()> {
    let mut f = BufWriter::new(File::create(path)?);
    let data_len = (pcm.len() * 2) as u32;
    let rate = SAMPLE_RATE;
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

#[cfg(test)]
mod tests {
    use super::*;
    use game_render::{Renderer, Scene, TileGrid, TileRef};
    use game_render_nes::present::RoomPalette;

    #[test]
    fn screenshot_renderer_uses_area_specific_graphics() {
        ensure_content_pack().expect("安装测试内容包");
        let palette = RoomPalette::for_area(0).expect("area0 palette");
        let (palette_background, palette_sprite, backdrop) = palette.colors();
        let scene = Scene {
            background: TileGrid {
                columns: 32,
                rows: 30,
                cells: vec![TileRef { tile: 1, palette: 0 }; 32 * 30],
                tilesets: Vec::new(),
            },
            background_layers: Vec::new(),
            sprites: Vec::new(),
            overlays: Vec::new(),
            palette_background,
            palette_sprite,
            backdrop,
        };
        let mut brinstar = screenshot_renderer(0).expect("area0 renderer");
        let mut norfair = screenshot_renderer(1).expect("area1 renderer");
        let frame0 = brinstar.render_scrolled(&scene, 0, 0).rgb;
        let frame1 = norfair.render_scrolled(&scene, 0, 0).rgb;
        assert_eq!(frame0.len(), frame1.len());
        assert_ne!(frame0, frame1, "area1 截图渲染器应使用 Norfair 图形");
    }
}
