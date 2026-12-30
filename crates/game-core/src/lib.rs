//! 阶段 1 模拟内核骨架（确定性、无 I/O、无平台依赖）。

#![forbid(unsafe_code)]

pub mod camera;
pub mod collision;
pub mod content;
pub mod door;
pub mod elevator;
pub mod ending;
pub mod enemies;
pub mod flow;
pub mod hud;
pub mod input;
pub mod map;
pub mod mode;
pub mod password;
pub mod pickup;
pub mod player;
pub mod projectile;
pub mod room;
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

pub use camera::{
    Camera, CameraConfig, CameraLock, CameraRules, CameraState, CameraTarget, CameraVelocityCaps, ExtendedBound,
    ScrollRegion,
};
pub use map::{project_minimap, MapProjection, MAP_GRID};
pub use mode::{Activity, GameMode, InGamePhase};
pub use viewport::{ViewportGeometry, FRAMEBUFFER_HEIGHT, NES_VIEWPORT, WIDESCREEN_VIEWPORT};
