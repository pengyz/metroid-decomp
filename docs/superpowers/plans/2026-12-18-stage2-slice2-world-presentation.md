# 阶段 2 切片 S2 世界与呈现 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
> 每个 Task 提交到独立草案分支、通过独立 verifier 只读复核（verdict=pass）后才可在 findings/计划勾选并 ff-only 合并 master；fail 必须修复并重验重派（用户 m11809/m15723/m21020）。

**Goal:** 按 `docs/spec/stage2-slice2-world-presentation.md` 把 S1 单房间玩家内核扩展为覆盖房间载入、世界图切换、滚屏/相机、门、电梯/区域转场、HUD 与真实呈现的保真内核，并用契约 T2 场景/旧 oracle 重采/截图 smoke 证明；不实现 S3–S6 语义，不改旧核心/门禁/比较器/阈值。

**Architecture:** 语义在 `game-domain`（纯类型）+ `game-sim`（确定性世界/房间/滚屏/门/电梯/HUD），呈现投影在 `game-shell-pc/src/modern.rs::build_scene`/`game-present`/`game-present-nes`；`game-sim` 只通过 `game-data` 读取 ROM 派生的语义数据；NES 概念限制在 `game-data`/`game-present-nes`/适配边界；旧 `game-core` 冻结作参照（`refs/m1disasm` 为最终真相）。

**Tech Stack:** Rust workspace（`crates/game-domain`、`game-sim`、`game-data`、`game-present`、`game-present-nes`、`game-shell-pc`），Python 契约工具（`tools/contract`），FCEUX oracle 重采。

**Spec:** `docs/spec/stage2-slice2-world-presentation.md`、上位 `docs/design/modern-rewrite-development-plan.md` §5、`docs/design/modern-rewrite-charter.md`、既有 S2 取证/规格/旧核心文件（见规格 §9）。

## Global Constraints

- 规格是唯一行为口径；规格未列的细节以旧核心冻结实现 + `refs/m1disasm` ROM 为准，冲突以 ROM 为准（用户 m18418）。
- 每 Task：新分支 `wp2-taskN-*`（父为当前 master）→ 写测试/实现 → `cargo fmt -p <crate>`（若需要）→ `cargo test -p <crate>`/相关测试 → `cargo test --workspace --locked` → `gates/cli.py check` → `pytest tools/tests/test_contract_*.py`（契约相关时）→ 提交（带 `Evidence`/`Confidence` 若触及 `data/`/`refs/`/`reference/`/`rom/` 或门禁要求的范围）→ 建隔离只读 worktree + 派独立 verifier（只读证据/对抗复核，允许变异抽验）→ pass 后写 findings/计划、ff-only 合并 master、删分支。fail 必须修，不能带病合并。
- 不改 `crates/game-core`、`gates/`、`refs/`、`rom/`、比较器阈值/容差/白名单、`tools/contract/compare.py` 判定语义（除非规格/任务明确授权且经用户确认；本计划不授权）。
- S2 显式缺口：电梯不建契约 T2 场景（G-S2-1：modern runner 仅吃 5 个玩家 provisions、无生态注入，自然开场 440 帧，需用户裁决），由 Task5 单测与证据锁定；红门/十发导弹门与道具历史延后 S4（G-S2-2），S2 门只覆盖蓝门/蓝+换音乐/竖向蓝门。不得把缺口写成已覆盖。
- strict 目录（`game-domain`/`game-sim`/`game-present`）禁止 NES 标识符（`ppu/vram/bank/zeropage/pulse/memmap/apu` 及地址/十六进制区间字面量）、禁止 `std::env::var*` 测试钩子、禁止平台依赖/IO/墙钟/随机；NES 细节只可在 `game-data`/`game-present-nes`/shell 适配边界。
- 契约：新字段 7 个、`since:"s2"`、`status:verified`、evidence 必填；新字段使 mapping_version 重算并重采现有 22 个 oracle（11 legacy + 4 `s1-*` + 6 `s2-s1-*` + 1 T1；仅 header 变、body 同）；新增 3 个 `s2-s2-*` 场景（总 25），modern T2 由 10 增至 13；不新增 events（`door_opened`/`elevator_used` 保持未注册）；新场景 `observe_events: []`、不比较 room 加载中间值；`provisions` 契约不变（仅 5 个玩家字段）；`run.py check` 通过。
- 基线 `data/status/baselines/` 只升；`rust_test_count` 更新写 reason（history 留痕）；不通过阈值放宽/加白名单掩盖差异。
- 旧 S1 场景/截图/行为不回归；默认 `--kernel legacy` 不变；阶段 2 整体出口不得宣称达成（T1 到结局/默认切换/旧核心删除留后续切片）。
- 文档：规格/计划/findings/退役账本/开发规划状态同步；发现规格/旧核心误判按 ROM 修正并原地 `【YYYY-MM-DD 更正】`，记 finding；禁止删历史结论。
- 每 Task 完成后用独立只读 verifier 复核（`v-wp22-*` 命名沿用阶段 2 S1：建议 `v-wp25-world-state`、`v-wp26-room`、`v-wp27-scroll`、`v-wp28-door`、`v-wp29-elevator`、`v-wp210-hud-present`、`v-wp211-contract`、`v-stage2-s2-exit`）；verifier 需隔离 worktree（只读链接 rom/assets/movies/analysis/shots_rust/refs；`refs`（含 `refs/m1disasm`）实测为 gates status 的 docs-links/routine-inventory/bankvars 必需，`shots_rust` 为 coverage-ratchet 必需；缺链时 gates 会以环境 FAIL 报出，须补齐链接；隔离环境读数与主仓差异须显式说明），报告含 VERDICT/阻断/非阻断/读数/变异。

