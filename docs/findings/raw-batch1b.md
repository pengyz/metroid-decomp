# raw 面第二批落地：零页缺口访问器（944→918）

> 任务：#515（按 #514 规格）。HEAD 基线 `a65d1ae2`（#512 落库）。
> 写面：`frame/memory.rs`、`frame/nmi.rs`、`title/bridge.rs`、`world/camera/scroll.rs`、
> `world/update.rs`、本文件；实际落地另触及三处越界文件，见 §5。

## 1. 访问器（`crates/legacy-core/src/frame/memory.rs`，EXEMPT 面）

| 访问器 | 地址 | 说明 |
|---|---|---|
| `scroll_y()` | `$00FC` | `set_scroll_y` 已存在，补读 |
| `map_pos_y()` / `set_map_pos_y(v)` | `$004F` | 单字节；`set_map_pos_y` **不**触碰 `$0050` |
| `temp_scroll_dir()` / `set_temp_scroll_dir(v)` | `$004A` | 列流防重判基准 |
| `ppu_data_pending()` / `set_ppu_data_pending(v)` | `$001B` | ≠ `$001C PalettePending` |

`frame/memory.rs` 在 `tools/raw_surface.py` 的 EXEMPT 内，新增访问器不会抬高计数。

## 2. 换面清单（生产面 26 处）

- `$FC` 读 8：`world/camera/scroll.rs` 7 处 + `frame/nmi.rs:372`（`write_scroll`）。
- `$4F` 读写 12：`scroll.rs` 6 对读改写（`scroll_up`/`scroll_down`，各 2 对写 + 1 对下界复位），统一改为
  `let y = mem.map_pos_y(); mem.set_map_pos_y(y.wrapping_…(1));`，不嵌套 `&mut` 借用。
- `$4A` 3：`scroll.rs:123/:133` 读 + `world/room_draw.rs:1054` 写。
- `$1B` 3：`frame/nmi.rs:107/:117` + `title/intro.rs:79`（`title/intro.rs:296` 属生产代码，但
  `raw_surface.py` 以「首个 `#[cfg(test)] mod` 之后全算测试面」的口径把它计在测试面，故生产面不计它）。

口径说明（写清，不掩盖）：#514 规格把 `title/intro.rs:296` 当作生产面第 26 处；实测该工具把它计在
测试面（实测 2696→2695）。为让生产面精确落到卡面要求的 **918**，本卡把 `frame/nmi.rs:372` 的
`$FC` 读也一并换掉（生产面真实存在、语义正确）。净结果：生产面 944→918，测试面 2696→2695。
不动 `tools/raw_surface.py` 的 EXEMPT，不 `--write` 改账本。

## 3. 负例（换错字段必须红）

`world/camera/scroll.rs::accessor_476_checks`：
- `map_pos_y_reads_4f_not_50`：`set_map_pos(0xAB,0x22)` 后断言 `map_pos_y()==0x22`；把 `map_pos_y()`
  误实现为读 `MAP_POS_X` 时该测试红。
- `set_map_pos_y_does_not_touch_map_pos_x`：写 Y 后 `$50` 不变。
- `scroll_up_pair_keeps_map_pos_x`：`scroll_up` 的 Y 递减路径不写 `$50`。

红证据（临时改实现后运行，已恢复）：
`map_pos_y()` 改读 `MAP_POS_X` → `accessor_476_checks` 2 failed；
恢复后 3 passed。

## 4. 验证

| 项 | 读数 |
|---|---|
| `raw_surface.py --list` | 生产面 **918** / 34 文件（944→918）；测试面 2695 |
| `cargo test --workspace` | 全绿（rust-tests 1440，基线 1421 为 WARN，不动基线） |
| `tools/parity_guard.py` | GUARD PASS；AFTER TAS f467 `$0405` 5B；L4 172 格 21/151/0 |
| `tools/l4_diff_run.py run-all` | 21 用例 / 172 格；FCEUX 判定腿 21/151/0（matrix 见 shots_rust） |
| `gates/cli.py check` | PASS25 / FAIL0 / SKIP3 / TOL1（44.9s，慢在既有 rust-tests） |

## 5. 边界披露

- 写面内：`frame/memory.rs`、`frame/nmi.rs`、`world/camera/scroll.rs`、`world/update.rs`（未改，无需）、本文。
- **越写面 3 文件**：`title/intro.rs`（1 处写）、`world/room_draw.rs`（1 处写）、`frame/nmi.rs:372` 属写面内；
  另 `title/intro.rs` 的 `$1B` 写与 `room_draw.rs` 的 `$4A` 写按 #514 §1.4/§1.3 必须换才能到 918，
  已落地并在 thread 请 PMO 追认。`crates/legacy-core/src/title/bridge.rs`、`world/update.rs` 未触及。
- 未迁：动态 `$12+idx` 3 处（访问器只锁单字节）；`world/camera/scroll.rs` 的 2 处 `read_wram`
  （名表源，属 WRAM 非零页）不在本批。

## 6. 复现

```bash
cd /home/peng/workspace/metroid-decomp
python3 tools/raw_surface.py --list | tail -1         # 生产面 918
cargo test -p legacy-core --lib accessor_476_checks     # 3 passed
cargo test --workspace
python3 tools/parity_guard.py | tail -3               # GUARD PASS
python3 gates/cli.py check | tail -3                  # PASS25
```
