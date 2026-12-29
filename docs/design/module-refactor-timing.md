# 模块与抽象优化时机方案

> 【2026-12-16 更正】本文针对旧 `legacy-core` 的模块重切，架构路线已由 [modern-rewrite-charter.md](modern-rewrite-charter.md) 接替，本文冻结为历史记录。
> **状态**：v2（2026-12-15 按 agent-13 对抗复核 B1–B10 重写）。
> **前置**：`docs/design/entity-owned-memory-plan.md`（实体自持内存迁移方案，v3.1）。
> **纪律**：AGENTS.md §1「逻辑一致性 > 代码优雅」、§9「小步提交」。

## 0. 摘要

**不建议现在做一次性大重构。** 原因：

1. 实体自持内存迁移（批次 1–5）**尚未完成**——批次 1 只建立了 `Enemy`/`Enemies` 类型骨架与 `from_nes/write_nes` roundtrip，**运行态仍是 `NesStorage` + `Enemy<'a>` 视图**（`crates/legacy-core/src/enemy/state.rs:413`），`grep -rn "entity::" crates/legacy-core/src` 结果为空。
2. 模块拆分的输入是**稳定的实体接口**，而接口还在变：批次 1 阶段 B 要把敌域逻辑搬进 `Enemy` 方法，批次 2–5 要搬 world/title/samus/frame。
3. 一次性重切违反 AGENTS §9「一个 commit 一个逻辑变更」，且会让 L4 失败无法定位。

**建议分三阶段**：
- **现在可做**：docs/comments/注释清理 + naming ledger 证据整理（低风险、需 Evidence/Confidence）。
- **批次 1–5 期间**：每批完成后做小规模清理，单独 commit + 独立复核。
- **批次 1–5 完成后**：模块边界重切（输入稳定、纯结构操作、需冻结窗口与独立复核）。

## 1. 「6502 影子」的三层划分

| 层 | 内容 | 处置 | 现状 |
|---|---|---|---|
| ① 存储布局影子 | RAM 地址、字段偏移、bank 结构 | **不能动**——NES 硬件真相，隔离到 `from_nes/write_nes` 边界 | **批次 1 未达成**：`entity/enemy.rs` 外部仍有 **308 处**字节地址（`world/room_draw.rs:635-636`、`samus/physics.rs:180-184`、`world/elevator.rs:423` 等） |
| ② 代码组织影子 | 按 asm 例程切文件/命名函数 | **按 asm 例程切**会被迁移返工；**按稳定职责拆**现在做是安全的 | `enemy/` 34 文件/14,295 行；`samus/physics.rs` 2,946 行 |
| ③ 接口影子 | `fn enemy_move(mem: &mut Manager, slot: u8)` 全局内存+槽号 | **必须动**——批次 1–5 正在做（asm 例程搬进实体方法） | `enemy/motion.rs:360 pub(crate) fn enemy_move(mem, x)`；`grep "mem\.enemy"` 1399 处 |

### 1.1 层① 的精确表述

**目标**（非现状）：NES 字节地址只在 `from_nes/write_nes` 边界出现。当前外部仍有 308 处字节地址，这些是批次 1 阶段 B 到批次 5 的迁移目标，不是已达成状态。

### 1.2 层② 的可操作判据

只有**同时满足**以下条件才拆：
1. 文件超过 `core-shape` 阈值（3,000 行/文件、16,000 行/模块）**或**职责确实混杂；
2. 拆分边界按**稳定职责**（渲染 pass、测试场景、数据表）而不是按 asm 例程；
3. 不产生跨文件 `pub(crate)` 泄漏；
4. `core-shape` module SCC 不增加（当前 13 模块成环，SCC=1，WARN）；
5. diff/trace 门禁不变；
6. 单个 commit 只做移动/改名、不改逻辑；
7. 独立 commit + 独立复核（AGENTS §5）。

### 1.3 层③ 的精确分界

**叶子单槽例程**（如 `enemy_move(mem, slot)` → `Enemy::move_x(&mut self, dx)`）可搬进实体方法。
**编排/跨槽例程**（如 `EnemyFramework` 全槽编排、`UpdateAllEnemies`（`world/update.rs:375`）、`UpdateSamusProjectiles`、`Frame`/`NMI` 帧相位例程）**必须留在实体数组层**（`Enemies::step_slot` 等），不能搬进单个 `Enemy` 方法——会破坏槽序和跨槽语义。

