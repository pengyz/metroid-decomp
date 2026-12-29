# render 第二批：RenderView 只读端口 + 四函数迁入（#494）

## 1. 字段读写清单（符号 + 行号，迁移后 `crates/game-render-nes/src/render.rs`）

| 字段 | 函数 | 行 | 读写 |
|---|---|---|---|
| `mirror` | `clear_name_table` / `bg_lookup` | 73 / 106,111 | 读 |
| `nametable` | `clear_name_table`（`nametable_mut`） | 74 | 写 |
| `nametable` | `bg_pix_grid` / `render_frame_bg` | 128 / 169 | 读 |
| `scroll_x` | `bg_lookup` | 98 | 读 |
| `scroll_y` | `bg_lookup` | 99 | 读 |
| `ppuctrl` | `bg_lookup` / `bg_pix_grid` | 105 / 123 | 读 |
| `ppumask` | `render_frame_bg` | 150 | 读 |
| `chr` | `bg_pix_grid` | 129,130 | 读 |

`clear_name_table(s)` 是唯一写回面：通过 `nametable_mut()->&mut [u8]` 填名表+属性整块；其余函数只读。

## 2. 端口契约

```rust
pub trait RenderView {
    fn scroll_x(&self) -> u8; fn scroll_y(&self) -> u8;
    fn ppuctrl(&self) -> u8; fn ppumask(&self) -> u8; fn mirror(&self) -> bool;
    fn nametable(&self) -> &[u8]; fn nametable_mut(&mut self) -> &mut [u8];
    fn chr(&self) -> &[u8];
}
```
- `game-render-nes` 只依赖该端口；core 侧 `impl RenderView for RenderState`（`present_nes/render.rs` 末尾）做字段到端口的映射。
- 四函数改为 `<V: RenderView + ?Sized>` 泛型；core 只剩 re-export，无复制实现。
- `render_frame`（含 OAM/精灵，第三批）仍在 core，调用 `render_frame_bg/bg_pix_grid`，靠类型推断使用同一端口。

## 3. 验证

- `cargo check -p legacy-core -p game-render-nes` → 0 error（仅既有 warning）。
- `cargo test -p legacy-core --lib present_nes::render` → 24 passed；`cargo test -p game-render-nes` → 4 passed。
- 零行为变化（帧输出逐字节）：同一构造 `RenderState`（LCG 填 nametable/chr）在迁移前（`git stash` 回旧树）与迁移后各跑 `tests_batch2_frame_sha::render_frame_bg_frame_sha_is_stable`，`fnv64(render_frame_bg(...))` 均为 **`a3a0c073f0aebcc2`**，断言已固化。
  命令：`cargo test -p legacy-core --lib tests_batch2_frame_sha -- --nocapture`。
- `python3 tools/parity_guard.py` → `GUARD: PASS`（TAS f467 `$0405` 5B；L4 172 格 21/151/0）。
- `python3 gates/cli.py check` → PASS25/FAIL0/SKIP3/TOL1。

## 4. 边界

- 写面：`crates/legacy-core/src/present_nes/`、`crates/game-render-nes/`、本文件。
- 未做：`render_frame`/精灵与 OAM 面（第三批）；`clear_name_tables` 的模式分路未引入新的写回端口（仅复用 `nametable_mut`）。
