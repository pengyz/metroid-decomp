# f1860 停拍直接判据：离屏门 `07:F37F` / 双返回路径打点

> 证据级别：A=实测指令迹/ROM 字节；B=由 A 推出的机制；C=假设。
> 本卡只写本文件；`crates/` 零改动。

## 0. 结论

| 问题 | 结论 | 级别 |
|---|---|---|
| 离屏门（`07:F37F` 双返回）是否导致 f1860 停拍 | **否。** 停拍帧里 `UpdateAllEnemies` 根本没有被调用（`F345`/`F37F`/`F3AA` 零命中），不存在「敌人被判离屏而跳过」的分支 | A |
| 门在相邻帧做了什么 | 前一帧（比较帧 1860，cputrace 帧 1874）4 个 status 1/2 槽正常进门：3 个可见走 `F3A7`（`sp=F5`），1 个（槽 x=$10）不可见走 `F3A5/F3A6` 双 `pla`（`F3A7` 时 `sp=F7`） | A |
| f1860 真正发生了什么 | 前一帧主循环体超时：`07:C0D3`（1874）到下一次 NMI `07:C0D9`（1875）已用 24,671 cycles，NMI 后又跑 341 cycles 才到 `07:C0C9`；实耗 **25,012** vs 到下一次 NMI 的可用窗 **24,671**，**超 341 cycles** | A（读数）/ B（因果） |
| 后果 | NMI 在 1875 看到 `NMIStatus($1A)=1`，跳过 PPU/手柄段；主循环体结束后停在等待环，直到 NMI 1876 才再进 `C0D3` ⇒ 比较帧 1861 没有世界更新，页面静止 | A（取指迹）/ B（机制） |
| #185 的 `f1860=21,687` | **口径需更正**：21,687 是 cputrace 帧 1860 的 body，而 cputrace 帧 = 比较帧 +14 ⇒ 它对应比较帧 **1846**，不是 f1860。f1860 的真实 body 是跨 1874/1875 的 25,012 | A |

一句话：**停拍不是离屏门，是上一帧主循环体超时 341 cycles 引发的整迭代丢失。** 离屏门只在停拍前一帧正常工作；停拍帧连敌人更新入口都没进。

## 1. 打点与帧对齐

### 1.1 探针

DSL `/tmp/probe186gate.txt`（1900 帧、`movies/lordtom-metroid-100p.inputlog`）：

```
cputrace F37F   ; UpdateEnemy_CheckIfVisible 入口
cputrace F3A5   ; 不可见路径第一个 pla
cputrace F3A6   ; 不可见路径第二个 pla
cputrace F3A7   ; @exit（两条路径都会到）
cputrace F3AA   ; UpdateEnemy_UpdateEnData05Bit6
ctwindow 1855 1865
```

产物：`analysis/traces/case-f1860gate.{cputrace.log,frames.jsonl,run.json}`；另跑 `case-f1860gate2`（`CB29/F345/D4BF/CC0D/95C3/D7B3/D9D4/FDE3` 子例程入口）与已有的 `case-body185b.cputrace.log`（含 cycleCount）。

### 1.2 cputrace 帧号 = 比较帧 +14

这不是本卡新发现的偏移，而是 #183 已定的口径（日志帧 f 对应 trace 帧 f−14）。本探针再次独立验证：

- capture f1860 的 `$1A=1`、f1861 的 `$1A=0`；
- cputrace 帧 1875 只有 `C0D9/C113/C0C9`，其中 `C0C9` 在 55,810,920 就执行（把 `$1A` 清零）；
- 若 1875 对应 f1860，则 f1860 末尾应为 0，与实测 1 矛盾；只有 1874=f1860、1875=f1861 才一致。

下文凡「比较帧」用 f，「cputrace 帧」直接用数字并注明。

### 1.3 ROM 原字节

