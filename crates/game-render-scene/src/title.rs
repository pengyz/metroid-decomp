//! 标题屏 / START-CONTINUE 菜单 / 开场（SamusIntro）的素材解码与场景装配。
//!
//! 语义锚（A 级）：
//! - 标题背景：`vram_intro`（`00:82F4`，`DrawIntroBackground` 的 `PreparePPUProcess`）
//! - 标题调色板：`palette_stream(0, idx)`（`Palette00` / 淡入流 5..11 / 菜单 `Palette0C`）
//! - 标题星：`intro_stars_data`（`00:98C0`，40 项 `[y, tile, attr, x]`）+ 8 组
//!   `intro_star_palettes`（`00:8B0F`，每项 10B，`StarPaletteSwitch` 写 `$3F19..1F`）
//! - 菜单：`vram_start_continue`（`00:9984`，`START`@`$218C` / `CONTINUE`@`$21EC`）
//!   + 游标 OAM0（`ChooseStartContinue`，`title_start_cont`=`$60,$78`，tile `$6E`，
//!   attr `$03`）
//! - 开场：起始房间背景 + `SamusIntro` 正面帧（`ObjFrame_SamusFront`）+
//!   `Palette13..16`（Brinstar 调色板流 19..22，写 `$3F11..13`）
//!
//! 全部素材在构造时预解码一次；逐帧只做轻量选择。

use crate::content_assets::{intro_star_palettes, intro_stars_data, vram_intro, vram_start_continue};
use game_render::{MenuSelection, PageGrid, Rgb, Scene, Sprite, TileGrid, TileRef};

use crate::palette::{apply_palette_stream, colors_from_palette_bytes};
use crate::scene::samus_frame_sprites;
use crate::SMALL_SPRITE_FLAG;

/// 网格尺寸（32×30 瓦 = 256×240 像素）。
pub const GRID_COLUMNS: u16 = 32;
pub const GRID_ROWS: u16 = 30;
/// 名表区长度（960 瓦 + 64 字节属性）。
const NAMETABLE_LEN: usize = 1024;
/// 空瓦（`ClearNameTables` 填 0xFF；标题/菜单未用格均为 0xFF）。
const BLANK_TILE: u8 = 0xFF;
/// 菜单游标：x、两种 y（OAM 坐标）+1、tile、调色板 3、in-front。
const CURSOR_X: i32 = 0x50;
const CURSOR_Y_START: i32 = 0x60;
const CURSOR_Y_CONTINUE: i32 = 0x78;
const CURSOR_TILE: u16 = 0x6E;
const CURSOR_PALETTE: u8 = 3;
/// 黑屏调色板（全部 0x0F）与空背景。
const BLACK_PALETTE: [u8; 32] = [0x0F; 32];

/// 标题 GFX 描述符集合（`InitTitleGFX`：TITLE、SAMUS、INTRO_SPRITES、
/// FONT_COMPLETE、FONT_HUD、SOLID_0FC0、SOLID_1FC0）。
pub const TITLE_GFX_IDS: [u8; 7] = [0, 21, 20, 23, 24, 25, 22];

/// 预解码的标题/菜单素材。
#[derive(Debug, Clone)]
pub struct TitleAssets {
    pub background: TileGrid,
    pub stars: Vec<Sprite>,
    pub menu: TileGrid,
    pub cursor_start: Sprite,
    pub cursor_continue: Sprite,
}

impl TitleAssets {
    /// 从资产包解码；资产缺失或流损坏返回 `None`。
    pub fn load() -> Option<Self> {
        // `DrawIntroBackground` 先 `ClearNameTables` 把名表填 0xFF 再叠 `vram_intro` 记录；
        // 未被记录覆盖的格（行 0–3/6–7/15–16/18/20–22 等）保持 0xFF 空瓦。
        let background = decode_nametable(vram_intro(), Some(BLANK_TILE))?;
        let menu = decode_nametable(vram_start_continue(), Some(BLANK_TILE))?;
        let stars = decode_stars()?;
        // 游标 OAM：x=$50、y=`title_start_cont`（$60/$78）+1、tile=$6E、attr=$03
        // （精灵 pal3、in-front；8×8 小精灵）。
        let cursor_start = Sprite {
            x: CURSOR_X,
            y: CURSOR_Y_START + 1,
            tile: CURSOR_TILE | SMALL_SPRITE_FLAG,
            palette: CURSOR_PALETTE,
            flip_horizontal: false,
            flip_vertical: false,
            priority: true,
            asset: None,
        };
        let cursor_continue = Sprite {
            y: CURSOR_Y_CONTINUE + 1,
            ..cursor_start
        };
        Some(Self {
            background,
            stars,
            menu,
            cursor_start,
            cursor_continue,
        })
    }
}

