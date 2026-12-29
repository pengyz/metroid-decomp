# 现代化等价重写开发规划（阶段 0–4）

> 状态：阶段 0、阶段 1 已完成并退出（2026-12-17；阶段 1 读数见 §4.1 与 `docs/findings/stage1-vertical-slice.md`）；阶段 2 **切片 S1（玩家与武器）已完成并通过出口独立复核**（2026-12-18，`v-stage2-s1-exit` verdict=pass）；**切片 S2（世界与呈现）实施完成（Tasks 1–8 已合并 master；3 新场景 + S1 10 场景 modern T2 全绿）并通过切片出口独立复核（`v-stage2-s2-exit`，2026-12-19，verdict=pass）**（读数和复核见 §5.1 与 `docs/findings/stage2-slice2-world-presentation.md` §8/§9）；切片 S3（敌人与投射物）与 S4（道具与进度）已完成并通过出口复核（`v-stage3-exit`/`v-stage4-exit` pass）；S5（流程与叙事）完成并通过出口复核（Tasks 1–9 已合并 master；`v-stage5-exit` pass（2026-12-21，无阻断））；S6（音频）完成并通过出口复核（Tasks 1–9 已合并 master；`v-stage6-exit` pass（2026-12-21，无阻断））。阶段 2 整体出口按 D8 已于 2026-12-29 达成（Task 7b `v-shell-exit` PASS；人看录像=部分观看待确认；Task 8 旧核心退役已执行，`28e2cdf1`+`6847cd3d`）。
> 上位：[现代化等价重写宪章](modern-rewrite-charter.md)（价值定义、表现层等价口径、阶段顺序与架构目标）。
> 阶段 0 子规格：[表现层契约测试台规格](../spec/presentation-contract.md)。
> 粒度：本规划到「阶段 → 切片 → 工作包」级；每个工作包开工前按其上位规格细化实施步骤与验收，不在此重复文件级任务拆解。

## 1. 现状基线（2026-12-16）

| 项 | 现状 |
|---|---|
| 产品实现 | 旧 `legacy-core` 约 67,334 行，`memmap` 9,128 行；`read_ram/write_ram/read_wram/write_wram` 粗计 3,394 处 / 73 文件（非测试路径口径；全量 3,838 处 / 77 文件；`grep -rnoE '\b(read_ram\|write_ram\|read_wram\|write_wram)\b' crates/legacy-core/src --include='*.rs'` 按路径含 `tests` 排除，未剥离文件内测试模块） |
| 测试 | workspace 1,553 个测试；契约测试台尚不存在 |
| crate | `legacy-core`、`game-data`、`game-oracle`、`game-platform`、`game-tools`、`game-leaf`、`game-domain`、`game-render-nes`、`game-shell/game-shell-pc`、`pack-tool` |
| 门禁 | `gates/cli.py status`：PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1（含旧字节面门禁与 10 s 预算告警） |
| 对拍素材 | any% 可用：`movies/eien86-6725M.inputlog`（28,690 帧）；100% `movies/lordtom-metroid-100p.fm2` 可回放（FCEUX 原生实测到结局；核心测试物料已入库，见 `movies/README.md`）；`movies/metroid-anyp-3666.inputlog` 旧截断不可用 |
| 旧架构路线 | `entity-owned-memory-plan.md`、`ram-layer-retirement-plan.md`、`module-refactor-timing.md` 停止推进，旧核心冻结于 `f922c960`；在途批次不开新工，代码与测试账在阶段 0 退役账本中登记 |

## 2. 阶段总览

```mermaid
flowchart TB
  S0["阶段 0 · 表现层契约测试台（先做）<br/>旧实现为被测侧"]
  S1["阶段 1 · 等价重写内核第一竖切<br/>新架构内核：开机/标题/开始 → 第一房间 移动/跳跃/射击"]
  S2["阶段 2 · 等价覆盖 S1–S6<br/>新内核逐切片等价替代旧核心"]
  G2{{"阶段 2 出口 = 「先用测试手段对齐表现层」达成<br/>功能用例覆盖主要玩法 + 人看录像（100% TAS 仅内部对拍，见 2026-12-26/28 更正）+ 默认 game-pc"}}
  S3["阶段 3 · 玩家可感知的现代化改造"]
  S4["阶段 4 · 旧架构退役与门禁切换"]
  S0 --> S1 --> S2 --> G2 --> S3 --> S4
```

硬顺序（宪章 §4）：阶段 0 先立契约与基线；阶段 1–2 用新架构完成等价重写、对齐表现层；阶段 3 才做现代化改造；阶段 4 清旧架构。

每个工作包完成判据（横切，全部阶段适用）：按对应规格完成实现与测试 → 门禁 check 无新增失败/无静默跳过 → 独立对抗复核（verifier 角色，不得为实施方）verdict=pass → 提交。切片/阶段出口另做出口复核。

## 3. 阶段 0：表现层契约测试台

