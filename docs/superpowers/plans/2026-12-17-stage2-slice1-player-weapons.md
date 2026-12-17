# 阶段 2 切片 S1 玩家与武器 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 按 `docs/spec/stage2-slice1-player-weapons.md` 把「玩家与武器」整块语义迁入新内核：输入意图（change/retrig）、全部玩家动作状态机与物理、受击/无敌/击退/死亡/重生初始化、光束/波尔/冰/长束/导弹/炸弹与 3 槽投射物（含 ROM 纠正 `DIVERGENCES 0xD522` 与炸弹 gear 位），扩展契约字段/事件/`provisions` 与 `s2-s1-*` T2 场景直至 `--kernel modern` 下全 `match`；旧 `game-core` 与 legacy 默认路径不变。

**Architecture:** `game-domain`（语义值对象与 `AbilitySet`/BCD 能量；无字节面）→ `game-sim`（`Player`/新 `weapons`/`projectiles` 模块 + `Sim` 组合；只依赖 `game-domain`+`game-data`）→ `game-shell-pc`（`modern.rs`/`contract.rs`/`main.rs` 契约投影、`provisions` 应用、显式参数；legacy 不变）→ 契约测试台 `tools/contract/*` 与 `data/contract/*`（字段/事件/`provisions`/场景扩展，向后兼容）。旧核心 `crates/game-core` 冻结，只作行为参考与回归网。

**Tech Stack:** Rust 2021（workspace 既有 crates；无第三方新依赖）/ Python 3 标准库（`tools/contract`、`gates`）/ FCEUX 2.2.3（既有 oracle 采集）/ pytest。

**Spec:** `docs/spec/stage2-slice1-player-weapons.md`（阶段 2 切片 S1 规格）；上位：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §5 切片 S1；契约：`docs/spec/presentation-contract.md`；前序：`docs/spec/modern-kernel-foundation.md`、`docs/findings/stage1-vertical-slice.md`。

**Global Constraints:**

- 规格 `docs/spec/stage2-slice1-player-weapons.md` 是 S1 唯一行为口径；未列出的逐帧细节以规格 §0 列出的旧核心函数/旧规格/findings/ROM 为规范来源，实施时逐函数对照并写等价测试；与旧 Rust 冲突项按 ROM（§7）。
- **每步执行后必须独立复核**（用户 m11809 + m15723 + AGENTS §5 + 宪章 §4）：每个 Task 完成后派独立 verifier（证伪立场、独立 worktree、只读、不得为实施方）复核该 Task 改动与证据；**verdict=pass 才算 Task 完成**；WP2.1–WP2.5 各收口一次复核，切片出口另派 `v-stage2-s1-exit`。复核结论写进 `docs/findings/stage2-slice1-player-weapons.md` 并入库。
- 复核与提交顺序：实现+测试 → 门禁 → 提交草稿分支 → 独立 verifier 复核（凭分支 commit 与工作树 diff）→ **verdict=pass 后**合入 master/记账并删分支；Task 内不得先合入 master 再等复核。复核查出的阻断项修复后重派，直到 pass。
- 每个任务动手前 `python3 gates/cli.py status`；每个提交前 `python3 gates/cli.py check` 无新增 FAIL/SKIP 静默；收尾跑 `python3 gates/cli.py all` 与 `l4` 并如实记录既存失败（SELFTEST T1⑥ 等）。
- 架构边界（宪章 §3.4）：`crates/game-domain/src`/`crates/game-sim/src`/`crates/game-present/src` 零禁用 NES 标识符（含 `pulse`/`ppu`/`vram`/`bank`/`memmap`/`apu` 等子串）与 0x 地址区间字面量；`architecture-boundary` strict=0、legacy 基线 684 条/2058 次不增；`dependency-direction` 0 违例；`game-sim` 不依赖 `game-core`/`game-platform`/`game-present`；`game-present` 只依赖 `game-domain`；`game-domain` 零依赖。
- 旧核心冻结：不修改 `crates/game-core`（包括 `bomb.rs:40` 的 gear 0x02 错误与 `DIVERGENCES 0xD522` 旧行为，只登记旧核心差异，S1 新实现按 ROM 纠正）。`game-data`/`game-present-nes` 既有公共 API 兼容。
- 领域纯净：新内核不以 NES 字节面为模型——`Player`/`Projectile`/`InputIntent` 是语义值对象；旧 RAM 地址只允许出现在 `game-shell-pc`（契约投影/边界适配）与 `tools/contract`（oracle 映射）；`game-sim` 内常量用十进制或具名语义值（如 `SHOOT_MASK_RAW` 由边界函数给出，不写 `0x40`）。
- 契约 v1 向后兼容：新字段/事件标 `since: "s2"`；`schema_version` 保持 `presentation-contract-v1`；旧场景不声明新字段/事件时输出流与比较结果不变；`validate_stream` 忽略额外字段/未声明事件原则不变；`mapping_version` 在 `observation_map.json` 修改后重算并经 `run.py check`。
- 测试台显式参数：`--kernel modern` 才启用新路径；缺省 `legacy` 行为不变；`provisions` 仅 `--kernel modern`（legacy 遇含 `provisions` 场景显式报错退 2，不静默）；禁止 `std::env::var*` 行为开关（`no-env-hooks`）；`--contract-shots` 行为不变。
- 不新增依赖（Rust/Python 均用现有）；生产代码不得含测试钩子；测试真实可变异（关键常量/分支/顺序被改必红）；不依赖 `movies/` 等本地忽略文件。
- `cargo test --workspace` 维护 `rust_test_count` 基线（只升不降；`baseline update --reason` 并在提交信息说明）；`tools/tests/`、`gates/cli.py` 现有测试保持通过。
- 文档：每个 Task 完成时更新 `docs/findings/stage2-slice1-player-weapons.md`（读数/证据/复核记录），计划勾选；`docs/design/legacy-retirement-ledger.md` 在 S1 出口按实测更新；未实现项不得写成完成。

