# 现代化 Phase 1：现代玩家动作（下蹲 / 斜向瞄准 / 空中向下射击）实施计划

> 执行者：按任务顺序逐项落地；每完成一个切片提交后，派独立 verifier 以证伪立场复核（verdict=pass 才算完成）。
> 本计划实现 `docs/spec/modern-player-actions.md`（用户 m37741「先写 spec，按 B 走，完成后用子 agent 对抗复核」；m38182 每轮对抗验收；m38294 既有用例零回退；m41556 继续按规划推进）。
> 2026-12-30 修订：按 `verifier-p1-spec` 的 pass-with-changes 收口 P0/P1/P2——Running+下=斜下瞄准（非下蹲）、下蹲入口仅地面中立态、
> 站起计时器精确化（进入清 0、第 7 个按住前进 tick 站起、天花板阻挡不递增）、碰撞高度不改 `radius_y`（派生访问器 + 全直接消费者清单）、
> 输入接口定为独立 `ModernInput`（不改 `Buttons`/`InputFrame`）、`ModernRules::phase1()` 与 `--modern-actions` 映射、瞬态复位点、
> 渲染数据流、弹道证据进 spec 附录 A（Task 5 不再留取证到实现时）、可达姿态矩阵（删不可达太空跳/螺旋项）、补负例、Task 6/7 边界拆分。
> 2026-12-30 第二轮修订（verifier-p1-spec 复核 `8ecf34fa`）：Task 1 补 `ModernRules::phase1()` + 测试并更正 baseline 记录；Task 2 输入定案为
> `game-domain` 的 `ModernInput` + `game-shell-pc` 键位读取（Phase 1 仅键盘左 Shift/右 Alt，手柄推迟）；`diagonal_aim_state` 独立状态与互斥瞄准表；
> `ShotDirection` 放 `game-domain`、`Fixed::new` 与投射物 Q8.8 余量累计；Task 5 补 `game-app/src/view.rs` 与 render-nes 测试字面量；
> Task 10 补 `game-app/src/script.rs` 现代输入脚本语法；Task 7 删旋转跳瞄准目标（滚球空中保持 Forward）；复位点调用清单与测试。

**Goal:** 在默认关闭的现代规则集下，为玩家增加地面下蹲、地面斜向瞄准、空中向下/斜下瞄准并射击三个现代动作；语义参考 MZM 状态机，默认 NES 保真路径零变化。

**Architecture:** 现代规则集与输入开关放在 `game-domain`（`ModernRules`/`ModernPose`/`ModernAim`/`ModernInput` 值类型与默认常量）；玩家状态机与开火方向扩展放在 `game-core`（独立现代分支，不改 `PlayerAction` 词表与默认状态机）；渲染帧选择放在 `game-render-nes`/`game-app`；启动参数解析与键位放在 `game-pc`。约定：新增抽象必须有生产消费者与测试。

**Tech Stack:** Rust workspace（edition 2021）、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`。

**Spec:** `docs/spec/modern-player-actions.md`

## Global Constraints

- 现代规则默认关闭；关闭时行为、像素、契约与当前版本一致（现有测试全绿，默认 256×224 像素不变）。
- 不改变 `PlayerAction` 10 态词表、`PlayerSnapshot` 字段、`SaveSnapshotV3` 布局与契约 43 字段/15 事件/84 场景；现代姿态/瞄准/计时器瞬态，不持久化。
- 不修改 `Buttons` / `InputFrame`（独立 `ModernInput`）；不改变 `Sim::new`/`SimSession::new` 签名（新增 setter/访问器，默认关闭）。
- 不搬 MZM 代码/数据/GBA 图形；新动作素材按 spec §4.6 优先社区 NES 风格素材（登记来源与许可），否则自制并登记；占位帧与正式素材分步验收。
- strict 目录（`crates/game-domain/src`、`crates/game-engine/src`、`crates/game-core/src`、`crates/game-render/src`、`crates/game-app/src`）禁 NES 标识符与地址字面量；生产逻辑禁 `std::env::var*` 诊断钩子（开关走启动参数）。
- 依赖方向不变（domain 零依赖；core 允许 domain/data；render-nes 允许 render/data；app 不依赖后端；pc 组合根）；门禁改动单独 commit，不绕过/弱化门禁。
- 每切片完成后跑：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`，并派独立 verifier 对抗复核 pass；测试数变化时 `baseline update` 单独 commit（含原因与 Evidence）。

## Review Focus

