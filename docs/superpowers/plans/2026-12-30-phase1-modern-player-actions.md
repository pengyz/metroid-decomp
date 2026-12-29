# 现代化 Phase 1：现代玩家动作（下蹲 / 斜向瞄准 / 空中向下射击）实施计划

> 执行者：按任务顺序逐项落地；每完成一个切片提交后，派独立 verifier 以证伪立场复核（verdict=pass 才算完成）。
> 本计划实现 `docs/spec/modern-player-actions.md`（用户 m37741「先写 spec，按 B 走，完成后用子 agent 对抗复核」；m38182 每轮对抗验收；m38294 既有用例零回退）。

**Goal:** 在默认关闭的现代规则集下，为玩家增加地面下蹲、地面斜向瞄准、空中向下/斜下瞄准并射击三个现代动作；语义参考 MZM 状态机，默认 NES 保真路径零变化。

**Architecture:** 现代规则集与输入开关放在 `game-domain`（`ModernRules`/`ModernPose`/`ModernAim` 值类型与默认常量）；玩家状态机与开火方向扩展放在 `game-core`（独立现代分支，不改 `PlayerAction` 词表与默认状态机）；渲染帧选择放在 `game-render-nes`/`game-app`；启动参数解析与键位放在 `game-pc`。约定：新增抽象必须有生产消费者与测试。

**Tech Stack:** Rust workspace（edition 2021）、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`。

**Spec:** `docs/spec/modern-player-actions.md`

## Global Constraints

- 现代规则默认关闭；关闭时行为、像素、契约与当前版本一致（现有测试全绿，默认 256×224 像素不变）。
- 不改变 `PlayerAction` 10 态词表、`PlayerSnapshot` 字段、`SaveSnapshotV3` 布局与契约 43 字段/15 事件/84 场景；现代姿态瞬态，不持久化。
- 不搬 MZM 代码/数据/GBA 图形；新动作素材按 spec §4.6 优先社区 NES 风格素材（登记来源与许可），否则自制并登记；占位帧与正式素材分步验收。
- strict 目录（`crates/game-domain/src`、`crates/game-engine/src`、`crates/game-core/src`、`crates/game-render/src`、`crates/game-app/src`）禁 NES 标识符与地址字面量；生产逻辑禁 `std::env::var*` 诊断钩子（开关走启动参数）。
- 依赖方向不变（domain 零依赖；core 允许 domain/data；render-nes 允许 render/data；app 不依赖后端；pc 组合根）；门禁改动单独 commit，不绕过/弱化门禁。
- 每切片完成后跑：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`，并派独立 verifier 对抗复核 pass。

## Review Focus

- 现代规则关闭时，下蹲/斜向/向下瞄准分支完全不参与：既有移动、变形球、跳跃、开火、死亡链与存档恢复测试零回退。
- 现代规则开启时，地面 `down` 先下蹲而不是直接变形球；蹲姿再按 `down` 且持变形球能力才变形（与 MZM 双按语义一致）。
- 蹲姿碰撞/受击高度变化只影响现代规则路径，不改变 NES 默认 `radius_y` 数值（站立 15、滚球 8）。
- 瞄准方向表逐行对齐 `docs/spec/modern-player-actions.md` §4.4；斜向/向下发射的投射物方向、碰撞与轨迹可观察、可测试。
- 空中向下/斜下瞄准与射击在跳跃、旋转跳、太空跳与螺旋攻击姿态下不越权、不改变朝向规则。
- 素材占位不进入默认 NES 路径；素材来源记录齐全，不复制 MZM 图形。

---

## 切片 M1：现代规则开关与对角瞄准输入

### Task 1: `ModernRules`/`ModernPose`/`ModernAim` 值类型

**Files (1):**
- New: `crates/game-domain/src/modern.rs`
- Modify: `crates/game-domain/src/lib.rs`

**Interfaces (1):**
- Produces: `ModernRules { enabled, crouch, diagonal_aim, air_down_aim }`（`Default` 全 false）、`ModernPose { Standing, Crouching }`、`ModernAim { Forward, Up, DiagonalUp, DiagonalDown, Down }`。
- 单元测试：默认关闭；开启字段独立；`ModernAim` 枚举完整性。

**Steps (1):**
1. 写失败测试：`modern_rules_default_off`、`modern_rules_flags_are_independent`。
2. 实现 `modern.rs` 并从 `lib.rs` 导出。
3. `cargo test -p game-domain --locked` 通过。

**Commit (1):** `feat(domain): 现代规则集与姿态/瞄准值类型（Phase 1 M1）`

### Task 2: 输入层 diagonalAim 与启动参数开关

