# 换区帧会计：电梯到达迭代只烧 3 帧（`FrameCount` 相位纠偏）

结论：`ElevatorD8BF ; 07:D8BF`（换区核心）所在的那一次 `MainLoop` 迭代，
真实等待是 **3 帧**（`ScreenNmiOff` 1 + `WaitNMipPass_` 1 + `ScreenOn` 1），
实测与 asm 两侧一致。旧 Rust 模型把电梯侧再烧 2 帧（两处 `iter_wait`）叠在
`init_bank2` 已挂的 3 门之上 ⇒ 一次换区多烧 2 帧，`FrameCount($2D)` 从此落后 2，
凡是「每帧按 `FrameCount` 取模/移位做门」的敌人（Crawler、Swooper 族）全部错相位。

> 【2026-12-14 更正】本段「再烧 2 帧」是测量当时的模型；落地实现 `13f6f8b9` 删的是 **3 处**
> `iter_wait`，而 ROM 换区核只有 **2 处** `WaitNMipass_`（`$D8FA` + `ScreenOn` 内 `$C43F`；
> `$D906` 是 `CopyAreaPointers`）⇒ 「删 2 对齐 ROM / 删 3 多吞一帧」的互斥与裁决读数见 §4.1。
> 本段结论在读数出来前不得单独作为基线依据。

## 1. 症状与起点（room 38，tough Crawler）

Norfair room 38 的 `f120` 采集点：两腿 `Ens`/`EnsExtra` 只差 2 px（emu `y=0x86` vs Rust `0x88`，
`EnsExtra+13 jumpDsplcmnt` 0xD2 vs 0xD0），`f60` 却逐字节相同。
60 帧内 emu 下移 44 px、Rust 46 px ⇒ 同为 6/8 帧节拍，但**节拍相位**不同。

机制锚（A 级）：`ShouldCrawlerMove ; 07:F852`，Rust 侧
`crates/legacy-core/src/enemy/crawler.rs::crawler_move_gate(x, fc)`：

```
((x>>3) + ((x>>2)&1) + fc) >> 1 & 0x03      // gate==0 ⇒ 本帧不移动
```

`fc` 差 2 ⇒ `(…+fc)>>1` 相位差 1 ⇒ 60 帧窗内移动帧数差 1–2，与实测 2 px 吻合。

## 2. `FrameCount` 偏移落在换区窗（机械定位）

探针 `watch 002D FrameCount` + 每 40 帧采集（`case-fcprobe`）：
`f320…f1200` 差恒 0，**`f1240` 起恒 2**。逐帧带（capture 1198–1215）看得更清楚
（**该 capture 的原始产物未入库，本表为历史读数，不可从当前仓复算**；可复算的 seam 读数见 §4.2）：

| 帧 | emu FC | rust FC |
|---|---|---|
| 1204 | 164 | 164 |
| 1206 | 166 | 165 |
| 1207 | 166 | 166 |
| 1208 | 166 | 167 |
| 1209 | 167 | 169 |
| 1215+ | — | 恒差 2 |

emu 在 `f1206/1207/1208` 冻结 3 帧后 `f1209` 继续；同一窗口 `InArea=0x11` 两侧一致、
`MainRoutine` 恒 3、`RoomNumber` 恒 `FF`。

emu 的 `FrameCount` 冻结窗全集（1720 帧用例，产物同样未入库）：`f2`、`f4-6`、`f311-313`、`f352-358`、
`f1206-1208`（=本次换区）、`f1601-1602`（=载房尾段）。前四组在标题/入场段。

## 3. asm 事实（A 级）

- `MainLoop` 迭代序：`CheckBankSwitch($C4DE)` → `UpdateTimer($C266)` →
  `GoMainRoutine($C114)` → **`inc FrameCount`（`07:C0C5`）** → `sta NMIStatus(0)` →
  自旋等 NMI → `RandomNumbers`。⇒ 迭代体内的每次等待都发生在 `inc FrameCount` **之前**，
  故一次换区在 FC 上表现为「冻结若干帧 + 尾 inc 一次」。
- `WaitNMIPass ; 07:C42C` / `WaitNMIPass_ ; 07:C43F`：`jsr ClearNMIStat`（`$1A←0`）
  后自旋等 `NMIStatus != 0` ⇒ 最多消耗 1 帧。
- `ScreenOff ; 07:C439` / `ScreenOn ; 07:C447` → `WriteAndWait ; 07:C43D`：同样 1 帧等待。
- `ScreenNmiOff ; 07:C45D` = `WriteAndWait` 后清 `PPUCTRL` NMI 位（1 帧）；`NMIOn ; 07:C487`
  只等 vblank 收尾再开 NMI（不整帧）。
- `ElevatorD8BF`（`prg7_engine.asm:5005-5056`）：`jsr IsEngineRunning`（内联
  `SwitchBank`→`CheckBankSwitch`→`GoBankInit`→`InitBankN`，同迭代完成）→ `PaletteToggle`
  → `sta PaletteDataPending` → **`jsr WaitNMIPass_`（:5030）** → `SelectSamusPalette`/
  `StartMusic` → **`jsr ScreenOn`（:5036）** → `CopyAreaPointers`/`DestroyEnemies`/淡入。
