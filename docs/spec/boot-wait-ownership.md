# boot 等待点所有权规格：迭代边界由谁拥有（frame vs world）

日期：2026-12-07　HEAD：`6a952b1e`

> 卡面引用的 `docs/spec/boot-iteration-count.md` 在仓库中**不存在**（`ls` 实测 MISSING）。按卡面 §4 的“二选一”，本文件采用**改引** `analysis/verify/338/{fceux_boot_iterations.tsv,rust_boot_iterations.tsv,fceux-boot338.tsv}`，不补写该文件。

## §0 结论

1. **迭代边界必须由 `frame` 独占拥有。** 一次 MainLoop 迭代以 `C0BC` 打开、以 `C0C5 INC $2D` 关闭；只有 `frame` 能关闭/自增。
2. **`world` 只能声明“本迭代还没结束”**，不能直接 push 一个可被下一拍当成“新边界”的队列项，也不能自己 `INC $2D`。
3. 现有 `iter_wait` 把等待放进与“迭代后 span”共用的 `iter_gates`，丢掉了“这个等待属于当前已打开的迭代”这一归属信息。`#424` 的 6 个多计帧（f14/15/16/19/20/28）在 `main_loop_iter` 入口全是 `iter_gates=0`，但 FCEUX 在同一区间没有新的 `C0BC` ⇒ 这 6 帧不该 `INC $2D`。
4. 规格落成一个显式状态机（§4）：`Open → Waiting(n) → Closing → Closed`；同一迭代二次 `close` 直接报错，等待未排空不得 close/INC。

## §1 三类等待站点清单

### 1.1 `iter_wait`（WaitNMIPass / WriteAndWait）

| 站点 | ROM | Rust | 归属 |
|---|---|---|---|
| MoreInit 起点的 ScreenOff 等待 | `MoreInit 07:C81D`（`prg7_engine.asm:1843`）→ `ScreenOff 07:C439`（`:1123`）→ `WriteAndWait 07:C43D`（`:1129`）→ `WaitNMIPass_ 07:C43F`（`:1133`） | `world/room_load.rs:37` `mem.iter_wait()` | **world 声明，frame 拥有** |
| MoreInit 末尾 ScreenOn 等待 | `ScreenOn 07:C447`（`:1142`）→ `WriteAndWait/WaitNMIPass_` | `world/room_load.rs:105` `mem.iter_wait()` | 同上 |
| 队列实现 | — | `frame/memory.rs:50-52` `iter_wait()` push 1 | frame 侧队列 |

### 1.2 `screen_nmi_off` / `screen_on`

| 站点 | ROM | Rust | 归属 |
|---|---|---|---|
| 关 NMI/渲染（含一次 WriteAndWait） | `ScreenNmiOff 07:C45D`（`:1165`） | `world/room_load.rs:118-129` `screen_nmi_off()`；Rust 以同 tick 真寄存器近似 | world 语义；等待由 1.1 的 `iter_wait` 声明 |
| ScreenOn 延迟落影 | `ScreenOn 07:C447`（`:1142`） | `world/room_load.rs:131-146` `apply_deferred_screen_on()`（由门排空触发） | frame 在 close 时兑现 |

### 1.3 门队列入口（bogged / span）

| 站点 | Rust | 归属 |
|---|---|---|
| 掉帧门（NMIStatus 跳过内块） | `frame/memory.rs:56-60` `iter_bogged(n)` push 0 | **frame**（帧预算，不是 world 等待） |
| 门→span 装配 | `frame/engine.rs:282-283`、`:336-338` `iter_span_left = iter_gates.len()` | frame |
| 门消费/收口 | `frame/engine.rs:385-409` `end_of_tick_gate()`；`settle_iteration()` | frame |
| 延后自增判据 | `frame/tick.rs:334-340`（`title_chain_iter && !iter_gates.is_empty()`） | frame（且只对 title 链生效） |

## §2 #424 的 6 个多计帧逐帧解释

数据源：`analysis/verify/338/fceux_boot_iterations.tsv`（FCEUX 的 `C0BC/GoMain/MoreInit/SamusInit` 事件 + `df/emu_fc`）、`rust_boot_iterations.tsv`（Rust `LOOP/GOMAIN/...` + `f/fc`）、`fceux-boot338.tsv`。6 帧取 #424 探针（`/tmp/r424probe/probe.log`）的 `inc_here/gates`。