- 现代规则关闭时，下蹲/斜向/向下瞄准分支完全不参与：既有移动、变形球、跳跃、开火、死亡链与存档恢复测试零回退。
- 现代规则开启时，地面中立态（Standing/AimingUp）按 `down` 先下蹲而不是直接变形球；`Running + down` 是斜下瞄准（MZM `SamusRunning` 无下蹲）；蹲姿再按 `down` 且持变形球能力才变形。
- 蹲姿碰撞/受击高度变化只影响现代规则路径，不修改 `Player.radius_y`（存档字段保持 15、站立 15、滚球 8）；站起净空用站立高度判定。
- 瞄准方向表逐行对齐 `docs/spec/modern-player-actions.md` §4.4（含独立 `diagonal_aim_state`、Running+down=DiagonalDown、`diagonal_aim_state` 按住保持语义、下蹲禁正上、站起 timer>0 不立即 Up）；斜向/向下发射的投射物速度（Q8.8 精确值、5 tick 累计位置）、碰撞与轨迹可观察、可测试。
- 空中向下/斜下瞄准与射击仅在可达姿态（Jumping/JumpingAimingUp）下生效；`Rolling` 空中无环臂保持 Forward、不产生向下/斜下 FireRequest；太空跳/螺旋攻击不可达不列测试。
- 素材占位不进入默认 NES 路径；素材来源记录齐全，不复制 MZM 图形。

---

## 切片 M1：现代规则开关与对角瞄准输入

### Task 1: `ModernRules`/`ModernPose`/`ModernAim` 值类型

**Files (1):**
- New: `crates/game-domain/src/modern.rs`
- Modify: `crates/game-domain/src/lib.rs`

**Interfaces (1):**
- Produces: `ModernRules { enabled, crouch, diagonal_aim, air_down_aim }`（`Default` 全 false、`off()`、`phase1()` 全 true）、`ModernPose { Standing, Crouching }`、`ModernAim { Forward, Up, DiagonalUp, DiagonalDown, Down }`。
- 单元测试：默认关闭；开启字段独立；`phase1()` 全 true 且各 `*_active()` 生效；`ModernAim` 枚举完整性。

**Steps (1):**
1. 写失败测试：`modern_rules_default_off`、`modern_rules_flags_are_independent`、`modern_rules_phase1_enables_all`。
2. 实现 `modern.rs` 并从 `lib.rs` 导出。
3. `cargo test -p game-domain --locked` 通过。

**Commit (1):** `feat(domain): 现代规则集与姿态/瞄准值类型（Phase 1 M1）`

### Task 2: 独立 `ModernInput` 与启动参数开关

**Files (2):**
- Modify: `crates/game-domain/src/modern.rs`（独立 `ModernInput { diagonal_aim: bool }`，默认 false；不改 `Buttons`/`InputFrame`）
- Modify: `crates/game-core/src/sim.rs`（`Sim::set_modern_rules`/`set_modern_input` 与访问器，默认关闭/false）
- Modify: `crates/game-app/src/session/mod.rs`（`SimSession::set_modern_rules`/`set_modern_input` 转发，默认关闭/false）
- Modify: `crates/game-shell/game-shell-pc/src/lib.rs`（`PcInput` 增加左 Shift/右 Alt 按住读取的现代输入访问器）
- Modify: `crates/game-pc/src/main.rs`（`--modern-actions` 解析 → `ModernRules::phase1()`；每帧从 `PcInput` 读取键盘左 Shift/右 Alt → `ModernInput.diagonal_aim`；帮助文案）
- 修改 `SimSession::new` 的调用点无需改动（签名不变）；Phase 1 只做键盘，手柄推迟（仓库无手柄输入后端）

**Interfaces (2):**
- Produces: `ModernInput { diagonal_aim: bool }`（独立类型）、`Sim::set_modern_rules/set_modern_input` + 访问器、`SimSession` 同名转发、`--modern-actions` 帮助文案；`--modern-actions` 等价 `ModernRules::phase1()`（全组合测试：off / enabled-only / 单特性 / phase1）。
- 单元测试：默认 `ModernRules::off()` 与 `ModernInput::default()`；`--modern-actions` 纯函数解析测试（若不可单测则抽纯函数 + 测试）；`ModernRules` 组合生效语义（`enabled && feature`）；`game-pc` 命令行解析与 `PcInput` 键位映射测试（若 `PcInput` 不可单测则抽纯函数键位映射）。

**Steps (2):**
1. 写失败测试：默认输入/规则关闭；规则组合矩阵；启动参数解析纯函数；键位映射纯函数。
2. 实现独立 `ModernInput`、会话/仿真 setter 与访问器、`game-shell-pc` 键位读取、`--modern-actions` 接线。
3. `cargo test --workspace --locked`、`cargo fmt --all -- --check`、contract/gates 通过。

**Commit (2):** `feat(input): 独立现代输入层与规则开关管道（Phase 1 M1）`

---

## 切片 M2：下蹲状态机

### Task 3: 下蹲迁移与动作分支（默认关闭不生效）

**Files (3):**
- Modify: `crates/game-core/src/player.rs`（`ModernPose`/`ModernAim`/`DiagonalAim`/`modern_crouch_timer` 瞬态字段与下蹲迁移分支、`reset_modern_state()` 调用点）
- Modify: `crates/game-core/src/sim.rs`（把 `ModernRules`/`ModernInput` 传进 player tick 上下文；死亡/重生/换房/电梯/`restore_snapshot`/`reset_to_new_life` 等复位点调用 `reset_modern_state()`）
- Modify: `crates/game-app/src/session/save.rs`（读档路径核对/调用 `reset_modern_state()`；必要时在 session 恢复处补位）
- Modify: `crates/game-core/src/player.rs` 测试

