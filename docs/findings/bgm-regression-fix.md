# 首区 BGM 回归：实现前置是否成立（#551）

## 0. 结论

**本卡不能按「实现 #547 最小变更」交付**：#547 §0 明确写「本卡不能给出改哪一行的实现
规格」，§3 要求先有一个可复算的「好」锚点（人工确认的提交 / 同窗口 ROM WAV / 运行时
曲头对照）才允许写改动；三者当前都不存在。本卡给出的是**可复算的先红证据**与两条收口请求。

## 1. 先红（A 级，同输入逐帧比较）

输入：`/tmp/lt1200.script`（由整片 inputlog 前 1200 行生成）。

```sh
# ROM：FCEUX 2.2.3 + registerwrite($4000-$4017) → /tmp/apu_fceux.tsv（帧 地址 值）
# Rust：
./target/release/game-shell-pc --headless --script /tmp/lt1200.script \
  --frames 1200 --audio-log /tmp/r551.jsonl --audio-dump /tmp/r551.wav
```

逐帧比较 `$4000-$400F`（合成写；`$4011/$4014-$4017` 不计）：

| 项 | 读数 |
|---|---|
| 首写 `$4000` 帧 | ROM **f31**（值 `0x40`）；Rust **f1**（`0x4000=0xB8`、`0x4004=0xF6`） |
| f8 | ROM 仅有 `$4011/$4015`；Rust 已写 `$4000/$4004` |
| f8–1200 写序列完全相同帧 | **51 / 1193** |
| 60s WAV | sha `d0adedfb…`（#545 同值，未见音频代码改动） |

## 2. 规格为什么要求先有锚点

- #547 §2：ROM 与 Rust 在 1200 帧内 **0/1200 帧写序列相同**，只能证明「不等」，不能证明
  哪边是目标旋律；比 `$4000` duty 也不足以判旋律。
- #547 §0：`SongHeaderOffsetTable` 存的是字节偏移、资产包 `song_headers()` 按曲号重组，
  #530 的 `idx*13` 方向正确；把 130 当行号才读到 End 曲头。**回滚 #530 不是修复。**
- #547 §3：没有「人工确认的好提交 / ROM 同窗口 WAV / 运行时曲头对照」之一，任何最小变更
  都会重演 #528/#530 的「用自洽单测证明自己，但无法证明恢复听感」。

## 3. 两条收口请求（请 PMO 裁）

- **甲（推荐）**：给出一个锚点——Human 确认「当时首区 BGM 正确」的 commit，或该 commit
  同窗口的 WAV/曲头；我按 #547 §4 的条件表实现相应最小变更，并以「恢复判据逐条命中」
  作为验收（含非首区 2 首不变）。
- **乙**：把卡改写为「以 ROM APU 写序列为机械目标」的实现卡。先红即 §1 的逐帧表；
  工作量在音乐引擎语义（通道调度/包络/音符流），不是一行改动，属新卡。

## 4. 边界与回归

本卡未改 `crates/`（采集默认关、无 env 钩子）；`gates/cli.py check` PASS25/0/3/1。

## 4. 首写帧定界（#551 rev3；PMO seq6 第 1 条）

- Rust 的脉冲写来自每帧 NMI 的声引擎链：`crates/legacy-core/src/frame/nmi.rs:191` 把 `MUSIC_INIT=$0643` 注册进 `SOUND_CYCLES`；`frame/nmi.rs:615-626` 的测试固定了「`MUSIC_INIT` 是链项、`B2B6` 默认续」。
- 当 `$065E`（music init index，`mem.music_init_index()`）非 0 时，`crates/legacy-core/src/sound/hook.rs:284` 取 `idx` 并在 `:295` 调 `initialize_music`；`initialize_music` 的写序（`sound/mod.rs:843`）就是 f4 起那串 `$4000` 包络的来源。
- ROM 侧：f31 才首次写 `$4000`（`0x40`），f4–f30 只有 `$4011/$4015`；即 ROM 的 `SoundInit`/首曲启动在 f31 附近，而 Rust 在 boot 的 f4 已让 `$065E` 生效。
- 结论：首写帧差来自「`$065E` 在 boot 段被提前置位 + 声引擎每帧即派发」，不是 `#547 §4` 的曲头换算；最小修复方向=让 boot 段不派发音乐（或 `$065E` 生效推迟到 f31），不动曲目/包络。

## 5. 对照工具（`tools/apu_write_diff.py`）

命令（同输入 1200 帧）：

```
python3 tools/apu_write_diff.py --fceux /tmp/apu_fceux.tsv --rust /tmp/r551.jsonl --start 1 --end 1200 --json /tmp/apu_diff_1200.json
```

本次读数：

- 帧窗 1..1200，比较 1200 帧，`$4000-$400F` **写序列完全相同 54 帧**。
- **首差 f4**：emu 无 APU 写；Rust 写 20 条（`$4000=16/$4004=16/$400C=16` 初始化 + `180/250` 音高 + `$4001/$4002/$4003` 等）。
- ROM 的首条记录在 f8（`$4014/$4016`，DMA/帧计数，**不是 APU 音乐寄存器**）；`$4000` 首写在 **f31=0x40**。f4–f30 ROM 无 `$4000-$400F` 写。

工具判定只看「同帧写序列是否逐条相同」，不含任何音乐语义；详情 JSON 含逐帧两侧序列。

## 6. 根因调用点（A 级，探针实证；2026-12-12 追加）

探针（已撤回，工作树干净）在 `crates/legacy-core/src/sound/mod.rs::initialize_sound_addresses` 与
`initialize_music` 各加一行打印，20 帧实跑得到：

```
init_addrs
init_music flags=10 header=[17,00,F0,02,05,B9,B0,00,B0,76,B0,15,B1]
```

- 调用链：`sound/hook.rs:255-295` 的音乐 init 臂 → `initialize_sound_addresses()` → `initialize_music()`；
  触发旗 `$0685` 在 boot 段已置（`flags=0x10`）。
- 传入曲头首字节 **`0x17`**（End/坏曲头族，与 #530 的坏读形态同族）；随后每帧 `music_loop` 以该数据推进。
- 结论：boot 段不只在 f4 出声，而且**用的不是可奏曲头**——这是「首区 BGM 错」的直接机制。

**量化实验（已回滚）**：在 init 臂入口加 `if mem.main_routine() == 0 { return; }` 后
（`crates/legacy-core/src/sound/hook.rs`，`git checkout` 已撤）：

| 量 | HEAD | 实验 |
|---|---|---|
| 首个 `$4000` 写 | f4（值 16） | **f28**（值 16） |
| ROM 首个 `$4000` 写 | f31（0x40） | f31（0x40） |
| 差 | 27 帧 | **3 帧** |

停在 f28 的原因：boot 的 MainRoutine 在 f19 起已是 2/8、f28 前后进入 title 初始化，init 臂随即被触发；
要再后移 3 帧必须改 title 初始化相位（不在本卡写面）。

回滚后 `git status` 无 `crates/` 改动；`check` PASS25/0/3/1。
