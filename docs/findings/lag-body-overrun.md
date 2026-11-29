# f1860 主循环体 cycle 实测与 `BASE_BODY` 标定（帧对齐更正版）

- 日期：2026-11-29（更正版；原版同日，帧号口径有误，见 §0.1）
- 探针 HEAD：`cf47e5630824a41c06e39f766f12b85dced7f61d`
- 写面：本文件（`docs/findings/lag-body-overrun.md`）；`crates/`、`tools/`、`oracle/` 零改动
- 关联：#177（f1861 停拍形态）、#180（lag 差集）、#183（NMI/队列常数）、#184（相位模型实现）、#186（直接判据：body overrun）

## 0. 结论

| 问题 | 更正后读数 | 级别 |
|---|---|---|
| 帧对齐口径 | cputrace 日志帧 = 比较帧 + 14；f1860 的体在日志 1874 起、日志 1875 被下一次 NMI 收尾 | A |
| **f1860 主循环体实耗** | **25,012 cycles** = 24,671（NMI 前）+ 341（NMI 后） | A |
| f1860 可用体预算 | **24,685 cycles**（帧周期 29,783 − 本帧 NMI 5,098） | A |
| **f1860 是否 body overrun** | **是；超 327 cycles**（沿用 #186 的 frame−nmi 口径）。若用「体起点→下一次 NMI」窗口 24,671，则超 341（同一条 341 是 NMI 后剩余） | A（读数）/ B（因果） |
| f1858–f1862 体实耗 | 23,590 / 23,445 / **25,012** / —（迭代丢失） / 23,314 | A |
| 体分布（30 个可算帧，含 overrun） | min 20,398 / 中位 21,721 / max 25,012 | A |
| 体分布（剔除 overrun 的 29 帧） | min 20,398 / 中位 21,687 / max 23,590 | A |
| `BASE_BODY` 候选（覆盖 f1860 的上界） | **25,012 cycles**，误差带 **[20,398, 25,012]**；这是「观测到的最大体负载」，不是典型基线 | A（读数）/ B（如何用） |
| 与 V1 `18000+4×300=19,200` 的差额 | **+5,812**（对 29 个正常帧中位则 +2,487） | A |
| 「f1860 没有 body overrun」 | **推翻**（原版读错帧号）；见 §0.1 | A |
| 页静止的机制 | 不是离屏门：f1861 整迭代丢失，`UpdateWorld` 未执行；直接判据见 #186 | A |

一句话：**f1860 是 body overrun。** 本帧体从日志 1874 的 `C0D3`=55,781,614 跑到下一次 NMI 的 `C0D9`=55,806,285（24,671 cycles），NMI 之后又跑 341 cycles 才到 `C0C9`=55,810,920，总 25,012；预算 24,685，超 327。未完成的体使 NMI 看到 `$1A=1` 而跳过 PPU 段，下一次迭代的 `UpdateWorld` 因此整段丢失。

### 0.1 历史更正（原版结论作废）

【2026-11-29 更正】本文件原版 §0 写「f1860 体 21,687，预算 24,681，余量 2,994；不是 body overrun」，并把 `BASE_BODY` 候选写为 21,700。该结论基于**错位的帧号**：21,687 是 cputrace 日志帧 1860 的体，按「日志帧 = 比较帧 + 14」对应比较帧 **1846**，不是 f1860。原版同时把 f1860 快照的 `$1A=1` 解释为「采样相位不作判据」，也错——`$1A=1` 正是 NMI 在体未完成时进入、跳过 PPU 段的原因。

本版保留原版结构和探针数据，重算全部逐帧值与候选；原文结论「不是 body overrun」**推翻**，`21,700` 旧候选删除，仅在 §4.2 作为历史值标注。原版文件未删除，本节为原地更正。

## 1. 探针与帧对齐

### 1.1 采样点

探针在 Mesen2 的 CPU 指令边界记 `cpu.cycleCount`。七个地址（均在 bank07）：

| 标记 | 地址 | 语义 |
|---|---|---|
| NMI 入口 | `07:C0D9` | NMI 序言第一条 `php` 的 PC |
| NMI 出口 | `07:C113` | `rti` 的 PC |
| 主循环体起点 | `07:C0D3` | `@exitLoop_waitNMIEnd`，NMI 消费完后从等待环退出 |
| 主循环顶 | `07:C0BC` | `MainLoop` 第一条 `jsr CheckBankSwitch` |
| GoMainRoutine | `07:C114` | 主例程分派 |
| UpdateWorld | `07:CB29` | 世界更新入口 |
| 体结束 | `07:C0C9` | `sta NMIStatus`（把 `$1A` 清 0，随后进入等待环） |

