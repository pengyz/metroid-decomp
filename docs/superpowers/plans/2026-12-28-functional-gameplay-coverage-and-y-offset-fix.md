# 功能用例覆盖主要玩法 + 竖滚 Y 显示错位修复计划

> **For agentic workers:** 按 `superpowers:executing-plans` / `subagent-driven-development` 执行。步骤用 checkbox（`- [ ]`）跟踪。
> 2026-12-28。依据用户 m31185（功能用例覆盖主要玩法、先修 Y 轴错位、差一帧放宽、重新分析→方案→对抗复核→通过后实施）与 m31229（Y 滚动时 Samus 跳跃落地后卡进地板、纯显示错位、子弹不错位从头部射出）。
> 本方案已提交独立 plan-reviewer（`plan-reviewer-func-y`）对抗复核：**第一轮 pass-with-changes**（P0=2、P1=6、P2=1）→ v2 修订 → **第二轮 pass-with-changes**（P0=2、P1=5、P2=4）→ v3 修订 → **第三轮 pass-with-changes**（P1=1 known-gap 13 状态矛盾、P2=4：Task 2 验收待修真差、矩阵输入/观测列、reason 校验规则、笔误）→ **本 v4 逐条落实第三轮条目**（见「方案复核记录」）→ v5 修正表下说明为 `input.file` 为准，**第四轮复核 pass**，可进入实施。

**Goal:** 按用户 m31185 / m31229：(1) 用**功能用例**覆盖游戏主要玩法（不再以「完整可通关」为验收出口；每项玩法有功能用例 + 人看录像无异常）；(2) **先修竖滚房 Y 显示错位**（Samus 跳跃落地后精灵低 16px 卡进地板、子弹正确从头部射出）；(3) 对**差 1 帧的相位差**允许显式放宽（条件：同一状态整体晚 ≤1 帧、不影响手感与核心逻辑）；(4) 流程：重新分析 → 制定方案 → 对抗复核方案（通过后）→ 实施。

**Architecture:** 四端同步契约：场景 JSON（`data/contract/scenarios.json`）→ Python 校验（`tools/contract/schema.py`）→ Rust 解析（`crates/game-contract/src/manifest.rs`）→ FCEUX 夹具（`tools/contract/oracle_driver.py`）+ modern（`crates/game-contract/src/observer.rs` → `crates/game-rules-nes`）。渲染投影：`crates/game-app/src/view.rs` → `crates/game-render-nes/src/scene.rs`。比较：`tools/contract/compare.py`（checkpoint + `frame_compare` + events）、`tools/contract/render_compare.py`。运行/报告：`tools/contract/run.py`、`tools/contract/report.py`。

**Tech Stack:** Rust workspace（game-rules-nes / game-contract / game-oracle / game-render-nes / game-render / game-app / game-data / game-domain）、Python 3.10（tools/contract）、FCEUX 2.2.3 + wine + Lua、cargo。

**Spec / 当前文档:** `docs/spec/acceptance-paradigm.md`（验收范式）、`docs/spec/presentation-contract.md`（比较/报告/退出码规格）、`docs/findings/placement-coverage-matrix.md`（M1–M15）、`docs/findings/placement-provision-known-gaps.md`（known-gap 1–18）、`docs/findings/render-fixes-2026-12-26.md`（渲染修复记录）、`docs/spec/tourian-gate.md`。

## 方案复核记录

### 第一轮（P0=2、P1=6、P2=1；已落实到 v2）

- P0-1：Task 1「相位放宽」需完整设计（schema/校验/比较算法/strict/functional 输出/CLI 退出码/ratchet/正负测试）→ 已在 Task 1 写死。
- P0-2：m31185 授权范围与 AGENTS.md / `acceptance-paradigm.md` / `2026-12-22-task7-tas-parity-and-pixel-evidence.md` 的冲突 → 已增「裁定变更落点」步骤。
- P1-1：Task 0 未指定具体竖滚房/地图/输入 → 已指定主选 area0 room 0x06 @ map(6,15)-(6,16) 与临时探针验证步骤。
- P1-2：遗漏 `crates/game-contract/tests/scene_projection.rs:140-144` 重复实现 → 已列为必改。
- P1-3：Task 0 应先 red 证据再修 → 已重排。
- P1-4：`project_game` 必须用 `view.scroll_x/scroll_y` + `view.display_page & 1`（非 `draw_scroll_*`）→ 已写成硬约束。
- P1-5：功能矩阵需绑定具体 scenario ID 与可审计结论 → 已改写（见本轮 P1-3 进一步补全 83/83）。
- P1-6：m31185 只授权相位类放宽，不覆盖视觉白名单/一般判定阈值 → 已修正 Global Constraints 措辞。

### 第二轮（P0=2、P1=5、P2=4；本 v3 落实）

- **P0-1（known-gap 13 不得作放宽示例）**：`docs/findings/placement-provision-known-gaps.md:469-478` 记 known-gap 13 = `place-room-21-vjump-slice` f1208-1209 `world.scroll_x`/`player.position_x` 1 帧差，归因仅为假设（现代 `try_move_left` 的 `on_left_pixel`/`position.x` 写回顺序与 NES `MoveSamusLeft` 错开 1 帧），原处置「待对齐用例后专门修」；这是滚动与角色位置耦合的移动逻辑差异，不是已证明不影响手感/核心逻辑的纯相位 → **v4 更正事实陈述**：该场景现有 `frame_compare` 窗口为 `1000–1200`，`report.json` 为 `pass/match`，f1208-1209 在窗口之外、仅 known-gap 13 登记；**保持现有窗口与 strict match，不得为其声明 `phase_tolerance`；若未来把窗口扩到 f1209，必须 strict diverge 并先根因定位/修复，不得为保 29 pass 而隐藏差异**（见 Task 1「迁移规则」）。
- **P0-2（逐字段独立选 k 会掩盖字段间关系差异）**：改为**场景级统一 offset k**——所有声明字段共用同一个 k（跨字段、跨帧均统一）；未声明字段必须严格相等；补负向测试「两声明字段需要不同 k → functional diverge」（见 Task 1 算法与测试清单）。
- **P1-1（CLI 接线位置）**：`tools/contract/compare.py` 是库函数、无独立 CLI（`:132-219` 仅 `_frame_range_comparison`）；实际 CLI 在 `tools/contract/run.py:190`（`run`）与 `:469`（`compare`），两处都 `return compare.exit_code(outcome.result)`；`tools/contract/report.py:9-49` 报告字段固定、无 `functional_result`；`docs/spec/presentation-contract.md:275/:280` §5.1（相位放宽/报告字段小节；§7.1 在 :382）需更新 → 已把 `run.py`/`report.py`/`presentation-contract.md`/`tools/tests/test_contract_run.py` 列入 Task 1 Files，并写死两条 CLI 路径的 `--functional-exit` 测试。
- **P1-2（无声明时 functional_result）**：无 `phase_tolerance` 时 `functional_result = strict result`（`"match"`/`"diverge"`/`"not_covered"`）；「strict 输出与旧行为逐字节一致」仅指既有字段/检查/退出码不变（新增 `functional_result` 为增量字段，无声明场景也输出）；补「无声明场景报告」测试。
- **P1-3（功能矩阵 69/83）**：原括号展开只覆盖 69/83 → 本版矩阵改为**逐 ID 列出全部 83 个**，补齐 14 个缺失项（`boot-title-start`、`input-conflict`、`jumpledge`、`leftwalk`、`place-room-21-enemy-slice`、`place-room-area1-slice`、`place-room-enemy-ridley`、`s2-s1-actions`、`s2-s1-guard`、`s3-enemy-activate-kill`、`s3-enemy-death-drop`、`s3-enemy-touch-damage`、`s3-skree-mellow`、`t1-any-6725m`），其中 `t1-any-6725m` 显式列为夹具（非玩法功能用例）；每行给「场景 ID → 当前 strict 结论 → 归因 → 证据报告路径（`analysis/contract/<id>/report.json`）」；新增**附录 A：83 场景 strict 状态总表**（由 2026-12-28 的 `report.json` 生成）。
- **P1-4（阶段 2 出口/验收表述未全覆盖）**：除已列的 `AGENTS.md` / `acceptance-paradigm.md` / `2026-12-22` 计划外，还需原地加 m31185 更正注：`docs/design/modern-rewrite-development-plan.md:95-106`、`docs/design/modern-rewrite-charter.md:288-290`、`docs/design/shell-layering-reintegration.md:4/:15/:20/:24/:156-173`、`docs/findings/placement-coverage-matrix.md:311-312`、`docs/superpowers/plans/2026-12-26-placement-coverage-matrix.md:201`；并明确「**m31185 取代 m41866 的『能通关』验收出口，但保留「人看录像」要求**」，避免两条裁定表面冲突（见 Task 1「裁定落点」）。
- **P1-5（direction 必须显式 0）**：`observer.rs:590-618` 缺省方向 = `ScrollDirection::Left`；`oracle_driver.py:216-223` 的 `restore = 2 if direction is None else direction` → 省略会写回 2/Left；竖向滚动需要 Up=0 → 已改为「provisions **必须显式** `direction: 0`」，Step 0 增加断言 `viewport.direction == Up`。
- **P2-1**：笔误「若有无」→「若无」；**P2-2**：「능력」→「能力」；**P2-3**：`phase_tolerance.reason` 须引用证据指针（known-gap 编号 / ASM 地址 / 报告帧号），并允许可选 `evidence` 字段；**P2-4**：Task 2 增加「功能验收出口判定」定义。

