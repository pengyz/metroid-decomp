//! 内容包产物格式（Task 4.5）：release `content.pak`（MDPK）的编码/解码与校验。
//!
//! 格式（`docs/spec/content-pack-format.md`）：
//! - 12 字节头：`MDPK` + u16 pack_format_version=1 + u16 flags=0 + u32 index_len（LE）；
//! - `index_len` 字节规范 JSON 索引：`{"content_pack": ContentPack, "assets": [...]}`，
//!   `assets[]` 按资产 id 升序，含 `id/sha256/kind/byte_len/offset/ext`；
//! - 8 字节对齐的 blob 区（按 sha256 排序去重，索引 offset 为绝对偏移）；
//! - 尾部 32 字节 sha256（覆盖其前全部字节）。
//!
//! dev bundle 的 assets 目录是同一组 blob（`<sha256>.<ext>`）与 `assets/index.json`，
//! 与 release 解码后应得到同一 `ContentPack`（canonical checksum 相等）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use game_core::content::{AssetKind, ContentPack, CONTENT_SCHEMA_VERSION};
use game_core::hash::sha256_hex;

/// 包魔数。
pub const PACK_MAGIC: [u8; 4] = *b"MDPK";
/// 包格式版本。
pub const PACK_FORMAT_VERSION: u16 = 1;
/// 头长度（magic 4 + version 2 + flags 2 + index_len 4）。
pub const PACK_HEADER_LEN: usize = 12;
/// 尾部摘要长度。
pub const PACK_TRAILER_LEN: usize = 32;

/// 内容包携带的资产字节块（按 sha256 去重）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blob {
    /// 内容 sha256（64 位小写 hex）。
    pub sha256: String,
    /// 原始字节。
    pub bytes: Vec<u8>,
    /// 扩展名（不含点，ASCII 字母数字）。
    pub ext: String,
}

/// 索引中的资产条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackIndexAsset {
    /// 全局资产 id。
    pub id: u16,
    /// 内容 sha256。
    pub sha256: String,
    /// 资产类别。
    pub kind: AssetKind,
    /// 字节长度。
    pub byte_len: u32,
    /// blob 绝对偏移（8 字节对齐）。
    pub offset: u64,
    /// blob 扩展名。
    pub ext: String,
}

/// 包内规范 JSON 索引。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackIndex {
    /// 规范内容包（含 canonical checksum）。
    pub content_pack: ContentPack,
    /// 资产条目（按 id 升序）。
    pub assets: Vec<PackIndexAsset>,
}

fn align8(value: usize) -> usize {
    (value + 7) & !7
}

fn hex_to_bytes32(hex: &str) -> Result<[u8; 32], String> {
    if hex.len() != 64 {
        return Err(format!("sha256 hex 长度 {} != 64", hex.len()));
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = (bytes[i * 2] as char).to_digit(16);
        let lo = (bytes[i * 2 + 1] as char).to_digit(16);
        let (Some(hi), Some(lo)) = (hi, lo) else {
            return Err("sha256 hex 含非十六进制字符".to_string());
        };
        *slot = ((hi << 4) | lo) as u8;
    }
    Ok(out)
}

fn check_ext(ext: &str) -> Result<(), String> {
    if ext.is_empty() || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(format!("资产扩展名 {ext:?} 必须是非空 ASCII 字母数字"));
    }
    Ok(())
}

