//! 内容源模型（Task 4.5）：作者内容目录 `data/content/` 与 seed 单文件 bundle。
//!
//! 作者内容目录是项目自有内容的唯一作者源（JSON；dev/release 构建输入）；NES 转换
//! 结果只生成 seed 到 `target/seed/`（不入库），构建时按 key 做文件级 fallback。
//! 本模块只做源数据解析、`schema_version` 常量校验与合并；房间图派生在 `graph`，
//! `ContentPack` 不变量校验在 `game_core::content::ContentPack::validate`。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use game_core::content::{
    AreaDefinition, CellSpecials, FrameTable, ModernObject, RoomObject, RoomType, CONTENT_SCHEMA_VERSION,
};
use game_core::RoomKey;
use game_core::{AreaId, MusicId};

/// 房间源默认宽（8px tile 数）。
pub const DEFAULT_ROOM_WIDTH: u16 = 32;
/// 房间源默认高（8px tile 数）。
pub const DEFAULT_ROOM_HEIGHT: u16 = 30;
/// 地图源默认边长。
pub const DEFAULT_MAP_SIDE: u8 = 32;

/// 来源标记（用于报告与覆盖判定）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// 作者内容 `data/content/`。
    Content,
    /// NES 转换 seed（`target/seed/`）。
    Seed,
}

impl Origin {
    /// 序列化用的短名。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::Seed => "seed",
        }
    }
}

/// 作者内容清单（`data/content/manifest.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentManifest {
    /// 内容 schema 版本（必须等于 `CONTENT_SCHEMA_VERSION`）。
    pub schema_version: u32,
    /// 内容包名（报告用）。
    pub name: String,
    /// 项目自有资产声明（`data/content/` 相对路径；license/source 必填）。
    #[serde(default)]
    pub assets: Vec<AssetDeclaration>,
    /// 仅 seed bundle 可写：`true` 标记由 `import-nes` 生成。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<bool>,
    /// 仅 seed bundle 可写：NES 转换来源。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed_provenance: Option<SeedProvenance>,
}

/// seed bundle 的 NES 来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedProvenance {
    /// 生成房间/地图 seed 的 ROM sha256。
    pub rom_sha256: String,
    /// 生成工具/版本说明。
    pub converter: String,
}

/// 项目自有资产声明（`manifest.json` `assets[]`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetDeclaration {
    /// 全局资产 id（项目资产必须 ≥1000）。
    pub id: u16,
    /// 稳定资产名。
    pub name: String,
    /// 资产类别。
    pub kind: game_core::content::AssetKind,
    /// `data/content/` 相对路径。
    pub path: String,
    /// 来源说明（必填）。
    #[serde(default)]
    pub source: Option<String>,
    /// 许可（必填）。
    #[serde(default)]
    pub license: Option<String>,
    /// 署名/归属（可选）。
    #[serde(default)]
    pub attribution: Option<String>,
}

/// 房间源布局（`rows` 每行 32 个 `tileId[:palette]` token；palette 省略时取 `base_palette`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutSource {
    /// 行文本列表（`height_tiles` 行）。
    pub rows: Vec<String>,
    /// 逐 tile 覆写（passable 覆盖 tileset 元数据，可选 collision/behavior）。
    #[serde(default)]
    pub cell_overrides: Vec<CellOverride>,
}

/// 单 tile 覆写。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellOverride {
    /// tile 列（0..width_tiles）。
    pub x: u16,
    /// tile 行（0..height_tiles）。
    pub y: u16,
    /// 该 tile 的权威 passable 值（覆盖 tileset 元数据）。
    pub passable: bool,
    /// 碰撞类型（覆盖 tileset 元数据）。
    #[serde(default)]
    pub collision_type: Option<u8>,
    /// 行为类型（覆盖 tileset 元数据）。
    #[serde(default)]
    pub behavior_type: Option<u8>,
}

