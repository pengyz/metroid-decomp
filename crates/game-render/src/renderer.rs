//! 渲染/音频后端契约与可见视口裁剪。

use game_core::sound::{AudioEvent, ToneWrite};
use game_core::viewport::{ViewportGeometry, FRAMEBUFFER_HEIGHT};

use crate::scene::{Frame, Scene};
use crate::view::ScreenKind;

/// 从帧缓冲 RGB（宽=`geometry.width`、高=`FRAMEBUFFER_HEIGHT`）裁剪出可见窗口
/// （宽 `geometry.width`、高 `geometry.height`，自 `y_first` 起）。长度不符返回 `None`。
pub fn crop_visible_rgb(fb: &[u8], geometry: ViewportGeometry) -> Option<Vec<u8>> {
    let y_first = usize::from(geometry.y_first()?);
    let width = usize::from(geometry.width);
    let height = usize::from(geometry.height);
    let fb_height = usize::from(FRAMEBUFFER_HEIGHT);
    if width == 0 || fb.len() != width * fb_height * 3 {
        return None;
    }
    let mut out = Vec::with_capacity(width * height * 3);
    for row in y_first..y_first + height {
        let start = row * width * 3;
        out.extend_from_slice(&fb[start..start + width * 3]);
    }
    Some(out)
}

/// 呈现后端接口：消费场景、产出帧；实现方由组合根组装。
pub trait Renderer {
    fn render(&self, scene: &Scene) -> Frame;

    /// 按视口原点偏移渲染；默认忽略偏移（不感知滚动的后端可复用 `render`）。
    fn render_scrolled(&self, scene: &Scene, offset_x: i32, offset_y: i32) -> Frame {
        let _ = (offset_x, offset_y);
        self.render(scene)
    }

    /// 按可见视口几何渲染：帧缓冲宽 `geometry.width`、高 [`FRAMEBUFFER_HEIGHT`]；
    /// 默认忽略几何，退化为 `render_scrolled`（未适配的可变宽度后端）。
    fn render_scrolled_viewport(
        &self,
        scene: &Scene,
        offset_x: i32,
        offset_y: i32,
        geometry: ViewportGeometry,
    ) -> Frame {
        let _ = geometry;
        self.render_scrolled(scene, offset_x, offset_y)
    }

    /// 按画面类别/区域选择素材集（幂等；默认 no-op）。
    fn select(&mut self, _kind: ScreenKind, _area: u8) {}

    /// 渲染调色板索引面（与 `render_scrolled` 同尺寸，每像素 NES 调色板索引 0..=63，
    /// 行数与 `render` 一致）。`palette_bytes` 为当帧 `$3F00-$3F1F` 的 32 字节状态；
    /// 后端不支持索引面时返回 `None`。用于与 FCEUX 索引面逐像素对拍（非生产路径）。
    fn render_index(
        &self,
        _scene: &Scene,
        _offset_x: i32,
        _offset_y: i32,
        _palette_bytes: &[u8; 32],
    ) -> Option<Vec<u8>> {
        None
    }
}

