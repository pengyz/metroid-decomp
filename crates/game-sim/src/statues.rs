//! Kraid/Ridley 雕像与石桥（阶段 2 S4 Task5）。
//!
//! 语义依据：`docs/spec/statue-bridge-chain.md` 与旧 core `world/statue.rs`。
//! 保存语义状态：雕像是否抬起、升起进度、命中计数与石桥生成标志；并在
//! `UpdateAllStatues 07:D9D4` / `UpdateStatueBGTiles 07:DAB0` 的状态拍把 2×3
//! 实心空白瓦写进 `Statue.hi` 页的房间格（`DrawTileBlast 07:FEDC` 的 `$09`
//! 图案：Brinstar 串 9 = 2×3 个 `$4E`），使雕像在原版与现代都挡人/挡弹。
//! 石桥以 Room2B 的 16 格实心桥面（row 16, col 10..=25）作为可碰撞语义。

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
/// `UpdateStatueBGTiles 07:DAB0`：`TileBlasts.12.animFrame=$09`。
const STATUE_BG_ANIM_FRAME: u8 = 9;
/// 可通行阈值（与 `content::BLOCK_TILE_LIMIT` 同值：tile < 160 阻挡）。
const BLOCK_TILE_LIMIT: u8 = 160;
/// `StatueTileBlastRoomRAMPtrLoTable 07:DAD2` / `HiTable 07:DAD6`
/// 的页 0 顶左坐标（列, 行），索引 = asm 的 Y：
/// 0=下降 Kraid `$6130`、1=下降 Ridley `$60AC`、2=抬起 Kraid `$60F0`、
/// 3=抬起 Ridley `$606C`。页位由 `Statue.hi asl asl` 或入地址高字节。
const STATUE_BG_TOP_LEFT: [(u16, u16); 4] = [(16, 9), (12, 5), (16, 7), (12, 3)];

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

    /// `UpdateStatueBGTiles 07:DAB0`：把 `animFrame=$09` 的 VRAM 串（2×3 实心
    /// 空白瓦）写入 `Statue.hi` 页的 RoomRAM（`DrawTileBlast 07:FEDC`）。
    ///
    /// `which` 即 asm 的 Y（`STATUE_BG_TOP_LEFT`）。原版经 PPU 缓冲写入，
    /// 缓冲满时返回 carry 置位（调用方不推进 status）；本内核不模拟 PPU 缓冲，
    /// 视为总是成功（与既有注释口径一致）。
    fn draw_bg_tiles(&self, room: &mut RoomState, area: u8, which: usize) {
        let Some(src) = game_data::assets::background_tile_pattern(area, STATUE_BG_ANIM_FRAME)
        else {
            return;
        };
        if src.is_empty() {
            return;
        }
        let packed = src[0];
        let width = u16::from(packed & 15);
        let height = u16::from(packed >> 4);
        let Some(layout) = room.layout_for_page_mut(self.hi) else {
            return;
        };
        let (column, row) = STATUE_BG_TOP_LEFT[which];
        let mut source = 1usize;
        for dy in 0..height {
            for dx in 0..width {
                let tile = src.get(source).copied().unwrap_or(u8::MAX);
                source += 1;
                let column = column + dx;
                let row = row + dy;
                if column >= layout.columns || row >= layout.rows {
                    continue;
                }
                let index =
                    usize::from(row) * usize::from(layout.columns) + usize::from(column);
                if let Some(cell) = layout.cells.get_mut(index) {
                    cell.tile.tile = u16::from(tile);
                    cell.passable = tile >= BLOCK_TILE_LIMIT;
                }
            }
        }
    }

    /// `UpdateAllStatues 07:D9D4`：背景阶段 + 两座像 Raise/StartRaising + 造桥。
    ///
    /// 返回本帧是否新生成桥（调用方据此让 RoomState 应用石桥碰撞面）。
    pub fn update_all(
        &mut self,
        room: &mut RoomState,
        area: u8,
        progress: &mut ProgressState,
        door_entry_status: u8,
    ) -> bool {
        if !self.active || self.room_status == 0 {
            return false;
        }
        if self.room_status == 1 {
            // status=1：写两块下降图（Kraid y=0、Ridley y=1），成功则进 status=2。
            self.draw_bg_tiles(room, area, 0);
            self.draw_bg_tiles(room, area, 1);
            self.room_status = 2;
        }
        if self.room_status == 2 {
            // status=2：已抬起的像写抬起图（y=2/3）；有任一调用成功则进 status=3。
            let mut called = false;
            for index in 0..self.slots.len() {
                let kind = self.slots[index].kind;
                if progress.is_raised(kind) {
                    self.draw_bg_tiles(
                        room,
                        area,
                        match kind {
                            StatueKind::Kraid => 2,
                            StatueKind::Ridley => 3,
                        },
                    );
                    called = true;
                }
            }
            if called {
                self.room_status = 3;
            }
        }
        for index in 0..self.slots.len() {
            self.update_raise(index, room, area, progress);
            self.update_start_raising(index, progress);
        }
        self.update_bridge(progress, door_entry_status)
    }

    fn update_raise(
        &mut self,
        index: usize,
        room: &mut RoomState,
        area: u8,
        progress: &mut ProgressState,
    ) {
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
        let kind = slot.kind;
        progress.mark_raised(kind);
        slot.raise_state = slot.raise_state.wrapping_add(1);
        // `UpdateStatue_Raise 07:DA3D`：升到位时先重画下降图（useless）再画抬起图。
        let lowered = match kind {
            StatueKind::Kraid => 0,
            StatueKind::Ridley => 1,
        };
        self.draw_bg_tiles(room, area, lowered);
        self.draw_bg_tiles(room, area, lowered + 2);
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

    fn room43() -> RoomState {
        RoomState::load(0, 43, 4, 2, ScrollDirection::Left).expect("Room 43 有雕像记录")
    }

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
        let mut room = room43();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.register_hit(16);
        assert_eq!(system.slot(StatueKind::Kraid).unwrap().is_hit, 1);
        for _ in 0..40 {
            system.update_all(&mut room, 0, &mut progress, 0);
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
        let mut room = room43();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.register_hit(16);
        for _ in 0..5 {
            system.update_all(&mut room, 0, &mut progress, 0);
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
        let mut room = room43();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        assert!(!system.update_all(&mut room, 0, &mut progress, 1));
        assert!(!progress.bridge_spawned());
        assert!(system.update_all(&mut room, 0, &mut progress, 0));
        assert!(progress.bridge_spawned());
        assert!(!system.update_all(&mut room, 0, &mut progress, 0));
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
        let mut room = room43();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        for _ in 0..10 {
            system.update_all(&mut room, 0, &mut progress, 0);
        }
        assert_eq!(system.status(), 2);
        progress.record_boss_defeated(StatueKind::Kraid);
        progress.mark_raised(StatueKind::Kraid);
        system.update_all(&mut room, 0, &mut progress, 0);
        assert_eq!(system.status(), 3);
    }

    #[test]
    fn lowered_statue_bg_tiles_become_solid_in_layout() {
        let mut progress = ProgressState::new();
        let mut room = room43();
        assert!(room.layout.is_passable(12, 5));
        assert!(room.layout.is_passable(16, 9));
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        assert_eq!(system.hi(), 0);
        system.update_all(&mut room, 0, &mut progress, 0);
        for row in 5..8 {
            for column in 12..14 {
                assert!(
                    !room.layout.is_passable(column, row),
                    "Ridley 下降图 ({column},{row})"
                );
                assert_eq!(room.layout.cell(column, row).unwrap().tile.tile, 78);
            }
        }
        for row in 9..12 {
            for column in 16..18 {
                assert!(
                    !room.layout.is_passable(column, row),
                    "Kraid 下降图 ({column},{row})"
                );
            }
        }
        assert_eq!(system.status(), 2);
    }

    #[test]
    fn raised_statue_bg_tiles_use_raised_positions() {
        let mut progress = ProgressState::new();
        progress.record_boss_defeated(StatueKind::Kraid);
        progress.mark_raised(StatueKind::Kraid);
        let mut room = room43();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.update_all(&mut room, 0, &mut progress, 0);
        for row in 7..10 {
            for column in 16..18 {
                assert!(
                    !room.layout.is_passable(column, row),
                    "Kraid 抬起图 ({column},{row})"
                );
            }
        }
        assert_eq!(system.status(), 3);
    }

    #[test]
    fn raise_completion_writes_raised_bg_tiles() {
        let mut progress = ProgressState::new();
        progress.record_boss_defeated(StatueKind::Kraid);
        let mut room = room43();
        let mut system = StatueSystem::new();
        system.load(&records(), &mut progress, 0, ScrollDirection::Left);
        system.register_hit(16);
        for _ in 0..40 {
            system.update_all(&mut room, 0, &mut progress, 0);
            if progress.is_raised(StatueKind::Kraid) {
                break;
            }
        }
        for row in 7..10 {
            for column in 16..18 {
                assert!(
                    !room.layout.is_passable(column, row),
                    "升起完成后的 Kraid 抬起图 ({column},{row})"
                );
            }
        }
    }
}
