# 阶段 2 切片 S2（世界与呈现）实施与复核记录

> 规格：`docs/spec/stage2-slice2-world-presentation.md`（通过 `v-spec2-s2` 复核，2026-12-18；B1–B8 闭合、N1–N8 并入）。
> 计划：`docs/superpowers/plans/2026-12-18-stage2-slice2-world-presentation.md`。
> 上位：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §5 切片 S2。
> 约束：旧核心冻结只读参考（以 `refs/m1disasm` ROM 为准）；strict 目录无 NES 标识符/十六进制地址字面量；每 Task 独立 verifier pass 才合并。

## 1. Task 1：世界语义类型与 Sim 世界状态占位（WP-S2.1）

- 提交：`adb60f86 feat(domain): 阶段 2 S2 Task 1 世界/滚动/门/电梯/HUD 语义类型与 Sim 世界状态占位`（父 `d7a54c1b`，分支 `wp2-task1-world-types`；11 files +478/-3，含基线 `rust_test_count 1697→1712`）；复核修复：`0c9edad3 test(domain): 阶段 2 S2 Task 1 复核 B1——ElevatorPhase::ALL 全序断言`（2 files +17/-5）。
- 改动：
  - `crates/game-domain/src/scroll.rs`（新）：`ScrollDirection{Up,Down,Left,Right}` + 边界码 `from_code/code`（0/1/2/3，越界 `None`）+ `ALL`；`Viewport{scroll_x,scroll_y,map_x,map_y,direction}`（默认 0 偏移/0 地图坐标/左向，与旧载房初始方向一致）；`scroll.rs` 4 测。
  - `crates/game-domain/src/door.rs`（新）：`DoorSide{Left,Right}`、`DoorKind{Red,Blue,Missile,BlueWithMusicSwap}`、`DoorState{side,kind,open}` + `new()` 默认关闭；3 测。
  - `crates/game-domain/src/elevator.rs`（新）：`ElevatorPhase` 十态（`Empty, Idle, ScrollXToCenter, DepartureMove, ScrollY, FadeOut, Transition, FadeIn, ArrivalMove, Stop`，`ALL` 按 0..9 顺序，3/8 语义命名为出发/到达竖移）、`ElevatorDestination{Area(AreaId), Ending}`、`ElevatorState{phase,destination}`；3 测。
  - `crates/game-domain/src/hud.rs`（新）：`Hud{health,missiles,max_missiles,energy_tanks,escape_timer:Option<u16>}`；2 测。
  - `crates/game-domain/src/lib.rs`：导出上述模块/类型。
  - `crates/game-sim/src/world.rs`（新）：`WorldState{area,room,viewport,door,elevator,hud}`，`new()/Default` 用 `content::{START_AREA,START_ROOM}` 初始化（区域 0/房间 9、默认视口、空门、空相位电梯、默认 HUD）；2 测。
  - `crates/game-sim/src/{lib,sim}.rs`：`pub mod world`；`Sim` 持有 `world: WorldState` 并提供只读 `world()`，既有 `new/tick/player/projectiles/outcome/room_layout` 等 API 与 S1 行为不变；新增 1 条 Sim 世界占位测试。
  - 基线：`data/status/baselines` `rust_test_count 1697→1712`（reason 已留痕，只升）。
