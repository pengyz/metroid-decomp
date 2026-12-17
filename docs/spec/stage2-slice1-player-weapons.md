# 阶段 2 切片 S1 规格：玩家与武器（动作/物理/受击/能量/死亡 → 光束/导弹/炸弹/投射物）

> 状态：定稿待复核（2026-12-17 重写定稿；待独立对抗复核 `v-spec2-s1`）。
> 上位：[现代化等价重写宪章](../design/modern-rewrite-charter.md) §3–§4、[现代化等价重写开发规划（阶段 0–4）](../design/modern-rewrite-development-plan.md) §5 切片 S1。
> 前序：[阶段 1 规格](modern-kernel-foundation.md)、[表现层契约测试台规格](presentation-contract.md)、[旧核心退役账本](../design/legacy-retirement-ledger.md) §3/§9。
> 规范性行为来源（旧核心冻结只读 + ROM 取证；本规格只固化范围、边界、契约扩展与偏离/纠正项，未列出的逐帧细节以这些取证与旧核心函数为规范来源，实施时逐函数对照并写等价测试）：
> - `docs/spec/samus-action-state-machine.md`、`samus-movement.md`、`weapon-proj-slot.md`、`player-damage-chain.md`、`player-death-chain.md`、`items-equipment.md`、`samus-ram-face.md`
> - `docs/findings/{samus-jump-fire-chain,shooting-aim-bugs,wave-beam-ram-aliasing,samusgear-gate-map,bomb-and-tile-blast,morphball-trajectory-root,mechanism-scene-morphball,bullet-explode-move-order,tile-collision-judgement}.md`
> - 旧核心：`crates/game-core/src/samus/{handler,physics,integrators,health_change,state}.rs`、`crates/game-core/src/weapon/{projectile,bomb}.rs`、`crates/game-core/src/frame/{nmi,tick}.rs`、`refs/m1disasm/SRC/prg7_engine.asm`。
> - 阶段 1 交付：`docs/findings/stage1-vertical-slice.md`、`docs/superpowers/plans/2026-12-17-stage1-vertical-slice.md`。

## 1. 范围与出口

### 1.1 切片范围（S1 = 玩家与武器）

把「玩家」整块语义迁到新内核：输入意图解码（沿/连发）、全部玩家动作状态机与物理、受击/能量/无敌、死亡/爆炸/结束接口、光束/导弹/炸弹三系武器与玩家投射物的飞行/碰撞/爆炸/炸瓦语义，以及新生命初始化。

范围内：
1. **输入意图**：held/change/retrig 每 tick 解码；`SELECT` 在 Game 中切换导弹模式（条件见 §4.5 的 R-WM 与 §4.6 的 R-ORDER）；`START` 在 Game 中不响应；物理激活语义承接阶段 1（首个非 START/SELECT 操控输入）。
2. **玩家动作**：10 态 `PlayerAction` 的进入/退出/逐帧顺序：Standing/Running/Jumping/Rolling/AimingUp/JumpingAimingUp/Dead/Exploding；EnteringDoor(5)/Elevator(9) 仅保留枚举格，S1 不产生（S2）。
3. **物理**：Q8.8 积分器、水平/垂直加速度与限幅、重力、变高跳、逐像素位移、8px 对齐碰撞门、`tile>=0xA0` 阻挡、撞顶半速反转（不清 AccelY）、落地清 AccelY、水平碰撞停速；滚球/上指/空指的物理分支；`apply_damage` 击退注入。
4. **受击/能量/无敌**：`apply_damage(source, raw)` 语义入口（伤害源调用方属 S2/S3，S1 提供入口+单测）；BCD 扣血规则；Varia 半伤（gear bit `VARIA=0x20`）；受击 i 帧 `$70=50` 逐帧递减、击退初速 `speedY=-3/accelY=56` 与 50 帧推速 3→2→1→0（每 16 帧）、闪烁 quirk（`$73 bit7` 且偶帧）；低血蜂鸣条件；`HealthChange` 区值表（Brinstar 0x80/Norfair 0x100/Kraid 0x200/Tourian 0x300/Ridley 0x240）作为常量供伤害源使用。
5. **死亡/爆炸**：`health→0` 判死（`SubtractHealth` 的 BCD 判据：`(Health&0xF0)|(Health+1)==0` 或高字节借位）；`Dead` 25 帧（`ObjectCounter` 0..0x19）→`Exploding` 40 帧→`SetTimer(4,4)` 语义回调（`GameOverRequest`，流程属 S5）；死亡期间不受伤、不响应操控输入。
6. **武器**：
   - 光束：普通（含长束 gear `LONG_BEAM=0x04`：`HasBeamSFX|=0x80`，寿命规则按旧核心/ROM）、波束（`WAVE_BEAM=0x40` 且非导弹模式→status 2）、冰束（`ICE_BEAM=0x80` 且非导弹模式→status 3、`HasBeamSFX|=1`）；优先级与互斥按 §4.5。
   - 导弹：`MissileToggle` 模式；开火仅在非空槽且槽 0 为空时发导弹（见 §4.5 的 R-WM）；`MissileCount` 递减、归零退出模式、`SelectSamusPalette` 语义（颜色呈现属 S6/呈现层，仅保留状态切换）；`DieDelay=0xFF`。
   - 炸弹：`gear BOMBS=0x01` + FIRE 沿 + `speedY==0` + `onElevator==0` + 空槽（D/E/F 顺序）→放置；倒计时（仅奇数帧减少 `DieDelay` 0x18→0）→爆炸 5 相位炸瓦；可炸瓦 `$80-$9F`（Brinstar）/`$70-$9F`（其他区；`IsBlastTile` 特例按旧核心/ROM）。
   - 投射物：3 槽语义等价 `Projectile` 值对象（不暴露机器布局）；状态：`Empty/NormalBeam/WaveBeam/IceBeam/Exploding/BombPlaced/BombCountdown/BombExplode/Missile`；出屏清槽、撞瓦爆炸、撞敌引爆、波/冰穿瓦规则按 ROM（`DIVERGENCES 0xD522` 校正，见 §4.5 与 §7）。
   - 瓦片破坏结果是 S1 模拟输出（`Sim::destroyed_tiles()` 语义集合/列表，纯函数测试）；不改变 `RoomLayout` 持久化/呈现（S2）。
7. **新生命初始化**：`Player::reset_to_new_life()` 语义（位置/生命/速度/槽/输入锁与阶段 1 `new_ready` 一致），供 S5 调用。

### 1.2 不在范围（各归切片）

- S2：滚动/相机/房间切换/门/电梯/加载；瓦片破坏的持久化/绘制；HUD；`world.room` 逻辑化。
- S3：敌人 AI/动画/攻击/敌弹生成/敌人受伤与死亡、`enemy_hit`/`enemy_killed` 敌人侧语义；S1 只提供投射物-敌人命中判定入口（`player_hit_enemy` 语义接口/查询）不引入敌人状态。
- S4：道具生成/拾取/掉落/能力写入与计数规则、地图/存档。
- S5：密码/Continue/Intro/结局/`PrepareGameOver`/Title 重开。
- S6：音频（S1 只保留 `sfx_triggered` 语义与 `HasBeamSFX`/SFX 状态位等价模拟，不写 APU）。
- 阶段 3 现代化特性与 UI。

