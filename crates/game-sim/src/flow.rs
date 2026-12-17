//! 标题 / 开始语义状态机（阶段 1 WP1.2）。
//!
//! 相位与时长来自 `docs/spec/modern-kernel-foundation.md` §4.2 与 oracle
//! `boot-title-start` 时间线（f1..7=255、f8..14=0、f15..17=1、f18..19=2、
//! f20..226=3、f227..309=4、f310..311=27、f312..350=22、f351 game）。
//! 本状态机只产出语义相位与 `StartGame` 意图；模式切换由 `Sim` 在下一 tick
//! 执行（保证 `game_mode_changed@351`）。

use game_domain::Buttons;

/// 标题 / 开始流程的语义相位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TitlePhase {
    /// 上电未就绪（原版 `TitleRoutine=255`，START 被忽略）。
    #[default]
    PowerOn,
    /// 开场初始化（`TitleRoutine=0`）。
    IntroInit,
    /// 开场背景绘制（`TitleRoutine=1`）。
    IntroBackground,
    /// 淡入延时（`TitleRoutine=2`）。
    IntroFadeDelay,
    /// 标题淡入（`TitleRoutine=3`）。
    IntroFade,
    /// 标题就绪，等待 START（`TitleRoutine=4`）。
    TitleReady,
    /// START 快捷门后的 2 tick 过渡（`TitleRoutine=27`→`22`）。
    StartTransition,
    /// 开始菜单，等待 START 确认（`TitleRoutine=22`）。
    StartMenu,
}

/// 一 tick 的流程结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowOutcome {
    /// 无模式切换意图。
    None,
    /// 开始菜单确认，下一 tick 由 `Sim` 切换到游戏模式。
    StartGame,
}

/// 固定相位时长（tick）。
const POWER_ON_TICKS: u32 = 7;
const INTRO_INIT_TICKS: u32 = 7;
const INTRO_BACKGROUND_TICKS: u32 = 3;
const INTRO_FADE_DELAY_TICKS: u32 = 2;
const INTRO_FADE_TICKS: u32 = 207;
const START_TRANSITION_TICKS: u32 = 2;

/// 标题 / 开始语义状态机。
#[derive(Debug, Clone)]
pub struct TitleFlow {
    phase: TitlePhase,
    ticks_left: u32,
    started: bool,
}

impl Default for TitleFlow {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleFlow {
    /// 从上电相位开始（相位表 tick 1..7 为 `PowerOn`）。
    pub fn new() -> Self {
        Self {
            phase: TitlePhase::PowerOn,
            ticks_left: POWER_ON_TICKS,
            started: false,
        }
    }

    /// 当前相位（每 tick 结算后的可观测相位）。
    pub fn phase(&self) -> TitlePhase {
        self.phase
    }

