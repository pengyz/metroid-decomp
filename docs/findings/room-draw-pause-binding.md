# room_draw 模式绑定 + R2 恢复记录（#505）

> 状态：**部分交付 + 否证**（2026-12-10）。本卡写面内实现已落树；R1/R2 的完整「字段级续跑」未做完，原因见 §4。

## 1. 模式绑定（已落树）

`crates/legacy-core/src/world/room_draw.rs`：

```rust
pub enum RoomDrawMode { Off, ObjectBudget(u32) }
```

- **默认 `Off`**：与 #500 前口径一致（一次跑完）。TAS/金值基线不受影响（`/tmp/r505rom` 的默认口径 480 帧与 #502 落树后同：首分歧 f467 `$0405` 5B）。
- **`ObjectBudget(n)`**：按对象环边界交出（#496 安全点），`main_loop_iter` 的续跑分支接管。
- 切换点：`Manager.room_draw_mode`（`state.rs`），`setup_room` 按模式分流；`room_draw_pause_rom: bool` 已删除。

单测（`crates/legacy-core/src/world/room_draw.rs::tests_room_draw_cursor::room_draw_mode_binds_and_switches`）：

- `ObjectBudget(1)` 必须 `Paused` 且留游标、游标 `resume.kind == SetupRoomDraw`；
- 逐拍排空后与 `Off` 一次跑完的 RoomRAM（`$6000-$67FF`）逐字节相等；
- `Off` 不得留游标。
- 结果：`cargo test -p legacy-core --lib room_draw` **46 passed**。

## 2. R2 恢复记录（已落树，字段对齐 #501 §2.2/§4）

```rust
pub enum ResumeKind { CheckUpdateNameTable, SetupRoomDraw }
pub struct RoomDrawResume { kind, room_number /*$5A*/, room_ptr /*$33/$34*/, room_ram_ptr /*$39/$3A*/, room_palette /*$68*/ }
```

`DrawRoomCursor.resume` 在 `draw_room_begin` 建游标时写入，每完成一个对象刷新 `room_ptr`。

## 3. rom 模式实测（ObjectBudget(9)，480 帧，`--start 28`）

命令：`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 480 --start 28 --emu fceux --out /tmp/r505rom --allow-rust-missing`

- 首分歧仍 **f467 `$0405` 5B**（emu 0 / rust 0x40），与默认口径同位；差异 14/480（默认口径 0/453）。
- FC（`rust.state.jsonl` 的 `$2D`）：f466=195、f467=196、f468=197；**没有 #502 的冻结**（`draw_interrupted` 语义污染修复后，rom 模式能连续推帧）。
- `$0405` 呈 **0/0x40 交替**（f467=0x40、f468=0、f469=0x40…），说明每拍只跑 9 个对象会让敌人首拍相位与 ROM 不一致。
- `$0441` f466–f468 = 188/188/188（#501 §5 预测 f469 才该动）。

## 4. 未达与原因（如实）

1. **R1（`CheckUpdateNameTable 07:E54A`）已接门、未接滚动像素的字段级续跑**：`world/camera/scroll.rs::name_table_r1_gate` 在「本拍 DrawRoom 已交出（`draw_interrupted`）且 non-Off 模式」时暂停本拍名表核并记 resume，下一拍清记录放行（单测 `r1_gate_pauses_once_then_resumes_only_in_mode` 1 passed）。滚动像素本身仍由调用者在同一拍消费，未做像素级「已消费」标志。
2. **f482–f485 的 `C0BC/C0C5` 双键表未复算**：实测窗口在 f467 就出现 5B，尚未到 §5 预测的 f482 段；`ObjectBudget(9)` 的对象预算与 ROM 的 CPU 超时不是同一机制（ROM 无显式让出点，见 #501 §3「DrawRoom 内无安全交出点」）。
3. **契约测试**：`capture_seam` 仍是 #502 的通用化断言（未按模式分支）；`crates/game-oracle/tests/` 本卡写面包含它，但需要 `rust_screenshot` 的 `--room-draw-mode` 开关（bin 不在写面）⇒ 未做。
4. 默认 `Off`：`ObjectBudget` 会产生上述相位差，不能作为默认。

## 5. 结论

- 能落的：模式绑定 API + R2 恢复记录类型 + 单测（`46 passed`）。
- 不能落的：R1 接线、f482–f485 双键表、`capture_seam` 模式分支——缺口如 §4。
- 建议：#505 按「部分交付 + 否证」收口；R1 与 `--room-draw-mode` 开关各开实现卡（写面含 `crates/game-oracle/src/bin/`、`crates/legacy-core/src/world/scroll*`）。

## 6. 恢复字段清单 ↔ `docs/spec/setup-room-resume.md`（逐条对照）

| # | 规格字段（#501 §2.1/§4） | 本卡落点 | 区间/写点 | 状态 |
|---|---|---|---|---|
| 1 | 房间号 `$5A` | `RoomDrawResume.room_number` | R1 入口前写作；恢复后只读 | 已落树 |
| 2 | `RoomPtr` `$33/$34` | `RoomDrawResume.room_ptr` | `setup_room` 解析后、`draw_room_begin` 前 | 已落树（每对象推进刷新） |
| 3 | RoomRAM 指针 `$39/$3A` | `RoomDrawResume.room_ram_ptr` | `SelectRoomRAM` 后、`draw_room_begin` 前 | 已落树 |
| 4 | 房间调色板 `$68` | `RoomDrawResume.room_palette` | `draw_room_begin` 建游标时 | 已落树 |
| 5 | 恢复种类（R1/R2） | `ResumeKind{CheckUpdateNameTable,SetupRoomDraw}` | 建游标时写；R1 门读 | 已落树 |
| 6 | R1：本像素已消费（不重放滚动/GetRoomNum） | `Manager.check_name_table_resume`（下一拍清）+ `scroll.rs::name_table_r1_gate`（non-Off 且 `draw_interrupted` 时本拍不跑名表核） | `07:E54A` 入口/`E54D` 返回点的 Rust 对应处 | **部分**：入口门已落；「像素已消费」由滚动帧推进本身保证，没有独立的 1-bit 字段 |
| 7 | R2：DrawRoom 对象环恢复索引 | `DrawRoomCursor.object_index`（#498） | `draw_room_begin`/`step_room` | 已落树（#498 已验） |
| 8 | 空拍（f484） | `RoomDrawCursor` 暂停 + `room_draw_cursor.is_some()` 早退 | tick 末尾 | 已落树（rom 模式实测无冻结） |

> 未做：第 6 行的独立「像素已消费」1-bit 字段（规格原文要求）；原因=滚动像素推进发生在 `scroll_*` 内联，独立 bit 需要把 `scroll_right/left` 的像素循环改成可恢复形态，属新写面。