/// 把一份名表 VRAMStruct 叠加成 32×30 `TileGrid`（属性按 NES 象限规则解析）。
///
/// `fill` 为 `Some(v)` 时先把 1024 字节填 v（`ClearNameTables` 的 0xFF 语义）；
/// 只应用 NT0（`$2000..$23FF`）的记录——`vram_intro` 里 `$2400..$27FF` 的
/// 记录属于标题后的开场文字页（NT1，`ChangeIntroNameTable` 才切过去），
/// 折叠到 NT0 会盖掉 METROID logo 行（fade 后可见）。
fn decode_nametable(blob: &[u8], fill: Option<u8>) -> Option<TileGrid> {
    let mut image = [0u8; NAMETABLE_LEN];
    if let Some(v) = fill {
        image.fill(v);
    }
    let (records, _) = game_data::parse_vram_struct(blob)?;
    for record in records {
        let (addr, data): (u16, Vec<u8>) = match record {
            game_data::VramRecord::Data { ppu_addr, data } => (ppu_addr, data.to_vec()),
            game_data::VramRecord::Repeat { ppu_addr, reps, value } => (ppu_addr, vec![value; usize::from(reps)]),
        };
        if !(0x2000..0x2400).contains(&addr) {
            continue;
        }
        let mut pos = usize::from(addr & 0x3FF);
        for b in data {
            if pos < NAMETABLE_LEN {
                image[pos] = b;
            }
            pos += 1;
        }
    }
    let mut cells = Vec::with_capacity(usize::from(GRID_COLUMNS) * usize::from(GRID_ROWS));
    for row in 0..GRID_ROWS {
        for col in 0..GRID_COLUMNS {
            let idx = usize::from(row) * usize::from(GRID_COLUMNS) + usize::from(col);
            let tile = u16::from(image[idx]);
            let attr_byte = image[960 + usize::from(row / 4) * 8 + usize::from(col / 4)];
            let shift = ((row & 2) << 1) | (col & 2);
            let palette = (attr_byte >> shift) & 3;
            cells.push(TileRef { tile, palette });
        }
    }
    Some(TileGrid {
        columns: GRID_COLUMNS,
        rows: GRID_ROWS,
        cells,
        tilesets: Vec::new(),
    })
}

/// 40 颗星 → 精灵（8×8 小精灵；`y = OAM_y + 1`；attr bit5=1 → 在背景后）。
fn decode_stars() -> Option<Vec<Sprite>> {
    let data = intro_stars_data();
    if data.len() != 160 {
        return None;
    }
    let mut stars = Vec::with_capacity(40);
    for entry in data.chunks_exact(4) {
        let attr = entry[2];
        stars.push(Sprite {
            x: i32::from(entry[3]),
            y: i32::from(entry[0]) + 1,
            tile: u16::from(entry[1]) | SMALL_SPRITE_FLAG,
            palette: attr & 3,
            flip_horizontal: attr & 0x40 != 0,
            flip_vertical: attr & 0x80 != 0,
            priority: attr & 0x20 == 0,
            asset: None,
        });
    }
    Some(stars)
}

/// 标题调色板字节：淡入档 `0..=7`（流 0/5..11）+ 可选星条目 `0..=7`（覆盖
/// `sp2[1..3]`/`sp3[1..3]`，即 `$3F19..1B`/`$3F1D..1F`）。
pub fn title_palette_bytes(fade_step: u8, star_override: Option<u8>) -> Option<[u8; 32]> {
    let stream = match fade_step {
        0 => 0,
        1 => 5,
        2 => 6,
        3 => 7,
        4 => 8,
        5 => 9,
        6 => 10,
        _ => 11,
    };
    let mut bytes = [0u8; 32];
    if !apply_palette_stream(&mut bytes, 0, stream) {
        return None;
    }
    if let Some(k) = star_override {
        let index = usize::from(k & 7) * 10;
        let entry = intro_star_palettes().get(index..index + 10)?;
        bytes[0x19] = entry[1];
        bytes[0x1A] = entry[2];
        bytes[0x1B] = entry[3];
        bytes[0x1D] = entry[6];
        bytes[0x1E] = entry[7];
        bytes[0x1F] = entry[8];
    }
    Some(bytes)
}

/// 菜单调色板（`Palette0C` → bank0 流 12）。
pub fn menu_palette_bytes() -> Option<[u8; 32]> {
    let mut bytes = [0u8; 32];
    if !apply_palette_stream(&mut bytes, 0, 12) {
        return None;
    }
    Some(bytes)
}

/// 开场调色板字节：Brinstar 基础 + `stage`（1..=4 → Palette13..16，流 19..22）。
pub fn intro_palette_bytes(stage: u8) -> Option<[u8; 32]> {
    let mut bytes = [0u8; 32];
    if !apply_palette_stream(&mut bytes, 1, 0) {
        return None;
    }
    if (1..=4).contains(&stage) {
        apply_palette_stream(&mut bytes, 1, 18 + usize::from(stage));
    }
    Some(bytes)
}

