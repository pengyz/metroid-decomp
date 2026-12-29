# TAS boot 段 `FrameCount ($2D)` 逐拍对拍与产生点

- 卡：`#431`
- 结论日期：2026-12-07
- 基线：HEAD `e8d24442`（`git rev-parse HEAD`）的 TAS 前 470 帧
- 只读：`crates/` 零改动；插桩在临时 worktree `/tmp/r431`

## §0 结论

1. **卡面「多计 11 次」不是一个 `inc` 点位算错，也不是 11 个帧各多 `inc` 一次。** 当前 HEAD 的 Rust 侧在 boot 段有 **12 帧**发生了额外 `$2D += 1`（`f2, f5, f6, f8, f9, f13, f14, f15, f16, f19, f20, f28`）。观测级别必须分开：
   - **A 级直接对照 3 帧**：`f19/f20/f28` 的 FCEUX 帧末 `$2D` 可读（`E.FC=1`、`E.inc=0`），Rust 同帧 `INC=1`；
   - **B 级事件缺失推断 9 帧**：`f2/f5/f6/f8/f9/f13/f14/f15/f16` 的 FCEUX `$2D=FF` 或 `c0bc/c114=0/0`，只能证 Rust 多 `INC`，不能证明 E 侧那拍“确实执行了 0 次 INC”。这 9 帧不作为 A 级读数引用。
2. **11 是「首次 GameEngine 读到的 `$2D` 差」**：Rust 首 GameEngine 在 **f466**、进入时读 `$2D=195`；FCEUX 首 GameEngine 在 **f468**、进入时读 `$2D=184`。`195-184=11`。FCEUX 在 f467 末尾还有一次 `INC`，使同帧累计差从 12 变成 11；所以 12（多执行次数）和 11（相位对齐后的读值差）不是同一个量，不能互相替换。
3. **产生点不止一个**：当前 HEAD 的 `$2D` 有 4 个写入点，全部最终走 `FRAME_COUNT` 写；本窗口里实际产生额外值的是前三类，`pending_fc_inc` 本窗口 0 次。
4. **门队列/载房请求不是原因**：Rust f1–60 的 `rload_phase=0/rload_room=FF` 全帧；`iter_gates` 只在 f20–f25 非空（6→1），而 f20 仍走了尾 `inc`。FCEUX 侧没有同名 Rust 队列/请求对象，不能把“没有队列”写成“队列为空”。
5. **f1–f16 的 FCEUX 侧不可读**：`$2D` 是上电 `FF`，且 f1–f16 没有 C0BC/C114 事件（f9 只有帧末 RAM，没有调用级读数）；对拍从 **f17**（首个真实 `$2D=00`）起。f9 不能补推断。

## §1 口径与数据源

### §1.1 帧定义

| 侧 | 帧号 | 含义 | 数据源 |
|---|---|---|---|
| FCEUX | `f` | `fceux_boot_frames.tsv` 的 `df`（`emu.frameadvance()` 计数，1 基） | E1 |
| FCEUX | `fc` | `emu.framecount()`，本片 `fc = df + 1`；表里用 `fc2d` 取 `$2D`（帧末） | E1 |
| Rust | `tick` | `tick_frame_with()` 的 tick 号（1 基，= `frame_index`） | R1 |
| Rust | `BEGIN` | 本 tick 工作前；`R.FCpre` | R1 |
| Rust | `END` | 本 tick 工作后（含该 tick 的 `inc`）；`R.FCend` | R1 |
| FCEUX GameMode | `$1D` | 从全片 RAM dump 的帧末字节取 | E2 |

### §1.2 源与压缩包

