# f468 根修：首 GameEngine 迭代 FC 相位对齐（#336，否证交）

> 结论：**FC 纪元对齐能修掉 f468 的 8B，但 L4 从 171/172 掉到 66/172，不能作为修复落地**。
> 根因不在 FC 数值本身，而在 L4 golden 属于 Mesen 腿（FC 纪元 0），把 Rust 改成 FCEUX 纪元
> （首 GE 调用 FC=184）会与全部 L4 快照的相位脱钩。按卡面第 5 条负结果收口。

## 1. 改前（clean HEAD 复现，A 级）

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out analysis/verify/336/a --allow-rust-missing --start 28 --emu fceux
# 基线用 #323 已落盘的 clean-HEAD 产物（同一 start 口径）
python3 tools/fceux_compare.py --emu-frames analysis/verify/323/fceux2400/emu-traces/frames.jsonl \
  --rust-states analysis/verify/323/fceux2400/rust.state.jsonl --start 28 --end 2400 \
  --lag-ledger analysis/verify/324/lagframes.tsv --out analysis/verify/336/compare-before.json
```

改前四组（`compare-before.json`）：raw 2362/1917 首 f467 `$0405` 5B；anchor 2362/**1922** 首 **f468 8B**（slot4/5
`data05` 0x1A↔0x42、`data09` 0↔1，即整组反相）；anchor_phase 同 anchor；anchor_phase_lag
2342/1903、跳 25 帧。

## 2. 改法（只动 FC 初值，禁奇偶分支）

`crates/game-core/src/frame/engine.rs`：`FrameEngine` 加 `engine_fc_epoch_aligned: bool`；
新增 `run_main_loop_iter()`，在**首次** `MAIN_ROUTINE==3` 的主循环体入口把
`FrameCount` 置为 **184**（FCEUX 首 GameEngine 调用读到的值，见 #327：帧末 185/调用 184），
之后由 tick 尾的 `inc FrameCount` 自然推进到 185；不写 `(slot^FC)` 分支、不改 `F3AA`/槽序。
两处主循环体调用点（AwaitNmi 唤醒拍、MainLoop 拍）改走该函数。diff 仅 +17 行（已在否证后回退）。

## 3. 改后读数（同命令，A 级）

| 组 | 改前 | 改后 |
|---|---|---|
| raw | 2362/1917，首 f467 `$0405` 5B | **2362/1920，首 f467 `$0415` 5B** |
| anchor | 2362/1922，首 **f468 8B** | **2362/1614，首 f686 `$0405` 6B** |
| anchor_phase | 同 anchor | 2362/1614，首 f686 |
| anchor_phase_lag | 2342/1903 | 2342/**1596**，首 f686 |

- **f468 的 8B 消失**（anchor 首分歧从 f468 推到 f686），说明「首 GE FC 奇偶」这条因果链是真的。
- raw 反而多 3 帧分叉（1920 vs 1917）：Rust 仍比 FCEUX 早一帧进入 GameEngine（Rust f466/467 vs
  FCEUX f467/468），raw 同号比较必然在 f467 看到「Rust 已写、FCEUX 未写」，卡面「raw 不差于 1917」
  未达。

## 4. L4 回归（判定性，A 级）

```
python3 tools/l4_diff_run.py run-all --allow-dirty
# 用例 21 · 采集点格 172 ｜ match 66 · diff 106 · blocked 0 ｜ pass 66/172
```

矩阵落 `shots_rust/matrix.json`（本题快照 `analysis/verify/336/l4-matrix-after.json`）。
#330 同方向改动是 50/172，本次 66/172，仍远低于基线 171/172（唯一既有 diff 为
`case-mechanism-input-conflict f674`）。

**机制解释**：L4 的 emu 侧 golden 来自 Mesen 腿（Mesen FrameCount 纪元 0、首 GE 帧号与 FCEUX
相差 12，见 #321/#327）；把 Rust 改成 FCEUX 纪元后，Rust 与 Mesen 快照的帧相位整体错开，
于是几乎所有用例都 diff。⇒ 在**不重录 L4** 的前提下，「FCEUX 奇偶对齐」与「L4 171/172」互斥。

## 5. 缺口清单（下一次尝试方向）

1. 真正的根修在 boot 迭代计数：Rust 到首 GE 前比 FCEUX 多计 11 次 `inc FrameCount`
   （#329 已定位 6 个多计帧 f9/14/15/16/19/28 + 初值差），应在 title/boot 的 MainLoop 迭代
   边界里消掉，而不是在 GameEngine 入口改 FC 值——这样帧号从 f1 起就与 FCEUX 同值。
2. L4 基线必须换腿：Mesen 已退役（#322），L4 golden 需按 FCEUX 重录，或给 L4 加
   「boot 相位归一」比较口径；否则任何 FCEUX 对齐都会被 Mesen golden 判红。
3. 若短期必须保 L4，只能在比较口径侧处理 f468（例如相位放宽），不允许改 `F3AA`/槽序/加白名单。

## 6. 边界

- 改动只在 `crates/game-core/src/frame/engine.rs`，否证后已 `git checkout` 回退（工作树无该文件改动）。
- 证据：`analysis/verify/336/{a/report.json, compare-after.json, l4-matrix-after.json}`（analysis 不入库）。
- `gates/cli.py check` 在回退后的树上 PASS 24/0/3/1。

## 7. 可复核性与回退后回归（#336 复核补件）

### 7.1 实验补丁（可 `git apply` 重跑）

```
git apply analysis/verify/336/fc-epoch.patch        # +17 行：engine_fc_epoch_aligned + run_main_loop_iter()
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out analysis/verify/336/a --allow-rust-missing --start 28 --emu fceux
python3 tools/fceux_compare.py --emu-frames analysis/verify/336/a/emu-traces/frames.jsonl \
  --rust-states analysis/verify/336/a/rust.state.jsonl --start 28 --end 2400 \
  --lag-ledger analysis/verify/324/lagframes.tsv --out analysis/verify/336/compare-after.json
