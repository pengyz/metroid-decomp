# 阶段 2 切片 S2 规格：世界与呈现（room / scroll / door / elevator / HUD）

> 状态：**草稿**（待独立规格复核 `v-spec2-s2`；通过后作为 S2 实施唯一行为口径并同步状态）。
> 上位：[开发规划](../design/modern-rewrite-development-plan.md) §5 切片 S2；[现代重制宪章](../design/modern-rewrite-charter.md)。
> 前序：[阶段 2 切片 S1 规格](stage2-slice1-player-weapons.md)（玩家/武器/输入/第一房间）。
> 规范性来源：本文件 §4，加上 §9 列出的既有规格/取证/旧核心文件与 ROM 反汇编证据；未列出的细节以旧核心冻结实现 + `refs/m1disasm` ROM 行为为准，二者冲突时 ROM 为最终真相。旧核心只是参照物，不是正确性背书（用户 m18418）。

## 1 范围与出口

### 1.1 本切片的范围

1. **世界与房间状态**：区域/房间身份、世界图（32×32 room 号表，`0xFF` = 无房）、当前房间负载与任意房间载入、房间结构流/属性表/调色板属性、可破坏瓦状态、门/电梯/调色板切换等世界类特殊物品记录的消费。房间数据布局、对象类型码、`$F0-$F4` 属性命令、`$FD`/`$FE`/`$FF` 语义、`SetupRoom` 加载链遵循既有 `room-data-format.md`、`room-structures.md`、`room-load-cycles.md` 与旧 `world/room_load.rs`（ROM 为准）。
2. **滚屏与相机**：横向列流（`ScrollLeft/Right` → `CheckUpdateNameTable` → `EndOfRoomHorizontal` → `UpdateNameTable` → `ToggleNameTable`/`GetRoomNum`），竖向滚动（电梯路径），`ScrollX/Y`、`ScrollDir`、`MapPosX/Y`、屏幕逻辑名表与相机不变量，以及载房/切房跨越 tick 的绘制让出（`drawroom-yield.md`、`room-load-cycles.md`）在需要时对齐帧边界。
3. **门**：门记录的槽位/侧/锁类型、门瓦封闭与打开、玩家进门的 `SamusEnterDoor`/`ScrollDoor`/`SamusDoor` 行为链、横向/竖向门过渡（含居中的竖滚门 `L8B6D` 分支）、门外推离（`MoveOutDoor`）与门滚动期间的房间切换。投射物命中门的通路（门砖/门对象）从 S1 `WeaponSystem` 接入世界门系统（替换 S1 的“0x4E 门瓦视作普通固实碰撞”占位语义），不引入敌人/雕像语义。
4. **电梯与区域切换/转场**：电梯对象记录（房间流 type 4 / 特殊物品 `it_Elevator`）、`ElevatorType` 的区/结局编码、十态电梯状态机（含 `ElevatorD8BF` 换区、调色板/屏显/淡入淡出）、玩家 `Elevator` 动作与 `SamusElevator` 双轴滚动、换区时的区域指针/调色板/名表切换。`0x8F`（结局）只产生语义上的“进入结局流程”请求，由 S5 流程切片消费（S2 不实现结局演出/结局分类）。
5. **HUD 语义**：`DisplayBar` 40 字节条、生命两位数字、导弹三位/图标/擦除分支、逃生计时（仅当状态存在时）、能量罐满/空图标与图标槽递减、资源显示分支按 `game-core/src/ui/hud.rs` 与 ROM（`ui/hud.rs` 冻结参照）。S2 不产生逃生计时/能量罐升级的事件来源（属 S5/S4），但 HUD 语义模型与渲染投影须能表达这些输入并在被提供时按 ROM 显示。
6. **呈现**：语义场景投影（当前房间/滚动视口背景格 + 玩家/门/电梯/HUD 精灵 + 调色板）接入 `game-present`/`game-present-nes`/`game-shell-pc::modern::build_scene`；`--contract-shots` 在 S2 检查点输出真实房间/调色板/HUD 截图用于像素 smoke；`game-present-nes` 及 `game-data` 公共 API 保持兼容（旧核心与阶段 1 继续通过）。
7. **契约扩展**：新增 §5 列出的世界状态字段（9 个）、新契约场景（`s2-s2-*`）、mapping_version 重算与旧 22 场景 oracle 重采（语义 body 不变、仅 header 变）、旧 legacy 基线不回归。S2 **不新增事件**（`door_opened`/`elevator_used` 保持 schema 预留、不注册进 observation_map；门/电梯验证用新字段 + `player.action` + `room_entered`/`area_changed`）。

### 1.2 不在本切片范围

- **S3 敌人/投射物**：敌人 AI、敌人生成/碰撞/受伤、Boss、雕像破坏、敌投射物、投射物冻结敌人物体的语义（S1 已保留 `freezes_enemies` 字段与 `mark_enemy_hit` 接口供 S3）。房间流中的敌人对象记录只按数据格式解析跳过，不生成敌人实体；S2 场景必须避开与敌人/敌人的可观察交互（初始房敌人对象存在但其行为不在 S2 保证内——见 §7 与 S1 findings）。
- **S4 道具与进度**：可拾取道具、弹仓/能量罐/能力提升、Boss 物品结算、地图/状态菜单等；特殊物品记录中仅消费门（type 9）、电梯（type 4）、调色板切换（type $A）用于世界转场，其它类型解析保留不生成实体/不结算。
- **S5 流程完备**：密码系统、结局流程（含 `0x8F` 的电梯结局演出/结局分类）、继续/重生/Game Over 完整流程、Boss/雕像/桥/Tourian 逃逸等内容；S2 只需 `0x8F` 的请求语义（一个 outcome/过渡请求）与 S1 `Outcome::GameOverRequest` 不回归。
- **S6 音频**：音频语义、APU 行为、音乐触发（门蓝+换音乐锁等只记录/保持“需换音乐”语义而不实现音频合成）。
- **现代化/Stage B**、性能优化、跨平台扩展；**阶段 2 整体出口**（T1 any% 到结局/默认内核切换/旧核心删除）不在本切片完成判据内。

