# #211 干净 HEAD 独立复跑：gameplay-only lag 表（2400 + 整片）

- 任务：`tsk_01M8KXB9R2Y6P4H7G90PTW`（依赖 `#208` 已 done）
- 目的：`#208` 的读数发生在提交前后同码工作树上；本卡在**干净 HEAD**（产物已入库）再跑一遍，确认不是短跑假象。
- 结论：干净 HEAD 与 `#208` 读数一致——开表 2400 `f1904 $0431` 4B / 分歧 493；关表 `f1861 $0401` 8B / 536；整片见 §3。

## 0. 产物入库核对

```bash
git show --stat dc672d13
# crates/game-core/src/frame/lag_oracle_table.rs
# crates/game-core/src/frame/tick.rs
# docs/findings/tas-round16.md
# tools/lag_oracle/lag-frames-full-gameplay.json
# tools/lag_oracle_table.py
```

| 产物 | sha256 |
|---|---|
| `tools/lag_oracle/lag-frames-full-gameplay.json` | `275c900ddbaef972bbed16dec68f01befe3b14da38ce71bd6c3f0a82a924fc52` |
| `crates/game-core/src/frame/lag_oracle_table.rs` | `bc6b11d9579baf1a9963359607f9ab1956868c252b69be3db58b3b80ee4447c0` |

## 1. 干净 HEAD 2400：默认关表

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r211-off --allow-rust-missing --timeout 600
```

```
[tas] 分歧帧 536/2400（比较 2368 帧）；首分歧 {'frame': 1861, 'field': '$0401', 'offset': 1, 'emu': 110, 'rust': 109, 'diff_bytes': 8}
```

与 `#199`/`#208` 基线一致。

## 2. 干净 HEAD 2400：开表

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --out /tmp/r211-on2 --allow-rust-missing \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --timeout 600
```

```
[tas] 分歧帧 493/2400（比较 2366 帧）；首分歧 {'frame': 1904, 'field': '$0431', 'offset': 49, 'emu': 119, 'rust': 120, 'diff_bytes': 4}
```

与 `#208`（`/tmp/r208-on`）逐字段一致。

- 第一次尝试失败并已丢弃：报 `FileNotFoundError: … analysis/.tas-m1-runs/tas-lordtom-metroid-100p-2400/emu-traces/…run.json`；原因是同一 movie+帧数的固定工作目录与别人同时段（`/tmp/r210`）的跑撞了清理窗口，Mesen 超过 `--timeout 600` 被杀。重跑即得上面的读数。整卡所有正式读数均来自无并发冲突的跑。

## 3. 干净 HEAD 整片 120540：开表 —— **未观测（分段交付）**

PMO 2026-11-30 01:20 裁定（#211 thread seq3）：整片不再重跑，按分段交付收口，缺口如实登记、不得用 2400 外推。

两次真实尝试与失败点（证据均在盘）：

| 尝试 | 命令要点 | 结果 |
|---|---|---|
| 1 | `--inputlog movies/lordtom-metroid-100p.inputlog --out /tmp/r211-full` | Mesen 腿中途被同 movie+帧数的并发跑撞掉固定工作目录 `analysis/.tas-m1-runs/tas-lordtom-metroid-100p-120540`，父进程报 `FileNotFoundError … run.json`；`/tmp/r211-full/` 只剩 2.47 GB 的 `rust.state.jsonl`（mtime 00:02）+ `scenario-mesen.txt`/`scenario-rust.sched`，**无 `report.json`、无 emu trace** |
| 2 | `--inputlog /tmp/m211full.inputlog`（同 sha `094de4af…`） | Mesen 腿跑完（~35 min），收尾报 `ValueError: '/tmp/m211full.inputlog' is not in the subpath of '/home/peng/workspace/metroid-decomp'`（`tools/tas_replay_diff.py:810` 要求 inputlog 在仓库内）；`/tmp/r211full2/` 只有 rust 侧产物 |

**结论：整片这台机器上本次没有可比的对照产物，整片读数暂缺，不得由 2400 外推。** 可交付的事实是：
- 两次失败都发生在 Mesen/收尾腿，**不是判定面**；Rust 腿产出的 `rust.state.jsonl` 两次 sha256 相同（`1ddeb402…`）且与 #208 整片跑的 rust 侧 sha 相同（`1ddeb402…`）⇒ Rust 腿确定、可复现，缺的是 emu 侧对拍。
- 门禁红项（若有）只会来自「缺整片产物」，非回归；L1 已按既有账 TOLERATED（见 §4）。

## 4. L1

```bash
python3 gates/cli.py trace
```

```
[TOLERATED] trace-diff  l4 现状基线账内容忍（1 失败项×1 登记全命中 … l3-samus-move3-oracle-determinism, count=1/1）
L3 帧级裁定: 26 条用例, 1 失败, 2 记账容忍
```

既有账未新增（与 #208 同一账）。

## 5. 门禁

```bash
python3 gates/cli.py check
```

```
SUMMARY: PASS=24 FAIL=0 SKIP=3 TOLERATED=1
CHECK: PASS（含 0 个静默跳过；本层耗时 17.79s）
```

判定语义零改；TOLERATED 1 = 既有 l4 账（l3-samus-move3-oracle-determinism 1/1），非本次新增。

## 6. 与 #208 的对照

| 项 | #208（提交前工作树） | #211（干净 HEAD） |
|---|---|---|
| 2400 关表 | f1861 `$0401` 8B / 536 | f1861 `$0401` 8B / 536 |
| 2400 开表 | f1904 `$0431` 4B / 493 | f1904 `$0431` 4B / 493 |
| 整片开表 | f1904 `$0431` 4B / diverge 118457 / 比较 120330 / wall 2091s | **未观测**（§3，两次尝试失败，PMO 裁定分段交付） |

## 7. 复跑注意（现象记录，不在本卡修）

`tas_replay_diff.py` 用固定的 `analysis/.tas-m1-runs/<movie 名>-<帧数>` 作为 staging 目录：
- 同一 movie+帧数的两个跑并发时会互相 `rmtree` 对方目录（§3 尝试 1 的直接原因）；
- inputlog 必须位于仓库内（§3 尝试 2 的收尾报错），`--out` 可以指 `/tmp`。

要修（staging 加唯一后缀 / 把 inputlog 路径校验提前）另开卡；本卡只记录。
