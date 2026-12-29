# 阶段 2 切片 S5 流程与叙事 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在完成 S4 的新内核上实现阶段 2 S5：标题/菜单/Continue/密码流程、死亡→GameOver→密码显示/重新开始、WaitTimer 240 帧冻结、Kraid/Ridley Boss、Tourian（Rinka/Zebetite/MotherBrain/玻璃/EndTimer/逃逸电梯）、EndGame/ChooseEnding/SamusAge/Restart、契约支持与 S5 T2/T1 证据；按独立复核通过后再实施。

**Architecture:** `game-domain` 增加纯语义密码 codec/校验/恢复数据与 `EndingReached`/`PasswordSubmitted` 事件；`game-rules-nes` 扩展 `TitleFlow`/新增 `password`/`tourian`/`ending` 语义模块，在 `Sim` 相位中接入流程服务态、WaitTimer、Boss/Tourian 与结局，用语义进度替换 S3/S4 的 fail-loud 桩；`game-shell-pc` modern observer 支持既有 `flow.*` 字段与 2 个事件及 5 个 `world.*` 字段；旧 `game-core` 只作证据参考，不得依赖或复制。

**Tech Stack:** Rust（workspace：`game-domain` 零依赖、`game-data` 零依赖、`game-rules-nes` 只依赖前两者）；Python 3 契约工具 `tools/contract`；FCEUX 2.2.3 oracle；gates 门禁。

**Spec:** `docs/spec/stage5-slice5-flow-narrative.md`（须先经独立规格/计划 verifier pass，之后方可开始 Task 1 实现）。

**Global Constraints:**
- 不修改 `crates/game-core/**`、`gates/**`、比较器阈值/白名单、既有契约字段语义；不新增 provisions/fixture 绕过自然路径。
- strict 目录（`game-domain/src`、`game-rules-nes/src`、`game-render/src`）禁 NES 标识符/地址字面量/env hook；地址只在契约适配器/oracle/旧 core 对照与测试证据出现。
- 每 Task 独立分支（`wp5-taskN-...`）、TDD（先失败测试）、`python3 gates/cli.py check`、独立只读 verifier pass 后 ff-only 合并 master；不使用 `git stash`/裸 amend；提交用文件级 pathspec；基线 `rust_test_count` 只升不降。
- 既有 31 场景（29 旧含 T1 + 2 S4 T2）与 S1–S4 行为不回归；既有缺口（S3 两项时序偏差、S4 `s4-red-door`）保持登记；不伪造 S5 T2/T1 通过。
- 所有规则以 `docs/spec/stage5-slice5-flow-narrative.md` 与 A/B 证据为准；规格 §10 待核对项实施前先核对 asm/旧规格/场景并记录，不猜测。
- 不实现 S6 音频（只记语义请求）；不作为像素/文本冻结（L4 smoke + 人看录屏按 m41866）；不进入 S5 之外的阶段 2 整体出口（T1 到结局只能按 §6 实测记录/缺口登记）。

**Review Focus:**
- 标题启动时序/TitleRoutine 投影（255→0→1→2→3→4→27→22→game f351）不回归；服务态菜单/Continue/密码输入/校验/显示/恢复的状态与帧语义，`flow.mode` 密码屏仍为 title；密码无效保留输入+120 帧错误计时，有效恢复装备/能量罐/导弹罐/历史/区域/雕像/年龄，NAR/Justin 特例与 quirk（`UniqueItemSearch`/`ChooseEnding` 只查 +2 等）按证据保留。
- 死亡→GameOver 链路（25+40+40 帧、MBStatus==$0A 跳过 40 帧直接 PrepareGameOver）、`$1C→$19` 160 帧 GAME OVER→`$1A` DisplayPassword→WaitForSTART→有效/无效提交；`password_submitted` 只在离开 `TitleRoutine=$19` 且目标 `$18`/GameMode=0 时按 oracle 检测器产出；自然 `$19→$1A→CheckPassword` 路径预期不产出该事件，Task7 以合成状态帧单测覆盖检测器。
- WaitTimer 240 帧冻结世界但保留 FrameCount/Timer3/RNG/输入采样，起止帧精确且不重复/不丢失；PowerUpDelayFlag/MiniBossKillDelayFlag 消费一次；既有 S4 拾取 `ItemCollected`/HUD 不回归。
- Boss Kraid/Ridley AI/弹幕/伤害/生成门/击杀 +75/延时；Tourian 特殊项、AreaRoutine 顺序、MotherBrain 11 态/32击/碰撞/闪烁、Zebetite 8发/64帧自愈、玻璃 `$98` 仅导弹 3×2、EndTimer BCD/32帧警报/归零/逃逸无敌/四守卫、`$8F` 电梯触发结局；D4 quirk 保真。
- EndGame 7 段推进条件/计时/`ChooseEnding`/`SamusAge`/`JustInBailey`/Restart 清密码与历史→InitializeGame；结局文本/VRAM/像素明确不作冻结验收。
- 契约 modern `flow.*` 3 字段+2 事件+5 `world.*` 字段编码、mapping_version 重算、scenario 观测边界、旧场景不回归；未覆盖的 T2/T1 显式登记缺口。
- 无全局 mem 对象/无 NES 地址泄漏到领域类型；S5 边界 fail-loud 桩在实现前保留、实现后删除对应注释；事件顺序和确定性（固定 RNG）。

## File Structure

**Create**
- `crates/game-domain/src/password.rs` — `PasswordChars`/`PasswordBytes`/`PasswordData`/`PasswordValidation`/`PasswordCodec` 纯语义（字符表/网格/校验/NAR/18 字节位域/年龄/雕像位）
- `crates/game-rules-nes/src/password.rs` — 密码输入状态、5×13 网格、错误计时、显示/导出/恢复应用（调用 domain codec）
- `crates/game-rules-nes/src/tourian.rs` — `EndTimer`、`MotherBrainState`、Zebetite/Rinka 语义状态与逃逸无敌
- `crates/game-rules-nes/src/ending.rs` — EndGame 7 段、`ChooseEnding`、`SamusAge`、`EndingRank`、Restart
- `crates/game-rules-nes/src/enemies/{kraid.rs,ridley.rs}`（或 `boss.rs`）— Boss AI/弹幕/动画状态
- `docs/findings/stage5-slice5-flow-narrative.md`
- `docs/superpowers/plans/2026-12-20-stage5-slice5-flow-narrative.md`（本文件）
- 新增场景输入 `cases/s5-*.txt`（仅 Task8 实测需要时；不伪造）

**Modify**
- `crates/game-domain/src/{lib.rs,event.rs,mode.rs}`（导出，`GameEvent::EndingReached/PasswordSubmitted`，如需 Mode 辅助方法）
- `crates/game-rules-nes/src/{lib.rs,flow.rs,sim.rs,player.rs,room.rs,weapons.rs,enemies/ai.rs,enemies/mod.rs,enemies/state.rs,enemies/metroid.rs}`
- `crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`（`OBSERVED_FIELDS`/`supported_field`/`supported_event`/`events_json`/`state_json`）
- `data/contract/{observation_map.json,scenarios.json}`、`tools/contract/{oracle_adapter.py,schema.py}`（仅必要映射/字段编码）、`tools/tests/test_contract_*.py`
- `docs/spec/{stage5-slice5-flow-narrative.md,boss-ai-tables.md,tourian-endgame.md,ending-routine.md,core-state-machine.md,player-death-chain.md,game-progress.md,tourian-gate.md}`（仅实际核对后的日期更正/引用）
- `docs/spec/{presentation-contract.md,modern-kernel-foundation.md}`（新字段/验收记录）
- `docs/design/{legacy-retirement-ledger.md,modern-rewrite-development-plan.md}`（Task9/10 收口）
- `docs/bug-ledger.md`（只有证据充分的新 quirk/既有 BUG 引用；不修 Stage A quirk）

---

### Task 1: 密码/流程领域模型与事件（纯逻辑、TDD）

