# 首分歧守卫：1900–1920 窗口快速对照 + 期望值登记（#224）

> 背景：#221 证明当前整片只剩首分歧 f1904 `$0431` 4 B，但每次整片验证要 ~35 分钟。
> 本卡把「首分歧」做成可快速复跑的守卫：**只读现有产物、不重跑整片**；
> 期望值登记在独立 JSON，代码里不写死帧号/字节。

## 1. 工具与登记

- `tools/tas_firstdiv_guard.py`：读 `report.json` + emu 逐帧 trace + `rust.state.jsonl`，
  逐帧比 `$0400-$04FF`，算出首分歧（帧/字段/emu/rust/差异字节数），并与登记逐项核对。
- `tools/tas_expectations.json`：独立登记（当前 `f1904 $0431 emu=119 rust=120 diff_bytes=4`）。
  改登记 = 改这个 JSON，不动代码。
- 退出码：`0` 通过；`1` 不一致（红）；`2` 输入缺失/格式错。
- 工具同时核对 `report.json` 里记录的首分歧与自己的计算一致（防工具与报告口径分叉）。

## 2. 用法（只读，不重跑整片）

```bash
# 整片产物
python3 tools/tas_firstdiv_guard.py \
  --report /tmp/r221full/report.json \
  --emu    /tmp/r221full/emu-traces/tas-lordtom-metroid-100p-120540.frames.jsonl \
  --rust   /tmp/r221full/rust.state.jsonl

# 1900–1920 窗口产物（先跑一次 1920 帧，约 1–2 分钟，之后只读）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 1920 \
  --out /tmp/r224win --allow-rust-missing --timeout 3000 \
  --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json
python3 tools/tas_firstdiv_guard.py \
  --report /tmp/r224win/report.json \
  --emu    /tmp/r224win/emu-traces/tas-lordtom-metroid-100p-1920.frames.jsonl \
  --rust   /tmp/r224win/rust.state.jsonl
```

样例输出（窗口产物）：

```
emu 帧数=1920  rust 帧数=1890  common=1890
计算首分歧: f1904 $0431 emu=119 rust=120 diff_bytes=4
report 首分歧: f1904 $0431 (4B)
PASS ✓ 首分歧与登记一致（tools/tas_expectations.json）
```

## 3. 改前必红（实证）

把 `tools/tas_expectations.json` 的 `first_divergence.frame` 从 `1904` 改成 `1903`：

```
计算首分歧: f1904 $0431 emu=119 rust=120 diff_bytes=4
FAIL ✗ 首分歧与登记/报告不一致：
  - frame: 期望 1903 实际 1904
```

退出码 `1`（红）。改回 `1904` 后同一命令 `PASS ✓`、退出码 `0`。
整片产物上也同样 `PASS`（`/tmp/r221full`，120,540 帧，report 内 `diverge_frames=118457`）。

窗口与整片的读数一致性：1920 帧窗口 `diverge 17/1920`、整片 `118,457/120,540`；
**首分歧同为 f1904 `$0431` 4 B** —— 守卫用窗口即可覆盖首分歧位置。

## 4. 通过/失败的含义与更新方式

- **PASS**：现有产物里第一个 `$0400-$04FF` 不等帧仍是登记值 ⇒ 首分歧没被意外移动。
- **FAIL**：首分歧帧/字段/两侧字节/差异字节数任一变化。先判断是「修好了（首分歧后移）」
  还是「变坏了（前移）」：用 `report.md` 或 `tools/tas_cluster_label.py` 定位后，
  若确认是有意的行为变化，再更新 `tools/tas_expectations.json` 并写进本轮 findings
  （登记变更必须附带新的整片/窗口证据，不能只改数字）。
- 本工具只守「首分歧」；`diverge_frames` 总数与族分布仍由整片 + 标注器回答
  （窗口的差异帧数天然远小于整片，故不登记总数）。

## 5. 边界

- 读现有产物，不重跑整片；不修改引擎、不修改判定语义。
- 只比较 `$0400-$04FF`；`rust_missing` 帧退出比较（与 TAS 工具口径一致）。
- 期望值在独立 JSON 中，工具里没有任何 `1904`/`0x77` 常量。
