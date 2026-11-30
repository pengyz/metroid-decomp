# span 帧是否执行敌更新：ROM 判据与实现规格

状态：2026-11-30 定稿（#227；rev4 按对影 seq2 的帧号更正重写）
范围：Rust `iter_span_left` 对应的 27 个**比较帧 f**；只写本文，`crates/` 零改动。
数据源：`analysis/traces/case-span227rom.{cputrace.log,frames.jsonl}`（2400 帧，inputlog `movies/lordtom-metroid-100p.inputlog`；探针 `/tmp/probe227cap.txt` sha256 `6a1463dd975851851e16…`；cputrace sha256 `65f00550214020f82569a9c8074f72efb9ac0e922d39d63a57779ce18d20b5fd`；frames sha256 `f746605126212153a2d2622f0784ce8551ff32ebe5cae77ee8858914a22ae92f`）。

## 0 结论

1. **cputrace 的 `hf` 不是比较帧 `f`。** 本 trace 22,652 行里 `f-hf=15` 有 22,650 行、`=16` 2 行（行内跨段） ⇒ 固定偏移 **15**。上版把 hf 当 f，导致所有 span 帧整体错位 15 帧；本版全部改到 f 空间。
2. **27 个 span 帧里，9 个 boot 帧不跑敌更新，18 个 gameplay 帧全部跑。**
   - **B（boot）**：f2, f5, f21–f27。世界未开始（GM=1/MR=0 或 GM=0/MR=0/2），对应 hf 为负或 6–12，cputrace 没有 `CB29`/`F345`。
   - **R（gameplay）**：其余 18 帧（482,483,672–674,947,948,1136,1137,1309,1310,1572–1574,1901,1902,2253,2254）。对应 hf = f−15，**全部**出现 `CB29×1 + F345×1 + F351×6`；差别只是同一帧还混有 `EA2B/E54A`（载房后继）或只有世界/滚屏。
3. 上版所说的「L 类」在比较帧空间里**不存在于这 27 帧**。那些只有 `EAAA` 的 hf（482/483/672…）实际是比较帧 f **497/498/687…**，不在 span 表里；它们是被错位 15 帧后误当成 span 的载房帧。§0.3/§2 原「1902=L、1903=R」据此撤回：**f1902 与 f1903 都是 R**。
4. 因此 #226「span 帧一律补 update」失败的原因，不是 gameplay span 不该跑，而是**boot 也被补了**（首分歧前移到 f3），以及实现方式把「同一轮迭代的恢复」写成了「额外再调一次 `UpdateAllEnemies`」（f484 双翻）。正确语义是：**gameplay span 的每一帧都属于某一轮主循环迭代；该轮含一次 `UpdateAllEnemies`，NMI 可以把同一次调用切成两帧，但不产生第二次调用，也不因为进入 span 而整轮丢弃。**
5. f1902/f1903 是两轮不同迭代，ROM 两帧都跑了 `F345×1/F351×6`；Rust 把两轮都丢弃，才是 f1904 槽4/5 bit6 与槽3 X 残差的来源。

## 1 ROM 侧判据（不依赖 Rust）

### 1.1 调用链

| 角色 | 地址 | 说明 |
|---|---|---|
| NMI 入口 | `07:C0D9` | 保存寄存器，`$1A` 决定是否做 PPU 段 |
| 主循环体 | `07:C0C9` | NMI 退出后 `sta NMIStatus`，随后 CheckBankSwitch/UpdateTimer/GoMainRoutine/inc FrameCount |
| 世界更新 | `07:CB29` | `UpdateWorld`，每完成一次迭代一次 |
| 敌人更新入口 | `07:F345` | `UpdateAllEnemies`，由 `UpdateWorld` 内 `jsr` |
| 敌人槽循环 | `07:F351`/`07:F37F` | 每槽 `UpdateEnemyCommon` / 可见性判断 |
| 房间装载 | `07:EA2B` | `SetupRoom` |
| 名字表更新 | `07:E54A` | `CheckUpdateNameTable` |
| 画房间 | `07:EAAA` | `DrawRoom` 结构块循环 |

