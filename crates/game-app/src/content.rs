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
use game_core::content::ContentPack;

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

fn load_bundle(path: &Path) -> io::Result<(ContentPack, BTreeMap<u16, Vec<u8>>)> {
    if path.is_dir() {
        load_dev_bundle(path)
    } else {
        let bytes =
            fs::read(path).map_err(|e| io::Error::new(e.kind(), format!("读取内容包 {} 失败: {e}", path.display())))?;
        let (pack, blobs) = game_core::content::pack_format::decode_pack(&bytes)
            .map_err(|e| invalid(format!("解码内容包 {} 失败: {e}", path.display())))?;
        let assets = release_assets(&pack, &blobs)?;
        Ok((pack, assets))
    }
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

/// 加载并安装运行时内容包与其全局资产字节；加载/校验失败时保持原已安装状态不变。
///
/// 安装顺序：先安装内容包（校验与运行时锁竞态失败都会在此返回，此时尚未写资产表），
/// 再以不会失败的写锁替换写入全局资产字节（锁中毒会恢复内部值）。运行时只在启动时
/// 单次安装，不支持并发安装/热切换；并发读者可能短暂观察到新 pack 与旧资产的中间态。
pub fn install_content_pack_from_path(path: &Path) -> io::Result<ContentPack> {
    let (pack, assets) = load_bundle(path)?;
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
        AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, ContentPack, RoomCellRef, RoomDefinition,
        RoomGraph, RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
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
    fn failed_install_preserves_previous_pack_and_assets() {
        use crate::content_assets::{clear_content_assets, installed_content_assets};
        use game_core::content::runtime::{clear_content_pack, installed_content_pack};
        let _guard = crate::TEST_CONTENT_LOCK.lock().unwrap_or_else(|p| p.into_inner());

        let good_dir = temp_dir("atomic-good");
        let bad_dir = temp_dir("atomic-bad");
        let bytes = b"good-bytes".to_vec();
        let good_pack = pack_with_one_asset(&bytes);
        let blob = Blob {
            sha256: sha256_hex(&bytes),
            bytes: bytes.clone(),
            ext: "bin".to_string(),
        };
        write_dev_bundle(&good_dir, &good_pack, std::slice::from_ref(&blob));
        let installed = install_content_pack_from_path(&good_dir).expect("安装正常内容包");
        assert_eq!(installed.checksum, good_pack.checksum);
        assert_eq!(
            installed_content_pack().expect("内容包已安装").checksum,
            good_pack.checksum
        );
        assert_eq!(installed_content_assets().expect("资产已安装").get(&1000), Some(&bytes));

        let mut bad_pack = pack_with_one_asset(&bytes);
        bad_pack.checksum = "sha256:tampered".to_string();
        write_dev_bundle(&bad_dir, &bad_pack, std::slice::from_ref(&blob));
        assert!(install_content_pack_from_path(&bad_dir).is_err());
        assert_eq!(
            installed_content_pack().expect("内容包仍已安装").checksum,
            good_pack.checksum,
            "失败安装不得替换已装内容包"
        );
        assert_eq!(
            installed_content_assets().expect("资产仍已安装").get(&1000),
            Some(&bytes),
            "失败安装不得改动已装资产"
        );
        clear_content_pack();
        clear_content_assets();
        // 恢复真实测试内容包，避免影响同进程并行测试的全局状态。
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("恢复测试内容包");
        install_content_pack_from_path(&bundle).expect("恢复测试内容包安装");
        let _ = fs::remove_dir_all(&good_dir);
        let _ = fs::remove_dir_all(&bad_dir);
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
}
