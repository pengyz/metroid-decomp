# 阶段 2 S4（掉落、拾取、道具与进度）T2 实测证据与缺口

> 日期：2026-12-20。本文件为 Task8 的场景实测与缺口记录；Task9 汇总全切片读数与 legacy ledger 收口，Task10 记录出口复核。

## 摘要

S4 的 T2 自然输入场景新增 2 个并均通过 oracle/modern 差分：

| 场景 | 结果（3 runs） | 关键证据 |
|---|---|---|
| `s4-item-pickup` | **pass (match)** | 自然路线在 f2028 触碰 Maru Mari：`item_collected` `{total:1}`、`player.gear` 0→16、`item.history` `""`→`4e10`、PowerUp 槽 `4,152,104,1|255,0,0,0`→`255,152,104,1|255,0,0,0`（清槽只清 type，保留 y/x/hi）、`player.energy_tanks` 0、`player.health` 768 |
| `s4-drop-pickup` | **pass (match)** | 自然跳跃射击击杀 room19 Crawler 后掉落 Pickup（f1237），f1311 向右触碰：`player.health` 768→848（语义 +50，合同值按 4 位 BCD 原始字节增 0x50=80）、敌方 slot1 清槽、`player.missiles`/`player.max_missiles` 保持 0、`item.history` 空、无 `item_collected` 事件 |
| `s4-red-door` | **T2 缺口（未伪造）** | 没有可用自然输入路线；T1 movie/trace 证据不成立（见 §2.1）。红/十发门规则由 Task4 单元/集成测试覆盖（`v-stage4-task4` pass） |

- `s4-item-pickup` 输入取自 `cases/case-morphball-probe.txt` 的自然路线（无 fixture），缩为 `cases/s4-item-pickup.txt`；`s4-drop-pickup` 由 `cases/s3-enemy-death-drop.txt` 的自然击杀延伸触碰输入 `cases/s4-drop-pickup.txt`。两个场景均无 `provisions`、无 fixture。
- 本轮发现并修复了 **S1/S2 投影缺口**：玩家横向 8px 查撞在 `x` 环绕 256 且横向滚屏时未读取另一名表页的实心瓦，导致自然路线在 f999 穿左墙（见 §3）。修复使 `s4-item-pickup` 的 oracle/modern 路径在 f2028 完全一致。
- 验收仍按新范式（m41866）：不以逐帧强一致为最终判据；本文件如实登记 T2 缺口与时序边界，不把单元测试覆盖写成 T2 通过。

## 1. 场景定义与原始输入

### 1.1 `s4-item-pickup`

- 文件：`cases/s4-item-pickup.txt`（自然 `scenario_case`，frames 1..2028，无 provisions/fixtures）。
- 场景：`data/contract/scenarios.json` 的 `s4-item-pickup`，T2/fidelity，checkpoints `[1990, 2000, 2020, 2027, 2028]`，`observe_events=["item_collected"]`。
- 观察字段：`flow.mode`、`player.health/position_x/position_y/action/gear/energy_tanks`、`item.power_up_slots`、`item.history`、`world.area/room/map_x/map_y/scroll_x/scroll_y/scroll_direction`。
- 证据：f2028 双方状态一致，事件行含 `item_collected` `{"total":1}`；`item.history` 编码 `4e10` 对应 `map_x=2,map_y=14,type=4`（Maru Mari）。

### 1.2 `s4-drop-pickup`

- 文件：`cases/s4-drop-pickup.txt`（自然 route：START → 右行 → 1202 B 射击 → 1232..1236 A 跳跃射击 → 1300..1319 右移触碰；frames 1..1320，无 provisions/fixtures）。
- 场景：`data/contract/scenarios.json` 的 `s4-drop-pickup`，T2/fidelity，checkpoints `[1230,1240,1280,1300,1310,1311,1312,1320]`，`observe_events=[]`。
- 观察字段：`flow.mode`、`player.health/position_x/position_y/action/gear/missiles/max_missiles/energy_tanks`、`item.power_up_slots`、`item.history`、`world.area/room`、`enemy.slots` 与各敌池。
- 证据：f1237 掉落进入 Pickup 槽（`enemy.slots` slot1）；f1311 触碰后 `player.health` 768→848（`$0300→$0350`，语义 +50/显示 +5）、slot1 清空；`player.missiles=0`、`player.max_missiles=0` 不变；`item.history` 空，无 `item_collected` 事件。

