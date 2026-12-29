# 阶段 2 切片 S1 规格：玩家与武器（动作/物理/受击/能量/死亡 → 光束/导弹/炸弹/投射物）

> 状态：**S1 实施完成（Tasks 1–7 全部合并）并通过切片出口独立复核**（2026-12-18，`v-stage2-s1-exit` **VERDICT: pass**，无阻断；N1–N5 文档修正已并入收口提交；实施与任务复核记录见 `docs/findings/stage2-slice1-player-weapons.md` §1–§7，出口读数与复核见 §8/§9）。本规格本身已通过 `v-spec2-s1`（2026-12-17；首轮 B1–B8、二轮 B3/B7/B8 残留、三轮 B7 相位残留、四轮 c3fe794d 阻断 1/2 均修订；对 `f8dcd22c` 增量复核 **VERDICT pass**）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md) §3–§4、[现代化等价重写开发规划（阶段 0–4）](../design/modern-rewrite-development-plan.md) §5 切片 S1。
> 前序：[阶段 1 规格](modern-kernel-foundation.md)、[表现层契约测试台规格](presentation-contract.md)、[旧核心退役账本](../design/legacy-retirement-ledger.md) §3/§9。
> 规范性行为来源（旧核心冻结只读 + ROM 取证；本规格只固化范围、边界、契约扩展与偏离/纠正项，未列出的逐帧细节以这些取证与旧核心函数为规范来源，实施时逐函数对照并写等价测试）：
> - `docs/spec/samus-action-state-machine.md`、`samus-movement.md`、`weapon-proj-slot.md`、`player-damage-chain.md`、`player-death-chain.md`、`items-equipment.md`、`samus-ram-face.md`
> - `docs/findings/{samus-jump-fire-chain,shooting-aim-bugs,wave-beam-ram-aliasing,samusgear-gate-map,bomb-and-tile-blast,morphball-trajectory-root,mechanism-scene-morphball,bullet-explode-move-order,tile-collision-judgement}.md`
> - 旧核心：`crates/legacy-core/src/samus/{handler,physics,integrators,health_change,state}.rs`、`crates/legacy-core/src/weapon/{projectile,bomb}.rs`、`crates/legacy-core/src/frame/{nmi,tick}.rs`、`refs/m1disasm/SRC/prg7_engine.asm`。
> - 阶段 1 交付：`docs/findings/stage1-vertical-slice.md`、`docs/superpowers/plans/2026-12-17-stage1-vertical-slice.md`。

## 1. 范围与出口

### 1.1 切片范围（S1 = 玩家与武器）

把「玩家」整块语义迁到新内核：输入意图解码（沿/连发）、全部玩家动作状态机与物理、受击/能量/无敌、死亡/爆炸/结束接口、光束/导弹/炸弹三系武器与玩家投射物的飞行/碰撞/爆炸/炸瓦语义，以及新生命初始化。

范围内：
1. **输入意图**：held/change/retrig 每 tick 解码；`SELECT` 在 Game 中切换导弹模式（条件见 §4.5 的 R-WM 与 §4.6 的 R-ORDER）；`START` 在 Game 中不响应；物理激活语义承接阶段 1（首个非 START/SELECT 操控输入）。
2. **玩家动作**：10 态 `PlayerAction` 的进入/退出/逐帧顺序：Standing/Running/Jumping/Rolling/AimingUp/JumpingAimingUp/Dead/Exploding；EnteringDoor(5)/Elevator(9) 仅保留枚举格，S1 不产生（S2）。
3. **物理**：Q8.8 积分器、水平/垂直加速度与限幅、重力、变高跳、逐像素位移、8px 对齐碰撞门、`tile>=0xA0` 阻挡、撞顶半速反转（不清 AccelY）、落地清 AccelY、水平碰撞停速（非滚球：旧 `CheckStopHorzMvmt` 调 `SetSamusStand` 清横向；滚球：仅终止环、保留已积分速度/加速度，直至无左右输入才清，见 `handler.rs:1506-1557`）；滚球/上指/空指的物理分支；`apply_damage` 击退注入。
4. **受击/能量/无敌**：`apply_damage(amount_bcd: u16, source: DamageSource)` 语义入口（`DamageSource::{EnemyBody{same_column: bool, from_left: bool}, EnemyProjectile{from_left: bool}, SkreeProjectile{same_column: bool, from_left: bool}}`；伤害源调用方属 S2/S3，S1 提供入口+单测）；BCD 扣血规则；Varia 半伤（gear bit `VARIA=0x20`）；受击 i 帧 50 帧（`$0070←50`）逐帧递减、击退初速（`speed_y=-3`、`accel_y=56`）、推速按 pre-dec 无敌帧 `a=delay>>4` 得 3→2→1→0（`delay<3` 时仅 `accel_x==0` 才写 `speed_x=0/±a`）、闪烁 quirk（旧 `$0077←$0073`；`EnemyBody`/`EnemyProjectile` 置 `$73=0xFF`（bit7→flicker=true），`SkreeProjectile` 置 `$73=same_column?0:1`（bit7=0→flicker=false）；`flicker` 且偶 `FrameCount`）；低血蜂鸣条件；`HealthChange` 区值表（BCD u16：Brinstar 0x0080 / Norfair 0x0100 / Kraid 0x0200 / Tourian 0x0300 / Ridley 0x0240）作为常量供伤害源使用。
5. **死亡/爆炸**：`health→0` 判死（旧 `SubtractHealth` 的 BCD 判据：`zero_health = (r0 & 0xF0) == 0 && r1 == 0`（低字节高半字节为 0 且高字节为 0，故 BCD 值 <0x10 也算死 quirk），或高字节借位 `borrow2`）；`Dead(7)` 25 帧（旧 `ObjectCounter` 0..0x19）→`Exploding(8)` 40 帧→`SetTimer(4,4)` 语义回调（`GameOverRequest`，流程属 S5）；死亡期间不受伤、不响应操控输入。
6. **武器**：
   - 光束：普通（长束 gear `LONG_BEAM=0x04`：`CheckBulletStat` 跳过 DieDelay 递减（子弹不因寿命消失），并置 `has_beam_sfx|=0x80`（音频语义位，S6 消费））、波束（`WAVE_BEAM=0x40` 且非导弹模式→status 2）、冰束（`ICE_BEAM=0x80` 且非导弹模式→status 3、`has_beam_sfx|=1`）；判定顺序与互斥按 §4.5。
   - 导弹：`MissileToggle` 模式；`SearchOpenSamusProjectileslot` 只在 `missile_mode==false` 或找到的空槽为槽 0 时返回“可开火”；因此导弹模式下槽 0 被占（首空槽为槽 1/2）时整次开火退出（**不落普通/波/冰弹、不消耗**；见 §4.5 的 R-WM 与【2026-12-17 更正】）；仅首空槽为槽 0 时发导弹；`MissileCount` 递减、归零退出模式、`SelectSamusPalette` 语义（颜色呈现属 S6/呈现层，仅保留状态切换）；`DieDelay=0xFF`。
   - 炸弹：`gear BOMBS=0x01` + FIRE 沿 + `speedY==0` + `onElevator==0` + 空槽（D/E/F 顺序）→放置；倒计时（仅奇数帧减少 `DieDelay` 0x18→0）→爆炸 5 相位炸瓦；可炸瓦 Brinstar `[0x80,0x98)` / 其他非 Tourian 区域 `[0x70,0x98)`（`0x98–0x9F` 不炸；S1 起始房仅实现 Brinstar 阈值，其他区阈值/门 0x4E 归 S2）；`BombExplode` 槽保持到动画 `FrameNone` 后下一 tick 清槽（S1 固定模型 22 tick，见 §4.5）。
   - 投射物：3 槽语义等价 `Projectile` 值对象（不暴露机器布局）；状态：`Empty/NormalBeam/WaveBeam/IceBeam/Exploding/BombPlaced/BombCountdown/BombExplode/Missile`；出屏清槽、撞瓦爆炸、撞敌引爆、波/冰穿瓦规则按 ROM（`DIVERGENCES 0xD522` 校正，见 §4.5 与 §7）。
   - 瓦片破坏结果是 S1 模拟输出（`Sim::destroyed_tiles()` 语义集合/列表，纯函数测试）；不改变 `RoomLayout` 持久化/呈现（S2）。
7. **新生命初始化**：`Player::reset_to_new_life()` 语义（位置 (128,176)、health=300、`facing=Right`、速度/弹槽/能力/受击状态清零、输入锁与阶段 1 `new_ready` 一致），供 S5 调用。

> 【2026-12-20 更正】玩家横向 8px 查撞在 `x` 环绕 256 且横向滚屏（`ScrollDir` 左/右）时须翻转名表页读取另一页的 `RoomLayout`（旧 `object_check_move_left/right` 语义，证据：`crates/legacy-core/src/samus/physics.rs:1406-1437,1492-1523`）。S1 初版 `try_move_left/right` 只查当前页，导致 `s4-item-pickup` 自然路线在 f999 穿过左墙；Task8 已在 `crates/game-core/src/player.rs` 补 `RoomCollision`、`tick_with_other_layout`、跨页 `check_move_horizontal_door` 与单测 `horizontal_wrap_collision_checks_other_page_layout`，`Sim` 传入 `other_layout`（证据：`docs/findings/stage4-slice4-items-progress.md` §3）。

### 1.2 不在范围（各归切片）

- S2：滚动/相机/房间切换/门/电梯/加载；瓦片破坏的持久化/绘制；HUD；`world.room` 逻辑化。
- S3：敌人 AI/动画/攻击/敌弹生成/敌人受伤与死亡、`enemy_hit`/`enemy_killed` 敌人侧语义；S1 只提供投射物-敌人命中判定入口（`player_hit_enemy` 语义接口/查询）不引入敌人状态。
- S4：道具生成/拾取/掉落/能力写入与计数规则、地图/存档。
- S5：密码/Continue/Intro/结局/`PrepareGameOver`/Title 重开。
- S6：音频（S1 只保留 `sfx_triggered` 语义与 `HasBeamSFX`/SFX 状态位等价模拟，不写 APU）。
- 阶段 3 现代化特性与 UI。

### 1.3 切片完成判据（出口）

1. §6 契约扩展（字段/事件/`provisions`/场景/工具）实现，`pytest tools/tests/test_contract_*.py` 全绿；`run.py check` 通过且 `mapping_version` 已按新清单重算。
2. 新增 `s2-s1-*` T2 场景在 `--kernel modern` 下 `run.py run <id> --kernel modern --runs 3` 全 `match`（无 not_covered/diverge/error）；既有 s1-* 4 场景与阶段 0 场景在按新 `mapping_version` 重采 oracle 后回归结果不变（`status`/`first_divergence`/`not_covered`/观察值不变；流 sha 因 header `mapping_version` 变化须记录新值并在 findings 说明）；legacy 11 场景语义结果不变（`player_shot` 计数不变）。
3. 门禁：`cargo test --workspace` 全绿并更新 `rust_test_count` 基线（只升不降，带说明）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（PASS=26 为阶段 1 收口后基线；阶段 0 历史读数 PASS=25，勿混；无新增 FAIL；SKIP/TOLERATED 为既有项并如实披露）；`architecture-boundary` strict=0、legacy 基线不增；`dependency-direction` 0 违例；`gates/cli.py l4` 不回退（如实记录）；`gates/cli.py all` 的既存失败如实披露不扩增。
4. 每个 WP 独立 verifier `verdict=pass` 记录入 `docs/findings/stage2-slice1-player-weapons.md`；切片出口另派 `v-stage2-s1-exit` 按本 §1.3 与 §8 逐条复核。
5. 旧核心 `crates/legacy-core` 不改；`docs/design/legacy-retirement-ledger.md` 按实测更新 S1 项；新内核公共 API 不破坏旧核心 1553 测试与 legacy 路径。
6. T1 any%（`t1-any-6725m` 整片 28,690 帧）与 S1 可达子集：如实记录 oracle 输入路径与第一分歧，不伪造通关；S1 未到结局的缺口登记在 findings/规格。
7. 文档同步：本规格状态、开发规划进度、findings、计划勾选；未实现项不得写成完成。

