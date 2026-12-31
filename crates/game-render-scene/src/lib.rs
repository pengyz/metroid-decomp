//! 共享场景投影/内容资产/调色板/标题呈现支持。
//!
//! 由 `game-render-modern`（默认）与 `game-render-nes`（`--index-face` 诊断）共享；
//! 不实现 `Renderer` 后端，只提供场景投影（`ModernSceneProjection`）与内容资产读取
//! （内容包优先、未安装回退 `game-data` 过渡）。

pub mod content_assets;
pub mod modern_frames;
pub mod oam_impl;
pub mod palette;
pub mod scene;
pub mod title;

pub use content_assets::install_content_assets;
pub use scene::ModernSceneProjection;

/// `Sprite.tile` 的高位标记：屏幕固定（忽略世界滚动 offset）的 8×8 小精灵。
pub const SMALL_SPRITE_FLAG: u16 = 0x0100;
