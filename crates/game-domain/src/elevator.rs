//! 电梯与区域切换语义类型。

use crate::ids::AreaId;

/// 电梯运行相位（与十态状态机一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ElevatorPhase {
    /// 0：空/退出子状态。
    #[default]
    Empty,
    /// 1：空闲等待玩家。
    Idle,
    /// 2：横向滚动到居中。
    ScrollXToCenter,
    /// 3：过渡前的竖移动。
    DepartureMove,
    /// 4：纵向滚动到目标偏移。
    ScrollY,
    /// 5：淡出。
    FadeOut,
    /// 6：跨区域切换核。
    Transition,
    /// 7：淡入。
    FadeIn,
    /// 8：过渡后的竖移动。
    ArrivalMove,
    /// 9：停止并换向。
    Stop,
}

impl ElevatorPhase {
    /// 十个相位（按状态机次序）。
    pub const ALL: [ElevatorPhase; 10] = [
        ElevatorPhase::Empty,
        ElevatorPhase::Idle,
        ElevatorPhase::ScrollXToCenter,
        ElevatorPhase::DepartureMove,
        ElevatorPhase::ScrollY,
        ElevatorPhase::FadeOut,
        ElevatorPhase::Transition,
        ElevatorPhase::FadeIn,
        ElevatorPhase::ArrivalMove,
        ElevatorPhase::Stop,
    ];
}

/// 电梯去向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElevatorDestination {
    /// 前往指定区域。
    Area(AreaId),
    /// 结局请求（后续切片消费）。
    Ending,
}

/// 电梯运行状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElevatorState {
    /// 当前相位。
    pub phase: ElevatorPhase,
    /// 目的地。
    pub destination: ElevatorDestination,
}

impl ElevatorState {
    /// 以目标目的地新建一个空相位电梯状态。
    #[must_use]
    pub const fn new(destination: ElevatorDestination) -> Self {
        Self {
            phase: ElevatorPhase::Empty,
            destination,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ElevatorDestination, ElevatorPhase, ElevatorState};
    use crate::ids::AreaId;

    #[test]
    fn all_ten_phases_are_distinct_and_ordered() {
        assert_eq!(
            ElevatorPhase::ALL,
            [
                ElevatorPhase::Empty,
                ElevatorPhase::Idle,
                ElevatorPhase::ScrollXToCenter,
                ElevatorPhase::DepartureMove,
                ElevatorPhase::ScrollY,
                ElevatorPhase::FadeOut,
                ElevatorPhase::Transition,
                ElevatorPhase::FadeIn,
                ElevatorPhase::ArrivalMove,
                ElevatorPhase::Stop,
            ]
        );
        assert_eq!(ElevatorPhase::ALL.len(), 10);
        for (index, phase) in ElevatorPhase::ALL.iter().enumerate() {
            for other in &ElevatorPhase::ALL[index + 1..] {
                assert_ne!(phase, other);
            }
        }
    }

    #[test]
    fn new_elevator_starts_empty_with_destination() {
        let destination = ElevatorDestination::Area(AreaId::from_raw(2));
        let elevator = ElevatorState::new(destination);
        assert_eq!(elevator.phase, ElevatorPhase::Empty);
        assert_eq!(elevator.destination, destination);
    }

    #[test]
    fn ending_destination_is_distinct_from_area() {
        assert_ne!(
            ElevatorDestination::Ending,
            ElevatorDestination::Area(AreaId::from_raw(4))
        );
    }
}