## 2. T2 缺口与证据来源说明

### 2.1 `s4-red-door`：无自然输入，登记为 T2 缺口

计划原拟用 T1 any% movie slice 到首次导弹开红/十发门并穿门。本轮实查结果均不成立，故**不放伪造 case、不用 provisions/fixtures**：

- `cases/` 的 40 个病例中没有红门/十发门自然路线；`case-002-door-blue-interaction` 只覆盖蓝门，`case-mechanism-door-*` 依赖 fixture/provisions，不能作为无 provisions 证据。
- 静态房间数据（临时 `RoomState::load` 枚举，已清理）中 Brinstar 红门位于 room 10/26/39/43 等地图格，距起点 room 9（map 3,14）较远；导弹罐在 room 7（map 18,11），现有输入窗口无法无注入到达。
- 旧 `analysis/contract/t1-any-6725m/oracle.jsonl`（28690 帧，旧 mapping `d31c9fea…`）的 `item_collected`/`enemy_killed`/`ending_reached` 均为 0，`$6878/$6879/$687a/$6886` 全程 0，且 mode 多次 title↔game、2 次 player_died、area 始终 0、末尾 room=255；与当前输入流头部（`movies/eien86-6725M.inputlog` 头部写 source `metroid-anyp-3666.bk2`、frames 28690，而 provenance 写 28408）不一致，不能定位红门事件。
- 临时 movie 扫描（`lordtom-metroid-100p` 30000 帧、`metroid-anyp-3666` 3260 帧、`eien86-6725M` 12000 帧）在 modern 下没有红门/道具证据，且 modern 死亡流程在 health=0/exploding 后卡住（S5 缺口），不能作为自然路线依据；临时场景与生成物已删除。

红门/十发门行为（5/10 发导弹、弹种过滤、开门写历史一次、移除不重关、蓝门重关、历史已含跳过）由 Task4 的 `game-sim` 单元/集成测试与 `v-stage4-task4` 复核覆盖；**不是 T2 pass**。T2 由 S5 的 T1 全片/Boss 场景补齐。

### 2.2 其他跨切片 T2 缺口

- 能量罐/导弹罐拾取、十发门、蓝门重关延迟、红/十发门移除的完整自然 T2 路径，以及雕像/桥/Boss 击杀结算与 Boss 重生门：S4 以 `game-sim` 单元/集成测试覆盖；无自然 T2 路径的登记为 S4 已知边界，由 S5 补 T2/T1。
- 拾取触发的 `WaitTimer` 冻结见 §4。

## 3. 本轮修复的真实逻辑缺陷（S1/S2 投影缺口）

**现象**：`s4-item-pickup` 在 f998 双方同处 `world.map_x=2,map_y=14,scroll_x=148`、`player.position_x=4`；f999 oracle 被左墙挡住留在 x=4，modern 继续左移到 x=2，随后 x 回绕到 255/252、`scroll_x` 减到 140，整条自然路线分叉。

**证据**：

- 旧核心 `crates/game-core/src/samus/physics.rs:1492-1523`（`object_check_move_horizontal/left`）在查撞点横向环绕 256 且横向滚屏（`scroll_dir & 2 != 0`）时翻转 `hi` 读取另一名表页；`MoveSamusLeft` 在 `x-rx & 7 == 0` 用 `dist=rx+8` 查撞，失败即拒绝移动并写 `SAMUS_DOOR_DATA=0`。
- 新内核 `crates/game-sim/src/player.rs` 原 `try_move_left` 只对当前 `RoomLayout` 调 `check_move_horizontal_door`，未跨页，导致在 x=4 读到当前页可走而穿墙。

**修复**：

