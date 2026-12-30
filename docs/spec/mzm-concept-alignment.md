# MZM 概念对齐与架构清理规格（方案 B）

> 【2026-12-31 更正：Task 5D/6 后】现行存档为 `SaveSnapshotV4`（schema=4，`content_schema_version`，不存 NES viewport 页/scroll 字段，V1–V3 仅兼容读入迁移；见 `docs/spec/save-snapshot-format.md`）；`ModernRules`/`--modern-actions` 已于 Task 5B 删除（现代动作无条件）；`gates/cli.py l4`/`completeness-ratchet`/`bankvars` 已于 Task 6 从 GATES/CLI 退役。下文 `SaveSnapshotV3`、`--modern-actions`、旧门禁与旧 crate 路径（game-engine/game-domain）均为 2026-12-29/30 历史记录，以日期更正为准。
> 状态：用户 m37741 选定方案 B（先写本 spec，按 B 实施，完成后由子 agent 对抗复核）。
> 【2026-12-30 更正：用户 m47143/m47164】简化地图模型（仅 Minimap 位图、删除 `RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`RoomGraph` 等，m40788 裁定）已被去 NES 保真重构推翻：`RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`RoomGraph`（MZM 对齐）将按 [docs/superpowers/plans/2026-12-30-de-nes-fidelity.md](../superpowers/plans/2026-12-30-de-nes-fidelity.md) Task 2 重写恢复为唯一内容模型；本文件 §3.1/§3.2 的「已删除/不引入」表述为历史，待 Task 2 新 spec `docs/spec/room-content-format.md` 取代。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md)、[验收范式](acceptance-paradigm.md)。
> 参考实现：`refs/mzm`（Metroid: Zero Mission 社区反编译，只读线索，D5；不复制代码/数据）。
> 配套：[MZM 资源/房间/渲染分析](../findings/mzm-resource-room-rendering-analysis.md)、[Phase 0 现代化计划](../superpowers/plans/2026-12-29-mzm-modernization-adaptation-plan.md)、[现代引擎能力 backlog](../design/modern-engine-capability-backlog.md)。

## 1. 摘要

本轮不是继续给现有代码打补丁，而是先把「房间、地图、相机/滚动、模式、图层、存档」六个概念对齐到 MZM（官方重制版）的程序结构，明确哪些概念必须继承、为什么、怎么落，并同步清理以 NES 复刻为默认假设的 crate 划分。目标架构采用方案 B：

- 新建 `game-engine`：规则无关的引擎内核语义层（视口几何、相机状态、地图/世界语义、活动/模式状态、图层组织；后续切片持续填充）。
- 原 `game-sim` 在 S1 改名为 `game-rules-nes`，2026-12-29 再由 `game-rules-nes` 改名为 `game-core`（用户 m39058 裁定）：NES 1986 规则内核（保真行为不变）。
- 原 `game-present` 改名为 `game-render`：中立呈现契约（Scene/Renderer 接口）。
- 原 `game-present-nes` 改名为 `game-render-nes`：NES 保真渲染后端。

本轮完成 spec 与方案 B 的第一切片（S1：crate 落位、依赖门禁、引擎内核基础类型迁移），不改小地图实现、不改 NES 规则行为、不引入 MZM 数据或能力。S2 起按切片推进场景图层/叠加渲染、房间定义与实例、相机与滚动语义、模式状态机与存档分层；小地图在房间语义落地后再讨论。

## 2. 目标、非目标与约束

### 2.1 目标

1. 用 MZM 的语义概念重述本仓的领域模型：RoomDefinition/RoomInstance、AreaMapGrid/WorldData、CameraState/ScrollRegion、GameMode、语义图层、分层存档。（2026-12-29 更正：按用户 m40788 裁定，地图领域模型简化为每区 32×32 `Minimap` 位图 + 当前屏幕格；`RoomDefinition/RoomInstance/AreaMapGrid/WorldData` 已删除，见 §3.1/3.2）
2. 清理以 NES 为默认的 crate 架构：明确的引擎层；规则层与渲染层解耦；渲染后端可替换；叠加层进入语义场景。
3. 给出可执行的切片计划与每片的验收门禁；本轮落地 S1。
4. 回答架构问题：是否需要引擎层（需要）、是否抽象图层（需要，语义层）、渲染层怎么做（引擎状态→中立 Scene→具体后端）、headless 程序是否保留（保留为同一引擎的 driver）。

### 2.2 非目标（本轮不做）

- 不重写 NES 规则内核；不改默认路径行为；不改模拟 tick 顺序（D4）。
- 不把 NES 单屏房间自动改造成多屏房间；不改变 NES 关卡/房间数据。
- 不引入 MZM 的 GBA 硬件机制（240×160、15×10 块、4 BG/VRAM/DMA/硬件滚动、BG3 视差、RLE/LZ77 解压），不复制 MZM 代码/数据（D5）。
- 本轮不实现小地图/地图 UI；不实现宽屏画面填充（S2）。
- 不恢复旧的 `legacy-core`/`game-leaf`/`game-oracle`。