子规格：`docs/spec/presentation-contract.md`（工作包按该规格 §8 交付物拆分）。

| 工作包 | 内容 | 出口判据 |
|---|---|---|
| WP0.1 契约清单 v1 | `data/contract/observation_map.json`（字段/事件目录与 oracle 映射，逐条 verified 证据锚；字段 id 按 `<域>.<名字>` 且域段属 `player|flow|world|enemy|item|audio|system`）、`scenarios.json`（按 §5.2 类别覆盖或登记缺口；`oracle_alignment`（仅 `scenario_case`，预热帧）逐场景登记，`movie_slice` 须缺省/0，elevator 族在相位对齐前不入 T2）、`tolerances.json`（默认空；有则每条含理由+证据，且引用场景的 `checkpoints` 含 `end_frame`） | `run.py check` PASS（含 `mapping_version` 计算比对；含 T1 `player.`/`flow.` 前缀字段机械校验）；清单经独立复核 |
| WP0.2 观测流与比较器核心 | `tools/contract/{run,schema,compare,report}.py`：`run.py` 完整 CLI（check/list/capture-oracle/capture-impl/compare/run/selftest，退出码 0/1/2）；schema v1 校验、事件轴/检查点比较、`lag_window` 可执行规则（§5.3，含窗口后检查点全等与逐类一对一匹配）、四类结果与分类、`not_covered`/`error` 边界；`selftest` 合成用例 | `run.py selftest` PASS；覆盖 §5.3 七条测试向量与错误/未覆盖/退出码 |
| WP0.3 oracle 适配器与采集扩展 | `tools/contract/oracle_adapter.py` + 采集驱动（扩展 `fceux_capture.py`/`fceux_oracle.py` 或新增 `tools/contract/oracle_driver.py`）：按映射地址全集采集（不依赖 case `watch`；支持 `watch_range` 与全 RAM dump）、`scenario_case`/`movie_slice` 帧号重编号、预热相位 `oracle_alignment` 落 header（仅 `scenario_case`）、场景帧轴事件（输入采样/fixture/hold/截图）随 `pre_roll_frames` 整体平移（预热帧不执行 case 事件）、ROM sha 校验、原始采集留 `analysis/contract/<id>/raw/`、连续 3 次流 sha 一致；逐案实测 `case-password-justin`/`case-mechanism-input-conflict`/`case-elev-norf-room-load`/`case-elev-norfair-transition` 的非负 `pre_roll_frames` 能否复现启动相位（不能则提规格修订并报 lead/用户，不得沿用 `--shift` 或静默改相位）；`movie_slice` 用源帧 1 起前缀回放，残留固定偏移登记缺口并走规格修订；T1 any% 的 oracle 输入路径（inputlog→fm2 或 Lua 注入）实测交付 | 映射中不在 watch 列表的字段可产出；非零 `pre_roll_frames` 有证据且两侧本地帧语义一致（`movie_slice` 恒缺省/0）；四案相位实测结论入基线报告/缺口清单（elevator 对齐成立须连续 3 次可复现，未对齐按规格 §5.2 登记缺口）；`pre-roll` 下 fixture/hold 对齐已验证；any% oracle 路径可走或按 §5.2 报告请用户裁定；采集失败退出码 2 |
| WP0.4 实现侧观测导出 | `game-shell-pc` 显式启动参数 `--contract-observe <scenario-id>` / `--contract-out <path>`（`--contract-build <label>` 省略记 `unknown`，验收运行由 runner 传 HEAD；`--contract-mapping-version <sha256>` 由 runner 按规格 §4.2 计算传入并写入 header，实现不读取映射表），边界适配层产出同 schema；支持 `movie_slice`/T1 any% `.inputlog` 输入回放（shell 直接读 inputlog 或 runner 用 `tools/movie_ref/movie_sched.py --format sched` 转 `.sched`；记录原 inputlog sha256 与转换产物 sha256，逐帧保真）；缺省行为不变；无 env 开关；边界适配层若读写旧核心状态，其命中按宪章 §3.4 记入 legacy baseline 并只减不增 | 至少一个基线场景连续 3 次流 sha 一致；`movie_slice`/any% 输入回放实测通过（含前缀回放）；缺省路径回归（旧测试与门禁）通过 |
| WP0.5 基线报告与覆盖缺口 | `docs/findings/presentation-contract-baseline.md`：逐场景状态、首分歧分类、not_covered/缺口（含 100% fm2 自检缺口、elevator 相位对齐）、T1 自动判据读数（`ending_reached`/事件类计数/`end_frame` 状态）、复现命令、构建/oracle 版本；如实反映现状，不把缺口写成通过 | 报告落库并经复核 |
| WP0.6 旧架构退役账本 | `docs/design/legacy-retirement-ledger.md`：S1–S6 切片↔旧模块/函数映射、退役单元（可独立删除 vs 阶段 4 整体退役，含 `game-leaf` 及其被依赖边）、1,553 个既有测试的去向分类（语义迁移 / 随旧核心删除）、旧核心冻结 `f922c960` 与共享依赖兼容约定 | 账本落库并经复核 |
| WP0.7 阶段 0 出口复核 | 独立 verifier 对 WP0.1–WP0.6 交付物与规格 §8.2 九条（全部）验收判据逐条复核 | verdict=pass；记录阶段出口证据 |

