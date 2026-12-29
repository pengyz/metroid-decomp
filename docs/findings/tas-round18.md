# TAS Round 18：#422 boot FrameCount 对齐（f467 5B 与 f469 1B）

日期：2026-12-07　HEAD 基线：`1f6715a6`（#420 收口后）

## 1. 卡面判据

①f467 `$0405` 5B 消失；②f469 `$0441` 1B 消失；③f466–f469 全页相等；④`card_e_animi_anchor` 绿；
⑤tests≥1414、check PASS25；⑥L4 不退；⑦TAS 4000 首帧后移。

机制（#338/#336，A 级）：FCEUX 首写 `$0405-$0459` 于 `df467`，`emu_fc=468`（偶）、`TimerDelay=184`；
Rust 首写 `fc=195`（奇）。`$0405` bit6=((slot>>4)^FC)&1，奇偶决定写哪组槽
（`crates/legacy-core/src/enemy/slot_cycle.rs:38→:175`，ROM `07:F351/F3AA`）。

## 2. FCEUX 页面序列（A 级，`/tmp/r420/emu-traces/frames.jsonl`）

| dump f | 非零槽字节 |
|---|---|
| f467 | 全 0 |
| f468 | `$0415=0x40`、`$0435=0x40`（奇槽） |
| f469 | `$0405=0x40`、`$0425=0x40`（偶槽） |
| f470 | 回 `$0415/$0435=0x40` |

## 2.1 先红：Rust 首 GE 前多计的逐帧清单（item1）

三个量必须分开（此前写成「FC 差 11」会误导实现卡）：

| 量 | Rust | FCEUX | 差 |
|---|---|---|---|
| MainLoop/LOOP 迭代次数（到首 GE） | 457 | 442 | **+15** |
| 首 GE 时 `$2D`(FrameCount) | 195 | 212（`emu_fc` 低 8 位） | **+17** |
| 首 GE 时 `TimerDelay` | 195 | 184 | **+11** |

（Rust 侧 `FC=195`、`TD=195` 是同一计数器在当前实现里的两种暴露；FCEUX 侧 `fceux-boot338.tsv` 首 GE 行给 `emu_fc=212`、`TimerDelay=184`。）

逐帧落点（按 `rust f ↔ fceux df=f` 同帧对齐，窗口 df13–466）：
`f14、f15、f16、f19、f20、f28` 各 **+1**，其余 449 帧相等。
另 **f9 的 +1** 落在 FCEUX tsv 可观测窗口之前（首行 `df=13`），来自 #336 的 A 级探针，不是本表算出的。

闭合：Rust `f12–466` 共 448 次迭代，FCEUX `df13–466` 共 442 次 ⇒ 可观测差 6；
Rust `f1–f11` 还有 9 次（其中含 f9），落在 FCEUX 无观测区 ⇒ 6+9=15，闭合到 457−442。
这 9 次里 4 次为 `title_cursor==0xFF` 完成拍哨兵（`tick.rs:305`），5 次为普通迭代尾（`tick.rs:339`）。

**迭代次数 ≠ `INC FrameCount` 次数**：ROM 里只有走完 `MainLoop 07:C0BC → 07:C0C5 E6 2D`
的迭代才 inc；`WaitNMIPass_` 内的等待与 `title_no_return` 冻结拍不返回尾段，因此 457 次迭代
只对应其中一部分 INC（#336 已定 6 个多计帧 + 初值差 1 的旧口径按 FCEUX 的 INC 计数表述，
本表的 15 是迭代入口次数，含不 INC 的等待拍，两者不要混用）。

调用点：`site=cursorFF` = `crates/legacy-core/src/frame/tick.rs:305`；`site=tail` = `tick.rs:339`。
## 3. 五种 frame-only 实验（全部已回滚，crates 零改动）

| # | 机制 | 首分歧（480 帧） | card_e | 说明 |
|---|---|---|---|---|
| 0 | 基线 | f467 `$0405` 5B | PASS | — |
| 1 | 仅翻奇偶（首 GE 置 FC=184） | f467 `$0415` 5B | PASS | 写点仍早一帧 |
| 2 | 仅延后1拍（#420，在 go_main 前消费） | f469 `$0441` 1B | FAIL | 槽组对、敌人首帧早 |
| 3 | 延后1拍+翻奇偶 | f468 `$0405` 8B | FAIL | 组合错 |
| 4 | 延后2拍+翻奇偶 | f468 `$0415` 5B | FAIL | 过冲 |
| **5** | **入口延后1拍（整迭代跳过，含 C000/C266/FC）+ 首 GE 置 184** | **None（compared 453 / diverge 0）** | **FAIL** | QA 反例；480 全等 |

复现：`python3 tools/parity.py tas --frames 480 --start 28 --json-out /tmp/n422e5.json`。

实验 5 的 2400 帧：`{674,$0405,o5,emu0,rust64,4B}`（compared2362/diverge1379），
`card_e_animi_anchor` FAILED（`card_e_animi_anchor.rs:117`，f797 status 255 vs 1）。

## 4. 结论（否证收窄）

- #420 的否证「单机制不能同时满足 item2/item3」成立；但 **frame-only 可以同时清掉 f467 5B 与 f469 1B**
  ——条件是延后放在 `main_loop_iter` 入口（整迭代跳过），而不是 `go_main_routine` 之前（实验5）。
  因此「frame-only 不能同时消除」是过强结论，已撤回。
- 真正的冲突是：**TAS 前段可全等，但 `card_e`（SamusIntro/fade 时序，f797 status）与该变体下的
  后段首分歧 f674 `$0405` 4B 未解**。实验5 的入口跳过会整体移动 Samus/fade 相位；只翻奇偶则 card_e 绿但前段 5B 仍在、
  且奇偶槽组错位。
- item3/④ 同时满足需要的不是「再调一个数」，而是新机制：在**不改 Samus/fade 相位**的前提下，
  让「首 GE 迭代」的 FC 值与其写点/槽组同时落在 FCEUX 的 f468 偶帧上（例如把「等待拍/前导拍」的计数
  从迭代缓存里扣除，而不是跳过整拍）。这是 `frame/` 内的架构改动，不是本卡的局部参数。

## 5. 边界与建议

- crates 零改动（实验代码全部 `git checkout`），HEAD `1f6715a6` 基线复跑 f467 5B 一致；
  `check` PASS25/FAIL0/SKIP3/TOLERATED1。
- 证据：`/tmp/n422e5.json`、`/tmp/n422e5-2400.json`、`/tmp/r420`（#420 产物）；#338 tsv 在仓内。
- 建议 PMO 按以下顺序裁：
  1. 开「boot 迭代计数：等待拍不计数」实现卡（替换实验5 的整拍跳过，保住 Samus/fade 相位）；
  2. 同时评估 f674 `$0405` 4B（该变体下后段首分歧）是否属同一机制；
  3. `card_e` 金值不重录（本卡/后续卡都不应靠改金值过关）。