**Files:** 新建 `crates/game-domain/src/password.rs`、修改 `crates/game-domain/src/{lib.rs,event.rs}`；测试随实现（单元/属性/已知向量）。

**Task 1 接口:**
- `PasswordChars([u8; 24])`：字符索引 0..=63；`PasswordBytes([u8; 18])`；`PasswordData { unique_item_bits: [u8; 8], area: u8, gear: u8, missiles: u8, samus_age: [u8; 4], just_in_bailey: bool, kraid_status: u8, ridley_status: u8 }`（字段以旧密码位域语义为准；Task1 核对 bit 顺序并把结论写入单测注释）。
- `PasswordCodec::{consolidate(&PasswordChars)->PasswordBytes, checksum(&PasswordBytes)->u8, scramble(&mut PasswordBytes), unscramble(&mut PasswordBytes), validate(&PasswordChars, nar_active: bool)->PasswordValidation, encode(&PasswordData)->PasswordChars, decode(&PasswordChars, nar_active: bool)->PasswordValidation}`；`consolidate` 每 4 字符 3 字节（b0/b1/b2 公式按 `docs/spec/core-state-machine.md`/旧 core 参考与 asm 取证）；`checksum` 为 PB[0..=16] 和；`scramble`/`unscramble` 128-bit 旋转，轮数 PB[16]（0→256），互逆；`validate` 在 NAR=@false 且前 16 字符命中 NAR 表时返回 `NarPassword(data)`（跳过 unscramble），否则 unscramble 后与 PB[17] 比较。
- 字符表/5×13 网格布局/NAR 串常量：从 `refs/m1disasm/SRC/prg0_title.asm`/旧 core 的 A 级证据移植为语义常量，单测记录来源与预期向量（字符表不得来自猜测）。
- `GameEvent::EndingReached { ending_kind: u8 }`、`GameEvent::PasswordSubmitted { accepted: bool }`；`GameEvent` 变体数量/映射与契约 EVENT_ORDER 保持一致（内部枚举顺序不等于事件 rank 时由 Sim 排序）；不改既有事件语义。
- 不读物理内存、不依赖 platform/game-data；可选纯函数 `SamusAge`/`EndingRank` 若放 domain 需在 Task6 前仅定义语义，不在本 Task 引入 Sim 状态（避免跨任务耦合）。

**Task 1 步骤:**
- [x] 分支 `wp5-task1-domain-password`；先写失败单测：字符表往返、consolidate 分组边界（24→18）、checksum 和溢出、scramble/unscramble 0/1/255/256 轮互逆与已知向量、NAR 校验、NAR 已激活行为、无效密码、Justin Bailey 密码预期解码字段（item bits/area/gear/missiles/age/just_in_bailey/雕像）、`PasswordChars` 输入边界；`GameEvent` 新变体构造/映射测试。
- [x] 实现 domain 类型与算法（证据注释指 m1disasm/旧 core 核对快照 `f922c960`）；确保 strict 目录无 NES 地址字面量。
- [x] `cargo test -p game-domain` 全绿（62 passed）；`cargo test --workspace` 全绿（2031 passed/0 failed/1 ignored）；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（rust_test_count 基线 2020→2031，历史留痕）；独立 `v-stage5-task1` 复核 **verdict=pass 无阻断**（算法/位域/事件/NAR/门禁抽检；非阻断建议已处理 API 注释与网格钳位测试）；pass 后提交 `feat(domain): 阶段2 S5 Task1 密码语义模型与事件`，ff-only 合并 master，删分支。

### Task 2: 标题/菜单/Continue/密码输入与恢复

**Files:** `crates/game-rules-nes/src/{flow.rs,password.rs,sim.rs}`（新增 `password.rs`，扩展 `flow.rs` 的 `TitlePhase`/服务态与 `Sim` 接线）、`crates/game-rules-nes/src/lib.rs`；`crates/game-rules-nes/src/player.rs` 仅暴露所需语义读写；测试。

**Task 2 接口:**
- 保留既有 `TitlePhase` 8 相位及 boot 时序（7/7/3/2/207/2/…）与 `s1-title-start` f351 进 game；新增服务语义（可采用扩展枚举/附加 `StoryFlow` 状态机，保持旧相位行为可测）：
  `StartContinueScreen(0x15/0x1B)`, `ChooseStartContinue(0x16)`, `LoadPasswordScreen(0x17)`, `EnterPassword(0x18)`, `DisplayPassword(0x19)`, `WaitForStart(0x1A)`, `GameOver(0x1C)`, `Ending(0x1D)`；`TitleRoutine` 投影值与旧表一致（启动哨兵 255 保留）。
- `PasswordInputState { chars: PasswordChars, cursor: u8 (0..24 槽), grid_row: u8, grid_col: u8, error_frames: u16 }`；`enter_password` 处理 START/A/B/D-pad 边沿（24 槽回绕、5×13 网格回绕）、`validate_input`：无效→`error_frames=120`（Timer3=$0C 等价）并保持 `$18`，有效→返回 `PasswordData` 进入恢复路径；`DisplayPassword` 计时到 0 调 `PasswordCodec::encode` 展示→`$1A`；`WaitForStart` START→`validate_input`（有效进游戏，无效回 `$18` + 错误计时）。
- 恢复路径 `PasswordRestore`：把 `PasswordData` 应用到新游戏的 `Player`/`ItemHistory`/`ProgressState`/世界（装备位、能量罐计数≤6、导弹罐每个+5 封顶、当前导弹、血量上限 0..=9999 四位 BCD（恢复不设满血，SamusInit 置初始 health=300，见 spec R5.2 2026-12-20 更正）、JustInBailey、InArea→按区起点/房间装载、SamusAge、雕像位，以及 MotherBrain 惩罚位按旧 asm 核对后的语义）；新游戏（START）走既有清空/初始状态路径并设 `JustInBailey=false/area=Brinstar/gear=0/...`；位置/进入过渡复用现有进入游戏流程。
- `flow.mode` 投影：Title/密码/GameOver 屏→title，游戏期间→game，结局→ending（由 TitleRoutine==0x1D 判断）；游戏期 `TitleRoutine` 保留离开值（启动路径为 `$16`）；不新增 `Mode::Password` 对外值。
- `TitleFlow`/`Sim` 在标题轴每帧推进服务态并输出 `game_mode_changed` 派生所需状态；`PasswordSubmitted` 事件在本 Task 可仅内部保留状态供 Task7 投影，按 oracle 规则（离开 `$19` 且目标 `$18`/GameMode=0）建语义检测函数，不凭空多事件。

**Task 2 步骤:**
- [x] 分支 `wp5-task2-title-password`；先写失败测试：服务态投影（15/16/17/18/19/1A/1C/1D）与 `TitleRoutine` 值；START/SELECT 选择与 Continue 切换（边沿不重复）；EnterPassword 24 槽 A/B/dpad 回绕与网格、错误 120 帧保持/输入保留、有效校验进恢复；DisplayPassword 计时到 0 生成 24 字符+WaitForStart；WaitForStart START 有效进游戏/无效回 `$18`；PasswordRestore 正确设置装备/能量罐/导弹/血量初始化语义（非满血）/历史/区域/雕像/年龄；新游戏 START 清状态；NAR/Justin Bailey 路径；TitleFlow 启动时序回归（booting f1–7..f351 game）。（按 oracle 更正：密码恢复不设满血，SamusInit 初始 health=300；MaxMissiles 保留 carry quirk，见 spec §4.2 2026-12-20 更正）
- [x] 实现并接入 `Sim`（含标题轴每帧 `flow.tick` 扩展、`pending_mode_switch`/进入过渡、密码恢复后的房间装载）；确保 strict 无 NES 地址/标识符；`cargo test --workspace` 全绿、`gates check`（基线只升）、既有 S1/S2/S4 标题/启动场景不回归。
- [x] 独立 `v-stage5-task2` 复核（服务态/输入边沿/恢复语义/TitleRoutine 投影/状态归属/既有行为）；三轮只读复核 **verdict=pass 无阻断**（首轮 4 阻断→二轮 2 阻断→三轮 pass；非阻断建议/潜在偏差登记 Task3 注意），pass 后提交、ff-only 合并 master、删分支。

