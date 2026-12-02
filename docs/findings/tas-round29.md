# TAS 第 29 轮：LagPlan 槽位扩展（slots_mask）实验

日期 2026-12-02。承接 #290 `docs/findings/tas-round28.md`。

## 1. ROM 语义取证（`refs/m1disasm/`）

| ROM 语义 | asm 锚 | Rust 落点 |
|---|---|---|
| 敌槽环：`$50→$00` 每槽 16B，每槽调 `UpdateEnemy` | `UpdateAllEnemies 07:F345` / `UpdateEnemy 07:F351`（`prg7_engine.asm:10673`） | `enemy/slot_cycle.rs::update_all_enemies` |
| 可见性门：status 1|2 且不可见 ⇒ 双返回，**整条 UpdateEnemy 跳过（含 bit6）** | `07:F37F CheckIfVisible` | `enemy_check_if_visible` 的 continue |
| `data05` bit6 每调用翻转一次：`(slot xor FrameCount)&1` | `07:F3AA UpdateEnEnData05Bit6`（`prg7_engine.asm:10734-10748`） | `update_en_data05_bit6` |
| 主循环 `inc FrameCount` 在体尾、NMI 可打断 | `MainLoop 07:C0BC`（`prg7_engine.asm:199-207`） | `engine.rs` 的 FC 回滚（#290 M1） |

## 2. 实现（已实验、未保留门下发）

- `tools/lag_oracle_table.py`：新增 `slot_mask()`/`plan_masks()`（按 emu 页 `data05` bit6 相邻帧翻转推 mask），`LagPlan` 模板加 `masks: &[u8]`；
- 生成的表（`lag_oracle_table.rs`）在实验分支里从 emu 整片页表注入 37 条计划的 masks（f483=`[48,48,63]`、f1902=`[63,63,63]`…）；
- `Manager.enemy_slots_mask` + `engine.rs` 逐拍下发 + `slot_cycle.rs` 按位跳槽（asm F351 未执行同形）。

## 3. 读数（开表 2400）

| 版本 | 首分歧 | 差异帧 |
|---|---|---|
| #290 M1（无 mask） | f486 `$0405` 6 B | 1771/2366 |
| #292 mask 版 | **f485 `$0425` 8 B**（emu 64 / rust 0） | 1773/2366 |

逐槽：f484 六槽全等；f485 emu slot2=0x40/slot4=0x5A，rust slot2=0/slot4=0x1A。

## 4. 结论（判据未达 + 根因）

- **从「相邻帧 bit6 翻转」推 mask 不足以还原逐拍调用次数**：bit6 只反映奇偶，偶数次调用（0 或 2）与 0 次不可区分；f485 的 slot2/slot4 正是这种情况（emu 在本拍有奇数次，页差在 e 段推不出），于是 d 拍 mask=63 仍补不回 e 段的偶数窗。
- 证据还指出第二个变量：**可见性双返回**也会跳过 bit6，页差把「不可见」与「跳过」混为一谈；正确输入应是 cputrace 的**逐槽 `F351` 命中**（每槽一次调用行），而不是页差。
- 因此本卡判据（f486 起六槽 bit6 逐拍相等、f1904 四字节相等）**未达**；已回滚门下发代码（工作树回到 #290 M1），只保留生成器扩展与本文档；下一张卡应把生成器输入换成 `cputrace F351` 并给逐槽计数。
- 回归：工作树 `252ebf2b` + #290 M1；lib 1240 passed；check PASS24/0/3/1；无表 2400 f1861 8B 不变。

## 5. 边界

未改判据/门禁/`FRAME_CYCLES`；实验分支未提交。

## 6. 返工后的收口口径（2026-12-02）

- **本卡不走「Mesen mask 交付」路线**：基准已切 FCEUX，`tools/lag_oracle_table.py` 的 `slot_mask/plan_masks` 与 `LagPlan.masks` 模板只保留为草稿（未生成到编译表、无判据读取、主线 `lag_oracle_table.rs` 无 `masks` 字段）。规则层：现编译表不含 `masks`，引擎/`slot_cycle` 无槽门代码。
- **「为什么这一拍该跑这些槽」的 ROM 级答案**（不是拟合）：`UpdateAllEnemies 07:F345` 每帧按 `$50,$40,$30,$20,$10,$00` 六槽顺序 `jsr UpdateEnemy`；`UpdateEnemy 07:F351` 先存 PageIndex，再对 status∈{01,02} 调 `CheckIfVisible 07:F37F`——不可见时 `pla pla` 双返回，**整条 UpdateEnemy（含 `F3AA` bit6 翻转与 AI）都不执行**；status=00/其他仍执行 `F3AA` 与 JumpEngine。因此逐槽调用序列是「帧号 × 槽状态 × 可见性」的函数，**不能从相邻帧 RAM 页差分反推**（奇偶与双返回混淆），必须用逐调用/逐槽可观测证据（FCEUX 侧等同 `F351` 命中或逐槽 toggle 序列）。
- 结论：本卡在 Mesen 基线下已证明「页差推 mask」不可行（A 级否证，见 §3–§4）；后续实现等 #293 方案用 FCEUX 可观测量重写判据后再做。
