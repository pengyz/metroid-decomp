# 阶段 2 S3 规格：敌人、生成器、敌弹与碰撞

> **状态：规格草案（待独立复核）。** 本文件只描述可观察行为与验收口径，不绑定实现代码。
> S3 实施开始前，须完成独立规格复核（verifier，证伪立场）并 pass。
> **阶段 2 整体出口未达成**：S4 掉落/拾取/进度、S5 Boss/结局/密码/死亡重生/模式切换、S6 音频不在本规格内。

## 0. 摘要

本切片在 S1（玩家/武器）与 S2（世界/呈现/房间载入）之上，补齐原版的**敌人领域**：

- 房间对象记录中的敌人生成、6 个敌人槽的初始化/清槽/可见性裁剪、七态生命周期；
- 所有**非 Boss**敌人 AI、公共移动/动画/朝向/加速框架、AI 分配表与移动指令串；
- 6 个敌弹槽（Dragon/Polyp/Fireball 共用 EnProjectile 机制）、Skree 4 槽旋转弹、Mellow/Memu 4 槽小敌；
- 玩家弹×敌人、敌人/敌弹×玩家、玩家炸弹/无敌帧/螺丝攻击等碰撞与受伤；
- 敌人受伤、冻结、爆炸、死亡完成、掉落槽（Pickup 状态）以及 `enemy_killed` 事件；
- 契约新增观测字段与 S3 T2 场景。

**明确不在 S3：**

| 内容 | 去向 | 理由 |
|---|---|---|
| Kraid、Ridley、MotherBrain、Zebetite 的 Boss 状态机与专属攻击（含 KraidLint/KraidNail、RidleyFireball 的产出 AI、Tourian Rinka spawner/EndTimer 流程） | S5 | 开发规划 §5 把 Boss/结局/密码/死亡重生/模式切换划入 S5；S3 只保留通用 EnProjectile 机制供其复用 |
| 掉落物的接触拾取奖励、能力/道具进度、能量/导弹配额存档、扫描敌人掉落后的 `UpdateEnemy_Pickup` 奖励结算 | S4 | S3 定义掉落槽与状态，结果物“被拾取后加什么”留给 S4；S3 场景不得依赖拾取奖励 |
| 敌人精灵的最终 OAM/画面呈现与调色板视觉细节 | 呈现切片接入 | 本规格只要求行为状态（anim index/frame/delay/palette intent）与 oracle 行为一致；L4 画面质量另按既有呈现契约处理 |
| 音频事件语义与 SFX 通道（EnemyHit/MetroidHit 等） | 音频切片/呈现 | S3 不得因 SFX 改变行为状态；如需观测只记录语义事件，不把 SFX 作为 S3 通过条件 |

## 1. 验收与完成判据

1. `docs/spec` 本规格通过独立 verifier 复核；实施计划通过 `writing-plans` 自检后提交用户审阅。
2. S3 工作包全部完成后：新增 S3 T2 场景在 `--kernel modern --runs 3` 下 3 次 sha 唯一且逐检查点与 oracle match；现有 S1/S2 T2（13 个）与旧 22 房间 oracle body（22/22）不回归；`gates/cli.py check` PASS（FAIL=0）。
3. 至少覆盖：敌人生成/激活/移动、玩家弹命中/受伤态/死亡完成、掉落入 Pickup、敌人接触伤害、敌弹产出/命中、Mellow/Skree 池。各 AI 家族按 §4.7 规则表实现，并有 asm 锚定单元测试；未被 T2 场景覆盖的家族显式登记为“单测覆盖、T2 缺口”而不是隐含通过。
4. 不修改 `crates/game-core/**`、`gates/**`、比较器阈值/白名单、既有契约字段语义与既有场景；S3 新场景无 provisions/fixtures（由真实输入路线驱动）。
5. 独立出口复核（证伪立场 verifier）verdict=pass，并更新 `docs/design/legacy-retirement-ledger.md` 对应行（旧核心敌人逻辑状态不得在未实现时标成已退役）。

## 2. 证据基线与权威来源

