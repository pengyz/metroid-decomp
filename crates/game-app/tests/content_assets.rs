//! 集成测试：真实内容包（dev bundle）安装后资产字节对运行时可见。

use game_app::{clear_content_assets, install_content_pack_from_path, installed_content_assets};
use game_core::content::{
    is_content_pack_installed, AssetKind, NES_GFX_INFO_ASSET_ID, NES_RUNTIME_PACK_ASSET_ID, NES_TILESET_ASSET_ID,
};
use game_core::{AreaId, RoomKey};

#[test]
fn installing_dev_bundle_exposes_global_assets_to_runtime() {
    let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包");
    let pack = install_content_pack_from_path(&bundle).expect("安装内容包");
    assert!(is_content_pack_installed());
    assert!(!pack.assets.is_empty(), "真实 NES 内容包应携带全局资产");

    let assets = installed_content_assets().expect("安装内容包后应可见资产字节");
    assert!(assets.contains_key(&NES_TILESET_ASSET_ID));
    let gfx_info = assets.get(&NES_GFX_INFO_ASSET_ID).expect("GFXInfo 资产");
    assert_eq!(gfx_info.len(), 29 * 7);
    for asset in &pack.assets {
        assert_eq!(assets.get(&asset.id).map(Vec::len), Some(asset.byte_len as usize));
    }

    let runtime_pack = assets.get(&NES_RUNTIME_PACK_ASSET_ID).expect("NES 运行时资产包");
    assert_eq!(
        game_data::pack::current_bytes(),
        Some(runtime_pack.as_slice()),
        "安装内容包后 game-data 全局包视图应来自 nes.runtime_pack 资产"
    );
    assert_eq!(game_data::assets::world_map().len(), 32 * 32);

    let project = pack
        .assets
        .iter()
        .find(|asset| asset.id == 1000)
        .expect("项目 tileset 资产 1000 应在内容包中");
    assert_eq!(project.kind, AssetKind::Tileset);
    assert!(assets.contains_key(&1000), "项目 tileset 资产字节应可运行时读取");
    let png = &assets[&1000];
    assert_eq!(project.byte_len as usize, png.len());
    assert_eq!(project.sha256, game_core::hash::sha256_hex(png));
    assert_eq!(
        project.sha256, "22915086cb116099af98a3c2b32bc36082152488f94e40885f969f0a11a6d602",
        "示例项目 tileset 的固定内容指纹不得被替换回 NES 派生数据"
    );
    assert_eq!(project.license.as_deref(), Some("CC0-1.0"));
    assert!(matches!(
        &project.source,
        game_core::content::AssetSource::ProjectFile { path }
            if path == "assets/tilesets/modern_tileset_1000.png"
    ));
    assert!(project.attribution.as_deref().is_some_and(|a| !a.is_empty()));
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "项目 tileset 应为 PNG");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 128);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 128);
    let room = pack
        .room(RoomKey::new(AreaId::from_raw(4), 40))
        .expect("作者覆盖房间 4:40");
    assert_eq!(room.tileset, Some(1000), "4:40 应使用项目 tileset 1000");

    let (loaded, loaded_assets) = game_app::load_content_bundle(&bundle).expect("读取 bundle + 资产");
    assert_eq!(loaded, pack);
    assert_eq!(loaded_assets.len(), pack.assets.len());
    clear_content_assets();
}
