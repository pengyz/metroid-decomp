# 旧架构退役账本

日期：2026-12-16（阶段 0 / WP0.6）
依据：`docs/design/modern-rewrite-charter.md` §4、`docs/design/modern-rewrite-development-plan.md` §5、`docs/spec/presentation-contract.md` §8。

> 【2026-12-29 命名消歧（用户 m39058 裁定）】旧核心已于 2026-12-29 Task 8 退役删除；本账本及全仓文档/代码注释中，旧核心的历史路径与旧符号统一记为 `legacy-core` / `legacy_core`（不指向现存 crate；原始源码见 `git show 6847cd3d^:crates/`）。新内核 `game-core` 于同日由 `game-rules-nes`（更早 `game-sim`）改名启用；`game-render-nes` 暂保留 NES 后缀。

## 1. 目的与使用方式

本文件不是进行中的任务表，而是**按切片登记的退役单元清单**：阶段 1–4 每完成一个语义切片或进入阶段 4 整体退役时，在此登记“旧模块/文件/符号 → 新内核替代位置 → 删除前置条件”。未填写的“新内核位置”表示阶段 1–2 尚未实现；不得因本表存在而提前删除仍被运行的代码。

## 2. 旧核心冻结基线

- 提交 `f922c960`（2026-12-16）：旧 `legacy-core` 冻结为**参考实现与交叉对照**。此后不再向旧核心增加新的 NES 字节面批次（`entity-owned-memory-plan` / `ram-layer-retirement` 既有计划冻结为历史，已完成批次保留）。
- 旧核心只做**保真修复**（行为一致性 bug 修复必须带差分证据），不为现代化改造新增容量；阶段 0 为测试台新增的只读观测访问器与 `ENDING_TYPE` 常量（`ece54644`）属观测适配例外，不改变旧核心行为。
- 现有 1564 个 Rust 测试继续作为旧实现的回归网（`f922c960` 时 1553 + 阶段 0 观测测试 11：`ece54644` +7、`0bc53ecb` +4），直到阶段 4 删除。

## 3. 切片映射 S1–S6 ↔ 宪章五切片

| 规划切片 | 宪章阶段 2 切片 | 说明 |
|---|---|---|
| S1 玩家与武器 | 玩家动作与战斗（动作/物理/武器） | 移动、跳跃、碰撞、能量/导弹/炸弹、受击/无敌、武器与投射物 |
| S2 世界与呈现 | 世界与转场 | 房间、滚动、相机、HUD、门、电梯、区域切换、转场 |
| S3 敌人与投射物 | 敌人与投射物 | 敌人 AI、生成器、敌弹、碰撞、已登记敌人全量 |
| S4 道具与进度 | 玩家动作与战斗（道具与进度） | 掉落、拾取、能力道具、进度与门禁条件 |
| S5 流程完备 | 流程与叙事 | 标题、密码、Boss、结局、死亡/重生、模式切换 |
| S6 音频 | 音频 | 声音事件层 + 保真音频后端（APU 语义，含 `BUG-090` 重估） |

## 4. 退役单元表

共享基础设施（`memmap/`、`ram_map.rs`、`frame/` 的 NMI/帧组织、`state.rs` 调度层、`memmap/raw.rs` 地址路由）**不在切片内拆删**，作为阶段 4 整体退役单元。

| 切片 | 旧模块/文件 | 旧符号/入口（代表） | 新内核对应位置 | 删除前置条件 |
|---|---|---|---|---|
| S1 | `crates/legacy-core/src/samus/{control,handler,physics,integrators,state,health_change,death}.rs` | `Samus` 状态机、`samus` 移动/碰撞/受击方法 | `crates/game-core/src/{player.rs,sim.rs}`（新内核 S1） | 阶段 2 S1 完成（2026-12-18；T2 全绿 + 复核 pass，见 §10）；旧实现冻结仅作交叉参考与 legacy 缺省路径，**随阶段 4 删除** |
| S1 | `crates/legacy-core/src/weapon/`、`crates/legacy-core/src/memmap/samus_projectile_face.rs` | 武器/弹体槽契约与更新 | `crates/game-core/src/{weapons.rs,projectile.rs,sim.rs}`（新内核 S1） | 同上（阶段 4 删除；`legacy-core` 集成测试与 FCEUX 比较器保留） |
| S2 | `crates/legacy-core/src/world/`（含 `camera/`、`object_globals.rs`、`room_*`）、`crates/legacy-core/src/ui/hud.rs` | 房间、滚动、相机、HUD、门、电梯、区域切换 | `crates/game-core/src/{content,scroll,door,elevator,room,hud,sim}.rs`（新内核 S2） | 阶段 2 S2 实施完成（2026-12-18；3 新场景+T2 全绿，见 §11 与 `docs/findings/stage2-slice2-world-presentation.md` §8；切片出口复核 `v-stage2-s2-exit` **pass**（2026-12-19，无阻断；见 findings §9））；旧实现冻结仅作交叉参考与 legacy 缺省路径，**随阶段 4 删除** |
| S2 | `crates/legacy-core/src/render/`、`crates/legacy-core/src/present_nes/`、`crates/game-render-nes/` | 帧呈现、精灵/OAM/VRAM 投影 | 阶段 1 中立呈现层 + `game-render-nes` 动态区域 GFX/调色板/8×8 HUD/滚动呈现（`RoomPalette`、`NesRenderer::for_area/render_scrolled/render_with_small_sprites`） | 阶段 2 S2 实施完成（2026-12-18；真实房间/视口/调色板/玩家/门/电梯/HUD 精灵与截图 smoke，见 §11）；旧呈现冻结仅作交叉参考与 legacy 缺省路径，随阶段 4 删除 |
| S3 | `crates/legacy-core/src/enemy/`（`motion`/`AI`/各敌种/生成器） | `enemy_move`、敌种 AI、生成/槽循环 | 阶段 2 新内核（敌人与投射物） | 敌人切片全量 T2 全绿；bug-ledger 未决项逐条处置 |
| S3 | `crates/legacy-core/src/enemy/en_projectile.rs`、碰撞/爆炸相关 | 敌弹/爆炸/碰撞 | 阶段 2 新内核 | 同上 |
| S4 | `crates/legacy-core/src/pickup/`（`powerup.rs`、`spawn.rs`）、`memmap/pickup_quota_face.rs` | 掉落/拾取/能量与能力道具 | 阶段 2 新内核（道具与进度） | 道具切片 T2 全绿 |
| S5 | `crates/legacy-core/src/title/`（`intro`/`bridge`/`ending_sprites`/`gfx`）、`crates/legacy-core/src/ending/`、`input/` 的密码输入路径、`crates/legacy-core/src/ui/password.rs` | 标题、密码、结局、死亡重生流程 | 阶段 2 新内核（流程与叙事） | 流程切片 T2 全绿 + 整片 T1 |
| S6 | `crates/legacy-core/src/sound/`（`music`/`sfx`/`state`/`hook` 及 `mod.rs` 内联 `pub mod addrs`）、`memmap/sound_ram_face.rs` | 音效/音乐事件、APU 通道状态 | 阶段 2 新内核（音频事件）+ 保真音频后端 | 音频事件 T2 全绿 + 人听确认 |
| S6 | `crates/game-platform/src/apu.rs`（APU 波形合成） | APU 写入语义 | 阶段 2 保真音频后端 | 人听确认与 `BUG-090` 重估 |

