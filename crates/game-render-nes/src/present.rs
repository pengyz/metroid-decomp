//! 阶段 1 保真呈现后端（WP1.4）：`game_render::Renderer` 的 NES 图形后端。
//!
//! 只读 `game-data` 烘焙的图形资产（Brinstar 六块 GFX → 2KB CHR 模式表），
//! 不依赖旧 `legacy-core`、不写旧核心 RAM、不引入 OAM/nametable 硬件结构。
//! 输入是中立 `Scene`（语义瓦片、调色板、精灵），输出 256×240 RGB 帧，用于
//! 契约检查点截图诊断（不要求与 FCEUX 逐像素相等——像素对比是诊断，不是门禁）。

use crate::content_assets as assets;
use game_render::{Frame, Overlay, Renderer, Rgb, Scene, ScreenKind, Sprite, ViewportGeometry, FRAMEBUFFER_HEIGHT};

/// 输出帧宽（NES NTSC 可见宽）。
pub const WIDTH: u32 = 256;
/// 输出帧高。
pub const HEIGHT: u32 = 240;

const CHR_SIZE: usize = 0x2000;
/// 背景图案表基址（`PPUCTRL` bit4=1；阶段 1 房间内容即此口径）。
const BG_PATTERN_BASE: usize = 0x1000;
const SPRITE_PATTERN_BASE: usize = 0x0000;

/// `Sprite.tile` 的高位标记：带此位的是**屏幕固定**（忽略世界滚动 offset）的 8×8 小精灵
/// （HUD/标题星/菜单游标）；世界精灵（角色/敌人/门）不带此位，随 offset 平移。
/// 两者都是 8×8 瓦（本作 `PPUCTRL` 恒 `OBJH_8`，无 8×16 精灵）。
pub const SMALL_SPRITE_FLAG: u16 = 0x0100;

/// 旧 `GetSpriteCntrlData`/`GetNewControlByte`：`ObjectCntrl` 的 MSB 覆盖形。
pub use crate::oam_impl::new_ctrl_byte;
/// 精灵帧流位件位移解码（翻转位按 16 像素镜像）；供语义呈现适配层复用。
pub use crate::oam_impl::place_disp as sprite_placement_delta;

/// Brinstar 区域初始 GFX 集合（含 HUD 字体与玩家图案）。
const BRINSTAR_GFX: &[u8] = &[
    crate::gfx_id::SAMUS,
    crate::gfx_id::BRIN_BG1,
    crate::gfx_id::CREBG1,
    crate::gfx_id::CREBG2,
    crate::gfx_id::BRINSTAR_SPRITES,
    crate::gfx_id::SOLID_0FC0,
    crate::gfx_id::SOLID_1FC0,
    crate::gfx_id::FONT_HUD,
];
/// Norfair 区域初始 GFX 集合。
const NORFAIR_GFX: &[u8] = &[
    crate::gfx_id::SAMUS,
    crate::gfx_id::CREBG1,
    crate::gfx_id::CREBG2,
    crate::gfx_id::NORF_BG1,
    crate::gfx_id::NORF_BG2,
    crate::gfx_id::NORFAIR_SPRITES,
    crate::gfx_id::SOLID_0FC0,
    crate::gfx_id::SOLID_1FC0,
    crate::gfx_id::FONT_HUD,
];
/// Kraid 区域初始 GFX 集合。
const KRAID_GFX: &[u8] = &[
    crate::gfx_id::SAMUS,
    crate::gfx_id::CREBG1,
    crate::gfx_id::CREBG2,
    crate::gfx_id::BOSS_BG,
    crate::gfx_id::KRAI_BG2,
    crate::gfx_id::KRAI_BG3,
    crate::gfx_id::KRAID_SPRITES,
    crate::gfx_id::SOLID_0FC0,
    crate::gfx_id::SOLID_1FC0,
    crate::gfx_id::FONT_HUD,
];
/// Tourian 区域初始 GFX 集合。
const TOURIAN_GFX: &[u8] = &[
    crate::gfx_id::SAMUS,
    crate::gfx_id::CREBG2,
    crate::gfx_id::BOSS_BG,
    crate::gfx_id::TOUR_BG,
    crate::gfx_id::ZEBETITE,
    crate::gfx_id::TOURIAN_FONT,
    crate::gfx_id::TOURIAN_SPRITES,
    crate::gfx_id::FONT_TOURIAN,
    crate::gfx_id::EXCLAMATION,
    crate::gfx_id::SOLID_0FC0,
    crate::gfx_id::SOLID_1FC0,
    crate::gfx_id::FONT_HUD,
];
/// Ridley 区域初始 GFX 集合。
const RIDLEY_GFX: &[u8] = &[
    crate::gfx_id::SAMUS,
    crate::gfx_id::CREBG1,
    crate::gfx_id::CREBG2,
    crate::gfx_id::BOSS_BG,
    crate::gfx_id::RIDL_BG,
    crate::gfx_id::RIDLEY_SPRITES,
    crate::gfx_id::SOLID_0FC0,
    crate::gfx_id::SOLID_1FC0,
    crate::gfx_id::FONT_HUD,
];

/// 区域号 → 区域调色板流所在存储块（语义化 `AREA_TO_ROM_BANK`）。
fn palette_bank(area: u8) -> Option<usize> {
    match area {
        0 => Some(1),
        1 => Some(2),
        2 => Some(4),
        3 => Some(3),
        4 => Some(5),
        _ => None,
    }
}

/// 区域号 → 该区域所需 GFX 描述符集合。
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

