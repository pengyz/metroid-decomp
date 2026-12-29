# 阶段 2 切片 S2 规格：世界与呈现（room / scroll / door / elevator / HUD）

> 状态：**S2 实施完成（Tasks 1–8 合并 master）并通过切片出口独立复核**（`v-stage2-s2-exit`，2026-12-19，verdict=pass；无阻断；复核记录见 `docs/findings/stage2-slice2-world-presentation.md` §9）；规格本身已通过独立规格复核（`v-spec2-s2`，2026-12-18，verdict=pass；B1–B8 已闭合，N1–N8 文档/实施建议已并入本规格与计划），并含【2026-12-18 更正（用户裁决，Task7）】（`world.scroll_y` 覆盖缺口登记）。作为 S2 实施行为口径。阶段 2 整体出口未达成（S3–S6、T1 到结局等仍待后续）。
> 上位：[开发规划](../design/modern-rewrite-development-plan.md) §5 切片 S2；[现代重制宪章](../design/modern-rewrite-charter.md)。
> 前序：[阶段 2 切片 S1 规格](stage2-slice1-player-weapons.md)（玩家/武器/输入/第一房间）。
> 规范性来源：本文件 §4，加上 §9 列出的既有规格/取证/旧核心文件与 ROM 反汇编证据；未列出的细节以旧核心冻结实现 + `refs/m1disasm` ROM 行为为准，二者冲突时 ROM 为最终真相。旧核心只是参照物，不是正确性背书（用户 m18418）。

## 1 范围与出口

### 1.1 本切片的范围

1. **世界与房间状态**：区域/房间身份、世界图（32×32 room 号表，`0xFF` = 无房）、当前房间负载与任意房间载入、房间结构流/属性表/调色板属性、可破坏瓦状态、门/电梯/调色板切换等世界类特殊物品记录的消费。房间数据布局、对象类型码、`$F0-$F4` 属性命令、`$FD`/`$FE`/`$FF` 语义、`SetupRoom` 加载链遵循既有 `room-data-format.md`、`room-structures.md`、`room-load-cycles.md` 与旧 `world/room_load.rs`（ROM 为准）。
2. **滚屏与相机**：横向列流（`ScrollLeft/Right` → `CheckUpdateNameTable` → `EndOfRoomHorizontal` → `UpdateNameTable` → `ToggleNameTable`/`GetRoomNum`），竖向滚动（电梯路径与竖向门路径；竖向门经 `ScrollDoor` 3/4 → `VerticalRoomCentered`），`ScrollX/Y`、`ScrollDir`、`MapPosX/Y`、屏幕逻辑名表与相机不变量，以及载房/切房跨越 tick 的绘制让出（`drawroom-yield.md`、`room-load-cycles.md`）在需要时对齐帧边界。
3. **门**：门记录的槽位/侧/锁类型、门瓦封闭与打开、玩家进门的 `SamusEnterDoor`/`ScrollDoor`/`SamusDoor` 行为链、横向/竖向门过渡（含居中的竖滚门 `L8B6D` 分支）、门外推离（`MoveOutDoor`）与门滚动期间的房间切换。投射物命中门的通路（门砖/门对象）从 S1 `WeaponSystem` 接入世界门系统（替换 S1 的“0x4E 门瓦视作普通固实碰撞”占位语义），不引入敌人/雕像语义。
4. **电梯与区域切换/转场**：电梯对象记录（房间流 type 4 / 特殊物品 `it_Elevator`）、`ElevatorType` 的区/结局编码、十态电梯状态机（含 `ElevatorD8BF` 换区、调色板/屏显/淡入淡出）、玩家 `Elevator` 动作与 `SamusElevator` 双轴滚动、换区时的区域指针/调色板/名表切换。`0x8F`（结局）只产生语义上的“进入结局流程”请求，由 S5 流程切片消费（S2 不实现结局演出/结局分类）。
5. **HUD 语义**：`DisplayBar` 40 字节条、生命两位数字、导弹三位/图标/擦除分支、逃生计时（仅当状态存在时）、能量罐满/空图标与图标槽递减、资源显示分支按 `game-core/src/ui/hud.rs` 与 ROM（`ui/hud.rs` 冻结参照）。S2 不产生逃生计时/能量罐升级的事件来源（属 S5/S4），但 HUD 语义模型与渲染投影须能表达这些输入并在被提供时按 ROM 显示。
6. **呈现**：语义场景投影（当前房间/滚动视口背景格 + 玩家/门/电梯/HUD 精灵 + 调色板）接入 `game-render`/`game-render-nes`/`game-shell-pc::modern::build_scene`；`--contract-shots` 在 S2 检查点输出真实房间/调色板/HUD 截图用于像素 smoke；`game-render-nes` 及 `game-data` 公共 API 保持兼容（旧核心与阶段 1 继续通过）。
7. **契约扩展**：新增 §5 列出的世界状态字段（7 个）、新契约场景（3 个 `s2-s2-*`）、mapping_version 重算与现有 22 场景 oracle 重采（语义 body 不变、仅 header 变）、旧 legacy 基线不回归。S2 **不新增事件**（`door_opened`/`elevator_used` 保持 schema 预留、不注册进 observation_map；门/电梯验证用新字段 + `player.action` + `room_entered`/`area_changed`）。

### 1.2 不在本切片范围

- **S3 敌人/投射物**：敌人 AI、敌人生成/碰撞/受伤、Boss、雕像破坏、敌投射物、投射物冻结敌人物体的语义（S1 已保留 `freezes_enemies` 字段与 `mark_enemy_hit` 接口供 S3）。房间流中的敌人对象记录只按数据格式解析跳过，不生成敌人实体；S2 场景必须避开与敌人/敌人的可观察交互（初始房敌人对象存在但其行为不在 S2 保证内——见 §7 与 S1 findings）。
- **S4 道具与进度**：可拾取道具、弹仓/能量罐/能力提升、Boss 物品结算、地图/状态菜单等；特殊物品记录中仅消费门（type 9）、电梯（type 4）、调色板切换（type $A）用于世界转场，其它类型解析保留不生成实体/不结算。
- **S5 流程完备**：密码系统、结局流程（含 `0x8F` 的电梯结局演出/结局分类）、继续/重生/Game Over 完整流程、Boss/雕像/桥/Tourian 逃逸等内容；S2 只需 `0x8F` 的请求语义（一个 outcome/过渡请求）与 S1 `Outcome::GameOverRequest` 不回归。
- **S6 音频**：音频语义、APU 行为、音乐触发（门蓝+换音乐锁等只记录/保持“需换音乐”语义而不实现音频合成）。
- **现代化/Stage B**、性能优化、跨平台扩展；**阶段 2 整体出口**（T1 any% 到结局/默认内核切换/旧核心删除）不在本切片完成判据内。

### 1.3 切片完成判据（S2 出口）