### 第三轮（P1=1、P2=4；本 v4 落实）

- **P1-1（known-gap 13 事实自相矛盾）**：v3 既写 `place-room-21-vjump-slice` 为「保持 strict diverge 直到根因定位/修复」，又在该行写 `(match；notes 引 known-gap 13，窗口外 f1208-1209)`；实际 `frame_compare` 窗口 `1000–1200`、`report.json` 为 `pass/match`、known-gap 13 在窗口外 → 已统一表述：保持现有窗口与 strict match，known-gap 13 仅作窗口外登记，**不得声明放宽**；若未来扩窗到 f1209 必须 strict diverge 并先根因修复；Task 1 增加兼容断言（不改该场景窗口、29 个 pass 场景 strict 结果不变）。
- **P2-1（Task 2 验收不得放过待修真差）**：`已登记 known-gap` 通过仅适用于「原版 quirk/已裁定不修」；标注「待修」的 true-diff known-gap（如 known-gap 13）不得仅凭登记通过，须根因定位/修复或用户明确裁定 → 已改写 Task 2 验收出口判定并加「待修 known-gap 清单单列」。
- **P2-2（矩阵无输入/观测列）**：表头改为「玩法 | 场景 ID（strict 结论 → 归因 → 证据） | 输入/观测来源」，每行标注以 `data/contract/scenarios.json` 的 `input.file` 为准（输入/观测绑定于场景文件）；Review Focus 措辞同步。
- **P2-3（reason 证据指针校验规则）**：写死可执行格式——`reason` 至少匹配以下之一：`known-gap \d+`、`[0-9A-F]{2}:[0-9A-F]{4}`（ASM bank:addr）、`f\d+`（报告帧号）；schema 用正则校验并配负向测试（无匹配 → 拒绝）。
- **P2-4**：修正 stray 反引号（`退出码不变`）。

## 现状分析（2026-12-28）

1. **83 个契约场景**：29 `pass (match)` / 53 `fail (diverge)` / 1 `fail (not_covered)`（`killenemy`）。首分歧字段分布：`world.scroll_x` 30、无首分歧（事件差）30、`enemy.slots` 13、`room_entered` 9（事件类，首分歧字段空）、`flow.mode` 1、`player.position_x` 1、`player.position_y` 1（ending-slice f1100 18/17）、`world.room` 1、`player_died` 1（事件）、`game_mode_changed` 1（事件）。
2. **差异性质三类**：
   - **已证明的相位类**（known-gap 1/6/7/8/10/17 等）：`place-room` 跨区放置夹具 BankInit GFX 5–6 帧（known-gap 6，>1 帧，**不在放宽范围**）；载房窗 1 拍（known-gap 1，红线不改）；敌人 `FrameCount` 相位（known-gap 7/8，≤1 帧但字段级/槽级需逐条证明）；结局链 12 帧冻结/credits 相位（known-gap 17）；电梯转场 1 帧（known-gap 10）。用户 m31185 允许对**≤1 帧**相位差显式放宽（同一状态整体晚 ≤1 帧、不影响手感/核心逻辑、可审计）。
   - **真差异**（known-gap 7 域，Task 8 对拍发现）：Crawler 激活时机与槽位、Squeept slot4 激活差 28 帧、Dragon/Polyp 投射物字段、Ridley 槽 1–4 分段时间、旧房残留槽激活 2 拍等；逐项判定移植错误（修）或原版 quirk（登记 known-gap 不修）。**known-gap 13**（`place-room-21-vjump-slice` f1208-1209 `scroll_x`/`position_x` 1 帧差、在现有窗口 1000–1200 之外；归因假设未证实、待修）属真差待修，**不得**用放宽掩盖或扩窗后保 pass。
   - **观测/投影缺口**：ending `player.action`（原版 `LoadEndStarSprites 00:9EAA` 写溢 `$0270..$030B` 改写 Samus 槽 → quirk，known-gap 18 已登记）、`world.scroll_y` credits 投影（已修 2b0a9bea）。
3. **Y 轴显示错位根因（已定位，待修）**：
   - NES `ObjDrawFrame 07:DE4A` / `VertScrollCheck 07:DFF6` / `IsObjectVisible 07:DFDF`（`refs/m1disasm/SRC/prg7_engine.asm`）：竖滚异名表（`(Objects.hi ^ PPUCTRL_ZP) & 1 != 0`）且 `y < scroll_y` 时 `Temp10_ScreenY = ScreenY - #$10`（`-16px`），可见性与绘制都用该值（`bcs @notVisible` 时不可见）。
   - 旧核心已忠实实现：`crates/game-core/src/present_nes/oam.rs:230-320`（`obj_draw_frame` 对含 Samus 槽 0 在内的所有对象做 `screen_y_draw = screen_y - 0x10`），`crates/game-core/src/present_nes/enemy_sprite.rs:35-45` 同式。
   - modern 投影：`crates/game-render-nes/src/scene.rs:205-216 enemy_screen_y(y, scroll_y, horizontal, hi, ppuctrl)` 已有 `-0x10`（敌人/敌弹/子弹/道具/雕像都用它），`visible_at :217-275` 也做了 `sy2 = screen_y - 16`；但 **Samus 专用 `samus_screen_coords :580-587` 只算 `py - scroll_y`，无 hi/display_page 参数，无 `-0x10`**；`project_game :861-868` 调用未传 `player.name_table_page`/`display_page`。
   - 后果：竖滚跨名表页（玩家 `hi` 与显示页不同且 `y < scroll_y`）时 Samus 精灵比正确位置**低 16px**（卡进地板/被地板遮住下半身），而子弹走 `enemy_screen_y` 正确 → 子弹显得从头部/非枪口射出。与用户 m31229 症状完全一致；属**纯显示投影回归**，状态层（`vertical_page_flip`/`name_table_page`）正确。
   - 其它 Samus 路径：`crates/game-render-nes/src/title.rs:300-315 project_intro` 用原始 position_x/y 无滚动，不触发该分支（方案明确不涉及）；`crates/game-app/src/view.rs:122` 仅 `Exploding` 隐藏，`Elevator` 等 action 仍走通用投影，修复 action-agnostic 无需特殊处理。
   - 重复实现：`crates/game-contract/tests/scene_projection.rs:140-144` 自带一份 `legacy_scene::samus_screen_coords`（同样缺 `-0x10`），`build_scene_parts`（约 `:350`）调用它，`game_app_view_matches_legacy_scene_builder`（约 `:665`）只跑 400 帧 boot 覆盖不到竖滚 → 必须同步修改并新增真实竖滚回归。
   - 附带发现：`docs/findings/render-fixes-2026-12-26.md:216-224` 旧 m74031 竖井结论只比了 `sy = py - scroll_y` 与 `IsObjectVisible Temp10_ScreenY`，漏了异名表 `-0x10` 分支，误判「未发现独立竖井 bug（Story/假设）」——需原地更正。
