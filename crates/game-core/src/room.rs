//! 房间内容状态：把房间流/对象段/特殊物品转换为模拟语义对象。
//!
//! 本模块只做「内容 → 语义」转换，不引入敌人实体，也不实现门/电梯状态机；
//! 房间内的门与电梯在进入房间时按内容记录，供后续世界行为任务消费。

use crate::{
    AreaId, DoorKind, DoorSide, DoorState, ElevatorDestination, ItemKind, MapCell, RoomKey, ScrollDirection, StatueKind,
};
use game_data::assets;

use crate::content::{self, FILL_TILE, TILE_COLUMNS, TILE_ROWS};

/// 无对象段/房间流结束标记。
pub const ROOM_END: u8 = 255;
/// 房间流结构对象段与对象段的分隔标记。
pub const ROOM_OBJECTS_SEPARATOR: u8 = 253;

/// 房间内一扇门的内容语义（尚未进入门状态机）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomDoor {
    /// 门在房间哪一侧。
    pub side: DoorSide,
    /// 门锁型。
    pub kind: DoorKind,
}

/// 房间内一台电梯的内容语义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomElevator {
    /// 目标区域或结局。
    pub destination: ElevatorDestination,
    /// 是否上行（`ElevatorType` bit7）。
    pub upward: bool,
}

/// 房间对象段中的一条敌人记录（type 1，3 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomEnemyRecord {
    /// 目标槽号（b0 高 4 位，0..=5）。
    pub slot: u8,
    /// 敌型（b1 低 6 位）。
    pub enemy_type: u8,
    /// 特殊属性覆盖值（b1 高 2 位：bit7 tough / bit6 miniboss 门禁）。
    pub special_attributes: u8,
    pub y: u8,
    pub x: u8,
}

/// 房间特项（`ScanForItems 07:ED98`）中在本房间进房时立即写入敌人池的条目。
///
/// 只保留 handler 1（`SpawnMapEnemy 07:EDF8`）与 handler 3（`SpawnMellows 07:EE63`）；
/// 其余 handler 仍走各自结构（PowerUp/Tourian/Door/Palette/Elevator）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomSpecialSpawn {
    /// handler 3 `SpawnMellows 07:EE63`。
    Mellows,
    /// handler 1 `SpawnMapEnemy 07:EDF8`（Squeept 记录；`slot` 为 `item_type` 高半字节）。
    MapEnemy {
        /// 目标槽号（`item_type & 0xF0` 右移 4 位）。
        slot: u8,
        /// 原始敌人类型字节（`args[0]`：高 2 位 special，低 6 位类型）。
        enemy_type: u8,
        /// 位置字节（`args[1]`：高半字节 y、低半字节 x）。
        position: u8,
    },
}

/// 房间当前地图格上的 PowerUp 特项（特殊物品低半字节 2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomPowerUpRecord {
    /// 道具类型。
    pub kind: ItemKind,
    /// 特项表里的地图坐标（用于加载筛选与物品 ID）。
    pub map_x: u8,
    pub map_y: u8,
    /// 道具中心横/纵像素坐标（由特项位置字节解码）。
    pub x: u8,
    pub y: u8,
}

/// 房间当前地图格上的 Tourian 特殊项（特殊物品低半字节 5..=8）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomTourianItem {
    Cannon {
        instruction_list: u8,
        y: u8,
        x: u8,
        map_x: u8,
        map_y: u8,
    },
    MotherBrain {
        map_x: u8,
        map_y: u8,
    },
    Zebetite {
        slot: u8,
        map_x: u8,
        map_y: u8,
    },
    RinkaSpawner {
        spawner: u8,
        map_x: u8,
        map_y: u8,
    },
}

/// 房间对象段中的雕像记录（type 6，1 字节）；出现即表示本房有 Kraid/Ridley 两座像。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomStatueRecord {
    pub kind: StatueKind,
}

/// 房间对象段中的一条管道虫重生点记录（type 7，3 字节）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomPipeBugHoleRecord {
    /// 目标敌槽的字节偏移（b0 高 4 位，原值 0..=80）。
    pub enemy_slot: u8,
    /// 待生成敌型（b1）。
    pub enemy_type: u8,
    pub y: u8,
    pub x: u8,
}

/// 当前房间的语义状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomState {
    /// 区域。
    pub area: AreaId,
    /// 区内房间序号。
    pub room: u8,
    /// 当前房间格（结构与属性）。
    pub layout: RoomLayout,
    /// 房间内容中记录的门（按出现顺序）。
    pub doors: Vec<RoomDoor>,
    /// 房间内容中记录的电梯（按出现顺序）。
    pub elevators: Vec<RoomElevator>,
    /// 与 `elevators` 平行的原始类型字节（`ElevatorType`：上行位/结局/低半字节区）。
    pub elevator_types: Vec<u8>,
    /// 房间对象段记录的非 Boss 敌人（按出现顺序）。
    pub enemies: Vec<RoomEnemyRecord>,
    /// 房间对象段记录的管道虫重生点（按出现顺序）。
    pub pipe_bug_holes: Vec<RoomPipeBugHoleRecord>,
    /// 当前地图格上的 PowerUp 特项记录（按特项表顺序）。
    pub special_items: Vec<RoomPowerUpRecord>,
    /// 当前地图格上的敌人池特项记录（handler 1/3，按特项表顺序）。
    pub special_spawns: Vec<RoomSpecialSpawn>,
    /// 当前地图格上的 Tourian 特殊项（Cannon/MotherBrain/Zebetite/RinkaSpawner）。
    pub tourian_items: Vec<RoomTourianItem>,
    /// 房间对象段记录的雕像（存在时两座像各一条）。
    pub statues: Vec<RoomStatueRecord>,
    /// 特殊物品 10（调色板切换）记录的滚动方向；无则 `None`。
    pub palette_change: Option<ScrollDirection>,
    /// 已被破坏的可炸瓦（列, 行；按发现顺序去重，重载清空）。
    pub destroyed_tiles: Vec<(u8, u8)>,
    /// 另一显示页的房间格（滚屏切入邻房但玩家尚未越过页边界时）。
    /// `layout` 始终是玩家当前所在页；“已加载的目标房间”由 `room` 字段表示。
    pub other_layout: Option<RoomLayout>,
    /// 另一显示页的门集合（与 `other_layout` 成对存储，页切换时随布局交换）。
    pub other_doors: Vec<RoomDoor>,
    /// 另一显示页的敌人记录（与 `other_layout` 成对存储）。
    pub other_enemies: Vec<RoomEnemyRecord>,
    /// 另一显示页的管道虫记录（与 `other_layout` 成对存储）。
    pub other_pipe_bug_holes: Vec<RoomPipeBugHoleRecord>,
    /// 另一显示页的 PowerUp 特项记录。
    pub other_special_items: Vec<RoomPowerUpRecord>,
    /// 另一显示页的敌人池特项记录（handler 1/3）。
    pub other_special_spawns: Vec<RoomSpecialSpawn>,
    /// 另一显示页的 Tourian 特殊项。
    pub other_tourian_items: Vec<RoomTourianItem>,
    /// 另一显示页的雕像记录。
    pub other_statues: Vec<RoomStatueRecord>,
    /// 另一显示页的电梯集合（与 `other_layout` 成对存储）。
    pub other_elevators: Vec<RoomElevator>,
    /// 与 `other_elevators` 平行的原始类型字节。
    pub other_elevator_types: Vec<u8>,
    /// 另一显示页的调色板切换记录（与 `other_layout` 成对存储）。
    pub other_palette_change: Option<ScrollDirection>,
    /// 另一显示页被破坏的可炸瓦（与 `other_layout` 成对存储；换房不继承旧页破坏）。
    pub other_destroyed_tiles: Vec<(u8, u8)>,
    /// 当前 `layout` 对应的显示页（0/1，由玩家绝对像素 x 的 256 边界奇偶决定）。
    pub active_page: u8,
    /// 当前 `layout` 所在的世界图格（地图格，非屏幕坐标）。
    pub layout_cell: MapCell,
    /// 另一显示页 `other_layout` 所在的世界图格；尚未装载邻房时为 `None`。
    pub other_layout_cell: Option<MapCell>,
}