- 最终真相：`rom/Metroid (USA).nes` 字节 + FCEUX 2.2.3 oracle；**动态执行/判定用 FCEUX**，Mesen2 仅历史/显式交叉校验（`docs/findings/mesen-retirement.md`）。
- 反汇编：`refs/m1disasm/SRC/prg7_engine.asm`（`UpdateWorld` 07:CB29、`CollisionDetection` 07:F034、`UpdateAllEnemies` 07:F345、`UpdateAllEnProjectiles` 07:F93B、`UpdateAllEnemyExplosions` 07:FA9D、`UpdateAllSkreeProjectiles` 07:FBDD、`UpdateAllMellows` 07:FC65、`SpawnEnProjectile` 07:F870、`EnemyCompleteDeath` 07:DCF5、`IsObjectVisible` 07:DFDF、`DrawEnemy` 07:DD8B）；各区 `prg{1,2,3,4,5}_*.asm` 的 `ChooseEnemyAIRoutine`、敌参数表 `$962B-$977B`、`EnemyMovementPtrs`、`EnemyMovementChoices`；`refs/m1disasm/SRC/enemies/*.asm`；`refs/m1disasm/SRC/constants_ram.asm`（`En`/`EnExtra`/`EnExplosion`/`SkreeProjectile`/`Mellow` 结构、`$0400`/`$6AF4` 池基址、`$A0`/`$B0` 池）。
- 既有规格（S3 直接引用；若冲突按 ROM/asm 更正）：
  - `docs/spec/enemy-common.md`、`docs/spec/enemy-ram-face.md`、`docs/spec/enemy-ai-tables.md`、`docs/spec/enemy-spawn-tables.md`、`docs/spec/dispatch-tables.md`、`docs/spec/room-data-format.md`；
  - `docs/spec/player-damage-chain.md`、`docs/spec/drops-and-pickups.md`、`docs/spec/boss-ai-tables.md`（仅作 Boss 边界参考）；
  - `docs/spec/stage2-slice1-player-weapons.md`、`docs/spec/stage2-slice2-world-presentation.md`（新内核与契约约定）。
- 旧核心 `crates/game-core/src/enemy/**`（含各 AI 模块注释与测试）**只作线索**，不是真相；新内核不得依赖旧核心 crate，也不得复制其已知 bug。任何数值/状态常量以 asm 行号或可复现字节脚本落到规格/测试。

## 3. 领域模型与接入架构

### 3.1 语义边界

`crates/game-sim` 是新的语义内核。敌人域不得暴露 NES 字节布局/零页/名表地址给 game-core 或上层 UI；RAM/ROM 字节只在 `game-data`/契约适配器边界出现。

新增/扩展的语义类型（名称可由实施计划定稿，但语义必须保留）：

- `EnemySlot`: 6 个普通敌人槽（`status`, `kind`, `position: Point`, `velocity`, `subpixel`, `movement_index`, `movement_instruction`, `delay`, `data0a`, `health`, `previous_status`, `data0d`, `weapon_action`, `special_attributes`, `is_hit` 方向位, `data05` 语义位, `radius`, `on_screen`, `animation`）；
- `EnemyKind`: 按区域/类型语义枚举（SidehopperFloor/Ceiling、Dessgeega、Waver、RipperI/II、Skree、Crawler、Rio、PipeBug、Squeept、Swooper/Geruta/Holtz、Multiviola、Dragon、Polyp、MetroidRed/Green、Rinka、TourianSpecial、Remove、Null 等；Boss 类型只保留“未实现”边界，不得静默映射为普通 AI）；
- `EnemyStatus`: NoEnemy/Resting/Active/Explode/Frozen/Pickup/Hurt（数值映射到原有七态，行为规则不变）；
- `EnemyProjectile`（6 槽，含 `kind`, `movement_id`, `status`, 位置/速度/朝向/等待/冻结/捡起边界）；`SkreeProjectile`（4 槽）；`Mellow`（4 槽）；
- `EnemyEvent`: 至少 `EnemySpawned{slot,type}`（可选，不新增契约事件除非需要）、`EnemyKilled{type}`、`EnemyExploded`（内部/smoke）、`PlayerHurt{...}` 等；对契约只暴露 §5 定义的字段与既有 `enemy_killed`。

模块边界（建议，计划可调整但不得破坏依赖方向）：

- `crates/game-data/src/...`：从 ROM/资产包提供**只读数据表**：每区 AI 分配表、参数表（health/animation/force/阈值/delay/move choice）、移动串/表、房间对象记录解析；不包含行为状态机。
- `crates/game-domain/src/enemy.rs`：纯语义类型/错误，不依赖 `game-data` 的 RAM 细节。
- `crates/game-sim/src/enemies.rs`（或 `enemy/` 子模块）：七态、生成、可见性、公共移动/动画/AI 调度、各 AI 家族、敌弹/Mellow/Skree 更新；
- `crates/game-sim/src/collision.rs`：玩家弹、敌人、敌弹、玩家、门、瓦片的碰撞仲裁；不得在 weapons/enemies 各自重复判定同一对实体；
- `crates/game-sim/src/sim.rs`：按 §4.1 的主循环相位编排；`weapons.rs` 通过明确 API 查询/标记被击中的敌人槽，不反向持有敌人领域状态；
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
14. `CollisionDetection`
15. `DisplayHUD`
16. `UpdateAllPipeBugHoles`
17. `CheckMissileToggle`
18. `UpdateAllPowerUps`
19. `UpdateTourianItems`

