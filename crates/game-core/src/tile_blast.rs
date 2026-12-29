//! 瓦片爆/复原子系统：旧 `UpdateAllTileBlasts 07:FE1B` / `UpdateTileBlast 07:FE27`
//! / `DrawTileBlast 07:FEDC` / `UpdateTileBlastAnim 07:FF54`（bank7）。
//!
//! 13 槽（`TileBlasts instanceof TileBlast $D`）。状态机：0 空 / 1 init /
//! 2 炸开动画 / 3 等待复原 / 4 复原动画 / 5 复原完成（结算碰撞后清槽）。
//! 弹体命中可炸瓦时记 claim（对应 NES `IsBlastTile 07:E9BE` 占槽），
//! 相位⑬按 claim 顺序占空槽并推进状态机，动画帧（`VRAMString`）直接写
//! 对应名表页的房间格（旧 `DrawTileBlast` 写 RoomRAM + 排 PPU 写）。

use game_data::assets;
use game_domain::{DamageSource, ScrollDirection};

use crate::enemies::geometry::check_collision_of_slots;
use crate::player::{Player, PlayerEvent, HALF_WIDTH};
use crate::room::RoomState;

/// 槽位数（旧 `TileBlasts instanceof TileBlast $D`）。
pub const SLOT_COUNT: usize = 13;

/// 复原等待计数（`UpdateTileBlast_Init`：`lda #$50 / sta TileBlasts.0.delay,x`）。
const RESPAWN_DELAY: u8 = 80;
/// 可通行阈值（与 `content::BLOCK_TILE_LIMIT` 同值：tile < 160 阻挡）。
const BLOCK_TILE_LIMIT: u8 = 160;
/// `TileBlastRespawnAnimIndexTable 07:FE79`：type → `TileBlastAnim` 字节偏移
/// （`TileBlastAnim@N - TileBlastAnim`，每项 4 B：3 帧 + `$FE`）。
const RESPAWN_ANIM_INDEX: [u8; 10] = [24, 28, 32, 0, 4, 8, 12, 16, 36, 20];

/// 弹体命中可炸瓦时记录的占槽请求（旧 `IsBlastTile 07:E9BE` 的 `@foundSlot`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileBlastClaim {
    /// 2×2 大瓦左上角列（已按 `and #$DE` 逻辑对齐）。
    pub column: u8,
    /// 2×2 大瓦左上角行。
    pub row: u8,
    /// 所在名表页（`0/1`，与 `RoomState::layout_for_page` 同约定）。
    pub page: u8,
    /// 爆/复原子类型（`TileBlasts.type`）。
    pub kind: u8,
    /// 原始区号（`InArea` 低 4 位语义；用于 `assets::background_tile_pattern` 取图案）。
    pub area: u8,
}

impl TileBlastClaim {
    /// 按 NES 规则算 `type`：`InArea==$11 && tile==$76` ⇒ 4，否则
    /// `((tile+$10) & $3C) >> 2`。
    #[must_use]
    pub fn new(column: u8, row: u8, page: u8, tile: u8, area: u8) -> Self {
        let in_area = area & 15;
        let kind = if in_area == 1 && tile == 118 {
            4
        } else {
            (tile.wrapping_add(16) & 60) >> 2
        };
        Self {
            column: column & !1,
            row: row & !1,
            page: page & 1,
            kind,
            area,
        }
    }
}

/// 一个瓦片爆槽的语义状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TileBlastSlot {
    pub routine: u8,
    pub anim_frame: u8,
    pub anim_delay: u8,
    pub anim_index: u8,
    pub delay: u8,
    pub column: u8,
    pub row: u8,
    pub page: u8,
    pub kind: u8,
    pub area: u8,
}

/// 瓦片爆/复原系统全部槽。跨房间保留（NES 进房不清 `TileBlasts`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TileBlastSystem {
    pub slots: [TileBlastSlot; SLOT_COUNT],
}