## 2. 架构与边界

| crate | S1 职责 | 依赖 |
|---|---|---|
| `game-domain` | 语义类型扩展：10 态 `PlayerAction`、`Facing`、`Position`、`Health`（语义能量）、投射物/武器/伤害值对象、扩展 `GameEvent`、`AbilitySet` 复用；无 NES 地址/字节面 | 无 |
| `game-core` | 玩家状态机/物理/受击/死亡/输入解码/武器/投射物/炸弹/`Sim` 组合；确定性、无 I/O、无 `std::env::var*` | `game-domain`、`game-data`（只读：房间瓦片/区域/砖块表） |
| `game-shell-pc` | `--kernel modern` 接线：契约投影、`ScenarioSpec.provisions` 应用、`--contract-provision` 等显式参数；legacy 路径不变 | 既有 |
| `tools/contract/*` | 契约字段/事件/`provisions`/场景扩展、oracle 检测器、校验与测试 | 既有 |
| `game-render*` | 阶段 2 后续切片扩展；S1 不新增呈现要求（投射物/炸瓦呈现属 S2） | 既有 |

硬规则（继承宪章 §3.4 与阶段 0/1 约束）：
- `game-domain`/`game-core`/`game-render` 目录（strict）零架构门禁命中：不得出现 24 个禁用 NES 标识符（含 `ppu`、`vram`、`zeropage`、`bank`、`pulse` 子串等——注意 `impulse` 会命中 `pulse`）与 0x 地址区间字面量；常量用具名语义值/十进制整数（新地址只在 `game-shell-pc`/`tools/contract` legacy 目录中出现）。
- 不读时钟/环境/随机；不出现 `std::env::var*` 行为开关（`no-env-hooks`）。
- 旧核心冻结：不修改 `crates/legacy-core`；新内核不得依赖旧核心（`game-core` 依赖中不得出现 `legacy-core`）。
- 契约 v1 向后兼容：新字段/事件标 `since: "s2"`；`schema_version` 保持 `presentation-contract-v1`；旧场景未声明的新字段/事件不输出；`validate_stream` 忽略额外字段/未声明事件原则不变。
- T2/T1 判据不放宽；先取证再改规格再改代码，禁止试错修比较器/阈值。

## 3. 领域模型（语义）

### 3.1 玩家

```rust
pub enum PlayerAction {
    Standing,        // 0
    Running,         // 1
    Jumping,         // 2
    Rolling,         // 3
    AimingUp,        // 4
    EnteringDoor,    // 5（S2 才产生）
    JumpingAimingUp, // 6
    Dead,            // 7
    Exploding,       // 8
    Elevator,        // 9（S2 才产生）
}
```
- 状态字节映射（旧 `$0300`）：`0..=9` 对应上表序号；`0x14..=0x18`（`SamusInit`/`SamusIntro` 淡入期过渡值）、`0xFF`（`sa_Begin` 哨兵）、旧 `go_samus_handler` 的 bit7 置位值均按旧核心等价语义为 `Standing`；其余值→`"other"`。新内核 `PlayerAction` 值守恒在 10 态内，impl 不产生 `"other"`（边界映射函数：0..=9 按序号、0x14..=0x18/0xFF/bit7→Standing、其他→"other"；需边界测试 0x14/0x18/0xFF/0x80）。契约投影 `player.action` 字符串：`standing/running/jumping/rolling/aiming_up/entering_door/jumping_aiming_up/dead/exploding/elevator`；`player=None`（Title/进入过渡）默认投影 `standing`（旧 RAM 0 即对应 Stand，与 oracle 一致）。
- 字段：`action: PlayerAction`、`facing: Facing{Left,Right}`、`position: Position{x:i32,y:i32}`、`health: Health{energy:u16}`（语义 0..999，BCD 值见 §5.2）、速度/加速度/子像素/`jump_displacement: i16`/`max_speed_source`/`gravity_accel`（高跳 18、普通 24）/`physics_active`；受击/无敌：`invulnerable_frames: u8`（初始 0，受击置 50）、`knockback_dir: Option<Facing>`、`knockback_flicker: bool`（旧 `$77` bit7）、`low_health_beep`（语义标志）；死亡计时 `death_frame_counter`、`on_elevator: bool`（初值 false；S1 不产生 Elevator、恒 false，但炸弹门仍按字段求值）。

> 【2026-12-19 更正】阶段 2 S4 将能量语义范围扩展为 0..=9999（四位 BCD）：0 罐满血 999、6 罐满血 6999（999+1000×罐数），`health_raw` 按四位 BCD 编码（6999→0x6999）。S1 所有 <1000 行为与 `provisions.health` 的 0..=999 边界保持不变；见 `docs/spec/stage4-slice4-items-progress.md` §4.5。

- 能力集：复用 `game_domain::AbilitySet`（MORPH_BALL=bit0、MISSILES=bit1、BOMBS=bit2、ICE_BEAM=bit3、WAVE_BEAM=bit4、LONG_BEAM=bit5、HIGH_JUMP=bit6、VARIA_SUIT=bit7、SCREW_ATTACK=bit8）。与旧 `$6878` gear 字节的映射（【2026-12-17 口径澄清】方向拆分：语义→gear 的 `Player::gear_from_abilities()` 位于 `game-core`，为 strict 内唯一 gear 位映射（十进制/位移/查表，不写 hex 地址）；gear→语义 `abilities_from_gear()` 与 `provisions`/BCD 边界转换位于 `game-shell-pc`；两侧映射必须互为表内位的一一对应，`tests/contract` 钉住；A 级证据）：
  | 语义能力 | gear 位 | 语义能力 | gear 位 |
  |---|---|---|---|
  | MORPH_BALL | 0x10 | BOMBS | 0x01 |
  | HIGH_JUMP | 0x02 | LONG_BEAM | 0x04 |
  | SCREW_ATTACK | 0x08 | VARIA_SUIT | 0x20 |
  | WAVE_BEAM | 0x40 | ICE_BEAM | 0x80 |
  - MISSILES 无 gear 位：由 `max_missiles>0 || missiles>0` 表达（契约不观测 derived abilities，只观测 `player.gear` 原始字节与 count）。
- `Player::reset_to_new_life()`：初始 `Standing`、`facing=Right`、位置 (128,176)（起始房间语义，阶段 1 已验）、health=300、速度/加速度/子像素清零、`physics_active=false`、`on_elevator=false`、`abilities=empty`、`missiles=0`/`max_missiles=0`/`missile_mode=false`、弹槽空、无敌/击退/计时清零；对应旧 `SamusInit`+`SamusIntro` 到 `sa_Begin` 的语义初态（S5 负责调用时机与流程）。

### 3.2 投射物/武器/炸弹

```rust
pub enum ProjectileState {
    Empty, NormalBeam, WaveBeam, IceBeam, Exploding,
    BombPlaced, BombCountdown, BombExplode, Missile,
}
pub struct Projectile { pub slot: u8, pub state: ProjectileState, pub position: Position, pub velocity: (i32,i32), /* 语义字段 */ }
```
- 3 个语义槽（0..=2），对应旧槽 0/1/2（`$03D0/$03E0/$03F0`）。`WeaponSystem` 另持有 `has_beam_sfx: u8`（旧 `$061F` 语义：bit0=冰束、bit7=长束；仅音频 S6 消费，不进契约）与 `missile_mode: bool`（与 `Player.missile_mode` 同步）。状态语义：
  - 旧状态 1（普通弹，向前/向上；长束 gear `LONG_BEAM` 使 `CheckBulletStat` 跳过 DieDelay 递减、子弹不因寿命消失；`has_beam_sfx` 仅音频语义位、不参与物理/契约）→`NormalBeam`
  - 2→`WaveBeam`；3→`IceBeam`；4（子弹/导弹/波/冰命中后的爆炸播放状态）→`Exploding`；5、8→`BombPlaced`（旧 `wa_LayBomb=8` 与未用 5 归并）；6、9→`BombCountdown`；7、10→`BombExplode`；11→`Missile`；0→`Empty`。
- 炸弹破坏瓦片结果：`DestroyedTile{x:u8,y:u8}` 语义集合 `Sim::destroyed_tiles()`（按爆炸发生顺序追加、去重），S1 纯函数/单测覆盖；不修改 `RoomLayout`，不进入 T2 契约（S2 世界/呈现）。
- 投射物-怪物命中接口：S1 提供 `PlayerProjectile` 命中判定查询（语义：与给定敌人包围盒重叠时返回命中）供 S3 调用；S1 不实现敌人状态。S1 场景不依赖敌人。

### 3.3 输入意图

- `InputIntent { held: Buttons, changed: Buttons, retrig: Buttons }` 属 `game-domain` 语义值对象；`InputDecoder`（`game-core/src/input.rs`）每 tick 生成（等价旧 `ReadJoyPads`；`Buttons` 语义字段 shoot/jump/select/start/up/down/left/right，旧位序 A/B/Select/Start/Up/Down/Left/Right）：
  - 若 `new != old`：`changed.shoot = new.shoot`；其余键 x：`changed.x = new.x && !old.x`（等价旧 `((old & !0x40) ^ new) & new`：B 位在 old 中被屏蔽，故其它键变化时按住的 B 也在 changed 中）；`retrig = changed`；`retrig_delay = 32`。
  - 否则（`new == old`）：`changed = 0; retrig = 0; retrig_delay = retrig_delay.wrapping_sub(1); if retrig_delay == 0 { retrig = new; retrig_delay = 8 }`
  - `old = new`。状态跨 Title→Game 连续维护（从 `Sim::new` 起每 tick 更新；初始 `old=0, retrig_delay=0`）。
- `Buttons` 位定义（语义）：`right,left,down,up,start,select,shoot,jump`；解码器把旧 8 位映射到语义 `Buttons`（不暴露地址）。
- 物理激活：承接阶段 1 口径——首个 `held` 含非 START/SELECT 操控位（right/left/down/up/jump/shoot）的 tick 起 `physics_active=true`；未激活前玩家输入不改变动作/位置。窗口 START/SELECT 不激活。
- `START` 在 Game 中不产生玩家/武器行为（流程输入属 S5）；`SELECT` 在 Game 中只参与导弹模式切换（§4.5/§4.6）。

## 4. 模拟规则

> 旧核心函数是逐帧行为的规范来源。以下列出阶段 1 未覆盖的 S1 规则要点；未列出的动画帧、音效标志、`anim*` 状态只在与物理/事件/契约交叉时保真实现，不进入 T2 字段。

### 4.1 动作状态机（R-PA）