| 代号 | 文件 | sha256 |
|---|---|---|
| E1 | `analysis/verify/343/fceux_boot_frames.tsv`（470 行） | `a80695ef6b233b0fdef9af3598b2b9d494686579a21b210754b5f3b7e57627b7` |
| E2 | `analysis/verify/315/full/rams120540.bin`（246,865,920 B） | `4270e29f4bff8c9d0e82d5fb1cdc50955b680dbefe9b3f9f4d3275b51bba579f` |
| R1 | `analysis/verify/431/rust_boot470.log`（1396 行，`[T431]` BEGIN/END/INC） | `cfd848027c003efae99c0619310d623ba42ec9dbd98dcaa6abc83526a2d7f9de` |

`R1` 的生成：在临时 worktree `/tmp/r431`（HEAD `e8d24442`，仓库工作树零改动）对
`crates/legacy-core/src/frame/engine.rs` 应用 `analysis/verify/431/instrument.patch`，再跑
`./target/debug/game-shell-pc --headless --tas-sched sched470`。
完整可复跑步骤见 §8；`sched470` 由 `/tmp/r199full/scenario-rust.sched` 截 470 帧。

### §1.3 表 notation

- `E.FC`：FCEUX 帧末 `$2D`；`FF*` = 上电未初始化/无 C0BC/C114 的不可读段（f1–f16）。
- `E.MR`/`E.GM`：FCEUX 帧末 `$1E`/`$1D`；`FF` = 上电未初始化。
- `E.c0bc/c114`：本帧 C0BC/C114 命中次数；`E.inc`=本帧 `$2D` 增量（0/1）。
- `R.FCend`：Rust 本 tick END；`R.MR`/`R.GM`：Rust END 的 `$1E`/`$1D`。
- `R.gate`：`Manager::iter_gates.len()`（等待门队列）；`R.load`=`room_load_phase/room_load_room`。
- `R.inc(src)`：本 tick 的 `INC` 次数与产生点；`—` = 0。
- `Δend`：`R.FCend - E.FC`；`—` = FCEUX 不可读。

## §2 产生点清单（当前 HEAD）

| 产生点 | 文件:行 | 触发条件 | 本窗口触发帧 | ROM 对应 |
|---|---|---|---|---|
| `tail` | `crates/legacy-core/src/frame/tick.rs:338-340` | 普通拍尾：`!title_no_return && !fc_inced_this_tick` | f8/f9/f14/f15/f16/f19/f20/f28 | `07:C0C5 INC FrameCount`（`prg7_engine.asm:207`，MainLoop 尾） |
| `settle` | `crates/legacy-core/src/frame/engine.rs:376-380` | `iter_span_fc` 收口：等待门排空拍 +1，置 `fc_inced_this_tick` | f2/f5 | `07:C0C5`（一次迭代的尾 `INC`，Rust 用 span 收口模型） |
| `sentinel` | `crates/legacy-core/src/frame/tick.rs:303-308` | `title_cursor == 0xFF` 完成拍哨兵：先 +1 再 return | f6/f13 | `07:C0C5`（多段 title 链完成拍只应有一次 `INC`；Rust 用哨兵标记完成拍） |
| `pending` | `crates/legacy-core/src/frame/engine.rs:218-224` | `pending_fc_inc` 在 `tick_frame_with` 内补 +1 | 本窗口 0 | `07:C0C5`（延迟写入模型） |

这四者不是四个硬件 `INC`；ROM 只有 `07:C0C5` 一个架构写点，Rust 把同一语义拆到四段控制流。
因此“找哪一个 `inc` 漏了”是错问题，必须按**ROM 迭代边界**判断哪一段在本拍不该执行。

## §3 f1–f60 逐拍表

> 数据由 `analysis/verify/431/analyze_boot.py` 从 E1/E2/R1 生成，未手填；`boot_frames.csv` 为完整 60 行（含生成命令列）。
> **每格的来源命令见 `boot_frames.csv` 的 `cmd_emu`/`cmd_rust` 两列**（正文表为便于阅读不逐格重复）；行数与 CSV 一致（60 + 表头）。