### 2.3 约束

- D3/D4：ROM 与 NES 行为是保真默认路径的唯一真相；原版 quirks 只登记不修。
- D5：MZM 仅作结构线索；语义结论须自证，不照抄。
- D8：验收以功能用例+人看录像为准；视觉像素对拍仅 smoke。
- §8 禁止逻辑层测试钩子；strict 源码扫描（NES 概念/地址不得进入领域、规则与引擎/呈现契约层）。
- 小步提交；门禁改动单独 commit；任何步骤完成后独立 verifier 对抗复核，verdict=pass 才算完成。

### 2.4 现状关键事实（证据指针）

- NES 房间布局固定 32×30 格（256×240）：`crates/game-sim/src/content.rs:14-16`（改名后 `crates/game-core/src/content.rs`）。
- 世界图 1024B（32×32），以 `map_y*32+map_x` 查房号：`crates/game-core/src/world.rs:12-41`；实测 WorldMap 1024 格中 511 个非 FF 格、47 个不同房号（46 个房号重复，房号 6 占 44 格最多；复算：ROM 头后 PRG 偏移 `0x253E` 起 1024 字节按非 FF 计数）→「房间定义模板」与「地图屏幕格」不是一回事。
- NES 滚动：页面滚动触发阈值 113/143、scroll_x 0..255 回绕、翻页、载房冻结：`crates/game-core/src/scroll.rs:16-49`；规范 `docs/spec/stage2-slice2-world-presentation.md:76-105`。
- 现代相机：`crates/game-engine/src/camera.rs:11-65`，只被 `SimSession` 更新，渲染不消费（`crates/game-app/src/view.rs:200-214` 仍用 NES 页滚动）；相机夹取到 room−viewport。
- 小地图/暂停地图/存档反馈在 `crates/game-pc/src/main.rs:565-586` 对裁剪后的 RGB 后处理；`crates/game-app/src/ui.rs:157-264`（`draw_map_cell`/`draw_minimap`/`draw_pause_map`/`draw_save_feedback`）。
- 地图投影：`crates/game-engine/src/map.rs` 的 `MapProjection`/`project_minimap` 由每区域 32×32 `Minimap` 已探索位图投影；探索位图在 `crates/game-domain/src/world.rs`（`Progress.minimap`），会话 `crates/game-app/src/session/mod.rs` 每帧标记当前视口格；存档 `SaveSnapshotV3`（MDSV/版本 3，兼容 v1/v2 读入，`SaveWorldData.minimap` 存全部区域位图 + 旧档迁移用 `legacy_explored`）：`crates/game-domain/src/save.rs`。（2026-12-29 更正：按用户 m40788 裁定删除 `AreaMapGrid/WorldData/RoomDefinition*/RoomInstance/CellCoord/Explored/project_world_map/project_area_map/area_map_grid` 等照搬 MZM 的中间抽象，地图模型简化为「每区 32×32 小地图位图 + 一份存档」）
- MZM 房间为多屏（clipdata 宽高，16px 块，15×10 块/屏，clipdata 缓冲 1024 块=最多 32×32 块）：`refs/mzm/src/room.c:381-382`、`refs/mzm/include/structs/room.h:131`；`refs/mzm/src/data/rooms/norfair/norfair_0.c:4-14`。
- MZM 滚动区域 8 字节/项，最多 2 个同时生效，期望相机与显示偏移分离：`refs/mzm/include/structs/scroll.h:8-28,104`、`refs/mzm/src/scroll.c:240-413,446-577`、`refs/mzm/src/scroll.c:723-862`。
- MZM 探索位图 `gVisitedMinimapTiles[AREAS][32]`（每屏 1 bit）；`gMinimapX/Y = (samusX / BLOCK_SIZE / SCREEN_SIZE_X_BLOCKS) + mapX`（Y 同理）：`refs/mzm/include/structs/minimap.h:10`、`refs/mzm/src/minimap.c:231-285`、`refs/mzm/include/structs/save_file.h:62-67`、`refs/mzm/include/types.h:53`、`refs/mzm/include/macros.h:531-537`。
- MZM 模式：`GameMode` 独立暂停地图、`SubGameMode` 门过渡/游玩/载房/死亡/NO_CLIP：`refs/mzm/include/constants/game_state.h:7-24,72-79`、`refs/mzm/src/in_game.c:49-183`。
- MZM 房间定义字段（tileset、BG0..3、clipdata、三层精灵层+事件、mapX/mapY、effect、music）：`refs/mzm/include/structs/room.h:62-89`。

## 3. 概念对齐（MZM → 本仓语义）

### 3.1 房间：定义（Definition）与实例（Instance）

