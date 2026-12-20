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
    /// 第二手柄当前按住集合（仅 PauseMode 的 A+UP 进密码屏语义使用）。
    pub player2: Buttons,
}

/// 一帧解码后的输入意图（旧 `ReadJoyPads` 等价语义的语义值，不含机器位/延时计数）。
///
/// - `held`：本 tick 按住；
/// - `changed`：本 tick 新按下沿（旧 `Joy1Change` 语义，含旧 B 位屏蔽规则）；
/// - `retrig`：连发触发（无新按下时按 0x20/0x08 节奏产生，旧 `Joy1Retrig` 语义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputIntent {
    pub held: Buttons,
    pub changed: Buttons,
    pub retrig: Buttons,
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
    fn input_intent_holds_three_button_sets() {
        let held = Buttons {
            right: true,
            shoot: true,
            ..Buttons::none()
        };
        let changed = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let retrig = Buttons::none();
        let intent = InputIntent {
            held,
            changed,
            retrig,
        };
        assert!(intent.held.right && intent.held.shoot);
        assert!(intent.changed.shoot && !intent.changed.right);
        assert_eq!(intent.retrig, Buttons::none());
        assert_eq!(
            InputIntent::default(),
            InputIntent {
                held: Buttons::none(),
                changed: Buttons::none(),
                retrig: Buttons::none()
            }
        );
    }

    #[test]
    fn input_frame_wraps_held_buttons() {
        let held = Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        };
        let frame = InputFrame {
            held,
            player2: Buttons::none(),
        };
        assert!(frame.held.right && frame.held.jump);
        assert!(!frame.held.left);
    }
}
