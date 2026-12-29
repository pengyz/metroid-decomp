# 分段验证覆盖矩阵落地计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在既有 `place-room-21-slice` / `place-room-43-slice` 竖切之上，补齐放置机制缺口（`door_entry_status`、`area` 跨区语义），并把「分段验证」扩展成覆盖矩阵：同一份 case 文件驱动 FCEUX 2.2.3 与 Rust modern 两端，对 过门/滚屏、**换房门行为异常用例确认**、**可交互物体行为确认（导弹开红门及开门后状态、雕像交互、最终路径能否正常打开）**、能力与使用、导弹、能量罐/道具拾取、**地形伤害（岩浆等）与重力服/高跳效果**、敌人击杀/接触伤害、**全部敌人 AI 行为**（按区枚举敌人类型 → 找到有该怪物的房间 → 放置后看行为/渲染确认）、Boss（Kraid 先行）、电梯换区、标题/密码/Game Over 屏 逐项做**逐帧行为对拍**（`frame_compare`）与**逐帧渲染对拍**（`shot_range` + `render_compare.py`），并修复用户报告的**连续 y 轴（反复纵向）跳跃 bug**；结果（match / known-gap）登记到新文档 `docs/findings/placement-coverage-matrix.md`。

**Architecture:** 沿用四端同步的 provision 管线：场景 JSON（`data/contract/scenarios.json`）→ Python 校验（`tools/contract/schema.py`）→ Rust 解析（`crates/game-contract/src/manifest.rs`）→ FCEUX 夹具生成（`tools/contract/oracle_driver.py`）+ modern 语义应用（`crates/game-contract/src/observer.rs` → `crates/game-rules-nes`）。比较端：`tools/contract/compare.py`（checkpoint + `frame_compare` 逐帧字段 + events）、`tools/contract/render_compare.py`（逐帧 RGB 像素对拍）。运行端：`tools/contract/run.py run <id> --kernel modern --build dev --contract-shots <dir>`。

**Tech Stack:** Rust workspace（game-rules-nes / game-contract / game-oracle / game-render-nes / game-render / game-app / game-data / game-domain）、Python 3.10（tools/contract，pytest）、FCEUX 2.2.3 + wine + Lua、cargo。

**Spec:**
- 用户需求：m11939（分段验证：技术放置角色到任意地图位置 → 录操作 → 人确认 → 覆盖主要功能；最好 FCEUX 与 Rust 用同一套机制对拍，否则人判定）、m13764（基于该 placement 语义的帧对拍，验证关键功能的**行为与渲染**正确性）、m14309（跨区域放置需正确执行区域切换语义，正常由电梯处理函数完成）、m14536（换无此类敌人的房间并截图）、m15175（**方案还需补充所有敌人 AI 行为确认：找到有该怪物的房间看一眼；还有连续 y 轴跳跃这块当前有 bug**）、m15199（**换房时门的行为异常，需要用例确认；可交互物体行为确认，比如导弹开红门，开过后是否仍然是红门；雕像交互和最终路径能否正常打开**）、m15216（**还有一些地形伤害，岩浆，重力服效果，高跳效果等等**）。
- 现行文档：`docs/spec/presentation-contract.md` §5.1（场景字段）、§5.3（容差）、§7（报告/分类）；`docs/findings/placement-provision-known-gaps.md`（已知差 1–5）；`docs/spec/acceptance-paradigm.md`（验收范式与 Tier1 定位）。

## Global Constraints

- 不改判定阈值 / 视觉白名单 / `tolerance_ids`；已知差异只登记 known-gap 或显式 `frame_compare.shift`（不默认放宽，且必须写进 `notes` 与 `placement-provision-known-gaps.md`）。
- 不改载入窗机长度 / 末冻拍语义（BUG-093 族 1 拍相位为已登记 known-gap）。
- D4 引擎保真、只登记 bug-ledger 不修；通关/演示验收走无 bug 路线（m11771）。
- 逻辑层 `crates/*/src/` 禁 `std::env::var*` 诊断钩子（门禁 no-env-hooks）；诊断走启动参数/独立测试。
- 小步 commit（一逻辑变更一 commit）、不 push、commit message 含 Evidence / Confidence。
- 每个 commit 前跑 `cargo test --workspace --locked` 与 `python3 gates/cli.py check`；测试数变化先 `python3 gates/cli.py baseline update --metric rust_test_count --value <n> --reason ...` 再**单独** commit baseline。
- 任何步骤完成后由**独立 verifier 子 agent**只读对抗复核，verdict=pass 才算完成。
- FCEUX 夹具语义必须有原版 ASM 证据（地址/行号写进注释与 commit Evidence）；`rom/`、`refs/` 只读。
- 临时 example / 探针（`crates/game-rules-nes/examples/`、`/tmp/*`）不提交；`git status` 必须干净后才可继续下一步。
- Python 测试用 `/home/peng/.pyenv/versions/3.10.14/bin/python3 -m pytest`；`python3 tools/contract/run.py ...` 本身不依赖 pytest。
- 现有两个场景 `place-room-21-slice` / `place-room-43-slice` 必须保持 `pass (match)`（run.py 输出）与渲染 121/121 一致（43）或已登记 known-gap（21）。

## 覆盖矩阵（目标状态）

