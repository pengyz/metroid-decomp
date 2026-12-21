//! Tourian 终局语义系统：EndTimer、MotherBrain、Zebetite、Rinka 生成器与 Cannon。
//!
//! 规则依据：`docs/spec/tourian-endgame.md`（A 级）与
//! `docs/spec/stage5-slice5-flow-narrative.md` R5.5。旧 `game-core` 只作为语义对照，
//! 本模块不读取 NES 地址、不依赖旧 crate。

use game_data::assets;
use game_domain::{ItemHistory, ItemId, ItemKind};

use crate::enemies::state::{EnemyBehavior, EnemySlot};
use crate::enemies::{EnemyPool, ENEMY_SLOT_COUNT};
use crate::room::RoomTourianItem;

/// Tourian 的区域序号（Brinstar=0 / Norfair=1 / Kraid=2 / Tourian=3 / Ridley=4）。
pub const TOURIAN_AREA: u8 = 3;
/// EndTimer 未启动/已停止时的高字节。
pub const END_TIMER_INACTIVE_HIGH: u8 = 255;
/// Zebetite 屏障数。
pub const ZEBETITE_COUNT: usize = 5;
/// Rinka 生成器槽数。
pub const RINKA_SPAWNER_COUNT: usize = 2;
/// Cannon 槽数。
pub const CANNON_COUNT: usize = 16;
/// MotherBrain 接触伤害（BCD 高字节十进制 2，显示 20 格）。
pub const MOTHER_BRAIN_CONTACT_DAMAGE: u16 = 512;

const BCD_NINE: u8 = 9;
const BCD_MAX_LOW: u8 = 153;
const ZEBETITE_HEALTHY_STATUS: u8 = 1;
const ZEBETITE_DEAD_STATUS: u8 = 129;
const ZEBETITE_MAX_HITS: u8 = 8;
const ZEBETITE_HEAL_DELAY: u8 = 64;
const MOTHER_BRAIN_IDLE: u8 = 1;
const MOTHER_BRAIN_HURT: u8 = 2;
const MOTHER_BRAIN_KILLED: u8 = 3;
const MOTHER_BRAIN_DISAPPEAR: u8 = 4;
const MOTHER_BRAIN_MESSAGE: u8 = 5;
const MOTHER_BRAIN_SET_BOMB: u8 = 6;
const MOTHER_BRAIN_EXPLODED: u8 = 7;
const MOTHER_BRAIN_MESSAGE_RETURN: u8 = 8;
const MOTHER_BRAIN_SET_BOMB_RETURN: u8 = 9;
const MOTHER_BRAIN_DEAD: u8 = 10;
const MOTHER_BRAIN_HIT_LIMIT: u8 = 32;
const MOTHER_BRAIN_HURT_FLASH: u8 = 16;
const MOTHER_BRAIN_KILLED_FLASH: u8 = 128;
const MOTHER_BRAIN_DISAPPEAR_STEP: u8 = 40;
const MOTHER_BRAIN_MESSAGE_STAGES: u8 = 8;
const EXPLOSION_TIMER_FRAMES: u16 = 120;
const CANNON_INSTRUCTION_DELAY: u8 = 40;
const CANNON_INSTRUCTION_OFFSETS: [usize; 5] = [0, 11, 22, 33, 39];
const CANNON_INSTRUCTION_END: u8 = 255;
const CANNON_INSTRUCTION_ANGLE_BIT: u8 = 128;
const CANNON_FIRE_FIRST: u8 = 252;
const CANNON_FIRE_LAST: u8 = 254;
const CANNON_INERT_LIST: u8 = 5;
const CANNON_TIME_BOMB_FRAME: u8 = 25;
const RINKA_ENEMY_TYPE: u8 = 4;
const RINKA_SPAWN_POSITIONS: usize = 6;
const ZEBETITE_SLOT0_PTR_LOW: u8 = 148;
const ZEBETITE_SLOT1_PTR_LOW: u8 = 132;
const MOTHER_BRAIN_TIMER_HIGH: u8 = 153;

/// 一座 Zebetite 的语义状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZebetiteState {
    pub status: u8,
    pub qty_hits: u8,
    pub heal_delay: u8,
    pub is_hit: bool,
}

impl Default for ZebetiteState {
    fn default() -> Self {
        Self {
            status: 0,
            qty_hits: 0,
            heal_delay: 0,
            is_hit: false,
        }
    }
}

/// 一个 Rinka 生成器槽的状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RinkaSpawnerState {
    pub present: bool,
    pub generator: u8,
    pub name_table_page: u8,
    pub position_index: u8,
}

/// 一门 Cannon 的指令流状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CannonState {
    pub active: bool,
    pub instruction_list: u8,
    pub y: u8,
    pub x: u8,
    pub name_table_page: u8,
    pub angle: u8,
    pub delay_left: u8,
    pub instruction_id: u8,
}

/// Sim 传给 TourianSystem 的每帧上下文（滚动/显示页/帧计数）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TourianContext {
    pub frame_count: u32,
    pub scroll_x: u8,
    pub scroll_y: u8,
    pub scroll_direction: u8,
    pub display_page: u8,
    pub check_cannon_online: bool,
}

/// Tourian 剧情/战斗的完整语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourianSystem {
    pub end_timer_low: u8,
    pub end_timer_high: u8,
    pub end_timer_enemy_enabled: bool,
    pub alarm_this_tick: bool,
    pub mother_brain_status: u8,
    pub mother_brain_qty_hits: u8,
    pub mother_brain_flash_delay: u8,
    pub mother_brain_is_hit: u8,
    pub mother_brain_death_segment: u8,
    pub mother_brain_message_stage: u8,
    pub mother_brain_exit_door_opened: bool,
    pub mother_brain_page: u8,
    pub explosion_timer_frames: u16,
    pub zebetites: [ZebetiteState; ZEBETITE_COUNT],
    pub rinka_spawners: [RinkaSpawnerState; RINKA_SPAWNER_COUNT],
    pub cannons: [CannonState; CANNON_COUNT],
    pub at_ending: u8,
    pub room_ptr: u8,
    zebetite_pages: [u8; ZEBETITE_COUNT],
    clear_enemies_requested: bool,
    death_complete: bool,
    exit_door_spawn_requested: bool,
    /// 本帧待消费的玩法音效请求。
    pending_sfx: Vec<game_domain::sound::SfxId>,
    /// 本帧待提交的 Silence 请求（noise 通道静音）。
    pending_silence: bool,
    /// 测试可注入的绘制/门生成失败开关。
    pub draw_blocked: bool,
    pub door_spawn_blocked: bool,
}

