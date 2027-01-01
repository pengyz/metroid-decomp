//! 现代呈现后端（Stage B）：`game_render::Renderer` 的现代语义实现。
//!
//! 像素数据来自已安装的 `ContentPack` 全局资产（id 0 的 GFX 数据体 + id 7 的
//! GFXInfo 转运描述表，运行时按 GFX 描述符集合构建 CHR 图案表；GFXInfo 仅用
//! `game-data::parse_gfx_info` 解析）。不再保留 NES PPU 硬件限制：
//!
//! - 不限制每扫描线 8 颗精灵；
//! - 不保留低 OAM 编号优先占像素的 `claimed` 掩码，精灵按场景列表顺序绘制，
//!   后绘制的精灵覆盖前者（painter's order）；
//! - 不提供 NES 调色板索引面（`Renderer::render_index` 使用默认 `None`；
//!   `--index-face` 诊断由 `game-render-nes` 后端承担）。
//!
//! 保留中立场景契约：背景与附加背景层、8×8 瓦、透明色 0、`priority=false`
//! 位于不透明背景之后、`SMALL_SPRITE_FLAG` 固定屏幕坐标、overscan 与宽视口
//! 帧尺寸约定。
//!
//! 证据：`docs/spec/scroll-work-accounting.md`、`docs/design/repo-map.md`；
//! 现代渲染切片的验收为单元/集成测试与 `gates/cli.py check`。

use std::collections::BTreeMap;
use std::io::Cursor;

use png::{ColorType, Decoder, Transformations};

pub use game_render_scene::oam_impl;
pub use game_render_scene::palette;
pub use game_render_scene::{install_content_assets, ModernSceneProjection, SMALL_SPRITE_FLAG};

use game_render::{
    Frame, Overlay, Renderer, Rgb, Scene, ScreenKind, Sprite, TileRef, ViewportGeometry, FRAMEBUFFER_HEIGHT,
    NES_GFX_INFO_ASSET_ID, NES_TILESET_ASSET_ID, PROJECT_ASSET_ID_BASE,
};

/// 输出帧宽（NES NTSC 可见宽；宽视口由 `render_scrolled_viewport` 覆盖）。
pub const WIDTH: u32 = 256;
/// 输出帧高（帧缓冲含 overscan；可见高 224）。
pub const HEIGHT: u32 = 240;

const CHR_SIZE: usize = 0x2000;
const BG_PATTERN_BASE: usize = 0x1000;
const SPRITE_PATTERN_BASE: usize = 0x0000;

/// `game-data` GFXInfo 描述子 id（资产表序常量，与 `game-render-nes::gfx_id` 相同）。
mod gfx_id {
    pub const SAMUS: u8 = 0;
    pub const BRIN_BG1: u8 = 3;
    pub const BRINSTAR_SPRITES: u8 = 6;
    pub const CREBG1: u8 = 4;
    pub const CREBG2: u8 = 5;
    pub const NORF_BG1: u8 = 7;
    pub const NORF_BG2: u8 = 8;
    pub const NORFAIR_SPRITES: u8 = 9;
    pub const INTRO_SPRITES: u8 = 20;
    pub const TITLE: u8 = 21;
    pub const SOLID_1FC0: u8 = 22;
    pub const FONT_COMPLETE: u8 = 23;
    pub const FONT_HUD: u8 = 24;
    pub const SOLID_0FC0: u8 = 25;
    pub const BOSS_BG: u8 = 10;
    pub const TOUR_BG: u8 = 11;
    pub const ZEBETITE: u8 = 12;
    pub const TOURIAN_FONT: u8 = 13;
    pub const TOURIAN_SPRITES: u8 = 14;
    pub const KRAI_BG2: u8 = 15;
    pub const KRAI_BG3: u8 = 16;
    pub const KRAID_SPRITES: u8 = 17;
    pub const RIDL_BG: u8 = 18;
    pub const RIDLEY_SPRITES: u8 = 19;
    pub const FONT_TOURIAN: u8 = 26;
    pub const EXCLAMATION: u8 = 28;
}

const BRINSTAR_GFX: &[u8] = &[
    gfx_id::SAMUS,
    gfx_id::BRIN_BG1,
    gfx_id::CREBG1,
    gfx_id::CREBG2,
    gfx_id::BRINSTAR_SPRITES,
    gfx_id::SOLID_0FC0,
    gfx_id::SOLID_1FC0,
    gfx_id::FONT_HUD,
];
const NORFAIR_GFX: &[u8] = &[
    gfx_id::SAMUS,
    gfx_id::CREBG1,
    gfx_id::CREBG2,
    gfx_id::NORF_BG1,
    gfx_id::NORF_BG2,
    gfx_id::NORFAIR_SPRITES,
    gfx_id::SOLID_0FC0,
    gfx_id::SOLID_1FC0,
    gfx_id::FONT_HUD,
];
const KRAID_GFX: &[u8] = &[
    gfx_id::SAMUS,
    gfx_id::CREBG1,
    gfx_id::CREBG2,
    gfx_id::BOSS_BG,
    gfx_id::KRAI_BG2,
    gfx_id::KRAI_BG3,
    gfx_id::KRAID_SPRITES,
    gfx_id::SOLID_0FC0,
    gfx_id::SOLID_1FC0,
    gfx_id::FONT_HUD,
];
const TOURIAN_GFX: &[u8] = &[
    gfx_id::SAMUS,
    gfx_id::CREBG2,
    gfx_id::BOSS_BG,
    gfx_id::TOUR_BG,
    gfx_id::ZEBETITE,
    gfx_id::TOURIAN_FONT,
    gfx_id::TOURIAN_SPRITES,
    gfx_id::FONT_TOURIAN,
    gfx_id::EXCLAMATION,
    gfx_id::SOLID_0FC0,
    gfx_id::SOLID_1FC0,
    gfx_id::FONT_HUD,
];
const RIDLEY_GFX: &[u8] = &[
    gfx_id::SAMUS,
    gfx_id::CREBG1,
    gfx_id::CREBG2,
    gfx_id::BOSS_BG,
    gfx_id::RIDL_BG,
    gfx_id::RIDLEY_SPRITES,
    gfx_id::SOLID_0FC0,
    gfx_id::SOLID_1FC0,
    gfx_id::FONT_HUD,
];

/// 标题 GFX 描述符集合（与 `game-render-nes::title::TITLE_GFX_IDS` 相同的资产集合）。
const TITLE_GFX_IDS: &[u8] = &[
    gfx_id::SAMUS,
    gfx_id::TITLE,
    gfx_id::INTRO_SPRITES,
    gfx_id::FONT_COMPLETE,
    gfx_id::FONT_HUD,
    gfx_id::SOLID_0FC0,
    gfx_id::SOLID_1FC0,
];

fn gfx_ids_for_area(area: u8) -> Option<&'static [u8]> {
    match area {
        0 => Some(BRINSTAR_GFX),
        1 => Some(NORFAIR_GFX),
        2 => Some(KRAID_GFX),
        3 => Some(TOURIAN_GFX),
        4 => Some(RIDLEY_GFX),
        _ => None,
    }
}

