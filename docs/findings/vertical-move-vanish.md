# 竖向越屏精灵消失：IsObjectVisible 竖滚分支缺失（#194）

日期：2026-11-29　状态：已修（保真面）；整机竖房复现输入仍缺（见 §6）
卡：#194 `tsk_01M8JYQRP8MB85GR72PPVR`
改动：`crates/legacy-core/src/render/oam.rs`（`obj_draw_frame` 可见性门 + sprite 落点）、
`crates/legacy-core/src/frame/memory.rs`（新增 typed `set_scroll_y`，仅测试用）。

## 1. 现象与判层

Human：竖向房跳跃超过一屏后 Samus 精灵整帧消失。判层落在 **`render/` 的 sprite 投影**
（OAM 页写入），不是相机逻辑：`world/` 的滚动与 Samus 坐标由 TAS 对拍长期看齐，
而「整帧不写 OAM」只有可见性门能造成。

## 2. ROM 真值（A 级）

`refs/m1disasm/SRC/prg7_engine.asm:6496-6605` `IsObjectVisible` 有**两个**分支：

| 分支 | 判据（轴） | 同名表 | 异名表（`hi≠PPUCTRL`） |
|---|---|---|---|
| `ScanDir&2≠0` → `HorzScrollCheck ; 07:E01C` | X | `pos≥ScrollX` 且 `radiusX<ScreenX` | `pos<ScrollX` 且 `radiusX+ScreenX<$100` |
| `ScrollDir&2==0` → `VertScrollCheck ; 07:DFF6` | **Y** | `pos≥ScrollY` 且 `radiusX<ScreenY` | `pos<ScrollY` 且 `radiusX+(ScreenY-$10)<$F0` |

竖滚异名表那一步 asm 是 `lda Temp10_ScreenY / sbc #$0F / sta Temp10_ScreenY`
（`prg7_engine.asm:6533-6536`），`sbc #$0F` 时进位仍是被前一条 `cpy ScrollY` 清掉的 0，
**实际减 16**；随后 `lda radiusX / clc / adc Temp10_ScreenY / cmp #$F0 / bcc @visible`。
该调整值同时是 sprite 的 y 落点（`WriteSpriteRAM` 用 `Temp10_ScreenY`）。

asm 自注的已知 BUG（顶端无检查；异名表 `adc` 无溢出检查）与 `docs/bug-ledger.md`
**BUG-091**（竖滚径拿 radiusX 对 ScreenY）一致——D4 保真保留，不在本卡修。

## 3. 旧实现（HEAD 工作树修前）

`render/oam.rs::obj_draw_frame` 只实现了横径：`screen_y = y - ScrollY`，可见性**只按 X 判**
（`carry && radius_x<screen_x` / 异名表 `radius_x+screen_x<$100`）。
竖滚房中 Samus 跨屏后 `hi≠PPUCTRL`（异名表），X 判据走 `bcs @notVisible`
（`x≥ScrollX` 时直接判不可见）⇒ **整帧不写 OAM**，正是「越屏消失」。

**相机/世界坐标两段（与渲染段同级的电路侧证据，逐条给取数点）**：
- 世界坐标：Samus y 存 `$030D`（`ram_map::SAMUS_Y`，写入点 `samus/physics.rs` 的
  `move_samus_up/down`），高位页 `$030C`（`toggle_samus_hi`，`samus/physics.rs:1367`，
  ROM 侧对应 `Lx053/Lx054` 的 hi 翻转）。跨屏=Samus 的世界 y 与相机 ScrollY 不在同一屏。
- 相机：竖滚 `world/camera/scroll.rs::scroll_up`（:239）/`scroll_down`（:287）改
  `SCROLL_Y($00FC)` 与 `MAP_POS_Y`；两函数在 `SCROLL_Y==0` 时用 `scroll_block_gate`
  查世界图邻居（`@atTopBound`/`@atBottomBound`），**相机确实会随 Samus 上升继续滚**。
- 名表选择：`SCROLL_Y` 高位进 `PPUCTRL_ZP($00FF)`（`frame/memory.rs:688/691`
  `ppuctrl_zp/set_ppuctrl_zp`），竖滚跨屏时 ScrollY 越过 `$F0/$100` 使 PPUCTRL 名表页翻页
  ⇒ `hi($030C) ≠ PPUCTRL` 即异名表——这就是 §3 所述分支的触发条件。
- 三段合起来：**相机照常滚、Samus 世界 y 照常走**，唯一丢失的是「sprite 画不画」这一步，
  定位在 `render/oam.rs::obj_draw_frame`（§1/§4），不是相机不跟、也不是世界坐标没更新。

## 4. 修复