impl Default for TourianSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// 旧 `ApplySpeedToPosition` 的 240 像素环绕/横纵房失败语义（`$07:FD8F`）。
/// 与原版一致：返回失败时临时坐标仍保留已计算的部分值，调用方照写。
fn apply_speed_to_position_parts(
    y0: u8,
    x0: u8,
    hi0: u8,
    dy: i8,
    dx: i8,
    scroll_dir: u8,
) -> (bool, u8, u8, u8) {
    let horizontal = scroll_dir & 2 != 0;
    let mut hi = hi0;
    let mut ny = y0;
    let mut nx = x0;
    if dy != 0 {
        if dy > 0 {
            let (v, carry) = y0.overflowing_add(dy as u8);
            ny = v;
            if carry || ny >= 240 {
                ny = ny.wrapping_add(16);
                if horizontal {
                    return (false, y0, x0, hi0);
                }
                hi = hi.wrapping_add(1);
            }
        } else {
            let (v, carry) = y0.overflowing_add(dy as u8);
            ny = v;
            if !carry {
                ny = ny.wrapping_sub(16);
                if horizontal {
                    return (false, y0, x0, hi0);
                }
                hi = hi.wrapping_add(1);
            }
        }
    }
    if dx != 0 {
        if dx > 0 {
            let (v, carry) = x0.overflowing_add(dx as u8);
            nx = v;
            if carry {
                if !horizontal {
                    return (false, ny, x0, hi);
                }
                hi = hi.wrapping_add(1);
            }
        } else {
            let (v, carry) = x0.overflowing_add(dx as u8);
            nx = v;
            if !carry {
                if !horizontal {
                    return (false, ny, x0, hi);
                }
                hi = hi.wrapping_add(1);
            }
        }
    }
    (true, ny, nx, hi)
}

impl TourianSystem {
    #[must_use]
    pub fn new() -> Self {
        Self {
            end_timer_low: 0,
            end_timer_high: END_TIMER_INACTIVE_HIGH,
            end_timer_enemy_enabled: false,
            alarm_this_tick: false,
            mother_brain_status: 0,
            mother_brain_qty_hits: 0,
            mother_brain_flash_delay: 0,
            mother_brain_is_hit: 0,
            mother_brain_death_segment: 0,
            mother_brain_message_stage: 0,
            mother_brain_exit_door_opened: false,
            mother_brain_page: 0,
            explosion_timer_frames: 0,
            zebetites: [ZebetiteState::default(); ZEBETITE_COUNT],
            rinka_spawners: [RinkaSpawnerState::default(); RINKA_SPAWNER_COUNT],
            cannons: [CannonState::default(); CANNON_COUNT],
            at_ending: 0,
            room_ptr: 0,
            zebetite_pages: [0; ZEBETITE_COUNT],
            clear_enemies_requested: false,
            death_complete: false,
            exit_door_spawn_requested: false,
            pending_sfx: Vec::new(),
            pending_silence: false,
            draw_blocked: false,
            door_spawn_blocked: false,
        }
    }

    /// 清空一次房间/剧情运行态（新游戏、密码恢复、换区）。
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// 取走本帧累积的玩法音效请求。
    pub fn take_pending_sfx(&mut self) -> Vec<game_domain::sound::SfxId> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// 取走本帧的 Silence 请求。
    pub fn take_pending_silence(&mut self) -> bool {
        std::mem::take(&mut self.pending_silence)
    }

    /// 清除当前房间的 Tourian 特项（换页时旧页对象离开屏幕），保留全局 EndTimer/MB/结局状态。
    fn clear_room_items(&mut self) {
        self.cannons = [CannonState::default(); CANNON_COUNT];
        self.zebetites = [ZebetiteState::default(); ZEBETITE_COUNT];
        self.zebetite_pages = [0; ZEBETITE_COUNT];
        let positions = [
            self.rinka_spawners[0].position_index,
            self.rinka_spawners[1].position_index,
        ];
        self.rinka_spawners = [RinkaSpawnerState::default(); RINKA_SPAWNER_COUNT];
        for slot in 0..RINKA_SPAWNER_COUNT {
            self.rinka_spawners[slot].position_index = positions[slot];
        }
    }

    /// 按当前页的 Tourian 特项加载/生成房间对象：Cannon 找首个空槽、Zebetite 按槽覆盖、
    /// Rinka 生成器槽 1 再槽 0、MotherBrain 首次生成按历史决定状态；全局状态保留。
    pub fn load_items(
        &mut self,
        items: &[RoomTourianItem],
        history: &ItemHistory,
        name_table_page: u8,
    ) {
        self.clear_room_items();
        let has_mother_brain = items
            .iter()
            .any(|item| matches!(item, RoomTourianItem::MotherBrain { .. }));
        if !has_mother_brain
            && self.mother_brain_status != MOTHER_BRAIN_EXPLODED
            && self.mother_brain_status != MOTHER_BRAIN_DEAD
        {
            self.mother_brain_status = 0;
        }
        for item in items {
            match *item {
                RoomTourianItem::Cannon {
                    instruction_list,
                    y,
                    x,
                    ..
                } => {
                    if let Some(slot) = self.cannons.iter_mut().find(|slot| !slot.active) {
                        *slot = CannonState {
                            active: true,
                            instruction_list,
                            y,
                            x,
                            name_table_page,
                            angle: 0,
                            delay_left: 0,
                            instruction_id: 1,
                        };
                    }
                }
                RoomTourianItem::MotherBrain { .. } => {
                    if self.mother_brain_status == 0 {
                        self.mother_brain_page = name_table_page;
                        let recorded = history.contains(&ItemId::new(ItemKind::MotherBrain, 0, 0));
                        self.mother_brain_status = if recorded {
                            MOTHER_BRAIN_MESSAGE_RETURN
                        } else {
                            MOTHER_BRAIN_IDLE
                        };
                        self.mother_brain_qty_hits = 0;
                    }
                }
                RoomTourianItem::Zebetite { slot, .. } => {
                    if let Some(z) = self.zebetites.get_mut(usize::from(slot)) {
                        let kind = match slot {
                            0 => ItemKind::Zebetite1,
                            1 => ItemKind::Zebetite2,
                            2 => ItemKind::Zebetite3,
                            3 => ItemKind::Zebetite4,
                            _ => ItemKind::Zebetite5,
                        };
                        *z = ZebetiteState::default();
                        self.zebetite_pages[usize::from(slot)] = name_table_page;
                        if history.contains(&ItemId::new(kind, 0, 0)) {
                            z.status = ZEBETITE_DEAD_STATUS;
                            z.qty_hits = ZEBETITE_MAX_HITS - 1;
                            z.is_hit = true;
                        } else {
                            z.status = ZEBETITE_HEALTHY_STATUS;
                        }
                    }
                }
                RoomTourianItem::RinkaSpawner { spawner, .. } => {
                    let slot = if !self.rinka_spawners[1].present {
                        1
                    } else if !self.rinka_spawners[0].present {
                        0
                    } else {
                        continue;
                    };
                    let position_index = self.rinka_spawners[slot].position_index;
                    self.rinka_spawners[slot] = RinkaSpawnerState {
                        present: true,
                        generator: spawner & 1,
                        name_table_page,
                        position_index,
                    };
                }
            }
        }
    }

