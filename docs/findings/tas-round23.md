
### §10 第二轮按 QA 模型再试两版（H/I），P3 仍红——engine 层穷举结论

QA 探针（A 级）给出「每帧世界段恰一次（F345=1、CB29=1）」，并建议模型「span 帧体段截短、世界段保留；deferred 体段恢复那帧跳过世界段」。据此再试：

| 变体 | 做法 | 2400 首分歧 |
|---|---|---|
| H | gameplay span 拍跑 `world_phase`，主拍照常（不跳过） | **f484 `$0405` 10B**（emu0/rust64），diverge 1754/2366 |
| I | H + gameplay span 排空后下一主拍 `request_skip_world_once` | **f484 `$0405` 10B**，diverge 1723/2366 |

两版都在 f484 出现 P3 禁止的 10B 双翻，且 I 的跳过没有改变 f484（说明 f484 的差异来自 f482/f483 的 span 世界段本身，而不是 f484 那一拍是否再跑）。结合 C/E/F/G：engine 层可表达的四种组合（补/不补、跳过/不跳过、boot 判据/主循环判据）全部把首分歧留在 f1904 或更早。

**结论（B 级）**：要落地 #227 §4，必须能在 tick 层区分「被 NMI 切在 F345 前」与「切在 F345 后」两种门——只有前者才由 span 拍续跑世界段；当前 `iter_gates: Vec<u8>` 不携带切点信息，engine 层无从判断，故需 tick.rs 拆分 + 门种类标注。此结论连同 H/I 读数（`/tmp/r228h/report.json`、`/tmp/r228i/report.json`）交 PMO 裁写面。

# #228 span 迭代暂停/恢复：引擎层单文件写面不足（否证 + 写面请求）

> 卡：#228 `tsk_01M8NAW2SX72RRM4053VHF`（按 #227 §4 实现暂停/恢复，P1–P4 回归）
> 规格：`docs/spec/span-frame-update.md`（rev4，f=hf+15；27 span 帧里 18 个 gameplay 帧
> 每帧都有 `CB29×1 + F345×1 + F351×6`）
> HEAD：master（工作树回滚到干净状态）；本卡 writeScope 只有 `frame/engine.rs`

## 0 结论

按 §4 的语义（「span 帧属于一轮进行中的迭代，必须执行该轮一次 `UpdateAllEnemies`；NMI
切断后续跑 `F351/F37F`，不得二次进 `F345`」）在 `frame/engine.rs` 单文件里**实现不了**：
Rust 把「主循环体（C0BC）→ `GameEngine` → `UpdateWorld`（`07:CB29`）→ `UpdateAllEnemies`
（`07:F345`）」拍平在 `super::tick::main_loop_iter` / `game_engine`（`frame/tick.rs:297` /
`:684`）内部。span 拍在 engine 里只有两个动作：`iter_span_left -= 1`、`end_of_tick_gate`。
要让「世界更新落到 span 拍、且同一轮只进一次 F345」，必须把 `main_loop_iter` 拆成
「体段 / 世界段」两个可分别调度的阶段（`frame/tick.rs`，本卡写面外）。

本卡按纪律交**否证 + 写面请求**，没有把错误语义钉成实现。

## 1 实测的两种 engine-only 近似（都失败，已回滚）

所有跑法：`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog
--frames 2400 --out /tmp/r228* --allow-rust-missing --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json`

| 变体 | 实现 | 首分歧 | 分歧帧 | 判定 |
|---|---|---|---|---|
| 现状 | span 拍不跑世界更新 | f1904 `$0431` 4B | 493/2366 | 基线 |
| C | gameplay span 的**最后一个** span 拍补一次 `update_all_enemies`（`iter_span_left==1`，`span_enemy_done` 防同轮二次） | **f1904 `$0405` 5B**（emu90/rust26） | 493 | 未离开 f1904，且字段从 `$0431` 变 `$0405`（把槽0 bit2 也改了） |
| E | gameplay span 拍补整段 `main_loop_iter`（等价「span 也是正常迭代」） | **f466 `$0405` 5B**（emu0/rust64） | 1798/2368 | 前移 1438 帧，P3 型回退 |

读数文件：`/tmp/r228/report.json`（变体 C）、`/tmp/r228e/report.json`（变体 E）；变体源码已
`git checkout -- crates/game-core/src/frame/engine.rs` 回滚（`git status --short` 无 engine 行）。

## 2 为什么 engine-only 不够（结构证据）

- `crates/game-core/src/frame/engine.rs:231-244`：span 拍只做 `iter_span_left -= 1`；
  非 span 拍调 `main_loop_iter`（:237），迭代声明跨帧后 `iter_span_left = iter_gates.len()`（:240-242）。
- `crates/game-core/src/frame/tick.rs:297` `main_loop_iter`：体段（RandomNumbers/CheckBankSwitch/
  UpdateTimer/GoMainRoutine）与 MR=3 的 `game_engine`（`:684`）在同一次调用里；
  `game_engine` 内 `update_world(mem)`（`world/update.rs:103`）→ `update_all_enemies`。
