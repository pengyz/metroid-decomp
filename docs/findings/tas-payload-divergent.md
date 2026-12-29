# #481 5 个 payload_divergent 地址定性（相位 / 真差 / 采样缺口）

> 结论：`$0441` 是**采样缺口**（两侧都有 x=199，Rust 只是缺 f482/f483 状态行）；
> `$0445/$0455` 是**长时间 bit6 反相相位**（f516–675，f676 重新同相）；
> `$0440/$0450` 是**终态位置差**（真差候选，两侧都已停止移动且到 f947 不再变化（f948 emu 已复用为 0x28/0x28（十进制 40/40），Rust f947/f948 缺行））。

## §0 结论表

| 地址 | 语义 | 定性 | 关键证据 | 后续动作 |
|---|---|---|---|---|
| `$0440` | `Ens[4].y` | **真差（终态位置）** | f517 后停止：emu 65 / Rust 63；到 f947 不变（f948 emu 已变 0x28=40） | 先扩 y 写点采样，再判碰撞/门控 |
| `$0441` | `Ens[4].x` | **采样缺口** | emu f482=199、f483=200；Rust 状态行缺 f482/f483 | 补 load/span 帧状态行 |
| `$0445` | `Ens[4].data05`（bit6 相位） | **长停顿相位** | f516–675 共 157 帧中 156 帧 `emu == rust ^ 0x40`；f676 起同值 | 无需改逻辑，等状态采样补齐 |
| `$0450` | `Ens[5].y` | **真差（终态位置）** | f583 后停止：emu 97 / Rust 98；到 f947 不变（f948 emu 已变 0x28=40） | 同 `$0440` |
| `$0455` | `Ens[5].data05`（bit6 相位） | **长停顿相位** | f516–675 共 157 帧：66 帧同值、90 帧 `emu == rust ^ 0x40`；f676 起同值 | 无需改逻辑 |

> `$0405/$0415/$0425/$0435` 已由 #479 判为 `phase_only`，本卡不重复。

## §1 复现与工件

- 参考：`/tmp/p477/emu-traces/frames.jsonl`（2400 帧，sha256 `6f7c616e897116aa97f679aeeb20c7fc3deefcc4b774c274898107a58e074a58`）
- Rust：`/tmp/p477/rust.state.jsonl`（2375 行，sha256 `a6d180dd62e38eefee6fe7a4dd107a0498c1733b1a599321dd0abbdece2a10ea`）
- 报告：`/tmp/p477/report.json`（sha256 `ce5d581ab067b62932feca83b379486f4ef8c21810563ecef43c7bae825a4b67`）
- ROM trace：`/tmp/p481/rom.jsonl`（2400 行，sha256 `a4663a834dddb78be28c154af5308209bd6327f33477d91170f5f637955547f6`）
- 帧轴：FCEUX 腿 f440–620；Rust `--state-out` 覆盖 f1–2400 中的 2375 行（缺 25 行，`report.json` 的 `coverage.rust_missing`）。

## §2 `$0441`：采样缺口，不是“199 只在 Rust 出现”

逐帧表（`$0441 = Ens[4].x`）：

| f | 478 | 479 | 480 | 481 | 482 | 483 | 484 | 485 | 486 | 487 | 488 | 489 | 490 | 491 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| emu | C3 | C4 | C5 | **C6** | **C7=199** | **C8=200** | C8 | C8 | C8 | C8 | C8 | C8 | C8 | C8 |
| Rust | C4 | C5 | C5 | C5 | **MISSING** | **MISSING** | C6 | C7=199 | C8=200 | C8 | C8 | C8 | C8 | C8 |

事实：

1. 两侧都出现 x=199：emu f482，Rust f485；`199` 不是“只在 Rust 出现”。
2. Rust 的 f482/f483 根本没有状态行（`report.json` 中 `rust_missing` 也明确列出 482、483）。#479 的 `$0441` 事件轴把 Rust 的 199 报成 insert，是因为缺行，不是 ROM 多写一次 199。
3. 缺行原因在 **`crates/legacy-core/src/frame/engine.rs:248-255`**：
   ```rust
   let in_span = self.mem.iter_span_left > 0;
   if !in_span
       && !self.mem.title_continuation()
       && (self.phase == BootPhase::PostSpin || self.phase == BootPhase::MainLoop)
   {
       on_spin_exit(&self.mem);
   }
   ```
   `crates/game-oracle/src/bin/rust_screenshot.rs:654` 的 `state_rows.push` 只在 `on_spin_exit` 回调里，
   f482/f483 是 `in_span` tick，整个回调不执行 ⇒ 没有状态行（引擎源码注释也写“span tick 不采、臂内 tick 不采”）。

### §2.1 需扩采样的具体点

