# 现代化架构基座：从第一性出发

> 【2026-12-16 补充】本文分层方向与反模式清单被 [modern-rewrite-charter.md](modern-rewrite-charter.md) 采纳为细节来源；保真投影只属于 oracle/测试边界，路线与阶段划分由宪章 §4 取代。
> 目标：为《银河战士》重制版做**区别于《零点任务》的实验版本**打地基——
> 在原版规则与关卡骨架上，长出可扩展的现代外壳（新敌人、换美术、改分辨率、换音源、新动作、地图、存档）。
> 本文只出架构主张与判据，`crates/` 零改动。与既有文档的关系见 §10。

## 摘要

1. **「现代」不是技术栈，而是变动成本**：一次内容扩展需要触碰的 crate/文件数、要跑的回归面、
   以及是否需要为它新增门禁白名单——这三者随内容量增长得越慢，架构越现代。其余（引擎、渲染 API）都是手段。
2. **本仓的「NES 味」有三个根因**，都不是代码风格问题：
   ① 状态即 NES 内存（子系统直接读写 RAM 字节，领域对象没有独立表示）；
   ② 时间即 NMI 帧（`FrameCount`/`iter_gates`/bank 窗口写在逻辑里）；
   ③ 呈现即 OAM/PPU（`core/src/present_nes` 2,055 行 + `game-render-nes` 重复一层）。
3. **主张：领域状态是唯一真源，NES 状态只是它的一份投影**（§2）。保真对拍继续吃投影，
   现代内容只读领域模型。这样 Stage A 的判定网不被拆掉，现代分支也不必继承汇编结构。
4. 七类扩展诉求的落点已在 §4 逐条给出「只在哪层改 + 判据」，其中五类**不需要碰模拟核心**。
5. 顺序有硬依赖：呈现中性化 → 输入意图 → 帧解耦 → 音频事件层 → 存档/回放/地图 → 内容管线。
   倒着做会把像素对拍基线一次次打穿（`stage-b-roadmap.md` §0 已论证）。

---

## 1. 先定义「好」

不同人对「架构现代」有不同默认答案（ECS、数据驱动、组件化、引擎二次开发）。要避免口味之争，
先把好坏变成可观测量。对一款要不断加内容的游戏，真正决定长期成本的是三条曲线：

```mermaid
flowchart LR
  subgraph 内容增长["内容量（敌人/关卡/美术/音轨）"]
    C[内容 N]
  end
  subgraph 成本["三项成本"]
    A[改动半径<br/>碰几个 crate / 几个文件 / 要不要改引擎]
    B[回归成本<br/>像素格 + TAS 字节 + 单测 + 门禁白名单]
    D[认知成本<br/>一种内容有几种写法 / 新人要读多少层]
  end
  C --> A
  C --> B
  C --> D
  A --> 结论[架构质量]
  B --> 结论
  D --> 结论
```

判据（本文提议，可直接写进门禁）：

| 观测量 | 现状（HEAD 实测） | 目标方向 |
|---|---|---|
| 新增一个敌人要改的文件数 | 行为函数 + 数据表 + 资产包 + 测试，约 4–6 处，且数据表在 `crates/game-data/src/enemy/` 里手写 | 1 个数据文件 + 0–1 处引擎代码 |
| 替换一张美术资产 | 改 ROM 派生资产包、重签 `asset-pack` | 换资产源文件 + 重跑管线，不碰 Rust |
| 改分辨率 | 需要动 OAM/PPU 语义 | 只换呈现后端 |
| 子系统直写 RAM 的文件数 | **50**（`grep -rl write_ram\|write_io`，8 个子系统目录） | 0（只经 typed face/事件） |
| `legacy-core` 内 `render::oam` 调用点 | **24**（不含 `present_nes` 自身） | 0（经中性 `PresentFrame`） |
| 逻辑层里 256×240 / 8-sprite / PPU 概念 | `core/src/present_nes` 2,055 行整块在逻辑 crate；`memmap` 8,978 行 | 呈现后端内 |

一句话：**现代架构 = 内容量增长时，上面这些数字不跟着涨。**

## 2. 根因与主张：领域状态是唯一真源，NES 是投影

### 2.1 根因拆解

