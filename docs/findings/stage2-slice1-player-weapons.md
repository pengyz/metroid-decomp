# 阶段 2 切片 S1（玩家与武器）实施与复核记录

> 规格：`docs/spec/stage2-slice1-player-weapons.md`（通过 `v-spec2-s1` 复核，2026-12-17）。
> 计划：`docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md`。
> 上位：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §5 切片 S1。

## 0. 规格/计划独立复核记录（2026-12-17）

计划与规格草案提交 `5da0e2a6`，经独立 verifier（只读、隔离 worktree、证伪立场）多轮复核：

| 轮次 | 对象 | 结论 | 阻断 / 修复 | 提交 |
|---|---|---|---|---|
| v-spec2-s1 | 5da0e2a6 | fail | B1–B8（`player_shot` 兼容/T1 基线、`player.action` 开场淡入映射、受击 `$73/$77` 语义、判死式、伤害 u16、provisions 落点、开火/炸弹相位与帧序、类型与归属）；首轮按「保留 `player_shot` 旧义 + 新增 `player_beam_fired`」修 | 180f398e |
| v-spec2-s1-r2 | 180f398e | fail | B3 DamageSource 三源方向/闪烁（旧 `weapon/projectile.rs:478/531-536/610-760`）；B7 开火/炸弹相位（`origin`/`facing` 需在位移前捕获）；B8 `InputIntent` 归属；其余非阻断 | 394d504c |
| v-spec2-s1-r3 | 394d504c | fail | B7 残留：Run 地面开火早于转向（旧 `samus/handler.rs:303-304/318-322`）须用转向前 `facing`；炸弹门 `speed_y==0 && !on_elevator` 须在物理前求值（旧 `:1543` 早于 `:1551`），WeaponSystem 不重查 post-tick | 071e8ce1 |
| v-spec2-s1-r4 | 071e8ce1 | pass | 另提 a/b/c 建议：`on_elevator` 字段、炸弹门仅 Rolling 路径、空中开火按 `anim_reset_index==0x35` | c3fe794d |
| v-spec2-s1-r4（增量） | c3fe794d | fail | r4 建议写入的两处括注与旧核心矛盾：①Standing+DOWN+B 同 tick 照常开火（有 MORPH 转滚），只不放置；②跑跳上升写下的 0x35 在下落 `disp>=0x18` 期间保持，`disp<0x18` 转 Jump 后才横射 | f8dcd22c |
| v-spec2-s1-r4（增量） | f8dcd22c | **pass** | 无阻断；非阻断观察（§8.2 #3 验收句可后续补；plan 简写；文档重复行无回归） | — |

核对读数：`f8dcd22c` 工作树干净；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；规格 317 行、计划 318 行；计划未勾选 checkbox（实施中逐 Task 勾选）。

## 1. Task 1：领域类型（`PlayerAction` 10 态 / `ProjectileState` / 新事件 / `InputIntent`）

