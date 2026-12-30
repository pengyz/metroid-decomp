//! 现代相机：房间内跟随（边界夹取、死区、平滑），世界像素坐标。
//!
//! 相机位置为世界像素（房间左上角为原点），与 NES 页滚动解耦；
//! `crate::scroll::Viewport.scroll_x/scroll_y`（u16）是滚屏/相机输入，
//! 本模块是应用/呈现层的现代相机状态，不写回 NES 像素坐标，不进 sim tick。

use crate::viewport::{ViewportGeometry, NES_VIEWPORT};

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

/// 相机状态（期望位置、显示位置与速度，房间像素坐标）。
///
/// 对应 MZM：`desired_*` 是规则算出的 `gCamera.xPosition/yPosition`，
/// `displayed_*` 是实际屏幕偏移 `gBg1XPosition/gBg1YPosition`；
/// 速度帽只限制 `displayed_*` 向 `desired_*` 的每帧位移。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CameraState {
    pub desired_x: i32,
    pub desired_y: i32,
    pub displayed_x: i32,
    pub displayed_y: i32,
    pub velocity_x: i32,
    pub velocity_y: i32,
}

/// 相机每帧位移（速度）帽：正值受 `right`/`down` 约束，负值受 `left`/`up` 约束。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraVelocityCaps {
    pub left: i32,
    pub right: i32,
    pub up: i32,
    pub down: i32,
}

impl Default for CameraVelocityCaps {
    /// MZM 默认速度帽：±`EIGHTH_BLOCK_SIZE` = 8 子像素 = 2 可见像素
    ///（`refs/mzm/include/types.h`：`SUB_PIXEL_RATIO=4`、`PIXEL_PER_BLOCK=16`、
    /// `BLOCK_SIZE=64`、`EIGHTH_BLOCK_SIZE=8`）。
    fn default() -> Self {
        Self {
            left: -2,
            right: 2,
            up: -2,
            down: 2,
        }
    }
}

impl CameraVelocityCaps {
    pub const fn new(left: i32, right: i32, up: i32, down: i32) -> Self {
        Self { left, right, up, down }
    }

    /// 水平位移限速（负向用 `left`、正向用 `right`）。
    pub fn clamp_x(self, velocity: i32) -> i32 {
        if velocity > 0 {
            velocity.min(self.right)
        } else {
            velocity.max(self.left)
        }
    }

    /// 垂直位移限速（负向用 `up`、正向用 `down`）。
    pub fn clamp_y(self, velocity: i32) -> i32 {
        if velocity > 0 {
            velocity.min(self.down)
        } else {
            velocity.max(self.up)
        }
    }
}

impl CameraState {
    pub const fn new(position_x: i32, position_y: i32) -> Self {
        Self {
            desired_x: position_x,
            desired_y: position_y,
            displayed_x: position_x,
            displayed_y: position_y,
            velocity_x: 0,
            velocity_y: 0,
        }
    }

    /// 向期望位置移动一帧：先记录期望位置，再把显示位置向它推进一帧，
    /// 每帧位移按速度帽限制并记录实际速度。
    ///
    /// 对应 MZM `ScrollScreen`：`gCamera.xPosition = desired`；
    /// 仅 `gBg1` 显示偏移受 `gScrollingVelocityCaps` 限速。
    pub fn step_toward(&mut self, desired_x: i32, desired_y: i32, caps: CameraVelocityCaps) {
        self.desired_x = desired_x;
        self.desired_y = desired_y;
        let velocity_x = caps.clamp_x(desired_x - self.displayed_x);
        let velocity_y = caps.clamp_y(desired_y - self.displayed_y);
        self.velocity_x = velocity_x;
        self.velocity_y = velocity_y;
        self.displayed_x += velocity_x;
        self.displayed_y += velocity_y;
    }
}

/// 扩展边界方向：破坏可破坏块或乘电梯时可放宽的滚动边界。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtendedBound {
    XStart,
    XEnd,
    YStart,
    YEnd,
}

/// 滚屏区域：相机位置允许的房间像素矩形（含端点）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScrollRegion {
    pub x_start: i32,
    pub y_start: i32,
    pub x_end: i32,
    pub y_end: i32,
    /// 可破坏块所在方格坐标（`None` = 没有可破坏块扩展）。
    pub breakable_x: Option<u16>,
    pub breakable_y: Option<u16>,
    /// 可破坏块破坏/电梯使用时可放宽的边界方向。
    pub extended_direction: Option<ExtendedBound>,
    /// 放宽后的边界值（房间像素）。
    pub extended_value: Option<i32>,
}