```mermaid
flowchart TB
  subgraph 现状["现状：一层到底"]
    L1[逻辑状态 ≡ RAM 字节<br/>memmap typed face / ram_map 常量]
    L2[时间 ≡ NMI 帧<br/>FrameCount / iter_gates / bank 窗口]
    L3[呈现 ≡ OAM/PPU<br/>present_nes 2,055 行在 core]
    L1 --> 后果1[领域概念没有独立表示：<br/>「敌人在哪」= 0x0400,X 的字节]
    L2 --> 后果2[60Hz 与 NES 帧账写进规则：<br/>加新动作必须复刻帧预算]
    L3 --> 后果3[分辨率/精灵上限/调色板写死：<br/>换后端 = 改逻辑]
  end
```

后果不是「代码脏」，而是三条缝（seam）不存在：**领域/硬件、模拟/呈现、逻辑时间/展示时间**。

### 2.2 主张

```mermaid
flowchart LR
  Content[内容资产<br/>schema + 版本] --> Domain
  Domain[领域模型<br/>房间/实体/能力/地图/进度<br/>纯语义，无地址] --> Sim[模拟<br/>固定步长规则]
  Sim --> Domain
  Domain --> Present[呈现描述<br/>车道/槽序/精灵/装饰]
  Present --> BackNES[NES 后端<br/>256×240 / OAM / PPU]
  Present --> BackModern[现代后端<br/>任意分辨率 / 图集 / 光照]
  Domain -.->|投影| Proj[保真投影<br/>RAM 字节 / NMI 帧账 / OAM 槽]
  Proj --> Parity[Stage A 对拍<br/>TAS / L4 / trace]
```

- **领域模型**回答「是什么」：敌人在房间内的语义位置、状态机相位、能力集、地图格子状态。
- **保真投影**回答「在 NES 上会是什么字节」：由领域模型 + 原版规则确定性算出的 RAM 镜像。
  它只在对拍构建里启用；`gates/cli.py trace`、`l4`、`parity.py` 继续吃它，判定网一分不减。
- **现代后端**只消费呈现描述，不知道 RAM/OAM 存在。

这条主张的关键在于**它不要求重写**：投影与被投影的是同一份语义，逐子系统迁移即可（§5），
且迁移过程中的每个子系统都能用「投影字节 == 原实现字节」自证等价——这正是 Stage A 已有资产。

### 2.3 为什么不选另两条路

| 方案 | 为什么否决 |
|---|---|
| 在现有 `legacy-core` 里加 `modern/*` 子树（`stage-b-roadmap.md` v0 的默认） | 保住判定网，但现代内容仍读 RAM 字节与 NMI 帧账 ⇒ 每加一个内容都要理解 6502 布局，扩展成本曲线不降 |
| 另起一个新引擎、把原版当参考 | 丢掉 1466 例测试、TAS/L4 判定网与全部已有语义考证，等于重开项目；且「保真」这一实验变量消失 |

## 3. 目标分层与依赖方向

沿用 `nes-hardware-inventory.md` 的七层定义（`core-architecture-split.md` §1.1 已裁定），补一列「现代化后新增职责」：

| 层 | 只允许知道 | 现代化新增职责 | 现状落点 |
|---|---|---|---|
| contract | 有出处的常量、纯数据布局 | 资产 schema（版本化） | `game-data`、`game-leaf`、`ram_map` |
| domain | 纯语义类型 | 领域模型：房间/实体/能力/地图/进度 | **缺失**：塞在 `memmap/*_face.rs` |
| subsystem | 自己的状态机 + 输入/输出事件 | 行为规则（数据驱动、可组合） | **缺失**：与 game 同 crate（9 模块 4.2 万行） |
| game | 帧调度、子系统编排、确定性时钟 | 固定步长 + 快照/回放 | `legacy-core/src/frame` 9,558 行（超载） |
| present | 「要画什么」的中性描述 | 视口参数化、装饰层、HUD | `render/{snapshot,presenter}.rs` 半成品 |
| present-nes | PPU/OAM/VRAM 字节映射 | 作为**一个**后端存在 | `core/src/present_nes` 2,055 行 + `game-render-nes` |
| fidelity | （新增）领域→NES 字节投影 | 只在对拍构建启用 | **缺失**：现在就是逻辑本身 |
| platform / shell | 窗口/输入/音频/文件 | 存档槽、分辨率、设备映射 | `game-platform`、`game-shell-pc` |

依赖方向（箭头 = 依赖；`fidelity` 与 `oracle` 是旁路，不进入产品依赖链）：

```mermaid
flowchart BT
  leaf[game-leaf<br/>原语] --> data[game-data<br/>资产 schema]
  data --> domain[domain<br/>领域模型]
  domain --> subsys[subsystem<br/>行为]
  subsys --> game[game<br/>编排/时钟]
  game --> present[present<br/>中性描述]
  present --> pnes[present-nes<br/>后端]
  pnes --> plat[game-platform<br/>trait]
  plat --> shell[shell<br/>窗口/输入]
  domain -.-> fid[fidelity 投影]
  fid -.-> oracle[game-oracle<br/>对拍]
```

