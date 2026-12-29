# 阶段 2 切片 S4 掉落拾取、道具与进度 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在完成 S3 的新内核上实现阶段 2 S4：掉落接触奖励、PowerUp 生成/更新/授予与唯一历史、玩家能量罐/导弹罐/能力位扩展与能量语义修正、红/十发/蓝门禁、雕像/桥/Boss 进度门与已击败 Boss 重生门，并通过 FCEUX oracle 契约差分验证。

**Architecture:** `game-domain` 增加纯语义 `ItemKind`/`ItemId`/`ItemHistory`/`PowerUpSlot`/`ProgressState` 与事件；`game-rules-nes` 的 `Sim`/`Player`/`EnemyPool`/`RoomState`/`DoorSystem`/`WeaponSystem` 按旧相位接入 PowerUps、Pickup 奖励、门禁与雕像/桥；`game-shell-pc` 的 modern observer 投影新契约字段与 `item_collected` 事件。旧 `game-core` 只作证据参考，不得被新内核依赖或复制。

**Tech Stack:** Rust（workspace：`game-domain` 零依赖、`game-data` 零依赖、`game-rules-nes` 依赖 `game-domain`/`game-data`）；Python 3 契约工具（`tools/contract`）；FCEUX 2.2.3 oracle。

**Spec:** `docs/spec/stage4-slice4-items-progress.md`（必须先经独立规格 verifier pass，之后方可开始 Task 1 实现）。

**Global Constraints:**
- 不修改 `crates/game-core/**`、`gates/**`、比较器阈值/白名单、既有契约字段语义；S4 新场景不新增 provision/fixture 绕过逻辑。
- strict 目录（`game-domain/src`、`game-rules-nes/src`、`game-render/src`）禁 NES 标识符/地址字面量/env hook；ROM/机器字节/历史 ID 字节编码只在 `game-data`、契约适配器与 oracle 边界。
- 每 Task 独立分支（`wp4-taskN-...`）、TDD（先失败测试）、`gates/cli.py check`、独立 verifier 只读复核 pass 后 ff-only 合并 master；不使用 `git stash`/裸 amend；提交用文件级 pathspec。
- 基线只升不降；`cargo test --workspace` 全绿；既有 29 个契约场景（28 T2+T1）不回归（按验收范式，已知偏差按 S3 口径登记）。
- 所有规则以 `docs/spec/stage4-slice4-items-progress.md` 与既有 A/B 证据为准；规格 §10 的待核对项（PowerUp 半径/可见性、`PowerUpDelayFlag` 相位、桥可见形态 C1/C2、能量上限扩展调用点等）在实现前先核对 asm/旧规格并把结论写进代码注释/单测，不得猜测。
- 不实现 S5（Boss AI、Tourian/结局/密码、死亡/模式切换）与 S6（音频）；音频只记语义请求；S4 不新增 `progress.*` 契约字段（留 S5）。

**Review Focus:**
- 掉落奖励的「先移除后结算 + 1 帧延迟 + 不重复」与 S3 `isHit` 碰撞时序；导弹掉落只加当前值（+2，Metroid `EnsExtra.type!=0` 时 +30）并钳到 `max_missiles`、不改上限；Boss 小结算的 +75 导弹不得重复加。
- 能量语义 `0..=9999` 四位 BCD 的编码/夹取/add_health_bcd/能量罐满血与既有 <1000 行为；旧预设与 legacy 轨不变。
- PowerUp 槽空值/清槽/生成位置/历史去重/互斥光束/槽满/光束不写历史不发事件；`item.history` 契约格式与 `$6886` 字节计数一致；`item_collected` 同帧只发一个最终 total。
- 门 HP/弹种过滤/红与十发门开完移除不重关、仅蓝门 `$50`/80×2 重关、历史首帧写一次且载入历史命中不生成门、既有 S2 蓝门 T2 不回归；雕像/桥/重生门的相位与状态边界不越过 S5 fail-loud。
- 未覆盖的 T2 行为显式登记缺口（progress 满路径、drop-pickup 可达性），不把单测写成 T2 通过。

## File Structure

**Create**
- `crates/game-domain/src/item.rs` — `ItemKind`、`ItemId`、`ItemHistory`、`PowerUpSlot`、`ItemReward`
- `crates/game-rules-nes/src/pickup.rs`（或 `pickup/` 模块：`powerup.rs`、`history.rs`、`progress.rs`）— PowerUp 槽/更新/触碰/授予与历史、进度状态机
- `crates/game-rules-nes/src/statues.rs` — 雕像/桥状态机（语义瓦片/瓦面与桥门）
- `docs/findings/stage4-slice4-items-progress.md`
- `docs/superpowers/plans/2026-12-19-stage4-slice4-items-progress.md`（本文件）
- `cases/s4-item-pickup.txt`、`cases/s4-red-door.txt`、`cases/s4-drop-pickup.txt`（若路线不可达，记录缺口而不伪造）

**Modify**
- `crates/game-domain/src/{lib.rs,event.rs,progress.rs}`（新类型导出、`GameEvent::ItemCollected { total: u32 }`、在既有 `Progress` 文件扩展 `StatueKind`/`ProgressState`）
- `crates/game-data/src/`（如需房间特项/雕像记录与已有 `assets::items` 的只读访问器；字典表访问只在 game-data）
- `crates/game-rules-nes/src/{lib.rs,player.rs,sim.rs,room.rs,door.rs,weapons.rs,enemies/common.rs,enemies/state.rs,enemies/projectile.rs}`
- `crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs,script.rs}`（新字段/事件/health_raw；脚本旧预设不改）
- `data/contract/{observation_map.json,scenarios.json}`
- `tools/contract/{oracle_adapter.py,schema.py}` 与 `tools/tests/test_contract_*.py`
- `docs/spec/{items-equipment.md,stage2-slice1-player-weapons.md,stage4-slice4-items-progress.md}`（能量语义日期更正、若规则核对改变则回改 S4 规格并注明）
- `docs/design/{legacy-retirement-ledger.md,modern-rewrite-development-plan.md}`（Task 9/10 收口）
- `docs/bug-ledger.md`（若 S4 实证新 quirk；已有 BUG-094/095 不修）

---

### Task 1: Domain 道具/历史/进度类型、Player 扩展与能量语义修正

