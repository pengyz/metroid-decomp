# 仓库结构地图：crate 分层与同名模块对照

> 面向读代码的人：先看这张地图，再决定去哪个 crate。依赖方向由 `gates/cli.py` 的 `dependency-direction` 与 `gates/architecture_boundary.py` 机械检查，不以本文为准但本文与门禁一致。
> 相关：[modern-architecture-foundation.md](modern-architecture-foundation.md)、[modern-rewrite-charter.md](modern-rewrite-charter.md)、[legacy-retirement-ledger.md](legacy-retirement-ledger.md)。

## 摘要

本仓按**层**拆 crate，不按功能拆。同名文件出现在不同 crate，是同一概念在不同层的投影，不是重复实现。规则内核是 `game-core`（具体玩法与确定性模拟），规则无关的引擎语义是 `game-engine`，领域值对象与纯编解码在 `game-domain`。产品入口 `game-pc` 与契约测试台 `game-contract` 是组合根。

## 分层总览

```
┌──────────────────────────────────────────────────────────────┐
│ 组合根 / 入口                                                 │
│ game-pc（窗口/headless）      game-contract（契约测试台）        │
└───────────────────────────┬──────────────────────────────────┘
                            │
┌───────────────────────────▼──────────────────────────────────┐
│ 装配层 game-app（SimSession / 驱动 / 脚本 / UI / 场景投影）      │
└───────┬──────────────┬──────────────┬──────────────┬─────────┘
        │              │              │              │
┌───────▼───────┐ ┌────▼──────────┐ ┌─▼────────────┐ ┌▼──────────┐
│规则内核        │ │引擎语义        │ │呈现契约       │ │平台 trait │
│game-core      │ │game-engine     │ │game-render    │ │game-platform│
│(domain+data)  │ │(仅 domain)     │ │(domain+engine)│ │           │
└───────┬───────┘ └────┬──────────┘ └─┬────────────┘ └┬──────────┘
        │              │              │               │
┌───────▼───────┐ ┌────▼──────────┐ ┌─▼────────────┐ ┌▼──────────┐
│数据解析        │ │领域模型        │ │保真后端       │ │平台壳      │
│game-data      │ │game-domain     │ │game-render-nes│ │game-shell-│
│(无内部依赖)    │ │(零依赖)        │ │game-audio-apu │ │pc         │
└───────────────┘ └───────────────┘ └──────────────┘ └───────────┘
```

工具 crate（不在运行时链路）：`pack-tool`（ROM → 资产包）、`game-tools`（观察面 dump/state 读取）。

## crate 职责

| crate | 职责 | 依赖 |
|---|---|---|
| `game-domain` | 领域模型：语义值对象、枚举、进度、存档/密码的纯编解码 | 零依赖 |
| `game-engine` | 规则无关的引擎语义：视口几何、相机机制、小地图投影、活动状态镜像 | 仅 domain |
| `game-core` | 具体游戏规则与确定性模拟：玩家、敌人、门/电梯/滚屏、密码、流程、结局 | domain + data |
| `game-data` | ROM 原始数据解析（房间/结构/metatile/CHR、敌人表、世界图、声音表） | 无内部依赖 |
| `game-render` | 中立呈现契约：场景/视图数据与 `Renderer`/`AudioRenderer` trait | domain + engine |
| `game-render-nes` | NES 保真呈现后端（PPU/OAM/VRAM/GFX/场景投影） | data + render |
| `game-audio-apu` | 保真音频后端：2A03 APU 状态机与混音 | domain + render |
| `game-app` | 应用装配：会话、驱动、脚本、UI、core 状态到 `SceneView` 的投影 | platform + engine + core + domain + data + render |
| `game-platform` | 平台壳 trait（video/audio/input/clock）与泛型运行环 | 零内部依赖 |
| `game-shell/game-shell-pc` | PC 平台壳实现（minifb 窗口/键盘/时钟） | platform |
| `game-contract` | 表现层契约测试台：manifest/观测器/headless 采集 | 组合根 |
| `game-pc` | 产品入口（窗口/headless） | app + audio-apu + platform + render-nes + shell-pc |
| `game-tools` | 观察面工具 Rust 基座（dump/state/事件读取） | 工具，独立 |
| `pack-tool` | ROM 资产提取（ROM → 资产包） | data（extract feature） |

