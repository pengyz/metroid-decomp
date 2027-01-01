# Shell 分层与集成方案

> 【2026-12-30 更正：D0.1/D0.2】本文为 2026-12-22 历史设计记录；其中 `game-domain` 与 `game-engine` 已在 D0.1（`c89ca8ba`）/D0.2（`74ffd12d`）解散并入 `game-core`，下文涉及这些 crate 的分层/依赖矩阵均为历史记录。
> 状态：方案 v4（2026-12-22，用户 m52972/m53212/m53637 裁定；按 `v-shell-layering` 多轮独立对抗复核 blocked 修订）。
> 实施状态（2026-12-22）：Task1–5 已合并 master（`49be5314`、`10b1f2f8`、`abf550f6`、`6c06a8ab`、`63b0902e`）；Task6 工具/文档/音频门禁双路径接线待复核合并；Task7 100% TAS 验证、Task7b 默认切换与阶段2出口复核、Task8 旧核心退役尚未开始。【2026-12-29：Task 7/7b/8 计划已按 D8 与 verifier-retirement 复核修订；Task 7b 默认入口切换已执行（default-members=game-pc、run.py 默认 kernel=modern，v-shell-exit PASS）；Task 8 旧核心退役已执行：`legacy-core`/`game-leaf`/`game-oracle` 已删除、门禁/基线退役（`28e2cdf1` + 删除提交 `6847cd3d`）、`rust_test_count` floor 917、`gates check` PASS=22 FAIL=0 SKIP=1、`gates l4` FCEUX PASS 172、`gates selftest` 87/87；阶段 4 退役完成待独立 verifier 复核与 push】

> 【2026-12-26 更正：用户 m11771 裁定 A】引擎按 D4 保真；Task7 的验收通关改走无 bug 路线，不得使用 `docs/bug-ledger.md`「验收禁用技巧索引」glitch（卡门/穿墙/离屏冻结/空中弹跳/2P A+UP 重置等）；100% Lord Tom TAS 仅作内部对拍/机制验证输入，不作验收输入基准。
> 【2026-12-28 更正：用户 m31185】Task7 验收出口改为功能用例覆盖主要玩法 + 人看录像；100% TAS 保持内部对拍仪器；相位放宽以 `frame_compare.phase_tolerance` 显式声明。
> 上位：[modern-rewrite-charter.md](modern-rewrite-charter.md)（架构目标）、
> [modern-rewrite-development-plan.md](modern-rewrite-development-plan.md)（阶段 0–4）。
> 相关：[legacy-retirement-ledger.md](legacy-retirement-ledger.md)（旧核心退役）、
> [stage6-slice6-audio.md](../spec/stage6-slice6-audio.md)。

## 1. 问题

当前 `game-shell-pc` 同时承担了五类互不相干的职责：

| 目前在 shell 里的东西 | 实际归属 | 造成的后果 |
|---|---|---|
| `modern.rs`：`ModernDriver`、`Sim`→`Scene` 场景投影、精灵解码、契约观测器、`run_scripted_modern_with_audio` | 应用装配（Sim+表现+音频） / 测试适配器 | 壳依赖 `game-core`、`game-render-nes`、`game-data`；换壳/换后端都要改壳；契约格式泄漏进产品层；旧 `legacy-core` 与 `game-core` 在同一 crate 里共存 |
| `contract.rs`：清单解析、`ScenarioSpec`、观测器（legacy + modern） | 测试台（`game-oracle + tools`） | 契约 schema 与产品代码耦合；legacy 观测器把 `legacy-core` 拉进壳 |
| `script.rs`：输入脚本、TAS 调度、Poke/StartRoom、legacy 执行器 | 输入脚本属于应用；legacy 执行器属于旧宿主 | 壳持有游戏规则与旧核心运行态 |
| `lib.rs`：`CoreDriver`（`legacy-core::FrameEngine`）、`PcAudio` 内藏 APU 状态机 | `CoreDriver` 是旧宿主适配器；APU 是保真音频后端 | 平台壳依赖 APU 与旧核心；`game-platform::apu` 违背“平台层无游戏/硬件状态机”的目标 |
| `main.rs`：legacy/modern 双内核、全部测试参数、音频合成与导出 | 产品入口 + 测试入口混在一个二进制 | 产品构建带入旧核心与测试适配；默认路径切换与退役无法独立进行 |

同时，`game-platform` 仍持有 `apu.rs`（APU 状态机），目标架构的
`game-audio-apu` 尚未建立；`game-render` 只有 `Renderer`，没有音频后端 trait；
`game-shell-pc` 的依赖集合（core/domain/sim/present/present-nes/data/minifb）
使“壳只负责平台 I/O”不可机械校验。

## 2. 目标分层

原则：**壳只对接平台**；**应用负责装配**；**测试台负责观测/输入/判定**；
**保真后端（渲染、APU）与领域、模拟、呈现中立层分层**；依赖箭头只向下。

**唯一规则（v4 定论，写入宪章 §3.2/§3.4 与依赖门禁）**：
- 组合根只有 `game-contract`、`game-pc`、`game-oracle`；只有它们可依赖具体保真后端
  （`game-render-nes`、`game-audio-apu`）。`game-oracle` 可单向依赖 `game-contract`
  共享契约 manifest，禁止 `game-contract→game-oracle`。
- `game-app` 是普通应用装配 crate，只依赖 `platform/sim/domain/data/present`；
  **不得依赖** `game-render-nes`/`game-audio-apu`，其 `dev-dependencies` 同样禁止
  后端（需要真实后端的集成测试放 `game-contract`）。源码仍属 strict 零命中；
  `SimSession`/`ModernDriver` 只通过 `game-render` 的
  `Renderer`/`AudioRenderer`/`SceneProjection` trait 工作，由入口注入后端实例。