### 1.3 切片完成判据（出口）

1. §6 契约扩展（字段/事件/`provisions`/场景/工具）实现，`pytest tools/tests/test_contract_*.py` 全绿；`run.py check` 通过且 `mapping_version` 已按新清单重算。
2. 新增 `s2-s1-*` T2 场景在 `--kernel modern` 下 `run.py run <id> --kernel modern --runs 3` 全 `match`（无 not_covered/diverge/error）；既有 s1-* 4 场景与阶段 0 场景回归不改变结果（legacy 11 场景基线读数不变）。
3. 门禁：`cargo test --workspace` 全绿并更新 `rust_test_count` 基线（只升不降，带说明）；`gates/cli.py check` PASS=26 FAIL=0（无新增失败/SKIP）；`architecture-boundary` strict=0、legacy 基线不增；`dependency-direction` 0 违例；`gates/cli.py l4` 不回退（如实记录）；`gates/cli.py all` 的既存失败如实披露不扩增。
4. 每个 WP 独立 verifier `verdict=pass` 记录入 `docs/findings/stage2-slice1-player-weapons.md`；切片出口另派 `v-stage2-s1-exit` 按本 §1.3 与 §8 逐条复核。
5. 旧核心 `crates/game-core` 不改；`docs/design/legacy-retirement-ledger.md` 按实测更新 S1 项；新内核公共 API 不破坏旧核心 1553 测试与 legacy 路径。
6. T1 any%（`t1-any-6725m` 整片 28,690 帧）与 S1 可达子集：如实记录 oracle 输入路径与第一分歧，不伪造通关；S1 未到结局的缺口登记在 findings/规格。
7. 文档同步：本规格状态、开发规划进度、findings、计划勾选；未实现项不得写成完成。

## 2. 架构与边界

| crate | S1 职责 | 依赖 |
|---|---|---|
| `game-domain` | 语义类型扩展：10 态 `PlayerAction`、`Facing`、`Position`、`Health`（语义能量）、投射物/武器/伤害值对象、扩展 `GameEvent`、`AbilitySet` 复用；无 NES 地址/字节面 | 无 |
| `game-sim` | 玩家状态机/物理/受击/死亡/输入解码/武器/投射物/炸弹/`Sim` 组合；确定性、无 I/O、无 `std::env::var*` | `game-domain`、`game-data`（只读：房间瓦片/区域/砖块表） |
| `game-shell-pc` | `--kernel modern` 接线：契约投影、`ScenarioSpec.provisions` 应用、`--contract-provision` 等显式参数；legacy 路径不变 | 既有 |
| `tools/contract/*` | 契约字段/事件/`provisions`/场景扩展、oracle 检测器、校验与测试 | 既有 |
| `game-present*` | 阶段 2 后续切片扩展；S1 不新增呈现要求（投射物/炸瓦呈现属 S2） | 既有 |

硬规则（继承宪章 §3.4 与阶段 0/1 约束）：
- `game-domain`/`game-sim`/`game-present` 目录（strict）零架构门禁命中：不得出现 24 个禁用 NES 标识符（含 `ppu`、`vram`、`zeropage`、`bank`、`pulse` 子串等——注意 `impulse` 会命中 `pulse`）与 0x 地址区间字面量；常量用具名语义值/十进制整数（新地址只在 `game-shell-pc`/`tools/contract` legacy 目录中出现）。
- 不读时钟/环境/随机；不出现 `std::env::var*` 行为开关（`no-env-hooks`）。
- 旧核心冻结：不修改 `crates/game-core`；新内核不得依赖旧核心（`game-sim` 依赖中不得出现 `game-core`）。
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
- 状态字节映射：`0..=9` 对应上表序号；`0xFF`（Begin 哨兵）与 bit7 置位的值在旧核心按 Stand 处理，但新内核不产生；`PlayerAction` 值守恒在 10 态内。契约投影 `player.action` 字符串：`standing/running/jumping/rolling/aiming_up/entering_door/jumping_aiming_up/dead/exploding/elevator`（其他值 "other"，正常流不出现）。
- 字段：`action: PlayerAction`、`facing: Facing{Left,Right}`、`position: Position{x:i32,y:i32}`、`health: Health{energy:u16}`（语义 0..999，BCD 值见 §5.2）、速度/加速度/子像素/`jump_displacement: i16`/`max_speed_source`/`gravity_accel`（高跳 18、普通 24）/`physics_active`；受击/无敌：`invulnerable_frames: u8`（初始 0，受击置 50）、`knockback_phase/knockback_dir`、`knockback_is_bomb`、`low_health_beep`（语义标志）；死亡计时 `death_frame_counter`。
- 能力集：复用 `game_domain::AbilitySet`（MORPH_BALL=bit0、MISSILES=bit1、BOMBS=bit2、ICE_BEAM=bit3、WAVE_BEAM=bit4、LONG_BEAM=bit5、HIGH_JUMP=bit6、VARIA_SUIT=bit7、SCREW_ATTACK=bit8）。与旧 `$6878` gear 字节的边界映射（唯一允许出现 gear 位字面量的适配函数，A 级证据）：
  | 语义能力 | gear 位 | 语义能力 | gear 位 |
  |---|---|---|---|
  | MORPH_BALL | 0x10 | BOMBS | 0x01 |
  | HIGH_JUMP | 0x02 | LONG_BEAM | 0x04 |
  | SCREW_ATTACK | 0x08 | VARIA_SUIT | 0x20 |
  | WAVE_BEAM | 0x40 | ICE_BEAM | 0x80 |
  - MISSILES 无 gear 位：由 `max_missiles>0 || missiles>0` 表达（契约不观测 derived abilities，只观测 `player.gear` 原始字节与 count）。
- `Player::reset_to_new_life()`：初始 `Standing`、位置 (128,176)（起始房间语义，阶段 1 已验）、health=300、速度/加速度/子像素清零、`physics_active=false`、弹槽空、无敌/击退/计时清零；对应旧 `SamusInit`+`SamusIntro` 到 `sa_Begin` 的语义初态（S5 负责调用时机与流程）。

### 3.2 投射物/武器/炸弹

```rust
pub enum ProjectileState {
    Empty, NormalBeam, WaveBeam, IceBeam, Exploding,
    BombPlaced, BombCountdown, BombExplode, Missile,
}
pub struct Projectile { pub slot: u8, pub state: ProjectileState, pub position: Position, pub velocity: (i32,i32), /* 语义字段 */ }
```
- 3 个语义槽（0..=2），对应旧槽 0/1/2（`$03D0/$03E0/$03F0`）。状态语义：
  - 旧状态 1（普通弹，向前/向上；长束 gear 经 `HasBeamSFX` 位影响寿命/穿透 quirk，按旧 handler/ROM 规则实现）→`NormalBeam`
  - 2→`WaveBeam`；3→`IceBeam`；4（子弹/导弹/波/冰命中后的爆炸播放状态）→`Exploding`；5、8→`BombPlaced`（旧 `wa_LayBomb=8` 与未用 5 归并）；6、9→`BombCountdown`；7、10→`BombExplode`；11→`Missile`；0→`Empty`。