- **R-PA-1（Standing）**：无操控输入保持；有方向/上沿：按旧 `SamusStand`——输入掩码 `held&(down|left|right)`，若为 0 则看 `changed&up`（旧核心首部 `set_samus_stand_no_footstep` 已按 `held.up` 置 status=4/AimingUp，见下）；`bit_scan` 得 0(right)/1(left)/2(down)/3(up)（掩码 0 则保持 Stand）：bit0/1 写 `facing` 并置 Running；bit2 尝试进入 Rolling（经 `SetSamusRoll` 条件：具备 MORPH_BALL 且 `accel_y==0`，否则回 Standing）；bit3→AimingUp；之后同 tick 执行新状态的入口。`changed.jump`（且激活）→Jumping（`SetSamusJump`：`speed_y=-4`+加速度、`player_jumped` 事件、本 tick 不位移，见阶段 1）；`(changed|retrig)&shoot`→开火链路（§4.5）；`held.up` 且无方向→AimingUp（含无 `changed.up` 边沿，见下）；`held.up` 时落地/停步通过 `settle_to_stand` 回到 AimingUp（旧 `set_samus_stand_no_footstep` 语义：若 `held.up` 则 status 4/AimingUp 否则 Standing）。
  > 【2026-12-17 更正（v-wp22-player B2 证伪）】原文此处曾写“`changed.up` 且无方向→AimingUp”，误漏旧 `SamusStand` 首部行为：`crates/legacy-core/src/samus/handler.rs:1309` 在 `joy & !(SELECT|START) != 0` 时调 `set_samus_stand_no_footstep`（`:1223-1247`），后者在 `JOY1_STATUS & UP != 0` 时即置 `status=4`/`anim_reset=index=0x27`；尾部分派 `st<5` 的 `4 => SetSamusPntUp`（`:1344-1354`）。因此 Standing 下**按住 `UP`（无 `changed.up` 边沿）也进入 AimingUp**；旧核心 Manager 探针（`JOY1_STATUS=UP, JOY1_CHANGE=0, samus_stand`）实得 `status=4/anim_reset=0x27`。`changed&up` 只是输入掩码为 0 时的附加分支（`changed.up` 蕴含 `held.up`，行为由 `held.up` 决定）；`held.down` 且不能滚（无 MORPH/空中）时掩码 bit2 覆盖后 `SetSamusRoll` 失败回 Standing。
- **R-PA-2（Running）**：地面：按住左右 → 加速（`accel_x=±48`、地面限幅 24 Q8.8）与转向（方向反转时按旧 `SetSamusRun` 规则；`facing` 更新）；无左右 → `settle_to_stand`；空中子态（跑跳后仍 Running）按旧 `SamusRun` 的空中分支（无新 `player_jumped` 事件；落地按旧规则回地面/Stand）；`changed.jump` 地面→跑跳（`speed_y=-4`、`accel_y`/`max_speed_air=18`；不产生 `player_jumped`；动作保持 Running）；UP 按住只影响动画不改变动作/物理；空中开火方向按旧 `samus_jump_check_fire` 的动画位判（`anim_reset_index==0x35`→向上，否则向前；空中径仅「上升且 disp>=0x20 且 held.up」写 0x35，且上升末段写下的 0x35 在下落 `disp>=0x18` 期间保持（该窗口 B 仍向上），`disp<0x18` 转 Jump 后才横射）；`(changed|retrig)&shoot` 开火。
- **R-PA-3（Rolling）**：进入条件见 R-PA-1（Stand + DOWN 或 AimingUp + DOWN；具备 MORPH_BALL 且 `accel_y==0`）；`SetSamusRoll` 仅在这些条件满足时生效（否则回 Standing）。滚球物理/碰撞盒按旧 `SamusRoll`+`physics.rs`：保持滚动、方向加速/减速、空中滚落、`object_check_move_up` 起身探测（`y - radius - 8` 测试点、8px 门、临时半径 `radius+8`；成功则 `y-=11`、`settle_to_stand`（UP 仍按则 AimingUp））；B 放置炸弹（R-WBOMB）；受击/死亡照常。滚动中不发射光束（B 只放炸弹），UP/A 的起身判定按旧 `SamusRoll`：`(changed.up||changed.jump) && !held.down` 尝试起身。
- **R-PA-4（AimingUp/JumpingAimingUp）**：Standing 按 UP 或被 `settle_to_stand` 带入 →AimingUp；左右→Running（带 UP 的 Run）；DOWN→Rolling 条件同上；`changed.jump`→JumpingAimingUp（`SetSamusJumpPntUp`：起跳 `speed_y=-4`、`accel_y=18`）；shoot→开火（地面 AimingUp 按 held.up 向上，否则向前）；松开 UP→Standing。Jumping 中 UP 按住→JumpingAimingUp（`anim` 0x35 语义；保持到落地）；空中开火按旧 `samus_jump_check_fire`：当前 `anim_reset_index==0x35`→向上，否则向前（**不读 held.up**：JumpingAimingUp 松开 UP 后 B 仍向上直到落地；Running 空中仅「上升且 disp>=0x20 且 held.up」写 0x35，该 0x35 在下落 `disp>=0x18` 期间保持（B 仍向上），`disp<0x18` 转 Jump 后才横射；无空中向下射击——`shooting-aim-bugs`）；落地按旧 `samus_jump_tail`：若 state 6 先经 PntUp 再落到 Stand/AimingUp（UP held）——该 quirk 语义保持（`JumpingAimingUp` 落地后动作由 `settle_to_stand` 决定）。
- **R-PA-5（Dead/Exploding）**：死亡进入即 `action=Dead`、`player_died` 事件（当 tick 仅触发一次）；不响应输入/开火/跳跃/移动，不受伤；`Dead` 计时 25 帧（旧 `ObjectCounter` 到 0x19）→`Exploding`（`animDelay=40`/40 帧）→结束时请求 `SetTimer(4,4)` 语义（`Sim::outcome` 返回 `GameOverRequest` 或等价，S5 消费）；不产生其他事件。受击 i 帧/无敌与死亡态交互按旧 `CheckHealthStatus` 顺序。
- **R-PA-6（动作顺序）**：每 tick 玩家 handler 顺序按旧 `samus_handler`（物理与动作入口尾部派发顺序保持：Stand→Run/Jump/Roll/PntUp 同 tick；Run 地面变向/起跳/停步的顺序；Jump tail 的 UP/开火/落地顺序）。转换规则实现时逐函数对照旧 handler 的等价测试；`player.action` 记录 tick 结束后的动作。

### 4.2 物理（R-PH）

- 继承阶段 1：水平 accel ±48、地面限幅 24、空中 18、重力 24、下落加速 26（如旧）；跳初速 -4；钳位 [-6,+5]；变高跳 `speed_y<0 && jump_displacement>=32 && !held.jump`（已在阶段 1 验证）；`jump_displacement` 逐像素 ±1、落地不清；半宽 4/半高 15（滚球时按旧 handler 半径切换/偏移）；8px 对齐门；`tile>=160` 阻挡；撞顶半速反转不清 AccelY；落地清 AccelY。
- 滚球碰撞/物理按旧 `SamusRoll`/`physics.rs` 逐条实现（半径变化、起身测试、滚球加速度/上限、空中滚落）。
  > 【2026-12-18 更正（阶段 2 S1 Task 7 实测，A 级证据）】滚球进入判定发生在旧 handler 的**物理之后**：旧 `SamusStand`（`refs/m1disasm/SRC/prg7_engine.asm:CC36`）先按输入把目标 status 置 3，再 `jsr SetSamusData`（含 `vert_accelerate`/落地），最后由尾 `JumpEngine` 调 `SetSamusRoll`（`:D0B5`：须 `SamusGear & gr_MARUMARI(0x10)` 且 **`SamusAccelY==0`**，否则 status=0 回 Standing）。因此 `new_ready()`（y=176）首个激活 tick 按住 DOWN 时，物理先令 `accel_y!=0`，该 tick 仍 Standing；落地（accel_y 被碰撞清零）后下一 tick 才进入 Rolling（oracle `s2-s1-bombs` f802–806 `$0300=0` Standing y176→177、f807 `$0300=3` Rolling）。实现 `tick_standing`/`tick_aiming_up` 的 Rolling 目标须在 `step_physics` 后复查 `can_enter_roll()`，不满足回 Standing/Stand（证据与帧表见 `docs/findings/stage2-slice1-player-weapons.md` Task 7 节）。`tick_aiming_up` 的 DOWN 分支同理。> 【2026-12-18 B1 复核文字更正】本句早期“落地后下一 tick 才进入 Rolling”的表述不精确（见下条）：正确为 f802–806 物理下探 Standing（y176→177）、物理落地清 `accel_y` 的当帧 f807 同帧尾 `SetSamusRoll` 通过即 Rolling；以本条 B1 更正及 findings §7.1 为准。
  > 【2026-12-18 更正（v-wp24-scenarios B1 证伪）】上面「Rolling 目标改物理后复查 `can_enter_roll()`」表述易被实现为目标选择阶段预筛 `can_enter_roll()`（本 Task 7 初版 `tick_standing`/`tick_aiming_up` 即如此，导致落地前 `accel_y!=0` 的 tick 目标被判成 Standing、物理落地后后置门不执行，滚球晚 1 帧：oracle f806 Standing/f807 Rolling，impl f807 Standing/f808 Rolling；bombs 初版检查点跳过 807/808 未捕获）。正确实现：**DOWN 目标无条件置 Rolling**（与 ROM 先把 status 置 3 一致），只由 `step_physics` 后的 `can_enter_roll()` 后置门决定保留 `set_roll_pose` 或回退 `Standing+ANIM_STAND`；`tick_aiming_up` 的 DOWN 分支同样无条件目标 Rolling + 物理后后置门，不得在目标选择时预判 `MORPH/accel_y`。`s2-s1-bombs` 检查点增 `807,808` 钉住落地帧。
- 岩浆：按旧 `lava_and_move_check`/`vert_integrate` 的几何条件（`scroll_dir` 影响 `y>=0xD8` 判定属 S2 滚动；S1 静态房间 y<0xD8 基本不可达，定义 `LavaRule` 接口 + 无滚动路径常量实现，登记 S2 集成缺口）。
- 受击击退物理：`apply_damage` 写入 `speed_y=-3(speedY=FD)`、`accel_y=56(0x38)`、`knockback_dir`、`knockback_flicker`（旧 `$77` bit7 语义，见 §4.3）；每帧按旧 `CheckHealthStatus` 顺序递减无敌与推速。
- 不滚动/不换房：继续沿用阶段 1 `defer_if_load_consumed` 已记录的 3px 偏差边界；S1 场景不得触发滚动/房加载；不得用比较器/容差掩盖。

### 4.3 受击/能量/无敌（R-DM）

