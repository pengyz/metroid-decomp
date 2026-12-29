# render 第三批：render_frame / load_gfx / fill_render_state 迁入（#495）

## 1. 字段读写清单（符号 + 行号，迁移后）

| 函数 | 面 | 位置 | 读/写 |
|---|---|---|---|
| `render_frame` | `ppumask` | `game-render-nes/src/render.rs:191` | 读 |
| `render_frame` | `ppuctrl` | `:195` | 读 |
| `render_frame` | `chr` | `:222,223` | 读 |
| `render_frame_bg`（内部） | `ppumask` | `:152` | 读 |
| `bg_pix_grid`（内部） | `nametable` / `chr` | `:130` / `:131,132` | 读 |
| `load_gfx` | `chr` | `:251`（`chr_mut`） | 写 |
| `fill_render_state`（`game-render-nes/src/ppu.rs:83`） | `nametable` + `chr` | `rs.clear_boot_state()` | 写 |

`render_frame` 的 `oam` 按参数传入（`&[u8]`），不读 `RenderState`；调色板同样按参数传入。

## 2. 端口契约（最小写回面）

```rust
pub trait RenderView {
    // 只读（batch2）
    fn scroll_x(&self) -> u8; fn scroll_y(&self) -> u8;
    fn ppuctrl(&self) -> u8; fn ppumask(&self) -> u8; fn mirror(&self) -> bool;
    fn nametable(&self) -> &[u8]; fn nametable_mut(&mut self) -> &mut [u8];
    fn chr(&self) -> &[u8];
    // 写回（batch3，最小化）
    fn chr_mut(&mut self) -> &mut [u8];
    fn clear_boot_state(&mut self);  // 由实现方一次清 nametable+chr（避免两个 &mut 同时借）
}
```

- `load_gfx` 只用 `chr_mut`；`fill_render_state` 只用 `clear_boot_state`（core 实现委派 `game_render_nes::ppu::clear_boot_render_state`）。
- `game-render-nes` 仍不依赖 `legacy-core`：端口实现全在 core 的 `impl RenderView for RenderState`。
- core `present_nes/render.rs`、`present_nes/ppu.rs` 只剩 re-export；`render_frame` 引用的 `bg_pix_grid/render_frame_bg` 走同一泛型端口。

## 3. 验证

- `cargo check -p legacy-core -p game-render-nes`：0 error。
- `cargo test -p legacy-core --lib present_nes`：61 passed；`cargo test -p game-render-nes`：4 passed。
- 零行为变化（full-frame 含 OAM）：迁移前树（stash）与迁移后各跑 `tests_batch3_frame_sha::render_frame_full_sha_is_stable`，`fnv64(render_frame(...))` 均为 **`b49b8ef0c815ed45`**，已固化为断言。
  - 命令：`cargo test -p legacy-core --lib tests_batch3_frame_sha -- --nocapture`
- `python3 tools/parity_guard.py` → GUARD PASS（TAS f467 `$0405` 5B；L4 172 格 21/151/0）。
- `python3 gates/cli.py check` → PASS25/FAIL0/SKIP3/TOL1。

## 4. 边界

- 写面：`crates/legacy-core/src/present_nes/`、`crates/game-render-nes/`、本文件。
- 原 core 的四个 RenderState 依赖测试模块（`s69_tests`/`tests_extract_frame`/`tests_render_frame_bg`/`tests_title_screen`）留在 core，未进 `game-render-nes`。