1. 新领域/新内核语义实现并通过单测（房间载入/世界图/滚屏列流与相机不变量/门/电梯/区域切换/HUD 语义/呈现投影），确定性（同 tick 序列重放同结果）。
2. §5 的 7 个新契约字段全部 `verified`、规则注册、oracle/impl 投影一致；3 个新 `s2-s2-*` 场景（§5.4）`run --kernel modern --runs 3` 全 `match`、无 `not_covered`、每侧 3 次流 sha 唯一。
3. 现有 22 场景（11 legacy + 4 `s1-*` + 6 `s2-s1-*` + 1 T1 movie_slice，见 §5.5）在新 mapping_version 下重采 oracle 后 body 语义不变；现有 modern T2 10 场景不回归；legacy 11 场景首分歧/未覆盖与阶段 0 基线一致（旧核心/比较器未改）。
4. `gates/cli.py check` PASS（当前 PASS=26/FAIL=0/SKIP=3/TOLERATED=1；因测试数/基线更新产生的差值按只升记录）；strict 目录 architecture-boundary strict=0、dependency-direction violations=0；不新增环境钩子、无平台依赖；旧核心冻结未改；`game-data`/`game-render-nes` 公共 API 兼容；S1 全部测试不回归（基线只升）。
5. S2 截图/像素 smoke 有记录（`--contract-shots` 在 S2 场景检查点 + 单元测试场景元素断言），l4/all 重跑并记录既有失败（如 SELFTEST T1⑥）；不新增 pixel-perfect 自动门禁作为唯一验收，用户看录屏的阶段 2 整片验收留待阶段 2 出口。
6. T1 any%（28,690 帧）只记录到 S2 可表达范围：事件/字段读数（`player_shot=42` 等既有计数不变）、房间/滚动覆盖与已知首分歧或未覆盖缺口显式登记（不要求 T1 到结局、不伪造 `ending_reached`、不宣称 T1 通关）。
7. 每 Task 独立 verifier pass 后才合并；S2 出口经 `v-stage2-s2-exit` 独立复核 pass；文档/退役账本/计划/findings 同步（S2 帧/读数写入 finding；ledger §4 S2 单元标记“新内核已替代、旧实现冻结待阶段 4 删”）。


### 1.4 S2 显式缺口与延后项（非保证）

- **G-S2-1 电梯 T2 契约场景延后**：modern runner 仅接受 5 个玩家 `provisions`（gear/missiles/max_missiles/health/missile_mode），fixture 仅 oracle 侧消费，不能注入电梯对象/电梯状态；自然路径含 440 帧开场演出，取用需用户裁决。S2 不新增现代注入接口，也不把电梯加入 T2 场景表/观察字段；电梯十态、换区、0x8F 请求由 Task5 单测与 findings 覆盖（T1 可见段可记录但非 T2 门）。
- **G-S2-2 红门/十发导弹门与道具历史延后 S4**：蓝门/蓝+换音乐/竖向蓝门在 S2 覆盖；红门、十发导弹门及其 `pu_MISSILEDOOR`/UniqueItemHistory 解锁属于 S4。S2 解析这些门的类型但**不保证**解锁、开门动画、历史写入或渲染变化；`s2-s2-door` 只用蓝门/竖向蓝门，不得把红/导弹门列为 S2 缺陷或已覆盖项。
- **G-S2-3 旧核心已修项不是待修缺陷**：`L8B6D`（`world/update.rs:237-250`）、`TempScrollDir` 写回（`world/room_draw.rs:1048-1055`）、去 `iter_wait`（`elevator.rs:14/:516-521`）、调色板顺序（`room_load.rs:52`）等在现行旧核心已修；S2 以现行旧核心 + ROM 为参照，修前 findings 只作历史。
- **假设待实施验证（非合同）**：真实门/滚动输入路径可达、room-load 检查点位置、截图 smoke 的稳定性与 T1 的 S2 可表达窗口在 Task 实施中验证并记录；验证前不得当成通过依据或契约。

## 2 架构与边界

| 归属 | 职责 | 约束 |
|---|---|---|
| `game-domain` | 世界/房间/滚动/门/电梯/HUD 的语义类型（`ScrollDirection`、`DoorSide`、`DoorKind`、`ElevatorPhase`、`ElevatorDestination` 等，名称可调整） | 无 I/O、确定性；禁止平台依赖与 NES 标识（无 ppu/nametable/address 之类命名） |
| `game-rules-nes` | `world`/`room`/`scroll`/`door`/`elevator`/`hud` 语义、`Sim` 集成、从 `game-data` 加载房间与对象数据、可破坏瓦持久化、契约所需的语义投影 getter | 无平台 IO/环境变量/时钟；room/door/elevator 行为的唯一实现落点；不依赖 `game-core`；strict 目录下禁止 NES 标识符与十六进制地址字面量；确定性 |
| `game-render` | 既有 `Scene`/`TileGrid`/`Sprite`/`Renderer` 中立呈现接口（如需扩展须向后兼容） | 不依赖 NES；不写业务规则 |
| `game-render-nes` | 保真像素后端：动态 GFX 选择/调色板/房间名表/精灵/HUD 语义投影到 256×240 帧；`--contract-shots` 所用渲染 | 保持现有公共 API 与旧核心兼容；NES 图形细节限制在本 crate + `game-data` 数据层；不改旧核心依赖 |
| `game-shell-pc` | `build_scene(sim)` 将真实房间+视口+精灵/HUD 投影为 `Scene`；契约 observer 世界字段投影；`run_scripted_modern` 兼容 | 不把 NES 概念带进 `game-rules-nes`/`game-domain`；legacy 路径不动；`--kernel modern` 才启用 S2 行为 |
| `tools/contract` + `data/contract` | observation_map 新字段（evidence/规则）、mapping_version 重算、oracle_adapter 字段派生、场景校验/检查点、oracle 重采；不新增事件类型 | 不改比较器/容差/阈值语义；旧 22 场景语义保持；`--kernel modern` 新行为可被 T2 观察；契约向后兼容（新字段 `since:"s2"`） |

**硬约束**：① strict 目录（`game-domain`/`game-rules-nes`/`game-render`）无 NES 标识符（如需位语义命名，用领域词），无 0x 地址区间字面量，无 `std::env::var*`；② 新内核坐标采用语义化世界/视口模型，契约投影必须满足 oracle 字段定义（见 §5.2）；③ 旧核心（`game-core`）冻结只读参考，不修改不删除，现默认 `--kernel legacy` 不变；④ 不修改 `gates/` 判定逻辑/比较器阈值/白名单；⑤ 每步独立 verifier 只读复核，pass 才记录与合并；⑥ 文档更新与规格/计划一致性；⑦ 新增 `game-domain`/`game-rules-nes` 逻辑须有可运行测试且验证不通过不得声称完成。

## 3 语义领域模型（名称可调整，行为以 §4 为准）

