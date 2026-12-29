# 房间绘制停顿策略端口（#497）

## 0 结论

本卡只把「房间绘制本 tick 是否交出」抽成端口，**不接线、不实现 ROM 成本模型、不改默认行为**。
新加 `FrameEngine.room_draw_yield`（默认 `CompressedToday`）作为 #496 `DrawRoom` 跨 tick
续跑的唯一注入点，避免 #496 再动引擎主干。

## 1 端口定义

新文件 `crates/legacy-core/src/frame/room_draw_yield.rs`：

| 项 | 定义 |
|---|---|
| `RoomDrawCtx` | `structures_left: u8`（剩余结构数）、`cursor: u8`（结构流游标）、`room_end_reached: bool`（房间尾已到） |
| `RoomDrawYield` | `Continue`=本 tick 不交出；`Pause { frames: u8 }`=停 `frames` 帧再继续 |
| `RoomDrawYieldPolicy` | `fn decide(&self, ctx: RoomDrawCtx) -> RoomDrawYield` |
| `CompressedToday` | 默认实现：恒 `Continue`（与现状一致——`draw_room` 同拍跑完） |

`FrameEngine` 侧（`crates/legacy-core/src/frame/engine.rs`）：
- 字段 `room_draw_yield: Box<dyn RoomDrawYieldPolicy>`，`new()` 初始化为 `Box::new(CompressedToday)`；
- `pub fn room_draw_yield(&self) -> &dyn RoomDrawYieldPolicy`；
- `pub fn set_room_draw_yield(&mut self, policy: Box<dyn RoomDrawYieldPolicy>)`。

端口只读上下文、只做决策，不持有 Manager 引用；#496 的实现替换 `set_room_draw_yield` 即可接入。

## 2 为什么不改调用点

`world/room_draw::draw_room` 当前是压缩实现（同拍跑完），任何调用点改动都会改变帧边界行为。
本卡零行为变化的证明方式：端口无调用点，`FrameEngine` 只多一个默认策略字段。

## 3 验证（实跑）

命令与读数：

```bash
# 单测（端口）
cargo test -p legacy-core --lib room_draw_yield          # 2 passed
# 相关既有测试
cargo test -p legacy-core --lib world::room_draw         # 40 passed
cargo test -p legacy-core --lib frame::                  # 202 passed
# 门禁
python3 tools/parity_guard.py                          # GUARD PASS：TAS f467 $0405 5B；L4 172 格 21/151/0
# TAS 4000 帧（卡面判据）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 4000 \
  --emu fceux --start 28 --allow-rust-missing --out /tmp/r497
# → first_divergence {frame:467, field:$0405, diff_bytes:5}；compared 3962；diverge 3517
```

零行为变化（同输入同帧输出）：
- 带端口树 `/tmp/r497/rust.state.jsonl` sha256 `4edc6b5fbbd2899b…`；
- `git stash` 去掉端口改动后同命令 `/tmp/r497base/rust.state.jsonl` sha256 `4edc6b5fbbd2899b…`；
- 两者逐字节相同（`sha256sum` 前 16 位一致，实测全量 sha 相等）。

`cargo test --workspace` 全绿；`python3 gates/cli.py check` PASS25/FAIL0/SKIP3/TOL1。

## 4 边界与遗留

- 未实现 ROM 成本模型、未改默认行为、无帧号特判。
- 端口字段是最小集合，`#496` 若需要更多上下文，按它的契约扩 `RoomDrawCtx`（本卡不预判）。
- 写面：`crates/legacy-core/src/frame/` + `docs/findings/room-draw-yield-port.md`；`world/` 未改。
