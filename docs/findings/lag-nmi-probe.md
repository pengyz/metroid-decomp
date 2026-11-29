# lag 模型常数实测：NMI_FIXED / BYTE_COST / pending 相位

- 任务：#183（tsk_01M8JHXE41MMPWJ3PSBKVR）
- 上游：#181（`docs/spec/lag-phase-model.md`，常数占位）、#180（L 集实测）
- 写面：本文件 + `docs/spec/lag-phase-model.md` 常数回填；`crates/`、`tools/` 零改动
- 结论级别：常数与 pending 语义为 A（直接观测 cycle / RAM）；f1860 的机制归因为 B，且否证了原「队列积压」解释

## 0. 结论

| 常数/事实 | 实测值 | 级别 | 依据 |
|---|---|---|---|
| `NMI_FIXED` | **5100 cycles**（中位；均值 5079.5，IQR 4967–5121） | A | 1699 个「前一帧 queue=0、`$1B=0`、`$1A=0`」帧的 `C0D9`→`C113` cycle 差 |
| `BYTE_COST` | **19 cycles/PPU data byte** | A | `07:C2FD` 循环体相邻迭代差 207/207 全为 19 |
| `PENDING_HEADER` | **187 cycles/次非空 flush** | A | queue33=30 迭代→756 周、queue35=32 迭代→795 周；756−30×19=186，795−32×19=187 |
| pending 相位 | 正常帧 body 在帧末写 `$07A1`、置 `$1B=1`；下一帧 NMI 消费并清 `$07A0/$1B` | A | f484/485/486 的 `$07A0`=33/35/35 与 buffer 原文、NMI 内 30/32 次迭代 |
| f1859→f1860 | **队列未参与**：两帧 queue=0、`$1B=$1C=0`；`$1A` 在 f1860 末=1 | A（读数）/B（归因） | captures 实读；NMI 时长 1859=4983、1860=5098，没有「补写变长」 |
| 原 §5.1「f1860 由上一帧队列非零触发」 | **否证** | A | 同上：queue 恒 0，NMI 未变长 |

`NMI_FIXED` 的尾部：p90=5180、max=7061，来自 SoundEngine 当帧做得多（音乐通道更新），不是测量噪声；模型用它时建议取 5100 为典型值、把 IQR −133/+21（尾部到 +1961）作为 SoundEngine 项的单帧抖动，不要塞进 `BYTE_COST`。

## 1. 探针与方法

### 1.1 cycle 读数

Mesen2 Lua 的 `emu.getState()["cpu.cycleCount"]` 给出 CPU 周期计数。原 `tools/scenario_capture.lua` 的 `cputrace` 只记 PC/寄存器，不记 cycle；本次复制到 `/tmp/scenario_capture183.lua`，在 cputrace 行加 `cyc=%s`（`st["cpu.cycleCount"]`），用 Python 调 `scenario_run.run_scenario` 时把 `s.HARNESS` 指向该副本。主库 `tools/` 未改。

探针点：

- NMI 入口 `07:C0D9`、退出 `07:C113`（`rti` 前；`prg7_engine.asm:233-281`）。
- `CheckVRAMStructBufferWrite` 入口 `07:C2CA`、返回 `07:C2E3`、写循环体 `07:C2FD`（`prg7_engine.asm:1176-1220` 附近）。
- watch：`$1A`(NMIStatus)、`$1B`(PPUDataPending)、`$1C`(PaletteDataPending)、`$07A0`(VRAMStructBufferIndex)、`$07A0-$07EF`(buffer)、`$2D`(Timer1)、`$1D/$1E`(GameMode/MainRoutine)、`$29`(TimerDelay)。

三份 DSL：

- `/tmp/probe183.txt`（sha256 `658150f6…`）：1900 帧，NMI 入口/出口 + 5 个 capture（1858–1862），用于 f1860 判定。
- `/tmp/probe183full.txt`（sha256 `a4e803fc…`）：1900 帧，只 trace NMI 入口/出口，用于 1699 帧统计。**实测与 probe183 是同一份产物**：两者 `frames.jsonl` sha 均为 `866d4b19…`、`run.json` 的 `frames` 均为 1900；`full` 只是同一 run 的别名，不是另跑的 3800 帧。
- `/tmp/probe183loop.txt`（sha256 `edc4734d…`）：1900 帧，trace `C2CA/C2E3/C2FD/C315`，`ctwindow 470 505`，用于 VRAM flush 的周期与迭代数。

