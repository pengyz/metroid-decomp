# 阶段 2 S3 规格：敌人、生成器、敌弹与碰撞

> **状态：S3 实施完成并通过切片出口独立复核（2026-12-19，`v-stage3-exit` verdict=pass，无阻断）。** 本文件只描述可观察行为与验收口径，不绑定实现代码。规格与计划的独立复核均已在实施前通过。
> **阶段 2 整体出口未达成**：S4 掉落接触/拾取奖励/进度、S5 Boss/结局/密码/死亡重生/模式切换、S6 音频不在本规格内。

## 0. 摘要

本切片在 S1（玩家/武器）与 S2（世界/呈现/房间载入）之上，补齐原版的**敌人领域**：

- 房间对象记录中的敌人生成、6 个敌人槽的初始化/清槽/可见性裁剪、七态生命周期；
- 所有**非 Boss**敌人 AI、公共移动/动画/朝向/加速框架、AI 分配表与移动指令串，含 PipeBugHole 重生器；
- 6 个敌弹槽（Dragon/Polyp/Fireball 共用 EnProjectile 机制）、Skree 4 槽旋转弹、Mellow/Memu 4 槽小敌；
- 4 个敌人爆炸槽的更新/移除；玩家弹×敌人、敌人/敌弹×玩家、玩家炸弹/无敌帧/螺丝攻击等碰撞与受伤；
- 敌人受伤、冻结、爆炸、死亡完成、掉落槽（Pickup 状态）；
- 契约新增观测字段与 S3 T2 场景。

**明确不在 S3：**

| 内容 | 去向 | 理由 |
|---|---|---|
| Kraid、Ridley、MotherBrain、Zebetite 的 Boss 状态机与专属攻击（含 KraidLint/KraidNail、RidleyFireball 的产出 AI、Tourian Rinka spawner/EndTimer 流程） | S5 | 开发规划 §5 把 Boss/结局/密码/死亡重生/模式切换划入 S5；S3 只保留通用 EnProjectile 机制供其复用 |
| 掉落物的接触拾取奖励、能力/道具进度、能量/导弹配额存档、`UpdateEnemy_Pickup` 的接触奖励结算（`isHit & $24` 加血/加导弹分支） | S4 | S3 实现 `EnemyCompleteDeath` 的掉落入槽与 Pickup 状态计时/移除，并保留 `isHit` 标记；接触奖励/被拾取后的玩家字段变化由 S4 验收。**S3 T2 场景不得触碰 Pickup 槽**；若路线不可避免，S3 范围必须返工 |
| 敌人精灵的最终 OAM/画面呈现与调色板视觉细节 | 呈现切片接入 | 本规格只要求行为状态（anim index/frame/delay/palette intent）与 oracle 行为一致；L4 画面质量另按既有呈现契约处理 |
| 音频事件语义与 SFX 通道（EnemyHit/MetroidHit 等） | 音频切片/呈现 | S3 不得因 SFX 改变行为状态；如需观测只记录语义事件，不把 SFX 作为 S3 通过条件 |

## 1. 验收与完成判据

1. `docs/spec` 本规格通过独立 verifier 复核；实施计划通过 `writing-plans` 自检后提交用户审阅。
2. S3 工作包全部完成后：新增 S3 T2 场景在 `--kernel modern --runs 3` 下 3 次 sha 唯一；现有 S1/S2 T2（13 个）与旧 22 房间 oracle body（22/22）不回归；`gates/cli.py check` PASS（FAIL=0）。按用户 2026-12-19 裁决的 `docs/spec/acceptance-paradigm.md`，逐帧强一致已退出验收标准：本切片实际 2 条 S3 T2 `pass(match)`（activate-kill、skree-mellow），另 2 条（death-drop 的 RNG 主循环等待相位、touch-damage 的门装载窗 1 tick 起点）登记为已知时序偏差（见 `docs/findings/stage3-slice3-enemies-projectiles.md` §S3 出口复核），不宣称 4/4 match。
3. 至少覆盖：敌人生成/激活/移动、玩家弹命中/受伤态/死亡完成、掉落入 Pickup、敌人接触伤害、敌弹产出/命中、Mellow/Skree 池、PipeBugHole 与爆炸槽。各敌人行为按 §4.7 规则表实现，并有 asm 锚定单元测试；未被 T2 场景覆盖的行为显式登记为“单测覆盖、T2 缺口”而不是隐含通过。
4. 不修改 `crates/game-core/**`、`gates/**`、比较器阈值/白名单、既有契约字段语义与既有场景；S3 新场景无 provisions/fixtures（由真实输入路线驱动）。
5. 既有 `enemy_killed` 契约事件语义保持为“帧边界 `EnExtra.status` 进入 Explode(3)”，**不等于死亡完成**；死亡完成由 `enemy.slots` 的 `status` 变为 Pickup(5)/NoEnemy(0) 与爆炸计时验证。S3 不要求 regular beam 直接死亡路径产生 `enemy_killed`。
6. 独立出口复核（证伪立场 verifier）verdict=pass，并更新 `docs/design/legacy-retirement-ledger.md` 对应行（旧核心敌人逻辑状态不得在未实现时标成已退役）。

## 2. 证据基线与权威来源

- 最终真相：`rom/Metroid (USA).nes` 字节 + FCEUX 2.2.3 oracle；**动态执行/判定用 FCEUX**，Mesen2 仅历史/显式交叉校验（`docs/findings/mesen-retirement.md`）。
- 反汇编：`refs/m1disasm/SRC/prg7_engine.asm`（`UpdateWorld` 07:CB29、`CollisionDetection` 07:F034、`UpdateAllEnemies` 07:F345、`UpdateEnemy` 07:F351、`UpdateEnemy_UpdateEnData05Bit6` 07:F3AA、`UpdateEnemy_Resting/Active` 07:F3BE/F3E6、`GetEnemyType` 07:EB28、`LoadEnemy`（`prg7_engine.asm` 中 enemy record 话载入段）、`UpdateAllEnProjectiles` 07:F93B、`UpdateAllEnemyExplosions` 07:FA9D、`UpdateAllPipeBugHoles` 07:FAF2、`UpdateAllSkreeProjectiles` 07:FBDD、`UpdateAllMellows` 07:FC65、`SpawnEnProjectile` 07:F870、`ExplodeEnemy` 07:F611、`EnemyCompleteDeath` 07:DCF5、`IsObjectVisible` 07:DFDF、`DrawEnemy` 07:DD8B）；各区 `prg{1,2,3,4,5}_*.asm` 的 `ChooseEnemyAIRoutine`、敌参数表 `$962B-$977B`、`EnemyMovementPtrs`、`EnemyMovementChoices`；`refs/m1disasm/SRC/enemies/*.asm`；`refs/m1disasm/SRC/constants_ram.asm`（`En`/`EnExtra`/`EnExplosion`/`SkreeProjectile`/`Mellow`/`PipeBugHole` 结构、`$0400`/`$6AF4` 池基址、`$A0`/`$B0`/`$F0` 池）。
- 既有规格（S3 直接引用；若冲突按 ROM/asm 更正）：
  - `docs/spec/enemy-common.md`、`docs/spec/enemy-ram-face.md`、`docs/spec/enemy-ai-tables.md`、`docs/spec/enemy-spawn-tables.md`、`docs/spec/dispatch-tables.md`、`docs/spec/room-data-format.md`；
  - `docs/spec/player-damage-chain.md`、`docs/spec/drops-and-pickups.md`、`docs/spec/boss-ai-tables.md`（仅作 Boss 边界参考）；
  - `docs/spec/stage2-slice1-player-weapons.md`、`docs/spec/stage2-slice2-world-presentation.md`（新内核与契约约定）。