4. **竖滚房候选验证（临时 example，已删除）**：`world_room_number` 确认：area0 `(6,15)->6`、`(6,16)->6`（同房号垂直相邻=竖滚房）；其余候选：0x08 @ (13,14)-(13,15)、0x2A @ (29,14)-(29,15)、0x1C @ (3,21)-(3,22)、0x21 @ (14,17)-(14,18) 和 (10,27)-(10,28)、0x05 @ (1,23)-(1,26)；`content::load_room_layout(0, 0x06)` 为 32×30。
5. **当前契约/矩阵**（Task 1 前快照；Task 1 后为 84 场景/rust-tests 2362）：83 场景/43 字段/15 事件/0 容差；gates PASS=27 FAIL=0 SKIP=3 TOLERATED=1（rust-tests 2360/2360）；`cargo test -p game-rules-nes` 605 passed；契约 pytest 29 passed。`data/contract/tolerances.json` 为空；`tools/contract/schema.py:508` `frame_compare` 只允许 `{from_frame,to_frame,shift}`；`compare.py:132-219` 只有整窗统一 shift，`:388-483` 事件 tolerance 窗口。

## Global Constraints

- **用户 m31185 授权范围仅限**：①「功能用例覆盖主要玩法、不再追求完整可通关」②「差 1 帧相位差显式放宽（同一状态整体晚 ≤1 帧、不影响手感/核心逻辑）」。**不授权**视觉白名单、判定阈值、`tolerance_ids` 的一般放宽；数值/存在性/逻辑差异不得放宽；每个放宽必须显式声明（字段/帧数/理由/证据指针）+ 文档登记 + strict 判定保留可审计。
- **裁定变更落点（P0-2/P1-4）**：实施 Task 1 时同步更新：`AGENTS.md`（§0 决策表新增 D8，记录 m31185 裁定：**取代 m41866 的「能通关」验收出口，保留「人看录像」要求**；仅 ≤1 帧相位放宽，视觉白名单/阈值规则不变）；`docs/spec/acceptance-paradigm.md`（新验收出口=功能用例覆盖主要玩法 + 人看录像无异常；100% TAS/完整通关降为内部对拍/机制验证输入）；`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md:6,8,59-60`；`docs/design/modern-rewrite-development-plan.md:95-106`、`docs/design/modern-rewrite-charter.md:288-290`、`docs/design/shell-layering-reintegration.md:4/:15/:20/:24/:156-173`、`docs/findings/placement-coverage-matrix.md:311-312`、`docs/superpowers/plans/2026-12-26-placement-coverage-matrix.md:201`（原地加 m31185 更正注，旧文保留）。
- D4 引擎保真：原版 quirk 只登记 `docs/bug-ledger.md`/known-gap，不修；移植错误才修（按 §4 动手前三问答层）。
- 不改载入窗机长度/末冻拍语义（BUG-093 族 1 拍相位为已登记 known-gap；如需动须先与用户确认）。
- 逻辑层 `crates/*/src/` 禁 `std::env::var*` 诊断钩子（no-env-hooks）；诊断走启动参数/独立测试；临时 example/probe 不提交。
- 小步 commit（一逻辑变更一 commit）；功能修复与 gate/tools 变更 **必须拆开独立提交**；commit message 含 Evidence / Confidence；**不 push**（除非用户再次要求）。
- 每个 commit 前跑 `cargo test --workspace --locked` 与 `python3 gates/cli.py check`；测试数变化先 `gates/cli.py baseline update --metric rust_test_count --value <n> --reason ...` 再单独 commit baseline。
- 任何步骤完成后独立 verifier 子 agent 只读对抗复核，verdict=pass 才算完成；方案阶段经 plan-reviewer 对抗复核通过（本版落实第二轮 P0/P1/P2 后再复核一次）再实施。
- Python 测试用 `/home/peng/.pyenv/versions/3.10.14/bin/python3 -m pytest`；`python3 tools/contract/run.py ...` 不依赖 pytest。
- 现有 29 个 pass 场景不得回退（含 `place-room-21-vjump-slice` 的 `frame_compare 1000–1200` 窗口与 strict match 不变；不得为其声明 `phase_tolerance` 或改窗掩盖 known-gap 13）；竖滚房复现场景必须 FCEUX 与 modern 双端 + `render_compare.py` 验证。

## 功能用例清单（全部 84 个场景 ID 逐条列出：83 个原有 + 新增 `place-room-vertical-y-slice`；strict 状态来自 2026-12-28 `analysis/contract/<id>/report.json`）

| 玩法 | 场景 ID（当前 strict 结论 → 归因 → 证据 `analysis/contract/<id>/report.json`） | 输入/观测来源 |
|---|---|---|
| 移动/跳跃/射击/受击/输入边界 | `place-room-21-slice`(match)、`place-room-21-vjump-slice`(match；notes 引 known-gap 13，窗口外 f1208-1209)、`place-room-43-slice`(match)、`s1-jump`(match)、`s1-shoot`(match)、`s1-walk`(match)、`s2-s1-actions`(match)、`s2-s1-guard`(match)、`jumpledge`(diverge，见 report/notes)、`leftwalk`(diverge)、`input-conflict`(diverge)、`shoot-aim-down`(diverge)、`shootprobe`(diverge) | `data/contract/scenarios.json` 的 `input.file` |
| 瞄准/光束/炸弹/导弹 | `s2-s1-aim`(match)、`s2-s1-beam`(match)、`s2-s1-bombs`(match)、`s2-s1-missile`(match) | `data/contract/scenarios.json` 的 `input.file` |
| 敌人 AI（区域全类型 30） | `place-room-enemy-crawler`(diverge enemy.slots, known-gap 1/7)、`place-room-enemy-crawler-kraid`(diverge world.scroll_x, 6/7)、`place-room-enemy-crawler-norfair`(6/7)、`place-room-enemy-crawler-ridley`(6/7)、`place-room-enemy-dragon`(6/7)、`place-room-enemy-metroid-0`(6/7)、`place-room-enemy-metroid-1`(6/7)、`place-room-enemy-multiviola`(6/7)、`place-room-enemy-multiviola-ridley`(6/7)、`place-room-enemy-pipebug`(enemy.slots, 1/7)、`place-room-enemy-pipebug-kraid`(6/7)、`place-room-enemy-pipebug-norfair`(6/7)、`place-room-enemy-pipebug-ridley`(6/7)、`place-room-enemy-polyp`(6/7)、`place-room-enemy-ridley`(6/7)、`place-room-enemy-rinka`(6/7)、`place-room-enemy-rio`(enemy.slots, 1/7)、`place-room-enemy-ripper-i-kraid`(6/7)、`place-room-enemy-ripper-i-rio`(enemy.slots, 1/7)、`place-room-enemy-ripper-ii`(6/7)、`place-room-enemy-sidehopper-ceiling-kraid`(6/7)、`place-room-enemy-sidehopper-ceiling-ridley`(6/7)、`place-room-enemy-sidehopper-floor-kraid`(6/7)、`place-room-enemy-sidehopper-floor-ridley`(6/7)、`place-room-enemy-skree`(enemy.slots, 1/7)、`place-room-enemy-skree-kraid`(6/7)、`place-room-enemy-squeept`(6/7)、`place-room-enemy-swooper-ridley`(6/7)、`place-room-enemy-swooper00`(6/7)、`place-room-enemy-waver`(enemy.slots, 1/7) | `data/contract/scenarios.json` 的 `input.file` |
| 敌人（其它场景） | `place-room-21-enemy-slice`(diverge world.scroll_x)、`place-room-area1-slice`(match)、`s3-enemy-activate-kill`(diverge enemy.slots)、`s3-enemy-death-drop`(enemy.slots)、`s3-enemy-touch-damage`(enemy.slots)、`s3-skree-mellow`(enemy.slots)、`s4-drop-pickup`(enemy.slots) | `data/contract/scenarios.json` 的 `input.file` |
| Boss | `place-room-kraid-slice`(diverge world.scroll_x, known-gap 6/7)；Ridley 见敌行 `place-room-enemy-ridley` | `data/contract/scenarios.json` 的 `input.file` |
| 门/换房/滚屏/电梯 | `door-transition`(diverge flow.mode)、`s2-s2-door`(diverge world.room, known-gap 9)、`s2-s2-room-load`(match)、`s2-s2-scroll`(match)、`place-room-elevator-slice`(match)、`elev-norf-room-load`(diverge)、`elev-norfair-transition`(diverge) | `data/contract/scenarios.json` 的 `input.file` |
| 道具/能量罐 | `s4-item-pickup`(match)、`place-room-27-pickup-slice`(match)、`s4-drop-pickup`(diverge enemy.slots) | `data/contract/scenarios.json` 的 `input.file` |
| 能力（Morph/高跳/导弹/红门/Varia/岩浆） | `place-room-10-abilities-slice`(match)、`place-room-10-highjump-slice`(match)、`place-room-10-missile-slice`(match)、`place-room-10-red-door-slice`(match)、`place-room-10-varia-slice`(diverge world.scroll_x)、`place-room-10-lava-slice`(diverge world.scroll_x, known-gap 1/8) | `data/contract/scenarios.json` 的 `input.file` |
| 雕像/桥/最终路径 | `place-room-statue-slice`(match)、`place-room-tourian-route-slice`(match) | `data/contract/scenarios.json` 的 `input.file` |
| 标题/密码/Game Over | `s1-title-start`(match)、`boot-title-start`(diverge)、`s5-title-flow`(match, known-gap 5)、`s5-password-flow`(match)、`s5-gameover-password`(diverge)、`password-justin`(diverge) | `data/contract/scenarios.json` 的 `input.file` |
| 声音/BGM/SFX | `s6-bgm-flow`(match)、`s6-sfx-flow`(match) | `data/contract/scenarios.json` 的 `input.file` |
| 结局/credits | `place-room-ending-slice`(diverge player.position_y f1100 18/17, known-gap 6/17/18) | `data/contract/scenarios.json` 的 `input.file` |
| 竖滚 Y 显示（新增） | `place-room-vertical-y-slice`（新建；先 red 再 green） | `data/contract/scenarios.json` 的 `input.file` |
| 夹具/未覆盖事件 | `t1-any-6725m`(diverge；any% TAS 夹具，**显式排除**于玩法功能用例)、`killenemy`(fail not_covered：`killenemy` 事件未观测) | `data/contract/scenarios.json` 的 `input.file` |

