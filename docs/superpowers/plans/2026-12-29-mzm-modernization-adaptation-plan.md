# 2026-12-29 MZM 参考与现代化改造适配计划（第一批：不引入新能力、不改地形）

> 状态：**提案（C 级，待用户确认）**。本文件不改规则/保真轨；所有实现项须各自带 A/B 级证据与可复算判据。
> 依据：用户 m34027（2026-12-29）夜间指令 + `docs/design/modern-architecture-foundation.md` §9/§11 + `docs/findings/mzm-resource-room-rendering-analysis.md` + `docs/spec/acceptance-paradigm.md`（D8）。
> 参考轨：`refs/mzm` @ `900e72e5`（只读；不复制其关卡数据/剧情/美术/音乐/代码，D5 + §9）。

## 0. 用户目标（m34027，历史记录）

1. 旧模块退役（Task 8）已完成并 push 后，把 `/home/peng/workspace/mzm` 作为子模块加入，ROM 放入项目（已做，见 `docs/findings/mzm-reference-integration.md`）。
2. 分析 MZM 资源格式/房间布局/渲染形式，规划 metroid-decomp 的改造适配（本文）。
3. 后续规划：**存档点**（先做按键保存/读档，存档室/房间布局改变放后面）、**宽屏与滚屏**、**现代相机与活动支持**、**地图**（实时小地图 + 暂停界面大地图，参考 MZM 显示形式，后续加地图室/地形揭示/探索变色）、**新动作**（下蹲攻击、斜向攻击、跳跃向下攻击；参考 MZM 状态机；动作帧优先查社区已有实现，不行再自制素材）。
4. **本批约束**：先不引入新能力、不改地形；这批做完看游戏体验再决定是否引入 MZM 的部分能力和地图设计。

## 1. 改造原则

- **保真默认路径不动**：NES 1986 默认内容/规则继续可复算（`run.py check` 84 场景 + `gates check` + `gates l4`）。**尺寸口径**：逻辑帧缓冲 256×240（`crates/game-present-nes/src/present.rs:12,14` `WIDTH=256`/`HEIGHT=240`）；NES 可见窗口/对拍区域 256×224（`y_first=8` 裁切，见 `crates/game-pc/src/main.rs:312` 与 `docs/design/stage-b-roadmap.md:41`）。现代能力以 **启动参数/独立规则集/内容包**显式开启，不在逻辑层散落 `if modern`；禁止环境变量开关（AGENTS §3.8）。
- **领域模型与 ROM 解耦**：ROM 表只是默认 content pack（`modern-architecture-foundation.md` §11 决策 2）；新房间/地图/存档数据进入领域类型与内容包。
- **只借鉴不复制**：MZM 的 **结构/状态机/信息架构** 可参考；**关卡数据、剧情、美术、音乐、代码**不复制（§9）。动画帧优先找社区 NES 风格素材并核许可，否则自制。
- **先缝后功能**：每批先补扩展缝（内容/房间图/视口/存档/地图投影），再由功能消费；每步可独立验收。
- **小步提交 + 独立对抗复核**（AGENTS §5）：每切片：实现 → 测试/门禁 → 独立 verifier（证伪立场）pass → 提交 → push。
- 与既有 Stage B 路线的关系：`docs/design/stage-b-roadmap.md` B1（存档）、B2（地图）、B3（新动作）、B4（宽屏 + 视口参数化）给出同向目标与「默认关、现代路径显式开关」的判据；但该文写于旧 `game-core` 时代（已退役），缝的落点改为 `game-domain`/`game-sim`/`game-present`/`game-app`/`game-pc`。本计划的 Phase 0 = B4 前置（视口/相机）+ B1 的领域快照 + B2 的房间图/小地图，且按用户 m34027 本批**不做** B6 地形/能力锁与 B3 新动作。

## 2. 当前架构缺口（事实见 findings，A 级）

