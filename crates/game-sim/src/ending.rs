//! EndGame 七段语义状态机、ChooseEnding、SamusAge 与 Restart 请求。
//!
//! 表现层（文本/VRAM/调色板/精灵/44 条职员表）不在本模块冻结；这里只维护可观察的
//! 语义状态与计时，供 Sim 投影与契约测试使用。规则依据：`docs/spec/ending-routine.md`、
//! `docs/spec/stage5-slice5-flow-narrative.md` R5.6 与旧 `crates/game-core` 语义对照。

use game_domain::PasswordChars;

/// `ChooseEnding` 年龄阈值表（旧 `AgeTable`）。
pub const AGE_TABLE: [u8; 4] = [122, 22, 10, 4];

/// `SamusAge` 低字节达到该值时清零并进位到下一字节。
pub const AGE_ROLLOVER: u8 = 208;

/// EndGame 的七个语义阶段（旧 `RoomPtr` 0..6）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndingStage {
    LoadEndGfx,
    ShowEndSamus,
    EndSamusFlash,
    SamusWave,
    EndFadeOut,
    RollCredits,
    Restart,
}

impl EndingStage {
    /// 旧 `RoomPtr` 段号。
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::LoadEndGfx => 0,
            Self::ShowEndSamus => 1,
            Self::EndSamusFlash => 2,
            Self::SamusWave => 3,
            Self::EndFadeOut => 4,
            Self::RollCredits => 5,
            Self::Restart => 6,
        }
    }
}

/// 结局阶段每帧的语义动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndingAction {
    Continue,
    /// 段 6 检测到 START 按下：请求 Sim 清理密码/历史并走 InitializeGame 新游戏路径。
    Restart,
}

/// 旧 `ChooseEnding`（`00:CAF5`）语义。
///
/// 保真保留原版 quirk：只检查 `SamusAge+2`，不检查 `SamusAge+3`。返回结局序号 1..5
/// 与是否无服（`>=4` → `JustInBailey`）。
#[must_use]
pub fn choose_ending(samus_age: &[u8; 4]) -> (u8, bool) {
    let mut rank = 1u8;
    loop {
        if samus_age[2] != 0 {
            break;
        }
        if samus_age[1] >= AGE_TABLE[usize::from(rank - 1)] {
            break;
        }
        rank += 1;
        if rank == 5 {
            break;
        }
    }
    let suitless = rank >= 4;
    (rank, suitless)
}

/// `SamusAge` 每 256 帧更新（旧 `UpdateAge` 语义）。
///
/// 条件：GameMode 为游戏态（`Mode::Game`）、MainRoutine=GameEngine（不计 WaitTimer/Pause/
/// 标题/结局），且 `frame_count` 为 0。低字节递增到 `AGE_ROLLOVER` 后清零并进位到后续字节。
pub fn update_samus_age(samus_age: &mut [u8; 4], frame_count: u8, game_engine_active: bool) {
    if !game_engine_active || frame_count != 0 {
        return;
    }
    let next = samus_age[0].wrapping_add(1);
    samus_age[0] = next;
    if next >= AGE_ROLLOVER {
        samus_age[0] = 0;
        for byte in samus_age.iter_mut().skip(1) {
            let carried = byte.wrapping_add(1);
            *byte = carried;
            if carried != 0 {
                break;
            }
        }
    }
}

/// EndGame 语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndingState {
    pub stage: EndingStage,
    /// `Timer3`（每 10 帧递减一次的值）。
    pub timer3: u8,
    /// `Timer3` 的 10 帧预分频余量（1..=10）。
    pub timer3_delay: u8,
    /// 旧 `ColorCntIndex`（每 32 帧递增的调色板闪烁计数）。
    pub color_counter: u8,
    /// 旧 `PaletteDataPending`（调色板索引/待刷新计数）。
    pub palette_index: u8,
    /// 旧 `ClrChangeCounter`（调色板变化间隔）。
    pub palette_change_counter: u8,
    /// 旧 `SpriteAttribByte`（0..=2 循环，切换扇区/调色板属性）。
    pub sprite_attrib: u8,
    /// 旧 `CreditPageNumber`（0..=6）。
    pub credit_page: u8,
    /// 旧 `ScrollY`（职员表滚动位置）。
    pub scroll_y: u8,
    /// 旧 `EndingType`（0..5；段 0 初值 0/4，段 2 `ChooseEnding` 更新）。
    pub ending_kind: u8,
    /// 旧 `JustInBailey`（`ChooseEnding >=4` 时置位）。
    pub just_in_bailey: bool,
    /// 旧 `IsCredits`：段 4 首次淡出完成时置位，停用结局头的 16 帧调色板闪烁。
    pub credits_started: bool,
    /// 旧 `SpritePointerIndex`（`EndingType * 2`，语义索引）。
    pub sprite_pointer_index: u8,
    /// 旧 `SpriteByteCounter`（`0x36`，语义计数）。
    pub sprite_byte_counter: u8,
    /// 段 1 `Timer3==$50` 门槛：`EndMsgWrite=1`（段 2 画完年龄后清屏前置）。
    pub end_msg_write: bool,
    /// 段 1 `Timer3==$01` 门槛：`HideShowEndMsg=1`。
    pub hide_show_end_msg: bool,
    /// 段 2 `ColorCnt==8` 帧需执行的 `CalculatePassword` 请求（仅一次）。
    pub calculate_password_requested: bool,
    /// 段 2 计算出的密码字符（`CalculatePassword` 结果，供显示/契约投影）。
    pub password_chars: Option<PasswordChars>,
}