- `ScrollDirection { Up, Down, Left, Right }`：内部语义枚举；旧 `ScrollDir` 字节映射在契约/装载边界完成（`0 Up, 1 Down, 2 Left, 3 Right`）。
- `Viewport { scroll_x: u8, scroll_y: u8, map_x: u8, map_y: u8, direction: ScrollDirection }` 或在 `Camera`/`WorldState` 中同构表达：`scroll_x/y` 是当前视野像素偏移，`map_x/y` 是世界图房间格坐标；二者不变量由滚动/切换规则维护（`ScrollX` 是当前列内偏移而不是地图 x，旧核心 `Camera` 即如此）。
- `WorldState`：`area: AreaId`、`room: Option<RoomKey>`、世界图查询结果、当前房间负载状态、`door_state`、`elevator_state`、`hud` 等；由 `Sim` 持有并与 `Player`/`WeaponSystem` 同 tick 协作。
- 门语义类型：`DoorSide { Left, Right }`、`DoorKind { Red, Blue, Missile, BlueWithMusicSwap }`（类型可解析保留；S2 行为只实现 Blue/BlueWithMusicSwap 与竖向蓝门，Red/Missile 的解锁与道具历史由 S4 承接，见 G-S2-2）、门的内部运行状态（沿旧 `UpdateAllDoors`/`SamusEnterDoor` 的语义状态；不得直接把 NES 地址/槽映射为领域字段）。
- 电梯语义类型：`ElevatorPhase`（0 Empty/ExitSub、1 Idle、2 ScrollXToCenter、3 Move、4 ScrollY、5 FadeOut、6 Transition(D8BF)、7 FadeIn、8 Move、9 Stop；换向为 Stop 内行为）、`ElevatorDestination { Area(AreaId), Ending }`、方向/类型位编码在装载边界转为语义；`ElevatorState`。
- 特殊物品装载：门 type 9、电梯 type 4、调色板切换 type $A 从 `game-data::parse_spec_items` 结果转为语义对象；其余类型保留解析但不构建实体。
- HUD 语义模型：`Hud { health, missiles, max_missiles, energy_tanks, escape_timer: Option<...>, ... }`（输入源取自 `Player`/世界状态，未来 S4/S5 可填能量罐/逃生）；UI 呈现为 §4.8 的语义元素（文本/图标/位置），不持有原始 OAM 缓冲区。
- 房间负载：`RoomLayout` 扩展或 `WorldState` 持有当前房号、世界图邻接、结构格/属性/可破坏覆盖、门/电梯对象、特殊物品结果；`destroyed_tiles` 语义从 `WeaponSystem` 暂时过渡到 `WorldState`（见 §7）。

## 4 模拟规则（R-*）

> 每条规则的行为权威是既有规格/取证 + ROM 反汇编；本节固化范围、判据与已知易错点，不复抄全部逐帧细节。实现时在对应模块单测 + 场景 + findings 中回填证据。

### 4.1 房间与载入

- **R-ROOM-1（房间身份与名称）**：一个房间 = 一张 32×30 格名表；房间流 `palette → 结构流（3B 记录）→ [$FD] → 对象记录（2–3B）→ $FF` 没有宽高/滚动范围/对象数字段。`$FD` 可选，`$FE` 空占位，`$FF` 结束；`$F0-$F4` 为“房号作命令”逐行属性表写入。载入链遵循 `SetupRoom`（`RoomNumber` 先写目标，处理 `$FE`/`≥$F0`/正常房间：删屏外对象→扫特殊物品→RoomPtr→RoomPalette→选 RoomRAM→InitTables→DrawRoom 结构与对象段）；`RoomNumber` 的中间值/延迟写入属加载实现状态，**不作为 S2 契约的逐帧比较对象**：契约只比较载入完成/稳定检查点与端点 room/area，中间值可记录但不判 diff（`door-transition` 曾观察到 `09→FF→17→F1→F2→F4→FF` 即此链，非门过渡；`movie-6725m-residual-episodes.md` 已裁定中间值帧级无意义）。证据：`room-data-format.md`、`world/room_load.rs`、`refs/m1disasm/SRC/prg7_engine.asm:8674`（`inc RoomNumber` 中间写阶段）、S1 findings 引用。
- **R-ROOM-2（世界图与邻接切换）**：世界图是 32×32 的 room 号表，`0xFF` 表示无房/不可进入；切换时由 `MapPosX/MapPosY` ±1 查询邻格（越界/无房回退，不得进入）；`GetRoomNum` 写 `RoomNumber`（`$5A`）并作为 `room_entered`/`world.room` 观察来源。大房间由多张名表经 WorldMap 邻接与门/滚动拼接，不存在“滚动范围”字段；房间宽高由当前视图 + 邻格规则决定。证据：`world/camera/mod.rs`、`room-data-format.md`、`constants_ram.asm:564-565`。`room_entered` 检测器按 `$5A` 每次变化触发（含加载中间值），S2 新场景不声明该事件（见 §5.2）。
- **R-ROOM-3（结构流/属性与碰撞）**：结构解码/属性表/元图块 2×2 几何按既有 `room-structures.md`/`game-data` 解析保留；新内核制作 32×30 语义 `RoomLayout` 时必须保持格坐标、属性调色板规则与可通行判定与旧核心/ROM 一致（起始房 S1 已对齐；其它房必须验证）。**验收边界**：结构/属性格/调色板不新增 S2 契约字段，由单测 + `--contract-shots` 像素 smoke 验证；T2 字段断言仅覆盖 §5.1 观察字段。不把 ROM 数据/表实现细节写进 strict 领域模型（数据解析在 `game-data`，领域只接收语义结果）。
- **R-ROOM-4（特殊物品记录）**：对 `game-data` 已解析的特殊物品表，消费 type 9（门）、type 4（电梯）、type `$A`（调色板切换）用于 S2 世界对象/转场；其余 type 记录仅解析保留（待 S3–S5）。门/电梯记录的坐标/方向/类型必须按规格与旧 `world/room_load.rs`/`door.rs`/`elevator.rs` 语义放置，重复/边界/槽位耗尽行为按旧核心/ROM（不擅自新增规则）。
- **R-ROOM-5（可破坏瓦持久性与重载）**：S1 的 `destroyed_tiles` 只记录在 `WeaponSystem` 且不写回房间；S2 必须把可破坏/门/属性写回整合到当前房间负载，并在重载房间/换房时按旧核心行为重建（重置/保留条件按旧 `SetupRoom`/`TileBlast` 与场景验证）；投影/碰撞读取当前房间格状态。**验收边界**：可破坏覆写/持久性不在 S2 契约新字段内，由单测（含换房重载）+ `--contract-shots` 像素 smoke 与 finding 记录验证，T2 字段断言仅覆盖 §5.1 观察字段。不得以“旧 S1 什么都不销毁”作为 S2 契约。
- **R-ROOM-6（载房与切房的帧让出）**：`DrawRoom`/切换的跨 tick NMI 边界与 `drawroom-yield.md` 契约、`room-load-cycles.md` 的 work cycles 分项决定游戏可见的黑暗窗/冻结帧/继续点；S2 新内核必须按 specs/ROM 的 tick 边界产生相同可见状态。**验收边界**：S2 契约新字段不含黑窗时序/结构/属性/调色板/可破坏覆写，T2 检查点只断言 §5.1 观察字段（并避开黑窗中间帧）；上述可见状态由单测（时序/边界/落格）+ `--contract-shots` 像素 smoke 与 finding 记录验证（见 §5.4/§8），不得把“T2 字段一致”表述为已逐帧验证黑窗。若某段未实现不得假设为 0 成本；任何简化记 finding 并标为非保证（不能作为通过依据）。

### 4.2 滚屏与相机