### 1.3 切片完成判据（S2 出口）

1. 新领域/新内核语义实现并通过单测（房间载入/世界图/滚屏列流与相机不变量/门/电梯/区域切换/HUD 语义/呈现投影），确定性（同 tick 序列重放同结果）。
2. §5 的 9 个新契约字段全部 `verified`、规则注册、oracle/impl 投影一致；4 个新 `s2-s2-*` 场景（§5.4）`run --kernel modern --runs 3` 全 `match`、无 `not_covered`、每侧 3 次流 sha 唯一。
3. 旧 22 场景（16 旧 + 4 S1 + 2 旧电梯/门等，见 §5.5）在新 mapping_version 下重采 oracle 后 body 语义不变、T2 不回归；legacy 11 场景首分歧/未覆盖与阶段 0 基线一致（旧核心/比较器未改）。
4. `gates/cli.py check` PASS（当前 PASS=26/FAIL=0/SKIP=3/TOLERATED=1；因测试数/基线更新产生的差值按只升记录）；strict 目录 architecture-boundary strict=0、dependency-direction violations=0；不新增环境钩子、无平台依赖；旧核心冻结未改；`game-data`/`game-present-nes` 公共 API 兼容；S1 全部测试不回归（基线只升）。
5. S2 截图/像素 smoke 有记录（`--contract-shots` 在 S2 场景检查点 + 单元测试场景元素断言），l4/all 重跑并记录既有失败（如 SELFTEST T1⑥）；不新增 pixel-perfect 自动门禁作为唯一验收，用户看录屏的阶段 2 整片验收留待阶段 2 出口。
6. T1 any%（28,690 帧）记录到 S2 可表达范围：事件/字段读数（`player_shot=42` 等既有计数不变）、房间/滚动覆盖与已知首分歧或未覆盖缺口显式登记（不伪造 `ending_reached`，不宣称 T1 通关）。
7. 每 Task 独立 verifier pass 后才合并；S2 出口经 `v-stage2-s2-exit` 独立复核 pass；文档/退役账本/计划/findings 同步（S2 帧/读数写入 finding；ledger §4 S2 单元标记“新内核已替代、旧实现冻结待阶段 4 删”）。

## 2 架构与边界

| 归属 | 职责 | 约束 |
|---|---|---|
| `game-domain` | 世界/房间/滚动/门/电梯/HUD 的语义类型（`ScrollDirection`、`DoorSide`、`DoorKind`、`ElevatorPhase`、`ElevatorDestination` 等，名称可调整） | 无 I/O、确定性；禁止平台依赖与 NES 标识（无 ppu/nametable/address 之类命名） |
| `game-sim` | `world`/`room`/`scroll`/`door`/`elevator`/`hud` 语义、`Sim` 集成、从 `game-data` 加载房间与对象数据、可破坏瓦持久化、契约所需的语义投影 getter | 无平台 IO/环境变量/时钟；room/door/elevator 行为的唯一实现落点；不依赖 `game-core`；strict 目录下禁止 NES 标识符与十六进制地址字面量；确定性 |
| `game-present` | 既有 `Scene`/`TileGrid`/`Sprite`/`Renderer` 中立呈现接口（如需扩展须向后兼容） | 不依赖 NES；不写业务规则 |
| `game-present-nes` | 保真像素后端：动态 GFX 选择/调色板/房间名表/精灵/HUD 语义投影到 256×240 帧；`--contract-shots` 所用渲染 | 保持现有公共 API 与旧核心兼容；NES 图形细节限制在本 crate + `game-data` 数据层；不改旧核心依赖 |
| `game-shell-pc` | `build_scene(sim)` 将真实房间+视口+精灵/HUD 投影为 `Scene`；契约 observer 世界字段投影；`run_scripted_modern` 兼容 | 不把 NES 概念带进 `game-sim`/`game-domain`；legacy 路径不动；`--kernel modern` 才启用 S2 行为 |
| `tools/contract` + `data/contract` | observation_map 新字段（evidence/规则）、mapping_version 重算、oracle_adapter 字段派生、场景校验/检查点、oracle 重采；不新增事件类型 | 不改比较器/容差/阈值语义；旧 22 场景语义保持；`--kernel modern` 新行为可被 T2 观察；契约向后兼容（新字段 `since:"s2"`） |

**硬约束**：① strict 目录（`game-domain`/`game-sim`/`game-present`）无 NES 标识符（如需位语义命名，用领域词），无 0x 地址区间字面量，无 `std::env::var*`；② 新内核坐标采用语义化世界/视口模型，契约投影必须满足 oracle 字段定义（见 §5.2）；③ 旧核心（`game-core`）冻结只读参考，不修改不删除，现默认 `--kernel legacy` 不变；④ 不修改 `gates/` 判定逻辑/比较器阈值/白名单；⑤ 每步独立 verifier 只读复核，pass 才记录与合并；⑥ 文档更新与规格/计划一致性；⑦ 新增 `game-domain`/`game-sim` 逻辑须有可运行测试且验证不通过不得声称完成。

## 3 语义领域模型（名称可调整，行为以 §4 为准）