/// 房间源（`rooms/<area>/<index>.json` 文件级单位）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomSource {
    /// 房间身份。
    pub key: RoomKey,
    /// 房间宽（8px tile 数，默认 32）。
    #[serde(default = "default_room_width")]
    pub width_tiles: u16,
    /// 房间高（8px tile 数，默认 30）。
    #[serde(default = "default_room_height")]
    pub height_tiles: u16,
    /// 房间基础调色板索引。
    #[serde(default)]
    pub base_palette: u8,
    /// tileset 资产 id（`ContentPack.assets` 全局 id）。
    #[serde(default)]
    pub tileset: Option<u16>,
    /// 房间类型（显式 authored；不推导）。
    #[serde(default = "default_room_type")]
    pub room_type: RoomType,
    /// 音乐（可选）。
    #[serde(default)]
    pub music: Option<MusicId>,
    /// 环境效果（可选）。
    #[serde(default)]
    pub effect: Option<u8>,
    /// tile 布局。
    pub layout: LayoutSource,
    /// 房间流对象段记录（保持出现顺序）。
    #[serde(default)]
    pub objects: Vec<RoomObject>,
    /// 现代交互对象（schema v2）。
    #[serde(default)]
    pub modern_objects: Vec<ModernObject>,
}

fn default_room_width() -> u16 {
    DEFAULT_ROOM_WIDTH
}

fn default_room_height() -> u16 {
    DEFAULT_ROOM_HEIGHT
}

fn default_room_type() -> RoomType {
    RoomType::Normal
}

fn default_map_side() -> u8 {
    DEFAULT_MAP_SIDE
}

/// 地图源中的非空格（实例或 raw-only 二者之一）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapCellSource {
    /// 地图格横坐标。
    pub map_x: u8,
    /// 地图格纵坐标。
    pub map_y: u8,
    /// 房间引用。
    pub room: RoomKey,
    /// 该格特项。
    #[serde(default)]
    pub specials: CellSpecials,
}

/// 地图源中的 raw-only 格（保留越界房号，不建实例）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawOnlyCellSource {
    /// 地图格横坐标。
    pub map_x: u8,
    /// 地图格纵坐标。
    pub map_y: u8,
    /// 原始房号字节（非 255）。
    pub raw_room_number: u8,
}

/// 地图源（`maps/<area>.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapSource {
    /// 所属区域。
    pub area: AreaId,
    /// 列数。
    #[serde(default = "default_map_side")]
    pub width: u8,
    /// 行数。
    #[serde(default = "default_map_side")]
    pub height: u8,
    /// 有实例的格。
    #[serde(default)]
    pub cells: Vec<MapCellSource>,
    /// 保留 raw 的格（不建实例）。
    #[serde(default)]
    pub raw_only_cells: Vec<RawOnlyCellSource>,
}

/// tileset 元数据来源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TilesetSourceKind {
    /// NES 固定 tileset（仅 seed bundle 合法）。
    Nes,
    /// 项目 tileset（id ≥1000；可选 path 说明对应图片）。
    Project {
        /// 可选图片路径（相对 `data/content/`）。
        #[serde(default)]
        path: Option<String>,
    },
}

/// 单 tile 元的 tileset 元数据。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileMeta {
    /// 该 tile 的 passable 默认值（布局 token 无覆写时使用）。
    pub passable: bool,
    /// 碰撞类型（可选）。
    #[serde(default)]
    pub collision_type: Option<u8>,
    /// 行为类型（可选）。
    #[serde(default)]
    pub behavior_type: Option<u8>,
}

/// tileset 源（`tilesets/<id>.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TilesetSource {
    /// tileset 资产 id（`ContentPack.assets` 全局 id）。
    pub id: u16,
    /// 稳定名。
    pub name: String,
    /// 来源类别。
    pub source: TilesetSourceKind,
    /// tile id → 元数据（JSON 对象键为十进制字符串）。
    pub tiles: BTreeMap<u16, TileMeta>,
}

/// 完整内容源 bundle（seed 单文件或作者目录聚合）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceBundle {
    /// 清单。
    pub manifest: ContentManifest,
    /// 房间定义。
    #[serde(default)]
    pub rooms: Vec<RoomSource>,
    /// 地图网格。
    #[serde(default)]
    pub maps: Vec<MapSource>,
    /// 区域定义。
    #[serde(default)]
    pub areas: Vec<AreaDefinition>,
    /// tileset 元数据。
    #[serde(default)]
    pub tilesets: Vec<TilesetSource>,
    /// 帧表。
    #[serde(default)]
    pub frames: Vec<FrameTable>,
}

