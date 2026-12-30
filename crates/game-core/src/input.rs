//! 输入意图解码（阶段 2 S1 / WP2.1：等价旧 `ReadJoyPads` 的语义值变换）。
//!
//! 本模块只使用领域值对象 `Buttons`/`InputIntent`，不持有机器位字面量或帧计数
//! 之外的硬件概念；语义来源 `docs/spec/stage2-slice1-player-weapons.md` §4.1/§4.6
//! 与旧核心 `crates/legacy-core/src/frame/nmi.rs:290-345`（`ReadJoyPads`）。

/// 连发延迟复位值（旧 `RetrigDelay=0x20`，按键变化后稳定 32 tick 触发首轮连发）。
const RETRIG_DELAY_RESET: u8 = 32;
/// 连发周期（旧 `RetrigDelay=0x08`，之后每 8 tick 触发一次）。
const RETRIG_DELAY_PERIOD: u8 = 8;

/// 每 tick 由按住集合生成 `InputIntent` 的语义解码器。
///
/// 状态从 `Sim` 创建起跨 Title→Game 连续维护；初始 `old` 空、延迟计数 0。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputDecoder {
    old: Buttons,
    retrig_delay: u8,
}

impl InputDecoder {
    /// 解码器初态：无历史按键、连发延迟计数 0。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            old: Buttons::none(),
            retrig_delay: 0,
        }
    }

    /// 解码一帧输入。
    ///
    /// 旧 `ReadJoyPads` 语义：
    /// - 若 `new != old`：`changed.shoot = new.shoot`（B 位在 old 中被屏蔽），
    ///   其余位 `changed.x = new.x && !old.x`；`retrig = changed`；`retrig_delay = 32`。
    /// - 否则（`new == old`）：`changed = retrig = none`；
    ///   `retrig_delay = retrig_delay.wrapping_sub(1)`；
    ///   若归零则 `retrig = new`、`retrig_delay = 8`。
    /// - 末尾 `old = new`。
    pub fn decode(&mut self, held: Buttons) -> InputIntent {
        let new = held;
        let changed;
        let retrig;
        if new != self.old {
            changed = changed_buttons(new, self.old);
            retrig = changed;
            self.retrig_delay = RETRIG_DELAY_RESET;
        } else {
            changed = Buttons::none();
            self.retrig_delay = self.retrig_delay.wrapping_sub(1);
            if self.retrig_delay == 0 {
                retrig = new;
                self.retrig_delay = RETRIG_DELAY_PERIOD;
            } else {
                retrig = Buttons::none();
            }
        }
        self.old = new;
        InputIntent {
            held: new,
            changed,
            retrig,
        }
    }
}