| ID | 机制 | 场景（新建/扩展） | 行为 | 渲染 |
|---|---|---|---|---|
| M1 | 放置+移动/跳跃/射击 | 既有 `place-room-21-slice`、`place-room-43-slice` | 21 有 1 拍相位 known-gap；43 match | 21 有已知差 5；43 121/121 一致 |
| M2 | 敌人击杀 / 接触伤害 / 掉落 | 新 `place-room-21-enemy-slice` | 新增，按 Task 3 结论 | 新窗口 |
| M3 | 能力（Morph/Bomb/High Jump/Beam） | 新 `place-room-21-abilities-slice` | 新增 | 新窗口 |
| M4 | 导弹（切换/发射/消耗） | 新 `place-room-21-missile-slice` | 新增 | 新窗口 |
| M5 | 能量罐/道具拾取 | 新 `place-room-21-pickup-slice`（或复用 `s4-item-pickup`） | 新增 | 新窗口 |
| M6 | 过门 / 换房滚屏 | 复用 `s2-s2-door`、`s2-s2-room-load`、`s2-s2-scroll`（补 frame_compare/shot_range）或新 placement 场景 | 新增 | 新窗口 |
| M7 | 电梯换区 | 新 `place-room-elevator-slice`（真实电梯房 + hold down） | 新增 | 新窗口 |
| M8 | Boss（Kraid 先行） | 新 `place-room-kraid-slice` | 新增 | 新窗口 |
| M9 | 标题 / 密码 / Game Over 屏渲染 | 复用 `s5-*`（补 shot_range + render_compare） | 既有 | 新增 |
| M10 | 结局 / credits 屏 | 需状态注入（既有 `--start-preset` 无结局入口）——**本轮只登记为后续** | 后续 | 后续 |
| P1 | `door_entry_status` provision | Task 1 | 新增能力 | — |
| P2 | `area` provision（跨区放置） | Task 2 | 新增能力 | — |
| M11 | **全部敌人 AI 行为**：按区枚举 `EnemyAi` 全部类型（Brinstar 16 项含 Kraid/KraidLint/KraidNail/Null——注意 Brinstar 8-0A 是 Kraid 家族崩溃桩，真 Kraid 家族在 area2 8-0A、Norfair 16 项含 Swooper/RipperII/Squeept/Multiviola/Dragon/Polyp、Tourian 含 Metroid/TourianSpecial/Rinka、Kraid、Ridley 含 Ridley/Fireball）→ 每个可到达类型找一间有该怪物的房间（含 RinkaSpawner/Boss spawn 源）→ 放置+录操作 → 行为帧对拍 + 渲染确认（移动/攻击/受击/死亡/掉落/刷出） | Task 8 | 逐类型 | 逐类型 |
| M12 | **连续 y 轴跳跃 bug**（用户 m15175；含 m08623 跳跃轨迹奇怪/特定位置卡墙） | 新 `place-room-21-vjump-slice`（+ 必要时 `place-room-*` 竖向房间） | 复现 → 原版对照 → 定位层 → 修复 → 测试 → 帧对拍 | 同窗口 |
| M13 | **换房时门行为异常用例确认**（用户 m15199；联动 Task 5/M6） | 新/扩 `place-room-door-*` 场景（左/右/上/下四方向门、门开/关闭/红门/蓝门、换房 pan 期间与 pan 后门状态） | 逐帧观察 `world.door_entry_status`/`door_scroll_status`/`enemies` + `doors` 画面（门槽逐项状态无 `world.doors` 观测字段；要比较须四端新增）+ FCEUX 对照 | 同窗口 |
| M14 | **可交互物体行为确认**（用户 m15199）：导弹开红门及**开过后是否仍为红门**（状态/渲染）、蓝门普通开、雕像交互（Kraid/Ridley 雕像击中降下/升起、桥生成、最终通往 Tourian 路径能否正常打开） | 新 `place-room-red-door-slice`、`place-room-statue-slice`、`place-room-tourian-route-slice` | 放置+导弹/普通攻击输入 → 逐帧比开门/雕像状态/桥/路径（`world.kraid_status`/`ridley_status`/`bridge_spawned`/`item.history`/`enemy.slots`）；门槽逐项状态用 `render_compare` 门画面（要状态比较须四端新增 `world.doors`） | 同窗口 |
| M15 | **地形伤害/岩浆/重力服/高跳效果**（用户 m15216；联动 M3 能力）：岩浆检测（`IsSamusInLava 07:E25D`/`LavaAndMoveCheck 07:E269`/`SamusInLava=$64`，竖滚判定）、岩浆伤害与 Varia 减伤（无 Varia 每 8 帧两次 vs 有 Varia）、岩浆内跳跃规则、高跳（NES `SetSamusJump 07:CFC3` 无 High Jump `#$18`=24 / 有 `#$12`=18；`HIGH_JUMP_GRAVITY: i8 = 18` 是 Rust 常量）、普通跳跃对照；其他地形伤害（若原版存在） | 新 `place-room-lava-slice`（area1 Norfair 岩浆房，查房/站位）、`place-room-highjump-slice`（`gear` 置 HIGH_JUMP 位 + 跳跃对照）、`place-room-varia-slice`（有/无 Varia 对照岩浆房） | 放置后逐帧比 `player.health/position_y/action/velocity_y/jump_displacement`（需四端补观测字段，NES 地址：`$0064` SamusInLava、`$030F` SamusJumpDsplcmnt、`$0308` Samus.speedY）+ FCEUX raw；渲染逐帧 | 同窗口 |

## Review Focus

- 每个 provision 的四端同步（schema / manifest / observer / oracle_driver）是否一致、范围是否一致、是否破坏既有场景与既有测试。
- FCEUX 夹具写是否忠实于原版 ASM；`area` 路径的电梯语义证据是否满足 A/B 级；是否触碰红线（不改载入窗长度/末冻拍、不改阈值/白名单、不加 env 钩子、不 push）。
- `frame_compare` 窗口选择是否掩盖差异（不能把已知差当「通过」；必须显式 shift 或登记 known-gap）。
- 任务粒度是否可独立实现/测试/提交；覆盖矩阵是否漏掉用户点名的机制（过门、击杀 Boss、拿能力/使用能力、导弹、能量罐、**所有敌人 AI 行为确认**、**连续 y 轴跳跃 bug**）。
- Task 8 的全敌人清单是否来自 `crates/game-data/src/enemy/routing.rs` 的机械枚举（不凭印象漏项）；每个敌人类型的「找房间」是否来自 `game-data` 房间解析（`enemies`/`pipe_bug_holes`/`special_spawns`，且有该怪的房间由脚本导出证据）；未找到房间/不可达/Remove/Rts95Cb/NullPointer 类型是否显式登记为缺口。
- Task 9 的连续 y 轴跳跃 bug 是否先过 D4 门（移植 bug→修；原版 quirk→登记 `docs/bug-ledger.md`+known-gap 不修），是否先用 FCEUX 逐帧对照定位到层（player 跳跃物理/碰撞/滚动/敌人伤害），修复是否有 ASM 证据 + 回归测试（不放宽阈值、不登记假 known-gap）。
- Task 10/11 是否覆盖用户 m15199 点名的换房门异常、导弹开红门「开过后是否仍是红门」的可视/状态一致性（门槽 `door_type`/渲染图像/再次交互）、雕像交互降下/升起与最终路径（Kraid/Ridley 雕像 → Tourian 桥/通道）能正常打开；是否与既有 `s2-s2-door` 与 `door.rs/scene.rs` 门渲染实现核对、有 ASM 证据与用例；**门槽观测字段 `world.doors` 目前不存在**——若要比较门槽状态必须四端新增，否则只用 render_compare+现有字段，不得在场景 JSON 里写不存在的字段。
- Task 12 是否覆盖用户 m15216 的地形伤害/岩浆/重力服/高跳效果：`crates/game-rules-nes` 玩家侧当前**缺** `IsSamusInLava`/`LavaAndMoveCheck` 等价实现（须新移植，非「若缺」）、`player.rs` 现有 `HIGH_JUMP_GRAVITY=18` 与 Varia 半伤是否需实测对照、岩浆房/站位从 `game-data` 扫描取得、新增观测字段四端同步；是否与 M12 跳跃、M3 能力场景重叠/复用；差异按层修或登记；实现/观测/验证分 commit。

---

## Task 0: 收尾 verifier-3 的 P2 与校验一致性

**Files（Task 0）:**
- Modify: `docs/findings/placement-provision-known-gaps.md`
- Modify: `data/contract/scenarios.json`（place-room-21-slice 与 place-room-43-slice 的 `notes`）
- Modify: `tools/contract/schema.py:466-479`（`shot_range` 按本地帧 `1..=frames` 校验，与 `_effective_frame_range` 的调度帧语义区分并写注释/错误文案一致）
- Test: `tools/tests/test_contract_schema.py`（`movie_slice` 且 `start_frame != 1` 的 `shot_range` 单测）
- Test: `crates/game-contract/src/manifest.rs`（`shot_range` 域校验单测；manifest 现为 `1..=frames` 正确语义，不改成调度帧）
- Modify: `crates/game-contract/src/observer.rs:650-661`（`apply_provisions` 注释补 known-gap 指针）
- Modify: `tools/contract/render_compare.py`
- Test: `tools/tests/test_contract_render_compare.py`
- Modify: `crates/game-render-nes/src/scene.rs`（补 Ridley 102/竖向房间渲染测试，可选）
- Modify: `crates/game-rules-nes/src/collision.rs`（补 mellow/door/projectile 分支的 Begin 态回归测试，可选）