**Review Focus：**

- **规格一致性**：动作 10 态（Standing/Running/Jumping/Rolling/AimingUp/JumpingAimingUp/Dead/Exploding；Door/Elevator 仅枚举）与旧 `handler.rs` 逐函数顺序；输入解码（`changed=((old&!shoot_raw)^new)&new`、`retrig_delay 0x20/0x08`、B 屏蔽移位语义、`retrig` 只在无新按下时产生）；物理（Q8.8、±48、24/18、重力 24、下落 26、变高跳 32、8px 门、`tile>=160` 阻挡、撞顶半速反转不清 AccelY、落地清 AccelY）；受击（i 帧 50、Varia 0x20 半伤、击退 speedY=-3/AccelY=56、推速 3→2→1→0、`$73` 闪烁、低血蜂鸣），死亡（判死 BCD 条件、Dead 25、Exploding 40、SetTimer(4,4) 语义、死后不受伤不控）；武器（槽 0/1/2、波 0x40/冰 0x80/长束 0x04/导弹仅槽 0 且 mode、SELECT 切换需 `Missiles>0` 且在帧尾、DieDelay 0xFF/0x0C、炸弹 gear 0x01/只能地面/倒计时奇数帧/5 相位炸瓦/可炸瓦 `$80-$9F`/`$70-$9F`）；ROM 纠正（`DIVERGENCES 0xD522`：撞固实瓦后波/冰/普通弹不走旧「一律引爆」，按 `07:D609` 与 carry 语义）。
- **契约扩展向后兼容**：`schema.py` 字段/事件白名单与 derived 规则；`oracle_adapter` 新检测器采用旧状态转移语义（shot 0→{1,2,3}、missile 0→11、bomb 0→{5,8}、damaged health u16le 下降）且同帧多槽一事件；`provisions` 校验（frame 范围/name/value/重复/legacy 拒绝）与注入（oracle fixture 地址映射、health BCD 两字节、impl 语义 setter 的帧前生效）；新 `_EVENT_ORDER` 与 impl/oracle 两侧一致；旧 16 场景流/比较不变；`mapping_version` 重算。
- **架构边界与依赖**：`game-sim` 新代码不出现地址/机器布局字面量（`0x40` 等由 `game-domain` 语义位或边界适配换算）；`game-shell-pc` 只做投影/边界；`src/game-*.rs` strict 零命中；不新增白名单条目。
- **测试有效性**：每个行为规则有正向+边界+负例；关键分支（变高跳截断、击退推速帧、模式切换 frame+1、槽占用差异、波/冰穿瓦 vs 爆、炸弹奇数帧、死亡时间线）可被单一变异击红；`provisions` 两侧同帧生效；不依赖未跟踪/本地文件；测试无静默早退。
- **确定性**：同输入多次运行 `s2-s1-*` 流 sha 相同（3 runs）；`Sim` 无 I/O/时钟/随机/环境变量；输入解码跨 tick 状态确定。
- **不掩盖差异**：T2 全绿通过真实场景与字段覆盖（每个新字段/事件至少一处非空洞检查点/事件）；若 oracle 与规格冲突，先取证并更新规格/证据（注明日期更正），不调比较器/容差；不得用 `not_covered` 掩盖缺口（新场景不得有 not_covered）；T1 any% 如实记录。
- **提交与复核**：任务级小步提交（Evidence/Confidence、基线说明）；独立复核记录入库；不伪造读数；不跳过 `status/check/l4/all`；每个 WP 收口与切片出口 verdict=pass 才结项。

---

## File Structure

| 文件 | 责任 | 任务 |
|---|---|---|
| `crates/game-domain/src/{player,event,ability,input,lib}.rs` | `PlayerAction` 10 态/`ProjectileState`/`DamageSource`/`InputIntent`（或解码器在 sim）/BCD 语义能量/新 `GameEvent` 变体 | Task 1 |
| `crates/game-sim/src/input.rs`（新） | `InputDecoder`（旧 `ReadJoyPads` 等价语义；change/retrig/retrig_delay） | Task 3 |
| `crates/game-sim/src/player.rs` | 动作状态机 10 态、物理（roll/aim 等）、受击/无敌/击退/死亡/重生 | Task 3、4 |
| `crates/game-sim/src/weapons.rs`（新） | 开火（光/波/冰/导弹）、`SELECT` 模式切换、炸弹放置/倒计时/爆炸与炸瓦、弹槽状态机 | Task 5 |
| `crates/game-sim/src/sim.rs` | `Sim` 组合（输入解码→投射物→玩家→CheckMissileToggle 顺序）、`outcome`/`destroyed_tiles`/`provisions` 语义 setter/访问器 | Task 5、6 |
| `crates/game-sim/src/lib.rs` | 导出新模块；`Sim`/`Player` 公共接口扩展 | Task 1、3、5 |
| `tools/contract/schema.py` | 新字段/事件白名单、derived 规则、`provisions` 校验、`mapping_version` | Task 2 |
| `tools/contract/oracle_adapter.py` | 10 个新字段/4 新事件检测器、derived getter、`_EVENT_ORDER`、`DETECTOR_ADDRESSES` | Task 2 |
| `tools/contract/oracle_driver.py` | `prepare_capture_inputs` 合并 `provisions` → fixtures（帧 `P+F`、地址映射、BCD） | Task 2 |
| `tools/contract/inputs.py`/`run.py` | `provisions` legacy 拒绝、`run --kernel modern` 照常传场景；新场景支持 | Task 2、7 |
| `tools/tests/test_contract_{schema,oracle_adapter,run,inputs,tolerance_t1}.py` | 契约扩展单测（字段/事件/provisions/回归） | Task 2 |
| `data/contract/observation_map.json` | 追加 10 字段 + 4 事件（`since:"s2"`, verified, evidence），重算 `mapping_version` | Task 2 |
| `data/contract/scenarios.json` | 追加 `s2-s1-*` 场景（帧/检查点/provisions，Oracle 实测钉死） | Task 7 |
| `cases/s2-s1-*.txt` | 新 T2 场景输入 DSL（动作/瞄准/光束/导弹/炸弹/守卫） | Task 7 |
| `crates/game-shell/game-shell-pc/src/contract.rs` | `ScenarioSpec.provisions` 解析/校验、`Provision` 结构 | Task 6 |
| `crates/game-shell/game-shell-pc/src/modern.rs` | 新字段/事件投影（derived 语义映射）、`provisions` 应用、事件收集顺序、`Sim` 接入 | Task 6 |
| `crates/game-shell/game-shell-pc/src/main.rs` | `--kernel modern` 下 `provisions` 场景接线（无新 CLI 标志；legacy 遇 provisions 报错退 2 由 run.py/解析保证） | Task 6 |
| `docs/findings/stage2-slice1-player-weapons.md` | 逐任务读数/证据/复核记录/出口记录 | Task 3–8 |
| `docs/design/legacy-retirement-ledger.md` / `docs/design/modern-rewrite-development-plan.md` | S1 退役项更新/阶段 2 进度 | Task 8 |