S3 新内核的每帧更新必须实现与本切片有关的相位顺序：敌人 AI/移动先于玩家弹更新与玩家更新；敌人/玩家/弹/门/瓦片的状态在 `CollisionDetection` 相位统一结算；碰撞结算后再产出事件/截图状态。S2 的载房窗/滚动处理与 S3 相位不得互相覆盖（载房窗冻结、S2 输入锁语义保持）。若某相位属于 S4/S5（PowerUps、TourianItems、Statues、AreaRoutine 的 Boss 部分），保留空操作边界并明确登记，不得偷偷改变顺序。

### 4.2 R-ROOM-1：房间载入/卸载与生成

- 进房（房间切换/换区/门滚动完成）时，原版 `DestroyEnemies 07:C8BB` 清空 `$6AF4` 起 256 字节（6 普通敌人 + 6 敌弹 + 4 敌人爆炸 + MotherBrain/Mellow handler 的 Extra 槽），并清 `MetroidOnSamus`/Metroid 锁存；S3 语义上等价于清空 6 敌人槽、6 敌弹槽、4 爆炸槽、4 Skree 槽、4 Mellow 槽及 Metroid latch，且必须与房间对象重建同相位（参考 `enemy-spawn-tables.md` §2、`room-data-format.md` §3）。
- 敌人记录来自房间对象段的 type 1（3 字节）：`b0` 高 4 位槽 0..5、低 4 位=1；`b1` bit7=tough（`specialAttribs|=0x80`）、bit6=miniboss 门禁（仅 Kraid/Ridley 已击败状态允许载入）、低 6 位 `etype`；`b2` 高 4 位 y→`(b2 & F0)|8`、低 4 位 x→`(b2 << 4)|C`。写槽字段严格按 `enemy-spawn-tables.md` §2.2：`status=Resting`、`isHit=0`、`hi=(PPUCTRL^ScrollDir)&1`、朝向位/`data05` 初始化、`delay=InitDelayTbl[type]`、`data0D=ForceSpeedTbl[type]`、`health=HealthTbl[type]`（tough 时按 asm 规则翻倍；Ripper 例外的实际规则按 asm 表）。未写的字段保持 0/上次清槽值，不得“补默认”。
- `IsSlotTaken` 槽占用规则必须按原版：目标槽 `status != 0 && data05.bit1 != 0` 时跳过该生成记录（不能改成“status !=0 就跳过”）；类型表读取/写入顺序不得改变 RNG 消费（若初始化路径有随机调用，必须保序）。
- 特殊物品类型 1（Squeept）、3（Mellows/Memus）在 `ScanForItems` 路径按原版条件生成/登记；类型 8（Rinka spawner）与 Tourian 的出生点/EndTimer 交互由 S5 接续，但 S3 必须为 `SpawnRinka_InitPositionXY`/AI 保留可调用入口或显式未实现边界，不能伪装成已在 S3 完成。
- 敌人生成不得依赖 `provisions`/测试夹具；测试可用纯构造状态播种，但 T2 场景必须由输入路线自然触发。

### 4.3 R-STATE-1：七态与槽循环

逐槽顺序（`UpdateAllEnemies 07:F345`）为槽 5→0；每槽依次：`status==0` 跳过；`Resting/Active` 做可见性早退（不可见时跳过本槽整个更新，不执行 AI/碰撞/SFX）；翻转 `data05.bit6`（30FPS 门）；保存 `EnemyStatusPreAI` 快照（`status` 原值）；按七态分派：

