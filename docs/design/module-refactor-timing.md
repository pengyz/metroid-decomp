# 模块与抽象优化时机：三层影子划分与分批判据

> **状态**：已与用户对齐（2026-12-15），进入对抗复核。
> **范围**：`crates/game-core` 的模块边界与抽象形态，不涉及存储布局（那是 NES 硬件真相）。
> **关联**：`docs/design/entity-owned-memory-plan.md`（批次 0–5 实体内存修复）。

## 1. 问题

当前抽象还带 6502 汇编结构的影子。要不要在本轮内存结构修复后再做模块优化？

**答案：分层做，不是「现在 vs 以后」的二选一。**

## 2. 「6502 影子」分三层，性质不同

| 层 | 现状 | 该不该动 | 理由 |
|---|---|---|---|
| **① 存储布局影子**<br>RAM 地址、字段偏移、bank 结构 | `$0400+i*16`、`$6AF4+i*16` | **不能动** | NES 硬件真相。批次 1 已隔离到 `from_nes`/`write_nes` 边界，这已经是最好的位置——上层只见 `Enemy.ram`/`Enemy.wram`，字节地址不出 `entity/enemy.rs` |
| **② 代码组织影子**<br>按 asm 例程切文件/命名函数 | `enemy/` 34 文件 14,295 行；函数名 `EnemyMove`/`EnemyFramework`/`EnemySlotCycle` | **可以动**，但收益要具体看 | 见 §3 |
| **③ 接口影子**<br>全局内存 + 槽号作参数 | `fn EnemyMove(mem: &mut Manager, slot: u8)` | **必须动** | 这正是批次 1–5 在做的：asm 例程搬进实体方法，`Enemy::move_x(&mut self, dx)` 取代 `EnemyMove(mem, slot)` |

用户说的「抽象优化」若指**第 ③ 层**——已在路线图里（批次 1–5 的内容）。
若指**第 ② 层**（模块边界）——是本文讨论的重点，见 §3。

## 3. 模块边界优化：为什么不能现在做

### 3.1 关键依赖：模块拆分的输入是稳定的实体接口

批次 1 刚建立 `Enemy{ram, wram}` 的**存储**边界，但**行为**方法还在 `enemy/motion.rs` 里，签名仍是 `EnemyMove(mem, slot)`。批次 2–5 要把这些例程搬进实体方法。

若现在拆模块：把 `motion.rs` 拆成 `motion/{gravity, collision, ...}`，下月批次 2 又把里面的逻辑搬进 `Enemy::move_x()`——**拆完又搬，白做一遍**。且 `Enemy` 的方法集（`move_x`/`take_damage`/`animate`…）要等迁移经验才知道怎么切，现在定会返工。

### 3.2 反向论点：债务会滚雪球

批次 1–5 可能要几周。期间：
- 新代码按旧边界加入
- `samus/physics.rs` 已 **2946 行**（`crates/game-core/src/samus/physics.rs:1`），逼近 3000 行上限
- `Manager`（`crates/game-core/src/state.rs:117`）仍挂 ~8 个 typed face + 寄存器 + 若干控制旗（`title_cursor`/`title_spin`/`deferred_screen_on`/`check_password_pending`/`title_no_return` 等）

### 3.3 对冲方案：每批完成后小规模清理，不要攒到最后

| 时点 | 做什么 | 理由 |
|---|---|---|
| **现在** | 命名/文档去影子化 | 零冲突、收益确定。例：`data06` 推广语义方法（已有）、`EnemyMove` → `move_enemy`（Rust 命名风格） |
| **批次 2（world）完成后** | 顺手理 `world/` 的模块边界 | world 域本身不大，趁热做 |
| **批次 3（samus）完成后** | `samus/physics.rs` 必须拆 | 2946 行已逼近上限，不拆新代码加不进去 |
| **全部批次完成后** | 一次大的模块边界重切 | 输入是稳定的实体接口，纯结构操作，风险最低 |

## 4. 安全网（无论什么时候做，判据唯一）

模块重构**不改行为**，所以判据是：

1. `cargo test --workspace` 全绿（当前 1526 测）
2. `python3 gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1
3. L4 smoke 三案 4·0 / 6·0 / 6·0
4. trace-diff 不回退

**重构后 L4 变了 = 重构引入了 bug。**

注意：arch-coupling / no-raw-addr / nes-map 这类按**文件指纹**的门禁会大量变化，那是噪声不是信号——需要重基线，不能当作重构失败的证据。

## 5. 已确认的事实（可复核）

| 项 | 值 | 来源 |
|---|---|---|
| `enemy/` 模块 | 34 文件 / 14,295 行 | `ls crates/game-core/src/enemy/*.rs \| wc -l` + `wc -l` |
| `samus/physics.rs` | 2,946 行 | `wc -l crates/game-core/src/samus/physics.rs` |
| `Manager` 定义 | `crates/game-core/src/state.rs:117` | `grep -n "pub struct Manager"` |
| 批次 1 状态 | `a702ae47` 已提交，实体自持内存 | `git log --oneline -1` |

## 6. 遗留假设（待复核确认）

1. 「`Enemy` 方法集要等迁移经验」——这是基于批次 1 的观察推断，未在批次 2–5 中验证。若批次 2 的迁移经验显示方法集可提前确定，第 ③ 层的接口设计可提前。
2. 「`samus/physics.rs` 2946 行是上限压力」——3000 行上限是 `gates/cli.py core-shape` 的当前值，非物理限制。
3. 「命名去影子化零冲突」——假设 `data/naming/` 台账更新不触发 `gates/cli.py check` 的 evidence 字段要求。若触发，命名改动需单独提交并附 Evidence。