- 其他非组合根 crate（`game-domain`/`game-core`/`game-render` 等）不得依赖任何具体
  后端、`legacy-core`/`game-leaf`/`pack-tool`/`game-oracle`/`game-contract`/`game-pc`；
  `game-core` 不得依赖 `game-platform`/`game-render`/后端；`game-render-nes`/`game-audio-apu`
  依赖 `game-render`/`game-data`（音频后端另允许 `game-domain`）；`game-platform` 零依赖；
  `game-shell-pc` 只允许 `game-platform`。

```
        product / test entrypoints (落盘在各自 crate，可替换)
   game-pc / game-contract / game-oracle（唯一三个组合根）
        │
        ├─► game-render-nes / game-audio-apu / game-shell-pc（仅这三个组合根可构造/注入后端）
        ├─► game-app（只依赖 platform/sim/domain/data/present；绝不依赖后端）
        │       └─► game-core / game-render / game-data / game-domain / game-platform
        └─► game-shell-pc ─► game-platform；其余组合根边见 §2.4 唯一依赖矩阵
   注：game-oracle 可单向依赖 game-contract 共享 manifest；game-app 不得依赖任何后端
       （含 dev/build/target/package 别名）；game-oracle 也不得依赖 game-app。
       game-shell-pc 是仅 platform 库（+minifb），不是组合根。
```

### 2.1 crate 职责（目标态）

| crate | 层 | 职责 | 允许依赖 |
|---|---|---|---|
| `game-domain` | domain | 语义值对象、输入意图、事件、声音语义写入 | 无 |
| `game-data` | contract/资源 | 内容 schema、打包资产只读访问 | 无本仓依赖 |
| `game-core` | game | 确定性模拟 `Sim`；无 I/O/平台/呈现 | domain、data |
| `game-render` | domain | 中立 `Scene`/`Frame`/`Renderer`、`AudioRenderer`、`ToneWrite`→后端写入接口 | domain |
| `game-render-nes` | 保真后端 | NES 渲染（背景/精灵/调色板/滚动）、`RoomPalette`、精灵帧解码辅助 | present、data |
| `game-audio-apu` | 保真后端 | APU 状态机/帧序列器/混音；实现 `AudioRenderer`；`ToneWrite`→寄存器映射 | present、data、domain（ToneWrite） |
| `game-app` | application（新增） | `SimSession`/`ModernDriver`（持 `Box<dyn Renderer>`/`Box<dyn AudioRenderer>`/`Box<dyn SceneProjection>` 或 `SceneProjection` 类型参数，由入口注入）；Sim→Scene 投影只调用 `game-render::SceneProjection` 中立接口；输入脚本解析（共享部分，含 TAS P1+P2）；不直接使用 NES 地址/禁用标识符 | platform、sim、domain、data、present；**不依赖** any backend（具体后端的测试放 game-contract） |
| `game-platform` | platform | 平台 trait（Video/Audio/Input/Clock/Shell）与通用帧循环（`GameDriver`） | 无 |
| `game-shell-pc` | pc-shell | 平台实现：minifb 窗口/键盘/帧钟、音频设备播放、WAV 导出、shell 创建 | platform（仅此） |
| `game-oracle` | tool | legacy 宿主（迁移期间从 shell 迁入，退役前）与测试适配器入口；允许 NES 语义/地址；`legacy-core`/`game-leaf` 引用在 Task 8 随整包删除；**不依赖 game-app** | legacy-core、game-leaf（均退役前）、platform、game-shell-pc、game-contract（共享 manifest）、sim、domain、data、present、present-nes、game-audio-apu |
| `game-tools` | tool | 开发期工具 | 按需 |
| `game-contract` | test harness（新增，组合根） | 契约清单/输入脚本（ScenarioSpec/Provision）、现代观测器、无头采集 runner 与二进制 `game-contract`；组合期创建保真后端；不进入产品路径；源码目录按**豁免/测试台**分类（见 §2.4） | app、platform、game-shell-pc、sim、domain、data、audio-apu、present、present-nes |
| `game-pc` | 产品入口（新增，组合根） | 产品 CLI：窗口/无头启动、TAS/脚本输入播放、音频导出；创建保真后端+投影注入 app；装配 pc-shell | app、platform、game-shell-pc、data、present、present-nes、game-audio-apu |
| 旧 `legacy-core` / `game-leaf` | 旧实现 | **冻结参考，阶段 4 退役删除** | — |

### 2.3 shell 只做平台：legacy 入口迁出（阻断修复）

过渡期**不在 `game-shell-pc` 保留 legacy/modern 分派**：`game-shell-pc` 从第一天起
只含 `game-platform` 实现（minifb 窗口/键盘/帧钟、音频设备播放、WAV 输出），
`Cargo.toml` 依赖收紧为仅 `game-platform`（+ 平台 crate minifb；**不依赖任何后端包**）。
旧 legacy 执行入口（`CoreDriver`、`script.rs` legacy runner、`contract.rs` legacy
observer、`main.rs` legacy CLI、`bin/apu_dump.rs`）整体迁到**豁免的 legacy 宿主**
`game-oracle`（唯一 legacy 宿主；不新建 legacy-host crate，不进产品路径），保持旧行为与
旧 CLI 参数可运行直到验证通过；阶段 4 再删除 legacy 宿主与 `legacy-core`。
`game-pc` 只有 modern 产品路径（窗口/无头/TAS）；无 `--kernel legacy` 分支。
`game-contract` 的 modern 采集入口只做测试台；不改默认构建产物。

### 2.4 典型扫描分类与依赖矩阵更新（逐条）

- `STRICT_DIRS` 新增：`crates/game-app/src`、`crates/game-render/src`、
  `crates/game-core/src`、`crates/game-domain/src`（源码零禁用词/零 hex）。
