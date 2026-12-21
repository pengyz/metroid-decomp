//! Kraid/Ridley 雕像与石桥（阶段 2 S4 Task5）。
//!
//! 语义依据：`docs/spec/statue-bridge-chain.md` 与旧 core `world/statue.rs`。
//! 只保存语义状态：雕像是否抬起、升起进度、命中计数与石桥生成标志；不写
//! NES 内存地址，也不模拟 PPU 瓦面绘制。石桥以 Room2B 的 16 格实心桥面
//! （row 16, col 10..=25）作为可碰撞语义。

use game_domain::{ProgressState, ScrollDirection, StatueKind};
use crate::room::{RoomState, RoomStatueRecord};

const KRAID_X: u8 = 136;
const RIDLEY_X: u8 = 104;
const KRAID_RAISED_Y: u8 = 80;
const KRAID_LOWERED_Y: u8 = 96;
const RIDLEY_RAISED_Y: u8 = 48;
const RIDLEY_LOWERED_Y: u8 = 64;

const RAISED_BIT: u8 = 1 << 7;
const BRIDGE_ROW: u16 = 16;
const BRIDGE_COLUMN_START: u16 = 10;
const BRIDGE_COLUMN_END: u16 = 25;

/// 一座雕像的升起/命中语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatueSlot {
    pub kind: StatueKind,
    pub x: u8,
    /// 当前升起位置（低 nibble 到 0 即抬起完成）。
    pub y: u8,
    pub raise_state: u8,
    pub is_hit: u8,
}

/// 当前房间的雕像系统（最多 Kraid/Ridley 两座）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatueSystem {
    active: bool,
    room_status: u8,
    hi: u8,
    slots: Vec<StatueSlot>,
    pending_sfx: Vec<game_domain::sound::SfxId>,
}

impl StatueSystem {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 返回当前房间是否有雕像在生效。
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// 旧 `statue_status`：0=无像、1=待画下降图、2=待画/重绘、3=已完成。
    #[must_use]
    pub const fn status(&self) -> u8 {
        self.room_status
    }

    #[must_use]
    pub const fn hi(&self) -> u8 {
        self.hi
    }

    #[must_use]
    pub fn slots(&self) -> &[StatueSlot] {
        &self.slots
    }

    #[must_use]
    pub fn slot(&self, kind: StatueKind) -> Option<&StatueSlot> {
        self.slots.iter().find(|slot| slot.kind == kind)
    }

    fn slot_mut(&mut self, kind: StatueKind) -> Option<&mut StatueSlot> {
        self.slots.iter_mut().find(|slot| slot.kind == kind)
    }

    /// `LoadStatues 07:EC2F`：房间出现雕像时初始化；无雕像记录则清空。
    pub fn load(
        &mut self,
        records: &[RoomStatueRecord],
        progress: &mut ProgressState,
        display_page: u8,
        direction: ScrollDirection,
    ) {
        self.slots.clear();
        self.room_status = 0;
        self.active = false;
        if records.is_empty() {
            return;
        }
        self.active = true;
        self.room_status = 1;
        self.hi = (display_page ^ direction.code()) & 1;
        progress.clear_bridge();
        for kind in [StatueKind::Kraid, StatueKind::Ridley] {
            if records.iter().any(|record| record.kind == kind) {
                let (x, y) = initial_position(kind, progress.is_raised(kind));
                self.slots.push(StatueSlot {
                    kind,
                    x,
                    y,
                    raise_state: 0,
                    is_hit: 0,
                });
            }
        }
    }

    /// 取走本帧累积的玩法音效请求。
    pub fn take_pending_sfx(&mut self) -> Vec<game_domain::sound::SfxId> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// 玩家投射物命中雕像：`(tile_column >> 3) & 1` 选 Kraid/Ridley。
    pub fn register_hit(&mut self, tile_column: u8) {
        if !self.active {
            return;
        }
        let kind = if (tile_column >> 3) & 1 == 0 {
            StatueKind::Kraid
        } else {
            StatueKind::Ridley
        };
        if let Some(slot) = self.slot_mut(kind) {
            slot.is_hit = slot.is_hit.wrapping_add(1);
        }
    }

