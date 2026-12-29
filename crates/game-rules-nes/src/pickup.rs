//! 拾取面：PowerUp 槽生成、可见/触碰判定、授予与道具历史。
//!
//! 语义来源：`docs/spec/stage4-slice4-items-progress.md` §4.2–§4.4 与
//! `docs/spec/pickup-powerup-slot.md`（旧 `SpawnPowerUp`/`UpdateAllPowerUps`）。

use game_domain::{AbilitySet, ItemHistory, ItemId, ItemKind, PowerUpSlot, Viewport};

use crate::player::Player;
use crate::room::{RoomPowerUpRecord, RoomState};

/// 两个 PowerUp 槽 + 拾取延迟/房间音乐状态（语义等价旧 `PowerUpDelayFlag`/`ItemRoomMusicStatus`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickupSystem {
    slots: [PowerUpSlot; 2],
    power_up_delay: u8,
    item_room_music: u8,
}

impl PickupSystem {
    /// 空槽初态。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [PowerUpSlot::empty(), PowerUpSlot::empty()],
            power_up_delay: 0,
            item_room_music: 0,
        }
    }

    /// 两个 PowerUp 槽（只读）。
    #[must_use]
    pub const fn slots(&self) -> &[PowerUpSlot; 2] {
        &self.slots
    }

    /// 拾取延迟旗（语义等价旧 `PowerUpDelayFlag`）。
    #[must_use]
    pub const fn power_up_delay(&self) -> u8 {
        self.power_up_delay
    }

    /// 房间音乐状态（语义等价旧 `ItemRoomMusicStatus`）。
    #[must_use]
    pub const fn item_room_music(&self) -> u8 {
        self.item_room_music
    }

    /// 设置房间音乐状态（由房间/流程边界输入；S6 音频消费）。
    pub fn set_item_room_music(&mut self, status: u8) {
        self.item_room_music = status;
    }

    /// 旧 `GameEngine` 在 `UpdateWorld` 之后检测 `PowerUpDelayFlag`，非零即清 0。
    /// 返回本 tick 是否消费到拾取延迟旗（240 帧暂停属 S5 时序边界，见规格 §10）。
    pub fn consume_power_up_delay(&mut self) -> bool {
        let triggered = self.power_up_delay != 0;
        self.power_up_delay = 0;
        triggered
    }

    /// `RoomFadeIn` 完成时清 `ItemRoomMusicStatus`（旧 `$0079=0`）。
    pub fn clear_item_room_music(&mut self) {
        self.item_room_music = 0;
    }

    /// 测试辅助：直接设置拾取延迟旗（验证 GameEngine 尾部 WaitTimer 消费）。
    #[cfg(test)]
    pub(crate) fn force_power_up_delay(&mut self, value: u8) {
        self.power_up_delay = value;
    }

    /// 清掉指定名表页上的 PowerUp（旧 `DeleteOffscreenRoomSprites` 的 PowerUp 步）。
    pub fn clear_for_page(&mut self, page: u8) {
        let page = page & 1;
        for slot in &mut self.slots {
            if slot.kind.is_some() && slot.name_table & 1 == page {
                slot.clear();
            }
        }
    }

    /// 清空全部槽（换区/重建房间）。
    pub fn clear_all(&mut self) {
        for slot in &mut self.slots {
            slot.clear();
        }
    }

    /// 换房/载入时清进入页槽并生成当前图格的 PowerUp 特项。
    ///
    /// 只生成 `records` 中地图坐标匹配的特项；已收集（`history` 含当前图格 ID）
    /// 或双槽已满时跳过。
    pub fn spawn_for_entry(
        &mut self,
        records: &[RoomPowerUpRecord],
        map_x: u8,
        map_y: u8,
        name_table: u8,
        history: &ItemHistory,
    ) {
        let name_table = name_table & 1;
        self.clear_for_page(name_table);
        for record in records {
            if record.map_x != map_x || record.map_y != map_y {
                continue;
            }
            let id = ItemId::new(record.kind, map_x, map_y);
            if history.contains(&id) {
                continue;
            }
            let Some(slot) = self.slots.iter_mut().find(|slot| slot.kind.is_none()) else {
                break;
            };
            *slot = PowerUpSlot {
                kind: Some(record.kind),
                y: record.y,
                x: record.x,
                name_table,
            };
        }
    }

    /// 更新两个 PowerUp 槽（旧 `UpdateAllPowerUps`）：顺序槽 0、1，可同帧多次拾取。
    ///
    /// 返回本帧授予的道具种类；被埋实心块、不可见或未触碰的槽跳过。
    pub fn update(
        &mut self,
        room: &RoomState,
        viewport: Viewport,
        display_page: u8,
        player: &mut Player,
        history: &mut ItemHistory,
    ) -> Vec<ItemKind> {
        let mut picked = Vec::new();
        for index in 0..2 {
            let slot = self.slots[index];
            let Some(kind) = slot.kind else {
                continue;
            };
            let Some(layout) = room.layout_for_page(slot.name_table) else {
                continue;
            };
            let column = u16::from(slot.x >> 3);
            let row = u16::from((slot.y & 248) >> 3);
            if !layout.is_passable(column, row) {
                continue;
            }
            if !power_up_visible(slot, viewport, display_page) {
                continue;
            }
            if !are_objects_touching(player, slot) {
                continue;
            }
            if !kind.is_beam() {
                let (map_x, map_y) = get_item_xy_pos(viewport, display_page, slot.name_table);
                history.push(ItemId::new(kind, map_x, map_y));
            }
            grant_item(kind, player);
            self.power_up_delay = 255;
            if self.item_room_music != 0 {
                self.item_room_music = 1;
            }
            self.slots[index].clear();
            picked.push(kind);
        }
        picked
    }
}