/// 项目 PNG 表（8×8 瓦片集合；背景 Tileset 与精灵 SpritePage 共用同一布局）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ProjectSheet {
    /// 按 `tile_id * 64 + y * 8 + x` 存储的 RGBA 像素。
    tiles: Vec<[u8; 4]>,
}

impl ProjectSheet {
    fn pixel(&self, tile: u16, px: usize, py: usize) -> Option<[u8; 4]> {
        self.tiles.get(usize::from(tile) * 64 + py * 8 + px).copied()
    }
}

/// 解码 `id >= PROJECT_ASSET_ID_BASE` 的 PNG 资产为项目表（背景 tileset 或精灵页）；
/// 非 PNG/损坏/尺寸不是 8 的倍数者跳过（视为无项目表，按 NES 回退）。
fn decode_project_sheets(assets: &BTreeMap<u16, Vec<u8>>) -> BTreeMap<u16, ProjectSheet> {
    assets
        .iter()
        .filter(|(id, _)| **id >= PROJECT_ASSET_ID_BASE)
        .filter_map(|(id, bytes)| decode_png_sheet(bytes).map(|sheet| (*id, sheet)))
        .collect()
}

fn decode_png_sheet(bytes: &[u8]) -> Option<ProjectSheet> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let width = usize::try_from(info.width).ok()?;
    let height = usize::try_from(info.height).ok()?;
    if width == 0 || height == 0 || width % 8 != 0 || height % 8 != 0 {
        return None;
    }
    let expected_pixels = width.checked_mul(height)?;
    let data = &buf[..info.buffer_size()];
    let pixels = match info.color_type {
        ColorType::Rgba => data
            .chunks_exact(4)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect::<Vec<_>>(),
        ColorType::Rgb => data
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2], 255])
            .collect::<Vec<_>>(),
        ColorType::GrayscaleAlpha => data
            .chunks_exact(2)
            .map(|c| [c[0], c[0], c[0], c[1]])
            .collect::<Vec<_>>(),
        ColorType::Grayscale => data
            .chunks_exact(1)
            .map(|c| [c[0], c[0], c[0], 255])
            .collect::<Vec<_>>(),
        _ => return None,
    };
    if pixels.len() != expected_pixels {
        return None;
    }
    let tile_columns = width / 8;
    let tile_rows = height / 8;
    let tile_count = tile_columns.checked_mul(tile_rows)?;
    let mut tiles = vec![[0u8; 4]; tile_count.checked_mul(64)?];
    for ty in 0..tile_rows {
        for tx in 0..tile_columns {
            let tile = ty * tile_columns + tx;
            for py in 0..8 {
                for px in 0..8 {
                    tiles[tile * 64 + py * 8 + px] = pixels[(ty * 8 + py) * width + tx * 8 + px];
                }
            }
        }
    }
    Some(ProjectSheet { tiles })
}

/// 现代呈现后端：持有从内容包资产构建的只读图案表与项目 PNG tileset。
pub struct ModernRenderer {
    chr: Vec<u8>,
    gfx_ids: Vec<u8>,
    gfx_data: Vec<u8>,
    gfx_info: Vec<u8>,
    project_sheets: BTreeMap<u16, ProjectSheet>,
}

fn build_chr(gfx_data: &[u8], gfx_info: &[u8], ids: &[u8]) -> Option<Vec<u8>> {
    let (entries, _) = game_data::parse_gfx_info(gfx_info, 29)?;
    let mut offsets = Vec::with_capacity(entries.len());
    let mut offset = 0usize;
    for entry in &entries {
        offsets.push(offset);
        offset = offset.checked_add(usize::from(entry.size))?;
    }
    if offset != gfx_data.len() {
        return None;
    }
    let mut chr = vec![0u8; CHR_SIZE];
    for &id in ids {
        let idx = usize::from(id);
        let entry = entries.get(idx)?;
        let start = offsets[idx];
        let block = gfx_data.get(start..start + usize::from(entry.size))?;
        let dest = usize::from(entry.dest);
        if dest >= CHR_SIZE {
            continue;
        }
        let n = block.len().min(CHR_SIZE - dest);
        chr[dest..dest + n].copy_from_slice(&block[..n]);
    }
    Some(chr)
}

impl ModernRenderer {
    /// 从已安装内容包的全局资产按显式 GFX 描述符 id 集合构建图案表。
    /// 资产缺失/损坏或 id 越界返回 `None`。
    pub fn from_content_assets(assets: &BTreeMap<u16, Vec<u8>>, ids: &[u8]) -> Option<Self> {
        let gfx_data = assets.get(&NES_TILESET_ASSET_ID)?;
        let gfx_info = assets.get(&NES_GFX_INFO_ASSET_ID)?;
        let chr = build_chr(gfx_data, gfx_info, ids)?;
        Some(Self {
            chr,
            gfx_ids: ids.to_vec(),
            gfx_data: gfx_data.clone(),
            gfx_info: gfx_info.clone(),
            project_sheets: decode_project_sheets(assets),
        })
    }

    /// 按区域从内容包资产构建该区域初始图案表；区域号越界、资产缺失或表损坏返回 `None`。
    pub fn for_area_with_assets(assets: &BTreeMap<u16, Vec<u8>>, area: u8) -> Option<Self> {
        Self::from_content_assets(assets, gfx_ids_for_area(area)?)
    }

    fn select_gfx_ids(&mut self, ids: &[u8]) {
        if self.gfx_ids == ids {
            return;
        }
        if let Some(chr) = build_chr(&self.gfx_data, &self.gfx_info, ids) {
            self.chr = chr;
            self.gfx_ids = ids.to_vec();
        }
    }

    /// 渲染场景并在其上叠加一组屏幕固定 8×8 小精灵（HUD 等）。
    #[must_use]
    pub fn render_with_small_sprites(&self, scene: &Scene, small_sprites: &[Sprite]) -> Frame {
        self.render_layers(scene, small_sprites, 0, 0, WIDTH, HEIGHT, 0)
    }

