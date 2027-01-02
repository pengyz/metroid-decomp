# 现代玩家动作规格（Phase 1：下蹲 / 斜向瞄准 / 空中向下射击）

> 状态：2026-12-30 提案 v2（已按独立 `verifier-p1-spec` 的 pass-with-changes 结论修订：Running+下=斜下瞄准、
> 下蹲入口收敛为地面中立态、站起计时器精确化、碰撞高度不改 `radius_y`、独立 `ModernInput`、
> 弹道证据写入附录 A）。用户 m41556 指示继续按规划推进；开放问题默认假设见 §6。
> 【2026-12-31 更正：去 NES 保真，Task 5B `48fc2c03`】现代玩家动作已改为**无条件生效**：`ModernRules`/`modern_rules` 开关、`--modern-actions`、`set_modern_rules` 与 NES 默认路径开关双分支均已删除；现行语义为下蹲/斜向瞄准/空中向下瞄准始终可用。以下历史段落中「默认关闭」「ModernRules」「--modern-actions」「NES 默认路径像素/契约不变」均为 2026-12-30 保真期历史描述，以本更正为准；Task 5C（2026-12-31，历史帧表）已落地帧表迁移：几何迁至 `data/content/frames/samus_modern.json`（当时 208 帧/1458 元素，覆盖 `ObjAnimIndexTbl` 可达帧 0..=66 除 53；现行 76 帧/514 元素见上条更正），`crates/game-render-nes/src/modern_frames.rs` 只保留 pose/aim/shot/53/0xF7/34 选择条件（含 frame 7 基准不镜像/手臂镜像例外），`ARM_TILES` 手臂剔除由导出器展开为 `aim_diag_up_<frame>` 整帧；`SceneView.content` 携带 `ContentPack` 帧表；帧表要求资产 6（NES 精灵页）已登记，否则回退 NES。
> 【2027-01-02 更正】现行帧表为 **76 帧/514 元素**（5 下蹲 + 66 斜上瞄准 + 5 弹丸；2027-01-02 蹲姿收拢后删除 5 个 base 元素）：删除 `aim_diag_down_*`/`aim_down_*` 贴片帧与 frame 7 贴片特例；斜上瞄准复用完整 NES 上瞄整帧（身体+臂炮一体），斜下/向下瞄准回退完整原版 NES 帧，不再剥离身体手臂或把 arm105 贴到原版精灵上。下蹲帧仍为独立自制帧。
> 进度：M1 Task 1/2 已落地（现代规则/输入与 CLI/键盘管道，默认关闭）；M2 Task 3/4 已落地（下蹲状态机、几何站立净空检查与 11px 对称命中盒 + 中心偏移 4px）；M3 Task 5 已落地（5 方向 `ShotDirection`、投射物 Q8.8 余量累计）、Task 6 已落地（瞄准方向表纯函数 `resolve_modern_aim` 与地面/行走/下蹲接入）；M4 Task 7 已落地（空中 `Jumping`/`JumpingAimingUp` 向下/斜下瞄准与开火，Rolling 空中保持 Forward）；M5 Task 8/9 已落地（`PlayerView.modern_pose`/`modern_aim` 透传；现代自制帧表 `crates/game-render-nes/src/modern_frames.rs`：下蹲独立成帧、斜向/向下手臂叠加、斜向/向下导弹重排，默认 NES 路径像素不变；素材登记 `docs/findings/modern-player-action-assets.md`）；Task 10 已落地（可复算脚本 `data/scenarios/phase1-modern-actions.script`、`DIAG` 输入与 `Script::modern_input_at`、会话级脚本断言）；Task 11 全量验收已执行（fmt/全量/contract/gates 全绿、headless 脚本运行、窗口截帧 `target/phase1-modern-actions-montage.png`）；`verifier-p1-final` 复核 pass-with-changes（P1 斜向/向下 Wave 波束速度被波表覆盖、P2 同帧开火/文档/组合语义等已修复并补回归）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md)、[验收范式](acceptance-paradigm.md)、
> [MZM 概念对齐规格](mzm-concept-alignment.md)、
> [现代化适配计划](../superpowers/plans/2026-12-29-mzm-modernization-adaptation-plan.md)。
> 参考实现：`refs/mzm`（只读线索，D5；不复制代码/数据/图形）。
> 计划：[Phase 1 现代动作计划](../superpowers/plans/2026-12-30-phase1-modern-player-actions.md)。

## 1. 摘要

为玩家提供三个现代动作：地面下蹲、地面斜向/斜下瞄准（含 Running）、空中向下/斜下瞄准并射击（用户所称「跳跃向下攻击」）。语义以 MZM `SamusAimCannon`/`SamusStanding`/`SamusCrouching` 状态机为参考。
> 【2026-12-31 更正】原「默认关闭的现代规则集 / NES 保真默认路径不变」已随去 NES 保真（Task 5B）取消：现代动作无条件生效，不保留开关与 NES down-roll 双路径。

## 2. 目标与非目标

目标：

1. 给出三类动作的输入、状态迁移、瞄准方向表、弹道与碰撞盒规则，每条规则带 MZM 证据指针；MZM 仅作现代化设计参考，不是 NES 保真证据。
2. 现代动作无条件生效（2026-12-31 更正：默认关闭开关与 NES 保真默认路径已取消）；既有 84 场景契约与既有测试保持通过。
3. 新动作有可观察的验收：单测、可复算输入脚本、录屏，独立 verifier 复核 pass。

