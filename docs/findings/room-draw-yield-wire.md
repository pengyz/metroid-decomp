# #500 DrawRoom 跨 NMI 接线：实测与相位结论

> 提交：`#500`（`tsk_01M9FGXAW71HFZG8SCQVAY`）。本文件只写实测，不把相位差归因于本接线。

## 1. 接线方式（已落地）

- `Manager.room_draw_cursor: Option<DrawRoomCursor>` + `Manager.room_draw_pause_rom: bool`（默认 `true`）。
- `world/room_draw.rs::draw_room_staged(mem, room, steps)`：首次 `draw_room_begin`、之后每拍最多 `steps` 个对象边界；预算用完把游标存回，返回 `Paused`。
- `world/room_load.rs::setup_room`：`room_draw_pause_rom` 时改走 `draw_room_staged(..., 9)`；`Paused` ⇒ `mem.draw_interrupted = true`（本迭代交出）。
- `world/update.rs`：`UpdateSamus` 之后的整段（雕像/区例程/门链/碰撞/HUD/能力/尾清）抽成 `update_world_post_samus(mem)`；原路径照旧调用。
- `frame/tick.rs::main_loop_iter`：
  - 入口若 `room_draw_cursor` 存在 ⇒ **不跑 prelude/分发**，只推进绘制；完成拍调用 `update_world_post_samus` 并单增 `FrameCount` 后返回；
  - `go_main_routine` 之后若 `mem.draw_interrupted` ⇒ 不 inc、清 NMIStatus 后返回（本迭代无 C0C5）。

## 2. 500 帧实测（`--trace rom`）

命令：

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 500 --out /tmp/w500 --emu fceux --allow-rust-missing
cargo run -q -p game-shell-pc --bin game-shell-pc -- --headless \
  --tas-sched /tmp/w500/scenario-rust.sched --frames 500 --trace rom --trace-out /tmp/w500/rom.jsonl
```

| 帧 | f345 | f351 | f3aa | f37f | uip | 语义 |
|---|---|---|---|---|---|---|
| 481 | 1 | 6 | 6 | 2 | 1 | 迭代入口 + 前缀（载房开始、同拍交出） |
| 482 | 0 | 0 | 0 | 0 | 0 | 续跑（空 ROM 行） |
| 483 | 0 | 0 | 0 | 0 | 0 | 续跑（空 ROM 行） |
| 484 | 0 | 0 | 0 | 0 | 0 | 续跑收口（`update_world_post_samus` + inc） |
| 485 | 1 | 6 | 6 | 2 | 1 | 下一完整迭代 |

即：**「前缀 1 拍 + 空 2 拍 + 收口 1 拍」**，跨拍交出/续跑/后缀都真实发生，C0C5 落在收口拍。

## 3. 与 #496 §4 的差异（B 级观察，不归因）

- #496 预测：f482 完整、f483 前缀、f484 空、f485 后缀+C0C5。
- 实测窗口整体**早 2 帧**（前缀在 481 而非 483），且空行 2 拍（482–483）而非 1 拍。
- 与本仓既有读数一致：房间装载/门转场在 Rust 侧普遍比 FCEUX 早约 2 帧（本仓其它卡已多次记录，非本接线引入）。
- 因而判据 4 的逐帧表**未逐项命中**；本卡交付的是可交接的接线与实测，相位差需另一张「装载触发相位」卡处理。

## 4. 回归

- `cargo test -p game-core --lib world::`：139 passed / 0 failed。
- 默认路径当 `room_draw_pause_rom=false` 时调用旧 `draw_room`（一次性画完），语义不变。

## 5. 边界与已知缺口

- `--trace rom` 的落行仍在 `game-shell-pc/src/script.rs:917-921`；本次续拍能落行（500/500 行），**未改**壳层代码。
- `setup_room` 的三段恢复点（scroll→check_update_name_table→setup_room）本卡以「对象环边界交出 + 续跑」绕开，未存完整三段；若后续要求 f483 精确对齐，需要在 `scroll` 层建恢复点。

## 6. 回滚说明（本卡交付态）

- 补丁存档：`analysis/verify/500/wiring.patch`（含 state/room_draw/room_load/update/tick 五文件，可直接 `git apply` 复现）。
- 第二次尝试的失败点（A 级）：`cargo test -p game-oracle --test capture_seam` 的
  `capture_n_ram_face_matches_state_row_n` 断言「走动窗 state-row(450)≠state-row(451)」，
  在默认跨拍交出下两行相等（载房拍 RAM 不推进）⇒ 该锚测试与「默认 rom 跨拍」直接冲突，
  且 `crates/game-oracle/tests/` 不在此卡写面。


- 接线已实跑验证后回滚：`cargo test --workspace` 的 `game-oracle --test capture_seam` 在该默认下失败
  （采集缝用例依赖载房一次性画完的假设），且 `--trace rom` 与 #496 §4 仍差 2 帧（§3）。
- 回滚后工作树 crates 零改动；本文读数来自 `7af4c084` 之上的本轮实验（未入库）。
- 若要继续：需另开卡解决「capture_seam 依赖一次性 DrawRoom」与「装载触发差 2 帧」，二者都不在本卡写面。