**Files:** 新建 `crates/game-domain/src/item.rs`，修改 `crates/game-domain/src/{lib.rs,event.rs,progress.rs}`、`game-rules-nes/src/player.rs`、`game-rules-nes/src/sim.rs`、`game-shell/game-shell-pc/src/{modern.rs,script.rs}`、`docs/spec/{items-equipment.md,stage2-slice1-player-weapons.md,stage4-slice4-items-progress.md}`；测试随实现。

**Task 1 接口:**
- `pub enum ItemKind { Bombs=0, HighJump=1, LongBeam=2, ScrewAttack=3, MorphBall=4, VariaSuit=5, WaveBeam=6, IceBeam=7, EnergyTank=8, MissileTank=9, MissileDoor=10 }`，`try_from_u8(u8) -> Option<Self>`、`as_u8(self)->u8`、`all()`（0..=10）。
- `pub struct ItemId { pub kind: ItemKind, pub map_x: u8, pub map_y: u8 }` 实现 `Eq/Hash/Clone/Copy/Debug`；`ItemHistory { entries: Vec<ItemId> }`：`contains(&ItemId)->bool`、`push(ItemId)->u32`（追加并返回条目总数）、`len()->usize`、`entries()->&[ItemId]`、`is_empty()`；`contains` 与顺序无假设；空历史 len=0。
- `pub struct PowerUpSlot { pub kind: Option<ItemKind>, pub y: u8, pub x: u8, pub name_table: u8 }`（`ItemKind` 0..=10 均合法槽内容；`MissileDoor` 正常由门开历史产生，不与槽生成冲突）；`empty()` 常量（kind None、其余 0）；`clear()` 只清 kind（其余保留，随 Task3 语义）。
- `pub enum StatueKind { Kraid, Ridley }`；`pub struct ProgressState { kraid_status: u8, ridley_status: u8, bridge_spawned: bool }`（`bridge_spawned` 房间易失；新游戏 0/0/false）；语义辅助 `status(kind)->u8`、`is_defeated(kind)->bool`（status!=0）、`is_raised(kind)->bool`（status 含 bit7）、`record_boss_defeated(kind)->bool`（Kraid→1、Ridley→2，已非零返回 false 不改）、`mark_raised(kind)->bool`（status 保持低位/写 bit7，返回是否新置）、`clear_bridge()`/`spawn_bridge()->bool`；底层 raw getter 供契约/旧 S5 对接（不暴露 NES 地址）。
- `GameEvent::ItemCollected { total: u32 }`：内部 `GameEvent` 枚举新增该语义事件，映射到契约事件名 `item_collected`；契约 `EVENT_ORDER` 已含该名称（15 项）不改。测试更新反映内部枚举长度，不改契约事件名称集合。
- `Player { energy_tank_count: u8 }`（初值 0），`energy_tank_count()->u8`、`set_energy_tank_count(u8)`（夹 0..=6）；`collect_energy_tank()`：count<6 才加 1，满血 `set_energy(999+1000*count)`（即使 6 仍满血）；`add_health_bcd(amount: u16)`：按旧 AddHealth 逐字节 BCD 相加（丢弃跨字节进位），满血上限 `999+1000*count`；比较/夹取等价旧 `max_hi=(count<<4)|0x0F` + `$F9/$99` 逻辑；`add_to_max_missiles(amount: u8)`：当前导弹与上限各饱和 +amount 封顶 255（不扣当前弹）；`set_energy` 夹 0..=9999；`energy_to_bcd/bcd_to_energy` 支持四位（300→0x0300，6999→0x6999）；`modern.rs::health_raw` 改为四位 BCD；`sim.rs`/HUD 任何 `min(999)` 评估并修正为新上限（旧 legacy 轨不动）。
  > 【2026-12-19 复核更正】AddHealth 跨字节进位**不丢弃**：低字节 BCD 加的进位进入高字节低半字节（assembly 第二次 `jsr Base10Add` 前无 `clc`），高字节进位才丢弃；`0x0160 + 0x0050 = 0x0210`，`0x0995 + 0x0050 → 0x1045` 超 0 罐上限回落 `0x0999`。Task1 单测按更正后的语义断言。
- 旧 `items-equipment.md`、`stage2-slice1-player-weapons.md` 添加 `> 【2026-12-19 更正】`（说明 4 位 BCD 满血=999+1000×罐数、0 罐=999、6 罐=6999、S1 的 0..999 边界扩展）；`docs/spec/stage4-slice4-items-progress.md` §4.5 若核对改变则同步并保留更正说明。

**Task 1 步骤:**
- [x] 从 master 创建 `wp4-task1-domain-player`；先写失败单测：ItemKind 0..=10 往返/非法值返回 None；ItemHistory 空/重复/追加 total；PowerUpSlot 空值/清槽只清 kind；ProgressState 初始/防重复 defeat/Kraid=1 Ridley=2/bit7/桥门（单测只测语义，不测房间）；Player 初值 count=0、6 罐满血 6999、5 罐 5999、0 罐满血 999、add_health_bcd 小能量 +0x50/大 +0x200/metroid +0x300 的 BCD 加法与高处夹取、跨字节进位丢弃、`set_energy(1500)` 不夹 999、`health_raw(6999)=0x6999`、`add_to_max_missiles` 当前+上限 +5/+75 封顶且不扣当前；`Player` 既有 <1000 行为不回归。
- [x] 实现 domain 类型与 Player/Sim/shell 修改；`cargo test --workspace` 1983 passed/0 failed/1 ignored（更新 S1 `set_energy(1500)==999` 期望为 1500 等）；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（rust_test_count 基线 1969→1983）；`pytest tools/tests/test_contract_*.py` 127 passed；legacy 轨与既有 29 场景的 modern 读数未变（旧场景 health <1000）。
- [x] 独立 verifier `v-stage4-task1` 复核：首轮 fail（B1 AddHealth 低字节进位进入高字节、N1 更正块位置），修正后复验 verdict=pass（无阻断；N2 计划原句保留更正块说明）；实现提交 `d335d806` + `61aabaf9`，ff-only 合并 master，删分支。

### Task 2: 掉落接触奖励（Pickup `isHit & $24`）

**Files:** `crates/game-rules-nes/src/enemies/{projectile.rs,common.rs,mod.rs}`、`game-rules-nes/src/sim.rs`（相位/奖励接入）、`player.rs`（只调用 Task1 API）；测试同文件/`tests/`。