impl RoomState {
    /// 房间身份。
    #[must_use]
    pub const fn key(&self) -> RoomKey {
        RoomKey::new(self.area, self.room)
    }

    /// 从内容包载入指定房间并解析其对象段与当前地图格上的特殊物品。
    ///
    /// `map_x`/`map_y` 为世界图坐标，`direction` 为当前滚动方向（用于特殊物品
    /// 10 调色板切换记录）。资源未就绪、区域/房间不存在或解析失败时返回 `None`。
    pub fn load(area: u8, room: u8, map_x: u8, map_y: u8, direction: ScrollDirection) -> Option<Self> {
        if let Some(pack) = content::installed_content_pack() {
            return Self::load_from_content_pack(&pack, area, room, map_x, map_y, direction);
        }
        Self::load_from_assets(area, room, map_x, map_y, direction)
    }

    /// 从已编译内容包构造房间状态（Task 5 运行时唯一内容源）。
    ///
    /// 逐格特项按地图格实例读取；同一房间定义在不同地图格可有不同特项。
    pub(crate) fn load_from_content_pack(
        pack: &content::ContentPack,
        area: u8,
        room: u8,
        map_x: u8,
        map_y: u8,
        direction: ScrollDirection,
    ) -> Option<Self> {
        let key = RoomKey::new(AreaId::from_raw(area), room);
        let def = pack.room(key)?;
        let layout = content::layout_from_definition(def)?;
        let specials = pack
            .grid(AreaId::from_raw(area))
            .and_then(|grid| grid.instance(map_x, map_y))
            .filter(|instance| instance.room == key)
            .map(|instance| instance.specials.clone())
            .unwrap_or_default();
        let mut doors = Vec::new();
        let mut enemies = Vec::new();
        let mut pipe_bug_holes = Vec::new();
        let mut statues = Vec::new();
        for object in &def.objects {
            match object {
                content::RoomObject::Door(door) => doors.push(RoomDoor {
                    side: door.side,
                    kind: door.lock_kind,
                }),
                content::RoomObject::Enemy(enemy) => enemies.push(RoomEnemyRecord {
                    slot: enemy.slot,
                    enemy_type: enemy.enemy_type,
                    special_attributes: enemy.special_attributes,
                    y: enemy.pixel_y as u8,
                    x: enemy.pixel_x as u8,
                }),
                content::RoomObject::PipeBugHole(hole) => pipe_bug_holes.push(RoomPipeBugHoleRecord {
                    enemy_slot: hole.enemy_slot,
                    enemy_type: hole.enemy_type,
                    y: hole.pixel_y as u8,
                    x: hole.pixel_x as u8,
                }),
                content::RoomObject::Statue(statue) => statues.push(RoomStatueRecord { kind: statue.kind }),
            }
        }
        for door in &specials.special_doors {
            doors.push(RoomDoor {
                side: door.side,
                kind: door.lock_kind,
            });
        }
        let mut elevators = Vec::with_capacity(specials.elevators.len());
        let mut elevator_types = Vec::with_capacity(specials.elevators.len());
        for elevator in &specials.elevators {
            elevator_types.push(elevator.raw_type);
            elevators.push(RoomElevator {
                destination: elevator.destination,
                upward: elevator.upward,
            });
        }
        let special_items: Vec<RoomPowerUpRecord> = specials
            .power_ups
            .iter()
            .map(|power_up| RoomPowerUpRecord {
                kind: power_up.kind,
                map_x,
                map_y,
                x: power_up.pixel_x as u8,
                y: power_up.pixel_y as u8,
            })
            .collect();
        let special_spawns: Vec<RoomSpecialSpawn> = specials
            .special_spawns
            .iter()
            .map(|spawn| match spawn {
                content::SpecialSpawn::MapEnemy {
                    slot,
                    enemy_type,
                    position,
                } => RoomSpecialSpawn::MapEnemy {
                    slot: *slot,
                    enemy_type: *enemy_type,
                    position: *position,
                },
                content::SpecialSpawn::Mellows => RoomSpecialSpawn::Mellows,
            })
            .collect();
        let tourian_items: Vec<RoomTourianItem> = specials
            .tourian
            .iter()
            .map(|item| match item {
                content::TourianSpawn::Cannon {
                    instruction_list,
                    pixel_x,
                    pixel_y,
                } => RoomTourianItem::Cannon {
                    instruction_list: *instruction_list,
                    y: *pixel_y as u8,
                    x: *pixel_x as u8,
                    map_x,
                    map_y,
                },
                content::TourianSpawn::MotherBrain => RoomTourianItem::MotherBrain { map_x, map_y },
                content::TourianSpawn::Zebetite { slot } => RoomTourianItem::Zebetite {
                    slot: *slot,
                    map_x,
                    map_y,
                },
                content::TourianSpawn::RinkaSpawner { spawner } => RoomTourianItem::RinkaSpawner {
                    spawner: *spawner,
                    map_x,
                    map_y,
                },
            })
            .collect();
        let palette_change = specials.palette_change.then_some(direction);
        Some(Self {
            area: AreaId::from_raw(area),
            room,
            layout,
            doors,
            elevators,
            elevator_types,
            enemies,
            pipe_bug_holes,
            special_items,
            special_spawns,
            tourian_items,
            statues,
            palette_change,
            destroyed_tiles: Vec::new(),
            other_layout: None,
            other_doors: Vec::new(),
            other_enemies: Vec::new(),
            other_pipe_bug_holes: Vec::new(),
            other_special_items: Vec::new(),
            other_special_spawns: Vec::new(),
            other_tourian_items: Vec::new(),
            other_statues: Vec::new(),
            other_elevators: Vec::new(),
            other_elevator_types: Vec::new(),
            other_palette_change: None,
            other_destroyed_tiles: Vec::new(),
            active_page: 0,
            layout_cell: MapCell::new(u16::from(map_x), u16::from(map_y)),
            other_layout_cell: None,
        })
    }