- **R-SCROLL-1（相机不变量）**：`ScrollX/Y` 是当前视野像素偏移，`MapPosX/Y` 是房间走廊列/行号，`ScrollDir` 是方向语义（0 上/1 下/2 左/3 右）；四者由横向列流/竖向滚动/换房规则同步更新，禁止直接独立改一个。内部可用语义 `Viewport`，但契约投影（§5）必须还原 oracle 观察值（像素坐标与地图格）。
- **R-SCROLL-2（横向列流与房间切换）**：横向滚动由 `ScrollLeft/Right` 推动，`ScrollX` 到列边界/名表边界时 `CheckUpdateNameTable` 触发列流（`EndOfRoomHorizontal` 防重、`UpdateNameTable` 从 RoomRAM 取列、`ToggleNameTable` 切名表、`GetRoomNum` 查世界图邻格并写目标房）；到房间边界按世界图进入相邻房（门/走廊），无邻格则回滚不可切换。所有列/名表/坐标转换遵循现行旧 `world/camera/mod.rs`/`scroll-*` 规格与 ROM，`camera-scrolly-audit` 的竖滚记录说明 `ScrollY` 并非总为 0；现行旧核心已修 `TempScrollDir` 写回（`world/room_draw.rs:1048-1055`），S2 以现行旧核心 + ROM 为参照，`scroll-column-streaming.md` 中的修前现象属历史记录。
> 【2026-12-20 更正】R-SCROLL-2 的横向列流/名表切换同时约束玩家横向查撞：当查撞点 `x` 环绕 256 且横向滚屏时，玩家碰撞必须查另一名表页的实心瓦（旧 `object_check_move_horizontal` 翻转 `hi` 语义，证据 `crates/game-core/src/samus/physics.rs:1406-1437,1492-1523`）。S2 初版未把 `other_layout` 传给玩家 tick；2026-12-19 Task8 在 `crates/game-rules-nes/src/player.rs`（`RoomCollision`/`tick_with_other_layout`/跨页 `check_move_horizontal_door`）与 `crates/game-rules-nes/src/sim.rs` 修复，并由 `horizontal_wrap_collision_checks_other_page_layout` 与 `s4-item-pickup` f999/f2028 对拍验证（见 `docs/findings/stage4-slice4-items-progress.md` §3）。

- **R-SCROLL-3（竖向滚动）**：竖向滚动来源为电梯路径（`UpdateElevator`/`SamusElevator`，Task5）与竖向门路径（`ScrollDoor` 3/4 → `VerticalRoomCentered`：`ScrollY==0` 清门挡、按 `Samus.x.bit7` 选 X=1/2、`ToggleScroll` 写 `DoorEntryStatus=X`）；竖向滚动与 `ScrollY`、Samus/Elevator 位置和边界语义按现行旧核心（`elevator.rs:14/:516-521` 已含 #550 去 `iter_wait`；`update.rs:237-250` 已含 `L8B6D`）+ ROM。证据：`elevator-evidence.md`、`door-bidirectional.md`、`vertical-scroll-y-offset.md`（后者为历史修前记录，不作为现行旧核心缺陷清单）。
- **R-SCROLL-4（视口与呈现）**：背景场景由当前房间名表 + 视口偏移/滚动、调色板属性生成 32×30 可见格，动态瓦/调色板/精灵按 §4.8 投影；在滚动/切房中逐 tick 的可见画面更新必须不产生旧核心未有的空洞/错位（以 `--contract-shots` 与像素 smoke 记录）。

### 4.3 门

- **R-DOOR-1（门记录与槽位）**：房间流门对象 2B：高半字节槽号 + 低半字节类型码 2；第二字节 bit4 侧（0 右/1 左）、bit1–0 门型、bit7/bit5 固定（不读）；门位与槽/名表/封门瓦按既有 `doors-elevators.md`、`world/door.rs` 与 ROM 初始化（含 `DoorSlots`、左右门封砖 `$02/$01`、名表 `hi` 规则）。特殊物品 type 9 门同样纳入世界门。
- **R-DOOR-2（锁类型与投射物开门）**：S2 门范围 = 蓝门、蓝+换音乐门、竖向蓝门与门砖/门对象；蓝门（含蓝+换音乐）不查道具直接开，蓝+换音乐仅保留“需换音乐”语义（音频 S6）。红门/十发导弹门及其 `pu_MISSILEDOOR`/道具历史解锁属于 S4（见 G-S2-2），S2 解析其类型但不保证解锁/动画/历史写入。`door_opened` 事件未在 S2 注册（行为由字段/检查点观察），门对象状态与渲染须按现行旧核心+ROM；S2 需接入 S1 `WeaponSystem` 的投射物撞门瓦/门对象路径（S1 把 `0x4E` 当普通固实），命中蓝门的处理按旧 `SamusProjectileHitDoorOrStatue` + ROM；S1 原有场景不受影响。
- **R-DOOR-3（进门）**：`SamusEnterDoor` 在 `DoorEntryStatus==0` 且 `SamusDoorData!=0` 时：`DoorDelay=18`、`DoorEntryStatus|=0x80`、`Samus.status=sa_Door(5)`、`SamusDoorData=(old<<4)|old.status`（`$A0→1`、`$A1→2` 的出门/滚动语义）。S2 `Player` 在进入门过渡时产生/消费 `EnteringDoor` 动作与状态；对玩家动作/禁输入/位置的影响按旧核心/ROM。**验收边界**：`DoorDelay`/`SamusDoorData` 不在 S2 7 个新观察字段内（新增字段需按 §5 重审），其 0x18/0x20 值由单测与 `$56/$57/$58` 观察字段的时序间接验证；T2 直接断言限 §5.1 字段。
- **R-DOOR-4（滚动换房）**：`ScrollDoor` 按 `DoorEntryStatus` 1 右/2 左/3 下/4 上驱动滚动；横向到 `ScrollX==0` 调 `DoOneDoorScroll`（`DoorDelay=0x20`、`SamusDoorData` 进位/`DoorScrollStatus<3` 决定 `ToggleScroll`、写 `MirrorCntrl`、`DoorEntryStatus=5`）；竖向门若房已居中（`ScrollY==0`）走 `L8B6D` 分支（`SetDoorEntryInfo(X=4)`→`VerticalRoomCentered` 清门挡、按 `Samus.x.bit7` 选 X=1/2、`ToggleScroll`（`ScrollDir^=3`、`MirrorCntrl^=8`）、写 `DoorEntryStatus=X`，最终 `X|0x80`），现行旧核心已实现（`world/update.rs:237-250`）并作为参照；切房在滚动边界按世界图邻格写 `MapPosX/Y`、切名表、`SetupRoom`，`RoomNumber` 与名表更新时序按现行旧核心/ROM（中间值不作契约比较）；`MapPos` 写与门挡同步。
- **R-DOOR-5（出门）**：`SamusDoor` 在 `DoorEntryStatus>=5` 且 `DoorDelay` 到 0 时清 0x80/删屏外敌与门/恢复 `Samus.status=SamusDoorData&0x0F`/清 `SamusDoorData,DoorEntryStatus`→`MoveOutDoor` 推 1px 到边界（左右/上下按旧核心；越界 `ToggleSamusHi` 语义），门瓦重封/开启状态沿用旧核心/ROM。S2 需让 S1 的 `Player` 动作状态在出门后回到正常 Stand/Run 等并保留物理连续性（沿旧 `sa_Door` 返回语义）。
- **R-DOOR-6（与敌人/门的删除边界）**：S2 不实现敌人；但门过渡中的“屏外对象删除”需要世界里对象槽/门槽的状态语义一致（只处理本切片拥有的门/电梯对象，敌人对象无实体时按不存在处理并在 T2 中避免）。门删除/重扫规则遵循旧 `world/door.rs`（`doors_remove_if_offscreen` 等），不得新造简化。

### 4.4 电梯与区域切换/转场

