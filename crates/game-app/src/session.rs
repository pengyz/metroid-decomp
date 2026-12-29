//! 应用装配核心：会话持仿真与注入的呈现/音频后端，统一驱动每帧与音频取流。

use std::collections::HashMap;

use game_core::sim::Sim;
use game_domain::input::{Buttons, InputFrame};
use game_domain::item::ItemKind;
use game_domain::sound::ToneWrite;
use game_domain::{
    check_slot, GameEvent, MapCell, Mode, Progress, RunState, SaveError, SaveSnapshotV3, SaveStorage, SaveWorldData,
};
use game_platform::PadState;
use game_render::{AudioRenderer, Overlay, PageGrid, Renderer, Scene, SceneProjection, ViewportGeometry};

use crate::ui::{minimap_overlays, pause_map_overlays, route_pad_input, save_feedback_overlays, SaveFeedback};
use crate::view::{screen_kind, screen_view_wide};
use game_engine::{project_minimap, Activity, Camera, CameraConfig, GameMode, MapProjection};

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
    viewport: ViewportGeometry,
    progress: Progress,
    camera: Camera,
    camera_config: CameraConfig,
    map_open: bool,
    map_overlay_enabled: bool,
    save_feedback: Option<SaveFeedback>,
    world_page_cache: HashMap<(u8, u8, u8), Option<PageGrid>>,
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
            viewport: ViewportGeometry::default(),
            progress: Progress::new(),
            camera: Camera::default(),
            camera_config: CameraConfig::default(),
            map_open: false,
            map_overlay_enabled: false,
            save_feedback: None,
            world_page_cache: HashMap::new(),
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
        // 应用层进度：进入游戏内即记录当前区域的当前屏幕格（幂等）。
        if self.sim.mode() == Mode::Game {
            self.progress.minimap_mut().mark(
                self.sim.world().area,
                MapCell::new(
                    u16::from(self.sim.world().viewport.map_x),
                    u16::from(self.sim.world().viewport.map_y),
                ),
            );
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
        events
    }

    /// 按两路手柄原始位形步进一帧（按当前活动做输入路由；默认 Explore 原样透传）。
    pub fn step_pad(&mut self, joy1: u8, joy2: u8) -> Vec<GameEvent> {
        let (joy1, joy2) = route_pad_input(self.activity_for_input(), joy1, joy2);
        let input = input_from_pads(joy1, joy2);
        self.step(&input)
    }

    /// 原版慢帧（lag）回放：该墙钟帧不推进仿真、不消费输入（状态保持），
    /// 但 APU 照常输出一帧 PCM（对应原版 NMI 在慢帧里仍跑声音引擎）。
    pub fn lag_frame(&mut self) {
        self.last_sound_writes.clear();
        self.audio.render_frame(&mut self.pending_audio);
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

    fn activity_for_input(&self) -> Activity {
        self.game_mode().activity()
    }

    /// 暂停大地图是否打开。
    pub fn map_open(&self) -> bool {
        self.map_open
    }

    /// 暂停中切换大地图（仅在暂停态生效；非暂停/过渡态忽略）。
    pub fn toggle_map(&mut self) {
        if self.activity_for_input().is_paused() {
            self.map_open = !self.map_open;
        }
    }

    /// 启用/关闭地图叠加（实时小地图与暂停大地图；默认关闭，不改变现有像素）。
    pub fn set_map_overlay_enabled(&mut self, enabled: bool) {
        self.map_overlay_enabled = enabled;
    }

    /// 地图叠加是否启用。
    pub fn map_overlay_enabled(&self) -> bool {
        self.map_overlay_enabled
    }

    /// 记录一次保存成功反馈（绿色，30 帧后自动消失）。
    pub fn notify_saved(&mut self) {
        self.save_feedback = Some(SaveFeedback::saved());
    }

    /// 记录一次读档成功反馈（蓝色，30 帧后自动消失）。
    pub fn notify_loaded(&mut self) {
        self.save_feedback = Some(SaveFeedback::loaded());
    }

    /// 记录一次保存/读档失败反馈（红色，30 帧后自动消失）。
    pub fn notify_failed(&mut self) {
        self.save_feedback = Some(SaveFeedback::failed());
    }

    /// 当前存档/读档反馈（仍在显示时存在）。
    pub fn save_feedback(&self) -> Option<SaveFeedback> {
        self.save_feedback
    }

    /// 当前帧的语义叠加层（地图叠加 + 存档反馈；坐标相对可见视口）。
    pub fn scene_overlays(&self) -> Vec<Overlay> {
        let mut overlays = Vec::new();
        if self.map_overlay_enabled {
            if let Some(projection) = self.map_projection() {
                if projection.current.is_some() || !projection.explored.is_empty() {
                    if self.activity().is_map() {
                        overlays.extend(pause_map_overlays(
                            self.viewport.width,
                            self.viewport.height,
                            &projection,
                        ));
                    } else {
                        overlays.extend(minimap_overlays(self.viewport.width, &projection));
                    }
                }
            }
        }
        if let Some(feedback) = self.save_feedback.as_ref() {
            overlays.extend(save_feedback_overlays(feedback));
        }
        overlays
    }

    fn tick_save_feedback(&mut self) {
        if let Some(feedback) = self.save_feedback.as_mut() {
            feedback.tick();
            if !feedback.active() {
                self.save_feedback = None;
            }
        }
    }

    /// 投影当前帧场景：宽视口走连续世界取景，窄视口走 NES 单屏取景。
    fn project_current_scene(&mut self) -> (Scene, i32, i32) {
        let (view, wide) = screen_view_wide(&self.sim, self.smooth, self.viewport.width, &mut self.world_page_cache);
        match wide.as_ref() {
            Some(wide) => self.projection.project_wide(&view, wide),
            None => self.projection.project(&view),
        }
    }

    /// 渲染当前帧（按滚动视口投影）并缓存 RGB 字节流。
    pub fn render(&mut self) -> &[u8] {
        self.select_screen_assets();
        let mut scene = self.project_current_scene();
        scene.0.overlays = self.scene_overlays();
        let frame = self
            .renderer
            .render_scrolled_viewport(&scene.0, scene.1, scene.2, self.viewport);
        self.tick_save_feedback();
        self.last_frame = frame.rgb;
        &self.last_frame
    }

    /// 用指定渲染器投影并渲染当前帧（例如按房间区域重建截图渲染器）。
    pub fn render_with(&mut self, renderer: &mut dyn Renderer) -> &[u8] {
        let kind = screen_kind(&self.sim);
        let area = self.sim.world().area.raw();
        renderer.select(kind, area);
        let mut scene = self.project_current_scene();
        scene.0.overlays = self.scene_overlays();
        let frame = renderer.render_scrolled_viewport(&scene.0, scene.1, scene.2, self.viewport);
        self.tick_save_feedback();
        self.last_frame = frame.rgb;
        &self.last_frame
    }

    /// 渲染当前帧的调色板索引面（256×240，每像素 NES 调色板索引 0..=63；与
    /// FCEUX 可见 224 行对应的区域是行 8..=231）。后端不支持索引面时返回 `None`。
    pub fn render_index(&mut self) -> Option<Vec<u8>> {
        self.select_screen_assets();
        let scene = self.project_current_scene();
        let palette_bytes = self.projection.palette_bytes()?;
        self.renderer.render_index(&scene.0, scene.1, scene.2, &palette_bytes)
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

    /// 当前可见视口几何（默认 NES 256×224）。
    pub fn viewport(&self) -> ViewportGeometry {
        self.viewport
    }

    /// 设置可见视口几何（透传到渲染后端：帧缓冲宽=width、高=240）。
    pub fn set_viewport(&mut self, geometry: ViewportGeometry) {
        self.viewport = geometry;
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

    /// 当前状态的可持久化快照（仅游戏内稳定态：房间/玩家存在且不在载房/门过渡/
    /// 电梯运行/等待计时/入场锁/Tourian 逃逸计时中）。
    pub fn snapshot(&self) -> Option<SaveSnapshotV3> {
        if !self.sim.is_stable_for_snapshot() {
            return None;
        }
        let player = self.sim.player()?;
        let world = self.sim.world();
        let room = world.room?;
        let progress = self.sim.progress();
        Some(SaveSnapshotV3::from_parts(
            SaveWorldData {
                kraid_status: progress.kraid_status(),
                ridley_status: progress.ridley_status(),
                bridge_spawned: progress.bridge_spawned(),
                item_history: self.sim.item_history().entries().to_vec(),
                missile_tanks: self.progress.missile_tanks,
                minimap: self.progress.minimap.clone(),
                legacy_explored: Vec::new(),
            },
            RunState {
                area: world.area,
                room,
                map_x: world.viewport.map_x,
                map_y: world.viewport.map_y,
                scroll_x: world.viewport.scroll_x,
                scroll_y: world.viewport.scroll_y,
                display_page: world.scroll.display_page,
                direction: world.viewport.direction,
                scroll_blocks: world.scroll.scroll_blocks,
                paused: self.sim.paused(),
                player: player.export_snapshot(),
                camera_x: self.camera.position_x,
                camera_y: self.camera.position_y,
            },
        ))
    }

    /// 从快照恢复会话（重建仿真房间/玩家/相机/进度；失败不改状态）。
    pub fn restore_snapshot(&mut self, snapshot: &SaveSnapshotV3) -> bool {
        if !self.sim.restore_snapshot(snapshot) {
            return false;
        }
        self.progress.minimap = snapshot.world.minimap.clone();
        self.progress.abilities = snapshot.run.player.abilities;
        self.progress.energy_tanks = snapshot.run.player.energy_tank_count;
        self.progress.missile_tanks = snapshot.world.missile_tanks;
        self.camera = Camera::new(snapshot.run.camera_x, snapshot.run.camera_y);
        self.map_open = false;
        // v1/v2 旧档的探索房间列表迁移：房号 → 该房号在世界图中的全部屏幕格，
        // 按房间所属区域写入各自的小地图（旧档的 `explored` 列表跨区累积）。
        // v2 有屏幕格时当前区以屏幕格为准，解码器只保留其余区的房间列表。
        let area = snapshot.run.area;
        for room in &snapshot.world.legacy_explored {
            for map_y in 0..game_core::world::WORLD_MAP_ROWS {
                for map_x in 0..game_core::world::WORLD_MAP_COLUMNS {
                    if game_core::world::world_room_number(map_x, map_y) == Some(room.index) {
                        self.progress
                            .minimap_mut()
                            .mark(room.area, MapCell::new(u16::from(map_x), u16::from(map_y)));
                    }
                }
            }
        }
        self.progress.minimap_mut().mark(
            area,
            MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y)),
        );
        true
    }

    /// 保存到存储槽位。
    pub fn save_to(&self, storage: &mut dyn SaveStorage, slot: u8) -> Result<(), SaveError> {
        check_slot(slot)?;
        let snapshot = match self.snapshot() {
            Some(snapshot) => snapshot,
            None if self.sim.mode() != Mode::Game => {
                return Err(SaveError::Storage("尚未进入游戏内，无法保存".to_string()));
            }
            None => return Err(SaveError::Storage("当前处于房间过渡或特殊状态，无法保存".to_string())),
        };
        storage.save_slot(slot, &snapshot.encode())
    }

    /// 从存储槽位读取并恢复；槽位不存在返回 `Ok(false)`。
    pub fn load_from(&mut self, storage: &mut dyn SaveStorage, slot: u8) -> Result<bool, SaveError> {
        check_slot(slot)?;
        let Some(bytes) = storage.load_slot(slot)? else {
            return Ok(false);
        };
        let snapshot = SaveSnapshotV3::decode(&bytes)?;
        if self.restore_snapshot(&snapshot) {
            Ok(true)
        } else {
            Err(SaveError::Storage("存档房间数据不可用".to_string()))
        }
    }

    /// 当前区域小地图投影（每区 32×32 已探索位图 + 当前屏幕格）。
    pub fn map_projection(&self) -> Option<MapProjection> {
        let world = self.sim.world();
        let current = MapCell::new(u16::from(world.viewport.map_x), u16::from(world.viewport.map_y));
        Some(project_minimap(&self.progress.minimap, world.area, Some(current)))
    }
}