非目标（本阶段不做）：

- 不实现 MZM 的爬行（crawling）、蜘蛛磁铁球（spider ball）、滑墙踢墙跳等其它现代能力。
- 不重写 NES 玩家状态机；不改变默认输入映射（个性化键位另行处理）。
- 不复制 MZM 的 GBA 图形、音效、数据表；新素材按 §4.6 取证/自制并登记来源。
- 不改 `PlayerAction` 词表、存档 `SaveSnapshotV3` 布局与契约 43 字段/15 事件。（2026-12-31 更正：Task 5D 起存档容器为 `SaveSnapshotV4`（schema=4，含 `content_schema_version`，删除 NES viewport 页/scroll 字段）；`PlayerSnapshot` 本身字段不变，迁移规则见 `docs/spec/save-snapshot-format.md`）

## 3. 现状（本仓，2026-12-30）

> 【2026-12-30 更正】本节行号为 2026-12-30 初稿快照；Task 3–9 使 `crates/game-core/src/player.rs` 行号整体移动。以下行号仅作历史索引，以函数/常量名（`collision_half_height`、`down_roll`、`check_move_up`、`HALF_HEIGHT` 等）为准。

| 面 | 现状 | 证据 |
|---|---|---|
| 动作态 | `PlayerAction` 10 态（Standing/Running/Jumping/Rolling/AimingUp/EnteringDoor/JumpingAimingUp/Dead/Exploding/Elevator），无蹲/斜向/向下 | `crates/game-domain/src/player.rs:6` |
| 开火方向 | `ShotDirection { Forwards, Upwards, DiagonalUp, DiagonalDown, Downwards }`（`game-domain`）；`game-core` 以 `FireDirection` 别名沿用；`FireRequest { direction, facing, origin }`；现代方向无条件可用（2026-12-31 更正：原默认关闭仅 Forwards/Upwards 已删除） | `crates/game-core/src/player.rs`（`FireDirection` 别名）、`crates/game-core/src/weapons.rs` |
| 输入 | `Buttons { left, right, up, down, jump, shoot, start, select }`，无独立对角瞄准键 | `crates/game-domain/src/input.rs` |
| 站/跳瞄准 | 站立按住 `up` → `AimingUp`（`tick_standing`）；跳跃按住 `up` → `JumpingAimingUp`（`tick_jumping`） | `crates/game-core/src/player.rs:1184-1185`（站立 up）、`:1431-1432`（跳跃 up）、`:2131`（`set_aiming_pose`） |
| 碰撞高度 | `radius_y: u8`，站立 `HALF_HEIGHT=15`、滚球 `ROLL_HALF_HEIGHT=8`；`collision_half_height()` 供多数碰撞点使用，但以下点直接读 `radius_y`：`player.rs:861`（水平块检测）、`:1810`（竖直移动）、`:2240`、`:2250`、`:2288`、`:1161`（动画帧写半径）、`:1578`（滚球半径调整）、`tile_blast.rs:308` | `crates/game-core/src/player.rs:35,46,724` |
| 存档 | `PlayerSnapshot.action` 以 `action_to_u8` 编码；当前快照 `SaveSnapshotV4`（2026-12-31 Task 5D，v1–v3 读入迁移）；`PlayerSnapshot.radius_y` 在 `crates/game-core/src/save.rs:411` | `crates/game-core/src/save.rs` |
| 渲染 | `PlayerView` 只有 `position_x/position_y/facing/animation_frame`；`samus_frame_sprites(animation_frame: u8, ...)` 用帧号查表；`PlayerView` 无现代姿态字段 | `crates/game-render/src/view.rs:28`、`crates/game-render-nes/src/scene.rs:457,610,909` |
| 会话/入口 | `SimSession::new` 8 个调用点（`crates/game-app/src/lib.rs:98`、`crates/game-app/src/session/tests.rs:116,131,209,307,829`、`crates/game-pc/src/main.rs:67`、`crates/game-contract/src/runner.rs:31`）；`Sim::new` 由会话内部调用 | — |

## 4. 现代动作语义（无条件生效）

### 4.1 开关（已移除）

> 【2026-12-31 更正：Task 5B `48fc2c03`】`ModernRules { enabled, crouch, diagonal_aim, air_down_aim }`、`ModernRules::off()/phase1()`、`--modern-actions`、`Sim::set_modern_rules`/`SimSession::set_modern_rules` 与所有 NES 默认路径开关双分支已删除。现代动作无条件生效；不再存在「规则关闭」路径。以下为历史规则条目（保留作记录）：

- 历史：`ModernRules` 默认全 false，`enabled=true` 时地面 `down` 不再直接进入 NES 滚球，下蹲进入/站起/变形与瞄准方向表在对应特性开启时生效；开启 `crouch` 后 `down` 先进入下蹲，再按 `down` 且持有变形球才 `Rolling`（§4.3）。关闭时所有现代分支不执行。
- 历史：开启入口 `--modern-actions`；不使用 `std::env::var*`（AGENTS §3.8）。

### 4.2 输入

