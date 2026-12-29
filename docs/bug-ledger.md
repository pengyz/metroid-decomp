# Bug 台账（docs/bug-ledger.md）

> 用途：登记**原版（ROM/oracle 行为）的 bug 与 quirks**。按 AGENTS.md D4/§6：
> Stage A **保真保留**原版行为，只登记不修；代码侧以 `// BUG-xxx: 保留原行为` 引用；
> 差分测试遇到已登记 bug = "已知偏差"，基线显式 TOLERATED 并注明 BUG 编号。
>
> 内容维护归 **verifier**（master-plan §4）；本 stub 由 captain 于 2026-10-12 创建
> （轮次日志 round-007，t3 门禁 docs-links 预扫描发现 AGENTS.md §6 引用本文件缺失，
> 裁定方案 A 补齐脚手架）。

## 登记格式（AGENTS.md §6）

```markdown
## BUG-xxx: <一句话现象>
- 现象: <可观察行为描述>
- 复现: <scenario/输入序列/ROM 偏移>
- 影响: <对差分验证/玩法的影响>
- 证据: <trace id | bank:addr | rom:offset | shot:file>
- 处理: Stage A 保真保留（代码注释引用 BUG-xxx）；Stage B 修复计划：<无/说明>
- 登记: <日期 / 登记人>
```

## 验收口径（2026-12-26 用户裁定）

- **引擎保真（D4 不变）**：Stage A 保留原版 quirks/bug，只登记不修；Stage B 修复。
- **验收走无 bug 路线**：通关/演示录像不得使用卡墙、卡门、穿墙、离屏冻结、空中弹跳、2P A+UP 重置等 glitch（见 BUG-092/112–115）；本台账是「验收禁用技巧」与「Stage B 修复清单」的单一真相源，须建全。
- 当前 `movies/lordtom-metroid-100p.fm2`（TASVideos 2305S）是 100% TAS，作者自述使用 Up+A 重置、door glitch、morph-jump 穿单层墙、offscreen crawler 冻结、空中弹跳等 ⇒ **仅作内部状态对拍/机制验证输入，不作验收路线**。

## 台账（编号递增；证伪不删历史，原地标注更正）

<!-- 新登记追加在下方，按编号递增；证伪不删历史，原地标注日期更正（AGENTS.md §3.6） -->

## BUG-001: morph×楔交互=游戏态损坏（radius 0 退化+位置冻结）

- 现象: morph 球态行进撞楔（球盒 16px 跨 8px 瓦壁——$5D 类）后 un-morph——
  status=8（站立）但 radiusY/radiusX=0 退化+位置冻结（speedY=$FD 持续上推）——
  Samus 卡死不可动；
- 复现: sc-elevator-ride f3380-3750（morph×楔交互）——
  morph 触发（x>120 down）→球滚→撞楔（$5D 壁 x 143）→UP 脱球→状态损坏；
  探针实录：stat($300) 7→8/radiusY($301)=0/radiusX($302)=0/speedY($308)=$FD/ScrY($52)=200 冻结；
- 影响: **差分验证需登记为已知偏差**（TOLERATED+BUG-001 引）——game-core 移植
  面需保真复现（Stage A 保留 quirk——D4）——玩法影响=楔区 morph=永久卡死；
- 证据: 三环探针输出（docs/spec/map-connectivity-graph.md §38）；
  SetSamusRoll/SamusRoll/ObjectCheckMoveUp 指令流（07:D0B5/D0E1/E7A2）；
- trace id: analysis/traces/sc-elevator-ride.frames.jsonl f3380-3750（探针窗）；
- Stage 处置: **Stage A 保真不修**（D4）——代码侧注 `// BUG-001`（porter 移植时引用）；
- 登记: 2026-10-19 decomp（lead D4 台账令）

## BUG-002: Ridley 共用 KraidLintCounter($7E)=弹种计时互扰

- 现象: Ridley 战斗弹种（fireball）发射计时读写 **KraidLintCounter($7E)**——
  Kraid lint 计时表被 Ridley 复用（m1disasm 注："Accidentally used by Ridley too"）——
  两 boss 计时面共享一址；
- 复现: 机制级（代码链）——Ridley 弹种计时路径读 $7E（Kraid lint 计时）——
  触发条件=Ridley 战斗中 fireball 发射计时与 Kraid lint 计时同域；
- 影响: **计时互扰**（若两 boss 同域计时=互相干扰——正常流程单 boss 无感）——
  差分验证登记为已知偏差（TOLERATED+BUG-002 引）——game-core 移植保真复现
  （Stage A 保留 quirk——D4）；
- 证据: constants_ram:627-628（KraidLintCounter $7E 注+KraidNailCounter $7F 注——
  "Accidentally used by Ridley too" 原注）+prg4:171-173（Kraid 弹种派发）+
  prg5:173-174（Ridley 弹种派发）；