- `crates/game-sim/src/player.rs` 增加 `RoomCollision { layout, other_layout }`；新增 `pub fn tick_with_other_layout(&mut self, intent: &InputIntent, layout: &RoomLayout, other_layout: Option<&RoomLayout>) -> PlayerTick`；内部横向查撞 `check_move_horizontal_door(x, dist, wrapped, room)` 在环绕且横向滚屏时取 `other_layout`；`try_move_left/right` 计算 `overflowing_sub(HALF_WIDTH+8)`/`overflowing_add(HALF_WIDTH)` 的环绕位。
- `crates/game-sim/src/sim.rs` 玩家 tick 改调 `player.tick_with_other_layout(&intent, &self.room.layout, self.room.other_layout.as_ref())`。
- 新增单测 `horizontal_wrap_collision_checks_other_page_layout`（active 可走、other 页 col31 行 23..25 实心，x=4/y=192/dir=Left/scroll=148 留在 x=4）。
- 验证：修复前 compare 在 f999 后 `position_x/scroll_x` 分叉；修复后 f2000–f2028 双方状态一致、f2028 拾取与事件一致，`s4-item-pickup: pass (match)`；`cargo test -p game-sim --lib` 全绿（含新增单测）。

**影响与边界**：这是 S1/S2 玩家碰撞/卷屏投影的遗漏修正，改变了原行为但向旧 asm/旧 oracle 对齐；需在 S1/S2 规格中以日期更正登记本边界修复（本 Task 只改代码与证据，不改旧核心）。旧场景回归见 §5。

## 4. 已知偏差与时序边界（不阻断 Task8 T2）

- **拾取后冻结（WaitTimer 240 帧）**：f2028 拾取事件与状态双方一致；f2029 起 oracle 保持 `position_y=137/action=jumping` 冻结，modern 继续下落（f2040 y=137 vs 145）。旧核心 `crates/game-core/src/frame/tick.rs:720-735` 读 `PowerUpDelayFlag($0109)` 后设 `Timer3=$18`（24×10=240 帧）、`NextRoutine=3`、`MainRoutine=WaitTimer`；`WaitTimer 07:C494` 在 Timer3!=0 时冻结世界，`UpdateTimer` 每 10 帧减一。S4 当前 `crates/game-sim/src/sim.rs` 相位⑱仅 `consume_power_up_delay()` 立即清零，未建模冻结。按计划「到首次道具拾取为止」，`s4-item-pickup` 截到 f2028，事件/授予/历史均在截点前验证；冻结是 S5 时序边界（T2/时序，不宣称已实现），S5 需实现 `WaitTimer` 并保留 FrameCount/RNG 语义后用更长场景覆盖。
- **S3 RNG 相位既有偏差对 drop 场景的影响**：S3 `death-drop` 已知在 f1231 因主循环 RNG 相位差致掉落类型不同。本轮 `s4-drop-pickup` 选择跳跃射击在 f1237 击杀，使 oracle（RNG 索引 4）与 modern（索引 6）都取到 `PickupTypeTable=129`（小能量），奖励类型与 f1311 触碰结果一致；这不是修复 RNG 相位，只是场景选择使掉落类型对齐。能量+0x0050 便于验证 BCD/上限，且不写历史/不发事件。
- `s4-item-pickup` 原计划来源写 T1 any% movie slice，本轮因 §2.1 的 T1 证据不一致改用自然 `scenario_case` 路线（`case-morphball-probe` 的真实输入）；仍是自然输入、无 provisions/fixtures，但需在 spec/plan 记录该来源偏差，避免把 T1 旧 trace 当作证据。

## 5. 旧场景回归与验证读数

> 本节读数由 Task8 工作树实跑并附命令；后续 Task9 汇总全切片读数。