**MZM 语义**：`RoomEntryRom/RoomEntry` 是房间定义（静态数据+运行态，含 bg/clipdata/sprite layers/mapX/mapY/effect/music）；地图格（屏）是 240×160 的格子，房间可跨多屏（clipdata 宽高）；`mapX/mapY` 是房间左上角在地图上的屏幕单元。房间身份为 `area + room id`，连接（门）引用 destination door，门指向 source room 完成切换。

**本仓现状（2026-12-29 更正，用户 m40788 裁定）**：地图语义对齐 MZM 的简化模型——每区域一张 32×32 已探索屏幕格位图（`game_domain::Minimap`，`visited[area][row]` 位图）+ 当前屏幕格（`MapProjection`），持久化在 `SaveSnapshotV3`。`RoomKey{area,index}` 仍是内容模板键（固定 32×30 布局）；`RoomGraph`/`RoomMetadata`/`default_room_graph`、`RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`WorldData` 等中间抽象已删除（不再保留）。

**目标语义（概念层，规则无关；2026-12-29 更正：以下为 MZM 概念对照，按用户 m40788 裁定本仓当前不引入这些 RoomDefinition/RoomInstance 中间类型，留待后续多屏房间切片时参考）**：

- `RoomDefinition`：静态定义——几何（宽×高，单位块/屏）、背景层与 tileset、clipdata/碰撞、对象/精灵层、地图原点（屏幕单元 `map_x/map_y`）、滚动区域、可选效果与音乐、连接/门。
- `RoomInstance`：地图上的一个实例——`AreaId` + 定义 key + 屏幕原点 + 覆盖的屏幕范围 + 运行时状态（实体/事件）。
- `ScreenCell`：地图单元 = 一屏（NES 256×240 / MZM 240×160 只是像素口径，不是概念）；地图网格 32×32。
- 房间身份 = 实例 id（区域+屏幕/定义引用）；实例可引用同一 `RoomDefinition` 多次。

**NES 适配（S3 历史记录；2026-12-29 已按用户 m40788 裁定删除相关类型）**：NES WorldMap 每格 = 一个 1 屏 `RoomInstance`，引用该格房号对应的 NES 房间定义（`room_streams(area)[index]`）；同房号多格 = 多实例共享模板，**不自动合并**为多屏房间（假设 A1，数据未证明分组规则前不做推断）。地图投影与探索改为按屏幕格位图；`RoomKey` 保留为内容模板键。

### 3.2 地图与探索：小地图位图（Minimap）与存档

**MZM 语义**：每区 32×32 地图，每格 1 bit 已探索；探索位随切房/帧/拾取/读档更新；`SaveWorldData` 持久化 explored、never-reform blocks、items、hatches、events。

**本仓现状（2026-12-29 更正，用户 m40788 裁定）**：`Progress.minimap: Minimap` 每区 32×32 位图；`MapProjection{area, explored: Vec<MapCell>, current}` 由 `game_engine::map::project_minimap` 从位图投影；`SimSession::step()` 在 `Mode::Game` 标记当前视口格；存档 `SaveSnapshotV3` 持久化全部区域位图（v2 `explored_cells` 按 `run.area` 迁入；v1/v2 的 `explored: Vec<RoomKey>` 跨区累积：v1 与 v2 空 cells 时全部保留，v2 非空 cells 时当前区以 cells 为准、其余区保留；会话恢复时按房间所属区域用 `world_room_number` 扫描 32×32 展开迁移）。

**目标语义（地图单元与探索持久化，经用户裁定简化）**：

- 小地图 = 每区域 32×32 位图（MZM `gVisitedMinimapTiles[area][32]` 语义：`u32[32]` 行位图），随切屏/帧标记；`MapProjection` 是位图的只读显示投影。
- 存档 = 一份 `SaveSnapshotV3`，其中 `SaveWorldData.minimap: Minimap` 存全部区域位图，`RunState` 存当前房间/玩家/相机；旧 v1/v2 读入迁移。
- 删除的中间抽象：`AreaMapGrid`/`WorldData`/`RoomDefinition`/`RoomDefinitionKey`/`RoomInstance`/`CellCoord`/`Explored`/`RoomGraph`/`RoomMetadata`/`RoomEdge`/`project_world_map`/`project_area_map`/`area_map_grid`/`default_room_graph`（用户裁定：它们照搬 MZM 且无必要；以 MZM 的简单模型为准）。

### 3.3 相机与滚动：CameraState 与 ScrollRegion

**MZM 语义**：

- `Scroll` 区域 = 8 字节 `{x_start, x_end, y_start, y_end, breakable_x, breakable_y, extended_direction, extended_value}`（块坐标），按当前 Samus 所在的至多 2 个区域合成相机期望位置（双区域取平均），可被破坏砖块/电梯扩展；边界夹到房间 clipdata 尺寸。
- 期望相机 `gCamera` 与显示偏移 `gBg1` 分离；`gScrollingVelocityCaps` 限制每帧偏移；锚点 X 居中、Y 60%；有锁屏时用锁定点/中点；无 scroll 区域房间走退化相机（X 居中、Y 60%、morph 偏移、边界夹取）；"屏幕移动而房间不动"的滚动语义由 BG 偏移表达。
- 地图单元=屏，`mapX/mapY` 是房间左上角屏幕单元。

**本仓现状**：NES 页滚动（阈值 113/143、翻页、scroll_x 回绕、冻结）在 `game-core::scroll` / `sim.rs`；引擎层另有一个 `Camera`（`crates/game-engine/src/camera.rs`，夹取+死区+平滑），由 app 的 `SimSession` 更新但不被渲染消费。两条轨道互不相干。

**目标语义（滚动区域与相机）**：

- `CameraState{desired, displayed, velocity_caps, anchor_x, anchor_y, lock_screen, no_scroll_fallback}`；`ScrollRegion{rect, breakable, extension}`；规则集（ruleset）决定相机/滚动算法。
- 现代 ruleset：按 MZM 概念用 scroll 区域+速度帽+锚点+锁屏实现；相机状态成为渲染输入（渲染消费 `displayed` 相机与视口）。
- NES 保真 ruleset：保留页滚动触发/翻页/回绕/冻结作为行为合同（D4），适配器把页滚动映射为场景的 `scroll_x/scroll_y/display_page`；不套用 MZM 区域算法。
- 视口几何 `ViewportGeometry` 是引擎/呈现契约的共享值；`camera.follow` 不再夹取到 NES 32×30 房，而由 ruleset 给出房间/滚动约束。

### 3.4 连接（门/区域/事件）

**MZM 语义**：门数据 `{type, source_room, x_start..y_end, destination_door, x_exit, y_exit}`；进入门后 `gLastDoorUsed = pDoor->destination_door`，新房间 `= pDoor->source_room`；有 area connection（区域切换）与 event 门（事件门槛）；门实体按房间数据加载。

**本仓现状（2026-12-29 更正，用户 m40788 裁定）**：`RoomGraph`/`RoomMetadata`/`RoomEdge`/`default_room_graph` 已删除（用户裁定地图模型简化为「小地图位图 + 存档」后无消费者）；NES 门/电梯仍由房间对象与 `decode_door_info`/`decode_elevator_info` 在 sim 中驱动；区域切换 `switch_area`。

**目标语义（连接数据）**：连接行为仍以 NES 门/电梯对象驱动为准；如后续现代内容包需要显式连接数据，再按新需求另立模型，不在当前地图模型中预置。

### 3.5 模式状态机（GameMode）

**MZM 语义**：`GameMode` 顶层（InGame/MapScreen/Title/GameOver/Cutscene 等）；`InGame` 内 `SubGameMode`（DoorTransition/Playing/LoadingRoom/Dying/NoClip）；暂停地图是独立 GameMode，不嵌套在 InGame 的 tick 里。

**本仓现状**：`game-domain::mode::Mode{Title,Game,Ending}`；`game-core` 内部有内容/暂停；`game-engine::mode::Activity{Explore,Paused,Map,DoorTransition}`（S1 从 app 迁入）只是镜像，输入路由用。

**目标语义（模式状态机）**：

`GameMode`（顶层：Title/Menu/Intro/InGame{phase}/Pause/Map/Ending）与 `InGamePhase`（DoorTransition/LoadingRoom/Playing/Dying/NoClip）；暂停/地图作为独立模式（暂停时模拟是否冻结由规则集/合同决定；app 不直接冻结 sim tick）；`Activity` 保留为旧名兼容或并入模式查询。

### 3.6 图层与场景（语义图层，不是 GBA 硬件层）

**MZM 语义**：BG0..BG3 各自 tileset/palette/滚动属性/压缩（BG3 视差），精灵层三层（default/first/second，按事件切换），HUD/小地图用对象/瓦片层渲染；渲染由 GBA 硬件完成。

**本仓现状**：`game-render::Scene{background:TileGrid, sprites:Vec<Sprite>, palettes, backdrop}`；`Renderer::render_scrolled_viewport`；小地图/暂停地图/存档反馈在 `game-pc` 对 RGB 后处理。

**目标语义（语义图层）**：

- `Scene` 增加语义图层：`Background`（可含多背景层：tiles/tileset/palette/scroll factor/priority/wrap）、`Sprites`、`Overlay`（HUD/Minimap/PauseMap/SaveFeedback）。图层是**语义**抽象（用于组合与后端映射），不是 GBA 的 BG0..3 编号。
- 后端（render-nes / 未来现代后端）把语义图层映射到硬件/像素；NES 后端的保真路径（256×240、8 sprites/scanline、优先级、CHR-RAM）不变；层抽象不得改变默认像素。
- 叠加层进入 Scene（由 app/engine 组装），shell 只做最终裁剪/缩放/呈现；解决宽屏右侧空白与小地图画在空白区的问题（S2）：宽屏视口下场景内容填满视口（从邻接屏幕/连续世界取内容，而非拉伸），minimap 锚定在游戏内容/视口之上。
- 渲染流程：`Engine state → game-core rules → app view projection → Scene（含 camera/viewport/overlay）→ Renderer backend → Frame → shell crop/scale/present`。

### 3.7 存档分层

**MZM 语义**：`SaveWorldData` 持久化探索位图、已破坏不再生砖块、道具、hatch、事件；房间/角色/相机为运行时态。

**本仓现状（2026-12-29 更正，用户 m40788 裁定）**：`SaveSnapshotV3`（MDSV/版本 3/3 槽/CRC32，兼容 v1/v2 读入）同时存 NES 世界态（area/room/map_x/map_y/scroll_x/scroll_y/display_page/direction/scroll_blocks/player）、`camera_x/camera_y`、`SaveWorldData.minimap: Minimap`（全部区域 8×32 行 u32 位图）与 `legacy_explored: Vec<RoomKey>`（仅 v1/v2 读入时非空，供会话迁移）；v2 的 `explored_cells` 读入时按 `run.area` 迁入位图（v2 非空 cells 时当前区以 cells 为准、其余区 `explored` 保留），v1/v2 的 `explored` 列表由会话按各自区域用 `world_room_number` 扫描 32×32 展开迁移。

**目标语义（存档分层）**：

`SaveWorldData`（持久：小地图位图、道具、Boss 状态等）与 `RunState`（房间/玩家/相机/实体瞬态）分层；存档格式版本化+迁移（v1 → v2 → v3；v3 用 `Minimap` 替代 `explored`/`explored_cells`；旧档可迁移）；NES 旧档读入兼容。

## 4. 目标架构（方案 B）

### 4.1 crate 职责与依赖

| crate | 角色 | 依赖 | 禁止 |
|---|---|---|---|
| `game-domain` | 纯领域值对象 | 无 | 全部其他 crate |
| `game-engine`（新） | 规则无关的引擎内核语义：视口几何、相机状态、小地图投影（`Minimap`/`MapProjection`）、活动/模式状态；后续 CameraState/GameMode/图层 | `game-domain` | `game-data`/`game-platform`/`game-render`/`game-render-nes`/`game-core`/`game-audio-apu`/`game-app`/组合根/工具 |
| `game-core`（原 `game-sim`，S1 后曾名 `game-rules-nes`） | NES 1986 保真规则内核 | `game-domain`、`game-data`（后续可消费 `game-engine`） | `game-platform`/`game-render`/`game-render-nes`/shell/oracle/app/组合根/工具 |
| `game-render`（原 `game-present`） | 中立呈现契约：`Scene`/`TileGrid`/`Sprite`/`Renderer`/`AudioRenderer`/`Frame` + 视口几何重导出 | `game-domain`、`game-engine` | `game-data`/`game-platform`/`game-core`/`game-render-nes`/后端/app/组合根/工具 |
| `game-render-nes`（原 `game-present-nes`） | NES 保真渲染后端 | `game-render`、`game-data` | `legacy-core`/`game-platform`/`game-shell-pc`/`game-oracle`/`game-leaf`/`game-core`/`game-engine`/app/组合根 |
| `game-audio-apu` | APU 保真音频后端 | `game-render`、`game-domain` | 平台/shell/oracle/game-core/app/组合根/`game-data`/`game-engine`/`game-render-nes`/工具 |
| `game-app` | 会话装配、输入/脚本、存档调用、UI 流程；不依赖任何具体后端 | `game-platform`、`game-engine`、`game-core`、`game-render`、`game-domain`、`game-data` | `game-render-nes`/`game-audio-apu`/组合根/工具 |
| `game-contract` | 无头契约采集/比较测试台（组合根，仅测试链） | 可依赖 `game-app`/`game-engine`/`game-core`/后端等 | `legacy-core`/`game-leaf`/`game-oracle`/`game-pc`/`game-tools`/`pack-tool` |
| `game-pc` | 产品入口（组合根） | 可依赖 `game-app`/`game-render-nes`/`game-audio-apu`/`game-platform`/`game-shell-pc` | `legacy-core`/`game-leaf`/`game-oracle`/`game-contract`/`game-core`/`game-domain`/`game-engine`/`game-tools`/`pack-tool` |
| `game-platform` | 平台 trait | 无 | 其他（保持） |
| `game-shell-pc` | PC 平台壳 | `game-platform` | 其他（保持） |
| `game-tools` / `pack-tool` | 离线工具/ROM 打包 | 保持现状 | 后端/组合根 |

```mermaid
flowchart TB
  DOMAIN["game-domain<br/>纯值对象"] --> ENGINE["game-engine<br/>引擎语义（新增）"]
  DOMAIN --> RULES["game-core<br/>NES 规则内核（原 game-sim）"]
  DATA["game-data<br/>内容包/ROM 表"] --> RULES
  DOMAIN --> RENDER["game-render<br/>呈现契约（原 game-present）"]
  ENGINE --> RENDER
  RENDER --> RENDERNES["game-render-nes<br/>NES 保真后端（原 game-present-nes）"]
  DATA --> RENDERNES
  RENDER --> AUDIO["game-audio-apu<br/>APU 后端"]
  DOMAIN --> AUDIO
  PLATFORM["game-platform"] --> APP["game-app<br/>会话/装配"]
  ENGINE --> APP
  RULES --> APP
  RENDER --> APP
  DOMAIN --> APP
  DATA --> APP
  APP --> CONTRACT["game-contract<br/>组合根"]
  APP --> PC["game-pc<br/>组合根"]
  RENDERNES --> CONTRACT
  RENDERNES --> PC
  AUDIO --> CONTRACT
  AUDIO --> PC
  PLATFORM --> CONTRACT
  PLATFORM --> PC
