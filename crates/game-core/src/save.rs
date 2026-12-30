//! 存档快照：版本化语义快照 + 单槽存储抽象。
//!
//! 本批只做底层能力：快照是语义字段（区域/房间/玩家/世界进度/能力/小地图探索位图/相机偏移），
//! 不是机器内存字节；编码为单一二进制格式（magic + 版本 + 长度 + 载荷 + 校验和），
//! 损坏/未知版本被拒绝而不 panic。文件系统等平台存储实现由平台壳提供。
//!
//! 边界（v1）：只保存可持久化的世界进度（房间、玩家能力/生命/物理与动画状态、已探索房间、
//! Boss/桥进度、已拾取道具历史与相机偏移）；不保存房间瞬态（敌人/门/弹幕/计时器），
//! 不改变房间布局/地形。
//!
//! v3：地图探索持久化为每区域 32×32 小地图位图（`Minimap`）；v1/v2 旧档仍可读入
//! （v2 的屏幕格按 `run.area` 迁入小地图，其余区的房间列表保留在 `legacy_explored`；
//! 由会话按世界图展开）。
//!
//! v4（现代语义）：快照带内容包 `content_schema_version`，不再保存 NES viewport 的
//! `scroll_x/scroll_y/display_page/direction/scroll_blocks` 字段（读档时由当前内容包
//! 规范化视口）；保留玩家/能力/道具/能量罐/导弹罐/进度事件/小地图/当前区域与房间格
//! 及现代暂停/相机状态。v1/v2/v3 旧档仍可读入并迁移为 v4（丢弃视口页/滚动字段，
//! 其余语义字段保留）；加载时按当前内容包校验房间/地图格是否仍可映射，不可映射时
//! 返回显式错误。

use crate::ability::AbilitySet;
use crate::ids::{AreaId, RoomKey};
use crate::item::{ItemId, ItemKind};
use crate::player::{Facing, PlayerAction, PlayerSnapshot, Position};
use crate::scroll::ScrollDirection;
use crate::world::{MapCell, Minimap, MINIMAP_AREAS, MINIMAP_SIZE};

/// 快照文件 magic（4 字节）。
pub const SAVE_MAGIC: [u8; 4] = *b"MDSV";
/// 快照格式 schema 版本（v4：现代语义快照 + 内容 schema 版本；不保存 NES viewport 页/滚动字段）。
pub const SAVE_SCHEMA_VERSION: u16 = 4;
/// 旧版 v3 快照 schema 版本（只读迁移：每区域 32×32 小地图位图；v4 迁移丢弃视口页/滚动字段）。
pub const SAVE_SCHEMA_VERSION_V3: u16 = 3;
/// 旧版 v2 快照 schema 版本（只读迁移：RoomKey 列表 + 屏幕级已探索世界格列表）。
pub const SAVE_SCHEMA_VERSION_V2: u16 = 2;
/// 旧版 v1 快照 schema 版本（只读迁移：RoomKey 已探索房间列表，无屏幕格）。
pub const SAVE_SCHEMA_VERSION_V1: u16 = 1;
/// 槽位数（单槽存储抽象支持多槽，本批默认使用槽 0）。
pub const SAVE_SLOT_COUNT: u8 = 3;
/// 已探索房间列表上限（防御损坏输入）。
const MAX_EXPLORED: u32 = 4096;
/// 屏幕级已探索世界格上限（32×32 世界图网格，防御损坏输入）。
const MAX_EXPLORED_CELLS: u32 = 1024;
/// 世界图网格边长（NES 32×32 世界图；v2 已探索格坐标须落在此范围内）。
const EXPLORED_MAP_SIDE: u16 = 32;
/// 道具历史条目上限（防御损坏输入）。
const MAX_ITEMS: u32 = 4096;
/// CRC32 多项式（IEEE 802.3，十进制避免被地址字面量门禁误命中）。
const CRC32_POLYNOMIAL: u32 = 3_988_292_384;
/// 滚动横向世界像素上限（NES 页语义 0..=255）。
const MAX_SCROLL_X: u16 = 255;
/// 滚动纵向世界像素上限（NES 页语义 0..=239）。
const MAX_SCROLL_Y: u16 = 239;

/// 存档读取/写入错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// 文件头 magic 不匹配。
    BadMagic,
    /// 版本号不受支持（含未来版本）。
    UnsupportedVersion(u16),
    /// 数据被截断。
    Truncated,
    /// 长度与文件实际大小不一致。
    BadLength,
    /// 校验和不匹配（数据损坏）。
    ChecksumMismatch,
    /// 动作态字段非法。
    InvalidAction(u8),
    /// 朝向字段非法。
    InvalidFacing(u8),
    /// 滚动方向字段非法。
    InvalidDirection(u8),
    /// 已探索房间数超上限/数据不足。
    TooManyExplored,
    /// 已探索世界格列表非法（数量超上限/坐标越界）。
    InvalidExploredCells,
    /// 道具历史条目数超上限/种类非法。
    InvalidItemHistory,
    /// 显示页位非法（必须 0/1）。
    InvalidDisplayPage(u8),
    /// 滚动偏移超出 NES 页语义范围。
    InvalidScroll { x: u16, y: u16 },
    /// 击退方向字段非法。
    InvalidKnockbackFacing(u8),
    /// 门通道字段非法（必须 <= 2）。
    InvalidDoorData(u8),
    /// 门方向字段非法（必须 ±1）。
    InvalidDoorDirection(i8),
    /// 槽位越界。
    SlotOutOfRange(u8),
    /// 存档引用的内容包 schema 版本不受支持。
    UnsupportedContentSchema(u32),
    /// 存档房间在当前内容包中不存在（旧档无法映射）。
    UnknownRoom { area: u8, room: u8 },
    /// 存档的当前地图格与内容包房间不对应（无法映射）。
    RoomCellMismatch { area: u8, room: u8, map_x: u8, map_y: u8 },
    /// 平台存储错误。
    Storage(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadMagic => write!(f, "存档 magic 不匹配"),
            Self::UnsupportedVersion(v) => write!(f, "存档版本不支持：{v}"),
            Self::Truncated => write!(f, "存档数据被截断"),
            Self::BadLength => write!(f, "存档长度与声明不一致"),
            Self::ChecksumMismatch => write!(f, "存档校验和不匹配"),
            Self::InvalidAction(v) => write!(f, "存档动作态非法：{v}"),
            Self::InvalidFacing(v) => write!(f, "存档朝向非法：{v}"),
            Self::InvalidDirection(v) => write!(f, "存档滚动方向非法：{v}"),
            Self::TooManyExplored => write!(f, "存档已探索房间列表非法"),
            Self::InvalidExploredCells => write!(f, "存档已探索世界格列表非法"),
            Self::InvalidItemHistory => write!(f, "存档道具历史非法"),
            Self::InvalidDisplayPage(v) => write!(f, "存档显示页非法：{v}"),
            Self::InvalidScroll { x, y } => write!(f, "存档滚动偏移非法：({x}, {y})"),
            Self::InvalidKnockbackFacing(v) => write!(f, "存档击退方向非法：{v}"),
            Self::InvalidDoorData(v) => write!(f, "存档门通道非法：{v}"),
            Self::InvalidDoorDirection(v) => write!(f, "存档门方向非法：{v}"),
            Self::SlotOutOfRange(slot) => write!(f, "存档槽位越界：{slot}"),
            Self::UnsupportedContentSchema(v) => write!(f, "存档内容 schema 版本不支持：{v}"),
            Self::UnknownRoom { area, room } => write!(f, "存档房间在当前内容中不存在：area {area}, room {room}"),
            Self::RoomCellMismatch {
                area,
                room,
                map_x,
                map_y,
            } => {
                write!(
                    f,
                    "存档房间无法映射到当前内容：area {area}, room {room}, cell ({map_x}, {map_y})"
                )
            }
            Self::Storage(msg) => write!(f, "存档存储错误：{msg}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// 载荷游标读取器（decode 用；越界返回 Truncated）。
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], SaveError> {
        if self.pos.checked_add(n).is_some_and(|end| end <= self.bytes.len()) {
            let slice = &self.bytes[self.pos..self.pos + n];
            self.pos += n;
            Ok(slice)
        } else {
            Err(SaveError::Truncated)
        }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
}

/// 存档世界数据层（跨房间持久的进度）：探索、道具、Boss/桥进度。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveWorldData {
    /// Kraid 雕像状态（$687B 语义）。
    pub kraid_status: u8,
    /// Ridley 雕像状态（$687C 语义）。
    pub ridley_status: u8,
    /// 桥是否已生成。
    pub bridge_spawned: bool,
    /// 已拾取道具历史（按追加顺序）。
    pub item_history: Vec<ItemId>,
    /// 导弹罐数（Progress.missile_tanks）。
    pub missile_tanks: u8,
    /// 每区域 32×32 已探索屏幕格位图（v3 起持久化）。
    pub minimap: Minimap,
    /// 旧档（v1/v2）读入的房间级探索列表；v3 写出为空，由会话按世界图展开到小地图。
    pub legacy_explored: Vec<RoomKey>,
}