- 炸弹破坏瓦片结果：`DestroyedTile{x:u8,y:u8}` 语义集合 `Sim::destroyed_tiles()`（按爆炸发生顺序追加、去重），S1 纯函数/单测覆盖；不修改 `RoomLayout`，不进入 T2 契约（S2 世界/呈现）。
- 投射物-怪物命中接口：S1 提供 `PlayerProjectile` 命中判定查询（语义：与给定敌人包围盒重叠时返回命中）供 S3 调用；S1 不实现敌人状态。S1 场景不依赖敌人。

### 3.3 输入意图

- `InputIntent { held: Buttons, changed: Buttons, retrig: Buttons }` 由固定解码器每 tick 生成（等价旧 `ReadJoyPads`；`Buttons` 语义位 shoot/jump/select/start/up/down/left/right，旧位序 A/B/Select/Start/Up/Down/Left/Right）：
  - `if new != old { changed = ((old & !shoot_raw) ^ new) & new }`（`shoot_raw=0x40` 对应 B；即 B 位在 old 中被屏蔽——其它键变化时 B 也在 changed 中）；`retrig = changed`；`retrig_delay = 32`。
  - `else { changed = 0; retrig = 0; retrig_delay = retrig_delay.wrapping_sub(1); if retrig_delay == 0 { retrig = new; retrig_delay = 8 } }`
  - `old = new`。状态跨 Title→Game 连续维护（从 `Sim::new` 起每 tick 更新；`Sim` 初始化状态 `old=0, retrig_delay=0`）。
- `Buttons` 位定义（语义）：`right,left,down,up,start,select,shoot,jump`；解码器把旧 8 位映射到语义 `Buttons`（不暴露地址）。
- 物理激活：承接阶段 1 口径——首个 `held` 含非 START/SELECT 操控位（right/left/down/up/jump/shoot）的 tick 起 `physics_active=true`；未激活前玩家输入不改变动作/位置。窗口 START/SELECT 不激活。
- `START` 在 Game 中不产生玩家/武器行为（流程输入属 S5）；`SELECT` 在 Game 中只参与导弹模式切换（§4.5/§4.6）。

## 4. 模拟规则

> 旧核心函数是逐帧行为的规范来源。以下列出阶段 1 未覆盖的 S1 规则要点；未列出的动画帧、音效标志、`anim*` 状态只在与物理/事件/契约交叉时保真实现，不进入 T2 字段。

### 4.1 动作状态机（R-PA）

- **R-PA-1（Standing）**：无操控输入保持；有方向/上沿：按旧 `SamusStand`——输入掩码 `held&(down|left|right)`，若为 0 则看 `changed&up`；`bit_scan` 得 0(right)/1(left)/2(down)/3(up)（掩码 0 则保持 Stand）：bit0/1 写 `facing` 并置 Running；bit2 尝试进入 Rolling（经 `SetSamusRoll` 条件：具备 MORPH_BALL 且 `accel_y==0`，否则回 Standing）；bit3→AimingUp；之后同 tick 执行新状态的入口。`changed.jump`（且激活）→Jumping（`SetSamusJump`：`speed_y=-4`+加速度、`player_jumped` 事件、本 tick 不位移，见阶段 1）；`(changed|retrig)&shoot`→开火链路（§4.5）；`changed.up` 且无方向→AimingUp；`held.up` 时落地/停步通过 `settle_to_stand` 回到 AimingUp（旧 `set_samus_stand_no_footstep` 语义：若 `held.up` 则 status 4/AimingUp 否则 Standing）。
- **R-PA-2（Running）**：地面：按住左右 → 加速（`accel_x=±48`、地面限幅 24 Q8.8）与转向（方向反转时按旧 `SetSamusRun` 规则；`facing` 更新）；无左右 → `settle_to_stand`；空中子态（跑跳后仍 Running）按旧 `SamusRun` 的空中分支（无新 `player_jumped` 事件；落地按旧规则回地面/Stand）；`changed.jump` 地面→跑跳（`speed_y=-4`、`accel_y`/`max_speed_air=18`；不产生 `player_jumped`；动作保持 Running）；UP 按住只影响动画不改变动作/物理；`(changed|retrig)&shoot` 开火。
- **R-PA-3（Rolling）**：进入条件见 R-PA-1（Stand + DOWN 或 AimingUp + DOWN；具备 MORPH_BALL 且 `accel_y==0`）；`SetSamusRoll` 仅在这些条件满足时生效（否则回 Standing）。滚球物理/碰撞盒按旧 `SamusRoll`+`physics.rs`：保持滚动、方向加速/减速、空中滚落、`object_check_move_up` 起身探测（`y - radius - 8` 测试点、8px 门、临时半径 `radius+8`；成功则 `y-=11`、`settle_to_stand`（UP 仍按则 AimingUp））；B 放置炸弹（R-WBOMB）；受击/死亡照常。滚动中不发射光束（B 只放炸弹），UP/A 的起身判定按旧 `SamusRoll`：`(changed.up||changed.jump) && !held.down` 尝试起身。
- **R-PA-4（AimingUp/JumpingAimingUp）**：Standing 按 UP 或被 `settle_to_stand` 带入 →AimingUp；左右→Running（带 UP 的 Run）；DOWN→Rolling 条件同上；`changed.jump`→JumpingAimingUp（`SetSamusJumpPntUp`：起跳 `speed_y=-4`、`accel_y=18`）；shoot→开火（方向：held.up 时向上，否则前向）；松开 UP→Standing。Jumping 中 UP 按住→JumpingAimingUp（`anim` 0x35 语义；保持到落地）；空中 `shooting`：held.up→向上，否则向前（无空中向下射击——`shooting-aim-bugs`）；落地按旧 `samus_jump_tail`：若 state 6 先经 PntUp 再落到 Stand/AimingUp（UP held）——该 quirk 语义保持（`JumpingAimingUp` 落地后动作由 `settle_to_stand` 决定）。
- **R-PA-5（Dead/Exploding）**：死亡进入即 `action=Dead`、`player_died` 事件（当 tick 仅触发一次）；不响应输入/开火/跳跃/移动，不受伤；`Dead` 计时 25 帧（旧 `ObjectCounter` 到 0x19）→`Exploding`（`animDelay=40`/40 帧）→结束时请求 `SetTimer(4,4)` 语义（`Sim::outcome` 返回 `GameOverRequest` 或等价，S5 消费）；不产生其他事件。受击 i 帧/无敌与死亡态交互按旧 `CheckHealthStatus` 顺序。
- **R-PA-6（动作顺序）**：每 tick 玩家 handler 顺序按旧 `samus_handler`（物理与动作入口尾部派发顺序保持：Stand→Run/Jump/Roll/PntUp 同 tick；Run 地面变向/起跳/停步的顺序；Jump tail 的 UP/开火/落地顺序）。转换规则实现时逐函数对照旧 handler 的等价测试；`player.action` 记录 tick 结束后的动作。