- 豁免（后端/测试台/入口组合根）：`crates/game-render-nes/src`、`crates/game-audio-apu/src`、
  `crates/game-contract/src`、`crates/game-oracle/src`、`crates/game-pc/src`（组合根需构造
  `Apu`/`NesRenderer`，含 `apu` 子串必然命中）、`tools/`、`game-tools/`。
  `game-app` **仍 strict 零命中**；NES palette/sprite helper 通过 `game-render::SceneProjection`
  实现（实现放 game-render-nes），game-app 不出现 `SPRITE_DATA_BASE`/`new_ctrl_byte`/`apu` 等词。
- `LEGACY_DIRS`：`game-platform/src`、`game-data/src` 保持基线只减不增；
  `game-shell` 在迁出 legacy 后应下降/归零，新增 PCM/平台代码不得出现禁用词。
- 依赖门禁（`gates/cli.py` `DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`）逐条新增（含 dev/build/target 依赖按 manifest 全表与 `[dependencies.<name>]` 子表解析、`package=` 别名归一；负向 fixture 覆盖 target/dev/build/alias）：
  `game-audio-apu`→{present,domain,data}；
  `game-app`→{platform,sim,domain,data,present}（禁止 present-nes/audio-apu/core/leaf/oracle/tools/pack-tool；**不设后端 dev-dependency**，其集成测试移 game-contract）；
  `game-contract`→{app,platform,game-shell-pc,sim,domain,data,present,present-nes,game-audio-apu}（组合根；可直接用 PcmAudio/后端；不得依赖 game-oracle/legacy-core/game-leaf）；
  迁移期 Task 3：`game-shell-pc` 暂依赖 `game-contract` 以复用共享 manifest（legacy 入口仍留在 shell）；此边属过渡依赖，Task 4 将 legacy 宿主迁入 `game-oracle` 后删除（门禁在 Task 4 收紧）；
  `game-pc`→{app,platform,game-shell-pc,data,present,present-nes,game-audio-apu}（组合根）；
  `game-shell-pc`→只允许 {game-platform}；
  `game-platform`→{}（零依赖）；
  `game-oracle`→{legacy-core(退役前),game-leaf(退役前),game-platform,game-shell-pc,game-contract,game-core,game-domain,game-data,game-render,game-render-nes,game-audio-apu}（legacy 宿主/测试台；迁移期允许；**不允许 game-app**）；
  并加机械校验：除组合根 `game-contract`/`game-pc`/`game-oracle` 外，任何 crate 不得依赖
  `game-render-nes`/`game-audio-apu`；`game-app` 的 dev-dependencies 也必须遵守无后端规则。
- `layer-ledger` 新增：`game-audio-apu` layer=`leaf`（后端），
  `game-render-nes` layer=`leaf`（既有），`game-app` layer=`game`（应用装配，
  需证明/`admission` 路径重写），`game-contract` layer=`tool`（测试台），
  `game-pc` layer=`pc-shell`（产品入口，证明指向 `docs/design/shell-layering-reintegration.md`）。
- `default-members`：Task 4 把根 `Cargo.toml` 的 `default-members` 指向 `crates/game-oracle` 并设其 `default-run = "game-shell-pc"`（过渡，不切到 `game-pc`）；Task 5 不切；Task 7b（D8 功能验收 + v-shell-exit 通过后，删除旧核心前；Task 7 100% TAS 仅内部对拍、不阻塞退役）切到 `crates/game-pc` 并做阶段2出口 `v-shell-exit` 复核；Task 8 仅从 workspace members 删除 `crates/game-oracle`。`game-shell-pc` 包本身只保留平台库。
- 源标识符清理：`drain_apu`→`drain_audio`（含 ModernDriver/旧适配器），测试名/变量
  同样改名；新 strict 目录不得出现 `apu/pulse/triangle/noise/...` 与 hex 字面量；
  `game-audio-apu` 内源码可自由使用（豁免）；**strict crate 不得以任何形式（含 Cargo
  `package=` 别名、dev/build/target 依赖）依赖 `game-audio-apu`/`game-render-nes`**，只有
  组合根可依赖后端；旧 `game-platform/src/apu.rs` 在 Task 4 删除（Task 4 前仅旧宿主可用
  其过渡副本，不留到阶段4）。

### 2.5 文件/函数逐项归属