### 1.2 帧对齐与验证

`cputrace` 行里的 `f=` 是 **Mesen 的 `frameCount`**，不是 `tas_replay_diff` 报告里的比较帧。两者差 **+14**：日志帧 1874 的 NMI/体对应比较帧 1860。

验证（全部来自同一份 `case-body185b.cputrace.log`）：

| 日志帧 | C0D9 | C113 | C0D3 | C0C9 | 对应比较帧 |
|---|---:|---:|---:|---:|---:|
| 1873 | 55,746,722 | 55,751,705 | 55,751,717 | 55,775,162 | 1859 |
| 1874 | 55,776,502 | 55,781,600 | 55,781,614 | —（body 未完） | **1860（体起点）** |
| 1875 | 55,806,285 | 55,810,579 | —（迭代丢失） | 55,810,920 | **1860（体收尾）/1861** |
| 1876 | 55,836,065 | 55,841,287 | 55,841,306 | 55,864,620 | 1862 |

- f1860 体 = `(55,806,285 − 55,781,614) + (55,810,920 − 55,810,579)` = `24,671 + 341` = **25,012**。
- 对照 #186 的同一结论：25,012 vs 预算 24,685，超 327；`$1A` 在 1875 的 NMI 入口为非 0，NMI 只跑 4,294 cycles（正常约 5,100）即跳过 PPU 段。
- 独立旁证：`frames.jsonl` 的 f1860 末端快照 `$1A=1`、f1861 起为 0，与「NMI 在体未完成时进入」一致；本版不再把它当无关采样相位。

### 1.3 单帧误差

- 两标记都取自同一条 trace 的 `cpu.cycleCount`，指令边界差是精确值；同一帧每个地址至多 1 次（脚本核对，见 §7）。
- 误差来源是 NMI 内 SoundEngine 的逐帧波动（#183 实测 clean NMI 4,967–5,842），因此预算逐帧用实测 NMI，不用固定 5,100。
- 事件标记的 PC 都是**执行前** PC（与 #172 的写回调「写后 PC」不同）；C0C9 是 `sta $1A` 的 PC，cycle 记在该指令执行前。

## 2. f1858–f1862 逐帧读数（按比较帧）

单位 cycles。`体` 含 NMI 前后两段（若体被 NMI 打断）；`空闲` = 帧周期 − NMI − 体（负数表示超出）。

| 比较帧 | NMI | 体实耗 | 空闲 | 帧周期 | 体预算 | 余量 |
|---|---:|---:|---:|---:|---:|---:|
| 1858 | 5,773 | 23,590 | 416 | 29,779 | 24,006 | 416 |
| 1859 | 4,983 | 23,445 | 1,352 | 29,780 | 24,797 | 1,352 |
| **1860** | **5,098** | **25,012** | **−327** | **29,783** | **24,685** | **−327** |
| 1861 | 4,294 | —（无 `C0D3`/`CB29`） | 25,486 | 29,780 | 25,486 | 迭代丢失 |
| 1862 | 5,222 | 23,314 | 1,244 | 29,780 | 24,558 | 1,244 |

### 2.1 为什么 f1859/f1861 看起来「没超」

- f1859 体 23,445 < 24,797，余量 1,352，正常完成；它的 NMI 只有 4,983（SoundEngine 少做），body 也在 23.4k，属正常波动。
- f1861 的 NMI 只有 4,294（跳过 PPU 段），此时 `$1A` 已为 1，体没有从 `C0D3` 重新进入——该帧的体不是「算出来 0」，而是**整个迭代被丢弃**。因此不能用「f1861 余量最大」证明没 lag。
- 只有 f1860 的体超过预算；f1858 的余量也只有 416，说明该场景逼近边界，个别帧的 NMI 波动就足以翻转。

### 2.2 体分布（全量）

- 30 个可算帧（含 overrun 的 f1860）：min 20,398 / 中位 **21,721** / max **25,012**。
- 剔除 overrun 的 29 帧：min 20,398 / 中位 **21,687** / max 23,590。
- f1860 的 25,012 是全量 max，比正常中位高 3,325，比正常 max 高 1,422。原版「21,687 正好等于中位」是被日志帧号错位放大的巧合。

## 3. 体内部占比

用 `C0D3 → CB29 → C0C9` 两段切；f1860 的 `CB29→C0C9` 已扣除中间的 NMI 4,294。

