# 阶段 2 S5 切片规格：流程与叙事（标题、密码、Boss、Tourian 与结局）

状态：**完成并通过出口复核（Tasks 1–9 已合并 master；`v-stage5-exit` verdict=pass（2026-12-21，无阻断；见 findings §8）；阶段 2 整体出口未达成：S6 音频、T1 到结局+用户看录屏、100% 整片回放、默认路径切换）**
依据：[AGENTS.md](../../AGENTS.md)、[modern-rewrite-development-plan.md](../design/modern-rewrite-development-plan.md) §5、
[acceptance-paradigm.md](acceptance-paradigm.md)、[stage4-slice4-items-progress.md](stage4-slice4-items-progress.md)。

## 0. 摘要

本切片把新内核从「可玩房间/敌人/道具/进度」推进到**完整流程与叙事**：标题菜单与 Continue、
密码输入/校验/导出与恢复、死亡→GameOver→显示密码→重新开始、WaitTimer 240 帧冻结、
Kraid/Ridley、Tourian 特殊项（炮台、Rinka、Zebetite、MotherBrain、玻璃瓦、EndTimer、逃逸电梯）、
EndGame 七段/ChooseEnding/SamusAge/Restart，以及上述流程的契约投影与 T2/T1 差分证据。

### 包含

- `GameMode`/`MainRoutine`/`TitleRoutine` 三轴语义状态机及其对外投影（标题启动时序、标题/密码/GameOver/Ending 服务态）。
- 标题菜单（START/CONTINUE/SELECT）、Continue 开关、密码屏输入、24 字符→18 字节校验、NAR/Justin Bailey
  特殊密码、密码显示与恢复（新游戏、显示密码、Continue、密码导入）。
- 死亡链收尾：25 帧爆炸 + 40 帧 Dead2 + 40 帧等待 → `PrepareGameOver`（MB 已死亡时走结局分支）；
  拾取/迷你 Boss 延时 → `WaitTimer`（24×10=240 帧）冻结世界。
- Kraid、Ridley 及其弹幕/生成门/击杀结算；MotherBrain、Zebetite、Rinka 生成器、Tourian 炮台、
  逃逸计时、玻璃瓦 `$98`、`$8F` 结局电梯。
- EndGame 七段、ChooseEnding、SamusAge、直达结局的 `TitleRoutine=$1D` 路径与 Restart。
- 契约：现有 `flow.mode/title_routine/ending_kind/at_ending` 的 modern 支持、`ending_reached`/
  `password_submitted` 事件、5 个 `world.*` 进度字段（见 §5）、S5 T2 场景与证据。
- S4 遗留的 `WaitTimer` 240 帧、`TourianItems` 空操作边界、Boss AI fail-loud 桩替换。

### 不包含

- **S6 音频**：只保留原版流程对音效/音乐触发的**语义标记**（如静音、结局音乐切换），不合成 APU 波形、
  不做寄存器逐帧 diff（验收范式已降级）。
- 结局/职员表/密码屏的**文本与像素级冻结**：语义流程与画面可读由 L4 smoke + 人看录屏验收（m41866）；
  VRAM 布局、44 条职员表原文、调色板逐字节不在本切片完成判据。
- PAL/FDS/MZM/CNS 等变体；旧 core 运行时不得被新内核依赖或复制；阶段 2 整体出口（默认路径切换、
  100% 回放处置、T1 any% 整片到结局并通过用户录屏确认）仍待 S5 之后收口——本切片按 §6 如实登记状态。
- 帧级强一致/硬件拟合（载入窗逐帧冻结、A 卡周期调度）不恢复投入；L4 仅 smoke，sem 状态对拍是调试仪器。

## 1. 验收

1. S5 规格与实施计划经独立复核（`v-spec5-s5`）通过：证据分级、范围边界、接口/模块约束、计划步骤可执行。
2. 每个 Task 在独立分支完成失败测试→实现→全绿，跑 `python3 gates/cli.py check`（PASS=26、FAIL=0、
   SKIP=3 显式、TOLERATED=1，`rust_test_count` 只升不降并留基线更新说明），独立 verifier pass 后 ff-only
   合并 master/push；不得改 `game-core`、门禁逻辑、阈值或既有 31 场景预期（含 2 个 S4 T2；旧 29 为 S1–S4 前）。
3. 契约：字段/事件/场景清单经 `python3 tools/contract/run.py check` 与 `pytest tools/tests/test_contract_*.py`
   全绿；mapping_version 重算并冻结；modern 支持 `flow.title_routine`/`flow.ending_kind`/`flow.at_ending`、
   5 个 `world.*` 字段与 `ending_reached`/`password_submitted` 事件；oracle 与 modern 使用同一语义编码。
4. S5 T2 场景（至少 `password-justin`、标题启动/标题流程场景、可行的 GameOver/Continue 自然路径）pass(match)
   或按 §6 显式登记已知偏差/缺口；S1–S4 既有场景不回归（既有 S3 两项已知时序偏差、S4 `s4-red-door` 缺口
   维持登记，不新增未登记红项）；Boss/Tourian/Ending 的自然不可达路径以单测/集成测试覆盖并登记 T2 缺口。
5. T1 any% 到结局：以现有 `t1-any-6725m` 输入重新采集/对拍，能验证的帧与事件如实记录；因输入来源不一致、
   死亡/时序分歧等无法到达结局时，登记为阶段 2 出口缺口（不伪造 pass，不把“能编译”写成“通关”）。
6. `python3 gates/cli.py l4` PASS（smoke，逐采集点 ratchet 不回退）；`gates/cli.py all` 如实记录 EXIT 与
   既有失败项（当前既有唯一失败为 T1⑥：`0xCB96` 账外 14 案 + `0xCBAC` 计数陈旧；若出现新失败必须定位层）。
7. 全部旧证据锚可复现；新增/更正文档保留历史主张（日期更正块），不删旧结论。
8. 独立出口复核 `v-stage5-exit`（只读证伪，抽检）verdict=pass 后，更新 spec 状态、findings 出口复核、
   legacy-retirement-ledger §14 与开发计划 §5.1 S5 行，提交收口并报告读数；不自动进入 S6。

**验收结果（2026-12-21）：** 条款 1–7 已按 Task1–9 证据满足：规格/计划 `v-spec5-s5` pass；Task1–8 独立 verifier pass 并合并 master（Task9 复核 pass）；契约 40 字段/15 事件/34 场景/mapping `16185985…`、pytest 130 passed；S5 T2 `s5-title-flow`/`s5-password-flow`/`s5-gameover-password` pass(match，3 runs，无 provisions)，`password-justin` 的 `room_entered` 瞬态偏差按 legacy 口径登记；`gates check` PASS=26/FAIL=0/SKIP=3/TOLERATED=1、`rust-tests` 2112/2112、strict_hits=0；`gates l4` PASS 172 格；`gates all` EXIT=1（SELFTEST 172/173，唯一既有 T1⑥，未新增失败）。T1 重采 28690 帧无 ending_reached、modern capture_fail 于 S6 `sfx_triggered`，已登记阶段 2 出口缺口（条款 4/5 显式缺口，不伪造）。独立出口复核 `v-stage5-exit` **verdict=pass 无阻断**（findings §8）。S6 音频不在本切片范围，接续另行规格/计划。