- 旧核心 `crates/game-core/src/enemy/**`（含各 AI 模块注释与测试）**只作线索**，不是真相；新内核不得依赖旧核心 crate，也不得复制其已知 bug。任何数值/状态常量以 asm 行号或可复现字节脚本落到规格/测试。

## 3. 领域模型与接入架构

### 3.1 语义边界

`crates/game-rules-nes` 是新的语义内核。敌人域不得暴露 NES 字节布局/零页/名表地址给 game-core 或上层 UI；RAM/ROM 字节只在 `game-data`/契约适配器边界出现。

新增/扩展的语义类型（名称可由实施计划定稿，但语义必须保留）：

- `EnemySlot`: 6 个普通敌人槽（`status`, `kind`, `position: Point`, `velocity`, `subpixel`, `movement_index`, `movement_instruction`（与 `chunky_explosion_timer`/`speed_subpixel_y` 为同一原版字节的 union 语义，实现须显式建模别名）, `delay`, `data0a`, `health`, `previous_status`, `data0d`, `weapon_action`, `special_attributes`, `is_hit` 方向位, `data05` 语义位, `radius_x/radius_y`, `on_screen`, `animation`（anim_index/anim_frame/anim_delay/reset_anim_index））；
- `EnemyKind`: 按区域/类型语义枚举（SidehopperFloor/Ceiling、Dessgeega、Waver、RipperI/II、Skree、Crawler、Rio、PipeBug、Squeept、Swooper/Geruta/Holtz、Multiviola、Dragon、Polyp、MetroidRed/Green、Rinka、TourianSpecial、Remove、Null、BossBoundary 等；Boss 类型只保留“未实现”边界，不得静默映射为普通 AI）；
- `EnemyStatus`: NoEnemy/Resting/Active/Explode/Frozen/Pickup/Hurt（数值映射到原有七态，行为规则不变）；
- `EnemyProjectile`（6 槽，含 `kind`, `movement_id`, `status`, 位置/速度/朝向/等待/冻结/捡起边界）；`SkreeProjectile`（4 槽）；`Mellow`（4 槽）；`EnemyExplosion`（4 槽）；`PipeBugHole`（4 槽）；
- `EnemyEvent`: 内部至少 `EnemySpawned{slot,type}`、`EnemyEnteredExplode{slot,type}`、`EnemyDeathCompleted{slot}`、`PlayerHurt{...}` 等；对契约只暴露 §5 定义的字段与既有 `enemy_killed`（其语义固定为“进入 Explode”，见 §5），不得用内部事件冒充新契约事件而不更新 schema。

模块边界（建议，计划可调整但不得破坏依赖方向）：

- `crates/game-data/src/...`：从 ROM/资产包提供**只读数据表**：每区 AI 分配表（新增语义 API，不得在 strict 域内解析 asm）、参数表（health/animation/force/阈值/delay/move choice）、移动串/表、房间对象记录解析；不包含行为状态机。
- `crates/game-domain/src/enemy.rs`：纯语义类型/错误，不依赖 `game-data` 的 RAM 细节。
- `crates/game-rules-nes/src/enemies.rs`（或 `enemy/` 子模块）：七态、生成、可见性、公共移动/动画/AI 调度、各敌人行为、敌弹/Mellow/Skree 更新；`crates/game-rules-nes/src/explosions.rs` 与 `pipe_bug_holes.rs`（或等价模块）承载 4 槽爆炸与 PipeBugHole 重生；
- `crates/game-rules-nes/src/collision.rs`：玩家弹、敌人、敌弹、玩家、门、瓦片的碰撞仲裁；不得在 weapons/enemies 各自重复判定同一对实体；
- `crates/game-rules-nes/src/sim.rs`：按 §4.1 的主循环相位编排；`weapons.rs` 通过明确 API 查询/标记被击中的敌人槽，不反向持有敌人领域状态；
- `crates/game-shell/game-shell-pc/src/contract.rs` / `modern.rs`：把 S3 语义字段投影为契约新字段（§5）；旧 `game-core` 仅保留给 legacy oracle/差分，不接新内核。

### 3.2 确定性

敌人更新只使用虚拟帧计数、确定性 RNG（`GameRng` 语义）和房间/玩家状态；不得读宿主机时间、系统环境变量或依赖 hash 迭代顺序。S3 新增随机路径（AI 选择/移动选择/掉落/熔岩等）必须在规格/测试中指明 RNG 调用点与消费顺序。

## 4. 行为规则

规则编号用于测试与复核追踪；每条都须有 asm/规格证据（§2）。数值细节以 asm/现有 spec 为准，本节规定行为口径与不可简化点。

### 4.1 R-TICK-1：主循环相位

原版 `UpdateWorld 07:CB29` 每帧顺序（A 级，`refs/m1disasm/SRC/prg7_engine.asm:2495-2519`）：

1. `UpdateAllEnemies`（普通敌人槽 5→0）
2. `UpdateSamusProjectiles`
3. `UpdateSamus`
4. `AreaRoutine`
5. `UpdateElevator`
6. `UpdateAllStatues`（Boss 雕像，S3 不改行为；留边界）
7. `UpdateAllEnemyExplosions`
8. `UpdateAllMellows`
9. `UpdateAllEnProjectiles`
10. `UpdateAllSkreeProjectiles`
11. `SamusEnterDoor`
12. `UpdateAllDoors`
13. `UpdateAllTileBlasts`
14. `CollisionDetection`（**不含 Skree**；Skree 与 Samus 的碰撞在 `UpdateAllSkreeProjectiles` 内）
15. `DisplayHUD`
16. `UpdateAllPipeBugHoles`
17. `CheckMissileToggle`
18. `UpdateAllPowerUps`
19. `UpdateTourianItems`

S3 新内核的每帧更新必须实现与本切片有关的相位顺序：敌人 AI/移动先于玩家弹更新与玩家更新；敌人/玩家/弹/门/瓦片的状态在 `CollisionDetection` 相位统一结算；Skree 弹在自己的更新相位内检测与 Samus 碰撞；碰撞结算后再产出事件/截图状态。S2 的载房窗/滚动处理与 S3 相位不得互相覆盖（载房窗冻结、S2 输入锁语义保持）。若某相位属于 S4/S5（PowerUps、TourianItems、Statues、AreaRoutine 的 Boss 部分），保留空操作边界并明确登记，不得偷偷改变顺序。