**Step（Task 0）:**
- [ ] `docs/findings/placement-provision-known-gaps.md` 修口径（verifier-3 P2，以 raw 为准）：已知差 1 明确 NES 802–804 也执行了 `UpdateWorld`、804 是 SetupRoom 完成拍（ScrollX=4，单次滚动）、**805 才是首个完整 +2 世界 tick**，现代 806 是首个正常 tick ⇒ 宣言「滞后 1 拍」必须基于 805→806，不得写「804 载房+世界 tick、806 后 2px/帧」；`enemy.slots` 3 槽证据（800–949 一致）标注为独立探针/手工证据（当前场景不观测 `enemy.slots`）或恢复可复现观测；已知差 5 按实测更新（room21 960–1080 差 121/121 帧、diff 59–224px、其中 16 帧从 y=21 起覆盖 HUD 周期区域、其余为小敌人精灵，f964 能量数字 367/368 只是其中一例）。
- [ ] `data/contract/scenarios.json` 两个 `place-room-*` 的 `notes` 同步为上述时序与渲染说明。
- [ ] `shot_range` 语义统一为**本地帧 1-based**（`crates/game-contract/src/manifest.rs:370` 注释、`:560` `frames=end_frame-start_frame+1`、`:629` 校验 `1..=frames` 已如此；不要改成 `start_frame..=end_frame`）。改 `tools/contract/schema.py:466-479`：按本地帧 `1..=frames`（`end_frame-start_frame+1`）校验，与 `_effective_frame_range` 的调度帧语义区分并写注释/错误文案一致；补 `movie_slice` 且 `start_frame != 1` 的 `shot_range` 单测（调度帧与本地帧不同时不能误拒/误放）。若最终选择「shot_range 用调度帧」，须同步改 oracle_driver/observer/manifest 消费端并写清，不能只改一侧。
- [ ] `render_compare.py`：`compare_range` 校验 `1 <= from_frame <= to_frame`（错误信息）；未登记颜色分支注释与实现一致（实现抛 ValueError）；`tools/tests/test_contract_render_compare.py` 补 反向区间 / 未知颜色 / 缺帧 的测试。
- [ ] 验证：`cargo test -p game-contract --locked`；`/home/peng/.pyenv/versions/3.10.14/bin/python3 -m pytest tools/tests/test_contract_render_compare.py tools/tests/test_contract_schema.py -q`；`python3 tools/contract/run.py check`。
- [ ] commit：`docs(contract): 放置已知差口径修正与渲染对比校验一致性（verifier-3 P2）`（不混代码/文档外的逻辑改动）。

## Task 1: `door_entry_status` provision

**Files（Task 1）:**
- Modify: `tools/contract/schema.py`（`PROVISION_NAMES` 加 `"door_entry_status": (0, 5)`，不加入 PLACEMENT_PROVISIONS）
- Test: `tools/tests/test_contract_schema.py`
- Modify: `crates/game-contract/src/manifest.rs`（允许名 + 范围 + 错误列表）
- Test: `crates/game-contract/src/manifest.rs` 内嵌测试
- Modify: `tools/contract/oracle_driver.py`（`_PROVISION_ADDRS` 加 `"door_entry_status": (0x0056,)`、`_ALL_PROVISION_NAMES`、`provision_fixtures` 通用循环）
- Test: `tools/tests/test_contract_oracle_driver.py`
- Modify: `crates/game-contract/src/observer.rs`（`apply_provisions` match 分支）
- Modify: `crates/game-rules-nes/src/sim.rs`（新增 `pub fn set_door_entry_status(&mut self, entry_status: u8)`，调 `self.doors.set_entry_status(entry_status)`；注释引 `$0056`/`room_sweep.py`）
- Test: `crates/game-rules-nes/src/sim.rs` 内嵌测试

**Interfaces:**
- `Sim::set_door_entry_status(&mut self, entry_status: u8)`；`Sim::door_entry_status()`（既有 getter，observer `world.door_entry_status` 用它）。
- `observer.rs` 的非放置 provision 循环当前先 `let Some(player) = sim.player_mut()` 才能 match；`door_entry_status` 不依赖玩家，需要在该借用/分支前处理（或调整 match 结构），避免 borrow 冲突。
- FCEUX 夹具：`provision_fixtures` 对 `door_entry_status` 发 `(raw_frame, 0x0056, value)`；该 provision 不与 placement 组同帧约束，允许任意帧（room 组同帧写 `$0056=1` 后可在 140 帧后写 0 供过门场景）。**同帧冲突**：`provision_fixtures` 的 room 组会写 `$0056=1`（`oracle_driver.py:117-147`）；schema/manifest 目前只查重复 (frame,name)，须在两端**禁止同一 frame 同时出现 `room` 与 `door_entry_status`**（报错并给测试），或明确定义并测试写入顺序（先 room 后 door_entry_status），不得静默覆盖。

**Step（Task 1）:**
- [ ] schema：名字/范围 + 测试 accept 0..5 / reject -1、6；同帧 `room`+`door_entry_status` 冲突测试。
- [ ] manifest：允许名 + 范围 + 单测（含冲突拒绝）。
- [ ] oracle_driver：夹具生成 + 测试（`frame`/`addr=0x0056`/`value` 与 pre_roll 偏移）。
- [ ] observer + sim：setter + 分支 + 单测（set 后 `world.door_entry_status` 观测一致；越界拒绝）。
- [ ] 验证：pytest 相关文件；`cargo test -p game-rules-nes --lib --locked door_entry`、`cargo test -p game-contract --lib --locked`；`python3 tools/contract/run.py check`。
- [ ] commit：`feat(contract): 新增 door_entry_status 语义 provision（四端同步）`；如测试数变化单独 baseline commit。

## Task 2: `area` provision（跨区放置 = 换区语义）

**硬门（先做证据，未通过不得改 schema/manifest/observer）**：`area` provision 在 schema/manifest 通过前无法用 `run.py` 解析、`place_room` 也仍拒绝跨区，所以 probe 用**不依赖正式 provision 的临时手段**：FCEUX 侧用临时 case 的 `fixture` 原始写（case DSL 支持，`tools/scenario_run.py:364`；`oracle_driver.py:221-228`），modern 侧用临时 example 直接调 `switch_area_placement(area)` + `place_room`，再**逐端对比 FCEUX 夹具状态 vs modern 状态**（不只是看 FCEUX raw）。现代无 `$0024`/`$3B..$48` 等价物（BankSwitchPending/AreaPointers 是 NES 专有），这些只在 FCEUX 侧核对；双端可比的映射为：`$0074`↔`world.area`、`$005A/$00FD/$0056`↔`world.room`/`world.scroll_x`/`world.door_entry_status`、`$0400` 敌人槽↔`enemy.slots`、`$0300/$030D/$030E`↔`player.action`/`position_y`/`position_x`；同时核对 `kraid_ridley_present`/`metroid_latch` 是否随 `DestroyEnemies` 清。若夹具路径与游戏内电梯换区后的状态/时序不一致（电梯还做调色板/音乐/淡入），登记 known-gap **或退回**：仅支持同区 `place_room` + 用真实电梯房场景（Task 5）覆盖跨区。探针代码放 `/tmp`/临时 example，不提交。