**Task 2 接口:**
- `EnemyPool::update_pickups(&mut self, ..., &mut Player, &mut Vec<PendingPickupReward>)`（或返回 `Result`/`Vec<Reward>`）：对每个 Pickup 槽（slot 0..5，保持旧遍历顺序）：若 `status == Pickup`：
  - `is_hit & 0x24 != 0`：先 `RemoveEnemy`（清槽/移除敌本体语义按 S3 现有 RemoveEnemy），再按掉落 anim/原类型结算 `PickupReward::Missiles(2 或 30)`（先判断掉落敌人的 `EnsExtra.type != 0` 即 Metroid 掉落，S3 已有 orig_type/metroid 标记）或 `PickupReward::Energy(0x0050/0x0200/0x0300)`；导弹奖励只把 `Player.missiles` 当前值加 +2/+30 并钳到当前 `max_missiles`（不改变 `max_missiles`、不环绕）；能量按 Task1 `add_health_bcd` 与当前能量罐满血上限；
  - 无接触：按 S3 `data0D` 每 4 帧递减/384 帧移除/闪烁保持；不给奖励；
  - 每帧最多一次奖励（先移除保证）；Frozen/>=Frozen 不触发伤害路径；不写历史/不发 `item_collected`。
- `Sim::tick` 相位：在 S3 `UpdateAllEnemies`（含 Pickup 更新）循环中完成上条；奖励应用到 `Player` 必须在同一相位内、下一帧之前；`add_health_bcd` 和导弹饱和加法按 Task1。旧 asm 顺序若奖励应在 `UpdateAllEnemies` 内即时执行则保持；不得改变 S3 敌人 AI/碰撞相位与 RNG 步进次数。
- S3 的掉落生成（死亡时 `is_hit` 置位、1 帧延迟、配额/Tourian 重试/BUG-094）不改变；S4 只在接触时补奖励/移除。
- 奖励产生时同步更新 HUD 语义字段（`health`/`missiles`/`max_missiles` 已有 sync）；不发 `item_collected`；不扩契约事件；内部音效语义请求如需可记录但不入契约。

**Task 2 步骤:**
- [x] 分支 `wp4-task2-drop-rewards`；先写失败单测：接触 Pickup（导弹 0x80）→ 槽移除且 `missiles` 当前值 +2 后钳到 `max_missiles`、`max_missiles` 不变（满弹/空弹/上限边界）；Metroid 掉落（`EnsExtra.type != 0`）→ 当前值 +30 后钳到 max；小/大/metroid 能量 BCD 加 0x50/0x200/0x300 且夹到满血；无接触（is_hit=0）倒计时每 4 帧、384 帧移除、无奖励；1 帧延迟：碰撞帧不奖励，下一帧 Pickup 更新才奖励；重复帧不重复奖励（槽已移除）；`is_hit=0x20`（炸弹 bit）也触发奖励；冻结/冻结态不造成伤害；能量罐 count 影响上限；掉落奖励不写历史、不发 ItemCollected。
- [x] 实现并接入 Sim；`cargo test --workspace` 1986 passed/0 failed/1 ignored；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0，rust_test_count 基线 1983→1986）；`run.py check` 32 字段/15 事件/29 场景；既有 4 个 S3 场景沿用 2 pass + 2 已知时序偏差（death-drop f1231、touch-damage f1400，无新增分歧）；未跑全量 T2。
- [x] 独立 `v-stage4-task2` 复核 verdict=pass（无阻断；非阻断：个别补充边界测试/SFX 语义请求登记/未逐行对旧 core 等）；实现提交 `fa653466`，ff-only 合并 master，删分支。

### Task 3: 房间特项/雕像暴露、PowerUp 生成/更新/触碰/授予与历史

**Files:** `crates/game-rules-nes/src/room.rs`（暴露 type2 特项与 type6 雕像记录；`SpecialItem`/`StatueRecord` 语义结构）、`game-rules-nes/src/pickup.rs`（或 `pickup/{powerup.rs,history.rs}`）、`sim.rs`（房间载入/更新相位/PowerUpDelayFlag/ItemsRoomMusicStatus 语义）、`enemies/common.rs`（`CheckForItem` 依赖历史、SpawnPowerUp；不破坏 S3）；`game-data` 只读访问器（若现有 `assets::items` 足够则不改）；测试。

**Task 3 接口:**
- `RoomState` 新增 `special_items: Vec<SpecialItem>`（type2 记录含图格/坐标语义；其余类型保留原始 type/kind 供后续，丢弃规则不变）与 `statues: Vec<StatueRecord>`（type6 记录存在/语义位置/名表位）；不保留 NES 地址。
- `ItemHistory` 归 `Sim`（跨房间持久）；`Sim::new` 清空；`ProgressState` 由 `Sim` 持久持有（Task 5 接雕像；本 Task 可先持有/history 接入）。
- `CheckForItem` 语义：`SpawnPowerUp` 读 `ItemHistory::contains(&ItemId::from_map_tile(item_kind, map_x, map_y))`；ID 的生成规则按既有 `CreateItemID` 语义（Task 3 用 `ItemId` 直接；字节编码仅在契约投影边界）；历史未含才生成。
- `PowerUpSlots([PowerUpSlot;2])` 或在 `Sim`/`PickupSystem` 中；`ScanForItems(area, room_byte/current_map_pos)`：按当前图格查 SpecItmsTbl 低 nibble=2→`spawn_power_up`；其他类型不属 S4（S3/S5 边界保持）；槽 0→1 找空；槽满放弃；`PrepareItemID` 用当前图格坐标（不是 item 表坐标）；生成位置 `y=(pos&0xF0)|8`、`x=((pos<<4)&0xF0)|8`、`hi=(name_table_ctrl^scroll_dir)&1`（按新内核 `Position`/`Scroll` 语义转换）。
- `update_power_ups`：2 槽每帧按旧 `UpdateAllPowerUps`：房间字节<0xA0 视为实心退（跳过此槽）；animFrame=(kind&0x0F)|0x50；可见性（旧 ObjDrawFrame/SpritePagePos 条件，Task 3 核对后映射）不足跳过触碰；`AreObjectsTouching` 用 Samus+PowerUp 帧半径（忽略 hi 差）；触碰→`GetItemXYPos`语义（按 MapPos/ScrollDir/Scroll 偏移与名表位修正坐标）构造 `ItemId`→**仅当类型不是光束（`LongBeam=2`/`WaveBeam=6`/`IceBeam=7`）时**历史追加并产生 `ItemCollected` 语义（光束不追加、不发事件；重复判定对光束不适用，非光束按追加语义）→授予→发 `ItemCollected` 最终值由 Sim/observer 聚合→清槽 `kind=None`、PowerUpDelayFlag=0xFF 语义（新内核等价 `power_up_delay` 字段）、ItemsRoomMusicStatus 非 0 置 1 语义（仅记录请求，不扩契约）。
- 授予矩阵：能力 0..5 置 AbilitySet 位；Wave/Ice 先清两位再置位；EnergyTank（8）→ `collect_energy_tank`；类型 ≥9（MissileTank 9 与槽内可出现的 MissileDoor 10 均落旧 `MissileEnergyTank` 分支，A 级 `prg7_engine.asm:5574-5577`）→ `add_to_max_missiles(5)`（当前/上限各 +5 封顶 255，不改变能量）；不改变其它位。
- 房间载入/切房时 ScanForItems 在正确相位（旧 SetupRoom 首件扫描）；`PowerUpDelayFlag` 清除/超时相位按旧 asm 核对（spec §10 待核对项）；清槽/槽满/历史跳过语义按规格 §4.2。
- Sim 相位：按旧顺序在 `UpdateAllPowerUps` 位置调用（S3 相位中注释的 PowerUps 位置/S4 相位表）；不改变 S3 敌人/RNG 步进。