/// 合并后的各概念来源表。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeOrigins {
    /// 房间来源。
    pub rooms: BTreeMap<RoomKey, Origin>,
    /// 地图来源。
    pub maps: BTreeMap<AreaId, Origin>,
    /// 区域来源。
    pub areas: BTreeMap<AreaId, Origin>,
    /// tileset 来源。
    pub tilesets: BTreeMap<u16, Origin>,
    /// 帧表来源。
    pub frames: BTreeMap<String, Origin>,
}

/// 合并计数摘要。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeCounts {
    /// 最终来自作者内容的房间数。
    pub rooms_content: usize,
    /// 最终来自 seed 的房间数。
    pub rooms_seed: usize,
    /// 最终来自作者内容的地图数。
    pub maps_content: usize,
    /// 最终来自 seed 的地图数。
    pub maps_seed: usize,
    /// 最终来自作者内容的区域数。
    pub areas_content: usize,
    /// 最终来自 seed 的区域数。
    pub areas_seed: usize,
    /// 最终来自作者内容的 tileset 元数据数。
    pub tilesets_content: usize,
    /// 最终来自 seed 的 tileset 元数据数。
    pub tilesets_seed: usize,
    /// 最终来自作者内容的帧表数。
    pub frames_content: usize,
    /// 最终来自 seed 的帧表数。
    pub frames_seed: usize,
}

/// 合并后的内容源（有确定性顺序）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedContent {
    /// 作者内容目录（项目资产路径基准）。
    pub content_dir: PathBuf,
    /// 作者清单。
    pub manifest: ContentManifest,
    /// seed 的 NES 来源（无 seed 时为 None）。
    pub seed_provenance: Option<SeedProvenance>,
    /// 房间源（按 key 排序）。
    pub rooms: Vec<RoomSource>,
    /// 地图源（按区域排序）。
    pub maps: Vec<MapSource>,
    /// 区域定义（按区域排序）。
    pub areas: Vec<AreaDefinition>,
    /// tileset 源（按 id 排序）。
    pub tilesets: Vec<TilesetSource>,
    /// 帧表（按表名排序）。
    pub frames: Vec<FrameTable>,
    /// 各概念来源表。
    pub origins: MergeOrigins,
    /// 作者覆盖掉的 seed 条目（`category:key` 形式，确定性排序）。
    pub overridden: Vec<String>,
    /// 合并计数。
    pub counts: MergeCounts,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} 不是合法内容 JSON：{e}", path.display()))
}