```

### 4.2 依赖门禁（与上图一致）

- `gates/cli.py`：`DEP_KNOWN_PACKAGES` 增 `game-engine`、改名三件套；`DEP_BACKEND_PACKAGES={"game-render-nes","game-audio-apu"}`；`DEP_FORBIDDEN` 按 §4.1 表更新（`game-engine` 新增条目；`game-core`/`game-render`/`game-render-nes`/`game-app`/组合根/音频名替换）。
- `gates/architecture_boundary.py`：`STRICT_DIRS` = `game-domain`、`game-engine`、`game-core`、`game-render`、`game-app`；豁免目录中 `game-present-nes` 改 `game-render-nes`。
- `gates/cli.py CORE_SRC_REL` 指向 `crates/game-core/src`；`gates/miri.sh` 默认 crate 改名；门禁自测 fixture 同步更新。
- 依赖规则只允许图上的方向；`game-app` 仍不得依赖任何具体后端；`game-engine` 不得依赖规则/呈现/数据/平台。

### 4.3 图层与渲染流（S2 落地）

```mermaid
flowchart LR
  SIM["规则内核状态<br/>(game-core / 未来现代 ruleset)"] --> VIEW["app 场景投影<br/>scene_view"]
  VIEW --> SCENE["Scene<br/>viewport/camera + Background layers + Sprites + Overlay layers"]
  SCENE --> REND["Renderer 后端<br/>NES 保真 / 现代"]
  REND --> FRAME["Frame (逻辑 W×H RGB)"]
  FRAME --> SHELL["shell/窗口<br/>仅裁剪/缩放/呈现"]