/// 变化检测：B（`shoot`）位在 old 中被屏蔽，其余位取新按下沿。
fn changed_buttons(new: Buttons, old: Buttons) -> Buttons {
    Buttons {
        left: new.left && !old.left,
        right: new.right && !old.right,
        up: new.up && !old.up,
        down: new.down && !old.down,
        jump: new.jump && !old.jump,
        shoot: new.shoot,
        start: new.start && !old.start,
        select: new.select && !old.select,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn right() -> Buttons {
        Buttons {
            right: true,
            ..Buttons::none()
        }
    }

    fn right_jump() -> Buttons {
        Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        }
    }

    #[test]
    fn no_input_produces_no_changes_or_retrigger() {
        let mut decoder = InputDecoder::new();
        let intent = decoder.decode(Buttons::none());
        assert_eq!(intent.held, Buttons::none());
        assert_eq!(intent.changed, Buttons::none());
        assert_eq!(intent.retrig, Buttons::none());
        // 再走 300 帧也不因回绕触发连发（初值 0 → 255…）。
        for _ in 0..300 {
            let intent = decoder.decode(Buttons::none());
            assert_eq!(intent.retrig, Buttons::none());
        }
    }

    #[test]
    fn press_produces_changed_and_retrigger_and_holds_without_changed() {
        let mut decoder = InputDecoder::new();
        let pressed = decoder.decode(right());
        assert!(pressed.changed.right);
        assert_eq!(pressed.retrig, pressed.changed);
        assert_eq!(pressed.held, right());
        let held = decoder.decode(right());
        assert_eq!(held.changed, Buttons::none());
        assert_eq!(held.retrig, Buttons::none());
        assert_eq!(held.held, right());
    }

    #[test]
    fn holding_fires_first_retrigger_after_32_frames_then_every_8() {
        let mut decoder = InputDecoder::new();
        let press = decoder.decode(right_jump());
        assert_eq!(press.retrig, right_jump());
        // 变化帧把延迟置 32；其后 31 个无变化帧不触发（32→1）。
        for frame in 1..=31 {
            let intent = decoder.decode(right_jump());
            assert_eq!(intent.retrig, Buttons::none(), "frame {frame}");
        }
        // 第 32 个无变化帧：延迟 1→0，触发整组 held 的连发。
        let first = decoder.decode(right_jump());
        assert_eq!(first.retrig, right_jump());
        assert_eq!(first.changed, Buttons::none());
        assert_eq!(first.held, right_jump());
        // 之后每 8 个无变化帧触发一次（7 帧静默 + 第 8 帧触发）。
        for _ in 0..3 {
            for frame in 1..=7 {
                let intent = decoder.decode(right_jump());
                assert_eq!(intent.retrig, Buttons::none(), "period frame {frame}");
            }
            let triggered = decoder.decode(right_jump());
            assert_eq!(triggered.retrig, right_jump());
        }
    }

    #[test]
    fn releasing_button_is_a_change_without_press_changes() {
        let mut decoder = InputDecoder::new();
        let _ = decoder.decode(right());
        let released = decoder.decode(Buttons::none());
        assert_eq!(released.held, Buttons::none());
        assert_eq!(released.changed, Buttons::none());
        assert_eq!(released.retrig, Buttons::none());
        // 释放后计数被重置为 32；32 帧后 retrig=held(none) 不产生事件。
        for _ in 0..31 {
            assert_eq!(decoder.decode(Buttons::none()).retrig, Buttons::none());
        }
        assert_eq!(decoder.decode(Buttons::none()).retrig, Buttons::none());
    }

    #[test]
    fn shoot_ignores_old_bit_when_another_button_changes() {
        // 先按住 B；再在同一帧新按 right：new != old，changed 含 right 与 shoot。
        let mut decoder = InputDecoder::new();
        let shoot_only = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let first = decoder.decode(shoot_only);
        assert!(first.changed.shoot && first.retrig.shoot);
        let both = Buttons {
            shoot: true,
            right: true,
            ..Buttons::none()
        };
        let changed = decoder.decode(both);
        assert!(changed.changed.shoot, "B 位在其它键变化时进入 changed");
        assert!(changed.changed.right);
        assert_eq!(changed.retrig, changed.changed);
        // 不再变化：changed 全空、不自动连发（延迟已重置为 32）。
        let stable = decoder.decode(both);
        assert_eq!(stable.changed, Buttons::none());
        assert_eq!(stable.retrig, Buttons::none());
        // 只松开 right（B 仍按住）：new != old，changed.shoot 仍为 true，right 不出现。
        let shoot_only_again = decoder.decode(shoot_only);
        assert!(shoot_only_again.changed.shoot);
        assert!(!shoot_only_again.changed.right);
        assert_eq!(shoot_only_again.retrig, shoot_only_again.changed);
    }

    #[test]
    fn b_press_alone_sets_changed_and_retrigger() {
        let mut decoder = InputDecoder::new();
        let b = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let intent = decoder.decode(b);
        assert!(intent.changed.shoot);
        assert_eq!(intent.retrig, intent.changed);
        // 只变化 B：其余位不置位。
        assert!(!intent.changed.right && !intent.changed.left && !intent.changed.jump);
    }

    #[test]
    fn press_while_holding_shoot_resets_delay_to_32() {
        let mut decoder = InputDecoder::new();
        let shoot = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let both = Buttons {
            shoot: true,
            right: true,
            ..Buttons::none()
        };
        let _ = decoder.decode(shoot);
        // 按住 B 10 帧（延迟 32→22）
        for _ in 0..10 {
            let intent = decoder.decode(shoot);
            assert_eq!(intent.retrig, Buttons::none());
        }
        // 新按 right：changed/retrig 立即包含 right 与 B，并把延迟重置为 32。
        let pressed = decoder.decode(both);
        assert!(pressed.changed.right && pressed.changed.shoot);
        assert_eq!(pressed.retrig, pressed.changed);
        for _ in 0..31 {
            let intent = decoder.decode(both);
            assert_eq!(intent.retrig, Buttons::none());
        }
        assert_eq!(decoder.decode(both).retrig, both);
    }

    #[test]
    fn decoder_is_deterministic_across_replay() {
        let script = [
            Buttons::none(),
            right(),
            right(),
            right_jump(),
            right_jump(),
            Buttons::none(),
            right(),
        ];
        let run = || {
            let mut decoder = InputDecoder::new();
            script.iter().map(|b| decoder.decode(*b)).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }
}

// ---- 自 game-domain::input 合并（D0.2 概念所有权重构） ----
// 输入意图值对象（设备无关；阶段 1 的按键位由保真壳适配）。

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
mod domain_tests {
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
        let intent = InputIntent { held, changed, retrig };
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