## Review Focus

- 语义是否逐条满足 `stage2-slice2-world-presentation.md` §4；旧核心/ROM 证据是否准确（特别：门 `SamusEnterDoor`/`ScrollDoor`/`L8B6D`、电梯十态/相位/换区调色板、滚屏列流/名表/`MapPos`、房间流/属性/特殊物品）；现行旧核心已修 `L8B6D`/`#550 iter_wait`/`TempScrollDir`/调色板，不得把历史 findings 当待修缺陷或改写现行旧核心事实。
- 新旧内核坐标/语义投影：`world.*` 7 个新字段与 oracle 值；`player.position_*`/`action` 在门/电梯过渡中的语义；`room_entered`/`area_changed` 事件语义不变；新契约场景不声明事件、不比较 room 加载中间值。
- 边界：strict 无 NES 标识符/hex/env hook/平台依赖；旧核心零改动；契约向后兼容；未越界实现 S3–S6 语义。
- 测试有效性：正例+边界、精确 tick/字段断言、T2 场景非空洞、变异抽验（至少 2–3 处）能捕获；不是只跑通 happy path；门场景仅真实蓝门/竖向蓝门，电梯单测覆盖且不冒充 T2（G-S2-1），红/导弹门缺口不后门冒充（G-S2-2）。
- 呈现：真实房间/滚动/调色板/精灵/HUD 截图与 S1 无回归；不是固定 Brinstar 调色板/占位玩家的假场景。
- 文档与流程：findings 读数/证据/非阻断/未覆盖、plan 勾选、ledger §4 S2 行、dev-plan §5.1 状态、规格更正注。

## File Structure

- `crates/game-domain/src/{world,event,room,ids,progress}.rs`（必要时新增 `scroll.rs`/`door.rs`/`elevator.rs`/`hud.rs` 语义类型；修改现有 `RoomLayout`/`GameEvent` 保守）
- `crates/game-sim/src/{content.rs,sim.rs,lib.rs}` + 新 `world.rs`/`room.rs`/`scroll.rs`/`door.rs`/`elevator.rs`/`hud.rs`（按 WP 拆文件；不做巨型单文件）
- `crates/game-data/src/{assets.rs,literals?}`：只读数据访问/解析结果（公共 API 兼容；如缺解析辅助新增私有/公共函数须保持旧核心可编译）
- `crates/game-present/src/lib.rs`（如需 Scene API 扩展且向后兼容）、`crates/game-present-nes/src/{present.rs,ppu.rs,vram.rs,oam_shadow.rs,gfx.rs,...}`（动态 GFX/调色板/场景）
- `crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs,main.rs}`（`build_scene`、observer 新字段、contract-shots；legacy 路径不动）
- `data/contract/{observation_map.json,scenarios.json}`、`cases/s2-s2-*.txt`（根 `cases/`，与现有 case 同位置）、`tools/contract/{schema.py,oracle_adapter.py,run.py}`（不改 compare 判定）、`tools/tests/test_contract_*.py`
- `docs/findings/stage2-slice2-world-presentation.md`（新建，按 WP 追加读数/证据；或复用合适 finding，按 Task 内第一步确定）、`docs/spec/stage2-slice2-world-presentation.md`、`docs/design/legacy-retirement-ledger.md`、`docs/design/modern-rewrite-development-plan.md`、计划本文件
- `data/status/baselines/*`（`rust_test_count` 等只升）

## Tasks

### Task 1：世界语义类型与 Sim 世界容器（WP-S2.1）

**Files (Task 1):**
- Create: `crates/game-domain/src/scroll.rs`（或 `world.rs` 内 `ScrollDirection`）、`door.rs`、`elevator.rs`、`hud.rs` 等纯类型（名称/拆分以最小清晰为准）
- Modify: `crates/game-domain/src/{world.rs,room.rs,event.rs}`、`crates/game-domain/src/lib.rs`、`crates/game-sim/src/lib.rs`
- Test: 对应 `#[cfg(test)]`

