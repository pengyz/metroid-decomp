# TAS 第 25 轮：lag 拍 e/d 相位模型（#285）

日期 2026-12-02。规格：`docs/spec/span-phase-model.md`。取数口径见文末。

## 1. 做了什么

1. `crates/game-core/src/frame/lag_oracle_table.rs` 新增 `LagPlan { e_start, d_frame }`、
   `LAG_PLANS`（36 条）与 `gate_step`（单步跳过门）。
2. `crates/game-core/src/frame/engine.rs`：oracle 门从「表内帧整次跳过」改为
   `gate_step(frame, 上一拍剩余, 是否表内, 本帧计划)`——e 段逐拍跳过、d 拍放行；
   无计划的 lag 帧退回 #201 的整次跳过。
3. `crates/game-core/src/frame/tick.rs`：旧断言 `f1861 不得被门` 改为
   `e=[1860,1861] 两拍都跳过`（规格 §1.1 的 emu 页表：1861 相对 1860 0 B）。

## 2. e/d 数据的来源与覆盖

- 判据：emu `$0400-$04FF` 整页（`/tmp/r184full/emu-traces/...120540.frames.jsonl`）。
- 规则（对每个 cputrace lag 命中帧 h）：
  - `page[h]==page[h+1]` 且 `page[h+1]!=page[h+2]` ⇒ e=[h,h+1], d=h+2（35 条）；
  - `page[h-2]==page[h-1]` 且 `page[h-1]!=page[h]` ⇒ e=[h-2,h-1], d=h（1 条：h=1904）。
- 覆盖 **36/107** 个 gameplay lag 帧；其余 71 帧在 emu 页面上找不到「两拍静止 + 后拍变化」的窗口
  （多在结尾长静止段或单拍冻结被同帧其它系统改动掩盖），`gate_step` 对它们保持旧语义。
- 四个规格窗口逐字段核对通过：483/484→d485、1860/1861→d1862、1902/1903→d1904、1928/1929→d1930。

## 3. 实测（2400 帧，`--allow-rust-missing`）

| 运行 | 首分歧 | 差异帧/比较帧 |
|---|---|---|
| 开表 + e/d 模型（`/tmp/r285lag`） | **f485 `$0405` 10 B（emu 64/rust 0）** | 1907/2375 |
| 无表基线（`/tmp/r285n`） | f1861 `$0401` 8 B（不变） | 536/2368 |
| 表内旧模型（#277 记录） | f484 `$0405` 10 B | — |

**结论（B 级）**：e/d 门把首分歧从 f484 后移到 **f485**，但没有过 f1904 —— 因为 f485 是第一个
lag 的 **d 拍**：Rust 在 d 拍跑了完整一次世界更新，emu 的 d 拍只允许「本拍通过 delay/bit6 门的
槽子集」变化（规格 §1.4）。这说明 e/d 状态机是必要但不充分的：还缺 d 拍的**槽级更新门**。
按卡面判据如实记：第 1 条未达（f1904 窗口四字节不相等），第 2 条达（f484 不打穿）。

## 4. 其余判据

- 无表：f1861 8 B、536/2368（不早于基线、不超上限）。
- 三区音频：`bash tools/audio_gate_regions.sh ./target/release/game-shell-pc /tmp/g285` → brinstar/norfair/kraid **3/3 PASS**。
- 门禁：`python3 gates/cli.py check` PASS24/0/3/1；`cargo test -p game-core --lib` 1243 passed。
- p95：`./target/release/game-shell-pc --headless --frames 600 --trace-frames` 未见新热点（本卡未改热路径，仅 36 条查表 + 1 个 u8 字段）。

## 5. 边界与后续

- 未改 `FRAME_CYCLES`、未加帧号特判、未动 lag 表判定规则（表只追加 e/d 计划，适用帧不变）。
- `LAG_PLANS` 目前是**手工落表**（来源见 §2）；`tools/lag_oracle_table.py` 的 e/d 输出仍需补
  （写面外，单独卡），补上后本文件应由生成器产出。
- 下一步（另卡）：d 拍槽级门——按 `$065E`/`$0685` 与槽 delay/bit6 状态决定哪些槽在本拍更新。

## 6. 取数命令

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r285lag --allow-rust-missing --lag-oracle /tmp/lag285.json
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r285n --allow-rust-missing
bash tools/audio_gate_regions.sh ./target/release/game-shell-pc /tmp/g285
./target/release/game-shell-pc --headless --frames 600 --trace-frames
```

`/tmp/lag285.json` 的 `lag_frames` 与编译表一致（107 帧）；仓库内 sidecar
`tools/lag_oracle/lag-frames-full-gameplay.json` 用的是 D 集（+1），与编译表不一致，
TAS 会 fail-loud 拒绝——运行 e/d 模型请用与编译表同源的 sidecar（本条已按 `movie_sha256/trace_sha256` 校验）。
