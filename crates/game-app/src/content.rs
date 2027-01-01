//! 运行时内容包加载（Task 5A）：把构建产物解码为规则内核的 `ContentPack` 并安装。
//!
//! 支持两种显式路径（不使用环境变量，遵循 no-env-hooks 纪律）：
//! - 目录：dev bundle，读取 `<dir>/content.json`（schema/checksum 校验后安装）；
//! - 文件：release `content.pak`（MDPK 编码，`decode_pack` 校验尾部 sha256/索引/blob）。
//!
//! 本模块只做 I/O 与装配；内容校验与运行时存储在 `game_core::content`。

#![forbid(unsafe_code)]

use std::fs;
use std::io;
use std::path::Path;

use std::collections::BTreeMap;

use game_core::content::runtime::install_content_pack;
use game_core::content::{AssetKind, AssetSource, ContentPack, NES_RUNTIME_PACK_ASSET_ID, PROJECT_ASSET_ID_BASE};

use crate::content_assets::{install_loaded_assets, load_dev_assets, release_assets};

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn load_dev_bundle(path: &Path) -> io::Result<(ContentPack, BTreeMap<u16, Vec<u8>>)> {
    let content_path = path.join("content.json");
    let json = fs::read_to_string(&content_path).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("读取 dev 内容包 {} 失败: {e}", content_path.display()),
        )
    })?;
    let pack = ContentPack::from_json(&json)
        .map_err(|e| invalid(format!("解析 dev 内容包 {} 失败: {e}", content_path.display())))?;
    if let Err(errors) = pack.validate() {
        return Err(invalid(format!(
            "dev 内容包 {} 校验失败: {}",
            content_path.display(),
            errors.join("; ")
        )));
    }
    if !pack.verify_checksum() {
        return Err(invalid(format!(
            "dev 内容包 {} canonical checksum 校验失败",
            content_path.display()
        )));
    }
    let assets = load_dev_assets(path, &pack)?;
    Ok((pack, assets))
}

const PNG_SIGNATURE: [u8; 8] = [137, b'P', b'N', b'G', 13, 10, 26, 10];

fn png_tile_count(bytes: &[u8]) -> Result<u32, String> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE {
        return Err("不是 PNG（签名不符或长度不足）".to_string());
    }
    let length = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if length != 13 || &bytes[12..16] != b"IHDR" {
        return Err("首块不是 13 字节 IHDR".to_string());
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return Err(format!("宽高必须非零（{width}x{height}）"));
    }
    if width % 8 != 0 || height % 8 != 0 {
        return Err(format!("宽高必须为 8 的倍数（{width}x{height}）"));
    }
    (width / 8)
        .checked_mul(height / 8)
        .ok_or_else(|| format!("瓦片数溢出（{width}x{height}）"))
}

