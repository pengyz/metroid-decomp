# 执行轴对齐与 run manifest 落地（#446）

## 0. 结论

- 新增 `tools/tas_exec_align.py`：按 #444 清单 §2 的「执行轴」做 cost alignment，
  只读现有产物、定位首个状态不匹配；**不是等价证明**（`locator_only=true`），
  L1 仍由 `$0100-$07FF` 整页逐字节判据回答。
- 新增 `tools/tas_run_manifest.py`：make/check，`run_id` 是内容哈希；缺
  `--fm2/--inputlog/--emu(--raw)/--rust(--dump)` → rc=2；`--allow-unverified`
  只做自洽并打印「不得写进基线」。
- 没有改 `tools/tas_replay_diff.py` 的默认帧轴判据，也没有改阈值/白名单。

## 1. 执行轴口径

状态向量（6 字段，B 级映射）：

| 字段 | RAM | 说明 |
|---|---|---|
| area | `$74` | `InArea`，区域切换起点 |
| y / x | `$030D` / `$030E` | Samus 位置 |
| sx | `$FC-$FD` | 16 位 ScrollX |
| mr | `$1E` | MainRoutine（8=boot 前、3=GameEngine） |
| room | `$5A` | 房间号（`$5B` 是 SpritePagePos 游标，不入向量） |

不把 `$2D`、`$0405`、敌人槽放进向量：它们属于整页/相位判据，放进来会让
执行轴退化成第二套整页判据。

对齐：按状态向量相等求带窗口（`--band`，默认 8）的 LCS 锚点；锚点之间的
两侧段内，等长逐帧配对（不等即 mismatch），较长一侧多出的帧记 skip（lag）。
因此 lag 会被吸收、真实分歧仍报 `first_unmatched`（含帧号与字段两侧值）。

退出码：`0 identical` / `3 lag_only` / `1 divergent|truncated|lag_over_budget` /
`2 输入错`。`--max-lag-fraction` 默认 0.05；超过判 rc=1。

### 1.1 两条相位入口（都不是改判据）

- `--rust-shift N`：把 rust 帧号加 N 再对齐（#323 的「rust f ↔ emu f+1」用 `1`）。
- `--anchor-first-engine`：从两侧首个 `MR==3` 起对齐，丢弃 boot 前缀
  （本仓 2400 帧实测锚点 emu=467 / rust=466）。

## 2. 真实产物跑法

```bash
python3 tools/tas_exec_align.py \
  --emu-rams analysis/verify/318/native2400/rams2400.bin \
  --rust /tmp/r293f/rust.state.jsonl \
  --frames 2400 --anchor-first-engine \
  --json analysis/verify/446/exec2400.json
```

读法：`rams.bin` 为 FCEUX 原始 dump（2048B/帧、无头，帧 k=f=k+1）；
`rust.state.jsonl` 的 `w.zp` 256B、`w.iram` 1792B（`$0100` 起）。

**2400 帧实测（`analysis/verify/446/exec2400.json`）**：

- 锚点 emu=467 / rust=466；compared 1934 vs 1917；
- `verdict=divergent`，`first_unmatched = emu483 / rust484`，字段 `x`(112 vs 110)、
  `sx`(65280 vs 65024)、`room`(23 vs 240)；
- `lag_events=17`（尾部 2384–2400），`lag_fraction=0.00879`。

首差异落在 `x/sx/room`，说明它比 `$0405` 的整页相位更早暴露位置/房间口径差异；
这是定位器读数，不能据此判「不等价」。

## 3. segments 口径（B 级，定位用）

`--segments` 按 `(area, x, y)` 与 MR 给分段：

- `load`：area 变化（或窗口首帧）；
- `not_ready`：MR != 3；
- `move`：`x/y/sx` 与前一帧不同；
- `spawn`：位置未变（在 MR==3 段内）。

段内比较状态串、段时长只按 lag（skip）计。Metroid 没有 Guardic 的
`(px,py)` 单字段，本仓用 `$030E/$030D` 作 B 级映射；这只是定位器口径。

## 4. manifest 防假绿

```bash
python3 tools/tas_run_manifest.py make \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --emu analysis/verify/446/emu/frames.jsonl \
  --rust analysis/verify/446/rust.state.jsonl \
  --out analysis/verify/446/manifest.json
python3 tools/tas_run_manifest.py check \
  --manifest analysis/verify/446/manifest.json \
  --fm2 movies/lordtom-metroid-100p.fm2 \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --raw analysis/verify/446/emu/frames.jsonl \
  --dump analysis/verify/446/rust.state.jsonl
```

- `run_id = sha256(canonical(manifest - run_id))`；手改 `pairing`/`frames`/哈希
  而不同时重算 `run_id` ⇒ rc=2。
- 缺 `--fm2/--inputlog/--raw/--dump` ⇒ rc=2；`--allow-unverified` 才允许只做
  自洽，且打印「不得写进基线」。
- 帧数与 manifest `domain.emu_frames/rust_frames` 不符 ⇒ rc=2。

## 5. 单测

- `tools/tests/test_tas_exec_align.py`：identical/lag_only/divergent/truncated/
  lag_over_budget/页 HEX 输入/segments 七态。
- `tools/tests/test_tas_run_manifest.py`：make+check、缺输入 rc2、改 pairing rc2、
  改输入 rc2、`--allow-unverified` 打印、`--raw/--dump` 别名。

## 6. 边界与未覆盖

- 只写 `tools/` 与本文件；`crates/` 与 `gates/` 零改动。
- 执行轴只做定位，不能替代 L1；segments 的 `(px,py)` 是 B 级映射。
- 2400 帧实测的 `room` 字段从 `$5A` 取；若后续确认 Rust 的 `$5A` 语义
  不同，需在向量里替换或删除该字段。

## 7. 回归读数与卡面前提差异（2026-12-08）

- `check`：PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1（25.38s）。
- `python3 -m pytest tools/tests`：**42 failed / 304 passed**；新增 13 条全过；
  42 条失败与本卡改动无关（HEAD 既有红集合，含 `test_nes_map.py` 等）。
- `python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog
  --frames 2400 --emu fceux --start 28` → 首分歧 **f467 `$0405` 5B**（compared2362 /
  diverge1917），与 #445 文档 §4 同口径。
- **卡面 item4 写「f468 `$0405` 8B」与当前 HEAD 实测不符**：当前 `tas_replay_diff`
  帧轴是 f467 5B；`parity.py tas`（updates 轴）2400 首分歧为 None。本卡没有改
  `tas_replay_diff` 的判据，行为零变由「只新增文件、不改旧工具」保证；请以实测
  f467 5B 为准，f468 8B 是另一条腿（start 语义不同）的读数。