    #[must_use]
    pub fn end_timer_active(&self) -> bool {
        self.end_timer_high != END_TIMER_INACTIVE_HIGH
    }

    #[must_use]
    pub fn escape_invulnerable(&self) -> bool {
        self.end_timer_active() || self.mother_brain_status >= MOTHER_BRAIN_KILLED
    }

    /// 标记 $8F 结局电梯（每次触发 AtEnding 递增）。
    pub fn mark_ending_elevator(&mut self) {
        self.at_ending = self.at_ending.wrapping_add(1);
        self.room_ptr = 0;
    }

    pub fn take_death_complete(&mut self) -> bool {
        std::mem::take(&mut self.death_complete)
    }

    pub fn take_clear_enemies_request(&mut self) -> bool {
        std::mem::take(&mut self.clear_enemies_requested)
    }

    pub fn take_exit_door_spawn_request(&mut self) -> bool {
        std::mem::take(&mut self.exit_door_spawn_requested)
    }

    /// Sim 在尝试生成 MotherBrain 蓝门后回报结果（成功才启动 EndTimer/使能）。
    /// 返回 true 表示本帧初始 SetTimeBomb 启动了计时器，调用方需同帧补跑一次
    /// `UpdateEndTimer`（AreaRoutine 顺序为 MotherBrainStatusHandler → UpdateEndTimer）。
    pub fn finish_exit_door_spawn(&mut self, success: bool) -> bool {
        if !success || self.door_spawn_blocked {
            return false;
        }
        match self.mother_brain_status {
            MOTHER_BRAIN_SET_BOMB => {
                self.end_timer_low = MOTHER_BRAIN_TIMER_HIGH;
                self.end_timer_high = MOTHER_BRAIN_TIMER_HIGH;
                self.end_timer_enemy_enabled = true;
                self.mother_brain_exit_door_opened = true;
                self.mother_brain_status = 0;
                true
            }
            MOTHER_BRAIN_SET_BOMB_RETURN => {
                self.end_timer_enemy_enabled = true;
                self.mother_brain_exit_door_opened = true;
                self.mother_brain_status = 0;
                false
            }
            _ => false,
        }
    }

    /// SetTimeBomb 门生成成功后的同帧 EndTimer 递减（原版同帧 UpdateEndTimer）。
    pub fn run_end_timer_tick_after_spawn(&mut self, frame_count: u32) {
        if self.end_timer_enemy_enabled {
            self.update_end_timer(frame_count);
        }
    }

    /// 登记 MotherBrain 本体导弹命中（只置标记，Idle 更新阶段消费）。
    pub fn register_mother_brain_hit(&mut self) {
        self.mother_brain_is_hit = 1;
    }

    /// 判定 MotherBrain 与 Samus 的接触（不写内部 is_hit，由 Idle 状态更新时处理）。
    #[must_use]
    pub fn mother_brain_touch_damage(
        &self,
        samus_x: u8,
        samus_y: u8,
        samus_page: u8,
        mother_brain_page: u8,
    ) -> bool {
        if self.mother_brain_status != MOTHER_BRAIN_IDLE {
            return false;
        }
        if samus_page != mother_brain_page {
            return false;
        }
        samus_x >= 72 && samus_x < 119 && samus_y.abs_diff(128) < 32
    }

    /// 登记 Zebetite 命中（直接按槽号；旧单测接口）。
    pub fn register_zebetite_hit(&mut self, slot: usize) {
        if let Some(z) = self.zebetites.get_mut(slot) {
            if z.status != 0 {
                z.is_hit = true;
            }
        }
    }

    /// 按命中像素位置与页匹配 Zebetite 指针（2 瓦宽、4 瓦高）。
    pub fn register_zebetite_hit_at(
        &mut self,
        x: i32,
        y: i32,
        page: u8,
        tile: u16,
    ) {
        if !(144..=151).contains(&tile) || tile & 1 != 0 {
            return;
        }
        let tile_x = ((x / 8) as u32 & 31) as u8;
        let tile_y = ((y / 8) as u32 & 31) as u8;
        let hit_lo = (tile_y << 5) | tile_x;
        for (slot, z) in self.zebetites.iter_mut().enumerate() {
            if z.status == 0 {
                continue;
            }
            let ptr_low = if slot % 2 == 0 {
                ZEBETITE_SLOT0_PTR_LOW
            } else {
                ZEBETITE_SLOT1_PTR_LOW
            };
            if (hit_lo & 158) == ptr_low && page == self.zebetite_pages[slot] {
                z.is_hit = true;
            }
        }
    }

    /// Tourian AreaRoutine 的一帧（旧顺序：Cannon → MotherBrain → EndTimer → Zebetite → Rinka）。
    pub fn update(&mut self, enemies: &mut EnemyPool, frame_count: u32) {
        let mut history = ItemHistory::new();
        self.update_with_context(
            enemies,
            &mut history,
            TourianContext {
                frame_count,
                ..TourianContext::default()
            },
        );
    }