- `ScrollDirection { Up, Down, Left, Right }`：内部语义枚举；旧 `ScrollDir` 字节映射在契约/装载边界完成（`0 Up, 1 Down, 2 Left, 3 Right`）。
- `Viewport { scroll_x: u8, scroll_y: u8, map_x: u8, map_y: u8, direction: ScrollDirection }` 或在 `Camera`/`WorldState` 中同构表达：`scroll_x/y` 是当前视野像素偏移，`map_x/y` 是世界图房间格坐标；二者不变量由滚动/切换规则维护（`ScrollX` 是当前列内偏移而不是地图 x，旧核心 `Camera` 即如此）。
- `WorldState`：`area: AreaId`、`room: Option<RoomKey>`、世界图查询结果、当前房间负载状态、`door_state`、`elevator_state`、`hud` 等；由 `Sim` 持有并与 `Player`/`WeaponSystem` 同 tick 协作。
- 门语义类型：`DoorSide { Left, Right }`、`DoorKind { Red, Blue, Missile, BlueWithMusicSwap }`、门的内部运行状态（沿旧 `UpdateAllDoors`/`SamusEnterDoor` 的语义状态；不得直接把 NES 地址/槽映射为领域字段）。
- 电梯语义类型：`ElevatorPhase`（空/Idle/ScrollXToCenter/Move/ScrollY/FadeOut/…/Stop/换向的语义命名，10 态）、`ElevatorDestination { Area(AreaId), Ending }`、方向/类型位编码在装载边界转为语义；`ElevatorState`。
- 特殊物品装载：门 type 9、电梯 type 4、调色板切换 type $A 从 `game-data::parse_spec_items` 结果转为语义对象；其余类型保留解析但不构建实体。
- HUD 语义模型：`Hud { health, missiles, max_missiles, energy_tanks, escape_timer: Option<...>, ... }`（输入源取自 `Player`/世界状态，未来 S4/S5 可填能量罐/逃生）；UI 呈现为 §4.8 的语义元素（文本/图标/位置），不持有原始 OAM 缓冲区。
- 房间负载：`RoomLayout` 扩展或 `WorldState` 持有当前房号、世界图邻接、结构格/属性/可破坏覆盖、门/电梯对象、特殊物品结果；`destroyed_tiles` 语义从 `WeaponSystem` 暂时过渡到 `WorldState`（见 §7）。

## 4 模拟规则（R-*）

> 每条规则的行为权威是既有规格/取证 + ROM 反汇编；本节固化范围、判据与已知易错点，不复抄全部逐帧细节。实现时在对应模块单测 + 场景 + findings 中回填证据。

### 4.1 房间与载入

- **R-ROOM-1（房间身份与名称）**：一个房间 = 一张 32×30 格名表；房间流 `palette → 结构流（3B 记录）→ [$FD] → 对象记录（2–3B）→ $FF` 没有宽高/滚动范围/对象数字段。`$FD` 可选，`$FE` 空占位，`$FF` 结束；`$F0-$F4` 为“房号作命令”逐行属性表写入。载入链遵循 `SetupRoom`（`RoomNumber` 先写目标，处理 `$FE`/`≥$F0`/正常房间：删屏外对象→扫特殊物品→RoomPtr→RoomPalette→选 RoomRAM→InitTables→DrawRoom 结构与对象段）；`RoomNumber` 的中间值/延迟写入必须与旧 `CheckUpdateNameTable`/`SetupRoom` 时序一致（`door-transition` 场景曾观察到 `09→FF→17→F1→F2→F4→FF` 正是此链，非门过渡）。证据：`room-data-format.md`、`world/room_load.rs`、`refs/m1disasm/SRC/prg7_engine.asm:8673`（载房链的 RoomNumber 中间写阶段）、S1 findings 引用。
- **R-ROOM-2（世界图与邻接切换）**：世界图是 32×32 的 room 号表，`0xFF` 表示无房/不可进入；切换时由 `MapPosX/MapPosY` ±1 查询邻格（越界/无房回退，不得进入）；`GetRoomNum` 写 `RoomNumber`（`$5A`）并作为 `room_entered`/`world.room` 观察来源。大房间由多张名表经 WorldMap 邻接与门/滚动拼接，不存在“滚动范围”字段；房间宽高由当前视图 + 邻格规则决定。证据：`world/camera/mod.rs`、`room-data-format.md`、`constants_ram.asm` map 字段。
- **R-ROOM-3（结构流/属性与碰撞）**：结构解码/属性表/元图块 2×2 几何按既有 `room-structures.md`/`game-data` 解析保留；新内核制作 32×30 语义 `RoomLayout` 时必须保持格坐标、属性调色板规则与可通行判定与旧核心/ROM 一致（起始房 S1 已对齐；其它房必须验证）。不把 ROM 数据/表实现细节写进 strict 领域模型（数据解析在 `game-data`，领域只接收语义结果）。
- **R-ROOM-4（特殊物品记录）**：对 `game-data` 已解析的特殊物品表，消费 type 9（门）、type 4（电梯）、type `$A`（调色板切换）用于 S2 世界对象/转场；其余 type 记录仅解析保留（待 S3–S5）。门/电梯记录的坐标/方向/类型必须按规格与旧 `world/room_load.rs`/`door.rs`/`elevator.rs` 语义放置，重复/边界/槽位耗尽行为按旧核心/ROM（不擅自新增规则）。
- **R-ROOM-5（可破坏瓦持久性与重载）**：S1 的 `destroyed_tiles` 只记录在 `WeaponSystem` 且不写回房间；S2 必须把可破坏/门/属性写回整合到当前房间负载，并在重载房间/换房时按旧核心行为重建（重置/保留条件按旧 `SetupRoom`/`TileBlast` 与场景验证）；投影/碰撞读取当前房间格状态。不得以“旧 S1 什么都不销毁”作为 S2 契约。
- **R-ROOM-6（载房与切房的帧让出）**：`DrawRoom`/切换的跨 tick NMI 边界与 `drawroom-yield.md` 契约、`room-load-cycles.md` 的 work cycles 分项决定游戏可见的黑暗窗/冻结帧/继续点；S2 新内核必须按 specs/ROM 的 tick 边界产生相同可见状态（以 T2 场景检查点与 oracle 字段为准）。若某段未实现不得假设为 0 成本；任何简化记 finding 并标为非保证（不能作为通过依据）。

### 4.2 滚屏与相机