**Interfaces (3):**
- Produces: `Player::modern_pose: ModernPose`（默认 Standing）、`Player::modern_aim: ModernAim`（默认 Forward）、`Player::diagonal_aim_state: DiagonalAim`（默认 None）、`Player::modern_crouch_timer: u8`（默认 0）；下蹲迁移函数（仅 `rules.enabled && rules.crouch` 时执行）；`reset_modern_state()`。**2026-12-30 注**：瞄准纯函数 `resolve_modern_aim(..., diagonal_aim_state: &mut DiagonalAim, ...) -> ModernAim`（或返回 `(ModernAim, DiagonalAim)` 由调用方回写）推迟到 Task 6 实现，Task 3 下蹲期间 `modern_aim` 暂时保持 Forward；本仓无 Skid 动作状态，Skid 只清 `DiagonalAim` 的规则在实现 Skid 前不适用。
- 单元测试（逐条对应 spec §4.3，含负例）：`Standing`/`AimingUp` 的 `changed.down` → 下蹲（`diagonal_aim_state == DiagonalAim::None || current_aim == ModernAim::DiagonalDown`）；`Rolling` 空中保持 `Forward` 且不产生向下/斜下 `FireRequest`；`Running` + `down` 不下蹲（Task 6 验证其斜下瞄准）；下蹲 `changed.up` 无阻挡 → 站起；下蹲 `changed.up` + `diagonal_aim_state==DiagonalAim::Down`（或当前 aim=DiagonalDown）→ 不站起（负例）；下蹲按住面向方向：第 1..6 tick 不站起、第 7 tick 站起（天花板挡住时不站起且 timer 不递增，负例）；进入下蹲 timer 清 0、未按住前进方向 timer 归 0；下蹲 `jump` 无阻挡 → 跳跃；下蹲 `jump` + 天花板 → 不跳（负例）；下蹲 `down` 且持变形球 → `Rolling`；下蹲 `down` 无变形球 → 不 Rolling（负例）；下蹲反方向 → 翻转 facing 保持下蹲；下蹲禁止正上瞄准；规则关闭时保持原 NES 分支（`Standing + down` 仍走原变形球/滚球路径，回归测试）；复位点测试：死亡/重生/换房（门/电梯）/Morph/读档后 `ModernPose==Standing`、`ModernAim==Forward`、`DiagonalAim==None`、timer==0；Skid 切换只清 `DiagonalAim`（MZM `:2281`/`:2287`，复位表见 spec §4.7）。

**Steps (3):**
1. 写失败测试覆盖上述迁移表与负例。
2. 实现现代下蹲分支（按 spec §4.3 tick 顺序 1–7）；现代分支与既有 NES 分支互斥。
3. `cargo test -p game-core --locked`、全量测试通过。

**Commit (3):** `feat(core): 现代规则下蹲状态机（Phase 1 M2）`

### Task 4: 蹲姿碰撞/受击高度

> 【2026-12-30 更正】原 Task 4 的 `CROUCH_HALF_HEIGHT=7` 对称半径会让蹲姿脚底下坠并站起嵌入地面（见 spec §4.3 更正）；现改为 `CROUCH_HALF_HEIGHT=11` + `CROUCH_CENTER_SHIFT=4`（中心下移 4px，顶 y-7/底 y+15），证据 MZM `sSamusHitboxData`（`refs/mzm/src/data/samus/samus_animation_pointers.c:3764-3790`）。

**Files (2):**
- Modify: `crates/game-core/src/player.rs`（`CROUCH_HALF_HEIGHT=11`、`CROUCH_CENTER_SHIFT=4`、`collision_half_height()` 现代分支、`standing_clearance_half_height()`、`modern_standing_clearance_blocked()`（几何顶行瓦片重叠检查，**不走** NES `check_move_up` 的 `& 7` 对齐门）、进入/站起/蹲跳/变形/复位/导出快照的中心偏移维护；不修改 `radius_y`）
- Modify: `crates/game-core/src/tile_blast.rs:308`（改走 `collision_half_height()`；水平块检测/竖直移动/`check_move_down`/`standing_on_elevator`/`check_move_up` 同文件 player.rs 内已切换）