### 1.2 日志帧号与 trace 帧号错位

`cputrace` 日志里的 `f=` 不是 `.frames.jsonl` 的 `f`。两个独立证据定出偏移 **14**：

1. 迭代数锚：queue33（header 3 + RLE count 30）在 NMI 里跑 30 次 `C2FD`；queue35（header 3 + 32 data）跑 32 次。loop 日志里 `f=499` 30 次、`f=500` 32 次，而 trace 中 queue33 的帧末是 f484、queue35 是 f485 ⇒ 日志 499 对应 trace 485（NMI 在 485 开头消费 484 的队列）。
2. 相关锚：`duration[f]` 对 `trace[f-d-1].$07A0` 求相关，d=14 时「queue33 且 `$1B=1`」组均值 5858.3（n=165），d=15 掉到 5139。⇒ 日志 f 对应 trace 帧 `f−14`。

本文件所有「NMI 时长@f」都按这个偏移换算到 trace 帧号。

## 2. `NMI_FIXED`

取「前一帧 `$07A0=0` 且 `$1B=0` 且 `$1A=0`」的 1699 帧（无队列、无跳过标记）：

```
n=1699  mean=5079.5  median=5099  p10=4966  p25=4967
        p75=5121     p90=5180   min=4535  max=7061
众数：4967(182) 4966(163) 5100(82) 5099(78) 4952(65) 5113(56)
```

`NMI_FIXED = 5100`（典型值，取整）。误差：IQR −133/+21；p90 尾部 +81，极值 +1961 来自 SoundEngine 单帧多做一个通道更新。复算式：

```python
# duration = cyc(C113) - cyc(C0D9)
# 过滤 trace[f-14-1] 的 07a0==0 and 001b==0 and 001a==0
```

## 3. `BYTE_COST` 与 `PENDING_HEADER`

### 3.1 循环体

`VRAMStructWrite` 的写循环（`07:C2FD`）：

```asm
    bcs @done
    iny
    lda (Temp00),y
    sta PPUDATA
    dex
    bne @loop
```

实测相邻两次 `C2FD` 的 cycle 差 **全部等于 19**（207/207 次，29–32 次/帧）。其中 `sta PPUDATA` 的 CPU 周期加 PPU 写停顿构成 19；不同 queue 内容不改变它。

### 3.2 每次 flush 的固定头

`CheckVRAMStructBufferWrite` 从 `C2CA` 到 `C2E3` 的总周（含 3 字节结构头、指针加法、循环收尾）：

| 队列长度 | `C2FD` 迭代 | C2CA→C2E3 | 固定头（总−19×迭代） |
|---|---|---|---|
| 33（RLE 30 data） | 30 | 756 | **186** |
| 35（32 data） | 32 | 795 | **187** |

⇒ 每字节 19，另加每次非空 flush 固定 **187**（两次差 1 是收尾路径差，取 187 偏保守）。模型公式改为：

```text
nmi_cycles = NMI_FIXED
           + (pending_bytes > 0 ? PENDING_HEADER : 0)
           + pending_bytes * BYTE_COST
```

单常数近似：queue33 等效 24.6 cycles/byte、queue79 等效 21.4，跨度大，不建议压成一个常数。

## 4. pending 相位实证

三帧连续 capture（`analysis/traces/case-lagnmi-loop_f00484_f484.ram.hex` 等）：

| 帧 | `$1A` | `$1B` | `$1C` | `$07A0` | `$07A1` 起 buffer 原文（前 16 B） |
|---|---|---|---|---|---|
| 484 | 0 | 1 | 0 | 33 | `2C 1F 9E 09 …`（addr `$2C1F`，control `$9E`=RLE，count 30，data `09`；后续字节为旧缓冲残留，不进本次 flush） |
| 485 | 0 | 1 | 0 | 35 | `2F C0 20 55 55 55 55 …`（addr `$2FC0`，control `$20`=非 RLE，count 32，32×data `55`） |
| 486 | 0 | 1 | 0 | 35 | `2F E0 20 FF …` |

对应 NMI：