- `Resting`：30FPS 门跳过工作；否则清 `jumpDsplcmnt/movementInstrIndex/data0A`，执行 ForceSpeed（朝向 Samus/朝向位）、距离阈值→`data05.bit4/bit3`、重装 resting 动画/`data1F`、`delay!=0` 时尝试转 Active（成功后本帧继续 Active 路径），最终走 `UpdateEnemyCommon` 的 no-move 尾径（并 React 玩家弹）。
- `Active`：30FPS 门跳过工作；`data05.bit5` 置位时重装 `delay` 并把 status 递减（触发回 Resting 的定时）；否则 ForceSpeed、距离阈值、熔岩/Out-of-room Remove 检查；React 玩家弹；走向 `ChooseEnemyAIRoutine`。
- `Explode`：直接 `ChooseEnemyAIRoutine`（由 AI/公共尾件推进爆炸/死亡）。
- `Frozen`：先 React 玩家弹；若仍存活则 palette 意图+每 8 帧递减冻结计时，到 0 恢复 `prevStatus` 并重装 ForceSpeed delay；`data0D<0x0B` 时闪烁；走 no-move-no-anim 公共尾件。
- `Pickup`：接触 `isHit & $24` 时移除并按 S4 边界保留奖励（S3 默认只移槽并产生内部事件，奖励/`item_collected` 计费在 S4 实现/验收）；未接触每 4 帧递减 `data0D`，到 0 移除；走 no-move-no-anim。
- `Hurt`：递减 `specialAttribs` 计时，到 0 恢复 `prevStatus` 高两位到 `specialAttribs`、低六位到 `status`（Metroid 命中导弹的重新冻结规则见 §4.6）；走 palette hurt 尾件。
- 状态值 ≥7 走 RemoveEnemy；不得 panic，也不得静默当作 NoEnemy 继续 AI（边界行为有测试）。

公共入口 `UpdateEnemyCommon` 三入口语义：`full`=anim+EnemyMove；`noMoveNoAnim`=tough palette 意图+DrawEnemy 状态/可见位维护+清 isHit/weaponAction；`noMove`=anim 后走 `noMoveNoAnim`。`UpdateEnemyCommon_Decide` 在 AI 尾部分派 `PreAI`：Resting→noMove（经 `$8003`）、Explode→noMoveNoAnim（经 `$8006`）、其余→full（经 `$8000`）；这三分支不可合并。

### 4.4 R-VIS-1：可见性与名表页

可见性判定 `IsObjectVisible 07:DFDF` 必须保留全部分支，不得简化成屏幕 AABB：

- 水平滚动房（`ScrollDir & 2 != 0`）：`same_nt = ((hi ^ PPUCTRL_shadow) & 1)==0`；`carry = x >= ScrollX`；异名表且 `carry` 置→不可见；异名表且 `carry` 清→`rx + (x-ScrollX) < 256`（8 位回绕语义）可见；同名表且 `carry` 清→不可见；同名表→`rx < (x-ScrollX)` 可见。
- 垂直滚动房：同构但用 `y`/`ScrollY`，异名表分支包含 `-16` 的 `sbc` 与 `cmp $F0`，轴检使用 `radiusX`（原版 quirk，不可改成 radiusY）；同名表取 `rx < (y-ScrollY)`。
- `DrawEnemy` 维护 `data05.bit1`（可见闩）；`UpdateEnemy_CheckIfVisible` 在 `bit1` 已置位时不重算；不可见时“双返回”跳过整槽（包括不消耗该槽本帧 AI/碰撞事件）。

### 4.5 R-MOVE-1：敌人移动/动画/激活公共框架

- `EnemyMove`：status≠Active 或 `data05.bit6` 置位时不移动；每帧按速度/亚像素/加速度（沿用原版 8.8 语义与取整）移动，逐像素上下左右走并处理碰撞失败处理器（bounce/land/翻转朝向）；所有方向失败处理器、边界回绕/越界的先后顺序必须与 asm 一致。移动查询瓦片使用当前房间 layout 的，不能读旧 `game-core` RAM。
- `EnemyMovementPtrs`：`movementIndex 0..=19` 与朝向位选择每区表中的移动串；索引公式与 `$0000` 空项 quirk、越界不检查的行为按 `docs/spec/dispatch-tables.md` §3 保留或在边界测试中明确登记。`EnemyMovementChoices` 的激活选择使用原版 RNG/帧计数组合与指令串语义（包括加速、速度阈值、翻转、延迟等指令）。
- 动画：按区 `EnemyAnimTable`/active/resting/delay/init offset 表更新 animIndex/animFrame/animDelay；`UpdateEnemyAnim` 的初始化延迟与翻转（`data1F`）语义必须一致；S3 以状态字段与 oracle 对齐验收，不要求 OAM 像素。
- 激活前检查：`TryBecomingActive` 的 `delay`/距离阈值/`data05.bit3`/bit4/bit5 组合、ForceSpeed 的 `L968B` 位与朝向/轴向计算、`data1F` 写入都按 asm；任一帧相位错误必须被 T2 检查点抓到。

### 4.6 R-HIT-1：碰撞与受伤

`CollisionDetection 07:F034` 的实体对与门控保留原版语义（顺序按 asm：Mellow/玩家与玩家弹、门/玩家、6 敌人槽 5→0 与玩家弹/玩家、敌弹、炸弹、Skree 等；详见 §2 指针）：