**Interfaces (Task 1):**
- `ScrollDirection`（Up/Down/Left/Right + 与旧 0..3 的边界转换函数，放适配/转换处避免 NES 命名）、`Viewport`（scroll_x/scroll_y/map_x/map_y/direction）、`DoorSide`/`DoorKind`/`DoorState` 基础类型、`ElevatorPhase` 10 态枚举/`ElevatorDestination`、`Hud` 语义结构；`Sim` 新增世界容器字段或子结构，保持既有 `Sim::new/tick/player()/projectiles()` 等 API 兼容（S1 调用点只增不改语义）。

**Steps (Task 1):**
- [x] Step 1：`gates/cli.py status` 确认预检 OK；建分支 `wp2-task1-world-types`。读取 S1 `game-domain`/`game-sim` 现有 API 与 S2 规格 §3，写失败测试（新类型转换/默认值/边界值）。
- [x] Step 2：最小实现域名类型；`Sim` 持有世界状态占位（保持 S1 行为不变，所有 S1 测试绿）；确保 strict 域无 NES 标识符/hex 字面量。
- [x] Step 3：`cargo test -p game-domain -p game-sim`、`cargo test --workspace --locked`、`gates/cli.py check`；确认基线只升并写 reason（如需）。提交 `feat(domain): 阶段 2 S2 Task 1 世界/滚动/门/电梯/HUD 语义类型（WP refinement）`（或等价 scope）。
- [x] Step 4：派独立 verifier（对象、分支、父；重点类型语义/边界/无 NES 概念/S1 零回归）；pass 后写 finding/勾计划并合并 master、删分支。

### Task 2：任意房间载入、世界图与房间内容（WP-S2.2）

**Files (Task 2):**
- Modify/Create: `crates/game-sim/src/room.rs`/`world.rs`/`content.rs`/`sim.rs`、`crates/game-data/src/assets.rs`（如需公共解析辅助且兼容）、`game-domain/src/room.rs`（仅语义扩展）/`world.rs`、测试
- Reference（只读）：`crates/game-core/src/world/{room_load.rs,room_ram.rs,door.rs,elevator.rs}`、`docs/spec/{room-data-format,room-structures,room-load-cycles}.md`、`docs/findings/{room-sweep,mechanism-scene-door-transition}.md`

**Interfaces (Task 2):**
- `WorldState`/`RoomState`：当前 `area/room`、`layout`（结构格/属性/可破坏覆写）、世界图查询（`map_pos→room`）、房间特殊物品转换（门/电梯/调色板切换；其他类型忽略保留）、`SetupRoom` 边界语义（初始/切换/属性命令 `$F0-$F4`、`RoomNumber` 状态变换与观察投影）、门/电梯对象语义集合；提供 `Sim::room_layout()/world_state()`（S1 访问器保持兼容）及可测的纯函数。

**Steps (Task 2):**
- [x] Step 1：建分支、读旧核心/规格，列出载入链的 tick 语义与 `RoomNumber` 中间值（room-load 场景已知 09→FF→17→F1→F2→F4→FF；仅作实现状态，不作契约逐帧断言）；写失败测试（任意房间载入、WorldMap 邻接/0xFF、属性表 `$F0-$F4`、可破坏瓦重载、特殊物品门/电梯/调色板、`Sim` 初始房逐帧与 S1 一致）。
- [x] Step 2：实现 `game-sim` 房间/世界状态与 `Sim` 集成；不引入敌人实体；门/电梯仅数据语义（行为在 Task4/5）；`game-data` 改动若需保持旧核心编译/公共 API；S1 语义/测试零回归。
- [x] Step 3：运行 `cargo test --workspace --locked`/`gates/cli.py check`；核对 strict 边界、基线；提交 `feat(sim): 阶段 2 S2 Task 2 任意房间载入、世界图与房间状态`。
- [x] Step 4：派 `v-wp26-room` 独立 verifier（只读核对旧核心/规格/ROM 证据、任意房间/属性/载入 tick 断言、S1 回归、边界）；pass 后 finding/勾计划/合并 master 删分支。

### Task 3：滚屏、相机与房间切换（WP-S2.3）

**Files (Task 3):**
- Create/Modify：`crates/game-sim/src/scroll.rs`（或 `camera.rs`）/`room.rs`/`world.rs`/`sim.rs`、`game-domain` 的 `ScrollDirection`/`Viewport` 语义（Task1 预留）、`game-shell-pc/src/modern.rs` 仅契约观察读取所需 getter（不改场景渲染直到 Task6）；测试
- Reference：`crates/game-core/src/world/camera/{mod,scroll}.rs`、`world/update.rs`（`ScrollLeft/Right` 链）、`docs/findings/{camera-scrolly-audit,scroll-column-streaming,scroll-content-mapping,vertical-scroll-y-offset}.md`、`docs/spec/{scroll-work-accounting-v2.md,room-load-cycles.md,drawroom-yield.md}`

