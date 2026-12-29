# 现代玩家动作规格（Phase 1：下蹲 / 斜向瞄准 / 空中向下射击）

> 状态：2026-12-30 提案（现代化计划 Phase 1），按用户 m37741「先写 spec，按 B 走，完成后用子 agent 对抗复核」编写；
> 待用户确认后按切片实施（默认假设写在 §6）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md)、[验收范式](acceptance-paradigm.md)、
> [MZM 概念对齐规格](mzm-concept-alignment.md)、
> [现代化适配计划](../superpowers/plans/2026-12-29-mzm-modernization-adaptation-plan.md)。
> 参考实现：`refs/mzm`（只读线索，D5；不复制代码/数据）。
> 计划：[Phase 1 现代动作计划](../superpowers/plans/2026-12-30-phase1-modern-player-actions.md)。

## 1. 摘要

在**默认关闭**的现代规则集下，为玩家增加三个现代动作：地面下蹲、地面斜向瞄准、空中向下/斜下瞄准并射击（用户所称「跳跃向下攻击」）。语义以 MZM `SamusAiming`/`SamusCrouching` 状态机为参考，行为以本仓现代规则集承载；NES 保真默认路径（无现代规则）状态、像素与契约保持不变。

## 2. 目标与非目标

目标：

1. 给出三类动作的输入、状态迁移、瞄准方向表、弹道与碰撞盒规则，每条规则带 MZM 证据指针。
2. 现代规则集默认关闭，开启后不改变默认 256×224 保真路径；既有 84 场景契约与 1029 测试零回退。
3. 新动作有可观察的验收：单测、可复算输入脚本、录屏，独立 verifier 复核 pass。

非目标（本阶段不做）：

- 不实现 MZM 的爬行（crawling）、蜘蛛磁铁球（spider ball）、滑墙踢墙跳等其它现代能力。
- 不重写 NES 玩家状态机；不改变默认输入映射（个性化键位另行处理）。
- 不复制 MZM 的 GBA 图形、音效、数据表；新素材按 §4.6 取证/自制并登记来源。
- 不改 `PlayerAction` 词表、存档 `SaveSnapshotV3` 布局与契约 43 字段/15 事件。

## 3. 现状（本仓，2026-12-30）

| 面 | 现状 | 证据 |
|---|---|---|
| 动作态 | `PlayerAction` 10 态（Standing/Running/Jumping/Rolling/AimingUp/EnteringDoor/JumpingAimingUp/Dead/Exploding/Elevator），无蹲/斜向/向下 | `crates/game-domain/src/player.rs:6` |
| 开火方向 | `FireDirection { Forwards, Upwards }`；武器层只分这两类 | `crates/game-core/src/player.rs:185`、`crates/game-core/src/weapons.rs:243` |
| 输入 | `Buttons { left, right, up, down, jump, shoot, start, select }`，无独立对角瞄准键 | `crates/game-domain/src/input.rs` |
| 站立/跳跃瞄准 | 站立按 `up` 进入 `AimingUp`；跳跃按 `up` 进入 `JumpingAimingUp`；无向下瞄准 | `crates/game-core/src/player.rs:1429`、`:1489`、`:2131` |
| 碰撞高度 | `radius_y: u8`，站立 `HALF_HEIGHT=15`、滚球 `ROLL_HALF_HEIGHT=8` | `crates/game-core/src/player.rs:35`、`:46`、`:724` |
| 存档 | `PlayerSnapshot.action` 以 `action_to_u8` 编码；`SaveSnapshotV3` 已定型 | `crates/game-domain/src/save.rs:121`、`:323` |

## 4. 现代规则集（默认关闭）

### 4.1 开关

- 新增 `ModernRules { enabled: bool, crouch: bool, diagonal_aim: bool, air_down_aim: bool }`，**默认全 false**。
- 开启入口为产品二进制启动参数（例如 `--modern-actions`，由 `game-pc` 解析后显式传入会话/仿真）；不使用 `std::env::var*`（AGENTS §3.8）。
- 关闭时所有现代分支不执行，行为、像素、契约与当前版本一致；开启时 NES 默认路径的既有行为仅在 §4.3–§4.5 覆盖点改变。

