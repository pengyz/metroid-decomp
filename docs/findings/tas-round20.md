# #433 boot FrameCount「多计 11 次」：inc 点位定界与否证

- 卡：`#433`；基线 HEAD `e25bfb8c`（crates 零改动）；上游读数 `#431`（`analysis/verify/431/*`）
- 结论日期：2026-12-07

## §0 结论

1. **「每 tick 尾无条件 INC」不是实际形态**：Rust 的 `$2D` 有 4 个写入点（`tail`/`settle`/`sentinel`/`pending`，见 #431 §2），本窗口产生额外值的是前三类。把 `tail` 单独挪到「迭代完成」并不能消除 12 帧差。
2. **12 帧额外自增的真实结构**：`f2/f5`（settle）、`f6/f13`（sentinel）、`f8/f9/f14/f15/f16`（tail，title 臂 `$0B=0x16` 执行中）、`f19/f20/f28`（tail，FCEUX 帧末 `$2D` 可读 A 级三帧，`E.inc=0`）。
3. **根因在 boot 初始化被压缩成一拍**，不在 inc 点位：FCEUX 在 `f1–f16` **一次 C0BC/C114 都没有**（仍在 init 的 `WaitNMIPass` 链内，`$2D=FF` 不可读），Rust 在 `f1` 就已进入 MainLoop（`uip` 从 f1 起、f3 起每拍 LOOP）。Rust 用一拍跑完了 ROM 用约 12 个 NMI 周期的 boot init（`boot_pre_spin` + title 臂推进是帧原子），于是「同样 12 个未来迭代被提前执行并各 inc 一次」。
4. 因此本卡按否证交：**在 `crates/legacy-core/src/frame/` 的 inc 面内不存在能同时满足「f1–f60 FC 与 FCEUX 逐帧相等」的修法**；正确实现需把 `boot_pre_spin`/`MoreInit` 的 `WaitNMIPass` 建模为**跨帧可恢复状态机**（每个等待消耗一拍、不产生新 MainLoop 迭代），或接受 12 帧相位差并另开卡。

## §1 先红（卡面 item1）

```
python3 - <<'PY'
import csv
rows=list(csv.DictReader(open('analysis/verify/431/extra_incs.csv')))
print(len(rows), [r['f'] for r in rows])
PY
```
输出：12 `['2','5','6','8','9','13','14','15','16','19','20','28']`（源 `analysis/verify/431/extra_incs.csv`，由 #431 从 R1 插桩日志与 E1 TSV 生成；A 级直接对照为 `f19/f20/f28`，其余 9 帧 FCEUX 侧 `$2D=FF`/无事件，只能作 B 级推断）。

## §2 为什么 inc 面不能修（机制证据）

| 证据 | FCEUX | Rust HEAD | 源 |
|---|---|---|---|
| 首 C0BC | `df13`（f13） | `f1`（uip 起点） | `analysis/verify/338/summary.json`（counts） |
| f1–f16 迭代事件 | 0/0 | LOOP 逐拍有 | `analysis/verify/338/rust_boot_iterations.tsv`、`fceux_boot_iterations.tsv` |
| f8/f9/f14–16 `$2D` | `FF*`（不可读） | 04/05/07/08/09 | `analysis/verify/431/boot_frames.csv` |
| f19/f20/f28 | `E.inc=0`（A 级） | `tail(1)` | 同上 |

要点：FCEUX 的 12 帧「没有迭代」意味着 `$2D` 本来就不该动；Rust 在这 12 帧里**真的跑了 12 个迭代**（`uip`/LOOP 可证）。只把 `INC` 挂到「迭代完成」上，只会把这 12 次自增挪到 Rust 自己的迭代尾，仍是 12 次；要相等必须让这 12 拍**不产生迭代**。

## §3 实验（已回滚，crates 零改动）

- 在 `frame/tick.rs` 的 tail 条件上做「所有门队列都推迟自增（不只 title 链）」：f20 组推迟，但 f8/f9/f14/15/16（无门）不变，settle/sentinel 仍各 inc ⇒ 差额从 12 降到 7，且 span 收口拍把差额转移到 f26/f27，`card_e_animi_anchor` 相位不变但 TAS 首分歧未离开 f467。
- 「冻结第一拍自增」只在 f1 生效、不动 f2–f16；该形按帧号门控，违反卡面 item5，**不保留、不作为证据**。

实验 A 的最小可重放 diff（对 `crates/legacy-core/src/frame/tick.rs`，仅用于复核「门队列不是主因」；**未入库**）：

```diff
-    if title_chain_iter && !mem.iter_gates.is_empty() {
+    if !mem.iter_gates.is_empty() {
         mem.iter_span_fc = true;
     } else if !mem.title_no_return && !mem.fc_inced_this_tick {
```

复跑：打上该 diff 后 `cargo build -p game-shell-pc`，按 §1 的 #431 插桩流程（`analysis/verify/431/instrument.patch`）跑 470 帧，`extra_incs` 由 12 降到 7（f20/f21/f22/f23/f24/f25 组 + settle/sentinel 仍在）。

## §4 边界与建议

- 未改代码（`crates/` 零改动）；未改判据、未按帧号/奇偶特判。
- 建议 PMO 二选一：
  - **甲**：新卡「boot 初始化跨帧化」——把 `boot_pre_spin`/`MoreInit` 的 5 处 `iter_wait`（`frame/boot.rs:292/313/337/352/370`）改为每次等待消费一拍、完成后才进入首个 MainLoop；验收锚=首 C0BC 与 FCEUX 同帧、f1–f60 FC 逐帧相等。
  - **乙**：接受 12 帧相位差，把 `$2D` 从 TAS 判据面移出（记录为已知差异），改判其他面。