```

- 叠加层（minimap/pause map/save feedback）不再在 `game-pc` 对 RGB 后处理，而是 Scene 的 `Overlay` 图层（由 app/engine 组装，位置相对视口/游戏内容）。
- 宽屏：Scene 的 viewport 与相机决定可见区域；NES 适配器在宽屏下从连续世界/相邻屏幕取内容填满视口（具体策略 S2 决定），默认 256×224 路径像素不变。

### 4.4 headless / driver 定位

同一个引擎内核由多个 driver 消费，不为 headless 另建引擎：

- `game-pc`：产品入口（窗口 + `--headless` / `--index-face` / `--script` / `--tas-sched` / `--audio-dump`）。
- `game-contract`：无头契约采集/比较测试台（组合根，仅测试链）。
- `game-tools`：离线分析工具（事件 join、slot 时间线、冻结回放）。
- `pack-tool`：ROM → 内容包。
- `game-shell-pc`：平台壳（窗口/输入/时钟），不承载游戏规则。
- 不恢复 `game-oracle`；旧核心已退役。

### 4.5 引擎层边界（回答用户问题）

| 问题 | 结论 |
|---|---|
| 是否需要明确的引擎层？ | 需要。`game-engine` 承载规则无关语义（房间定义/实例、地图/世界、相机/滚动、模式、图层组织），并作为 `game-render`、`game-core`、`game-app` 的共同下层。方案 B 现在建 crate；S1 只迁入已存在的引擎级类型（viewport/camera/map projection/Activity），S2–S6 持续补充语义模型。 |
| 是否抽象不同图层？ | 需要，但抽象的是**语义图层**（Background/Sprites/Overlay，可多背景层带滚动因子/调色板），不是 GBA 的 BG0..3 或 NES nametable 编号；后端负责映射到硬件/像素。NES 默认路径必须像素不变。 |
| 渲染层怎么做？ | 引擎/规则状态 → app 场景投影 → 中立 `Scene`（含 viewport/camera/overlay）→ `Renderer`（`game-render-nes` 或未来现代后端）→ `Frame` → shell 只做最终裁剪/缩放/呈现。叠加层进入 Scene，不再在壳层对 RGB 后处理。`ViewportGeometry` 归 `game-engine`，`game-render` 重导出以兼容现有调用方。 |
| headless 等执行程序是否保留？ | 保留，但定位为同一引擎的 driver，不是独立架构：`game-pc --headless`、`game-contract`、`game-tools`、`pack-tool` 继续存在；`game-oracle` 不恢复。 |
| `game-core` 会依赖 `game-engine` 吗？ | 目标会（规则内核消费引擎语义）；S1 不改行为、不新增依赖；2026-12-29 地图模型简化后 `game-core` 已移除 `game-engine` 依赖（无消费者），后续按需再加入，门禁允许该方向。 |

## 5. 切片计划

| 切片 | 内容 | 验收 |
|---|---|---|
| S1（本轮） | 方案 B 落位：新建 `game-engine` 并迁入 `ViewportGeometry`/`FRAMEBUFFER_HEIGHT`/`NES_VIEWPORT`/`WIDESCREEN_VIEWPORT`、`Camera`/`CameraConfig`、`MapProjection`/`project_area_map`/`MAP_GRID`（`project_area_map` 随 S3 删除，2026-12-30 注）、`Activity`（含观察逻辑）；`game-sim`→`game-rules-nes`（2026-12-29 改名 `game-core`）、`game-present`→`game-render`、`game-present-nes`→`game-render-nes`；更新 Cargo/workspace、全仓 use/引用、gates 依赖矩阵与 strict 路径、门禁自测 fixture、miri/README、docs 中的 crate 名；`route_pad_input` 留在 app（依赖 PadState）；行为不变、像素不变 | `cargo test --workspace --locked`；`python3 tools/contract/run.py check`；`python3 gates/cli.py check`（含 dependency-direction、architecture-boundary、rust-tests、doc-links 等）；独立 verifier 对抗复核 pass |
| S2 | 语义图层：`Scene` 增加 Background layers/Overlay layers；minimap/pause map/save feedback 从 `game-pc` 后处理迁入 Scene；宽屏视口从连续世界取内容填满、无右侧空白；叠加锚定游戏视口；默认 256×224 保真像素不变 | 测试 + 契约 check + `gates/cli.py visual`/`l4` 不回退 + 截图（满足用户 m37521） |
| S3 | 小地图与探索：`Minimap`（每区 32×32 位图）+ `MapProjection`/`project_minimap`；探索改屏幕格位图；存档 v3 迁移（v1/v2 兼容）。2026-12-29 更正（用户 m40788）：不做 `RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`WorldData` | 单测（每区 32×32 位图/迁移）+ 契约 + 保真回归 |
| S4 | 相机与滚动语义：`CameraState`/`ScrollRegion` modern ruleset（双区域平均、速度帽、锚点、锁屏、无 scroll 退化）；NES 页滚动保持；相机成为渲染输入（与 viewport 联动）；死区/平滑迁移或由 ruleset 表达 | 单测 + 契约 + 视觉/截图；NES 默认行为零变化 |
| S5 | 模式：`GameMode`/`InGamePhase` 状态机（暂停/地图独立模式），`Activity` 归并。2026-12-29 更正（用户 m40788）：`RoomGraph`/`default_room_graph` 连接边已删除（不保留）；连接仍以 NES 门/电梯对象驱动 | 单测 + 契约 |
| S6 | 存档分层：`SaveWorldData`/`RunState`；版本化+迁移（v1→v2→v3，v3 存 `Minimap` 全区位图）；道具/hatch/事件/不再生砖块后续持久化 | 存档测试 + 契约 + 迁移测试 |
| S7 | 小地图/地图 UI：基于探索位图+当前格，叠加在 Scene；HUD 3×3 局部窗（当前格居中、每格 8px，对齐 MZM `MinimapDraw` 的 3×3 居中网格语义；边缘行为已知差异：MZM 越界回退绘制 `limit` 瓦片，本实现越界格不画）+ 暂停整区 32×32 全图（2026-12-30 按用户 m41556「继续推进计划」与 m40621「地图语义优先对齐 MZM」**暂定实施**选项 A，待用户确认；仍为灰/黄纯色块，不含 MZM 房间形状瓦片） | `cargo test --workspace --locked`、`tools/contract/run.py check`、`gates/cli.py check`、独立 verifier 复核 pass |