**阶段 4 整体退役单元（共享，一次删除）**：`crates/legacy-core/src/memmap/`（含 `raw.rs`、`storage.rs`、`nesmap.rs`、全部 `*_face.rs`）、`crates/legacy-core/src/ram_map.rs`、`crates/legacy-core/src/state.rs`、`crates/legacy-core/src/frame/`（NMI/帧组织/调度；`runtime` 在 `crates/game-platform/src/runtime.rs`，不属于 legacy-core `frame/`，待新内核不依赖后一并评估）、`crates/legacy-core/src/entity/`（`projection.rs`、`enemy.rs`、`world.rs` 及其字节面）、`crates/legacy-core/src/input/`（旧输入调度）。具体删除清单在阶段 4 前按依赖分析补全。

## 5. 现有测试去向

阶段 0 读数（截至 `05408ffb`）：`cargo test --workspace` = 1564 passed（`f922c960` 时 1553 + 阶段 0 契约访问器/观测测试 11：`ece54644` +7、`0bc53ecb` +4；`71449b3d` 时快照为 1560）。各 crate `#[test]` 计数：legacy-core 1376、game-data 66、game-domain 16、game-leaf 19、game-oracle 11、game-platform 18、game-render-nes 7、game-shell 31、game-tools 20。分类：

1. **语义测试（迁移为切片语义测试）**：`samus/tests.rs`、`enemy/*` 的行为/AI 测试、`title/bridge.rs` 密码流程测试、`sound/*` 事件测试、`ending/*` 结局测试、`pickup/*` 测试、`world/*` 转场/相机测试、`frame/memory.rs` 中“行为语义”断言。→ 阶段 1–2 迁移为对应切片的契约测试（`data/contract/`）或新内核语义单测。
2. **内存布局耦合测试（随旧核心删除）**：`memmap/*` 地址面/往返测试、`entity`/`projection.rs` 与 `frame/memory.rs` 的 MSS/restore manifest 测试、`frame/{nmi,tick}.rs` 的地址级验证、`enemy/state.rs` 视图测试（`EnemyRam`/`EnemyWram` 字节面）。→ 登记为删除单元，不迁移。
3. **工具/门禁/契约测试台（保留）**：`game-data`（66）、`game-platform`（18）、`game-shell-pc`（31）、`game-tools`（20）、`pack-tool`、`game-domain`（16）的测试；`tools/tests/test_contract_*.py`、`tools/tests/` 其余测试；门禁工具测试保留到阶段 4 门禁切换后按新门禁留存。
4. **旧核与旧宿主整体退役**：`game-leaf`（19 个测试）随旧核心在阶段 4 删除、不迁移；`game-oracle`（11 个测试）为旧差分宿主/适配层，随旧架构退役，新的表现层测试台由 `tools/contract/` 承担；`game-render-nes`（7 个测试）为保真 NES 呈现后端，阶段 1–2 兼容层期间保留，阶段 4 删除旧核心时按新后端替换/迁移。

## 6. 共享依赖与兼容层

- `game-render-nes`、`game-data` 的公共 API 在阶段 1–2 改造期间保持兼容（必要时加兼容层过渡）；公共 API 变更必须让旧核心回归网（1564 测试，阶段 0 读数）保持通过，直到阶段 4 删除旧核心并一并删除兼容层。
- shell（`game-shell-pc`）对旧核心的 bridge 观察代码保留到阶段 4；契约观测参数为阶段 0 的测试适配，不影响缺省行为。

## 7. 与新内核/门禁切换的关系与验收

- 阶段 1–2：按切片实现新内核 → 每个切片完成后更新本账本（旧实现标“仅交叉参考、不再扩展”）；可独立安全删除的单元立即登记；不可独立删除的归入阶段 4 整体退役单元。
- 阶段 4：删除旧 `legacy-core`、`game-leaf`、`memmap`、`ram_map`、`raw` 路由、NMI 帧组织与整体退役单元；退役 `nes-map`、`no-raw-addr`、`raw-surface`、`semantic-purity` 等字节面门禁与 `tools/entity_ownership.py --check`（不是 `gates/cli.py` 注册门禁），替换为表现层契约门禁 + `architecture-boundary` + 领域单元测试 + ROM/资产门禁；门禁改动单独提交、写证据、不得弱化判据。
- 退出条件与宪章 §4 阶段 4 一致：新内核成为默认路径、旧核心不参与默认运行、契约与 T1 通过、独立复核 pass。

## 8. 未决与风险

- 整片 T1 any%（`eien86-6725M`）当前路径在阶段 0 只实测到“oracle 输入路径可运行但未到结局”（见 `docs/findings/presentation-contract-phase.md` §5），阶段 2 出口需解决或按用户裁定登记。

  > 【2026-12-18 更新】S1 收口时重采旧 16 场景 oracle 并核 `t1-any-6725m` 28,690 帧事件计数不变（`player_shot=42` 等，见 `docs/findings/stage2-slice1-player-weapons.md` §7/§8）；**整片仍未到结局**（`ending_reached` 不在计数内），阶段 2 整体出口硬门仍待 S2–S6 达成，本条目未关闭。
- `BUG-090` 及旧 `docs/bug-ledger.md` 中“Stage A 保真保留、Stage B 修复”的条目需在 S1–S6 切片实现时逐条登记到新内核与退役账本。
- `game-render-nes`/`game-data` 公共 API 兼容层的具体边界在阶段 1 竖切时确认。
- 测试分类是“按类型归纳”，逐条迁移映射在阶段 1–2 每切片收口时补全到本表。

## 9. 阶段 1 竖切替代登记（2026-12-17）

阶段 1（WP1.1–WP1.5，规格 `docs/spec/modern-kernel-foundation.md`）只完成第一竖切（测试台显式路径 `--kernel modern`）；旧核心仍为缺省路径与冻结参考实现，切片级“全部退役”条件未满足，旧模块**不删除**。

### 9.1 已在新内核具备等价子集（`--kernel modern`）

