//! MZM 对齐的房间内容格式（Task 2：规范类型与查询/投影；尚未接入运行时）。
//!
//! 规范（canonical）单位：房间几何为 8×8 tile 网格，对象位置为像素坐标，
//! 地图格为 32×32 网格的 `(map_x, map_y)`。16×16 block 视图（`BlockCell`）由
//! 2×2 tile 派生，不作独立真源。房间身份复用现有 `RoomKey`（`AreaId` + 房号），
//! 地图格实例身份为 `RoomCellRef`（area + 地图格）。
//!
//! 本模块为纯值对象/查询/投影，不读 ROM、不依赖 `game-data`、不改运行时行为。

use std::collections::{BTreeMap, BTreeSet};

use crate::{AreaId, DoorKind, DoorSide, ElevatorDestination, ItemKind, MusicId, RoomKey, ScrollDirection, StatueKind};

/// 内容包 schema 版本。
pub const CONTENT_SCHEMA_VERSION: u32 = 2;
/// 地图网格默认列数（NES 内容与 MZM 地图均为 32 列屏幕格）。
pub const MAP_GRID_WIDTH: u8 = 32;
/// 地图网格默认行数。
pub const MAP_GRID_HEIGHT: u8 = 32;
/// 门在房间内的固定像素纵坐标（`$68`）。
pub const DOOR_PIXEL_Y: i32 = 104;
/// 左门固定像素横坐标（`$10`）。
pub const DOOR_LEFT_PIXEL_X: i32 = 16;
/// 右门固定像素横坐标（`$F0`）。
pub const DOOR_RIGHT_PIXEL_X: i32 = 240;

/// 规范 8×8 tile 单元。
///
/// `passable` 保留迁移期旧 `tile_passable` 的逐 tile 值（转换器派生），
/// 运行时直接读取此字段而不是 tile id 魔法数；`collision_type`/`behavior_type`
/// 为 NES 迁移期的 `None`（authored 字段）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileCell {
    /// tile 索引（NES 迁移中保持原 u16 值，不重编号）。
    pub tile_id: u16,
    /// tile 的调色板行。
    pub palette: u8,
    /// 该 8×8 tile 是否可通行（canonical 字段，逐 tile 保留）。
    pub passable: bool,
    /// 可选碰撞类型（authored；NES 迁移为 `None`）。
    pub collision_type: Option<u8>,
    /// 可选行为类型（authored；NES 迁移为 `None`）。
    pub behavior_type: Option<u8>,
}

impl TileCell {
    /// 构造一个只有 NES 迁移字段的 tile 单元。
    #[must_use]
    pub const fn new(tile_id: u16, palette: u8, passable: bool) -> Self {
        Self {
            tile_id,
            palette,
            passable,
            collision_type: None,
            behavior_type: None,
        }
    }
}

/// 16×16 block 派生视图。
///
/// `passable_submask` 的 bit0..bit3 依次对应 2×2 tile 的左上、右上、左下、右下。
/// 房间宽/高为奇数时缺失的 tile 视为不可通行且使类型聚合失败。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockCell {
    /// 2×2 子 tile 的可通行掩码（bit0 左上、bit1 右上、bit2 左下、bit3 右下）。
    pub passable_submask: u8,
    /// 4 个 tile 的 `collision_type` 一致时为该值，否则为 `None`。
    pub collision_type: Option<u8>,
    /// 4 个 tile 的 `behavior_type` 一致时为该值，否则为 `None`。
    pub behavior_type: Option<u8>,
}

/// 地图格实例身份：区域 + 地图格坐标。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoomCellRef {
    /// 所属区域。
    pub area: AreaId,
    /// 地图格横坐标。
    pub map_x: u8,
    /// 地图格纵坐标。
    pub map_y: u8,
}

impl RoomCellRef {
    /// 构造地图格实例引用。
    #[must_use]
    pub const fn new(area: AreaId, map_x: u8, map_y: u8) -> Self {
        Self { area, map_x, map_y }
    }
}

/// 房间类型（NES 无该字段，由 AreaHeader/特项表/门/雕像等来源派生或 authored）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoomType {
    /// 普通房间。
    Normal,
    /// 区域起始房。
    Start,
    /// 电梯房。
    Elevator,
    /// Boss 房。
    Boss,
    /// 存档房。
    Save,
    /// 地图房。
    Map,
}

/// 房间流对象段中的敌人记录（canonical 像素坐标）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnemySpawn {
    /// 目标槽号（b0 高 4 位）。
    pub slot: u8,
    /// 敌型（b1 低 6 位）。
    pub enemy_type: u8,
    /// 特殊属性覆盖（b1 高 2 位）。
    pub special_attributes: u8,
    /// 像素横坐标。
    pub pixel_x: i32,
    /// 像素纵坐标。
    pub pixel_y: i32,
}

/// 房间流对象段中的管道虫重生点（canonical 像素坐标）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PipeBugHoleSpawn {
    /// 目标敌槽字节偏移。
    pub enemy_slot: u8,
    /// 待生成敌型。
    pub enemy_type: u8,
    /// 像素横坐标。
    pub pixel_x: i32,
    /// 像素纵坐标。
    pub pixel_y: i32,
}

/// 房间流对象段中的雕像记录（无坐标，出现即两座像）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatueSpawn {
    /// 雕像类型。
    #[serde(rename = "statue")]
    pub kind: StatueKind,
}

/// 门模板（房间流对象段或特项表类型 9）。
///
/// 位置固定：左门 `x=$10`、右门 `x=$F0`、`y=$68`；不含目标房间（由地图格与滚屏语义解析）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DoorTemplate {
    /// 门在房间哪侧。
    pub side: DoorSide,
    /// 门锁型。
    pub lock_kind: DoorKind,
    /// 像素横坐标（Left=16、Right=240）。
    pub pixel_x: i32,
    /// 像素纵坐标（固定 104）。
    pub pixel_y: i32,
    /// 在所属记录序列中的下标（对象段或特项表）。
    pub raw_record_index: u32,
}

/// 房间定义中的对象记录（保持房间流出现顺序）。
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomObject {
    /// 敌人实体。
    Enemy(EnemySpawn),
    /// 管道虫重生点。
    PipeBugHole(PipeBugHoleSpawn),
    /// 雕像。
    Statue(StatueSpawn),
    /// 房间流对象段门模板。
    Door(DoorTemplate),
}

/// 现代交互对象（schema v2；不进入传统对象段）。
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModernObject {
    /// 存档站。
    SaveStation {
        /// 像素横坐标。
        pixel_x: i32,
        /// 像素纵坐标。
        pixel_y: i32,
    },
    /// 地图站。
    MapStation {
        /// 像素横坐标。
        pixel_x: i32,
        /// 像素纵坐标。
        pixel_y: i32,
    },
}

