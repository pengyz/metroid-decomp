# 现代化等价重写：项目价值、表现层契约与现代化路线
> 【2026-12-30 更正】D0.1：`game-engine` 已并入 `game-core`（camera/map/mode/viewport 移入 game-core），下游依赖改指 `game-core`。
> 【2026-12-30 更正】D0.2：`game-domain` 已解散，按概念所有权并入 `game-core` 对应概念模块（见 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md`、`docs/design/repo-map.md`、`docs/design/concept-ownership.md`）。以下 2026-12-29 记录保留为历史。
> 【2026-12-30 更正：用户 m46965/m47143/m47164 去 NES 保真】本文 §2 表现层等价口径（保真档/oracle 对照）自 2026-12-30 起作为保真期历史；现行等价口径改为**内容转换字段级等价（`content-equivalence`）+ 现代语义规格/60Hz 功能脚本 + 人看录像**（见 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md` §1.1/§5）。§3.2 依赖图与 crate 职责以 `docs/design/repo-map.md`（D0.1/D0.2 后）为准。
>
> 【2026-12-29 更正】按 `docs/spec/mzm-concept-alignment.md` 方案 B：`game-sim`→`game-rules-nes`（2026-12-29 再改名 `game-core`）、`game-present`→`game-render`、`game-present-nes`→`game-render-nes`；新增 `game-engine`（规则无关引擎语义，依赖 `game-domain`）；`game-render` 依赖 `game-domain`+`game-engine`，`game-app` 依赖 `game-engine`。下表/图示中未更新的旧依赖关系以该 spec §4 与 `gates/cli.py` 依赖矩阵为准。

> 状态：定稿（2026-12-16），已通过独立对抗复核（verdict: PASS）。
> 上位口径：用户 2026-12-16 对项目价值的定义（§1 引文）。
> 文档关系：本文接替 `entity-owned-memory-plan.md`、`ram-layer-retirement-plan.md`、`module-refactor-timing.md` 作为架构路线；`modern-architecture-foundation.md` 的分层方向继续有效，保真投影的边界以本文 §3.5 为准；`north-star.md` 的 Stage A 判据按本文 §2 细化。

## 摘要

《银河战士》（1986，NES）的**现代化等价重写**：向玩家呈现一套与原版**体感基本一致**、但实现更现代的游戏；等价的判定落在**表现层**。执行顺序按用户定义：**先用测试手段对齐表现层（阶段 0 建契约与基线，阶段 1–2 用干净语义结构完成等价重写至对齐通过），然后做现代化改造（阶段 3）**；阶段 4 退役旧 NES 内存架构。阶段 1–2 的新内核以正常 Rust 语义结构实现（不再带 NES 内存机制），但玩家可感知的现代化与面向扩展的架构改造不提前进入——那是阶段 3 的现代化改造。

本文确立三件事：

- 被重写的是**游戏**，不是 6502 程序。ROM、反汇编、规格、findings、NES 内存字节是**证据**，不是游戏架构的模型。
- 等价性的定义域是**表现层**：同一输入序列下，玩家可观察的规则结果、时序、画面、声音、流程一致；内部内存布局、函数切分、硬件资源不构成判据。
- 现代化分四个维度：机制与内容、呈现与音频、**架构与工程**、可玩体验基础设施；四者都在测试保护下推进。

## 1. 项目价值（第一性）

> 「对1986年初代metroid的现代化等价重写；我们呈现的是一套体感基本一致，但更现代化的实现；先用测试手段对齐表现层，然后做现代化改造；现代化的语义不仅仅是我们加了更多的机制，扩展了分辨率，还意味着整款游戏架构在更现代的硬件上，采用更通用的，更容易理解的架构模式。」——用户，2026-12-16

### 1.1 是 / 不是

| 这是 | 这不是 |
|---|---|
| 1986 年初代《银河战士》的等价重写 | 新的银河战士风格游戏 |
| 体感基本一致的完整游戏流程 | 逐字节、逐 RAM 地址等价的模拟器 |
| 在现代硬件上自然、可扩展的实现 | 6502 程序结构的机械翻译 |
| 测试锁定的表现层契约 | 只测内部数据布局 |
| 现代架构 + 现代特性 | 只有画面/分辨率升级 |

### 1.2 三个分离

- **游戏身份**：规则、关卡、敌人、数值、流程与结局，来自 1986 原版。
- **体感表现**：玩家可观察的画面、声音、时序与反馈。
- **实现**：语言、结构、硬件抽象；应当现代化，不应把 NES 的硬件安排带进来。

```mermaid
flowchart LR
  subgraph E["证据层（不决定实现结构）"]
    ROM["ROM / FCEUX / TAS 输入"]
    SPEC["反汇编·规格·findings·页面账本"]
  end
  subgraph G["被重写的对象：游戏"]
    RULES["规则·内容·数值"]
    FEEL["体感：画面·声音·时序"]
    FLOW["流程·进度·结局"]
  end
  subgraph I["实现（现代化）"]
    DOM["领域模型"]
    SIM["确定性模拟内核"]
    PRES["中立呈现 + 可替换后端"]
    PLAT["平台层 / 外壳"]
  end
  ROM --> SPEC --> RULES
  RULES --> FEEL --> FLOW
  RULES --> SIM --> PRES --> PLAT
```

