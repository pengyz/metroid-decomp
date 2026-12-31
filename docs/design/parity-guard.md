# B 迁移守卫：`parity_guard` 一键双跑与回退判据

> 目标：B 类“分层/接口迁移”每次改动后，用**一条命令**同时跑 TAS 与 L4，
> 再把结果与金值/改前树逐项比对；任何硬指标变化直接 rc=1，要求回退。
> 本文只定义守卫用法与判据，不改现有门禁、不改金值、不改 crates。

> 【2026-12-31 更正：去 NES 保真 + Task 6 门禁退役】`parity_guard` 的 TAS/L4 余额比较为保真期历史方案；`l4` 等已从 `GATES` 退役，本守卫不再作现行验收门，仅作取证参考。

## 0. 结论速览

```bash
python3 tools/parity_guard.py                 # 当前树：TAS + L4 + tests
python3 tools/parity_guard.py --before-ref HEAD   # 当前树 vs 干净 worktree 的改前树
python3 tools/parity_guard.py --skip-tests     # 只跑 TAS/L4（tests 降为软门）
python3 tools/parity_guard.py --selftest       # 比对逻辑的负例自测
```

硬门（任一不同 ⇒ `rc=1`，迁移提交必须回退）：

| 面 | 指标 | 金值 | 来源 |
|---|---|---|---|
| TAS | 首分歧 frame / field / diff_bytes | `467` / `$0405` / `5` | `tools/parity.py tas --frames 2400 --start 28`；`docs/spec/f467-divergence.md` |
| L4 | cells / match / diff / blocked | `172` / `22` / `150` / `0` | `shots_fceux/gen1/matrix.json`（FCEUX gen1，`tools/l4_fceux_judge.py`） |
| tests | `cargo test -q --workspace` | rc=0 | 与 `gates/cli.py` 的 `rust-tests` 同口径 |

`--skip-tests` 时 tests 显示 `SKIP`，`hard_gate=false`，仅 TAS/L4 决定 rc；
这只能用于本地快速迭代，**不能作为 B 迁移的合入证据**。

## 1. 一条命令做了什么

`tools/parity_guard.py`：

1. 调 `python3 tools/parity.py tas --frames 2400 --start 28 --json-out …`，
   读 `compare.first_divergence` 的 `frame/field/diff_bytes`；
2. 调 `python3 tools/parity.py l4 --json-out …`，读 `summary` 的
   `cells/match/diff/blocked`；
3. 调 `cargo test -q --workspace`（可用 `--skip-tests` 跳过）；
4. 与内置金值逐项比较，打印 `AFTER/BEFORE/DIFFS/GUARD`；
5. `rc=0` 才表示“可继续迁移”；否则打印每个差异项。

示例（当前 HEAD，带 `--before-ref HEAD`，2026-12-04 实测）：

```
GOLDEN TAS {'frame': 467, 'field': '$0405', 'diff_bytes': 5} | L4 {'cells': 172, 'match': 22, 'diff': 150, 'blocked': 0}
AFTER  TAS {'frame': 467, 'field': '$0405', 'diff_bytes': 5} | L4 {'cells': 172, 'match': 22, 'diff': 150, 'blocked': 0}
BEFORE HEAD TAS {...同...} | L4 {...同...}
TESTS PASS (hard=yes)
GUARD: PASS
```

实测耗时：仅当前树约 25s；`--before-ref`（含改前 L4 重生成）约 52s。

## 2. `--before-ref <ref>` 的语义

- 用 `git worktree add --detach <tmp>/wt <ref>` 建干净树；
- 把 `rom/`、`movies/`、`assets/`、`shots/`、`shots_fceux/`、`refs/`、`analysis/`、`data/`、`tools/mesen2/`
  的**文件逐项** symlink 进 worktree（worktree 里可能已有空目录，整目录 symlink 会拿不到 ROM/Mesen）；
- **不链接 `shots_rust`**：改前树自己跑
  `python3 tools/l4_diff_run.py run-all --skip-emu --allow-dirty` 重生成截图；