    /// `UpdateAllStatues 07:D9D4`：背景阶段 + 两座像 Raise/StartRaising + 造桥。
    ///
    /// 返回本帧是否新生成桥（调用方据此让 RoomState 应用石桥碰撞面）。
    pub fn update_all(&mut self, progress: &mut ProgressState, door_entry_status: u8) -> bool {
        if !self.active || self.room_status == 0 {
            return false;
        }
        if self.room_status == 1 {
            // 本内核不模拟 PPU 瓦面写入，两块背景图视为都成功。
            self.room_status = 2;
        }
        if self.room_status == 2 {
            let called = self
                .slots
                .iter()
                .any(|slot| progress.is_raised(slot.kind));
            if called {
                self.room_status = 3;
            }
        }
        for index in 0..self.slots.len() {
            self.update_raise(index, progress);
            self.update_start_raising(index, progress);
        }
        self.update_bridge(progress, door_entry_status)
    }

    fn update_raise(&mut self, index: usize, progress: &mut ProgressState) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        if slot.raise_state & RAISED_BIT != 0 {
            return;
        }
        slot.raise_state = 1;
        if slot.y & 15 == 0 {
            return;
        }
        slot.raise_state = 2;
        slot.y = slot.y.wrapping_sub(1);
        if slot.y & 15 != 0 {
            return;
        }
        slot.raise_state = 2 | RAISED_BIT;
        progress.mark_raised(slot.kind);
        slot.raise_state = slot.raise_state.wrapping_add(1);
    }

    fn update_start_raising(&mut self, index: usize, progress: &ProgressState) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        let status = progress.status(slot.kind);
        if status != 0
            && status & RAISED_BIT == 0
            && slot.raise_state == 1
            && slot.is_hit != 0
        {
            self.pending_sfx
                .push(game_domain::sound::SfxId::StatueRaise);
            slot.y = slot.y.wrapping_sub(1);
        }
        slot.is_hit = 0;
    }

    fn update_bridge(&mut self, progress: &mut ProgressState, door_entry_status: u8) -> bool {
        if progress.bridge_spawned() {
            return false;
        }
        if door_entry_status != 0 {
            return false;
        }
        if !(progress.is_raised(StatueKind::Kraid) && progress.is_raised(StatueKind::Ridley)) {
            return false;
        }
        progress.spawn_bridge()
    }
}

fn initial_position(kind: StatueKind, raised: bool) -> (u8, u8) {
    match kind {
        StatueKind::Kraid => (
            KRAID_X,
            if raised {
                KRAID_RAISED_Y
            } else {
                KRAID_LOWERED_Y
            },
        ),
        StatueKind::Ridley => (
            RIDLEY_X,
            if raised {
                RIDLEY_RAISED_Y
            } else {
                RIDLEY_LOWERED_Y
            },
        ),
    }
}

