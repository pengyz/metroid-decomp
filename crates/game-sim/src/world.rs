//! 世界状态容器（阶段 2 S2 Task 1 占位）。
//!
//! 现阶段只承载起始区域/房间与默认视口/门/电梯/HUD 语义；房间载入、滚屏、
//! 门/电梯状态机在后续 Task 中逐步填充，S1 行为保持不变。

use game_domain::{AreaId, DoorState, ElevatorDestination, ElevatorState, Hud, RoomKey, Viewport};

use crate::content::{START_AREA, START_ROOM};

/// 新内核世界运行状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldState {
    /// 当前区域。
    pub area: AreaId,
    /// 当前房间身份；`Sim::new` 已预载起始房内容，故开局即报告起始房
    /// （`None` 仅表示尚未建立世界状态）。
    pub room: Option<RoomKey>,
    /// 当前视口。
    pub viewport: Viewport,
    /// 当前门状态（占位；门系统实现后填充）。
    pub door: Option<DoorState>,
    /// 电梯状态。
    pub elevator: ElevatorState,
    /// HUD 语义状态。
    pub hud: Hud,
}

impl WorldState {
    /// 起始世界状态：位于起始房间、默认视口、空电梯/HUD。
    #[must_use]
    pub fn new() -> Self {
        let area = AreaId::from_raw(START_AREA);
        Self {
            area,
            room: Some(RoomKey::new(area, START_ROOM)),
            viewport: Viewport::default(),
            door: None,
            elevator: ElevatorState::new(ElevatorDestination::Area(area)),
            hud: Hud::default(),
        }
    }
}

impl Default for WorldState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::WorldState;
    use crate::content::{START_AREA, START_ROOM};
    use game_domain::{
        AreaId, ElevatorDestination, ElevatorPhase, Hud, RoomKey, ScrollDirection, Viewport,
    };

    #[test]
    fn start_world_state_uses_start_room_and_default_semantics() {
        let world = WorldState::new();
        let area = AreaId::from_raw(START_AREA);
        assert_eq!(world.area, area);
        assert_eq!(world.room, Some(RoomKey::new(area, START_ROOM)));
        assert_eq!(world.viewport, Viewport::default());
        assert_eq!(world.viewport.direction, ScrollDirection::Left);
        assert_eq!(world.door, None);
        assert_eq!(world.elevator.phase, ElevatorPhase::Empty);
        assert_eq!(world.elevator.destination, ElevatorDestination::Area(area));
        assert_eq!(world.hud, Hud::default());
    }

    #[test]
    fn default_matches_new() {
        assert_eq!(WorldState::default(), WorldState::new());
    }
}