- **R-SCROLL-1（相机不变量）**：`ScrollX/Y` 是当前视野像素偏移，`MapPosX/Y` 是房间走廊列/行号，`ScrollDir` 是方向语义（0 上/1 下/2 左/3 右）；四者由横向列流/竖向滚动/换房规则同步更新，禁止直接独立改一个。内部可用语义 `Viewport`，但契约投影（§5）必须还原 oracle 观察值（像素坐标与地图格）。
- **R-SCROLL-2（横向列流与房间切换）**：横向滚动由 `ScrollLeft/Right` 推动，`ScrollX` 到列边界/名表边界时 `CheckUpdateNameTable` 触发列流（`EndOfRoomHorizontal` 防重、`UpdateNameTable` 从 RoomRAM 取列、`ToggleNameTable` 切名表、`GetRoomNum` 查世界图邻格并写目标房）；到房间边界按世界图进入相邻房（门/走廊），无邻格则回滚不可切换。所有列/名表/坐标转换遵循旧 `world/camera/mod.rs`/`scroll-*` 规格，`camera-scrolly-audit` 的竖滚记录说明 `ScrollY` 并非总为 0；列流时序与旧核心差异以 ROM 为准（旧 `end_of_room` 漏 `TempScrollDir` 一类修复必须在 S2 新内核正确，不能复制旧缺陷）。
- **R-SCROLL-3（竖向滚动）**：仅电梯路径产生竖向滚动（`elevator-evidence`/`vertical-scroll-y-offset`）；新内核需按 ROM `UpdateElevator`（`07:D7B3`）相位实现竖向滚动/淡出/位置，不得沿用旧 `iter_wait` 近似（旧有 2px 偏移）；竖向滚动与 `ScrollY`、Samus/Elevator 位置和边界语义按旧规格 + ROM。
- **R-SCROLL-4（视口与呈现）**：背景场景由当前房间名表 + 视口偏移/滚动、调色板属性生成 32×30 可见格，动态瓦/调色板/精灵按 §4.8 投影；在滚动/切房中逐 tick 的可见画面更新必须不产生旧核心未有的空洞/错位（以 `--contract-shots` 与像素 smoke 记录）。

### 4.3 门

- **R-DOOR-1（门记录与槽位）**：房间流门对象 2B：高半字节槽号 + 低半字节类型码 2；第二字节 bit4 侧（0 右/1 左）、bit1–0 门型、bit7/bit5 固定（不读）；门位与槽/名表/封门瓦按既有 `doors-elevators.md`、`world/door.rs` 与 ROM 初始化（含 `DoorSlots`、左右门封砖 `$02/$01`、名表 `hi` 规则）。特殊物品 type 9 门同样纳入世界门。
- **R-DOOR-2（锁类型与投射物开门）**：蓝门（含蓝+换音乐）不查道具直接开；红门与十发导弹门查 `pu_MISSILEDOOR` 持有记录（其坐标/左右门共享语义见 `doors-elevators.md`）；未持有→保留锁定，持有→打开/播放开门。`door_opened` 事件未在 S2 注册契约（行为由字段/场景观察），但门对象状态与渲染必须按旧核心；S2 需接入 S1 `WeaponSystem` 的投射物撞门瓦/门对象路径（S1 把 `0x4E` 当普通固实），命中门的事件/开门逻辑与旧 `SamusProjectileHitDoorOrStatue` 语义一致；S1 原有场景不受影响。
- **R-DOOR-3（进门）**：`SamusEnterDoor` 在 `DoorEntryStatus==0` 且 `SamusDoorData!=0` 时：`DoorDelay=18`、`DoorEntryStatus|=0x80`、`Samus.status=sa_Door(0x0C)`、`SamusDoorData=(old<<4)|old.status`（`$A0→1`、`$A1→2` 的出门/滚动语义）。S2 `Player` 在进入门过渡时产生/消费 `EnteringDoor` 动作与状态；对玩家动作/禁输入/位置的影响按旧核心/ROM。
- **R-DOOR-4（滚动换房）**：`ScrollDoor` 按 `DoorEntryStatus` 1 右/2 左/3 下/4 上驱动滚动；横向到 `ScrollX==0` 调 `DoOneDoorScroll`（`DoorDelay=0x20`、`SamusDoorData` 进位/`DoorScrollStatus<3` 决定 `ToggleScroll`、写 `MirrorCntrl`、`DoorEntryStatus=5`）；竖向门若房已居中（`ScrollY==0`）必须走 `L8B6D` 分支（`SetDoorEntryInfo(X=4)`→`VerticalRoomCentered` 清门挡、按 `Samus.x.bit7` 选 X=1/2、`ToggleScroll`（`ScrollDir^=3`、`MirrorCntrl^=8`）、写 `DoorEntryStatus=X`，最终 `X|0x80`），不得复制旧 Rust 留 `$84` 错向缺陷；切房在滚动边界按世界图邻格写 `MapPosX/Y`、切名表、`SetupRoom`，`RoomNumber` 与名表更新时序按旧/ROM；`MapPos` 写与门挡同步。
- **R-DOOR-5（出门）**：`SamusDoor` 在 `DoorEntryStatus>=5` 且 `DoorDelay` 到 0 时清 0x80/删屏外敌与门/恢复 `Samus.status=SamusDoorData&0x0F`/清 `SamusDoorData,DoorEntryStatus`→`MoveOutDoor` 推 1px 到边界（左右/上下按旧核心；越界 `ToggleSamusHi` 语义），门瓦重封/开启状态沿用旧核心/ROM。S2 需让 S1 的 `Player` 动作状态在出门后回到正常 Stand/Run 等并保留物理连续性（沿旧 `sa_Door` 返回语义）。
- **R-DOOR-6（与敌人/门的删除边界）**：S2 不实现敌人；但门过渡中的“屏外对象删除”需要世界里对象槽/门槽的状态语义一致（只处理本切片拥有的门/电梯对象，敌人对象无实体时按不存在处理并在 T2 中避免）。门删除/重扫规则遵循旧 `world/door.rs`（`doors_remove_if_offscreen` 等），不得新造简化。

### 4.4 电梯与区域切换/转场