### 4.2 物理（R-PH）

- 继承阶段 1：水平 accel ±48、地面限幅 24、空中 18、重力 24、下落加速 26（如旧）；跳初速 -4；钳位 [-6,+5]；变高跳 `speed_y<0 && jump_displacement>=32 && !held.jump`（已在阶段 1 验证）；`jump_displacement` 逐像素 ±1、落地不清；半宽 4/半高 15（滚球时按旧 handler 半径切换/偏移）；8px 对齐门；`tile>=160` 阻挡；撞顶半速反转不清 AccelY；落地清 AccelY。
- 滚球碰撞/物理按旧 `SamusRoll`/`physics.rs` 逐条实现（半径变化、起身测试、滚球加速度/上限、空中滚落）。
- 岩浆：按旧 `lava_and_move_check`/`vert_integrate` 的几何条件（`scroll_dir` 影响 `y>=0xD8` 判定属 S2 滚动；S1 静态房间 y<0xD8 基本不可达，定义 `LavaRule` 接口 + 无滚动路径常量实现，登记 S2 集成缺口）。
- 受击击退物理：`apply_damage` 写入 `speed_y=-3(speedY=FD)`、`accel_y=56(0x38)`、`knockback_dir`、`$73` bomb 标志（见 §4.3）；每帧按旧 `CheckHealthStatus` 顺序递减无敌与推速。
- 不滚动/不换房：继续沿用阶段 1 `defer_if_load_consumed` 已记录的 3px 偏差边界；S1 场景不得触发滚动/房加载；不得用比较器/容差掩盖。

### 4.3 受击/能量/无敌（R-DM）

- `Player::apply_damage(raw_amount: u8, source: DamageSource)`（语义入口；`DamageSource::{EnemyContact, EnemyProjectile, Lava}` 中敌源由 S3 调用）：
  1) 若 `action` 为 Dead/Exploding（`IsSamusDead` 语义：7/8）→忽略并返回；2) 若 `invulnerable_frames>0`（`$70!=0`）→忽略；3) Varia（gear VARIA）→伤害值按旧 BCD 半伤规则（`HealthChange` 右移+进位修正，`AddToHealth`/`SubtractHealth` 等价）；4) BCD 减法（两字节分别 BCD，借位规则按旧 `SubtractHealth`；`HealthChange` 为 CD 区值表用于敌撞/敌弹，实体伤害输入经旧 `SubtractHealth`）；5) 判死：`(hi&0xF0)|(lo+1)==0` 或借位 → 死亡流程（R-PA-5），否则设置受击 i 帧/击退（旧 `CheckHealthStatus`：`invulnerable_frames=0x32`、`knockback_dir=0xFF`、`$73` 由 `$77` 判定、`speed_y=0xFD`、`accel_y=0x38`；若受击时 `isHit` 位等细节按旧）；6) 低血蜂鸣阈值按旧 `CheckHealthBeep` 语义设置标志（音频 S6）。
- 无敌计时每 tick 递减并处理推速：当 `invulnerable_frames>0` 按旧 `CheckHealthStatus` 逻辑（`delay=invulnerable_frames`, 推速 `a=delay>>4`、`delay<3` 归零速度、`speed_x` 按 knockback_dir 符号注入；`$73 bit7` 且 `FrameCount` 偶数时 anim 闪烁）；无敌结束继续正常物理。
- 伤害的 `HealthChange` 区值表：Brinstar 0x80 / Norfair 0x100 / Kraid 0x200 / Tourian 0x300 / Ridley 0x240（原始 BCD 表示；Tourian type 0/1 免疫 bit4 门作为常量语义，旧 Rust 缺口登记不照搬错误）。
- 契约观察：`player.health`（BCD u16le raw）、`player.invulnerable`（`$70` 非零）、`player_damaged`/`player_died` 事件。

### 4.4 死亡/爆炸（R-DT）

- 判死→`Dead`（`action=Dead`；`player_died`）；`Dead` 持续 25 帧（爆炸动画 `ObjectCounter` 0→0x19）→`Exploding`（`status=8`、40 帧）；结束请求 `SetTimer(4,4)` 语义回调；期间 `player.action` 反映状态，其他行为静止；死后不受伤。
- 死亡时仍写入击退初速等旧核心 quirk 值（`speedY=FD`/`AccelY=38` 按旧顺序），但物理/输入不生效。
- `reset_to_new_life` 见 §3.1。

### 4.5 武器与开火（R-WB/R-WM）

- 开火触发：`(changed|retrig)&shoot`（B 沿或连发），且动作/物理激活允许；每次触发一次 `FireSamusProjectile` 等价流程；找不到空槽→无动作（不产生事件、不消耗）。方向：`held.up` →向上（`fire_upwards`）否则向前（`fire_forwards`）；空中按 `DOWN+B` 不会向下（同旧 ROM/`shooting-aim-bugs`）；方向与 `facing`/`prev_held` 语义按旧 handler。
- **普通/波/冰**（`fire_forwards`/`upwards`）：
  - 空槽按 0,1,2 顺序找 `Empty`；置 `status`：先初始化普通弹（`status=1`），随后 `if gear&WAVE!=0 && missile_mode==0`→`WaveBeam`（status 2）；`if gear&ICE!=0 && missile_mode==0`→`IceBeam`（status 3；同时置 `HasBeamSFX|=1`）；否则导弹模式分支见下；均不匹配→普通弹。
  - 优先级：波优先于冰（旧 `apply_wave_beam` 在 `apply_ice_beam` 前；gear 写互斥使正常不同时存在，但实现按旧顺序：若同时具备且非导弹→最终哪个 status 以旧代码为准——按旧 handler 两次 `apply_*` 都写，后写覆前？实现按旧函数顺序并写测试钉死；见 §7 取证备注）。`HasBeamSFX|=0x80` 当 gear LONG_BEAM。
  - 寿命/速度：向前 `speed_x=±4`（按 facing，右 +4）、`speed_y=0`；向上 `speed_x=0`、`speed_y=-4`；普通弹 `DieDelay=0x0C`（旧）；`onScreen=1`。cannon 起点偏移按旧表（语义化：向前 `位置偏移`+`y-6`；向上 x±1、y-20/-16；具体数值只在 `game-sim` 内部常量，经 T2 事件/弹槽状态与单测验证；不进入契约字段）。
  - 投射物更新：槽 0,1,2 顺序；`NormalBeam`：出屏判断→命中敌人→撞瓦→寿命递减→移动；`WaveBeam`：按旧轨迹表 12 项切换方向/速度（水平/垂直两种；每项 1 帧 duration；`WaveDir` 等语义）并穿土瓦移动（按 ROM `07:D609`：`tile>=0xA0` 通行；`<0xA0` 触发砖爆/门规则且波束仍 Move，按 carry 决定后续爆炸/存活）；`IceBeam`：普通弹物理+冻结标志（冻结敌人属 S3，仅接口语义）；`Missile`：`DieDelay=0xFF`、命中/撞瓦→`Exploding`；`Exploding`：按旧状态持续帧数后清槽或转状态（`UpdateBulletExplode` 时序按旧）；炸弹状态机见 R-WBOMB。
  - 撞敌判定：S1 定义投射物-敌人查询接口与碰撞语义（命中→`Exploding`/冰冻结标志/波束穿透规则按旧）；敌人反应/伤害归 S3；S1 单测用桩。
