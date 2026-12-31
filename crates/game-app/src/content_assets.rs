//! 运行时 ContentPack 全局资产字节加载（dev assets/ 与 release .pak blobs）。
//!
//! 资产表本身在 `ContentPack.assets` 中；本模块把逐字节内容读入并按资产 id
//! 建立全局只读映射，供现代渲染器等运行时消费者使用。dev bundle 读取
//! `<dir>/assets/index.json` 与 `<sha256>.<ext>` 文件并校验 sha256/长度；
//! release 包从 `decode_pack` 返回的 blob 表按 sha256 取字节。

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

use game_core::content::pack_format::{AssetIndex, AssetIndexEntry, Blob, PACK_FORMAT_VERSION};
use game_core::content::{AssetRef, ContentPack};
use game_core::hash::sha256_hex;

/// 全局资产映射：资产 id → 原始字节。
pub type ContentAssets = Arc<BTreeMap<u16, Vec<u8>>>;

static INSTALLED: OnceLock<RwLock<Option<ContentAssets>>> = OnceLock::new();

fn store() -> &'static RwLock<Option<ContentAssets>> {
    INSTALLED.get_or_init(|| RwLock::new(None))
}

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// 当前进程已安装内容包的全局资产字节（未安装时 `None`）。
#[must_use]
pub fn installed_content_assets() -> Option<ContentAssets> {
    store().read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// 清除已安装的资产字节（测试/重新安装前使用）。
pub fn clear_content_assets() {
    let mut guard = store().write().unwrap_or_else(|p| p.into_inner());
    *guard = None;
}

fn install_assets(assets: BTreeMap<u16, Vec<u8>>) {
    // 安装阶段本身不做 I/O 或校验，只在写锁上替换映射；锁中毒时恢复内部值继续写入，
    // 保证与内容包安装的组合步骤不会在「pack 已安装、资产未安装」处失败。
    let mut guard = store().write().unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(Arc::new(assets));
}

fn verify_asset_bytes(asset: &AssetRef, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() != asset.byte_len as usize {
        return Err(invalid(format!(
            "资产 {} 长度不符：期望 {}，实际 {}",
            asset.id,
            asset.byte_len,
            bytes.len()
        )));
    }
    let sha = sha256_hex(bytes);
    if sha != asset.sha256 {
        return Err(invalid(format!(
            "资产 {} sha256 不符：期望 {}，实际 {}",
            asset.id, asset.sha256, sha
        )));
    }
    Ok(())
}

fn verify_index_entry(asset: &AssetRef, entry: &AssetIndexEntry) -> io::Result<()> {
    if asset.id != entry.id
        || asset.name != entry.name
        || asset.kind != entry.kind
        || asset.sha256 != entry.sha256
        || asset.byte_len != entry.byte_len
        || asset.source != entry.source
        || asset.license != entry.license
        || asset.attribution != entry.attribution
    {
        return Err(invalid(format!(
            "资产索引条目与 ContentPack 资产表不一致（id {}）",
            asset.id
        )));
    }
    let prefix = format!("{}.", entry.sha256);
    let Some(ext) = entry.file.strip_prefix(&prefix) else {
        return Err(invalid(format!(
            "资产 {} 的 blob 文件名不合规：{}",
            asset.id, entry.file
        )));
    };
    if ext.is_empty()
        || entry.file.contains('/')
        || entry.file.contains('\\')
        || entry.file.contains("..")
        || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err(invalid(format!(
            "资产 {} 的 blob 文件名不合规：{}",
            asset.id, entry.file
        )));
    }
    Ok(())
}

/// 读取 dev bundle 的 `assets/index.json` 与全部 blob 字节。
pub(crate) fn load_dev_assets(bundle_dir: &Path, pack: &ContentPack) -> io::Result<BTreeMap<u16, Vec<u8>>> {
    let assets_dir = bundle_dir.join("assets");
    let index_path = assets_dir.join("index.json");
    let json = fs::read_to_string(&index_path).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("读取 dev 内容包资产索引 {} 失败: {e}", index_path.display()),
        )
    })?;
    let index: AssetIndex = serde_json::from_str(&json)
        .map_err(|e| invalid(format!("解析 dev 资产索引 {} 失败: {e}", index_path.display())))?;
    if index.schema_version != pack.schema_version {
        return Err(invalid(format!(
            "dev 资产索引 schema_version={} != 内容包 {}",
            index.schema_version, pack.schema_version
        )));
    }
    if index.pack_format_version != PACK_FORMAT_VERSION {
        return Err(invalid(format!(
            "dev 资产索引 pack_format_version={} != {}",
            index.pack_format_version, PACK_FORMAT_VERSION
        )));
    }
    if index.content_checksum != pack.checksum {
        return Err(invalid("dev 资产索引 content_checksum 与内容包不一致".to_string()));
    }
    if index.assets.len() != pack.assets.len() {
        return Err(invalid(format!(
            "dev 资产索引条目数 {} != 内容包资产数 {}",
            index.assets.len(),
            pack.assets.len()
        )));
    }
    let mut assets = BTreeMap::new();
    for (asset, entry) in pack.assets.iter().zip(index.assets.iter()) {
        verify_index_entry(asset, entry)?;
        let file_path = assets_dir.join(&entry.file);
        let bytes = fs::read(&file_path).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("读取资产 {} blob {} 失败: {e}", asset.id, file_path.display()),
            )
        })?;
        verify_asset_bytes(asset, &bytes)?;
        assets.insert(asset.id, bytes);
    }
    Ok(assets)
}

/// 从 release `.pak` 解码出的 blob 表按资产 sha256 取出全部全局资产字节。
pub(crate) fn release_assets(pack: &ContentPack, blobs: &[Blob]) -> io::Result<BTreeMap<u16, Vec<u8>>> {
    let by_sha: BTreeMap<&str, &Blob> = blobs.iter().map(|b| (b.sha256.as_str(), b)).collect();
    let mut assets = BTreeMap::new();
    for asset in &pack.assets {
        let blob = by_sha
            .get(asset.sha256.as_str())
            .ok_or_else(|| invalid(format!("release 内容包缺少资产 {} 的 blob", asset.id)))?;
        verify_asset_bytes(asset, &blob.bytes)?;
        assets.insert(asset.id, blob.bytes.clone());
    }
    Ok(assets)
}

/// 加载并安装全局资产字节（仅当内容包加载成功时会被调用）。
pub(crate) fn install_loaded_assets(assets: BTreeMap<u16, Vec<u8>>) {
    install_assets(assets);
}