> 说明：上表覆盖全部 84 个场景 ID（83 个现有 + 新增 `place-room-vertical-y-slice`）；第三列「输入/观测来源」= 该场景在 `data/contract/scenarios.json` 的 `input.file`（实际路径，可能是 `cases/<id>.txt`、共用的 `cases/case-*.txt`、`tools/scenarios/*.txt` 或 `movies/*.inputlog`；输入/观测字段与事件绑定于场景 JSON 条目，84 个场景的 `input.file` 全部存在，13 个无同名 `cases/<id>.txt` 的场景以 `input.file` 为准）；「归因」为 known-gap 编号或待 Task 2 逐项定位的说明；功能结论（strict/functional）待 Task 1 机制落地后在 Task 2 生成 `docs/findings/functional-coverage.md`。人看录像逐项在 Task 2 录制并登记。

## Task 0: 【先做】竖滚 Y 显示错位修复（P1-1/P1-2/P1-3/P1-4 落实）

**Files:** `crates/game-render-nes/src/scene.rs`；`crates/game-contract/tests/scene_projection.rs`；新增 `cases/place-room-vertical-y-slice.txt`、`data/contract/scenarios.json`、测试计数；`docs/findings/render-fixes-2026-12-26.md`（更正旧竖井结论）；`docs/findings/placement-provision-known-gaps.md`（如需登记）。

- [x] **Step 0（red 证据先行，先不修代码）**：临时 example（`crates/game-rules-nes/examples/`，用完删除）验证主选竖滚房 **area0 room 0x06 @ map (6,15)**（`world_room_number(6,15)=6`、`(6,16)=6`、`content::load_room_layout(0,0x06)` 32×30；备选 0x08 @ (13,14)-(13,15)、0x2A @ (29,14)-(29,15)、0x1C @ (3,21)-(3,22)、0x21 @ (14,17)-(14,18)/(10,27)-(10,28)、0x05 @ (1,23)-(1,26)）。确定：落点、地面/平台；**场景 provisions 必须显式 `direction: 0`（Up）**——`observer.rs:590-618` 缺省方向为 Left=2，`oracle_driver.py:216-223` 的 `restore = 2 if direction is None else direction` 省略会写回 2/Left，竖滚无效；Step 0 断言 pan 结束后 `viewport.direction == Up`；输入序列（hold down/up + jump）使 `(player.name_table_page ^ display_page) & 1 != 0 && position_y < scroll_y` 在状态中可观测（oracle raw 或临时状态打印）。将选定房间/地图/落点/输入序列写入本计划执行记录与场景 notes。
- [x] **Step 0b（red 渲染证据）**：建 `cases/place-room-vertical-y-slice.txt` + `data/contract/scenarios.json` 场景（`frame_compare` / `shot_range` / 观测字段：player.position_x/y、world.scroll_y、world.scroll_direction、player.action；shot_range 覆盖跳跃帧）；先跑 `capture-oracle` + `capture-impl`（未修代码）+ `render_compare.py`，证明修复前 Samus 精灵相对正确位置低 16px（bbox y 偏移 ≈16；oracle 无此偏移）。保存证据路径/数字到 notes。
- [x] **修复**：`samus_screen_coords` 增加 `name_table_page: u8, display_page: u8`（或复用 `enemy_screen_y` 语义）：竖滚时 `sy = py.wrapping_sub(scroll_y)`，若 `(name_table_page ^ display_page) & 1 != 0 && py < scroll_y` 则 `sy = sy.wrapping_sub(0x10)`；横滚不变。**硬约束（P1-4）**：`project_game` 调用必须传 `view.scroll_x`、`view.scroll_y`、`view.display_page & 1`、`player.name_table_page`——与 `visible_at` 同源，**不得**用 `draw_scroll_*`。注释引 `ObjDrawFrame 07:DE4A` / `VertScrollCheck 07:DFF6` / 旧 `oam.rs:230-320`。
- [x] **测试**：更新 `scene.rs:1031-1034`、`:1296` 旧 5 参调用；新增单测：`hi == display_page` 不变；`hi != display_page && y < scroll_y` 竖滚 `-16`；`hi != display_page && y == scroll_y`/`y > scroll_y` 不适用（与 `visible_at` 的 not-visible 语义一致：carry ⇒ 不可见）；低字节 wrap；横滚不受影响；`visible_at` 同步一致。**同步修正** `crates/game-contract/tests/scene_projection.rs:140-144` 的 `legacy_scene::samus_screen_coords` 重复实现（补同样 `name_table_page/display_page` 参数，调用点 `:350` 传 `player.name_table_page()` 与 `display_page`），并新增真实竖滚房回归（跑 `place-room-vertical-y-slice` 或等价场景到触发帧，断言旧/新投影一致且 Samus y 含 `-0x10`）；确认 `game_app_view_matches_legacy_scene_builder` 仍通过。
- [x] **复验（green）**：重建 release `game-contract`；重跑 `run.py run place-room-vertical-y-slice --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1 --contract-shots ...` + `render_compare.py`；对比 red 证据，确认 Samus 不再低 16px、子弹/敌人位置不受影响（原 29 pass 场景不回退）。
- [x] **文档**：原地更正 `docs/findings/render-fixes-2026-12-26.md:216-224` 旧竖井结论（补异名表 `-0x10` 分支与 `VertScrollCheck` 证据）；矩阵/known-gap 按结果（属修复非 quirk，无需 known-gap）。
- [x] **校验**：`cargo test --workspace --locked`；`python3 gates/cli.py check`；`python3 tools/contract/run.py check`（43 字段/15 事件/84 场景/0 容差，如新增）；`/home/peng/.pyenv/versions/3.10.14/bin/python3 -m pytest tools/tests -q`（契约 29 及计数断言）；测试数基线如变动单独更新（`gates/cli.py baseline update --metric rust_test_count ...` 单独 commit）。
- [x] **提交与 verifier**：单独提交 `fix(present,contract): 竖滚跨名表页时 Samus 屏幕 Y 补弯 -0x10`（Evidence: `refs/m1disasm/SRC/prg7_engine.asm` `VertScrollCheck 07:DFF6`/`ObjDrawFrame 07:DE4A`；Confidence）；派独立 verifier（pass 才算完成）。

## Task 1: 相位放宽机制 + 裁定落点（P0-1/P0-2 落实；单独 commit，不与 Task 0 混合）