    /// 推进一 tick。输入为“本 tick 按住集合”与“上一 tick 按住集合”。
    pub fn tick(&mut self, held: &Buttons, prev_held: &Buttons) -> FlowOutcome {
        let start_edge = held.start && !prev_held.start;

        // ① 定时相位倒计时归零后，在下一 tick 进入后继相位。
        if self.phase != TitlePhase::StartMenu
            && self.phase != TitlePhase::TitleReady
            && self.ticks_left == 0
        {
            self.phase = match self.phase {
                TitlePhase::PowerOn => {
                    self.ticks_left = INTRO_INIT_TICKS;
                    TitlePhase::IntroInit
                }
                TitlePhase::IntroInit => {
                    self.ticks_left = INTRO_BACKGROUND_TICKS;
                    TitlePhase::IntroBackground
                }
                TitlePhase::IntroBackground => {
                    self.ticks_left = INTRO_FADE_DELAY_TICKS;
                    TitlePhase::IntroFadeDelay
                }
                TitlePhase::IntroFadeDelay => {
                    self.ticks_left = INTRO_FADE_TICKS;
                    TitlePhase::IntroFade
                }
                TitlePhase::IntroFade => {
                    self.ticks_left = 0;
                    TitlePhase::TitleReady
                }
                TitlePhase::StartTransition => {
                    self.ticks_left = 0;
                    TitlePhase::StartMenu
                }
                // 等待相位不进入该分支。
                TitlePhase::TitleReady | TitlePhase::StartMenu => self.phase,
            };
        }

        // ② 标题期（IntroInit..TitleReady；PowerOn 与 StartTransition/StartMenu 除外）
        //    任意 tick 的 START 按下沿 → 同一 tick 进入 StartTransition（2 tick 倒计时）。
        if matches!(
            self.phase,
            TitlePhase::IntroInit
                | TitlePhase::IntroBackground
                | TitlePhase::IntroFadeDelay
                | TitlePhase::IntroFade
                | TitlePhase::TitleReady
        ) && start_edge
        {
            self.phase = TitlePhase::StartTransition;
            self.ticks_left = START_TRANSITION_TICKS;
        }

        // ③ 开始菜单：START 按下沿确认开始，并锁存只触发一次。
        if self.phase == TitlePhase::StartMenu {
            if start_edge && !self.started {
                self.started = true;
                return FlowOutcome::StartGame;
            }
            return FlowOutcome::None;
        }

        // ④ 本 tick 计入当前定时相位的时长（进入相位的同一 tick 也计数）。
        if self.ticks_left > 0 {
            self.ticks_left -= 1;
        }

        FlowOutcome::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start_input(pressed: bool) -> Buttons {
        Buttons {
            start: pressed,
            ..Buttons::none()
        }
    }

    fn expected_phase(tick: u32) -> TitlePhase {
        match tick {
            1..=7 => TitlePhase::PowerOn,
            8..=14 => TitlePhase::IntroInit,
            15..=17 => TitlePhase::IntroBackground,
            18..=19 => TitlePhase::IntroFadeDelay,
            20..=226 => TitlePhase::IntroFade,
            227..=309 => TitlePhase::TitleReady,
            310..=311 => TitlePhase::StartTransition,
            _ => TitlePhase::StartMenu,
        }
    }

    #[test]
    fn new_starts_in_power_on() {
        let flow = TitleFlow::new();
        assert_eq!(flow.phase(), TitlePhase::PowerOn);
        assert_eq!(TitleFlow::default().phase(), TitlePhase::PowerOn);
    }

    #[test]
    fn case_001_timeline_matches_oracle_phases() {
        let mut flow = TitleFlow::new();
        let mut prev = Buttons::none();
        for tick in 1..=350u32 {
            let held = start_input(tick == 310 || tick == 350);
            let out = flow.tick(&held, &prev);
            assert_eq!(flow.phase(), expected_phase(tick), "tick {tick}");
            if tick == 350 {
                assert_eq!(out, FlowOutcome::StartGame, "tick 350 must confirm start");
            } else {
                assert_eq!(out, FlowOutcome::None, "tick {tick}");
            }
            prev = held;
        }
    }

    #[test]
    fn start_shortcut_works_in_every_title_phase_on_same_tick() {
        for &press_tick in &[8u32, 15, 18, 20, 227] {
            let mut flow = TitleFlow::new();
            let mut prev = Buttons::none();
            for _ in 1..press_tick {
                assert_eq!(flow.tick(&Buttons::none(), &prev), FlowOutcome::None);
                prev = Buttons::none();
            }
            let held = start_input(true);
            assert_eq!(
                flow.tick(&held, &prev),
                FlowOutcome::None,
                "shortcut tick {press_tick}"
            );
            assert_eq!(
                flow.phase(),
                TitlePhase::StartTransition,
                "same tick enters StartTransition (press tick {press_tick})"
            );
            // 2 tick StartTransition 后进入 StartMenu：tick press+1 仍为过渡，press+2 为菜单。
            assert_eq!(flow.tick(&held, &held), FlowOutcome::None);
            assert_eq!(flow.phase(), TitlePhase::StartTransition);
            assert_eq!(flow.tick(&held, &held), FlowOutcome::None);
            assert_eq!(flow.phase(), TitlePhase::StartMenu);
        }
    }

    #[test]
    fn start_during_power_on_is_ignored() {
        let mut flow = TitleFlow::new();
        let held = start_input(true);
        // tick 1 无输入
        assert_eq!(
            flow.tick(&Buttons::none(), &Buttons::none()),
            FlowOutcome::None
        );
        assert_eq!(flow.phase(), TitlePhase::PowerOn);
        // tick 2 START 沿：PowerOn 不响应（不进入 StartTransition）
        assert_eq!(flow.tick(&held, &Buttons::none()), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::PowerOn);
        // tick 3 松开后继续正常相位表
        let mut prev = held;
        for _ in 3..=7u32 {
            assert_eq!(flow.tick(&Buttons::none(), &prev), FlowOutcome::None);
            assert_eq!(flow.phase(), TitlePhase::PowerOn);
            prev = Buttons::none();
        }
        assert_eq!(flow.tick(&Buttons::none(), &prev), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::IntroInit);
    }

    #[test]
    fn no_start_stays_title_ready_without_timeout() {
        let mut flow = TitleFlow::new();
        let mut prev = Buttons::none();
        for tick in 1..=400u32 {
            assert_eq!(flow.tick(&Buttons::none(), &prev), FlowOutcome::None);
            prev = Buttons::none();
            if tick == 226 {
                assert_eq!(flow.phase(), TitlePhase::IntroFade);
            }
            if tick == 227 {
                assert_eq!(flow.phase(), TitlePhase::TitleReady);
            }
        }
        assert_eq!(flow.phase(), TitlePhase::TitleReady);
    }

    #[test]
    fn start_menu_confirms_only_once_on_press_edge() {
        let mut flow = TitleFlow::new();
        let mut prev = Buttons::none();
        for tick in 1..=312u32 {
            let held = start_input(tick == 310);
            assert_eq!(flow.tick(&held, &prev), FlowOutcome::None);
            prev = held;
        }
        assert_eq!(flow.phase(), TitlePhase::StartMenu);

        // tick 320 START 沿 → StartGame；持续按住 321..330 不得重复。
        let held = start_input(true);
        assert_eq!(flow.tick(&held, &prev), FlowOutcome::StartGame);
        assert_eq!(flow.phase(), TitlePhase::StartMenu);
        prev = held;
        for tick in 321..=330u32 {
            assert_eq!(flow.tick(&held, &prev), FlowOutcome::None, "tick {tick}");
            prev = held;
        }
        // 松开后再按也不得第二次确认（latch started）。
        let released = Buttons::none();
        assert_eq!(flow.tick(&released, &prev), FlowOutcome::None);
        prev = released;
        assert_eq!(flow.tick(&held, &prev), FlowOutcome::None);
    }

    #[test]
    fn start_menu_without_start_stays_in_menu() {
        let mut flow = TitleFlow::new();
        let mut prev = Buttons::none();
        for tick in 1..=312u32 {
            let held = start_input(tick == 310);
            assert_eq!(flow.tick(&held, &prev), FlowOutcome::None);
            prev = held;
        }
        for _ in 313..=360u32 {
            assert_eq!(flow.tick(&Buttons::none(), &prev), FlowOutcome::None);
            assert_eq!(flow.phase(), TitlePhase::StartMenu);
            prev = Buttons::none();
        }
    }
}
