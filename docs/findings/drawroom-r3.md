# DrawRoom R3 恢复点：结构行内中段续跑（#509）

> 任务卡：#509。范围：`crates/legacy-core/src/world/room_draw.rs`。默认（`RoomDrawMode::Off`）
> 行为零变化；R3 只在 `ObjectBudget` 交出模式下生效。

## 1. 恢复字段表（R3 = `DrawMetatile` 完成一次 4-tile + `UpdateAttrib` 之后）

| 字段 | 区间/取值 | 写点（asm / Rust） |
|---|---|---|
| `struct_idx` | `0..=255`（结构表下标，`$10` 等价） | 对象环解析后；`draw_room_step` 对象分支 |
| `idx` | 结构流字节索引（行头或元 tile） | 每消费一字节 `+1`（`DrawStructRow` 行头、`DrawMetatile` 元 tile） |
| `work` | `$37/$38` 当前行基址（每行 `+$40`） | `AdvanceRow`（`EF78`） |
| `row_ptr` | 行内下一目标（`+2`/元 tile，行满 `&$1F==0`） | `DrawMetatile` 尾 |
| `counter` | 行内剩余元 tile 计（`$0E`） | 行头 `count` 装载；每元 tile `-1`；行满时 `idx += counter-1` 后清 0 |
| `row_head` | `true`=下一步先解析行头 | 行满换行后置位 |
| `obj_palette` | `$67` 对象调色板 | 对象环解析后 |

不可切点（不落 `mid` 状态）：4-tile 复制中途、`UpdateAttrib` 中途、`DrawMetatile` 边界守卫返回前。

## 2. 续跑判据

- **续跑**（`resume.kind == DrawRoomMid` 且 `cursor.mid.is_some()`）：从 `mid` 继续逐元 tile
  推进；`draw_room_step` 首段消费 `mid`，每步一个 `DrawMetatile` 边界。
- **回退检查点**：`mid == None` ⇒ 从对象边界继续（`room_stream_index` 指向下一对象字节；
  对象分支在**开始时**已 `room_stream_index += 3`，不会重画已完成对象）。
- 结构结束（`0xFF`/越界/流尽）⇒ `mid` 清空、`resume.kind` 复位 `SetupRoomDraw`，下一步读下一对象。

## 3. 先红后绿

- **红**：改前 `DrawRoomCursor` 无 `mid` 字段、`ObjectBudget(1)` 一步跑完整结构；新增测试
  `staged_pauses_mid_struct_then_matches_oneshot` 在改前树上编译失败（字段不存在），且其行为断言
  「中段快照 ≠ 终值」在对象边界路径下不成立。
- **绿**：`cargo test -p legacy-core --lib tests_room_draw_cursor` → **4 passed**
  （`staged_pauses_mid_struct_then_matches_oneshot`、`stepwise_matches_oneshot`、
  `room_draw_mode_binds_and_switches`（按其语义更新为 R3 交出点）、`cursor_roundtrips`）。

## 4. rom 模式 f480–f490 执行表（`--trace rom`，sched=`analysis/verify/473/full-profile/scenario-rust.sched`）

| frame | uip | F345 | F351 | F3AA | F37F | C0BC | C0C5 |
|---|---|---|---|---|---|---|---|
| 480 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 481 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 482 | 0 | 0 | 0 | 0 | 0 | n/a | n/a |
| 483 | 0 | 0 | 0 | 0 | 0 | n/a | n/a |
| 484 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 485 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 486 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 487 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 488 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 489 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |
| 490 | 1 | 1 | 6 | 6 | 2 | n/a | n/a |

- `C0BC/C0C5` 两键 **n/a**：现有 `--trace rom`（`frame/rom_trace.rs`）只导出
  `uip/F345/F351/F3AA/F37F/slots`，不导出这两键；补导出需改 `frame/`（不在 #509 写面）。
- FCEUX 同帧对照 **n/a**：`analysis/` 内无同 key 的逐帧 `C0BC/C0C5` 表（#496 的 pc 表只覆盖
  465–468 且为另一口径），不补 0、不臆造。

## 5. 默认路径零变化

- 同 sched 480 帧状态 CSV：`git stash`（改前）sha `699c4092…3f08b`，改后 sha 同值，`cmp` 相等。
- `morphball_traj_anchor` 1 passed；`capture_seam` 1 passed。
- TAS 2400（`--emu fceux --start 28`）：首分歧仍 f467 `$0405` 5B（emu 0 / rust 0x40），
  compared 2362、diverge 1917。
- `gates/cli.py l4`：172 格 21 match / 151 diff / 0 blocked。

## 6. 完整 / 部分恢复

- **R3 中段续跑：完整**（元 tile 粒度；行头/行满/换行/`idx += counter-1` 全量重演）。
- **未覆盖**：①`C0BC/C0C5` 双键逐帧表（trace 不导出，写面不含 `frame/`）；②FCEUX 同帧对照
  （缺同 key 数据）；③`rom 模式`端到端接线恢复 f482–f485 完整迭代依赖 #505/#502b，本卡只给
  `ObjectBudget` 下的续跑基元。