---

### Task 1: 领域语义扩展（PlayerAction/投射物/伤害/输入意图/BCD 能量/AbilitySet 映射）

**Files (Task 1):**
- Modify: `crates/game-domain/src/player.rs`（`PlayerAction` 增 8 态变体/辅助 `from_raw_status` 语义边界放 shell？——保持 domain 无 raw 值：域只定义枚举与语义方法）
- Create: `crates/game-domain/src/projectile.rs`（`ProjectileState`）
- Modify: `crates/game-domain/src/event.rs`（`GameEvent` 增 `PlayerMissileFired`/`PlayerBombPlaced`/`PlayerDamaged{health_raw:u16}` 或语义 `health: u16` 待定——见接口）
- Modify: `crates/game-domain/src/ability.rs`（若需语义辅助 `from_gear` 不放在 domain：gear 字节映射留在边界 `game-shell-pc`/`game-sim` 适配函数？决定：`AbilitySet` 保持语义位；gear↔abilities 映射作为语义常量函数放 `game-sim`（非地址面？gear 位数值是 NES 字节面，应仅在 `game-shell-pc/src/contract.rs` 或 `game-sim` 的边界适配中；为遵守 strict，`game-sim` 内不写 `0x40` 等：可将 gear 字节映射为 `AbilitySet` 的函数放 `game-shell-pc/src/contract.rs`（legacy 目录/豁免），`game-sim` 只接收 `AbilitySet`）
- Modify: `crates/game-domain/src/lib.rs` 导出新类型
- Test: `crates/game-domain/src/player.rs`/`projectile.rs` 单测

**Interfaces (Task 1):**
```rust
// crates/game-domain/src/player.rs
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
    PlayerMissileFired,
    PlayerBombPlaced,
    PlayerDamaged { health: Health }, // 语义能量；shell 投影响应 raw BCD u16le
    PlayerDied,
    // 其余事件由后续切片/或占位
}
// Health: 语义能量 0..=999；BCD 转换放 shell/边界（player.health raw u16le 与语义 energy）
```
- 注：`GameEvent` 现有变体 `PlayerDied` 尚未存在（阶段 1 无 `player_died` 事件？阶段 0 observation_map 有 `player_died` 检测，但 `modern.rs` 投影目前无 PlayerDied 变体；Task 6 补投影。`PlayerDamaged` 用 `Health` 语义值，契约投影写 BCD raw 由 shell 完成。
- 测试：`PlayerAction::ALL` 互异且 `contract_name/from_contract_name` 往返；`is_dead_like` 仅 Dead/Exploding；`ProjectileState` 分类与 `contract_name`；`AbilitySet` 既有测试不回归。

**Steps (Task 1):**
- [ ] Step 1: `python3 gates/cli.py status` 记录基线；`cargo test -p game-domain` 记录现状。
- [ ] Step 2: 写失败测试（`PlayerAction::ALL`/往返、`ProjectileState::contract_name`/分类、`is_dead_like`/`is_controllable` 和事件构造）；先跑确认失败。
- [ ] Step 3: 实现上述枚举与接口；保持 `PlayerAction` 前 3 变体顺序/现有调用兼容（`PartialEq` 等）。
- [ ] Step 4: `cargo test -p game-domain`；`gates/cli.py check` 无新增 FAIL；`cargo build --workspace`。
- [ ] Step 5: 提交草稿分支 `wp2-task1-domain`（`feat(domain): 阶段 2 S1 领域类型——动作 10 态/投射物状态/新事件`），派独立复核 `v-wp21-domain`；pass 后合入 master 并记账。

### Task 2: 契约扩展——字段/事件/`provisions`/oracle 检测器与工具校验

**Files (Task 2):**
- Modify: `data/contract/observation_map.json`（新增 §5.1 的 10 字段 + §5.2 的 4 新事件，`since:"s2"`, `status:"verified"`, evidence 完整仓库相对路径；重算 `mapping_version`）
- Modify: `tools/contract/schema.py`（`EVENT_IDS` 增 3 个新事件 id；`FIELD_DOMAINS/TYPES/RULES` 若需；`validate_scenarios` 增 `provisions` 校验；`validate_observation_map` 支持新 derived 字段 evidence；`validate_tolerances` 不回归）
- Modify: `tools/contract/oracle_adapter.py`（`DETECTOR_ADDRESSES` 增 `0x004D/0x0070/0x6878/0x6879/0x687A/0x010E`；`eval_field` 注册 derived getter：`player.action`(字符串映射)、`player.facing`(right/left)、`player.projectile_0/1/2`（状态字符串映射）；`detect_player_shot` 收紧为 0→{1,2,3}；新增 `detect_player_missile_fired`（0→11）、`detect_player_bomb_placed`（0→{5,8}）、`detect_player_damaged`（health u16le 低于上一帧 → `{"health": u16le}`）；`_EVENT_ORDER` 增新顺序；同帧多槽→一次事件；`capture_addresses` 保持跳过 derived）
- Modify: `tools/contract/oracle_driver.py`（`prepare_capture_inputs` 合并 `scenario.get("provisions",[])` 为 fixtures：帧 `P+F`、地址映射、health 语义→BCD 两字节 `$0106/$0107`；与既有 fixtures 冲突规则：同帧同地址后写（provisions 后于 scenario fixtures）或校验拒绝——按规格 §5.3 在测试钉死：provisions 后写覆盖）
- Modify: `tools/contract/run.py`/`inputs.py`（`run --kernel legacy` 遇到含 `provisions` 的场景 → 显式错误退 2（打印场景 id 与原因）；`modern` 照常通过 `--contract-scenarios` 传场景；`normalize_scenario_for_impl` 保留 `provisions`）
- Test: `tools/tests/test_contract_schema.py`/`test_contract_oracle_adapter.py`/`test_contract_inputs.py`/`test_contract_run.py`（新增；既有测试保持绿）

