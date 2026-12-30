# 概念所有权表（2026-12-30，D0.2）

> 本表是 `game-core` 概念边界的权威登记。规则：一个概念只有一位所有者，状态、不变量、行为、
> 测试与对外类型都归同一模块；禁止为「分层」再复制一套同名状态或类型。依赖方向仍以
> `gates/cli.py` 的 `dependency-direction` 与 `gates/architecture_boundary.py` 为准。

## 合法边界（允许拆分的理由）

| 边界 | 例子 | 判据 |
|---|---|---|
| 契约 / 后端 | `game-render` 的 `Renderer` trait ↔ `game-render-nes` 实现 | 后端可替换、契约稳定 |
| 定义 / 实例 | 后续 `RoomDefinition`（模板）↔ `RoomInstance`（具体格实例） | 同属 `game-core` 房间概念，定义/实例分离 |
| 格式 / I/O | `game-core::save` 编解码 ↔ `game-app::session::save` 槽位读写 | 纯函数编解码 vs 文件系统适配 |
| 解码 / 转换 / 运行 | `game-data`（ROM 解码）↔ `pack-tool`（转换器，产出内容包）↔ `game-core`（内容模型与运行时） | 数据生产者与消费者单向依赖，不得成环 |

## 概念 → 唯一所有者（`crates/game-core/src/`）

| 概念 | 所有者 | 说明 |
|---|---|---|
| 能力 | `ability.rs` | `AbilitySet` |
| 门 | `door.rs` | `DoorSide/DoorKind/DoorState` + 运行时状态机 |
| 电梯 | `elevator.rs` | `ElevatorPhase/ElevatorDestination/ElevatorState` + 电梯系统 |
| 敌人 | `enemies/` | `enemies/status.rs` 值类型 + AI/移动/生成/动画/命中 |
| 事件 | `event.rs` | `GameEvent` |
| 哈希 | `hash.rs` | SHA-256 纯实现 |
| HUD | `hud.rs` | HUD 值对象与逻辑 |
| 标识 | `ids.rs` | `AreaId/EntityId/RoomKey` |
| 输入 | `input.rs` | `Buttons/InputFrame/InputIntent` + 输入解码 |
| 道具 | `item.rs` | `ItemKind/ItemId/ItemHistory/PowerUpSlot` |
| 模式 | `mode.rs` | `Mode` + `Activity/GameMode/InGamePhase` |
| 现代规则 | `player/modern.rs` | `ModernInput/ModernPose/ModernAim/DiagonalAim/ShotDirection` + 现代瞄准纯函数（`ModernRules` 开关已于 2026-12-31 Task 5B 删除） |
| 密码 | `password.rs` | 密码表、编解码、校验与恢复逻辑 |
| 玩家 | `player/` | `player/types.rs` 值类型 + 物理/状态机/测试 |
| 进度 | `progress.rs` | `StatueKind/Progress/ProgressState` |
| 投射物 | `projectile.rs` | `ProjectileState` + 投射物逻辑 |
| 房间 | `room.rs` | `TileRef/RoomCell/RoomLayout` + 房间流/对象段/连接记录；Task 2 起合并 `RoomDefinition/RoomInstance` |
| 存档 | `save.rs` | 快照 schema 与编解码；I/O 在 `game-app/src/session/save.rs` |
| 滚动 | `scroll.rs` | `ScrollDirection/Viewport` + 滚动状态机 |
| 相机 | `camera.rs` | 相机/滚动区域（D0.1 自 game-engine 并入） |
| 地图投影 | `minimap.rs` | `MapProjection/MAP_GRID/project_minimap`（D0.1 自 game-engine 并入；与 `map.rs` 的 `world_room_number` 分离，打破 map/scroll/world 循环） |
| 视口几何 | `viewport.rs` | `ViewportGeometry/NES_VIEWPORT/WIDESCREEN_VIEWPORT`（D0.1 自 game-engine 并入） |
| 声音 | `sound/` | `sound/types.rs` 值类型（`ToneWrite/SfxId/MusicId/...`）+ 声音逻辑；后端在 `game-audio-apu` |
| 世界/小地图 | `world.rs` | `MapCell/Minimap/WorldExtent` + `WorldState` |

## 历史债务处置记录

- **D0.1（2026-12-30）**：删除 `crates/game-engine`，`camera/map/mode/viewport` 并入 `game-core`。
- **D0.2（2026-12-30）**：解散 `crates/game-domain`；原 `lib.rs` 根重导出与 22 个模块（`player.rs`/`modern.rs`/`save.rs` 等）按上表归位，由 `game-core` 根与概念模块提供；引用替换为 `game_core::`。
- 保留的纯编解码格式 `save.rs`（1133 行）与 `password.rs` 仍归 `game-core` 概念所有者（格式与规则在同一所有权下）；如未来出现第二个格式消费者，再评估独立 `game-format`，避免为了「层」提前拆分。
