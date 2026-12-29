# 完整迭代相位起源：声明门队列那一拍为何跑完整迭代（#492，2026-12-10）

## 0. 结论（先读）

1. **FCEUX 的一次完整 `UpdateWorld` 迭代从 f483 的 `C0BC`+`CB29` 开始，跨到 f485 才 `C0C5` 收口，但不是靠 `WaitNMIPass_` 挂起**：
   f483 走完常规前缀后进入 `ScrollDoor → SetupRoom → DrawRoom`，开始画新房间；
   f484 **没有** `C0BC/CB29` 入口，CPU 整拍仍在 `DrawRoom` 的 `DrawStruct/UpdateAttrib` 循环里
   （帧边界 PC 从 `$EFA8` 变到 `$EA7D`）；
   f485 画完房间后走 `EndOfRoomObjects → EnemyLoop/LoadEnemy`，再回到 `CB29` 后缀
   （`D7B3/D9D4`）并由 `C0C5` 收口。f482 是前一个完整迭代，f486 是下一个。
2. **Rust 同窗口 f481 已完整、f482/f483 是 span 空拍**（`uip=0`、F345/F351/F3AA/F37F 全 0），
   f484 才回到完整。即 FCEUX 的 f483 起迭代在 Rust 侧没有对应入口，Rust 把 ROM 跨 f483–f485
   的同一段工作压进了一个 `main_loop_iter` tick。
3. 根因是 **tick 边界与 CPU 连续执行的差异**，不是阶段机接错，也不是 `WaitNMIPass_`：
   ROM 的 `UpdateWorld` 在 `DrawRoom`（房间结构绘制）里可以连续跑过 NMI 边界，f484 只是
   “没有回到主循环入口”的同一段主代码；Rust 的 `main_loop_iter` 却把整段房间装载+绘制+
   后缀当作不可中断的一个 tick。
4. 把“完整迭代整体推迟一帧”的字面改动**可以写**，但它只把当前完整拍整体平移，预测
   `f482 空 / f483 完整 / f484 空 / f485 空`，不会产生 FCEUX 的
   `f482 完整 / f483 前缀 / f484 空 / f485 后缀`；按 #491 变体二实测它还会把
   `morphball_traj_anchor` 的 f820 敌B x 从 43 移到 44。**正确期望仍是 FCEUX 的 43**，
   所以该字面规格应被否证；正确方向是让主循环在 `DrawRoom` 的 NMI 边界可交出/续跑，
   而不是在三个 `WaitNMIPass_` 点做续跑（那三处属于 `D7B3`，本窗口根本还没到）。

## 1. 逐帧表（A 级：FCEUX `memory.registerexec` 现采）

工件：`/tmp/span_trace_f.tsv`（FCEUX-wine 2.2.3，`case-mechanism-input-conflict` 同一影片；
sha256 `659da52ff81245d4186d271597f42a3d407b9f22ca43107c48ba43d30c07a2a5`）。
计数方法：`grep -cP "^ADDR\tFRAME\t"`，不是按列读表。

| f | C0BC | CB29 | D7B3 | C0C5 | F345/F351/F3AA/F37F | $2D | $1D | $1E | 状态 |
|---|---|---|---|---|---|---|---|---|---|
| 478 | 1 | 1 | 1 | 1 | 1/6/6/2 | 195 | 0 | 3 | 完整迭代 |
| 479 | 1 | 1 | 1 | 1 | 1/6/6/2 | 196 | 0 | 3 | 完整迭代 |
| 480 | 1 | 1 | 1 | 1 | 1/6/6/2 | 197 | 0 | 3 | 完整迭代 |
| 481 | 1 | 1 | 1 | 1 | 1/6/6/2 | 198 | 0 | 3 | 完整迭代 |
| 482 | 1 | 1 | 1 | 1 | 1/6/6/2 | 199 | 0 | 3 | 前一个完整迭代 |
| 483 | 1 | 1 | 0 | 0 | 1/6/6/2 | 199 | 0 | 3 | **迭代开始：前缀后进入 `SetupRoom/DrawRoom`** |
| 484 | 0 | 0 | 0 | 0 | 0/0/0/0 | 199 | 0 | 3 | **无主循环入口；CPU 在 `DrawRoom` 内** |
| 485 | 0 | 0 | 1 | 1 | 0/0/0/0（仅 `95C3`=1） | 200 | 0 | 3 | **画完 + `EnemyLoop`，续后缀收口** |
| 486 | 1 | 1 | 1 | 1 | 1/6/6/2 | 201 | 0 | 3 | 下一个完整迭代 |