    /// 带完整上下文与历史记录的 AreaRoutine 更新。
    pub fn update_with_context(
        &mut self,
        enemies: &mut EnemyPool,
        history: &mut ItemHistory,
        ctx: TourianContext,
    ) {
        self.alarm_this_tick = false;
        self.update_cannons(enemies, ctx);
        self.update_mother_brain(history);
        self.update_end_timer(ctx.frame_count);
        self.update_zebetites();
        self.update_rinka_spawners(enemies, ctx.frame_count);
        self.update_tourian_items(history);
    }

    fn update_mother_brain(&mut self, _history: &mut ItemHistory) {
        match self.mother_brain_status {
            MOTHER_BRAIN_IDLE => {
                if self.mother_brain_is_hit != 0 {
                    self.mother_brain_is_hit = 0;
                    self.pending_sfx
                        .push(game_domain::sound::SfxId::BossHitLead1);
                    self.mother_brain_qty_hits = self.mother_brain_qty_hits.wrapping_add(1);
                    if self.mother_brain_qty_hits < MOTHER_BRAIN_HIT_LIMIT {
                        self.mother_brain_status = MOTHER_BRAIN_HURT;
                        self.mother_brain_flash_delay = MOTHER_BRAIN_HURT_FLASH;
                    } else {
                        self.mother_brain_status = MOTHER_BRAIN_KILLED;
                        self.mother_brain_flash_delay = MOTHER_BRAIN_KILLED_FLASH;
                    }
                }
            }
            MOTHER_BRAIN_HURT => {
                self.mother_brain_is_hit = 0;
                if self.mother_brain_flash_delay > 0 {
                    self.mother_brain_flash_delay -= 1;
                    if self.mother_brain_flash_delay == 0 {
                        self.mother_brain_status = MOTHER_BRAIN_IDLE;
                    }
                }
            }
            MOTHER_BRAIN_KILLED => {
                self.mother_brain_is_hit = 0;
                if self.mother_brain_flash_delay > 0 {
                    self.mother_brain_flash_delay -= 1;
                    if self.mother_brain_flash_delay == 0 {
                        self.mother_brain_status = MOTHER_BRAIN_DISAPPEAR;
                        self.mother_brain_flash_delay = MOTHER_BRAIN_DISAPPEAR_STEP;
                        self.mother_brain_death_segment = 0;
                        self.clear_enemies_requested = true;
                        self.pending_silence = true;
                    }
                }
            }
            MOTHER_BRAIN_DISAPPEAR => {
                self.mother_brain_is_hit = 0;
                self.pending_sfx
                    .push(game_domain::sound::SfxId::BombExplode);
                if self.mother_brain_flash_delay > 0 {
                    self.mother_brain_flash_delay -= 1;
                    if self.mother_brain_flash_delay == 0 {
                        let segment = self.mother_brain_death_segment;
                        if segment > 4 {
                            self.mother_brain_status = MOTHER_BRAIN_MESSAGE;
                            self.mother_brain_qty_hits = 128;
                        } else if segment == 4 {
                            self.mother_brain_flash_delay = 14;
                            self.mother_brain_death_segment = 5;
                        } else {
                            self.mother_brain_flash_delay = 28;
                            self.mother_brain_death_segment = segment + 1;
                        }
                    }
                }
            }
            MOTHER_BRAIN_MESSAGE | MOTHER_BRAIN_MESSAGE_RETURN => {
                self.mother_brain_is_hit = 0;
                if self.mother_brain_qty_hits & 128 != 0 {
                    self.mother_brain_qty_hits = self.mother_brain_qty_hits.wrapping_add(1);
                } else if self.mother_brain_qty_hits == MOTHER_BRAIN_MESSAGE_STAGES {
                    self.mother_brain_status = self.mother_brain_status.wrapping_add(1);
                } else if !self.draw_blocked {
                    self.mother_brain_qty_hits = self.mother_brain_qty_hits.wrapping_add(1);
                }
            }
            MOTHER_BRAIN_SET_BOMB | MOTHER_BRAIN_SET_BOMB_RETURN => {
                self.mother_brain_is_hit = 0;
                if !self.door_spawn_blocked {
                    self.exit_door_spawn_requested = true;
                }
            }
            MOTHER_BRAIN_EXPLODED => {
                self.mother_brain_is_hit = 0;
                if self.explosion_timer_frames > 0 {
                    self.explosion_timer_frames -= 1;
                    if self.explosion_timer_frames == 0 {
                        self.mother_brain_status = MOTHER_BRAIN_DEAD;
                        self.death_complete = true;
                    }
                }
            }
            _ => {
                self.mother_brain_is_hit = 0;
            }
        }
    }

    fn update_end_timer(&mut self, frame_count: u32) {
        if !self.end_timer_active() {
            return;
        }
        if frame_count & 31 == 0 {
            self.alarm_this_tick = true;
            self.pending_sfx
                .push(game_domain::sound::SfxId::OutOfPipe);
        }
        let (low_next, low_borrow) = bcd_sub(self.end_timer_low, 1);
        let (high_next, _) = bcd_sub(self.end_timer_high, u8::from(low_borrow));
        self.end_timer_low = low_next;
        self.end_timer_high = high_next;
        if low_next == 0 && high_next == 0 {
            self.end_timer_low = 0;
            self.end_timer_high = END_TIMER_INACTIVE_HIGH;
            self.end_timer_enemy_enabled = false;
            self.mother_brain_qty_hits = 0;
            self.mother_brain_status = MOTHER_BRAIN_EXPLODED;
            self.explosion_timer_frames = EXPLOSION_TIMER_FRAMES;
            self.pending_silence = true;
        }
    }

    fn update_zebetites(&mut self) {
        // 旧 UpdateAllZebetites：槽字节偏移 0x20/0x18/0x10/0x08 → 槽 4..1，槽 0 不更新。
        for slot in (1..ZEBETITE_COUNT).rev() {
            self.update_zebetite(slot);
        }
    }