阶段 0 退出后才允许开工阶段 1；契约测试台暂不注册阻断门禁。

## 4. 阶段 1：等价重写内核第一竖切

目标：以最小竖切证明「新架构内核 + 契约测试台」闭环：开机/标题/开始 → 第一房间玩家移动/跳跃/射击，中性场景 → 保真呈现后端。旧核心保持冻结，不被删除。

| 工作包 | 内容 | 出口判据 |
|---|---|---|
| WP1.1 新内核骨架与边界门禁 | 新建 `game-core`、`game-render`（名称/划分在阶段 1 规格中定稿）及领域模型起点；同批单独 gate commit 更新 `dependency-direction`（`DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`、`_cargo_manifest_edges` 子表解析），把 `crates/game-domain/src/world.rs` 的 `0xFFFF` 改 `u16::MAX`，登记 `data/status/architecture_boundary_legacy_baseline.json`（2026-12-16 快照，逐条命中指纹）；新增 `gates/architecture_boundary.py` 并登记（扫描面/禁用词/地址区间/白名单按宪章 §3.4） | 门禁 check 通过；新 crate 零命中与白名单记录；基线快照与门禁单独 commit；独立复核 |
| WP1.2 开机/标题/开始流程竖切 | 语义模式流、事件（`game_mode_changed` 等）、中性场景、保真呈现后端 | 对应契约场景 T2 全绿；独立复核 |
| WP1.3 第一房间玩家动作竖切 | 移动/跳跃/射击的语义实现（亚像素与物理规则按已取证 spec），碰撞/动作寄存器等价语义，事件（`player_jumped`/`player_shot` 等） | 对应契约场景 T2 全绿；独立复核 |
| WP1.4 保真呈现后端接入 | 中性场景 → 保真光栅化输出；检查点截图诊断与既有 L4 smoke 口径 | 画面检查点与 L4 smoke 不回退；独立复核 |
| WP1.5 竖切收口 | 阶段 1 场景集 T2 全绿；`architecture-boundary` 与 `dependency-direction` 通过；更新退役账本与规划进度 | 独立 verifier 出口复核 pass |

### 4.1 阶段 1 实施进度（2026-12-17）

| 工作包 | 状态 | 任务 / 提交 | 独立复核 verdict |
|---|---|---|---|
| WP1.1 新内核骨架与边界门禁 | 完成 | Task 1 `574148e7`（architecture-boundary 门禁 + dependency-direction 更新）、Task 2 `607c3d05`（领域/呈现值对象与 `game-core` 骨架） | `v-wp1-gate` pass、`v-wp11` pass |
| WP1.2 开机/标题/开始流程竖切 | 完成 | Task 4 `e83f1e7c`（TitleFlow）、Task 7 `6a6ecc25`（`--kernel modern` 接入）、Task 8 `1a1a57a7`（s1 契约 T2 全绿） | `v-wp12-flow2` pass（首轮 fail 修复后复审）、`v-wp12-modern` pass、`v-wp12-s1` pass |
| WP1.3 第一房间玩家动作竖切 | 完成 | Task 3 `731cebc2`（RoomLayout 内容加载）、Task 5 `31c368c2`（Player 物理/事件）、Task 6 `1a8ef01b`（Sim 组合）、Task 8 `1a1a57a7` | `v-wp13-content` pass（首轮 fail 修复后复审）、`v-wp13-player` pass（首轮 fail 修复后复审）、`v-wp12-sim` pass、`v-wp12-s1` pass |
| WP1.4 保真呈现后端接入 | 完成 | Task 9 `117507a9`（`NesRenderer`/present、checkpoints 截图诊断）、收口 `2b73e6b2` | `v-wp14` pass |
| WP1.5 竖切收口 | 完成（出口复核见 findings） | Task 10（退役账本/规划/规格/finding 更新与出口门禁读数） | `v-stage1-exit` 见 `docs/findings/stage1-vertical-slice.md` 末节 |

- 出口读数：4 个 `s1-*` 场景 `run.py run <id> --kernel modern --runs 3` 全 `pass (match)`；`cargo test --workspace` 1622 passed/1 ignored；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`gates/cli.py l4` PASS 172 格（match 21 / diff 151 / blocked 0）；`gates/cli.py all` 退出码 1（唯一失败为既有 selftest `T1⑥` sidecar；既有 TOLERATED `trace-diff`/`l3-samus-move3` 保留）；architecture-boundary strict=0/legacy=2058/baseline=684/allowlist=0、dependency-direction violations=0。
- 缺省 `--kernel legacy` 不回归：11 个既有 T2 场景以 `--build 0bc53ecb` 复跑 status/首分歧及 oracle/impl 流 sha256 与阶段 0 基线报告逐项一致。
- 详细证据、截图 sha 与复核记录见 `docs/findings/stage1-vertical-slice.md`；未替代范围见 `docs/design/legacy-retirement-ledger.md` §9.2。阶段 1 未切换默认路径（缺省仍 `--kernel legacy`）。