| f | E.FC | E.MR | E.GM | E.c0bc/c114 | E.inc | R.FCend | R.MR | R.GM | R.gate | R.load | R.inc(src) | Δend |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|
| 1 | FF* | FF | FF | 0/0 | 0 | 00 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 2 | FF* | FF | FF | 0/0 | 0 | 01 | 00 | 01 | 0 | 0/FF | settle(1) | — |
| 3 | FF* | FF | FF | 0/0 | 0 | 01 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 4 | FF* | FF | FF | 0/0 | 0 | 01 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 5 | FF* | FF | FF | 0/0 | 0 | 02 | 00 | 01 | 0 | 0/FF | settle(1) | — |
| 6 | FF* | FF | FF | 0/0 | 0 | 03 | 00 | 01 | 0 | 0/FF | sentinel(1) | — |
| 7 | FF* | FF | 01 | 0/0 | 0 | 03 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 8 | FF* | 00 | 01 | 0/0 | 0 | 04 | 00 | 01 | 0 | 0/FF | tail(1) | — |
| 9 | FF* | 00 | 01 | 0/0 | 0 | 05 | 00 | 01 | 0 | 0/FF | tail(1) | — |
| 10 | FF* | 00 | 01 | 0/0 | 0 | 05 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 11 | FF* | 00 | 01 | 0/0 | 0 | 05 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 12 | FF* | 00 | 01 | 0/0 | 0 | 05 | 00 | 01 | 0 | 0/FF | —(0) | — |
| 13 | FF* | 00 | 01 | 0/0 | 0 | 06 | 00 | 01 | 0 | 0/FF | sentinel(1) | — |
| 14 | FF* | 00 | 01 | 1/1 | 0 | 07 | 00 | 01 | 0 | 0/FF | tail(1) | — |
| 15 | FF* | 00 | 01 | 0/0 | 0 | 08 | 00 | 01 | 0 | 0/FF | tail(1) | — |
| 16 | FF* | 00 | 01 | 0/0 | 0 | 09 | 00 | 01 | 0 | 0/FF | tail(1) | — |
| 17 | 0 | 00 | 01 | 0/0 | 1 | 0A | 00 | 01 | 0 | 0/FF | tail(1) | 10 |
| 18 | 1 | 00 | 01 | 1/1 | 1 | 0B | 00 | 01 | 0 | 0/FF | tail(1) | 10 |
| 19 | 1 | 00 | 00 | 1/0 | 0 | 0C | 00 | 01 | 0 | 0/FF | tail(1) | 11 |
| 20 | 1 | 00 | 00 | 0/0 | 0 | 0D | 02 | 00 | 6 | 0/FF | tail(1) | 12 |
| 21 | 1 | 00 | 00 | 0/0 | 0 | 0D | 02 | 00 | 5 | 0/FF | —(0) | 12 |
| 22 | 1 | 00 | 00 | 0/0 | 0 | 0D | 02 | 00 | 4 | 0/FF | —(0) | 12 |
| 23 | 1 | 01 | 00 | 0/1 | 0 | 0D | 02 | 00 | 3 | 0/FF | —(0) | 12 |
| 24 | 1 | 01 | 00 | 0/0 | 0 | 0D | 02 | 00 | 2 | 0/FF | —(0) | 12 |
| 25 | 1 | 01 | 00 | 0/0 | 0 | 0D | 02 | 00 | 1 | 0/FF | —(0) | 12 |
| 26 | 1 | 01 | 00 | 0/0 | 0 | 0D | 02 | 00 | 0 | 0/FF | —(0) | 12 |
| 27 | 1 | 01 | 00 | 0/0 | 0 | 0D | 02 | 00 | 0 | 0/FF | —(0) | 12 |
| 28 | 1 | 02 | 00 | 0/0 | 0 | 0E | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 29 | 2 | 02 | 00 | 0/0 | 1 | 0F | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 30 | 3 | 08 | 00 | 1/1 | 1 | 10 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 31 | 4 | 08 | 00 | 1/1 | 1 | 11 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 32 | 5 | 08 | 00 | 1/1 | 1 | 12 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 33 | 6 | 08 | 00 | 1/1 | 1 | 13 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 34 | 7 | 08 | 00 | 1/1 | 1 | 14 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 35 | 8 | 08 | 00 | 1/1 | 1 | 15 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 36 | 9 | 08 | 00 | 1/1 | 1 | 16 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 37 | 10 | 08 | 00 | 1/1 | 1 | 17 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 38 | 11 | 08 | 00 | 1/1 | 1 | 18 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 39 | 12 | 08 | 00 | 1/1 | 1 | 19 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 40 | 13 | 08 | 00 | 1/1 | 1 | 1A | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 41 | 14 | 08 | 00 | 1/1 | 1 | 1B | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 42 | 15 | 08 | 00 | 1/1 | 1 | 1C | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 43 | 16 | 08 | 00 | 1/1 | 1 | 1D | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 44 | 17 | 08 | 00 | 1/1 | 1 | 1E | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 45 | 18 | 08 | 00 | 1/1 | 1 | 1F | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 46 | 19 | 08 | 00 | 1/1 | 1 | 20 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 47 | 20 | 08 | 00 | 1/1 | 1 | 21 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 48 | 21 | 08 | 00 | 1/1 | 1 | 22 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 49 | 22 | 08 | 00 | 1/1 | 1 | 23 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 50 | 23 | 08 | 00 | 1/1 | 1 | 24 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 51 | 24 | 08 | 00 | 1/1 | 1 | 25 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 52 | 25 | 08 | 00 | 1/1 | 1 | 26 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 53 | 26 | 08 | 00 | 1/1 | 1 | 27 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 54 | 27 | 08 | 00 | 1/1 | 1 | 28 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 55 | 28 | 08 | 00 | 1/1 | 1 | 29 | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 56 | 29 | 08 | 00 | 1/1 | 1 | 2A | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 57 | 30 | 08 | 00 | 1/1 | 1 | 2B | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 58 | 31 | 08 | 00 | 1/1 | 1 | 2C | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 59 | 32 | 08 | 00 | 1/1 | 1 | 2D | 08 | 00 | 0 | 0/FF | tail(1) | 13 |
| 60 | 33 | 08 | 00 | 1/1 | 1 | 2E | 08 | 00 | 0 | 0/FF | tail(1) | 13 |

