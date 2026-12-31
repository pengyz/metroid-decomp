//! `pack-tool` 库入口：供内容转换器与测试复用。
//!
//! 二进制入口仍是 `src/main.rs`（ROM → 资产包 / 内容构建的 IO 层）；本库提供
//! NES 内容到 `game_core::content::ContentPack` 的转换（Task 3）、字段级等价比较
//! （Task 4）以及内容源编译/构建/内容包编码（Task 4.5）。

pub mod build;
pub mod convert;
pub mod equivalence;
pub mod graph;
pub mod reference;
pub use game_core::content::pack_format;
pub mod source;