- `init_bank2 ; 07:C583`：`GameMode←0` / `jsr ScreenNmiOff`（1 帧）/ `jsr InitNorfairGFX`
  （纯 CPU 装载）/ `jmp NMIOn`。

⇒ 换区迭代总等待 = 1（ScreenNmiOff）+ 1（WaitNMIPass_）+ 1（ScreenOn）= **3**，
与 emu 实测冻结 3 帧逐帧对齐。

## 4. 两个对照假设（实验判决）

| 假设 | 改动 | 结果 |
|---|---|---|
| A | `init_bank2` 的 `iter_bogged(2)` → `0` | FC 对齐、room38 34/34 全 0px；但 `case-password-justin` 的 `f1197 last-dark` 由 match 变 **11431 px** ⇒ **否决** |
| B（采用） | 保留 `init_bank2` 的 3 门，删电梯到达的 2 处 `iter_wait` | FC 对齐（仅 1206-1208 有 −1 帧窗内相位）、room38 **34/34**、`case-password-justin` **12/14**（唯一失配=f700=23/f1100=42，即既有 `oracle-present-pipeline-lag` 挂账两格）、矩阵 **166/172 与基线逐格一致** |

### 4.1 「删 2」与 `13f6f8b9`「删 3」的互斥（2026-12-14 挂账，未决）

> 【2026-12-14 更正-挂账】R13 对抗复核（[`docs/rounds/r13-fix-correctness-review.md`](../rounds/r13-fix-correctness-review.md) §2）
> 指出：上表假设 B 的读数来自「删电梯 **2 处** `iter_wait`」，而实际落地的 `13f6f8b9` 删的是 **3 处**；
> 后者使 `FrameCount` 自换区 seam 起**永久 −1**。两份测量至少一份过期或错，此处只记录互斥，不下结论。
>
> 【2026-12-14 更正-实测】R15 直测（§4.2）显示**符号相反**：HEAD（保留 3 门 + 删 3 处）在
> `case-password-justin` seam 上使 `FrameCount` 由「rust=emu+14」走到「rust=emu+20」，
> 即 rust **领先 6**，不是落后 1。上面「永久 −1」的表述撤回。

事实（A 级，本轮独立复核）：换区核 `ElevatorD8BF` 的 `$D8F6-$D90C` =
`LDA #1; STA $1C; jsr $C43F; jsr $CB73; jsr $D92C; jsr $C447; jsr $C8B0; jsr $C8BB; …`
⇒ **核内 `WaitNMIPass_` 只有 2 处**（`$D8FA` 显式 + `ScreenOn($C447)` 体内 `$C43F`）；
`$D906 = 20 B0 C8` 是 `jsr $C8B0 = CopyAreaPointers`（`A2 0D / BD 9A 95 / 95 3B / CA / 10 F8 / 60`，14 字节指针表拷贝，**无等待**）。
因此「删 2」与 ROM 的等待数对齐；若实现删 3 处，则相对 ROM **多吞 1 帧**（这是从等待数推出的假设，不是直测）。（电梯径的）复核观测到 FC 永久 −1（R13 §2，A 级：oracle 1205 vs rust 1210），与此同向；同向不等于已证，需下方读数确认。

裁决所需读数（具体待执行，本文件不预判）：对 `case-elev-norfair-transition` 在 FCEUX 腿逐帧取
`FrameCount`/`$1C` 与 status 时序，分别跑「保留 3 门 + 删 2 处」与当前 HEAD（保留 3 门 + 删 3 处），
看 FC 差异是否只在 seam 之后恒 −1、以及 `case-password-justin` 的 12/14 是否复现。在此之前
本文件的「删 2 ⇒ FC 对齐」与 `13f6f8b9` 的 commit message 都不能单独作为基线依据。

为什么 A 会翻车：`cases/case-password-justin.txt:4,:33` 注明该场景**游戏内 spawn 在
Norfair**（`watch 0074 InArea`，`InArea=0x11`）⇒ 密码进场同样走 `init_bank2`，
它的暗窗 `f1191–f1197`（7 帧黑）正是靠这 2 门拟合出来的宽度。删掉后 rust 提前 2 帧点亮。

⇒ 两个场景共用 `init_bank2`，但**只有电梯径**能承受减 2：电梯径里 `ScreenNmiOff` 的等待
与紧随其后的 `WaitNMIPass_`/`ScreenOn` 落在同一迭代的连续 NMI 窗口内，
门队列与实际等待不是 1:1；而密码进场径的等待是分开的迭代预算。
### 4.2 直测读数（2026-12-14，HEAD=`f1293451`）

方法（两腿都已有 `$2D` 观测面，无需改游戏代码）：emu 侧用 `shots_fceux/gen4/case-password-justin.ram.txt`
（逐帧 `f addr val` 三列，该用例本就 `watch 002D`）；rust 侧用同一用例的调度表跑 `rust_screenshot --state-out`，
再逐帧取 `zp[0x2D]`：

