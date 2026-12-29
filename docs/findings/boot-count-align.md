# #357 boot 计数对齐（FCEUX 腿）：否证记录

> 卡号 #357（`tsk_01M8Y54YMN8GNH4NMH7YP9`）· 证据 `analysis/verify/357/`
> 输入：#355 `docs/findings/boot-count-fceux.md`、#356 `docs/design/parity-pipeline-contract.md`
> 结论级别：A=逐帧/命令原始值；B=机制推断。

## 0. 结论（先给答案）

1. **卡面第 1 条的表已复述，目标可达性不成立**：按 #355 FCEUX 腿，Rust 38 inc vs
   FCEUX 34（f1–f60），R-only `[2,5,6,13,20,28]`、F-only `[17,18]`；但当前树首 GE
   读的是 **187**、FCEUX **184**，差 **3**，不是 #338 的 +11。卡面「f468 8B=0」在当前
   FCEUX 腿也是过期读数：实测 f467 5B（`$0405`）+ f468 3B，不是 8B。
2. **只改 boot/title 等待计数无法同时满足「首 GE=184」与「首分歧不回落到 f467」**：
   唯一直接可试的「门队列存在就不自增」变体（把 `title_chain_iter` 限定去掉）会让
   boot 迭代推进错乱——本 h3 调度下首次 MR=3 从 f796 不变但 `$2D` 掉到 12，
   f466/467/468 读 194/195/196，整条 boot 序列崩掉（§1）。
3. **当前树首分歧已经在 f467，卡面「不得早于 f1861」的前提在改动前就不成立**：
   #356 实跑 `replay --frames 2400 --start 28` = f467 `$0405` 5B、1917/2362。
   这是 FCEUX 主基准切换后的现状，不是本卡改出来的。
4. 按卡面第 4 条按否证交：给三类差（同帧/换锚/不可对齐）与最小代价，不放宽判据、
   不改测试、不加特判。

## 0.1 「重算并贴表」（第 1 条）：关键分歧行

完整 60 行见 #355 的 `analysis/verify/355/boot_f1_60.tsv`
（sha256 `8da38cec3f1b9159287d7a30911a83f312d3e7b7d13ec6e77626d16a98acbc4a`）；
本卡只列分歧行，数据与 `analysis/verify/357/boot_f1_60_rows.tsv` 逐字节一致
（`$2D` 为两位十六进制字节，**不是十进制**）：

| f | FCEUX `$2D` | Rust `$2D` | F inc | R inc | F C0BC | R loop |
|---|---|---|---|---|---|---|
| 2 | FF | 01 | 0 | 1 | 0 | 1 |
| 5 | FF | 02 | 0 | 1 | 0 | 1 |
| 6 | FF | 03 | 0 | 1 | 0 | 1 |
| 13 | FF | 04 | 0 | 1 | 0 | 1 |
| 17 | 00 | 04 | 1 | 0 | 0 | 1 |
| 18 | 01 | 04 | 1 | 0 | 1 | 1 |
| 20 | 01 | 05 | 0 | 1 | 0 | 1 |
| 28 | 01 | 06 | 0 | 1 | 0 | 1 |
| 30 | 03 | 08 | 1 | 1 | 1 | 1 |
| 60 | 21 | 26 | 1 | 1 | 1 | 1 |

重算结论（与 #355 `counts.json` 一致）：f1–60 内 Rust 38 次、FCEUX 34 次自增；
R-only `[2,5,6,13,20,28]`、F-only `[17,18]`；f60 末 Rust `$2D=0x26`、FCEUX `0x21`。

## 1. 实验：门队列延后自增（A 级读数）

改 `crates/legacy-core/src/frame/tick.rs`：

```rust
// 原：if title_chain_iter && !mem.iter_gates.is_empty() {
if !mem.iter_gates.is_empty() {
    mem.iter_span_fc = true;
} else if !mem.title_no_return && !mem.fc_inced_this_tick { /* 尾 inc */ }
```

跑 h3 调度 800 帧（`/tmp/h3_357.sched`，与 #354 同形）：