| 地址 | 字节 | 语义 |
|---|---|---|
| `07:F37F` | `BD 05 04 29 02 D0 21` | `lda data05,x / and #2 / bne @exit`；bit1 置位表示「已强制可见」 |
| `07:F3A5` | `68` | 第一个 `pla`（不可见路径） |
| `07:F3A6` | `68` | 第二个 `pla`（双返回） |
| `07:F3A7` | `A6 4B 60` | `ldx PageIndex / rts`；**两条路径都到这里** |
| `07:F3AA` | `BD 05 04` | 每槽每帧翻 `data05` bit6（30FPS 门） |

## 2. 门在停拍前一帧的行为（cputrace 1874 = 比较帧 1860）

原始日志（节选，`analysis/traces/case-f1860gate.cputrace.log`）：

```
f=1874 F3AA x=50 sp=F5
f=1874 F3AA x=40 sp=F5
f=1874 F37F x=30 sp=F5
f=1874 F3A7 x=30 sp=F5      <- 可见
f=1874 F3AA x=30 sp=F5
f=1874 F37F x=20 sp=F5
f=1874 F3A7 x=20 sp=F5      <- 可见
f=1874 F3AA x=20 sp=F5
f=1874 F37F x=10 sp=F5
f=1874 F3A5 x=00 sp=F5      <- 不可见，第一 pla
f=1874 F3A6 x=00 sp=F6      <- 第二 pla
f=1874 F3A7 x=00 sp=F7      <- 双返回后到 @exit
f=1874 F37F x=00 sp=F7
f=1874 F3A7 x=00 sp=F5      <- 可见
f=1874 F3AA x=00 sp=F5
```

判读：

- 6 个槽都进了 `UpdateAllEnemies`；其中 x=`30/20/10/00` 四个是 status 1/2，进入可见性检查。
- x=`10`（槽1，地址 `$0410`）在 `IsObjectVisible` 后 `txa` 得 0 ⇒ 走 `F3A5/F3A6` 双 `pla`，`F3A7` 时 `sp` 从 `F5` 升到 `F7`。
- 其余三个可见，`F3A7` 时 `sp=F5`。
- 这证明本探针能逐槽区分「可见 `F3A7`」与「不可见双返回」，判据可用。

## 3. 停拍帧没有任何门调用（cputrace 1875 = 比较帧 1861）

`grep 'f=1875' analysis/traces/case-f1860gate.cputrace.log` **零行**；`case-f1860gate2` 里 1875 也没有 `CB29/F345/D4BF/CC0D/95C3/D7B3/D9D4/FDE3` 任一入口。

同一帧 `case-body185b.cputrace.log` 只有：

```
f=1875 C0D9 55,806,285   ; NMI 入口
f=1875 C113 55,810,579   ; NMI 出口（4,294 cycles，比 clean 5,100 短）
f=1875 C0C9 55,810,920   ; 上一帧主循环体收尾，清 $1A
```

⇒ 停拍帧 1861 **没有执行 `UpdateWorld`**，因此「离屏门把敌人跳过」不成立：门是 `UpdateAllEnemies` 内部的分支，入口都没进，谈不上跳过。

## 4. 真正的机制：上一帧体超时 341 cycles

用 `case-body185b.cputrace.log` 的 cycleCount：

```
1874 C0D9  55,776,502   NMI 入口
1874 C113  55,781,600   NMI 出口（5,098）
1874 C0D3  55,781,614   主循环体起点
1874 CB29  55,781,986   进 UpdateWorld（仅 +372）
1875 C0D9  55,806,285   下一次 NMI 入口
1875 C113  55,810,579   NMI 出口（4,294，PPU 段被跳过）
1875 C0C9  55,810,920   主循环体收尾（+341）
1876 C0D3  55,841,306   下一次主循环体起点（+30,386）
```

计算：

