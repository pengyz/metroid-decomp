//! 引擎内核语义层（方案 B）：规则无关的视口/相机/地图/活动状态。
//!
//! 本 crate 只依赖 `game-domain`（纯值对象）；不依赖规则内核、内容数据、
//! 呈现契约/后端或平台。后续切片在此补充 RoomDefinition/RoomInstance、
//! AreaMapGrid/WorldData、CameraState/ScrollRegion、GameMode 与语义图层组织。

#![forbid(unsafe_code)]

pub mod camera;
pub mod map;
pub mod mode;
pub mod room;
pub mod viewport;

pub use camera::{
    Camera, CameraConfig, CameraLock, CameraRules, CameraState, CameraTarget, CameraVelocityCaps, ExtendedBound,
    ScrollRegion,
};
pub use map::{project_area_map, project_world_map, MapProjection, MAP_GRID};
pub use mode::{Activity, GameMode, InGamePhase};
pub use room::{AreaMapGrid, CellCoord, Explored, RoomDefinition, RoomDefinitionKey, RoomInstance, WorldData};
pub use viewport::{ViewportGeometry, FRAMEBUFFER_HEIGHT, NES_VIEWPORT, WIDESCREEN_VIEWPORT};