impl Default for PickupSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// 旧 `IsObjectVisible` 的 PowerUp 投影（半径 x=3；忽略 hi 只进屏距触碰）。
fn power_up_visible(slot: PowerUpSlot, viewport: Viewport, display_page: u8) -> bool {
    const RADIUS_X: u8 = 3;
    let horizontal = viewport.direction.code() & 2 != 0;
    let screen_y = if horizontal {
        slot.y
    } else {
        slot.y.wrapping_sub(viewport.scroll_y as u8)
    };
    let same_name_table = (slot.name_table ^ display_page) & 1 == 0;
    if horizontal {
        let (screen_x, borrow) = slot.x.overflowing_sub(viewport.scroll_x as u8);
        let carry = !borrow;
        if same_name_table {
            carry && RADIUS_X < screen_x
        } else {
            !carry && u16::from(RADIUS_X) + u16::from(screen_x) < 256
        }
    } else {
        let carry_y = slot.y >= viewport.scroll_y as u8;
        if same_name_table {
            carry_y && RADIUS_X < screen_y
        } else if carry_y {
            false
        } else {
            let adj = screen_y.wrapping_sub(16);
            u16::from(RADIUS_X) + u16::from(adj) < 240
        }
    }
}

/// 旧 `AreObjectsTouching`：屏幕坐标直接比较，半径和为 Samus + PowerUp(3/3)，忽略 hi。
fn are_objects_touching(player: &Player, slot: PowerUpSlot) -> bool {
    let samus_y = (player.position.y & 255) as u8;
    let samus_x = (player.position.x & 255) as u8;
    let radius_y = u16::from(player.collision_half_height()) + 3;
    let radius_x = u16::from(crate::player::HALF_WIDTH) + 3;
    let dy = (i16::from(samus_y) - i16::from(slot.y)).unsigned_abs();
    let dx = (i16::from(samus_x) - i16::from(slot.x)).unsigned_abs();
    dy < radius_y && dx < radius_x
}

/// 旧 `GetItemXYPos`：按地图格/滚动方向/偏移与名表位修正得到物品图格 ID 坐标。
fn get_item_xy_pos(viewport: Viewport, display_page: u8, item_hi: u8) -> (u8, u8) {
    let mut item_x = viewport.map_x;
    let mut item_y = viewport.map_y;
    let vertical = viewport.direction.code() >> 1 == 0;
    let plus = viewport.direction.code() & 1 != 0;
    if vertical {
        if plus && viewport.scroll_y as u8 != 0 {
            item_y = item_y.wrapping_sub(1);
        }
    } else if plus && viewport.scroll_x != 0 {
        item_x = item_x.wrapping_sub(1);
    }
    if (display_page ^ item_hi) & 1 != 0 {
        if vertical {
            item_y = item_y.wrapping_add(1);
        } else {
            item_x = item_x.wrapping_add(1);
        }
    }
    (item_x, item_y)
}