- **导弹（R-WM）**：`SELECT` 沿/连发且 `MissileCount>0` →`MissileToggle ^= 1`（旧 `CheckMissileToggle` 在每帧 WorldUpdate 尾；下一 tick 生效；无条件 gear 门；`SelectSamusPalette` 语义）。导弹模式下的开火：仅当找到的空槽是槽 0（`$03D0`）且 `missile_mode!=0` → 发导弹（`status=0x0B`、`DieDelay=0xFF`、`MissileCount-=1`、若 count 归零则 `MissileToggle-=1` 退出导弹模式）；若空槽非 0（slot1/2）则仍发普通/波/冰弹（按旧 `SearchOpenSamusProjectileslot` 的 slot0 判定）。`MissileCount==0` 时 SELECT 不切换；导弹模式但无槽 0 空位→开火走普通弹分支（按旧逻辑）。`player.missiles` 投影 `$6879` 原始值；`player.missile_mode` `$010E`。
- **炸弹（R-WBOMB）**：`CheckBombLaunch`：`gear BOMBS (0x01)` 必须（**按 ROM 07:D150；旧 Rust `weapon/bomb.rs:40` 的 0x02 错位不照搬，登记旧核心差异**）；FIRE 沿/连发；`speed_y==0`（整数）且 `onElevator==0`；槽 0..2 顺序找空→`BombPlaced`（旧 status 8）、位置旧语义（`y+4` 等，内部）、`DieDelay=0x18`；`s2` 契约 `player_bomb_placed`。倒计时仅奇数帧递减（旧 `FrameCount&1`）→到 0 转 `BombExplode`（status 0x0A）；爆炸期按旧 5 相位（每帧 `DieDelay` 1..5 决定中心/上/下/左/右范围）调用炸瓦逻辑：房间内可炸瓦（Brinstar `$80-$9F`；其他区 `$70-$9F`；`IsBlastTile` 特例按旧）追加到 `destroyed_tiles()`；动画结束清槽。炸弹不伤害玩家（按旧，S1 无敌人）。`TileBlast` 槽语义仅内部（S2 呈现/世界）。
- **发火事件**（契约按 §5.2 检测 RAM 状态）：`player_shot` = 任一槽 `Empty→{NormalBeam,WaveBeam,IceBeam}`；`player_missile_fired` = 任一槽 `Empty→Missile`；`player_bomb_placed` = 任一槽 `Empty→BombPlaced`。同一帧多槽变化各事件各至多一次；事件按 `_EVENT_ORDER` 排列（§5.3）。

### 4.6 逐帧模拟顺序（R-ORDER）

`Sim::tick(intent)` 在 Game 状态下按旧 `WorldUpdate` 语义等价顺序：
1) 输入解码（`InputDecoder::decode(held)` 更新 intent；Title 分支仍按既有流程使用 held/prev_start，不改阶段 1 行为；解码器状态跨帧连续）；
2) 投射物更新（旧 `UpdateSamusProjectiles`：槽 0→1→2；飞行/爆炸/炸弹布放/倒计时/爆炸/炸瓦结果）；
3) 玩家更新（动作 handler→物理/受击无敌/死亡计时；开火生成新投射物发生在玩家 handler 内；`CheckMissileToggle` 的 SELECT 切换在玩家更新之后/WorldUpdate 尾）；具体每 tick 内“投射物先更新、玩家后更新”的次序按旧 `WorldUpdate`：`UpdateSamusProjectiles` 在 `UpdateSamus` 之前（历史取证 b622：UpdateAllEnemies→UpdateSamusProjectiles→UpdateSamus→…→CheckMissileToggle），S1 实现必须保持（否则同帧生成弹体先移动的差异会被 T2 抓出）；
4) `CheckMissileToggle`（SELECT 切换，tick 尾、下一 tick 生效）；
5) 事件排序/产出：按事件产生顺序收集，同一 tick 多事件按固定 `_EVENT_ORDER` 排序输出（`game_mode_changed` 等阶段 1 事件保持原有位置；新增事件插入顺序见 §5.2）；
6) `Sim` 公开访问器供契约投影（`player()`、`projectiles()`、`abilities()`、`destroyed_tiles()`、`outcome()` 等）。

## 5. 契约扩展（向后兼容，`since: "s2"`）

> 工具：`tools/contract/schema.py`、`oracle_adapter.py`、`compare.py`、`run.py`、`inputs.py`、`oracle_driver.py`；清单：`data/contract/{observation_map,scenarios,tolerances}.json`。新增后必须重算 `observation_map.mapping_version`，`run.py check` 通过；既有 16 场景不声明新字段/事件时输出流/比较结果不变（回归测试）。

### 5.1 新观察字段（全部 `since: "s2"`，`status: "verified"`，带 evidence）

| 字段 id | type | oracle rule/addr | 语义（契约值） | 说明/证据 |
|---|---|---|---|---|
| `player.action` | str | derived（读 `$0300`；内部规则由 `oracle_adapter` 注册） | `standing/running/jumping/rolling/aiming_up/entering_door/jumping_aiming_up/dead/exploding/elevator` | 旧 `$0300`；`samus-action-state-machine.md` §2；非 0..9 值→`"other"`（实现断言不产生） |
| `player.facing` | str | derived（`$004D` bit0：0=`right`、1=`left`） | `right`/`left` | `samus-ram-face.md`（`SAMUS_DIR=$004D`）；证据 `constants_ram.asm:589` 等地址以 `ram_map.rs` 为准 |
| `player.gear` | int | `ram_u8` `$6878` | 旧 gear 原始字节（0..255） | `items-equipment.md` §1 / `ram_map.rs:214` |
| `player.missiles` | int | `ram_u8` `$6879` | 当前导弹数原始字节（`MissileCount`） | `items-equipment.md`；`samus-ram-face.md`；旧 `ram_map.rs` 常量名 |
| `player.max_missiles` | int | `ram_u8` `$687A` | 导弹上限原始字节 | 同上 |
| `player.missile_mode` | bool | `ram_bool` `$010E` | 非零=导弹模式（`MissileToggle`） | `weapon-proj-slot.md`/`ram_map.rs` `MISSILE_TOGGLE` |
| `player.invulnerable` | bool | `ram_bool` `$0070` | 非零=处于受击无敌（`$70` 计时） | `player-damage-chain.md`；`ram_map.rs` `SAMUS_INVINCIBLE_DELAY` |
| `player.projectile_0` | str | derived（读 `$03D0` status） | `empty/normal_beam/wave_beam/ice_beam/exploding/bomb_placed/bomb_countdown/bomb_explode/missile/other` | 弹槽 0（`SAMUS_PROJECTILE_0`） |
| `player.projectile_1` | str | derived（`$03E0`） | 同上 | 弹槽 1 |
| `player.projectile_2` | str | derived（`$03F0`） | 同上 | 弹槽 2 |

