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
| `crates/game-core/src/frame/engine.rs:263` | `BootPhase::MainLoop` 里，`!in_span && title_spin>0 && title_continuation()` 的续段拍：只递减 `title_spin`、置 `title_no_return`（迭代未完成 FC 不自增）、`NMI_STATUS=1`，**不调用** `main_loop_iter` | 例程体内 `WaitNMIPass_` 等待帧不返回 `MainLoop`（prg7:199-207） |
| `crates/game-core/src/frame/tick.rs:288` | 删除入口处的无条件 `note_uip()`；在算出 `continuation` 后仅 `!continuation` 时计数 | 同上：只有 `MainLoop` 入口（例程 rts 后）才是新迭代 |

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

- 只动 `crates/game-core/src/frame/{engine.rs,tick.rs}`，未碰 `world/`、`samus/`、门禁与
  `FRAME_CYCLES`。
- `uip` 定义在 `frame/rom_trace.rs:12` 已是「进入 main_loop_iter 的次数」；本次把它
  收紧为「新迭代入口次数」，与 emu `cputrace c0bc` 对齐；若后续 QA 需要旧口径，可另议。