fn json_files_in(dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("读目录 {} 失败：{e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("读目录项失败 {}：{e}", dir.display()))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn json_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| format!("读目录 {} 失败：{e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("读目录项失败 {}：{e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            json_files_recursive(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
            out.push(path);
        }
    }
    Ok(())
}

/// 校验作者清单：禁止 seed 标记/来源，资产声明字段完整。
pub fn validate_author_manifest(manifest: &ContentManifest) -> Result<(), String> {
    if manifest.schema_version != CONTENT_SCHEMA_VERSION {
        return Err(format!(
            "manifest schema_version={} != {}",
            manifest.schema_version, CONTENT_SCHEMA_VERSION
        ));
    }
    if manifest.seed.is_some() || manifest.seed_provenance.is_some() {
        return Err(
            "作者内容 manifest 禁止 seed/seed_provenance 字段（seed bundle 只能由 import-nes 生成到 target/seed/）"
                .to_string(),
        );
    }
    if manifest.name.trim().is_empty() {
        return Err("manifest name 不能为空".to_string());
    }
    let mut ids = BTreeSet::new();
    for asset in &manifest.assets {
        if !ids.insert(asset.id) {
            return Err(format!("manifest assets 有重复 id {}", asset.id));
        }
        if asset.id < 1000 {
            return Err(format!("项目资产 id {} 必须 ≥1000", asset.id));
        }
        if asset.name.trim().is_empty() {
            return Err(format!("资产 {} 缺 name", asset.id));
        }
        if asset.path.trim().is_empty() {
            return Err(format!("资产 {} 缺 path", asset.id));
        }
        if asset.source.as_deref().is_none_or(str::is_empty) {
            return Err(format!("资产 {} 缺 source", asset.id));
        }
        if asset.license.as_deref().is_none_or(str::is_empty) {
            return Err(format!("资产 {} 缺 license", asset.id));
        }
    }
    Ok(())
}

/// 校验 seed 清单。
pub fn validate_seed_manifest(manifest: &ContentManifest) -> Result<(), String> {
    if manifest.schema_version != CONTENT_SCHEMA_VERSION {
        return Err(format!(
            "seed manifest schema_version={} != {}",
            manifest.schema_version, CONTENT_SCHEMA_VERSION
        ));
    }
    if manifest.seed_provenance.is_none() {
        return Err("seed bundle 缺少 manifest.seed_provenance".to_string());
    }
    if !manifest.assets.is_empty() {
        return Err("seed bundle 的 manifest.assets 必须为空（项目资产只来自作者 manifest）".to_string());
    }
    Ok(())
}

/// 加载作者内容目录 `data/content/`（manifest + 各子目录 JSON）。
pub fn load_author_dir(dir: &Path) -> Result<SourceBundle, String> {
    let manifest: ContentManifest = read_json(&dir.join("manifest.json"))?;
    validate_author_manifest(&manifest)?;

    let mut room_files = Vec::new();
    json_files_recursive(&dir.join("rooms"), &mut room_files)?;
    let rooms = room_files
        .iter()
        .map(|p| read_json::<RoomSource>(p))
        .collect::<Result<Vec<_>, _>>()?;

    let maps = json_files_in(&dir.join("maps"))?
        .iter()
        .map(|p| read_json::<MapSource>(p))
        .collect::<Result<Vec<_>, _>>()?;
    let areas = json_files_in(&dir.join("areas"))?
        .iter()
        .map(|p| read_json::<AreaDefinition>(p))
        .collect::<Result<Vec<_>, _>>()?;
    let tilesets = json_files_in(&dir.join("tilesets"))?
        .iter()
        .map(|p| read_json::<TilesetSource>(p))
        .collect::<Result<Vec<_>, _>>()?;
    let frames = json_files_in(&dir.join("frames"))?
        .iter()
        .map(|p| read_json::<FrameTable>(p))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(SourceBundle {
        manifest,
        rooms,
        maps,
        areas,
        tilesets,
        frames,
    })
}

/// 加载 seed bundle 单文件（`target/seed/content.json`）。
pub fn load_seed_file(path: &Path) -> Result<SourceBundle, String> {
    let bundle: SourceBundle = read_json(path)?;
    validate_seed_manifest(&bundle.manifest)?;
    Ok(bundle)
}

fn merge_keyed<K: Ord + Clone, V>(
    label: &str,
    seed: Option<Vec<(K, V)>>,
    author: Vec<(K, V)>,
    describe: impl Fn(&K) -> String,
) -> Result<(Vec<(K, V, Origin)>, Vec<String>), String> {
    let mut merged: BTreeMap<K, (V, Origin)> = BTreeMap::new();
    if let Some(items) = seed {
        for (key, value) in items {
            merged.insert(key, (value, Origin::Seed));
        }
    }
    let mut author_keys = BTreeSet::new();
    let mut overridden = Vec::new();
    for (key, value) in author {
        if !author_keys.insert(key.clone()) {
            return Err(format!("{label} 作者内容有重复 key：{}", describe(&key)));
        }
        if merged.contains_key(&key) {
            overridden.push(format!("{label}:{}", describe(&key)));
        }
        merged.insert(key, (value, Origin::Content));
    }
    let out = merged.into_iter().map(|(k, (v, o))| (k, v, o)).collect();
    Ok((out, overridden))
}

/// 合并作者内容与可选 seed（文件级 fallback：同 key 作者覆盖 seed）。
pub fn merge(author: SourceBundle, seed: Option<SourceBundle>, content_dir: &Path) -> Result<MergedContent, String> {
    validate_author_manifest(&author.manifest)?;
    if let Some(seed_bundle) = &seed {
        validate_seed_manifest(&seed_bundle.manifest)?;
    }

    let seed_rooms = seed
        .as_ref()
        .map(|b| b.rooms.iter().map(|r| (r.key, r.clone())).collect::<Vec<_>>());
    let seed_maps = seed
        .as_ref()
        .map(|b| b.maps.iter().map(|m| (m.area, m.clone())).collect::<Vec<_>>());
    let seed_areas = seed
        .as_ref()
        .map(|b| b.areas.iter().map(|a| (a.area, a.clone())).collect::<Vec<_>>());
    let seed_tilesets = seed
        .as_ref()
        .map(|b| b.tilesets.iter().map(|t| (t.id, t.clone())).collect::<Vec<_>>());
    let seed_frames = seed
        .as_ref()
        .map(|b| b.frames.iter().map(|f| (f.name.clone(), f.clone())).collect::<Vec<_>>());

    let (rooms, mut overridden) = merge_keyed(
        "room",
        seed_rooms,
        author.rooms.iter().map(|r| (r.key, r.clone())).collect(),
        |k| format!("{:?}:{}", k.area.raw(), k.index),
    )?;
    let (maps, o) = merge_keyed(
        "map",
        seed_maps,
        author.maps.iter().map(|m| (m.area, m.clone())).collect(),
        |k| format!("{}", k.raw()),
    )?;
    overridden.extend(o);
    let (areas, o) = merge_keyed(
        "area",
        seed_areas,
        author.areas.iter().map(|a| (a.area, a.clone())).collect(),
        |k| format!("{}", k.raw()),
    )?;
    overridden.extend(o);
    let (tilesets, o) = merge_keyed(
        "tileset",
        seed_tilesets,
        author.tilesets.iter().map(|t| (t.id, t.clone())).collect(),
        |k| k.to_string(),
    )?;
    overridden.extend(o);
    let (frames, o) = merge_keyed(
        "frames",
        seed_frames,
        author.frames.iter().map(|f| (f.name.clone(), f.clone())).collect(),
        |k| k.clone(),
    )?;
    overridden.extend(o);
    overridden.sort();

    let mut origins = MergeOrigins::default();
    let mut counts = MergeCounts::default();
    for (k, _, o) in &rooms {
        origins.rooms.insert(*k, *o);
        match o {
            Origin::Content => counts.rooms_content += 1,
            Origin::Seed => counts.rooms_seed += 1,
        }
    }
    for (k, _, o) in &maps {
        origins.maps.insert(*k, *o);
        match o {
            Origin::Content => counts.maps_content += 1,
            Origin::Seed => counts.maps_seed += 1,
        }
    }
    for (k, _, o) in &areas {
        origins.areas.insert(*k, *o);
        match o {
            Origin::Content => counts.areas_content += 1,
            Origin::Seed => counts.areas_seed += 1,
        }
    }
    for (k, _, o) in &tilesets {
        origins.tilesets.insert(*k, *o);
        match o {
            Origin::Content => counts.tilesets_content += 1,
            Origin::Seed => counts.tilesets_seed += 1,
        }
    }
    for (k, _, o) in &frames {
        origins.frames.insert(k.clone(), *o);
        match o {
            Origin::Content => counts.frames_content += 1,
            Origin::Seed => counts.frames_seed += 1,
        }
    }

    Ok(MergedContent {
        content_dir: content_dir.to_path_buf(),
        manifest: author.manifest,
        seed_provenance: seed.as_ref().and_then(|b| b.manifest.seed_provenance.clone()),
        rooms: rooms.into_iter().map(|(_, v, _)| v).collect(),
        maps: maps.into_iter().map(|(_, v, _)| v).collect(),
        areas: areas.into_iter().map(|(_, v, _)| v).collect(),
        tilesets: tilesets.into_iter().map(|(_, v, _)| v).collect(),
        frames: frames.into_iter().map(|(_, v, _)| v).collect(),
        origins,
        overridden,
        counts,
    })
}

fn sanitize_name(name: &str, what: &str) -> Result<String, String> {
    if name.is_empty()
        || name
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
    {
        return Err(format!(
            "{what} 名称 {name:?} 只能含 ASCII 字母数字/_/-，以便作为文件名"
        ));
    }
    Ok(name.to_string())
}

fn write_json_file<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(value).map_err(|e| format!("序列化失败：{e}"))?;
    text.push('\n');
    fs::write(path, text).map_err(|e| format!("写 {} 失败：{e}", path.display()))
}