第一竖切以测试台路径/显式启动参数运行，不改变用户默认路径；阶段 2 出口再切换默认路径。

## 5. 阶段 2：等价覆盖（切片 S1–S6）

本规划 S1–S6 是对宪章阶段 2 五个切片（玩家动作与战斗 / 世界与转场 / 敌人与投射物 / 流程与叙事 / 音频）的细化与映射：S1 对应玩家动作与战斗中的动作/物理/武器部分，S2 对应世界与转场，S3 对应敌人与投射物，S4 对应玩家动作与战斗中的道具与进度部分，S5 对应流程与叙事的其余部分，S6 对应音频。切片编号以本表为准。

每个切片：补规格与证据 → 新内核实现全部语义 → 扩展契约场景（T2）→ T1 可走到该切片 → 更新退役账本并删除已可独立退役的旧实现 → 工作包复核 + 切片出口复核。切片内部按工作包细分（阶段 2 计划另行展开），不得跨切片免费搭车。

| 切片 | 范围 | 出口判据 |
|---|---|---|
| S1 玩家与武器 | 玩家全部动作/物理/受击/能量/死亡与重生；beam/导弹/炸弹等武器与投射物；输入意图到模拟 | S1 全部契约场景 T2 全绿；旧玩家/武器实现从新路径退役 |
| S2 世界与呈现 | 房间、滚屏、相机、HUD、门、电梯、区域切换与转场 | S2 全部契约场景 T2 全绿；旧世界/呈现路径退役 |
| S3 敌人与投射物 | 敌人行为/AI/生成器/敌弹/碰撞；已登记敌人全量 | S3 全部契约场景 T2 全绿 |
| S4 道具与进度 | 掉落、拾取、能力道具、进度与门禁条件 | S4 全部契约场景 T2 全绿 |
| S5 流程完备 | Boss、结局、密码、死亡/重生流程、模式切换全路径 | S5 全部契约场景 T2 全绿 |
| S6 音频 | 声音事件层（音乐/音效触发语义）+ 保真音频后端（APU 语义） | 音频事件级 T2 全绿；人听确认；`BUG-090` 按新验收重估 |

阶段 2 出口（硬门；按用户 m52972/m53212/m53637 授权修订：出口通关基准改为 **100% TAS**，any% 6725M 保留为非通关 fixture）：

1. 35 个 T2 场景全部通过且无 `not_covered` 隐藏项；总场景清单 36 = 35 T2 + 1 T1（any% 非通关 fixture，不计出口）；覆盖缺口逐条登记并有处置；
2. T1：**Lord Tom 100% TAS**（`movies/lordtom-metroid-100p.inputlog`，FCEUX 原生 -playmovie：AtEnding f120784 / EndingType 5 f121988 / IsCredits f122565 / rc=0 f122700；inputlog 120540 帧，之后补零输入到 f122700）经新内核到结局并与 FCEUX 原生 oracle 的事件计数/ending/end_frame 对照通过；用户看完整录屏确认无异常；输入必须保留 P1+P2（含 GoPassword 的 P2 A+UP）与 f1 soft reset 语义；任一未通过不得进入退役；
3. 100% 素材 fm2 自检：`movie_check`/`movie_sched` 覆盖 P1+P2+cmd 且整片 120540 帧自检通过（【2026-12-21】P1 零容差自检已过，Task7 扩 P2+cmd）；素材入库见 `movies/README.md`；
4. 产品默认入口切到 `game-pc`（`default-members` 指向 `crates/game-pc`；旧 `game-oracle` legacy 仍显式可选作回退面；阶段4删除旧核心）；旧核心不再参与默认运行；
5. 独立对抗复核 pass（阶段 2 出口 `v-shell-exit`；在 Task7b 默认切换后、Task8 删除前完成）；
6. `docs/design/legacy-retirement-ledger.md` 更新：S1–S6 旧实现对应项标为「仅交叉参考」；共享且无法在切片内独立删除的旧结构按宪章 §4 留给阶段 4。

> 【2026-12-22 更正】原第2条以 any% `movies/eien86-6725M.inputlog` 为出口通关判据；实测 FCEUX 2.2.3 用该 inputlog 到 28690 帧也未到结局（gm0/tr26/area0，无 ending_reached），且现代侧既有 f18 `game_mode_changed` 分歧。经用户 m52972/m53212/m53637 授权，出口改为 100% Lord Tom TAS 到结局+用户看录屏，any% 仅作非通关 fixture；历史表述保留。