| 比较帧 | 前置（`C0D3→CB29`） | `UpdateWorld` 及 GameEngine 尾 | 体总 |
|---|---:|---:|---:|
| 1858 | 354 (1.5%) | 23,236 (98.5%) | 23,590 |
| 1859 | 354 (1.5%) | 23,091 (98.5%) | 23,445 |
| **1860** | **372 (1.5%)** | **24,640 (98.5%)** | **25,012** |
| 1861 | — | —（迭代丢失） | — |
| 1862 | 354 (1.5%) | 22,960 (98.5%) | 23,314 |

`UpdateWorld` 内部没有再逐子例程打点（`jsr UpdateAllEnemies / UpdateSamus / …` 各入口会多 20 个 trace 地址）；本卡只细分到「前置 / 世界更新与主例程尾」两段。要按子例程归因需另卡加探针地址。

## 4. `BASE_BODY` 候选

### 4.1 定义

`BASE_BODY` 定义为**与具体敌人/房间无关的每帧主循环固定部分**，包含 `CheckBankSwitch`、`UpdateTimer`、`GoMainRoutine` 分派、`FrameCount` 递增与 `NMIStatus` 写入。本探针的体时长**包含** 4 只活跃 Crawler 与房间结构流，不是空载基线。

### 4.2 候选值与误差带（旧 21,700 删除）

- **候选 `BASE_BODY = 25,012 cycles`**：唯一能覆盖 f1860 实测体负载的上界，误差带 **[20,398, 25,012]**。
- 分布统计（不作为单一常数）：30 帧中位 21,721；29 个正常帧中位 21,687、范围 20,398–23,590。
- **原版候选 21,700 已删除**：它来自日志帧错位的 29 帧中位，既不是 f1860 的真值，也没有覆盖 overrun 上界。此处只在更正记录里保留旧值。
- 若要把「空载」作为严格基线，必须先在**无敌人、无列流**的房间重复同一探针；本卡没有该样本，不填空载数值。

### 4.3 算术修正

- 旧版 §4.3 写「21,687 < 24,681 ⇒ 没超」，其分母/体值都来自错位帧号，作废。
- 更正后：`25,012 > 24,685` ⇒ **超 327**（体起点窗口口径为 341）。
- V1 `total` 对当前场景 = `18,000 + 4×300 = 19,200`；与实测上界 25,012 差 **5,812**。即使把 `BASE_BODY` 直接取 25,012，`25,012 + 4×300 = 26,212` 仍 <29,780——因为 25,012 已经包含敌人工作，再叠加 `enemy_frame_cost` 会双重计费。
- 因此：f1860 的超线不能靠「把 base 提高」在 V1 加和式里复现；#188 必须用**逐帧实测 body**（或一个带方差的 body 模型），不能只换单一 `BASE_BODY` 常数。

## 5. 页静止机制（#186 已给直接判据）

f1860→f1861 的 `$0400-$04FF` 逐字节 0 差（A，captures：`case-body185b_f01860_f1860.ram.hex` vs `..._f01861_f1861.ram.hex`，sha 分别 `5b9337f0…`、`399eb740…`）。

原版 §5 把「`UpdateEnemy_CheckIfVisible 07:F37F` 双返回跳过 `data05` 位 6」列为 B 级候选。**#186 已否证该候选**：

- 日志帧 1874（=比较帧 1860）四个 status 1/2 槽都进 `F37F`；x=`10` 槽走 `F3A5/F3A6` 双 `pla`，`F3A7` 时 `sp=F5→F7`；其余三槽可见、`sp=F5`。门本身正常。
- 日志帧 1875（=比较帧 1861，页静止帧）**零** `F37F/F3AA/F345/CB29` 命中，`UpdateAllEnemies` 未被调用。停拍发生在「整迭代丢失」，不是「敌人被判离屏」。
- 直接判据与原文日志见 `docs/findings/lag-f1860-gate.md`；本卡不再保留离屏门候选。

## 6. 对 lag 模型的影响

- `BASE_BODY` 的可用形式是**上界 25,012**（误差带 20,398–25,012），不是把 18,000 直接改成 25,012 的加和式常数。V1 的 `base + Σ enemy_frame_cost` 会与 25,012 里的敌人成本重复。
- 相位模型里 body 应取**逐帧实测**；本卡给出 f1858–f1862 的逐帧值，作为该场景的校验序列，不作为常数。
- 若 #188 需要单一常数，只能把它标成「上界」并同时加一条方差/超界条件；否则模型会在所有正常帧误报超线。此点必须在 #188 的 findings 里写明。

## 7. 复跑与自查