- 敌人槽：status=0/Explode 不参评；Pickup 不参与玩家弹碰撞；玩家弹命中前检查弹状态/无敌/武器类型；命中写 `Enemy.weaponAction=projectile.status`、设置弹/敌 `isHit` 方向位（`distHi*8` 等），并进入 `EnemyReactToSamusProjectile`。不得只按圆/盒距离或只写 `pending_enemy_hit` 跳过方向位。
- 敌人接触 Samus：`SetEnemyTouchingSamusFlags` + screw attack 判定；Frozen/Pickup/Hurt 不伤害 Samus（≥Frozen 早退）；普通敌写 `SamusHurt010F` 并查 `L968B[type]&0x10` 门；即使不改变伤害，touching 标志仍要设置；螺丝攻击转为对敌命中（weaponAction=ScrewAttack）并按 asm 标记。
- 敌弹×Samus：跳过 Pickup/无敌帧；write `isHit`（方向位基于离程度）；螺丝攻击时 `SamusHurt010F=80`，否则常规；伤害一律来自 `AreaEnemyDamage`（Brinstar 128、Norfair 256、Tourian 768、Kraid 512、Ridley 576，具体 BCD/内部表示按现有 `player.apply_damage` 契约）；不把敌弹伤害写成固定值。
- 炸弹/门与玩家：`KnockSamusBackIfCollided`、垂直/斜向击退、`SamusKnockbackIsBomb` 与无敌帧/门碰撞的 bug 行为按 asm/既有 `player-damage-chain.md` 保留（Stage A 不修）。
- 受伤/冻结反应：`EnemyReactToSamusProjectile 07:F536`：
  - 仅 `isHit & $20` 处理；Ice 武器且 `specialAttribs.bit6==0`（非 miniboss）且非已冻→`prevStatus=当前 status`、status=Frozen、`data0D=$40`（512 帧的 8 帧计数）；
  - Metroid 的 `L977B&$20` 分支（health=5、清锁存、是否重新冻结）、无效伤害（health=$FF）、何类武器无效/有效、SFX 选择（0/4→EnemyHit、8→BigEnemyHit、其余当 MetroidHit、miniboss→BossHit）按 asm；
  - 保存 `prevStatus=(Frozen? 旧prevStatus: status)|specialAttribs`（位或语义），普通敌/missile/screw/ice 分支、Hurt 计时（普通 $0A、miniboss $03）与 metroid 只在冻结/导弹下接受伤害的规则不得简化；
  - `Hurt` 结束时恢复 `prevStatus` 高两位/低六位；Metroid 导弹命中保持冻结的特殊规则；`FreezeEnemy` 冻结计时与闪烁。
- `ExplodeEnemy 07:F611`：普通敌人被 regular beam 命中→`EnemyCompleteDeath@SkipChunkyExplosion`（不播 chunky 爆炸动画直接完成死亡）；否则 status=Explode、写死亡动画、`chunkyExplosionTimer` 与 4 个爆炸槽（动画/延迟=$0A/数量 miniboss=3 否则0/位置）；无空槽仍爆炸但无槽；`DrawEnemy`/place EnPlace1 期间 timer 自增，到 `$19` 调 `EnemyCompleteDeath`。`UpdateAllEnemyExplosions` 独立推进爆炸槽；S3 必须把“完成死亡时刻”纳入行为验收，不能以 Explode 状态即算死亡。
- `EnemyCompleteDeath 07:DCF5`：清 ObjectCntrl；Tourian type2 或 4 直接 RemoveEnemy；小 Boss（`prevStatus.bit6`）走 `LDD75` 分支（MaxMissiles+=75、音乐/雕像/kill delay、无掉落）；否则存 `L968B`/metroid flag（`L977B.bit5`）→status=Pickup、`data0D=$60`；`RandomNumber1<$10` 1/16 不掉落；否则 PickupTypeTable[r&7]→animFrame（missile 80/energy 81 等原值）；导弹掉落需 `< MaxMissiles && MaxMissiles !=0` 并递增配额，否则能量配额按 `L968B.bit0` 判大能量资格；配额失败→非 Tourian RemoveEnemy，Tourian 强制配额 1/cur 0 后重试（BUG 保真）；掉落槽状态/动画/计时的所有字段与 S4 边界一致。

### 4.7 R-AI-1：AI 分配与各敌人家族

