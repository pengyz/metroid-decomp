# 去 NES 保真语义：现代化语义迁移、房间格式对齐与等价证明方案

> 状态：草案 2026-12-30，待独立 verifier 对抗复核；分支 `feat/modern-map-16px`，HEAD `b1cccda5`。
> 依据（用户裁定）：m46941「给出完整实现方案，尤其要考虑现有NES房间数据格式如何更新成新格式，如何证明新旧数据格式逻辑等价，给出方案后使用子agent对抗复核」；m46964 答复获用户认可；m46965「我认可方案，我认为应该先把现代化地图记录下来作为待实现项；我们的中心转到去NES保真语义，只保留现代化语义」。
> 关联文档：[现代地图方案（待实现项）](2026-12-30-modern-map-16px.md)、[验收范式](../../spec/acceptance-paradigm.md)、[现代化重写宪章](../../design/modern-rewrite-charter.md)、[现代引擎能力缺口清单](../../design/modern-engine-capability-backlog.md)、[NES 房间数据格式](../../spec/room-data-format.md)、[MZM 概念对齐](../../spec/mzm-concept-alignment.md)、[MZM 小地图考证](../../findings/mzm-minimap-rendering.md)。

## 1. 决策与目标

**用户裁定（m46965）**：正式放弃 NES 保真兼容；中心转向「去 NES 保真语义，只保留现代化语义」；先把现代化地图记录下来作为待实现项（暂缓）。

**完成态目标**：

1. **运行时只有一种语义**：没有 NES 保真/现代双路径。`ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 等开关与补丁删除，现代动作（下蹲、斜向瞄准、空中下斜瞄准、下蹲同帧开火等）成为普通逻辑，无条件生效。
2. **内容格式现代化**：MZM 式房间模型（`RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`RoomGraph`/`ContentPack`）成为唯一规范内容格式与运行时模型；NES ROM 只作为**内容源**，经确定性转换器生成版本化内容包；运行时不再按 NES 房间流格式直接解释、不再有固定 32×30 屏/WorldMap 格查房的隐式语义。
3. **正确性判据替换**：内容转换字段级等价 + 现代行为规格/不变量 + 确定性功能测试/脚本 + 人看录像；不再以 NES oracle 帧/像素/事件对拍、默认 NES 路径零变化、`unported!` 覆盖为验收门。
4. **旧保真门禁/基线/桩/文档按清单退役或原地更正**（保留历史证据，不静默删历史结论）。

**非目标**：不搬运 MZM 代码/数据/美术（D5，仅参考格式与设计）；不做通用 NES 模拟器；不保留 NES 内存布局/硬件时序（8 sprites/scanline、闪烁、掉帧、NMI 相位）为约束；不实现现代化地图 UI（待实现项，见 §7 Task 7）；不再新增保真测试/基线。

## 2. 去 NES 保真语义清单（保留 / 去除 / 降级）