/// 石桥应用到房间：Room2B 的 `BRIDGE_ROW`、`BRIDGE_COLUMN_START..=END` 变为实心。
pub fn apply_bridge_to_room(room: &mut RoomState) {
    let columns = room.layout.columns;
    for column in BRIDGE_COLUMN_START..=BRIDGE_COLUMN_END {
        if column >= columns {
            break;
        }
        let index = usize::from(BRIDGE_ROW) * usize::from(columns) + usize::from(column);
        if let Some(cell) = room.layout.cells.get_mut(index) {
            cell.passable = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_bridge_to_room, StatueSystem};
    use crate::room::{RoomState, RoomStatueRecord};
    use game_domain::{ProgressState, ScrollDirection, StatueKind};

    fn records() -> Vec<RoomStatueRecord> {
        vec![
            RoomStatueRecord {
                kind: StatueKind::Kraid,
            },
            RoomStatueRecord {
                kind: StatueKind::Ridley,
            },
        ]
    }

    #[test]
    fn load_initializes_both_statues_and_clears_bridge() {
        let mut progress = ProgressState::new();
        progress.spawn_bridge();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        assert!(system.is_active());
        assert_eq!(system.status(), 1);
        assert_eq!(system.slots().len(), 2);
        assert!(!progress.bridge_spawned());
        let kraid = system.slot(StatueKind::Kraid).unwrap();
        assert_eq!(kraid.x, 136);
        assert_eq!(kraid.y, 96);
        let ridley = system.slot(StatueKind::Ridley).unwrap();
        assert_eq!(ridley.x, 104);
        assert_eq!(ridley.y, 64);
    }

    #[test]
    fn load_uses_raised_y_when_progress_already_raised() {
        let mut progress = ProgressState::new();
        progress.record_boss_defeated(StatueKind::Kraid);
        progress.mark_raised(StatueKind::Kraid);
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 1, ScrollDirection::Right);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().y, 80);
        assert_eq!(system.hi(), 0);
    }

    #[test]
    fn empty_records_deactivate_without_touching_bridge() {
        let mut progress = ProgressState::new();
        progress.spawn_bridge();
        let mut system = StatueSystem::new();
        system.load(&[], &mut progress, 0, ScrollDirection::Left);
        assert!(!system.is_active());
        assert_eq!(system.status(), 0);
        assert!(progress.bridge_spawned());
    }

    #[test]
    fn hit_raises_kraid_after_16_pixels_and_sets_bit7() {
        let mut progress = ProgressState::new();
        progress.record_boss_defeated(StatueKind::Kraid);
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.register_hit(16);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().is_hit, 1);
        for _ in 0..40 {
            system.update_all(&mut progress, 0);
            if progress.is_raised(StatueKind::Kraid) {
                break;
            }
        }
        assert_eq!(progress.kraid_status(), 129);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().y, 80);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().is_hit, 0);
        assert!(
            system
                .take_pending_sfx()
                .contains(&game_domain::sound::SfxId::StatueRaise)
        );
    }

    #[test]
    fn ridley_selected_by_column_bit3() {
        let mut progress = ProgressState::new();
        progress.record_boss_defeated(StatueKind::Ridley);
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.register_hit(12);
        assert_eq!(system.slot(StatueKind::Ridley).unwrap().is_hit, 1);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().is_hit, 0);
    }

    #[test]
    fn hit_is_ignored_without_raised_condition_or_before_defeat() {
        let mut progress = ProgressState::new();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.register_hit(16);
        for _ in 0..5 {
            system.update_all(&mut progress, 0);
        }
        assert_eq!(progress.kraid_status(), 0);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().y, 96);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().is_hit, 0);
    }

    #[test]
    fn bridge_spawns_only_after_both_statues_raised_and_door_closed() {
        let mut progress = ProgressState::new();
        progress.record_boss_defeated(StatueKind::Kraid);
        progress.record_boss_defeated(StatueKind::Ridley);
        progress.mark_raised(StatueKind::Kraid);
        progress.mark_raised(StatueKind::Ridley);
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        assert!(!system.update_all(&mut progress, 1));
        assert!(!progress.bridge_spawned());
        assert!(system.update_all(&mut progress, 0));
        assert!(progress.bridge_spawned());
        assert!(!system.update_all(&mut progress, 0));
    }

    #[test]
    fn bridge_application_makes_room16_cols10_to_25_solid() {
        let mut room = RoomState::load(0, 43, 0, 0, ScrollDirection::Left).expect("Room2B");
        assert!(room.layout.is_passable(10, 16));
        assert!(room.layout.is_passable(25, 16));
        assert!(!room.layout.is_passable(9, 16));
        apply_bridge_to_room(&mut room);
        for column in 10..=25 {
            assert!(!room.layout.is_passable(column, 16), "col {column}");
        }
        assert!(room.layout.is_passable(10, 15));
    }

    #[test]
    fn status_does_not_advance_past_two_until_a_statue_is_raised() {
        let mut progress = ProgressState::new();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        for _ in 0..10 {
            system.update_all(&mut progress, 0);
        }
        assert_eq!(system.status(), 2);
        progress.record_boss_defeated(StatueKind::Kraid);
        progress.mark_raised(StatueKind::Kraid);
        system.update_all(&mut progress, 0);
        assert_eq!(system.status(), 3);
    }
}
