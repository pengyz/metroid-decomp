# L4 剩余真逻辑格修复第一批（#403）：写面可达性实测与逐格落点

**日期**：2026-12-04
**结论**：本卡写面（`crates/legacy-core/src/render/`、`crates/present-nes/`）**够不到 7 格中的任何一格**。
5 个真逻辑格的修复点全在 `crates/legacy-core/src/title/`、`crates/legacy-core/src/world/`、`tools/`；
其余 2 格分别是「参考输入无效（重录）」与「非逻辑相位（重分类）」。
逐格先红后绿应当另开实现卡（或在 PMO 扩写面后执行）。

## 1. 当前 HEAD 读数（复跑，非旧账）

命令：`python3 tools/l4_diff_run.py run-all --skip-emu --allow-dirty` → `tools/l4_fceux_judge.py` → `analysis/verify/l4cells/extract.py`。

| 格 | 帧 | px | 规格归因 | 修复落点（文件:行） | render/present-nes 可达？ |
|---|---|---|---|---|---|
| case-elevator-norfair f3660 | 3660 | 14062 | G1 电梯换区 | `world/elevator.rs:92/:358/:437` | 否 |
| case-elevator-norfair f3746 | 3746 | 14062 | G1 电梯换区 | 同上 | 否 |
| case-morphball-maze f1500 | 1500 | 22363 | G5 参考输入无效 | `tools/scenario_capture.lua`（小写 `a`） | 否（tools） |
| case-password-justin f700 | 700 | 71 | G3 密码多字符 | `title/`（VRAM 上传链） | 否 |
| case-password-justin f1100 | 1100 | 90 | G4 cursor 相位 | `title/mod.rs:1686/1722`（非逻辑） | 否 |
| case-password-justin f1430 | 1430 | 114 | G2 出生表/提交相位 | `title/bridge.rs:686-703` | 否 |
| case-password-justin f2390 | 2390 | 248 | G2 出生表/提交相位 | 同上 | 否 |

与规格 §0 的定界一致；重跑没有出现「已被悄悄修好」的格。

## 2. G3 定界（为什么不是「内存多一个字符」）

- 在 `frame/engine.rs`（本卡写面内）临时探针在 f700 采样（探针已撤销）：
  - Rust：`$0320=04`、`$699A..=13 1E 1C 1D 00 00 …`（JUST + 空）
  - FCEUX：`shots_fceux/gen1/case-password-justin.ram.txt` 的 `$0320/$6988-$6993` 列与之一致（4 字符）
  ⇒ 内存层没有多字符。
- 渲染结果：FCEUX 第 5 格空白；Rust 第 5 格是 `O`（bbox≈80×96，71 px）。
- 对照实验：把 `title::bridge::password_to_screen` 的 0 改成 0xFF 后重跑 f700，**像素 0 变化**
  ⇒ 该行不是当帧经 `password_to_screen` 重写的，而是更早写进 VRAM 的格子。
- 因此 G3 的落点是 `title/` 的 VRAM 上传链（`LoadPasswordCharToVRAMStringRAM` / `VRAMStringRAMBuffer` /
  写格数与目标地址），不在 `render/`。

## 3. 建议的拆分（任选一）

1. **扩写面**（推荐）：`crates/legacy-core/src/title/` + `crates/legacy-core/src/world/` + `tools/`。
   按 G3 → G2 → G1 逐格先红后绿；G4 作为非逻辑相位单列重分类，G5 重录参考。
2. **拆三张实现卡**（title 密码链 / world 电梯 / tools 输入重录）+ 本卡按否证收。
3. **只做非代码项**：G5 重录参考、G4 重分类，其余转实现卡。

## 4. 复现

```bash
python3 tools/l4_diff_run.py run-all --skip-emu --allow-dirty
python3 tools/l4_fceux_judge.py --in-dir shots_rust --ref-dir shots_fceux/gen1 --matrix shots_fceux/gen1/matrix.json
python3 analysis/verify/l4cells/extract.py --dry-run
```