impl TileBlastSystem {
    /// 从槽 12 向槽 0 找首个空槽（`routine==0`）登记 claim（`IsBlastTile 07:E9CC`）；
    /// 无空槽返回 `false`。
    pub fn claim(&mut self, claim: TileBlastClaim) -> bool {
        let Some(slot) = self.slots.iter_mut().rev().find(|slot| slot.routine == 0) else {
            return false;
        };
        *slot = TileBlastSlot {
            routine: 1,
            column: claim.column,
            row: claim.row,
            page: claim.page,
            kind: claim.kind,
            area: claim.area,
            ..TileBlastSlot::default()
        };
        true
    }

    /// `UpdateAllStatues_Bridge 07:DADA`：雕像桥生成时占槽 0..=7（8 个 TileBlast）。
    ///
    /// NES 循环：`ldx #(8-1)*_sizeof_TileBlasts.0`（槽 7 起）、`ldy #$08` 递减到 1，
    /// 每轮写 `routine=3`（等待复原）、`delay=y*2`（16..2）、`type=4`（通用可击砖
    /// 复原动画）、`roomRAMPtr+1=(Statue.hi<<2)|$62`（页 0/1）、`roomRAMPtr=y*2+8`。
    /// 故槽 s（0..=7）对应 y=s+1：`delay=2*(s+1)`、列 = `2*(s+1)+8 = 10+2*s`，
    /// 行 16（`$62xx` 相对 RoomRAM 基址 `$6000` 偏移 `$200`）。
    pub fn spawn_bridge(&mut self, page: u8, area: u8) {
        for slot_index in 0..8usize {
            let y = slot_index as u8 + 1;
            self.slots[slot_index] = TileBlastSlot {
                routine: 3,
                delay: y.wrapping_mul(2),
                kind: 4,
                page: page & 1,
                row: 16,
                column: 10 + 2 * (slot_index as u8),
                area,
                ..TileBlastSlot::default()
            };
        }
    }

