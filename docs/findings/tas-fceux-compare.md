# FCEUX 腿比较口径（#325）：锚点映射 / `$2D` 相位 / lag 账本归一

日期：2026-12-03
任务：#325（tsk_01M8WVE2JGB4397SMQM050）
前置：#321（判定）、#323（口径文档）、#324（停拍账本 `analysis/verify/324/lagframes.tsv`）

## 0. 结论

工具 `tools/fceux_compare.py` 把三项归一做成**独立开关**，2400 帧实测：

| 组 | 开关 | 比较帧 | 分歧帧 | 首分歧 |
|---|---|---:|---:|---|
| raw | 同号比较（现状） | 2362 | 1917 | f467 `$0405` 5B（emu 00 / rust 40） |
| anchor | 仅锚点映射 | 2362 | 1922 | f468 `$0405` 8B |
| anchor_phase | 锚点 + 忽略 `$2C/$2D` | 2362 | 1922 | f468 `$0405` 8B（与上组同值，见 §3） |
| anchor_phase_lag | 再按 lag 账本跳过停拍帧 | 2342 | 1903 | f468 `$0405` 8B（跳过 25 帧停拍） |

**每步实际消除的东西**：
- raw → anchor：首分歧从 f467 挪到 f468，证明 f467 的 5B 是**帧相位差**（FCEUX 该帧还没执行
  SamusIntro 末拍写入），不是字段算法；但分歧帧数没降（1922 vs 1917），因为后续敌人槽状态已分叉。
- anchor → anchor_phase：**无变化**。原因见 §3：`$2C/$2D` 在零页，而比较面是 `$0400-$04FF`，
  开关存在且可关，但对本口径是 no-op——这是显式记录的事实，不是「已抹平」。
- anchor_phase → anchor_phase_lag：按 #324 停拍账本跳过 25 帧（stop=1），比较帧 2362→2342，
  分歧 1922→1903；残余仍 1903 帧，属敌人槽相位，账本只标停拍、不覆盖槽循环。

**残余不可解释为「已归一」**：归一后仍有 1903/2342 帧分歧，首残 f468 的 8 字节全在槽字段
（`$0405/$0415/$0425/$0435/$0455/$0449/$0459`，即 slot0–5 的 `data05` bit6 与 slot4/5 `data09`），
归因（B 级假设）=`crates/legacy-core/src/enemy/slot_cycle.rs` 的槽相位/奇偶；lag 账本（只记 dfc/stop）未覆盖。
这是一帧提前进入 GameEngine 之后敌人槽调度与 FCEUX 的持续相位差，不是本工具能「擦掉」的。

## 1. 锚点映射

三锚点定义（同 #323）：`SamusInit`=`$1E==8` 首次；`last_intro`=首个 `$1E==3` 前 1 帧；
`first_engine`=首个 `$1E==3`。实现从 FCEUX 侧用 #324 `lagframes.tsv` 的 `mr` 列、Rust 侧用
`rust.state.jsonl` 的 `zp[0x1E]` 读取；偏移优先用 `first_engine` 对，退化用 `SamusInit`。

2400 帧实测：FCEUX `{samus_init:30, first_engine:467, last_intro:466}`；Rust
`{samus_init:28, first_engine:466, last_intro:465}`；`offset=1`（467−466）。SamusInit 对的偏移是
**2**（30−28）——两段不同，正是 #321 §6「偏移不是常数、不许全局 +1」的现场证据。

## 2. 开关语义

```
python3 tools/fceux_compare.py \
  --emu-frames analysis/verify/323/fceux2400/emu-traces/frames.jsonl \
  --rust-states analysis/verify/323/fceux2400/rust.state.jsonl \
  --lag-ledger analysis/verify/324/lagframes.tsv \
  --start 28 --end 2400 [--ignore-phase 2C,2D] --out analysis/verify/325/compare2400.json
```

- `raw`：不映射、不忽略、不跳帧。
- `anchor`：`rust_frame = fceux_frame - offset`。
- `anchor_phase`：在页内把 `--ignore-phase` 列出的 offset 置 0 后比较（默认 `2C,2D`；可传空串关）。
- `anchor_phase_lag`：对 `lagframes.tsv` 中 `stop=1` 的 FCEUX 帧跳过不比较（`skipped_stop` 计数）。
- 所有开关独立；`--ignore-phase ""`、不传 `--lag-ledger` 各自退化。

## 3. `$2D` 相位：为什么是 no-op（更正 #323 §4）

`tas_replay_diff` 比较的「页」是 `$0400-$04FF`（256B，FCEUX `w.ens`/Rust `iram[0x300:0x400]`）。
`$2C(Timer3)`、`$2D(FrameCount)` 在**零页**，不在这 256B 里。因此：

- 忽略 `$2C/$2D` 对页比较没有作用（实测三组完全同值），开关保留是为了将来比较面扩展时可用；
- 若把 #323 §4 的「起点差」理解成「整页差来自 `$2C/$2D`」，会与本页口径冲突：
  当时的 1917 帧分歧在槽字段，`$2D` 从未进入被比较的页。本文件按实测记录 no-op 事实；
  #323 文档属其写面，本卡不改，复核时可对照两处口径。

## 4. 未验证的映射（不写入结论）

常量 `offset=2`、分段映射等其它帧轴方案本卡**未做实测**，故不列出结论。已知事实只有本轮三组
（raw/anchor/anchor_phase_lag）读数；若要比较更多映射，须另开卡跑同一 2400 帧窗口再把数字补进本表。

## 5. 残余解释（归一口径下）

| 字段 | 含义 | owner | lag 账本是否覆盖 |
|---|---|---|---|
| `$0405/$0415/$0425/$0435/$0455` | slot0–5 `data05` bit6（奇偶/可见位） | `enemy/slot_cycle.rs` 槽相位 | 否（账本只记 dfc/stop/kind） |
| `$0449/$0459` | slot4/5 `data09`（槽旋转标志） | 同上 | 否 |

f468（FCEUX）vs f467（Rust）：8 字节，slot4/slot5 的 `data05` 值对调（0x1A↔0x42）且
`data09` 0↔1，形状是**槽旋转差一拍**，不是字段取值算法。结论：残余属「进入 GameEngine 早一拍
后槽调度相位」，由 #323 已定的「不改引擎、不硬抹」约束下**保留为可解释残余**，不得当抹平。

## 6. 回归与边界

- `pytest tools/tests/test_fceux_compare.py` 3 passed；`pytest tools/tests/` 全绿见提交记录。
- `gates/cli.py check` PASS24/0/3/1。
- 边界：`tools/fceux_compare.py`、`tools/tests/test_fceux_compare.py`、本文件、
  `analysis/verify/325/`；`crates/` 零改动；未改阈值/白名单。