**Task 3 步骤:**
- [x] 分支 `wp4-task3-powerups`；先写失败单测：room 解析 type2/type6（选定有特项/雕像的房间）；生成位置/名表位/槽 0→1/槽满/历史已收跳过/`CheckForItem` 反向等价；PowerUp 更新埋实心块、可见性、半径（忽略 hi）、触碰授予矩阵（能力/互斥光束/能量罐满血/导弹罐 +5 当前与上限/type9 与 type10 均为导弹罐分支非能量/光束不追加历史不发事件/仅非光束产生 ItemCollected）；槽清空只清 kind（空槽投影值）、PowerUpDelayFlag/音乐请求语义；历史追加与 `ItemId` 坐标；`ItemCollected` 总数为条目数（不是字节）；同帧多拾取聚合只发一个最终 total。
- [x] 实现；`cargo test --workspace`；`python3 gates/cli.py check`；既有 S1/S2/S3 场景不回归（S3 敌人场景不碰 PowerUp 槽）。
- [x] 独立 `v-stage4-task3` 复核（重点：PowerUp 半径/可见性/埋砖/历史 ID 坐标/清槽/相位；未核对项是否按规格 §10 显式处理）；pass 后提交 `feat(core): 阶段2 S4 Task3 PowerUp生成授予与道具历史`，ff-only 合并 master，删分支。

### Task 4: 门禁（红/十发/蓝门）与 WeaponSystem 弹种接口

**Files:** `crates/game-rules-nes/src/door.rs`、`weapons.rs`、`sim.rs`（门命中调用/相位）、`collision.rs`（如命中门需要弹种/雕像分支）；测试。

**Task 4 接口:**
- `WeaponSystem`：门命中接口接收发射物语义（至少 `ProjectileKind::{Beam, Missile, BulletExplode}` 与爆炸帧/`anim_reset` `$91` 语义；S1 现有投射物字段保留），按旧 asm 判断红/十发门可扣血弹种（导弹或 BulletExplode+`ObjAnim_MissileExplode`，Task 4 核实符号值 `$91`；其他弹种弹开不扣 HP）；不改变既有玩家弹行为（除门弹种过滤）。
- `DoorSystem`：红门 hp=5、十发门 hp=10、蓝门 hp=1（A 级旧规格/asm）；S2 蓝门已有开/关/过渡回归保持；红/十发门新增门状态/碰撞面/动画/通过性；`UpdateDoor_Closed` 每帧减 HP 到 0 进入开门动画，**完全打开的第一帧**把 `ItemId { kind: MissileDoor, map_x, map_y }` 按旧 `Temp09+门坐标` 语义追加历史一次并返回 `ItemCollected`，随后门对象从房间移除、不再重关/不能再次写历史；载入时历史已含该门则不生成门对象（SpawnDoor 语义）。**只有蓝门**走 `$50` 重关延迟（80，每 2 帧减 1，80×2 帧后重关）；不得把重关延迟套到红/十发门。
- 开门写历史使用 Task1 `ItemHistory`；`Sim` 在门开门时处理事件聚合（同帧多 `AddItemToHistory` 只发一个最终 total 的 `ItemCollected`；具体事件聚合见 Task 7）。
- 能力门禁回归：若门/武器改动触及武器行为，补回归测试；S2 蓝门场景（`s2-door-*`）与 25 旧 body 不回归。

**Task 4 步骤:**
- [x] 分支 `wp4-task4-doors`；先写失败单测：红门 5 发导弹（射击/爆炸）开门；十发门 10；非导弹（普通/波/冰/长束/炸弹）命中不扣 HP 只弹开；爆炸帧非 0x91 不扣；蓝门 1 发既有行为不回归；门 hp 扣减/完全打开首帧写历史一次/开门后移除且不重关/碰撞面清除与通过性；蓝门 `$50`/80×2 重关延迟；红或十发门历史已含时载入不生成门对象（不重复写历史）；门坐标到 ItemId 的映射；S2 蓝门场景回归。
- [x] 实现；`cargo test --workspace` 2002 passed/0 failed/1 ignored；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1、strict_hits=0（基线 1998→2002，确认无回退）；`s2-s2-door`、`s2-s1-beam`、`s2-s1-missile`（modern --runs 1）均 pass(match)；`tools/contract/run.py check` 32 字段/15 事件/29 场景；127 contract tests pass。
- [x] 独立 `v-stage4-task4` 复核 verdict=pass（无阻断；非阻断：N1 BulletExplode 生产路径不触发/N2 门坐标未按滚动修正/N3 注释含 hex/N4 无端到端 Sim 开门测试/N5 SFX_Metal 未建模，登记后续处理）；实现提交，ff-only 合并 master，删分支。

### Task 5: 进度/雕像/桥与 Boss 重生门、小 Boss 结算