**Interfaces (Task 3):**
- `Sim::tick` 中世界/滚屏更新按旧核心顺序接入（具体帧序在实现前从旧核心/ROM 证据列出并测试锁定；S1 标题/起始房/输入行为保持）；`Viewport`/`ScrollState` 变更方法（横向列流/名表切换/`GetRoomNum`+邻格切房/无邻格回退/竖向门 `ScrollDoor` 竖滚路径/相机不变量；电梯竖向路径先定义接口，Task5 接入）；`Sim` getter 供契约投影 `scroll_x/scroll_y/scroll_direction/map_x/map_y`；`Sim` 与 Player/Weapons 的事件序按既有 `event` 语义（不新增事件）。
- 关键语义：`ScrollX` 为列内偏移，`MapPosX` 为世界图列；到边界按邻格进房（无房/0xFF 不可切）；`CheckUpdateNameTable` 列流/`EndOfRoomHorizontal`/`ToggleNameTable`/属性表写回；竖直滚动来源=竖向门/`ScrollDoor` 路径 + 电梯路径（Task5）；按现行旧核心（已修 `L8B6D`、`TempScrollDir`）+ ROM（`door-bidirectional.md`/`vertical-scroll-y-offset.md` 修前记录仅历史）；Task5 未实现前以受控接口/单测覆盖竖向门路径；`DrawRoom` 跨 tick yield/黑窗按规格时序。

**Steps (Task 3):**
- [x] Step 1：建分支、读旧 `camera/scroll`/`update`/规格；写失败测试：相机不变量、右/左横向滚与名表列流、世界图邻格切房与 0xFF 回退、竖向滚动/`ScrollDoor` 路径（受控触发相机/视口边界；门状态机与 `L8B6D` 完整门路径测试归 Task4，本 Task 只测相机/视口对竖向滚的响应与边界）、S1 初始房/前 960 帧无回归；对照现行旧核心/ROM（不写修前缺陷基线）。
- [x] Step 2：实现滚屏/相机/世界切换；更新 `Sim` 世界状态与 Player/WeaponSystem 坐标/碰撞集成（若需要范围拦截/场景切换语义按旧核心）；不实现敌人/音频/道具；测试精确 tick/字段。
- [x] Step 3：跑测试/`gates/cli.py check`、strict 扫描；提交 `feat(sim): 阶段 2 S2 Task 3 滚屏、相机与世界图房间切换`；必要时更新 finding/plan。
- [x] Step 4：派 `v-wp27-scroll` 独立复核（旧核心/ROM 证据、列流/名表/邻格切换/不变量、s1 回归、边界）；pass 后合并 master 删分支再 Task4。

### Task 4：门系统与门滚屏过渡（WP-S2.4）

**Files (Task 4):**
- Create/Modify：`crates/game-sim/src/door.rs`、`room.rs`/`world.rs`/`sim.rs`/`weapons.rs`（接入 S1 投射物撞门/0x4E 门瓦语义替换，S1 场景不回归；仅蓝门/竖向蓝门，红/导弹门延后 S4）、`game-domain` 门语义类型（Task1 预留）、测试
- Reference：`crates/game-core/src/world/{door.rs,update.rs}`、`crates/game-core/src/world/room_load.rs`、`docs/spec/doors-elevators.md`、`docs/findings/{door-system-audit,door-bidirectional,door-entry-no-room-switch,door-open-chain,door-traversal-collision,mechanism-scene-door-transition}.md`、`refs/m1disasm/SRC/prg7_engine.asm`

**Interfaces (Task 4):**
- `DoorState` 语义（门记录槽/侧/锁型/开启/滚动）、`DoorKind` 锁规则：S2 实现 Blue/BlueWithMusic 与竖向蓝门（Blue/BlueWithMusic 不查道具直接开；BlueWithMusic 换音乐仅保留语义）；Red/Missile 与 `pu_MISSILEDOOR`/道具历史由 S4 承接（G-S2-2），S2 只解析类型、不实现解锁/历史/动画，不得实现敌人/道具结算；`SamusEnterDoor`/`ScrollDoor`/`SamusDoor`/`MoveOutDoor` 语义方法与 `DoorEntryStatus`/`DoorScrollStatus`/`SamusDoorData`/`DoorDelay` 等状态机字段（内部语义名，契约投影还原 oracle 值）；`L8B6D` 竖直居中门分支（现行旧核心 `update.rs:237-250` 已修，按 ROM+现行旧核心）；`Player` 的 `EnteringDoor` 动作过渡与恢复；`WeaponSystem` 投射物撞门时通知门系统（同帧/后续帧顺序以旧核心+ROM 为准；S1 起始房无门命中测试须保持绿）；`Sim` 门/滚动/世界图切换联动；`0x4E` 门瓦处理替换 S1 临时固实语义，其他门砖/属性按旧核心/ROM。