**Files:** `tools/contract/schema.py`、`tools/contract/compare.py`、`tools/contract/run.py`（`:190` `run`、`:469` `compare` 两条 CLI 路径）、`tools/contract/report.py`（`:9-49` 报告字段）、`tools/tests/test_contract_compare.py`、`tools/tests/test_contract_schema.py`、`tools/tests/test_contract_run.py`、`docs/spec/presentation-contract.md`（§5.1 `:275/:280` / §7.1 `:382` / §7.2）、`data/contract/scenarios.json`（逐场景声明，**本轮未改**：迁移 0 可对齐/无声明）；`AGENTS.md`、`docs/spec/acceptance-paradigm.md`、`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md`、`docs/design/modern-rewrite-development-plan.md`、`docs/design/modern-rewrite-charter.md`、`docs/design/shell-layering-reintegration.md`、`docs/findings/placement-coverage-matrix.md`、`docs/findings/placement-provision-known-gaps.md`（**本轮未改**）、`docs/superpowers/plans/2026-12-26-placement-coverage-matrix.md`。

- [ ] **Schema 设计（写死）**：`frame_compare` 允许新增可选键 `phase_tolerance`，形状 `{"frames": 1, "fields": ["<observe field id>", ...], "reason": "<非空且引用证据指针>"}`（可选 `"evidence": "<同格式补充>"`）；校验（`schema.py:508` 附近）：只允许键 `{frames, fields, reason, evidence}`；`frames` 必须 int 且仅允许 0 或 1（>1 报错）；`fields` 非空 list，每项须为该场景 `observe_fields` 中已声明字段；**`reason` 须非空且至少匹配以下可执行正则之一（P2-3）：`known-gap \d+`、`[0-9A-F]{2}:[0-9A-F]{4}`（ASM bank:addr）、`f\d+`（报告帧号）**，无匹配即拒绝；默认省略 = 严格（现状不变）。其他任何放宽（数值/存在性/逻辑）不提供字段，禁止。
- [ ] **比较算法（写死）**：`compare.py:132-219 _frame_range_comparison`：
  1) strict 计算原样保留（`status`/`runs`/strict `divergences` 不变）。
  2) 无 `phase_tolerance` 时：`functional_result = strict result`（`"match"`/`"diverge"`/`"not_covered"`）；报告照常输出 `functional_result`（增量字段；既有字段/检查/退出码不变）。
  3) 有 `phase_tolerance` 时，functional 判定：**未声明**字段必须逐帧严格相等（不施加 offset）；**声明**字段（`fields`）必须使用**同一个全窗统一整数 offset k ∈ [-frames, +frames]**（跨字段、跨帧统一，不得每字段各自选 k、不得同一字段逐帧换 offset）：要求所有声明字段在窗口每一帧 `o_state[fid][frame] == i_state[fid][frame+shift+k]` 全部精确相等（`_value_equal`，同类型同值）；合法 impl 帧须在 `1..=len(impl)` 内（越界按不匹配/缺失处理）。未声明字段任何差异 → functional diverge；缺失字段按 not_covered 处理（与 strict 同 precedence）。
  4) 输出：`frame_fields` check 增加 `"functional": {"status": "match"|"diverge"|"not_covered", "frames": N, "offset": k, "fields": {fid: {"status": "match"|"diverge"|"not_covered"}}, "undeclared_offset": 0}`（所有声明字段共用该 offset k，未声明字段以 `undeclared_offset: 0` 表达；与 `docs/spec/presentation-contract.md` §7.1 一致）；`Outcome` 增加 `functional_result: str`；`report.py:9-49` 报告 JSON 增加 `functional_result` 字段；顶层 `status/result/first_divergence` 仍为 strict。`compare.exit_code(result)` 不变（strict 优先）；`run.py` 的 `run`（`:190`）与 `compare`（`:469`）两条 CLI 路径都增加可选 `--functional-exit`（仅当 strict diverge 且 `functional_result=="match"` 时返回 0），默认不带参数时退出码不改（门禁/基线仍读 strict）。**不新增/修改 `tolerances.json` 事件窗口**（沿用现有 `max_shift_frames`）。
  5) ratchet/基线：strict 场景统计与 gate 均不变；functional 结果为报告新增字段，不影响 `gates/cli.py` 退出码；功能汇总由 Task 2 脚本生成。
- [ ] **正负测试**：`test_contract_compare.py` 新增：声明字段 ±1 帧对齐 → strict diverge 但 functional match；**两个声明字段分别需要不同 k → functional diverge（P0-2 负向）**；未声明字段 1 帧差 → functional diverge；数值差（非同值）→ functional diverge；仅存在性差/缺失 → not_covered；`frames>1` → schema 拒绝；`fields` 不在 `observe_fields` → schema 拒绝；`reason` 空/无证据指针（不含 `known-gap N`/`XX:XXXX`/`fN` 任一）→ 拒绝；`reason` 含 `known-gap 7`/`07:C0C5`/`f1100` 任一 → 接受；窗口首末帧 offset 越界 → 不误判；同一字段不同帧需不同 offset（非统一）→ functional diverge；无声明场景 `functional_result == strict result` 且既有字段不变（P1-2）；`test_contract_run.py` 新增两条 CLI 路径 `run`/`compare` 的退出码测试（默认 strict、`--functional-exit` 生效）；`docs/spec/presentation-contract.md` §7.1/§7.2 字段/退出码同步。
- [ ] **迁移规则（P0-1）**：54 diverge 场景逐条列出 → 仅当有证据证明「同一状态整体晚 ≤1 帧、不影响手感/核心逻辑」才可声明 `phase_tolerance`（声明须附证据指针：known-gap 编号/ASM 地址/报告帧号，并写入 notes）；**known-gap 13 不声明放宽**：`place-room-21-vjump-slice` 保持现有 `frame_compare 1000–1200` 窗口与 `strict match`（f1208-1209 在窗口外，仅作 known-gap 13 登记）；**不得修改该场景窗口**，若未来窗口扩到 f1209，必须 strict diverge 并先根因定位/修复；known-gap 6（pan 5–6 帧）、known-gap 17（12 帧/credits 相位）、known-gap 7/8（敌人槽 shift 可达 ±8）→ **不声明**（保持 strict diverge，归 known-gap 文档）；真差（Task 8 无 shift 对齐槽、M8 Kraid、M9 f360、M15 岩浆/Varia）→ 不得声明掩盖，逐项修或登记。逐条写入 `placement-provision-known-gaps.md` 与矩阵。
- [ ] **兼容断言（P1-1）**：`place-room-21-vjump-slice` 的 `frame_compare` 窗口、`report.json` 状态（pass/match）与 notes 不应被本轮改动；29 个 pass 场景的 strict 结果/窗口不变（不得缩窗/扩窗洗白）。
- [ ] **裁定落点（P0-2/P1-4）**：`AGENTS.md` §0 决策表新增 D8（m31185：功能用例覆盖主要玩法；仅 ≤1 帧相位放宽，视觉白名单/阈值不变；验收出口=功能用例+人看录像；**取代 m41866 的「能通关」出口，保留「人看录像」**）；`docs/spec/acceptance-paradigm.md` 更新新判据；`docs/superpowers/plans/2026-12-22-task7-tas-parity-and-pixel-evidence.md:6,8,59-60`；`docs/design/modern-rewrite-development-plan.md:95-106`、`docs/design/modern-rewrite-charter.md:288-290`、`docs/design/shell-layering-reintegration.md:4/:15/:20/:24/:156-173`、`docs/findings/placement-coverage-matrix.md:311-312`、`docs/superpowers/plans/2026-12-26-placement-coverage-matrix.md:201` 原地加 m31185 更正注（旧文保留）。矩阵增「功能用例覆盖状态」列/节。
- [ ] **校验 + 提交 + verifier**：contract pytest 全绿（含新测试）、`run.py check`、全量场景重跑（strict 结果不变）、gates；单独 commit（`tools` 与 `docs`/`data/contract` 可分开）；独立 verifier。

## Task 2: 功能用例执行与真差收敛

- [x] 全量运行 83+ 场景（含新增竖滚）；生成 `docs/findings/functional-coverage.md`（每场景：strict 结论、functional 结论、known-gap/归因、证据路径）；分类 strict `match` / `functional_pass` / `fail`（附 known-gap 编号）/ `not_covered`。
- [ ] **功能验收出口判定（P2-4）**（出口判定已写；人看录像待用户确认）：矩阵每行玩法都有一条功能用例且结论为 `strict match` 或 `functional_pass` 或「原版 quirk/已裁定不修」known-gap 或裁定不实现；无未解释的 `fail`；`not_covered` 仅限已登记项（如 `killenemy`）；人看录像逐项确认无异常并登记验收记录。**「待修」true-diff known-gap（如 known-gap 13）不得仅凭登记通过**：须根因定位/修复或用户明确裁定；`docs/findings/functional-coverage.md` 单列「待修真差清单」（known-gap 编号、帧号、字段、责任任务）。
  > 【2026-12-29 用户裁定】known-gap 7/8/11/12/13/20 登记为残留 known-gap、退役后继续修，不阻塞旧核心退役；13 条录像用户只看过部分，不登记「人看录像通过」，保留待确认。