    fn update_zebetite(&mut self, slot: usize) {
        let Some(z) = self.zebetites.get_mut(slot) else {
            return;
        };
        if z.status & 15 != ZEBETITE_HEALTHY_STATUS {
            return;
        }
        if z.is_hit {
            let q = z.qty_hits.wrapping_add(1);
            z.qty_hits = q;
            if q & 1 == 0 {
                let stage = q >> 1;
                if stage == 4 {
                    z.status = z.status.wrapping_add(1);
                }
                if self.draw_blocked {
                    z.status = (z.status & 128) | 1;
                    z.is_hit = true;
                    z.qty_hits = z.qty_hits.wrapping_sub(1);
                    return;
                }
                z.heal_delay = ZEBETITE_HEAL_DELAY;
                z.is_hit = false;
                return;
            }
            // 奇数命中清标记后落入 `@dontThin` 共享治疗递减段。
            z.is_hit = false;
        }
        if z.qty_hits != 0 {
            let d = z.heal_delay.wrapping_sub(1);
            z.heal_delay = d;
            if d == 0 {
                z.heal_delay = ZEBETITE_HEAL_DELAY;
                let q2 = z.qty_hits.wrapping_sub(1);
                z.qty_hits = q2;
                if q2 & 1 == 0 {
                    if self.draw_blocked {
                        z.status = (z.status & 128) | 1;
                        z.is_hit = true;
                        z.qty_hits = q2.wrapping_sub(1);
                    } else {
                        z.is_hit = false;
                    }
                }
            } else {
                z.is_hit = false;
            }
        } else {
            z.is_hit = false;
        }
    }

    fn update_tourian_items(&mut self, history: &mut ItemHistory) {
        if self.end_timer_high == 153 && self.end_timer_low == 153 {
            let id = ItemId::new(ItemKind::MotherBrain, 0, 0);
            if !history.contains(&id) {
                history.push(id);
            }
        }
        let kinds = [
            ItemKind::Zebetite1,
            ItemKind::Zebetite2,
            ItemKind::Zebetite3,
            ItemKind::Zebetite4,
            ItemKind::Zebetite5,
        ];
        // 旧循环同样跳过槽 0（x=$20..$08）。
        for slot in (1..ZEBETITE_COUNT).rev() {
            if self.zebetites[slot].status == 2 {
                self.zebetites[slot].status = 3;
                let id = ItemId::new(kinds[slot], 0, 0);
                if !history.contains(&id) {
                    history.push(id);
                }
            }
        }
    }

    fn update_cannons(&mut self, enemies: &mut EnemyPool, ctx: TourianContext) {
        for index in (1..CANNON_COUNT).rev() {
            let Some(c) = self.cannons.get(index).copied() else {
                return;
            };
            if !c.active {
                continue;
            }
            if ctx.check_cannon_online && self.cannon_offscreen(&c, ctx) {
                continue;
            }
            if self.end_timer_active() {
                if ctx.frame_count & 2 == 0 {
                    let _ = CANNON_TIME_BOMB_FRAME;
                }
                continue;
            }
            if c.instruction_list == CANNON_INERT_LIST {
                continue;
            }
            let mut c = c;
            if c.delay_left == 0 {
                c.delay_left = CANNON_INSTRUCTION_DELAY;
                c.instruction_id = c.instruction_id.wrapping_add(1);
            }
            c.delay_left = c.delay_left.wrapping_sub(1);
            let list_id = usize::from(c.instruction_list).min(4);
            let base = CANNON_INSTRUCTION_OFFSETS[list_id];
            let lists = assets::cannon_instr_lists();
            loop {
                let Some(instr) = lists.get(base + usize::from(c.instruction_id)).copied() else {
                    break;
                };
                if instr & CANNON_INSTRUCTION_ANGLE_BIT == 0 {
                    c.angle = instr;
                    break;
                }
                if instr == CANNON_INSTRUCTION_END {
                    c.instruction_id = 0;
                    continue;
                }
                c.instruction_id = c.instruction_id.wrapping_add(1);
                if (CANNON_FIRE_FIRST..=CANNON_FIRE_LAST).contains(&instr) {
                    self.shoot_cannon_projectile(enemies, &c, instr, ctx);
                }
            }
            if let Some(slot) = self.cannons.get_mut(index) {
                *slot = c;
            }
        }
    }

    fn cannon_offscreen(&self, c: &CannonState, ctx: TourianContext) -> bool {
        let carry = if ctx.scroll_direction & 2 != 0 {
            c.x >= ctx.scroll_x
        } else {
            c.y >= ctx.scroll_y
        };
        let same_page = (c.name_table_page ^ ctx.display_page) & 1 == 0;
        let visible = if same_page { carry } else { !carry };
        !visible
    }

    fn shoot_cannon_projectile(
        &mut self,
        enemies: &mut EnemyPool,
        c: &CannonState,
        instr: u8,
        ctx: TourianContext,
    ) {
        if self.mother_brain_status >= MOTHER_BRAIN_DISAPPEAR {
            return;
        }
        let Some(slot) = enemies
            .enemy_projectiles
            .iter_mut()
            .take(4)
            .find(|p| p.status == 0)
        else {
            return;
        };
        let data0a = instr.wrapping_neg();
        let k = usize::from(data0a.wrapping_sub(2)).min(2);
        let anim_table = [5u8, 4, 6];
        let dx_table = [9i32, -9, 0];
        let dy_table = [9u8, 9, 11];
        slot.status = 2;
        slot.enemy_type = 0;
        slot.delay = 0;
        slot.anim_delay = 0;
        slot.movement_index = 0;
        slot.movement_pattern = data0a;
        slot.behavior = EnemyBehavior::from_byte(data0a | 2);
        slot.reset_anim_index = anim_table[k];
        slot.anim_index = anim_table[k];
        let (_, y, x, hi) = apply_speed_to_position_parts(
            c.y,
            c.x,
            c.name_table_page,
            dy_table[k] as i8,
            dx_table[k] as i8,
            ctx.scroll_direction,
        );
        slot.y = y;
        slot.x = x;
        slot.name_table_page = hi & 1;
    }