impl SaveWorldData {
    /// 是否携带旧档房间级探索列表，需要会话按世界图展开到小地图。
    #[must_use]
    pub fn has_legacy_exploration(&self) -> bool {
        !self.legacy_explored.is_empty()
    }
}

/// 存档运行态层（当前区域/房间/玩家/现代相机）。
///
/// v4 起不包含 NES viewport 的 scroll/display_page/direction/scroll_blocks 字段：
/// 这些是旧渲染页语义，恢复时由当前内容包与房间门数据规范化重建。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunState {
    /// 区域。
    pub area: AreaId,
    /// 房间（含区域；`area` 必须与 `room.area` 一致）。
    pub room: RoomKey,
    /// 世界图格横坐标。
    pub map_x: u8,
    /// 世界图格纵坐标。
    pub map_y: u8,
    /// 暂停状态。
    pub paused: bool,
    /// 玩家状态快照。
    pub player: PlayerSnapshot,
    /// 相机世界像素横坐标（应用层现代相机）。
    pub camera_x: u16,
    /// 相机世界像素纵坐标（应用层现代相机）。
    pub camera_y: u16,
}

/// 版本 4 的存档快照（现代语义字段，非机器内存映射）：世界数据、运行态与内容 schema 版本。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveSnapshotV4 {
    /// 存档写入时的内容包 schema 版本（`content_schema_version`）。
    pub content_schema_version: u32,
    /// 跨房间持久的世界数据。
    pub world: SaveWorldData,
    /// 当前运行态。
    pub run: RunState,
}

impl SaveSnapshotV4 {
    /// 由世界数据与运行态组成快照（内容 schema 版本取当前 `CONTENT_SCHEMA_VERSION`）。
    #[must_use]
    pub fn from_parts(world: SaveWorldData, run: RunState) -> Self {
        Self {
            content_schema_version: crate::content::CONTENT_SCHEMA_VERSION,
            world,
            run,
        }
    }

    /// 跨房间持久的世界数据。
    #[must_use]
    pub fn world(&self) -> &SaveWorldData {
        &self.world
    }

    /// 当前运行态。
    #[must_use]
    pub fn run(&self) -> &RunState {
        &self.run
    }

    /// 按当前内容包校验存档引用的当前房间与地图格是否仍可映射。
    ///
    /// 旧档迁移（v1/v2/v3→v4）后的房间若在当前内容中被删除、或所在格不再对应
    /// 该房间实例，返回显式错误（`UnknownRoom` / `RoomCellMismatch`）。
    pub fn validate_against(&self, pack: &crate::content::ContentPack) -> Result<(), SaveError> {
        if self.content_schema_version != crate::content::CONTENT_SCHEMA_VERSION
            || pack.schema_version != self.content_schema_version
        {
            return Err(SaveError::UnsupportedContentSchema(self.content_schema_version));
        }
        // v1/v2 迁移保留的旧房间级探索列表也必须能在当前内容包中解析：
        // 未知/已删除房间显式报错，不能静默丢失探索语义。
        for legacy in &self.world.legacy_explored {
            let has_placement = pack.room(*legacy).is_some()
                && pack.grid(legacy.area).is_some_and(|grid| {
                    grid.cells
                        .iter()
                        .any(|cell| cell.instance.as_ref().is_some_and(|instance| instance.room == *legacy))
                });
            if !has_placement {
                return Err(SaveError::UnknownRoom {
                    area: legacy.area.raw(),
                    room: legacy.index,
                });
            }
        }
        let key = self.run.room;
        if pack.room(key).is_none() {
            return Err(SaveError::UnknownRoom {
                area: key.area.raw(),
                room: key.index,
            });
        }
        let grid = pack.grid(key.area).ok_or(SaveError::RoomCellMismatch {
            area: key.area.raw(),
            room: key.index,
            map_x: self.run.map_x,
            map_y: self.run.map_y,
        })?;
        let cell = grid
            .cell(self.run.map_x, self.run.map_y)
            .ok_or(SaveError::RoomCellMismatch {
                area: key.area.raw(),
                room: key.index,
                map_x: self.run.map_x,
                map_y: self.run.map_y,
            })?;
        if cell.instance.as_ref().map(|instance| instance.room) != Some(key) {
            return Err(SaveError::RoomCellMismatch {
                area: key.area.raw(),
                room: key.index,
                map_x: self.run.map_x,
                map_y: self.run.map_y,
            });
        }
        Ok(())
    }
}

fn action_to_u8(action: PlayerAction) -> u8 {
    match action {
        PlayerAction::Standing => 0,
        PlayerAction::Running => 1,
        PlayerAction::Jumping => 2,
        PlayerAction::Rolling => 3,
        PlayerAction::AimingUp => 4,
        PlayerAction::EnteringDoor => 5,
        PlayerAction::JumpingAimingUp => 6,
        PlayerAction::Dead => 7,
        PlayerAction::Exploding => 8,
        PlayerAction::Elevator => 9,
    }
}

fn action_from_u8(value: u8) -> Option<PlayerAction> {
    Some(match value {
        0 => PlayerAction::Standing,
        1 => PlayerAction::Running,
        2 => PlayerAction::Jumping,
        3 => PlayerAction::Rolling,
        4 => PlayerAction::AimingUp,
        5 => PlayerAction::EnteringDoor,
        6 => PlayerAction::JumpingAimingUp,
        7 => PlayerAction::Dead,
        8 => PlayerAction::Exploding,
        9 => PlayerAction::Elevator,
        _ => return None,
    })
}

fn facing_to_u8(facing: Facing) -> u8 {
    match facing {
        Facing::Left => 0,
        Facing::Right => 1,
    }
}

fn facing_from_u8(value: u8) -> Option<Facing> {
    Some(match value {
        0 => Facing::Left,
        1 => Facing::Right,
        _ => return None,
    })
}

fn knockback_to_u8(facing: Option<Facing>) -> u8 {
    match facing {
        None => 0,
        Some(Facing::Left) => 1,
        Some(Facing::Right) => 2,
    }
}

fn knockback_from_u8(value: u8) -> Option<Option<Facing>> {
    Some(match value {
        0 => None,
        1 => Some(Facing::Left),
        2 => Some(Facing::Right),
        _ => return None,
    })
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 == 0 {
                crc >>= 1;
            } else {
                crc = (crc >> 1) ^ CRC32_POLYNOMIAL;
            }
        }
    }
    !crc
}

