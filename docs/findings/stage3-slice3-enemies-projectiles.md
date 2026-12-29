# 阶段 2 S3（敌人与投射物）T2 场景实测证据与缺口

日期：2026-12-19
范围：S3 Task9（S3 T2 场景与实测、旧路径回归、缺口登记）。S3 仍继续进行 Task10 出口收口；本文件不宣称阶段 2 整体出口达成。

## 摘要

S3 实现（EnemyPool/AI 家族/敌弹/Skree/Mellow/爆炸/碰撞/React/死亡/Pickup/Sim 相位/契约字段）已经落地并有单测和门禁覆盖。Task9 新增 4 条真实输入 T2 场景并在 FCEUX oracle 上定稿：

| 场景 | 路线/检查点 | 现代内核结果 | 结论 |
|---|---|---|---|
| `s3-enemy-activate-kill` | 开场锁后右行至 room19，regular beam 命中 Crawler 两次；检查点 `900,1200,1202,1203,1213,1232,1233,1260` | **pass (match)** | f1203 Hurt(health 1)、f1213 恢复 Active(health 1)、f1233 regular-beam SkipChunky 直接移除（status 0），无 `enemy_killed`；f1233 爆炸槽可见位匹配。 |
| `s3-enemy-death-drop` | 同上但第二枪落在 f1230；检查点 `900,1200,1203,1213,1230,1231,1240,1300` | **fail (diverge)**，首分歧状态字段 `enemy.slots` f1231 | oracle：f1231 槽1 `status=Pickup(5), type=0, anim_frame=129, data0d=96`（f1240=93、f1300=78），玩家 health=768、无 `player_damaged`；实现：f1231 槽1 `status=0, anim_frame=55(旧值)、anim_index=40(vs 39)、anim_delay=6(vs 0)、radius_x/radius_y=8(vs 4)`，其余字段/事件/health 一致。根因=RNG 相位（oracle 此时 `RandomNumber1=246`，低 3 位 6→`PickupTypeTable[6]=0x81=129`；实现相位多步进 30 次得到不同值，导弹配额门失败走 LDD5B 移除）。属验收范式下已挂账的时序/主循环等待拟合，不是 Pickup 逻辑/单测缺陷。 |
| `s3-enemy-touch-damage` | 沿用 `s2-s2-door` 输入进入 room24 碰撞 Crawler；检查点 `1200,1300,1400,1500,1600,1700,1718,1719,1750,1768,1769,1800,1900` | **fail (diverge)**，首分歧状态字段 `enemy.slots` f1400 | 事件/health 在检查点一致：f352 `player_damaged{0}`（初始化）、f1719 `{544}`、f1769 `{320}`；无 Pickup/奖励。f1400 起 `enemy.slots` 值不同（槽0 位置/`data05`/anim_index、槽2 状态/anim_frame/anim_index/anim_reset/`data05`、槽3 anim_delay 等），f1750 玩家 x 差 1、f1800 `player.action` standing vs running（f1900 一致）。分析：f1324 门装载窗冻结起始比实现早 1 tick，使 `enemy_frame_count` 奇偶翻转，进而改变 `data05` bit6 half-rate 与 1px gate 相位；属「载入窗逐帧冻结」已冻结投入的硬件时序偏差。 |
| `s3-skree-mellow` | 开场后右行至 room20 Skree；检查点 `1000,1005,1006,1040,1080,1086,1088,1089,1090,1100` | **pass (match)** | f1006 首次接触伤（health 768→544）、槽2 于 f818 Resting、f958 Active，f1080 爆体移除（2→0）并生成 4 发 Skree 弹 `die_delay=9`、f1086 弹命中（544→368）、f1088 `die_delay=1`、f1089/1090 `die_delay=0`；Mellow 池未触发（见缺口）。 |

**验收口径**：按 `docs/spec/acceptance-paradigm.md`（用户 2026-12 裁定），逐帧强一致（含载入窗 hard 拟合、A 卡周期调度）不再作为验收标准；验收以可通关无 bug 路线 + 人看录屏无异常为准（2026-12-26 更正：any% 6725M 与 100% TAS 均降级为内部对拍/机制验证输入，见用户 m11771 裁定与 `docs/bug-ledger.md`「验收禁用技巧索引」），L4 像素降为 smoke-only，sem 状态对拍为 Tier1 调试仪器。因此本文件把 death-drop / touch 的已知时序分歧显式登记为「已观测、已定位到冻结范围」的偏离，不用来宣称 4/4 pass，也不用修改阈值掩盖。

## 已修复的真实逻辑缺陷