### 4.2 R-ROOM-1：房间载入/卸载与生成

- 进房（房间切换/换区/门滚动完成）时，原版 `DestroyEnemies 07:C8BB` 清 `$6AF4` 起 256 字节（6 普通敌人 + 6 敌弹 + 4 敌人爆炸 + MotherBrain/Mellow handler 的 Extra 槽），并清零页 `$97-$DE` 的 Skree/Mellow 等池状态；**`$0400` 起的 En 本体字节不被清零，保留旧值**。S3 语义上以 `status=0` 表示槽空，但契约必须按原版编码空槽的残留字段（不能把残留强制归零，否则与 oracle 分叉）；同时清 `MetroidOnSamus`/Metroid 锁存。清槽/重建必须与房间对象重建同相位（参考 `enemy-spawn-tables.md` §2、`room-data-format.md` §3）。
- 敌人记录来自房间对象段的 type 1（3 字节）：`b0` 高 4 位槽 0..5、低 4 位=1；`b1` bit7=tough、bit6=miniboss 门禁，`specialAttribs = b1 & 0xC0`（覆盖赋值，不是按位或；同时写入/清除 bit7 与 bit6）、低 6 位 `etype`。**miniboss 门禁方向**：`KraidStatueStatus == 0`（Boss 仍存活）才载入该记录并置 `KraidRidleyPresent=1`；`KraidStatueStatus != 0`（已击败）跳过记录（`GetEnemyType 07:EB28`，`refs/m1disasm/SRC/prg7_engine.asm:8913-8935`）。`b2` 高 4 位 y→`(b2 & F0)|8`、低 4 位 x→`(b2 << 4)|C`。写槽字段严格按 `enemy-spawn-tables.md` §2.2：`status=Resting`、`isHit=0`、`hi=(PPUCTRL^ScrollDir)&1`、朝向位/`data05` 初始化、`delay=InitDelayTbl[type]`、`data0D=ForceSpeedTbl[type]`、`health=HealthTbl[type]`。`data05` 的初始化按 `LoadEnemy` 的 `asl/ror` 语义只把 `L977B.bit7` 旋入 bit7，**低 7 位保留载入前残留值**（不是整字节覆盖）；tough 时 `health = (health << 1) & 0xFF`（统一 asl，无独立 Ripper 分支）。未写的字段保持残留值，不得“补默认”。
- `IsSlotTaken` 槽占用规则必须按原版：目标槽 `status != 0 && data05.bit1 != 0` 时跳过该生成记录（不能改成“status !=0 就跳过”）；类型表读取/写入顺序不得改变 RNG 消费（若初始化路径有随机调用，必须保序）。
- 特殊物品类型：1（Squeept）、3（Mellows/Memus）按 `ScanForItems` 条件生成/登记；7（PipeBugHole）由 `LoadPipeBugHole 07:EC57` 写入 4 个 PipeBugHole 槽（见 §4.7）；8（Rinka spawner）与 Tourian 的出生点/EndTimer 交互由 S5 接续，但 S3 必须为 `SpawnRinka_InitPositionXY`/AI 保留可调用入口或显式未实现边界；2（PowerUp）留给 S4 边界，不在 S3 场景中生成/接触。
- 敌人生成不得依赖 `provisions`/测试夹具；测试可用纯构造状态播种，但 T2 场景必须由输入路线自然触发。

### 4.3 R-STATE-1：七态与槽循环

逐槽顺序（`UpdateAllEnemies 07:F345`）为槽 5→0。`UpdateEnemy 07:F351` 的准确顺序：

1. `status==0` 不检查可见性；`status` 为 1/2 时调用 `CheckIfVisible`；`status>=3` 不检查可见性。
2. `CheckIfVisible`：`data05.bit1 !=0` 直接通过；否则调用 `IsObjectVisible`；不可见时**双返回跳过 `UpdateEnemy` 其余部分**（不再执行 bit6 更新/PreAI/AI/React）。
3. 所有未被双返回的槽（含 `status==0`）都执行 `UpdateEnemy_UpdateEnData05Bit6`：按 asm `07:F3AA`，保留 `data05` 的 bit7、bit5..0，**将 bit6 重写为 `((slot_id ^ FrameCount) & 1) << 6`**（`slot_id` 为槽号 `X/16`；不是对旧 bit6 简单翻转）。
4. 保存 `EnemyStatusPreAI = status`，然后按七态 `JumpEngine`（status 0→`ExitSub`；1..6 对应各态；≥7→`RemoveEnemy`）。

状态分派（`UpdateEnemy_Resting` / `UpdateEnemy_Active` / `UpdateEnemy_Explode` / `UpdateEnemy_Frozen` / `UpdateEnemy_Pickup` / `UpdateEnemy_Hurt`）：

- `Resting`：`data05.bit6` 置位→跳过前置块，直接跳 `UpdateEnemy_Active_BranchB`（React→ChooseAI）；bit6 清→清 `jumpDsplcmnt/movementInstrIndex/data0A`，执行 ForceSpeed、距离阈值、resting 动画/`data1F`，`delay!=0` 时尝试转 Active；成功后**只跳 `Active_BranchB`**（不执行 Active 的 ForceSpeed/熔岩/BranchA），最终仍经 `Active_BranchB` 的 React→ChooseAI。尾件由 `PreAI` 在 `UpdateEnemyCommon_Decide` 分派（Resting→noMove），不是由 Resting 函数直接决定；`UpdateEnemyCommon` 的 noMove 语义见下。
- `Active`：`data05.bit6` 置位→跳过前置块，跳 `Active_BranchB`（仍执行 React + ChooseAI）；bit6 清→若 `data05.bit5` 置位则重装 `delay` 并把 status 递减（触发回 Resting）；否则 ForceSpeed、距离阈值、熔岩移除检查（`RemoveEnemyIfItIsInLava`：横向滚动且 `y>=$EC` 才移除，无独立横向越界/out-of-room 检查）；随后一律 `Active_BranchB` 的 React→ChooseAI。**30FPS 门只跳过前置块，不跳过 React/AI**。
- `Explode`：直接 `ChooseEnemyAIRoutine`（不走 React）。
- `Frozen`：先 React 玩家弹；若 React 后 `status==Explode` 则走 `UpdateEnemyCommon` 的 full 公共尾件（anim+move）；否则 palette 意图+`FrameCount&7==0` 时每 8 帧无条件递减 `data0D`，到 0 恢复 `prevStatus` 并重装 ForceSpeed delay，`data0D<0x0B` 时闪烁；走 no-move-no-anim 公共尾件。
- `Pickup`：S3 实现 `data0D` 每 4 帧递减、到 0 移除，以及 `isHit` 位保留；**S3 不实现 `isHit & $24` 的接触奖励结算（S4）**。T2 场景不得触碰 Pickup 槽（见 §0/§4.6）。
- `Hurt`：递减 `specialAttribs` 计时，到 0 恢复 `prevStatus` 高两位到 `specialAttribs`、低六位到 `status`（Metroid 命中导弹的重新冻结规则见 §4.6）；Hurt 不调用 `EnemyReactToSamusProjectile`，期间命中标志由公共尾件清除（两次命中场景必须等 Hurt 结束）。
- 状态值 ≥7 走 `RemoveEnemy`；不得 panic，也不得静默当作 NoEnemy 继续 AI（边界行为有测试）。
- `UpdateEnemyCommon` 三入口语义：`full`=anim+EnemyMove；`noMoveNoAnim`=tough palette 意图+DrawEnemy 状态/可见位维护+清 isHit/weaponAction；`noMove`=anim 后走 `noMoveNoAnim`。`UpdateEnemyCommon_Decide` 在 AI 尾部分派 `PreAI`：Resting→noMove（`$8003`）、Explode→noMoveNoAnim（`$8006`）、其余→full（`$8000`）；三分支不可合并。

