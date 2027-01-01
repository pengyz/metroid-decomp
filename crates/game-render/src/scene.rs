//! 中立场景图元：背景网格、精灵、叠加层、宽视口取景输入与成帧结果。

use game_core::TileRef;

use crate::view::PageGrid;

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
    /// 每格可选的项目 tileset id（与 `cells` 平行；空或短表示该格无项目 tileset，
    /// 使用后端的默认 NES 图案表）。
    pub tilesets: Vec<Option<u16>>,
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
    /// 项目精灵页资产 id（`Some(id)` 表示由现代渲染器按项目 PNG 精灵页绘制；
    /// `None` 表示走后端默认的 NES 图案表 CHR）。
    pub asset: Option<u16>,
}

/// 视口像素坐标系下的实心矩形（叠加层图元）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ColorRect {
    pub x: i32,
    pub y: i32,
    pub width: u16,
    pub height: u16,
    pub color: Rgb,
}

/// 视口像素坐标系下的文本叠加层图元（现代 UI 文本；NES 诊断后端忽略）。
/// 文本按 5×7 位图字体逐字符绘制，`x`/`y` 为左上角，`scale` 为整数缩放倍数
/// （0 与 1 均按 1 绘制）；支持 `\n` 换行（`x` 复位、`y` 前进 8*scale）、`\r` 忽略、
/// `\t` 前进 4 个字符宽度（24*scale 像素）；小写映射为大写，未知/非 ASCII 字符
/// 留空但前进 6*scale 像素；坐标相对可见视口（绘制时叠加 `y_base`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextOverlay {
    pub x: i32,
    pub y: i32,
    pub text: String,
    pub color: Rgb,
    pub scale: u8,
}

/// 视口像素坐标系下的项目精灵叠加层图元（现代 UI 图标；NES 诊断后端忽略）。
/// 从项目精灵页资产 `asset` 取第 `index` 个 8×8 瓦片，`x`/`y` 为左上角，
/// 支持水平/垂直翻转与 PNG alpha 混合；坐标相对可见视口（绘制时叠加 `y_base`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpriteOverlay {
    pub x: i32,
    pub y: i32,
    pub asset: u16,
    pub index: u16,
    pub flip_h: bool,
    pub flip_v: bool,
}

/// 语义叠加层图元：在背景与精灵之上绘制，坐标相对可见视口。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    Rect(ColorRect),
    Text(TextOverlay),
    Sprite(SpriteOverlay),
}

/// 连续世界取景中的一个世界图格（地图格坐标 → 房间布局页）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldPage {
    pub map_x: u8,
    pub map_y: u8,
    pub grid: PageGrid,
}

/// 宽视口相机取景偏移（像素）：视口左上角相对当前基准世界图格左上角的偏移。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CameraOffset {
    pub x: i32,
    pub y: i32,
}

/// 宽视口（> NES 256 像素）的连续世界取景输入。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WideView {
    /// 可见视口宽度（像素）；<= 256 时后端应退回单屏取景。
    pub viewport_width: u16,
    /// 当前房间所在世界图格坐标。
    pub map_x: u8,
    pub map_y: u8,
    /// 邻格房间布局（含当前格亦可；不含时用 SceneView 的两页布局）。
    pub pages: Vec<WorldPage>,
    /// 相机偏移；`None` 或等于 NES scroll 时沿用页奇偶取景（默认路径像素不变），
    /// 否则按相机像素位置从世界图格取景。
    pub camera: Option<CameraOffset>,
}

/// 一帧的中立场景：背景网格（含附加背景层）、精灵、叠加层、两组调色板与底色。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub background: TileGrid,
    pub background_layers: Vec<TileGrid>,
    pub sprites: Vec<Sprite>,
    pub overlays: Vec<Overlay>,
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

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn scene_carries_grid_sprites_and_palettes() {
        let s = scene();
        assert_eq!(s.background.columns, 2);
        assert_eq!(s.background.cells.len(), 2);
        assert_eq!(s.sprites.len(), 1);
        assert_eq!(s.sprites[0].tile, 7);
        assert_eq!(s.palette_background[0][0], Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(s.palette_sprite[0][0], Rgb { r: 4, g: 5, b: 6 });
        assert!(s.background_layers.is_empty());
        assert!(s.overlays.is_empty());
    }

    #[test]
    fn scene_overlay_rect_is_recorded() {
        let mut s = scene();
        let rect = ColorRect {
            x: 10,
            y: 4,
            width: 8,
            height: 8,
            color: Rgb { r: 1, g: 2, b: 3 },
        };
        s.overlays.push(Overlay::Rect(rect));
        assert_eq!(s.overlays.len(), 1);
        assert_eq!(s.overlays[0], Overlay::Rect(rect));
    }

    #[test]
    fn scene_overlay_text_is_recorded() {
        let mut s = scene();
        let text = TextOverlay {
            x: 4,
            y: 6,
            text: "HP 99".to_string(),
            color: Rgb { r: 255, g: 255, b: 255 },
            scale: 2,
        };
        s.overlays.push(Overlay::Text(text.clone()));
        assert_eq!(s.overlays.len(), 1);
        assert_eq!(s.overlays[0], Overlay::Text(text));
    }

    #[test]
    fn wide_view_pages_recorded() {
        let wide = WideView {
            viewport_width: 384,
            map_x: 2,
            map_y: 3,
            pages: vec![WorldPage {
                map_x: 3,
                map_y: 3,
                grid: PageGrid::default(),
            }],
            camera: None,
        };
        assert_eq!(wide.viewport_width, 384);
        assert_eq!(wide.map_x, 2);
        assert_eq!(wide.map_y, 3);
        assert_eq!(wide.pages.len(), 1);
        assert_eq!(wide.pages[0].map_x, 3);
        assert_eq!(wide.pages[0].map_y, 3);
    }
}
