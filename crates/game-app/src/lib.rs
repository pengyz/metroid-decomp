//! 应用装配层：SimSession/ModernDriver/SceneView 投影与共享脚本解析。
//!
//! 不依赖任何具体呈现/音频后端；后端以 `game-render` trait 注入。

#![forbid(unsafe_code)]

pub mod audio_log;
pub mod content;
pub mod content_assets;
pub mod driver;
pub mod input_log;
pub mod script;
pub mod session;
pub mod ui;
pub mod view;

pub use content::{install_content_pack_from_path, load_content_bundle, load_content_pack};
pub use content_assets::{clear_content_assets, installed_content_assets};

/// 单元测试用：序列化会改动全局内容包/资产状态的测试（仅 `cfg(test)`）。
#[cfg(test)]
pub(crate) static TEST_CONTENT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 单元测试用：保证内容包已安装（经 `game-data` 测试夹具缓存；仅 `cfg(test)`）。
#[cfg(test)]
pub(crate) fn ensure_test_content_pack() {
    use std::sync::OnceLock;
    static INIT: OnceLock<()> = OnceLock::new();
    let _guard = TEST_CONTENT_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    INIT.get_or_init(|| {
        if game_core::content::is_content_pack_installed() {
            return;
        }
        let bundle = game_data::test_support::ensure_test_content_bundle()
            .unwrap_or_else(|err| panic!("测试内容包准备失败：{err}"));
        install_content_pack_from_path(&bundle).unwrap_or_else(|err| panic!("测试内容包安装失败：{err}"));
    });
}