- 旧状态→语义映射：0→empty；1→normal_beam；2→wave_beam；3→ice_beam；4→exploding；5/8→bomb_placed；6/9→bomb_countdown；7/10→bomb_explode；11→missile；其他→other。`oracle_adapter` 须为 derived 字段注册 getter（读相应地址）并加入 `DETECTOR_ADDRESSES` 依赖（含 `0x004D`、`0x0070`、`0x6878`、`0x6879`、`0x687A`、`0x010E`、`0x03D0/3E0/3F0`、`0x0300`；不重复遗漏）。
- `player.health`/`position_x/y` 保持阶段 0/1 语义（health=BCD u16le raw：300→768；position 像素坐标）；`world.area/room` 不变。
- `schema.py` 需允许新字段派生：`eval_field` 注册 `player.action/facing/projectile_0/1/2` 的 derived 计算（复用字段表 `oracle.rule == "derived"`；不得让 derived 字段进入 `capture_addresses` 的显式地址迭代，但需在 `DETECTOR_ADDRESSES` 覆盖其读地址）。

### 5.2 新事件（`since: "s2"`）

| 事件 id | data | oracle 检测（RAM 状态转移） | 语义 |
|---|---|---|---|
| `player_shot` | `{}` | 任一槽 status `0→{1,2,3}`（收紧阶段 1 的 0→非 0） | 光束（普通/波/冰）生成 |
| `player_missile_fired` | `{}` | 任一槽 status `0→11` | 导弹生成 |
| `player_bomb_placed` | `{}` | 任一槽 status `0→{5,8}` | 炸弹放置 |
| `player_damaged` | `{"health": int}` | `player.health` 的 u16le 原始值比上一 tick 下降（受击伤害后） | 受击；`health`=伤害后原始 u16le 值（300→768） |
| `player_died` | `{}` | `player.action` 由非 dead/exploding → dead 或 exploding（现状非{7,8}→{7,8}） | 死亡开始（不变，沿用） |

- `_EVENT_ORDER`（新）：`ending_reached, game_mode_changed, area_changed, room_entered, player_jumped, player_shot, player_missile_fired, player_bomb_placed, player_damaged, player_died, enemy_killed, item_collected, sfx_triggered, password_submitted`；`oracle_adapter.build_stream` 与 impl 输出都按此序过滤/排序。
- `EVENT_IDS` 白名单同步加 `player_missile_fired`/`player_bomb_placed`/`player_damaged`（`schema.py` 与 `observation_map.json`）；`EVENT_CATEGORIES` 已有对应类别；每个新检测器在 `oracle_adapter` 注册并进 `DETECTOR_ADDRESSES`。`detect_player_shot` 改 0→{1,2,3}；`detect_player_missile_fired` 新；`detect_player_bomb_placed` 新；`detect_player_damaged` 新（按 health u16le 下降，frame 内变化顺序待 oracle 验证后定）；同帧多槽→事件一次。
- 同 tick 多事件顺序：按 `_EVENT_ORDER` 排序（`oracle_adapter.build_stream` 以固定事件顺序枚举并调用检测器；impl 按同样顺序插入 `Sim` 事件列表再映射为 `GameEvent` 输出；T2 `compare` 按事件类型分别匹配，顺序正确性由 `player_*` 同帧并发场景单测验证）。

### 5.3 场景 `provisions`（契约扩展，可选）

- 场景 JSON 新增可选 `provisions: [ {"frame": F, "name": NAME, "value": V} ]`（缺省空；仅 `scenario_case` 必需字段不变，向后兼容）。`schema.validate_scenarios` 校验：F 为 `1..=end_frame` 的 int；NAME∈{`gear`,`missiles`,`max_missiles`,`health`,`missile_mode`}；V 为 int 且 `gear/missiles/max_missiles` 0..=255、`health` 0..=999（语义能量，oracle 转为 BCD 300 等写入）、`missile_mode` 0/1；同场景同 frame 同 name 不得重复；未知 name/越界/重复→校验错误（错误文本含场景 id）。
- oracle 注入：`oracle_driver.prepare_capture_inputs` 把每条 provision 转为一条夹具（`fixtures`），帧号=`pre_roll_frames + F`（scenario_case 的 P 由 `oracle_alignment` 给出，movie_slice 不允许 provisions）；写入地址映射（边界适配，A 级）：gear→`$6878` u8；missiles→`$6879` u8；max_missiles→`$687A` u8；health（语义 0..999）→BCD 小端写 `$0106/$0107`（300→`0x00,0x03`；与 `player.health` 一致）；missile_mode→`$010E` u8。夹具在原始帧 `P+F` 的 tick 前写入（FCEUX Lua `if f == ... then memory.writebyte`，与现有 fixtures 同机制；与既有 fixture 同帧冲突时按地址去重/后写规则在 `inputs.py` 测试中钉死）。
- impl 注入：`run.py capture-impl/run` 已将场景清单传给 shell（`--contract-scenarios`）；modern shell 的 `ScenarioSpec` 解析 `provisions`（`contract.rs`：`Vec<Provision>`，校验同上），`run_scripted_modern` 在**本地帧 F 的 tick 开始前**把语义值应用到 `Sim`/`Player` 的显式 setter（`Player::set_gear_byte(u8)`/`set_missiles`/`set_max_missiles`/`set_health`/`set_missile_mode` 语义方法，地址映射只在边界；legacy 路径不接受 `provisions`（若出现且 `--kernel legacy`→退 2，避免静默）。S1 新场景只用 `--kernel modern`。
- 语义映射到新内核：`gear` 字节在边界经 `abilities_from_gear(gear)` 转 `AbilitySet` 并保留原始 gear；`health` 写语义能量（如 300→显示 999? 注意：见 §7 E8/health；provisions`health` 设语义能量，投影回 BCD 原始值：energy 0..999 的 BCD 表示由 `health_raw` 转换，S1 需在 `Player` 中定义 BCD↔语义能量转换函数并以阶段 1 `health_raw(300)=768` 校验；体检：300 的 BCD 字节是 `0x00,0x03` = u16le 0x0300=768，循环）。
- `mapping_version`：`observation_map.json` 修改后重算；`run.py check` 校验；文件与清单入 commit。

### 5.4 新 T2 场景（S1 新增，命名 `s2-s1-*`）

> 场景具体帧/检查点/输入由 WP 以 oracle 实测钉死后写入 `data/contract/scenarios.json`（要求每个新增字段/事件至少各被至少一个场景的非空洞检查点/事件覆盖；避免与滚动/加载/敌人/门交互，必要时用 `provisions`）。所有场景 `--kernel modern --runs 3` 全 match；`legacy` 回归不变。

