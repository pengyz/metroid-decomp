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

（#427 试作的 crates 改动亦已回滚，见 §6。）

## 6. #427 试作与读数（2026-12-07，crates 已回滚）

按 #426 `boot-wait-ownership.md` §4 在写面内试作「world 声明等待、frame 拥有边界」：
`Manager.boot_iter_pending`、`begin_boot_iter_wait()`（MoreInit 两处 `iter_wait` 改调）、
`consume_boot_iter_wait()`、`boot_iter_waiting()`，并在 `main_loop_iter` 尾对等待拍
置 `iter_span_fc`（不自增）。

两版差异与实测（`tools/parity.py tas --frames 2400 --start 28`，FCEUX 腿）：

| 版本 | 派发策略 | 首分歧 | diverge | card_e f360 Timer3 | `fc_increments_once_per_iteration` |
|---|---|---|---|---|---|
| A | 等待拍跳过 `main_loop_iter` | **f469 `$0441` 1B**（emu188/rust189） | 1845/2362 | **FAIL**（18 vs 44） | FAIL |
| B | 等待拍照跑、仅不自增 | **f467 `$0415` 5B**（emu0/rust64） | 1923/2362 | PASS（44） | FAIL |

- A 清掉了 f467 的 5B，但把 SamusInit 提前了约 26 帧（MoreInit 未执行完就被收口），card_e 红；
- B 保住了 card_e，但 f467 的差异从偶槽移到奇槽，说明等待拍不自增改不了槽相位，只是换了差集；
- 两版都让 `fc_increments_once_per_iteration` 变红：该单测用 `Manager::default()` 连调
  10 次 `main_loop_iter`，每次都被当成独立迭代；引入「等待未排空」状态后，boot 默认路径
  的第一轮就会置 pending，10 轮里被抑制的增量超过契约允许（df<8）。

结论：等待状态机本身不足以同时满足「f467/f469 清空 + card_e 不搬相位 + 既有 FC 单测」。
这正是 #422 exp5 暴露的同一约束：需要同时改「首 GE 的 FC 纪元」与「敌人首个 UpdateEnemy
的槽组相位」，且必须把 `fc_increments_once_per_iteration` 的合成测试改成可注入起点的
真实迭代形态（否则任何等待状态都会误伤它）。建议另开两张卡：
①`frame/` 首 GE FC 纪元 + 敌人首拍槽组（含单测改造）；
②`world/` 等待声明接口与状态机的正式落地。
