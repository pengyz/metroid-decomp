# 阶段 2 S6 切片规格：音频（声音事件层与保真 APU 后端）

状态：**已实现并通过 S6 出口复核（2026-12-21；Tasks 1–9 合并 master，Task10 `v-stage6-exit` pass（无阻断）；阶段 2 整体出口仍未达成）**。
> 【2026-12-21 状态更正】规格/计划 `v-spec6-s6` pass（`7144da8b`）；Task1–8 已独立复核合并；Task8 用户试听确认两段 WAV 音效/音乐可听、无明显卡顿或爆音；Task9 文档收口 `v-stage6-task9` pass；Task10 S6 出口复核 `v-stage6-exit` pass（无阻断，findings §8.5）；阶段 2 整体出口仍未达成。原“草案（待独立规格/计划复核）”为 2026-12-21 规划期状态，保留历史。
依据：[AGENTS.md](../../AGENTS.md)、[modern-rewrite-development-plan.md](../design/modern-rewrite-development-plan.md) §5、
[acceptance-paradigm.md](acceptance-paradigm.md)、[audio-engine.md](audio-engine.md)、[apu-synth.md](apu-synth.md)、
[bgm-switch-spec.md](bgm-switch-spec.md)、[stage5-slice5-flow-narrative.md](stage5-slice5-flow-narrative.md)。

## 0. 摘要

本切片补齐阶段 2 的最后一块语义：**声音事件层**（音乐/音效触发语义、通道占用与优先级、暂停/静音、选曲与切换）
与**保真音频后端**（2A03 APU 五通道 + 帧序列器 + 混音/重采样），并让新内核现代路径（`--kernel modern`）
能采集 `sfx_triggered` 契约事件并离线出声供人耳确认。旧 `crates/game-core/src/sound/`、
`crates/game-data/src/sound/` 与 `crates/game-platform/src/apu.rs` 只作语义/数据线索；新内核**不得**依赖
`game-core`，不复制其 RAM 面/地址调度。

### 包含

- 声音语义模型：`SfxChannel`/`SfxId`/`MusicId`/`SoundRequest`/`ToneWrite`/`SoundFrame`，与 `game-data` 已有
  资产（`sfx_data`、`sfx_tables`、`sfx_record4`、语义访问器 `sfx_record_by_id`、`song_headers`、`song_header_offsets`、
  `song_stream`、`stream_bases`、`volume_envelope*`、`music_notes`、`note_length_at`）的只读访问。
  **strict 目录（`game-domain/src`、`game-rules-nes/src`）代码标识符必须使用中性命名**（`Lead1/Lead2/Wave/Percussion/Multi`、
  `ToneWrite`、`EnableVoices` 等），不得出现禁用的硬件名/子串（如 `apu`/`pulse`/`triangle`/`noise`/`bank`/`nmi` 等）；`$4000-$4017`
  仅由 `game-platform`/`game-shell` 平台层映射，不能在 strict 目录写硬件地址字面量。
- `SoundEngine`：NMI 帧调度（每帧一次；十 cycle 顺序、请求旗扫描/优先级、音乐 init/continue/loop、
  SFX init/continue、SFX 优先于音乐与 `UsedBySFX` 通道占用/恢复、暂停前 18 帧、静音压过全部、曲终/循环）。
- Sim 接线：把标题/暂停/GameOver/结局、区域/物品房/拾取/BGM 切换、玩家动作/武器/受击/死亡、敌人/Boss/Tourian、
  门/电梯/雕像/EndTimer 等既有语义事件映射为声音请求；每帧产生从 `SoundEngine` 到平台的确定性 APU 写流
  （与 `sfx_triggered` 观测状态）。
- APU 后端完善（`crates/game-platform/src/apu.rs`）：按 [apu-synth.md](apu-synth.md) §5.2 补 `$4017=$C0`
  立即 Q+H/复位、每帧 3Q+2H 帧序列器、5 步模式、`$4015=$0F` 初值、长度/包络/三角 linear 耦合与混音/重采样；
  DMC 不实现（`$4011=0`）。平台壳已有 `PcAudio`/`--audio-dump` 路径接入并验证。
- 契约：modern `sfx_triggered` 事件支持（仅按 oracle detector 观测 `sfx_used[0..3]`→`SQ1/SQ2/TRI` 的占用 0→非0，
  输出 `{channel:1..3}`；不新增 `music_started`）与自然输入 `sfx_triggered` T2 场景；音频事件级 T2（`sfx_triggered` 场景全绿）；
  音乐切换由语义单测/WAV+人听验证（不冒充音频事件 T2）；T1 `t1-any-6725m` 可现代采集并记录 `sfx_triggered` 事件与已知时序差；
  离线 WAV + 人耳确认使用 **`--kernel modern --audio-dump`** 路径（需放开/接入 CLI 音频参数，见 §3.2）。

