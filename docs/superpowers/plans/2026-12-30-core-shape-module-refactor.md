# core-shape 模块重构实施计划（解环 + 拆大文件）

> 执行者：按任务顺序逐项落地；纯移动/改名，不改逻辑；每完成一个切片提交后，派独立 verifier 以证伪立场复核（verdict=pass 才算完成）。
> 触发：用户 m41556「先把当前工作收尾，然后再把模块重构内容纳入到计划中进行继续推进」；Phase 1 收尾（`7de30d60`）后 verifier-p1-final2 已 pass。
> 现状（`7de30d60`）：`python3 gates/cli.py report-only --gate core-shape` 报
> `modules=23 files=56 lines=41059 module_scc=2 max_file=player.rs:7658/3000 max_module=enemies:10106/16000`
> —— RED：`M1 模块循环 SCC=2 > 1`（循环 `scroll,world`；`elevator,player`）、`M4 单文件 player.rs 7658 > 3000`。
> 第二个超限文件是 `sim.rs:6954`（修完 player.rs 后它会成为新的 max_file 阻断）。

**Goal:** 把 `game-core` 的模块循环 SCC 从 2 降到 0，并把 `player.rs`（7658 行）、`sim.rs`（6954 行）拆成每个文件 ≤3000 行；行为零变化（现有 1098 测试全绿、契约不变、默认 NES 路径像素不变）。

**Architecture:** 循环依赖靠把「被对方依赖的小型纯定义」抽到中性叶子模块解除（`map`、`solid`）；大文件按稳定职责拆为目录模块（`player/`、`sim/`），测试按块拆分到 `tests/` 子目录；原路径通过 `pub use` 重导出保持 API 不变，避免修改调用方。

**Tech Stack:** Rust workspace（edition 2021）、`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`、`python3 gates/cli.py report-only --gate core-shape`。

**Spec:** 无行为规格变更（纯结构重构）；判据为 `gates/cli.py` 的 `core-shape` 门（`gates/cli.py:1866-2030`：`CORE_MAX_FILE_LINES=3000`、`CORE_MAX_MODULE_LINES=16000`、M1 循环 SCC≤1、M4 单文件/单模块上限）。

## Global Constraints

- 纯移动/改名/可见性调整：不改变任何逻辑、常量值、测试断言与默认行为；`cargo test --workspace --locked` 保持 1098 passed/0 failed；契约 43 字段/15 事件/84 场景/0 容差不改。
- 不新增 crate 依赖；不改 `crates/*/Cargo.toml`；strict 目录禁 NES 标识符/地址字面量（移动的代码保持原样，不引入新字面量）；生产逻辑禁 `std::env::var*`。
- 原公开路径（`crate::player::Fixed`、`crate::world::world_room_number`、`crate::elevator::ElevatorSolid` 等）通过 `pub use` 重导出保持可用。
- 每个 commit 只做一个逻辑变更（解环一个、拆一个文件一个），提交信息含改动前后指标（`core-shape` 数字）；每个切片完成后独立 verifier 以证伪立场复核 pass。
- 门禁改动不涉及；`gates/cli.py` 的 `core-shape` 为 report-only，不改门禁阈值。
- 每切片完成后跑：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`、`python3 gates/cli.py report-only --gate core-shape`；测试数变化时 `baseline update` 单独 commit（含原因与 Evidence）。

## Review Focus

- 循环边是否真正消失（`evaluate_core_shape` 的 `counts.module_scc` 与 `warnings` 无 `循环 SCC:` 行；`edges` 不新增非预期边）。
- 拆分后 `mod.rs` 与子模块的 `use` 是否合理，无重复定义、无死代码、无 `#[allow(dead_code)]` 新增；私有字段可见性最小化（`pub(super)` 仅限跨子模块必需）。
- 每个被移动项的路径仍可解析（`grep -rn "crate::player::"`、`crate::world::world_room_number`、`crate::elevator::` 全部仍编译）。
- `core-shape` 最终 `PASS`：`module_scc=0`、`max_file_lines<=3000`、`max_module_lines<=16000`。
- 测试文件拆分后测试数与名称集合不变（1098，diff 仅模块路径）。

