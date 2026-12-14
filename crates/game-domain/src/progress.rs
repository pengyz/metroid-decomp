//! 玩家进度：能力、容器计数与已探索房间。
//!
//! 这里只存**事实**（拿了几个容器、去过哪些房间），不存派生值（血量上限、导弹上限）。
//! 派生值由规则层按自己的平衡表计算——这保证「调平衡」不动存档，也保证领域层
//! 不认识任何具体数值表。

use crate::ability::AbilitySet;
use crate::ids::{AreaId, RoomKey};

/// 进度事实。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Progress {
    /// 已获得的能力。
    pub abilities: AbilitySet,
    /// 已获得能量容器数。
    pub energy_tanks: u8,
    /// 已获得导弹容器数。
    pub missile_tanks: u8,
    /// 已探索房间（地图与存档都由此派生）。
    pub explored: Vec<RoomKey>,
}

impl Progress {
    /// 新开档：无能力、无容器、只记录起始房间。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 记录一个已探索房间（幂等，保持首次进入顺序）。
    pub fn mark_explored(&mut self, room: RoomKey) {
        if !self.explored.contains(&room) {
            self.explored.push(room);
        }
    }

    /// 是否探索过某房间。
    #[must_use]
    pub fn has_explored(&self, room: RoomKey) -> bool {
        self.explored.contains(&room)
    }

    /// 已探索房间数。
    #[must_use]
    pub fn explored_count(&self) -> usize {
        self.explored.len()
    }

    /// 某区域内已探索房间数（地图按区域聚合用）。
    #[must_use]
    pub fn explored_in_area(&self, area: AreaId) -> usize {
        self.explored.iter().filter(|r| r.area == area).count()
    }

    /// 加上一个能量容器。
    pub fn add_energy_tank(&mut self) {
        self.energy_tanks = self.energy_tanks.saturating_add(1);
    }

    /// 加上一个导弹容器。
    pub fn add_missile_tank(&mut self) {
        self.missile_tanks = self.missile_tanks.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::Progress;
    use crate::ability::AbilitySet;
    use crate::ids::{AreaId, RoomKey};

    #[test]
    fn new_progress_is_empty() {
        let p = Progress::new();
        assert_eq!(p.explored_count(), 0);
        assert_eq!(p.energy_tanks, 0);
        assert_eq!(p.abilities, AbilitySet::empty());
    }

    #[test]
    fn mark_explored_is_idempotent_and_keeps_order() {
        let mut p = Progress::new();
        let a = RoomKey::new(AreaId::from_raw(0), 1);
        let b = RoomKey::new(AreaId::from_raw(0), 2);
        p.mark_explored(a);
        p.mark_explored(b);
        p.mark_explored(a);
        assert_eq!(p.explored_count(), 2);
        assert_eq!(p.explored, vec![a, b]);
    }

    #[test]
    fn explored_by_area_counts_per_area() {
        let mut p = Progress::new();
        p.mark_explored(RoomKey::new(AreaId::from_raw(0), 0));
        p.mark_explored(RoomKey::new(AreaId::from_raw(0), 1));
        p.mark_explored(RoomKey::new(AreaId::from_raw(1), 0));
        assert_eq!(p.explored_in_area(AreaId::from_raw(0)), 2);
        assert_eq!(p.explored_in_area(AreaId::from_raw(1)), 1);
    }

    #[test]
    fn tanks_saturate_instead_of_wrapping() {
        let mut p = Progress::new();
        p.energy_tanks = u8::MAX;
        p.add_energy_tank();
        assert_eq!(p.energy_tanks, u8::MAX);
    }
}