- trace id: 未采（boss 战斗场景未达——代码链实证代：disasm 注+RAM 图双锚）；
- Stage 处置: **Stage A 保真不修**（D4）——代码侧注 `// BUG-002: 保留原行为`（porter
  移植 KraidLintCounter/fireball 计时路径时引用）。

## BUG-089：L4 f1000/f1150 残差=渲染/采样时序类（非内容分歧）

- 现象：case-002 f1000/f1150 rust↔emu 截图差 11267/11256px（顶壁/柱纹区）。
- 定性（终结判（2026-10-28））：Mesen2 PPU 真值逐瓦核=**CHR/名表/属性/调色板四面
  全同**（零内容分歧）⇒残差=渲染/采样时序（精灵帧位/细滚相位/截屏瞬间）——
  docs/findings/scroll-content-mapping.md §5。
- 复现：`python3 tools/l4_diff_run.py run-all`（f1000/f1150 点位）+双侧 ppu.hex 对拍。
- 影响：Stage A 像素级验收面（记账容忍（D4））；真值链=语义代码↔Mesen2 RAM/trace
  机器对拍（四面同已证内容一致）。
- trace id：analysis/traces/case-002-door-blue-interaction_f01000_neighbor-room.ppu.hex。

## BUG-090：全程无音乐/音效——shell 音频输出=v1 桩（架构缺口头（待用户裁））

- 现象：用户实测④全程无音乐/音效。
- 定性（终结判（2026-10-28））：声音链全通至 **PcAudio v1 桩**——sound 域产出
  apu_events（sound/mod.rs（域测钉））→sound_hook::sound_dispatch_chain（nmi.rs:203
  （生产径））→mem.write_io($4000-17)→**apu_log 捕获**（memory.rs:49-51（壳层消费源））
  →drain_apu（game-shell-pc/lib.rs:191）→**PcAudio=写流记数不合成**（lib.rs:3/:69
  「音频=v1 桩（cpal 合成随件登记）」）——**无音频设备输出**（架构缺口头（预告类））。
- 处置（lead 裁定）：**不修**——Stage A 视频对拍即可（音频=扩展缝）——待用户裁音频
  方案（cpal 合成随件）。
- 影响：听觉面（非像素验收面）。
- trace id：（apu_log（FrameMemory 内（.ppu.dump 同步面随件））。
- 【2026-12-21 更新 / S6 Task8 重估】旧“PcAudio=v1 桩不合成”描述已不适用：legacy `PcAudio` 已合成并可
  `--audio-log/--audio-dump` 落 WAV；modern `--kernel modern --headless --audio-dump/--audio-log` 已在
  Task4 接通，本 Task8 补齐 modern 开机 `$4015=$0F/$4011=0`（旧 `prg7_engine.asm:175-177`），
  两场景 WAV 实测非零 PCM/无削波，用户试听确认音效/音乐可听、无明显卡顿或爆音（见 `docs/findings/stage6-slice6-audio.md` §7.1）。**状态：关闭（已解决；2026-12-21 用户听感确认音效/音乐可听、无明显卡顿或爆音）**；保留历史记录。默认路径仍为 legacy（modern 仅 `--headless`），阶段2整体出口仍待 T1 到结局+用户看录屏与默认路径切换，不据此宣称阶段2完成。

## BUG-091：IsObjectVisible 竖滚径轴错配——radiusX 对比 ScreenY（原版怪癖，D4 保真）

- 现象：竖滚房（ScrollDir&2==0 走 VertScrollCheck 07:DFF6）的敌可见性判把
  **radiusX（$09）**与 **ScreenY=y−ScrollY（$10）**做 `cmp`——敌可见 ⟺
  y≥ScrollY 且 radiusX≥y−ScrollY。横向语义应为 radiusY（纵轴跨度）或屏界常量；
  敌在屏内但距屏顶超过 radiusX 即被判不可见（Resting 敌 UpdateEnemy 整体跳过、
  不绘制不激活）。
- 证据：prg7_engine.asm 07:DFF6 `CPY $FC`→`A5 09/C9 10`（radiusX cmp ScreenY）；
  m1disasm 原注自嘲「;why is $09 (radius x) used, but not $08 (radius y)?」
  （:6494 区 IsObjectVisible 头注）——原作者怪癖非转录错。
- 定性：原版行为（D4 保真保留；Stage B 可考虑按轴语义优化）。case-001 走横滚径
  （ScrollDir=0x1E，&2≠0→HorzScrollCheck 轴匹配）未触发——影响面=竖滚房敌可见性。
- 复现：units/房内敌 y=40/radiusX=2/ScrollY=0 竖滚径判不可见（asm 读证即可复现）。
- 影响：竖滚房 Resting 敌激活/绘制时序（玩家可见为「敌睡到屏幕顶部附近才醒」——
  原版即如此）；Stage A 一致性对拍按原版语义。
