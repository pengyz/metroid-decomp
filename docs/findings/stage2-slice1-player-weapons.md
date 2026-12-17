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
