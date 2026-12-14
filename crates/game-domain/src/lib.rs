//! 领域模型：本作「唯一真源」的状态类型（`docs/design/modern-architecture-foundation.md` §2.2/§3）。
//!
//! 准入条件（`data/status/layer-ledger.json` 登记为 `domain`，依据本文件与设计文档）：
//!
//! - **零依赖**：不依赖 `game-core`（规则）、`game-data`（ROM 表镜像）、`game-leaf`（引擎原语）、
//!   任何平台或呈现 crate。
//! - **不含机器概念**：不出现地址、寄存器、bank、OAM、PPU、扫描线、帧计数等词汇。
//!   「把领域态投影成某台机器的内存布局」是 `fidelity` 投影层的职责；「规则怎么推进状态」是
//!   `game-core` 的职责。
//! - **不含屏幕坐标**：本层只有世界格与范围；视口、缩放、裁剪属呈现层。
//! - **纯数据 + 纯函数**：无 I/O、无时钟、无随机源、无全局可变状态。
//!
//! 首卡（D0）只落最小类型集：身份、能力、进度、世界格与范围。房间连接图、内容包与存档
//! schema 由后续卡补齐。

#![forbid(unsafe_code)]

pub mod ability;
pub mod ids;
pub mod progress;
pub mod world;

pub use ability::AbilitySet;
pub use ids::{AreaId, EntityId, RoomKey};
pub use progress::Progress;
pub use world::{MapCell, WorldExtent};