```bash
# 1) 事件唯一性 + 帧对齐：日志帧 f 对应比较帧 f-14
python3 - <<'PY'
import re,collections
c=collections.Counter(); ev={}
for line in open('analysis/traces/case-body185b.cputrace.log'):
    m=re.search(r'f=(\d+) cyc=(\d+) memop=([0-9A-F]+)',line)
    if not m: continue
    f,a=int(m.group(1)),m.group(3)
    c[(f,a)]+=1; ev.setdefault(f,{})[a]=int(m.group(2))
print('dup',{k:v for k,v in c.items() if v>1})
for cf in range(1858,1863):
    L=cf+14; e=ev[L]; n=ev.get(L+1,{})
    nmi=e['C113']-e['C0D9']
    if 'C0C9' in e and 'C0D3' in e and e['C0C9']>e['C0D3']:
        body=e['C0C9']-e['C0D3']; over=False
    elif 'C0D3' in e and n and all(k in n for k in ('C0D9','C113','C0C9')):
        body=(n['C0D9']-e['C0D3'])+(n['C0C9']-n['C113']); over=True
    else:
        body=None; over=None
    period=(n['C0D9']-e['C0D9']) if n else None
    budget=(period-nmi) if period else None
    print(cf,'log',L,'nmi',nmi,'body',body,'over',over,'period',period,'budget',budget)
PY

# 2) 全量体分布（含 overrun）
python3 - <<'PY'
import re,statistics
ev={}
for line in open('analysis/traces/case-body185b.cputrace.log'):
    m=re.match(r'\[cputrace\] f=(\d+) cyc=(\d+) memop=([0-9A-F]+)',line)
    if m: ev.setdefault(int(m.group(1)),{})[m.group(3)]=int(m.group(2))
bs={}
for f in sorted(ev):
    e=ev[f]
    if 'C0D3' not in e: continue
    if 'C0C9' in e and e['C0C9']>e['C0D3']:
        bs[f]=e['C0C9']-e['C0D3']
    elif f+1 in ev and all(k in ev[f+1] for k in ('C0D9','C113','C0C9')):
        n=ev[f+1]; bs[f]=(n['C0D9']-e['C0D3'])+(n['C0C9']-n['C113'])
vals=list(bs.values()); normal=[v for k,v in bs.items() if k!=1874]
print('all n',len(vals),'min/med/max',min(vals),statistics.median(vals),max(vals))
print('normal n',len(normal),'min/med/max',min(normal),statistics.median(normal),max(normal))
PY

# 3) 页静止
python3 - <<'PY'
from pathlib import Path
def ram(f):
    return bytes.fromhex(''.join(Path(f'analysis/traces/case-body185b_f0{f}_f{f}.ram.hex').read_text().split()))
for a,b in [(1859,1860),(1860,1861),(1861,1862)]:
    x,y=ram(a)[0x400:0x500],ram(b)[0x400:0x500]
    print(a,b,sum(1 for i in range(256) if x[i]!=y[i]))
PY
```

产物：`analysis/traces/case-body185b.{frames.jsonl,cputrace.log,run.json}`；`frames.jsonl` 1900 行 sha256 `bce5295b…`，`cputrace.log` sha256 `90f0152b…`，run.json `frames=1900, wall_s=42.6`。

同目录 `case-body185.cputrace.log`（早一版、6 标记、缺 `C0C9`）不能算体时长；本卡只用 `case-body185b`。

## 8. 边界与未做

- 本卡只改本文件；`crates/` 零改动；探针 DSL 与 patched harness 在 `/tmp`/`analysis/`，按 AGENTS `analysis/` 不入库。
- `UpdateWorld` 内部没有逐例程打点（§3），「哪个子例程占多少」不在本卡。
- 没有「空载 `BASE_BODY`」样本；本卡给的是含 4 只 Crawler 的场景体总上界。
- 本卡不重新论证停拍因果，只更正 #185 的帧读数与候选值；直接判据以 #186 为准。

## 9. 证据分级

| 陈述 | 级别 | 指针 |
|---|---|---|
| 帧对齐 +14、f1860 体 25,012、预算 24,685、超 327 | A | `analysis/traces/case-body185b.cputrace.log` + §7 脚本 1 |
| f1858–f1862 五帧表 | A | 同上 |
| 体分布 30 帧 min/med/max、29 正常帧 | A | §7 脚本 2 |
| `BASE_BODY` 上界 25,012、误差带 20,398–25,012 | A（读数）/ B（如何用） | §2.2、§4.2 |
| 原版「不是 body overrun」被推翻 | A | §0.1、§4.3 |
| f1861 整迭代丢失、离屏门被否证 | A | #186 `docs/findings/lag-f1860-gate.md` |
| V1 单一常数不能复现 f1860 超线 | B | §4.3 算术 |