### 4.4 R-VIS-1：可见性与名表页

可见性判定 `IsObjectVisible 07:DFDF` 必须保留全部分支，不得简化成屏幕 AABB：

- 水平滚动房（`ScrollDir & 2 != 0`）：`same_nt = ((hi ^ PPUCTRL_shadow) & 1)==0`；`carry = x >= ScrollX`；异名表且 `carry` 置→不可见；异名表且 `carry` 清→`rx + (x-ScrollX) < 256`（8 位回绕语义）可见；同名表且 `carry` 清→不可见；同名表→`rx < (x-ScrollX)` 可见。
- 垂直滚动房：同构但用 `y`/`ScrollY`，异名表分支包含 `-16` 的 `sbc` 与 `cmp $F0`，轴检使用 `radiusX`（原版 quirk，不可改成 radiusY）；同名表取 `rx < (y-ScrollY)`。
- `DrawEnemy` 维护 `data05.bit1`（可见闩）；`UpdateEnemy_CheckIfVisible` 在 `bit1` 已置位时不重算；不可见时“双返回”跳过整槽 `UpdateEnemy` 后续（不执行 bit6 更新、PreAI、AI、React）。但 `CollisionDetection` **独立遍历 6 槽且没有可见性门**，不可见敌人仍参与碰撞判定（原版行为，不得以“不可见”省略碰撞）。

### 4.5 R-MOVE-1：敌人移动/动画/激活公共框架

- `EnemyMove`：status≠Active 或 `data05.bit6` 置位时不移动；每帧按速度/亚像素/加速度（沿用原版 8.8 语义与取整）移动，逐像素上下左右走并处理碰撞失败处理器（bounce/land/翻转朝向）；所有方向失败处理器、边界回绕/越界的先后顺序必须与 asm 一致。移动查询瓦片使用当前房间 layout 的，不能读旧 `game-core` RAM。
- `EnemyMovementPtrs`：`movementIndex 0..=19` 与朝向位选择每区表中的移动串；索引公式 `(movementIndex*2 + facing)*2`、`$0000` 空项 quirk、越界不检查（原版读零页）按 `docs/spec/dispatch-tables.md` §3 保留或在边界测试中明确登记。`EnemyMovementChoices` 的激活选择使用原版 RNG/帧计数组合与指令串语义（包括加速、速度阈值、翻转、延迟等指令）。
- 动画：按区 `EnemyAnimTable`/active/resting/delay/init offset 表更新 animIndex/animFrame/animDelay；`UpdateEnemyAnim` 的初始化延迟与翻转（`data1F`）语义必须一致；S3 以状态字段与 oracle 对齐验收，不要求 OAM 像素。
- 激活前检查：`TryBecomingActive` 的 `delay`/距离阈值/`data05.bit3`/bit4/bit5 组合、ForceSpeed 的 `L968B` 位与朝向/轴向计算、`data1F` 写入都按 asm；任一帧相位错误必须被 T2 检查点抓到。

### 4.6 R-HIT-1：碰撞与受伤

`CollisionDetection 07:F034` 的实体对与门控保留原版语义（顺序按 asm：Mellow/玩家与玩家弹、门/玩家、6 敌人槽 5→0 与玩家弹/玩家、敌弹、炸弹；**Skree 不在其中**，见 §4.8）：

- 敌人槽：status=0/Explode 不参评；Pickup 不参与玩家弹碰撞；6 槽玩家弹×敌人子段以及玩家弹×Mellow 子段没有 `SamusInvincibleDelay`/`IsSamusDead` 门（ground truth：`refs/m1disasm/SRC/prg7_engine.asm:10060-10220`）；Mellow×Samus（`:10076` `IsSamusDead`、`:10079` 读 `SamusInvincibleDelay`）、门×Samus（`:10125` `IsSamusDead`）、炸弹×Samus（`:10219` `IsSamusDead`）以及敌人×Samus、敌弹×Samus 子块仍按 asm 各自执行已死/无敌门，不得用本句排除。命中**只写** `Enemy.weaponAction=projectile.status`、设置弹/敌 `isHit` 方向位（`distHi*8` 等）；**不在此相位调用 `EnemyReactToSamusProjectile`**。React 在下一帧 `UpdateEnemy` 的 Resting/Active 的 `Active_BranchB`（或 Frozen 开头）执行；碰撞只记录命中标志。
- 敌人接触 Samus：先 `SetEnemyTouchingSamusFlags` + screw attack 判定，再按 `status>=Frozen` 早退；因此 Frozen/Pickup/Hurt 被螺丝攻击时仍会置 `weaponAction=ScrewAttack`/`isHit` 后返回、不伤害 Samus；普通敌写 `SamusHurt010F` 并查 `L968B[type]&0x10` 门；即使不改变伤害，touching 标志仍要设置；螺丝攻击转为对敌命中并按 asm 标记。
- 敌弹×Samus：先 `IsSamusDead` 门（已死跳过）；跳过 Pickup/无敌帧；写 `isHit` 方向位；**螺丝攻击激活时直接返回，不扣血、不写 `SamusHurt010F=$80`**；仅非螺丝路径写 `SamusHurt010F=$80`、设置 Samus isHit 标志并按 `AreaEnemyDamage`（Brinstar 128、Norfair 256、Tourian 768、Kraid 512、Ridley 576；具体 BCD/内部表示按现有 `player.apply_damage` 契约）扣血；不把敌弹伤害写成固定值。
- 炸弹/门与玩家：`KnockSamusBackIfCollided`、垂直/斜向击退、`SamusKnockbackIsBomb` 与无敌帧/门碰撞的 bug 行为按 asm/既有 `player-damage-chain.md` 保留（Stage A 不修）。
- 受伤/冻结反应：`EnemyReactToSamusProjectile 07:F536`：
  - 仅 `isHit & $20` 处理；Ice 武器且 `specialAttribs.bit6==0`（非 miniboss）且非已冻→`prevStatus=当前 status`、status=Frozen、`data0D=$40`（512 帧的 8 帧计数）；
  - Metroid 的 `L977B&$20` 分支（health=5、清锁存、是否重新冻结）、无效伤害（health=$FF）、何类武器无效/有效、SFX 选择（0/4→EnemyHit、8→BigEnemyHit、其余当 MetroidHit、miniboss→BossHit）按 asm；
  - 保存 `prevStatus=(Frozen? 旧prevStatus: status)|specialAttribs`（位或语义），普通敌/missile/screw/ice 分支、Hurt 计时（普通 $0A、miniboss $03）与 metroid 只在冻结/导弹下接受伤害的规则不得简化；
  - `Hurt` 结束时恢复 `prevStatus` 高两位/低六位；Metroid 导弹命中保持冻结的特殊规则；`FreezeEnemy` 冻结计时每 8 帧无条件递减 `data0D`（`data0D<0x0B` 只是闪烁门，不是递减条件），归零恢复 status 并重装 `EnemyForceSpeedTowardsSamusDelayTbl[type]`。