| 现状 | 去向 |
|---|---|
| `modern.rs::ModernObserver/state_json/derived_events/apply_provisions/run_scripted_modern*` | `game-contract::modern_observer`（现代测试台；组合根注入 audio/render backend） |
| `modern.rs::build_scene*/SPRITE_DATA_BASE/frame_sprites/...` | Sim→Scene 投影拆分：纯 Sim/领域投影进 `game-app::view`（strict，仅中立类型）；NES 特有 palette/sprite helper 只在 `game-render-nes` 实现 `game-render::SceneProjection`；`game-app` 只调用 trait（后端实例由 `game-contract`/`game-pc` 组合根注入），不得把硬件标识符带入 `game-app` |
| `modern.rs::ModernDriver`、`run_scripted_modern_with_audio` 音频/输入循环、测试模块 | `game-app::driver`/`session`（生产装配）+ `game-contract`（测试）；测试分拆到各自 crate，删除 shell 副本 |
| `contract.rs`（清单解析/`ScenarioSpec`/`Provision`/JSON/`header_line`） | `game-contract::manifest`（schema 唯一实现；`header_line` 的 emitter 由调用方参数给出，`emitter` 字段保留兼容标识 `game-shell-pc`（既有契约文件/审阅工具字段名不变；二进制重命名不自动改字段；若未来改名须单独契约修订）；modern/legacy 均保持兼容） |
| `contract.rs` legacy `ContractObserver/snapshot/observe(&mut Manager)`/legacy 字段观测 | 迁入 `game-oracle`（legacy 宿主，豁免；`legacy-core` 完成它直到退役）；modern 观测器不引用 legacy |
| `script.rs::KeyWindow/Script/parse_tas_sched/parse_poke/StartPreset/StartRoom` | 非 legacy 的共享脚本解析进 `game-app::script`（严格：只解析语义性 script/TAS，不含 address 常量文本/`ram_map`；legacy Poke/StartRoom 解析全部留 `game-oracle` legacy，不进 `game-app`）；TAS schedule 必须携带**P1+P2**（见 §3 TAS） |
| `script.rs` legacy `run_scripted*/state_row/door_slots/...` | 迁入 `game-oracle` legacy 宿主（保留旧 CLI 参数到阶段 4） |
| `lib.rs::CoreDriver` | 迁入 `game-oracle` legacy 宿主 |
| `lib.rs::PcAudio` 的 APU 状态机/`tone_write_register` | 状态机迁入 `game-audio-apu`（`Apu`+`ToneWrite` 映射）；`PcAudio` 改造成平台 `PcmAudioSink`（只做 PCM 缓冲/实时设备/WAV），保留旧名字到阶段 4 后删除旧名，PCM 路径不出现 APU/硬件词 |
| `main.rs` 全部 CLI 参数走 `game-pc`（modern 产品参数仅：script/tas-sched/frames/scale/fps/headless/audio-dump/audio-log（**不含 `--poke`/`--start-*`/state-out/wram-out/lag-oracle/room-draw-mode/trace/input-trace**；这些 legacy 参数只留 `game-oracle` legacy CLI；shot/契约观测迁 `game-contract`））；legacy 参数（poke/start-*/state-out/wram-out/lag-oracle/room-draw-mode/trace/input-trace）留在 `game-oracle` legacy CLI |
| `bin/apu_dump.rs` | 迁入 `game-oracle` legacy 宿主（保留旧输出语义/参数，随旧 core 在 Task 8 删除）；现代 Tier-1 音频仪器由 `game-contract` 的 `--audio-dump/--audio-log` 承担；`game-audio-apu` 不依赖 `legacy-core` |
| `sha256.rs` | Task 2 把纯 `sha256_hex` 迁到 `game-domain::hash`（strict、零 hex 地址、具名常量），作为唯一实现；`game-contract`/`game-pc` 共用；旧 shell 副本在 Task 2 删除（无第二份）；Task 3/4 不再有 shell sha256.rs 副本 |
| `game-platform/src/apu.rs` | Task 4 删除（状态机已迁 `game-audio-apu`）；过渡仅由 game-oracle legacy 适配器持有 `game-audio-apu`，当前离线核心不再引用 platform 的 APU 副本 |
| `game-oracle` 6 bin+11 tests 依赖 legacy-core | Task 8 **删除整个 `game-oracle` 包**；FCEUX harness/参考轨道永久保留；现代契约宿主已迁 `game-contract` |

### 2.6 音频迁移契约（阻断修复）

- `game-platform` 新增 PCM 风格 trait（保留旧 `AudioSink` 过渡别名/旧 register 适配器到阶段 4，
  但只由 `game-oracle` legacy 宿主使用）：`AudioSink::push_frame(&mut self, samples: &[i16])`；
  `GameDriver::drain_audio(&mut self, out:&mut Vec<i16>)`。`game-platform/src/apu.rs` 在
  Task 4 迁移 legacy 宿主时删除（旧宿主改持 `game-audio-apu` 适配）；不等到 Task 8。
  `run_frame` 顺序：`pump_events → input.poll → step → drain_audio → audio.push_frame → present → clock.wait_next`。
- `game-render` 定义：`AudioRenderer { fn start(&mut self) {}; fn write_tone(&mut self, ToneWrite); fn render_frame(&mut self, out:&mut Vec<i16>); }`，
  `tone_write_register(ToneWrite)->(u16,u8)` 放在 `game-audio-apu`（后端），用于 audio-log/寄存器证据；
  `game-contract`/`game-pc` 通过后端类型取得映射，不复制。
- `game-audio-apu::Apu` 创建后由组合根/`SimSession` 调用 `AudioRenderer::start()`：
  `start()` 调 `Apu::boot()` 执行旧 boot 语义（`$4011=0`、`$4015=$0F`）；`boot()` 作为公开方法可单独测试，
  SoundEngine 不产生 `_4015` 写；audio-log 保持 modern 现有口径：记录 `SoundFrame.writes`
  （不含 boot）与高层语义事件；`game-pc` 与 `game-contract` 自切片 31 起均输出
  `{"frame":N,"writes":[...],"events":[...]}`（`events` 由 `SimSession.last_audio_events()` 经
  `game_app::audio_log::audio_event_json` 序列化；早期仅 `writes` 的格式已过时）；WAV 记录包含 boot 后真实 PCM。
- legacy `PcAudio`/旧 `GameDriver::drain_apu` 入口迁移期间由 `game-oracle` legacy 宿主
  使用（可保留旧 register 适配器 + platform APU 临时副本/重导出）；其行为、`audio_gate*.sh`
  逐样本断言必须保持不变；现代产品路径只走 PCM + `game-audio-apu`。
- 逐样本兼容验证：`audio_gate.sh`/`audio_gate_regions.sh`/`audio_assert.py` 当前使用
  `--start-preset/--poke/--start-*` 等 legacy 专用参数，**迁移期先只在 legacy 宿主路径运行并
  保持逐样本不变**；modern 等价的房间/初始条件通过契约 `provisions` 表达，在 game-contract 的 `ScenarioSpec` manifest（`--contract-scenarios`）
  提供 `--provision-script`/manifest 场景入口；Task 6/验证阶段再把音频 gate 扩到 modern 路径并
  记录双路径读数；不得在 modern 路径伪造 legacy 参数。

