# 阶段 2 切片 S3 敌人与投射物 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 S1/S2 新内核之上实现阶段 2 S3 的敌人、生成器、敌弹、Mellow/Skree/爆炸/PipeBugHole 与碰撞/受伤/死亡完成，并以 FCEUX oracle 差分验证。

**Architecture:** `game-domain` 只放纯语义枚举/事件；`game-data` 以零依赖只读 API 提供每区 AI 路由与现有敌人表；`game-rules-nes::enemies` 持有 6 敌/6 敌弹/4 爆炸/4 Skree/4 Mellow/4 PipeBugHole 语义状态并按原版相位更新；`game-rules-nes::collision` 统一做碰撞仲裁；`game-shell-pc` 的 modern observer 投影六项派生契约字段。旧 `game-core` 仅作线索，不得被新内核依赖或复制。

**Tech Stack:** Rust（workspace；`game-domain` 零依赖、`game-data` 零依赖、`game-rules-nes` 依赖 `game-domain`/`game-data`）；Python 3 契约工具（`tools/contract`）；FCEUX 2.2.3 oracle。

**Spec:** `docs/spec/stage3-slice3-enemies-projectiles.md`（修订稿；必须先由其独立 verifier pass）。

**Global Constraints:**
- 不修改 `crates/game-core/**`、`gates/**`、比较器阈值/白名单、既有契约字段语义与既有 25 个场景；S3 新场景无 provisions/fixtures。
- strict 目录（`game-domain/src`、`game-rules-nes/src`、`game-render/src`）禁 NES 标识符/地址字面量/env hook；ROM/机器字节仅在 `game-data`、shell/contract 边界。
- 每 Task 独立分支、TDD（先失败测试）、门禁、独立 verifier pass 后 ff-only 合并 master；不使用 `git stash`/裸 amend；提交用文件级 pathspec。
- 基线只升不降；`gates/cli.py check` FAIL=0；旧 22 oracle body 与 S1/S2 13 个 T2 不回归；S3 T2 不触碰 Pickup 槽奖励（Pickup 只做状态计时/移除）。
- Boss（Kraid/Ridley/MotherBrain/Zebetite/Rinka spawner/EndTimer）在 S3 走 fail-loud 边界，不静默当普通敌人；S4 拾取奖励/进度与 S5 Boss 不混入本切片。

**Review Focus:**
- 相位顺序与“碰撞只写标志、下帧 React”的分离；空槽/可见性双返回/30FPS 门不改变 React/AI；`enemy_killed` 只表示进入 Explode。
- 空槽残留编码（`$0400` En 本体不清零、Extra 清零）与六字段跨 Python/Rust 编码一致；derived 字段采集地址完整。
- 所有敌人行为证据指向 asm/规格；未覆盖的 T2 行为显式登记，不把单测覆盖写成 T2 已覆盖。

## File Structure

**Create**
- `crates/game-domain/src/enemy.rs` — `EnemyStatus` 与纯语义敌人事件/辅助类型
- `crates/game-data/src/enemy/routing.rs` — `EnemyAi` 枚举与 `enemy_ai(area, enemy_type)` 五区路由表
- `crates/game-rules-nes/src/enemies/{mod.rs,state.rs,spawn.rs,common.rs,visibility.rs,movement.rs,animation.rs,ai.rs,projectile.rs,skree.rs,mellow.rs,explosions.rs,pipe_bug_holes.rs}`
- `crates/game-rules-nes/src/collision.rs`
- `docs/findings/stage3-slice3-enemies-projectiles.md`
- `docs/superpowers/plans/2026-12-19-stage3-slice3-enemies-projectiles.md`（本文件）
- `cases/s3-enemy-activate-kill.txt`、`cases/s3-enemy-touch-damage.txt`、`cases/s3-enemy-death-drop.txt`、`cases/s3-skree-mellow.txt`

**Modify**
- `crates/game-domain/src/{lib.rs,event.rs}`
- `crates/game-data/src/enemy/mod.rs`（module 导出）
- `crates/game-rules-nes/src/{lib.rs,room.rs,sim.rs,weapons.rs,player.rs}`（相位/接口/事件）
- `crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs}`（S3 derived 字段、`enemy_killed`）
- `data/contract/{observation_map.json,scenarios.json}`
- `tools/contract/{oracle_adapter.py,schema.py}` 与 `tools/tests/test_contract_*.py`
- `docs/spec/{presentation-contract.md,stage3-slice3-enemies-projectiles.md}`（编码/状态/证据）
- `docs/design/{legacy-retirement-ledger.md,modern-rewrite-development-plan.md}`（仅收口 Task 更新）
- `docs/bug-ledger.md`（Tourian 掉落重试原版 bug 登记）

