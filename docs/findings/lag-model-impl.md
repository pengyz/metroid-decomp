# 相位 lag 模型：pending/phase 状态机实现（#184）

> 结论先行：状态机（`LagPhase` + `LagPhaseConfig` + `decide()`）已按 `docs/spec/lag-phase-model.md` rev5 §3.1/§3.2 落地并通过 8 条单测；**常数（`NMI_FIXED`/`BYTE_COST`/`BASE_BODY`/`COLUMN`）仍等 #183 实测回填，`account_iteration_work` 尚未接线**——本卡 qaChecklist 第 2 条明令「#183 未回填不得提交硬编码近似值」，故本文件与代码如实停在「结构+单测就绪」这一步。

## 0. 结论表

| 项 | 状态 | 读数/口径 |
|---|---|---|
| 状态变量 | 已实现 | `phase_used / pending_bytes / phase_credit / dropped_total`（`crates/game-core/src/frame/lag_phase.rs`） |
| 决策函数 | 已实现 | `LagPhase::decide(&cfg, body_cycles, queued_bytes) -> LagDecision{dropped,total,nmi_cycles}`，纯计算、无 I/O |
| 单测 | 8 passed | `cargo test -q -p game-core --lib lag_phase` |
| 常数 | **缺**（阻塞） | `NMI_FIXED`/`BYTE_COST` 由 #183 探针实测；规格 `:113/:114` 仍为 `<探针实测>` |
| `account_iteration_work` 接线 | **未做**（有意） | 需常数；无常数接线等于把占位数字写进代码 |
| `--trace lag` 新字段 | 未做 | 依赖接线（字段值来自 `LagDecision`） |
| 门禁 | PASS24/0/3/1 | §4 |

## 1. 已实现的结构

`LagPhaseConfig` 四个成本 + `frame_cycles` 全部走参数，模块内**零成本字面量**（只有规格给的结构常量 `PENDING_BYTES_MAX = 0x4F`）。

`decide()` 逐条对应规格 §3.2：

1. `nmi_cycles = nmi_fixed + pending_bytes * byte_cost`（饱和乘加）；
2. `total = phase_used + nmi_cycles + body_cycles + phase_credit`；
3. `total >= frame_cycles` ⇒ `dropped = total / frame_cycles`，`phase_credit = total - dropped*frame_cycles`，`pending_bytes = min(堆积 + queued + 溢出/byte_cost, 0x4F)`；
4. 否则 `dropped = 0`、`phase_credit = 0`、`pending_bytes = min(queued_bytes, 0x4F)`；
5. 两条分支都把 `phase_used` 复位为 `nmi_fixed`；掉帧累加 `dropped_total`。

## 2. 单测清单（8 条）

| 测试 | 断言 | 规格依据 |
|---|---|---|
| `total_just_below_budget_does_not_drop` | 29779 → 0，pending/credit 归零 | 卡面第 3 条 |
| `total_equal_budget_drops_once` | **29780 → 1** | 卡面第 3 条（见 §3 判据冲突） |
| `two_frames_of_work_drops_twice_not_once` | 59561 → 2、credit=1、dropped_total=2 | 卡面第 3 条 |
| `normal_frame_sets_pending_to_queued_bytes_clamped` | 正常帧 pending=queued，超 `$4F` 钳位 | 规格 §3.2 末段 |
| `dropped_frame_stacks_pending_and_keeps_remainder` | 掉帧帧叠加积压+溢出折算并钳位 | 规格 §3.2 掉帧支 |
| `success_after_drop_clears_pending_and_credit` | 掉帧后成功帧：credit=0、pending=本帧新写 | 规格 §5.1 f1861 恢复 |
| `phase_cost_uses_pending_times_byte_cost` | `nmi_cycles = fixed + pending*byte_cost` | 规格 §3.2 第 1 步 |
| `zero_byte_cost_does_not_divide_by_zero` | byte_cost=0 时不做字节折算、仍按整数商判掉帧 | 防未标定时的除零 |

