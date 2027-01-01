//! 中立呈现层：语义场景描述与渲染接口（不依赖任何具体后端）。

#![forbid(unsafe_code)]

pub mod renderer;
pub mod scene;
pub mod view;

pub use game_core::content::{
    AssetKind, AssetRef, AssetSource, BBox, ContentPack, Frame as FrameDef, FrameElement, FrameTable, RoomGraph,
    CONTENT_SCHEMA_VERSION, NES_ENEMY_SPRITES_ASSET_ID_BASE, NES_GFX_INFO_ASSET_ID, NES_INTRO_SCREEN_ASSET_ID,
    NES_INTRO_STARS_DATA_ASSET_ID, NES_INTRO_STAR_PALETTES_ASSET_ID, NES_PALETTE_ASSET_ID_BASE, NES_PAL_DATA_ASSET_ID,
    NES_PAL_OFFS_ASSET_ID, NES_RUNTIME_PACK_ASSET_ID, NES_SPRITES_ASSET_ID, NES_START_SCREEN_ASSET_ID,
    NES_TILESET_ASSET_ID, PROJECT_ASSET_ID_BASE,
};
pub use game_core::sound::ToneWrite;
pub use game_core::{DoorKind, DoorSide, Facing, ModernAim, ModernPose, ShotDirection, TileRef};

pub use game_core::viewport::{ViewportGeometry, FRAMEBUFFER_HEIGHT, NES_VIEWPORT, WIDESCREEN_VIEWPORT};

pub use renderer::{crop_visible_rgb, AudioRenderer, Renderer};
pub use scene::{
    CameraOffset, ColorRect, Frame, Overlay, Rgb, Scene, Sprite, SpriteOverlay, TextOverlay, TileGrid, WideView,
    WorldPage,
};
pub use view::{
    DoorView, ElevatorView, EnemyExplosionView, EnemyView, EnteringView, IntroView, ItemView, MenuSelection, MenuView,
    PageGrid, PlayerView, ProjectileView, SceneProjection, SceneView, ScreenKind, ScreenView, SkreeProjectileView,
    StatueView, TitleView,
};