### 2.7 TAS 验证执行清单（阻断修复）

- 使用入库 `movies/lordtom-metroid-100p.inputlog` + provenance；FCEUX 原生 `-playmovie` 已实测
  `AtEnding f120784 / EndingType 5 f121988 / IsCredits f122565 / rc=0 f122700`；`movie_sched`
  fm2 自检 120540 帧 OK。
- `parse_tas_sched`/scenario runner 必须保留 **P1+P2 两列**（`100p.inputlog` 有 11 个非零 P2 帧，
  首个 f22450 = 0x88 A+Up；GoPassword 依 P2 A+UP 触发；现代脚本回放不得硬编码 `player2=none`）；
  修改 `tools/scenario_run.py` 的 `expand_pads`/`tools/movie_ref/movie_sched.py`，不再把 `cmd & 0x03`
  复位帧消费丢弃；**确定的 reset 方案**：inputlog 的 `cmd` bit0（0x01）=软复位、bit1（0x02）=硬复位。
  `game-core` Task 7 新增公开 `Sim::reset_soft()` 与 `Sim::reset_power_on()`；f1 `cmd=0x01` 调用
  `reset_soft()`（随后 f2 正常 tick，不把不复位当默认；f1 软复位状态与 FCEUX boot 状态逐字段对照，
  记录在 Task 7 验证）。f1 固定 `cmd=0x01` 走 `reset_soft()`；其他帧 `cmd` 含 bit1 时走 `reset_power_on()`（Lord Tom inputlog 首帧 `00 00 01`）。
- `100p.inputlog` 120540 帧，FCEUX 读到 122700 帧（f120784 AtEnding、f121988 EndingType 5、
  f122565 IsCredits）；验证 runner 必须在 inputlog 用完后补零输入继续到 122700（并断言目标帧），
  Files 纳入 `tools/scenario_run.py`、`tools/movie_ref/movie_sched.py`、`tools/movie_check.py`（不是 `tools/movie_ref/movie_check.py`）。
- 新内核跑 100%：与 FCEUX 原生 oracle 对比事件计数（ending_reached/ending_kind 帧 120784/121988/
  122565/122700、`player.position`/health 等）；任何分歧按真 bug/时序相位/缺口分类，不新增容差；
  未到结局/未通过则**停止在验证阶段，不进入退役**。【2026-12-29 更正：Task 7 内部 100% TAS 对拍结果如实记录，不阻塞退役；Task 7b/8 以 D8 功能验收 + `v-shell-exit` pass 为准，见下方 2026-12-29 更正】
- 契约场景统计以 manifest 为准（当前 36=35 T2+1 T1，含 legacy/已知偏差项），不得写成“36 T2 全绿”；
  any% `t1-any-6725m` 仍不到结局（f28690 无 ending_reached），保留为非通关 fixture。**阶段 2 出口文书修订已完成用户授权**：
  用户 m52972/m53212/m53637 已裁定将“any% 到结局+默认 game-shell-pc”替换为“100% TAS 到结局+
  用户看录屏+默认 game-pc”；宪章/开发计划/计划/账本已按此同步，Task 6 记录授权号与证据。
- 验证通过判据（先于删除；【2026-12-29 已被 D8 取代，见下方更正】）：无 bug 路线新内核通关（2026-12-26 用户 m11771 裁定 A；100% TAS 仅内部对拍，不得用 BUG-092/112–115） + ending/事件读数与 FCEUX 对照通过 + 用户看录屏
  （用户已同意提交 Task8 音频，但录屏需另录/展示） + 35 T2 全部 pass/既有偏差登记 + 全量
  `cargo test --workspace --locked`、`run.py check`、`pytest`、`gates check` 通过；新 crate 依赖/边界
  门禁通过；不满足则停。
  > 【2026-12-29 更正】按 D8（用户 m31185）验收出口改为「功能用例覆盖主要玩法 + 人看录像」，不再要求无 bug 路线通关到结局；100% TAS 仅内部对拍。用户本轮裁定：残留真差 known-gap 7/8/11/12/13/20 登记为 known-gap、退役后继续修，不阻塞退役；13 条录像用户只看过部分，验收记录保留待确认，不登记「人看录像通过」。【2026-12-29 复核：`v-shell-exit` 独立只读 PASS（无 P0/P1），阶段 2 出口按 D8 记录通过；Task 8 已执行删除】

### 2.8 阶段 4 退役前置、闭包与门禁替换

- 删除例外句：**未通过验证不得进入退役**；迁移期间保留旧入口（迁到 `game-oracle` legacy 宿主）
  作新/旧双跑回退面，通过后切默认删除。
  > 【2026-12-29 更正】此处的「验证」= D8 功能验收 + Task 7b 的 `v-shell-exit` pass；Task 7 内部 100% TAS 对拍不作为退役硬前置。`v-shell-exit` 通过条件见计划 Task 7b（部分观看待确认不登记通过、残留 known-gap 7/8/11/12/13/20 登记不阻塞、84 场景可复现汇总）。
- 顺序：Task 4 把根 `Cargo.toml` 的 `default-members` 指向 `crates/game-oracle` 并设其 `default-run = "game-shell-pc"`（legacy 宿主，不切到 game-pc）；Task 5 只交付 `game-pc`，不切默认；**Task 7b（删除前）**把 `default-members` 切到 `crates/game-pc`、把 `tools/contract/run.py` 默认 kernel 切到 `modern`（保留显式 `--kernel legacy` 回退）并执行阶段2出口 `v-shell-exit` 复核；Task 8 删除 `game-oracle` 并完成阶段4。Task 5/7b 之前保留旧入口双跑回退面。
  > 【2026-12-29 更正】Task 7b 前置按 D8 验收范式（功能用例覆盖主要玩法 + 人看录像），不再要求无 bug 路线通关到结局；残留真差 known-gap 7/8/11/12/13/20 登记为 known-gap 退役后继续修，13 条录像部分观看待确认。
