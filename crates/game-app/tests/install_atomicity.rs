//! 独立进程集成测试：内容包/资产安装失败时保持上一次成功安装的状态。
//!
//! 该测试会替换全局内容包/资产状态，必须与依赖全局状态的其它测试隔离进程。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use game_app::{clear_content_assets, install_content_pack_from_path, installed_content_assets};
use game_core::content::pack_format::{encode_pack, AssetIndex, AssetIndexEntry, Blob, PACK_FORMAT_VERSION};
use game_core::content::runtime::{clear_content_pack, installed_content_pack};
use game_core::content::{
    AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, ContentPack, RoomCellRef, RoomDefinition, RoomGraph,
    RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
};
use game_core::hash::sha256_hex;
use game_core::{AreaId, RoomKey};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("metroid-decomp-install-atomicity-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("创建临时目录");
    dir
}

fn write_dev_bundle(dir: &Path, pack: &ContentPack, blobs: &[Blob]) {
    fs::write(dir.join("content.json"), pack.to_json()).expect("写 dev bundle");
    let asset_dir = dir.join("assets");
    fs::create_dir_all(&asset_dir).expect("建 assets 目录");
    let by_sha: BTreeMap<&str, &Blob> = blobs.iter().map(|blob| (blob.sha256.as_str(), blob)).collect();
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

#[test]
fn failed_install_preserves_previous_pack_and_assets() {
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
    let _ = fs::remove_dir_all(&good_dir);
    let _ = fs::remove_dir_all(&bad_dir);
}
