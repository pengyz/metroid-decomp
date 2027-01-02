//! 会话渲染：场景投影、叠加层、存档反馈与音频取流。

use game_core::sound::{AudioEvent, ToneWrite};
use game_render::{Overlay, Renderer, Scene};

use crate::ui::{
    area_banner_overlays, hud_overlays, modern_minimap_overlays, modern_pause_map_overlays, pause_menu_overlays,
    save_feedback_overlays, settings_menu_overlays, SaveFeedback,
};
use crate::view::{screen_kind, screen_view_wide};

use super::SimSession;

impl SimSession {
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
        if self.map_overlay_enabled && self.sim.mode() == game_core::Mode::Game {
            if let Some(projection) = self.modern_map_projection() {
                if projection.current.is_some() || !projection.rooms.is_empty() {
                    if self.activity().is_map() {
                        overlays.extend(modern_pause_map_overlays(
                            self.viewport.width,
                            self.viewport.height,
                            &projection,
                        ));
                    } else {
                        overlays.extend(modern_minimap_overlays(self.viewport.width, &projection));
                    }
                }
            }
        }
        if self.activity().is_paused() && !(self.map_overlay_enabled && self.activity().is_map()) {
            if self.settings_open {
                overlays.extend(settings_menu_overlays(
                    self.viewport.width,
                    self.viewport.height,
                    &self.settings_menu,
                    self.map_overlay_enabled,
                    self.hud_text_enabled,
                    self.save_slot,
                    self.volume,
                    self.scale,
                    self.widescreen(),
                ));
            } else {
                overlays.extend(pause_menu_overlays(
                    self.viewport.width,
                    self.viewport.height,
                    &self.pause_menu,
                    &self.pause_hints,
                ));
            }
        }
        if let Some(feedback) = self.save_feedback.as_ref() {
            overlays.extend(save_feedback_overlays(feedback));
        }
        if let Some(banner) = self.area_banner.as_ref() {
            if !self.activity().is_paused() {
                overlays.extend(area_banner_overlays(banner));
            }
        }
        if self.hud_text_enabled && self.game_mode().in_game() && !self.activity().is_paused() {
            if let Some(player) = self.sim.player() {
                overlays.extend(hud_overlays(player.health.energy, player.missiles));
            }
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

    /// 最近一帧 Sim 接受的高层音频请求事件（与转发给 AudioRenderer 的事件一致）。
    pub fn last_audio_events(&self) -> &[AudioEvent] {
        &self.last_audio_events
    }

    /// 取出上次调用之后生成的 PCM 采样。
    pub fn take_audio(&mut self, out: &mut Vec<i16>) {
        out.append(&mut self.pending_audio);
    }
}
