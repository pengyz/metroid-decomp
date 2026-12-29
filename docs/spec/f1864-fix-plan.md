# f1864 `$0401` 7B 定界与修复规格

日期：2026-12-01
Task：#259（tsk_01M8QXDCRHQFBQ58ZRD242）
范围：更新轴首个差异帧的语义、写点、相位归因与最小变更规格。本文只写规格，不改 `crates/`。

## 0. 结论

1. **f1864 的 7B 不是 `$0401` 写路径缺陷**，而是 Rust 在 emu 的一次 lag 帧之后**多跑了一次世界迭代**造成的整页相位领先。7B 中 `$0401` 是 Crawler 槽0 的一步 X，另外 6B 是六个槽的 `data05` bit6 翻转相位；两者都由 `FrameCount`/更新次数驱动，所以一起偏。
2. 直接证据（A）：`emu f1864` 的 `$0400-$04FF` 与 `rust f1863` **逐字节相等（0B）**；`emu f1869 == rust f1868` 同样 0B。同帧比较才出现 7B。
3. FC 证据（A）：emu `$2D` 在 f1859=38、f1860=**38**（没有前进）、f1861=39；Rust f1859=38、f1860=**39**、f1861=40。⇒ Rust 在 emu 未推进主循环的那一拍仍完成了迭代并 +1，此后恒领先 1。
4. 因此修复点不在敌人代码。正确的最小变更是**在 emu 的 lag 帧上让 Rust 也跳过该次世界迭代（含 FrameCount+1）**，属帧循环/掉帧策略；本卡只给规格，落地需另卡（与 #245/#177 同族）。
5. 由此 #257 的「f1864 更新轴首差异」应标为**相位漂移**而非内容分叉；若相位修正，下一处需按新的对齐重算（当前同帧口径下 f2044 12B 是首个不能用「Rust 领先一整帧」解释的点，见 §5）。#257 已验收，措辞更正属后续小卡，不作为本卡交付项。

## 1. 7B 逐字节

数据源：`/tmp/r257s/emu/seg-*.jsonl`（官方 120540 帧更新轴实跑，HEAD `fd3e1322`）与 `/tmp/r257s/rust/full.state.jsonl`；比较面 emu `w.ens`（`$0400-$04FF`）vs rust `w.iram` 的 `[0x300:0x400]`。

| 地址 | 槽 | emu f1864 | rust f1864 | rust f1863 |
|---|---|---|---|---|
| `$0401` | 0 X | `0x6D` (109) | `0x6C` (108) | `0x6D` |
| `$0405` | 0 data05 | `0x5A` | `0x1A` | `0x5A` |
| `$0421` | 2 X | `0x68` (104) | `0x69` (105) | `0x68` |
| `$0425` | 2 data05 | `0x5E` | `0x1E` | `0x5E` |
| `$0435` | 3 data05 | `0x1A` | `0x5A` | `0x1A` |
| `$0445` | 4 data05 | `0x58` | `0x18` | `0x58` |
| `$0455` | 5 data05 | `0x18` | `0x58` | `0x18` |

- 槽0 在 f1861 已是 `emu 110 / rust 109`；f1862/f1863 两侧 X 都到 109，7B 缩小但不归零；f1864 再次分开。这是「Rust 领先一步」的锯齿，不是某个字节写错。
- f1869 的 8B 与 f1864 同型（X + 六槽 bit6），且 `emu f1869 == rust f1868` 0B。

## 2. `$0401` 的 ROM 语义与写点

- `$0401` = `Ens.0.x`（槽0 X；`Ens` 槽基址 `$0400+16*i`，X 偏移1；`refs/m1disasm/SRC/constants_ram.asm:86-121`）。
- 每帧移动写回：`LoadEnemyPositionFromTemp ;07:FA49`（`prg7_engine.asm:12063-12064`），由 `@applySpeed 07:FA41` 到达；这是 X/Y 的正常写点（A，ROM 反查 + #177/#230 已用）。
- 生成/传送写点：`LEB4D ;07:EB4D`（`prg7_engine.asm:8937-8941`）只在新敌生成/传送时写 y/x；本帧没有生成（否则整槽 Y 会同时变，观测只 X 差1）。
- `data05` bit6（`$0405/$0425/$0435/$0445/$0455`）：`UpdateEnemy_UpdateEnData05Bit6 ;07:F3AA`（`prg7_engine.asm:10728-10744`）每帧 `eor FrameCount` 后写回；所以它和 X 同时相差一个更新拍。
- Crawler 移动门：`CrawlerAIRoutine_ShouldCrawlerMove ;07:F852`（`prg7_engine.asm:11689-11701`）`(slot>>3 + FrameCount)>>1 &3`；`and #$03 / beq @exit` ⇒ 每4拍只动若干次。FC 领先1会改变门的相位，X 因此差1。
- Rust 对应：`crates/legacy-core/src/enemy/motion.rs:676 enemy_move_one_pixel_right`（X 写点）；`crates/legacy-core/src/enemy/crawler.rs:29 crawler_move_gate`；`crates/legacy-core/src/frame/tick.rs` 的 `FRAME_COUNT` 自增。Rust 的世界更新在 `tick.rs::main_loop_iter` 内，span 帧只 `iter_span_left -= 1`（`frame/engine.rs:232-247`；`:188-196` 是 `BootPhase::AwaitNmi` 的 boot_post 分支，别改错）。

## 3. FC 相位证据

