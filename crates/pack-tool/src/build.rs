//! 内容源编译与构建（Task 4.5）：作者内容 + 可选 seed → `ContentPack` → dev/release 产物。
//!
//! - `compile_sources`：校验并编译源模型（房间/地图/区域/帧表/资产），派生 `RoomGraph`，
//!   合成全局资产表与 blob 表，计算 canonical checksum，执行 `ContentPack::validate`。
//! - `write_outputs`：dev bundle（`out/dev/content.json` + `out/dev/assets/`）或 release
//!   `content.pak`（MDPK），并在 `out/report.json` 写构建报告。
//! - `export_seed`：把 NES 转换结果导出为 seed bundle（`target/seed/`，不入库）。
//! - `build_and_write`：加载作者目录 + 可选 seed → 合并（文件级 fallback）→ 编译 → 写出。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

#[cfg(test)]
use game_core::content::CellSpecials;
use game_core::content::{
    AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, ContentPack, FrameTable, RoomCellRef,
    RoomDefinition, RoomInstance, TileCell, CONTENT_SCHEMA_VERSION, NES_ENEMY_SPRITES_ASSET_ID_BASE,
    NES_GFX_INFO_ASSET_ID, NES_INTRO_SCREEN_ASSET_ID, NES_INTRO_STARS_DATA_ASSET_ID, NES_INTRO_STAR_PALETTES_ASSET_ID,
    NES_PALETTE_ASSET_ID_BASE, NES_PAL_DATA_ASSET_ID, NES_PAL_OFFS_ASSET_ID, NES_RUNTIME_PACK_ASSET_ID,
    NES_SPRITES_ASSET_ID, NES_START_SCREEN_ASSET_ID, NES_TILESET_ASSET_ID, PROJECT_ASSET_ID_BASE,
};
use game_core::hash::sha256_hex;
#[cfg(test)]
use game_core::RoomKey;
use game_data::assets;

use crate::convert::{convert_from_assets, NES_ROM_SHA256};
use crate::graph::build_room_graph;
use crate::pack_format::{encode_pack, AssetIndex, AssetIndexEntry, Blob};
use crate::source::{
    self, AssetDeclaration, CellOverride, ContentManifest, LayoutSource, MapCellSource, MapSource, MergedContent,
    Origin, RawOnlyCellSource, RoomSource, SeedProvenance, SourceBundle, TileMeta, TilesetSource, TilesetSourceKind,
};

/// NES tileset 资产 id。
pub const NES_TILESET_ID: u16 = NES_TILESET_ASSET_ID;
/// NES palette 资产 id 起始（1..=5 → palette bank 0..=4）。
pub const NES_PALETTE_ID_BASE: u16 = NES_PALETTE_ASSET_ID_BASE;
/// NES 精灵页资产 id。
pub const NES_SPRITES_ID: u16 = NES_SPRITES_ASSET_ID;
/// NES GFXInfo 转运描述表资产 id。
pub const NES_GFX_INFO_ID: u16 = NES_GFX_INFO_ASSET_ID;
/// 五区敌人精灵复合块资产 id 基址。
pub const NES_ENEMY_SPRITES_ID_BASE: u16 = NES_ENEMY_SPRITES_ASSET_ID_BASE;
/// NES tileset 元数据中的阻挡阈值（tile id >= 160 可通行）。
pub const NES_TILESET_PASSABLE: u16 = 160;

/// 构建报告（写到包外 `report.json`，不进入 `ContentPack`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildReport {
    /// 内容 schema 版本。
    pub schema_version: u32,
    /// 内容包名（作者 manifest.name）。
    pub name: String,
    /// 构建 profile（`dev` / `release` 或 `synthetic`）。
    pub profile: String,
    /// 房间总数。
    pub rooms_total: usize,
    /// 来自作者内容的房间数。
    pub rooms_from_content: usize,
    /// 来自 seed 的房间数。
    pub rooms_from_seed: usize,
    /// 来自作者内容的地图数。
    pub maps_from_content: usize,
    /// 来自 seed 的地图数。
    pub maps_from_seed: usize,
    /// 来自作者内容的区域数。
    pub areas_from_content: usize,
    /// 来自 seed 的区域数。
    pub areas_from_seed: usize,
    /// 来自作者内容的 tileset 数。
    pub tilesets_from_content: usize,
    /// 来自 seed 的 tileset 数。
    pub tilesets_from_seed: usize,
    /// 来自作者内容的帧表数。
    pub frames_from_content: usize,
    /// 来自 seed 的帧表数。
    pub frames_from_seed: usize,
    /// 作者覆盖掉的 seed 条目键（`category:key`）。
    pub overridden: Vec<String>,
    /// 注入的 NES 派生资产数量（0 或 7）。
    pub assets_nes: usize,
    /// 项目资产数量。
    pub assets_project: usize,
    /// 去重后的 blob 数量。
    pub unique_blobs: usize,
    /// 与其它 blob 内容相同的资产数量。
    pub duplicate_blobs: usize,
    /// 转换的房间定义数。
    pub rooms_converted: usize,
    /// 地图格实例数。
    pub instances: usize,
    /// 各区域越界 raw 格数（raw≠255 且无实例）。
    pub out_of_range_cells: BTreeMap<u8, usize>,
    /// 未解析边数。
    pub unresolved_edges: usize,
    /// legacy_quirk 电梯数。
    pub legacy_quirks: usize,
    /// seed 的 ROM sha256（未使用 seed 时为 None）。
    pub seed_rom_sha256: Option<String>,
    /// 内容包 canonical checksum。
    pub checksum: String,
    /// 说明。
    pub notes: Vec<String>,
}

/// 编译结果（包 + 报告 + blob 表）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildOutput {
    /// 编译后的内容包。
    pub pack: ContentPack,
    /// 构建报告。
    pub report: BuildReport,
    /// 去重 blob 表（按 sha256 排序）。
    pub blobs: Vec<Blob>,
}

/// seed 导出摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedSummary {
    /// 内容 schema 版本。
    pub schema_version: u32,
    /// 房间数。
    pub rooms: usize,
    /// 地图数。
    pub maps: usize,
    /// 区域数。
    pub areas: usize,
    /// tileset 数。
    pub tilesets: usize,
    /// 帧表数。
    pub frames: usize,
    /// 原始转换内容包的 checksum。
    pub checksum: String,
    /// 导出的单文件 bundle 路径。
    pub content_json: PathBuf,
    /// ROM sha256（写入 seed provenance）。
    pub rom_sha256: String,
}

fn write_json_file<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
        }
    }
    let mut text = serde_json::to_string_pretty(value).map_err(|e| format!("序列化失败：{e}"))?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("写 {} 失败：{e}", path.display()))
}

fn safe_rel_path(path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if p.as_os_str().is_empty() {
        return Err("资产路径为空".to_string());
    }
    if p.is_absolute() {
        return Err(format!("资产路径必须是相对路径：{path}"));
    }
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(c) => out.push(c),
            _ => return Err(format!("资产路径含非法分量（.. 等）：{path}")),
        }
    }
    Ok(out)
}