## 6. S1 实施与验收

### 6.1 S1 改动面

- 新 crate：`crates/game-engine`（`viewport`/`camera`/`map`/`mode` 四模块 + 测试）。
- 重命名：`crates/game-sim`→`crates/game-rules-nes`（包名/库名 `game_rules_nes`；2026-12-29 再改名 `crates/game-core` / `game-core` / `game_core`）；`crates/game-present`→`crates/game-render`（`game_render`）；`crates/game-present-nes`→`crates/game-render-nes`（`game_render_nes`）。
- 依赖调整：`game-app` 加 `game-engine`；`game-render` 加 `game-engine`、重导出视口几何与 `crop_visible_rgb` 保留在 render；`game-app` 重导出 camera/map/Activity 以保持外部 API；`game-pc`/`game-contract`/`game-audio-apu` 依赖改名。
- 门禁：`gates/cli.py`（CORE_SRC_REL、DEP_KNOWN_PACKAGES、DEP_BACKEND_PACKAGES、DEP_FORBIDDEN、selftest fixture）、`gates/architecture_boundary.py`（STRICT_DIRS、豁免目录、注释）、`gates/miri.sh`、`gates/README.md`、`tools/tests/test_architecture_boundary.py`。
- 文档：全仓 docs 中的旧 crate 名更新；宪章腐蚀点加更正注记；本 spec 新增。

