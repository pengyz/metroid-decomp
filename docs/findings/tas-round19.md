# #424 boot「等待拍不计数」：实现尝试与否证（2026-12-07）

## 1. 先红（HEAD 基线复现）

命令：
```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --emu fceux --out /tmp/r424base --allow-rust-missing
```
读数：`compared 2362`、`diverge 1917`、首分歧 `{frame:467, field:$0405, offset:5, emu:0, rust:0x40, diff_bytes:5}`。

## 2. 机制尝试：把「门队列 ⇒ 延后自增」从 title 链推广到所有例程

改动点：`crates/game-core/src/frame/tick.rs:334`
`if title_chain_iter && !mem.iter_gates.is_empty()` → `if !mem.iter_gates.is_empty()`。
语义：任何迭代只要声明了 `iter_gates`（`iter_wait`/`iter_bogged`），本拍不 `INC FrameCount`，
由 `settle_iteration` 在 span 收口单增一次。

读数：
| 口径 | 首分歧 | compared | diverge | card_e |
|---|---|---|---|---|
| HEAD | f467 `$0405` 5B | 2362 | 1917 | PASS |
| 推广延后 | f467 **`$0415`** 5B（offset21） | 2362 | 1852 | PASS |

单测：`cargo test -p game-core --lib` → **1228 passed / 2 failed**
（`frame::tests::tests::fc_frozen_on_no_return_title_arms`、
`frame::tests::tests_fc_per_iter::fc_increments_once_per_iteration`）⇒ 该推广与「每迭代单增」既有契约冲突。

结论：不否定项全消；只是把首差从 `$0405` 挪到同帧的 `$0415`（同槽组的另一对），且破坏单测。

## 3. 缺口（卡面前提与写面）

`#338` 的逐帧对照给出 6 个多计帧 `f14/15/16/19/20/28`。对 boot 前 40 帧的临时探针
（`/tmp/r424probe/probe.log`）显示：这些帧的 `iter_gates` 长度都是 **0**，即它们
**不是**通过 `iter_wait`/`iter_bogged` 声明的等待拍；门队列延后机制天然覆盖不到。
它们对应的 ROM 等待在：
- `crates/game-core/src/world/room_load.rs:37`（MoreInit 的 `ScreenOff` 等待）、`:105`（`ScreenOn` 等待）；
- `crates/game-core/src/frame/boot.rs:19-20`（`screen_off_wait`）及其 7 处调用点。

`world/room_load.rs` **不在本卡写面**（仅有 `crates/game-core/src/frame/`），因此无法把
MoreInit/SamusInit 的等待统一改成「迭代不结束 ⇒ 不 INC」。

## 4. 建议

1. 扩写面到 `crates/game-core/src/world/room_load.rs`，按 `docs/spec/...`（注：卡面引用的
   `docs/spec/boot-iteration-count.md` 在仓库中不存在）建立「boot 等待 ⇒ 迭代未结束」状态，
   再在同一迭代收口处单增；
2. 或先落一张「boot 迭代边界状态机」卡（frame/ + world/），再回来做本卡验收；
3. 本卡按否证明细交：HEAD 复现、推广实验读数、6 帧无门证据、单测冲突、缺口定位。

## 5. 边界

crates 最终零改动（实验已 `git checkout`）；本文件为唯一交付物。
