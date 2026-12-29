//! 引擎内核语义层（方案 B）：规则无关的视口/相机/地图/活动状态。
//!
//! 本 crate 只依赖 `game-domain`（纯值对象）；不依赖规则内核、内容数据、
//! 呈现契约/后端或平台。相机、模式与投影只提供规则无关的机制与纯函数：
//! 游戏专属输入（例如房间是否有滚动表的 `CameraTarget.room_has_scrolls`）
//! 由调用方传入，不在本层持有具体玩法规则。`game-core` 当前不依赖本 crate，
//! 本 crate 的消费者是 `game-app` 与 `game-render`。

#![forbid(unsafe_code)]

pub mod camera;
pub mod map;
pub mod mode;
pub mod viewport;

pub use camera::{
    Camera, CameraConfig, CameraLock, CameraRules, CameraState, CameraTarget, CameraVelocityCaps, ExtendedBound,
    ScrollRegion,
};
pub use map::{project_minimap, MapProjection, MAP_GRID};
pub use mode::{Activity, GameMode, InGamePhase};
pub use viewport::{ViewportGeometry, FRAMEBUFFER_HEIGHT, NES_VIEWPORT, WIDESCREEN_VIEWPORT};