**Interfaces (4):**
- Produces: `CROUCH_HALF_HEIGHT=11`、`CROUCH_CENTER_SHIFT=4`、`collision_half_height()`（现代下蹲返回 11，否则原逻辑）、`standing_clearance_half_height()=15`（站起/蹲跳净空按站立中心检查）、`modern_standing_clearance_blocked(room, standing_y)`（站立盒顶行几何重叠判定，真实地面 y=177 禁止复用 NES 对齐门）；`PlayerSnapshot.radius_y` 保持 15、position.y 导出站立中心。
- 单元测试：默认关闭站立 15/滚球 8 不变；开启下蹲 `collision_half_height()==11`、几何顶 y-7/底 y+15、中心 y+4、`radius_y` 仍 15、多帧贴地；站起/蹲跳/变形/规则关闭/死亡等复位中心回站立；低天花板（真实地面 y=181 蹲姿 / y=177 站立，实心行 20）阻止站起与蹲跳；蹲姿存档读档后 `radius_y==15` 且站位/中心复位；`reset_modern_state()` 撤销偏移。

**Steps (4):**
1. 写失败测试：蹲姿高度/中心偏移/脚底保持、站起净空、低天花板、中心复位、存档不变、默认不变化。
2. 实现常量与派生访问器、`check_move_up_from()`、中心偏移维护与物理消费者切换，并同步 spec/plan 更正。
3. 运行 `cargo test -p game-core --locked` 与 `cargo fmt --all -- --check` 确认通过。

**Commit (4):** `feat(core): 下蹲碰撞高度与净空检查（Phase 1 M2）`

---

## 切片 M3：斜向瞄准与开火方向

### Task 5: `FireDirection` 与武器/投射物方向扩展（spec 附录 A 已随 2026-12-30 修订落地）

**Files (8):**
- Modify: `crates/game-core/src/player.rs`（`ShotDirection` 5 方向由 `game-domain` 提供，`pub type FireDirection = game_domain::ShotDirection`；`FireRequest` 仍 `{direction, facing, origin}`；`Fixed::new(int: i8, frac: u8)` 公开构造器与 `pub fn q8(self) -> i16` 值访问器，沿用二补码 Q8.8：`Fixed::new(-3, 51)` = −2.8008）
- Modify: `crates/game-core/src/weapons.rs`（5 方向速度/枪口偏移/动画帧选择 + `move_projectile` 用 Q8.8 余量累计向零截断）
- Modify: `crates/game-core/src/projectile.rs`（`Projectile.upward: bool` → `direction: ShotDirection` + 每轴 `subpixel_x/y` 余量；移动/碰撞/翻转）
- Modify: `crates/game-domain/src/modern.rs` + `crates/game-domain/src/lib.rs`（`ShotDirection` 定义与导出）
- Modify: `crates/game-render/src/view.rs` 的 `ProjectileView.direction: ShotDirection`；`crates/game-render-nes/src/scene.rs` 仅测试字面量补 `direction`（方向字段暂无 render-nes 消费者，帧选择在 Task 8/9）
- Modify: `crates/game-app/src/view.rs`（构造 `ProjectileView` 补 `direction`）与 `crates/game-render-nes/src/scene.rs` 测试字面量
- Modify: `crates/game-core/src/player.rs`、`crates/game-core/src/weapons.rs`、`crates/game-core/src/projectile.rs` 测试

**Interfaces (5):**
- Produces: `ShotDirection` 5 方向（`game-domain`，core 以 `FireDirection` 别名沿用）；`FireRequest { direction, facing, origin }`（单一方向字段）；`Projectile.direction: ShotDirection` + `subpixel_x/y` 余量；`Fixed::new(int: i8, frac: u8)`（`Fixed::new(-3,51)`=−2.8008）；`Fixed::q8() -> i16` 供余量累计；速度按 spec §4.5/附录 A：Forwards/Upwards 4 px/tick 不变，DiagonalUp/DiagonalDown 每轴 `Fixed::new(2, 205)`（≈2.8 px/tick，向零截断累计，5 tick 位置正 2,5,8,11,14 / 负 -2,-5,-8,-11,-14）且 x 符号按 facing，Downwards y=+4 px/tick；枪口偏移按 spec §4.5 表；占位帧：常规弹 27、导弹 141/139/143 映射。
- 单元测试：5 方向速度/每 tick 位移/面向翻转/枪口偏移/命中销毁；`Fixed` 数值精确断言与 5 tick 累计位置序列（正/负 2.8008）；默认规则只产生 Forwards/Upwards 且速度/帧/像素不变（回归）；`FireRequest` 字面量更新点全编译通过。

**Steps (5):**
1. 写失败测试：5 方向开火与投射物移动/碰撞/翻转；5 tick 累计位置；默认方向不变。
2. 实现方向扩展（`ShotDirection`、`FireDirection` 别名、`Fixed::new`、`FireRequest` 消费点、`Projectile` 余量、`weapons::move_projectile`/`fire`、`place_at_arm_cannon` 偏移、帧选择占位映射、`ProjectileView.direction`）。
3. `cargo test -p game-core -p game-render -p game-render-nes --locked`、全量通过、fmt/contract/gates 通过。

**Commit (5):** `feat(core): 斜向/向下开火方向与弹道（Phase 1 M3）`