/// 编码内容包（release `content.pak`）。
///
/// 确定性：索引为 `serde_json::to_vec` 稳定字段顺序；blob 按 sha256 排序；
/// offset 经不动点迭代得到（索引长度随 offset 数字位数可能变化）。
pub fn encode_pack(pack: &ContentPack, blobs: &[Blob]) -> Result<Vec<u8>, String> {
    if pack.schema_version != CONTENT_SCHEMA_VERSION {
        return Err(format!(
            "内容包 schema_version={} != {}",
            pack.schema_version, CONTENT_SCHEMA_VERSION
        ));
    }
    if !pack.verify_checksum() {
        return Err("ContentPack checksum 与规范内容不一致（未 reseal？）".to_string());
    }
    if let Err(errors) = pack.validate() {
        return Err(format!("内容包校验失败：{}", errors.join("; ")));
    }

    let mut blob_map: BTreeMap<String, Blob> = BTreeMap::new();
    for blob in blobs {
        check_ext(&blob.ext)?;
        if sha256_hex(&blob.bytes) != blob.sha256 {
            return Err(format!("blob {} 的 sha256 与内容不符", blob.sha256));
        }
        if let Some(existing) = blob_map.get(&blob.sha256) {
            if existing.ext != blob.ext || existing.bytes != blob.bytes {
                return Err(format!("blob {} 重复且内容/扩展名不一致", blob.sha256));
            }
        } else {
            blob_map.insert(blob.sha256.clone(), blob.clone());
        }
    }
    for asset in &pack.assets {
        let Some(blob) = blob_map.get(&asset.sha256) else {
            return Err(format!("资产 {} 的 blob {} 缺失", asset.id, asset.sha256));
        };
        if blob.bytes.len() as u64 != u64::from(asset.byte_len) {
            return Err(format!(
                "资产 {} byte_len={} 与 blob 实际 {} 不符",
                asset.id,
                asset.byte_len,
                blob.bytes.len()
            ));
        }
    }
    // 资产 id 升序（pack.validate 已检查唯一性）。
    let mut sorted_assets = pack.assets.clone();
    sorted_assets.sort_by_key(|a| a.id);

    let ordered_blobs: Vec<Blob> = blob_map.values().cloned().collect();
    let mut index_bytes: Vec<u8> = Vec::new();
    let mut blob_base: usize = 0;
    let mut converged = false;
    for _ in 0..64 {
        let base = align8(PACK_HEADER_LEN + index_bytes.len());
        let mut offsets: BTreeMap<String, u64> = BTreeMap::new();
        let mut cursor = base;
        for blob in &ordered_blobs {
            cursor = align8(cursor);
            offsets.insert(blob.sha256.clone(), cursor as u64);
            cursor += blob.bytes.len();
        }
        let entries: Vec<PackIndexAsset> = sorted_assets
            .iter()
            .map(|asset| {
                let blob = &blob_map[&asset.sha256];
                PackIndexAsset {
                    id: asset.id,
                    sha256: asset.sha256.clone(),
                    kind: asset.kind,
                    byte_len: asset.byte_len,
                    offset: offsets[&asset.sha256],
                    ext: blob.ext.clone(),
                }
            })
            .collect();
        let index = PackIndex {
            content_pack: pack.clone(),
            assets: entries,
        };
        let json = serde_json::to_vec(&index).map_err(|e| format!("索引序列化失败：{e}"))?;
        let new_base = align8(PACK_HEADER_LEN + json.len());
        if new_base == base {
            index_bytes = json;
            blob_base = base;
            converged = true;
            break;
        }
        index_bytes = json;
    }
    if !converged {
        return Err("内容包索引 offset 不动点未收敛".to_string());
    }

    let mut out = Vec::new();
    out.extend_from_slice(&PACK_MAGIC);
    out.extend_from_slice(&PACK_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    let index_len = u32::try_from(index_bytes.len()).map_err(|_| "索引过大".to_string())?;
    out.extend_from_slice(&index_len.to_le_bytes());
    out.extend_from_slice(&index_bytes);
    out.resize(blob_base, 0);
    for blob in &ordered_blobs {
        let aligned = align8(out.len());
        out.resize(aligned, 0);
        out.extend_from_slice(&blob.bytes);
    }
    let digest = hex_to_bytes32(&sha256_hex(&out))?;
    out.extend_from_slice(&digest);
    Ok(out)
}

/// 解码并校验内容包（release `content.pak`）。
///
/// 校验：魔数/版本/flags、尾部摘要、索引 JSON 可解析、`ContentPack::validate` 与
/// canonical checksum、索引资产条目与包内资产表一致、每个 blob 的 offset 对齐与
/// sha256/长度/扩展名一致。返回去重后的 blob 列表（按 sha256 排序）。
pub fn decode_pack(bytes: &[u8]) -> Result<(ContentPack, Vec<Blob>), String> {
    if bytes.len() < PACK_HEADER_LEN + PACK_TRAILER_LEN {
        return Err("内容包过短".to_string());
    }
    if bytes[..4] != PACK_MAGIC {
        return Err("内容包魔数不是 MDPK".to_string());
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != PACK_FORMAT_VERSION {
        return Err(format!("内容包格式版本 {version} != {PACK_FORMAT_VERSION}"));
    }
    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    if flags != 0 {
        return Err(format!("内容包 flags={flags} 必须为 0"));
    }
    let index_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    let trailer_start = bytes.len() - PACK_TRAILER_LEN;
    let index_end = PACK_HEADER_LEN
        .checked_add(index_len)
        .ok_or_else(|| "索引长度溢出".to_string())?;
    if index_end > trailer_start {
        return Err("索引长度越界".to_string());
    }
    let digest = hex_to_bytes32(&sha256_hex(&bytes[..trailer_start]))?;
    if digest != bytes[trailer_start..] {
        return Err("内容包尾部 sha256 校验失败（包被截断/篡改）".to_string());
    }
    let index: PackIndex = serde_json::from_slice(&bytes[PACK_HEADER_LEN..index_end])
        .map_err(|e| format!("内容包索引 JSON 解析失败：{e}"))?;
    let pack = index.content_pack;
    if pack.schema_version != CONTENT_SCHEMA_VERSION {
        return Err(format!(
            "内容包 schema_version={} != {}",
            pack.schema_version, CONTENT_SCHEMA_VERSION
        ));
    }
    if let Err(errors) = pack.validate() {
        return Err(format!("内容包校验失败：{}", errors.join("; ")));
    }
    if !pack.verify_checksum() {
        return Err("内容包 canonical checksum 校验失败".to_string());
    }
    if index.assets.len() != pack.assets.len() {
        return Err("索引资产条目数与内容包资产表不符".to_string());
    }
    let mut sorted_assets = pack.assets.clone();
    sorted_assets.sort_by_key(|a| a.id);
    for (asset, entry) in sorted_assets.iter().zip(&index.assets) {
        if asset.id != entry.id
            || asset.sha256 != entry.sha256
            || asset.kind != entry.kind
            || asset.byte_len != entry.byte_len
        {
            return Err(format!("索引资产条目与资产表不一致（id {}）", asset.id));
        }
    }
    let blob_base = align8(PACK_HEADER_LEN + index_len);
    let mut blobs: BTreeMap<String, Blob> = BTreeMap::new();
    for entry in &index.assets {
        check_ext(&entry.ext)?;
        let offset = usize::try_from(entry.offset).map_err(|_| "blob offset 过大".to_string())?;
        if offset < blob_base || offset % 8 != 0 {
            return Err(format!("资产 {} blob offset {} 未对齐或越界", entry.id, offset));
        }
        let end = offset
            .checked_add(entry.byte_len as usize)
            .ok_or_else(|| "blob 区间溢出".to_string())?;
        if end > trailer_start {
            return Err(format!("资产 {} blob 越过包体末尾", entry.id));
        }
        let data = &bytes[offset..end];
        if sha256_hex(data) != entry.sha256 {
            return Err(format!("资产 {} blob sha256 不一致", entry.id));
        }
        match blobs.get(&entry.sha256) {
            Some(existing) => {
                if existing.ext != entry.ext || existing.bytes != data {
                    return Err(format!("资产 {} 共享 blob 内容/扩展名不一致", entry.id));
                }
            }
            None => {
                blobs.insert(
                    entry.sha256.clone(),
                    Blob {
                        sha256: entry.sha256.clone(),
                        bytes: data.to_vec(),
                        ext: entry.ext.clone(),
                    },
                );
            }
        }
    }
    Ok((pack, blobs.into_values().collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::content::{AssetRef, AssetSource, ContentPack, RoomGraph};

    fn test_pack(bytes: &[u8]) -> ContentPack {
        let sha = sha256_hex(bytes);
        let mut pack = ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas: Vec::new(),
            grids: Vec::new(),
            rooms: Vec::new(),
            graph: RoomGraph::default(),
            assets: vec![AssetRef {
                id: 1000,
                name: "test.tiles".to_string(),
                kind: AssetKind::Tileset,
                sha256: sha.clone(),
                byte_len: bytes.len() as u32,
                source: AssetSource::ProjectFile {
                    path: "assets/test.bin".to_string(),
                },
                license: Some("CC0".to_string()),
                attribution: None,
            }],
            frames: Vec::new(),
            checksum: String::new(),
        };
        pack.reseal();
        pack
    }

    #[test]
    fn pack_roundtrip_and_deterministic() {
        let bytes = b"blob-bytes";
        let pack = test_pack(bytes);
        let sha = sha256_hex(bytes);
        let blobs = vec![Blob {
            sha256: sha,
            bytes: bytes.to_vec(),
            ext: "bin".to_string(),
        }];
        let encoded = encode_pack(&pack, &blobs).expect("encode");
        let encoded2 = encode_pack(&pack, &blobs).expect("encode2");
        assert_eq!(encoded, encoded2);
        let (decoded, decoded_blobs) = decode_pack(&encoded).expect("decode");
        assert_eq!(decoded, pack);
        assert_eq!(decoded_blobs, blobs);
    }

    #[test]
    fn tampered_blob_and_trailer_rejected() {
        let bytes = b"blob-bytes";
        let pack = test_pack(bytes);
        let blobs = vec![Blob {
            sha256: sha256_hex(bytes),
            bytes: bytes.to_vec(),
            ext: "bin".to_string(),
        }];
        let encoded = encode_pack(&pack, &blobs).expect("encode");
        // 翻转 blob 区一个字节（尾部摘要会先失败，再改尾部摘要验证 blob sha 校验）。
        let mut bad = encoded.clone();
        let index_len = u32::from_le_bytes([bad[8], bad[9], bad[10], bad[11]]) as usize;
        let base = align8(PACK_HEADER_LEN + index_len);
        bad[base] ^= 0x01;
        assert!(decode_pack(&bad).is_err());
        // 只改尾部摘要
        let mut bad_trailer = encoded.clone();
        let last = bad_trailer.len() - 1;
        bad_trailer[last] ^= 0x01;
        assert!(decode_pack(&bad_trailer).is_err());
        // 魔数
        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'X';
        assert!(decode_pack(&bad_magic).is_err());
    }

    #[test]
    fn bad_checksum_or_missing_blob_rejected() {
        let bytes = b"blob-bytes";
        let mut pack = test_pack(bytes);
        pack.checksum = "xx".repeat(32);
        assert!(encode_pack(&pack, &[]).is_err());
        let pack = test_pack(bytes);
        assert!(encode_pack(&pack, &[]).is_err());
    }
}
