//! 门系统：四门槽运行时状态、七态门状态机与门滚屏/换房过渡。
//!
//! 语义来源：`docs/spec/stage2-slice2-world-presentation.md` §4.4（`R-DOOR-1..6`）
//! 与旧核心 `crates/legacy-core/src/world/{room_draw,door,update}.rs`、
//! `crates/legacy-core/src/samus/{physics,handler}.rs`；最终依据为
//! `refs/m1disasm` 汇编。本模块不使用 NES 内存布局。
//!
//! S2 范围只实现蓝门、蓝门（换音乐）与竖向蓝门的完整状态机；红门与十发导弹门
//! 仅解析类型并保持关闭（解锁/道具历史/持久开关下放 S4）。

use crate::{ItemHistory, ItemId, ItemKind, PlayerAction, Position, RoomLayout};

use crate::player::Player;
use crate::room::{RoomDoor, RoomState};
use crate::scroll::ScrollState;
use crate::weapons::{DoorHit, DoorHitKind};

/// 四个门槽的槽位偏移（按 `((MapPosX+MapPosY)&1)<<1 | side` 索引）。
const DOOR_SLOTS: [u8; 4] = [0, 48, 32, 16];
/// 左/右门在房间中的横向像素位置（右门 240、左门 16）。
const DOOR_XS: [u8; 2] = [240, 16];
/// 门实瓦列的起点（槽位奇偶索引：右 232、左 16）。
const DOOR_X_TABLE: [u8; 2] = [232, 16];
/// 门实瓦的六行起始与数量（行 10..=15）。
const DOOR_TILE_ROW_START: u16 = 80;
const DOOR_TILE_ROW_COUNT: u16 = 6;
/// 门实瓦与开门空气瓦。
const DOOR_SOLID_TILE: u16 = 78;
const DOOR_AIR_TILE: u16 = 255;
/// 门开合动画重置/基线（仅语义帧计数，无视觉表）。
const ANIM_CLOSED_RESET: u8 = 48;
const ANIM_CLOSED_BASE: u8 = 46;
const ANIM_OPEN_RESET: u8 = 44;
const ANIM_OPEN_BASE: u8 = 41;
/// 蓝门打开后重新关闭所需的偶数帧计数。
const DOOR_REOPEN_TICKS: u8 = 80;
/// `_id_FrameNone`（`refs/m1disasm/SRC/constants.asm:130`）：本拍不绘制。
const FRAME_NONE: u8 = 247;
/// 门关闭帧 `ObjFrame_DoorClosed`（`common_sprite_data.asm`）。
const FRAME_DOOR_CLOSED: u8 = 49;
/// 门开合帧 `ObjFrame_DoorOpenClose`（`common_sprite_data.asm`）。
const FRAME_DOOR_OPEN_CLOSE: u8 = 51;
/// 进门延迟。
const DOOR_ENTRY_DELAY: u8 = 18;
/// 门滚屏结束后的延迟。
const DOOR_SCROLL_DELAY: u8 = 32;

/// 门槽的七态（0 空、1 初始化、2 关闭、3 开启、4 让萨姆斯进入、5 滚屏、6 让萨姆斯出门）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorPhase {
    Empty,
    Init,
    Closed,
    Open,
    LetSamusIn,
    Scroll,
    LetSamusOut,
}

impl DoorPhase {
    /// 由状态码还原；超出 0..=6 返回 `None`。
    #[must_use]
    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Empty),
            1 => Some(Self::Init),
            2 => Some(Self::Closed),
            3 => Some(Self::Open),
            4 => Some(Self::LetSamusIn),
            5 => Some(Self::Scroll),
            6 => Some(Self::LetSamusOut),
            _ => None,
        }
    }

    /// 投影为状态码（0..=6）。
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Empty => 0,
            Self::Init => 1,
            Self::Closed => 2,
            Self::Open => 3,
            Self::LetSamusIn => 4,
            Self::Scroll => 5,
            Self::LetSamusOut => 6,
        }
    }
}

/// 门槽运行时状态（按显示页存储，共两页）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorRuntime {
    /// 门侧（决定门位置与出门方向语义）。
    pub side: DoorSide,
    /// 门锁型。
    pub kind: DoorKind,
    /// 门槽位偏移（语义槽值；0/16/32/48）。
    pub slot: u8,
    /// 门所在显示页（0/1）。
    pub page: u8,
    /// 门状态码（0..=6，见 [`DoorPhase`]）。
    pub phase: u8,
    /// 门剩余耐久/重关计数。
    pub hp: u8,
    /// 本帧是否被命中；门更新后清零。
    pub hit: bool,
    /// 开合动画重置索引（旧 `animResetIndex`）。
    pub anim_reset: u8,
    /// 开合动画表索引（旧 `animIndex`，`ObjectAnimIndexTbl` 下标）。
    pub anim_index: u8,
    /// 动画帧延迟计数（旧 `UpdateObjAnim` 6 帧周期语义）。
    pub anim_delay: u8,
    /// 当前显示帧编号（旧 `animFrame`；`0xF7`=`FrameNone` 不绘制）。
    pub anim_frame: u8,
    /// 本 tick 是否调用了 `DrawDoor`（渲染据此决定是否绘制，含 status=0 当拍）。
    pub drawn: bool,
    /// 门所在房间的地图坐标（历史坐标语义）。
    pub map_x: u8,
    /// 门所在房间的地图坐标（历史坐标语义）。
    pub map_y: u8,
}

impl DoorRuntime {
    /// 门锁型是否属于 S2 实现的蓝门族。
    #[must_use]
    pub const fn is_blue_family(&self) -> bool {
        matches!(self.kind, DoorKind::Blue | DoorKind::BlueWithMusicSwap)
    }

    /// 门型对应的初始耐久。
    #[must_use]
    const fn initial_hp(&self) -> u8 {
        match self.kind {
            DoorKind::Red => 5,
            DoorKind::Blue => 1,
            DoorKind::Missile => 10,
            DoorKind::BlueWithMusicSwap => 1,
        }
    }

    /// 语义化门侧索引（右 0 / 左 1）。
    #[must_use]
    const fn side_slot_index(&self) -> usize {
        match self.side {
            DoorSide::Right => 0,
            DoorSide::Left => 1,
        }
    }
}

/// 门系统：两显示页的门槽表与门过渡全局状态。
#[derive(Debug, Clone)]
pub struct DoorSystem {
    pages: [Vec<DoorRuntime>; 2],
    active_page: u8,
    entry_status: u8,
    scroll_status: u8,
    samus_door_data: u8,
    door_delay: u8,
    mirror_control: u8,
    return_action: PlayerAction,
    out_direction: i8,
    opened_history: Vec<ItemId>,
    pending_sfx: Vec<crate::sound::SfxId>,
}

impl DoorSystem {
    /// 创建门系统：从当前房间内容构建活动页门槽，另一页为空。
    #[must_use]
    pub fn new(doors: &[RoomDoor], active_page: u8, map_x: u8, map_y: u8) -> Self {
        Self::new_with_history(doors, active_page, map_x, map_y, &ItemHistory::new())
    }

    /// 创建门系统，并按道具历史跳过已收集的红门/十发导弹门。
    #[must_use]
    pub fn new_with_history(doors: &[RoomDoor], active_page: u8, map_x: u8, map_y: u8, history: &ItemHistory) -> Self {
        let page = active_page & 1;
        let mut pages: [Vec<DoorRuntime>; 2] = [Vec::new(), Vec::new()];
        pages[usize::from(page)] = build_page(doors, page, map_x, map_y, history);
        Self {
            pages,
            active_page: page,
            entry_status: 0,
            scroll_status: 0,
            samus_door_data: 0,
            door_delay: 0,
            mirror_control: 0,
            return_action: PlayerAction::Standing,
            out_direction: 1,
            opened_history: Vec::new(),
            pending_sfx: Vec::new(),
        }
    }