**Steps (Task 4):**
- [x] Step 1：建分支、读旧门/`update`/规格/findings；先写负例/边界测试（蓝门/蓝+换音乐/竖向蓝门；红/导弹门类型解析但不解锁（S4）；`SamusEnterDoor` 各分支、竖滚居中门 L8B6D、`DoOneDoorScroll`/`ToggleScroll`/`MirrorCntrl` 状态、出门 `MoveOutDoor`、门删除/重扫、S1 0x4E 占位回归、门过渡/滚动期间输入被禁（与 `EnteringDoor` 动作对齐），再写正例；核对现行旧核心（含已修 L8B6D）与 ROM 一致（历史 findings 不作待修缺陷；记录 finding 而非改旧核心）。
- [x] Step 2：实现门语义/门瓦/与 Player/Weapons/World/Scroll 集成；不实现敌人/雕像/Boss/音频；保持 S1 行为与初始房无回归；精确帧/字段单测。
- [x] Step 3：测试/`gates/cli.py check`/strict 扫描；提交 `feat(sim): 阶段 2 S2 Task 4 门系统、锁与门滚屏/换房过渡`。
- [x] Step 4：派 `v-wp28-door` 独立复核（门记录/槽/蓝门锁/开门/进门/滚动/竖滚居中/出门/门瓦/S1 投射物接入、现行旧核心对照证据、S1 零回归、红/导弹门缺口未冒充），变异抽验门分支/竖滚门；pass 后合并 master 删分支。

### Task 5：电梯与区域切换/转场（WP-S2.5）

**Files (Task 5):**
- Create/Modify：`crates/game-sim/src/elevator.rs`、`room.rs`/`world.rs`/`sim.rs`/`scroll.rs`（竖向滚动协作）、`game-domain` 电梯语义类型（Task1 预留）、测试
- Reference：`crates/game-core/src/world/elevator.rs`、`docs/spec/doors-elevators.md`、`docs/findings/{elevator-evidence,elevator-y-2px,vertical-scroll-y-offset}.md`、`refs/m1disasm/SRC/prg7_engine.asm`（`07:D7B3` 附近）

**Interfaces (Task 5):**
- `ElevatorState`/`ElevatorPhase` 十态（0 Empty/ExitSub、1 Idle、2 ScrollXToCenter、3 Move、4 ScrollY、5 FadeOut、6 Transition、7 FadeIn、8 Move、9 Stop 内换向）、`ElevatorDestination` 解析（`ElevatorType`/特殊物品/房间 type 4）、电梯与 Player 的 `Elevator` 动作/`SamusElevator` 双轴滚动、换区世界重置（`InArea`/区域图指针/调色板切换/地图/房间/销毁旧对象语义；S2 不实现音频/结局演出）、结局 `0x8F` 产生明确请求（`Outcome` 或世界状态，S5 消费；不伪造结局）、电梯滚动/位置与现行旧核心（#550 后）一致（修前 2px 仅历史）、相位/调色板/NMI 影子语义；S2 不新增 elevator 契约字段/场景（G-S2-1）。

**Steps (Task 5):**
- [x] Step 1：建分支、读旧电梯/规格/findings/ROM；写失败测试：十态 0–9 迁移（含 6 Transition 与 9 Stop 内 `status←1` 且 `type^=$80` 换向）、Idle 触发条件、ScrollX/ScrollY/淡入淡出相位（ROM/现行旧核心）、换区（area/room/map/palette 语义）、玩家居中/双轴滚动/边界、`0x8F` 请求/结局请求语义、电梯/换区过渡期间输入被禁（`Elevator` 动作）、与现行旧核心（#550 后）一致（历史 2px 仅记录）；不建契约场景（G-S2-1，不把缺口写成已覆盖）。
- [x] Step 2：实现电梯语义并与 Task2/3/4（房间切换/滚动/相机）联动；不实现音频/结局/敌人；保持 S1 与其它 World 行为无回归；精确帧/字段测试。
- [x] Step 3：测试/`gates/cli.py check`/strict 扫描；提交 `feat(sim): 阶段 2 S2 Task 5 电梯十态、区域切换与转场`。
- [x] Step 4：派 `v-wp29-elevator` 独立复核（类型编码/十态/相位/换区/滚动/玩家动作/调色板/NMI/现行旧核心一致性与历史 2px 记录/S1 零回归；单测覆盖范围明确、不声称有契约场景 G-S2-1），变异抽验（相位/换区/类型）；首轮 fail B1/B2 修复后复审 pass（`0743403a`），合并 master 删分支。

### Task 6：HUD 语义与真实呈现（WP-S2.6）

