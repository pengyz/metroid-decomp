# 阶段 2 S5（流程与叙事）T2 实测证据与缺口

> 日期：2026-12-20/21。本文件为 Task8 的场景实测与缺口记录；Task9 汇总全切片读数与 ledger 收口，Task10 记录出口复核。

## 摘要

S5 Task8 新增 3 个无 provisions 的自然输入 T2 场景，均通过 oracle/modern 差分：

| 场景 | 结果（3 runs） | 关键证据 |
|---|---|---|
| `s5-title-flow` | **pass (match)** | 自然开机→标题→START→新游戏；观察 `flow.mode/title_routine/ending_kind/at_ending` 与 `game_mode_changed`，`TitleRoutine` 启动序列与 f351 `game` 对齐 |
| `s5-password-flow` | **pass (match)** | 克隆 `case-password-justin` 自然输入（无 provisions）：f1207 恢复后观察 flow/player/item/`world.area`，f1400 稳定恢复态一致（`game_mode_changed` f1196） |
| `s5-gameover-password` | **pass (match)** | 自然死亡→`player_died` f3255→GameOver/密码显示→WaitForStart→START；按稳定阶段检查点 3255/3400/3699 比较 `flow.mode/title_routine/player.health` |

- 三个场景均无 `provisions`/`fixtures`，输入文件 `cases/s5-*.txt`。
- 既有 `password-justin` 重采后仍 fail(diverge)：首分歧 `room_entered` 事件（oracle 房间加载瞬态 f1203 room=2 / f1204 room=240 / f1205 room=255，modern 在 f1196 直接 room=255）；核心恢复态与 `game_mode_changed` f1196 已一致。该场景属 S2 旧 legacy 口径，`s5-password-flow` 用避开载房游标瞬态的字段/检查点覆盖 S5 语义。
- 全 34 场景回归：20 pass(match)、2 既有 S3 已知时序偏差、11 legacy-only（见 §2）、T1 capture_fail（S6 事件未实现，见 §3）。本轮仅更新契约测试中的场景计数断言（31→34）并新增 3 个 S5 场景断言，未改门禁/阈值/旧 oracle 证据。

## 1. 场景定义与原始输入

### 1.1 `s5-title-flow`

- 文件：`cases/s5-title-flow.txt`（frames 400，`snapshot none`，无 provisions）：`press 310 start`、`press 350 start`。
- 场景：`data/contract/scenarios.json`，T2/fidelity，checkpoints `[100,300,310,350,351,400]`，`observe_events=["game_mode_changed"]`，`observe_fields=["flow.mode","flow.title_routine","flow.ending_kind","flow.at_ending","player.position_x","player.position_y"]`。
- 结果：`s5-title-flow: pass (match)`（含 `run.py run ... --runs 3 --skip-oracle`）。

### 1.2 `s5-password-flow`

- 文件：`cases/s5-password-flow.txt`（frames 1400，`snapshot none`，无 provisions）：标题→SELECT 进 Continue 菜单→密码屏输入 `JUSTIN BAILEY`（24 槽）→f1188 START 提交；与 `cases/case-password-justin.txt` 输入序列一致。
- 场景：T2/fidelity，checkpoints `[1207,1400]`，`observe_events=["game_mode_changed"]`，观察 flow 4 字段、`player.health/position_x/position_y/gear/missiles/max_missiles/energy_tanks`、`item.history/power_up_slots`、`world.area`。
- 结果：`s5-password-flow: pass (match)`（3 runs）；不观察 `world.room` 的加载任务态。

### 1.3 `s5-gameover-password`

- 文件：`cases/s5-gameover-password.txt`（frames 4200，`snapshot none`，无 provisions）：START 起跑→Crawler 接触自然死亡（`player_died` f3255）→GameOver/密码显示（TitleRoutine 25/26）→f3600 START。
- 场景：T2/fidelity，checkpoints `[3255,3400,3699]`，`observe_events=["player_died"]`，`observe_fields=["flow.mode","flow.title_routine","player.health"]`。
- 结果：`s5-gameover-password: pass (match)`（3 runs）。

## 2. T2 缺口与既有偏差（不伪造、不弱化门禁）

### 2.1 密码/Title 旧场景的 room_entered 瞬态差

- `boot-title-start`、`input-conflict`、`jumpledge`、`leftwalk`、`password-justin`、`shoot-aim-down`、`shootprobe` 仍 fail(diverge)（首分歧 `room_entered`）：旧 oracle 的 `$005A RoomNumber` 是载房任务游标（目标房号→F0→F1/F2/F4→FF），modern `contract_room_number()` 只投影 `room_load_window.target_room` 或 255（中间游标帧明确不入 S2 契约比较，注释见 `crates/game-sim/src/sim.rs:500-511`）。因此事件帧序列出现中间值缺失（如 boot-title-start oracle f358/360/925/926/928/929/930 vs modern f351/925/927）。
- 这些场景为 legacy-only（旧 S2/S4 回归口径，不在 modern T2 范围）；`password-justin` 的 S5 语义由 `s5-password-flow` 覆盖。
- 未修改门禁/阈值/旧 oracle，也未给 modern 引入 `$005A` 瞬态伪模拟；如需对齐，须在 S2 契约单独裁定（本 Task 只登记）。

