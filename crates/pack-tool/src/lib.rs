//! `pack-tool` 库入口：供内容转换器与测试复用。
//!
//! 二进制入口仍是 `src/main.rs`（ROM → 资产包的 IO 层）；本库提供
//! NES 内容到 `game_core::content::ContentPack` 的转换（Task 3）与字段级等价比较（Task 4）。

pub mod convert;
pub mod equivalence;