    /// 从旧 `game-data` 资产包构造房间状态（迁移期安全网）。
    fn load_from_assets(area: u8, room: u8, map_x: u8, map_y: u8, direction: ScrollDirection) -> Option<Self> {
        let layout = content::load_room_layout(area, room)?;
        if !assets::ensure_ready() {
            return None;
        }
        let stream = *assets::room_streams(area)?.get(usize::from(room))?;
        let (room_def, _) = game_data::parse_room(stream)?;

        let mut doors = Vec::new();
        let mut elevators = Vec::new();
        let mut elevator_types = Vec::new();
        let mut enemies = Vec::new();
        let mut pipe_bug_holes = Vec::new();
        let mut statues = Vec::new();
        parse_room_objects(
            &room_def.tail,
            &mut doors,
            &mut elevators,
            &mut elevator_types,
            &mut enemies,
            &mut pipe_bug_holes,
            &mut statues,
        );

        let mut palette_change = None;
        let mut special_items = Vec::new();
        let mut special_spawns = Vec::new();
        let mut tourian_items = Vec::new();
        for item in assets::items(area) {
            if item.map_x != map_x || item.map_y != map_y {
                continue;
            }
            match item.item_type & 15 {
                1 => special_spawns.push(RoomSpecialSpawn::MapEnemy {
                    slot: (item.item_type & 240) >> 4,
                    enemy_type: item.args[0],
                    position: item.args[1],
                }),
                3 => special_spawns.push(RoomSpecialSpawn::Mellows),
                2 => {
                    if let Some(record) = decode_power_up_item(item) {
                        special_items.push(record);
                    }
                }
                4 => {
                    elevator_types.push(item.args[0]);
                    elevators.push(decode_elevator_info(item.args[0]));
                }
                5 => {
                    let byte = item.args[0];
                    tourian_items.push(RoomTourianItem::Cannon {
                        instruction_list: item.item_type >> 4,
                        y: (byte & 240) | 7,
                        x: ((byte << 4) & 255) | 7,
                        map_x: item.map_x,
                        map_y: item.map_y,
                    });
                }
                6 => tourian_items.push(RoomTourianItem::MotherBrain {
                    map_x: item.map_x,
                    map_y: item.map_y,
                }),
                7 => tourian_items.push(RoomTourianItem::Zebetite {
                    slot: (item.item_type & 240) >> 4,
                    map_x: item.map_x,
                    map_y: item.map_y,
                }),
                8 => tourian_items.push(RoomTourianItem::RinkaSpawner {
                    spawner: item.item_type >> 4,
                    map_x: item.map_x,
                    map_y: item.map_y,
                }),
                9 => doors.push(decode_door_info(item.args[0])),
                10 => palette_change = Some(direction),
                _ => {}
            }
        }

        Some(Self {
            area: AreaId::from_raw(area),
            room,
            layout,
            doors,
            elevators,
            elevator_types,
            enemies,
            pipe_bug_holes,
            special_items,
            special_spawns,
            tourian_items,
            statues,
            palette_change,
            destroyed_tiles: Vec::new(),
            other_layout: None,
            other_doors: Vec::new(),
            other_enemies: Vec::new(),
            other_pipe_bug_holes: Vec::new(),
            other_special_items: Vec::new(),
            other_special_spawns: Vec::new(),
            other_tourian_items: Vec::new(),
            other_statues: Vec::new(),
            other_elevators: Vec::new(),
            other_elevator_types: Vec::new(),
            other_palette_change: None,
            other_destroyed_tiles: Vec::new(),
            active_page: 0,
            layout_cell: MapCell::new(u16::from(map_x), u16::from(map_y)),
            other_layout_cell: None,
        })
    }

    /// 在当前房间的另一显示页装载邻房内容（滚屏边界成功时由 `Sim` 调用）。
    ///
    /// `layout`（当前页）保持不变；`room` 标识更新为目标房号，目标房格存入
    /// `other_layout` 等待玩家越过显示页边界后由 [`Self::activate_page`] 切换。
    /// 解析失败时返回 `false` 且不改动任何字段。
    pub fn load_neighbor(&mut self, room: u8, map_x: u8, map_y: u8, direction: ScrollDirection) -> bool {
        self.load_neighbor_in_area(self.area.raw(), room, map_x, map_y, direction)
    }

    /// 跨区放置用：按指定区域装载邻房（`area` provision / 换区放置语义）。
    ///
    /// 与 [`Self::load_neighbor`] 相同，但目标区由 `area` 指定（原版
    /// `SwitchBank 07:CA23`/`ElevatorD8BF` 先置 `InArea` 再 `SetupRoom`），
    /// 成功后 `self.area` 更新为目标区。
    pub fn load_neighbor_in_area(
        &mut self,
        area: u8,
        room: u8,
        map_x: u8,
        map_y: u8,
        direction: ScrollDirection,
    ) -> bool {
        let Some(next) = Self::load(area, room, map_x, map_y, direction) else {
            return false;
        };
        self.area = AreaId::from_raw(area);
        self.room = room;
        self.other_layout = Some(next.layout);
        self.other_doors = next.doors;
        self.other_enemies = next.enemies;
        self.other_pipe_bug_holes = next.pipe_bug_holes;
        self.other_special_items = next.special_items;
        self.other_special_spawns = next.special_spawns;
        self.other_tourian_items = next.tourian_items;
        self.other_statues = next.statues;
        self.other_elevators = next.elevators;
        self.other_elevator_types = next.elevator_types;
        self.other_palette_change = next.palette_change;
        self.other_destroyed_tiles = next.destroyed_tiles;
        self.other_layout_cell = Some(MapCell::new(u16::from(map_x), u16::from(map_y)));
        true
    }

    /// 玩家显示页变化时切换当前活动房间格（两页互换）。
    ///
    /// 返回 `true` 表示发生了页切换；若目标页尚无已加载内容则返回 `false` 并保持不变。
    pub fn activate_page(&mut self, page: u8) -> bool {
        let page = page & 1;
        if page == self.active_page {
            return false;
        }
        if !self.swap_page_contents() {
            return false;
        }
        self.active_page = page;
        true
    }

    /// 换房完成后把 `load_neighbor` 写入的另一页内容安装到指定显示页。
    ///
    /// `activate_page` 在目标页等于活动页时会空转，但竖滚换房（NES
    /// `GetNameTableAtScrollDir 07:EB85` 的目标页 = 当前活动页）必须让新房间
    /// 取代活动页布局：此时交换两页内容但保持 `active_page` 不变。
    pub fn install_loaded_neighbor(&mut self, page: u8) -> bool {
        let page = page & 1;
        if page != self.active_page {
            return self.activate_page(page);
        }
        self.swap_page_contents()
    }

    /// 交换活动页与另一页的全部内容；另一页尚未载入时返回 `false`。
    fn swap_page_contents(&mut self) -> bool {
        let Some(other) = self.other_layout.take() else {
            return false;
        };
        let previous = std::mem::replace(&mut self.layout, other);
        self.other_layout = Some(previous);
        let doors = std::mem::replace(&mut self.doors, self.other_doors.clone());
        self.other_doors = doors;
        let enemies = std::mem::replace(&mut self.enemies, self.other_enemies.clone());
        self.other_enemies = enemies;
        let pipe_bug_holes = std::mem::replace(&mut self.pipe_bug_holes, self.other_pipe_bug_holes.clone());
        self.other_pipe_bug_holes = pipe_bug_holes;
        let special_items = std::mem::replace(&mut self.special_items, self.other_special_items.clone());
        self.other_special_items = special_items;
        let special_spawns = std::mem::replace(&mut self.special_spawns, self.other_special_spawns.clone());
        self.other_special_spawns = special_spawns;
        let tourian_items = std::mem::replace(&mut self.tourian_items, self.other_tourian_items.clone());
        self.other_tourian_items = tourian_items;
        let statues = std::mem::replace(&mut self.statues, self.other_statues.clone());
        self.other_statues = statues;
        let elevators = std::mem::replace(&mut self.elevators, self.other_elevators.clone());
        self.other_elevators = elevators;
        let elevator_types = std::mem::replace(&mut self.elevator_types, self.other_elevator_types.clone());
        self.other_elevator_types = elevator_types;
        let palette = std::mem::replace(&mut self.palette_change, self.other_palette_change);
        self.other_palette_change = palette;
        let destroyed = std::mem::replace(&mut self.destroyed_tiles, self.other_destroyed_tiles.clone());
        self.other_destroyed_tiles = destroyed;
        if let Some(cell) = self.other_layout_cell {
            let previous = std::mem::replace(&mut self.layout_cell, cell);
            self.other_layout_cell = Some(previous);
        }
        true
    }