### 2.2 其他 legacy-only 场景与已知 S3 偏差

- `door-transition` fail state_mismatch f600 `flow.mode`：oracle title / modern game（旧 legacy-only 场景现代语义差；非 S5 回归）。
- `killenemy` fail(not_covered)（既有）；
- `elev-norf-room-load`、`elev-norfair-transition` modern capture_fail：`--kernel modern` 不支持 legacy 专用参数（`--poke/--start-*/--state-out/--shot-*/--wram-out/--audio-*/--lag-oracle/--room-draw-mode`）（既有 legacy-only）。
- `s3-enemy-death-drop` f1231 `enemy.slots` RNG 相位、`s3-enemy-touch-damage` f1400 `enemy.slots` 门装载窗：与 S3/S4 已知两项时序偏差完全一致，无新增分歧。

### 2.3 Boss/Tourian/Ending 全流程自然 T2 缺口

- 现有自然输入场景无法稳定走完 Boss 生成门→四 Boss→Tourian→MotherBrain→结局；本轮不新增伪造/provisions 场景，登记为 S5 T2 缺口。
- 对应行为由 Task4/5/6 的单元/集成测试覆盖（实现与独立 verifier 记录）：
  - Task4：Kraid/Ridley/Lint/Nail/Fireball AI、Boss 生成门、击杀结算、+75 上限（`v-stage5-task4` 两轮后 pass）。
  - Task5：Tourian 特殊项 Cannon/MotherBrain/Zebetite/RinkaSpawner、EndTimer、逃逸无敌、`$8F` 电梯 EndingRequest（`v-stage5-task5*` 修复后 pass；详见 Task5 计划/子 agent 记录）。
  - Task6：EndGame 七段、ChooseEnding（+2 优先/+3 漏查/≥4 JIB）、SamusAge、Restart 密码位回填 quirk（`v-stage5-task6b` 三轮后 pass）。
  - 全量 cargo 单测 2112（S5 Task7 后）/当前 2112 通过，包含上述覆盖。

### 2.4 死亡动画时序差（`s5-gameover-password` 稳定检查点依据）

- oracle `player.action` 实测：Dead f3255–3302（48 帧）、Exploding f3303–3376（73 帧）；modern Task3 使用 Dead 25/Exploding 40（spec R5.5）。`game_mode_changed` 为 oracle f3378 vs modern f3362（**早 16 帧**），modern 与 legacy 旧 oracle 也存在 3~4 帧差（既有）。
- 差异来源不能全部归到动画帧长：动作总长 oracle 121 帧 vs modern 65 帧，差 56 帧，但模式切换仅早 16 帧；modern 后续路径（Exploding→WaitTimer/PrepareGameOver 等）相对吸收了部分差值，后续相位差仍然存在：`flow.title_routine` 变为 26 的帧 oracle f3551 vs modern f3522（**早 29 帧**）；START 后 game 进入帧 oracle f3605 vs modern f3608（晚 3 帧）。文档如实记录，不将这些帧差归为单一原因。
- 按 m41866 验收范式（冻结硬件驱动拟合、不追求逐帧强一致），`s5-gameover-password` 仅以稳定阶段检查点 3255/3400/3699 比较 `flow.mode/title_routine/player.health` 与 `player_died` 事件，不声明逐帧等价；差异在 scenarios.json notes 与本文件登记。
- 旧 asm 锚：`SetSamusExplode` 清 ObjectCounter、`cmp #$19`→Dead2、animDelay=$28；新内核 `crates/game-sim/src/player.rs` DEATH_DEAD_FRAMES=25 / DEATH_EXPLODING_FRAMES=40。

## 3. T1 any% 重采与不达结局

- 命令：`python3 tools/contract/run.py capture-oracle t1-any-6725m`；首次瞬态 FCEUX rc=1（raw 只写约 3032 帧），重试成功 28690 帧（`analysis/contract/t1-any-6725m/oracle.jsonl`），mapping_version 为新 `16185985…`。
- oracle 事件统计：`game_mode_changed:5, area_changed:1, room_entered:47, player_shot:42, sfx_triggered:238, player_died:2, player_jumped:1`；**`ending_reached=0`、`item_collected=0`、`enemy_killed=0`、`password_submitted=0`**；末帧 f28690 `flow.mode=game, player.health=768, player.position_x=4, flow.ending_kind=0`。
- movie provenance：`movies/eien86-6725M.inputlog`，source `metroid-anyp-3666.bk2`/NesHawk/board SxROM/frames 28690；该输入不是到结局的完整通关录像。
- modern capture T1：失败 `--kernel modern 不支持观察事件 "sfx_triggered"`（SFX 事件属 S6 音频，未实现），这是跨切片预期缺口，不是回归。
- 结论：T1 any% 到结局仍为阶段 2 整体出口缺口（如实登记，不改门禁/阈值/旧 trace，不伪造 ending）；需 S6 音频与完整通关录像/TAS 后续补齐。

