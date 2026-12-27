//! 玩家进度：能力、容器计数与已探索房间。
//!
//! 这里只存**事实**（拿了几个容器、去过哪些房间），不存派生值（血量上限、导弹上限）。
//! 派生值由规则层按自己的平衡表计算——这保证「调平衡」不动存档，也保证领域层
//! 不认识任何具体数值表。

use crate::ability::AbilitySet;
use crate::ids::{AreaId, RoomKey};

/// 两座 Boss 雕像的语义身份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatueKind {
    Kraid,
    Ridley,
}

/// Boss 进度与桥的语义状态。
///
/// 两个状态值表示 Boss 已击败/雕像已升起；`bridge_spawned` 属于当前房间的
/// 易失状态（进入雕像房间时由房间装载清除）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProgressState {
    kraid_status: u8,
    ridley_status: u8,
    bridge_spawned: bool,
}

impl ProgressState {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            kraid_status: 0,
            ridley_status: 0,
            bridge_spawned: false,
        }
    }

    #[must_use]
    pub const fn kraid_status(&self) -> u8 {
        self.kraid_status
    }

    #[must_use]
    pub const fn ridley_status(&self) -> u8 {
        self.ridley_status
    }

    #[must_use]
    pub const fn status(&self, kind: StatueKind) -> u8 {
        match kind {
            StatueKind::Kraid => self.kraid_status,
            StatueKind::Ridley => self.ridley_status,
        }
    }

    #[must_use]
    pub const fn bridge_spawned(&self) -> bool {
        self.bridge_spawned
    }

    #[must_use]
    pub const fn is_defeated(&self, kind: StatueKind) -> bool {
        self.status(kind) != 0
    }

    #[must_use]
    pub const fn is_raised(&self, kind: StatueKind) -> bool {
        self.status(kind) & (1 << 7) != 0
    }

    /// 记录 Boss 已被击败。已非零时返回 `false` 且不改动。
    pub fn record_boss_defeated(&mut self, kind: StatueKind) -> bool {
        let slot = match kind {
            StatueKind::Kraid => &mut self.kraid_status,
            StatueKind::Ridley => &mut self.ridley_status,
        };
        if *slot != 0 {
            return false;
        }
        *slot = match kind {
            StatueKind::Kraid => 1,
            StatueKind::Ridley => 2,
        };
        true
    }

    /// 将已击败 Boss 的雕像标记为已升起；重复调用返回 `false`。
    pub fn mark_raised(&mut self, kind: StatueKind) -> bool {
        let slot = match kind {
            StatueKind::Kraid => &mut self.kraid_status,
            StatueKind::Ridley => &mut self.ridley_status,
        };
        if *slot == 0 || *slot & (1 << 7) != 0 {
            return false;
        }
        *slot |= 1 << 7;
        true
    }

    pub fn clear_bridge(&mut self) {
        self.bridge_spawned = false;
    }

    /// 用密码恢复的原始雕像状态替换当前进度，并清除易失的桥状态。
    ///
    /// 密码里的状态是持久事实（bit7=雕像已升起，bit0/bit1=Boss 已击败），
    /// 不经过 Boss 击败流程；桥属于当前房间的易失状态，恢复时清空。
    /// 直接设置一座雕像的进度状态（分段验证 provision 注入；`$687B/$687C` 语义）。
    pub fn set_status(&mut self, kind: StatueKind, status: u8) {
        match kind {
            StatueKind::Kraid => self.kraid_status = status,
            StatueKind::Ridley => self.ridley_status = status,
        }
    }

    pub fn restore_statuses(&mut self, kraid_status: u8, ridley_status: u8) {
        self.kraid_status = kraid_status;
        self.ridley_status = ridley_status;
        self.bridge_spawned = false;
    }

    /// 请求生成桥；已在当前房间生成时返回 `false`。
    pub fn spawn_bridge(&mut self) -> bool {
        if self.bridge_spawned {
            return false;
        }
        self.bridge_spawned = true;
        true
    }
}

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
    use super::{Progress, ProgressState, StatueKind};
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

    #[test]
    fn progress_state_starts_undefeated_without_bridge() {
        let state = ProgressState::new();
        assert_eq!(state.kraid_status(), 0);
        assert_eq!(state.ridley_status(), 0);
        assert!(!state.bridge_spawned());
        assert!(!state.is_defeated(StatueKind::Kraid));
        assert!(!state.is_raised(StatueKind::Ridley));
    }

    #[test]
    fn boss_defeat_records_distinct_status_and_is_idempotent() {
        let mut state = ProgressState::new();
        assert!(state.record_boss_defeated(StatueKind::Kraid));
        assert!(state.record_boss_defeated(StatueKind::Ridley));
        assert_eq!(state.kraid_status(), 1);
        assert_eq!(state.ridley_status(), 2);
        assert!(state.is_defeated(StatueKind::Kraid));
        assert!(state.is_defeated(StatueKind::Ridley));
        assert!(!state.record_boss_defeated(StatueKind::Kraid));
        assert!(!state.record_boss_defeated(StatueKind::Ridley));
        assert_eq!(state.kraid_status(), 1);
        assert_eq!(state.ridley_status(), 2);
    }

    #[test]
    fn raising_requires_defeat_and_sets_bit_once() {
        let mut state = ProgressState::new();
        assert!(!state.mark_raised(StatueKind::Kraid));
        state.record_boss_defeated(StatueKind::Kraid);
        state.record_boss_defeated(StatueKind::Ridley);
        assert!(state.mark_raised(StatueKind::Kraid));
        assert!(state.mark_raised(StatueKind::Ridley));
        assert_eq!(state.kraid_status(), 1 + 128);
        assert_eq!(state.ridley_status(), 2 + 128);
        assert!(state.is_raised(StatueKind::Kraid));
        assert!(state.is_raised(StatueKind::Ridley));
        assert!(!state.mark_raised(StatueKind::Kraid));
    }

    #[test]
    fn bridge_spawns_once_per_room_and_clears_on_room_load() {
        let mut state = ProgressState::new();
        assert!(state.spawn_bridge());
        assert!(state.bridge_spawned());
        assert!(!state.spawn_bridge());
        state.clear_bridge();
        assert!(!state.bridge_spawned());
        assert!(state.spawn_bridge());
    }
}
