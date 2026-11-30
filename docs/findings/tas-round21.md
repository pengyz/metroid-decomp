# span 帧补世界更新：#242 规格实现与伪证收尾（#243）

日期：2026-11-30。任务：`tsk_01M8NSP9JRHE9AVKHEW9GN`（#243）。
规格：`docs/spec/f482-span-fix-plan.md`（#242，已落库）。
结论：**按规格实现后 P1/P3/P4 全被伪证**（首分歧从 f1904 前移到 f484 12B、600 帧从 0 变 117 帧差）；按规格 §5「任一否证成立即回滚」已把 `crates/` 全部回滚，本文只记录证据与根因。**未提交任何代码改动。**

## 1. 实现（—已回滚）

按规格 §3.2：

- `crates/game-core/src/frame/tick.rs` 新增 `pub fn world_update_only(mem)` → `crate::world::update::update_world(mem)`（只跑 `UpdateWorld`07:CB29 及其子件，不跑 RandomNumbers/CheckBankSwitch/UpdateTimer/GoMainRoutine/FrameCount/NMI）。
- `crates/game-core/src/frame/engine.rs` span 分支（原 232-235 行）改为：`if is_gameplay { world_update_only } ; iter_span_left -= 1`；`is_gameplay = $001D==0 && $001E==3 && frame_index>21`（规格 §3.1）。

红测（engine tests）：`gameplay_span_tick_runs_world_update`
- 改前（去掉 `world_update_only` 调用）：`panicked at ...engine.rs: 游戏内 span 帧应执行一次 UpdateAllEnemies（07:F345）；实测 f345=0` → **红**。
- 改后：`test frame::engine::tests::gameplay_span_tick_runs_world_update ... ok` → **绿**。

## 2. 观测：计数对、页面错

`--trace rom` 2400 帧（同一脚本、与 #242 同源）：

| 帧 | f345 | f351 | f3aa | f37f |
|---|---|---|---|---|
| f480（改后） | 1 | 6 | 6 | 2 |
| f481（改后） | 1 | 6 | 6 | 2 |
| **f482（改后）** | **1** | **6** | **6** | **2** |
| **f483（改后）** | **1** | **6** | **6** | **2** |
| f484（改后） | 1 | 6 | 6 | 2 |

改前 f482/f483 全 0（`/tmp/p243/rom.jsonl`，上一轮基线）。⇒ **P2 通过**（计数与 emu f482/f483 的 `1/6/6/2` 一致）。

但标准双腿随即变差：

| 跑 | 比较帧 | 首分歧 |
|---|---|---|
| 改前（HEAD） | 584 | **无（0/584 差）**（`/tmp/r243base`） |
| 改后 600 帧 | 584 | **f484 `$0405` offset5 emu0/rust64，12B，分歧 117/584**（`/tmp/r243b`） |
| 改后 2400 帧 | 2368 | f484 `$0405` 12B，分歧 1757/2368（`/tmp/r243a`） |

⇒ **P1 否**（首分歧不是 f1904、而是前移到 f484）、**P3 否**（f484 页面 12B）、**P4 否**（600 帧不再 0）。

## 3. 根因（B 级，代码+实测）

`$0405` 是槽0 `data05` 的 bit6，写源 `crates/game-core/src/enemy/slot_cycle.rs:144-176`：

```rust
let parity = ((x >> 4) ^ mem.read_ram(crate::ram_map::FRAME_COUNT)) & 1;
let nd = (d & 0xBF) | (parity << 6);
```

bit6 是 **FrameCount 奇偶**的 30fps 动画标。emu 在 f482/f483 也跑 `F3AA`（计数 6），但槽位 bit6 与 f481 同相（f481/f482/f483 页面逐字节 0 差）⇒ emu 在这两帧读到的 FC **未变**；而 Rust 的 FC 在 f481 迭代尾已 `+1`（`crates/game-core/src/frame/tick.rs:330-343` 的 `else if ... write_ram(FRAME_COUNT, +1)`），于是补跑世界更新时 bit6 提前一帧翻转，f484 页面错 12B。

这暴露的是「迭代声明门队列后 FC 何时增」的时序，不是「补不补世界更新」：补更新本身（计数 6/6）是对的，错在 span 帧读到的 FC 相位。

### 3.1 附带实验（已回滚）：把 FC 增量推迟到 span 尾

改 `tick.rs` 的 FC 分支为「任何门队列非空 ⇒ `iter_span_fc=true`（推迟到 `settle_iteration` 增）」，期望 f482/f483 读到未增 FC、f484 读到 +1：

- 600 帧实测：首分歧 **f467 `$0405` 8B**（emu64/rust0），117→132 帧差 ⇒ 更差。
- 原因（推断，C 级）：不同 span 的迭代完成点与 FC 自增点在 emu 里并不统一（f466 窗口与 f482 窗口相反），「一律推迟」会打穿 f466 附近既有对齐。已 `git checkout` 回滚。

## 4. 决定

- 按规格 §5：**回滚**，不把「计数对了但页面更差」的改动留在树上；`git status` 确认 `crates/` 无改动。
- 规格需要重写的是「span 迭代的 FC 自增时点」：给出每个 span（至少 f466/482/672/1136/…）在 emu 侧 FC 与 `F3AA` 的逐帧相位，及是否按门队列长度分派。当前规格只说了「补哪些入口」。
- 我建议 #242 追加一节「FC 时点表」，或 PMO 裁定 #243 先按「计数证据 + 伪证结论」收口、实现另开卡。

## 5. 复跑命令

- 单测：`cargo test -p game-core --lib gameplay_span_tick_runs_world_update`（实现期）。
- 计数：`./target/debug/game-shell-pc --headless --script /tmp/p243.script --frames 2400 --trace rom --trace-out <out.jsonl>`（实现期输出 /tmp/p243/rom-fix.jsonl；改前 /tmp/p243/rom.jsonl）。
- 双腿：`tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --allow-rust-missing`，`--frames` 取 600 / 2400、`--out` 取 /tmp/r243base（回滚后基线 0/584）、/tmp/r243b、/tmp/r243a。