fn push_asset(
    assets_table: &mut Vec<AssetRef>,
    blobs: &mut Vec<Blob>,
    id: u16,
    name: &str,
    kind: AssetKind,
    bytes: &[u8],
    source: AssetSource,
    license: Option<String>,
    attribution: Option<String>,
    ext: &str,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(format!("资产 {id} 缺 name"));
    }
    let sha = sha256_hex(bytes);
    let byte_len = u32::try_from(bytes.len()).map_err(|_| format!("资产 {id} 字节过大"))?;
    assets_table.push(AssetRef {
        id,
        name: name.to_string(),
        kind,
        sha256: sha.clone(),
        byte_len,
        source,
        license,
        attribution,
    });
    blobs.push(Blob {
        sha256: sha,
        bytes: bytes.to_vec(),
        ext: ext.to_string(),
    });
    Ok(())
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// 校验项目 PNG 资产的 IHDR（宽高非零；`Tileset`/`SpritePage` 必须为 8 的倍数）。
/// 只检查 PNG 头部与尺寸，不替代完整解码；渲染器仍会在解码失败时回退 NES 路径。
fn validate_project_png(id: u16, kind: AssetKind, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return Err(format!("项目资产 {id} 不是有效 PNG（签名或长度不符）"));
    }
    if u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) != 13 || &bytes[12..16] != b"IHDR" {
        return Err(format!("项目资产 {id} 的 PNG 首块必须是 13 字节 IHDR"));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return Err(format!("项目资产 {id} 的 PNG 宽高不能为 0（{width}x{height}）"));
    }
    if matches!(kind, AssetKind::Tileset | AssetKind::SpritePage) && (width % 8 != 0 || height % 8 != 0) {
        return Err(format!(
            "项目资产 {id} 是 {kind:?} PNG，宽高必须是 8 的倍数（当前 {width}x{height}）"
        ));
    }
    Ok(())
}

fn compile_rooms(
    merged: &MergedContent,
    tilesets: &BTreeMap<u16, &TilesetSource>,
) -> Result<Vec<RoomDefinition>, String> {
    let mut rooms = Vec::with_capacity(merged.rooms.len());
    for source_room in &merged.rooms {
        let tileset_id = source_room
            .tileset
            .ok_or_else(|| format!("房间 {:?} 缺 tileset", source_room.key))?;
        let tileset = tilesets
            .get(&tileset_id)
            .ok_or_else(|| format!("房间 {:?} 引用的 tileset {tileset_id} 元数据缺失", source_room.key))?;
        let width = usize::from(source_room.width_tiles);
        let height = usize::from(source_room.height_tiles);
        if source_room.width_tiles == 0 || source_room.height_tiles == 0 {
            return Err(format!("房间 {:?} 尺寸为 0", source_room.key));
        }
        if source_room.layout.rows.len() != height {
            return Err(format!(
                "房间 {:?} layout.rows 行数 {} != height_tiles {}",
                source_room.key,
                source_room.layout.rows.len(),
                height
            ));
        }
        let mut tiles = Vec::with_capacity(width * height);
        for (y, row) in source_room.layout.rows.iter().enumerate() {
            let tokens: Vec<&str> = row.split_whitespace().collect();
            if tokens.len() != width {
                return Err(format!(
                    "房间 {:?} 第 {y} 行列数 {} != width_tiles {}",
                    source_room.key,
                    tokens.len(),
                    width
                ));
            }
            for (x, token) in tokens.iter().enumerate() {
                let mut parts = token.split(':');
                let tile_part = parts.next().unwrap_or("");
                let tile_id: u16 = tile_part
                    .parse()
                    .map_err(|_| format!("房间 {:?} ({x},{y}) 非法 tile {token:?}", source_room.key))?;
                let palette: u8 = match parts.next() {
                    Some(p) => p
                        .parse()
                        .map_err(|_| format!("房间 {:?} ({x},{y}) 非法 palette {token:?}", source_room.key))?,
                    // Token 省略 palette 时按设计固定为 0（不取 base_palette）。
                    None => 0,
                };
                if parts.next().is_some() {
                    return Err(format!(
                        "房间 {:?} ({x},{y}) token 格式应为 tileId[:palette]",
                        source_room.key
                    ));
                }
                let meta = tileset.tiles.get(&tile_id).ok_or_else(|| {
                    format!(
                        "房间 {:?} ({x},{y}) 的 tile {tile_id} 不在 tileset {tileset_id} 元数据中",
                        source_room.key
                    )
                })?;
                tiles.push(TileCell {
                    tile_id,
                    palette,
                    passable: meta.passable,
                    collision_type: meta.collision_type,
                    behavior_type: meta.behavior_type,
                });
            }
        }
        let mut seen_overrides = BTreeSet::new();
        for CellOverride {
            x,
            y,
            passable,
            collision_type,
            behavior_type,
        } in &source_room.layout.cell_overrides
        {
            if usize::from(*x) >= width || usize::from(*y) >= height {
                return Err(format!("房间 {:?} cell_override ({x},{y}) 越界", source_room.key));
            }
            if !seen_overrides.insert((*x, *y)) {
                return Err(format!("房间 {:?} cell_override ({x},{y}) 重复", source_room.key));
            }
            let index = usize::from(*y) * width + usize::from(*x);
            let cell = &mut tiles[index];
            cell.passable = *passable;
            cell.collision_type = *collision_type;
            cell.behavior_type = *behavior_type;
        }
        rooms.push(RoomDefinition {
            key: source_room.key,
            width_tiles: source_room.width_tiles,
            height_tiles: source_room.height_tiles,
            tiles,
            base_palette: source_room.base_palette,
            tileset: Some(tileset_id),
            room_type: source_room.room_type,
            music: source_room.music,
            effect: source_room.effect,
            objects: source_room.objects.clone(),
            modern_objects: source_room.modern_objects.clone(),
        });
    }
    rooms.sort_by_key(|r| r.key);
    Ok(rooms)
}

fn compile_grids(merged: &MergedContent) -> Result<Vec<AreaMapGrid>, String> {
    let mut grids = Vec::with_capacity(merged.maps.len());
    for map in &merged.maps {
        if map.width == 0 || map.height == 0 {
            return Err(format!("区域 {:?} 地图尺寸为 0", map.area));
        }
        let mut grid = AreaMapGrid::empty(map.area, map.width, map.height);
        let mut occupied: BTreeSet<(u8, u8)> = BTreeSet::new();
        for cell in &map.cells {
            if cell.room.area != map.area {
                return Err(format!(
                    "区域 {:?} 地图格 ({},{}) 引用其它区房间 {:?}",
                    map.area, cell.map_x, cell.map_y, cell.room
                ));
            }
            if cell.map_x >= map.width || cell.map_y >= map.height {
                return Err(format!(
                    "区域 {:?} 地图格 ({},{}) 越界",
                    map.area, cell.map_x, cell.map_y
                ));
            }
            if !occupied.insert((cell.map_x, cell.map_y)) {
                return Err(format!(
                    "区域 {:?} 地图格 ({},{}) 重复",
                    map.area, cell.map_x, cell.map_y
                ));
            }
            grid.set_cell(
                cell.map_x,
                cell.map_y,
                cell.room.index,
                Some(RoomInstance {
                    cell: RoomCellRef::new(map.area, cell.map_x, cell.map_y),
                    room: cell.room,
                    specials: cell.specials.clone(),
                }),
            );
        }
        for raw_only in &map.raw_only_cells {
            if raw_only.raw_room_number == 255 {
                return Err(format!(
                    "区域 {:?} raw_only_cells ({},{}) 的 raw_room_number 不能是 255（空房请省略该格）",
                    map.area, raw_only.map_x, raw_only.map_y
                ));
            }
            if raw_only.map_x >= map.width || raw_only.map_y >= map.height {
                return Err(format!(
                    "区域 {:?} raw_only_cells ({},{}) 越界",
                    map.area, raw_only.map_x, raw_only.map_y
                ));
            }
            if !occupied.insert((raw_only.map_x, raw_only.map_y)) {
                return Err(format!(
                    "区域 {:?} 地图格 ({},{}) 重复（cells 与 raw_only_cells 冲突）",
                    map.area, raw_only.map_x, raw_only.map_y
                ));
            }
            grid.set_cell(raw_only.map_x, raw_only.map_y, raw_only.raw_room_number, None);
        }
        grids.push(grid);
    }
    grids.sort_by_key(|g| g.area);
    Ok(grids)
}

