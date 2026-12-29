# #154 过门方向：竖滚门「房间已居中」缺续步（+ 双向回退现象未能复现）

> 2026-11-27，承宇。本文件分两栏记录：**已证实**（A 级，ROM 字节/asm/同帧对拍）与
> **未证实/假设**（不得据此改判定规则）。结论一句话：
> 修好的是「门已居中时 `$56` 少写一段、导致滚屏方向按竖向走」的**方向码缺陷**；
> 用户报告的「第二房间向右过门回到第一房间」**没有在真实路径上复现**，row14 整行扫描全部正确。

## 1. 已证实：ROM 的竖滚门居中续步（A 级）

锚点：`refs/m1disasm/SRC/areas_common.asm:1317-1412`（`SamusEnterDoor`）。

- 竖滚分支（`$57=4`）在 `ScrollY==0`（房间已居中）时跳到 `L8B6D`：
  1. `SetDoorEntryInfo(X=4)`：`$57=4`、`$56=$84`、`$59=$12`、`$58=($58<<4)|status`、`status=sa_Door(5)`；
  2. `jsr VerticalRoomCentered($E21B)`：`ScrollY!=0` 直接退；否则清
     `ScrollBlockOnNameTable3`/`ScrollBlockOnNameTable0`，`X = Samus.x.bit7 ? 1 : 2`，
     `ToggleScroll`（`ScrollDir ^= 3`、`MirrorCntrl ^= 8`）并 **写 `$56 = X`**；
  3. `txa` 后再进 `SamusInDoor`，`ora #$80` ⇒ 最终 `$56 = X|$80`（`$81` 或 `$82`）。
- 净效果：竖门但房间已居中 ⇒ 实际按**水平**滚一次；`$84` 只是中间态，不是终态。

Rust 旧实现（`crates/legacy-core/src/samus/physics.rs` 的 `samus_enter_door`）只做第 1 步，
`ScrollY==0` 仍把 `$56` 留在 `$84`。`crates/legacy-core/src/world/update.rs` 的
`scroll_door` 对 `$56` 只 match 1..4，于是 `$84` 走到 `scroll_up`——相机朝**上**查地图格，
而不是按门所在边水平滚。

### 同帧对拍（emu vs rust，lordtom TAS 4000 帧）

装置（两侧分别采集，`tas_replay_diff` 只支持 `$0100-$07FF`，零页不可比）：

- emu：`/tmp/r154c/scenario-mesen.txt`（`watch_range 0048-005A ens`、`watch 0014 Joy1Status`）
  → `python3 tools/scenario_run.py run /tmp/r154c/scenario-mesen.txt --timeout 1800`
  → `analysis/traces/tas-lordtom-metroid-100p-4000.frames.jsonl`（4000 行，77.6 s）。
  `w.ens` 是 19 字节 hex，顺序 `$48..$5A`：`[1]=$49 ScrollDir`、`[7]=$4F MapPosY`、
  `[8]=$50 MapPosX`、`[14]=$56 DoorEntryStatus`、`[15]=$57 DoorScrollStatus`、`[18]=$5A RoomNumber`。
- rust：把 `/tmp/r152/scenario-rust.sched` 的 `joy <frame> <hex>` 转成 script 区间
  （位序 RLDUTSBA：0x01 RIGHT / 0x02 LEFT / 0x04 DOWN / 0x08 UP / 0x10 START / 0x40 B / 0x80 A）
  → `target/debug/game-shell-pc --headless --script /tmp/tas4000.txt --frames 4000 --state-out /tmp/tas4000_after.csv`。

关键窗口（`$56`，emu / rust）：

| 帧 | 1878-1883 | 1884 | 1885 | 1886-1901 | 1902 | 1903 | 1904 | 1905 |
|---|---|---|---|---|---|---|---|---|
| emu | 0 | **129** | **129** | 129 | **1** | 1（落 Room18 @(7,14)） | 1 | 1 |
| rust 修前 | 0 | 0 | 0 | **132** | 132 | 132 | 4 | 1（落 Room18，晚 2 帧） |
| rust 修后 | 0 | 0 | 0 | **129** | **129** | 129 | 1 | 1（落房时点不变） |

聚合（4000 帧，逐帧同址）：

| 指标 | 修前 | 修后 |
|---|---|---|
| `$56` 不一致帧 | 31 | **12** |
| `$5A`（房号）不一致帧 | 162 | **66** |
| `$57` 不一致帧 | 3 | 3（`f1552`、`f1884-85`，同族时序） |