- 输入接口定案为**独立现代输入层** `ModernInput { diagonal_aim: bool }`（默认 false），放在 `game-domain`；**不修改 `Buttons` / `InputFrame`**，避免 187 处 `Buttons` 字面量与契约 observer（`crates/game-contract/src/observer.rs:898/955/981`）被动改动。
- 注入方式：`Sim::new()`、`SimSession::new()`/`with_sim()` 签名不变；`Sim::set_modern_input(ModernInput)`（默认 `diagonal_aim=false`），`SimSession` 暴露转发方法。`game-shell-pc` 的 `PcInput` 读取现代输入（键盘左 Shift / 右 Alt 按住），`game-pc` 每帧读取并 `session.set_modern_input(ModernInput { diagonal_aim })`。`--modern-actions` 与 `set_modern_rules` 已于 2026-12-31 删除（现代动作无条件）。Phase 1 只做键盘；手柄（L/R 肩键）推迟到后续阶段（仓库当前无手柄输入后端）。
- 现行（无条件现代动作）：地面站立态按 `down` 先进入下蹲而不是直接变形球/滚球；`Running + down` 是斜下瞄准（不是下蹲，见 §4.4）；蹲姿再按 `down` 且持有变形球能力才进入 `Rolling`（MZM `SPOSE_MORPHING`；`refs/mzm/src/samus.c:4287-4294`）。原「NES 默认规则关闭时保持原 NES 行为不变」与 NES 站立 down 进滚球分支已移除（2026-12-31）。

### 4.3 下蹲

证据：`refs/mzm/src/samus.c:4024-4113`（`SamusStanding`；`SPOSE_STANDING`/`SPOSE_SHOOTING`/`SPOSE_LANDING` 都走该函数，`:29-38` 姿态表）、`:4140-4160`（`SamusTurningAround` 下蹲入口）、`:4217-4339`（`SamusCrouching`）、`:4341-4419`（`SamusTurningAroundAndCrouching`）、`refs/mzm/include/constants/samus.h:52-120`、`:272` `SAMUS_HITBOX_TYPE_CROUCHED`。MZM `SamusRunning`（`:3852`）**没有** `KEY_DOWN` 下蹲分支；Running 下按 up/down 走 `SamusAimCannon` 斜上/斜下瞄准（`:2999-3020`）。

- **进入条件**：仅地面（`accel_y == 0`）中立态 `PlayerAction::Standing` 或 `AimingUp`（站立瞄准，对应 MZM 的 STANDING/SHOOTING/LANDING hold 状态），`changed.down` 且未被对对角瞄准占用（`diagonal_aim_state == DiagonalAim::None || current_aim == ModernAim::DiagonalDown`）→ 进入 `ModernPose::Crouching`，同时 `modern_crouch_timer = 0`。现代规则开启时，`tick_standing` 不得因按住 `held.down`（无 `changed.down` 边沿，例如落地时一直按住 down）直接进入 NES `Rolling`；只有下蹲后再按 `down` 且持有变形球才变形。`Running`/`Jumping`/`JumpingAimingUp`/`Rolling`/`Dead`/`Exploding`/`EnteringDoor`/`Elevator` 不进入下蹲（Running+down 见 §4.4 斜下瞄准）；已是蹲姿时 `down` 不再触发进入，由变形分支处理。
- 保持：按住 `down` 保持下蹲；松开 `down` 不直接站起（MZM 站起条件是 up 变化沿/面向方向计时/跳跃）。
- **下蹲 tick 顺序**（每 tick，仅 `pose == Crouching`；2026-12-31 更正：原 `rules.enabled && rules.crouch` 门控已删除）：
  1. 跳跃检查：`jump` 触发跳跃（沿用 NES 跳跃条件/初速/可变跳）且天花板上方无阻挡（MZM `SamusCheckJumping && !(collision & MIDDLE)`）→ 离开下蹲进入 `Jumping`；被天花板挡住 → 不跳、保持下蹲（负例）。
  2. 站起检查：`changed.up` 且天花板上方无阻挡且（`diagonal_aim_state == DiagonalAim::None || current_aim == ModernAim::DiagonalUp`）→ 站立（`ModernPose::Standing`，并按 NES 动作映射回 Standing/AimingUp）；否则不下蹲中按 `up` 不站起（含 `diagonal_aim_state == DiagonalAim::Down` 按 `up` 的负例）。
  3. 变形检查：`changed.down` 且能力集含变形球且（`diagonal_aim_state == DiagonalAim::None || current_aim == ModernAim::DiagonalDown`）→ 进入 `Rolling`；无变形球能力时按 `down` 不下蹲/不 Rolling。
  4. 瞄准更新（§4.4，`SamusAimCannon` 语义）；蹲姿禁止正上瞄准：若更新后为 `Up` 则改为 `Forward`（MZM `refs/mzm/src/samus.c:4297-4299`）。
  5. 开火：`shoot` 按下沿 → 按当前 `ModernAim` 发出 `FireRequest`（§4.5）；若为射击态可保持蹲姿记录 `ModernPose::Crouching`。
  6. 转向：按住反向方向 → 翻转 `facing` 并保持下蹲（不移动；对应 `SPOSE_TURNING_AROUND_AND_CROUCHING`）。转向不清零也不递增 `modern_crouch_timer`（MZM 转身下蹲态不碰 `timer`），本 tick 跳过第 7 步。
  7. 站起计时器：若按住**面向前进方向**：天花板上方无阻挡且 `modern_crouch_timer > 5` → 站起，否则 `modern_crouch_timer += 1`（天花板挡住时 MZM 的 `timer++` 被短路，不递增）；未按住前进方向 → `modern_crouch_timer = 0`。等价于 MZM `if (!(collision & MIDDLE) && pData->timer++ > 5)`：进入下蹲时 timer=0，连续第 7 个按住前进方向且无天花板的 tick 站起（第 1..6 个检查 `timer` 为 0..5 不满足 `>5`）。