### 不包含

- DMC 采样、PAL/FDS 音频、NSF 导出、实时 DSP 滤波/3D 声场等现代化功能（阶段 3 以后另立规格）。
- 现代 `music_started` 契约事件新增：本切片不扩充 `observation_map.json` 事件集；音乐语义由 `SoundEngine`
  单测/集成测试与 WAV/人听验证覆盖。若后续要新增事件，另立契约变更任务。
- 波形逐周期强制等价、逐样本强制 diff、混音公式之外的听感美化（m41866 口径：音频事件级 + 人听，APU diff 诊断）。
- 旧 `game-core` 退役/删除（阶段 4 统一处理）；默认路径切换与阶段 2 整体出口复核（S6 之后单独收口）。

## 1. 验收

1. S6 规格与实施计划经独立复核（`v-spec6-s6`）通过：证据分级、范围边界、接口约束、任务步骤可执行。
2. 每个 Task 在独立分支完成失败测试→实现→全绿，跑 `python3 gates/cli.py check`（PASS=26、FAIL=0、SKIP=3
   显式、TOLERATED=1，`rust_test_count` 只升不降并留基线更新说明），独立 verifier pass 后 ff-only 合并
   master/push；不改 `game-core`、门禁逻辑、阈值或既有 34 场景预期（含既有已知偏差登记）。
3. `SoundEngine` 语义与 [audio-engine.md](audio-engine.md)：请求旗扫描优先级（MSB 优先/同通道高位优先）、
   十 cycle 写序、SFX 优先与通道占用/恢复、暂停 18 帧、静音、音乐 init/continue/loop/曲终、
   `UsedBySFX` 通道号语义与已知 quirk 均有单测；同输入在同内核多次运行输出完全一致（无墙钟/浮点时钟）。
4. APU 后端按 [apu-synth.md](apu-synth.md) §5.2 补齐缺口并有对应单测：`$4017` 写立即 Q+H/复位、每帧
   3Q+2H、5 步模式、`$4015` 初值、pulse/tri/noise 长度/包络/linear 耦合、混音/重采样；`current impl` 的
   pulse 既有测试不回归。寄存器写流来自 `SoundEngine`、合成在平台层，`game-rules-nes` 无 I/O/平台依赖。
5. 现代路径：`cargo build --release -p game-shell-pc` 后 `tools/contract/run.py` 能采集 modern
   `sfx_triggered` 事件（与 oracle detector 同语义：`sfx_used[0..3]` 0→非0，输出 `{channel:1..3}`）；
   新增 S6 自然输入场景（至少 SFX 触发 + 音乐切换/PowerUp/暂停等可自然路径）pass(match) 或按 §6 登记缺口；
   全 34 既有场景回归不新增未登记红项；T1 `t1-any-6725m` modern capture 不再因 `sfx_triggered` 报错，
   记录事件差异（如时序/计数）并登记已知偏差，不伪造 pass。
6. 离线出声：`game-shell-pc` 的 `--audio-dump`（或等价现有路径）在 headless 回放/S6 场景产出 WAV；
   至少一次人听确认（报告路径、方法、结论）；`BUG-090` 按新验收重新评估并记录。
7. 文档：findings（`docs/findings/stage6-slice6-audio.md`）记录证据/命令/日志/退出码/缺口/人听结论；
   legacy-retirement-ledger 新增 §15 S6 登记；开发计划 §5.1 增 S6 行；实施计划勾选；spec 实现后日期更正
   （不删除旧主张，不提前宣称阶段 2 整体出口达成）。
8. 独立出口复核 `v-stage6-exit`（只读证伪，抽检）verdict=pass 后收口；阶段 2 整体出口仍按开发计划
   另行收口（T1 到结局+用户看录屏、100% 整片回放缺口、默认路径切换）。

## 2. 证据基线

