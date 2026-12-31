//! 现代输入语义层（与 NES `InputDecoder` 连发/位形保真语义解耦）。
//!
//! 提供设备无关的 `held`/`pressed`/`released` 边沿与短时输入缓冲，
//! 供现代动作/UI 消费；动作与设备键的映射由平台壳（`game-shell-pc::input_config`）
//! 负责。NES 侧的 `InputDecoder`/`InputIntent`（含旧 B 位屏蔽与连发节奏）不受影响。

use crate::input::Buttons;

/// 现代输入语义按钮（每个字段与 `Buttons` 一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModernButton {
    Left,
    Right,
    Up,
    Down,
    Jump,
    Shoot,
    Start,
    Select,
}

impl ModernButton {
    /// 全部按钮（索引顺序固定，供 `InputBuffer` 槽位使用）。
    pub const ALL: [Self; 8] = [
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::Jump,
        Self::Shoot,
        Self::Start,
        Self::Select,
    ];

    /// 按钮在缓冲槽位中的稳定索引。
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Left => 0,
            Self::Right => 1,
            Self::Up => 2,
            Self::Down => 3,
            Self::Jump => 4,
            Self::Shoot => 5,
            Self::Start => 6,
            Self::Select => 7,
        }
    }
}

/// 一帧的现代输入边沿。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InputEdges {
    /// 本帧按住集合。
    pub held: Buttons,
    /// 本帧新按下沿（`held` 相对上一帧新增的位）。
    pub pressed: Buttons,
    /// 本帧新释放沿（上一帧按住但本帧没有的位）。
    pub released: Buttons,
}

impl InputEdges {
    /// 指定按钮本帧是否按住。
    #[must_use]
    pub fn is_held(&self, button: ModernButton) -> bool {
        bit(&self.held, button)
    }

    /// 指定按钮本帧是否按下沿。
    #[must_use]
    pub fn is_pressed(&self, button: ModernButton) -> bool {
        bit(&self.pressed, button)
    }

    /// 指定按钮本帧是否释放沿。
    #[must_use]
    pub fn is_released(&self, button: ModernButton) -> bool {
        bit(&self.released, button)
    }
}

/// 帧间边沿解码器：`pressed = held & !previous`，`released = previous & !held`。
///
/// 第一帧解码时上一帧视为全空，因此首帧按住的按钮记为按下沿。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EdgeDecoder {
    previous: Buttons,
}

impl EdgeDecoder {
    /// 初态：无历史按键。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            previous: Buttons::none(),
        }
    }

    /// 解码一帧按住集合，返回本帧边沿并更新历史。
    pub fn decode(&mut self, held: Buttons) -> InputEdges {
        let pressed = and_not(held, self.previous);
        let released = and_not(self.previous, held);
        self.previous = held;
        InputEdges {
            held,
            pressed,
            released,
        }
    }

    /// 清空历史（例如模式切换后丢弃上一帧边沿）。
    pub fn reset(&mut self) {
        self.previous = Buttons::none();
    }
}

/// 默认输入缓冲窗口（6 帧，约 100ms @60Hz）。
pub const DEFAULT_BUFFER_FRAMES: u8 = 6;

/// 现代输入缓冲：记录按下沿并在有限帧内可被消费一次。
///
/// 按键按下当帧记为可消费；每调用一次 [`Self::age`] 递减一帧，
/// 窗口耗尽后自动清除。按住不放不会重复记录，避免旧连发节奏回来。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputBuffer {
    window_frames: u8,
    pending: [u8; ModernButton::ALL.len()],
}

impl Default for InputBuffer {
    fn default() -> Self {
        Self::new(DEFAULT_BUFFER_FRAMES)
    }
}

impl InputBuffer {
    /// 以缓冲窗口（帧数）创建；窗口为 0 表示不保留任何按下沿。
    #[must_use]
    pub const fn new(window_frames: u8) -> Self {
        Self {
            window_frames,
            pending: [0; ModernButton::ALL.len()],
        }
    }

    /// 缓冲窗口帧数。
    #[must_use]
    pub const fn window_frames(&self) -> u8 {
        self.window_frames
    }