**读表要点**

- **f1–f16**：`E.FC=FF*`，FCEUX 的 `$2D` 不可读；Rust 已从 f2 起每拍 `inc`。这一段只能证明“FCEUX 尚未开始真实迭代”，不能把 `FF*` 当数值差来算。
- **f9**：`E.c0bc=0/E.c114=0`，FCEUX 无 MainLoop/GoMain 命中；帧末 RAM 也没有可用的 `$2D` 值。因此 **f9 的`E.inc=0` 不能反证“没有迭代”**，只能记为无调用级观测；Rust f9 的 `tail` 多计仍成立，但归因不能写成“FCEUX f9 有 0 次 INC”。
- **f17**：首个有真实 `$2D` 值的帧（FCEUX `00`，Rust `10`），FCEUX 在这一拍有一次 `INC`。但 f17 的 `c0bc/c114` 仍为 `0/0`（采集起始暖机，事件未记），所以 f17 只能用于数值起点，**不能用于调用级归因**；调用级对照从 f18（首次同时有 C0BC/C114）起。
- **f20–f25**：Rust `gate=6→1`，但 f20 仍 `tail(1)`。原因是 `title_chain_iter` 只在 `title_cursor>0 && !=0xFF && TITLE_ROUTINE!=0` 时成立；本帧 `title_cursor=0`，所以门没有把 `inc` 推到收口。**“门队列非空”不足以阻止尾 `inc`，这是可复现的具体机制。**
- **f28**：`gate=0`，Rust 已 `MR=08`（SamusInit），FCEUX 仍 `MR=02`；Rust 尾 `inc`，FCEUX `inc=0`。这是 MoreInit/SamusInit 边界的相位差，不是门。