    fn pattern_pixel(&self, base: usize, tile: u16, px: usize, py: usize) -> u8 {
        let off = base + usize::from(tile & 0xFF) * 16;
        let lo = self.chr.get(off + py).copied().unwrap_or(0);
        let hi = self.chr.get(off + 8 + py).copied().unwrap_or(0);
        let bit = 7 - px;
        ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1)
    }

    fn render_layers(
        &self,
        scene: &Scene,
        small_sprites: &[Sprite],
        offset_x: i32,
        offset_y: i32,
        width: u32,
        height: u32,
        overlay_y_base: i32,
    ) -> Frame {
        let mut rgb = vec![0u8; (width * height * 3) as usize];
        self.rasterize(
            scene,
            small_sprites,
            offset_x,
            offset_y,
            &mut rgb,
            width as usize,
            height as usize,
        );
        paint_overlays(
            self,
            &mut rgb,
            width as usize,
            height as usize,
            overlay_y_base,
            &scene.overlays,
        );
        Frame { width, height, rgb }
    }

    /// 背景 + 精灵栅格化。与现代渲染器语义一致：无每线精灵上限、无 OAM 抢占掩码。
    fn rasterize(
        &self,
        scene: &Scene,
        small_sprites: &[Sprite],
        offset_x: i32,
        offset_y: i32,
        rgb: &mut [u8],
        width: usize,
        height: usize,
    ) {
        // 1) 底色铺满（背景/精灵透明像素透出 backdrop）。
        for yi in 0..height {
            for xi in 0..width {
                put(rgb, width, xi, yi, scene.backdrop);
            }
        }

        // 2) 背景与附加背景层：透明色 0 不写入，记录不透明掩码供 priority=false 精灵判定。
        let mut bg_opaque = vec![false; width * height];
        for grid in std::iter::once(&scene.background).chain(scene.background_layers.iter()) {
            let cols = usize::from(grid.columns);
            let rows = usize::from(grid.rows);
            for ty in 0..rows {
                for tx in 0..cols {
                    let index = ty * cols + tx;
                    let Some(cell) = grid.cells.get(index) else {
                        continue;
                    };
                    let project_tileset = grid
                        .tilesets
                        .get(index)
                        .copied()
                        .flatten()
                        .and_then(|id| self.project_sheets.get(&id));
                    let group = usize::from(cell.palette & 3);
                    for py in 0..8i32 {
                        for px in 0..8i32 {
                            let x = tx as i32 * 8 + px - offset_x;
                            let y = ty as i32 * 8 + py - offset_y;
                            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                                continue;
                            }
                            let xi = x as usize;
                            let yi = y as usize;
                            let (opaque, color) = match project_tileset
                                .and_then(|ts| ts.pixel(cell.tile, px as usize, py as usize))
                            {
                                Some(rgba) if rgba[3] != 0 => {
                                    let src = Rgb {
                                        r: rgba[0],
                                        g: rgba[1],
                                        b: rgba[2],
                                    };
                                    let color = if rgba[3] == 255 {
                                        src
                                    } else {
                                        blend_pixel(get(rgb, width, xi, yi), src, rgba[3])
                                    };
                                    (true, color)
                                }
                                Some(_) => (false, Rgb::default()),
                                None => {
                                    let pix = self.pattern_pixel(BG_PATTERN_BASE, cell.tile, px as usize, py as usize);
                                    if pix == 0 {
                                        (false, Rgb::default())
                                    } else {
                                        (true, scene.palette_background[group][usize::from(pix)])
                                    }
                                }
                            };
                            if !opaque {
                                continue;
                            }
                            bg_opaque[yi * width + xi] = true;
                            put(rgb, width, xi, yi, color);
                        }
                    }
                }
            }
        }

        // 3) 精灵：按场景顺序绘制，后绘制者覆盖前者（现代 painter's order）。
        //    没有每扫描线 8 颗限制，也没有 NES 低 OAM 编号的 claimed 抢占。
        for sprite in &scene.sprites {
            let fixed = sprite.tile & SMALL_SPRITE_FLAG != 0;
            draw_sprite(
                self,
                scene,
                &bg_opaque,
                sprite,
                if fixed { 0 } else { offset_x },
                if fixed { 0 } else { offset_y },
                rgb,
                width,
                height,
            );
        }
        for sprite in small_sprites {
            draw_sprite(self, scene, &bg_opaque, sprite, 0, 0, rgb, width, height);
        }
    }
}

impl Renderer for ModernRenderer {
    fn select(&mut self, kind: ScreenKind, area: u8) {
        let ids: &[u8] = match kind {
            ScreenKind::Title | ScreenKind::Menu => TITLE_GFX_IDS,
            _ => match gfx_ids_for_area(area) {
                Some(ids) => ids,
                None => return,
            },
        };
        self.select_gfx_ids(ids);
    }

    fn render(&self, scene: &Scene) -> Frame {
        self.render_layers(scene, &[], 0, 0, WIDTH, HEIGHT, 0)
    }

    fn render_scrolled(&self, scene: &Scene, offset_x: i32, offset_y: i32) -> Frame {
        self.render_layers(scene, &[], offset_x, offset_y, WIDTH, HEIGHT, 0)
    }

    fn render_scrolled_viewport(
        &self,
        scene: &Scene,
        offset_x: i32,
        offset_y: i32,
        geometry: ViewportGeometry,
    ) -> Frame {
        if !geometry.is_valid() {
            return self.render_scrolled(scene, offset_x, offset_y);
        }
        self.render_layers(
            scene,
            &[],
            offset_x,
            offset_y,
            u32::from(geometry.width),
            u32::from(FRAMEBUFFER_HEIGHT),
            i32::from(geometry.y_first().unwrap_or(0)),
        )
    }
}

fn put(rgb: &mut [u8], width: usize, x: usize, y: usize, color: Rgb) {
    let idx = (y * width + x) * 3;
    rgb[idx] = color.r;
    rgb[idx + 1] = color.g;
    rgb[idx + 2] = color.b;
}

fn get(rgb: &[u8], width: usize, x: usize, y: usize) -> Rgb {
    let idx = (y * width + x) * 3;
    Rgb {
        r: rgb[idx],
        g: rgb[idx + 1],
        b: rgb[idx + 2],
    }
}

/// 将源像素按 alpha 覆盖到目标像素上（整数四舍五入），alpha 为 0 时返回目标原色。
fn blend_pixel(dst: Rgb, src: Rgb, alpha: u8) -> Rgb {
    let a = u32::from(alpha);
    let inv = 255 - a;
    let mix = |s: u8, d: u8| -> u8 { ((u32::from(s) * a + u32::from(d) * inv + 127) / 255) as u8 };
    Rgb {
        r: mix(src.r, dst.r),
        g: mix(src.g, dst.g),
        b: mix(src.b, dst.b),
    }
}

/// 绘制一颗 8×8 瓦片精灵；坐标为世界坐标（会减 `offset_x/offset_y`）或屏幕固定坐标。
/// `priority=false` 的像素只画在背景透明处。
#[allow(clippy::too_many_arguments)]
fn draw_sprite(
    renderer: &ModernRenderer,
    scene: &Scene,
    bg_opaque: &[bool],
    sprite: &Sprite,
    offset_x: i32,
    offset_y: i32,
    rgb: &mut [u8],
    width: usize,
    height: usize,
) {
    let group = usize::from(sprite.palette & 3);
    let tile = sprite.tile & !SMALL_SPRITE_FLAG;
    let project_sheet = sprite.asset.and_then(|id| renderer.project_sheets.get(&id));
    for sy in 0..8i32 {
        for sx in 0..8i32 {
            let fx = if sprite.flip_horizontal { 7 - sx } else { sx };
            let fy = if sprite.flip_vertical { 7 - sy } else { sy };
            let (color, alpha) = match project_sheet {
                Some(sheet) => {
                    let Some(pixel) = sheet.pixel(tile, fx as usize, fy as usize) else {
                        continue;
                    };
                    if pixel[3] == 0 {
                        continue;
                    }
                    (
                        Rgb {
                            r: pixel[0],
                            g: pixel[1],
                            b: pixel[2],
                        },
                        pixel[3],
                    )
                }
                None => {
                    let pix = renderer.pattern_pixel(SPRITE_PATTERN_BASE, tile, fx as usize, fy as usize);
                    if pix == 0 {
                        continue;
                    }
                    (scene.palette_sprite[group][usize::from(pix)], 255)
                }
            };
            let x = sprite.x - offset_x + sx;
            let y = sprite.y - offset_y + sy;
            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                continue;
            }
            let xi = x as usize;
            let yi = y as usize;
            if !sprite.priority && bg_opaque[yi * width + xi] {
                continue;
            }
            let color = if alpha == 255 {
                color
            } else {
                blend_pixel(get(rgb, width, xi, yi), color, alpha)
            };
            put(rgb, width, xi, yi, color);
        }
    }
}