/// 校验项目 PNG 资产的真实瓦片数：帧表元素与房间 tile 索引不得越界。
///
/// NES 资产（`GeneratedFromRom`）不受此项约束：其瓦片数由 NES CHR 语义固定。
fn validate_project_png_tiles(pack: &ContentPack, assets: &BTreeMap<u16, Vec<u8>>) -> io::Result<()> {
    let mut errors = Vec::new();
    let mut tile_counts: BTreeMap<u16, u32> = BTreeMap::new();
    let mut tile_sizes: BTreeMap<u16, (u32, u32)> = BTreeMap::new();
    for asset in &pack.assets {
        if !matches!(asset.kind, AssetKind::Tileset | AssetKind::SpritePage) {
            continue;
        }
        if !matches!(asset.source, AssetSource::ProjectFile { .. }) {
            continue;
        }
        let Some(bytes) = assets.get(&asset.id) else {
            errors.push(format!("项目资产 {} 缺少字节，无法校验瓦片数", asset.id));
            continue;
        };
        match png_tile_count(bytes) {
            Ok(count) => {
                tile_counts.insert(asset.id, count);
                let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
                let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
                tile_sizes.insert(asset.id, (width, height));
            }
            Err(err) => errors.push(format!("项目资产 {} PNG 校验失败：{err}", asset.id)),
        }
    }
    for table in &pack.frames {
        for frame in &table.frames {
            for element in &frame.elements {
                let Some(count) = tile_counts.get(&element.asset) else {
                    continue;
                };
                if u32::from(element.index) >= *count {
                    let (width, height) = tile_sizes.get(&element.asset).copied().unwrap_or((0, 0));
                    errors.push(format!(
                        "帧表 {} 帧 {} 元素 index {} 超出项目精灵页资产 {} 的瓦片数 {}（{}x{} 瓦片，{}x{} 像素）",
                        table.name,
                        frame.name,
                        element.index,
                        element.asset,
                        count,
                        width / 8,
                        height / 8,
                        width,
                        height
                    ));
                }
            }
        }
    }
    for room in &pack.rooms {
        let Some(tileset) = room.tileset else {
            continue;
        };
        let Some(count) = tile_counts.get(&tileset) else {
            continue;
        };
        for cell in &room.tiles {
            if u32::from(cell.tile_id) >= *count {
                errors.push(format!(
                    "房间 {:?} tile {} 超出项目资产 {} 的瓦片数 {}",
                    room.key, cell.tile_id, tileset, count
                ));
                break;
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(invalid(format!("项目 PNG 瓦片校验失败：{}", errors.join("; "))))
    }
}

fn load_bundle(path: &Path) -> io::Result<(ContentPack, BTreeMap<u16, Vec<u8>>)> {
    let (pack, assets) = if path.is_dir() {
        load_dev_bundle(path)?
    } else {
        let bytes =
            fs::read(path).map_err(|e| io::Error::new(e.kind(), format!("读取内容包 {} 失败: {e}", path.display())))?;
        let (pack, blobs) = game_core::content::pack_format::decode_pack(&bytes)
            .map_err(|e| invalid(format!("解码内容包 {} 失败: {e}", path.display())))?;
        let assets = release_assets(&pack, &blobs)?;
        (pack, assets)
    };
    validate_project_png_tiles(&pack, &assets)?;
    Ok((pack, assets))
}

/// 读取并校验内容包及其资产字节但不安装：目录按 dev bundle 处理，文件按 release `.pak` 处理。
pub fn load_content_bundle(path: &Path) -> io::Result<(ContentPack, BTreeMap<u16, Vec<u8>>)> {
    load_bundle(path)
}

/// 读取并校验内容包但不安装（不返回、不保留资产字节）。
///
/// dev bundle 仍会读取并校验 `assets/index.json` 与 blobs（内容包完整性的一部分）；
/// release `.pak` 解码时由 `decode_pack` 校验 index/blob 结构与本包资产字节。
pub fn load_content_pack(path: &Path) -> io::Result<ContentPack> {
    load_bundle(path).map(|(pack, _assets)| pack)
}

/// 把 ContentPack 携带的 NES 运行时资产包安装到 `game-data` 的全局包视图。
///
/// 过渡期桥接：`game-core` 仍通过 `game_data::assets::*` 读取 NES 数据表；从
/// ContentPack 的 `nes.runtime_pack` 资产安装后，这些读取不再依赖磁盘上的
/// `assets/metroid.pack`。若全局包已加载且与内容包字节不一致，明确报错而不是静默
/// 使用旧包（避免开发机资产包污染发布包内容）。
///
/// 含 NES 资产（id < [`PROJECT_ASSET_ID_BASE`]）的内容包必须携带
/// `nes.runtime_pack`；缺失时拒绝安装并给出重建命令，避免产品路径静默回退到磁盘
/// `assets/metroid.pack`。纯项目内容包（仅 id >= 1000 的项目资产）可以不带该资产。
fn install_runtime_pack_asset(pack: &ContentPack, assets: &BTreeMap<u16, Vec<u8>>) -> io::Result<()> {
    let has_nes_assets = pack.assets.iter().any(|asset| asset.id < PROJECT_ASSET_ID_BASE);
    let Some(bytes) = assets.get(&NES_RUNTIME_PACK_ASSET_ID) else {
        if has_nes_assets {
            return Err(invalid(format!(
                "内容包包含 NES 资产但缺少 nes.runtime_pack（id {NES_RUNTIME_PACK_ASSET_ID}）；请用 pack-tool 重新构建内容包：cargo run -q -p pack-tool -- build --profile dev --content <内容源目录> --seed <seed/content.json> --rom 'rom/Metroid (USA).nes' --out <输出目录> --force"
            )));
        }
        return Ok(());
    };
    if let Some(existing) = game_data::pack::current_bytes() {
        if existing != bytes.as_slice() {
            return Err(invalid(
                "已加载的 NES 运行时资产包与内容包中的 nes.runtime_pack 不一致".to_string(),
            ));
        }
        return Ok(());
    }
    game_data::pack::init_from_bytes(bytes.clone()).map_err(|e| invalid(format!("安装 NES 运行时资产包失败: {e}")))
}

/// 加载并安装运行时内容包与其全局资产字节；加载/校验失败时保持原已安装状态不变。
///
/// 安装顺序：先验证并安装内容包携带的 NES 运行时资产包（若存在）→ 安装内容包
/// （校验与运行时锁竞态失败都会在此返回，此时尚未写资产表）→ 以不会失败的写锁
/// 替换写入全局资产字节（锁中毒会恢复内部值）。运行时只在启动时单次安装，不支持
/// 并发安装/热切换；并发读者可能短暂观察到新 pack 与旧资产的中间态。
pub fn install_content_pack_from_path(path: &Path) -> io::Result<ContentPack> {
    let (pack, assets) = load_bundle(path)?;
    install_runtime_pack_asset(&pack, &assets)?;
    install_content_pack(pack.clone()).map_err(|e| invalid(format!("安装内容包 {} 失败: {e}", path.display())))?;
    install_loaded_assets(assets);
    Ok(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use game_core::content::pack_format::{encode_pack, AssetIndex, AssetIndexEntry, Blob, PACK_FORMAT_VERSION};
    use game_core::content::{
        AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, ContentPack, Frame, FrameElement, FrameTable,
        RoomCellRef, RoomDefinition, RoomGraph, RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
    };
    use game_core::hash::sha256_hex;
    use game_core::{AreaId, RoomKey};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-content-loader-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("创建临时目录");
        dir
    }

    fn write_dev_bundle(dir: &Path, pack: &ContentPack, blobs: &[Blob]) {
        fs::write(dir.join("content.json"), pack.to_json()).expect("写 dev bundle");
        let asset_dir = dir.join("assets");
        fs::create_dir_all(&asset_dir).expect("建 assets 目录");
        let by_sha: std::collections::BTreeMap<&str, &Blob> =
            blobs.iter().map(|blob| (blob.sha256.as_str(), blob)).collect();
        let entries = pack
            .assets
            .iter()
            .map(|asset| {
                let blob = by_sha.get(asset.sha256.as_str()).expect("blob 存在");
                AssetIndexEntry {
                    id: asset.id,
                    name: asset.name.clone(),
                    sha256: asset.sha256.clone(),
                    kind: asset.kind,
                    byte_len: asset.byte_len,
                    source: asset.source.clone(),
                    license: asset.license.clone(),
                    attribution: asset.attribution.clone(),
                    file: format!("{}.{}", blob.sha256, blob.ext),
                }
            })
            .collect();
        let index = AssetIndex {
            schema_version: pack.schema_version,
            pack_format_version: PACK_FORMAT_VERSION,
            content_checksum: pack.checksum.clone(),
            assets: entries,
        };
        fs::write(
            asset_dir.join("index.json"),
            serde_json::to_string_pretty(&index).expect("序列化资产索引"),
        )
        .expect("写资产索引");
        for blob in blobs {
            fs::write(asset_dir.join(format!("{}.{}", blob.sha256, blob.ext)), &blob.bytes).expect("写 blob");
        }
    }

    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = PNG_SIGNATURE.to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
        bytes
    }

    fn attach_project_asset(pack: &mut ContentPack, id: u16, kind: AssetKind, bytes: &[u8]) -> Blob {
        pack.assets.push(AssetRef {
            id,
            name: format!(
                "test.{}",
                match kind {
                    AssetKind::Tileset => "tileset",
                    AssetKind::SpritePage => "sprite_page",
                    _ => "asset",
                }
            ),
            kind,
            sha256: sha256_hex(bytes),
            byte_len: bytes.len() as u32,
            source: AssetSource::ProjectFile {
                path: "test.png".to_string(),
            },
            license: Some("CC0-1.0".to_string()),
            attribution: None,
        });
        pack.reseal();
        Blob {
            sha256: sha256_hex(bytes),
            bytes: bytes.to_vec(),
            ext: "png".to_string(),
        }
    }

    fn frame_table_with_index(name: &str, asset: u16, index: u16) -> FrameTable {
        FrameTable {
            name: name.to_string(),
            frames: vec![Frame {
                name: "idle".to_string(),
                elements: vec![FrameElement {
                    asset,
                    index,
                    palette: 0,
                    x: 0,
                    y: 0,
                    flip_h: false,
                    flip_v: false,
                    layer: 0,
                }],
                bbox: None,
            }],
        }
    }

    fn pack_with_one_asset(bytes: &[u8]) -> ContentPack {
        let mut pack = tiny_pack();
        pack.assets.push(AssetRef {
            id: 1000,
            name: "hero".to_string(),
            kind: AssetKind::Image,
            sha256: sha256_hex(bytes),
            byte_len: bytes.len() as u32,
            source: AssetSource::ProjectFile {
                path: "hero.bin".to_string(),
            },
            license: Some("CC0".to_string()),
            attribution: None,
        });
        pack.reseal();
        pack
    }

    fn tiny_pack() -> ContentPack {
        let area = AreaId::from_raw(0);
        let key = RoomKey::new(area, 11);
        let tiles = vec![TileCell::new(0, 0, false); 32 * 30];
        let room = RoomDefinition {
            key,
            width_tiles: 32,
            height_tiles: 30,
            tiles,
            base_palette: 0,
            tileset: None,
            room_type: RoomType::Normal,
            music: None,
            effect: None,
            objects: Vec::new(),
            modern_objects: Vec::new(),
        };
        let mut grid = AreaMapGrid::empty(area, 1, 1);
        let cell = RoomCellRef::new(area, 0, 0);
        assert!(grid.set_cell(
            0,
            0,
            11,
            Some(RoomInstance {
                cell,
                room: key,
                specials: Default::default(),
            })
        ));
        let mut pack = ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas: vec![AreaDefinition {
                area,
                name: "Brinstar".to_string(),
                start_cell: (0, 0),
                start_room: key,
                music_flag: 0,
                enemy_damage: 16,
                item_rooms: [255; 7],
                samus_y: 112,
            }],
            grids: vec![grid],
            rooms: vec![room],
            graph: RoomGraph::default(),
            assets: Vec::new(),
            frames: Vec::new(),
            checksum: String::new(),
        };
        pack.reseal();
        pack
    }

    #[test]
    fn loads_valid_dev_bundle_directory() {
        let dir = temp_dir("dev");
        let pack = tiny_pack();
        write_dev_bundle(&dir, &pack, &[]);
        let loaded = load_content_pack(&dir).expect("加载 dev bundle");
        assert_eq!(loaded, pack);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_valid_release_pack_file() {
        let dir = temp_dir("pak");
        let pack = tiny_pack();
        let blobs: Vec<Blob> = Vec::new();
        let encoded = encode_pack(&pack, &blobs).expect("编码 release 包");
        let path = dir.join("content.pak");
        fs::write(&path, &encoded).expect("写 release 包");
        let loaded = load_content_pack(&path).expect("加载 release 包");
        assert_eq!(loaded, pack);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_tampered_dev_checksum_and_corrupt_pack() {
        let dir = temp_dir("bad");
        let mut pack = tiny_pack();
        pack.checksum = "sha256:tampered".to_string();
        fs::write(dir.join("content.json"), pack.to_json()).expect("写坏 dev bundle");
        assert!(load_content_pack(&dir).is_err());

        let bad = dir.join("broken.pak");
        fs::write(&bad, b"not a pack").expect("写坏包");
        assert!(load_content_pack(&bad).is_err());

        let missing = dir.join("missing");
        assert!(load_content_pack(&missing).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn loads_dev_and_release_asset_bytes_and_rejects_tampering() {
        let dir = temp_dir("assets");
        let bytes = b"hero-sprite-bytes".to_vec();
        let pack = pack_with_one_asset(&bytes);
        let blob = Blob {
            sha256: sha256_hex(&bytes),
            bytes: bytes.clone(),
            ext: "bin".to_string(),
        };
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        let (loaded, assets) = load_content_bundle(&dir).expect("加载 dev bundle + 资产");
        assert_eq!(loaded, pack);
        assert_eq!(assets.get(&1000), Some(&bytes));

        let release = dir.join("content.pak");
        fs::write(
            &release,
            encode_pack(&pack, std::slice::from_ref(&blob)).expect("编码 release"),
        )
        .expect("写 release");
        let (loaded, assets) = load_content_bundle(&release).expect("加载 release + 资产");
        assert_eq!(loaded, pack);
        assert_eq!(assets.get(&1000), Some(&bytes));

        let blob_path = dir.join("assets").join(format!("{}.bin", blob.sha256));
        fs::write(&blob_path, b"tampered").expect("篡改 blob");
        assert!(load_content_bundle(&dir).is_err());

        fs::write(&blob_path, &bytes).expect("恢复 blob");
        let index_path = dir.join("assets/index.json");
        let mut index: AssetIndex =
            serde_json::from_str(&fs::read_to_string(&index_path).expect("读索引")).expect("解析索引");
        index.assets[0].byte_len += 1;
        fs::write(&index_path, serde_json::to_string(&index).expect("写索引")).expect("写坏索引");
        assert!(load_content_bundle(&dir).is_err());

        fs::remove_file(&index_path).expect("删索引");
        assert!(load_content_bundle(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_sprite_page_frame_index_checked_against_real_tile_count() {
        let dir = temp_dir("project-sprite-tiles");
        let png = png_header(16, 16); // 2x2 = 4 tiles
        let mut pack = tiny_pack();
        let blob = attach_project_asset(&mut pack, 1000, AssetKind::SpritePage, &png);
        pack.frames.push(frame_table_with_index("t", 1000, 4));
        pack.reseal();
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        let err = load_content_bundle(&dir).expect_err("index 4 超出 4 瓦片应拒绝");
        assert!(
            err.to_string().contains("超出项目精灵页资产 1000 的瓦片数 4"),
            "err={err}"
        );

        let release = dir.join("content.pak");
        fs::write(
            &release,
            encode_pack(&pack, std::slice::from_ref(&blob)).expect("编码 release"),
        )
        .expect("写 release");
        let err = load_content_bundle(&release).expect_err("release 也应拒绝越界索引");
        assert!(
            err.to_string().contains("超出项目精灵页资产 1000 的瓦片数 4"),
            "err={err}"
        );

        pack.frames[0].frames[0].elements[0].index = 3;
        pack.reseal();
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        load_content_bundle(&dir).expect("index 3 在 4 瓦片内应通过");
        fs::write(
            &release,
            encode_pack(&pack, std::slice::from_ref(&blob)).expect("编码 release"),
        )
        .expect("写 release");
        load_content_bundle(&release).expect("release 内合法索引应通过");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_tileset_room_tile_checked_against_real_tile_count() {
        let dir = temp_dir("project-tileset-tiles");
        let png = png_header(8, 8); // 1 tile
        let mut pack = tiny_pack();
        let blob = attach_project_asset(&mut pack, 1000, AssetKind::Tileset, &png);
        pack.rooms[0].tileset = Some(1000);
        pack.rooms[0].tiles[0].tile_id = 1;
        pack.reseal();
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        let err = load_content_bundle(&dir).expect_err("tile 1 超出 1 瓦片应拒绝");
        assert!(err.to_string().contains("超出项目资产 1000 的瓦片数 1"), "err={err}");

        pack.rooms[0].tiles[0].tile_id = 0;
        pack.reseal();
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        load_content_bundle(&dir).expect("tile 0 在 1 瓦片内应通过");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn project_png_must_have_valid_signature_ihdr_and_aligned_dimensions() {
        let dir = temp_dir("project-png-header");
        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            ("短字节", b"not a png".to_vec(), "不是 PNG"),
            (
                "坏签名",
                {
                    let mut b = png_header(8, 8);
                    b[0] = 0;
                    b
                },
                "不是 PNG",
            ),
            (
                "非 IHDR",
                {
                    let mut b = png_header(8, 8);
                    b[12..16].copy_from_slice(b"IHDr");
                    b
                },
                "首块不是 13 字节 IHDR",
            ),
            (
                "IHDR 长度不是 13",
                {
                    let mut b = png_header(8, 8);
                    b[8..12].copy_from_slice(&12u32.to_be_bytes());
                    b
                },
                "首块不是 13 字节 IHDR",
            ),
            ("宽为零", png_header(0, 8), "宽高必须非零"),
            ("高为零", png_header(8, 0), "宽高必须非零"),
            ("宽非 8 倍数", png_header(10, 8), "8 的倍数"),
            ("高非 8 倍数", png_header(8, 10), "8 的倍数"),
            ("瓦片数溢出", png_header(0xFFFF_FFF8, 0xFFFF_FFF8), "瓦片数溢出"),
        ];
        for (name, bytes, expected) in cases {
            let mut pack = tiny_pack();
            let blob = attach_project_asset(&mut pack, 1000, AssetKind::Tileset, &bytes);
            write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
            let err = load_content_bundle(&dir).expect_err(name);
            assert!(err.to_string().contains(expected), "{name}: err={err}");
        }

        let mut pack = tiny_pack();
        let ok = png_header(8, 8);
        let blob = attach_project_asset(&mut pack, 1000, AssetKind::Tileset, &ok);
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        load_content_bundle(&dir).expect("合法 PNG 头应通过");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nes_sprite_page_assets_are_exempt_from_project_png_tile_validation() {
        let dir = temp_dir("nes-sprite-exempt");
        let bytes = b"nes-chr-bytes".to_vec();
        let mut pack = tiny_pack();
        pack.assets.push(AssetRef {
            id: 6,
            name: "nes.sprites".to_string(),
            kind: AssetKind::SpritePage,
            sha256: sha256_hex(&bytes),
            byte_len: bytes.len() as u32,
            source: AssetSource::GeneratedFromRom {
                rom_sha256: "rom".to_string(),
            },
            license: None,
            attribution: None,
        });
        pack.frames.push(frame_table_with_index("t", 6, 200));
        pack.reseal();
        let blob = Blob {
            sha256: sha256_hex(&bytes),
            bytes: bytes.clone(),
            ext: "bin".to_string(),
        };
        write_dev_bundle(&dir, &pack, std::slice::from_ref(&blob));
        load_content_bundle(&dir).expect("NES 精灵页 index<256 不受 PNG 瓦片数约束");
        let _ = fs::remove_dir_all(&dir);
    }
}
