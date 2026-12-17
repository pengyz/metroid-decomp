//! 中立呈现层：语义场景描述与渲染接口（不依赖任何具体后端）。

#![forbid(unsafe_code)]

pub use game_domain::TileRef;

/// 8 位 RGB 颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// 背景瓦片网格（列优先展开的行优先存储）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TileGrid {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<TileRef>,
}

/// 场景精灵（中立坐标，由具体后端的渲染器解释）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sprite {
    pub x: i32,
    pub y: i32,
    pub tile: u16,
    pub palette: u8,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub priority: bool,
}

/// 一帧的中立场景：背景网格、精灵、两组调色板与底色。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub background: TileGrid,
    pub sprites: Vec<Sprite>,
    pub palette_background: [[Rgb; 4]; 4],
    pub palette_sprite: [[Rgb; 4]; 4],
    pub backdrop: Rgb,
}

/// 渲染结果（RGB 字节流，宽度×高度×3）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// 呈现后端接口：消费场景、产出帧；实现方由平台壳组装。
pub trait Renderer {
    fn render(&self, scene: &Scene) -> Frame;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        Scene {
            background: TileGrid {
                columns: 2,
                rows: 1,
                cells: vec![
                    TileRef {
                        tile: 1,
                        palette: 0,
                    },
                    TileRef {
                        tile: 2,
                        palette: 1,
                    },
                ],
            },
            sprites: vec![Sprite {
                x: 12,
                y: 20,
                tile: 7,
                palette: 2,
                ..Sprite::default()
            }],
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
    fn scene_carries_grid_sprites_and_palettes() {
        let s = scene();
        assert_eq!(s.background.columns, 2);
        assert_eq!(s.background.cells.len(), 2);
        assert_eq!(s.sprites.len(), 1);
        assert_eq!(s.sprites[0].tile, 7);
        assert_eq!(s.palette_background[0][0], Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(s.palette_sprite[0][0], Rgb { r: 4, g: 5, b: 6 });
    }

    #[test]
    fn renderer_trait_is_implementable_without_backend_types() {
        let frame = StubRenderer.render(&scene());
        assert_eq!(frame.width, 2);
        assert_eq!(frame.height, 1);
        assert_eq!(frame.rgb.len(), 6);
        assert_eq!(frame.rgb[0..3], [0, 0, 0]);
    }
}