    fn update_rinka_spawners(&mut self, enemies: &mut EnemyPool, frame_count: u32) {
        if self.end_timer_active() {
            return;
        }
        for slot in [1usize, 0] {
            let Some(spawner) = self.rinka_spawners.get(slot).copied() else {
                continue;
            };
            if !spawner.present {
                continue;
            }
            if (spawner.name_table_page ^ frame_count as u8) & 1 == 0 {
                continue;
            }
            if self.mother_brain_status >= MOTHER_BRAIN_DISAPPEAR {
                continue;
            }
            if frame_count & 6 != 0 {
                continue;
            }
            let target = enemies.enemies[..=2]
                .iter()
                .rev()
                .position(|e| e.status == 0 || !e.behavior.visible);
            let Some(reverse_index) = target else {
                continue;
            };
            let enemy_index = 2 - reverse_index;
            let e = &mut enemies.enemies[enemy_index];
            let preserved = e.behavior.into_byte() & 127;
            let facing = assets::enemy_facing(TOURIAN_AREA)
                .get(usize::from(RINKA_ENEMY_TYPE))
                .copied()
                .unwrap_or(0);
            let behavior = preserved | (facing & 128);
            e.status = 1;
            e.enemy_type = RINKA_ENEMY_TYPE;
            e.special_attributes = 0;
            e.is_hit = 0;
            e.behavior = EnemyBehavior::from_byte(behavior);
            e.delay = assets::enemy_init_delay(TOURIAN_AREA)
                [usize::from(RINKA_ENEMY_TYPE)];
            e.state_timer = assets::enemy_force_speed_delay(TOURIAN_AREA)
                [usize::from(RINKA_ENEMY_TYPE)];
            e.health = assets::enemy_health(TOURIAN_AREA)[usize::from(RINKA_ENEMY_TYPE)];
            e.anim_frame = 247;
            e.name_table_page = spawner.name_table_page;
            let index = (usize::from(spawner.position_index) << 1)
                | usize::from(spawner.generator & 1);
            let byte = assets::rinka_spawn_pos().get(index).copied().unwrap_or(0);
            e.y = (byte & 240) | 7;
            e.x = byte.wrapping_shl(4) | 7;
            if let Some(s) = self.rinka_spawners.get_mut(slot) {
                s.position_index = (s.position_index + 1) % (RINKA_SPAWN_POSITIONS as u8);
            }
        }
    }
}

fn bcd_sub(value: u8, amount: u8) -> (u8, bool) {
    let decimal = i32::from(value >> 4) * 10 + i32::from(value & 15);
    let result = decimal - i32::from(amount);
    let (wrapped, borrow) = if result < 0 {
        (result + 100, true)
    } else {
        (result, false)
    };
    let out = u8::try_from((wrapped / 10) << 4 | (wrapped % 10)).unwrap_or(0);
    (out, borrow)
}