impl ScrollRegion {
    pub const fn new(x_start: i32, y_start: i32, x_end: i32, y_end: i32) -> Self {
        Self {
            x_start,
            y_start,
            x_end,
            y_end,
            breakable_x: None,
            breakable_y: None,
            extended_direction: None,
            extended_value: None,
        }
    }

    /// 目标是否落在区域边界内（含端点）。
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.x_start <= x && x <= self.x_end && self.y_start <= y && y <= self.y_end
    }

    /// 把边界夹取到房间可滚动范围（两侧各留 `padding` 像素）。
    pub fn clamped(&self, room_width: i32, room_height: i32, padding_x: i32, padding_y: i32) -> Self {
        Self {
            x_start: self.x_start.max(padding_x),
            y_start: self.y_start.max(padding_y),
            x_end: self.x_end.min((room_width - padding_x).max(0)),
            y_end: self.y_end.min((room_height - padding_y).max(0)),
            ..*self
        }
    }

    /// 应用扩展边界（可破坏块已破坏或电梯使用中时）。
    pub fn extended(&self, direction: ExtendedBound, value: i32) -> Self {
        let mut region = *self;
        match direction {
            ExtendedBound::XStart => region.x_start = value,
            ExtendedBound::XEnd => region.x_end = value,
            ExtendedBound::YStart => region.y_start = value,
            ExtendedBound::YEnd => region.y_end = value,
        }
        region
    }

    /// 区域内的期望相机 X（对应 MZM `ScrollProcessX`）。
    pub fn camera_x(&self, target_x: i32, anchor_x: i32, viewport_width: i32) -> i32 {
        if target_x < self.x_start + anchor_x {
            self.x_start
        } else if target_x <= self.x_end - anchor_x {
            target_x - anchor_x
        } else {
            self.x_end - viewport_width
        }
    }

    /// 区域内的期望相机 Y（对应 MZM `ScrollProcessY`）。
    pub fn camera_y(&self, target_y: i32, anchor_y: i32, viewport_height: i32) -> i32 {
        if target_y < self.y_start + anchor_y {
            self.y_start
        } else if target_y > self.y_end - (viewport_height - anchor_y) {
            if self.y_end - viewport_height < self.y_start {
                self.y_start
            } else {
                self.y_end - viewport_height
            }
        } else {
            target_y - anchor_y
        }
    }
}

/// 锁屏方式（对应 MZM `gLockScreen.lock`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraLock {
    #[default]
    None,
    /// 相机看向固定位置。
    Position { x: i32, y: i32 },
    /// 相机看向目标与固定位置的中点。
    Middle { x: i32, y: i32 },
}

/// 相机取景目标（房间像素坐标）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraTarget {
    pub x: i32,
    pub y: i32,
    pub room_width: i32,
    pub room_height: i32,
    /// 变形球等低位姿态：垂直取景偏移（MZM `gScreenYOffset` 语义）。
    pub morphing: bool,
    /// 房间是否声明了滚动区域（MZM `gCurrentRoomEntry.scrollsFlag ==
    /// ROOM_SCROLLS_FLAG_HAS_SCROLLS`）：有滚动区域的房间走 `ScrollProcess`，
    /// 变形球垂直偏移只在无滚动区域的房间（`ScrollWithNoScrollsY`）生效。
    pub room_has_scrolls: bool,
}

/// 现代相机规则集（MZM 语义）：最多两个生效区域取平均、速度帽、锁屏、
/// 无区域时按锚点居中、变形球垂直偏移（房间级 `room_has_scrolls` 为 false 时）。
///
/// 当前无生产消费者：`game-app::session` 仍使用 [`crate::camera::Camera::follow`]，
/// 本规则集与 [`CameraTarget`] 目前只在测试中驱动；接入规则相机时由调用方按
/// 房间 scrollsFlag 填充 `CameraTarget.room_has_scrolls`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraRules {
    pub viewport_width: u16,
    pub viewport_height: u16,
    /// 水平锚点百分比（默认 50）。
    pub anchor_x_percent: u8,
    /// 垂直锚点百分比（默认 60）。
    pub anchor_y_percent: u8,
    pub padding_x: i32,
    pub padding_y: i32,
    pub velocity_caps: CameraVelocityCaps,
    pub lock: CameraLock,
    /// 变形球时的垂直取景偏移（像素，默认 8 = 半格）。
    pub morph_offset_y: i32,
}

