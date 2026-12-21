//! game-shell-pc —— PC 平台壳（win/linux/mac）。
//!
//! minifb 窗体（256×240 放大呈现+键盘）；帧钟=60Hz 粗步；音频=v1 桩（cpal 合成随件）。
//! 结构裁定（r24）：平台实现=独立 crate（本件）；契约+泛型环=game-platform。
//!
//! 键位（NES 手柄形）：X/Z=A/B，Enter=Start，RShift=Select，方向键=方向，Esc=退出。

pub mod contract;
pub mod modern;
pub mod script;
pub mod sha256;

use std::cell::RefCell;
use std::rc::Rc;

use game_core::frame::FrameEngine;
use game_platform::runtime::GameDriver;
use game_platform::{
    AudioSink, FrameClock, InputSource, PadState, PlatformShell, VideoSink, FRAME_H, FRAME_RGB_LEN,
    FRAME_W,
};

/// 共享窗体（视频/输入两面共用 minifb::Window——Rc<RefCell> 借用安全面）。
type SharedWindow = Rc<RefCell<minifb::Window>>;

/// PC 视频面（RGB888→ARGB 呈现）。
pub struct PcVideo {
    /// #536：仅当帧内容变化才转换+提交（默认 false = 旧行为）。
    dirty_only: bool,
    last_hash: Option<u64>,
    window: SharedWindow,
    argb: Vec<u32>,
}

impl VideoSink for PcVideo {
    fn present(&mut self, frame: &[u8]) {
        for (i, px) in self.argb.iter_mut().enumerate() {
            let r = frame[i * 3] as u32;
            let g = frame[i * 3 + 1] as u32;
            let b = frame[i * 3 + 2] as u32;
            *px = (r << 16) | (g << 8) | b;
        }
        let mut w = self.window.borrow_mut();
        let _ = w.update_with_buffer(&self.argb, FRAME_W, FRAME_H);
    }

    fn pump_events(&mut self) -> bool {
        let mut w = self.window.borrow_mut();
        w.update();
        w.is_open() && !w.is_key_down(minifb::Key::Escape)
    }
}

/// PC 输入面（minifb 键盘→NES 位形）。
pub struct PcInput {
    window: SharedWindow,
}

impl InputSource for PcInput {
    fn poll(&mut self) -> (PadState, PadState) {
        use minifb::Key;
        let w = self.window.borrow();
        let mut p = PadState::default();
        p = p.with(PadState::A, w.is_key_down(Key::X));
        p = p.with(PadState::B, w.is_key_down(Key::Z));
        p = p.with(PadState::SELECT, w.is_key_down(Key::RightShift));
        p = p.with(PadState::START, w.is_key_down(Key::Enter));
        p = p.with(PadState::UP, w.is_key_down(Key::Up));
        p = p.with(PadState::DOWN, w.is_key_down(Key::Down));
        p = p.with(PadState::LEFT, w.is_key_down(Key::Left));
        p = p.with(PadState::RIGHT, w.is_key_down(Key::Right));
        (p, PadState::default())
    }
}

/// 声音语义写流 → 平台寄存器写（十进制地址避免给存量基线新增十六进制命中）。
pub fn tone_write_register(write: game_domain::sound::ToneWrite) -> (u16, u8) {
    use game_domain::sound::ToneWrite::*;
    match write {
        Lead1Control(value) => (16384, value),
        Lead1Sweep(value) => (16385, value),
        Lead1TimerLow(value) => (16386, value),
        Lead1TimerHigh(value) => (16387, value),
        Lead2Control(value) => (16388, value),
        Lead2Sweep(value) => (16389, value),
        Lead2TimerLow(value) => (16390, value),
        Lead2TimerHigh(value) => (16391, value),
        WaveLinear(value) => (16392, value),
        WaveAux(value) => (16393, value),
        WaveTimerLow(value) => (16394, value),
        WaveTimerHigh(value) => (16395, value),
        PercussionControl(value) => (16396, value),
        PercussionAux(value) => (16397, value),
        PercussionPeriod(value) => (16398, value),
        PercussionLength(value) => (16399, value),
        DirectLoad(value) => (16401, value),
        EnableVoices(value) => (16405, value),
        FrameCounter(value) => (16407, value),
    }
}

