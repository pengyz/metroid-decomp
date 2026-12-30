//! 顶层模式状态机与活动状态（引擎语义；规则无关）。
//!
//! 本模块只承载模式枚举与由只读运行时标志推导的纯函数映射，
//! 不推进模拟 tick、不冻结规则内核状态、不依赖平台/呈现层。

/// 活动状态（探索/暂停/房间过渡）。
///
/// 暂停由规则内核的暂停状态驱动；房间过渡由规则内核的载房冻结窗/门滚动状态
/// 派生；本层只镜像这些只读状态用于绘制/输入路由，不额外冻结或推进模拟 tick。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Activity {
    /// 正常探索。
    #[default]
    Explore,
    /// 暂停界面（未打开大地图）。
    Paused,
    /// 暂停界面的大地图。
    Map,
    /// 房间/门过渡（载房冻结窗或门滚动进行中）。
    DoorTransition,
}

impl Activity {
    /// 由暂停状态镜像活动状态。
    #[must_use]
    pub fn from_paused(paused: bool) -> Self {
        if paused {
            Self::Paused
        } else {
            Self::Explore
        }
    }

    /// 由暂停标志、房间过渡标志与暂停大地图开关派生活动状态（过渡优先于暂停）。
    #[must_use]
    pub fn observe(paused: bool, in_room_transition: bool, map_open: bool) -> Self {
        if in_room_transition {
            Self::DoorTransition
        } else if paused && map_open {
            Self::Map
        } else if paused {
            Self::Paused
        } else {
            Self::Explore
        }
    }

    /// 是否处于暂停活动（含暂停大地图）。
    #[must_use]
    pub fn is_paused(self) -> bool {
        matches!(self, Self::Paused | Self::Map)
    }

    /// 是否处于暂停大地图活动。
    #[must_use]
    pub fn is_map(self) -> bool {
        matches!(self, Self::Map)
    }

    /// 是否处于房间/门过渡活动。
    #[must_use]
    pub fn is_transitioning(self) -> bool {
        matches!(self, Self::DoorTransition)
    }
}

/// 游戏内阶段（仅当顶层模式为 `InGame` 时有意义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InGamePhase {
    /// 正常游玩。
    Playing,
    /// 门过渡（门滚动或门入口冻结）。
    DoorTransition,
    /// 载房冻结窗（进入房间后的过场帧）。
    LoadingRoom,
    /// 死亡动画/等待游戏结束。
    Dying,
    /// 调试用无碰撞阶段占位。
    NoClip,
}

/// 顶层游戏模式（现代语义状态机；默认 `Title`）。
///
/// `Menu`/`Intro`/`Pause`/`Map` 是现代模式扩展；NES 保真路径只使用
/// `Title`/`InGame`/`Ending` 及由运行时标志推导的暂停/地图叠加态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameMode {
    /// 标题画面。
    #[default]
    Title,
    /// 菜单（现代扩展占位）。
    Menu,
    /// 开场/介绍（现代扩展占位）。
    Intro,
    /// 游戏中（含子阶段）。
    InGame(InGamePhase),
    /// 暂停界面（未打开大地图）。
    Pause,
    /// 暂停界面的大地图。
    Map,
    /// 结局流程。
    Ending,
}

impl GameMode {
    /// 由规则内核的模式与只读运行时标志推导顶层模式。
    ///
    /// 门过渡优先于暂停/载房（与 `Activity::observe` 的过渡优先一致）；
    /// 载房冻结窗映射为 `InGame(LoadingRoom)`，门滚动/入口映射为
    /// `InGame(DoorTransition)`；暂停中打开大地图映射为 `Map`；
    /// 死亡动画映射为 `InGame(Dying)`；其余游戏内为 `Playing`。
    #[must_use]
    pub fn derive(
        mode: Mode,
        paused: bool,
        map_open: bool,
        door_transition: bool,
        loading_room: bool,
        dying: bool,
    ) -> Self {
        match mode {
            Mode::Title => Self::Title,
            Mode::Ending => Self::Ending,
            Mode::Game => {
                if door_transition {
                    Self::InGame(InGamePhase::DoorTransition)
                } else if loading_room {
                    Self::InGame(InGamePhase::LoadingRoom)
                } else if paused && map_open {
                    Self::Map
                } else if paused {
                    Self::Pause
                } else if dying {
                    Self::InGame(InGamePhase::Dying)
                } else {
                    Self::InGame(InGamePhase::Playing)
                }
            }
        }
    }