**Interfaces (Task 2):**
- 字段 id/类型/规则（全 `since:"s2"`）：`player.action`(derived str), `player.facing`(derived str), `player.gear`(ram_u8 `0x6878`), `player.missiles`(ram_u8 `0x6879`), `player.max_missiles`(ram_u8 `0x687A`), `player.missile_mode`(ram_bool `0x010E`), `player.invulnerable`(ram_bool `0x0070`), `player.projectile_0/1/2`(derived str 读 `0x03D0/0x03E0/0x03F0`)；派生 getter 返回语义字符串（`action` 0..9 名/其他 `other`；`facing` `$004D&1` 0→right 1→left；`projectile_*` 状态串）。
- 事件检测器（oracle）：
  - `player_shot`: 任一槽 status `0→{1,2,3}`（旧 0→非 0 改严格，忽略 0→11 导弹、0→{5,8} 炸弹）；
  - `player_missile_fired`: 任一槽 `0→11`；
  - `player_bomb_placed`: 任一槽 `0→{5,8}`；
  - `player_damaged`: 本帧 `health` u16le 与上一帧相比严格下降（初始前一帧=初始值；不因非伤害写？health 只在伤害/扣血变化）→ `{"health": current_u16le}`；
  - `player_died`: 非{7,8}→{7,8}（保持）；
  - 同帧多槽满足同条件 → 每类事件只一次。
- `_EVENT_ORDER = (ending_reached, game_mode_changed, area_changed, room_entered, player_jumped, player_shot, player_missile_fired, player_bomb_placed, player_damaged, player_died, enemy_killed, item_collected, sfx_triggered, password_submitted)`。
- `provisions` 校验错误信息含场景 id；允许 name：`gear`、`missiles`、`max_missiles`、`health`、`missile_mode`；值类型 int（bool 拒绝）；范围：gear/missiles/max_missiles 0..=255、health 0..=999、missile_mode 0..=1；frame 1..=场景 end_frame（按有效帧范围）；同场景同 `(frame,name)` 重复→错误；`provisions` 仅 scenario_case 意义（非 scenario_case 若出现→校验错误）。
- oracle 注入地址映射：`gear→0x6878`、`missiles→0x6879`、`max_missiles→0x687A`、`health` 语义→BCD 两字节（例 300→`0x0106=0x00,0x0107=0x03`）、`missile_mode→0x010E`；帧 `P+F`（P=`oracle_alignment.pre_roll_frames`，movie_slice 不允许 provisions）。
- 测试要点：derived getter/字段值；shot/missile/bomb/damaged 转移的命中与不命中（非 0→其他不算；滚轮同帧多槽只一事件）；`_EVENT_ORDER` 稳定；`provisions` 校验正/负例；fixtures fixture 注入帧 `P+F`（含 pre_roll 非 0 用例）；legacy 遇 provisions 报错（CLI rc=2 文字）；旧 16 场景 check/compare/selftest 回归（`pytest tools/tests/test_contract_*.py`）；`mapping_version` 已重算并 `run.py check` rc0。

**Steps (Task 2):**
- [ ] Step 1: `python3 gates/cli.py status`；`python3 tools/contract/run.py check` 记录基线（mapping_version 旧值）。
- [ ] Step 2: 写失败测试（检测器转移/顺序/derived 字段名称/provisions 校验/注入帧/legacy 拒绝/回归）；确认旧实现失败点。
- [ ] Step 3: 更新 `observation_map.json` 新字段/事件（附仓库相对 evidence）；实现 schema/oracle_adapter/oracle_driver/run.py/inputs.py；`tools/contract/run.py check` 重算 `mapping_version`。
- [ ] Step 4: 跑 `pytest tools/tests/test_contract_*.py -q`、`run.py selftest`、`run.py check`；确保旧场景结果不变（旧 16 场景 check + compare 自测）。
- [ ] Step 5: 提交草稿分支 `wp2-task2-contract`（`feat(contract): 阶段 2 S1 契约字段/事件/provisions 扩展（since s2）`），派独立复核 `v-wp21-contract`；pass 后合入 master 并记账。

### Task 3: 输入意图解码（`InputDecoder`）与玩家状态机 8 具象态、物理扩展

**Files (Task 3):**
- Create: `crates/game-sim/src/input.rs`（`InputDecoder`/`InputIntent`，等价旧 `ReadJoyPads`；无地址/旧位字面量？旧位序到语义 `Buttons` 映射在 `game-shell-pc` 边界（PadState→Buttons），`InputDecoder` 只对语义 `Buttons` 做 change/retrig——B 的掩码即 `shoot` 语义位，非字节字面量）
- Modify: `crates/game-sim/src/player.rs`（动作状态机全部 10 态中的 8 个具象态：Standing/Running/Jumping/Rolling/AimingUp/JumpingAimingUp/Dead/Exploding；物理/碰撞/攻击输入；受击/无敌/击退/死亡/重生）
- Modify: `crates/game-sim/src/lib.rs`（`pub mod input;`、导出）
- Test: `crates/game-sim/src/input.rs` 与 `player.rs` 单测（新增；原 15 player 测试保持通过或按语义更新并说明）