### 4.2 输入

- `Buttons` 新增 `diagonal_aim: bool`（默认 false；构造成本低的默认字段方案在实现时评估：若大量结构体字面量受影响，改用独立 `ModernButtons` 输入层，语义不变）。
- 手柄键位默认提案：`diagonalAim` = L/R 肩键；键盘默认提案：左 Shift 或右 Alt。键位由 `game-pc` 输入映射表登记，可后续调整。
- 现代规则开启后，地面按 `down` 不再直接触发 NES 变形球/滚球，而是先进入下蹲（§4.3）；蹲姿再按 `down` 且持有变形球能力才变形（MZM 双按语义，见 `refs/mzm/src/samus.c:4381` 附近 `SamusCrouching` 的 `KEY_DOWN`→`SPOSE_MORPHING` 分支）。NES 默认规则关闭时保持原 NES 行为不变。

### 4.3 下蹲

证据：`refs/mzm/src/samus.c:4040-4135`（`SamusStanding` 蹲姿进入条件）、`:4217-4380`（`SamusCrouching` 退出/变形/开火/站起定时器）、`refs/mzm/include/constants/samus.h:52-120`（姿态枚举中的 `SPOSE_CROUCHING`/`SPOSE_SHOOTING_AND_CROUCHING`/`SPOSE_TURNING_AROUND_AND_CROUCHING`）、`:272` `SAMUS_HITBOX_TYPE_CROUCHED`。

- 进入条件：在地面（站立/行走/地面瞄准），`changed.down` 且未被对角瞄准抢占（`diagonalAim == NONE || aim == 斜下`）→ 进入下蹲；持续按住 `down` 保持下蹲；松开 `down` 不直接站起（MZM 站起条件是 `up` 或移动/定时器，松开 down 不等于站起）。
- 站起：`up` 且上方无阻挡且未被对角瞄准占用；或按住面向方向超过 5 帧且上方无阻挡（MZM `timer++ > 5`）；或按下跳跃离地（有空间时）。
- 跳跃：蹲姿按 `jump` 且上方无阻挡 → 进入 `Jumping`（沿用现有跳跃速度/可变跳阈值）。
- 转向：蹲姿按反方向 → 仅转向（保持下蹲，表现等同 MZM `SPOSE_TURNING_AROUND_AND_CROUCHING`），不移动。
- 变形：蹲姿再次按 `down` 且能力集含变形球 → 进入 `Rolling`（只从现代规则的蹲姿路径）。
- 下蹲时禁止正上瞄准：保留 `aim=Forward`，除非 `diagonalAim` 明确指向斜上/斜下（§4.4）。
- 碰撞/受击高度：MZM 站姿顶高 31px、蹲姿 23px（Δ8px；`refs/mzm/src/data/samus/samus_animation_pointers.c:3764-3790`，block=16px）。本仓新增 `CROUCH_HALF_HEIGHT`（候选值：站立 15 − 8 = 7 或经现有 `radius_y` 语义校准后的值），在全部玩家碰撞/受击/道具拾取高度计算处（`collision_half_height()` 及 `sim.rs`/`pickup.rs`/`elevator.rs`/`skree.rs` 等调用点）统一生效；校准测试与证据在实现时写入本 spec 附录。注意 `ROLL_HALF_HEIGHT=8` 是既有滚球值，不得改动。

### 4.4 瞄准方向

证据：`refs/mzm/src/samus.c:2965-3100`（`SamusAimCannon`）、`refs/mzm/include/constants/samus.h:39-41`（`DIAG_AIM_*`）、`:146-147`（`ACD_DIAGONALLY_*`）。