## 2. 证据基线

| 主题 | 权威证据（已存在，A/B 级，本切片只引用/对齐） | 备注 |
|---|---|---|
| 三轴状态机、启动/标题/服务态、Timer3/SamusAge 条件、MainLoop 帧序 | [core-state-machine.md](core-state-machine.md) A 级表与 E1–E17 | 旧 core `frame/*` 是语义线索，不复制实现 |
| 死亡链 25+40+40 帧、IsSamusDead、MB `$0A` 结局分支 | [player-death-chain.md](player-death-chain.md) | S1 已有爆炸/击退/i-frame/Outcome |
| Kraid/Ridley 表、AI、弹幕、伤害、槽位与已知 quirk | [boss-ai-tables.md](boss-ai-tables.md) | 生成门/结算引用 [game-progress.md](game-progress.md) |
| Tourian 敌表、Rinka、Zebetite、MotherBrain、玻璃、EndTimer、逃逸 | [tourian-endgame.md](tourian-endgame.md) | 静态取证 + asm 注释；无既有动态 trace |
| Tourian 入口/配额/NARPASSWORD 强制掉落 quirk | [tourian-gate.md](tourian-gate.md) | S4 已移植配额与 BUG-094；S5 保留 quirk |
| EndGame 七段、ChooseEnding、AgeTable、Restart | [ending-routine.md](ending-routine.md) | 含 SamusAge+3 漏查 BUG（D4 保真） |
| Boss 进度/雕像/桥/结局条件 | [game-progress.md](game-progress.md) | S4 已实现 Kraid/Ridley 状态/雕像/桥 |
| 契约字段/事件/工具/检测器 | [presentation-contract.md](presentation-contract.md)、`data/contract/observation_map.json`、`tools/contract/oracle_adapter.py` | 既有 `flow.*` 与两事件已注册 |
| S1 启动时序、S4 WaitTimer/Tourian 边界与缺口 | [modern-kernel-foundation.md](modern-kernel-foundation.md) §4.2、[stage4-slice4-items-progress.md](stage4-slice4-items-progress.md) §6/§10 | S5 接续而非改写 S1–S4 |
| 验收范式 | [acceptance-paradigm.md](acceptance-paradigm.md) | m41866：通关 TAS 调轴 + 人看录屏；L4 smoke |
| 密码/标题旧 core 语义 | `crates/game-core/src/{title/mod.rs,ui/password.rs}` 与 `refs/m1disasm/SRC/prg0_title.asm` | 仅线索；旧 core 冻结版本以 `f922c960` 为核对快照 |

## 3. 领域模型、模块边界与接入

### 3.1 语义类型（不出现 NES 地址/内存布局）

- **密码**（`crates/game-domain/src/password.rs`）：
  - `PasswordChars([u8; 24])`（0..=63 字符索引）、`PasswordBytes([u8; 18])`；
  - `PasswordData`：`unique_item_bits: [u8; 8]`（bit 0..58 有义，bit59..63 实际投影像旧表边界）、
    `area: u8`、`gear: u8`（8 能力位）、`missiles: u8`、`samus_age: [u8; 4]`、
    `just_in_bailey: bool`、`kraid_status: u8`、`ridley_status: u8`；
  - `PasswordValidation::{Invalid, Valid(PasswordData), NarPassword(PasswordData)}`；
  - `PasswordCodec::{consolidate, checksum, scramble, unscramble, validate, encode, decode}`：
    24 字符→18 字节（每 4 字符 3 字节）、PB[17]=PB[0..=16] 字节和、128-bit 旋转（轮数 PB[16]，
    scramble/unscramble 互逆）、NAR 特殊串命中（未激活时）跳过 unscramble 直接 valid；
  - `PasswordChars` 字符表、5×13 网格布局与 NAR 串字节由 Task1 从 m1disasm/旧 core 取证表移植为语义常量，
    在单测中给出可复现来源注释；不得把字符表或密码逻辑写进 `game-rules-nes` 的 strict 模块外部依赖。
- **流程**（`crates/game-rules-nes/src/flow.rs` 扩展 + `crates/game-rules-nes/src/password.rs` 新文件）：
  - 既有 `TitlePhase` 8 相位及其行为保留（boot 时间线 7/7/3/2/207/2 等不回归），在其上增加服务态；
  - `FlowState` 维护当前流程阶段、`TitleRoutine` 语义值（对外投影）与过渡；
  - `PasswordInputState { chars: PasswordChars, cursor: usize (0..24 槽), grid_row: u8 (0..5),
    grid_col: u8 (0..13), error_frames: u16 }`；
  - `PasswordValidation` 结果驱动 `PasswordError` 计时（120 帧）与恢复路径；
  - 语义输入：`TextInput` 的 START/A/B/D-pad 边沿（沿用既有 `Intent`/`prev_held` 解码，不读全局内存）。
- **等待/死亡**：`WaitTimerState { frames_remaining: u8, next: MainStage }`（内部以 `Timer3` 每 10 帧减 1 实现 240 帧；`MainStage` 语义枚举替代直接暴露 `$1E` 数值；
  对外可选投影）；`DeathFlowState` 消费 S1 的死亡动画/`Outcome`；不改 S1 Player 物理/击退/i-frame。
- **Boss/Tourian/结局**（`game-rules-nes` 语义模块）：
  - `enemies/kraid.rs`、`enemies/ridley.rs`（或 `enemies/boss.rs`）实现 Boss 行为与弹幕；`EnemyAi` 保留，
    `is_boss` Unsupported 桩被替换；`EnemyPool` 增加必要的 Boss/弹幕语义状态，不引入旧 RAM；
  - `room.rs` 扩展房间特项语义记录（Cannon、MotherBrain、Zebetite、Rinka 生成器、玻璃瓦标记），
    不改变 type2 PowerUp/type6 雕像现有语义；
  - `tourian.rs`：`EndTimer { low: u8, high: u8 }`（BCD 语义方法 `decrement`/`is_zero`/`enable`/`disable`）、
    `MotherBrainState`（11 态语义枚举，非裸 `$0098`）、`zebetite`/`rinka` 状态、逃逸无敌判定；
  - `ending.rs`：`EndingStage` 7 段、`SamusAge([u8; 4])`（每 256 帧低字节+1/`$D0` 进位）、
    `EndingRank`（`choose` 保留 SamusAge+3 漏查 quirk）、`EndingState`；
  - `story.rs` 或 `GameStory` 聚合 `just_in_bailey/at_ending/ending_kind/kraid_status/ridley_status/
    bridge_spawned/mother_brain_status/end_timer/samus_age` 等，供 Sim 与契约投影。
- **事件**（`crates/game-domain/src/event.rs`）：新增
  `EndingReached { ending_kind: u8 }`、`PasswordSubmitted { accepted: bool }`；
  `Sim` 的事件排序沿用 `contract.rs::EVENT_ORDER`（ending_reached 最先、password_submitted 最后）。

### 3.2 状态机与对外投影