- `ExplodeEnemy 07:F611`：设置 `status=Explode`。若**非 miniboss 且 `weaponAction < wa_RegularBeam+1`（regular-beam 路径）**，先调用 `EnemyCompleteDeath@SkipChunkyExplosion`（跳过 chunky 计时，status 立即转 Pickup/Remove）；**随后仍写死亡动画（`InitEnAnimIndex` 改写 animIndex，不立即写 animFrame）、`chunkyExplosionTimer=0` 与 4 个爆炸槽（动画/延迟=$0A/数量 miniboss=3 否则 0/位置）**；爆炸槽全满时：非 regular-beam 路径保持 Explode 态但无槽，regular-beam 路径 status 已为 Pickup/Remove、并非 Explode。此分支不得描述为“不写动画/不建爆炸槽”。否则同样写死亡动画/计时/爆炸槽。`DrawEnemy` 在 place EnPlace1 期间 `chunkyExplosionTimer` 自增，到 `$19` 调 `EnemyCompleteDeath`。S3 必须把“完成死亡时刻”纳入行为验收，不能以 Explode 状态即算死亡。
- `EnemyCompleteDeath 07:DCF5`：清 ObjectCntrl；Tourian type2 或 4 直接 RemoveEnemy；小 Boss（`prevStatus.bit6`）走 `LDD75` 分支（MaxMissiles+=75、音乐/雕像/kill delay、无掉落）；否则存 `L968B`/metroid flag（`L977B.bit5`）→ `EnExtra.type = L977B & $20`（覆盖原 enemy type）、status=Pickup、`data0D=$60`；`RandomNumber1<$10` 1/16 不掉落；否则 `PickupTypeTable[r&7]`→animFrame（missile 80/energy 81 等原值）；导弹掉落需 `MissilePickupQtyCur < MissilePickupQtyMax && MaxMissiles != 0` 并递增配额；能量掉落需 `EnergyPickupQtyCur < EnergyPickupQtyMax` 并递增配额，且大能量仅在 **`L968B.bit0 == 1`** 时允许成功（bit0=0 走失败 `LDD5B`）；配额失败→非 Tourian RemoveEnemy，Tourian 强制配额 1/cur 0 后重试（**同一 `RandomNumber1` 重用；当 `MaxMissiles==0` 且抽到导弹时可能无限循环——原版 bug 面，登记 `docs/bug-ledger.md` 并保真，不在 S3 修复**）。掉落槽状态/动画/计时与 S4 边界一致。
- `UpdateEnemy_Pickup`：S3 仅实现 `data0D` 倒计时/槽移除及 `isHit` 位的保留；不实现、也不消费 `isHit & $24` 的接触奖励（加血/导弹）；S3 T2 必须避免 Samus 触碰 Pickup 槽（碰撞相位可能设置 isHit 位），否则会产生 S4 字段差异并判失败。

### 4.7 R-AI-1：AI 分配与各敌人行为

- 每区 16 项 etype→AI 分配表必须由 ROM 表读取/生成（`game-data` 语义 API，不能依赖旧 core），不按“同名 type 跨区同义”硬编码；`ChooseEnemyAIRoutine` 的 `$0000`（Brinstar 0B–0F 原版崩）、`RTS_95CB` 空操作、`RemoveEnemy` 清槽三语义不可合并。Boss AI 表项（Kraid/Ridley/MotherBrain 及其部件）在 S3 明确走“未实现/边界”分支，`unported!` 式 fail-loud，不得静默 NoEnemy/Remove。
- 所有**非 Boss** 敌人行为（每区出现的版本）必须实现并与 asm 逐条对齐；至少包括：
  - SidehopperFloor、SidehopperCeiling、Dessgeega（Ridley）、Waver（右/左动画不同）、RipperI、RipperII；
  - Skree（悬顶→近距激活→坠落→落地延迟→爆体 4 弹）；Crawler/Zoomer（`ShouldCrawlerMove` 6/8 帧门、PreAI 早退、朝向表、岩浆折返 BUG 保真）；
  - Rio（accelY=-128、Samus 对齐停重力、Resting/Explode 动画出口）；
  - PipeBug（加速上升→水平前进→越界自删）；**PipeBugHole 重生器**：4 槽（`$0728-$0747`，`status`=待生成敌型、`#$FF`=空；`enemySlot,y,x,hi,unused(3)`），房间对象 type7 经 `LoadPipeBugHole 07:EC57` 初始化；`UpdateAllPipeBugHoles 07:FAF2` 在槽存在且指定敌槽非“占用且可见（data05.bit1）”时重生 PipeBug（`type==#$FF` 递减 `delay`，到 0 且 Samus 不过近时初始化 type/位置/半径 24×12/朝向/delay/health/status=Resting；`type!=$FF` 先清槽 `type=$FF, delay=1` 并 RemoveEnemy）；强变体 bit7、延迟和 Samus 距离门必须按 asm。该子系统纳入 S3 规则、契约字段与单测/场景；
  - Squeept（速度表 F6/F8/F6/FA、accelY=$40、跳/落动画、y≥E8 回 Resting）；
  - Swooper/Geruta 00/01（Norfair 与 Ridley 两种实例化，类型切换/扑落/加速/anim）；Multiviola（Norfair + Ridley，动画初始化 NoInitOffset、`$00=$01=2`）；
  - Dragon（Norfair：Resting y=$E8、每 32 帧 75% 概率 EnProjectile spawning、movement 门）；
  - Polyp（Norfair + Ridley 变体：半径/隐藏、奇偶槽射速节流与另一支门算式）；
  - Metroid（Tourian red/green：EndTimer 自删、MaxSpeed red=2/green=4、health FF 无敌、吸附/伤害 1/4、5 次炸弹命中脱附与反向速度、冻结/导弹特殊规则）；
  - Rinka（Tourian：仅 Active 且 PreAI=Resting 首帧定速、向量归一化、30fps 门、越界自删、anim beat8）；
  - Tourian type2 的 `L9A27`: `lda #$01; jmp UpdateEnemyCommon_noMove`（`refs/m1disasm/SRC/prg3_tourian.asm:558-560`）；`noMove` 不读取 A，故等价于**恒走 noMove（无 Decide/PreAI 的专用 AI 入口）**，不能写成“anim1”或按注释推断 30 伤害；
    > 【2026-12-19 更正（Task5）】`UpdateEnemyCommon@noMove`（`prg7_engine.asm:10835-10837`）先 `jsr UpdateEnemyAnim`，而 `UpdateEnemyAnim` 开头 `sta animDelay,x` 使用调用方 A（`prg7_engine.asm:6661-6682`）；故 `L9A27` 的 `lda #$01` 实为把动画节拍设为 1。`noMove` 只不读 A 作额外的尾件判定/不决定 tail，但会消费 A 作动画 delay；等价语义=`noMove(delay=1)`（无 Decide/PreAI）。
  - RemoveEnemy/Rts95CB/Null 的三语义及所有区的 `RemoveEnemy` 项。