/// 世界像素坐标（i32）→ 相机跟随用 u16（负值夹 0，超上限夹 u16::MAX）。
fn clamp_u16(value: i32) -> u16 {
    u16::try_from(value.max(0)).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::SaveFeedbackKind;
    use game_core::player::Player;
    use game_domain::{AbilitySet, AreaId, Facing, ItemId, ItemKind, PlayerAction, Position, RoomKey};
    use game_engine::InGamePhase;
    use game_render::{
        Frame, Overlay, Rgb, Scene, ScreenKind, ScreenView, TileGrid, ViewportGeometry, WideView, FRAMEBUFFER_HEIGHT,
        NES_VIEWPORT, WIDESCREEN_VIEWPORT,
    };
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::rc::Rc;

    struct StubAudio;

    impl AudioRenderer for StubAudio {
        fn write_tone(&mut self, _write: ToneWrite) {}

        fn render_frame(&mut self, _out: &mut Vec<i16>) {}
    }

    struct StubProjection;

    impl SceneProjection for StubProjection {
        fn project(&mut self, _view: &ScreenView) -> (Scene, i32, i32) {
            (
                Scene {
                    background_layers: Vec::new(),
                    overlays: Vec::new(),
                    background: TileGrid::default(),
                    sprites: Vec::new(),
                    palette_background: Default::default(),
                    palette_sprite: Default::default(),
                    backdrop: Default::default(),
                },
                0,
                0,
            )
        }
    }

    fn stub_scene() -> (Scene, i32, i32) {
        (
            Scene {
                background_layers: Vec::new(),
                overlays: Vec::new(),
                background: TileGrid::default(),
                sprites: Vec::new(),
                palette_background: Default::default(),
                palette_sprite: Default::default(),
                backdrop: Default::default(),
            },
            0,
            0,
        )
    }

    struct RecordingProjection {
        seen: Rc<RefCell<Vec<Option<WideView>>>>,
    }

    impl SceneProjection for RecordingProjection {
        fn project(&mut self, _view: &ScreenView) -> (Scene, i32, i32) {
            self.seen.borrow_mut().push(None);
            stub_scene()
        }

        fn project_wide(&mut self, _view: &ScreenView, wide: &WideView) -> (Scene, i32, i32) {
            self.seen.borrow_mut().push(Some(wide.clone()));
            stub_scene()
        }
    }

    struct RecordingRenderer {
        seen: Rc<RefCell<Option<ViewportGeometry>>>,
    }

    impl Renderer for RecordingRenderer {
        fn render(&self, _scene: &Scene) -> Frame {
            Frame {
                width: 256,
                height: 240,
                rgb: vec![0u8; 256 * 240 * 3],
            }
        }

        fn select(&mut self, _kind: ScreenKind, _area: u8) {}

        fn render_scrolled_viewport(
            &self,
            _scene: &Scene,
            _offset_x: i32,
            _offset_y: i32,
            geometry: ViewportGeometry,
        ) -> Frame {
            *self.seen.borrow_mut() = Some(geometry);
            let height = u32::from(FRAMEBUFFER_HEIGHT);
            let width = u32::from(geometry.width);
            Frame {
                width,
                height,
                rgb: vec![0u8; (width * height * 3) as usize],
            }
        }
    }

    #[test]
    fn session_defaults_to_nes_viewport_and_passes_geometry_to_renderer() {
        let seen = Rc::new(RefCell::new(None));
        let renderer = RecordingRenderer { seen: seen.clone() };
        let Some(mut session) = SimSession::new(Box::new(renderer), Box::new(StubProjection), Box::new(StubAudio))
        else {
            return;
        };
        assert_eq!(session.viewport(), NES_VIEWPORT);
        session.render();
        assert_eq!(*seen.borrow(), Some(NES_VIEWPORT));
        session.set_viewport(WIDESCREEN_VIEWPORT);
        let frame = session.render();
        assert_eq!(frame.len(), 384 * 240 * 3);
        assert_eq!(*seen.borrow(), Some(WIDESCREEN_VIEWPORT));
    }

    #[test]
    fn session_wide_viewport_projects_wide_world_and_nes_viewport_uses_single_screen() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let Some(mut session) = SimSession::new(
            Box::new(RecordingRenderer {
                seen: Rc::new(RefCell::new(None)),
            }),
            Box::new(RecordingProjection { seen: seen.clone() }),
            Box::new(StubAudio),
        ) else {
            return;
        };
        for frame in 1..=801u64 {
            let p1 = if frame == 310 || frame == 350 {
                PadState::START
            } else {
                0
            };
            let _ = session.step_pad(p1, 0);
        }
        assert_eq!(session.sim().mode(), Mode::Game);
        for _ in 0..3000 {
            if screen_kind(session.sim()) == ScreenKind::Game {
                break;
            }
            let _ = session.step_pad(0, 0);
        }
        assert_eq!(
            screen_kind(session.sim()),
            ScreenKind::Game,
            "开场锁结束后应进入 Game 画面"
        );
        session.set_viewport(WIDESCREEN_VIEWPORT);
        let _ = session.render();
        {
            let guard = seen.borrow();
            assert_eq!(guard.len(), 1);
            let wide = guard[0].as_ref().expect("384 视口应调用 project_wide");
            assert_eq!(wide.viewport_width, 384);
            assert!(!wide.pages.is_empty());
        }
        session.set_viewport(NES_VIEWPORT);
        let _ = session.render();
        {
            let guard = seen.borrow();
            assert_eq!(guard.len(), 2);
            assert!(guard[1].is_none(), "256 视口应走单屏 project");
        }
    }

    struct MemoryStorage {
        slots: HashMap<u8, Vec<u8>>,
    }

    impl SaveStorage for MemoryStorage {
        fn load_slot(&mut self, slot: u8) -> Result<Option<Vec<u8>>, SaveError> {
            check_slot(slot)?;
            Ok(self.slots.get(&slot).cloned())
        }

        fn save_slot(&mut self, slot: u8, bytes: &[u8]) -> Result<(), SaveError> {
            check_slot(slot)?;
            self.slots.insert(slot, bytes.to_vec());
            Ok(())
        }

        fn list_slots(&mut self) -> Result<Vec<u8>, SaveError> {
            let mut slots: Vec<u8> = self.slots.keys().copied().collect();
            slots.sort_unstable();
            Ok(slots)
        }

        fn delete_slot(&mut self, slot: u8) -> Result<(), SaveError> {
            check_slot(slot)?;
            self.slots.remove(&slot);
            Ok(())
        }
    }

    #[test]
    fn snapshot_round_trips_through_session_and_storage() {
        let Some(mut session) = SimSession::new(
            Box::new(RecordingRenderer {
                seen: Rc::new(RefCell::new(None)),
            }),
            Box::new(StubProjection),
            Box::new(StubAudio),
        ) else {
            return;
        };
        let start = game_core::world::start_viewport_for(0);
        let mut player = Player::new_ready().export_snapshot();
        player.position = Position { x: 140, y: 160 };
        player.action = PlayerAction::Running;
        player.facing = Facing::Left;
        player.energy = 420;
        player.energy_tank_count = 1;
        player.abilities = AbilitySet::MISSILES;
        player.missiles = 8;
        player.max_missiles = 10;
        let snapshot = SaveSnapshotV3 {
            world: SaveWorldData {
                kraid_status: 129,

                ridley_status: 2,

                bridge_spawned: true,

                item_history: vec![ItemId {
                    kind: ItemKind::MissileTank,
                    map_x: 3,
                    map_y: 4,
                }],

                missile_tanks: 2,

                minimap: minimap_for(
                    AreaId::from_raw(0),
                    &[
                        RoomKey::new(AreaId::from_raw(0), 9),
                        RoomKey::new(AreaId::from_raw(0), 10),
                    ],
                    start.map_x,
                    start.map_y,
                ),

                legacy_explored: Vec::new(),
            },
            run: RunState {
                area: AreaId::from_raw(0),

                room: RoomKey::new(AreaId::from_raw(0), 9),

                map_x: start.map_x,

                map_y: start.map_y,

                scroll_x: 120,

                scroll_y: 8,

                display_page: 0,

                direction: start.direction,

                scroll_blocks: [0, 0],

                paused: false,

                player,

                camera_x: 12,

                camera_y: 34,
            },
        };
        assert!(session.restore_snapshot(&snapshot));
        assert_eq!(session.snapshot().expect("恢复后应可快照"), snapshot);

        let mut storage = MemoryStorage { slots: HashMap::new() };
        session.save_to(&mut storage, 0).expect("保存成功");

        // 回到标题：快照不可用；读档后逐字段恢复。
        session.sim_mut().reset_power_on();
        assert!(session.snapshot().is_none());
        assert!(session.load_from(&mut storage, 0).expect("读档成功"));
        assert_eq!(session.snapshot().expect("读档后可快照"), snapshot);

        // 空槽位返回 false；损坏存档拒绝且不修改当前状态。
        assert!(!session.load_from(&mut storage, 2).expect("空槽位可读"));
        let mut bad = storage.slots.get(&0).cloned().expect("槽位 0 已写入");
        bad[0] ^= 255;
        storage.slots.insert(1, bad);
        let before = session.snapshot().expect("当前状态可快照");
        assert!(session.load_from(&mut storage, 1).is_err());
        assert_eq!(session.snapshot().expect("损坏存档不应修改状态"), before);
    }

    fn test_session() -> Option<SimSession> {
        SimSession::new(
            Box::new(RecordingRenderer {
                seen: Rc::new(RefCell::new(None)),
            }),
            Box::new(StubProjection),
            Box::new(StubAudio),
        )
    }

    /// 由旧 RoomKey 探索列表 + 当前视口格构造小地图（房号→同房号全部屏幕格）。
    fn minimap_for(area: AreaId, rooms: &[RoomKey], map_x: u8, map_y: u8) -> game_domain::Minimap {
        let mut minimap = game_domain::Minimap::new();
        for room in rooms {
            if room.area != area {
                continue;
            }
            for y in 0..game_core::world::WORLD_MAP_ROWS {
                for x in 0..game_core::world::WORLD_MAP_COLUMNS {
                    if game_core::world::world_room_number(x, y) == Some(room.index) {
                        minimap.mark(area, MapCell::new(u16::from(x), u16::from(y)));
                    }
                }
            }
        }
        minimap.mark(area, MapCell::new(u16::from(map_x), u16::from(map_y)));
        minimap
    }

    fn snapshot_with_full_player(paused: bool, missile_tanks: u8) -> SaveSnapshotV3 {
        let start = game_core::world::start_viewport_for(0);
        let mut player = Player::new_ready().export_snapshot();
        player.position = Position { x: 140, y: 160 };
        player.action = PlayerAction::Running;
        player.facing = Facing::Left;
        player.energy = 420;
        player.energy_tank_count = 1;
        player.abilities = AbilitySet::MISSILES;
        player.missiles = 8;
        player.max_missiles = 10;
        player.missile_mode = true;
        player.invulnerable_frames = 33;
        player.story_invulnerable = true;
        player.knockback_dir = Some(Facing::Right);
        player.knockback_flicker = true;
        player.hit_pending = true;
        player.death_frame_counter = 5;
        player.explode_draw_counter = 6;
        player.suppress_invincibility_blink = true;
        player.low_health_beep = true;
        player.on_elevator = true;
        player.in_lava = true;
        player.door_data = 2;
        player.door_direction = -1;
        player.radius_y = 9;
        player.physics_active = true;
        player.load_consumed_frame = true;
        player.load_deferred_horz_px = -17;
        player.vertical_page_flip = true;
        player.velocity_x_int = 4;
        player.velocity_x_frac = 200;
        player.velocity_y_int = 250;
        player.velocity_y_frac = 9;
        player.accel_x = -3;
        player.accel_y = 4;
        player.subpixel_x = 11;
        player.subpixel_y = 22;
        player.jump_displacement = 33;
        player.max_speed_source = 2;
        player.anim_reset = 4;
        player.anim_index = 5;
        player.anim_delay = 6;
        player.anim_frame = 7;
        player.on_ground = false;
        player.walk_sound_delay = 8;
        player.death_complete = false;
        player.frame_count = 77;
        SaveSnapshotV3 {
            world: SaveWorldData {
                kraid_status: 2,

                ridley_status: 1,

                bridge_spawned: true,

                item_history: vec![
                    ItemId {
                        kind: ItemKind::MissileTank,
                        map_x: 3,
                        map_y: 4,
                    },
                    ItemId {
                        kind: ItemKind::MissileTank,
                        map_x: 5,
                        map_y: 6,
                    },
                    ItemId {
                        kind: ItemKind::Bombs,
                        map_x: 7,
                        map_y: 8,
                    },
                ],

                missile_tanks,

                minimap: minimap_for(
                    AreaId::from_raw(0),
                    &[
                        RoomKey::new(AreaId::from_raw(0), 9),
                        RoomKey::new(AreaId::from_raw(0), 10),
                    ],
                    start.map_x,
                    start.map_y,
                ),

                legacy_explored: Vec::new(),
            },
            run: RunState {
                area: AreaId::from_raw(0),

                room: RoomKey::new(AreaId::from_raw(0), 9),

                map_x: start.map_x,

                map_y: start.map_y,

                scroll_x: 120,

                scroll_y: 8,

                display_page: 0,

                direction: start.direction,

                scroll_blocks: [1, 2],

                paused,

                player,

                camera_x: 12,

                camera_y: 34,
            },
        }
    }

    #[test]
    fn restore_snapshot_preserves_full_player_fields_and_syncs_missile_tanks() {
        let Some(mut session) = test_session() else {
            return;
        };
        let snapshot = snapshot_with_full_player(false, 0);
        assert!(session.restore_snapshot(&snapshot));
        assert_eq!(session.snapshot().expect("恢复后可快照"), snapshot);

        // step() 从已拾取道具历史同步导弹罐计数（快照里的 0 是陈旧值）。
        let neutral = input_from_pads(0, 0);
        session.step(&neutral);
        assert_eq!(session.progress().missile_tanks, 2);
    }

    #[test]
    fn session_map_projection_marks_explored_screen_cells_and_current_viewport() {
        let Some(mut session) = test_session() else {
            return;
        };
        let snapshot = snapshot_with_full_player(false, 0);
        assert!(session.restore_snapshot(&snapshot));

        let projection = session.map_projection().expect("进入游戏后有地图投影");
        let current = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
        assert_eq!(projection.area, snapshot.run.area);
        assert_eq!(projection.current, Some(current));
        assert!(projection.is_explored(current), "当前视口格应标记为已探索");

        let expected: Vec<_> = snapshot.world.minimap.cells(snapshot.run.area).collect();
        assert!(!expected.is_empty(), "快照小地图应含已探索屏幕格");
        assert_eq!(projection.explored, expected);
    }

    #[test]
    fn session_migrates_v1_snapshot_explored_rooms_to_screen_cells() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        let rooms = vec![
            RoomKey::new(AreaId::from_raw(0), 9),
            RoomKey::new(AreaId::from_raw(0), 10),
        ];
        let expected = minimap_for(snapshot.run.area, &rooms, snapshot.run.map_x, snapshot.run.map_y);
        snapshot.world.minimap = game_domain::Minimap::new();
        snapshot.world.legacy_explored = rooms;
        assert!(session.restore_snapshot(&snapshot));

        let projection = session.map_projection().expect("进入游戏后有地图投影");
        let expected_cells: Vec<_> = expected.cells(snapshot.run.area).collect();
        assert_eq!(projection.explored, expected_cells);
        for cell in expected_cells {
            assert!(projection.is_explored(cell), "v1 RoomKey 迁移应覆盖屏幕格：{cell:?}");
        }
    }

    #[test]
    fn session_snapshot_keeps_minimap_cells_of_other_areas() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        snapshot.world.minimap.mark(AreaId::from_raw(1), MapCell::new(2, 3));
        assert!(session.restore_snapshot(&snapshot));
        let round = session.snapshot().expect("可快照");
        assert_eq!(round.world.minimap, snapshot.world.minimap);
        assert!(
            round.world.minimap.is_explored(AreaId::from_raw(1), MapCell::new(2, 3)),
            "全区小地图随存档往返，不只当前区"
        );
    }

    #[test]
    fn session_minimap_marks_new_viewport_cell_after_step() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        let area = snapshot.run.area;
        let other = MapCell::new(1, 2);
        let mut minimap = game_domain::Minimap::new();
        minimap.mark(area, other);
        snapshot.world.minimap = minimap;
        assert!(session.restore_snapshot(&snapshot));
        let neutral = input_from_pads(0, 0);
        session.step(&neutral);
        let projection = session.map_projection().expect("进入游戏后有地图投影");
        assert!(projection.is_explored(other), "快照里的既有已探索格保留");
        let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
        assert!(projection.is_explored(viewport), "step 后当前视口格记入小地图");
    }

    #[test]
    fn session_uses_minimap_bitmap_as_authoritative() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        let area = snapshot.run.area;
        let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
        let other = MapCell::new(0, 0);
        let mut minimap = game_domain::Minimap::new();
        minimap.mark(area, viewport);
        minimap.mark(area, other);
        snapshot.world.minimap = minimap;
        snapshot.world.legacy_explored = vec![RoomKey::new(AreaId::from_raw(1), 9)];
        assert!(session.restore_snapshot(&snapshot));

        let projection = session.map_projection().expect("进入游戏后有地图投影");
        assert_eq!(
            projection.explored,
            vec![other, viewport],
            "小地图位图权威：当前区不从旧 RoomKey 列表扩张出全部屏幕格"
        );
        let round = session.snapshot().expect("恢复后可快照");
        assert!(
            round.world.minimap.cells(AreaId::from_raw(1)).count() > 0,
            "其他区的旧 RoomKey 仍应在恢复时迁移"
        );
    }

    #[test]
    fn session_migrates_legacy_explored_rooms_of_other_areas() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        let rooms = vec![RoomKey::new(AreaId::from_raw(1), 0)];
        snapshot.world.minimap = game_domain::Minimap::new();
        snapshot.world.legacy_explored = rooms;
        assert!(session.restore_snapshot(&snapshot));

        let round = session.snapshot().expect("恢复后可快照");
        let restored: Vec<_> = round.world.minimap.cells(AreaId::from_raw(1)).collect();
        let mut expected = Vec::new();
        for y in 0..game_core::world::WORLD_MAP_ROWS {
            for x in 0..game_core::world::WORLD_MAP_COLUMNS {
                if game_core::world::world_room_number(x, y) == Some(0) {
                    expected.push(MapCell::new(u16::from(x), u16::from(y)));
                }
            }
        }
        assert!(!expected.is_empty());
        assert_eq!(restored, expected, "v1 旧档跨区 RoomKey 应展开迁移到各自区域");

        let projection = session.map_projection().expect("进入游戏后有地图投影");
        let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
        assert_eq!(
            projection.explored,
            vec![viewport],
            "当前区没有旧记录时只标记当前视口格"
        );
    }

    #[test]
    fn session_restore_marks_current_viewport_cell_when_minimap_empty() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        snapshot.world.minimap = game_domain::Minimap::new();
        snapshot.world.legacy_explored = Vec::new();
        assert!(session.restore_snapshot(&snapshot));

        let projection = session.map_projection().expect("进入游戏后有地图投影");
        let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
        assert_eq!(projection.explored, vec![viewport]);
    }

    #[test]
    fn session_snapshot_round_trips_minimap_for_multiple_areas() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        snapshot.world.minimap.mark(AreaId::from_raw(0), MapCell::new(0, 0));
        snapshot.world.minimap.mark(AreaId::from_raw(2), MapCell::new(7, 8));
        assert!(session.restore_snapshot(&snapshot));
        let round_trip = session.snapshot().expect("恢复后可快照");
        assert_eq!(round_trip.world.minimap, snapshot.world.minimap);
        assert!(round_trip.world.legacy_explored.is_empty());
    }

    #[test]
    fn session_step_marks_current_viewport_cell_idempotently() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut snapshot = snapshot_with_full_player(false, 0);
        snapshot.world.minimap = game_domain::Minimap::new();
        snapshot.world.legacy_explored = Vec::new();
        assert!(session.restore_snapshot(&snapshot));
        let neutral = input_from_pads(0, 0);
        session.step(&neutral);
        let projection = session.map_projection().expect("进入游戏后有地图投影");
        let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
        assert_eq!(projection.explored, vec![viewport], "step 只标记当前视口格且幂等");
    }

    #[test]
    fn session_clears_explored_world_cache_when_leaving_game() {
        let Some(mut session) = test_session() else {
            return;
        };
        let snapshot = snapshot_with_full_player(false, 0);
        assert!(session.restore_snapshot(&snapshot));
        let before = session.map_projection().expect("进入游戏后有地图投影");
        assert!(before.explored.len() > 1, "快照应含多个已探索屏幕格");

        // 复位回标题/断电：离开游戏内必须清空按区域的探索缓存，
        // 否则新一局会把上一局的屏幕格带进地图投影与 v2 存档。
        session.sim_mut().reset_power_on();
        let neutral = input_from_pads(0, 0);
        session.step(&neutral);
        assert!(session.snapshot().is_none(), "离开游戏后不应可快照");
        let after = session.map_projection().expect("离开游戏后仍可投影初始世界");
        assert!(
            after.explored.is_empty(),
            "离开游戏后不应保留上一局的探索屏幕格，实际 {} 格",
            after.explored.len()
        );

        // 按真实标题流程 START→新游戏：起始房间只应标记当前视口格，
        // 不应把整个房号的 9 个屏幕格都迁移为已探索。
        for frame in 1..=801u32 {
            let p1 = if frame == 310 || frame == 350 {
                PadState::START
            } else {
                0
            };
            let _ = session.step_pad(p1, 0);
            if session.sim().mode() == Mode::Game {
                break;
            }
        }
        assert_eq!(session.sim().mode(), Mode::Game, "应按标题流程进入新游戏");
        let projection = session.map_projection().expect("新游戏有地图投影");
        let viewport = {
            let world = session.sim().world();
            MapCell::new(u16::from(world.viewport.map_x), u16::from(world.viewport.map_y))
        };
        assert_eq!(
            projection.explored,
            vec![viewport],
            "新游戏只应标记当前视口格，实际 {} 格",
            projection.explored.len()
        );
    }

    #[test]
    fn paused_map_toggle_routes_start_and_only_toggles_while_paused() {
        let Some(mut session) = test_session() else {
            return;
        };
        assert_eq!(session.activity(), Activity::Explore);
        session.toggle_map();
        assert!(!session.map_open());

        assert!(session.restore_snapshot(&snapshot_with_full_player(true, 2)));
        assert_eq!(session.activity(), Activity::Paused);
        session.toggle_map();
        assert_eq!(session.activity(), Activity::Map);
        assert!(session.map_open());

        // Map 状态下 START 被路由屏蔽：不会退出暂停。
        session.step_pad(PadState::START, 0);
        assert!(session.sim().paused());
        session.toggle_map();
        assert_eq!(session.activity(), Activity::Paused);
        session.step_pad(PadState::START, 0);
        assert!(!session.sim().paused());
        assert!(!session.map_open());
    }

    #[test]
    fn session_game_mode_tracks_title_game_pause_and_map() {
        let Some(mut session) = test_session() else {
            return;
        };
        assert_eq!(session.game_mode(), GameMode::Title);
        assert!(session.restore_snapshot(&snapshot_with_full_player(true, 2)));
        assert_eq!(session.game_mode(), GameMode::Pause);
        session.toggle_map();
        assert_eq!(session.game_mode(), GameMode::Map);
        assert!(session.activity().is_map());
        session.toggle_map();
        session.step_pad(PadState::START, 0);
        assert!(session.game_mode().in_game());
        assert_eq!(session.game_mode(), GameMode::InGame(InGamePhase::DoorTransition));
        assert!(session.activity().is_transitioning());
    }

    struct RecordingOverlayRenderer {
        seen: Rc<RefCell<Vec<Vec<Overlay>>>>,
    }

    impl Renderer for RecordingOverlayRenderer {
        fn render(&self, _scene: &Scene) -> Frame {
            Frame {
                width: 256,
                height: 240,
                rgb: vec![0u8; 256 * 240 * 3],
            }
        }

        fn select(&mut self, _kind: ScreenKind, _area: u8) {}

        fn render_scrolled_viewport(
            &self,
            scene: &Scene,
            _offset_x: i32,
            _offset_y: i32,
            geometry: ViewportGeometry,
        ) -> Frame {
            self.seen.borrow_mut().push(scene.overlays.clone());
            let height = u32::from(FRAMEBUFFER_HEIGHT);
            let width = u32::from(geometry.width);
            Frame {
                width,
                height,
                rgb: vec![0u8; (width * height * 3) as usize],
            }
        }
    }

    #[test]
    fn session_scene_overlays_cover_wide_viewport_with_minimap_and_pause_map() {
        let Some(mut session) = test_session() else {
            return;
        };
        assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
        session.set_viewport(WIDESCREEN_VIEWPORT);
        assert!(!session.map_overlay_enabled());
        assert!(session.scene_overlays().is_empty());

        session.set_map_overlay_enabled(true);
        let overlays = session.scene_overlays();
        assert!(!overlays.is_empty());
        assert!(overlays.iter().all(|overlay| match overlay {
            Overlay::Rect(rect) => {
                rect.x >= 0
                    && rect.y >= 0
                    && rect.x + i32::from(rect.width) <= i32::from(WIDESCREEN_VIEWPORT.width)
                    && rect.y + i32::from(rect.height) <= i32::from(WIDESCREEN_VIEWPORT.height)
            }
        }));
        assert!(
            overlays
                .iter()
                .any(|overlay| matches!(overlay, Overlay::Rect(rect) if rect.x >= 316 && rect.y >= 4)),
            "minimap 应锚定宽视口右上角"
        );

        // 暂停大地图：全视口底板 + 居中网格。
        assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
        session.set_viewport(WIDESCREEN_VIEWPORT);
        session.set_map_overlay_enabled(true);
        session.toggle_map();
        assert!(session.activity().is_map());
        let overlays = session.scene_overlays();
        assert_eq!(
            overlays.first(),
            Some(&Overlay::Rect(game_render::ColorRect {
                x: 0,
                y: 0,
                width: 384,
                height: 224,
                color: Rgb { r: 16, g: 16, b: 24 },
            }))
        );
    }

    #[test]
    fn session_render_injects_scene_overlays_and_feedback_expires_after_default_frames() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let Some(mut session) = SimSession::new(
            Box::new(RecordingOverlayRenderer { seen: seen.clone() }),
            Box::new(StubProjection),
            Box::new(StubAudio),
        ) else {
            return;
        };
        session.set_viewport(WIDESCREEN_VIEWPORT);
        session.set_map_overlay_enabled(true);
        session.notify_saved();
        assert_eq!(
            session.save_feedback().map(|feedback| feedback.kind),
            Some(SaveFeedbackKind::Saved)
        );
        assert!(session
            .scene_overlays()
            .iter()
            .any(|overlay| { matches!(overlay, Overlay::Rect(rect) if rect.color == Rgb { r: 64, g: 224, b: 96 }) }));

        let _ = session.render_with(&mut RecordingOverlayRenderer { seen: seen.clone() });
        {
            let guard = seen.borrow();
            assert_eq!(guard.len(), 1);
            assert!(guard[0].iter().any(|overlay| {
                matches!(overlay, Overlay::Rect(rect) if rect.color == Rgb { r: 64, g: 224, b: 96 })
            }));
        }
        for _ in 1..SaveFeedback::DEFAULT_FRAMES {
            let _ = session.render();
        }
        assert!(session.save_feedback().is_none(), "30 帧后反馈应自动清除");

        session.notify_failed();
        assert!(session
            .scene_overlays()
            .iter()
            .any(|overlay| { matches!(overlay, Overlay::Rect(rect) if rect.color == Rgb { r: 255, g: 80, b: 80 }) }));
    }

    #[test]
    fn save_reports_not_in_game_with_distinct_message() {
        let Some(mut session) = test_session() else {
            return;
        };
        let mut storage = MemoryStorage { slots: HashMap::new() };
        let err = session.save_to(&mut storage, 0).unwrap_err();
        assert!(err.to_string().contains("尚未进入游戏内"), "{err}");
    }

    #[test]
    fn save_reports_transition_state_with_distinct_message() {
        let Some(mut session) = test_session() else {
            return;
        };
        assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
        session.sim_mut().set_door_entry_status(1);
        let mut storage = MemoryStorage { slots: HashMap::new() };
        assert!(session.snapshot().is_none(), "门过渡态不可快照");
        let err = session.save_to(&mut storage, 0).unwrap_err();
        assert!(err.to_string().contains("过渡"), "{err}");
    }
}