- trace id：analysis/traces/case-crawlprobe.frames.jsonl（敌槽 d5 bit1 时序面）。

## BUG-092：2P 手柄 A+UP = 放弃当前进度回密码屏（无确认）

- 现象: 游戏中（`MainRoutine=5 PauseMode`）按住 **2P** 手柄的 `A+UP`，游戏立刻放弃当前进度、
  切到密码输入屏（`MainRoutine 5→6 GoPassword`）。没有「确认/取消」对话框，也没有存档提示——
  1P 手柄的 A+UP 什么都不做。
- 复现: 任一录像/场景在暂停态把 2P 的 `A|UP`（`$88`）喂进去即可；A 级实测=
  `movies/lordtom-metroid-100p.inputlog` 的 **f22449** 起（帧号即行序，p2 列=0x88），
  emu 与 rust 两侧 `MainRoutine` 同在 f22451 由 5 变 6。
- 影响: 录像对拍必须实现 2P 通道（已做：`joy2` 通道 + `emu.setInput(btn,1)` + `FrameMemory.joy2`），
  否则 f22449 之后整段不可比。**不影响** 1P 玩法。
- 证据: asm `PauseMode ; 07:C9B1`（`refs/m1disasm/SRC/prg7_engine.asm:2139`）：
  `lda Joy2Status / and #BUTTON_A|BUTTON_UP / eor #BUTTON_A|BUTTON_UP / bne @RTS` →
  查 `EndTimer+1` → `sta GamePaused / inc MainRoutine`；rust 侧 `crates/game-core/src/frame/tick.rs:410`。
- 处理: Stage A 保真保留（代码注释已引 BUG-092）；Stage B 若要改，应改为「暂停菜单里显式确认」。
- 验收禁用：lordtom 100% TAS 里 11 次 Up+A 重置（sched `joy2` 帧 22450/45740/64584/68935/77268/78025/91033/91789/97496/100475/105808）即此 quirk；无 bug 验收路线不得使用。
- 登记: 2026-11-16 / lead（用户裁定 D4：保真保留，不修成对话框）

## BUG-093：DrawRoom 跨帧停顿的落帧模型未还原——Rust 在门厅/竖井装载时少停 5–8 帧（已知偏差，D4 保留）

- 现象：门/竖井进入新房时，原版 ROM 的 `DrawRoom` 在 IRQ 内按预算逐帧绘制、期间主循环停顿
  （`$1A` 冻结 5–8 帧）；Rust 用 `fceux` 对拍显示该类装载的**停拍落帧**与 ROM 不同：整窗
  600 帧读数为 Rust `571/126`（相比 f467/f484/f485 三处 0B）而 ROM 期望 `569/128`，
  即 f484/f485 两页各差 1 帧或 1 字节（`$0441/$0451` 等）。
- 复现：`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog
  --frames 600 --start 28 --emu fceux --allow-rust-missing --out /tmp/bug093`
  → `compared=571 diverge=126 首分歧=f467 $0405 5B`（本机实跑）；事件轴读同一次产物：
  `python3 tools/event_axis.py --emu-rams /tmp/bug093/emu-traces/run1/rams.bin
  --rust-states /tmp/bug093/rust.state.jsonl --start 28 --end 600 --segments builtin`。
- 影响面（量化）：仅 `is_load`（`scroll.rs` Full 装载）与 `DrawRoom` 在途的门厅；本机 600 帧窗内
  受影响帧 **f467–f485**（装载序列），morphball 侧的装载点在 **f7（房 0x09）/ f28（房 0x17）/ f52（房 0x08）**；
  单次停顿量按 #517 公式 `pause_frames = floor((28454+work)/29780)` 为 **5–8 帧**（窗口对应值，见 #526），
  本机实测该窗最大偏差 = **2 帧相位**（Rust `571/126` vs #519 预算注入目标 `569/128`；后者是注入后的预算目标，
  不是 ROM 直接采集）。对 T1（可玩/通关）**无影响**（`playable_gate.py` 只读 `$6883/$6872/$7B`）；
  对 T2（事件轴）只在 `S2 InArea=0` 段出现相位片段（#533 吸收后首分歧 f484）；T3（帧轴）该窗 `$04xx` 1–10B 差。
- 五次否证指针（全部指向「单靠现有可用信号无法同时兑现 569/128 与 morphball 金值」）：
  - #517 `docs/findings/drawroom-pause-model.md`（预算公式与候选）；
  - #526 `docs/findings/drawroom-pause-frames.md`（`RoomPauseBudget` 落地、零接线）；
  - #531 `docs/findings/drawroom-pause-binding.md`（`$17/$08/$09` 表与 morphball 三房实测）；
  - #532 `docs/findings/drawroom-pause-wiring-v2.md`（注入试错：569/128 ⇔ morphball 红）；
  - #537 `docs/findings/drawroom-r3.md`（room23 单点、首载房集合，证明需房号/帧号特判）。