## Task 1: 解环 `scroll ↔ world`（移动 `world_room_number` 到中性模块）

**Files (1):**
- New: `crates/game-core/src/map.rs`
- Modify: `crates/game-core/src/lib.rs`（`pub mod map;`）、`crates/game-core/src/world.rs`（移出 `WORLD_MAP_COLUMNS`/`WORLD_MAP_ROWS`/`EMPTY_ROOM_CELL`/`world_room_number` 并 `pub use crate::map::...`）、`crates/game-core/src/scroll.rs`（`use crate::map::world_room_number;`）

**Interfaces (1):**
- Produces: `crate::map::{WORLD_MAP_COLUMNS, WORLD_MAP_ROWS, EMPTY_ROOM_CELL, world_room_number}`；`crate::world::world_room_number` 等原路径重导出不变。
- 依赖方向：`scroll → map`，`world → map`、`world → scroll`；无 `scroll → world` 代码边。

**Steps (1):**
1. 新建 `map.rs`，原样搬运常量与 `world_room_number`（含文档注释）；`world.rs` 删除原定义并 `pub use crate::map::{...}`；`scroll.rs` 改 import；`lib.rs` 加 `pub mod map;`。
2. `cargo fmt --all -- --check`、`cargo test --workspace --locked`（1098）、contract check、gates check、core-shape report（SCC 应从 2 降为 1，仅 `elevator,player`）。

**Commit (1):** `refactor(core): 解环 scroll↔world（world_room_number 移入 map 模块）`

**落地记录（2026-12-30）**：提交 `09c15ef3`；新建 `crates/game-core/src/map.rs`（`WORLD_MAP_COLUMNS`/`WORLD_MAP_ROWS`/`EMPTY_ROOM_CELL`/`world_room_number`），`crates/game-core/src/world.rs` 删除原定义并 `pub use crate::map::{...}`（原路径兼容），`crates/game-core/src/scroll.rs`（含测试）改 import `crate::map::world_room_number`，`crates/game-core/src/lib.rs` 加 `pub mod map;`；core-shape `module_scc 2→1`；`cargo test --workspace --locked` 1098 passed/0 failed，contract/gates 通过。注：core-shape 扫描注释中的 `crate::world` 会成伪边，`map.rs` 注释写成 `` `world` 模块 `` 规避。

## Task 2: 解环 `elevator ↔ player`（移动电梯实体几何到中性模块）

**Files (2):**
- New: `crates/game-core/src/solid.rs`
- Modify: `crates/game-core/src/lib.rs`（`pub mod solid;`）、`crates/game-core/src/elevator.rs`（移出 `ElevatorSolid`/`ELEVATOR_HALF_HEIGHT`/`ELEVATOR_HALF_WIDTH` 并 `pub use crate::solid::...`）、`crates/game-core/src/player.rs`（`use crate::solid::{...}`）

**Interfaces (2):**
- Produces: `crate::solid::{ElevatorSolid, ELEVATOR_HALF_HEIGHT, ELEVATOR_HALF_WIDTH}`；`crate::elevator::ElevatorSolid` 等原路径重导出不变。
- 依赖方向：`player → solid`、`elevator → solid`、`elevator → player`（保留）；无 `player → elevator` 代码边。

**Steps (2):**
1. 新建 `solid.rs`，原样搬运 `ElevatorSolid` 与两个常量；`elevator.rs` 删除原定义并 `pub use`；`player.rs` 改 import；`lib.rs` 加 `pub mod solid;`。
2. 全量四命令 + core-shape report（`module_scc=0`；`max_file` 仍 `player.rs:7658`，M4 仍 RED）。

**Commit (2):** `refactor(core): 解环 elevator↔player（ElevatorSolid 移入 solid 模块）`

**落地记录（2026-12-30）**：提交 `325729d5`；新建 `crates/game-core/src/solid.rs`（`ElevatorSolid` 与 `ELEVATOR_HALF_HEIGHT`/`ELEVATOR_HALF_WIDTH` 原样搬运），`crates/game-core/src/elevator.rs` 删除原定义并 `pub use crate::solid::{...}`，`crates/game-core/src/player.rs` 改 import `crate::solid::{...}`，`crates/game-core/src/lib.rs` 加 `pub mod solid;`；core-shape `module_scc 1→0`（无模块循环）；1098 passed/0 failed，contract/gates 通过。