- 再跑同一 `parity.py tas/l4`，与当前树逐项比较；
- 结束后 `git worktree remove --force` 并删临时目录。

注意：`l4_diff_run` 在存在已知差异（当前 150 diff）时返回 rc=1，这不是工具崩溃；
守卫只接受 rc=0/1，并要求 `shots_rust/matrix.json` 已生成；rc=2/缺图才算环境失败。

## 3. rc 语义

| rc | 含义 | 动作 |
|---|---|---|
| 0 | 全部硬门 = 金值；若带 before，before/after 逐项一致 | 可继续迁移 |
| 1 | 任一硬门不同或 tests 失败 | **回退迁移提交**；用 `DIFFS` 定位 |
| 2 | 工具/环境失败（worktree、parity、l4 生成） | 先修环境，不可当“通过” |

守卫不自动回退、不改 git；它只给“是否必须回退”的机械判据。

## 4. 回退判据

出现以下任一情况，迁移提交必须回退到上一个通过 `parity_guard` 的 commit：

1. TAS 的 `frame`、`field`、`diff_bytes` 任一变化；
2. L4 的 `cells/match/diff/blocked` 任一变化；
3. `cargo test --workspace` rc≠0（且未显式 `--skip-tests`）；
4. 带 `--before-ref` 时 before/after 逐项比较出现任何差异（即使 after 仍等于金值）。

**禁止**通过以下方式收绿：修改 `data/status/` 金值、修改 `gates/` 阈值、
改 `parity_guard.py` 的内置金值、在失败时无条件 `--skip-tests`。
迁移卡若确需改变金值，必须单独立项并说明证据，不走本守卫。

## 5. 自测（比对逻辑负例）

`python3 tools/parity_guard.py --selftest` 跑三组：

- 三指标等于金值 ⇒ rc=0；
- `tas.diff_bytes` 5→6 ⇒ rc=1，`DIFFS` 打印 `tas.diff_bytes: got=6 want=5`；
- `l4.match` 22→21 ⇒ rc=1。

这是守卫自身的负例；真实迁移的回退演练还应跑一次
`--before-ref` 并在迁移提交上确认 rc 由 0→1（或直接 revert 后 rc 回 0）。

## 6. 与现有门禁的关系

- 本工具是**迁移期守卫**，不替代 `gates/cli.py check`；
- `tests` 选 `cargo test -q --workspace` 而不是 `-p legacy-core`：后者会跑
  `ability_pickup`，对本地 `assets/metroid.pack` 的 `sprite.data` 段有额外依赖；
  workspace 口径与 `gates/cli.py::gate_rust_tests` 一致；
- L4 使用已固定的 `shots_fceux/gen1` 参考代（#342），守卫不重采 FCEUX；
  采样代变化是另一张任务卡；
- TAS 使用现有 `movies/lordtom-metroid-100p.inputlog`，不重录影片。

## 7. 边界

- 只覆盖 `tas`（2400 帧、start28）与 `l4`（172 格）两个面；不覆盖全片 120540 帧；
- 不替代 `#345/#348` 的像素归因，也不判断 L4 diff 的“内容/调色板/相位”分类；
- `--before-ref` 会构建并运行改前树，耗时随机器增长；CI 中建议只在迁移 PR 手工跑；
- 本工具不写 `data/status/`、不改 `gates/`、不改 crates。

## 8. 复跑命令

```bash
cd /home/peng/workspace/metroid-decomp
python3 tools/parity_guard.py --selftest
python3 tools/parity_guard.py --before-ref HEAD --json-out /tmp/parity-guard-before.json
python3 tools/parity_guard.py --json-out /tmp/parity-guard.json
python3 gates/cli.py check
```

期望：guard rc=0；`check` 的 `SUMMARY: PASS=25 FAIL=0 SKIP=3 TOLERATED=1`（#372 已把
`dependency-direction` 转阻断门，PASS 由 24 变 25）。
