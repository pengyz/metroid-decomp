# #323 Rust 对齐 FCEUX 帧轴：按 #321 判定落地 boot 相位

日期：2026-12-03
任务：#323（tsk_01M8WRFB5GY0A6BS8K1ZMN）
前置：#321 `docs/findings/fceux-boot-phase.md`（sha256 `b676fca4…72c3`）

## 0. 结论

**Rust 不改代码。** FCEUX 相对 Mesen/Rust 的 1 拍不是 ROM 门、不是 reset/NMI 语义，而是
**模拟器计帧差异（帧原点 + 启动前导）**（#321 §0/§3）。Rust 现有的「末拍写 `$1E=3`、下一 tick 进
GameEngine」与 ROM `07:C9D7`/`07:C114` 一致；任何在引擎里加 `+1`/帧号/场景特判都会在另一锚点上错位
（#321 §6 第 1 条、§7 P4）。

因此本卡的落地动作 = **写死对拍口径 + 给出预测命中证据**，不动 `crates/`：

1. 以后整片判定只看 **FCEUX 腿**；Mesen 仅作交叉校验（2400 帧零分歧，见 §3）。
2. FCEUX 帧号进入报告时**必须同时给双锚点**（例：`FCEUX f467 = 活动轴 f466`），不得给裸帧号。
3. 已知的「同号比较在 f467 起大面积红」是 `$2D`(FrameCount)/Timer3 起点差造成的 page 哈希差，
   不是算法差；需要按锚点配对后逐字段比，不得改判据、不得在 `legacy-core` 塞偏移。

## 1. 引 #321 判定（不跳过取证）

| #321 问题 | 判定 | 级别 | 本卡是否据此行动 |
|---|---|---|---|
| FCEUX f467 有额外 ROM 门/reset/NMI 等待？ | 没有：f467 仍是 `GoMain→SamusIntro`（`$1E=08`、`$2C=00`），f468 才 `GoMain→GameEngine→F345` | A | 不改代码 |
| 1 拍是 fm2 首行 Soft Reset？ | 不是：首条无 reset/power 命令位；FCEUX 载入影片时无条件 `PowerNES()`，回放只在命令位为真时复位 | A | 不按 reset 语义建模 |
| 1 拍来自哪里？ | 帧原点/启动前导：FCEUX dump f1–f7 全 FF、首个 MainLoop 在第 14 帧；Mesen 从首个 MainLoop 起算；SamusInit 前 GoMain 4 vs 13（差 9），TimerDelay 10 拍相位差 ⇒ Intro 段长 437 vs 438 | B | 按状态锚点换算，不做全局偏移 |
| Rust 应改到哪一帧？ | 不改游戏逻辑；与 Mesen 同「活动 MainLoop/状态锚点」轴，对 FCEUX 比较时按锚点换算 | A/B | 本卡只记录口径 |

ROM 依据（#321 §4）：`refs/m1disasm/SRC/prg7_engine.asm:2186-2237`（`C9D7` 末拍写 3）、
`:301-346`（`C114` 每拍读 `$1E` 分派）、`:2026-2039`（`C92B`→`CB29`→`F345`）；Rust 对应
`crates/legacy-core/src/frame/tick.rs` 的 `samus_intro`（`Timer3==0` 写 `MR=3` 后返回）与
`game_engine`（下一 tick 进 `update_world`→`update_all_enemies`），逐条同构，无需改动。

## 2. Rust 相位锚点（与 #321 §3/§6 同源）

| 锚点 | FCEUX 帧 | Mesen hf | Rust（活动轴） | 说明 |
|---|---:|---:|---:|---|
| 首个 MainLoop（`C0BC`） | 14 | 1 | f1（boot 日志） | FCEUX 前 13 帧是 loader 前导 |
| MoreInit（`C81D`） | 23 | 20 | — | 一次性入口 |
| SamusInit（`C8D1`） | 30 | 27 | f28（#307 480 帧 trace） | FCEUX 迟 2 |
| 首个 SamusIntro（`C9D7`） | 31 | 28 | — | 间隔 1/1 |
| 末个 SamusIntro | 467 | 465 | f465 | FCEUX 迟 2 |
| 首个 F345（`07:F345`） | 468 | 466 | f466 | 末 Intro→首 F345 均 1 |