**Interfaces (Task 3):**
```rust
// crates/game-sim/src/input.rs
pub struct InputIntent { pub held: Buttons, pub changed: Buttons, pub retrig: Buttons }
pub struct InputDecoder { old: Buttons, retrig_delay: u8 } // 初始 0,0
impl InputDecoder {
    pub fn new() -> Self;
    pub fn decode(&mut self, held: Buttons) -> InputIntent;
}
// decode 等价旧语义：changed = ((old & !shoot_mask) ^ new) & new; retrig = changed; delay = 32;
// else changed=retrig=0; delay = delay.wrapping_sub(1); if delay==0 { retrig=new; delay=8 }
// (shoot_mask = Buttons::SHOOT 语义位；old=new)
```
- `Player` 新语义接口/字段：`action: PlayerAction`（替换现有三态 enum 使用处）、`facing`、`position`、`health: Health`（语义 0..=999；BCD↔语义转换在边界 `game-shell-pc` 或 `game-sim` 用十进制算术非字节字面量）、`abilities: AbilitySet`、`missiles: u8`、`max_missiles: u8`、`missile_mode: bool`、`invulnerable_frames: u8`、`knockback_dir: u8`/`knockback_bomb: bool`、死亡计时、`physics_active`；`Player::tick(&mut self, intent: &InputIntent, layout: &RoomLayout) -> Vec<PlayerEvent>`（阶段 1 的 `(held, prev_held)` 适配为解码后的语义；或保留现有签名内部适配——计划决定：改为 `intent` 并在 `Sim` 统一解码；阶段 1 测试更新为按 intent 构造）。
- `PlayerEvent` 扩展：`Jumped`（沿用；仅 Standing/Running? 事件语义按旧 `player_jumped`：非 2/6→2/6，即 Standing/Running 起跳发；跑跳不发）、`Shot`（光束/普通弹生成——按 R-WB 开火成功时）、`MissileFired`、`BombPlaced`、`Damaged{health: Health}`、`Died`（以及 `Exploded` 仅内部计时）。
- 动作规则按规格 R-PA-1..6/R-PH/R-DM/R-DT 实现（含 `settle_to_stand` 的 UP→AimingUp、`object_check_move_up` 滚球起身、变高跳 32、8px 碰撞门、撞顶半速反转、无敌推速 3→2→1→0、Varia 半伤、BCD 判死、Dead 25→Exploding 40）。
- 关键测试（新增/更新）：输入解码（新按下/保持连发 32/8 节奏、B 屏蔽与其它键变化、无新按下 retrig 自持）；Standing→Running→转向→刹车→Standing；Stand+AimingUp/起跳/滚球（无 MORPH 不滚、滚球移动/碰撞盒/8px 起身成功率/失败保持滚球）；跑跳不触发 `player_jumped`、变高跳 32 截断（数值如阶段 1 测试）；空中 UP 切 JumpingAimingUp；开火消耗事件；怪物/岩浆由 `apply_damage` 语义驱动（`DamageSource` 入口）受击/无敌/推速逐帧/闪烁/低血/死亡 25+40/死后忽略输入/伤害/`reset_to_new_life`；`Player::tick` 确定性。

**Steps (Task 3):**
- [ ] Step 1: `python3 gates/cli.py status`；读旧 `handler.rs`/`physics.rs`/`health_change.rs`/`death.rs` 与规格 §4；列行为对照表（可写进 findings）。
- [ ] Step 2: 写失败测试（`input.rs` 先失败；`player.rs` 新动作/物理/受击/死亡测试按规格期望）；`cargo test -p game-sim` 确认失败点。
- [ ] Step 3: 实现 `InputDecoder`；改造 `Player` 状态与 `tick`，逐条实现动作/物理/受击/无敌/死亡/重生；保持阶段 1 数值测试与 s1-* 行为语义（在 `Sim` 适配后仍 pass）。
- [ ] Step 4: `cargo test -p game-sim`；`cargo test --workspace`；`gates/cli.py check` 无新增 FAIL；关键常量/分支做变异自检（记录于 findings）。
- [ ] Step 5: 提交草稿分支 `wp2-task3-player`（`feat(sim): 玩家动作 10 态/输入意图/受击死亡语义`），派独立复核 `v-wp22-player`；pass 后合入 master 并记账。

### Task 4: 武器/投射物/炸弹（3 槽状态机、开火、`SELECT` 模式、炸瓦）

**Files (Task 4):**
- Create: `crates/game-sim/src/weapons.rs`（投射物 3 槽值对象、开火、模式切换、炸弹、炸瓦结果）
- Modify: `crates/game-sim/src/player.rs`（B 开火调用 points，roll 中 B→放炸弹、AimingUp 等；无地址字面量）
- Modify: `crates/game-sim/src/sim.rs`（接入投射物 tick 顺序、`destroyed_tiles`/`outcome` 访问器；`Sim` 状态）
- Modify: `crates/game-sim/src/lib.rs`
- Test: `crates/game-sim/src/weapons.rs` 单测 + `player.rs`/`sim.rs` 交叉测试