    /// 记录本帧按下沿（已有剩余窗口的按钮刷新为完整窗口）。
    pub fn record(&mut self, edges: &InputEdges) {
        if self.window_frames == 0 {
            return;
        }
        for button in ModernButton::ALL {
            if edges.is_pressed(button) {
                self.pending[button.index()] = self.window_frames;
            }
        }
    }

    /// 推进一帧：所有未消费的缓冲窗口递减。
    pub fn age(&mut self) {
        for remaining in &mut self.pending {
            *remaining = remaining.saturating_sub(1);
        }
    }

    /// 指定按钮当前是否仍在缓冲窗口内。
    #[must_use]
    pub fn is_buffered(&self, button: ModernButton) -> bool {
        self.pending[button.index()] > 0
    }

    /// 消费指定按钮的缓冲；成功消费返回 `true` 并清除该项。
    pub fn consume(&mut self, button: ModernButton) -> bool {
        let slot = &mut self.pending[button.index()];
        if *slot == 0 {
            return false;
        }
        *slot = 0;
        true
    }

    /// 清空全部缓冲。
    pub fn clear(&mut self) {
        self.pending = [0; ModernButton::ALL.len()];
    }
}

fn and_not(a: Buttons, b: Buttons) -> Buttons {
    Buttons {
        left: a.left && !b.left,
        right: a.right && !b.right,
        up: a.up && !b.up,
        down: a.down && !b.down,
        jump: a.jump && !b.jump,
        shoot: a.shoot && !b.shoot,
        start: a.start && !b.start,
        select: a.select && !b.select,
    }
}