## Task 3: 拆分 `player.rs`（7658 行 → 每文件 ≤3000）

**Files (3):**
- New: `crates/game-core/src/player/mod.rs`、`crates/game-core/src/player/fixed.rs`、`crates/game-core/src/player/modern.rs`、`crates/game-core/src/player/tests/mod.rs`、`crates/game-core/src/player/tests/part1.rs`、`crates/game-core/src/player/tests/part2.rs`、`crates/game-core/src/player/tests/part3.rs`
- Delete: `crates/game-core/src/player.rs`

**Interfaces (3):**
- Produces: 同 `crate::player::*` 公开 API（`Player`、`PlayerEvent`、`Fixed`、`FireRequest`、`PlaceBombRequest`、`PlayerTick`、`AimPose`、`resolve_modern_aim`、`fire_direction_for_aim`、全部常量）；`mod.rs` 用 `pub use` 重导出 `fixed`/`modern` 的项。
- `Fixed` 字段 `int`/`frac` 改 `pub(super)`（原 `player` 模块内直接访问，如 `player/mod.rs:584-587`、`:2382-2402`、`:3049-3050`）。

**Steps (3):**
1. 建目录 `crates/game-core/src/player/`；`mod.rs` 保留非测试代码（原 1–3147 行）减去移出项：`Fixed`（约 124–181）→ `fixed.rs`；`AimPose`、`resolve_modern_aim`、`fire_direction_for_aim`、`FireRequest`、`PlaceBombRequest`、`PlayerTick`（约 204–308）→ `modern.rs`；`mod.rs` 加 `mod fixed; mod modern; pub use ...;`，并确保 ≤3000 行。
2. 测试（原 3148–7658 行，4511 行）：公共 helper（`floor_room`、`wall_room`、`room_with_passable`、`ceiling_room`、`right_only`、`edge_intent`、`run_frames`、`layout_for_left`、`decoder_tick` 等非 `#[test]` 项）留 `tests/mod.rs`，`tests/mod.rs` 声明 `mod part1; mod part2; mod part3;`；测试按原顺序均分为 3 个 part（每文件 ≤3000 行），每个 part 顶部 `use super::*;`；`mod.rs` 顶部 `#[cfg(test)] mod tests;`。
3. `cargo fmt --all -- --check`、`cargo test --workspace --locked`（1098 passed，测试名集合不变）、contract check、gates check、core-shape report（`max_file` 应降为 `sim.rs:6954`）。

**Commit (3):** `refactor(core): 拆分 player.rs 为 player/ 模块（fixed/modern/tests）`

**落地记录（2026-12-30）**：删除 `crates/game-core/src/player.rs`，新建 `crates/game-core/src/player/mod.rs`（2994 行）、`fixed.rs`（58）、`modern.rs`（112）、`tests/mod.rs`（208，18 个 helper/import 项）、`tests/part1.rs`（1442，30 tests）、`tests/part2.rs`（1479，40 tests）、`tests/part3.rs`（1394，42 tests）；112 个 `#[test]` 按原顺序切分；`Fixed` 字段 `int`/`frac` 与私有方法（`clear`/`is_negative`/`int_byte`/`frac_byte`/`set_int`）改 `pub(super)`；`crate::player::*` 公开路径经 `pub use` 不变；1098 passed/0 failed，contract/gates 通过；core-shape `module_scc=0`、`max_file` 降为 `sim.rs:6954/3000`（仅剩 M4 sim.rs）。

## Task 4: 拆分 `sim.rs`（6954 行 → 每文件 ≤3000）

**Files (4):**
- New: `crates/game-core/src/sim/mod.rs`、`crates/game-core/src/sim/<子模块>.rs`（按稳定职责搬出非测试代码至 `mod.rs` ≤3000）、`crates/game-core/src/sim/tests/mod.rs`、`crates/game-core/src/sim/tests/part1.rs`、`crates/game-core/src/sim/tests/part2.rs`（测试 3644 行拆 2 块，每块 ≤3000）
- Delete: `crates/game-core/src/sim.rs`