**Task 2 读数（2026-12-20）：** `cargo test --workspace --locked` 2050 passed/0 failed/1 ignored（日志 `/tmp/s5_task2_cargo_fix3.log`）；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1、strict_hits=0、基线 `rust_test_count` 2031→2050（含首轮复核修复 2048、二轮复核阻断修复 2050：`/tmp/s5_task2_check_fix3.log`、`/tmp/s5_task2_baseline2.log`）；新增 `crates/game-rules-nes/src/password.rs` 与 `flow.rs`/`sim.rs`/`world.rs` 接线，自然输入 `cases/case-password-justin.txt` Sim 2600 帧实测：f503 TitleRoutine=23、f504=24、f1190 area=1、f1196 `game_mode_changed`、f2600 health=300/x=128/y=110/gear=7F/missiles=255/max=205/tanks=5/age=[255;4]/JIB/雕像 129,130 与 oracle 一致，且无 `password_submitted` 事件（合法密码直达）。配套 spec R5.2 更正（恢复不设满血、carry quirk、NAR 会话级不清新游戏、密码显示种子先步进再读低 4 位）；独立子agent `v-stage5-task2` 首轮 fail 4 阻断已修、二轮 fail 2 阻断（NAR 立即丢失、seed 少一次 RNG 步进）已修、三轮复核 **verdict=pass 无阻断**。

### Task 3: 死亡→GameOver→密码显示/重开与 WaitTimer 240 帧

**Files:** `crates/game-rules-nes/src/{sim.rs,flow.rs,password.rs,player.rs}`、`crates/game-rules-nes/src/pickup.rs`（替换即时消费延时旗）、`crates/game-rules-nes/src/enemies/common.rs`（MiniBoss 延时旗消费契约）；测试。

**Task 3 接口:**
- `WaitTimerState { frames_remaining: u8, next: MainStage }`（`MainStage::{GameEngine, PrepareGameOver}` 语义）；在 GameEngine 相位尾检测 `PowerUpDelayFlag`/`MiniBossKillDelayFlag`（任一非零）→清除两旗、设置 24（每 10 帧减 1→240 帧）与 NextRoutine=GameEngine，进入 WaitTimer；WaitTimer 期间跳过世界/玩家/敌人/门/弹幕/道具/碰撞/雕像/滚动更新，但保持 FrameCount 递增、Timer3 每 10 帧递减、RNG 每帧步进、输入采样；到点回 GameEngine。延时旗非零仅触发一次，不叠加/不丢；S4 `consume_power_up_delay` 不再即时 consume。
- 死亡：保留 S1 25 帧爆炸/40 帧 Dead2/死亡免疫/击退；Dead2 结束：若 `MotherBrainStatus == 0x0A` → 跳过 40 帧等待，立即 `PrepareGameOver`（仍进入 GameOver/密码流程，不是结局）；否则 `SetTimer($04,x=4)` 启动 40 帧 `WaitTimer` 后进入 `PrepareGameOver`；`PrepareGameOver` 使标题轴 `$1C` GameOver，该例程立即把 TitleRoutine 设为 `$19` 并设 Timer3=$10（160 帧 GAME OVER 展示），计时归零后 `$19` 显示密码→`$1A` WaitForSTART（与 Task2 服务态衔接）。GameOver 后 `InitializeGame`/WaitForSTART→有效密码→新状态恢复；死亡后的 `Outcome::GameOverRequest` 语义保留/供 shell 观察（按现有 S1 测试兼容处理并记录）。
- `MainStage`/`TitleRoutine` 语义投影供契约/事件使用；本 Task 同时实现游戏内暂停与进密码流程（GoPassword 不设 Timer3，按残留值处理 DisplayPassword 等待）：`GameEngine` 收到 START 边沿→`PauseMode`（冻结世界/玩家/敌/门/弹幕/道具/碰撞，仅推进 FrameCount/Timer3/RNG/输入采样），`PauseMode` 再收到 START 边沿→回 `GameEngine`；`PauseMode` 中 Joy2 `A+UP` 同按且 `EndTimer` 高字节 `== $FF`（计时未启动；逃逸计时中禁止退出）→`GoPassword`（清 `GamePaused`、写 `TitleRoutine=$19`、`BankSwitchPending=1`、`SilenceMusic`、ScreenOff），帧界切回标题轴并进入 `DisplayPassword`（与 Task2 服务态衔接）；死亡/`WaitTimer` 期间不接受暂停/GoPassword（按旧 MainRoutine 条件），与原版 E11–E13 一致并在测试中锁定。
- 事件：`GameModeChanged` 在标题↔游戏↔结局切换时发出；`PasswordSubmitted` 按检测规则（离开 `$19` 目标 `$18`/GameMode0）在本 Task 状态机产生内部事件；不改变 S1 `PlayerDied` 语义。

**Task 3 步骤:**
- [x] 分支 `wp5-task3-gameover-wait`；先写失败测试：WaitTimer 从拾取帧下一帧起冻结 240 帧（玩家不动/敌人不动/门不更新，但 frame_count/RNG/Timer3 推进），到期恢复 GameEngine；MiniBossKillDelayFlag（Kraid2/Ridley4）同样触发且两旗仅消费一次（连续拾取/击杀不重复进入）；死亡动画→40 帧→GameOver 标题轴→`$1C`→160 帧→`$19`→`$1A` 的完整状态序列与计时；`MotherBrainStatus==0x0A`（仅由逃逸超时/TimeBombExploded 设置，注意合成前提）死亡跳过 40 帧直接 PrepareGameOver（仍 GameOver 非结局）；`WaitForSTART` START 有效恢复游戏、无效回 `$18`；`GameEngine` START→`PauseMode`、`PauseMode` START→`GameEngine`、PauseMode 中 Joy2 A+UP 且 EndTimer 高字节==$FF（未逃逸）→`GoPassword`（TitleRoutine=$19 转标题轴，GoPassword 不设 Timer3、`$19` 按 Timer3 残留值决定等待/立即显示，测试锁定该 quirk；EnterPassword/DisplayPassword/WaitForSTART 复用 Task2）；WaitTimer/死亡期间暂停/GoPassword 不触发；S1 既有死亡测试/Outcome 兼容；事件派生符合 oracle 规则。
- [x] 实现并测；`cargo test --workspace`/`gates check`/既有场景回归；独立 `v-stage5-task3` 复核（WaitTimer 排他范围、帧序、死亡与 GameOver 帧计、MB==$0A 跳过 40 帧直接 GameOver 的分支、S1 兼容、无重复/RNG 计数）；pass 后提交、ff-only 合并、删分支。