- Stage A 保留理由（D4）：原版停顿本身存在，Rust 只是落帧模型不同；差异是时序/相位，不是新增行为；
  修复需显式 `LoadKind` 或房号特判（属 Stage B 设计），Stage A 以对拍报告引用本编号解释该窗差异。
- 登记：2026-12-12 / #544（Human 定「已知偏差」）。

## BUG-094：Tourian 房间掉落配额失败时原版 `LDD5B` 用同一随机数无界重试（Stage A 有界守卫保留）

- 现象：`EnemyCompleteDeath` 的 `LDD5B` 在 `InArea == Tourian`（`$13`）时把
  `MissilePickupQtyMax/Cur`、`EnergyPickupQtyMax/Cur` 复位为 `1/0`，并用同一
  `RandomNumber1` 重新进入 `LDD30`（`prg7_engine.asm:5995-6016`）。若该随机值对应
  的掉落类型仍无法通过配额/能力门（例如导弹落但 `MaxMissiles == 0`，或大能量落但
  `L968B[type] & 1 == 0`），原版会再次走 `LDD5B`，形成无界循环。
- 定性：原版 1986 ROM 的呼吸边界；非新内核引入。
- 复现：Tourian 区（area=3）非 type2/4 敌人死亡，`rng.random_number_1 = 0x10`（导弹 0x80），
  `player.max_missiles = 0`，见 `crates/game-rules-nes/src/enemies/common.rs`
  `task6_tourian_pickup_retry_is_bounded_when_max_missiles_zero`。
- 影响：仅 Tourian 掉落配额已满/能力门拒收时的重试路径；正常房间与 S3 行为不受影响。
- 处理：Stage A 保真登记（D4），新内核 `complete_enemy_death` 在同 RNG 重试一次后仍失败时
  按 remove（`status = 0`）结束，避免真实循环；代码处引用 BUG-094。Stage B 若改为可玩性
  修复，应改为确定性重采样或直接无掉落。
- 登记：2026-12-19 / stage3 Task6
- 附注（小Boss 路径不可达）：`LDD75` 的 `bne LDD5B` 跳过 `ReadTableAt968B` 与
  Pickup/type/timer 覆盖，直接进入 Tourian 配额复位；原版此时 `Temp00`（L968B 缓存）
  未刷新，大能量门读 stale 值。Tourian 区不存在小Boss，该组合不可达；新内核按
  `Temp00 = 0` 做确定性处理，仅在 Tourian 小Boss 组合下记录此近似。

## BUG-095：原版 SamusInit 误写 PipeBugHoles.1.y 为 $FF（槽位初始化错位）

- 现象：`SamusInit` 初始化 `PipeBugHoles` 四槽时，用 `ldx #$FF` 依次写
  `PipeBugHoles.0.status`、`PipeBugHoles.1.status`、`PipeBugHoles.1.y`、
  `PipeBugHoles.2.status`。代码自带注释（BUG! ... should be PipeBugHoles.2.status
  and PipeBugHoles.3.status）表明第 3 个 `stx` 本应写 `PipeBugHoles.3.status`，
  却写成了 `PipeBugHoles.1.y`。
- 定性：原版 1986 ROM 的初始化笔误；非新内核引入。
- 复现：`refs/m1disasm/SRC/prg7_engine.asm:1983-1991`（`ldx #$00; stx SamusInvincibleDelay;
  dex; stx PipeBugHoles.0.status; stx PipeBugHoles.1.status; stx PipeBugHoles.1.y;
  stx PipeBugHoles.2.status`）。
- 影响：槽 1 的 y 被固定写成 $FF（255），CreatePipeBugHole/`PipeBugHoles` 碰撞后
  以槽 1 为目标时读取 y=255；槽 3 的 status 保留 RAM 原值（新内核初始为 0）。
- 处理：Stage A 保真登记（D4），新内核在玩家创建处（`crates/game-rules-nes/src/sim.rs`）
  设 `pipe_bug_holes[1].y = 255` 并保留槽 3 status=0 现状；代码处引用 BUG-095。
  Stage B 若修复初始化笔误，应改为清 `.2.status`/`.3.status` 而让槽 1 y 保持 0。
- 登记：2026-12-19 / stage3 Task9

## BUG-096：NMI 覆盖 Temp00/Temp01 不恢复