- **R-ELEV-1（电梯对象与类型）**：房间记录 type 4 与特殊物品 `it_Elevator` 生成电梯；`ElevatorType` 编码：下行 bit7=0→目的区低半字节（`area = 低半字节` / `InArea=$10|low`），上行 bit7=1 默认 Brinstar、仅 `$84`→Norfair、`$8F`→结局请求；`$81/$82/$83` 上行低半字节忽略落 Brinstar（A 级）。`0x8F` 只触发语义结局请求（S5 消费），当前 S2 可暴露为 outcome/请求而不实现结局演出。
- **R-ELEV-2（十态状态机）**：按 `doors-elevators.md` 与 ROM `UpdateElevator`（`07:D7B3`）/旧 `world/elevator.rs` 语义实现十态（Idle/ScrollXToCenter/Move/ScrollY/FadeOut/区切换/淡入/Move/Stop/换向）；交互触发（Samus 站上 + 上/下）与玩家居中、`Elevator` 动作、`SamusElevator` 仅在 Move 相位接管、上下边界 `ToggleSamusHi`；换区设置 `InArea`、区域指针、调色板切换（`AreaPaletteToggle` 表、`PaletteDataPending` 就地兑现/顺序）、Screen off/on/NMI 影子初始化、销毁旧世界对象、淡入；修旧实现的 `iter_wait` 相位近似与 `AreaPaletteToggle`/NMI 调色板覆盖 bug（按 `elevator-evidence.md` 新证据），相位/帧对齐以 oracle 证据为准。
- **R-ELEV-3（电梯滚动视觉与 2px 修正）**：竖向滚动时 Samus/Elevator 坐标、背景滚动、淡出淡入与旧/ROM 一致；旧 `vertical-scroll-y-offset` 的 2px 偏差在 S2 新内核须不存在（以场景检查点验证）。
- **R-ELEV-4（电梯与门/世界协作）**：电梯换区后的世界图/房间/门/HUD 状态按旧核心/ROM 重建（区域调色板/GFX/名表）；电梯期间门系统与滚动不冲突（旧 `ScrollDoor`/`DoorEntryStatus` 清洁语义）；S2 不实现区域音乐/音频，只保留所需“换区已发生/调色板已换”的世界语义。

### 4.5 HUD

- **R-HUD-1（DisplayBar/图标语义）**：`DisplayBar` 40 字节条、生命两位数字（低位/高位 nibble 顺序）、导弹三位/图标/无导弹擦除分支、能量罐满/空图标（tile `$6F/$6E`，X 起始 `$40` 每罐减 `$0A`，满罐数决定）与 `$5B` 精灵页位置推进；按 `ui/hud.rs` 与 ROM 取证。S2 不产生能量罐变化/逃生计时事件来源，但 `Hud` 模型接收相关状态并按 ROM 显示；投影到 `Scene` 的 sprite/tile 位置须与旧 HUD 语义一致（语义断言）。
- **R-HUD-2（与呈现的边界）**：HUD 精灵/文本属于呈现语义，不把 OAM 字节缓冲写进 `game-sim`；`game-present-nes`/shell 将 HUD 语义元素转为可见像素（调色板/瓦/精灵）；`--contract-shots` 截图须包含真实 HUD；用户可读性与像素 smoke 记录于 findings。
- **R-HUD-3（资源/状态显示）**：`player.health` 等契约字段仍来自 S1 语义；HUD 不改变游戏逻辑，只做投影。若后续切片接入能量罐/逃生计时，HUD 输入模型扩展须保持 S2 显示行为。

### 4.6 呈现（语义场景 → 像素后端）

- **R-PRES-1（场景投影）**：`build_scene(sim)` 从当前世界/房间/视口/玩家/门/电梯/HUD 生成 `Scene`：背景 32×30 格（含视口滚动后的可见瓦/调色板属性/动态可破坏/门状态瓦），精灵列表（玩家、门、电梯、HUD 等可见元素），背景/精灵调色板与 backdrop。禁止以固定 Brinstar 调色板/固定 GFX 代替动态房间/区域数据；S1 `s1-*` 截图与既有场景语义不得回归。
- **R-PRES-2（GFX/调色板装载）**：按 `graphics-pipeline.md` 的语义需求装载当前区域/房间所需 CHR/图案与调色板请求（只通过语义数据/`game-data` 边界，不把 NES 细节写入 strict 域）；`game-present-nes` 支持动态图案/调色板和 256×240 帧输出，保持现有公共 API/旧核心调用兼容；不追求逐像素自动化门禁但给出 `--contract-shots` 与用户可观的 smoke 证据。
- **R-PRES-3（滚动/切房的可见连续性）**：滚动/切房/电梯/开门过程的每 tick 背景/精灵位置与裁切按当前语义视口更新；不得出现切房后未切换调色板/名表、滚动撕裂等旧核心未有的可见错误；以场景检查点截图与既有视觉基线记录为准。

### 4.7 时间与确定性

- 所有世界规则使用模拟帧计数（`Sim` 当前 tick）；不得依赖墙钟/随机/环境变量；同一输入/初始状态在所有平台上产生相同状态与事件。
- 旧核心/规格中的已知 quirk 与 bug 属保真保留或登记项（见 findings/规格）；S2 不改 ROM 数据/旧核心，新内核按 ROM/规格实现并记录与旧核心差异。

## 5 契约扩展

### 5.1 新增观察字段（9 个，全部 `since:"s2"`，状态 verified）

| 字段 | 规则/地址（evidence） | 语义/取值 |
|---|---|---|
| `world.scroll_x` | ram_u8 `0x00FD`（`constants_ram.asm:818`） | 视野横向像素偏移 |
| `world.scroll_y` | ram_u8 `0x00FC`（`:817`） | 视野纵向像素偏移 |
| `world.scroll_direction` | derived from ram_u8 `0x0049`（`:552`） | `0→"up"`, `1→"down"`, `2→"left"`, `3→"right"`，其余 `"other"`（规则注册于 oracle_adapter/shell） |
| `world.map_x` | ram_u8 `0x0050`（`:565`） | WorldMap 房间列号 |
| `world.map_y` | ram_u8 `0x004F`（`:564`） | WorldMap 房间行号 |
| `world.door_entry_status` | ram_u8 `0x0056`（`:571`） | 门入口状态（含 bit7/低 bit 语义，按 oracle 原值） |
| `world.door_scroll_status` | ram_u8 `0x0057`（`:576`） | 门滚动状态 |
| `world.elevator_status` | ram_u8 `0x0320`（`Elevator` 枚举首字节，`:950`） | 电梯状态机状态 |
| `world.elevator_type` | ram_u8 `0x032F`（`Elevator.data0F`，`:908`） | 电梯类型/区/结局编码 |