### 1.2 帧号与判据

- `hf` = harness 局部帧；`f` = Mesen frameCount；本 trace **f = hf + 15**。
- 对每个**比较帧 f**，取 `hf=f−15` 的 cputrace 统计：
  - 出现 `pc=CB29` 且至少一次 `pc=F345` ⇒ **R**；
  - 没有 `CB29/F345`，且 capture 显示 GM/MR 仍初始化 ⇒ **B**；
  - 只出现 `F351/F37F` 而无 `F345` ⇒ 是上一帧 `F345` 的续跑，归入同一轮 R，不另算调用。
- exec 回调地址是 `LastMemOperation`，NMI 切断迭代时会漏记入口；因此判据按**整帧**使用，不据此推断帧内调用次数。

## 2 27 帧逐帧表（f 空间）

| f | hf | 类别 | 子类 | 该 hf 内 PC 统计 | 敌更新 |
|---|---|---|---|---|---|
| 2 | -13 | B | boot | 无（trace 从 hf24 起） | 否 |
| 5 | -10 | B | boot | 无 | 否 |
| 21 | 6 | B | boot | 无；capture GM=0,MR=0 | 否 |
| 22 | 7 | B | boot | 无 | 否 |
| 23 | 8 | B | boot | 无 | 否 |
| 24 | 9 | B | boot | 无 | 否 |
| 25 | 10 | B | boot | 无 | 否 |
| 26 | 11 | B | boot | 无 | 否 |
| 27 | 12 | B | boot | 无；capture MR=2 | 否 |
| 482 | 467 | R | R-scroll | CB29×1 F345×1 F351×6 F37F×2 | 是 |
| 483 | 468 | R | R-scroll | 同上 | 是 |
| 672 | 657 | R | R-load | 同上 + EA2B×2 E54A×2 | 是 |
| 673 | 658 | R | R-load | 同上 + EA2B×1 E54A×1 | 是 |
| 674 | 659 | R | R-load | 同上 + EA2B×2 E54A×2 | 是 |
| 947 | 932 | R | R-scroll | CB29×1 F345×1 F351×6 F37F×0 | 是 |
| 948 | 933 | R | R-scroll | 同上 | 是 |
| 1136 | 1121 | R | R-load | CB29×1 F345×1 F351×6 F37F×2 + EA2B×2 E54A×2 | 是 |
| 1137 | 1122 | R | R-load | 同上 + EA2B×1 E54A×1 | 是 |
| 1309 | 1294 | R | R-load | CB29×1 F345×1 F351×6 F37F×3 + EA2B×1 E54A×1 | 是 |
| 1310 | 1295 | R | R-load | 同上 + EA2B×2 E54A×2 | 是 |
| 1572 | 1557 | R | R-scroll | CB29×1 F345×1 F351×6 F37F×1 | 是 |
| 1573 | 1558 | R | R-scroll | 同上 | 是 |
| 1574 | 1559 | R | R-scroll | 同上 | 是 |
| 1901 | 1886 | R | R-scroll | CB29×1 F345×1 F351×6 F37F×4 | 是 |
| 1902 | 1887 | R | R-scroll | 同上 | 是 |
| 2253 | 2238 | R | R-load | CB29×1 F345×1 F351×6 F37F×4 + EA2B×1 E54A×1 | 是 |
| 2254 | 2239 | R | R-load | 同上 + EA2B×2 E54A×2 | 是 |

> 子类只说明同一帧还跑了什么，**不影响敌更新判定**：18 个 R 帧都有且仅有一次 `F345` 入口。

## 3 三类 span 的 ROM 调用序

### 3.1 B（boot，9 帧）

```
NMI 07:C0D9 → 主循环 07:C0C9 → GoMainRoutine
  MR=0：初始化/标题，不调用 UpdateWorld
  MR=2：准备开局，SetupRoom/DrawRoom 尚未完成
```
无 `CB29/F345`，敌更新不执行。

### 3.2 R-load（载房后继，9 帧：672–674,1136/1137,1309/1310,2253/2254）

