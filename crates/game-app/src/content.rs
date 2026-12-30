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

use game_core::content::pack_format::decode_pack;
use game_core::content::runtime::install_content_pack;
use game_core::content::ContentPack;

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// 读取并校验内容包但不安装：目录按 dev bundle 处理，文件按 release `.pak` 处理。
pub fn load_content_pack(path: &Path) -> io::Result<ContentPack> {
    if path.is_dir() {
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
        Ok(pack)
    } else {
        let bytes =
            fs::read(path).map_err(|e| io::Error::new(e.kind(), format!("读取内容包 {} 失败: {e}", path.display())))?;
        let (pack, _blobs) =
            decode_pack(&bytes).map_err(|e| invalid(format!("解码内容包 {} 失败: {e}", path.display())))?;
        Ok(pack)
    }
}

/// 加载并安装运行时内容包；失败时保持原已安装状态不变。
pub fn install_content_pack_from_path(path: &Path) -> io::Result<ContentPack> {
    let pack = load_content_pack(path)?;
    install_content_pack(pack.clone()).map_err(|e| invalid(format!("安装内容包 {} 失败: {e}", path.display())))?;
    Ok(pack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use game_core::content::pack_format::{encode_pack, Blob};
    use game_core::content::{
        AreaDefinition, AreaMapGrid, ContentPack, RoomCellRef, RoomDefinition, RoomGraph, RoomInstance, RoomType,
        TileCell, CONTENT_SCHEMA_VERSION,
    };
    use game_core::{AreaId, RoomKey};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("metroid-decomp-content-loader-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("创建临时目录");
        dir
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
        fs::write(dir.join("content.json"), pack.to_json()).expect("写 dev bundle");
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
}