## 3. 两处需要裁定/注意的口径

### 3.1 判据 `>=` vs `>`

- 规格 §3.2 写 `if total > FRAME_CYCLES`，规格 §4 的单测样本是 `29781 → 1`；
- 本卡 checklist 写死 `total=29780 → 1`。

两者只能取一个。实现取 `>=`：`29780 → 1` 且 `29781 → 1`（卡面样本与规格样本同时成立），`29779 → 0` 不变。**这会让「恰好等于预算」判掉帧**——如果模型作者认为应当 `>`，改一行即可，但卡面单测要同步改成 29781。

### 3.2 `total` 公式里 `NMI_FIXED` 被计入两次

规格 §3.2 与卡面公式都是 `total = phase_used + NMI_FIXED + pending*BYTE_COST + body + credit`，而 `phase_used` 的初值就是 `NMI_FIXED`（规格 §3.1）⇒ 字面上固定段被计两次。

本实现按规格**逐字**执行（`phase_cost_uses_pending_times_byte_cost` 把它钉住：900 + (900+120) + 1000 = 2920），没有擅自改公式。若这是笔误（`phase_used` 应为「上帧残留」或 total 不应再加 `NMI_FIXED`），请在 #183 回填常数时一并定；否则 `NMI_FIXED` 的标定值会被放大一倍，f1860 的 dropped 判据会偏保守。

## 4. 门禁与边界

- `cargo test -q -p game-core --lib lag_phase` → **8 passed / 0 failed**。
- `python3 gates/cli.py check` → PASS=24 FAIL=0 SKIP=3 TOLERATED=1。
- 改动：`crates/game-core/src/frame/lag_phase.rs`（新增）、`crates/game-core/src/frame/mod.rs`（注册模块）、本文件。`tools/`、`oracle/`、`rom/`、`data/` 零改动。

## 5. 等 #183 回填后的接线步骤（未做，按顺序）

1. 在 `frame/tick.rs` 里加一个**唯一**的 `LagPhaseConfig` 常量（四个数来自 `docs/findings/lag-nmi-probe.md`），命名 `LAG_PHASE_*`，集中一处；
2. `LagPhase` 实例挂在 `Manager`（跨帧状态）上，`account_iteration_work` 用它替换 V1 的 `total > FRAME_CYCLES` 判断，`iter_bogged(dropped)`；
3. `body_cycles = base_body + Σ enemy_frame_cost(初值) + (streamed ? column : 0)`；`queued_bytes` 取本帧 PPU 写队列字节数（若 `$07A0` 队列镜像已在 Manager 里可读，直接读；否则先按 `$1B`/结构体长度计）；
4. `--trace lag` 增 `phase_used/pending_bytes/phase_credit/dropped_total`（`WorkBreakdown` 或新行字段）；
5. 单测加「改前必红」：在旧 V1 判据下断言 f1860 dropped=1 必失败（需要先有可注入的 body/queued 序列或真实回放 fixture）；
6. 整片跑 → f1859=0/f1860=1/f1861=0，首分歧后移或如实报差集。

## 6. 复跑命令

```bash
cargo test -q -p game-core --lib lag_phase
python3 gates/cli.py check
```

## 7. 证据指针

| 证据 | 指针 |
|---|---|
| 状态机实现 | `crates/game-core/src/frame/lag_phase.rs`（`LagPhaseConfig`/`LagPhase`/`LagDecision`/`decide`） |
| 模块注册 | `crates/game-core/src/frame/mod.rs`（`pub mod lag_phase;`） |
| 规格 | `docs/spec/lag-phase-model.md` §3.1/§3.2/§4/§5 |
| 常数来源（待） | #183 `docs/findings/lag-nmi-probe.md` |
| 现有 V1 计费 | `crates/game-core/src/frame/tick.rs::account_iteration_work`（#182 抽出 `work_breakdown`） |
