//! 标题 / 开始语义状态机（阶段 1 WP1.2 + 阶段 2 S5 Task2）。
//!
//! 启动相位与时长来自 `docs/spec/modern-kernel-foundation.md` §4.2 与 oracle
//! `boot-title-start` 时间线（f1..7=255、f8..14=0、f15..17=1、f18..19=2、
//! f20..226=3、f227..309=4、f310..311=27、f312..350=22、f351 game）。
//! 阶段 2 S5 Task2 在此之上增加开始菜单 Continue 选择、密码输入/校验/显示与
//! WaitForStart 服务态（TitleRoutine 23/24/25/26/28/29）；证据参见
//! `docs/spec/stage5-slice5-flow-narrative.md` R5.1/R5.2 与 `oracle password-justin`。
//! 状态机只产出语义相位与模式切换/恢复意图；模式切换与数据恢复由 `Sim` 执行。

use game_domain::{Buttons, InputIntent, PasswordChars, PasswordCodec, PasswordData, PasswordValidation};

use crate::password::PasswordInputState;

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
    /// 密码屏装载（`TitleRoutine=23`，等待 ClearAll/绘制完成）。
    LoadPasswordScreen,
    /// 密码输入（`TitleRoutine=24`）。
    EnterPassword,
    /// 密码展示（`TitleRoutine=25`）。
    PasswordDisplay,
    /// 等待 START 校验当前密码（`TitleRoutine=26`）。
    WaitForStart,
    /// 游戏结束画面（`TitleRoutine=28`，随后进入密码展示）。
    GameOver,
    /// 结局画面（`TitleRoutine=29`，Task6）。
    Ending,
}

impl TitlePhase {
    /// 旧 `TitleRoutine`（`$1F`）投影值。
    #[must_use]
    pub const fn routine(self) -> u8 {
        match self {
            Self::PowerOn => 255,
            Self::IntroInit => 0,
            Self::IntroBackground => 1,
            Self::IntroFadeDelay => 2,
            Self::IntroFade => 3,
            Self::TitleReady => 4,
            Self::StartTransition => 27,
            Self::StartMenu => 22,
            Self::LoadPasswordScreen => 23,
            Self::EnterPassword => 24,
            Self::PasswordDisplay => 25,
            Self::WaitForStart => 26,
            Self::GameOver => 28,
            Self::Ending => 29,
        }
    }
}

/// 一 tick 的流程结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowOutcome {
    /// 无模式切换意图。
    None,
    /// 开始菜单确认，下一 tick 由 `Sim` 切换到游戏模式。
    StartGame,
    /// 合法密码校验通过；`Sim` 在数 tick 后恢复进度并进入游戏。
    RestoreGame(PasswordData),
    /// NAR 特殊密码；进入游戏但跳过密码数据恢复（原版 quirk）。
    RestoreNarGame,
    /// 密码校验失败（`Sim` 可据此发无效音效；流程已回 EnterPassword）。
    PasswordRejected,
    /// 密码展示计时结束；`Sim` 须生成并交回 24 字符显示密码。
    RequestPassword,
}

/// 固定相位时长（tick）。
const POWER_ON_TICKS: u32 = 7;
const INTRO_INIT_TICKS: u32 = 7;
const INTRO_BACKGROUND_TICKS: u32 = 3;
const INTRO_FADE_DELAY_TICKS: u32 = 2;
const INTRO_FADE_TICKS: u32 = 207;
const START_TRANSITION_TICKS: u32 = 2;
/// 密码屏装载的 ClearAll/NMI 等待（oracle：START f500→f501..503 保持 23，f504 进入 24）。
const LOAD_PASSWORD_TICKS: u32 = 3;
/// GameOver 画面时长（Timer3=$10，每 10 帧减 1 → 160 帧）。
const GAME_OVER_TICKS: u32 = 160;
/// 无效密码错误提示时长（Timer3=$0C → 120 帧）。
const PASSWORD_ERROR_FRAMES: u16 = 120;