1. **滚屏房间加载错误清除旧敌人槽**（`crates/game-rules-nes/src/sim.rs`、`crates/game-rules-nes/src/enemies/spawn.rs`）：原版 `DestroyEnemies` 只在游戏初始化与电梯/换区调用；滚屏 `LoadEnemy/GetEnemyData` 仅对新槽位检查 `IsSlotTaken(status!=0 && visible)` 并填充空槽。此前 `finish_room_load` 调 `load_room_records` 会先 `clear_for_room()`，导致 room9 槽4/5 Crawler 在进入 room20 时消失、room20 槽2 Skree 在进入 room19 时消失。现已拆为 `switch_area` 清槽重载与 `finish_room_load` 保留旧槽重载（`load_room_records_preserving_existing`），并执行 `DeleteOffscreenRoomSprites` 语义（`delete_offscreen_room_sprites`）。
2. **`enemy_frame_count` 使用非冻结 tick 域**（`sim.rs`）：原版 FrameCount 只在主循环迭代/敌人更新时递进；载房冻结窗不推进敌人 AI。此前直接使用 `tick_count`（含冻结 tick）造成奇偶相位错误。现用 `enemy_frame_count` 并用于所有 `EnemyFrameContext`。
3. **f352 `player_damaged{0}` 事件**（`sim.rs`）：原版 Game entering 首帧 player health 从 65535/0 过渡并产生 `PlayerDamaged{0}`；现代内核补发。
4. **SamusInit BUG 保真**（`sim.rs`，`docs/bug-ledger.md` BUG-095）：原版写 `PipeBugHoles.1.y = $FF`，按 D4 保留并在玩家创建处设置 `pipe_bug_holes[1].y = 255`。
5. **跨显示页碰撞选择布局**（`crates/game-rules-nes/src/enemies/movement.rs`）：`collision_point_ok(ctx,row,col,page)` 现在按槽 `name_table_page` 与当前页选择 `ctx.layout`/`ctx.other_layout`，修复页切换（f893 后 room20 页 1）时 Crawler 拐角探针读到错误页布局的问题；`EnemyFrameContext` 增 `active_layout_page`/`other_layout`，全部构造点更新；新增 `collision_selects_layout_by_slot_name_table_page` 单测。这是 room19/room20 真实逻辑修复。
6. **爆炸槽可见位**（`crates/game-rules-nes/src/enemies/explosions.rs`）：`UpdateEnemyExplosion` 尾部 `AnimDrawEnemy→DrawEnemy` 的 `data05` bit1 可见位现由 `visibility::is_object_visible` 计算并写 `sprite_control`（保留其他位）；新增 `visible_bit_tracks_is_object_visible_and_preserves_other_bits`。`s3-enemy-activate-kill` 由此由 fail 转 pass。
7. **契约支持表补齐**（`crates/game-shell/game-shell-pc/src/contract.rs`）：`OBSERVED_FIELDS` 扩为 32 项（新增 6 个 S3 字段）；Task8 修改 modern observer 时遗漏此表，导致现代场景运行前字段检查拒绝。

## 已知偏差与缺口（不得写成已覆盖）

### 已观测时序偏差

- **RNG 主循环等待相位（death-drop f1231）**：oracle 实测 `RandomNumber1`（RAM `0x002E`）全程未步进帧组为 f2–7、f9–13、f15、f17–19、f311–313、f352–361，以及 2 次载房窗（f818–819、f990–991）；f1231 值为 `246`（`&7=6` → `0x81=129`）。现代 `sim.rs` 在非冻结 tick 末尾无条件 `rng.step()`，到 f1231 多步进 30 次（含 title/enter wait 未建模）。原版 `prg7_engine.asm:33-55` 的 `RandomNumbers` 每次主循环迭代 5×(5,19)=+25,+95；仅完整主循环迭代才步进。修复需对 TitleFlow/Entering/IntroLock 的主循环等待语义建模，而不硬编码帧魔法数；按验收范式属冻结的硬件拟合/时序课题，Task9 不动结构、不宣称该场景 pass。
- **门装载窗 1 tick 起点差（touch f1324）**：oracle 关门到房载入的冻结窗起始在 f1324（f1324–1325 冻结），现代实现从 f1325 起冻结；导致 `enemy_frame_count` 奇偶翻转、Crawler half-rate/gate 相位偏移（f1400 起 slot 状态/`data05` 不同），并带来 f1750 玩家 x 差 1、f1800 动作差异；f1719/f1769 受伤事件与 health 值仍一致。此前把窗口最后一拍继续正常 tick 的尝试会使玩家坐标提前 1 帧并破坏 S2 门窗契约，已回退；根因涉及逐帧硬件等待模型，按验收范式冻结投入。

### 未覆盖场景/缺口