/// 当前地图格上的 PowerUp 特项。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PowerUpSpawn {
    /// 道具类型。
    pub kind: ItemKind,
    /// 像素横坐标。
    pub pixel_x: i32,
    /// 像素纵坐标。
    pub pixel_y: i32,
}

/// 当前地图格上的 Tourian 特项。
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TourianSpawn {
    /// 炮台（instruction list + 像素位置）。
    Cannon {
        /// 指令列表编号。
        instruction_list: u8,
        /// 像素横坐标。
        pixel_x: i32,
        /// 像素纵坐标。
        pixel_y: i32,
    },
    /// Mother Brain。
    MotherBrain,
    /// Zebetite。
    Zebetite {
        /// 槽号。
        slot: u8,
    },
    /// Rinka 生成器。
    RinkaSpawner {
        /// 生成器编号。
        spawner: u8,
    },
}

/// 当前地图格上的敌人池特项（handler 1/3）。
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpecialSpawn {
    /// `SpawnMapEnemy 07:EDF8`（Squeept 记录；`position` 保留原始位置字节）。
    MapEnemy {
        /// 目标槽号。
        slot: u8,
        /// 原始敌型字节。
        enemy_type: u8,
        /// 原始位置字节（像素编码）。
        position: u8,
    },
    /// `SpawnMellows 07:EE63`。
    Mellows,
}

/// 特项表中的一条电梯记录（原始类型字节 + 解码语义）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElevatorRecord {
    /// 原始 `ElevatorType` 字节（`$8F` 结局、bit7 上行、低半字节区号）。
    pub raw_type: u8,
    /// 是否上行（bit7）。
    pub upward: bool,
    /// 解码后的目的区或结局。
    pub destination: ElevatorDestination,
    /// 在特项表中的下标。
    pub raw_record_index: u32,
}

/// 地图格特有的特项（来自逐格特项表；同一 `RoomDefinition` 在不同格可有不同特项）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct CellSpecials {
    /// 特项表类型 9 的门记录（按特项表顺序）。
    pub special_doors: Vec<DoorTemplate>,
    /// 特项表类型 2 的 PowerUp 记录。
    pub power_ups: Vec<PowerUpSpawn>,
    /// 特项表 handler 1/3 的敌人池特项。
    pub special_spawns: Vec<SpecialSpawn>,
    /// 特项表类型 4 的电梯记录（全量保留，含 legacy_quirk）。
    pub elevators: Vec<ElevatorRecord>,
    /// 特项表类型 5..=8 的 Tourian 记录。
    pub tourian: Vec<TourianSpawn>,
    /// 特项表类型 10 的调色板切换触发（存在即记录；方向由进入方向决定）。
    pub palette_change: bool,
}

/// 房间静态定义（唯一房间模板；由 `RoomKey` 标识）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct RoomDefinition {
    /// 房间身份（区域 + 房号）。
    pub key: RoomKey,
    /// 房间宽（8px tile 数；NES 内容默认 32）。
    pub width_tiles: u16,
    /// 房间高（8px tile 数；NES 内容默认 30）。
    pub height_tiles: u16,
    /// 规范 8×8 tile 网格（行优先，长度 = width_tiles × height_tiles）。
    pub tiles: Vec<TileCell>,
    /// 房间基础调色板索引（NES 房间流首字节）。
    pub base_palette: u8,
    /// tileset 资产引用（资产表下标；Task 3 定义具体资产）。
    pub tileset: Option<u16>,
    /// 房间类型（派生/authored，NES 无字段）。
    pub room_type: RoomType,
    /// 背景音乐（派生/authored）。
    pub music: Option<MusicId>,
    /// 环境/视觉效果（派生/authored，NES 无字段）。
    pub effect: Option<u8>,
    /// 房间流对象段记录（保持出现顺序）。
    pub objects: Vec<RoomObject>,
    /// 现代交互对象（schema v2；传统对象段不含存档站/地图站）。
    pub modern_objects: Vec<ModernObject>,
}

impl RoomDefinition {
    /// tile 指针访问（越界返回 `None`）。
    #[must_use]
    pub fn tile(&self, x: u16, y: u16) -> Option<&TileCell> {
        if x >= self.width_tiles || y >= self.height_tiles {
            return None;
        }
        self.tiles
            .get(usize::from(y) * usize::from(self.width_tiles) + usize::from(x))
    }

    /// 派生 16×16 block 视图（行优先，`ceil(width/2) × ceil(height/2)`）。
    #[must_use]
    pub fn blocks(&self) -> Vec<BlockCell> {
        let block_width = self.width_tiles.div_ceil(2) as usize;
        let block_height = self.height_tiles.div_ceil(2) as usize;
        let mut blocks = Vec::with_capacity(block_width * block_height);
        for block_y in 0..block_height {
            for block_x in 0..block_width {
                blocks.push(self.block(block_x as u16, block_y as u16).expect("block in range"));
            }
        }
        blocks
    }

    /// 单个 16×16 block 派生。
    #[must_use]
    pub fn block(&self, block_x: u16, block_y: u16) -> Option<BlockCell> {
        if block_x >= self.width_tiles.div_ceil(2) || block_y >= self.height_tiles.div_ceil(2) {
            return None;
        }
        let base_x = block_x * 2;
        let base_y = block_y * 2;
        let mut cells = [None; 4];
        for (offset, dx, dy) in [(0usize, 0u16, 0u16), (1, 1, 0), (2, 0, 1), (3, 1, 1)] {
            let x = base_x + dx;
            let y = base_y + dy;
            if x < self.width_tiles && y < self.height_tiles {
                cells[offset] = self
                    .tiles
                    .get(usize::from(y) * usize::from(self.width_tiles) + usize::from(x));
            }
        }
        let mut passable_submask = 0u8;
        for (offset, cell) in cells.iter().enumerate() {
            if let Some(cell) = cell {
                if cell.passable {
                    passable_submask |= 1 << offset;
                }
            }
        }
        let (collision_type, behavior_type) = if cells.iter().all(Option::is_some) {
            let first = cells[0].expect("all present");
            let collision = if cells
                .iter()
                .all(|cell| cell.expect("present").collision_type == first.collision_type)
            {
                first.collision_type
            } else {
                None
            };
            let behavior = if cells
                .iter()
                .all(|cell| cell.expect("present").behavior_type == first.behavior_type)
            {
                first.behavior_type
            } else {
                None
            };
            (collision, behavior)
        } else {
            (None, None)
        };
        Some(BlockCell {
            passable_submask,
            collision_type,
            behavior_type,
        })
    }
}

/// 地图格上的房间实例（同一 `RoomDefinition` 可在多格复用）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct RoomInstance {
    /// 实例所在区域与地图格。
    pub cell: RoomCellRef,
    /// 引用的房间定义。
    pub room: RoomKey,
    /// 该地图格特有的特项（逐格特项表，不归 `RoomDefinition`）。
    pub specials: CellSpecials,
}