- Mellow/Memu（特殊物品类型 3 生成，4 槽 8 字节 + handler `$F0`）：Resting/Active/Explode 三态、触 Samus/玩家弹反应、水平距离<0x10 转 Active、`AttackSamus` 中 `attackState<2` 时 x 速度=±1、y 速度=+4（bit1 清）或 -3（bit1 置），`attackTimer` 到 `$50`(80) 才回 Resting，上下边界反弹（顶部 y<0x20 强制 y+2；底部 y>=0x80 强制 y-2；0x20<=y<0x80 不强制），独立绘制/命中；S3 计划必须包含它（旧核心未实现，不能隐含跳过）。
- Kraid、Ridley、MotherBrain、Zebetite 的 Boss 状态机/攻击/生成与 Tourian Rinka spawner/EndTimer 的完整脚本留 S5；但 S3 的 `EnemyKind` 分派/数据结构必须预留且在这些类型出现时 fail-loud 报告“S5 未实现”，而不是把其 AI 当普通敌人运行。

### 4.8 R-PROJ-1：敌弹、Skree、爆炸槽与 PipeBugHole

- 6 个敌弹槽（`$0400` 的 En 槽 6..11 / `Extra` 槽 6..11）、4 个 8 字节敌人爆炸子槽（位于 En 槽 C-D 内，`$04C0-$04DF`；非独立 16 字节槽）、4 Skree 槽（`$A0`）、4 Mellow 槽（`$B0`）、Mellow handler 槽（`$04F0` / En 槽 F，Extra `$6BE4`）、4 PipeBugHole 槽（`$0728-$0747`）的数量与生命周期固定，不得动态扩容/改变槽顺序。En 槽 E 是 MotherBrain，不与 Mellow handler 混用。
- `SpawnEnProjectile 07:F870`：检查射手 `data05.bit4`、`expectedStatus & status !=0` 与 bit7 时 `jumpDsplcmnt==0`；从敌弹数组相对槽 0..5（绝对 En 槽 6..11）找首个空槽；写 radius=2、data05|=2、anim/朝向、status=Resting、speedX=[2,-2]（按射手朝向）、speedY=0；`anim_table_index<2` 落 Resting，否则 Active 并 `data0A=(EnData0A*2+facing)&7`；**无论 Resting/Active，`F8F8` 后统一 `SetEnProjectilePosition`**；`expectedStatus.bit6` 时切射手吐弹动画。调用者失败/无空槽的行为按 asm（不产生半初始化槽）。
- `UpdateAllEnProjectiles 07:F93B`/`UpdateEnProjectile 07:F949`：6 槽循环，Resting/Active/Frozen/Pickup/ExitSub；Active 走 `EnProjectileMovementPtrTable` 串与 `data0A`；与玩家碰撞按 §4.6（伤害/方向/isHit/SFX/无敌帧/已死门），弹体越界/撞瓦等删除顺序按 asm。
- `UpdateAllSkreeProjectiles 07:FBDD`/`UpdateSkreeProjectile`：4 槽（`$A0-$AF`，dieDelay/y/x/hi），固定速度表 `[$00,$FB,$FB,$FE,$FB,$02,$00,$05]`、延迟递减、越界清零；与 Samus 的碰撞在**该更新函数内**用 `AreObjectsTouching`/`IsScrewAttackActive`/`KnockSamusBackIfCollided`/`SubtractHealth`：Samus 无敌延迟/螺丝激活门，命中且非螺丝才击退并固定 `HealthChange=$50`。不得把 Skree 移到 `CollisionDetection`。
- `UpdateAllEnemyExplosions 07:FA9D`/`UpdateEnemyExplosion 07:FAB4`：4 槽仅 `status!=0` 更新；`delay--`；到 0 时 `delay=$0C`、`quantity--`，递减后 `<=0`（原版 `bmi/bne` 路径）调用 `RemoveEnemy`；`delay==$09` 时按 `quantity*2` 取移动表 `(00,00)/(0C,1C)/(10,F0)/(F0,08)` 调用 `EnemyBGCollideOrApplySpeed` 的 applySpeed 路径；随后 `ObjectCntrl=$80`、`AnimDrawEnemy(3)`。行为验收含槽数量/状态/delay/quantity/位置，不只是画面。
- Mellow 槽：按 §4.7 的 Mellow 规则；其随机调用必须使用同一确定性 RNG 流。

## 5. 契约扩展（S3）

在 `data/contract/observation_map.json` 中以 `"since":"s3"` 增加以下 derived 字段（全部 verified；mapping_version 变更需重采旧 22 房间 body 并验证同字节）。字段为**语义编码字符串**，用于完整抓取槽状态而不是仅有“数量”；编码格式由实施计划任务固定并在 schema 文档中写死（分隔符/十六进制大小写/空槽/字段顺序唯一）。每个 derived 字段必须同时在 `observation_map.json` 中声明其原始采集地址集合，`oracle_adapter.capture_addresses` 必须收集这些地址（当前实现跳过 derived，需扩展）；`eval_field` 与 modern Rust 投影必须用同一冻结编码器并有等价测试。（2026-12-19 Task8 实现：编码冻结与 `oracle.addresses` 规则见 `docs/spec/presentation-contract.md` §4.4.1；`oracle_adapter.capture_addresses` 已展开 derived addresses。）

