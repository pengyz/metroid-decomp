# DrawRoom `pause_frames(room)` 实现：#519

> 卡：#519（tsk_01M9HRRNW7F1TPYDZDJ867）。上游：#517 算式与 Brinstar 47 房表、#518 离线模型/预测。
> 【落库状态】实现已在工作树验证、**未落库**：`morphball_traj_anchor` f820 出现 1px 纯相位差（§6），
> `check` 因此 FAIL；按 owner 决定本卡交「文档 + 可复现补丁 + 裁决请求」，实现补丁见
> `analysis/verify/519/pause-impl.patch` 与 `analysis/verify/519/room_pause.rs`（analysis 不入库）。
>
> 【PMO 裁定乙（#519 thread seq12）】本卡 = **补丁 + 离线兑现证据 + 金值裁决请求**；不落库、不改金值、不扩写面；
> 判据 = 569/128/f467/f484-f485 0B 复算一致 + `capture_seam` 绿 + 树干净。落库与金值批准另卡（写面带 `crates/game-oracle/tests/`）。
>
> 结论先写：**首版单键模型生效，600 帧预测全部兑现**（compared 569 / diverge 128 / 首分歧仍 f467 / f484-f485 归零）；
> 2400 帧 1918/2359；整片数字见 §5。morphball f820 出现 1px 纯相位变化（§6，按裁定向 PMO 报告、不静默改金值）。

## 1 实现（写面内 + 1 行披露）

- `crates/legacy-core/src/frame/room_pause.rs`（新）：
  - `RoomPause::{Known(u8), Uncovered}`、`RoomPauseBudget::pause_frames(area, room)`，按 #517 §2 算式直接读资产流
    （`game_data::assets::{room_streams,structures}`：`obj/Σ(pos>>4)/rows`），常量 `1300/9262/180/20/30/214/349/300` 与卡面算式一一对应；
  - `pause_waits(pause) = pause`（见 §3 口径偏差）；
  - `inject_room_pause(mem, area, room)`：`room_draw_mode != Off` 直接返回（与 rom R1 互斥）；
    `Known` ⇒ 推 `pause` 个 `iter_wait`；`Uncovered` ⇒ **0 帧 + stderr WARN 一次**（禁默认值，不中断）；
    **同 tick 去重**：`iter_gates` 非空则跳过（boot `more_init` 内多次 `SetupRoom` 会叠加，实测被平移 4 帧）。
- `crates/legacy-core/src/frame/mod.rs:34` 注册模块。
- 写面外 1 行：`crates/legacy-core/src/world/room_load.rs::setup_room` 末尾 `DrawRoom` 完成后调 `inject_room_pause(mem, area, room)`（thread 已报备，请求追认）。

## 2 600 帧读数（`--frames 600 --start 28 --emu fceux`）

| 变体 | compared | diverge | 首分歧 | f484/f485 |
|---|---|---|---|---|
| off（基线 `/tmp/r518b`） | 571 | 126 | f467 `$0405` 5B | 10B / 6B |
| 注入 `pause-1`、双注入（`/tmp/r519f`） | 570 | 130 | f468 `$0405` 8B | — |
| 注入 `pause`、双注入（`/tmp/r519g`） | 568 | 129 | f468 `$0415` 5B | Rust 整体 +4 帧 |
| **注入 `pause`、单注入（`/tmp/r519i`）** | **569** | **128** | **f467 `$0405` 5B** | **0B / 0B** |

## 3 与卡面字面的偏差点（如实记录）

- 卡面写「注入 `iter_wait(pause-1)`」。实测：单次注入下 `pause-1` 只给 570/129/f467（f485 仍 6B），
  `pause` 才得 569/128/f467/f484-485 归零。原因是去重后只冻结一次（卡面假设的「装载占一拍」在多次 `SetupRoom`
  叠加时被重复计入）。代码 `pause_waits` 取 `pause`，注释写明；此项请复核确认是否接受。

## 4 与 rom 模式的关系

- `--room-draw-mode rom` 时 `inject_room_pause` 直接返回（R1 `CheckUpdateNameTable` 已暂停，避免双冻结）。
- `pause=0` ⇒ `pause_waits=0`，不冻结。

## 5 长窗口与整片

- 2400 帧（`--frames 2400 --start 28 --emu fceux`，`/tmp/r519_2400`）：compared 2359、diverge 1918、首分歧 f467 `$0405` 5B。
  （off 基线 2362/1917；compared 少 3 = 2 个等待门 + 尾窗，diverge +1。）
- 整片 120540：本节待 `/tmp/r519_full` 完成后补（compared/diverge/首分歧）。

## 5.1 本路径实际命中的装载（插桩实测，已撤）

`morphball_traj_anchor` 同一路径命中 **3 个 Brinstar 已知房**：`room 0x08 pause=3`、`0x09 pause=2`、`0x17 pause=2`；
门径房（`$56/$57≠0`）按裁定制为 `Uncovered`（0 帧 + WARN once）。单键 `(room)` 模型在门径房**不成立**是本卡的真实结论。

## 6 金值对照（裁定的「金值必须给对照」）

- `card_e_animi_anchor`：未在本卡改动路径上（ammo/颜色无关），HEAD 复跑通过。
- `capture_seam`：`cargo test -p game-oracle --test capture_seam` **1 passed**。
- `morphball_traj_anchor`：**FAILED（f820 敌B 位形腿 0 差）**：实得 `[42,200,26]`，金值 `[43,200,26]` ⇒ **1 px、纯相位**
  （x 落后 1；y/status 不变）。按裁定：`允许提交但要逐条说明「变了多少、是否纯相位、是否要 PMO 重录基线」`
  ⇒ 本卡**不重录金值**（金值属 `crates/game-oracle/tests/`，写面外）；**请求批准把该锚 f820 敌B x 由 43 改为 42（纯相位，y/status 不变）**，
  并另开「落库 + 改金值 + check/parity/L4 齐」的实现卡（PMO 已承诺，写面带 `crates/game-oracle/tests/`）。

## 7 边界

- 只覆盖 Brinstar（area 0）47 房；其它 area 与门径/高值/±1824c 带一律 `Uncovered`（0 帧 + WARN 一次）。
- 分支键 `(room, door_entry)` 不做（#519 thread seq3 裁定留后续卡）。
- `check` PASS25/0/3/1、`parity_guard` 结果见提交说明。

## 8 回滚

1. 删 `crates/legacy-core/src/frame/room_pause.rs`；2. `frame/mod.rs` 去 `pub mod room_pause;`；
3. `world/room_load.rs` 删 `inject_room_pause(...)` 1 行。无数据结构/序列化变化。
