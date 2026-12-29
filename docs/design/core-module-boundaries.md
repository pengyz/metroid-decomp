# legacy-core 层准入（核心逻辑层）

> 层准入账本条目：`data/status/layer-ledger.json` → `id=legacy-core, layer=game`。
> 本文件回答三个问题：**这层为什么存在、凭什么获准、准入条件是什么**。箭头方向由
> `dependency-direction` 门判，体量由 `core-shape` 门判，此处不重复。

## 职责

`crates/legacy-core` 是《银河战士》重制的**纯逻辑核**：把 ROM 行为翻译成与平台无关的状态机，
每 60Hz tick 推进一步，产出 `Manager` 状态与渲染指令；它不知道窗口、键盘、音频设备或文件系统存在。

分层（产品层/映射层＝`crates/legacy-core/src/lib.rs` 头注；适配层＝`present_nes/`、`render/` 的既有职责，头注未单列）：

| 面 | 模块 | 允许做什么 | 禁止做什么 |
|---|---|---|---|
| 产品层 | `state/ enemy/ frame/ samus/ world/ pickup/ input/ weapon/ ui/ sound/ ending/ title/` | 状态机语义、ROM 行为复刻、`BUG-xxx` 保真登记 | 裸读地址、直接调平台 API、非确定性源 |
| 映射层 | `memmap/`、`ram_map.rs` | RAM/寄存器地址与语义映射（**地址只此一层**） | 承载玩法规则 |
| 适配层 | `present_nes/`、`render/` | 把逻辑状态投影成呈现面（OAM/VRAM/PPU 页），接 `game-render-nes` 的纯值类型 | 引入平台 I/O |

## 为什么是 `game` 层

它承载产品行为，既不是跨项目的契约（`contract`），也不是平台域（`domain`）、PC 壳（`pc-shell`）
或工具（`tool`）。`game` 层的存在理由=**行为等价性只能在纯逻辑层被差分判定**：
`oracle`（Mesen2/FCEUX）给出同一帧的 RAM/画面，`legacy-core` 在相同输入序列下必须给出同形状态。

## 准入条件（全部机械可判）

| # | 条件 | 判据 | 门禁 |
|---|---|---|---|
| 1 | 无 I/O、无平台依赖 | `Cargo.toml` 依赖只允许 `game-leaf`/`game-render-nes`/`game-data` 与 std | `dependency-direction`（本仓无独立的平台耦合门） |
| 2 | 确定性 | 时钟=虚拟 tick、随机=`GameRng` 可注入；不用系统时间/环境变量 | `no-env-hooks`、`rust-tests` |
| 3 | 地址只在映射层 | 产品面裸地址数不高于基线（only-shrink） | `no-raw-addr`、`raw-surface` |
| 4 | 命名不带 NES 词泄漏 | 产品面 `oam/ppu/nmi/vram/…` 词频 only-shrink | `semantic-purity` |
| 5 | 体量受控 | 单模块 ≤ 16,000 行、单文件 ≤ 3,000 行（当前 147 文件 / 63,643 行；最大模块 `enemy` 14,081 行；最大文件 `samus/physics.rs` 2,931 行，已贴近上限） | `core-shape` |
| 6 | 行为有对拍 | 渲染帧对拍（L4）+ 状态对拍（sem）作为诊断仪器 | `l4`、`trace-diff` |
| 7 | 缺口 fail-loud | 未移植处 `unported!` 宏爆在 bank:addr，不得静默跳过 | `rust-tests`、`routine-inventory`（unported 计数） |

## 与相邻层的依赖方向

```
game-shell-*（平台壳） ──→ legacy-core ──→ game-render-nes（纯值呈现类型）
        │                    │  └────→ game-leaf（arith/rng/gap 叶子原语）
        └──→ game-platform ─┘  └────→ game-data（资产包：ROM 派生数据）
```

- **上游**：`game-leaf`（零依赖叶子原语）、`game-render-nes`（OAM/VRAM/PPU 纯值类型）、`game-data`（资产包，`pub use game_data::pack` 后上游统一从这里初始化）。
- **下游**：`game-shell-pc` 等平台壳；`game-oracle`（差分宿主，依赖 `legacy-core` + `game-data`）；`game-tools` 只依赖 `serde_json`（读 dump/state.jsonl），当前**不**依赖逻辑核。
- **禁止**：`legacy-core` 依赖任何 `game-shell-*`；`game-render-nes` 反向依赖 `legacy-core`。

## 证据指针

- 分层与拆分历史：`docs/design/core-architecture-split.md`、`docs/design/core-scc-split.md`
- NES 边界与呈现层隔离：`docs/design/nes-hardware-abstraction.md`、`docs/design/nes-boundary-isolation.md`
- 可复现的机制说明：`docs/methodology.md`（无 I/O 核 + oracle 对拍）
- 门禁读数：`python3 gates/cli.py status`（`core-shape`/`dependency-direction`/`no-raw-addr`/`semantic-purity`/`l4`）

## 变更纪律

1. 任何行为改动必须给出「改哪一层」的答案（AGENTS.md §4），并有 A/B 级证据。
2. 不得为通过测试放宽阈值；不得用环境变量开关生产行为（`no-env-hooks`）。
3. 原版 bug 照抄不修，登记 `docs/bug-ledger.md`（D4）。