- **R-ELEV-1（电梯对象与类型）**：房间记录 type 4 与特殊物品 `it_Elevator` 生成电梯；`ElevatorType` 编码：下行 bit7=0→目的区低半字节（`area = 低半字节` / `InArea=$10|low`），上行 bit7=1 默认 Brinstar、仅 `$84`→Norfair、`$8F`→结局请求；`$81/$82/$83` 上行低半字节忽略落 Brinstar（A 级）。`0x8F` 只触发语义结局请求（S5 消费），当前 S2 可暴露为 outcome/请求而不实现结局演出。
- **R-ELEV-2（十态状态机）**：按 `doors-elevators.md` §2 与 ROM `UpdateElevator`（`07:D7B3`）/现行旧 `world/elevator.rs` 实现十态（核心表示法）：0 Empty/ExitSub、1 Idle、2 ScrollXToCenter、3 Move、4 ScrollY、5 FadeOut、6 Transition（`ElevatorD8BF`）、7 FadeIn、8 Move、9 Stop（Stop 内 `status←1` 且 `ElevatorType ^= $80` 换向；换向不是独立状态）；交互触发（Samus 站上 + 上/下）与玩家居中、`Elevator` 动作、`SamusElevator` 仅在 status 3/8（Move 相位）接管、上下边界 `ToggleSamusHi`；换区设置 `InArea`、区域指针、调色板切换（`AreaPaletteToggle` 表；`PaletteDataPending` 先由显示同步消费帧内请求，再由同帧 `SelectSamusPalette` 覆写为帧末可观测值 `2+((missile_mode<<1)|varia_suit)`；S2 未建模 JustInBailey，`$69B3` 按 0 处理、无额外 `+0x17`）、Screen off/on/NMI 影子初始化、销毁旧世界对象、淡入；现行旧核心已修 `iter_wait`（`elevator.rs:14/:516-521` #550）与调色板顺序（`room_load.rs:52`），S2 以现行旧核心 + ROM 为参照，不把修前 `elevator-evidence.md` 差异当现行缺陷；相位/帧对齐以 ROM、现行旧核心与 oracle 证据为准。
- **R-ELEV-3（电梯滚动视觉与历史 2px 记录）**：竖向滚动时 Samus/Elevator 坐标、背景滚动、淡出淡入与现行旧核心 + ROM 一致；`vertical-scroll-y-offset.md` 的 2px 偏差为 #550 修前历史，不作为 S2 待修缺陷；S2 新内核由单测锁定现行十态相位与坐标（契约场景延后见 G-S2-1）。
- **R-ELEV-4（电梯与门/世界协作）**：电梯换区只换区域数据指针与当前区同序号房间/门/区域调色板/GFX/名表，保留行程中的滚动方向、滚动偏移、地图坐标与房间号（`MoreInit` 才重置地图/滚动），不清 Samus 武器/投射物；电梯期间门系统与滚动不冲突（旧 `ScrollDoor`/`DoorEntryStatus` 清洁语义）；S2 不实现区域音乐/音频，只保留所需“换区已发生/调色板已换”的世界语义；S2 电梯不建契约场景（G-S2-1）。

### 4.5 HUD

- **R-HUD-1（DisplayBar/图标语义）**：`DisplayBar` 40 字节条、生命两位数字（低位/高位 nibble 顺序）、导弹三位/图标/无导弹擦除分支、能量罐满/空图标（tile `$6F/$6E`，X 起始 `$40` 每罐减 `$0A`，满罐数决定）与 `$5B` 精灵页位置推进；按 `ui/hud.rs` 与 ROM 取证。S2 不产生能量罐变化/逃生计时事件来源，但 `Hud` 模型接收相关状态并按 ROM 显示；投影到 `Scene` 的 sprite/tile 位置须与旧 HUD 语义一致（语义断言）。
- **R-HUD-2（与呈现的边界）**：HUD 精灵/文本属于呈现语义，不把 OAM 字节缓冲写进 `game-rules-nes`；`game-render-nes`/shell 将 HUD 语义元素转为可见像素（调色板/瓦/精灵）；`--contract-shots` 截图须包含真实 HUD；用户可读性与像素 smoke 记录于 findings。
- **R-HUD-3（资源/状态显示）**：`player.health` 等契约字段仍来自 S1 语义；HUD 不改变游戏逻辑，只做投影。若后续切片接入能量罐/逃生计时，HUD 输入模型扩展须保持 S2 显示行为。
- **R-HUD-4（契约边界）**：S2 不新增 HUD 契约观察字段/事件（`health` 仍为既有字段）；HUD 显示（导弹位数、能量罐数、逃生计时分支）由单元测试与 `--contract-shots` 截图 smoke 验证，不要求逐帧 oracle 字段相等。

### 4.6 呈现（语义场景 → 像素后端）

- **R-PRES-1（场景投影）**：`build_scene(sim)` 从当前世界/房间/视口/玩家/门/电梯/HUD 生成 `Scene`：背景 32×30 格（含视口滚动后的可见瓦/调色板属性/动态可破坏/门状态瓦），精灵列表（玩家、门、电梯、HUD 等可见元素），背景/精灵调色板与 backdrop。禁止以固定 Brinstar 调色板/固定 GFX 代替动态房间/区域数据；S1 `s1-*` 截图与既有场景语义不得回归。
- **R-PRES-2（GFX/调色板装载）**：按 `graphics-pipeline.md` 的语义需求装载当前区域/房间所需 CHR/图案与调色板请求（只通过语义数据/`game-data` 边界，不把 NES 细节写入 strict 域）；`game-render-nes` 支持动态图案/调色板和 256×240 帧输出，保持现有公共 API/旧核心调用兼容；不追求逐像素自动化门禁但给出 `--contract-shots` 与用户可观的 smoke 证据。
- **R-PRES-3（滚动/切房的可见连续性）**：滚动/切房/电梯/开门过程的每 tick 背景/精灵位置与裁切按当前语义视口更新；不得出现切房后未切换调色板/名表、滚动撕裂等旧核心未有的可见错误；以场景检查点截图与既有视觉基线记录为准。

### 4.7 时间与确定性

- 所有世界规则使用模拟帧计数（`Sim` 当前 tick）；不得依赖墙钟/随机/环境变量；同一输入/初始状态在所有平台上产生相同状态与事件。
- 旧核心/规格中的已知 quirk 与 bug 属保真保留或登记项（见 findings/规格）；S2 不改 ROM 数据/旧核心，新内核按 ROM/规格实现并记录与旧核心差异。

## 5 契约扩展

### 5.1 新增观察字段（7 个，全部 `since:"s2"`，状态 verified）

| 字段 | 规则/地址（evidence） | 语义/取值 |
|---|---|---|
| `world.scroll_x` | ram_u8 `0x00FD`（`constants_ram.asm:818`） | 视野横向像素偏移 |
| `world.scroll_y` | ram_u8 `0x00FC`（`:817`） | 视野纵向像素偏移 |
| `world.scroll_direction` | derived from ram_u8 `0x0049`（`:552`） | `0→"up"`, `1→"down"`, `2→"left"`, `3→"right"`，其余 `"other"`（规则注册于 oracle_adapter/shell） |
| `world.map_x` | ram_u8 `0x0050`（`:565`） | WorldMap 房间列号 |
| `world.map_y` | ram_u8 `0x004F`（`:564`） | WorldMap 房间行号 |
| `world.door_entry_status` | ram_u8 `0x0056`（`:571`） | 门入口状态（含 bit7/低 bit 语义，按 oracle 原值） |
| `world.door_scroll_status` | ram_u8 `0x0057`（`:576`） | 门滚动状态 |

（`world.area` 现有 derived 以 `InArea`/`constants_ram.asm:627` 为准；新字段 evidence 同时在 observation_map 写路径/行号与规格/取证指针。字段数从 19→26；events 15 不变；电梯状态/类型不加入 S2 契约字段，见 G-S2-1。）