/// NES 呈现后端：持有只读装载的 CHR 模式表。
pub struct NesRenderer {
    chr: Vec<u8>,
    /// 当前已装载的 GFX 描述符集合（`select` 幂等判定用；测试合成渲染器为空）。
    gfx_ids: Vec<u8>,
}

impl NesRenderer {
    /// 装载形表（`gfx_info`/`gfx_block`，Brinstar 六块：BG1/CREBG1/CREBG2/
    /// BRINSTAR_SPRITES/SOLID_0FC0/SOLID_1FC0 + HUD 字体）。资产未就绪或表损坏返回 `None`。
    pub fn new() -> Option<Self> {
        if !assets::ensure_ready() {
            return None;
        }
        let (entries, _) = game_data::parse_gfx_info(assets::gfx_info(), 29)?;
        let mut chr = vec![0u8; CHR_SIZE];
        let ids = [
            crate::gfx_id::SAMUS,
            crate::gfx_id::BRIN_BG1,
            crate::gfx_id::CREBG1,
            crate::gfx_id::CREBG2,
            crate::gfx_id::BRINSTAR_SPRITES,
            crate::gfx_id::SOLID_0FC0,
            crate::gfx_id::SOLID_1FC0,
            crate::gfx_id::FONT_HUD,
        ];
        for &id in &ids {
            let entry = entries.get(usize::from(id))?;
            let block = assets::gfx_block(usize::from(id))?;
            let dest = usize::from(entry.dest);
            if dest >= CHR_SIZE {
                continue;
            }
            let n = usize::from(entry.size).min(block.len()).min(CHR_SIZE - dest);
            chr[dest..dest + n].copy_from_slice(&block[..n]);
        }
        Some(Self {
            chr,
            gfx_ids: ids.to_vec(),
        })
    }

    /// 按区域装载该区域的初始 GFX 集合（Brinstar/Norfair/Kraid/Tourian/Ridley）。
    ///
    /// 区域号越界、资产未就绪或表损坏返回 `None`。
    pub fn for_area(area: u8) -> Option<Self> {
        let ids = gfx_ids_for_area(area)?;
        Self::with_gfx_ids(ids)
    }

    /// 按显式 GFX 描述符 id 集合装载图案表。资产未就绪或表损坏返回 `None`。
    pub fn with_gfx_ids(ids: &[u8]) -> Option<Self> {
        if !assets::ensure_ready() {
            return None;
        }
        let (entries, _) = game_data::parse_gfx_info(assets::gfx_info(), 29)?;
        let mut chr = vec![0u8; CHR_SIZE];
        for &id in ids {
            let entry = entries.get(usize::from(id))?;
            let block = assets::gfx_block(usize::from(id))?;
            let dest = usize::from(entry.dest);
            if dest >= CHR_SIZE {
                continue;
            }
            let n = usize::from(entry.size).min(block.len()).min(CHR_SIZE - dest);
            chr[dest..dest + n].copy_from_slice(&block[..n]);
        }
        Some(Self {
            chr,
            gfx_ids: ids.to_vec(),
        })
    }

    /// 切换图案表集合（幂等：已装载同一集合时跳过）。
    fn select_gfx_ids(&mut self, ids: &[u8]) {
        if self.gfx_ids == ids {
            return;
        }
        if let Some(other) = Self::with_gfx_ids(ids) {
            self.chr = other.chr;
            self.gfx_ids = other.gfx_ids;
        }
    }

    /// 渲染场景并把 `small_sprites` 作为 8×8 精灵叠加（HUD 等小图案）。
    ///
    /// 背景与大精灵（8×16）保持与 [`Renderer::render`] 相同的语义，小精灵按传入顺序
    /// 画在最上层；`priority=false` 仍会被不透明背景遮挡。
    #[must_use]
    pub fn render_with_small_sprites(&self, scene: &Scene, small_sprites: &[Sprite]) -> Frame {
        self.render_layers(scene, small_sprites)
    }

    /// 渲染场景并按视口原点偏移裁切：背景与大精灵整体左/上平移
    /// `offset_x`/`offset_y` 像素；HUD 8×8 小精灵（`SMALL_SPRITE_FLAG`）固定在屏幕
    /// 坐标，不随世界滚动。
    #[must_use]
    pub fn render_scrolled(&self, scene: &Scene, offset_x: i32, offset_y: i32) -> Frame {
        self.render_layers_with_offset(scene, &[], offset_x, offset_y)
    }

    fn pattern_pixel(&self, base: usize, tile: u16, px: usize, py: usize) -> u8 {
        let off = base + usize::from(tile & 0xFF) * 16;
        let lo = self.chr.get(off + py).copied().unwrap_or(0);
        let hi = self.chr.get(off + 8 + py).copied().unwrap_or(0);
        let bit = 7 - px;
        ((lo >> bit) & 1) | (((hi >> bit) & 1) << 1)
    }
}

/// 区域调色板持久状态：旧 NMI 以 `$3F00-$3F1F` 的 32 字节硬件状态累积
/// `Palette00`-`Palette05` 等部分写入流。先从 `Palette00` 初始化，再按请求值
/// 把对应 `PaletteNN` 流叠加到同一份 32 字节上，避免部分写入流（如只写
/// `$3F12` 2 字节的 `Palette01`、写 `$3F00` 16B + `$3F14` 12B 的 `Palette05`）
/// 被当作完整调色板从 0 解码导致背景色崩溃。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomPalette {
    bank: usize,
    bytes: [u8; 32],
}

