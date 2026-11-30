# F351 槽循环为何在第 6 次后停：f484 `$0405` 10B 的帧内截断点核查

状态：2026-11-30（#230）
范围：只回答 emu 侧「F351 第 6 次后为什么停」与 f484 差异是否由该停点造成；不改 Rust，不提出修复。
写面：仅本文；`crates/`、`tools/` 零改动。

## 0 结论

1. **「第 6 次后停」是 8 槽环的正常结构终点，不是截断。** `UpdateAllEnemies` 用 5 次 `jsr UpdateEnemy` 处理 x=`$50/$40/$30/$20/$10`，第 5 次后 `Xminus16` 把 x 变成 `$00`，`07:F34F bne @loop` 不跳，**顺序落入 `UpdateEnemy` 本体**完成 x=`$00` 的第 6 次；随后 `JumpEngine` 的 ExitSub（`07:C45C rts`）直接返回 `UpdateAllEnemies` 的调用者。没有第 7 次，也没有「预算用完」的分支。
2. 实测每帧 `F351=6 / F3AA=6`，f481–f486 相同；`F37F=2` 只因为只有 2 个槽 status<3 且 `data05&$02==0` 进入可见性检查，不是循环提前结束。
3. 因此 **f484 的 10B 不能归因于 emu 的 F351 截断**。f484 emu 的槽 4/5 确实被更新（X 各 +1、`data05` bit6 各翻一次），页面差异表现为 emu 3 次世界更新、Rust 2 次翻转的奇偶差，以及 Crawler 移动门的一步差。Rust 侧为何少一次更新/多一步移动，本卡未取 Rust cputrace，标「观测不足」（§5）。

## 1 复现口径与计数

旧 trace（#227 交付）：

```
python3 - <<'PY'
import re,collections
c=collections.defaultdict(collections.Counter)
for line in open('analysis/traces/case-span227rom.cputrace.log'):
    m=re.search(r'hf=(\d+) .*memop=([0-9A-F]+)',line)
    if m and m[2] in {'CB29','F345','F351','F37F'}:
        c[int(m[1])+15][m[2]]+=1
for f in range(479,487): print(f,{k:c[f][k] for k in ('CB29','F345','F351','F37F')})
PY
```

| 比较帧 f | hf | CB29 | F345 | F351 | F37F |
|---|---|---|---|---|---|
| 479 | 464 | 0 | 0 | 0 | 0 |
| 480 | 465 | 0 | 0 | 0 | 0 |
| 481 | 466 | 1 | 1 | 6 | 2 |
| 482 | 467 | 1 | 1 | 6 | 2 |
| 483 | 468 | 1 | 1 | 6 | 2 |
| 484 | 469 | 1 | 1 | 6 | 2 |
| 485 | 470 | 1 | 1 | 6 | 2 |
| 486 | 471 | 1 | 1 | 6 | 2 |

新探针（本卡，`analysis/traces/case-f351-230.cputrace.log`，520 帧、20 行 DSL、`ctwindow 460 490`）在同一区间一致：`F345=1/F351=6/F37F=2/F3A7=2/F3AA=6`（f481–486 全部）。f479/f480 无 cputrace 行，因为 `ctwindow` 从 460 开始，不是未被调用；f481 起才进窗。

`case-f351-230.frames.jsonl` 只有 503 行（520 帧），f482/f483 缺 state 行；这是采样缝，不是世界停跑（`$2D` 在 f481–f484 连续 210→211，GameMode/MainRoutine 也连续）。

## 2 停点：`07:F34F bne` 不跳 + 第 6 次是落空

`UpdateAllEnemies ; 07:F345` 的字节（`/tmp/m1lst/SRC/prg7_engine.lst` 行 10664–10669）：

```
07:F345  A2 50        ldx #$50
07:F347  20 51 F3     jsr UpdateEnemy
07:F34A  A6 4B        ldx PageIndex
07:F34C  20 F4 F1     jsr Xminus16
07:F34F  D0 F6        bne @loop
```

`Xminus16 ; 07:F1F4` = `txa / sec / sbc #$10 / tax / rts`（listing 行 10869 附近的独立例程；每轮 x 减 `$10`）。

于是：

| 轮次 | 进入 F351 的 x | F34F 后 x | 路径 |
|---|---|---|---|
| 1 | $50 | $40 | bne taken |
| 2 | $40 | $30 | bne taken |
| 3 | $30 | $20 | bne taken |
| 4 | $20 | $10 | bne taken |
| 5 | $10 | $00 | **bne not taken**，顺序落入 `07:F351` |
| 6 | $00 | — | 执行 `UpdateEnemy` 本体，最后 `JumpEngine` 的 `$C45C rts` 返回 |

不是「循环跑 6 次后 break」：第 6 次根本没有回到 `F34F`。`F351` 的 6 次调用里前 5 次来自 `F347 jsr`，第 6 次来自 `F34F` 落空。

f484（hf469）实测序列（`analysis/traces/case-f351-230.cputrace.log`，只列结构点）：

```
C45C x00                 <- 上一帧 UpdateAllEnemies 的退出
C27C a03 xFF             <- 帧首某个 JumpEngine
F351 x50 ... F34F a40    <- 第1轮后
F351 x40 ... F34F a30
F351 x30 ... C45C
F34F a20 ... F351 x20 ... C45C
F34F a10 ... F351 x10 ... C45C
F34F a00 ... F351 x00 ... C45C   <- 第5轮 bne 落空，第6次无 F34F
```