/// 编译合并后的内容源。
pub fn compile_sources(merged: &MergedContent, rom_sha: Option<&str>, profile: &str) -> Result<BuildOutput, String> {
    source::validate_author_manifest(&merged.manifest)?;

    let mut tilesets: BTreeMap<u16, &TilesetSource> = BTreeMap::new();
    for tileset in &merged.tilesets {
        if tileset.id == 0 && tileset.name.trim().is_empty() {
            return Err("tileset 0 缺 name".to_string());
        }
        if tilesets.insert(tileset.id, tileset).is_some() {
            return Err(format!("tileset id {} 重复（作者/seed 合并后）", tileset.id));
        }
        if let Some(origin) = merged.origins.tilesets.get(&tileset.id) {
            match (&tileset.source, origin) {
                (TilesetSourceKind::Nes, Origin::Content) => {
                    return Err(format!(
                        "data/content 不得声明 NES tileset（tileset id {}）",
                        tileset.id
                    ));
                }
                (TilesetSourceKind::Nes, Origin::Seed) if tileset.id >= PROJECT_ASSET_ID_BASE => {
                    return Err(format!("seed 的 NES tileset id {} 必须 < 1000", tileset.id));
                }
                (TilesetSourceKind::Project { .. }, Origin::Seed) => {
                    return Err(format!("seed 不得声明项目 tileset（tileset id {}）", tileset.id));
                }
                (TilesetSourceKind::Project { .. }, Origin::Content) if tileset.id < PROJECT_ASSET_ID_BASE => {
                    return Err(format!(
                        "项目 tileset id {} 必须 >= {PROJECT_ASSET_ID_BASE}",
                        tileset.id
                    ));
                }
                _ => {}
            }
        }
    }

    let rooms = compile_rooms(merged, &tilesets)?;
    let grids = compile_grids(merged)?;
    let areas: Vec<AreaDefinition> = merged.areas.clone();
    let frames: Vec<FrameTable> = merged.frames.clone();
    let graph = build_room_graph(&grids, &rooms)?;

    let rooms_need_nes = rooms
        .iter()
        .any(|room| room.tileset.is_some_and(|id| id < PROJECT_ASSET_ID_BASE));
    let frames_need_nes = frames.iter().any(|table| {
        table.frames.iter().any(|frame| {
            frame
                .elements
                .iter()
                .any(|element| element.asset < PROJECT_ASSET_ID_BASE)
        })
    });
    let needs_nes = rooms_need_nes || frames_need_nes;

    let mut assets_table: Vec<AssetRef> = Vec::new();
    let mut blobs: Vec<Blob> = Vec::new();
    let mut assets_nes = 0usize;
    let mut assets_project = 0usize;

    if needs_nes {
        if !assets::ensure_ready() {
            return Err(
                "内容引用了 NES 素材，但 game-data 资产包未就绪：请用 `--rom` 或将 `assets/metroid.pack` 放到工作区（pack-tool extract）"
                    .to_string(),
            );
        }
        let rom_sha_value = rom_sha
            .or_else(|| merged.seed_provenance.as_ref().map(|p| p.rom_sha256.as_str()))
            .unwrap_or(NES_ROM_SHA256)
            .to_string();
        let gfx = assets::gfx_data();
        push_asset(
            &mut assets_table,
            &mut blobs,
            NES_TILESET_ID,
            "nes.tileset.0",
            AssetKind::Tileset,
            gfx,
            AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha_value.clone(),
            },
            None,
            None,
            "bin",
        )?;
        for bank in 0..5usize {
            let bytes = assets::palette_stream(bank, 0)
                .ok_or_else(|| format!("NES palette bank {bank} 不可用（资产包不完整）"))?;
            push_asset(
                &mut assets_table,
                &mut blobs,
                NES_PALETTE_ID_BASE + bank as u16,
                &format!("nes.palette.{bank}"),
                AssetKind::Palette,
                bytes,
                AssetSource::GeneratedFromRom {
                    rom_sha256: rom_sha_value.clone(),
                },
                None,
                None,
                "bin",
            )?;
        }
        let sprite = assets::sprite_data();
        push_asset(
            &mut assets_table,
            &mut blobs,
            NES_SPRITES_ID,
            "nes.sprites",
            AssetKind::SpritePage,
            sprite,
            AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha_value.clone(),
            },
            None,
            None,
            "bin",
        )?;
        push_asset(
            &mut assets_table,
            &mut blobs,
            NES_GFX_INFO_ID,
            "nes.gfxinfo",
            AssetKind::Other,
            assets::gfx_info(),
            AssetSource::GeneratedFromRom {
                rom_sha256: rom_sha_value.clone(),
            },
            None,
            None,
            "bin",
        )?;
        for area in 0..5usize {
            push_asset(
                &mut assets_table,
                &mut blobs,
                NES_ENEMY_SPRITES_ID_BASE + area as u16,
                &format!("nes.enemy_sprites.{area}"),
                AssetKind::SpritePage,
                assets::enemy_sprites_blob(area as u8),
                AssetSource::GeneratedFromRom {
                    rom_sha256: rom_sha_value.clone(),
                },
                None,
                None,
                "bin",
            )?;
        }
        for (id, name, kind, bytes) in [
            (
                NES_PAL_DATA_ASSET_ID,
                "nes.pal.data",
                AssetKind::Palette,
                assets::pal_data(),
            ),
            (
                NES_PAL_OFFS_ASSET_ID,
                "nes.pal.offs",
                AssetKind::Other,
                assets::pal_offs(),
            ),
            (
                NES_INTRO_SCREEN_ASSET_ID,
                "nes.intro_screen",
                AssetKind::Other,
                assets::vram_intro(),
            ),
            (
                NES_START_SCREEN_ASSET_ID,
                "nes.start_screen",
                AssetKind::Other,
                assets::vram_start_continue(),
            ),
            (
                NES_INTRO_STARS_DATA_ASSET_ID,
                "nes.intro_stars_data",
                AssetKind::Other,
                assets::intro_stars_data(),
            ),
            (
                NES_INTRO_STAR_PALETTES_ASSET_ID,
                "nes.intro_star_palettes",
                AssetKind::Palette,
                assets::intro_star_palettes(),
            ),
            (
                NES_RUNTIME_PACK_ASSET_ID,
                "nes.runtime_pack",
                AssetKind::Other,
                assets::runtime_pack_bytes(),
            ),
        ] {
            push_asset(
                &mut assets_table,
                &mut blobs,
                id,
                name,
                kind,
                bytes,
                AssetSource::GeneratedFromRom {
                    rom_sha256: rom_sha_value.clone(),
                },
                None,
                None,
                "bin",
            )?;
        }
        assets_nes = assets_table.len();
    }

    for declaration in &merged.manifest.assets {
        let AssetDeclaration {
            id,
            name,
            kind,
            path,
            source,
            license,
            attribution,
        } = declaration;
        if *id < PROJECT_ASSET_ID_BASE {
            return Err(format!("项目资产 id {id} 必须 >= {PROJECT_ASSET_ID_BASE}"));
        }
        if assets_table.iter().any(|asset| asset.id == *id) {
            return Err(format!("资产 id {id} 重复"));
        }
        if source.as_deref().is_none_or(str::is_empty) {
            return Err(format!("资产 {id} 缺 source"));
        }
        if license.as_deref().is_none_or(str::is_empty) {
            return Err(format!("资产 {id} 缺 license"));
        }
        let rel = safe_rel_path(path)?;
        let full = merged.content_dir.join(&rel);
        let bytes = fs::read(&full).map_err(|e| format!("读项目资产 {id} 文件 {} 失败：{e}", full.display()))?;
        let ext = full
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(format!("项目资产 {id} 文件缺少有效扩展名：{path}"));
        }
        if ext == "png" || bytes.starts_with(&PNG_SIGNATURE) {
            validate_project_png(*id, *kind, &bytes)?;
        }
        push_asset(
            &mut assets_table,
            &mut blobs,
            *id,
            name,
            *kind,
            &bytes,
            AssetSource::ProjectFile { path: path.clone() },
            license.clone(),
            attribution.clone(),
            &ext,
        )?;
        assets_project += 1;
    }

    // 项目 tileset 的声明必须与 manifest 资产一致，避免 source.path/name/kind 静默漂移。
    for tileset in &merged.tilesets {
        let TilesetSourceKind::Project { path } = &tileset.source else {
            continue;
        };
        let asset = merged
            .manifest
            .assets
            .iter()
            .find(|asset| asset.id == tileset.id)
            .ok_or_else(|| format!("项目 tileset {} 未在 manifest assets 中声明", tileset.id))?;
        if asset.kind != AssetKind::Tileset {
            return Err(format!(
                "项目 tileset {} 对应的 manifest 资产 {} 类别应为 tileset，实际为 {:?}",
                tileset.id, asset.id, asset.kind
            ));
        }
        if asset.name != tileset.name {
            return Err(format!(
                "项目 tileset {} 名称与 manifest 资产不一致：'{}' != '{}'",
                tileset.id, tileset.name, asset.name
            ));
        }
        let Some(path) = path else {
            return Err(format!(
                "项目 tileset {} 缺 source.path（应与 manifest 资产 path 一致）",
                tileset.id
            ));
        };
        if path != &asset.path {
            return Err(format!(
                "项目 tileset {} 的 source.path ('{}') 与 manifest 资产 path ('{}') 不一致",
                tileset.id, path, asset.path
            ));
        }
    }

    assets_table.sort_by_key(|a| a.id);
    let total_blob_entries = blobs.len();
    let mut blob_map: BTreeMap<String, Blob> = BTreeMap::new();
    for blob in blobs {
        match blob_map.get(&blob.sha256) {
            Some(existing) => {
                if existing.ext != blob.ext {
                    return Err(format!(
                        "同一内容 sha256 {} 使用了不同扩展名（{} vs {}）",
                        blob.sha256, existing.ext, blob.ext
                    ));
                }
            }
            None => {
                blob_map.insert(blob.sha256.clone(), blob);
            }
        }
    }
    let unique_blobs: Vec<Blob> = blob_map.into_values().collect();
    let duplicate_blobs = total_blob_entries.saturating_sub(unique_blobs.len());

    let mut pack = ContentPack {
        schema_version: CONTENT_SCHEMA_VERSION,
        areas,
        grids,
        rooms,
        graph,
        assets: assets_table,
        frames,
        checksum: String::new(),
    };
    pack.reseal();
    if !pack.verify_checksum() {
        return Err("内容包 canonical checksum 自检失败".to_string());
    }
    if let Err(errors) = pack.validate() {
        return Err(format!("内容包校验失败：{}", errors.join("; ")));
    }

    let mut out_of_range_cells: BTreeMap<u8, usize> = BTreeMap::new();
    let mut instances = 0usize;
    for grid in &pack.grids {
        let mut out_of_range = 0usize;
        for cell in &grid.cells {
            if cell.instance.is_some() {
                instances += 1;
            } else if cell.raw_room_number != 255 {
                out_of_range += 1;
            }
        }
        if out_of_range > 0 {
            out_of_range_cells.insert(grid.area.raw(), out_of_range);
        }
    }
    let unresolved_edges = pack.graph.door_edges.iter().filter(|e| e.unresolved.is_some()).count()
        + pack
            .graph
            .elevator_edges
            .iter()
            .filter(|e| e.unresolved.is_some())
            .count()
        + pack.graph.open_edges.iter().filter(|e| e.unresolved.is_some()).count();
    let legacy_quirks = pack.graph.elevator_edges.iter().filter(|e| e.legacy_quirk).count();

    let report = BuildReport {
        schema_version: CONTENT_SCHEMA_VERSION,
        name: merged.manifest.name.clone(),
        profile: profile.to_string(),
        rooms_total: pack.rooms.len(),
        rooms_from_content: merged.counts.rooms_content,
        rooms_from_seed: merged.counts.rooms_seed,
        maps_from_content: merged.counts.maps_content,
        maps_from_seed: merged.counts.maps_seed,
        areas_from_content: merged.counts.areas_content,
        areas_from_seed: merged.counts.areas_seed,
        tilesets_from_content: merged.counts.tilesets_content,
        tilesets_from_seed: merged.counts.tilesets_seed,
        frames_from_content: merged.counts.frames_content,
        frames_from_seed: merged.counts.frames_seed,
        overridden: merged.overridden.clone(),
        assets_nes,
        assets_project,
        unique_blobs: unique_blobs.len(),
        duplicate_blobs,
        rooms_converted: pack.rooms.len(),
        instances,
        out_of_range_cells,
        unresolved_edges,
        legacy_quirks,
        seed_rom_sha256: merged.seed_provenance.as_ref().map(|p| p.rom_sha256.clone()),
        checksum: pack.checksum.clone(),
        notes: vec![
            "seed 仅作为文件级 fallback；作者内容按 key 整份覆盖 seed".to_string(),
            "房间类型/资产/帧表由作者内容显式声明，不推导".to_string(),
        ],
    };

    Ok(BuildOutput {
        pack,
        report,
        blobs: unique_blobs,
    })
}