**Interfaces (Task 4):**
```rust
// crates/game-sim/src/weapons.rs
pub struct Projectile { pub state: ProjectileState, pub position: Position, pub velocity: Vec2, /* 语义字段 */ }
pub struct WeaponSystem { pub projectiles: [Projectile; 3], pub destroyed_tiles: Vec<(u8,u8)> /* 语义格坐标 */ }
impl WeaponSystem {
    pub fn tick(&mut self, layout: &RoomLayout, player: &mut Player, intent: &InputIntent) -> Vec<PlayerEvent>;
    pub fn fire_forwards(&mut self, player: &mut Player) -> Option<PlayerEvent>;
    pub fn fire_upwards(&mut self, player: &mut Player) -> Option<PlayerEvent>;
    pub fn place_bomb(&mut self, player: &mut Player) -> Option<PlayerEvent>;
    pub fn toggle_missile_mode(&mut self, player: &mut Player);
}
```
- 规则：规格 §4.5/R-WM/R-WBOMB（含 ROM 纠正 `07:D210/D275/D609/D52C/D5C1/D150/DB17/D65E/D670/D691`；波/冰/普通弹撞瓦与爆炸；槽 0 导弹限制；`MissileCount` 递减/归零 `MissileToggle` 退出；炸弹 gear BOMBS=0x01、FIRE 沿/retrig、`speed_y==0 && on_elevator==0`、只能空槽、DieDelay 0x18、奇数帧递减、5 相位炸瓦 `$80-$9F`/`$70-$9F`、`TileBlast` 槽满/可炸边界按旧/ROM；`destroyed_tiles` 去重顺序）。
- 语义常量在 `game-sim` 用十进制/具名常量（不写 0x 地址）；只在 `game-shell-pc` 的契约/边界函数使用旧 RAM 地址（已有 pattern）。
- 测试：开火槽优先级（槽 0/1/2 顺序；导弹 mode 下槽 1/2 空发普通弹、槽 0 空发导弹；wave/ice 具 gear 与 mode=0；长束 gear→`has_beam_sfx` 语义位）；波轨迹 12 项切换与穿瓦/爆（`D522` 正例：撞固实瓦波束仍移动不爆；普通弹撞固实瓦爆炸；可炸瓦触发 `destroyed_tiles` 且弹状态按 ROM）；冰弹冻结标志；`SELECT` 切换需 `missiles>0`（0 不切；切模式后计数递减归零退回 0；帧尾生效下一帧）；炸弹放置条件（gear 0x01 才放、gear 0x02 不符不放；非地面不放；奇数帧倒计时；爆炸 5 相位与 `destroyed_tiles`）；出屏清槽；所有 slot 满不生成事件不消耗；确定性。

**Steps (Task 4):**
- [ ] Step 1: `python3 gates/cli.py status`；读 `weapon/{projectile,bomb}.rs`、`samus/handler.rs` 开火段与 `prg7_engine.asm` 相关段并写取证对照到 findings。
- [ ] Step 2: 写失败测试（开火/槽/模式/炸瓦/炸弹/ROM 纠正，逐用例）；确认失败。
- [ ] Step 3: 实现 `weapons.rs` 与 `Player`/`Sim` 接入（tick 顺序：投射物→玩家→CheckMissileToggle 等按规格 §4.6）。
- [ ] Step 4: `cargo test -p game-sim`/`--workspace`；`gates/cli.py check`；关键分支变异自检。
- [ ] Step 5: 提交草稿分支 `wp2-task4-weapons`，派独立复核 `v-wp23-weapons`；pass 后合入 master 并记账。

### Task 5: `Sim` 组合与 tick 顺序、访问器、`provisions` 语义 setter 与 `tests/s1` 回归

**Files (Task 5):**
- Modify: `crates/game-sim/src/sim.rs`（`Sim` 组合：`InputDecoder`、`WeaponSystem`、`Player` 新类型；tick 顺序 ①输入解码②Title/flow 状态机（沿用阶段 1）③投射物 tick④玩家 tick⑤`CheckMissileToggle`⑥事件排序；新访问器 `player()`/`projectiles()`/`destroyed_tiles()`/`outcome()`；`Sim::tick(&mut self, input: &InputFrame) -> Vec<GameEvent>` 外部签名保持，但内部用新解码器（注意阶段 1 `Sim` 的 `prev_held` 逻辑保留 Title/flow 语义；`Buttons` 是 held））
- Modify: `crates/game-sim/src/lib.rs`
- Test: `crates/game-sim/src/sim.rs` 新测试（阶段 1 全部测试保持通过；`s1` 语义回归；tick 顺序：同帧爆炸/生成/切换的次序；事件排序）

**Interfaces (Task 5):**
- `Sim::new()`（`Option<Self>` 既有）、`tick(&mut self, input: &InputFrame)`、`mode()`、`player()`、`projectiles() -> &[Projectile;3]`、`destroyed_tiles() -> &[(u8,u8)]`、`outcome() -> Option<Outcome>`（如 `GameOverRequest`，S5 消费；S1 `Dead 25→Exploding 40→request`）。
- `provisions` 语义 setter：`Player::set_energy(u16)`（语义 0..=999；与边界 BCD 转换）、`set_gear(AbilitySet)`（以及 gear 原始字节访问）、`set_missiles(u8)`、`set_max_missiles(u8)`、`set_missile_mode(bool)`——由 shell 解析/校验后调用（Task 6）；`Sim` 不解析 JSON。
- 事件顺序：同一 tick 事件按产生收集/排序（`game_mode_changed` 等阶段 1；`player_jumped`→`player_shot`/`missile_fired`/`bomb_placed`→`player_damaged`→`player_died`）；同帧多槽同类事件一次（`PlayerEvent` 去重规则）。
- 测试：阶段 1 4 场景所需的 Sim 测试保持（`s1-title-start` 时间线等）；新增：tick 顺序（投射物先 tick→同帧新生成在玩家 handler 后不移动；SELECT 在帧尾后下一帧生效；玩家死亡同帧事件）；`s1-*` 语义在更新后的 `Sim` 仍符合（可在 shell 集成前以 `Sim` 单测照搬 `s1-walk` 数值）。

**Steps (Task 5):**
- [ ] Step 1: `python3 gates/cli.py status`；确认 `Sim` 现有测试基线。
- [ ] Step 2: 写失败测试（新顺序/事件排序/访问器/阶段 1 回归）。
- [ ] Step 3: 改造 `Sim` 接入新 `InputDecoder`/`WeaponSystem`/动作；保持 `GameModeChanged` 等 title 行为与阶段 1 `s1-*` 一致（`InputFrame` 仍传 `held`）。
- [ ] Step 4: `cargo test -p game-sim`/`--workspace`（`cargo build --release -p game-shell-pc` 需通过，因 shell 使用 `Sim` 旧接口 `tick(&InputFrame)` 保持不变）；`gates/cli.py check`。
- [ ] Step 5: 提交草稿分支 `wp2-task5-sim`，派独立复核 `v-wp24-sim`；pass 后合入 master 并记账。