`$5A`（房号）的计数**必须带口径**，否则不同人复算会得出不同数字（本次评审已出现：
提交写 66、验收方复算 36，差异全部来自口径，不是数据）。逐口径实测（同一份
`analysis/traces/tas-lordtom-metroid-100p-4000.frames.jsonl` + `/tmp/tas4000_after.csv`，
4000 帧双方齐全）：

| 口径 | 定义 | 修后帧数 |
|---|---|---|
| A（全帧，本卡主口径） | 双方都存在该帧即计入，含 `$F0/$F1/$F2/$F3/$F4/$FF` 载房尾相位 | **66** |
| B（只算已落定） | 只统计双方都已落定到合法房号（`<$F0`）且不等的帧 | **0** |
| C（emu 已落定） | emu `<$F0` 且两侧不等的帧 | **15** |
| D（任一侧已落定） | 至少一侧 `<$F0` 且两侧不等的帧 | **28** |

⇒ 「修后还有没有落错房」的判定口径是 B/C（0 / 15）；15 帧全部是
「emu 已落定、rust 仍在 `$FF/Fx` 载房尾」的相位段，没有一帧是两侧都落定却不同。
A=66 只说明「载房尾值的出现在时点上错位」，不是落错房。复算命令：
`python3 - <<'PY'`（读上面两个文件，按口径分组计数）——脚本片段见 §6 最后一条。

- 修后剩余 `$56` 不一致全部是 **门进/出门 ±1–2 帧时序**（f1552/f1570/f1700-1701/
  f1731-1732/f1884-1885/f1902-1903），没有一帧是「方向码写错」。
- 房号变化序列两侧一致：emu `9→23(2,14)→8(1,14)→9(3,14)→20(4,14)→19(5,14)→24(6,14)→18(7,14)→20(8,14)→25(9,14)`；
  rust 修后同样序列（时点差 0–1 帧；末段见 §4）。
- **复跑前必须重建二进制**：`cargo build -p game-shell-pc`。只跑 `cargo test` 不会重建
  shell，用旧的 `target/debug/game-shell-pc` 会得到「修复前后产物逐字节相同」的假结论
  （本次已踩到，产物 `/tmp/tas4000.csv` vs `/tmp/tas4000_after.csv` 曾 `cmp` 相同）。

## 2. 已证实：`reference/seed/` 没有 `area*_doors` 表

门记录不在冻结投影里，而在房间流中：`refs/m1disasm/SRC/brinstar/rooms.asm`。
门记录形 `.byte re_Door, $A0|(side<<4)|doorType`（side 0=右、1=左；房间标签是十六进制）。
开局链：`Room09`(3,14) 无门 → `Room14`(4,14) 无门 → `Room13`(5,14) 仅右门 Blue →
`Room18`(6,14) 左右双 Blue → 右邻格 (7,14)=`0x12`=Room12。

## 3. 已证实（负结果）：row14 整行「向右过门」没有回退（已固化成仓库内用例）

判据与装置已入库，第三个人一条命令可复跑：
`cargo test -p legacy-core --lib row14_right_door`（用例
`world/tests.rs::row14_right_door_matches_world_map_for_every_cell`）。

- 覆盖：世界图 row14 每个非空格 `x`（实测 ≥20 格，含同房横跨两格的 `0x1E@(19,14)/(20,14)`），
  从该房 `(x,14)` 的右门出发，断言落房 == 世界图 `(x+1,14)`、`MapPosX=x+1`、`MapPosY=14`；
  右邻格为 `$FF` 的格（如 `0x04@(11,14)`）断言**不得换房**。
- 装置只合成一样东西：把 Samus 摆进该房门格（右门 `x=$F0`、左门 `x=$08`）；门对象由
  `draw_room` 按房间流装载，`$58` 由瓦碰检出、`SamusEnterDoor` 写方向码、`ScrollDoor`
  两调/帧滚屏、`GetRoomNum` 查真实 WorldMapRAM、`SetupRoom` 载房全走引擎。
- 结果：**每一格的落房都等于世界图右邻格，没有一次回退**（如 `0x13@(5,14)→0x18@(6,14)`）。
- 早期手工 headless 扫描（`--start-room/--start-map` + `1-2500 RIGHT`，产物 `/tmp/row14_sweep.txt`）
  结论相同；那套序列前段（约 f466/f469）有注入相位噪声，判读只看注入后的载房。
  因 `/tmp` 不入库，**判据以本条用例为准**。

