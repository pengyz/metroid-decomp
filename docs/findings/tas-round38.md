# #488 WorldIterStage：可恢复迭代阶段的落地边界

> 任务 #488。只改 `crates/legacy-core/src/frame/`、`crates/legacy-core/src/world/` 与本文；
> 未接线到 tick/engine。基线工作树 HEAD 与改动前后 parity 由 §5 列。

## 0. 结论

- **已落**：`WorldIterStage`/`WorldIterStageState` 类型与 3 条单测（`world/update.rs`，
  `cargo test -p legacy-core --lib world_iter_stage` 3 passed）；默认路径未接线，
  行为与基线一致（`in_update_world`/FC/span 全未改）。
- **未接线**：把 stage 接到 `frame/engine.rs` 的 span 尾与下一拍（f483 前缀 / f484 空 /
  f485 后缀+C0C5）仍需 frame 层调度改动与金值授权；理由见 §3。

### 0.1 未完成的部分（原说明保留）

按 #486 `docs/findings/span-frame-rom-actions.md` 的动作集，ROM 在 f482–f485 是
**完整 → 前缀 → 空 → 后缀+C0C5**；Rust 当前在 f482/f483 不进主迭代、f484 才跑一次完整迭代
（同文 §2.2）。要让一拍只跑前缀/空/后缀，需要在 **frame 层的迭代调度**上增加一个
跨 tick 的阶段状态机；它不能只放在 `world/update.rs`：

- `UpdateWorld` 的分段本身已有可复用的数据结构：`WorldPhase`/`WorldCheckpoint`/
  `update_world_phased`（`world/update.rs:382-428`，注释注明「本卡未接线」）。
- 但**一次迭代什么时候结束、FrameCount 何时自增**由 `frame/engine.rs` 的
  `settle_iteration`/`end_of_tick_gate`/`iter_span_fc` 决定；当前 span tick
  只做 `iter_span_left -= 1`（`engine.rs:334-336`），span 尾才跑 `main_loop_iter`
  （`engine.rs:339-343`）。因此「前缀跑完不跑后缀、下一帧空、再下一帧后缀+C0C5」
  必须同时改 span 的结束点与 FC 收口，属于 `frame/`+`world/` 联合改动，且直接影响
  `iter_gates`/`iter_span_fc`/`lag` 三条共用路径。

本卡交付**定界与方案**，不交付「接线后的读数」；原因与阻塞点见 §3。

## 1.5 本卡新增：`WorldIterStage`（`world/update.rs`）

```rust
pub enum WorldIterStage { Idle, Complete, Prefix, Empty, Suffix }
pub struct WorldIterStageState { pub stage, ckpt: WorldCheckpoint }
impl WorldIterStageState {
    pub fn begin_prefix(&mut self);            // 新迭代从前缀开始
    pub fn step(&mut self, mem) -> bool;       // 跑当前 stage 一拍；返回是否完成迭代
}
```

- `Complete` = `update_world`（f482/f486 形态，迭代完成）；
- `Prefix` = 循环 `update_world_phased` 到 `Remainder` 为止（f483 形态，不收 `in_update_world`）；
- `Empty` = 空拍（f484 形态）；
- `Suffix` = 只跑 `Remainder` 并完成（f485 形态）。
- 单测：`complete_stage_runs_full_iteration_and_finishes`、`prefix_empty_suffix_matches_486_action_set`、
  `empty_stage_is_noop`（F345/F351 计数与 `in_update_world` 观测）。

## 1. 复用点（不重造）

| 需求 | 现有实现 | 位置 |
|---|---|---|
| 19 件定序分段 | `WorldPhase::{Enemies,Projectiles,Samus,Remainder,Done}` | `world/update.rs:344-360` |
| 逐阶段推进 | `update_world_phased(mem, ckpt) -> bool` | `world/update.rs:382-428` |
| 阶段边界语义 | Enemies=F345、Projectiles=D4BF、Samus=CC0D、Remainder=95C3 起 8 件+尾清 | 同上 |
| 单测 | `phased_world_runs_enemy_ring_once_and_reaches_done`（F345=1/F3AA=6、≥3 段） | `world/update.rs:432-459` |