**Files（Task 2）:**
- Modify: `tools/contract/schema.py`（`PROVISION_NAMES` 加 `"area": (0, 4)`；`PLACEMENT_PROVISIONS` 加 `"area"`；同帧成组/间隔/方向校验需兼容可选 area）
- Modify: `crates/game-contract/src/manifest.rs`（PLACEMENT 列表 + 成组校验/错误文案）
- Modify: `tools/contract/oracle_driver.py`（`_PLACEMENT_PROVISION_NAMES` 加 `"area"`；`provision_fixtures` 生成换区夹具）
- Modify: `crates/game-contract/src/observer.rs`（`find("area")`，缺省 `sim.world().area.raw()`；校验 0..4；调 `sim.place_room(area, ...)`）
- Modify: `crates/game-rules-nes/src/sim.rs`：**新增仅用于 placement 的 `switch_area_placement(&mut self, area: AreaId)`**（只置 `world.area`、按 `DestroyEnemies 07:C8BB` 清敌池/`MetroidOnSamus`，**保持 room/layout/doors/power_ups/music/statues 不变**，目标房仍由 pan 的 `finish_room_load` 装载）；`place_room` 跨区路径改调它（**不要复用 `switch_area`**：后者会立即 `RoomState::load` 目标区同号房（`:2531-2547`），该房缺失会 `panic!`（`:2544`），还清 `power_ups`（`:2551`）、重建 `doors`（`:2565-2572`）、用 `load_records_into_pool(...,true)` 载入目标区同号房敌人（`:2567`）、`start_music`（`:2580`），与 NES 夹具语义相反）。去掉 `world.area == area` 的拒绝条件，保留 mode/player/window/pending 前置。
  > 【2026-12-28 更正】`switch_area` 已按 NES 语义改为只换区不重载房间（`9d59ad0f`），此处「立即 `RoomState::load` 同号房、清 power_ups、重建 doors、载敌人、`start_music`」为历史行为；`switch_area_placement` 仍为只换区 + 清敌池、不改音乐。
- Test: `crates/game-rules-nes/src/sim.rs`（`place_room_switches_area_without_reloading_same_number_room`：area 0 → area 1 时 world.area 变 1、旧房活动页/房间内容不变、敌池被清、目标房只在 pan 后载入、目标区无同号房不 panic）；`observer`：area 参数接入。
- Test: `tools/tests/test_contract_schema.py`、`tools/tests/test_contract_oracle_driver.py`
- New: `cases/place-room-area1-slice.txt`、`data/contract/scenarios.json` 新条目 `place-room-area1-slice`

**Evidence（实施前先核，写进注释/commit）：**
- `refs/m1disasm/SRC/prg7_engine.asm`：`SwitchBank 07:CA23`（`sta InArea`、BankTable `2,3,5,4,6`、`sta BankSwitchPending`、`jmp CheckBankSwitch`，`:2260-2280`）；`CheckBankSwitch 07:C4DE`（`:1296`）/ `GoBankInit 07:C510`（`:1351`）/ `InitBank1..5`（`:1397` InitBank1、`:1441` InitBank2、`:1449` InitBank3、`:1472` InitBank4、`:1480` InitBank5）；`CopyAreaPointers 07:C8B0`（14 字节 `AreaPointers_ROM`→`AreaPointers_RAM $3B..$48`，`:1936-1943`）；`DestroyEnemies 07:C8BB`（清 `$0097..$00DE` 与 `EnsExtra` 全槽、`MetroidOnSamus`，`:1948-1965`）；各区 bank 的 `AreaPointers_ROM` 位置（`prg1_brinstar.asm:88`、`prg3_tourian.asm:86`、`prg4_kraid.asm:92`、`prg5_ridley.asm:94` 等，`$959A` 起 14 字节）。
- 结论：FCEUX 侧仅写 `InArea + BankSwitchPending` 只触发 `InitBankN`（GFX/NMI/GameMode），**不带 CopyAreaPointers/DestroyEnemies**；忠实 `area` provision 夹具须同帧补：`$0074=0x10|area`、`$0024=BankTable[area]`（`BankTable` 表值以 `prg7_engine.asm:2274+` 为准）、`$3B..$48`=目的区 `AreaPointers_ROM` 14 字节（从各 bank `$959A` 查证/从 ROM 读）、`$0097..$00DE` 与 `EnsExtra` 清零。注意 `ElevatorD8BF 07:D8BF`（`prg7_engine.asm:4980`）除 `CopyAreaPointers/DestroyEnemies`（`:5038-5040`）还做调色板/音乐/淡入（`:5034` 附近），因此上述夹具**不是完整电梯等价**——硬门 probe 不通过就登记或退回，不得以放宽阈值掩盖。
- Probe 步骤（先做证据）：临时 scenario 同时跑 FCEUX oracle 与 modern，逐端对比夹具状态（见硬门）；确认后再接正式测试。

**Step（Task 2）:**
- [ ] 硬门 probe：FCEUX oracle 与 modern 逐端对比换区夹具状态；记录结论（通过/known-gap/退回）到 findings/commit。
- [ ] schema/manifest 校验（`area` 0..4、必须与 room 同组；缺省 = 当前区）。
- [ ] oracle_driver 换区夹具 + 测试：断言生成字节（InArea/BankSwitchPending/AreaPointers/DestroyEnemies 清区）与 frame 偏移。
- [ ] sim：新增 `switch_area_placement` + `place_room` 跨区路径 + 单测；`observer`：area 参数接入。
- [ ] 新场景 `place-room-area1-slice`（area=1；**map_x/map_y 必须取 area 1 room 对应实际地图格**，不得复用 area 0 的 (16,11)；room 选 area1 有内容的房，如 room 21 存在；坐标/站位从 game-rules-nes 扫描），17 字段 + `frame_compare`、`shot_range` 960..1080；`run.py run place-room-area1-slice --kernel modern --build dev --runs 1 --contract-shots <dir>` 迭代到 pass 或登记 known-gap。
- [ ] 验证：`cargo test --workspace --locked`；pytest schema/oracle_driver；`python3 tools/contract/run.py check`；确认 `place-room-21/43-slice` 仍 pass。
- [ ] 拆 commit：`feat(sim,contract): area 放置 provision 与跨区换区语义`（+ baseline 若变）：每步 Evidence/Confidence。

## Task 3: 覆盖矩阵文档 + 敌人击杀/接触场景（M2）

**Files（Task 3）:**
- New: `docs/findings/placement-coverage-matrix.md`（表头：ID/机制/场景/行为帧对拍/渲染逐帧/已知差/证据 commit；先登记 M1–M10 现状 + P1/P2）
- New: `cases/place-room-21-enemy-slice.txt`
- Modify: `data/contract/scenarios.json`（新条目 `place-room-21-enemy-slice`，放置 room 21；observe_fields 增 `enemy.slots`、`enemy.explosions`、`enemy.projectile_slots`、`item.power_up_slots`、`player.health`；`frame_compare` 与 `shot_range` 视结论设窗口）