## 2. 时机判据

### 2.1 批次号与状态（修正）

| 批次 | 域 | 状态 | 迁移目标 |
|---|---|---|---|
| 批次 0 | entity 骨架 | ✅ 完成 | `entity/mod.rs` 11 实体类型骨架 + 350 B 归属表 |
| 批次 1 | 敌域 | 🔄 阶段 A 完成（类型骨架 + roundtrip）；阶段 B 未开始（逻辑迁移） | `Enemy`/`Enemies` 方法 |
| 批次 2 | world | ⬜ 未开始 | `World`/`Elevator`/`Hud` |
| 批次 3 | title/sound | ⬜ 未开始 | `Title`/`ApuLog` |
| 批次 4 | samus | ⬜ 未开始 | `Samus` |
| 批次 5 | frame/render | ⬜ 未开始 | `FrameState`/`Oam` |

> **修正**：v1 写的「批次 2–5 要把 asm 例程搬进实体方法」是错的——敌域逻辑迁移是**批次 1 阶段 B**，不是批次 2。v1 写的「批次 3（samus）」也是错的——samus 是**批次 4**。

### 2.2 为什么不建议现在做一次性大重构

1. **接口未定**：批次 1 阶段 B 要把 `enemy_move(mem, slot)` 改成 `Enemy::move_x(&mut self, dx)`；批次 2–5 同理。现在拆 `enemy/motion.rs` 成 `motion/{gravity,collision,...}`，下月批次 1 阶段 B 又把逻辑搬进 `Enemy::move_x()`——拆完又搬，白做一遍。
2. **违反 AGENTS §9**：一次性重切 = 一个 commit 改几十个文件、无单一逻辑变更；L4 失败无法定位到哪个改动。
3. **「稳定实体接口」≠「模块边界已稳定」**：`pub(crate)` 路径、mod 树、arch-coupling、naming ledger、routine inventory 都会变。

### 2.3 为什么不建议「什么都不做」

**AGENTS §1「逻辑一致性 > 代码优雅」** 允许不做大重构，但**不能不做**：
- `samus/physics.rs` 2,946/3,000 行、`samus/handler.rs` 2,668 行、`world/room_draw.rs` 2,521 行已逼近上限——新代码加不进去。
- `enemy/` 34 文件/14,295 行是最大模块，`core-shape` module SCC=1（13 模块成环）需要降低。
- `grep "mem\.enemy"` 1399 处说明全局内存视图仍在用，实体迁移不能停。

### 2.4 成本收益比较

| 选项 | 成本 | 收益 | 风险 |
|---|---|---|---|
| A. 什么都不做 | 0 | 0 | 债务滚雪球；新代码按旧边界加；3000 行上限被顶破 |
| B. 只做 docs/comments 清理 | 低 | 文档准确、注释去影子化 | 零 |
| C. 只做命名/注释 | 低 | `data06` 语义方法推广、注释去 `EnemyMove` | 低（`data/naming/` 在 SENSITIVE_PREFIXES，需 Evidence/Confidence） |
| D. 每批后增量小拆 | 中 | 债务不滚雪球；每批输入稳定 | 低（单独 commit + 独立复核） |
| E. 一次性大重构 | 高 | 一次性去影子化 | **高**：违反 AGENTS §9；L4 失败无法定位；拆完又搬 |

**建议**：**B + C（现在）+ D（批次 1–5 期间）+ 批次 1–5 完成后按需 E**。

## 3. 分阶段执行

### 3.1 现在可做（docs/comments/注释清理 + naming ledger 证据整理）

| 项 | 动作 | 落点 | 风险 |
|---|---|---|---|
| 注释去 `EnemyMove` | 改注释为 `enemy_move` | `enemy/motion.rs:360` 注释 | 零 |
| 注释去 asm 例程名 | 改注释为 Rust 函数名 | 各文件 | 零 |
| `data06` 语义方法推广 | 已有 `data06()/set_data06`（`enemy/state.rs:365-373`），推广到调用点 | `enemy/` | 低 |
| naming ledger 证据整理 | 补 Evidence/Confidence 字段 | `data/naming/ledger.jsonl` | 中（SENSITIVE_PREFIXES） |

> **修正**：v1 写的「`EnemyMove → move_enemy`」没有代码落点——Rust 里没有 `fn EnemyMove`，实际函数是 `enemy/motion.rs:360 pub(crate) fn enemy_move(mem, x)`。`data06` 语义方法也已存在（`enemy/state.rs:365-373`），不是待办。

