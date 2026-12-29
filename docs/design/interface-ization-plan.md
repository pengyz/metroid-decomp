# game-leaf 叶层准入（零依赖原语）

> 层准入账本条目：`data/status/layer-ledger.json` → `id=game-leaf, layer=leaf`。
> 本文件回答：**为什么把原语切出 `legacy-core`、凭哪份预算裁定获准、准入条件是什么**。

## 职责

`crates/game-leaf` 持三类**无跨模块依赖**的叶子原语，供 `legacy-core` 以 `pub use` 引回原命名空间
（`crate::arith` / `crate::rng` / `crate::gap` 语义不变，外部调用面零改动）：

| 模块 | 内容 | 为什么是叶子 |
|---|---|---|
| `arith` | NES 6502 侧算术/取模/有符号比较等纯函数 | 无状态、无 ROM 语义，可独立单测 |
| `rng` | `GameRng`（确定性伪随机，可注入种子） | 决定性的唯一随机源；必须能脱离核单测 |
| `gap` | `unported!` 宏等失败即爆的缺口原语 | 缺口左移机制（AGENTS.md D7 机制②），核与工具共用 |

## 为什么单独成层（预算裁定）

- 裁定来源：#374 / #373 候选 A —— 目的=**把上溯依赖压到零**，为后续「核内模块可按需下沉/复用于工具」留缝。
- `Cargo.toml` 明确「**零外部依赖：只允许 std**」⇒ 它不能反向依赖 `legacy-core`/`game-data`/任何 crate，
  因此是依赖图的最底层（leaf），也是唯一能保证「工具/测试可只依赖它」的层。
- `unported!` 宏随 `gap` 迁入 leaf 后，`legacy-core` 侧保持同名入口（宏的 `$crate` 因此指向 leaf），
  避免缺口桩与调用点分属两个 crate 导致的误报。

## 准入条件

| # | 条件 | 判据 |
|---|---|---|
| 1 | 零依赖 | `Cargo.toml` 的 `[dependencies]` 必须为空（仅 std） |
| 2 | 无状态/可重入 | 只有纯函数、值类型、宏；不持全局可变状态 |
| 3 | 不承载 RAM/寄存器/运行期 ROM 语义 | 不读 RAM/寄存器、不写硬件、不驱动帧或实体行为（否则属 `legacy-core` 映射层）。允许逐字节移植 6502 纯函数原语（`arith.rs` 即 `$C2A8/$C2BE/$C2C4/$C3D4` 的纯函数移植）；注释里引用 bank:addr 作**出处**，但不得据此产生副作用 |
| 4 | 命名空间回引 | `legacy-core/src/lib.rs` 以 `pub use game_leaf::{...}` 统一引回，外部仍写 `crate::arith` 等 |
| 5 | 单测独立 | 可在 `cargo test -p game-leaf` 单独跑（不依赖资产包） |

## 与相邻层的依赖方向

```
game-leaf（零依赖） ←── legacy-core ←── game-shell-* / game-oracle
（`game-tools` 不在此图上：它只依赖 `serde_json`，不依赖逻辑核）
```

**禁止**：`game-leaf` 依赖任何其它 workspace crate（会产生环）；把需要 RAM/ROM 语义的东西塞进 leaf。

## 证据指针

- 预算与迁移依据：`crates/game-leaf/Cargo.toml` 注释（#374 / #373 候选 A）、`crates/game-leaf/src/lib.rs` 头注（B 路线第一刀）
- 缺口左移机制：`docs/ai-decompile-pipeline.md` §4（`unported!` fail-loud 桩）
- 命名空间不变性：`crates/legacy-core/src/lib.rs` 的 `pub use game_leaf::{gap, unported, rng, arith};`
- 门禁读数：`dependency-direction`、`core-shape`、`rust-tests`

## 变更纪律

1. 新叶子模块必须同时给出「为什么不放在 `legacy-core`」的一句话判据。
2. 任何让 leaf 引入依赖的改动都是层违规，需要先改层准入账本并说明。
3. leaf 的原语若被核内多处使用，改签名时必须全仓同步（外部面经 `pub use`，编译期即爆）。