（`world.area` 现有 derived 以 `InArea`/`constants_ram.asm:627` 为准；新字段 evidence 同时在 observation_map 写路径/行号与规格/取证指针。字段数从 19→28；events 15 不变。）

### 5.2 oracle/impl 投影规则

- 原始 RAM 字段直接读 `RawFrame.ram[addr]`；`world.scroll_direction` 由 `0x0049` 映射字符串（与旧 `ScrollDir` 0/1/2/3 = up/down/left/right 一致），超越值返回 `"other"` 并在测试覆盖；`world.area` 等现有规则不改。
- `observation_map.json` 每个新字段 `status: verified`、`evidence` 含 `refs/m1disasm/SRC/constants_ram.asm` 行号/规格引用、`since:"s2"`、规则已注册；`capture_addresses` 自动覆盖 raw 地址；`mapping_version` 重算（新增字段/规则/证据变化→旧 oracle header 变化）。
- **旧 22 场景重采**：所有现有场景（含 T1/门/电梯/S1）在新 mapping_version 下重采 oracle；验证 body（第 2 行起）与旧 oracle 逐字节相同（只 header `mapping_version` 变），`player_shot=42` 等事件计数不变；旧 `legacy` 11 场景对照阶段 0 基线不变。若出现语义差异必须定位/修复而非接受新基线（用户 m41866 的接受例外不适用于这里有 T2 精确证据的场景；差异登记 finding）。
- 不改 `provisions` 契约（沿用 S1 允许的 5 字段与 movie_slice 限制）；S2 新场景如使用 fixtures 走现有 scenario_case 路径。

### 5.3 契约工具改动

- `data/contract/observation_map.json`：新增 9 字段（含规则/证据/`since`）；不新增 events（`door_opened`/`elevator_used` 保持未注册）；`scenarios.json` 新增 §5.4 场景；`tools/contract/{run,oracle_adapter,schema}.py`：derived `world.scroll_direction` + 字段注册/测试；`capture_addresses` 包含新 raw 地址；`run.py check` 验证新字段/场景/映射版本；shell `modern.rs` observed state 投影新字段；`tools/contract/scenarios`/inputs DSL 覆盖新 case；相关 `tools/tests/test_contract_*` 更新（字段/派生/场景/旧映射重采不变）。
- `game-shell-pc`：契约 state JSON 加 9 世界字段（仅 modern observer/`--contract-observe`）；legacy observer 仍只允许旧 9 字段/旧事件，传新字段应被拒绝并报需要 `--kernel modern`；`run_scripted_modern` 接口不变。
- `--contract-shots` 在 S2 场景检查点输出真实截图（供 pixel smoke/用户看录屏前证据），不改比较器。

### 5.4 新增契约场景（`s2-s2-*`，scenario_case，T2）

| 场景 | 内容/目的 | 观察字段（至少） | 必须覆盖 |
|---|---|---|---|
| `s2-s2-scroll` | 横向滚动：列流/名表切换/世界图邻格房间切换/相机不变量（基于可验证的输入或 T1 早期窗口；不含敌人交互） | world.area/room/scroll_x/scroll_y/scroll_direction/map_x/map_y + player.position_x/y/action | 滚动到 0 与列流、map 变化、房间加载与 room_entered、`ScrollDir` 变化；每帧字段有非平凡变化 |
| `s2-s2-room-load` | 任意房间载入链与属性表：载入目标房（如门/走廊路径），RoomNumber 中间阶段/对象/属性/调色板/可破坏瓦、重新载入 | world.area/room/scroll/map + player.position/action | 载房链的 RoomNumber/Room 状态与 room_entered；`SetupRoom`/`$F0` 属性表/WorldMap 邻接；不得只复述旧 `door-transition` 的加载链而无真实门 |
| `s2-s2-door` | **真实**门过渡：进蓝门（或可开的门）→`SamusEnterDoor`→开门/滚动→切房→出门，含门类型/锁行为与竖直/横向至少一类；必须观察门状态与 `EnteringDoor` 动作 | world.door_entry_status/door_scroll_status/scroll_*/map_*/room/area + player.action/position/health | 门入口 bit/`DoorDelay`/`DoorScrollStatus`/`door scroll`/切房/`MoveOutDoor` 全链；不得使用已证实不是门过渡的旧 `door-transition` 替代 |
| `s2-s2-elevator` | 电梯过渡：站上电梯（可带 fixtures/provisions 构造）→Idle→Move/ScrollY/FadeOut→换区（如 Brinstar→Norfair）→FadeIn→Stop；覆盖可见十个状态中由路径可达者（至少 1/2/3/4/5/6/7/8/9 中实际出现者，依 oracle 实测）与 `area_changed`/`room_entered`；结局 `0x8F` 只在单测覆盖请求语义（不伪造结局） | world.elevator_status/elevator_type/area/room/scroll_x/y/scroll_direction/map_x/y + player.action/position | 电梯十态/换区/调色板/位置 2px 修正/area_changed/room_entered；实测帧与检查点写入 findings |

- 场景命名/格式沿用 `scenarios.json` schema；新增输入 case 放 `data/contract/cases/s2-s2-*.txt`（或 `cases/` 现有位置，依仓库约定），经 `run.py check`/DSL 校验；每个新场景至少 1 个检查点且观察字段/事件覆盖非空；T2 运行 `--kernel modern --runs 3` 必须 match 且 3 次 sha 唯一。
- 新增字段覆盖要求：上述 9 字段合计被 4 个新场景覆盖（至少每字段出现在 ≥1 个 `observe_fields` 且检查点值非恒缺省）；`world.door_*` 由 door 场景覆盖；`elevator_*` 由 elevator 场景覆盖；`scroll_direction` 由 scroll/door/elevator 覆盖；`map_x/y` 由 room-load/scroll/elevator 覆盖；`scroll_x/y` 由 scroll/door/elevator 覆盖。
- 现有 22 场景不改观察合同（除非为了新字段覆盖所需，改则须说明并重采）；`provisions`/movie_slice 限制不变。

### 5.5 回归与重采清单

