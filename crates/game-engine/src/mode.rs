//! 活动状态（引擎活动语义；旧名 `Activity` 保留到 S5 模式状态机演进）。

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
}
