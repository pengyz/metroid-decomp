# 存档快照格式（v4，现代语义）

> 2026-12-31（Task 5D）：替换 NES viewport 页/scroll 语义快照；旧档 v1–v3 只读迁移。

## 1. 文件布局

`magic("MDSV",4B) + version(u16 LE) + payload_len(u32 LE) + payload + crc32(u32 LE)`。

- `version = 4`：当前写出版本。
- 读取兼容 `1..=4`；未知版本返回 `SaveError::UnsupportedVersion`。
- `payload_len` 必须与载荷长度精确一致；CRC32 不符返回 `SaveError::ChecksumMismatch`。

## 2. v4 载荷

`content_schema_version(u32) + area(u8) + room_index(u8) + map_x(u8) + map_y(u8) +`
`paused(u8) + player(encode_player 全字段) + kraid_status(u8) + ridley_status(u8) +`
`bridge_spawned(u8) + item_len(u32) + items[item_kind,map_x,map_y] + missile_tanks(u8) +`
`camera_x(u16) + camera_y(u16) + minimap(8×32×u32)`。

语义字段：

- 玩家：位置/动作/朝向/能量/能量罐/能力/导弹/无敌/击退/门约定/半径/物理/动画等（`PlayerSnapshot` 全字段）。
- 进度：Kraid/Ridley 状态、桥、已拾取道具历史（含能量罐与导弹罐位次）、导弹罐计数。
- 地图：8 区 × 32×32 visited 小地图位图（`MINIMAP_AREAS = 8`；5 个区为 NES 实际区，其余保留）。
- 当前上下文：`AreaId`、`RoomKey`、当前地图格 `(map_x,map_y)`、现代暂停/相机偏移。
- **不单独保存出生点**：`player.position` 即存档时的玩家位置；区域起始/出生点由当前内容包的 `AreaDefinition.start_cell/start_room` 决定。
- **不保存** NES `scroll_x/scroll_y/display_page/direction/scroll_blocks`（也不写回 v1/v2 的 `legacy_explored` 列表）。

## 3. 旧版读取与迁移

- v3：读 minimap 8×32×u32；丢弃旧 viewport 字段（仍校验原字段合法性），其余语义字段原样。
- v2：读 `explored` 房间列表 + `cells` 屏幕格；`cells` 按 `run.area` 标入 minimap，其他区房间进入 `legacy_explored`（由会话按当前内容包世界图展开）；丢弃 viewport 字段。
- v1：读 `explored` 房间列表进入 `legacy_explored`；丢弃 viewport 字段。
- 迁移后统一为 `SaveSnapshotV4`：`content_schema_version` 写当前 `CONTENT_SCHEMA_VERSION`；房间/格语义保留供加载时按当前内容包校验。

## 4. 加载校验（`SaveSnapshotV4::validate_against(&ContentPack)`）

- `content_schema_version` 必须等于该内容包的 `schema_version` 且等于当前 `CONTENT_SCHEMA_VERSION`，否则 `UnsupportedContentSchema`。
- 当前 `RoomKey` 必须存在于内容包，否则 `UnknownRoom { area, room }`。
- 该区必须存在地图网格，且 `(map_x,map_y)` 对应的实例房间必须等于当前 `RoomKey`，否则 `RoomCellMismatch`。
- v1/v2 迁移保留的 `world.legacy_explored` 中每个旧 `RoomKey` 必须仍存在于内容包并在该区地图网格中至少有一个实例，否则 `UnknownRoom { area, room }`（不静默丢弃探索）。

## 5. 恢复语义

- `Sim::restore_snapshot(&SaveSnapshotV4)` 从已安装内容包读取 `RoomState`（旧 NES 资产 fallback 已于 2026-12-31 Task 6 删除；未安装内容包时无可用房间）；从快照恢复玩家/进度/事件/道具历史，并按当前房间重建敌人、门、电梯等瞬态系统（瞬态不持久化）。
- `game-app::SimSession::restore_snapshot` 在 Sim 恢复成功后同步应用层字段：`progress.minimap`、能力/能量罐/导弹罐、`camera` 与 `map_open`（Sim 不拥有小地图/相机）。
- 视口规范化：`scroll_x=0`、`scroll_y=0`、`display_page=0`、`direction=ScrollDirection::Left`、`scroll_blocks=[0;2]`（随后由门与滚屏逻辑重建）。
- `game-app::SimSession::load_from` 在已安装内容包时先做 `validate_against` 校验，不可映射返回存储错误。

## 6. 迁移用例基线

`data/status/baselines/save_migration_cases.json` 登记迁移回归用例：5 区起始/存档点、电梯房（含 `player.on_elevator`）；覆盖 v1/v2/v3 读取为 v4。
