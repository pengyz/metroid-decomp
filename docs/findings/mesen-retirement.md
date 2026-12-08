# Mesen2 退役清理（#445）

> 【2026-12-08】Mesen2 已退役：它不是真值（无法跑到 TAS 结局）；对拍/判等的活跃 oracle 一律用
> **FCEUX 2.2.3（Windows/Wine）**。本清单只对「活跃 oracle 入口」做切换或 fail-closed；
> 历史 findings 中的 Mesen 读数与结论按纪律保留原文，不作判等依据。

## 1. 可复跑计数

```bash
python3 tools/mesen_refs.py --check   # 分类计数
python3 tools/mesen_refs.py --json    # 逐条 (文件:行, 分类)
```

当前（HEAD 工作树）：**1958 条引用 / 分类**：

| 分类 | 条数 | 说明 |
|---|---:|---|
| docs_findings | 490 | 历史证据，保留原文 |
| docs_other | 299 | 其他文档（历史说明/交接） |
| docs_spec | 127 | 规格（含历史 Mesen 口径说明） |
| docs_design | 83 | 设计（含历史 Mesen 口径） |
| docs_knowledge | 84 | 跨会话知识（历史） |
| tooling | 331 | 其余工具引用（历史路径/注释/缓存键/交叉校验产物） |
| retired_runner | 123 | `scenario_run.py` / `tas_replay_diff.py`（仅 `--emu mesen` 显式时执行） |
| tests | 76 | 测试夹具/断言 |
| other | 345 | 资产/场景/脚本等 |

`tools/mesen_refs.py` 的分类规则写死在 `classify()`：
`tools/tests/`→tests；`docs/findings|spec|design|knowledge/` 各自成类；
`tools/` 下 `scenario_run.py`/`tas_replay_diff.py`→retired_runner，其余→tooling。

## 2. 活跃 oracle 入口（切换或 fail-closed）

| 入口 | 位置 | 处置 |
|---|---|---|
| TAS 真值校验 manifest | `tools/tas_authenticity.py:51-75` | 默认 oracle 改 **FCEUX 2.2.3**（`METROID_ORACLE` 可覆盖；全缺失时 `AuthError` fail-closed，不静默回退 Mesen） |
| AccuracyCoin 采集 | `tools/oracle/accuracycoin/run_accuracycoin.py:40-56` | `--mesen` 默认 `None`；未显式传参即退出并打印「Mesen2 已退役…用 fceux_oracle」，**fail-closed** |
| 场景运行器 | `tools/scenario_run.py:67-84,1386-1410` | 默认腿已切 FCEUX；`--emu mesen` 才运行（缺二进制 fail-loud，不静默回退） |
| TAS 双侧对比 | `tools/tas_replay_diff.py:63-70,952` | 默认 `--emu fceux`；`--emu mesen` 仅交叉校验 |

`tools/l4_diff_run.py`、`tools/sem*.py`、`tools/movie_ref/*` 的 `mesen` 命中为历史产物路径/注释，
不改变对拍判据；L4 判据入口已是 `tools/l4_fceux_judge.py`（FCEUX 参考帧）。

## 3. 历史证据的标注

不删除任何历史 findings/规格；在仍在被当作「运行说明」阅读的 5 篇文档顶部加了退役横幅
（`docs/methodology.md`、`docs/spec/tas-replay-authenticity.md`、`docs/spec/oracle-verification-chain.md`、
`docs/spec/l4-fceux-rerecord.md`、`docs/design/tas-alignment-refactor.md`）。其余文档按「历史证据保留原文」处理，
统一以本文件为裁决：**Mesen 读数/截图/轨迹不得作为对拍真值**。

## 4. 行为零变

- TAS 2400（`python3 tools/parity.py tas --frames 2400 --start 28`）：首分歧 `f467 $0405` 5B；
  同窗口用 `tools/tas_replay_diff.py replay --emu fceux --start 28` 为 `f468 8B`（两条腿的 `start` 语义不同，见 `docs/spec/oracle-axes.md`）
- L4：172 cells / 22 match / 150 diff / 0 blocked（`tools/l4_fceux_judge.py`）
- `pytest tools/tests`：基线（clean HEAD）**41 failed / 288 passed**；本卡提交后复跑 **41 failed / 292 passed**
  （+4 = 新增 `test_mesen_refs.py`；失败集合与基线逐条相同；`test_l4_matrix::test_reuse_refused_*` 在提交前因
  工作树脏被 l4 判「matrix 落盘时工作树脏」拒跑，提交后干净树已恢复 1 passed）。
- `python3 gates/cli.py check`：PASS=25 FAIL=0 SKIP=3 TOLERATED=1（17.53s；rust_test_count 1420 高于基线 1411 仅 WARN）。
- `tas_authenticity.py selftest`：PASS；新增 `tools/tests/test_mesen_refs.py` 4 条通过。
- 本卡只改 `tools/` 与 `docs/`；`crates/`、`gates/` 零改动。