**Files (2):**
- Modify: `crates/game-domain/src/input.rs`（或 `ModernButtons` 输入层，按 spec §4.2 评估后择一）
- Modify: `crates/game-pc/src/main.rs`（`--modern-actions` 解析并传入会话）
- Modify: `crates/game-app/src/session/mod.rs`（`ModernRules` 字段与设置/读取访问器，默认关闭）
- Modify: `crates/game-core/src/sim.rs`（规则开关透传入口）

**Interfaces (2):**
- Produces: `Buttons::diagonal_aim`（或 `ModernInput`）与 `ModernRules` 会话级注入；`--modern-actions` 帮助文案。
- 单元测试：默认 `diagonal_aim=false`；开启 `--modern-actions` 后规则开启；不开启时 `ModernRules::default()`。

**Steps (2):**
1. 写失败测试：默认输入与默认规则关闭；启动参数解析单元测试（若不可单测则纯函数解析 + 测试）。
2. 实现输入字段/现代输入层、会话字段、启动参数。
3. `cargo test --workspace --locked`、`cargo fmt --all -- --check` 通过；contract/gates 通过。

**Commit (2):** `feat(input): 现代规则开关与对角瞄准输入管道（Phase 1 M1）`

---

## 切片 M2：下蹲状态机

### Task 3: 下蹲迁移与动作分支（默认关闭不生效）

**Files (3):**
- Modify: `crates/game-core/src/player.rs`
- Modify: `crates/game-core/src/sim.rs`（把 `ModernRules` 传进 player tick 上下文）

**Interfaces (3):**
- Produces: `Player::modern_pose: ModernPose`（瞬态默认 Standing）、`Player::modern_aim: ModernAim`（瞬态默认 Forward）；现代下蹲迁移函数（仅 `rules.enabled && rules.crouch` 时执行）。
- 单元测试（逐条对应 spec §4.3）：站/走 `changed.down` → 下蹲；蹲 `up` 无阻挡 → 站起；蹲按住面向方向 6 帧且无天花 → 站起；蹲 `jump` 无阻挡 → 跳跃；蹲 `down` 且持变形球 → `Rolling`；蹲反方向 → 转向；蹲禁止正上瞄准；规则关闭时保持原 NES 分支（回归测试）。

**Steps (3):**
1. 写失败测试覆盖上述迁移表。
2. 实现现代下蹲分支；现代分支与既有 NES 分支互斥。
3. `cargo test -p game-core --locked`、全量测试通过。

**Commit (3):** `feat(core): 现代规则下蹲状态机（Phase 1 M2）`

### Task 4: 蹲姿碰撞/受击高度

**Files (4):**
- Modify: `crates/game-core/src/player.rs`（`CROUCH_HALF_HEIGHT` 与 `collision_half_height()`）
- 调整调用点（`sim.rs`/`pickup.rs`/`elevator.rs`/`enemies/skree.rs` 等已使用 `collision_half_height()` 的地方，先确认是否均走该访问器）

**Interfaces (4):**
- Produces: `CROUCH_HALF_HEIGHT`（以 MZM 站/蹲顶高差 8px 校准，记录在 spec 附录附录 A）；`collision_half_height()` 在现代下蹲时返回蹲姿值，关闭规则/非下蹲时不变。
- 单元测试：站 15/滚 8 不变；现代下蹲值；关闭规则时下蹲不被触发。

**Steps (4):**
1. 写失败测试：现代下蹲高度；默认不变化。
2. 实现常量与访问器分支；核对全部调用点。
3. 运行 `cargo test -p game-core --locked` 与 `cargo fmt --all -- --check` 确认通过。

**Commit (4):** `feat(core): 下蹲碰撞高度（Phase 1 M2）`

---

## 切片 M3：斜向瞄准与开火方向

### Task 5: `FireDirection` 与武器/投射物方向扩展

**Files (5):**
- Modify: `crates/game-core/src/player.rs`（`FireDirection` 增 `DiagonalUp`/`DiagonalDown`/`Downwards`）
- Modify: `crates/game-core/src/weapons.rs`
- Modify: `crates/game-core/src/projectile.rs`
- Modify: `crates/game-core/src/player.rs` 测试

**Interfaces (5):**
- Produces: `FireDirection` 5 方向；`FireRequest` 带现代瞄准方向；武器层按方向+facing 计算初速（数值取证自 MZM 并写入 spec 附录）。
- 单元测试：`FireDirection` 全覆盖；斜上/斜下/正下开火生成对应速度向量；默认规则只产生 Forwards/Upwards。

**Steps (5):**
1. 从 `refs/mzm` 取证斜向/向下弹道向量与速度表，写入 spec 附录 A。
2. 写失败测试；实现方向扩展与武器层分支。
3. `cargo test -p game-core --locked`、全量通过。

**Commit (5):** `feat(core): 斜向/向下开火方向（Phase 1 M3）`

### Task 6: 瞄准方向表（站/走/蹲/空中）