**Files (Task 6):**
- Create/Modify：`crates/game-sim/src/hud.rs`（HUD 语义模型/投影数据），`game-shell-pc/src/modern.rs`（`build_scene` 真实房间/视口/调色板/精灵/HUD；`--contract-shots` 接线），`game-present/src/lib.rs`（如需 Scene 扩展且向后兼容），`game-present-nes/src/{present.rs,...}`（动态 GFX/调色板/滚动/精灵/HUD 支持；公共 API 兼容），相关测试；可能 `game-data` 只读数据访问辅助（兼容）
- Reference：`crates/game-core/src/ui/hud.rs`、`docs/spec/graphics-pipeline.md`、`docs/findings/{drawroom-yield,scroll-*,elevator-*}.md`、`crates/game-core/src/render/*`、旧/新呈现测试

**Interfaces (Task 6):**
- `Hud` 语义结构（生命两位/导弹三位/图标/能量罐/逃生计时输入模型/无障碍分支规则；DisplayBar 条/精灵位置语义）与 `Sim`/`WorldState` getters；`build_scene(sim)` 从 `Sim` 生成真实 `Scene`：当前房间名表 32×30 + 视口/滚动 + 动态瓦/调色板 + 玩家/门/电梯/HUD 精灵（与旧 HUD 语义一致）；`game-present-nes` 动态图案集/调色板/Scene 渲染，保持旧核心与既有 S1 截图/测试可用；`--contract-shots` 在 S2 场景检查点输出真实画面（路径/帧记 finding）；`game-data` 公共 API 兼容。

**Steps (Task 6):**
- [x] Step 1：建分支、读旧 HUD/呈现/图形规格/S1 `build_scene` 占位；写失败测试：HUD 各分支（health 两位、导弹/无导弹擦除、能量罐满/空 tile 与 X 递减、逃生计时分支、无世界状态时不崩）、场景背景/视口/调色板/精灵/HUD 元素断言、`NesRenderer` 动态 GFX/调色板渲染新测试与旧 API 兼容测试。
- [x] Step 2：实现 HUD 语义、真实 `build_scene`、`game-present-nes` 动态呈现；不把 NES/OAM 写入 strict domain；保证 strict 无 NES 标识符/hex、`game-sim` 无平台 IO；S1 场景语义/截图无回归；更新必要图形数据装载（只经 `game-data` 数据层，不改 ROM）。
- [x] Step 3：跑 `cargo test --workspace --locked`/`gates/cli.py check`/相关截图 smoke（记录）；提交 `feat(present): 阶段 2 S2 Task 6 HUD 语义与真实房间/滚动/调色板呈现`。
- [ ] Step 4：派 `v-wp210-hud-present` 独立复核（HUD 语义与旧 `/ROM` 一致性、场景真实性/排除固定调色板占位、S1 截图无回归、strict 边界、公共 API 兼容、截图证据）；变异抽验；pass 后合并 master 删分支。

### Task 7：契约扩展、旧 22 oracle 重采与 3 个 S2 场景 T2（WP-S2.7）

**Files (Task 7):**
- Modify: `data/contract/observation_map.json`（7 字段）、`data/contract/scenarios.json`（3 场景）、新增 `cases/s2-s2-*.txt`（3 个，根 `cases/`）、`tools/contract/{schema.py,oracle_adapter.py,run.py}`（字段/派生/校验/捕获，不改 compare 判定语义）、`tools/tests/test_contract_*.py`、`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`（新字段投影/`run_scripted_modern` 兼容）、`docs/spec`/计划/findings 回填、`data/status/baselines`（如需）
- Reference：S1 Task7（`docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md` Task7）、`data/contract/observation_map.json`、旧 `cases/`/`scenarios.json` 结构、`docs/findings/stage2-slice1-player-weapons.md` §7

**Interfaces (Task 7):**
- observation_map 7 字段（§5.1 表）+ `world.scroll_direction` derived 映射 `0/1/2/3→up/down/left/right, other→other`（或按当前契约字符串口径，实现前查现状）；oracle_adapter 字段规则注册/`capture_addresses` 自动覆盖；schema 校验 `since`/evidence/规则；shell modern observer 输出新字段（legacy 拒绝新字段并需 `--kernel modern`）；3 个新场景 `s2-s2-{scroll,room-load,door}` 定义（帧/检查点/observe_fields 在 oracle 实测后填入；`observe_events: []`；不新增 elevator 契约场景（G-S2-1）、不覆盖红/导弹门（G-S2-2）；新场景只用按键 case、不使用 fixtures/provisions 注入）；mapping_version 重算由工具自动完成；现有 22 个 oracle 重采收新 header、body 不变；T1 事件/计数不变；`legacy` 11 回归；`check`/`pytest` 与新场景 `run --runs 3`；`--contract-shots` 新场景检查点截图留存。