/// 把区域调色板流 `(bank, index)` 的 `$3F00-$3F1F` 写入记录叠加到 32 字节状态。
pub(crate) fn apply_palette_stream(bytes: &mut [u8; 32], bank: usize, index: usize) -> bool {
    let Some(data) = assets::palette_stream(bank, index) else {
        return false;
    };
    let Some((records, _)) = game_data::parse_vram_struct(data) else {
        return false;
    };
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
            game_data::VramRecord::Repeat { ppu_addr, reps, value } => {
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
    true
}

pub(crate) fn colors_from_palette_bytes(bytes: &[u8; 32]) -> ([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb) {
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
    (bg, sp, backdrop)
}

impl RoomPalette {
    /// 以区域 `Palette00` 初始化 32 字节持久调色板状态。
    #[must_use]
    pub fn for_area(area: u8) -> Option<Self> {
        let bank = palette_bank(area)?;
        let mut bytes = [0u8; 32];
        if !apply_palette_stream(&mut bytes, bank, 0) {
            return None;
        }
        Some(Self { bank, bytes })
    }

    /// 按区域当前调色板请求（0 表示初始 `Palette00`；非 0 按旧 1 基索引取
    /// 第 `request-1` 项）把流叠加到持久状态。区域变化时先重载该区 `Palette00`。
    pub fn apply_request(&mut self, area: u8, palette_request: u8) -> bool {
        let Some(bank) = palette_bank(area) else {
            return false;
        };
        if bank != self.bank {
            let Some(reloaded) = Self::for_area(area) else {
                return false;
            };
            *self = reloaded;
        }
        let index = if palette_request == 0 {
            0
        } else {
            usize::from(palette_request - 1)
        };
        apply_palette_stream(&mut self.bytes, self.bank, index)
    }

    /// 持久 32 字节的只读视图（`$3F00-$3F1F` 原始颜色索引）。
    #[must_use]
    pub fn bytes(&self) -> &[u8; 32] {
        &self.bytes
    }

    /// 解码为 4 组背景色、4 组精灵色与底色。
    #[must_use]
    pub fn colors(&self) -> ([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb) {
        colors_from_palette_bytes(&self.bytes)
    }
}

/// 区域当前房间调色板：`palette_request` 为区域调色板请求值（0 表示初始
/// `Palette00`；非 0 按旧 1 基索引取第 `request-1` 项，例如 `Palette05` 为 6）。
/// 先加载该区 `Palette00` 再把请求流叠加到同一 32 字节状态。
///
/// 区域号越界、请求越界或资产缺失返回 `None`。
pub fn room_palette_for_area(area: u8, palette_request: u8) -> Option<([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb)> {
    let mut palette = RoomPalette::for_area(area)?;
    if !palette.apply_request(area, palette_request) {
        return None;
    }
    Some(palette.colors())
}

/// 起始房间（Brinstar room 9）的区域调色板：读取 Brinstar 区域调色板流首项
/// （旧房间加载的 Palette00 对应项）。
pub fn brinstar_room_palette() -> Option<([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb)> {
    RoomPalette::for_area(0).map(|palette| palette.colors())
}

fn put_pixel(frame: &mut [u8], width: usize, x: usize, y: usize, color: [u8; 3]) {
    let i = (y * width + x) * 3;
    frame[i] = color[0];
    frame[i + 1] = color[1];
    frame[i + 2] = color[2];
}

/// 栅格化目标：同一套背景/精灵遍历分别写入 RGB 或调色板索引面。
trait SurfacePainter {
    fn backdrop(&mut self, x: usize, y: usize);
    fn background(&mut self, x: usize, y: usize, group: usize, color: u8);
    fn sprite(&mut self, x: usize, y: usize, group: usize, color: u8);
}

/// RGB 写入器：使用 `Scene` 已解码的调色板色值。
struct RgbPainter<'a> {
    rgb: &'a mut [u8],
    scene: &'a Scene,
    width: usize,
}

impl SurfacePainter for RgbPainter<'_> {
    fn backdrop(&mut self, x: usize, y: usize) {
        let c = self.scene.backdrop;
        put_pixel(self.rgb, self.width, x, y, [c.r, c.g, c.b]);
    }

    fn background(&mut self, x: usize, y: usize, group: usize, color: u8) {
        let c = self.scene.palette_background[group][usize::from(color)];
        put_pixel(self.rgb, self.width, x, y, [c.r, c.g, c.b]);
    }

    fn sprite(&mut self, x: usize, y: usize, group: usize, color: u8) {
        let c = self.scene.palette_sprite[group][usize::from(color)];
        put_pixel(self.rgb, self.width, x, y, [c.r, c.g, c.b]);
    }
}

/// 调色板索引写入器：按 `$3F00-$3F1F` 的 32 字节状态直接写 NES 颜色索引（0..=63）。
struct IndexPainter<'a> {
    out: &'a mut [u8],
    palette: &'a [u8; 32],
    width: usize,
}

impl SurfacePainter for IndexPainter<'_> {
    fn backdrop(&mut self, x: usize, y: usize) {
        self.out[y * self.width + x] = self.palette[0] & 0x3F;
    }

    fn background(&mut self, x: usize, y: usize, group: usize, color: u8) {
        self.out[y * self.width + x] = self.palette[group * 4 + usize::from(color)] & 0x3F;
    }

    fn sprite(&mut self, x: usize, y: usize, group: usize, color: u8) {
        self.out[y * self.width + x] = self.palette[16 + group * 4 + usize::from(color)] & 0x3F;
    }
}

impl Renderer for NesRenderer {
    fn select(&mut self, kind: ScreenKind, area: u8) {
        let ids: &[u8] = match kind {
            ScreenKind::Title | ScreenKind::Menu => &crate::title::TITLE_GFX_IDS,
            _ => match gfx_ids_for_area(area) {
                Some(ids) => ids,
                None => return,
            },
        };
        self.select_gfx_ids(ids);
    }

    fn render(&self, scene: &Scene) -> Frame {
        self.render_layers(scene, &[])
    }

    fn render_scrolled(&self, scene: &Scene, offset_x: i32, offset_y: i32) -> Frame {
        self.render_layers_with_offset(scene, &[], offset_x, offset_y)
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
        self.render_layers_with_geometry(
            scene,
            &[],
            offset_x,
            offset_y,
            u32::from(geometry.width),
            u32::from(FRAMEBUFFER_HEIGHT),
            i32::from(geometry.y_first().unwrap_or(0)),
        )
    }

    /// 调色板索引面（256×240，每像素 NES 颜色索引 0..=63）：与 `render_scrolled`
    /// 同源栅格化，只把颜色写入换成索引；用于与 FCEUX 索引面逐像素对拍。
    fn render_index(&self, scene: &Scene, offset_x: i32, offset_y: i32, palette_bytes: &[u8; 32]) -> Option<Vec<u8>> {
        Some(self.index_frame(scene, offset_x, offset_y, palette_bytes))
    }
}

impl NesRenderer {
    fn render_layers(&self, scene: &Scene, small_sprites: &[Sprite]) -> Frame {
        self.render_layers_with_offset(scene, small_sprites, 0, 0)
    }

    /// 渲染调色板索引面（256×240，u8 NES 颜色索引 0..=63）。`palette_bytes` 是当帧
    /// `$3F00-$3F1F` 的 32 字节状态（`RoomPalette::bytes()` 或标题/开场调色板流）。
    #[must_use]
    pub fn index_frame(&self, scene: &Scene, offset_x: i32, offset_y: i32, palette_bytes: &[u8; 32]) -> Vec<u8> {
        let mut out = vec![0u8; (WIDTH * HEIGHT) as usize];
        {
            let mut painter = IndexPainter {
                out: &mut out,
                palette: palette_bytes,
                width: WIDTH as usize,
            };
            self.rasterize(
                scene,
                &[],
                offset_x,
                offset_y,
                &mut painter,
                WIDTH as usize,
                HEIGHT as usize,
            );
        }
        out
    }

    fn render_layers_with_offset(
        &self,
        scene: &Scene,
        small_sprites: &[Sprite],
        offset_x: i32,
        offset_y: i32,
    ) -> Frame {
        self.render_layers_with_geometry(scene, small_sprites, offset_x, offset_y, WIDTH, HEIGHT, 0)
    }

    fn render_layers_with_geometry(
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
        {
            let mut painter = RgbPainter {
                rgb: &mut rgb,
                scene,
                width: width as usize,
            };
            self.rasterize(
                scene,
                small_sprites,
                offset_x,
                offset_y,
                &mut painter,
                width as usize,
                height as usize,
            );
        }
        paint_overlays(
            &mut rgb,
            width as usize,
            height as usize,
            overlay_y_base,
            &scene.overlays,
        );
        Frame { width, height, rgb }
    }

    /// 背景 + 精灵的统一栅格化（RGB 与索引面共用；只换 `SurfacePainter` 写入目标）。
    fn rasterize(
        &self,
        scene: &Scene,
        small_sprites: &[Sprite],
        offset_x: i32,
        offset_y: i32,
        painter: &mut dyn SurfacePainter,
        width: usize,
        height: usize,
    ) {
        // 1) 底色铺满（背景/精灵透明像素透出 backdrop）。
        for yi in 0..height {
            for xi in 0..width {
                painter.backdrop(xi, yi);
            }
        }
        // 2) 背景瓦片栅格（按网格尺寸；越界格不画、缺省格视作透明）。
        let mut bg_opaque = vec![false; width * height];
        for grid in std::iter::once(&scene.background).chain(scene.background_layers.iter()) {
            let cols = usize::from(grid.columns);
            let rows = usize::from(grid.rows);
            for ty in 0..rows {
                for tx in 0..cols {
                    let Some(cell) = grid.cells.get(ty * cols + tx) else {
                        continue;
                    };
                    let group = usize::from(cell.palette & 3);
                    for py in 0..8i32 {
                        for px in 0..8i32 {
                            let pix = self.pattern_pixel(BG_PATTERN_BASE, cell.tile, px as usize, py as usize);
                            if pix == 0 {
                                continue; // 背景色 0 = 透明面，透出 backdrop
                            }
                            let x = tx as i32 * 8 + px - offset_x;
                            let y = ty as i32 * 8 + py - offset_y;
                            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                                continue;
                            }
                            let xi = x as usize;
                            let yi = y as usize;
                            bg_opaque[yi * width + xi] = true;
                            painter.background(xi, yi, group, pix);
                        }
                    }
                }
            }
        }
        // 3) 精灵（8×8 单瓦片；水平/垂直翻转；priority=true 画在背景之上，
        //    priority=false 仅画在背景透明像素上）。
        //    先按 NES PPU 的「每扫描线最多 8 颗精灵」规则做 OAM 顺序筛选：
        //    OAM 顺序 = `scene.sprites` 顺序，再是 `small_sprites`；逐扫描线取前 8 颗
        //    （第 9 颗起被硬件丢弃——如 HUD 的 ".." 瓦在 Skree 与 HUD 同线时被丢弃）。
        let mut all: Vec<(&Sprite, i32)> = Vec::with_capacity(scene.sprites.len() + small_sprites.len());
        for sprite in &scene.sprites {
            let screen_y = if sprite.tile & SMALL_SPRITE_FLAG != 0 {
                sprite.y
            } else {
                sprite.y - offset_y
            };
            all.push((sprite, screen_y));
        }
        for sprite in small_sprites {
            all.push((sprite, sprite.y));
        }
        let mut allowed = vec![[false; 8]; all.len()];
        for y in 0..height as i32 {
            let mut count = 0usize;
            for (i, (_, screen_y)) in all.iter().enumerate() {
                if y >= *screen_y && y < *screen_y + 8 {
                    allowed[i][(y - *screen_y) as usize] = true;
                    count += 1;
                    if count == 8 {
                        break;
                    }
                }
            }
        }
        // NES OAM 优先级：编号更低的精灵在前，先占不透明像素的精灵胜出
        // （低编号精灵即使 `priority=false` 被背景挡住，后面的精灵也不透出来）。
        let mut sprite_claimed = vec![false; width * height];
        for (i, sprite) in scene.sprites.iter().enumerate() {
            if sprite.tile & SMALL_SPRITE_FLAG != 0 {
                let mut small = *sprite;
                small.tile &= !SMALL_SPRITE_FLAG;
                draw_sprite_small(
                    self,
                    painter,
                    &bg_opaque,
                    &mut sprite_claimed,
                    &small,
                    &allowed[i],
                    width,
                    height,
                );
            } else {
                draw_sprite(
                    self,
                    painter,
                    &bg_opaque,
                    &mut sprite_claimed,
                    sprite,
                    offset_x,
                    offset_y,
                    &allowed[i],
                    width,
                    height,
                );
            }
        }
        // 4) 可选 8×8 小精灵叠加（HUD：生命/导弹/逃生/能量罐等）。
        for (j, sprite) in small_sprites.iter().enumerate() {
            draw_sprite_small(
                self,
                painter,
                &bg_opaque,
                &mut sprite_claimed,
                sprite,
                &allowed[scene.sprites.len() + j],
                width,
                height,
            );
        }
    }
}