- `Player::apply_damage(amount_bcd: u16, source: DamageSource)`（语义入口；`DamageSource::{EnemyBody{same_column: bool, from_left: bool}, EnemyProjectile{from_left: bool}, SkreeProjectile{same_column: bool, from_left: bool}}`，伤害源调用方属 S2/S3，S1 提供入口与单测；`amount_bcd` 为 BCD 编码 u16，区值表见下，对应旧 `HealthChange` 双字节 `$006E/$006F`）：
  1) 若 `action` 为 `Dead`/`Exploding` → 忽略并返回（旧 `IsSamusDead` 判 status∈{7,8,0xFF}；0xFF 仅为旧淡入期 Begin 哨兵，新内核 `PlayerAction` 不产生 0xFF，等价语义覆盖 Dead/Exploding；S2/S3 调用方按本规格 `PlayerAction` 边界解释）。
  2) 若 `invulnerable_frames > 0` → 忽略并返回（受击无敌 i 帧门；旧碰撞循环层门）。
  3) Varia：若 `abilities` 含 `VARIA_SUIT`（旧 `gear & 0x20`）→ BCD 半伤：`lo = amount_lo >> 1; hi = amount_hi >> 1; if amount_hi & 1 != 0 { lo = 0x4F.wrapping_add(lo).wrapping_add(1) }`（旧 `subtract_health` 半伤算法；结果直接作为扣减量，不再移位）。
  4) BCD 扣血：`(r0, borrow0) = bcd_sub(health_lo, lo); (r1, borrow1) = bcd_sub(health_hi, hi.wrapping_add(borrow0 as u8))`；`health = r0 | (r1 << 8)`。判死：`zero_health = (r0 & 0xF0) == 0 && r1 == 0; dead = zero_health || borrow1`（旧 `subtract_health`：低字节高半字节为 0 且高字节为 0——故 BCD `health < 0x10` 的 quirk 也算死；或高字节借位）。
  5) 若死：`health = 0`、进入死亡（`action=Dead`、`death_frame_counter=0`、`player_died` 事件一次；旧 quirk 仍写入 `speed_y=-3`/`accel_y=56` 等受击字段，但 Dead/Exploding 期间物理与输入不生效）；死径不清 `HealthChange` 语义（入口参数已携带，无独立残留）。
  6) 若非死：受击反应（旧 `CheckHealthStatus`；`$77←$73`，方向/闪烁按 source 三源）：`invulnerable_frames = 50`（`$0070=0x32`）；`EnemyBody{same_column, from_left}` → `knockback_dir = Some(if from_left { Right } else { Left })`（同列**仍保留方向**：旧身体碰撞不写 `$73`，`$72=(is_hit&0x08)>>3` 字面取 `dist_hi` bit0；bit0=0→推左为旧行为）、`knockback_flicker = true`（`$73` 每帧入口重置 0xFF → `$77` bit7 置位）；`EnemyProjectile{from_left}` → `Some(if from_left { Left } else { Right })`（旧 `(dist_hi^3)<<3` 反相：源在左→推左）、`knockback_flicker = true`；`SkreeProjectile{same_column, from_left}` → 同列时 `knockback_dir = None`、否则 `Some(if from_left { Right } else { Left })`（旧 `$73 = if same_x {0} else {1}`），`knockback_flicker = false`（bit7=0）；`speed_y = -3`（旧 `$0308=0xFD`，不写分数部分）、`accel_y = 56`（`$0314=0x38`）；清 `HealthChange` 语义；低血蜂鸣标志按旧 `CheckHealthBeep` 语义设置（音频 S6）。
- 每 tick 无敌/击退衰减（旧 `check_health_status` Lx006，物理链内）：`delay = invulnerable_frames`；若 `delay != 0`：`invulnerable_frames = delay - 1`；若 `knockback_dir` 为 `Some(dir)`：`a = delay >> 4`；若 `a < 3`：`accel_x != 0` 时**跳过**推速写入（`skip`）；否则写 `speed_x` 整/分数=0 并继续；若未跳过：`speed_x = if dir == Left { -(a as i8) } else { a }`（旧 `$72==0` 取负=推左、`!=0` 推右）；speed_x 的分数部分不被写（保留原值）；`knockback_flicker && (FrameCount & 1) == 0` 时闪烁语义（`animDelay=0`、`animFrame=0xF7`，仅视觉）；随后 `check_health_beep` 语义。无受击时 `knockback_dir=None`；无敌计数仍逐帧递减至 0。
- 伤害源与 `HealthChange` 区值表（BCD u16，作为 `amount_bcd` 常量供 S2/S3 调用方使用）：Brinstar 0x0080 / Norfair 0x0100 / Kraid 0x0200 / Tourian 0x0300 / Ridley 0x0240。Tourian type 0/1 免疫 bit4 门按 ROM 证据作为 S3 伤害源门禁（S1 不含调用方；旧 Rust 缺口登记不照搬错误）。
- 岩浆伤害：几何（`y>=0xD8` 与 `scroll_dir` 关系）与 `LavaAndMoveCheck` 时序属 S2；S1 不将岩浆纳入 `DamageSource`，缺口登记于 findings；字段语义（无敌/击退等）与上列一致，S2 接入时补测试。
- 契约观察：`player.health`（BCD u16le raw）、`player.invulnerable`（`$0070` 非零）、`player_damaged`/`player_died` 事件。

### 4.4 死亡/爆炸（R-DT）

- 判死→`Dead`（`action=Dead`；`player_died` 事件）；`Dead(7)` 持续 25 帧（旧 `ObjectCounter` 0→0x19，爆炸动画帧）→`Exploding(8)`（旧 `animDelay=0x28`/40 帧）；结束请求 `SetTimer(4,4)` 语义回调（`Sim::outcome = GameOverRequest`）；期间 `player.action` 反映状态，其他行为静止；死后不受伤。
- 死亡时仍写入击退初速等旧核心 quirk 值（`speedY=FD`/`AccelY=38` 按旧顺序），但物理/输入不生效。
- `reset_to_new_life` 见 §3.1。

### 4.5 武器与开火（R-WB/R-WM）

- 开火触发：`(changed|retrig)&shoot`（B 沿或连发），且动作/物理激活允许；每次触发一次 `FireSamusProjectile` 等价流程；找不到空槽→无动作（不产生事件、不消耗）。方向：地面（Standing/Running 地面/AimingUp/PntUp）`held.up` →向上（`fire_upwards`）否则向前（`fire_forwards`）；空中按当前动画位（`anim_reset_index==0x35`→向上，否则向前，不读 held.up；见 R-PA-2/4）；空中按 `DOWN+B` 不会向下（同旧 ROM/`shooting-aim-bugs`）。开火/放置判定由 `Player::tick` 在**旧 handler 相位**（本 tick 任何 `set_samus_data` 位移之前）求值：捕获 `origin = self.position`（位移前位置）、`facing`（**开火判定发生时的朝向**：旧 `samus_run` 地面径在转向写 `SAMUS_DIR` 之前开火，同 tick 后续转向不得改变该请求；其它动作按其 handler 顺序在各自转向后/无转向时取当时 facing），并仅当动作/派发为 Rolling 路径时求值炸弹放置门（旧 `check_bomb_launch` 只在 `samus_roll` 调用；**Standing+DOWN+B 同 tick 照常按 R-PA-1/§4.5 开火（若具备 MORPH_BALL 且 accel_y==0 则随后进滚球），但不产生放置请求（旧 check_bomb_launch 不在 Stand 路径）**）：`abilities` 含 BOMBS、**物理前** `speed_y == 0`、`!on_elevator`；返回 `FireRequest { direction, facing, origin }` / 门真时 `Option<PlaceBombRequest { origin }>` 意图；`Sim` 在玩家 tick 后只把请求交给 `WeaponSystem`（`Player` 不持有 `WeaponSystem`，见 §4.6）。新弹/炸弹的初始位置用 `request.origin` 加旧偏移表，速度/偏移方向用 `request.facing`，不用 tick 结束后的 `player.position`/`player.facing`；`WeaponSystem::place_bomb` 不重查 post-tick `speed_y`/`on_elevator`（门已由请求存在性固化）。
- **普通/波/冰**（`fire_forwards`/`upwards`）：
  - 空槽按 0,1,2 顺序找 `Empty`；找到后初始化：`status=NormalBeam`（旧 1）、`radius=2`、`DieDelay=0x0C`；
  - 波束：若 `abilities` 含 `WAVE_BEAM` 且 `!missile_mode` → `status=WaveBeam`（旧 2）、`WaveDir`（向前按 dir，向上=2）、`InstrTimer=0`、SFX 语义位；
  - 冰束：若 `abilities` 含 `ICE_BEAM` 且 `!missile_mode` → `status=IceBeam`（旧 3）、`has_beam_sfx |= 1`（旧 `HasBeamSFX|=1`）；`apply_wave_beam` 先于 `apply_ice_beam`，两者同时满足时后写的 Ice 覆盖 Wave（按旧顺序，测试钉死）；
  - 长束：若 `abilities` 含 `LONG_BEAM` → `has_beam_sfx |= 0x80`（旧 `HasBeamSFX|=0x80`）；寿命规则由 ROM `CheckBulletStat` 的 `gear&0x04` 直接跳过 DieDelay 递减，不依赖 `HasBeamSFX`（旧 spec 该句已更正）；
  - 导弹分支见 R-WM；若不走导弹分支则普通/波/冰按上；
  - `speed`：向前 `speed_x=±4`（按 facing，右 +4）、`speed_y=0`；向上 `speed_x=0`、`speed_y=-4`；`onScreen=1`；位置起点按旧偏移表（向前 `(status*2|dir)&3 → [0x0C,-0x0C,0x08,-0x08]`、`y-6`；向上 `x±1`、`y-20/-16`（按 `status&1`））；SFX 语义位（普通弹→SFX 0x10 等）只保留内部标志；
  - 事件按 §5.2：`player_shot` 保持旧 0→非 0 兼容语义；新增 `player_beam_fired`（0→{1,2,3}）用于光束生成。
- **投射物更新**（旧 `UpdateSamusProjectiles`，槽 0→1→2）：
  - `NormalBeam`：出屏/越界→清槽；撞敌→`Exploding`（旧 status 4、ani 0x1D；导弹 0x91）并**继续**执行撞瓦/移动流程（旧 `UpdateBullet` 顺序）；撞瓦/砖爆/可炸瓦规则按 ROM `07:D609`：`tile>=0xA0` →移动（`ApplySpeedToPosition`，失败→清槽），`tile<0xA0` →触发可炸瓦判定（Brinstar `0x80–0x9F`、其他区 `0x70–0x9F`、`IsBlastTile` 特例）并按 carry 语义爆炸/处理（门 0x4E 归 S2）；无碰时 `CheckBulletStat`：长束（`LONG_BEAM`）跳过 DieDelay 递减，否则 dec DieDelay，为 0→清槽；DieDelay 初 0x0C。撞瓦/可炸瓦的 `destroyed_tiles` 结果按 S2 缺口边界仅单测语义记录（S1 场景用固定可炸瓦以外的房间环境或只断言弹槽状态按实测）。
  - `WaveBeam`：出屏/撞敌/撞瓦规则按 ROM `07:D52C`：按 `WaveDir` 查水平/垂直轨迹表（12 项；`SignMagSpeed $01, xSpd, ySpd` 宏第 2 参为 X 速度、第 3 参为 Y 速度。水平：`x=±3`（左向取反）、`y=[-7,-5,-1,1,5,7,7,5,1,-1,-5,-7]`；垂直：`y=-3`、`x=[7,5,1,-1,-5,-7,-7,-5,-1,1,5,7]`；每项 `duration=1` 帧；初始 `InstrID`：槽 0/2=0、槽 1=0x0C（第 6 项，`Adiv32` 进位）；逐帧前进、遇 `0xFF` 回绕）→按表速度移动；`CollisionWithBG` 撞瓦不引爆，且无论空气还是固实瓦本 tick 都恰好移动一次（`07:D580-D588`）：空气分支内先 Move，固实分支返回 carry clear 后仍执行 `UpdateBullet_Move`（可穿固实瓦、`destroyed_tiles` 仅记录可炸瓦）；撞敌→`Exploding`；寿命 DieDelay=0x0C 递减（长束跳过）。**纠正旧 Rust `DIVERGENCES 0xD522`（撞固实瓦一律引爆）按 ROM 行为**。
  > 【2026-12-17 更正】（v-wp23-weapons 复核前 ROM 核对发现，A 级证据：`refs/m1disasm/SRC/macros.asm:7-31` 的 `SignMagSpeed` 实参顺序为 duration,xSpd,ySpd；`refs/m1disasm/SRC/prg7_engine.asm:4334-4440` 波表/`UpdateWaveBullet`；`:4050-4087` `CheckHorizontalWaveBulletFire` 的 `Adiv32` 起始步；`:759` `Adiv32` 定义）：上文原“水平 dy=3、dx=表 / 垂直 dx=-3、dy=表”与“撞瓦后仅按 carry 不清移动”与 ROM 不符，已更正为上面实现口径（水平 x 常量、y 序列；垂直 y 常量、x 序列；波束撞瓦仍每 tick 移动一次）。实现与测试按本更正；旧 Rust D522 仍为分歧登记。
  - `IceBeam`：普通弹物理 + 冻结标志（旧 `ObjectCntrl=0x81` 语义，仅接口供 S3；物理/寿命/撞瓦同 `NormalBeam`）。
  - `Missile`：state `Missile`（旧 11/0x0B）；`DieDelay=0xFF`、速度/偏移按导弹路径；撞/碰→`Exploding`（ani 0x91；先进入 `Exploding` 后仍完成本 tick 撞瓦/移动与寿命判定）；`DieDelay` 递减同样被 `LONG_BEAM` 跳过（`CheckBulletStat` 按 gear，故长束下 `0xFF` 不递减）；轨迹直线；出屏清槽。
  - `Exploding`：S1 简化模型固定停留 **2 个 `update_projectiles` tick** 后清槽（`EXPLODING_TICKS=2`；不建模 `ObjAnim` 帧长度/`animFrame==0xF7` 精确时长，S1 不接入敌人伤害；若 S2/契约场景触发则按 oracle 校准并更新）。`Bomb*` 状态见下。
  > 【2026-12-18 更正（阶段 2 S1 Task 7 实测，A 级证据）】出屏/越界判定按 ROM `ApplySpeedToPosition`（`prg7_engine.asm:07:FD8F`）与 `UpdateBullet_DeleteIfOffScreen`（`:07:D5FC`、`:07:DFDF`）：固定横向滚动房间中 X 越过 `[0,256)` **不判移动失败**，对象本 tick 保持存活并记录出界位置（绘制时 `onScreen=0`），下一 tick 顶部 `UpdateBullet_DeleteIfOffScreen` 读上一帧 `onScreen` 才清槽；仅 Y 越出 `0..240` 在同一 tick 移动失败清槽。故普通/波/冰/导弹水平越过边界时会在 `x=256+` 的帧仍存活 1 tick（oracle `s2-s1-beam` f900 `projectile_0=normal_beam`、f901 `empty`）。实现 `weapons.rs::move_projectile` 依此（X 只加不减、不失败；Y 范围失败由调用方清槽）；测试 `straight_beam_survives_horizontal_offscreen_one_tick_and_clears_next` / `straight_beam_is_cleared_same_tick_when_vertical_bounds_fail`。
