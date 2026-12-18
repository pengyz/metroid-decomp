//! 门语义类型。
//!
//! 门的侧、锁型与开合状态属于领域语义；具体门对象装载与运行时状态机
//! 由世界/门规则层维护。

/// 门在房间中的侧。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DoorSide {
    Left,
    Right,
}

/// 门的锁型（类型只作语义分类；解锁行为按切片范围处理）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DoorKind {
    /// 红门。
    Red,
    /// 蓝门。
    Blue,
    /// 十发导弹门。
    Missile,
    /// 蓝门（换音乐）。
    BlueWithMusicSwap,
}

/// 一扇门的基础语义状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DoorState {
    /// 门侧。
    pub side: DoorSide,
    /// 门锁型。
    pub kind: DoorKind,
    /// 是否已开启。
    pub open: bool,
}

impl DoorState {
    /// 新建一扇未开启的门。
    #[must_use]
    pub const fn new(side: DoorSide, kind: DoorKind) -> Self {
        Self {
            side,
            kind,
            open: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DoorKind, DoorSide, DoorState};

    #[test]
    fn new_door_starts_closed_with_side_and_kind() {
        let door = DoorState::new(DoorSide::Right, DoorKind::Blue);
        assert_eq!(door.side, DoorSide::Right);
        assert_eq!(door.kind, DoorKind::Blue);
        assert!(!door.open);
    }

    #[test]
    fn all_four_kinds_are_distinct() {
        let kinds = [
            DoorKind::Red,
            DoorKind::Blue,
            DoorKind::Missile,
            DoorKind::BlueWithMusicSwap,
        ];
        for (index, kind) in kinds.iter().enumerate() {
            for other in &kinds[index + 1..] {
                assert_ne!(kind, other);
            }
        }
    }

    #[test]
    fn door_sides_are_distinct_and_open_state_is_explicit() {
        assert_ne!(DoorSide::Left, DoorSide::Right);
        let mut door = DoorState::new(DoorSide::Left, DoorKind::BlueWithMusicSwap);
        door.open = true;
        assert!(door.open);
    }
}