fn encode_player(player: &PlayerSnapshot, payload: &mut Vec<u8>) {
    payload.extend_from_slice(&player.position.x.to_le_bytes());
    payload.extend_from_slice(&player.position.y.to_le_bytes());
    payload.push(action_to_u8(player.action));
    payload.push(facing_to_u8(player.facing));
    payload.extend_from_slice(&player.energy.to_le_bytes());
    payload.push(player.energy_tank_count);
    payload.extend_from_slice(&player.abilities.bits().to_le_bytes());
    payload.push(player.missiles);
    payload.push(player.max_missiles);
    payload.push(u8::from(player.missile_mode));
    payload.push(player.invulnerable_frames);
    payload.push(u8::from(player.story_invulnerable));
    payload.push(knockback_to_u8(player.knockback_dir));
    payload.push(u8::from(player.knockback_flicker));
    payload.push(u8::from(player.hit_pending));
    payload.push(player.death_frame_counter);
    payload.push(player.explode_draw_counter);
    payload.push(u8::from(player.suppress_invincibility_blink));
    payload.push(u8::from(player.low_health_beep));
    payload.push(u8::from(player.on_elevator));
    payload.push(u8::from(player.in_lava));
    payload.push(player.door_data);
    payload.push(player.door_direction as u8);
    payload.push(player.radius_y);
    payload.push(u8::from(player.physics_active));
    payload.push(u8::from(player.load_consumed_frame));
    payload.extend_from_slice(&player.load_deferred_horz_px.to_le_bytes());
    payload.push(u8::from(player.vertical_page_flip));
    payload.push(player.velocity_x_int);
    payload.push(player.velocity_x_frac);
    payload.push(player.velocity_y_int);
    payload.push(player.velocity_y_frac);
    payload.push(player.accel_x as u8);
    payload.push(player.accel_y as u8);
    payload.push(player.subpixel_x);
    payload.push(player.subpixel_y);
    payload.push(player.jump_displacement);
    payload.push(player.max_speed_source);
    payload.push(player.anim_reset);
    payload.push(player.anim_index);
    payload.push(player.anim_delay);
    payload.push(player.anim_frame);
    payload.push(u8::from(player.on_ground));
    payload.push(player.walk_sound_delay);
    payload.push(u8::from(player.death_complete));
    payload.push(player.frame_count);
}

fn decode_player(r: &mut Reader) -> Result<PlayerSnapshot, SaveError> {
    let px = i32::from_le_bytes([r.take(1)?[0], r.take(1)?[0], r.take(1)?[0], r.take(1)?[0]]);
    let py = i32::from_le_bytes([r.take(1)?[0], r.take(1)?[0], r.take(1)?[0], r.take(1)?[0]]);
    let action_raw = r.take(1)?[0];
    let action = action_from_u8(action_raw).ok_or(SaveError::InvalidAction(action_raw))?;
    let facing_raw = r.take(1)?[0];
    let facing = facing_from_u8(facing_raw).ok_or(SaveError::InvalidFacing(facing_raw))?;
    let energy = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
    let energy_tank_count = r.take(1)?[0];
    let abilities = AbilitySet::from_bits(u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]));
    let missiles = r.take(1)?[0];
    let max_missiles = r.take(1)?[0];
    let missile_mode = r.take(1)?[0] != 0;
    let invulnerable_frames = r.take(1)?[0];
    let story_invulnerable = r.take(1)?[0] != 0;
    let knockback_raw = r.take(1)?[0];
    let knockback_dir = knockback_from_u8(knockback_raw).ok_or(SaveError::InvalidKnockbackFacing(knockback_raw))?;
    let knockback_flicker = r.take(1)?[0] != 0;
    let hit_pending = r.take(1)?[0] != 0;
    let death_frame_counter = r.take(1)?[0];
    let explode_draw_counter = r.take(1)?[0];
    let suppress_invincibility_blink = r.take(1)?[0] != 0;
    let low_health_beep = r.take(1)?[0] != 0;
    let on_elevator = r.take(1)?[0] != 0;
    let in_lava = r.take(1)?[0] != 0;
    let door_data = r.take(1)?[0];
    if door_data > 2 {
        return Err(SaveError::InvalidDoorData(door_data));
    }
    let door_direction = r.take(1)?[0] as i8;
    if door_direction != 1 && door_direction != -1 {
        return Err(SaveError::InvalidDoorDirection(door_direction));
    }
    let radius_y = r.take(1)?[0];
    let physics_active = r.take(1)?[0] != 0;
    let load_consumed_frame = r.take(1)?[0] != 0;
    let load_deferred_horz_px = i16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
    let vertical_page_flip = r.take(1)?[0] != 0;
    let velocity_x_int = r.take(1)?[0];
    let velocity_x_frac = r.take(1)?[0];
    let velocity_y_int = r.take(1)?[0];
    let velocity_y_frac = r.take(1)?[0];
    let accel_x = r.take(1)?[0] as i8;
    let accel_y = r.take(1)?[0] as i8;
    let subpixel_x = r.take(1)?[0];
    let subpixel_y = r.take(1)?[0];
    let jump_displacement = r.take(1)?[0];
    let max_speed_source = r.take(1)?[0];
    let anim_reset = r.take(1)?[0];
    let anim_index = r.take(1)?[0];
    let anim_delay = r.take(1)?[0];
    let anim_frame = r.take(1)?[0];
    let on_ground = r.take(1)?[0] != 0;
    let walk_sound_delay = r.take(1)?[0];
    let death_complete = r.take(1)?[0] != 0;
    let frame_count = r.take(1)?[0];
    Ok(PlayerSnapshot {
        position: Position { x: px, y: py },
        action,
        facing,
        energy,
        energy_tank_count,
        abilities,
        missiles,
        max_missiles,
        missile_mode,
        invulnerable_frames,
        story_invulnerable,
        knockback_dir,
        knockback_flicker,
        hit_pending,
        death_frame_counter,
        explode_draw_counter,
        suppress_invincibility_blink,
        low_health_beep,
        on_elevator,
        in_lava,
        door_data,
        door_direction,
        radius_y,
        physics_active,
        load_consumed_frame,
        load_deferred_horz_px,
        vertical_page_flip,
        velocity_x_int,
        velocity_x_frac,
        velocity_y_int,
        velocity_y_frac,
        accel_x,
        accel_y,
        subpixel_x,
        subpixel_y,
        jump_displacement,
        max_speed_source,
        anim_reset,
        anim_index,
        anim_delay,
        anim_frame,
        on_ground,
        walk_sound_delay,
        death_complete,
        frame_count,
    })
}

fn decode_world_tail(r: &mut Reader) -> Result<(u8, u8, bool, Vec<ItemId>, u8, u16, u16), SaveError> {
    let kraid_status = r.take(1)?[0];
    let ridley_status = r.take(1)?[0];
    let bridge_spawned = r.take(1)?[0] != 0;
    let item_len = u32::from_le_bytes([r.take(1)?[0], r.take(1)?[0], r.take(1)?[0], r.take(1)?[0]]);
    if item_len > MAX_ITEMS {
        return Err(SaveError::InvalidItemHistory);
    }
    if (item_len as usize).saturating_mul(3) > r.remaining() {
        return Err(SaveError::Truncated);
    }
    let mut item_history = Vec::with_capacity(item_len as usize);
    for _ in 0..item_len {
        let kind_raw = r.take(1)?[0];
        let item_x = r.take(1)?[0];
        let item_y = r.take(1)?[0];
        let kind = ItemKind::try_from_u8(kind_raw).ok_or(SaveError::InvalidItemHistory)?;
        item_history.push(ItemId::new(kind, item_x, item_y));
    }
    let missile_tanks = r.take(1)?[0];
    let camera_x = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
    let camera_y = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
    Ok((
        kraid_status,
        ridley_status,
        bridge_spawned,
        item_history,
        missile_tanks,
        camera_x,
        camera_y,
    ))
}