| 范畴 | 现状（证据位置） | 处置 |
|---|---|---|
| 运行时现代开关 | `crates/game-domain/src/modern.rs` `ModernRules`；`crates/game-core/src/player/mod.rs`、`sim/mod.rs`、`weapons.rs` 的 `modern_rules` 门控；`crates/game-pc/src/main.rs` `--modern-actions` | **删除开关**：现代语义成为唯一逻辑；命名/文件可合并进正常模块 |
| NES 硬件拟合 | 8 sprite/scanline、闪烁、掉帧、lag、NMI 时序、240px 固定滚屏触发（`SCROLL_*_TRIGGER/EDGE`） | 删除/不作为约束；保留 60Hz 确定性逻辑 tick（属于逻辑） |
| NES 房间数据形状 | `crates/game-domain/src/room.rs` `RoomLayout{32×30}`；`crates/game-core/src/content.rs:299 load_room_layout`；`crates/game-core/src/room.rs:200 RoomState::load` 解析 NES 流；`crates/game-core/src/map.rs:18 world_room_number`；`crates/game-core/src/player/mod.rs` 固定 32×30 滚屏边界 | 运行时改用新房间模型（§3–§4）；NES 流解码只保留在转换器/对照测试 |
| 门语义 | `crates/game-core/src/room.rs:21` `RoomDoor{side,kind}`、`:586 decode_door_info`；门位固定 `x=$10/$F0, y=$68`；目标由 WorldMap 邻格+滚屏决定 | 新模型显式 `DoorEdge`（源房/位置/锁型/目标房/到达位置）；转换器解析 |
| 电梯语义 | `items.asm` 11 条 `it_Elevator`；`crates/game-core/src/elevator.rs` 十态机；elevator 终点由 `$8F`/bit7/低半字节决定 | 新模型显式 `ElevatorEdge`（源/目标区+格、方向、行程 2 屏）；转换器全量保留 |
| NES oracle 验收 | `tools/contract/run.py` 43 字段/15 事件/84 场景；`gates/cli.py` `l4`；默认 256×224 像素不变；`--modern-actions` 双路径测试 | 退役/移出验收门（脚本与基线可保留为历史证据）；新功能测试+人看录像 |
| 完备性/保真桩 | `gates/cli.py` `completeness-ratchet`/`coverage-ratchet`；`unported!`（`crates/game-data/src/extract.rs`、`crates/game-data/src/area/mod.rs`、`crates/game-render-nes/src/lib.rs`） | 退役计数门禁；清理运行时 `unported!` 桩或改为现代语义的显式缺口；不要求保真覆盖 |
| Bug 台账 | `docs/bug-ledger.md` D4「Stage A 只登记不修」；TOLERATED 基线 | 保真保留义务终止；台账保留为历史与行为决策参考；验收无 bug 路线继续 |
| ROM | `rom/Metroid (USA).nes` sha256 `e6e6b701…`；`rom-integrity` 门 | **保留**：ROM 仍为唯一初始内容源与取证锚点，绝不修改 |
| 反汇编/规格/findings | `reference/`、`docs/spec/`、`docs/findings/`、`docs/knowledge/` | 保留为历史取证资料（标注保真期用途/在新模型 spec 中引用）；新运行时不再依赖地址语义 |
| 通用门禁 | `rust-fmt`、`rust-tests`、`no-env-hooks`、`architecture-boundary`、`dependency-direction`、`core-shape`、`docs-links`、`tree-coherence`、`staged-surface`、`shared-inode-locks`、`data-boundary`、`tools-boundary`、`assets-manifest`（改内容校验）、`rom-integrity` | 保留并适配；逐个核对是否引用保真概念 |
| 现代语义 | 下蹲/斜向瞄准/空中下斜等已实现语义（`ModernRules::phase1` 行为）、`game-domain::modern`、键盘输入 | 保留并升级为唯一语义；规格化 |
| 存档 | `SaveSnapshotV3`（`crates/game-domain/src/save.rs`）、`Minimap` 32×32、v1/v2 迁移 | 随新模型更新 schema/迁移（§7 开放决策） |
| 渲染/音频 | `game-render-nes`/`game-audio-apu` 的 NES 后端 | 本次只保证可运行；现代渲染/音频替换另切片（§7） |

## 3. 目标内容/房间模型（MZM 对齐，不复制代码）

概念参考 [MZM 概念对齐 §3.1](../../spec/mzm-concept-alignment.md) 与历史实现 `git show 95ddb925:crates/game-domain/src/room_graph.rs`、`git show f2efaa66:crates/game-engine/src/room.rs`（被 `9121ee0b` 删除的薄包装不够完整，需按本节重建）。

### 3.1 类型