| 主题 | 权威证据（已存在，A/B 级） | 备注 |
|---|---|---|
| SoundEngine 调用链、十 cycle、请求旗、SFX/音乐冲突、暂停/静音 | [audio-engine.md](audio-engine.md) | 本规格主要依据；旧 `game-core/src/sound/*` 仅作交叉线索 |
| `$0600-$068D` 声音 RAM 面字段/init flags/UsedBySFX | [sound-ram-face.md](sound-ram-face.md)、[sound-flag-face.md](sound-flag-face.md) | 新内核用语义字段，不暴露 NES 地址 |
| SFX 初始化/装载与 31 条 SFX 表 | [sfx-init.md](sfx-init.md)、[audio-engine.md](audio-engine.md) §3.1 | 数据已在 `game-data::assets::{sfx_data,sfx_tables,sfx_record4}` |
| BGM 切换（开场→场景、物品 PowerUp BGM、$0685/$0684） | [bgm-switch-spec.md](bgm-switch-spec.md) | WaitTimer240 后恢复区乐，见 S5 规格 §R5.3 |
| APU 五通道/帧序列器/混音/采样与现有实现缺口 | [apu-synth.md](apu-synth.md) §5.2 | 平台层 `crates/game-platform/src/apu.rs` |
| 既有外部音频契约事件 `sfx_triggered` 与 oracle detector | [presentation-contract.md](presentation-contract.md) §4.5、`tools/contract/oracle_adapter.py` | `sfx_used[0..3]` 0→非0；modern 支持缺口是 S5 T1 capture_fail 根因 |
| 音频触发语义点（谁置哪面旗、BGM 调用点） | [sound-flag-face.md](sound-flag-face.md) §3、[sfx-walk-port.md](sfx-walk-port.md)、旧 `crates/game-core/src/sound/hook.rs` | 旧 core 仅线索；S6 Task 逐调用点映射并测试 |
| 验收范式 | [acceptance-paradigm.md](acceptance-paradigm.md) | m41866：事件级 T2 + 人听，APU diff 诊断 |

## 3. 领域模型、模块边界与接入

### 3.1 语义类型（strict 目录不出现 NES 地址/标识）

- `SfxChannel`（中性语义名 `Lead1/Lead2/Wave/Percussion/Multi`；供请求与通道占用语义使用，避免 strict 禁用硬件词）。
- `SfxId`（枚举，覆盖 31 条 SFX 含 GamePaused/TimeBombTick；由 data 序号映射，**不**用地址字面量）。
- `MusicId`（12 个曲号：Ridley/Tourian/ItemRoom/Kraid/Norfair/Escape/MotherBrain/Brinstar/FadeIn/PowerUp/End/Intro）。
- `SoundRequest` / `ToneWrite`（中性语义写流枚举：`Lead1Control`、`Lead1Sweep`、`Lead1TimerLow/High`、`Lead2*`、`WaveLinear`、
  `WaveTimerLow/High`、`PercussionControl/Period/Length`、`EnableVoices`、`FrameCounter`、`DirectLoad` 等；平台层自行映射到
  硬件寄存器）与 `SoundFrame { writes: Vec<ToneWrite>, sfx_used: [u8;3], music_started: Option<MusicId> }`。
  `sfx_used` 三个槽按 legacy 契约检测器顺序为 `SQ1/SQ2/TRI` 的占用字节（0=未占用，非0=被 SFX 占用），与 `sfx_triggered`
  的 `channel=1..3` 一一对应；不含 Percussion/Multi。
- `SoundEngine` 状态：音乐通道流/指令/延迟/重复/包络、三角 linear、全局旗/曲号/暂停/静音/通道占用；
  全部为纯逻辑字段（无 `std::time`、无文件/网络、无浮点时钟依赖；RNG 仅在需要时由调用方传入或旧语义无随机）。

### 3.2 帧接入点

- `Sim::tick` 末尾（所有游戏逻辑/模式切换/请求写入已完成后，NMI 等价点）调用 **一次** `sound.tick(self.mode, frame_count)`；
  返回 `SoundFrame` 存入 `Sim` 的最近帧输出（`sound_frame()`/`take_sound_frame()`）。
- 平台壳（`game-shell-pc`）每帧读取 `Sim` 的 `SoundFrame` → 将 `ToneWrite` 映射为硬件寄存器写 `AudioSink::write_reg`，
  帧末调用 `frame_boundary()`；**需修改 `main.rs` 的 modern `legacy_only` 守卫**，放开 `--audio-dump`/`--audio-log` 并与
  `modern.rs::run_scripted_modern` 接入 `PcAudio`/AudioSink；`--audio-dump` 使用 **`--kernel modern`** 的同一 SoundEngine
  写流合成输出 WAV，`--audio-log` 的寄存器写流必须与 `SoundFrame` 语义写流逐条一致（测试断言）。