**Step（Task 3）:**
- [ ] 先确认 room 21 敌人（slot2 Rio x60 y40、slot5 Crawler x156 y136、slot1 PipeBug 从洞 (80,200)）与既有 `place-room-21-slice` 的 17 字段行为；新 case 设计：800 放置 → 960 起 hold right / press shoot（b）若干帧击杀；帧窗避开载房 1 拍相位或按已知差处理。
- [ ] 跑双端：`run.py run place-room-21-enemy-slice --kernel modern --build dev --runs 1 --contract-shots analysis/contract/place-room-21-enemy-slice/shots`，若 `enemy.*` 与玩家字段存在 **1 拍相位**：先逐字段记录差值（位置/动画/behavior/状态），仅在确认**整窗统一 1 拍相位**（不是混入其它差异）后把 enemy 观测拆到独立场景/窗口并使用显式 `shift: 1`（写入 notes 与 known-gap），或登记 known-gap 并在矩阵文档写明；不得默认放宽，也不得用 shift 掩盖其它差异。
- [ ] 用 `render_compare.py` 对窗口出逐帧结果 + 对照图（`--images`）；结果写入矩阵文档 M2 行。
- [ ] 验证：`run.py check`、pytest compare/schema/run（若场景计数/清单测试有硬编码数字需同步、跑全量）、`cargo test --workspace --locked`、`gates/cli.py check`。
- [ ] commit：`test(contract): 覆盖矩阵文档与敌人击杀/接触场景（M2）`。

## Task 4: 能力 / 导弹 / 拾取场景（M3–M5）

**Files（Task 4）:**
- New: `cases/place-room-21-abilities-slice.txt`、`cases/place-room-21-missile-slice.txt`、`cases/place-room-21-pickup-slice.txt`（若复用 `s4-item-pickup` 则改其 scenarios 条目）
- Modify: `data/contract/scenarios.json`（对应 3 条目；provisions：`gear`/`missiles`/`max_missiles`/`missile_mode`/`health`）

**Step（Task 4）:**
- [ ] 能力（M3）：`gear` bit 语义查 `observer.rs:42 abilities_from_gear`（bit0 BOMBS,1 HIGH_JUMP,2 LONG_BEAM,3 SCREW_ATTACK,4 MORPH_BALL,5 VARIA,6 WAVE,7 ICE）；场景：放置 room 21 地面 → hold down（morph）→ hold left/right → press jump（bomb jump/高跳）→ 释放 down（unmorph）→ hold shoot（B 射击 long beam）；比 `player.action/facing/gear/position_x/y/health/world.*/player.projectile_*` 逐帧 + 渲染。
- [ ] 导弹（M4）：`missiles=10, max_missiles=10, missile_mode=1`（或 case 内 press select 切换）→ hold shoot；比 `player.missiles`、`player.missile_mode`、`player.projectile_0..2` 逐帧 + 渲染。**导弹无 gear 位门控**（`crates/game-rules-nes/src/player.rs:818` gear 位序仅 BOMBS/HIGH_JUMP/LONG_BEAM/SCREW_ATTACK/MORPH_BALL/VARIA/WAVE/ICE；`crates/game-contract/src/observer.rs:42-69 abilities_from_gear` 同），只需 missiles/max_missiles/missile_mode。
- [ ] 拾取（M5）：查含能量罐/导弹罐的房间与坐标（用 `game-data` items API 一次性查询或既有 `s4-item-pickup` 场景）；放置到道具旁 → 走过去拾取；比 `player.energy_tanks`、`player.health`、`player.max_missiles`、`item.history`、`item.power_up_slots`；能量罐若改变 `health` 也纳入。
- [ ] 每个场景跑双端 + `render_compare`，结果（match/known-gap）写入矩阵文档 M3/M4/M5 行；更新 case 计数/场景计数相关测试。
- [ ] 验证 + commit（每场景一个 commit 或一个逻辑 commit 一个 base）。

## Task 5: 过门 / 滚屏 / 电梯换区（M6–M7）

**Files（Task 5）:**
- Modify: `data/contract/scenarios.json`（既有 `s2-s2-door`/`s2-s2-room-load`/`s2-s2-scroll` 增 `frame_compare`/`shot_range`，或新 placement 场景）
- New: `cases/place-room-elevator-slice.txt`（选真实电梯房：先扫描 area 0 房间 `elevators` 非空者与电梯平台坐标）
- Modify: 矩阵文档（Task 5 结果登记）

**Step（Task 5）:**
- [ ] 过门/滚屏（M6）：先扩展既有 `s2-s2-door` 为基线（已覆盖蓝门过渡、12 字段、checkpoints 1305..1600，无 frame_compare/shot_range），补 `frame_compare`/`shot_range`（窗口按实际过渡选），跑双端、比较 + 渲染；新场景只补未覆盖的方向/门种/开关/pan 窗口，避免重复造场景；如暴露差异，按发生层（改动/未移植/known-gap）登记矩阵/known-gap 文档，不调阈值。
- [ ] 电梯换区（M7）：放真实电梯房（area 0，查房间 `elevators`）；在 case 里 hold down 乘电梯；观测 `world.area/map_x/map_y/room/scroll_*`、`player.*`；在到达后窗口做 frame_compare（这是对 `switch_area` 语义的自然覆盖，无需新 provision）；若电梯转场（fade/慢帧）无法逐帧吻合，选稳态窗口并登记 known-gap。
- [ ] 如果 Task 2 的 `area` 夹具未通过 probe，电梯场景作为跨区覆盖主路径并写明。
- [ ] `render_compare` 截图逐帧对比 + 对照图；写入矩阵 M6/M7。
- [ ] 验证 + commit。

## Task 6: Boss（Kraid 先行，M8）与标题/密码/Game Over 渲染（M9）

**Files（Task 6）:**
- New: `cases/place-room-kraid-slice.txt`（扫 area 2 或 Kraid 房间：world map / game-data；确认房间号、Boss 槽、站位）
- Modify: `data/contract/scenarios.json`（`place-room-kraid-slice`：gear/missiles/health provisions，含攻击输入）
- Modify: `data/contract/scenarios.json`（`s5-title-flow`、`s5-password-flow`、`s5-gameover-password` 加 `shot_range`；若需 `frame_compare` 先看现有 checkpoints 是否 pass）
- Modify: 矩阵文档（Task 6 结果登记）

**Step（Task 6）:**
- [ ] Kraid（M8）：找 Kraid room（先读 layout/敌人槽确认）；放置后 hold shoot（missile）+ 观察 `world.kraid_status`、`enemy.slots`、`player.health`、`player.missiles`；帧窗 + 渲染对比；任何差异登记（原版 Boss AI 细节可能未移植 → 登记任务卡/known-gap，不在本计划内修）。
- [ ] 标题/密码/Game Over（M9）：用现有 `s5-*` 场景补 `shot_range` 脚本窗口（选屏幕有内容段，如 title 364–700、password、gameover 段），跑 `render_compare.py`；字体/调色板若为已知视觉白名单差，登记矩阵 known-gap。
- [ ] 结论写矩阵；验证（全量测试/门禁/run.py check）+ commit。

> 【2026-12-28 更正：用户 m31185】Task 7 总验收的出口判据改为「功能用例覆盖主要玩法 + 人看录像」；100% TAS 对拍不作验收硬门。

## Task 7: 总验收与交付