| Rust f | Rust fc | Rust 事件 | FCEUX 上一 `C0BC`（df,fc） | FCEUX 下一 `C0BC`（df,fc） | 该帧等待归属 | `INC $2D` 应否 |
|---|---|---|---|---|---|---|
| 14 | 06 | LOOP+GOMAIN | 13,14 | 17,18 | 上一迭代体内的 WaitNMIPass（AreaInit→MoreInit 链；`ScreenOff/ScreenOn` 均在 `MoreInit 07:C81D`） | **否** |
| 15 | 07 | LOOP+GOMAIN | 13,14 | 17,18 | 同上 | **否** |
| 16 | 08 | LOOP+GOMAIN | 13,14 | 17,18 | 同上 | **否** |
| 19 | 0B | LOOP+GOMAIN | 18,19 | 22,23 | 上一迭代体内 WaitNMIPass（下一次 GoMain 才进 MoreInit） | **否** |
| 20 | 0C | LOOP+GOMAIN（MoreInit） | 18,19 | 22,23 | 同上；Rust 在本帧才进 MoreInit，FCEUX 的 MoreInit 仍在 df22 | **否** |
| 28 | 0D | LOOP+GOMAIN（SamusInit） | 22,23 | 29,30 | 上一迭代体内 WaitNMIPass（MoreInit 收尾；FCEUX df29 才 SamusInit） | **否** |

- 六帧的 `main_loop_iter` 入口 `iter_gates` 都是 **0**（`/tmp/r424probe/probe.log`）；`title_chain_iter/tci` 也是 false，`title_no_return/tnr` false。因此现有“门队列⇒延后自增”规则覆盖不到它们。
- FCEUX 的 `C0BC` 间隔说明：df13→df17 之间 3 拍、df18→df22 之间 3 拍、df22→df29 之间 6 拍没有新 MainLoop；这些拍是**同一迭代体内的等待**，不能开新迭代，也不能 `INC $2D`。
- 本表把“等待属于上一 C0BC 迭代体”定到 A 级（两侧事件表 + C0BC 间隔）；**具体是哪一个 `jsr` 内的 WaitNMIPass**，现有 338 事件表只到 `C0BC/C114/MoreInit/SamusInit` 粒度，标 B；需下一卡的 `enter/exit` 探针才能把 `ScreenOff/ScreenOn` 的 `jsr` 落点再细分，不能在本卡猜。

## §3 现有实现的所有权缺口

1. `iter_wait()` 只 push 一个 u8 门，**不记录它属于哪个已打开的迭代**。门可以被 engine 当作“本次迭代之后的 span”消费；下一拍 `main_loop_iter` 入口看不到“本迭代仍未结束”。
2. `main_loop_iter` 的自增只检查 `title_chain_iter && !iter_gates.is_empty()`（`tick.rs:334`）和 `title_no_return`（`:338`）——boot 的 MoreInit/AreaInit 链不是 title，故即使同一拍声明了等待也不会延后。
3. `world/room_load.rs` 直接在 world 内调用 `iter_wait`，但 world 不知道 `C0BC` 是否已打开；`frame` 也没有一个“当前迭代打开的 token”可以校验。
4. `screen_nmi_off` 在 Rust 以同 tick 写近似 ROM 的 WriteAndWait；**近似本身没问题**，但它没有把“这一拍属于等待”告知 frame（只靠 MoreInit 的显式 `iter_wait`）。

## §4 所有权规格（可实现的机械规则）

### 4.1 状态与 API（frame 侧）

```text
enum IterState { Closed, Open { waits: u8 } }
// Manager 新增：iter_state: IterState
```

- `frame::open_iteration()`：仅 `Closed` 可调用；`C0BC` 入口调用一次；置 `Open{waits:0}`。
- `frame::request_wait()`：仅 `Open` 可调用；`waits += 1`。**这是 world 唯一可用入口**（替代直接 `iter_wait()`）。
- `frame::close_iteration()`：仅 `Open{waits:0}` 可调用；执行一次 `INC $2D`，置 `Closed`；`waits>0` 时拒绝。
- `frame::request_bogged(n)`：frame 自用的帧预算；与 `request_wait` 同一队列但不改变“迭代是否打开”。

### 4.2 世界侧契约

- `world/room_load.rs:37/:105` 改为 `frame::request_wait()`，不再直接 push gate。
- `world/room_load.rs:118 screen_nmi_off` 与 `:131 apply_deferred_screen_on` 只做硬件语义；如果它们内部的 WriteAndWait 需要一个 NMI，由调用方的 `request_wait()` 表达，world 不自行关闭迭代。
- world 不得 `INC $2D`；当前 world 无此写，保持。

