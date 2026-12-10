# #471 相位配置档边界：f467 `$0405` 归属与 boot_prefix 事件锚

Status: 规格建议（只读；不改基线）
Scope: 只写本文件；`crates/`、`tools/`、`data/status/` 零改动。
HEAD: `8c994c79 feat(tools): 对拍相位配置档`（工作树另有 #466/#469 两份未跟踪文档）
Runner: FCEUX-wine 2.2.3 腿 + 当前 `target/debug/rust_screenshot`，输入 `movies/lordtom-metroid-100p.inputlog`。（#471：profile 窗边界定界）

## §0 结论

1. **f467 不是独立逻辑事件，而是 boot 相位差的第一个可见帧**。它的 5B 是
   `Ens[0..5].data05` 首次写入的相位差：Rust 的第一次 GameEngine/F345 比 FCEUX 早，
   所以 Rust 在 f467 已有 `F3AA` 写入，FCEUX 到 f468 才第一次写。
2. **当前 boot_prefix 窗口 `[1,466]` 太短**：它只吸收了 f1/f3/f27，f467 仍在窗外。
   按事件锚 v2 扩到 `[1,470]`，2400 帧与整片的 effective first 都应右移到
   **f471 `$0441` 1B**（emu `0xBE` / rust `0xBF`）。
3. 该判断可证伪：若 v2 应用后 `--profile` 的 effective first 仍是 f467，或不是 f471，
   则本文件的 A 归属/锚点不成立，按 §5 记录，不改阈值。

## §1 复现与读数

命令（`--start 1` 必须显式；默认 `--start 28` 会裁掉 boot 帧，不能当 f467 证据）：

```bash
# 2400 帧，默认
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --start 1 \
  --out /tmp/p471-def

# 2400 帧，带当前 boot_prefix
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --start 1 \
  --profile tools/phase_profiles/boot-prefix.json --out /tmp/p471-prof

# 整片（不给 --frames）
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --start 1 \
  --profile tools/phase_profiles/boot-prefix.json --out /tmp/p471-full
```

实测（2026-12-09，当前 HEAD）：

| 跑法 | compared | diverge | 首分歧（默认/effective） | 被吸收 |
|---|---:|---:|---|---|
| 2400 默认 | 2375 | 1920 | f1 `$0404` 128B（emu `FF` / rust `00`） | — |
| 2400 + boot_prefix | 2375 | 1920 | **f467 `$0405` 5B**（emu `00` / rust `40`） | f1 128B、f3 128B、f27 4B（absorbed=3） |
| 整片默认 | 120347 | 119892 | f1 `$0404` 128B | — |
| 整片 + boot_prefix | 120347 | 119892 | **f467 `$0405` 5B** | f1 128B、f3 128B、f27 4B（absorbed=3） |

报告：`/tmp/p471def/report.json`、`/tmp/p471prof/report.json`、`/tmp/p471fullprof/report.json`。
`report.json` 的 `compare.first_divergence` 在 `--profile` 下就是 effective 首分歧；
`compare.suppressed_phases` 是吸收清单。

## §2 f467 的 A 级归属

### 2.1 `$0405` 的语义与 ROM 写点

`$0400-$045F` 是 6 个敌人槽的 16B 结构，`$0405` = `Ens.0.data05`。
写点不是猜测，逐字节在 seed 中：

```text
reference/seed/metroid.asm:107927  bank07:F3AA  BD 05 04   LDA $0405,X
reference/seed/metroid.asm:107933  bank07:F3B4  45 2D      EOR $2D
reference/seed/metroid.asm:107938  bank07:F3BA  9D 05 04   STA $0405,X
reference/seed/metroid.asm:107939  bank07:F3BD  60         RTS
```

`$2D` 的 INC 在 `reference/seed/metroid.asm:100226  bank07:C0C5 E6 2D`。
调用链是 `C114(GoMainRoutine)→C92B(GameEngine)→CB29(UpdateWorld)→F345(UpdateAllEnemies)
→F351(UpdateEnemy)→F3AA`，所以 `F3AA` 读的是**本次 INC 前**的 `$2D`，
而判等面（Rust `state-out` / FCEUX `frameadvance` 之后）是整拍末值。
这一条也解释了为什么 `$0405` 的 bit6 与 FC 奇偶同相，但**不是公式错**。

### 2.2 多计与首 GE 相位

- `C0C5exec`（`07:C0C5` 实际执行次数）：f1–467 **FCEUX 441 / Rust 453**（多 12）；
- `net $2D`（逐帧末值差之和）：**441 / 452**（多 11，上电 FF→00 吞 1）；
- 首次 GameEngine：FCEUX **f467**（`$2D=184`）/ Rust **f465**（`$2D=195`）；
- 首 GE 首次 `F345` 计数（#397 的探针，当前帧相位未变）：f466 F0/R1，f467 F0/R1，f468 F1/R1。