- **碰撞/受击高度**：不修改 `radius_y`（保留 NES 语义与存档字段）。
  > 【2026-12-30 更正】原稿把蹲姿写成对称半高 `7`（站立 15 − 8）并直接用于所有物理碰撞点，但 MZM 蹲姿命中盒是「脚底固定、只降顶高 8px」的不对称盒（`sSamusHitboxData`：STANDING TOP -31/BOTTOM 0、CROUCHED TOP -23/BOTTOM 0，`refs/mzm/src/data/samus/samus_animation_pointers.c:3764-3790`）。本仓 `position.y` 是碰撞盒中心（站立 `y±15`）；若对称半径改 7，下蹲瞬间底边判定从 `y+15` 变 `y+7` 会让角色下坠 8px 且站起后嵌入地面卡住，也与 23px 蹲姿高度不符。现改为对称等价模型：`CROUCH_HALF_HEIGHT: u8 = 11`（23px = `2*11+1`）加 `CROUCH_CENTER_SHIFT: u8 = 4`（进入下蹲 `y += 4`，站起/蹲跳/变形/复位/导出快照 `y -= 4`），得顶 `(y+4)-11 = y_stand-7`（比站立低 8px）、底 `(y+4)+11 = y_stand+15`（脚底不动），实体碰撞/电梯/拾取与 TileBlast 用对称半径 11 即精确对应 MZM 盒。
  - `collision_half_height()`：现代规则开启且 `ModernPose::Crouching` 时返回 `CROUCH_HALF_HEIGHT`（11，中心已下移 4px），否则按原有逻辑（站立/滚球等）返回 `radius_y`（15/8）。
  - `standing_clearance_half_height()`：站起/蹲跳净空检查使用站立半高 `HALF_HEIGHT`（15）；**不得复用 NES 带 `& 7` 对齐门的 `check_move_up`**（真实地面站姿 `y=floor_top-15` 恒为 `y≡1 mod 8`，`check_move_up` 的 `y-radius-8` 永不对齐而恒放行）。判定按 MZM `SamusCheckCollisionAbove(站立顶行)` 几何重叠：站立盒顶行 `row = floor((y_stand - 15)/8)`（与蹲姿盒顶 `y_stand-7` 相差恰好 8px，顶行瓦片不与蹲姿盒重叠），沿水平盒 `HALF_WIDTH` 逐列查 `RoomLayout::is_passable`（含滚屏翻页/借位语义），实现为 `Player::modern_standing_clearance_blocked(room, standing_y)`。
  - 物理碰撞调用点统一走 `collision_half_height()`（`check_move_horizontal_door`、`step_physics` 竖直位移 `ry`、`check_move_down`、`check_move_up`、`standing_on_elevator`、`crates/game-core/src/tile_blast.rs:308`）；`apply_anim_frame_radii` 与滚球起身 `radius_y += 8` 保持 NES 语义不动（旧行号 `:1161`/`:1578`）。下蹲中心偏移为瞬态：`reset_modern_state()` 若当前 Crouching 先撤销偏移；`export_snapshot()` 在蹲姿导出站立中心（`PlayerSnapshot`/`SaveSnapshotV4` 不加字段），读档复位 Standing。（2026-12-31 更正：原「默认关闭时所有值不变」的开关路径已删除；现行只有现代动作这一条路径。）
  - 校准测试：下蹲 `collision_half_height()==11`、几何顶 `y_stand-7`/底 `y_stand+15`、站起净空仍按 15 判定；低天花板（真实地面 y=177 站立 / y=181 蹲姿、实心行与几何重叠）阻止站起/起跳；蹲姿多帧不下坠；蹲姿存档读档后 `radius_y==15`、中心/姿态复位 Standing；空中 Standing 不得进入下蹲；落地按住 down 无新边沿不得进入 NES Rolling；转向不重置/不递增计时；Rolling 空中保持 Forward 且不产生向下/斜下开火。
  - 进入下蹲的同一帧也处理 `shoot` 边沿（MZM `SamusStanding` 先判 `hasNewProjectile` 返回 `SPOSE_SHOOTING_AND_CROUCHING`）：`tick_with_room` 入口进入下蹲后若 `fire_triggered` 则发 `FireRequest{Forwards}` 并置 `ANIM_STAND_FIRE`（verifier-p1-final P2-1）。
  - 2026-12-30 说明：现代瞄准纯函数 `resolve_modern_aim` 已在 Task 6 实现（`crates/game-core/src/player.rs` 的 `AimPose` + `resolve_modern_aim` + `fire_direction_for_aim`；地面/行走/下蹲已接入）；空中 `Jumping`/`JumpingAimingUp` 已在 Task 7 接入（`modern_air_aim`，2026-12-31 更正：开关掩码已删除，无条件生效）；本仓无 Skid 动作状态，Skid 仅清 `DiagonalAim` 的规则在实现 Skid 前不适用。

### 4.4 瞄准方向

证据：`refs/mzm/src/samus.c:2955-3100`（`SamusAimCannon`）、`refs/mzm/include/constants/samus.h:39-41`（`DIAG_AIM_NONE/UP/DOWN`）、`:146-147`（`ACD_DIAGONALLY_UP/DOWN`）。2026-12-31 更正：现代瞄准无条件生效；原开关分支与 NES 关闭路径已删除（Task 5B `48fc2c03`）。下表为现行无条件规则。