> 【2026-12-26 更正：用户 m11771 裁定 A】引擎按 D4 保真；阶段 2 出口的通关/演示验收改走**无 bug 路线**，不得使用 `docs/bug-ledger.md`「验收禁用技巧索引」glitch（卡门/穿墙/离屏冻结/空中弹跳/2P A+UP 重置等）。100% Lord Tom TAS 与 any% 均降级为内部对拍/机制验证输入，不再作出口硬门；验收输入另建无 bug 路线。下条第 2 项「Lord Tom 100% TAS 经新内核到结局」据此改为内部对拍目标。

> 【2026-12-28 更正：用户 m31185】阶段 2 出口判据更新为「功能用例覆盖主要玩法 + 人看录像」，完整通关 TAS 不再作为验收硬门；≤1 帧相位显式放宽见 `presentation-contract` §7.1。

> 【2026-12-29 更正】按 D8 与用户本轮裁定（m33845）：残留真差 known-gap 7/8/11/12/13/20 登记为 known-gap、退役后继续修，不阻塞退役；13 条录像只看过部分、不登记「人看录像通过」，验收记录保留待确认。Task 7 的 100% TAS 对拍为内部对拍、不作为退役硬前置；Task 7b 以 D8 功能验收 + `v-shell-exit` pass 为准。

共享且无法在切片内独立删除的旧结构，按宪章 §4 留到阶段 4 一次删除。

### 5.1 阶段 2 实施进度（2026-12-18）