**Steps (Task 7):**
- [ ] Step 1：建分支、读 schema/observation_map/scenarios/run.py/oracle_adapter 与 S1 Task7 实施；写失败测试（新字段 schema/派生映射/捕获地址/legacy 拒绝/新场景占位/旧场景映射变化）。选择 3 场景用的按键输入 case（可用真实 T1 窗口或合成 scenario_case 避开敌人；不得使用 fixtures/provisions 注入；门=真实蓝门/竖向蓝门；room-load 必须走真实门/滚动路径、不得复刻旧 door-transition；记录 case 构造方法/证据）。`s2-s2-door` 的蓝门窗口须以 oracle 实测证明全程 health=768、无敌人接触（实施前验证假设，参考 `door-chain-tas-impl.md` 窗坐标；不成立则换窗口/取证重设）。
- [ ] Step 2：实现 observation_map 字段与 adapter/shell 投影/tests；`run.py check` 通过；计算新 mapping_version，记录旧 22 场景 header 变化；重采旧 22 oracle（注意新 mapping 的原 oracle 生成方式/文件路径/备份至 /tmp/old-oracle/<id>.jsonl 等沿用 S1 Task7 流程），校验 body 逐字节同旧（仅 header 变）、T1 事件计数不变；实现/更新 3 新场景（先做 oracle 抓取/检查点实测再写 impl 期望，检查点覆盖 7 字段；3 场景 `observe_events: []`、无中间 RoomNumber 比较；门场景确认真正蓝门/竖向蓝门过渡可达；room-load 走真实门/滚动输入路径、检查点避开中间黑窗；不建 elevator 场景 G-S2-1；避免用旧 `door-transition` 冒充门）。
- [ ] Step 3：以 modern 实现跑 3 场景 `run --kernel modern --runs 3 --out-root ...` 全 match、无 not_covered、3 次 sha 唯一；跑 S1 10 个 modern 场景回归、legacy 11 回归、T1 记录；`cargo test --workspace --locked`、`gates/cli.py check`、`pytest tools/tests/test_contract_*.py`、`run.py check`、`l4`/`all`（记录既有失败）；收集 `--contract-shots` 截图/像素 smoke；如 oracle/impl 差异按层定位（旧核心/规格/实现/T2 场景构造）并修实现或按规格记录（不得改比较器/阈值）。
- [ ] Step 4：更新 finding（新字段/场景/检查点读数/新 mapping/重采 body 同/旧回归/legacy/T1/截图/未覆盖）、spec（若实测发现规格偏差按 ROM/证据【更正】）、计划；提交契约/实现/测试分支（例如 `wp2-task7-contract` 或按 WP 拆提交：契约+场景+观测投影可拆两个提交但同一 Task 复核）；派 `v-wp211-contract` 独立 verifier（独立核对字段规则/证据/legacy 拒绝/现有 22 场景 body 同/3 场景非空洞 match/sha 唯一/S1 10 场景回归/门场景真实蓝门、room-load 真实路径、room 中间值未被比较/未改 compare/阈值；电梯单测证据由 Task5 复核，G-S2-1）；pass 后写 finding/勾计划合并 master 删分支。

**Notes（避免重犯）：**
- 门场景 `s2-s2-door` 只覆盖真实蓝门/竖向蓝门，必须验证 `door_entry_status` 进入 bit7、`door_scroll_status`/DoorDelay 滚动阶段、真实房间切换/`EnteringDoor` 动作/出门，不能用旧 `door-transition`（实为房间加载链）替代，也不覆盖红/导弹门（G-S2-2）；若输入 case 找不到真实蓝门帧，必须停止该场景并回规格/用户裁决（不得在 finding 说明后延后仍宣称 S2 出口），先取证构造合法按键输入（门对象/玩家路径），不得造假或私加注入。
- 电梯不建契约场景（G-S2-1）：modern runner 仅吃 5 个玩家 provisions、无生态注入，自然开场 440 帧；Task5 以单测覆盖十态/换区/0x8F 请求，T1 可见段仅作记录。若后续要 T2 电梯，须先修改规格/接口并经用户裁决与复核，不在本计划内。
- 现有 22 场景（11 legacy + 4 `s1-*` + 6 `s2-s1-*` + 1 T1）重采 body 必须逐字节相同；若出现差异先定位（映射新增 derived 字段不改变旧观测项，但 header 变；检查新字段是否被旧场景引用/旧场景 observe_fields 不变；oracle_adapter 改动是否影响旧字段/事件计数）。S1 modern T2=10 不回归；legacy 11 与 T1 另按 baseline/口径；不得把旧场景“更新为新行为”。
- 不新增 events；新场景不声明事件（空列表）；若门/电梯验证确实需要事件，须停在规格阶段走变更与用户确认流程，不私自在 map 注册。红/导弹门（G-S2-2）与 elevator T2（G-S2-1）保持缺口，不得写为已覆盖。

### Task 8：S2 回归、T1 可表达记录、收口与出口复核（WP-S2.8）

