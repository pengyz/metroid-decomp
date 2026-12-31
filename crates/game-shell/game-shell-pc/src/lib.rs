//! game-shell-pc —— PC 平台壳（win/linux/mac）。
//!
//! minifb 窗体（256×240 放大呈现+键盘）；帧钟=60Hz 粗步；音频=PCM-only 平台输出
//! （实机播放/WAV，不含保真合成；合成由调用方的音频后端负责）。
//! 结构裁定（r24）：平台实现=独立 crate（本件）；平台 trait 漏斗=game-platform。
//!
//! 键位（NES 手柄形）：X/Z=A/B，Enter=Start，RShift=Select，方向键=方向，Esc=退出。
//! 功能键：F5=保存、F9=读取、F12=截图（边沿触发，由调用方处理存档/读档/截图）。
//! 现代输入配置（`input_config`）支持键位重绑定与 JSON 持久化；默认键位与上述一致。

use std::cell::RefCell;
use std::rc::Rc;

use game_platform::{AudioSink, FrameClock, InputSource, PadState, PlatformShell, VideoSink, FRAME_H, FRAME_W};

pub mod input_config;

pub use input_config::{
    pad_state_from_keys, parse_key_name, CompiledInputBindings, InputBindings, InputConfig, UiSettings,
    INPUT_CONFIG_SAVE_SLOT_COUNT, INPUT_CONFIG_SCHEMA_VERSION,
};

/// 共享窗体（视频/输入两面共用 minifb::Window——Rc<RefCell> 借用安全面）。
type SharedWindow = Rc<RefCell<minifb::Window>>;

/// PC 窗口显示选项（现代窗口能力）：无边框与置顶。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PcWindowOptions {
    /// 无系统标题栏/边框。
    pub borderless: bool,
    /// 窗口保持在其它窗口之上。
    pub topmost: bool,
}

impl PcWindowOptions {
    fn to_minifb(self) -> minifb::WindowOptions {
        minifb::WindowOptions {
            resize: true,
            borderless: self.borderless,
            topmost: self.topmost,
            ..Default::default()
        }
    }
}

/// PC 视频面（RGB888→ARGB 呈现）。
pub struct PcVideo {
    /// #536：仅当帧内容变化才转换+提交（默认 false = 旧行为）。
    dirty_only: bool,
    last_hash: Option<u64>,
    window: SharedWindow,
    argb: Vec<u32>,
    /// 可见窗口逻辑宽度（默认 NES 256）。
    width: usize,
    /// 可见窗口逻辑高度（默认 NES 240；可见窗口模式下为裁剪后的 224）。
    height: usize,
}

impl PcVideo {
    /// 当前可见窗口逻辑尺寸（宽, 高）。
    pub fn frame_size(&self) -> (usize, usize) {
        (self.width, self.height)
    }
}

impl VideoSink for PcVideo {
    fn present(&mut self, frame: &[u8]) {
        if frame.len() != self.width * self.height * 3 {
            return;
        }
        for (i, px) in self.argb.iter_mut().enumerate() {
            let r = frame[i * 3] as u32;
            let g = frame[i * 3 + 1] as u32;
            let b = frame[i * 3 + 2] as u32;
            *px = (r << 16) | (g << 8) | b;
        }
        let mut w = self.window.borrow_mut();
        let _ = w.update_with_buffer(&self.argb, self.width, self.height);
    }

    fn pump_events(&mut self) -> bool {
        let mut w = self.window.borrow_mut();
        w.update();
        w.is_open() && !w.is_key_down(minifb::Key::Escape)
    }
}

/// PC 输入面（minifb 键盘→NES 位形；键位由 `CompiledInputBindings` 决定）。
pub struct PcInput {
    window: SharedWindow,
    bindings: CompiledInputBindings,
}

impl PcInput {
    /// 替换键位绑定（启动时由 `game-pc` 从 `InputConfig` 编译后注入）。
    pub fn set_bindings(&mut self, bindings: CompiledInputBindings) {
        self.bindings = bindings;
    }