- 删除前机械闭包清单（逐项先改/删后核）：`cargo tree -i legacy-core`/`-i game-leaf`；
  全仓 grep `legacy_core`/`game_leaf`/`legacy-core`/`game-leaf`/`game-oracle`/`game-shell-pc`：
  - `crates/game-shell/game-shell-pc/src/{main.rs,script.rs,contract.rs,bin/apu_dump.rs}`（Task 4 把 legacy/modern 宿主迁出；`lib.rs` 保留并改写为仅平台库 API；`sha256.rs` 已在 Task2 删）
  - `crates/game-oracle/Cargo.toml`、6 bin（rust_screenshot 等）+11 tests：**Task 8 删除整个 `crates/game-oracle` 包**（不再保留“非旧核心部分”）；FCEUX harness（`oracle/`、`tools/fceux_*`）、`rom/`、`movies/` 永久保留；从 workspace members 删除 `crates/game-oracle`（`default-members` 已在 Task7b 设为 `crates/game-pc`，此处不再改默认）并同步依赖它的 tools/gates
  - `crates/legacy-core/tests/*` 8 个 integration tests、`crates/legacy-core`/`crates/game-leaf` 全目录、crates/game-core 中依赖旧结构测试（若有）
  - `tools/port_coverage.py`、`tools/l4_diff_run.py`、`tools/diff_traces.py`、`tools/sem.py`、`tools/playable_gate.py`、`tools/tas_replay_diff.py`、`tools/nes_map_check.py`、`tools/no_raw_addr.py`、`tools/raw_surface.py`、`tools/rewrite_coverage.py`、`tools/raw_execution_report.py`、`tools/stage_a_nodes.py`、`tools/fix_dispatch.py`、`tools/diff_visual.py`、`tools/entity_ownership.py`、`tools/lag_oracle_table.py`、`tools/tests/test_nes_map.py`、`tools/tests/test_lag_oracle_rust_leg.py` 等改/删；`tools/movie_ref` **逐文件清单**：保留参考链 `movie_sched.py`/`fceux_ref.lua`/`bizhawk_ref.lua` 及纯解析工具，删除或改写依赖 `legacy-core`/`game-oracle`/旧 Rust 宿主的 `align_legs.py`/`compare_bizhawk_rust.py`/`mechanism_scene.py`/`room_sweep.py` 等（Task8 提交 grep 机械清单）；`tools/movie_check.py` 保留为 TAS 输入自检
  - `gates/cli.py` 中依赖 legacy-core/旧字节面门禁（WP4.2：退役 nes-map/no-raw-addr/raw-surface/semantic-purity，注册 architecture-boundary/契约门禁/领域测试）；同步 `gates/lib_semantic.py`、`gates/miri.sh`、`gates/architecture_boundary.py`、`gates/README.md`；门禁改动单独 commit
  - 【2026-12-29 增补（verifier-retirement 复核）】`proof-checks`（`PROOF_SURFACE` 含 legacy-core/game-oracle int-x/int-y，缺文件即 FAIL）、`routine-inventory`（376 条 legacy-core override/147 条 candidate 须先清理再决定分母退役或重定基，禁止只 `--write`）、`trace-diff` 与 `visual-diff`（旧腿消失，退役/重定向不得静默空跑）、`rust_test_count`（用 `baseline retire` 单独门禁 commit，禁只升不降绕过）；保留 `bankvars` 与 L4 FCEUX 活跃路径（`gate_l4_fceux`/`tools/l4_fceux_judge.py`/`shots_fceux/gen4`）。工具消费者增补：`tools/playable_door_smoke.sh`、`audio_gate*.sh`、`audio_assert.py`、`tools/scenarios/check_door_chain.py`、`tools/scenarios/ability/run.sh`、`door_entry_repro.sh`、`sem_baseline.py`、`tools/int_x_smt_proof.py`、`tools/tests/test_contract_run.py`；`Cargo.lock` 重新生成入库；`crates/game-pc/src/main.rs:145` 旧命令提示更新；`data/status` 增补 `layer-ledger.json`/`arch_coupling_allowlist.json`/`data_boundary_allowlist.json`/`semantic_purity_baseline.json`/`completeness_matrix.json`；CI/hook 已核实无 `.github/workflows`/入库 `scripts/`，不需改 workflow。
  - `data/status/*` 基线/层账本、`Cargo.toml` workspace members（default-members 由 Task7b 定）、文档/AGENTS、`Cargo.lock`。
- `sha256_hex` 已在 Task 2 迁 `game-domain::hash`，旧 shell 副本 Task 2 删除；`game-platform/src/apu.rs` 在 Task 4 删除；`apu_dump` 在 Task 4 迁入 game-oracle legacy、Task 8 随 game-oracle 整包删除；现代 Tier-1 音频仪器由 `game-contract`（Task 3 交付 `--audio-dump/--audio-log`）提供。
- 参考轨道：只删依赖 `legacy-core` 的 Rust 差分宿主；FCEUX 2.2.3 harness/`rom/`/`movies/` 永久保留，D3 不变。
- 删除后验证：`cargo metadata`/`cargo tree` 无 legacy-core/game-leaf；`gates check` 通过且门禁
  未弱化；workspace/T2/TAS/音频门禁通过；独立出口 verifier pass；账本/doc/知识库更新。