/// 写出 dev/release 产物（`out/dev/` 或 `out/content.pak` + `out/report.json`）。
pub fn write_outputs(
    out_dir: &Path,
    profile: &str,
    pack: &ContentPack,
    report: &BuildReport,
    blobs: &[Blob],
) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("建输出目录 {} 失败：{e}", out_dir.display()))?;
    match profile {
        "dev" => {
            let dev = out_dir.join("dev");
            let asset_dir = dev.join("assets");
            fs::create_dir_all(&asset_dir).map_err(|e| format!("建目录 {} 失败：{e}", asset_dir.display()))?;
            let mut content_json = pack.to_json();
            content_json.push('\n');
            fs::write(dev.join("content.json"), content_json).map_err(|e| format!("写 content.json 失败：{e}"))?;
            let blob_by_sha: BTreeMap<&str, &Blob> = blobs.iter().map(|b| (b.sha256.as_str(), b)).collect();
            let mut entries = Vec::with_capacity(pack.assets.len());
            for asset in &pack.assets {
                let blob = blob_by_sha
                    .get(asset.sha256.as_str())
                    .ok_or_else(|| format!("资产 {} 的 blob 缺失", asset.id))?;
                entries.push(AssetIndexEntry {
                    id: asset.id,
                    name: asset.name.clone(),
                    sha256: asset.sha256.clone(),
                    kind: asset.kind,
                    byte_len: asset.byte_len,
                    source: asset.source.clone(),
                    license: asset.license.clone(),
                    attribution: asset.attribution.clone(),
                    file: format!("{}.{}", blob.sha256, blob.ext),
                });
            }
            let index = AssetIndex {
                schema_version: pack.schema_version,
                pack_format_version: crate::pack_format::PACK_FORMAT_VERSION,
                content_checksum: pack.checksum.clone(),
                assets: entries,
            };
            write_json_file(&asset_dir.join("index.json"), &index)?;
            for blob in blobs {
                fs::write(asset_dir.join(format!("{}.{}", blob.sha256, blob.ext)), &blob.bytes)
                    .map_err(|e| format!("写资产 blob {} 失败：{e}", blob.sha256))?;
            }
        }
        "release" => {
            let bytes = encode_pack(pack, blobs)?;
            fs::write(out_dir.join("content.pak"), bytes).map_err(|e| format!("写 content.pak 失败：{e}"))?;
        }
        other => {
            return Err(format!("未知 profile {other}（仅支持 dev|release）"));
        }
    }
    write_json_file(&out_dir.join("report.json"), report)?;
    Ok(())
}