**Task 3 读数（2026-12-20，含 verifier 修复）：** `cargo test --workspace --locked` 2059 passed/0 failed/1 ignored（日志 `/tmp/s5_task3_cargo3.log`）；`cargo test -p game-rules-nes --lib` 408 passed；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1、strict_hits=0、基线 `rust_test_count` 2050→2059（`/tmp/s5_task3_baseline3.log`、`/tmp/s5_task3_check3.log`）。新增 9 个 Task3 测试（WaitTimer 240 帧/冻结/到期；死亡 40 帧→PrepareGameOver→GameOver→$19 160 帧→WaitForStart；MB==$0A 跳过 40 帧；Pause START 同 tick 恢复；GoPassword 需 Joy2 A+UP 且 EndTimer=$FF；WaitTimer 忽略输入；`password_submitted` 内部边沿；password display 残留计时等待；START+Joy2 同拍进 GoPassword）；`InputFrame` 增 `player2`。独立子 agent `v-stage5-task3` 首轮 **fail**（B1 WaitTimer/死亡→PrepareGameOver→BankSwitch 三拍被压成一拍、B2 GoPassword 拍未写 `TitleRoutine=$19` 可与 GameMode=game 共存；非阻断 N1 DisplayPassword 未按 Timer3 残留等待、N2 START+Joy2 同拍应直接 GoPassword），已修复：新增 `pending_prepare_game_over` 与 `pending_title_switch` 两阶段，`prepare_game_over` 改为 PrepareGameOver 拍只设 routine28/待切换、下一 BankSwitch 拍切 Title 且 Game 下 routine28 存在一拍；GoPassword 拍 `begin_password_display(0)` 设 routine25、下一拍切 Title；`begin_password_display(delay)` 支持 Timer3 残留（Task5 接全局 Timer3，缺口登记在 spec/计划注释）；START+Joy2 同拍直接入 GoPassword 队列；测试断言更新为新帧序。场景回归：`s1-title-start` pass(match)、`s4-item-pickup` pass(match)；`password-justin` 因 modern 尚未支持 `flow.title_routine`（Task7 既有缺口）无法 capture-impl，Sim 既有 `password_justin_case_restores_norfair_at_oracle_frames` 通过。复核状态：独立子 agent `v-stage5-task3` 首轮 fail（B1/B2 帧序、N1/N2 非阻断），B1/B2/N1/N2 修复后复验 **verdict=pass 无阻断**；验证读数：`cargo test -p game-rules-nes --lib` 408 passed/0 failed、`cargo check --workspace --all-targets` 通过（子 agent 只读复核，未重跑 capture/compare）。留待 Task5：`TitleFlow::begin_password_display` 参数单位是帧，接入全局 Timer3 时需按 `Timer3*10` 换算。

### Task 4: Kraid 与 Ridley Boss AI、生成门与击杀结算

**Files:** 新建 `crates/game-rules-nes/src/enemies/{kraid.rs,ridley.rs}`（或 `boss.rs`），修改 `enemies/{ai.rs,mod.rs,state.rs,common.rs}`（替换 is_boss Unsupported、Lint/Nail/Fireball 路由、伤害/碰撞/击杀结算对接 S4 `ProgressState`/`MiniBossKillDelayFlag`）、`sim.rs`（Boss/弹幕更新相位、Hit/Sam 碰撞）；测试。

**Task 4 接口:**
- `run_ai` 对 `Kraid/KraidLint/KraidNail/Ridley/RidleyFireball` 路由到语义 `kraid/ridley` 实现；不得返回 `Unsupported`（或保留为非 Boss 的未实现 fail-loud 由测试清单约束）。
- 数据表/AI 常量集中在 `game-data` 或 `game-rules-nes` 语义表（禁 strict 地址/位布局）；行为与数值以 [boss-ai-tables.md](../../spec/boss-ai-tables.md) A/B 级表为准：Kraid hp=0x60/type=0x48、Ridley hp=0x8C/type=0x49、tough bit6、迷你 Boss 伤害（导弹-4/波束-2/其它-1）、发射周期/counter $80/$60、Lint/Nail/Fireball 槽/速度/动画/32px 自删/满槽溢出 quirk（Ridley 全槽 `inc KraidLintCounter`）/`@remove` 顺序 quirk、接触伤害与无敌/受击反馈。
- Boss 生成门沿用 S4：仅在 `ProgressState.is_defeated(kind)==false` 时生成，正常生成置 `kraid_ridley_present`；击杀 LDD75 写状态、`MiniBossKillDelayFlag`（area&0F: Kraid2/Ridley4）、`AddToMaxMissiles(75)` 封顶 255（不得重复）；死亡动画/移除/掉落（若适用）沿用 S4 CommonDeath/爆炸/敌槽语义；延时由 Task3 WaitTimer 消费。
- 玩家武器/弹幕对 Boss 的碰撞、伤害、过关/清弹；S1–S4 既有敌人行为/相位/RNG 不改变（新增 RNG 消费按 asm 校验并记录）。
- 不在本 Task 实现 MotherBrain/Zebetite/Rinka/结局；Tourian 特殊项仍由 Task5 接入。

**Task 4 步骤:**
- [x] 分支 `wp5-task4-bosses`；先写失败测试：生成门（未击败生成/已击败跳过/present 仅正常生成置位）；Kraid/Ridley 初值 hp/type/tough/伤害表/每武器伤害（导弹/波束/其它）与无敌/受击/Flash；Kraid/Ridley 攻击周期计数器/发射数/停 $80 帧（按表值）、Lint/Nail/Fireball 槽上限/生成/消失/满槽 quirk、`@remove` 旧 type 查表 quirk；Ridley 全槽 `KraidLintCounter` 增加；Boss 接触伤害；击杀→ProgressState 写 Kraid=1/Ridley=2、延时旗 2/4、+75 封顶不重复、敌槽清/后续 WaitTimer（Task3 可用占位/集成）；S3 非 Boss 场景回归。
- [x] 实现；`cargo test --workspace`/`gates check`；strict 无地址字面量；独立 `v-stage5-task4` 复核（表值证据、周期/槽/伤害、quirk 保真、相位/RNG、无旧 core 依赖）；pass 后提交、ff-only 合并、删分支。