/// 音频后端接口：语义写入（`ToneWrite`）→ 帧界合成 PCM；实现方由组合根组装。
pub trait AudioRenderer {
    /// 启动时序（后端可在此完成上电初始化）。
    fn start(&mut self) {}
    /// 消费一条语义音频写入。
    fn write_tone(&mut self, write: ToneWrite);
    /// 消费一条高层音频事件（默认忽略；现代后端可按事件驱动音频）。
    fn write_event(&mut self, _event: &AudioEvent) {}
    /// 推进一个 NTSC 帧并追加 PCM 采样（44.1 kHz 单声道 i16）。
    fn render_frame(&mut self, out: &mut Vec<i16>);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Rgb, Sprite, TileGrid};
    use game_core::viewport::{NES_VIEWPORT, WIDESCREEN_VIEWPORT};
    use game_core::TileRef;

    fn scene() -> Scene {
        Scene {
            background: TileGrid {
                columns: 2,
                rows: 1,
                cells: vec![TileRef { tile: 1, palette: 0 }, TileRef { tile: 2, palette: 1 }],
                tilesets: Vec::new(),
            },
            background_layers: Vec::new(),
            sprites: vec![Sprite {
                x: 12,
                y: 20,
                tile: 7,
                palette: 2,
                ..Sprite::default()
            }],
            overlays: Vec::new(),
            palette_background: [[Rgb { r: 1, g: 2, b: 3 }; 4]; 4],
            palette_sprite: [[Rgb { r: 4, g: 5, b: 6 }; 4]; 4],
            backdrop: Rgb { r: 0, g: 0, b: 0 },
        }
    }

    struct StubRenderer;

    impl Renderer for StubRenderer {
        fn render(&self, scene: &Scene) -> Frame {
            let pixel = scene.backdrop;
            Frame {
                width: 2,
                height: 1,
                rgb: vec![pixel.r, pixel.g, pixel.b, pixel.r, pixel.g, pixel.b],
            }
        }
    }

    #[test]
    fn renderer_trait_is_implementable_without_backend_types() {
        let frame = StubRenderer.render(&scene());
        assert_eq!(frame.width, 2);
        assert_eq!(frame.height, 1);
        assert_eq!(frame.rgb.len(), 6);
        assert_eq!(frame.rgb[0..3], [0, 0, 0]);
    }

    #[test]
    fn render_scrolled_defaults_to_render() {
        let s = scene();
        let a = StubRenderer.render_scrolled(&s, 12, -7);
        let b = StubRenderer.render(&s);
        assert_eq!(a, b);
    }

    struct StubAudio {
        writes: Vec<ToneWrite>,
        started: bool,
    }

    impl AudioRenderer for StubAudio {
        fn start(&mut self) {
            self.started = true;
        }
        fn write_tone(&mut self, write: ToneWrite) {
            self.writes.push(write);
        }
        fn render_frame(&mut self, out: &mut Vec<i16>) {
            out.push(1);
        }
    }

    #[test]
    fn audio_renderer_trait_is_implementable_without_backend_types() {
        let mut audio = StubAudio {
            writes: Vec::new(),
            started: false,
        };
        audio.start();
        audio.write_tone(ToneWrite::FrameCounter(192));
        let mut pcm = Vec::new();
        audio.render_frame(&mut pcm);
        assert!(audio.started);
        assert_eq!(audio.writes, vec![ToneWrite::FrameCounter(192)]);
        assert_eq!(pcm, vec![1]);
    }

    #[test]
    fn crop_visible_rgb_drops_nes_overscan_rows_on_both_widths() {
        let nes_fb: Vec<u8> = (0..256 * 240 * 3).map(|i| (i % 251) as u8).collect();
        let nes = crop_visible_rgb(&nes_fb, NES_VIEWPORT).unwrap();
        assert_eq!(nes.len(), 256 * 224 * 3);
        assert_eq!(&nes[..256 * 3], &nes_fb[8 * 256 * 3..8 * 256 * 3 + 256 * 3]);

        let wide_fb: Vec<u8> = (0..384 * 240 * 3).map(|i| ((i * 7) % 253) as u8).collect();
        let wide = crop_visible_rgb(&wide_fb, WIDESCREEN_VIEWPORT).unwrap();
        assert_eq!(wide.len(), 384 * 224 * 3);
        assert_eq!(&wide[..384 * 3], &wide_fb[8 * 384 * 3..8 * 384 * 3 + 384 * 3]);
        assert_eq!(
            &wide[wide.len() - 384 * 3..],
            &wide_fb[(8 + 223) * 384 * 3..(8 + 223) * 384 * 3 + 384 * 3]
        );
    }

    #[test]
    fn crop_visible_rgb_rejects_bad_buffer_lengths() {
        assert_eq!(crop_visible_rgb(&[], NES_VIEWPORT), None);
        assert_eq!(crop_visible_rgb(&vec![0u8; 256 * 240 * 2], NES_VIEWPORT), None);
    }
}