- 旧 16（阶段 0）+ S1 6（`s1-*`）共 22 场景：新 mapping 重采 oracle，body 语义不变（header mapping_version 变），T2 `modern` 仍 match（S1 场景零回归）；旧 4 个旧 `door/elev/leftwalk` 等 legacy 参考场景仍按 legacy 基线。
- `legacy` 11 场景：`run --kernel legacy --runs 1 --skip-oracle --build 0bc53ecb`，首分歧/未覆盖/not_covered 与阶段 0 基线一致（旧核心未改，不应有变化）。
- T1 any%（28,690 帧）：旧 oracle 新 mapping 重采 body 同；T1 事件计数（`player_shot=42` 等）不变；S2 新字段在 T1 早期窗口的任意投影可按 available 观察但非 all-frame 硬门；记录首分歧/未覆盖（S2 不实现敌人/结局时预期不全程到结局，不伪造 `ending_reached`）。
- l4/all：`l4` 172 格 PASS（不新增白名单/放宽）；`all` RC=1 仅既有 SELFTEST T1⑥ 等已登记失败；记录本次未新增失败。

## 6 工具改动汇总

- `data/contract/observation_map.json`（9 字段/evidence/since）、`scenarios.json`（4 新场景）、`cases/`（新输入 case）。
- `tools/contract/oracle_adapter.py`（`world.scroll_direction` 派生；新字段规则注册/测试；`capture_addresses` 自动覆盖）；`tools/contract/schema.py`（如 schema 新字段/`since` 校验需要，保持向后兼容）；`run.py`（如新场景/检查点/工具 CLI 需要）；`tools/tests/test_contract_{schema,oracle_adapter,run}.py` 及新增/更新测试。
- `crates/game-shell-pc/src/modern.rs`（observed state 世界字段、`build_scene` 真实场景、contract-shots）；`crates/game-shell-pc/src/contract.rs` 如需新字段/验证对照；`crates/game-present-nes`（动态 GFX/调色板/场景；保持公共 API）；`crates/game-sim`/`game-domain` 新模块与测试；无新增 crate 依赖（`game-sim` 仅用 `game-domain`+`game-data`）。
- 门禁：不改 `gates/` 规则/阈值/白名单；`rust_test_count` 基线按实际新增测试只升并写 reason（history 留痕）；`data/` 证据门禁字段在 commit message 带 `Evidence`/`Confidence`。

## 7 旧核心差异与已知纠正

- **电梯相位**：旧 `world/elevator.rs` 使用 `iter_wait` 近似，导致 f1212 起 2px 位置差；新内核按 ROM `UpdateElevator` 十态与相位实现，旧核心不修（冻结），不改旧测试期望；差异与证据写入 findings（`vertical-scroll-y-offset.md`、`elevator-evidence.md`）。
- **竖滚门 `L8B6D`**：旧 `world/update.rs::uw_samus_enter_door` 在 `ScrollY==0` 时只做第一步留 `$84` 导致错向；新内核按 ROM 实现 `VerticalRoomCentered`/`ToggleScroll`/X=1/2 分支（`door-bidirectional.md`）。
- **旧 `end_of_room` 漏 `TempScrollDir` 列空缺陷**：新内核须按 ROM 正确实现列流/名表/属性写回，不复制旧缺陷（`scroll-column-streaming.md`）。
- **S1 占位边界被 S2 替换**：`destroyed_tiles` 不持久→房间状态持久化（§4.1 R-ROOM-5）；S1 `0x4E` 门瓦被当固实碰撞→真实门系统（R-DOOR-2）；`Player` `EnteringDoor`/`Elevator` 动作未实现→门/电梯过渡中实现；`Sim` 仅起始房→任意房间世界图；`build_scene` 静态格+占位精灵→真实房间/滚动/调色板/HUD 投影（R-PRES-1/2）。
- **旧房间机制场景**：`door-transition` 已证实不是门过渡（仅载房链）；S2 门验证必须用新 `s2-s2-door` 等真实门场景；不把它重命名为门证据。
- **旧核心/规格 bug 保留/更正**：S2 不悄悄修旧核心；新内核与旧核心差异记录 finding，若规格文本与 ROM 冲突按 ROM 并在规格原地加 `【YYYY-MM-DD 更正】`（用户纪律）。
- **敌人对象**：房间流中的敌人/敌方对象记录在 S2 新内核中只解析跳过，不生成实体/不触发受伤（S3 实现）；初始房里存在的敌人对象问题在 S1 findings 已记，S2 场景应避开接触并保持 health 768 等可观察证据；不把“无敌人”写成房间事实。
- **S1 findings/规格中已登记的已知偏差**：`Exploding` 2 tick 简化、炸弹奇偶 `frame_count` 等仍受 S2 场景/T1 回归监视；若 T2 差异显示需调整，按新证据修 S2 并记录。

## 8 验收（可执行）

1. **语义单测**：`cargo test -p game-domain -p game-sim` 覆盖新世界/滚动/相机/门/电梯/HUD 规则与边界、确定性；每个规则至少 1 个正例 + 1 个边界/反例；严格目录边界/架构/无 hex/无 env hook 门禁通过。
2. **契约**：`pytest tools/tests/test_contract_*.py` 通过；`gates/cli.py check` 通过且 PASS/SKIP/TOLERATED 显式打印（预期 PASS=26/FAIL=0/SKIP=3/TOLERATED=1，读数以本次运行为准）；`run.py check` 验证 28 字段/15 事件/4 新增场景（总场景数按实际）和 mapping_version。
3. **新场景 T2**：4 个 `s2-s2-*` 场景 `run --kernel modern --runs 3` 全 `match`、`first_divergence=None`、`not_covered=[]`、每侧 3 次流 sha 唯一；9 新字段每字段有非平凡覆盖（写入 findings 表）。
4. **重采/回归**：旧 22 场景新 mapping oracle body 逐字节同旧、T2 语义不回归；legacy 11 与阶段 0 基线一致；T1 any% 28,690 帧 oracle 重采 body 同/事件计数同（不伪造结局）；S1 场景/截图无回归。
5. **门禁/边界**：`cargo test --workspace --locked` 全绿（基线只升）；`gates/cli.py l4` 记录 PASS；`gates/cli.py all` 记录结果与唯一既有失败；旧核心、`refs/`、`rom/`、比较器、阈值、白名单无改动；`game-data`/`game-present-nes` 公共 API 兼容（旧核心测试通过）；strict 目录 NES 词/hex 扫描=0。
6. **呈现 smoke**：`--contract-shots` 在 S2 场景检查点输出画面记录（路径/帧/摘要入 findings），单元测试断言场景元素（房间格/调色板/视口/HUD/门/电梯/精灵）；`s1-*` 图标/画面无回归。
7. **文档与流程**：规格/计划/findings/退役账本 §4（S2 行：新内核已替代、旧实现冻结待阶段 4 删）/开发规划 §5.1 状态同步；每 Task verifier pass 记录；S2 出口 `v-stage2-s2-exit` pass；不宣称阶段 2 整体出口达成（T1 到结局/默认内核切换等留给后续）。