## 4. 旧 31 场景回归与契约读数

- `python3 tools/contract/run.py check`：`40 字段 / 15 事件 / 34 场景 / 0 容差`，mapping `16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d`（日志 `/tmp/s5_task8_runcheck.log`）。
- 全 34 场景 oracle 在 mapping 更新后重采（旧 31 + 3 个 S5 新场景；本地 analysis/ 不入库）；modern 全场景回归日志 `/tmp/s5_task8_regression.log`：
  - **20 pass(match)**：S1 4（s1-title-start/walk/jump/shoot）、S2 9（s2-s1-* 6 + s2-s2-* 3）、S3 2（s3-enemy-activate-kill/s3-skree-mellow）、S4 2（s4-item-pickup/s4-drop-pickup）、S5 3。
  - **2 既有 S3 偏差**：`s3-enemy-death-drop` f1231、`s3-enemy-touch-damage` f1400。
  - **11 legacy-only**：7 个 room_entered 瞬态（§2.1）、1 个 door-transition flow.mode、1 个 killenemy not_covered、2 个 elevator legacy 参数 capture_fail（§2.2）。
  - **T1 1 个**：capture_fail sfx_triggered（§3）。
- 新增 S5 场景 3-run：`s5-title-flow`、`s5-password-flow`、`s5-gameover-password` 均 pass(match)（`/tmp/s5_task8_runs3.log`）。

## 5. 验证命令与读数

| 检查 | 命令 | 读数 | 日志 |
|---|---|---|---|
| Rust 全量 | `RUSTFLAGS="-C linker=clang" cargo test --workspace --locked` | **2112 passed / 0 failed / 1 ignored** | `/tmp/s5_task8_cargo.log` |
| 契约 Python | `/home/peng/.vtf_tox_venvs/py310/bin/pytest tools/tests/test_contract_*.py -q` | **130 passed** | `/tmp/s5_task8_pytest.log` |
| 契约清单 | `python3 tools/contract/run.py check` | 40 字段 / 15 事件 / 34 场景 / 0 容差；mapping `16185985…` | `/tmp/s5_task8_runcheck.log` |
| 总闸 | `python3 gates/cli.py check` | PASS=26 FAIL=0 SKIP=3 TOLERATED=1；strict_hits=0；rust-tests 2112/2112 | `/tmp/s5_task8_check.log` |
| L4 smoke | `PATH="/home/peng/.vtf_tox_venvs/py310/bin:$PATH" RUSTFLAGS="-C linker=clang" python3 gates/cli.py l4` | **PASS：172 格（match21 / diff151 / blocked0）**；FCEUX-wine/gen4 judge cells172 | `/tmp/s5_task8_l4.log` |
| 全量门禁 | 同上 `python3 gates/cli.py all` | **EXIT=1**，`SELFTEST: 172/173`；唯一失败为既有 T1⑥（14 案 0xCB96 账外 + 0xCBAC 计数陈旧），非本切片引入 | `/tmp/s5_task8_all.log`、`/tmp/s5_task8_all.exit` |

> 环境注：默认 `python3` 无 numpy/pytest；L4/all 与 pytest 使用 `/home/peng/.vtf_tox_venvs/py310/bin/python`（numpy/PIL/pytest 可用），Rust 使用 `RUSTFLAGS="-C linker=clang"`（系统 cc 链接不可用）。

## 6. 证据锚

- 场景：`cases/s5-title-flow.txt`、`cases/s5-password-flow.txt`、`cases/s5-gameover-password.txt`、`data/contract/scenarios.json`；契约 40/15/34 由 `tools/tests/test_contract_{inputs,manifests}.py` 锁定。
- Title/密码/GameOver/Ending 语义：`docs/spec/stage5-slice5-flow-narrative.md` §R5.2/R5.5/R5.6、`crates/game-sim/src/{flow.rs,password.rs,sim.rs,ending.rs}`。
- room 瞬态：`refs/m1disasm/SRC/constants_ram.asm:589`（RoomNumber $5A）、`prg7_engine.asm:8082,8675,8687`；modern 投影注释 `crates/game-sim/src/sim.rs:500-511`；S2 既有契约口径。
- T1：`movies/eien86-6725M.inputlog` provenance、`tools/contract/run.py capture-oracle t1-any-6725m` 新 oracle、`analysis/contract/t1-any-6725m/oracle.jsonl` 事件/末帧。
- 死亡动画：旧 `SetSamusExplode`/`SamusDead2`（`refs/m1disasm/SRC/prg7_engine.asm`）与新 `crates/game-sim/src/player.rs` 常量；`docs/spec/stage5-slice5-flow-narrative.md` R5.5 更正见 Task9。

## 7. Task9 收口

> 见 Task9 提交（待填）。