| 场景 id | 内容 | 主要观察 |
|---|---|---|
| `s2-s1-actions` | 站立/奔跑/刹车/转向、跑跳、变高跳、变球（DOWN）滚动/左右移动/起身、上指/空指；无敌人/滚动 | `player.action`/`facing`/`position_x/y`、`player_jumped`、`player_shot` |
| `s2-s1-aim` | AimingUp（UP 按下）、A 起跳 JumpingAimingUp、空中 UP+B 向上开火、空中 DOWN+B 横射、落地后动作 | `player.action`、`player_shot`、`player.projectile_*` |
| `s2-s1-beam-ice-wave` | `provisions` 置 gear WAVE（及另案 ICE/LONG）；B 沿/长按连发开火；弹体飞行/撞瓦（固定瓦环境）后的状态 | `player.action`、`player.projectile_0/1/2`、`player_shot` 次数（每发一次） |
| `s2-s1-missile` | `provisions` missiles/max_missiles + gear/（无 MISSILES gear）；SELECT 切模式；导弹模式开火（槽 0 与槽 1 占用时差异）；count 递减/归零退出模式 | `player.missile_mode`、`player.missiles`、`player_missile_fired`、`player_shot` |
| `s2-s1-bombs` | `provisions` gear BOMBS+MORPH；DOWN 变球、B 放炸弹（地面）、倒计时、爆炸、再次放置（槽满/复用）；按住 B 连发不放炸弹？ | `player.action`、`player.projectile_*`、`player_bomb_placed` |
| `s2-s1-guard` | Game 中 START 无效/物理激活（无操控输入不移动）、SELECT 在 count==0 不切换 | `player.action`、`player.position_*`、`player.missile_mode/missiles` |

- 若某语义（炸瓦结果、伤害/死亡）无法由 T2 的现有字段表达，则按 §7 登记缺口：S1 不新增 world 字段/敌人；伤害/死亡由单测 `apply_damage`+`reset_to_new_life` 覆盖，T2 伤害场景留 S3（敌人）/岩浆场景按 E4 结论决定；不得为了过 T2 引入敌人或修改比较器。

## 6. 契约工具改动清单

- `tools/contract/schema.py`：`EVENT_IDS` 加 3 个新事件；`T1_REQUIRED_EVENTS` 不变；`FIELD_RULES`/derived 支持；`validate_scenarios` 校验 `provisions`；`_effective_frame_range`/`checkpoints` 不变；`validate_observation_map` 校验新字段 evidence/derived 规则；`mapping_version` 自动重算。
- `tools/contract/oracle_adapter.py`：`DETECTOR_ADDRESSES` 补 `0x004D`/`0x0070`/`0x6878`/`0x6879`/`0x687A`/`0x010E`；`_DETECTORS` 新增 `detect_player_missile_fired`/`detect_player_bomb_placed`/`detect_player_damaged`，`detect_player_shot` 收紧为 0→{1,2,3}；`eval_field` 加 derived getter（`player.action/facing/projectile_0/1/2`，读取原地址并映射语义字符串）；`build_stream` 事件顺序用新 `_EVENT_ORDER`；`capture_addresses` 仍跳过 derived（地址由 detector 覆盖）。
- `tools/contract/oracle_driver.py`：`prepare_capture_inputs` 合并 `provisions` 为 fixtures（帧号 `P+F`、地址映射、health BCD 写两字节）；
- `tools/contract/compare.py`：无需语义修改（新事件名自动按 `obs_events` 比较）；`report.py` 无需改（字段/事件动态）；`run.py` 仍传 `--contract-scenarios`；`inputs.py` 若 `provisions` 需在 legacy 不可用时的错误处理（S1：modern-only 场景由 schema/场景 flags 约束，`run --kernel legacy` 对含 provisions 场景报错或跳过并显式输出—WP 定并在测试中钉死；不得静默通过）。
- `data/contract/observation_map.json`：追加 10 字段+4 事件（`since:"s2"`, `status:"verified"`, evidence 完整仓库相对路径）；`mapping_version` 重算；`data/contract/scenarios.json` 追加 `s2-s1-*` 场景（帧范围/检查点/事件/provisions 按 WP 实测）。
- 测试：`tools/tests/test_contract_*.py` 增/改用例（字段 derived 映射、事件检测器、provisions 解析/校验/注入、旧场景回归、新场景 CLI），由各 WP 计划列明。

## 7. 旧核心差异与偏离（登记，不照搬错误）

| 项 | 旧核心/旧 Rust | S1 规则（ROM/证据） | 处置 |
|---|---|---|---|
| `CheckBombLaunch` gear 位 | `weapon/bomb.rs:40` 用 `gear & 0x02`（HIGH_JUMP） | ROM `07:D150` 用 `gear & 0x01`（BOMBS） | S1 按 ROM；旧核心不改；findings 登记 |
| 波/冰弹撞固实瓦（`DIVERGENCES 0xD522`） | 旧 Rust `update_bullet` 对固实瓦一律引爆 | ROM `07:D609`：`tile>=0xA0` 通行；`<0xA0` 触发可炸瓦/碰撞并仍按规则移动、按 carry 决定；波束不因撞瓦爆炸（只撞敌/出屏/超时/寿命） | S1 按 ROM 行为实现+测试；找 E1 证据入 findings |
| `uw_check_missile_toggle` 空桩 | 旧核心无实现 | ROM `07:DB17`：SELECT 沿/连发且 `MissileCount>0`→`MissileToggle^=1`，WorldUpdate 尾、下一帧生效 | S1 `Sim` 实现于 tick 尾（§4.6） |
| `SELECT` 切换门 | 旧 spec 曾疑 gear MISSILES | ROM 无 gear 门；仅 `MissileCount>0` | 按 ROM；登记 |
| 滚动/加载吞位移 3px | `defer_if_load_consumed`（`move_samus_right`） | 阶段 1 不实现滚动/加载，S1 同样不实现；oracle f817/f819 有 3px 停驻 | 维持阶段 1 的 `194` 已知偏差记录；S1 场景避开触发滚动的输入；不掩盖 |
| 旧 spec §4.4 未逐行取证（Roll/PntUp/Door/Dead/Dead2/Elevator） | 旧 spec 缺口 | S1 以旧核心 `handler.rs`/`physics.rs` 已实现逻辑与新取证（`morphball-trajectory-root`/`mechanism-scene-morphball`/`samus-action-state-machine` §4 + `shooting-aim-bugs`）为规范，逐条写等价测试；Door/Elevator 归 S2 | WP2.2 补齐并写 findings；Door/Elevator 只保留枚举 |
| 长束/波/冰 `HasBeamSFX`/flag 细节 | 旧 spec 部分 | 按旧 handler/`samusgear-gate-map`：gear 0x04→HasBeamSFX|=0x80；0x40/0x80 分支 | 实现按旧；E1 同批验证 |
| 伤害链 L968B bit4/Tourian 免疫、敌撞写死 `$80` | 旧 Rust 缺口 | ROM 证据（`player-damage-chain.md`） | S1 `apply_damage` 提供语义表；旧核心不改；S3 使用正确值 |
| `ObjectCounter`/死亡时限 | 旧核心 `$04`? | 旧 `player-death-chain.md`：Dead 25 帧（0x19）→ Exploding animDelay 40→SetTimer(4,4) | 按旧实现并单测 |
| `Samus.status 0xFF`/bit7 quirk | 旧 `IsSamusDead` 把 0xFF 当 dead；bit7→Stand | 新内核 `PlayerAction` 10 态；`reset`/未就绪不产生 0xFF；契约 action 不输出 "other"（实现断言） | 说明+单测 |
| E8 health 语义/BCD | 阶段 1 `player.health` raw BCD（300→768） | S1 `Player.health` 语义 0..999；契约投影 raw BCD（`health_raw`）；`provisions.health` 语义→BCD 两字节 | 边界函数+测试 |