- **`RoomDefinition`**（唯一房间模板，`RoomId{area, index}`）：
  - 几何：`width_blocks`/`height_blocks`（block=16×16 px，支持多屏房间）与背景 tile 层（每格 8×8 tile + palette 属性）；NES 单屏 32×30 tile → 16×15 block。
  - 图层/资产：tileset 引用（tile 图形+调色板）、背景层属性（滚动方式/滚动区、透明等）、默认精灵层/精灵集事件。
  - 碰撞：`clipdata` 网格（每 block：collision type + behavior type）；NES `passable` 由 tile id ≥160 的规则映射到明确 collision 类型；不保留阈值魔法数在运行时。
  - 元数据：地图原点/占用的屏幕格、类型（Normal/Start/Elevator/Boss/Save/Map，NES 无字段的标 `derived`/`authored`）、音乐/环境 effect、区域名引用。
  - 对象/生成：`EntitySpawn`（敌人/管道虫/雕像/炮台等）、`ItemSpawn`（PowerUp/道具/事件）、特殊触发（Tourian 项、调色板切换等）——位置以 tile/block 坐标表示。
- **`RoomInstance`**：`AreaMapGrid` 上的格（屏幕格）→ `RoomDefinition` 引用；同一定义可多格复用（NES 同房号多格保留）。
- **`AreaMapGrid`/`AreaDefinition`**：每区独立地图网格（32×32 屏幕格；宽度参数化）`cell → RoomInstance`；含区域名、起始格/起始房、music/header。5 区不再共享一张 WorldMap 坐标表（NES 共享表仅存在于转换输入）。
- **`RoomGraph`**（显式边，规则无关查询，放在 `game-engine` 层）：
  - `DoorEdge{source: RoomId, side, block_position, lock_kind, target: RoomId, target_side/arrival}`；
  - `ElevatorEdge{source: RoomId, source_cell, target_area: AreaId, target: RoomId/cell, direction, travel_screens=2}`（Tourian(1,3) `$8F` → `Ending` 边）；
  - `WorldMapEdge`（无门开放过渡，由邻格+纹理开口确定）与后续 `EventGate`；
  - 所有边引用必须存在；转换报告列出解析失败/单向/异常条目（不静默丢）。
- **`ContentPack`**：版本化 schema（如 `content_schema_version`），包含 `areas: Vec<AreaDefinition>`、`rooms: Vec<RoomDefinition>`、`graph: RoomGraph`、资产（tileset/palette/CHR 引用）、生成表、校验和/确定性哈希。
- 分层落点（以 `dependency-direction` 门为准）：
  - `game-domain`：纯值对象（id、tile/clipdata、RoomDefinition 等，无 I/O）；
  - `game-engine`：规则无关语义（AreaMapGrid、RoomGraph 查询、投影、滚动区）；
  - `game-data` + `pack-tool`：NES->ContentPack 转换/编解码/校验（旧 NES 解码只在此与工具/测试）；
  - `game-core`：Sim 从 ContentPack 加载房间/实体，唯一现代语义；
  - `game-app`/`game-pc`：会话/输入/UI，去掉 `--modern-actions`；
  - `game-render-nes`/`game-audio-apu`：现有后端保留，现代渲染/音频另切片。
- 内容包存储：由 ROM 确定性生成到 `assets/`（可再生，不入库）；schema 版本化 + 校验和；CI 可从 ROM 重建并比对哈希；不依赖运行时直接读 ROM bank 字节。

## 4. NES 数据 → 新格式迁移（逐字段映射）

**输入源（旧解码基准，现存代码）**：`crates/game-data/src/lib.rs`（`parse_room`/`room_streams`/`world_map`/`area_header`）、`crates/game-core/src/content.rs:299 load_room_layout`、`crates/game-core/src/room.rs:200 RoomState::load`、`crates/game-core/src/room.rs:586 decode_door_info`、`:606 decode_elevator_info`、`crates/game-core/src/elevator.rs` `decode_destination`、`crates/game-core/src/map.rs:18 world_room_number`、`refs/m1disasm/SRC/*/items.asm` 的 `SpecItmsTbl`（已考证：11 条 `it_Elevator`）。

