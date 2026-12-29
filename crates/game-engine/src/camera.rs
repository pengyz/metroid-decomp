//! 现代相机：房间内跟随（边界夹取、死区、平滑），世界像素坐标。
//!
//! 相机位置为世界像素（房间左上角为原点），与 NES 页滚动解耦；
//! `game-domain::Viewport.scroll_x/scroll_y`（u16）是滚屏/相机输入，
//! 本模块是应用/呈现层的现代相机状态，不写回 NES 像素坐标，不进 sim tick。

use crate::viewport::ViewportGeometry;

/// 相机跟随配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraConfig {
    /// 死区半宽（像素）：目标与相机中心水平距离不超过该值时不移动。
    pub deadzone_x: u16,
    /// 死区半高（像素）。
    pub deadzone_y: u16,
    /// 平滑除数：`<= 1` 立即对齐；`> 1` 每帧向目标移动 `ceil(diff / smoothing)` 像素。
    pub smoothing: u16,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            deadzone_x: 0,
            deadzone_y: 0,
            smoothing: 1,
        }
    }
}

/// 相机位置（世界像素，视口左上角）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Camera {
    pub position_x: u16,
    pub position_y: u16,
}

impl Camera {
    pub const fn new(position_x: u16, position_y: u16) -> Self {
        Self { position_x, position_y }
    }

    /// 跟随目标点（世界像素，通常为玩家中心）：相机中心朝目标居中，
    /// 夹取到 [0, room - viewport]（房间小于视口时为 0），应用死区与平滑。
    pub fn follow(
        &mut self,
        target_x: u16,
        target_y: u16,
        room_width: u16,
        room_height: u16,
        viewport: ViewportGeometry,
        config: CameraConfig,
    ) {
        let max_x = room_width.saturating_sub(viewport.width);
        let max_y = room_height.saturating_sub(viewport.height);
        let center_x = self.position_x.saturating_add(viewport.width / 2);
        let center_y = self.position_y.saturating_add(viewport.height / 2);

        let desired_x = if in_deadzone(target_x, center_x, config.deadzone_x) {
            self.position_x
        } else {
            target_x.saturating_sub(viewport.width / 2).min(max_x)
        };
        let desired_y = if in_deadzone(target_y, center_y, config.deadzone_y) {
            self.position_y
        } else {
            target_y.saturating_sub(viewport.height / 2).min(max_y)
        };

        self.position_x = step_toward(self.position_x, desired_x, config.smoothing.max(1)).min(max_x);
        self.position_y = step_toward(self.position_y, desired_y, config.smoothing.max(1)).min(max_y);
    }
}

fn in_deadzone(target: u16, center: u16, deadzone: u16) -> bool {
    target.abs_diff(center) <= deadzone
}

fn step_toward(current: u16, desired: u16, smoothing: u16) -> u16 {
    if smoothing <= 1 || current == desired {
        return desired;
    }
    let diff = i32::from(desired) - i32::from(current);
    let step = (diff.abs() + i32::from(smoothing) - 1) / i32::from(smoothing);
    let step = step.max(1);
    if diff > 0 {
        (i32::from(current) + step).min(i32::from(desired)) as u16
    } else {
        (i32::from(current) - step).max(i32::from(desired)) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewport::{NES_VIEWPORT, WIDESCREEN_VIEWPORT};

    #[test]
    fn follow_centers_target_and_clamps_to_room_bounds() {
        let mut camera = Camera::default();
        let config = CameraConfig::default();
        // 房间 512×480，视口 256×224：目标中心 256,240 → 相机 (128,128)。
        camera.follow(256, 240, 512, 480, NES_VIEWPORT, config);
        assert_eq!((camera.position_x, camera.position_y), (128, 128));
        // 目标贴左上 → 夹取到 0。
        camera.follow(0, 0, 512, 480, NES_VIEWPORT, config);
        assert_eq!((camera.position_x, camera.position_y), (0, 0));
        // 目标贴右下 → 夹取到 room - viewport = (256, 256)。
        camera.follow(511, 479, 512, 480, NES_VIEWPORT, config);
        assert_eq!((camera.position_x, camera.position_y), (256, 256));
    }

    #[test]
    fn follow_clamps_to_zero_when_room_is_narrower_than_viewport() {
        let mut camera = Camera::new(0, 0);
        camera.follow(200, 200, 256, 224, NES_VIEWPORT, CameraConfig::default());
        assert_eq!((camera.position_x, camera.position_y), (0, 0));
        camera.follow(200, 200, 100, 100, NES_VIEWPORT, CameraConfig::default());
        assert_eq!((camera.position_x, camera.position_y), (0, 0));
    }

    #[test]
    fn deadzone_holds_camera_until_target_leaves_it() {
        let mut camera = Camera::default();
        let config = CameraConfig {
            deadzone_x: 16,
            deadzone_y: 16,
            smoothing: 1,
        };
        // 视口中心 (128,112)；目标偏移 (10,10) 在死区内 → 不动。
        camera.follow(138, 122, 512, 480, NES_VIEWPORT, config);
        assert_eq!((camera.position_x, camera.position_y), (0, 0));
        // 水平偏移 30 > 16 → 水平跟随到 160-128=32；垂直偏移 10 仍在死区内。
        camera.follow(160, 122, 512, 480, NES_VIEWPORT, config);
        assert_eq!((camera.position_x, camera.position_y), (32, 0));
    }

    #[test]
    fn smoothing_moves_toward_desired_position_gradually() {
        let mut camera = Camera::default();
        let config = CameraConfig {
            deadzone_x: 0,
            deadzone_y: 0,
            smoothing: 4,
        };
        // 目标中心 256 → 期望相机 x=128；平滑除数 4 → 每帧 ceil(128/4)=32。
        camera.follow(256, 112, 512, 480, NES_VIEWPORT, config);
        assert_eq!(camera.position_x, 32);
        camera.follow(256, 112, 512, 480, NES_VIEWPORT, config);
        assert!(camera.position_x > 32 && camera.position_x < 128);
        for _ in 0..16 {
            camera.follow(256, 112, 512, 480, NES_VIEWPORT, config);
        }
        assert_eq!(camera.position_x, 128);
        // 到达后保持。
        camera.follow(256, 112, 512, 480, NES_VIEWPORT, config);
        assert_eq!(camera.position_x, 128);
    }

    #[test]
    fn widescreen_viewport_reduces_maximum_camera_offset() {
        let mut camera = Camera::default();
        let config = CameraConfig::default();
        // 房间宽 512、宽屏视口 384 → 最大偏移 128（而非 NES 的 256）。
        camera.follow(511, 112, 512, 480, WIDESCREEN_VIEWPORT, config);
        assert_eq!(camera.position_x, 128);
    }
}