---

### Task 1: Domain 状态/事件与 game-data AI 路由表

**Files:** 上述 `enemy.rs`、`routing.rs`；测试同文件；`event.rs`/`lib.rs`/`enemy/mod.rs` 导出。

**Task 1 接口:**
- `pub enum EnemyStatus { NoEnemy, Resting, Active, Explode, Frozen, Pickup, Hurt }`，`from_code(u8)->Option<Self>`/`code(self)->u8`。
- `GameEvent::EnemyKilled { enemy_type: u8 }`（`GameEvent` 测试从 8 更新为 9）。
- `pub enum EnemyAi { SidehopperFloor, SidehopperCeiling, Waver, RipperI, RipperII, Skree, Crawler, Rio, PipeBug, Squeept, Swooper00, Swooper01, Multiviola, Dragon, Polyp, Metroid, Rinka, TourianSpecial, Kraid, KraidLint, KraidNail, Ridley, RidleyFireball, Remove, Rts95Cb, NullPointer }`；`pub fn enemy_ai(area: u8, enemy_type: u8) -> Result<EnemyAi, EnemyAiError>`（`area & 0x0F` 按 `InArea` 区序 0=Br/1=No/2=Kr/3=To/4=Ri；`enemy_type` 取低 6 位；低位≥16 或区号>4 返回 `EnemyAiError`，不 panic；`EnemyAiError { InvalidArea(u8), InvalidType(u8) }`）。
- 表值锚：Brinstar [SidehopperFloor,SidehopperCeiling,Waver,RipperI,Skree,Crawler,Rio,PipeBug,Kraid,KraidLint,KraidNail,NullPointer×5]；Norfair [Swooper00,Swooper01,RipperII,Remove,Remove,Remove,Crawler,PipeBug,Remove,Remove,Remove,Squeept,Multiviola,Dragon,Polyp,Remove]；Tourian [Metroid,Metroid,TourianSpecial,Remove,Rinka,Remove,Remove,Remove,Remove,Remove,Remove,Remove,Remove,Remove,Remove,Remove]；Kraid [SidehopperFloor,SidehopperCeiling,Rts95Cb,RipperI,Skree,Crawler,Rts95Cb,PipeBug,Kraid,KraidLint,KraidNail,Rts95Cb×5]；Ridley [Swooper00,Swooper01,SidehopperFloor,SidehopperCeiling,Remove,Remove,Crawler,PipeBug,Remove,Ridley,RidleyFireball,Remove,Multiviola,Remove,Polyp,Remove]。

**Task 1 步骤:**
- [ ] 从 master 创建 `wp3-task1-domain-routing` 分支；先写 `event.rs`/`enemy.rs`/`routing.rs` 失败测试（9 事件、七态往返、五区 16 项表与 `NullPointer`/`Rts95Cb`/`Remove` 区分、etype bit7/6 屏蔽）。
- [ ] 实现枚举与导出；在 `routing.rs` 顶部以 asm 引用（`prg{1..5}_*.asm` choose-enemy-AI 表）注明 A 级证据，不读旧 core。
- [ ] `cargo test -p game-domain -p game-data`；`python3 gates/cli.py check`；独立代理 `v-stage3-task1` 只读复核 pass。
- [ ] 提交（`feat(domain,data): 阶段2 S3 Task1 敌人状态与五区AI路由`），ff-only 合并 master，删除分支。

### Task 2: 房间对象解析、敌人池与公共七态框架

**Files:** `game-rules-nes/src/room.rs`（新增 `RoomEnemyRecord`/`RoomPipeBugHoleRecord` 与 type1/type7 解析，type1 3 字节、type7 3 字节）、`sim/room` 的 room-load 入口（仅准备 hook，不接 Sim 相位仍需本 Task 自测）、`enemies/state.rs`、`spawn.rs`、`common.rs`、`visibility.rs`、`movement.rs`、`animation.rs`、`ai.rs`、`enemies/mod.rs`、`game-rules-nes/src/lib.rs`。