- **导弹（R-WM）**：`SELECT` 沿/连发且 `missiles>0` → `missile_mode ^= 1`（旧 `CheckMissileToggle`；tick 尾、下一帧生效；无 gear 门；`SelectSamusPalette` 仅状态/呈现语义）。导弹模式下开火：`SearchOpenSamusProjectileslot` 仅在 `missile_mode==false` 或找到的首空槽为槽 0（`$03D0`）时返回“可开火”；若首空槽为槽 1/2（槽 0 被占）→ **整次开火退出**（不落普通/波/冰、不消耗、无事件；ROM `07:D1F7` 返回 Z=0 + 两调用点 `bne @exit`：`prg7_engine.asm:3851`/`:3912`）。首空槽为槽 0 且 `missile_mode` → 发 `Missile`（`missiles -= 1`（wrapping）；若归零 → `missile_mode = false` + 调色板语义）；`Missile` 路径不再考虑 WAVE/ICE 升级（`CheckHorizontalWaveBulletFire`/`CheckIceBulletFire` 在 `MissileToggle!=0` 时跳过；长束位仍按 `LONG_BEAM` 置位，仅音频语义）。非导弹模式：首空槽 0/1/2 均走普通/波/冰分支。`missile_mode` 为 `Player`/`WeaponSystem` 同步字段；`player.missiles` 投影 `$6879` 原始值；`player.missile_mode` 投影 `$010E`。
  > 【2026-12-17 更正】（ROM 核对）：原文“导弹模式下空槽 1/2 仍走普通/波/冰分支；槽 0 被占时若空槽 1/2 发普通/波/冰弹”与 ROM 不符；`SearchOpenSamusProjectileslot` 对 `MissileToggle!=0` 且首空槽非槽 0 返回 Z=0，调用方 `bne exit` 整次退出。已按 ROM 更正并加测试（`missile_mode_fires_only_into_slot_zero_and_blocks_other_slots`）。
- **炸弹（R-WBOMB）**：`CheckBombLaunch`：仅在 Rolling handler 路径求值（旧 `handler.rs:1543`（`samus_roll`）调用；Standing+DOWN+B 同 tick 照常开火、有 MORPH 则转滚，但不放置）；`abilities` 含 `BOMBS`（旧 `gear&0x01`，**按 ROM 07:D150；旧 Rust `weapon/bomb.rs:40` 的 0x02 错位不照搬，登记旧核心差异**）必须；FIRE 沿/连发；`speed_y==0`（整数 0）且 `onElevator==0`（`on_elevator` 字段）；槽 0/1/2 顺序找空→`BombPlaced`（旧 status 8）、`y+4`、`DieDelay=0x18`；倒计时 `BombCountdown`：仅奇数帧（`FrameCount&1`）递减 `DieDelay`，到 0→`BombExplode`（旧 0x0A）；爆炸期按旧 5 相位（`DieDelay` 1..5：中心/上 2 行/下 2 行/左 2 列/右 2 列）计算炸瓦并追加 `destroyed_tiles()`（可炸瓦：Brinstar `[0x80,0x98)`、其他非 Tourian 区域 `[0x70,0x98)`，即 `CheckBlastTile` 阈值 `0x80`/`0x70` 且 `IsBlastTile` 要求 `tile<0x98`；`0x98–0x9F` 不炸；`tile>=0xA0` 不炸）。`BombExplode` 槽保持到 `ObjAnim_BombExplode` 动画结束（`animFrame==FrameNone`）后的下一 tick 顶部检查才清槽（ROM `07:D691`；动画表 `common_sprite_data.asm:241-250` 8 帧、`DrawBomb` 每 3 帧换帧）。S1 固定周期模型 `BOMB_EXPLODE_TICKS=22`：T0（倒计时归零）进入 `BombExplode`，T0+1..T0+21 槽保持 `BombExplode`（仅前 5 tick 有炸瓦相位），T0+22 清槽；`DieDelay` 1..5 仅作炸瓦相位计数，不再作为清槽条件。`BombPlaced` 放置时即写 `DieDelay=24` 属 S1 观察模型简化（ROM 于下一 tick `BombInit` 写入；下一 tick 覆盖为 24，行为等价；finding §4.1 登记）。炸弹不伤害玩家（按旧；S1 无敌人）。`TileBlast` 槽语义仅内部（S2 呈现/世界）。奇偶帧计数：S1 `WeaponSystem.frame_count` 在每次 `update_projectiles`（含 Title → Game 每 tick 由 `Sim` 调用）开头 +1，从 `Sim::new` 起计；该相位相对旧 `$002D FrameCount` 的绝对奇偶由 Task 7 的炸弹 oracle 场景钉住，若相反则整体加 1 偏移。
- **发火事件**（契约按 §5.2 RAM 状态检测）：`player_shot` = 任一槽 `0→非0`（保持旧义，兼容 T1/阶段 0 基线 42 计数）；`player_beam_fired` = 任一槽 `0→{1,2,3}`；`player_missile_fired` = 任一槽 `0→11`；`player_bomb_placed` = 任一槽 `0→{5,8}`。同一帧多槽变化各事件至多一次；事件按 `_EVENT_ORDER` 排列。

### 4.6 逐帧模拟顺序（R-ORDER）

`Sim::tick(input: &InputFrame)` 在 Game 状态下按旧 `WorldUpdate` 等价顺序：
1) 输入解码：`InputDecoder::decode(input.held)` 生成 `InputIntent`（Title 期也维护解码器状态与旧 `prev_held` 语义；物理激活门按 §3.3）；
2) 投射物更新：`WeaponSystem::update_projectiles(&layout)` 更新既有投射物（旧 `UpdateSamusProjectiles` 槽 0→1→2；本 tick 新生成的不移动，直到下一 tick）；
3) 玩家更新：`Player::tick(intent: &InputIntent, layout: &RoomLayout) -> PlayerTick`（动作/物理/受击/无敌/死亡/重生；旧 handler 相位（位移前）捕获 `origin = self.position` 与开火时 `facing`、空中开火方向按 `anim_reset_index==0x35`、并仅在 Rolling handler 路径求值炸弹放置门（BOMBS、物理前 `speed_y==0`、`!on_elevator`）；返回本 tick 事件与 `fire: Option<FireRequest{direction, facing, origin}>` / 门真时 `place_bomb: Option<PlaceBombRequest{origin}>` 意图；不直接修改 `WeaponSystem`）；
4) 武器处理：若 `PlayerTick` 含开火请求：`WeaponSystem::fire(request, &mut player, &mut events)`（以 `request.direction`、`request.facing`（开火时朝向，不读 post-tick `player.facing`）与 `request.origin`（位移前位置）生成/更新弹槽、波/冰/导弹/长束规则、消耗 missiles、导弹模式归零退出等；按旧 `FireSamusProjectile`）；若含放置请求：`WeaponSystem::place_bomb(request, &mut player, &mut events)`（以 `request.origin`（位移前位置）+ `y+4` 放炸弹；资格已由请求存在性固化——不重查 post-tick `speed_y`/`on_elevator`/abilities，只做空槽顺序检查与状态写入、写 `BombPlaced`）；新弹本 tick 不再移动；
5) `CheckMissileToggle`：tick 尾 `WeaponSystem::check_missile_toggle(intent, &mut player)`（`SELECT` 沿/retrig 且 `missiles>0` → `missile_mode ^= true`；下一 tick 生效；无其它副作用）；
6) 事件汇总：本 tick 事件按产生收集，再按固定 `_EVENT_ORDER`（见 §5.2；阶段 1 `mode/ending/...` 保持）输出；每类同帧多槽事件至多一次（`player_shot`/`player_beam_fired`/`player_missile_fired`/`player_bomb_placed`）；
7) `ModernObserver::observe(&Sim, &[GameEvent], sched_frame)` 在 `Sim::tick` 之后**只读**投影（只读状态，不应用 `provisions`）；`provisions` 由 `run_scripted_modern` 在本地帧 `F` 的 `tick` 之前调用 `apply_provisions(&mut sim, &provisions, frame)` 应用（见 §5.3；`run_scripted_modern(script, frames, provisions, observer)`）；
8) `Sim` 公开访问器供契约：`player()`, `projectiles()`, `abilities()`, `destroyed_tiles()`, `outcome()` 等；`modern.rs` 边界负责 `AbilitySet ↔ gear 原始字节`、`Health ↔ BCD raw` 等契约投影（strict 目录不含 hex 地址/字面量）。

## 5. 契约扩展（向后兼容，`since: "s2"`）

> 工具：`tools/contract/schema.py`、`oracle_adapter.py`、`compare.py`、`run.py`、`inputs.py`、`oracle_driver.py`；清单：`data/contract/{observation_map,scenarios,tolerances}.json`。新增后必须重算 `observation_map.mapping_version`，`run.py check` 通过；既有 16 场景不声明新字段/事件时输出流/比较结果不变（回归测试）。

### 5.1 新观察字段（全部 `since: "s2"`，`status: "verified"`，带 evidence）