硬规则（可机械判）：`domain` 不得出现 `0x` 地址、不得 `use crate::memmap`；`present` 不得出现 `oam/ppu/vram` 词面；
`subsystem` 不得依赖 `present-nes`；`fidelity` 只能被 `game-oracle` 与测试依赖。

## 4. 七类扩展诉求 → 落点

「只在哪层改」是本文最该被验证的部分：若某一类必须同时改三层，说明该缝还没建好。

| 扩展诉求 | 主要落点 | 需要新增的资产/schema | 判据 | 风险 |
|---|---|---|---|---|
| 新敌人 | `subsystem`（行为）+ `game-data`（属性/动画/掉落） | 敌人条目 schema：状态机名、属性表、动画集、掉落、声音事件 | 数据校验门 + 一个 replay 场景断言「它能被击杀且不崩」 | 行为脚本若写成 Rust 特判，会退化成今天的样子 |
| 替换美术 | 资产管线 + `present-nes` 后端 | tileset/图集映射规则（tile↔图元）、调色板 | 只换源文件，`cargo build` 不改代码 | 原版美术与 tile 语义耦合（metatile 8×8） |
| 改分辨率 | `present` + 后端 + shell | 视口参数（逻辑分辨率、缩放策略、宽高比） | 两个视口的裁剪单测；保真视口像素不变 | 逻辑若含屏幕坐标（`Samus.y - ScrollY`）会立刻暴露——这正是要修的 |
| 换音源格式 | 音频后端 + 资产管线 | 乐句/音效事件层（「播放什么」）+ 后端（APU/MIDI/OGG） | 事件序列 golden：同一事件序列在两种后端产出等价时轴 | 原版音乐是 APU 逐帧写寄存器，事件层要先把「音符/包络」提炼出来 |
| 新动作（对齐 ZM） | `subsystem` + 输入意图 | 动作表（帧数/位移/派生/取消窗口） | 动作表驱动单测 + 手感场景脚本 | 帧预算与原版帧账冲突 ⇒ 必须在解耦后做 |
| 小地图 + 全局地图 | `domain`（探索状态）+ `present`（HUD/地图层） | 房间图结构（格子/连接）+ 探索位图 | 地图由存档状态派生，不额外存副本 | 原版房间是屏幕流，需要补「房间图」抽象 |
| 存档 | `domain` + `platform`（存储） | 领域状态快照 schema + 版本迁移 | 读档后 N tick 字节 == 存档点（保真）/ 语义等价（现代） | 快照若包含 NES 字节，版本一改就废 |

## 5. 迁移顺序（每步都能自证、都能回退）

原则：**先建缝，再搬内容，最后才加特性**。每步都满足「关闭即回退」（`stage-b-roadmap.md` §2.3）。

```mermaid
flowchart LR
  P0[P0 基座<br/>domain 骨架 + 投影边界 + 资产 schema] --> P1[P1 present 中性化<br/>脱离 OAM 调用点]
  P1 --> P2[P2 输入意图层<br/>动作语义]
  P2 --> P3[P3 帧解耦<br/>固定步长 + 快照]
  P3 --> P4[P4 音频事件层<br/>+ 后端抽象]
  P4 --> P5[P5 存档/回放/地图<br/>状态即数据]
  P5 --> P6[P6 内容管线<br/>schema 校验 + 热加载]
  P6 --> P7[P7 新特性<br/>宽屏/新动作/新敌人/美术]
```