impl Default for CameraRules {
    fn default() -> Self {
        Self {
            viewport_width: NES_VIEWPORT.width,
            viewport_height: NES_VIEWPORT.height,
            anchor_x_percent: 50,
            anchor_y_percent: 60,
            padding_x: 16,
            padding_y: 16,
            velocity_caps: CameraVelocityCaps::default(),
            lock: CameraLock::None,
            morph_offset_y: 8,
        }
    }
}

impl CameraRules {
    /// 水平锚点像素（视口宽度 × 百分比 / 100）。
    pub fn anchor_x(&self) -> i32 {
        i32::from(self.viewport_width) * i32::from(self.anchor_x_percent) / 100
    }

    /// 垂直锚点像素（视口高度 × 百分比 / 100）。
    pub fn anchor_y(&self) -> i32 {
        i32::from(self.viewport_height) * i32::from(self.anchor_y_percent) / 100
    }

    fn viewport(&self) -> (i32, i32) {
        (i32::from(self.viewport_width), i32::from(self.viewport_height))
    }

    /// 目标坐标经锁屏与变形球偏移处理后的取景目标。
    fn framing_target(&self, target: &CameraTarget) -> (i32, i32) {
        let (mut x, mut y) = match self.lock {
            CameraLock::None => (target.x, target.y),
            CameraLock::Position { x, y } => (x, y),
            CameraLock::Middle { x, y } => ((target.x + x) / 2, (target.y + y) / 2),
        };
        if y < 0 {
            y = 0;
        }
        (x, y)
    }

    /// 期望相机位置（未限速）：0 个生效区域 → 锚点居中并夹到房间内；
    /// 1 个 → 区域公式；2 个 → 两者结果取平均（MZM `DIV_SHIFT(x + y, 2)`）。
    pub fn desired_position(&self, target: &CameraTarget, regions: &[ScrollRegion]) -> (i32, i32) {
        let (target_x, target_y) = self.framing_target(target);
        let (viewport_width, viewport_height) = self.viewport();
        let anchor_x = self.anchor_x();
        let anchor_y = self.anchor_y();
        let max_x = (target.room_width - viewport_width).max(0);
        let max_y = (target.room_height - viewport_height).max(0);

        let active: Vec<ScrollRegion> = regions
            .iter()
            .filter(|region| region.contains(target_x, target_y))
            .map(|region| region.clamped(target.room_width, target.room_height, self.padding_x, self.padding_y))
            .take(2)
            .collect();

        let position = match active.as_slice() {
            [] => {
                // 无滚动区域退化路径：变形球垂直偏移只在无滚动区域的房间生效
                // （MZM `ScrollWithNoScrollsY` 的 `gScreenYOffset`；有滚动区域的
                // 房间走 `ScrollProcess`，目标不在任何区域时也不加偏移）。
                let anchor_y = if target.morphing && !target.room_has_scrolls {
                    (anchor_y - self.morph_offset_y).max(0)
                } else {
                    anchor_y
                };
                (
                    (target_x - anchor_x).clamp(0, max_x),
                    (target_y - anchor_y).clamp(0, max_y),
                )
            }
            [region] => (
                region.camera_x(target_x, anchor_x, viewport_width),
                region.camera_y(target_y, anchor_y, viewport_height),
            ),
            [first, second] => (
                (first.camera_x(target_x, anchor_x, viewport_width)
                    + second.camera_x(target_x, anchor_x, viewport_width))
                    / 2,
                (first.camera_y(target_y, anchor_y, viewport_height)
                    + second.camera_y(target_y, anchor_y, viewport_height))
                    / 2,
            ),
            _ => unreachable!("take(2) 之后最多两个生效区域"),
        };
        (position.0.clamp(0, max_x), position.1.clamp(0, max_y))
    }

