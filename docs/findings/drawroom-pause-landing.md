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

## §5b 2026-12-11 PMO 批准甲：本卡以「预算模块落库 + 四组互斥读数」收口（不接线）

四组读数（全部 600 帧、`--start 28 --emu fceux`；除标注外为本树同 run）：

| 组 | 来源 | 比较/分歧/首分歧 | morphball 金值 |
|---|---|---|---|
| off（基线，未注入） | 本树 e794775f | 571/126/f467 `$0405` 5B | PASS |
| 全注（所有 `setup_room`） | #519 实验 A（`analysis/verify/519`） | **569/128/f467** | FAIL（morphball 整窗落后 1 帧） |
| 仅 Full（LoadKind 门控） | 本树 V1（注入 + 保留 `iter_bogged(dropped)`） | **569/128/f467** | FAIL（f820 42 vs 43） |
| 仅非 is_load（ScrollTail） | #522 实验 C（`analysis/verify/522`） | 571/126/f467 | PASS |

「仅 Full + 跳过 iter_bogged」（V2）与「仅 Full + iter_bogged(pause)」（V3）也实测过：V2=571/126（PASS），V3=569/128（FAIL），均不改变结论。

**结论（A 级）**：off 与「仅非 is_load」同为 571/126；任何让 f484 窗兑现 569/128 的注入（全注、仅 Full、pause 替代 dropped）都会让 morphball 敌 B 位形前移 1 帧（f820 42）。两条判据在本树互斥，不是采样误差。

**落库内容（e794775f）**：`RoomPauseBudget::pause_frames(area,room)`（ROM 算式 `floor((28454+work)/29780)`，`Known(u8)`/`Uncovered`，未定义房不猜默认值）+ 6 单测钉 #517 表；`Manager::door_scroll_status()`（`$57`）。`inject_room_pause` 保持 `#[allow(dead_code)]`，注明「等 LoadKind 语义接入 `setup_room` 后再接」；`setup_room` 与 `scroll.rs` 零改动。

**未覆盖**：f484 窗为何无需表停顿、morphball 三房为何不需停顿——留给下一张取样模型卡。
