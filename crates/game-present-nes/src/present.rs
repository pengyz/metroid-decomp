//! 阶段 1 保真呈现后端（WP1.4）：`game_present::Renderer` 的 NES 图形后端。
//!
//! 只读 `game-data` 烘焙的图形资产（Brinstar 六块 GFX → 2KB CHR 模式表），
//! 不依赖旧 `game-core`、不写旧核心 RAM、不引入 OAM/nametable 硬件结构。
//! 输入是中立 `Scene`（语义瓦片、调色板、精灵），输出 256×240 RGB 帧，用于
//! 契约检查点截图诊断（不要求与 FCEUX 逐像素相等——像素对比是诊断，不是门禁）。

use game_data::assets;
use game_present::{Frame, Renderer, Rgb, Scene, Sprite};

/// 输出帧宽（NES NTSC 可见宽）。
pub const WIDTH: u32 = 256;
/// 输出帧高。
pub const HEIGHT: u32 = 240;

const CHR_SIZE: usize = 0x2000;
/// 背景图案表基址（`PPUCTRL` bit4=1；阶段 1 房间内容即此口径）。
const BG_PATTERN_BASE: usize = 0x1000;
const SPRITE_PATTERN_BASE: usize = 0x0000;

/// NES 呈现后端：持有只读装载的 CHR 模式表。
pub struct NesRenderer {
    chr: Vec<u8>,
}

impl NesRenderer {
    /// 装载形表（`gfx_info`/`gfx_block`，Brinstar 六块：BG1/CREBG1/CREBG2/
    /// BRINSTAR_SPRITES/SOLID_0FC0/SOLID_1FC0）。资产未就绪或表损坏返回 `None`。
    pub fn new() -> Option<Self> {
        if !assets::ensure_ready() {
            return None;
        }
        let (entries, _) = game_data::parse_gfx_info(assets::gfx_info(), 29)?;
        let mut chr = vec![0u8; CHR_SIZE];
        for id in [
            crate::gfx_id::SAMUS,
            crate::gfx_id::BRIN_BG1,
            crate::gfx_id::CREBG1,
            crate::gfx_id::CREBG2,
            crate::gfx_id::BRINSTAR_SPRITES,
            crate::gfx_id::SOLID_0FC0,
            crate::gfx_id::SOLID_1FC0,
        ] {
            let entry = entries.get(usize::from(id))?;
            let block = assets::gfx_block(usize::from(id))?;
            let dest = usize::from(entry.dest);
            if dest >= CHR_SIZE {
                continue;
            }
            let n = usize::from(entry.size)
                .min(block.len())
                .min(CHR_SIZE - dest);
            chr[dest..dest + n].copy_from_slice(&block[..n]);
        }
        Some(Self { chr })
    }

    fn pattern_pixel(&self, base: usize, tile: u16, px: usize, py: usize) -> u8 {
        let off = base + usize::from(tile & 0xFF) * 16;
        let lo = self.chr.get(off + py).copied().unwrap_or(0);
        let hi = self.chr.get(off + 8 + py).copied().unwrap_or(0);
        let bit = 7 - px;
        ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1)
    }
}