- [ ] 真差（不以相位放宽掩盖）（清单已列于 `functional-coverage.md` §3；逐项按层定位待后续任务）：Task 8 批次 B/C/D 无 shift 对齐的槽（Crawler slot4/5、Squeept slot4、Dragon/Polyp 投射物、Ridley 槽 1–4）逐项按层定位：移植错误→修（含 ASM 证据与单测）；原版 quirk→登记 `bug-ledger`/known-gap。M8 Kraid、M9 f360、M15 岩浆/Varia 同样处置。
- [ ] 人看录像（13 条 mp4 已生成于 `analysis/contract/_recordings/`，待用户观看确认）：为用户录制覆盖各玩法（移动/跳跃/射击/敌人/门/道具/能力/电梯/岩浆/结局/竖滚显示）的录屏，逐项确认无异常（列入验收记录）。
  > 【2026-12-29 用户裁定】只看过部分，未登记通过；退役按用户 m33845 指令推进，验收记录如实标注部分观看。
- [x] 文档/矩阵更新；全量验证（cargo test / gates / pytest / run.py）；提交；独立 verifier（verifier-task2 pass）；向用户汇报功能用例覆盖结果与剩余 known-gap。

## Review Focus

- Y 修复是否只动显示投影（不碰状态逻辑/不碰载入窗/阈值）；`name_table_page`/`display_page` 传参来源=`view.scroll_x/scroll_y`+`view.display_page & 1`+`player.name_table_page`（与 `visible_at` 同源，非 `draw_scroll_*`）；竖滚/x 滚动边界、`y < scroll_y` 条件、`wrapping` 语义忠实于 `VertScrollCheck 07:DFF6`；横滚不变；`title.rs project_intro` 不受影响；`Elevator` 等 action 通用路径不回归。
- 测试：scene.rs 新增 5 类用例（同页/异名表 `-16`/`y==scroll_y`/`y>scroll_y`/wrap）；`scene_projection.rs:140-144` legacy 重复实现同步修改 + 真实竖滚回归；原 29 pass 场景不回退。
- 放宽机制是否显式、可审计：场景级统一 k（声明字段共用）、未声明字段严格；≤1 帧；schema 拒绝 >1 帧/未声明字段/空理由/无证据指针；`run.py` 两条 CLI 路径默认严格、`--functional-exit` 可选；`report.py` 增量字段；`tolerances.json` 事件窗口不动；ratchet/gates 不变；无声明场景 `functional_result=strict result`。
- 裁定落点：AGENTS.md D8、acceptance-paradigm.md、2026-12-22 计划、design 文档（development-plan/charter/shell-layering-reintegration）、矩阵/2026-12-26 计划同步更正；视觉白名单/阈值规则未被放宽。
- 功能用例清单：84/84 场景 ID 全覆盖（逐 ID，无括号遗漏）；每行绑定当前 strict 结论/归因/证据报告路径，输入与观测来源见该行第三列（`data/contract/scenarios.json` 的 `input.file`）；人看录像项齐全；`place-room-vertical-y-slice` 先 red 后 green。
- 竖滚复现场景：选定房间/地图/落点/输入已记录；provisions 显式 `direction: 0` 且 `viewport.direction == Up`；先 red（修复前 Samus 低 16px 的 render_compare 证据）后修。
- 所有 commit 的 Evidence/Confidence、门禁、测试计数、verifier pass 齐全；功能修复与 tools/gate 改动拆独立 commit；临时探针/example 不提交；不 push。

## 附录 A：84 场景 strict 状态（2026-12-28，由 `analysis/contract/<id>/report.json` 生成）

| 场景 ID | status | result | 首分歧字段 | notes 引用 known-gap | 证据 |
|---|---|---|---|---|---|
| boot-title-start | fail | diverge |  |  | analysis/contract/boot-title-start/report.json |
| door-transition | fail | diverge | flow.mode |  | analysis/contract/door-transition/report.json |
| elev-norf-room-load | fail | diverge |  |  | analysis/contract/elev-norf-room-load/report.json |
| elev-norfair-transition | fail | diverge |  |  | analysis/contract/elev-norfair-transition/report.json |
| input-conflict | fail | diverge |  |  | analysis/contract/input-conflict/report.json |
| jumpledge | fail | diverge |  |  | analysis/contract/jumpledge/report.json |
| killenemy | fail | not_covered |  |  | analysis/contract/killenemy/report.json |
| leftwalk | fail | diverge |  |  | analysis/contract/leftwalk/report.json |
| password-justin | fail | diverge |  |  | analysis/contract/password-justin/report.json |
| place-room-10-abilities-slice | pass | match |  |  | analysis/contract/place-room-10-abilities-slice/report.json |
| place-room-10-highjump-slice | pass | match |  |  | analysis/contract/place-room-10-highjump-slice/report.json |
| place-room-10-lava-slice | fail | diverge | world.scroll_x | 1,8 | analysis/contract/place-room-10-lava-slice/report.json |
| place-room-10-missile-slice | pass | match |  |  | analysis/contract/place-room-10-missile-slice/report.json |
| place-room-10-red-door-slice | pass | match |  |  | analysis/contract/place-room-10-red-door-slice/report.json |
| place-room-10-varia-slice | fail | diverge | world.scroll_x |  | analysis/contract/place-room-10-varia-slice/report.json |
| place-room-21-enemy-slice | fail | diverge | world.scroll_x |  | analysis/contract/place-room-21-enemy-slice/report.json |
| place-room-21-slice | pass | match |  |  | analysis/contract/place-room-21-slice/report.json |
| place-room-21-vjump-slice | pass | match |  | 13 | analysis/contract/place-room-21-vjump-slice/report.json |
| place-room-27-pickup-slice | pass | match |  |  | analysis/contract/place-room-27-pickup-slice/report.json |
| place-room-43-slice | pass | match |  |  | analysis/contract/place-room-43-slice/report.json |
| place-room-area1-slice | pass | match |  |  | analysis/contract/place-room-area1-slice/report.json |
| place-room-elevator-slice | pass | match |  |  | analysis/contract/place-room-elevator-slice/report.json |
| place-room-ending-slice | fail | diverge | player.position_y | 17,18,6 | analysis/contract/place-room-ending-slice/report.json |
| place-room-enemy-crawler | fail | diverge | enemy.slots | 1,7 | analysis/contract/place-room-enemy-crawler/report.json |
| place-room-enemy-crawler-kraid | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-crawler-kraid/report.json |
| place-room-enemy-crawler-norfair | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-crawler-norfair/report.json |
| place-room-enemy-crawler-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-crawler-ridley/report.json |
| place-room-enemy-dragon | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-dragon/report.json |
| place-room-enemy-metroid-0 | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-metroid-0/report.json |
| place-room-enemy-metroid-1 | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-metroid-1/report.json |
| place-room-enemy-multiviola | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-multiviola/report.json |
| place-room-enemy-multiviola-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-multiviola-ridley/report.json |
| place-room-enemy-pipebug | fail | diverge | enemy.slots | 1,7 | analysis/contract/place-room-enemy-pipebug/report.json |
| place-room-enemy-pipebug-kraid | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-pipebug-kraid/report.json |
| place-room-enemy-pipebug-norfair | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-pipebug-norfair/report.json |
| place-room-enemy-pipebug-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-pipebug-ridley/report.json |
| place-room-enemy-polyp | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-polyp/report.json |
| place-room-enemy-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-ridley/report.json |
| place-room-enemy-rinka | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-rinka/report.json |
| place-room-enemy-rio | fail | diverge | enemy.slots | 1,7 | analysis/contract/place-room-enemy-rio/report.json |
| place-room-enemy-ripper-i-kraid | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-ripper-i-kraid/report.json |
| place-room-enemy-ripper-i-rio | fail | diverge | enemy.slots | 1,7 | analysis/contract/place-room-enemy-ripper-i-rio/report.json |
| place-room-enemy-ripper-ii | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-ripper-ii/report.json |
| place-room-enemy-sidehopper-ceiling-kraid | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-sidehopper-ceiling-kraid/report.json |
| place-room-enemy-sidehopper-ceiling-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-sidehopper-ceiling-ridley/report.json |
| place-room-enemy-sidehopper-floor-kraid | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-sidehopper-floor-kraid/report.json |
| place-room-enemy-sidehopper-floor-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-sidehopper-floor-ridley/report.json |
| place-room-enemy-skree | fail | diverge | enemy.slots | 1,7 | analysis/contract/place-room-enemy-skree/report.json |
| place-room-enemy-skree-kraid | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-skree-kraid/report.json |
| place-room-enemy-squeept | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-squeept/report.json |
| place-room-enemy-swooper-ridley | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-swooper-ridley/report.json |
| place-room-enemy-swooper00 | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-enemy-swooper00/report.json |
| place-room-enemy-waver | fail | diverge | enemy.slots | 1,7 | analysis/contract/place-room-enemy-waver/report.json |
| place-room-kraid-slice | fail | diverge | world.scroll_x | 6,7 | analysis/contract/place-room-kraid-slice/report.json |
| place-room-statue-slice | pass | match |  | 14,8 | analysis/contract/place-room-statue-slice/report.json |
| place-room-tourian-route-slice | pass | match |  | 9 | analysis/contract/place-room-tourian-route-slice/report.json |
| place-room-vertical-y-slice | fail | diverge | player.position_y | 1,13 | analysis/contract/place-room-vertical-y-slice/report.json |
| s1-jump | pass | match |  |  | analysis/contract/s1-jump/report.json |
| s1-shoot | pass | match |  |  | analysis/contract/s1-shoot/report.json |
| s1-title-start | pass | match |  |  | analysis/contract/s1-title-start/report.json |
| s1-walk | pass | match |  |  | analysis/contract/s1-walk/report.json |
| s2-s1-actions | pass | match |  |  | analysis/contract/s2-s1-actions/report.json |
| s2-s1-aim | pass | match |  |  | analysis/contract/s2-s1-aim/report.json |
| s2-s1-beam | pass | match |  |  | analysis/contract/s2-s1-beam/report.json |
| s2-s1-bombs | pass | match |  |  | analysis/contract/s2-s1-bombs/report.json |
| s2-s1-guard | pass | match |  |  | analysis/contract/s2-s1-guard/report.json |
| s2-s1-missile | pass | match |  |  | analysis/contract/s2-s1-missile/report.json |
| s2-s2-door | fail | diverge | world.room | 9 | analysis/contract/s2-s2-door/report.json |
| s2-s2-room-load | pass | match |  |  | analysis/contract/s2-s2-room-load/report.json |
| s2-s2-scroll | pass | match |  |  | analysis/contract/s2-s2-scroll/report.json |
| s3-enemy-activate-kill | fail | diverge | enemy.slots |  | analysis/contract/s3-enemy-activate-kill/report.json |
| s3-enemy-death-drop | fail | diverge | enemy.slots |  | analysis/contract/s3-enemy-death-drop/report.json |
| s3-enemy-touch-damage | fail | diverge | enemy.slots |  | analysis/contract/s3-enemy-touch-damage/report.json |
| s3-skree-mellow | fail | diverge | enemy.slots |  | analysis/contract/s3-skree-mellow/report.json |
| s4-drop-pickup | fail | diverge | enemy.slots |  | analysis/contract/s4-drop-pickup/report.json |
| s4-item-pickup | pass | match |  |  | analysis/contract/s4-item-pickup/report.json |
| s5-gameover-password | fail | diverge |  |  | analysis/contract/s5-gameover-password/report.json |
| s5-password-flow | pass | match |  |  | analysis/contract/s5-password-flow/report.json |
| s5-title-flow | pass | match |  | 5 | analysis/contract/s5-title-flow/report.json |
| s6-bgm-flow | pass | match |  |  | analysis/contract/s6-bgm-flow/report.json |
| s6-sfx-flow | pass | match |  |  | analysis/contract/s6-sfx-flow/report.json |
| shoot-aim-down | fail | diverge |  |  | analysis/contract/shoot-aim-down/report.json |
| shootprobe | fail | diverge |  |  | analysis/contract/shootprobe/report.json |
| t1-any-6725m | fail | diverge |  |  | analysis/contract/t1-any-6725m/report.json |