| # | 旧数据（NES 解码） | 新格式 | 转换/校验要点 |
|---|---|---|---|
| 1 | `RoomLayout{columns:32, rows:30, cells[RoomCell{tile:TileRef{tile:u16,palette:u8}, passable:bool}], palette}` | `RoomDefinition`：几何 16×15 block、BG tile 层（tile+palette 属性）、clipdata（collision×behavior）、room 基底调色板 | 保留每格 tile 索引与调色板；`passable` ↔ clipdata collision 双向映射；NES 32×30 8px tile 的坐标系映射写入 spec（tile (x,y) → block (x/2,y/2) 占 2×2 tile）；投影回旧视图必须全等 |
| 2 | 结构记录/元 tile/属性（`parse_room`、`overlay_structure` 结果） | BG tile 层 + attribute/palette 层 | 逐 tile 比对；metatile→tile 展开与属性继承在转换器内完成，运行时不再读 metatile |
| 3 | `RoomDoor{side: Left/Right, kind: Red/Blue/Missile/BlueWithMusicSwap}`（无位置，固定 `x=$10/$F0, y=$68`）、`decode_door_info` | `DoorEdge{source, side, block_position(x=$10/$F0, y=$68), lock_kind, target, arrival}` | 门位置由固定规则解析为坐标；target 由 WorldMap 当前区邻格 + 滚屏方向解析；无法解析/单向/无门记录进报告不丢；门位置换算到 block/tile 坐标需单测 |
| 4 | `RoomElevator{destination, upward}` + `elevator_types`；`items.asm` 11 条 `it_Elevator`（Brinstar (3,2)$03、(22,11)$01、(7,18)$02；Norfair (22,11)$81、(22,13)$81、(25,22)$04；Kraid (7,18)$81、(7,20)$82；Tourian (1,3)$8F、(3,4)$83；Ridley (25,24)$84） | `ElevatorEdge{source(area,room,cell), target_area, target_room/cell, upward, ending, travel_screens=2}` | 全 11 条全量转换；`$8F`→Ending；bit7 上行/低半字节下行；Norfair(22,11)/Kraid(7,18) 两条 "from Brinstar" 保留但标 `legacy_unused`；电梯行程 2 屏（480px=2 行）写入边语义 |
| 5 | 对象段：`RoomEnemyRecord`、`RoomPipeBugHoleRecord`、`RoomStatueRecord`、`RoomPowerUpRecord`、`RoomSpecialSpawn`、`RoomTourianItem`、`palette_change` | `EntitySpawn`/`ItemSpawn`/`SpecialTrigger`/`PaletteChange`（位置=block/tile+槽位/参数） | 按旧记录顺序与字段全量映射；槽位/类型/attr 保留；特项表（Y 节点+X 链）每条→物品/电梯/门锁/调色板切换/敌人池触发，数量与字段校验 |
| 6 | `WorldMap` 32×32（`GameRom::world_map`，`GetRoomNum` 的 `$7000` 表，值=房号，`$FF` 空；511 非空格） | 每区独立 `AreaMapGrid`：`cell(x,y) → RoomInstance(area, room)`；`AreaHeader`（5 区起始格/header）→ `AreaDefinition` | 房号按当前区 `RoomPtrs` 解释；跨区坐标复用显式保留在各区网格中（不再判重叠错误）；每区 32×32 全部 1024 格逐格比对；空/`,$FF` 保持 None；不依赖旧 BFS 规则 |
| 7 | `RoomPtrs` 房表（Brinstar 47/Norfair 46/Kraid 37/Tourian 21/Ridley 42=193 项）、空房/全实心房（area0 r8）、重复房号格 | 全部 `RoomDefinition` + 每区网格实例 | 193 项全量转换（含无效/未用项）；异常写入报告不静默 drop |
| 8 | 调色板/metatile/CHR/瓦片图形（`game-data` 解析、pack 资产） | `ContentPack` 资产（tileset/palette/CHR 引用） | tile id 重编号时提供 `tile_map`；逐字节/逐像素一致校验；palette 值域检查 |

**转换器流程**：`ROM → 旧解码 D_nes（reference） → normalize（坐标系/顺序/已知规则） → 新模型 ContentPack → 序列化（schema 版本 + 确定性 hash） → 运行时加载`；两次构建 hash 一致；转换器与旧解码器不进入 `game-core` 运行时。

## 5. 新旧格式逻辑等价证明

### 5.1 字段级等价（exhaustive，必需 gate）