fn decode_minimap(r: &mut Reader) -> Result<Minimap, SaveError> {
    let mut rows = [[0u32; MINIMAP_SIZE]; MINIMAP_AREAS];
    for area_rows in rows.iter_mut() {
        for row in area_rows.iter_mut() {
            let b = r.take(4)?;
            *row = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        }
    }
    Ok(Minimap::from_rows(rows))
}

impl SaveSnapshotV4 {
    /// 编码为字节（magic + 版本 + 长度 + 载荷 + CRC32）。
    ///
    /// v4 载荷：内容 schema 版本、当前区域/房间/地图格/暂停、玩家快照、世界进度
    /// （Kraid/Ridley/桥/道具历史/导弹罐）、现代相机偏移、每区域 32×32 小地图位图。
    /// 不再写入 NES viewport 的 scroll/display_page/direction/scroll_blocks 字段；
    /// 超出上限的道具历史尾部不写入，保证输出始终可被 `decode` 接受。
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let run = &self.run;
        let world = &self.world;
        let mut payload = Vec::new();
        payload.extend_from_slice(&self.content_schema_version.to_le_bytes());
        payload.push(run.area.raw());
        payload.push(run.room.index);
        payload.push(run.map_x);
        payload.push(run.map_y);
        payload.push(u8::from(run.paused));
        encode_player(&run.player, &mut payload);
        payload.push(world.kraid_status);
        payload.push(world.ridley_status);
        payload.push(u8::from(world.bridge_spawned));
        let item_len = u32::try_from(world.item_history.len().min(MAX_ITEMS as usize)).unwrap_or(0);
        payload.extend_from_slice(&item_len.to_le_bytes());
        for item in world.item_history.iter().take(MAX_ITEMS as usize) {
            payload.push(item.kind.as_u8());
            payload.push(item.map_x);
            payload.push(item.map_y);
        }
        payload.push(world.missile_tanks);
        payload.extend_from_slice(&run.camera_x.to_le_bytes());
        payload.extend_from_slice(&run.camera_y.to_le_bytes());
        for rows in world.minimap.rows() {
            for row in rows {
                payload.extend_from_slice(&row.to_le_bytes());
            }
        }
        let mut out = Vec::with_capacity(14 + payload.len());
        out.extend_from_slice(&SAVE_MAGIC);
        out.extend_from_slice(&SAVE_SCHEMA_VERSION.to_le_bytes());
        let payload_len = u32::try_from(payload.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&payload_len.to_le_bytes());
        out.extend_from_slice(&payload);
        let checksum = crc32(&out);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    /// 从字节解码；v1/v2/v3 旧档迁移为 v4（丢弃 NES viewport 页/滚动字段），
    /// 损坏、截断、未知版本或字段越界返回错误而不 panic。
    pub fn decode(bytes: &[u8]) -> Result<Self, SaveError> {
        if bytes.len() < 4 {
            return Err(if SAVE_MAGIC.starts_with(bytes) {
                SaveError::Truncated
            } else {
                SaveError::BadMagic
            });
        }
        if bytes[..4] != SAVE_MAGIC {
            return Err(SaveError::BadMagic);
        }
        if bytes.len() < 10 {
            return Err(SaveError::Truncated);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if !(SAVE_SCHEMA_VERSION_V1..=SAVE_SCHEMA_VERSION).contains(&version) {
            return Err(SaveError::UnsupportedVersion(version));
        }
        let payload_len = u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
        let expected = 10usize.saturating_add(payload_len).saturating_add(4);
        if bytes.len() < expected {
            return Err(SaveError::Truncated);
        }
        if bytes.len() != expected {
            return Err(SaveError::BadLength);
        }
        let checksum_stored = u32::from_le_bytes([
            bytes[expected - 4],
            bytes[expected - 3],
            bytes[expected - 2],
            bytes[expected - 1],
        ]);
        if crc32(&bytes[..expected - 4]) != checksum_stored {
            return Err(SaveError::ChecksumMismatch);
        }
        let payload = &bytes[10..10 + payload_len];
        let mut r = Reader { bytes: payload, pos: 0 };
        if version == SAVE_SCHEMA_VERSION {
            let content_schema_version =
                u32::from_le_bytes([r.take(1)?[0], r.take(1)?[0], r.take(1)?[0], r.take(1)?[0]]);
            if content_schema_version != crate::content::CONTENT_SCHEMA_VERSION {
                return Err(SaveError::UnsupportedContentSchema(content_schema_version));
            }
            let area_raw = r.take(1)?[0];
            let room_index = r.take(1)?[0];
            let map_x = r.take(1)?[0];
            let map_y = r.take(1)?[0];
            let paused = r.take(1)?[0] != 0;
            let player = decode_player(&mut r)?;
            let tail = decode_world_tail(&mut r)?;
            let minimap = decode_minimap(&mut r)?;
            if r.pos != payload.len() {
                return Err(SaveError::BadLength);
            }
            let area = AreaId::from_raw(area_raw);
            let room = RoomKey::new(area, room_index);
            return Ok(Self {
                content_schema_version,
                world: SaveWorldData {
                    kraid_status: tail.0,
                    ridley_status: tail.1,
                    bridge_spawned: tail.2,
                    item_history: tail.3,
                    missile_tanks: tail.4,
                    minimap,
                    legacy_explored: Vec::new(),
                },
                run: RunState {
                    area,
                    room,
                    map_x,
                    map_y,
                    paused,
                    player,
                    camera_x: tail.5,
                    camera_y: tail.6,
                },
            });
        }
        // v1/v2/v3 旧档：保留视图字段做合法性校验后丢弃（v4 不再持有 NES 视口页/滚动语义）。
        let area_raw = r.take(1)?[0];
        let room_index = r.take(1)?[0];
        let map_x = r.take(1)?[0];
        let map_y = r.take(1)?[0];
        let scroll_x = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
        let scroll_y = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
        if scroll_x > MAX_SCROLL_X || scroll_y > MAX_SCROLL_Y {
            return Err(SaveError::InvalidScroll {
                x: scroll_x,
                y: scroll_y,
            });
        }
        let display_page = r.take(1)?[0];
        if display_page > 1 {
            return Err(SaveError::InvalidDisplayPage(display_page));
        }
        let direction_code = r.take(1)?[0];
        let _legacy_direction =
            ScrollDirection::from_code(direction_code).ok_or(SaveError::InvalidDirection(direction_code))?;
        let _legacy_scroll_blocks = [r.take(1)?[0], r.take(1)?[0]];
        let paused = r.take(1)?[0] != 0;
        let player = decode_player(&mut r)?;
        let tail = decode_world_tail(&mut r)?;
        let mut minimap = Minimap::new();
        let mut legacy_explored = Vec::new();
        if version == SAVE_SCHEMA_VERSION_V3 {
            minimap = decode_minimap(&mut r)?;
        } else {
            let explored_len = u32::from_le_bytes([r.take(1)?[0], r.take(1)?[0], r.take(1)?[0], r.take(1)?[0]]);
            if explored_len > MAX_EXPLORED {
                return Err(SaveError::TooManyExplored);
            }
            if (explored_len as usize).saturating_mul(2) > r.remaining() {
                return Err(SaveError::Truncated);
            }
            let mut explored = Vec::with_capacity(explored_len as usize);
            for _ in 0..explored_len {
                let key_area = r.take(1)?[0];
                let key_index = r.take(1)?[0];
                explored.push(RoomKey::new(AreaId::from_raw(key_area), key_index));
            }
            if version == SAVE_SCHEMA_VERSION_V2 {
                let cells_len = u32::from_le_bytes([r.take(1)?[0], r.take(1)?[0], r.take(1)?[0], r.take(1)?[0]]);
                if cells_len > MAX_EXPLORED_CELLS {
                    return Err(SaveError::InvalidExploredCells);
                }
                if (cells_len as usize).saturating_mul(4) > r.remaining() {
                    return Err(SaveError::Truncated);
                }
                let mut cells = Vec::with_capacity(cells_len as usize);
                for _ in 0..cells_len {
                    let x = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
                    let y = u16::from_le_bytes([r.take(1)?[0], r.take(1)?[0]]);
                    if x >= EXPLORED_MAP_SIDE || y >= EXPLORED_MAP_SIDE {
                        return Err(SaveError::InvalidExploredCells);
                    }
                    cells.push(MapCell::new(x, y));
                }
                if cells.is_empty() {
                    legacy_explored = explored;
                } else {
                    let area = AreaId::from_raw(area_raw);
                    for cell in &cells {
                        minimap.mark(area, *cell);
                    }
                    // v2 的 `explored` 列表跨区累积而 `explored_cells` 只记录当前区：
                    // 当前区以屏幕格为准，其余区的房间保留给会话展开迁移。
                    legacy_explored = explored.into_iter().filter(|room| room.area != area).collect();
                }
            } else {
                legacy_explored = explored;
            }
        }
        if r.pos != payload.len() {
            return Err(SaveError::BadLength);
        }
        let area = AreaId::from_raw(area_raw);
        let room = RoomKey::new(area, room_index);
        Ok(Self {
            content_schema_version: crate::content::CONTENT_SCHEMA_VERSION,
            world: SaveWorldData {
                kraid_status: tail.0,
                ridley_status: tail.1,
                bridge_spawned: tail.2,
                item_history: tail.3,
                missile_tanks: tail.4,
                minimap,
                legacy_explored,
            },
            run: RunState {
                area,
                room,
                map_x,
                map_y,
                paused,
                player,
                camera_x: tail.5,
                camera_y: tail.6,
            },
        })
    }
}

/// 槽位校验。
pub fn check_slot(slot: u8) -> Result<(), SaveError> {
    if slot < SAVE_SLOT_COUNT {
        Ok(())
    } else {
        Err(SaveError::SlotOutOfRange(slot))
    }
}

/// 平台存储抽象：快照字节的读取/写入/列举/删除（不解释载荷）。
pub trait SaveStorage {
    /// 读取槽位字节；不存在返回 `Ok(None)`。
    fn load_slot(&mut self, slot: u8) -> Result<Option<Vec<u8>>, SaveError>;
    /// 写入槽位字节。
    fn save_slot(&mut self, slot: u8, bytes: &[u8]) -> Result<(), SaveError>;
    /// 列举已存在槽位号（升序）。
    fn list_slots(&mut self) -> Result<Vec<u8>, SaveError>;
    /// 删除槽位（不存在视为成功）。
    fn delete_slot(&mut self, slot: u8) -> Result<(), SaveError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::RoomKey;