于是 f467 的 5B 不是 `$0405` 槽位/表值/公式不同，而是：
Rust 已经跑到第 2 次 `F345` 并把 `data05` 的 bit6 落盘，FCEUX 还没跑第一次 `F345`。
f466 两侧页相等，是因为 Rust 的第一次 `F345` 还没让该槽可见（`F351` 对
status 1/2 且不可见的槽走 `F3A2` 的跳过分支），f467 槽第一次可见才写。
这是 boot 的引擎相位差（#449/#451 已证 `frame/` 内没有不破金值的零红杠杆），
不是 f467 这一帧的独立敌人逻辑。

### 2.3 f467–f472 的逐帧尾迹

`ens` 是 `$0400-$04FF`（256B）；`data05` 列按 slot0..5 顺序，`x5`=`$0451`，
`delay`=`$0459`，`diff` 是该帧 256B 的不等字节数：

| 帧 | emu data05 | rust data05 | x5 emu/rust | delay emu/rust | diff |
|---:|---|---|---|---:|---:|
| 466 | `00 00 00 00 00 00` | `00 00 00 00 00 00` | `5C/5C` | `01/01` | 0 |
| 467 | `00 00 00 00 00 00` | `40 00 40 00 42 1A` | `5C/5C` | `01/00` | **5** |
| 468 | `00 40 00 40 1A 42` | `00 40 00 40 1A 5A` | `5C/5D` | `01/00` | 3 |
| 469 | `40 00 40 00 5A 1A` | `40 00 40 00 5A 1A` | `5C/5E` | `00/00` | 2 |
| 470 | `00 40 00 40 1A 5A` | `00 40 00 40 1A 5A` | `5D/5E` | `00/00` | 2 |
| 471 | `40 00 40 00 5A 1A` | `40 00 40 00 5A 1A` | `5E/5E` | `00/00` | **1** |
| 472 | `00 40 00 40 1A 5A` | `00 40 00 40 1A 5A` | `5F/5F` | `00/00` | 0 |

f467 的具体 5B：`$0405 00/40`、`$0425 00/40`、`$0445 00/42`、`$0455 00/1A`、`$0459 01/00`。
f471 的 1B 是 `$0441`（slot4 x）`BE/BF`；f472 两侧整页 sha256 相同，说明 f471 是尾迹的最后 1 帧。

## §3 v2 事件锚规则（建议）

当前 `tools/phase_profiles/boot-prefix.json` 只有数字窗口，不能表达“为什么到 466 为止”。
建议 v2 把窗口末端改为事件锚（工具由承宇落，本卡只给规格）：

```json
{
  "version": 2,
  "rules": [
    {
      "category": "boot_prefix",
      "start": 1,
      "anchor": {
        "event": "first_slot_data05_write",
        "leg": "fceux",
        "plus_frames": 2,
        "event_frame_observed": 468,
        "end_frame_resolved": 470
      },
      "expected_absorbed": 4
    }
  ]
}
```

规则语义：

1. `event=first_slot_data05_write`：在 FCEUX 腿的 `$0400-$045F` 中，第一次出现任一
   `data05 != 0` 的帧。实测 f468（`$0455=42`、`$0451=5C`），不是写死的数字。
2. `plus_frames=2`：Rust 首次 GameEngine 比 FCEUX 早 2 帧（f465 vs f467），这 2 帧的
   槽位追赶一直延续到 f470。f469/f470 的 `x5` 仍差 2/1，f471 才同为 `5E`。
3. `start=1` 保持：f1/f3/f27 的 128B/128B/4B 仍是 boot 初始化拍，不能丢。
4. `expected_absorbed=4`：窗口 `[1,470]` 内共有 f1、f3、f27、f467、f468、f469、f470 中的
   不等帧；当前报告只显示 f1/f3/f27（其余还没被吸收），v2 后 `suppressed_phases`
   应为 7 项（若工具合并同类则按帧计 7）。

## §4 可证伪预测

| # | 预测 | 判否 |
|---|---|---|
| P1 | 应用 v2 后，2400 与整片的 effective first 都是 **f471 `$0441` 1B**（emu `BE` / rust `BF`） | 仍是 f467，或 first 不是 f471 ⇒ 锚点/归属错 |
| P2 | v2 的 `suppressed_phases` 包含 f467–f470 四帧（加上 f1/f3/f27 共 7 帧） | 只吸收 f1/f3/f27 ⇒ 工具没接入 anchor |
| P3 | f472 仍 0B，且 f471 之后的下一个差异不早于 f483（#450 的首属性差） | f471 被吞后右下移到 f472 ⇒ 说明 f471 也是 boot 尾迹，不是本卡宣称的边界 |

## §5 边界

- 本卡只读 + 只写本文件；没有改 `crates/`、`tools/`、`data/status/`、任何基线。
- 事件帧 f468、Rust 首 GE f465/FCEUX f467 来自本次报告与 #451；F345 计数来自 #397
  的 A 级探针，若后续 `frame/` 改动使首 GE 帧变化，`event_frame_observed` 必须重测。
- f467 的 5B 目前仍是已知偏差；本文件不声称它已被修复，只给“应吸收到 boot_prefix”的边界规则。