现代瞄准函数（纯函数，输入：动作/空中态、`up/down` 按住、`facing` 按住、`diagonal_aim` 按住、当前 `ModernAim`、`diagonal_aim_state: DiagonalAim`、`crouch_timer`；输出 `(ModernAim, DiagonalAim)` 供调用方回写）逐行：

| 姿态/状态 | 输入 | ModernAim |
|---|---|---|
| 任意姿态（地面/空中） | `diagonal_aim` 按住 + `down` | DiagonalDown（`diagonal_aim_state = Down`）|
| 任意姿态（地面/空中） | `diagonal_aim` 按住 + 无 `down` + 状态为 `None`/`Up` 或按 `up` | DiagonalUp（`diagonal_aim_state = Up`）|
| 任意姿态（地面/空中） | `diagonal_aim` 按住 + 无 `down` + 状态为 `Down` 且未按 `up` | 保持 DiagonalDown（不回落）|
| 任意姿态（地面/空中） | `diagonal_aim` 未按住 | `diagonal_aim_state = None`，按下方非 diagonal 行判定 |
| 站立/落地（本仓 Standing/AimingUp） | 无 `diagonal_aim`：`up` 且 `crouch_timer==0` | Up |
| 站立/落地 | 无 `diagonal_aim`：其余 | Forward |
| 行走（Running，地面） | 无 `diagonal_aim`：`up` | Up（NES `SamusRun_SetAnim` 上指帧 64-66；开火用 `RunPntUpFire` 帧 70-72） |
| 行走（Running，地面） | 无 `diagonal_aim`：`down` | DiagonalDown |
| 行走（Running，地面） | 无 `diagonal_aim`：其余 | Forward |
| 下蹲（Crouching） | 无 `diagonal_aim` | Forward（禁止正上；`up` 已在站起分支处理） |
| 空中（Jumping/JumpingAimingUp；Rolling 空中不瞄准） | 无 `diagonal_aim`：`up + 面向前进方向` | Up |
| 空中 | 无 `diagonal_aim`：`up` 单独 | Up |
| 空中 | 无 `diagonal_aim`：`down + 面向前进方向` | DiagonalDown |
| 空中 | 无 `diagonal_aim`：`down` 单独 | Down |
| 空中 | 无 `diagonal_aim`：仅面向前进方向 | Forward |
| 空中 | 无 `diagonal_aim`：无输入且当前 aim 非 Up/Down | Forward |

说明：
- 对角按钮状态独立于瞄准方向：`Player` 增加瞬态 `diagonal_aim_state: DiagonalAim { None, Up, Down }`（默认 `None`），对齐 MZM `gSamusWeaponInfo.diagonalAim`（`refs/mzm/src/samus.c:2957-2995` 设置，`:3122` 在按钮未按住时清为 `DIAG_AIM_NONE`；`SPOSE_MORPH_BALL`/`SPOSE_SKIDDING` 切换时也清，`:2281`/`:2287`）。区分「首次按住 diagonal（state=None）」「已按 diagonal+up（state=Up）」「已按 diagonal+down（state=Down）且松开 down 仍保持斜下」三种情况。
- 「空中」映射 MZM 的 MIDAIR/STARTING_SPIN_JUMP/SPINNING/SPACE_JUMPING/SCREW_ATTACKING/AIMING_WHILE_HANGING；本仓当前可到达的空中态为 `Jumping`/`JumpingAimingUp`、跑跳/走下平台的 `Running` 空中（`tick_running_air`，接入 `modern_air_aim`），以及旋转跳空中阶段的 `Rolling`（滚球无环臂，瞄准保持 Forward）。太空跳/螺旋攻击属本仓尚未实现的 MZM 能力，不在本阶段测试列中。
- 现有 `PlayerAction::AimingUp`/`JumpingAimingUp` 只在正上瞄准时使用；斜向/向下瞄准期间保持原动作并通过瞬态字段 `ModernAim { Forward, Up, DiagonalUp, DiagonalDown, Down }` 供开火与渲染读取，不改 `PlayerAction` 词表与存档编码。
- `crouch_timer` 同时服务站起计时与「站起后短时间内不立刻向上瞄准」（MZM `SamusAimCannon :3030-3041`）。按 MZM `SamusSetPose`（`refs/mzm/src/samus.c:2489-2557`，`:2554-2555` 默认分支调用 `SamusCheckCarryFromCopy`）→ `SamusCheckCarryFromCopy`（`refs/mzm/src/samus.c:2240-2247`），前姿态为 `CROUCHING`/`SHOOTING_AND_CROUCHING` 时置 `timer=6`；`SamusCopyData`（`:2564` 起，约 `:2582`）将 `timer` 置 0；`SamusStanding`（`:4100-4101`）每帧先递减再调用 `SamusAimCannon`（`:3034`，`timer==0 && KEY_UP` 才正上）。即下蹲按上站起后：站起当帧 `timer=6`、`aim=Forward`（若按住上则保持 `Standing`），之后连续 5 个检查帧 `timer` 5→1 仍 `Forward`，第 6 个检查帧 `timer=0` 后才允许 `Up`/`AimingUp`。其他姿态切换（进入 `Running`/`AimingUp`/`Rolling`/`Jumping`、落地/停步 `settle_to_stand`）按 MZM `SamusCopyData`（`:2564` 起）重置 `timer=0`。
- 空中瞄准无条件生效（2026-12-31 更正：原 `rules.enabled && rules.air_down_aim`/`diagonal_aim` 门控已删除）。