```
# 生成 /tmp/pw.sched（l4_diff_run.schedule_text，与 emu 侧同源展开）
import sys, pathlib; sys.path.insert(0, 'tools')
import scenario_run, l4_diff_run as L
plan = scenario_run.parse_scenario(pathlib.Path('cases/case-password-justin.txt'))
caps = [(c['frame'], c['tag']) for c in plan.get('captures') or []]
pathlib.Path('/tmp/pw.sched').write_text(
    L.schedule_text(plan['name'], plan['frames'], scenario_run.expand_schedule(plan),
                    caps, plan.get('snapshot'), plan.get('fixtures') or [], plan.get('joy2') or []),
    encoding='utf-8', newline='\n')

cargo run -q -p game-oracle --bin rust_screenshot -- \
  --schedule /tmp/pw.sched --out /tmp/pwshots --state-out /tmp/pw.rust.jsonl
```

读数（`FrameCount = $2D`，`diff = rust − emu`）：

| f | emu | rust | diff |
|---|---|---|---|
| 1184 | 135 | 149 | +14 |
| 1186 | 137 | 151 | +14 |
| 1188 | 138 | 153 | +15 |
| 1192 | 138 | 154 | +16 |
| 1198 | 139 | 155 | +16 |
| 1202 | 139 | 156 | +17 |
| 1204 | 139 | 158 | +19 |
| 1206 | 140 | 160 | +20 |
| 1208 | 142 | 162 | +20 |
| 1210 | 144 | 164 | +20 |
| 2400 | 54 | 74 | +20 |

即：seam 前基线已 +14；seam 内 f1188 为 +15，至 f1205/f1206 达 +20，此后稳定；**不是「永久 −1」**，而是「seam 后再偏 +6」。

两条同形读数（A 级）：

1. +14 是 **seam 之前**（标题/菜单段）就已存在的偏移，与本节讨论的换区门数无关——本文件此前把它与换区账混写。
2. seam 内 emu 的 `FrameCount` **冻结**（f1188–f1205 恒 138–139，窗口内 f1195 有 1 次 +1），Rust 侧 seam 内**并非逐帧 +1**（`crates/legacy-core/src/frame/engine.rs:344-353` 的忙等拍不跑主循环体、不自增 FC，
   且有一次 `set_frame_count(fc-1)` 回滚）。dense tick-end 实测：f1189=154、f1190=153（回滚那拍）、
   f1191–f1196=154、f1197=155、f1198–f1201=155、f1202=156。ROM 的 `WaitNMIPass_` 只烧 NMI、不烧 `inc FrameCount`（`07:C0C5`），
   故「门帧数」与「FC 增量」**不是 1:1**；+6 的成因是 Rust 晚 2 帧进停顿、早 4 帧恢复自增（见
   `residual-gap-closeout-plan.md` §3），不是「每个门帧都多计一次」。

因此：**在 FC 口径上「保留 3 门」比 ROM 多算 6 次迭代**；但把 `iter_wait` 从「FC+1」改成「只冻结画面、不加 FC」
会击穿像素侧的既有拟合（假设 B 的 34/34、`case-password-justin` 的 12/14 都建立在 FC+1 语义上），
属独立工卡（FC 会计模型），不在本卡「换区等待处数」范畴。本文件不再据此宣称「删 2 ⇒ FC 对齐」。


## 5. 已知缺口（未闭合，留判据）

1. 换区窗内 `f1206-f1208` 仍有 **1 帧相位差**（历史表：f1206 rust 落后 1、f1208 领先 1，窗尾领先 1），窗后归零——属"同窗多等待如何折叠"
   的细粒度问题，需要 emu 侧 `cwp` 级写点/PC 取证才能再细化。
2. `f1601-f1602`（载房尾段）的 2 帧冻结尚未对齐（不影响 FC 常差，因在尾部）。
3. `init_bank3/4/5` 的 `iter_bogged(2)` 仍标 C 级（Tourian 载 10 件，未对拍校准）。

## 6. 可证伪判据（后继改动必须满足）

- `case-fcprobe` 的 `FrameCount` 差不再增长（该用例是 `cases/` 现存 21 个之一）。
- `case-password-justin` 不低于 12/14，且失配只能是 f700/f1100 两格。
- 矩阵 21 案 / 172 格 ≥ 166 match（不得出现新回退）。

## 7. 读法纪律

- 「一次等待 = 一帧」只在**迭代边界处**成立；同一迭代内连续多次 `ClearNMIStat` 自旋，
  帧数由 NMI 到达时刻决定，不能按调用次数累加。
- `FrameCount` 是**下游门控变量**：发现某敌人"节拍相位"错时，先查 FC 常差，再查敌人逻辑。
- 拟合常数（`iter_bogged`/`iter_wait`）改动必须在 findings 留可证伪判据，并跑"两个互斥用例"
  才会暴露单侧拟合（本案 A 假设就是被 `case-password-justin` 拦下的）。