- 提交：`922a9405 feat(domain): 阶段 2 S1 领域类型——动作 10 态/投射物状态/新事件（Task 1）`（父 `b928a5b0`，分支 `wp2-task1-domain`；12 files +374/-10）。
- 改动：`crates/game-domain/src/{player,event,input,projectile,lib}.rs`（`PlayerAction` 10 态+契约名+`ALL`/`from_contract_name`/`is_dead_like`/`is_controllable`；`ProjectileState` 9 态+`is_beam`/`is_bomb`/`is_empty`；`DamageSource` 三源；`InputIntent{held,changed,retrig}`；`GameEvent` 新变体 `PlayerBeamFired/PlayerMissileFired/PlayerBombPlaced/PlayerDamaged{health}/PlayerDied`）、`crates/game-sim/src/{player,sim}.rs`（枚举兼容匹配与新事件相对次序）、`crates/game-shell/game-shell-pc/src/modern.rs`（新事件投影/BCD `health_raw`）、基线 `rust_test_count 1622→1630`、计划 Task 1 Steps 1–4 勾选。
- 复核：`v-wp21-domain`（隔离 worktree `/tmp/v-wp21-domain` @ `922a9405`，只读、证伪立场）**VERDICT: pass**（无阻断）。
  - 独立读数：`cargo test -p game-domain` 28 passed（+8）；`cargo test --workspace` 1630 passed/0 failed/1 ignored（既有 doctest）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（补只读软链后；architecture strict=0/legacy=2058/baseline=684/allowlist=0、no-env-hooks PASS、dependency-direction 0、rust_test_count 1630 基线一致、baseline_history `1622→1630` 与 SHA256SUMS 一致）。
  - 逐项核对：`PlayerAction` 10 态顺序/契约名/`from_contract_name`/分类与 spec §3.1 一致；`ProjectileState` 9 态与 §3.2 一致；`DamageSource`/`InputIntent`/`GameEvent` 与 §3/§5.2 一致；`modern.rs` 投影 `player_damaged` 用 `health_raw(300)=768`；`game-sim` 兼容匹配语义等价；strict 目录 0 命中；无超范围/调试残留。
  - 变异抽验：契约名/不可控分支/`is_dead_like`/`from_contract_name("other")`/`ProjectileState` 名称/`is_bomb`/`ALL` 长度 7 项均被捕获。存活（非阻断）：`from_contract_name` 大小写不敏感变异无负例；`modern.rs` 新事件投影分支当前不可达（Task 6 覆盖）；`sim.rs` 新事件 rank 分支当前不可达（新事件产生时补顺序单测）。
  - 非阻断建议：`player.rs` 注释「S1 实现 0..8」改为 0/1/2/3/4/6/7/8（5/9 仅枚举格）；`game-sim/src/player.rs:155` 的 `_ => {}` 可显式列出 7 态或注释；`ability.rs` 无改动是计划允许的 no-op；复核后补本记录并勾 Step 5。
- 计划 Step 5 已勾选；复核通过后 `--ff-only` 合入 master 并删除 `wp2-task1-domain`。

## 2. Task 2：契约字段/事件/provisions 扩展（since s2）

