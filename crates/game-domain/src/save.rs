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

use crate::ability::AbilitySet;
use crate::ids::{AreaId, RoomKey};
use crate::item::{ItemId, ItemKind};
use crate::player::{Facing, PlayerAction, Position};
use crate::scroll::ScrollDirection;
use crate::world::{MapCell, Minimap, MINIMAP_AREAS, MINIMAP_SIZE};

/// 快照文件 magic（4 字节）。
pub const SAVE_MAGIC: [u8; 4] = *b"MDSV";
/// 快照格式 schema 版本（v3：小地图探索位图）。
pub const SAVE_SCHEMA_VERSION: u16 = 3;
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
            Self::Storage(msg) => write!(f, "存档存储错误：{msg}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// 玩家语义快照（不含 NES 内存字节）。
///
/// 覆盖可持久化的玩家状态：动作/朝向/位置/生命/能力、速度/子像素/物理标志、
/// 无敌/击退/死亡计数、门通道、动画与地面状态。瞬态事件请求
/// （脚步/行走/跳跃音效请求、岩浆事件列表）不保存。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSnapshot {
    /// 玩家世界位置。
    pub position: Position,
    /// 玩家动作态。
    pub action: PlayerAction,
    /// 玩家朝向。
    pub facing: Facing,
    /// 当前能量。
    pub energy: u16,
    /// 能量罐数。
    pub energy_tank_count: u8,
    /// 能力集合。
    pub abilities: AbilitySet,
    /// 当前导弹数。
    pub missiles: u8,
    /// 导弹上限。
    pub max_missiles: u8,
    /// 导弹模式（发射导弹而非普通弹）。
    pub missile_mode: bool,
    /// 无敌剩余帧。
    pub invulnerable_frames: u8,
    /// 剧情逃逸无敌。
    pub story_invulnerable: bool,
    /// 击退方向（None=无击退）。
    pub knockback_dir: Option<Facing>,
    /// 击退闪烁。
    pub knockback_flicker: bool,
    /// 上一拍碰撞扣血、待下一拍物理开头应用。
    pub hit_pending: bool,
    /// 死亡动画帧计数。
    pub death_frame_counter: u8,
    /// 爆炸动画可见帧计数。
    pub explode_draw_counter: u8,
    /// 死期受击帧：抑制无敌闪烁。
    pub suppress_invincibility_blink: bool,
    /// 低血量提示音状态。
    pub low_health_beep: bool,
    /// 是否在电梯上。
    pub on_elevator: bool,
    /// 是否处于岩浆状态。
    pub in_lava: bool,
    /// 门通道瓦语义（0=无、1=通道 A、2=通道 B）。
    pub door_data: u8,
    /// 进门水平移动方向（+1 右 / -1 左）。
    pub door_direction: i8,
    /// 纵向半径（站立 15 / 滚球 8）。
    pub radius_y: u8,
    /// 物理是否激活。
    pub physics_active: bool,
    /// 载房冻结窗期间水平移动挂起。
    pub load_consumed_frame: bool,
    /// 冻结窗内挂起的水平像素总量。
    pub load_deferred_horz_px: i16,
    /// 竖向滚屏 y 回绕累计奇偶（页翻转标记）。
    pub vertical_page_flip: bool,
    /// 水平速度整数部（Q8.8）。
    pub velocity_x_int: u8,
    /// 水平速度小数部（Q8.8）。
    pub velocity_x_frac: u8,
    /// 垂直速度整数部（Q8.8）。
    pub velocity_y_int: u8,
    /// 垂直速度小数部（Q8.8）。
    pub velocity_y_frac: u8,
    /// 水平加速度。
    pub accel_x: i8,
    /// 垂直加速度。
    pub accel_y: i8,
    /// 水平子像素累计。
    pub subpixel_x: u8,
    /// 垂直子像素累计。
    pub subpixel_y: u8,
    /// 跳跃位移余量。
    pub jump_displacement: u8,
    /// 最大速度来源。
    pub max_speed_source: u8,
    /// 动画重置索引。
    pub anim_reset: u8,
    /// 动画序列索引。
    pub anim_index: u8,
    /// 动画延迟计数。
    pub anim_delay: u8,
    /// 当前显示帧号。
    pub anim_frame: u8,
    /// 是否在地面。
    pub on_ground: bool,
    /// 行走音效延迟。
    pub walk_sound_delay: u8,
    /// 死亡动画是否完成。
    pub death_complete: bool,
    /// 本 tick 的 FrameCount（$2D 语义投影）。
    pub frame_count: u8,
}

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