/// 区域地图格条目：保留原始房号字节与可选的实例。
///
/// `raw_room_number` 永远保留（含 `$FF` 空房与越界房号）；只有房号在区域
/// 房表存在时才为 `Some(RoomInstance)`。越界格不算空房，不得静默丢弃。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AreaMapCell {
    /// 原始房号字节（`$FF` = 空）。
    pub raw_room_number: u8,
    /// 该格实例（None = 空房或越界房号）。
    pub instance: Option<RoomInstance>,
}

/// 每区独立的地图网格（默认 32×32，参数化）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AreaMapGrid {
    /// 所属区域。
    pub area: AreaId,
    /// 列数。
    pub width: u8,
    /// 行数。
    pub height: u8,
    /// 行优先格数组，长度 = width × height。
    pub cells: Vec<AreaMapCell>,
}

impl AreaMapGrid {
    /// 创建空网格（所有格 raw=`$FF`、无实例）。
    #[must_use]
    pub fn empty(area: AreaId, width: u8, height: u8) -> Self {
        Self {
            area,
            width,
            height,
            cells: (0..usize::from(width) * usize::from(height))
                .map(|_| AreaMapCell {
                    raw_room_number: 255,
                    instance: None,
                })
                .collect(),
        }
    }

    fn index(&self, x: u8, y: u8) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        Some(usize::from(y) * usize::from(self.width) + usize::from(x))
    }

    /// 读取一颗地图格。
    #[must_use]
    pub fn cell(&self, x: u8, y: u8) -> Option<&AreaMapCell> {
        self.cells.get(self.index(x, y)?)
    }

    /// 写入一颗地图格（越界返回 `false`）。
    pub fn set_cell(&mut self, x: u8, y: u8, raw_room_number: u8, instance: Option<RoomInstance>) -> bool {
        let Some(index) = self.index(x, y) else { return false };
        self.cells[index] = AreaMapCell {
            raw_room_number,
            instance,
        };
        true
    }

    /// 地图格实例（`None` = 越界/空房/越界房号）。
    #[must_use]
    pub fn instance(&self, x: u8, y: u8) -> Option<&RoomInstance> {
        self.cell(x, y).and_then(|cell| cell.instance.as_ref())
    }

    /// 可变地图格实例（供转换器/测试在已存在实例时追加逐格特项）。
    pub fn instance_mut(&mut self, x: u8, y: u8) -> Option<&mut RoomInstance> {
        let index = self.index(x, y)?;
        self.cells[index].instance.as_mut()
    }
}

/// 区域定义（`AreaHeader` 派生字段 + 起始格/名）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AreaDefinition {
    /// 区域身份。
    pub area: AreaId,
    /// 区域名称（现代命名；NES 数据源无该字段时由转换器 authored）。
    pub name: String,
    /// 起始地图格 `(map_x, map_y)`。
    pub start_cell: (u8, u8),
    /// 起始房间（由起始格解析）。
    pub start_room: RoomKey,
    /// `AreaMusicFlag`。
    pub music_flag: u8,
    /// `AreaEnemyDamage`（word）。
    pub enemy_damage: u16,
    /// `AreaItemRoomNumbers`（7 字节）。
    pub item_rooms: [u8; 7],
    /// `AreaSamusY`。
    pub samus_y: u8,
}

/// 边目标未解析原因。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnresolvedReason {
    /// 目标格为空房（raw=`$FF`）。
    EmptyCell,
    /// 目标格越出地图边界。
    OutOfBounds,
    /// 目标格房号超出该区房表（raw 非 `$FF` 但无实例）。
    OutOfRangeRoom,
    /// 目标格未装载实例（其它原因）。
    NoInstance,
}

/// 门边（含目标解析结果；未解析时保留原始记录索引与原因）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct DoorEdge {
    /// 源地图格实例。
    pub source: RoomCellRef,
    /// 源侧。
    pub side: DoorSide,
    /// 门像素位置（Left x=16 / Right x=240，y=104）。
    pub pixel_position: (i32, i32),
    /// 门锁型。
    pub lock_kind: DoorKind,
    /// 目标地图格实例（None = 未解析）。
    pub target: Option<RoomCellRef>,
    /// 到达侧（Left 门 → 目标 Right；Right 门 → 目标 Left）。
    pub target_side: Option<DoorSide>,
    /// 到达像素位置（目标侧门位）。
    pub arrival_pixel: Option<(i32, i32)>,
    /// 原始门记录下标（对象段或特项表顺序）。
    pub raw_record_index: u32,
    /// 未解析原因。
    pub unresolved: Option<UnresolvedReason>,
}

/// 电梯边（全 11 条特项保留；legacy_quirk 不进入正常连接）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ElevatorEdge {
    /// 源地图格实例。
    pub source: RoomCellRef,
    /// 解码后的目的区或结局。
    pub destination: ElevatorDestination,
    /// 目的区域（结局时 `None`）。
    pub target_area: Option<AreaId>,
    /// 目标地图格 `(map_x, map_y)`（结局时 `None`）。
    pub target_cell: Option<(u8, u8)>,
    /// 目标地图格实例（None = 未解析/结局/legacy_quirk）。
    pub target: Option<RoomCellRef>,
    /// 原始 `ElevatorType` bit7：上行。
    pub upward: bool,
    /// 是否结局电梯（`$8F`）。
    pub ending: bool,
    /// 行程（滚动屏数；NES 电梯为 2）。
    pub travel_screens: u8,
    /// `true` 表示历史遗留条目（Norfair(22,11)/Kraid(7,18) from Brinstar），
    /// 保留原始特项与边记录，但不是正常可乘电梯（不进入现代默认连接）。
    pub legacy_quirk: bool,
    /// 原始特项记录下标。
    pub raw_record_index: u32,
    /// 未解析原因。
    pub unresolved: Option<UnresolvedReason>,
}

/// 开放过渡边（无门邻格；由 `AreaMapGrid` + 房间边界规则静态派生）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct OpenEdge {
    /// 源地图格实例。
    pub source: RoomCellRef,
    /// 过渡方向。
    pub direction: ScrollDirection,
    /// 目标地图格实例（None = 边界不可通/未解析）。
    pub target: Option<RoomCellRef>,
    /// 目标地图格 `(map_x, map_y)`。
    pub target_cell: Option<(u8, u8)>,
    /// 未解析原因。
    pub unresolved: Option<UnresolvedReason>,
}

/// 房间图（显式门/电梯/开放过渡边；规则无关查询）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomGraph {
    /// 门边（含 unresolved 记录）。
    pub door_edges: Vec<DoorEdge>,
    /// 电梯边（全部原始特项）。
    pub elevator_edges: Vec<ElevatorEdge>,
    /// 开放过渡边（静态派生）。
    pub open_edges: Vec<OpenEdge>,
}