- 三轴语义：`GameMode`（`InGame`/`TitleNarrative`）、`MainStage`（`AreaInit/MoreInit/SamusInit/GameEngine/
  PrepareGameOver/Pause/GoPassword/Increment/SamusIntro/WaitTimer`）、`TitleRoutine`（0..=30 语义状态，
  见 [core-state-machine.md](core-state-machine.md) §5）。启动阶段保留 `TitleRoutine=255` 哨兵值（契约）；
  `GameMode=InGame` 时标题轴不执行，`TitleNarrative` 时游戏轴不执行；切换只在帧边界经待切换意图
  （对应旧 BankSwitchPending 消费语义）。
- `flow.mode` 投影：`Mode::Game`→`"game"`；`TitleRoutine == 0x1D`→`"ending"`；否则→`"title"`
  （密码/GameOver 屏都投影 `title`，不新增 `password` 值；与 oracle `_mode` 一致）。
- 游戏期间 `TitleRoutine` 保留离开时的值（例如启动快捷门进入游戏后为 `$16`），供契约 `flow.title_routine`；
  任务需保持现有 `s1-title-start` 的 f351 进游戏与启动相位读数不回归。

### 3.3 帧接入点（在现有 Sim::tick 相位中插入，顺序以 oracle 证据校准）

- 标题叙事（`Mode::Title`/`Ending`）：推进 `FlowState`/`TitleRoutine`、服务态 ClearAll/NMI 等价延迟由
  `TitleFlow` 的 tick 计数表示；`ChooseStartContinue` 的 START 新游戏/Continue 与密码有效后的 `InitializeGame`
  通过现有 `pending_mode_switch`/进入过渡路径进入 `Mode::Game`；密码无效保留标题并设置 120 帧错误计时。
- 游戏帧：先执行既有 S4 相位；在 GameEngine 等价位读取并消费 `PowerUpDelayFlag`/`MiniBossKillDelayFlag`
  → 进入 `WaitTimer`（240 帧）；死亡/`Dead2` 完成 → 40 帧等待（或 MB 已死直接结局分支）→ 标题 GameOver；
  Tourian 区域例程（Cannons→MotherBrainStatus→UpdateEndTimer→DrawEndTimerEnemy→Zebetites→Rinka spawners）
  放在各 AreaRoutine 原有顺序位置，与 S4 其它相位交错关系保持与旧 asm 相同；WaitTimer 期间冻结世界/玩家/
  敌人/门/弹幕/道具/碰撞更新，但保留 FrameCount 递增、Timer3 每 10 帧递减、每帧 RNG 步进与输入采样。
- `SamusAge` 在所有帧的 NMI 等价阶段按条件递增：`Mode::Game` 且 `MainStage=GameEngine` 且 `frame_count % 256 == 0`
  时低字节+1（`$D0` 进位规则）；WaitTimer/标题/结局期间不增。
- 结束/重开：EndGame 段 6 Restart START → 清密码/道具历史并重新进入 `InitializeGame` 路径（游戏）。

### 3.4 确定性与约束

- `game-rules-nes`/`game-domain` 仍无 I/O、无全局内存、无环境变量测试钩子；strict 目录禁止 NES 地址/标识符/旧 RAM 名。
- `SamusAge` 的帧条件是**u8 回绕的 `FrameCount == 0`**（不是任意 256 间隔的独立计数）且 `Mode::Game`、
  `MainStage=GameEngine`；现代实现必须保持 `FrameCount` 的 u8 回绕与 NMI/相位语义并在单测中锁定。
- 所有随机行为使用现有 `RngState`，不另设随机源；事件只由状态差值/相位产生，保持确定性。
- `game-core` 不得被新内核引用；旧 core 只用于人工对照，不复制实现代码。
- 既有场景输入/预期、S1–S4 行为不回归；新增 T2/T1 场景不靠 provisions 或 fixture 伪造自然流程。

## 4. 行为规则

### R5.1 标题启动与标题服务态

- 保留 S1/S4 已验收的启动时间线：`TitleRoutine` 255(f1-7)→0(f8-14)→1(f15-17)→2(f18-19)→3(f20-226)
  →4(f227-309)→（START 快捷门）27(f310-311)→22(f312-350)→ f351 `GameMode=0` 进入游戏；
  `TitlePhase` 现有 8 相位对应关系不变（PowerOn/IntroInit/IntroBackground/IntroFadeDelay/IntroFade/TitleReady/
  StartTransition/StartMenu）。
- `StartContinueScreen15/1B`：ClearAll + 显示 START/CONTINUE、选择默认新游戏、调色板 12、TitleRoutine `$16`。
- `ChooseStartContinue($16)`：START 且 `continue=false`→`InitializeStats`（新游戏：清零装备/能量罐/导弹/雕像/
  SamusAge/JustInBailey/AtEnding 等并进入 `InitBank0` 路径）；START 且 `continue=true`→`$17 LoadPasswordScreen`；
  SELECT 切换 `continue`（单边沿）。
- `LoadPasswordScreen($17)`：ClearAll + 密码屏初始化（24 槽、游标/网格归零、错误计时清零、字体/调色板语义）
  → `$18 EnterPassword`；`$17` 的额外等待跨多 NMI（ClearAll）由标题帧计费实现，精确帧数用 oracle 校准。
- `ChooseStartContinue` 的 CONTINUE 标签/选择状态在重启后保持/复位的精确语义按旧 asm/真实 trace 核对。
- 标题 intro 族（TitleRoutine<0x15）的 START 快捷门保持转到 `$1B`；现有 T2 `boot-title-start`/`s1-title-start`
  的 `TitleRoutine`/进游戏帧不得回归。

### R5.2 密码输入、校验、导出与恢复

- 字符集/字符索引与 5×13 网格（行/列/光标槽）按 Task1 取证常量实现；`FrameCount & 8` 光标闪烁只影响显示，
  不影响逻辑。
- 输入：START→校验；A→写入当前字符并 `cursor++`（24 槽回绕）；B→`cursor--`（0→23 回绕）；
  D-pad 边沿→按网格上下左右移动（回绕）；错误状态下输入/显示保持，不丢玩家已输入内容，除非旧 asm 明确清空。