- 提交：`6b9fa202 feat(contract): 阶段 2 S1 契约字段/事件/provisions 扩展（since s2）（Task 2）`（父 `fa20e62d`，分支 `wp2-task2-contract`；11 files +722/-13，含新测试 `tools/tests/test_contract_schema.py`）。
- 改动：`data/contract/observation_map.json` 追加 10 字段（`player.action/facing/invulnerable/gear/missiles/max_missiles/missile_mode/projectile_0/1/2`，`since:"s2"` verified，证据锚 `constants_ram.asm`/`ram_map.rs`/`weapon-proj-slot.md`）与 4 事件（`player_beam_fired`/`player_missile_fired`/`player_bomb_placed`/`player_damaged`），`player_shot` 保持旧义（0→非 0，T1 any% 旧计数 42 不变）；`mapping_version=13ae7d54c568a44201b6217d56cca9ab73206e1d89a4c4557aedc9d609d63db6`。`schema.py`：`EVENT_CATEGORIES` 玩家动作增 `player_beam_fired`（`EVENT_IDS` 仅新增此 1 项）、`PROVISION_NAMES` 校验（仅 scenario_case、frame 1..=end（省略靠解析器 frames）、value 范围、重复拒绝、movie_slice 非空拒绝）。`oracle_adapter.py`：derived `player.action`（0..9/0x14..0x18/0xFF/bit7→standing/其他 other）、`player.facing`（0/1/其他）、`player.projectile_*`（0..11 名/other）；新检测器 beam_fired(0→{1,2,3})/missile_fired(0→11)/bomb_placed(0→{5,8})/damaged（health u16le 严格下降，data `{"health": 当前}`）；`_EVENT_ORDER` 15 项。`oracle_driver.py`：`provision_fixtures`→fixtures（gear→0x6878/missiles→0x6879/max_missiles→0x687A/health→BCD 0x0106/0x0107/missile_mode→0x010E；帧 `P+F`；DSL fixtures 先、provisions 后写；movie_slice 非空拒绝）。`inputs.py` `check_kernel_provisions`（legacy 非空→ValueError），`run.py` `cmd_run` 预检 + `capture_impl_for` 拒绝（rc=2、输出含场景 id），CLI/测试。
- 验证读数：`python3 -m pytest tools/tests/test_contract_*.py -q` **118 passed**；`python3 tools/contract/run.py selftest` **117 passed, 1 deselected** rc=0；`run.py check` rc=0（19 字段、15 事件、16 场景、0 容差）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`cargo test` 未动 Rust（基线 1630 一致）。旧 16 场景清单仍通过校验；旧 `analysis/contract/*/oracle.jsonl` 因 `mapping_version` 变更在 compare 报 header 不一致（预期，Task 7 重采并更新基线 findings）。
- 复核：`v-wp21-contract`（隔离 worktree `/tmp/v-wp21-contract` @ `6b9fa202`，只读、证伪立场）**VERDICT: pass**（无阻断）。
  - 逐项核对：字段/证据锚/derived getter 与规格 §5.1 一致；事件旧义与新检测器转移/同帧多槽只一次/15 项顺序一致；provisions 校验、注入映射、帧 `P+F`、同帧后写覆盖、movie_slice 拒绝均符合；legacy 预检/capture-impl/normalize 保留 provisions 无静默路径；隔离树 `gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1（补只读未入库资产链后；`trace-diff` 的 `samus-move3.frames.jsonl` 0 字节缓存为既有 TOLERATED）；变异抽验 6/8 捕获（action bit7、slot transition、provision frame 上界、legacy 门、BCD lo/hi 交换、同帧先写顺序均捕获）。
  - 未捕获（非阻断，测试缺口）：①`build_capture_lua` fixtures 写入顺序反转——测试只断言 fixture 列表顺序未断言生成 Lua 同帧写入顺序（实现因 Python 稳定排序 + `sorted` 正确，但建议补直接断言）；②`health_to_bcd_bytes` tens/ones 互换——既有用例仅 300（十位/个位均为 0），建议补 123/999 等。
  - 非阻断建议：`schema.py` `name not in PROVISION_NAMES` 对不可哈希值（`[]`/`{}`）会抛 `TypeError` 而非校验错误列表（建议 `isinstance(name, str)` 前置）；计划 Interfaces 的 `player.facing` 写 `$004D&1` 与规格「精确 0/1/其他」略异，建议同步；`player.gear` evidence 用 `ram_map.rs:130`，规格提及位组 `ram_map.rs:214`，可补 `ram_map.rs:211-221`；`provision_fixtures` 对 falsy 非 list 值返回空列表、依赖 schema 预校验，可加防御性断言。上述留待后续实现任务顺手处理，不影响 Task 2 完成判定。
- 结论：Task 2 独立复核 pass；按流程合入 master 并勾选计划 Task 2 Step 5。

## 3. Task 3：输入意图解码与玩家动作/受击/死亡（`InputDecoder`、`Player`）

- 提交：`053a5f93 feat(sim): 阶段 2 S1 Task 3 玩家动作 10 态/输入意图/受击死亡语义`（父 `46d5912d`，分支 `wp2-task3-player`，7 files +1667/-151）。新增 `crates/game-sim/src/input.rs`（`InputDecoder`）；重写 `crates/game-sim/src/player.rs`（10 态动作/物理/受击/无敌/死亡/重生 + 61 测中 player 35 测）；`crates/game-sim/src/lib.rs` 加 `pub mod input;`；`crates/game-sim/src/sim.rs` 最小适配；基线 `rust_test_count 1630→1649`。
- 行为语义（对照 `docs/spec/stage2-slice1-player-weapons.md` §4 与旧核心 A 级证据）：
  - `InputDecoder`：`new != old` → `changed.shoot = new.shoot`（忽略 old.shoot）、其余位 `new && !old`；`retrig=changed`、`delay=32`；否则 `changed=retrig=none`、`delay=delay.wrapping_sub(1)`、归零→`retrig=new`、`delay=8`；`old=new`。每 tick（含 Title 期）由 `Sim` 解码、跨 Title→Game 连续维护。
  - `Player` 新字段：`abilities/missiles/max_missiles/missile_mode/invulnerable_frames/knockback_dir/knockback_flicker/death_frame_counter/low_health_beep/on_elevator`（初值见 `new_ready()`）；`reset_to_new_life()` 回初态（含 `physics_active=false`）；`player.action` 10 态，S1 不产生 `EnteringDoor/Elevator/other`。
  - 动作 R-PA：Standing（输入掩码 right/left/down 优先，UP 仅在无方向/下；`changed.jump`→Jumping+`Jumped` 事件且本 tick 无位移；shoot→意图；DOWN 且 MORPH_BALL&&accel_y==0→Rolling；settle_to_stand 按 held.up→AimingUp）、Running（地面 3 帧动画延迟分支/跑跳无 Jumped/开火用转向前 facing）、空中 Running（动画位 `0x35` 判开火方向，不读 held.up；松 UP 保持 0x35）、Jumping/JumpingAimingUp（变高跳 32 截断、水平 ±1、落地按 held.up→AimingUp/Standing，松 UP 保持 0x35 直到落地）、Rolling（MORPH_BALL&&accel_y==0 进、滚球半径/碰撞盒 radiusY=8、起身 `(changed.up||changed.jump)&&!held.down` 临时半径 16、测试点 `y-24`、8px 门、成功 `y-=11`+settle+清竖直、失败保持 Rolling）、AimingUp（左右 Run、DOWN 滚、jump→JumpingAimingUp、UP 松开后物理走完再 settle_to_stand 清横向）。
  - 关键 A/B 级证据：旧 `crates/game-core/src/samus/handler.rs`（SamusStand/Run/Jump/Roll/PntUp/Dead 与 `set_samus_jump_anim` 高跳 18/普通 24）；`physics.rs`（`check_stop_horz_mvmt` 滚球放行/非球 SetSamusStand；`SetSamusRun` 转身→RunPntUp quirk）；`weapon/projectile.rs:765-835`（`subtract_health`/Varia 半伤/BCD 借位/<0x10 判死）；`present_nes/oam.rs:137-175`（ObjectCounter 25→Dead2）；`docs/findings/movie-6725m-f1031-unroll.md`（f1030 球态 radiusY=08、f1031 退球后 0F）。
  - 滚球半径：`Player` 增 `ROLL_HALF_HEIGHT=8` 与私有 `radius_y`（new_ready=15）；`check_move_down/up/horizontal/step_physics` 改用 `radius_y`；`set_roll_pose()` 置 8；起身尝试临时 +8（8→16）保留到本 tick 物理，成功末置回 15；失败 tick 末置回 8。地面停驻：站立 y=177 → 滚球 y=184（`roll.half_height` 语义）。
  - 动作/事件接口：`PlayerTick { events, fire: Option<FireRequest{direction,facing,origin}>, place_bomb: Option<PlaceBombRequest{origin}> }`；`PlayerEvent::{Jumped,Shot,BeamFired,MissileFired,BombPlaced,Damaged{health},Died}`（Shot/BeamFired/MissileFired/BombPlaced 由 Task 4 WeaponSystem 推入；Task 3 Player 直接产生 Jumped/Damaged/Died）；`FireRequest.origin/facing` 在物理位移前捕获（Run 地面开火在转向写 facing 之前，故 facing=转向前）；炸弹放置门只在 Rolling 路径：`BOMBS && velocity_y.int_byte()==0 && !on_elevator`；Standing+DOWN+B 照常开火并随后进滚球但不产生 place_bomb。
  - `apply_damage(amount_bcd: u16, source)`：忽略 Dead/Exploding、`invulnerable_frames>0`、`amount_bcd==0`；Varia（`AbilitySet::VARIA_SUIT`）按 BCD 字节半伤（`lo>>1; hi>>1; hi&1 → 0x4F+lo+1`）；`bcd_sub` 逐 nibble 借位；判死 `zero_health||borrow1`（含 <0x10 quirk）；死亡→health=0/action=Dead/counter=0/`Died`（若原 energy>0 先 `Damaged{0}`）；非死→`Damaged{health}`+invulnerable_frames=50+速度/accel/方向/闪烁；三源方向/闪烁与旧 core 一致；`tick_invulnerability` 每 tick 物理前：推速 3×3/2×16/1×16/0×15、`a<3 && accel_x!=0` skip、归零清 dir/flicker；`low_health_beep = energy<170`。
  - 死亡计时：死亡 tick 置 Dead/counter=0；Dead 持续 25 tick（第 1..24 tick 仍 Dead、第 25 tick 切 Exploding 且 counter=0）；Exploding 持续 40 tick（第 40 tick `game_over_requested()==true`）；期间无输入/物理/伤害；`reset_to_new_life` 回初值。`Sim::outcome()` 归 Task 5；Task 3 提供 `Player::game_over_requested()`。
  - `Sim` 最小适配：增 `decoder: InputDecoder`（每 tick decode，含 Title）；Game 路径调用 `player.tick(&intent,&layout)`；事件映射含新事件；临时桥 `fire.is_some()→GameEvent::PlayerShot`（Task 4 接 WeaponSystem、Task 5 重做事件语义）；`prev_held` 仍为 TitleFlow 保留，Task 5 清理。
- 验证读数：`cargo test -p game-sim` **61 passed**（input 9 + player 35 + content 13 + flow 4?）; `cargo test --workspace` **1649 passed / 0 failed / 1 ignored**；基线 `rust_test_count 1630→1649`（只升）；`python3 gates/cli.py check` **PASS=26 FAIL=0 SKIP=3 TOLERATED=1**（17.33–22.15s；architecture strict=0 hits、legacy=2058、baseline=684、allowlist=0、dependency-direction violations=0、no-env-hooks PASS；既有 TOLERATED trace-diff 0 字节缓存）；`cargo fmt -p game-sim` 通过。
- 变异自检（`cargo test -p game-sim --lib -q`，逐项单常量/分支替换后还原；全部捕获）：`RETRIG_DELAY_RESET 32→31`、`RETRIG_DELAY_PERIOD 8→7`、`changed.shoot` 恢复 old 屏蔽、`HIGH_JUMP_GRAVITY 18→24`、`DEATH_DEAD_FRAMES 25→24`、`ROLL_HALF_HEIGHT 8→15`、判死去掉 `borrow1`、起身临时半径不加 8、`fire_triggered` 去掉 retrig、Varia 半伤分支禁用、无敌归零清 dir 分支禁用。
- 新增关键测试（player.rs）：standing/running 开火 pre-turn facing+pre-physics origin；ground/air fire 方向（held.up vs 0x35；低空/Running 0x35）；AimingUp→JumpingAimingUp 松 UP 后仍向上落地 Standing；AimingUp 松 UP 物理后 settle；滚球 MORPH_BALL/地面/空中拒绝、y=184 停驻、起身 y-11、受阻保持（row20 固实）、非对齐 8px 门照常起身、炸弹门（Standing+DOWN+B 开火不放置、Rolling 放置、无 BOMBS/on_elevator/speed_y≠0 不放置）；受击三源/BCD/Varia/quirk/借位/零伤害/死后忽略；无敌 50 帧推速节奏、skip 分支、清 dir/flicker；死亡 Dead 25→Exploding 40→完成→不再溢出+reset 全字段；高跳 18 vs 普通 24；按住 B 32 帧首次 retrig、之后每 8 帧；`InputDecoder` 9 测（按下/保持/松开/B old 屏蔽/仅 B/重置）。
- 非阻断/待办（供 verifier 复核与后续任务）：①`Sim` 的 `player_shot` 临时桥仅按下沿映射，Task 4/5 必须用 `WeaponSystem` 空槽后真实 `player_shot`语义替换（阶段 1 s1-shoot 当前保持 pass）；②`prev_held` 在 Task 5 由 `InputIntent` 替代后清理；③`reset_to_new_life` 用 `*self=Self::new_ready()`，未重置 `radius_y` 以外未公开字段（new_ready 含全部）；④`FireRequest`/`PlaceBombRequest` 与 `PlayerTick` 公开接口是否需 `#[must_use]` 待复核；⑤Task 4 需为 `PlayerEvent` 新变体（Shot/BeamFired/MissileFired/BombPlaced）补武器测试。
- 独立复核：`v-wp22-player` 待派；verdict 后补记录并勾 Step 5。