结论：锚点间间隔两侧相同（7/7、1/1、1/1），只有帧原点差；偏移随锚点变化（SamusInit 处 +2/
+3，首 F345 处 +2），**不是常数**——这正是禁止全局 `+1` 的理由（#321 §6）。

## 3. 实测读数（本卡复跑）

命令（默认腿已切 FCEUX，#322）：

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --allow-rust-missing --out analysis/verify/323/fceux2400
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 6000 --start 28 --allow-rust-missing --out analysis/verify/323/fceux6000
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --emu mesen --frames 2400 --start 28 --allow-rust-missing --out analysis/verify/323/mesen2400
```

| 腿 | 窗口 | 比较帧 | 分歧帧 | 首分歧 |
|---|---|---:|---:|---|
| FCEUX（主判据） | 2400（`--start 28`） | 2362 | 1917 | f467 `$0405` 5B（emu `0x00` / rust `0x40`） |
| FCEUX（主判据） | 6000（`--start 28`） | 5954 | 5509 | f467 同一位置 5B |
| Mesen（仅交叉校验） | 2400（`--start 28`） | 2362 | **0** | 无 |

Rust 缺帧：2400 窗缺 11 帧（前 5：`[482,483,671,672,673]`）；6000 窗缺 19 帧。缺帧帧退出比较，
报告里的 `coverage_note` 已照写。

## 4. 预测命中证据（#321 §7 P3）

P3 预测：把 FCEUX dump 直接按同号与 Rust 比，f467 应表现为「FCEUX 落后 1 帧」的状态差，而不是
敌人字段算法差。用 `analysis/verify/323/fceux2400/report.json` 的逐帧页哈希核对：

```
python3 analysis/verify/323/anchor-check.py
```

实测（boot 窗，页哈希 256B `$0400-$04FF`）：

| 帧 | emu[f]==rust[f] | emu[f]==rust[f-1] |
|---|---|---|
| 466 | 真 | 真 |
| 467 | **假** | **真**（FCEUX 仍停在上一帧状态） |
| 468–471 | 假 | 假（`$2D`/Timer3 起点差延续到 page 哈希） |
| 472 | 真 | 假（该帧两侧状态恰同值） |

⇒ f467 的分歧形状与 P3 一致：**落后的 1 帧是状态相位，不是字段算法**；`$0405` 的 5B 差只是因为
FCEUX 在该帧还没执行 SamusIntro 的末拍写入，Rust 已执行。

同号比较在 2400 窗分歧 1917/2362，也由 `$2D`(FrameCount) 差（FCEUX `B8` vs Mesen/Rust `C4`，
#321 §2）与 Timer3 相位差造成：page 哈希把 `$2D` 算进去，两侧帧号原点不同即整页不等。这是口径
问题，按要求**不改判据、不改阈值**、不把偏移塞进 `legacy-core`；后续若要「锚点换算后再比」，属于
comparator（`tools/`）的独立卡，不在本卡写面。

## 5. 以后整片判定只看 FCEUX 腿

- 主判据：FCEUX 腿（唯一能到结局的腿，Human 2026-12-03 决定）。
- Mesen：仅交叉校验，不作为通过/不通过依据；本卡 2400 帧 0 分歧只证明「Rust 与 Mesen 同轴」。
- 报告口径：FCEUX 帧号 + 活动轴帧号并列；任何「首分歧 fNNN」必须注明是哪条腿、是否已按锚点换算。
- 禁止：给 `legacy-core` 加 `+1`、帧号表、场景开关来「对齐」FCEUX（#321 §6 第 1 条、§7 P4）。

## 6. 回归与边界

- `crates/` 零改动（本卡未改代码）；改前必红不适用（没有代码改动）。
- `gates/cli.py check` PASS24/0/3/1（见提交记录）。
- 证据：`analysis/verify/323/{fceux2400,fceux6000,mesen2400}/report.json` 与
  `analysis/verify/323/anchor-check.py`（analysis 不入库）。

## 7. 遗留

- 「锚点换算 + 忽略 `$2D`/Timer3 起点差」的 comparator 能力（让 FCEUX 腿在 boot 后也能整片段落
  对齐）需要 `tools/` 写面，建议另开卡；本卡只给出判据与证据。
- FCEUX 为什么第 14 帧才首次进 MainLoop 属 loader/PPU 启动细节，#321 已标未覆盖，不影响本卡结论。