| 帧 | 基线（HEAD） | 变体 |
|---|---|---|
| f466 `$2D` | 195 | **194** |
| f467 `$2D` | 196 | **195** |
| f468 `$2D` | 197 | **196** |
| 首次 MR=3 | f796 | f796 |
| f796 `$2D` | 187（首 GE 读数，见 #355） | 12（变体，丢计） |
| f800 `$0441` | 189（#350 §2） | 未取（boot 序列已错） |

变体只把「等待拍」的自增延后，但 `iter_span_fc` 的收口在没有 engine span 的 boot
迭代里不会兑现（`end_of_tick_gate` 的排空分支条件不满足），导致 `$2D` 大量丢计。
**结论：该变体不是可用杠杆**，已在工作树回滚（`tick.rs` 与 HEAD 一致）。

## 2. 卡面目标的可达性逐项

| 目标 | 现状 | 只改等待计数的可达性 |
|---|---|---|
| 首 GE `$2D`=184 | #355 FCEUX=184、Rust=187（差3） | 需要「少计 3 次且首 GE 后移 1 帧」同时发生；丢计必须发生在首 GE 之前的 wait 拍，而 f17/f18 是 FCEUX-only inc（Rust 反而少计），单侧改动会把两个方向混在一起 |
| f468 8B=0 | 当前 FCEUX 腿 f467 5B + f468 3B | f467 5B 是首 GE 前一拍（`$0405`），f468 3B 是 `$0415/$0425/$0435` 面；8B 是 Mesen 旧窗口读数 |
| TAS2400 首分歧 ≥f1861 | **当前=f467 5B** | 该前提在改动前已不成立；任何 boot 相位改动只会更早或持平，不可能回到 f1861 |

## 3. 三类差（#355 表）

| 类 | 帧段 | 证据 | 结论 |
|---|---|---|---|
| 同帧可对齐 | 首 GE 之后 | 以首 GE 为迭代 0，差 +3 | 可用事件锚比较 |
| 换锚 | f17–首 GE 前 | F SamusInit f30 vs Rust f28；f17/f18 F-only inc | 不能按帧号对齐，只能按 MoreInit/SamusInit/SamIntro 状态锚 |
| 不可对齐 | f1–f16 | FCEUX `$2D=FF` 且无 C0BC 到 f14；Rust 从 f1 起迭代 | 只能把 f17 作为首个可比较点 |

## 4. 最小代价

- 要真正对齐，需要把 boot 的「迭代完成才 inc」做成与 title 链同构的 span 模型
  （`iter_span_fc` 在 boot 迭代里也要有确定性收口），这超出「只改等待计数」；
  且会改变 f17–f30 的时序（#355 显示两腿节奏不同），需重跑 L4/TAS/敌人槽。
- 若只做「首 GE 前丢 3 次 inc」，f467 的 `$0405` 差异不会消失（#354 已实测把首分歧
  推到 f467），反而掩盖 boot 节奏差；按第 4 条不采用。

## 5. 基线（当前 HEAD，未改代码）

| 项 | 读数 | 命令 |
|---|---|---|
| TAS2400 首分歧 | f467 `$0405` 5B（emu0/rust64），1917/2362 | `tas_replay_diff.py replay --frames 2400 --start 28` |
| f468 | 3B | 同 report.json |
| L4 FCEUX | 22/150/172，blocked0 | `l4_fceux_judge.py` |
| 音频 | 三断言 PASS | `tools/audio_gate.sh` |
| check | PASS24/0/3/1 | `gates/cli.py check` |

## 6. 边界

- 本卡未改 `tick.rs`/`engine.rs`/`title/`，只做实验并回滚；`git diff crates/` 为空。
- 未重跑 FCEUX 真影片（用 #355 的 `boot_f1_60.tsv` 与 #356 的 2400 报告）。
- 未改判据、未放宽断言、未加白名单/帧号特判。

## 7. 复跑

```bash
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/r357 --allow-rust-missing --start 28
python3 tools/l4_fceux_judge.py --out /tmp/l4_357.json
python3 gates/cli.py check
```