### 4.5 开火与弹道

- `ShotDirection`（`game-domain`）为 `Forwards | Upwards | DiagonalUp | DiagonalDown | Downwards`；`game-core` 以 `FireDirection` 别名沿用（`crates/game-core/src/player.rs` 的 `pub type FireDirection = game_domain::ShotDirection`）；`FireRequest` 保持 `{ direction, facing, origin }` 三个字段（不加冗余 `modern_aim`），由当前 `ModernAim` 映射得到 `FireDirection`（Forward→Forwards、Up→Upwards、其余同名映射；实现为 `fire_direction_for_aim`）。
- 投射物模型：`Projectile.upward: bool` 改为单一 `direction: ShotDirection`（保留 `facing` 决定水平朝向/翻转），`player.rs`/`weapons.rs`/`projectile.rs` 全部方向分支由它推导。`ShotDirection { Forwards, Upwards, DiagonalUp, DiagonalDown, Downwards }` 定义在 `game-domain`（渲染层 `game-render` 只依赖 `game-domain`；`game-core` 用 `pub type FireDirection = game_domain::ShotDirection` 保留现有命名与变体名，`ProjectileView.direction: ShotDirection` 直接复用，无需镜像映射）。
- **速度与轨迹**（现代方向无条件可用；设计值，MZM 比例见附录 A）：
  - Forwards / Upwards 保持 NES 现值（4 px/tick）。
  - DiagonalUp：x = `facing * 2.8 px/tick`、y = `-2.8 px/tick`；DiagonalDown：x = `facing * 2.8`、y = `+2.8`；Downwards：x = 0、y = `+4 px/tick`。2.8 以 Q8.8 `Fixed { int: 2, frac: 205 }` 表示（≈2.8008 px/tick），需给 `Fixed` 增加公开构造器 `Fixed::new(int: i8, frac: u8)` 与优先公开值访问器 `pub fn q8(self) -> i16`（现有字段私有、只有 `from_int`/`int_part`）。`Fixed` 沿用现有二补码 Q8.8 表示 `int: u8, frac: u8`：`int` 是有符号整数部的高字节，`frac` 是无符号正小数部，值 = `int_part() + frac/256`（`int_y`/`int_x` 把 `frac` 作为正小数送进位）；因此 `Fixed::new(2, 205)` = +2.8008，负向等值用 `Fixed::new(-3, 51)` = −2.8008（−3 + 51/256），`q8()` 返回 `int_part()*256 + frac`（i16）。负向余量同样向零截断（5 tick 累计 −2,−5,−8,−11,−14）。新增构造器/访问器只是暴露既有位模式，不改变既有负值语义与测试（既有 `Fixed { int: 254, frac: 148 }` = −1.421875）。斜向比例取自 MZM `ProjectileMove` 的 0.7 系数（附录 A）；绝对基准速度沿用本仓 NES 光束 4 px/tick；**不继承** Samus 水平速度（MZM 有继承，本仓现代规则暂不采用，记录为设计取舍）。
  - **小数余量**：`move_projectile` 现只使用 `int_part()`；斜向需在 `Projectile` 上为每轴保存 Q8.8 余量（如 `subpixel_x/y: i16`），每 tick 用「余量 + 速度 Q8.8」取向零截断的整数步长、保留有符号余量（正 2.8008 px/tick 的累计步长为 2,3,3,3,3…，5 tick 共 14 px；负向对称 -2,-3,-3,-3,-3…）。Forwards/Upwards 的 `frac=0` 路径步长与现在严格相同（4 px/tick）。
  - 生成帧存活/命中/碰撞/销毁逻辑沿用现有投射物系统；朝向翻转（`facing`）与上下左右偏移见下。
- **枪口偏移**（现代规则设计值，非 NES 保真证据；实现时统一在 `place_at_arm_cannon` 处理，波束按现有 +4 偏移约定）：
  - Forwards：现有（±8；波束 ±12；y −6）
  - Upwards：现有（±1；y −16；波束 −20）
  - DiagonalUp：±8、y −16（波束 ±12、y −20）
  - DiagonalDown：±8、y +8（波束 ±12、y +12）
  - Downwards：±1、y +8（波束 ±1、y +12）
- 【2027-01-02 更正】蹲姿前向开火不绘制额外枪管，也不区分 normal/shooting 姿势：`crouch_fire` 帧已删除，前向开火复用 `crouch_idle`（7 个 NES 元素）。蹲姿立绘高 24px（相对下蹲中心 y=-13..+11），枪口取立绘半高：`FireRequest.origin.y = 下蹲中心 + 5`（武器前向再减 6，子弹实际 y = 下蹲中心 -1）。上述其他方向偏移表不变；实现见 `crates/game-core/src/player/mod.rs` 的 `crouch_fire_origin`。
- 动画帧：常规/冰弹复用 NES 帧 27、波束复用 125；导弹帧号沿用 141/139/143 标识朝向（现代斜向按 facing 141/139、向下 141），`game-render-nes` 现代帧表（Task 9）据此把斜向/向下导弹重排为斜向/向下帧；素材登记见 `docs/findings/modern-player-action-assets.md`。不改 ROM 资产包格式与 NES 帧表。现代 `DiagonalUp/DiagonalDown/Downwards` 波束不套 NES 水平/垂直波表：`update_wave` 仅对 `Forwards/Upwards` 调 `apply_wave_step`，现代方向保持方向速度（斜向每轴 2.8008px/tick、向下 4px/tick）；NES 波表行为不变（verifier-p1-final P1-1 修复）。
- 2026-12-31 更正：现代方向无条件可用，原「现代规则关闭时只产生 Forwards/Upwards」路径已删除；`Fixed` 公开构造器与余量累计对既有 Forwards/Upwards 速度不改变任何 tick 结果。
- 验收：方向表逐项测试（速度/每 tick 位移/面向翻转/枪口偏移/命中销毁/默认方向不变）；`Fixed` 数值精确断言与 5 tick 累计位置序列断言（`2.8008` 正/负两向）；默认 `Forwards/Upwards` 像素与位置逐 tick 不变。

