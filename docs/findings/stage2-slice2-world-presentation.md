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