### 2.9 现有 finite 工作流缺陷处置（不是新任务，是本方案前置修正）

- `wp-modern-shell-driver` 未提交改动（`main.rs`/`modern.rs` 窗口 modern 路径）先按本方案迁移/
  丢弃：modern 逻辑去 `game-app`/`game-contract`；不得在 shell 留新 legacy/modern 分派。
- 根 `default-members`：Task 4 指向 `crates/game-oracle`（包内 `default-run="game-shell-pc"`），Task 5 不切，Task 7b（D8 验收 + v-shell-exit 通过后）切 `crates/game-pc`，Task 8 只删 oracle members。所有脚本调用从 `-p game-shell-pc` legacy 改为 `-p game-oracle --bin game-shell-pc`（Task 4 Files 含 `tools/playable_door_smoke.sh`、`tools/door_entry_repro.sh` 等）。
- `game-platform/src/apu.rs` 的 `pub mod apu`、shell 的 `tone_write_register`/`PcAudio`/`apu_dump`
  按 §2.5/§2.6 迁移。
- 本轮 `wp6` 已完成阶段 6 切片（S6 出口 pass），阶段 2 整体出口未达成；本方案完成后按无 bug 路线通关证据更新阶段 2 出口判定（2026-12-26 更正；100% TAS 仅内部对拍）。【2026-12-29 更正：按 D8 功能用例覆盖 + 人看录像更新阶段 2 出口判定，不再要求无 bug 路线通关到结局；录像部分观看待确认】

### 2.10 完备性检查表（v4 更新）

- 后端组合根例外是否在宪章/依赖矩阵写明；strict crate 是否零命中（尤其 `game-app` 的
  青色/硬件词）；`game-shell-pc` 依赖是否只剩 `game-platform`。
- `game-contract`/`game-pc`/`game-oracle` 的 CLI/契约/音频/测试入口是否覆盖旧 `run.py`、
  `test_contract_run.py`、`audio_gate*.sh`、`playable_door*`、`port_coverage.py` 等调用。
- 音频 PCM 迁移、boot 初始化、audio-log、WAV/legacy 逐样本回归是否双路径验证；`apu_dump`
  是否迁移。
- 100% TAS 的 P2/reset/帧数/对照判据是否完整；any% 出口决策是否更新文档。
- 退役闭包是否覆盖全部依赖方/门禁/文档/测试，且删除在验证通过之后；FCEUX 参考轨道保留。
- 有无“未通过也可退役”或“验证前删旧入口”的例外；双跑回退面是否明确。

### 2.2 关键接口

```rust
// game-render
pub trait Renderer {
    fn render(&self, scene: &Scene) -> Frame;
    fn render_scrolled(&self, scene: &Scene, offset_x: i32, offset_y: i32) -> Frame {
        let _ = (offset_x, offset_y);
        self.render(scene)
    }
}
/// Sim→Scene 投影的中立接缝：由 game-render-nes 实现（palette/sprite 放置）
/// game-app 持有 `Box<dyn SceneProjection>`，只调用此 trait，不出现 NES 硬件标识符。
/// Task 2 实现为整场景投影（输入 `SceneView`，输出 `Scene` 与视口细偏移），
/// NES 专属调色板/精灵解码全部封装在 game-render-nes::NesSceneProjection 内部。
pub trait SceneProjection {
    fn project(&mut self, view: &SceneView) -> (Scene, i32, i32);
}
pub trait AudioRenderer {
    /// 开机/复位后的音频输出使能（由后端实现，调用方不写寄存器数字）。
    fn start(&mut self) {}
    fn write_tone(&mut self, write: ToneWrite);
    /// 推进一帧（1/60s），追加本帧 PCM 采样。
    fn render_frame(&mut self, out: &mut Vec<i16>);
}

// game-platform
pub trait AudioSink { fn push_frame(&mut self, samples: &[i16]); }
pub trait GameDriver {
    fn step(&mut self, joy1: u8, joy2: u8);
    fn video_frame(&self) -> &[u8];
    fn drain_audio(&mut self, out: &mut Vec<i16>);
}
// run_frame: pump_events → input.poll → driver.step → drain_audio → audio.push_frame → video.present → clock.wait_next

// game-app
pub struct SimSession { /* Sim + renderer + scene_projection + audio backend + rgb/audio buffers */ }
impl SimSession {
    pub fn new(renderer: Box<dyn Renderer>, projection: Box<dyn SceneProjection>,
               audio: Box<dyn AudioRenderer>) -> Option<Self>;
    pub fn step(&mut self, input: &InputFrame) -> Vec<GameEvent>;
    pub fn step_pad(&mut self, joy1: u8, joy2: u8) -> Vec<GameEvent>;
    pub fn sim(&self) -> &Sim;
    pub fn render(&mut self) -> &[u8];
    pub fn take_audio(&mut self, out: &mut Vec<i16>);
}
pub struct ModernDriver { session: SimSession }
impl game_platform::runtime::GameDriver for ModernDriver { /* step/video_frame/drain_audio */ }
```

细节：
- `SimSession` 接收注入的渲染后端、场景投影与音频后端
  （`Box<dyn Renderer>`/`Box<dyn SceneProjection>`/`Box<dyn AudioRenderer>`），自身不提及
  `game-audio-apu`/`game-render-nes` 的类型名；`game-pc`/`game-contract` 负责创建保真后端。
- 音频路径统一为 PCM：`Sim.tick` 的 `SoundFrame.writes` 由 app 调用
  `AudioRenderer::write_tone`；`render_frame(&mut pcm)` 由后端合成；平台壳
  `AudioSink::push_frame(&[i16])` 只负责设备/文件输出，不再持有 APU 状态。