- NMI 1874 到 NMI 1875 的帧周期 = 29,783 cycles。
- 体起点到下一次 NMI 的实际窗口 = `55,806,285` − `55,781,614` = **24,671**。
- 实际体 = (下一 NMI − 体起点) + (体收尾 − 本帧 NMI 出口) = 24,671 + 341 = **25,012**。
- 超时 = 25,012 − 24,671 = **341 cycles**（即 NMI 之后才做完的那 341）。
- 若沿用 #185 的 `frame−nmi=29,783−5,098=24,685` 口径，则数到 327；差 14 是 NMI 出口到体起点（`C113`→`C0D3`）的固定间隔，不是体工作。本文以「体起点到下一次 NMI」为准，记 341。

后果链条（B）：

1. `$1A` 在 NMI 1875 到来时仍为 1（体未收尾），NMI 走 `lda NMIStatus / bne @endIf_A`，跳过 PPU/手柄，只跑 SoundEngine/UpdateAge，仍把 `$1A` 写 1。
2. 体在 55,810,920 执行 `sta $1A` 清零，然后进等待环；此时 NMI 已过，必须等 1876 的 NMI 才能退出等待环。
3. 因此比较帧 1861 的 `GoMainRoutine`/`UpdateWorld` 整段被跳过，`$2D` 仍由 NMI 的 `UpdateTimer` 前进（trace 里 f1861 `$2D=39`），但敌人页与瓦片区不动。

这解释了 #185 观测到的「页面静止、引擎仍在走」，也解释了为什么门候选在 B 级一直挂着：**它从来没有在停拍帧执行过**。

## 5. 对 #185 的口径更正

#185 的表把 cputrace 帧 1858–1862 当成比较帧 f1858–f1862，得到 f1860 body=21,687、余量2,994。实际 cputrace 帧 = 比较帧 +14：

- 21,687 是 cputrace 1860 的 body，对应比较帧 **1846**；
- 真正的 f1860（cputrace 1874/1875）体是 **25,012**，到下一次 NMI 的窗口 24,671，超 **341**；
- 「f1860 不是 body overrun」的结论因此**不成立**，应为「f1860 体超时 341 cycles（沿用 frame−nmi 口径为 327）」。

建议另开小卡更正 #185 的文档与 `analysis` 读数；本卡不修改已验收文件（写作范围只允许本文件）。#186 的直接判据以本文件为准。

## 6. 可执行判据

伪代码（实现侧可用于判断「这一帧是否会丢世界更新」）：

```
nmi_budget = frame_cycles(29780) - nmi_cycles
body = (nmi_entry_cycle(next) - body_start_cycle(prev))   // 跨 NMI 的部分
     + (body_end_cycle - nmi_exit_cycle(next))
if body > nmi_budget:
    NMIStatus=1 at next NMI -> skip PPU
    next iteration starts only after following NMI -> UpdateWorld lost
```

可证伪预测：

- 若在 f1860 的 NMI 1875 入口观察到 `$1A=0`，则「体超时」判据被否证；
- 若 f1860 的体实耗 ≤24,671，则 341 cycles 计算有误；
- 若把体窗口增加 ≥341（例如把 `$1A` 清零提前），f1861 应恢复 `UpdateWorld`，页面不再静止。

## 7. 下一探针

体在 `CB29` 后跑了 24,671 cycles 才被 NMI 打断，且 `F345/D4BF/CC0D/95C3/D7B3/D9D4/FDE3` 全部进入过。下一卡应在 `CB6A`（清 sprite 尾环）、`C92A`（GameEngine rts）、`E1F1`（ScrollDoor）等处打点，定位超时发生在 `UpdateWorld` 内哪一段；本卡不扩写面。

## 8. 边界

- 只用 `analysis/traces/case-f1860gate*` 与已有的 `case-body185b`；未重跑整片。
- `$1A` 的 NMI 入口瞬时值没有直接打点（只有帧末快照与 NMI 出口时长），因此「NMI 跳过 PPU」由 NMI 代码 + 4,294 cycles 短时长 + `$1A=1` 共同判定（A 读数/B 因果）。
- 门在 1874 的可见性判定用 `F3A5/F3A6` 与 `sp` 位移直接证明；`IsObjectVisible` 内部未逐步打点。
