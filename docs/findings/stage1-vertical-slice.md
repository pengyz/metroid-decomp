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
