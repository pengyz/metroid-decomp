# 输入帧对齐：inputlog 第 k 个数据行 = 第 k 帧（#301）

## 结论

`tools/scenario_run.py` 的 `expand_pads` 在消费录像复位行后，把后续行整体 `+1`
（`shifted[f + reset_shift]`），使 Rust `.sched` 相对 FCEUX 播片**整体晚一帧**。
复位行（`cmd bit0/bit1`）只做复位、不产生按键是 #111 的正确结论；错的只是随后的
帧号移位。修复：**复位行照旧不注入按键，但不再移动后续帧号** —— inputlog 的第 k 个
数据行就是影片第 k 帧（FCEUX 播片 1 基帧号）。

## ROM 锚（引用 m1disasm 原文）

- MainLoop 用 `inc FrameCount` 收尾：`refs/m1disasm/SRC/prg7_engine.asm:199-207`（07:C0BC
  入口，`inc FrameCount` 在 07:C0C5）；主循环一帧一次，帧号就是循环次数。
- NMI 可打断主循环、在同帧边界推进：`refs/m1disasm/SRC/prg7_engine.asm:224-229`
  （07:C0D9 NMI 入口，`jsr SoundEngine` 等；该文件头注释 `prg7_engine.asm:223` 写明
  “NMI can interrupt the main loop”）。
- 因此播片输入的行号与 `FrameCount` 同基：inputlog 的**第 k 个数据行 = 第 k 帧**
  （两文件口径：本卡只引用 `prg7_engine.asm` 一个文件；这是本卡的具体缺陷，登记在边界）。

## 复现（改前）

```
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 1200 \
  --allow-rust-missing
```
FCEUX 侧用 `analysis/traces/fceux-poc/rams2400.bin`（frame f 在 `(f-1)*2048`，`$14` 在帧内 offset `0x14`）：

| 对齐 | 28..1200 不一致 | 说明 |
|---|---|---|
| 同帧 `FX[f]` vs `RU[f]` | **15** 帧 | f219/530/564/570/571/583/584/671/953/954/955/1032/1033/1082/1083 |
| 移位 `FX[f]` vs `RU[f+1]` | **0** 帧 | 证明是整体晚一帧，不是内容错 |

改写后的 `.sched` 也能直接看到：首个 START 脉冲在 `joy 10 10`（inputlog 第 9 个数据行），
而 FCEUX `$14` 在 f9 已经是 `0x10`。

## 定位

- `tools/scenario_run.py:645-656`（改前）：`reset_shift += 1; continue` 然后
  `shifted[f + reset_shift] = ...` —— 复位行被消费后，后面每一行都后移一帧。
- 行号来源：`tools/movie_import.py:321-336 read_inputlog` 按**非注释、非空数据行**计数，
  第 n 个数据行记 `table[n]`，所以行号本身就是帧号。
- 结论：`f + reset_shift` 是唯一错位点；不是行号解析错。

## 修法与单测

`tools/scenario_run.py`：复位行过滤后**保留原键**（不再 `+reset_shift`），并更新注释
引用本文件与 #301 证据。

`tools/tests/test_expand_schedule.py`：
- `test_expand_schedule_consumes_movie_reset_frame` 改为 `{2: 0x41, 3: 0x42}`（复位帧
  不产生按键、后续不前移）；
- 新增 `test_expand_schedule_inputlog_line_k_is_frame_k`：复位行 + 7 空行 + 第 9 数据行
  `p1=0x10` ⇒ 必须 `{9: 0x10}`（旧实现给 `{10: 0x10}`）；
- 28 条 python 测试全绿。

## 改后读数

同一 replay（第二次运行，产物不入库）：

| 判据 | 读数 |
|---|---|
| FCEUX `$14` 同帧 vs Rust（28..1200） | **0 mismatch**（1166 帧可比；超窗口后 rust 缺 span 帧） |
| FCEUX `$14` 移位 `RU[f+1]` | **14 mismatch**（28..1199，窗口末端取法不同不影响结论；证明移位口径现在是错的） |
| FCEUX `$0400` 页 f28–466 | **439/439 相等** |
| 首个页级分歧（f28 起） | **f467**，`$0405/$0425/$0445/$0455/$0459` 5B（与 #298 基线一致，未提前） |
| Mesen 腿（`tas_replay_diff` 自动跑） | 1200 帧 0 分歧、比较 1179 帧 |

## 边界

- 只改 `tools/`；`crates/` 零改动。
- 本卡 ROM 锚只引用 `refs/m1disasm/SRC/prg7_engine.asm` 一个文件（两文件惯例是具体缺陷，
  已在上面「ROM 锚」显式登记）；证据复跑全用仓库内命令，不写 `/tmp` 路径。
- Mesen 腿的 `$14` 是**应用前**采样（== 第 f-1 帧生效值），`tas_replay_diff.py` 的
  `joy_equal` 仍比 `rust[f-1]`，`joy_raw_equal` 保留同帧口径；FCEUX dump 才是同帧相等
  （见上表）。两腿采样差异已在代码注释里写清，不再用「整体晚一帧」补偿。
- 未重跑 TAS 2400 全片；f467–1200 的页级差异与 #298 基线相同，说明这次只修了对齐基准，
  没有顺带改变世界更新。
