//! 视口几何（逻辑像素宽×高）：引擎相机与呈现契约共享的可见窗口描述。

/// 逻辑帧缓冲高度（NES NTSC 256×240 的帧缓冲高度；可见窗口在其内垂直居中裁剪）。
pub const FRAMEBUFFER_HEIGHT: u16 = 240;

/// 可见视口几何（逻辑像素，宽×高）。**可见窗口**宽 `width`、高 `height`；
/// 帧缓冲宽 `width`、高固定 [`FRAMEBUFFER_HEIGHT`]（240）。默认 NES 256×224 时
/// 可见窗口裁去上下各 8 行（`y_first=8`）；宽屏 384×224 对应帧缓冲 384×240。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportGeometry {
    pub width: u16,
    pub height: u16,
}

/// NES 可见窗口（256×224，帧缓冲 256×240，`y_first=8`）。
pub const NES_VIEWPORT: ViewportGeometry = ViewportGeometry {
    width: 256,
    height: 224,
};
/// 宽屏可见窗口（384×224，帧缓冲 384×240，`y_first=8`）。
pub const WIDESCREEN_VIEWPORT: ViewportGeometry = ViewportGeometry {
    width: 384,
    height: 224,
};

impl Default for ViewportGeometry {
    fn default() -> Self {
        NES_VIEWPORT
    }
}

impl ViewportGeometry {
    /// 构造视口几何（不做校验；校验用 [`Self::is_valid`] / [`Self::parse`]）。
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// 可见窗口在帧缓冲中的首行（居中裁剪）。宽度为 0、高度超过帧缓冲或余量非偶数
    /// （不能居中）时返回 `None`。
    pub fn y_first(self) -> Option<u16> {
        if self.width == 0 {
            return None;
        }
        let slack = FRAMEBUFFER_HEIGHT.checked_sub(self.height)?;
        if slack % 2 != 0 {
            return None;
        }
        Some(slack / 2)
    }

    /// 是否为可渲染的合法视口几何。
    pub fn is_valid(self) -> bool {
        self.y_first().is_some()
    }

    /// 解析 `"<width>x<height>"`（小写 x，十进制像素）；非法/不能居中裁剪返回 `None`。
    pub fn parse(s: &str) -> Option<Self> {
        let (w, h) = s.split_once('x')?;
        let width = w.parse::<u16>().ok()?;
        let height = h.parse::<u16>().ok()?;
        let geometry = Self { width, height };
        geometry.is_valid().then_some(geometry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nes_and_widescreen_geometry_are_valid_and_centered() {
        assert_eq!(NES_VIEWPORT.y_first(), Some(8));
        assert!(NES_VIEWPORT.is_valid());
        assert_eq!(WIDESCREEN_VIEWPORT.y_first(), Some(8));
        assert_eq!(ViewportGeometry::default(), NES_VIEWPORT);
        assert_eq!(ViewportGeometry::new(384, 240).y_first(), Some(0));
        assert_eq!(ViewportGeometry::new(0, 224).y_first(), None);
        assert_eq!(ViewportGeometry::new(384, 239).y_first(), None);
        assert!(!ViewportGeometry::new(384, 241).is_valid());
    }

    #[test]
    fn parse_accepts_only_valid_lowercase_x_geometry() {
        assert_eq!(ViewportGeometry::parse("256x224"), Some(NES_VIEWPORT));
        assert_eq!(ViewportGeometry::parse("384x224"), Some(WIDESCREEN_VIEWPORT));
        assert_eq!(ViewportGeometry::parse("384X224"), None);
        assert_eq!(ViewportGeometry::parse("384"), None);
        assert_eq!(ViewportGeometry::parse("0x224"), None);
        assert_eq!(ViewportGeometry::parse("384x239"), None);
    }
}