| 字段 id | type | oracle rule/addr | 语义（契约值） | 说明/证据 |
|---|---|---|---|---|
| `player.action` | str | derived（读 `$0300`；内部规则由 `oracle_adapter` 注册） | `standing/running/jumping/rolling/aiming_up/entering_door/jumping_aiming_up/dead/exploding/elevator` | 旧 `$0300`；`0..=9` 按序号；`0x14..=0x18`（SamusInit/SamusIntro 淡入）、`0xFF`、bit7 置位→`standing`；其他→`"other"`（impl 不产生，边界测试 0x14/0x18/0xFF/0x80）；`player=None` 投影默认 `standing` |
| `player.facing` | str | derived（`$004D`：0=`right`、1=`left`，其他→`"other"`） | `right`/`left`/`other` | `samus-ram-face.md`（`SAMUS_DIR=$004D`）；旧核心初始化未写 `$004D`（上电 0xFF，方向输入后才为 0/1）→S1 场景仅在方向输入后的检查点声明 `player.facing`；impl 默认 `Facing::Right` |
| `player.gear` | int | `ram_u8` `$6878` | 旧 gear 原始字节（0..255） | `items-equipment.md` §1 / `ram_map.rs:214` |
| `player.missiles` | int | `ram_u8` `$6879` | 当前导弹数原始字节（`MissileCount`） | `items-equipment.md`；`samus-ram-face.md`；旧 `ram_map.rs` 常量名 |
| `player.max_missiles` | int | `ram_u8` `$687A` | 导弹上限原始字节 | 同上 |
| `player.missile_mode` | bool | `ram_bool` `$010E` | 非零=导弹模式（`MissileToggle`） | `weapon-proj-slot.md`/`ram_map.rs` `MISSILE_TOGGLE` |
| `player.invulnerable` | bool | `ram_bool` `$0070` | 非零=处于受击无敌（`$70` 计时） | `player-damage-chain.md`；`ram_map.rs` `SAMUS_INVINCIBLE_DELAY` |
| `player.projectile_0` | str | derived（读 `$03D0` status） | `empty/normal_beam/wave_beam/ice_beam/exploding/bomb_placed/bomb_countdown/bomb_explode/missile/other` | 弹槽 0（`SAMUS_PROJECTILE_0`）；旧 status 0/1..11 映射按 §5.1 下方 |
| `player.projectile_1` | str | derived（`$03E0`） | 同上 | 弹槽 1 |
| `player.projectile_2` | str | derived（`$03F0`） | 同上 | 弹槽 2 |

- 旧状态→语义映射：0→`empty`；1→`normal_beam`；2→`wave_beam`；3→`ice_beam`；4→`exploding`；5/8→`bomb_placed`；6/9→`bomb_countdown`；7/10→`bomb_explode`；11（0x0B）→`missile`；`player.action` 映射见上（0..=9 按序号；0x14..=0x18/0xFF/bit7→standing；其他→other；impl 不产生 other）；`player.facing` 0→right/1→left/其他→other。`oracle_adapter` 须为 derived 字段注册 getter（读相应地址）并加入 `DETECTOR_ADDRESSES` 依赖（含 `0x004D`、`0x0070`、`0x6878`、`0x6879`、`0x687A`、`0x010E`、`0x03D0/3E0/3F0`、`0x0300`；不重复遗漏）。
- `player.health`/`position_x/y` 保持阶段 0/1 语义（health=BCD u16le raw：300→768；position 像素坐标）；`world.area/room` 不变。
- `schema.py` 需允许新字段派生：`eval_field` 注册 `player.action/facing/projectile_0/1/2` 的 derived 计算（复用字段表 `oracle.rule == "derived"`；不得让 derived 字段进入 `capture_addresses` 的显式地址迭代，但需在 `DETECTOR_ADDRESSES` 覆盖其读地址）。

### 5.2 新事件（`since: "s2"`）

| 事件 id | data | oracle 检测（RAM 状态转移） | 语义 |
|---|---|---|---|
| `player_shot` | `{}` | 任一槽 status `0→非0`（保持阶段 1/0 旧语义，兼容 T1 `t1-any-6725m` 基线 `player_shot=42` 与旧流） | 任一投射物生成（兼容观察；含光束/导弹/炸弹；新场景应优先观察 `player_beam_fired` 等细分事件） |
| `player_beam_fired` | `{}` | 任一槽 `0→{1,2,3}`（普通/波/冰） | 光束生成 |
| `player_missile_fired` | `{}` | 任一槽 `0→11`（0x0B） | 导弹生成 |
| `player_bomb_placed` | `{}` | 任一槽 `0→{5,8}` | 炸弹放置（旧 LayBomb=8；5 未用归并） |
| `player_damaged` | `{"health": int}` | `player.health` 的 u16le raw 值比上一 tick 严格下降（首帧无 prev→不触发；`health` 为伤害后 raw BCD u16le，300→768） | 受击（`apply_damage` 后合同投影） |
| `player_died` | `{}` | `action` 非 Dead/Exploding → Dead 或 Exploding（旧 status 非{7,8}→{7,8}，保持） | 死亡开始（不变，沿用） |

- `_EVENT_ORDER`（新）：`ending_reached, game_mode_changed, area_changed, room_entered, player_jumped, player_shot, player_beam_fired, player_missile_fired, player_bomb_placed, player_damaged, player_died, enemy_killed, item_collected, sfx_triggered, password_submitted`；`oracle_adapter.build_stream` 与 shell 两侧都按此序输出/过滤。`player_damaged` 顺序在三伤害源与死亡同帧时先于 `player_died`（检测顺序见上）。
- `schema.py`：`EVENT_CATEGORIES` 玩家动作增 `player_beam_fired`（现有已含 `player_missile_fired`/`player_bomb_placed`；战斗已含 `player_damaged`），`EVENT_IDS` 仅新增 `player_beam_fired` 1 个 id（`player_missile_fired`/`player_bomb_placed`/`player_damaged` 已在既有类别中；4 新事件合计均在 `EVENT_IDS` 中；`player_shot` 保留）；`EVENT_ORDER` 校验与 detector 注册一致。
- `oracle_adapter.py`：`detect_player_shot` 保持 0→非0；新增 `detect_player_beam_fired`（任一槽 0→{1,2,3}）、`detect_player_missile_fired`（0→11）、`detect_player_bomb_placed`（0→{5,8}）、`detect_player_damaged`（health u16le 严格下降，data `{"health": current}`；prev 取上一帧 state 的 health）；同帧多槽命中→该事件一次；`DETECTOR_ADDRESSES` 补 `0x004D`/`0x0070`/`0x6878`/`0x6879`/`0x687A`/`0x010E`（弹槽 D0/E0/F0 已有）；`eval_field` derived 新增 getter（`player.action/facing/projectile_0/1/2`，读取上述地址并映射字符串；`player.health` 保持 raw）。
- 兼容性证明：既有 16 场景不声明新事件/字段时，`_EVENT_ORDER` 插入新名不影响其输出；`player_shot` 语义不变（T1 42 保持）；旧流仅 header `mapping_version` 变（重采后校验计数不变）。

### 5.3 场景 `provisions`（契约扩展，可选）

- 场景 JSON 可选 `provisions: [{"frame": F, "name": NAME, "value": V}]`（缺省空；`scenario_case` 与 `movie_slice` 均可字段存在，但 `movie_slice` 含非空 `provisions` → `schema.validate_scenarios` 报错；旧 16 场景不受影响）。校验：F 为 int 且 `1..=end_frame`（bool 拒绝）；NAME∈{`gear`,`missiles`,`max_missiles`,`health`,`missile_mode`}；V 为 int（bool 拒绝）：`gear/missiles/max_missiles` 0..=255、`health` 0..=999（语义能量）、`missile_mode` 0..=1；同场景同 `(frame,name)` 重复→错误；未知 name/越界/重复错误消息含场景 id 与字段。
- oracle 注入：`oracle_driver.prepare_capture_inputs(scenario,...)` 把每条 provision 转为一条 fixture（追加到既有 `fixtures` 之后）：原始帧 = `pre_roll_frames + F`（P 来自 `oracle_alignment`，缺省 0）；地址映射（A 级）：`gear→$6878` u8、`missiles→$6879` u8、`max_missiles→$687A` u8、`health`（语义 0..999）→BCD 小端写 `$0106=lo,$0107=hi`（例 300→`0x00,0x03`；与 `player.health` raw 0x0300=768 一致）、`missile_mode→$010E` u8；同帧同地址与场景 fixtures 冲突时 provisions 后写覆盖（在测试钉死；oracle fixture 由 FCEUX Lua 在 `f==frame` 写 memory）。
- impl 注入：场景经 `--contract-scenarios` 传给 shell；`ScenarioSpec` 解析 `provisions: Vec<Provision>`（`contract.rs` 解析/校验同上，非法→main 退 2）；`modern.rs::run_scripted_modern` 在**本地帧 F 的 tick 之前**（`frame == F`）调用 `apply_provisions(&mut sim, &provisions, frame)`：`Player` 只保存语义 `abilities: AbilitySet`（无原始 gear 字节字段）；`apply_provisions` 用边界函数 `abilities_from_gear(value)` 转 `AbilitySet` 并 `set_abilities`，`set_missiles`/`set_max_missiles`/`set_energy`/`set_missile_mode`；`health` 值→语义 `Health`（`set_energy(value)`）；`missile_mode` 为 `Player.missile_mode`（WeaponSystem 经 `&mut Player` 读写）；`physics_active` 不受 provisions 影响。`player.gear` 契约投影用 `gear_from_abilities(&abilities)`（8 位全覆盖往返；MISSILES 位不映射 gear）。若应用时 `sim.player()` 为 `None`（本地帧早于玩家创建，标准开场为 362）→`apply_provisions` 返回错误，run/main 报错退 2（最小可用 provisions 帧为 `363`：玩家在帧 362 的 tick 内创建，而 provisions 在该帧 tick 之前应用；S1 新场景 provisions 帧取 ≥363，推荐 ≥802）。`ModernObserver::observe` **保持只读**，不应用 provisions（解决 B6）。
- `> 【2026-12-17 发现（Task 6 手工验证）】` 手工探针（临时场景 `s2-s1-provisions-probe`，输入 s1-walk，provisions 在帧 802：`gear=255`/`missiles=2`/`max_missiles=3`/`missile_mode=1`/`health=150`；checkpoints 802/803；FCEUX oracle 与 `--kernel modern` impl 均跑通）：f802 在本地帧 tick 前应用；【2026-12-17 更正（v-wp24-shell 复核复现）】f801 为未应用基线（health raw 768/gear 0 等），f802/f803 两侧一致为已应用值 gear=255/health raw=336（=150 BCD）/missiles=2/max_missiles=3/missile_mode=true → `compare` `pass (match)`；legacy 同一场景 `run.py` 前置拒绝 rc=2。**发现契约检测器缺口**：`oracle_adapter.player_damaged` 仅按 `$0106/$0107` raw 严格下降派生：①玩家创建前内存为 `0xFFFF`，f352 `0xFFFF→0` 会在声明 `player_damaged` 的事件轴产生虚假 `player_damaged{health:0}`；②`health` provision 写低值同样派生 `player_damaged`，而 impl `apply_provisions`/`set_energy` 不产生伤害事件（本规格规则：provisions 只改状态）。因此 **S1 场景不得声明 `player_damaged`（§6 无合法伤害源），也不得把 `observe_events=player_damaged` 与 health provisions 组合**；在引入伤害 T2（S3）前须修订 oracle 检测器（忽略 pre-player 未初始化瞬态并区分 provision 写值与真实伤害）或明确契约触发口径，详见 findings `docs/findings/stage2-slice1-player-weapons.md` §6.1。
- legacy 拒绝：`run.py` 在 `--kernel legacy`（含 `run`/`capture-impl`）遇场景含非空 `provisions` → 报错退 2（输出场景 id 与 `provisions` 需 `--kernel modern` 原因）；`schema`/CLI 测试钉死；shell legacy 分支不会遇到（`ContractObserver` 不消费；若直接传 legacy 参数走既有路径，main 可不解析 provisions 但 run.py 前置拒绝；双保险由测试断言）。
- 规则：provisions 只改变起始/指定帧的 Sim 语义状态（等价旧 `--poke` 在帧前写 RAM），不绕过校验、不在 `observe` 中触发；同帧多个 provisions 按声明顺序应用（同名字重复已禁止，不同名互不干扰）；`health` 语义 0..=999 与 BCD 转换在边界函数 `health_raw`/`health_from_bcd` 往返测试。