**落地记录（2026-12-30）**：`ShotDirection` 已加入 `game-domain` 并由 `player.rs` 以 `FireDirection` 别名沿用；`Fixed::new/q8` 与 `move_projectile` Q8.8 余量累计已实现；`weapons.rs` 5 方向速度/枪口偏移/占位帧；`ProjectileView.direction` 透传（`game-app/src/view.rs` 与 scene 测试字面量）；测试：5 方向开火参数表、波束斜向/向下枪口偏移、导弹占位帧、斜向 5 tick 累计（正 717/−717，位移 2,5,8,11,14）、默认 Forwards/Upwards 整数步长余量 0、`Fixed::new` 二补码语义。

### Task 6: 瞄准方向表（纯函数 + 地面/蹲姿/行走接入）

**Files (6):**
- Modify: `crates/game-core/src/player.rs`（`DiagonalAim` 独立状态；统一 `resolve_modern_aim` 纯函数与技术表；`tick_standing`/`tick_running_ground` 的现代分支调用；下蹲瞄准更新；`diagonal_aim_state` 复位）
- Modify: `crates/game-core/src/player.rs` 测试（瞄准方向表与纯函数）

**Interfaces (6):**
- Produces: 纯函数 `resolve_modern_aim(..., diagonal_aim_state: &mut DiagonalAim, ...) -> ModernAim`（或返回 `(ModernAim, DiagonalAim)`）逐行实现 spec §4.4 全表（含独立 `DiagonalAim` 状态语义、Running+down=DiagonalDown、下蹲 Forward、空中行——空中仅纯函数覆盖，接线留给 Task 7）；`tick_standing`/`tick_running_ground`/下蹲分支接入；站起后 `crouch_timer>0` 不立即 Up、timer 每帧递减；Morph/Skid 切换时 `diagonal_aim_state` 清 None。
- 单元测试：spec §4.4 每行至少一个用例（含 `aim=Up` + `DiagonalAim::None` + 按住 diagonal → DiagonalUp；`aim=Up` + `DiagonalAim::Up` + 继续按住 → 保持 DiagonalUp；`DiagonalAim::Down` + 松开 down 仍按住 → 保持 DiagonalDown；松开 diagonal → 状态归 None 并回非 diagonal 判定；Running+down=DiagonalDown、Running+up=DiagonalUp、下蹲无 `diagonal_aim_state`→Forward、下蹲禁正上、站立 timer>0 不 Up、松开回前向；Morph/Skid 切换清 `DiagonalAim`）；默认关闭时瞄准行为不变。

**Steps (6):**
1. 写失败测试覆盖瞄准表（纯函数全覆盖 + 地面/行走/下蹲接线）。
2. 实现纯函数与地面/下蹲/行走接入；确认不改变空中默认 NES 行为。
3. 运行 workspace 测试与格式检查确认通过。

**Commit (6):** `feat(core): 现代瞄准方向表（Phase 1 M3）`

**落地记录（2026-12-30）**：`crates/game-core/src/player.rs` 新增 `AimPose { Standing, Running, Crouching, Air }`、`resolve_modern_aim(...) -> (ModernAim, DiagonalAim)` 与 `fire_direction_for_aim`；`tick_standing`/`tick_aiming_up`/`tick_running_ground`/`tick_modern_crouch`/`stand_from_crouch` 接入（`diagonal_aim_active()` 控制地面/行走/蹲姿；下蹲按上站起按 MZM `SamusSetPose`→`SamusCheckCarryFromCopy`（`refs/mzm/src/samus.c:2240-2247`，经 `SamusSetPose` `:2554-2555` 默认分支）置 `crouch_timer=6`、`SamusStanding`（`:4100-4101`）每帧先递减再瞄准，6 帧后才允许正上；其他姿态切换按 `SamusCopyData`（`:2564` 起）清 `timer=0`；下蹲/站立 down 不再直接进 NES Rolling；verifier-p1-m3b P1 已修）；`modern_standing_clearance_blocked` 对出界行（`row >= layout.rows`）按可通行处理（verifier-p1-m2b P2-1）。纯函数覆盖 spec §4.4 全表（含空中行，接线留 Task 7）与 P1-1 回归（AimingUp+held down、落地 held up+down）；斜向/向下波束轨迹占位说明见 spec §4.5。

---

## 切片 M4：空中向下/斜下瞄准与射击

### Task 7: 空中向下射击（跳跃向下攻击）

**Files (7):**
- Modify: `crates/game-core/src/player.rs`（`tick_jumping`/`tick_jumping_aiming_up` 等空中分支的现代瞄准接入与开火方向映射）
- Modify: `crates/game-core/src/player.rs` 测试（空中瞄准与开火）

**Interfaces (7):**
- Produces: 空中（可达姿态：`Jumping`、`JumpingAimingUp`；`Rolling` 空中不瞄准）`up`/`down`/`up+facing`/`down+facing`/无输入 → `ModernAim` 按 §4.4；开火按当前 `ModernAim` 生成 `FireRequest`；`air_down_aim` 规则关闭时不启用向下/斜下；`diagonal_aim` 关闭时不启用 `diagonal_aim_state` 按住分支。
- 单元测试：跳跃、跳跃瞄准（可达路径）各姿态的空中向下/斜下瞄准与开火；`Rolling` 空中保持 Forward 且不产生向下/斜下 FireRequest；方向关闭时的负例；默认关闭时空中只上/前（回归）。