**Files (Task 8):**
- Modify/Create: `docs/findings/stage2-slice2-world-presentation.md`（若非 Task1 新建则在此完成 §收口）、`docs/spec/stage2-slice2-world-presentation.md` 状态行/验收偏差、`docs/design/legacy-retirement-ledger.md` §4/§9/§10（S2 替代登记：新内核已替代 S2 范围语义、旧实现冻结、阶段 4 删；T1 未到结局等未关闭项）、`docs/design/modern-rewrite-development-plan.md` §5.1（S2 完成/出口复核，不写阶段 2 整体出口达成）、本计划 Steps 勾选、基线（如新增测试只升）、提交/合并
- 读取: 全部 Task 产出、`gates/cli.py` 命令、S1 Task8 收口模式（`docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md` Task8）与 `v-stage2-s1-exit` 复核模式

**Steps (Task 8):**
- [ ] Step 1：检查所有 Task 已完成/独立 verifier pass 并合并 master、无未合分支；`gates/cli.py status` OK（记录 PASS/SKIP/TOLERATED）。
- [ ] Step 2：从干净 master HEAD 采 S2 出口读数：`cargo test --workspace --locked`、`gates/cli.py check`、`pytest tools/tests/test_contract_*.py`、`run.py check`、`run.py selftest`、`gates/cli.py l4`、`all`（记录既有失败）、新 3 场景 + S1 10 个 modern 场景/旧场景 T2 (`--runs 3`)、现有 22 oracle 重采 body 同（11 legacy + 4 `s1-*` + 6 `s2-s1-*` + 1 T1 核对）、legacy 11 回归、T1 any% 28,690 帧事件/字段与 S2 可表达覆盖/首分歧（不伪造结局）、7 新字段覆盖表、contract-shots 截图清单；日志/命令路径写入 finding；注意不把旧已知失败算作本次新增，也不把“未实现敌人/结局”包装成完成。
- [ ] Step 3：更新 finding（S2 证据/读数全文、复核记录）、规格状态行/更正注（如实施中有）、ledger §4 S2 行/§10 替代登记、dev-plan §5.1 状态、计划 Task1–8 勾选；补/确认 Game Over 与输入锁回归测试（health=0→`Outcome::GameOverRequest`，门/滚动/电梯过渡期间输入被禁，S1 行为不回归）；写出口复核说明并建隔离 worktree `/tmp/v-stage2-s2-exit`（只读证据链：rom/assets/movies/analysis/shots_rust/refs 只读链接、scratch 隔离）派独立 `v-stage2-s2-exit` 复核（对象为收口草稿；重点：S2 规格 §8 验收 7 条、3 新场景 T2/7 字段覆盖/现有 22 body 同/legacy 11/T1 记录非伪造、门场景真实蓝门、room-load 真实路径且不比较中间值、电梯十态/换区单测证据（G-S2-1 非 T2）、HUD/呈现截图/S1 无回归、strict/旧核心/门禁/比较器红线、文档不夸大阶段 2 出口、至少 2–3 处变异抽验）。fail 则按阻断修复→复验→重派，不能带病收口；pass 后写 finding 复核节/勾 Step 4，提交收口文档提交（可先草稿+收口两次提交，沿用 S1 Task8 模式；pre-commit/commit-msg 证据门禁过），ff-only 合并 master、删分支、清 worktree；最后向用户汇报 S2 结果（读数/遗留/下一步 S3 规格计划），不得越权宣布阶段 3/结束。
- [ ] Step 4：勾选计划 Task 8 Step 5、确认 master clean/`gates/cli.py check` 读数；若用户要求继续则进入 S3 规格/计划（不跨切片搭车）。

## Self-Review（写计划后自查）

- [ ] 规格 §4 每条 R-* 在本计划有对应 Task/测试验收（R-ROOM→Task2、R-SCROLL→Task3、R-DOOR→Task4、R-ELEV→Task5、R-HUD/PRES→Task6、契约→Task7、§8→Task8）；规格 §5 的 7 字段各有 owner 与场景覆盖要求（3 新场景；电梯单测 G-S2-1、红/导弹门 S4 G-S2-2 显式不覆盖）；现有 22 重采/T1/legacy 回归在 Task7/8 明确。
- [ ] 类型/接口名称与 S1 现有代码兼容（`Sim`/`Player`/`WeaponSystem`/`RoomLayout` 不破坏；新类型放 strict 域、无 NES 命名/hex）；旧核心零改、门禁/比较器/阈值零改。
- [ ] 每 Task 有 Files/Interfaces/Steps/测试/独立 verifier；没有“只跑 happy path”；门/电梯场景真实性、旧 mapping/重采 body 同、T1 不伪造结局等陷阱已明确。
- [ ] 读计划后如发现规格缺项（例如字段缺少 oracle 派生规则、场景输入不可构造），回到规格修订并按流程重跑规格复核，而非在实现中私自补规则。
