# TAS Round 18：#422 boot FrameCount 对齐（f467 5B 与 f469 1B）

日期：2026-12-07　HEAD 基线：`1f6715a6`（#420 收口后）

## 1. 卡面判据与前提

判据要求：①f467 `$0405` 5B 消失；②f469 `$0441` 1B 消失；③f466–f469 全页相等；
④`card_e_animi_anchor` 绿；⑤tests≥1414、check PASS25；⑥L4 不退；⑦TAS 4000 首分歧后移。

机制（#338 实测，A 级）：FCEUX 首写 `$0405-$0459` 于 `df467`，`emu_fc=468`（偶）、
`TimerDelay=184`；Rust 首写 `fc=195`（奇）。`$0405` 的 bit6=((slot>>4)^FC)&1，
奇偶决定写哪组槽（`crates/game-core/src/enemy/slot_cycle.rs:38→:175`，ROM `07:F351/F3AA`）。

## 2. 页面表（FCEUX，`/tmp/r420/emu-traces/frames.jsonl`，A 级）

| dump f | 非零槽字节 |
|---|---|
| f467 | 全 0 |
| f468 | `$0415=0x40`、`$0435=0x40`（奇槽） |
| f469 | `$0405=0x40`、`$0425=0x40`（偶槽） |
| f470 | `$0415=0x40`、`$0435=0x40` |

⇒ 首写发生在偶 FC 的 f468，写奇槽；下一帧奇 FC 写偶槽。

## 3. 四种 frame-only 实验（全部已回滚，crates 零改动）

| # | 机制 | 首分歧 | card_e | 说明 |
|---|---|---|---|---|
| 0 | 基线（不改） | f467 `$0405` 5B（emu0/rust0x40） | PASS | #420 前置状态 |
| 1 | 仅翻奇偶（首 GE 置 FC=184，`336/fc-epoch.patch`） | f467 `$0415` 5B（emu0/rust0x40） | **PASS** | 写到了奇槽，但 f467 Rust 仍写了 |
| 2 | 仅延后一拍（#420 `game_enter_grace`） | f469 `$0441` 1B（emu0xBC/rust0xBD） | **FAIL** | 槽组对齐、敌人首帧 anim 早一拍 |
| 3 | 延后+翻奇偶 | f468 `$0405` 8B（emu0/rust0x40） | **FAIL** | 写点晚一拍，奇偶也不对 |
| 4 | 延后两拍+翻奇偶 | f468 `$0415` 5B（emu0x40/rust0） | **FAIL** | 过冲一帧 |

命令：`python3 tools/parity.py tas --frames 480 --start 28 --json-out /tmp/n422b.json`；
`cargo test -p game-oracle --test card_e_animi_anchor`。

## 4. 结论（A 级，否证）

- FCEUX 的「首写在偶 FC」同时决定**写点**与**写哪组槽**；Rust 的写点由首
  `UpdateAllEnemies` 决定，而奇偶由 FC 决定。两者必须同帧正确。
- frame/ 写面内只有「首 GE 置 FC」与「首 GE 延后一拍」两个旋钮：
  - 只翻奇偶 ⇒ f467 仍写（错槽）；只延后 ⇒ 敌人首个 UpdateEnemy 被整体推后，
    f469 `$0441` 早一拍；两者同时用 ⇒ f468 组合错。
- 剩余的 `$0441` 1B 由敌人首帧 `animDelay` 初始化/首拍自增决定（`enemy/framework.rs`
  侧），本卡写面不含 `enemy/`，无法在不引入第三旋钮的情况下消除。
- 因此 frame-only 不能同时满足 item1/2/4。

## 5. 边界与复现

- crates 零改动；实验代码已 `git checkout`；HEAD `1f6715a6` 基线复跑 f467 5B 一致。
- 页面表用 `analysis` 外的 `/tmp/r420`（#420 产物）；本卡未新增 tracked 证据文件。
- 建议：PMO 二选一（甲）扩写面到 `crates/game-core/src/enemy/` 修首帧 animDelay；
  （乙）接受 #420 延后方案，f469 1B 记为下一首分歧并另开 card_e 金值重录卡。
