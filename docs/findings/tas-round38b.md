# #491 WorldIterStage 接线：可执行否证与定界（2026-12-10）

## 0. 结论（先读）

按 #486 动作集把 `WorldIterStage` 接到 span 拍后，**四拍照常执行、但节拍晚/早一帧**，且
`morphball_traj_anchor` 的 f820 敌B x 由 43 变 44（卡面第 2 条禁止）⇒ **接线版不成立**，
已整体回滚（`crates/` 零改动，HEAD 基线 f467 `$0405` 5B 复现）。根因不是阶段机，而是
**声明门队列的那一拍已经跑完整迭代（f481/f482 相位）**，span 拍只能补后续拍；要让
f482=完整、f483=前缀、f484=空、f485=后缀，需要把「完整迭代」本身推迟一帧——那是
boot/迭代相位问题（#488 缩卡时移入 #491 的第 2 条），会同时移动 f820 金值。

## 1. 实现（已回滚）

- `crates/game-core/src/frame/engine.rs`：`FrameEngine` 加 `world_iter_stage: WorldIterStageState`；
  `in_span` 分支在递减 `iter_span_left` 后，若 `mem.main_routine()==3` 则
  `begin_prefix()`（Idle 时）→ `step(&mut mem)`，即 span 拍逐拍跑 Prefix→Empty→Suffix。
- 守卫：只在 `MainRoutine==3` 的跨帧迭代里驱动（不加守卫时 boot 期 f28 `$0415` 6B 立刻回归，
  已实测）。
- 未改 `world/update.rs`（#488 已落地的类型/单测原样）。

## 2. 读数（2400 帧，`replay --inputlog … --emu fceux --start 28`）

| 项 | 基线 HEAD | 接线版 |
|---|---|---|
| 首分歧 | f467 `$0405` 5B（emu0/rust0x40） | f467 `$0405` 5B（同） |
| 比较/分歧 | 2355 / 1917 | 2355 / 1914 |
| `--trace rom` f482 | 1/6/6/2 | 1/6/6/2 |
| f483 | 0/0/0/0 | 0/0/0/0 |
| f484 | 0/0/0/0 | 1/6/6/2 |
| f485 | 0/0/0/0 | 1/6/6/2 |
| morphball f820 敌B | [43,200,26] | **[44,200,26]** |

（rom 数字依次为 f345/f351/f3aa/f37f。）

## 3. 定界

- 接线后 span 拍确实跑了世界段（f484/f485 出现 1/6/6/2），但 ROM 期望 f483 前缀、f484 空、
  f485 后缀；Rust 的前缀落在 f484 而不是 f483，且 f485 又跑了一次前缀/后缀段。
- 原因是**门队列声明拍**（f481 或 f482 的完整迭代）已经消耗了「完整拍」；span 拍数量
  比 ROM 多 1，起始相位差 1。只改 span 拍内部分段无法同时对齐 f482–f485 与 f820。
- 用 `git diff` 记录的最小补丁已回滚；复现命令：
  `apply 本文件 §1 的两处改动 → cargo build -p game-shell-pc → cargo test -p game-oracle --test morphball_traj_anchor`。

## 4. 请求裁定

要满足卡面第 2/3 条，需要把「声明门队列的那一拍」从完整迭代改成「完整拍顺延一帧」，
这属于 #488b 卡面明确移出的 boot/迭代相位，且会移动 f820 金值（43→44）。请 PMO 二选一：

- 甲：开「迭代相位顺延一帧」实现卡（写面含 `frame/boot.rs` 或迭代计数的单一自增点），
  本卡按「阶段机已接、相位不在本卡」收口；
- 乙：授权移动 `morphball_traj_anchor` f820 金值（旧 43→新 44）并逐条记录理由，再在本卡内
  继续调相位。

## 5. 边界

- 本卡实际提交内容只有本文件；`crates/` 零改动，默认口径与 HEAD 完全一致；
- 未按帧号特判、未加环境变量开关。