- 验证读数（修复提交 `0c9edad3`）：`cargo test -p game-domain` 40 passed / `cargo test -p game-sim` 105 passed（合计 145）；`cargo test --workspace --locked` 1712 passed/0 failed/1 ignored；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（rust-tests 1712/基线 1712 OK、architecture-boundary strict_hits=0/legacy baseline=684/allowlist=0、dependency-direction violations=0、no-env-hooks PASS 白名单 1、baseline-integrity OK、trace-diff 既有 TOLERATED）；`gates/cli.py status` 同读数。独立 strict 扫描新文件：`0x` 字面量 0、NES 标识符 0。
- 复核：`v-wp25-world-state`（隔离 worktree `/tmp/v-wp25-world-state`，只读证伪）首轮 **VERDICT fail B1**（`ElevatorPhase::ALL` 顺序测试未钉全序，互换 `DepartureMove`/`ArrivalMove` 后测试未捕获）；修复 `0c9edad3` 加全序断言与 `Sim::new` 起始房注释，变异复核捕获；定点重验 **VERDICT pass（无阻断，可合并）**。
  - 复核读数：`cargo test -p game-domain -p game-sim` 40+105=145 passed；workspace 1712 passed/0 failed/1 ignored（gates 汇总）；check PASS=26/FAIL=0/SKIP=3/TOLERATED=1；strict 扫描 0 命中；S1 API/回归无变化；`git diff d7a54c1b..0c9edad3` 11 files +490/-3，`git diff adb60f86..0c9edad3` 2 files +17/-5。
  - 变异抽验（verifier 独立）：`ScrollDirection::from_code` 2↔3 对调 → CAUGHT；`ElevatorPhase::ALL` 3↔8 对调 → 修复前 MISSED、修复后 CAUGHT；`DoorState::new` open=false→true → CAUGHT；`WorldState::new` room=Some→None → CAUGHT。
  - 非阻断遗留：N1 部分测试为构造/字段自证（door kind/side 互异、hud 字段独立、viewport 字段独立、ending 与 area 互异），后续 Task 可合并为行为边界断言；N4 `ElevatorPhase` 暂无显式判别值/`repr`，若 Task5 按数字消费状态码再补显式序号并测试。
- 计划 Task 1 Steps 1–4 已勾选；复核通过后 ff-only 合入 master 并删除分支 `wp2-task1-world-types`、清理隔离 worktree。

## 2. Task 2：任意房间载入、世界图与房间状态（WP-S2.2）

- 提交：`7f91e123 feat(sim): 阶段 2 S2 Task 2 任意房间载入、世界图与房间状态`（父 `f4f7b5d6`，分支 `wp2-task2-room-load`；9 files +747/-20；基线 `rust_test_count 1712→1726`）。
- 改动：
  - `crates/game-data/src/lib.rs`：`parse_room` 结构对象段遇 `ROOM_END(0xFF)` 直终时返回 `tail=[0xFF]` 而不把 `$FF` 当作对象首字节再读后两字节；`room_without_fd_terminates_directly_at_ff` 测试。修复前探针：无 `$FD` 直终房间按区为 `[2,5,6,9,5]`，合计 27 房解析失败；修复后 area 0–4 共 193 房全部解析成功（`consumed == stream.len`、tail 以 `$FF` 结尾）；旧核心 `room_draw.rs` 对 `$FF` 直终径已有对应处理（A 级）。
  - `crates/game-sim/src/room.rs`（新）：`RoomDoor{side,kind}`、`RoomElevator{destination,upward}`、`RoomState{area,room,layout,doors,elevators,palette_change:Option<ScrollDirection>,destroyed_tiles}`；`RoomState::load(area,room,map_x,map_y,direction)` 读取房间格（复用 `content::load_room_layout`）、解析 `$FD` 后对象段（敌人3B/门2B/ExitSub 3B或5B/电梯2B/雕像1B/管道3B；未知停止）、并入当前世界图格的特殊物品（type 4 电梯 = `args[0]` 解码；type 9 门 = `args[0]` 解码；type 10 调色板切换记录当前方向；其余忽略）；`decode_door_info`（bit4 侧、bit1-0 锁型 Red/Blue/Missile/BlueWithMusicSwap）；`decode_elevator_info`（`0x8F`→Ending；bit7 上行，上行仅 `0x84` 去 Norfair，其余上行落 Brinstar；下行低半字节目的区）；`setup_room_step`（`0xFF` Undefined / `0xFE` Placeholder / `0xF0..=0xFD` AttributeCommand 按 row 0/2 ExitSub、1/3 WriteAttributes、4 RoomFinished→next `0xFF`、其余 InvalidCommand / 其他 LoadRoom）；`destroy_tile(column,row)` 写回 layout（空瓦 255 可通行、去重），`reload(map_x,map_y,direction)` 重新载入并清空临时破坏记录。
  - `crates/game-sim/src/world.rs`：`WORLD_MAP_COLUMNS/ROWS=32`、`EMPTY_ROOM_CELL=255`；`world_room_number(map_x,map_y)`（越界/0xFF → `None`；`map_y*32+map_x`）与 `neighbor_room(map_x,map_y,ScrollDirection)`（四向邻格 + 越界无房 → `None`）；`WorldState::new` 的起始视口改为按区头 `area_header(START_AREA)` 写 `map_x/map_y`（Brinstar = (3,14)），`scroll=0/direction=Left`（原 more_init 的起始位置语义；Task1 全零占位被取代）。
  - `crates/game-sim/src/sim.rs`：`Sim` 持 `room: RoomState` 取代裸 `RoomLayout`；新增 `room_state()`、`world_state()`（`world()` 别名保持兼容）；`Sim::tick` 在 `weapons.update_projectiles` 后把 `weapons.destroyed_tiles` 逐项写回当前 `room.layout`（可通行空瓦），player tick 使用同一布局；初始房、S1 输入/事件/射击/死亡行为与无门场景不回归。`lib.rs` 增 `pub mod room`；`content.rs` `FILL_TILE` 改 `pub(crate)`。