    /// 当前活动显示页。
    #[must_use]
    pub const fn active_page(&self) -> u8 {
        self.active_page
    }

    /// 当前 `layout` 所在的世界图格。
    #[must_use]
    pub const fn layout_cell(&self) -> MapCell {
        self.layout_cell
    }

    /// 另一显示页 `other_layout` 所在的世界图格。
    #[must_use]
    pub const fn other_layout_cell(&self) -> Option<MapCell> {
        self.other_layout_cell
    }

    /// 指定显示页的房间格：活动页取当前布局，另一页取已装载邻房布局。
    #[must_use]
    pub fn layout_for_page(&self, page: u8) -> Option<&RoomLayout> {
        if page & 1 == self.active_page {
            Some(&self.layout)
        } else {
            self.other_layout.as_ref()
        }
    }

    /// 指定显示页的可变房间格（TileBlast 动画帧写入用）。
    pub fn layout_for_page_mut(&mut self, page: u8) -> Option<&mut RoomLayout> {
        if page & 1 == self.active_page {
            Some(&mut self.layout)
        } else {
            self.other_layout.as_mut()
        }
    }

    /// 以相同房间/地图坐标重新载入内容（清空临时破坏覆写）。
    ///
    /// 载入失败时返回 `false` 且保留原状态。
    pub fn reload(&mut self, map_x: u8, map_y: u8, direction: ScrollDirection) -> bool {
        match Self::load(self.area.raw(), self.room, map_x, map_y, direction) {
            Some(reloaded) => {
                *self = reloaded;
                true
            }
            None => false,
        }
    }

    /// 在当前房间格上标记一个可炸瓦已被破坏：变为可通行空瓦并记录去重坐标。
    ///
    /// 越界、已可通行或已记录时返回 `false`。
    pub fn destroy_tile(&mut self, column: u8, row: u8) -> bool {
        let (c, r) = (u16::from(column), u16::from(row));
        if c >= self.layout.columns || r >= self.layout.rows {
            return false;
        }
        let index = usize::from(r) * usize::from(self.layout.columns) + usize::from(c);
        let Some(cell) = self.layout.cells.get_mut(index) else {
            return false;
        };
        if cell.passable {
            return false;
        }
        if self.destroyed_tiles.contains(&(column, row)) {
            return false;
        }
        cell.tile.tile = u16::from(FILL_TILE);
        cell.passable = true;
        self.destroyed_tiles.push((column, row));
        true
    }
}

/// `SetupRoom` 边界语义分类（只描述房间号入口行为，不实现绘制/PPU 属性写）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupRoomStep {
    /// `255`：无房/结束，直接返回。
    Undefined,
    /// `254`：空占位，直接进入 DrawRoom 路径。
    Placeholder,
    /// `240..=253` 属性表命令链入口（`240..=244` 为原版 5 项跳转表，`245..=253` 无效；`RoomNumber & 15` 决定动作）。
    AttributeCommand {
        /// 属性表行索引（`RoomNumber & 15`）。
        row: u8,
        /// 该行命令对应的动作。
        action: AttributeTableAction,
        /// 命令完成后 `RoomNumber` 的下一值。
        next_room_number: u8,
    },
    /// 普通房间号，需要载入房间内容。
    LoadRoom(u8),
    /// `245..=253`：原版 5 项跳转表之外，命令无效。
    InvalidCommand(u8),
}

/// 属性表命令链（`$F0-$F4`）的动作分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributeTableAction {
    /// 行 0/2：`ExitSub` 空操作。
    ExitSub,
    /// 行 1/3：写属性表行（`WritePPUAttribTbl`）。
    WriteAttributes,
    /// 行 4：`RoomFinished`，将房间号置为 `255`。
    RoomFinished,
}

/// 分类 `SetupRoom` 面对的房间号（对应 ROM `SetupRoom` 分支）。
#[must_use]
pub fn setup_room_step(room_number: u8) -> SetupRoomStep {
    match room_number {
        255 => SetupRoomStep::Undefined,
        254 => SetupRoomStep::Placeholder,
        240..=253 => {
            let row = room_number & 15;
            let (action, next_room_number) = match row {
                0 | 2 => (AttributeTableAction::ExitSub, room_number.wrapping_add(1)),
                1 | 3 => (AttributeTableAction::WriteAttributes, room_number.wrapping_add(1)),
                4 => (AttributeTableAction::RoomFinished, 255),
                _ => return SetupRoomStep::InvalidCommand(room_number),
            };
            SetupRoomStep::AttributeCommand {
                row,
                action,
                next_room_number,
            }
        }
        room => SetupRoomStep::LoadRoom(room),
    }
}

/// 房间连接记录：只解析门与电梯，不构建房间布局（供房间图派生）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoomConnectionRecords {
    /// 房间内容中记录的门（按出现顺序）。
    pub doors: Vec<RoomDoor>,
    /// 房间内容中记录的电梯（按出现顺序）。
    pub elevators: Vec<RoomElevator>,
}

/// 只解析房间流中的门与电梯记录，不加载房间布局（连接查询不依赖布局）。
pub fn room_connection_records(area: u8, room: u8) -> Option<RoomConnectionRecords> {
    if !assets::ensure_ready() {
        return None;
    }
    let stream = *assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    let mut doors = Vec::new();
    let mut elevators = Vec::new();
    let mut elevator_types = Vec::new();
    let mut enemies = Vec::new();
    let mut pipe_bug_holes = Vec::new();
    let mut statues = Vec::new();
    parse_room_objects(
        &room_def.tail,
        &mut doors,
        &mut elevators,
        &mut elevator_types,
        &mut enemies,
        &mut pipe_bug_holes,
        &mut statues,
    );
    Some(RoomConnectionRecords { doors, elevators })
}

/// 解码门对象/特殊物品 9 的信息字节：bit4=侧（0 右/1 左），bit1-0=锁型。
#[must_use]
pub fn decode_door_info(info: u8) -> RoomDoor {
    let side = if info & 16 != 0 {
        DoorSide::Left
    } else {
        DoorSide::Right
    };
    let kind = match info & 3 {
        0 => DoorKind::Red,
        1 => DoorKind::Blue,
        2 => DoorKind::Missile,
        _ => DoorKind::BlueWithMusicSwap,
    };
    RoomDoor { side, kind }
}