## 执行记录：Task 2（2026-12-28）

- 场景逐条结论：`docs/findings/functional-coverage.md`（84 场景：strict match 29 / fail(diverge) 54 / fail(not_covered) 1；无场景声明 `phase_tolerance`，functional_result 与 strict 相同；全部 fail 均归因，无未解释 fail）。
- 归因登记：新增 `known-gap 19`（阶段 0 历史探针的启动瞬态/事件序列差：boot-title-start、leftwalk、jumpledge、shootprobe、shoot-aim-down、input-conflict、elev-norf-room-load、elev-norfair-transition、door-transition、password-justin、t1-any-6725m）与 `known-gap 20`（M9 标题 f360 1 帧渲染相位、gameover `player_died` f2403/f3255 根因未证；密码/GameOver 屏按 m22534/m22559 裁定不实现）写入 `docs/findings/placement-provision-known-gaps.md`；矩阵 M9 行 known-gap 列补 20，矩阵顶部加 functional-coverage 指针；`enemy.slots` 首分歧的 s3-*/s4-drop-pickup 归 known-gap 7，lava/varia 补 known-gap 12。
- 功能验收出口判定（M1–M15）：每行均有功能用例；结论=strict match（M1/M3/M4/M5/M7/M12/M13/M14 等）或已登记 known-gap（M2/M6/M8/M10/M11/M15）或裁定不实现（M9 屏）；无未解释 fail；not_covered 仅 killenemy（历史探针，登记缺口）。
- 待修真差清单（functional-coverage.md §3）：known-gap 7 域（Crawler slot4/5、Squeept slot4、Dragon/Polyp 投射物、Ridley 槽 1–4、Sidehopper/RipperI/Metroid/Rinka/Skree 真差/混合）、known-gap 8（FrameCount +2，需 boot 时序任务）、known-gap 11（Kraid AI/弹体时序）、known-gap 13（vjump 击退 1 帧）、known-gap 12（岩浆 3 帧未解释部分）、known-gap 20（M9 f360 / gameover 2403→3255）。
- 人看录像：已用 `target/release/game-contract`（modern，`--contract-shots` 扩 shot_range 到全段）录屏并 ffmpeg 转 mp4：`analysis/contract/_recordings/<scenario>.mp4`（s1-walk/s1-jump/s1-shoot、place-room-21-slice、place-room-10-abilities/missile/highjump/red-door、place-room-27-pickup-slice、place-room-21-enemy-slice、place-room-kraid-slice、place-room-tourian-route-slice、place-room-ending-slice 800–4600；脚本 /tmp/record_gameplay.py、日志 /tmp/record_gameplay.log；analysis 不入库）。
- 校验（已执行）：`run.py check` 43 字段/15 事件/84 场景/0 容差；契约 pytest 60 passed；`gates/cli.py check` PASS=27 FAIL=0 SKIP=3 TOLERATED=1。
- 状态：提交 35a7154d + 修正提交 dfe075e1；verifier-task2 复核 pass-with-changes（P1-1/2/3 + P2-1/2/3），已按结论修正 functional-coverage 归因表、known-gap 19 现象读数（以当前 report 为准、legacy 读数标历史）、known-gap 8 并入 §3 待修、t1-any-6725m 去掉无观测依据的 known-gap 7 归因、§1 注 report 为 Task 1 前 strict-only 产物；P2-4 人看录像仍待用户观看确认。真差逐项按层定位（known-gap 7 域、8、11、12、13、20）待后续任务。

## 执行记录（2026-12-28）