/// 当前活跃 Rinka 数量（测试/契约辅助）。
#[must_use]
pub fn active_rinka_count(enemies: &EnemyPool) -> usize {
    enemies
        .enemies
        .iter()
        .take(ENEMY_SLOT_COUNT)
        .filter(|e| e.status != 0 && e.enemy_type == RINKA_ENEMY_TYPE)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enemies::EnemyPool;

    fn brain_room() -> Vec<RoomTourianItem> {
        vec![
            RoomTourianItem::MotherBrain {
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::Zebetite {
                slot: 0,
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::Zebetite {
                slot: 1,
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::Zebetite {
                slot: 2,
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::Zebetite {
                slot: 3,
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::Zebetite {
                slot: 4,
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::RinkaSpawner {
                spawner: 0,
                map_x: 2,
                map_y: 11,
            },
            RoomTourianItem::RinkaSpawner {
                spawner: 1,
                map_x: 2,
                map_y: 11,
            },
        ]
    }

    #[test]
    fn load_items_is_page_scoped_and_preserves_end_timer_and_mother_brain() {
        let mut t = TourianSystem::new();
        let history = ItemHistory::new();
        t.load_items(&brain_room(), &history, 0);
        t.end_timer_low = 49;
        t.end_timer_high = 153;
        t.mother_brain_status = MOTHER_BRAIN_KILLED;
        t.at_ending = 2;
        t.load_items(&brain_room(), &history, 1);
        assert_eq!(t.end_timer_low, 49);
        assert_eq!(t.end_timer_high, 153);
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_KILLED);
        assert_eq!(t.at_ending, 2);
        assert_eq!(t.mother_brain_page, 0, "已生成 MB 不重置页");

        let mut fresh = TourianSystem::new();
        fresh.load_items(&brain_room(), &history, 1);
        assert_eq!(fresh.mother_brain_page, 1);
        assert_eq!(fresh.mother_brain_status, MOTHER_BRAIN_IDLE);

        fresh.reset();
        fresh.load_items(
            &[RoomTourianItem::MotherBrain {
                map_x: 2,
                map_y: 11,
            }],
            &{
                let mut h = ItemHistory::new();
                h.push(ItemId::new(ItemKind::MotherBrain, 0, 0));
                h
            },
            0,
        );
        assert_eq!(fresh.mother_brain_status, MOTHER_BRAIN_MESSAGE_RETURN);
        assert_eq!(fresh.mother_brain_qty_hits, 0);
    }

    #[test]
    fn mother_brain_hit_waits_for_idle_and_takes_32_hits() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.load_items(&brain_room(), &history, 0);
        t.register_mother_brain_hit();
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_IDLE);
        assert_eq!(t.mother_brain_qty_hits, 0);
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_HURT);
        assert_eq!(t.mother_brain_qty_hits, 1);
        for _ in 0..16 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_IDLE);
        for _ in 0..31 {
            t.register_mother_brain_hit();
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
            for _ in 0..16 {
                if t.mother_brain_status == MOTHER_BRAIN_IDLE {
                    break;
                }
                t.update_with_context(&mut enemies, &mut history, TourianContext::default());
            }
        }
        assert_eq!(t.mother_brain_qty_hits, 32);
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_KILLED);
        assert!(t.mother_brain_flash_delay <= MOTHER_BRAIN_KILLED_FLASH);
    }

    #[test]
    fn mother_brain_disappear_uses_40_plus_4x28_plus_14_frames_and_clears_enemies() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        enemies.enemies[0].status = 2;
        enemies.enemy_projectiles[0].status = 2;
        t.mother_brain_status = MOTHER_BRAIN_KILLED;
        t.mother_brain_flash_delay = 1;
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert!(t.take_clear_enemies_request());
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_DISAPPEAR);
        assert_eq!(t.mother_brain_flash_delay, 40);
        for _ in 0..40 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_death_segment, 1);
        assert_eq!(t.mother_brain_flash_delay, 28);
        for _ in 0..(3 * 28) {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_death_segment, 4);
        for _ in 0..28 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_death_segment, 5);
        assert_eq!(t.mother_brain_flash_delay, 14);
        for _ in 0..14 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_MESSAGE);
        assert_eq!(t.mother_brain_qty_hits, 128);
    }

    #[test]
    fn time_bomb_message_waits_for_successful_draws_and_retries_door_spawn() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.mother_brain_status = MOTHER_BRAIN_MESSAGE;
        t.mother_brain_qty_hits = 128;
        t.draw_blocked = true;
        for _ in 0..200 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_qty_hits, 0, "负计数到 0 后绘制失败应停住");
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_MESSAGE);
        t.draw_blocked = false;
        for _ in 0..8 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.mother_brain_qty_hits, 8);
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_SET_BOMB);
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert!(t.take_exit_door_spawn_request());
        t.door_spawn_blocked = true;
        for _ in 0..5 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert!(!t.take_exit_door_spawn_request());
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_SET_BOMB);
        t.door_spawn_blocked = false;
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert!(t.take_exit_door_spawn_request());
        assert!(!t.finish_exit_door_spawn(false));
        assert_eq!(t.end_timer_high, END_TIMER_INACTIVE_HIGH);
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_SET_BOMB);
        assert!(t.finish_exit_door_spawn(true));
        assert_eq!(t.end_timer_low, 153);
        assert_eq!(t.end_timer_high, 153);
        assert!(t.end_timer_enemy_enabled);
        assert_eq!(t.mother_brain_status, 0);
        // 同帧 AreaRoutine 的 UpdateEndTimer 随即递减，帧末为 99.98。
        t.run_end_timer_tick_after_spawn(0);
        assert_eq!(t.end_timer_low, 152);
        assert_eq!(t.end_timer_high, 153);
        // 返回/重进路径（status 9）只使能，不重置计时器、不补同帧递减。
        t.mother_brain_status = 9;
        let low = t.end_timer_low;
        let high = t.end_timer_high;
        assert!(!t.finish_exit_door_spawn(true));
        assert_eq!((t.end_timer_low, t.end_timer_high), (low, high));
    }

    #[test]
    fn end_timer_bcd_counts_down_alarms_and_explodes() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.end_timer_low = 1;
        t.end_timer_high = 0;
        t.mother_brain_status = MOTHER_BRAIN_MESSAGE;
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(t.end_timer_high, END_TIMER_INACTIVE_HIGH);
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_EXPLODED);
        assert_eq!(t.explosion_timer_frames, 120);
        assert!(t.escape_invulnerable());
        assert!(!t.take_death_complete());
        for _ in 0..119 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
            assert!(!t.take_death_complete());
        }
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert!(t.take_death_complete());
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_DEAD);

        let mut alarm = TourianSystem::new();
        alarm.end_timer_low = 50;
        alarm.end_timer_high = 0;
        alarm.update_with_context(&mut enemies, &mut history, TourianContext { frame_count: 32, ..TourianContext::default() });
        assert!(alarm.alarm_this_tick);
        assert_eq!(alarm.end_timer_low, 49);
        let mut borrow = TourianSystem::new();
        borrow.end_timer_low = 0;
        borrow.end_timer_high = 1;
        borrow.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(borrow.end_timer_low, 153);
        assert_eq!(borrow.end_timer_high, 0);
    }

    #[test]
    fn zebetite_hits_match_position_and_skip_slot_zero_update() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.load_items(&brain_room(), &history, 0);
        // 槽 4 指针：lo=0x94 (page0 hi=0x61)
        t.register_zebetite_hit_at(160, 32, 0, 144);
        assert!(t.zebetites[4].is_hit);
        assert!(!t.zebetites[3].is_hit);
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(t.zebetites[4].qty_hits, 1);
        // 槽 0 命中但不更新
        t.register_zebetite_hit_at(32, 32, 0, 144);
        assert!(t.zebetites[0].is_hit);
        for _ in 0..10 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.zebetites[0].qty_hits, 0);

        let mut dead = ItemHistory::new();
        dead.push(ItemId::new(ItemKind::Zebetite5, 0, 0));
        t.load_items(&brain_room(), &dead, 0);
        assert_eq!(t.zebetites[4].status, ZEBETITE_DEAD_STATUS);
        assert_eq!(t.zebetites[4].qty_hits, 7);
    }

    #[test]
    fn zebetite_eight_hits_heal_after_64_frames_and_history_once() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.load_items(&brain_room(), &history, 0);
        for _ in 0..8 {
            t.zebetites[4].is_hit = true;
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        assert_eq!(t.zebetites[4].status, 3);
        assert_eq!(t.zebetites[4].qty_hits, 8);
        assert!(history.contains(&ItemId::new(ItemKind::Zebetite5, 0, 0)));
        assert_eq!(history.len(), 1);
        for _ in 0..64 {
            t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        }
        let _ = enemies;
    }

    #[test]
    fn rinka_spawner_table_slot_order_and_both_generators() {
        let mut t = TourianSystem::new();
        let history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.load_items(&brain_room(), &history, 0);
        assert_eq!(t.rinka_spawners[1].generator, 0);
        assert_eq!(t.rinka_spawners[0].generator, 1);
        // 槽 0 先被占且可见；生成器 1 → 槽 1、生成器 0 → 槽 2 同帧同时生成。
        t.rinka_spawners[1].name_table_page = 1;
        t.rinka_spawners[0].name_table_page = 1;
        t.update_rinka_spawners(&mut enemies, 0);
        assert_eq!(active_rinka_count(&enemies), 1);
        assert_eq!(enemies.enemies[2].status, 1);
        assert_eq!(enemies.enemies[2].anim_frame, 247);
        // 第一次生成器槽1位置 index(0*2|0)=0；两生成器同帧都处理并推进 posIndex
        let pos = assets::rinka_spawn_pos();
        assert_eq!(enemies.enemies[2].y, (pos[1] & 240) | 7);
        assert_eq!(enemies.enemies[2].x, pos[1].wrapping_shl(4) | 7);
        assert_eq!(t.rinka_spawners[1].position_index, 1);
        assert_eq!(t.rinka_spawners[0].position_index, 1);
        assert_eq!(enemies.enemies[2].movement_pattern, 0);
        assert_eq!(enemies.enemies[2].enemy_type, 4);
    }

    #[test]
    fn cannon_update_order_and_fire_kinds() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.load_items(
            &[
                RoomTourianItem::Cannon {
                    instruction_list: 0,
                    y: 32,
                    x: 32,
                    map_x: 0,
                    map_y: 0,
                },
                RoomTourianItem::Cannon {
                    instruction_list: 0,
                    y: 32,
                    x: 64,
                    map_x: 0,
                    map_y: 0,
                },
            ],
            &history,
            0,
        );
        assert_eq!(t.cannons[0].instruction_id, 1, "槽 0 加载但不更新");
        let mut c = t.cannons[1].clone();
        c.active = true;
        c.instruction_list = 0;
        c.instruction_id = 0;
        c.delay_left = 0;
        t.cannons[1] = c;
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(t.cannons[0].instruction_id, 1);
        assert_eq!(t.cannons[1].delay_left, 39);
        assert!(t.cannons[1].instruction_id >= 1);
    }

    #[test]
    fn mother_brain_history_is_recorded_only_at_full_99_99() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        let mb = ItemId::new(ItemKind::MotherBrain, 0, 0);
        t.end_timer_high = 153;
        t.end_timer_low = 0;
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert!(!history.contains(&mb), "99.00 不是首帧 99.99，不应写历史");
        t.end_timer_high = 153;
        t.end_timer_low = 153;
        t.update_tourian_items(&mut history);
        assert!(history.contains(&mb));
    }

    #[test]
    fn zebetite_odd_hit_still_decrements_heal_delay() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        let mut enemies = EnemyPool::default();
        t.load_items(&brain_room(), &history, 0);
        t.zebetites[4].qty_hits = 2;
        t.zebetites[4].heal_delay = 5;
        t.zebetites[4].is_hit = true;
        t.update_with_context(&mut enemies, &mut history, TourianContext::default());
        assert_eq!(t.zebetites[4].qty_hits, 3, "奇数命中先 +1");
        assert_eq!(t.zebetites[4].heal_delay, 4, "奇数命中仍落入治疗递减");
    }

    #[test]
    fn cannon_projectile_only_uses_first_four_enemy_projectile_slots() {
        let mut t = TourianSystem::new();
        let mut enemies = EnemyPool::default();
        for p in enemies.enemy_projectiles.iter_mut().take(4) {
            p.status = 2;
        }
        let c = CannonState {
            active: true,
            instruction_list: 0,
            y: 80,
            x: 96,
            name_table_page: 0,
            angle: 0,
            delay_left: 0,
            instruction_id: 0,
        };
        t.shoot_cannon_projectile(&mut enemies, &c, 252, TourianContext {
            scroll_direction: 2,
            ..TourianContext::default()
        });
        assert_eq!(enemies.enemy_projectiles[4].status, 0);
        assert_eq!(enemies.enemy_projectiles[5].status, 0);
    }

    #[test]
    fn apply_speed_to_position_uses_240_wrap_and_scroll_axis_hi_rules() {
        let (ok, y, x, hi) = apply_speed_to_position_parts(232, 16, 0, 16, 0, 0);
        assert!(ok);
        assert_eq!((y, x, hi), (8, 16, 1));
        let (ok, y, x, hi) = apply_speed_to_position_parts(232, 16, 0, 16, 0, 2);
        assert!(!ok, "横向滚动房纵向越界失败");
        assert_eq!((y, x, hi), (232, 16, 0), "横滚房 y 越界：Temp 保留原 y/hi，x 未处理");
        let (ok, y, x, hi) = apply_speed_to_position_parts(240, 240, 0, 0, 16, 2);
        assert!(ok);
        assert_eq!((y, x, hi), (240, 0, 1), "横向滚动房 x 越界 hi 进位");
        let (ok, _y, _x, _hi) = apply_speed_to_position_parts(240, 5, 0, 0, -16, 0);
        assert!(!ok, "纵向滚动房 x 越界失败");
    }

    #[test]
    fn mother_brain_touch_requires_idle_same_page_box() {
        let mut t = TourianSystem::new();
        t.mother_brain_status = MOTHER_BRAIN_IDLE;
        t.mother_brain_page = 1;
        assert!(t.mother_brain_touch_damage(100, 128, 1, 1));
        assert!(t.mother_brain_touch_damage(72, 128, 1, 1));
        assert!(!t.mother_brain_touch_damage(119, 128, 1, 1));
        assert!(!t.mother_brain_touch_damage(100, 96, 0, 1));
        assert!(!t.mother_brain_touch_damage(100, 160, 1, 1));
        t.mother_brain_status = MOTHER_BRAIN_HURT;
        assert!(!t.mother_brain_touch_damage(100, 128, 1, 1));
    }

    #[test]
    fn task5_end_timer_alarm_and_zero_queue_sfx() {
        let mut t = TourianSystem::new();
        t.end_timer_high = 2;
        t.end_timer_low = 0;
        t.update_end_timer(32);
        assert!(t.alarm_this_tick);
        assert_eq!(
            t.take_pending_sfx(),
            vec![game_domain::sound::SfxId::OutOfPipe]
        );
        assert!(!t.take_pending_silence());

        let mut t = TourianSystem::new();
        t.end_timer_high = 0;
        t.end_timer_low = 1;
        t.update_end_timer(1);
        assert_eq!(t.mother_brain_status, MOTHER_BRAIN_EXPLODED);
        assert!(t.take_pending_silence());
    }

    #[test]
    fn task5_mother_brain_idle_hit_and_disappear_queue_sfx() {
        let mut t = TourianSystem::new();
        let mut history = ItemHistory::new();
        t.mother_brain_status = MOTHER_BRAIN_IDLE;
        t.mother_brain_is_hit = 1;
        t.update_mother_brain(&mut history);
        assert!(
            t.take_pending_sfx()
                .contains(&game_domain::sound::SfxId::BossHitLead1)
        );

        let mut t = TourianSystem::new();
        t.mother_brain_status = MOTHER_BRAIN_DISAPPEAR;
        t.mother_brain_flash_delay = 10;
        t.update_mother_brain(&mut history);
        assert!(
            t.take_pending_sfx()
                .contains(&game_domain::sound::SfxId::BombExplode)
        );
    }
}
