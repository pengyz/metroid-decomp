# TAS 轮 23：#449 FC 相位实现（f468 `$0405` 8B 归零）— 否证与定界

> 任务：`#449`（`tsk_01M9B5PQ1HCGE2V5FG1YQZ`），写面 `crates/legacy-core/src/frame/`。
> 结论：**卡面前提与 HEAD 不符；在 `frame/` 写面内没有能把首分歧归零的合法杠杆**。
> HEAD：`b90d18fe`；本文件入库时 `crates/` 零改动（实验全部回滚）。

## 1. 改前基线（实测，不是卡面数字）

卡面写「f468 `$0405` 8B」，HEAD 实测是 **f467 `$0405` 5B**：

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 28 --out /tmp/r449 --allow-rust-missing
# first_divergence = {"frame":467,"field":"$0405","diff_bytes":5,"offset":5,"emu":0,"rust":64}
# f464/465/466 equal；f467 起不等
```

逐帧：emu f467 `$0405=0x00`，Rust `0x40`；f468 两侧都不等（是 f467 之后余波，不是首差）。
这与 `#424` 的定界一致（f467 5B 是 HEAD 的当前首分歧）。

## 2. 卡面机制在 HEAD 上已存在

「等待拍不返回主循环 ⇒ 本迭代不 inc FC」在 boot 路径已经做了：

- `crates/legacy-core/src/frame/boot.rs:241-243`（`begin_bank_init`：`screen_off_wait`+`iter_wait` 后 `title_no_return=true`）；
- `crates/legacy-core/src/frame/boot.rs:258-259`（idx==1 同形）；
- `crates/legacy-core/src/frame/tick.rs` 尾：`!mem.title_no_return` 才 inc。

⇒ 卡面第 2 条的第一半不是缺口；剩余差来自「同一 tick 内跑完多次迭代，每次迭代都按 ROM 原义 inc」的历史总量（见 `#433`：boot 单 tick 三次 UpdateTimer ⇒ 三次 inc）。

## 3. 唯一可试的合法杠杆与读数（实验已回滚）

在 `tick.rs` 尾把「等待门未排空 ⇒ 不 inc」从 title 链推广到**所有非 GameEngine 例程**：

```rust
} else if !mem.title_no_return && !mem.fc_inced_this_tick {
    if mem.iter_gates.is_empty() || mem.main_routine() == 3 {
        mem.set_frame_count(mem.frame_count().wrapping_add(1));
    }
}
```

读数：

| 项 | 值 |
|---|---|
| TAS 480 帧首分歧 | **f467 `$0415` 5B**（emu0 / rust0x40，offset 0x15）|
| `cargo test -p legacy-core --lib` | enemy/cannon、enemy/dragon 等用例成片 FAILED（未逐一计数）|

即：把差从偶槽搬到奇槽，没有归零，而且打穿敌人金值测试。

## 4. 与既有卡的关系（同一坐标系的已知读数）

| 方案 | 480/2400 首分歧 | card_e |
|---|---|---|
| HEAD（现状） | f467 `$0405` 5B | PASS |
| 推广「等待门不 inc」 | f467 `$0415` 5B | 未测（敌人测试已红）|
| `#424` 推广门队列延后 | f467 `$0415` 5B | 未测 |
| `#422` exp5（入口 grace + 首 GE FC=184） | 480 帧 **0B**；2400 帧 f674 `$0405` 4B | **FAIL**（f797 status 255 vs 1）|

⇒ 能把 480 帧清零的只有 exp5 一类「纪元对齐」，代价是 card_e 与本卡判据 4（tests 全绿）不能同时成立；这不是 `frame/tick.rs` 一处等待语义能解决的问题。

## 5. 边界与建议

- 本卡写面只有 `frame/` + 本文档；`card_e_animi_anchor` 金值在 `game-oracle/tests/`，改判据/重录不在写面。
- 建议二选一（请 PMO 裁）：
  甲、接受 f467 `$0405` 5B 作为 HEAD 已知差异，把「FC 总量」单开规格卡（含 boot 多迭代计数与 card_e 金值重录一起）；
  乙、扩写面到 `game-oracle/tests/` 与 `crates/legacy-core/src/samus/`，走 exp5 并把 card_e 金值按 FCEUX 重录（commit 需把「金值改动」与「实现」拆两笔）。
