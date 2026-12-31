# 房间内容格式规格（MZM 对齐，NES 迁移）

> 状态：2026-12-30 Task 2 草稿（去 NES 方案 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md` Task 2）；2026-12-31 Task 4.5 起 **schema v2**（Task 5A 复核起 serde 为 game-core 必需依赖、`modern_objects`、全局 `assets: Vec<AssetRef>`、帧表数值类型、`ConversionReport` 移出 `ContentPack`、resolver 新分类、canonical checksum；见 §8）。
> 所有者：`game-core::content::format`（唯一内容模型；纯值对象/查询/投影，不读 ROM、不依赖 `game-data`、不接运行时）。
> 参考（仅格式/设计参考，不复制代码与数据）：`refs/mzm/include/structs/{room.h,connection.h,scroll.h,clipdata.h,minimap.h}`、`docs/findings/mzm-resource-room-rendering-analysis.md`。
> 关联：`docs/spec/room-data-format.md`（NES 输入格式）、`docs/design/concept-ownership.md`、`docs/design/legacy-retirement-ledger.md`。

## 1. 目的与范围

本规格定义去 NES 保真后唯一的内容/房间模型（`ContentPack`）：把「房间是地图格上的一段 8px 瓦片流」
升级为 MZM 对齐的显式房间定义、地图格实例、显式连接边与内容包。NES 数据只是转换器的输入；
运行时（Task 5 起）只消费 `ContentPack`，不再在规则层出现 NES 位流假设。

本 Task（Task 2）只定义类型、查询/投影与单测；NES→ContentPack 转换器由 Task 3（`pack-tool`，
消费 `game-data` 解码 + `game-core` 类型）实现；`content-equivalence` 门禁由 Task 4 实现；
运行时切换与 `SaveSnapshotV4` 由 Task 5 完成。

## 2. 单位、坐标与身份

- **canonical 几何**：房间宽/高以 8×8 像素 tile 计（NES 内容默认 32×30；`RoomDefinition.width_tiles/height_tiles` 参数化），
  `tiles` 为行优先的 8×8 tile 数组（`TileCell{tile_id,palette,passable,collision_type,behavior_type}`）。
- **16×16 block 派生视图**：`BlockCell{passable_submask,collision_type,behavior_type}`，由 2×2 tile 派生，**不是独立真源**。
  `passable_submask` 的 bit0..bit3 依次为左上、右上、左下、右下；奇数尺寸缺 tile 视为不可通行且类型聚合为 `None`。
- **对象坐标 canonical 为像素**：门固定左 `x=16`、右 `x=240`、`y=104`（`DOOR_PIXEL_Y` 等常量）；
  敌人 `x=((b2<<4)|12) & 0xFF`、`y=(b2&0xF0)|8`；管道虫 `x=(b2<<4)&0xFF`、`y=(b2&0xF0)|8`（b2 为对象段第三字节）；PowerUp `p=args[1]`：`x=((p<<4)&0xF0)|8`、`y=(p&0xF0)|8`；
  Tourian 炮台 `p=args[0]`：`x=((p<<4)&0xFF)|7`、`y=(p&0xF0)|7`。像素值不得压缩成 block 坐标。
- **地图格坐标**：每区一张 `AreaMapGrid`（默认 32×32，参数化），`(map_x, map_y)` 为世界图屏幕格。
  区域间不共享同一张网格；NES 的 5 区共用 WorldMap 由转换器拆为每区独立网格。
- **身份**：房间定义身份 = `RoomKey{area, index}`（复用现有类型；NES 房号 `0..=46`，项目新增房 `128..=254`，`47..=127` 保留并由 validate 拒绝，`255` 保留为无房）；地图格实例身份 = `RoomCellRef{area, map_x, map_y}`
  （`RoomCellRef` 含区域 + 地图格，门/电梯/开放边的 key 均以实例为准，同一 `RoomKey` 可在多格复用）。
- **越界房号**：`AreaMapCell.raw_room_number` 永远保留原始字节（含 `$FF` 空房）；仅当房号在区域房表存在
  且非 `$FF` 时才为 `Some(RoomInstance)`。越界格保留 raw、instance=None（见 §4.4）。

## 3. 类型（`crates/game-core/src/content/format.rs`）

| 类型 | 字段（canonical） | 来源/说明 |
|---|---|---|
| `TileCell` | `tile_id:u16, palette:u8, passable:bool, collision_type:Option<u8>, behavior_type:Option<u8>` | NES 迁移：前 3 字段来自旧 `RoomCell`（tile 经 metatile+结构叠加后解析，`passable = tile_id>=160` 由转换器派生并存入）；后 2 字段 NES 迁移为 `None`（authored，非 NES 字段） |
| `BlockCell` | `passable_submask:u8, collision_type:Option<u8>, behavior_type:Option<u8>` | 由 `RoomDefinition::block(s)` 派生；保留 MZM clipdata 的 16px 视图，不存储 |
| `RoomCellRef` | `area: AreaId, map_x:u8, map_y:u8` | 地图格实例身份 |
| `RoomType` | `Normal, Start, Elevator, Boss, Save, Map` | **authored**（源显式填写；NES 转换暂仅派生 Start/Normal，其余由后续 authored 内容细化） |
| `EnemySpawn` | `slot:u8, enemy_type:u8, special_attributes:u8, pixel_x:i32, pixel_y:i32` | 房间流对象段 3 字节 |
| `PipeBugHoleSpawn` | `enemy_slot:u8, enemy_type:u8, pixel_x:i32, pixel_y:i32` | 对象段 |
| `StatueSpawn` | `kind: StatueKind` | 对象段（无坐标，出现即两座像） |
| `DoorTemplate` | `side: DoorSide, lock_kind: DoorKind, pixel_x:i32, pixel_y:i32, raw_record_index:u32` | 对象段或特项表 type 9；含位置常量 |
| `RoomObject` | `Enemy(EnemySpawn) \| PipeBugHole(PipeBugHoleSpawn) \| Statue(StatueSpawn) \| Door(DoorTemplate)` | 房间流对象记录（保持出现顺序） |
| `CellSpecials` | `special_doors, power_ups, special_spawns, elevators, tourian, palette_change` | **逐地图格**特项表；同一 `RoomDefinition` 不同格可不同 |
| `RoomDefinition` | `key, width_tiles, height_tiles, tiles, base_palette, tileset, room_type, music, effect, objects, modern_objects` | 唯一房间模板（`RoomPtrs` 每项 → 一个定义）；`modern_objects: Vec<ModernObject>`（v2，首批 `SaveStation{pixel_x,pixel_y}`/`MapStation{pixel_x,pixel_y}`；传统 `objects` 不含现代对象） |
| `RoomInstance` | `cell: RoomCellRef, room: RoomKey, specials: CellSpecials` | 一个地图格上的实例（NES 中 `RoomState::load(area,room,map_x,map_y,direction)` 的语义对应物） |
| `AreaMapCell` | `raw_room_number:u8, instance:Option<RoomInstance>` | 每格原始房号 + 可选实例 |
| `AreaMapGrid` | `area, width:u8, height:u8, cells: Vec<AreaMapCell>` | 每区独立地图网格 |
| `AreaDefinition` | `area, name, start_cell, start_room, music_flag, enemy_damage:u16, item_rooms:[u8;7], samus_y` | `AreaHeader` 映射 + 现代 authored 名称 |
| `UnresolvedReason` | `EmptyCell, OutOfBounds, OutOfRangeRoom, NoInstance` | 边目标未解析原因 |
| `DoorEdge` | `source:RoomCellRef, side:DoorSide, pixel_position:(i32,i32), lock_kind:DoorKind, target:Option<RoomCellRef>, target_side:Option<DoorSide>, arrival_pixel:Option<(i32,i32)>, raw_record_index:u32, unresolved:Option<UnresolvedReason>` | 显式门边；key=`(source, side, raw_record_index)`（同一实例多门记录各自保留；`validate()` 校验唯一性）；目标格可由 `source+side` 推导，已解析时即 `target` 的 `cell`（不单设 `target_cell` 字段）；未解析保留 |
| `ElevatorEdge` | `source:RoomCellRef, destination:ElevatorDestination, target_area:Option<AreaId>, target_cell:Option<(u8,u8)>, target:Option<RoomCellRef>, upward:bool, ending:bool, travel_screens:u8, legacy_quirk:bool, raw_record_index:u32, unresolved:Option<UnresolvedReason>` | 全 11 条特项保留；4 对正常连接 + Tourian 结局 + legacy_quirk |
| `OpenEdge` | `source:RoomCellRef, direction:ScrollDirection, target:Option<RoomCellRef>, target_cell:Option<(u8,u8)>, unresolved:Option<UnresolvedReason>` | 无门邻格开放过渡（静态派生候选，见 §4.5） |
| `RoomGraph` | `door_edges, elevator_edges, open_edges` | 显式连接图（规则无关查询；不保证 BFS 语义） |
| `AssetRef` | `id:u16, name:String, kind:AssetKind, sha256:String, byte_len:u32, source:AssetSource, license:Option<String>, attribution:Option<String>` | v2 全局资产表条目；NES 固定 id：`0=nes.tileset.0`、`1..=5=nes.palette.0..4`、`6=nes.sprites`；项目 `1000..=65535`；blob 按 sha256 去重、逻辑 id 各自保留 source/license |
| `AssetKind` / `AssetSource` | `Tileset, Palette, SpritePage, Image, FrameTable, Audio, Other`（serde snake_case）/ `GeneratedFromRom{rom_sha256}`、`ProjectFile{path}` | v2；NES 生成资产 `license=None`，项目资产 license/source 必填 |
| `FrameTable` / `Frame` / `FrameElement` / `BBox` | `FrameTable{name, frames}`、`Frame{name, elements, bbox}`、`FrameElement{asset:u16（6=NES 精灵页或 >=1000 项目 SpritePage）, index:u16（<256，bit8 保留给 SMALL_SPRITE_FLAG）, palette:u8, x:i32, y:i32, flip_h:bool, flip_v:bool, layer:i32}`、`BBox{x,y,width,height}` | v2 现代帧表数值类型（归 `game-core`，无 render 依赖）；选择条件（pose/aim/shot/animation_frame/开火臂）留 `game-render-nes`，`ARM_TILES` 静态剔除由导出器展开（2026-12-31 Task 5C：`samus_modern` 208 帧/1458 元素，`aim_diag_up_<frame>`/`aim_diag_down_<frame>`/`aim_down_<frame>`（frame 0..=66 除 53；覆盖 `ObjAnimIndexTbl` 可达帧）为整帧，`layer` 为同帧元素绘制顺序（aim 帧基准元素在前、现代手臂最后）；render-nes 不再剔除手臂，帧表需在资产表登记 asset 6 精灵页否则回退 NES；frame 7 正面基准保持不镜像、手臂按朝向镜像） |
| `ModernObject` | `SaveStation{pixel_x,pixel_y}`、`MapStation{pixel_x,pixel_y}` | v2 现代交互物（首版） |
| `ConversionReport` | `rooms_converted, instances, out_of_range_cells:BTreeMap<u8,usize>, unresolved_edges, legacy_quirks, notes` | 转换计数与异常摘要；**v2 起不属于 `ContentPack`**：`convert_from_assets` 返回 `(ContentPack, ConversionReport)`，`build` 返回 `(ContentPack, BuildReport)`，报告写包外 `report.json`；等价比较只比数值统计（notes 不比较） |
| `ContentPack` | `schema_version, areas, grids, rooms, graph, assets:Vec<AssetRef>, frames:Vec<FrameTable>, checksum` | v2 版本化内容包（无 `conversion_report`）；`checksum` 为 canonical JSON 的 sha256（`canonical_json/canonical_checksum/reseal/verify_checksum/to_json/from_json`）；`validate()` 校验内部引用完整性 |
| `PowerUpSpawn` | `kind: ItemKind, pixel_x:i32, pixel_y:i32` | 逐格特项 type 2 |
| `TourianSpawn` | `Cannon{instruction_list,pixel_x,pixel_y} \| MotherBrain \| Zebetite{slot} \| RinkaSpawner{spawner}` | 逐格特项 type 5..8 |
| `SpecialSpawn` | `MapEnemy{slot,enemy_type,position} \| Mellows` | 逐格特项 type 1/3 |
| `ElevatorRecord` | `raw_type:u8, upward:bool, destination:ElevatorDestination, raw_record_index:u32` | 逐格特项 type 4（保留全部 raw） |

辅助 API：`RoomDefinition::tile(x,y)`、`block(block_x,block_y)`、`blocks()`；`AreaMapGrid::empty/cell/set_cell/instance/instance_mut`；
`ContentPack::room(RoomKey)`、`grid(AreaId)`、`validate()`（见 §6）。常量为 `CONTENT_SCHEMA_VERSION=2`、
`MAP_GRID_WIDTH=MAP_GRID_HEIGHT=32`、`DOOR_PIXEL_Y=104`、`DOOR_LEFT_PIXEL_X=16`、`DOOR_RIGHT_PIXEL_X=240`。

### 3.1 与 MZM 结构的对应（仅映射，不抄代码）

| 本格式 | MZM 参考 |
|---|---|
| `RoomDefinition`（tiles/objects/room_type/music/effect/tileset） | `RoomEntryRom`（tileset/BG props/pClipData/mapX/mapY/effect/musicTrack 等）静态模板字段 |
| `RoomInstance`/`CellSpecials` | `gCurrentRoomEntry` + 每格加载时的特项/实体生成上下文 |
| `AreaMapGrid`/`AreaMapCell` | 每区地图数据（`minimap.h` 32×32 / MZM 已解压地图格） |
| `DoorEdge` | 参考 `connection.h` 的 `Door`/`EventBasedConnection` 显式连接模型（`sourceRoom/destinationDoor/xStart/xEnd/yStart/yEnd` 等；仅形状参考） |
| `ElevatorEdge` | `ElevatorPair` / 电梯目的地与区域连接 |
| `RoomGraph` | 房间连接表（门/电梯/过渡）查询 |
| `BlockCell` | clipdata 16px 碰撞视图（`clipdata.h` 的 CollisionData/类型） |
| `OpenEdge` | 无门邻格过渡（旧 `scroll.rs` reference 对照派生，非 BFS 可达性断言） |

## 4. NES → 新格式转换规则（Task 3 实现，Task 4 校验）

### 4.1 房间定义（`RoomDefinition`）
- 5 区 RoomPtrs 共 193 项（Brinstar 47、Norfair 46、Kraid 37、Tourian 21、Ridley 42），每项生成一个 `RoomDefinition`；
  `width_tiles=32, height_tiles=30`（NES 默认；参数化）。
- 房间流：调色板首字节 → `base_palette`；结构段（3 字节记录直到 `$FD`/`$FF`）与 metatile 解析叠加 →
  32×30 `tiles`（每个格子 `tile_id`=最终画出的 tile id、`palette`、`passable=tile_id>=160`；与旧 `RoomLayout.cells` 字段级一致）。
- 对象段：敌 3B → `EnemySpawn`（slot=b0 高 4 位、enemy_type=b1&0x3F、special_attributes=b1>>6）；
  管道虫（type 7）→ `PipeBugHoleSpawn`；雕像（type 6）→ `StatueSpawn`；门（type 2, 2B）→ `DoorTemplate`
  （`side` 由 `b1 & 0x10`：1=Left/0=Right，`lock_kind`=b1&3；`pixel_x/pixel_y` 用固定常量；`raw_record_index`=对象段下标）。
  对象记录顺序即 `objects` 顺序。
- `RoomDefinition` **不含**逐格特项（PowerUp/特项门/电梯/Tourian/特殊生成/调色板切换）；它们属于 `RoomInstance.specials`。

### 4.2 地图格与实例（`AreaMapGrid`/`RoomInstance`）
- 每区读取 32×32 WorldMap 原始字节（NES 5 区共享同一表）→ 每区独立 `AreaMapGrid`；
  `raw_room_number` 永远保留原始字节（含 `$FF`）。
- 当 raw 非 `$FF` 且 `< 该区 RoomPtrs 长度`：`instance = Some(RoomInstance{cell, room: RoomKey{area, index}, specials})`；
  否则 `instance = None`（越界房号不算空房，保留 raw，见 §4.4）。
- 作者内容（`data/content/`，v2）：每个有实例格 `raw_room_number == instance.room.index` 且 `instance.room.area == grid.area`；`raw_only_cells` 只用于 seed 导入/越界 raw 保留；同格两列表不重叠。
- `CellSpecials` 来自该格 `SpecItmsTbl` 特项链（按 (map_x,map_y) 选择）：
  - type 2（PowerUp）→ `PowerUpSpawn{kind, pixel_x, pixel_y}`（`kind` 由旧 `ItemKind` 映射；用 `RoomPowerUpRecord` 的像素公式）；
  - type 9（特项门）→ `special_doors` 的 `DoorTemplate`（同对象段门字段，`raw_record_index`=特项记录下标）；
  - type 4（电梯）→ `elevators` 的 `ElevatorRecord{raw_type, upward, destination, raw_record_index}`；
  - type 5..8（Tourian）→ `tourian` 记录（Cannon/MotherBrain/Zebetite/RinkaSpawner 按指令列表/槽号/像素）；
  - type 1/3（handler 1/3）→ `special_spawns` 的 `MapEnemy{slot,enemy_type:byte,position:byte}` 或 `Mellows`；
  - type 10（调色板切换）→ `palette_change=true`（存在即记录，方向由进入方向运行时决定）。
- 实例数量预期（NES 转换，与 Task 4 报告的实测核对）：5×511=2555 非空格；越界房号共 277
  （Brinstar 0、Norfair 1、Kraid 50、Tourian 210、Ridley 16）→ 有效实例 2278；具体以转换器实测为准。

### 4.3 门边（`DoorEdge`）
- 对每个实例，遍历其门模板（`objects` 中 `RoomObject::Door` + `specials.special_doors`），生成一条 `DoorEdge`：
  - source = 该实例 `RoomCellRef`；side/pixel_position/lock_kind/raw_record_index 取自模板；
  - 目标格：`Left` → `(map_x-1, map_y)`（同区），`Right` → `(map_x+1, map_y)`（同区）；
    统一 resolver（v2）：越界 → `OutOfBounds`；目标格 `instance Some` → `Ok`；`raw==255` → `EmptyCell`；`raw!=255 && 无 instance` 且该区存在 `index==raw` 的房间 → `NoInstance`，否则 → `OutOfRangeRoom`（seed 277 越界格仍为 `OutOfRangeRoom`；`validate()` 要求无 target 的 DoorEdge/OpenEdge 必须有 `unresolved`；ElevatorEdge 仅在非 ending、非 legacy_quirk 时要求）；
  - 目标实例存在 → `target=Some(RoomCellRef)`；`target_side=Some(opposite(side))`；
    `arrival_pixel=Some((opposite_side 常量 x, DOOR_PIXEL_Y))`（Left 门到达目标右侧 → x=240；Right 门到达目标左侧 → x=16）。
- `DoorEdge` 键按 `(source, side, raw_record_index)` 唯一；同一实例多门记录各自保留。

### 4.4 电梯边（`ElevatorEdge`）与越界房号
- 特项表 type 4 共 11 条 → 11 条 `ElevatorEdge`（全部保留 raw）：
  `destination` 用现有 `decode_destination` 语义（`$8F`=Ending；bit7=1 上行默认 Area0、`$84`→Area1；bit7=0 下行取低半字节）；
  `ending=(raw_type==0x8F)`；`travel_screens=2`（NES 电梯两屏=±2 行）。
- 目标位：非结局时 `target_area=Some(dest)`；`target_cell=Some((map_x, map_y ± 2))`（上行为 `map_y-2`，下行为 `map_y+2`）；
  目标格实例存在 → `target=Some(...)`，否则按 §4.3 的 `UnresolvedReason` 记录。
- `legacy_quirk=true` 的两条（Norfair (22,11) `$81`、Kraid (7,18) `$81` "from Brinstar"）：保留 `source`/`raw_type`/`destination`/`raw_record_index`，
  但 `target=None`、`target_cell=None`、`target_area=None`（不构成正常可乘连接；现代默认只使用 4 对双向 + Tourian 结局）。
- 越界房号规则：`raw_room_number` 非 `$FF` 且房号不在区域房表 → `instance=None`（保留 raw、计数入 `ConversionReport.out_of_range_cells`）；
  运行时不得把 `instance=None` 当作可进入房间（Task 5 规则）。

### 4.5 开放过渡边（`OpenEdge`，静态派生候选）
- 对每个实例，按上下左右邻格（同区）生成候选：邻格无实例或越界时 `target=None` 并记录 `UnresolvedReason`；
- 是否“开口可通”与门/边界重叠规则由转换器静态对照旧 `scroll.rs`/`door.rs` 参考派生，**不作为可达性断言**
  （旧 BFS 93 格缺口来自错误启发式，不进入新格式逻辑；现代滚动/可达模型由 Task 5 规格定义）。
- 方向枚举用现有 `ScrollDirection`；`target_cell` 保留坐标。

### 4.6 房间类型/音乐/效果与资产
- `RoomType`（Start/Elevator/Boss/Save/Map）由 `AreaHeader` 起始格、特项表（it_Elevator）、Boss 事件/位置、
  存档/地图房证据综合派生（NES 无字段；转换器标注 `derived` 并在报告列明规则）。
- `music`/`effect`/`tileset`：NES 无对应字段的为 `None`（authored 由后续内容包填充）；
  能由 NES 数据派生的（如区域音乐 flag）标注 `derived`。
- 全局资产表（v2）：`ContentPack.assets: Vec<AssetRef>`（NES 固定 id 0/1..=5/6，项目 1000+）；转换器生成 NES 资产的 name/kind/sha256/byte_len/source=GeneratedFromRom{rom_sha256}/license=None；`FrameTable` 由内容源 `frames/<name>.json` 编译（数值类型，当前转换器暂空）。
- `checksum`：canonical JSON（`checksum` 置空后 serde_json 序列化）的 sha256（`canonical_checksum`/`reseal`；同输入必须同输出）；不再使用 Debug 串。

## 5. 新旧格式逻辑等价定义（Task 4 门禁）

设 D_nes 为旧加载路径（`content::load_room_layout(area,room)` 与 `RoomState::load(area,room,map_x,map_y,direction)`），
D_new 为转换器输出的 `ContentPack`。等价 = 以下全部成立且字段覆盖矩阵每项 0 diff：

1. **房间定义（193 项）**：`RoomDefinition.key == (area, index)`；`width_tiles*height_tiles == 32*30`；
   逐格 `tile_id/palette/passable` 与旧 `RoomLayout.cells` 全等；`base_palette` 与旧 `palette` 全等。
2. **逐实例特项/对象（遍历 5 区 × 32×32 = 5120 格）**：对每个旧 `RoomState::load(area,room,map_x,map_y,direction)` 成功的格，
   比较：`elevators`（11 条）、`doors`（对象段门 + 特项门，含 side/lock/位置/顺序）、`power_ups`（kind/像素）、
   `enemy_spawns`/`pipe_bug_holes`/`statues`（含像素/槽号）、`tourian`（指令列表/槽/像素）、
   `special_spawns`（MapEnemy/Mellows）、`palette_change`、房间调色板。
3. **地图格/实例**：每区 32×32 的 `raw_room_number` 与 WorldMap 原始字节全等；`instance.is_some()` 与旧路径可加载性一致；
   越界房号 277 的 raw 保留且 instance=None；实例总数 2278 与旧路径可用格数一致（以实测报告为准）。
4. **门/电梯边**：门边数与源/目标/侧/锁型/到达像素一致；未解析边的 reason 与旧路径不可达一致；
   11 条电梯 raw_type/destination/upward/ending/legacy_quirk/目标格/目标实例逐条一致（4 对双向 + Tourian 结局；2 条 legacy_quirk）。
5. **区域定义**：6 项 `AreaHeader` 字段（music_flag/enemy_damage/item_rooms/map_x/map_y/samus_y）与旧 `game_data::assets::area_header` 全等；起点格与起始房一致。
6. **开放过渡候选**：与旧 reference 对照逐条记录（不要求等于旧 BFS 可达集；不等即报告类别）。
7. **派生字段**：`BlockCell` 由 `tiles` 的 2×2 聚合规则确定性派生（性质测试：奇边、类型不一致、bit 顺序）。
8. **覆盖矩阵**：下表每个字段必须至少有一条测试/断言；`ConversionReport` 计数与实测一致；
   负向扰动（改 tile palette、删特项 map 坐标、改门锁型、改电梯 raw_type、删实例、越界 raw 越界）必须被门禁检出。

### 5.1 字段覆盖矩阵（旧 NES 数据 → 新格式）

| 旧数据/字段 | 新格式落点 | 来源 |
|---|---|---|
| `RoomLayout.columns/rows/cells` | `RoomDefinition.width_tiles/height_tiles/tiles`（`tile_id/palette/passable`） | old |
| 房间流首字节调色板 | `RoomDefinition.base_palette` | old |
| 房间流对象：敌 3B | `RoomDefinition.objects::Enemy`（slot/enemy_type/special_attributes/pixel_x/y） | old |
| 房间流对象：门 2B | `RoomDefinition.objects::Door`（side/lock_kind/固定 pixel 常量） | old |
| 房间流对象：管道虫 3B | `RoomDefinition.objects::PipeBugHole` | old |
| 房间流对象：雕像 1B | `RoomDefinition.objects::Statue`（两座） | old |
| 房间流对象：ExitSub 3B/5B | 跳过（不计入 objects；等价比较忽略） | old |
| `RoomLayout` 调色板/属性 | `TileCell.palette` / `RoomDefinition.base_palette` | old |
| `RoomState.doors` | `objects::Door` + `specials.special_doors` → `RoomGraph.door_edges` | old + derived |
| `RoomState.elevators/elevator_types` | `specials.elevators` → `RoomGraph.elevator_edges` | old + derived |
| `RoomState.enemies/pipe_bug_holes/statues` | `RoomDefinition.objects` | old |
| `RoomState.special_items`(PowerUp) | `specials.power_ups` | old |
| `RoomState.special_spawns` | `specials.special_spawns` | old |
| `RoomState.tourian_items` | `specials.tourian` | old |
| `RoomState.palette_change` | `specials.palette_change`（bool，方向运行时） | old |
| WorldMap 32×32 raw 字节 ×5 区 | `AreaMapGrid.cells[*].raw_room_number` | old |
| RoomPtrs 长度/房间号 | `RoomInstance.room` + `RoomDefinition.key`；越界→instance=None | old + derived |
| `AreaHeader` 6 字段 | `AreaDefinition` 对应字段 + `start_cell` | old |
| 区域名/起点 room | `AreaDefinition.name/start_room` | authored/derived |
| 门目标格/目标侧/到达像素 | `DoorEdge.target/target_side/arrival_pixel` | derived |
| 电梯目标格/目标实例/legacy_quirk | `ElevatorEdge.target_cell/target/legacy_quirk/ending` | derived |
| 邻格开放过渡候选 | `RoomGraph.open_edges` | derived（非可达断言） |
| clipdata/block 碰撞视图 | `RoomDefinition::block(s)`（`BlockCell`） | derived（不存储） |
| 房间类型/音乐/效果/tileset | `RoomDefinition.room_type/music/effect/tileset` | derived/authored |
| 资产引用 | `ContentPack.assets: Vec<AssetRef>`（v2 全局表，NES 固定 id/kind/sha256/source） | old(字节)/Task 3 编码 |
| 房间/格/边计数与异常 | `ConversionReport`（包外报告；数值统计参与比较，notes 不参与） | derived |
| 内容包哈希 | `ContentPack.checksum`（canonical JSON sha256，非 Debug 串） | derived（Task 3 计算） |

**仍为 NES 派生表（暂留 game-data，不进入 ContentPack）**：区域敌人数值/动画/移动表（`enemy_*` 系列）、
密码表（`password`）、标题/音频流表（`music_*`/`song_stream`/`sound_*`）、Samus 图形/调色板表（`gfx_*`/`palette_*`）、
ROM 文本/流程表；迁移归属与期限见 Task 5 规格（逐步转为 authored/语义内容，或在 Task 6 记录退役）。
**已迁入 ContentPack**：房间定义（193）/地图网格与实例（5×32×32）/逐格特项/对象/门与电梯边/资产引用。
9. **往返/确定性**：同输入两次转换输出字节/字段全等；`checksum` 稳定；如果 Task 3 提供反向投影（字段级）必须无损（canonical 字段），
   派生字段（`blocks`、`target` 解析、`OpenEdge`）不要求可逆。

## 6. 校验与查询 API（本 Task 已实现）

- `ContentPack::validate() -> Result<(), Vec<String>>`（v2）：schema 版本==`CONTENT_SCHEMA_VERSION`(2)、checksum 非空（值校验由 `verify_checksum()`/`reseal()` 负责），
  全局资产 id 唯一/name/sha256 非空、`GeneratedFromRom` id<1000 且 rom_sha256 非空、`ProjectFile` id>=1000 且 path/license 非空；
  帧表 name 非空且唯一、表内 frame name 非空且唯一、`FrameElement.asset` 必须存在于资产表、`kind=SpritePage`、`asset==6 || asset>=1000` 且 `index<256`、bbox 宽高非零；`RoomDefinition.tileset` 若为 Some 必须存在于资产表；
  房间 key 唯一且 index∈`0..=46`∪`128..=254`、尺寸 `32×30` 且 tiles 长度匹配、门模板位置常量与 side 一致；
  网格宽高/长度一致、实例 cell 自洽且 `instance.room.area==grid.area`、`raw_room_number==instance.room.index`、
  实例引用存在房间；`areas` 的 `start_cell` 必须有实例且 `start_room==instance.room` 且房间存在、area 不重复；
  门/电梯/开放边 source/target 均为已有实例（无 target 必须带 `unresolved`；电梯仅 `!ending && !legacy_quirk` 要求）；
  错误输出确定性顺序（`Vec<String>`）。`validate()` 不比较 checksum 值（由 `verify_checksum()`/`reseal()` 负责）。
- 单测（`content::format` 共 7 项）覆盖上述规则（含帧表/资产引用、房间 32×30、RoomKey 区间、areas start 实例一致）。
- `RoomDefinition::tile/block/blocks`；`AreaMapGrid::empty/cell/set_cell/instance`；`ContentPack::room/grid`。
- 单测（`content::format`）：block 2×2 子掩码与类型聚合、奇数边界、网格 raw 保留与越界 instance=None、
  fixture `validate()` 通过、断引用/缺 checksum/格数不符被拒绝。

## 7. 所有权与后续

- 所有者：`crates/game-core/src/content/format.rs`（`game-core::content::format`），`content/mod.rs` 重导出。
  不新增 domain/engine 层；不依赖 `game-data`（转换器在 `pack-tool`，`game-data` 保持独立防循环）。
- Task 3 已实现（`crates/pack-tool/src/convert.rs` + `crates/game-core/src/room.rs::room_template_objects`）：
  `convert_from_assets()` 生成 `ContentPack`（193 房间定义、5×32×32 网格、2278 实例、越界统计 Br 0/Norfair 1/Kraid 50/Tourian 210/Ridley 16、
  11 电梯边含 2 legacy_quirk + 1 ending + 8 正常连接、门边/开放边、确定性 checksum、`validate()`）；`game-data` 保持独立、不接运行时；
  `RoomType` 当前仅派生 Start/Normal（其余由 Task 5/后续 authored 细化）；`music`/`effect`/`tileset` 为 None。
- 后续：Task 4 `content-equivalence` 门禁（`data/status/baselines/content_equivalence.json`，缺 ROM 显式 SKIP+生成命令+synthetic 常跑）；
  Task 5 运行时切换 + `SaveSnapshotV4` + 渲染适配（§3.4 计划）；Task 7 现代化地图暂缓。
- 本 Task **不接运行时**：现有 `RoomState`/`load_room_layout`/`Sim` 行为不变；Task 5 才切换。

## 8. 2026-12-31 schema v2 更新（Task 4.5，进行中）

- `CONTENT_SCHEMA_VERSION = 2`；`serde`/`serde_json` 为 `game-core` 必需依赖（Task 5A 复核起，不再有 feature 门控；`--no-default-features` 必须可构建），提供 `canonical_json`/`canonical_checksum`/`reseal`/`verify_checksum`/`to_json`/`from_json`；codecs 相关类型（`AreaId/RoomKey/DoorSide/DoorKind/ElevatorDestination/ItemKind/MusicId/ScrollDirection/StatueKind`）均 derive `Serialize, Deserialize`。
- 新增：`ModernObject`、`RoomDefinition.modern_objects`、`AssetKind`、`AssetSource`、`AssetRef` 全字段、`FrameTable/Frame/FrameElement/BBox`；`ContentPack.assets` 改为全局 `Vec<AssetRef>` 且 `conversion_report` 移出包；`ConversionReport` 仍定义于 `format.rs`（包外报告）。
- 资产 id：NES 固定 `0=nes.tileset.0`、`1..=5=nes.palette.0..4`、`6=nes.sprites`；项目 `1000..=65535`。`convert_from_assets()` 产出 7 条 NES 资产（sha256/byte_len/`GeneratedFromRom{rom_sha256}`），`checksum` 由 `reseal()` 计算。
- resolver：`AreaMapGrid::resolve_cell_target(x,y,room_exists)` 与 `ContentPack::resolve_cell_target(area,x,y)` 采用 §4.3 新分类（instance→Ok；raw==255→EmptyCell；raw!=255 无 instance 且该区存在该 index 房间→NoInstance；否则→OutOfRangeRoom）。转换器内部传 `usize::from(raw) < room_count` 以保持 seed 越界分类；作者内容/运行时用 `ContentPack` 房间集合判定。
- 验收：`crates/game-core` 7 个 format 单测 + `crates/pack-tool` 7 个转换/等价单测通过；`content-equivalence` 比较 v2（schema=2，checksum `04d74e24718d48229b8b6844634bfa60b811a99a14ad4f25d06a3efe8dab53cd`，rooms=193/instances=2278/door_edges=1386/elevator_edges=11/open_edges=9112/legacy_quirks=2/unresolved_edges=3604/comparisons=15835，0 diff）；v2 基线在 Task 4.5 重算并单独 commit 说明。内容源编译/import-nes/build/asset provider/`content-boundary` 门禁/`content-pack-format.md` 为 Task 4.5 后续切片。

## 9. Task 4.5 落地记录（2026-12-31）

- `ContentPack` 增 `frames: Vec<FrameTable>` 并纳入 validate/canonical checksum；schema v2 与 `convert_from_assets() -> (ContentPack, ConversionReport)` 已由 `144c05cf`/本任务提交落地。
- 内容源、编译、构建与包格式已实现于 `crates/pack-tool/src/{source.rs,build.rs,graph.rs,main.rs}`、`crates/game-core/src/content/pack_format.rs`（Task 5A 起）：作者源 `data/content/`（manifest.json + rooms/<area>/<index>.json + maps/<area>.json + areas/<area>.json + tilesets/<id>.json + frames/<name>.json + assets/）、seed `import-nes --out target/seed/`（单文件 content.json + 树，确定性、不入库）、`build --profile dev|release --content … [--seed …] [--rom …] --out target/content`；dev bundle 与 release `content.pak` 解码同一 `ContentPack`；`BuildReport` 写包外 `report.json`。
- 验证基线：`content-equivalence` 升 schema v2（`checksum=b2044a879d4cadade9c8e444bff2f7eb6b6e4e9d179400ddc0eabb72975a170d`，193 房/2278 实例/1386 门边/11 电梯边/9112 开放边/2 legacy/3604 unresolved；Task 4.5 verifier 收口：`AssetKind` serde snake_case、等价参考独立 tile/palette 解码、`PackIndex` 版本/严格校验）+ 1127 单测；`content-boundary` 门禁（单独 gate commit）。