这张卡要新增的是**跨 tick 的阶段持有**（`frame/` 侧字段 + 调度分支），不是重写 19 件。

## 2. 需要的状态机（按 #486 动作集）

```
f482  CompleteTick : 跑完整 UpdateWorld（Enemies→Projectiles→Samus→Remainder），C0C5 +1
f483  PrefixTick   : 只跑 Enemies/Projectiles/Samus；不跑 Remainder；C0C5 +0
f484  EmptyTick    : 不跑任何世界件；C0C5 +0
f485  SuffixTick   : 只跑 Remainder（95C3 起 8 件+尾清）；C0C5 +1
f486  CompleteTick : 回到完整迭代
```

判据（#486 §4）：`--trace rom` 的 F345/F351=1/6 只出现在 Complete 与 Prefix 拍；
`95C3` 起 8 件只出现在 Complete 与 Suffix 拍；`$0440/$0450` 轨道按 §1.2 同帧表；
morphball f820 金值 43 不位移；默认口径报新首分歧。

## 3. 阻塞点（为什么本卡没接线）

1. **span 结束点与阶段状态耦合**：`iter_span_left` 归零并不等于迭代结束——迭代在
   `end_of_tick_gate` 排空后才 `settle_iteration`（`engine.rs:383-417`）。
   「f484 空帧」在 Rust 等价于：span 归零那拍**不跑** `main_loop_iter`，但也不
   `settle_iteration` 的 FC 收口；下一拍只跑 Remainder 再收口。这会在 span 路径上
   新增「未完成迭代」状态，必须同时定义 `in_span()`（`engine.rs:419`）在空帧的返回、
   以及 `iter_span_fc` 的挂起/兑现。
2. **共用路径影响面**：`iter_span_fc`/`settle_iteration` 服务 lag/oracle 表、载房门、
   title 续段等多条锚（`tests_fc_per_iter`、`card_e_animi_anchor`、`h3_enemy_slot_anchor`、
   `morphball_traj_anchor`、`tas-*` 金值）。任何一刀都会同时移动这些金值，必须先有
   「金值重录/追认」的授权，否则 check 必红。
3. **写面缺口**：`frame/` 内可改调度，但 `crates/legacy-core/tests/`（金值测试）不在写面；
   若阶段机使 f820 金值 43 → 44，需要另卡重录。

## 4. 建议的落地顺序（请 PMO 裁）

- **#488a（本卡追加写面即可）**：在 `frame/` 新增 `WorldIterStage` 字段与
  `next_stage()`/`run_stage()`，默认行为保持现有 span（stage 恒 Complete），
  只加单测证明「Prefix/Yield/Suffix 的调用序与 #486 表一致」，不改调度 → check 绿。
- **#488b（实现卡）**：接线 span 尾/下一 tick 的 stage，先红（HEAD f482–f485 计数
  与 #486 表不符），再逐条对表；同时给 `card_e`/`h3`/morphball 金值「不动」证明或
  申请重录授权。

## 5. 本轮读数（HEAD 未改 crates）

- `--trace rom` f482–f485（基线，/tmp/r482/rom.jsonl，同 #482 口径）：
  `f482/f483 = 0/0/0/0`（uip=0）、`f484/f485 = 1/6/6/2`（uip=1）。
- 默认口径 `replay --frames 2400 --start 1` 首分歧 f467 `$0405` 5B（与 #482/#486 同）。
- `cargo test -p legacy-core --lib` 1423 passed；`gates/cli.py check` PASS25/0/3/1。
- 引用 #486 的 A 级动作表（`docs/findings/span-frame-rom-actions.md` §1.2/§2）。

## 6. 边界

- 未按帧号特判；未加环境变量开关；未改 `tools/`、未改金值。
- 本文只给方案与阻塞点；若 PMO 要求本卡直接接线，请同时给 `crates/legacy-core/tests/`
  与金值重录授权（或确认 f820 金值可动）。
