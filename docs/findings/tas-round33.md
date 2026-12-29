# #311 title 阶段迭代计数对齐（TAS round 33）

结论：**两项改动都落地并同时满足 A+B**——(1) 续段忙等拍不再派发新一次主循环迭代（行为）；
(2) `uip` 改为只计「新 MainLoop 入口」而不是每次 `main_loop_iter` 调用（计数口径）。

## 1. 机制（ROM 锚）

ROM 主循环 `MainLoop ; 07:C0BC`（`refs/m1disasm/SRC/prg7_engine.asm:199-207`）：

```text
MainLoop:
    lda NMIStatus        ; 等 NMI
    beq MainLoop
    ... 分派 MainRoutine ...
    inc FrameCount       ; 07:C0C5 区段——迭代尾
    sta NMIStatus
    jmp MainLoop
```

例程体内的 `jsr WaitNMIPass_`（如 `MoreInit`/`ScreenOn`/`ClearAll`）在**同一个迭代**里
跨帧等待：NMI 返回后继续例程体，只有例程 rts 回到 `MainLoop` 才执行 `inc FrameCount`
并产生下一次 `07:C0BC` 命中。因此「例程内等待拍」**不是**新的主循环迭代。

Rust 侧此前在 `BootPhase::MainLoop` 每个 tick 都调用 `main_loop_iter`，其中
`title_spin>0` 的续段拍会进入 `go_main_routine` 再派发一次例程（`frame/tick.rs:293`），
且 `frame/rom_trace.rs` 把这次调用计进 `uip` ⇒ 出现 f4/6/10/11/12 的 5 次「多跑」。
#309 已证明 boot 等待时长两侧相同（7/7），差异在这 5 次迭代计数的相位。

## 2. 改动

| 位置 | 改动 | ROM 依据 |
|---|---|---|
| `crates/legacy-core/src/frame/engine.rs:263` | `BootPhase::MainLoop` 里，`!in_span && title_spin>0 && title_continuation()` 的续段拍：只递减 `title_spin`、置 `title_no_return`（迭代未完成 FC 不自增）、`NMI_STATUS=1`，**不调用** `main_loop_iter` | 例程体内 `WaitNMIPass_` 等待帧不返回 `MainLoop`（prg7:199-207） |
| `crates/legacy-core/src/frame/tick.rs:288` | 删除入口处的无条件 `note_uip()`；在算出 `continuation` 后仅 `!continuation` 时计数 | 同上：只有 `MainLoop` 入口（例程 rts 后）才是新迭代 |

红→绿：把入口 `note_uip()` 临时还原（旧行为）时，新单测
`tests_311_iteration_count::continuation_tick_is_not_counted_as_new_iteration`
`FAILED`（`uip` 期望 0 实得 1）；恢复后 1 passed。

## 3. 读数（复现命令见 §5）

| 项 | 改前（HEAD 前一处工单基线） | 改后 |
|---|---|---|
| `uip` f4/6/10/11/12 | 1/1/1/1/1（`analysis/verify/309/uip309.jsonl`） | **0/0/0/0/0** |
| `uip` f20–26 | 0 | 0（保持） |
| `uip` 新迭代帧 | f1/3/7/8/9… | f1/3/7/8/9/13–19/27…（与 emu `c0bc` 命中帧一致） |
| 2400 帧首分歧 | f467 `$0425` 5B（#307 基线） | **无（0/2400，比较 2375）** |
| f466–f468 | f467 5B | **0B** |
| 480 帧 | f467 5B | **0/480（比较 466）** |
| `card_e_animi_anchor` | PASS | **PASS**（f360 `Timer3=0x2C`） |
| L4 | 171/1 | **171/1**（唯一 diff 仍 `case-mechanism-input-conflict` f674） |
| `check` | PASS24/0/3/1 | PASS24/0/3/1 |

## 4. 为什么不是「把等待换成补迭代」

- #309 已证两条路径 `MoreInit→SamusInit` 都是 7 帧（`analysis/verify/309/repro.sh`）；
  本次没有改任何等待/计时常数，也没有 +1、帧号或场景开关。
- 改动只把「续段拍」重新归位成**同一个迭代的等待帧**：既不新增等待，也不补迭代。

## 5. 复现

```bash
bash analysis/verify/311/repro.sh   # rc=0：uip 断言 + 2400 帧 replay 报告
```

产物（sha256）：