/// 标题 / 开始 / 密码服务语义状态机。
#[derive(Debug, Clone)]
pub struct TitleFlow {
    phase: TitlePhase,
    ticks_left: u32,
    started: bool,
    continue_selected: bool,
    password: PasswordInputState,
    display_chars: PasswordChars,
    pending_check: bool,
    password_request_sent: bool,
    /// 进入 `StartMenu` 后的 tick 数（进入拍 = 0）。
    menu_age: u32,
    /// 开始菜单是否已确认（START 沿且选择 Start）——确认拍置 true。
    menu_confirmed: bool,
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
            continue_selected: false,
            password: PasswordInputState::new(),
            display_chars: PasswordChars::zeroed(),
            pending_check: false,
            password_request_sent: false,
            menu_age: 0,
            menu_confirmed: false,
        }
    }

    /// 当前相位（每 tick 结算后的可观测相位）。
    pub fn phase(&self) -> TitlePhase {
        self.phase
    }

    /// 旧 `TitleRoutine` 投影值。
    pub fn routine(&self) -> u8 {
        self.phase.routine()
    }

    /// 开始菜单是否选中 CONTINUE。
    pub fn continue_selected(&self) -> bool {
        self.continue_selected
    }

    /// 进入 `StartMenu` 后的 tick 数（进入拍 = 0；用于投影游标何时可见）。
    pub fn menu_age(&self) -> u32 {
        self.menu_age
    }

    /// 开始菜单是否已确认（START 沿且选择 Start 的确认拍起为 true）。
    pub fn menu_confirmed(&self) -> bool {
        self.menu_confirmed
    }

    /// 密码输入状态（只读）。
    pub fn password_input(&self) -> &PasswordInputState {
        &self.password
    }

    /// 当前展示/待校验的 24 字符密码。
    pub fn display_chars(&self) -> PasswordChars {
        self.display_chars
    }

    /// 推进一 tick（便利入口：由 held/prev 计算按下沿；验证 NAR 未激活）。
    pub fn tick(&mut self, held: &Buttons, prev_held: &Buttons) -> FlowOutcome {
        let changed = Buttons {
            left: held.left && !prev_held.left,
            right: held.right && !prev_held.right,
            up: held.up && !prev_held.up,
            down: held.down && !prev_held.down,
            jump: held.jump && !prev_held.jump,
            shoot: held.shoot && !prev_held.shoot,
            start: held.start && !prev_held.start,
            select: held.select && !prev_held.select,
        };
        let intent = InputIntent {
            held: *held,
            changed,
            retrig: changed,
        };
        self.tick_intent(&intent, false)
    }

    /// 推进一 tick（完整输入意图；`nar_active` 决定 NAR 特殊串是否仍短路校验）。
    pub fn tick_intent(&mut self, intent: &InputIntent, nar_active: bool) -> FlowOutcome {
        let start_edge = intent.changed.start;
        // 本 tick 开始时就已在开始菜单（① 里由 StartTransition 进入的拍不计入 age）。
        let was_start_menu = self.phase == TitlePhase::StartMenu;

        // 待执行密码校验（START 消费拍只登记，下一 tick 头执行——旧 asm 延拍）。
        if self.pending_check {
            self.pending_check = false;
            let chars = match self.phase {
                TitlePhase::EnterPassword => self.password.chars,
                TitlePhase::WaitForStart => self.display_chars,
                _ => self.password.chars,
            };
            return self.validate_and_act(chars, nar_active);
        }

        // ① 定时相位倒计时归零后，在下一 tick 进入后继相位。
        match self.phase {
            TitlePhase::PowerOn
            | TitlePhase::IntroInit
            | TitlePhase::IntroBackground
            | TitlePhase::IntroFadeDelay
            | TitlePhase::IntroFade
            | TitlePhase::StartTransition
            | TitlePhase::LoadPasswordScreen
                if self.ticks_left == 0 =>
            {
                match self.phase {
                    TitlePhase::PowerOn => {
                        self.phase = TitlePhase::IntroInit;
                        self.ticks_left = INTRO_INIT_TICKS;
                    }
                    TitlePhase::IntroInit => {
                        self.phase = TitlePhase::IntroBackground;
                        self.ticks_left = INTRO_BACKGROUND_TICKS;
                    }
                    TitlePhase::IntroBackground => {
                        self.phase = TitlePhase::IntroFadeDelay;
                        self.ticks_left = INTRO_FADE_DELAY_TICKS;
                    }
                    TitlePhase::IntroFadeDelay => {
                        self.phase = TitlePhase::IntroFade;
                        self.ticks_left = INTRO_FADE_TICKS;
                    }
                    TitlePhase::IntroFade => {
                        self.phase = TitlePhase::TitleReady;
                        self.ticks_left = 0;
                    }
                    TitlePhase::StartTransition => {
                        self.phase = TitlePhase::StartMenu;
                        self.ticks_left = 0;
                        self.menu_age = 0;
                        self.menu_confirmed = false;
                    }
                    TitlePhase::LoadPasswordScreen => {
                        self.phase = TitlePhase::EnterPassword;
                        self.ticks_left = 0;
                        return FlowOutcome::None;
                    }
                    _ => {}
                }
            }
            TitlePhase::GameOver => {
                self.phase = TitlePhase::PasswordDisplay;
                self.ticks_left = GAME_OVER_TICKS;
                self.password_request_sent = false;
                return FlowOutcome::None;
            }
            TitlePhase::PasswordDisplay => {
                if self.ticks_left > 0 {
                    self.ticks_left -= 1;
                    if self.ticks_left == 0 && !self.password_request_sent {
                        self.password_request_sent = true;
                        return FlowOutcome::RequestPassword;
                    }
                } else if !self.password_request_sent {
                    // GoPassword 不设 Timer3（`$19` 按残留值决定等待）：立即生成密码。
                    self.password_request_sent = true;
                    return FlowOutcome::RequestPassword;
                }
                return FlowOutcome::None;
            }
            TitlePhase::Ending => return FlowOutcome::None,
            _ => {}
        }

        // ② 标题 intro 族：任意 tick 的 START 按下沿 → 同 tick 进入 StartTransition。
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

        // ③ 开始菜单：SELECT 切换 CONTINUE；START 确认新游戏或进入密码屏。
        if self.phase == TitlePhase::StartMenu {
            if was_start_menu {
                self.menu_age = self.menu_age.saturating_add(1);
            }
            if start_edge && !self.started {
                self.started = true;
                if self.continue_selected {
                    self.phase = TitlePhase::LoadPasswordScreen;
                    self.ticks_left = LOAD_PASSWORD_TICKS;
                    return FlowOutcome::None;
                }
                self.menu_confirmed = true;
                return FlowOutcome::StartGame;
            }
            if intent.changed.select {
                self.continue_selected = !self.continue_selected;
            }
            return FlowOutcome::None;
        }

        // ④ 密码输入屏。
        if self.phase == TitlePhase::EnterPassword {
            if start_edge {
                self.pending_check = true;
            } else {
                self.password.handle_intent(intent);
            }
            if self.password.error_frames > 0 {
                self.password.error_frames = self.password.error_frames.saturating_sub(1);
            }
            return FlowOutcome::None;
        }

        // ⑤ WaitForStart：START 再次校验当前显示密码。
        if self.phase == TitlePhase::WaitForStart && start_edge {
            self.pending_check = true;
        }

        // ⑥ 本 tick 计入当前定时相位的时长（进入相位的同一 tick 也计数）。
        if self.ticks_left > 0 {
            self.ticks_left -= 1;
        }

        FlowOutcome::None
    }

    fn validate_and_act(&mut self, chars: PasswordChars, nar_active: bool) -> FlowOutcome {
        match PasswordCodec::validate(&chars, nar_active) {
            PasswordValidation::Valid(data) => FlowOutcome::RestoreGame(data),
            PasswordValidation::NarPassword(_) => FlowOutcome::RestoreNarGame,
            PasswordValidation::Invalid => {
                self.password.error_frames = PASSWORD_ERROR_FRAMES;
                self.phase = TitlePhase::EnterPassword;
                self.ticks_left = 0;
                FlowOutcome::PasswordRejected
            }
        }
    }

    /// 由 `Sim` 在进入游戏结束流程时调用。
    pub fn begin_game_over(&mut self) {
        self.phase = TitlePhase::GameOver;
        self.ticks_left = 0;
        self.started = true;
        self.menu_age = 0;
        self.menu_confirmed = false;
    }

    /// PauseMode 的 GoPassword 分支：`$19` 按残留 Timer3 决定等待/直接显示密码。
    /// `timer3_frames` 是进入时 Timer3 每 10 帧一档的剩余帧数（Task3 自然路径为 0；
    /// Task5 需把全局 Timer3 残留传入）。
    pub fn begin_password_display(&mut self, timer3_frames: u32) {
        self.phase = TitlePhase::PasswordDisplay;
        self.ticks_left = timer3_frames;
        self.password_request_sent = false;
        self.started = true;
    }

    /// Restart：清空密码输入/展示/待校验状态（密码字符不得带入新游戏）。
    pub fn clear_password_state(&mut self) {
        self.password = PasswordInputState::new();
        self.display_chars = PasswordChars::zeroed();
        self.pending_check = false;
        self.password_request_sent = false;
        self.continue_selected = false;
        self.menu_age = 0;
        self.menu_confirmed = false;
    }

    /// 由 `Sim` 在结局流程时调用。
    pub fn begin_ending(&mut self) {
        self.phase = TitlePhase::Ending;
        self.ticks_left = 0;
        self.started = true;
        self.menu_age = 0;
        self.menu_confirmed = false;
    }

    /// 密码展示计时结束后由 `Sim` 提供要展示/等待校验的 24 字符密码。
    ///
    /// 返回 `false` 表示当前不在等待提供密码的状态。
    pub fn provide_display_password(&mut self, chars: PasswordChars) -> bool {
        if self.phase != TitlePhase::PasswordDisplay || !self.password_request_sent {
            return false;
        }
        self.display_chars = chars;
        self.phase = TitlePhase::WaitForStart;
        self.ticks_left = 0;
        true
    }

    /// 强制设置服务态（Task3/6 接线及测试用）；`routine` 随相位派生。
    /// 测试/恢复辅助：设置当前密码输入字符（不改变游标/网格位置）。
    pub(crate) fn set_password_chars(&mut self, chars: PasswordChars) {
        self.password.chars = chars;
    }

    pub fn set_service_phase(&mut self, phase: TitlePhase) {
        self.phase = phase;
        self.ticks_left = 0;
        self.menu_age = 0;
        self.menu_confirmed = false;
    }

    /// 设置待展示/校验的密码字符（Task3/6 接线及测试用）。
    pub fn set_display_password(&mut self, chars: PasswordChars) {
        self.display_chars = chars;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::PasswordValidation;

    fn start_input(pressed: bool) -> Buttons {
        Buttons {
            start: pressed,
            ..Buttons::none()
        }
    }

    fn select_input(pressed: bool) -> Buttons {
        Buttons {
            select: pressed,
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
        assert_eq!(flow.routine(), 255);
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
            assert_eq!(flow.tick(&held, &prev), FlowOutcome::None, "shortcut tick {press_tick}");
            assert_eq!(
                flow.phase(),
                TitlePhase::StartTransition,
                "same tick enters StartTransition (press tick {press_tick})"
            );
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
        assert_eq!(flow.tick(&Buttons::none(), &Buttons::none()), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::PowerOn);
        assert_eq!(flow.tick(&held, &Buttons::none()), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::PowerOn);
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

        let held = start_input(true);
        assert_eq!(flow.tick(&held, &prev), FlowOutcome::StartGame);
        assert_eq!(flow.phase(), TitlePhase::StartMenu);
        prev = held;
        for tick in 321..=330u32 {
            assert_eq!(flow.tick(&held, &prev), FlowOutcome::None, "tick {tick}");
            prev = held;
        }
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

    fn advance_to_start_menu() -> (TitleFlow, Buttons) {
        let mut flow = TitleFlow::new();
        let mut prev = Buttons::none();
        for tick in 1..=312u32 {
            let held = start_input(tick == 310);
            assert_eq!(flow.tick(&held, &prev), FlowOutcome::None);
            prev = held;
        }
        assert_eq!(flow.phase(), TitlePhase::StartMenu);
        assert_eq!(flow.routine(), 22);
        (flow, prev)
    }

    #[test]
    fn select_toggles_continue_and_start_enters_password_service_states() {
        let (mut flow, mut prev) = advance_to_start_menu();
        // SELECT 按下沿切到 CONTINUE。
        let sel = select_input(true);
        assert_eq!(flow.tick(&sel, &prev), FlowOutcome::None);
        assert!(flow.continue_selected());
        prev = sel;
        assert_eq!(flow.tick(&prev, &prev), FlowOutcome::None);
        // 再用按下沿切回新游戏、再切回 CONTINUE。
        let released = Buttons::none();
        assert_eq!(flow.tick(&released, &prev), FlowOutcome::None);
        prev = released;
        assert_eq!(flow.tick(&sel, &prev), FlowOutcome::None);
        assert!(!flow.continue_selected());
        prev = sel;
        assert_eq!(flow.tick(&released, &prev), FlowOutcome::None);
        prev = released;
        assert_eq!(flow.tick(&sel, &prev), FlowOutcome::None);
        assert!(flow.continue_selected());
        prev = sel;
        assert_eq!(flow.tick(&released, &prev), FlowOutcome::None);
        prev = released;

        // START 进入密码装载；观察 TitleRoutine 23→24 的延迟（START f500 → f501..f503=23, f504=24）。
        let start = start_input(true);
        assert_eq!(flow.tick(&start, &prev), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::LoadPasswordScreen);
        assert_eq!(flow.routine(), 23);
        prev = start;
        assert_eq!(flow.tick(&prev, &prev), FlowOutcome::None);
        assert_eq!(flow.routine(), 23);
        assert_eq!(flow.tick(&prev, &prev), FlowOutcome::None);
        assert_eq!(flow.routine(), 23);
        assert_eq!(flow.tick(&prev, &prev), FlowOutcome::None);
        assert_eq!(flow.routine(), 23);
        assert_eq!(flow.tick(&prev, &prev), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::EnterPassword);
        assert_eq!(flow.routine(), 24);
    }

    #[test]
    fn enter_password_edits_slots_grid_and_rejects_error_with_retention() {
        let (mut flow, mut prev) = advance_to_start_menu();
        let sel = select_input(true);
        flow.tick(&sel, &prev);
        prev = sel;
        let released = Buttons::none();
        flow.tick(&released, &prev);
        prev = released;
        let start = start_input(true);
        flow.tick(&start, &prev);
        prev = start;
        for _ in 0..4 {
            flow.tick(&prev, &prev);
        }
        assert_eq!(flow.phase(), TitlePhase::EnterPassword);

        let right = Buttons {
            right: true,
            ..Buttons::none()
        };
        flow.tick(&right, &released);
        assert_eq!(flow.password_input().grid_col, 1);
        flow.tick(&released, &right);
        let a = Buttons {
            jump: true,
            ..Buttons::none()
        };
        flow.tick(&a, &released);
        assert_eq!(flow.password_input().chars.as_array()[0], 1);
        assert_eq!(flow.password_input().cursor, 1);
        flow.tick(&released, &a);
        let b = Buttons {
            shoot: true,
            ..Buttons::none()
        };
        flow.tick(&b, &released);
        assert_eq!(flow.password_input().cursor, 0);
        flow.tick(&released, &b);

        let start = start_input(true);
        assert_eq!(flow.tick(&start, &released), FlowOutcome::None);
        assert_eq!(flow.tick(&start, &start), FlowOutcome::PasswordRejected);
        assert_eq!(flow.phase(), TitlePhase::EnterPassword);
        assert_eq!(flow.password_input().chars.as_array()[0], 1);
        assert_eq!(flow.password_input().error_frames, 120);
    }

    #[test]
    fn display_password_flow_requests_password_after_game_over() {
        let mut flow = TitleFlow::new();
        flow.set_service_phase(TitlePhase::GameOver);
        assert_eq!(flow.routine(), 28);
        assert_eq!(flow.tick(&Buttons::none(), &Buttons::none()), FlowOutcome::None);
        assert_eq!(flow.phase(), TitlePhase::PasswordDisplay);
        assert_eq!(flow.routine(), 25);
        let mut outcome = FlowOutcome::None;
        for _ in 0..160 {
            outcome = flow.tick(&Buttons::none(), &Buttons::none());
        }
        assert_eq!(outcome, FlowOutcome::RequestPassword);
    }

    #[test]
    fn nar_password_returns_restore_nar_without_data_validation() {
        let mut flow = TitleFlow::new();
        flow.set_service_phase(TitlePhase::EnterPassword);
        let mut chars = [63u8; 24];
        chars[..16].copy_from_slice(&[23, 10, 27, 25, 10, 28, 28, 32, 24, 27, 13, 0, 0, 0, 0, 0]);
        flow.password.chars = PasswordChars(chars);
        let start = start_input(true);
        assert_eq!(
            flow.tick_intent(
                &InputIntent {
                    held: start,
                    changed: start,
                    retrig: start
                },
                false
            ),
            FlowOutcome::None
        );
        assert_eq!(
            flow.tick_intent(
                &InputIntent {
                    held: start,
                    changed: Buttons::none(),
                    retrig: Buttons::none()
                },
                false
            ),
            FlowOutcome::RestoreNarGame
        );
        assert_eq!(flow.phase(), TitlePhase::EnterPassword);
    }

    #[test]
    fn service_password_flow_accepts_generated_password() {
        let mut flow = TitleFlow::new();
        flow.set_service_phase(TitlePhase::GameOver);
        flow.tick(&Buttons::none(), &Buttons::none());
        for _ in 0..160 {
            flow.tick(&Buttons::none(), &Buttons::none());
        }
        let data = PasswordData {
            area: 1,
            ..PasswordData::default()
        };
        let chars = PasswordCodec::encode(&data);
        assert!(flow.provide_display_password(chars));
        assert_eq!(flow.phase(), TitlePhase::WaitForStart);
        assert_eq!(flow.routine(), 26);
        let start = start_input(true);
        assert_eq!(
            flow.tick_intent(
                &InputIntent {
                    held: start,
                    changed: start,
                    retrig: start
                },
                false
            ),
            FlowOutcome::None
        );
        let outcome = flow.tick_intent(
            &InputIntent {
                held: start,
                changed: Buttons::none(),
                retrig: Buttons::none(),
            },
            false,
        );
        assert_eq!(outcome, FlowOutcome::RestoreGame(data));
        assert_eq!(
            PasswordCodec::validate(&flow.display_chars(), false),
            PasswordValidation::Valid(data)
        );
    }

    #[test]
    fn clear_password_state_erases_chars_and_display_data() {
        let mut flow = TitleFlow::new();
        flow.set_service_phase(TitlePhase::EnterPassword);
        flow.password.chars = PasswordChars([7u8; 24]);
        flow.set_display_password(PasswordChars([9u8; 24]));
        flow.pending_check = true;
        flow.password_request_sent = true;
        flow.continue_selected = true;
        flow.clear_password_state();
        assert_eq!(flow.password.chars, PasswordChars::zeroed());
        assert_eq!(flow.display_chars, PasswordChars::zeroed());
        assert!(!flow.pending_check);
        assert!(!flow.password_request_sent);
        assert!(!flow.continue_selected);
    }

    #[test]
    fn password_display_waits_residual_timer3_frames_before_request() {
        let mut flow = TitleFlow::new();
        flow.begin_password_display(3);
        assert_eq!(flow.routine(), 25);
        let none = InputIntent {
            held: Buttons::none(),
            changed: Buttons::none(),
            retrig: Buttons::none(),
        };
        assert_eq!(flow.tick_intent(&none, false), FlowOutcome::None);
        assert_eq!(flow.tick_intent(&none, false), FlowOutcome::None);
        assert_eq!(flow.tick_intent(&none, false), FlowOutcome::RequestPassword);
    }
}