依赖方向硬规则（`gates/cli.py` 的 `DEP_FORBIDDEN` 与 `gates/architecture_boundary.py` 的 `STRICT_DIRS`）：

- `game-domain` 零依赖；`game-engine` 只依赖 domain。
- `game-core` 只依赖 domain + data，不依赖 engine/render/app/platform。
- `game-render` 只依赖 domain + engine；`game-render-nes` 不依赖规则内核。
- `game-app` 不依赖具体呈现/音频/平台后端（后端经 trait 注入）。
- `game-pc`、`game-contract` 是组合根；`game-pc` 不直接依赖 engine/core/domain。
- 生产逻辑（`crates/*/src/`）禁止 `std::env::var*` 诊断钩子；strict 目录禁 NES 机器标识符与地址字面量。

## domain 是什么意思

`domain` 指 DDD 的领域模型（domain model），即**这款游戏自己的名词与状态**。例如 [`game-domain/src/world.rs`](../../crates/game-domain/src/world.rs) 的 `MapCell`、`Minimap`、`WorldExtent`，[`progress.rs`](../../crates/game-domain/src/progress.rs) 的 `Progress`，[`save.rs`](../../crates/game-domain/src/save.rs) 的 `SaveSnapshotV3`、`RunState`，[`mode.rs`](../../crates/game-domain/src/mode.rs) 的 `Mode`。它不含机器概念（地址/寄存器/bank/PPU/OAM/扫描线/帧计数）与屏幕坐标（视口/缩放/裁剪属呈现层）。

现状说明：`save.rs`（二进制快照编码/解码/校验）与 `password.rs`（密码编解码）也在 domain。它们是纯函数、零依赖，符合 domain 的纯度要求，但属于格式/协议职责而非领域值对象；是否拆出 `game-format` 留待评估（见计划切片 R Task 19），当前不新增 crate。

## engine 与 core 怎么分

判断标准：**这条逻辑是否与具体玩法规则相关**。

- `game-engine`：规则无关的机制——视口几何（[`viewport.rs`](../../crates/game-engine/src/viewport.rs)）、相机状态与规则引擎（[`camera.rs`](../../crates/game-engine/src/camera.rs)）、小地图投影（[`map.rs`](../../crates/game-engine/src/map.rs)）、活动状态镜像（[`mode.rs`](../../crates/game-engine/src/mode.rs)，只做只读状态到显示状态的映射，不推进 tick）。它不读 ROM 数据，不持有游戏专属规则；游戏专属输入由调用方传入（例如 `CameraTarget.room_has_scrolls` 由 app 从核心状态传入，对应 MZM 房间级 `scrollsFlag`）。
- `game-core`：本作的具体玩法与确定性模拟——[`sim/`](../../crates/game-core/src/sim/mod.rs)、[`player/`](../../crates/game-core/src/player/mod.rs)、[`enemies/`](../../crates/game-core/src/enemies/mod.rs)、[`room.rs`](../../crates/game-core/src/room.rs)、[`scroll.rs`](../../crates/game-core/src/scroll.rs)、[`flow.rs`](../../crates/game-core/src/flow.rs)、[`password.rs`](../../crates/game-core/src/password.rs) 等；无 I/O，由 `Sim` 按 tick 推进。当前 core 不依赖 engine。

名字历史：core 曾名 `game-sim`，后改 `game-rules-nes`，2026-12-29 按用户裁定改 `game-core`；旧核心统一记作 `legacy-core`（见 [legacy-retirement-ledger.md](legacy-retirement-ledger.md)）。

## 同名模块对照

