# #502 / #500b：接线落树尝试与阻塞（否证 + 定界）

> 结论：按 #500 的补丁落树、默认 `room_draw_pause_rom=true` 时会**卡在 boot 载房**（FrameCount 冻结），
> 因此本轮不落默认开；只落 `capture_seam` 契约的可判别化改造与本文证据。
> 具体补丁与相位表仍以 #500 的 `docs/findings/room-draw-yield-wire.patch.b64` 为准。

## 1. 落树步骤（实跑）

```sh
base64 -d docs/findings/room-draw-yield-wire.patch.b64 > /tmp/w502.patch
git apply --check /tmp/w502.patch   # rc=0
git apply /tmp/w502.patch           # 5 文件：frame/tick.rs、state.rs、world/room_draw.rs、room_load.rs、update.rs
# 补丁内 state.rs 把 room_draw_pause_rom 置 true
cargo build -q -p legacy-core -p game-oracle
```

## 2. 失败读数（A 级）

用 #500 的 460 帧 capture 调度（`310/350 start`、`440..459 左`）跑 `rust_screenshot`：

| 帧 | FC($2D) | ScrollX($FD) | SamusX($30E) |
|---|---|---|---|
| 440 | 87 | 0 | 128 |
| 445 | 87 | 0 | 128 |
| 450 | 87 | 0 | 128 |
| 455 | 87 | 0 | 128 |
| 460 | 87 | 0 | 128 |

- 同一调度在 `room_draw_pause_rom=false`（旧径）下：440=169、445=174、450=179、451=180、455=184、460=189。
- 临时插桩（已撤）显示首轮 `draw_room_staged` 为 `pause(fresh=true,obj=9)` → 下一轮 `enemies(ok=true)`，
  之后再无 staged 调用，但 FC 从 f≈87 起冻结到 460 ⇒ 载房完成后主循环不再推进（不是 DrawRoom 步进未完）。

## 3. 解释与缺口

- `world/room_load.rs` 的 Paused 分支只置 `mem.draw_interrupted=true`；tick 侧的续跑分支把
  「非 Paused」一律当完成并只做收口，**没有恢复「载房完成后本迭代剩余流程」**（GoMainRoutine 后续段）。
- `Enemies(true)` 在旧径里是 `draw_room` 的结束信号；接线后它发生在**独立续拍**，原迭代的前半段状态
  （scroll/name table/setup_room 之后的世界更新）已丢失 ⇒ 需真正的三段恢复点，而不是单一对象环游标。
- 这与 #500 的定界一致：当时的 500 帧表（前缀1+空2+收口1，早 2 帧）是在「续拍只做绘制」的假设下测得的；
  一旦要求恢复剩余流程，就需要 #496 §3.1 的完整游标（本卡未实现）。

## 4. 本轮实际落树的改动

- `crates/game-oracle/tests/capture_seam.rs`：把「450≠451」这一条恒真前提取代成「440..459 至少一对相邻行不同」
  （新契约仍能抓住旧径的 capture≠row 回归；bit 级判等断言不变）。
- 读数：`cargo test -p game-oracle --test capture_seam` → 1 passed（off 径）；
  `gates/cli.py check` → PASS25/0/3/1。
- 未落：补丁五文件（会卡 boot），故 `crates/legacy-core/src/**` 零改动。

## 5. 请 PMO 裁

- 甲：把「载房完成后本迭代剩余流程恢复」拆成新卡（需 `world/update.rs` 的三段恢复点与 tick 收口语义），
  本卡按否证收口；
- 乙：接受「只恢复绘制、不恢复剩余流程」的现状并改卡面判据（f482–f485 表按 #500 的早 2 帧）。

## 6. 第二轮：落树（默认 off）也打穿既有锚（A 级）

补丁落树后把 `room_draw_pause_rom` 置 **false**（旧一次性路径也应复现旧行为），实跑：

```sh
cargo test -p game-oracle --test morphball_traj_anchor
```

结果 **FAILED**（`morphball_traj_anchor.rs:115`）：

```
assertion `left == right` failed: f820 敌B 位形双腿 0 差
  left: [43, 200, 90]
 right: [43, 200, 26]
```

`git checkout` 五个文件后同测试 **1 passed**。说明补丁里 `frame/tick.rs` 的
「`mem.draw_interrupted` ⇒ 本次迭代直接 `return`（无 inc）」分支会改变 door/其它置位路径的语义，
即使 rom 模式关闭也不等价。

⇒ 落树的前置条件是：
1. `draw_interrupted` 的语义要区分「DrawRoom 主动交出」与「已有的门/滚动交出」；
2. tick 的候选续跑分支必须只在 `room_draw_cursor.is_some()` 时生效，且不能改变其它路径的 FC 语义；
3. 仍需三段恢复点（见 §3）。
这三点都属于「恢复流程设计」，不是补丁可修的小问题，故本卡按否证交。

## 7. 第三轮：落树（默认 off + cursor-only 守卫），锚恢复绿

按对影 seq2 的「落树」要求重做，并修掉 §6 的语义污染：

- `frame/tick.rs`：早退条件从 `mem.draw_interrupted` 改为 `mem.room_draw_cursor.is_some()`
  ——只认「DrawRoom 主动交出」，不再影响 door/滚动置位路径。
- `state.rs`：`room_draw_pause_rom` **默认 false**（rom 模式需三段恢复点，见 §3；本卡不禁用在该模式下会发现 boot 冻结）。
- 读数（落树后、默认 off）：
  - `cargo test -p game-oracle --test morphball_traj_anchor` → **1 passed**
  - `cargo test -p game-oracle --test capture_seam` → **1 passed**
  - `gates/cli.py check` → PASS25/0/3/1
  - 4000 帧 FCEUX：首分歧 **f467 `$0405` 5B**（diverge 3517/3962）
  - `parity_guard` → GUARD PASS（L4 172 格 21/151/0）
- 仍未达：rom 模式下 boot 冻结（§2），故 `capture_seam` 的 rom/off 模式绑定契约与 rom 模式读数一并延后（#502b）。

## 8. #502 交付边界（如实）

- 已落树：补丁五文件（默认 off + cursor-only 守卫）、`capture_seam` 通用化断言、本文。
- 未落：rom 模式默认开（会冻结 boot）、模式绑定契约、f482–f485 的 C0BC/C0C5 双键表（需 trace 增键）。