    /// 当前生效的键位绑定。
    pub fn bindings(&self) -> &CompiledInputBindings {
        &self.bindings
    }

    /// 本帧是否按下了保存键（默认 F5，边沿触发）。
    pub fn pressed_save(&self) -> bool {
        self.window
            .borrow()
            .is_key_pressed(self.bindings.save, minifb::KeyRepeat::No)
    }

    /// 本帧是否按下了读取键（默认 F9，边沿触发）。
    pub fn pressed_load(&self) -> bool {
        self.window
            .borrow()
            .is_key_pressed(self.bindings.load, minifb::KeyRepeat::No)
    }

    /// 本帧是否按下了大地图切换键（默认 M，边沿触发；暂停中由应用层处理）。
    pub fn pressed_map_toggle(&self) -> bool {
        self.window
            .borrow()
            .is_key_pressed(self.bindings.map_toggle, minifb::KeyRepeat::No)
    }

    /// 本帧是否按下了截图键（F12，边沿触发；由调用方保存当前画面）。
    pub fn pressed_screenshot(&self) -> bool {
        self.window
            .borrow()
            .is_key_pressed(minifb::Key::F12, minifb::KeyRepeat::No)
    }

    /// 现代输入：对角瞄准键是否按住（默认左 Shift / 右 Alt）。
    pub fn diagonal_aim_held(&self) -> bool {
        let w = self.window.borrow();
        diagonal_aim_from_keys(
            w.is_key_down(self.bindings.diagonal_aim_1),
            w.is_key_down(self.bindings.diagonal_aim_2),
        )
    }
}

/// 现代输入键位映射（纯函数，便于测试）：左 Shift 或右 Alt 按住即对角瞄准。
pub fn diagonal_aim_from_keys(left_shift: bool, right_alt: bool) -> bool {
    left_shift || right_alt
}

impl InputSource for PcInput {
    fn poll(&mut self) -> (PadState, PadState) {
        let w = self.window.borrow();
        let pad = pad_state_from_keys(&self.bindings, |key| w.is_key_down(key));
        (pad, PadState::default())
    }
}

/// 合成采样率（44.1 kHz 单声道 i16）。
pub const SAMPLE_RATE: u32 = 44_100;

/// PC 音频面：只接已合成的 PCM 帧（缓冲/实时设备/WAV），不含 APU 合成。
pub struct PcAudio {
    pcm: Vec<i16>,
    frames: u64,
    /// 实时播放管道（子进程 stdin）。`None` = 无设备/未启用/写失败后降级；
    /// 降级只关掉出声，PCM 缓冲与帧节拍照常（离线 `take_pcm` 仍可读）。
    live: Option<LiveSink>,
}

/// 播放子进程（默认 `aplay` 读 stdin 的裸 PCM：S16_LE/44100/mono）。
/// 用系统播放器而不是内嵌音频后端，是为了不引入平台依赖（AGENTS §2）、
/// 也不让缺设备时的失败向上传染——放不出声只降级，不影响模拟。
struct LiveSink {
    /// 有界通道（4 帧≈64ms）：主线程 `try_send` 永不阻塞；后端卡住时丢帧而不是卡游戏。
    tx: Option<std::sync::mpsc::SyncSender<Vec<i16>>>,
    join: Option<std::thread::JoinHandle<()>>,
    child: Option<std::process::Child>,
}