/// 从 `ContentPack` 生成 seed source bundle（用于 `import-nes`）。
pub fn seed_bundle_from_pack(pack: &ContentPack, rom_sha256: &str) -> Result<SourceBundle, String> {
    let mut rooms = Vec::new();
    for def in &pack.rooms {
        if def.width_tiles == 0 || def.height_tiles == 0 {
            return Err(format!("房间 {:?} 尺寸为 0", def.key));
        }
        let mut rows = Vec::with_capacity(usize::from(def.height_tiles));
        let mut overrides = Vec::new();
        for y in 0..def.height_tiles {
            let mut tokens = Vec::with_capacity(usize::from(def.width_tiles));
            for x in 0..def.width_tiles {
                let tile = def.tile(x, y).ok_or_else(|| format!("房间 {:?} tile 越界", def.key))?;
                tokens.push(format!("{}:{}", tile.tile_id, tile.palette));
                let default_passable = tile.tile_id >= NES_TILESET_PASSABLE;
                if tile.passable != default_passable || tile.collision_type.is_some() || tile.behavior_type.is_some() {
                    overrides.push(CellOverride {
                        x,
                        y,
                        passable: tile.passable,
                        collision_type: tile.collision_type,
                        behavior_type: tile.behavior_type,
                    });
                }
            }
            rows.push(tokens.join(" "));
        }
        rooms.push(RoomSource {
            key: def.key,
            width_tiles: def.width_tiles,
            height_tiles: def.height_tiles,
            base_palette: def.base_palette,
            tileset: def.tileset,
            room_type: def.room_type,
            music: def.music,
            effect: def.effect,
            layout: LayoutSource {
                rows,
                cell_overrides: overrides,
            },
            objects: def.objects.clone(),
            modern_objects: def.modern_objects.clone(),
        });
    }
    rooms.sort_by_key(|r| r.key);

    let mut maps = Vec::new();
    for grid in &pack.grids {
        let mut cells = Vec::new();
        let mut raw_only_cells = Vec::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let cell = grid
                    .cell(x, y)
                    .ok_or_else(|| format!("区域 {:?} 地图格 ({x},{y}) 越界", grid.area))?;
                if let Some(instance) = &cell.instance {
                    cells.push(MapCellSource {
                        map_x: x,
                        map_y: y,
                        room: instance.room,
                        specials: instance.specials.clone(),
                    });
                } else if cell.raw_room_number != 255 {
                    raw_only_cells.push(RawOnlyCellSource {
                        map_x: x,
                        map_y: y,
                        raw_room_number: cell.raw_room_number,
                    });
                }
            }
        }
        maps.push(MapSource {
            area: grid.area,
            width: grid.width,
            height: grid.height,
            cells,
            raw_only_cells,
        });
    }
    maps.sort_by_key(|m| m.area);

    let tileset = TilesetSource {
        id: NES_TILESET_ID,
        name: "nes.tileset.0".to_string(),
        source: TilesetSourceKind::Nes,
        tiles: (0..=255u16)
            .map(|id| {
                (
                    id,
                    TileMeta {
                        passable: id >= NES_TILESET_PASSABLE,
                        collision_type: None,
                        behavior_type: None,
                    },
                )
            })
            .collect(),
    };

    let manifest = ContentManifest {
        schema_version: CONTENT_SCHEMA_VERSION,
        name: "nes-seed".to_string(),
        assets: Vec::new(),
        seed: Some(true),
        seed_provenance: Some(SeedProvenance {
            rom_sha256: rom_sha256.to_string(),
            converter: format!("pack-tool {} (Task 4.5)", env!("CARGO_PKG_VERSION")),
        }),
    };

    Ok(SourceBundle {
        manifest,
        rooms,
        maps,
        areas: pack.areas.clone(),
        tilesets: vec![tileset],
        frames: pack.frames.clone(),
    })
}

/// 导出 NES seed 到 `out_dir`（`content.json` + 目录树）。字节确定性。
pub fn export_seed(rom_sha256: &str, out_dir: &Path) -> Result<SeedSummary, String> {
    if !assets::ensure_ready() {
        return Err(
            "game-data 资产包未就绪：请用 `--rom` 或将 `assets/metroid.pack` 放到工作区（pack-tool extract）"
                .to_string(),
        );
    }
    let (pack, _report) = convert_from_assets()?;
    let bundle = seed_bundle_from_pack(&pack, rom_sha256)?;
    source::write_seed_dir(out_dir, &bundle)?;
    Ok(SeedSummary {
        schema_version: CONTENT_SCHEMA_VERSION,
        rooms: bundle.rooms.len(),
        maps: bundle.maps.len(),
        areas: bundle.areas.len(),
        tilesets: bundle.tilesets.len(),
        frames: bundle.frames.len(),
        checksum: pack.checksum.clone(),
        content_json: out_dir.join("content.json"),
        rom_sha256: rom_sha256.to_string(),
    })
}