Rust 同窗口（`/tmp/r482/rom.jsonl`，`uip` 列）：

| f | uip | F345/F351/F3AA/F37F |
|---|---|---|
| 481 | 1 | 1/6/6/2 |
| 482 | 0 | 0/0/0/0 |
| 483 | 0 | 0/0/0/0 |
| 484 | 1 | 1/6/6/2 |

⇒ FCEUX f483 起始的迭代在 Rust 没有 `uip=1` 的入口；Rust 在 f481 已经跑完，
f482/f483 的门拍只是空 span。

### 1.1 f483–f485 的主代码入口（A 级，`/tmp/pc_e.tsv` sha `30614f57…`）

只对 bank7 `$E000` 段的房间例程加 exec 钩子后，f483–f485 的顺序是：

- **f483**：`ScrollDoor`×2 → `UpdateEnemyAnim/HorzScrollCheck` → … →
  `ToggleNameTable` → **`SetupRoom`** → `AddToPtr00`×3 → `AddToRoomPtr` →
  **`SelectRoomRAM` → `DrawRoom` → `DrawRoomObject` → `DrawStruct` → `DrawStructRow` →
  `UpdateAttrib`×8**（房间绘制从这里开始，本拍未完）。
- **f484**：没有 `C0BC/CB29`，只有 **`DrawStruct/DrawStructRow/UpdateAttrib` 的连续重复**，
  中间穿插 `AddToRoomPtr → DrawRoom → DrawRoomObject`，说明 CPU 整拍都在
  `DrawRoom` 的多层循环里，而不是在敌更新循环里。
- **f485**：先继续 `DrawStruct/UpdateAttrib`，然后 `AddToRoomPtr → DrawRoom` 返回，
  **`EndOfRoomObjects` → `EnemyLoop → LoadEnemy/GetEnemyData`**，再 `SetupRoom/AttribTableWrite`，
  最后回到后缀 `HorzScrollCheck → DisplayHUD → MakeRoomRAMPtr`（`D7B3/C0C5` 在 `span_trace_f.tsv` 里）。

帧边界 PC（A 级，`/tmp/pc_frame2.tsv` sha `f3531232…`，`memory.getregister('pc')`）：

| 帧 | before | after |
|---|---|---|
| f483 | `$C0CE` | `$EFA8`（`UpdateAttrib` 内） |
| f484 | `$EFA8` | `$EA7D`（`DrawRoomObject` 内） |
| f485 | `$EA7D` | `$C0CE`（回到主循环） |

⇒ f484 不是“挂起/空转”，而是 **CPU 在 `DrawRoom` 的房间结构绘制里跑了一整帧**。

## 2. 为什么 f483 没有到 `95C3`，也不是 `WaitNMIPass_`

`UpdateWorld ; 07:CB29` 的件序是 `F345 → D4BF → CC0D → 95C3 → D7B3 → D9D4 → …`。
f483 的入口是 `F345/F351/F3AA/F37F`，随后进入 `ScrollDoor($E1F1) → SetupRoom($EA2B)`；
`SetupRoom` 末尾 `jmp DrawRoom($EAAA)`，而 `DrawRoom` 要遍历房间结构直到 `$FF` 才返回
（`refs/m1disasm/SRC/prg7_engine.asm:8693`、`:8808`）。因此 f483 停在 `DrawRoom` 内部，
f484 继续画，**根本没有到 `95C3`**；f485 画完以后才走 `EndOfRoomObjects/EnemyLoop` 回到
`CB29` 后缀，这时才出现 `95C3` 与 `D7B3`。