/// 解码电梯对象/特殊物品 4 的类型字节（`ElevatorType`）。
///
/// `143` → 结局；bit7=上行（上行仅 `132` 去 Norfair，其余上行落 Brinstar）；
/// 下行目的区 = 低半字节。
#[must_use]
pub fn decode_elevator_info(info: u8) -> RoomElevator {
    let upward = info & 128 != 0;
    let destination = if info == 143 {
        ElevatorDestination::Ending
    } else if upward {
        let area = if info == 132 { 1 } else { 0 };
        ElevatorDestination::Area(AreaId::from_raw(area))
    } else {
        ElevatorDestination::Area(AreaId::from_raw(info & 15))
    };
    RoomElevator { destination, upward }
}

/// 解码特项表中低半字节为 2 的 PowerUp 条目；未知件类或非 PowerUp 返回 `None`。
fn decode_power_up_item(item: &game_data::area::items::SpecialItem) -> Option<RoomPowerUpRecord> {
    if item.item_type & 15 != 2 {
        return None;
    }
    let kind = ItemKind::try_from_u8(item.args[0])?;
    let pos = item.args[1];
    Some(RoomPowerUpRecord {
        kind,
        map_x: item.map_x,
        map_y: item.map_y,
        y: (pos & 240) | 8,
        x: ((pos << 4) & 240) | 8,
    })
}

/// 解析 `$FD` 之后的对象段（到 `255` 为止），提取门/电梯/敌人/管道虫/雕像记录。
///
/// ExitSub 记录按原版长度跳过；未知类型停止解析。
fn parse_room_objects(
    tail: &[u8],
    doors: &mut Vec<RoomDoor>,
    elevators: &mut Vec<RoomElevator>,
    elevator_types: &mut Vec<u8>,
    enemies: &mut Vec<RoomEnemyRecord>,
    pipe_bug_holes: &mut Vec<RoomPipeBugHoleRecord>,
    statues: &mut Vec<RoomStatueRecord>,
) {
    let mut index = 0usize;
    while let Some(&first) = tail.get(index) {
        if first == ROOM_END {
            break;
        }
        let kind = first & 15;
        let stride = match kind {
            1 => 3, // 敌人：b+2
            2 => 2, // 门：b+info
            3 => 3, // ExitSub 3 字节
            4 => 2, // 电梯：b+info
            5 => 5, // ExitSub 5 字节
            6 => 1, // 雕像：b
            7 => 3, // 管道虫：b+2
            _ => break,
        };
        let info = tail.get(index + 1).copied().unwrap_or(0);
        let third = tail.get(index + 2).copied().unwrap_or(0);
        match kind {
            1 => enemies.push(RoomEnemyRecord {
                slot: first >> 4,
                enemy_type: info & 63,
                special_attributes: info & 192,
                y: (third & 240) | 8,
                x: (third << 4) | 12,
            }),
            2 => doors.push(decode_door_info(info)),
            4 => {
                elevator_types.push(info);
                elevators.push(decode_elevator_info(info));
            }
            6 => {
                if statues.is_empty() {
                    statues.push(RoomStatueRecord {
                        kind: StatueKind::Kraid,
                    });
                    statues.push(RoomStatueRecord {
                        kind: StatueKind::Ridley,
                    });
                }
            }
            7 => pipe_bug_holes.push(RoomPipeBugHoleRecord {
                enemy_slot: first & 240,
                enemy_type: info,
                y: (third & 240) | 8,
                x: third << 4,
            }),
            _ => {}
        }
        index += stride;
    }
}

/// 按房间流对象段出现顺序解码模板对象（Task 3 内容转换参考）。
///
/// 与运行时收集器不同，本函数保留对象在流中的出现顺序；`raw_record_index`
/// 是记录在对象段中的序号（雕像记录展开为两个对象时共享同一次记录序号）。
/// 未知记录类型停止解析；ExitSub（kind 3/5）按原版长度跳过。
#[must_use]
pub fn room_template_objects(area: u8, room: u8) -> Option<Vec<crate::content::RoomObject>> {
    if !assets::ensure_ready() {
        return None;
    }
    let stream = *assets::room_streams(area)?.get(usize::from(room))?;
    let (room_def, _) = game_data::parse_room(stream)?;
    use crate::content::{
        DoorTemplate, EnemySpawn, PipeBugHoleSpawn, RoomObject, StatueSpawn, DOOR_LEFT_PIXEL_X, DOOR_PIXEL_Y,
        DOOR_RIGHT_PIXEL_X,
    };
    let mut objects = Vec::new();
    let mut index = 0usize;
    let mut record_index = 0u32;
    let mut statue_seen = false;
    while let Some(&first) = room_def.tail.get(index) {
        if first == ROOM_END {
            break;
        }
        let kind = first & 15;
        let stride = match kind {
            1 => 3,
            2 => 2,
            3 => 3,
            4 => 2,
            5 => 5,
            6 => 1,
            7 => 3,
            _ => break,
        };
        let info = room_def.tail.get(index + 1).copied().unwrap_or(0);
        let third = room_def.tail.get(index + 2).copied().unwrap_or(0);
        match kind {
            1 => objects.push(RoomObject::Enemy(EnemySpawn {
                slot: first >> 4,
                enemy_type: info & 63,
                special_attributes: info & 192,
                pixel_x: i32::from((third << 4) | 12),
                pixel_y: i32::from((third & 240) | 8),
            })),
            2 => {
                let door = decode_door_info(info);
                let pixel_x = match door.side {
                    DoorSide::Left => DOOR_LEFT_PIXEL_X,
                    DoorSide::Right => DOOR_RIGHT_PIXEL_X,
                };
                objects.push(RoomObject::Door(DoorTemplate {
                    side: door.side,
                    lock_kind: door.kind,
                    pixel_x,
                    pixel_y: DOOR_PIXEL_Y,
                    raw_record_index: record_index,
                }));
            }
            4 => {
                // 历史扫描确认房间流对象段不含电梯记录（kind 4 = 0 处）；按原版长度跳过。
            }
            6 => {
                if !statue_seen {
                    statue_seen = true;
                    objects.push(RoomObject::Statue(StatueSpawn {
                        kind: StatueKind::Kraid,
                    }));
                    objects.push(RoomObject::Statue(StatueSpawn {
                        kind: StatueKind::Ridley,
                    }));
                }
            }
            7 => objects.push(RoomObject::PipeBugHole(PipeBugHoleSpawn {
                enemy_slot: first & 240,
                enemy_type: info,
                pixel_x: i32::from(third << 4),
                pixel_y: i32::from((third & 240) | 8),
            })),
            _ => {}
        }
        index += stride;
        record_index += 1;
    }
    Some(objects)
}

impl RoomDoor {
    /// 等价域门状态（新门默认未开启）。供后续门行为任务转换。
    #[must_use]
    pub const fn to_door_state(self) -> DoorState {
        DoorState::new(self.side, self.kind)
    }
}