### 6.2 验收命令

- `cargo test --workspace --locked`（先 `cargo test --workspace` 更新 Cargo.lock 后带 `--locked` 复跑；测试数不减少）。
- `python3 tools/contract/run.py check`。
- `python3 gates/cli.py check`（全 PASS，SKIP/TOLERATED 显式列出）。
- `python3 gates/cli.py status`（基线不降）。
- 可选：`python3 gates/cli.py l4`（慢层，视觉 smoke 不回退）。
- 独立子 agent verifier 对抗复核（证伪立场重导证据：crate 落位、依赖方向、行为零变化、门禁未弱化、文档一致），verdict=pass。

### 6.3 证据级别

S1 为结构重构：A 级证据=构建/测试/门禁读数与 `git diff`（imports/依赖/路径），行为由全部既有测试与契约检查证明未变；MZM 概念引用见 §2.4 的 `refs/mzm` 行号。

## 7. 遗留假设与开放问题

- A1（C→待证）：NES WorldMap 每格=1 屏实例、多格共享房号模板。依据仅世界图计数与 `GetRoomNum` 索引；房间是否可跨屏、是否需按「同房号连续格」分组，S3 前不下结论。
- A2：现代 ruleset 的 scroll 区域是 NES 数据推导还是现代内容包显式声明；NES 原始数据无 scroll 区域表（MZM 的 scroll 表是 GBA 内容），S4 决定。
- A3（2026-12-29 已定）：按用户 m40788 裁定采用每区 32×32 `Minimap` 位图 + `SaveSnapshotV3`；`Progress.explored` 已删除；v1/v2 旧档 `explored` 列表迁移为各自区域位图（v2 有 cells 时当前区以 cells 为准），`legacy_explored` 仅作读入迁移用。
- A4：`game-core` 何时开始依赖 `game-engine`（S2 或 S4）；S1 只允许方向、不新增依赖。
- A5：宽屏内容填充策略（相邻屏幕拼接 vs 连续世界取景 vs 拉伸）；拉伸会破坏像素语义，倾向连续世界取景，但需 S2 结合 NES 数据验证。
- A6：`Activity` 与目标 `GameMode` 的关系：S1 先迁 `Activity` 到 engine，S5 演进为完整模式状态机；旧名是否保留兼容。