    /// 装载另一显示页（切房时新内容写入另一页）。
    pub fn load_other_page(&mut self, page: u8, doors: &[RoomDoor], map_x: u8, map_y: u8) {
        self.load_other_page_with_history(page, doors, map_x, map_y, &ItemHistory::new());
    }

    /// 装载另一显示页，并按道具历史跳过已收集的红门/十发导弹门。
    pub fn load_other_page_with_history(
        &mut self,
        page: u8,
        doors: &[RoomDoor],
        map_x: u8,
        map_y: u8,
        history: &ItemHistory,
    ) {
        let page = page & 1;
        self.pages[usize::from(page)] = build_page(doors, page, map_x, map_y, history);
    }

    /// 取出本帧开门写入的 MissileDoor 历史条目（由 Sim 合并进 ItemHistory）。
    pub fn take_opened_history(&mut self) -> Vec<ItemId> {
        std::mem::take(&mut self.opened_history)
    }

    /// 切换活动显示页（保留两页门状态）。
    pub fn activate_page(&mut self, page: u8) {
        self.active_page = page & 1;
    }

    /// MotherBrain SetTimeBomb 成功后生成结局蓝门（旧 `SpawnDoor` 语义）。
    ///
    /// 门位于目标页左下/左行槽 `DOOR_SLOTS[parity|1]`，立即开启并写开门空气瓦；
    /// 目标显示页未载入时返回 false（旧绘制/VRAM 槽失败的可观测等价）。
    pub fn spawn_dynamic_blue_door(&mut self, room: &mut RoomState, page: u8, map_x: u8, map_y: u8) -> bool {
        let page = page & 1;
        let has_layout = if page == room.active_page() & 1 {
            true
        } else {
            room.other_layout.is_some()
        };
        if !has_layout {
            return false;
        }
        let parity = ((map_x.wrapping_add(map_y)) & 1) << 1;
        let slot = DOOR_SLOTS[usize::from(parity | 1)];
        self.pages[usize::from(page)].retain(|door| del_side_and_slot(door, slot));
        self.pages[usize::from(page)].push(DoorRuntime {
            side: DoorSide::Left,
            kind: DoorKind::Blue,
            slot,
            page,
            phase: DoorPhase::Open.code(),
            hp: 1,
            hit: false,
            anim_reset: ANIM_OPEN_RESET,
            anim_index: ANIM_OPEN_RESET,
            anim_delay: 0,
            anim_frame: FRAME_NONE,
            drawn: false,
            map_x,
            map_y,
        });
        write_door_tile(room, page, slot, DOOR_AIR_TILE);
        true
    }

    /// 当前活动页的门槽集合。
    #[must_use]
    pub fn doors(&self) -> &[DoorRuntime] {
        &self.pages[usize::from(self.active_page)]
    }

    /// 当前活动页门槽的可变访问（碰撞测试/门状态初始化用）。
    #[must_use]
    pub(crate) fn doors_mut(&mut self) -> &mut [DoorRuntime] {
        &mut self.pages[usize::from(self.active_page)]
    }

    /// 当前活动显示页（0/1）。
    #[must_use]
    pub const fn active_page(&self) -> u8 {
        self.active_page & 1
    }

    /// 两页门槽（下标 0/1）。
    #[must_use]
    pub fn pages(&self) -> &[Vec<DoorRuntime>; 2] {
        &self.pages
    }

    /// 活动页上指定门侧的门。
    #[must_use]
    pub fn door(&self, side: DoorSide) -> Option<&DoorRuntime> {
        self.doors().iter().find(|door| door.side == side)
    }

    /// 门进入状态语义投影（旧 `DoorEntryStatus`）。
    #[must_use]
    pub const fn entry_status(&self) -> u8 {
        self.entry_status
    }

    /// 夹具注入：直接写 `DoorEntryStatus`（旧 `$0056`）。
    ///
    /// `tools/movie_ref/room_sweep.py` 的放置夹具写 1；`ScrollDoor 07:E1F1`
    /// 据此推进门滚屏 pan（`ScrollRight` 2px/帧），回绕后 `DoOneDoorScroll`
    /// 置 5 结束。仿真 tick 不借此绕行；仅供场景放置注入。
    pub fn set_entry_status(&mut self, entry_status: u8) {
        self.entry_status = entry_status;
    }

    /// 门滚动方向码投影（旧 `DoorScrollStatus`）。
    #[must_use]
    pub const fn scroll_status(&self) -> u8 {
        self.scroll_status
    }

    /// 测试注入门滚动状态（生产路径由 `SamusEnterDoor` 写入）。
    #[cfg(test)]
    pub(crate) fn set_scroll_status_for_test(&mut self, status: u8) {
        self.scroll_status = status;
    }

    /// 进门方向数据投影（旧 `SamusDoorData`）。
    #[must_use]
    pub const fn samus_door_data(&self) -> u8 {
        self.samus_door_data
    }

    /// 门延迟投影（旧 `DoorDelay`）。
    #[must_use]
    pub const fn door_delay(&self) -> u8 {
        self.door_delay
    }

    /// 镜像控制语义投影（旧 `MirrorCntrl`）。
    #[must_use]
    pub const fn mirror_control(&self) -> u8 {
        self.mirror_control
    }

    /// 本 tick 投射物撞门通知：按门型过滤弹种并置命中标志。
    /// 把本帧投射物门格命中分发到门槽；返回未匹配任何门的命中（供雕像回退）。
    pub fn apply_weapon_hits(&mut self, hits: &[DoorHit], layout: &RoomLayout) -> Vec<Position> {
        let page = self.active_page;
        let mut unmatched = Vec::new();
        for hit in hits {
            let col = (hit.position.x >> 3) as u16;
            let row = (hit.position.y >> 3) as u16;
            let first_row = DOOR_TILE_ROW_START >> 3;
            let mut matched_door = false;
            let mut door_sfx: Option<crate::sound::SfxId> = None;
            if row >= first_row && row < first_row + DOOR_TILE_ROW_COUNT {
                for door in &mut self.pages[usize::from(page)] {
                    if door.phase == 0 {
                        continue;
                    }
                    let door_col = u16::from(DOOR_X_TABLE[door.side_slot_index()] >> 3);
                    if col == door_col && tile_at(layout, col, row).is_some_and(|t| t < 160) {
                        matched_door = true;
                        if door_accepts_hit(door, hit) {
                            door.hit = true;
                        }
                        if door_sfx.is_none() && !door.is_blue_family() {
                            let missile_like = matches!(hit.kind, DoorHitKind::Missile)
                                || (matches!(hit.kind, DoorHitKind::BulletExplode) && hit.anim_reset == 145);
                            door_sfx = Some(if missile_like {
                                crate::sound::SfxId::SamusBall
                            } else {
                                crate::sound::SfxId::Metal
                            });
                        }
                    }
                }
            }
            if let Some(id) = door_sfx {
                self.pending_sfx.push(id);
            }
            if !matched_door {
                unmatched.push(hit.position);
            }
        }
        unmatched
    }