### 4.3 机械规则（防二次结束/漏结束）

| 规则 | 判据 | 违反处理 |
|---|---|---|
| R1 单一打开 | `C0BC` 只在 `Closed` 打开 | debug/测试 `panic`，release 保 fail-loud |
| R2 等待冻结 | `Open{waits>0}` 时禁止 `close_iteration()` | 返回错误/不 INC |
| R3 单次结束 | `Closed` 再 `close` 报错 | 测试断言“同一迭代不得二次结束” |
| R4 门同属 | `request_wait` 只在 `Open` 内有效 | `Closed` 调用 = 编程错误（debug panic） |
| R5 无隐式自增 | 除 `close_iteration` 外无 `FRAME_COUNT+1` 的 boot 路径 | 用 `grep` 门禁/单测钉死 |

### 4.4 与现有 `iter_gates` 的关系

- `iter_gates` 保留作 **frame 内部**的“本迭代剩余等待拍”队列，元素仍可 1/0；但必须由 `IterState` 的 `waits` 计数把关，不能作为“下一迭代是否允许打开”的唯一依据。
- `frame/engine.rs` 的 span 装配只消费 frame 已接受的门；world push 的裸门不再存在。
- `frame/tick.rs:334` 的 title 特例可保留，但不再承担 boot 的边界判定；boot 依赖 `IterState`。


### 4.6 frame 如何读 world 是否在等待（双向接缝）

- `world` 暴露只读等待谓词（不暴露队列、不能关闭迭代）：
  `Manager::world_boot_wait_pending() -> bool`，在 `MoreInit 07:C81D` 的 ScreenOff 等待开始置 true，在 frame 确认最后一次等待门被消费（`iter_state` 回 `Closed`）时置 false。
- `frame` 在 **open 前** 和 **close 前** 各读一次：
  - `open_iteration()`：`if world_boot_wait_pending() { return NoOpen; }`（上一迭代还没等完，不开新的 `C0BC`）；
  - `close_iteration()`：`if world_boot_wait_pending() { return StillWaiting; }`（不 `INC $2D`，不二次结束）。
- `world` 不读/不改 `iter_state`，也不存在 `world.close_iteration()`；它只能通过 `frame::request_wait()` 把自己的等待挂到当前 `Open` 迭代上。
- 这样“谁拥有边界”是单向的：**frame 拥有状态机，world 拥有等待事实**；frame 读 world 的只读谓词，world 不能替 frame 关闭。

### 4.5 落地顺序与预测

1. 加 `IterState` + 四个 API，`crates/` 内自测（不改变现有行为，默认 `Closed` 时等价旧路径）。
2. 把 `world/room_load.rs:37/105` 的 `mem.iter_wait()` 改为 `mem.frame_request_wait()`（或 frame 注入的 trait/回调，避免 world→frame 直接依赖）。
3. `frame/engine.rs` 的 boot 首迭代/span 路径改为先 `open/close`，六帧多计应消失：预测 f14/15/16/19/20/28 不再 `INC $2D`；首 GE 的 `$2D` 从 195 降到 184（与 FCEUX 奇偶对齐）；`f467 $0405` 5B 是否随之清掉**不在本卡断言**（#425 已证相位机制单独不能保 card_e），需另卡验证。
4. 反例：若只把 `iter_wait` 改成“本拍不 INC”而不建立 `Open/Close` token，会出现“等待拍不计数但下一次 close 仍重复计数”或“永久 Open 漏结束”；R3/R4 必须一起落。

## §5 证据与复跑

```bash
# 六帧两侧事件
column -t analysis/verify/338/fceux_boot_iterations.tsv | sed -n '1,45p'
column -t analysis/verify/338/rust_boot_iterations.tsv | sed -n '1,45p'
# #424 探针（临时产物，本卡不复制）
cat /tmp/r424probe/probe.log | grep -E 'f=(14|15|16|19|20|28) '
```

- A：`fceux_boot_iterations.tsv`/`rust_boot_iterations.tsv` 的事件与 `fceux-boot338.tsv` 的 `C0BC` 间隔；`room_load.rs:37/105/118/131`、`memory.rs:50/56`、`engine.rs:282/336/385`、`tick.rs:334` 均为 HEAD `9b41648e` 实读。
- B：六帧的“具体哪个 `jsr` 内 WaitNMIPass”只到 C0BC 区间粒度；下一卡需 enter/exit 探针细分。
- `crates/` 零改动；`gates/cli.py check` PASS25/0/SKIP3/TOLERATED1。
