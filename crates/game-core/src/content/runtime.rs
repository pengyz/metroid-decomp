//! 运行时内容包安装（Task 5）：已编译的 `ContentPack` 作为规则内核的唯一内容源。
//!
//! 本模块不含 I/O：由装配层（`game-app`/`game-pc`）读取并解码内容包后调用
//! [`install_content_pack`]。未安装时旧 `game-data` 资产路径仍可作为迁移期
//! 安全网（见 `room`/`world`/`map` 的 fallback 分支）。

use std::sync::{Arc, OnceLock, RwLock};

use super::ContentPack;

static RUNTIME_PACK: OnceLock<RwLock<Option<Arc<ContentPack>>>> = OnceLock::new();

fn store() -> &'static RwLock<Option<Arc<ContentPack>>> {
    RUNTIME_PACK.get_or_init(|| RwLock::new(None))
}

/// 安装运行时内容包（校验 schema/checksum/引用完整性；失败不替换已装内容）。
pub fn install_content_pack(pack: ContentPack) -> Result<(), String> {
    if let Err(errors) = pack.validate() {
        return Err(format!("内容包校验失败：{}", errors.join("; ")));
    }
    if !pack.verify_checksum() {
        return Err("内容包 canonical checksum 校验失败（未 reseal 或被修改）".to_string());
    }
    let mut guard = store().write().map_err(|_| "内容包运行时锁中毒".to_string())?;
    *guard = Some(Arc::new(pack));
    Ok(())
}

/// 取已安装的运行时内容包；未安装时返回 `None`。
#[must_use]
pub fn installed_content_pack() -> Option<Arc<ContentPack>> {
    store().read().ok().and_then(|guard| guard.clone())
}

/// 是否已安装运行时内容包。
#[must_use]
pub fn is_content_pack_installed() -> bool {
    installed_content_pack().is_some()
}

/// 卸载运行时内容包（测试隔离用；生产代码不应调用）。
#[doc(hidden)]
pub fn clear_content_pack() {
    if let Ok(mut guard) = store().write() {
        *guard = None;
    }
}