### 5.4 新 T2 场景（S1 新增，命名 `s2-s1-*`）

> 场景具体帧/检查点/输入由 WP 以 oracle 实测钉死后写入 `data/contract/scenarios.json`（要求每个新增字段/事件至少各被至少一个场景的非空洞检查点/事件覆盖；避免与滚动/加载/敌人/门交互，必要时用 `provisions`）。所有场景 `--kernel modern --runs 3` 全 match；`legacy` 回归不变。
>
> 【2026-12-18 更正（阶段 2 S1 Task 7 oracle 实测，A 级证据）】原文“无敌人”不成立：起始房 Brinstar Room 9 本身有两只 Zoomer 敌人（敌槽 4/5，`ROOM_STREAMS[9]` 敌节；见 `docs/findings/h3-enemy-slot-residual.md` 与 Task 7 FCEUX 探针 `$0440/$0450` 槽）。S1 不实现敌人/接触伤害，故所有 `s2-s1-*` 场景必须**避开敌人接触**（不能声称房间“无敌人”；期望 health 保持 300→契约 768 证明无接触）。若某场景输入导致敌人接触（oracle 出现 `$030A isHit`/health BCD 下降），须重设计场景输入/时刻或登记缺口，不得改比较器/容差掩盖。`s2-s1-actions` 因此将全部输入收束在 960 帧内、f980 前结束（敌槽 4/5 于 f990 起才降到 Samus 站立/跳跃高度 x≈120 附近）；该场景观察字段含 `player.health`。

| 场景 id | 内容 | 主要观察 |
|---|---|---|
| `s2-s1-actions` | 站立、按住 A 变高跳、奔跑、射击、转向、跑跳（无 Jumped 事件）、落地后射击；全程避开起始房两个 Zoomer 接触（全部输入 ≤960；health 300→768 证明无接触）、不滚动（滚动归 `s2-s1-bombs`，上指/空指归 `s2-s1-aim`） | `player.action`/`facing`/`position_x/y`/`player.health`、`player_jumped`、`player_shot` |
| `s2-s1-aim` | AimingUp（UP 按下）、A 起跳 JumpingAimingUp、空中 UP+B 向上开火、空中 DOWN+B 横射、落地后动作 | `player.action`、`player_shot`、`player.projectile_*` |
| `s2-s1-beam` | `provisions` 置 gear WAVE+LONG / ICE+LONG / LONG（f800/810/815）；B 沿三次 + 长按连发开火；三槽分别出现 Wave/Ice/Normal 投影状态 | `player.action`、`player.gear`、`player.projectile_0/1/2`、`player_beam_fired`、`player_shot` |
| `s2-s1-missile` | `provisions` missiles=2/max_missiles=2（f800，无 MISSILES gear）；SELECT 切模式；导弹模式发射（槽 0；槽 0 占用时槽 1/2 不发）；count 递减/归零退出模式；零发时 SELECT 无效 | `player.missile_mode`、`player.missiles`、`player.max_missiles`、`player.projectile_0/1/2`、`player_missile_fired`、`player_shot` |
| `s2-s1-bombs` | `provisions` gear BOMBS+MORPH（f800）；DOWN 变球、B 放炸弹（地面，y+4）、倒计时、5 相位爆炸与 22 tick 后清槽（再次放置/槽满/非地面/无 BOMBS/on_elevator 负例由单测覆盖） | `player.action`、`player.gear`、`player.projectile_*`、`player_bomb_placed`、`player_shot` |
| `s2-s1-guard` | Game 中 START 无效/物理激活（无操控输入不移动）、SELECT 在 count==0 不切换 | `player.action`、`player.position_*`、`player.missile_mode/missiles` |

- 新增字段/事件覆盖要求：每个新字段与 S1 可触发的新事件（`player_beam_fired`/`player_missile_fired`/`player_bomb_placed`/`player_damaged` 等）至少一处非空洞检查点/事件；`player_damaged`/`player_died` 在 S1 无合法伤害源（敌属 S3、岩浆属 S2），由单测 `apply_damage`/`reset_to_new_life` 覆盖并在 findings 登记 T2 触发缺口，不伪造事件/检查点；`player.facing` 只在方向输入后的检查点声明；不得为了过 T2 引入敌人或改比较器。

## 6. 契约工具改动清单

- `tools/contract/schema.py`：`EVENT_CATEGORIES` 玩家动作增 `player_beam_fired`（其余 3 新事件类别已存在：`player_missile_fired`/`player_bomb_placed` 在玩家动作、`player_damaged` 在战斗）；`EVENT_IDS` 仅新增 `player_beam_fired` 1 项（其余 3 新事件在既有类别中）；`player_shot` 保留旧义；`validate_scenarios` 增 `provisions` 校验（§5.3；movie_slice 非空拒绝）；`validate_observation_map` 校验新字段/事件（`since:"s2"`, status verified, evidence）；`validate_stream`/`compare` 仍校验 `mapping_version == obs["mapping_version"]`，故 observation_map 扩展后**所有旧 oracle 流须按新 mapping_version 重采**（见 §1.3 #2）。
- `tools/contract/oracle_adapter.py`：`_EVENT_ORDER` 新 15 项顺序（§5.2）；`detect_player_shot` 保持 0→非0；新增 `detect_player_beam_fired`(0→{1,2,3})、`detect_player_missile_fired`(0→11)、`detect_player_bomb_placed`(0→{5,8})、`detect_player_damaged`(health u16le 比上一帧严格下降→`{"health": current}`)；同帧多槽只一次；`DETECTOR_ADDRESSES` 补 `0x004D/0x0070/0x6878/0x6879/0x687A/0x010E`（弹槽 D0/E0/F0 已有）；`eval_field` 注册 5 个 derived getter：`player.action`（0..9 名；0x14..0x18/0xFF/bit7→standing；其他→other）、`player.facing`（0→right/1→left/其他→other）、`player.projectile_0/1/2`（status≤11 名；其他→other）；`capture_addresses` 仍跳过 derived；`detect_player_damaged` 的 prev 取上一帧 `player.health`（首帧缺→不触发）。
- `tools/contract/oracle_driver.py`：`prepare_capture_inputs` 合并 `provisions` 为 fixtures：帧 `P+F`、地址映射（gear/missiles/max_missiles/missile_mode→u8，health→BCD 两字节写 `$0106/$0107`），追加在场景 fixtures 之后（同帧同址后写覆盖）；测试静态/帧值校验；场景含 provisions 但无 pre_roll 时仍 `P+F`（F≥1）。
- `tools/contract/inputs.py`/`run.py`：`run --kernel legacy`/`capture-impl --kernel legacy` 遇含非空 `provisions` 场景 → 统一错误信息并退 2（`run.py` 前置检查；`normalize_scenario_for_impl` 保留 provisions；`--kernel modern` 照常）；`run.py check`/`list` 的清单校验覆盖 provisions。
- 测试：`tools/tests/test_contract_{schema,oracle_adapter,oracle_driver,inputs,run,tolerance_t1}.py` 增加/更新（derived 映射/边界、4 新事件检测与同帧去重、provisions 校验正负例、oracle fixture 帧 P+F/后写覆盖、legacy 拒绝退 2、新场景 CLI）；旧场景回归与 `mapping_version` 重算后 `run.py check`（后续 Task 7 重采旧流并更新 findings）。

## 7. 旧核心差异与偏离（登记，不照搬错误）

| 项 | 旧核心/旧 Rust | S1 规则（ROM/证据） | 处置 |
|---|---|---|---|
| `CheckBombLaunch` gear 位 | `weapon/bomb.rs:40` 用 `gear & 0x02`（HIGH_JUMP） | ROM `07:D150` 用 `gear & 0x01`（BOMBS） | S1 按 ROM；旧核心不改；findings 登记 |
| 波/冰弹撞固实瓦（`DIVERGENCES 0xD522`） | 旧 Rust `update_bullet` 对固实瓦一律引爆 | ROM `07:D609`：`tile>=0xA0` 通行；`<0xA0` 触发可炸瓦/碰撞并仍按规则移动、按 carry 决定；波束不因撞瓦爆炸（只撞敌/出屏/超时/寿命） | S1 按 ROM 行为实现+测试；找 E1 证据入 findings |
| `uw_check_missile_toggle` 空桩 | 旧核心无实现 | ROM `07:DB17`：SELECT 沿/连发且 `MissileCount>0`→`MissileToggle^=1`，WorldUpdate 尾、下一帧生效 | S1 `Sim` 实现于 tick 尾（§4.6） |
| `SELECT` 切换门 | 旧 spec 曾疑 gear MISSILES | ROM 无 gear 门；仅 `MissileCount>0` | 按 ROM；登记 |
| 滚动/加载吞位移 3px | `defer_if_load_consumed`（`move_samus_right`） | 阶段 1 不实现滚动/加载，S1 同样不实现；oracle f817/f819 有 3px 停驻 | 维持阶段 1 的 `194` 已知偏差记录；S1 场景避开触发滚动的输入；不掩盖 |
| 旧 spec §4.4 未逐行取证（Roll/PntUp/Door/Dead/Dead2/Elevator） | 旧 spec 缺口 | S1 以旧核心 `handler.rs`/`physics.rs` 已实现逻辑与新取证（`morphball-trajectory-root`/`mechanism-scene-morphball`/`samus-action-state-machine` §4 + `shooting-aim-bugs`）为规范，逐条写等价测试；Door/Elevator 归 S2 | WP2.2 补齐并写 findings；Door/Elevator 只保留枚举 |
| 长束/波/冰 `HasBeamSFX`/flag 细节 | 旧 spec 部分；旧 spec 曾写长束经 HasBeamSFX 影响寿命（错） | 按 ROM：`CheckBulletStat` 以 gear LONG_BEAM（`0x04`）直接跳过 DieDelay 递减；`HasBeamSFX`（`$061F`：bit0 冰、bit7 长束）仅音频语义位；波 `0x40`/冰 `0x80` 分支按旧 handler（后写 Ice 覆盖 Wave） | 实现按 ROM；单测钉死不依赖 `HasBeamSFX` 判寿命；E1 同批验证 |
| 伤害链 L968B bit4/Tourian 免疫、敌撞写死 `$80` | 旧 Rust 缺口 | ROM 证据（`player-damage-chain.md`） | S1 `apply_damage` 提供语义表；旧核心不改；S3 使用正确值 |
| `ObjectCounter`/死亡时限 | 旧核心 `$04`? | 旧 `player-death-chain.md`：Dead 25 帧（ObjectCounter 0..0x19）→ Exploding（animDelay 40）→SetTimer(4,4) | 按旧实现并单测 |
| `Samus.status 0xFF`/bit7 quirk | 旧 `IsSamusDead` 把 0xFF 当 dead；bit7→Stand | 新内核 `PlayerAction` 10 态；`reset`/未就绪不产生 0xFF；契约 action 不输出 "other"（实现断言） | 说明+单测 |
| E8 health 语义/BCD | 阶段 1 `player.health` raw BCD（300→768） | S1 `Player.health` 语义 0..999；契约投影 raw BCD（`health_raw`）；`provisions.health` 语义→BCD 两字节 | 边界函数+测试 |
| B1 `player_shot` 语义/ T1 基线 | 阶段 0/1 `player_shot`=任一槽 0→非0；T1 any% oracle 计数 42 | **保持旧语义不变**（兼容 T1 基线/旧流）；新增专用 `player_beam_fired`/`player_missile_fired`/`player_bomb_placed`；`player_shot` 不在 S1 收紧 | schema/检测器测试覆盖；T1 重采后计数 42 不变 |
| B2 action 开场值 | 旧 `$0300` 淡入期 0x14..0x18、结束 0xFF；上电 0 | 契约映射 0x14..0x18/0xFF/bit7→standing；其他→other；player=None→standing；impl 不产生 other | 边界单测（0x14/0x18/0xFF/0x80）；场景检查点避免开场瞬态 |
| B3/B4/B5 伤害语义 | 旧 spec 写反 `$72/$77` 与判死式；`apply_damage(raw u8)` | §4.3 按旧 `physics.rs:1160-1230`/`projectile.rs:478/531-536/610-760/765-835` 重写：`DamageSource` 三源（`EnemyBody`/`EnemyProjectile`/`SkreeProjectile`）、`knockback_flicker`（`$77&0x80`）、`amount_bcd: u16`、判死 `(r0&0xF0)==0 && r1==0 || borrow2`、半伤/推速/i帧规则、`$72/$73/$77` 来源 | 单测齐；旧核心不改 |
| B6/B7 顺序与 provisions | 计划旧稿把 provisions 放 `ModernObserver::observe`、Player/Weapon tick 顺序冲突 | §4.6：解码→update_projectiles→Player::tick 返回意图→WeaponSystem fire/place_bomb→check_missile_toggle→observe 只读；provisions 在 `run_scripted_modern` tick 前由 `apply_provisions` 应用 | 计划 Task 3/4/5/6 接口同步；同帧生成不移动/下一帧移动测试 |
| 契约 `facing` 上电态 | 旧核心 `$004D` 未初始化（0xFF） | derived 0/1→right/left，其他→other；S1 场景只在方向输入后的检查点声明 `player.facing` | 场景自检；边界单测 |