### 5.2 oracle/impl 投影规则

- 原始 RAM 字段直接读 `RawFrame.ram[addr]`；`world.scroll_direction` 由 `0x0049` 映射字符串（与旧 `ScrollDir` 0/1/2/3 = up/down/left/right 一致），超越值返回 `"other"` 并在测试覆盖；`world.area` 等现有规则不改。
- `observation_map.json` 每个新字段 `status: verified`、`evidence` 含 `refs/m1disasm/SRC/constants_ram.asm` 行号/规格引用、`since:"s2"`、规则已注册；`capture_addresses` 自动覆盖 raw 地址；`mapping_version` 重算（新增字段/规则/证据变化→旧 oracle header 变化）。
- **场景口径与旧 22 重采**：现有 22 场景 = 11 legacy + 4 `s1-*` + 6 `s2-s1-*` + 1 T1 movie_slice；现有 modern T2 = 10（4 `s1-*` + 6 `s2-s1-*`），S2 新增 3 个 `s2-s2-*` 场景后 modern T2 = 13（总场景 25）。所有 22 个现有场景在新 mapping_version 下重采 oracle，验证 body（第 2 行起）与旧 oracle 逐字节相同（仅 header `mapping_version` 变），`player_shot=42` 等事件计数不变；`legacy` 11 场景首分歧/未覆盖与阶段 0 基线一致，T1 只作 oracle body 同与事件计数记录、不要求 modern T2 或到结局。若出现语义差异必须定位/修复而非接受新基线（用户 m41866 的接受例外不适用于这里有 T2 精确证据的场景；差异登记 finding）。
- **新场景观察约束**：3 个新场景使用按键输入 case、`observe_events: []`（schema 允许字段非空即可），不声明 `room_entered`/`area_changed`/`door_opened`/`elevator_used`；`RoomNumber` 中间值（含 `room_entered` 检测器在加载阶段的多次变化）不进入 T2 逐帧比较；只在载入完成/稳定状态的检查点观察 `world.*` 与玩家字段（中间值可记 oracle 日志，不作判据）。新场景不使用 fixtures/provisions 注入状态（若确需使用，先回到规格修订并重新复核，不私自在实现中加注入）。
- 不改 `provisions` 契约（仍只允许 gear/missiles/max_missiles/health/missile_mode 5 项与 movie_slice 限制）；S2 不增加注入接口，电梯/道具历史等缺口见 §1.4。

### 5.3 契约工具改动

- `data/contract/observation_map.json`：新增 7 字段（含规则/证据/`since`）；不新增 events（`door_opened`/`elevator_used` 保持未注册）；`scenarios.json` 新增 3 个 §5.4 场景；`tools/contract/{run,oracle_adapter,schema}.py`：derived `world.scroll_direction` + 字段注册/测试；`capture_addresses` 包含新 raw 地址；`run.py check` 验证新字段/场景/映射版本；shell `modern.rs` observed state 投影新字段；`tools/contract/scenarios`/inputs DSL 覆盖新 case；相关 `tools/tests/test_contract_*` 更新（字段/派生/场景/旧映射重采不变）。
- `game-shell-pc`：契约 state JSON 加 7 个世界字段（仅 modern observer/`--contract-observe`）；legacy observer 仍只允许旧 9 字段/旧事件，传新字段应被拒绝并报需要 `--kernel modern`；`run_scripted_modern` 接口不变。
- `--contract-shots` 在 S2 场景检查点输出真实截图（供 pixel smoke/用户看录屏前证据），不改比较器。

### 5.4 新增契约场景（`s2-s2-*`，scenario_case，T2；共 3 个）

| 场景 | 内容/目的 | 观察字段（至少） | 必须覆盖（T2 字段断言仅限“观察字段”；结构/属性/调色板/可破坏/黑窗时序等非字段状态由单测+`--contract-shots` smoke 验证） |
|---|---|---|---|
| `s2-s2-scroll` | 横向滚动/列流/名表切换/世界图邻格房间切换/相机不变量（按键输入 case；不含敌人交互） | world.area/room/scroll_x/scroll_y/scroll_direction/map_x/map_y + player.position_x/y/action | 滚动列流、map_x/y 变化、房间切换与载入完成、`ScrollDir` 变化；检查点只取稳定状态；`observe_events: []` |
| `s2-s2-room-load` | 由真实门或滚动输入路径触发的房间载入（非起始房）：结构/属性/调色板/可破坏覆写/黑窗后稳定；**不得复刻旧 `door-transition`（无门/无滚动）加载链用例** | world.area/room/scroll_x/scroll_y/scroll_direction/map_x/map_y + player.position_x/y/action | T2 断言：载入完成窗口后的 room/area/scroll/map/player 字段与世界图邻接；不比较 `RoomNumber` 中间值、不声明 `room_entered`；检查点避开黑窗中间帧。结构与属性/调色板/可破坏/黑窗时序由单测+`--contract-shots` smoke 验证（非 T2 字段） |
| `s2-s2-door` | **真实蓝门/竖向蓝门**过渡：进蓝门→`SamusEnterDoor`→开门/滚动→切房→出门（横向与/或竖向蓝门；不含红/导弹门） | world.door_entry_status/door_scroll_status/scroll_x/scroll_y/scroll_direction/map_x/map_y/area/room + player.action/position/health | T2 断言：门入口 bit7/`DoorScrollStatus`/门滚屏/切房/`MoveOutDoor`/`EnteringDoor` 动作全链（`DoorDelay`/`SamusDoorData` 由 `$56/$57/$58` 时序单测+字段间接验证）；不得使用旧 `door-transition` 替代；不声明 `observe_events` |

- 场景命名/格式沿用 `scenarios.json` schema；新增输入 case 放 `data/contract/cases/s2-s2-*.txt`（或 `cases/` 现有位置，依仓库约定），经 `run.py check`/DSL 校验；每个新场景至少 1 个检查点且 `observe_fields` 非空；`observe_events` 可为空列表（见 §5.2）；T2 运行 `--kernel modern --runs 3` 必须 match 且 3 次 sha 唯一。
- 新增字段覆盖要求：7 个新字段合计被 3 个新场景覆盖（至少每字段出现在 ≥1 个 `observe_fields` 且检查点值非恒缺省）；`world.door_entry_status`/`world.door_scroll_status` 由 door 场景覆盖；`scroll_x/y`、`scroll_direction` 由 scroll/room-load/door 按实测窗口覆盖；`map_x/y` 由 scroll/room-load/door 按实测窗口覆盖。
> 【2026-12-18 更正（用户裁决，Task7）】`world.scroll_y` 在本仓 S2 可达范围无法非平凡覆盖：三个 `s2-s2-*` 场景的检查点 `scroll_y` 恒为 0（与 oracle 一致）。依据：S2 可达链 room9→20→19→24（及左右邻房）无竖向邻房；近邻 room24 向下的 room6 被 room24 rows16-17 与 rows28-29 的两层可破坏瓦挡住，S2 无 Morph Ball/Bombs、无向下瞄准（`PlayerAction` 10 态无 AimingDown），无法通过；room4 的竖向邻接需跨 5 个房间且多敌人，不满足“无 provisions 注入、避开敌人接触（health=768）”的场景约束。因此本规格的 T2 非平凡覆盖要求改为其余 6 个新字段（`scroll_x`/`scroll_direction`/`map_x`/`map_y`/`door_entry_status`/`door_scroll_status`）；`world.scroll_y` 仍要求字段注册、oracle 映射、modern 投影与检查点恒等 0 验证，其上/下滚及非零 `scroll_y` 语义由 `crates/game-rules-nes/src/scroll.rs` 单测覆盖，并在 findings 登记为显式覆盖缺口（不得宣称其已获 T2 非平凡覆盖）。
- 现有 22 场景不改观察合同（除非为字段/场景所需且说明并重采）；`provisions`/movie_slice 限制不变；不新增 elevator 契约场景（G-S2-1）。