    /// 取走本帧累积的玩法音效请求。
    pub fn take_pending_sfx(&mut self) -> Vec<crate::sound::SfxId> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// 两显示页门槽逐一推进七态状态机。
    pub fn update_all(&mut self, room: &mut RoomState, player_screen_x: u8, player_page: u8, frame_count: u32) {
        for page in 0..2u8 {
            let mut page_doors = std::mem::take(&mut self.pages[usize::from(page)]);
            for index in 0..page_doors.len() {
                let mut door = page_doors[index].clone();
                door.drawn = false;
                let pair = self.update_one(&mut door, room, player_screen_x, player_page, frame_count);
                if let Some(pair_slot) = pair {
                    self.pending_sfx.push(crate::sound::SfxId::Door);
                    for other in page_doors.iter_mut() {
                        if other.slot == pair_slot {
                            other.phase = 6;
                            other.anim_reset = ANIM_OPEN_RESET;
                            other.anim_index = ANIM_OPEN_BASE;
                            other.anim_delay = 0;
                            other.hit = false;
                        }
                    }
                    // 配对门（slot^16）位于另一显示页：重扫两页，不只看当前页。
                    let other_page = page ^ 1;
                    for other in &mut self.pages[usize::from(other_page)] {
                        if other.slot == pair_slot {
                            other.phase = 6;
                            other.anim_reset = ANIM_OPEN_RESET;
                            other.anim_index = ANIM_OPEN_BASE;
                            other.anim_delay = 0;
                            other.hit = false;
                        }
                    }
                }
                page_doors[index] = door;
            }
            self.pages[usize::from(page)] = page_doors;
        }
    }

    fn update_one(
        &mut self,
        door: &mut DoorRuntime,
        room: &mut RoomState,
        player_screen_x: u8,
        player_page: u8,
        frame_count: u32,
    ) -> Option<u8> {
        match door.phase {
            0 => None,
            1 => {
                // 旧 UpdateDoor_Init 07:8B9D：inc status；reset/index=48、delay=0；
                // 写实心瓦；hp；尾部落到 DrawDoor（07:8BB1）→ UpdateObjAnim 07:DC8F
                // 装载 ObjectAnimIndexTbl[48]=DoorClosed(49)。
                door.phase = 2;
                door.hp = door.initial_hp();
                door.anim_reset = ANIM_CLOSED_RESET;
                door.anim_index = ANIM_CLOSED_RESET;
                door.anim_delay = 0;
                write_door_tile(room, door.page, door.slot, DOOR_SOLID_TILE);
                draw_door(door);
                None
            }
            2 => {
                // 旧 UpdateDoor_Closed 07:8BD5：未命中→DrawDoor；命中→hp--，
                // 仍存活→DrawDoor；归零→status=3、hp=0x50、reset=44、A=41
                // → DoorSubRoutine8C7E（SetObjectXSlotAnimIndex，delay=0）→ SFX_Door，
                // **该拍不调 DrawDoor**（ASM 注释明言 BUG，门不绘制）。
                if !door.hit {
                    draw_door(door);
                    return None;
                }
                let remaining = door.hp.saturating_sub(1);
                door.hp = remaining;
                if remaining != 0 {
                    draw_door(door);
                    return None;
                }
                door.phase = 3;
                door.hp = DOOR_REOPEN_TICKS;
                door.anim_reset = ANIM_OPEN_RESET;
                door.anim_index = ANIM_OPEN_BASE;
                door.anim_delay = 0;
                // NES 07:8BD5 HP 归零分支只设 status/hp/reset/index/delay，不改 animFrame
                // （保持闭门帧 49）；当拍不调 DrawDoor 由 update_all 清 drawn 体现。
                door.hit = false;
                self.pending_sfx.push(crate::sound::SfxId::Door);
                None
            }
            3 => {
                // 旧 UpdateDoor_Open 07:8C01：进门判定 → status=4 → GotoDrawDoor；
                // 动画未完（animIndex < animReset）→ GotoDrawDoor；
                // 首拍全开（hp==0x50）→ 空气瓦、非蓝门记历史并 status=0 → DrawDoor；
                // 蓝门每偶数帧 hp--，归零 → DoorSubRoutine8C61 重关后落到 DrawDoor。
                let door_x = DOOR_XS[door.side_slot_index()];
                if self.entry_status != 0 && door.page == (player_page & 1) && (player_screen_x ^ door_x) & 128 == 0 {
                    door.phase = 4;
                    draw_door(door);
                    return None;
                }
                if door.anim_index < door.anim_reset {
                    draw_door(door);
                    return None;
                }
                if door.hp == DOOR_REOPEN_TICKS {
                    write_door_tile(room, door.page, door.slot, DOOR_AIR_TILE);
                    if !door.is_blue_family() {
                        let history_x = if matches!(door.side, DoorSide::Left) {
                            door.map_x.wrapping_sub(1)
                        } else {
                            door.map_x
                        };
                        self.opened_history
                            .push(ItemId::new(ItemKind::MissileDoor, history_x, door.map_y));
                        door.phase = 0;
                        draw_door(door);
                        return None;
                    }
                }
                if frame_count % 2 == 0 && door.is_blue_family() {
                    let remaining = door.hp.saturating_sub(1);
                    door.hp = remaining;
                    if remaining == 0 {
                        close_door(door, room);
                        self.pending_sfx.push(crate::sound::SfxId::Door);
                        draw_door(door);
                        return None;
                    }
                }
                draw_door(door);
                None
            }
            4 => {
                // 旧 UpdateDoor_LetSamusIn 07:8C84：entry<5 → 实心瓦、关动画
                // （reset=48、index=46、delay=0）、status=5、SFX_Door；两支都跳 DrawDoor。
                if self.entry_status < 5 {
                    write_door_tile(room, door.page, door.slot, DOOR_SOLID_TILE);
                    door.anim_reset = ANIM_CLOSED_RESET;
                    door.anim_index = ANIM_CLOSED_BASE;
                    door.anim_delay = 0;
                    door.phase = 5;
                    self.pending_sfx.push(crate::sound::SfxId::Door);
                }
                draw_door(door);
                None
            }
            5 => {
                // 旧 UpdateDoor_Scroll 07:8CC6：entry==5 → 配对门 status=6、
                // reset=44、index=41、delay=0；当前门 status=2；两支都 DrawDoor。
                if self.entry_status == 5 {
                    door.phase = 2;
                    draw_door(door);
                    return Some(door.slot ^ 16);
                }
                draw_door(door);
                None
            }
            6 => {
                // 旧 UpdateDoor_LetSamusOut 07:8CF0：entry!=0 → DrawDoor；
                // entry==0 → DoorSubRoutine8C61 重关后落到 DrawDoor。
                if self.entry_status == 0 {
                    close_door(door, room);
                    self.pending_sfx.push(crate::sound::SfxId::Door);
                }
                draw_door(door);
                None
            }
            _ => None,
        }
    }

    /// 每帧推进一步门滚屏（调用方每帧调用两次，等价旧 2px/帧）。
    pub fn scroll_door(&mut self, scroll: &mut ScrollState, player_screen_x: u8) {
        match self.entry_status {
            1 => {
                let _ = scroll.scroll_right();
                if scroll.viewport.scroll_x == 0 {
                    self.do_one_door_scroll(5, scroll);
                }
            }
            2 => {
                let _ = scroll.scroll_left();
                if scroll.viewport.scroll_x == 0 {
                    self.do_one_door_scroll(5, scroll);
                }
            }
            3 => {
                let _ = scroll.scroll_down();
                self.vertical_room_centered(scroll, player_screen_x);
            }
            4 => {
                let _ = scroll.scroll_up();
                self.vertical_room_centered(scroll, player_screen_x);
            }
            _ => {}
        }
    }

    fn vertical_room_centered(&mut self, scroll: &mut ScrollState, player_screen_x: u8) {
        if scroll.viewport.scroll_y != 0 {
            return;
        }
        // NES `VerticalRoomCentered 07:E21B`（`refs/m1disasm/SRC/prg7_engine.asm:7036-7040`）：
        // 竖滚居中完成后清空两个名表页的门挡字。
        scroll.runtime.scroll_blocks = [0, 0];
        let x = if player_screen_x & 128 != 0 { 1 } else { 2 };
        self.toggle_scroll_and_finish(x, scroll);
    }

    fn do_one_door_scroll(&mut self, x: u8, scroll: &mut ScrollState) {
        self.door_delay = DOOR_SCROLL_DELAY;
        if self.samus_door_data & 32 != 0 {
            self.mirror_control = 71;
            self.entry_status = x;
            return;
        }
        if self.scroll_status < 3 {
            self.toggle_scroll_and_finish(x, scroll);
            return;
        }
        self.mirror_control = 71;
        self.entry_status = x;
    }