| 切片 | 状态 | 规格 / 计划 | 复核 verdict / 提交 | 备注 |
|---|---|---|---|---|
| S1 玩家与武器 | **完成并通过出口复核**（T2 全绿；`v-stage2-s1-exit` pass） | 规格 `docs/spec/stage2-slice1-player-weapons.md`（`v-spec2-s1` pass）；计划 `docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md` | Task 1–7 全部独立 verifier pass 并合并 master；收口草稿 `8bd67c8b` + 收口提交；Task 8 出口复核 `v-stage2-s1-exit` **pass**（见 `docs/findings/stage2-slice1-player-weapons.md` §8/§9） | 6 个新 `s2-s1-*` 与 4 个 `s1-*` 场景 `run --kernel modern --runs 3` 全 pass/match；旧 16 场景重采 body 不变；T1 any% 重采 `player_shot=42` 不变；legacy 11 场景基线不变；`gates/cli.py l4` PASS 172（match 21/diff 151/blocked 0）；`all` RC=1 唯一既有 SELFTEST T1⑥；`check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`cargo test --workspace --locked` 1697 passed/1 ignored |
| S2 世界与呈现 | **完成并通过出口复核**（3 新场景 + S1 10 场景 T2 全绿；`v-stage2-s2-exit` pass（2026-12-19，无阻断）） | 规格 `docs/spec/stage2-slice2-world-presentation.md`（`v-spec2-s2` pass；含用户裁决的 `world.scroll_y` 缺口更正）；计划 `docs/superpowers/plans/2026-12-18-stage2-slice2-world-presentation.md` | Tasks 1–7 独立 verifier pass 并合并 master（Task 5/6 修复后 pass、Task 7 `v-wp211-contract-2` pass）；Task 8 出口复核 `v-stage2-s2-exit` pass（2026-12-19，无阻断；见 `docs/findings/stage2-slice2-world-presentation.md` §9） | 7 个契约新字段（26 字段/15 事件/25 场景）；旧 22 oracle 重采 body 同；legacy 11 基线一致；T1 28,690 帧事件计数一致（未到结局）；`check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`l4` PASS 172；`all` RC=1 唯一既有 T1⑥；`workspace` 1800 passed/1 ignored；`world.scroll_y` 覆盖缺口按用户裁决登记；G-S2-1/G-S2-2 未建/不覆盖 |
| S3 敌人与投射物 | **完成并通过出口复核**（4 条 S3 T2：2 pass + 2 既有已知时序偏差；`v-stage3-exit` pass（2026-12-19，无阻断）） | 规格 `docs/spec/stage3-slice3-enemies-projectiles.md`（`v-spec3-s3` pass）；计划 `docs/superpowers/plans/2026-12-19-stage3-slice3-enemies-projectiles.md` | Tasks 1–10 独立 verifier pass 并合并 master；Task 10 出口复核 `v-stage3-exit` pass（见 `docs/findings/stage3-slice3-enemies-projectiles.md`） | 契约 32 字段/15 事件/29 场景；13 个 S1/S2 T2 全 pass；`s3-enemy-activate-kill`/`s3-skree-mellow` pass，`s3-enemy-death-drop`（f1231 RNG 相位）/`s3-enemy-touch-damage`（f1400 门装载窗 1 tick）登记为已知时序偏差；`workspace` 1969/0/1；`pytest` 127；`gates check` 26/0/3/1；`l4` PASS 172；`all` EXIT=1 唯一既有 T1⑥ |
| S4 道具与进度 | **完成并通过出口复核**（Tasks 1–9 已合并 master；Task10 收口提交已合并；`v-stage4-exit` pass（2026-12-20，无阻断）） | 规格 `docs/spec/stage4-slice4-items-progress.md`（`v-spec4-s4` pass）；计划 `docs/superpowers/plans/2026-12-19-stage4-slice4-items-progress.md` | Tasks 1–8 独立 verifier pass 并合并 master（`v-stage4-task1`…`v-stage4-task8`；跨页查撞修复并入 Task8）；Task9 findings/缺口收口（`v-stage4-task9` pass，见 `docs/findings/stage4-slice4-items-progress.md` §7）；Task10 出口复核 `v-stage4-exit` **pass**（见 findings §8） | 新增 2 条自然 T2：`s4-item-pickup`、`s4-drop-pickup` pass(match)；`s4-red-door` 登记 T2 缺口（无自然输入，不用 provisions/不伪造）；契约 35 字段/15 事件/31 场景（`mapping_version=c966da26…`）；`workspace` 2020/0/1；`pytest` 128；旧 29 oracle body 29/29；旧17 modern 15 pass + 2 既有 S3 时序偏差；`gates check` 26/0/3/1；`l4` PASS 172；`all` EXIT=1 唯一既有 T1⑥；拾取后 WaitTimer 240 帧冻结归 S5 |
| S5 流程与叙事（流程完备） | **完成并通过出口复核**（Tasks 1–9 已合并 master；`v-stage5-exit` pass（2026-12-21，无阻断）；阶段 2 整体出口仍未达成） | 规格 `docs/spec/stage5-slice5-flow-narrative.md`（`v-spec5-s5` pass）；计划 `docs/superpowers/plans/2026-12-20-stage5-slice5-flow-narrative.md` | Tasks 1–9 独立 verifier pass 并合并 master（Task1 `bfafb627`、Task2 `3e8e58ef`、Task3 `d9a33044`、Task4 `362b4677`、Task5 `06a58aa8`、Task6 `13442e60`、Task7 `8fa1c978`、Task8 `0de63ead`、Task9 `b6c8eabe`）；Task9 findings/ledger §14/开发计划/计划收口（`v-stage5-task9` pass）；Task10 出口复核 `v-stage5-exit` **pass**（无阻断，findings §8） | 新增 3 个自然 T2：`s5-title-flow`/`s5-password-flow`/`s5-gameover-password` pass(match，3 runs，无 provisions)；契约 40 字段/15 事件/34 场景（mapping `16185985…`）；全34场景回归 20 pass、2 既有 S3 偏差、11 legacy-only、T1 capture_fail（S6 `sfx_triggered`）；`password-justin` 仍因 `room_entered` 瞬态 fail(diverge) 登记 legacy 偏差；Boss/Tourian/Ending 全流程自然 T2 登记缺口；`workspace` 2112/0/1；`pytest` 130；`gates check` 26/0/3/1；`l4` PASS 172；`all` EXIT=1 唯一既有 T1⑥；阶段 2 整体出口未达成（S6 音频、T1 到结局+用户看录屏、100% 整片回放、默认路径切换） |
| S6 音频（声音事件层 + APU 后端） | **完成并通过出口复核（Tasks 1–9 已合并 master；Task10 S6 出口复核 `v-stage6-exit` pass（2026-12-21，无阻断）；阶段 2 整体出口仍未达成）** | 规格 `docs/spec/stage6-slice6-audio.md`（`v-spec6-s6` pass）；计划 `docs/superpowers/plans/2026-12-21-stage6-slice6-audio.md` | Tasks 1–8 独立 verifier pass 并合并 master（`fcb077ab`、`957ffd63`、`c8f2d182`、`11c0a173`、`c0915efc`、`8388b849`、`885e125c`、`ff463458`）；Task8 用户试听确认音效/音乐可听、无明显卡顿或爆音；Task9 `v-stage6-task9` pass（`29c4476b`）；Task10 `v-stage6-exit` pass（2026-12-21，无阻断，findings §8.5） | 新增自然 T2 `s6-sfx-flow`/`s6-bgm-flow` pass；契约 40 字段/15 事件/36 场景（mapping `16185985…`）；T1 modern `sfx_triggered` 374（oracle 238），既有 f18 `game_mode_changed` 分歧且未到结局；`workspace` 2200/0/1；`pytest` 契约 28；`gates check` 26/0/3/1；`l4` PASS 172；`all` 169/173 既有环境项；BUG-090 关闭（历史保留）；阶段 2 整体出口仍待 T1 到结局+用户看录屏、100% 整片回放、默认路径切换与出口复核 |
- S1 范围限规格 §1.1：玩家动作/物理/受击/无敌/死亡与重生初始化、beam/导弹/炸弹与 3 槽投射物、输入意图；**未包括**敌人实现/伤害触发源（S3）、门/电梯/滚动（S2）、道具与进度（S4）、密码/Boss/结局流程（S5）、音频（S6），且在 S1 契约场景中躲避/规避起始房敌人接触（spec §5.4 与更正）；T1 any% 目前只验证重采语义/事件计数不变，未声称整片走到结局（阶段 2 整体出口硬门仍待 S2–S6 达成）。旧玩家/武器实现现仅冻结作交叉参考与 legacy 缺省路径回归网（`docs/design/legacy-retirement-ledger.md` §4/§10），阶段 4 统一删除。
- 阶段 2 出口按 D8 **已达成**（2026-12-29）：默认入口已切 `game-pc`（`fd2e6187`），阶段 2 出口 `v-shell-exit` 独立复核 PASS（功能用例覆盖主要玩法 + 人看录像=部分观看待确认；残留 known-gap 7/8/11/12/13/20 登记不阻塞）；Task 8 旧核心退役已执行（`28e2cdf1` 门禁/基线 + `6847cd3d` 删除提交；`rust_test_count` floor 917）；不再要求无 bug 路线通关到结局（2026-12-28 用户 m31185；见 2026-12-26 更正）；100% TAS 仅内部对拍；100% fm2 P1+P2+cmd 自检保留；any% 6725M 保留非通关 fixture。【2026-12-29 更正】