## 9 证据锚

- 上位/流程：`docs/design/modern-rewrite-development-plan.md` §5；`docs/design/legacy-retirement-ledger.md` §4/§5/§6/§8/§10；`docs/design/modern-rewrite-charter.md`；`docs/spec/presentation-contract.md`；`docs/spec/stage2-slice1-player-weapons.md`（S1 基线/已知边界）。
- 世界/房间：`docs/spec/room-data-format.md`、`docs/spec/room-structures.md`、`docs/spec/room-load-cycles.md`、`docs/findings/room-sweep.md`、`refs/m1disasm/SRC/rooms.asm`、`items.asm`、`constants_ram.asm`，旧 `world/room_load.rs`/`room_ram.rs`/`room_draw.rs` 与 ROM `prg7_engine.asm`（载房链 `:8673` 等）。
- 滚动/相机：`docs/findings/{camera-scrolly-audit,scroll-column-streaming,scroll-content-mapping,vertical-scroll-y-offset}.md`、`docs/spec/scroll-work-accounting-v2.md`、旧 `world/camera/*`、`world/scroll_blocks.rs`、`world/update.rs`。
- 门：`docs/spec/doors-elevators.md`、`docs/findings/{door-system-audit,door-bidirectional,door-entry-no-room-switch,door-open-chain,door-traversal-collision,mechanism-scene-door-transition}.md`、旧 `world/door.rs`、ROM `prg7_engine.asm`。
- 电梯/区域：`docs/spec/doors-elevators.md`、`docs/findings/{elevator-evidence,elevator-y-2px,vertical-scroll-y-offset}.md`、旧 `world/elevator.rs`、ROM `07:D7B3` 附近。
- 呈现/HUD：`docs/spec/graphics-pipeline.md`、旧 `ui/hud.rs`、`crates/game-core/src/render/*`、`crates/game-present-nes/src/*`、`data_display_tbl`/`GFXInfo` 数据（`game-data`）。
- 契约/工具：`data/contract/{observation_map,scenarios}.json`、`tools/contract/{schema,oracle_adapter,run,compare}.py`、`docs/findings/stage2-slice1-player-weapons.md`（S1 契约/场景基线）、T1 `movies/eien86-6725M.inputlog`/`cases/`。
- 纪要不是证据：`game-core` 旧实现仅作参照，凡与 `refs/m1disasm`/oracle 冲突以 ROM 为准（用户 m18418）。

## 10 工作包（实现阶段计划据此展开，命名/验收见 plan）

| 包 | 内容 | 产出/验收 | 复核 |
|---|---|---|---|
| WP-S2.1 | 领域/世界状态：滚动方向/视口/门/电梯/HUD 语义类型与 `Sim` 世界容器接口 | 新类型 + 单测 + strict 扫描通过；接口冻结给后续 Task | 独立 verifier |
| WP-S2.2 | 任意房间载入与内容：房间流/属性/结构/特殊物品（门/电梯/调色板）/可破坏瓦状态；房间切换数据 | 载房单测 + 房间/属性与 S1 起始房无回归；旧核心对照证据 | 独立 verifier |
| WP-S2.3 | 滚屏与相机：横向列流/世界图邻格/名表/列流让出；`Viewport/Camera` 不变量；竖向滚动（依赖电梯） | 语义单测 + `s2-s2-scroll`/`s2-s2-room-load` 场景支持（契约 Task 在后） | 独立 verifier |
| WP-S2.4 | 门系统：门记录/锁/门瓦/开门、`SamusEnterDoor`/`ScrollDoor`/`SamusDoor`/`L8B6D`/出门；接入 S1 投射物撞门 | 门单测 + `s2-s2-door` 真实门场景就绪；旧 S1 无回归 | 独立 verifier |
| WP-S2.5 | 电梯/区域切换：十态、`ElevatorType`、`SamusElevator`、换区/调色板/淡入淡出、`0x8F` 请求、2px 修正 | 电梯单测 + `s2-s2-elevator` 场景就绪；区域切换证据 | 独立 verifier |
| WP-S2.6 | HUD 语义与呈现：DisplayBar/数字/导弹/能量罐/逃生计时模型与投影；`build_scene` 真实房间/滚动/调色板/精灵/HUD；`game-present-nes` 动态 GFX/调色板（API 兼容） | 单元测试场景元素 + `--contract-shots` 截图 smoke + S1 截图无回归 | 独立 verifier |
| WP-S2.7 | 契约扩展：9 字段/规则/observer/adapter + 4 新场景 + mapping_version 重算 + 旧 22 oracle 重采/T2 + legacy 11 回归 | `run.py check`、`run --runs 3` 全 match、旧 body 同、workspace/gates 读数；文档回填 | 独立 verifier |
| WP-S2.8 | S2 收口/出口：新旧证据汇总、ledger/plan/findings 更新、T1 可表达范围记录、全量回归/gates、切片出口独立复核 | S2 出口复核 pass；不夸大为阶段 2 出口 | `v-stage2-s2-exit` |

> 每个 WP 的实现细节在实施计划中拆 Task（含 Files/Interfaces/Steps）；每 Task 独立 branch + verifier pass 后才合并。规格复核通过前不得进入实现。
