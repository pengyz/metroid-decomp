# 装载类型显式化（LoadKind）——#524

## 结论
`setup_room` 的三个调用点现在各自显式记录装载类型，不再从 `rn`/`room_load_phase`/`in_update_world`
推断；本卡只记录、不冻结，默认行为与 HEAD 逐值相同。

## 三入口赋值表

| 入口 | 调用点 | LoadKind | 判据（不靠猜） |
|---|---|---|---|
| 新载房请求 | `world/camera/scroll.rs:70` | `Full` | 走 `is_new_load_request(mem, rn)` 的 `if is_load` 分支 |
| 滚动尾段/增量重绘 | `world/camera/scroll.rs:83` | `ScrollTail` | 同函数 `else if mem.room_load_phase != 1` 分支，即每次滚动 `jsr SetupRoom` 的尾段步 |
| boot 多房装载环 | `world/room_load.rs:63` | `Full` | `lc86f` 循环里逐房 `setup_room`（`RoomNumber` 递增到 `$FF` 前） |

`frame/room_pause.rs` 提供 `LoadKind{Full,ScrollTail,Incremental}`、`record()` 与
`last_kind()/counts()`（进程内原子计数，零行为）。`Incremental` 为保留位，本卡无调用点赋值。

## 为什么不能从既有信号推断（#522 否证）
f484 所在装载走 `scroll.rs` 的 `is_load` 分支（`room_load_phase=0`、`in_update_world=true`），
而 morphball 的载房也走同一分支；三个信号在两类装载上同值，因此「冻结只在某类装载生效」
无法靠它们区分。显式 LoadKind 把「哪条路径」变成调用点事实。

## 零行为验证（HEAD vs 本卡）
- 600 帧 `--start 28 --emu fceux`：**571/126/首分歧 f467 `$0405` 5B**，与 HEAD 逐值相同。
- `morphball_traj_anchor` 1 passed；`capture_seam` 1 passed。
- `cargo test -p legacy-core --lib room_pause`：4 passed（三型赋值 + 一条负例：Full 记成 ScrollTail 会红）。
- `gates/cli.py check` PASS25/0/3/1。

## 下一步（不实现）
冻结模型只应挂在 `LoadKind::Full`（600 帧的 f484 装载与 morphball 都是 Full，仍需区分
「新请求 vs 滚动」这一层已由 `Full/ScrollTail` 给出）；`ScrollTail` 一律不冻结。
真正的二义性在 Full 内部（新请求 vs 同房重入），需要下张卡再引入 `RoomLoadRequest` 语义。
