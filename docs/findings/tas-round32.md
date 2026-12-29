# TAS 对拍第 33 轮：boot `ScreenOn` 等待能否「按 NMI 相对位置条件化」

> 卡片 #309。结论先行：**否证**。在现有证据下，「等待是否跨帧」不是由发起等待时相对 NMI 的位置决定的——emu 在两条路径上的
> `MoreInit → SamusInit` 间隔都是 **7 帧**。任何在 `SamusInit` 前加一拍的谓词，只要在 TAS 路径命中，就必然也在 card E 路径命中，
> 于是 A（TAS 2400 帧归零）与 B（card E `f360 Timer3=0x2C`）互斥。真正缺的一拍在 **title 阶段迭代计数**，不在 boot 等待。

## 1. 卡面与前提

- A：`replay --frames 2400` 首分歧 None（或晚于 f469），f466–f468 逐字节 0B。
- B：`card_e_animi_anchor` PASS（f360 `Timer3=0x2C`，不许 0x12）。
- 禁 `+1`/帧号/场景名开关；边界 `crates/legacy-core/src/frame/` + `world/room_load.rs`。
- 前提来自 #307 的负结果：常数 `+1` 拍可让 2400 帧归零，但打穿 card E 金值（`tas-round31.md` §6）。

## 2. ROM 语义（等待点）

`refs/m1disasm/SRC/prg7_engine.asm`：

- `ScreenOn ; 07:C447`（:1142）→ `WriteAndWait ; 07:C43D` → `WaitNMIPass_ ; 07:C43F`（:1133）：
  `jsr ClearNMIStat` 清 `NMIStatus`，然后自旋等 `NMIStatus` 非零（由 NMI handler 置位）。
- 同一份 `WaitNMIPass_` 也用于 `ScreenOff`（:1139）与标题画面的多次等待（`prg0_title.asm:2331/2811/2888`）。
- `WaitNMIPass ; 07:C42C`（:1108）与 `WaitNMIPass_` 只差入口，语义相同。

⇒ 「跨不跨帧」取决于清 `NMIStatus` 之后**下一次 NMI 何时到来**（即发起等待时相对 NMI/PPU 写入的周期位置），
而不是某个可读的 ROM 状态位。模型侧没有周期级相位，只有「一帧一次迭代」的原子模型。

## 3. 测量一：两条路径的等待间隔（A 级）

`tools/scenario_run.py run` + `cputrace c81d`（MoreInit 入口）与 `cputrace c8d1`（SamusInit 入口）：

| 路径 | MoreInit | SamusInit | 间隔 |
|---|---|---|---|
| card E 形输入（press 310/311/350/351 start） | hf352 | hf359 | **7 帧** |
| TAS 输入（`movies/lordtom-metroid-100p.inputlog`，40 帧窗） | hf20 | hf27 | **7 帧** |

产物（`analysis/verify/309/` 内，sha256 见 §7）：
`card-e.cputrace.log`（card E）、`tas-input.cputrace.log`（TAS）。
两条路径的 boot 等待代价相同。

## 4. 测量二：title 阶段逐帧迭代计数（差异所在）

emu：`cputrace c0bc`（`MainLoop ; 07:C0BC`，`prg7_engine.asm:199`）在 40 帧窗内的命中；
Rust：`game-shell-pc --headless --trace rom` 的 `uip`（`MainLoopIterPhase`）。
产物：`analysis/verify/309/title-window.cputrace.log`（emu）与 `analysis/verify/309/uip309.jsonl`（Rust）。
sha256：`title-window.cputrace.log`=`57a44697…e394`；`uip309.jsonl`=`b231d44b…4711`。

| 帧 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13–19 | 20–26 | 27 | 28 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| emu | 1 | 0 | 1 | 0 | 0 | 0 | 1 | 1 | 1 | 0 | 0 | 0 | 1 | 0 | 1 | 1 |
| Rust | 1 | 0 | 1 | **1** | 0 | **1** | 1 | 1 | 1 | **1** | **1** | **1** | 1 | 0 | 1 | 1 |