- `enemy.slots`：6 个普通敌人槽按 slot 0..5 固定顺序；每槽按 32 字段固定顺序编码：`status,type,x,y,hi,health,data05,data0a,movement_index,union_06,delay,data0d,prev_status,weapon_action,special_attributes,is_hit,anim_frame,anim_index,anim_delay,reset_anim_index,radius_x,radius_y,speed_x,speed_y,speed_subpixel_x,subpixel_y,subpixel_x,accel_y,accel_x,jump_displacement,data1f,spare1c`。槽间 `|`、字段 `,`（十进制字节，无前导零/前缀）。`movementInstrIndex`/`chunkyExplosionTimer`/`speedSubPixelY` 是 En offset +6 的三个同址 union 别名（En 结构 line 76），`union_06` 按该字节取值。**空槽（status=0）也输出**，且必须按原版残留值编码（`$0400` 不清零；`$6AF4` Extra 清零），不得把空槽的 `$0400` 字段强制归零。采集地址覆盖 `$0400-$045F` 与 `$6AF4-$6B53`（如声明超集范围必须按 6 槽过滤，不得纳入爆炸/MotherBrain/Mellow handler；见下）。
- `enemy.projectile_slots`：6 个 EnProjectile 槽固定顺序，复用上述 32 字段编码（同一编码器/序列化规则）；采集 `$0460-$04BF` 与 `$6B54-$6BB3`（如声明超集范围必须按 6 槽过滤）；空槽按残留编码。
- `enemy.skree_projectiles`：4 槽固定顺序，字段 `die_delay,y,x,hi`（`$00A0-$00AF`）。
- `enemy.mellows`：4 槽固定顺序，字段 `status,y,x,hi,attack_state,attack_timer,is_hit`（`$00B0-$00CF`）。
- `enemy.explosions`：4 槽固定顺序，13 字段 `status,y,x,data05,delay,quantity,radius_y,radius_x,anim_frame,anim_delay,reset_anim_index,anim_index,hi`；采集 `$04C0-$04DF`（4×8B EnExplosion）与 `$6BB4-$6BD3`（4×8B Extra，槽 C-D 内的 4 个 8 字节子槽）；`$04E0-$04FF`/`$6BD4-$6BF3` 属 MotherBrain/Mellow handler，不得纳入。
- `enemy.pipe_bug_holes`：4 槽固定顺序，字段 `status,enemy_slot,y,x,hi`（采集 `$0728-$0747`）；空槽 `status=$FF`。
- 既有 `enemy_killed` 事件（data `enemy_type`）**语义固定为“帧边界 `EnExtra.status` 非 3→3（进入 Explode）”**，`enemy_type` 取该帧 `EnExtra.type`；它不是死亡完成事件。S3 场景只在武器路径确实经过 Explode 时要求该事件（regular-beam 直接 `SkipChunkyExplosion` 路径不保证出现，不能用它作为“死亡完成”证据）；死亡完成用 `enemy.slots` 的 status=Pickup(5)/NoEnemy(0) 及爆炸计时判定。`game-shell-pc/src/modern.rs` 的 `supported_field`/`supported_event` 必须新增所有 S3 字段与 `enemy_killed`（当前只支持 S1/S2 字段与 8 事件，不新增会直接被 modern 拒绝）；`eval_field`/schema/report 必须同步支持。`enemy_killed` 现有检测语义不得改，新增观察不得改变旧 22 场景事件序列。
- 契约工具/比较器不得通过放宽 compare 阈值或跳过字段“通过”；旧 22 场景 `observe_events` 保持不变。

## 6. S3 场景方案（T2）

所有场景：真实输入文件驱动、无 provisions/fixtures、`--kernel modern --runs 3` 3 次输出 sha 唯一；检查点覆盖下列观察点；场景文件命名与 exact frame 由实施计划 Task 在 oracle 上实测固定（必须在计划里给出实际房间/输入/帧/检查点值，不得留 TODO 到实施结束）。场景注册须保持旧 22 个 legacy oracle body 与既有 S1/S2 T2 不回归。**S3 场景不得触碰 Pickup 槽/奖励**；若路线无法避开，则该场景不属于 S3 完成口径。

| id（建议） | 目的 | 必须观测 | 必须覆盖的行为 |
|---|---|---|---|
| `s3-enemy-activate-kill` | 进入有敌人的房间，观察生成/激活/移动，用 S3 可达武器击杀一只普通敌人；可达路线只有 regular beam 时登记：“Wave/Missile→Explode/`enemy_killed` 为 T2 缺口，由 Task 4/6 单测与契约测试覆盖” | `enemy.slots`, `player.health`, `player.position_*`, `player.shot` 相关事件/字段；仅当路线经过 Explode 时要求 `enemy_killed` | 槽生成、Resting→Active、可见性/ForceSpeed、两次命中（regular beam 路径为 Hurt→SkipChunky 直接死亡/NoEnemy，经 Explode 时 Hurt→Explode→死亡完成），观察 `enemy.slots` 状态转移 |
| `s3-enemy-touch-damage` | 让敌人接触 Samus（在无螺丝攻击状态受击） | `player.health`, `player.action`, `enemy.slots`, `player_damaged` | 接触方向位、AreaEnemyDamage、无敌帧/击退、Frozen/Pickup/Hurt 不伤人的门控（可按路线只覆盖其中一支并登记） |
| `s3-enemy-death-drop` | 击杀后观察 Pickup 状态/倒计时/移除及 RNG 掉落差异 | `enemy.slots`（完整字段含 status/animFrame/data0D 等）, `world.room` | `EnemyCompleteDeath`、1/16 无掉落、导弹/能量配额、Tourian 特例中的可达分支；regular-beam `SkipChunky` 分支与 `enemy_killed` 缺失分别记录；S3 不触碰拾取奖励 |
| `s3-enemy-projectile` | 让一个敌人发射 EnProjectile 并命中/掠过 Samus | `enemy.slots`, `enemy.projectile_slots`, `player.health`, `player_damaged` | Dragon/Polyp 的 spawning 条件、EnProjectile Movement、碰撞/伤害/删除 |
| `s3-skree-mellow` | 触发 Skree 爆体 4 弹、Mellow 生成/攻击或 PipeBugHole 重生（路线可达者优先；不可达者登记缺口） | `enemy.skree_projectiles`/`enemy.mellows`/`enemy.pipe_bug_holes`/`enemy.explosions`、`player.health` | SkreeProjectiles 固定速度/伤害；Mellow Resting→Active→Resting/Explode；PipeBugHole 延迟重生；爆炸槽更新/移除 |

候选探针路线（以下数值为临时 FCEUX 探针观察，非仓库证据/非验收值；计划 Task 9 必须在 FCEUX oracle 上重新实测、记录命令与证据后定稿）：起始房 9 只有 2 个 Crawler（type5，槽4/5；f360 Resting，f802/803 Active）；槽2 type4 Skree Resting 位于进入 room20 后的 f926（不是 room9 的内容）。`s2-s2-scroll` 到 room19 可观察 Crawler 沿墙移动，且在 f1202/f1232 可用 regular beam 击杀槽1 type5（health 2→1→0；f1233 NoEnemy，不走 Explode、无 `enemy_killed`）。`s2-s2-door` 到 room24 有 3 个 Crawler（type5，槽0/2/3；槽0 为 tough），没有槽1/第4只；room24 的接触伤害具体帧值需在 Task 9 以 oracle 重新实测后写入场景，不得沿用未登记的 768→544 探针值。旧 `case-killenemy-probe` 的 hold right 路线射击全 miss，不能直接复用；新场景路线必须在 oracle 上重新实测并记录。