```
主循环体 07:C0C9 → CheckUpdateNameTable 07:E54A
  → SetupRoom 07:EA2B（同帧可多次）
  → UpdateWorld 07:CB29 → UpdateAllEnemies 07:F345 → F351/F37F
```
装载与敌更新**同帧并存**：span 帧并不排斥 `UpdateWorld`。

### 3.3 R-scroll（滚屏/普通，9 帧）

```
主循环体 07:C0C9 → UpdateWorld 07:CB29
  → UpdateAllEnemies 07:F345 → F351/F37F
  → 其余世界子系统
```
没有 `EA2B`；可能混有 `E54A` 的滚屏填名表。

## 4 规格：span 帧该做什么

- **B**：不执行 `UpdateWorld`/`UpdateAllEnemies`。
- **R**：该帧属于一轮进行中的主循环迭代，**必须**执行该轮的 `UpdateAllEnemies` 一次。若该轮在 `F345` 内被 NMI 切断，下一帧只续跑槽循环（`F351/F37F`），**不得**重新进入 `F345`。
- 因此不能写「span 帧一律补一次调用」，也不能写「只在首个 span 帧补」。正确实现是把 span 当作**预算耗尽的迭代暂停/恢复**：

```
if iter_span_left > 0:
    if GameMode == 0:              # 世界已开始
        resume_current_iteration() # 迭代内部状态机；若停在 F345 前，则进入一次 F345
    else:
        skip_world()               # boot
```

判定条件不再需要 `room_draw_done`：比较帧空间里所有 gameplay span 都在跑 `CB29`。

## 5 f1904 应出现的槽更新集合

f1902/f1903 两轮都执行后，f1904 的敌人页六槽应为（emu `$0400-$045F` 实读）：

| 槽 | Y | X | data05 | bit6 |
|---|---|---|---|---|
| 0 | `78` | `4F` | `5A` | 1 |
| 1 | `C8` | `BC` | `1C` | 0 |
| 2 | `D8` | `84` | `5E` | 1 |
| 3 | `78` | `77` | `5A` | 1 |
| 4 | `28` | `9C` | `58` | 1 |
| 5 | `38` | `AC` | `18` | 0 |

其余槽（6 以后）不变。验收时必须六槽逐格比；若槽3仍未移动，说明槽3的更新被吞在 `F351` 内，而不是 span 未跑。

## 6 可证伪预测

P1：按「迭代暂停/恢复」实现后，`tas_replay_diff` 首分歧应从 f1904 `$0431` 4B 消失（f1904 页差 0B）。
P2：f2–f27 页差仍为 0；若 f3 出现 `$0415/$0435/$0455` 差，说明 boot 被误补。
P3：若 f484 出现 10–12B（`$0435/$0445` 双翻），说明同一轮被调用两次（把 resume 写成了新增 `F345` 调用）。
P4：若 f1904 仍差而 f1905 起才变化，说明1903 那轮被跳过、只补了1902。

## 7 边界

- cputrace 的 exec 回调用 `LastMemOperation`，NMI 切断时会漏入口（例如 hf1904 只有 `F351/F37F`）；本文用它判整帧是否进入 `CB29/F345`，不判帧内调用次数。
- `frames.jsonl` 在 span 帧不落 state 行（spin-exit 采样），不能用它取 span 页面；本文用 capture（f2/5/21/27/482/672/1573/1902/2253）补 GM/MR 与页面。
- 上版（rev3）把 hf 当 f，结论「1902=L、1903=R」及「只补 R 类第一帧」已撤回；本版以 `f=hf+15` 重算。
- 本文不改 `crates/`；实现卡按 §4 改 `frame/engine.rs` 的 span 分支，并加 §6 回归。

## 8 复跑

```
python3 - <<'PY'
import sys, pathlib
sys.path.insert(0,'tools')
import scenario_run as s
s.HARNESS=pathlib.Path('/tmp/scenario_capture190.lua')
s.run_scenario(pathlib.Path('/tmp/probe227cap.txt'))
PY
```
再按 §1.2 用 `cputrace.log` 的 `hf=f−15` 分组统计；§2 表由 `collections.Counter(pc)` 生成，不手填。