### 5.2 外壳分层与入口接线进度（2026-12-22）

按 `docs/design/shell-layering-reintegration.md` 与 `docs/superpowers/plans/2026-12-22-shell-layering-reintegration.md` 实施：Task1 `game-audio-apu`（`49be5314`）、Task2 `game-app`/场景投影/`game-domain::hash`（`10b1f2f8`）、Task3 `game-contract` 测试台（`abf550f6`）、Task4 legacy 宿主迁 `game-oracle`/shell PCM-only/删旧 APU（`6c06a8ab`）、Task5 `game-pc` modern 产品入口（`63b0902e`）已合并；Task6 工具/文档接线正在 `wp-shell-task6-tools` 收口（`tools/audio_gate.sh --kernel modern` 含 provisions/manifest 断言）。2026-12-29 起默认 `default-members` 已切 `crates/game-pc`、`tools/contract/run.py` 默认 kernel=modern 且 Task 8 后仅支持 modern（显式 `--kernel legacy` 报错退役），Task7b `v-shell-exit` PASS（阶段 2 出口按 D8 通过）；Task7 100% Lord Tom TAS 仅内部对拍（不再作为退役硬前置）；Task8 已删除 `legacy-core`/`game-leaf`/`game-oracle` 并退役旧门禁（`28e2cdf1` + 删除提交，`rust_test_count` floor 917）；阶段 4 退役完成待独立复核与 push，阶段 3/4 后续现代化未开始。【2026-12-29 更正】

## 6. 阶段 3：玩家可感知的现代化改造

前置：阶段 2 出口达成。现代路径以显式配置档/启动参数启用（沿用 stage-b-roadmap 双轨铁律：保真档与默认关闭路径下，契约测试与基线读数不变）。

| 工作包 | 内容 | 出口判据 |
|---|---|---|
| WP3.1 现代呈现后端 | 分辨率/宽屏/现代渲染；中性场景后端可替换 | 保真档契约全绿；现代档自身测试/验收通过 |
| WP3.2 现代音频后端 | 现代音源后端与音频事件消费 | 保真档事件级契约全绿、人听通过；现代档验收 |
| WP3.3 输入意图与重绑定 | 输入意图层与可重绑定输入（平台层不泄漏） | 保真档输入语义不变；新功能测试 |
| WP3.4 存档/回放/地图 | B1 存档、B2 地图等体验基础设施 | 新功能验收；保真档不受影响 |
| WP3.5 新机制与新内容 | B3 新动作、B5 更多敌人与 AI、B6 地形与能力锁、B7 Boss 战优化、B8 零点式 Boss 体验（按用户优先级排序） | 逐项验收与复核；现代档独立开关 |
| WP3.6 配置与档位治理 | 保真档/现代档的显式配置与兼容约定；默认值由用户拍板 | 配置行为测试；文档与用户确认 |

阶段 3 出口：现代化改造项逐项通过并独立复核；保真档契约持续全绿（回归）；门禁通过。

## 7. 阶段 4：旧架构退役与门禁切换