| 切片 | 旧实现（代表） | 新内核位置 | 已替代范围 / 限制 |
|---|---|---|---|
| S5（标题子集） | `crates/legacy-core/src/title/` 开机→标题相位/StartTransition/StartMenu 状态机与 START 门控 | `crates/game-core/src/flow.rs`（`TitleFlow`）、`game-shell-pc/src/modern.rs` | 仅标题相位时间线（7/7/3/2/207/2/wait）与开始确认；不含标题图形、密码、Continue、结局、死亡重生、电梯转场 |
| S1（玩家动作子集） | `crates/legacy-core/src/samus/{handler,physics,integrators}.rs` 的移动/跳跃/射击与静态碰撞 | `crates/game-core/src/player.rs`（`Player`） | 仅第一房间（`content.rs` 起始房 9）Standing/Running/Jumping、水平加减速、跳跃/变高跳、竖直重力、tile 静态碰撞、`player_jumped`/`player_shot`；不含滚动/相机/房间切换、受伤/死亡/重生、弹体飞行/命中、武器种类、敌人、道具、音频 |
| S2（房间内容子集） | `crates/legacy-core/src/world/room_draw.rs` 读取起始房 tile/属性 | `crates/game-core/src/content.rs`（`RoomLayout`，只读 `game-data`） | 仅起始房 9 布局、基底 palette 与属性组；不含房间切换/加载器全量 |
| S2（呈现子集） | `crates/legacy-core/src/present_nes/` 经 `RenderView`/VRAM/OAM 的渲染 | `crates/game-render/src`（`Scene`/`Renderer`）、`crates/game-render-nes/src/present.rs`（`NesRenderer`）、`game-shell-pc/src/modern.rs::build_scene` | 背景 32×30 tile + 4 组调色板、8×16 占位精灵、flip/priority；仅检查点截图诊断；不含 HUD、滚动、OAM/VRAM 真实结构、旧渲染状态 |

### 9.2 明确未替代（留待后续切片）

滚动/相机/房间切换/门/电梯/区域转场；敌人 AI/生成器/敌弹/碰撞/爆炸；玩家受伤/死亡/重生/无敌；道具掉落/拾取/能量与能力；全部武器/弹体飞行与命中；密码/Continue/存档/结局/Boss；音频（声音事件与 APU 后端）；HUD/标题完整图形与过场；T1 整片通关（oracle any% 路径未到结局，见 `docs/findings/presentation-contract-baseline.md` §3）。旧核心（`f922c960` 冻结）继续作为参考实现与交叉对照，默认路径仍为 `--kernel legacy`。

### 9.3 测试与门禁