/// 写出 seed：`content.json`（单文件 bundle）+ 目录树（manifest/rooms/maps/areas/tilesets/frames）。
/// 输出字节确定性：排序稳定 + 固定 pretty 格式 + 末尾换行。
pub fn write_seed_dir(out_dir: &Path, bundle: &SourceBundle) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("建目录 {} 失败：{e}", out_dir.display()))?;
    write_json_file(&out_dir.join("content.json"), bundle)?;
    write_json_file(&out_dir.join("manifest.json"), &bundle.manifest)?;
    let mut rooms: Vec<&RoomSource> = bundle.rooms.iter().collect();
    rooms.sort_by_key(|r| (r.key.area, r.key.index));
    for room in rooms {
        write_json_file(
            &out_dir
                .join("rooms")
                .join(room.key.area.raw().to_string())
                .join(format!("{:03}.json", room.key.index)),
            room,
        )?;
    }
    let mut maps: Vec<&MapSource> = bundle.maps.iter().collect();
    maps.sort_by_key(|m| m.area);
    for map in maps {
        write_json_file(&out_dir.join("maps").join(format!("{}.json", map.area.raw())), map)?;
    }
    let mut areas: Vec<&AreaDefinition> = bundle.areas.iter().collect();
    areas.sort_by_key(|a| a.area);
    for area in areas {
        write_json_file(&out_dir.join("areas").join(format!("{}.json", area.area.raw())), area)?;
    }
    let mut tilesets: Vec<&TilesetSource> = bundle.tilesets.iter().collect();
    tilesets.sort_by_key(|t| t.id);
    for tileset in tilesets {
        write_json_file(&out_dir.join("tilesets").join(format!("{}.json", tileset.id)), tileset)?;
    }
    let mut frames: Vec<&FrameTable> = bundle.frames.iter().collect();
    frames.sort_by_key(|f| f.name.clone());
    for frame in frames {
        let name = sanitize_name(&frame.name, "frame table")?;
        write_json_file(&out_dir.join("frames").join(format!("{name}.json")), frame)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::content::{AreaMapGrid, CellSpecials, ContentPack, Frame, RoomDefinition, TileCell};
    use std::collections::BTreeMap;

    fn manifest(seed: bool) -> ContentManifest {
        ContentManifest {
            schema_version: CONTENT_SCHEMA_VERSION,
            name: "test".to_string(),
            assets: Vec::new(),
            seed: seed.then_some(true),
            seed_provenance: seed.then(|| SeedProvenance {
                rom_sha256: "11".repeat(32),
                converter: "test".to_string(),
            }),
        }
    }

    fn room(area: u8, index: u8, tile: u16) -> RoomSource {
        RoomSource {
            key: RoomKey::new(AreaId::from_raw(area), index),
            width_tiles: 32,
            height_tiles: 30,
            base_palette: 0,
            tileset: Some(1000),
            room_type: RoomType::Normal,
            music: None,
            effect: None,
            layout: LayoutSource {
                rows: vec![format!("{tile}:0 0:0"); 30],
                cell_overrides: Vec::new(),
            },
            objects: Vec::new(),
            modern_objects: Vec::new(),
        }
    }

    fn map(area: u8) -> MapSource {
        MapSource {
            area: AreaId::from_raw(area),
            width: 32,
            height: 32,
            cells: vec![MapCellSource {
                map_x: 1,
                map_y: 2,
                room: RoomKey::new(AreaId::from_raw(area), 9),
                specials: CellSpecials::default(),
            }],
            raw_only_cells: vec![RawOnlyCellSource {
                map_x: 3,
                map_y: 4,
                raw_room_number: 200,
            }],
        }
    }

    fn area(area: u8) -> AreaDefinition {
        AreaDefinition {
            area: AreaId::from_raw(area),
            name: "Test".to_string(),
            start_cell: (1, 2),
            start_room: RoomKey::new(AreaId::from_raw(area), 9),
            music_flag: 0,
            enemy_damage: 0,
            item_rooms: [0; 7],
            samus_y: 0,
        }
    }

    fn tileset(id: u16) -> TilesetSource {
        TilesetSource {
            id,
            name: "proj.tiles.1000".to_string(),
            source: TilesetSourceKind::Project { path: None },
            tiles: BTreeMap::from([
                (
                    0,
                    TileMeta {
                        passable: false,
                        collision_type: None,
                        behavior_type: None,
                    },
                ),
                (
                    160,
                    TileMeta {
                        passable: true,
                        collision_type: None,
                        behavior_type: None,
                    },
                ),
            ]),
        }
    }

    fn bundle(seed: bool, tile: u16) -> SourceBundle {
        SourceBundle {
            manifest: manifest(seed),
            rooms: vec![room(0, 9, tile)],
            maps: vec![map(0)],
            areas: vec![area(0)],
            tilesets: vec![tileset(1000)],
            frames: vec![FrameTable {
                name: "modern".to_string(),
                frames: vec![Frame {
                    name: "idle".to_string(),
                    elements: Vec::new(),
                    bbox: None,
                }],
            }],
        }
    }

    #[test]
    fn merge_uses_seed_fallback_and_author_override() {
        let seed = bundle(true, 160);
        let author = bundle(false, 0);
        let merged = merge(author, Some(seed), Path::new("/tmp")).expect("merge");
        assert_eq!(merged.rooms.len(), 1);
        assert_eq!(merged.rooms[0].layout.rows[0].split_whitespace().next(), Some("0:0"));
        assert_eq!(
            merged.origins.rooms[&RoomKey::new(AreaId::from_raw(0), 9)],
            Origin::Content
        );
        assert_eq!(merged.counts.maps_content, 1);
        assert_eq!(merged.counts.maps_seed, 0);
        assert!(!merged.overridden.is_empty());
    }

    #[test]
    fn merge_seed_only_keeps_seed_counts() {
        let merged = merge(
            SourceBundle {
                manifest: manifest(false),
                rooms: Vec::new(),
                maps: Vec::new(),
                areas: Vec::new(),
                tilesets: Vec::new(),
                frames: Vec::new(),
            },
            Some(bundle(true, 160)),
            Path::new("/tmp"),
        )
        .expect("merge");
        assert_eq!(merged.counts.rooms_seed, 1);
        assert_eq!(merged.counts.maps_seed, 1);
        assert_eq!(merged.counts.areas_seed, 1);
        assert_eq!(merged.counts.tilesets_seed, 1);
        assert_eq!(merged.counts.frames_seed, 1);
        assert_eq!(merged.counts.rooms_content, 0);
        assert!(merged.overridden.is_empty());
    }

    #[test]
    fn author_manifest_rejects_seed_fields() {
        let bad = SourceBundle {
            manifest: manifest(true),
            ..bundle(false, 160)
        };
        let err = merge(bad, None, Path::new("/tmp")).unwrap_err();
        assert!(err.contains("seed"), "unexpected error: {err}");
    }

    #[test]
    fn author_dir_load_and_duplicate_rejected() {
        let dir = std::env::temp_dir().join(format!("pack-tool-source-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("rooms/0")).unwrap();
        write_json_file(&dir.join("manifest.json"), &manifest(false)).unwrap();
        write_json_file(&dir.join("rooms/0/009.json"), &room(0, 9, 160)).unwrap();
        let loaded = load_author_dir(&dir).expect("load");
        assert_eq!(loaded.rooms.len(), 1);
        // 重复 key
        write_json_file(&dir.join("rooms/0/010.json"), &room(0, 9, 160)).unwrap();
        let loaded = load_author_dir(&dir).expect("load2");
        let err = merge(loaded, None, &dir).unwrap_err();
        assert!(err.contains("重复 key"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn seed_bundle_roundtrips_and_is_deterministic() {
        let dir = std::env::temp_dir().join(format!("pack-tool-seed-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let b = bundle(true, 160);
        write_seed_dir(&dir, &b).expect("write seed");
        let first = fs::read(dir.join("content.json")).unwrap();
        write_seed_dir(&dir, &b).expect("write seed 2");
        let second = fs::read(dir.join("content.json")).unwrap();
        assert_eq!(first, second);
        let loaded = load_seed_file(&dir.join("content.json")).expect("load seed");
        assert_eq!(loaded, b);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn source_bundle_json_seed_provenance_roundtrip() {
        let b = bundle(true, 160);
        let json = serde_json::to_string(&b).unwrap();
        let back: SourceBundle = serde_json::from_str(&json).unwrap();
        assert_eq!(back, b);
        let pack = ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas: Vec::new(),
            grids: Vec::new(),
            rooms: Vec::<RoomDefinition>::new(),
            graph: game_core::content::RoomGraph::default(),
            assets: Vec::new(),
            frames: Vec::new(),
            checksum: String::new(),
        };
        let _ = pack;
        let _ = AreaMapGrid::empty(AreaId::from_raw(0), 32, 32);
        let _ = TileCell::new(160, 0, true);
    }
}