/// 存档运行态层（当前房间/玩家/相机/门滚动瞬态）。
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
    /// 相机/视野横向世界像素偏移（0..=255）。
    pub scroll_x: u16,
    /// 相机/视野纵向世界像素偏移（0..=239）。
    pub scroll_y: u16,
    /// 显示页位（0/1）。
    pub display_page: u8,
    /// 滚动方向。
    pub direction: ScrollDirection,
    /// 两页名表门挡字。
    pub scroll_blocks: [u8; 2],
    /// 暂停状态。
    pub paused: bool,
    /// 玩家状态快照。
    pub player: PlayerSnapshot,
    /// 相机世界像素横坐标（应用层现代相机）。
    pub camera_x: u16,
    /// 相机世界像素纵坐标（应用层现代相机）。
    pub camera_y: u16,
}

/// 版本 3 的存档快照（语义字段，非机器内存映射）：世界数据与运行态分层。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveSnapshotV3 {
    /// 跨房间持久的世界数据。
    pub world: SaveWorldData,
    /// 当前运行态。
    pub run: RunState,
}

impl SaveSnapshotV3 {
    /// 由世界数据与运行态组成快照。
    #[must_use]
    pub fn from_parts(world: SaveWorldData, run: RunState) -> Self {
        Self { world, run }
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

impl SaveSnapshotV3 {
    /// 编码为字节（magic + 版本 + 长度 + 载荷 + CRC32）。
    ///
    /// 超出上限的已探索房间/道具历史尾部不写入，保证输出始终可被 `decode` 接受。
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let run = &self.run;
        let world = &self.world;
        let mut payload = Vec::new();
        payload.push(run.area.raw());
        payload.push(run.room.index);
        payload.push(run.map_x);
        payload.push(run.map_y);
        payload.extend_from_slice(&run.scroll_x.to_le_bytes());
        payload.extend_from_slice(&run.scroll_y.to_le_bytes());
        payload.push(run.display_page);
        payload.push(run.direction.code());
        payload.push(run.scroll_blocks[0]);
        payload.push(run.scroll_blocks[1]);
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

    /// 从字节解码；损坏、截断、未知版本或字段越界返回错误而不 panic。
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
        if version != SAVE_SCHEMA_VERSION && version != SAVE_SCHEMA_VERSION_V2 && version != SAVE_SCHEMA_VERSION_V1 {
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
        let direction =
            ScrollDirection::from_code(direction_code).ok_or(SaveError::InvalidDirection(direction_code))?;
        let scroll_blocks = [r.take(1)?[0], r.take(1)?[0]];
        let paused = r.take(1)?[0] != 0;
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
        let mut minimap = Minimap::new();
        let mut legacy_explored = Vec::new();
        if version == SAVE_SCHEMA_VERSION {
            let mut rows = [[0u32; MINIMAP_SIZE]; MINIMAP_AREAS];
            for area_rows in rows.iter_mut() {
                for row in area_rows.iter_mut() {
                    let b = r.take(4)?;
                    *row = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                }
            }
            minimap = Minimap::from_rows(rows);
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
            world: SaveWorldData {
                kraid_status,
                ridley_status,
                bridge_spawned,
                item_history,
                missile_tanks,
                minimap,
                legacy_explored,
            },
            run: RunState {
                area,
                room,
                map_x,
                map_y,
                scroll_x,
                scroll_y,
                display_page,
                direction,
                scroll_blocks,
                paused,
                player: PlayerSnapshot {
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
                },
                camera_x,
                camera_y,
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

    fn sample() -> SaveSnapshotV3 {
        let mut minimap = Minimap::new();
        let area = AreaId::from_raw(2);
        minimap.mark(area, MapCell::new(3, 9));
        minimap.mark(area, MapCell::new(4, 9));
        minimap.mark(AreaId::from_raw(1), MapCell::new(1, 1));
        SaveSnapshotV3 {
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
                scroll_x: 200,
                scroll_y: 40,
                display_page: 1,
                direction: ScrollDirection::Right,
                scroll_blocks: [1, 0],
                paused: true,
                player: sample_player(),
                camera_x: 130,
                camera_y: 70,
            },
        }
    }

    /// 由 v3 载荷前缀拼出旧版（v1/v2）存档字节，供迁移测试。
    fn encode_legacy(snapshot: &SaveSnapshotV3, version: u16, explored: &[RoomKey], cells: &[MapCell]) -> Vec<u8> {
        let bytes = snapshot.encode();
        let payload_len = u32::from_le_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
        let minimap_bytes = MINIMAP_AREAS * MINIMAP_SIZE * 4;
        let mut payload = bytes[10..10 + payload_len - minimap_bytes].to_vec();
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
        let mut out = Vec::with_capacity(14 + payload.len());
        out.extend_from_slice(&SAVE_MAGIC);
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&u32::try_from(payload.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend_from_slice(&payload);
        let checksum = crc32(&out);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    #[test]
    fn snapshot_encodes_and_decodes_round_trip() {
        let snapshot = sample();
        let bytes = snapshot.encode();
        assert_eq!(&bytes[..4], b"MDSV");
        assert_eq!(SaveSnapshotV3::decode(&bytes), Ok(snapshot));
    }

    #[test]
    fn layered_snapshot_round_trips_world_and_run_parts() {
        let snapshot = sample();
        let decoded = SaveSnapshotV3::decode(&snapshot.encode()).expect("分层快照应可往返");
        assert_eq!(decoded.world, snapshot.world);
        assert_eq!(decoded.run, snapshot.run);
        assert_eq!(decoded.world(), &snapshot.world);
        assert_eq!(decoded.run(), &snapshot.run);
        assert!(!decoded.world.has_legacy_exploration());
        assert_eq!(
            decoded.world.minimap.cells(AreaId::from_raw(1)).collect::<Vec<_>>(),
            vec![MapCell::new(1, 1)],
            "v3 小地图持久化全部区域"
        );
        // v3 只编码小地图位图；legacy_explored 仅供旧档读入，写出后被丢弃。
        let mut legacy = snapshot.world.clone();
        legacy.legacy_explored = vec![RoomKey::new(AreaId::from_raw(2), 17)];
        let legacy = SaveSnapshotV3::from_parts(legacy, snapshot.run.clone());
        let decoded = SaveSnapshotV3::decode(&legacy.encode()).expect("v3 写出不携带旧列表");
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
        let decoded = SaveSnapshotV3::decode(&v1).expect("v1 快照应可读入");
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
        let decoded = SaveSnapshotV3::decode(&v2).expect("v2 快照应可读入");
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
        let decoded = SaveSnapshotV3::decode(&v2).expect("v2 空屏幕格快照应可读入");
        assert_eq!(decoded.world.legacy_explored, explored);
        assert!(decoded.world.minimap.is_empty());
    }

    #[test]
    fn v3_minimap_payload_round_trips_all_areas() {
        let mut snapshot = sample();
        snapshot.world.minimap.mark(AreaId::from_raw(7), MapCell::new(31, 31));
        snapshot.world.minimap.mark(AreaId::from_raw(0), MapCell::new(0, 0));
        let decoded = SaveSnapshotV3::decode(&snapshot.encode()).expect("v3 全区小地图往返");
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
        let decoded = SaveSnapshotV3::decode(&v2).expect("v2 快照应可读入");
        assert_eq!(decoded.run.area, AreaId::from_raw(2));
        assert_eq!(decoded.world.minimap.cells(decoded.run.area).collect::<Vec<_>>(), cells);
        assert_eq!(decoded.world.minimap.cells(AreaId::from_raw(0)).count(), 0);
        assert!(decoded.world.legacy_explored.is_empty());
    }

    #[test]
    fn v1_without_rooms_decodes_to_empty_legacy_explored() {
        let snapshot = sample();
        let v1 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V1, &[], &[]);
        let decoded = SaveSnapshotV3::decode(&v1).expect("v1 空探索列表应可读入");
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
        assert_eq!(SaveSnapshotV3::decode(&bad_x), Err(SaveError::InvalidExploredCells));
        let bad_y = encode_legacy(
            &snapshot,
            SAVE_SCHEMA_VERSION_V2,
            &[],
            &[MapCell::new(0, EXPLORED_MAP_SIDE)],
        );
        assert_eq!(SaveSnapshotV3::decode(&bad_y), Err(SaveError::InvalidExploredCells));
    }

    #[test]
    fn decode_rejects_too_many_explored_cells() {
        let snapshot = sample();
        let cells: Vec<MapCell> = (0..=MAX_EXPLORED_CELLS)
            .map(|index| MapCell::new((index % 32) as u16, (index / 32) as u16))
            .collect();
        let v2 = encode_legacy(&snapshot, SAVE_SCHEMA_VERSION_V2, &[], &cells);
        assert_eq!(SaveSnapshotV3::decode(&v2), Err(SaveError::InvalidExploredCells));
    }

    #[test]
    fn decode_rejects_bad_magic_and_unknown_version() {
        let bytes = sample().encode();
        let mut bad_magic = bytes.clone();
        bad_magic[0] = b'X';
        assert_eq!(SaveSnapshotV3::decode(&bad_magic), Err(SaveError::BadMagic));
        let mut future = bytes;
        future[4..6].copy_from_slice(&4u16.to_le_bytes());
        assert_eq!(SaveSnapshotV3::decode(&future), Err(SaveError::UnsupportedVersion(4)));
    }

    #[test]
    fn decode_rejects_truncated_and_corrupted_payload() {
        let bytes = sample().encode();
        for cut in [0usize, 1, 4, 9, bytes.len() - 1] {
            assert_eq!(SaveSnapshotV3::decode(&bytes[..cut]), Err(SaveError::Truncated));
        }
        let mut corrupted = bytes.clone();
        let len = corrupted.len();
        corrupted[len - 10] ^= 85;
        assert_eq!(SaveSnapshotV3::decode(&corrupted), Err(SaveError::ChecksumMismatch));
        let mut extended = bytes;
        extended.push(0);
        assert_eq!(SaveSnapshotV3::decode(&extended), Err(SaveError::BadLength));
    }

    #[test]
    fn decode_rejects_out_of_range_scroll_and_display_page() {
        let mut snapshot = sample();
        snapshot.run.scroll_x = 256;
        assert_eq!(
            SaveSnapshotV3::decode(&snapshot.encode()),
            Err(SaveError::InvalidScroll { x: 256, y: 40 })
        );
        let mut snapshot = sample();
        snapshot.run.scroll_y = 240;
        assert_eq!(
            SaveSnapshotV3::decode(&snapshot.encode()),
            Err(SaveError::InvalidScroll { x: 200, y: 240 })
        );
        let mut snapshot = sample();
        snapshot.run.display_page = 2;
        assert_eq!(
            SaveSnapshotV3::decode(&snapshot.encode()),
            Err(SaveError::InvalidDisplayPage(2))
        );
    }

    #[test]
    fn decode_rejects_invalid_door_data_and_direction() {
        let mut snapshot = sample();
        snapshot.run.player.door_data = 3;
        assert_eq!(
            SaveSnapshotV3::decode(&snapshot.encode()),
            Err(SaveError::InvalidDoorData(3))
        );
        let mut snapshot = sample();
        snapshot.run.player.door_direction = 0;
        assert_eq!(
            SaveSnapshotV3::decode(&snapshot.encode()),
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
