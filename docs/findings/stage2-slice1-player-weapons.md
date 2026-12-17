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