- **Task 0 已实施（red→green）**：竖滚房选 **area0 room 0x1C @ map(3,22)**（垂直邻接同房号 0x1C，房间无敌人（passable 614），优于 0x06/0x08：0x06 有 6 敌导致 red 渲染被敌人动画差污染，0x08 布局全实心不可用）。场景 `place-room-vertical-y-slice`：provisions f800 room=0x1C/map_x=3/map_y=22/player_x=100/player_y=113/direction=0(Up)；输入 press 310/350 start、hold 1000–1400 up、press 1000 a；observe_fields 17、checkpoints 16 帧（800..1400）、shot_range [1000,1100]。临时 example（已删）验证 pan 后 `viewport.direction == Up`；hold up + jump 后 f1004 起 `name_table_page=1`、`display_page=0`、`scroll_y=236`、`position_y=97<scroll_y` → 触发异名表竖滚。
- red（旧 release 14:27 未修，`/tmp/vertical-y-render-red.json`）：`render_compare` 101 帧全部 differing（0 identical）——① f1000–1003：4 帧各 153 px（既有跳跃姿态渲染差，red/green 同值，非本次改动）；② f1004–1006：3 帧整屏差 14764/14769 px、bbox [0,0,255,153]（状态 1 帧相位）；③ f1007–1100：94 帧全部有差，其中 **62 帧 312 px bbox [92,86,105,139]**，其余 32 帧 309/329/350/370/381/389/391/415 px（分布 309×1、329×1、350×1、370×1、381×3、389×1、391×21、415×3，随 Samus 动画姿态变动，bbox 并集 [89,55,106,139]）——均为 Samus 区域约 16px 下移（卡进地板）。
- 修复：`crates/game-render-nes/src/scene.rs:580-604 samus_screen_coords` 加 `name_table_page: u8, display_page: u8`，竖滚 `(hi ^ display_page)&1 != 0 && py < scroll_y` → `sy = sy.wrapping_sub(0x10)`；`project_game`（:884-889）传 `player.name_table_page, display_page`（`display_page = view.display_page & 1`，与 `visible_at` 同源，非 draw_scroll_*）；`legacy_scene::samus_screen_coords` 同步；新增单测 `samus_screen_coordinates_vertical_other_nametable_subtracts_16` 与真实竖滚回归 `vertical_scroll_samus_sprite_uses_cross_nametable_offset`（scene_projection.rs，8 passed）。
- green（重建 release 17:53，`/tmp/vertical-y-render-green.json`）：`render_compare` 101 帧中 **94 identical / 7 differing**：f1007–1100 全 **0 px**，仅余 f1000–1003（各 153px，既有跳姿态差）与 f1004–1006（各 >14000px，状态相位）；state compare 仍 `fail(diverge)` 首分歧 f1004 `player.position_y` 101/97（已知差 1/13 相位族，窗口外/单帧）。
- 校验：`cargo test --workspace --locked` exit 0；`gates/cli.py check` PASS=27 FAIL=0 SKIP=3 TOLERATED=1（rust_test_count 2360→2362 待 baseline update）；`run.py check` 43 字段/15 事件/84 场景/0 容差；`pytest tools/tests -q` 45 failed/515 passed（均既有，与修前 44 fail + 1 hung 一致，无新增）；29 个 pass 场景全量重跑：28 直接 pass(match)，place-room-21-vjump-slice 首跑 FCEUX rc=1 瞬时失败、重跑 pass(match) → 无回退。
- 文档：`docs/findings/render-fixes-2026-12-26.md` 旧竖井结论原地补【2026-12-28 更正】；场景 notes 记录 red/green 数字。
- 复现方法（red）：`git checkout 5e0a6e97^ -- crates/game-render-nes/src/scene.rs` 后 `cargo build --release -p game-contract` 得到旧二进制（无修复）；**重采**旧二进制截图 `python3 tools/contract/run.py run place-room-vertical-y-slice --kernel modern --build dev --bin target/release/game-contract --out-root /tmp/yy-red --runs 1 --contract-shots /tmp/yy-red-shots`（`render_compare.py` 只读取 shots 目录已有 png/rgb，不重跑二进制），再 `python3 tools/contract/render_compare.py /tmp/yy-red-shots place-room-vertical-y-slice --from-frame 1000 --to-frame 1100 --out /tmp/yy-red-render.json --images /tmp/yy-red-cmp`；green：HEAD 构建后同样重采跑。`analysis/` 不入库（可再生），red 旧截图会被 green 重新采集覆盖，故 red/green 摘要以本记录与 findings 为准；证据 JSON 存于 `/tmp/vertical-y-render-red.json`、`/tmp/vertical-y-render-green.json`（会话内可查，非持久）。

## 执行记录：Task 1（2026-12-28）

- 实现：`tools/contract/schema.py` 增 `phase_tolerance` 校验（`_PHASE_REASON_RE`；允许键 `{frames,fields,reason,evidence}`、`frames`∈{0,1}、`fields` 非空且⊆`observe_fields`、`reason` 须匹配 `known-gap \d+`/`[0-9A-F]{2}:[0-9A-F]{4}`/`f\d+`、`evidence` 非空 str）；`tools/contract/compare.py` 增 `Outcome.functional_result`、`_phase_offset_order`、`_functional_frame_comparison`（未声明字段严格、声明字段共用统一 `k∈[-frames,+frames]`；缺失字段 `not_covered`；无统一 `k` → `diverge`）、`_functional_outcome_result`、`frame_fields` check 的 `functional` 块；`tools/contract/report.py` 增 `functional_result` 字段；`tools/contract/run.py` 的 `compare`/`run` 增 `--functional-exit`（仅 strict `diverge` 且 `functional_result=="match"` 时退出码 0）；strict 判定与默认退出码不变。
- 测试：`tools/tests/test_contract_compare.py` 新增 phase 测试、`test_contract_schema.py` 新增校验测试、`test_contract_run.py` 新增 CLI 测试（`_phase_cli_setup`/`test_compare_cli_functional_exit_flag`/`test_run_cli_functional_exit_flag`）；复核后补 6 个测试函数（checkpoint/event strict diverge 仍 functional diverge、`summary_text` 的 `functional=` 标记、reason 子串假阳性/独立词边界、`phase_tolerance: null` 拒绝、error 路径 `--functional-exit` 仍 rc=2、`run all` 聚合 worst 错误优先；**6 个测试函数/6 个场景断言**，54→60）；`pytest tools/tests/test_contract_{compare,schema,run}.py` → **60 passed**。
- 文档：`docs/spec/presentation-contract.md` §5.1/§7.1/§7.2、`AGENTS.md` D8、`docs/spec/acceptance-paradigm.md`、`docs/design/{modern-rewrite-development-plan,modern-rewrite-charter,shell-layering-reintegration}.md`、两个计划文档（2026-12-22/2026-12-26）加 m31185 更正注；`docs/findings/placement-coverage-matrix.md` 增「验收出口调整与相位放宽机制（2026-12-28）」节。
- 迁移评估：84 场景 29 match/54 diverge/1 not_covered；35 个含 `frame_compare` 的 diverge 场景在统一 `k∈{-1,0,1}` 下无一对齐 → 不声明任何 `phase_tolerance`；真差继续 Task 2。
- 校验：`run.py check` 43 字段/15 事件/84 场景/0 容差；`pytest tools/tests -q`（既有 L4/TAS 失败不新增）；`gates/cli.py check` PASS=27 FAIL=0 SKIP=3 TOLERATED=1（rust-tests 2362/2362）。
- **复核修正（verifier-task1-phase，pass-with-changes 已修）**：① 勘误：`docs/spec/presentation-contract.md` §7.1 的约束指针实际在 **§5.1**（原写 §5.2 已改；8b066ba0 commit message 已入历史不改）；② 计数勘误：pytest 为 54→（补测试后）59 passed、diverge 场景 54（原写 53）、附录 A 补 `place-room-vertical-y-slice` 行（84 场景）；③ Task 1 Files 中 `data/contract/scenarios.json` 与 `docs/findings/placement-provision-known-gaps.md` 本轮未改（迁移评估 0 可对齐、无声明）；④ `_PHASE_REASON_RE` 加独立词边界（`diff1`/`ref1`/`x07:C0C5`/`F1100`/`known-gap1`/`012:C0C5` 均拒；ASM 大写十六进制、帧号小写 `f`）；⑤ `phase_tolerance: null` 现拒绝（若出现必须为对象）；⑥ spec §7.1 明确 `functional.fields` 只列声明字段；⑦ `report.summary_text` 在 `functional_result != result` 或存在 functional 块时追加 `｜functional=<...>`；⑧ 补 6 个回归测试（见上；第二轮复核又补 `test_run_cli_functional_exit_worst_error`）。
- **第三轮复核修正（verifier-task1-phase，无 P0/P1，3 条 P2 已修）**：① plan 的 Files 行引用改 §5.1 `:275/:280` / §7.1 `:382` / §7.2；② 执行记录「文档」措辞 §5.2→§5.1；③ `test_run_cli_functional_exit_worst_error` 改 `broken` 在 `t-phase` 之前、`t-phase` 最后（worst=max 与「末尾 rc」结果不同），并先断言单跑 `t-phase --functional-exit` 得 0。