    /// 派生输入路由/叠加绘制用的活动状态。
    #[must_use]
    pub fn activity(self) -> Activity {
        match self {
            Self::Pause => Activity::Paused,
            Self::Map => Activity::Map,
            Self::InGame(InGamePhase::DoorTransition | InGamePhase::LoadingRoom) => Activity::DoorTransition,
            _ => Activity::Explore,
        }
    }

    /// 是否处于暂停模式（含暂停大地图）。
    #[must_use]
    pub fn is_paused(self) -> bool {
        matches!(self, Self::Pause | Self::Map)
    }

    /// 是否处于暂停大地图。
    #[must_use]
    pub fn is_map(self) -> bool {
        matches!(self, Self::Map)
    }

    /// 是否处于游戏中（任意子阶段）。
    #[must_use]
    pub fn in_game(self) -> bool {
        matches!(self, Self::InGame(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_observe_mirrors_pause_and_transition_state() {
        assert_eq!(Activity::from_paused(false), Activity::Explore);
        assert_eq!(Activity::from_paused(true), Activity::Paused);
        assert!(!Activity::Explore.is_paused());
        assert!(Activity::Paused.is_paused());
        assert_eq!(Activity::observe(false, false, false), Activity::Explore);
        assert_eq!(Activity::observe(true, false, false), Activity::Paused);
        assert_eq!(Activity::observe(true, false, true), Activity::Map);
        assert!(Activity::Map.is_map());
        assert!(Activity::Map.is_paused());
        assert_eq!(Activity::observe(false, true, true), Activity::DoorTransition);
        assert_eq!(Activity::observe(false, true, false), Activity::DoorTransition);
        assert_eq!(Activity::observe(true, true, true), Activity::DoorTransition);
        assert!(Activity::DoorTransition.is_transitioning());
        assert!(!Activity::DoorTransition.is_paused());
    }

    #[test]
    fn game_mode_maps_title_ending_and_game_phases() {
        assert_eq!(GameMode::default(), GameMode::Title);
        assert_eq!(
            GameMode::derive(Mode::Title, false, false, false, false, false),
            GameMode::Title
        );
        assert_eq!(
            GameMode::derive(Mode::Ending, false, false, false, false, false),
            GameMode::Ending
        );
        assert_eq!(
            GameMode::derive(Mode::Game, false, false, false, false, false),
            GameMode::InGame(InGamePhase::Playing)
        );
        assert_eq!(
            GameMode::derive(Mode::Game, false, false, false, false, true),
            GameMode::InGame(InGamePhase::Dying)
        );
        assert_eq!(
            GameMode::derive(Mode::Game, false, false, false, true, false),
            GameMode::InGame(InGamePhase::LoadingRoom)
        );
        assert_eq!(
            GameMode::derive(Mode::Game, false, false, true, false, false),
            GameMode::InGame(InGamePhase::DoorTransition)
        );
        assert_eq!(
            GameMode::derive(Mode::Game, true, false, false, false, false),
            GameMode::Pause
        );
        assert_eq!(
            GameMode::derive(Mode::Game, true, true, false, false, false),
            GameMode::Map
        );
    }

    #[test]
    fn game_mode_activity_matches_existing_observations() {
        for (mode, activity) in [
            (GameMode::Title, Activity::Explore),
            (GameMode::Ending, Activity::Explore),
            (GameMode::InGame(InGamePhase::Playing), Activity::Explore),
            (GameMode::InGame(InGamePhase::Dying), Activity::Explore),
            (GameMode::InGame(InGamePhase::LoadingRoom), Activity::DoorTransition),
            (GameMode::InGame(InGamePhase::DoorTransition), Activity::DoorTransition),
            (GameMode::Pause, Activity::Paused),
            (GameMode::Map, Activity::Map),
        ] {
            assert_eq!(mode.activity(), activity, "{mode:?}");
        }
        assert!(GameMode::Pause.is_paused());
        assert!(GameMode::Map.is_map());
        assert!(GameMode::InGame(InGamePhase::Playing).in_game());
        assert!(GameMode::InGame(InGamePhase::NoClip).in_game());
        assert!(!GameMode::Title.is_paused());
    }
}

// ---- 自 game-domain::mode 合并（D0.2 概念所有权重构） ----
// 顶层游戏模式（阶段 1 需要 Title / Game；Ending 为完整枚举占位）。

/// 语义游戏模式（不映射任何运行时字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Title,
    Game,
    Ending,
}