/// 起始房间（Brinstar room 9）的区域调色板：读取 Brinstar 区域调色板流首项
/// （旧房间加载的 Palette00 对应项），解码 `$3F00-$3F1F` 的 32 字节为
/// 4 组背景色 + 4 组精灵色（每组 4 色，取 `NES_PALETTE` 低 6 位索引）与底色。
pub fn brinstar_room_palette() -> Option<([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb)> {
    let data = assets::palette_stream(1, 0)?;
    let (records, _) = game_data::parse_vram_struct(data)?;
    let mut bytes = [0u8; 32];
    for rec in records {
        match rec {
            game_data::VramRecord::Data { ppu_addr, data } => {
                if !(0x3F00..=0x3F1F).contains(&ppu_addr) {
                    continue;
                }
                let mut pos = usize::from(ppu_addr - 0x3F00);
                for b in data {
                    if pos < bytes.len() {
                        bytes[pos] = b;
                    }
                    pos += 1;
                }
            }
            game_data::VramRecord::Repeat {
                ppu_addr,
                reps,
                value,
            } => {
                if !(0x3F00..=0x3F1F).contains(&ppu_addr) {
                    continue;
                }
                let mut pos = usize::from(ppu_addr - 0x3F00);
                for _ in 0..reps {
                    if pos < bytes.len() {
                        bytes[pos] = value;
                    }
                    pos += 1;
                }
            }
        }
    }
    let color = |raw: u8| {
        let c = game_data::render::render_data::NES_PALETTE[usize::from(raw & 0x3F)];
        Rgb {
            r: c[0],
            g: c[1],
            b: c[2],
        }
    };
    let mut bg = [[Rgb::default(); 4]; 4];
    let mut sp = [[Rgb::default(); 4]; 4];
    for g in 0..4 {
        for i in 0..4 {
            bg[g][i] = color(bytes[g * 4 + i]);
            sp[g][i] = color(bytes[16 + g * 4 + i]);
        }
    }
    let backdrop = bg[0][0];
    Some((bg, sp, backdrop))
}

fn put_pixel(frame: &mut [u8], x: usize, y: usize, color: [u8; 3]) {
    let i = (y * WIDTH as usize + x) * 3;
    frame[i] = color[0];
    frame[i + 1] = color[1];
    frame[i + 2] = color[2];
}

impl Renderer for NesRenderer {
    fn render(&self, scene: &Scene) -> Frame {
        let mut rgb = vec![0u8; (WIDTH * HEIGHT * 3) as usize];
        // 1) 底色铺满（背景/精灵透明像素透出 backdrop）。
        for chunk in rgb.chunks_exact_mut(3) {
            chunk[0] = scene.backdrop.r;
            chunk[1] = scene.backdrop.g;
            chunk[2] = scene.backdrop.b;
        }
        // 2) 背景瓦片栅格（32×30 语义格；越界格不画、缺省格视作透明）。
        let mut bg_opaque = vec![false; (WIDTH * HEIGHT) as usize];
        let grid = &scene.background;
        let cols = usize::from(grid.columns);
        let rows = usize::from(grid.rows);
        for ty in 0..HEIGHT as usize / 8 {
            for tx in 0..WIDTH as usize / 8 {
                if tx >= cols || ty >= rows {
                    continue;
                }
                let Some(cell) = grid.cells.get(ty * cols + tx) else {
                    continue;
                };
                let group = usize::from(cell.palette & 3);
                for py in 0..8 {
                    for px in 0..8 {
                        let pix = self.pattern_pixel(BG_PATTERN_BASE, cell.tile, px, py);
                        if pix == 0 {
                            continue; // 背景色 0 = 透明面，透出 backdrop
                        }
                        let x = tx * 8 + px;
                        let y = ty * 8 + py;
                        bg_opaque[y * WIDTH as usize + x] = true;
                        let c = scene.palette_background[group][usize::from(pix)];
                        put_pixel(&mut rgb, x, y, [c.r, c.g, c.b]);
                    }
                }
            }
        }
        // 3) 精灵（8×16 双瓦片；水平/垂直翻转；priority=true 画在背景之上，
        //    priority=false 仅画在背景透明像素上）。
        for sprite in &scene.sprites {
            draw_sprite(self, &mut rgb, &bg_opaque, scene, sprite);
        }
        Frame {
            width: WIDTH,
            height: HEIGHT,
            rgb,
        }
    }
}

fn draw_sprite(
    renderer: &NesRenderer,
    rgb: &mut [u8],
    bg_opaque: &[bool],
    scene: &Scene,
    sprite: &Sprite,
) {
    let group = usize::from(sprite.palette & 3);
    for sy in 0..16i32 {
        for sx in 0..8i32 {
            let fx = if sprite.flip_horizontal { 7 - sx } else { sx };
            let fy = if sprite.flip_vertical { 15 - sy } else { sy };
            let tile = sprite.tile.wrapping_add((fy / 8) as u16);
            let row = (fy % 8) as usize;
            let pix = renderer.pattern_pixel(SPRITE_PATTERN_BASE, tile, fx as usize, row);
            if pix == 0 {
                continue;
            }
            let x = sprite.x + sx;
            let y = sprite.y + sy;
            if x < 0 || y < 0 || x >= WIDTH as i32 || y >= HEIGHT as i32 {
                continue;
            }
            let xi = x as usize;
            let yi = y as usize;
            if !sprite.priority && bg_opaque[yi * WIDTH as usize + xi] {
                continue;
            }
            let c = scene.palette_sprite[group][usize::from(pix)];
            put_pixel(rgb, xi, yi, [c.r, c.g, c.b]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::render::render_data::NES_PALETTE;
    use game_present::TileRef;
    use game_present::{Rgb, Scene, TileGrid};

    fn palette_of(color: [u8; 3]) -> Rgb {
        Rgb {
            r: color[0],
            g: color[1],
            b: color[2],
        }
    }

    /// 合成 CHR：tile 0 背景像素 (0,0)=色 1、像素 (1,0)=色 2；tile 1 精灵像素 (7,0)=色 1；
    /// tile 2（8×16 精灵下半/垂直翻转后落在上半）行 7 像素 0=色 1。
    fn synthetic_renderer() -> NesRenderer {
        let mut chr = vec![0u8; CHR_SIZE];
        chr[BG_PATTERN_BASE] = 0x80; // tile 0 平面 0，px=0 → 色 1
        chr[BG_PATTERN_BASE + 8] = 0x40; // 平面 1，px=1 → 色 2
        chr[1 * 16] = 0x01; // tile 1 精灵，px=7 行 0 → 色 1
        chr[2 * 16 + 7] = 0x80; // tile 2 行 7 px=0 → 色 1
        NesRenderer { chr }
    }

    fn empty_scene() -> Scene {
        let bg = palette_of(NES_PALETTE[0x0F]);
        let sp = palette_of(NES_PALETTE[0x0F]);
        Scene {
            background: TileGrid {
                columns: 32,
                rows: 30,
                cells: vec![
                    TileRef {
                        tile: 0xFF,
                        palette: 0,
                    };
                    32 * 30
                ],
            },
            sprites: Vec::new(),
            palette_background: [[bg; 4]; 4],
            palette_sprite: [[sp; 4]; 4],
            backdrop: bg,
        }
    }

    fn pixel(frame: &Frame, x: usize, y: usize) -> [u8; 3] {
        let i = (y * WIDTH as usize + x) * 3;
        [frame.rgb[i], frame.rgb[i + 1], frame.rgb[i + 2]]
    }

    #[test]
    fn renders_256x240_with_backdrop_and_one_tile() {
        let r = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_background[0][0] = Rgb { r: 0, g: 0, b: 0 };
        scene.palette_background[0][1] = palette_of(NES_PALETTE[0x16]);
        scene.palette_background[0][2] = palette_of(NES_PALETTE[0x2A]);
        scene.background.cells[0] = TileRef {
            tile: 0,
            palette: 0,
        };
        let f = r.render(&scene);
        assert_eq!((f.width, f.height), (WIDTH, HEIGHT));
        assert_eq!(f.rgb.len(), 256 * 240 * 3);
        // tile 0 像素 (0,0)=色1 → palette_background[0][1] = NES_PALETTE[0x16]
        assert_eq!(pixel(&f, 0, 0), NES_PALETTE[0x16]);
        // tile 0 像素 (1,0)=色2 → palette_background[0][2] = NES_PALETTE[0x2A]
        assert_eq!(pixel(&f, 1, 0), NES_PALETTE[0x2A]);
        // tile 0 像素 (2,0)=色0 → backdrop
        assert_eq!(pixel(&f, 2, 0), NES_PALETTE[0x0F]);
        // 相邻未放瓦片的格子保持 backdrop
        assert_eq!(pixel(&f, 8, 0), NES_PALETTE[0x0F]);
        // 确定性：同输入两次相同
        assert_eq!(r.render(&scene).rgb, f.rgb);
    }

    #[test]
    fn sprite_draws_at_position_and_respects_flip() {
        let r = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_sprite[0][1] = palette_of(NES_PALETTE[0x20]);
        let sprite = Sprite {
            x: 10,
            y: 20,
            tile: 1,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
        };
        scene.sprites.push(sprite);
        // tile 1 的像素在 (7,0)：无翻转画在屏幕 (17,20)
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 17, 20), NES_PALETTE[0x20]);
        // 水平翻转：像素移到 (10,20)
        scene.sprites[0].flip_horizontal = true;
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 10, 20), NES_PALETTE[0x20]);
        // 垂直翻转：上半屏取 tile 2 行 7 的像素 (0) → 屏幕 (10,20)
        scene.sprites[0].flip_horizontal = false;
        scene.sprites[0].flip_vertical = true;
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 10, 20), NES_PALETTE[0x20]);
        // 越界精灵不 panic
        scene.sprites[0].x = -100;
        scene.sprites[0].y = -100;
        let _ = r.render(&scene);
    }

    #[test]
    fn sprite_priority_controls_occlusion_by_background() {
        let r = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_background[0][1] = palette_of(NES_PALETTE[0x16]);
        scene.palette_sprite[0][1] = palette_of(NES_PALETTE[0x20]);
        scene.background.cells[0] = TileRef {
            tile: 0,
            palette: 0,
        };
        // 精灵 tile 1 像素放在 (8,0) 对应背景格 (1,0) 是透明 backdrop 处。
        // 为测试遮挡，让精灵与背景不透明像素 (0,0) 重合：tile 1 像素 at (7,0)，
        // 设 sprite.x=-7 → 像素落在屏幕 x=0,y=0。
        let sprite = Sprite {
            x: -7,
            y: 0,
            tile: 1,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: false,
        };
        scene.sprites.push(sprite);
        // priority=false：背景不透明处精灵被遮挡
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 0, 0), NES_PALETTE[0x16]);
        // priority=true：精灵画在背景之上
        scene.sprites[0].priority = true;
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 0, 0), NES_PALETTE[0x20]);
    }

    #[test]
    fn asset_backed_renderer_is_deterministic_when_assets_ready() {
        let Some(r) = NesRenderer::new() else {
            panic!("资产包未就绪");
        };
        let scene = Scene {
            background: TileGrid {
                columns: 32,
                rows: 30,
                cells: vec![
                    TileRef {
                        tile: 0,
                        palette: 0,
                    };
                    32 * 30
                ],
            },
            sprites: vec![Sprite {
                x: 128,
                y: 176,
                tile: 0,
                palette: 0,
                flip_horizontal: false,
                flip_vertical: false,
                priority: true,
            }],
            palette_background: [[Rgb { r: 1, g: 2, b: 3 }; 4]; 4],
            palette_sprite: [[Rgb { r: 4, g: 5, b: 6 }; 4]; 4],
            backdrop: Rgb { r: 0, g: 0, b: 0 },
        };
        let a = r.render(&scene);
        let b = r.render(&scene);
        assert_eq!(a, b);
        assert_eq!(a.rgb.len(), 256 * 240 * 3);
    }
}
