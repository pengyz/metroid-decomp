# #408 G1 电梯换区：ROM 逐字段表与复现阻塞

日期：2026-12-05　树：master（HEAD 含 `33578ee6`）　级别：A（ROM 行号）/ A（自录读数）

## 0. 结论（按复核更正）

- ROM 侧换区链：`ElevatorD8BF ; 07:D8BF`（status=5）→ `IsEngineRunning ; 07:CA18` → `SwitchBank ; 07:CA23` 的 `sta InArea` 是**电梯换区路径上**写 `$0074` 的点；`$0074` 另有开局 housekeeping 写点（`07:C42C` 附近，`lda #$00 ;_id_AreaInit` → `sta InArea`，`prg7_engine.asm:1407-1412`）。Rust 对应 `world/elevator.rs::elev_transition`（`elevator.rs:272-330`）。
- **回放与参考一致（按复核更正）**：复核用同一份 lua 只改输出路径复放，f1120/f1200 截图与 `shots_fceux/gen1/*` **逐字节相同**（sha `3c4f842b…` / `e702c48c…`）⇒ 「参考不可信/回放不可复现」撤回。真实情况是 **本 case 的 fixture 没有造出「Samus 站上电梯并按 down 激活」**（`$0307 SamusOnElevator` 无 fixture，900/920 只写 `$0320/$032F/$032D/$032E/$0323/$030E/$030D/$0308`），所以参考图本身就是 Idle 状态。
- 因此 #405 记录的「FCEUX f1200–1800 仍 `InArea=0`」是真实读数，但根因在 **case fixture 未触发电梯**，不是采集/回放缺陷。要修的是 case（加 `$0307=1` 或补「按 down 上台」前置），不在本卡写面。
- 本卡未改代码（改前必红仍不成立：参考侧不是换区过程）。

## 1. ROM 逐字段表（A 级）

| 地址/字段 | 语义 | 读取/写入点 |
|---|---|---|
| `$0320` Elevator.status | 0 Idle / 2 ScrollXToCenter / 3 Move / 4 ScrollY / 5 Fade(out) / 6 D8BF / 7 Fade(in) / 8 Move / 9 Stop | `UpdateElevator 07:D7B3` JumpEngine（`prg7_engine.asm:4806-4820`） |
| `$032F` ElevatorType | bit7=向上；`$8F`=通往结局 | `D8BF :07:D8BF` 读、`ElevatorMove/D8BF` 用 |
| `$0074` InArea | 目的区（低半字节）；**电梯换区路径上的写点** `SwitchBank :07:CA23`（另有开局 housekeeping 写点 `07:C42C`，`prg7_engine.asm:1407-1412`） | `IsEngineRunning :07:CA18`→`SwitchBank`；调用者 `D8BF` |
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

复核已证：同一 lua 复放的 f1120/f1200 截图与参考逐字节相同 ⇒ 上表就是参考过程本身的读数；电梯停在 Idle 是 fixture 缺 `$0307`（未激活），不是回放差异。

## 3. 对卡面的请求（按复核意见更新）

1. **给 cases/ 写面或另开 fixture 卡**：在 `cases/case-elev-norf-room-load.txt` 补 `$0307=1`（或补「按 down 上台」前置），使 `$0320` 真正走 0→2→3→4→5→6；修好后再看两格 f1300。
2. fixture 修好后，按 ROM 表逐帧对齐 `$0320` 迁移帧与 `$0074 0→0x11` 的帧号，再定 `elevator.rs` 最小修点。
3. 本卡按「ROM 表 + fixture 未激活定界」交；是否扩写面或拆卡由 PMO 决定。