**Task 4 读数（2026-12-20，含 verifier 修复）：** `cargo test --workspace --locked` 2071 passed/0 failed/1 ignored（日志 `/tmp/s5_task4_cargo2.log`）；`cargo test -p game-rules-nes --lib` 420 passed；`python3 gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1、`strict_hits=0`、基线 `rust_test_count` 2059→2071（`/tmp/s5_task4_baseline2.log`）。实现：`boss.rs` 新增 Kraid/Ridley/Lint/Nail/Fireball 语义 AI；`EnemyPool.boss_counters`（Kraid Lint/Nail、Ridley Fireball）与 `reset_boss_counters`；`run_ai` 接收整组敌槽与 BossCounters，Boss 分支接 `boss::run_boss_ai`；`movement_delta_for_slot`、`draw_enemy_state` 可见性、`sim.rs` 重开/密码恢复清计数；测试新增 12 项（发射周期/帧门、槽位/回滚、Ridley 满槽 quirk、弹体移除/恢复、Lint 移动/碰撞/半速/不可见、Ridley Fireball 32px/朝向/轴位、攻击周期与生成门相关既有 S4 测试回归）。独立子 agent `v-stage5-task4` 首轮 **fail**：B1 `common_jump_0e` 的垂直轴向误取 L977B bit6，按 asm 应取 bit7（`LoadTableAt977B` 的 `asl` carry→`ror` 写 data05.bit7）；B2 `enemy_bg_collide_or_apply_speed` 在 ApplySpeed 失败时误写回部分坐标，按 asm 失败跳 `RemoveEnemy` 不写 Temp；非阻断：Kraid/Ridley 计数器零值在 `frame&2` 门时未先写回初值（N1）、未实现 0xFA–0xFE 移动串控制字节（N2，本 Task 不可达）、Boss 专项测试缺口（N3）。修复：`common_jump_0e` 改 `facing & 128 != 0`；BG 碰撞仅成功时写回坐标；两处发射计数零值在帧门前写回初值 128/96；新增测试 `ridley_fireball_uses_vertical_facing_axis_bit7`、`kraid_lint_apply_speed_failure_does_not_commit_partial_position`、`boss_counters_store_reset_value_even_on_frame_gate`；子 agent 复验 **verdict=pass 无剩余代码阻断项**（仅 N1 测试有效性建议，已改为直接调用 BG 碰撞路径覆盖 Y 成功/X 失败纵向失败场景；N2 记为已登记缺口；N3 基线已更新）。场景回归：`s3-enemy-activate-kill` pass(match)、`s3-skree-mellow` pass(match)、`s1-title-start` pass(match)、`s4-item-pickup` pass(match)。限制：未运行 FCEUX oracle / S1–S4 全量差分 trace；`trace-diff` 为已知 TOLERATED（0 字节旧缓存）。

### Task 5: Tourian 特殊项、Rinka/Zebetite/MotherBrain、玻璃、EndTimer 与逃逸

**Files:** `room.rs`（type5-8 特殊项/玻璃记录语义）、新建 `tourian.rs`、`enemies/{ai.rs,metroid.rs}`（Rinka/Cannon/MB 行为与 metroid Tourian 分支）、`weapons.rs`（玻璃 tile $98 仅导弹 3×2）、`sim.rs`（AreaRoutine 六项、EndTimer/逃逸/电梯 `$8F` 接入、Ending 触发请求）；测试。

**Task 5 接口:**
- `RoomState` 新增语义特项记录（Cannon/MotherBrain/Zebetite/Rinka spawner，带房间图格/出现条件/位置基于 `assets::items` type5-8 的语义字段）；不改变 S4 type2 PowerUp/type6 雕像解析；玻璃瓦 `$98` 的瓦片语义可被武器系统识别。
- `TourianSystem`/`EndTimer`/`MotherBrainState`/`ZebetiteState`/`RinkaSystem`：
  - EndTimer BCD 9999（`low=high=0x99` 初始/SetTimeBomb 写入）；每帧 BCD-1（低位借位到高位）；停用标志 `$FF` 等价语义；归零/每 32 帧警报仅语义事件/标志；归零→MB=7/静音/120 帧全白旗；逃逸无敌四守卫（HealthChange==0、已死、EndTimer+1!=FF、MBStatus>=3）；Rinka 停止/Metroid 自杀/炮台只闪不射；状态投影供 `world.end_timer` 契约。
  - MotherBrain 11 态（idle1 受击 flash2(16帧)/dying3/flashDelay 128→disappear4/timebomb dialog5/装弹6/爆炸7→Dead2 & MB=$0A/重进8,9/已死 A；初始0），32 击阈值、碰撞框 `|x-0x48|<0x2F && |y-0x80|<0x20` 且同名表时设置 `HealthChange=0x0200` 与 `isHit=0x38` 等价语义；死亡链 TimeBomb 字幕→SetTimeBomb 蓝门+EndTimer=9999→爆炸 120 帧→MB=$0A/Palette00。
  - Zebetite 5 座：各 8 击/导弹伤害、每 64 帧自愈（被打断/破坏后状态）、外观档位只影响显示；与武器/爆炸交互；命中/死亡状态与进度/配额/历史关系按 tourian-endgame。
  - Rinka 生成器：冻结条件（EndTimer 逃逸时停）、生成表/频率/上限、Rinka 敌人 AI/伤害/自删按 A 级表；Cannon 只闪不射/射弹周期按表；Metroid 在逃逸时自杀/攻击抑制。
  - 玻璃瓦 `$98`：仅导弹可破坏 3×2 区域（行/列边界按 `tourian-endgame.md`；Task5 核对表格），普通弹不破，爆炸/波束不误破；既有 S4 可炸砖范围行为不回归。
  - AreaRoutine 六项顺序在 Sim 相位插入（Cannons→MBStatus→UpdateEndTimer→DrawEndTimerEnemy 显示/计时→Zebetites→Rinka spawners）；`DrawEndTimerEnemy` 的显示只做语义/HUD 投影，不冻结像素。
  - `$8F` 电梯：触发 `AtEnding++`、RoomPtr=0、待切 InitBank0、`TitleRoutine=0x1D`，并产生 Ending 请求供 Task6 消费；`AtEnding` 清理/写入语义与 S4 电梯/房间载入一致。
  - D4 quirk：Tourian NARPASSWORD 强制掉落（S4 BUG-094）保留；MB 死亡不设 ObjAnimDelay 的注释 quirk 保留；其余新见 quirk 登记 bug-ledger 不修。

**Task 5 步骤:**
- [x] 分支 `wp5-task5-tourian`；先写失败单测/集成测试：room type5-8 特殊项解析（含不误把 type6 雕像/type2 PowerUp 当 Tourian 特项）；EndTimer BCD 递减/借位/停用/归零触发/32 帧警报；逃逸无敌四守卫（各条件边界）；MB 11 态/32 击/碰撞框与伤害（同名表条件）/FlashDelay（16/128）/TimeBomb/EndTimer/爆炸 120 帧→MB=$0A；Zebetite 5×8 击/64 帧自愈/外观档；Rinka 冻结/生成/自删；Cannon 只闪不射；玻璃 tile $98 仅导弹按 `tourian-endgame.md` §4.5 清约 3×2 区域（朝向/总高度与发数待 C-03 核对）、普通弹不破；AreaRoutine 顺序/相位无回归；`$8F` 电梯置 AtEnding/RoomPtr/TitleRoutine/切换请求；与 S3/S4 敌人相位、RNG 步进一致。
- [x] 实现并接入 Sim/武器/房间；`cargo test --workspace`/gates check；独立 `v-stage5-task5` 复核（表值/周期/边界/相位/quirk/无地址泄漏/S1–S4 不回归）；pass 后提交、ff-only 合并、删分支。

**Task 5 读数（2026-12-20，含三轮 verifier 修复）：** `RUSTFLAGS="-C linker=clang" cargo test --workspace` → 2093 passed / 0 failed / 1 ignored；`cargo test -p game-rules-nes --lib` → 442 passed（tourian 14、weapons 33、flow 11、password 6）；`RUSTFLAGS="-C linker=clang" python3 gates/cli.py check` → PASS=26 FAIL=0 SKIP=3 TOLERATED=1，`architecture-boundary strict_hits=0`、`rust_test_count` 基线 2089→2093 已留痕（原因：S5 Task5 修复补充边界回归测试），`git diff --check` 通过。`python3 tools/contract/run.py check` → 35 字段 / 15 事件 / 31 场景 / mapping c966da26 通过。场景回归：S1/S2 全部可跑场景、`s4-item-pickup`、`s4-drop-pickup` 等 pass(match)；既有 S3 2 项（f1231 RNG 相位、f1400 门装载窗）与 Task7 缺口（`flow.title_routine`）保持原状，非 Task5 回归。

**Task 5 实现要点与证据：**
- `room.rs` 新增 `RoomTourianItem`（Cannon/MotherBrain/Zebetite/RinkaSpawner，type5–8 语义解码；type2 PowerUp/type6 雕像保留），`tourian_items/other_tourian_items` 随 `load_neighbor`/`activate_page` 同步；`load_items` 只清当前房间对象，全局 EndTimer/MotherBrain/AtEnding 保留，Rinka spawner `position_index` 跨页保留。
- 新建 `tourian.rs`：EndTimer BCD 9999（借位/每32帧警报/归零 120 帧 + MB=7 + Palette0A + `$FF` 停用）、MB 11 态（Idle 碰撞仅同页、x∈[72,119)、|y-128|<32；Samus 受击走 `Player::apply_damage`；32 击阈值；Hurt 16 / Killed 128 + 清 6 敌+6 弹槽；Disappear 166 帧 = 40+4×28+14；Message 负计数 + 8 段绘制成功才推进；SetTimeBomb 门生成成功才写 9999/同帧递减至 99.98；Exploded 120 帧→`force_explosion_death`）、Zebetite 5 座（槽 4→1 更新、槽 0 不更新 quirk；指针匹配、8 击、64 帧自愈、重绘失败回滚、history 记 `(kind,0,0)`）、Rinka spawner（槽 1→0 独立生成、槽 2→1→0、位置表 `(posIndex<<1)|generator`、上限 3、保留 AI 位只置 facing bit7、anim=247）、Cannon 16 槽（槽0不更新、40 帧指令、FC/FD/FE 弹型、240 回绕/横纵房失败轴保留/hi&1、逃逸只闪）、`escape_invulnerable` 四守卫。
- `weapons.rs`：`TourianWeaponHit` 事件（Glass/Zebetite/MotherBrain，仅导弹）、门 `$4E` 优先、Tourian 实瓦双返回但 Wave 保留移动/存活、玻璃不写死坐标（位置请求由 Sim `last_tourian_glass_hits()` 保留，C-04 几何另立缺口）、非 Tourian 可炸瓦范围保持（Brinstar 128..152 / 其他 112..152）；旧武器 33 测试不回归。
- `door.rs` 新增 `spawn_dynamic_blue_door`（MB 门 slot/Left/Blue/Open/hp1/anim44，写 air tile）；`player.rs` 新增 `force_explosion_death`/`story_invulnerable`；`sim.rs` AreaRoutine 接 `update_with_context`/门生成/同帧 EndTimer/清6+6/接触伤害走 `apply_damage`/`$8F` 结局只登记一次、reset/密码恢复 `tourian.reset()`、页切换 reload。D4 NAR 强掉/ObjAnimDelay 注释 quirk 保留；新见玻璃几何 C-04 缺口登记。
- 对抗复核：独立子 agent `v-stage5-task5b` 三轮（首轮 blocked B1–B7 → 二轮 blocked 残 B6 ApplySpeed 轴写回/hi&1、B4 SetTimeBomb 同帧递减 → 修复后 **verdict=pass 无阻断**）。spec 更正：`docs/spec/tourian-endgame.md` 增加 2026-12-20 Wave 穿实瓦不爆炸说明。

### Task 6: EndGame 七段、ChooseEnding、SamusAge 与 Restart

**Files:** 新建 `ending.rs`、修改 `flow.rs`/`sim.rs`/`password.rs`/`player.rs`（合成/结局状态接入）、`crates/game-domain/src/password.rs`（如需年龄/结局纯函数）、`crates/game-shell/game-shell-pc/src/{modern.rs,contract.rs}`（Task7 统一做契约；本 Task 可只暴露语义）；测试。

**Task 6 接口:**
- `EndingState { stage: u8 (0..6), timer3: u8, color_counter: u8, palette_index: u8, scroll_y: u8, page: u8, ending_kind: u8, just_in_bailey: bool, ... }`；`EndingStage` 语义（LoadEndGfx/ShowEndSamus/EndSamusFlash/SamusWave/EndFadeOut/RollCredits/Restart）；阶段推进条件/计时按 [ending-routine.md](../../spec/ending-routine.md)：段0 Timer3=$60(960帧)，段1 三 Timer3 门，段2 每32帧 ColorCntIndex++，==8 ChooseEnding+CalculatePassword，==$10 Timer3=$10→段3；段3 Timer3=$10→段4；段4 每8帧 PaletteDataPending++ 到 $0C、Timer3=$10→段5；段5 Timer3==2 清屏换屏、ScrollY 每4帧+1/到$F0翻页、Page6/ScrollY>=$88→段6；段6 START→清 PasswordByte00-11/UniqueItemHistory/存装备→InitializeGame（新游戏）。
- `ChooseEnding` 纯函数：SamusAge+2!=0→1；否则按 AgeTable [0x7A,0x16,0x0A,0x04] 比较 SamusAge+1 得 1..5；>=4→JustInBailey=true；保留 SamusAge+3 漏查 BUG（单测），不读取 game-core/旧内存。
- `SamusAge` 更新：`Mode::Game` 且 `MainStage=GameEngine` 且 `frame_count % 256 == 0` 时低字节+1、到 `$D0` 清零进位；WaitTimer/标题/结局不增；密码导入/导出/Restart 读写语义按 ending-routine/core-state-machine。
- EndGame 入口：电梯 `$8F` 触发（Task5）→ `AtEnding++`/TitleRoutine=$1D/EndingRequest；结局模式推进各段并保持 `flow.mode="ending"`；`EndingReached` 事件在首次 `TitleRoutine==1D && AtEnding!=0` 触发，data `ending_kind` 当前值，Task6/7 以 oracle/测试锁定（段0 初值 0/4，段2 才 ChooseEnding；不臆测）。
- 表现层（文本/VRAM/44 条职员表/调色板/精灵表）以语义索引/状态记录并在 `ending` 模块注释标记为不冻结；L4 smoke + 人看录屏为后续验收口径（m41866），Task6 不要求像素/文字精确匹配。
- GameOver/Continue/Restart 后的状态重置/进入游戏路径与 Task2/3 共用 `InitializeGame` 语义；`Outcome::EndingRequest` 消费后不再重复触发；事件顺序按契约 EVENT_ORDER。

**Task 6 步骤:**
- [x] 分支 `wp5-task6-ending`；先写失败单测：SamusAge 每256帧条件/不进 WaitTimer/标题/结局、$D0 进位、4 字节顺延；ChooseEnding 各阈值/JustInBailey/SamusAge+2 优先/SamusAge+3 漏查的 quirk；EndGame 段0..6 计时与推进（Timer3/颜色计数/ScrollY/Page/ScrollY>=0x88/淡出计数）；Restart 清密码与历史并进入 InitializeGame 路径；EndingReached 事件首次/不重复与 ending_kind；结局/GameOver 的分支区别；结局后 TitleRoutine/mode/AtEnding 投影；表现层只提供语义索引/可读输出（无像素断言）。
- [x] 实现并接入 Sim/flow；`cargo test --workspace`/gates check；独立 `v-stage5-task6` 复核（7段规则/计时/年龄/ChooseEnding quirk/事件/Restart/不冻结像素/无 NES 泄漏）；pass 后提交、ff-only 合并、删分支。

Task6 验证记录（2026-12-20）：`cargo test --workspace` 2108 passed/0 failed/1 ignored；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0，rust_test_count 基线 2108）；`tools/contract/run.py check` 通过（35 字段/15 事件/31 场景 mapping c966da26）。首轮 `v-stage5-task6` blocked（B1 CalculatePassword/B2 事件与模式一拍延迟/B3 段1 EndMsgWrite 门槛/N1 段0重置/N2 EndingType 初值），已修复 B1–B3/N1–N2 并补测试（含 `task6_ending_color_eight_calculates_password_with_seed` 等）；第二轮 `v-stage5-task6b` blocked（Restart 缺 5 个 gear 回填密码位→道具历史），已按旧 asm 修复（含 ScrewAttack 检查 MaruMari 位的保真 BUG）并补测试；第三轮独立复核 **pass**（只读验证 cargo/gates/contract 与历史位）。非阻断遗留登记于 findings：二次结局 `EndingReached.data` 保留旧 EndingType、AtEnding 清除时机、NAR 下 Restart、Restart 切换拍公共段执行。

### Task 7: 契约字段/事件与 modern 支持

**Files:** `data/contract/{observation_map.json,scenarios.json}`（只增字段，场景由 Task8 增）、`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`、`tools/contract/{oracle_adapter.py,schema.py}`（按需）、`tools/tests/test_contract_*.py`、`docs/spec/presentation-contract.md`（字段语义/编码补充）。

**Task 7 接口:**
- `observation_map.json` 新增 5 个 `since:"s5"` 字段：`world.kraid_status`（ram_u8 0x687B）、`world.ridley_status`（0x687C）、`world.bridge_spawned`（ram_bool 0x0054）、`world.mother_brain_status`（ram_u8 0x0098）、`world.end_timer`（ram_u16le 0x010A）；`type` 分别 int/int/bool/int/int；`status:"verified"` 需 Task8/出口经 T2 或等价证据确认（若仅单测则按既有 schema 规则填写状态并在 findings 说明；不降低 schema 要求）。
- `oracle_adapter.py`：按规则表/地址读取上述字段（无需新 derived 规则；如 oracle 采集地址集合自动更新则验证）；`modern.rs`：`supported_field` 增 5 字段 + `flow.title_routine`/`flow.ending_kind`/`flow.at_ending`；`state_json` 投影（u8/bool/u16le 与语义状态一致；空槽/默认语义 Task7 核对）；`supported_event` 增 `ending_reached`/`password_submitted`，`events_json` 按 EVENT_ORDER 输出 `{"ending_kind":N}`/`{"accepted":bool}`；`contract.rs` `OBSERVED_FIELDS` 更新；`GameEvent` 内部枚举顺序/rank 与 `EVENT_ORDER` 一致（ending_reached 首、password_submitted 末）。
- `run.py` 的 field/event/scenario check 与 mapping_version 重算（40 字段/15 事件；场景数 Task8 后）；`docs/spec/presentation-contract.md` 增 S5 编码/事件语义说明；旧字段/事件编码不改。
- 测试：契约 pytest 覆盖新字段 oracle 编码/类型/地址、modern 字段/事件 JSON（含 ending_reached 首次、password_submitted accepted false/true、无事件边界）、manifest/mapping、旧字段回归；`contract.rs` 字段集合与 `modern` supported 集合一致。

**Task 7 步骤:**
- [x] 分支 `wp5-task7-contract`；先写失败测试：world 5 字段 oracle/modern 向量（u8/bool/u16le，默认值）；modern `flow.title_routine`/`ending_kind`/`at_ending` 投影；`ending_reached`/`password_submitted` 支持与 JSON 结构、事件顺序；manifest 字段/事件计数与 mapping_version；旧 35 字段/15 事件编码不回归。
- [x] 实现；`python3 tools/contract/run.py check`；`pytest tools/tests/test_contract_*.py`；`cargo test --workspace`/gates check；独立 `v-stage5-task7` 复核（地址/规则/编码/事件条件/工具/旧契约不回归）；pass 后提交 `feat(contract,platform): 阶段2 S5 Task7 契约字段与S5事件支持`，ff-only 合并、删分支。

**Task 7 读数（2026-12-20）：** `data/contract/observation_map.json` 增 5 个 `since:"s5"` 字段（world.kraid_status/ridley_status/bridge_spawned/mother_brain_status/end_timer），mapping_version `16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d`；`contract.rs` OBSERVED_FIELDS 40；`modern.rs` 支持 8 个 flow/world 字段与 `ending_reached`/`password_submitted`/`area_changed`/`room_entered` 事件（后两者由上一观测帧 area/room 差分推导）；`docs/spec/presentation-contract.md` 增 §4.4.3；pytest 130 passed（py310 venv）、`cargo test --workspace` 2112 passed/0 failed/1 ignored、`run.py check` 40 字段/15 事件/31 场景、`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、基线 rust_test_count 2112）。场景实测：`password-justin` modern capture 成功（2600 帧），compare 仍 fail(diverge)：`room_entered` 首分歧 f1196（modern 直接 room=255，oracle f1203/1204/1205 依次 room=2/240/255）——属既有 Sim 房间流式加载差异，记 Task8 场景收敛项，Task7 不伪造；旧 S1–S4 契约字段/事件编码未改。独立 `v-stage5-task7` 首轮复核 blocked（要求补齐计划中的 S5 manifest/字段/事件断言）：已补 manifest 类型/编码/默认值/旧35字段与事件回归测试、`OBSERVED_FIELDS` 与 modern supported 机械一致测试、modern 事件 `accepted false/true`/空边界与固定字段默认值断言、Sim 访问器单测；二轮 `v-stage5-task7` 复核 pass 后已提交合并（`8fa1c978`）。