/// 将语义叠加层画到 RGB 帧缓冲上；坐标以可见视口左上角为原点，`y_base` 为
/// 帧缓冲顶部 overscan 行数（NES 224 高视口时为 8）。
fn paint_overlays(rgb: &mut [u8], width: usize, height: usize, y_base: i32, overlays: &[Overlay]) {
    for overlay in overlays {
        let Overlay::Rect(rect) = overlay;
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
}

/// 绘制一颗**世界坐标**精灵：NES 的精灵在 `PPUCTRL_OBJH_8`（0x90，本作恒 8×8）下
/// 每条 OAM 记录只占 1 颗 8×8 瓦（`$FF` 写 0x90：`PPUCTRL_OBJH_8`，从未置 `OBJH_16`）。
/// 精灵坐标随世界滚动 offset 平移；`priority=false` 仅画在背景透明像素上。
#[allow(clippy::too_many_arguments)]
fn draw_sprite(
    renderer: &NesRenderer,
    painter: &mut dyn SurfacePainter,
    bg_opaque: &[bool],
    claimed: &mut [bool],
    sprite: &Sprite,
    offset_x: i32,
    offset_y: i32,
    allowed: &[bool; 8],
    width: usize,
    height: usize,
) {
    let group = usize::from(sprite.palette & 3);
    for sy in 0..8i32 {
        if !allowed[sy as usize] {
            continue; // 该扫描线上精灵已在 8 颗之外（PPU 丢弃）。
        }
        for sx in 0..8i32 {
            let fx = if sprite.flip_horizontal { 7 - sx } else { sx };
            let fy = if sprite.flip_vertical { 7 - sy } else { sy };
            let pix = renderer.pattern_pixel(SPRITE_PATTERN_BASE, sprite.tile, fx as usize, fy as usize);
            if pix == 0 {
                continue;
            }
            let x = sprite.x - offset_x + sx;
            let y = sprite.y - offset_y + sy;
            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                continue;
            }
            let xi = x as usize;
            let yi = y as usize;
            let idx = yi * width + xi;
            if claimed[idx] {
                continue;
            }
            claimed[idx] = true;
            if !sprite.priority && bg_opaque[idx] {
                continue;
            }
            painter.sprite(xi, yi, group, pix);
        }
    }
}