**Step（Task 7）:**
- [ ] 全量验证：`cargo test --workspace --locked`；`python3 gates/cli.py check`；逐场景 `python3 tools/contract/run.py run <id> --kernel modern --build dev --runs 1`（或批量脚本）；`/home/peng/.pyenv/versions/3.10.14/bin/python3 -m pytest tools/tests -q`。
- [ ] 矩阵文档补齐所有行（match / known-gap 编号与证据 commit）；`git status` 干净；更新 `docs/findings/placement-provision-known-gaps.md` 若新增 known-gap。
- [ ] 独立 verifier 子 agent 只读复核本轮 commit 范围；verdict=pass 才算完成；有 P1 则修后重审。
- [ ] 向用户汇报：矩阵覆盖结果、已知差、未覆盖项（M10 结局/credits）、下一步（100% TAS 对拍 f10454/f10597、m08623 跳跃/卡墙、无 bug 验收输入）。

## Task 8: 全部敌人 AI 行为确认（M11，用户 m15175）

**Files（Task 8）:**
- New（只读扫描脚本，可放 `tools/` 或一次性 `crates/game-rules-nes/examples/`，后者不提交）：枚举每区 `EnemyAi` 类型 → 在 `crates/game-data` 房间表中找包含对应 `enemy_type`/`pipe_bug_holes`/`special_spawns` **以及 `room.tourian_items`（RinkaSpawner，`crates/game-rules-nes/src/tourian.rs:351-360`、`sim.rs:1740`）与 Boss AI spawn 源（`enemies/boss.rs:131-196` 的 KraidLint/KraidNail 发射、`:247-289` 的 `try_launch_ridley_fireball`/`PROJECTILE_TYPE` :20 含 type 10）** 的房间（及该房站位、地图格→房号 `world_room_number`）；编码归一（`special_spawns`/`pipe_bug_holes` 原始字节 `&63` 后匹配，见 Step）
- New: `docs/findings/enemy-ai-coverage.md`（表：区 / enemy_type / EnemyAi / ASM 分类（real/remove/no-op/crash/null）/ 实现文件 `crates/game-rules-nes/src/enemies/ai.rs` 或 `enemies/*.rs` / 找到的房间（`area`、room、map_x/map_y、站位）/ 场景 id / 行为帧对拍结果 / 渲染对拍结果 / 缺口）
- New: 按类型分批的 case + `data/contract/scenarios.json` 条目（同一房间可放多个类型则合并；每个场景：`shot_range` + `frame_compare` 观测 `enemy.slots`/`enemy.projectile_slots`/`enemy.explosions`/`enemy.skree_projectiles`/`enemy.mellows`/`enemy.pipe_bug_holes` + `player.*` + `world.*`，放置后观察 1–2 秒移动/攻击；需要击杀则 `gear`/`missiles` provision + 射击输入）
- Modify: `docs/findings/placement-provision-known-gaps.md`（新 known-gap 登记）

**Step（Task 8）:**
- [ ] 从 `crates/game-data/src/enemy/routing.rs` 的 BRINSTAR/NORFAIR/TOURIAN/KRAID/RIDLEY 表**机械列出每区全部 16 项**（不先过滤 Remove/Rts95Cb/NullPointer），按 ASM 注释分类：`RemoveEnemy` 是「敌人消失」真实 AI（如 `prg2_norfair.asm:158-174`）；Kraid 的 `RTS_95CB` 注释「unused enemy type that doesn't properly clear itself」（`prg4_kraid.asm:162-173`）；Brinstar 8-0A 是 Kraid 家族崩溃桩（`prg1_brinstar.asm:167-169`），真正 Kraid/KraidLint/KraidNail 在 area 2 的 8-0A（`prg4_kraid.asm:172-174`）；NullPointer 是硬崩。与 `crates/game-rules-nes/src/enemies/ai.rs` 实现对照（`TourianSpecial` type 2 已在 `ai.rs:441` 实现为 `no_move(1)`；见 `docs/spec/stage3-slice3-enemies-projectiles.md:176-177`，不是未实现）。
- [ ] 写一次性扫描（`game-data` 的房间解析 + `world_map`）输出「每个敌人类型 → 至少一间房（area/room/map/站位/同房敌人列表）」，覆盖 `enemies`/`pipe_bug_holes`/`special_spawns`/`room.tourian_items`/Boss spawn 源全部路径：Rinka 找带 RinkaSpawner（`room.tourian_items`）的 Tourian 房；KraidLint/Nail 走 Kraid 房+触发 Kraid 或引用现有单测（`crates/game-rules-nes/src/enemies/boss.rs:131-196`）；**RidleyFireball 同理由 Ridley AI 发射（`crates/game-rules-nes/src/enemies/boss.rs:247-289 try_launch_ridley_fireball`，`PROJECTILE_TYPE` :20 含 type 10），走 Ridley 房+触发 Ridley**。**编码归一**：`special_spawns.enemy_type` 是原始字节（如 135 = type7|0x80 special，`crates/game-rules-nes/src/room.rs:237`）、`pipe_bug_holes.enemy_type` 也是原始 `info`（`room.rs:645-650`），房间敌录已 `info & 63`（`room.rs:625`）；`spawn_map_enemy` 内部 `enemy_raw_type & 63`（`crates/game-rules-nes/src/enemies/spawn.rs:149-160`），`enemy_ai` 也 mask `&63`（`crates/game-data/src/enemy/routing.rs:155-160`）→ 扫描表应输出归一后的 type/EnemyAi 并保留 special 位，**不要把 135 当成独立 type 去匹配房间**。0 间房/不可达/Remove/Rts95Cb/Null 类型也逐项登记；把结果写入 `docs/findings/enemy-ai-coverage.md`。
- [ ] 按房间/类型分批建场景并跑：`python3 tools/contract/run.py run <id> --kernel modern --build dev --runs 1 --contract-shots analysis/contract/<id>/shots` + `render_compare.py`；行为帧对拍发现分歧时按 §4.2 分类（逻辑 bug / 已知 1 拍相位 / 未移植 AI → 修或登记缺口，不能只写 pass）；每批截图人看确认「找到有这个怪物的房间看一眼」。
- [ ] 已知实现缺口（未移植/占位/无法触发）逐条登记 `docs/findings/enemy-ai-coverage.md` + known-gap，不伪报通过；修复实现缺口时按类型单独 commit（含 ASM Evidence + 测试 + 对拍）。
- [ ] 验证 + commit（每批一逻辑 commit，每批独立 verifier 复核，不用一个总 verifier pass 代表全部类型）；Task 7 验收时矩阵汇总。

## Task 9: 连续 y 轴跳跃 bug（M12，用户 m15175；m08623）

**Files（Task 9）:**
- New: `cases/place-room-21-vjump-slice.txt`（或合适竖向房间，扫描取）；`data/contract/scenarios.json` 条目（放置后连续按跳：如 hold/press `a` 每 2–8 帧一次、含长按/短按/落地/贴墙/顶墙；`frame_compare` 窗口覆盖完整跳跃周期；`shot_range` 同窗）
- Modify: `crates/game-rules-nes/src/player.rs`（跳跃物理/变高跳/重力/落地/顶头碰撞——定位后修）
- Modify/Test: `crates/game-rules-nes/src/player.rs` 单测 + 必要时 `crates/game-rules-nes/src/sim.rs` 集成测试
- Modify: `docs/findings/placement-provision-known-gaps.md`（若为已知差）或 `docs/bug-ledger.md`（若为原版行为）

