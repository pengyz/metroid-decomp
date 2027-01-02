//! 应用装配核心：会话持仿真与注入的呈现/音频后端，统一驱动每帧与音频取流。
//!
//! 会话按职责拆为子模块：本模块承载核心步进、模式、小地图/视口/相机与访问器，
//! `render.rs` 承载场景投影、叠加层、存档反馈与音频取流，`save.rs` 承载快照/恢复与
//! 存储槽读写。

use std::collections::HashMap;

use game_core::content::installed_content_pack;
use game_core::input::{Buttons, InputFrame};
use game_core::item::ItemKind;
use game_core::modern_input::{EdgeDecoder, ModernButton};
use game_core::sim::Sim;
use game_core::sound::{AudioEvent, ToneWrite};
use game_core::{project_modern_map, GameEvent, MapCell, Mode, ModernMapProjection, Progress};
use game_platform::PadState;
use game_render::{
    AudioRenderer, PageGrid, Renderer, SceneProjection, ViewportGeometry, NES_VIEWPORT, WIDESCREEN_VIEWPORT,
};

use crate::ui::{
    route_pad_input, AreaBanner, PauseKeyHints, PauseMenu, PauseMenuItem, SaveFeedback, SettingsMenu, SettingsMenuItem,
};
use game_core::{project_minimap, Activity, Camera, CameraConfig, GameMode, MapProjection};

mod render;
mod save;

#[cfg(test)]
mod tests;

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
    last_audio_events: Vec<AudioEvent>,
    smooth: bool,
    viewport: ViewportGeometry,
    progress: Progress,
    camera: Camera,
    camera_config: CameraConfig,
    map_open: bool,
    map_overlay_enabled: bool,
    save_feedback: Option<SaveFeedback>,
    area_banner: Option<AreaBanner>,
    last_area: u8,
    pause_hints: PauseKeyHints,
    pause_menu: PauseMenu,
    settings_menu: SettingsMenu,
    settings_open: bool,
    hud_text_enabled: bool,
    save_slot: u8,
    volume: u8,
    scale: u8,
    settings_dirty: bool,
    menu_edges: EdgeDecoder,
    menu_open: bool,
    pending_pause_action: Option<PauseMenuItem>,
    world_page_cache: HashMap<(u8, u8, u8), Option<PageGrid>>,
}

impl SimSession {
    /// 候选后端注入；缺失资产时返回 `None`。
    pub fn new(
        renderer: Box<dyn Renderer>,
        projection: Box<dyn SceneProjection>,
        audio: Box<dyn AudioRenderer>,
    ) -> Option<Self> {
        #[cfg(test)]
        crate::ensure_test_content_pack();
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
        let last_area = sim.world().area.raw();
        Self {
            sim,
            renderer,
            projection,
            audio,
            pending_audio: Vec::new(),
            last_frame: Vec::new(),
            last_sound_writes: Vec::new(),
            last_audio_events: Vec::new(),
            smooth,
            viewport: ViewportGeometry::default(),
            progress: Progress::new(),
            camera: Camera::default(),
            camera_config: CameraConfig::default(),
            map_open: false,
            map_overlay_enabled: false,
            save_feedback: None,
            area_banner: None,
            last_area,
            pause_hints: PauseKeyHints::default(),
            pause_menu: PauseMenu::default(),
            settings_menu: SettingsMenu::default(),
            settings_open: false,
            hud_text_enabled: true,
            save_slot: 0,
            volume: 4,
            scale: crate::ui::SCALE_DEFAULT,
            settings_dirty: false,
            menu_edges: EdgeDecoder::new(),
            menu_open: false,
            pending_pause_action: None,
            world_page_cache: HashMap::new(),
        }
    }