pub use driver::ModernDriver;
pub use game_core::save::{
    check_slot, RunState, SaveError, SaveSnapshotV4, SaveStorage, SaveWorldData, SAVE_SLOT_COUNT,
};
pub use game_core::sound;
pub use game_core::{project_minimap, Activity, Camera, CameraConfig, GameMode, InGamePhase, MapProjection, MAP_GRID};
pub use game_core::{AreaId, MapCell, Minimap, ModernInput, RoomKey};
pub use game_render::{crop_visible_rgb, ViewportGeometry, NES_VIEWPORT, WIDESCREEN_VIEWPORT};
pub use session::{buttons_from_pad_bits, input_from_pads, SimSession};
pub use ui::{
    MapOverlay, PauseKeyHints, PauseMenu, PauseMenuItem, SaveFeedback, SaveFeedbackKind, SettingsMenu, SettingsMenuItem,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use game_core::mode::Mode;
    use game_core::sound::ToneWrite;
    use game_platform::{GameDriver, PadState};
    use game_render::{AudioRenderer, Frame, Renderer, Rgb, Scene, SceneProjection, ScreenView, TileGrid};

    struct StubRenderer;

    impl Renderer for StubRenderer {
        fn render(&self, _scene: &Scene) -> Frame {
            Frame {
                width: game_platform::FRAME_W as u32,
                height: game_platform::FRAME_H as u32,
                rgb: vec![1, 2, 3, 4, 5, 6],
            }
        }
    }

    struct StubProjection {
        offset: (i32, i32),
    }

    impl SceneProjection for StubProjection {
        fn project(&mut self, _view: &ScreenView) -> (Scene, i32, i32) {
            (
                Scene {
                    background_layers: Vec::new(),
                    overlays: Vec::new(),
                    background: TileGrid::default(),
                    sprites: Vec::new(),
                    palette_background: [[Rgb::default(); 4]; 4],
                    palette_sprite: [[Rgb::default(); 4]; 4],
                    backdrop: Rgb::default(),
                },
                self.offset.0,
                self.offset.1,
            )
        }
    }

    struct StubAudio {
        started: Arc<AtomicBool>,
        writes: Vec<ToneWrite>,
        frames: usize,
    }

    impl AudioRenderer for StubAudio {
        fn start(&mut self) {
            self.started.store(true, Ordering::SeqCst);
        }

        fn write_tone(&mut self, write: ToneWrite) {
            self.writes.push(write);
        }

        fn render_frame(&mut self, out: &mut Vec<i16>) {
            self.frames += 1;
            out.push(7);
        }
    }

    fn session() -> (SimSession, Arc<AtomicBool>) {
        let started = Arc::new(AtomicBool::new(false));
        let audio = StubAudio {
            started: Arc::clone(&started),
            writes: Vec::new(),
            frames: 0,
        };
        let s = SimSession::new(
            Box::new(StubRenderer),
            Box::new(StubProjection { offset: (3, 5) }),
            Box::new(audio),
        )
        .expect("资产包可直接启动");
        (s, started)
    }

    #[test]
    fn session_steps_renders_and_drains_audio() {
        let (mut session, started) = session();
        assert!(started.load(Ordering::SeqCst), "会话构造调用后端启动时序");
        let _ = session.step_pad(0, 0);
        let mut pcm = Vec::new();
        session.take_audio(&mut pcm);
        assert_eq!(pcm, vec![7], "每帧生成并取出 PCM");
        let frame = session.render();
        assert_eq!(frame, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(session.video_frame(), &[1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn render_index_is_none_when_backend_or_projection_lacks_palette() {
        let (mut session, _started) = session();
        let _ = session.step_pad(0, 0);
        assert!(
            session.render_index().is_none(),
            "Stub 后端/投影无索引面与调色板 → None"
        );
    }

    #[test]
    fn modern_driver_steps_and_exposes_pcm() {
        let (session, _started) = session();
        let mut driver = ModernDriver::new(session);
        driver.step(0, 0);
        assert_eq!(driver.video_frame(), &[1, 2, 3, 4, 5, 6]);
        let mut pcm = Vec::new();
        driver.drain_audio(&mut pcm);
        assert_eq!(pcm, vec![7]);
    }

    #[test]
    fn script_keeps_both_players_and_tas_joy2() {
        let script = script::Script::parse("10-12 RIGHT+A UP+B\n").expect("脚本可解析");
        let (p1, p2) = script.pads_at(11);
        assert_eq!(p1.bits, PadState::RIGHT | PadState::A);
        assert_eq!(p2.bits, PadState::UP | PadState::B);
        let (tas, frames) = script::parse_tas_sched("frames 3\njoy 1 90\njoy2 2 c8\n").expect("TAS 调度可解析");
        assert_eq!(frames, 3);
        assert_eq!(tas.pad_at(1).bits, 144);
        assert_eq!(tas.pad2_at(2).bits, 200);
        assert_eq!(tas.pad2_at(1).bits, 0);
    }

    #[test]
    fn session_delivers_second_player_to_pause_password_path() {
        let (mut session, _started) = session();
        for frame in 1..=1000u64 {
            let p1 = if frame == 310 || frame == 350 {
                PadState::START
            } else {
                0
            };
            let _ = session.step_pad(p1, 0);
        }
        assert_eq!(session.sim().mode(), Mode::Game);
        let _ = session.step_pad(PadState::START, PadState::A | PadState::UP);
        let _ = session.step_pad(0, 0);
        assert_eq!(session.sim().mode(), Mode::Game);
        assert_eq!(session.sim().title_routine(), 25);
        let _ = session.step_pad(0, 0);
        assert_eq!(session.sim().mode(), Mode::Title);
        assert_eq!(session.sim().title_routine(), 26);
    }

    #[test]
    fn button_mapping_matches_platform_bits() {
        let buttons = buttons_from_pad_bits(
            PadState::RIGHT
                | PadState::LEFT
                | PadState::DOWN
                | PadState::UP
                | PadState::START
                | PadState::SELECT
                | PadState::B
                | PadState::A,
        );
        assert!(buttons.right && buttons.left && buttons.down && buttons.up);
        assert!(buttons.start && buttons.select && buttons.shoot && buttons.jump);
    }
}