- 校验：`PasswordCodec::validate`：若 NAR 未激活且前 16 字符等于 NAR 表→valid + NAR 激活（跳过 unscramble）；
  否则 unscramble（轮数 PB[16]，0→256）并 `checksum(PB[0..=16]) == PB[17]`。
  - 无效：设置错误计时 120 帧（`Timer3=$0C` 等价），保持 `TitleRoutine=$18`，不切换游戏模式；
  - 有效：`InitializeGame` 路径恢复 `PasswordData`：
    - 装备位/能量罐（history 中能量罐计数≤6）/导弹罐（每个 +5，封顶 255）/导弹当前值/血量上限
      （0..=9999）；`JustInBailey`、`InArea`、`SamusAge`；
    - 雕像（Task1 已按 `prg0_title.asm:1786-1817` CalculatePassword 与 LoadPasswordData 证实）：
      PB15 bit7 = Kraid 雕像 up（status bit7）、bit6 = Kraid 已击败（status bit0）、
      bit5 = Ridley up（status bit7）、bit4 = Ridley 已击败（status bit1）；`PasswordCodec` 映射/逆映射与单测锁定；
      钥匙/桥状态按密码语义等价初始化；
    - 道具历史：PB0..7 bitmask 通过 `ItemData` 唯一道具表映射回 `ItemHistory`（只追加已拥有项；
      保留 `UniqueItemSearch` 越界 quirk 的 Stage A 行为，登记 bug-ledger，除非证据证明不可达）；
    - 若 MotherBrain/相关 Tourian 已击败项存在：`PasswordByte+7=0`、`PasswordByte+6 &= 3`
      （对应惩罚重置 Tourian/Zebetite/导弹门；ItemData 53..58 = Zebetite1..5 + MotherBrain 由
      `ItemKind` 语义枚举保留在 `ItemHistory`，导出密码时按 asm 位 `PB7 bit2` 判断并应用惩罚；
      旧 bridge 的 `PB3 & $20` 判定与 asm 不符，不作为证据）；
    - 位置/区域：`area` 合法时切到该区起点（Brinstar y=0x64,x=0x78；其它 y=0x8C,x=0x78）；
      房间载入、进度、道具槽/门按 S4 房间装载路径初始化。`area & 0x0F > 4` 时本实现回落
      Brinstar（旧 core `BankTable[InArea&0x0F]` 越界读表外字节的 quirk 未复刻，登记为已知偏差，
      合法密码域 0..4 与 oracle 一致）；旧 `UniqueItemSearch` 第 60 项越界哨兵 `0x3920` 不进入
      语义 `ItemHistory`（新内核历史条目仅来自 ItemData 0..58 与地图拾取），该 OOB 行为不可达，
      记录为证据结论（不复制旧地址常量）。

> 【2026-12-20 更正】原稿误写“恢复即满血（`$99` + `(count<<4)|9`）”。旧 `InitializeGame` 不设置 `Health`；恢复期契约读取 health=0，
> 后续 `SamusInit` 将 `Health` 置 `$0300`（语义 300），并非能量罐满血。`oracle password-justin` 实测 f1190（health=0、pos 120/140、area=1）
> → f1207（health=768=0x0300、pos 128/110）可证。满血公式 `$99/(count<<4)|9` 只用于拾取能量罐（S4 R4.3），不用于密码恢复。
> 另：`LoadTanksAndMissiles` 的 MaxMissiles 计算保真 6502 carry-in quirk（JUSTIN BAILEY 例：11 导弹罐+双 Boss 击败 → 205，而非 255；
> 当前 MissileCount 仍按 PB10=255）。恢复后区域由 `area & 0x0F` 选择（area=1 为 Norfair，进入后契约房间号稳定投影 255，
> 过渡期 oracle room_entered 事件待 Task8 校准）。
- 显示：`DisplayPassword($19)` 在计时到 0 后执行 `CalculatePassword` 并从当前进度/年龄/雕像/区域/
  随机低 nibble 生成 18B → 24 字符展示，进入 `$1A WaitForSTART`；START→`CheckPassword`（有效回到游戏）。
  种子循环 `@loop_random` 每次**先** `jsr RandomNumbers` 再取低 4 位，至少步进一次（不是读当前值后再补步进）；
  旧 core `title/bridge.rs:368,400-412` 与 `prg0_title.asm:1833-1839` 一致。同一帧 `CalculatePassword` 的额外
  RNG 步进与帧尾步进都保留，否则 PB16 与后续玩法 RNG 序列错位。
- NAR 激活是会话级状态：旧 `InitializeAfterReset 00:8071` 是唯一清 `NARPASSWORD` 处；`InitializeStats`/
  新游戏 START 不清。`nar_active=true` 后 NAR 输入会跳过数据校验/恢复，且新游戏初始化 `nar_active` 仍保持 true；
  只有后续复位/重启流程按原版清除（Task6 接入时保留）。
- 导出密码内容（`CalculatePassword`）：PB0..7 唯一道具位（ProcessUniqueItems）、PB8=InArea|JustInBailey<<7、
  PB9=装备、PB10=MissileCount、PB11-14=SamusAge、PB15=雕像位、PB16=随机低 nibble 非 0 循环、
  PB17=校验和+scramble；如 MotherBrain 已击败则应用上条惩罚；`NAR` 激活时显示/恢复分支按旧 asm
  （`NARPASSWORD` 时跳过 LoadPasswordData）。
- `GameOver($1C)` 后：GAME OVER 画面保持 160 帧（Timer3=$10 @10 帧/减）、随后密码显示与 WaitForSTART；
  密码显示期间与输入期间的 `TitleRoutine` 数值必须与 oracle 一致（$1C→$19→$1A 等）。

### R5.3 死亡、GameOver 与 WaitTimer

- 死亡动画/爆炸 25 帧、Dead2 40 帧、击退/i-frame/伤害免疫保持 S1 与
  [player-death-chain.md](player-death-chain.md)；死亡后不再受伤。
- 动画结束：若 `MotherBrainStatus == $0A` → **跳过 40 帧等待，立即 `inc MainRoutine` 进入
  `PrepareGameOver`**（旧 asm 写的就是 GameOver；这不是结局分支，结局只由 `$8F` 电梯触发）；
  该 `$0A` 状态只由 `MotherBrain_TimeBombExploded`（逃逸超时/爆炸把 Samus 置 sa_Dead2）设置，单测可用合成前提但需注明与自然路径的区别；
  否则 `SetTimer($04,x=4)`（Timer3=4 → 40 帧）启动 `WaitTimer`，到期进入 `PrepareGameOver`；
  之后标题轴 `$1C` GameOver：`GameOver` 例程立即把 `TitleRoutine` 设为 `$19` 并设 `Timer3=$10`
  （10 帧/减 → 160 帧 GAME OVER 展示）；`$19` 在计时期间保持 GAME OVER 屏，计时归零后
  ClearAll/显示计算出的密码并转入 `$1A` WaitForSTART；START→CheckPassword
  （有效进入游戏/无效回 `$18` 并 120 帧错误计时）。