实现 `content-equivalence` 差分检查：对 NES 旧解码输出 D_nes 与「ContentPack → 新模型 → 投影回旧视图」的 D_new 逐项比较；任何不一致即失败（无静默 skip/无白名单；单位/顺序归一化函数写入 spec 并有测试）。

覆盖域：

- 5 区 × 全部 193 个房间定义（`RoomPtrs` 全部项）：每房 32×30 tile 全格 `tile/palette/passable`、结构与调色板；
- 全部对象记录按出现顺序（enemies/doors/elevators/statues/pipe-bug-holes/special items/tourian/palette_change）；
- 11 条电梯特殊项（含 legacy 标记）；
- `WorldMap` 32×32 × 5 个区的解释结果（每区 1024 格）；
- 5 个 `AreaHeader`、全部物品/特殊项表；
- 资产（调色板/metatile/CHR）逐字节或按 tile map 逐像素。

证明方法：

1. **双向/投影**：old→new（转换器）与 new→legacy projection（可逆字段）双向比较；可逆字段做 round-trip；不可逆/新增字段在字段覆盖矩阵中注明来源（old/authored/modern）。
2. **确定性**：同一 ROM+工具两次转换输出 hash 一致；转换不依赖文件顺序/哈希表迭代序。
3. **字段覆盖矩阵**：每个旧字段有明确目标；每个新字段注明来源；覆盖率 100%，矩阵写入 spec 并由测试核对（防止漏字段）。
4. **性质/边界测试**：合成 fixture 覆盖空对象段/`$FD` 缺失或存在、`$FE` 占位、全实心房、无门/多门、WorldMap 空/重复房号、电梯上下行/`$8F` 结局、特项空表、边界 tile/palette、异常门（无目标）等，要求不 panic、不丢数据。
5. **失败输出**：`(area, room, field, index, old, new)` 定位；报告 `target/content-equivalence-report.{json,md}` 存计数、0 diff、hash、覆盖矩阵。新增门禁 `content-equivalence`（放在 `gates/cli.py`，必须真正运行转换/比较；单独 commit 并写基线影响）。

### 5.2 行为级等价（过渡期差分，删除旧路径前）

在删除旧加载器前，双加载器并存（仅临时/仅测试）：旧 NES 房间流加载器 vs 新 ContentPack 加载器，在同一现代语义下跑同一套确定性功能脚本（开局、移动/跳跃/射击、下蹲/斜射、门、滚屏切换、电梯、敌人/道具拾取、Boss/结局、存读档），比较语义状态快照（玩家/房间/实体/进度/地图/事件流）全等；有意的去 NES 化差异（若有）逐条登记说明；zero diff 后删除旧加载器、`ModernRules` 等双路径与过渡开关。

### 5.3 最终验收（去保真后）

不再做 NES oracle trace/pixel 对拍；改为：内容等价 gate + 现代语义规格/不变量测试 + 确定性功能脚本 + 人看录像（`docs/spec/acceptance-paradigm.md` 更新）。

## 6. 实施切片（小步、可独立复核）