- legacy `--kernel legacy` 保持旧 `game-core` 路径不动；`--kernel modern` 使用新 `SoundEngine`。
- 契约 observer（`crates/game-shell/game-shell-pc/src/modern.rs`）每帧读取 `sim.sfx_used()`（三槽 `SQ1/SQ2/TRI`）并在
  `0→非0` 时输出 `sfx_triggered{channel}`（channel 1..3，与 oracle adapter/legacy 同条件、同 EVENT_ORDER 位置），
  不新增 `GameEvent` 变体；`Sim` 暴露 `sfx_used()` 访问器。

### 3.3 确定性约束

- 同一输入/同帧序列跨平台产出完全相同的 `SoundFrame`（writes/sfx_used），无浮点时间依赖。
- 音乐/音效状态只在 `SoundEngine` 内维护；`game-rules-nes` 不依赖 `game-platform`；`game-domain` 只放纯数据类型。
- 不复制旧 `game-core` 的 `Manager`/RAM 地址面；数据表通过 `game-data` 访问器读取（Task1 增加按 SFX 序号/曲号取的语义访问器，
  不让 strict 代码调用带越界地址的 `sfx_record4(addr)`），strict 目录禁止字面量 NES 地址/标识/禁用子串（含 ≤0x07FF 的十六进制值同样命中，代码中一律用十进制或命名常量；
  禁用标识符为子串匹配，`impulse` 等普通词也会命中；门禁 `architecture-boundary strict_hits=0`）。存量迁移目录（`game-platform/src`、`game-shell`、`game-data/src`）的
  legacy 命中基线**不得上涨**：新代码用中性命名/十进制或被既有访问器封装；若无法避免，必须停下另开门禁基线 commit 并取得用户确认，
  不得在功能提交里改基线/白名单。

## 4. 行为规则

### R6.1 声音请求与旗优先级
- 请求方只写语义请求（静音/暂停音乐、SFX 初始化/继续、音乐初始化/继续/暂停点），不直接写 APU 寄存器。
- 每帧 `SoundEngine` 按 [audio-engine.md](audio-engine.md) §2 的优先级扫描：MSB 优先、同通道高位优先；
  静音位（请求旗最低位语义）同帧压过全部 SFX/音乐；SFX `UsedBySFX` 通道占用期间音乐对应通道不写平台，
  SFX 结束清占用并置音乐周期恢复请求（`$0607` 语义），下帧恢复周期；暂停状态走暂停音效：**首帧清声，18 帧内每 4 帧重放 GamePaused**。
  十 cycle 之后第 11 段 `ContinueMusic` 与尾清 6 个 init 请求旗必须保留（Task2 单测覆盖）。
- 所有 quirks（UsedBySFX 通道号+1、暂停 18 帧、SFX 帧计数归零、重复计数、音乐尾/循环）按 audio-engine 规格保真，不顺手修 bug。

### R6.2 音乐/音效数据与播放
- 音乐按曲号→SongHeader→四通道流/音符/音长/包络/音量执行；曲终循环/停止按 `MusicLoopsOnEnd` 语义；
  非本 bank 曲目按规格占位/拒绝策略显式实现并在测试记录（不静默替换）。
- SFX 数据 4 字节按通道写对应四个寄存器语义；每个 SFX 的 init/continue 行为按 handler 表/规格
  （含 SamusWalk $53 节拍、拾取/门/Boss/密码/死亡/TimeBomb 等）实现；未在 S6 覆盖的 SFX 以表驱动覆盖并测试。

### R6.3 Sim 触发点
- 必须在对应旧语义发生处请求：玩家动作/跳跃/行走/射击/导弹/炸弹/受击/死亡、敌人/Boss 受击与击杀、
  道具拾取/门/电梯/雕像/EndTimer/Tourian、标题/密码错误/密码显示/GameOver、暂停/恢复、EndGame/结局。
  代码命名遵循 §3.1（如 `percussion_*`/`lead_*`/`wave_*` 而不是禁用的硬件词）；每帧 `tick` 之后 `ContinueMusic`
  与清六请求旗按旧顺序执行。
- 区域 BGM：开场→区域、区域切换/电梯、物品房 BGM、PowerUp BGM（不伪造 `$0684` 请求）、WaitTimer240 后恢复区乐、
  结局 BGM/静音按旧 SoundEngine 调用点；暂停中音乐/SFX 规则按 audio-engine §2.4。
- 触发映射在 `docs/findings/stage6-slice6-audio.md` 列出（旧调用点→新 Sim 点→测试）；未覆盖点显式登记缺口。