- `EnProjectile × Samus`（Dragon/Polyp 等不可达于 T1 any% 早期房）：无 T2 场景；单测覆盖敌弹 spawn/移动/碰撞链（Task4/6），但**不是 T2 覆盖**。
- `Mellow/Memu`：`s3-skree-mellow` 路线未触发 Mellow 池（槽全 0）；单测（Task4/6）有 Flap/AttackSamus/RNG/碰撞覆盖，T2 缺口未闭。
- `PipeBugHole`（kind7 房间对象）：4 条 S3 T2 路线均未经过；单测覆盖 CreatePipeBugHole/BUG-095 初始化，T2 缺口未闭。
- `Wave/Missile → Explode` 与 `enemy_killed`（非3→3）：可达路线没有 Wave/Missile 武器，regular-beam 走 SkipChunky 路径不产生 `enemy_killed`；由 Task4/6 单测与契约 detector 覆盖，T2 缺口未闭。
- `Tourian` 掉落配额/大能量/无限重试（BUG-094 有界守卫）、小Boss 路径：仅单测覆盖；无 T2 场景。
- `Rinka spawner`、Kraid/Ridley/MotherBrain 等 Boss 部件：`unported!` fail-loud 留 S5，不属 S3 完成面。
- 城/区滚动期间 `enemy_frame_count` 与 `tick_count` 的进一步对齐、`WorldState` 与 Scroll 页对应关系在 T1 any% 后续阶段仍需 Task10 出口复核。

## 旧路径回归证据