### 5.5 回归与重采清单

- 现有 22 场景分类表：**11 legacy**（boot-title-start、door-transition、elev-norf-room-load、elev-norfair-transition、input-conflict、jumpledge、leftwalk、killenemy、password-justin、shoot-aim-down、shootprobe）+ **4 `s1-*`** + **6 `s2-s1-*`** + **1 T1 movie_slice** = 22。新 mapping 下 22 个 oracle 全部重采，body 第 2 行起逐字节同旧、仅 header `mapping_version` 变；S1 10 个 modern T2 场景不回归。
- 新增 3 个 `s2-s2-*` 场景后 modern T2 = 13（S1 10 + S2 3）；legacy 11 场景仍只做 legacy 基线口径：`run --kernel legacy --runs 1 --skip-oracle --build 0bc53ecb`，首分歧/未覆盖与阶段 0 基线一致（旧核心未改，不应有变化）。
- T1 any%（28,690 帧）：oracle 重采 body/事件计数同（`player_shot=42` 等）；只记录 S2 可表达范围内的字段/首分歧/未覆盖缺口（不要求 T1 到结局、不伪造 `ending_reached`、不把 T1 当 modern T2 通过）。
- l4/all：`l4` 172 格 PASS（不新增白名单/放宽）；`all` RC=1 仅既有 SELFTEST T1⑥ 等已登记失败；记录本次是否新增失败。

## 6 工具改动汇总

- `data/contract/observation_map.json`（7 字段/evidence/since）、`scenarios.json`（3 新场景）、`cases/`（新输入 case）。
- `tools/contract/oracle_adapter.py`（`world.scroll_direction` 派生；新字段规则注册/测试；`capture_addresses` 自动覆盖）；`tools/contract/schema.py`（如 schema 新字段/`since` 校验需要，保持向后兼容）；`run.py`（如新场景/检查点/工具 CLI 需要）；`tools/tests/test_contract_{schema,oracle_adapter,run}.py` 及新增/更新测试。
- `crates/game-shell-pc/src/modern.rs`（observed state 世界字段、`build_scene` 真实场景、contract-shots）；`crates/game-shell-pc/src/contract.rs` 如需新字段/验证对照；`crates/game-render-nes`（动态 GFX/调色板/场景；保持公共 API）；`crates/game-rules-nes`/`game-domain` 新模块与测试；无新增 crate 依赖（`game-rules-nes` 仅用 `game-domain`+`game-data`）。
- 门禁：不改 `gates/` 规则/阈值/白名单；`rust_test_count` 基线按实际新增测试只升并写 reason（history 留痕）；`data/` 证据门禁字段在 commit message 带 `Evidence`/`Confidence`。

## 7 旧核心差异与已知纠正（以现行旧核心 + ROM 为准）

> 本节不以修前 findings 作为现行旧核心缺陷清单；现行旧核心已包含下列修复（只读冻结，S2 不改它）。

- **电梯十态/相位**：现行旧 `world/elevator.rs` 已按 #550 去除 `iter_wait` 近似（`elevator.rs:14/:516-521` 注释与状态机）；`vertical-scroll-y-offset.md` 的 2px 偏差为修前历史，S2 新内核按 ROM `UpdateElevator` 十态与现行旧核心语义实现，不把 `iter_wait` 列为待修缺陷。
- **竖滚门 `L8B6D`**：现行旧 `world/update.rs:237-250` 已实现（#154）`L8B6D` 续步；S2 新内核按 ROM + 现行旧核心实现，`door-bidirectional.md` 中修前 `$84` 错向属历史。
- **`TempScrollDir` 列流/调色板**：现行旧 `world/room_draw.rs:1048-1055` 已写回 `TempScrollDir`；`world/room_load.rs:52` 已修正调色板切换；`scroll-column-streaming.md` 的列空现象属修前记录；S2 新内核按现行旧核心 + ROM 实现列流。
- **旧核心已有的门实现与 S2 范围**：现行旧 `world/room_draw.rs:528-558` 的 `load_door` 对蓝门/蓝+换音乐门直接设开启状态；红门/十发导弹门依赖 `pu_MISSILEDOOR` 道具历史（`items-equipment.md:29,155`）。S2 新内核只实现蓝/蓝+换音乐/竖向蓝门（与现行旧核心一致）；红/导弹门及历史由 S4 承接（G-S2-2），不是“S2 缺陷”。
- **S1 占位边界被 S2 替换**：`destroyed_tiles` 不持久→房间状态持久化（R-ROOM-5）；S1 `0x4E` 门瓦被当固实碰撞→蓝门门瓦/门对象系统（R-DOOR-2）；`Player` 的 `EnteringDoor`/`Elevator` 动作未实现→门/电梯过渡中实现（门契约场景 S2，电梯契约场景 G-S2-1）；`Sim` 仅起始房→任意房间世界图；`build_scene` 静态格+占位精灵→真实房间/滚动/调色板/HUD 投影（R-PRES-1/2）。
- **旧房间机制场景**：`door-transition` 已证实不是门过渡（仅载房链）；S2 门验证必须用新 `s2-s2-door`（真实蓝门路径）；不把它重命名或复刻成门证据。
- **旧核心/规格 bug 保留/更正**：S2 不修改旧核心；若规格文本与 ROM 冲突按 ROM 并在规格原地加 `【YYYY-MM-DD 更正】`（用户纪律）。历史 findings 记录修前现象，不作为现行缺陷或 S2 待办。
- **敌人对象**：房间流中的敌人/敌方对象记录在 S2 新内核中只解析跳过，不生成实体/不触发受伤（S3 实现）；初始房已存在的敌人对象在 S1 findings 记录，S2 场景必须避开接触并保持 health 768 等可观察证据；不把“无敌人”写成房间事实。
- **已知偏差/假设**：`Exploding` 2 tick 简化、炸弹奇偶 `frame_count` 等为 S1 已知偏差，S2 场景/T1 回归监视；S2 的实施假设（真实门输入可达、room-load 检查点选择、截图 smoke、T1 可表达窗口）在 Task 中验证并记录，验证前不得当成合同或通过依据。

## 8 验收（可执行）

