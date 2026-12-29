# #199 lag 判定面改用实测体口径：V1 权重式退役

> 任务 #199。写面：`crates/legacy-core/src/frame/`、本文件。
> 依据：#195 `docs/spec/lag-decision-rule.md`（R_COUNT 不可判、R_MEASURED 规则形）、
> #192 `docs/findings/lag-intraframe-phase.md`（段表/实测体）、#183（NMI_FIXED=5,100）。

## 0. 结论

1. **判定面已切换**：`frame/tick.rs` 的 `bogged` 从 V1 的
   `BASE_FRAME(18,000)+Σenemy_frame_cost[type]+列流(8,200) > 29,780`，
   换成实测体口径 `body + carry > 29,780 − 5,100 = 24,680`（或上一帧 carry 迟到）。
   常数只在 `lag_config()`/`LAG_BODY_BUDGET_CYCLES` 一处定义；V1 权重不再参与判定，
   只保留为 `work_breakdown.total` 对账面。
2. **锚点（规则层，喂 #192 实测体）**：f1859 body 23,445 ⇒ `false`、carry 0；
   f1860 body 25,012 ⇒ `true`、carry 332；f1861 无体（被 NMI 截断）+ 上一帧 carry 332
   ⇒ `true`（carry 迟到型）。
3. **运行时体成本仍是估计值**（`lag_body_pred`，中位口径 21,292），按 #195 §0.2 的
   不可识别性，它对 f1859/f1860 给同一个值 —— 所以**运行时 f1860 这一帧不会被判 dropped**；
   锚点只在规则层成立。这是数学限制，不靠调阈值/特判凑。
4. **回归没有把首分歧吃掉**：2400 帧首分歧仍是 `f1861 $0401 off1 emu110/rust109 8B`
   （与改前相同），分歧帧 536→364；全片读数见 §4。

## 1. 实现（`crates/legacy-core/src/frame/tick.rs`）

```rust
pub(crate) const LAG_BODY_BUDGET_CYCLES: u32 =
    crate::world::room_draw::FRAME_CYCLES - LAG_NMI_FIXED_CYCLES; // 29,780-5,100=24,680

pub(crate) fn lag_decision_measured(cfg, body_cycles, carry_prev) -> (u32, u32) {
    let over_budget = body_cycles + carry_prev > LAG_BODY_BUDGET_CYCLES;
    let late = carry_prev > 0;
    let dropped = (over_budget || late) as u32;
    let carry_next = if over_budget { cfg.nmi_fixed + body_cycles + carry_prev - cfg.frame_cycles } else { 0 };
    (dropped, carry_next)
}
```

`work_breakdown` 用 `body_pred`（#190 §5.2 分段公式：固定 10,292 + 子弹 252 + Samus
3,620/5,415 + 槽×1,782）作判定体；`carry` 存在 `LagPhase.phase_credit`；
`pending_bytes` 仍取 `$07A0` 供观测。`WorkBreakdown.total` 保留 V1 口径，
`predicted_diverges = dropped>0 ≠ total>FRAME_CYCLES` 用于逐帧对账。

**列流 8,200 不参与判定**：第一版把它加进判定体，2400 帧里 774 帧被判掉帧、
首分歧前移到 f490 `$0405`（连续累积 carry 至 27,406）。分段项已含门/tile/碰撞/HUD
等世界侧成本（#192 §2 段表），再计列流属于同一帧双计；改为只留在观测面后，
2400 首分歧回到 f1861。这条以「观测=8,200、判定不加」钉在
`slots_and_columns_sum_to_total` 里，防止后来者重新加回。

## 2. 锚点单测

`crates/legacy-core/src/frame/tick.rs::tests_work_breakdown::measured_rule_anchors_from_192_bodies`：

| 帧 | body（#192 实测） | carry_prev | dropped | carry_next | 口径 |
|---|---:|---:|---|---:|---|
| f1859 | 23,445 | 0 | false | 0 | 23,445 < 24,680 |
| f1860 | 25,012 | 0 | true | 332 | 5,100+25,012-29,780 |
| f1861 | 0（迭代被 NMI 截断） | 332 | true | 0 | 迟到型：carry>0 |

复跑：

```bash
cargo test -p legacy-core --lib measured_rule_anchors_from_192_bodies -- --nocapture
cargo test -p legacy-core --lib six_active_slots_trigger_measured_budget -- --nocapture
cargo test -p legacy-core --lib slots_and_columns_sum_to_total -- --nocapture
```

## 3. 2400 帧回归（改前/改后并列）

| 读数 | 改前（V1 判定面，HEAD `1dbe0d57`） | 改后（#199） |
|---|---|---|
| 首分歧 | `{1861, $0401, off1, emu110, rust109, 8B}` | 同左（未前移） |
| 分歧帧 | 536 / 2368 比较帧 | 364 / 2196 比较帧 |
| 报告 | `/tmp/r184c2/report.json`（历史） | `/tmp/r199b/report.json` |
| 命令 | `python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --out … --allow-rust-missing` | 同左 |

改后没有出现「f484 等早期帧被新规则触发而让首分歧前移」；唯一前移发生在第一版
（列流双计）里，读数与原因见 §1，已修正。

## 4. 全片 120,540 回归

| 读数 | 改前（V1，`/tmp/r188full`） | 改后（#199，`/tmp/r199full`） |
|---|---|---|
| 首分歧 | `{1861, $0401, off1, emu110, rust109, 8B}` | 同左（未前移） |
| 分歧帧 | 118,500 / 120,160 比较帧 | **118,328** / 120,160 |
| 比较帧 | 120,160（rust 缺 208：前 5 `[2,4,5,6,11]`） | 同左 |
| 确定性 | true | true |
| report.json sha256 | — | `c71df34a…` |

- 命令：`python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 120540 --out /tmp/r199full --allow-rust-missing --timeout 3000`（wall 34m55s，exit 0）。
- L1（`gates/cli.py trace`）：**TOLERATED**，且是既有账——`l4 现状基线账内容忍（1 失败项×1 登记全命中）`，26 条用例 1 失败 2 记账容忍；本次未新增失败项。
- 没有出现「早期帧被新规则触发导致首分歧前移」：改前/改后首分歧同帧；分歧帧还少了 172 帧。

## 5. 与 #195/#190 的关系

- #195 证明了 R_COUNT 在任何阈值下 TP=0；本卡把**规则形**（R_MEASURED 的
  `body+carry>24,680` 与 carry 递推）落进运行时，体成本来源换成 #190 分段预测。
- 运行时 `body_pred` 无法给出 f1859=23,445 / f1860=25,012 的逐帧差（同一确定性输入），
  与 #190 结论一致：那 1,567 周来自敌槽/Samus 的帧内分支与 NMI 切点，不是可观测计数。
  要真正逐帧判 dropped，需要分支级 cycle 插桩（另卡）。