- 验证读数：初版 `c61bf9dc`：`cargo test -p game-data` 60 passed；`cargo test -p game-sim` 118 passed（较 Task1 +13）；`cargo test --workspace --locked` 1726 passed/0 failed/1 ignored；`cargo fmt -p game-sim --check` 通过（未格式化 game-data 既有文件，避免格式化噪声）；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=2058，基线条目 684、dependency violations=0、rust-tests 1726/1726）。复核修复后（见 §2.1）：`cargo test -p game-sim` 119 passed、`cargo test --workspace --locked` 1727 passed/0 failed/1 ignored、基线 `rust_test_count 1726→1727`、check PASS=26 FAIL=0 SKIP=3 TOLERATED=1。`game-data` 新测试使用十进制字面量，未抬 legacy hex 基线。
- 独立复核：`v-wp26-room` 首轮 fail（B1–B3，修复与复审记录见 §2.1）；隔离 worktree `/tmp/v-wp26-room` 需含 `rom/`、`assets`/`movies`/`analysis`/`shots_rust` 与 `refs` 只读链。

### 2.1 独立复核与修复（v-wp26-room）

- 首轮复核对象 `c61bf9dc`（父 `7f91e123`，基线 `f4f7b5d6`；隔离 worktree `/tmp/v-wp26-room`），**VERDICT: fail**（B1–B3；N1–N4）。复核独立读数：game-data 60、game-sim 118、workspace 1726/0/1、check PASS=26 FAIL=0 SKIP=3 TOLERATED=1、193 房解析 0 fail（无 `$FD` 计数 `[2,5,6,9,5]`=27）；范围 `f4f7b5d6..c61bf9dc` 11 files +761/-23 在允许集合。
  - B1：`Sim::tick` 将 `weapons.destroyed_tiles` 写回 `room.layout` 无测试覆盖（删写回循环变异 M5 后 workspace 仍 1726 全绿）。修复：`sim.rs` 新增 `tick_writes_weapon_destroyed_tiles_back_to_room_layout`（向武器注入 `(16,24)`，tick 后断言房间格可通行、tile=`FILL_TILE`、破坏记录含该格）；M5 变异 CAUGHT。
  - B2：`neighbor_room` 的 Up/Down 未锁死（原测试用 (3,14)，其上下格均为空）。修复：`room.rs` 改用 `(3,3)`（Up=`Some(44)`、Down=`Some(14)`，并加 `(0,31)` 向下边界）；M6（Up `checked_sub`→`checked_add`）CAUGHT。
  - B3：findings §2 三处读数更正：`7f91e123` 为 9 files +747/-20；无 `$FD` 房间按区 `[2,5,6,9,5]` 合计 27、修复后 193 房全部解析；`legacy_hits=2058` 与基线条目 684 分开表述（旧文案误写 “2058=基线”）。