### 1.3 由此确定的不变量

- **保真优先于实现**：保真档下玩家可观察的体感必须与原版一致；实现不被保真约束。
- **证据仍属于取证层**：字节、地址、反汇编是取证手段，可以为取证写适配器，但不能成为游戏逻辑的表示。
- **现代化不是另起炉灶**：现代化改造建立在表现层契约测试的保护下，不另建验证基准、不丢弃取证链；实现允许在契约保护下重写。现代化不得改变保真档的既有体感（除非用户明确裁定）。
- **非目标**：不做通用 NES 模拟器；不兼容任意 ROM；不保留 NES 内存布局兼容；不以“能跑”作为验收。
>
> 【2026-12-30 更正：用户 m46965/m47143/m47164】去 NES 保真后，§1.3 的「保真优先于实现」「现代化不得改变保真档既有体感」以及 §2 表现层等价口径作为保真期历史保留；现行判据改为内容转换字段级等价（`content-equivalence`）+ 现代语义规格/60Hz 确定性功能脚本 + 人看录像 + 工程质量门禁 + 每步独立 verifier；现代语义是默认且唯一路径（见 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md`）。

## 2. 等价性口径：表现层契约

### 2.1 定义

给定输入序列 `I`（逐帧确定的按键序列）与配置档 `P`（保真档），实现 `M` 产生的可观察输出 `O(M, I)` 与 oracle 产生的可观察输出 `O(O, I)` 在契约判据下一致，则称 `M` 在表现层等价于原版。比较的是 `O`，不是内部状态表示。

### 2.2 可观察面

| 可观察面 | 内容 | oracle 采集 | 重写侧采集 | 判据要点 |
|---|---|---|---|---|
| 规则与语义状态 | 玩家、敌人、投射物、道具、房间、门、地图、计时、模式与结局的业务状态 | FCEUX 运行时内存经取证映射转成语义 | 直接从语义模型序列化 | 语义字段，不含地址 |
| 事件 | 射击、受击、拾取、门开、换房、Boss 阶段、音效触发、画面态切换 | 运行时事件导出 | 模拟产生的事件流 | 事件轴对齐 |
| 手感时序 | 输入到状态响应的延迟、动作时序、无敌窗口、移动曲线 | 逐帧状态快照 | 逐 tick 状态 | 相位与帧序 |
| 画面 | 256×240 逻辑分辨率（可见 224 行）、调色板、滚动、HUD、转场 | 截图序列 | 保真呈现后端输出 | 保真档下由同一保真后端输出，检查点截图像素对比仅作诊断记录；验收以人看整片录像无异常为准，现代后端另判 |
| 声音 | 音乐/音效触发时序与 APU 语义 | 逐帧 RAM 写流、APU 寄存器写流、声音事件（不采集波形） | 音频事件流 + 保真 APU 音频后端 | 事件级触发时序 + 人听；APU 寄存器逐帧 diff 仅调试记录 |
| 流程 | 通关、结局、死亡/重生、密码流程 | TAS 整片回放 | TAS 整片回放 | 事件计数 + 人看录像 |

### 2.3 判据层级

- **T1 整片通关不变量**：TAS 录像（阶段2出口=100% Lord Tom TAS；any% 6725M 实测不到结局、保留非通关 fixture）能够走到结局，事件计数（关卡/道具/击杀/换房）一致；录屏由用户本人看一遍确认无异常。这是最高层验收判据。
  > 【2026-12-30 更正：去 NES 保真】T1 整片通关不变量随保真期历史保留；现行验收见 `docs/spec/acceptance-paradigm.md` 顶部去保真说明。
  > 【2026-12-26 更正：用户 m11771 裁定 A】引擎按 D4 保真；验收走无 bug 路线，不得使用 `docs/bug-ledger.md`「验收禁用技巧索引」glitch（卡门/穿墙/离屏冻结/空中弹跳/2P A+UP 重置等）。100% Lord Tom TAS 与 any% 均降级为内部对拍/机制验证输入，不再作验收输入基准；验收输入另建无 bug 路线。
- **T2 事件轴分段全等**：对已登记场景，事件序列与语义检查点全等；只允许**已登记、可复算、有界**的相位/lag 偏移（偏移规则沿用 `docs/design/verification-model.md` §3：有规则、可复算、有界、终点整页重新相等；单向漂移判失败），不得静默放宽。
- **T3 帧轴逐帧对照**：用于定位首分歧与分类的调试仪器，不作硬判定（相位偏移与 lag 会让逐帧出现假分歧）。
- **画面与声音**：画面验收以用户观看整片 TAS 录像无异常为准（`docs/spec/acceptance-paradigm.md`）；保真呈现后端在 T1/T2 检查点的截图像素对比属诊断证据，不是独立验收门；既有 L4 像素对拍继续作 smoke。声音按 `acceptance-paradigm.md`：保真音频后端实现完整 APU 语义（波形合成保留），验收为事件级触发时序对照 + 人听；APU 寄存器逐帧 diff 与旧 `*.apu.hex` 仅作调试记录（不判等）；不判 APU 输出波形（oracle 侧无波形采集路径）。`BUG-090`（旧 shell 音频 v1 桩、无音频输出）在新内核音频切片交付可出声的保真音频后端后按新验收重估，不继承为永久豁免。

**容差与 quirks**：任何容差或相位偏移都必须在 manifest 中登记并说明理由；除此之外默认全等。原版玩家可观察的 quirks 在保真档保留并登记 bug-ledger，现代化档可显式修复。未见过的输入不因通过既有场景就默认可接受——契约覆盖是声明性场景集合，不是全输入证明。

### 2.4 测试台形态（先建）

- **契约 spec**：`docs/spec/presentation-contract.md` 定义观测 schema（带版本的 JSONL 观测流）、场景清单、容差/相位 manifest、运行命令与报告格式；并包含**观测字段 ↔ 取证来源映射表**（字段、NES 地址/规格锚、版本），映射由 oracle 适配器承载，不进入重写侧产品代码。
- **oracle 基准**：FCEUX 为唯一判定 oracle（Mesen2 已按 #322 退役，只可作显式交叉校验）；oracle 基准选择写入契约 spec。
- **场景集**：复用现有 `cases/` 与有效 `movies/*.inputlog` 并派生片段，覆盖：开机/标题/密码、第一房间移动跳跃射击、门/房间切换、电梯、战斗/敌人、道具/拾取、死亡/重生、Boss/结局；缺口登记为待补场景。
  - any% 整片只用 `movies/eien86-6725M.inputlog`（28,690 帧，零容差已验）；`movies/metroid-anyp-3666.inputlog` 为旧截断素材，不得使用。
  - > 【2026-12-21 更正】100% 整片 `movies/lordtom-metroid-100p.fm2`（Lord Tom，TASVideos 2305M）经 FCEUX 2.2.3 原生 `-playmovie` 实测可到结局（AtEnding f120784 / EndingType f121988 / IsCredits f122565，见 `docs/findings/tas-fceux-wine.md`）；项目 `movie_sched` 的 fm2 P1 零容差自检也已通过。影片（连同 inputlog/provenance）作为核心测试物料随仓库提交（`movies/README.md`）。该缺口关闭。
- 旧表述：100% 整片 `movies/lordtom-metroid-100p.fm2` 当前无法整片回放（fm2 自检缺口未补），列作基线缺口，补齐前不计入出口判据。
- **oracle 适配器**：FCEUX 采集 → 语义观测流；所有地址到语义的映射只存在于适配器与 `tools/`。
- **实现适配器**：新实现通过显式启动参数导出同 schema 的语义流，不读地址、不用环境变量开关。
- **比较器**：事件轴对齐、首分歧定位与分类、确定性校验（同一构建、同一机器、同一输入连续 3 次结果 sha 一致，记录构建 commit 与平台）。
- **复用现有工具**：`tools/` 下 `fceux_oracle.py`、`sem.py`、`l4_diff_run.py`、`audio_assert.py`、`event_axis.py`、`parity_guard.py` 等作为采集/诊断组件，统一挂到一份契约报告下。

### 2.5 证据与旧工具的地位

- ROM、反汇编、findings、规格与页面账本仍是取证真相源；D3 不变。
- 字节级对拍（RAM 逐字节、内存列 `.sem`、L4 像素）降为诊断仪器与 smoke，不再作为等价性的定义。
- 完备性矩阵（S/D 机械分母）继续作为覆盖/缺口登记与任务卡来源；它是覆盖仪器，不是 Stage A 验收门（与 `AGENTS.md` D7 的“声明性覆盖、不是机械完备”一致）。
- 过渡期旧 `legacy-core` 可作参考实现与交叉对照，但 oracle 才是判定基准。

## 3. 现代化语义与目标架构

### 3.1 四个维度

| 维度 | 内容 | 关联规划 | 验收 |
|---|---|---|---|
| 机制与内容 | 新能力、新敌人与 AI、新地形与能力锁、新 Boss 体验 | `stage-b-roadmap.md` | 新特性验收 + 保真档不受影响 |
| 呈现与音频 | 更高/宽屏分辨率、现代渲染后端、现代音源后端 | `stage-b-roadmap.md` | 现代档验收 + 保真档对比 |
| 架构与工程 | 阶段 1–2 以干净语义结构实现（正常 Rust、实体自持、去 NES 抽象）；阶段 3 在此之上引入面向扩展的现代架构模式（多后端、内容管线、modding 缝） | 本文 | 结构规则机械检查 + 独立复核 |
| 可玩体验基础设施 | 存档/续玩、地图、输入重绑定等 | `stage-b-roadmap.md` | 功能验收 |

阶段 1–2 用正常 Rust 语义结构完成等价重写（不含 NES 内存机制），属于「对齐表现层」的实现工作；阶段 3 才进入现代化改造——玩家可感知的机制、呈现与体验，以及面向扩展的架构模式（多后端、内容管线、modding 缝等）。

### 3.2 目标架构与依赖方向

箭头方向 = **依赖**（`A → B` 表示 A 依赖 B）；虚线表示测试/取证依赖，不进产品路径。

```mermaid
flowchart TB
  PC["game-pc（组合根）<br/>产品入口：窗口/无头/TAS/音频"]
  CONTRACT["game-contract（组合根）<br/>契约测试台/manifest/观测/音频导出"]
  ORACLE["game-oracle（组合根）<br/>legacy 宿主 · FCEUX 参考链（tools 为同仓脚本非 Cargo 依赖）"]
  APP["game-app<br/>应用装配：SimSession/ModernDriver 投影/共享脚本"]
  SHELL["game-shell-pc<br/>仅平台库：PCM/输入/窗口设备 API"]
  PLAT["game-platform<br/>平台 trait：时钟/输入/视频/音频/存储"]
  SIM["game-core<br/>确定性模拟：状态+系统+规则"]
  DOM["game-domain<br/>语义值对象 + hash"]
  DATA["game-data<br/>类型化内容 schema（零 I/O）"]
  PRES["game-render<br/>中立场景/音频事件 + 后端 trait"]
  NES["game-render-nes<br/>保真渲染后端"]
  APU["game-audio-apu<br/>保真 APU 合成后端"]
  PACK["pack-tool<br/>ROM 提取/打包（仅 game-data）"]
  PC --> APP
  PC --> PLAT
  PC --> DATA
  PC --> SHELL
  PC --> PRES
  PC --> NES
  PC --> APU
  CONTRACT --> APP
  CONTRACT --> PLAT
  CONTRACT --> DOM
  CONTRACT --> DATA
  CONTRACT --> SHELL
  CONTRACT --> SIM
  CONTRACT --> PRES
  CONTRACT --> NES
  CONTRACT --> APU
  ORACLE --> CONTRACT
  ORACLE --> SHELL
  ORACLE --> PLAT
  ORACLE --> SIM
  ORACLE --> DOM
  ORACLE --> DATA
  ORACLE --> PRES
  ORACLE --> NES
  ORACLE --> APU
  APP --> PLAT
  APP --> SIM
  APP --> DOM
  APP --> DATA
  APP --> PRES
  SHELL --> PLAT
  SIM --> DOM
  SIM --> DATA
  PRES --> DOM
  NES --> PRES
  NES --> DATA
  APU --> PRES
  APU --> DATA
  APU --> DOM
  PACK --> DATA
```

| crate | 目标职责 | 目标依赖 | 边界与处置 |
|---|---|---|---|
| `game-domain`（已有） | 语义值对象与纯规则基础类型 | 无 | 零依赖、无机器概念、无屏幕坐标 |
| `game-engine`（新，2026-12-29） | 规则无关引擎语义：视口几何、相机状态、地图投影、活动/模式状态；后续房间定义/实例、地图/世界数据、滚动区域、图层 | `game-domain` | 不依赖数据/规则/呈现/后端/平台/工具 |
| `game-core`（原 game-sim） | 确定性模拟、实体持有、事件产出 | `game-domain`、`game-data`（后续可消费 `game-engine`） | 保真 NES 规则内核；不依赖平台/呈现/后端 |
| `game-render`（原 game-present） | 中立场景与音频事件模型；`Renderer`/`AudioRenderer` trait；重导出视口几何 | `game-domain`、`game-engine` | 不引用任何具体后端类型；只读呈现 |
| `game-render-nes`（原 game-present-nes） | 保真渲染后端（类 NES 光栅，输出现行 256×240 保真画面） | `game-render`、`game-data` | 允许 NES 渲染概念；不依赖模拟内核 |
| `game-audio-apu`（新） | 保真音频后端（完整 APU 状态机与波形合成） | `game-render`、`game-data`、`game-domain` | 允许 APU 语义；实现 `AudioRenderer`；只读打包后的内容/专属段，不解析 ROM |
| 未来现代后端 | 高分辨率/宽屏渲染、现代音频 | `game-render` | 与保真后端并列，可替换 |
| `game-data`（已有，改造） | 类型化内容 schema、校验与内存对象（零 I/O） | 无 | 目标态零 NES 概念；NES 命名提取元数据迁入 `pack-tool`；文件读取/解包由 `game-shell-pc` 或 loader 完成后传入不可变内容对象；迁移期按基线只减不增 |
| `game-platform`（已有） | 平台 trait：时钟/输入源/视频输出/音频输出/存储 | 无 | 不含游戏规则；目标态不含 APU 状态机（`apu.rs` 迁入 `game-audio-apu`） |
| `pack-tool`（已有） | ROM 内容提取与打包 | 仅 `game-data`（**不得依赖任何后端 crate**，dev/build 同样禁止；后端专属段 schema 由后端读取时校验） | 唯一常规允许 NES 解析的产品侧工具；写通用容器与通用 tagged 段；后端专属元数据以 schema id 标注，由读取方按自身模式校验，pack-tool 不调用后端代码 |
| `game-shell-pc`（已有） | 平台实现：窗口/键盘/帧钟/音频输出/存储 | `game-platform` | 外壳不含游戏规则、不含应用装配与测试适配；后端选择与应用装配不由 shell 负责 |
| `game-app`（新，2026-12-22 方案） | 应用装配：`SimSession`/`ModernDriver`、Sim→Scene 投影、音频流水线、输入脚本 | `game-platform`、`game-engine`、`game-core`、`game-render`、`game-data`、`game-domain` | 普通应用库；**不依赖任何具体后端（dev-dependencies 同样禁止）**；不得含 NES 地址/禁用标识符（strict 源码扫描）；不是测试适配器 |
| `game-contract`（新，2026-12-22 方案，组合根） | 表现层契约清单（唯一 schema 实现）、现代观测器、无头采集 runner/二进制 | `game-app`、`game-platform`、`game-shell-pc`、`game-core`、`game-domain`、`game-data`、`game-render`、`game-render-nes`、`game-audio-apu` | 测试台，不进产品路径；允许 NES 语义/地址；禁止依赖 game-oracle/legacy-core/game-leaf |
| `game-pc`（新，2026-12-22 方案，组合根） | 产品入口：窗口/无头/TAS/音频导出，组合 app + 平台实现 + 后端 | `game-app`、`game-platform`、`game-shell-pc`、`game-data`、`game-render`、`game-render-nes`、`game-audio-apu` | 产品 bin；默认构建入口；不暴露 legacy 内核分派 |
| `game-oracle`（已有，迁移期 legacy 宿主/测试台，组合根） | legacy 宿主、旧核心差分宿主、契约/音频测试适配 | `legacy-core`（退役前）、`game-leaf`（退役前）、`game-platform`、`game-shell-pc`、`game-contract`（共享 manifest）、`game-core`、`game-domain`、`game-data`、`game-render`、`game-render-nes`、`game-audio-apu` | 不属于产品路径；允许 NES 语义映射与地址；Task 8 删除整个包，FCEUX harness/参考轨道永久保留 |
| `game-tools`（已有） | 开发期工具 crate | 按需 | 开发工具边界，允许 NES 概念；不被产品 crate 依赖 |
| `game-leaf`（已有） | 旧 `legacy-core` 的小型通用原语 | 无 | 有用原语按需迁入 `game-domain`/`game-core` 内部模块，其余随旧核心在阶段 4 退役；新 crate 不依赖它 |
| 旧 `legacy-core` / `memmap` / `ram_map` / `raw` | 过渡参考实现 | 旧依赖：`game-leaf`、`game-render-nes`、`game-data` | 冻结、不再扩展；这些旧依赖边在阶段 4 随旧核心删除；新 crate 不得依赖旧核心 |

内容加载与后端资产数据流：`pack-tool` 只依赖 `game-data`，从 ROM 生成版本化内容包——通用内容段由 `game-data` 的 schema 定义，保真后端所需的来源元数据（渲染资源提取/上传信息、音频提取信息）以**通用 tagged section + schema id** 写入容器（`pack-tool` 不依赖/不调用任何后端 crate，dev/build 依赖同样禁止）。运行时后端（`game-render-nes`/`game-audio-apu`）依赖 `game-render`/`game-data`（音频另允许 `game-domain`），读取对应 tagged 段并按自身 schema 校验；`game-data` 只提供容器/校验与通用 schema，不认识 NES 概念。内容包经 loader（`game-shell-pc` 或专用 loader）读取并校验，构建不可变内容对象后传给 `game-core`。

### 3.3 现代架构原则

- **语义结构体与方法**：实体持有自身语义状态；示例（示意，非最终命名）：

```rust
pub struct Player {
    pub position: Position,      // 世界位置（像素 + 亚像素）
    pub velocity: Velocity,
    pub facing: Facing,
    pub motion: MotionState,
    pub health: Health,
}

impl Player {
    pub fn step(&mut self, input: PlayerInput, world: &mut World) -> Vec<GameEvent> {
        // 规则、移动、碰撞、受击……只操作语义字段，不出现内存地址
    }
}
```

- **确定性模拟**：固定 60Hz tick；输入按帧采样；无墙钟、无 I/O、无平台依赖；随机数显式持有种子。
- **模拟产生事件**：音效/画面态/受击/拾取/换房等以语义事件交给呈现与音频层，反向不耦合。
- **呈现中立**：呈现层接收只读的场景描述（地块、精灵、HUD、调色板、转场）与音频事件；后端实现其 trait，可替换。
- **内容数据驱动**：新增敌人/地形/房间改内容 schema 与数据包，不改引擎代码；内容带版本与校验。
- **平台抽离**：时钟、输入、画面、音频、存储走 trait；模拟与领域 crate 无平台依赖。
- **可测试性**：规则层单元测试直接测语义；表现层契约测试在边界测可观察输出；产品测试不依赖内存布局。

### 3.4 结构硬规则（由 `architecture-boundary` + `dependency-direction` 机械检查）

门禁实现：`gates/architecture_boundary.py`，注册进 `gates/cli.py`（随新 crate 单独 commit 引入）。

**扫描面与存量基线**：扫描分两档。

- 新 crate 零命中硬检（引入门禁即生效）：`crates/game-domain/src`、`crates/game-core/src`、`crates/game-render/src`、`crates/game-app/src` 以及未来新 crate；`game-contract`/`game-pc` 归组合根豁免但依赖矩阵仍机械检查；`game-core`/`game-app`/`game-domain`/`game-render` 等 strict，`game-platform`/`game-data` 仍属存量迁移目录（走 legacy baseline、只减不增，迁移完成后再转零命中），不列入当前 strict 清单。`game-domain` 当前 `crates/game-domain/src/world.rs` 的 `0xFFFF` 在门禁引入同批改为 `u16::MAX`，不靠白名单跳过。
- 存量迁移目录（`crates/game-platform/src`、`crates/game-shell/*/src`、`crates/game-data/src`）：引入门禁时把逐条命中指纹（路径 + 命中的标识符或十六进制字面量 + 类别，不含行号）记入 `data/status/architecture_boundary_legacy_baseline.json`（2026-12-16 快照）；迁移期门禁要求不得出现基线外的新命中、基线内各类计数不得增加（只减不增）；删除的命中从基线移除，随各目录迁移完成清零并删除其条目后转为零命中硬检。已知待清零项：`game-platform/src/apu.rs` 的 APU 状态机在 `shell-layering-reintegration` Task 4 删除（状态机已迁 `game-audio-apu`）；`game-shell-pc/src/script.rs` 旧核心脚本桥与预设地址在 Task 4 迁出/删除。

源码测试模块同样在扫描面内（按代码标识符与数字字面量扫描，注释与字符串不参与）。

- **禁用标识符**（大小写不敏感，按整个标识符或蛇形片段匹配）：`read_ram`、`write_ram`、`read_wram`、`write_wram`、`memmap`、`ram_map`、`oam`、`ppu`、`vram`、`wram`、`nmi`、`bank`、`zero_page`、`zeropage`、`NesImage`、`NesStorage`、`NesMapped`、`Manager`、`apu`、`pulse`、`triangle`、`noise`、`duty_cycle`、`length_counter`。
- **禁用地址字面量**：十六进制数字字面量落在 NES 内存/设备映射区间即违规——`0x0000–0x07FF`（RAM/零页）、`0x2000–0x2007`（PPU 寄存器）、`0x4000–0x4017`（APU/IO 寄存器）、`0x6000–0xFFFF`（PRG/映射区）；十进制字面量与标准库常量（如 `u16::MAX`、`i16::MAX`）不按地址判定。例外只允许两类：①改写为标准/领域具名常量（如 `u16::MAX`，不得为绕检把地址藏进常量）；②确属非地址用途的领域常量，逐条登记在白名单（按路径、字面量、领域理由、复核提交），新增条目需单独 commit 并写明证据，存量计数只减不增。
- **白名单**：`data/status/architecture_boundary_allowlist.json`（上述例外条目）；存量条目只减不增（删除即清）；新增条目仅对确属非地址用途的领域常量开放，走独立 commit 写明证据并复核，不计入「只减不增」的存量约束。
- **豁免面**（不扫描）：`crates/pack-tool/**`、`crates/game-oracle/**`、`crates/game-tools/**`、`tools/**`、保真/现代后端 crate（`game-render-nes`、`game-audio-apu` 及未来后端）、组合根 `game-contract/**` 与 `game-pc/**`、遗留 `legacy-core/**` 与 `game-leaf/**`。`game-app` 属 strict，不豁免。
- **依赖方向**：由现有阻断门 `dependency-direction` 唯一判定（`architecture-boundary` 不重复判定、不设两套规则）。阶段 1 新建 `game-core`/`game-render` 的同一批 gate commit 必须更新 `gates/cli.py` 的 `DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`，并修复 `_cargo_manifest_edges`：由 `cargo metadata` 或同时解析 `[dependencies]`/`[dev-dependencies]`/`[build-dependencies]`/`[target.*.dependencies*]` 与 `[dependencies.<name>]` 子表（含 `package=` 别名；当前解析器漏读子表与 target 表）；negative fixture 覆盖 target 依赖、dev/build 依赖、别名绕过；阶段 2 新建 `game-audio-apu` 同批登记。目标规则以 §3.2 表与 `docs/design/shell-layering-reintegration.md` §2.4 的唯一矩阵为准：**组合根只有 `game-contract`/`game-pc`/`game-oracle`** 可依赖 `game-render-nes`/`game-audio-apu`；`game-app` 只依赖 `platform/sim/domain/data/present`（dev-dependencies 同样禁止后端）；`game-oracle` 是唯一可在退役前依赖 `legacy-core`/`game-leaf` 的 crate，并允许单向依赖 `game-contract`（禁止 `game-contract→game-oracle`）；其他非组合根 crate 不得依赖任何具体后端、`legacy-core`/`game-leaf`/`pack-tool`/`game-oracle`/`game-contract`/`game-pc`；`game-core` 不得依赖 `game-platform`/`game-render`/后端；渲染/音频后端依赖 `game-render`/`game-data`（音频后端另允许 `game-domain`）；`game-platform` 零依赖；`game-shell-pc` 只允许 `game-platform`；同步删除 `DEP_FORBIDDEN` 中与 §3.2 冲突的 `game-render-nes → game-data` 禁止项。未登记 crate 保持阻断（`unknown_crates>0` FAIL）；负向门禁测试必须覆盖 dependencies/dev/build/target 依赖、`package=` 别名和组合根/非组合根正反例。`game-app` 源码仍按 strict 目录零命中（不得出现 NES 地址/禁用标识符）。
- **不可机械判定的整体规则**（全局内存对象、实体自持、跨实体显式传参）在每片独立复核中逐项检查；可机械判定的部分包括：新 crate 的公开接口不得暴露字节数组或绝对地址，类型名不得出现上表禁用项。

### 3.5 与 `modern-architecture-foundation.md` 的衔接

该文的分层方向（领域模型 → 呈现描述 → 后端；反模式清单；内容管线；两个时钟）继续有效并作为细节来源。区别：本文明确**保真 RAM 投影只属于 oracle/测试边界**，产品架构中不保留“领域状态投影回 NES 内存字节”的路径；其 P0–P7 路线与首轮工卡被本文 §4 的阶段路线替代。

## 4. 实施路线

顺序按用户定义：**先对齐表现层，然后做现代化改造**。阶段 0 建表现层契约测试与基线；阶段 1–2 用正常 Rust 语义结构完成等价重写并通过对齐验收（D2『先行为一致』在此达成）；阶段 3 才做现代化改造（新机制、呈现、体验，以及面向扩展的架构模式）；阶段 4 清理旧架构。旧架构路线冻结，不先补全旧实现再开新内核——对齐由新内核在测试契约下达成，契约独立于实现。

### 阶段 0 · 表现层契约与测试台（先做）

- 写 `docs/spec/presentation-contract.md`；建统一观测 schema、映射表与比较器；接 FCEUX oracle 适配器；给现有实现接语义观测导出（仅测试适配，不改生产架构）；跑场景集并产出基线报告（哪些对齐、首分歧分类、缺口清单）；3 次重跑确定性校验；独立复核通过。
- 建立旧架构退役账本 `docs/design/legacy-retirement-ledger.md`：
  - **切片映射**：语义切片 → 旧模块/文件 → 旧符号/入口 → 被新实现替代的确认点。
  - **删除单元**：文件、模块、函数符号、测试模块逐项登记；共享基础设施（`memmap`/`storage`/`ram_map`/`raw` 路由、NMI 帧组织、调度层）作为**整体退役单元**，在阶段 4 一次删除，不强行拆给单个语义切片。
  - **现有测试去向**：对 1553 个现有测试分类——编码游戏语义/可观察行为的测试（迁移为对应切片的语义测试）与绑定旧内存布局/地址/函数的测试（只保留给旧核心，随旧核心删除）；迁移映射写入账本。
  - **旧核心的过渡使用**：冻结为参考实现与交叉对照，旧核心内的测试继续作为旧实现的回归网直到删除；不再新增字节面批次（在途实体迁移无未提交改动，冻结于 f922c960，已完成批次保留）。
  - **共享依赖兼容**：旧核心依赖的 `game-render-nes`、`game-data` 公共 API 在阶段 1–2 改造期间保持兼容（或用兼容层过渡）；任何公共 API 变更必须让旧核心的 1553 个测试回归网保持通过，直到阶段 4 删除旧核心，兼容层随之一并删除。

### 阶段 1 · 等价重写内核第一竖切

- 新建模拟内核（`game-core`）、中立呈现层与保真后端接入，引入 `architecture-boundary` 门禁（单独 commit）；先走通“开机/标题/开始 → 第一房间玩家移动、跳跃、射击 → 中性场景 → 保真呈现后端”的竖切。
- 断言：该竖切的表现层场景 T2 全绿、保真像素 smoke 一致；新 crate 无 NES 概念（机械检查）；独立复核通过。
- 旧内核冻结；在退役账本登记本切片的替代项；可独立安全删除的旧代码可删除，不能独立删除的部分登记到阶段 4 整体退役单元。

### 阶段 2 · 等价覆盖（按语义域竖切）

| 切片 | 内容 | 主要证据来源 |
|---|---|---|
| 玩家动作与战斗 | 移动/跳跃/碰撞、能量/导弹/炸弹、受击与无敌、死亡重生 | 规格、TAS 输入、oracle 观测 |
| 世界与转场 | 房间数据、滚动与相机、门、电梯、换区、地图状态 | 房间/转场规格、oracle |
| 敌人与投射物 | 敌人 AI、生成、投射物、爆炸、拾取 | 敌人规格、bug-ledger |
| 流程与叙事 | 标题、密码、Boss、结局、存档进度 | 流程规格、整片 TAS |
| 音频 | 声音事件与完整 APU 语义、保真音频后端（能出声） | 声音规格、事件级触发时序对拍、人听 |

每片完成判据：场景 T2 全绿 + 相关 T1 片段可通 + 退役账本登记（旧实现对应项标为仅交叉参考、不再扩展）+ 独立复核 pass；删除以依赖分析为准，不能独立删除的部分留给阶段 4。阶段 2 出口（按用户 m52972/m53212/m53637 授权修订，2026-12-22）：Lord Tom 100% TAS（`movies/lordtom-metroid-100p.fm2`/inputlog，FCEUX 原生可到结局）经新内核到结局并与 FCEUX 事件/结局读数对照通过；用户看录屏确认；35 个 T2 场景全绿/既有偏差登记（总清单 36=35 T2+1 T1）；100% fm2 自检含 P1+P2+cmd；产品默认入口切到 `game-pc`；独立出口复核 pass 与退役账本更新。any% `eien86-6725M` 仍不到结局，保留为已知非通关 fixture，不再作为阶段 2 出口判据。该出口修订已记录并已同步开发计划/计划/账本（2026-12-22）。

> 【2026-12-26 更正：用户 m11771 裁定 A】上述阶段 2 出口中的「100% TAS 到结局」改走无 bug 路线：100% Lord Tom TAS 仅作内部对拍/机制验证输入，不得作为验收输入基准（该片含 BUG-092/112–115 glitch，清单见 `docs/bug-ledger.md`「验收禁用技巧索引」）。

> 【2026-12-28 更正：用户 m31185】每片完成判据的玩法覆盖改以功能用例 + 人看录像为准，完整通关不作为验收出口；显式 ≤1 帧相位放宽规则见 `docs/spec/presentation-contract.md` §7.1。

### 阶段 3 · 玩家可感知的现代化改造

- 现代呈现后端（更高分辨率、宽屏、现代渲染）、现代音频后端；新机制、新敌人与 AI、新地形与能力锁、Boss 体验；存档/地图/输入重绑定等体验设施。
- 现代档与保真档分离，由显式配置/档位选择；默认保真档行为与读数和原版一致；每个现代特性单独验收并复核。

### 阶段 4 · 旧架构退役与门禁切换

- 删除旧 `legacy-core`、`game-leaf`、`memmap`、`ram_map`、`raw`、NMI 帧组织等 NES 结构及整体退役单元；保留保真后端与测试适配器。
- 把 `nes-map`、`no-raw-addr`、`raw-surface`、`semantic-purity` 等字节面门禁以及 `tools/entity_ownership.py --check` 归属对账工具退役（后者不是 `gates/cli.py` 已注册门禁），替换为表现层契约门禁 + `architecture-boundary` 门禁 + 领域单元测试 + ROM/资产门禁。门禁改动单独提交、写证据、不得弱化判据。
- 更新 `AGENTS.md`、`north-star.md`、`README.md` 的权威指针与状态读数。

## 5. 门禁与治理

- 完成定义：规格/证据 + 实现 + 测试（T2 场景、T1 整片）+ 独立对抗复核 pass + 用户验收（整片 TAS 录像）。
- 门禁变更规则沿用 `AGENTS.md`：不得绕过/弱化；改动单独 commit；基线更新留痕。
- 当前基线（2026-12-16）：`gates/cli.py status` PASS=25 FAIL=0 SKIP=3 TOLERATED=1；workspace 测试 1553；`legacy-core/src` 67,334 行，其中 `memmap` 9,128 行；`read_ram/write_ram/read_wram/write_wram` 调用 3,309 处/67 个非测试文件（测试面另计 442 处，共 3,751 处/70 文件）。这些数字是待退役架构的度量，不是目标本身。

## 6. 与既有文档、决策的关系

| 文档/决策 | 关系 |
|---|---|
| `AGENTS.md` D1–D7 | 继续有效：Rust、先行为一致后现代化（D2 由本文阶段顺序落实：阶段 0–2 对齐、阶段 3 才现代化）、ROM 真相、quirk 保真、证据纪律；D2 的“等价”判据按本文 §2 细化。D3/D5 与 `oracle/` 行中 Mesen2 表述已按 `docs/findings/mesen-retirement.md`（#445：活跃判定 oracle=FCEUX 2.2.3，Mesen2 历史/显式交叉校验）同步更正。 |
| `docs/north-star.md` | Stage A/B 框架保留；Stage A 的判据细化为表现层契约（§2），完备性矩阵降为覆盖/缺口仪器（见 §2.5）；已加更正指针。 |
| `docs/design/modern-architecture-foundation.md` | 方向采纳，细节来源；保真投影只在 oracle/测试边界，路线由 §4 替代。 |
| `docs/design/entity-owned-memory-plan.md`、`ram-layer-retirement-plan.md`、`module-refactor-timing.md` | 冻结为历史记录；不再开新的字节面批次。冻结于 `f922c960`（工作树无在途未提交改动），已完成批次与证据保留。 |
| `docs/design/stage-b-roadmap.md` | 阶段 3 的特性清单与默认关闭/双轨规则继续有效。 |
| `docs/design/acceptance-tas-playable.md`、`docs/design/verification-model.md`、`docs/spec/acceptance-paradigm.md` | 工具与判据素材保留，并入 §2 测试台（音频与画面验收按 acceptance-paradigm 现行裁定）。 |
| `docs/bug-ledger.md` | 原版 quirk 在保真档保留并登记；现代化档修复需显式裁定。`BUG-090`（旧 shell 音频 v1 桩）在阶段 2 音频切片交付后按新验收重估。 |

## 7. 风险与反模式

| 风险 | 缓解 |
|---|---|
| 等价重写丢失行为细节 | 取证规格 + oracle 观测契约 + 竖切片；旧实现仅作参考 |
| 测试锁死旧实现/旧地址 | 观测 schema 只含语义；地址映射只在 oracle 适配器 |
| 双重代码期拉长 | 退役账本 + 旧内核冻结、不再扩展；阶段 2 出口切换默认路径 |
| 架构过度设计 | 抽象只在有多个后端或测试需求时引入；默认不用重型框架/ECS |
| 60Hz 性能预算 | 尽早基准化；确定性优先于并行 |
| 现代化蔓延 | 现代档显式开关；保真档不变；每特性验收 |

反模式：把 NES 内存布局/寻址搬进新结构；用地址当 ID；在领域层以 NMI/PPU/bank 为时间或资源模型；先加机制后补测试；用隐藏开关切换行为；以旧实现为唯一真相；把字节/RAM/L4 像素当定义；改门禁阈值让它变绿。