- 每区 16 项 etype→AI 分配表必须由 ROM 表读取/生成，不按“同名 type 跨区同义”硬编码；`ChooseEnemyAIRoutine` 的 `$0000`（Brinstar 0B–0F 原版崩）、`RTS_95CB` 空操作、`RemoveEnemy` 清槽三语义不可合并。Boss AI 表项（Kraid/Ridley/MotherBrain 及其部件）在 S3 明确走“未实现/边界”分支，`unported!` 式 fail-loud，不得静默 NoEnemy/Remove。
- 所有**非 Boss** AI 家族（每区出现的版本）必须实现并与 asm 逐条对齐；至少包括：
  - SidehopperFloor、SidehopperCeiling、Dessgeega（Ridley）、Waver（右/左动画不同）、RipperI、RipperII；
  - Skree（悬顶→近距激活→坠落→落地延迟→爆体 4 弹）；Crawler/Zoomer（`ShouldCrawlerMove` 6/8 帧门、PreAI 早退、朝向表、岩浆折返 BUG 保真）；
  - Rio（accelY=-128、Samus 对齐停重力、Resting/Explode 动画出口）；
  - PipeBug（加速上升→水平前进→越界自删）、Squeept（速度表 F6/F8/F6/FA、accelY=$40、跳/落动画、y≥E8 回 Resting）；
  - Swooper/Geruta 00/01（Norfair 与 Ridley 两种实例化，类型切换/扑落/加速/anim）；Multiviola（Norfair + Ridley，动画初始化 NoInitOffset、`$00=$01=2`）；
  - Dragon（Norfair：Resting y=$E8、每 32 帧 75% 概率 EnProjectile spawning、movement 门）；
  - Polyp（Norfair + Ridley 变体：半径/隐藏、奇偶槽射速节流与另一支门算式）；
  - Metroid（Tourian red/green：EndTimer 自删、MaxSpeed red=2/green=4、health FF 无敌、吸附/伤害 1/4、5 次炸弹命中脱附与反向速度、冻结/导弹特殊规则）；
  - Rinka（Tourian：仅 Active 且 PreAI=Resting 首帧定速、向量归一化、30fps 门、越界自删、anim beat8）；
  - Tourian type2 的 `L9A27`（anim1 + noMove，注释“takes 30 damage with varia”的状态按 asm 实现，不能因旧核心未移植而跳过）；
  - RemoveEnemy/Rts95CB/Null 的三语义及所有区的 `RemoveEnemy` 项。
- Mellow/Memu（特殊物品类型 3 生成，4 槽 8 字节）：Resting/Active/Explode 三态、触 Samus/玩家弹反应、水平距离<0x10 转 Active、攻击 4 帧模式与 80 帧回 Resting、上下边界反弹、独立绘制/命中；S3 计划必须包含它（旧核心未实现，不能隐含跳过）。
- Kraid、Ridley、MotherBrain、Zebetite 的 Boss 状态机/攻击/生成与 Tourian Rinka spawner/EndTimer 的完整脚本留 S5；但 S3 的 `EnemyKind` 分派/数据结构必须预留且在这些类型出现时 fail-loud 报告“S5 未实现”，而不是把其 AI 当普通敌人运行。

### 4.8 R-PROJ-1：敌弹、Skree 弹与爆炸槽

- 6 个敌弹槽（`$0400` 的槽 6..11 / `Extra` 槽 6..11）、4 爆炸槽（槽 12..15）、4 Skree 槽（`$A0`）、4 Mellow 槽（`$B0`）、Mellow handler 槽（`$E0`）的数量与生命周期固定，不得动态扩容/改变槽顺序。
- `SpawnEnProjectile 07:F870`：检查射手 `data05.bit4`、`expectedStatus & status !=0` 与 bit7 时 `jumpDsplcmnt==0`；从槽 0..5 找首个空槽；写 radius=2、data05|=2、anim/朝向、status=Resting、speedX=[2,-2]（按射主朝向）、speedY=0；`anim_table_index<2` 只落 Resting，否则 Active+`data0A=(EnData0A*2+facing)&7`+放位；`expectedStatus.bit6` 时切射手吐弹动画。调用者失败/无空槽的行为按 asm（不产生半初始化槽）。
- `UpdateAllEnProjectiles 07:F93B`/`UpdateEnProjectile 07:F949`：6 槽循环，Resting/Active/Frozen/Pickup/ExitSub；Active 走 `EnProjectileMovementPtrTable` 串与 `data0A`；与玩家碰撞按 §4.6（伤害/方向/isHit/SFX/无敌帧），弹体越界/撞瓦等删除顺序按 asm。
- SkreeProjectiles（4 槽，dieDelay/y/x/hi）：`UpdateAllSkreeProjectiles 07:FBDD` 的固定速度表 `[$00,$FB,$FB,$FE,$FB,$02,$00,$05]`、延迟递减、越界清零、与 Samus 的无敌/螺丝攻击门、固定 `$50` 伤害（按现有生命 BCD/内部表示换算）与击退，按 asm 行级实现。
- Mellow 槽：按 §4.7 的 Mellow 规则；其随机调用必须使用同一确定性 RNG 流。