**Task 2 接口:**
- `EnemySlot` 保存规格 §3.1 全部语义字段（含 `movement_instruction` 与 `chunky_explosion_timer`/`speed_subpixel_y` 的 union 显式字段）；`EnemyProjectileSlot` 6 槽语义字段；`EnemyExplosionSlot` 4、`SkreeProjectileSlot` 4、`MellowSlot` 4+MellowHandler、`PipeBugHoleSlot` 4。
- `RngState { n1: u8, n2: u8 }`（初值 0x11/0xFF，`step()` +0x19/+0x5F）；`EnemyPool::new/clear_for_room/load_room_enemies/spawn_pipe_bug_hole/update_frame`.
- `EnemyFrameContext<'a> { area, room, player, frame_count, rng, scroll_dir, scroll_x/y, ... }`；`EnemyPool::update_frame` 按槽 5→0 执行：status 0 不查可见；1/2 查可见并双返回；bit6 公式 `((slot_id ^ frame_count)&1)<<6` 保留 bit7/低6；PreAI 快照；七态分派；公共三入口/Decide（Resting→noMove、Explode→noMoveNoAnim、其余→full）。
- `enemy_ai` 的 `EnemyAiError`（非法区号/etype）与 `EnemyAi` 未实现分支统一映射为 `EnemyRunError`（不 panic/不静默）；Boss/S5 边界 `Unsupported`；`NullPointer` fail-loud。
- `ai.rs` 仅实现 Remove/Rts95Cb 边界；其余返回 `Err(AiMissing)`，由 Task3/5 填充。

**Task 2 步骤:**
- [x] 先写失败测试：room24 3 条 type1（槽 0/2/3，槽 0 tough）、room19 2 条、room9 起始 2 条 Crawler（槽4/5）记录；空槽残留清 Extra 不清 En；bit6 派生公式含 slot0/1/5 与 FrameCount 奇偶；不可见双返回不调用 AI/React 也不改 bit6；Resting/Active 30FPS 仍经 Active_BranchB；`status>=7` 走 Remove；移动/动画/阈值基础用例。
- [x] 实现 `state.rs` 与 `spawn.rs`（`IsSlotTaken`: status!=0 && data05.bit1!=0 跳过；`b2` 坐标 `(hi|8)`/`(lo<<4|C)`；`data05` 低 7 位保留、bit7 从 facing 表旋入；tough `(health<<1)`；miniboss 门禁 `KraidStatueStatus==0` 才载入且置 `KraidRidleyPresent`；`health/data0D/delay` 初值表）。
- [x] 实现公共状态机/可见性/移动/动画/ForceSpeed/距离阈值/熔岩删除；`clear_for_room` 映射 DestroyEnemies 的 Extra 256B+页清、保留 En 本体残留。
- [x] `cargo test -p game-rules-nes`、`python3 gates/cli.py check`、独立 `v-stage3-task2` pass；提交并合并 master。

### Task 3: 基础敌人行为（Sidehopper/Waver/Ripper/Skree/Crawler/Rio/PipeBug/Squeept）

**Files:** `enemies/ai.rs` 与 `enemies/{movement,animation,common}.rs`；测试随实现同文件。

**Interfaces / 规则:** 实现 `SidehopperFloor/Ceiling`（含 Dessgeega 区域变体）、`Waver`、`RipperI`、`RipperII`、`Skree`（近距激活/坠落/落地 delay $3A/爆体 4 弹调用 `spawn_skree_burst`）、`Crawler`（ShouldCrawlerMove 6/8 帧、朝向 data0A&3、岩浆/边界折返）、`Rio`（accelY=-128、对齐停重力、Resting/Explode 动画）、`PipeBug`（加速上升/水平速度表/越界自删）、`Squeept`（速度表、accelY=$40、跳落动画、y≥E8 回 Resting）。每个分支以 asm/旧 spec 行号锚定；禁止依赖旧 core。

**Task 3 步骤:**
- [x] 为每个家族写失败测试（激活/移动/动画/边界/延迟数值来自 asm 表；Skree 爆体槽位置与速度；Crawler 折返；PipeBug 边界删除；Squeept 速度表）。
- [x] 实现分支并接入 `ai.rs` dispatch；Runner 遇到未实现分支返回 `Err`；`TourianSpecial` 等 Task5 家族暂 `AiMissing`。
- [x] `cargo test -p game-rules-nes`、门禁、独立 `v-stage3-task3` 复核；提交并合并 master。

### Task 4: 辅助池（EnProjectile/Skree/Mellow/爆炸/PipeBugHole）

**Files:** `enemies/projectile.rs`、`skree.rs`、`mellow.rs`、`explosions.rs`、`pipe_bug_holes.rs`；`enemies/mod.rs`/`state.rs` 接口补充。