- 旧核心回归网保持：阶段 1 结束时 `cargo test --workspace` = 1622 passed / 1 ignored（阶段 0 为 1564；新增旧核心测试为 0，新增测试均在阶段 1 新 crate/shell 契约）。
- `gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1（architecture-boundary strict=0、legacy=2058、baseline=684、allowlist=0；dependency-direction violations=0）；`gates/cli.py l4` PASS 172 格（match 21 / diff 151 / blocked 0）。
- 各 WP 独立复核 verdict=pass；阶段 1 出口复核与读数见 `docs/findings/stage1-vertical-slice.md` 末节。

## 10. 阶段 2 切片 S1（玩家与武器）替代登记（2026-12-18）

阶段 2 S1 在阶段 1 竖切基础上把玩家 10 态动作/物理、输入意图 `InputDecoder`、受击/无敌/击退/死亡与重生初始化、beam（普通/波/冰/长束）/导弹/炸弹与 3 槽投射物、事件与契约 `provisions` 迁入新内核（`--kernel modern` 测试台路径），并按 ROM 修正旧核心错误（波表轴/波撞瓦移动 `D522`、炸弹 gear 0x01、导弹槽 0 模式门等）。规格 `docs/spec/stage2-slice1-player-weapons.md`、实施与复核记录 `docs/findings/stage2-slice1-player-weapons.md`。

| 项 | 登记 |
|---|---|
| 新增替代（新内核位置） | `crates/game-domain/src/{player.rs,projectile.rs,input.rs,ability.rs}`（语义类型/`AbilitySet`）、`crates/game-core/src/{input.rs,player.rs,projectile.rs,weapons.rs,sim.rs}`、`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs,main.rs}`（现代契约投影/`provisions` 接线/`--kernel modern`）；`legacy-core` 不改、仅交叉参考 |
| T2/旧场景证据 | `s2-s1-{actions,aim,beam,missile,bombs,guard}` 6 新场景 + `s1-*` 4 场景 `run --kernel modern --runs 3` 全部 pass/match 且每侧 sha 唯一；旧 16 场景（11 legacy + 4 s1 + T1 any%）按新 `mapping_version=13ae7d54…63db6` 重采 oracle，body 逐字节不变、T1 事件计数 `player_shot=42` 不变；legacy 11 场景 `--build 0bc53ecb` 首分歧/未覆盖结果与阶段 0 基线逐项一致 |
| 旧实现处置 | `crates/legacy-core/src/samus/*` 与 `weapon/*`（含 `memmap/samus_projectile_face.rs`）**冻结、仅作 `--kernel legacy` 缺省路径与交叉参考，不再扩展**；因缺省路径尚未切换且阶段 4 统一删除共享基础设施/旧核心，本切片**不删除文件**（见 §4 表 S1 两行）。实际删除/门禁切换留在阶段 4（§7） |
| 未替代范围（仍待后续切片） | 敌人 AI/生成器/敌方弹体与接触/受击伤害来源（S3，S1 仅在 `apply_damage`/单测建模来自敌源语义）；房间切换/滚动/相机/HUD/门/电梯/转场（S2）；道具掉落/拾取/能力道具/进度（S4）；密码/Continue/Boss/结局/死亡重生全流程（S5）；音频事件/APU 后端（S6）；T1 any% 整片到结局（阶段 2 出口，见 §8） |

切片出口独立复核 `v-stage2-s1-exit` 对 `8bd67c8b` 收口草稿与收口提交 **VERDICT: pass**（无阻断；N1–N5 文档修正已并入收口提交）；复核记录见 `docs/findings/stage2-slice1-player-weapons.md` §9。阶段 2 整体出口与默认路径切换仍待 S2–S6。
| 复核与读数 | 规格 `v-spec2-s1` pass；Task 1–7 逐个独立 verifier pass（Task 3/4/6/7 首轮 fail 修复后复审 pass，详见 findings）；Task 8 出口复核 `v-stage2-s1-exit` 见 findings §8/§9。`cargo test --workspace --locked` 1697 passed/1 ignored；`pytest tools/tests/test_contract_*.py` 118 passed；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`gates/cli.py l4` PASS 172（match 21/diff 151/blocked 0）；`gates/cli.py all` RC=1 唯一既有 SELFTEST T1⑥（`0xCB96/0xCBAC`，非本次引入） |

## 11. 阶段 2 切片 S2（世界与呈现）替代登记（2026-12-18）

阶段 2 S2 把房间内容/任意房间载入（含载房窗/延迟水平像素/ScrollBlock 门挡）、横向滚动/列流/页切换、门（蓝门/蓝门滚动过渡、门碰撞数据与门滚动载房窗交错）、电梯十态与换区（语义/单测，不建 T2 场景 G-S2-1）、HUD 语义投影与真实世界呈现（房间/视口/动态区域 GFX 与持久调色板/玩家帧流/门/电梯/HUD 8×8）迁入新内核（`--kernel modern` 测试台路径）。旧 `game-presence-nes`/`legacy-core` 旧世界与呈现实现保持冻结，仅作交叉参考和 legacy 缺省路径回归网。规格 `docs/spec/stage2-slice2-world-presentation.md`（含用户裁决的 `world.scroll_y` 覆盖缺口更正）、实施与复核记录 `docs/findings/stage2-slice2-world-presentation.md`（§1–§8，出口复核见 §9）。

| 项 | 登记 |
|---|---|
| 新增替代（新内核位置） | `crates/game-domain/src/{hud.rs,room.rs,scroll.rs}` 等语义类型；`crates/game-core/src/{content,player,scroll,sim,room,door,elevator,hud}.rs`（载房窗/延迟像素/ScrollBlock/门碰撞数据/门滚动载房窗交错/契约 RoomNumber 投影/`game-render-nes` 动态呈现）；`crates/game-render-nes/src/present.rs`（`RoomPalette` 持久状态、区域 GFX/调色板、`render_scrolled`、`render_with_small_sprites`） |
| T2/旧场景证据 | `s2-s2-{scroll,room-load,door}` 3 新场景 + S1 10 场景 `run --kernel modern --runs 3` 全部 pass/match（13/13，每侧 3 次 sha 唯一）；旧 22 oracle 重采 body 逐字节同、仅 header mapping 变（22/22）；legacy 11 首分歧/未覆盖与阶段 0 基线一致（killenemy not_covered）；T1 any% 28,690 帧 oracle 事件计数与既有记录一致（`game_mode_changed=5/area_changed=1/room_entered=47/player_shot=42/sfx_triggered=238/player_died=2/player_jumped=1`，无 `ending_reached`；T1 legacy 既有首分歧 `game_mode_changed@18` 记录不作通过）；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1、`l4` PASS 172（match 21/diff 151/blocked 0）、`all` RC=1 唯一既有 SELFTEST T1⑥（`0xCB96` 账外 + `0xCBAC` 计数陈旧）；`cargo test --workspace --locked` 1800 passed/0 failed/1 ignored |
| 旧实现处置 | `crates/legacy-core/src/world/**`、`ui/hud.rs` 与新呈现依赖的旧 `render/` 路径**冻结、仅作 `--kernel legacy` 缺省路径与交叉参考，不再扩展**；因缺省路径未切换且阶段 4 统一删除共享基础设施/旧核心，本切片**不删除文件**（见 §4 表 S2 两行）。实际删除/门禁切换留在阶段 4（§7） |
| 未替代范围 / 未关闭项 | 敌人 AI/生成器/敌弹/碰撞/爆炸（S3）；道具掉落/拾取/能力/Morph Ball/Bombs（S4，门场景避开敌人、无 provisions）；Boss/密码/Continue/结局/死亡重生完整流程与 T1 到结局（S5/阶段 2 出口，T1 未到结局已登记）；音频事件/APU 后端（S6）；电梯 T2 场景 G-S2-1 未建（十态/换区由单测覆盖）；红/导弹门 G-S2-2 不覆盖；`world.scroll_y` 覆盖缺口（用户 2026-12-18 裁决在规格 §5.4/§8.3 登记，由 scroll 单测覆盖）；`world.map_y` 恒 14 的 T2 区分边界登记；旧核心/旧呈现保留到阶段 4 |
| 复核与读数 | 规格 `v-spec2-s2` pass；Task 1–7 逐个独立 verifier pass（Task 5/6 多轮 fail→修复→pass，Task 7 `v-wp211-contract-2` pass，详见 findings）；Task 8 出口复核 `v-stage2-s2-exit` **pass**（2026-12-19，无阻断，见 findings §9）；`cargo test --workspace --locked` 1800 passed/1 ignored；`pytest tools/tests/test_contract_*.py` 120 passed；`run.py check` 26字段/15事件/25场景/0容差/mapping `3ee8eec6…2e4829`；`run.py selftest` 119 passed/1 deselected；`gates/cli.py l4` PASS 172（match 21/diff 151/blocked 0）；`all` RC=1 唯一既有 SELFTEST T1⑥；S1/S2 modern T2 13/13 match、旧 22 oracle body 同 |

## 12. 阶段 2 切片 S3（敌人与投射物）替代登记（2026-12-19）

阶段 2 S3 把非 Boss 敌人 AI（五区 AI 路由、七态公共框架、移动/动画/可见性/强制速度/AI 家族 A/B、Metroid/Rinka 等）、房间敌人生成记录、敌弹与 Skree 弹、Mellow/Memu、爆炸池、PipeBugHole、碰撞检测/受击结算/React/冻结/受伤/死亡完成/Pickup 状态计时、Sim 相位编排、RNG/事件接线以及契约 6 个 S3 观察字段迁入新内核（`--kernel modern` 测试台路径）。规格 `docs/spec/stage3-slice3-enemies-projectiles.md`，实施与证据 `docs/findings/stage3-slice3-enemies-projectiles.md`，计划 `docs/superpowers/plans/2026-12-19-stage3-slice3-enemies-projectiles.md`。

| 项 | 登记 |
|---|---|
| 新增替代（新内核位置） | `crates/game-domain/src/{enemy.rs,event.rs}`（敌人状态/EnemyKilled 事件）、`crates/game-data/src/enemy/routing.rs`（五区 AI 路由/敌人资产表 API）、`crates/game-core/src/enemies/{state,spawn,movement,animation,visibility,ai,common,swooper,multiviola,dragon,polyp,metroid,rinka,projectile,skree,mellow,explosions,pipe_bug_holes}.rs`、`crates/game-core/src/collision.rs`、`crates/game-core/src/sim.rs`（敌相位/RNG/房间加载）、`crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs}`（6 个 S3 派生字段与 `enemy_killed` 支持） |
| T2/旧场景证据 | 新增 4 条 S3 T2：`s3-enemy-activate-kill`、`s3-skree-mellow` pass(match)；`s3-enemy-death-drop`（RNG 主循环等待相位，f1231 Pickup vs removed）与 `s3-enemy-touch-damage`（门装载窗 1 tick 起点，f1400 起 enemy slots 差异）按 `docs/spec/acceptance-paradigm.md` 登记为已知时序偏差（不宣称 4/4 pass）；旧 13 个 S1/S2 T2 全 pass(match)；旧 22 房间 body + 3 S2 场景 body 逐字节一致；契约 `run.py check` 32 字段/15 事件/29 场景；`cargo test --workspace --locked` 1969 passed/0 failed/1 ignored；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`gates/cli.py l4` PASS（172 格 smoke）；`gates/cli.py all` EXIT=1（SELFTEST 172/173，唯一既有 T1⑥ 账外/计数陈旧，见 findings） |
| 旧实现处置 | `crates/legacy-core/src/enemy/**`（及旧 AI/敌弹框架引用）**冻结、仅作 `--kernel legacy` 缺省路径与交叉参考，不再扩展**；因缺省路径未切换且阶段 4 统一删除共享基础设施/旧核心，本切片**不删除文件**（见 §4 表 S3 两行）。新内核无 `legacy-core` 依赖。 |
| 未替代范围 / 未关闭项 | 道具掉落接触/拾取奖励/进度（S4）；Boss（Kraid/Ridley/MotherBrain/Zebetite/部件）状态机与专属攻击、Rinka spawner/EndTimer 流程、密码/Continue/结局/死亡重生/模式切换（S5）；音频事件/APU 后端（S6）；S3 T2 缺口：EnProjectile×Samus、Mellow/Memu、PipeBugHole、Wave/Missile→Explode/`enemy_killed`、Tourian 掉落配额（单测覆盖但无 T2）；已知时序偏差 death-drop RNG 主循环等待相位与 touch 门装载窗 1 tick；T1 any% 尚未到结局（阶段 2 整体出口仍待 S4–S6）；旧核心/旧呈现保留到阶段 4 |
| 复核与读数 | 规格与计划经独立复核通过；Task1–Task9 各 Task 独立 verifier 复核（多轮 needs_revision 修复后 pass；Task9 `v-stage3-task9` pass）；Task10 出口复核 `v-stage3-exit` 抽检 verdict=pass（无阻断，N1–N5 文档更正并入收口提交）；读数：workspace 1969/0/1、pytest 127、run.py check 32/15/29、13 T2 全 match、4 S3 T2 2 pass + 2 登记偏差、gates check PASS=26/TOLERATED=1、l4 PASS 172 |

## 13. 阶段 2 切片 S4（道具与进度）替代登记（2026-12-20）

阶段 2 S4 把敌人掉落接触奖励、PowerUp 房间特项生成/槽/更新/触碰/授予、道具历史与能量罐/导弹罐、红/十发/蓝门门禁与历史持久、雕像/桥/进度与 Boss 重生门、Sim 相位与事件聚合，以及契约 3 个 S4 观察字段与 `item_collected` 事件迁入新内核（`--kernel modern` 测试台路径）。规格 `docs/spec/stage4-slice4-items-progress.md`，实施与证据 `docs/findings/stage4-slice4-items-progress.md`，计划 `docs/superpowers/plans/2026-12-19-stage4-slice4-items-progress.md`。

| 项 | 登记 |
|---|---|
| 新增替代（新内核位置） | `crates/game-domain/src/{item.rs,progress.rs,event.rs,lib.rs}`（道具/历史/PowerUp 槽/进度状态/ItemCollected 事件）；`crates/game-core/src/{pickup.rs,player.rs,room.rs,door.rs,weapons.rs,statues.rs,sim.rs,hud.rs}`、`crates/game-core/src/enemies/{common.rs,projectile.rs}`（掉落奖励、跨页查撞、PowerUp/历史、门禁、雕像/桥、相位/事件聚合）；`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`（3 个 S4 字段、`item_collected` 事件与编码）；`tools/contract/oracle_adapter.py`（`item.power_up_slots`/`item.history` 派生字段） |
| T2/旧场景证据 | 新增 2 条 S4 T2：`s4-item-pickup`、`s4-drop-pickup` pass(match)（3 runs）；`s4-red-door` 登记为 T2 缺口（无可用自然输入，不使用 provisions/fixtures，不伪造 pass）；旧 17 个 modern T2 中 15 pass + 2 条 S3 既有已知时序偏差（death-drop f1231、touch-damage f1400），13 个 S1/S2 T2 全 pass；12 个 legacy-only 场景不在 modern 回归范围；旧 29 oracle 重采 body 逐行 29/29 一致；契约 `run.py check` 35 字段/15 事件/31 场景/0 容差，`mapping_version=c966da26fe3d748be5ad7d3f3d65838f30b9117495ef7bd9d5d7624cc916696c`；`cargo test --workspace --locked` 2020 passed/0 failed/1 ignored；`pytest tools/tests/test_contract_*.py -q` 128 passed；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1；`gates/cli.py l4` PASS（172 格 smoke，match 21/diff 151/blocked 0）；`gates/cli.py all` EXIT=1（SELFTEST 172/173，唯一既有 T1⑥ 账外 `0xCB96`/`0xCBAC` 计数陈旧，非本切片引入，见 findings §7） |
| 附加缺陷修复 | 发现并修复 S1/S2 投影缺口：玩家横向 8px 查撞在 x 环绕 256 且横向滚屏时须翻转名表页查 `other_layout`；`crates/game-core/src/player.rs` 增 `RoomCollision`/`tick_with_other_layout`/跨页 `check_move_horizontal_door`，`Sim` 传 `other_layout`，单测 `horizontal_wrap_collision_checks_other_page_layout`；已在 S1/S2 规格加 2026-12-20 日期更正与 findings §3 |
| 旧实现处置 | `crates/legacy-core/src/pickup/**`、`world/statue.rs` 及旧门/进度相关实现**冻结、仅作 `--kernel legacy` 缺省路径与交叉参考，不再扩展**；因默认路径未切换且阶段 4 统一删除共享基础设施/旧核心，本切片**不删除文件**。新内核无 `legacy-core` 依赖 |
| 未替代范围 / 未关闭项 | Boss 完整状态机与专属攻击（Kraid/Ridley 战斗本体、MotherBrain/Zebetite/部件）、Rinka spawner/EndTimer 流程、密码/Continue/存档/结局、死亡重生全流程、模式切换与 T1 any% 到结局（S5）；音频事件/APU 后端（S6）；拾取后 `WaitTimer` 240 帧冻结（S4 场景截到首次拾取 f2028，归 S5 时序边界）；S4 T2 缺口：`s4-red-door` 无自然输入；能量罐/导弹罐/十发门/蓝门重关/雕像/桥/Boss 重生门的完整自然 T2 路径与若干跨切片时序由单测/集成覆盖并在 S5 补 T2/T1；旧 S3 已知时序偏差（death-drop RNG 主循环等待相位、touch 门装载窗 1 tick）；旧核心/旧呈现保留到阶段 4 |
| 复核与读数 | 规格与计划经独立 `v-spec4-s4`（claude plan）复核 pass；Task1–Task8 各 Task 独立 verifier 复核 pass（`v-stage4-task1`…`v-stage4-task8`，其中 Task1/3/5/8 首轮修阻断后 pass）；Task9 `v-stage4-task9` 复核 pass（findings §7），Task10 出口复核 `v-stage4-exit` **verdict=pass**（无阻断，3 项非阻断文档项已并入收口，findings §8）；读数：workspace 2020/0/1、pytest 128、run.py check 35/15/31、S4 T2 2 pass + 1 缺口、旧17 modern 15 pass + 2 既有偏差、gates check PASS=26/TOLERATED=1、l4 PASS 172、gates all EXIT=1 唯一既有 T1⑥ |

## 14. 阶段 2 切片 S5（流程与叙事）替代登记（2026-12-21）

阶段 2 S5 把标题/Continue/密码输入校验与恢复、死亡→GameOver/WaitTimer/Pause/GoPassword、Kraid/Ridley Boss AI 与生成门、Tourian 特殊项/EndTimer/MotherBrain/Zebetite/Rinka/Cannon/逃逸无敌/玻璃语义、EndGame 七段/ChooseEnding/SamusAge/Restart、S5 契约字段/事件与场景证据迁入新内核（`--kernel modern` 测试台路径）。规格 `docs/spec/stage5-slice5-flow-narrative.md`，实施/证据 `docs/findings/stage5-slice5-flow-narrative.md`，计划 `docs/superpowers/plans/2026-12-20-stage5-slice5-flow-narrative.md`。

| 项 | 登记 |
|---|---|
| 新增替代（新内核位置） | `crates/game-domain/src/{password.rs,item.rs,event.rs}`（密码 codec/恢复数据、ItemKind 扩展、EndingReached/PasswordSubmitted 事件）；`crates/game-core/src/{flow.rs,password.rs,ending.rs,tourian.rs,sim.rs,player.rs,weapons.rs,room.rs,door.rs,elevator.rs,enemies/{boss.rs,rinka.rs,state.rs,ai.rs,mod.rs,common.rs},pickup.rs,world.rs}`（标题服务态/密码输入恢复、游戏模式与死亡链/WaitTimer/Pause/GoPassword、Boss 与 Tourian 语义系统、EndGame/ChooseEnding/SamusAge/Restart、S5 流程字段投影）；`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`（5 个 S5 world 字段、flow 3 字段、ending_reached/password_submitted 与 area/room 差分事件）；`tools/contract/{oracle_adapter.py,schema.py}`；`data/contract/{scenarios.json,observation_map.json}`；`tools/tests/test_contract_*.py` |
| T2/旧场景证据 | S5 新增 3 个自然 T2：`s5-title-flow`、`s5-password-flow`、`s5-gameover-password` 均 pass(match)（3 runs，无 provisions/fixtures）；既有 `password-justin` 仍 fail(diverge) 于 `room_entered` 瞬态（旧 `$005A` 载房游标 vs modern target/255；核心恢复与 game_mode_changed f1196 一致），属 S2 legacy-only 契约口径，S5 语义由 `s5-password-flow` 覆盖；全 34 场景回归 20 pass(match)+2 既有 S3 时序偏差（death-drop f1231、touch-damage f1400）+11 legacy-only（7 room_entered、door-transition flow.mode、killenemy not_covered、2 elevator legacy 参数 capture_fail）+T1 capture_fail（S6 `sfx_triggered` 未实现）；Boss/Tourian/Ending 全流程自然 T2 无稳定输入，登记缺口并以 Task4–6 单测/集成覆盖；契约 `run.py check` 40 字段/15 事件/34 场景/0 容差，mapping `16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d`；`cargo test --workspace --locked` 2112 passed/0 failed/1 ignored；`pytest tools/tests/test_contract_*.py -q` 130 passed（py310 venv）；`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1（strict_hits=0、基线 2112）；`gates/cli.py l4` PASS 172 格（match21/diff151/blocked0）；`gates/cli.py all` EXIT=1（SELFTEST 172/173，唯一既有 T1⑥ 账外 `0xCB96`/`0xCBAC` 计数陈旧，非本切片引入） |
| 旧实现处置 | `crates/legacy-core/src/title/**`、`ending/**`、`ui/password.rs`、`enemies/{mother_brain,zebetite,rinka,cannon}.rs`、`enemies/{kraid,ridley}.rs`、`pickup/spawn.rs` 相关特项等**冻结、仅作 `--kernel legacy` 缺省路径与交叉参考，不再扩展**；默认路径尚未切换且阶段 4 统一删除共享基础设施/旧核心，本切片**不删除文件**。新内核无 `legacy-core` 依赖 |
| 未替代范围 / 未关闭项 | S6 音频事件层/APU 后端（`sfx_triggered` 等，S5 modern T1 capture_fail 即此缺口）；T1 any% 到结局（oracle 重采 28690 帧无 ending_reached、末帧 game/health768/x4/ending_kind0、provenance 非完整 100% 录像）与完整 100% fm2 回放、默认路径切换、阶段 2 出口独立复核；T2 缺口：Boss/Tourian/Ending 全流程无稳定自然输入、`s4-red-door` 延续；既有偏差：`room_entered` 瞬态 7 场景、`door-transition` flow.mode、`killenemy` not_covered、2 个 elevator legacy 参数、S3 两项时序偏差；死亡动画 Dead48/Exploding73 vs modern Dead25/Exploding40（s5-gameover 用稳定阶段检查点，差异登记）；非阻断遗留：二次结局 EndingReached.data 旧 EndingType、AtEnding 清除时机、NAR 下 Restart、Restart 切换拍公共武器段执行 |
| 复核与读数 | 规格/计划经独立 `v-spec5-s5` 复核 pass；Task1–Task8 逐 Task 独立 verifier pass 并合并 master（Task1 `bfafb627`、Task2 `3e8e58ef`、Task3 `d9a33044`、Task4 `362b4677`、Task5 修复后合并 `06a58aa8`、Task6 `13442e60`、Task7 `8fa1c978`、Task8 `0de63ead`）；Task9 `v-stage5-task9` 复核 **pass**（无阻断，见 findings §7.3）；Task10 出口复核 `v-stage5-exit` **pass**（2026-12-21，无阻断，见 findings §8）；S5 出口通过，阶段 2 整体出口仍未达成（S6 音频/T1 到结局/T1 用户看录屏/100% 回放/默认路径切换） |

## 15. 阶段 2 切片 S6（音频：声音事件层与 APU 后端）替代登记（2026-12-21）

阶段 2 S6 把声音事件语义（`SfxChannel/SfxId/MusicId/SoundRequest/ToneWrite/SoundFrame`、SFX 通道占用/优先级/暂停/静音、音乐 init/continue/loop/曲终、BGM 选曲与流程触发）与 APU 保真后端（帧序列器/五通道/混音重采样）迁入新内核现代路径。规格 `docs/spec/stage6-slice6-audio.md`，证据 `docs/findings/stage6-slice6-audio.md`，计划 `docs/superpowers/plans/2026-12-21-stage6-slice6-audio.md`。

| 项 | 登记 |
|---|---|
| 新增替代（新内核位置） | `crates/game-domain/src/sound.rs`（语义请求/帧/音符写入）；`crates/game-data/src/assets.rs`（SFX/音乐数据语义访问器）；`crates/game-core/src/sound/{state,engine,music,sfx}.rs`（SoundEngine 帧调度/音乐/SFX 状态机）；`crates/game-core/src/{sim.rs,player.rs,weapons.rs,door.rs,statues.rs,tourian.rs,enemies/{common.rs,ai.rs,dragon.rs,mellow.rs,skree.rs}}`（玩法/流程 SFX 与音乐触发、SamusHit T+2 队列）；`crates/game-platform/src/apu.rs`（`$4017` 帧序列器/4步5步/立即 Q+H/复位延迟）；`crates/game-shell/game-shell-pc/src/{lib.rs,modern.rs,main.rs}`（ToneWrite→寄存器/`AudioSink`、modern `--audio-dump/--audio-log`、开机 `$4011/$4015`）；`tools/contract/{oracle_adapter.py,schema.py}`、`data/contract/{scenarios.json,observation_map.json}`（`sfx_triggered` 事件） |
| T2/旧场景证据 | 新增自然 T2（无 provisions/fixtures）：`s6-sfx-flow` pass、`s6-bgm-flow` pass（总计 36 场景；`run.py check` 40 字段/15 事件/36 场景/0 容差，mapping `16185985…`）；T1 重采 fail(diverge) 为既有 `game_mode_changed` f18 首分歧，sfx_triggered oracle 238（57/8/173）vs modern 374（192/12/170），T1 未到结局；退出码：cargo=0、契约 pytest=28 passed/0、`run.py check`=0、`gates check`=0、`l4`=0、`all`=1、`run.py run t1`=1；`cargo test --workspace --locked` 2200 passed/0 failed/1 ignored；`gates check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1（strict_hits 0、legacy 1935 未涨）；`l4` exit0 PASS 172（Task7 读数，Task8 仅 shell/docs 未改渲染/trace）；`all` selftest 169/173（既有 numpy 3 + sidecar 0xCB96 1，非零退出如实记录） |
| 旧实现处置 | `crates/legacy-core/src/sound/**`（旧 SoundEngine/SFX 触发 hook）、`crates/game-data/src/sound/**`（旧数据访问）冻结，仅作 `--kernel legacy` 缺省路径与语义交叉参考，不再扩展；本切片不删除文件，阶段 4 统一删除。新内核无 `legacy-core` 依赖、strict 目录无 NES 地址/硬件标识 |
| 未替代范围 / 未关闭项 | 契约不新增 `music_started`、不直接观测音乐；`s6-sfx-flow` 通道占用期再次触发 route gap；标题 `IntroMusicRestart`/暂停恢复不自动 `StartMusic`/蓝门换音乐 quirk 等既有音乐语义缺口按 findings §5.2 登记；T1 any% 未到结局（无 `ending_reached`）、100% 整片回放未处置、默认路径仍 legacy（modern 仅 `--headless`）、用户看录屏与阶段 2 整体出口独立复核仍待；BUG-090 已于 2026-12-21 复核关闭（历史保留；用户试听确认音效/音乐可听、无明显卡顿或爆音）；旧 core 与既有 S3/password-justin 偏差未由 S6 修复 |
| 复核与读数 | 规格/计划 `v-spec6-s6` pass（`7144da8b`）；Task1–Task8 独立 verifier pass 并合并 master（`fcb077ab`、`957ffd63`、`c8f2d182`、`11c0a173`、`c0915efc`、`8388b849`、`885e125c`、`ff463458`）；Task9 `v-stage6-task9` **pass**（2026-12-21，findings §8.4）；Task10 S6 出口复核 `v-stage6-exit` **pass**（2026-12-21，无阻断，findings §8.5）；S6 出口通过，阶段 2 整体出口仍未达成 |

## 16. 外壳分层迁移登记（2026-12-22；Task1–6，验证/退役前）

方案与计划见 `docs/design/shell-layering-reintegration.md` 与 `docs/superpowers/plans/2026-12-22-shell-layering-reintegration.md`。截至本节记录：Task1（`game-audio-apu`，`49be5314`）、Task2（`game-app`/`SceneProjection`/`game-domain::hash`，`10b1f2f8`）、Task3（`game-contract`，`abf550f6`）、Task4（legacy 宿主迁 `game-oracle`、平台壳 PCM-only、删 `game-platform/src/apu.rs`，`6c06a8ab`）、Task5（`game-pc` modern 产品入口，`63b0902e`）已合并 master；Task6（工具/文档/门禁接线）在 `wp-shell-task6-tools` 完成并待复核/合并。Task7（100% Lord Tom TAS 对拍与用户看录屏，内部对拍不阻塞退役）、Task7b（默认 `default-members` 切 `crates/game-pc` 与阶段2出口 `v-shell-exit`；2026-12-29 已切换默认入口，`v-shell-exit` PASS）、Task8（删除旧核心/旧 leaf/整个 `game-oracle` 包、门禁切换）已执行（`28e2cdf1` 门禁/基线退役 + 删除提交 `6847cd3d`；见 `docs/superpowers/plans/2026-12-22-shell-layering-reintegration.md` Task 8 完成读数）。

| 项 | 登记 |
|---|---|
| 新职责/crate | `game-audio-apu`：APU 状态机/PCM `AudioRenderer`（由 `game-platform` 迁出，Task1）；`game-app`：`SimSession`/`ModernDriver`/共享 `Script`/TAS parser/`SceneView`（Task2）；`game-contract`：manifest 唯一实现、现代观察器/无头采集 runner/二进制/音频 WAV+log/截图（Task3）；`game-pc`：modern-only 产品入口（窗口/无头/脚本/TAS/音频；Task5）；`game-oracle`：迁移期 legacy 宿主（CoreDriver/legacy script/contract/apu_dump，bin 名仍 `game-shell-pc`，复用 `game-contract::manifest`；Task4）；`game-shell-pc`：仅平台库（窗口/输入/帧钟/PCM 音频/WAV，仅依赖 `game-platform`+`minifb`；Task4）。 |
| 依赖与门禁 | `dependency-direction` 机械检查组合根矩阵（仅 `game-contract`/`game-pc`/`game-oracle` 可依赖具体后端；`game-app` 无后端含 dev/build/target/package 别名；唯一组合根边的负向 fixture 11 项 selftest）；`architecture-boundary` strict 目录扩至 `game-app`，`game-platform/src/apu.rs` 删除后 shell/apu 旧额度清零（legacy_hits 1511 baseline 545，存量其他目录未涨）；`data/status/layer-ledger.json` 记录 16 个 crate 层/证明；根 `default-members=["crates/game-oracle"]`（Task7b 前保持 legacy 回退）。 |
| 音频/工具接线（Task6） | `tools/audio_gate.sh` 扩 `--kernel legacy|modern`：legacy 保留 3 条断言（`region_bgm`/`jump_sfx`/`item_bgm_return`）与读数；modern 4 条音频断言（同 id 兼容窗口 + `provisions_bombs`）+ 1 条 manifest 断言（`s2-s1-bombs` f805 `player.gear=17`、f811 rolling、f810 `player_bomb_placed`），经 `game-contract` 无 `--poke`/`--start-*`。`tools/contract/run.py` modern→`game-contract`、legacy→`game-oracle --bin game-shell-pc`（Task3/4 完成）；`tools/parity.py audio --kernel` 支持透传。文档入口（README/quickstart/`docs/spec/presentation-contract.md`/`docs/design/parity-pipeline-contract.md`）按新二进制与契约 `emitter.tool` 兼容标识更新。 |
| 当前仍保留/未退役 | 无旧核心/旧 leaf/旧 `game-oracle` 包（2026-12-29 Task 8 已删除 `crates/legacy-core/**`、`crates/game-leaf/**`、`crates/game-oracle/**`）；`game-shell-pc` 仅剩平台库（依赖 `game-platform`+`minifb`）；`tools/` 历史 findings 中的旧 `game-shell-pc` 命令为历史证据不改写；默认入口 `game-pc`/modern，`tools/contract/run.py` 仅支持 modern（`--kernel legacy` 显式报错退役）；保留 FCEUX harness（`oracle/`、`tools/fceux_*`、`shots_fceux/gen4`）、`rom/`、`movies/`。 |

阶段 2 出口按 D8 已达成：Task7b 默认切换完成（`fd2e6187`）与 `v-shell-exit` 独立复核 PASS（功能用例覆盖主要玩法 + 人看录像=部分观看待确认；残留 known-gap 7/8/11/12/13/20 登记不阻塞）；Task8 旧核心退役已执行（`28e2cdf1` 门禁/基线 + 删除提交 `6847cd3d`）。Task7 100% Lord Tom TAS 仅内部对拍，不作为退役硬前置。【2026-12-29 更正】

> 【2026-12-26 更正：用户 m11771 裁定 A】Task7 验收通关改走无 bug 路线；100% Lord Tom TAS 仅作内部对拍/机制验证输入（不得用 `docs/bug-ledger.md`「验收禁用技巧索引」glitch）。

> 【2026-12-29 更正（verifier-retirement 复核 fail 后修订计划）】Task 7b/8 按 D8（用户 m31185）修订：验收出口=功能用例覆盖主要玩法 + 人看录像，不再要求无 bug 路线通关到结局；Task 7b 需同时把 `tools/contract/run.py` 默认 kernel 切 modern（保留显式 legacy 回退）；Task 8 增补 `proof-checks`、`routine-inventory`（先清理 legacy-core override）、`trace-diff`/`visual-diff` 退役与 `rust_test_count` 的 `baseline retire` 单独门禁提交、`Cargo.lock` 重新生成、全部工具消费者（含 `playable_door_smoke.sh`/`audio_gate*.sh`/`door_entry_repro.sh`/`sem_baseline.py`/`test_contract_run.py` 等）与 `data/status` 台账处置。用户本轮裁定：残留真差 known-gap 7/8/11/12/13/20 登记为 known-gap、退役后继续修，不阻塞退役；13 条录像用户只看过部分，验收记录保留待确认，不登记「人看录像通过」。

## 17. 去 NES 保真架构债清理（2026-12-30；D0.1/D0.2）与 Task 1 退役/改名清单

> 【2026-12-30；依据 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md` §6 Task 0/Task 1】用户 m46965/m47143/m47164 决定放弃 NES 保真兼容、清理为保真背负的架构债。以下为 Task 1 治理清单的落地登记。

| 项 | 登记 |
|---|---|
| `game-engine` 并入 `game-core`（D0.1，`c89ca8ba`） | `crates/game-engine/src/{camera,mode,viewport}.rs` → `crates/game-core/src/`；`crates/game-engine/src/map.rs` 并入 `crates/game-core/src/map.rs`（后于 D0.2 拆 `minimap.rs`）；app/render/contract 引用改 `game_core::`；删除 crate、依赖、gate 条目、`repo-map`/`layer-ledger`/charter/gates README 同步；`game-render` 改为依赖 `game-core` |
| `game-domain` 解散（D0.2，`74ffd12d`） | 22 模块按概念并入 `crates/game-core/src`（door/elevator/scroll/world/input/hud/room/password/projectile/mode 追加；player→`player/types.rs`；modern→`player/modern.rs`；enemy→`enemies/status.rs`；sound→`sound/types.rs`；新模块 ability/event/hash/ids/item/progress/save；lib 根重导出）；全仓 `game_domain::`→`game_core::`；`PlayerSnapshot` 归 `player/types.rs`、地图投影拆 `minimap.rs` 解除 core-shape 循环（`module_scc=0`）；删除 crate/依赖/gate 条目；`docs/design/concept-ownership.md` 建立概念所有权表 |
| 待退役/改写（Task 5/6 执行，本表为起点；**2026-12-31 更正：Task 5/6 切片已落地**：`ModernRules`/双路径已删（5B `48fc2c03`），帧表已迁（5C `698ebe8d`/`2a479aeb`），`SaveSnapshotV4` 已替换（5D `1fed8ee1`/`cf2d2581`），unported 已清（5E `0f8e9437`），`gates/cli.py` 的 `l4`/`completeness-ratchet`/`bankvars` 已从 GATES/CLI 退役（6 `9d93cb31`），coverage 更名/`assets-manifest`/`asset-pack` 已改内容包口径（6 `53e84e04`）；以下旧账本清单为历史起点，待逐项归档核查） | `data/contract/{observation_map.json,scenarios.json,tolerances.json}`（43 字段/15 事件/84 场景）；`data/scenarios/phase1-modern-actions.script`（转为现代功能脚本）；`data/status/{completeness_matrix,coverage_ledger*,l4_*}`；`docs/spec/acceptance-paradigm.md` 保真期条目；NES 形状测试（`crates/game-core/src/{room,content,map,scroll,world,elevator}.rs`、`save.rs` v1/v2 迁移等；`player/sim` 的 `modern_rules` 开关/测试已于 2026-12-31 Task 5B `48fc2c03` 退役）；`gates/cli.py` 的 `l4`/`completeness-ratchet`/`bankvars` 等（逐项单独 commit 写基线影响）；`crates/game-render-nes/src/lib.rs:48` `unported!` 清理并定义替代行为 |
| 合法保留边界（不退役） | `game-data` + `pack-tool`（内容解码/转换，`game-data` 保持独立不依赖 `game-core` 以免循环）；`game-render`+`game-render-nes`（呈现契约/后端）；`game-audio-apu`（音频后端）；`game-platform`+`game-shell-pc`（平台壳）；`game-app`/`game-contract`/`game-pc`（装配/测试台/入口）；`rom/`（数据源 sha256）、`reference/seed`/`refs/`（取证/参考）、`oracle/`+`tools/fceux_*`（内容取证/历史证据，非验收门） |
| 文档更正 | `AGENTS.md` D2/D3/D4/D6/D7/D8、§1、§5、§6；`docs/spec/acceptance-paradigm.md` 顶部新范式；`docs/design/modern-rewrite-charter.md` 顶部等价口径更正；`docs/design/modern-engine-capability-backlog.md` §1/§6/§9 与 §10 待实现项；`docs/superpowers/plans/2026-12-30-modern-map-16px.md` 状态=待实现项及旧保真前提；`docs/spec/mzm-concept-alignment.md` 顶部恢复 RoomDefinition/RoomGraph 说明 |