- 现象: NMI 例行直接改写零页 `Temp00_Diff($00)`/`Temp01_DiffHi($01)`，被 NMI 打断的例程（如 `UpdateAttrib`）会丢掉正在用的临时值。
- 复现: 读 `constants_ram.asm` 的 asm 自注（`:248-249`）。
- 影响: NMI 与主线程竞争窗口内的属性/碰撞临时值（原版时序 quirk）；常规输入不必然复现。
- 证据: `refs/m1disasm/SRC/constants_ram.asm:248-249`（asm 自注 "BUG! NMI routine overwrites Temp00 and Temp01 without restoring their value"）。
- 处理: Stage A 保真登记（D4）；Stage B 若要修，NMI 内保存/恢复 `$00/$01`。
- 登记: 2026-12-26 / lead（bug-ledger 建全）

## BUG-097：标题星光精灵图块 `$C5` 应为 `$C7`

- 现象: Intro 星光 `IntroSprs.0.tileID` 在 `$C6`/`$C5` 之间交替（`eor #$C6~$C5`）；asm 注「应为 `$C6` 与 `$C7`」。
- 复现: `prg0_title.asm:843-850`。
- 影响: 标题屏星光 tile 错一个（视觉）。
- 证据: `refs/m1disasm/SRC/prg0_title.asm:843-850`。
- 处理: Stage A 保真登记（BUG-097，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-097 建全补录）

## BUG-098：InitCrossMissile 表结束哨兵错与 PPUCTRL_ZP 比较

- 现象: 初始化十字光标精灵时 `lda InitCrossMissile0and4Tbl,x / cmp PPUCTRL_ZP / beq @endIf_A` 用来跳过 `$FF` 占位项；此处 `PPUCTRL_ZP=$90`，asm 注本应 `cmp #$FF`。结果 `$FF` 占位项不会被跳过（写入相应 IntroSprs 字段），等于 `$90` 的表项会被错误跳过。
- 复现: `prg0_title.asm:972-1007`（表定义 `:1007-1030`）。
- 影响: 标题 Intro 十字光标精灵的初始字段被 `$FF` 填充/个别项错跳；仅标题画面。
- 证据: `refs/m1disasm/SRC/prg0_title.asm:972-1007`。
- 处理: Stage A 保真登记（BUG-098，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-098 建全补录）

## BUG-099：UniqueItemFound 搜索多查一项越界

- 现象: 唯一道具查找循环末尾 `cpx #(ItemData@end-ItemData)/2+1.b`——多查 1 项，读过 `ItemData` 表尾 1 字节；若表外字节等于待查项值会误命中。
- 复现: `prg0_title.asm:1582-1591`。
- 影响: 道具历史/密码展开的唯一道具搜索（表外字节取决于 ROM 布局）。
- 证据: `refs/m1disasm/SRC/prg0_title.asm:1582-1591`（asm 自注 "BUG! This checks one item too many and goes oob of the ItemData table"）。
- 处理: Stage A 保真（保留越界 quirk；见 `docs/spec/stage5-slice5-flow-narrative.md:185` 要求）。
- 登记: 2026-12-26 / lead（BUG-099 建全补录）

## BUG-100：Restart 回填密码把 Screw Attack 位检查写成 MaruMari

- 现象: `Restart` 清空 `PasswordByte/UniqueItemHistory` 后按 `SamusGear` 回填位：写 Screw Attack 位时 `lda SamusGear / and #gr_MARUMARI / beq @endIf_ScrewAttack`——本应检查 Screw Attack（asm 注），却检查 MaruMari；因 MaruMari 必需，New Game Plus 下 Screw Attack 位恒写入（asm 注：导致新游戏+ 里拿不到 Screw Attack）。
- 复现: `prg0_title.asm:3681-3695`。
- 影响: 结局后 Restart 的密码位（具备/未具备 Screw Attack 差异）。
- 证据: `refs/m1disasm/SRC/prg0_title.asm:3681-3695`；现代内核 `crates/game-rules-nes/src/sim.rs:2039-2041` 注释保留。
- 处理: Stage A 保真登记（新内核保留）；Stage B 改查 `gr_SCREWATTACK`。
- 登记: 2026-12-26 / lead（BUG-100 建全补录）

## BUG-101：站立态按 Select/Start 使火焰动画只播一帧

- 现象: `SamusStand` 清掉 Select/Start 位后若还有按键，调 `SetSamusStand_NoFootstep`（asm 注：应改 `ClearSamusMovementX`）——把横向运动清零并播单帧动画，导致火焰动画只播一帧。
- 复现: `prg7_engine.asm:2738-2746`。
- 影响: 站立状态 Select/Start 组合下的 Samus 站立/火焰动画（视觉）。
- 证据: `refs/m1disasm/SRC/prg7_engine.asm:2738-2746`（asm 注 "BUG: fire animation only plays for a single frame"）。
- 处理: Stage A 保真登记（BUG-101，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-101 建全补录）

## BUG-102：球态脱球动画索引在按 Up 时错一帧

