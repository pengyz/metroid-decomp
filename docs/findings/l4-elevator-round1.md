# #408 G1 电梯换区：ROM 逐字段表与复现阻塞

日期：2026-12-05　树：master（HEAD 含 `33578ee6`）　级别：A（ROM 行号）/ A（自录读数）

## 0. 结论（先说阻塞）

- ROM 侧把「换区」钉死了：`ElevatorD8BF ; 07:D8BF` 在电梯 status=5 时调 `IsEngineRunning(dest|$10)`；`IsEngineRunning ; 07:CA18` 在 MR==GameEngine 时跳 `SwitchBank ; 07:CA23`，**`sta InArea` 是这条链唯一的写点**（`refs/m1disasm/SRC/prg7_engine.asm:4824-4860, 2255-2264`）。Rust 对应 `world/elevator.rs::elev_transition`（`elevator.rs:272-330`）。
- **但本卡无法做「改前必红 / 改后复跑」**：用仓库里的 gen1 lua 原样复跑（`analysis/verify/408/elev-watch.lua`），FCEUX 的电梯 `$0320` 在 f1180–f1220 恒 `0x01`（Idle），Samus `$0300`=0、`InArea` 恒 0、`ScrollY` 恒 0 —— **回放根本没有触发电梯**，与参考截图（f1120 armed / f1200 moving / f1300 fading）不是同一过程。先前 #405 记录的「FCEUX 到 1800 仍 0 并进死亡链」同样出自这次不一致的回放，不能当作参考真值。
- 因此本轮只交 ROM 表 + 复现阻塞证据；未改一行代码（改前必红都无法成立）。

## 1. ROM 逐字段表（A 级）

| 地址/字段 | 语义 | 读取/写入点 |
|---|---|---|
| `$0320` Elevator.status | 0 Idle / 2 ScrollXToCenter / 3 Move / 4 ScrollY / 5 Fade(out) / 6 D8BF / 7 Fade(in) / 8 Move / 9 Stop | `UpdateElevator 07:D7B3` JumpEngine（`prg7_engine.asm:4806-4820`） |
| `$032F` ElevatorType | bit7=向上；`$8F`=通往结局 | `D8BF :07:D8BF` 读、`ElevatorMove/D8BF` 用 |
| `$0074` InArea | 目的区（低半字节），**唯一写点** `SwitchBank :07:CA23` | `IsEngineRunning :07:CA18`→`SwitchBank`；调用者 `D8BF` |
| `$0321` 电梯 y | `cmp #$83`→status4；`ScrollY==0`→status5 | `ElevatorMove 07:D83D`、`ElevatorScrollY 07:D870` |
| `$00FC/$00FD` ScrollY | status4 每帧 `ScrollUp/Down`，到 0 才进 fade | `ElevScrollRoom 07:D892` |
| `$00FD`… `$0320` 时间线 | 目的区在 `D8BF` 的 `IsEngineRunning` 同拍写入 | 见上 |

Rust 映射：

- `world/elevator.rs:92-106 update_elevator`（JumpEngine 等价）；
- `:129-153 elev_idle`、`:157-180 elev_scroll_x_to_center`、`:182-212 elev_move`、`:215-229 elev_scroll_y`、`:243-257 elev_fade`、`:272-330 elev_transition`（含 `is_engine_running(dest|0x10)` 等价写 `in_area`）、`:334-352 elev_stop`；
- `:358-413 samus_elevator`、`:437-455 samus_on_elevator_check`。

## 2. 自录读数（A 级，可复跑）

命令与产物：`analysis/verify/408/README.md`；sha 见同目录 `SHA256SUMS`
（`elev-watch.lua 4a653178…08f54`、`fceux-elev-watch.ram.txt 74bd3479…da37f1`）。

| frame | `$0074` InArea | `$0320` 电梯 status | `$0300` Samus status | `$00FD/$00FC` ScrollY |
|---|---|---|---|---|
| 1180 | 00 | 01 | 00 | 00/00 |
| 1200 | 00 | 01 | 00 | 00/00 |
| 1209 | 00 | 01 | 00 | 00/00 |
| 1220 | 00 | 01 | 00 | 00/00 |

对照参考截图 f1120（armed）/f1200（moving）应为电梯已启动；本次回放三帧全 Idle ⇒ 输入/固定点（`sched`/`fx`）与参考那次录制不一致，参考不可信。

## 3. 对卡面的请求

1. **先修回放可复现性**（`tools/scenarios/` 或本 case 的 sched/fx 与参考录制同源），否则本卡任何「改前/改后 14062→?」都不可信。
2. 回放修好后，按 ROM 表核对 Rust 首分歧帧：`elevator.rs` status 迁移帧 vs FCEUX（`$0320` 0→2→3→4→5→6 的逐帧），再定最小修点（游标速度/ScrollY 门/目标区表）。
3. 本卡按「ROM 表 + 复现阻塞」交；是否需要拆「回放可复现性」卡由 PMO 决定。