/// 道具授予（旧 `UpdateAllPowerUps` 授予分支，含 S4 核正：type9/10 均导弹罐 +5）。
fn grant_item(kind: ItemKind, player: &mut Player) {
    match kind {
        ItemKind::Bombs => {
            player.abilities = player.abilities.with(AbilitySet::BOMBS);
        }
        ItemKind::HighJump => {
            player.abilities = player.abilities.with(AbilitySet::HIGH_JUMP);
        }
        ItemKind::LongBeam => {
            player.abilities = player.abilities.with(AbilitySet::LONG_BEAM);
        }
        ItemKind::ScrewAttack => {
            player.abilities = player.abilities.with(AbilitySet::SCREW_ATTACK);
        }
        ItemKind::MorphBall => {
            player.abilities = player.abilities.with(AbilitySet::MORPH_BALL);
        }
        ItemKind::VariaSuit => {
            player.abilities = player.abilities.with(AbilitySet::VARIA_SUIT);
        }
        ItemKind::WaveBeam => {
            player.abilities = player
                .abilities
                .without(AbilitySet::WAVE_BEAM)
                .without(AbilitySet::ICE_BEAM)
                .with(AbilitySet::WAVE_BEAM);
        }
        ItemKind::IceBeam => {
            player.abilities = player
                .abilities
                .without(AbilitySet::WAVE_BEAM)
                .without(AbilitySet::ICE_BEAM)
                .with(AbilitySet::ICE_BEAM);
        }
        ItemKind::EnergyTank => player.collect_energy_tank(),
        ItemKind::MissileTank | ItemKind::MissileDoor => {
            player.add_to_max_missiles(5);
        }
        ItemKind::MotherBrain
        | ItemKind::Zebetite1
        | ItemKind::Zebetite2
        | ItemKind::Zebetite3
        | ItemKind::Zebetite4
        | ItemKind::Zebetite5 => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{TILE_COLUMNS, TILE_ROWS};
    use crate::room::RoomStatueRecord;
    use game_domain::{AreaId, Position, RoomCell, RoomLayout, ScrollDirection, StatueKind, TileRef};

    fn test_room() -> RoomState {
        let layout = RoomLayout {
            columns: TILE_COLUMNS,
            rows: TILE_ROWS,
            cells: vec![
                RoomCell {
                    tile: TileRef { tile: 255, palette: 0 },
                    passable: true,
                };
                usize::from(TILE_COLUMNS) * usize::from(TILE_ROWS)
            ],
            palette: 0,
        };
        RoomState {
            area: AreaId::from_raw(0),
            room: 0,
            layout,
            doors: Vec::new(),
            elevators: Vec::new(),
            elevator_types: Vec::new(),
            enemies: Vec::new(),
            pipe_bug_holes: Vec::new(),
            special_items: Vec::new(),
            special_spawns: Vec::new(),
            statues: vec![RoomStatueRecord {
                kind: StatueKind::Kraid,
            }],
            palette_change: None,
            destroyed_tiles: Vec::new(),
            other_layout: None,
            other_doors: Vec::new(),
            other_enemies: Vec::new(),
            other_pipe_bug_holes: Vec::new(),
            other_special_items: Vec::new(),
            other_special_spawns: Vec::new(),
            other_tourian_items: Vec::new(),
            tourian_items: Vec::new(),
            other_statues: Vec::new(),
            other_elevators: Vec::new(),
            other_elevator_types: Vec::new(),
            other_palette_change: None,
            other_destroyed_tiles: Vec::new(),
            active_page: 0,
            layout_cell: game_domain::MapCell::new(0, 0),
            other_layout_cell: None,
        }
    }

    fn viewport(direction: ScrollDirection, scroll_x: u8, scroll_y: u8) -> Viewport {
        Viewport {
            scroll_x: u16::from(scroll_x),
            scroll_y: u16::from(scroll_y),
            map_x: 3,
            map_y: 4,
            direction,
        }
    }

    #[test]
    fn spawn_for_entry_clears_target_page_and_skips_collected() {
        let mut system = PickupSystem::new();
        let mut history = ItemHistory::new();
        history.push(ItemId::new(ItemKind::Bombs, 3, 4));
        let records = [
            RoomPowerUpRecord {
                kind: ItemKind::Bombs,
                map_x: 3,
                map_y: 4,
                y: 8,
                x: 8,
            },
            RoomPowerUpRecord {
                kind: ItemKind::HighJump,
                map_x: 3,
                map_y: 4,
                y: 56,
                x: 88,
            },
            RoomPowerUpRecord {
                kind: ItemKind::MissileTank,
                map_x: 3,
                map_y: 4,
                y: 72,
                x: 104,
            },
            RoomPowerUpRecord {
                kind: ItemKind::EnergyTank,
                map_x: 3,
                map_y: 4,
                y: 88,
                x: 120,
            },
        ];
        system.spawn_for_entry(&records, 3, 4, 1, &history);
        assert_eq!(system.slots()[0].kind, Some(ItemKind::HighJump));
        assert_eq!(system.slots()[0].y, 56);
        assert_eq!(system.slots()[0].x, 88);
        assert_eq!(system.slots()[0].name_table, 1);
        assert_eq!(system.slots()[1].kind, Some(ItemKind::MissileTank));
        assert_eq!(system.slots()[1].name_table, 1);

        let records = [RoomPowerUpRecord {
            kind: ItemKind::MorphBall,
            map_x: 3,
            map_y: 4,
            y: 16,
            x: 16,
        }];
        system.spawn_for_entry(&records, 3, 4, 1, &history);
        assert_eq!(system.slots()[0].kind, Some(ItemKind::MorphBall));
        assert_eq!(system.slots()[1].kind, None);
    }

    #[test]
    fn clear_for_page_only_clears_matching_page() {
        let mut system = PickupSystem::new();
        let history = ItemHistory::new();
        let records = [
            RoomPowerUpRecord {
                kind: ItemKind::Bombs,
                map_x: 3,
                map_y: 4,
                y: 56,
                x: 88,
            },
            RoomPowerUpRecord {
                kind: ItemKind::HighJump,
                map_x: 3,
                map_y: 4,
                y: 56,
                x: 88,
            },
        ];
        system.spawn_for_entry(&records[..1], 3, 4, 1, &history);
        system.spawn_for_entry(&records[1..], 3, 4, 0, &history);
        system.clear_for_page(1);
        assert_eq!(system.slots()[0].kind, None);
        assert_eq!(system.slots()[1].kind, Some(ItemKind::HighJump));
    }

    #[test]
    fn power_up_visibility_matches_horizontal_scroll_window() {
        let same = PowerUpSlot {
            kind: Some(ItemKind::Bombs),
            y: 50,
            x: 120,
            name_table: 0,
        };
        let hidden = PowerUpSlot { x: 101, ..same };
        let other = PowerUpSlot {
            name_table: 1,
            x: 50,
            ..same
        };
        let view = viewport(ScrollDirection::Right, 100, 0);
        assert!(power_up_visible(same, view, 0));
        assert!(!power_up_visible(hidden, view, 0));
        assert!(power_up_visible(other, view, 0));
        let boundary = PowerUpSlot { x: 97, ..other };
        assert!(!power_up_visible(boundary, view, 0));
    }

    #[test]
    fn power_up_visibility_matches_vertical_scroll_window() {
        let same = PowerUpSlot {
            kind: Some(ItemKind::Bombs),
            y: 60,
            x: 50,
            name_table: 0,
        };
        let view = viewport(ScrollDirection::Up, 0, 50);
        assert!(power_up_visible(same, view, 0));
        assert!(!power_up_visible(PowerUpSlot { y: 52, ..same }, view, 0));
        let other = PowerUpSlot {
            name_table: 1,
            y: 46,
            ..same
        };
        assert!(power_up_visible(other, view, 0));
        assert!(!power_up_visible(PowerUpSlot { y: 47, ..other }, view, 0));
    }

    #[test]
    fn get_item_xy_pos_applies_scroll_correction_and_page_bit() {
        let down = viewport(ScrollDirection::Down, 0, 10);
        assert_eq!(get_item_xy_pos(down, 0, 0), (3, 3));
        assert_eq!(get_item_xy_pos(down, 0, 1), (3, 4));
        let right = viewport(ScrollDirection::Right, 10, 0);
        assert_eq!(get_item_xy_pos(right, 0, 0), (2, 4));
        assert_eq!(get_item_xy_pos(right, 0, 1), (3, 4));
        let left = viewport(ScrollDirection::Left, 10, 0);
        assert_eq!(get_item_xy_pos(left, 0, 0), (3, 4));
    }

    #[test]
    fn update_grants_item_clears_slot_and_records_history() {
        let room = test_room();
        let mut player = Player::new_ready();
        player.position = Position { x: 88, y: 56 };
        let mut history = ItemHistory::new();
        let mut system = PickupSystem::new();
        system.slots[0] = PowerUpSlot {
            kind: Some(ItemKind::Bombs),
            y: 56,
            x: 88,
            name_table: 0,
        };
        system.item_room_music = 128;
        let picked = system.update(
            &room,
            viewport(ScrollDirection::Left, 0, 0),
            0,
            &mut player,
            &mut history,
        );
        assert_eq!(picked, vec![ItemKind::Bombs]);
        assert!(player.abilities.has(AbilitySet::BOMBS));
        assert_eq!(history.entries(), &[ItemId::new(ItemKind::Bombs, 3, 4)]);
        assert_eq!(system.slots()[0].kind, None);
        assert_eq!(system.slots()[0].y, 56);
        assert_eq!(system.power_up_delay(), 255);
        assert_eq!(system.item_room_music(), 1);
    }

    #[test]
    fn update_handles_beam_exclusivity_and_missile_pickups() {
        let room = test_room();
        let mut player = Player::new_ready();
        player.position = Position { x: 88, y: 56 };
        player.set_abilities(AbilitySet::empty().with(AbilitySet::ICE_BEAM));
        let mut history = ItemHistory::new();
        let mut system = PickupSystem::new();
        system.slots[0] = PowerUpSlot {
            kind: Some(ItemKind::WaveBeam),
            y: 56,
            x: 88,
            name_table: 0,
        };
        assert_eq!(
            system.update(
                &room,
                viewport(ScrollDirection::Left, 0, 0),
                0,
                &mut player,
                &mut history
            ),
            vec![ItemKind::WaveBeam]
        );
        assert!(player.abilities.has(AbilitySet::WAVE_BEAM));
        assert!(!player.abilities.has(AbilitySet::ICE_BEAM));
        assert!(history.is_empty(), "光束道具不进入历史");

        system.slots[0] = PowerUpSlot {
            kind: Some(ItemKind::EnergyTank),
            y: 56,
            x: 88,
            name_table: 0,
        };
        assert_eq!(
            system.update(
                &room,
                viewport(ScrollDirection::Left, 0, 0),
                0,
                &mut player,
                &mut history
            ),
            vec![ItemKind::EnergyTank]
        );
        assert_eq!(player.energy_tank_count(), 1);
        assert_eq!(player.health.energy, 1999);
        assert_eq!(history.len(), 1);

        player.missiles = 10;
        player.max_missiles = 20;
        for kind in [ItemKind::MissileTank, ItemKind::MissileDoor] {
            system.slots[0] = PowerUpSlot {
                kind: Some(kind),
                y: 56,
                x: 88,
                name_table: 0,
            };
            assert_eq!(
                system.update(
                    &room,
                    viewport(ScrollDirection::Left, 0, 0),
                    0,
                    &mut player,
                    &mut history
                ),
                vec![kind]
            );
        }
        assert_eq!(player.missiles, 20);
        assert_eq!(player.max_missiles, 30);
        assert_eq!(history.len(), 3);
    }

    #[test]
    fn update_skips_blocked_tile_and_visibly_hidden_slots() {
        let mut room = test_room();
        room.layout.cells[7 * usize::from(TILE_COLUMNS) + 11].passable = false;
        let mut player = Player::new_ready();
        player.position = Position { x: 88, y: 56 };
        let mut history = ItemHistory::new();
        let mut system = PickupSystem::new();
        system.slots[0] = PowerUpSlot {
            kind: Some(ItemKind::Bombs),
            y: 56,
            x: 88,
            name_table: 0,
        };
        assert_eq!(
            system.update(
                &room,
                viewport(ScrollDirection::Left, 0, 0),
                0,
                &mut player,
                &mut history
            ),
            Vec::new()
        );
        assert_eq!(system.slots()[0].kind, Some(ItemKind::Bombs));
        room.layout.cells[7 * usize::from(TILE_COLUMNS) + 11].passable = true;
        assert_eq!(
            system.update(
                &room,
                viewport(ScrollDirection::Right, 200, 0),
                0,
                &mut player,
                &mut history
            ),
            Vec::new()
        );
        assert!(history.is_empty());
    }

    #[test]
    fn update_collects_both_slots_in_one_frame() {
        let room = test_room();
        let viewport = Viewport {
            direction: ScrollDirection::Left,
            ..Viewport::default()
        };
        let mut system = PickupSystem::new();
        let history = ItemHistory::new();
        let records = [
            RoomPowerUpRecord {
                kind: ItemKind::Bombs,
                map_x: 0,
                map_y: 0,
                y: 24,
                x: 24,
            },
            RoomPowerUpRecord {
                kind: ItemKind::MorphBall,
                map_x: 0,
                map_y: 0,
                y: 24,
                x: 24,
            },
        ];
        system.spawn_for_entry(&records, 0, 0, 0, &history);
        let mut player = Player::new_ready();
        player.position = Position { x: 24, y: 24 };
        player.abilities = AbilitySet::empty();
        let mut history = ItemHistory::new();
        let picked = system.update(&room, viewport, 0, &mut player, &mut history);
        assert_eq!(picked, vec![ItemKind::Bombs, ItemKind::MorphBall]);
        assert_eq!(history.len(), 2);
        assert!(player.abilities.has(AbilitySet::BOMBS));
        assert!(player.abilities.has(AbilitySet::MORPH_BALL));
        assert!(system.slots().iter().all(|slot| slot.kind.is_none()));
    }
}