### Task 8: S5 T2/T1 场景、回归与证据

**Files:** 新增 `cases/s5-*.txt`（仅实测通过/尝试的输入）、修改 `data/contract/scenarios.json`、`docs/findings/stage5-slice5-flow-narrative.md`、`docs/spec/stage5-slice5-flow-narrative.md`（§6/§10 实测结果与更正）、`docs/spec/{...}`（如核对结果需日期更正）；测试/记录。

**Task 8 接口/步骤:**
- 候选场景（按 §6.1 实测决定；不得用 provisions/fixture 伪造自然流程）：
  - `password-justin` 既有场景：重采 oracle/modern，目标 pass(match)；记录 f1196 vs 旧 impl f1192 的 4 帧差是否已解决/保留及证据日志。
  - `s5-title-flow`：自然 boot/title 输入，观察 flow.mode/title_routine/ending_kind/at_ending + game_mode_changed，验证启动 TitleRoutine 序列与 f351 game；不改变既有 boot-title-start/s1-title-start。
  - `s5-password-flow`（或既有 password-justin 扩字段，先评估旧场景影响）：验证密码输入/恢复的字段投影（player 能量/导弹/gear/equipment、item.*、world.area/room）与新字段；如克隆 `case-password-justin` 输入并命名新 case，无 provisions。
  - `s5-gameover-password`（候选）：设计自然死亡→GameOver→密码显示/Continue 输入并由 oracle 证明；若无法稳定自然可达则按 §6.2 登记 T2 缺口（不得伪造）。
  - Boss/Tourian/Ending 全流程自然 T2 如无法到达：登记 T2 缺口；在 findings 列出单测/集成测试覆盖清单（Boss AI/生成门/击杀、Tourian/EndTimer/MB/结局等）。
  - T1 `t1-any-6725m`：重新采集（不沿用旧 stale trace），记录实际事件/结局到达状态与首分歧/帧/原因；无法到结局时按阶段2出口缺口登记（不修改门禁/阈值/不伪造）；在 findings 给出命令/日志路径/读数。
