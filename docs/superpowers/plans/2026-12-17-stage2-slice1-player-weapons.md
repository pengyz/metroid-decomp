# 阶段 2 切片 S1 玩家与武器 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 按 `docs/spec/stage2-slice1-player-weapons.md` 把「玩家与武器」整块语义迁入新内核：输入意图（change/retrig）、全部玩家动作状态机与物理、受击/无敌/击退/死亡/重生初始化、光束/波/冰/长束/导弹/炸弹与 3 槽投射物（含 ROM 纠正 `DIVERGENCES 0xD522` 与炸弹 gear 位），扩展契约字段/事件/`provisions` 与 `s2-s1-*` T2 场景直至 `--kernel modern` 下全 `match`；旧 `game-core` 与 legacy 默认路径不变。

**Architecture:** `game-domain`（语义值对象与 `AbilitySet`/BCD 能量；无字节面）→ `game-rules-nes`（`Player`/新 `weapons`/`projectiles` 模块 + `Sim` 组合；只依赖 `game-domain`+`game-data`）→ `game-shell-pc`（`modern.rs`/`contract.rs`/`main.rs` 契约投影、`provisions` 应用、显式参数；legacy 不变）→ 契约测试台 `tools/contract/*` 与 `data/contract/*`（字段/事件/`provisions`/场景扩展，向后兼容）。旧核心 `crates/game-core` 冻结，只作行为参考与回归网。

**Tech Stack:** Rust 2021（workspace 既有 crates；无第三方新依赖）/ Python 3 标准库（`tools/contract`、`gates`）/ FCEUX 2.2.3（既有 oracle 采集）/ pytest。

**Spec:** `docs/spec/stage2-slice1-player-weapons.md`（阶段 2 切片 S1 规格）；上位：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §5 切片 S1；契约：`docs/spec/presentation-contract.md`；前序：`docs/spec/modern-kernel-foundation.md`、`docs/findings/stage1-vertical-slice.md`。

**Global Constraints:**