| 缺口 | 现状证据 | 影响的后续需求 |
|---|---|---|
| 内容/房间图 | `crates/game-domain/src/room.rs:19`（`RoomLayout{columns,rows,cells,palette}`）；**P0-1 已补** `crates/game-domain/src/room_graph.rs`（`RoomGraph`/`RoomMetadata`/`RoomType`/`RoomBackground`/`RoomLayer`/`LayerScroll`）与 `crates/game-sim/src/content.rs::default_room_graph`（NES 默认仅节点、无边/地图格，连接边与地图格由现代内容包声明） | 宽屏、地图、存档室、新房间 |
| 固定 32×30 房 | `crates/game-sim/src/content.rs:13,15`（NES 默认尺寸常量）；**P0-2 已把 `overlay_structure`/`empty_cells`/`apply_objects` 改为按传入 columns/rows 派生**，NES 默认仍 32×30；`crates/game-sim/src/world.rs:12`（`WORLD_MAP_COLUMNS=32` 是世界图格数，非房间尺寸）；`game-app/src/view.rs::page_grid` 与 present 渲染均按 `RoomLayout.columns/rows` 绘制 | 大房间、滚屏、MZM 式房间尺寸 |
| 粗进度 | `crates/game-domain/src/progress.rs:134`（`explored: Vec<RoomKey>`） | 地形揭示/探索变色、道具/hatch/事件持久化 |
| 输入 | `crates/game-domain/src/input.rs:5-14,34,46`（`Buttons`/`InputFrame`/`InputIntent`，NES 8 键） | 蹲/斜向/下刺 |
| 视口/相机 | `crates/game-domain/src/scroll.rs:54`（`Viewport{scroll_x:u8,scroll_y:u8,map_x:u8,map_y:u8,direction}`）；`crates/game-sim/src/scroll.rs:28-45,71-76`（`ScrollRuntime`/`ScrollState`）；`crates/game-present/src/lib.rs:212`（`SceneView.scroll_x/y: u8`、`display_page`）；`crates/game-app/src/view.rs:91`；`crates/game-present-nes/src/present.rs:12,14`（`WIDTH=256`/`HEIGHT=240`）；`crates/game-pc/src/main.rs:45-55,339-381`（选 `NesRenderer` 并 `render_with`） | 宽屏、现代相机、小地图/地图 UI |
| 存档设施 | grep 无 `SaveStorage`/序列化 | 存读档、存档点 |
| 动作状态机 | `crates/game-sim/src/player.rs`（NES 姿态/动作）与 MZM 68 个 pose（`refs/mzm/include/constants/samus.h:52-120`，`SPOSE_COUNT` :120）差距大 | 新动作（下一批） |

## 3. 分阶段工作包

### Phase 0：扩展缝（本批，先做）

**P0-1 内容包与房间图（domain/sim/data）**
- 在 `crates/game-domain` 增加：`RoomGraph`（房间连接/门边）、`RoomMetadata`（`map: Option<MapCell>`、名称/类型、可选 tileset/背景层描述）、`RoomType`/`RoomBackground`/`RoomLayer`/`LayerScroll`；`RoomLayout` 保持通用尺寸、**不**改结构体字段（可选背景/图层放在 `RoomMetadata.background`：避免为 64 处测试字面量加字段，网格类型保持纯网格语义）。
- `game-data`/`game-sim` 的 ROM 表加载作为 `nes1986` 默认内容包的实现；默认内容包产出的 `RoomKey`/`RoomLayout`/图行为与现在逐项一致（回归：84 场景 `run.py check` + `cargo test --workspace --locked`）。**默认房间图只声明节点**（与区域房间表一一对应、`RoomType::Normal`、`map=None`、无边）：NES 原版没有「房间→相邻房」静态表，滚屏目标房号由 `WorldMap` 按当前地图格 + 区域上下文查回（`GetRoomNum 07:E720`，`refs/m1disasm/SRC/prg7_engine.asm:8046-8088`），故连接边/地图格由现代内容包显式声明（`RoomGraph::connect`）。
- 验收：默认 84 场景不变；单元测试覆盖新结构 + 默认映射（节点数/键序对 5 区房间表，默认无边/无地图格）；门禁 `check` 过。已实现：`crates/game-domain/src/room_graph.rs`、`crates/game-sim/src/content.rs::default_room_graph`、单测 4 个（domain 3 + sim 1）。