## 5. 契约扩展（S3）

在 `data/contract/observation_map.json` 中以 `"since":"s3"` 增加以下 derived 字段（全部 verified；mapping_version 变更需重采旧 22 房间 body 并验证同字节）。字段为**语义编码字符串**，用于完整抓取槽状态而不是仅有“数量”：

- `enemy.slots`：6 个普通敌人槽按 slot 0..5 固定顺序，每槽字段 `status,type,x,y,health,data05,isHit,movementInstrIndex,data0D,specialAttribs`；具体分隔/十六进制大小写由实施计划固定并在 schema 文档中写死（建议 `s0:st=02,t=03,x=2c,y=30,hp=01,d05=70,hit=00,mi=00,d0d=00,sa=00|s1:...`；空槽也输出，以 `st=00` 区分）。`oracle_adapter.capture_addresses` 必须把 `$0400-$04B0` 与 `$6AF4-$6B54` 纳入采集；`eval_field` 与 modern 投影必须用同一编码器（建议共享冻结函数或等价测试）。
- `enemy.projectile_slots`：6 个 EnProjectile 槽固定顺序，字段 `status,type,x,y,data0A,data05`；采集 `$0460-$04C0` 与 `$6B54-$6BB4`。
- `enemy.skree_projectiles`：4 槽固定顺序，字段 `dieDelay,y,x,hi`（`$A0-$AF`）。
- `enemy.mellows`：4 槽固定顺序，字段 `status,y,x,hi,attackState,attackTimer,isHit`（`$B0-$CF`）。
- 既有 `enemy_killed` 事件（data `enemy_type`）作为击杀验收事件；S3 场景需声明 `observe_events` 包含它及相关玩家事件（如 `player_damaged`），不得只比对静态字段掩盖事件缺失。
- 契约工具/比较器必须把新增字段纳入 `capture_addresses`/schema/derived 求值/报告；不得通过放宽 compare 阈值或跳过字段“通过”。

## 6. S3 场景方案（T2）

所有场景：真实输入文件驱动、无 provisions/fixtures、`--kernel modern --runs 3` 3 次输出 sha 唯一；检查点覆盖下列观察点；场景文件命名与 exact frame 由实施计划 Task 在 oracle 上实测固定（必须在计划里给出实际值，不得留 TODO 到实施结束）。场景注册须保持旧 22 个 legacy oracle body 与既有 S1/S2 T2 不回归。

| id（建议） | 目的 | 必须观测 | 必须覆盖的行为 |
|---|---|---|---|
| `s3-enemy-activate-kill` | 进入有敌人的房间，观察生成/激活/移动，用 beam 击杀一只普通敌人 | `enemy.slots`, `player.health`, `player.position_*`, `player.shot` 相关事件/字段, `enemy_killed` | 槽生成、Resting→Active、可见性/ForceSpeed、两次命中→Hurt→Explode→死亡完成（含 chunky/no-chunky 分支之一） |
| `s3-enemy-touch-damage` | 让敌人接触 Samus（或在无螺丝攻击状态受击） | `player.health`, `player.action`, `enemy.slots`, `player_damaged` | 接触方向位、AreaEnemyDamage、无敌帧/击退、Frozen/Pickup/Hurt 不伤人的门控（可按路线只覆盖其中一支并登记） |
| `s3-enemy-death-drop` | 击杀后观察 Pickup 状态/倒计时/移除及 RNG 掉落差异 | `enemy.slots`（含 status5/data0D/animFrame 等编码）, `enemy_killed`, `world.room` | `EnemyCompleteDeath`、1/16 无掉落、导弹/能量配额、Tourian 特例中的可达分支；若路线无法覆盖 T1/S4 奖励，明确 S4 边界 |
| `s3-enemy-projectile` | 让一个敌人发射 EnProjectile 并命中/掠过 Samus | `enemy.slots`, `enemy.projectile_slots`, `player.health`, `player_damaged` | Dragon/Polyp 的 spawning 条件、EnProjectile Movement、碰撞/伤害/删除 |
| `s3-skree-mellow` | 触发 Skree 爆体 4 弹或 Mellow 生成/攻击（路线可达者优先；不可达者登记缺口） | `enemy.skree_projectiles` 或 `enemy.mellows`、`player.health` | SkreeProjectiles 固定速度/伤害；Mellow Resting→Active→Resting/Explode |

**显式覆盖缺口（不得静默）：** 若现有 T1 路线在可接受长度内无法到达 Norfair/Kraid/Ridley/Tourian 的某些 AI 家族，则这些家族以 asm 锚定单元测试验证并在本表登记“T2 缺口 + 原因 + 后继 T1/场景”；S3 出口复核必须检查该清单。不得通过 provisions/传送/夹具伪造覆盖。