/// 将语义叠加层画到 RGB 帧缓冲上；坐标以可见视口左上角为原点，`y_base` 为
/// 帧缓冲顶部 overscan 行数（NES 224 高视口时为 8）。
fn paint_overlays(
    renderer: &ModernRenderer,
    rgb: &mut [u8],
    width: usize,
    height: usize,
    y_base: i32,
    overlays: &[Overlay],
) {
    for overlay in overlays {
        match overlay {
            Overlay::Rect(rect) => {
                let color = [rect.color.r, rect.color.g, rect.color.b];
                for py in 0..i32::from(rect.height) {
                    let y = rect.y + y_base + py;
                    if y < 0 || y >= height as i32 {
                        continue;
                    }
                    for px in 0..i32::from(rect.width) {
                        let x = rect.x + px;
                        if x < 0 || x >= width as i32 {
                            continue;
                        }
                        let idx = (y as usize * width + x as usize) * 3;
                        rgb[idx..idx + 3].copy_from_slice(&color);
                    }
                }
            }
            Overlay::Text(text) => paint_text(rgb, width, height, y_base, text),
            Overlay::Sprite(sprite) => {
                let Some(sheet) = renderer.project_sheets.get(&sprite.asset) else {
                    continue;
                };
                for sy in 0..8i32 {
                    for sx in 0..8i32 {
                        let fx = if sprite.flip_h { 7 - sx } else { sx };
                        let fy = if sprite.flip_v { 7 - sy } else { sy };
                        let Some(pixel) = sheet.pixel(sprite.index, fx as usize, fy as usize) else {
                            continue;
                        };
                        if pixel[3] == 0 {
                            continue;
                        }
                        let x = sprite.x + sx;
                        let y = sprite.y + y_base + sy;
                        if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                            continue;
                        }
                        let xi = x as usize;
                        let yi = y as usize;
                        let color = Rgb {
                            r: pixel[0],
                            g: pixel[1],
                            b: pixel[2],
                        };
                        let blended = if pixel[3] == 255 {
                            color
                        } else {
                            blend_pixel(get(rgb, width, xi, yi), color, pixel[3])
                        };
                        put(rgb, width, xi, yi, blended);
                    }
                }
            }
        }
    }
}