| 步 | 做什么 | 完成判据（门禁） | 为什么必须先做 |
|---|---|---|---|
| P0 | 领域类型草案（房间/实体/能力/进度）+ `fidelity` 旁路骨架 + 资产 schema v1 草案 | `domain` 层方向门绿；一个子系统完成「领域→投影」等价自证 | 没有领域层，后面每一步都在加硬件特判 |
| P1 | 把 24 处 `render::oam::*` 调用改成产出 `PresentFrame`；`present_nes` 收成后端 | `legacy-core` 中 `render::oam` 调用点 = 0；L4 逐格不变 | 呈现是最大污染源，且改动可像素自证 |
| P2 | 输入从「按键位」升到「意图」（跳/射/变球/地图/暂停） | 输入映射单测；原版行为字节不变 | 新动作必须先有意图层，否则是硬编码特判 |
| P3 | 模拟固定步长；保真态 = 1 tick/帧；现代态允许渲染插值 | TAS 2400 帧字节不变；`case-fcprobe` 不降 | 分辨率与手感都依赖「时间与渲染解耦」 |
| P4 | 音频从「写 APU 寄存器」提炼为事件层（乐句/音效/包络参数） | 事件 golden；APU 后端复刻现状 | 换音源格式只有在事件层存在时才是「换后端」 |
| P5 | 存档 = 领域快照 + 版本迁移；回放 = 输入日志 + 种子；地图 = 探索状态派生 | 读档回放字节等；地图由状态重建 | 存档若早做，会把 NES 字节固化进文件格式 |
| P6 | 资产管线：schema 校验、版本、图标/图集/音轨导出、dev 热加载 | 管线门：schema 不合规即拒；资产改动不需改 Rust | 让「加内容」真的不需要动引擎 |
| P7 | 宽屏、新动作、新敌人、美术替换、Boss 演出（`stage-b-roadmap.md` B1–B8） | 各特性自己的场景判据 | 前面都就位后，这一步是纯内容工作 |

## 6. 内容管线：让「加内容」不碰 Rust

```mermaid
flowchart LR
  Src[源资产<br/>图集/图元表/敌人表/关卡/音轨] --> Build[管线<br/>tools/]
  Build --> Schema{Schema 校验<br/>版本 + 引用完整性}
  Schema -->|不合规| Fail[门禁红：列出字段与行]
  Schema -->|合规| Pack[资产包<br/>版本化]
  Pack --> Runtime[运行时装载<br/>只认 schema]
```

要求：

- **一种内容只有一种写法**。敌人属性/掉落/动画要么全在数据文件，要么全在行为脚本，不允许一半一半。
- **schema 版本与迁移**：资产包带 `schema` 字段；改结构必须带迁移函数与「旧包仍可读」测试。
- **引用完整性**：敌人引用的动画/声音/图元必须存在，否则门禁红（不要等到运行时 panic）。
- **资产版权边界不变**：`rom/` 永不入库、BYO-ROM；重制资产（美术/音轨）独立目录且可替换。

## 7. 时间与帧：两个时钟，一条规则

- **模拟时钟**：固定步长（保真 60Hz），规则只在 tick 里。
- **呈现时钟**：任意帧率；只做插值/重复，不改变模拟状态。
- **保真态**：1 tick/帧、`FrameCount` 逐帧对齐——这层语义保留在 `fidelity` 投影里，不进领域规则。
- **规则里禁止出现「绝对帧号」**：现在的 `frame` 层已有「core 生产面按帧号特判 0 处」的账
  （`core-architecture-split.md` §0），要守住它，而不是等到现代化时再修。

## 8. 输入：意图层

```mermaid
flowchart LR
  Dev[设备<br/>键盘/手柄/触屏] --> Map[映射<br/>settings]
  Map --> Intent[意图<br/>jump / shoot / morph / map / pause / aim]
  Intent --> Rules[规则<br/>读意图，不读按键位]
```

- 规则只读意图（+ 设备无关的方向量），不读 `$12-$17` 位。
- 保真态下意图→按键位的映射由「原版设备模型」提供，字节面不变。
- 新动作（下蹲射击、跳跃下射、冲刺）全部是「意图集合 + 动作表」，不是 `if key { ... }`。

## 9. 与《零点任务》的边界

本实验的产品定位：**原版骨架 + 现代外壳**。

- 保留：原版房间拓扑与敌人布局的**规则**（可替换数据，但默认数据仍来自原版）。
- 借鉴：动作集与手感目标、地图信息架构、存档体验、Boss 演出节奏。
- 不复制：ZM 的关卡数据、剧情演出、美术与音乐（版权与「实验变量」双重原因）。
- 差异化的机会：更强的动作表达 + 现代呈现 + 可 mod 的内容层，而不是「ZM 的复刻」。

## 10. 反模式与红线

- 不在「现代化」名下悄悄改保真常量；现代路径一律 feature/启动参数显式开启（`stage-b-roadmap.md` §2.1/§2.3）。
- 不用环境变量做逻辑开关（AGENTS.md §3.8，已有 `no-env-hooks` 机械执行）。
- 不为单个敌人/房间写特判；特判就是「这条规则还没数据化」的信号。
- 不在子系统里直接 `write_ram` / `render::oam`（当前 50 个文件 / 24 处调用点，是迁移账不是许可）。
- 不把「能跑」当验收：每步都必须有可复算判据（字节等 / 像素等 / 事件等）。