- 不在 `rust_screenshot.rs` 里单独修，而是在 `engine.rs:248-255` 的闸门外增加**每 tick 末尾的只读观察回调**（例如 `on_tick_end(&Manager)`），只供 `--state-out` 收集；
- 不能简单把 `state_rows.push` 移出 `on_spin_exit`：同一个回调还负责帧缝快照/渲染，移出会改变显示行为；
- 补采后判据：f482=199、f483=200 两行出现，且 `$0441` 事件序列两侧同为 …198,199,200…。

### §2.2 `$0441` 写点与调用链（ROM 取证）

- 写点：`bank07:FA50` `9D 01 04 STA $401,X`（同段 `FA4E LDA $09`），即 `LoadEnemyPositionFromTemp` 把临时 X 写回 `Ens[4].x`。
- 调用链：`UpdateEnemy 07:F351` → `JumpEngine` 分派 → `CrawlerAIRoutine` → `CrawlerAIRoutine_ShouldCrawlerMove 07:F852`（门值 0 ⇒ 不动）
  → `EnemyBGCollideOrApplySpeed 07:FA1E` → `StoreEnemyPositionToTemp` / `ApplySpeedToPosition 07:FD8F`
  → `LoadEnemyPositionFromTemp 07:FA49/FA50`。
- X 主移动写点：`bank01:8519` `inc Ens.x,x`；外角探径的 X 写点按朝向表（`bank01:84FE` / `bank01:84A7`）。
- 因此 x=198→200 不是“边界夹紧”：两侧都走同一写点、同一门公式；emu 在 f482 有 199，Rust 在 f485 有 199，
  `f482/f483` 只是 Rust 状态行缺失（§2 第 3 条），不能据此判“Rust 夹紧/速度应用不同”。

## §3 `$0445/$0455`：长停顿的 bit6 反相相位

`$0445/$0455` 是 `Ens[4]/[5].data05` 的 bit6（有 `$40` 位），不是位置。
f516 起两侧在这个字段上进入不同相，直到 f676 重新同值：

| f | `$0445` emu/Rust | `$0455` emu/Rust |
|---|---|---|
| 515 | 5A/5A（同值） | 1A/1A（同值） |
| 516 | 1A/18（`^0x40`） | 5A/5A（同值） |
| 517 | 58/18（`^0x40`） | 1A/1A（同值） |
| 582 | 58/18（`^0x40`） | 5A/58（`^0x40`） |
| 676 | 58/58（同值） | 18/18（同值） |
| 677 | 1A/1A（同值） | 58/58（同值） |

统计窗口 f516–675（157 帧）：

- `$0445`：156 帧 `emu == rust ^ 0x40`，1 帧其它；**0 帧同值**。
- `$0455`：90 帧 `emu == rust ^ 0x40`，66 帧同值，1 帧其它。
- f676/f677 起两侧逐帧同值。

### §3.1 判据草案（`crawler_data05_bit6_pause_phase`）

- 事件锚：`first_data05_bit6_divergence_after_pause`（f516）；结束锚：`both_data05_bit6_equal`（f676）。
- 判相位：在一个 160 帧窗口内，两侧值集合只允许 `{0x18,0x58}` / `{0x1A,0x5A}` 的 bit6 取反关系；窗口末两侧同值，且同值后连续 ≥8 帧不再反向。
- 判否：若窗口内出现除 `^0x40` 和同值之外的第三种关系（本次 `$0455` 各有 1 帧，需单独列为边界脏点），或 160 帧后仍不同值，则不判相位，转“真差/采样缺口”。

## §4 `$0440/$0450`：终态位置差（真差候选）

`$0440=Ens[4].y`、`$0450=Ens[5].y`。两个槽在不同的帧停止 Y 移动：

| f | `$0440` emu/Rust | `$0450` emu/Rust | 备注 |
|---|---|---|---|
| 516 | 64/63 | 63/64 | 两侧都还在动 |
| 517 | 65/63 | 63/65 | **slot4 在此停止**（emu65/Rust63） |
| 582 | 65/63 | 96/98 | slot5 仍在动 |
| 583 | 65/63 | **97/98** | **slot5 在此停止**（emu97/Rust98） |
| 584–946 | 65/63 | 97/98 | 逐帧不变（两侧可比到 f946；Rust f947/f948 缺行） |
| 947 | 65/63 | 97/98 | emu 仍为 65/97；Rust 缺行 |
| 948 | **0x28/0x28** | **0x28/0x28** | 房间切换后槽已复用（十进制 40/40），不计入终态 |