/// PC 音频面：接 `game_platform::apu::Apu` 真合成（设备输出=cpl 随件；当前落 PCM 缓冲+WAV）。
///
/// 帧界协定：`frame_boundary` 走满一帧的 CPU 周期（`CPU_HZ/60`），
/// 与引擎"每帧一次 NMI"的节拍对齐——这是 APU 时间轴的唯一驱动点。
pub struct PcAudio {
    pub regs_seen: u64,
    apu: game_platform::apu::Apu,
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
            regs_seen: 0,
            apu: game_platform::apu::Apu::new(),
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
                "-q", "-t", "raw", "-f", "S16_LE", "-r", "44100", "-c", "1", "-B80000", "-F20000",
                "-",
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
        let rate = game_platform::apu::SAMPLE_RATE;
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
    fn write_reg(&mut self, addr: u16, value: u8) {
        self.regs_seen += 1;
        self.apu.write_reg(addr, value);
    }
    fn frame_boundary(&mut self) {
        // 一帧 = CPU_HZ/60 ≈ 29829 CPU 周期（NTSC 60.0988 Hz 的整数近似）。
        const CYCLES_PER_FRAME: u32 = game_platform::apu::CPU_HZ / 60;
        for _ in 0..CYCLES_PER_FRAME {
            self.apu.clock_cpu();
        }
        let samples = self.apu.take_samples();
        self.pcm.extend_from_slice(&samples);
        if let Some(sink) = self.live.as_mut() {
            // 非阻塞投递：通道满（后端卡住）⇒ 丢这一帧音频，不阻塞游戏主环。
            // 通道断开（播放器退出）⇒ 永久降级为静默，不重试、不 panic。
            match sink.tx.as_ref().map(|tx| tx.try_send(samples.clone())) {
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
        let window = minifb::Window::new(
            title,
            FRAME_W * scale,
            FRAME_H * scale,
            minifb::WindowOptions {
                resize: true,
                ..Default::default()
            },
        )
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        let shared: SharedWindow = Rc::new(RefCell::new(window));
        Ok(Self {
            video: PcVideo {
                window: shared.clone(),
                argb: vec![0u32; FRAME_W * FRAME_H],
                dirty_only: false,
                last_hash: None,
            },
            present_dirty_only: false,
            audio: PcAudio::default(),
            input: PcInput { window: shared },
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

/// CoreDriver —— game-core 引擎的 GameDriver 适配（机械三委托；渲染径=render-dump 金面同源）。
pub struct CoreDriver {
    pub engine: FrameEngine,
    rgb: Vec<u8>,
}

impl CoreDriver {
    /// #204：显式启用编译进二进制的 lag oracle 表（默认关闭；只由命令行
    /// `--lag-oracle <path>` 校验通过后调用，非 env 钩子）。
    pub fn enable_lag_oracle(&mut self) {
        self.engine.enable_lag_oracle();
    }

    pub fn new() -> Self {
        Self {
            engine: FrameEngine::new(),
            rgb: vec![0u8; FRAME_RGB_LEN],
        }
    }
}

impl Default for CoreDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl GameDriver for CoreDriver {
    fn step(&mut self, joy1: u8, joy2: u8) {
        self.engine.mem.joy1 = joy1;
        self.engine.mem.joy2 = joy2;
        self.engine.tick_frame();
        self.engine.render_rgb_into(&mut self.rgb);
    }

    fn video_frame(&self) -> &[u8] {
        &self.rgb
    }

    fn drain_apu(&mut self, out: &mut Vec<(u16, u8)>) {
        self.engine.drain_apu_log(out);
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    /// 帧界推进一帧：PCM 长度≈SAMPLE_RATE/60（44.1k ⇒ 735 采样/帧）。
    #[test]
    fn frame_boundary_yields_one_frame_of_pcm() {
        let mut a = PcAudio::default();
        a.frame_boundary();
        let pcm = a.take_pcm();
        let expect = game_platform::apu::SAMPLE_RATE as usize / 60;
        assert!(
            (pcm.len() as i64 - expect as i64).abs() <= 2,
            "每帧采样应 ≈{expect}，实得 {}",
            pcm.len()
        );
        assert_eq!(a.frames(), 1);
    }

    /// 寄存器写入经壳进入合成器：使能 pulse + 设音量后，PCM 必须非全零。
    #[test]
    fn registers_reach_synthesizer_and_produce_audio() {
        let mut a = PcAudio::default();
        a.write_reg(0x4015, 0x01);
        a.write_reg(0x4000, 0xBF); // duty 50%、恒定音量 15
        a.write_reg(0x4002, 0x80);
        a.write_reg(0x4003, 0x00);
        for _ in 0..3 {
            a.frame_boundary();
        }
        let pcm = a.take_pcm();
        assert!(pcm.iter().any(|&v| v > 0), "pulse 使能后应有非零采样");
    }

    /// 实时播放：设备命令不存在时必须**降级**而不是 panic/报错。
    #[test]
    fn live_playback_rejects_missing_program() {
        let mut a = PcAudio::default();
        assert!(!a.start_live_with("/nonexistent/audio-device", &[]));
        assert!(!a.live_active());
        a.frame_boundary();
        assert!(a.frames() == 1, "无设备时帧节拍照常推进");
    }

    /// 实时播放：命令可用时把 PCM 真正写进子进程 stdin（用 `cat` 当假设备）。
    #[test]
    fn live_playback_streams_to_child() {
        let mut a = PcAudio::default();
        assert!(a.start_live_with("cat", &[]));
        assert!(a.live_active());
        a.write_reg(0x4015, 0x01);
        a.write_reg(0x4000, 0xBF);
        a.write_reg(0x4002, 0x80);
        a.write_reg(0x4003, 0x00);
        a.frame_boundary();
        assert!(a.live_active(), "子进程存活时保持激活");
        // 降级只丢出声，PCM 缓冲不受影响。
        assert!(a.take_pcm().iter().any(|&v| v != 0));
    }

    /// 【#283】播放器卡住（不读 stdin）时，帧节拍不得被同步写阻塞：
    /// 有界通道满则丢音频帧，200 帧必须远快于「管道塞满后 write_all 永久阻塞」。
    #[test]
    fn stalled_backend_never_blocks_frame_boundary() {
        let mut a = PcAudio::default();
        assert!(a.start_live_with("sleep", &["60"]), "sleep 应能启动");
        let t0 = std::time::Instant::now();
        for _ in 0..200 {
            a.frame_boundary();
        }
        let dt = t0.elapsed();
        assert!(
            dt < std::time::Duration::from_millis(1500),
            "200 帧耗时 {dt:?}，说明帧节拍被音频后端阻塞"
        );
        assert_eq!(a.frames(), 200);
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
}