    fn toggle_scroll_and_finish(&mut self, x: u8, scroll: &mut ScrollState) {
        let code = scroll.viewport.direction.code() ^ 3;
        if let Some(direction) = crate::ScrollDirection::from_code(code) {
            scroll.viewport.direction = direction;
        }
        self.mirror_control ^= 8;
        self.entry_status = x;
    }

    /// 旧 `SamusEnterDoor`：玩家通过门通道瓦时进入门状态（含 L8B6D 居中续步）。
    pub fn samus_enter_door(&mut self, player: &mut Player, scroll: &mut ScrollState) -> bool {
        if self.entry_status != 0 || player.door_data == 0 {
            return false;
        }
        let screen_x = (player.position.x & 255) as u8;
        // 旧 `SamusEnterDoor 07:8B13`：进门即清「当前显示页」的门挡字节
        // （`lda PPUCTRL_ZP / eor #$01 / and #$01 / tay / lsr / sta ScrollBlockOnNameTable3,y`
        // —— `lsr` 后 A=0，即 `$6C + (display_page ^ 1) = 0`）。门挡按名表页 ^ 1 索引，
        // 这一字节正是 `GetRoomNum` 在门滚屏 `ScrollX==0` 时读到的字节；不清则门滚屏
        // 会被本房间侧门挡住（门滚屏起始 ScrollX==0 时尤其如此）。
        scroll.runtime.scroll_blocks[usize::from((scroll.runtime.display_page & 1) ^ 1)] = 0;
        self.samus_door_data = (player.door_data << 4) | player_action_code(player.action);
        let horizontal = scroll.viewport.direction.code() & 2 != 0;
        let mut x = if horizontal {
            2 - (screen_x >> 7)
        } else if scroll.viewport.scroll_y != 0 && (scroll.runtime.display_page ^ player.name_table_page()) & 1 != 0 {
            // 旧 `SamusEnterDoor`：`PPUCTRL_ZP eor Samus.hi`；`Samus.hi` 含竖滚 y 回绕
            // 累计翻转（`name_table_page()`），不是裸的 x 高位奇偶。
            3
        } else {
            4
        };
        self.scroll_status = x;
        self.entry_status = x | 128;
        self.door_delay = DOOR_ENTRY_DELAY;
        self.return_action = player.action;
        // 旧 `SamusDoorDir` $4E 取自 `SamusMoveHorizontally` 的移动方向（右 0 / 左 1），
        // 不是 `Samus.facing`：f9523 反向输入但横向位移仍向右时 NES 出门方向为右。
        self.out_direction = player.door_direction;
        player.door_data = 0;
        player.action = PlayerAction::EnteringDoor;
        if self.entry_status & 128 != 0 && self.entry_status & 127 == 4 && scroll.viewport.scroll_y == 0 {
            self.vertical_room_centered(scroll, screen_x);
            x = if screen_x & 128 != 0 { 1 } else { 2 };
            self.entry_status = x | 128;
        }
        true
    }

    /// 旧 `samus_door` handler：门内延迟、清 bit7、完成并恢复玩家动作。
    /// 返回本 tick 是否完成门过渡（完成拍需要 `SamusDoor` 的音乐分支）。
    pub fn samus_door_handler(&mut self, player: &mut Player) -> bool {
        if self.entry_status < 5 {
            return false;
        }
        let delay = self.door_delay.saturating_sub(1);
        self.door_delay = delay;
        if delay != 0 {
            self.move_out_door(player);
            return false;
        }
        if self.entry_status & 128 != 0 {
            let rest = self.entry_status & 127;
            self.entry_status = rest;
            if rest != 0 {
                return false;
            }
        }
        self.doors_remove_if_offscreen();
        self.move_out_door(player);
        self.samus_door_data = 0;
        self.entry_status = 0;
        player.action = self.return_action;
        // `SamusDoor 07:D3E7` 只调 `StopVertMovement 07:D147`（清 speedY 与 speedSubPixelY），
        // 保留 `SamusAccelY` / `SamusJumpDsplcmnt`：出门后若仍在空中必须继续走空中径。
        player.stop_vertical_speed();
        true
    }

    /// 旧 `Doors_RemoveIfOffScreen`：交接完成时清掉非活动显示页的门槽（旧页门）。
    pub fn doors_remove_if_offscreen(&mut self) {
        let active = self.active_page & 1;
        let other_page = active ^ 1;
        for door in &mut self.pages[usize::from(other_page)] {
            if door.phase != 0 {
                door.phase = 0;
                door.hp = 0;
                door.hit = false;
            }
        }
    }

    fn move_out_door(&mut self, player: &mut Player) {
        player.position.x += i32::from(self.out_direction);
    }
}

/// 旧 `DrawDoor 07:8BB1`：清 isHit 后经 `AnimDrawObject 07:DE47` 调
/// `UpdateObjAnim 07:DC8F` 推进/装载当前显示帧，随后 `ObjDrawFrame 07:DE4A`。
fn draw_door(door: &mut DoorRuntime) {
    door.hit = false;
    door.drawn = true;
    update_obj_anim(door);
}

/// 旧 `UpdateObjAnim 07:DC8F`（`refs/m1disasm/SRC/prg7_engine.asm:5837-5866`）：
/// `animDelay` 非 0 时先递减，非 0 则本拍不换帧；为 0 时重设 6 帧周期，
/// 以 `animIndex` 查 `ObjectAnimIndexTbl`，读到 `FrameEnd(0xFF)` 时改从
/// `animResetIndex` 重读，读到帧号则写入 `animFrame` 并 `animIndex += 1`。
fn update_obj_anim(door: &mut DoorRuntime) {
    if door.anim_delay != 0 {
        door.anim_delay -= 1;
        if door.anim_delay != 0 {
            return;
        }
    }
    door.anim_delay = 6;
    let data = game_data::assets::sprite_data();
    let mut index = door.anim_index;
    for _ in 0..16 {
        let Some(frame) = data.get(usize::from(index)).copied() else {
            return;
        };
        if frame == 255 {
            index = door.anim_reset;
            continue;
        }
        door.anim_frame = frame;
        door.anim_index = index.wrapping_add(1);
        return;
    }
}

fn close_door(door: &mut DoorRuntime, room: &mut RoomState) {
    // 旧 DoorSubRoutine8C61/8C76：hp=1、写实心瓦、status=2、reset=48、index=46、delay=0。
    door.phase = 2;
    door.hp = 1;
    door.anim_reset = ANIM_CLOSED_RESET;
    door.anim_index = ANIM_CLOSED_BASE;
    door.anim_delay = 0;
    write_door_tile(room, door.page, door.slot, DOOR_SOLID_TILE);
    door.hit = false;
}

fn door_accepts_hit(door: &DoorRuntime, hit: &DoorHit) -> bool {
    if door.is_blue_family() {
        return true;
    }
    matches!(hit.kind, DoorHitKind::Missile)
        || (matches!(hit.kind, DoorHitKind::BulletExplode) && hit.anim_reset == 145)
}

fn del_side_and_slot(door: &DoorRuntime, slot: u8) -> bool {
    matches!(door.side, DoorSide::Left) && door.slot == slot
}