    /// 步进一帧（领域输入帧）；同帧声音帧写入并合成一帧 PCM。
    pub fn step(&mut self, input: &InputFrame) -> Vec<GameEvent> {
        let events = self.sim.tick(input);
        self.last_sound_writes.clear();
        self.last_audio_events.clear();
        if let Some(frame) = self.sim.take_sound_frame() {
            self.last_sound_writes = frame.writes.clone();
            self.last_audio_events = frame.events.clone();
            for event in &frame.events {
                self.audio.write_event(event);
            }
            for write in frame.writes {
                self.audio.write_tone(write);
            }
        }
        self.audio.render_frame(&mut self.pending_audio);
        // 应用层进度：进入游戏内即记录当前区域的当前屏幕格（幂等）。
        if self.sim.mode() == Mode::Game {
            let transitioning = self.sim.door_scroll_status() != 0
                || self.sim.door_entry_status() != 0
                || self.sim.room_load_window_remaining() > 0;
            if !transitioning {
                let mark_area = self.sim.world().area;
                let mark_cell = MapCell::new(
                    u16::from(self.sim.world().viewport.map_x),
                    u16::from(self.sim.world().viewport.map_y),
                );
                let _ = self.progress.minimap_mut().mark(mark_area, mark_cell);
                if let Some(pack) = installed_content_pack() {
                    if let Some(projection) = project_modern_map(&pack, &self.progress, mark_area, Some(mark_cell)) {
                        if let Some(room) = projection.current_room() {
                            for cell in room.cells.clone() {
                                self.progress.minimap_mut().mark(mark_area, cell);
                            }
                        }
                    }
                }
            }
            if let Some(player) = self.sim.player() {
                self.progress.abilities = player.abilities;
                self.progress.energy_tanks = player.energy_tank_count;
                self.progress.missile_tanks = u8::try_from(
                    self.sim
                        .item_history()
                        .entries()
                        .iter()
                        .filter(|id| id.kind == ItemKind::MissileTank)
                        .count(),
                )
                .unwrap_or(u8::MAX);
            }
            // 暂停时冻结现代相机（不推进跟随/平滑）。
            if !self.sim.paused() {
                self.map_open = false;
                if let Some(player) = self.sim.player() {
                    let layout = self.sim.room_layout();
                    let room_width = layout.columns.saturating_mul(8);
                    let room_height = layout.rows.saturating_mul(8);
                    // 相机按可见视口几何（宽×高，NES 默认 256×224）跟随；
                    // 帧缓冲高度 240 的 y_first 可见窗裁剪由呈现层完成。
                    self.camera.follow(
                        clamp_u16(player.position.x),
                        clamp_u16(player.position.y),
                        room_width,
                        room_height,
                        self.viewport,
                        self.camera_config,
                    );
                }
            }
        } else {
            // 离开游戏内（标题/密码/游戏结束）时清空本次会话的应用层进度，
            // 避免上一局的小地图探索泄漏到新一局/存档。
            self.progress = Progress::new();
            self.map_open = false;
        }
        self.update_area_banner();
        events
    }

    fn update_area_banner(&mut self) {
        if self.sim.mode() != Mode::Game {
            self.area_banner = None;
            self.last_area = self.sim.world().area.raw();
            return;
        }
        let area = self.sim.world().area.raw();
        if area != self.last_area {
            self.last_area = area;
            self.area_banner = game_core::content::installed_area_definition(area)
                .map(|definition| definition.name)
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
                .map(AreaBanner::new);
            return;
        }
        if let Some(banner) = self.area_banner.as_mut() {
            banner.tick();
            if !banner.active() {
                self.area_banner = None;
            }
        }
    }

    /// 取走暂停菜单本帧触发的动作（由组合根执行保存/读取；每帧最多一次）。
    pub fn take_pause_menu_action(&mut self) -> Option<PauseMenuItem> {
        self.pending_pause_action.take()
    }