**Files (6):**
- Modify: `crates/game-core/src/player.rs`（瞄准更新函数与技术表）
- Modify: `crates/game-core/src/player.rs` 测试

**Interfaces (6):**
- Produces: 逐行实现 spec §4.4 瞄准表（`ModernAim`）；`tick_standing`/`tick_running_ground`/`tick_jumping`/`tick_aiming_up` 的现代分支调用统一瞄准更新函数。
- 单元测试：spec §4.4 每行至少一个用例（含 diagonalAim+up/down、空中 down、forward+down、蹲姿禁止正上、松开回前向）。

**Steps (6):**
1. 写失败测试覆盖瞄准表。
2. 实现统一瞄准更新函数并接入现代分支。
3. 运行 workspace 测试与格式检查确认通过。

**Commit (6):** `feat(core): 现代瞄准方向表（Phase 1 M3）`

---

## 切片 M4：空中向下/斜下瞄准与射击

### Task 7: 空中向下射击（跳跃向下攻击）

**Files (7):**
- Modify: `crates/game-core/src/player.rs`（跳跃相关分支的现代空中瞄准）
- Modify: `crates/game-core/src/weapons.rs`（向下弹道已由 Task 5 提供）
- Modify: `crates/game-core/src/projectile.rs`

**Interfaces (7):**
- Produces: 空中 `down`/`down+方向` → `ModernAim::Down`/`DiagonalDown`，开火生成正下/斜下 `FireRequest`；`air_down_aim` 规则关闭时不启用。
- 单元测试：跳跃、旋转跳、太空跳、螺旋攻击（能到达的路径）各姿态下的空中向下瞄准与开火；规则关闭时只上/前。

**Steps (7):**
1. 写失败测试。
2. 实现现代空中瞄准分支。
3. 执行全量测试与 fmt 检查。

**Commit (7):** `feat(core): 空中向下/斜下射击（Phase 1 M4）`

---

## 切片 M5：姿态渲染与素材登记

### Task 8: 现代姿态帧选择与占位素材

**Files (8):**
- Modify: `crates/game-render-nes/src/scene.rs`（或玩家精灵帧选择所在模块）
- Modify: `crates/game-app/src/view.rs`（如果姿势信息经 `PlayerView` 传递）
- New: `docs/findings/modern-player-action-assets.md`（素材来源/许可/自制登记）

**Interfaces (8):**
- Produces: 现代下蹲/斜上/斜下/空中下瞄准时的帧选择；规则关闭时帧选择不变；占位帧清晰标记，待正式素材替换。
- 单元测试：现代姿态映射到不同帧；默认关闭时帧不变（像素级对比现有测试）。

**Steps (8):**
1. 检查社区素材可行性与许可；不可得则自制占位帧并登记。
2. 写失败测试（姿态→帧映射）；实现渲染分支。
3. 全量测试、fmt、`gates/cli.py check` 通过。

**Commit (8):** `feat(render): 现代玩家姿态帧选择（Phase 1 M5）`

### Task 9: 正式素材替换（若 Task 8 为占位）

**Files (9):**
- 素材数据与登记文件（按实现选择的位置）

**Interfaces (9):**
- Produces: 正式帧替换占位；登记来源与许可不变。

**Steps (9):**
1. 替换帧数据并更新素材登记。
2. 全量测试、fmt 通过。

**Commit (9):** `feat(render): 现代化玩家动作正式素材（Phase 1 M5）`

---

## 切片 M6：输入脚本、录屏与验收

### Task 10: 可复算输入脚本与录屏

**Files (10):**
- New: `tools/` 或 `data/` 下的输入脚本（沿用既有脚本格式；确认所在目录与格式）
- Update: `docs/superpowers/plans/2026-12-30-phase1-modern-player-actions.md` 验收记录

**Interfaces (10):**
- Produces: 演示下蹲、斜向瞄准、空中向下射击的输入脚本；在 `game-pc` 下运行并产出录屏/截图。

**Steps (10):**
1. 编写可复算脚本，人工查看录屏确认动作可见。
2. 记录运行命令与产物路径；不把大体积录屏入库（按既有约定）。

**Commit (10):** `test(app): Phase 1 输入脚本与录屏验收`

### Task 11: 全量验收与独立 verifier 复核

**Files (11):**
- 无代码改动（必要时更新计划/规格验收记录）

**Steps (11):**
1. 跑 `cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；默认 256×224 像素不变；baseline 更新（新增测试数）。
2. 派独立 verifier 以证伪立场复核整个 Phase 1：独立跑四命令、核对默认关闭零变化、逐条核对瞄准/蹲姿/弹道证据、素材来源与许可、无 MZM 代码数据搬运。
3. verdict=pass 才算 Phase 1 完成；pass-with-changes/fail 则修复重提。

**Commit (11):** 视修复情况提交。