/// 资产类别。
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetKind {
    /// tileset 元数据/图块集。
    Tileset,
    /// 调色板。
    Palette,
    /// 精灵页。
    SpritePage,
    /// 非瓦片图片（UI 等）。
    Image,
    /// 动作帧表。
    FrameTable,
    /// 音频（后置）。
    Audio,
    /// 其它。
    Other,
}

/// 资产来源。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum AssetSource {
    /// 由 NES ROM 在构建期生成（不入库）。
    GeneratedFromRom {
        /// 生成来源 ROM 的 sha256。
        rom_sha256: String,
    },
    /// 项目自有文件（相对 `data/content/`）。
    ProjectFile {
        /// 相对路径。
        path: String,
    },
}

/// NES 固定资产 id：tileset 图块数据体（`GFXData` 全量平面）。
pub const NES_TILESET_ASSET_ID: u16 = 0;
/// NES 固定资产 id 基址：5 个区域调色板流（0..5 → 1..=5）。
pub const NES_PALETTE_ASSET_ID_BASE: u16 = 1;
/// NES 固定资产 id：精灵数据页。
pub const NES_SPRITES_ASSET_ID: u16 = 6;
/// NES 固定资产 id：GFX 转运描述表（29 项 × 7B；运行时构建 CHR 用）。
pub const NES_GFX_INFO_ASSET_ID: u16 = 7;
/// NES 固定资产 id 基址：五区敌人精灵复合块（8..=12）。
pub const NES_ENEMY_SPRITES_ASSET_ID_BASE: u16 = 8;
/// NES 固定资产 id：调色板流数据体（`PalData`）。
pub const NES_PAL_DATA_ASSET_ID: u16 = 13;
/// NES 固定资产 id：调色板流偏移表（`PalOffs`，8B/条）。
pub const NES_PAL_OFFS_ASSET_ID: u16 = 14;
/// NES 固定资产 id：标题屏开场 VRAM 流。
pub const NES_INTRO_SCREEN_ASSET_ID: u16 = 15;
/// NES 固定资产 id：标题屏 START/CONTINUE VRAM 流。
pub const NES_START_SCREEN_ASSET_ID: u16 = 16;
/// NES 固定资产 id：开场星星数据（160B）。
pub const NES_INTRO_STARS_DATA_ASSET_ID: u16 = 17;
/// NES 固定资产 id：开场星星调色板（8×10B）。
pub const NES_INTRO_STAR_PALETTES_ASSET_ID: u16 = 18;
/// NES 固定资产 id：完整运行时资产包（`game-data` pack 原始字节；过渡期让现存
/// `game_data::assets` 表访问器从 ContentPack 字节初始化，不再依赖磁盘 `assets/metroid.pack`）。
pub const NES_RUNTIME_PACK_ASSET_ID: u16 = 19;
/// 项目资产 id 下界（`0..PROJECT_ASSET_ID_BASE` 保留给 NES 固定资产）。
pub const PROJECT_ASSET_ID_BASE: u16 = 1000;

/// 资产引用（v2 全局资产表条目；`id` 为稳定逻辑编号）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AssetRef {
    /// 全局资产编号（NES 固定 0..=999；项目 1000..=65535）。
    pub id: u16,
    /// 稳定资产名（报告/查错用）。
    pub name: String,
    /// 资产类别。
    pub kind: AssetKind,
    /// 资产内容 sha256（去重/校验用）。
    pub sha256: String,
    /// 字节长度。
    pub byte_len: u32,
    /// 来源。
    pub source: AssetSource,
    /// 许可（项目资产必填）。
    pub license: Option<String>,
    /// 署名/归属（可选）。
    pub attribution: Option<String>,
}

/// 帧表元素（现代动作帧的已解析几何；数值类型，无 render 依赖）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct FrameElement {
    /// 资产 id（NES 精灵页为 6；项目精灵页为 >=1000 的 `SpritePage` 资产）。
    pub asset: u16,
    /// 资产内图块/元素索引（< 256；`Sprite.tile` 的 bit8 保留给 `SMALL_SPRITE_FLAG`）。
    pub index: u16,
    /// 调色板行。
    pub palette: u8,
    /// 像素横坐标。
    pub x: i32,
    /// 像素纵坐标。
    pub y: i32,
    /// 水平翻转。
    pub flip_h: bool,
    /// 垂直翻转。
    pub flip_v: bool,
    /// 绘制层级。
    pub layer: i32,
}

/// 帧包围盒（可选元数据）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BBox {
    /// 左上角 x。
    pub x: i32,
    /// 左上角 y。
    pub y: i32,
    /// 宽度。
    pub width: u16,
    /// 高度。
    pub height: u16,
}

/// 单个动作帧。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// 帧名。
    pub name: String,
    /// 已解析几何元素。
    pub elements: Vec<FrameElement>,
    /// 可选包围盒。
    pub bbox: Option<BBox>,
}

/// 现代动作帧表。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct FrameTable {
    /// 表名。
    pub name: String,
    /// 帧列表。
    pub frames: Vec<Frame>,
}

/// 转换报告（计数与异常清单摘要；详细字段级报告由 Task 4 产出）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct ConversionReport {
    /// 转换的房间定义数。
    pub rooms_converted: usize,
    /// 地图格实例数。
    pub instances: usize,
    /// 各区域越界房号格数（key = 区域原始编号；仅列出非 0 项）。
    pub out_of_range_cells: BTreeMap<u8, usize>,
    /// 未解析边数量。
    pub unresolved_edges: usize,
    /// legacy_quirk 电梯条目数量。
    pub legacy_quirks: usize,
    /// 转换器注意事项摘要（有序、可复现）。
    pub notes: Vec<String>,
}

/// 版本化内容包：运行时唯一内容模型。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct ContentPack {
    /// schema 版本（`CONTENT_SCHEMA_VERSION`）。
    pub schema_version: u32,
    /// 区域定义。
    pub areas: Vec<AreaDefinition>,
    /// 每区地图网格。
    pub grids: Vec<AreaMapGrid>,
    /// 房间定义。
    pub rooms: Vec<RoomDefinition>,
    /// 房间图。
    pub graph: RoomGraph,
    /// 全局资产表（按 id 升序；v2）。
    pub assets: Vec<AssetRef>,
    /// 现代动作帧表（数值几何；选择条件在渲染后端代码，v2）。
    pub frames: Vec<FrameTable>,
    /// 派生校验和（规范序列化；构建器计算）。
    pub checksum: String,
}