1. **语义单测**：`cargo test -p game-domain -p game-rules-nes` 覆盖新世界/滚动/相机/门/电梯/HUD 规则与边界、确定性；每个规则至少 1 个正例 + 1 个边界/反例；严格目录边界/架构/无 hex/无 env hook 门禁通过。
2. **契约**：`pytest tools/tests/test_contract_*.py` 通过；`gates/cli.py check` 通过且 PASS/SKIP/TOLERATED 显式打印（预期 PASS=26/FAIL=0/SKIP=3/TOLERATED=1，读数以本次运行为准）；`run.py check` 验证 26 字段/15 事件/3 个新增场景（总场景 25）和 mapping_version。
3. **新场景 T2**：3 个 `s2-s2-*` 场景 `run --kernel modern --runs 3` 全 `match`、`first_divergence=None`、`not_covered=[]`、每侧 3 次流 sha 唯一；6 个新字段有非平凡覆盖（`world.scroll_y` 按 §5.4 【2026-12-18 更正】仅验证投影恒等 0 并由单测覆盖，写入 findings 表）；3 个新场景 `observe_events: []`、不比较 room 加载中间值。T2 只断言 §5.1 观察字段；房间结构/属性/调色板/可破坏覆写/黑窗时序、门 `DoorDelay`/`SamusDoorData`、HUD 显示由单测 + `--contract-shots` 像素 smoke 验证（finding 记录，不得声称 T2 已逐帧验证）。电梯不新增 T2 场景（G-S2-1），由 Task5 单测覆盖。
4. **重采/回归**：现有 22 场景（11 legacy + 4 `s1-*` + 6 `s2-s1-*` + 1 T1）新 mapping oracle body 逐字节同旧；S1 10 个 modern T2 场景不回归；legacy 11 与阶段 0 基线一致；T1 any% 28,690 帧 oracle 重采 body 同/事件计数同（不伪造结局、不要求到结局）；S1 场景/截图无回归。
5. **门禁/边界**：`cargo test --workspace --locked` 全绿（基线只升）；`gates/cli.py l4` 记录 PASS；`gates/cli.py all` 记录结果与唯一既有失败；旧核心、`refs/`、`rom/`、比较器、阈值、白名单无改动；`game-data`/`game-render-nes` 公共 API 兼容（旧核心测试通过）；strict 目录 NES 词/hex 扫描=0。
6. **呈现 smoke**：`--contract-shots` 在 S2 场景检查点输出画面记录（路径/帧/摘要入 findings），单元测试断言场景元素（房间格/调色板/视口/HUD/门/电梯/精灵）；`s1-*` 图标/画面无回归。
7. **文档与流程**：规格/计划/findings/退役账本 §4（S2 行：新内核已替代、旧实现冻结待阶段 4 删）/开发规划 §5.1 状态同步；每 Task verifier pass 记录；S2 出口 `v-stage2-s2-exit` pass；不宣称阶段 2 整体出口达成（T1 到结局/默认内核切换等留给后续）。

## 9 证据锚

- 上位/流程：`docs/design/modern-rewrite-development-plan.md` §5；`docs/design/legacy-retirement-ledger.md` §4/§5/§6/§8/§10；`docs/design/modern-rewrite-charter.md`；`docs/spec/presentation-contract.md`；`docs/spec/stage2-slice1-player-weapons.md`（S1 基线/已知边界）。
- 世界/房间：`docs/spec/room-data-format.md`、`docs/spec/room-structures.md`、`docs/spec/room-load-cycles.md`、`docs/findings/room-sweep.md`、`refs/m1disasm/SRC/rooms.asm`、`items.asm`、`constants_ram.asm`，旧 `world/room_load.rs`/`room_ram.rs`/`room_draw.rs` 与 ROM `prg7_engine.asm`（载房链 `:8674` 等）。
- 滚动/相机：`docs/findings/{camera-scrolly-audit,scroll-column-streaming,scroll-content-mapping,vertical-scroll-y-offset}.md`、`docs/spec/scroll-work-accounting-v2.md`、旧 `world/camera/*`、`world/scroll_blocks.rs`、`world/update.rs`。
- 门：`docs/spec/doors-elevators.md`、`docs/findings/{door-system-audit,door-bidirectional,door-entry-no-room-switch,door-open-chain,door-traversal-collision,mechanism-scene-door-transition}.md`、旧 `world/door.rs`、ROM `prg7_engine.asm`。
- 电梯/区域：`docs/spec/doors-elevators.md`、`docs/findings/{elevator-evidence,elevator-y-2px,vertical-scroll-y-offset}.md`、旧 `world/elevator.rs`、ROM `07:D7B3` 附近。
- 呈现/HUD：`docs/spec/graphics-pipeline.md`、旧 `ui/hud.rs`、`crates/game-core/src/render/*`、`crates/game-render-nes/src/*`、`data_display_tbl`/`GFXInfo` 数据（`game-data`）。
- 契约/工具：`data/contract/{observation_map,scenarios}.json`、`tools/contract/{schema,oracle_adapter,run,compare}.py`、`docs/findings/stage2-slice1-player-weapons.md`（S1 契约/场景基线）、T1 `movies/eien86-6725M.inputlog`/`cases/`。
- 纪要不是证据：`game-core` 旧实现仅作参照，凡与 `refs/m1disasm`/oracle 冲突以 ROM 为准（用户 m18418）。

## 10 工作包（实现阶段计划据此展开，命名/验收见 plan）

| 包 | 内容 | 产出/验收 | 复核 |
|---|---|---|---|
| WP-S2.1 | 领域/世界状态：滚动方向/视口/门/电梯/HUD 语义类型与 `Sim` 世界容器接口 | 新类型 + 单测 + strict 扫描通过；接口冻结给后续 Task | 独立 verifier |
| WP-S2.2 | 任意房间载入与内容：房间流/属性/结构/特殊物品（门/电梯/调色板）/可破坏瓦状态；房间切换数据 | 载房单测 + 房间/属性与 S1 起始房无回归；旧核心对照证据 | 独立 verifier |
| WP-S2.3 | 滚屏与相机：横向列流/世界图邻格/名表/列流让出；`Viewport/Camera` 不变量；竖向滚动（依赖电梯） | 语义单测 + `s2-s2-scroll`/`s2-s2-room-load` 场景支持（契约 Task 在后） | 独立 verifier |
| WP-S2.4 | 门系统：门记录/锁/门瓦/开门、`SamusEnterDoor`/`ScrollDoor`/`SamusDoor`/`L8B6D`/出门；接入 S1 投射物撞门 | 门单测 + `s2-s2-door` 真实门场景就绪；旧 S1 无回归 | 独立 verifier |
| WP-S2.5 | 电梯/区域切换：十态、`ElevatorType`、`SamusElevator`、换区/调色板/淡入淡出、`0x8F` 请求、与现行旧核心一致（历史 2px 记录） | 电梯单测（十态/换区/0x8F 请求）+ 区域切换证据；契约场景延后（G-S2-1） | 独立 verifier |
| WP-S2.6 | HUD 语义与呈现：DisplayBar/数字/导弹/能量罐/逃生计时模型与投影；`build_scene` 真实房间/滚动/调色板/精灵/HUD；`game-render-nes` 动态 GFX/调色板（API 兼容） | 单元测试场景元素 + `--contract-shots` 截图 smoke + S1 截图无回归 | 独立 verifier |
| WP-S2.7 | 契约扩展：7 字段/规则/observer/adapter + 3 新场景 + mapping_version 重算 + 现有 22 oracle 重采/T2 + legacy 11 回归 | `run.py check`、`run --runs 3` 全 match、旧 body 同、workspace/gates 读数；文档回填 | 独立 verifier |
| WP-S2.8 | S2 收口/出口：新旧证据汇总、ledger/plan/findings 更新、T1 可表达范围记录、全量回归/gates、切片出口独立复核 | S2 出口复核 pass；不夸大为阶段 2 出口 | `v-stage2-s2-exit` |

> 每个 WP 的实现细节在实施计划中拆 Task（含 Files/Interfaces/Steps）；每 Task 独立 branch + verifier pass 后才合并。规格复核通过前不得进入实现。
