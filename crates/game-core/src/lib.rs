//! 阶段 1 模拟内核骨架（确定性、无 I/O、无平台依赖）。

#![forbid(unsafe_code)]

pub mod ability;
pub mod camera;
pub mod collision;
pub mod content;
pub mod door;
pub mod elevator;
pub mod ending;
pub mod enemies;
pub mod event;
pub mod flow;
pub mod hash;
pub mod hud;
pub mod ids;
pub mod input;
pub mod item;
pub mod map;
pub mod minimap;
pub mod mode;
pub mod modern_input;
pub mod modern_map;
pub mod password;
pub mod pickup;
pub mod player;
pub mod progress;
pub mod projectile;
pub mod room;
pub mod save;
pub mod scroll;
pub mod sim;
pub mod solid;
pub mod sound;
pub mod statues;
pub mod tile_blast;
pub mod tourian;
pub mod viewport;
pub mod weapons;
pub mod world;

pub use ability::AbilitySet;
pub use camera::{
    Camera, CameraConfig, CameraLock, CameraRules, CameraState, CameraTarget, CameraVelocityCaps, ExtendedBound,
    ScrollRegion,
};
pub use door::{DoorKind, DoorSide, DoorState};
pub use elevator::{ElevatorDestination, ElevatorPhase, ElevatorState};
pub use enemies::EnemyStatus;
pub use event::GameEvent;
pub use hud::Hud;
pub use ids::{AreaId, EntityId, RoomKey};
pub use input::{Buttons, InputFrame, InputIntent};
pub use item::{ItemHistory, ItemId, ItemKind, PowerUpSlot};
pub use minimap::{project_minimap, MapProjection, MAP_GRID};
pub use mode::{Activity, GameMode, InGamePhase, Mode};
pub use modern_input::{EdgeDecoder, InputBuffer, InputEdges, ModernButton, DEFAULT_BUFFER_FRAMES};
pub use modern_map::{
    project_modern_map, room_cells_for_cell, MapRoomKind, ModernMapProjection, ModernMapRoom, ABILITY_TOTAL,
    MODERN_MAP_CELL_PX,
};
pub use password::{
    PasswordBytes, PasswordChars, PasswordCodec, PasswordData, PasswordValidation, NAR_PASSWORD_TABLE,
    PASSWORD_AGE_BYTES, PASSWORD_BYTE_COUNT, PASSWORD_CHAR_COUNT, PASSWORD_GRID, PASSWORD_GRID_COLS, PASSWORD_GRID_LEN,
    PASSWORD_GRID_ROWS, PASSWORD_ITEM_BYTES,
};
pub use player::{DamageSource, Facing, Health, PlayerAction, PlayerSnapshot, Position};
pub use player::{DiagonalAim, ModernAim, ModernInput, ModernPose, ShotDirection};
pub use progress::{Progress, ProgressState, StatueKind};
pub use projectile::ProjectileState;
pub use room::{RoomCell, RoomLayout, TileRef};
pub use save::{
    check_slot, RunState, SaveError, SaveSnapshotV4, SaveStorage, SaveWorldData, SAVE_MAGIC, SAVE_SCHEMA_VERSION,
    SAVE_SLOT_COUNT,
};
pub use scroll::{ScrollDirection, Viewport};
pub use sound::{AudioEvent, MusicId, SfxChannel, SfxId, SoundFrame, SoundRequest, ToneWrite};
pub use viewport::{ViewportGeometry, FRAMEBUFFER_HEIGHT, NES_VIEWPORT, WIDESCREEN_VIEWPORT};
pub use world::{MapCell, Minimap, WorldExtent};