impl AreaMapGrid {
    /// 统一解析目标格（设计文档 §1 resolver 规则）。
    ///
    /// `room_exists` 判断该区是否存在 `index == raw_room_number` 的房间。
    #[must_use]
    pub fn resolve_cell_target<F: Fn(u8) -> bool>(
        &self,
        x: u8,
        y: u8,
        room_exists: F,
    ) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
        let Some(cell) = self.cell(x, y) else {
            return (None, Some(UnresolvedReason::OutOfBounds));
        };
        if let Some(instance) = &cell.instance {
            return (Some(instance.cell), None);
        }
        if cell.raw_room_number == 255 {
            return (None, Some(UnresolvedReason::EmptyCell));
        }
        if room_exists(cell.raw_room_number) {
            (None, Some(UnresolvedReason::NoInstance))
        } else {
            (None, Some(UnresolvedReason::OutOfRangeRoom))
        }
    }
}

impl ContentPack {
    /// 查询房间定义。
    #[must_use]
    pub fn room(&self, key: RoomKey) -> Option<&RoomDefinition> {
        self.rooms.iter().find(|room| room.key == key)
    }

    /// 查询区域网格。
    #[must_use]
    pub fn grid(&self, area: AreaId) -> Option<&AreaMapGrid> {
        self.grids.iter().find(|grid| grid.area == area)
    }

    /// 统一 resolver：按本包房间表判断 `raw` 是否对应已定义房间。
    #[must_use]
    pub fn resolve_cell_target(&self, area: AreaId, x: u8, y: u8) -> (Option<RoomCellRef>, Option<UnresolvedReason>) {
        let Some(grid) = self.grid(area) else {
            return (None, Some(UnresolvedReason::OutOfBounds));
        };
        grid.resolve_cell_target(x, y, |raw| {
            self.rooms
                .iter()
                .any(|room| room.key.area == area && room.key.index == raw)
        })
    }

    /// 规范 JSON 序列化（`checksum` 置空后序列化，供 canonical checksum 计算）。
    #[must_use]
    pub fn canonical_json(&self) -> String {
        let mut clone = self.clone();
        clone.checksum.clear();
        serde_json::to_string(&clone).expect("ContentPack serialization must succeed")
    }

    /// 规范 checksum（规范 JSON 的 sha256）。
    #[must_use]
    pub fn canonical_checksum(&self) -> String {
        crate::hash::sha256_hex(self.canonical_json().as_bytes())
    }

    /// 重新计算并写入 checksum（构建器/测试用）。
    pub fn reseal(&mut self) {
        self.checksum = self.canonical_checksum();
    }

    /// 校验 `checksum` 是否等于当前规范 checksum。
    #[must_use]
    pub fn verify_checksum(&self) -> bool {
        self.checksum == self.canonical_checksum()
    }

