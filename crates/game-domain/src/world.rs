//! 世界空间：格坐标与范围。
//!
//! 领域层不认识屏幕坐标、视口几何、缩放；但持有世界格坐标（`MapCell`）与世界像素
//! 滚动偏移（`Viewport.scroll_x`/`scroll_y`——相机/滚屏逻辑的输入，不是屏幕映射）。
//! 一个格在保真呈现里对应原版的一个 16×16 单元；在现代呈现里对应多大、是否被裁切，
//! 全部由呈现层决定。

/// 世界格坐标（格为单位，原点在原版世界左上角）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MapCell {
    /// 横向格号。
    pub x: u16,
    /// 纵向格号。
    pub y: u16,
}

impl MapCell {
    /// 构造格坐标。
    #[must_use]
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }

    /// 原点。
    #[must_use]
    pub const fn origin() -> Self {
        Self::new(0, 0)
    }

    /// 平移（饱和，避免领域层溢出）。
    #[must_use]
    pub const fn shifted(self, dx: i32, dy: i32) -> Self {
        Self {
            x: clamp_add(self.x, dx),
            y: clamp_add(self.y, dy),
        }
    }
}

const fn clamp_add(base: u16, delta: i32) -> u16 {
    let v = base as i64 + delta as i64;
    if v < 0 {
        0
    } else if v > u16::MAX as i64 {
        u16::MAX
    } else {
        v as u16
    }
}

/// 世界范围（格为单位）。`width == 0 || height == 0` 表示空范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WorldExtent {
    /// 横向格数。
    pub width: u16,
    /// 纵向格数。
    pub height: u16,
}

impl WorldExtent {
    /// 构造范围。
    #[must_use]
    pub const fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// 格总数（`u32` 以免 `u16` 相乘截断）。
    #[must_use]
    pub const fn cells(self) -> u32 {
        self.width as u32 * self.height as u32
    }

    /// 是否为空范围。
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// 是否包含某格。
    #[must_use]
    pub const fn contains(self, cell: MapCell) -> bool {
        cell.x < self.width && cell.y < self.height
    }
}

#[cfg(test)]
mod tests {
    use super::{MapCell, WorldExtent};

    #[test]
    fn cells_multiplies_without_truncation() {
        let e = WorldExtent::new(1000, 1000);
        assert_eq!(e.cells(), 1_000_000);
    }

    #[test]
    fn empty_extent_contains_nothing() {
        let e = WorldExtent::new(0, 10);
        assert!(e.is_empty());
        assert!(!e.contains(MapCell::origin()));
    }

    #[test]
    fn contains_is_half_open() {
        let e = WorldExtent::new(3, 2);
        assert!(e.contains(MapCell::new(2, 1)));
        assert!(!e.contains(MapCell::new(3, 1)));
        assert!(!e.contains(MapCell::new(0, 2)));
    }

    #[test]
    fn shifted_saturates_at_zero() {
        assert_eq!(MapCell::new(2, 3).shifted(-5, 1), MapCell::new(0, 4));
    }
}