**Step（Task 9）:**
- [ ] **先过 D4 门（用户 m11771：引擎保真、验收走无 bug 路线）**：复现后对照 ASM 判定这是「Rust 移植与 NES 不一致的移植 bug」→ 修 Rust；还是「原版就有的 quirk」→ 登记 `docs/bug-ledger.md` + known-gap，不修，并说明验收路线不走该输入序列。结论写进 commit Evidence，不得把原版行为「顺手修掉」。
- [ ] 复现：建连续纵向跳跃 case（room 21 是横房、地面站位是 (64,176)；(92,33) 是 room 43；连续跳可用横房，涉「特定位置卡墙」则扫描竖向房；press a 间隔、长按 vs 短按、连跳 + 移动），跑 `run.py` 对照 FCEUX raw/观测，找到**首分歧帧与差异层**（`player.position_y/velocity_y/jump_displacement/action`、`sim` 相位、scroll、碰撞）。
- [ ] 定位根因：对照 NES `refs/m1disasm/SRC/prg7_engine.asm` 跳跃相关例程（`SamusJump 07:D002` :3468、变高跳阈值/`SamusJumpDsplcmnt`（`constants_ram.asm:891`）、重力/终端速度、ground/ceiling 碰撞 `ObjectCheckMoveUp 07:E7A2`（:8141）/`ObjectCheckMoveDown 07:E7AD`（:8150）、落地检查）与 `crates/game-rules-nes/src/player.rs` 对应实现；若涉及「特定位置卡墙」（m08623），同时用横向/竖向真实房间复现并定位。
- [ ] 修复（仅移植 bug 情形）：只改根因层（player/sim/碰撞），不改载入窗机长度/末冻拍、不改阈值/白名单；加回归测试（连续跳、短按/长按、顶头/落地边界、与原版逐帧一致的关键帧）。
- [ ] 验证：`cargo test -p game-rules-nes --lib --locked`、`cargo test --workspace --locked`；双端 `run.py` 帧对拍 pass 或差异归因（known-gap）+ `render_compare` 逐帧一致/登记；更新矩阵文档 M12 行。
- [ ] 修完后跑 Task 3 的 room21/43 场景回归，确保无回退；提交 `fix(sim): 连续 y 轴跳跃（修复…）`（或 `docs(bug-ledger): 连续 y 轴跳跃判定为原版 quirk`）+ baseline 如变；verifier 复核。

## Task 10: 换房门行为异常用例确认（M13，用户 m15199；联动 Task 5/M6）

**Files（Task 10）:**
- New/Modify: `cases/place-room-door-*`（四方向门、门开/关闭、红门（导弹）/蓝门、换房 pan 期间与 pan 后）；`data/contract/scenarios.json` 条目（`observe_fields` 用**现有**字段 `world.door_entry_status`、`world.door_scroll_status`、`world.scroll_x`/`world.scroll_y`/`world.scroll_direction`、`world.map_x`/`world.map_y`、`enemy.slots`；**门槽逐项状态目前没有 `world.doors` 观测字段**——若需要比门槽 kind/phase/anim/opened，必须四端新增 `world.doors` 编码（`manifest.rs`/`observer.rs`/`observation_map.json`/`oracle_adapter.py`/`schema.py` 同步 + 测试）；否则验收收窄为 `render_compare` + 现有字段。`shot_range` 覆盖开门到换房结束窗口）
- Modify: `crates/game-rules-nes/src/door.rs` / `crates/game-rules-nes/src/sim.rs` 门滚/门渲染相关（若定位到 bug）与对应单测
- Modify: `crates/game-render-nes/src/scene.rs`（若门渲染异常）与测试
- Modify: `docs/findings/placement-provision-known-gaps.md`（若为 known-gap）

**Step（Task 10）:**
- [ ] **先定门槽观测路线（在本任务开始前写入计划/commit）**：二选一并前后一致——(i) 四端新增 `world.doors` 观测编码（`manifest.rs`/`observer.rs`/`observation_map.json`/`oracle_adapter.py`/`schema.py` 一次做完 + 测试），M13/M14 的门槽状态表述保持；(ii) 不新增字段，门槽状态改用 `render_compare` 门画面 + 现有 `world.door_entry_status`/`door_scroll_status`/`world.scroll_*`/`enemy.slots`，矩阵 M13/M14 措辞同步收窄。不得在 scenarios.json 里写不存在的观测字段。
- [ ] 先复现用户所述「换房时门的行为异常」：用真实门房/placement 场景（含 `door_entry_status` provision Task 1 写回）走左/右/上/下过门，逐帧对照 FCEUX raw/观测（`$0056 door_entry_status`、`ScrollDir/ScrollX/ScrollY`、`DoorScrollStatus`、门槽数据 `$`域、门渲染）定位首分歧帧与层（`scroll_door/do_one_door_scroll/toggle_scroll_and_finish`、`apply_scroll_after_tick` 载房窗、门 OAM 顺序、开/关门帧）。
- [ ] 若为逻辑 bug：按 NES `ScrollDoor/DoOneDoorScroll/ScrollRight/ScrollLeft/ScrollUp/ScrollDown/UpdateAllDoors/UpdateDoorData` 取证修根因 + 回归测试；若为 1 拍相位/载入窗 known-gap：显式登记 known-gap 并在此窗口用 `frame_compare.shift`（写 notes）或拆窗口，不得默认放宽。
- [ ] 渲染：`shot_range` + `render_compare.py` 逐帧出结论（门开/关/红蓝/换房 pan 期间画面），截图人看。
- [ ] 验证：`cargo test --workspace --locked`、`python3 gates/cli.py check`、`run.py` 双端、矩阵文档 M13 行；提交（含 Evidence/Confidence）+ verifier 复核。

## Task 11: 可交互物体行为确认（M14，用户 m15199）

**Files（Task 11）:**
- New: `cases/place-room-red-door-slice.txt`（导弹开红门：`missiles`/`max_missiles`/`missile_mode` provision + 按 select 切换导弹 + 射击门；**导弹无 gear 位门控**，位序见 `crates/game-rules-nes/src/player.rs:818`）、`cases/place-room-statue-slice.txt`（Kraid/Ridley 雕像房：攻击雕像/击中→降下/升起→桥生成）、`cases/place-room-tourian-route-slice.txt`（雕像后 Tourian 入口/桥通行）
- Modify: `data/contract/scenarios.json` 对应条目（`shot_range` + `frame_compare` 观测现有字段 `world.kraid_status/ridley_status/bridge_spawned`、`item.history`、`player.missiles/health/position_x/position_y/action`、`enemy.slots`；**`world.doors` 逐门槽观测字段目前不存在**——需要时四端新增编码，否则用 `render_compare` 验证「开过后是否仍是红门」的画面一致性 + 现有字段）
- Modify: `crates/game-rules-nes/src/door.rs`（若红门开过后状态/渲染残留为红门是 bug）、`crates/game-rules-nes/src/statues.rs`/`sim.rs`/`game-render-nes/src/scene.rs`（雕像/桥/门渲染或状态）、测试
- Modify: `docs/findings/placement-provision-known-gaps.md` / `docs/bug-ledger.md`（如为原版 quirk）