**Files:** 新建 `crates/game-rules-nes/src/statues.rs`（雕像状态机/桥语义瓦片）、`game-rules-nes/src/enemies/common.rs`（小 Boss 结算扩展）、`room.rs`（Boss/雕像记录装载语义）、`sim.rs`（进度持有、LoadStatues/UpdateAllStatues 相位、已击败 Boss 跳过、桥瓦面）、`game-domain/src/progress.rs`；测试。

**Task 5 接口:**
- `Sim` 持久 `ProgressState` 替代单 `kraid_statue_status`（`EnemyFrameContext.kraid_statue_status` 等只读映射不改语义）；`kraid_ridley_present` 保留。
- `EnemyPool::complete_enemy_death` 小 Boss 分支：S3 已有 +75 导弹与清槽；S4 增：按区域写 ProgressState `record_boss_defeated(Kraid/Ridley)`、`mini_boss_kill_delay` 语义字段（area&0F：2/4；S5 消费 240 帧）；不重复 +75；其它非小 Boss 路径不变（Tourian 分支/QUIRK 保持）。
- Boss 重生门：房间载入 type1 敌人记录中 Boss 类别（按 S3 已有 Boss 识别/区域映射）若 `ProgressState.is_defeated(kind)` 为 true，跳过创建且不置 `kraid_ridley_present`；只有正常装载 Boss 时才置 present=true；普通敌人不受影响。
- `statues` 房间状态：房间有雕像记录（type6）时按旧 LoadStatues 语义初始化（hi/名表位、按 bit7 决定抬/不抬 Y、clear bridge、本地 status=1）；无雕像房间不建槽。
- 每帧 UpdateAllStatues：本地状态 1→2→3 的语义阶段（背景瓦/抬瓦效果映射到房间瓦面/桥可通行语义，按 Task 5 设计可观察的 `RoomTiles`/碰撞面/`bridge_spawned`；无 PPU 不模拟像素）、`StartRaising`（仅未抬、raise_state=1、is_hit!=0 → Y--、音效请求、所有出口清 is_hit）、`Raise`（到低位 0 → raised 状态 bit7、重绘）、闪烁只影响绘制无碰撞副作用；桥门：`!bridge_spawned && door_entry_status==0 && is_raised(Kraid)&&is_raised(Ridley)`（旧 status bit7 相与）→ `spawn_bridge` 并生成/启用 8 块桥瓦/碰撞面（旧 8 TileBlast 的位置/时序语义按 `statue-bridge-chain.md` 与 Task 5 核对；数量=8）；门入口状态读 Sim 的 door entry 语义；桥瓦面使 Brinstar→Tourian 电梯路径可通行（语义瓦面/碰撞）。
- 命中登记：玩家投射物未命中门时按旧 `SamusProjectileHitDoorOrStatue` 语义选雕像并 `is_hit +=1`（饱和/保留无上限 quirk? 按旧 asm 核对），命中弹消耗/穿透按既有武器规则；S4 只在有雕像房间启用。
- S5 边界：Boss 实体 AI 继续 S3 fail-loud；Tourian/结局/密码不实现；`UpdateAllStatues` 不触发 Boss AI；S5 将复用 ProgressState/雕像槽。
- 桥/雕像的**契约字段 S4 不加**；语义断言通过单测/集成（状态值、桥瓦面/可通行、已击败重生门）。

**Task 5 步骤:**
- [x] 分支 `wp4-task5-progress`；先写失败单测：小 Boss 死亡写 Kraid=1/Ridley=2 + 延时旗 2/4 + 导弹 +75 不重复；已击败 Boss 房间逐条跳过且 present=false；普通敌人不误跳；LoadStatues 初始 Y（Kraid 0x50/raised vs 0x60；Ridley 0x30 vs 0x40）、hi、bridge 清；UpdateAllStatues 1→2→3（含无抬像 status=2 quirk）、StartRaising 条件/is_hit 清除/每帧只减1、Raise 15px 到 bit7、闪烁无碰撞/时序副作用；桥门条件（双 raised + door_entry_status==0 + 幂等一次）、8 块桥瓦/碰撞面生成位置与时序（按核对表）；命中登记选择与投射物消耗；S3 既有 enemy 场景不回归（Boss 仍 fail-loud）。
- [x] 实现；`cargo test --workspace` 2014 passed/0 failed/1 ignored；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1、strict_hits=0（基线 2002→2014，确认无回退）；S2 3 场景 pass(match)、S3 4 场景沿用 2 pass + 2 既有已知时序偏差（death-drop f1231/touch-damage f1400，无新增分歧）；独立 `v-stage4-task5` 复核（重点：旧 statue asm 语义、S5 边界、相位/桥门、Boss 重生门无全局 mem 泄漏）。
- [x] pass 后提交 `feat(core): 阶段2 S4 Task5 雕像与桥进度接入`（`6afcfbb9`），ff-only 合并 master，删分支；后续 N1/N6/N2 修复随复核收口提交。

### Task 6: Sim 相位整合与房间载入/事件聚合

**Files:** `crates/game-rules-nes/src/sim.rs`、`room.rs`、`enemies/mod.rs`、`pickup.rs`、`statues.rs`（若前序 Task 已逐步接入，本 Task 做最终相位表核对、缺失连接、事件聚合与回归）；测试。

**Task 6 接口:**
- 最终 `Sim::tick` 相位与旧 asm/S3 规格 §4.1 核对一致：载房冻结窗提前返回；UpdateAllEnemies（含 Pickup 奖励）；weapons/门命中；player tick；Area 的 S4 特项扫描/区域例程边界（按旧 JSR 顺序）；elevator/statues（S4）； explosions/mellows/enemy projectiles/skree；door entry/doors；tile blasts/collision；HUD sync；pipe bug holes；PowerUpDelayFlag 语义更新/PowerUps update；TourianItems S5 空操作；scroll/room load（ScanForItems/LoadStatues/已击败 Boss 门/清槽）；RNG step；事件输出。不得改变既有 S3 相位相对次序与 RNG 步数（除旧 asm 确有 S4 新增 RNG 消费点如雕像命中/桥；须核对并登记）。
- `Sim` 暴露语义 API：`item_history()`、`power_up_slots()`、`progress()`、`energy_tank_count()`、`item_collected` 事件聚合（一帧内历史多次追加只输出一个 `GameEvent::ItemCollected { total: 最终条目数 }`；事件顺序遵守内部事件枚举顺序/契约映射）；房间载入时 `item_history`/`progress` 保留、`power_up_slots` 清/ScanForItems 按规则。
- `PowerUpDelayFlag`/`ItemRoomMusicStatus` 以语义字段（新内核不需要 NES 地址），按旧清除相位；不扩契约事件；S5 边界字段可预留但不得静默当已实现。
- 检查所有 S1/S2/S3 既有测试与契约场景行为不变；载房/切房/标题重置时 `ProgressState`/history/energy_tank_count 初值正确（新游戏清空，S5 密码另行写）。