**Steps (7):**
1. 写失败测试（可达姿态矩阵 + 规则关闭负例）。
2. 实现现代空中瞄准/开火分支（复用 Task 6 纯函数与 Task 5 弹道）。
3. 执行全量测试与 fmt 检查。

**Commit (7):** `feat(core): 空中向下/斜下射击（Phase 1 M4）`

**落地记录（2026-12-30）**：`crates/game-core/src/player.rs` 新增 `Player::modern_air_aim(held) -> bool`（`resolve_modern_aim(AimPose::Air, ...)` + `air_down_aim`/`diagonal_aim` 掩码：`air_down_aim` 关闭时 Down/DiagonalDown 回退 Forward；`diagonal_aim` 关闭时 DiagonalUp 回退 Up、DiagonalDown 回退 Down，且不启用 diagonal 按住分支）。`tick_jumping` 与 `tick_running_air` 顶部调用（`Rolling` 空中保持 Forward 不变）；两处开火方向改为 `fire_direction_for_aim(self.modern_aim)`；`Jumping→JumpingAimingUp` 及 `ANIM_JUMP_POINT_UP` 切换仅在 aim==Up 时发生。新增 3 测试：`modern_jumping_air_aim_matrix_and_fire`（Jumping 下 down/down+right/up+right/up + diagonal 按住 + 开火方向）、`modern_jumping_aiming_up_fires_diagonal_down_and_down`、`modern_air_aim_feature_masks_and_default_legacy`（仅 air_down_aim、仅 diagonal_aim、默认关闭）。

---

## 切片 M5：姿态渲染与素材登记

### Task 8: 现代姿态帧选择与占位素材

**Files (8):**
- Modify: `crates/game-render/src/view.rs`（`PlayerView` 增 `modern_pose: ModernPose`、`modern_aim: ModernAim`，旧构造点默认值兼容）
- Modify: `crates/game-app/src/view.rs`（构造 `PlayerView` 时从 `Player` 拷贝瞬态字段）
- Modify: `crates/game-render-nes/src/scene.rs`（`samus_frame_sprites` 现代姿态/瞄准分支与占位帧映射；默认路径像素不变）
- New: `docs/findings/modern-player-action-assets.md`（素材来源/许可/自制登记模板与占位说明）
- Modify: `crates/game-render-nes/src/scene.rs` 测试

**Interfaces (8):**
- Produces: 现代下蹲/斜上/斜下/空中下瞄准时的帧选择（占位复用现有 NES 帧：下蹲暂用 Standing 帧，斜向/向下暂用 Forwards/Upwards 或帧 27；占位映射表集中定义并标记）；规则关闭/姿态 Standing+Forward 时帧选择与像素不变；`PlayerView` 字面量全部更新。
- 单元测试：现代姿态映射到不同帧；默认关闭时帧不变（像素级对比现有测试）。

**Steps (8):**
1. 检查社区素材可行性与许可；不可得则先用占位帧并在素材登记文件登记占位状态。
2. 写失败测试（姿态→帧映射 + 默认像素不变）；实现 `PlayerView` 字段、view 拷贝、渲染分支。
3. 全量测试、fmt、`gates/cli.py check` 通过。

**Commit (8):** `feat(render): 现代玩家姿态帧选择（Phase 1 M5）`

2026-12-30 落地记录（Task 8）：`crates/game-render/src/view.rs` `PlayerView` 增 `modern_pose`/`modern_aim` 字段，`crates/game-render/src/lib.rs` 再导出 `ModernAim`/`ModernPose`/`ShotDirection`（game-render-nes 仅依赖 game-render）；`crates/game-app/src/view.rs` 两处构造点拷贝/默认；`crates/game-render-nes/src/scene.rs` 新增 `modern_samus_frame` 占位映射（Standing+Forward 恒等、下蹲复用站立帧、斜上 16/18→56/57、斜下/向下 56/57→16/18）并同时用于 `samus_frame_sprites` 与 `frame_radius_x` 可见性；测试 `modern_samus_frame_maps_placeholder_frames_and_default_is_identity`、`modern_player_view_changes_samus_sprites_and_default_stays_identical`；素材占位登记 `docs/findings/modern-player-action-assets.md`。默认 NES 路径像素不变（恒等映射），game-render-nes 52 tests 通过。

### Task 9: 正式素材替换（若 Task 8 为占位）

**Files (9):**
- New/Modify: `crates/game-render-nes/src/` 现代帧表模块（独立于 ROM pack 与 NES 帧表）
- Update: `docs/findings/modern-player-action-assets.md`（帧 ID、尺寸、来源、许可）
- Modify: `crates/game-render-nes/src/scene.rs`（占位映射 → 正式帧 ID）