    /// 在册槽数（测试/诊断用）。
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|slot| slot.routine != 0).count()
    }

    /// `DeleteOffscreenRoomSprites 07:EC9B` 的 TileBlast 分支：即将被 `SetupRoom`
    /// 重绘的名表页上的槽全部清空（`routine ← 0`），另一页槽保留。
    pub fn delete_offscreen_room_sprites(&mut self, target_page: u8) {
        for slot in &mut self.slots {
            if (target_page ^ slot.page) & 1 == 0 {
                slot.routine = 0;
            }
        }
    }

    /// `UpdateAllTileBlasts 07:FE1B`：槽 12→0 降序更新；`UpdateTileBlastAnim`
    /// 遇 `$FE` 的 `pla/pla/rts` 让余下槽本帧不更新。
    pub fn update_all(
        &mut self,
        room: &mut RoomState,
        player: &mut Player,
        frame_count: u8,
        scroll_direction: ScrollDirection,
        name_table_control: u8,
        events: &mut Vec<PlayerEvent>,
    ) {
        for index in (0..SLOT_COUNT).rev() {
            if self.update_one(
                index,
                room,
                player,
                frame_count,
                scroll_direction,
                name_table_control,
                events,
            ) {
                return;
            }
        }
    }

    /// `UpdateTileBlast 07:FE27`；返回 `true` = 走 `$FE` 双弹返回（停环）。
    fn update_one(
        &mut self,
        index: usize,
        room: &mut RoomState,
        player: &mut Player,
        frame_count: u8,
        scroll_direction: ScrollDirection,
        name_table_control: u8,
        events: &mut Vec<PlayerEvent>,
    ) -> bool {
        match self.slots[index].routine {
            0 => false,
            1 => {
                // UpdateTileBlast_Init：routine++、SetTileAnim(0)、delay=$50，落入 Animating。
                self.slots[index].routine = 2;
                self.set_tile_anim(index, 0);
                self.slots[index].delay = RESPAWN_DELAY;
                self.update_anim(index, room, 2)
            }
            3 => {
                // UpdateTileBlast_WaitToRespawn：仅 FrameCount&3==0 时减 1。
                if frame_count & 3 != 0 {
                    return false;
                }
                let delay = self.slots[index].delay.wrapping_sub(1);
                self.slots[index].delay = delay;
                if delay != 0 {
                    return false;
                }
                self.slots[index].routine = 4;
                let kind = usize::from(self.slots[index].kind);
                self.set_tile_anim(index, *RESPAWN_ANIM_INDEX.get(kind).unwrap_or(&0));
                false
            }
            5 => {
                // UpdateTileBlast_Respawned：先清 routine，再判碰撞/伤害。
                self.slots[index].routine = 0;
                self.respawn_over_samus(index, player, scroll_direction, name_table_control, events);
                false
            }
            2 | 4 => self.update_anim(index, room, 2),
            _ => false,
        }
    }

    /// `SetTileAnim 07:FE6D`：`animIndex ← A` / `animDelay ← 0`。
    fn set_tile_anim(&mut self, index: usize, anim_index: u8) {
        self.slots[index].anim_index = anim_index;
        self.slots[index].anim_delay = 0;
    }

    /// `UpdateTileBlastAnim 07:FF54`；返回 `true` = 命中 `$FE` 尾（停环）。
    fn update_anim(&mut self, index: usize, room: &mut RoomState, delay_reset: u8) -> bool {
        let delay = self.slots[index].anim_delay;
        if delay != 0 {
            let d = delay - 1;
            self.slots[index].anim_delay = d;
            if d != 0 {
                return false;
            }
        }
        self.slots[index].anim_delay = delay_reset;
        let table = assets::tile_blast_anim();
        let pos = usize::from(self.slots[index].anim_index);
        let id = table.get(pos).copied().unwrap_or(254);
        if id == 254 {
            self.slots[index].routine = self.slots[index].routine.wrapping_add(1);
            return true;
        }
        self.slots[index].anim_frame = id;
        self.slots[index].anim_index = self.slots[index].anim_index.wrapping_add(1);
        if self.draw(index, room) {
            return false;
        }
        // 绘制失败：撤销 animIndex 自增，下帧重试（asm 原样）。
        self.slots[index].anim_index = self.slots[index].anim_index.wrapping_sub(1);
        false
    }

    /// `DrawTileBlast 07:FEDC`：把 `anim_frame` 对应的 VRAM 串写入槽所在页的
    /// 房间格（行内 +1、行末跨 32 列）。不可通行性由 tile id 重算
    /// （`$80-$9F` 固实、`$00/$FF` 空），palette 保持原值。
    fn draw(&self, index: usize, room: &mut RoomState) -> bool {
        let slot = self.slots[index];
        let Some(src) = assets::background_tile_pattern(slot.area, slot.anim_frame) else {
            return false;
        };
        if src.is_empty() {
            return false;
        }
        let packed = src[0];
        let width = packed & 15;
        let height = packed >> 4;
        let Some(layout) = room.layout_for_page_mut(slot.page) else {
            return false;
        };
        let mut source = 1usize;
        for dy in 0..height {
            for dx in 0..width {
                let tile = src.get(source).copied().unwrap_or(255);
                source += 1;
                let column = u16::from(slot.column) + u16::from(dx);
                let row = u16::from(slot.row) + u16::from(dy);
                if column >= layout.columns || row >= layout.rows {
                    continue;
                }
                let cell_index = usize::from(row) * usize::from(layout.columns) + usize::from(column);
                if let Some(cell) = layout.cells.get_mut(cell_index) {
                    cell.tile.tile = u16::from(tile);
                    cell.passable = tile >= BLOCK_TILE_LIMIT;
                }
            }
        }
        true
    }

    /// `UpdateTileBlast_Respawned 07:FE83`：2×2 大瓦中心与 Samus 碰撞（半径
    /// `4+radiusY` / `4+radiusX`），命中则 `KnockSamusBackIfCollided` + 伤害 80（BCD）。
    fn respawn_over_samus(
        &mut self,
        index: usize,
        player: &mut Player,
        scroll_direction: ScrollDirection,
        name_table_control: u8,
        events: &mut Vec<PlayerEvent>,
    ) {
        let slot = self.slots[index];
        let center_y = slot.row.wrapping_mul(8).wrapping_add(8);
        let center_x = slot.column.wrapping_mul(8).wrapping_add(8);
        let collision = check_collision_of_slots(
            (center_y, center_x, slot.page),
            (
                player.position.y as u8,
                player.position.x as u8,
                // 旧 `GetObjectYSlotPosition`：Samus 页位先异或 `PPUCTRL_ZP`；
                // 瓦片页位来自 `roomRAMPtr` 高位，不经过该异或。
                (player.name_table_page() ^ name_table_control) & 1,
            ),
            4u8.wrapping_add(player.collision_half_height()),
            4u8.wrapping_add(HALF_WIDTH),
            scroll_direction.code(),
        );
        if collision.no_overlap {
            return;
        }
        let player_events = player.apply_damage(
            80,
            DamageSource::EnemyBody {
                same_column: collision.dist_x == 0,
                from_left: collision.dist_hi & 1 != 0,
            },
        );
        events.extend(player_events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{START_AREA, START_ROOM};
    use crate::player::Player;
    use crate::world::WorldState;

    fn test_room() -> RoomState {
        let world = WorldState::new();
        RoomState::load(
            START_AREA,
            START_ROOM,
            world.viewport.map_x,
            world.viewport.map_y,
            world.viewport.direction,
        )
        .expect("起始房")
    }

    fn set_cell(room: &mut RoomState, column: u16, row: u16, tile: u16) {
        let index = usize::from(row) * usize::from(room.layout.columns) + usize::from(column);
        room.layout.cells[index].tile.tile = tile;
        room.layout.cells[index].passable = tile >= u16::from(BLOCK_TILE_LIMIT);
    }

    fn run(
        system: &mut TileBlastSystem,
        room: &mut RoomState,
        player: &mut Player,
        frame_count: u8,
    ) -> Vec<PlayerEvent> {
        let mut events = Vec::new();
        system.update_all(room, player, frame_count, ScrollDirection::Down, 0, &mut events);
        events
    }

    #[test]
    fn update_all_visits_slots_descending_and_stops_on_retreat_marker() {
        let mut room = test_room();
        let mut player = Player::new_ready();
        let anim = assets::tile_blast_anim();
        let retreat = anim.iter().position(|&id| id == 254).expect("动画表应含 $FE 停环尾");
        let mut system = TileBlastSystem::default();
        // 槽 12 的动画指针正落在 $FE：本拍置 routine 3 并触发 $FE 早停。
        system.slots[SLOT_COUNT - 1].routine = 2;
        system.slots[SLOT_COUNT - 1].anim_index = retreat as u8;
        // 槽 0 也处于 Init：若按升序或不停环，它会被更新。
        system.slots[0].routine = 1;
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 3, "最高槽先更新并停环");
        assert_eq!(system.slots[0].routine, 1, "低槽不应在 $FE 早停之后被更新");
        // 对照：同样状态删去 $FE 槽后，槽 0 在同拍正常推进。
        let mut system2 = TileBlastSystem::default();
        system2.slots[0].routine = 1;
        run(&mut system2, &mut room, &mut player, 0);
        assert_eq!(system2.slots[0].routine, 2);
    }

    #[test]
    fn blast_animates_through_frames_to_empty_tile_then_waits() {
        let mut room = test_room();
        let page = room.active_page();
        for row in 4..6 {
            for column in 4..6 {
                set_cell(&mut room, column, row, 128);
            }
        }
        let mut system = TileBlastSystem::default();
        assert!(system.claim(TileBlastClaim::new(4, 4, page, 128, 0)));
        assert_eq!(system.active_count(), 1);
        let mut player = Player::new_ready();
        // tick 1：Init 落入 Animating，绘制 VRAMString06；delay ← $50。
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 2);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_frame, 6);
        assert_eq!(system.slots[SLOT_COUNT - 1].delay, RESPAWN_DELAY);
        assert!(!room.layout.is_passable(4, 4));
        // tick 2：animDelay 2→1。
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_delay, 1);
        // tick 3：VRAMString07。
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_frame, 7);
        assert!(!room.layout.is_passable(4, 4));
        run(&mut system, &mut room, &mut player, 0);
        // tick 5：VRAMString00（空瓦）→ 2×2 全部可通行。
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_frame, 0);
        assert!(room.layout.is_passable(4, 4));
        assert!(room.layout.is_passable(5, 5));
        run(&mut system, &mut room, &mut player, 0);
        // tick 7：$FE → routine 3（等待复原）。
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 3);
    }

    #[test]
    fn respawn_delay_decrements_only_every_fourth_frame_count() {
        let mut room = test_room();
        let page = room.active_page();
        let mut system = TileBlastSystem::default();
        assert!(system.claim(TileBlastClaim::new(4, 4, page, 128, 0)));
        let mut player = Player::new_ready();
        for _ in 0..7 {
            run(&mut system, &mut room, &mut player, 0);
        }
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 3);
        assert_eq!(system.slots[SLOT_COUNT - 1].delay, RESPAWN_DELAY);
        // FrameCount&3 != 0：不递减。
        for frame in 1..4u8 {
            run(&mut system, &mut room, &mut player, frame);
            assert_eq!(system.slots[SLOT_COUNT - 1].delay, RESPAWN_DELAY);
        }
        // FrameCount&3 == 0：减一。
        run(&mut system, &mut room, &mut player, 4);
        assert_eq!(system.slots[SLOT_COUNT - 1].delay, RESPAWN_DELAY - 1);
        // 79 次递减后到 0 → routine 4，按 type 查偏移表取复原动画。
        for _ in 0..(RESPAWN_DELAY - 1) {
            run(&mut system, &mut room, &mut player, 0);
        }
        assert_eq!(system.slots[SLOT_COUNT - 1].delay, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 4);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_index, RESPAWN_ANIM_INDEX[4]);
    }

    #[test]
    fn respawned_blast_damages_samus_at_metatile_center() {
        let mut room = test_room();
        let page = room.active_page();
        let mut system = TileBlastSystem::default();
        assert!(system.claim(TileBlastClaim::new(4, 4, page, 128, 0)));
        let mut player = Player::new_ready();
        for _ in 0..7 {
            run(&mut system, &mut room, &mut player, 0);
        }
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 3);
        for _ in 0..RESPAWN_DELAY {
            run(&mut system, &mut room, &mut player, 0);
        }
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 4);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_index, RESPAWN_ANIM_INDEX[4]);
        for _ in 0..7 {
            run(&mut system, &mut room, &mut player, 0);
        }
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 5);
        // 2×2 大瓦中心 = ((row+1)*8, (column+1)*8) = (40, 40)；把 Samus 放到该点，
        // 并把 x 高位对齐瓦片页（页 0 时 x=40，页 1 时 x=40+256）。
        player.position = game_domain::Position {
            x: 40 + 256 * i32::from(page),
            y: 40,
        };
        player.invulnerable_frames = 0;
        let events = run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 0);
        assert!(!events.is_empty(), "命中应产生受击事件");
        assert_eq!(player.health.energy, 250, "300 - BCD 80 = 250");
    }

    #[test]
    fn blast_draw_targets_claim_page_not_active_page() {
        let mut room = test_room();
        let active = room.active_page();
        let other = active ^ 1;
        room.other_layout = Some(room.layout.clone());
        for row in 4..6 {
            for column in 4..6 {
                set_cell(&mut room, column, row, 128);
                let other_layout = room.other_layout.as_mut().expect("other layout");
                let index = usize::from(row) * usize::from(other_layout.columns) + usize::from(column);
                other_layout.cells[index].tile.tile = 128;
                other_layout.cells[index].passable = false;
            }
        }
        let mut system = TileBlastSystem::default();
        assert!(system.claim(TileBlastClaim::new(4, 4, other, 128, 0)));
        let mut player = Player::new_ready();
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[SLOT_COUNT - 1].anim_frame, 6);
        let active_tile = room.layout.cell(4, 4).expect("活动页格").tile.tile;
        let other_tile = room
            .other_layout
            .as_ref()
            .expect("另一页")
            .cell(4, 4)
            .expect("另一页格")
            .tile
            .tile;
        assert_eq!(active_tile, 128, "活动页不得被改写");
        assert_ne!(other_tile, 128, "目标页应写入 VRAMString 帧");
    }

    #[test]
    fn claims_use_highest_free_slots_like_is_blast_tile() {
        let mut system = TileBlastSystem::default();
        assert!(system.claim(TileBlastClaim::new(4, 4, 0, 128, 0)));
        assert_eq!(system.slots[SLOT_COUNT - 1].routine, 1);
        assert_eq!(system.slots[0].routine, 0);
        assert!(system.claim(TileBlastClaim::new(4, 4, 0, 128, 0)));
        assert_eq!(system.slots[SLOT_COUNT - 2].routine, 1);
    }

    #[test]
    fn bridge_spawn_fills_eight_await_respawn_slots_like_nes() {
        let mut system = TileBlastSystem::default();
        system.spawn_bridge(1, 0);
        for slot_index in 0..8usize {
            let slot = system.slots[slot_index];
            assert_eq!(slot.routine, 3, "槽 {slot_index} 应在等待复原");
            assert_eq!(slot.delay, 2 * (slot_index as u8 + 1));
            assert_eq!(slot.kind, 4);
            assert_eq!(slot.area, 0);
            assert_eq!(slot.page, 1);
            assert_eq!(slot.row, 16);
            assert_eq!(slot.column, 10 + 2 * (slot_index as u8));
        }
        for slot in &system.slots[8..] {
            assert_eq!(slot.routine, 0, "槽 8..12 不得被桥占用");
        }
    }

    #[test]
    fn bridge_blasts_respawn_progressively_and_write_bridge_tiles() {
        let mut room = RoomState::load(0, 43, 4, 2, ScrollDirection::Left).expect("Room 43 有雕像记录");
        let mut player = Player::new_ready();
        let mut system = TileBlastSystem::default();
        let page = room.active_page();
        system.spawn_bridge(page, 0);
        assert!(room.layout.is_passable(10, 16));
        // FrameCount&3 != 0：`UpdateTileBlast_WaitToRespawn` 不递减。
        for _ in 0..4 {
            run(&mut system, &mut room, &mut player, 1);
        }
        assert_eq!(system.slots[0].delay, 2);
        assert!(room.layout.is_passable(10, 16));
        // FrameCount&3 == 0：槽 0 delay 2→1→0，进入复原动画（type=4 → @1）。
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[0].delay, 1);
        run(&mut system, &mut room, &mut player, 0);
        assert_eq!(system.slots[0].routine, 4);
        assert_eq!(system.slots[0].anim_index, RESPAWN_ANIM_INDEX[4]);
        // 复原动画：07（$9E/$9F）→ 06（$9C/$9D）→ 01（$80..$83）。
        for _ in 0..40 {
            run(&mut system, &mut room, &mut player, 0);
            if !room.layout.is_passable(10, 16) {
                break;
            }
        }
        for _ in 0..40 {
            run(&mut system, &mut room, &mut player, 0);
            if system.slots[0].routine == 0 {
                break;
            }
        }
        assert_eq!(system.slots[0].routine, 0);
        let cell = |column, row| {
            room.layout
                .cell(column, row)
                .unwrap_or_else(|| panic!("({column},{row}) 越界"))
                .tile
                .tile
        };
        assert_eq!(cell(10, 16), 128);
        assert_eq!(cell(11, 16), 129);
        assert_eq!(cell(10, 17), 130);
        assert_eq!(cell(11, 17), 131);
        assert!(!room.layout.is_passable(10, 16));
        // 跑满全部 8 块：列 10..=25 两行桥面都写为 $80..$83。
        for tick in 0..400u32 {
            run(&mut system, &mut room, &mut player, (tick % 4) as u8);
        }
        assert_eq!(system.active_count(), 0);
        for column in 10..=25u16 {
            assert!(!room.layout.is_passable(column, 16), "col {column}");
            assert!(!room.layout.is_passable(column, 17), "col {column} row 17");
        }
    }

    #[test]
    fn delete_offscreen_room_sprites_clears_only_target_page() {
        let mut system = TileBlastSystem::default();
        assert!(system.claim(TileBlastClaim::new(4, 4, 0, 128, 0)));
        assert!(system.claim(TileBlastClaim::new(4, 4, 1, 128, 0)));
        assert!(system.claim(TileBlastClaim::new(6, 4, 0, 128, 0)));
        assert_eq!(system.active_count(), 3);
        system.delete_offscreen_room_sprites(0);
        assert_eq!(system.active_count(), 1, "页 0 槽清空，页 1 槽保留");
        assert_eq!(system.slots[SLOT_COUNT - 2].routine, 1);
        assert_eq!(system.slots[SLOT_COUNT - 2].page, 1);
    }
}