**Task 6 步骤:**
- [x] 分支 `wp4-task6-sim-phases`（计划原记名 `wp4-task6-sim-integration`）；先写集成测试：跨房间保留 history/能力/能量罐/progress（`switch_area`）、新游戏进入时清空 progress/history/能量罐/小 Boss 延时、PowerUp 更新后同 tick 消费 PowerUpDelayFlag、RoomFadeIn 完成清 ItemRoomMusicStatus、同帧多历史追加只产一个最终 total 的 ItemCollected（`[2]` 断言）、RNG 步进 +25/+95 一次、门开→历史→跨区持久；换房清 PowerUp 槽并按新房 ScanForItems 由 `PickupSystem::spawn_for_entry` 单测（`spawn_for_entry_clears_target_page_and_skips_collected`）与 Sim 入口接入覆盖。
- [x] 实现/补齐；`cargo test --workspace` 2018 passed/0 failed/1 ignored；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1、strict_hits=0、rust_test_count 基线 2014→2018（理由留痕）；S2/S3 modern --skip-oracle 回归 `s2-s2-scroll`/`s2-s2-room-load`/`s2-s2-door`/`s3-enemy-activate-kill`/`s3-skree-mellow` 全 pass，既有 2 个 S3 时序偏差未涉及；未改契约 32 字段/15 事件/29 场景。
- [x] 独立 `v-stage4-task6` 复核（相位/事件聚合/持久性/边界；是否引入全局状态）；verdict=pass、无阻断 B（N：新游戏重置块与 Sim::new 重复、测试偏弱项已补门历史持久与 RNG 步进断言、item_room_music 仅记录语义、consume 返回值留 S5 接 240 帧暂停）；提交 `feat(core): 阶段2 S4 Task6 Sim相位整合与事件聚合` 5128f4b9 + 断言补充 `test(core)` 提交，ff-only 合并 master，删分支。

### Task 7: 契约字段/事件、oracle 映射与工具验证

**Files:** `data/contract/observation_map.json`（`player.energy_tanks`、`item.power_up_slots`、`item.history` 三个 `since:"s4"` 字段 + 地址段）、`tools/contract/{oracle_adapter.py,schema.py}`、`tools/tests/test_contract_*.py`、`crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs}`、`docs/spec/presentation-contract.md`（如编码冻结说明）、`docs/spec/stage4-slice4-items-progress.md` §5 同步（如实现细化需改）。

**编码冻结（写入 schema 文档/双端测试）：**
- `player.energy_tanks`：`ram_u8`，地址 `$6877`，值 0..255 原字节；modern 输出 Player 能量罐数（0..=6）。
- `item.power_up_slots`：derived str，地址 `0x0748-0x0757`；两槽按槽 0/1 顺序，每槽 4 字段 `type,y,x,hi`，槽内逗号，槽间 `|`；空槽 type=255（其余按旧槽字节/0 投影，需与 oracle 原始字节一致：初始槽 y/x/hi 为 0 或旧残留，Task 7 实测确认；modern 空槽输出同 oracle 编码规则）；示例 `255,0,0,0|255,0,0,0`。
- `item.history`：derived str，地址 `0x6886-0x6986`；窗口内 `$6886` 为字节计数 N，取 `$6887..$6887+N` 原始字节按小写十六进制拼接（2 字符/字节，无分隔符/前缀）；空为 `""`；N＞256 或越界/奇数按工具 fail-loud（不静默截断）；modern 由 `ItemHistory` 按旧 `CreateItemID` 字节编码（b0/b1）后同格式输出。
- `item_collected` 事件：modern `supported_event` 加入、`events_json` 输出 `{ "total": <条目数> }`；契约 `EVENT_ORDER`/`LEGACY_EVENT_ORDER` 已含名称不改；modern 同帧历史多次追加按旧 detector 只发一个 `total=最终条目数` 事件（相位/事件序在 Task 6 聚合）。
- `contract.rs` `OBSERVED_FIELDS` 32→35（`player.energy_tanks`、`item.power_up_slots`、`item.history` 排序）与 modern `supported_field`、`ModernObserver::state_json` 同步；mapping 重算更新；旧 29 场景 header/replay 重采；不改变既有字段语义或旧 25 body。
- `tools/contract/schema.py` 不需要新 provision 名；若有 schema 检查（字段名/类型/since）同步；`tools/tests/test_contract_*.py` 增新字段/事件/格式/越界用例。

**Task 7 步骤:**
- [x] 分支 `wp4-task7-contract`；先写失败工具/Rust 测试：slug 解析与字段注册、derived 地址展开、`item.history` 空/非空/奇数字节/超长报错、slot 格式与空槽 255、`item_collected` modern 输出 total 与旧 detector 对照、同帧多个历史追加只一个事件；旧 29 场景 mapping/body 不变（除 header 版本变更）。
- [x] 实现；`python3 -m pytest tools/tests/test_contract_*.py -q`；`python3 tools/contract/run.py check`（或 gates 对应命令）；`cargo test --workspace`；`python3 gates/cli.py check`。
- [x] 独立 `v-stage4-task7` 复核（编码/地址边界/事件聚合/旧场景不回归）；pass 后提交 `feat(contract,platform): 阶段2 S4 Task7 契约字段与item_collected事件`，ff-only 合并 master，删分支。

**Task 7 读数与说明：** observation_map 32→35 字段（`player.energy_tanks`、`item.power_up_slots`、`item.history`，`since:"s4"`），mapping_version `c966da26fe3d748be5ad7d3f3d65838f30b9117495ef7bd9d5d7624cc916696c`；oracle `_power_up_slots`/`_item_history` 与 modern 双端编码一致（空槽 255；历史偶数计数、奇数字节/缺字节 fail-loud）；modern `supported_event` 新增 `item_collected`。pytest 128 passed；`run.py check` 35 字段/15 事件/29 场景；cargo test 2019（基线 2018→2019）；gates PASS=26；`v-stage4-task7` verdict=pass（无阻断）。旧 29 场景 manifests 未改字段声明/不改 body；capture/replay 读新 mapping_version。