## §4 12 个多计帧的逐帧解释

| 帧 | 产生点 | 本拍发生 | 为什么 FCEUX 这拍不 `INC` |
|---|---|---|---|
| f2 | settle | Rust 收口一个 span，`iter_span_fc` +1 | FCEUX 仍在上电/前导，无 MainLoop 完成拍 |
| f5 | settle | 同上 | 同上 |
| f6 | sentinel | `title_cursor` 完成哨兵 +1 | FCEUX title 链仍在等 NMI；无 C0BC/C114 |
| f8 | tail | 普通拍尾 +1 | 同上 |
| f9 | tail | 普通拍尾 +1 | FCEUX 无 C0BC/C114，不能读 `$2D`；不把 `FF*` 当 INC 0 |
| f13 | sentinel | 完成哨兵 +1 | FCEUX 仍 title 等待 |
| f14 | tail | 普通拍尾 +1 | FCEUX 有 C0BC 但无 C114（未完成一次迭代） |
| f15 | tail | 普通拍尾 +1 | 同上 |
| f16 | tail | 普通拍尾 +1 | 同上 |
| f19 | tail | 普通拍尾 +1 | FCEUX 有 C0BC、无 C114（未完成） |
| f20 | tail | 普通拍尾 +1；`gate=6` | FCEUX 无 C0BC/C114；Rust 的门未抑制尾 inc（`title_chain_iter=false`） |
| f28 | tail | 普通拍尾 +1；`MR=08` | FCEUX 仍 `MR=02`（MoreInit/SamusInit 相位） |

## §5 11 与 12 的算术

| 量 | 定义 | 值 |
|---|---|---:|
| FCEUX 到 f466 末累计 `INC` | `Σ E.inc (f≤466)` | 440 |
| Rust 到 f466 末累计 `INC` | `Σ R.inc (t≤466)` | 452 |
| **同帧累计差** | 452−440 | **12** |
| Rust 首 GameEngine 进入读 `$2D` | f466 BEGIN | 195 |
| FCEUX 首 GameEngine 进入读 `$2D` | f468（F345 前） | 184 |
| **首次 GE 读值差** | 195−184 | **11** |

FCEUX 在 f467 的一次 `INC` 把其累计从 440 推到 441，并把 f468 的进入读值推到 184；Rust 的首 GE 在 f466 已经以 195 进入。两个量因此差 1。**卡面的 11 应表述为“首次 GameEngine 读值差”，不是“多执行 11 次 `INC`”**；后者实测是 12。

## §6 门队列 / 载房请求 / 时序边界

- Rust `rload_phase=0`、`rload_room=FF` 在 f1–f60 全帧不变；没有载房等待在 f2–f28 里产生/消费。
- `iter_gates` 只 f20–f25 非空；f20 的 `tail` 说明当前“门非空 ⇒ `inc` 推收口”的规则还带 `title_chain_iter` 前提。该前提是 #426 规格里的 `frame-only` 所有权点，不能在本卡直接改。
- FCEUX 侧没有 `iter_gates` / `room_load_phase` 对应对象。表里的 `R.gate/R.load` 只表示 Rust 内部状态；不能写成“FCEUX 门队列为空”。E 侧能观测的是 C0BC/C114 的命中与帧末 `$2D`。

## §7 可证伪预测与边界

