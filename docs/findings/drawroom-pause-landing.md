# DrawRoom pause_frames 落库定界（#522）

## 结论（否证）
ROM 表驱动的冻结模型无法在「600 帧 f484/f485 归零」与「morphball f820 金值不动」之间同时成立：
注入点无法区分「真实换房装载」与「滚动重绘/同房重入」。按 PMO seq6 授权试验后如实否证。

## 实验读数（均为 600 帧 `--start 28 --emu fceux`，同 run 双端）
- 基线 off：compared **571** / diverge **126** / 首分歧 f467 `$0405` 5B；f484 10B、f485 6B。
- A：所有 `setup_room` 注入 pause（房 0x17=2）：600 帧 **569/128/f467/f484-f485 0B**（预测兑现），
  但 `morphball_traj_anchor` 自 f820 起整窗落后 1–2 拍（got≈gold-1/-2），`check` 无法 PASS。
- B：仅 `!in_update_world`（boot）注入：morphball/capture_seam 全绿，600 帧回到 **571/126**（f484 未消）。
- C（seq6 授权：`scroll.rs` 非 `is_load` 尾段注入）：morphball/capture_seam 绿，600 帧仍 **571/126**。
  插桩显示 f484 所在装载走 `is_load` 分支（`room_load_phase=0`、`in_update_world=true`），尾段分支不命中；
  且尾段分支的 `rn` 是游标 `$F0..$FE`，不是目标房号，`pause_frames` 返回 Uncovered。
- D：把 `is_load` 的 `dropped` 改为 `pause_frames`：读数与基线完全相同（571/126），说明该装载的
  `iter_bogged` 计数不是 f484 差分来源。

## 定界
`setup_room` 有三个入口（boot `more_init`、`scroll.rs::is_load`、`scroll.rs` 尾段/增量），
只有 A（全注）能让 f484 冻结窗对上；但 A 同时给 `is_load` 加了第二次冻结，打穿 morphball 金值。
现有状态没有可靠的「装载类型」判别信号可用（`room_load_phase`、`in_update_world`、`rn` 都在两类里同值）。

## 交给后续卡的条件
- 需要先落地「装载类型」显式状态（如 `LoadKind{Full,ScrollTail}`）并让三入口各自标注，再复用本模型；
- 金值 `ENEMY_GOLDEN` f820 保持 43，未改。

---

## §5b 2026-12-11 #526 实测：仅 Full 门控仍不能同时满足（否证）

| 变体（全部只改 `setup_room` 末尾注入 + `scroll.rs` is_load 的 dropped） | 600 帧（比较/分歧/首分歧） | morphball 金值 |
|---|---|---|
| 基线 HEAD（未注入） | 571/126/f467 `$0405` 5B | PASS |
| V1 注入 + 保留 `iter_bogged(dropped)` | **569/128/f467** | **FAIL**（f820 42 vs 43） |
| V2 注入 + `Known(pause)` 跳过 `iter_bogged` | 571/126/f467 | PASS |
| V3 注入 + `iter_bogged(pause)`（不叠加） | **569/128/f467** | **FAIL**（f820 42 vs 43） |

结论：LoadKind 门控与「同 tick 去重」都成立，但「600 帧兑现 569」与「morphball 金值不动」在本树仍互斥——凡达到 569 的变体都让 morphball 敌 B 位形整体前移 1 帧（42）。
本轮只落**表驱动预算模块**（`RoomPauseBudget` + 6 单测，零调用点、零行为变化），注入接线撤回；`inject_room_pause` 保留 `#[allow(dead_code)]` 供后续卡。