**Task 4 接口:**
- `EnemyPool::spawn_en_projectile(shooter_slot: u8, expected_status: u8, movement_id: u8, anim_table_index: u8) -> bool`（按 §4.8 检查 data05.bit4/expected_status/bit7 jumpDsplcmnt；敌弹数组相对槽 0..5/绝对 En 槽 6..11 首个空；radius2、data05|=2、speedX ±2、Resting/Active、统一位置设定；bit6 吐弹动画）。
- `spawn_skree_burst(x,y,...)`（4 槽，固定速度表 `[00,FB,FB,FE,FB,02,00,05]`；Task3 Skree 调用）。
- `update_enemy_projectiles`（6 槽 Resting/Active/Frozen/Pickup/ExitSub；移动串/data0A；越界删除）、`update_skree_projectiles`（4 槽；内含 Samus 碰撞：无敌/螺丝门、`HealthChange=$50` 5 点、击退）、`update_mellows`（handler 槽 `$04F0`+4 槽 Resting/Active/Explode、AttackSamus/CheckIfSamusInRange/FlapAround 与 RNG）、`update_enemy_explosions`（4 个 8 字节子槽 `$04C0-$04DF` delay/quantity/速度 apply/RemoveEnemy）、`update_pipe_bug_holes`（4 槽重生；目标槽 `type==$FF` 时递减 delay，`type!=$FF` 时清槽 `type=$FF, delay=1`、RemoveEnemy；dist 门、type/health/radius/朝向初始化）。
- `Mellow`/`Skree` 与 Samus 的碰撞/伤害使用 `player.apply_damage(amount_bcd, DamageSource)`，按范围伤害表取 BCD；不读旧 core。

**Task 4 步骤:**
- [x] 失败测试覆盖：SpawnEnProjectile 所有门与槽满/位置；EnProjectile 移动与删除；Skree 速度/延迟/命中/螺丝门；Mellow 状态与上下反弹/80 帧回 Resting；爆炸槽 quantity/delay/速度/移除；PipeBugHole 延迟/重生/强变体/$FF 空槽。
- [x] 实现并接回 EnemyPool；`cargo test -p game-rules-nes`、门禁、`v-stage3-task4` pass；提交并合并 master。

### Task 5: 扩展敌人行为（Swooper/Geruta/Holtz、Multiviola、Dragon、Polyp、Metroid、Rinka、Tourian 特例）

**Files:** `enemies/ai.rs`、`enemies/{swooper,multiviola,dragon,polyp,metroid,rinka}.rs`；`state.rs`（Metroid latch/EndTimer 等语义字段）；必要时 `game-data` 只读表访问器。

**Interfaces / 规则:** `Swooper00/01`（类型切换/扑落/加速/动画）、`Multiviola`、`Dragon`（Resting y=$E8、每 32 帧 75% 条件调用 `spawn_en_projectile`）、`Polyp`（Norfair/Ridley 两变体、槽奇偶/FrameCount 节流）、`Metroid`（红/绿：EndTimer+1==FF 自删、MaxSpeed 2/4、health FF 无敌/冻结 health=5、吸附与每帧 latch 加 1/4 点、5 次炸弹命中脱附反向速度、冻结/导弹特殊规则）、`Rinka`（Active 且 PreAI=Resting 首帧定速/归一化/30fps/越界自删/anim beat8）、`TourianSpecial`（`lda #1;jmp noMove` 的 noMove 入口语义，不能写成 anim1）、Boss 类型 fail-loud、Mellow 已在 Task4。每个家族 asm 单测；Tourian `KraidLint/Nail`/RidleyFireball/Rinka spawner 只保留 S5 边界。

**Task 5 步骤:**
- [x] 写失败测试（RNG 消费顺序、Tourian Metroid 冻结/炸弹脱附、Dragon/Polyp spawn、Swooper/Multiviola、Rinka 归一化、L9A27 noMove 路径）。
- [x] 实现并接入 dispatch；确认非 Boss 表项无 `AiMissing`（加枚举全表测试）；Boss 表项返回显式 S5 边界。
- [x] `cargo test -p game-rules-nes`、门禁、`v-stage3-task5` pass；提交并合并 master。

### Task 6: 碰撞、React、冻结/受伤、死亡完成与掉落槽

**Files:** `crates/game-rules-nes/src/collision.rs`；`enemies/{common.rs,state.rs,ai.rs}` 增 React/死亡接口；`weapons.rs` 仅使用现有 `mark_enemy_hit` 接口；`player.rs` 不改变既有规则（复用 `apply_damage`）；`docs/bug-ledger.md` 增 Tourian 掉落重试 bug。