**Interfaces (4):**
- Produces: 同 `crate::sim::*` 公开 API（`Sim`、`SimEvent`、全部常量/函数）；`sim/mod.rs` 通过 `pub use` 重导出子模块公开项。

**Steps (4):**
1. 先按原测试模块起点（`sim.rs:3311` `#[cfg(test)] mod tests`）分离测试；非测试 3310 行需移出约 400+ 行到子模块（候选：帧编排/初始化/存档快照等稳定职责块，搬出前先 `grep` 调用点确认可搬且无私有字段跨模块访问障碍，必要时 `pub(super)`）。
2. 测试（原 3312–6954 行）按原顺序拆 2 个 part，helper 留 `tests/mod.rs`。
3. 全量四命令 + core-shape report：期望 `state=PASS`、`module_scc=0`、`max_file_lines<=3000`、`max_module_lines<=16000`。

**Commit (4):** `refactor(core): 拆分 sim.rs 为 sim/ 模块`

**落地记录（2026-12-30）**：删除 `crates/game-core/src/sim.rs`，新建 `crates/game-core/src/sim/mod.rs`（2950 行）、`password.rs`（369 行：`restore_snapshot` 与 `reset_new_game_world`/`apply_password_world_restore`/`progress_password_data`/`next_password_seed` 搬出，私有方法改 `pub(super)`，顶部 `mod password;`）、`tests/mod.rs`（164 行，14 个 helper/import 项）、`tests/part1.rs`（1745 行，47 tests）、`tests/part2.rs`（1738 行，54 tests）；101 个 `#[test]` 按原顺序切 2 块；`sim/tests/part1.rs` 的 `include_str!("../../../cases/case-password-justin.txt")` 因层级加深改为 `../../../../../cases/...`；`crate::sim::*` 公开路径不变；`docs/design/repo-map.md` 的 `sim.rs` 链接改为 `sim/mod.rs`；`cargo test --workspace --locked` 1098 passed/0 failed；core-shape `PASS`（`module_scc=0`、`max_file=player/mod.rs:2994/3000`、`max_module=enemies:10106/16000`）。

## Task 5: 全量验收与独立 verifier 复核

**Files (5):**
- 无代码改动（更新计划落地记录；测试数变化时单独 baseline commit）

**Steps (5):**
1. 跑 `cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`、`python3 gates/cli.py report-only --gate core-shape`，记录全部数字。
2. 派独立 verifier 以证伪立场复核整个重构：核对 `module_scc=0`、`max_file<=3000`、`max_module<=16000`、测试数与名称集合不变、无逻辑改动（逐 commit diff 审查）、默认 NES 路径像素不变（`cargo test` 中 scene 默认恒等测试与 visual 相关单测）、无新依赖/无新门禁豁免。
3. verdict=pass 才算完成；pass-with-changes/fail 则修复重提。

**Commit (5):** 视修复情况提交（baseline 变化单独 commit 含 Evidence）。

**落地记录（2026-12-30）**：`verifier-core-shape` 独立只读复核 `636de9dc..5dabc765` 结论 **pass-with-changes**，无 P1 阻断项；必跑四命令全部通过（`cargo fmt --all -- --check` exit 0；`cargo test --workspace --locked` 1098 passed/0 failed/0 ignored；`tools/contract/run.py check` 43 字段/15 事件/84 场景/0 容差，mapping_version `7d519c0a…`；`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0，l4 显式 SKIP）；`core-shape report`：`modules=25 files=68 lines=41115 module_scc=0 max_file=player/mod.rs:2994/3000 max_module=enemies:10106/16000`，问题 0 警告 0。独立机械核对：测试名集合不变（player 112→112、sim 101→101）、helper 数量不变、无新增依赖、无新增门禁豁免、逐 commit 为纯移动/可见性/重导出/路径类改动、无新警告。P2 建议已收口：删除 `crates/game-core/src/player/mod.rs` 重复的 `#[cfg(test)]`；`crates/game-core/src/projectile.rs:13` 注释 `player.rs`→`player/mod.rs`；历史文档旧路径/旧行号、测试全限定路径变化与 core-shape 注释扫描伪边风险保留为后续说明（不阻断）。Phase 1 与 core-shape 重构均以 verifier pass(-with-changes) 收尾。