fn build_page(doors: &[RoomDoor], page: u8, map_x: u8, map_y: u8, history: &ItemHistory) -> Vec<DoorRuntime> {
    let parity = ((map_x.wrapping_add(map_y)) & 1) << 1;
    let mut built = Vec::new();
    for door in doors {
        let side_index = if matches!(door.side, DoorSide::Left) { 1 } else { 0 };
        let slot = DOOR_SLOTS[usize::from(parity | side_index)];
        if built.iter().any(|runtime: &DoorRuntime| runtime.slot == slot) {
            continue;
        }
        if !matches!(door.kind, DoorKind::Blue | DoorKind::BlueWithMusicSwap) {
            let history_x = if matches!(door.side, DoorSide::Left) {
                map_x.wrapping_sub(1)
            } else {
                map_x
            };
            if history.contains(&ItemId::new(ItemKind::MissileDoor, history_x, map_y)) {
                continue;
            }
        }
        built.push(DoorRuntime {
            side: door.side,
            kind: door.kind,
            slot,
            page,
            phase: 1,
            hp: 0,
            hit: false,
            anim_reset: ANIM_CLOSED_RESET,
            anim_index: ANIM_CLOSED_RESET,
            anim_delay: 0,
            anim_frame: FRAME_NONE,
            drawn: false,
            map_x,
            map_y,
        });
    }
    built
}

fn tile_at(layout: &RoomLayout, column: u16, row: u16) -> Option<u16> {
    if column >= layout.columns || row >= layout.rows {
        return None;
    }
    let index = usize::from(row) * usize::from(layout.columns) + usize::from(column);
    layout.cells.get(index).map(|cell| cell.tile.tile)
}

fn write_door_tile(room: &mut RoomState, page: u8, slot: u8, tile: u16) {
    let column = u16::from(DOOR_X_TABLE[usize::from((slot >> 4) & 1)] >> 3);
    let target = if page & 1 == room.active_page {
        &mut room.layout
    } else {
        match room.other_layout.as_mut() {
            Some(layout) => layout,
            None => return,
        }
    };
    for delta in 0..DOOR_TILE_ROW_COUNT {
        let row = (DOOR_TILE_ROW_START >> 3) + delta;
        if column >= target.columns || row >= target.rows {
            continue;
        }
        let index = usize::from(row) * usize::from(target.columns) + usize::from(column);
        if let Some(cell) = target.cells.get_mut(index) {
            cell.tile.tile = tile;
            cell.passable = tile >= 160;
        }
    }
}