- 非阻断处理：N1 `room.rs` `AttributeCommand` 注释改为 `240..=253`（240..=244 五项跳转表、245..=253 无效）；N2 删除自等断言占位测试 `elevation_destination_default_phase_is_empty_and_unused`；N3 `neighbor_room` Left 越界 guard 在真实地图（边界行列全 `0xFF`）不可观测，实现保持 `checked_sub`，由纯函数语义注释/边界断言说明；N4 新增 `all_shipped_room_streams_parse_with_expected_terminators`（area 0–4 全 193 流、无 `$FD` 27 流回归入库）。
- 修复读数：`cargo test -p game-sim` 119 passed（+1 Sim 集成测试、+1 全房流回归、-1 占位测试）；`cargo test --workspace --locked` 1727 passed/0 failed/1 ignored；`cargo fmt -p game-sim --check` 通过；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=2058/基线条目 684、rust-tests 1727/1727）；基线 `rust_test_count 1726→1727`（reason 留痕，只升）。
- 复审：`v-wp26-room` 对 `2f407af8`（父 `e10df77b`）**VERDICT: pass（无阻断，可合入 master）**。独立读数：`cargo test -p game-data` 60 passed、`cargo test -p game-sim` 119 passed、`cargo test --workspace --locked` 1727 passed/0 failed/1 ignored、`cargo fmt -p game-sim --check` 通过、`gates/cli.py check/status` 均 PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0/legacy_hits=2058/baseline=684/allowlist=0、rust-tests 1727/1727、dependency violations=0、no-env-hooks PASS、asset-pack 209 段、baseline-integrity OK）；`git diff --check` 无空白错误；范围 `f4f7b5d6..2f407af8` 11 files +793/-23、`c61bf9dc..2f407af8` 6 files +57/-25 均在允许集合，无旧核心/门禁/比较器/依赖改动，基线 1726→1727 仅上调。
  - 复验变异：M5（删 `Sim::tick` destroyed_tiles 写回循环）→新测试 FAIL（`sim.rs:305`）；M6（`neighbor_room` Up `checked_sub`→`checked_add`）→测试 FAIL（`room.rs:557` 期望 44 实得 14）；M8（Neighbor Left `checked_sub`→`saturating_sub`）仍不能区分（世界图边界全 `0xFF`，非阻断残留，见 N2）。
  - 非阻断：N1 本记录首轮对象父提交表述曾写错（`c61bf9dc` 父为 `7f91e123`，基线 `f4f7b5d6`）→已在本节更正；N2 `neighbor_room` Left 越界 guard 在真实地图不可观测（实现与注释正确，后续可加纯函数越界断言）。
- 收口：计划 Task 2 Step 4 勾选；按流程 ff-only 合入 master 并删除分支 `wp2-task2-room-load`、清理隔离 worktree `/tmp/v-wp26-room`；下一 Task 3（滚屏/相机/房间切换）。


## 3. Task 3：滚屏、相机与世界图房间切换（WP-S2.3）

- 提交：`515572f0 feat(sim): 阶段 2 S2 Task 3 滚屏、相机与世界图房间切换`（父 `c0da7556`，分支 `wp2-task3-scroll`；9 files +812/-4，含基线 `rust_test_count 1727→1741`）；补充 `007da267 fix(sim): 阶段 2 S2 Task 3 邻房页切换同步门/电梯/调色板元数据`（1 file，`room.rs` 页切换时 `doors/elevators/palette_change` 随 `other_layout` 成对交换）。
- 改动：
  - 新增 `crates/game-sim/src/scroll.rs`：`ScrollRuntime{temp_direction,display_page,columns_streamed,rows_streamed,pending_room}` 与 `ScrollState{viewport,runtime}`；`scroll_left/right/up/down` 按旧 `world/camera/scroll.rs` 语义实现方向翻转、`ScrollX/Y==0` 边界 MapPos 增减与 `world_room_number` 邻格查询（0xFF/越界失败回滚）、成功写 `pending_room` 并令 `temp_direction=方向`、`scroll_left`/`scroll_up` 边界翻显示页、`scroll_right` 回绕 0 翻页、`scroll_down` 239→0 翻页；`check_update_name_table` 竖滚阈 Down=0/Up=7、横滚阈 Right=0/Left=7，`dir==temp_direction` 才累加列/行流计数，`pending_room.is_some()` 时跳过（旧 `RoomNumber!=0xFF` 早退语义，不触流）；`on_left_pixel/on_right_pixel` 以 `ScrX=(x&255)-ScrollX` 按 113/143 阈值触发；`lib.rs` 注册 `pub mod scroll;`。
  - `crates/game-sim/src/room.rs`：`RoomState` 增 `other_layout/other_doors/other_elevators/other_palette_change/active_page`（`load` 初始 None/空/0）；`load_neighbor(room,map_x,map_y,direction)` 将目标房布局与门/电梯/调色板元数据存另一页并更新 `room`；`activate_page(page)` 页变化时与当前页成对交换并写 `active_page`；新增 `active_page()` 访问器与 1 测 `load_neighbor_keeps_active_layout_until_page_switch`。
  - `crates/game-sim/src/player.rs`：`Player` 增 `scroll: ScrollState`、`set_scroll_state`/`scroll_state`；`try_move_right/left` 在碰撞通过后、`position.x ±=1` 前调用 `on_right_pixel/on_left_pixel`（旧 `MoveSamusRight/Left` 序：碰撞→滚动→x）。
  - `crates/game-sim/src/world.rs`：`WorldState` 增 `pub scroll: ScrollRuntime`，`new()` 用 `ScrollRuntime::new(ScrollDirection::Left)`。
  - `crates/game-sim/src/sim.rs`：tick 中玩家物理前 `player.set_scroll_state(ScrollState::from_parts(world.viewport, world.scroll.clone()))`，物理/武器/事件后取回 `player.scroll_state().clone()`→`apply_scroll_after_tick`：回写 `world.viewport/world.scroll`、`pending_room` 调 `room.load_neighbor` 并更新 `world.room`、按玩家 `((position.x>>8)&1)` 调 `room.activate_page`（页边界交换旧/新房间格）；新增 getters `scroll_x/scroll_y/map_x/map_y/scroll_direction`；新增 1 Sim 集成测（开场右行触发右滚→世界图右邻房加载→世界 `room` 更新→旧页 layout 保持→越过 256 像素页切换 `active_page=1` 后使用邻房 layout）。