- `WaitTimer`：`GameEngine` 末尾检测到 `PowerUpDelayFlag`（S4 拾取）或 `MiniBossKillDelayFlag`（Boss 击杀，
  Kraid=2/Ridley=4）任一非零 → 清两个旗、`Timer3=24`、`NextRoutine=GameEngine`、进入 `WaitTimer`
  （24×10=240 帧），下一帧起冻结世界更新；240 帧后回到 `GameEngine` 并起音乐。冻结期间保留 FrameCount
  递增/Timer3 每 10 帧递减/RNG 步进/输入采样；Boss 击杀 +75 导弹（S4 已实现）在延时启动前已结算。
  重复触发不叠加/不丢失；`NextRoutine=PrepareGameOver`（死亡 40 帧）走 WaitTimer，`GoPassword` 只在
  `PauseMode` 接受（`WaitTimer`/死亡期间不接受），不播放游戏音乐，只有回到 `GameEngine` 才恢复音乐；S4
  `pickup.rs::consume_power_up_delay` 的行为被本状态机取代，但 `ItemCollected` 事件与拾取 UI 语义不变。
  Task3 实测锁定帧序：延时旗在 `GameEngine` 相位尾消费，`WaitTimer` 从**下一帧**起冻结恰好 240 帧
  （239 帧后 `frames_remaining=1`），第 241 帧恢复 `GameEngine`；`PauseMode` 的 START 恢复边沿同帧执行
  `GameEngine`；`PauseMode` 的 `Joy2 A+UP` 触发 GoPassword 后，经 GoPassword 拍与 BankSwitch 拍进入标题轴
  密码显示（不经 160 帧 GameOver 展示）；`WaitTimer`/`PauseMode` 冻结期间 `GameModeChanged` 仅在切轴时发。
  `PasswordSubmitted` 内部事件按离开 `$19` 的检测规则产生；GameOver 的 `$19 → $1A`（GameMode 仍为标题）与
  合法密码直达 `InitializeGame`（`$1A`/`$18` 路径）均不伪造事件，Task7/8 以 oracle 检测器验证。
  **GameOver/GoPassword 帧级投影（Task3 复核锁定）：** `WaitTimer` 到期（或 MB==$0A 死亡完成）只排队
  `MainRoutine=PrepareGameOver`；下一 tick 执行 PrepareGameOver，只设 `TitleRoutine=$1C`(28) 与
  `BankSwitchPending`，此时 `GameMode` 仍为 game（`flow.mode` 仍 game，`mode=game&title_routine=28` 存在一拍）；
  再下一 tick CheckBankSwitch 切标题轴并执行 `GameOver` 例程→`TitleRoutine=$19`(25)，同时发
  `GameModeChanged{title}`；`$19` 经 160 帧后→`$1A`(26)。GoPassword 例程拍设置 `TitleRoutine=$19`(25)
  与 `BankSwitchPending`，此时仍为 game；下一 tick 切标题轴并由 DisplayPassword 执行（Task3 自然路径
  Timer3 残留=0 直接显示→26；非零残留等待由 `TitleFlow::begin_password_display(delay)` 保留，Task5 接入
  全局 Timer3）。`PauseMode` 的 START 与 Joy2 A+UP 同拍按住且 EndTimer 未启动时，该拍直接排队 GoPassword
  （与旧 GoMainRoutine 先 toggle 再同帧派发 PauseMode 一致）。
- `Outcome::GameOverRequest` 被 S5 消费并转入标题 GameOver；`Outcome::EndingRequest`（电梯 `$8F`）
  被 S5 消费并转入 Ending 模式/EndGame（见 R5.6/R5.7）；保留 S1 既有死亡测试语义或按规格更新并记录。
- 暂停与游戏内进密码：仅 `GameMode=InGame` 时响应：`GameEngine` 收到 START 边沿→`PauseMode`（暂停游戏世界；
  `MainStage` 记住暂停），`PauseMode` 再收到 START 边沿→回 `GameEngine`；`PauseMode` 中 `Joy2` 的 `A+UP`
  同时按下且 **`EndTimer` 高字节 `== $FF`**（计时未启动；逃逸计时运行期间禁止退出）→`GoPassword`：
  清 `GamePaused`、`inc MainRoutine` 到 `GoPassword`，写 `TitleRoutine=$19`、`BankSwitchPending=1`、
  `SilenceMusic`、ScreenOff，帧界切到标题轴并进入 `DisplayPassword`（见 R5.2）；**GoPassword 不设置 Timer3**，
  `$19` 的 `DisplayPassword` 依据进入时 Timer3 残留值决定等待/立刻显示，Task3 按旧 asm 当前值锁定该 quirk
  （不得写死“从 GoPassword 进入必等 160 帧”）；暂停期间不推进世界，
  帧计数/RNG/定时器语义按 [core-state-machine.md](core-state-machine.md) E11/E12/E13 与真实输入/单测核对；
  任何切换都不得与死亡、WaitTimer、结局路径竞态（死亡/等待期间暂停输入按旧 asm 的 MainRoutine 条件处理）。

### R5.4 Kraid 与 Ridley

- 生成门与击杀结算沿用 S4 `ProgressState`/`KraidRidleyPresent`：
  Room 中 Kraid/Ridley 槽只在未击败时生成，且仅在正常生成时置 `KraidRidleyPresent`；
  死亡经 LDD75 结算（状态 1/2、+75 MaxMissiles 封顶、MiniBossKillDelayFlag=2/4）→ WaitTimer；
  Boss 房重进跳过；其他房间/敌表细节见 [boss-ai-tables.md](boss-ai-tables.md) 与 [game-progress.md](game-progress.md)。
- 实现 Kraid/Ridley/Lint/Nail/Fireball 的语义 AI 与动画/移动/发射/停止周期/槽上限/伤害与碰撞规则：
  具体表值、周期、坐标范围、音效/`SFXTriInitFlags` 触发以 `boss-ai-tables.md` 的 A 级表为准，本规格不重复抄表。
  恢复 `enemies/ai.rs` 的 Unsupported 为可执行路径，并保持 S3 其他敌人行为/相位/RNG 不变。
- 已知 quirk（D4 保真，登记 bug-ledger 而非修复）：Ridley 全槽占用时 `inc KraidLintCounter`；
  `@remove` 先查旧 type 表；Kraid 的 Brinstar bank1 X 保存 bug 若不可达仅登记不实现。
- 伤害规则：迷你 Boss 对导弹/波束/其他伤害的扣减与玩家武器/弹幕交互按表；Boss 房/无敌状态/死亡切换
  需与 S4 敌池/碰撞/爆炸/掉落结算一致；Boss 掉落若适用沿用 S4 CompleteDeath 逻辑。

### R5.5 Tourian、EndTimer 与逃逸

- `RoomState` 扩展提取 Tourian 特殊项（type5 Cannon、type6 MotherBrain、type7 Zebetite、type8 Rinka spawner）
  及玻璃瓦 `$98` 语义位置；不改变 S4 type2 PowerUp/type6 雕像（注意 Room kind6 与 item type6 的区别）。
- Tourian AreaRoutine 每帧顺序：Cannons 更新 → `MotherBrainStatus` 状态机 → `UpdateEndTimer` →
  `DrawEndTimerEnemy`（仅显示投影/计时语义）→ `UpdateAllZebetites` → Rinka 生成器；与 S4 其他相位按旧
  GameEngine 顺序交错，位置由 Task5 对照 asm 核对并写测试。
- Rinka：按生成器表/频率生成、撞墙/生命/伤害保持规格；Metroid 行为沿用 S3，但加入 Tourian 逃逸相关自杀/
  攻击抑制；Tourian 炮台只闪不射等规则按 asm 证据。
- MotherBrain：11 态语义枚举与转移（idle 1→受击 flash2→dying3→disappear4→timebomb dialog5→装弹6→
  爆炸7→Dead2/MB=$0A；重进 8/9；已死 A）；32 击切换 dying、FlashDelay 16/128、碰撞框接触伤害
  `HealthChange=$0200`+`isHit=$38`（含同屏表/动作条件），按 `boss-ai-tables.md`/`tourian-endgame.md` A 级表；
  死亡触发 TimeBomb 字幕/蓝门/EndTimer=9999 BCD，爆炸 120 帧后清屏/全白，进入结局电梯路径可触发。