- `cargo test --workspace`：**1969 passed / 0 failed / 1 ignored**（Task9 结束读数；Baseline `rust_test_count=1969`，commit 说明含「确认无回退」）。
- `python3 gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0，rust-tests 1969/1969；TOLERATED 1 为既有 trace-diff 登记（`l3-samus-move3-oracle-determinism`））。
- 13 个既有 S1/S2 T2（`s1-title-start/walk/jump/shoot`、`s2-s1-actions/aim/beam/bombs/guard/missile`、`s2-s2-scroll/room-load/door`）：`--kernel modern --runs 3 --skip-oracle` 全部 pass(match)（日志 `/tmp/task9-t2-13.log`）。
- 旧 22 + 3 S2 oracle 流：重采后与 Task8 流 `/tmp/old-oracle-task8` 第 2 行起逐字节相同（25/25），仅 header `mapping_version` 一致为 `d31c9fea…`；`t1-any-6725m` oracle 事件计数不变（`game_mode_changed=5, area_changed=1, room_entered=47, player_shot=42, sfx_triggered=238, player_died=2, player_jumped=1`）。
- 契约测试：`pytest tools/tests/test_contract_*.py -q` **127 passed**；`python3 tools/contract/run.py check` 32 字段、15 事件、29 场景、0 容差。
- 门禁 `python3 gates/cli.py l4`/`gates/cli.py all` 属于收口阶段读数（Task10 汇总），Task9 未以 L4 像素作为验收；`l4` 为 smoke-only 口径。

## 证据指针

- 规格：`docs/spec/stage3-slice3-enemies-projectiles.md` §4–§6；验收范式：`docs/spec/acceptance-paradigm.md`。
- asm：`refs/m1disasm/SRC/prg7_engine.asm:33-55`（RandomNumbers）、`:10690-11283`（UpdateEnemy/Frozen/Hurt/Pickup/React/Explode/CompleteDeath）、`:10060-10680`（CollisionDetection 与各反应）、`:1983-1991`（SamusInit BUG-095）；旧 core `crates/game-core/src/enemy/*`、`weapon/projectile.rs` 仅作线索，不作为实现依赖。
- 场景输入与检查点：`data/contract/scenarios.json`、`cases/s3-*.txt`；oracle/impl 流位于 `analysis/contract/<scenario>/`（可再生，不入库）。
- 源码：`crates/game-rules-nes/src/sim.rs`、`crates/game-rules-nes/src/enemies/{spawn,common,movement,explosions,ai}.rs`、`crates/game-rules-nes/src/collision.rs`、`crates/game-shell/game-shell-pc/src/contract.rs`、`docs/bug-ledger.md`。

## 复跑命令

```bash
cargo test --workspace
python3 gates/cli.py check
python3 -m pytest tools/tests/test_contract_*.py -q
python3 tools/contract/run.py check
for s in s3-enemy-activate-kill s3-enemy-death-drop s3-enemy-touch-damage s3-skree-mellow; do
  python3 tools/contract/run.py run "$s" --kernel modern --runs 3 --skip-oracle
done
```

## S3 出口复核（Task10 草稿，待 `v-stage3-exit` 复核）

### 提交汇总（Task1–Task9）

- Task1 `0f060512`/`e5a70809`：domain 敌人状态与五区 AI 路由。
- Task2 `2d1e82f0`/`fd524d00`/`d871f0c9`：房间敌人记录、EnemyPool 七态公共框架与移动/动画/可见性。
- Task3 `86d235dd`/`035bc94c`：AI 家族 A（Sidehopper/Waver/Ripper/Skree/Crawler/Rio/PipeBug/Squeept）。
- Task4 `96947de8`/`d695a9c4`/`8f4da9ed`：敌弹、Skree 弹、Mellow、爆炸池、PipeBugHole、几何与 Player 受击接口。
- Task5 `9eaa97f0`/`9501d19b`/`50fc085e`/`796ea94a`：AI 家族 B、语义命名整改与模块拆分。
- Task6 `48340f9d`/`48684616`：碰撞检测、帧首快照延迟结算、门碰撞、React/Explode/CompleteDeath/Pickup、BUG-094。
- Task7 `658b7909`/`96cb9273`/`17b3abd7`：Sim 相位编排、RNG/事件/房间加载、门命中相位修复。
- Task8 `a8684482`：契约 6 个 S3 派生字段（32 字段/15 事件）、schema/adapter addresses、modern 支持。
- Task9 `d8f4c227`：4 条 S3 T2 场景、逻辑修复（页选 layout/爆炸可见位/保留旧槽等）、findings 与 BUG-095；`20a04ce2` 计划收口。
- 各 Task 复核记录见本文件与计划任务备注；Task6/7 多轮 needs_revision 后 pass，Task9 `v-stage3-task9` pass。

### 出口读数

- `cargo test --workspace --locked`：1969 passed / 0 failed / 1 ignored（基线 `rust_test_count=1969`）。
- `python3 gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0；TOLERATED 为既有 lama-samus-move3 trace-diff 登记）。
- `python3 gates/cli.py l4`：PASS（FCEUX 判定腿 172 格：match 21 / diff 151 / blocked 0；按新验收范式为 smoke-only，不作像素验收）。
- `python3 gates/cli.py all`：EXIT=1，SELFTEST 172/173；唯一 FAIL 为既有 T1⑥（`0xCB96` 新记账 addr ×14 案账外 + `0xCBAC` 触达计数陈旧），与阶段 1/S2 登记一致、非本次引入（日志 `/tmp/task10-gates-all.log`）。
- `python3 -m pytest tools/tests/test_contract_*.py -q`：127 passed。
- `python3 tools/contract/run.py check`：32 字段、15 事件、29 场景、0 容差，mapping_version `d31c9fe…`。
- 13 个既有 S1/S2 T2（`--kernel modern --runs 3 --skip-oracle`）全部 pass(match)；旧 25 场景 oracle body 与 Task8 备份逐字节一致；旧 22 房间 body 22/22 不回归。
- S3 T2：`s3-enemy-activate-kill`、`s3-skree-mellow` pass(match)；`s3-enemy-death-drop`（RNG 主循环等待相位）与 `s3-enemy-touch-damage`（门装载窗 1 tick 起点）为已登记时序偏差（按 `docs/spec/acceptance-paradigm.md` 不追逐帧硬件拟合；不宣称 4/4 pass）。四场景 `--runs 3` 已运行，3 次运行 sha 唯一性由 `run.py` 校验。
- `crates/game-rules-nes`/`crates/game-data` 等新内核 crate 不依赖 `game-core`（`grep` 核验）；新内核无 `std::env` 测试钩子（no-env-hooks PASS）；Boss 家族（Kraid/Ridley 及部件）路由返回 `EnemyRunError::Unsupported` fail-loud，非 Boss 表项全部有 AI 实现或显式 Null/Rts/Remove 语义；T2 缺口全部登记于本文件「已知偏差与缺口」。

### 出口限制

- 独立出口复核 `v-stage3-exit`（只读证伪，抽检）verdict=**pass**，无阻断；非阻断文档更正（Skree 状态转移措辞、death-drop 字段差异补充、touch 差异补充、TOLERATED 条目名笔误、spec 状态/§1.2 口径）已并入收口提交。

- 阶段 2 整体出口未达成：S4（掉落接触/拾取/进度）、S5（Boss/结局/密码/死亡重生/模式切换）、S6（音频）仍未完成，T1 any% 尚未走到结局；旧 `game-core` 敌人实现仅冻结、不作为新内核依赖，实际删除留待阶段 4 统一退役。
- 已知时序偏差（death-drop RNG、touch 载房窗）按新验收范式的通关 TAS 调轴策略处置，不阻断 S3 出口，但已明确记录、不得宣称 T2 全绿。
