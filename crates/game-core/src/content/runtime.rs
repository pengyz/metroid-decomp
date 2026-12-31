//! 运行时内容包安装（Task 5）：已编译的 `ContentPack` 作为规则内核的唯一内容源。
//!
//! 本模块不含 I/O：由装配层（`game-app`/`game-pc`）读取并解码内容包后调用
//! [`install_content_pack`]。规则内核的房间/内容视图只读取已安装的内容包。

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
    let mut guard = store().write().unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(Arc::new(pack));
    Ok(())
}

/// 取已安装的运行时内容包；未安装时返回 `None`。
#[must_use]
pub fn installed_content_pack() -> Option<Arc<ContentPack>> {
    #[cfg(test)]
    ensure_test_content_pack();
    store().read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// 单元测试用：首次访问内容视图时把真实资产转换并安装为测试内容包。
///
/// 仅 `cfg(test)` 生效；集成测试与产品装配层仍显式调用 [`install_content_pack`]。
#[cfg(test)]
fn ensure_test_content_pack() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let already = store()
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some();
        if already {
            return;
        }
        let bundle = game_data::test_support::ensure_test_content_bundle()
            .unwrap_or_else(|err| panic!("测试内容包准备失败：{err}"));
        let json = std::fs::read_to_string(bundle.join("content.json"))
            .unwrap_or_else(|err| panic!("读取测试内容包失败：{err}"));
        let pack: ContentPack = serde_json::from_str(&json).unwrap_or_else(|err| panic!("解析测试内容包失败：{err}"));
        install_content_pack(pack).unwrap_or_else(|err| panic!("测试内容包安装失败：{err}"));
    });
}

/// 是否已安装运行时内容包。
#[must_use]
pub fn is_content_pack_installed() -> bool {
    installed_content_pack().is_some()
}

/// 卸载运行时内容包（测试隔离用；生产代码不应调用）。
#[doc(hidden)]
pub fn clear_content_pack() {
    let mut guard = store().write().unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = None;
}