**Task 6 接口:**
- `pub fn resolve_collisions(ctx, &mut EnemyPool, &mut WeaponSystem, &DoorSystem, &mut Player, &mut Vec<GameEvent>)`：Mellow 与玩家/玩家弹、门/玩家（CollisionDetectionDoor 路径）、6 敌槽 5→0 与玩家弹/敌接触、敌弹×玩家（已死跳过/螺丝直接返回不写 `$80`/非螺丝 AreaEnemyDamage）、炸弹/无敌帧；Skree 仍由 `update_skree_projectiles` 内处理，不在此重复。命中按帧首快照累积、末尾一次结算（同帧多源伤害一次、炸弹取消待扣血并走击退）。
- React 在 common::update_slot 的 Resting/Active/Frozen 开头内联执行（`common::react_to_player_projectile`）；`EnemyReactToSamusProjectile` 全部武器/冻结/伤害分支；`ExplodeEnemy`（含 regular-beam SkipChunky 后仍写 death anim/chunkyExplosionTimer/4 爆炸槽）；`EnemyCompleteDeath`（Tourian type2/4 直接移除、小 Boss LDD75、掉落入 Pickup、data0D=$60、RNG 1/16、配额、L968B bit0==1 大能量、Tourian 重试循环有界并在 BUG-094 登记）；`UpdateEnemy_Pickup` 仅倒计时/移除/保留 isHit，不做接触奖励（S4）。
- `enemy_killed`: 在该帧 status 非 3→3（进入 Explode）时产生内部事件并映射 `GameEvent::EnemyKilled { enemy_type }`；不把 CompleteDeath 当该事件。
- 明确不实现 `isHit&$24` 接触奖励；S3 T2 路线必须避免触碰 Pickup。

**Task 6 步骤:**
- [x] 先写失败单测：碰撞只写 weaponAction/isHit 且不立即 React；下一帧 Resting/Active/Frozen 才 React；冰/导弹/波/普通/螺丝差异；Hurt 0x0A/0x03 恢复；冻结 0x40 每8帧减/闪烁/恢复 status 与 delay；Explode/regular-beam SkipChunky 字段与爆炸槽；Wave/Missile→Explode 路径与 `enemy_killed`（非3→3）事件映射（单测覆盖 T2 缺口）；CompleteDeath 掉落 RNG/配额/大能量/Tourian 循环（用有界测试/守卫验证 bug 行为不被修复）；Pickup 倒计时移除且无奖励。
- [x] 实现并在 `sim` 接入前用纯状态单测；Frozen 分支经 React 变为 Explode 时，按 asm 统一动画延迟来源（状态值为 3；当前 Task2 stub 不可达路径注释已标注）；`cargo test -p game-rules-nes`；门禁；`v-stage3-task6` pass；提交并合并 master（48340f9d + verifier 修复 48684616，`v-stage3-task6` 第二轮复核 pass）。

### Task 7: Sim 主循环相位、RNG 与房间加载接入

**Files:** `crates/game-rules-nes/src/sim.rs`、`enemies/mod.rs`、`room.rs`、`weapons.rs`（必要时只需先取玩家弹/命中接口，不改行为）、`game-domain/event` 映射；测试。

**Interfaces / 相位:**
- Sim 新增 `enemies: EnemyPool`、`rng: RngState`；`Sim::tick` 正常路径按 §4.1：① UpdateAllEnemies → ② weapons.update_projectiles → ③ player tick → ⑤ elevators（S2 既有）→ ⑦ explosions → ⑧ mellows → ⑨ enemy projectiles → ⑩ skree projectiles（内含碰撞）→ ⑪/⑫ 门进入/doors（既有 S2 顺序）→ ⑬ tile blasts（既有 destroy 应用）→ ⑭ `resolve_collisions` → ⑮ HUD 语义（既有）→ ⑯ pipe_bug_holes → ⑰ missile toggle（既有）→ ⑱/⑲ S4/S5 no-op 边界 → 事件/scroll/load 收尾。S2 载房窗冻结/输入锁/滚动交错语义不变；窗口冻结期间不推进敌人/RNG。
- 进房（`finish_room_load`/房间切换同相位）调用 `enemy_pool.clear_for_room()` 与 `load_room_records(enemies, pipe_bug_holes, ...)`（按新加载记录重载；`load_room_enemies`/`load_pipe_bug_holes` 保留）；`$0400` 本体残留保留，Pickup 配额保留并在门入场/开局初始化。
- RNG 每帧按原版相位步进一次；与敌人 AI/掉落共享同一 `RngState`；测试锁定初值，候选探针帧（f1231 RandomNumber1&7=6）待 Task 9 oracle 复测后回引证据。
- `Sim` 访问器供 contract：`enemy_slots`/`enemy_projectile_slots`/`enemy_explosions`/`enemy_skree_projectiles`/`enemy_mellows`/`enemy_pipe_bug_holes`；`Sim::tick` 产生 `GameEvent::EnemyKilled`/现有 `PlayerDamaged` 等。

