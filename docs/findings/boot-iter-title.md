# title 等待点接线（#341）：NmiYield 从未被发出，接线无效果；根在 phase 0x22 的等待环未建模

> 任务：#341　日期：2026-12-03　证据：A=实测　B=归因
> 写面：`crates/legacy-core/src/title/`、`crates/legacy-core/src/frame/` + 本文件 + `analysis/verify/341/`

## 1. 复现（基线，clean HEAD）

首 GameEngine 处 `$2D`=195（奇，Rust）vs FCEUX 184（偶），f468 首残 8B。
沿用 #339 读数与 `analysis/verify/339/{base2400,r2400,cmp.json}`。

## 2. 实现尝试与结果（A）

按卡面在 `crates/legacy-core/src/title/bridge.rs` 的 `main_title_routine` 里接等待点：

1. 先按字面：`step.shell.contains(NmiYield) || step.next_cursor 为中间态` ⇒ 置 `title_no_return`。
2. 因 1 无效果，又试：`MAIN_ROUTINE==8` 时置 `title_no_return`。

两次 600 帧实跑（`python3 tools/tas_replay_diff.py replay --frames 600 --start 28 --emu fceux
--allow-rust-missing`，`/tmp/r341a`、`/tmp/r341b`）：**首 GE `$2D` 仍 195、f468 仍 8B**。
代码已全部 `git checkout` 回滚，`crates/` 零改动。

## 3. 为什么接线无效果（A 级探针 + 代码事实）

在 `frame/tick.rs` 的自增分支临时打印（已回滚），480 帧内每次 `$2D` 自增的现场：

```
INC fc=3  cursor=0 phase=3  gates=0 no_ret=false mr=0
INC fc=5  cursor=0 phase=22 gates=0 no_ret=false mr=0
... (f5–f30 每帧一条)
INC fc=11 cursor=0 phase=22 gates=7 no_ret=false mr=2
INC fc=12 cursor=0 phase=22 gates=0 no_ret=false mr=8
...
```

- 自增发生时 `title_cursor=0`、`title_cursor_phase=0x22`、`MAIN_ROUTINE=0`；
  即 **title 主循环每帧被当成一次完整迭代**，`main_title_routine` 的 `step.next_cursor` 恒 0，
  `ShellCall::NmiYield` 在 `title/mod.rs` 只有枚举声明、**没有任何脚本步携带它**。
- 于是卡面设想的「等待点 = NmiYield」在本移植里**不存在可接的线**；`dispatch_title` 的
  等待语义没有被建模，相位 0x22（MainTitleRoutine 体）本身就是一个内部循环。
- ROM 侧对照：FCEUX 首个 MainLoop 在 f14、GoMain 在 f14/18/23/30（#321/#338 表），
  Rust 在 f5–f30 每帧一次 ⇒ 多出的 11 次正是「title 主循环内部等待被拆成 11 次返回」。

## 3b. 第三轮：相位 0x16/0x1B 等待环实测（A）

按「同相位重复=等待」在 `main_title_routine` 置 `title_no_return`：

| 变体 | 首 GE `$2D`（Rust） |
|---|---:|
| 基线 | 195 |
| 只冻 0x16 相位重复 | 189 |
| 冻任意同相位重复（除 0x00/0x01） | 188 |
| 冻 MR==0 全部 title 相位（除 0x00/0x01） | 188（与上一行相同 ⇒ 剩余 +4 不在 title） |

结论（A）：title 内可冻结的等待拍约 7 帧（195→188），但目标 184 还差 **4**，这 4 次自增发生在
`MoreInit`/`SamusInit`/首 GE 前的 MR≠0 拍（Rust f27–f30 每帧仍 inc，而 FCEUX 在 f23/f30 只 1–2 次）。
**没有 ROM 逐拍等待表就无法再往下切**（再切就是帧号特判，卡面禁止）。

## 4. 结论与下一次方向

- 本卡实现路径（接 NmiYield）**不可达**：源数据里没有这个等待点。
- 真正的修法（B 级建议）：按 `map-v2 §2` 给 title 相位 0x22 建模「内部等待环」——
  即该相位在一次迭代内消耗 N 拍（`WaitNMIPass`），只在环退出的那一拍让 `main_loop_iter`
  走到 inc；等价于在该相位期间按 ROM 的 `$FF` 哨兵/循环计数预算 `iter_gates`，
  而不是靠 shell 的 NmiYield 标志。
- 需要新的规格卡（#338 规格 §4.2 的 NmiYield 前提需更正）后再实现；本卡按否证交。

## 5. 产物

- `/tmp/r341a`、`/tmp/r341b`（600 帧，未入库）；探针打印见本文 §3。
- 基线证据：`analysis/verify/339/base2400`。