## 11. 已定决策

| # | 议题 | 裁定 | 落地约束 |
|---|---|---|---|
| 1 | 主线选择 | **接受「领域模型 + 保真投影」** | `fidelity` 投影层单列；保真对拍仍吃投影；领域层禁止出现 NES 词汇 |
| 2 | 内容边界 | **支持新增与原版不同的房间/敌人布局** | 领域模型从 v1 起与 ROM 数据解耦：房间/实体/连接是领域数据，ROM 表只是「默认内容包」 |
| 3 | 呈现依赖 | **先在现有软件呈现上做视口参数化** | 本轮不引 `wgpu`/第三方引擎；判据=「逻辑里不出现屏幕坐标」可被机械检出 |
| 4 | RAM 层 | **删掉 RAM 层，状态改由 Rust 结构体持有** | 字节镜像降级为对拍产物：仅 `project_ram()` 单向生成；逐域迁移判据见 [ram-layer-retirement-plan.md](ram-layer-retirement-plan.md) |

决策 2 的推论：`game-data` 从「ROM 表镜像」升格为「内容包的一种实现」，不是领域的唯一来源。
决策 3 的推论：`present` 层必须先有「视口/图层」抽象，再谈后端替换，否则换后端只是把 OAM 换成另一套硬编码。
决策 4 的推论：`Manager` 的 `storage` 字段终态删除；现代功能一律读结构体字段，字节面只在对拍路径出现。

## 12. 首轮工卡（P0 → P1，每张都可独立验收）

工卡只写**范围、判据、依赖**，不写实现细节；实现随卡附带证据。

| 卡 | 范围 | 完成判据（可复算） | 依赖 |
|---|---|---|---|
| D0 | 新建 `crates/game-domain`：房间/实体/能力/进度四组纯类型，零依赖 | crate 存在且 `cargo test -p game-domain` 绿；`layer-ledger` 登记为 `domain`；`Cargo.toml` 无任何 workspace 依赖 | — |
| D1 | `fidelity` 旁路骨架：`legacy-core` 读领域态生成保真 RAM 页的最小通路 | 一个子系统完成「领域 → 投影」等价自证（同输入下投影结果与现有路径逐字节等） | D0 |
| P1a | `render::oam` 24 处调用点改为产出 `PresentFrame`（先只包一层类型，不改像素） | `legacy-core` 中 `render::oam::*` 调用点 = 0；L4 逐格不变 | D1 |
| P1b | `present_nes` 收成「后端之一」：`PresentFrame` → 现行 OAM 写入 | 同上；`present_nes` 可被另一个后端替换而不改 `legacy-core` 逻辑 | P1a |
| P1c | 视口参数化：`PresentFrame` 带视口（宽高/缩放/裁剪），保真默认 256×240×1 | 新增单测：逻辑层不出现屏幕坐标；宽屏参数只影响呈现 | P1a |
| V0 | 输入意图层最小集（跳/射/变球/暂停/地图） | 意图映射单测；原版行为字节不变 | P1c |
| A0 | 资产 schema v1：敌人/房间/音轨三类带版本与引用完整性校验 | 管线门：不合规即红并列出字段 | D0 |

顺序：D0 → D1 → P1a →（P1b ∥ P1c）→ V0，A0 可与 D+|P1 并行。

## 13. 与既有文档的关系

| 文档 | 关系 |
|---|---|
| `docs/north-star.md` | Stage A 未完成前，本文所有内容属 Stage B 预研；不得污染保真基线 |
| `docs/design/stage-b-roadmap.md` | 需求拆解与双轨开关、阶段路线；本文补「为什么这样分层」与「缝的判据」 |
| `docs/design/core-architecture-split.md` | 七层定义、三个裁决点（RAM/帧/渲染归谁）、现状规模；本文是其「现代化目的」版本 |
| `docs/design/nes-boundary-isolation.md` | 呈现层搬迁的 P1 边界与依赖；本文 P1 步的输入 |
| `docs/design/core-module-boundaries.md` | `legacy-core` 层准入判据（7 条）；本文新增 `domain`/`fidelity` 层的准入草案 |
| `docs/design/interface-ization-plan.md` | `game-leaf` 零依赖原语层；本文 P0 可复用的地基 |
| `docs/design/data-driven-architecture.md` | 数据/逻辑分离已裁定；本文把它推进到「内容 schema + 管线」 |
| `docs/design/nes-hardware-inventory.md` | NES 概念计数与泄漏分级；本文所有「现状数字」的取数口径来源 |