/// 房间像素/格常量再导出（供同 crate 测试与工具使用）。
pub const ROOM_TILE_COLUMNS: u16 = TILE_COLUMNS;
/// 房间格行数。
pub const ROOM_TILE_ROWS: u16 = TILE_ROWS;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{neighbor_room, world_room_number};
    use crate::{AreaId, ElevatorDestination};

    fn require_assets() {
        assert!(
            assets::ensure_ready(),
            "测试前置失败：内容资源包未就绪（ensure_ready=false）"
        );
    }

    #[test]
    fn door_info_decodes_side_and_kind() {
        assert_eq!(
            decode_door_info(160),
            RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Red
            }
        );
        assert_eq!(
            decode_door_info(177),
            RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::Blue
            }
        );
        assert_eq!(
            decode_door_info(162),
            RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Missile
            }
        );
        assert_eq!(
            decode_door_info(179),
            RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::BlueWithMusicSwap
            }
        );
    }

    #[test]
    fn elevator_info_decodes_up_down_ending_and_brinstar_fallback() {
        // 下行：低半字节目的区。
        assert_eq!(
            decode_elevator_info(3),
            RoomElevator {
                destination: ElevatorDestination::Area(AreaId::from_raw(3)),
                upward: false,
            }
        );
        // 上行 129/130/131 的低半字节被忽略，均落 Brinstar。
        for info in [129u8, 130, 131] {
            assert_eq!(
                decode_elevator_info(info),
                RoomElevator {
                    destination: ElevatorDestination::Area(AreaId::from_raw(0)),
                    upward: true,
                }
            );
        }
        // 上行仅 132 去 Norfair。
        assert_eq!(
            decode_elevator_info(132),
            RoomElevator {
                destination: ElevatorDestination::Area(AreaId::from_raw(1)),
                upward: true,
            }
        );
        // 143 为结局。
        assert_eq!(
            decode_elevator_info(143),
            RoomElevator {
                destination: ElevatorDestination::Ending,
                upward: true,
            }
        );
    }

    #[test]
    fn setup_room_boundaries_classify_commands() {
        assert_eq!(setup_room_step(255), SetupRoomStep::Undefined);
        assert_eq!(setup_room_step(254), SetupRoomStep::Placeholder);
        assert_eq!(setup_room_step(5), SetupRoomStep::LoadRoom(5));
        assert_eq!(
            setup_room_step(240),
            SetupRoomStep::AttributeCommand {
                row: 0,
                action: AttributeTableAction::ExitSub,
                next_room_number: 241,
            }
        );
        assert_eq!(
            setup_room_step(241),
            SetupRoomStep::AttributeCommand {
                row: 1,
                action: AttributeTableAction::WriteAttributes,
                next_room_number: 242,
            }
        );
        assert_eq!(
            setup_room_step(242),
            SetupRoomStep::AttributeCommand {
                row: 2,
                action: AttributeTableAction::ExitSub,
                next_room_number: 243,
            }
        );
        assert_eq!(
            setup_room_step(243),
            SetupRoomStep::AttributeCommand {
                row: 3,
                action: AttributeTableAction::WriteAttributes,
                next_room_number: 244,
            }
        );
        assert_eq!(
            setup_room_step(244),
            SetupRoomStep::AttributeCommand {
                row: 4,
                action: AttributeTableAction::RoomFinished,
                next_room_number: 255,
            }
        );
        assert_eq!(setup_room_step(245), SetupRoomStep::InvalidCommand(245));
    }

    #[test]
    fn room0_loads_doors_from_room_tail_and_palette_item() {
        require_assets();
        let room = RoomState::load(0, 0, 12, 7, ScrollDirection::Right).expect("room0 loaded");
        assert_eq!(room.layout.columns, 32);
        assert_eq!(room.layout.rows, 30);
        assert_eq!(
            room.doors,
            vec![
                RoomDoor {
                    side: DoorSide::Right,
                    kind: DoorKind::Blue
                },
                RoomDoor {
                    side: DoorSide::Left,
                    kind: DoorKind::Blue
                },
            ]
        );
        assert!(room.elevators.is_empty());
        assert_eq!(room.palette_change, Some(ScrollDirection::Right));
        assert!(room.destroyed_tiles.is_empty());
        assert_eq!(room.key(), RoomKey::new(AreaId::from_raw(0), 0));
        assert_eq!(
            room.doors[0].to_door_state(),
            DoorState::new(DoorSide::Right, DoorKind::Blue)
        );
    }

    #[test]
    fn room0_without_matching_map_has_no_palette_change() {
        require_assets();
        let room = RoomState::load(0, 0, 0, 0, ScrollDirection::Left).expect("room0 loaded");
        assert_eq!(room.palette_change, None);
    }

    #[test]
    fn norfair_door_item_and_elevators_decode_from_special_items() {
        require_assets();
        // Norfair room 16 @ (29,17)：特殊物品 9 提供右红门。
        let room = RoomState::load(1, 16, 29, 17, ScrollDirection::Right).expect("room loaded");
        assert!(
            room.doors.contains(&RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Red
            }),
            "doors={:?}",
            room.doors
        );
        // Norfair room 11 @ (22,11)：电梯 129 上行 → Brinstar。
        let room = RoomState::load(1, 11, 22, 11, ScrollDirection::Left).expect("room loaded");
        assert!(
            room.elevators.contains(&RoomElevator {
                destination: ElevatorDestination::Area(AreaId::from_raw(0)),
                upward: true,
            }),
            "elevators={:?}",
            room.elevators
        );
    }

    #[test]
    fn tourian_elevators_cover_ending_and_brinstar_upward_rows() {
        require_assets();
        // Tourian room 14 @ (1,3)：143 → Ending。
        let room = RoomState::load(3, 14, 1, 3, ScrollDirection::Left).expect("room loaded");
        assert!(
            room.elevators
                .iter()
                .any(|e| e.destination == ElevatorDestination::Ending && e.upward),
            "elevators={:?}",
            room.elevators
        );
        // 同房 @ (3,4)：131 上行 → Brinstar。
        let room = RoomState::load(3, 14, 3, 4, ScrollDirection::Left).expect("room loaded");
        assert!(
            room.elevators
                .iter()
                .any(|e| e.destination == ElevatorDestination::Area(AreaId::from_raw(0)) && e.upward),
            "elevators={:?}",
            room.elevators
        );
    }

    #[test]
    fn tourian_special_items_decode_cannon_brain_zebetite_and_spawners() {
        require_assets();
        let room_number = world_room_number(2, 11).expect("MotherBrain 房号");
        let room = RoomState::load(3, room_number, 2, 11, ScrollDirection::Left).expect("room loaded");
        assert!(room
            .tourian_items
            .iter()
            .any(|item| matches!(item, RoomTourianItem::MotherBrain { .. })));
        assert!(room
            .tourian_items
            .iter()
            .any(|item| matches!(item, RoomTourianItem::Zebetite { .. })));
        assert!(room
            .tourian_items
            .iter()
            .any(|item| matches!(item, RoomTourianItem::RinkaSpawner { .. })));
        assert!(room
            .tourian_items
            .iter()
            .any(|item| matches!(item, RoomTourianItem::Cannon { .. })));
    }

    #[test]
    fn special_spawns_decode_mellow_and_squeept_handlers_in_order() {
        require_assets();
        // Brinstar room 40 @ (21,9)：handler 3 SpawnMellows。
        let mellow_room = RoomState::load(0, 40, 21, 9, ScrollDirection::Left).expect("room40");
        assert_eq!(mellow_room.special_spawns, vec![RoomSpecialSpawn::Mellows]);
        // Norfair room 44 @ (21,15)：两条 handler 1 Squeept 记录，按表顺序。
        let squeept_room = RoomState::load(1, 44, 21, 15, ScrollDirection::Left).expect("room44");
        assert_eq!(
            squeept_room.special_spawns,
            vec![
                RoomSpecialSpawn::MapEnemy {
                    slot: 4,
                    enemy_type: 139,
                    position: 233,
                },
                RoomSpecialSpawn::MapEnemy {
                    slot: 5,
                    enemy_type: 2,
                    position: 155,
                },
            ]
        );
    }

    #[test]
    fn rooms_without_fd_are_loadable() {
        require_assets();
        // Brinstar room 1 无 $FD，直终 $FF（此前 parse_room 失败的样本）。
        let room = RoomState::load(0, 1, 0, 0, ScrollDirection::Left).expect("room1 loaded");
        assert_eq!(room.layout.columns, 32);
        assert!(room.doors.is_empty());
        assert_eq!(room.layout.palette, 2);
        assert_eq!(room.layout.cells.len(), 960);
    }

    #[test]
    fn invalid_area_or_room_returns_none() {
        require_assets();
        assert!(RoomState::load(5, 0, 0, 0, ScrollDirection::Left).is_none());
        assert!(RoomState::load(0, 255, 0, 0, ScrollDirection::Left).is_none());
    }

    #[test]
    fn destroy_tile_updates_layout_dedups_and_reload_restores() {
        require_assets();
        let mut room = RoomState::load(0, 9, 3, 14, ScrollDirection::Left).expect("start room");
        // 起始房 (16,24) 是地板阻挡瓦。
        let original = *room.layout.cell(16, 24).expect("cell");
        assert!(!original.passable, "前置：目标格应原为阻挡瓦");
        assert!(room.destroy_tile(16, 24));
        assert!(room.layout.is_passable(16, 24));
        assert_eq!(room.destroyed_tiles, vec![(16, 24)]);
        assert!(!room.destroy_tile(16, 24), "重复破坏不重复记录");
        assert!(!room.destroy_tile(200, 200), "越界不记录");
        assert!(!room.destroy_tile(16, 20), "已可通行格不记录");

        assert!(room.reload(3, 14, ScrollDirection::Left));
        assert!(room.destroyed_tiles.is_empty());
        assert_eq!(room.layout.cell(16, 24), Some(&original));
    }

    #[test]
    fn world_map_queries_respect_bounds_and_empty_cells() {
        require_assets();
        assert_eq!(world_room_number(3, 14), Some(9));
        assert_eq!(world_room_number(12, 7), Some(0));
        assert_eq!(world_room_number(23, 21), None, "255 表示无房");
        assert_eq!(world_room_number(32, 0), None);
        assert_eq!(world_room_number(0, 32), None);
        assert_eq!(neighbor_room(3, 14, ScrollDirection::Left), world_room_number(2, 14));
        assert_eq!(neighbor_room(3, 14, ScrollDirection::Right), world_room_number(4, 14));
        // 上下方向必须用 Up/Down 取值不同的坐标锁死（(3,3) 上=44、下=14）。
        assert_eq!(neighbor_room(3, 3, ScrollDirection::Up), Some(44));
        assert_eq!(neighbor_room(3, 3, ScrollDirection::Down), Some(14));
        assert_eq!(neighbor_room(0, 0, ScrollDirection::Left), None);
        assert_eq!(neighbor_room(0, 0, ScrollDirection::Up), None);
        assert_eq!(neighbor_room(31, 0, ScrollDirection::Right), None);
        assert_eq!(neighbor_room(0, 31, ScrollDirection::Down), None);
    }

    #[test]
    fn room_tail_parser_skips_enemy_statue_and_pipe_objects() {
        // 合成对象段：敌(1) 3B、门(2) 2B、电梯(4) 2B、雕像(6) 1B、管道(7) 3B、$FF。
        let tail = [1, 17, 34, 2, 161, 4, 129, 6, 7, 0, 0, 255];
        let mut doors = Vec::new();
        let mut elevators = Vec::new();
        parse_room_objects(
            &tail,
            &mut doors,
            &mut elevators,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
        );
        assert_eq!(
            doors,
            vec![RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Blue
            }]
        );
        assert_eq!(
            elevators,
            vec![RoomElevator {
                destination: ElevatorDestination::Area(AreaId::from_raw(0)),
                upward: true,
            }]
        );
    }

    #[test]
    fn statue_object_activates_both_statues() {
        let tail = [6, 255];
        let mut statues = Vec::new();
        parse_room_objects(
            &tail,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut Vec::new(),
            &mut statues,
        );
        assert_eq!(
            statues,
            vec![
                RoomStatueRecord {
                    kind: StatueKind::Kraid
                },
                RoomStatueRecord {
                    kind: StatueKind::Ridley
                }
            ]
        );
    }

    #[test]
    fn power_up_item_decodes_kind_and_position() {
        let item = game_data::area::items::SpecialItem {
            map_y: 4,
            map_x: 3,
            item_type: 18,
            args: [6, 53, 0],
        };
        assert_eq!(
            decode_power_up_item(&item),
            Some(RoomPowerUpRecord {
                kind: ItemKind::WaveBeam,
                map_x: 3,
                map_y: 4,
                y: 56,
                x: 88,
            })
        );
        let not_power_up = game_data::area::items::SpecialItem { item_type: 4, ..item };
        assert_eq!(decode_power_up_item(&not_power_up), None);
        let unknown = game_data::area::items::SpecialItem {
            args: [11, 53, 0],
            ..item
        };
        assert_eq!(decode_power_up_item(&unknown), None);
    }

    #[test]
    fn all_shipped_room_streams_parse_with_expected_terminators() {
        require_assets();
        let mut total = 0usize;
        let mut without_fd = 0usize;
        for area in 0..5u8 {
            let streams = assets::room_streams(area).expect("area room streams");
            for stream in streams {
                let (room, consumed) = game_data::parse_room(stream).expect("room stream parsed");
                assert_eq!(consumed, stream.len(), "area {area} room {total}");
                assert_eq!(room.tail.last(), Some(&game_data::ROOM_END));
                if room.tail == [game_data::ROOM_END] {
                    without_fd += 1;
                }
                total += 1;
            }
        }
        assert_eq!(total, 193);
        assert_eq!(without_fd, 27);
    }

    #[test]
    fn load_neighbor_keeps_active_layout_until_page_switch() {
        require_assets();
        let header = assets::area_header(0);
        let start = RoomState::load(0, 9, header.map_x, header.map_y, ScrollDirection::Left).expect("起始房应能加载");
        let right_room = world_room_number(header.map_x + 1, header.map_y).expect("起始房右邻房必须存在");
        let expected_next = RoomState::load(0, right_room, header.map_x + 1, header.map_y, ScrollDirection::Right)
            .expect("右邻房应能加载");
        let start_layout = start.layout.clone();
        let mut state = start;
        assert!(state.load_neighbor(right_room, header.map_x + 1, header.map_y, ScrollDirection::Right));
        assert_eq!(state.key(), crate::RoomKey::new(AreaId::from_raw(0), right_room));
        assert_eq!(state.layout, start_layout, "页切换前活动碰撞仍用当前页");
        assert_eq!(state.other_layout.as_ref(), Some(&expected_next.layout));
        assert_eq!(state.active_page(), 0);
        assert!(!state.activate_page(0), "同页不切换");
        assert!(state.activate_page(1), "玩家越过页边界后切到邻房页");
        assert_eq!(state.layout, expected_next.layout);
        assert_eq!(state.other_layout.as_ref(), Some(&start_layout));
        assert_eq!(state.active_page(), 1);
        assert!(state.activate_page(0), "可切回上一页");
        assert_eq!(state.layout, start_layout);
    }
    #[test]
    fn activate_page_swaps_metadata_pairs_with_layout() {
        require_assets();
        let header = assets::area_header(0);
        let mut state =
            RoomState::load(0, 9, header.map_x, header.map_y, ScrollDirection::Left).expect("起始房应能加载");
        let current_layout = state.layout.clone();
        state.doors = vec![RoomDoor {
            side: DoorSide::Right,
            kind: DoorKind::Blue,
        }];
        state.elevators = vec![RoomElevator {
            destination: ElevatorDestination::Area(AreaId::from_raw(0)),
            upward: true,
        }];
        state.palette_change = Some(ScrollDirection::Left);
        state.destroyed_tiles = vec![(1, 2)];
        state.other_layout = Some(current_layout.clone());
        state.other_doors = vec![RoomDoor {
            side: DoorSide::Left,
            kind: DoorKind::Red,
        }];
        state.other_elevators = vec![RoomElevator {
            destination: ElevatorDestination::Ending,
            upward: false,
        }];
        state.other_palette_change = Some(ScrollDirection::Up);
        state.other_destroyed_tiles = vec![(3, 4)];

        assert!(state.activate_page(1));
        assert_eq!(
            state.doors,
            vec![RoomDoor {
                side: DoorSide::Left,
                kind: DoorKind::Red
            }]
        );
        assert_eq!(
            state.elevators,
            vec![RoomElevator {
                destination: ElevatorDestination::Ending,
                upward: false
            }]
        );
        assert_eq!(state.palette_change, Some(ScrollDirection::Up));
        assert_eq!(state.destroyed_tiles, vec![(3, 4)]);
        assert_eq!(
            state.other_doors,
            vec![RoomDoor {
                side: DoorSide::Right,
                kind: DoorKind::Blue
            }]
        );
        assert_eq!(
            state.other_elevators,
            vec![RoomElevator {
                destination: ElevatorDestination::Area(AreaId::from_raw(0)),
                upward: true
            }]
        );
        assert_eq!(state.other_palette_change, Some(ScrollDirection::Left));
        assert_eq!(state.other_destroyed_tiles, vec![(1, 2)]);
        assert_eq!(state.other_layout.as_ref(), Some(&current_layout));

        assert!(state.activate_page(0));
        assert_eq!(state.palette_change, Some(ScrollDirection::Left));
        assert_eq!(state.destroyed_tiles, vec![(1, 2)]);
        assert_eq!(state.other_palette_change, Some(ScrollDirection::Up));
        assert_eq!(state.other_destroyed_tiles, vec![(3, 4)]);
    }

    #[test]
    fn destroyed_tiles_are_page_scoped_and_old_page_preserved_on_swap_back() {
        require_assets();
        let header = assets::area_header(0);
        let mut state =
            RoomState::load(0, 9, header.map_x, header.map_y, ScrollDirection::Left).expect("起始房应能加载");
        let old_coord = (1..31u8)
            .flat_map(|column| (1..29u8).map(move |row| (column, row)))
            .find(|&(column, row)| !state.layout.is_passable(u16::from(column), u16::from(row)))
            .expect("起始房应有实心格");
        assert!(state.destroy_tile(old_coord.0, old_coord.1));
        let old_layout_destroyed = state.layout.clone();
        let right_room = world_room_number(header.map_x + 1, header.map_y).expect("起始房右邻房必须存在");
        let neighbor = RoomState::load(0, right_room, header.map_x + 1, header.map_y, ScrollDirection::Right)
            .expect("右邻房应能加载");
        let neighbor_coord = (1..31u8)
            .flat_map(|column| (1..29u8).map(move |row| (column, row)))
            .find(|&(column, row)| !neighbor.layout.is_passable(u16::from(column), u16::from(row)))
            .expect("邻房应有实心格");
        assert!(state.load_neighbor(right_room, header.map_x + 1, header.map_y, ScrollDirection::Right));
        assert_eq!(state.destroyed_tiles, vec![old_coord]);
        assert!(state.activate_page(1));
        assert_eq!(state.layout, neighbor.layout);
        assert!(state.destroyed_tiles.is_empty(), "新页不继承旧房破坏记录");
        assert!(!state
            .layout
            .is_passable(u16::from(neighbor_coord.0), u16::from(neighbor_coord.1)));
        assert!(state.destroy_tile(neighbor_coord.0, neighbor_coord.1));
        assert_eq!(state.destroyed_tiles, vec![neighbor_coord]);
        assert!(state.activate_page(0));
        assert_eq!(state.layout, old_layout_destroyed);
        assert_eq!(state.destroyed_tiles, vec![old_coord]);
        assert!(state.layout.is_passable(u16::from(old_coord.0), u16::from(old_coord.1)));
    }
}