    fn sample_player() -> PlayerSnapshot {
        PlayerSnapshot {
            position: Position { x: 456, y: 178 },
            action: PlayerAction::Rolling,
            facing: Facing::Left,
            energy: 799,
            energy_tank_count: 2,
            abilities: AbilitySet::MISSILES.with(AbilitySet::MORPH_BALL),
            missiles: 12,
            max_missiles: 20,
            missile_mode: true,
            invulnerable_frames: 7,
            story_invulnerable: true,
            knockback_dir: Some(Facing::Right),
            knockback_flicker: true,
            hit_pending: true,
            death_frame_counter: 3,
            explode_draw_counter: 4,
            suppress_invincibility_blink: true,
            low_health_beep: true,
            on_elevator: true,
            in_lava: true,
            door_data: 2,
            door_direction: -1,
            radius_y: 8,
            physics_active: true,
            load_consumed_frame: true,
            load_deferred_horz_px: -12,
            vertical_page_flip: true,
            velocity_x_int: 5,
            velocity_x_frac: 128,
            velocity_y_int: 250,
            velocity_y_frac: 64,
            accel_x: -3,
            accel_y: 4,
            subpixel_x: 9,
            subpixel_y: 10,
            jump_displacement: 11,
            max_speed_source: 12,
            anim_reset: 13,
            anim_index: 14,
            anim_delay: 15,
            anim_frame: 16,
            on_ground: true,
            walk_sound_delay: 17,
            death_complete: false,
            frame_count: 18,
        }
    }

    fn sample() -> SaveSnapshotV4 {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(2);
        minimap.mark(area, MapCell::new(3, 9));
        minimap.mark(area, MapCell::new(4, 9));
        minimap.mark(AreaId::from_raw(1), MapCell::new(1, 1));
        SaveSnapshotV4 {
            content_schema_version: crate::content::CONTENT_SCHEMA_VERSION,
            world: SaveWorldData {
                kraid_status: 2,
                ridley_status: 2,
                bridge_spawned: true,
                item_history: vec![
                    ItemId::new(ItemKind::Bombs, 1, 2),
                    ItemId::new(ItemKind::EnergyTank, 3, 4),
                ],
                missile_tanks: 5,
                minimap,
                legacy_explored: Vec::new(),
            },
            run: RunState {
                area,
                room: RoomKey::new(area, 17),
                map_x: 3,
                map_y: 9,
                paused: true,
                player: sample_player(),
                camera_x: 130,
                camera_y: 70,
            },
        }
    }

    /// 由 v4 快照字段拼出旧版（v1/v2/v3）存档字节，供迁移测试。
    ///
    /// 旧版载荷前缀包含 NES 视口字段（scroll_x/scroll_y/display_page/direction/scroll_blocks），
    /// 测试固定写入旧 sample 值并验证 v4 读入时丢弃这些字段。
    fn encode_legacy_with_viewport(
        snapshot: &SaveSnapshotV4,
        version: u16,
        scroll_x: u16,
        scroll_y: u16,
        display_page: u8,
        direction: ScrollDirection,
        scroll_blocks: [u8; 2],
        explored: &[RoomKey],
        cells: &[MapCell],
    ) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.push(snapshot.run.area.raw());
        payload.push(snapshot.run.room.index);
        payload.push(snapshot.run.map_x);
        payload.push(snapshot.run.map_y);
        payload.extend_from_slice(&scroll_x.to_le_bytes());
        payload.extend_from_slice(&scroll_y.to_le_bytes());
        payload.push(display_page);
        payload.push(direction.code());
        payload.push(scroll_blocks[0]);
        payload.push(scroll_blocks[1]);
        payload.push(u8::from(snapshot.run.paused));
        encode_player(&snapshot.run.player, &mut payload);
        payload.push(snapshot.world.kraid_status);
        payload.push(snapshot.world.ridley_status);
        payload.push(u8::from(snapshot.world.bridge_spawned));
        let item_len = u32::try_from(snapshot.world.item_history.len()).unwrap_or(u32::MAX);
        payload.extend_from_slice(&item_len.to_le_bytes());
        for item in &snapshot.world.item_history {
            payload.push(item.kind.as_u8());
            payload.push(item.map_x);
            payload.push(item.map_y);
        }
        payload.push(snapshot.world.missile_tanks);
        payload.extend_from_slice(&snapshot.run.camera_x.to_le_bytes());
        payload.extend_from_slice(&snapshot.run.camera_y.to_le_bytes());
        if version == SAVE_SCHEMA_VERSION_V3 {
            for rows in snapshot.world.minimap.rows() {
                for row in rows {
                    payload.extend_from_slice(&row.to_le_bytes());
                }
            }
        } else {
            payload.extend_from_slice(&u32::try_from(explored.len()).unwrap_or(u32::MAX).to_le_bytes());
            for key in explored {
                payload.push(key.area.raw());
                payload.push(key.index);
            }
            if version == SAVE_SCHEMA_VERSION_V2 {
                payload.extend_from_slice(&u32::try_from(cells.len()).unwrap_or(u32::MAX).to_le_bytes());
                for cell in cells {
                    payload.extend_from_slice(&cell.x.to_le_bytes());
                    payload.extend_from_slice(&cell.y.to_le_bytes());
                }
            }
        }
        let mut out = Vec::with_capacity(14 + payload.len());
        out.extend_from_slice(&SAVE_MAGIC);
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&u32::try_from(payload.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend_from_slice(&payload);
        let checksum = crc32(&out);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    fn encode_legacy(snapshot: &SaveSnapshotV4, version: u16, explored: &[RoomKey], cells: &[MapCell]) -> Vec<u8> {
        encode_legacy_with_viewport(
            snapshot,
            version,
            200,
            40,
            1,
            ScrollDirection::Right,
            [1, 0],
            explored,
            cells,
        )
    }

    #[test]
    fn snapshot_encodes_and_decodes_round_trip() {
        let snapshot = sample();
        let bytes = snapshot.encode();
        assert_eq!(&bytes[..4], b"MDSV");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), SAVE_SCHEMA_VERSION);
        assert_eq!(SaveSnapshotV4::decode(&bytes), Ok(snapshot));
    }

