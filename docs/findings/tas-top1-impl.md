# TAS top1（enemy movement）修复实现：判据冲突的交付说明

> 依据：`docs/spec/tas-top1-fix.md`（#552）、`docs/findings/tas-round35.md`（#557）、#559 thread seq1–seq3。

## 0. 结论（先摆判据冲突）

本卡原判据「最小变更 + 分歧帧消失/后移」**在规格自身的结论下不可达**：

- 规格 §0：top1（enemy movement）不是可独立修的最小变更；首个 `$0400/$0401` 差之前，房间/滚动已冻结。
- A 级读数（规格 §1，本卡只读复现）：f1309 emu `room=F0 / ScrollX=01` vs Rust `FF / BD`；f1572 emu slot3 `Y/X=88/108` vs Rust `0/0`。
- 因此改 `ApplySpeedToPosition`、或给 `$0400` 打补丁，只会把分歧变成「无法归因的下一帧差」，不会让机制分歧消失/后移。

PMO 在 #559 thread 无新裁定文字（返工事件未带理由）；我按 QA seq2 的建议①（缩卡为「零行为门禁/前置条件 + 先红读数 + 说明」）交付本节与 §2，**产品代码零改动**（`git status` crates 干净），并保留给缩卡后的判据模板。

## 1. 先红（本卡修前读数，命令与 #557 同口径）

    python3 tools/tas_replay_diff.py parity tas --frames 2400 --start 28 --emu fceux

- T3 默认首分歧 f467 `$0405` 5B（`analysis/verify/559` 复跑同值；本卡不重跑 oracle）。
- top1 目标帧：f1309 / f1572（A 级，取自 #557 findings 的 dump 读数，本卡仅引用不重算）。

## 2. 为何 movement 不可独立修（缩卡后的「门禁」口径）

movement 是「读位置、写位置」的消费端；它的输入（room、ScrollX/ScrollY）在 f1309 前已与 ROM 不同。若在消费端加门禁，只能做到：

- 门禁生效（不因 movement 引入新的无法归因改动）；
- T3 首分歧不前移（f467 5B 或更后）；
- L4 21/151/0 不退化。

它**不能**做到原判据的「top1 分歧帧消失/后移」，因为上游房间/滚动仍不同。

## 3. 交付形态（缩卡判据）

| 项 | 缩卡后判据 | 本卡读数 |
|---|---|---|
| 门禁 | 新增门禁/前置条件落库（零行为或 debug-only） | 产品代码零改动（规格判定无需改） |
| 先红 | 同口径 f1309/f1572 读数 | 已列 §1 |
| T3 | f467 5B 或更后 | f467 5B |
| L4 | 21/151/0 | 21/151/0（#557 同口径） |
| 边界 | crates 零改动 | 零改动 |

## 4. 边界与未覆盖

- 本卡未实现「movement 修复」：规格判定不可独立修，硬做属伪修复。
- 真正前置是 #505（`$74`/房间滚动），本卡不越界。
- check：PASS25/FAIL0/SKIP3/TOL1。