### Task 6: shell 契约投影/`provisions` 接线与新字段/事件输出

**Files (Task 6):**
- Modify: `crates/game-shell/game-shell-pc/src/contract.rs`（`ScenarioSpec` 增 `pub provisions: Vec<Provision>`；`Provision { frame: u32, name: String, value: i64 }`；解析 JSON 校验：数组、frame 非负 int、name 合法、value int 范围、重复拒绝；错误消息含场景 id/字段）
- Modify: `crates/game-shell/game-shell-pc/src/modern.rs`：
  - `build_field`/投影函数输出新字段（derived `player.action`/`facing`/`projectile_0..2` 用字符串；`gear/missiles/max_missiles/missile_mode/invulnerable` 原值；`player.health` 仍 `health_raw(energy)` BCD u16le）。
  - `ModernObserver::observe`：在本地帧开始前应用 `provisions`（frame==local_frame 的每条：调用 `Player` setter：`set_gear(abilities_from_gear(value))`/`set_missiles`/`set_max_missiles`/`set_missile_mode`/`set_energy(value)`；health→`set_energy` 语义；`abilities_from_gear` 映射在此边界文件内），然后 `sim.tick`；事件映射新增 `PlayerMissileFired`→`player_missile_fired`、`PlayerBombPlaced`→`player_bomb_placed`、`PlayerDamaged{health}`→`player_damaged{health: bcd_health_raw(energy)}`、`PlayerDied`→`player_died`；`EVENT_ORDER` 更新；`observe_fields` 声明过滤保持；`Sim` 访问器输出 `projectile_*`。
  - `main.rs`：modern 路径传场景中发现 `provisions` 的情况照旧（shell 只解析 `--contract-scenarios` 的 scenario JSON；无新 CLI）；legacy 路径行为保持（若 legacy 场景含 `provisions`，由 `run.py` 拒绝；shell `ContractObserver` legacy 不使用 provisions，保持原样）。
- Test: `crates/game-shell/game-shell-pc/src/contract.rs`/`modern.rs` 新增测试（provisions 解析正/负例、投影字段、事件映射、oracle/impl 同帧生效、`provisions` 在 frame 1/末尾边界、未知/重复拒绝）；`tools/tests/test_contract_run.py` 若涉及（不新增 CLI）。

**Interfaces (Task 6):**
- `ScenarioSpec.provisions: Vec<Provision>`；JSON 缺省空数组；legacy 场景的 `ContractObserver` 不消费。
- `ModernObserver::observe` 帧处理顺序：`sched_frame`→`local_frame` 映射→若 Some：应用该帧 `provisions`（先于 tick）→`sim.tick(&InputFrame{held})`→写出观察字段/events（用 tick 后状态；`player_damaged` 的 health data 为 As u16le raw 投影自语义 `Health`）。
- `Provision` 重复/非法值容错：`load_scenario` 返回 `Err`，main 退 2；`run.py check` 已先行校验（双保险）。
- 投影值映射：`projectile_N` 按 `ProjectileState::contract_name()`（empty/normal_beam/wave_beam/ice_beam/exploding/bomb_placed/bomb_countdown/bomb_explode/missile）；`action` 按 `PlayerAction::contract_name()`；`facing` 按枚举 right/left。注意 `oracle_adapter` 侧 `eval_field` 的字符串格式必须与其实投影一致（Task 2 已定，联调核对）。
- 测试：用临时/内存 Sim 或脚本最小场景（测试可直接构造 `Sim` 与 `ScenarioSpec` 断言 observe 输出 JSON 帧）；`s1-*` 场景输出不变（`ModernObserver` 旧字段投影回归）。

**Steps (Task 6):**
- [ ] Step 1: `python3 gates/cli.py status`；读 `contract.rs`（`ScenarioSpec::load`）、`modern.rs` 现有投影/测试、`main.rs` modern 参数解析；确认无新 CLI 需求。
- [ ] Step 2: 写失败测试（provisions 解析/投影/事件/回归）；确认失败。
- [ ] Step 3: 实现 `contract.rs`/`modern.rs` 修改；`cargo test -p game-shell-pc`；`cargo build --release -p game-shell-pc`。
- [ ] Step 4: 本地小场景/临时 scenarios 人工核对 provisions 生效（oracle vs impl 同帧）；`gates/cli.py check` 无新增；`pytest tools/tests/test_contract_*.py`。
- [ ] Step 5: 提交草稿分支 `wp2-task6-shell`，派独立复核 `v-wp24-shell`；pass 后合入 master 并记账。

### Task 7: `s2-s1-*` 场景 oracle 实测、T2 全绿与回归

**Files (Task 7):**
- Modify: `data/contract/scenarios.json`（加 §5.4 场景 `s2-s1-actions`/`aim`/`beam-ice-wave`/`missile`/`bombs`/`guard`；每个含 `provisions`、显式 `start_frame=1/end_frame=N`、`checkpoints`、`observe_fields`/`observe_events`；场景由实测钉死后写入）
- Create: `cases/s2-s1-*.txt`（DSL 输入：`name`/`frames`/`press`/`hold`/`endFrame`；使用 `scenario_run` 解析器；避开滚动/加载/敌人/门）
- Modify: `docs/findings/stage2-slice1-player-weapons.md`（场景实测证据：帧/检查点/流 sha/oracle 与 impl 读数）
- Optional Modify: `tools/contract/inputs.py`/`run.py` tests if scenario DSL needs (likely not).

