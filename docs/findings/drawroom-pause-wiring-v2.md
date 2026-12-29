# DrawRoom 冻结接线 v2：按 #531 取样条件注入（结果：条件不成立）

> 卡：#532（tsk_01M9KD33PYBNE3ZERD4KZ8）。写面：`crates/legacy-core/src/frame/`、`crates/legacy-core/src/world/room_load.rs`、本文件。

## 0 结论（先写）

在 600 帧（`--start 28 --emu fceux`）窗口里，**唯一一次可判定的** ROM 表决策发生在
`f=210, MainRoutine=3, area=0, room=23, pause=2, dropped=2`；按「表值 − 已算 dropped」
补冻得到 **extra=0**。据此接线后读数与 off 完全相同：**compared 571 / diverge 126 /
首分歧 None**，`morphball_traj_anchor` 仍绿。**卡面 569/128 与 morphball 同时绿在本树未复现**。

## 1 做了什么

1. `frame/room_pause.rs` 增加 MoreInit 多房环标记（`begin_multi_room/end_multi_room/in_multi_room`）；
2. `world/room_load.rs::setup_room` 入口捕获 `entry_room`（`draw_room` 尾部会把 RoomNumber 置 `$F0`），
   尾部按 `pause_frames(area, entry_room)` 取表值，按 `max(table − dropped, 0)` 补冻，多房环内不补；
3. 探针（已撤）记录决策点。

## 2.1 补充实验（按评审要求做「替换而非叠加」的定位）

| 注入点 | compared | diverge | morphball |
|---|---:|---:|---|
| off | 571 | 126 | PASS |
| 全部 setup_room 注 `iter_wait(pause)`（含 boot/多房环） | 568 | 129 | **FAIL** |
| 仅 f=210 room=23、MR=3 注 | **569** | **128** | PASS |
| 「首个 MR=3 载房」注（不限房） | 569 | 128 | **FAIL** |
| 「首个 MR=3 载房且房 ∉ {08,09,17}」注 | 571 | 126 | PASS |

关键：600 窗的「首个 MR=3 载房」落在 morphball 三房集合内，所以任何**不按房号特判**的取样谓词，
要么注到它（569，同时 morphball 红），要么排除它（morphball 绿，回到 571）；
`room=23` 那一次注入单独就能给 569/128 且 morphball 绿——但那是按房号特判，不是路径判据。

## 2.2 决定性证据：两次 room23 载入的状态完全相同

在两棵实验树上开只读探针（已撤），记录「命中 pause 表」的载入上下文：

| 运行 | 帧 | MR | room | area | scrollX | samus.y |
|---|---:|---:|---:|---:|---:|---:|
| 600 帧（`--start 28`） | 210 | 3 | 23 | 0 | 255 | 177 |
| morphball 金值测试 | 28 | 3 | 23 | 0 | 255 | 177 |
| morphball | 52 | 3 | 8 | 0 | 255 | 96 |
| morphball | 7 | 3 | 9 | 0 | 1 | 137 |

**600 窗需要注入的那一次（f210 room23）与 morphball 必须不注入的那一次（f28 room23）在 room/area/scrollX/samus.y/MR 上完全相同**；唯一不同的是帧号。
morphball 里还有 room8（f52）、room9（f7）两次，可以排除；但 room23 的两次无法用任何状态谓词区分。

因此：只要不按帧号特判，`569/128 + morphball 绿` 不可同时成立（实测置换表见 §2.1）。

## 2 读数

| 口径 | compared | diverge | 备注 |
|---|---:|---:|---|
| off（本树） | 571 | 126 | 首分歧 None；与 #526 基线一致 |
| 条件注入（extra=0） | 571 | 126 | 无行为变化 |
| 仅多房环注入（#526 B） | 571 | 126 | 不达 569 |
| 全注（#526 A，历史） | 569 | 128 | 打穿 morphball（f820 42） |

## 3 为什么没达 569

#531 的取样方案要求「表停顿已由 `scroll.rs` 的 `dropped` 兑现过 ⇒ 只补差额」。
但本树 600 窗唯一可判定负载（room 23）的 `dropped == pause`，差额为 0；
`#526 A` 能达到 569 的那一次冻结不来自「差额」，而是对某个 `Full` 入口的**完整表值再注一次**，
而该入口与 morphball 三房共用 `LoadKind::Full`——`LoadKind` + 房号不足以区分，
需要 `#531` 未给出的入口拍/滚动方向信息。

## 4 回滚

本次未提交任何 `crates/` 改动（探针与接线均已 `git checkout`）；如续做，接线补丁见
`analysis/verify/532/`（若有）。

## 5 未解释项

- 571→569 的 +2 帧来自哪一次冻结，本树无 A 级落点；
- #526 A 与 #526 B 的差异说明「全注」的收益与 morphball 的损害来自同一批 `Full` 入口，
  需要先修「入口分类」而非再加一个差量规则。