- 现象: `SamusRoll` 脱球路径 `dec Samus.animIndex`；asm 注 "set unroll anim (BUG: this is only true if up not pressed)"——按 Up 触发脱球时 unroll 动画帧不对。
- 复现: `prg7_engine.asm:3644-3646`。
- 影响: 脱球 4 帧展开动画帧位。
- 证据: `refs/m1disasm/SRC/prg7_engine.asm:3644-3646`。
- 处理: Stage A 保真登记（BUG-102，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-102 建全补录）

## BUG-103：Door_DeleteOffscreenEnemies 槽遍历偏移错（`#$60/#$20` 应为 `#$50/#$10`）与 PipeBugHole 槽 0 漏删

- 现象: 门换装时清离屏敌人循环 `ldx #$60; sbc #$20; bpl` → 遍历偏移 `$60/$40/$20/$00`（访问槽 6=EnProjectiles.0 与槽 4/2/0，漏掉槽 1/3/5）；`@deleteEnemy` 读 `Ens.data05,x` 的 bit1，不可见时把 `EnsExtra.status,x` 清 0。同一例程随后 PipeBugHoles 循环 `ldx #$18; sbc #$08; bne` → 偏移 `$18/$10/$08`，**槽 0 不被访问**（`bne` 到 0 即退出），仅 `hi` 与当前名表相等才清 `status=$FF`。
- 复现: `prg7_engine.asm:4233-4250`；legacy 已保真实现 `crates/game-core/src/world/door.rs:55-90`，测试 `crates/game-core/src/samus/handler.rs:2165`。
- 影响: 门滚动删除离屏对象（原版 quirk）；Stage A 保真。
- 证据: `refs/m1disasm/SRC/prg7_engine.asm:4233-4250`（asm 自注） + 上述代码。
- 处理: Stage A 保真；新内核 `game-rules-nes` 当前未见同例程（fidelity 待补/核对）。
- 登记: 2026-12-26 / lead（BUG-103 建全补录）

## BUG-104：门碰撞只置低 3 位 `isHit`（不扣血/不击退）

- 现象: `CollisionDetectionDoor_KnockSamusBackIfCollided` 落到 `SetSamusIsHitFlagsY`（应像 `KnockSamusBackIfCollided` 那样调 `SetSamusIsHitByEnemy`）；bit5 未置 ⇒ `CheckHealthStatus` 忽略该 isHit，门碰撞不造成伤害/击退。
- 复现: `prg7_engine.asm:10483-10494`。
- 影响: 门碰撞的受击反馈（原版 quirk）。
- 证据: `refs/m1disasm/SRC/prg7_engine.asm:10483-10494`；现代 `crates/game-rules-nes/src/collision.rs:82-86` `add_door` 注释保留。
- 处理: Stage A 保真登记（BUG-104，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-104 建全补录）

## BUG-105：ChooseEnding 漏检 SamusAge+3

- 现象: `ChooseEnding` 判最差结局只查 `SamusAge+2` 是否非零，asm 注应同时查 `SamusAge+3`；高字节溢出到 +3 时不判最差档。
- 复现: `prg7_engine.asm:2437-2446`。
- 影响: 游戏时间 >37 小时（SamusAge 高字节）的结局档位；常规通关不可达。
- 证据: `refs/m1disasm/SRC/prg7_engine.asm:2437-2446`；现代 `crates/game-rules-nes/src/ending.rs:53-70` 保留，测试 `choose_ending_prioritizes_age_plus_two_and_preserves_plus_three_bug`（`:318-321`）。
- 处理: Stage A 保真登记（BUG-105，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-105 建全补录）

## BUG-106：IsObjectVisible 上下左右边界检查缺失 / 轴错

- 现象: asm 自注：竖滚分支无顶边/底边检查、应使用 `Temp08_RadiusY`；异名表 `adc` 后缺 `bcc @visible`；横滚分支无左边/右边检查。竖滚分支拿 `radiusX` 对 `ScreenY` 已单列 BUG-091。
- 复现: `prg7_engine.asm:6496-6605`（自注 `:6541/6542/6546/6558/6559/6582/6595`）。
- 影响: 精灵可见性边界（靠屏边缘的对象显示/隐藏）。
- 证据: `refs/m1disasm/SRC/prg7_engine.asm:6496-6605`。
- 处理: Stage A 保真登记（新内核可见性见 `crates/game-rules-nes/src/enemies/visibility.rs`；机理记录 `docs/findings/vertical-move-vanish.md`）。
- 登记: 2026-12-26 / lead（BUG-106 建全补录）

## BUG-107：Mother Brain 爆炸后未清 ObjAnimDelay

- 现象: Mother Brain 爆炸计时结束 → `Samus.status=sa_Dead2`、`MotherBrainStatus=$0A`、`Palette00`；asm 注 "Bug? Doesn't set ObjAnimDelay to 0"。
- 复现: `03:9FC0` / `:1488`（`docs/spec/tourian-endgame.md:429`）。
- 影响: 死亡后动画延迟残留（视觉）。
- 证据: `docs/spec/tourian-endgame.md:429`（引 ROM `03:9FC0/:1488`）。
- 处理: Stage A 保真登记（BUG-107，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-107 建全补录）