- f484 末排入 `$07A0=33`（逻辑 3 字节头 + 30 个 VRAM 字节，RLE 只需 1 个 data 字节 `09`；`$07A0` 计逻辑字节，不表示 buffer 里存了 33 字节）→ 下一帧 NMI（f485 开头）跑 30 次 `C2FD`，耗时 756；
- f485 末排入 35 字节 → f486 开头 NMI 跑 32 次，耗时 795；
- f486 末仍 35 字节 → f487 继续消费。

⇒ 直接观测到「本帧 body 新写 → 下帧 NMI 补写」，且 `$07A0/$1B` 在 NMI 完成后被清（f487 两值都 0）。这不是只在掉帧帧出现的状态：`$1B=1` 在 f484–f486 连续三帧都在。

## 5. f1859 / f1860：原解释被否证

captures（`case-lagnmi-probe_f01858…62`）：

| 帧 | `$1A` | `$1B` | `$1C` | `$07A0` | Main | Timer1 | TimerDelay |
|---|---|---|---|---|---|---|---|
| 1858 | 0 | 0 | 0 | 0 | 3 | 37 | 1 |
| 1859 | 0 | 0 | 0 | 0 | 3 | 38 | 0 |
| 1860 | **1** | 0 | 0 | 0 | 3 | 38 | 9 |
| 1861 | 0 | 0 | 0 | 0 | 3 | 39 | 9 |
| 1862 | 0 | 0 | 0 | 0 | 3 | 40 | 8 |

NMI 时长（按 §1.2 偏移换算）：f1859=4983、f1860=5098、f1861=4294、f1862=5222；clean 基线 5100。

判读：

1. **队列没有参与**：f1859 与 f1860 的 `$1B/$1C/$07A0` 全 0，f1860 的 NMI 也没有比 f1859 长（5098 vs 4983，落在 SoundEngine 抖动内）。所以 #181 §5.1 的「上一帧/本帧队列非零导致 f1860 NMI 变长」**不成立**。
2. `$1A` 在 f1860 末变 1，说明主循环在该帧没有跑回 `@loop_waitNMIEnd` 的清旗点；下一 NMI（f1861 开头）会看到 1 并跳过整段 PPU 写。这与 #180 的 L 形态（世界页整页不动、引擎状态继续前进）一致。
3. 因此 f1860 停拍的候选不是 M1 的队列积压，而是 **body overrun**：`GoMainRoutine` 本帧体部越过 VBlank 边界，主循环没能在下一 NMI 前清 `$1A`。`BASE_BODY` 是否被低估，需要 NMI/主循环分段的体部 cycle 探针（#183 的写面不含 body；已留给实现卡/后续卡）。

级别：`$1A/$1B/$1C/$07A0` 读数是 A；「body overrun 是 f1860 的原因」是 B（没有直接量到体部超时点）。

## 6. 对规格的影响

- §3.2 常数：`NMI_FIXED=5100`、`BYTE_COST=19`、`PENDING_HEADER=187`，公式加 header 项。
- §4 第 1 步：NMI 相关三常数已完成；`BASE_BODY`/`COLUMN` 仍未实测，不得用本次数字冒充。
- §5.1：f1860 行从「队列非零（B）」改为「M1 队列解释否证；替代 body overrun（B）」；f1861 的 L 不能再用「消费 pending」解释。
- §8：删除「常数未实测」；写明 f1860 否证与剩余缺口。
- 对 R1 的影响：`NMI_FIXED + 187 + 19×pending` 在 pending 满 79 时约 6.8k，仍远小于 29780；M1 单独不能把 total 推过线，R1 的担忧成立。模型必须有可信的 `BASE_BODY`（或 M3/M4），否则相位项只是修正量、不是判据。

## 7. 边界

- NMI 入口瞬间的 `$1A` 没有直接观测，只有 endFrame 值；「NMI 在 f1861 跳过 PPU 段」是由 endFrame f1860=1 推得（B）。
- `NMI_FIXED` 包含 SoundEngine，后者每帧可变；5100 是典型值，不声称每帧恒定。
- 只测了同一份 1900 帧产物与一个房间段（f470–505、f1858–1862）；没有覆盖 79 字节满队列，queue79 的 header/循环行为按线性外推（B）。
- 不改 `FRAME_CYCLES`、不改 `account_iteration_work`、不改 emu 采样或判等。