**Interfaces (Task 7):**
- 场景设计（帧数在实测中可调）：`s2-s1-actions`（Stand→Run→刹车→转向→跑跳→变高跳/落地；`observe_fields: flow.mode, player.action, player.facing, player.position_x, player.position_y`；`observe_events: game_mode_changed, player_jumped, player_shot`；无 provisions）；`s2-s1-aim`（UP 按进入 AimingUp、A 跳 JumpingAimingUp、空中 UP+B 上射、DOWN+B 横射、落地；`observe_fields` 加 `player.projectile_0` 等；事件 shot）；`s2-s1-beam`（provisions gear WAVE/ICE/LONG 不同场景或分案；B 沿/连发；`observe_fields`: `player.action, player.gear, player.projectile_0/1/2`；事件 `player_shot`）；`s2-s1-missile`（provisions `max_missiles`/`missiles`/`missile_mode` 等；SELECT 切换、开火、count 递减/归零退出；`observe_fields`: `player.missile_mode, player.missiles, player.max_missiles, player.projectile_0/1/2`；events `player_shot`/`player_missile_fired`）；`s2-s1-bombs`（provisions gear BOMBS+MORPH、DOWN 滚球、B 放、倒计时、爆炸；`observe_fields`: `player.action, player.gear, player.projectile_0/1/2`；events `player_bomb_placed`）；`s2-s1-guard`（START 在 Game 无效、无操控输入时不激活物理、SELECT 在 missiles==0 不切 mode；`observe_fields`: `player.action, player.position_x, player.position_y, player.missile_mode, player.missiles`）。
- 记录每场景 `run --kernel modern --runs 3` 的 `status/result/first_divergence/not_covered/runs sha`，写入 findings；所有新场景须 `match`（无 not_covered）。
- oracle 实测流程：`python3 tools/contract/run.py capture-oracle <id> --out /tmp/s2-<id>`（先小范围试跑确定帧/相位；scenario_case 需要时可设置 oracle_alignment/对齐核查；无滚动触发）。若发现语义与规格不符：先按 A/B 证据更新规格/计划并提交（注明更正），不得改比较器/阈值。
- 回归：`run.py run s1-* --kernel modern --runs 3`（4 场 match）、legacy 11 场景基线（`--kernel legacy --runs 1 --skip-oracle --build ...`）读数一致；`pytest tools/tests/test_contract_*.py`、`run.py selftest`、`run.py check`。

**Steps (Task 7):**
- [ ] Step 1: `python3 gates/cli.py status`；`git status`/基线确认。
- [ ] Step 2: 为每个新场景写 DSL/temp 清单；先用 oracle 采集小样本确认帧/检查点（每场景独立采集；不伪造）。
- [ ] Step 3: 写入最终 `data/contract/scenarios.json` 与 `cases/s2-s1-*.txt`；跑 `run.py check` + `pytest tools/tests/test_contract_*.py`。
- [ ] Step 4: `run.py run <id> --kernel modern --runs 3` 全绿（6 场景 match）；修 impl 实现/投影直到 match（禁改比较器/容差）；记录 sha 入 findings。
- [ ] Step 5: 回归 s1-* + legacy + `pytest` + `gates/cli.py check`/`l4`/`all` 读数记录（既有失败披露）；`cargo test --workspace`，基线更新。
- [ ] Step 6: 提交草稿分支 `wp2-task7-scenarios`，派独立复核 `v-wp24-scenarios`（独立复算流 sha/检查点/场景非空洞/回归）；pass 后合入 master 并记账。

### Task 8: S1 收口、文档与切片出口独立复核

**Files (Task 8):**
- Modify: `docs/findings/stage2-slice1-player-weapons.md`（收口节：各 WP verdict 表、读数、缺陷/非阻断/缺口、T1 any% 情况、退出复核记录）
- Modify: `docs/design/legacy-retirement-ledger.md`（按实测更新 S1 退役/替代；未替代范围）
- Modify: `docs/design/modern-rewrite-development-plan.md`（阶段 2 进度：S1 完成与出口）
- Modify: `docs/spec/stage2-slice1-player-weapons.md`（状态行：通过/复核锚）
- Modify: `docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md`（勾选 Step/复核记录）

**Interfaces (Task 8):**
- 出口检查（规格 §1.3 / §8）：`cargo test --workspace`、`pytest tools/tests/test_contract_*.py`、`run.py selftest`、`run.py check`、6 个新场景 `run --kernel modern --runs 3` 全 match、4 个 s1-* match、legacy 基线、`gates/cli.py l4`、`gates/cli.py all`（如实记录既有 SELFTEST T1⑥ 等）、`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1。
- 独立复核：`v-wp21-domain`（Task1）、`v-wp21-contract`（Task2）、`v-wp22-player`（Task3）、`v-wp23-weapons`（Task4）、`v-wp24-sim`（Task5）、`v-wp24-shell`（Task6）、`v-wp24-scenarios`（Task7）全部 pass；另派 `v-stage2-s1-exit`（只读 worktree；按规格 §1.3/§8 与上述读数独立复算；产出 verdict + 阻断/非阻断）。
- 门禁/架构：`architecture-boundary` strict=0/legacy 2058/基线 684/allowlist=0；`dependency-direction` 0 违例；`no-env-hooks` PASS；`rust_test_count` 基线更新（只升）。

**Steps (Task 8):**
- [ ] Step 1: `python3 gates/cli.py status`；采集出口读数（每项命令与输出存档 to findings）。
- [ ] Step 2: 更新 findings/ledger/dev-plan/spec 状态/计划勾选（不把未实现写成完成；T1 any% 与未覆盖缺口如实）。
- [ ] Step 3: 派 `v-stage2-s1-exit` 独立复核；非阻断项记录；阻断项修复→重验→重派；verdict=pass 后补齐复核记录。
- [ ] Step 4: 提交 `docs(stage2): 阶段 2 切片 S1 收口与出口记录（v-stage2-s1-exit verdict=pass）` 并勾选 Task 8；master 干净。
- [ ] Step 5: 向用户汇报 S1 完成读数、证据、非阻断/遗留与下一步（S2）。