**P0-2 解除固定 32×30 房**
- 把模拟里对 `TILE_COLUMNS/TILE_ROWS` 的常量使用改为 `layout.columns/rows` 派生；默认内容仍为 32×30。
- 场景 `crates/game-app/src/view.rs` 的页网格按视图窗口取，不再假定固定页数。
- 验收：默认输出不变；用一个 >256 像素宽的 **测试 fixture 房间**（仅单元测试构造，不进入游戏内容包、不改变游戏内房间布局/地形）验证可加载/碰撞/穿越；测试覆盖边界与溢出。
- 已实现（2026-12-29）：`content.rs` 的 `overlay_structure`/`empty_cells`/`apply_objects` 参数化 columns/rows（行满判断由 `column & 31 == 0` 改为 `column >= columns`，NES 32 列等价），`load_room_layout` 传 NES 默认常量；`view.rs::page_grid` 原本已按 `layout.columns/rows` 派生、present 渲染按 grid 尺寸绘制裁剪，补测试；新增 `wide_fixture_layout_supports_bounds_collision_and_traversal`（48×30=384px fixture，边界/碰撞/通行/第二结构行）、`page_grid_keeps_layout_dimensions_for_wide_rooms`、`render_wide_room_scrolls_beyond_nes_256_page_width`。

**P0-3 视口参数化 + 现代相机（宽屏基础）**
- `game-domain` 已有 `Viewport{scroll_x,scroll_y,map_x,map_y,direction}`（u8，`crates/game-domain/src/scroll.rs:54`）；**定案：扩展 `game-domain::Viewport` 的 `scroll_x/scroll_y` 为 `u16` 世界像素滚动（世界像素滚动仍属领域状态；领域层不认识屏幕坐标/缩放/视口几何）**。注意 `crates/game-domain/src/world.rs:3-4` 现注释写「领域层只认识世界格，不认识像素、屏幕、视口、缩放」，实现 P0-3 时须同步修订该注释为「不认识屏幕坐标/视口几何/缩放，但持有世界像素滚动偏移」并写明理由（世界像素滚动是相机/滚屏逻辑输入，不是屏幕映射）。视口几何为独立类型 `ViewportGeometry{width:u16,height:u16}`，放 `game-present`（与 `Viewport` 不同名，不冲突）；`game-sim` 侧真正扩 u16 的是 `Viewport.scroll_x/scroll_y` 与 `ScrollState.viewport`（`crates/game-sim/src/scroll.rs:71-76`），`ScrollRuntime` 的页号/门挡/计数/房号字段（`display_page:u8`、`columns_streamed/rows_streamed:u32`、`pending_room:Option<u8>`、`scroll_blocks:[u8;2]`）保持 `u8`/`u32`，并保留 NES 适配映射；`game-present` 的 `SceneView` 保留旧字段直到 NES 后端完成适配，再迁移为相机/视口（NES 后端通过适配器重算 `scroll_x/scroll_y/display_page`，保真仍逐像素等价）。
- `game-pc`：显式参数 `--viewport 256x224|384x224`（或 `--widescreen 384x224`）与 `--scale` 组合；**`--viewport` 指可见窗口尺寸**，默认 256×224；逻辑帧缓冲高度恒为 240（可见窗口默认裁上下共 16 行中 y_first=8 起的 224 行，宽屏 384×224 对应逻辑帧缓冲 384×240、可见窗口 384×224）。
- 相机规则先在房间内跟随（边界夹取、平滑/死区可配），逻辑在 sim/app 明确层，不进 NES 像素坐标。
- 验收：默认可见窗口 256×224 / 帧缓冲 256×240 渲染与 `gates l4` 不回归；384×224 可见窗口（帧缓冲 384×240）渲染可复算（宽度/裁剪测试）；相机越界/平滑单测；`--index-face` 兼容说明。

**P0-4 存档/读档 v1（按键保存，暂不改房间布局）**
- `game-domain`：版本化快照 `SaveSnapshotV1`（schema 版本、area/room、玩家位置/状态/能力、`Progress` 含 explored、世界可持久化项、相机状态；不把 NES RAM 字节当真相）；`SaveStorage` trait（load/save/list/delete），CRC/校验与错误类型。
- 平台实现放在壳 crate（`game-pc`/shell 或新 `game-platform` 实现），路径默认用户数据目录、可 `--save-dir` 指定；热键（如 F5 保存 / F9 读取）与 CLI 测试入口；显示保存/读取反馈。
- 验收：往返一致（保存→重置→读取，状态字段逐个相等）；损坏/未知版本文件拒绝且不崩溃；不影响 84 场景与默认输出；独立 verifier。注意：**不做存档室、不改房间布局**（用户约束）。