### Task 8: S4 T2 场景与实测证据

**Files:** `cases/s4-item-pickup.txt`、`cases/s4-red-door.txt`、`cases/s4-drop-pickup.txt`（实现后按 T1 movie 截点生成；若某路线不可达则不放伪造 case，在 findings 登记缺口）、`data/contract/scenarios.json`、`docs/findings/stage4-slice4-items-progress.md`、必要时 `tools/contract/run.py` 不新增语义（只用既有 scenario 格式）。

**Task 8 接口/场景：**
- `s4-item-pickup`：T1 any% movie slice 到第一件可自然拾取的**非光束**道具（能力/导弹/能量罐；若首个拾取为光束，则光束不写历史/不发事件、由单测覆盖，另找首个非光束截点；Task 8 先用 oracle trace/旧内核对照确定截点与 fields 列表；不得带 provisions）；观察 `flow.mode`、`player.gear`、`player.missiles`、`player.max_missiles`、`player.energy_tanks`、`item.power_up_slots`、`item.history`、`item_collected`、`world.area/room` 中适用项；scenario header 按现有 T2 模板（since s4、来源 movie_slice、evidence、fields/events）。
- `s4-red-door`：T1 到第一次用导弹开红/十发门并穿门（oracle 先确认门 id/截点）；观察 `player.missiles`、`item.history`（仅一次门历史）、`item_collected`、`world.room`/`door_entry_status`、`flow.mode`；不用 provisions。
- `s4-drop-pickup`：优先构造短自然 route 或 T1 slice 中自然击杀掉落→触碰 Pickup；观察 `player.missiles`（当前值变化）、`max_missiles`（应不变）、`health`、`enemy.slots`（移除）、`item.history` 不增长；若无法在可用窗口自然触发，登记为 T2 缺口并给单元/旧证据，不伪造通过。
- 能量罐/导弹罐/十发门/蓝门重关延迟/红与十发门移除/雕像/桥/Boss 重生门/进度结算：Task 8 只登记为 S4 单测/集成覆盖与跨切片 T2 缺口（S5 补 T2/T1）；不得把单测写成 T2 pass。
- 运行 T2（new-old 差分）及旧 29 场景回归，按新验收范式（通关 TAS+人看录像；非功能时序偏差登记、功能差异必修）；保存命令/结果/日志路径到 finding。

**Task 8 步骤:**
- [x] 分支 `wp4-task8-scenarios`；先用 oracle 侧（legacy 路径）验证候选 slice 的 `item_collected`/history/gear/门事件在截点内出现；再写 cases/scenarios；执行 T2 差分并记录。
- [x] 若出现功能差异：回到对应 Task 层（不调阈/不改 detector）；时序/动画差异按 S3 验收范式登记（`docs/findings` 写明 since/描述/原因/是否阻断）。`run.py check` 通过；`gates check` 全绿。
- [x] 独立 `v-stage4-task8` 复核（场景真实性/无新增 provision/证据链/缺口显式）；pass 后提交 `test(contract): 阶段2 S4 Task8 T2场景与差分证据`，ff-only 合并 master，删分支。

**Task 8 实测结果（2026-12-20）：**
- `s4-item-pickup` 采用自然 `scenario_case`（源自 `case-morphball-probe`，截到 f2028；原 T1 movie slice 因旧 trace/inputlog 不一致不可用，`docs/findings/stage4-slice4-items-progress.md` §2.1 记录）：f2028 item_collected total=1、gear=16、history=`4e10`、槽清空、energy_tanks=0，**pass (match)** 3/3。
- `s4-drop-pickup` 自然短路线（f1237 跳跃射击击杀 Crawler、f1311 触碰小能量）：health 768→848、槽移除、missiles/max 保持 0、history 空、无事件，**pass (match)** 3/3。
- `s4-red-door` 无自然输入，登记为 T2 缺口（不放伪造 case、不用 provisions/fixtures）；规则由 Task4 单元/集成测试覆盖，S5 补 T2/T1。
- 发现并修复 S1/S2 跨页横向查撞投影缺口（`crates/game-rules-nes/src/player.rs` `RoomCollision`/`tick_with_other_layout`/`check_move_horizontal_door` 与单测 `horizontal_wrap_collision_checks_other_page_layout`）；拾取后 `WaitTimer` 240 帧冻结归 S5 时序边界（`findings` §3–§4）。
- 验证：cargo test 2020 passed（基线 2019→2020）；gates check PASS=26 FAIL=0 SKIP=3 TOLERATED=1；pytest 128 passed；run.py check 35 字段/15 事件/31 场景；旧 29 oracle 重采 body 29/29 一致；旧 17 modern T2 回归 15 pass + S3 既有 2 时序偏差（f1231/f1400）无新增分歧；独立 `v-stage4-task8` verdict=pass（非阻断 N1–N5，跨页修复的 S1/S2 规格更正由 Task9 补）。

### Task 9: S4 findings、缺口与 legacy ledger/计划收口

**Files:** `docs/findings/stage4-slice4-items-progress.md`（完整：范围/证据/实现/验证读数/已知偏差与缺口/遗留假设）、`docs/design/legacy-retirement-ledger.md`、`docs/design/modern-rewrite-development-plan.md`（更新状态，仅 S4）、`docs/superpowers/plans/2026-12-19-stage4-slice4-items-progress.md`（勾选/读数）、可选 `docs/bug-ledger.md`（新实证 quirk 才加）。

**Task 9 内容：**
- 汇总全部门禁读数（`cargo test --workspace` 数、`gates/cli.py check` PASS/FAIL/SKIP/TOLERATED、`gates/cli.py l4` 格数、`gates/cli.py all` EXIT/唯一既有失败、pytest 数、`run.py check` 字段/事件/场景、T2 各场景 pass/fail/差异分类、旧 29 场景结果）；不删失败/偏差。
- legacy ledger：S4 覆盖状态逐项（Pickup 奖励、PowerUp/历史、门禁、雕像/桥/进度）与未覆盖（S5 Boss/结局/密码、Tourian、SMG 等）；modern plan：阶段 2 S4 完成、整体阶段出口未达成（S5/S6）；T2 缺口（progress 满路径、drop-pickup 若不可达）显著登记并指向 S5。
- 计划勾选/读数回填；发现的规格偏差在 spec 原地加日期更正（不删历史）；遗留假设列表（PowerUp 半径/可见性、桥形态 C1/C2、能量罐 T2 缺口等）。
- 不修改代码逻辑（只文档与勾选）；`gates check` 仍全绿。