/// 由调色板字节构造 `Scene` 的两组色表 + 底色。
pub fn palette_to_colors(bytes: &[u8; 32]) -> ([[Rgb; 4]; 4], [[Rgb; 4]; 4], Rgb) {
    colors_from_palette_bytes(bytes)
}

/// 黑屏场景（boot 黑屏 / 进入黑屏窗）。
pub fn black_scene() -> Scene {
    let (bg, sp, backdrop) = colors_from_palette_bytes(&BLACK_PALETTE);
    Scene {
        background_layers: Vec::new(),
        overlays: Vec::new(),
        background: TileGrid {
            columns: 0,
            rows: 0,
            cells: Vec::new(),
            tilesets: Vec::new(),
        },
        sprites: Vec::new(),
        palette_background: bg,
        palette_sprite: sp,
        backdrop,
    }
}

/// 黑屏所用调色板字节（索引面全 0x0F）。
pub fn black_palette_bytes() -> [u8; 32] {
    BLACK_PALETTE
}

/// 标题场景（`visible=false` → 黑屏）。
pub fn project_title(
    assets: Option<&TitleAssets>,
    visible: bool,
    fade_step: u8,
    star_override: Option<u8>,
) -> (Scene, [u8; 32]) {
    let Some(assets) = assets else {
        return (black_scene(), BLACK_PALETTE);
    };
    if !visible {
        return (black_scene(), BLACK_PALETTE);
    }
    let Some(bytes) = title_palette_bytes(fade_step, star_override) else {
        return (black_scene(), BLACK_PALETTE);
    };
    let (bg, sp, backdrop) = colors_from_palette_bytes(&bytes);
    (
        Scene {
            background_layers: Vec::new(),
            overlays: Vec::new(),
            background: assets.background.clone(),
            sprites: assets.stars.clone(),
            palette_background: bg,
            palette_sprite: sp,
            backdrop,
        },
        bytes,
    )
}

/// 菜单场景（黑底两行文字 + 可选游标）。
pub fn project_menu(assets: Option<&TitleAssets>, selection: MenuSelection, show_cursor: bool) -> (Scene, [u8; 32]) {
    let Some(assets) = assets else {
        return (black_scene(), BLACK_PALETTE);
    };
    let Some(bytes) = menu_palette_bytes() else {
        return (black_scene(), BLACK_PALETTE);
    };
    let (bg, sp, backdrop) = colors_from_palette_bytes(&bytes);
    let mut sprites = Vec::new();
    if show_cursor {
        sprites.push(match selection {
            MenuSelection::Start => assets.cursor_start,
            MenuSelection::Continue => assets.cursor_continue,
        });
    }
    (
        Scene {
            background_layers: Vec::new(),
            overlays: Vec::new(),
            background: assets.menu.clone(),
            sprites,
            palette_background: bg,
            palette_sprite: sp,
            backdrop,
        },
        bytes,
    )
}

/// 进入窗场景：`room_visible=false` 黑屏；`true` 为房间背景（Brinstar 基础调色板、无 Samus）。
pub fn project_entering(layout: &PageGrid, room_visible: bool) -> (Scene, [u8; 32]) {
    if !room_visible {
        return (black_scene(), BLACK_PALETTE);
    }
    project_intro(layout, None, 0)
}

/// 开场场景：起始房间背景（`PageGrid` 直转）+ 可选正面 Samus + 淡入调色板。
///
/// 开场/进入窗的淡入由 NES 调色板流驱动（`intro_palette_bytes`）；项目 PNG tileset
/// 是原始 RGB，不参与该淡入。因此这两类画面固定不带 `tilesets`（背景走 NES CHR），
/// 只有 Game 画面与宽视口路径由现代渲染器绘制项目 tileset。
pub fn project_intro(layout: &PageGrid, samus: Option<&game_render::PlayerView>, stage: u8) -> (Scene, [u8; 32]) {
    let Some(bytes) = intro_palette_bytes(stage) else {
        return (black_scene(), BLACK_PALETTE);
    };
    let (bg, sp, backdrop) = colors_from_palette_bytes(&bytes);
    let background = TileGrid {
        columns: layout.columns,
        rows: layout.rows,
        cells: layout.cells.clone(),
        tilesets: Vec::new(),
    };
    let mut sprites = Vec::new();
    if let Some(player) = samus {
        let sx = player.position_x as u8;
        let sy = player.position_y as u8;
        // 开场与 gameplay 一致：`PPUCTRL_OBJH_8`（全 8×8），帧数据每个瓦即一颗 8×8 精灵。
        sprites = samus_frame_sprites(player.animation_frame, sx, sy, false, None);
    }
    (
        Scene {
            background_layers: Vec::new(),
            overlays: Vec::new(),
            background,
            sprites,
            palette_background: bg,
            palette_sprite: sp,
            backdrop,
        },
        bytes,
    )
}
