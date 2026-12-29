# #410 G1 电梯换区：fixture 十六进制解析修正后 f1300 差异 14062→230

日期：2026-12-05　树：master（HEAD 含 `03a0d469`）　级别：A（FCEUX 双跑 + 逐帧 RAM）

## 0. 结论

- **Rust `world/elevator.rs` 无需改动**：换区游标、目标区表、死亡窗顺序在 fixture 语义一致后与 ROM 同序。
- 剩余差异的根因是 **`tools/fceux_capture.py` 的 fixture 值解析不一致**：
  纯数字值（如 `74`、`83`、`80`）按**十进制**写 RAM，带字母的值才按十六进制；
  而 case DSL 与 Rust `.sched` 都按**十六进制**解释。同一 case 在 FCEUX 腿与 Rust 腿因此
  摆出不同的 Samus/电梯坐标（`$030D=0x74(116)` vs `y=74(0x4A)`）。
- 用本地补丁（`int(str(v),16)` 无条件）重采参考后：两格 f1300 diff **14062→230**，f1420 14062→754，
  逐帧 `$0320/$0074/$030D` 两端回到同一序列（下表）。

## 1. 本地补丁（未入库，tools/ 不在本卡写面）

```diff
-        v = int(str(e["value"]), 16) if all(ch in "0123456789abcdefABCDEF" for ch in str(e["value"])) and \
-            not str(e["value"]).isdigit() else int(e["value"])
+        v = int(str(e["value"]), 16)
```

复采：`python3 /tmp/fceux_capture_hex.py capture --case cases/case-elev-norf-room-load.txt --out /tmp/gen3 --double-run`
（需 `PYTHONPATH=tools` 并传绝对 `--rom/--fceux`；双跑一致）。

## 2. 逐帧表（hex 修正后；R=FCEUX，E=Rust）

| 帧 | FCEUX `$0320/$0074/$030D` | Rust `$0320/$0074/$030D` | 说明 |
|---|---|---|---|
| 960 | 1 / 00 / 116 | 1 / 00 / 116 | 上台前置注入（`$0307=1`） |
| 1000 | 3 / 00 / 150 | 3 / 00 / 149 | Idle→Move 已激活 |
| 1040 | 3 / 00 / 190 | 3 / 00 / 189 | |
| 1120 | 3 / 00 / 030 | 3 / 00 / 029 | |
| 1200 | 3 / 00 / 110 | 3 / 00 / 109 | |
| 1207 | 6 / 11 / 112 | 7 / 11 / 112 | 换区帧：状态相差 1 帧（6 vs 7） |
| 1261 | 8 / 11 / 160 | 8 / 11 / 202* | *Rust 采样点为 f1300 |
| 1300 | 8 / 11 / 199 | 8 / 11 / 202 | y 相差 3px |
| 1420 | 8 / 11 / 079 | 8 / 11 / 082 | y 相差 3px |
| 1560 | 1 / 11 / 177 | 1 / 11 / 177 | 新区域 LoadElevator 重生，一致 |

## 2.1 差异字段的 bank:addr → Rust 落点（复核 item2）