## BUG-108：8 sprites/scanline 硬件裁剪（无排序/无抖动）

- 现象: PPU 每扫描线最多画 8 个精灵，超出由 PPU 丢弃；ROM `WriteSpriteRAM` 只顺序追加、不排序/不轮转 ⇒ 同线多精灵时闪烁/缺件。
- 复现: `docs/spec/graphics-pipeline.md` §3.4（`:362-370`）与 §3.3（`:355-359`，64 槽/页、OAM 顺序提交）。
- 影响: 视觉画面（原版即如此；Rust 视觉腿必须复现同样裁剪）。
- 证据: `docs/spec/graphics-pipeline.md:362-370`（B/A 级：8 sprites/scanline 为 NES PPU 硬件限制；ROM 侧无排序/抖动为该节结论）。注意 `hardware.asm:23` 是 `PPUCTRL_OBJH_8`（8×8 精灵高度），不证明每线 8 精灵，勿引。
- 处理: Stage A 保真（不修；PPU 硬件裁剪，非 ROM 代码 bug）。
- 登记: 2026-12-26 / lead（BUG-108 建全补录）

## BUG-109：门打开帧未调 DrawDoor（门精灵缺 1 帧）

- 现象: 门 HP 归零进入 opening：设 `status=3`、`DoorHitPoints=$50`、`animResetIndex` 后 `jmp DoorSubRoutine8C7E`，没有 `DrawDoor`；asm 注 "BUG! there is no call to DrawDoor, so the door isn't drawn on this frame"。
- 复现: `areas_common.asm:1500-1515`。
- 影响: 开门瞬间一帧门精灵不刷新。
- 证据: `refs/m1disasm/SRC/areas_common.asm:1500-1515`。
- 处理: Stage A 保真登记（BUG-109，只登记不修）。
- 登记: 2026-12-26 / lead（BUG-109 建全补录）

## BUG-110：Kraid `@remove` 用旧 type 查表后再覆盖 type

- 现象: Kraid 生成弹体时先 `jsr CommonJump_0E`（按旧 type 查 health/initDelay/forceSpeed 表）再在 `@resting` 用 `KraidProjectileType` 覆盖 type ⇒ 新槽 health/delay 取自旧 type（刚出生 type=0）。
- 复现: `refs/m1disasm/SRC/enemies/kraid.asm:143-170`（`docs/spec/boss-ai-tables.md:205-206`）。
- 影响: Kraid 弹体初始 health/delay。
- 证据: `refs/m1disasm/SRC/enemies/kraid.asm:143-170` + `docs/spec/boss-ai-tables.md:205-206`。
- 处理: Stage A 保真（现代按规格保留顺序）。
- 登记: 2026-12-26 / lead（BUG-110 建全补录）

## BUG-111：Brinstar bank1 Kraid X 保存 bug（不可达，仅登记）

- 现象: `refs/m1disasm/SRC/enemies/kraid.asm:180-202` `.if BANK != 1`——bank1 版本按下 X 时不保存，注释称 "incorrect assumption about X, leads to a crash"；Brinstar Kraid 房不可达（B 级，spec 断言，待独立确认）。
- 复现: `docs/spec/boss-ai-tables.md:207-209`、`refs/m1disasm/SRC/enemies/kraid.asm:180-202`。
- 影响: 不可达（B 级，待独立确认）；仅登记。
- 证据: `refs/m1disasm/SRC/enemies/kraid.asm:180-202` + `docs/spec/boss-ai-tables.md:207-209`。
- 登记: 2026-12-26 / lead（BUG-111 建全补录）

## BUG-112：卡门/穿屏 door glitch（100% TAS 使用；验收禁用）

- 现象: 门关闭时把 Samus 夹在门里/贴在门上，形成 offscreen 与异常滚动，作者用来抄近路（Norfair 两处 door-glitch；长 door glitch 中卡入右侧关闭门 f36391；offscreen 左边界绕回命中右侧门触发器等）。
- 复现: TASVideos 2305S 作者说明；`movies/lordtom-metroid-100p.fm2`/`.inputlog` 对应帧（f36391 等）。
- 影响: 玩法/验收：用户 2026-12-26 裁定验收走无 bug 路线 ⇒ 本技巧禁用。
- 证据（B 级）: TASVideos 2305S（https://tasvideos.org/2305S）；影片帧。
- 处理: Stage A 保真（不修）；验收路线禁用；机制待 asm 考证。
- 登记: 2026-12-26 / lead（BUG-112 建全补录）

## BUG-113：morph-jump 穿单层墙/地板（100% TAS 使用；验收禁用）