### 3.2 批次 1–5 期间：每批完成后小规模清理

| 批次 | 完成后可做 | 理由 |
|---|---|---|
| 批次 1 阶段 B（敌域逻辑迁移） | `enemy/` 模块边界按稳定职责重切（数据表/编排/叶子例程） | 输入稳定（`Enemy` 方法集已定） |
| 批次 2（world） | `world/room_draw.rs` 按渲染 pass 拆（背景/前景/敌/门） | world 是最大域（8,030 行/17 文件、raw-surface 271/531=51%），`room_draw.rs` 2,521 行已逼近上限 |
| 批次 3（title/sound） | `title/mod.rs`（2,016 行）拆 | 输入稳定 |
| 批次 4 开始前（samus） | `samus/physics.rs`（2,946 行）、`samus/handler.rs`（2,668 行）拆 | 已逼近上限；批次 4 还要把 samus 逻辑搬进 entity 方法，拆完再做会直接破 3,000 |
| 批次 5（frame/render） | `frame/memory.rs`（2,008 行）拆 | 输入稳定 |

> **修正**：v1 写的「world 域本身不大，趁热做」是假的——world 是最大域（8,030 行/17 文件、raw-surface 271/531=51%、`room_draw.rs` 2,521 行）。v1 写的「批次 3（samus）」是错的——samus 是批次 4。

### 3.3 批次 1–5 完成后：模块边界重切

- **输入**：实体接口已稳定（`Enemy`/`Enemies`/`World`/`Samus` 等方法集已定）。
- **操作**：纯结构操作（移动/改名），不改逻辑。
- **判据**：见 §1.2 七条。
- **提交**：单个 commit 只做移动/改名；独立 commit + 独立复核。

> **修正**：v1 写的「一次大的模块边界重切」违反 AGENTS §9。改为「每批后增量小拆，单独 commit，纯移动/改名」。

## 4. 安全网

### 4.1 阻断门（PASS/FAIL）

| 门禁 | 命令 | 判据 |
|---|---|---|
| workspace 测试 | `cargo test --workspace` | 1526 全绿 |
| 门禁总闸 | `python3 gates/cli.py check` | PASS=25 FAIL=0 SKIP=3 TOLERATED=1 |
| 独立对抗复核 | 非实施方 verifier 以证伪立场独立重导证据 | verdict=pass |

### 4.2 check 内 PASS 门（在 `python3 gates/cli.py check` 中执行）

| 门禁 | 判据 |
|---|---|
| routine-inventory | code 1135 / unported 588；unported 不增 |
| completeness-ratchet | 57；不降 |
| coverage-ratchet | 3；不降 |
| naming-ledger | 738 条；不降 |

> **修正**：v1 把这四项列为 report-only，但它们是 `gates/cli.py check` 内的 PASS 门，不是 report-only WARN。`python3 gates/cli.py report-only --gate routine-inventory` 会报 `invalid choice`。

### 4.3 report-only 门（WARN，不阻断）

| 门禁 | 命令 | 当前值 | 判据 |
|---|---|---|---|
| core-shape | `python3 gates/cli.py report-only --gate core-shape` | max_file=samus/physics.rs:2946/3000；max_module=enemy:14295/16000；module_scc=1 (WARN) | 不超阈值；SCC 不增 |
| semantic-purity | `python3 gates/cli.py report-only --gate semantic-purity` | 65 文件/654 hits | 不新增 RED |

> **修正**：v1 写的「3000 行上限是 `gates/cli.py core-shape` 的当前值」命令错——正确命令是 `python3 gates/cli.py report-only --gate core-shape`；core-shape 是 report-only（WARN 不阻断）。

### 4.4 行为等价判据

| 判据 | 命令 | 说明 |
|---|---|---|
| ram_hex_diff | `python3 tools/ram_hex_diff.py <基准.ram.hex> <对照.ram.hex>` | 逐字节 ram.hex 比对（需两个 ram.hex 路径） |
| GameState 边界恒等 | `to_nes(from_nes(x)) == x` | 实体装载/投影边界；**待批次 1 补测试**（当前无实体测试） |
| entity_ownership | `python3 tools/entity_ownership.py --check` | 350 B 归属表对账 |
| trace-diff | `python3 gates/cli.py trace` | **不新增 TOLERATED 之外的失败**（当前 1 个 TOLERATED：`samus-move3`） |
| L4 smoke | **待补**（需 case 名/场景文件/基线来源） | `python3 tools/l4_diff_run.py run <case-name>` 需要 case 名；当前 `gates/cli.py status` 里 `l4` 是 SKIP |