- `analysis/verify/311/r2400/report.json` — `910aaa66…2c3`（首分歧 无，0/2400）
- `analysis/verify/311/uip311-after.jsonl` — `c17798df…ec`
- `analysis/verify/311/repro.sh` — `2e74aa14…eb`

## 6. 边界

- 只动 `crates/legacy-core/src/frame/{engine.rs,tick.rs}`，未碰 `world/`、`samus/`、门禁与
  `FRAME_CYCLES`。
- `uip` 定义在 `frame/rom_trace.rs:12` 已是「进入 main_loop_iter 的次数」；本次把它
  收紧为「新迭代入口次数」，与 emu `cputrace c0bc` 对齐；若后续 QA 需要旧口径，可另议。

---

## #330：首次 GameEngine 前 `$2D` 偶对齐（否证收口）

**任务**：`tsk_01M8WYDTXKVMQBTAC49PA3`，按 #329 规格 `docs/spec/f468-m2d-root-fix.md` §4 实现。
**结论**：机器上按规格实现后，**f468 8B→0 达成、锚定组大幅改善，但 raw 分歧 +6、L4 从 171/172 掉到 50/172**——规格 §5.1 的两项预测（raw≤1917、L4≥171）未复现；按规格 §5.2「任一不成立即否证」回退实现，本卡按否证交。

### 实现（已回退，补丁留档）

- `crates/legacy-core/src/frame/engine.rs`：`FrameEngine` 加 `fc_first_engine_aligned: bool`（`restore_mss` 置 true），`take_first_engine_alignment()` 只在 `MainRoutine==3` 时一次性消费；分派路径改走 `main_loop_iter_first_engine_aligned`。
- `crates/legacy-core/src/frame/tick.rs`：`go_main_routine_inner`/`game_main_routine_inner` 增加 `align_first_engine` 参数，`3 =>` 分支在 `game_engine(mem)` 前调 `align_fc_for_first_engine`（FC 奇则减 1、不恢复）。
- 补丁全文（本地可再生，不入库——`analysis/` 为忽略区）：`analysis/verify/331/attempt.diff`（已 `git checkout` 回退；`cargo test -p legacy-core --lib` 1241 passed）。

### 改前必红（TDD）

| 测试 | 禁用对齐体 | 恢复 |
|---|---|---|
| `frame::engine::tests::first_engine_alignment_fires_once` | FAILED（非 GE 也消费/重复消费） | 1 passed |
| `frame::tick::tests_311_iteration_count::first_engine_fc_alignment_subtracts_only_when_odd` | FAILED（195 未减） | 1 passed |

### 实测（本地 `analysis/verify/331/`，未入库）

| 指标 | 基线（#323/#325 同工件） | 补丁后 | 规格预测 |
|---|---|---|---|
| raw 分歧 | 1917 | **1923** | 1916 |
| anchor 分歧/首残 | 1917 / f467 5B | **1845 / f469 1B（`$0441`）** | f468 0B |
| anchor_phase_lag | 1917 | **1826 / f469 1B**（跳25帧） | — |
| L4 matrix | 171 match / 1 diff | **50 match / 122 diff** | 171/1 |

- f468 8B→0 成立：锚定后 f468 与 f469 页差为零（`tools/fceux_compare.py` 四组读数）。
- raw 1923 恰等于 #328 敌人层 parity shim 的读数（#328 已证 shim 不可用）；首残仍是 f467 5B（rust 首迭代领先 emu 一拍，属帧轴偏移，锚定组才可比）。

### 与规格读数的差异

规格 §5.1 的临时补丁（`analysis/verify/330/temp-patch.diff`）用 **进程级 `static AtomicBool F329_FIRST_GE`** 做一次性门；落地版按规格 §4.1 改为实例字段后，L4 实测 50/172。差异来源待 QA 裁定（可能是临时补丁的进程级门在矩阵批跑里只对首个进程生效，或 L4 批跑的环境与当时不同）；本卡不据此改判据。

### 判词

- 规格 §4 的「首次 GE 前减 1」能消 f468 组，但 **不是 L4 安全的根修**：只要对齐对每个引擎实例生效，视觉矩阵 122/172 格变化。
- 回退后工作树只保留本记录与 `analysis/verify/331/`；未改 `enemy/`、未改判据、未按帧号/场景特判。
- 下一步建议：回到 #327/§6.2 局部诊断，或在 `frame/` 找「只对齐 F3AA 读面、不移动全局 FC 相位」的缝（需 QA/PMO 定写面与判据）。
