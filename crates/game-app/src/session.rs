//! 应用装配核心：会话持仿真与注入的呈现/音频后端，统一驱动每帧与音频取流。

use game_domain::input::{Buttons, InputFrame};
use game_domain::GameEvent;
use game_platform::PadState;
use game_domain::sound::ToneWrite;
use game_present::{AudioRenderer, Renderer, SceneProjection};
use game_sim::sim::Sim;

use crate::view::{project_scene, screen_kind};

/// 手柄原始位形 → 领域按键意图（bit 序与平台手柄一致）。
pub fn buttons_from_pad_bits(bits: u8) -> Buttons {
    Buttons {
        right: bits & PadState::RIGHT != 0,
        left: bits & PadState::LEFT != 0,
        down: bits & PadState::DOWN != 0,
        up: bits & PadState::UP != 0,
        start: bits & PadState::START != 0,
        select: bits & PadState::SELECT != 0,
        shoot: bits & PadState::B != 0,
        jump: bits & PadState::A != 0,
    }
}

/// 双玩家手柄原始位形 → 领域输入帧。
pub fn input_from_pads(joy1: u8, joy2: u8) -> InputFrame {
    InputFrame {
        held: buttons_from_pad_bits(joy1),
        player2: buttons_from_pad_bits(joy2),
    }
}

/// 应用会话：仿真 + 注入的渲染/场景投影/音频后端。
pub struct SimSession {
    sim: Sim,
    renderer: Box<dyn Renderer>,
    projection: Box<dyn SceneProjection>,
    audio: Box<dyn AudioRenderer>,
    pending_audio: Vec<i16>,
    last_frame: Vec<u8>,
    last_sound_writes: Vec<ToneWrite>,
    smooth: bool,
}

impl SimSession {
    /// 候选后端注入；缺失资产时返回 `None`。
    pub fn new(
        renderer: Box<dyn Renderer>,
        projection: Box<dyn SceneProjection>,
        audio: Box<dyn AudioRenderer>,
    ) -> Option<Self> {
        let sim = Sim::new()?;
        Some(Self::with_sim(sim, renderer, projection, audio, true))
    }

    /// 由已有仿真构造会话（共享同一套注入后端；默认平滑滚动投影）。
    pub fn with_sim(
        sim: Sim,
        renderer: Box<dyn Renderer>,
        projection: Box<dyn SceneProjection>,
        mut audio: Box<dyn AudioRenderer>,
        smooth: bool,
    ) -> Self {
        audio.start();
        Self {
            sim,
            renderer,
            projection,
            audio,
            pending_audio: Vec::new(),
            last_frame: Vec::new(),
            last_sound_writes: Vec::new(),
            smooth,
        }
    }

    /// 步进一帧（领域输入帧）；同帧声音帧写入并合成一帧 PCM。
    pub fn step(&mut self, input: &InputFrame) -> Vec<GameEvent> {
        let events = self.sim.tick(input);
        self.last_sound_writes.clear();
        if let Some(frame) = self.sim.take_sound_frame() {
            self.last_sound_writes = frame.writes.clone();
            for write in frame.writes {
                self.audio.write_tone(write);
            }
        }
        self.audio.render_frame(&mut self.pending_audio);
        events
    }

    /// 按两路手柄原始位形步进一帧。
    pub fn step_pad(&mut self, joy1: u8, joy2: u8) -> Vec<GameEvent> {
        let input = input_from_pads(joy1, joy2);
        self.step(&input)
    }

    /// 原版慢帧（lag）回放：该墙钟帧不推进仿真、不消费输入（状态保持），
    /// 但 APU 照常输出一帧 PCM（对应原版 NMI 在慢帧里仍跑声音引擎）。
    pub fn lag_frame(&mut self) {
        self.last_sound_writes.clear();
        self.audio.render_frame(&mut self.pending_audio);
    }

    /// 渲染当前帧（按滚动视口投影）并缓存 RGB 字节流。
    pub fn render(&mut self) -> &[u8] {
        self.select_screen_assets();
        let scene = project_scene(&self.sim, self.projection.as_mut(), self.smooth);
        let frame = self.renderer.render_scrolled(&scene.0, scene.1, scene.2);
        self.last_frame = frame.rgb;
        &self.last_frame
    }

    /// 用指定渲染器投影并渲染当前帧（例如按房间区域重建截图渲染器）。
    pub fn render_with(&mut self, renderer: &mut dyn Renderer) -> &[u8] {
        let kind = screen_kind(&self.sim);
        let area = self.sim.world().area.raw();
        renderer.select(kind, area);
        let scene = project_scene(&self.sim, self.projection.as_mut(), self.smooth);
        let frame = renderer.render_scrolled(&scene.0, scene.1, scene.2);
        self.last_frame = frame.rgb;
        &self.last_frame
    }

    /// 渲染当前帧的调色板索引面（256×240，每像素 NES 调色板索引 0..=63；与
    /// FCEUX 可见 224 行对应的区域是行 8..=231）。后端不支持索引面时返回 `None`。
    pub fn render_index(&mut self) -> Option<Vec<u8>> {
        self.select_screen_assets();
        let scene = project_scene(&self.sim, self.projection.as_mut(), self.smooth);
        let palette_bytes = self.projection.palette_bytes()?;
        self.renderer
            .render_index(&scene.0, scene.1, scene.2, &palette_bytes)
    }

    fn select_screen_assets(&mut self) {
        let kind = screen_kind(&self.sim);
        let area = self.sim.world().area.raw();
        self.renderer.select(kind, area);
    }

    /// 最近一次渲染的 RGB 字节流（未渲染时为空）。
    pub fn video_frame(&self) -> &[u8] {
        &self.last_frame
    }

    /// 最近一帧 Sim 产生的 SoundFrame 写流（顺序与 SoundFrame 一致）。
    pub fn last_sound_writes(&self) -> &[ToneWrite] {
        &self.last_sound_writes
    }

    /// 取出上次调用之后生成的 PCM 采样。
    pub fn take_audio(&mut self, out: &mut Vec<i16>) {
        out.append(&mut self.pending_audio);
    }

    /// 只读仿真态（测试/观测用）。
    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn sim_mut(&mut self) -> &mut Sim {
        &mut self.sim
    }

    pub fn smooth(&self) -> bool {
        self.smooth
    }
}
