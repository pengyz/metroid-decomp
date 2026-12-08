# TAS 第 25 轮：#456 FC 逐帧序列对齐（实测目标 + 否证）

日期：2026-12-09　HEAD：`12215044`（本卡工作树 `crates/` 零改动）
承接：`docs/findings/tas-round24.md`（#453）、`docs/spec/fc-total-accounting.md`（#451）

## §0 结论

**未达**：f467 `$0405` 5B 未归零；但本轮拿到了此前缺失的**可复算目标**——FCEUX 2400 帧逐帧
`C0C5` 执行计数（`analysis/verify/456/fceux-exec.tsv`）与 Rust 同 sched 的逐帧增量
（`/tmp/rust456.tsv`，插桩方法见 §2）。差分结果：**Rust 多 30 拍、少 6 拍**（逐帧，不是总数）。

## §1 改前基线（HEAD）

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --out /tmp/r456 --allow-rust-missing
```
首分歧 `{frame:467, field:"$0405", offset:5, emu:0, rust:64, diff_bytes:5}`，compared 2362。
`C0C5exec`：**FCEUX 441 / Rust 453（f1–467）**；2400 帧累计 **FCEUX 2350 / Rust 2375**。

## §2 逐帧目标与口径

- FCEUX：`memory.registerexec(0xC0C5)` 每帧写 `frame \t cumulative` 到 `Z:\tmp\fc456.tsv`（2400 行）。
- Rust：干净 worktree `/tmp/w456`（HEAD `12215044`），仅在 `Engine::tick_frame_with` 首尾包一处
  探针（4 个自增点都落到「本帧 `frame_count` 差」），`rust_screenshot --schedule /tmp/r453/scenario-rust.sched`
  跑 2400 帧，输出 `frame \t delta`。插桩副本不是交付物；仓库无诊断开关。
- 差分口径：第 f 帧的 FCEUX 增量= `cum[f+1]-cum[f]`，Rust= `delta[f]`，逐帧比。

## §3 差分结果（offset 0）

- 多计 30 拍（Rust 1 / FCEUX 0）：`2,5,6,8,12,13,14,15,18,19,27,945,946,1134,1135,1306,1307,1569,1570,1571,1856,1900,1901,2133,2135,2162,2163,2343,2344,2345`
- 少计 6 拍（Rust 0 / FCEUX 1）：`947,948,1579,1580,1755,1756`
- boot 段（f1–30）：多计 `f2,5,6,8,12–19,27`，探针显示这些拍 `MainRoutine=0`、`title_cursor=0`
  （boot 前导），而 FCEUX **首个 `C0BC` 在 df13**——Rust 从 f1 起就进入 MainLoop，本条是结构差，
  不是单点抑制能修的（与 #453 §4 一致）。
- 后段多计集中在 f945/946、f1134/1135、f1306/1307、f1569–1571、f2133–2163、f2343–2345，
  形态是「成对多计、随后少计」，属 span/lag 窗的收口相位（f947/948 等少计与之互补）。

## §4 本轮实验（已回滚）

在 worktree 把 `tick.rs` 尾自增的延迟条件从「title 链且声明门」放宽为「任何声明门」：
`C0C5exec` f467 **452/441**（只少 1），多计集合仍在（f2,5,6,8,12–15,19,26…），少计增到 12。
⇒ 只改 span 收口不动 boot 前导，**不能把序列对齐**；与 #453 的三变体结论一致。

## §5 缺口与可执行下一步

1. 要消 boot 段多计，必须在 `frame/boot.rs` + `world/room_load.rs` 建模「上电前导迭代」
   （哪些拍整拍不进入 MainLoop），本卡写面 `frame/` 只够改 span 收口；建议拆一张
   「boot 前导迭代边界」实现卡，判据直接用 `analysis/verify/456/fceux-exec.tsv` 的逐帧序列。
2. f467 `$0405` 5B 在序列对齐前不应被容差/白名单吞掉；金值（card_e/h3）本轮**未改**，
   按 #451 §4.2 需 PMO 书面批准与 A 级 artifact 后才可重录。
3. 后段 30/6 差属 lag/span 收口相位，可与 boot 卡并行或另开。

## §6 证据

- `analysis/verify/456/fceux-exec.tsv`（FCEUX 2400 帧累计，Lua 脚本见 §2）
- `/tmp/rust456.tsv`（Rust 2400 帧增量，插桩 worktree 已删除可复建）
- §1 命令输出（`/tmp/r456/report.json`）