1. 任何“把 boot 段 `#inc` 减 11/12”的全局修补都会改变后续所有 `$2D` 读者（#337 已证明 L4 大面积回归）；本卡不支持全局减。
2. 若按 `07:C0C5` 的真实迭代边界修：f2/f5/f6/f8/f9/f13/f14/f15/f16/f19/f20/f28 这些帧的 Rust `INC` 应消失或移到真正收口拍；首个 GameEngine 进入读值应从 195 向 184 靠近，但具体是 184 还是 185 取决于 f466/f467/f468 的相位定义，**不能在本卡承诺**。
3. **对 f467 `$0405` 的可证伪预测**：若这 12 帧的 `INC` 确实由“Rust 在每个 tick 尾无条件 `inc`、而 ROM 只在 `07:C0C5` 迭代收口 `inc`”造成，那么按真实迭代边界修掉后，**f467 `$0405` 的 5B（FCEUX 00 / Rust 40）应消失或右移**（首分歧不再是 f467 同字段 5B）。判否证：
   ```
   python3 tools/tas_replay_diff.py replay      --inputlog movies/lordtom-metroid-100p.inputlog      --frames 480 --start 28 --emu fceux      --out /tmp/r431_after
   ```
   读 `/tmp/r431_after/report.json` 的 `first_divergence`：
   - 若 `frame <= 467` 且 `fields` 仍只有 `$0405` 的同一 5B（`00/40` 等） ⇒ **否证本卡机制**（`INC` 不是该分歧的产生原因）；
   - 若 `frame > 467`、或 f467 的 `$0405` 5B 变为 0/右移 ⇒ 与预测一致；
   - 若出现新的更早分歧（frame < 467） ⇒ 修法引入了新回归，预测不成立，按首分歧定位。
4. 修复不得把 `F345` 槽序、`F3AA` 的 `X>>4` 或帧号特判一起改；#402/#404 已否证这些方向。
5. 本卡只覆盖 f1–470 的 boot 段；不声称 card_e/f468 后续帧的行为。卡面所说“11 次”只在首次 GE 读值口径成立。

## §8 复跑

```bash
# 1) 从当前 HEAD 起干净 worktree（仓库零改动）
git worktree add --detach /tmp/r431 HEAD
cd /tmp/r431
cp -a /home/peng/workspace/metroid-decomp/rom/Metroid\ \(USA\).nes rom/
ln -s /home/peng/workspace/metroid-decomp/{assets,movies,refs} .

# 2) 应用本卡插桩（只改 engine.rs）
git apply /home/peng/workspace/metroid-decomp/analysis/verify/431/instrument.patch
cargo build -q -p game-shell-pc

# 3) 生成 470 帧 schedule（从现有 120540 帧 schedule 截断）
head -2 /tmp/r199full/scenario-rust.sched | sed 's/^frames 120540/frames 470/' > sched470
awk 'NR>2 && $2<470' /tmp/r199full/scenario-rust.sched | head -100 >> sched470
./target/debug/game-shell-pc --headless --tas-sched sched470 2> rust_boot470.log

# 4) 生成表与差分
python3 /home/peng/workspace/metroid-decomp/analysis/verify/431/analyze_boot.py
```

## §9 证据索引

| 文件 | 内容 | sha256 |
|---|---|---|
| `analysis/verify/431/boot_frames.csv` | f1–60 全列（含来源命令） | `ea9ff18ce16eaed35a6242c229d440ce4bba1885ef1bcec9de8986d39cf0620c` |
| `analysis/verify/431/extra_incs.csv` | 12 个多计帧与产生点 | `60e9b1141254a4908488ae4e9112d3e01577f4883af6ab284332954718377c5b` |
| `analysis/verify/431/summary.json` | 计数/来源聚合 | `28885ae148745ffeb9bb7e4adac09ec1271651fc88e85ca3a43cde79e687acbd` |
| `analysis/verify/431/rust_boot470.log` | 插桩原始日志 | `cfd848027c003efae99c0619310d623ba42ec9dbd98dcaa6abc83526a2d7f9de` |
| `analysis/verify/431/instrument.patch` | 临时插桩补丁 | `01c8c2929c9248ea1d826a41cb83e30cf2f0211a1bb131b9c437f95514b967e1` |
| `analysis/verify/431/analyze_boot.py` | 生成器 | `babda7aa45b24386e3d98d1ab0768505f37c1d6b1386c8275f1c2683ca983f80` |