- 既有 31 场景（旧 29 + 2 个 S4 T2；含 S1–S4、S3 两项已知时序偏差、`s4-red-door` T2 缺口）回归读数；`python3 tools/contract/run.py check`（字段 40/事件15/新场景数）、`pytest tools/tests/test_contract_*.py`、`cargo test --workspace`、`gates check`、`l4` 读数；日志路径记录到 findings。
- 场景输入/截点/checkpoints 需 oracle 实测确认；观测字段/事件按 Task7 支持，不声明未覆盖事件；finding 区分已证实/缺口/假设。
- 独立 `v-stage5-task8` 复核 findings/场景/读数/未伪造/无门禁弱化；pass 后提交、ff-only 合并、删分支。

**Task 8 步骤：**
- [x] 分支 `wp5-task8-scenarios`；先实测现有 `password-justin` 与 title/启动自然输入，确定 `s5-title-flow`/`s5-password-flow`（或既有场景扩字段，做 legacy 影响评估）是否可落为无 provisions T2；所有场景先跑 oracle 捕获确认帧/事件再写 scenario 配置。
- [x] 尝试自然死亡→GameOver→密码显示/Continue 场景；若不可稳定到达则只登记 T2 缺口（含原因/已试输入/单测覆盖清单），不伪造。Boss/Tourian/Ending 全流程同理登记缺口并列出对应单测/集成覆盖。
- [x] 重采 T1 `t1-any-6725m`（不沿用旧 stale trace），记录实际事件/结局到达/首分歧帧与原因；无法到结局时按阶段2出口缺口登记，不改门禁/阈值。
- [x] 写 findings 证据（命令、日志路径、退出码、T2 pass/缺口、旧场景回归读数、跨页/旧缺口说明、验收范式声明），更新 spec §6/§10 实测结果；运行 `run.py check`/pytest/cargo/gates check/l4 并记录；写旧31场景回归结果。
- [x] 独立 `v-stage5-task8` 复核（真实性/缺口未掩盖/无伪造/无门禁弱化/读数可复现）；pass 后提交、ff-only 合并 master、删分支。