impl EndingState {
    /// 以旧段 0 `InitEndGFX` 的初值进入结局。
    #[must_use]
    pub fn new(just_in_bailey: bool) -> Self {
        Self {
            stage: EndingStage::LoadEndGfx,
            timer3: 96,
            timer3_delay: 10,
            color_counter: 0,
            palette_index: 1,
            palette_change_counter: 8,
            sprite_attrib: 0,
            credit_page: 0,
            scroll_y: 0,
            ending_kind: 0,
            just_in_bailey,
            credits_started: false,
            sprite_pointer_index: 0,
            sprite_byte_counter: 54,
            end_msg_write: false,
            hide_show_end_msg: false,
            calculate_password_requested: false,
            password_chars: None,
        }
    }

    /// 推进 1 帧。`frame_count` 是旧 `FrameCount` 语义值；`held_start` 为 START 按住状态。
    pub fn advance(
        &mut self,
        frame_count: u8,
        held_start: bool,
        samus_age: &[u8; 4],
    ) -> EndingAction {
        // 每帧头（旧 `end_game` 入口）：IsCredits==0 且 FrameCount&0x0F==0 时闪烁调色板。
        if !self.credits_started && (frame_count & 15) == 0 {
            self.palette_index = self.palette_index.wrapping_add(1);
            if self.palette_index == 9 {
                self.palette_index = 1;
            }
        }
        if self.stage == EndingStage::LoadEndGfx {
            // 段 0 `LoadEndGFX`：初始化批处理/计时/调色板/滚动字段，按
            // `EndingType←(JustInBailey?4:0)` 写入并直接进入段 1。UpdateTimer 在段 0
            // 写入 Timer3 之前已执行，因此本帧不得再预分频一次。
            self.palette_index = 1;
            self.palette_change_counter = 8;
            self.sprite_attrib = 0;
            self.color_counter = 0;
            self.credits_started = false;
            self.end_msg_write = false;
            self.hide_show_end_msg = false;
            self.credit_page = 0;
            self.scroll_y = 0;
            self.ending_kind = if self.just_in_bailey { 4 } else { 0 };
            self.sprite_pointer_index = self.ending_kind.wrapping_mul(2);
            self.sprite_byte_counter = 54;
            self.stage = EndingStage::ShowEndSamus;
            return EndingAction::Continue;
        }
        // UpdateTimer 的 Timer3 10 帧预分频（旧 `UpdateTimer` 先于 EndGame 阶段）。
        self.tick_timer3();

        match self.stage {
            EndingStage::LoadEndGfx => unreachable!("handled above"),
            EndingStage::ShowEndSamus => {
                if self.timer3 == 80 {
                    self.end_msg_write = true;
                }
                if self.timer3 == 1 {
                    self.hide_show_end_msg = true;
                }
                if self.timer3 == 0 {
                    self.stage = EndingStage::EndSamusFlash;
                }
            }
            EndingStage::EndSamusFlash => {
                let mut advanced = false;
                if (frame_count & 31) == 0 {
                    self.color_counter = self.color_counter.wrapping_add(1);
                    if self.color_counter == 8 {
                        self.calculate_password_requested = true;
                        let (kind, suitless) = choose_ending(samus_age);
                        self.ending_kind = kind;
                        self.sprite_pointer_index = kind.wrapping_mul(2);
                        self.sprite_byte_counter = 54;
                        if suitless {
                            self.just_in_bailey = true;
                        }
                    }
                    if self.color_counter == 16 {
                        self.timer3 = 16;
                        self.sprite_attrib = u8::from(self.ending_kind >= 4);
                        self.stage = EndingStage::SamusWave;
                        advanced = true;
                    }
                }
                if !advanced {
                    let next = self.palette_change_counter.wrapping_sub(1);
                    if next == 0 {
                        const TABLE: [u8; 16] = [8, 7, 6, 5, 4, 3, 2, 1, 1, 2, 3, 4, 5, 6, 7, 8];
                        self.palette_change_counter =
                            TABLE[usize::from(self.color_counter) & 15];
                        self.sprite_attrib = (self.sprite_attrib + 1) % 3;
                    } else {
                        self.palette_change_counter = next;
                    }
                }
            }
            EndingStage::SamusWave => {
                if self.timer3 == 0 {
                    self.timer3 = 16;
                    self.palette_index = 8;
                    self.stage = EndingStage::EndFadeOut;
                }
            }
            EndingStage::EndFadeOut => {
                if self.timer3 == 0 {
                    if !self.credits_started {
                        self.palette_index = 8;
                        self.credits_started = true;
                    }
                    if (frame_count & 7) == 0 {
                        let next = self.palette_index.wrapping_add(1);
                        self.palette_index = next;
                        if next == 12 {
                            self.timer3 = 16;
                            self.stage = EndingStage::RollCredits;
                        }
                    }
                }
            }
            EndingStage::RollCredits => {
                if self.timer3 != 0 {
                    if self.timer3 == 2 {
                        self.palette_index = 13;
                    }
                } else {
                    if self.credit_page == 0 {
                        self.credit_page = 1;
                    }
                    if self.credit_page == 6 && self.scroll_y >= 136 {
                        self.stage = EndingStage::Restart;
                    } else if (frame_count & 3) == 0 {
                        let next = self.scroll_y.wrapping_add(1);
                        if next == 240 {
                            self.credit_page = self.credit_page.wrapping_add(1);
                            self.scroll_y = 0;
                        } else {
                            self.scroll_y = next;
                        }
                    }
                }
            }
            EndingStage::Restart => {
                if held_start {
                    return EndingAction::Restart;
                }
            }
        }
        EndingAction::Continue
    }