- Zebetite 5 座：各 8 发导弹击破、每 64 帧自愈、外观档位；与导弹/爆炸弹交互；已击破/历史条件按 asm。
- 玻璃瓦 `$98`：仅导弹可破，每次命中清一块约 3×2 格区域（朝向/锚点/固定锚 `$8C` 与总高度、所需发数按
  `tourian-endgame.md` §4.5 与 C-03 待核对，不把未反解的几何写死），普通弹/波束不破、保留穿透/爆炸
  规则与既有可炸砖范围语义一致；其他区域瓦片行为不回归。
- EndTimer：`$010A/$010B` BCD 9999 写入并逐帧减、借位/停用 `$FF`、每 32 帧警报语义、归零时 MB status7/
  静音/120 帧全白；逃逸期无敌（HealthChange==0、已死、EndTimer+1!=$FF、MBStatus>=3 四守卫）、
  Rinka 生成停止/Metroid 自杀/炮台只闪不射；EndTimer 状态进入契约 `world.end_timer`。
- `$8F` 电梯：置 `AtEnding++`、`RoomPtr=0`、待切换 InitBank0、`TitleRoutine=$1D EndGame`；
  AtEnding 仅作为结局标记（不参与 ending level 判定）；电梯过渡的滚动/输入锁沿用 S4/S2 电梯语义。
- 已知 quirk：Tourian 入口小 Boss 跳过（NARPASSWORD）时强制掉落（S4 BUG-094）保留；玻璃/Enemy 相关
  `Palette00` 扩展等按 D4 登记。

### R5.6 EndGame、ChooseEnding、SamusAge 与 Restart

- EndGame 7 段语义（段0 LoadEndGFX → 1 ShowEndSamus → 2 EndSamusFlash → 3 SamusWave → 4 EndFadeOut →
  5 RollCredits → 6 Restart）；段推进条件与计时（Timer3 每 10 帧减；`$60`=960 帧、`$10`=160 帧、每 32 帧
  颜色计数、每 8 帧淡出/调色板索引、每 4 帧滚动、Page6/ScrollY>=0x88）按 [ending-routine.md](ending-routine.md)；
  显示文本/调色板/精灵/职员表数据用语义状态/索引保存在结局模块，像素表现由 L4 smoke/人看验收。
- 段0 初始化 `EndingType = JustInBailey ? 4 : 0`（`SpritePointerIndex` 相应）、清各种标志、Timer3=$60、
  调色板/音乐标记；段1 三门槛等；段2 颜色计数到 8 时调用 `ChooseEnding` + `CalculatePassword`，
  到 `$10` 进段3；段3/4/5 按表推进；段6 Restart START→清 PasswordByte00–11/UniqueItemHistory、
  按旧 asm 依 `SamusGear` 回填密码位（MaruMari/Bombs/Varia/HighJump，ScrewAttack 位沿用旧 asm
  检查 MaruMari 的 BUG）后 `InitializeGame`；`LoadPasswordData` 由这些位展开回道具历史。
- `ChooseEnding`：只看 `SamusAge+2`（非零→1）；否则 `AgeTable=[0x7A,0x16,0x0A,0x04]` 与 `SamusAge+1`
  比较得 1..5；`>=4` 置 `JustInBailey=1`；保留不查 `SamusAge+3` 的 BUG 并登记 bug-ledger。
- `SamusAge` 语义 4 字节，低字节每 256 帧（FC==0、GameMode0、MainRoutine3 条件下）递增，到 `$D0` 清 0
  进位到下一字节；密码导入/导出与 Restart 清零规则与旧 asm 一致；进入结局后不再递增。
- Ending 模式下 `flow.mode="ending"`、TitleRoutine=$1D；`ending_reached` 在首次 `TitleRoutine==$1D &&
  AtEnding!=0` 时产生（data 为此刻 `EndingType` 当前值；ChooseEnding 可能随后改变，Task6 与 oracle 核对）；
  `flow.ending_kind` 投影 `EndingType`；`flow.at_ending` 投影 AtEnding 布尔；结局结束/重启后投影清零/回标题。
- 电梯 `$8F` 触发帧保持 GameMode=game、TitleRoutine=$1D、AtEnding++，仅产生 `EndingReached`（此时
  `EndingType` 仍是段 0 运行前的旧值，首次结局为 0；下一拍 CheckBankSwitch 才切 GameMode=ending 并在同帧执行段 0，
  段 0 才写 `JustInBailey?4:0`）。Restart 段 6 同样延迟一拍回 Game（`GameModeChanged{game}` 在下一拍发出）。
  Task6 已用 `pending_ending_switch`/`pending_mode_switch` 表达该一拍延迟并加单测锁定。
- 死亡与结局的分界：MBStatus==$0A 时死亡**只跳过 40 帧等待、立即进入 `PrepareGameOver`（GameOver 路径）**，
  仍然显示 GAME OVER 与密码，不进入结局；结局只由 `$8F` 电梯触发（`TitleRoutine=$1D`）。
  `PrepareGameOver`/GameOver 的计时与 `$19` 显示流程见 R5.1–R5.3。

### R5.7 既有切片保持与事件投影

- 不改变 S1–S4 既有场景预期、golden、门禁、基线；冲突时以现有门禁/验收证据为先并在规格/计划中记录。
- `GameModeChanged{mode}` 在 `flow.mode` 变化时发出；`EndingReached{ending_kind}`/`PasswordSubmitted{accepted}`
  按 oracle 检测器条件发出（含边界：`ending_reached` 只在首次进入条件成立；`password_submitted` 仅在
  离开 TitleRoutine $19 且目标为 $18/游戏时按规则产出）；事件在 Sim 中按 EVENT_ORDER 排序去重，同帧多个
  历史/流程变化只发一条聚合事件，不重复。
- 新游戏/密码恢复/Continue/Restart 的外部可观测状态（玩家、装备、历史、区域、进度、模式）与契约字段一致。

## 5. 契约扩展

现有字段/事件已冻结（`docs/spec/presentation-contract.md`、`data/contract/observation_map.json`）：
S5 Task8 实测后 **40 字段、15 事件、34 场景**（Task8 新增 `s5-title-flow`/`s5-password-flow`/`s5-gameover-password` 三个自然 T2 场景），mapping_version
`16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d`（2026-12-20 Task7；
S5 前 35 字段/mapping `c966da26…` 为历史基线）。
S5 直接复用 `flow.mode`、`flow.title_routine`、`flow.ending_kind`、`flow.at_ending` 与
`ending_reached`/`password_submitted`（Task7 已接入 modern 与 `contract.rs` 支持集合）。

新增 5 个 `since: "s5"` 字段，全部落在已有 `world` 域（不新增 schema 域）：

| 字段 | 类型 | oracle 规则/地址 | 语义 |
|---|---|---|---|
| `world.kraid_status` | int | `ram_u8` `0x687B` | Kraid 雕像/击败状态原始字节（S4 `ProgressState.kraid_status` 投影） |
| `world.ridley_status` | int | `ram_u8` `0x687C` | Ridley 雕像/击败状态 |
| `world.bridge_spawned` | bool | `ram_bool` `0x0054` | 桥生成标记（S4 `bridge_spawned` 投影） |
| `world.mother_brain_status` | int | `ram_u8` `0x0098` | MotherBrain 状态语义枚举的原生投影（0..10） |
| `world.end_timer` | int | `ram_u16le` `0x010A` | EndTimer 两字节 BCD 原始值（如 `$9999`） |