**Task 8 读数（2026-12-20/21）：** 新增 `cases/s5-{title-flow,password-flow,gameover-password}.txt` 与 3 个无 provisions T2 场景（checkpoints 分别 `[100,300,310,350,351,400]`/`[1207,1400]`/`[3255,3400,3699]`）；三场景 `run.py run ... --kernel modern --runs 3 --skip-oracle` 均 **pass (match)**。`password-justin` 重采后仍 fail(diverge) 于 `room_entered` f1196（旧 `$005A` 载房游标 vs modern target/255；恢复字段与 game_mode_changed f1196 一致），S5 语义由 `s5-password-flow` 覆盖并登记 legacy 偏差。全 34 场景回归：20 pass(match)、2 既有 S3 偏差、11 legacy-only（7 room_entered + door-transition flow.mode + killenemy not_covered + 2 elevator legacy 参数 capture_fail）、T1 capture_fail（modern 不支持 S6 `sfx_triggered`）；T1 oracle 新 mapping 重采 28690 帧，无 ending_reached、末帧 game/health768/x4/ending_kind0，provenance 为 `metroid-anyp-3666.bk2` 非完整通关，登记阶段2出口缺口。Boss/Tourian/Ending 全流程自然 T2 缺口以 Task4–6 单测/集成覆盖列出。验证：`cargo test --workspace --locked` **2112 passed/0 failed/1 ignored**（`/tmp/s5_task8_cargo.log`）；`pytest tools/tests/test_contract_*.py -q` **130 passed**（py310 venv，`/tmp/s5_task8_pytest.log`）；`run.py check` 40 字段/15 事件/**34 场景**/mapping `16185985…`（`/tmp/s5_task8_runcheck.log`）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、基线 2112，`/tmp/s5_task8_check.log`）；`gates/cli.py l4` PASS 172 格（match21/diff151/blocked0，`/tmp/s5_task8_l4.log`）；`gates/cli.py all` exit=1 `SELFTEST:172/173`，唯一既有 T1⑥（14 案 0xCB96 账外 + 0xCBAC 计数陈旧，`/tmp/s5_task8_all.log`）。`gates` 前置需 py310 venv（numpy/PIL/pytest）与 `RUSTFLAGS="-C linker=clang"`（默认 python3 无 numpy/pytest，首次 all 为 169/173 系环境依赖缺失，非代码回退）。findings `docs/findings/stage5-slice5-flow-narrative.md`、spec §5/§6/§10 已更新。独立 `v-stage5-task8` 复核：**verdict=pass，无阻断**；4 条非阻断已并入：解释死亡动画总长121 vs65、game_mode差16、后续 routine26差29/START进场差3；scenarios.json 仅追加3个新场景不重排旧条目；findings 摘要措辞与测试计数说明已更正。提交合并。

### Task 9: findings、ledger §14、开发计划与计划收口

**Files:** `docs/findings/stage5-slice5-flow-narrative.md`、`docs/design/legacy-retirement-ledger.md`（新增 §14 S5 登记）、`docs/design/modern-rewrite-development-plan.md`（§5.1 S5 行与阶段2状态注）、`docs/superpowers/plans/2026-12-20-stage5-slice5-flow-narrative.md`、`docs/spec/stage5-slice5-flow-narrative.md`（实现后状态与更正）。

**Task 9 接口：**
- 写/补全 findings：所有 S5 字段/事件/场景证据索引、T2 pass/已知偏差/缺口（含旧 S3/S4 缺口延续）、T1 到结局实际状态、WaitTimer/结局/密码等边界、验收范式声明（m41866）、复跑命令与日志路径、退出码；不混入过程流水账。
- ledger §14（S5 替代登记：新增/替代位置、T2/T1 证据、旧实现处置、未替代范围、复核读数）；开发计划 §5.1 S5 行状态（实施完成/待 Task10 或完成；阶段2整体出口未达成如实写）；spec 更新实现事实/日期更正（不改历史主张）。

**Task 9 步骤：**
- [x] 分支 `wp5-task9-findings`；收集/核对 Task1–8 全部读数与实现事实（cargo/pytest/run.py check/gates check/l4/all，含退出码与日志路径），补齐 findings §4/§5/§6 的字段/事件/场景证据索引与缺口；不掩盖任何 fail/blocked/已知偏差。
- [x] 写 legacy-retirement-ledger §14 S5 登记与开发计划 §5.1 S5 行（实施完成、Task9/Task10 待收口、阶段2整体出口未达成原因），更新 spec 实现后状态/日期更正，计划 Task9 勾选与读数。
- [x] `python3 gates/cli.py check`（文档链接/严格域）与必要的 `run.py check`/pytest；独立 `v-stage5-task9` 复核文档事实性/一致性/缺口未掩盖/未提前宣称 Task10 pass；pass 后提交 `docs(stage2): 阶段2 S5 Task9 findings与缺口收口`（真实换行 Evidence/Confidence），ff-only 合并 master/push、删分支；随后建 Task10 分支。

**Task 9 读数（2026-12-21）：** findings §7 补齐全切片验证表（cargo 2112/0/1、pytest 130、run.py check 40/15/34、gates check PASS=26/FAIL=0/SKIP=3/TOLERATED=1、l4 PASS 172、all EXIT=1 唯一既有 T1⑥）、字段/事件/场景证据清单与缺口/非阻断遗留；ledger 新增 §14 S5（替代位置/T2与旧场景证据/旧实现处置/未替代项/复核读数）；开发计划 §5.1 新增 S5 行并更新状态（Task10 出口复核待收口，阶段2整体出口未达成）；spec 顶部状态改实施完成、Task10 待收口。Task9 文档门禁：`pytest tools/tests/test_contract_*.py -q` 130 passed、`run.py check` 40/15/34、`gates/cli.py check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1。独立 `v-stage5-task9` 两轮复核（首轮修表格结构后）**pass 无阻断**，见 findings §7.3；已提交合并。日志：`/tmp/s5_task9_{pytest,runcheck,check}.log`。

### Task 10: S5 出口复核与收口

**Files:** `docs/superpowers/plans/2026-12-20-stage5-slice5-flow-narrative.md`（Task10 勾选/读数）、`docs/spec/stage5-slice5-flow-narrative.md`（状态/验收结果/§6/§10 实测）、`docs/findings/stage5-slice5-flow-narrative.md`（出口复核记录）、`docs/design/{legacy-retirement-ledger.md,modern-rewrite-development-plan.md}`（S5 完成与出口状态）。

**Task 10 接口：**
- 建分支 `wp5-task10-exit`；跑独立出口 verifier `v-stage5-exit`（只读证伪，抽检规格/计划/实现/读数/缺口/验收范式；记录 verdict 与限制；首轮 fail 则修正后复验）。

**Task 10 步骤：**
- [x] 建分支 `wp5-task10-exit` 并整理当前文档/读数基线（不提前宣称 pass）；执行独立出口复核 `claude -p --permission-mode plan`，记录 verdict/范围/限制；如有阻断项按证据修正后复验至 pass。
- [x] 按 verifier pass 更新 spec 顶部状态/§1 验收结果/§6 缺口终态/§10 已核对项；findings 增加 S5 出口复核节（verdict/无阻断/非阻断/抽检范围限制）；ledger §14 与开发计划 S5 行更新（Task1–9 已合并 master；Task10 收口提交待合并→合并后状态准确）；计划 Task10 勾选与最终读数。
- [x] 复跑 `gates/cli.py check`（文档链接等）、`run.py check`/pytest（契约），记录验证命令/退出码；`gates all` 既有 T1⑥ 如实记录（若新失败必须定位）。
- [x] 提交 `docs(stage2): 记录 S5 出口复核 pass 并收口`（真实换行 Evidence/Confidence），ff-only 合并 master/push、删分支、确认工作树干净；goal 标记 complete 并向用户汇报 S5 完成、读数、缺口与下一步（不自动进入 S6）。

**Task 10 读数（2026-12-21）：** `v-stage5-exit`（独立 verifier，claude plan，只读）**verdict=pass，无阻断项**；复核提交链 `bfafb627`→`b6c8eabe`、契约 40/15/34、pytest 130、gates check PASS=26 FAIL=0 SKIP=3 TOLERATED=1（rust-tests 2112/2112、strict_hits=0）、三 S5 T2 report match/3-run sha 一致、缺口如实登记、门禁/阈值区间无改动、strict 无 NES 地址/无 game-core 依赖；范围限制（未重跑 l4/all/oracle/3-run，未逐行重审）已记录 findings §8。spec 顶部状态更新为完成并通过出口复核、§1 验收结果记录、findings §8 出口节、ledger §14 与开发计划 §5.1 S5 行收口。阶段 2 整体出口仍未达成（S6 音频、T1 到结局+用户看录屏、100% 整片回放、默认路径切换）。按用户 m47232「持续推进直到所有计划完成」，S5 收口后继续 S6 音频（先补规格与计划）与后续开发计划。