### R6.4 APU 合成
- `crates/game-platform/src/apu.rs` 按 `apu-synth.md` §5.2 修复：`$4017` 写立即 Q+H 并复位帧序列器；
  每帧 3Q+2H；5 步模式；`$4015=$0F` 初值/通道使能长度计数；pulse/tri/noise 长度/包络/linear/sweep/混音/44.1k 重采样；
  DMC 不用。现有 pulse 行为测试不回归；新增帧序列器/五通道/混音/采样测试；不强制逐样本与 FCEUX 等价（诊断）。

### R6.5 契约与证据
- modern `sfx_triggered` 事件支持并与 oracle 同编码（仅 `SQ1/SQ2/TRI` 三槽）；S6 新增至少 2 个自然 T2 场景（无 provisions）：
  `s6-sfx-flow` 显式声明 `observe_events: ["sfx_triggered"]` 并覆盖 SFX 重复触发/通道占用；`s6-bgm-flow` 覆盖音乐切换
  （开场→区域/物品 BGM/暂停），但它只作为流程/状态回归场景，契约不宣称观测音乐（不新增 `music_started`），音乐语义
  由 SoundEngine 单测/集成测试与 WAV+人听确认。每个场景短帧（≤4000）稳定检查点；不可自然到达的路径以单测/集成覆盖并登记 T2 缺口。
- T1 `t1-any-6725m` 现代采集成功（不再因 `sfx_triggered` 报错）；记录事件计数/首分歧；不修改 oracle/阈值，
  不宣称到结局；`BUG-090` 重估并记录结论。
- 离线 WAV：至少 1 次 `--audio-dump` + 人听确认，记录命令/路径/听感结论；不以波形逐点 diff 作为硬门。

## 5. 工作包（对应实施计划 Task）

- T1：声音语义类型与 `game-data` 访问封装 + 表锚测试。
- T2：`SoundEngine` 状态机与十 cycle 帧调度（请求扫描/音乐/SFX/暂停/静音/占用恢复/写序）+ 单测。
- T3：APU 后端帧序列器与五通道/混音缺口补齐（`game-platform/src/apu.rs`）+ 单测。
- T4：Sim 接入 `SoundEngine`（每帧 tick、`SoundFrame` 访问器、`sfx_used` 投影）；modern `sfx_triggered` 事件。
- T5：Sim 游戏玩法 SFX 触发点全量接入（玩家/武器/敌人/Boss/道具/门/电梯/雕像/Tourian）与语义测试。
- T6：Sim 音乐/流程触发点接入（标题/暂停/GameOver/区域/物品房/PowerUp/WaitTimer/结局/Restart）+ 语义测试。
- T7：契约与场景：`sfx_triggered` 支持、S6 T2 新场景、旧34场景回归、T1 modern capture/事件记录、缺口登记。
- T8：离线 WAV 人听确认、`BUG-090` 重估、性能/实时播放稳定性验证（`--audio-dump` 路径）。
- T9：findings、ledger §15、开发计划 §5.1 S6 行、spec 实现后更正、计划收口。
- T10：S6 出口独立复核与收口。

## 6. 显式缺口与登记规则（实施后按实测更新）
- S6 若无法自然输入到达音乐切换/某些 SFX（Boss/Tourian/结局等），以单测/集成覆盖并在 findings 登记 T2 缺口，
  不得用 provisions/伪造 pass。
- DMC/PAL/NSF 不实现；APU 波形不逐点强一致；人听结论为主观记录（至少 1 次，不声称客观波形等价）。
- 阶段 2 整体出口仍需 T1 到结局+用户看录屏、100% 整片回放处置、默认路径切换；S6 完成不等于整体出口达成。

## 7. 证据锚与复跑
- `docs/spec/audio-engine.md`、`apu-synth.md`、`bgm-switch-spec.md`、`sfx-init.md`、`sound-ram-face.md`、
  `sfx-walk-port.md`、`docs/spec/presentation-contract.md` §4.5。
- `crates/game-data/src/assets.rs` 音频访问器；`crates/game-platform/src/apu.rs`；`crates/game-shell/game-shell-pc/src/{contract.rs,modern.rs,script.rs,lib.rs}`。
- 复跑（Task 落地后）：`cargo test -p game-rules-nes`、`cargo test -p game-platform`、`cargo test --workspace --locked`、
  `pytest tools/tests/test_contract_*.py -q`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`、
  `python3 gates/cli.py l4`（smoke）、`python3 gates/cli.py all`（如实记录既有 T1⑥）。
