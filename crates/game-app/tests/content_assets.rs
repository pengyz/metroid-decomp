//! 集成测试：真实内容包（dev bundle）安装后资产字节对运行时可见。

use game_app::{clear_content_assets, install_content_pack_from_path, installed_content_assets};
use game_core::content::{
    is_content_pack_installed, AssetKind, AssetSource, NES_GFX_INFO_ASSET_ID, NES_RUNTIME_PACK_ASSET_ID,
    NES_TILESET_ASSET_ID,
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
    let second_room = pack
        .room(RoomKey::new(AreaId::from_raw(4), 41))
        .expect("作者覆盖房间 4:41");
    assert_eq!(second_room.tileset, Some(1000), "4:41 应使用项目 tileset 1000");
    assert_eq!((second_room.width_tiles, second_room.height_tiles), (32, 30));
    assert_eq!(second_room.tiles.len(), 32 * 30, "4:41 应为 32×30 的原创布局");
    assert!(second_room.objects.is_empty(), "4:41 不应含传统对象");
    assert!(second_room.modern_objects.is_empty(), "4:41 不应含现代交互对象");
    let tile = |x: u16, y: u16| second_room.tile(x, y).expect("4:41 tile 越界").tile_id;
    for x in 0..32 {
        assert_eq!(tile(x, 0), 1, "4:41 顶行应为墙");
        assert_eq!(tile(x, 29), 9, "4:41 底行应为地面");
    }
    for y in 1..29 {
        assert_eq!(tile(0, y), 1, "4:41 左边界应为墙");
        assert_eq!(tile(31, y), 1, "4:41 右边界应为墙");
    }
    for (py, lo, hi) in [(24, 4, 12), (19, 18, 27), (14, 6, 14), (9, 17, 25)] {
        for x in lo..=hi {
            assert_eq!(tile(x, py), 9, "4:41 平台 ({x},{py}) 应为地面 tile");
        }
    }
    assert_eq!(tile(15, 9), 0, "4:41 平台之间应为空气");
    assert_eq!(tile(2, 14), 0, "4:41 平台之间应为空气");
    assert_eq!(
        second_room.tiles.iter().filter(|cell| cell.tile_id != 0).count(),
        157,
        "4:41 非空气格数应为 88 墙 + 69 地面"
    );
    assert!(
        second_room.tiles.iter().all(|cell| cell.tile_id != 255),
        "4:41 不应出现 seed 的 255 空气 tile"
    );

    for removed in [1001u16, 1002, 1003] {
        assert!(
            pack.assets.iter().all(|asset| asset.id != removed),
            "占位 Samus 精灵页 {removed} 必须从内容包移除"
        );
        assert!(
            !assets.contains_key(&removed),
            "占位 Samus 精灵页 {removed} 的字节不得可读取"
        );
    }

    let icon_asset = pack
        .assets
        .iter()
        .find(|asset| asset.id == 1004)
        .expect("项目精灵页资产 1004 应在内容包中");
    assert_eq!(icon_asset.kind, AssetKind::SpritePage);
    assert!(assets.contains_key(&1004), "项目导弹图标资产字节应可运行时读取");
    let icon_png = &assets[&1004];
    assert_eq!(icon_asset.byte_len as usize, icon_png.len());
    assert_eq!(icon_asset.sha256, game_core::hash::sha256_hex(icon_png));
    assert_eq!(
        icon_asset.sha256, "d7a142316f76c7576d85bad42f188757c640e3727508deddc2ee0153be53a044",
        "示例导弹 HUD 图标的固定内容指纹不得被替换"
    );
    assert_eq!(icon_asset.license.as_deref(), Some("CC0-1.0"));
    assert!(matches!(
        &icon_asset.source,
        AssetSource::ProjectFile { path } if path == "assets/sprites/modern_missile_icon_1004.png"
    ));
    assert!(icon_asset.attribution.as_deref().is_some_and(|a| !a.is_empty()));
    assert!(icon_png.starts_with(b"\x89PNG\r\n\x1a\n"), "导弹 HUD 图标应为 PNG");
    assert_eq!(u32::from_be_bytes(icon_png[16..20].try_into().unwrap()), 8);
    assert_eq!(u32::from_be_bytes(icon_png[20..24].try_into().unwrap()), 8);

    let energy_asset = pack
        .assets
        .iter()
        .find(|asset| asset.id == 1005)
        .expect("项目精灵页资产 1005 应在内容包中");
    assert_eq!(energy_asset.kind, AssetKind::SpritePage);
    assert!(assets.contains_key(&1005), "项目能量图标资产字节应可运行时读取");
    let energy_png = &assets[&1005];
    assert_eq!(energy_asset.byte_len as usize, energy_png.len());
    assert_eq!(energy_asset.sha256, game_core::hash::sha256_hex(energy_png));
    assert_eq!(
        energy_asset.sha256, "69297a696166c6d18ab72d96b8d3f213493975b1c9d0d9dddd2a94483d64929a",
        "示例能量 HUD 图标的固定内容指纹不得被替换"
    );
    assert_eq!(energy_asset.license.as_deref(), Some("CC0-1.0"));
    assert!(matches!(
        &energy_asset.source,
        AssetSource::ProjectFile { path } if path == "assets/sprites/modern_energy_icon_1005.png"
    ));
    assert!(energy_asset.attribution.as_deref().is_some_and(|a| !a.is_empty()));
    assert!(energy_png.starts_with(b"\x89PNG\r\n\x1a\n"), "能量 HUD 图标应为 PNG");
    assert_eq!(u32::from_be_bytes(energy_png[16..20].try_into().unwrap()), 8);
    assert_eq!(u32::from_be_bytes(energy_png[20..24].try_into().unwrap()), 8);

    let table = pack
        .frames
        .iter()
        .find(|table| table.name == "samus_modern")
        .expect("现代帧表 samus_modern 应在内容包中");
    let crouch = table
        .frames
        .iter()
        .find(|frame| frame.name == "crouch_idle")
        .expect("现代帧表应包含 crouch_idle");
    // 下蹲空闲帧使用 NES 帧16 的合并版：保留头/躯干/腿与脚瓦片，去掉最左延伸腿瓦片 8，膝盖瓦片 34/7 上提 2px 使蹲姿收拢。
    let base = [
        (6u16, 0u16, 0i32, -13i32, true, false),
        (6, 1, -8, -13, true, false),
        (6, 65, 0, -5, false, false),
        (6, 64, -8, -5, false, false),
        (6, 34, 0, 1, true, false),
        (6, 7, -8, 1, true, false),
        (6, 50, 0, 3, true, true),
    ];
    assert_eq!(
        crouch.elements.len(),
        base.len(),
        "下蹲空闲帧为 NES 帧16 合并后的 7 个瓦片"
    );
    for (i, element) in crouch.elements.iter().enumerate() {
        assert_eq!(
            (
                element.asset,
                element.index,
                element.x,
                element.y,
                element.flip_h,
                element.flip_v
            ),
            base[i],
            "crouch_idle 第 {i} 个瓦片应来自 NES 帧16 收拢蹲姿"
        );
        assert_eq!(element.layer, 0);
    }

    assert!(
        table.frames.iter().all(|frame| frame.name != "crouch_fire"),
        "现代帧表不得保留带额外枪管的 crouch_fire"
    );

    for (frame_name, arm_x, arm_y, arm_flip_v) in [
        ("crouch_aim_diag_up", 4, -13, false),
        ("crouch_aim_diag_down", 4, 3, true),
        ("crouch_aim_down", -4, 3, true),
    ] {
        let frame = table
            .frames
            .iter()
            .find(|frame| frame.name == frame_name)
            .unwrap_or_else(|| panic!("现代帧表应包含 {frame_name}"));
        assert_eq!(
            frame.elements.len(),
            8,
            "{frame_name} 为 7 个 NES 帧16 收拢瓦片 + 1 NES 手臂瓦片"
        );
        for (i, element) in frame.elements.iter().take(7).enumerate() {
            assert_eq!(
                (
                    element.asset,
                    element.index,
                    element.x,
                    element.y,
                    element.flip_h,
                    element.flip_v
                ),
                base[i],
                "{frame_name} 第 {i} 个瓦片应来自 NES 帧16 收拢蹲姿"
            );
            assert_eq!(element.layer, 0);
        }
        let arm = frame.elements.last().unwrap();
        assert_eq!(
            (arm.asset, arm.index, arm.x, arm.y),
            (6, 105, arm_x, arm_y),
            "{frame_name}"
        );
        assert!(arm.flip_h);
        assert_eq!(arm.flip_v, arm_flip_v, "{frame_name}");
        assert_eq!(arm.layer, 1);
    }

    let aim_up = table
        .frames
        .iter()
        .find(|frame| frame.name == "aim_diag_up_0")
        .expect("现代帧表应包含 aim_diag_up_0");
    assert_eq!(
        aim_up.elements.len(),
        9,
        "斜上瞄准复用完整 NES 上瞄帧 43，不再剥离身体+贴手臂"
    );
    assert!(
        aim_up
            .elements
            .iter()
            .any(|element| element.index == 105 && element.x == -4 && element.y == -24 && element.layer == 0),
        "斜上瞄准的臂炮应随原版上瞄整帧位于肩上方，而非头前贴片"
    );
    assert!(
        aim_up
            .elements
            .iter()
            .all(|element| element.index != 73 && element.index != 74 && element.index != 75),
        "不得再出现被剥离后错位的原版手臂结构瓦片"
    );
    assert!(
        table
            .frames
            .iter()
            .all(|frame| !frame.name.starts_with("aim_diag_down_") && !frame.name.starts_with("aim_down_")),
        "斜下/向下不造贴片帧，直接回退完整原版 NES 帧"
    );

    let (loaded, loaded_assets) = game_app::load_content_bundle(&bundle).expect("读取 bundle + 资产");
    assert_eq!(loaded, pack);
    assert_eq!(loaded_assets.len(), pack.assets.len());
    clear_content_assets();
}

#[test]
fn placeholder_samus_assets_are_removed_from_authored_sources() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/content/manifest.json")).expect("manifest json");
    for removed in [1001u64, 1002, 1003] {
        assert!(
            manifest["assets"]
                .as_array()
                .expect("manifest assets")
                .iter()
                .all(|asset| asset["id"].as_u64() != Some(removed)),
            "占位 Samus 精灵页 {removed} 不得出现在 manifest"
        );
    }
    let frames: serde_json::Value =
        serde_json::from_str(include_str!("../../../data/content/frames/samus_modern.json"))
            .expect("samus_modern json");
    assert!(
        frames["frames"]
            .as_array()
            .expect("frame list")
            .iter()
            .all(|frame| frame["name"].as_str() != Some("crouch_fire")),
        "帧表不得保留带额外枪管的 crouch_fire"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for path in [
        "data/content/assets/sprites/modern_samus_crouch_1001.png",
        "data/content/assets/sprites/modern_samus_crouch_fire_1002.png",
        "data/content/assets/sprites/modern_samus_aim_diag_up_1003.png",
    ] {
        assert!(!root.join(path).exists(), "占位素材文件 {path} 必须删除");
    }
}