**Task 7 步骤:**
- [x] 失败测试：初始房在正确 frame 生成 Crawler/Skree；room load 清槽且清 En 残留规则；相位单测（敌人在武器前更新、碰撞在门/玩家之后、Skree 内碰撞、冻结窗不推进）；RNG 帧序列；事件映射 `enemy_killed`。
- [x] 接入 Sim；保持 S2 13 T2/旧 22 body 的现有读数（在 Task9 场景前先跑已有 S1/S2 回归）。
- [x] `cargo test` 全 workspace；`python3 gates/cli.py check`；`v-stage3-task7` pass；提交并合并 master（658b7909 + verifier 修复 96cb9273/17b3abd7，`v-stage3-task7` 第三轮复核 pass）。

### Task 8: 契约六字段、采集地址、modern observer 与 mapping 重采

**Files:** `data/contract/observation_map.json`（6 个 `since:"s3"` derived 字段 + `oracle.addresses` raw 地址段）、`tools/contract/{oracle_adapter.py,schema.py}`、`tools/tests/test_contract_*.py`、`crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs}`、`docs/spec/presentation-contract.md`、`docs/spec/stage3-slice3-enemies-projectiles.md`（如需补编码冻结说明）。

**编码冻结（必须写入 schema 文档与双端测试）：** 槽间 `|`、槽内字段十进制字节 `,`（0..255，无前导零/前缀）；空槽编码残留；`enemy.slots` 6 槽 32 字段顺序：
`status,type,x,y,hi,health,data05,data0a,movement_index,union_06,delay,data0d,prev_status,weapon_action,special_attributes,is_hit,anim_frame,anim_index,anim_delay,reset_anim_index,radius_x,radius_y,speed_x,speed_y,speed_subpixel_x,subpixel_y,subpixel_x,accel_y,accel_x,jump_displacement,data1f,spare1c`。
`enemy.projectile_slots` 6 槽复用同 32 字段；`enemy.explosions` 4 槽 13 字段 `status,y,x,data05,delay,quantity,radius_y,radius_x,anim_frame,anim_delay,reset_anim_index,anim_index,hi`；`enemy.skree_projectiles` 4 槽 `die_delay,y,x,hi`；`enemy.mellows` 4 槽 `status,y,x,hi,attack_state,attack_timer,is_hit`；`enemy.pipe_bug_holes` 4 槽 `status,enemy_slot,y,x,hi`。
采集地址：`enemy.slots` `$0400-$045F`+`$6AF4-$6B53`；projectile `$0460-$04BF`+`$6B54-$6BB3`；explosions `$04C0-$04DF`+`$6BB4-$6BD3`；skree `$00A0-$00AF`；mellows `$00B0-$00CF`；pipebug `$0728-$0747`。

**Task 8 接口:**
- `eval_field` 支持 6 derived 编码；`capture_addresses` 展开 derived 的 `addresses` 范围（schema 校验起止/顺序）；`compute_mapping_version` 因新增字段更新；旧 22 body 逐字节同、25 个既有场景重采 header 更新。
- `modern.rs` `supported_field` 增 6 字段、`supported_event` 增 `enemy_killed`；`state_json` 输出同一编码字符串；Rust/Python 用同一组字面量向量单测（含空槽残留、满槽、非零字段）。
- `enemy_killed` 语义保持“非3→3”；modern observer 从 Sim 事件映射；`observation_map` 不改变既有 detector 语义与旧场景事件序列。

