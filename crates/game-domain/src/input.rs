//! 输入意图值对象（设备无关；阶段 1 的按键位由保真壳适配）。

/// 一帧中按住的意图集合。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Buttons {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub jump: bool,
    pub shoot: bool,
    pub start: bool,
    pub select: bool,
}

impl Buttons {
    /// 全部未按下。
    pub const fn none() -> Self {
        Self {
            left: false,
            right: false,
            up: false,
            down: false,
            jump: false,
            shoot: false,
            start: false,
            select: false,
        }
    }
}

/// 一个模拟 tick 的输入。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputFrame {
    pub held: Buttons,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_has_no_button_pressed() {
        let b = Buttons::none();
        assert!(!b.left && !b.right && !b.up && !b.down);
        assert!(!b.jump && !b.shoot && !b.start && !b.select);
        assert_eq!(b, Buttons::default());
    }

    #[test]
    fn input_frame_wraps_held_buttons() {
        let held = Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        };
        let frame = InputFrame { held };
        assert!(frame.held.right && frame.held.jump);
        assert!(!frame.held.left);
    }
}
