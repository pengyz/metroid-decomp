//! 集成测试：含 NES 资产的内容包必须携带 `nes.runtime_pack`，否则产品安装路径拒绝并给出重建命令；
//! 纯项目内容包（仅 id >= 1000）允许不带该资产。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use game_app::{clear_content_assets, install_content_pack_from_path, installed_content_assets};
use game_core::content::pack_format::{AssetIndex, AssetIndexEntry, Blob, PACK_FORMAT_VERSION};
use game_core::content::runtime::{clear_content_pack, is_content_pack_installed};
use game_core::content::{
    AreaDefinition, AreaMapGrid, AssetKind, AssetRef, AssetSource, ContentPack, RoomCellRef, RoomDefinition, RoomGraph,
    RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
};
use game_core::hash::sha256_hex;
use game_core::{AreaId, RoomKey};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("metroid-decomp-runtime-pack-{tag}-{}", std::process::id()));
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

fn pack_with_asset(id: u16, name: &str, kind: AssetKind, bytes: &[u8], source: AssetSource) -> ContentPack {
    let mut pack = tiny_pack();
    pack.assets.push(AssetRef {
        id,
        name: name.to_string(),
        kind,
        sha256: sha256_hex(bytes),
        byte_len: bytes.len() as u32,
        source,
        license: None,
        attribution: None,
    });
    pack.reseal();
    pack
}

#[test]
fn nes_content_requires_runtime_pack_but_pure_project_pack_does_not() {
    let nes_dir = temp_dir("nes");
    let project_dir = temp_dir("project");

    // 含 NES 资产（id < 1000）但缺少 id19 nes.runtime_pack 的旧内容包必须被拒绝。
    let nes_bytes = b"nes-asset-bytes".to_vec();
    let nes_pack = pack_with_asset(
        0,
        "nes.tileset.0",
        AssetKind::Other,
        &nes_bytes,
        AssetSource::GeneratedFromRom {
            rom_sha256: "00".repeat(32),
        },
    );
    let nes_blob = Blob {
        sha256: sha256_hex(&nes_bytes),
        bytes: nes_bytes.clone(),
        ext: "bin".to_string(),
    };
    write_dev_bundle(&nes_dir, &nes_pack, std::slice::from_ref(&nes_blob));
    let err = install_content_pack_from_path(&nes_dir).expect_err("缺 nes.runtime_pack 的 NES 内容包应被拒绝");
    assert!(
        err.to_string().contains("缺少 nes.runtime_pack"),
        "错误应指出缺少 nes.runtime_pack 并给出重建命令，实际: {err}"
    );
    assert!(
        err.to_string().contains("pack-tool"),
        "错误应给出 pack-tool 重建命令: {err}"
    );
    assert!(!is_content_pack_installed(), "失败安装不得留下内容包");
    assert!(installed_content_assets().is_none(), "失败安装不得留下资产表");
    assert!(
        game_data::pack::current_bytes().is_none(),
        "失败安装不得初始化 game-data 包视图"
    );

    // 纯项目内容包（仅 id >= 1000）不要求 nes.runtime_pack。
    let project_bytes = b"project-image-bytes".to_vec();
    let mut project_pack = pack_with_asset(
        1000,
        "hero",
        AssetKind::Image,
        &project_bytes,
        AssetSource::ProjectFile {
            path: "hero.png".to_string(),
        },
    );
    project_pack.assets[0].license = Some("CC0".to_string());
    project_pack.reseal();
    let project_blob = Blob {
        sha256: sha256_hex(&project_bytes),
        bytes: project_bytes.clone(),
        ext: "png".to_string(),
    };
    write_dev_bundle(&project_dir, &project_pack, std::slice::from_ref(&project_blob));
    let installed = install_content_pack_from_path(&project_dir).expect("纯项目内容包应可安装");
    assert_eq!(installed.checksum, project_pack.checksum);
    assert_eq!(
        installed_content_assets().expect("资产表已安装").get(&1000),
        Some(&project_bytes)
    );

    clear_content_pack();
    clear_content_assets();
    let _ = fs::remove_dir_all(&nes_dir);
    let _ = fs::remove_dir_all(&project_dir);
}