**Task 8 步骤:**
- [x] 先失败测试：schema 缺 addresses/字段错顺序/类型错误必须失败；Python 编码向量；Rust 编码向量与 Python 相等；`capture_addresses` 包含六组地址；modern 拒绝未知字段的既有测试更新为新字段支持。（新增 Python 测试 7 个、Rust 测试 3 个，先红后绿；`pytest tools/tests/test_contract_*.py` 127 passed，`cargo test --workspace` 1967 passed/1 ignored）
- [x] 改 `observation_map` + adapter/schema + modern/shell；更新 `presentation-contract.md` 编码和字段含义；重采既有场景并验证旧 22 body 同、13 个 T2 读数不变。（6 个 derived 字段 + 既有 8 个 derived 字段补 `oracle.addresses`；`schema.parse_address_range` 与地址段升序/非重叠校验；`capture_addresses` 展开六组地址；mapping_version `3ee8eec6…`→`d31c9fea…`；25 个既有场景 oracle 重采后 body 逐字节同、仅 header 变；S1/S2 13 T2 `--kernel modern --runs 3` 13/13 pass(match)）
- [x] `python3 tools/contract/run.py check`；`python3 gates/cli.py check`；`v-stage3-task8` pass；提交并合并 master。（独立复核 pass（只读复核 + 命令复跑）：`run.py check` 32 字段/15 事件/25 场景/mapping_version `d31c9fea…`；`gates check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；25/25 既有场景 oracle body 逐字节同；实现提交 `a8684482` 已 ff-only 合并 master。）

### Task 9: S3 T2 场景、实测证据与缺口登记

**Files:** `cases/s3-enemy-activate-kill.txt`、`cases/s3-enemy-touch-damage.txt`、`cases/s3-enemy-death-drop.txt`、`cases/s3-skree-mellow.txt`；`data/contract/scenarios.json`；`docs/findings/stage3-slice3-enemies-projectiles.md`；oracle 证据目录（`analysis/contract/...` 按仓库约定，不提交原始大文件时保留复跑命令与摘录）。

**场景（候选探针路线；以下帧/数值均为临时 FCEUX 探针观察，非仓库证据/非验收值，Task 9 必须在 FCEUX oracle 上重新实测并登记命令/证据后固定）：**
- `s3-enemy-activate-kill`：候选 frames 1260；`press 310 start; press 350 start; hold 802-1199 right; press 1202 b; press 1232 b`；候选检查点 900/1200/1203/1213/1233/1260；候选预期 room19 slot1 type5：health 2→1(f1203 Hurt)→2正常(f1213)→0/NoEnemy(f1233)；无 `enemy_killed`（regular beam SkipChunky），不触发 Pickup。Task 9 以 oracle 最终值替换。
- `s3-enemy-death-drop`：候选 frames 1300；`press 310 start; press 350 start; hold 802-1199 right; press 1202 b; press 1230 b`；候选检查点 900/1200/1203/1213/1231/1300；候选预期 f1231 slot1 status=5 Pickup、animFrame=129、type=0；player health 768 不变（不得触碰 Pickup 槽）；如 oracle 显示奖励/接触，则改路线或登记为不可用，不留假覆盖。
- `s3-enemy-touch-damage`：沿用 `s2-s2-door` 输入逐帧实测接触伤害（room24 只有 3 个 Crawler：槽0/2/3，槽0 tough）；Task 9 必须先在 FCEUX oracle 上确定第一次接触的准确帧与 health 检查点后定稿，不得沿用未登记的 `f1728 768→544` 探针值；确保路线不触碰 Pickup。
- `s3-skree-mellow`：候选 frames 1100；`press 310 start; press 350 start; hold 802-999 right`；候选检查点 1000/1006/1040/1080/1086/1090；候选预期 room20 Skree 落下（hp 768→544）、f1080 `enemy.skree_projectiles` 4 槽 dieDelay=9（位置 196/157,191/160,191/164,196/167）、f1086 hp 544→368、f1089 dieDelay=0；覆盖 Skree/爆炸槽，不覆盖 Mellow。Task 9 以 oracle 最终值替换。
- 所有场景 observe fields 至少含六个 S3 字段 + `player.health/position_x/position_y/action` + `world.area/world.room`（有事件的路线上加 `player_damaged`）；无 provisions/fixtures；`--kernel modern --runs 3` 3 次 sha 唯一；旧 22 body/13 既有 T2 不回归。
- **T2 缺口登记**：`s3-enemy-projectile`（EnProjectile：Dragon/Polyp 不在可达早期房间，T1 any% 只到 area 0/15；单测覆盖 EnProjectile 全链）、Mellow/Memu（未见可达房间）、PipeBugHole（Task 4 单测覆盖，T2 缺口：当前 4 条 S3 T2 路线均未经过 kind7 房间对象，后继寻找可达房间或 T1 场景）、Ridley/Norfair/Tourian 其他敌人行为、Rinka spawner/Boss 属 S5，逐条写 findings 缺口表；“单测覆盖、T2 缺口”不得写为已覆盖。`Wave/Missile→Explode/enemy_killed`（可达路线缺 Wave/Missile，regular beam 走 SkipChunky 不经 Explode）：T2 缺口 + Task 4/6 的 Explode 路径与 `GameEvent::EnemyKilled` 单测/契约测试覆盖，不得写成已由 T2 覆盖。Tourian 掉落重试 bug 记录 `docs/bug-ledger.md`（若尚未登记）。

**Task 9 步骤:**
- [x] 先创建四个 case 与 scenarios 条目，用 `tools/contract/run.py` 抓 oracle 与 modern（3 runs）；核对精确检查点/事件/字段；任何与上列候选探针值不符时以 oracle 重测并更新 finding、不静默改阈值。（4 个 case/scenarios 已建，check 通过 32 字段/15 事件/29 场景；oracle 实测 f1231 Pickup、f1006/f1086 伤害、f1719/f1769 伤害，修正检查点：activate 1202/1203/1213/1232/1233、death 1203/1213/1230/1231/1240、touch 1718/1719/1768/1769、skree 1005/1086/1088/1089；报告 `analysis/contract/...`。）
- [x] 跑现有 S1/S2 13 T2、旧 22 房间 body（`run.py` 复采/比对脚本）、`python3 gates/cli.py l4`、`gates/cli.py check`；记录命令与日志路径。（13 T2 `--kernel modern --runs 3 --skip-oracle` 全部 pass(match)，日志 `/tmp/task9-t2-13.log`；25/25 既有 oracle body 与 Task8 备份逐字节相同；`l4` PASS（FCEUX 判定腿 172 格可跑）；`gates check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`pytest tools/tests/test_contract_*.py` 127 passed；`cargo test --workspace` 1969 passed/0 failed/1 ignored。）
- [x] 写 findings（场景矩阵、输入、检查点、字段覆盖、实测值、缺口、旧 core 差异、证据指针）；`v-stage3-task9` pass；提交并合并 master。（`docs/findings/stage3-slice3-enemies-projectiles.md` 已写：activate-kill/skree-mellow pass(match)；death-drop RNG 主循环等待相位与 touch 门装载窗 1 tick 偏移按新验收范式登记为已知时序偏差，不宣称 4/4 pass；`BUG-095` 已登记并回填 `sim.rs`；测试断言更新 29 场景并补 S3 manifest 检查。独立只读复核 `v-stage3-task9` verdict=pass（抽检；复核代码/证据/门禁/4 个 modern 场景与 findings 一致，无阻断）；实施提交 `d8f4c227`，已 ff-only 合并 master `56d5997b..d8f4c227`。）

