# render 抽壳第一批：零 legacy-core 依赖项迁入 `game-render-nes`（2026-12-10）

## 0. 结论

第一批按 #489 方案只做「零 legacy-core 依赖」的子集：`nt_offset`/`nt_offset_with`
（名表页→2KB 偏移，纯算术）与 `FrameBuffer` 类型别名。`present_nes/render.rs` 其余
函数（`clear_name_table(s)`/`bg_lookup`/`bg_pix_grid`/`render_frame_bg`/`render_frame`/
`load_gfx`/`fill_render_state`）的入参都是 `crate::state::RenderState`，属 legacy-core 类型，
**不是零依赖**，按方案留待第 2/3 批（需先落 `RenderView` 只读端口）。

## 1. 第一批清单（符号 + 依赖）

| 符号 | 旧位置 | 依赖 | 处理 |
|---|---|---|---|
| `nt_offset(nt_plus1)->usize` | `present_nes/render.rs:15` | 无 | 迁入 game-render-nes，core re-export |
| `nt_offset_with(nt_plus1,mirror)->usize` | `:27` | 无 | 同上 |
| `FrameBuffer`（`Vec<u8>`，256×240×RGB） | `:139` | 无 | 类型别名迁入，core re-export |

排除项（同文件，非零依赖）：`clear_name_table(s)`（`&mut RenderState`）、`bg_lookup`/
`bg_pix_grid`/`render_frame_bg`/`render_frame`（`&RenderState`）、`load_gfx`/
`fill_render_state`（`&mut RenderState`）。

## 2. 改动

- 新 `crates/game-render-nes/src/render.rs`：`pub fn nt_offset`、`pub fn nt_offset_with`
  （函数体逐字未改）+ `pub type FrameBuffer = Vec<u8>`；`lib.rs` 加 `pub mod render;`。
- `crates/legacy-core/src/present_nes/render.rs`：删除三处定义，改为
  `pub use game_render_nes::render::{nt_offset, nt_offset_with};`
  `pub use game_render_nes::render::FrameBuffer;`（不复制实现）。
- 未触碰其它文件。

## 3. 验证

```bash
cargo check -p game-render-nes -p legacy-core          # 过（仅既有 unused 警告）
cargo test -p legacy-core --lib present_nes::render     # 24 passed
python3 tools/parity_guard.py                          # GUARD: PASS
# GOLDEN/AFTER TAS f467 $0405 5B；L4 cells=172/match=21/diff=151/blocked=0（前后一致）
```

零行为变化证据（#493 复核补齐）：

```bash
cargo test -p game-render-nes nt_offset_table_matches_pre_migration_fingerprint
# ok：FNV-1a 64 覆盖 mirror∈{false,true} × nt_plus1∈0..=255（512 个输入）
# 期望值 0xa753c6d2d2909b25 由迁移前实现离线枚举算出，改一个值即变红
```

`FrameBuffer` 是类型别名（`Vec<u8>`），编译期等价、无运行时行为。因此在「同一输入 →
同一 `nt_offset*` 输出」的前提下，帧输出逐字节相等是构造性结论：渲染路径对这两个函数
的每次调用都得到与迁移前相同的值，别名不改变任何字节。

另：迁移是纯移动 + re-export（`git diff` 可核），无逻辑改动；同输入同帧的
帧输出未单独导出 PPM sha（`render_screenshots` 测试已不在当前树），以 parity_guard 的
L4 矩阵 172 格读数不变 + TAS 首分歧不变作为替代回归证据，属 B 级；若要求 A 级帧字节
sha，需另开「帧输出导出」小卡。

## 4. 边界

- 只改 `crates/legacy-core/src/present_nes/render.rs`、`crates/game-render-nes/`
  与本文件；`check` 见交付说明。