**显式覆盖缺口（不得静默）：** 若现有 T1 路线在可接受长度内无法到达 Norfair/Kraid/Ridley/Tourian 的某些敌人行为，则这些行为以 asm 锚定单元测试验证并在本表登记“T2 缺口 + 原因 + 后继 T1/场景”；S3 出口复核必须检查该清单。不得通过 provisions/传送/夹具伪造覆盖。

## 7. 旧核心差异与 S3 边界

- 旧核心 `crates/game-core/src/enemy/**` 的所有量（血表、动画、速度）只可作为定位线索；新内核数值必须由 ROM 表/asm 再证。
- 旧核心的 `Unported` 项（Tourian L9A27、Ridley Swooper/Multiviola/Polyp 等）在 S3 必须逐一处理：实现或作为 S5 明确边界；不得沿用 `Unported` 静默。
- S3 不实现 S4/S5 的掉落实例奖励/进度/Boss 状态机；但必须保留通用接口与 fail-loud 边界，避免把边界误当“已完成”。
- S2 的所有已通过行为（载房窗、门滚动交错、玩家输入锁、scroll_y 缺口登记）不得回归；S3 碰撞相位插入后要跑 S2 13 个 T2、旧 22 body、`gates/cli.py check`。

## 8. 证据锚与可复跑命令

- `python3 tools/contract/run.py check`（场景/字段 schema）；`python3 gates/cli.py l4`；`python3 gates/cli.py check`。
- 反汇编锚：`refs/m1disasm/SRC/prg7_engine.asm:2499-2519`（主循环）、`:10060`（CollisionDetection）、`:10662`（UpdateAllEnemies）、`:10729`（UpdateEnData05Bit6）、`:10748`（Resting/Active 30FPS 门）、`:8913-8935`（GetEnemyType miniboss 门）、`:11201`（ExplodeEnemy）、`:11878`（UpdateAllEnProjectiles）、`:12113`（UpdateAllEnemyExplosions）、`:12179`（UpdateAllPipeBugHoles）、`:12339`（UpdateAllSkreeProjectiles）、`:12447`（UpdateAllMellows）、`:5995-6016`（掉落配额/能量 bit0）、`:9184`（LoadPipeBugHole）；`refs/m1disasm/SRC/prg3_tourian.asm:558-560`（L9A27）。
- 表/结构锚：`refs/m1disasm/SRC/constants_ram.asm:85-165`（En/EnExtra/EnExplosion/EnExplosionExtra）、`:972-976`（$0400 池）、`:1294-1298`（$6AF4 池）、`:737-745`（Skree/Mellow 池）、`:56-63`（PipeBugHole）、`:1177`（PipeBugHoles 4 slots）；`docs/spec/enemy-ai-tables.md`、`enemy-spawn-tables.md`、`dispatch-tables.md`。
- 任何新增数值表/状态编码都必须在实施计划 Task 中附上可复现读取/校验命令（脚本或 hexdump）与 A 级证据；不得只引用旧核心实现。

## 9. 工作包（S3 实施计划将展开为 Task）

1. **Domain/data 骨架**：语义类型、ROM 敌人数据表读取（含每区 AI 路由 API）与房间对象解析（type1/type7/类型1/3）、6+6+4+4+4+4 槽模型、确定性 RNG 接口、S3 契约编码器/采集地址扩展、modern observer 字段/事件白名单。
2. **公共框架**：七态、槽循环（空槽/可见性双返回/30FPS/PreAI）、可见性、激活/ForceSpeed/阈值、动画/移动/失败处理器、AI 分派与三语义入口；对应单测与框架 T2。
3. **基础敌人行为**（Sidehopper/Dessgeega/Waver/Ripper/Crawler/Rio/PipeBug/PipeBugHole/Squeept 等；含重生器）。
4. **扩展敌人行为**（Swooper/Geruta/Holtz、Multiviola、Dragon、Polyp、Metroid、Rinka、Tourian L9A27、Mellow/Memu）。
5. **敌弹/爆炸/Skree/Mellow 池与碰撞积分**：EnProjectile spawn/update、Skree projectile（更新内碰撞）、explosion slot 更新/移除、Mellow 更新、玩家弹×敌人（只写命中标志；下帧 React）、敌×Samus、敌弹×Samus（已死/螺丝门）、门/炸弹/无敌帧、死亡完成/掉落入 Pickup、S4 Pickup 奖励边界。
6. **Sim 相位与事件/呈现边界接入**：按 R-TICK-1 接入，保持 S2 输入锁/载房窗，`ContractSnapshot` 投影全部新字段，`enemy_killed`（既有语义）与 `player_damaged` 对齐。
7. **场景/契约/读数**：新增 S3 T2 场景（实测房间/输入/帧/检查点）、PipeBugHole/爆炸/Mellow/Skree 覆盖或缺口登记、旧 22/S1/S2 回归、`gates/cli.py check`、出口复核与退役账本更新。

## 10. 参考与待验证项（实施前必须消除）

- `L9A27` 已按 asm 确认为 `lda #1; jmp noMove`（A 被 noMove 忽略），无 Decide/PreAI；不得再按注释推断伤害。
  > 【2026-12-19 更正（Task5）】上句“A 被 noMove 忽略”不准确：`noMove` 经 `UpdateEnemyAnim`（`07:E094`）将 A 写入 `animDelay`，故 `L9A27` 等价=noMove(delay=1)、无 Decide/PreAI。
- Rinka spawner、EndTimer、RidleyFireball、Kraid/Ridley/MotherBrain 具体入口需 S5 规格处理；S3 只能保留接口/边界，不能误报完成。
- `Mellow/Memu`、`SkreeProjectile`、`PipeBugHole`、爆炸槽旧核心可能无完整等价实现，需以 `prg7_engine.asm` 为主证据补齐；池地址/字段偏移见 §8。
- 场景路线可达性（Norfair/Tourian 长路线）与 S3 T2 输入文件在实施计划 Task 中实测后回填；不得把未实测的 frame/field 值写成“已验证”。
- Tourian 掉落重试在 `MaxMissiles==0` + 导弹抽签时可能挂死，需在 bug-ledger 登记并在 S4 边界说明；S3 保持原版行为不修。
- 契约新增派生字段/事件支持沿 `tools/contract` 与 `modern.rs` 的 schema/采集链完整落地；`enemy_killed` 只表示进入 Explode，不得当作完成死亡。