⇒ Rust 在 f4/f6/f10/f11/f12 多跑 5 次迭代；f20–26 两侧都是 0 迭代（等待/装载期）。
这 5 拍多出的迭代，使 Rust 在 TAS 路径上 `SamusInit` 落在 f28，而 emu 在 f30（`tas-round31.md` §2 表）。

## 5. 为什么「条件化等待」不成立（最小冲突证明）

1. 同一段代码路径：两条路径都经过 `MoreInit` 尾 `jmp ScreenOn`（`world/room_load.rs:16` 的移植点）→ `WaitNMIPass_`。
2. emu 两条路径的等待间隔同为 7 帧（§3）⇒ 不存在一个「按 NMI 相对位置」的谓词，能在 TAS 路径加 1 拍而在 card E 路径不加。
3. 已实测的 `+1`（#307 §6）：A 成立（2400 帧 0 分歧、f466–468 0B），B 失败（f360 `Timer3`=0x12）。
   把 `+1` 改成「条件」只能二选一：命中则 B 失败，不命中则 A 不成立。
4. 若把条件写成「模型自身 title 迭代计数不足」——该状态在 ROM 里没有对应（ROM 的迭代次数是执行结果，不是输入），
   属卡面第 4 条禁止的「场景开关」。

## 6. 下一步（超出本卡写面）

真正的缺口是 §4 的 5 拍额外 title 迭代：Rust 在 title 画面把「emu 未迭代」的帧也推进了 `MainLoop`。
候选实现方向（需另开卡、扩写面到 `frame/` 的 title 调度）：

- 给 title 路径引入与 emu 同形的「等待帧」判定（例如 title 子例程的 `WaitNMIPass` 平移成模型侧一次空拍），
  使 title 阶段迭代计数逐帧对齐，再重跑 A/B；
- 不建议在 `SamusInit` 入口加条件（本卡已证伪）。

## 7. 证据与复跑

全部脚本与产物在 `analysis/verify/309/`；一键脚本 `bash analysis/verify/309/repro.sh`。

```bash
# 1) 等待间隔（emu）
python3 tools/scenario_run.py run analysis/verify/309/ce309.txt
python3 tools/scenario_run.py run analysis/verify/309/tas309.txt
# 产物 sha256：
#   analysis/traces/sc309a.cputrace.log = 7ac44ef4…f913（副本 card-e.cputrace.log）
#   analysis/traces/sc309b.cputrace.log = d1579e98…cd0e（副本 tas-input.cputrace.log）

# 2) 迭代计数（emu）
python3 tools/scenario_run.py run analysis/verify/309/s309c.txt
#   analysis/traces/sc309c.cputrace.log = 57a44697…e394（副本 title-window.cputrace.log）

# 3) 迭代计数（Rust）：先由 TAS 输入生成 sched，再跑 trace rom
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 40 \
  --out analysis/verify/309/rustrun --allow-rust-missing
#   sched sha256 = 0baeb12e…869f（本次生成；replay 报分歧 0/40）
cargo build -q -p game-shell-pc
./target/debug/game-shell-pc --headless \
  --tas-sched analysis/verify/309/rustrun/scenario-rust.sched \
  --frames 40 --trace rom --trace-out analysis/verify/309/uip309.jsonl
#   uip309.jsonl 的 f/uip 列即 §4 表；sha256 b231d44b…4711
```

sha256 的用途：qa 复跑后按同一 sha 比对产物，而不是只对行数。

`bash analysis/verify/309/repro.sh` 已实跑通过（rc=0），输出：card E `hf352→359`、TAS `hf20→27`、Rust 多跑帧 `[4,6,10,11,12]`、`f20-26 uip` 全 0。
脚本 sha：`ce309.txt`=`90f44e75…6242`、`tas309.txt`=`f0e1d14d…8f0`、`s309c.txt`=`39414d5c…e394`。