    /// 按两路手柄原始位形步进一帧（按当前活动做输入路由；默认 Explore 原样透传）。
    ///
    /// 暂停（非暂停地图）时用现代边沿语义处理暂停菜单：上/下切换 SAVE/LOAD，
    /// 确认键（A/jump）产生一次待取动作；START 仍由仿真恢复游戏。
    /// 进入暂停的首帧只把当前按住的键写入边沿历史（丢弃首帧边沿），
    /// 避免按住 A/上/下跨帧进入暂停时被当成新的按下沿而自动触发动作；
    /// 若同一帧内 START 已恢复游戏，则丢弃该帧产生的待取动作。
    pub fn step_pad(&mut self, joy1: u8, joy2: u8) -> Vec<GameEvent> {
        let activity = self.activity_for_input();
        if activity == Activity::Paused {
            if !self.menu_open {
                self.menu_open = true;
                self.pause_menu = PauseMenu::default();
                self.settings_menu = SettingsMenu::default();
                self.settings_open = false;
                self.pending_pause_action = None;
                self.menu_edges = EdgeDecoder::new();
                // 首帧按住视为按下沿；这里只记录历史并丢弃首帧边沿。
                self.menu_edges.decode(buttons_from_pad_bits(joy1));
            } else {
                let edges = self.menu_edges.decode(buttons_from_pad_bits(joy1));
                let start_pressed = edges.is_pressed(ModernButton::Start);
                if self.settings_open {
                    if edges.is_pressed(ModernButton::Up) {
                        self.settings_menu.previous();
                    } else if edges.is_pressed(ModernButton::Down) {
                        self.settings_menu.next();
                    }
                    if edges.is_pressed(ModernButton::Jump) && !start_pressed {
                        match self.settings_menu.selected() {
                            SettingsMenuItem::MapOverlay => {
                                let enabled = self.map_overlay_enabled;
                                self.set_map_overlay_enabled(!enabled);
                                self.settings_dirty = true;
                            }
                            SettingsMenuItem::HudText => {
                                self.hud_text_enabled = !self.hud_text_enabled;
                                self.settings_dirty = true;
                            }
                            SettingsMenuItem::SaveSlot => {
                                self.save_slot = (self.save_slot + 1) % game_core::save::SAVE_SLOT_COUNT;
                                self.settings_dirty = true;
                            }
                            SettingsMenuItem::Volume => {
                                self.volume = (self.volume + 1) % crate::ui::VOLUME_LEVELS;
                                self.settings_dirty = true;
                            }
                            SettingsMenuItem::Scale => {
                                self.scale = if self.scale >= crate::ui::SCALE_MAX {
                                    crate::ui::SCALE_MIN
                                } else {
                                    self.scale.saturating_add(1).max(crate::ui::SCALE_MIN)
                                };
                                self.settings_dirty = true;
                            }
                            SettingsMenuItem::Widescreen => {
                                self.set_widescreen(!self.widescreen());
                                self.settings_dirty = true;
                            }
                            SettingsMenuItem::Back => {
                                self.settings_open = false;
                            }
                        }
                    }
                } else {
                    if edges.is_pressed(ModernButton::Up) {
                        self.pause_menu.previous();
                    } else if edges.is_pressed(ModernButton::Down) {
                        self.pause_menu.next();
                    }
                    if edges.is_pressed(ModernButton::Jump) && !start_pressed {
                        match self.pause_menu.selected() {
                            PauseMenuItem::Save | PauseMenuItem::Load => {
                                self.pending_pause_action = Some(self.pause_menu.selected());
                            }
                            PauseMenuItem::Settings => {
                                self.settings_open = true;
                                self.settings_menu = SettingsMenu::default();
                            }
                        }
                    }
                }
            }
        } else {
            self.menu_open = false;
            self.settings_open = false;
            self.pending_pause_action = None;
            self.menu_edges.reset();
        }
        let (joy1, joy2) = route_pad_input(activity, joy1, joy2);
        let input = input_from_pads(joy1, joy2);
        let events = self.step(&input);
        if self.activity_for_input() != Activity::Paused {
            self.menu_open = false;
            self.settings_open = false;
            self.pending_pause_action = None;
            self.menu_edges.reset();
        }
        events
    }

    /// 原版慢帧（lag）回放：该墙钟帧不推进仿真、不消费输入（状态保持），
    /// 但 APU 照常输出一帧 PCM（对应原版 NMI 在慢帧里仍跑声音引擎）。
    pub fn lag_frame(&mut self) {
        self.last_sound_writes.clear();
        self.last_audio_events.clear();
        self.audio.render_frame(&mut self.pending_audio);
        self.update_area_banner();
    }

    /// 顶层模式（由规则内核的模式与暂停/门过渡/载房/死亡只读状态推导；不改变模拟 tick）。
    pub fn game_mode(&self) -> GameMode {
        GameMode::derive(
            self.sim.mode(),
            self.sim.paused(),
            self.map_open,
            self.sim.door_scroll_status() != 0 || self.sim.door_entry_status() != 0,
            self.sim.room_load_window_remaining() > 0,
            self.sim.player().is_some_and(|player| player.action.is_dead_like()),
        )
    }

    /// 应用层活动状态（由顶层模式派生；不改变模拟 tick）。
    pub fn activity(&self) -> Activity {
        self.activity_for_input()
    }

    /// 暂停菜单提示所用的键名标签（由组合根按重绑定后的输入配置注入）。
    pub fn set_pause_key_hints(&mut self, hints: PauseKeyHints) {
        self.pause_hints = hints;
    }

    /// 当前暂停菜单提示键名。
    pub fn pause_key_hints(&self) -> &PauseKeyHints {
        &self.pause_hints
    }

    fn activity_for_input(&self) -> Activity {
        self.game_mode().activity()
    }

    /// 暂停大地图是否打开。
    pub fn map_open(&self) -> bool {
        self.map_open
    }

    /// 暂停中切换大地图（仅在已启用地图叠加且暂停态生效；非暂停/过渡态/未启用忽略）。
    pub fn toggle_map(&mut self) {
        if self.map_overlay_enabled && self.activity_for_input().is_paused() {
            self.map_open = !self.map_open;
            if self.map_open {
                self.settings_open = false;
            }
        }
    }

    /// 启用/关闭地图叠加（实时小地图与暂停大地图；默认关闭，不改变现有像素）。
    ///
    /// 关闭时同步关闭已打开的暂停大地图，保证 `Map` 状态不变量不被打破。
    pub fn set_map_overlay_enabled(&mut self, enabled: bool) {
        self.map_overlay_enabled = enabled;
        if !enabled {
            self.map_open = false;
        }
    }

    /// 地图叠加是否启用。
    pub fn map_overlay_enabled(&self) -> bool {
        self.map_overlay_enabled
    }

