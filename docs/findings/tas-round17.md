# f467 `$0405` 5B 修复实现：单机制否证（#420）

## §0 结论

`#404` 已把首写者钉到 `07:F3AA`（Rust `slot_cycle.rs:38→:175`）与 FC 奇偶（Rust fc195 / FCEUX fc468）。
本卡按「只改一个机制（相位）」做了**唯一可编译的单点实现**：把首次 GameEngine 延后一拍（`game_enter_grace`）。
结果**不满足卡面三项**：

- 成功：`f467` 5B → **0B**（`f464–f468` 全页 0B）；首分歧从 f467 右移到 **f469 `$0441` 1B**（emu 0xBC / rust 0xBD）。
- 失败：`f469` 不再与 FCEUX 逐字节相等（卡面 item3）；`card_e_animi_anchor` FAILED（f797 Samus.status 255 vs 1，游戏进入相位整体后移）；`cargo test --workspace` = 1349 passed / 1 failed（<1411）。

因此按卡面 item3 的兜底条款：**证据不足以定单一机制，回滚，不硬改**。改动已 `git checkout` 还原，工作树 crates 零改动。

## §1 复现基线（干净 HEAD，回滚后复跑）

```bash
python3 tools/parity.py tas --frames 480 --start 28 --json-out /tmp/n420-back.json
```

`first_divergence = {frame:467, field:"$0405", diff_bytes:5, emu:0, rust:64}`，`compared=453`，`diverge_frames=12`
（与 #397 §1、#404 完全一致）。

## §2 单机制实现（已回滚）

- `crates/legacy-core/src/state.rs`：`Manager` 加 `game_enter_grace: bool`（默认 false）。
- `crates/legacy-core/src/frame/tick.rs`：
  - `samus_intro` 在 `t3==0` 写 `MainRoutine=3` 的同一 tick 置 `game_enter_grace=true`；
  - `main_loop_iter` 在 `go_main_routine` 前消费：`game_enter_grace` 为真时本 tick 不派发（只跑 tick 头与尾），否则正常派发。
- 纯状态谓词，无帧号/奇偶特判；`state.rs` 的字段属本卡「必要时 state/」写面。

## §3 读数（修复版）

| 检查 | 结果 |
|---|---|
| f464–f468 页 | 全 **0B**（f467 5B 消失） |
| f469 | **1B**：`$0441`(slot4 DATA01) emu `0xBC` / rust `0xBD` |
| f470–f471 | 2B：`$0441`、`$0451`（slot5 DATA01） |
| 2400 帧 parity | 首分歧 **f469 `$0441` 1B**；compared=2355、diverge=1909（基线 f467 5B、compared2362、diverge1917） |
| `card_e_animi_anchor` | **FAILED**：`card_e_animi_anchor.rs:117` `f797 status 双腿 0 差`，left=255/right=1 |
| `cargo test --workspace` | 1349 passed / 1 failed |
| `gates/cli.py check`（回滚后） | PASS25/FAIL0/SKIP3/TOLERATED1 |

## §4 为什么不能在这一个机制里收口

1. **FC 奇偶没对齐**：首写仍是「Rust 早、且 FC=奇」；延后只把写推后一拍，F3AA 在 f468 用 FC196（偶）时 5B 恰好互补消失，但敌人首帧推进相位也跟着早一拍（slot4/5 的 DATA01 在 f469 起早 1）。`#336` 试过直接把首 GE 的 FC 置 184：f468 8B 消失但 L4 171/172→66/172。两条单机制都只换副作用。
2. **游戏进入整体后移**：`game_enter_grace` 让 Samus 状态/淡入链整体后移一拍，`card_e` 的 f797 status 因此 255 vs 1。这不是修 F3AA，而是改了 `MainRoutine` 线程的相位。
3. **A 级事实仍缺一环**：FCEUX 首 GE 在 f468、Rust 首 GE 在 f466（#302 探针），差 2 拍；但 FCEUX fc=468、Rust fc=195 差 11 次 inc（#329 的 boot 计数差）。5B 的直接原因是 FC 奇偶，而 FC 奇偶的根在 boot 计数，不在 F3AA 写点。

## §5 下一步（请 PMO 裁定，二选一）

- **甲（推荐）**：先开「boot `INC $2D` 计数对齐」卡（复算 #329 的 6 个多计帧 f9/14/15/16/19/28 + 初值差1），把首 GE 的 FC 对齐到偶数 184 且不改变 Samus/淡入链相位；预期 f467 5B 自然消失且 f469 不再移位。
- **乙**：承认「延后一拍」为正解，把 f469 `$0441` 1B 记为下一首分歧，并同步重录 `card_e_animi_anchor` 金值（需另开测试写面卡）；本卡按否证收。

禁止的做法（已实测否决）：f467 帧号特判、F3AA 公式改、`$2D` 全局 −1/−2（#330 已证 L4 50/172）。

## §6 边界

- 本卡只写本文件；实验改动已回滚，`crates/` 零改动。
- 证据级别：A=`$0405–$0459` 逐帧值、F3AA/F3BA 写点、`$2D` INC 顺序（#397/#404）；B=`game_enter_grace` 的副作用归因。
- 不改阈值/白名单/参考图。