    /// JSON 序列化（带 checksum）。
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("ContentPack serialization must succeed")
    }

    /// JSON 反序列化。
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// 校验内容包的基本引用完整性（不替代 Task 4 的字段级等价证明）。
    ///
    /// 检查：schema 版本；房间尺寸/格数一致与 key 唯一；网格宽高/长度一致；
    /// 每个实例与其地图格一致且引用存在的房间定义；门/电梯/开放边引用的
    /// `source`/`target` 均为已存在的实例；checksum 非空。返回确定性顺序的错误清单。
    #[must_use]
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.schema_version != CONTENT_SCHEMA_VERSION {
            errors.push(format!(
                "schema_version={} != {CONTENT_SCHEMA_VERSION}",
                self.schema_version
            ));
        }
        if self.checksum.is_empty() {
            errors.push("checksum is empty".to_string());
        }
        let mut asset_ids = BTreeSet::new();
        let mut asset_kinds = BTreeMap::new();
        for asset in &self.assets {
            if !asset_ids.insert(asset.id) {
                errors.push(format!("duplicate asset id {}", asset.id));
            }
            asset_kinds.insert(asset.id, asset.kind.clone());
            if asset.name.is_empty() {
                errors.push(format!("asset {} has empty name", asset.id));
            }
            if asset.sha256.is_empty() {
                errors.push(format!("asset {} has empty sha256", asset.id));
            }
            match &asset.source {
                AssetSource::GeneratedFromRom { rom_sha256 } => {
                    if rom_sha256.is_empty() {
                        errors.push(format!("asset {} has empty rom_sha256", asset.id));
                    }
                    if asset.id >= 1000 {
                        errors.push(format!("NES asset {} must use id < 1000", asset.id));
                    }
                }
                AssetSource::ProjectFile { path } => {
                    if path.is_empty() {
                        errors.push(format!("asset {} has empty source path", asset.id));
                    }
                    if asset.id < 1000 {
                        errors.push(format!("project asset {} must use id >= 1000", asset.id));
                    }
                    if asset.license.as_deref().is_none_or(str::is_empty) {
                        errors.push(format!("project asset {} requires license", asset.id));
                    }
                }
            }
        }
        let mut frame_tables = BTreeSet::new();
        for table in &self.frames {
            if table.name.is_empty() {
                errors.push("frame table has empty name".to_string());
            }
            if !frame_tables.insert(table.name.as_str()) {
                errors.push(format!("duplicate frame table {}", table.name));
            }
            let mut frame_names = BTreeSet::new();
            for frame in &table.frames {
                if frame.name.is_empty() {
                    errors.push(format!("frame table {} has empty frame name", table.name));
                }
                if !frame_names.insert(frame.name.as_str()) {
                    errors.push(format!("frame table {} duplicate frame {}", table.name, frame.name));
                }
                for element in &frame.elements {
                    match asset_kinds.get(&element.asset) {
                        None => errors.push(format!(
                            "frame table {} frame {} references missing asset {}",
                            table.name, frame.name, element.asset
                        )),
                        Some(AssetKind::SpritePage) => {}
                        Some(_) => errors.push(format!(
                            "frame table {} frame {} asset {} is not a sprite page",
                            table.name, frame.name, element.asset
                        )),
                    }
                    if element.asset != NES_SPRITES_ASSET_ID && element.asset < PROJECT_ASSET_ID_BASE {
                        errors.push(format!(
                            "frame table {} frame {} asset {} is not supported (must be 6 or >= {})",
                            table.name, frame.name, element.asset, PROJECT_ASSET_ID_BASE
                        ));
                    }
                    if element.index >= 256 {
                        errors.push(format!(
                            "frame table {} frame {} element index {} must be < 256 (bit 8 is reserved for the small sprite flag)",
                            table.name, frame.name, element.index
                        ));
                    }
                }
                if let Some(bbox) = &frame.bbox {
                    if bbox.width == 0 || bbox.height == 0 {
                        errors.push(format!("frame table {} frame {} has zero bbox", table.name, frame.name));
                    }
                }
            }
        }
        let mut room_keys = BTreeSet::new();
        for room in &self.rooms {
            if !room_keys.insert(room.key) {
                errors.push(format!("duplicate room key {:?}", room.key));
            }
            if !(room.key.index <= 46 || (128..=254).contains(&room.key.index)) {
                errors.push(format!(
                    "room {:?} index must be 0..=46 or 128..=254 (reserved range)",
                    room.key
                ));
            }
            if room.width_tiles != 32 || room.height_tiles != 30 {
                errors.push(format!(
                    "room {:?} size {}x{} != 32x30",
                    room.key, room.width_tiles, room.height_tiles
                ));
            }
            if room.width_tiles == 0 || room.height_tiles == 0 {
                errors.push(format!("room {:?} has zero dimension", room.key));
            }
            let expected = usize::from(room.width_tiles) * usize::from(room.height_tiles);
            if room.tiles.len() != expected {
                errors.push(format!(
                    "room {:?} tiles {} != {}",
                    room.key,
                    room.tiles.len(),
                    expected
                ));
            }
            if let Some(tileset) = room.tileset {
                if !asset_ids.contains(&tileset) {
                    errors.push(format!(
                        "room {:?} references missing tileset asset {}",
                        room.key, tileset
                    ));
                }
            }
            for object in &room.objects {
                if let RoomObject::Door(door) = object {
                    let expected_x = match door.side {
                        DoorSide::Left => DOOR_LEFT_PIXEL_X,
                        DoorSide::Right => DOOR_RIGHT_PIXEL_X,
                    };
                    if door.pixel_x != expected_x || door.pixel_y != DOOR_PIXEL_Y {
                        errors.push(format!(
                            "room {:?} door {} side/position mismatch ({}, {})",
                            room.key, door.raw_record_index, door.pixel_x, door.pixel_y
                        ));
                    }
                }
            }
        }
        let mut instances = BTreeSet::new();
        for grid in &self.grids {
            let expected = usize::from(grid.width) * usize::from(grid.height);
            if grid.cells.len() != expected {
                errors.push(format!(
                    "grid {:?} cells {} != {}",
                    grid.area,
                    grid.cells.len(),
                    expected
                ));
            }
            for (y, x) in (0..grid.height).flat_map(|y| (0..grid.width).map(move |x| (y, x))) {
                if let Some(instance) = grid.instance(x, y) {
                    let cell = RoomCellRef::new(grid.area, x, y);
                    if instance.cell != cell {
                        errors.push(format!("instance at {cell:?} has mismatched cell {:?}", instance.cell));
                    }
                    if instance.room.area != grid.area {
                        errors.push(format!(
                            "instance at {cell:?} room {:?} area differs from grid area {:?}",
                            instance.room, grid.area
                        ));
                    }
                    if let Some(map_cell) = grid.cell(x, y) {
                        if map_cell.raw_room_number != instance.room.index {
                            errors.push(format!(
                                "instance at {cell:?} raw {} != room index {}",
                                map_cell.raw_room_number, instance.room.index
                            ));
                        }
                    }
                    if !room_keys.contains(&instance.room) {
                        errors.push(format!(
                            "instance at {cell:?} references missing room {:?}",
                            instance.room
                        ));
                    }
                    for door in &instance.specials.special_doors {
                        let expected_x = match door.side {
                            DoorSide::Left => DOOR_LEFT_PIXEL_X,
                            DoorSide::Right => DOOR_RIGHT_PIXEL_X,
                        };
                        if door.pixel_x != expected_x || door.pixel_y != DOOR_PIXEL_Y {
                            errors.push(format!(
                                "instance at {cell:?} special door {} side/position mismatch ({}, {})",
                                door.raw_record_index, door.pixel_x, door.pixel_y
                            ));
                        }
                    }
                    if !instances.insert(cell) {
                        errors.push(format!("duplicate instance at {cell:?}"));
                    }
                }
            }
        }
        let mut area_ids = BTreeSet::new();
        for area in &self.areas {
            if !area_ids.insert(area.area) {
                errors.push(format!("duplicate area definition {:?}", area.area));
            }
            if !room_keys.contains(&area.start_room) {
                errors.push(format!(
                    "area {:?} start_room {:?} is missing",
                    area.area, area.start_room
                ));
            }
            let Some(grid) = self.grid(area.area) else {
                errors.push(format!("area {:?} has no grid", area.area));
                continue;
            };
            match grid.cell(area.start_cell.0, area.start_cell.1) {
                None => errors.push(format!(
                    "area {:?} start_cell {:?} is out of grid",
                    area.area, area.start_cell
                )),
                Some(cell) => match &cell.instance {
                    None => errors.push(format!(
                        "area {:?} start_cell {:?} has no instance",
                        area.area, area.start_cell
                    )),
                    Some(instance) if instance.room != area.start_room => errors.push(format!(
                        "area {:?} start_room {:?} != instance room {:?} at start_cell {:?}",
                        area.area, area.start_room, instance.room, area.start_cell
                    )),
                    Some(_) => {}
                },
            }
        }
        let mut door_keys = BTreeSet::new();
        for edge in &self.graph.door_edges {
            if !instances.contains(&edge.source) {
                errors.push(format!("door edge source {:?} is not an instance", edge.source));
            }
            let side_key: u8 = match edge.side {
                DoorSide::Left => 0,
                DoorSide::Right => 1,
            };
            if !door_keys.insert((edge.source, side_key, edge.raw_record_index)) {
                errors.push(format!(
                    "duplicate door edge key ({:?}, side={}, record={})",
                    edge.source, side_key, edge.raw_record_index
                ));
            }
            if let Some(target) = edge.target {
                if !instances.contains(&target) {
                    errors.push(format!("door edge target {target:?} is not an instance"));
                }
            } else if edge.unresolved.is_none() {
                errors.push(format!(
                    "door edge at {:?} has no target and no unresolved reason",
                    edge.source
                ));
            }
        }
        for edge in &self.graph.elevator_edges {
            if !instances.contains(&edge.source) {
                errors.push(format!("elevator edge source {:?} is not an instance", edge.source));
            }
            if let Some(target) = edge.target {
                if !instances.contains(&target) {
                    errors.push(format!("elevator edge target {target:?} is not an instance"));
                }
            } else if !edge.ending && !edge.legacy_quirk && edge.unresolved.is_none() {
                errors.push(format!(
                    "elevator edge at {:?} has no target and no unresolved reason",
                    edge.source
                ));
            }
        }
        for edge in &self.graph.open_edges {
            if !instances.contains(&edge.source) {
                errors.push(format!("open edge source {:?} is not an instance", edge.source));
            }
            if let Some(target) = edge.target {
                if !instances.contains(&target) {
                    errors.push(format!("open edge target {target:?} is not an instance"));
                }
            } else if edge.unresolved.is_none() {
                errors.push(format!(
                    "open edge at {:?} has no target and no unresolved reason",
                    edge.source
                ));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(tile_id: u16, palette: u8, passable: bool) -> TileCell {
        TileCell::new(tile_id, palette, passable)
    }

    #[test]
    fn block_view_packs_2x2_passable_submask_row_major() {
        // 4×4 tiles；block (0,0) 只有右上可通；block (1,1) 全部可通。
        let mut tiles = vec![cell(0, 0, false); 16];
        tiles[1] = cell(10, 1, true);
        for (x, y) in [(2, 2), (3, 2), (2, 3), (3, 3)] {
            tiles[y * 4 + x] = cell(20, 2, true);
        }
        let room = RoomDefinition {
            key: RoomKey::new(AreaId::from_raw(0), 9),
            width_tiles: 4,
            height_tiles: 4,
            tiles,
            base_palette: 1,
            tileset: None,
            room_type: RoomType::Normal,
            music: None,
            effect: None,
            objects: Vec::new(),
            modern_objects: Vec::new(),
        };
        let blocks = room.blocks();
        assert_eq!(blocks.len(), 4);
        // bit1 = 右上；bit3..0 均不可通。
        assert_eq!(blocks[0].passable_submask, 0b0010);
        assert_eq!(blocks[3].passable_submask, 0b1111);
        assert_eq!(room.block(1, 1).unwrap().passable_submask, 0b1111);
        assert!(room.block(2, 1).is_none());
    }

    #[test]
    fn block_view_aggregates_uniform_types_and_rejects_odd_edges() {
        let mut tiles = vec![cell(0, 0, true); 3 * 3];
        for tile in &mut tiles {
            tile.collision_type = Some(7);
            tile.behavior_type = Some(9);
        }
        tiles[4].collision_type = Some(8);
        let room = RoomDefinition {
            key: RoomKey::new(AreaId::from_raw(0), 1),
            width_tiles: 3,
            height_tiles: 3,
            tiles,
            base_palette: 0,
            tileset: None,
            room_type: RoomType::Normal,
            music: None,
            effect: None,
            objects: Vec::new(),
            modern_objects: Vec::new(),
        };
        let block = room.block(0, 0).unwrap();
        assert_eq!(block.collision_type, None); // 2x2 中 collision 不一致
        assert_eq!(block.behavior_type, Some(9)); // behavior 一致
                                                  // 右/下边界缺 tile 的 block：submask 只含存在的 tile，类型聚合为 None。
                                                  // block (1,0) 覆盖 x=2 列、y=0..1，即左列两个 tile（bit0 与 bit2）。
        let edge = room.block(1, 0).unwrap();
        assert_eq!(edge.passable_submask, 0b0101);
        assert_eq!(edge.collision_type, None);
    }

    #[test]
    fn area_grid_keeps_raw_out_of_range_without_instance() {
        let area = AreaId::from_raw(2);
        let mut grid = AreaMapGrid::empty(area, 2, 2);
        // (0,0) 空房 raw FF；(1,0) 越界房号 raw=200；
        // (0,1) 正常实例；(1,1) 类型 4 越界房号 raw=44 无实例。
        assert!(grid.set_cell(0, 0, 255, None));
        assert!(grid.set_cell(1, 0, 200, None));
        let instance = RoomInstance {
            cell: RoomCellRef::new(area, 0, 1),
            room: RoomKey::new(area, 28),
            specials: CellSpecials::default(),
        };
        assert!(grid.set_cell(0, 1, 28, Some(instance)));
        assert!(grid.set_cell(1, 1, 44, None));
        assert!(!grid.set_cell(2, 0, 0, None));
        assert_eq!(grid.cell(1, 0).unwrap().raw_room_number, 200);
        assert!(grid.instance(1, 0).is_none());
        assert_eq!(grid.cell(1, 1).unwrap().raw_room_number, 44);
        assert!(grid.instance(1, 1).is_none());
        assert_eq!(grid.instance(0, 1).unwrap().room.index, 28);
    }

    fn tiny_pack() -> ContentPack {
        let area = AreaId::from_raw(0);
        let key = RoomKey::new(area, 11);
        let mut tiles = vec![TileCell::new(0, 0, false); 32 * 30];
        tiles[0] = TileCell::new(160, 0, true);
        let room = RoomDefinition {
            key,
            width_tiles: 32,
            height_tiles: 30,
            tiles,
            base_palette: 0,
            tileset: None,
            room_type: RoomType::Elevator,
            music: Some(MusicId::ItemRoom),
            effect: None,
            objects: vec![RoomObject::Door(DoorTemplate {
                side: DoorSide::Right,
                lock_kind: DoorKind::Blue,
                pixel_x: DOOR_RIGHT_PIXEL_X,
                pixel_y: DOOR_PIXEL_Y,
                raw_record_index: 0,
            })],
            modern_objects: Vec::new(),
        };
        let mut grid = AreaMapGrid::empty(area, 32, 32);
        let source = RoomCellRef::new(area, 22, 11);
        let target = RoomCellRef::new(area, 23, 11);
        assert!(grid.set_cell(
            22,
            11,
            11,
            Some(RoomInstance {
                cell: source,
                room: key,
                specials: CellSpecials {
                    elevators: vec![ElevatorRecord {
                        raw_type: 1,
                        upward: false,
                        destination: ElevatorDestination::Area(AreaId::from_raw(1)),
                        raw_record_index: 0,
                    }],
                    ..CellSpecials::default()
                },
            })
        ));
        assert!(grid.set_cell(
            23,
            11,
            11,
            Some(RoomInstance {
                cell: target,
                room: key,
                specials: CellSpecials::default()
            })
        ));
        let graph = RoomGraph {
            door_edges: vec![DoorEdge {
                source,
                side: DoorSide::Right,
                pixel_position: (DOOR_RIGHT_PIXEL_X, DOOR_PIXEL_Y),
                lock_kind: DoorKind::Blue,
                target: Some(target),
                target_side: Some(DoorSide::Left),
                arrival_pixel: Some((DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y)),
                raw_record_index: 0,
                unresolved: None,
            }],
            elevator_edges: vec![ElevatorEdge {
                source,
                destination: ElevatorDestination::Area(AreaId::from_raw(1)),
                target_area: Some(AreaId::from_raw(1)),
                target_cell: Some((22, 13)),
                target: None,
                upward: false,
                ending: false,
                travel_screens: 2,
                legacy_quirk: false,
                raw_record_index: 0,
                unresolved: Some(UnresolvedReason::EmptyCell),
            }],
            open_edges: Vec::new(),
        };
        ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas: vec![AreaDefinition {
                area,
                name: "Brinstar".to_string(),
                start_cell: (22, 11),
                start_room: key,
                music_flag: 0,
                enemy_damage: 16,
                item_rooms: [255; 7],
                samus_y: 112,
            }],
            grids: vec![grid],
            rooms: vec![room],
            graph,
            assets: Vec::new(),
            frames: Vec::new(),
            checksum: "sha256:test".to_string(),
        }
    }

    fn pack_with_frame_element(asset: u16, kind: AssetKind, index: u16) -> ContentPack {
        let mut pack = tiny_pack();
        let source = if asset < PROJECT_ASSET_ID_BASE {
            AssetSource::GeneratedFromRom {
                rom_sha256: "00".repeat(32),
            }
        } else {
            AssetSource::ProjectFile {
                path: "assets/sprites.png".to_string(),
            }
        };
        let license = (asset >= PROJECT_ASSET_ID_BASE).then(|| "CC0".to_string());
        pack.assets.push(AssetRef {
            id: asset,
            name: format!("asset.{asset}"),
            kind,
            sha256: "11".repeat(32),
            byte_len: 1,
            source,
            license,
            attribution: None,
        });
        pack.frames.push(FrameTable {
            name: "modern".to_string(),
            frames: vec![Frame {
                name: "idle".to_string(),
                elements: vec![FrameElement {
                    asset,
                    index,
                    palette: 0,
                    x: 0,
                    y: 0,
                    flip_h: false,
                    flip_v: false,
                    layer: 0,
                }],
                bbox: None,
            }],
        });
        pack
    }

    #[test]
    fn frame_element_rejects_unsupported_assets_and_out_of_range_indices() {
        // asset 6 + 项目 SpritePage 均可用（index < 256）。
        assert!(
            pack_with_frame_element(NES_SPRITES_ASSET_ID, AssetKind::SpritePage, 255)
                .validate()
                .is_ok()
        );
        assert!(pack_with_frame_element(1000, AssetKind::SpritePage, 0)
            .validate()
            .is_ok());
        // asset 8 是 SpritePage 但不在支持集。
        let errs = pack_with_frame_element(8, AssetKind::SpritePage, 0)
            .validate()
            .unwrap_err();
        assert!(errs.iter().any(|e| e.contains("is not supported")), "{errs:?}");
        // 非 SpritePage。
        let errs = pack_with_frame_element(1000, AssetKind::Tileset, 0)
            .validate()
            .unwrap_err();
        assert!(errs.iter().any(|e| e.contains("is not a sprite page")), "{errs:?}");
        // 缺失资产。
        let mut pack = tiny_pack();
        pack.frames.push(FrameTable {
            name: "modern".to_string(),
            frames: vec![Frame {
                name: "idle".to_string(),
                elements: vec![FrameElement {
                    asset: 1001,
                    index: 0,
                    palette: 0,
                    x: 0,
                    y: 0,
                    flip_h: false,
                    flip_v: false,
                    layer: 0,
                }],
                bbox: None,
            }],
        });
        let errs = pack.validate().unwrap_err();
        assert!(errs.iter().any(|e| e.contains("references missing asset")), "{errs:?}");
        // index>=256 与 SMALL_SPRITE_FLAG 冲突。
        let errs = pack_with_frame_element(1000, AssetKind::SpritePage, 256)
            .validate()
            .unwrap_err();
        assert!(errs.iter().any(|e| e.contains("index 256 must be < 256")), "{errs:?}");
    }

    #[test]
    fn content_pack_validate_accepts_consistent_fixture() {
        let pack = tiny_pack();
        assert!(pack.validate().is_ok(), "{:?}", pack.validate());
        assert_eq!(
            pack.room(RoomKey::new(AreaId::from_raw(0), 11)).unwrap().width_tiles,
            32
        );
    }

    #[test]
    fn content_pack_validate_rejects_broken_references() {
        let mut pack = tiny_pack();
        pack.checksum.clear();
        pack.rooms[0].tiles.pop();
        pack.graph.door_edges[0].target = Some(RoomCellRef::new(AreaId::from_raw(0), 30, 30));
        pack.graph.elevator_edges[0].source = RoomCellRef::new(AreaId::from_raw(0), 31, 31);
        let errors = pack.validate().expect_err("must report errors");
        assert!(errors.iter().any(|e| e.contains("checksum is empty")), "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("tiles")), "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("door edge target")), "{errors:?}");
        assert!(errors.iter().any(|e| e.contains("elevator edge source")), "{errors:?}");
    }

    #[test]
    fn content_pack_validate_requires_unresolved_for_normal_edges_only() {
        let mut pack = tiny_pack();
        // Door without target must carry an unresolved reason.
        pack.graph.door_edges[0].target = None;
        pack.graph.door_edges[0].unresolved = None;
        assert!(pack.validate().is_err());
        // Normal elevator without target must carry an unresolved reason.
        pack.graph.door_edges[0].target = Some(RoomCellRef::new(AreaId::from_raw(0), 23, 11));
        let mut missing = pack.clone();
        missing.graph.elevator_edges[0].target = None;
        missing.graph.elevator_edges[0].unresolved = None;
        assert!(missing.validate().is_err(), "normal elevator needs unresolved");
        // Ending / legacy_quirk elevators may legitimately have target=None, unresolved=None.
        let mut ending = missing.clone();
        ending.graph.elevator_edges[0].ending = true;
        assert!(ending.validate().is_ok(), "{:?}", ending.validate());
        let mut quirk = missing.clone();
        quirk.graph.elevator_edges[0].legacy_quirk = true;
        assert!(quirk.validate().is_ok(), "{:?}", quirk.validate());
        // Open edge without target must carry an unresolved reason.
        let mut open = pack.clone();
        open.graph.open_edges.push(OpenEdge {
            source: RoomCellRef::new(AreaId::from_raw(0), 22, 11),
            direction: ScrollDirection::Right,
            target: None,
            target_cell: Some((23, 11)),
            unresolved: None,
        });
        assert!(open.validate().is_err(), "open edge needs unresolved");
    }

    #[test]
    fn content_pack_validate_rejects_duplicate_door_edge_and_special_door_position() {
        let mut pack = tiny_pack();
        let duplicate = pack.graph.door_edges[0].clone();
        pack.graph.door_edges.push(duplicate);
        let errors = pack.validate().expect_err("duplicate door edge");
        assert!(
            errors.iter().any(|e| e.contains("duplicate door edge key")),
            "{errors:?}"
        );

        let mut pack = tiny_pack();
        if let Some(instance) = pack.grids[0].instance_mut(22, 11) {
            instance.specials.special_doors.push(DoorTemplate {
                side: DoorSide::Left,
                lock_kind: DoorKind::Blue,
                pixel_x: DOOR_RIGHT_PIXEL_X,
                pixel_y: DOOR_PIXEL_Y,
                raw_record_index: 0,
            });
        } else {
            panic!("fixture instance missing");
        }
        let errors = pack.validate().expect_err("bad special door");
        assert!(
            errors
                .iter()
                .any(|e| e.contains("special door") && e.contains("position mismatch")),
            "{errors:?}"
        );
    }
}