- HEAD 无代码改动（`crates/` 零 diff）；`gates/cli.py check` PASS24/0/3/1（改动前基线）。
- `card_e_animi_anchor` 在 HEAD PASS（金值 f360 `Timer3=0x2C`）。

---

# #328（第 33 轮续）：f468 残余在 `enemy/` 写面内的 parity shim 否证

日期：2026-12-03；卡片 #328（`tsk_01M8WWEQ14CS779RECV15Z`）；规格 `docs/spec/f468-residual-fix.md`
写面：`crates/legacy-core/src/enemy/` + 本文件 + `analysis/verify/328/`

## 结论

按规格 §6.2 在 `enemy/slot_cycle.rs::update_en_data05_bit6` 的 FC 读面加「GameEngine 内奇偶
XOR 1」（槽序、`$2D` 原值、全局帧号都不动）后：

- **anchor_phase_lag 首残离开 f468**：f468 8B → 0，首残 f469 1B（`$0441`，slot4 的 X：emu 188 / rust 189），
  分歧 1903 → **1826**（比较帧 2342 不变）；
- 但 **L4 矩阵崩溃**：`tools/l4_diff_run.py run-all --allow-dirty` = match **91** / diff 81 /
  pass 91/172（修复前 171/172，唯一 diff 是既有 `case-mechanism-input-conflict`）
  ⇒ 该 shim 改变敌人动画相位，不能作为修复；
- raw（同号比较）1917 → **1923**（+6 帧：472/480/490/498/506/514，均为 f468 后每 8 帧的
  「旧构建错帧巧合相等」被打破，无对齐面回归）。

**否证判定**：`enemy/` 写面内不存在同时满足「f468 后移 + raw 不变差 + L4 171/1」的修法。
bit6 是整组输出（6 槽 + slot4/5 delay），函数内相位补偿必然把「应翻的帧」和「本已正确的帧」
一起翻；正确根修在规格 §6.1——首个 GameEngine 迭代的 `$2D` 奇偶——位于 `frame/` 调度。

## 改前必红（已撤除）

新增测试 `f468_bit6_matches_fceux_parity_at_first_engine_call`：`MainRoutine=3`、`FrameCount=195`
（Rust f467 帧末 196 的 F345 读面），期望 6 槽 bit6=`010101`（FCEUX 读面 184 偶）。
HEAD 实测 **FAILED**（0 passed/1 failed）；加 shim 后 PASSED。测试与 shim 已 `git checkout`
回滚，`crates/` 零改动。

## 修后读数（`analysis/verify/328/compare-after.json`）

| 组 | compared | diverged | 首分歧 | 字节 |
|---|---:|---:|---|---:|
| raw | 2362 | 1923（前 1917） | f467 | 5 |
| anchor | 2362 | 1845（前 1922） | f469 | 1（前 f468 8B） |
| anchor_phase | 2362 | 1845 | f469 | 1 |
| anchor_phase_lag | 2342 | 1826（前 1903） | f469 | 1 |

对齐面逐帧：新增 77 帧相等、0 帧由等变不等；f469 的 `$0441` 1B（slot4 X 1px）属规格预测内的「X 相位另因」；`$0451`（slot5 X）两腿相同 0x5C，不是首残。

## L4 读数（`analysis/verify/328/l4-after.json`）

match 91 · diff 81 · blocked 0 · pass 91/172（修复前 171/172）。

## 下一步

1. 扩写面到 `crates/legacy-core/src/frame/`，按 §6.1 对齐首个 GameEngine 迭代 `$2D` 奇偶；
   必须同时给 L4 171/1、card E（f360 Timer3=0x2C）与 f1861 回归；不得用「整帧移 FC」旧形
   （`frame/tick.rs:335` 记录轮26 已证伪）。
2. 或证明 boot→GameEngine 迭代差恒定后一次性扣除，需 #324 逐段迭代账支撑。

## 边界

`crates/` 回滚后零改动；`cargo test -p legacy-core --lib` 1242 passed；`gates/cli.py check`
PASS24/0/3/1；证据 `analysis/verify/328/{compare-after.json,l4-after.json}`。