### Task 10: S3 出口复核与收口

**Files:** `docs/findings/stage3-slice3-enemies-projectiles.md`（§ 出口复核记录）、`docs/spec/stage3-slice3-enemies-projectiles.md` 状态行、`docs/design/{legacy-retirement-ledger.md,modern-rewrite-development-plan.md}`、计划勾选；必要时 `docs/spec/presentation-contract.md`。

**Task 10 步骤:**
- [x] 汇总 S3 全部 Task 提交与读数：`cargo test` workspace、`python3 gates/cli.py check`、`python3 gates/cli.py l4`、`python3 gates/cli.py all`（如适用）、旧 22 body、S1/S2 13 T2、新 S3 T2 3 次 sha；核对无旧 core 依赖、无未实现非 Boss 分支、无未登记缺口。（草稿见 `docs/findings/stage3-slice3-enemies-projectiles.md` §S3 出口复核与 `docs/design/legacy-retirement-ledger.md` §12；读数：workspace 1969 passed/0 failed/1 ignored、13 T2 pass(match)、25/25 oracle body 同、pytest 127 passed、run.py check 32 字段/15 事件/29 场景、gates check PASS=26/TOLERATED=1、l4 PASS 172 格；S3 T2 如实记 2 pass + 2 已登记时序偏差；新内核无 game-core 依赖，Boss 路由 fail-loud `Unsupported`，非 Boss 全部有实现/显式语义。）
- [x] 独立出口 verifier `v-stage3-exit` 只读证伪复核；记录 verdict/findings/限制；pass 后更新规格状态、findings/设计账本/计划勾选，提交 `docs(stage2): 记录 S3 出口复核 pass 并收口`。（`v-stage3-exit` 抽检 verdict=pass，无阻断；N1–N5 文档更正已在收口提交处理；findings 已记录出口复核与限制。）
- [x] ff-only 合并 master；删除本切片分支/worktree；向用户汇报 S3 结果与剩余 S4–S6/T1 终局边界，不宣称阶段2整体出口达成。（本收口提交后 ff-only 合并 master 并清理已合并的 `wp3-task*` 分支；汇报见出场消息。）

---

## Self-Review

- **Spec coverage:** 规格 §4.1–§4.8 → Task2/3/4/5/6/7；§5 六字段 → Task8；§6 场景/缺口 → Task9；§1 验收/§7 边界/§8 证据/§9 工作包 → Task10；§3.2 确定性 RNG → Task2/7。
- **Placeholder scan:** 每个 Task 有 Files/Interfaces/Steps/验证/verifier；Task 9 帧值为候选探针（非仓库证据/非验收值），必须在 FCEUX oracle 复测后定稿并登记证据，不写“TODO”且不把未登记探针当验收值。
- **Type consistency:** domain 只保留枚举/事件；game-data 零依赖 AI 路由；game-rules-nes 持有状态与更新；契约编码双端一致在 Task8 冻结。