槽 30/20/10/00 的 `status==0` 时 `JumpEngine` 索引 0 = `ExitSub($C45C) rts`；槽 50/40 `status==2` 走 `F3E6 UpdateEnemy_Active` 后再 `C45C`。**C45C 是 UpdateEnemy 本体的退出，不是截断指令。**

## 3 f484 页面 10B 与「停点」无关

`/tmp/r228i`（#228 的第七版实现跑，表模型不同）f481 与 f484 的敌页：

| 槽 | f481 emu | f481 rust | f484 emu | f484 rust |
|---|---|---|---|---|
| 0 | `00..00` | 同 | `0000...` data05=00 | data05=40 |
| 2 | data05=00 | 同 | data05=00 | data05=40 |
| 3 | data05=00 | 同 | data05=00 | data05=40 |
| 4 | Y28 XC5 **5A** | 同 | Y28 XC6 **1A** | Y28 XC7 **5A** |
| 5 | Y28 X66 **1A** | 同 | Y28 X67 **5A** | Y29 X68 **1A** |

逐字节差（10B）：`$0405/$0415/$0425/$0435`（槽0–3 的 bit6 相反）、`$0445`（槽4 data05）、`$0455`（槽5 data05）、`$0441`（C6/C7）、`$0450`（28/29）、`$0451`（67/68）、`$045A`（00/01）。

从 f481 到 f484 之间 emu 与 Rust 都跨过 3 个比较帧；emu 的槽4 X 只 +1、bit6 从 5A→1A（奇数次翻转），Rust 的槽4 X +2、bit6 5A→5A（偶数次翻转）。**emu 槽4/5 在 f484 确实执行了（X+1、bit6 翻转），并未在 F351 第 6 次后停住**；差异是两边「世界更新次数/移动门次数」的组合差，不是 emu 循环被截断。

`/tmp/r228i/rust.state.jsonl` 在 f482/f483 无行、f484 有行；同一份 emu frames 在 f482/f483 也无行。缺少这两帧的逐槽快照，无法把「少一次翻转」精确落成某一帧的某条路径（§5）。

## 4 为什么卡面「帧内截断」不成立

- F351 每帧 6 次、F3AA 每帧 6 次，f481–f486 无变化；F351 的第 6 次是 `F34F` 落空后的顺序进入，不是条件中断。
- 若真有「第 6 次后停」的截断，f484 应表现为**某个槽完全没有 F3AA/位6 不翻/X 不动**；实测 emu 槽4/5 都动了，且 f485 与 Rust 完全相等（收敛）。
- `F37F=2` 不能当截断：它统计的是「status<3 且 data05 bit1=0」的可见性检查，只有槽 5/4 满足；其余 4 槽仍走 `F3AA`，计数 6。

因此：**停点问题是「结构上只有 6 个槽可跑」，不是「跑到第 6 个被某个条件打断」**。f484 的 10B 不能由该停点解释。

## 5 观测不足与还缺的探针

要把 Rust 侧「少一次翻转 + 多一步移动」落实到帧内路径，还需要：

1. Rust 侧同帧 cputrace（`F345/F351/F37F/F3AA/F3E6` 与 `$0405` 写点），至少 f481–f485；现有 Rust 只有 state 行，缺执行入口。
2. emu 与 Rust 在同一 `--lag-oracle` 开关下的逐槽 `data05` 写日志（`ctwrite 0405/0415/0425/0435/0445/0455`），确认翻转次数。
3. f482/f483 的 state/capture（当前两条 trace 都缺），否则只能从 f481→f484 的总差反推。

在这些证据前，本卡只给出 A 级可观测事实（F351/F3AA 调用数、停点结构、f484 页面差），**不编造「哪一条指令导致 f484 10B」**。

## 6 边界与证据级别

- A：`case-span227rom.cputrace.log` 与 `case-f351-230.cputrace.log` 的 f479–f486 计数；`prg7_engine.lst` 行 10664–10669、10869 附近的 `Xminus16`；f484 的 `F34F`/`C45C` 序列；`/tmp/r228i` f481/f484 敌页字节。
- B：f481→f484 的「emu 3 次世界更新 vs Rust 2 次翻转」是从页差奇偶反推，未逐帧见 Rust 执行入口。
- 观测不足：Rust 侧 f482/f483 无 state、无 cputrace；emu f482/f483 也无 state 行。不要把「采样缺帧」当「世界停跑」。
- 数据源：`case-span227rom`（旧，#227）、`case-f351-230`（本卡，DSH `35801bda…` 与 `5ef10405…` 两版 DSL，产物在 `analysis/traces/`）、`/tmp/r228i`（#228 第七版实现）。

## 7 复跑

```bash
python3 - <<'PY'
import importlib.util
from pathlib import Path
spec=importlib.util.spec_from_file_location('sr','tools/scenario_run.py')
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
m.HARNESS=Path('/tmp/scenario_capture190.lua')   # cputrace 行带 hf/cyc
m.run_scenario('/tmp/probe230.txt')
PY
```

`/tmp/probe230.txt` 的 `ctwindow 460 490` 覆盖 hf460–489（比较帧 475–504），足以看 f481–f486。
