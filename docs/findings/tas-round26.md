# TAS 第 26 轮：e/d 生成器重算与引擎状态机（#286）

日期 2026-12-02。承接 #285（`docs/findings/tas-round25.md`）。

## 1. 生成器（`tools/lag_oracle_table.py`）

- 新增 `--emu-frames PATH`：读 Mesen `.frames.jsonl` 的 `w.ens`（`$0400-$04FF` 整页）。
- `plan_entries(ticks, pages)`（迁移规则=规格 §0）：
  - 命中帧 h 起两拍静止（`page[h]==page[h+1]!=page[h+2]`）⇒ `e=[h,h+1], d=h+2`；
  - 命中帧 h 是恢复拍（`page[h-2]==page[h-1]!=page[h]`）⇒ `e=[h-2,h-1], d=h`；
  - 其余帧无计划，保持 #201 整次跳过。
- 输出：JSON 新字段 `lag_plans`（37 条），Rust 表新模板 `LagPlan/LAG_PLANS/plan_for/gate_step`；
  `apply`/`lag_frames` 保留给旧消费方。
- 生成命令（写表头）：
  ```
  python3 tools/lag_oracle_table.py --from-cputrace analysis/traces/lag206-full.cputrace.log \
    --frames 120540 --movie movies/lordtom-metroid-100p.inputlog \
    --out-json tools/lag_oracle/lag-frames-full-gameplay.json \
    --out-rs crates/game-core/src/frame/lag_oracle_table.rs --only gameplay --emit apply \
    --emu-frames /tmp/r184full/emu-traces/tas-lordtom-metroid-100p-120540.frames.jsonl
  ```

## 2. 四窗口对账（逐项相等）

| lag 命中帧 | 生成计划 `e_start/d_frame` | 规格期望 |
|---|---|---|
| 483 | 483/485 | e=[483,484], d=485 ✅ |
| 1860 | 1860/1862 | e=[1860,1861], d=1862 ✅ |
| 1904 | 1902/1904 | e=[1902,1903], d=1904 ✅ |
| 1928 | 1928/1930 | e=[1928,1929], d=1930 ✅ |

覆盖 **37/107** 个 gameplay lag 帧；其余 70 帧在 120540 帧 emu 页表上无「两拍静止 + 后拍变化」窗
（多为结尾长静止段/单拍冻结被同帧其它系统改动掩盖），保持旧语义。

### 2.1 与旧手工 36 条的差异（逐条）

旧表（`cb551e98` 的手写 `LAG_PLANS`）共 38 行，生成器输出 37 条。逐条比对：

| 差异 | 旧手工 | 生成器 | 解释 |
|---|---|---|---|
| 多 1 条 | — | `25→27` | 旧表在 boot 段漏了 e=[25,26]、d=27；120540 帧页表 `page[25]==page[26]!=page[27]` 成立 |
| 少 2 条 | `100→102` | — | 该窗口在 `page[100..102]` 上不满足「两拍静止+后拍变化」（100 前后至少一拍有其它系统写入），旧表是手工误加 |
| 少 1 行 | `1902→1904`（重复两行） | 1 条 | 旧表重复；生成器按 e 去重 |
| 其余 34 条 | 相同 | 相同 | 逐条一致（含 483/1860/1928） |

## 3. 引擎（`crates/game-core/src/frame/engine.rs:139`）

- 计划按「覆盖本帧」查（`plan_for`）；**只有 oracle 开启时**启用计划门（否则 boot 期 e 段会吞帧，
  回归单测 `fc_increments_per_tick_not_delayed_by_span` 曾因此红，已修）。
- e 段逐拍跳过、d 拍放行；计划外命中帧退回 #201 整次跳过。

## 4. 实测（2400 帧）

| 运行 | 首分歧 | 差异帧/比较帧 |
|---|---|---|
| 开表+e/d（`/tmp/r286lag`） | **f485 `$0405` 10 B（emu 64/rust 0）** | 1907/2375 |
| 无表（`/tmp/r286n`） | f1861 `$0401` 8 B | 536/2368 |

- 开表首分歧与 #285 一致（f485），未过 f1904：f485 是首个 lag 的 **d 拍**，Rust 在该拍跑完整世界更新，
  而 emu 的 d 拍只允许通过 delay/bit6 门的槽子集变化（规格 §1.4）⇒ **e/d 门必要不充分，缺 d 拍槽级更新门**；
  `world/` 不在本卡写面，需另开卡。
- f1904 窗口四字节仍不相等（判据未达）。

## 5. 其余判据

- 无表：f1861 8 B、536/2368（不早于基线、不超上限）。
- 三区音频：`bash tools/audio_gate_regions.sh ./target/release/game-shell-pc /tmp/g286` → 3/3 PASS。
- `cargo test -p game-core --lib` 1240 passed；`gates/cli.py check` PASS24/0/3/1。
- `tools/lag_oracle/lag-frames-full-gameplay.json` 的 `lag_frames` 已与编译表一致（107 个 apply 坐标），
  TAS 的 sidecar 一致性校验通过。

## 6. 边界

未改 lag 判定规则、`FRAME_CYCLES`、门禁；未加帧号特判。d 拍槽级门与生成器 `--emu-frames` 的
长跑来源（当前为 `/tmp/r184full`）是后续卡的事。