## 7. 旧核心差异与 S3 边界

- 旧核心 `crates/game-core/src/enemy/**` 的所有量（血表、动画、速度）只可作为定位线索；新内核数值必须由 ROM 表/asm 再证。
- 旧核心的 `Unported` 项（Tourian L9A27、Ridley Swooper/Multiviola/Polyp 等）在 S3 必须逐一处理：实现或作为 S5 明确边界；不得沿用 `Unported` 静默。
- S3 不实现 S4/S5 的掉落实例奖励/进度/Boss 状态机；但必须保留通用接口与 fail-loud 边界，避免把边界误当“已完成”。
- S2 的所有已通过行为（载房窗、门滚动交错、玩家输入锁、scroll_y 缺口登记）不得回归；S3 碰撞相位插入后要跑 S2 13 个 T2、旧 22 body、`gates/cli.py check`。

## 8. 证据锚与可复跑命令

- `python3 tools/contract/run.py check`（场景/字段 schema）；`python3 gates/cli.py l4`；`python3 gates/cli.py check`。
- 反汇编锚：`refs/m1disasm/SRC/prg7_engine.asm:2499-2519`（主循环）、`:10060`（CollisionDetection）、`:10662`（UpdateAllEnemies）、`:11878`（UpdateAllEnProjectiles）、`:12113`（UpdateAllEnemyExplosions）、`:12179`（UpdateAllPipeBugHoles）、`:12339`（UpdateAllSkreeProjectiles）、`:12447`（UpdateAllMellows）；`refs/m1disasm/SRC/enemies/*.asm`。
- 表/结构锚：`refs/m1disasm/SRC/constants_ram.asm:85-165`（En/EnExtra/EnExplosion/EnExplosionExtra）、`:972-976`（$0400 池）、`:1294-1298`（$6AF4 池）、`:737-745`（Skree/Mellow 池）；`docs/spec/enemy-ai-tables.md`、`enemy-spawn-tables.md`、`dispatch-tables.md`。
- 任何新增数值表/状态编码都必须在实施计划 Task 中附上可复现读取/校验命令（脚本或 hexdump）与 A 级证据；不得只引用旧核心实现。

## 9. 工作包（S3 实施计划将展开为 Task）

1. **Domain/data 骨架**：语义类型、ROM 敌人数据表读取与房间对象解析、6+6+4+4+4 槽模型、确定性 RNG 接口、S3 契约编码器/采集地址扩展。
2. **公共框架**：七态、槽循环、可见性、30FPS、激活/ForceSpeed/阈值、动画/移动/失败处理器、AI 分派与三语义入口；对应单测与框架 T2。
3. **普通 AI 家族 A**（Brinstar/Kraid/Norfair 基础：Sidehopper/Dessgeega/Waver/Ripper/Crawler/Rio/PipeBug/Squeept 等）。
4. **普通 AI 家族 B**（Norfair/Ridley/Tourian 特例：Swooper/Geruta、Multiviola、Dragon、Polyp、Metroid、Rinka、Tourian L9A27、Mellow/Memu）。
5. **敌弹/爆炸/Skree/Mellow 池与碰撞积分**：EnProjectile spawn/update、Skree projectile、explosion slot、Mellow 更新、玩家弹×敌人、敌×Samus、敌弹×Samus、门/炸弹/无敌帧、死亡完成/掉落。
6. **Sim 相位与事件/呈现边界接入**：按 R-TICK-1 接入，保持 S2 输入锁/载房窗，`ContractSnapshot` 投影新字段，事件 `enemy_killed` 与 `player_damaged` 对齐。
7. **场景/契约/读数**：新增 S3 T2 场景、旧 22/S1/S2 回归、`gates/cli.py check`、出口复核与退役账本更新。

## 10. 参考与待验证项（实施前必须消除）

- `L9A27` 的准确行为（anim/noMove 与 30 伤害的 `L968B`/Varia 条件）需从 Tourian asm/运行时再证。
- Rinka spawner、EndTimer、RidleyFireball、Kraid/Ridley/MotherBrain 具体入口需 S5 规格处理；S3 只能保留接口/边界，不能误报完成。
- `Mellow/Memu` 与 `SkreeProjectile` 的旧核心无等价实现，需以 `prg7_engine.asm` 为主证据补齐；池地址/字段偏移见 §8。
- 场景路线可达性（Norfair/Tourian 长路线）与 S3 T2 输入文件在实施计划 Task 中实测后回填；不得把未实测的 frame/field 值写成“已验证”。