- 因此「在 T 拍运行过世界更新、T+1/T+2 是 span」已成事实；span 再补就是同一轮第二次 F345
  （变体 C/E 实测都印证：要么字段变、要么大幅前移）。正确语义要求 **T 拍不跑世界段、
  把世界段留到 T+1 的 span 拍**——需要把 `main_loop_iter` 拆阶段，engine 无法单方决定。

## 3 建议（请求 PMO 二选一）

1. **扩写面**：允许改 `crates/game-core/src/frame/tick.rs`，把 `main_loop_iter` 拆成
   `main_loop_body()`（体段+scroll 入口，不含 `update_world`）与 `main_loop_world()`（`game_engine`
   的世界段：`update_world`+敌更新+其余子系统）。engine 在「本拍将声明跨帧迭代」时只调体段、
   跨帧的 span 第一拍调世界段一次、后续 span 拍只跑 `F351/F37F` 续段（由世界段内部的槽游标
   或复用现有 `iter_gates` 门语义表达）。验收仍按 P1–P4。
2. **拆卡**：本卡缩为「P1–P4 只在引擎层不可达标」的结论卡（本文件即交付），
   另开实现卡给 `tick.rs` 写面。

## 4 未做

- P1–P4 无一条通过（无实现可验）；3 条单测未加（不做「钉错误语义」的测试）。
- 未改 lag 表、未改 `load_enemy`；`crates/` 零改动入库。

检查：`python3 gates/cli.py check`（见提交前输出）。

## 8. 二轮返工实测（已回滚）：跨到 tick.rs 的两种「恢复」仍然把相位打乱

按 QA 建议把 `main_loop_iter` 拆出世界段入口后，我做了两次 tick 层实验（均在 `/tmp` 跑、跑完 `git checkout`）：

| 变体 | 做法 | 2400 首分歧 | 分歧 |
|---|---|---|---|
| F | gameplay span 拍跑 `world_phase`（`update_world`），span 排空后的下一主拍 `request_skip_world_once()` 跳过世界段；gameplay 判据 `GameMode==0` | **f28 `$0405` 6B**（emu0/rust64） | 2291/2375 |
| G | 同 F，但 gameplay 判据改 `MainRoutine==3` | **f467 `$0405` 5B**（emu64/rust0） | 1769/2366 |

读数：`/tmp/r228f/report.json`、`/tmp/r228g/report.json`。

结论收紧为：**在「每帧一个主循环体」的现有 Rust 结构里，把世界段搬到 span 拍会让世界段与 emu 的帧相位错开（F 从 f28 起、G 从 f467 起），不是「补不补一次 F345」的开关问题**。要落地 #227 §4 的语义，前置必须是：

1. 在 tick 层先做 `F345` 逐帧计数探针（f481–f485、f1901–f1905），确认「一轮迭代在 emu 侧到底几次 UpdateWorld、分别落在哪几帧」；
2. 再按读数决定 span 拍跑几次、主拍跳不跳；
3. 之后才谈 P1–P4 与单测。

## 9. 拆分方案（待 PMO 批准写面后采用）

- `crates/game-core/src/frame/tick.rs`：`pub fn world_phase(mem)`（只做 `update_world`）；`pub fn request_skip_world_once()` + `game_engine` 内一次性消费（已试写、已回滚）；
- `crates/game-core/src/frame/engine.rs`：span 分支 gameplay 拍调 `world_phase`，span 排空后下一主拍请求跳过世界段（已试写、已回滚）；
- 单测（≥3）：boot span 不跑世界段；gameplay span 跑且同一轮只一次；跳过标志消费一次即清。

以上两实验都回滚，crates 干净（`git status` 无 engine.rs/tick.rs）。

## 10.1 rev7 复核后的收口结论（QA 逐帧计数，A 级；不再出第八版实现）

QA（对影）按 `analysis/traces/case-span227rom.cputrace.log`（`f−hf=15`）直接按行计数 `CB29/$F345/$F351/$F37F`：

| 帧 | 总行 | CB29 | F345 | F351 | F37F |
|---|---|---|---|---|---|
| 479 / 480 | 0 | 0 | 0 | 0 | 0 |
| 481–492（各） | 10 | 1 | 1 | **6** | 2 |

- f481 起**每帧都进主循环、都跑一次 `UpdateAllEnemies`，敌循环 `F351` 只跑 6 次**，五帧 PC 序列完全相同（`CB29→F345→(F351→F37F)×6?` 见 trace）；f479/f480 是**整帧零行**的真真空帧。
- ⇒ #227 把 f482/f483 标成 span 依据是「页面相等」，而页面相等可由「跑了但净变化为零」产生（#227 §1.2 自己写过）；把它当「不跑世界段」实现，是把观测误差误当机制。
- ⇒ H/I 两版必然对不上：emu 无「某帧少跑一次 world」状态；差的是**帧内截断点**。I 的「跳过 f484 世界段」不改变 f484 的 10B，正是同一事实的镜像。
- 判定：engine 层七版（A/C/E/F/G/H/I）穷举不可达；P1 仍未达。本卡收口，另开定界卡：只回答「`F351` 循环第 6 次后为什么停」（帧预算计数 / 门标志 / NMI 相位），复现命令=上面的逐帧计数。`crates/` 零改动。