同帧核对：x（`$0441/$0451`）、`status`、`health`、`data0A` 在 f517 两侧一致（`$0440` 侧 x=200；`$0450` 侧 x=104）；`ScrollX` 两侧 0。
但 **`ScrollY` 全程相差 1–2**（f500 emu232/Rust230、f517 206/205、f583 127/126、f900 252/250），所以不能把位置差完全归因于对象身份/朝向；相机相位是耦合项。按屏幕坐标粗算：`$0440` 65−206=−141 vs 63−205=−142（仍差1），`$0450` 97−127=−30 vs 98−126=−28（差2），即使扣掉 ScrollY 也不是 0。
两侧写点都是 `bank07:FA4B`（`9D 00 04 STA $400,X`，`bank07:FA49 LDA $08`）；位置更新链是
`CrawlerAIRoutine → EnemyBGCollideOrApplySpeed (07:FA1E) → ApplySpeedToPosition (07:FD8F) → LoadEnemyPositionFromTemp (07:FA49)`。

**定性**：两者是**终态位置差（真差）**：f517/f583 后到 f947 都没有任何回补，且扣除 `ScrollY` 后的屏幕位置仍差 1–2px；不是“同一序列晚采样一帧”能解释的。
需要说清的是：`ScrollY` 的 1–2px 相位是耦合项，后续扩采样必须同时记录 ScrollY，否则单看 y 会误判。当前证据还不足以区分：

- H1：碰撞/边界规则差（Rust 在 y=63/98 提前判失败，emu 在 65/97 判失败）；
- H2：门控更新次数差（同一 y 序列，Rust 少/多走了最后 2–1 次，但到终态没有回补）。

### §4.1 需扩采样 + 最小变更规格（本卡不落代码）

本卡结论是**需扩采样**：现有 `--trace rom` 只记 `f345/f351/f3aa/f37f/uip` 与每槽 `data05/x/x_high`（`crates/legacy-core/src/frame/rom_trace.rs:25-45`），
没有 y 写次数、也没有移动失败种类，因此不能把 H1/H2 二分。下一张实现卡的写面：

- `crates/legacy-core/src/frame/rom_trace.rs`：
  - `:25-32` `FrameRomTrace` 增加 `pub ens_y_steps: [u32; 6]`（每槽成功向下/向上写次数）与 `pub ens_move_fail: [u8; 6]`（末次 `$00`：0=瓦撞、1=离屏回滚）；
  - `:36-49` `to_json_line` 把两字段写进 `slots[i]`（`y_steps`、`move_fail`）；
  - `:67-75` `snapshot` 一并拷贝计数（不清零）；
  - `:82-108` 增加 `note_y_step(slot)`、`note_move_fail(slot, kind)`，保持 `is_enabled()` 早退。
- `crates/legacy-core/src/enemy/motion.rs`：
  - `:596` `enemy_move_one_pixel_down` 成功写 y 后调 `note_y_step(slot)`；`:601-603` 回滚失败前调 `note_move_fail(slot,1)`；`:587-589` 瓦撞失败前调 `note_move_fail(slot,0)`；
  - `:552` 的 `enemy_move_one_pixel_up` 对称加同一对 hook；
  - hook 只在 `trace` 已 enable 时运行，默认帧输出字节不变。
- 帧内先后：`CrawlerAIRoutine` 的 `crawler_ai` 内主移动/外角探径（`enemy/crawler.rs:119-161`）→ `UpdateEnemyCommon`，所以在写点内部计数即可；`snapshot()` 在下一帧头取上一 tick 累计，与 `state_row` 同相位。

判定与可证伪预测：

- **P1（H1 碰撞规则差）**：若 f514–520 中 emu 的 `ens_y_steps[4]` 比 Rust 多 2、`ens_y_steps[5]` 少 1，且失败种类在 y=64/66 与 63/65 处不同，则 H1；改 `enemy_move_one_pixel_down` 的碰撞判定后，两槽终态 y 应相等（`$0440=65`、`$0450=97`），且不改变 f517 前序列。
- **P2（H2 门控次数差）**：若两侧 `ens_y_steps` 相同、但 emu 在 y=65/97 停、Rust 在 63/98 停，则 H2；此时要看 `f351` 每帧次数与 `crawler_move_gate` 输入 FC，不能改 crawler 写点。
- **否证**：若扩采样后两侧 `y_steps` 与失败种类完全相同、终态 y 仍差，则本卡 H1/H2 都被否证，应转“采样相位+相机 ScrollY 耦合”并重开卡；不得按 f517/f518 写特判，也不得直接改 `crawler.rs:119-154`。

## §5 边界

- 只写本文件；`tools/`、`crates/` 零改动。
- 使用现有 `/tmp/p477` 的 2400 帧状态，不覆盖用户 playthrough；f948 起槽已被新房间复用（emu 显式 0x28/0x28=40/40），不作为终态证据。
- `$0445/$0455` 的“1 帧其它”是边界脏点，未据此改判；若后续扩采样出现更多非 `^0x40` 帧，应重开定性。
- `gates/cli.py check` 目标 PASS25/0/3/1。
