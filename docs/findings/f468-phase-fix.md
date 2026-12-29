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

`crates/legacy-core/src/frame/engine.rs`：`FrameEngine` 加 `engine_fc_epoch_aligned: bool`；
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

- 改动只在 `crates/legacy-core/src/frame/engine.rs`，否证后已 `git checkout` 回退（工作树无该文件改动）。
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
git checkout -- crates/legacy-core/src/frame/engine.rs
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

---

# #339 补测：F3AA 入参奇偶翻转（不伤全局 `$2D`）——f468 可消，L4 必崩

日期：2026-12-03　任务：#339　证据级别：A（实测）/ 推论 B

## 9.1 做法（只改 F3AA 的输入，不动全局 `$2D`）

`crates/legacy-core/src/enemy/slot_cycle.rs:173` 的 parity 读面加 `^1`（实验补丁，已 `git checkout` 回滚）：

```rust
let parity = ((x >> 4) ^ mem.read_ram(crate::ram_map::FRAME_COUNT) ^ 1) & 1; // #339 实验
```

这满足 #337 §5.2 的硬约束：`$2D` 对其他读者完全不变、F345/F351/F3AA 调用次数与时点不变，只改 F3AA 的输入奇偶。

## 9.2 读数（`--start 28 --emu fceux`）

| 配对（FCEUX ↔ Rust） | 改前 | 改后 |
|---|---:|---:|
| emu467 ↔ rust466 | 0B | 0B |
| **emu468 ↔ rust467（卡面锚）** | **8B**（`$0405/$0415/$0425/$0435/$0445/$0449/$0455/$0459`） | **0B** |
| emu468 ↔ rust466 | 5B | 5B |
| emu469 ↔ rust467 | 2B | 7B |

- raw 2400：改前 1917/2362、首 f467 `$0405` 5B；改后 1923/2362、首 f467 `$0415` 5B（`analysis/verify/339/r2400/report.json`）。
- **L4：171/172 → 91/172**（`analysis/verify/339/l4-xor.json` / `.log`）。
- 回滚后重测基线：1917/2362、首 f467 `$0405` 5B（`analysis/verify/339/base2400/report.json`）。

## 9.3 结论（否证）

1. **「让 F3AA 读到的 FC 与 FCEUX 同奇偶」能让卡面锚 f468 8B 归零**，且不碰全局 `$2D`；这是比 #330/#336 更小的改动。
2. **但它一定打穿 L4**：L4 的 emu 基线截图来自 Mesen，Mesen 与当前 Rust 的 FC 同相（`hf467`=C4、Rust f467=C4），bit6 相位本来就一致；把 F3AA 翻成 FCEUX 相位，等于让所有 30fps 敌人动画与截图基线错半拍——91/172 是这一事实的直接读数。
3. 因此 **#339 的「f468 同奇偶」与「L4 171/172」在“L4 基线=Mesen 截图”不变的前提下互斥**；不是实现细节问题，是两条验收口径锚在不同 emulator 的 FC 相位上。

## 9.4 需要拍板（三选一）

- 甲：**重录 L4 基线**（emu 腿改用 FCEUX 截图），再把 F3AA 相位对齐 FCEUX——本卡判据成立；
- 乙：保留 Mesen L4 基线，**放弃 f468 奇偶对齐**（承认 Mesen/FCEUX 相位不可同时满足）；
- 丙：把 #339 降级为「记录口径冲突」的否证卡（本文件即交付）。

实验补丁可从本文件 9.1 一行复原。复跑命令：

```bash
# 补丁生效时（本节的读数）
python3 tools/l4_diff_run.py run-all --allow-dirty        # 期望 91/172
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --start 28 \
  --emu fceux --allow-rust-missing --out analysis/verify/339/r2400
# 回滚后（当前 HEAD）
git checkout -- crates/legacy-core/src/enemy/slot_cycle.rs
python3 tools/l4_diff_run.py run-all --allow-dirty        # 期望 171/172
```

`analysis/verify/339/l4-xor.json` 是**补丁生效时**的产物；当前 HEAD 复跑为 171/172。
L4 控制版矩阵另见 `analysis/verify/330/l4-after.json`（171/1）。

## 9.5 与 #338 规格 P4 的交叉核对

`docs/spec/boot-iteration-count.md` §1 的 P4 是「首 GameEngine `$2D` 两侧同奇偶（修后 184/184）」。
本轮两种实现分别对应：

| 实现 | 首 GE `$2D` | f468 8B | L4 |
|---|---:|---:|---:|
| #336 首 GE 置 184（= P4 字面） | 184/184 | 0B | **66/172** |
| #339 只翻 F3AA 入参奇偶（本节） | 195/195（不变） | 0B | **91/172** |

两条路都满足 P4 的奇偶（184 偶 / 195 奇差 1? 后者不减），却都打穿 L4。原因是 L4 的 emu 基线是
Mesen，Mesen 首 GE `$2D`=196（`docs/findings/boot-phase-crossemu.md` §2.1），与 Rust 的 196 完全相同；
把 Rust 改成 FCEUX 的 184 会让所有以 `$2D` 取模/取字节的动画、AI、计时与截图基线错开（不止奇偶：
12 与 0 的差在 mod 4 上看不出来，但 mod 8/取整数值仍不同）。

因此按 P4 实现必然违反 #339 的 L4 171/172；两者只有在「L4 基线改录 FCEUX」后才可能同时成立。
