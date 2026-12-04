//! game-leaf —— 无跨模块依赖的叶子原语（B 路线第一刀，#374）。
//!
//! 只收 `arith`、`rng`、`gap` 三个叶子模块：不依赖 `game-core` 或任何外部 crate，
//! 由 `game-core` 以 `pub use` 引回原命名空间（`crate::arith/rng/gap` 语义不变）。

pub mod arith;
pub mod gap;
pub mod rng;