ROM 全仓 `jsr WaitNMIPass_` **只有 1 处**（`prg7_engine.asm:5030`，`bank07:D8F8`），
它在 `D7B3 UpdateElevator` 内；f483/f484 连 `D7B3` 都没到，**不可能是被它挂起**。
本节前一版（rev3）写的“跑到 `95C3` 后挂起 / 由 `WaitNMIPass_` 解释”是错的，已删除。

所以正确模型是：**FCEUX 的 `UpdateWorld` 可以在 `DrawRoom` 里跨 NMI 帧连续执行；
NMI 照常发生，但主代码不返回 `C0BC` 入口。** 这也解释了为什么 f484 只有
`C0D9_NMI + B3B4_SoundEngine` 两个入口：主线程没有重新进主循环，不是系统空闲。

Rust 侧：`world/update.rs` 的 `uw_*` 顺序执行全部世界件；`frame/engine.rs:337-349`
在一次 `main_loop_iter` 返回后才设置 span，`frame/memory.rs:47-51 iter_wait` 只记账。
`world/elevator.rs:305-306` 的注释“本模型无迭代中途挂起/续跑机制”是真的，但本窗口的
跨帧不是由电梯等待造成的——即使不给电梯加续跑，`DrawRoom` 这段也要按 NMI 边界拆开。

## 3. 门队列 / settle / iter_span_fc 的耦合

| 环节 | Rust 位置 | 语义 |
|---|---|---|
| 门声明 | `world/elevator.rs:308/319/320` → `frame/memory.rs:47-51 iter_wait` | `iter_gates.push(1)`，只记账；例程继续往下跑 |
| 门转 span | `frame/engine.rs:337-349` | 同一个 `main_loop_iter` 返回后，若 `iter_gates` 非空，`iter_span_left=len`；**下一 tick 才进入 span** |
| span 拍 | `frame/engine.rs:334-336` | `iter_span_left -= 1`，不跑 `main_loop_iter`，不续跑被挂起的例程 |
| 迭代收口 | `frame/engine.rs:362-392 settle_iteration` | 门队列排空：落 ScreenOn、兑现 hang 像素、`iter_span_fc` 时补 `inc FrameCount` |
| FC 单增 | `frame/tick.rs:334-340` | `title_chain_iter && gates 非空` ⇒ `iter_span_fc=true`（收口补 inc），否则普通 tick 尾 inc |

⇒ 在 Rust 里“声明门队列的那一拍”已经跑完了 `main_loop_iter` 的**全部**内容；
`iter_gates` 只决定接下来几拍要不要冻结，而不是决定当前拍要不要只跑前缀。
本窗口的 FCEUX 跨帧发生在 `DrawRoom`，没有对应的门可声明，所以把阶段机拨到
`iter_span_left` 也补不出 f484 的房间绘制。

## 4. “完整迭代推迟一帧”的最小变更规格（可写，但应否证）

为回答卡面第 3 条，下面给出字面意义的“整体推迟一帧”规格；它是**反事实规格**，不是建议落地方案。

1. **判定点前移**：把 `world/elevator.rs` 中 `update_elevator` 的触发判定抽成只读函数
   `elevator_transition_pending(mem) -> Option<u8>`，在 `world/update.rs:139` 调用 `uw_elevator`
   之前求值；命中则置 `mem.defer_world_tick = true`，本拍**跳过** `uw_elevator` 与其余世界件。
2. **引擎改点**：`crates/legacy-core/src/frame/engine.rs:337` 的 `else` 分支（当前 `main_loop_iter`）
   前插：
   ```text
   if mem.defer_world_tick {
       mem.defer_world_tick = false;
       mem.set_nmi_status(1);      // 交出本拍，等下一 NMI
       mem.fc_inced_this_tick = true; // 本拍不 inc FC（空拍）
   } else {
       main_loop_iter(&mut mem);
   }
   ```