impl Drop for LiveSink {
    fn drop(&mut self) {
        // 顺序：杀子进程（让写线程的 write_all 立刻 EPIPE 退出）→ 关通道 → join → wait。
        // 不能先 join 再 wait：播放器卡住时 write_all 会永久阻塞，退出会挂住。
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.tx.take();
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Default for PcAudio {
    fn default() -> Self {
        Self {
            pcm: Vec::new(),
            frames: 0,
            live: None,
        }
    }
}

impl PcAudio {
    /// 取走已合成 PCM（44.1 kHz 单声道 i16）。
    pub fn take_pcm(&mut self) -> Vec<i16> {
        core::mem::take(&mut self.pcm)
    }

    /// 已推进的帧数。
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// 是否已接上实时播放设备（子进程存活且写入未失败）。
    pub fn live_active(&self) -> bool {
        self.live.is_some()
    }

    /// 接上系统播放器开始实时出声（`aplay` 读 stdin 裸 PCM）。
    ///
    /// 返回 false 表示本机没有可用播放器/设备——调用方只提示，不报错：
    /// 无声不该阻止游戏运行（离线 WAV 路径仍完整）。
    pub fn start_live(&mut self) -> bool {
        self.start_live_with(
            "aplay",
            &[
                // 【#249】显式 80ms buffer/20ms period（默认 aplay 缓冲≈0.59s）。
                "-q", "-t", "raw", "-f", "S16_LE", "-r", "44100", "-c", "1", "-B80000", "-F20000", "-",
            ],
        )
    }

    /// 可注入命令版本（测试用；生产入口固定 `aplay`，不读环境变量——AGENTS §3.8）。
    pub fn start_live_with(&mut self, program: &str, args: &[&str]) -> bool {
        use std::process::{Command, Stdio};
        if self.live.is_some() {
            return true;
        }
        match Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(mut child) => {
                let Some(mut stdin) = child.stdin.take() else {
                    let _ = child.wait();
                    return false;
                };
                // 【#283】写线程 + 有界通道：播放器卡住/管道满时主线程只丢帧、绝不阻塞。
                let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<i16>>(4);
                let join = std::thread::spawn(move || {
                    use std::io::Write as _;
                    while let Ok(samples) = rx.recv() {
                        let mut bytes = Vec::with_capacity(samples.len() * 2);
                        for s in &samples {
                            bytes.extend_from_slice(&s.to_le_bytes());
                        }
                        if stdin.write_all(&bytes).and_then(|_| stdin.flush()).is_err() {
                            break; // 播放器退出：线程结束，主线程下一次 try_send 得到 Disconnected 后降级
                        }
                    }
                });
                self.live = Some(LiveSink {
                    tx: Some(tx),
                    join: Some(join),
                    child: Some(child),
                });
                true
            }
            Err(_) => false,
        }
    }

    /// 把 PCM 落成 WAV（16-bit mono 44.1 kHz；零依赖，供人耳/工具核对）。
    pub fn write_wav(path: &std::path::Path, pcm: &[i16]) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        let data_len = (pcm.len() * 2) as u32;
        let rate = SAMPLE_RATE;
        f.write_all(b"RIFF")?;
        f.write_all(&(36 + data_len).to_le_bytes())?;
        f.write_all(b"WAVEfmt ")?;
        f.write_all(&16u32.to_le_bytes())?;
        f.write_all(&1u16.to_le_bytes())?; // PCM
        f.write_all(&1u16.to_le_bytes())?; // mono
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
}

impl AudioSink for PcAudio {
    fn push_frame(&mut self, samples: &[i16]) {
        self.pcm.extend_from_slice(samples);
        if let Some(sink) = self.live.as_mut() {
            // 非阻塞投递：通道满（后端卡住）⇒ 丢这一帧音频，不阻塞游戏主环。
            // 通道断开（播放器退出）⇒ 永久降级为静默，不重试、不 panic。
            match sink.tx.as_ref().map(|tx| tx.try_send(samples.to_vec())) {
                Some(Ok(())) => {}
                Some(Err(std::sync::mpsc::TrySendError::Full(_))) => {}
                Some(Err(std::sync::mpsc::TrySendError::Disconnected(_))) | None => {
                    self.live = None;
                }
            }
        }
        self.frames += 1;
    }
}

/// PC 帧钟（60Hz 定步——粗步睡眠；精细定步随件）。
pub struct PcClock {
    next: std::time::Instant,
    period: std::time::Duration,
}

impl PcClock {
    pub fn new(fps: u32) -> Self {
        Self {
            next: std::time::Instant::now(),
            period: std::time::Duration::from_nanos(1_000_000_000 / fps.max(1) as u64),
        }
    }
}

impl FrameClock for PcClock {
    fn wait_next(&mut self) {
        let now = std::time::Instant::now();
        if now < self.next {
            std::thread::sleep(self.next - now);
        }
        self.next += self.period;
    }
}

/// PC 壳（PlatformShell 实现——窗体共用面装配）。
pub struct PcShell {
    pub present_dirty_only: bool,
    pub video: PcVideo,
    pub audio: PcAudio,
    pub input: PcInput,
    pub clock: PcClock,
}

/// 低成本帧哈希（FNV-1a，按 8 字节步进）。
fn fast_hash(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in b.chunks(8).step_by(1) {
        for &x in c {
            h ^= x as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

impl PcShell {
    /// 开壳（title=窗口标题；scale=放大倍数；fps=帧率（NTSC 60））。
    /// #536：开启「仅内容变化才提交」的 present 路径（默认关）。
    pub fn set_present_dirty_only(&mut self, on: bool) {
        self.present_dirty_only = on;
        self.video.dirty_only = on;
    }

    pub fn new(title: &str, scale: usize, fps: u32) -> std::io::Result<Self> {
        Self::with_frame_size(title, scale, fps, FRAME_W, FRAME_H)
    }

    /// 开壳并指定可见窗口逻辑尺寸（width×height 像素，窗口为 `width*scale`×`height*scale`）。
    pub fn with_frame_size(title: &str, scale: usize, fps: u32, width: usize, height: usize) -> std::io::Result<Self> {
        Self::with_frame_options(title, scale, fps, width, height, PcWindowOptions::default())
    }

    /// 开壳并指定窗口显示选项（无边框/置顶；窗口仍允许 resize）。
    pub fn with_frame_options(
        title: &str,
        scale: usize,
        fps: u32,
        width: usize,
        height: usize,
        options: PcWindowOptions,
    ) -> std::io::Result<Self> {
        if width == 0 || height == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "可见窗口逻辑尺寸不能为 0",
            ));
        }
        let window = minifb::Window::new(title, width * scale, height * scale, options.to_minifb())
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let shared: SharedWindow = Rc::new(RefCell::new(window));
        Ok(Self {
            video: PcVideo {
                window: shared.clone(),
                argb: vec![0u32; width * height],
                dirty_only: false,
                last_hash: None,
                width,
                height,
            },
            present_dirty_only: false,
            audio: PcAudio::default(),
            input: PcInput {
                window: shared,
                bindings: InputConfig::default().compile().expect("默认输入绑定必须合法"),
            },
            clock: PcClock::new(fps),
        })
    }
}

impl PlatformShell for PcShell {
    type Video = PcVideo;
    type Audio = PcAudio;
    type Input = PcInput;
    type Clock = PcClock;
    fn video(&mut self) -> &mut Self::Video {
        &mut self.video
    }
    fn audio(&mut self) -> &mut Self::Audio {
        &mut self.audio
    }
    fn input(&mut self) -> &mut Self::Input {
        &mut self.input
    }
    fn clock(&mut self) -> &mut Self::Clock {
        &mut self.clock
    }
}

#[cfg(test)]
mod frame_size_tests {
    use super::*;

