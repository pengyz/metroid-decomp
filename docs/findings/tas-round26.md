# FC 逐帧序列对齐：#458 定界（boot 前导被 tick 模型吃掉）

日期：2026-12-09　HEAD：`00e3d81d`（#456 后）+ 本卡文档
基准：`tools/parity.py tas --frames 2400 --start 28`（FCEUX-wine）；本文件全部读数可复算（§5）。

## §1 目标（#456 交付，直接沿用）

- FCEUX `memory.registerexec(0xC0C5)` 2400 帧累加：**f467=441、f2400=2350**（`analysis/verify/456/fceux-exec.tsv`）。
- Rust 单点探针（`tick_frame_with` 首尾 `frame_count` 差）：**f467=453、f2400=2375**；逐帧差 = 多 30 / 少 6。

## §2 本轮两次实验（独立 worktree，已删除；crates 零改动）

### A. 首迭代前空转 12 拍（只挡 AwaitNmi 分支的首个 `main_loop_iter`）

- 实现：`boot_prelude_left=12`，AwaitNmi 首迭代前递减，其余照跑。
- 读数：**f467=452、f2400=2374**（几乎不变）。
- 解释：boot 期大多数 tick 并不在 AwaitNmi 分支，gate 只挡了 1 拍。

### B. 前 12 拍整拍不进 MainLoop（挡 PostSpin/MainLoop 分支）

- 读数：**f467=451、f2400=2384**（f467 只 −2，f2400 反而 +9）。
- 解释：Rust 的 1 tick ≠ ROM 1 帧；boot 的 NMI 等待被内联进 tick1（`frame/engine.rs:228-236`），
  在 tick 粒度上空转会把后续 lag/span 相位一起推移，净效果是「总量略减、逐帧序列更乱」。
- 金值：本轮未跑金值锚（实验读数已足以说明不可达；未提交任何 crates 改动）。

## §3 结构结论（A 级）

- 30 拍多计里 boot 只占 12（f2/5/6/8/12–19/27），另外 18 拍成对出现在 lag/span 窗（945/946、1134/1135…），
  与「少 6 拍」（947/948、1579/1580、1755/1756）配对 ⇒ 不是单一 boot 计数问题。
- boot 的 12 拍无法在「tick 粒度空转」里消掉：FCEUX 的 boot 是**多帧 NMI 链**（MoreInit/SamusInit 在 df23/df30），
  而 Rust 把整条 boot 折叠进 tick1。要逐帧对齐，必须把 boot 拆成按 NMI 帧推进的状态机
  （`frame/boot.rs` + `world/room_load.rs` 一起改），属架构级改动，不是加一个前导计数器能完成。

## §4 建议（按优先级）

1. 新卡「boot 多帧状态机」：把 `boot_pre_spin/boot_post_spin` 的 `iter_wait` 与 AreYouReady/MoreInit 的
   真实 NMI 帧链按 FCEUX 逐帧序列建模；判据直接用 `fceux-exec.tsv` 逐帧差分，而不是总量。
2. 在 1 完成前，`f467 $0405` 5B 与 C0C5exec +12 保留为**已知偏差**并在台账登记，不用容差吞。
3. lag/span 窗的 18+6 配对差另立一张卡（槽相位），与 boot 解耦。

## §5 复算命令

```bash
# 目标（需 FCEUX-wine；见 #456 thread）
python3 tools/fceux_oracle.py run --movie movies/lordtom-metroid-100p.fm2 --frames 2400 --out /tmp/f456
# 现状
python3 tools/parity.py tas --frames 2400 --start 28 --json-out /tmp/p458.json
```
