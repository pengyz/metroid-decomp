# `$FC ScrollY` 恒 0 审计：写点清单、可达性与裁决（#573）

**结论：不是缺陷、不修代码。** Rust 的竖滚写路径存在且与 ROM 同构；`$FC` 恒 0 是因为 TAS 在 f484 已分叉，
远未进入 FCEUX 首个竖滚段（f3001），属 #571 所说的「下游现象」。取证矩阵见 §4。

## 1. ROM 侧 `$FC` 写点（`bank:addr` + 触发条件）

`ScrollY` 定义：`refs/m1disasm/SRC/constants_ram.asm:817`（`$FC`）。

| bank:addr | 触发条件 |
|---|---|
| `07:C0BC` 尾部 `sty ScrollY`（`prg7_engine.asm:138`） | ResetRAM/A0？复位的清零初值（与 `$FD` 同段） |
| `07:C801` `AreaInit`：`sta ScrollY`（`prg7_engine.asm:1829`） | 换区初始化清零 |
| `07:E53F` `ScrollVertically_Merge`：`stx ScrollY`（`prg7_engine.asm:7691`） | 竖滚每帧 `(ScrollY+1)%(SCRN_VY-1)`，到 `$EF` 切名表后回 `$00` |
| `bank3:$?` `sta ScrollY`（`prg3_tourian.asm:1199`） | Tourian 过场/结局脚本写 |
| `prg0`：`sta ScrollY`（`2329`）、`inc ScrollY`（`4015`）、`sta ScrollY`（`4025`） | 标题/片头滚动 |

## 2. Rust 侧写点

统一入口 `world/camera/mod.rs:50 set_scroll_y`（写 `SCROLL_Y`）；实际调用者：

| Rust 位置 | 对应 ROM |
|---|---|
| `world/camera/scroll.rs:289/335`（`ScrollVertically_Merge` 分支） | `07:E53F` |
| `samus/physics.rs:620`（进入竖滚门时的相机补偿） | `07:E53F` 调用前的 `Temp` 写入 |
| `world/update.rs:317`（`AreaInit` 清零） | `07:C801` |
| `title/mod.rs:1234/1238`（标题滚动事件） | `prg0:4015/4025` |

`grep -rn "SCROLL_Y" crates/legacy-core/src` 无旁路写点（其余为读/测试）。

## 3. FCEUX 实测（`/tmp/f442/rams.bin`，122700 帧，全片）

- `$FC` 序列：帧 1–6 = `0xFF`（上电 RAM），帧 7 起归 0；
- 首个**真实**非零段 **f3001–f3120**：`239,237,236,…,3`（竖滚下降，`0xEF→0x03`）；同帧 `$5A room=6`、`$74 InArea=0`（区号在滚动完成后写）；
- 之后 `3122–3941、4469–4792、…` 共 **133 段**（与 #570 thread 的「133 段」一致）。

## 4. 取证矩阵（同一 TAS，同帧）

| 帧 | 量 | FCEUX | Rust（`/tmp/qa571-tas/scenario-rust.sched`） |
|---|---|---|---|
| f484 | 首分歧 | — | `$0405` 10B（#571 回归值） |
| f3001 | `$FC ScrollY` | `239`（`0xEF`） | **`0`** |
| f3001 | `$5A Room` | `6` | `0xFF`（未装载） |
| f3001 | `$1E MainRoutine` | `3` | `3` |
| f3001 | 游戏模式 | 游戏中 | `0`（停在 title 链后的分叉路径） |

结论：Rust 的竖滚写路径在 f3001 之前就被更早的分歧挡住，从未到达 `07:E53F`，故 `$FC` 保持 `AreaInit` 写的 0。

## 5. 最小复现 case

当前仓库没有「稳定进入竖滚房并跨屏」的起手 case（`--start-room/--start-map` 组合未能装载；见 `/tmp/c573b.csv` 行 121+ 仍 `room=255`）。
本审计采用的同帧 case 是 **TAS 原片 sched**：

```
cargo run -p game-shell-pc -- --headless \
  --tas-sched /tmp/qa571-tas/scenario-rust.sched --frames 3010 --state-out /tmp/c573c.csv
# 读第 3001 行 scroll_y（=0），与 FCEUX /tmp/f442/rams.bin 第 3001 帧的 0xEF 对照
```

如后续要独立竖滚 case，建议另开卡：以 `07:E53F` 的调用条件（Samus 在竖滚边界按上/下）构造输入脚本，而非改相机。

## 6. 边界

- 未改任何 `crates/`；本卡只写本文档。
- 不重录金值、不改门禁。
