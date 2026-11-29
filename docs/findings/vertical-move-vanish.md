# 竖向越屏精灵消失：IsObjectVisible 竖滚分支缺失（#194）

日期：2026-11-29　状态：已修（保真面）；整机竖房复现输入仍缺（见 §6）
卡：#194 `tsk_01M8JYQRP8MB85GR72PPVR`
改动：`crates/game-core/src/render/oam.rs`（`obj_draw_frame` 可见性门 + sprite 落点）、
`crates/game-core/src/frame/memory.rs`（新增 typed `set_scroll_y`，仅测试用）。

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

新逻辑：`15 passed`（`cargo test -p game-core --lib render::oam::tests`）；
全 lib `1223 passed`（修前 1220）。

## 6. 回归与缺口

- `python3 gates/cli.py check` → `PASS=24 FAIL=0 SKIP=3 TOLERATED=1`。
- TAS 2400 帧（`tools/tas_replay_diff.py replay … --frames 2400 --allow-rust-missing`）：
  首分歧仍 `{1861,$0401,off1,emu110,rust109,8B}`、分歧 536/2368 —— **未前移/未后移**，
  说明本修复不干扰已对齐面（该段没有竖滚跨屏帧）。
- **缺口（如实）**：没有竖房输入影片，因此没有「整机同帧截图」级的消失复现；
  复现证据停在判断层单测（旧码 onScreen=0 / 新码按 ROM 公式）。要肉眼级闭环，
  需一段竖房实机输入（真实按键）再去跑同帧截图对拍——建议另开卡采集。
- L4 矩阵未跑（耗时且本修复只在竖滚判定路径生效；TAS 未见差异）。