按 asm 两分支分流（`obj_draw_frame`）：
- `ScrollDir&2≠0`：保留原 X 逻辑不动；
- `ScrollDir&2==0`：`carry_y = y≥ScrollY`；
  - 同名表：`carry_y && radius_x<ScreenY`；
  - 异名表：`carry_y ⇒ 不可见`；否则 `adj = ScreenY.wrapping_sub(0x10)`，
    可见 ⟺ `radius_x+adj<$F0`，并且 sprite 落点用 `adj`（新增 `screen_y_draw`）。

## 5. 先红后绿（实证）

新增三测（`render::oam::tests`，全经 typed 访问器，避开 `no-raw-addr`/`arch-coupling`）：
1. `vert_same_nt_top_uses_radius_x_against_screen_y`：y=ScrollY=0x30 ⇒ ScreenY=0 ⇒ 不可见；
2. `vert_same_nt_below_top_visible_per_asm_formula`：ScreenY=0x60 ⇒ 可见 ⟺ radiusX<0x60；
3. `vert_diff_nt_uses_adjusted_screen_y`：hi=1/PPUCTRL=0、y=0、ScrollY=0x20 ⇒ adj=0xD0，
   可见 ⟺ radiusX+0xD0<0xF0。

旧逻辑重跑（把可见性块还原成 HEAD、保留测试）：

```
test vert_same_nt_below_top_visible_per_asm_formula ... ok
thread '...vert_same_nt_top_uses_radius_x_against_screen_y' panicked ... 竖滚同名表：ScreenY=0≤radiusX ⇒ 按 ROM 判不可见
thread '...vert_diff_nt_uses_adjusted_screen_y' panicked ... 竖滚异名表：可见性=radiusX+(ScreenY-16)<0xF0（rx=4）
test result: FAILED. 1 passed; 2 failed
```

新逻辑：`15 passed`（`cargo test -p legacy-core --lib render::oam::tests`）；
全 lib `1223 passed`（修前 1220）。

### 5.1 整机（逐帧管线）观测：改前 onScreen=0 / 改后=1
`crates/legacy-core/tests/vertical_visibility_engine.rs`（新增，合成状态走真实 `FrameEngine::tick_frame`）：
与 shell `auto_start` 同形按 START 到 `MainRoutine==3`（boot 后 `routine=3`），每帧写
`SCROLL_DIR=0 / SCROLL_Y=$A0 / SAMUS_Y=$90 / SAMUS_HI=1 / PPUCTRL=$00`（ROM 契约下合法）后 tick，
读 `$030B onScreen`、`$030D`、`SCROLL_Y` 与 OAM 页头 16 字节：
- **改前**（`git show HEAD~1:crates/legacy-core/src/render/oam.rs` 覆盖后跑）：`onScreen=0`，
  OAM 头 `[21 A3 01 30 21 A0 01 38 2B FF 01 28 …]`（上一帧遗留，Samus 槽**没被写**）；
- **改后**：`onScreen=1`，OAM 头 `[CF 09 20 78 CF 09 60 80 D7 19 20 78 …]`（Samus 8x16×2 半身落字节）；
- 同一测试改前红（断言 `$030B==1` 失败）/改后绿。⇒ Human 的「越屏消失」= `IsObjectVisible`
  在该分支把 Samus 判不可见、整帧不写 OAM，不是相机停止滚动。

## 6. 回归与缺口

- `python3 gates/cli.py check` → `PASS=24 FAIL=0 SKIP=3 TOLERATED=1`。
- TAS 2400 帧（`tools/tas_replay_diff.py replay … --frames 2400 --allow-rust-missing`）：
  首分歧仍 `{1861,$0401,off1,emu110,rust109,8B}`、分歧 536/2368 —— **未前移/未后移**，
  说明本修复不干扰已对齐面（该段没有竖滚跨屏帧）。
- **L4 矩阵（实跑，复核时对方代跑）**：`cases21 / cells172 / match171 / diff1 / blocked0`；
  唯一 diff 仍是 `case-mechanism-input-conflict f674 84px`（与修前同，属背景面既有差异）。
- **整机观测（本卡新增）**：见 §5.1，`vertical_visibility_engine` 改前 `onScreen=0`、改后 `onScreen=1`，
  OAM 头字节对照已落。这是合成状态（`--poke` 同形写 RAM），**不是**真实竖房按键影片。
- **剩余缺口（如实）**：竖房实机输入影片仍缺；`game-shell-pc --headless` 的 boot→gameplay
  路径实测停在 `room=255/0xF0`、`MainRoutine` 只在零星窗口为 3，`--state-out` 也没有
  onScreen/OAM 列，因此壳级「真房同帧截图」这次仍拿不到（不是没试：见提交前探测记录）。
  肉眼级闭环需一段竖房真实输入（或给 shell 加 OAM/onScreen 观测列），建议另开卡。
- 并行工作树里 `crates/legacy-core/src/memmap/mod.rs` 有一行重复 `pub mod zero_page_extra_face;`
  导致 `legacy-core` 编不过（他人未提交编辑），我只删了重复行以跑测试，**该文件不在本卡提交面**。