- `cargo test --workspace`：**2020 passed / 0 failed / 1 ignored**（日志 `/tmp/s4_task8_cargo.log`）；`rust_test_count` 基线 2019→2020（原因：跨页查撞修复新增 `horizontal_wrap_collision_checks_other_page_layout` 单测；无回退）。
- `pytest tools/tests/test_contract_*.py -q`：**128 passed**。
- `python3 tools/contract/run.py check`：`35 字段 / 15 事件 / 31 场景 / 0 容差`，`mapping_version=c966da26fe3d748be5ad7d3f3d65838f30b9117495ef7bd9d5d7624cc916696c`（S4 新增 2 场景；旧 29 场景仍存在）。
- S4 T2：`s4-item-pickup`、`s4-drop-pickup` 各 `pass (match)`（`run.py run s4-item-pickup s4-drop-pickup --kernel modern --runs 3 --skip-oracle` 3/3）。
- 旧 29 oracle 重采：`run.py capture-oracle <id>` 29/29 成功（旧文件备份 `/tmp/oracles-before-task8/<id>.jsonl`）；逐行 JSON 对比（忽略 header `mapping_version`）结果为 **29/29 OK**，旧字段/事件 body 与新 mapping 重采结果完全一致。
- 旧 17 个 modern T2 回归（13 个 S1/S2 + 4 个 S3）：结果见 §5.1；12 个 legacy-only 场景 modern 不支持（`flow.title_routine` 等）不作为 modern 回归要求。
- `python3 gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1（待最终文档提交前复跑记录）；`architecture-boundary` strict_hits=0。
- T2 采样的 reproduction 命令（本地运行，`analysis/` 不入库）：
  ```bash
  python3 tools/contract/run.py capture-oracle s4-item-pickup
  python3 tools/contract/run.py capture-impl s4-item-pickup --kernel modern
  python3 tools/contract/run.py compare --scenario s4-item-pickup \
    --oracle analysis/contract/s4-item-pickup/oracle.jsonl \
    --impl analysis/contract/s4-item-pickup/impl.jsonl \
    --report analysis/contract/s4-item-pickup/report.json
  # 同样运行 s4-drop-pickup；report 结果均为 pass (match)
  ```
  3-run 复跑：`python3 tools/contract/run.py run s4-item-pickup s4-drop-pickup --kernel modern --runs 3 --skip-oracle`。

### 5.1 旧 17 个 modern T2 回归

运行命令（日志 `/tmp/s4_task8_old17.log`）：

```bash
for id in s1-title-start s1-walk s1-jump s1-shoot \
  s2-s1-actions s2-s1-aim s2-s1-beam s2-s1-bombs s2-s1-guard s2-s1-missile \
  s2-s2-scroll s2-s2-room-load s2-s2-door \
  s3-enemy-activate-kill s3-enemy-death-drop s3-enemy-touch-damage s3-skree-mellow; do
  python3 tools/contract/run.py run "$id" --kernel modern --runs 3 --skip-oracle
done
```

- S1 4 个：`s1-title-start`、`s1-walk`、`s1-jump`、`s1-shoot` **pass (match)**。
- S2 9 个：`s2-s1-actions/aim/beam/bombs/guard/missile`、`s2-s2-scroll/room-load/door` **pass (match)**。
- S3 4 个：`s3-enemy-activate-kill`、`s3-skree-mellow` **pass (match)**；`s3-enemy-death-drop`（f1231 `enemy.slots` 掉落 RNG 相位）、`s3-enemy-touch-damage`（f1400 `enemy.slots` 门装载窗/slots）**fail (diverge)**，与 S3 既有两项时序偏差完全一致，无新增分歧。
- 合计 15 pass + 2 既有已知时序偏差；13 个 S1/S2 T2 无回归。其余 12 个 legacy-only 场景 modern 不支持（既有口径），不在 modern T2 回归范围。

## 6. 证据锚

- 拾取奖励/能量：`crates/game-core/src/pickup/spawn.rs`（task4/5/8 单元测试对照）；`07:F483 UpdateEnemy_Pickup`；`AddHealth 07:CEF9`（`crates/game-core/src/samus/health_change.rs:116-140`）；S1 `docs/spec/stage2-slice1-player-weapons.md` 能量语义更正（0..9999、4 位 BCD）。
- 门：`docs/spec/items-equipment.md` §3.1、`doors-elevators.md`；旧 `areas_common.asm:1500-1570`（开门写历史+移除）、`SamusProjectileHitDoorOrStatue 07:81E`；新内核 `door.rs`、`weapons.rs`、`sim.rs` 的单元/集成测试。
- 跨页查撞：`crates/game-core/src/samus/physics.rs:1406-1437,1492-1523`；新 `crates/game-sim/src/player.rs` `RoomCollision`/`check_move_horizontal_door` 与 `horizontal_wrap_collision_checks_other_page_layout`。
- WaitTimer：`crates/game-core/src/frame/tick.rs:720-735,209`；`07:C494 WaitTimer`；S4 `docs/spec/stage4-slice4-items-progress.md` §10 已知时序边界。
- 场景证据：`cases/s4-item-pickup.txt`、`cases/s4-drop-pickup.txt`、`data/contract/scenarios.json`；`docs/spec/stage4-slice4-items-progress.md` §5–§6。
