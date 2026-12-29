//! 滚动与视口语义类型。
//!
//! 视口记录当前视野在房间内/世界图中的位置与滚动方向；具体像素呈现由呈现层负责。
//! 方向码到语义方向的映射只在装载/契约边界使用。

/// 滚动方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ScrollDirection {
    Up,
    Down,
    #[default]
    Left,
    Right,
}

impl ScrollDirection {
    /// 四个方向（与既有方向码 0/1/2/3 的顺序一致）。
    pub const ALL: [ScrollDirection; 4] = [
        ScrollDirection::Up,
        ScrollDirection::Down,
        ScrollDirection::Left,
        ScrollDirection::Right,
    ];

    /// 由边界方向码还原；超出 0..=3 返回 `None`。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(ScrollDirection::Up),
            1 => Some(ScrollDirection::Down),
            2 => Some(ScrollDirection::Left),
            3 => Some(ScrollDirection::Right),
            _ => None,
        }
    }

    /// 投影为边界方向码（0..=3）。
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            ScrollDirection::Up => 0,
            ScrollDirection::Down => 1,
            ScrollDirection::Left => 2,
            ScrollDirection::Right => 3,
        }
    }
}

/// 视口状态：滚屏偏移、世界图房间格坐标与滚动方向。
///
/// `scroll_x`/`scroll_y` 是当前视野的像素级偏移，`map_x`/`map_y` 是 32×32 世界图坐标；
/// 二者不变量由滚屏/切房规则维护，彼此独立存储。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Viewport {
    /// 横向视野偏移（世界像素，u16 以便未来宽于 256px 的房间；NES 规则仍维护 0..=255 页语义）。
    pub scroll_x: u16,
    /// 纵向视野偏移（世界像素，u16 以便未来高于 240px 的房间；NES 规则仍维护 0..=239 页语义）。
    pub scroll_y: u16,
    /// 世界图横向坐标。
    pub map_x: u8,
    /// 世界图纵向坐标。
    pub map_y: u8,
    /// 当前滚动方向。
    pub direction: ScrollDirection,
}

#[cfg(test)]
mod tests {
    use super::{ScrollDirection, Viewport};

    #[test]
    fn direction_codes_map_to_four_semantic_directions() {
        assert_eq!(ScrollDirection::from_code(0), Some(ScrollDirection::Up));
        assert_eq!(ScrollDirection::from_code(1), Some(ScrollDirection::Down));
        assert_eq!(ScrollDirection::from_code(2), Some(ScrollDirection::Left));
        assert_eq!(ScrollDirection::from_code(3), Some(ScrollDirection::Right));
        assert_eq!(ScrollDirection::from_code(4), None);
        assert_eq!(ScrollDirection::from_code(255), None);
    }

    #[test]
    fn direction_code_round_trips_for_all_directions() {
        for direction in ScrollDirection::ALL {
            assert_eq!(ScrollDirection::from_code(direction.code()), Some(direction));
        }
        assert_eq!(ScrollDirection::ALL.map(ScrollDirection::code), [0, 1, 2, 3]);
    }

    #[test]
    fn default_viewport_is_zeroed_and_left_direction() {
        let viewport = Viewport::default();
        assert_eq!(viewport.scroll_x, 0);
        assert_eq!(viewport.scroll_y, 0);
        assert_eq!(viewport.map_x, 0);
        assert_eq!(viewport.map_y, 0);
        assert_eq!(viewport.direction, ScrollDirection::Left);
    }

    #[test]
    fn viewport_keeps_axes_and_direction_independent() {
        let viewport = Viewport {
            scroll_x: 7,
            scroll_y: 3,
            map_x: 12,
            map_y: 4,
            direction: ScrollDirection::Right,
        };
        assert_eq!(viewport.scroll_x, 7);
        assert_eq!(viewport.map_x, 12);
        assert_eq!(viewport.scroll_y, 3);
        assert_eq!(viewport.map_y, 4);
        assert_eq!(viewport.direction, ScrollDirection::Right);
    }
}