采集：`analysis/traces/case-f1864fc.frames.jsonl`（`/tmp/probe259fc.txt`，frames1870，watch `$1D/$1E/$2D`；含 `FrameCount` 键），Rust 侧 `/tmp/r257s/rust/full.state.jsonl`（zp 偏移 `$2D`）。注：最初的 `case-f1864ctx.*` 只有 `GameMode/MainRoutine/Timer1` 三键，不能作 FC 证据，已弃用。

| f | emu `$2D` | rust `$2D` |
|---|---|---|
| 1858 | 37 | 37 |
| 1859 | 38 | 38 |
| 1860 | **38** | **39** |
| 1861 | 39 | 40 |
| 1864 | 42 | 43 |

- emu 在 f1860 的 FC 没有从38变39，对应一次主循环未完成；Rust 在同帧完成并 +1。
- 之后 emu 每帧 +1、Rust 也每帧 +1，差值恒为1，直到下一次 lag/追帧。这与 `$0401`/`data05` 的持续性相位完全一致。
- 采样相位交叉核验：`emu f1864 == rust f1863` 全256B相等，`emu f1865 == rust f1864` 也相等；不是「某一字段巧合」，而是整页领先一拍。
- 与 #177 关系：#177 的 1px 级联是「同一更新拍内移动门不同」；本卡是「整次更新是否发生」的上一级相位。两者叠加时会表现为 X 与 bit6 同时差。

## 4. 最小变更规格（给落地卡）

不修改 `$0401` 写点、不修改 Crawler 门、不加帧号特判。变更点在帧循环：

```
// 伪代码（frame/engine.rs 或 tick.rs 的 lag 处理，具体落点由落地卡定）
if frame_is_lag_like_emu() {
    // emu 在该拍未完成主循环：不执行 world_update，也不自增 FrameCount
    skip_main_loop_iteration();   // 与现有 span 分支一致：只消耗一拍
} else {
    main_loop_iter();
}
```

关键约束：

1. `frame_is_lag_like_emu()` 必须用**同一套 cycle/掉帧判据**（不得按固定帧号/房间特判）；当前证据只能钉 f1860 这一拍，落地卡必须先用 NMI/体 cycle 探针把判据写成可复算条件。
2. 跳过的是**整次** `main_loop_iter`（含 `FrameCount` 自增）；不能只补/不补 `UpdateWorld` 而让 FC 继续走——#245 的 E1/E2 已证明半修会留下 6B/12B。
3. 不得改 `crates/legacy-core/src/enemy/` 的任何写点；不得改比较工具口径。

## 5. 可证伪判据

- P1（本卡）：实现后 f1864 的 7B 归零；`emu f1864 == rust f1864` 全256B。
- P2：f1869 的 8B 归零（同一相位来源）。
- P3：若相位修好后 f2044 仍差 12B（实测字段：`$0401`60/61、`$0405`24/88、`$0411`217/218、`$0415`94/30、`$0420`216/217、`$0421`167/168、`$0425`93/29、`$042A`0/3、`$0431`89/90、`$0435`88/24、`$0445`19/83、`$0455`83/19），则 f2044 是独立内容差，另开卡；若 f2044 也归零，则先前它只是同一次相位漂移的延续。
- 否证：若实现后 f1864 仍 7B 且 FC 仍差1，说明 lag 判据没有命中该拍；若 FC 相等但 7B 仍在，说明还有移动门/写点差异，本卡结论被推翻，需重开。

## 6. 与 #257 的关系（需更正）

#257 §0/§3 将 f1864 记为「更新轴首个内容差异」。本卡给出反证：同帧 7B 在跨一拍比较下为 0B，且 FC 差1可解释全部 7B。建议：

- 将 #257 的「首个内容差异」改为「首个相位漂移帧」，并注明真内容差需在相位修正后重算；
- 不要把 f1864 当作敌人写点 bug 的实现目标；
- #257 的 42 族与 M1–M4 统计仍有效（它们基于连续全帧 trace，不受更新轴相位口径影响），只需在文档加一条口径注。

## 7. 边界

- A：7B 表、`emu f1864==rust f1863` 全256B、FC 表、`$0401`/data05 写点、Crawler 门公式。
- B：f1860 是「emu 未完成主循环」的具体 cycle 判据（只以 FC 未 +1 与页面相位推断，未直接观测 NMI 预算）。
- C：f2044 是否独立内容差（未做逐槽写点；只知它不能用跨一拍解释）。12 字节表来自对影同口径复跑（`--frames 2100 --axis updates --lag-oracle lag-frames-full-gameplay.json`），作为 P3 判据的期望值。
- 本卡写面只有本文件；`crates/`、`tools/` 零改动。

## 8. 复跑命令

```bash
# 7B 与跨相位
python3 - <<'PY'
import json,glob
E={};R={}
for p in glob.glob('/tmp/r257s/emu/seg-*.jsonl'):
 for l in open(p):
  d=json.loads(l);E[d['f']]=bytes.fromhex(d['w']['ens'])
for l in open('/tmp/r257s/rust/full.state.jsonl'):
 d=json.loads(l);R[d['f']]=bytes.fromhex(d['w']['iram'])[0x300:0x400]
for f in (1864,1869,2044):
 print(f, E[f]==R[f], f-1 in R and E[f]==R[f-1])
PY
# FC 探针
python3 tools/scenario_run.py run /tmp/probe259fc.txt
```