- 门禁/边界注意：staged-surface、architecture-boundary（strict 目录禁 `pulse` 子串/地址区间）、no-env-hooks、文档重复行门禁（计划/规格 `**Files (Task N):**` 等重复结构行用带任务号标签）；`gates/cli.py check` 需 PASS=26 FAIL=0 SKIP=3 TOLERATED=1（基线更新带说明）。

## 8. 验收清单（逐条）

1. 规格/计划经 `v-spec2-s1` 独立复核 PASS，计划勾选与文档一致；
2. 契约扩展（§5）：`run.py check` 通过（新清单/mapping_version），`pytest tools/tests/test_contract_*.py` 全绿；旧 16 场景回归不变；
3. 玩家动作/物理/输入/受击/无敌/死亡/重生：`cargo test --workspace` 全绿（含新增单测与变异自检记录），`rust_test_count` 基线只升不降；
4. 武器/投射物/炸弹：单测+新 T2 `s2-s1-*` 场景 `run --kernel modern --runs 3` 全 match；`DIVERGENCES 0xD522` 与炸弹 gear 位按 ROM 纠正并登记旧核心差异；
5. 旧核心不改；legacy 默认路径与既有 4 个 `s1-*`/阶段 0 场景不变；`architecture-boundary` strict=0、legacy 基线不增；`dependency-direction` 0；
6. `gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1（或明确披露的既有项）；`l4`/`all` 读数如实记录；每 WP 独立 verifier pass 记录入 findings；切片出口 `v-stage2-s1-exit` pass；
7. 文档同步：本规格状态、`docs/findings/stage2-slice1-player-weapons.md`、`docs/design/{modern-rewrite-development-plan,legacy-retirement-ledger}.md`、计划勾选；T1 any% 与未覆盖缺口如实登记。

## 9. 证据锚（本轮定稿）

- 输入：`crates/game-core/src/frame/nmi.rs:290-345`（`ReadJoyPads`：change 掩码 `(old&!0x40^new)&new`、`RetrigDelay=0x20/0x08`、`Joy1Status/Change/Retrig`）；`RAM $0014/$0016`（`samus-ram-face.md`）。
- 动作/物理：`crates/game-core/src/samus/handler.rs`（`samus_stand/run/jump/roll/pnt_up/dead/dead2`、`set_samus_*`、`fire_samus_projectile*`、`check_bomb_launch`、`apply_*`）、`physics.rs`（`set_samus_data`、`check_health_status`、`vert/horz_accelerate/integrate`、`move_samus_*`、`stop_vert_movement`、`lava_and_move_check`）、`integrators.rs`、`health_change.rs`（`add_health`）、`death.rs`（`is_samus_dead`）；`docs/spec/samus-action-state-machine.md` §2–§4；`docs/findings/{morphball-trajectory-root,mechanism-scene-morphball,shooting-aim-bugs}.md`；`refs/m1disasm/SRC/prg7_engine.asm`（07:CC1A/CFC3/C8D1/C9D7/C95F/D41A/D41F 等，旧 spec 已列）。
- 武器/弹体：`crates/game-core/src/weapon/{projectile,bomb}.rs`、`samus/handler.rs`（`fire_samus_projectile_forwards/upwards`、`apply_wave_beam/apply_ice_beam/apply_missile_launch`）；`refs/m1disasm/SRC/prg7_engine.asm` `07:D1F7/D210/D275/D4BF/D4EB/D52C/D580/D5C1/D609/D65E/D670/D691/D150/DB17`；`docs/spec/weapon-proj-slot.md`、`docs/findings/{bomb-and-tile-blast,wave-beam-ram-aliasing,bullet-explode-move-order,tile-collision-judgement,samusgear-gate-map}.md`。
- 伤害/死亡：`docs/spec/{player-damage-chain,player-death-chain}.md`、`crates/game-core/src/samus/physics.rs:1160-1230`（`check_health_status`）、`weapon/projectile.rs`（`subtract_health`）、`health_change.rs`（`add_health`）。
- 道具/能力/gear 位：`docs/spec/items-equipment.md`（§1 `SamusGear` 位表、上限/BCD 规则）、`crates/game-core/src/ram_map.rs:211-221`（gear 位常量）、`crates/game-domain/src/ability.rs`（语义位）；`docs/spec/samus-ram-face.md`。
- 契约工具与阶段 1：`tools/contract/{schema,oracle_adapter,oracle_driver,inputs,compare,report,run}.py`；`data/contract/{observation_map,scenarios,tolerances}.json`；`docs/spec/{presentation-contract,modern-kernel-foundation}.md`；`docs/findings/stage1-vertical-slice.md`；`crates/game-shell/game-shell-pc/src/{modern,contract,main}.rs`。

## 10. 实施工作包（计划对应）

- WP2.1 状态/领域/输入/契约前置：`PlayerAction` 10 态、`InputDecoder`（intent）、gear↔AbilitySet 映射、`Provisions`/契约工具与字段/事件扩展、测试。
- WP2.2 玩家行为：动作状态机全态（Stand/Run/Jump/Roll/AimingUp/JumpingAimingUp/Dead/Exploding）、物理、受击/无敌/击退、死亡/爆炸/重生初始化、单测与 findings。
- WP2.3 武器/投射物/炸弹：光束（普通/波/冰/长束）、导弹（SELECT/模式/数量）、炸弹（放置/倒计时/爆炸/炸瓦）、投射物状态机、撞瓦/撞敌接口、单测 + `D2` 纠正。
- WP2.4 集成/契约/场景：`Sim` 组合（tick 顺序、事件顺序）、`modern.rs`/`contract.rs` 投影/`provisions`、oracle 检测器、新 T2 场景（oracle 实测帧/检查点/provisions）→全 match、legacy 回归。
- WP2.5 收口与出口：门禁/基线/`gates/cli.py all` 披露、退役账本 S1 更新、开发规划/findings/规格状态、`v-stage2-s1-exit` 独立复核、提交。
- 每个 Task 的 Files/Interfaces/Steps/测试/门禁/复核/提交要求见 `docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md`；每步独立 verifier pass 才算完成。