| 文件名 | 各层职责 |
|---|---|
| `room.rs` | domain：`TileRef/RoomCell/RoomLayout` 数据结构；core：房间流/对象段/特殊物品转模拟语义对象与房间连接记录；data/room_data：ROM 房间原始解析 |
| `world.rs` | domain：`MapCell/Minimap/WorldExtent`；core：`WorldState`、世界图查询、邻房、起始视口；data/world：WorldMap 表解析 |
| `mode.rs` | domain：`Mode` 枚举；engine：`Activity/GameMode/InGamePhase` 推导；core/flow：标题与开始菜单状态机 |
| `enemy` | domain/enemy.rs：敌人值类型/枚举；core/enemies/：AI、移动、动画、命中盒、生成；data/enemy/：ROM 敌人表与路由表 |
| `save.rs` | domain：快照格式与存储抽象（唯一实现层）；app/session：会话级读写与旧档迁移 |
| `sound` | domain/sound.rs：`ToneWrite` 等类型；core/sound.rs：声音逻辑；game-audio-apu：APU 后端；data/sound/：ROM 声音表 |
| `input.rs` | domain：输入意图/按键值；core：输入到模拟动作；app：脚本/手柄输入路由 |
| `scroll.rs` | domain：滚动方向等值对象；core：滚动状态机；engine/camera：相机滚动区域 |
| `player.rs` | domain：玩家快照/动作值；core：玩家物理与状态机；app/view：玩家视图投影 |
| `door.rs` / `elevator.rs` | domain：门/电梯状态值；core：状态机与交互；data：ROM 门/电梯记录 |
| `hud.rs` | domain：HUD 值对象；core：HUD 逻辑；render-nes：绘制 |

## 想改什么去哪找

- 玩法规则、敌人行为、关卡流程、密码校验 → `game-core`。
- 类型、枚举、存档格式、密码格式、进度结构 → `game-domain`。
- 视口几何、相机机制、小地图投影、模式镜像 → `game-engine`。
- 场景/视图数据结构、Renderer 接口 → `game-render`；NES 像素呈现 → `game-render-nes`；APU → `game-audio-apu`。
- 会话驱动、输入路由、存档读写、UI 叠加层、core→SceneView 投影 → `game-app`。
- 窗口、平台壳、运行环 → `game-shell/game-shell-pc`、`game-platform`、`game-pc`。
- 契约测试台、manifest、headless 观测 → `game-contract`。
- ROM 表解析 → `game-data`；资产提取 → `pack-tool`。

## 编解码与命名边界（切片 R Task 19 评估，2026-12-30）

- **`game-domain/src/save.rs` 与 `password.rs` 暂留 domain**：两者是纯函数编解码/校验，无 I/O、无平台依赖，且其类型（`SaveSnapshotV3`/`RunState`/`Minimap` 等）就在 domain 中被模拟与 UI 使用。当前没有第二个消费者（外部存档编辑器、独立工具等），拆出 `game-format` 只会增加依赖边与再导出层。触发拆分条件：出现独立格式消费者，或需要同时维护多份版本化二进制格式；届时把 `save.rs`/`password.rs` 迁入 `game-format` 并在 `game-domain` 保留再导出以兼容调用点。当前结论：**不拆**。
- **`game-contract` 暂不重命名**：它是表现层契约测试台（manifest/观测器/runner/headless 采集），不是产品 crate；`contract` 一词与门禁/契约清单一致，文档已统一称“契约测试台”。若未来同时出现运行时契约模块再评估改为 `game-conformance`/`game-contract-tests`；当前结论：**不重命名**，避免无收益的大改名。

## 维护约定

- 默认不新增、不重命名 crate；确需变更时单独评估并在计划中记录理由与迁移成本。
- 新增抽象必须立刻有生产消费者与测试；没有消费者的“现代化模型类型”不落地（`AreaMapGrid/WorldData/RoomGraph` 已删的教训）。
- 改动后跑：`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；每轮提交后独立 verifier 对抗复核 pass 才算完成。