| 姿态 | 输入 | 瞄准 |
|---|---|---|
| 站立/落地 | `up` 且当前 timer==0 | 正上（现有行为） |
| 站立/落地 | `diagonalAim + up` | 斜上 |
| 站立/落地 | `diagonalAim + down` | 斜下 |
| 站立/落地 | 其余 | 前向 |
| 行走（地面） | `up`（无 diagonalAim） | 斜上 |
| 行走（地面） | `down`（无 diagonalAim） | 斜下 |
| 行走（地面） | 松开上/下 | 前向 |
| 下蹲 | `diagonalAim + up/down` | 斜上/斜下 |
| 下蹲 | 其余（含正上） | 前向 |
| 空中（跳/旋转/太空跳/螺旋攻击） | `up + 方向` | 斜上 |
| 空中 | `up` | 正上 |
| 空中 | `down + 方向` | 斜下 |
| 空中 | `down` | 正下 |
| 空中 | 其余 | 前向 |

- 空中向下瞄准即「跳跃向下攻击」动作基础；开火按当前瞄准方向发射。方向键改变朝向时同步更新方向（沿用现有转向规则，MZM 空中朝向逻辑不在本规则集扩展）。
- 现有 `PlayerAction::AimingUp`/`JumpingAimingUp` 仅在正上瞄准时使用；斜向/向下瞄准期间保持原动作并通过独立的现代瞄准字段（`ModernAim { Forward, Up, DiagonalUp, DiagonalDown, Down }`）供开火与渲染读取，避免修改 `PlayerAction` 词表与存档编码。

### 4.5 开火与弹道

- `FireDirection` 扩展为 `Forwards | Upwards | DiagonalUp | DiagonalDown | Downwards`（`crates/game-core/src/player.rs:185`）；`FireRequest` 同步携带现代瞄准方向。
- 武器/投射物层按方向与 `facing` 计算初速度与轨迹选择（`crates/game-core/src/weapons.rs:243`、`crates/game-core/src/projectile.rs:84`）；MZM 的斜向/向下弹道向量与速度表在实现前从 `refs/mzm` 取证并写入本 spec 附录（不得凭直觉取值）。
- 现代规则关闭时 `FireDirection` 只产生 `Forwards`/`Upwards`，既有行为不变。

### 4.6 动画与素材

- 需要的新帧：下蹲待机、下蹲开火、斜上瞄准/开火、斜下瞄准/开火、空中正下/斜下瞄准/开火（含各朝向翻转）。
- 素材来源优先级：先查社区 NES 风格素材（记录来源、许可与下载指针）→ 不行则自制并登记（8×8 4 色索引帧，NES 调色板索引）。
- 禁止搬运 MZM 的 GBA 图形/数据（D5）；素材经 `data/` 或 `game-render-nes` 帧表登记，配合 `docs/findings/` 的素材来源记录。
- 实现阶段可先用占位帧通过逻辑测试与输入脚本，再以正式素材替换；占位/正式替换都在计划中分步验收。

### 4.7 存档与契约

- 现代姿态/瞄准方向为瞬态：不写入 `PlayerSnapshot`，读档后复位为站立/前向；`SaveSnapshotV3` 布局不变。
- 契约 `player.action` 仍为 10 个 NES 动作名；现代动作观测点（新契约字段/事件或输入脚本+截图）另行设计，不破坏现有 84 场景。

## 5. 验收

- 单测（每切片）：规则开关默认关闭不变；下蹲迁移表；碰撞盒高度；瞄准方向表逐行；开火方向/弹道；空中向下射击；存档往返不变。
- 可复算输入脚本 + 录屏（人看录像，D8）；默认 256×224 像素不变。
- 门禁：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；每切片提交后独立 verifier 对抗复核，verdict=pass 才算完成。

## 6. 开放问题（默认假设，待用户确认）

1. 开关形态：默认关闭 + `--modern-actions`（或等价启动参数）开启（默认假设）。
2. 对角瞄准键位：手柄 L/R，键盘左 Shift/右 Alt（默认假设，可改）。
3. 素材来源：优先社区素材，否则自制并在 `docs/findings/` 登记（默认假设）。
4. 下蹲音效：先用现有音效映射或静音，待音效素材确定（默认假设）。
5. 范围：是否同时实现「蹲姿再次按 ↓ 变形球」；本 spec 暂按 MZM 语义纳入（默认假设）。