// ---- 自 game-domain::room 合并（D0.2 概念所有权重构） ----
// 房间静态内容格（语义瓦片与阻挡属性）。

/// 语义瓦片引用（tile 为内容索引，palette 为该格调色板组）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileRef {
    pub tile: u16,
    pub palette: u8,
}

/// 房间网格中的一格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomCell {
    pub tile: TileRef,
    pub passable: bool,
}

/// 房间静态网格（尺寸由 `columns`/`rows` 决定；NES 默认内容为 32×30）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomLayout {
    pub columns: u16,
    pub rows: u16,
    pub cells: Vec<RoomCell>,
    /// 房间基底调色板组（`base_attr`，低 2 位用于背景属性组）。
    pub palette: u8,
}

impl RoomLayout {
    /// 按列/行取格；越界返回 None。
    pub fn cell(&self, column: u16, row: u16) -> Option<&RoomCell> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        let index = usize::from(row) * usize::from(self.columns) + usize::from(column);
        self.cells.get(index)
    }

    /// 该格是否可通行；越界视为不可通行。
    pub fn is_passable(&self, column: u16, row: u16) -> bool {
        self.cell(column, row).is_some_and(|cell| cell.passable)
    }
}

#[cfg(test)]
mod domain_tests {
    use super::*;

    fn layout(passable: &[(u16, u16)]) -> RoomLayout {
        let columns = 4u16;
        let rows = 2u16;
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let open = passable.contains(&(column, row));
                cells.push(RoomCell {
                    tile: TileRef {
                        tile: if open { 200 } else { 5 },
                        palette: 0,
                    },
                    passable: open,
                });
            }
        }
        RoomLayout {
            columns,
            rows,
            cells,
            palette: 0,
        }
    }

    #[test]
    fn cell_lookup_respects_bounds() {
        let room = layout(&[]);
        assert!(room.cell(0, 0).is_some());
        assert!(room.cell(3, 1).is_some());
        assert!(room.cell(4, 0).is_none());
        assert!(room.cell(0, 2).is_none());
    }

    #[test]
    fn is_passable_reads_cell_and_rejects_out_of_bounds() {
        let room = layout(&[(1, 0)]);
        assert!(room.is_passable(1, 0));
        assert!(!room.is_passable(0, 0));
        assert!(!room.is_passable(99, 99));
    }
}