/// 5×7 位图字体（大写字母、数字、常用标点；每行 5 位，位 4 为最左列）。
fn glyph(c: char) -> &'static [u8; 7] {
    const BLANK: [u8; 7] = [0; 7];
    match c.to_ascii_uppercase() {
        'A' => &[0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => &[0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => &[0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => &[0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => &[0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => &[0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => &[0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => &[0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => &[0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => &[0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => &[0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => &[0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => &[0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001],
        'N' => &[0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => &[0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => &[0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => &[0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => &[0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => &[0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => &[0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => &[0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => &[0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => &[0b10001, 0b10001, 0b10001, 0b10001, 0b10101, 0b11011, 0b10001],
        'X' => &[0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => &[0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => &[0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => &[0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => &[0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => &[0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => &[0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
        '4' => &[0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => &[0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => &[0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => &[0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => &[0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => &[0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '!' => &[0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '.' => &[0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00110],
        ',' => &[0b00000, 0b00000, 0b00000, 0b00000, 0b00110, 0b00110, 0b01100],
        ':' => &[0b00000, 0b00110, 0b00110, 0b00000, 0b00110, 0b00110, 0b00000],
        '-' => &[0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '+' => &[0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        '/' => &[0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '(' => &[0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => &[0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '?' => &[0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100],
        '%' => &[0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        '=' => &[0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '[' => &[0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        ']' => &[0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        '_' => &[0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        '*' => &[0b00000, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0b00000],
        '<' => &[0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        '>' => &[0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        '\'' => &[0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
        _ => &BLANK,
    }
}

/// 将文本叠加层画到帧缓冲（`y_base` 与矩形叠加层一致）。
fn paint_text(rgb: &mut [u8], width: usize, height: usize, y_base: i32, text: &game_render::TextOverlay) {
    let color = [text.color.r, text.color.g, text.color.b];
    let scale = i32::from(text.scale.max(1));
    let mut cursor_x = text.x;
    let mut cursor_y = text.y;
    for ch in text.text.chars() {
        match ch {
            '\n' => {
                cursor_x = text.x;
                cursor_y += 8 * scale;
                continue;
            }
            '\r' => continue,
            '\t' => {
                cursor_x += 4 * 6 * scale;
                continue;
            }
            _ => {}
        }
        let rows = glyph(ch);
        for (row_index, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    let y = cursor_y + y_base + row_index as i32 * scale + dy;
                    if y < 0 || y >= height as i32 {
                        continue;
                    }
                    for dx in 0..scale {
                        let x = cursor_x + col * scale + dx;
                        if x < 0 || x >= width as i32 {
                            continue;
                        }
                        let idx = (y as usize * width + x as usize) * 3;
                        rgb[idx..idx + 3].copy_from_slice(&color);
                    }
                }
            }
        }
        cursor_x += 6 * scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_render::scene::{ColorRect, TileGrid};
    use game_render::{SpriteOverlay, TileRef};

    fn synthetic_renderer() -> ModernRenderer {
        let mut chr = vec![0u8; CHR_SIZE];
        // tile 0 背景像素 (0,0)=色 1。
        chr[BG_PATTERN_BASE] = 0x80;
        // tile 1 精灵像素 (0,0)=色 1。
        chr[SPRITE_PATTERN_BASE + 16] = 0x80;
        ModernRenderer {
            chr,
            gfx_ids: Vec::new(),
            gfx_data: Vec::new(),
            gfx_info: Vec::new(),
            project_sheets: BTreeMap::new(),
        }
    }

    fn scene() -> Scene {
        Scene {
            background: TileGrid::default(),
            background_layers: Vec::new(),
            sprites: Vec::new(),
            overlays: Vec::new(),
            palette_background: [[Rgb { r: 0, g: 0, b: 0 }; 4]; 4],
            palette_sprite: [[Rgb { r: 0, g: 0, b: 0 }; 4]; 4],
            backdrop: Rgb { r: 10, g: 20, b: 30 },
        }
    }

    fn pixel(frame: &Frame, x: usize, y: usize) -> [u8; 3] {
        let idx = (y * frame.width as usize + x) * 3;
        [frame.rgb[idx], frame.rgb[idx + 1], frame.rgb[idx + 2]]
    }

    #[test]
    fn empty_scene_is_filled_with_backdrop() {
        let frame = synthetic_renderer().render(&scene());
        assert_eq!((frame.width, frame.height), (WIDTH, HEIGHT));
        assert_eq!(frame.rgb.len(), 256 * 240 * 3);
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30]);
        assert_eq!(pixel(&frame, 255, 239), [10, 20, 30]);
    }

    #[test]
    fn background_tiles_use_tile_palette_and_zero_is_transparent() {
        let mut s = scene();
        s.background = TileGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 1 }],
            tilesets: Vec::new(),
        };
        s.palette_background[1][1] = Rgb { r: 200, g: 100, b: 50 };
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [200, 100, 50]);
        assert_eq!(pixel(&frame, 1, 0), [10, 20, 30]);
    }

    #[test]
    fn all_sprites_on_one_scanline_are_drawn_without_eight_sprite_limit() {
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 1, g: 2, b: 3 };
        for i in 0..16 {
            s.sprites.push(Sprite {
                x: i * 8,
                y: 0,
                tile: 1,
                palette: 0,
                priority: true,
                asset: None,
                ..Sprite::default()
            });
        }
        let frame = synthetic_renderer().render(&s);
        for i in 0..16 {
            assert_eq!(
                pixel(&frame, (i as usize) * 8, 0),
                [1, 2, 3],
                "sprite {i} should be visible"
            );
        }
    }

    #[test]
    fn later_sprites_cover_earlier_sprites_in_scene_order() {
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 10, g: 0, b: 0 };
        s.palette_sprite[1][1] = Rgb { r: 20, g: 0, b: 0 };
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1,
            palette: 0,
            priority: true,
            asset: None,
            ..Sprite::default()
        });
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1,
            palette: 1,
            priority: true,
            asset: None,
            ..Sprite::default()
        });
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [20, 0, 0], "later sprite must win");
    }

    #[test]
    fn priority_false_sprites_stay_behind_opaque_background_only() {
        let mut s = scene();
        s.background = TileGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 0 }],
            tilesets: Vec::new(),
        };
        s.palette_background[0][1] = Rgb { r: 7, g: 8, b: 9 };
        s.palette_sprite[0][1] = Rgb { r: 70, g: 80, b: 90 };
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1,
            palette: 0,
            priority: false,
            asset: None,
            ..Sprite::default()
        });
        let frame = synthetic_renderer().render(&s);
        assert_eq!(
            pixel(&frame, 0, 0),
            [7, 8, 9],
            "opaque background hides background-priority sprite"
        );

        s.sprites[0].priority = true;
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [70, 80, 90]);
    }

    #[test]
    fn viewport_scroll_keeps_hud_small_sprites_screen_fixed_and_uses_wide_width() {
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 1, g: 0, b: 0 };
        s.palette_sprite[1][1] = Rgb { r: 2, g: 0, b: 0 };
        s.sprites.push(Sprite {
            x: 10,
            y: 20,
            tile: 1 | SMALL_SPRITE_FLAG,
            palette: 0,
            priority: true,
            asset: None,
            ..Sprite::default()
        });
        s.sprites.push(Sprite {
            x: 100,
            y: 20,
            tile: 1,
            palette: 1,
            priority: true,
            asset: None,
            ..Sprite::default()
        });
        let geometry = game_render::WIDESCREEN_VIEWPORT;
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 5, 0, geometry);
        assert_eq!((frame.width, frame.height), (384, 240));
        assert_eq!(pixel(&frame, 10, 20), [1, 0, 0], "small sprite ignores scroll offset");
        assert_eq!(pixel(&frame, 95, 20), [2, 0, 0], "world sprite shifts by offset");
    }

    #[test]
    fn overlays_use_visible_viewport_y_base() {
        let mut s = scene();
        s.overlays.push(Overlay::Rect(ColorRect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            color: Rgb { r: 99, g: 98, b: 97 },
        }));
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 0, 0, game_render::NES_VIEWPORT);
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30]);
        assert_eq!(pixel(&frame, 0, 8), [99, 98, 97]);
    }

    #[test]
    fn text_overlay_draws_glyphs_with_scale_and_visible_y_base() {
        use game_render::TextOverlay;
        let mut s = scene();
        s.overlays.push(Overlay::Text(TextOverlay {
            x: 10,
            y: 0,
            text: "A".to_string(),
            color: Rgb { r: 200, g: 100, b: 50 },
            scale: 1,
        }));
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 0, 0, game_render::NES_VIEWPORT);
        // 'A' 第 0 行 0b01110：列 1..=3 有像素；y_base=8。
        assert_eq!(pixel(&frame, 10, 8), [10, 20, 30]);
        assert_eq!(pixel(&frame, 11, 8), [200, 100, 50]);
        assert_eq!(pixel(&frame, 12, 8), [200, 100, 50]);
        assert_eq!(pixel(&frame, 13, 8), [200, 100, 50]);

        s.overlays[0] = Overlay::Text(TextOverlay {
            x: 10,
            y: 0,
            text: "A".to_string(),
            color: Rgb { r: 200, g: 100, b: 50 },
            scale: 2,
        });
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 0, 0, game_render::NES_VIEWPORT);
        // scale=2：列 1 覆盖 x=12..=13，列 2 覆盖 x=14..=15；第 0 行覆盖 y=8..=9。
        assert_eq!(pixel(&frame, 12, 8), [200, 100, 50]);
        assert_eq!(pixel(&frame, 13, 9), [200, 100, 50]);
        assert_eq!(pixel(&frame, 14, 8), [200, 100, 50]);
    }

    #[test]
    fn text_overlay_handles_newlines_clipping_and_unknown_chars() {
        use game_render::TextOverlay;
        let mut s = scene();
        s.overlays.push(Overlay::Text(TextOverlay {
            x: -1,
            y: 0,
            text: "A\nB".to_string(),
            color: Rgb { r: 255, g: 0, b: 0 },
            scale: 1,
        }));
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 0, 0, game_render::NES_VIEWPORT);
        // A 第 0 行列 1 在 x=0、y=8；B 第 0 行列 1 在 x=0、y=16。
        assert_eq!(pixel(&frame, 0, 8), [255, 0, 0]);
        assert_eq!(pixel(&frame, 0, 16), [255, 0, 0]);

        let mut s = scene();
        s.overlays.push(Overlay::Text(TextOverlay {
            x: 0,
            y: 0,
            text: "a~B".to_string(),
            color: Rgb { r: 1, g: 2, b: 3 },
            scale: 1,
        }));
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 0, 0, game_render::NES_VIEWPORT);
        // 小写 'a' 按 'A' 绘制；未知 '~' 留空但前进 6 列；'B' 从 x=12 开始。
        assert_eq!(pixel(&frame, 1, 8), [1, 2, 3]);
        assert_eq!(pixel(&frame, 7, 8), [10, 20, 30]);
        assert_eq!(pixel(&frame, 12, 8), [1, 2, 3]);
    }

    #[test]
    fn render_index_is_not_supported() {
        let frame = synthetic_renderer().render_index(&scene(), 0, 0, &[0u8; 32]);
        assert_eq!(frame, None);
    }

    #[test]
    fn sprite_flip_reflects_tile_horizontally_and_vertically() {
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 1, g: 2, b: 3 };
        s.sprites.push(Sprite {
            tile: 1,
            priority: true,
            asset: None,
            flip_horizontal: true,
            ..Sprite::default()
        });
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30]);
        assert_eq!(pixel(&frame, 7, 0), [1, 2, 3]);
        s.sprites[0].flip_horizontal = false;
        s.sprites[0].flip_vertical = true;
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30]);
        assert_eq!(pixel(&frame, 0, 7), [1, 2, 3]);
    }

    #[test]
    fn priority_false_sprite_is_visible_over_transparent_background() {
        let mut s = scene();
        s.background = TileGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 1, palette: 0 }],
            tilesets: Vec::new(),
        };
        s.palette_sprite[0][1] = Rgb { r: 9, g: 8, b: 7 };
        s.sprites.push(Sprite {
            tile: 1,
            priority: false,
            asset: None,
            ..Sprite::default()
        });
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [9, 8, 7]);
    }

    #[test]
    fn render_with_small_sprites_draws_parameter_sprites_after_scene_sprites() {
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 10, g: 0, b: 0 };
        s.palette_sprite[1][1] = Rgb { r: 20, g: 0, b: 0 };
        s.sprites.push(Sprite {
            tile: 1,
            priority: true,
            asset: None,
            ..Sprite::default()
        });
        let small = [Sprite {
            tile: 1,
            palette: 1,
            priority: true,
            asset: None,
            ..Sprite::default()
        }];
        let frame = synthetic_renderer().render_with_small_sprites(&s, &small);
        assert_eq!(pixel(&frame, 0, 0), [20, 0, 0]);
    }

    #[test]
    fn content_chr_matches_legacy_gfx_blocks() {
        if !game_data::assets::ensure_ready() {
            eprintln!("SKIP: 需要本机 NES 资产包 assets/metroid.pack");
            return;
        }
        let mut assets = BTreeMap::new();
        assets.insert(NES_TILESET_ASSET_ID, game_data::assets::gfx_data().to_vec());
        assets.insert(NES_GFX_INFO_ASSET_ID, game_data::assets::gfx_info().to_vec());
        let renderer = ModernRenderer::for_area_with_assets(&assets, 0).expect("brinstar renderer");
        let (entries, _) = game_data::parse_gfx_info(game_data::assets::gfx_info(), 29).unwrap();
        let mut expected = vec![0u8; CHR_SIZE];
        for &id in BRINSTAR_GFX {
            let entry = &entries[usize::from(id)];
            let block = game_data::assets::gfx_block(usize::from(id)).unwrap();
            let dest = usize::from(entry.dest);
            if dest >= CHR_SIZE {
                continue;
            }
            let n = usize::from(entry.size).min(block.len()).min(CHR_SIZE - dest);
            expected[dest..dest + n].copy_from_slice(&block[..n]);
        }
        assert_eq!(renderer.chr, expected);
    }

    #[test]
    fn widescreen_viewport_renders_beyond_nes_width_and_clips_edges() {
        let mut s = scene();
        s.background = TileGrid {
            columns: 48,
            rows: 2,
            cells: vec![TileRef { tile: 1, palette: 0 }; 48 * 2],
            tilesets: Vec::new(),
        };
        s.background.cells[48 + 32] = TileRef { tile: 0, palette: 0 };
        s.palette_background[0][1] = Rgb { r: 7, g: 8, b: 9 };
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 0, 0, game_render::WIDESCREEN_VIEWPORT);
        assert_eq!((frame.width, frame.height), (384, 240));
        assert_eq!(pixel(&frame, 256, 8), [7, 8, 9]);
        assert_eq!(pixel(&frame, 383, 8), [10, 20, 30]);
        let frame = synthetic_renderer().render_scrolled_viewport(&s, 5, 0, game_render::WIDESCREEN_VIEWPORT);
        assert_eq!(pixel(&frame, 251, 8), [7, 8, 9]);
    }

    #[test]
    fn area_gfx_sets_are_area_specific_and_reject_unknown_area() {
        let assets = synthetic_content_assets();
        let brinstar = ModernRenderer::for_area_with_assets(&assets, 0).expect("Brinstar GFX");
        let norfair = ModernRenderer::for_area_with_assets(&assets, 1).expect("Norfair GFX");
        assert_ne!(brinstar.chr, norfair.chr);
        assert!(ModernRenderer::for_area_with_assets(&assets, 5).is_none());
        assert!(ModernRenderer::from_content_assets(&BTreeMap::new(), BRINSTAR_GFX).is_none());
        let mut renderer = ModernRenderer::for_area_with_assets(&assets, 0).expect("Brinstar GFX");
        let before = renderer.chr.clone();
        renderer.select(ScreenKind::Game, 1);
        assert_ne!(renderer.chr, before, "select 应切换到区域图案表");
    }

    fn synthetic_content_assets() -> BTreeMap<u16, Vec<u8>> {
        let mut info = vec![0u8; 29 * 7];
        let mut data = Vec::new();
        for id in 0..29usize {
            let entry = &mut info[id * 7..id * 7 + 7];
            entry[0] = 0;
            entry[1..3].copy_from_slice(&0u16.to_le_bytes());
            let dest = (0x1000u16).wrapping_add((id as u16) * 16);
            entry[3..5].copy_from_slice(&dest.to_le_bytes());
            entry[5..7].copy_from_slice(&16u16.to_le_bytes());
            data.extend((0..16).map(|i| (id as u8).wrapping_mul(3).wrapping_add(i as u8)));
        }
        let mut assets = BTreeMap::new();
        assets.insert(NES_TILESET_ASSET_ID, data);
        assets.insert(NES_GFX_INFO_ASSET_ID, info);
        assets
    }

    fn encode_rgba_png(width: u32, height: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data: Vec<u8> = pixels.iter().flat_map(|pixel| *pixel).collect();
            writer.write_image_data(&data).unwrap();
        }
        out
    }

    fn encode_rgb_png(width: u32, height: u32, pixels: &[[u8; 3]]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data: Vec<u8> = pixels.iter().flat_map(|pixel| *pixel).collect();
            writer.write_image_data(&data).unwrap();
        }
        out
    }

    #[test]
    fn project_png_tileset_draws_background_pixels_and_alpha_is_transparent() {
        let mut pixels = vec![[0u8; 4]; 16 * 8];
        pixels[0] = [200, 10, 20, 255];
        pixels[8] = [0, 0, 255, 255];
        let png = encode_rgba_png(16, 8, &pixels);
        let mut assets = synthetic_content_assets();
        assets.insert(1000, png);
        let renderer = ModernRenderer::from_content_assets(&assets, &[]).expect("renderer");
        let mut s = scene();
        s.background = TileGrid {
            columns: 2,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 1 }, TileRef { tile: 1, palette: 1 }],
            tilesets: vec![Some(1000), Some(1000)],
        };
        s.palette_background[1][1] = Rgb { r: 9, g: 9, b: 9 };
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [200, 10, 20]);
        assert_eq!(pixel(&frame, 1, 0), [10, 20, 30], "alpha=0 必须透明");
        assert_eq!(pixel(&frame, 8, 0), [0, 0, 255]);
    }

    #[test]
    fn project_png_tileset_accepts_rgb_and_rejects_unaligned_geometry() {
        let mut pixels = vec![[0u8; 3]; 8 * 8];
        pixels[0] = [1, 2, 3];
        let png = encode_rgb_png(8, 8, &pixels);
        let tileset = decode_png_sheet(&png).expect("rgb png should decode");
        assert_eq!(tileset.pixel(0, 0, 0), Some([1, 2, 3, 255]));

        let bad = encode_rgb_png(9, 8, &vec![[0u8; 3]; 72]);
        assert!(decode_png_sheet(&bad).is_none(), "unaligned PNG must be rejected");
    }

    #[test]
    fn missing_or_short_project_tileset_falls_back_to_nes_chr() {
        let mut s = scene();
        s.background = TileGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 1 }],
            tilesets: vec![Some(9999)],
        };
        s.palette_background[1][1] = Rgb { r: 200, g: 100, b: 50 };
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [200, 100, 50]);

        let mut short = s.clone();
        short.background.tilesets.clear();
        let frame = synthetic_renderer().render(&short);
        assert_eq!(
            pixel(&frame, 0, 0),
            [200, 100, 50],
            "short tilesets must fall back per cell"
        );
    }

    #[test]
    fn project_png_tileset_blocks_priority_false_sprite_and_renders_wide() {
        let mut renderer = synthetic_renderer();
        let mut tiles = vec![[0u8; 4]; 64];
        tiles[0] = [30, 40, 50, 255];
        renderer.project_sheets.insert(1000, ProjectSheet { tiles });
        let mut s = scene();
        s.background = TileGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 0 }],
            tilesets: vec![Some(1000)],
        };
        s.palette_sprite[0][1] = Rgb { r: 1, g: 2, b: 3 };
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1,
            palette: 0,
            priority: false,
            asset: None,
            ..Sprite::default()
        });
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [30, 40, 50]);

        let mut wide = scene();
        wide.background = TileGrid {
            columns: 48,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 0 }; 48],
            tilesets: vec![Some(1000); 48],
        };
        let frame = renderer.render_scrolled_viewport(&wide, 0, 0, game_render::WIDESCREEN_VIEWPORT);
        assert_eq!(frame.width, 384);
        assert_eq!(pixel(&frame, 320, 0), [30, 40, 50]);
        assert_eq!(pixel(&frame, 383, 0), [10, 20, 30]);
    }
    #[test]
    fn project_png_sprite_draws_and_alpha_is_transparent() {
        let mut renderer = synthetic_renderer();
        let mut tiles = vec![[0u8; 4]; 64];
        tiles[0] = [11, 22, 33, 255];
        renderer.project_sheets.insert(1000, ProjectSheet { tiles });
        let mut s = scene();
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 0,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
            asset: Some(1000),
        });
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [11, 22, 33]);
        assert_eq!(pixel(&frame, 1, 0), [10, 20, 30], "alpha=0 必须透明");
    }

    #[test]
    fn authored_project_sprite_page_1001_decodes_and_renders_real_asset() {
        let png = include_bytes!("../../../data/content/assets/sprites/modern_samus_crouch_1001.png");
        let mut assets = BTreeMap::new();
        assets.insert(1001u16, png.to_vec());
        let sheets = decode_project_sheets(&assets);
        let sheet = sheets
            .get(&1001)
            .expect("asset 1001 must decode as a 2x3 project sheet");
        assert_eq!(sheet.tiles.len(), 6 * 64, "16x24 PNG = 2x3 tiles");

        let mut renderer = synthetic_renderer();
        renderer.project_sheets.insert(1001, sheet.clone());
        let mut s = scene();
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 0,
            palette: 0,
            priority: true,
            asset: Some(1001),
            ..Sprite::default()
        });
        let frame = renderer.render(&s);
        // 生成器 visor 区域（x=4..11, y=4..6）在 tile 0 内 → 屏幕 (4,4)。
        assert_eq!(pixel(&frame, 4, 4), [64, 224, 160]);
        // (0,0) 是透明像素，保留 backdrop。
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30]);
    }

    #[test]
    fn authored_project_sprite_page_1002_decodes_and_renders_real_fire_asset() {
        let png = include_bytes!("../../../data/content/assets/sprites/modern_samus_crouch_fire_1002.png");
        let mut assets = BTreeMap::new();
        assets.insert(1002u16, png.to_vec());
        let sheets = decode_project_sheets(&assets);
        let sheet = sheets
            .get(&1002)
            .expect("asset 1002 must decode as a 2x3 project sheet");
        assert_eq!(sheet.tiles.len(), 6 * 64, "16x24 PNG = 2x3 tiles");

        let mut renderer = synthetic_renderer();
        renderer.project_sheets.insert(1002, sheet.clone());
        let mut s = scene();
        for i in 0..6 {
            s.sprites.push(Sprite {
                x: (i % 2) * 8,
                y: (i / 2) * 8,
                tile: i as u16,
                palette: 0,
                priority: true,
                asset: Some(1002),
                ..Sprite::default()
            });
        }
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 4, 4), [64, 224, 160], "visor 与 1001 相同的装甲底色");
        assert_eq!(pixel(&frame, 13, 10), [255, 236, 128], "1002 枪口高亮像素");
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30], "透明像素保留 backdrop");
    }

    #[test]
    fn authored_project_sprite_page_1004_renders_hud_icon_overlay() {
        let png = include_bytes!("../../../data/content/assets/sprites/modern_missile_icon_1004.png");
        let mut assets = BTreeMap::new();
        assets.insert(1004u16, png.to_vec());
        let sheets = decode_project_sheets(&assets);
        let sheet = sheets
            .get(&1004)
            .expect("asset 1004 must decode as an 8x8 project sheet");
        assert_eq!(sheet.tiles.len(), 64, "8x8 PNG = 1 tile");

        let mut renderer = synthetic_renderer();
        renderer.project_sheets.insert(1004, sheet.clone());
        let mut s = scene();
        s.overlays.push(Overlay::Sprite(SpriteOverlay {
            x: 8,
            y: 216,
            asset: 1004,
            index: 0,
            flip_h: false,
            flip_v: false,
        }));
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 12, 217), [255, 80, 80], "弹头像素");
        assert_eq!(pixel(&frame, 11, 219), [160, 200, 255], "弹体侧边像素");
        assert_eq!(pixel(&frame, 8, 216), [10, 20, 30], "透明像素保留 backdrop");

        let mut clipped = scene();
        clipped.overlays.push(Overlay::Sprite(SpriteOverlay {
            x: 252,
            y: 236,
            asset: 1004,
            index: 0,
            flip_h: true,
            flip_v: true,
        }));
        let frame = renderer.render(&clipped);
        assert_eq!(pixel(&frame, 254, 236), [255, 220, 64], "翻转尾焰在裁切范围内可见");
        assert_eq!(pixel(&frame, 252, 236), [10, 20, 30], "翻转后透明角保留 backdrop");
    }

    #[test]
    fn authored_project_sprite_page_1005_renders_hud_energy_icon_overlay() {
        let png = include_bytes!("../../../data/content/assets/sprites/modern_energy_icon_1005.png");
        let mut assets = BTreeMap::new();
        assets.insert(1005u16, png.to_vec());
        let sheets = decode_project_sheets(&assets);
        let sheet = sheets
            .get(&1005)
            .expect("asset 1005 must decode as an 8x8 project sheet");
        assert_eq!(sheet.tiles.len(), 64, "8x8 PNG = 1 tile");

        let mut renderer = synthetic_renderer();
        renderer.project_sheets.insert(1005, sheet.clone());
        let mut s = scene();
        s.overlays.push(Overlay::Sprite(SpriteOverlay {
            x: 8,
            y: 208,
            asset: 1005,
            index: 0,
            flip_h: false,
            flip_v: false,
        }));
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 11, 211), [255, 220, 64], "能量图标黄色闪电像素");
        assert_eq!(pixel(&frame, 10, 211), [160, 200, 255], "能量罐边框像素");
        assert_eq!(pixel(&frame, 8, 208), [10, 20, 30], "透明像素保留 backdrop");

        let mut clipped = scene();
        clipped.overlays.push(Overlay::Sprite(SpriteOverlay {
            x: 252,
            y: 236,
            asset: 1005,
            index: 0,
            flip_h: true,
            flip_v: true,
        }));
        let frame = renderer.render(&clipped);
        assert_eq!(pixel(&frame, 254, 236), [64, 128, 255], "翻转后的底边像素");
        assert_eq!(pixel(&frame, 253, 236), [10, 20, 30], "翻转后透明角保留 backdrop");
    }

    #[test]
    fn authored_project_sprite_page_1003_decodes_and_renders_real_aim_asset() {
        let png = include_bytes!("../../../data/content/assets/sprites/modern_samus_aim_diag_up_1003.png");
        let mut assets = BTreeMap::new();
        assets.insert(1003u16, png.to_vec());
        let sheets = decode_project_sheets(&assets);
        let sheet = sheets
            .get(&1003)
            .expect("asset 1003 must decode as a 2x4 project sheet");
        assert_eq!(sheet.tiles.len(), 8 * 64, "16x32 PNG = 2x4 tiles");

        let mut renderer = synthetic_renderer();
        renderer.project_sheets.insert(1003, sheet.clone());
        let mut s = scene();
        for i in 0..8 {
            s.sprites.push(Sprite {
                x: (i % 2) * 8,
                y: (i / 2) * 8,
                tile: i as u16,
                palette: 0,
                priority: true,
                asset: Some(1003),
                ..Sprite::default()
            });
        }
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 4, 4), [64, 224, 160], "1003 visor 高亮像素");
        assert_eq!(pixel(&frame, 6, 15), [255, 176, 64], "1003 躯干高亮像素");
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30], "透明像素保留 backdrop");
    }

    #[test]
    fn project_png_tileset_blends_partial_alpha_over_destination() {
        let mut renderer = synthetic_renderer();
        let mut tiles = vec![[0u8; 4]; 64];
        tiles[0] = [200, 10, 20, 128];
        renderer.project_sheets.insert(1000, ProjectSheet { tiles });
        let mut s = scene();
        s.backdrop = Rgb { r: 0, g: 0, b: 255 };
        s.background.columns = 1;
        s.background.rows = 1;
        s.background.cells = vec![TileRef { tile: 0, palette: 0 }];
        s.background.tilesets = vec![Some(1000)];
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [100, 5, 137], "半透明背景像素与 backdrop 混合");
    }

    #[test]
    fn project_png_sprite_blends_partial_alpha_over_previous_sprite() {
        let mut renderer = synthetic_renderer();
        let mut tiles = vec![[0u8; 4]; 64];
        tiles[0] = [77, 88, 99, 128];
        renderer.project_sheets.insert(1000, ProjectSheet { tiles });
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 200, g: 200, b: 200 };
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1,
            palette: 0,
            priority: true,
            asset: None,
            ..Sprite::default()
        });
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 0,
            palette: 0,
            priority: true,
            asset: Some(1000),
            ..Sprite::default()
        });
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [138, 144, 149], "半透明精灵像素与已绘制精灵混合");
    }

    #[test]
    fn project_png_sprite_flip_out_of_bounds_and_partial_alpha_blend() {
        let mut renderer = synthetic_renderer();
        let mut tiles = vec![[0u8; 4]; 128];
        tiles[0] = [11, 22, 33, 255];
        tiles[7] = [44, 55, 66, 255];
        tiles[1] = [77, 88, 99, 128];
        renderer.project_sheets.insert(1000, ProjectSheet { tiles });
        let mut s = scene();
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 0,
            palette: 0,
            flip_horizontal: true,
            flip_vertical: false,
            priority: true,
            asset: Some(1000),
            ..Sprite::default()
        });
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [44, 55, 66], "水平翻转取 tile 最右列");
        assert_eq!(pixel(&frame, 7, 0), [11, 22, 33]);
        assert_eq!(
            pixel(&frame, 6, 0),
            [44, 54, 65],
            "半透明像素与 backdrop 混合（翻转后位于 x=6）"
        );

        let mut out_of_bounds = scene();
        out_of_bounds.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 5,
            palette: 0,
            priority: true,
            asset: Some(1000),
            ..Sprite::default()
        });
        let frame = renderer.render(&out_of_bounds);
        assert_eq!(pixel(&frame, 0, 0), [10, 20, 30], "越界 tile 不绘制");
    }

    #[test]
    fn decode_project_sheets_only_decodes_project_ids() {
        let mut assets = BTreeMap::new();
        assets.insert(999, encode_rgba_png(8, 8, &vec![[1, 2, 3, 255]; 64]));
        assets.insert(1000, encode_rgba_png(8, 8, &vec![[1, 2, 3, 255]; 64]));
        let sheets = decode_project_sheets(&assets);
        assert_eq!(sheets.len(), 1);
        assert!(sheets.contains_key(&1000));
    }

    #[test]
    fn missing_project_sprite_sheet_falls_back_to_nes_chr() {
        let mut s = scene();
        s.palette_sprite[0][1] = Rgb { r: 44, g: 55, b: 66 };
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1,
            palette: 0,
            priority: true,
            asset: Some(9999),
            ..Sprite::default()
        });
        let frame = synthetic_renderer().render(&s);
        assert_eq!(pixel(&frame, 0, 0), [44, 55, 66]);
    }

    #[test]
    fn project_png_sprite_with_priority_false_stays_behind_opaque_background() {
        let mut renderer = synthetic_renderer();
        let mut tiles = vec![[0u8; 4]; 64];
        tiles[0] = [11, 22, 33, 255];
        renderer.project_sheets.insert(1000, ProjectSheet { tiles });
        let mut s = scene();
        s.background = TileGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 0 }],
            tilesets: Vec::new(),
        };
        s.palette_background[0][1] = Rgb { r: 9, g: 8, b: 7 };
        s.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 0,
            palette: 0,
            priority: false,
            asset: Some(1000),
            ..Sprite::default()
        });
        let frame = renderer.render(&s);
        assert_eq!(pixel(&frame, 0, 0), [9, 8, 7]);
    }
}