⇒ 用户描述的「第二房间向右过门回第一房间」**不是简单横向右门链的房号表错位**。
未复现不等于不存在：缺的是那一对具体房间（房号/门号/进入方向）。

## 4. 未证实/假设（不得据此改判定）

- **假设 H1**：用户现象来自竖门（或竖门与横门相邻）的房间对——`$56=$84` 让
  `scroll_up` 去查 `MapPosY-1` 的格子，若该格恰好是来路房号（竖向相邻的上一房），
  表现就是「过门回到上一房」；`$56` 修成 `$81/$82` 后按门所在边水平滚。
  状态：**机制可解释，但该房间对未取证**（本次没有再抓一次带房间对的 emu 对拍）。
- **假设 H2**：`$56` 修好后仍存在门进/出门 ±1–2 帧时序差，可能来自 `$58` 检测相位
  或 `DoorDelay` 递减起点，与方向无关；状态：**仅见差异，未定位**。
- TAS 后段（f2584 起）`$50` 逐帧不一致属于**回放相位漂移**：修后 rust 的 Samus x
  从 f2034 起比修前早 1px，到 f2584 提前触发一次右滚（(9,14)→(10,14)），
  而同一帧两侧输入仍有一帧相位差（f2588-91 DOWN/UP/RIGHT 错位）。这不能当
  「房号逻辑错」的证据，也不能当「修后有回归」的证据——`$56/$5A/$57` 的窗口数据才可判。

## 5. 修复与不变式

- 修复点集中在 `crates/legacy-core/src/world/update.rs::uw_samus_enter_door`（写面内；
  `samus/physics.rs` 未动，底层单测契约不变）：记 `before` → 调 `physics::samus_enter_door`
  → 读 `after`；仅当 `before==0 && after&0x80!=0 && after&0x7F==4 && camera.scroll_y()==0`
  时调 `vertical_room_centered`（既有函数，含 `ToggleScroll`）并把 `$56` 写成 `X|$80`。
- 测试（`crates/legacy-core/src/world/tests.rs`）：
  - 语义面：`vertical_door_while_centered_toggles_scroll_and_writes_horizontal_code`、
    `vertical_door_while_centered_left_half_writes_left_code`、
    `vertical_door_not_centered_keeps_vertical_code`（负例：`ScrollY!=0` 保持 `$84/$83`、`ScrollDir` 不动）。
  - 房链面（本卡清单第 4 条）：`room_chain_right_door_passes_to_next_map_cell_and_never_returns`——
    正向 `0x13(5,14) → 0x18(6,14) → 0x12(7,14) → 0x14(8,14)`；同房连续两次进门都稳定落
    `0x12@(7,14)`；反向 `0x12 → 0x18 → 0x13`；每条边同时断言落房号、地图格、
    「不得等于来向房/原房」，横向链不得改 `MapPosY`（旧方向码缺陷会减 1）。
  - 整行判据：`row14_right_door_matches_world_map_for_every_cell`（见 §3）。
- 不变式收在一处：`VerticalRoomCentered` 的语义只在 `world/update.rs::vertical_room_centered` 定义，
  包装与 `scroll_door` 的 3/4 分支共用，不各写一份。

## 6. 证据指针

- ROM asm：`refs/m1disasm/SRC/areas_common.asm:1317-1412`（`SamusEnterDoor` / `L8B6D` / `VerticalRoomCentered` $E21B）
- 门记录：`refs/m1disasm/SRC/brinstar/rooms.asm`（Room09/14/13/18 流内 `.byte re_Door,...`）
- 世界图：`rom/Metroid (USA).nes` 偏移 `16+0x253E`，1024 B，32×32
- 对拍产物：`analysis/traces/tas-lordtom-metroid-100p-4000.frames.jsonl`（emu）、
  `/tmp/tas4000.csv`（修前）、`/tmp/tas4000_after.csv`（修后）
- 入库判据：`cargo test -p legacy-core --lib row14_right_door`、
  `cargo test -p legacy-core --lib room_chain_right_door`（装置说明见 §3/§5）
- `$5A` 口径复算：读 emu trace（`bytes.fromhex(o['w']['ens'])[18]`）与 rust CSV（`room` 列），
  按 §1 表 A/B/C/D 四种定义分组计数；emu 行键是 `f` 不是 `frame`，`w.ens` 是 hex 字符串。
- 门禁：`python3 gates/cli.py check` = PASS=24 FAIL=0 SKIP=3 TOLERATED=1；
  `cargo test --workspace` = 1298 passed / 0 failed（基线 1295 + 3 条新测）