**P0-5 地图（实时小地图 + 暂停大地图）**
- `game-domain`：地图投影（由内容包 `RoomMetadata.map: Option<MapCell>` + 已探索集合生成每区地图格）；探索标记在房间进入时更新 `Progress.explored`（保持既有语义）。**本批不做逐格地形揭示、不做地形/房间布局修改**；地形揭示若后续要做，须先区分「只读显示位图（不改地形）」与「真正地形改写」，属 Phase 2。
- 呈现/UI：`game-present`/`game-app` 增加 HUD 小地图（角落方块，当前房间高亮）与暂停界面大地图（Start/Pause 切换，区域地图整屏，仅**已探索/未探索二态**（灰/黑）+ 当前房间高亮；不做 MZM 式区域着色/道具色/逐格揭示/探索变色；参考 MZM 的 32×32 位图布局但不复制其数据）；有 UI 状态机（Explore/Pause/Map）与输入路由；不干扰模拟时序。
- 验收：默认模式可关闭/不改变现有像素；现代模式可显示小地图/暂停地图；地图投影单测（探索位翻转/当前房间高亮）；手动录屏与脚本测试；独立 verifier。地图室/地形揭示/探索变色留在下一批（用户约束：本批不改地形）。

**P0-6 现代相机与活动支持**
- 在 app/present 增加活动/会话状态（Explore/Pause/Map/DoorTransition/SaveFeedback 等）与输入路由；相机跟随/暂停冻结/转场平滑；禁止把 UI 状态混进 sim tick。
- 验收：状态机单测、暂停时模拟推进策略明确（与现有 pause 语义一致）、默认路径不回归。

**Phase 0 出口判据**：`cargo test --workspace --locked` 绿；`python3 tools/contract/run.py check` 43 字段/15 事件/84 场景/0 容差；`python3 gates/cli.py check` FAIL=0（SKIP/TOLERATED 显式）；`gates l4` 不回归（172 格）；新功能各有可复算测试/录屏；独立 verifier pass；push。

### Phase 1（下一批，用户评估后启动）：新动作

- 下蹲攻击、斜向攻击、跳跃向下攻击：优先取证 MZM 姿态/输入状态机（`refs/mzm/src/samus.c` 等只作结构参考）；动作帧先查社区 NES 风格 Samus 素材（记录来源/许可），无则自制并登记资产来源；新动作走独立规则/能力位，不修改 NES 默认保真路径；需要时扩展 `AbilitySet` 与输入语义。
- 验收：动作状态机单测 + 可复算输入脚本/录屏；现有 84 场景不回归。

### Phase 2（更后）：存档室、地图室、地形揭示与探索变色

- 新增房间类型（存档室/地图室）与内容包房间布局改造（用户约束：Phase 0 不做）；`SaveWorldData` 式逐格探索位图（需要地形格/地图格细分）+ `Progress` 扩展；探索着色/揭示绘制；存档点与地图室交互。
- 验收：内容包测试房间 + 存读档 + 地图揭示像素可复算；默认 84 场景仍不回归；独立 verifier。

## 4. 顺序与依赖

1. P0-1 → P0-2 → P0-3 → P0-5（地图需要房间图/视口）→ P0-4（存档可并行但建议在内容/图稳定后定 schema）→ P0-6（相机/活动依赖视口与地图 UI）。
2. 每项独立 commit（`docs/superpowers/plans/...` 变更 + 实现 + 测试），门禁改动（如有）单独 commit（AGENTS §9）。
3. 第一批完成后：按用户裁定评估游戏体验，再决定 Phase 1/2 引入范围（MZM 能力/地图设计）。

## 5. 风险与待确认

- 宽屏内部渲染分辨率与缩放策略（256×224 整数倍 vs 384×224 原生）需用户确认偏好；本文默认先做 384×224 可见窗口（帧缓冲 384×240）+ 默认 256×224 可见窗口（帧缓冲 256×240）不动。
- 存档范围（是否保存 RNG 状态/敌人刷新状态/门状态）与存档槽位数量（先单槽按键存读档）。
- 按键映射（F5/F9 或菜单项）与暂停键位；暂停时是否停止模拟 tick。
- 「现代相机和活动支持」中「活动」的语义若指别的（如动画活动/演出脚本），需用户澄清后再细化 P0-6。
- 地图显示在 HUD 的占位与遮挡（与 NES HUD 层级）；宽屏下 HUD 重排。