**Interfaces (9):**
- Produces: 正式帧替换占位；登记来源与许可不变；默认 NES 路径帧表/像素不变。

**Steps (9):**
1. 替换帧数据并更新素材登记（含许可与来源指针）。
2. 全量测试、fmt 通过。

**Commit (9):** `feat(render): 现代化玩家动作正式素材（Phase 1 M5）`

**落地记录（2026-12-30，素材来源经用户 m44355 认可：自制重排，不用社区素材；实际提交 `5052c361` 标题为 `feat(render): 现代化玩家动作正式素材与 Phase 1 验收收口（Task 9）`，含 verifier-p1-final 的 P1/P2 修复）**：新建 `crates/game-render-nes/src/modern_frames.rs`（`crouch_tiles` 下蹲 7 精灵、`aim_overlay` 斜/下手臂 105 叠加、`strip_arms` 去手臂、`projectile_tiles` 斜向 94/95 与向下 20/36 导弹、`place` 镜像 `dx'=-dx-8`+flip_h）；`scene.rs` 集成并删除占位 `modern_samus_frame`；`weapons.rs` 斜/下导弹按朝向选 141/139；`docs/findings/modern-player-action-assets.md` 重写为正式登记（全部图块为现有 CHR 重排、无外部素材、无 MZM 搬运）；`cargo fmt --all -- --check` 通过；`cargo test --workspace --locked` 1097 passed / 0 failed（较 Task 11 的 1092 增 5：下蹲/瞄准组合、镜像、PlayerView 现代帧、导弹方向重排、Wave 波表）；`python3 tools/contract/run.py check` 通过；默认 NES 路径帧表与像素不变（`modern_frames_place_mirrors_and_keeps_default_pixels` 等）。

---

## 切片 M6：输入脚本、录屏与验收

### Task 10: 可复算输入脚本与录屏

**Files (10):**
- Modify: `crates/game-app/src/script.rs`：`KeyWindow` 增 `diagonal_aim: bool`（或 `modern: ModernInput`）；`parse_line` 解析独立 `DIAG` token 写入该字段而不塞进 `PadState`；`Script` 增 `modern_input_at(frame) -> ModernInput` 访问器；headless/窗口脚本播放路径调用该访问器设置 `ModernInput`
- New: `data/scenarios/phase1-modern-actions.script`（既有帧区间格式 + `DIAG` 键；与既有脚本目录一致）
- Update: `docs/superpowers/plans/2026-12-30-phase1-modern-player-actions.md` 验收记录

**Interfaces (10):**
- Produces: 脚本语法支持 `DIAG`（写入 `KeyWindow.diagonal_aim`/`ModernInput.diagonal_aim`，不进入 `PadState`）；`parse_line`/`parse_keys` 对 `DIAG` 的行为与未知 token 拒绝有测试；`Script::modern_input_at(frame)` 访问器；headless/窗口脚本播放同时设置 `ModernRules::phase1()`（`--modern-actions` 时）与逐帧 `ModernInput`（`modern_input_at`）。

**Steps (10):**
1. 写失败测试：`parse_keys`/脚本解析接受 `DIAG` 并映射到 `ModernInput.diagonal_aim`，未知 token 仍拒绝。
2. 实现 `script.rs` 扩展与 headless/窗口播放的 `ModernInput` 注入；编写 `data/scenarios/phase1-modern-actions.script`（站立→下蹲→蹲射→站起→斜向瞄准（DIAG + 方向）→斜射→跳跃→空中向下射击）。
3. `game-pc --modern-actions --script data/scenarios/phase1-modern-actions.script --headless` 可复算运行，人工查看录屏/截图确认动作可见；不把大体积录屏入库。

**Commit (10):** `test(app): Phase 1 输入脚本与录屏验收`

**落地记录（2026-12-30）**：`crates/game-app/src/script.rs` 的 `KeyWindow` 增 `diagonal_aim: bool`，`parse_line` 支持独立/组合 `DIAG` token（不进入 `PadState`），新增 `Script::modern_input_at(frame)` 与解析测试；`crates/game-pc/src/main.rs` 脚本分支逐帧注入 `session.set_modern_input(...)`；`data/scenarios/phase1-modern-actions.script` 覆盖下蹲/蹲射、行走斜上瞄准与开火、跳跃空中正下/斜下瞄准与开火（时序避开 f362..=f801 开场控制锁与 f1000 起始房敌人到达）；`crates/game-app/src/session/tests.rs` 的 `session_phase1_script_drives_modern_crouch_and_air_aim` 与 `session_phase1_script_keeps_nes_behavior_when_rules_off` 以正式脚本断言现代动作与默认关闭回归。DIAG 位置解析按 `KEYS [KEYS2] [DIAG]` 固定列位（仅允许行尾，`RIGHT NONE DIAG` 正确、`DIAG DOWN` 报错），verifier-p1-t10 P2-1 已收口。