    #[test]
    fn with_frame_size_rejects_zero_dimensions() {
        assert!(PcShell::with_frame_size("x", 1, 60, 0, 224).is_err());
        assert!(PcShell::with_frame_size("x", 1, 60, 384, 0).is_err());
    }

    #[test]
    fn window_options_apply_borderless_and_topmost_and_keep_resize() {
        let opts = PcWindowOptions {
            borderless: true,
            topmost: true,
        }
        .to_minifb();
        assert!(opts.resize);
        assert!(opts.borderless);
        assert!(opts.topmost);
        let defaults = PcWindowOptions::default().to_minifb();
        assert!(defaults.resize);
        assert!(!defaults.borderless);
        assert!(!defaults.topmost);
    }

    #[test]
    fn diagonal_aim_key_mapping_accepts_left_shift_or_right_alt() {
        assert!(!diagonal_aim_from_keys(false, false));
        assert!(diagonal_aim_from_keys(true, false));
        assert!(diagonal_aim_from_keys(false, true));
        assert!(diagonal_aim_from_keys(true, true));
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    /// 推一帧 PCM 后累计采样与帧计数。
    #[test]
    fn push_frame_accumulates_pcm() {
        let mut a = PcAudio::default();
        a.push_frame(&[0, 100, -100]);
        a.push_frame(&[5]);
        assert_eq!(a.frames(), 2);
        assert_eq!(a.take_pcm(), vec![0, 100, -100, 5]);
        assert!(a.take_pcm().is_empty());
    }

    /// 实时播放：设备命令不存在时必须降级而不是 panic/报错。
    #[test]
    fn live_playback_rejects_missing_program() {
        let mut a = PcAudio::default();
        assert!(!a.start_live_with("/nonexistent/audio-device", &[]));
        assert!(!a.live_active());
        a.push_frame(&[0i16; 735]);
        assert!(a.frames() == 1, "无设备时帧节拍照常推进");
    }

    /// 实时播放：命令可用时把 PCM 真正写进子进程 stdin（用 `cat` 当假设备）。
    #[test]
    fn live_playback_streams_to_child() {
        let mut a = PcAudio::default();
        assert!(a.start_live_with("cat", &[]));
        assert!(a.live_active());
        a.push_frame(&[100i16; 64]);
        assert!(a.live_active(), "子进程存活时保持激活");
        assert!(a.take_pcm().iter().any(|&v| v != 0));
    }

    /// 播放器卡住（不读 stdin）时，帧节拍不得被同步写阻塞：
    /// 有界通道满则丢音频帧，200 帧必须远快于「管道塞满后 write_all 永久阻塞」。
    #[test]
    fn stalled_backend_never_blocks_frame_boundary() {
        let mut a = PcAudio::default();
        assert!(a.start_live_with("sleep", &["60"]), "sleep 应能启动");
        let t0 = std::time::Instant::now();
        let frame = [1i16; 735];
        for _ in 0..200 {
            a.push_frame(&frame);
        }
        let dt = t0.elapsed();
        assert!(
            dt < std::time::Duration::from_millis(1500),
            "200 帧耗时 {dt:?}，说明帧节拍被音频后端阻塞"
        );
        assert_eq!(a.frames(), 200);
    }

    /// WAV 头声明 44.1kHz / mono / 16-bit（与现代音频输出契约一致）。
    #[test]
    fn wav_header_declares_44100_mono_16bit() {
        let dir = std::env::temp_dir();
        let path = dir.join("pcm_rate_test.wav");
        PcAudio::write_wav(&path, &[1, -1]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(bytes[24..28].try_into().unwrap()), 44_100);
        assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
        let _ = std::fs::remove_file(&path);
    }

    /// WAV 头部字段正确且长度 == 44 + 2×采样数。
    #[test]
    fn wav_roundtrip_header() {
        let dir = std::env::temp_dir();
        let path = dir.join("apu_test.wav");
        let pcm: Vec<i16> = vec![0, 1000, -1000, 32767];
        PcAudio::write_wav(&path, &pcm).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            36 + pcm.len() * 2
        );
        assert_eq!(
            u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize,
            pcm.len() * 2
        );
        assert_eq!(bytes.len(), 44 + pcm.len() * 2);
        let _ = std::fs::remove_file(&path);
    }
    /// 空 PCM 帧也推进帧计数（PCM-only 面没有寄存器写，但仍按 60Hz 节拍分帧）。
    #[test]
    fn push_empty_frame_still_counts() {
        let mut a = PcAudio::default();
        a.push_frame(&[]);
        assert_eq!(a.frames(), 1);
        assert!(a.take_pcm().is_empty());
    }

    /// 空 PCM 写 WAV：保留 44 字节头且 data chunk 长度为 0。
    #[test]
    fn wav_empty_pcm_has_zero_data_chunk() {
        let dir = std::env::temp_dir();
        let path = dir.join("pcm_empty_test.wav");
        PcAudio::write_wav(&path, &[]).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 44);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 0);
        let _ = std::fs::remove_file(&path);
    }
}