## 8. 证据指针

| 主题 | MZM（refs/mzm） | 本仓 |
|---|---|---|
| 房间定义/加载 | `include/structs/room.h:62-89`、`src/room.c:79-201` | `crates/game-core/src/content.rs`、`crates/game-core/src/room.rs`（2026-12-29：原 `room_graph.rs` 已按 m40788 裁定删除） |
| 房间几何/多屏 | `src/room.c:381-382`、`src/data/rooms/norfair/norfair_0.c:4-14` | `crates/game-core/src/content.rs:14-16` |
| 滚动/相机/锚点/锁屏 | `include/structs/scroll.h:8-33,69-70,104`、`src/scroll.c:240-413,446-577,723-862` | `crates/game-core/src/scroll.rs`、`crates/game-engine/src/camera.rs` |
| 连接/门 | `include/structs/connection.h:14-24`、`src/connection.c:271-371,499-527` | `crates/game-core/src/door.rs`、`crates/game-core/src/room.rs` |
| 地图/探索/小地图 | `include/structs/minimap.h:10,28-35`、`src/minimap.c:84-123,231-285,291-335,384-465`、`include/structs/save_file.h:62-67` | `crates/game-engine/src/map.rs`、`crates/game-domain/src/progress.rs`、`crates/game-app/src/ui.rs`、`crates/game-pc/src/main.rs:565-586` |
| 模式/暂停/地图 | `include/constants/game_state.h:7-24,72-79`、`src/in_game.c:49-183`、`src/agbmain.c:18-386` | `crates/game-domain/src/mode.rs`、`crates/game-app/src/ui.rs` |
| 图层/渲染 | `src/room.c:342-420`、`src/scroll.c:1004,1097,1196` | `crates/game-render/src/lib.rs`、`crates/game-render-nes/src/present.rs` |
| 存档 | `include/structs/save_file.h:62-67`、`src/save_file.c:1136,1183` | `crates/game-domain/src/save.rs` |