python3 tools/l4_diff_run.py run-all --allow-dirty       # 复现 66/172
git checkout -- crates/game-core/src/frame/engine.rs
```

§3 的 `compare-after.json` 与 §4 的 `l4-matrix-after.json` 均由该补丁在 clean HEAD 上跑出；
补丁原文落 `analysis/verify/336/fc-epoch.patch`（57 行 diff，`git apply --check` 通过）。

### 7.2 回退后（当前树 = HEAD `d432943c`，crates 零改动）回归四件

| 项 | 命令 | 读数 |
|---|---|---|
| L4 | `tools/l4_diff_run.py run-all --allow-dirty` | **match 171 / diff 1 / blocked 0（pass 171/172）**；唯一 diff=既有 `case-mechanism-input-conflict f674`；矩阵快照 `analysis/verify/336/l4-matrix-baseline.json` |
| 2400 raw | 见 §1 的 replay + `fceux_compare`（输出 `compare-baseline-2400.json`） | **2362/1917**，首分歧 f467 `$0405` 5B（emu 0/rust 64）；anchor 1922、首 f468 8B；anchor_phase_lag 2342/1903 |
| 6000 | `replay --frames 6000 … --out analysis/verify/336/base6000` + `fceux_compare --start 28 --end 6000` | **raw 5954/5509**，首分歧 f467 `$0405` 5B；anchor 5954/5514、首 f468 8B；anchor_phase_lag 5850/5411（跳 109 帧）；报告 `analysis/verify/336/base6000/report.json` |
| check | `python3 gates/cli.py check` | **PASS 24 / FAIL 0 / SKIP 3 / TOLERATED 1**（rust-tests 1403，ratchet WARN 待 baseline） |

带补丁的 6000 读数未跑（时间盒）；若复核需要，按 7.1 的 patch 重放 6000 即可得到
（预期与 §3 同方向：raw 略差、anchor 首分歧后移到 f686 之后）。