3. **帧内先后**：NMI 读输入 → 判定 `elevator_transition_pending` → 若真，置旗并跳过本拍世界件 →
   `end_of_tick_gate`（此时 `iter_gates` 为空，走 `settle_iteration`，不产生 span）→ 下一 tick
   正常 `main_loop_iter` 跑完整换区。受影响调用点：`world/update.rs:139`（`uw_elevator`）、
   `frame/engine.rs:337-349`、`world/elevator.rs:240-321`（触发判定与换区体）。
4. **它为什么会让 f820 43→44**：这条规格不是把 `DrawRoom` 按 NMI 边界拆开，而是把换区那一整拍
   **空掉**再重跑；相对当前 Rust，`morphball` 的 f820 之前多了一次环境更新/少了一次时序对齐，
   敌B x 从 43 前进到 44（#491 §2.1 变体二实测：`span_stage_pending` 让出一拍后 f820 仍为 44）。
5. **正确期望值**：FCEUX 在 f820 是 **43**（`morphball_traj_anchor` 金值来源），不是 44。
   因此这条规格的通过条件应写成 `f820==43`，而它预测 44 ⇒ **规格应否证**。
6. **真正能产生 `f482 完整 / f483 前缀 / f484 空 / f485 后缀` 的最小形状**不是“整体平移”，
   而是两段：① 把当前完整拍从 f481 推到 f482（一帧的触发延迟）；② 在 `DrawRoom` 的
   `DrawStruct` 外循环里加“NMI 交出/续跑”游标，使 f483 只画到第一个对象、f484 继续画、
   f485 画完再进 `EndOfRoomObjects/EnemyLoop`。②需要新增可恢复绘制状态（房间指针+对象序号），
   这是本卡建议的后续实现卡；在未实现②之前，单独做①会改变 f820，不能验收。

## 5. 可证伪预测

| 方案 | f482 入口计数 | f483 | f484 | f485 | f820 敌B x | 判 |
|---|---|---|---|---|---|---|
| 当前 Rust | 0/0/0/0（span） | 0/0/0/0 | 1/6/6/2 | 1/6/6/2 | 43 | 基线 |
| 字面“整体推迟一帧”（仅①） | 0/0/0/0 | 1/6/6/2 | 0/0/0/0 | 0/0/0/0 | **44** | 否证 |
| ①+`DrawRoom` NMI 续跑（②） | 1/6/6/2（完整） | 1/6/6/2（前缀，无 D7B3） | 0/0/0/0（CPU 在 DrawRoom） | 后缀（D7B3=1,C0C5=1） | 43（应保持） | 目标 |

判否：
- 若实现②后 f483 仍出现 `D7B3`，说明 `DrawRoom` 没有在 `SetupRoom` 之后交出，②的位置错了；
- 若 f484 出现 `C0BC`，说明主循环提前返回，房间绘制被错误拆成两 tick；
- 若 f820≠43，说明只是在挪整拍，不是按 NMI 边界续跑，回到上一行“字面规格”的失败模式。

## 6. 边界与证据分级

- 三地址表、`uip`、`$2D/$1D/$1E` 为 **A 级**（同一 FCEUX run 的 `registerexec` 现采 + Rust state dump）。
- f483–f485 的 `SetupRoom/DrawRoom/DrawStruct/UpdateAttrib/EnemyLoop` 入口序列与帧边界 PC
  为 **A 级**（`/tmp/pc_e.tsv` sha `30614f57…`、`/tmp/pc_frame2.tsv` sha `f3531232…`，同一影片）。
- “f484 的主代码在 `DrawRoom` 内、不是 `WaitNMIPass_`”为 **A 级**：PC 在 `$EFA8`（`UpdateAttrib`）
  与 `$EA7D`（`DrawRoomObject`）之间，且 f484 的全部入口都是 `DrawStruct/UpdateAttrib`。
- “推迟一帧会移动 f820”为 **B 级**（#491 变体二实测 44；本卡未重新实现该补丁）。
- 本卡只写本文档，`crates/` 零改动；`check` 通过见提交证据。