- 验证读数：`cargo fmt -p game-sim --check` 通过；`cargo test -p game-sim --lib` 133 passed/0 failed（新增 14：scroll 12 + room 1 + sim 1；原有 S1/Task2 测试全过）；`cargo test --workspace --locked` 1741 passed/0 failed/1 ignored（基线 1727→1741，history 留痕，确认无回退）；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、dependency violations=0、architecture-boundary baseline=684/allowlist=0、rust-tests 1741/1741）；`pytest tools/tests/test_contract_*.py` 未改契约层。
- 场景回归（release 重编后 `run --kernel modern --runs 3 --out-root /tmp/t3-s1`）：4 个 `s1-*`（s1-title-start/s1-walk/s1-jump/s1-shoot）+ 6 个 `s2-s1-*`（actions/aim/beam/bombs/guard/missile）全部 `pass (match)`，无首分歧；legacy 代码未改（未重跑 legacy/t1 整片；按切片任务范围记录）。
- 变异自检（备份→替换→运行→还原）：`check_update_name_table` 去 `pending_room` 早退→CAUGHT；横滚阈 Right 0↔7 对调→首版 MISSED，已加强 `right_column_stream_kicks...` 在 ScrollX=7 断言未流、ScrollX=8 才流→重测 CAUGHT；方向翻转 MapPos 调整删除→CAUGHT；`activate_page` 页号置 0（no-op 等价）→CAUGHT；左触发阈值 `<113` 改 `<=113`→CAUGHT；翻页 `display_page ^=1` 去效果→CAUGHT。
- 已知边界/未建模（Task3 范围，非 T2 保证）：载房/绘制工作周期让出与黑窗（旧 `SetupRoom`/`iter_bogged`/`drawroom-yield`）未在 Task3 建模，Task3 采用 `pending_room` 边界即时加载 + `Sim` tick 后换条（R-ROOM-6 时序不保证）；`RoomNumber` 中间值 `$F0..$F4` 不暴露（`world.room` 在边界直接为目标邻房号，T2 检查点须避开中间加载帧）；竖滚本任务只验证受控 `scroll_up/down` 相机/边界响应，竖向门 `ScrollDoor`/L8B6D 完整路径归 Task4、电梯路径归 Task5；列/行流仅在 `ScrollRuntime` 计数并遵守阈值/防重语义，未接名表内容/PPU/呈现；无新增契约字段/事件/场景（7 字段与 3 场景、旧 oracle 重采归 Task7）；旧核心冻结、以 `refs/m1disasm` 为准（`m18418`）。
- 计划 Task 3 Steps 1–3 已勾选；Step 4 待派 `v-wp27-scroll` 独立复核（隔离 worktree 须含 rom/assets/movies/analysis/shots_rust/refs 只读链），pass 后 ff-only 合并 master、删分支/清 worktree；再进入 Task 4。