- 规格 `docs/spec/stage2-slice1-player-weapons.md` 是 S1 唯一行为口径；未列出的逐帧细节以规格 §0 列出的旧核心函数/旧规格/findings/ROM 为规范来源，实施时逐函数对照并写等价测试；与旧 Rust 冲突项按 ROM（§7）。
- **每步执行后必须独立复核**（用户 m11809 + m15723 + AGENTS §5 + 宪章 §4）：每个 Task 完成后派独立 verifier（证伪立场、独立 worktree、只读、不得为实施方）复核该 Task 改动与证据；**verdict=pass 才算 Task 完成**；WP2.1–WP2.5 各收口一次复核，切片出口另派 `v-stage2-s1-exit`。复核结论写进 `docs/findings/stage2-slice1-player-weapons.md` 并入库。
- 复核与提交顺序：实现+测试 → 门禁 → 提交草稿分支 → 独立 verifier 复核（凭分支 commit 与工作树 diff）→ **verdict=pass 后**合入 master/记账并删分支；Task 内不得先合入 master 再等复核。复核查出的阻断项修复后重派，直到 pass。
- 每个任务动手前 `python3 gates/cli.py status`；每个提交前 `python3 gates/cli.py check` 无新增 FAIL/SKIP 静默；收尾跑 `python3 gates/cli.py all` 与 `l4` 并如实记录既存失败（SELFTEST T1⑥ 等）。
- 架构边界（宪章 §3.4）：`crates/game-domain/src`/`crates/game-rules-nes/src`/`crates/game-render/src` 零禁用 NES 标识符（含 `pulse`/`ppu`/`vram`/`bank`/`memmap`/`apu` 等子串）与 0x 地址区间字面量；`architecture-boundary` strict=0、legacy 基线 684 条/2058 次不增；`dependency-direction` 0 违例；`game-rules-nes` 不依赖 `game-core`/`game-platform`/`game-render`；`game-render` 只依赖 `game-domain`；`game-domain` 零依赖。
- 旧核心冻结：不修改 `crates/game-core`（包括 `bomb.rs:40` 的 gear 0x02 错误与 `DIVERGENCES 0xD522` 旧行为，只登记旧核心差异，S1 新实现按 ROM 纠正）。`game-data`/`game-render-nes` 既有公共 API 兼容。`mapping_version` 变化后 `validate_stream` 拒绝旧 header：Task 7 重采 16 个既有场景的 oracle 流并记录新流 sha（语义/事件计数/结论不变），更新 `docs/findings/presentation-contract-baseline.md` 相应表。
- 领域纯净：新内核不以 NES 字节面为模型——`Player`/`Projectile`/`InputIntent` 是语义值对象；旧 RAM 地址只允许出现在 `game-shell-pc`（契约投影/边界适配）与 `tools/contract`（oracle 映射）；`game-rules-nes` 内常量用十进制或具名语义值（如 `SHOOT_MASK_RAW` 由边界函数给出，不写 `0x40`）。
- 契约 v1 向后兼容：新字段/事件标 `since: "s2"`；`schema_version` 保持 `presentation-contract-v1`；旧场景不声明新字段/事件时输出流与比较结果不变；`validate_stream` 忽略额外字段/未声明事件原则不变；`mapping_version` 在 `observation_map.json` 修改后重算并经 `run.py check`。
- 测试台显式参数：`--kernel modern` 才启用新路径；缺省 `legacy` 行为不变；`provisions` 仅 `--kernel modern`（legacy 遇含 `provisions` 场景显式报错退 2，不静默）；禁止 `std::env::var*` 行为开关（`no-env-hooks`）；`--contract-shots` 行为不变。
- 不新增依赖（Rust/Python 均用现有）；生产代码不得含测试钩子；测试真实可变异（关键常量/分支/顺序被改必红）；不依赖 `movies/` 等本地忽略文件。
- `cargo test --workspace` 维护 `rust_test_count` 基线（只升不降；`baseline update --reason` 并在提交信息说明）；`tools/tests/`、`gates/cli.py` 现有测试保持通过；每次提交前 `gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1。
- 文档：每个 Task 完成时更新 `docs/findings/stage2-slice1-player-weapons.md`（读数/证据/复核记录），计划勾选；`docs/design/legacy-retirement-ledger.md` 在 S1 出口按实测更新；未实现项不得写成完成。

**Review Focus：**

- **规格一致性**：动作 10 态（Standing/Running/Jumping/Rolling/AimingUp/JumpingAimingUp/Dead/Exploding；Door/Elevator 仅枚举）与旧 `handler.rs` 逐函数顺序；动作边界（`player.action`：0..9 按序号；0x14..0x18/0xFF/bit7→standing；其他→other；impl 不产生；player=None→standing）；输入解码（`changed.shoot = new.shoot`、其余位 `new & !old`；`retrig=changed`；`retrig_delay 0x20/0x08`；`retrig` 只在无新按下时产生）；物理（Q8.8、±48、24/18、重力 24、下落 26、变高跳 32、8px 门、`tile>=160` 阻挡、撞顶半速反转不清 AccelY、落地清 AccelY）；受击（`apply_damage(amount_bcd: u16, source: DamageSource)`、i 帧 50、Varia 半伤、击退 speedY=-3/AccelY=56、推速 3→2→1→0（pre-dec delay>>4、delay<3 且 accel_x==0 才写 speed_x）、闪烁 `$77&0x80` 偶 FrameCount、`$72/$77/$73` 语义、低血蜂鸣），死亡（判死 `(r0&0xF0)==0 && r1==0 || borrow2`、Dead 25、Exploding 40、SetTimer(4,4) 语义、死后不受伤不控）；武器（槽 0/1/2、abilities WAVE/ICE/LONG、导弹仅槽 0 且 mode、SELECT 切换需 `missiles>0` 且在帧尾、DieDelay 0xFF/0x0C、长束跳过寿命递减且 `has_beam_sfx`；炸弹 abilities BOMBS、只能地面/倒计时奇数帧/5 相位炸瓦/可炸瓦 Brinstar `[0x80,0x98)` 与其他 `[0x70,0x98)`、`BombExplode` 动画到 `FrameNone` 后下一 tick 清槽/22 tick 模型）；ROM 纠正（`DIVERGENCES 0xD522`：撞固实瓦后波/冰/普通弹不走旧「一律引爆」，按 `07:D609` 与 carry 语义）。
- **契约扩展向后兼容**：`schema.py` 字段/事件白名单与 derived 规则（玩家动作类别增 `player_beam_fired`）；`player_shot` 保持旧义（0→非0，T1 any% 计数 42 不变）；新增 `player_beam_fired`（0→{1,2,3}）、`player_missile_fired`（0→11）、`player_bomb_placed`（0→{5,8}）、`player_damaged`（health u16le 严格下降），同帧多槽一事件；`provisions` 校验（frame 1..=end、name/value/重复、movie_slice 非空拒绝）与注入（oracle fixture 帧 P+F 追加在后写覆盖、health BCD 两字节；impl 在 `run_scripted_modern` tick 前 `apply_provisions`）；`_EVENT_ORDER` 15 项两侧一致；既有 16 场景语义结果不变，但 `mapping_version` 变化须重采旧 oracle 流并更新 findings。
- **架构边界与依赖**：`game-rules-nes` 新代码不出现地址/机器布局字面量（`0x40` 等由 `game-domain` 语义位或边界适配换算）；`game-shell-pc` 只做投影/边界；`src/game-*.rs` strict 零命中；不新增白名单条目。
- **测试有效性**：每个行为规则有正向+边界+负例；关键分支（变高跳截断、击退推速帧、模式切换 frame+1、槽占用差异、波/冰穿瓦 vs 爆、炸弹奇数帧、死亡时间线）可被单一变异击红；`provisions` 两侧同帧生效；不依赖未跟踪/本地文件；测试无静默早退。
- **确定性**：同输入多次运行 `s2-s1-*` 流 sha 相同（3 runs）；`Sim` 无 I/O/时钟/随机/环境变量；输入解码跨 tick 状态确定。
- **不掩盖差异**：T2 全绿通过真实场景与字段覆盖（每个新字段/事件至少一处非空洞检查点/事件）；若 oracle 与规格冲突，先取证并更新规格/证据（注明日期更正），不调比较器/容差；不得用 `not_covered` 掩盖缺口（新场景不得有 not_covered）；T1 any% 如实记录。
- **提交与复核**：任务级小步提交（Evidence/Confidence、基线说明）；独立复核记录入库；不伪造读数；不跳过 `status/check/l4/all`；每个 WP 收口与切片出口 verdict=pass 才结项。

---

## File Structure

| 文件 | 责任 | 任务 |
|---|---|---|
| `crates/game-domain/src/{player,projectile,event,ability,input,lib}.rs` | `PlayerAction` 10 态/`ProjectileState`/`DamageSource`/`InputIntent`/`Health`/新 `GameEvent` 变体 | Task 1 |
| `crates/game-rules-nes/src/input.rs`（新） | `InputDecoder`（旧 `ReadJoyPads` 等价语义；change/retrig/retrig_delay） | Task 3 |
| `crates/game-rules-nes/src/player.rs` | 动作状态机 10 态、物理（roll/aim 等）、受击/无敌/击退/死亡/重生、`PlayerTick`/`FireRequest` 意图 | Task 3、4 |
| `crates/game-rules-nes/src/projectile.rs`（新） | `Projectile` 值对象/3 槽状态机（寿命/类型/炸瓦结果） | Task 4 |
| `crates/game-rules-nes/src/weapons.rs`（新） | 开火（普通/波/冰/导弹，`abilities` 语义）、`SELECT` 模式切换、炸弹放置/倒计时/爆炸与炸瓦、弹槽状态机、`has_beam_sfx` | Task 4 |
| `crates/game-rules-nes/src/sim.rs` | `Sim` 组合（输入解码→update_projectiles→Player::tick 意图→WeaponSystem fire/place_bomb→CheckMissileToggle）、`outcome`/`destroyed_tiles`/访问器 | Task 5、6 |
| `crates/game-rules-nes/src/lib.rs` | 导出新模块；`Sim`/`Player` 公共接口扩展 | Task 1、3、5 |
| `tools/contract/schema.py` | 新字段/事件白名单、derived 规则、`provisions` 校验、`mapping_version` | Task 2 |
| `tools/contract/oracle_adapter.py` | 10 个新字段/5 个 derived getter/4 新事件检测器（`player_shot` 保持旧义）、`_EVENT_ORDER` 15 项、`DETECTOR_ADDRESSES` | Task 2 |
| `tools/contract/oracle_driver.py` | `prepare_capture_inputs` 合并 `provisions` → fixtures（帧 `P+F`、追加后写覆盖、地址映射、BCD） | Task 2 |
| `tools/contract/inputs.py`/`run.py` | `provisions` legacy 拒绝、`run --kernel modern` 照常传场景；新场景支持 | Task 2、7 |
| `tools/tests/test_contract_{schema,oracle_adapter,run,inputs,tolerance_t1}.py` | 契约扩展单测（字段/事件/provisions/回归） | Task 2 |
| `data/contract/observation_map.json` | 追加 10 字段 + 4 事件（`since:"s2"`, verified, evidence），重算 `mapping_version` | Task 2 |
| `data/contract/scenarios.json` | 追加 `s2-s1-*` 场景（帧/检查点/provisions，Oracle 实测钉死） | Task 7 |
| `cases/s2-s1-*.txt` | 新 T2 场景输入 DSL（动作/瞄准/光束/导弹/炸弹/守卫） | Task 7 |
| `crates/game-shell/game-shell-pc/src/contract.rs` | `ScenarioSpec.provisions` 解析/校验、`Provision` 结构 | Task 6 |
| `crates/game-shell/game-shell-pc/src/modern.rs` | 新字段/事件投影（derived 语义映射）、`run_scripted_modern` tick 前 `apply_provisions`、事件收集顺序、`Sim` 接入 | Task 6 |
| `crates/game-shell/game-shell-pc/src/main.rs` | `--kernel modern` 下 `provisions` 场景接线（无新 CLI 标志；legacy 遇 provisions 报错退 2 由 run.py/解析保证） | Task 6 |
| `docs/findings/stage2-slice1-player-weapons.md` | 逐任务读数/证据/复核记录/出口记录 | Task 3–8 |
| `docs/design/legacy-retirement-ledger.md` / `docs/design/modern-rewrite-development-plan.md` | S1 退役项更新/阶段 2 进度 | Task 8 |

---

### Task 1: 领域语义扩展（PlayerAction/投射物/伤害/输入意图/BCD 能量/AbilitySet 映射）

**Files (Task 1):**
- Modify: `crates/game-domain/src/player.rs`（`PlayerAction` 3→10 态（+7 变体）、`DamageSource` 三源（`EnemyBody`/`EnemyProjectile`/`SkreeProjectile`）等；domain 不写 raw 字节值，0..9→枚举、0x14..0x18/0xFF/bit7→Standing 的边界映射在 shell/oracle_adapter）
- Modify: `crates/game-domain/src/input.rs`（该文件阶段 1 已存在，含 `Buttons`/`InputFrame`；保留既有类型，新增 `InputIntent { held: Buttons, changed: Buttons, retrig: Buttons }`；Task 3 的 `InputDecoder` 只依赖/产出它）
- Create: `crates/game-domain/src/projectile.rs`（`ProjectileState`）
- Modify: `crates/game-domain/src/event.rs`（`GameEvent` 增 `PlayerBeamFired`/`PlayerMissileFired`/`PlayerBombPlaced`/`PlayerDamaged{health: Health}`/`PlayerDied`；`PlayerShot` 保持旧变体）
- Modify: `crates/game-domain/src/ability.rs`（`AbilitySet` 语义位保持；gear↔abilities 映射方向拆分见规格 §3.1【2026-12-17 口径澄清】：`abilities_from_gear` 在壳层边界；`Player::gear_from_abilities` 投影函数在 `game-rules-nes` 以十进制/查表实现；strict 目录不写 hex 地址）
- Modify: `crates/game-domain/src/lib.rs` 导出新类型（`PlayerAction`/`ProjectileState`/`DamageSource`/`InputIntent`/`Health`；含 `pub mod input;`）
- Test: `crates/game-domain/src/player.rs`/`projectile.rs` 单测

**Interfaces (Task 1):**
```rust
// crates/game-domain/src/input.rs
pub struct InputIntent { pub held: Buttons, pub changed: Buttons, pub retrig: Buttons }
// crates/game-domain/src/player.rs
pub enum DamageSource { EnemyBody { same_column: bool, from_left: bool }, EnemyProjectile { from_left: bool }, SkreeProjectile { same_column: bool, from_left: bool } }
pub enum PlayerAction {
    Standing, Running, Jumping, Rolling, AimingUp, EnteringDoor,
    JumpingAimingUp, Dead, Exploding, Elevator,
}
impl PlayerAction {
    pub const ALL: [PlayerAction; 10];
    pub fn is_dead_like(self) -> bool;       // Dead | Exploding
    pub fn is_controllable(self) -> bool;    // !dead && 非 EnteringDoor/Elevator（S1 无）
    pub fn contract_name(self) -> &'static str; // standing/.../exploding/elevator
    pub fn from_contract_name(s: &str) -> Option<Self>;
}
// crates/game-domain/src/projectile.rs
pub enum ProjectileState {
    Empty, NormalBeam, WaveBeam, IceBeam, Exploding,
    BombPlaced, BombCountdown, BombExplode, Missile,
}
impl ProjectileState {
    pub fn contract_name(self) -> &'static str;
    pub fn is_beam(self) -> bool;   // NormalBeam/WaveBeam/IceBeam
    pub fn is_bomb(self) -> bool;   // BombPlaced/BombCountdown/BombExplode
}
// crates/game-domain/src/event.rs
pub enum GameEvent {
    GameModeChanged { mode: Mode },
    PlayerJumped,
    PlayerShot,
    PlayerBeamFired,
    PlayerMissileFired,
    PlayerBombPlaced,
    PlayerDamaged { health: Health }, // 语义能量；shell 投影 raw BCD u16le
    PlayerDied,
}
// Health: 语义能量 0..=999；BCD 转换放 shell/边界（player.health raw u16le 与语义 energy）
```
- 注：现有 `GameEvent` 仅 `GameModeChanged`/`PlayerJumped`/`PlayerShot`；本任务新增 `PlayerBeamFired`/`PlayerMissileFired`/`PlayerBombPlaced`/`PlayerDamaged{health}`/`PlayerDied`；契约投影在 Task 6 完成。
- 测试：`PlayerAction::ALL` 10 项互异且 `contract_name/from_contract_name` 往返；`is_dead_like` 仅 Dead/Exploding；`ProjectileState` 分类与 `contract_name`；新 `GameEvent` 变体构造/匹配；`AbilitySet` 既有测试不回归；`PlayerAction` 前 3 变体与 `PlayerEvent` 旧调用点兼容。

**Steps (Task 1):**
- [x] Step 1: `python3 gates/cli.py status` 记录基线；`cargo test -p game-domain` 记录现状。
- [x] Step 2: 写失败测试（`PlayerAction::ALL`/往返、`ProjectileState::contract_name`/分类、`is_dead_like`/`is_controllable` 和事件构造）；先跑确认失败。
- [x] Step 3: 实现上述枚举与接口；保持 `PlayerAction` 前 3 变体顺序/现有调用兼容；`PlayerAction` 增 7 变体（3→10）。
- [x] Step 4: `cargo test -p game-domain`；`gates/cli.py check` 无新增 FAIL；`cargo build --workspace`。
- [x] Step 5: 提交草稿分支 `wp2-task1-domain`（`feat(domain): 阶段 2 S1 领域类型——动作 10 态/投射物状态/新事件`），派独立复核 `v-wp21-domain`；pass 后合入 master 并记账。

### Task 2: 契约扩展——字段/事件/`provisions`/oracle 检测器与工具校验

**Files (Task 2):**
- Modify: `data/contract/observation_map.json`（新增 §5.1 的 10 字段 + §5.2 的 4 新事件 `player_beam_fired`/`player_missile_fired`/`player_bomb_placed`/`player_damaged`；`player_shot` 保持旧义；`since:"s2"`, `status:"verified"`, evidence 完整仓库相对路径；重算 `mapping_version`）
- Modify: `tools/contract/schema.py`（`EVENT_CATEGORIES` 玩家动作增 `player_beam_fired`，`EVENT_IDS` 仅新增该 1 个 id（`player_missile_fired`/`player_bomb_placed`/`player_damaged` 已在既有类别中）；`validate_scenarios` 增 `provisions` 校验（含 movie_slice 非空拒绝）；`validate_observation_map` 支持新 derived 字段 evidence；`validate_tolerances` 不回归）
- Modify: `tools/contract/oracle_adapter.py`（`DETECTOR_ADDRESSES` 增 `0x004D/0x0070/0x6878/0x6879/0x687A/0x010E`；`eval_field` 注册 5 个 derived getter：`player.action`（0..9 名；0x14..0x18/0xFF/bit7→standing；其他→other）、`player.facing`（0→right/1→left/其他→other）、`player.projectile_0/1/2`（status≤11 名、其他→other）；`detect_player_shot` **保持 0→非 0 旧义**（不收紧）；新增 `detect_player_beam_fired`（0→{1,2,3}）、`detect_player_missile_fired`（0→11）、`detect_player_bomb_placed`（0→{5,8}）、`detect_player_damaged`（health u16le 严格下降→`{"health": current}`，prev 取上一帧 state/首帧不触发）；`_EVENT_ORDER` 新 15 项顺序；同帧多槽→每类一次事件；`capture_addresses` 保持跳过 derived）
- Modify: `tools/contract/oracle_driver.py`（`prepare_capture_inputs` 合并 `scenario.get("provisions",[])` 为 fixtures：帧 `P+F`、地址映射、health 语义→BCD 两字节 `$0106/$0107`；追加在场景 fixtures 之后同帧同址后写覆盖；movie_slice 非空 provisions 已在 schema 拒绝）
- Modify: `tools/contract/run.py`/`inputs.py`（`run --kernel legacy` 遇到含 `provisions` 的场景 → 显式错误退 2（打印场景 id 与原因）；`modern` 照常通过 `--contract-scenarios` 传场景；`normalize_scenario_for_impl` 保留 `provisions`）
- Test: `tools/tests/test_contract_schema.py`/`test_contract_oracle_adapter.py`/`test_contract_inputs.py`/`test_contract_run.py`（新增；既有测试保持绿）

**Interfaces (Task 2):**
- 字段 id/类型/规则（全 `since:"s2"`，共 10 字段）：`player.action`(derived str：0..9 名；0x14..0x18/0xFF/bit7→standing；其他→other；player=None→standing), `player.facing`(derived str：`$004D&1` 0→right 1→left 其他→other), `player.gear`(ram_u8 `0x6878`), `player.missiles`(ram_u8 `0x6879`), `player.max_missiles`(ram_u8 `0x687A`), `player.missile_mode`(ram_bool `0x010E`), `player.invulnerable`(ram_bool `0x0070`), `player.projectile_0/1/2`(derived str 读 `0x03D0/0x03E0/0x03F0`：0→empty/1→normal_beam/2→wave_beam/3→ice_beam/4→exploding/5,8→bomb_placed/6,9→bomb_countdown/7,10→bomb_explode/11→missile/其他→other)。
- 事件检测器（oracle）：
  - `player_shot`（保持旧义，不收紧）: 任一槽 status `0→非 0`（兼容 T1 any% 计数 42 与旧流）；
  - `player_beam_fired`: 任一槽 `0→{1,2,3}`（普通/波/冰）；
  - `player_missile_fired`: 任一槽 `0→11`（0x0B）；
  - `player_bomb_placed`: 任一槽 `0→{5,8}`；
  - `player_damaged`: 本帧 `player.health` u16le raw 相对上一 tick 严格下降 → `{"health": current_u16le}`（首帧无 prev 不触发）；
  - `player_died`: 非{7,8}→{7,8}（保持）；
  - 同帧多槽满足同条件 → 每类事件只一次。
- `_EVENT_ORDER`（15 项）：`(ending_reached, game_mode_changed, area_changed, room_entered, player_jumped, player_shot, player_beam_fired, player_missile_fired, player_bomb_placed, player_damaged, player_died, enemy_killed, item_collected, sfx_triggered, password_submitted)`。
- `provisions` 校验错误信息含场景 id；允许 name：`gear`、`missiles`、`max_missiles`、`health`、`missile_mode`；值类型 int（bool 拒绝）；范围：gear/missiles/max_missiles 0..=255、health 0..=999、missile_mode 0..=1；frame 1..=场景 end_frame（按有效帧范围）；同场景同 `(frame,name)` 重复→错误；`provisions` 仅 scenario_case（movie_slice 含非空 `provisions`→校验错误）。
- oracle 注入地址映射：`gear→0x6878`、`missiles→0x6879`、`max_missiles→0x687A`、`health` 语义→BCD 两字节（例 300→`0x0106=0x00,0x0107=0x03`）、`missile_mode→0x010E`；帧 `P+F`（P=`oracle_alignment.pre_roll_frames`，movie_slice 不允许 provisions）。
- 测试要点：derived getter/字段值边界（action 0x14/0x18/0xFF/0x80/其他；facing；projectile 0..11）；shot 旧义（0→11 也触发 shot）+ beam_fired/missile_fired/bomb_placed/damaged 转移命中与不命中（非 0→其他不算；同帧多槽只一事件）；`_EVENT_ORDER` 15 项稳定；`provisions` 校验正/负例（frame 0/end+1、bool、越界、重复、movie_slice 非空）；fixtures 注入帧 `P+F`（含 pre_roll 非 0/后写覆盖）；legacy 遇 provisions 报错（CLI rc=2 文字）；旧 16 场景 check/compare/selftest 回归（语义不变；旧 oracle 流 `mapping_version` 不匹配由 Task 7 重采）；`mapping_version` 已重算并 `run.py check` rc0。

**Steps (Task 2):**
- [x] Step 1: `python3 gates/cli.py status`；`python3 tools/contract/run.py check` 记录基线（mapping_version 旧值）。
- [x] Step 2: 写失败测试（检测器转移/顺序/derived 字段名称/provisions 校验/注入帧/legacy 拒绝/回归）；确认旧实现失败点。
- [x] Step 3: 更新 `observation_map.json` 新字段/事件（附仓库相对 evidence）；实现 schema/oracle_adapter/oracle_driver/run.py/inputs.py；`tools/contract/run.py check` 重算 `mapping_version`。
- [x] Step 4: 跑 `pytest tools/tests/test_contract_*.py -q`、`run.py selftest`、`run.py check`；确保旧场景结果不变（旧 16 场景 check + compare 自测）。
- [x] Step 5: 提交草稿分支 `wp2-task2-contract`（`feat(contract): 阶段 2 S1 契约字段/事件/provisions 扩展（since s2）`），派独立复核 `v-wp21-contract`；pass 后合入 master 并记账。

### Task 3: 输入意图解码（`InputDecoder`）与玩家状态机 8 具象态、物理扩展

**Files (Task 3):**
- Create: `crates/game-rules-nes/src/input.rs`（`InputDecoder`，等价旧 `ReadJoyPads`；`InputIntent` 值对象由 Task 1 建于 `crates/game-domain/src/input.rs`；旧 Pad 位序→语义 `Buttons` 映射在 `game-shell-pc` 边界；`InputDecoder` 只对语义 `Buttons` 做 change/retrig）
- Modify: `crates/game-rules-nes/src/player.rs`（动作状态机 10 态（Door/Elevator 仅枚举）；物理/碰撞；开火/炸弹意图；受击/无敌/击退/死亡/重生）
- Modify: `crates/game-rules-nes/src/lib.rs`（`pub mod input;`、导出）
- Test: `crates/game-rules-nes/src/input.rs` 与 `player.rs` 单测（新增；原 15 player 测试保持通过或按语义更新并说明）

**Interfaces (Task 3):**
```rust
// crates/game-rules-nes/src/input.rs
pub struct InputDecoder { old: Buttons, retrig_delay: u8 } // 初始 0,0
impl InputDecoder {
    pub fn new() -> Self;
    pub fn decode(&mut self, held: Buttons) -> InputIntent;
}
// decode 等价旧语义：changed.shoot = new.shoot（忽略 old.shoot），其余位 changed = new & !old；
//   if changed 任一为真 { retrig = changed; delay = 32 } else { changed=retrig=none;
//     delay = delay.wrapping_sub(1); if delay==0 { retrig = new; delay = 8 } }；old = new。
// 即旧 (old & !shoot_bit ^ new) & new 的语义方式（不写位字面量）。
```
- `Player` 新语义接口/字段：`action: PlayerAction`、`facing: Facing`、`position: Position`、`health: Health`（语义 0..=999；BCD↔语义转换在边界 `game-shell-pc` 用十进制算术）、`abilities: AbilitySet`、`missiles: u8`、`max_missiles: u8`、`missile_mode: bool`、`invulnerable_frames: u8`、`knockback_dir: Option<Facing>`、`knockback_flicker: bool`、`death_frame_counter`、`low_health_beep: bool`、`physics_active`、`on_elevator: bool`（初值 false；S1 恒 false，门仍按字段判断）；`Player::tick(&mut self, intent: &InputIntent, layout: &RoomLayout) -> PlayerTick`（**旧 handler 相位、任何 `set_samus_data` 位移之前**捕获 `origin = self.position` 与开火时 `facing`，并仅在 Rolling handler 路径求值炸弹放置门（abilities 含 BOMBS、物理前 `speed_y==0`、`!on_elevator` 才返回 `Some(PlaceBombRequest)`；Standing+DOWN+B 同 tick 不放置），供本 tick `FireRequest`/`PlaceBombRequest`；Run 地面径开火先于转向；空中开火方向按 `anim_reset_index==0x35`），`Player::apply_damage(&mut self, amount_bcd: u16, source: DamageSource) -> Vec<PlayerEvent>`（伤害源由测试/S3 调用；死亡/受击事件产生）；`reset_to_new_life` 初值 `Facing::Right`/health 语义 300/`on_elevator=false`。
```rust
pub struct PlayerTick { pub events: Vec<PlayerEvent>, pub fire: Option<FireRequest>, pub place_bomb: Option<PlaceBombRequest> }
pub enum FireDirection { Forwards, Upwards }
pub struct FireRequest { pub direction: FireDirection, pub facing: Facing, pub origin: Position }
pub struct PlaceBombRequest { pub origin: Position }  // 仅物理前放置门为真时由 Player::tick 产出
```
- `PlayerEvent` 扩展：`Jumped`、`Shot`（任一投射物生成，兼容旧 `player_shot` 事件语义）、`BeamFired`、`MissileFired`、`BombPlaced`、`Damaged{health: Health}`、`Died`；`GameEvent` 投影映射在 Task 6。
- 动作规则按规格 R-PA/R-PH/R-DM/R-DT 实现（含 `settle_to_stand`/Standing 无操控输入 UP→AimingUp(4)、`object_check_move_up` 滚球起身、变高跳 32、8px 碰撞门、撞顶半速反转、受击 `apply_damage` u16 BCD/`DamageSource`/无敌推速 3→2→1→0（pre-dec delay>>4、`delay<3` 且 `accel_x==0` 才写 speed_x、`$72/$77/$73` 与偶帧闪烁）、Varia 半伤、判死 `(r0&0xF0)==0 && r1==0 || borrow2`、Dead 25→Exploding 40→`GameOverRequest`）。
- 关键测试（新增/更新）：输入解码（新按下/保持连发 32/8 节奏、shoot 位掩码与其它键变化、无新按下 retrig 自持、changed 含 shoot 语义）；Standing→Running→转向→刹车→Standing；Stand+AimingUp/起跳/滚球（无 MORPH 不滚、滚球移动/碰撞盒/8px 起身成功率/失败保持滚球）；跑跳不触发 `player_jumped`、变高跳 32 截断；空中 UP 切 JumpingAimingUp；`apply_damage` 语义（amount u16/Varia 半伤/BCD 扣/判死 quirk/**三源** `DamageSource` 方向/闪烁规则：EnemyBody 同列仍有方向且 flicker=true、EnemyProjectile 反相且 flicker=true、Skree 同列 None 且 flicker=false；无敌 50 推速 3→2→1→0 逐帧、延迟递减与 `delay<3 && accel_x!=0` skip、偶帧闪烁、死后不受伤不控、Dead 25/Exploding 40/`GameOverRequest`、`reset_to_new_life` 初值 Right/300/0）；`Player::tick` 确定性；**`FireRequest`/`PlaceBombRequest.origin`=handler 相位位置（位移前）** 测试；**Run 转向同 tick 开火用转向前面向 `request.facing`（检索/偏移均不读 post-tick facing）**；**滚球落地/离地帧 B 键放置门按物理前 `speed_y`/`on_elevator` 判定（门假无请求、门真 `place_bomb` 不重查 post-tick 值）** 测试；**空中开火按 `anim_reset_index==0x35`**（JumpingAimingUp 松开 UP 后 B 仍向上直到落地；Running 低空 UP+ B 横射）；**炸弹门仅 Rolling 路径**（Standing+DOWN+B 同 tick 照常产生 `FireRequest`、有/无 MORPH 分别进滚球/留 Standing，且不产 `PlaceBombRequest`；`on_elevator=true` 门假）测试；**Running 空中 0x35 持续**（跑跳按住 UP 至 `disp>=0x20` 后松 UP，下落 `disp>=0x18` 时 B 仍向上，`disp<0x18` 转 Jump 后才横射）测试。

**Steps (Task 3):**
- [x] Step 1: `python3 gates/cli.py status`；读旧 `handler.rs`/`physics.rs`/`health_change.rs`/`death.rs` 与规格 §4；列行为对照表（可写进 findings）。
- [x] Step 2: 写失败测试（`input.rs` 语义位/连发节拍；`player.rs` 动作/物理/`apply_damage`/无敌推速/死亡时间线/`reset` 初值）；`cargo test -p game-rules-nes` 确认失败点。
- [x] Step 3: 实现 `InputDecoder`；改造 `Player` 状态与 `tick`，逐条实现动作/物理/受击/无敌/死亡/重生；保持阶段 1 数值测试与 s1-* 行为语义（在 `Sim` 适配后仍 pass）。
- [x] Step 4: `cargo test -p game-rules-nes`；`cargo test --workspace`；`gates/cli.py check` 无新增 FAIL；关键常量/分支做变异自检（记录于 findings）。
- [x] Step 5: 提交草稿分支 `wp2-task3-player`（`feat(sim): 玩家动作 10 态/输入意图/受击死亡语义`），派独立复核 `v-wp22-player`；pass 后合入 master 并记账（`v-wp22-player` 第三轮 pass，`5805a560`/`e9f9ef19`，findings §3.1–3.3）。

### Task 4: 武器/投射物/炸弹（3 槽状态机、开火、`SELECT` 模式、炸瓦）

**Files (Task 4):**
- Create: `crates/game-rules-nes/src/projectile.rs`（`Projectile` 值对象：状态/位置/速度/方向/寿命/冻结语义；无地址字面量）
- Create: `crates/game-rules-nes/src/weapons.rs`（3 槽、`update_projectiles`/`fire`/`place_bomb`/`check_missile_toggle`、`has_beam_sfx`、炸瓦结果）
- Modify: `crates/game-rules-nes/src/player.rs`（`PlayerTick.fire`/`place_bomb` 意图产生：shoot 沿/retrig；地面/非空中按 held.up，空中按 `anim_reset_index==0x35`；Roll + B 炸弹、门仅 Rolling 路径且物理前求值；无地址字面量）
- Modify: `crates/game-rules-nes/src/sim.rs`（接入 `WeaponSystem` 帧序；`destroyed_tiles`/`outcome` 访问器）
- Modify: `crates/game-rules-nes/src/lib.rs`（`pub mod projectile; pub mod weapons;` 导出）
- Test: `crates/game-rules-nes/src/weapons.rs`/`projectile.rs` 单测 + `player.rs`/`sim.rs` 交叉测试

**Interfaces (Task 4):**
```rust
// crates/game-rules-nes/src/projectile.rs
pub struct Projectile { pub state: ProjectileState, pub position: Position, pub velocity_x: Fixed, pub velocity_y: Fixed, /* 方向/速度/寿命/冻结等语义字段 */ }
// crates/game-rules-nes/src/weapons.rs
pub struct WeaponSystem { pub projectiles: [Projectile; 3], pub has_beam_sfx: u8, pub destroyed_tiles: Vec<(u8,u8)> /* 语义格坐标 */ }
impl WeaponSystem {
    pub fn new() -> Self;
    pub fn update_projectiles(&mut self, layout: &RoomLayout);
    pub fn fire(&mut self, request: FireRequest, player: &mut Player, events: &mut Vec<PlayerEvent>);
    pub fn place_bomb(&mut self, request: PlaceBombRequest, player: &mut Player, events: &mut Vec<PlayerEvent>);
    pub fn check_missile_toggle(&mut self, intent: &InputIntent, player: &mut Player);
}
```
- 帧序（§4.6）：`Sim` 先 `update_projectiles` → `Player::tick`（旧 handler 相位、位移前捕获 `origin`、开火时 `facing`、求值放置门）返回 `PlayerTick{events, fire, place_bomb}`（炸弹门仅 Rolling 路径求值）→ `WeaponSystem::fire(request{direction,facing,origin}, ...)`/`place_bomb(request{origin}, ...)`（新弹/炸弹坐标=`request.origin`+旧偏移；方向/偏移用 `request.facing`；不是 tick 后 `player.position`/`player.facing`；`place_bomb` 不重查 post-tick `speed_y`/`on_elevator`，门已固化在请求存在性中）→ `check_missile_toggle`；本 tick 新生成的弹不在本 tick `update_projectiles`（下一 tick 才移动）；`fire`/`place_bomb` 产生的 `PlayerEvent::{Shot, BeamFired, MissileFired, BombPlaced}` 与 `PlayerTick.events` 合并后交 `Sim` 排序。
- 规则：规格 §4.5/R-WM/R-WBOMB（含 ROM 纠正 `07:D210/D275/D609/D52C/D5C1/D150/DB17/D65E/D670/D691`；普通/波/冰/导弹弹槽状态与撞瓦/爆炸（旧 `DIVERGENCES 0xD522` 按 ROM：波/冰/普通弹撞固实瓦按 carry/Move 语义，不整类爆破）；导弹仅首空槽为 0 且 `missile_mode`（导弹模式下首空槽为 1/2 时整次开火退出，按 ROM `07:D1F7` 更正 spec §4.5）；`missiles` 递减/归零退出模式；`abilities` 判 WAVE/ICE/LONG/BOMBS（gears 映射只在 shell 边界）；`fire` 触发 `(changed|retrig)&shoot`；方向地面/非空中按 `held.up`，空中按 `anim_reset_index==0x35`（`samus_jump_check_fire`）；`place_bomb` 条件（仅 Rolling 路径、abilities BOMBS、物理前 `speed_y==0 && on_elevator==0`）由 `Player::tick` 判定并固化于请求存在性（`WeaponSystem::place_bomb` 不再重查 post-tick 值）、只能空槽、DieDelay 0x18、奇数帧递减、5 相位炸瓦（可炸瓦 Brinstar `[0x80,0x98)` / 其他 `[0x70,0x98)`，`0x98–0x9F` 不炸）、`BombExplode` 槽按 ROM 动画到 `FrameNone` 后下一 tick 清槽（S1 固定模型 `BOMB_EXPLODE_TICKS=22`：T0+1..T0+21 保持、T0+22 清槽）、`destroyed_tiles` 去重顺序；`check_missile_toggle`=SELECT 沿/retrig 且 `missiles>0`→`missile_mode^=1` 帧尾、无其它副作用）。
- 语义常量在 `game-rules-nes` 用十进制/具名常量（不写 0x 地址/位字面量）；旧 RAM 地址在 `game-shell-pc` 边界；gear 映射按规格 §3.1【2026-12-17 口径澄清】：`gear_from_abilities` 在 `game-rules-nes`（语义→gear 投影），`abilities_from_gear` 在壳层边界。
- 测试：开火槽优先级（槽 0/1/2 顺序；`missile_mode` 下首空槽为槽 0 发导弹、首空槽为槽 1/2 时整次不发射，按 ROM `07:D1F7` 更正；WAVE/ICE 依 `abilities` 且 `!missile_mode`，先 WAVE 后 ICE 且 ICE 覆盖；LONG_BEAM 跳过寿命衰减与 `has_beam_sfx`、`has_beam_sfx` 仅音频语义）；空中开火方向（anim 0x35：JumpingAimingUp 松 UP 后 B 仍向上；Running 低空 UP+B 横射；Running 跑跳 UP 写 0x35 后松 UP，下落 `disp>=0x18` B 仍向上、`<0x18` 才横射）；波轨迹 12 项/撞敌/出屏/撞瓦（`D522` 正例：撞固实瓦后波束按 ROM 继续移动不爆；普通弹撞实瓦爆炸；可炸瓦 `destroyed_tiles` 与弹状态按 ROM）；冰弹冻结标志；`SELECT` 切换需 `missiles>0`（0 不切；切模式后计数递减归零退回 0；帧尾生效下一 tick）；炸弹放置（仅 Rolling 路径；Standing+DOWN+B 同 tick 照常开火、有 MORPH 则转滚但不产请求（旧 `check_bomb_launch` 只在 `samus_roll` 调用）；abilities 无 BOMBS 不放（如 gear=0 或仅 HIGH_JUMP=0x02）；物理前非地面/上升不放（含滚球落地/离地帧）；`on_elevator=true` 不放；空槽 0/1/2 顺序；奇数帧倒计时；爆炸 5 相位与 `destroyed_tiles`；槽保持到 T0+21、T0+22 清槽）；出屏清槽；槽满不生成事件不消耗；**同 tick 新生成弹不移动**；确定性。

**Steps (Task 4):**
- [x] Step 1: `python3 gates/cli.py status`；读 `weapon/{projectile,bomb}.rs`、`samus/handler.rs` 开火段与 `prg7_engine.asm` 相关段并写取证对照到 findings。
- [x] Step 2: 写失败测试（开火/槽/模式/炸瓦/炸弹/ROM 纠正，逐用例）；确认失败。
- [x] Step 3: 实现 `projectile.rs`/`weapons.rs` 与 `PlayerTick` 意图/`Sim` 接入（帧序：解码→`update_projectiles`→`Player::tick` 意图→`fire`/`place_bomb`→`check_missile_toggle`；同 tick 新弹不移动）。
- [x] Step 4: `cargo test -p game-rules-nes`/`--workspace`；`gates/cli.py check`；关键分支变异自检。
- [x] Step 5: 提交草稿分支 `wp2-task4-weapons`（`feat(sim): 武器/投射物/炸弹与模式切换语义`），派独立复核 `v-wp23-weapons`；pass 后合入 master 并记账（`7cd749ca`/`f69a0bb2`，首轮 fail B1/B2 → `a702ba23`/`34106a71`，第二轮 pass，findings §4.1–4.2）。

### Task 5: `Sim` 组合与 tick 顺序、访问器、`provisions` 语义 setter 与 `tests/s1` 回归

**Files (Task 5):**
- Modify: `crates/game-rules-nes/src/sim.rs`（`Sim` 组合：`InputDecoder`、`WeaponSystem`、新 `Player`；Game tick 顺序按 §4.6：①解码 `InputDecoder::decode(input.held)`（Title 期也维护 decoder）②`WeaponSystem::update_projectiles(&layout)` ③`Player::tick(intent,&layout)` 得 `PlayerTick`（含 fire/place_bomb 意图/事件）④`fire`/`place_bomb`（使用请求内 `facing`/`origin`/已固化门结果，不读 post-tick 值）⑤`check_missile_toggle` ⑥事件排序；Title/flow 分支保持阶段 1 语义与 `prev_held` 语义；`Sim::tick(&mut self, input: &InputFrame) -> Vec<GameEvent>` 外部签名保持；访问器 `player()`/`projectiles()`/`abilities()`/`destroyed_tiles()`/`outcome()`）
- Modify: `crates/game-rules-nes/src/lib.rs`
- Test: `crates/game-rules-nes/src/sim.rs` 新测试（阶段 1 全部测试保持通过；`s1` 语义回归；tick 顺序：同帧爆炸/生成/切换的次序；事件排序）

**Interfaces (Task 5):**
- `Sim::new()`（`Option<Self>` 既有）、`tick(&mut self, input: &InputFrame)`、`mode()`、`player()`、`projectiles() -> &[Projectile;3]`、`abilities()`、`destroyed_tiles() -> &[(u8,u8)]`、`outcome() -> Option<Outcome>`（S1 为 `GameOverRequest`：Dead 25→Exploding 40 后）。
- `provisions` 语义 setter（供 Task 6 边界调用）：`Player::set_energy(u16)`（语义 0..=999）、`set_abilities(AbilitySet)`、`gear_from_abilities() -> u8`（边界投影用）、`set_missiles(u8)`、`set_max_missiles(u8)`、`set_missile_mode(bool)`——由 shell `apply_provisions` 调用；`Sim` 不解析 JSON。
- 事件顺序：同一 tick 事件按产生收集/排序：阶段 1 `game_mode_changed` 等保持；S1 新 `PlayerEvent` 与 `GameEvent` 投影顺序按 `_EVENT_ORDER` 15 项（`player_jumped, player_shot, player_beam_fired, player_missile_fired, player_bomb_placed, player_damaged, player_died`）；同帧多槽同类事件一次。
- 测试：阶段 1 4 场景所需的 Sim 测试保持；新增：帧序（`update_projectiles` 先于玩家→同 tick 新生成弹不移动、下一 tick 移动；SELECT 帧尾切换、下一 tick 生效；新事件排序/去重；`apply_damage` 单测与死亡 `GameOverRequest`）；`s1-*` 语义回归仍符合（Sim 单测照搬 s1-walk 数值）。

**Steps (Task 5):**
- [x] Step 1: `python3 gates/cli.py status`；确认 `Sim` 现有测试基线。
- [x] Step 2: 写失败测试（新顺序/事件排序/访问器/阶段 1 回归）。（Task 4 已覆盖帧序/排序，本任务补 setter/访问器测试）
- [x] Step 3: 改造 `Sim` 接入 `InputDecoder`/`WeaponSystem`/新动作（按 §4.6 帧序）；保持 `GameModeChanged` 等 title 行为与阶段 1 `s1-*` 一致（`InputFrame` 仍传 `held`）。（Task 4 接帧序/访问器；本任务补 `player_mut`/setter/gear 映射）
- [x] Step 4: `cargo test -p game-rules-nes`/`--workspace`（`cargo build --release -p game-shell-pc` 需通过，因 shell 使用 `Sim` 旧接口 `tick(&InputFrame)` 保持不变）；`gates/cli.py check`。
- [x] Step 5: 提交草稿分支 `wp2-task5-sim`，派独立复核 `v-wp24-sim`；pass 后合入 master 并记账（`a6ecd3cd`/`b578fe2e`；`v-wp24-sim` VERDICT pass，非阻断项已处理，findings §5.1）。

### Task 6: shell 契约投影/`provisions` 接线与新字段/事件输出

**Files (Task 6):**
- Modify: `crates/game-shell/game-shell-pc/src/contract.rs`（`ScenarioSpec` 增 `pub provisions: Vec<Provision>`；`Provision { frame: u32, name: String, value: i64 }`；解析 JSON 校验：数组、frame 为 int 且 1..=end_frame（bool 拒绝）、name∈{gear,missiles,max_missiles,health,missile_mode}、value int 且范围（0..=255/0..=999/0..=1）、重复拒绝、movie_slice 非空拒绝；错误消息含场景 id/字段）
- Modify: `crates/game-shell/game-shell-pc/src/modern.rs`：
  - 投影函数输出新字段（derived `player.action`/`facing`/`projectile_0..2` 用字符串；`gear/missiles/max_missiles/missile_mode/invulnerable` 原值；`player.health` 仍 `health_raw(energy)` BCD u16le；`player=None` 时 action=standing/pos=0/0/health=0）。
  - `run_scripted_modern(script: &Script, frames: u64, provisions: &[Provision], observer: Option<ModernObserver>)`：逐帧 `sched_frame` 映射 `local_frame`；在 `sim.tick` **之前**若该本地帧有 provisions 调 `apply_provisions(&mut sim, provisions, local_frame)`（gear→`abilities_from_gear`→`set_abilities`；missiles/max_missiles/missile_mode→setter；health 语义 value→`set_energy`；不改 `physics_active`；同帧多条按声明顺序）；`sim.player()` 为 None 时返回错误（main 退 2）；然后 `sim.tick`，再 `observer.observe`。
  - `ModernObserver::observe` 保持只读（仅投影/写帧，不应用 provisions、不修改 Sim）：`sched_frame`→`local_frame` 映射→写出声明字段/事件；事件映射 `PlayerJumped`→`player_jumped`、`PlayerShot`→`player_shot`、`PlayerBeamFired`→`player_beam_fired`、`PlayerMissileFired`→`player_missile_fired`、`PlayerBombPlaced`→`player_bomb_placed`、`PlayerDamaged{health}`→`player_damaged{health: bcd_health_raw(energy)}`、`PlayerDied`→`player_died`；按 `_EVENT_ORDER` 15 项排序/过滤；`Sim` 访问器输出 `projectile_*`。
  - `main.rs`：modern 分支把 `ScenarioSpec.provisions` 传入 `run_scripted_modern`（无新 CLI）；legacy 分支不消费 provisions（legacy 遇非空 provisions 由 `run.py` 前置拒绝；shell legacy 保持旧路径）。
- Test: `crates/game-shell/game-shell-pc/src/contract.rs`/`modern.rs` 新增测试（provisions 解析正/负例：frame 0/end+1、bool、越界、重名、movie_slice 非空；投影字段边界：action/facing/projectile_*、player=None→standing；事件映射与 `_EVENT_ORDER` 排序；provisions 在 tick 前生效（同一 tick 可见）、player None 时 apply 返回错误；`s1-*` 投影回归）。

**Interfaces (Task 6):**
- `ScenarioSpec.provisions: Vec<Provision>`；JSON 缺省空数组；movie_slice 非空拒绝；legacy 的 `ContractObserver` 不消费。
- `run_scripted_modern` 帧顺序（本地帧 `F`）：读输入 `Script::pad_at(sched_frame)`→`apply_provisions(&mut sim, provisions, F)`（若该帧有 provisions；tick 前；`player` 为 None→错误）→`sim.tick(&InputFrame{held})`→`observer.observe(&sim,&events,sched_frame)`（只读，tick 后状态；`player_damaged` data 为 `health_raw(energy)` BCD u16le）。
- `Provision` 非法值容错：`load_scenario` 返回 `Err`，main 退 2；`run.py check` 先行校验（双保险）。
- 投影值映射：`projectile_N` 按 `ProjectileState::contract_name()`（empty/normal_beam/wave_beam/ice_beam/exploding/bomb_placed/bomb_countdown/bomb_explode/missile）；`action` 按 `PlayerAction::contract_name()`（impl 不产生 other）；`facing` 按枚举 right/left；`player-None` 默认 standing/0/0/0。`oracle_adapter` 侧派生字符串格式必须与之逐字一致（Task 2 已定，联调核对）。
- 测试：内存 Sim/最小场景构造（直接构造 `Sim`/`ScenarioSpec` 断言 observe 输出 JSON 帧）；`s1-*` 场景输出不变回归。

**Steps (Task 6):**
- [x] Step 1: `python3 gates/cli.py status`；读 `contract.rs`（`load_scenario` free fn）、`modern.rs` 现有投影/测试、`main.rs` modern 参数解析；确认无新 CLI 需求。
- [x] Step 2: 写失败测试（provisions 解析/投影/事件/回归）；确认失败。
- [x] Step 3: 实现 `contract.rs`/`modern.rs` 修改；`cargo test -p game-shell-pc`；`cargo build --release -p game-shell-pc`。
- [x] Step 4: 本地小场景/临时 scenarios 人工核对 provisions 生效（oracle vs impl 同帧）与 legacy 拒绝（run.py 退 2）；`gates/cli.py check`；`pytest tools/tests/test_contract_*.py`。
- [x] Step 5: 提交草稿分支 `wp2-task6-shell`，派独立复核 `v-wp24-shell`；pass 后合入 master 并记账。

### Task 7: `s2-s1-*` 场景 oracle 实测、T2 全绿与回归

**Files (Task 7):**
- Modify: `data/contract/scenarios.json`（加 §5.4 场景 `s2-s1-actions`/`s2-s1-aim`/`s2-s1-beam`/`s2-s1-missile`/`s2-s1-bombs`/`s2-s1-guard`；按实测加 `provisions`（需要时）、显式 `start_frame=1/end_frame=N`、`checkpoints`、`observe_fields`/`observe_events`）
- Create: `cases/s2-s1-*.txt`（DSL 输入：`name`/`frames`/`press`/`hold`/`endFrame`；使用 `scenario_run` 解析器；避开滚动/加载/敌人/门）
- Modify: `docs/findings/stage2-slice1-player-weapons.md`（场景实测证据：帧/检查点/流 sha/oracle 与 impl 读数）
- Optional Modify: `tools/contract/inputs.py`/`run.py` tests if scenario DSL needs (likely not).

**Interfaces (Task 7):**
- 场景设计（帧数/输入/检查点在实测中钉死；provisions 仅在 frame≥363（玩家在帧 362 的 tick 内创建且 provisions 在 tick 前应用；实际建议 ≥802）且仅 scenario_case；S1 场景不声明 `player_damaged`，也不与 `health` provisions 组合——oracle 检测器仅按 raw health 严格下降派生，会在 pre-player 瞬态/health provision 上产生虚假事件，见 spec §5.3 发现与 findings §6.1）：`s2-s1-actions`（Stand→Run→刹车→转向→跑跳→变高跳/落地；fields flow.mode, player.action, player.facing（仅方向输入后检查点）, player.position_x/y；events game_mode_changed, player_jumped, player_shot）；`s2-s1-aim`（UP 按进入 AimingUp、A 跳 JumpingAimingUp、空中 UP+B 上射、DOWN+B 横射、落地；fields 加 player.projectile_0；events player_shot/player_beam_fired）；`s2-s1-beam`（provisions gear 置 WAVE/ICE/LONG（同场景）；B 沿/长按连发；fields player.action, player.gear, player.projectile_0/1/2；events player_beam_fired, player_shot）；`s2-s1-missile`（provisions max_missiles/missiles 等；SELECT 切模式、开火、槽 0/槽 1 差异、count 递减/归零退出；fields player.missile_mode, player.missiles, player.max_missiles, player.projectile_0/1/2；events player_missile_fired, player_shot）；`s2-s1-bombs`（provisions gear BOMBS+MORPH；DOWN 滚球、B 放炸弹、倒计时、爆炸；fields player.action, player.gear, player.projectile_0/1/2；events player_bomb_placed, player_shot）；`s2-s1-guard`（START 在 Game 无效、无操控输入时不激活物理、SELECT 在 missiles==0 不切 mode；fields player.action, player.position_x/y, player.missile_mode, player.missiles）。
- 记录每场景 `run --kernel modern --runs 3` 的 `status/result/first_divergence/not_covered/runs sha`，写入 findings；所有新场景须 `match`（无 not_covered）；新字段/事件至少各一处非空洞覆盖（damaged/died 在 S1 无合法伤害源，单测覆盖并登记缺口）。
- oracle 实测流程：`python3 tools/contract/run.py capture-oracle <id> --out /tmp/s2-<id>`（先小范围试跑确定帧/相位；无滚动触发）；若发现语义与规格不符：先按 A/B 证据更新规格/计划并提交（注明更正），不得改比较器/阈值。**`mapping_version` 变更后旧 `analysis/contract/*` 不匹配**：本任务同批按新清单重采既有 16 个场景的 oracle（11 legacy + 4 个 s1-* + `t1-any-6725m`；T1 `player_shot` 计数仍为 42），更新 `docs/findings/presentation-contract-baseline.md` 与 `stage1-vertical-slice.md` 的流 sha 表并说明仅 header mapping_version 变化/结果结论不变。
- 回归：重采后 `run.py run s1-* --kernel modern --runs 3`（4 场 match）、既有阶段 0 T2 场景 compare（重采后语义结果不变）、legacy 11 场景基线（`--kernel legacy --runs 1 --skip-oracle --build ...`）读数一致；`pytest tools/tests/test_contract_*.py`、`run.py selftest`、`run.py check`。

**Steps (Task 7):**
- [x] Step 1: `python3 gates/cli.py status`；`git status`/基线确认。
- [x] Step 2: 为每个新场景写 DSL/temp 清单；先用 oracle 采集小样本确认帧/检查点（每场景独立采集；不伪造）。
- [x] Step 3: 写入最终 `data/contract/scenarios.json` 与 `cases/s2-s1-*.txt`；跑 `run.py check` + `pytest tools/tests/test_contract_*.py`。
- [x] Step 4: `run.py run <id> --kernel modern --runs 3` 全绿（6 场景 match）；修 impl 实现/投影直到 match（禁改比较器/容差）；记录 sha 入 findings。
- [x] Step 5: 重采旧 16 个场景 oracle（mapping_version 更新）并更新 baseline finding 流 sha 表；回归 s1-* + legacy + `pytest` + `gates/cli.py check`/`l4`/`all` 读数记录（既有失败披露）；`cargo test --workspace`，基线更新。
- [x] Step 6: 提交草稿分支 `wp2-task7-scenarios`，派独立复核 `v-wp24-scenarios`（独立复算流 sha/检查点/场景非空洞/回归）；pass 后合入 master 并记账。（2026-12-18：首轮 `v-wp24-scenarios` 对 `36e183bf` fail B1 → 修复 `b61ba1f0` + 文档 `1416882b` → 第二轮 **VERDICT: pass**；见 findings §7.1/§7.2）

### Task 8: S1 收口、文档与切片出口独立复核

**Files (Task 8):**
- Modify: `docs/findings/stage2-slice1-player-weapons.md`（收口节：各 WP verdict 表、读数、`mapping_version` 变更与重采记录、T1 any% 重采后 `player_shot=42` 不变、缺陷/非阻断/缺口、退出复核记录）
- Modify: `docs/design/legacy-retirement-ledger.md`（按实测更新 S1 退役/替代；未替代范围）
- Modify: `docs/design/modern-rewrite-development-plan.md`（阶段 2 进度：S1 完成与出口）
- Modify: `docs/spec/stage2-slice1-player-weapons.md`（状态行：通过/复核锚）
- Modify: `docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md`（勾选 Step/复核记录）

**Interfaces (Task 8):**
- 出口检查（规格 §1.3 / §8）：`cargo test --workspace`、`pytest tools/tests/test_contract_*.py`、`run.py selftest`、`run.py check`、6 个新场景 `run --kernel modern --runs 3` 全 match、4 个 s1-* match（重采后）、既有阶段 0 T2 场景重采后语义结果不变、T1 any% oracle 重采计数 42 不变、legacy 11 场景基线一致、`gates/cli.py l4`、`gates/cli.py all`（如实记录既有 SELFTEST T1⑥ 等）、`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1。
- 独立复核：`v-wp21-domain`（Task1）、`v-wp21-contract`（Task2）、`v-wp22-player`（Task3）、`v-wp23-weapons`（Task4）、`v-wp24-sim`（Task5）、`v-wp24-shell`（Task6）、`v-wp24-scenarios`（Task7）全部 pass；另派 `v-stage2-s1-exit`（只读 worktree；按规格 §1.3/§8 与上述读数独立复算，含重采后旧场景 sha/语义、T1 42、新场景 match、legacy 回归；产出 verdict + 阻断/非阻断）。
- 门禁/架构：`architecture-boundary` strict=0/legacy 2058/基线 684/allowlist=0；`dependency-direction` 0 违例；`no-env-hooks` PASS；`rust_test_count` 基线更新（只升）。

**Steps (Task 8):**
- [x] Step 1: `python3 gates/cli.py status`；采集出口读数（每项命令与输出存档 to findings）。（2026-12-18：findings §8.2：workspace 1697、pytest 118、selftest 117/1、check 19/15/22/0、6 新+s1 4 runs3 全 match、old16 body 同、T1 `player_shot=42`、legacy 11 同基线、l4 PASS 172、all RC=1 既有 T1⑥、check 26/0/3/1）
- [x] Step 2: 更新 findings/ledger/dev-plan/spec 状态/计划勾选（不把未实现写成完成；T1 any% 与未覆盖缺口如实）。（2026-12-18：findings §8、ledger §4/§8/§10、dev-plan 状态/§5.1、spec 状态行；见分支 `wp2-task8-exit`）
- [x] Step 3: 派 `v-stage2-s1-exit` 独立复核；非阻断项记录；阻断项修复→重验→重派；verdict=pass 后补齐复核记录。（2026-12-18：隔离 worktree `/tmp/v-stage2-s1-exit` @`8bd67c8b` 复核：`VERDICT: pass`，无阻断；独立读数 1697/118/117-1/19-15-22-0/10 场景 match/旧 16 body 同/T1 `player_shot=42` 无 ending_reached/legacy 11 基线/l4 PASS 172/all RC=1 既有 T1⑥/check 26-0-3-1；6/6 变异 CAUGHT；N1–N5 文档修正并入收口提交，记录见 findings §9）
- [x] Step 4: 提交 `docs(stage2): 阶段 2 切片 S1 收口与出口记录（v-stage2-s1-exit verdict=pass）` 并勾选 Task 8；master 干净。（2026-12-18：收口提交含 N1–N5 修正与 findings §9；ff-only 合入 master 并删分支 `wp2-task8-exit`）
- [x] Step 5: 向用户汇报 S1 完成读数、证据、非阻断/遗留与下一步（S2）。（2026-12-18：汇报 S1 出口 pass 与读数/遗留；下一步按规划进入 S2 子规格与计划）