/// 加载作者内容与可选 seed、合并、编译并写出产物。
pub fn build_and_write(
    content_dir: &Path,
    seed_path: Option<&Path>,
    profile: &str,
    out_dir: &Path,
    rom_sha: Option<&str>,
) -> Result<BuildReport, String> {
    if profile != "dev" && profile != "release" {
        return Err(format!("未知 profile {profile}（仅支持 dev|release）"));
    }
    let author = source::load_author_dir(content_dir)?;
    let seed = match seed_path {
        Some(path) => Some(source::load_seed_file(path)?),
        None => None,
    };
    let merged = source::merge(author, seed, content_dir)?;
    let output = compile_sources(&merged, rom_sha, profile)?;
    write_outputs(out_dir, profile, &output.pack, &output.report, &output.blobs)?;
    Ok(output.report)
}

/// 空的合成作者内容目录（测试用；不生成真实资产文件）。
#[cfg(test)]
pub(crate) fn make_author_fixture(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir.join("assets")).map_err(|e| format!("建资产目录失败：{e}"))?;
    fs::write(dir.join("assets/tiles.bin"), b"synthetic-tileset-bytes").map_err(|e| format!("写测试资产失败：{e}"))?;
    let manifest = ContentManifest {
        schema_version: CONTENT_SCHEMA_VERSION,
        name: "synthetic".to_string(),
        assets: vec![AssetDeclaration {
            id: 1000,
            name: "project.tileset.1000".to_string(),
            kind: AssetKind::Tileset,
            path: "assets/tiles.bin".to_string(),
            source: Some("synthetic".to_string()),
            license: Some("CC0".to_string()),
            attribution: Some("test".to_string()),
        }],
        seed: None,
        seed_provenance: None,
    };
    write_json_file(&dir.join("manifest.json"), &manifest)?;
    let room = RoomSource {
        key: RoomKey::new(game_core::AreaId::from_raw(0), 128),
        width_tiles: 32,
        height_tiles: 30,
        base_palette: 0,
        tileset: Some(1000),
        room_type: game_core::content::RoomType::Normal,
        music: None,
        effect: None,
        layout: LayoutSource {
            rows: vec!["160:0 0:0 ".to_string() + &vec!["0:0"; 30].join(" "); 30],
            cell_overrides: vec![CellOverride {
                x: 1,
                y: 1,
                passable: true,
                collision_type: Some(3),
                behavior_type: Some(5),
            }],
        },
        objects: Vec::new(),
        modern_objects: vec![
            game_core::content::ModernObject::SaveStation {
                pixel_x: 40,
                pixel_y: 80,
            },
            game_core::content::ModernObject::MapStation {
                pixel_x: 60,
                pixel_y: 80,
            },
        ],
    };
    write_json_file(&dir.join("rooms/0/128.json"), &room)?;
    let mut tiles = BTreeMap::new();
    tiles.insert(
        0u16,
        TileMeta {
            passable: false,
            collision_type: None,
            behavior_type: None,
        },
    );
    tiles.insert(
        160u16,
        TileMeta {
            passable: true,
            collision_type: None,
            behavior_type: None,
        },
    );
    let tileset = TilesetSource {
        id: 1000,
        name: "project.tileset.1000".to_string(),
        source: TilesetSourceKind::Project {
            path: Some("assets/tiles.bin".to_string()),
        },
        tiles,
    };
    write_json_file(&dir.join("tilesets/1000.json"), &tileset)?;
    let map = MapSource {
        area: game_core::AreaId::from_raw(0),
        width: 32,
        height: 32,
        cells: vec![MapCellSource {
            map_x: 22,
            map_y: 11,
            room: RoomKey::new(game_core::AreaId::from_raw(0), 128),
            specials: CellSpecials::default(),
        }],
        raw_only_cells: vec![RawOnlyCellSource {
            map_x: 23,
            map_y: 11,
            raw_room_number: 250,
        }],
    };
    write_json_file(&dir.join("maps/0.json"), &map)?;
    let area = AreaDefinition {
        area: game_core::AreaId::from_raw(0),
        name: "Test Area".to_string(),
        start_cell: (22, 11),
        start_room: RoomKey::new(game_core::AreaId::from_raw(0), 128),
        music_flag: 0,
        enemy_damage: 0,
        item_rooms: [0; 7],
        samus_y: 0,
    };
    write_json_file(&dir.join("areas/0.json"), &area)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack_format::decode_pack;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pack-tool-build-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn project_tileset_metadata_must_match_manifest_asset() {
        let root = tmp_dir("tileset-manifest");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        let tileset_path = content.join("tilesets/1000.json");
        let mut tileset: TilesetSource = serde_json::from_str(&fs::read_to_string(&tileset_path).unwrap()).unwrap();

        tileset.name = "wrong.name".to_string();
        write_json_file(&tileset_path, &tileset).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(err.contains("名称与 manifest 资产不一致"), "unexpected error: {err}");

        tileset.name = "project.tileset.1000".to_string();
        tileset.source = TilesetSourceKind::Project {
            path: Some("assets/other.bin".to_string()),
        };
        write_json_file(&tileset_path, &tileset).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(
            err.contains("source.path") && err.contains("不一致"),
            "unexpected error: {err}"
        );

        tileset.source = TilesetSourceKind::Project { path: None };
        write_json_file(&tileset_path, &tileset).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(err.contains("缺 source.path"), "unexpected error: {err}");

        tileset.source = TilesetSourceKind::Project {
            path: Some("assets/tiles.bin".to_string()),
        };
        write_json_file(&tileset_path, &tileset).unwrap();
        let mut manifest: ContentManifest =
            serde_json::from_str(&fs::read_to_string(content.join("manifest.json")).unwrap()).unwrap();
        manifest.assets[0].kind = AssetKind::Image;
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(err.contains("类别应为 tileset"), "unexpected error: {err}");

        manifest.assets.clear();
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(err.contains("未在 manifest assets 中声明"), "unexpected error: {err}");
    }

    #[test]
    fn synthetic_build_dev_and_release_roundtrip() {
        let root = tmp_dir("roundtrip");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        let out_dev = root.join("out-dev");
        let report_dev = build_and_write(&content, None, "dev", &out_dev, None).expect("dev build");
        assert_eq!(report_dev.profile, "dev");
        assert_eq!(report_dev.rooms_total, 1);
        assert_eq!(report_dev.instances, 1);
        assert_eq!(report_dev.out_of_range_cells.get(&0), Some(&1));
        assert_eq!(report_dev.assets_project, 1);
        let pack_dev = ContentPack::from_json(&fs::read_to_string(out_dev.join("dev/content.json")).unwrap()).unwrap();
        assert!(pack_dev.verify_checksum());
        assert!(pack_dev.validate().is_ok());
        let room = pack_dev
            .room(RoomKey::new(game_core::AreaId::from_raw(0), 128))
            .unwrap();
        assert_eq!(room.tile(1, 1).unwrap().passable, true);
        assert_eq!(room.tile(1, 1).unwrap().collision_type, Some(3));
        assert_eq!(room.tile(0, 0).unwrap().passable, true);
        assert_eq!(room.tile(1, 0).unwrap().passable, false);
        assert_eq!(room.modern_objects.len(), 2);
        let index: AssetIndex =
            serde_json::from_str(&fs::read_to_string(out_dev.join("dev/assets/index.json")).unwrap()).unwrap();
        assert_eq!(index.assets.len(), 1);
        assert_eq!(index.content_checksum, pack_dev.checksum);

        let out_rel = root.join("out-release");
        let report_rel = build_and_write(&content, None, "release", &out_rel, None).expect("release build");
        assert_eq!(report_rel.checksum, report_dev.checksum);
        let pak = fs::read(out_rel.join("content.pak")).unwrap();
        let (pack_rel, blobs) = decode_pack(&pak).expect("decode pak");
        assert_eq!(pack_rel, pack_dev);
        assert_eq!(blobs.len(), 1);
        assert_eq!(blobs[0].bytes, b"synthetic-tileset-bytes");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn omitted_palette_defaults_to_zero() {
        let root = tmp_dir("palette-default");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        let room_path = content.join("rooms/0/128.json");
        let mut room: RoomSource = serde_json::from_str(&fs::read_to_string(&room_path).unwrap()).unwrap();
        room.base_palette = 2;
        room.layout.rows = vec![vec!["160"; 32].join(" "); 30];
        write_json_file(&room_path, &room).unwrap();
        let out = root.join("out");
        build_and_write(&content, None, "dev", &out, None).expect("build");
        let pack = ContentPack::from_json(&fs::read_to_string(out.join("dev/content.json")).unwrap()).unwrap();
        let room = pack.room(RoomKey::new(game_core::AreaId::from_raw(0), 128)).unwrap();
        assert_eq!(room.base_palette, 2);
        assert!(room.tiles.iter().all(|tile| tile.palette == 0));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn synthetic_build_is_deterministic() {
        let root = tmp_dir("determinism");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        let a = root.join("a");
        let b = root.join("b");
        build_and_write(&content, None, "release", &a, None).unwrap();
        build_and_write(&content, None, "release", &b, None).unwrap();
        assert_eq!(
            fs::read(a.join("content.pak")).unwrap(),
            fs::read(b.join("content.pak")).unwrap()
        );
        assert_eq!(
            fs::read(a.join("report.json")).unwrap(),
            fs::read(b.join("report.json")).unwrap()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn synthetic_build_rejects_bad_source() {
        let root = tmp_dir("bad");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        // 1) 资产路径逃逸
        let mut manifest: ContentManifest =
            serde_json::from_str(&fs::read_to_string(content.join("manifest.json")).unwrap()).unwrap();
        manifest.assets[0].path = "../escape.bin".to_string();
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(err.contains("非法分量"), "unexpected: {err}");
        manifest.assets[0].path = "assets/tiles.bin".to_string();
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        // 2) 缺失 tile 元数据
        let room_path = content.join("rooms/0/128.json");
        let mut room: RoomSource = serde_json::from_str(&fs::read_to_string(&room_path).unwrap()).unwrap();
        room.layout.rows[0] = "160:0 99:0".to_string() + &" 0:0".repeat(30);
        write_json_file(&room_path, &room).unwrap();
        let err = build_and_write(&content, None, "dev", &root.join("out"), None).unwrap_err();
        assert!(err.contains("不在 tileset"), "unexpected: {err}");
        let _ = fs::remove_dir_all(&root);
    }

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            let data = vec![255u8; (width * height * 4) as usize];
            writer.write_image_data(&data).unwrap();
        }
        out
    }

    #[test]
    fn project_png_assets_validate_header_and_tile_alignment() {
        let root = tmp_dir("png-assets");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        let mut manifest: ContentManifest =
            serde_json::from_str(&fs::read_to_string(content.join("manifest.json")).unwrap()).unwrap();
        fs::write(content.join("assets/ok.png"), png_bytes(8, 8)).unwrap();
        fs::write(content.join("assets/banner.png"), png_bytes(7, 8)).unwrap();
        manifest.assets.push(AssetDeclaration {
            id: 1001,
            name: "project.tileset.1001".to_string(),
            kind: AssetKind::Tileset,
            path: "assets/ok.png".to_string(),
            source: Some("test".to_string()),
            license: Some("CC0".to_string()),
            attribution: None,
        });
        manifest.assets.push(AssetDeclaration {
            id: 1002,
            name: "project.image.1002".to_string(),
            kind: AssetKind::Image,
            path: "assets/banner.png".to_string(),
            source: Some("test".to_string()),
            license: Some("CC0".to_string()),
            attribution: None,
        });
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let out = root.join("out");
        let report = build_and_write(&content, None, "dev", &out, None).expect("PNG 项目资产应通过");
        assert_eq!(report.assets_project, 3);

        // 非 PNG 字节伪装 .png：拒绝
        fs::write(content.join("assets/banner.png"), b"not-a-png").unwrap();
        let err = build_and_write(&content, None, "dev", &out, None).unwrap_err();
        assert!(err.contains("不是有效 PNG"), "unexpected: {err}");
        fs::write(content.join("assets/banner.png"), png_bytes(7, 8)).unwrap();

        // Tileset PNG 宽高不是 8 的倍数：拒绝
        fs::write(content.join("assets/ok.png"), png_bytes(7, 8)).unwrap();
        let err = build_and_write(&content, None, "dev", &out, None).unwrap_err();
        assert!(err.contains("8 的倍数"), "unexpected: {err}");

        // PNG 宽高为 0：拒绝
        let mut zero = png_bytes(8, 8);
        zero[16..20].copy_from_slice(&0u32.to_be_bytes());
        fs::write(content.join("assets/ok.png"), zero).unwrap();
        let err = build_and_write(&content, None, "dev", &out, None).unwrap_err();
        assert!(err.contains("宽高不能为 0"), "unexpected: {err}");

        // SpritePage 宽高不是 8 的倍数：拒绝；8×8 通过
        fs::write(content.join("assets/ok.png"), png_bytes(8, 8)).unwrap();
        fs::write(content.join("assets/sprite.png"), png_bytes(7, 8)).unwrap();
        manifest.assets.push(AssetDeclaration {
            id: 1003,
            name: "project.sprites.1003".to_string(),
            kind: AssetKind::SpritePage,
            path: "assets/sprite.png".to_string(),
            source: Some("test".to_string()),
            license: Some("CC0".to_string()),
            attribution: None,
        });
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let err = build_and_write(&content, None, "dev", &out, None).unwrap_err();
        assert!(err.contains("8 的倍数"), "unexpected: {err}");
        fs::write(content.join("assets/sprite.png"), png_bytes(8, 8)).unwrap();
        let report = build_and_write(&content, None, "dev", &out, None).expect("8×8 SpritePage 应通过");
        assert_eq!(report.assets_project, 4);

        // 非 .png 扩展名但带 PNG 签名的 Image 资产也走校验并通过
        fs::write(content.join("assets/raw.bin"), png_bytes(5, 8)).unwrap();
        manifest.assets.push(AssetDeclaration {
            id: 1004,
            name: "project.image.1004".to_string(),
            kind: AssetKind::Image,
            path: "assets/raw.bin".to_string(),
            source: Some("test".to_string()),
            license: Some("CC0".to_string()),
            attribution: None,
        });
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        build_and_write(&content, None, "dev", &out, None).expect("带 PNG 签名的非 .png Image 应通过");

        // 非 .png 扩展名但带 PNG 签名的无效 Tileset PNG 仍必须走校验并失败
        // （若删除 bytes.starts_with(PNG_SIGNATURE) 条件，此用例会误通过）
        fs::write(content.join("assets/bad.bin"), png_bytes(7, 8)).unwrap();
        manifest.assets.push(AssetDeclaration {
            id: 1005,
            name: "project.tileset.1005".to_string(),
            kind: AssetKind::Tileset,
            path: "assets/bad.bin".to_string(),
            source: Some("test".to_string()),
            license: Some("CC0".to_string()),
            attribution: None,
        });
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let err = build_and_write(&content, None, "dev", &out, None).unwrap_err();
        assert!(err.contains("8 的倍数"), "unexpected: {err}");

        // 直接校验畸形头部：短字节、IHDR 长度/类型错误、高度 0
        assert!(validate_project_png(1001, AssetKind::Tileset, b"short")
            .unwrap_err()
            .contains("不是有效 PNG"));
        // 长度 ≥ 24 但签名错误：证明签名比较本身有效，而不只命中长度检查
        let mut bad_signature = png_bytes(8, 8);
        bad_signature[..8].copy_from_slice(b"NOTPNG!!");
        assert!(validate_project_png(1001, AssetKind::Tileset, &bad_signature)
            .unwrap_err()
            .contains("不是有效 PNG（签名或长度不符）"));
        let mut bad_ihdr_len = png_bytes(8, 8);
        bad_ihdr_len[8..12].copy_from_slice(&12u32.to_be_bytes());
        assert!(validate_project_png(1001, AssetKind::Tileset, &bad_ihdr_len)
            .unwrap_err()
            .contains("IHDR"));
        let mut bad_ihdr_type = png_bytes(8, 8);
        bad_ihdr_type[12..16].copy_from_slice(b"IDAT");
        assert!(validate_project_png(1001, AssetKind::Tileset, &bad_ihdr_type)
            .unwrap_err()
            .contains("IHDR"));
        let mut zero_height = png_bytes(8, 8);
        zero_height[20..24].copy_from_slice(&0u32.to_be_bytes());
        assert!(validate_project_png(1001, AssetKind::Tileset, &zero_height)
            .unwrap_err()
            .contains("宽高不能为 0"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn seed_fallback_and_author_override() {
        let root = tmp_dir("seedmerge");
        let content = root.join("content");
        make_author_fixture(&content).unwrap();
        // 构造一个最小 seed：房间 9（未被作者覆盖，走 seed fallback）+ 房间 128（被作者覆盖）。
        // 作者内容有房间 128 与 map/area，保证能通过 validate。
        let seed_room = |index: u8| RoomSource {
            key: RoomKey::new(game_core::AreaId::from_raw(0), index),
            width_tiles: 32,
            height_tiles: 30,
            base_palette: 0,
            tileset: Some(0),
            room_type: game_core::content::RoomType::Normal,
            music: None,
            effect: None,
            layout: LayoutSource {
                rows: vec!["0:0 ".to_string() + &vec!["0:0"; 31].join(" "); 30],
                cell_overrides: Vec::new(),
            },
            objects: Vec::new(),
            modern_objects: Vec::new(),
        };
        let seed_bundle = SourceBundle {
            manifest: ContentManifest {
                schema_version: CONTENT_SCHEMA_VERSION,
                name: "nes-seed".to_string(),
                assets: Vec::new(),
                seed: Some(true),
                seed_provenance: Some(SeedProvenance {
                    rom_sha256: "11".repeat(32),
                    converter: "test".to_string(),
                }),
            },
            rooms: vec![seed_room(9), seed_room(128)],
            maps: Vec::new(),
            areas: Vec::new(),
            tilesets: vec![TilesetSource {
                id: 0,
                name: "nes.tileset.0".to_string(),
                source: TilesetSourceKind::Nes,
                tiles: BTreeMap::from([(
                    0u16,
                    TileMeta {
                        passable: false,
                        collision_type: None,
                        behavior_type: None,
                    },
                )]),
            }],
            frames: Vec::new(),
        };
        let seed_path = root.join("seed").join("content.json");
        source::write_seed_dir(&root.join("seed"), &seed_bundle).unwrap();
        let out = root.join("out");
        let report = build_and_write(&content, Some(&seed_path), "dev", &out, None).expect("build with seed");
        assert_eq!(report.rooms_from_seed, 1);
        assert_eq!(report.rooms_from_content, 1);
        assert_eq!(report.rooms_total, 2);
        assert_eq!(report.tilesets_from_seed, 1);
        assert!(report.overridden.contains(&"room:0:128".to_string()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn import_nes_seed_matches_convert_when_assets_ready() {
        if !assets::ensure_ready() {
            eprintln!("skip: assets/metroid.pack not present");
            return;
        }
        let root = tmp_dir("import");
        let seed_dir = root.join("seed");
        let summary = export_seed(NES_ROM_SHA256, &seed_dir).expect("export seed");
        assert_eq!(summary.rooms, 193);
        let first = fs::read(seed_dir.join("content.json")).unwrap();
        export_seed(NES_ROM_SHA256, &seed_dir).expect("export seed 2");
        let second = fs::read(seed_dir.join("content.json")).unwrap();
        assert_eq!(first, second, "seed 导出必须字节确定性");

        let content = root.join("content");
        fs::create_dir_all(&content).unwrap();
        let manifest = ContentManifest {
            schema_version: CONTENT_SCHEMA_VERSION,
            name: "seed-only".to_string(),
            assets: Vec::new(),
            seed: None,
            seed_provenance: None,
        };
        write_json_file(&content.join("manifest.json"), &manifest).unwrap();
        let out = root.join("out");
        let report = build_and_write(
            &content,
            Some(&seed_dir.join("content.json")),
            "release",
            &out,
            Some(NES_ROM_SHA256),
        )
        .expect("build from seed");
        assert_eq!(report.rooms_total, 193);
        assert_eq!(report.instances, 2278);
        assert_eq!(report.out_of_range_cells.get(&1), Some(&1));
        assert_eq!(report.out_of_range_cells.get(&2), Some(&50));
        assert_eq!(report.out_of_range_cells.get(&3), Some(&210));
        assert_eq!(report.out_of_range_cells.get(&4), Some(&16));
        assert_eq!(report.legacy_quirks, 2);
        let (pack, _blobs) = decode_pack(&fs::read(out.join("content.pak")).unwrap()).expect("decode");
        let (converted, _conv_report) = convert_from_assets().expect("convert");
        assert_eq!(pack, converted, "seed 往返构建必须与 convert 输出一致");
        let _ = fs::remove_dir_all(&root);
    }
}