fn draw_sprite_small(
    renderer: &NesRenderer,
    painter: &mut dyn SurfacePainter,
    bg_opaque: &[bool],
    claimed: &mut [bool],
    sprite: &Sprite,
    allowed: &[bool; 8],
    width: usize,
    height: usize,
) {
    let group = usize::from(sprite.palette & 3);
    for sy in 0..8i32 {
        if !allowed[sy as usize] {
            continue; // 该扫描线上精灵已在 8 颗之外（PPU 丢弃）。
        }
        for sx in 0..8i32 {
            let fx = if sprite.flip_horizontal { 7 - sx } else { sx };
            let fy = if sprite.flip_vertical { 7 - sy } else { sy };
            let pix = renderer.pattern_pixel(SPRITE_PATTERN_BASE, sprite.tile, fx as usize, fy as usize);
            if pix == 0 {
                continue;
            }
            let x = sprite.x + sx;
            let y = sprite.y + sy;
            if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
                continue;
            }
            let xi = x as usize;
            let yi = y as usize;
            let idx = yi * width + xi;
            if claimed[idx] {
                continue;
            }
            claimed[idx] = true;
            if !sprite.priority && bg_opaque[idx] {
                continue;
            }
            painter.sprite(xi, yi, group, pix);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_data::render::render_data::NES_PALETTE;
    use game_render::TileRef;
    use game_render::WIDESCREEN_VIEWPORT;
    use game_render::{Rgb, Scene, TileGrid, NES_VIEWPORT};

    fn palette_of(color: [u8; 3]) -> Rgb {
        Rgb {
            r: color[0],
            g: color[1],
            b: color[2],
        }
    }

    /// 合成 CHR：tile 0 背景像素 (0,0)=色 1、像素 (1,0)=色 2；tile 1 精灵像素 (7,0)=色 1；
    /// tile 2 精灵行 7 像素 0=色 1（用于翻转/滚动用例）。
    fn synthetic_renderer() -> NesRenderer {
        let mut chr = vec![0u8; CHR_SIZE];
        chr[BG_PATTERN_BASE] = 0x80; // tile 0 平面 0，px=0 → 色 1
        chr[BG_PATTERN_BASE + 8] = 0x40; // 平面 1，px=1 → 色 2
        chr[1 * 16] = 0x01; // tile 1 精灵，px=7 行 0 → 色 1
        chr[2 * 16 + 7] = 0x80; // tile 2 行 7 px=0 → 色 1
        NesRenderer {
            chr,
            gfx_ids: Vec::new(),
        }
    }

    fn empty_scene() -> Scene {
        let bg = palette_of(NES_PALETTE[0x0F]);
        let sp = palette_of(NES_PALETTE[0x0F]);
        Scene {
            background_layers: Vec::new(),
            overlays: Vec::new(),
            background: TileGrid {
                columns: 32,
                rows: 30,
                cells: vec![TileRef { tile: 0xFF, palette: 0 }; 32 * 30],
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
    fn render_scrolled_viewport_wide_geometry_uses_384px_buffer_and_draws_beyond_nes_width() {
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        scene.background.columns = 48;
        scene.background.cells = vec![TileRef { tile: 0xFF, palette: 0 }; 48 * 30];
        // 第 32 列（x=256..263）放 tile 0：NES 256px 可见宽度里看不到，宽屏帧缓冲里可见。
        scene.background.cells[32] = TileRef { tile: 0, palette: 0 };
        let bg1 = palette_of(NES_PALETTE[0x16]);
        scene.palette_background[0][1] = bg1;

        let frame = renderer.render_scrolled_viewport(&scene, 0, 0, WIDESCREEN_VIEWPORT);
        assert_eq!((frame.width, frame.height), (384, 240));
        assert_eq!(frame.rgb.len(), 384 * 240 * 3);
        let idx = (0 * 384 + 256) * 3;
        assert_eq!(&frame.rgb[idx..idx + 3], &[bg1.r, bg1.g, bg1.b]);
        // NES 宽度内（x=0..255）除 backdrop 外没有第 32 列。
        let nes = renderer.render_scrolled(&scene, 0, 0);
        assert_eq!((nes.width, nes.height), (256, 240));
        let nes_idx = (0 * 256 + 0) * 3;
        assert_eq!(
            &nes.rgb[nes_idx..nes_idx + 3],
            &[scene.backdrop.r, scene.backdrop.g, scene.backdrop.b]
        );
        // 索引面保持 NES 256×240 尺寸不变。
        let index = renderer.index_frame(&scene, 0, 0, &[0x0F; 32]);
        assert_eq!(index.len(), 256 * 240);
    }

    #[test]
    fn render_scrolled_viewport_paints_overlay_rect_in_viewport_coordinates() {
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        scene.overlays.push(game_render::Overlay::Rect(game_render::ColorRect {
            x: 10,
            y: 6,
            width: 4,
            height: 4,
            color: Rgb { r: 255, g: 0, b: 0 },
        }));
        let frame = renderer.render_scrolled_viewport(&scene, 0, 0, NES_VIEWPORT);
        assert_eq!(frame.width, 256);
        assert_eq!(frame.height, 240);
        assert_eq!(pixel(&frame, 10, 6 + 8), [255, 0, 0]);
        assert_ne!(pixel(&frame, 10, 6), [255, 0, 0]);
    }

    #[test]
    fn render_scrolled_paints_background_layers_after_background() {
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        let mut layer = TileGrid {
            columns: 32,
            rows: 30,
            cells: vec![TileRef { tile: 0xFF, palette: 0 }; 32 * 30],
        };
        layer.cells[0] = TileRef { tile: 0, palette: 0 };
        scene.background_layers.push(layer);
        let bg1 = palette_of(NES_PALETTE[0x16]);
        scene.palette_background[0][1] = bg1;
        let frame = renderer.render_scrolled(&scene, 0, 0);
        assert_eq!(pixel(&frame, 0, 0), [bg1.r, bg1.g, bg1.b]);
    }

    #[test]
    fn render_scrolled_without_overlays_matches_previous_pixels() {
        let renderer = synthetic_renderer();
        let scene = empty_scene();
        let frame = renderer.render_scrolled(&scene, 0, 0);
        let bd = scene.backdrop;
        assert_eq!(pixel(&frame, 0, 0), [bd.r, bd.g, bd.b]);
    }

    #[test]
    fn index_frame_writes_nes_palette_indices_matching_rgb_render() {
        // $3F00-$3F1F 状态：bg 组 0 用 0x00/0x16/0x2A，精灵组 2 颜色 1 用 0x30。
        let mut pb = [0u8; 32];
        pb[0] = 0x0F;
        pb[1] = 0x16;
        pb[2] = 0x2A;
        pb[3] = 0x0F;
        pb[16 + 8 + 1] = 0x30;
        let r = synthetic_renderer();
        let mut scene = empty_scene();
        scene.backdrop = palette_of(NES_PALETTE[0x0F]);
        for (group, g) in scene.palette_background.iter_mut().enumerate() {
            for (color, slot) in g.iter_mut().enumerate() {
                *slot = palette_of(NES_PALETTE[usize::from(pb[group * 4 + color]) & 0x3F]);
            }
        }
        for (group, g) in scene.palette_sprite.iter_mut().enumerate() {
            for (color, slot) in g.iter_mut().enumerate() {
                *slot = palette_of(NES_PALETTE[usize::from(pb[16 + group * 4 + color]) & 0x3F]);
            }
        }
        scene.background.cells[0] = TileRef { tile: 0, palette: 0 };
        scene.sprites = vec![
            Sprite {
                x: 4,
                y: 6,
                tile: 1,
                palette: 2,
                ..Sprite::default()
            },
            // 8×8 小精灵：tile 高位置 SMALL_SPRITE_FLAG，固定屏幕坐标、不受 offset 影响。
            Sprite {
                x: 20,
                y: 6,
                tile: 0x0101,
                palette: 2,
                priority: false,
                ..Sprite::default()
            },
        ];
        let rgb = r.render_scrolled(&scene, 0, 0);
        let idx = r.index_frame(&scene, 0, 0, &pb);
        assert_eq!(idx.len(), 256 * 240);
        for (i, &ix) in idx.iter().enumerate() {
            let got = &rgb.rgb[i * 3..i * 3 + 3];
            assert_eq!(got, &NES_PALETTE[usize::from(ix) & 0x3F][..], "像素 {i} 索引 {ix:#04x}");
        }
        // 背景像素 (0,0)=色 1 → 索引 0x16；精灵像素落点着色；透明处透出 backdrop 0x0F。
        assert_eq!(idx[0], 0x16);
        assert_eq!(idx[1], 0x2A);
        assert_eq!(idx[2], 0x0F);
        assert_eq!(idx[6 * 256 + 11], 0x30);
        assert_eq!(idx[6 * 256 + 20 + 7], 0x30);
    }

    #[test]
    fn renders_256x240_with_backdrop_and_one_tile() {
        let r = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_background[0][0] = Rgb { r: 0, g: 0, b: 0 };
        scene.palette_background[0][1] = palette_of(NES_PALETTE[0x16]);
        scene.palette_background[0][2] = palette_of(NES_PALETTE[0x2A]);
        scene.background.cells[0] = TileRef { tile: 0, palette: 0 };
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
        // 垂直翻转：8×8 瓦像素 (7,0) → (7,7) → 屏幕 (17,27)
        scene.sprites[0].flip_horizontal = false;
        scene.sprites[0].flip_vertical = true;
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 17, 27), NES_PALETTE[0x20]);
        assert_eq!(pixel(&f, 17, 20), NES_PALETTE[0x0F]);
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
        scene.background.cells[0] = TileRef { tile: 0, palette: 0 };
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
    fn lower_oam_sprite_behind_background_still_blocks_later_sprite() {
        let r = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_background[0][1] = palette_of(NES_PALETTE[0x16]);
        scene.palette_sprite[0][1] = palette_of(NES_PALETTE[0x20]);
        scene.palette_sprite[1][1] = palette_of(NES_PALETTE[0x21]);
        scene.background.cells[0] = TileRef { tile: 0, palette: 0 };
        // tile 1 像素在 (7,0)；sprite.x=-7 → 屏幕像素 (0,0)，与背景不透明像素重合。
        let lower = Sprite {
            x: -7,
            y: 0,
            tile: 1,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: false,
        };
        let upper = Sprite {
            palette: 1,
            priority: true,
            ..lower
        };
        scene.sprites = vec![lower, upper];
        // NES PPU：低 OAM 编号精灵先占像素；被背景挡住也不让后面的精灵透出。
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 0, 0), NES_PALETTE[0x16]);
        // 对照：只有高编号前景精灵时，它覆盖背景。
        scene.sprites.remove(0);
        let f = r.render(&scene);
        assert_eq!(pixel(&f, 0, 0), NES_PALETTE[0x21]);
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
                cells: vec![TileRef { tile: 0, palette: 0 }; 32 * 30],
            },
            background_layers: Vec::new(),
            overlays: Vec::new(),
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
    #[test]
    fn area_gfx_and_palette_are_area_specific() {
        if !assets::ensure_ready() {
            return;
        }
        let brinstar = NesRenderer::for_area(0).expect("Brinstar GFX");
        let norfair = NesRenderer::for_area(1).expect("Norfair GFX");
        assert_ne!(brinstar.chr, norfair.chr, "不同区域的动态 GFX 集合应形成不同图案表");
        assert!(NesRenderer::for_area(5).is_none());
        let p0 = room_palette_for_area(0, 0).expect("Brinstar Palette00");
        assert_eq!(p0, brinstar_room_palette().expect("Brinstar palette"));
        let p1 = room_palette_for_area(1, 0).expect("Norfair Palette00");
        assert_ne!(p0, p1, "不同区域初始调色板应由区域调色板流解码");
        assert!(room_palette_for_area(9, 0).is_none());
    }

    #[test]
    fn partial_palette_requests_overlay_palette00_without_zeroing_background() {
        if !assets::ensure_ready() {
            return;
        }
        let base = RoomPalette::for_area(0).expect("Brinstar Palette00");
        // Palette01 只写 $3F12 两字节（精灵组 2 的颜色）：背景 16 字节与其余
        // 精灵调色板必须保持 Palette00 状态。
        let mut overlay = base.clone();
        assert!(overlay.apply_request(0, 2));
        assert_eq!(&overlay.bytes()[..18], &base.bytes()[..18]);
        assert_eq!(&overlay.bytes()[20..], &base.bytes()[20..]);
        let colors = room_palette_for_area(0, 2).expect("Palette01 overlay");
        assert_eq!(colors.0, base.colors().0);
        assert_eq!(colors.2, base.colors().2);
        // Palette05 写 $3F00 16B + $3F14 12B：精灵组 0（$3F10-$3F13）保留 Palette00。
        let mut overlay5 = base.clone();
        assert!(overlay5.apply_request(0, 6));
        assert_eq!(&overlay5.bytes()[16..20], &base.bytes()[16..20]);
    }

    #[test]
    fn small_sprite_flag_marks_screen_fixed_sprites() {
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_sprite[0][1] = palette_of(NES_PALETTE[0x20]);
        // 普通世界精灵：tile 2 像素 (0,7) 在 (0,4+7-4)=(0,7)（随 offset_y=4 上移）。
        scene.sprites.push(Sprite {
            x: 0,
            y: 4,
            tile: 2,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
        });
        // 带 SMALL 标记：tile 1 像素 (7,0) 固定在屏幕 (7,0)，不随 offset 移动。
        scene.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1 | SMALL_SPRITE_FLAG,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
        });
        let frame = renderer.render_scrolled(&scene, 0, 4);
        assert_eq!(pixel(&frame, 0, 7), NES_PALETTE[0x20]);
        assert_eq!(pixel(&frame, 7, 0), NES_PALETTE[0x20]);
    }

    #[test]
    fn ninth_sprite_on_same_scanline_is_dropped_like_nes_ppu() {
        // NES PPU 每扫描线最多显示 8 颗精灵（OAM 顺序前 8 颗）；第 9 颗起整颗丢弃。
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_sprite[0][1] = palette_of(NES_PALETTE[0x20]);
        for i in 0..9i32 {
            scene.sprites.push(Sprite {
                x: i * 8,
                y: 0,
                tile: 1, // 像素 (7,0)=色 1
                palette: 0,
                flip_horizontal: false,
                flip_vertical: false,
                priority: true,
            });
        }
        let frame = renderer.render(&scene);
        // 前 8 颗（x=0..56）的 (7,0) 像素可见；第 9 颗（x=64）的 (7,0) 被丢弃。
        for i in 0..8i32 {
            assert_eq!(
                pixel(&frame, (i * 8 + 7) as usize, 0),
                NES_PALETTE[0x20],
                "sprite {i} should draw"
            );
        }
        assert_eq!(
            pixel(&frame, 71, 0),
            NES_PALETTE[0x0F],
            "9th sprite on the scanline must be dropped"
        );
    }

    #[test]
    fn render_wide_room_scrolls_beyond_nes_256_page_width() {
        // P0-2 fixture：48×30 tile（384px 宽）网格；渲染器按 grid 尺寸绘制并裁剪，
        // offset 可显示 256px 页之后的列（不再假定固定 32 列/页）。
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_background[0][1] = palette_of(NES_PALETTE[0x16]);
        let mut cells = vec![TileRef { tile: 0xFF, palette: 0 }; 48 * 30];
        cells[47] = TileRef { tile: 0, palette: 0 }; // 第 48 列（世界 x=376..384）
        scene.background = TileGrid {
            columns: 48,
            rows: 30,
            cells,
        };
        // offset 0：第 48 列在屏幕外（x=376 ≥ 256）不绘制。
        let left = renderer.render_scrolled(&scene, 0, 0);
        assert_ne!(pixel(&left, 0, 0), NES_PALETTE[0x16]);
        // offset 128：第 48 列落到 x=248..256，左缘像素可见。
        let right = renderer.render_scrolled(&scene, 128, 0);
        assert_eq!(pixel(&right, 248, 0), NES_PALETTE[0x16]);
        // 越界 offset 不 panic，且裁剪到 256 帧缓冲。
        let _ = renderer.render_scrolled(&scene, 300, 0);
    }

    #[test]
    fn render_scrolled_moves_background_and_world_sprites_but_not_hud() {
        let renderer = synthetic_renderer();
        let mut scene = empty_scene();
        scene.palette_background[0][1] = palette_of(NES_PALETTE[0x16]);
        scene.palette_sprite[0][1] = palette_of(NES_PALETTE[0x20]);
        let mut cells = vec![TileRef { tile: 0xFF, palette: 0 }; 33 * 30];
        cells[1] = TileRef { tile: 0, palette: 0 }; // 第二列（屏幕 x=8）
        scene.background = TileGrid {
            columns: 33,
            rows: 30,
            cells,
        };
        scene.sprites.push(Sprite {
            x: 8,
            y: 0,
            tile: 1,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
        });
        scene.sprites.push(Sprite {
            x: 0,
            y: 0,
            tile: 1 | SMALL_SPRITE_FLAG,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
        });
        let frame = renderer.render_scrolled(&scene, 2, 0);
        // 第二列像素(0,0)=色1 左移2px → x=6；世界精灵像素(7,0)左移2px → x=13。
        assert_eq!(pixel(&frame, 6, 0), NES_PALETTE[0x16]);
        assert_eq!(pixel(&frame, 13, 0), NES_PALETTE[0x20]);
        // HUD 8×8 小精灵不随世界滚动，仍在 x=7。
        assert_eq!(pixel(&frame, 7, 0), NES_PALETTE[0x20]);
    }
}