## 8. 复跑

探针（需本机 Mesen2 与影片）：

```bash
python3 - <<'EOF'
import sys, pathlib
sys.path.insert(0, 'tools')
import scenario_run
for name in ['probe183', 'probe183full', 'probe183loop']:
    s = scenario_run.load_plan(pathlib.Path(f'/tmp/{name}.txt'))
    s.HARNESS = '/tmp/scenario_capture183.lua'
    scenario_run.run_scenario(s)
EOF
```

统计：

```bash
python3 - <<'EOF'
import json, statistics as st
dur={};cur={}
for l in open('analysis/traces/case-lagnmi-full.cputrace.log'):
    d=dict(x.split('=') for x in l.split()[1:]); f=int(d['f']); c=int(d['cyc'])
    if d['memop']=='C0D9': cur[f]=c
    elif d['memop']=='C113' and f in cur: dur[f]=c-cur[f]
rows={r['f']:r['w'] for r in map(json.loads,open('analysis/traces/case-lagnmi-full.frames.jsonl'))}
clean=[v for f,v in dur.items() if (f-15) in rows and rows[f-15]['07a0']==0 and rows[f-15]['001b']==0 and rows[f-15]['001a']==0]
print(len(clean), st.mean(clean), st.median(clean), min(clean), max(clean))
EOF
```

> 偏移说明：脚本里 `rows[f-15]` 不是旧口径。§1.2 定出「日志 f ↔ trace 帧 L=f-14」，而 NMI@L 消费的是 **L−1=f-15** 的帧末队列；所以 `f-15` 正是本文件 `f-14` 口径下的前一帧索引。

LOOP 周期复算（验证 19 / 186 / 187）：

```python
from collections import defaultdict
rows=[]
for l in open('analysis/traces/case-lagnmi-loop.cputrace.log'):
    d=dict(x.split('=') for x in l.split()[1:])
    rows.append((int(d['f']), int(d['cyc']), d['memop']))
by=defaultdict(list)
for f,c,m in rows: by[f].append((c,m))
deltas=[]; spans=[]
for f,seq in by.items():
    fd=[c for c,m in seq if m=='C2FD']
    ca=[c for c,m in seq if m=='C2CA']
    e3=[c for c,m in seq if m=='C2E3']
    deltas += [b-a for a,b in zip(fd,fd[1:])]
    if fd: spans.append((f, len(fd), e3[0]-ca[0]))
print('deltas', len(deltas), sorted(set(deltas)))   # 207 [19]
print(spans)  # (499,30,756) (500,32,795) …
```

实跑输出：`deltas 207 [19]`；`(499,30,756)`、`(500,32,795)`、`(501,32,795)`、`(504,30,756)`、`(509,30,756)`、`(515,30,756)`、`(520,30,756)`。

产物清单：

- `analysis/traces/case-lagnmi-probe.frames.jsonl`（sha256 `866d4b19…`，1900 行）
- `analysis/traces/case-lagnmi-full.frames.jsonl`（同 sha `866d4b19…`，1900 行；与 `case-lagnmi-probe.frames.jsonl` 是同一份产物，仅文件名不同）
- `analysis/traces/case-lagnmi-full.cputrace.log`（sha256 `4d20941c…`）
- `analysis/traces/case-lagnmi-loop.cputrace.log`（sha256 `31babb31…`）
- captures：`analysis/traces/case-lagnmi-probe_f01858..62_*.ram.hex`、`case-lagnmi-loop_f00484..486_*.ram.hex`

## 9. 证据分级

| 主张 | 级别 | 证据 |
|---|---|---|
| `NMI_FIXED≈5100` | A | 1699 帧 cycle 差；分布见 §2 |
| `BYTE_COST=19` | A | `C2FD` 相邻迭代 207/207 |
| `PENDING_HEADER=187` | A | queue33/35 两样本的总周扣除循环体 |
| body 新写→下帧 NMI 补写 | A | f484–486 buffer 原文 + NMI 迭代数/时长 |
| f1860 队列解释不成立 | A | queue/`$1B` 全 0，NMI 未变长 |
| f1860 是 body overrun | B | endFrame `$1A=1`，无体部 cycle 直测 |
| queue79 的固定头仍 187 | B | 线性外推，未采到满队列样本 |