**Step（Task 11）:**
- [ ] **红门**：放置到红门房 → 确认门类型红门 → 给导弹（`missiles=10`、`max_missiles=10`、`missile_mode=1` 或输入切换；导弹无 gear 位门控）→ 射门 → 逐帧对照 FCEUX：门击中帧、开门动画、**开门后门槽/画面是否恢复为普通（不再红门）**、是否能穿过、再次进入/离开再回来是否仍红；若 modern 开过后画面/状态仍是红门=bug，按 NES `UpdateAllDoors`/`Door` 开/关门 tile/帧表查证修根因 + 测试。
- [ ] **蓝门/普通门**：普通射击开门、关闭、门开过后的状态与画面（对照 FCEUX）。
- [ ] **雕像交互**：放 Kraid 房间（Task 6 已有）与 Ridley 雕像房：攻击雕像、`IsHit`/`update_start_raising`/`update_raise` 效果（雕像下降/升起、`world.kraid_status/ridley_status`、`bridge_spawned`、猛烈震屏/SFX）逐帧帧对拍 + 渲染对拍；顺带核对现代 `statues.rs` 现有实现是否与 NES `UpdateStatue_Raise/StartRaising/Bridge` 一致。
- [ ] **最终路径**：在两座雕像都处理（或用 provision 设置雕像状态/`bridge_spawned`，若缺则登记为缺口并优先复核真实流程）后，验证 Tourian 入口/桥/通道能否正常打开/通过（行为逐帧 + 渲染）；差异按层修或登记。
- [ ] 每个场景跑 `run.py` + `render_compare.py`；结果写入矩阵 M14 行并截图人看；验证（workspace 测试/门禁/pytest/run check）+ 分步 commit + verifier 复核。

## Task 12: 地形伤害 / 岩浆 / 重力服 / 高跳效果（M15，用户 m15216）

**Files（Task 12）:**
- New: `cases/place-room-lava-slice.txt`（Norfair 岩浆房：先扫 area 1 房间找岩浆区与可站立/下落站位）、`place-room-varia-slice.txt`（同房带/不带 Varia 两个场景或一个场景两段，`gear` 位）、`place-room-highjump-slice.txt`（`gear` 置 HIGH_JUMP 位 + 连续跳/长按跳，对照无 High Jump 基线与普通跳跃）
- Modify: `data/contract/scenarios.json`（对应条目，`shot_range` + `frame_compare`；需补的观测字段如 `world.samus_in_lava`/`player.velocity_y`/`player.jump_displacement`/`player.gear` 等，**四端同步**：`crates/game-contract/src/manifest.rs OBSERVED_FIELDS`、`crates/game-contract/src/observer.rs`、`data/contract/observation_map.json`、`tools/contract/oracle_adapter.py`、`tools/contract/schema.py`）
- Modify: `crates/game-rules-nes/src/player.rs`、`crates/game-rules-nes/src/sim.rs`、`crates/game-rules-nes/src/collision.rs`（**玩家侧岩浆/地形伤害当前缺失，须新移植**；高跳/重力服既有实现核对）、测试
- Modify: `docs/findings/placement-provision-known-gaps.md` / `docs/bug-ledger.md`（原版 quirk 或 known-gap）

**Step（Task 12）:**
- [ ] 取证先于改动：对照 NES `refs/m1disasm/SRC/prg7_engine.asm` 的 `IsSamusInLava 07:E25D`（横滚专用/竖滚恒非岩浆）、`LavaAndMoveCheck 07:E269`（岩浆面、禁击退、每 4 帧 jump SFX、无 Varia 每 8 帧两次伤害、有 Varia 一次、`SamusInLava=$64` 状态）、`SamusJump` 内 `SamusInLava` 对跳跃/变高跳限制；**高跳/重力证据指针：`SetSamusJump 07:CFC3`（`prg7_engine.asm:3458-3466`：无 High Jump `ldy #$18`=24、有 High Jump `ldy #$12`=18），下落重力 `#$1A`=26 在 `VertAccelerate 07:E37A`（`:7404`）；`HIGH_JUMP_GRAVITY: i8 = 18`（`crates/game-rules-nes/src/player.rs:28`）只是 Rust 常量、不是 ASM 符号**；核对 legacy `crates/game-core/src/samus/physics.rs:1227-1370` 已有实现作参考（仅线索，以 ASM 为准）。
- [ ] 观测字段 NES 地址（写进 observation_map 标 verified）：`world.samus_in_lava` ← `$0064`（SamusInLava）、`player.jump_displacement` ← `$030F`（SamusJumpDsplcmnt）、`player.velocity_y` ← `$0308`（Samus.speedY；若需含亚像素再补 `$0310`/`$0312`）。
- [ ] (a) 岩浆/地形伤害实现 commit：先说清「玩家侧 `crates/game-rules-nes` 无 lava 处理」（grep 只命中敌人岩浆 `enemies/common.rs:728 remove_if_in_lava`/`ai.rs:281-282 lava_y`），按 ASM 移植 `IsSamusInLava`/`LavaAndMoveCheck`/Varia 减伤/禁击退/jump SFX/`SamusInLava` 对跳跃的限制到 `player.rs`/`sim.rs`/`collision.rs`，含 ASM Evidence 与单元测试；单独 verifier 复核。
- [ ] (b) 观测字段 + 场景 commit：四端补齐 `world.samus_in_lava`/`player.velocity_y`/`player.jump_displacement` 等字段，扫描/选择岩浆房（area 1 Norfair 常见岩浆底；用 `game-data` tile/房间布局找岩浆 tile 行与站位），建 lava/Varia 场景：放置 → 落岩浆 → 观测 `player.health` 每帧变化（无 Varia 300→…、有 Varia）、`SamusInLava` 状态/跳跃输入是否允许、击退是否发生；双端行为帧对拍 + 渲染逐帧对比（岩浆动画/着色/调色板），差异按层修或登记。
- [ ] (c) 高跳（M3/M15 交叉）验证 commit：`gear` 置 HIGH_JUMP（`AbilitySet::HIGH_JUMP`，`crates/game-rules-nes/src/player.rs:1836` `accel_y=HIGH_JUMP_GRAVITY(18)` vs 低跳 24 等），用连续跳/长按/短按 + 与无 High Jump 对照场景，逐帧比 `player.position_y`/动作/渲染；修偏差（若与 NES 不符）。
- [ ] 其他地形伤害（若原版除岩浆外存在尖刺/酸/敌人接触已由 M2 覆盖）逐项核对并登记；未确证的走 findings 假设区。
- [ ] 落盘：场景跑 `run.py` + `render_compare.py`、截图人看；矩阵 M15 行；验证 `cargo test --workspace --locked`、`python3 gates/cli.py check`、pytest、`run.py check`；分步 commit（(a)/(b)/(c) 分开）+ verifier 复核。

---

## 未覆盖/后续（不在本计划）

- **M10 结局/credits 屏**：需要结局状态注入（现有 provision 无 `at_ending`/credits 入口，`--start-preset` 也仅 legacy）——后续单独任务。
- **100% 通关对拍**（native dump，f10454 受伤 / f10597 位移分歧）——与分段验证并行 backlog。
- 用户 m08623 三问题：跳跃轨迹奇怪/特定位置卡墙**并入 Task 9/M12**（爆炸、Skree 弹投影已实现，待人工验证）。
- `place_room` 的 1 拍载房相位 known-gap（不改载入窗机长度/末冻拍语义）。
- 过门场景的 `door_entry_status` 写回（Task 1 提供）。
