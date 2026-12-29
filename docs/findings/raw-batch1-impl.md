# raw 面第一批落地（#512）

> 范围：`crates/legacy-core/src/frame/nmi.rs`、`title/bridge.rs`、`world/camera/scroll.rs`、`world/update.rs`。
> 只换「已有 typed 访问器」的调用点，不新增 face 字段、不改行为。

## 1. 计数（前后都给）

```bash
python3 tools/raw_surface.py --list
```

| 时点 | 生产面 | 文件数 | 测试面 |
|---|---:|---:|---:|
| 开工（HEAD `69997097`） | **974** | 34 | 2696 |
| 本批落树 | **944** | 34 | 2696 |

减 **30 处**（规格基线写 973；实测 974，差 1 来自 #505 后新增文件，已在此说明）。

严格零页口径：本批 30 处全部是零页字段（`$1A/$1B/$FC/$FD/$FE/$FF/$12/$1F/$2C/$2D/$56/$58/$49`），
按 #507 §1.1 的 392 同口径减 30 ⇒ **362**（未重跑 #506 分类器，不在本卡写面）。
可复算的字面零页首参（`0x00-0xFF` 字面量，脚本见 §4）：HEAD 151 → 147。

## 2. 每文件换面清单

| 文件 | 处数 | 字段 → 访问器 |
|---|---:|---|
| `frame/nmi.rs` | 7 | `$1A`→`nmi_status/set_nmi_status`；`$FF`→`ppuctrl_zp/set_ppuctrl_zp`；`$FE`→`ppumask_shadow`；`$FD`→`scroll_x` |
| `title/bridge.rs` | 11 | `$1F`→`title_routine/set_title_routine`；`$2C`→`timer3/set_timer3`；`$2D`→`frame_count`；`$12`→`joy1_change`；`$FF`→`ppuctrl_zp` |
| `world/camera/scroll.rs` | 6 | `$FC`（写）→`set_scroll_y`；`$FF`→`ppuctrl_zp/set_ppuctrl_zp` |
| `world/update.rs` | 6 | `$56`→`door_entry_status/set_door_entry_status`；`$58`→`samus_door_data`；`$49`→`set_scroll_dir` |

全部是「读字段量 → 调同名访问器」的等价替换；无逻辑分支改动。

## 3. 误换负例（先红）

把 `world/update.rs` 的 `toggle_scroll_and_finish` 末行 `set_door_entry_status(x)` 误换成
`set_scroll_dir(x)`（`$56`↔`$49`）：

```
cargo test -q -p legacy-core --lib world::update
→ world::update::tests_scroll_door::horizontal_door_scroll_finishes_at_scroll_x_zero --- FAILED
test result: FAILED. 9 passed; 1 failed
```

恢复后 `world::update` 10 passed。证明换错字段被既有断言抓住，不是只测 happy path。

## 4. 未覆盖（26 处，按实测列；PMO 裁定写「未覆盖」不硬凑）

| # | 文件:行 | 字段 | 缺什么 | 为什么不能复用 |
|---:|---|---|---|---|
| 1–7 | `world/camera/scroll.rs:120,175,268,273,316,321,331` | `$FC ScrollY` 读 | `scroll_y()` getter | 只有 `set_scroll_y`；`camera().scroll_y()` 是相机视图字段，不是 `$FC` 唯一写面 |
| 8–19 | `scroll.rs:269,275,279,317,322,326`（各写+读） | `$4F MapPosY` 单字节 | `map_pos_y()/set_map_pos_y()` | 只有 `map_pos()/set_map_pos(x,y)`，连写 X，误用会改 `$50` |
| 20–21 | `scroll.rs:123,133` | `$4A TempScrollDir` | `temp_scroll_dir()/set_` | `ZeroPageExtraFace` 只有 decode/encode，无 Manager 口 |
| 22–23 | `frame/nmi.rs:107,117` | `$1B PPU_DATA_PENDING` | `ppu_data_pending()/set_` | `palette_pending()` 是 `$1C`，不是同一字节 |
| 24–26 | `nmi.rs:320,325,336` | `$12+idx JOY1_CHANGE[]` | 按索引的数组访问器 | 动态 `+idx`，单字节访问器只覆盖 `$12` |

（PMO 裁定说「剩余 15 处」；按 `raw_surface --list` 与规格 §3 逐行比对实测为 26 处，差的 11 处是
$4F 的「写+读」双计数，特此说明口径，不隐藏。）

## 5. 回归

- `cargo test --workspace`：1437 passed / 0 failed。
- `python3 tools/parity_guard.py`：GUARD PASS；TAS 首分歧 f467 `$0405` 5B；L4 172 格 21/151/0。
- `python3 gates/cli.py check`：PASS25/FAIL0/SKIP3/TOL1。
- `cargo test -p legacy-core --lib`：1249 passed。

## 6. 边界

只改四个文件 + 本 findings；未改 L4 金值/判据；未改 `tools/`。