    /// 启用/关闭左下角 HUD 文本读数（默认开启）。
    pub fn set_hud_text_enabled(&mut self, enabled: bool) {
        self.hud_text_enabled = enabled;
    }

    /// HUD 文本读数是否启用。
    pub fn hud_text_enabled(&self) -> bool {
        self.hud_text_enabled
    }

    /// 设置暂停菜单 SAVE/LOAD 使用的存档槽（0..SAVE_SLOT_COUNT）。
    pub fn set_save_slot(&mut self, slot: u8) {
        self.save_slot = slot % game_core::save::SAVE_SLOT_COUNT;
    }

    /// 当前暂停菜单 SAVE/LOAD 使用的存档槽。
    #[must_use]
    pub fn save_slot(&self) -> u8 {
        self.save_slot
    }

    /// 当前音量档位（0..=4，4=100%）。
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.volume
    }

    /// 注入启动配置的音量档位（越界值钳制到最高档；CLI/config 已校验 0..=4）。
    pub fn set_volume(&mut self, volume: u8) {
        self.volume = volume.min(crate::ui::VOLUME_MAX);
    }

    /// 当前窗口显示缩放档位（1..=4 倍）。
    #[must_use]
    pub fn scale(&self) -> u8 {
        self.scale
    }

    /// 注入启动配置或 CLI 的显示缩放（越界钳制到 1..=4）。
    pub fn set_scale(&mut self, scale: u8) {
        self.scale = scale.clamp(crate::ui::SCALE_MIN, crate::ui::SCALE_MAX);
    }

    /// 取走本帧设置菜单是否修改了界面开关（供组合根写回配置；每帧最多一次）。
    pub fn take_settings_changed(&mut self) -> bool {
        std::mem::take(&mut self.settings_dirty)
    }

    /// 配置写回失败时重新置位，使后续帧可以重试持久化（不改变当前运行状态）。
    pub fn mark_settings_changed(&mut self) {
        self.settings_dirty = true;
    }

    /// 只读仿真态（测试/观测用）。
    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn sim_mut(&mut self) -> &mut Sim {
        &mut self.sim
    }

    /// 转发设置独立现代输入层（Phase 1；默认 false）。
    pub fn set_modern_input(&mut self, input: game_core::ModernInput) {
        self.sim.set_modern_input(input);
    }

    /// 转发读取独立现代输入层。
    pub fn modern_input(&self) -> game_core::ModernInput {
        self.sim.modern_input()
    }

    pub fn smooth(&self) -> bool {
        self.smooth
    }

    /// 当前可见视口几何（默认 NES 256×224）。
    pub fn viewport(&self) -> ViewportGeometry {
        self.viewport
    }

    /// 设置可见视口几何（透传到渲染后端：帧缓冲宽=width、高=240）。
    pub fn set_viewport(&mut self, geometry: ViewportGeometry) {
        self.viewport = geometry;
    }

    /// 当前是否使用宽屏可见视口（384×224）。
    #[must_use]
    pub fn widescreen(&self) -> bool {
        self.viewport == WIDESCREEN_VIEWPORT
    }

    /// 设置宽屏可见视口开关（同时更新会话视口几何）。
    pub fn set_widescreen(&mut self, enabled: bool) {
        self.set_viewport(if enabled { WIDESCREEN_VIEWPORT } else { NES_VIEWPORT });
    }

    /// 应用层进度（已探索房间；进入游戏内房间即记录）。
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// 当前应用层相机位置（现代相机，世界像素）。
    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// 设置相机跟随配置（死区/平滑）。
    pub fn set_camera_config(&mut self, config: CameraConfig) {
        self.camera_config = config;
    }

    /// 当前区域小地图投影（每区 32×32 已探索位图 + 当前屏幕格）。
    pub fn map_projection(&self) -> Option<MapProjection> {
        let world = self.sim.world();
        let current = MapCell::new(u16::from(world.viewport.map_x), u16::from(world.viewport.map_y));
        Some(project_minimap(&self.progress.minimap, world.area, Some(current)))
    }

    /// 现代地图投影：房间语义分组 + 三态/标记/当前格（快照仍需 `ContentPack`）。
    pub fn modern_map_projection(&self) -> Option<ModernMapProjection> {
        let pack = installed_content_pack()?;
        let world = self.sim.world();
        let current = MapCell::new(u16::from(world.viewport.map_x), u16::from(world.viewport.map_y));
        project_modern_map(&pack, &self.progress, world.area, Some(current))
    }
}

/// 世界像素坐标（i32）→ 相机跟随用 u16（负值夹 0，超上限夹 u16::MAX）。
fn clamp_u16(value: i32) -> u16 {
    u16::try_from(value.max(0)).unwrap_or(u16::MAX)
}
