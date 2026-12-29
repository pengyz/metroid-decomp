# TAS 第 24 轮：#453 FC 总量修正实现（f467 `$0405` 5B 归零）

日期：2026-12-09　HEAD：`a18226f5`（本卡工作树 crates 零改动）
承接：`docs/spec/fc-total-accounting.md`（#451）、`docs/findings/tas-round23.md`（#449）

## §0 结论

**f467 `$0405` 5B 在本卡写面内没有达到 0B，三个结构变体均未通过。** 不变的是：该 5B 是
f467 帧敌人槽 0–5 的 `data05` bit6 全反相（`emu=00 / rust=0x40`），bit6 由
`(slot ^ FrameCount) & 1` 决定（`07:F3AA`），所以它是 FC 相位差的下游，不是另一个独立 bug。

## §1 改前必红（HEAD 基线）

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --out /tmp/r453 --allow-rust-missing
```
- compared 2362；diverge 1920；首分歧 `{frame:467, field:"$0405", offset:5, emu:0, rust:64, diff_bytes:5}`
- `card_e_animi_anchor` / `h3_enemy_slot_anchor` 在 HEAD 为 PASS。

## §2 三个变体（每个变体后 `git checkout -- crates/legacy-core/src/frame/{tick,engine}.rs`）

| 变体 | 改法 | 首分歧 | diverge | 锚 |
|---|---|---|---|---:|---|
| A 哨兵不自增 | `tick.rs` 的 0xFF 完成拍不再 `inc FC`（交由下一拍 tail） | f467 `$0405` 5B | 1923 | card_e/h3 PASS |
| B 哨兵 + 等待门延后 | 另在 tail 识别「本拍新压入 gate=1」，置 `iter_span_fc` 交由 span 收口单增 | **f467 `$0415` 5B**（offset 21, emu0/rust64） | 1920 | **card_e FAILED、h3 FAILED** |
| C 哨兵 + boot settle 跳过 | B 之外再让 `MainRoutine==0` 的 span 收口不自增（f2/f5 来源） | f467 `$0405` 5B | 1923 | card_e/h3 PASS |

B 的失败形态与 #449 的「所有非 GameEngine 门都延后」一致：首差从槽 0–5 的 `$0405` 挪到
`$0415`，说明相位只是平移、没有对齐；同时 card_e/h3 金值被推动 ⇒ 不能作为交付。

## §3 为什么本卡不重录金值

#451 §4.2 的硬门槛：新金值必须来自可复现的原生 artifact、同一输入、**且实现者不得自批**。
B 变体让 card_e/h3 变红的原因是**相位被移动**，不是旧金值过期；按规则不得为了让锚变绿
而改 `FADE_GOLDEN/ENEMY_GOLDEN`。A/C 两个变体不改变锚，但也没消除 5B。

## §4 缺口与下一步（可执行）

- 本卡只动 `frame/` 的四个自增点，最多把多计帧的**总数**调小，无法把逐帧 FC 序列对齐；
  #451 §1.3/§2 已给出 441 vs 453 与 12 帧归属，但 P2/P6 的可证伪预测要求「exec=441 且
  逐帧序列一致」，这需要同时改 title/AreaInit/MoreInit 的迭代边界与 span 收口语义。
- 建议另开一张实现卡（写面 `frame/` + `world/room_load.rs`）：以 `07:C0C5` 插桩计数为
  唯一判据，先做「逐帧 C0C5exec 序列」对照（不止总数），并预留 card_e/h3 金值重录
  （按 #451 §4.2 需 Human/PMO 批准与 A 级 artifact 来源）。
- 在那之前，f467 `$0405` 5B 应作为已知偏差保留在基线里，不得用容差/白名单吞掉。