    /// 消费一次段 2 `CalculatePassword` 请求（同帧只应请求一次）。
    pub fn take_calculate_password_request(&mut self) -> bool {
        std::mem::take(&mut self.calculate_password_requested)
    }

    fn tick_timer3(&mut self) {
        if self.timer3_delay > 1 {
            self.timer3_delay -= 1;
            return;
        }
        self.timer3_delay = 10;
        self.timer3 = self.timer3.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_ending_prioritizes_age_plus_two_and_preserves_plus_three_bug() {
        assert_eq!(choose_ending(&[0, 0, 1, 0]), (1, false));
        assert_eq!(choose_ending(&[0, 122, 0, 0]), (1, false));
        assert_eq!(choose_ending(&[0, 22, 0, 0]), (2, false));
        assert_eq!(choose_ending(&[0, 10, 0, 0]), (3, false));
        assert_eq!(choose_ending(&[0, 4, 0, 0]), (4, true));
        assert_eq!(choose_ending(&[0, 0, 0, 255]), (5, true));
    }

    #[test]
    fn samus_age_updates_only_at_frame_boundary_and_carries() {
        let mut age = [0u8; 4];
        update_samus_age(&mut age, 1, true);
        assert_eq!(age, [0, 0, 0, 0]);
        update_samus_age(&mut age, 0, false);
        assert_eq!(age, [0, 0, 0, 0]);
        update_samus_age(&mut age, 0, true);
        assert_eq!(age, [1, 0, 0, 0]);
        age = [207, 255, 255, 0];
        update_samus_age(&mut age, 0, true);
        assert_eq!(age, [0, 0, 0, 1]);
    }

    #[test]
    fn ending_stage_zero_sets_initial_kind_and_timer() {
        let age = [0u8; 4];
        let mut state = EndingState::new(false);
        state.palette_index = 5;
        state.palette_change_counter = 2;
        state.color_counter = 9;
        state.credits_started = true;
        state.credit_page = 4;
        state.scroll_y = 30;
        state.advance(0, false, &age);
        assert_eq!(state.stage, EndingStage::ShowEndSamus);
        assert_eq!(state.ending_kind, 0);
        assert_eq!(state.sprite_pointer_index, 0);
        assert_eq!(state.timer3, 96);
        assert_eq!(state.palette_index, 1);
        assert_eq!(state.palette_change_counter, 8);
        assert_eq!(state.color_counter, 0);
        assert_eq!(state.sprite_attrib, 0);
        assert!(!state.credits_started);
        assert_eq!(state.credit_page, 0);
        assert_eq!(state.scroll_y, 0);
        assert!(!state.end_msg_write);
        assert!(!state.hide_show_end_msg);
        let mut suitless = EndingState::new(true);
        assert_eq!(suitless.ending_kind, 0, "触发帧仍读旧 EndingType");
        suitless.advance(0, false, &age);
        assert_eq!(suitless.ending_kind, 4);
        assert_eq!(suitless.sprite_pointer_index, 8);
    }

    #[test]
    fn ending_show_gate_writes_message_flags_at_80_and_1() {
        let age = [0u8; 4];
        let mut state = EndingState::new(false);
        state.stage = EndingStage::ShowEndSamus;
        state.timer3 = 80;
        state.timer3_delay = 10;
        state.advance(1, false, &age);
        assert!(state.end_msg_write);
        assert!(!state.hide_show_end_msg);
        assert_eq!(state.stage, EndingStage::ShowEndSamus);
        state.timer3 = 1;
        state.advance(1, false, &age);
        assert!(state.hide_show_end_msg);
        assert_eq!(state.stage, EndingStage::ShowEndSamus);
        state.timer3 = 0;
        state.advance(1, false, &age);
        assert_eq!(state.stage, EndingStage::EndSamusFlash);
    }

    #[test]
    fn ending_color_eight_requests_calculate_password_once() {
        let age = [0u8; 4];
        let mut state = EndingState::new(false);
        state.stage = EndingStage::EndSamusFlash;
        state.color_counter = 7;
        state.timer3 = 99;
        state.timer3_delay = 10;
        state.advance(0, false, &age);
        assert_eq!(state.color_counter, 8);
        assert!(state.take_calculate_password_request());
        assert!(!state.take_calculate_password_request());
        state.advance(32, false, &age);
        assert_eq!(state.color_counter, 9);
        assert!(!state.take_calculate_password_request());
    }

    #[test]
    fn ending_timer_uses_ten_frame_prescaler() {
        let mut state = EndingState::new(false);
        let age = [0u8; 4];
        state.advance(0, false, &age); // stage 0 -> stage 1, timer not decremented yet
        assert_eq!(state.stage, EndingStage::ShowEndSamus);
        for _ in 0..9 {
            assert_eq!(state.advance(1, false, &age), EndingAction::Continue);
            assert_eq!(state.timer3, 96);
        }
        state.advance(1, false, &age);
        assert_eq!(state.timer3, 95);
    }

    #[test]
    fn end_samus_flash_calls_choose_ending_at_color_eight_and_wave_at_sixteen() {
        let mut state = EndingState::new(false);
        state.stage = EndingStage::EndSamusFlash;
        let age = [0, 122, 0, 0];
        for step in 0..8u32 {
            state.advance((step * 32) as u8, false, &age);
        }
        assert_eq!(state.color_counter, 8);
        assert_eq!(state.ending_kind, 1);
        for step in 8..16u32 {
            state.advance((step * 32) as u8, false, &age);
        }
        assert_eq!(state.color_counter, 16);
        assert_eq!(state.stage, EndingStage::SamusWave);
        assert_eq!(state.timer3, 16);
    }

    #[test]
    fn ending_fade_and_credits_reach_restart() {
        let mut state = EndingState::new(false);
        let age = [0u8; 4];
        state.stage = EndingStage::EndFadeOut;
        state.timer3 = 0;
        state.palette_index = 8;
        state.advance(3, false, &age);
        assert!(state.credits_started, "Timer3==0 首帧即置 IsCredits");
        assert_eq!(state.palette_index, 8, "FC&7!=0 本帧不加调色板");
        state.advance(0, false, &age);
        assert_eq!(state.palette_index, 9);
        for _ in 0..3 {
            state.advance(8, false, &age);
        }
        assert_eq!(state.stage, EndingStage::RollCredits);
        assert_eq!(state.palette_index, 12);
        state.timer3 = 0;
        state.credit_page = 6;
        state.scroll_y = 136;
        assert_eq!(state.advance(4, false, &age), EndingAction::Continue);
        assert_eq!(state.stage, EndingStage::Restart);
        assert_eq!(state.advance(4, false, &age), EndingAction::Continue);
        assert_eq!(state.advance(4, true, &age), EndingAction::Restart);
    }

    #[test]
    fn credits_roll_every_four_frames_and_turn_page_at_240() {
        let mut state = EndingState::new(false);
        let age = [0u8; 4];
        state.stage = EndingStage::RollCredits;
        state.timer3 = 0;
        state.credit_page = 1;
        state.scroll_y = 239;
        state.advance(4, false, &age);
        assert_eq!(state.scroll_y, 0);
        assert_eq!(state.credit_page, 2);
        state.scroll_y = 0;
        state.advance(0, false, &age);
        assert_eq!(state.scroll_y, 1);
        state.advance(1, false, &age);
        assert_eq!(state.scroll_y, 1, "只有 FrameCount&3==0 才滚动");
        state.advance(4, false, &age);
        assert_eq!(state.scroll_y, 2);
    }
}