- **Task 1 治理与文档**（docs commit）：`AGENTS.md` 决策表 D2/D3/D4/D6/D7/D8 与 §1 哲学/§5 门禁表就地日期更正（保留历史结论）；`docs/spec/acceptance-paradigm.md`（新判据=内容等价+规格/功能测试+人看录像；降级/退役 L4/contract/trace/默认路径不变/`unported!`）；`docs/design/modern-rewrite-charter.md`（不变量/等价口径）；`docs/design/modern-engine-capability-backlog.md`（状态+现代地图待实现项）；现代地图方案状态=待实现项；`docs/spec/mzm-concept-alignment.md` 链接新 spec；列出退役门禁/脚本/基线清单与影响；门禁相关改动单独 commit 并写基线影响。
- **Task 2 新格式规格**：`docs/spec/room-content-format.md`（MZM 对齐字段/坐标/单位/资产模型/图映射/迁移表/等价定义/所有权/引用完整性）；`game-domain`/`game-engine` 加入类型与单测（纯值对象、查询/投影；不接运行时）。
- **Task 3 转换器与内容包**：`game-data`/`pack-tool` 实现 NES→ContentPack（旧解码保留为 reference/测试）；schema 版本、确定性 hash、资产打包；覆盖全部 193 房间/WorldMap/特项；生成报告；不接运行时。
- **Task 4 等价 gate 与过渡差分**：新增 `content-equivalence` gate（单独 commit 含基线说明）；exhaustive 比较、往返、性质/边界测试；临时双加载器行为差分脚本零差异；独立 verifier 复核。
- **Task 5 运行时切换到新模型并去双路径**：`game-core` 房间/门/电梯/滚动/物品加载改 ContentPack；删除 `ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 开关，现代动作无条件；移除运行时旧 NES 解码/投影；`game-app`/`game-pc`/测试适配；存档 schema 更新/迁移；测试重建；每切片 verifier。
- **Task 6 门禁与文档收尾**：退役/改写门禁（l4、contract NES 基线、visual、completeness-ratchet、`unported!`、bug-ledger 验收引用等）并更新基线（单独 commit 说明）；清理 `unported!`；文档统一更正；删除过渡旧加载器/脚本；最终全量验收（cargo test、content-equivalence、gates、功能脚本+人看录像）+独立 verifier pass。
- **Task 7（暂缓）现代化地图**：待去保真迁移完成后按 [2026-12-30-modern-map-16px.md](2026-12-30-modern-map-16px.md) 排期；实现使用新 `RoomGraph` 显式门/电梯边，不再沿用旧 BFS 93 缺口规则。

## 7. 开放决策 / 风险

1. **存档兼容**：是否兼容旧 `SaveSnapshotV3`/旧档（建议保留读取迁移或明确废弃）；迁移后以新内容模型为准。
2. **旧保真行为清单**：8 sprite 闪烁、掉帧、NMI 相位、NES 滚动触发等丢弃；60Hz 确定性逻辑保留；需写入现代语义 spec。
3. **内容包是否可编辑**：转换输出放 `assets/`（可再生，不入库）；是否需要文本可编辑内容源（建议后续作为现代内容源，不与 ROM 输入混用）；schema 版本策略。
4. **非 NES 字段**（房间类型/名称/区域名/特殊标记）：NES 无字段，标注 `derived`/`authored`；现代地图待实现项使用。
5. **渲染/音频范围**：本次先切换内容模型+核心逻辑，NES 渲染/音频后端保留或替换另切片。
6. **门禁清理边界**：保留历史证据 vs 删除不可用门禁脚本；按 `AGENTS.md` 证伪更正文化原地标注；每项门禁改动单独 commit 并写基线影响。
7. **风险**：转换漏字段（字段矩阵+193 房全量兜底）；运行时切换回归（功能脚本+人看录像）；门禁退役过度/不足（逐条登记）；93 格/区域可达性属于旧 BFS 规则错误，不进入新格式逻辑（按表映射）。

## 8. 方案完成后的验收判据

- `cargo fmt --all -- --check`、`cargo test --workspace --locked` 通过；
- `content-equivalence` gate 通过（193 房间/WorldMap/特项/资产 0 diff；报告 hash 入基线）；
- 运行时无双路径/NES 房间流直接解码：`ModernRules`/`modern_rules`/`--modern-actions` 清零（历史文档除外）；`game-core` 不调用旧 NES 房间解码；
- 新语义功能脚本 + 人看录像通过；`gates/cli.py check` 无意外失败（SKIP/TOLERATED 显式打印）；
- 独立 verifier 对抗复核 verdict=pass；现代化地图已记录为待实现项（本方案不实现其 UI）。

## 9. 待实现项记录

- 现代化地图（16px/格 房间语义、3 态配色、标记、HUD/暂停地图）：见 [2026-12-30-modern-map-16px.md](2026-12-30-modern-map-16px.md)，2026-12-30 用户 m46965 裁定暂缓，待去保真迁移完成后再排期；记录同步在 [现代化能力缺口清单](../../design/modern-engine-capability-backlog.md)。