编码冻结：modern `world.kraid_status`/`world.ridley_status` 为 u8；`world.bridge_spawned` 为 bool；
`world.mother_brain_status` 为状态数值；`world.end_timer` 用 `low | high<<8`；空/未初始化由语义默认值投影
（Task7 以实际场景/单测核对）。modern 需新增 `flow.title_routine`/`flow.ending_kind`/`flow.at_ending`
投影与 `ending_reached{ending_kind}`/`password_submitted{accepted}` 事件支持（顺序按 EVENT_ORDER）。
`contract.rs` 的 `OBSERVED_FIELDS` 与 `state_json` 同步；`tools/contract/oracle_adapter.py` 的字段
encode/检测器已具备则复用，新增字段按规则表读取；`mapping_version` 重算（40 字段/15 事件）并在 manifest、
pytest、`run.py check` 中断言；mapping 冻结后不得无声改地址/规则。

## 6. 场景与证据

### 6.1 T2 场景（Task8 实测结果，2026-12-20/21）

| 场景 id | 输入来源（无 provisions/fixtures） | 实测结果 | 说明 |
|---|---|---|---|
| `password-justin`（既有，legacy-only） | `cases/case-password-justin.txt`，JUSTIN BAILEY 自然输入 | **fail (diverge，已知 legacy 口径)** | 首分歧 `room_entered` f1196：旧 `$005A` 载房游标与 modern `world.room` 投影不同；核心恢复字段与 `game_mode_changed` f1196 一致（旧 4 帧差已对齐）。S5 语义由 `s5-password-flow` 覆盖；不修改旧 oracle/门禁 |
| `s5-title-flow` | `cases/s5-title-flow.txt`，开机→标题→START（frames 400） | **pass (match，3 runs)** | checkpoints `[100,300,310,350,351,400]`；观察 flow 4 字段与 `game_mode_changed`（f310 START 进入 StartTransition、f351 Game），不改变 `boot-title-start`/`s1-title-start` |
| `s5-password-flow` | `cases/s5-password-flow.txt`，克隆 `case-password-justin` 自然输入（frames 1400） | **pass (match，3 runs)** | checkpoints `[1207,1400]`；观察 flow/player/`item.history`/`item.power_up_slots`/`world.area`（避开标题期未初始化 health 与 `world.room` 瞬态） |
| `s5-gameover-password` | `cases/s5-gameover-password.txt`，自然死亡→GameOver→密码显示→START（frames 4200） | **pass (match，3 runs)** | `player_died` f3255；稳定阶段检查点 `[3255,3400,3699]`，观察 `flow.mode/flow.title_routine/player.health`；不宣称逐帧死亡动画一致 |
| Boss/Tourian/Ending 全流程 | 无稳定自然输入 | **T2 缺口** | 单测/集成覆盖：Task4 Boss AI/生成门/击杀、Task5 Tourian/MB/EndTimer/逃逸/电梯 Ending、Task6 EndGame/ChooseEnding/SamusAge/Restart；不伪造场景 |

既有场景回归：全 34 场景（Task7 后 31 + Task8 3）在 mapping 更新后重采 oracle 并跑 modern 对比。结果（详见
`docs/findings/stage5-slice5-flow-narrative.md` §4）：20 pass(match；旧 S1 4 + S2 9 + S3 2 + S4 2 + S5 3)、
2 既有 S3 已知时序偏差（`s3-enemy-death-drop` f1231、`s3-enemy-touch-damage` f1400）延续、11 个 legacy-only
场景（7 个 `room_entered` 瞬态 + `door-transition` flow.mode + `killenemy` not_covered + 2 个 elevator
legacy 参数 capture_fail）、1 个 T1（`t1-any-6725m` modern 不支持 S6 `sfx_triggered`，oracle 重采 28690 帧
无 `ending_reached`）。所有 scenario_case 输入为自然输入；无 provisions/fixture。

### 6.2 显式缺口（不伪造）

- `s4-red-door` 既有 T2 缺口延续（S4 findings 已登记）。
- S3 两项已知时序偏差（`s3-enemy-death-drop` f1231、`s3-enemy-touch-damage` f1400）延续，不在 S5 悄悄宣称修复。
- **Boss/Tourian/Ending 全流程自然 T2 缺口**：无稳定自然输入（Boss 生成门→四 Boss→Tourian→MotherBrain→结局），
  Task4/5/6 单测与集成测试覆盖（记录见 findings §2.3 与 Task4–6 verifier pass 记录），不伪造/不用 provisions。
- **T1 any% 不达结局**：`t1-any-6725m` oracle 重采 28690 帧，事件 `game_mode_changed:5, area_changed:1,
  room_entered:47, player_shot:42, sfx_triggered:238, player_died:2, player_jumped:1`，无 `ending_reached`/
  `item_collected`/`enemy_killed`/`password_submitted`；末帧 game/health768/x4/ending_kind0；movie provenance
  为 `metroid-anyp-3666.bk2` 28690 帧，并非到结局完整录像。modern capture 因 S6 `sfx_triggered` 未实现失败。
  列为阶段 2 整体出口缺口（不修改门禁/阈值/旧 trace，不伪造 ending）；需 S6 音频与完整通关输入后续补齐。
- **old `room_entered` 瞬态/legacy 场景**：`boot-title-start`/`input-conflict`/`jumpledge`/`leftwalk`/
  `password-justin`/`shoot-aim-down`/`shootprobe` 首分歧为 `room_entered`（旧 `$005A` 载房游标 vs modern
  `room_load_window.target_room`/255；中间游标帧不入 S2 契约比较）。属既有 legacy-only 口径，未改门禁；
  `s5-*` 场景不观察该瞬态；如需改善须另立 S2 契约任务。
- **死亡动画时序差**：oracle Dead 48 帧/Exploding 73 帧 vs modern Dead25/Exploding40，`game_mode_changed`
  early16 帧（oracle f3378 vs modern f3362）；按 m41866 冻结逐帧拟合，`s5-gameover-password` 用稳定阶段检查点，
  差异登记 findings §2.4。
- **结局文本/职员表/调色板/像素冻结**不作 S5 T2；L4 smoke + 人看录屏是后续阶段出口要求。

## 7. 旧核心差异与边界

- 旧 core（`crates/game-core`）仅作语义对照与证据溯源，新内核不依赖、不复制；S1–S4 已实现语义为基线。
- 已登记已知 quirk/差异（D4 保真，不得顺手修复）：
  - `ChooseEnding` 只查 `SamusAge+2` 不查 +3（`ending-routine.md` BUG）；`Ridley` 全槽占用时
    `inc KraidLintCounter`；`@remove` 旧 type 查找；Tourian NARPASSWORD 跳过小 Boss 强制掉落
    （`tourian-gate.md` BUG）；`MotherBrain` death 后 `ObjAnimDelay` 不清的 asm 自陈 bug 等
    （`tourian-endgame.md`）；Tourian 入口/配额行为与 BUG-094 保持 S4 状态。
  - 旧 core 的 `GameEngine` 曾在 `frame/tick.rs:660` 错把 `$687B` 当 MBStatus；该误读已由旧 core 在 2026-11-20
    修复（`frame/tick.rs:745-750` 与测试），新内核 MBStatus 真址为 `$0098`，不复制历史错误。
  - 旧 core `ending/` 未实现结局（仅逻辑骨架/私有槽事件错位）；S5 以语义方式重写，不复刻错误。
  - Kraid Brinstar bank1 专属 `X` 保存 bug 不可达：仅登记不实现。