**Task 9 步骤:**
- [x] 分支 `wp4-task9-findings`；收集并写入读数；核对每个 S4 字段/事件/场景有证据；核对 legacy ledger 与开发计划状态一致。
- [x] 独立 `v-stage4-task9` 复核文档事实性（读数与命令可复现、缺口未被掩盖、验收范式声明正确）；pass 后提交 `docs(stage2): 阶段2 S4 Task9 findings与缺口收口`，ff-only 合并 master，删分支。

**Task 9 读数与复核（2026-12-20）：** 文档改动为 findings §7、ledger §13、开发计划 §5.1 S3/S4 行、S1/S2 规格 2026-12-20 跨页查撞更正；`cargo test --workspace --locked` 2020 passed/0 failed/1 ignored；pytest 128 passed；`run.py check` 35 字段/15 事件/31 场景/0 容差；`gates check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`l4` PASS 172 格（match 21/diff 151/blocked 0）；`gates all` EXIT=1、SELFTEST 172/173、唯一失败既有 T1⑥（`0xCB96` 账外/`0xCBAC` 计数陈旧，非本切片）；S4 T2 2 pass + 1 缺口、旧17 modern 15 pass + 2 S3 既有偏差、旧29 oracle body 29/29 一致。独立 `v-stage4-task9` 复核 **verdict=pass**（无阻断；非阻断为日志退出码证据、旧29 oracle 为 Task8 结论、spec 顶部留 Task10 更新；记录见 findings §7.3）。

### Task 10: S4 出口复核与收口

**Files:** `docs/findings/stage4-slice4-items-progress.md`（出口复核记录）、`docs/spec/stage4-slice4-items-progress.md`（状态改为实施完成、§1 验收结果）、`docs/superpowers/plans/2026-12-19-stage4-slice4-items-progress.md`（Task10 勾选/读数）、`docs/design/legacy-retirement-ledger.md`（S4 替代登记/复核记录）。

**Task 10 步骤：**
- [x] 分支 `wp4-task10-exit`；独立出口 verifier `v-stage4-exit` 只读证伪复核（抽检 S4 全部 Task 的证据/实现/契约/场景/缺口；复跑关键命令确认读数；确认没有修改 game-core/gates/阈值/旧核心测试，旧 29 场景不回归；确认验收范式与 T2 缺口登记真实）。
- [x] 若 verdict≠pass 或有阻断：修复后重新复核，不进入收口；若仅非阻断文档项：在本 Task 记录并更正。
- [x] 在 findings 记录出口复核 verdict/限制/非阻断项；spec 状态更新为「S4 实施完成并通过切片出口独立复核（2026-12-20，v-stage4-exit verdict=pass）」与验收结果摘要；计划勾选；ledger 更新。
- [x] 全量 `python3 gates/cli.py all` 读数（记录既有 T1⑥ 等非本切片失败，不掩盖）；提交 `docs(stage2): 记录 S4 出口复核 pass 并收口`，ff-only 合并 master，删分支；向用户汇报并提示下一步 S5 规格/计划（不自动推进，按用户指令）。

**Task 10 读数与出口复核（2026-12-20）：** `v-stage4-exit`（独立只读抽检/证伪）**verdict=pass，无阻断**；确认实施无代码/门禁/阈值/旧核心/旧测试改动，`run.py check` 重跑 35/15/31/0 一致，cargo/pytest/check/l4/all 读数与 findings §7/§8 一致（all EXIT=1 唯一既有 T1⑥ 不掩盖，Task9 日志 `/tmp/s4_task9_*` 沿用并记录）；非阻断文档项（§6.1 标题、§7 快照说明、出口记录固化/§10 措辞、§8 叙述）已并入本收口。spec 顶部状态与 §1 验收结果已更新，findings 增 §7.3/§8，ledger §13 与开发计划 §5.1 已更新；收口提交 `docs(stage2): 记录 S4 出口复核 pass 并收口`，ff-only 合并 master/push 并删除 `wp4-task10-exit`，工作树干净。

## Self-Review

- **Spec coverage：** S4 规格 §4.1 掉落 → Task2；§4.2–4.4 PowerUp/历史/授予 → Task1（类型）、Task3；§4.5 能量语义 → Task1/2/3；§4.6 门禁 → Task4；§4.7 雕像/桥/进度 → Task5；§4.8 S3 保持 → 各 Task 回归+Task8；§5 契约 → Task7；§6 T2/缺口 → Task8/9；§1 验收/门禁 → 各 Task + Task9/10；§10 待验证项 → 各 Task 先核对后实现，结果回写规格/注释/单测。
- **接口一致性：** `ItemKind`/`ItemId`/`ItemHistory`/`PowerUpSlot`/`ProgressState` 由 Task1 定义，Task2–7 引用；`ItemCollected` 内部事件 Task1 定义，Task3/4 产生，Task6 聚合，Task7 映射；`collect_energy_tank`/`add_to_max_missiles`/`add_health_bcd` Task1 定义，Task2/3/4 调用；`RoomState` 特项/雕像结构 Task3/5 与 room.rs 接口统一。
- **待核对项：** PowerUp 半径/可见性、`PowerUpDelayFlag` 相位、桥可见形态 C1/C2、能量上限扩展的全部调用点、T2 slice 截点均已在 Task 步骤中要求先取证再实现，不允许猜；若核对后与规格不符，按证据更正规格并注明日期。
- **范围控制：** 不修改 game-core/gates/阈值/既有 29 个契约场景（28 T2+T1）；不新增 provision；不实现 S5/S6；S4 不新增 progress 契约字段；S4 T2 缺口显式登记。
- **规模比例：** 10 个 Task 中 Task1/3/5 最大，各拆为可测模块与集成步骤；Task2/4 中等；Task6 整合；Task7–10 契约/场景/收口。每 Task 独立分支/TDD/门禁/verifier/合并，符合既有 S3 节奏。