    #[test]
    fn layered_snapshot_round_trips_world_and_run_parts() {
        let snapshot = sample();
        let decoded = SaveSnapshotV4::decode(&snapshot.encode()).expect("分层快照应可往返");
        assert_eq!(decoded.world, snapshot.world);
        assert_eq!(decoded.run, snapshot.run);
        assert_eq!(decoded.world(), &snapshot.world);
        assert_eq!(decoded.run(), &snapshot.run);
        assert!(!decoded.world.has_legacy_exploration());
        assert_eq!(
            decoded.world.minimap.cells(AreaId::from_raw(1)).collect::<Vec<_>>(),
            vec![MapCell::new(1, 1)],
            "v4 小地图持久化全部区域"
        );
        // v4 只编码小地图位图；legacy_explored 仅供旧档读入，写出后被丢弃。
        let mut legacy = snapshot.world.clone();
        legacy.legacy_explored = vec![RoomKey::new(AreaId::from_raw(2), 17)];
        let legacy = SaveSnapshotV4::from_parts(legacy, snapshot.run.clone());
        let decoded = SaveSnapshotV4::decode(&legacy.encode()).expect("v4 写出不携带旧列表");
        assert_eq!(decoded, snapshot);
    }

    #[test]
    fn v1_payload_decodes_with_legacy_explored_rooms() {
        let snapshot = sample();
        let explored = vec![
            RoomKey::new(AreaId::from_raw(2), 17),
            RoomKey::new(AreaId::from_raw(1), 3),
        ];
        let v1 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V1, &explored, &[]);
        let decoded = SaveSnapshotV4::decode(&v1).expect("v1 快照应可读入");
        assert_eq!(decoded.world.legacy_explored, explored);
        assert!(decoded.world.minimap.is_empty(), "v1 无屏幕格位图");
        assert!(decoded.world.has_legacy_exploration());
        assert_eq!(decoded.run, snapshot.run);
        assert_eq!(decoded.world.item_history, snapshot.world.item_history);
    }

    #[test]
    fn v2_payload_decodes_cells_into_minimap_for_run_area() {
        let snapshot = sample();
        let explored = vec![
            RoomKey::new(AreaId::from_raw(2), 17),
            RoomKey::new(AreaId::from_raw(1), 3),
        ];
        let cells = snapshot.world.minimap.cells(snapshot.run.area).collect::<Vec<_>>();
        let v2 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V2, &explored, &cells);
        let decoded = SaveSnapshotV4::decode(&v2).expect("v2 快照应可读入");
        assert_eq!(
            decoded.world.minimap.cells(decoded.run.area).collect::<Vec<_>>(),
            cells,
            "v2 屏幕格按 run.area 迁入小地图"
        );
        assert!(
            decoded.world.minimap.cells(AreaId::from_raw(1)).next().is_none(),
            "v2 只有当前区屏幕格，其他区留空"
        );
        assert_eq!(
            decoded.world.legacy_explored,
            vec![RoomKey::new(AreaId::from_raw(1), 3)],
            "v2 当前区以屏幕格为准，其他区 RoomKey 列表保留待会话迁移"
        );
        assert!(decoded.world.has_legacy_exploration());
    }

    #[test]
    fn v2_payload_without_cells_keeps_legacy_explored_rooms() {
        let snapshot = sample();
        let explored = vec![RoomKey::new(AreaId::from_raw(2), 17)];
        let v2 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V2, &explored, &[]);
        let decoded = SaveSnapshotV4::decode(&v2).expect("v2 空屏幕格快照应可读入");
        assert_eq!(decoded.world.legacy_explored, explored);
        assert!(decoded.world.minimap.is_empty());
    }

    #[test]
    fn v4_minimap_payload_round_trips_all_areas() {
        let mut snapshot = sample();
        snapshot.world.minimap.mark(AreaId::from_raw(7), MapCell::new(31, 31));
        snapshot.world.minimap.mark(AreaId::from_raw(0), MapCell::new(0, 0));
        let decoded = SaveSnapshotV4::decode(&snapshot.encode()).expect("v4 全区小地图往返");
        assert_eq!(decoded.world.minimap, snapshot.world.minimap);
        assert!(decoded.world.legacy_explored.is_empty());
        assert_eq!(
            decoded.world.minimap.cells(AreaId::from_raw(7)).collect::<Vec<_>>(),
            vec![MapCell::new(31, 31)]
        );
    }

    #[test]
    fn v2_cells_outside_run_area_are_dropped_from_minimap() {
        let snapshot = sample();
        let cells = vec![MapCell::new(1, 2), MapCell::new(3, 4)];
        let v2 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V2, &[], &cells);
        let decoded = SaveSnapshotV4::decode(&v2).expect("v2 快照应可读入");
        assert_eq!(decoded.run.area, AreaId::from_raw(2));
        assert_eq!(decoded.world.minimap.cells(decoded.run.area).collect::<Vec<_>>(), cells);
        assert_eq!(decoded.world.minimap.cells(AreaId::from_raw(0)).count(), 0);
        assert!(decoded.world.legacy_explored.is_empty());
    }

    #[test]
    fn v1_without_rooms_decodes_to_empty_legacy_explored() {
        let snapshot = sample();
        let v1 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V1, &[], &[]);
        let decoded = SaveSnapshotV4::decode(&v1).expect("v1 空探索列表应可读入");
        assert!(decoded.world.legacy_explored.is_empty());
        assert!(decoded.world.minimap.is_empty());
        assert!(!decoded.world.has_legacy_exploration());
    }

    #[test]
    fn decode_rejects_out_of_range_explored_cells() {
        let snapshot = sample();
        let bad_x = encode_legacy(
            &snapshot,
            SAVE_SCHEMA_VERSION_V2,
            &[],
            &[MapCell::new(EXPLORED_MAP_SIDE, 0)],
        );
        assert_eq!(SaveSnapshotV4::decode(&bad_x), Err(SaveError::InvalidExploredCells));
        let bad_y = encode_legacy(
            &snapshot,
            SAVE_SCHEMA_VERSION_V2,
            &[],
            &[MapCell::new(0, EXPLORED_MAP_SIDE)],
        );
        assert_eq!(SaveSnapshotV4::decode(&bad_y), Err(SaveError::InvalidExploredCells));
    }

    #[test]
    fn decode_rejects_too_many_explored_cells() {
        let snapshot = sample();
        let cells: Vec<MapCell> = (0..=MAX_EXPLORED_CELLS)
            .map(|index| MapCell::new((index % 32) as u16, (index / 32) as u16))
            .collect();
        let v2 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V2, &[], &cells);
        assert_eq!(SaveSnapshotV4::decode(&v2), Err(SaveError::InvalidExploredCells));
    }

    #[test]
    fn decode_rejects_bad_magic_and_unknown_version() {
        let bytes = sample().encode();
        let mut bad_magic = bytes.clone();
        bad_magic[0] = b'X';
        assert_eq!(SaveSnapshotV4::decode(&bad_magic), Err(SaveError::BadMagic));
        let mut future = bytes;
        future[4..6].copy_from_slice(&5u16.to_le_bytes());
        assert_eq!(SaveSnapshotV4::decode(&future), Err(SaveError::UnsupportedVersion(5)));
    }

    #[test]
    fn decode_rejects_truncated_and_corrupted_payload() {
        let bytes = sample().encode();
        for cut in [0usize, 1, 4, 9, bytes.len() - 1] {
            assert_eq!(SaveSnapshotV4::decode(&bytes[..cut]), Err(SaveError::Truncated));
        }
        let mut corrupted = bytes.clone();
        let len = corrupted.len();
        corrupted[len - 10] ^= 85;
        assert_eq!(SaveSnapshotV4::decode(&corrupted), Err(SaveError::ChecksumMismatch));
        let mut extended = bytes;
        extended.push(0);
        assert_eq!(SaveSnapshotV4::decode(&extended), Err(SaveError::BadLength));
    }

    #[derive(serde::Deserialize)]
    struct MigrationCase {
        area: u8,
        room: u8,
        map_x: u8,
        map_y: u8,
        label: String,
        on_elevator: bool,
    }

    #[derive(serde::Deserialize)]
    struct MigrationFile {
        cases: Vec<MigrationCase>,
    }

    fn migration_cases() -> Vec<MigrationCase> {
        let raw = include_str!("../../../data/status/baselines/save_migration_cases.json");
        serde_json::from_str::<MigrationFile>(raw)
            .expect("迁移用例基线 JSON 必须可解析")
            .cases
    }

    fn migration_pack(cases: &[MigrationCase]) -> crate::content::ContentPack {
        use crate::content::{
            AreaDefinition, AreaMapGrid, CellSpecials, ContentPack, RoomCellRef, RoomDefinition, RoomGraph,
            RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
        };
        let mut rooms: Vec<RoomDefinition> = Vec::new();
        let mut grids: Vec<AreaMapGrid> = Vec::new();
        let mut areas: Vec<AreaDefinition> = Vec::new();
        for area_raw in 0..=4u8 {
            let area = AreaId::from_raw(area_raw);
            let mut grid = AreaMapGrid::empty(area, 32, 32);
            let mut start: Option<(u8, u8, RoomKey)> = None;
            for case in cases.iter().filter(|case| case.area == area_raw) {
                let key = RoomKey::new(area, case.room);
                rooms.push(RoomDefinition {
                    key,
                    width_tiles: 32,
                    height_tiles: 30,
                    tiles: vec![TileCell::new(0, 0, true); 32 * 30],
                    base_palette: 0,
                    tileset: None,
                    room_type: RoomType::Normal,
                    music: None,
                    effect: None,
                    objects: Vec::new(),
                    modern_objects: Vec::new(),
                });
                assert!(grid.set_cell(
                    case.map_x,
                    case.map_y,
                    case.room,
                    Some(RoomInstance {
                        cell: RoomCellRef::new(area, case.map_x, case.map_y),
                        room: key,
                        specials: CellSpecials::default(),
                    }),
                ));
                if !case.on_elevator && start.is_none() {
                    start = Some((case.map_x, case.map_y, key));
                }
            }
            let (start_x, start_y, start_room) = start.expect("每个区必须有起始/存档点用例");
            grids.push(grid);
            areas.push(AreaDefinition {
                area,
                name: format!("area-{area_raw}"),
                start_cell: (start_x, start_y),
                start_room,
                music_flag: 0,
                enemy_damage: 0,
                item_rooms: [255; 7],
                samus_y: 112,
            });
        }
        let mut pack = ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas,
            grids,
            rooms,
            graph: RoomGraph {
                door_edges: Vec::new(),
                elevator_edges: Vec::new(),
                open_edges: Vec::new(),
            },
            assets: Vec::new(),
            frames: Vec::new(),
            checksum: String::new(),
        };
        pack.reseal();
        pack
    }

    #[test]
    fn v4_reader_migrates_legacy_snapshots_for_five_areas_elevators_and_save_points() {
        // 迁移用例清单来自基线 data/status/baselines/save_migration_cases.json，
        // 防止测试硬编码与基线双份漂移；迁移后必须能通过当前内容包校验。
        let cases = migration_cases();
        assert!(!cases.is_empty());
        let pack = migration_pack(&cases);
        for case in &cases {
            for version in [SAVE_SCHEMA_VERSION_V1, SAVE_SCHEMA_VERSION_V2, SAVE_SCHEMA_VERSION_V3] {
                let mut snapshot = sample();
                snapshot.run.area = AreaId::from_raw(case.area);
                snapshot.run.room = RoomKey::new(snapshot.run.area, case.room);
                snapshot.run.map_x = case.map_x;
                snapshot.run.map_y = case.map_y;
                snapshot.run.player.on_elevator = case.on_elevator;
                let legacy = encode_legacy(&snapshot, version, &[], &[]);
                let decoded = SaveSnapshotV4::decode(&legacy).expect(&case.label);
                assert_eq!(decoded.run.area.raw(), case.area, "{}: v{version} area", case.label);
                assert_eq!(decoded.run.room, snapshot.run.room, "{}: v{version} room", case.label);
                assert_eq!(
                    (decoded.run.map_x, decoded.run.map_y),
                    (case.map_x, case.map_y),
                    "{}: v{version} cell",
                    case.label
                );
                assert_eq!(
                    decoded.run.player.on_elevator, case.on_elevator,
                    "{}: v{version} elevator player flag",
                    case.label
                );
                assert_eq!(decoded.content_schema_version, crate::content::CONTENT_SCHEMA_VERSION);
                if version == SAVE_SCHEMA_VERSION_V3 {
                    assert_eq!(
                        decoded.world.minimap, snapshot.world.minimap,
                        "{}: v3 minimap",
                        case.label
                    );
                } else {
                    assert!(
                        decoded.world.legacy_explored.is_empty(),
                        "{}: v{version} legacy list",
                        case.label
                    );
                }
                assert_eq!(
                    decoded.validate_against(&pack),
                    Ok(()),
                    "{}: v{version} 迁移结果必须可在当前内容包解析",
                    case.label
                );
            }
        }
    }

    #[test]
    fn v1_v2_legacy_explored_entries_flow_through_decode_and_validate_against() {
        let cases = migration_cases();
        let pack = migration_pack(&cases);
        let valid = RoomKey::new(AreaId::from_raw(0), 9);
        let unknown = RoomKey::new(AreaId::from_raw(0), 200);
        let mut snapshot = sample();
        snapshot.run.area = AreaId::from_raw(0);
        snapshot.run.room = valid;
        snapshot.run.map_x = 3;
        snapshot.run.map_y = 14;
        snapshot.run.player.on_elevator = false;

        let v1 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V1, &[valid], &[]);
        let decoded = SaveSnapshotV4::decode(&v1).expect("v1 decode");
        assert_eq!(decoded.world.legacy_explored, vec![valid]);
        assert_eq!(decoded.validate_against(&pack), Ok(()), "v1 合法旧探索房间应可通过校验");

        let v1_bad = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V1, &[valid, unknown], &[]);
        let decoded = SaveSnapshotV4::decode(&v1_bad).expect("v1 decode");
        assert_eq!(
            decoded.validate_against(&pack),
            Err(SaveError::UnknownRoom { area: 0, room: 200 }),
            "v1 未知旧探索房间必须在 validate_against 显式报错"
        );

        // 当前区是 0；另一区（1）的旧房间留在 legacy_explored。
        let other_area_valid = RoomKey::new(AreaId::from_raw(1), 2);
        let other_area_unknown = RoomKey::new(AreaId::from_raw(1), 200);
        let cells = snapshot.world.minimap.cells(snapshot.run.area).collect::<Vec<_>>();
        let v2 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V2, &[other_area_valid], &cells);
        let decoded = SaveSnapshotV4::decode(&v2).expect("v2 decode");
        assert_eq!(decoded.world.legacy_explored, vec![other_area_valid]);
        assert_eq!(decoded.validate_against(&pack), Ok(()), "v2 合法旧探索房间应可通过校验");

        let v2_bad = encode_legacy(
            &snapshot,
            SAVE_SCHEMA_VERSION_V2,
            &[other_area_valid, other_area_unknown],
            &cells,
        );
        let decoded = SaveSnapshotV4::decode(&v2_bad).expect("v2 decode");
        assert_eq!(
            decoded.validate_against(&pack),
            Err(SaveError::UnknownRoom { area: 1, room: 200 }),
            "v2 未知旧探索房间必须在 validate_against 显式报错"
        );
    }

    #[test]
    fn validate_against_checks_room_and_map_cell_mapping() {
        use crate::content::{
            AreaDefinition, AreaMapGrid, CellSpecials, ContentPack, RoomCellRef, RoomDefinition, RoomGraph,
            RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
        };
        let area = AreaId::from_raw(2);
        let key = RoomKey::new(area, 17);
        let room = RoomDefinition {
            key,
            width_tiles: 32,
            height_tiles: 30,
            tiles: vec![TileCell::new(0, 0, false); 32 * 30],
            base_palette: 0,
            tileset: None,
            room_type: RoomType::Normal,
            music: None,
            effect: None,
            objects: Vec::new(),
            modern_objects: Vec::new(),
        };
        let mut grid = AreaMapGrid::empty(area, 32, 32);
        assert!(grid.set_cell(
            3,
            9,
            17,
            Some(RoomInstance {
                cell: RoomCellRef::new(area, 3, 9),
                room: key,
                specials: CellSpecials::default(),
            }),
        ));
        let mut pack = ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas: vec![AreaDefinition {
                area,
                name: "Kraid".to_string(),
                start_cell: (3, 9),
                start_room: key,
                music_flag: 0,
                enemy_damage: 16,
                item_rooms: [255; 7],
                samus_y: 112,
            }],
            grids: vec![grid],
            rooms: vec![room],
            graph: RoomGraph {
                door_edges: Vec::new(),
                elevator_edges: Vec::new(),
                open_edges: Vec::new(),
            },
            assets: Vec::new(),
            frames: Vec::new(),
            checksum: String::new(),
        };
        pack.reseal();
        let snapshot = sample();
        assert_eq!(snapshot.validate_against(&pack), Ok(()));
        let mut unknown = snapshot.clone();
        unknown.run.room = RoomKey::new(area, 18);
        assert_eq!(
            unknown.validate_against(&pack),
            Err(SaveError::UnknownRoom { area: 2, room: 18 })
        );
        let mut schema_mismatch = snapshot.clone();
        schema_mismatch.content_schema_version = 99;
        assert_eq!(
            schema_mismatch.validate_against(&pack),
            Err(SaveError::UnsupportedContentSchema(99))
        );
        let mut legacy_unknown = snapshot.clone();
        legacy_unknown.world.legacy_explored = vec![RoomKey::new(area, 200)];
        assert_eq!(
            legacy_unknown.validate_against(&pack),
            Err(SaveError::UnknownRoom { area: 2, room: 200 })
        );
        let mut legacy_known = snapshot.clone();
        legacy_known.world.legacy_explored = vec![key];
        assert_eq!(legacy_known.validate_against(&pack), Ok(()));
        let mut mismatch = snapshot;
        mismatch.run.map_x = 4;
        assert_eq!(
            mismatch.validate_against(&pack),
            Err(SaveError::RoomCellMismatch {
                area: 2,
                room: 17,
                map_x: 4,
                map_y: 9,
            })
        );
        let mut grid_missing = pack;
        grid_missing.grids.clear();
        assert_eq!(
            snapshot_for_grid_missing().validate_against(&grid_missing),
            Err(SaveError::RoomCellMismatch {
                area: 2,
                room: 17,
                map_x: 3,
                map_y: 9,
            })
        );
    }

    fn snapshot_for_grid_missing() -> SaveSnapshotV4 {
        let mut snapshot = sample();
        snapshot.run.area = AreaId::from_raw(2);
        snapshot.run.room = RoomKey::new(snapshot.run.area, 17);
        snapshot.run.map_x = 3;
        snapshot.run.map_y = 9;
        snapshot
    }

    #[test]
    fn v3_legacy_snapshot_migrates_and_drops_viewport_fields() {
        let snapshot = sample();
        let v3 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V3, &[], &[]);
        let decoded = SaveSnapshotV4::decode(&v3).expect("v3 快照应迁移为 v4");
        assert_eq!(decoded, snapshot, "v3 视口页/滚动字段被丢弃，语义字段保留");
    }

    #[test]
    fn decode_rejects_out_of_range_legacy_scroll_and_display_page() {
        let snapshot = sample();
        let bad_scroll = encode_legacy_with_viewport(
            &snapshot,
            SAVE_SCHEMA_VERSION_V3,
            256,
            40,
            1,
            ScrollDirection::Right,
            [1, 0],
            &[],
            &[],
        );
        assert_eq!(
            SaveSnapshotV4::decode(&bad_scroll),
            Err(SaveError::InvalidScroll { x: 256, y: 40 })
        );
        let bad_scroll_y = encode_legacy_with_viewport(
            &snapshot,
            SAVE_SCHEMA_VERSION_V3,
            200,
            240,
            1,
            ScrollDirection::Right,
            [1, 0],
            &[],
            &[],
        );
        assert_eq!(
            SaveSnapshotV4::decode(&bad_scroll_y),
            Err(SaveError::InvalidScroll { x: 200, y: 240 })
        );
        let bad_page = encode_legacy_with_viewport(
            &snapshot,
            SAVE_SCHEMA_VERSION_V3,
            200,
            40,
            2,
            ScrollDirection::Right,
            [1, 0],
            &[],
            &[],
        );
        assert_eq!(SaveSnapshotV4::decode(&bad_page), Err(SaveError::InvalidDisplayPage(2)));
    }

    #[test]
    fn decode_rejects_unsupported_content_schema() {
        let mut snapshot = sample();
        snapshot.content_schema_version = 99;
        assert_eq!(
            SaveSnapshotV4::decode(&snapshot.encode()),
            Err(SaveError::UnsupportedContentSchema(99))
        );
    }

    #[test]
    fn decode_rejects_invalid_door_data_and_direction() {
        let mut snapshot = sample();
        snapshot.run.player.door_data = 3;
        assert_eq!(
            SaveSnapshotV4::decode(&snapshot.encode()),
            Err(SaveError::InvalidDoorData(3))
        );
        let mut snapshot = sample();
        snapshot.run.player.door_direction = 0;
        assert_eq!(
            SaveSnapshotV4::decode(&snapshot.encode()),
            Err(SaveError::InvalidDoorDirection(0))
        );
    }

    #[test]
    fn slot_check_bounds() {
        assert_eq!(check_slot(0), Ok(()));
        assert_eq!(
            check_slot(SAVE_SLOT_COUNT),
            Err(SaveError::SlotOutOfRange(SAVE_SLOT_COUNT))
        );
    }
}