- 现象: 球态跳可穿过单层厚墙/地板（作者："any single-thickness wall can be morph-jumped, used repeatedly"）；结尾 MotherBrain 房从天花板穿出到下方岩浆。
- 复现: TASVideos 2305S；影片多处帧。
- 影响: 验收禁用（BUG-113）。
- 证据（B 级）: TASVideos 2305S（https://tasvideos.org/2305S）；影片多处帧（机制待 asm 考证）。
- 处理: Stage A 保真（不修）；验收路线禁用；机制待 asm 考证。
- 登记: 2026-12-26 / lead（BUG-113 建全补录）

## BUG-114：离屏未初始化 crawler 冻结 → 变成可射击的 diving creature（100% TAS 使用；验收禁用）

- 现象: 在敌人离屏且未初始化时冻结，会显示成更高、可射击的 diving 生物（作者多处使用，含 Brinstar 最后 E-Tank 高度辅助）。
- 复现: TASVideos 2305S。
- 影响: 验收禁用（BUG-114）。
- 证据（B 级）: TASVideos 2305S（https://tasvideos.org/2305S）；影片帧（机制待 asm 考证）。
- 处理: Stage A 保真（不修）；验收路线禁用；机制待 asm 考证。
- 登记: 2026-12-26 / lead（BUG-114 建全补录）

## BUG-115：球态空中弹跳（f57745，100% TAS 使用；验收禁用）

- 现象: 球态下落中在特定帧按 Up+Right，Samus 在空中弹一下（作者：未知原因）。
- 复现: `movies/lordtom-metroid-100p.fm2` f57745。
- 影响: 验收禁用（BUG-115）。
- 证据（B 级）: TASVideos 2305S；影片 f57745。
- 处理: Stage A 保真；验收路线禁用；机制待考证。
- 登记: 2026-12-26 / lead（BUG-115 建全补录）

## BUG-116：i-frame 水平击退撞墙取消同帧起跳（原版 quirk，保真保留）

- 现象: Samus 处于受击无敌帧（`SamusInvincibleDelay>0`），`CheckHealthStatus 07:CDFA` 每帧按 `delay>>4` 设水平击退速度；若该帧横向移动被墙挡住且 `SamusAccelY==0`、`status!=sa_Roll`，`CheckStopHorzMvmt 07:E365` 会 `jmp SetSamusStand` 把 status 改回 si_Stand，随后 `SamusStand` 尾 `JumpEngine` 按读回 status 分派 → 同帧按 A 的起跳请求被取消（不起跳无跳音）。
- 复现: `cases/place-room-21-vjump-slice.txt` f1060（hold right 960-1000 → x=92 紧贴竖井右墙；f1032 被敌接触受伤 health 768→544 进入 50 帧 i-frame；hold a 1060-1080 被取消；f1110 起长按/连跳正常）。
- 影响: 无 glitch 可滥用；行为保真，不是移植 bug。验收不禁用。
- 证据（A 级）: ASM `refs/m1disasm/SRC/prg7_engine.asm:3082-3190`（CheckHealthStatus 07:CDFA）、`:7348-7370`（MoveSamusHorizontally→CheckStopHorzMvmt）：`CheckStopHorzMvmt` 撞墙 → SetSamusStand；`SamusStand 07:CC36` 尾 `lda Samus.status; cmp #sa_Door; bcs RTS; jsr JumpEngine`。FCEUX 插桩（`memory.registerexec` 0xCC6B store-jump / 0xCFC3 SetSamusJump）：f1060 store-jump 命中后 CC73 读回 status=0，未进 SetSamusJump；f1010/f1110 正常。
- 处理: Stage A 保真（已移植进现代 `crates/game-rules-nes/src/player.rs` tick_standing 物理后按 `self.action` 分派，单测 `iframe_knockback_blocked_by_wall_cancels_standing_jump`）。
- 登记: 2026-12-27 / lead（Task 9 探针）

## 验收禁用技巧索引（无 bug 路线，2026-12-26）

- BUG-092：2P A+UP 回密码屏重置（lordtom 片中 11 次）
- BUG-112：door glitch（卡门/穿屏）
- BUG-113：morph-jump 穿单层墙/地板
- BUG-114：离屏 crawler 冻结变 diving creature
- BUG-115：球态空中弹跳（f57745）
- 正常的游戏机制（受伤加速、冻结敌人后踩怪等）不在禁用之列；路线设计时逐条对照本清单。

## 待考证候选（C 级，暂不编号）

- `docs/spec/stage5-slice5-flow-narrative.md:274/409` 提到 `@remove` 先查旧 type 表——本台账已按 `docs/spec/boss-ai-tables.md:205-206` 归为 BUG-110。
- 其它社区 tweak/glitch 线索（`docs/findings/community-sources-scan-2026-11-09.md` §3.6）待 asm 逐条考证后再编号。