### 4.6 动画与素材

- 需要的新帧：下蹲待机、下蹲开火、斜上瞄准/开火、斜下瞄准/开火、空中正下/斜下瞄准/开火（含各朝向翻转）、斜向/向下弹道帧。占位阶段复用现有 NES 帧（下蹲暂用 Standing 帧；斜向/向下暂用 Forwards/Upwards 帧或帧 27），逻辑与输入脚本可先验收。
- 数据流（P1-6 明确）：`game-render` 的 `PlayerView` 新增 `modern_pose: ModernPose`、`modern_aim: ModernAim`（默认值保持旧构造）；`crates/game-app/src/view.rs` 在构造 `PlayerView` 时从 `Player` 拷贝这两个瞬态字段；`crates/game-render-nes/src/scene.rs` 的 `project_game` 先尝试 `modern_frames::crouch_tiles`（下蹲：头/胸/腿三行 + 手臂，7 精灵），否则走 `samus_frame_sprites` 并在现代斜向/向下瞄准时去 NES 手臂后叠加 `modern_frames::aim_overlay`；`ProjectileView` 增加 `direction: ShotDirection` 供弹道帧选择；帧表模块 `crates/game-render-nes/src/modern_frames.rs` 独立于 ROM pack 与 NES 帧表。
- 素材来源优先级：先查社区 NES 风格素材（记录来源、许可与下载指针）→ 不行则自制并登记（8×8 4 色索引帧，NES 调色板索引）。正式现代帧放在 `data/content/frames` 帧表（Task 5C 起；此前为 `game-render-nes` 内置帧表，历史描述），并在 `docs/findings/modern-player-action-assets.md` 登记帧 ID、尺寸、来源、许可；禁止搬运 MZM 的 GBA 图形/数据（D5）。
- 占位/正式替换都走独立提交并在计划中标记。
- 【2026-12-31 Task 5C 落地】现代帧几何已迁至 `data/content/frames/samus_modern.json`（`FrameTable/Frame/FrameElement`，asset=6、index、palette、x/y、flip_h/flip_v、layer 为同帧元素绘制顺序（aim 帧基准元素在前、现代手臂最后）；208 帧/1458 元素）；`game-render` re-export `ContentPack`/`FrameDef`/`FrameElement`/`FrameTable`/`BBox`，`SceneView.content: Option<Arc<ContentPack>>` 由 `game-app` 的 `scene_view` 注入 `installed_content_pack()`；`render-nes` 不再保留 `ARM_TILES`/`strip_arms`，`aim_diag_up_<frame>`/`aim_diag_down_<frame>`/`aim_down_<frame>`（frame 0..=66 除 53）是导出器（`scene.rs::tests::export_full_aim_frames`，ignored 测试，自包含作者帧常量）展开的整帧（NES 基准帧去手臂 + 现代手臂），53/0xF7 仍走 NES 例外；frame 7 正面基准不镜像、手臂按朝向镜像；帧表需资产表登记 asset 6 精灵页否则回退 NES（帧元素还可引用 >=1000 的项目 SpritePage PNG；`validate` 要求 `asset==6 || asset>=1000` 且 `index<256`）；下蹲与弹丸现代帧同样来自帧表。渲染等价测试 `modern_aim_frames_expand_arm_stripping_for_every_nes_frame` 逐帧核对帧表与旧路径几何一致；缺表/未安装内容包时各分支回退 NES 路径。

### 4.7 存档、契约与瞬态生命周期

- 现代姿态/瞄准方向/下蹲计时器为瞬态：不写入 `PlayerSnapshot`、`SaveSnapshotV3` 布局与契约字段；`PlayerSnapshot.radius_y` 保持 NES 语义（站立 15）。（2026-12-31 更正：容器为 `SaveSnapshotV4`；`PlayerSnapshot` 字段仍不变）
- 复位点（统一表）：**完整复位**（`ModernPose = Standing`、`ModernAim = Forward`、`DiagonalAim = None`、`modern_crouch_timer = 0`）：进入/退出游戏（标题↔游戏）、死亡、重生/新生命、换房（门/电梯）、Morph 进入 Rolling、读档（`restore_snapshot`/`load_from`）、能力/状态重置（`reset_to_new_life` 等）；**仅清 `DiagonalAim = None`**：Skid 切换（MZM `:2281`/`:2287`）。实现时在对应既有复位函数/转换点统一调用 `reset_modern_state()`，并补对应测试（蹲姿存档→读档复位、死亡/换房/电梯复位）。
- 契约 `player.action` 仍为 10 个 NES 动作名；现代动作观测点（新契约字段/事件或输入脚本+截图）另行设计，不破坏现有 84 场景。

## 5. 验收