    /// 计算期望位置并按速度帽推进一步。
    pub fn step(&self, state: &mut CameraState, target: &CameraTarget, regions: &[ScrollRegion]) {
        let (desired_x, desired_y) = self.desired_position(target, regions);
        state.step_toward(desired_x, desired_y, self.velocity_caps);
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
    fn scroll_region_contains_target_within_bounds() {
        let region = ScrollRegion::new(0, 0, 512, 480);
        assert!(region.contains(0, 0));
        assert!(region.contains(512, 480));
        assert!(region.contains(256, 240));
        assert!(!region.contains(-1, 0));
        assert!(!region.contains(0, -1));
        assert!(!region.contains(513, 480));
        assert!(!region.contains(512, 481));

        // 夹到房间可滚动范围（两侧 padding）：512×480、padding 16 → [16,496]×[16,464]。
        let clamped = region.clamped(512, 480, 16, 16);
        assert_eq!(
            (clamped.x_start, clamped.y_start, clamped.x_end, clamped.y_end),
            (16, 16, 496, 464)
        );
        assert!(clamped.contains(16, 16));
        assert!(!clamped.contains(15, 16));

        // 扩展边界：把 X 右界放宽到 512。
        let extended = clamped.extended(ExtendedBound::XEnd, 512);
        assert_eq!(extended.x_end, 512);
        assert!(extended.contains(512, 464));
    }

    #[test]
    fn camera_velocity_caps_clamp_positive_and_negative_axes() {
        let caps = CameraVelocityCaps::new(-16, 8, -16, 8);
        assert_eq!(caps.clamp_x(20), 8);
        assert_eq!(caps.clamp_x(-30), -16);
        assert_eq!(caps.clamp_x(5), 5);
        assert_eq!(caps.clamp_x(-5), -5);
        assert_eq!(caps.clamp_y(20), 8);
        assert_eq!(caps.clamp_y(-30), -16);
        assert_eq!(caps.clamp_y(0), 0);

        // step_toward：先记录期望位置，显示位置每帧位移受限，到达后停住。
        let mut state = CameraState::new(0, 0);
        state.step_toward(100, 100, caps);
        assert_eq!((state.desired_x, state.desired_y), (100, 100));
        assert_eq!((state.displayed_x, state.displayed_y), (8, 8));
        assert_eq!((state.velocity_x, state.velocity_y), (8, 8));
        for _ in 0..100 {
            state.step_toward(100, 100, caps);
        }
        assert_eq!((state.displayed_x, state.displayed_y), (100, 100));
        assert_eq!((state.velocity_x, state.velocity_y), (0, 0));

        // 反向移动受 left/up 限制；期望位置立即更新，显示位置逐帧追随。
        state.step_toward(0, 0, caps);
        assert_eq!((state.desired_x, state.desired_y), (0, 0));
        assert_eq!((state.displayed_x, state.displayed_y), (84, 84));
        assert_eq!((state.velocity_x, state.velocity_y), (-16, -16));
    }

    #[test]
    fn camera_velocity_caps_default_matches_mzm_eighth_block() {
        let caps = CameraVelocityCaps::default();
        assert_eq!(caps, CameraVelocityCaps::new(-2, 2, -2, 2));
        assert_eq!(caps.clamp_x(10), 2);
        assert_eq!(caps.clamp_y(-10), -2);
    }

    #[test]
    fn camera_anchor_centers_target_at_percentages() {
        let rules = CameraRules::default();
        // NES 视口 256×224：水平锚点 50% = 128，垂直锚点 60% = 134。
        assert_eq!(rules.anchor_x(), 128);
        assert_eq!(rules.anchor_y(), 134);

        let target = CameraTarget {
            x: 200,
            y: 150,
            room_width: 512,
            room_height: 480,
            morphing: false,
            room_has_scrolls: false,
        };
        // 无生效区域：目标 - 锚点。
        assert_eq!(rules.desired_position(&target, &[]), (72, 16));
        // 贴左上夹到 0。
        let corner = CameraTarget { x: 10, y: 10, ..target };
        assert_eq!(rules.desired_position(&corner, &[]), (0, 0));
        // 贴右下夹到 room - viewport = (256, 256)。
        let bottom_right = CameraTarget {
            x: 500,
            y: 470,
            ..target
        };
        assert_eq!(rules.desired_position(&bottom_right, &[]), (256, 256));

        // 摆动到区域中间：x 锚点 128 → 300-128=172；y 锚点 134 → 300-134=166。
        let middle = CameraTarget {
            x: 300,
            y: 300,
            ..target
        };
        let region = ScrollRegion::new(0, 0, 512, 480);
        assert_eq!(rules.desired_position(&middle, &[region]), (172, 166));
        // 区域高度小于视口（y_end - viewport < y_start）→ 取 y_start 而不是负值。
        let narrow = ScrollRegion::new(0, 100, 512, 200);
        let target = CameraTarget {
            x: 300,
            y: 150,
            ..middle
        };
        assert_eq!(rules.desired_position(&target, &[narrow]).1, 100);
    }

    #[test]
    fn camera_rules_average_two_active_regions() {
        let rules = CameraRules {
            padding_x: 0,
            padding_y: 0,
            ..CameraRules::default()
        };
        // 两个区域重叠于目标 (300, 300)：A 期望 (172,166)，B 左界 200 右界 512 → x=200。
        let region_a = ScrollRegion::new(0, 0, 512, 480);
        let region_b = ScrollRegion::new(200, 0, 512, 480);
        let target = CameraTarget {
            x: 300,
            y: 300,
            room_width: 512,
            room_height: 480,
            morphing: false,
            room_has_scrolls: false,
        };
        // A: x = 300-128 = 172；B: target < xStart+anchor = 328 → x = 200；平均 (172+200)/2 = 186。
        // y: 300-134=166 两侧相同。
        assert_eq!(rules.desired_position(&target, &[region_a, region_b]), (186, 166));
        // 第三个区域被忽略（最多 2 个生效）。
        let region_c = ScrollRegion::new(50, 0, 500, 480);
        // 前两个生效区域是 C 与 A：C 的 x=300-128=172、A 的 x=172 → 平均 172。
        assert_eq!(
            rules.desired_position(&target, &[region_c, region_a, region_b]),
            (172, 166)
        );
        // 只有一个区域生效时直接取该区域结果（B：x=200）。
        assert_eq!(rules.desired_position(&target, &[region_b]), (200, 166));
        let outside = ScrollRegion::new(0, 0, 100, 100);
        assert_eq!(rules.desired_position(&target, &[outside]), (172, 166));
    }

    #[test]
    fn camera_rules_support_lock_modes_and_morph_offset() {
        let rules = CameraRules {
            padding_x: 0,
            padding_y: 0,
            ..CameraRules::default()
        };
        let target = CameraTarget {
            x: 300,
            y: 300,
            room_width: 512,
            room_height: 480,
            morphing: false,
            room_has_scrolls: false,
        };
        // Position 锁屏：直接用锁屏坐标取景（300-128=172, 200-134=66）。
        let locked = CameraRules {
            lock: CameraLock::Position { x: 300, y: 200 },
            ..rules
        };
        assert_eq!(locked.desired_position(&target, &[]), (172, 66));
        // Middle 锁屏：取目标与锁屏位置中点 ((300+300)/2, (300+200)/2) = (300,250) → (172,116)。
        let middle = CameraRules {
            lock: CameraLock::Middle { x: 300, y: 200 },
            ..rules
        };
        assert_eq!(middle.desired_position(&target, &[]), (172, 116));
        // 变形球：无生效区域时相机 Y 向下偏移 8（锚点 134→126）→ y = 300-126 = 174。
        let morph = CameraTarget {
            morphing: true,
            ..target
        };
        assert_eq!(rules.desired_position(&morph, &[]), (172, 174));
        // MZM 以房间级 scrollsFlag 决定是否走 ScrollWithNoScrollsY：
        // 有滚动区域的房间即使目标不在任何生效区域，也不加 morph 偏移。
        let scrolls = CameraTarget {
            room_has_scrolls: true,
            ..morph
        };
        assert_eq!(rules.desired_position(&scrolls, &[]), (172, 166));
        let region = ScrollRegion::new(0, 0, 512, 480);
        assert_eq!(rules.desired_position(&morph, &[region]), (172, 166));
    }

    #[test]
    fn camera_rules_step_respects_velocity_caps() {
        let rules = CameraRules {
            padding_x: 0,
            padding_y: 0,
            velocity_caps: CameraVelocityCaps::new(-4, 4, -4, 4),
            ..CameraRules::default()
        };
        let target = CameraTarget {
            x: 300,
            y: 300,
            room_width: 512,
            room_height: 480,
            morphing: false,
            room_has_scrolls: false,
        };
        let mut state = CameraState::default();
        rules.step(&mut state, &target, &[]);
        // 期望 (172,166) 立即记录；单帧显示位移帽 4 → displayed (4,4)。
        assert_eq!((state.desired_x, state.desired_y), (172, 166));
        assert_eq!((state.displayed_x, state.displayed_y), (4, 4));
        assert_eq!((state.velocity_x, state.velocity_y), (4, 4));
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
