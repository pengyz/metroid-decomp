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
//! 首卡（D0）落最小类型集；阶段 1 增输入/模式/玩家/事件/房间格语义值对象。

#![forbid(unsafe_code)]

pub mod ability;
pub mod door;
pub mod elevator;
pub mod enemy;
pub mod event;
pub mod hash;
pub mod hud;
pub mod ids;
pub mod input;
pub mod item;
pub mod map;
pub mod mode;
pub mod password;
pub mod player;
pub mod progress;
pub mod projectile;
pub mod room;
pub mod room_graph;
pub mod save;
pub mod scroll;
pub mod sound;
pub mod world;

pub use ability::AbilitySet;
pub use door::{DoorKind, DoorSide, DoorState};
pub use elevator::{ElevatorDestination, ElevatorPhase, ElevatorState};
pub use enemy::EnemyStatus;
pub use event::GameEvent;
pub use hud::Hud;
pub use ids::{AreaId, EntityId, RoomKey};
pub use input::{Buttons, InputFrame, InputIntent};
pub use item::{ItemHistory, ItemId, ItemKind, PowerUpSlot};
pub use map::{project_area_map, MapProjection, MAP_GRID};
pub use mode::Mode;
pub use password::{
    PasswordBytes, PasswordChars, PasswordCodec, PasswordData, PasswordValidation, NAR_PASSWORD_TABLE,
    PASSWORD_AGE_BYTES, PASSWORD_BYTE_COUNT, PASSWORD_CHAR_COUNT, PASSWORD_GRID, PASSWORD_GRID_COLS, PASSWORD_GRID_LEN,
    PASSWORD_GRID_ROWS, PASSWORD_ITEM_BYTES,
};
pub use player::{DamageSource, Facing, Health, PlayerAction, Position};
pub use progress::{Progress, ProgressState, StatueKind};
pub use projectile::ProjectileState;
pub use room::{RoomCell, RoomLayout, TileRef};
pub use room_graph::{LayerScroll, RoomBackground, RoomEdge, RoomGraph, RoomLayer, RoomMetadata, RoomType};
pub use save::{
    check_slot, PlayerSnapshot, SaveError, SaveSnapshotV1, SaveStorage, SAVE_MAGIC, SAVE_SCHEMA_VERSION,
    SAVE_SLOT_COUNT,
};
pub use scroll::{ScrollDirection, Viewport};
pub use sound::{MusicId, SfxChannel, SfxId, SoundFrame, SoundRequest, ToneWrite};
pub use world::{MapCell, WorldExtent};