| 工作包 | 内容 | 出口判据 |
|---|---|---|
| WP4.1 旧核心整体退役 | 按退役账本删除旧 `legacy-core`、`memmap`、`ram_map`、`raw` 路由、NMI 帧组织、调度层、`game-leaf` 及其与旧核心的依赖边、已判定随删的测试；保留保真后端与 oracle/契约适配器 | 新路径构建与全部契约通过；无悬空引用 |
| WP4.2 门禁切换 | 退役字节面门禁（nes-map、no-raw-addr、raw-surface、entity_ownership 对账、semantic-purity 等）并注册替代门禁：`architecture-boundary`、表现层契约门禁（阶段 2 全绿后单独提交注册）、领域测试；门禁改动单独 commit 写明基线影响 | 新门禁集 check 通过；独立复核；用户确认 |
| WP4.3 文档与知识定稿 | 更新 `AGENTS.md`（D2 阶段顺序与旧计划归档）、`README.md`、`docs/north-star.md`、`docs/design/modern-architecture-foundation.md` 关系与知识库；旧计划标历史 | 文档链接 check 通过；独立复核 |
| WP4.4 终验 | `gates/cli.py all`、契约 T1/T2 复跑、L4 smoke、独立复核 | 全量证据记录 |

## 8. 横切纪律

1. **先证据后实现**：每工作包先引用 spec/finding/汇编/ROM 证据（A/B 级）或已有契约；无证据不实现（AGENTS.md §3、§4）。
2. **独立对抗复核**：实施者不得自行判 pass；verifier 以证伪立场复核工作包与切片/阶段出口。
3. **门禁不可弱化**：不调阈值、不加白名单掩盖失败；门禁改动单独 commit 并写明基线影响。
4. **无逻辑层 env 钩子**：观测/调试走显式启动参数（AGENTS.md §3 第 8 条）。
5. **契约测试不锁实现**：语义字段/事件 + 输入脚本；映射与地址只在 oracle 适配器与工具层；产品测试用实现无关断言（memory-layout 断言只作为旧核心诊断）。
6. **切片退役**：每切片登记并删除可独立退役的旧实现；共享结构留阶段 4 一次删。
7. **产出归宿是仓库**：规格、证据、报告、账本、进度写入文档并提交；聊天结论不作依据。
8. **小步提交**：一个 commit 一个逻辑变更；提交信息含证据与影响（AGENTS.md §9）。

## 9. 风险与缓解

| 风险 | 缓解 |
|---|---|
| 契约场景覆盖不足，新内核事后发现行为分歧 | 每切片扩充场景；T1 整片走到结局；用户看录屏；覆盖缺口显式登记 |
| 两套实现并存期漂移（旧核心冻结） | 旧核心冻结不新增功能；退役账本追踪；切片内删除已可独立退役部分 |
| 阶段 0 测试台本身锁住旧实现 | 映射/地址只在 oracle 适配器；schema 只声明语义；合成用例验证不依赖实现内部结构 |
| 音频/画面口径松紧失衡 | 沿用既有裁定：画面检查点/像素对比诊断，验收看录像；音频事件级+人听，APU diff 诊断；不判波形 |
| 现代化破坏保真档 | 双轨：现代路径显式配置；保真档契约持续全绿作为回归门 |
| 60Hz 性能与新内核规模 | 阶段 1/2 立固定步长与性能观测；工作包复核包含性能读数 |
| 100% 素材整片回放缺口 | 【2026-12-21 关闭】FCEUX 原生可播并实测到结局；`movie_sched` fm2 自检通过；素材入库（`movies/README.md`） |
| 架构过度设计 | 新 crate/抽象须由实际后端可替换/测试可观测需求驱动；工作包复核检查 |
| 范围蔓延 | 阶段顺序与每阶段范围由本文固定；变更走用户确认并更新本文 |

## 10. 与既有文档的关系

| 文档 | 关系 |
|---|---|
| [modern-rewrite-charter.md](modern-rewrite-charter.md) | 上位宪章；本规划展开其 §4 阶段路线 |
| [presentation-contract.md](../spec/presentation-contract.md) | 阶段 0 子规格；本规划阶段 0 工作包的口径来源 |
| `legacy-retirement-ledger.md`（阶段 0 交付物） | 旧架构退役账本，阶段 0 建立并随切片更新 |
| [stage-b-roadmap.md](stage-b-roadmap.md) | 阶段 3 现代化需求 B1–B8 的功能 backlog 来源 |
| [verification-model.md](verification-model.md)、[acceptance-paradigm.md](../spec/acceptance-paradigm.md) | T1/T2/T3 与既有验收口径 |
| `docs/north-star.md` | Stage A/B 口径；按宪章 §2 与本文阶段顺序落实 |
| `entity-owned-memory-plan.md`、`ram-layer-retirement-plan.md`、`module-refactor-timing.md` | 已冻结的历史路线，不再推进新批次 |
| [modern-architecture-foundation.md](modern-architecture-foundation.md) | 分层方向沿用，保真投影仅属 oracle/测试边界 |

## 11. 下一步（文档流程）

1. 用户评审本规划与阶段 0 子规格（`docs/spec/presentation-contract.md`）；
2. 评审通过后，以 writing-plans 流程展开阶段 0 实施计划（WP0.1–WP0.7 的任务拆解、依赖与验收）；
3. 按阶段 0 实施计划执行，每工作包独立复核。