**落地记录（2026-12-30）**：`cargo fmt --all -- --check` 通过；`cargo test --workspace --locked` 1092 passed / 0 failed；`python3 tools/contract/run.py check` 43 字段/15 事件/84 场景/0 容差 mapping_version=7d519c0afdbfad1bf5f1c2764bfc5a2ca02ad13caf573f1e4d3680b8e8cd3a8a；`python3 gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（l4 显式 SKIP）；`./target/debug/game-pc --headless --modern-actions --script data/scenarios/phase1-modern-actions.script --frames 1100` 退出 0；窗口模式 X11 同脚本截帧确认下蹲位移、奔跑斜向瞄准、跳跃空中姿态渲染正常（占位素材下姿态帧暂复用 NES 帧，正式素材差异留 Task 9）；默认关闭回归由 `session_phase1_script_keeps_nes_behavior_when_rules_off` 与渲染默认恒等测试覆盖；无大体积录屏入库。独立 verifier-p1-t10 复核通过（P2 项已收口：DIAG 位置解析、MZM 引用归属）。

### Task 11: 全量验收与独立 verifier 复核

**Files (11):**
- 无代码改动（必要时更新计划/规格验收记录）

**Steps (11):**
1. 跑 `cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；默认 256×224 像素不变；baseline 更新（新增测试数，单独 commit 含 Evidence）。
2. 派独立 verifier 以证伪立场复核整个 Phase 1：独立跑四命令、核对默认关闭零变化、逐条核对瞄准/蹲姿/弹道证据、素材来源与许可、无 MZM 代码数据搬运；验收脚本 `data/scenarios/phase1-modern-actions.script` 与录屏/截图产物路径（`target/phase1-modern-actions.*`，不入库）写入验收记录。
3. verdict=pass 才算 Phase 1 完成；pass-with-changes/fail 则修复重提。

**Commit (11):** 视修复情况提交。

**落地记录（2026-12-30，verifier-p1-final 收口）**：`verifier-p1-final` 对 `0c4c9df3..493db4c9` 结论 pass-with-changes，P1/P2 全部收口后重跑：
- P1-1：`crates/game-core/src/weapons.rs` `update_wave` 仅 `Forwards/Upwards` 走波表，现代斜/下波束保持方向速度；回归 `modern_wave_beam_diagonal_and_downward_keep_direction_velocity`。
- P2-1：下蹲入口同帧开火边沿（`advanced_modern_crouch` 在进入下蹲的 tick 处理射击边沿），测试 `modern_crouch_entry_fires_on_same_frame_edge`；P2-6：`down_roll`/`tick_aiming_up` 以 `!modern_rules.enabled` 门控（仅开 `diagonal_aim` 也不触发 NES 滚球），测试 `modern_enabled_without_crouch_disables_nes_down_roll` + `modern_diagonal_aim_only_disables_nes_down_roll`。
- 文档：spec §3 行号过期注记、§4.1 组合语义、§4.3 MZM 行号 `:4297-4299`、§4.5 波束限制、§4.6 Task 9 帧表与 `modern_frames.rs` 数据流；素材登记改正式条目。
- 验证：`cargo fmt --all -- --check` 通过；`cargo test --workspace --locked` 1097 passed / 0 failed；`python3 tools/contract/run.py check` 43 字段/15 事件/84 场景/0 容差 mapping_version=7d519c0afdbfad1bf5f1c2764bfc5a2ca02ad13caf573f1e4d3680b8e8cd3a8a；`python3 gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（l4 显式 SKIP；ratchet 1092→1097 经 baseline update 单独 commit 后 OK）；`./target/debug/game-pc --headless --modern-actions --script data/scenarios/phase1-modern-actions.script --frames 1100` 退出 0；窗口截帧产物 `target/phase1-modern-actions-montage.png`（不入库）。
- 验收脚本与产物路径：`data/scenarios/phase1-modern-actions.script`；`target/phase1-modern-actions-montage.png`；`/tmp/p1shots*`（临时）。

> 【2026-12-30 更正，verifier-p1-final2 复核】本记录原先引用的三个测试名与实现不符（`wave_beam_modern_directions_keep_velocity`/`modern_crouch_entry_fires_on_same_tick_as_aim`/`only_diagonal_aim_does_not_trigger_nes_down_roll`），已改为实际名 `modern_wave_beam_diagonal_and_downward_keep_direction_velocity`（`crates/game-core/src/weapons.rs:1992`）、`modern_crouch_entry_fires_on_same_frame_edge`（`crates/game-core/src/player.rs:6563`）、`modern_enabled_without_crouch_disables_nes_down_roll`（`crates/game-core/src/player.rs:6586`）；另补 `modern_diagonal_aim_only_disables_nes_down_roll` 覆盖仅开 `diagonal_aim` 的组合。素材登记同步去掉未使用的 45/46 图块并修正下蹲包围盒为 20×24（x[-8,+12) y[-12,+12)）；脚本头注释帧数统一为 1100。