- 单测（每切片）：下蹲迁移表（含负例：下蹲 `diagonal_aim_state=Down` 或 `aim=DiagonalDown` 时 up 不站起、下蹲跳被天花板挡不跳、下蹲 down 无 Morph 不 Rolling、低天花板阻止站起）；碰撞高度（蹲 11 + 中心下移 4px、站起净空 15、默认不变、存档 radius_y 15）；瞄准方向表逐行（含 Running+down=DiagonalDown、`diagonal_aim_state` 按住保持语义、下蹲禁正上、站起后 timer>0 不立即 Up）；开火方向/弹道（5 方向速度/位移/翻转/枪口偏移/命中销毁/默认不变）；空中向下射击（仅可达姿态）；存档往返与读档复位。
- 现代帧渲染：`modern_frames` 组合/镜像/默认恒等单测（crouch 7 精灵、斜向/向下手臂叠加、斜向/向下导弹 2 精灵、波束/常规弹走原帧）；Wave 波束斜向/向下保持方向速度（5 tick 累计 2,5,8,11,14 与正向向下 4px/tick）；进入下蹲同帧开火（`down+shoot`）。原 `enabled` 只开不滚球测试已随开关删除。
- 可复算输入脚本 + 录屏（人看录像，D8）；默认 256×224 像素不变。
- 门禁：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；baseline 更新（测试数变化）单独 commit 并写原因；每切片提交后独立 verifier 对抗复核，verdict=pass 才算完成。

## 6. 开放问题（默认假设，待用户确认）

1. 开关形态：**已决定移除**（2026-12-31 Task 5B：现代动作无条件生效，无 `--modern-actions`/`ModernRules`）。
2. 对角瞄准键位：键盘左 Shift/右 Alt（默认假设）；手柄 L/R 肩键推迟到后续阶段（仓库无手柄输入后端）。
3. 素材来源：优先社区素材，否则自制并在 `docs/findings/modern-player-action-assets.md` 登记（默认假设）。
4. 下蹲音效：先用现有音效映射或静音，待音效素材确定（默认假设）。
5. 范围：是否同时实现「蹲姿再次按 ↓ 变形球」；本 spec 暂按 MZM 语义纳入（默认假设）。
6. 弹道基准速度：沿用 NES 光束 4 px/tick，斜向每轴 0.7× = 2.8 px/tick，且不继承 Samus 水平速度（设计取舍；MZM 原始为 5 px/tick 移动 + 水平速度继承，仅水平/斜向分支，UP/DOWN 分支提前返回不继承，见附录 A）。

## 9. 附录 A：弹道取证（MZM，设计参考；只读 `refs/mzm`，不复制数据）

**常量**（`refs/mzm/include/types.h:48-64`）：`SUB_PIXEL_RATIO=4`、`PIXEL_PER_BLOCK=16`、`BLOCK_SIZE=64`、`HALF_BLOCK_SIZE=32`、`QUARTER_BLOCK_SIZE=16`、`EIGHTH_BLOCK_SIZE=8`、`PIXEL_SIZE=4`（单位：子像素；1 px = 4 子像素）。

**`FLOAT_MUL`**（`refs/mzm/include/macros.h:405`）：`(value) * ((s32)((f)*10)) / 10`（整数截断；0.7 → `*7/10`）。

**`ProjectileMove`**（`refs/mzm/src/projectile_util.c:844-900`）：
- `ACD_UP`：`y -= distance`；`ACD_DOWN`：`y += distance`。
- `ACD_DIAGONALLY_UP`：`distance = FLOAT_MUL(distance, .7f)`；`y -= distance`；若 `status & PROJ_STATUS_X_FLIP`（向右）`x += distance` 否则 `x -= distance`。
- `ACD_DIAGONALLY_DOWN`：`distance = FLOAT_MUL(distance, .7f)`；`y += distance`；x 同斜上式按 `X_FLIP` 左右。
- 默认（水平）：按 `X_FLIP` `x ±= distance`。
- 水平/斜向分支末尾：若 `gSamusData.xVelocity` 与投射物方向同向，再将 Samus 速度（`VELOCITY_TO_SUB_PIXEL`）加到 `x`（水平速度继承）；`ACD_UP`/`ACD_DOWN` 分支提前返回，不继承水平速度。本仓现代规则**不继承**该速度（见 §6 第 6 条）。

**普通光束步长**（`refs/mzm/src/projectile.c:29-55` `ProjectileProcessNormalBeam`）：
- spawning 阶段：`ProjectileMove(pProj, QUARTER_BLOCK_SIZE)` = 16 子像素 = 4 px/tick。
- moving 阶段：`ProjectileMove(pProj, QUARTER_BLOCK_SIZE + PIXEL_SIZE)` = 20 子像素 = 5 px/tick。
- 斜向每轴：0.7× ⇒ spawning `16*7/10 = 11` 子像素 = 2.75 px/tick；moving `20*7/10 = 14` 子像素 = 3.5 px/tick（整数截断）。
- 可复算核对：`python3 -c "print(16*7//10, 20*7//10, 64//4, 64//8)"` → `11 14 16 8`。

**映射到本仓现代规则**（§4.5）：基准弹速沿用本仓 NES 光束 4 px/tick；斜向每轴 `4 * 0.7 = 2.8 px/tick`（Q8.8 `Fixed { int: 2, frac: 205 }`，公开构造器 `Fixed::new(2, 205)`，每轴余量累计）；正下 `4 px/tick`；枪口偏移为现代设计值（§4.5）。