fn bit(buttons: &Buttons, button: ModernButton) -> bool {
    match button {
        ModernButton::Left => buttons.left,
        ModernButton::Right => buttons.right,
        ModernButton::Up => buttons.up,
        ModernButton::Down => buttons.down,
        ModernButton::Jump => buttons.jump,
        ModernButton::Shoot => buttons.shoot,
        ModernButton::Start => buttons.start,
        ModernButton::Select => buttons.select,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn right_jump() -> Buttons {
        Buttons {
            right: true,
            jump: true,
            ..Buttons::none()
        }
    }

    #[test]
    fn edges_track_press_hold_and_release_without_retrigger() {
        let mut decoder = EdgeDecoder::new();
        let pressed = decoder.decode(right_jump());
        assert!(pressed.is_pressed(ModernButton::Right));
        assert!(pressed.is_pressed(ModernButton::Jump));
        assert!(!pressed.is_pressed(ModernButton::Left));
        assert_eq!(pressed.released, Buttons::none());

        let held = decoder.decode(right_jump());
        assert_eq!(held.pressed, Buttons::none());
        assert_eq!(held.released, Buttons::none());
        assert!(held.is_held(ModernButton::Jump));

        let released = decoder.decode(Buttons::none());
        assert!(released.is_released(ModernButton::Right));
        assert!(released.is_released(ModernButton::Jump));
        assert_eq!(released.pressed, Buttons::none());
        assert_eq!(released.held, Buttons::none());
    }

    #[test]
    fn edges_are_exact_and_do_not_add_retrigger_over_long_hold() {
        let mut decoder = EdgeDecoder::new();
        for tick in 0..300 {
            let edges = decoder.decode(right_jump());
            if tick == 0 {
                assert_eq!(edges.pressed, right_jump());
            } else {
                assert_eq!(edges.pressed, Buttons::none());
            }
            assert_eq!(edges.released, Buttons::none());
        }
        // 释放后再按：重新产生按下沿（无 NES B 位屏蔽特例）。
        let released = decoder.decode(Buttons::none());
        assert_eq!(released.released, right_jump());
        let again = decoder.decode(right_jump());
        assert_eq!(again.pressed, right_jump());
    }

    #[test]
    fn reset_clears_previous_state() {
        let mut decoder = EdgeDecoder::new();
        decoder.decode(right_jump());
        decoder.reset();
        let edges = decoder.decode(right_jump());
        assert_eq!(edges.pressed, right_jump());
    }

    #[test]
    fn buffer_records_pressed_once_and_expires_after_window() {
        let mut decoder = EdgeDecoder::new();
        let mut buffer = InputBuffer::new(DEFAULT_BUFFER_FRAMES);
        let press = decoder.decode(right_jump());
        buffer.record(&press);
        assert!(buffer.is_buffered(ModernButton::Jump));
        // 按住不放多帧：只在首次按下时记录，后续不会重新填充缓冲。
        for _ in 0..4 {
            let held = decoder.decode(right_jump());
            buffer.record(&held);
            buffer.age();
        }
        assert!(buffer.is_buffered(ModernButton::Jump));
        buffer.age();
        assert!(buffer.is_buffered(ModernButton::Jump));
        buffer.age();
        // 窗口 6：按下当帧之后 age 6 次清零。
        assert!(!buffer.is_buffered(ModernButton::Jump));
    }

    #[test]
    fn buffer_consume_clears_one_button_and_zero_window_never_buffers() {
        let mut decoder = EdgeDecoder::new();
        let mut buffer = InputBuffer::new(3);
        buffer.record(&decoder.decode(right_jump()));
        assert!(buffer.consume(ModernButton::Jump));
        assert!(!buffer.consume(ModernButton::Jump));
        assert!(buffer.is_buffered(ModernButton::Right));

        let mut zero = InputBuffer::new(0);
        let mut fresh = EdgeDecoder::new();
        zero.record(&fresh.decode(right_jump()));
        assert!(!zero.is_buffered(ModernButton::Jump));
        assert!(!zero.is_buffered(ModernButton::Right));

        buffer.clear();
        assert!(!buffer.is_buffered(ModernButton::Right));
    }
    #[test]
    fn edges_treat_shoot_as_normal_button_without_nes_b_suppression() {
        let mut decoder = EdgeDecoder::new();
        let shoot = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        let pressed = decoder.decode(shoot);
        assert!(pressed.is_pressed(ModernButton::Shoot));
        assert_eq!(pressed.pressed, shoot);

        let shoot_and_right = Buttons {
            shoot: true,
            right: true,
            ..Buttons::none()
        };
        let second = decoder.decode(shoot_and_right);
        assert!(second.is_pressed(ModernButton::Right));
        assert!(!second.is_pressed(ModernButton::Shoot));

        for _ in 0..40 {
            let held = decoder.decode(shoot_and_right);
            assert!(!held.is_pressed(ModernButton::Shoot));
        }
        let released = decoder.decode(Buttons {
            right: true,
            ..Buttons::none()
        });
        assert!(released.is_released(ModernButton::Shoot));
        assert!(!released.is_released(ModernButton::Right));
    }

    #[test]
    fn button_indices_are_unique_and_match_all_order() {
        for (position, button) in ModernButton::ALL.iter().enumerate() {
            assert_eq!(button.index(), position, "{button:?}");
        }
        for (left, a) in ModernButton::ALL.iter().enumerate() {
            for b in ModernButton::ALL.iter().skip(left + 1) {
                assert_ne!(a.index(), b.index());
            }
        }
    }

    #[test]
    fn buffer_default_uses_default_window() {
        let buffer = InputBuffer::default();
        assert_eq!(buffer.window_frames(), DEFAULT_BUFFER_FRAMES);
        assert_eq!(InputBuffer::new(0).window_frames(), 0);
    }

    #[test]
    fn buffer_refreshes_on_repress_and_handles_partial_release() {
        let mut decoder = EdgeDecoder::new();
        let mut buffer = InputBuffer::new(3);
        let jump = Buttons {
            jump: true,
            ..Buttons::none()
        };
        let jump_and_right = Buttons {
            jump: true,
            right: true,
            ..Buttons::none()
        };
        buffer.record(&decoder.decode(jump));
        buffer.age();
        let release = decoder.decode(Buttons::none());
        assert!(release.is_released(ModernButton::Jump));
        buffer.record(&release);
        buffer.age();
        assert!(buffer.is_buffered(ModernButton::Jump));

        // 再次按下刷新为完整窗口。
        buffer.record(&decoder.decode(jump));
        buffer.age();
        buffer.age();
        assert!(buffer.is_buffered(ModernButton::Jump));
        buffer.age();
        assert!(!buffer.is_buffered(ModernButton::Jump));

        // 部分释放：只报告松开的那个键。
        let _ = decoder.decode(jump_and_right);
        let partial = decoder.decode(Buttons {
            right: true,
            ..Buttons::none()
        });
        assert!(partial.is_released(ModernButton::Jump));
        assert!(!partial.is_released(ModernButton::Right));
    }
}