- 门禁/边界注意：staged-surface、architecture-boundary（strict 目录禁 `pulse` 子串/地址区间）、no-env-hooks、文档重复行门禁（计划/规格 `**Files (Task N):**` 等重复结构行用带任务号标签）；`gates/cli.py check` 需 PASS=26 FAIL=0 SKIP=3 TOLERATED=1（基线更新带说明）。

## 8. 验收清单（逐条）

1. 规格/计划经 `v-spec2-s1` 独立复核 PASS（首轮 fail 的 B1–B8 + 非阻断已修订并重审 pass），计划勾选与文档一致；
2. 契约扩展（§5）：`run.py check` 通过（新清单/mapping_version），`pytest tools/tests/test_contract_*.py` 全绿；旧 16 场景回归不变；
3. 玩家动作/物理/输入/受击/无敌/死亡/重生：`cargo test --workspace` 全绿（含新增单测与变异自检记录），`rust_test_count` 基线只升不降；开火/放炸弹相位与方向：Run 转向同 tick 开火使用开火时（转向前）`request.facing`/`origin`，滚球落地/离地帧 B 键放置门按物理前 `speed_y`/`on_elevator` 判定（门假不产生请求；`WeaponSystem` 不重查 post-tick 值）；空中开火按 `anim_reset_index==0x35`（JumpingAimingUp 松开 UP 后 B 仍向上直到落地；Running 低空 UP+B 横射）；炸弹门仅 Rolling 路径（Standing+DOWN+B 同 tick 不产生请求；`on_elevator=true` 门假）；
4. 武器/投射物/炸弹：单测+新 T2 `s2-s1-*` 场景 `run --kernel modern --runs 3` 全 match；`DIVERGENCES 0xD522` 与炸弹 gear 位按 ROM 纠正并登记旧核心差异；
5. 旧核心不改；legacy 默认路径与既有 4 个 `s1-*`/阶段 0 场景不变；`architecture-boundary` strict=0、legacy 基线不增；`dependency-direction` 0；
6. `gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1（或明确披露的既有项）；`l4`/`all` 读数如实记录；每 WP 独立 verifier pass 记录入 findings；切片出口 `v-stage2-s1-exit` pass；
7. 文档同步：本规格状态、`docs/findings/stage2-slice1-player-weapons.md`、`docs/design/{modern-rewrite-development-plan,legacy-retirement-ledger}.md`、计划勾选；T1 any% 与未覆盖缺口如实登记。

## 9. 证据锚（本轮定稿）

- 输入：`crates/legacy-core/src/frame/nmi.rs:290-345`（`ReadJoyPads`：change 掩码 `(old&!0x40^new)&new`、`RetrigDelay=0x20/0x08`、`Joy1Status/Change/Retrig`）；`RAM $0014/$0016`（`samus-ram-face.md`）。
- 动作/物理：`crates/legacy-core/src/samus/handler.rs`（`samus_stand/run/jump/roll/pnt_up/dead/dead2`、`set_samus_*`、`fire_samus_projectile*`、`check_bomb_launch`、`apply_*`）、`physics.rs`（`set_samus_data`、`check_health_status`、`vert/horz_accelerate/integrate`、`move_samus_*`、`stop_vert_movement`、`lava_and_move_check`）、`integrators.rs`、`health_change.rs`（`add_health`）、`death.rs`（`is_samus_dead`）；`docs/spec/samus-action-state-machine.md` §2–§4；`docs/findings/{morphball-trajectory-root,mechanism-scene-morphball,shooting-aim-bugs}.md`；`refs/m1disasm/SRC/prg7_engine.asm`（07:CC1A/CFC3/C8D1/C9D7/C95F/D41A/D41F 等，旧 spec 已列）。
- 武器/弹体：`crates/legacy-core/src/weapon/{projectile,bomb}.rs`、`samus/handler.rs`（`fire_samus_projectile_forwards/upwards`、`apply_wave_beam/apply_ice_beam/apply_missile_launch`）；`refs/m1disasm/SRC/prg7_engine.asm` `07:D1F7/D210/D275/D4BF/D4EB/D52C/D580/D5C1/D609/D65E/D670/D691/D150/DB17`；`docs/spec/weapon-proj-slot.md`、`docs/findings/{bomb-and-tile-blast,wave-beam-ram-aliasing,bullet-explode-move-order,tile-collision-judgement,samusgear-gate-map}.md`。
- 伤害/死亡：`docs/spec/{player-damage-chain,player-death-chain}.md`、`crates/legacy-core/src/samus/physics.rs:1160-1230`（`check_health_status`：`$0070/0x32`、`$0072/0xFF`、`$0077←$0073`、`$0073≠0→dir=(is_hit&8)>>3`、推速 `a=delay>>4`/`delay<3` 归零、闪烁 bit7 偶帧）、`weapon/projectile.rs:455-545`（敌×Samus 碰撞循环：每帧入口 `$73/$010F` 重置 0xFF、`set_hurt(0xE0)`、`is_hit = dist_hi<<3`、HealthChange=0x50）、`:478`（Skree 路径 `$73=if same_x{0}else{1}`）、`:610-694`（敌身体碰撞不写 `$73`、`dist_hi` bit0）、`:697-760`（敌弹碰撞 `(dist_hi^3)<<3` 反相）、`weapon/projectile.rs:765-835`（`subtract_health`：Varia 半伤算法、`bcd_sub` 双字节、`zero_health=(r0&0xF0)==0 && r1==0`、`dead=zero_health||borrow2`、死→health=0/status7/SFXTri|=0x80/SetSamusExplode/ObjectCounter=0）、`health_change.rs:123-140`（`add_health`）。
- 道具/能力/gear 位：`docs/spec/items-equipment.md`（§1 `SamusGear` 位表、上限/BCD 规则）、`crates/legacy-core/src/ram_map.rs:211-221`（gear 位常量）、`crates/game-domain/src/ability.rs`（语义位）；`docs/spec/samus-ram-face.md`。
- 契约工具与阶段 1：`tools/contract/{schema,oracle_adapter,oracle_driver,inputs,compare,report,run}.py`；`data/contract/{observation_map,scenarios,tolerances}.json`；`docs/spec/{presentation-contract,modern-kernel-foundation}.md`；`docs/findings/stage1-vertical-slice.md`；`crates/game-shell/game-shell-pc/src/{modern,contract,main}.rs`。
- 阶段 2 规格修订补证（2026-12-17，响应 `v-spec2-s1`）：`crates/legacy-core/src/ram_map.rs:211-221`（gear 位）、`crates/legacy-core/src/weapon/projectile.rs:455-545,765-835`、`crates/legacy-core/src/samus/physics.rs:1120-1245`、`crates/legacy-core/src/frame/tick.rs:576-760`（`SamusInit` 写 `$0300=0x14/$0106=0/$0107=3/Timer3=0x2C`、`SamusIntro` 0x14..0x18→0xFF、`GameEngine` 死亡→SetTimer）、`crates/legacy-core/src/frame/nmi.rs:290-345`（输入 change/retrig 掩码与节奏）、`refs/m1disasm/SRC/prg7_engine.asm:2495-2520,3685,3845,3906,4298,4334,4443,4506,5469`（`CheckMissileToggle`、`CheckBombLaunch` gear 0x01、`FireSamusProjectileForwards/Upwards`、`UpdateBullet*`、`CheckBulletStat` 长束 gear 0x04 跳过寿命、`07:D609` 撞瓦 carry/可炸瓦/0x4E 门）；`docs/findings/{samus-action-state-machine,player-damage-chain,player-death-chain,items-equipment,weapon-proj-slot,samus-ram-face}.md`。

## 10. 实施工作包（计划对应）

- WP2.1 状态/领域/输入/契约前置：`PlayerAction` 10 态、`InputDecoder`（intent）、gear↔AbilitySet 映射、`Provisions`/契约工具与字段/事件扩展、测试。
- WP2.2 玩家行为：动作状态机全态（Stand/Run/Jump/Roll/AimingUp/JumpingAimingUp/Dead/Exploding）、物理、受击/无敌/击退、死亡/爆炸/重生初始化、单测与 findings。
- WP2.3 武器/投射物/炸弹：光束（普通/波/冰/长束）、导弹（SELECT/模式/数量）、炸弹（放置/倒计时/爆炸/炸瓦）、投射物状态机、撞瓦/撞敌接口、单测 + `D2` 纠正。
- WP2.4 集成/契约/场景：`Sim` 组合（tick 顺序、事件顺序）、`modern.rs`/`contract.rs` 投影/`provisions`、oracle 检测器、新 T2 场景（oracle 实测帧/检查点/provisions）→全 match、legacy 回归。
- WP2.5 收口与出口：门禁/基线/`gates/cli.py all` 披露、退役账本 S1 更新、开发规划/findings/规格状态、`v-stage2-s1-exit` 独立复核、提交。
- 每个 Task 的 Files/Interfaces/Steps/测试/门禁/复核/提交要求见 `docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md`（Task 1–2=WP2.1；Task 3=WP2.2；Task 4=WP2.3；Task 5–7=WP2.4；Task 8=WP2.5）；每步独立 verifier pass 才算完成。