- 平台壳保留原有 `PlatformShell` trait 与 `PcShell` 组装类型；`PcAudio` 从
  “寄存器写入 + 内嵌 APU”改为“PCM 帧队列 + 实时播放 + WAV 记录”。
- 契约观测器（`ModernObserver`）只依赖 `Sim` + `GameEvent` 语义和清单；
  截图诊断需要 `Scene` 时调用 `game-app` 的 view API，不把观测逻辑放进
  产品 crate。音频日志的寄存器文本由 `game-contract` 用后端映射函数生成，
  不改变 `SoundFrame` 语义。

## 3. 迁移与验证顺序

1. **方案与计划**：本文件 + 实施计划，独立对抗复核（verifier 角色，查完备性/
   依赖方向/验证与退役顺序）。
2. **新 crate 与接口**（不切默认路径，旧入口迁而不删）：
   - 建 `game-audio-apu`（拷贝 APU 状态机与映射；旧 `game-platform::apu` 仅迁移完成前临时使用，Task4 同批删除；产品/现代路径用新后端）；
   - 建 `game-app`（从 `modern.rs` 抽出 view + driver + shared script parser；库代码只
     依赖 `game-render` 中立 trait，后端由组合根注入）；
   - 建 `game-contract`（从 shell 抽出 manifest/modern observer/scripted runner + 二进制）；
   - 把 shell 的 legacy 入口（CoreDriver/legacy script/legacy contract/旧 CLI/apu_dump）
     迁到 `game-oracle` legacy 宿主，保持旧 CLI/测试参数可运行；`game-shell-pc` 立即只留
     平台实现；新增 `game-pc` 产品二进制；
   - 更新 `game-platform` trait（PCM 音频，保留旧 AudioSink 过渡别名）、`game-render` trait、
     依赖门禁 `DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`（逐条见 §2.4）、`layer-ledger`、
     architecture-boundary 严格扫描目录（`game-app` 等）与 legacy 基线（只减不增）。
3. **测试与工具接线**：移动/改写的测试（modern/game-app/contract/legacy 各自覆盖）；
   `tools/contract/run.py` 按 kernel 选择 runner（modern → `game-contract`，
   legacy → `game-oracle` 的 legacy 宿主二进制，名称另行登记）；更新
   `test_contract_run.py`、CLI 集成测试与文档中的入口；跑 workspace、契约 pytest/run check、
   gates check（包括新 crate 的依赖方向/层账本/架构扫描）。
4. **对拍验证**（先验证再退役）：
   - 用已入库 `movies/lordtom-metroid-100p.inputlog`（FCEUX 原生 `-playmovie` 已实测
     120784 帧到 AtEnding、122700 帧退出；`movie_sched` 自检 120540 帧通过）驱动
     新内核；输出事件/ending 读数并与 FCEUX 原生 oracle 比对；
   - 全部 35 个 T2 场景 + 1 个 T1（36 场景清单）modern 复跑（允许既有登记偏差，不新增容差掩盖）；
   - 新内核窗口/无头路径可操作、渲染、出声；记录命令/读数/录屏证据；
   - **仅当验证全部通过**才进入退役阶段；未通过/有阻断项则停止并记录，不得删除旧核心/tests。
5. **阶段 4 退役**（验证通过后）：
   - 删除 `legacy-core`、`game-leaf`、旧 shell legacy 模块（CoreDriver/script
     legacy/contract legacy/旧 APU）、旧 oracle 宿主与其旧核心依赖测试；
   - 删除旧字节面门禁/工具/legacy 参数入口，或按 WP4.2 替换为
     `architecture-boundary` + 契约门禁 + 领域测试；门禁改动单独提交；
   - 更新 `AGENTS.md`、宪章/规划/退役账本/规格与知识库；`game-shell-pc`
     只剩平台库；默认构建产物 `game-pc` 为唯一产品入口；
   - 全量验证（workspace、契约 T2、TAS、gates all）+ 独立出口复核。

## 4. 完备性检查表（对抗复核关注点）

- 所有 `game-shell-pc` 现有职责是否都有明确新归属；是否存在漏迁的 `modern.rs`/
  `contract.rs`/`script.rs`/`CoreDriver`/APU 代码路径。
- `game-shell-pc` 的 Cargo 依赖是否只剩 `game-platform`（+ minifb）；平台 trait
  是否无游戏/硬件语义；契约/脚本/测试适配是否彻底在产品路径之外。
  > 【2026-12-31 更正：路线图切片 13】键位配置持久化后 `game-shell-pc` 另依赖
  > `serde`/`serde_json`（`input_config.rs`），平台壳仍不依赖 core/app/render/数据语义。
- `game-core`/`game-app`/`game-render` 等新 crate 是否 zero-hit（BANNED identifiers/
  hex 区间）以及不依赖 `legacy-core`/`game-leaf`/具体平台实现；依赖门禁矩阵是否
  与宪章 §3.2 一致且更新到位。
- `AudioSink` 改为 PCM 后，现代音频、离线 WAV、audio-log、旧 legacy 音频是否
  仍工作；APU 状态机是否只由 `game-audio-apu` 持有且保留既有测试。
- 契约观测/截图/音频日志/输入脚本/`--contract-*` 参数是否都由 `game-contract`
  正确承接；`tools/contract/run.py`、`pytest`、CLI 集成测试、文档入口是否同步。
- 100% TAS 验证路径是否完整（输入调度、帧数、结局判据、FCEUX 对照、未到
  结局的处置）；是否错误把 any% 6725M 当作能到结局的素材。
- 退役是否真的发生在验证通过之后；是否覆盖 `legacy-core`/`game-leaf` 全部依赖方、
  门禁替代、旧测试/账本/文档更新，且不弱化门禁/不留悬空引用。
- 迁移过程中每一步的门禁/独立复核/提交纪律是否可执行。