- 旧 core 密码/标题语义与新内核领域类型映射由 Task1–2 建立；任何与旧 asm 冲突以 ROM/m1disasm/FCEUX 为准。

## 8. 证据锚（可直接回放/核对）

- 状态机/标题/密码：`docs/spec/core-state-machine.md` §1–§6、§9；`refs/m1disasm/SRC/prg0_title.asm`
  `CheckPassword/GameOver/DisplayPassword/WaitForSTART/InitializeStats/InitializeGame/LoadPasswordScreen/
  EnterPassword/ChooseStartContinue/EndGame`；`crates/game-core/src/title/mod.rs`、`ui/password.rs`
  （旧 core 仅作为对照快照 `f922c960`）。
- 死亡：`docs/spec/player-death-chain.md` §1–§4；`docs/spec/tourian-endgame.md` MB death 段。
- Boss/Tourian：`docs/spec/boss-ai-tables.md`、`tourian-endgame.md`、`tourian-gate.md`、`game-progress.md`
  的 A/B 级表与复现命令；具体 asm 地址见各 spec §8。
- 结局：`docs/spec/ending-routine.md` §1–§5；`docs/spec/game-progress.md` §3。
- 契约：`data/contract/observation_map.json`、`tools/contract/oracle_adapter.py`、
  `crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs}`、`docs/spec/presentation-contract.md`。
- 验收：`docs/spec/acceptance-paradigm.md`、`docs/spec/modern-kernel-foundation.md` §4.2。

## 9. 工作包（对应实施计划 Task）

| WP | 范围 | 主要产物 |
|---|---|---|
| WP5.1 | 流程/密码领域模型与事件 | Task1：`game-domain` 密码 codec/状态类型、新事件/测试 |
| WP5.2 | 标题/菜单/Continue/密码输入校验与恢复 | Task2：扩展 flow、password 输入状态、Sim 接线 |
| WP5.3 | 死亡→GameOver/WaitTimer/Outcome | Task3：GameOver/Continue 状态、240 帧冻结、S1 兼容 |
| WP5.4 | Kraid/Ridley Boss | Task4：Boss 语义 AI/弹幕/结算/生成门 |
| WP5.5 | Tourian/EndTimer/逃逸 | Task5：特殊项、Rinka/Zebetite/MB/玻璃/EndTimer/电梯 |
| WP5.6 | 结局与重启 | Task6：EndGame 7 段/ChooseEnding/SamusAge/Restart |
| WP5.7 | 契约与工具 | Task7：5 字段+modern flow 字段/2 事件+mapping/校验 |
| WP5.8 | S5 场景/证据 | Task8：T2 场景、T1 尝试、旧场景回归、findings |
| WP5.9 | 收口文档 | Task9：findings/ledger §14/开发计划/计划勾选 |
| WP5.10 | 出口复核与收口 | Task10：`v-stage5-exit` pass、spec 状态、提交合并 |

## 10. 假设与待验证项（实施前/各 Task 核对；未验证不得当已证实）

1. 标题服务态的精确帧数/ClearAll 跨 NMI 帧计费（`$17` 三帧冻结等）与 `TitleRoutine` 投影：以 oracle
   `boot-title-start`/`password-justin` 和 m1disasm 指令核对；Task2 发现不一致时更新 spec 日期更正并记录。
2. 密码字符表/5×13 网格以及 NAR 特殊密码的输入字符序列（`NARPASSWORD` 字符映射）；Task1/2 以
   `refs/m1disasm/SRC/prg0_title.asm` 与旧 core 测试向量取证（需可复现命令）。
3. `PasswordBitmaskTbl`/`UniqueItemSearch` 越界与 `LoadUniqueItems` 的精确 quirk 及是否可影响密码导出/恢复：
   Task1/2 核对并在 bug-ledger 登记；不可证据不足时只采用已证实行为并在 spec 待验证项保留。
4. `password_submitted` 事件在自然密码/GameOver 路径是否触发（检测器只在离开 `TitleRoutine=$19` 且
   目标为 `$18` 或 GameMode=0 时产生；合法提交路径可能不触发）：Task7/8 实测并据此更新场景观察项。
5. `ending_reached` 触发帧的 `EndingType` 初值（段0 初始化 0/4，ChooseEnding 在段2 才改变）与 oracle data
   一致性：Task6/7 以 oracle/旧 asm 核对；不凭猜测改事件语义。
6. WaitTimer 240 帧的精确起止帧（拾取/延时旗消费当帧 vs 下一帧冻结）、Timer3 起点 24、FrameCount/RNG/
   Timer 推进顺序：Task3 以旧 asm 与场景/单测锁定并记录；冻结在 Task8 场景如需后续帧须登记 S5 范围。
7. Kraid/Ridley/MotherBrain 各攻击表、弹幕槽上限、伤害与碰撞、Zebetite/Rinka/玻璃/EndTimer 的精确常量：
   `boss-ai-tables.md`/`tourian-endgame.md` 中 A/B 级表为准，Task4/5 逐项核对并单测；未引用项不臆测。
8. `EndGame` 文本/VRAM/44 条职员表/调色板/精灵表内容与帧时间轴：S5 只做语义/流程和可读显示，
   像素/文本逐字节不做冻结验收；Task6/8 如实登记为表现层边界（L4 smoke + 人看录屏）。
9. T1 any% `eien86-6725M.inputlog` 与旧 trace/provenance 不一致、旧捕获缺 item/ending 证据且存在死亡/
   时序分歧：Task8 已于 2026-12-21 重采 28690 帧并记录为不达结局（无 ending_reached、末帧 game），
   按 §6.2 登记阶段2出口缺口，不伪造；modern 仍因 S6 `sfx_triggered` 未实现 capture_fail。
10. S5 新契约 5 个 `world.*` 字段的 modern 编码/空值默认/场景采集：Task7 规范并测；若 oracle 字段类型/规则
    与假设不符，先回改规格再实施（不改阈值/门禁掩盖）。
11. 结局阶段 `EndingType>=4` 设置 JustInBailey 与密码显示的耦合、以及 Restart 后 `InitializeGame` 状态
    清零/装备保存语义：Task6 已以 `ending-routine.md` 与 asm 核对并用单测锁定（含 5 个密码位回填与
    ScrewAttack 检查 MaruMari 的旧 asm bug；见 R5.6 与 Task6 verifier 三轮 pass）。
12. Task8 实测更正（2026-12-21）：`password-justin` 受旧 `$005A` 载房游标投影影响仍 fail(diverge)；S5 语义改由
    `s5-password-flow` T2 pass 覆盖。`s5-gameover-password` 死亡动画帧长与 modern 有 16 帧差（Dead48/
    Exploding73 vs 25/40），按 m41866 仅以稳定阶段检查点验证。T1 modern 因 `sfx_triggered`（S6）未支持而
    capture_fail；oracle 已重采且无 ending。详见 findings。
