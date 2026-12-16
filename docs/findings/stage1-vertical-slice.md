# 阶段 1 现代内核第一竖切：读数与复核记录

各工作包/任务完成后由独立 verifier 以证伪立场复核；只有 verdict=pass 才视为步骤完成（AGENTS §5、阶段 1 计划 Global Constraints）。

## WP1.1（Task 1 `architecture-boundary` 门禁 + Task 2 领域/呈现值对象）

### Task 1 `574148e7`（门禁单独提交）

- 独立 verifier `v-wp1-gate` 复核：**VERDICT: pass（无阻断）**。
- 读数：`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`architecture-boundary` PASS（strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0）；`dependency-direction` PASS（crates=12 edges=17 path_edges=12 violations=0 unknown_crates=0 manifest_errors=0）；`python3 -m pytest tools/tests/test_architecture_boundary.py -q` 7 passed；`cargo test -p game-domain` 16 passed；`gates/cli.py report-only --gate dependency-direction` PASS。
- 证据锚：基线 `data/status/architecture_boundary_legacy_baseline.json` 为 2026-12-16 快照（684 条 / 2058 次），`data/status/architecture_boundary_allowlist.json` 初始为空；`gates/cli.py` 依赖表/子表解析修改、`gates/README.md` 门禁清单同步；`crates/game-domain/src/world.rs` `0xFFFF`→`u16::MAX`。
- 非阻断记录（后续随任务需要处理）：`DEP_FORBIDDEN["game-present-nes"]` 未反向禁止 game-sim/game-tools/pack-tool；禁用标识符按 token 子串匹配有误报风险；白名单 schema 校验较宽；`write_baseline` 的 snapshot 写死；基线未校验路径落在 `LEGACY_DIRS`；schema 测试缺白名单豁免 strict 与全覆盖依赖方向验证。

### Task 2 `607c3d05`（领域/呈现值对象 + `game-sim` 骨架）

- 独立 verifier `v-wp11` 复核：**VERDICT: pass（无阻断）**（Task 1 + Task 2 同批 WP1.1 复核）。
- 读数：`cargo test -p game-domain` 20 passed、`-p game-present` 2 passed、`-p game-sim` 0 passed；`cargo test --workspace` 1570 passed（基线 1570；1564→1570 留痕于 `baseline_history.jsonl`）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`layer-ledger` PASS（entries=12 crates=12 min_n_min=3）；`architecture-boundary` strict_hits=0、`dependency-direction` violations=0。
- 验证要点：`game-domain` 零依赖；`game-present` 只依赖 `game-domain`；`game-sim` 只依赖 `game-domain`+`game-data`；strict 目录零 NES 概念命中（变异 `vram` 标识符命中、新 crate 加 `game-core` 依赖、present 引后端均被门禁/测试捕获）；`RoomLayout::cell` 越界返回 None、`is_passable` 越界 false；`Buttons::none` 无按键。
- 计划勾选：Task 1 Steps 1–8、Task 2 Steps 1–6 已勾选（Step 5/6 在 verdict=pass 后记账）。

## WP1.3 Task 3 `731cebc2`（`game-sim` 房间内容加载器）

- 独立 verifier `v-wp13-content` 首轮对草稿 `3a9eac96` 判 **fail**（2 阻断）：
  1. 调色板属性语义与旧核心不符：`attr == room_palette` 时应按旧 `UpdateAttrib` 直接返回（保留该格已有调色板组），草稿却写回房间调色板；
  2. 越界结构索引、元 tile 截断、列裁剪、`passable` 阈值与 `attr & 3` 掩码的变异抽验存活（测试未覆盖这些守卫）。
- 修复（`731cebc2`，父 `dbf124d6`）：`overlay_structure` 改 `palette: Option<u8>`，仅 `attr != room_palette` 时写 `attr & 3`；`empty_cells` 初始网格按旧 `InitTables` 填 tile 255、调色板组 `base_attr & 3`；删除冗余列守卫与未使用变量；新增 7 个回归测试（房 9 全网格调色板逐格对照旧核心 `room9_attrib_table` 实测 64 B 属性表、阈值 159/160、初始填充/调色板组、同调色板保持旧组、`attr & 3` 掩码、越界结构索引跳过后继续、元 tile 截断与整块列越界）；规格 §5 与计划 Task 3 文字同步旧核心语义（结构流直接按行头解析而非 `parse_structure`）。
- 独立 verifier `v-wp13-content` 复审 `731cebc2`：**VERDICT: pass（无阻断）**；变异抽验全部被捕获（同调色板写回、结构索引/元 tile `.get` 删除、`tile_passable` 160→161、`attr & 3` 删除、初始 `&3` 删除、填充 255→0 均变红）；房 9 属性表 64 B 与旧核心实测逐项一致（默认 palette 分布 {1:136, 3:768, 0:56}）。
- 读数：`cargo test -p game-sim` 13 passed；`cargo test --workspace` 1583 passed（1576→1583 为 +7 回归测试）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0；dependency-direction crates=12 edges=17 path_edges=12 violations=0；rust_test_count 1583/基线 1583）；`layer-ledger` PASS（entries=12 crates=12 min_n_min=3）；`trace-diff` TOLERATED（已知 `l3-samus-move3`）。
- 非阻断记录：外层 `if column >= TILE_COLUMNS` 为防御性冗余（逐格越界检查已兜底）；裸 worktree 缺少未跟踪资产时门禁读数需注入主树只读资产；`baseline_history.jsonl` 保留 1576→1583 的真实演进记录。

## WP1.2（Task 4 标题 / 开始语义状态机）

### Task 4 `e83f1e7c`

- 独立 verifier `v-wp12-flow2` 复核：
  - 首轮（`80cf0aa8`）**VERDICT: fail**（唯一阻断 B1：提交误把计划 Task 6 Step 3 从未勾选改成已勾选；Task 4 代码/测试/基线/门禁均无阻断）。
  - 修复：Task 6 Step 3 改回 `[ ]`，amend 为 `e83f1e7c`；对 `e83f1e7c` 复审 **VERDICT: pass（无阻断）**。
- 读数：`cargo test -p game-sim` 20 passed（flow 7 + content 13）；`cargo test --workspace` 1590 passed（+7 测试，基线 1583→1590）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058；dependency-direction crates=12 edges=17 path_edges=12 violations=0；rust_test_count 1590/1590；trace-diff 既有 TOLERATED `l3-samus-move3`）。
- 复核要点：相位常量 7/7/3/2/207 与 oracle f1..7…f312..350 对齐；下一 tick 前进/同 tick shortcut/StartTransition 2 tick/StartMenu 仅确认一次/PowerOn 忽略 START 均核对；7 项变异（INTRO_FADE 207→206、shortcut 延后、PowerOn shortcut、StartMenu 无 START、去沿判定、去 started latch、START_TRANSITION 2→1）全被测试捕获。
- 计划 Task 4 Steps 1–5 勾选（Step 4/5 在 verdict=pass 后记账）。