> **修正**：v1 写的「L4 smoke 三案 4·0 / 6·0 / 6·0」不可复现——`gates/cli.py` 的 GATES 列表里没有 L4 smoke 条目；`python3 gates/cli.py status` 里 `l4` 是 SKIP；`grep "4·0\|6·0"` 只命中本文档。需要补命令/场景文件/基线来源，或删除该判据。

### 4.5 重基线流程

- **arch-coupling**：文件 + 归一化指纹（`gates/cli.py:2084-2106`）。
- **no-raw-addr**：文件 + 计数（`data/status/no_raw_addr.json` 的 `total`/`files`）。
- **nes-map**：地址段（span）级（`entity-owned-memory-plan.md` §3.3 item 6）。
- **raw-surface**：文件 + 计数（`data/status/raw_surface.json`）。

**重基线规则**（`entity-owned-memory-plan.md` §3.3 item 6）：
1. `nes-map` 只更新 span 归属，`bankvars` 不变；
2. `raw-surface`/`no-raw-addr`/`arch-coupling` 用 `--write` 刷新 JSON；
3. **EXEMPT 变更 = 单独 gate commit + Evidence/Confidence + 理由 + 基线影响**；
4. **no-raw-addr 也可用 `--write` 下调账本**（当前 384/388 与账本 388 的差要说明）；
5. **单独 commit + 基线影响说明**；
6. 棘轮只降不升。

**⚠️ 盲区**：`gates/cli.py:2086-2089` 的 `ARCH_COUPLING_DIRS` 缺 `entity/`——把代码搬进 `entity/` 后，arch-coupling 扫描看不到它。**批次 2 前必须补 `entity/` 到扫描目录，否则 world 迁移期间 arch-coupling 不覆盖 entity/**。

## 5. 遗留假设

1. **Enemy 方法集**：实体计划 §2.2 已给出 `Enemy::move_x(&mut self, dx)` 和 `Enemies::step_slot` 的形态；`enemy/motion.rs:360` 的 `enemy_move(mem, x)` 已存在；`entity/enemy.rs` 只有 `from_nes/write_nes`；运行态 1399 处 `mem.enemy` 说明 `Enemy<'a>` 视图还在用。方法集不是「完全未知」，只是未固化。
2. **core-shape 上限压力**：`python3 gates/cli.py report-only --gate core-shape` 输出 `max_file=samus/physics.rs:2946/3000`、`max_module=enemy:14295/16000`、`module_scc=1 (WARN)`。还有 `samus/handler.rs` 2,668、`world/room_draw.rs` 2,521、`sound/mod.rs` 2,253、`title/mod.rs` 2,016、`frame/memory.rs` 2,008 都在逼近 3000。
3. **naming ledger 证据要求**：`gates/cli.py:3977` `SENSITIVE_PREFIXES = ("data/naming/", "data/status/", "reference/", "rom/")`；`touched_sensitive()` 对 `data/naming/` 和 `data/status/` 都要求 `Evidence`/`Confidence` 字段（`:3981-4006`）。改 ledger/基线必须单独 commit + Evidence + Confidence。
4. **并行改名冲突**：批次 1–5 期间做命名/文档清理，与实体迁移可能改同一文件/同一符号。需要冻结窗口、分支策略、谁先谁后、冲突如何裁决。

## 6. 并行改名的冻结窗口

| 阶段 | 冻结范围 | 可操作范围 | 冲突裁决 |
|---|---|---|---|
| 批次 1 阶段 B | `enemy/` 生产代码 | `docs/`、注释、naming ledger | 实体迁移优先 |
| 批次 2 | `world/` 生产代码 | `docs/`、注释、naming ledger | 实体迁移优先 |
| 批次 3 | `title/`、`sound/` 生产代码 | `docs/`、注释、naming ledger | 实体迁移优先 |
| 批次 4 | `samus/` 生产代码 | `docs/`、注释、naming ledger | 实体迁移优先 |
| 批次 5 | `frame/`、`render/` 生产代码 | `docs/`、注释、naming ledger | 实体迁移优先 |

**规则**：批次期间，实体迁移优先于命名/文档清理；两者改同一文件时，实体迁移先提交，命名/文档清理后提交。
