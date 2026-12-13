# #576 Crawler 转角实现：先红读数与「无合法变更」交付

结论：按 `docs/spec/crawler-turn-fix.md` 的 §3.1/§4 P2，**转角分支不是这 2px 的杠杆**；
任何只改 `crawler_ai`/`outer_corner`/`reorient` 的实现都无法让槽 4 终点从 `0x3F` 到 `0x41`。
本卡因此按「先红 + 等价性论证 + 前置依赖」交付，`crates/` 零改动。

## 1. 先红：槽 4 终点 `0x3F`

命令（FCEUX 腿，同一 run 双端）：

```
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 580 --start 28 --out /tmp/r576 \
  --allow-rust-missing --emu fceux
```

读数（`rust.state.jsonl` 的 iram `(0x440-0x100)*2`；FCEUX `frames.jsonl` 的 `ens[0x40]`）：

| f | 508 | 509 | 510 | 511 | 512 | 513 | 514 | 515 | 516 | 517 | 518 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| emu Y4 | 0x3A | 0x3B | 0x3B | 0x3B | 0x3C | 0x3D | 0x3E | **0x3F** | 0x40 | **0x41** | 0x41 |
| rust Y4 | 0x39 | 0x3A | 0x3B | 0x3C | 0x3D | 0x3E | 0x3E | **0x3E** | 0x3F | **0x3F** | 0x3F |

⇒ f517 后槽 4 Rust 终点 `0x3F`、emu `0x41`，差 2px；停在 f515 之后由对象停更决定（#574）。

槽 5 同窗也发散（f520：Rust `0x43`、emu `0x42`），并非卡面假设的「槽 5 轨迹不变」——
这进一步说明差来自停更相位而非转角分支。

## 2. 为什么改转角无效（规格 §3.1、§4 P1/P2）

- `CrawlerFlipDirection` 只写 `$0405.bit0`；`InsideCornerCheck` 只写 `$0405` 或 `$040A`；
  **三条转角例程都不写 `$0400,X`（Y）**（`refs/m1disasm/SRC/enemies/crawler.asm:4-70`）。
- 终点 = 最后一次成功 `EnemyMoveOnePixelDown` 的次数；差来自**停更前少走两步**。
- 停更由 `crawler_move_gate(FC)` 决定（`crawler.asm` `ShouldCrawlerMove` → `07:F852`），
  Rust `$2D` 与 emu 差 `0x0B`（#574 §3.3）⇒ gate 的 6/8 帧相位错开。
- 只做 §3.2 的等价重构（内角提升为独立调用）时，P1 预测所有字节不变；实测端点仍 `0x3F`。
  这是否证而不是失败：按 P2，若只改转角却变成 `0x41`，反而说明规格的「0px」被推翻。

## 3. 前置依赖与建议

- 真正前置：`$2D FrameCount` 的来源/刷新历史对齐（`frame/tick.rs:365`，属 #575 §3.3），
  之后复跑 70 帧才可能到 `0x41`。
- 本卡建议缩为「否证交付」：接受本文件的先红读数 + 规格一致性论证；
  实现（`$2D` 对齐）另开卡，或挂到 boot/FrameCount 主线之后。
- 边界：本文件只改文档；`crates/` 零改动；`check` 基线不受影响。
