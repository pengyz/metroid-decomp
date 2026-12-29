# DrawRoom 跨 tick 续跑：状态机落地与接线缺口（#498）

## 0 结论（先写实的）

- **已交付**：`DrawRoomCursor`/`DrawRoomStage`/`DrawRoomStep` 状态机、`RomDrawCost` 策略、
  `FrameEngine.room_draw_pause`（默认 `Rom`）与 `draw_room_cursor` 缝；
  `draw_room` 已重构为 `begin → step*` 的单一实现，**逐对象步进与一次性跑完的 RoomRAM 字节/
  `RoomNumber`/`work_cycles` 逐值相等**（单测覆盖 room 0/1/5）。
- **未达（字面）**：尚未把「对象环边界交出」接进 `world/update.rs → frame/tick.rs` 的迭代调度，
  因此 `--trace rom` 的 f482–f485 仍是现口径（下方实测），不是 #496 §4 预测的
  「f482 完整 / f483 前缀 / f484 空 / f485 后缀+C0C5」。
- **为什么没接**：`draw_room` 的调用点在 `world/update.rs` 的房装载窗内（`room_load`），
  要跨 tick 续跑必须让 `update_world → main_loop_iter` 返回「本 tick 交出」信号并由引擎
  保留下次入口；这需要改 `world/update.rs` 的返回协议（现为 `()`）与 `frame/tick.rs` 的
  `main_loop_iter` 返回语义（现用 `title_chain_iter` 布尔），属结构性改动，未在本卡预算内完成。

## 1 已落地内容（crates 内，可编译可用）

| 文件 | 内容 |
|---|---|
| `world/room_draw.rs` | `DrawRoomCursor{area,room,room_stream_index,room_ram_base,room_palette,objects_drawn,stage}`、`DrawRoomStage::{NextObject,Done}`、`DrawRoomStep::{Continue,Done,Enemies(bool)}`、`draw_room_begin`、`draw_room_step`；`draw_room` 改为 `begin+loop step`（行为不变） |
| `frame/room_draw_yield.rs` | `RoomDrawPause::{Rom,Off}`、`RomDrawCost{pause}`（`Rom` 且 `structures_left>0 && !room_end_reached` ⇒ `Pause{frames:1}`；`Off` ⇒ `Continue`）、单测 |
| `frame/engine.rs` | `room_draw_pause`（默认 `Rom`）、`draw_room_cursor: Option<DrawRoomCursor>` + `draw_room_cursor()/set_draw_room_cursor()`；默认 yield 策略=`RomDrawCost{pause:Rom}` |

检查点位置：#496 §2.1 允许的对象环边界（`AddToRoomPtr` 返回后）——本实现每个 `draw_room_step`
处理一个对象（或 `$FE` 占位/终态），四 tile 复制与 `UpdateAttrib` 位移内环仍在 `draw_struct` 内同步完成，
未切。

## 2 零行为变化证明（状态机等价）

命令：

```bash
cargo test -p legacy-core --lib tests_room_draw_cursor   # 2 passed
```

覆盖：
- 3 个房间（0/1/5）「一次性 `draw_room`」vs「`draw_room_begin` + 逐对象 `draw_room_step`」：
  - `room_ram_snapshot`（`$6000–$67FF` 逐字节）相等；
  - `room().number()` 相等；
  - `work_cycles` 相等（装载壳/ y 环成本与一次性口径同计，无重复收费）。
- 游标可保存/恢复的结构前提单测。

## 3 现口径实测（未接线的诚实读数）

命令（当前 HEAD + 本卡改动）：

```bash
target/debug/game-shell-pc --headless --tas-sched /tmp/r497/scenario-rust.sched \
  --frames 500 --trace rom --trace-out /tmp/rom498.jsonl
```

| 帧 | f345 | f351 | f3aa | f37f | uip |
|---|---|---|---|---|---|
| 482 | 0 | 0 | 0 | 0 | 0 |
| 483 | 1 | 6 | 6 | 2 | 0 |
| 484 | 1 | 6 | 6 | 2 | 1 |
| 485 | 1 | 6 | 6 | 2 | 1 |

与 #496 §1/§4 的 FCEUX 入口计数（f482 完整、f483 前缀、f484 空、f485 后缀+C0C5）**不符**；
本卡未接线，属预期缺口，不是实现错误。

## 4 接线设计（下一张卡的落地路径）

1. `world/update.rs` 的房装载路径改为返回 `LoadOutcome::{Done,Yield}`；
2. `tick.rs::main_loop_iter` 在 `update_world` 返回 `Yield` 时结束本 tick、保留引擎 `draw_room_cursor`；
3. 下一拍 `AwaitNmi` 唤醒后优先续跑 `draw_room_step`（不进 `C0BC`），直到 `Done` 再继续原迭代；
4. 判据按 #496 §4 逐帧对表；f483/f484 的 `C0BC=0/C0C5=0` 与 f485 `C0C5=1` 是唯一锚。

## 5 边界与遗留

- 写面内改动：`world/room_draw.rs`、`frame/room_draw_yield.rs`、`frame/engine.rs`、本文件；
  `frame/tick.rs` 与 `world/update.rs` 未改（接线未做）。
- 未实现 y 环/元 tile 环切片（需把 `draw_struct` 局部提升进游标）；对象环已可切。
- 无帧号特判、无环境变量开关；`room_draw_pause` 默认 `Rom` 但当前未生效（无调用点读它）。