fn player_action_code(action: PlayerAction) -> u8 {
    match action {
        PlayerAction::Standing => 0,
        PlayerAction::Running => 1,
        PlayerAction::Jumping => 2,
        PlayerAction::Rolling => 3,
        PlayerAction::AimingUp => 4,
        PlayerAction::EnteringDoor => 5,
        PlayerAction::JumpingAimingUp => 6,
        PlayerAction::Elevator => 9,
        PlayerAction::Dead => 7,
        PlayerAction::Exploding => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{TILE_COLUMNS, TILE_ROWS};
    use crate::scroll::ScrollRuntime;
    use crate::sound::SfxId;
    use crate::{AreaId, Facing, RoomCell, ScrollDirection, TileRef, Viewport};

    fn empty_room() -> RoomState {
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
            statues: Vec::new(),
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
            layout_cell: crate::MapCell::new(0, 0),
            other_layout_cell: None,
        }
    }

    fn right_blue() -> RoomDoor {
        RoomDoor {
            side: DoorSide::Right,
            kind: DoorKind::Blue,
        }
    }

    #[test]
    fn dynamic_blue_door_spawns_open_left_slot_and_air_tile() {
        let mut room = empty_room();
        let row = 10usize;
        let col = 2usize;
        let index = row * usize::from(TILE_COLUMNS) + col;
        room.layout.cells[index].tile.tile = 78;
        let mut doors = DoorSystem::new(&[], 0, 0, 0);
        assert!(doors.spawn_dynamic_blue_door(&mut room, 0, 0, 0));
        let door = doors
            .pages
            .iter()
            .flatten()
            .find(|door| matches!(door.side, DoorSide::Left) && door.slot == 48)
            .expect("动态蓝门");
        assert_eq!(door.kind, DoorKind::Blue);
        assert_eq!(door.phase, DoorPhase::Open.code());
        assert_eq!(door.hp, 1);
        assert_eq!(door.anim_reset, ANIM_OPEN_RESET);
        assert_eq!(room.layout.cells[index].tile.tile, DOOR_AIR_TILE);
    }

    #[test]
    fn load_door_builds_slot_and_page_parity() {
        let system = DoorSystem::new(&[right_blue()], 0, 13, 7);
        let doors = system.doors();
        assert_eq!(doors.len(), 1);
        assert_eq!(doors[0].slot, 0);
        assert_eq!(doors[0].page, 0);
        assert_eq!(doors[0].side, DoorSide::Right);
        let other = DoorSystem::new(&[right_blue()], 0, 12, 7);
        assert_eq!(other.doors()[0].slot, 32);
    }

    #[test]
    fn init_writes_solid_tiles_and_blue_hit_opens() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 12, 7);
        system.update_all(&mut room, 128, 0, 0);
        let door = system.doors()[0].clone();
        assert_eq!(door.phase, 2);
        assert_eq!(door.hp, 1);
        for row in 10..16u16 {
            assert_eq!(tile_at(&room.layout, 29, row), Some(78));
        }
        assert_eq!(tile_at(&room.layout, 28, 10), Some(255));
        system.update_all(&mut room, 128, 0, 1);
        assert_eq!(system.doors()[0].phase, 2);
        system.pages[0][0].hit = true;
        system.update_all(&mut room, 128, 0, 1);
        assert_eq!(system.doors()[0].phase, 3);
        assert_eq!(system.doors()[0].hp, 80);
    }

    #[test]
    fn open_animation_then_air_and_reclose_on_even_frames() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(
            &[RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::BlueWithMusicSwap,
            }],
            0,
            12,
            7,
        );
        system.update_all(&mut room, 128, 0, 0);
        system.pages[0][0].hit = true;
        system.update_all(&mut room, 128, 0, 1);
        assert_eq!(system.doors()[0].phase, 3);
        // 旧 UpdateObjAnim 6 帧周期：命中在 f1，空气瓦在 H+14=f15 写入。
        for frame in 2..15u32 {
            system.update_all(&mut room, 128, 0, frame);
            assert_eq!(system.doors()[0].phase, 3);
            assert_eq!(
                tile_at(&room.layout, 2, 10),
                Some(78),
                "命中后第 {} 帧门仍应为实瓦",
                frame - 1
            );
        }
        system.update_all(&mut room, 128, 0, 15);
        assert_eq!(tile_at(&room.layout, 2, 10), Some(255));
        for frame in 16..=174u32 {
            system.update_all(&mut room, 128, 1, frame);
        }
        assert_eq!(system.doors()[0].phase, 2);
        assert_eq!(system.doors()[0].hp, 1);
        for row in 10..16u16 {
            assert_eq!(tile_at(&room.layout, 2, row), Some(78));
        }
    }

    #[test]
    fn closed_door_animation_advances_to_door_closed_frame() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(
            &[RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::Blue,
            }],
            0,
            12,
            7,
        );
        system.update_all(&mut room, 128, 0, 0);
        assert_eq!(system.pages[0][0].phase, 2);
        // UpdateDoor_Init → DrawDoor → UpdateObjAnim：delay=0 → 6，装表[48]=DoorClosed(49)。
        assert_eq!(system.pages[0][0].anim_index, ANIM_CLOSED_RESET + 1);
        assert_eq!(system.pages[0][0].anim_delay, 6);
        assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_CLOSED);
        for frame in 1..=20u32 {
            system.update_all(&mut room, 128, 0, frame);
            assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_CLOSED);
        }
        // close_door 语义：reset=48、index=46、delay=0；首拍 DrawDoor 装表[46]=DoorOpenClose(51)。
        let mut door = system.pages[0][0].clone();
        close_door(&mut door, &mut room);
        system.pages[0][0] = door;
        assert_eq!(system.pages[0][0].anim_index, ANIM_CLOSED_BASE);
        system.update_all(&mut room, 128, 0, 21);
        assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_OPEN_CLOSE);
        assert_eq!(system.pages[0][0].anim_index, ANIM_CLOSED_BASE + 1);
        assert_eq!(system.pages[0][0].anim_delay, 6);
        for frame in 22..=26u32 {
            system.update_all(&mut room, 128, 0, frame);
        }
        assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_OPEN_CLOSE);
        assert_eq!(system.pages[0][0].anim_index, ANIM_CLOSED_BASE + 1);
        system.update_all(&mut room, 128, 0, 27);
        assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_OPEN_CLOSE);
        assert_eq!(system.pages[0][0].anim_index, ANIM_CLOSED_RESET);
        for frame in 28..=32u32 {
            system.update_all(&mut room, 128, 0, frame);
        }
        system.update_all(&mut room, 128, 0, 33);
        assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_CLOSED);
        assert_eq!(system.pages[0][0].anim_index, ANIM_CLOSED_RESET + 1);
        for frame in 34..=60u32 {
            system.update_all(&mut room, 128, 0, frame);
            assert_eq!(system.pages[0][0].anim_frame, FRAME_DOOR_CLOSED);
        }
    }

    #[test]
    fn opening_door_follows_nes_anim_table_and_hp_zero_tick_is_not_drawn() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(
            &[RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Red,
            }],
            0,
            12,
            7,
        );
        system.update_all(&mut room, 100, 0, 0);
        let hit = DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Missile, 0);
        for frame in 1..=4u32 {
            system.apply_weapon_hits(&[hit], &room.layout);
            system.update_all(&mut room, 100, 0, frame);
        }
        assert_eq!(system.doors()[0].phase, 2);
        assert_eq!(system.doors()[0].hp, 1);
        assert_eq!(system.doors()[0].anim_frame, FRAME_DOOR_CLOSED);
        // HP 归零那拍：status=3、reset=44、animIndex=41、delay=0，且**不调 DrawDoor**
        // （areas_common.asm:1501-1515，UpdateDoor_Closed 01:8BD5 注释 BUG），
        // animFrame 保持闭门帧 49（NES 不改）→ 本拍不画门。
        system.apply_weapon_hits(&[hit], &room.layout);
        system.update_all(&mut room, 100, 0, 5);
        assert_eq!(system.doors()[0].phase, 3);
        assert_eq!(system.doors()[0].anim_reset, ANIM_OPEN_RESET);
        assert_eq!(system.doors()[0].anim_index, ANIM_OPEN_BASE);
        assert_eq!(system.doors()[0].anim_delay, 0);
        assert_eq!(system.doors()[0].anim_frame, FRAME_DOOR_CLOSED);
        assert!(!system.doors()[0].drawn, "HP 归零那拍不调 DrawDoor");
        // T+1：DrawDoor → UpdateObjAnim 装表[41]=DoorClosed(49)。
        system.update_all(&mut room, 100, 0, 6);
        assert_eq!(system.doors()[0].anim_frame, FRAME_DOOR_CLOSED);
        assert_eq!(system.doors()[0].anim_index, ANIM_OPEN_BASE + 1);
        assert_eq!(system.doors()[0].anim_delay, 6);
        // 6 拍后装表[42]=DoorClosed(49)（仍显示关帧）。
        for frame in 7..=12u32 {
            system.update_all(&mut room, 100, 0, frame);
        }
        assert_eq!(system.doors()[0].anim_frame, FRAME_DOOR_CLOSED);
        assert_eq!(system.doors()[0].anim_index, ANIM_OPEN_BASE + 2);
        assert_eq!(system.doors()[0].anim_delay, 6);
        // 再 6 拍后装表[43]=DoorOpenClose(51)。
        for frame in 13..=18u32 {
            system.update_all(&mut room, 100, 0, frame);
        }
        assert_eq!(system.doors()[0].anim_frame, FRAME_DOOR_OPEN_CLOSE);
        assert_eq!(system.doors()[0].anim_index, ANIM_OPEN_RESET);
        // T+14：首拍全开（hp==0x50）→ 写空气瓦、记历史、status=0，但仍走 DrawDoor
        // （07:8C4C `beq GotoDrawDoor`）多绘一帧 DoorOpenClose。
        system.update_all(&mut room, 100, 0, 19);
        assert_eq!(system.doors()[0].phase, 0);
        assert_eq!(system.doors()[0].anim_frame, FRAME_DOOR_OPEN_CLOSE);
        assert!(system.doors()[0].drawn);
        assert_eq!(
            system.take_opened_history(),
            vec![ItemId::new(ItemKind::MissileDoor, 12, 7)]
        );
        // 下一拍 status=0 → ExitSub，不调 DrawDoor，不再绘制。
        system.update_all(&mut room, 100, 0, 20);
        assert!(!system.doors()[0].drawn);
    }

    #[test]
    fn red_and_missile_doors_open_with_missile_shots_and_write_history_once() {
        for (kind, shots) in [(DoorKind::Red, 5u8), (DoorKind::Missile, 10u8)] {
            let mut room = empty_room();
            let mut system = DoorSystem::new(
                &[RoomDoor {
                    side: DoorSide::Right,
                    kind,
                }],
                0,
                12,
                7,
            );
            system.update_all(&mut room, 100, 0, 0);
            assert_eq!(system.doors()[0].phase, 2);
            assert_eq!(system.doors()[0].hp, shots);
            let hit = DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Missile, 0);
            for index in 0..shots {
                system.apply_weapon_hits(&[hit], &room.layout);
                system.update_all(&mut room, 100, 0, u32::from(index) + 1);
                if index + 1 < shots {
                    assert_eq!(system.doors()[0].phase, 2);
                    assert_eq!(system.doors()[0].hp, shots - (index + 1));
                }
            }
            assert_eq!(system.doors()[0].phase, 3);
            assert_eq!(system.doors()[0].hp, DOOR_REOPEN_TICKS);
            system.pages[0][0].anim_index = ANIM_OPEN_RESET;
            system.update_all(&mut room, 100, 0, 100);
            assert_eq!(system.doors()[0].phase, 0);
            assert_eq!(
                system.take_opened_history(),
                vec![ItemId::new(ItemKind::MissileDoor, 12, 7)]
            );
            system.update_all(&mut room, 100, 0, 101);
            assert!(system.take_opened_history().is_empty());
            for row in 10..=15 {
                assert_eq!(tile_at(&room.layout, 29, row), Some(255));
            }
        }
    }

    #[test]
    fn red_and_missile_doors_reject_beam_and_unqualified_explosion() {
        for kind in [DoorKind::Red, DoorKind::Missile] {
            let mut room = empty_room();
            let mut system = DoorSystem::new(
                &[RoomDoor {
                    side: DoorSide::Right,
                    kind,
                }],
                0,
                12,
                7,
            );
            system.update_all(&mut room, 100, 0, 0);
            system.apply_weapon_hits(
                &[
                    DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Beam, 0),
                    DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::BulletExplode, 144),
                ],
                &room.layout,
            );
            assert!(!system.doors()[0].hit);
            system.apply_weapon_hits(
                &[DoorHit::new(
                    Position { x: 232, y: 84 },
                    DoorHitKind::BulletExplode,
                    145,
                )],
                &room.layout,
            );
            assert!(system.doors()[0].hit);
        }
    }

    #[test]
    fn red_door_is_absent_when_history_already_contains_its_map_cell() {
        let mut history = ItemHistory::new();
        history.push(ItemId::new(ItemKind::MissileDoor, 12, 7));
        history.push(ItemId::new(ItemKind::MissileDoor, 11, 7));
        let system = DoorSystem::new_with_history(
            &[
                RoomDoor {
                    side: DoorSide::Right,
                    kind: DoorKind::Red,
                },
                RoomDoor {
                    side: DoorSide::Left,
                    kind: DoorKind::Missile,
                },
            ],
            0,
            12,
            7,
            &history,
        );
        assert!(system.pages()[0].is_empty());
    }

    #[test]
    fn apply_weapon_hits_marks_matching_blue_door_column() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 12, 7);
        system.update_all(&mut room, 100, 0, 0);
        system.apply_weapon_hits(
            &[DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Beam, 0)],
            &room.layout,
        );
        assert!(system.doors()[0].hit);
        system.pages[0][0].hit = false;
        system.apply_weapon_hits(
            &[DoorHit::new(Position { x: 100, y: 84 }, DoorHitKind::Beam, 0)],
            &room.layout,
        );
        system.apply_weapon_hits(
            &[DoorHit::new(Position { x: 232, y: 1000 }, DoorHitKind::Beam, 0)],
            &room.layout,
        );
        assert!(!system.doors()[0].hit);
    }

    #[test]
    fn task5_missile_door_hit_plays_missile_or_metal_sfx() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(
            &[RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Missile,
            }],
            0,
            12,
            7,
        );
        system.update_all(&mut room, 100, 0, 0);
        let _ = system.take_pending_sfx();

        system.apply_weapon_hits(
            &[DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Beam, 0)],
            &room.layout,
        );
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::Metal]);

        system.apply_weapon_hits(
            &[DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Missile, 0)],
            &room.layout,
        );
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::SamusBall]);

        system.apply_weapon_hits(
            &[DoorHit::new(
                Position { x: 232, y: 84 },
                DoorHitKind::BulletExplode,
                145,
            )],
            &room.layout,
        );
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::SamusBall]);

        system.apply_weapon_hits(
            &[DoorHit::new(
                Position { x: 232, y: 84 },
                DoorHitKind::BulletExplode,
                144,
            )],
            &room.layout,
        );
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::Metal]);

        // 蓝门家族命中不播金属/球音效。
        let mut blue = DoorSystem::new(
            &[RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Blue,
            }],
            0,
            12,
            7,
        );
        blue.update_all(&mut room, 100, 0, 0);
        let _ = blue.take_pending_sfx();
        blue.apply_weapon_hits(
            &[DoorHit::new(Position { x: 232, y: 84 }, DoorHitKind::Missile, 0)],
            &room.layout,
        );
        assert!(blue.take_pending_sfx().is_empty());
    }

    #[test]
    fn scroll_door_moves_right_until_entry_and_triggers_sequence() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 12, 7);
        system.update_all(&mut room, 100, 0, 0);
        let mut scroll = ScrollState::from_parts(
            Viewport {
                scroll_x: 240,
                scroll_y: 0,
                map_x: 12,
                map_y: 7,
                direction: ScrollDirection::Right,
            },
            ScrollRuntime::new(ScrollDirection::Right),
        );
        let mut player = Player::new_ready();
        player.door_data = 1;
        assert!(system.samus_enter_door(&mut player, &mut scroll));
        assert_eq!(system.entry_status(), 129);
        assert_eq!(system.scroll_status(), 1);
        assert_eq!(system.door_delay(), 18);
        assert_eq!(player.action, PlayerAction::EnteringDoor);
        for _ in 0..17 {
            system.scroll_door(&mut scroll, 200);
            assert_eq!(scroll.viewport.scroll_x, 240);
            system.samus_door_handler(&mut player);
        }
        system.samus_door_handler(&mut player);
        assert_eq!(system.entry_status(), 1);
        for _ in 0..8 {
            system.scroll_door(&mut scroll, 200);
            system.scroll_door(&mut scroll, 200);
            system.samus_door_handler(&mut player);
        }
        assert_eq!(scroll.viewport.scroll_x, 0);
        assert_eq!(system.entry_status(), 5);
        assert_eq!(system.door_delay(), 31);
        for _ in 0..30 {
            system.samus_door_handler(&mut player);
        }
        assert_eq!(player.action, PlayerAction::EnteringDoor);
        system.samus_door_handler(&mut player);
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(system.entry_status(), 0);
        assert_eq!(system.samus_door_data(), 0);
    }

    #[test]
    fn door_out_direction_uses_horizontal_movement_not_facing() {
        // f9523：输入反向（facing Left）但横向位移仍向右进门；旧 `SamusDoorDir`
        // 取移动方向（右 0），进门/出门 `MoveOutDoor` 应 +1，而不是 -1。
        let mut system = DoorSystem::new(&[], 0, 12, 7);
        let mut scroll = ScrollState::from_parts(
            Viewport {
                scroll_x: 240,
                scroll_y: 0,
                map_x: 12,
                map_y: 7,
                direction: ScrollDirection::Right,
            },
            ScrollRuntime::new(ScrollDirection::Right),
        );
        let mut player = Player::new_ready();
        player.door_data = 1;
        player.facing = Facing::Left;
        player.door_direction = 1;
        let before_x = player.position.x;
        assert!(system.samus_enter_door(&mut player, &mut scroll));
        let _ = system.samus_door_handler(&mut player);
        assert_eq!(player.position.x, before_x + 1);
    }

    #[test]
    fn vertical_room_centered_clears_both_scroll_block_pages() {
        let mut system = DoorSystem::new(&[], 0, 12, 7);
        system.entry_status = 4;
        let mut scroll = ScrollState::from_parts(
            Viewport {
                scroll_x: 0,
                scroll_y: 0,
                map_x: 12,
                map_y: 7,
                direction: ScrollDirection::Right,
            },
            ScrollRuntime::new(ScrollDirection::Right),
        );
        scroll.runtime.scroll_blocks = [crate::scroll::SCROLL_BLOCK_LEFT, crate::scroll::SCROLL_BLOCK_RIGHT];
        system.scroll_door(&mut scroll, 0);
        assert_eq!(scroll.runtime.scroll_blocks, [0, 0]);
    }

    #[test]
    fn vertical_room_centered_uses_half_and_toggles_direction() {
        let mut system = DoorSystem::new(&[], 0, 12, 7);
        system.entry_status = 4;
        let mut scroll = ScrollState::from_parts(
            Viewport {
                scroll_x: 0,
                scroll_y: 0,
                map_x: 12,
                map_y: 7,
                direction: ScrollDirection::Right,
            },
            ScrollRuntime::new(ScrollDirection::Right),
        );
        system.scroll_door(&mut scroll, 0);
        assert_eq!(system.entry_status(), 2);
        assert_eq!(scroll.viewport.direction, ScrollDirection::Up);
        assert_eq!(system.mirror_control(), 8);
    }

    #[test]
    fn vertical_door_entry_uses_samus_hi_with_vertical_page_flip() {
        // f3922 实测：竖滚房（Up、ScrollY=4≠0）进右门；display_page=1 且 Samus.hi=1
        // （x 高位 0，但此前竖滚 y 回绕累计翻转=1）→ PPUCTRL^Samus.hi 相同 → X=4（向上
        // 居中），不是 3（向下滚进下一竖房）。裸 x 高位奇偶会误判为 3。
        let mut system = DoorSystem::new(&[], 0, 11, 7);
        let mut scroll = ScrollState::from_parts(
            Viewport {
                scroll_x: 0,
                scroll_y: 4,
                map_x: 11,
                map_y: 7,
                direction: ScrollDirection::Up,
            },
            ScrollRuntime::new(ScrollDirection::Up),
        );
        scroll.runtime.display_page = 1;
        let mut player = Player::new_ready();
        player.position.x = 238;
        player.force_vertical_page_flip_for_test(true);
        player.door_data = 1;
        assert!(system.samus_enter_door(&mut player, &mut scroll));
        assert_eq!(system.entry_status(), 132); // 0x80 | 4 = ScrollUp
        assert_eq!(system.scroll_status(), 4);
    }

    #[test]
    fn entering_open_door_sequences_phase_four_five() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 240, 7);
        system.update_all(&mut room, 100, 0, 0);
        system.pages[0][0].hit = true;
        system.update_all(&mut room, 100, 0, 1);
        assert_eq!(system.doors()[0].phase, 3);
        system.pages[0][0].anim_index = 44;
        system.pages[0][0].hp = 80;
        system.entry_status = 129;
        system.update_all(&mut room, 200, 0, 2);
        assert_eq!(system.doors()[0].phase, 4);
        system.entry_status = 1;
        system.update_all(&mut room, 200, 0, 3);
        assert_eq!(system.doors()[0].phase, 5);
        system.entry_status = 5;
        system.update_all(&mut room, 200, 0, 4);
        assert_eq!(system.doors()[0].phase, 2);
    }

    #[test]
    fn entering_door_keeps_original_door_data_high_nibble_and_bit5_controls_mirror() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 12, 7);
        system.update_all(&mut room, 100, 0, 0);
        let mut scroll = ScrollState::from_parts(
            Viewport {
                scroll_x: 240,
                scroll_y: 0,
                map_x: 12,
                map_y: 7,
                direction: ScrollDirection::Right,
            },
            ScrollRuntime::new(ScrollDirection::Right),
        );
        let mut player = Player::new_ready();
        player.door_data = 2;
        assert!(system.samus_enter_door(&mut player, &mut scroll));
        assert_eq!(system.samus_door_data(), 32, "SamusDoorData = (原低 nibble<<4)|动作码");
        assert_eq!(system.entry_status(), 129);
        for _ in 0..18 {
            system.samus_door_handler(&mut player);
        }
        assert_eq!(system.entry_status(), 1);
        for _ in 0..8 {
            system.scroll_door(&mut scroll, 200);
            system.scroll_door(&mut scroll, 200);
        }
        assert_eq!(scroll.viewport.scroll_x, 0);
        assert_eq!(system.entry_status(), 5);
        assert_eq!(system.mirror_control(), 71, "data=2 走 MirrorCntrl 分支");
        assert_eq!(scroll.viewport.direction, ScrollDirection::Right);
    }

    #[test]
    fn pair_door_in_other_page_enters_let_samus_out() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 12, 7);
        system.load_other_page(
            1,
            &[RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::Blue,
            }],
            13,
            7,
        );
        system.update_all(&mut room, 100, 0, 0);
        assert_eq!(system.pages()[0][0].slot, 32);
        assert_eq!(system.pages()[1][0].slot, 48);
        system.entry_status = 5;
        system.pages[0][0].phase = 5;
        system.update_all(&mut room, 100, 0, 1);
        assert_eq!(system.pages()[0][0].phase, 2);
        assert_eq!(system.pages()[1][0].phase, 6);
        assert_eq!(system.take_pending_sfx(), vec![SfxId::Door], "配对门 phase5→6 播 Door");
        system.entry_status = 0;
        system.update_all(&mut room, 100, 0, 2);
        assert_eq!(system.pages()[1][0].phase, 2);
    }

    #[test]
    fn handler_rest_branch_returns_without_move_out_door() {
        let mut system = DoorSystem::new(&[], 0, 12, 7);
        let mut player = Player::new_ready();
        player.action = PlayerAction::EnteringDoor;
        let before_x = player.position.x;
        system.entry_status = 129;
        system.door_delay = 1;
        system.samus_door_handler(&mut player);
        assert_eq!(system.entry_status(), 1);
        assert_eq!(player.position.x, before_x, "rest!=0 分支不得 MoveOutDoor");
        assert_eq!(player.action, PlayerAction::EnteringDoor);
    }

    #[test]
    fn vertical_non_centered_entry_uses_display_page_xor_player_page() {
        for (display_page, player_x, expected) in [(0u8, 256i32, 3u8), (0u8, 100i32, 4u8)] {
            let mut system = DoorSystem::new(&[], 0, 12, 7);
            let mut runtime = ScrollRuntime::new(ScrollDirection::Down);
            runtime.display_page = display_page;
            let mut scroll = ScrollState::from_parts(
                Viewport {
                    scroll_x: 0,
                    scroll_y: 50,
                    map_x: 12,
                    map_y: 7,
                    direction: ScrollDirection::Down,
                },
                runtime,
            );
            let mut player = Player::new_ready();
            player.position.x = player_x;
            player.door_data = 1;
            assert!(system.samus_enter_door(&mut player, &mut scroll));
            assert_eq!(system.scroll_status(), expected, "display={display_page}, x={player_x}");
            assert_eq!(system.entry_status(), expected | 128);
        }
        // 覆盖全部 4 种 (display_page, player_page_bit) 组合。
        for (display_page, page_bit) in [(0u8, 0u8), (0, 1), (1, 0), (1, 1)] {
            let mut system = DoorSystem::new(&[], 0, 12, 7);
            let mut runtime = ScrollRuntime::new(ScrollDirection::Down);
            runtime.display_page = display_page;
            let mut scroll = ScrollState::from_parts(
                Viewport {
                    scroll_x: 0,
                    scroll_y: 50,
                    map_x: 12,
                    map_y: 7,
                    direction: ScrollDirection::Down,
                },
                runtime,
            );
            let mut player = Player::new_ready();
            player.position.x = i32::from(page_bit) * 256 + 100;
            player.door_data = 1;
            assert!(system.samus_enter_door(&mut player, &mut scroll));
            let expected = if display_page ^ page_bit == 1 { 3 } else { 4 };
            assert_eq!(system.scroll_status(), expected);
        }
    }

    #[test]
    fn completion_removes_other_page_doors_and_helper_clears_inactive_page() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 12, 7);
        system.load_other_page(
            1,
            &[RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::Blue,
            }],
            13,
            7,
        );
        system.update_all(&mut room, 100, 0, 0);
        let mut player = Player::new_ready();
        player.action = PlayerAction::EnteringDoor;
        system.entry_status = 128;
        system.door_delay = 0;
        system.samus_door_handler(&mut player);
        assert_eq!(system.pages()[1][0].phase, 0, "旧页门应被删除");
        assert_eq!(system.pages()[0][0].phase, 2, "活动页门保留");
        assert_eq!(player.action, PlayerAction::Standing);
        assert_eq!(system.entry_status(), 0);
        system.pages[1][0].phase = 2;
        system.doors_remove_if_offscreen();
        assert_eq!(system.pages()[1][0].phase, 0);
        assert_eq!(system.pages()[0][0].phase, 2);
    }

    #[test]
    fn task5_opening_and_let_samus_in_queue_door_sfx() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 0, 0);
        let mut door = system.pages[0][0].clone();
        door.phase = 2;
        door.hp = 1;
        door.hit = true;
        system.update_one(&mut door, &mut room, 0, 0, 0);
        assert_eq!(door.phase, 3);
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::Door]);

        let mut door = system.pages[0][0].clone();
        door.phase = 4;
        door.hit = false;
        system.entry_status = 0;
        system.update_one(&mut door, &mut room, 0, 0, 0);
        assert_eq!(door.phase, 5);
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::Door]);
    }

    #[test]
    fn task5_closing_pair_door_queues_door_sfx() {
        let mut room = empty_room();
        let mut system = DoorSystem::new(&[right_blue()], 0, 0, 0);
        let mut door = system.pages[0][0].clone();
        door.phase = 6;
        system.update_one(&mut door, &mut room, 0, 0, 0);
        assert_eq!(system.take_pending_sfx(), vec![crate::sound::SfxId::Door]);
    }
}

// ---- 自 game-domain::door 合并（D0.2 概念所有权重构） ----
// 门语义类型。
//
// 门的侧、锁型与开合状态属于领域语义；具体门对象装载与运行时状态机
// 由世界/门规则层维护。

/// 门在房间中的侧。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DoorSide {
    Left,
    Right,
}

/// 门的锁型（类型只作语义分类；解锁行为按切片范围处理）。
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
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
mod domain_tests {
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