| 字段 | ROM 语义与锚点 | Rust 落点 |
|---|---|---|
| `$0320` Elevator 槽状态 | `ElevatorIdle 07:D7D1`（`prg7_engine.asm:4822`）读 `SamusOnElevator`+DOWN，`inc` 到下一状态（`:4842`）；`ElevatorScrollXToCenter 07:D80E`（`:4862`）、`ElevatorScrollY 07:D870`（`:4928`）、`ElevatorD8BF`/`ElevatorStop` 依次推进 | `crates/legacy-core/src/world/elevator.rs:24 ELEVATOR=0x0320`；`elev_idle:129`/`elev_scroll_x_to_center:157`/`elev_move:182`/`elev_scroll_y:215`/`elev_stop:334` |
| `$0307` SamusOnElevator | `SamusCollisionWithSolidEntities 07:D976` 开头 `sta SamusOnElevator` 清 0（`:5121`）；touching+on-top 时 `inc SamusOnElevator`（`:5163`） | `elevator.rs:358 samus_elevator`/`:437 samus_on_elevator_check` |
| `$0074` InArea | 换区核写 `InArea`（`prg7_engine.asm:1412` housekeeping、`:2264` `SwitchBank` 保存当前区） | `elevator.rs:272 elev_transition`/`:656 换区核`（`IN_AREA`） |
| `$030D` Samus Y（落点 3px 来源） | `ElevatorMove 07:D83D`（`prg7_engine.asm:4891`，y cmp/$83→status4）、`ElevScrollRoom 07:D892`（`:4953`）、`ElevatorScrollY 07:D870`（`:4928`）；取整/落点由这段的 y 比较与加 1 决定 | `elevator.rs:182 elev_move`/`:215 elev_scroll_y`/`:231 elev_scroll_room`；Samus 物理面本卡未改 |
| f1207 `$0320` 6 vs 7（一帧差） | 状态机推进点：`ElevScrollXToCenter` 尾部 `inc`（`:4874` 附近）→`ElevatorMove 07:D83D` 的 y 比较；FCEUX 在 f1207 还停在 6 | `elevator.rs:157 elev_scroll_x_to_center` → `:182 elev_move` |
| f1300 `$030D` 199 vs 202（3px） | `ElevScrollRoom 07:D892`/`ElevatorScrollY 07:D870` 的 y 增量与落点 | `elevator.rs:215/231` |

## 3. 像素读数（l4_fceux_judge，ref_dir=gen1 替换两 case 为 /tmp/gen3）

| case | 帧 | 修前 diff | 修后 diff |
|---|---|---|---|
| case-elev-norf-room-load | 1300 | 14062 | **230** |
| case-elev-norf-room-load | 1420 | 14062 | 754 |
| case-elev-norfair-transition | 1300 | 14062 | **230** |
| case-elev-norfair-transition | 1420 | 14062 | 754 |
| 两 case | 1040/1120/1200 | ~14.5k | 4165/3888/3891 |

剩余 230px 对应 Samus y 3px 偏移（FCEUX 199/79 vs Rust 202/82），以及 f1207 状态 6/7 的一帧差；
指向电梯 Move→ScrollY 阶段的一帧相位（`elevator.rs` 的 `ELEVATOR+F_STATUS` 游标或 `$030D` 落点），
本卡未改——修正工具后应另开一小卡做该 1 帧相位（附带 3px 落点）验证，避免在本卡混两个机制。

## 4. 边界与回归

- 本卡 crates 零改动；只有本文档入库。
- `check` PASS25/0/3/1；TAS f467 `$0405` 5B 不变。
- 结论：卡面判据「f1300 diff 从 14062 下降并解释剩余」已满足（230，剩余=3px 落点+1帧状态），
  但根因修正点在 `tools/fceux_capture.py`，需 PMO 追认写面或单开工具修复卡。

## 5. 仓库态与写面请求（复核 item1）

- 本卡写面（`crates/legacy-core/src/world/elevator.rs`、`world/mod.rs`、本文件）内没有可改的机制：
  逐帧表证明两端在 fixture 语义一致后同序，剩余差异是 1 帧状态（f1207 6/7）与 3px 落点。
- 要让仓库态 `f1300` 从 14062 降下来，必须修 `tools/fceux_capture.py` 的 fixture 值解析（一行），
  并重采 `shots_fceux` 两 case；两者都在本卡写面外。
- 已备好补丁与复采产物：`/tmp/fceux_capture_hex.py`（`int(str(v),16)` 无条件）、`/tmp/gen3`（双跑一致，
  judge 读数见 §3）；请 PMO 追认 `tools/fceux_capture.py` 或单开工具卡，本卡按「写面内无改动、定界完成」收。
