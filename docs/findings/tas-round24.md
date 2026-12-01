# #277 f1904 精确到拍：Phase A 读数 + Phase B 三次尝试（否证）

## Phase A：work@f1900 的量级

- 卡面给定（#276 实测）：`work@f1900 ≈ 17,758~17,778` 周期；lag 表要判「这一拍该掉帧」，需求是 `> FRAME_CYCLES=29,780`（卡面记 29,781）。
- 本卡复核：用同 schedule 的 headless 跑（`--headless --script /tmp/tas2400.script --frames 2400 --trace lag --trace-out /tmp/lag277.jsonl`，脚本由 `/tmp/r275pre/scenario-rust.sched` 逐帧转 `起-止 键位`）读 f1900 行：`total=18000 body_model=14164 slots=[] bogged=false`。注意这个 headless 脚本没有复刻 TAS rust 腿的 boot 相位（slots 为空、房未进），只能作为**同公式**的上界参考，不能当作 TAS 路径的精确值。
- 结论：按 #276 的 TAS 路径实测 17,758~17,778 vs 表需求 29,780，差 **12,002~12,022 周期（约 40%）**，两个相邻拍之间还相差 20 周期——**「1 次 vs 1 次」的精确计费前提不成立**：表里每条 lag 是一个布尔事件，而实际工作量是连续量，且 17,778 不是任何整数倍预算。

## Phase B：三次实现尝试与读数（全部回滚）

补丁位置：`crates/game-core/src/frame/engine.rs:239-247` span 分支——span 尾拍（`iter_span_left -=1` 后为 0）补一次 `crate::world::update::update_world`。

| 尝试 | 门条件 | 2400 帧开表读数 | 结论 |
|---|---|---|---|
| 1 | `oracle_lag && iter_span_left==0` | 首分歧 **f28 `$0405` 5B**（emu0/rust64），分歧 2282/2366 | 打穿 boot 段（表含 3/7/14/27 boot lag，补跑污染开机） |
| 2 | 无门（所有 span 尾） | 首分歧 **f3 `$0409` 4B**（emu0/rust1），2294/2366 | 更早打穿 boot |
| 3 | `oracle_lag && frame_index>=50 && iter_span_left==0` | 首分歧 **f484 `$0405` 10B**（emu0/rust64），1754/2366 | boot 躲过，但第一次 gameplay lag（483/484）就整体错位 |

（三次都先 `cargo build -p game-shell-pc`，跑完 `git checkout -- engine.rs` 回滚；工作树当前只有本文件。）

## 结论（否证 + 定层）

1. Phase A：work@f1900 与表需求差约 40%（非一个数量级，但**不是 0 或 1**），「每拍 e+d 各一次」不能由现有表导出——表只有布尔 lag 事件，没有每拍工作量。
2. Phase B：任何「span 尾再补一拍 UpdateWorld」的朴素实现都会在 boot/首个 gameplay lag 处提前打穿，说明缺的不是「一拍补跑」，而是 **emu 的 e/d 两次更新在 Rust 的哪一拍对应** 的相位模型；必须先在 `iter_span_left`/`settle_iteration` 上把「停拍帧 + 延迟帧」分开建模（这正是 #277 标题的 e+d），才能落实现。
3. 建议下一步：单开「span 尾相位建模」卡（写面 `frame/engine.rs` + `frame/tick.rs`），先在表格化的 1860/1902/1928 三个窗口上钉出 e、d 各对应 Rust 哪个 tick，再改代码；不要继续用「补一拍」试。
