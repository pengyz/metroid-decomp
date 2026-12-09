# 整片有效对拍基线（boot-prefix profile × 120540 帧）

> 任务 #472。日期 2026-12-09。只用于建立「有效对拍」的第一份全片基线；不改判定口径与阈值。

## 1. 命令与产物

```bash
mkdir -p analysis/verify/473
time python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --emu fceux --frames 120540 \
  --out analysis/verify/473/full-profile \
  --allow-rust-missing --profile boot-prefix
```

- rc=0，墙钟 **4m05s**。
- 产物：`analysis/verify/473/full-profile/{report.json,report.md,rust.state.jsonl}`、`full-profile.log`。
- rust 输入 `rust.state.jsonl`（120347 行）与 FCEUX dump（120540 帧）同 run 生成，无跨 run 混用。
- sha256：`report.json` `6a463d36f673b3de4a390946cec03d43c77f7357085c0b8ed4501fcc42dc4175`、`report.md` `5abe918e59f518957b0ac0e98cba95f48749807596aa146f60b9503b523c2876`。

## 2. default 段（无 profile）

| 项 | 值 |
|---|---|
| compared | 120347 |
| diverge_frames | 119892 |
| 首分歧 | **f467 `$0405` 5B**（emu `00` / rust `40`） |
| emu 缺帧 | 0 |
| rust 缺帧 | 193（逐条在 `report.json:/coverage/rust_missing`） |

## 3. effective 段（`--profile boot-prefix`）

| 项 | 值 |
|---|---|
| profile | `tools/phase_profiles/boot-prefix.json`（category `boot_prefix`，window 1–466） |
| absorbed | **`[1, 3, 27]`**（3 帧，逐条 `report.json:/compare/suppressed_phases`，含 frame/field/emu/rust/rule） |
| 吸收后 compared | 120347（吸收只影响首分歧判定，不减比较数） |
| 吸收后首分歧 | **f467 `$0405` 5B**（与 default 相同：吸收窗止于 466，边界另卡 #471） |
| 窗口内分歧 | 3（即 1/3/27，全部被吸收） |
| 窗口外分歧 | 119889 |

**有效对拍覆盖率** = 120347 / 120540 = **99.84%**。该数只证明「帧跑过并参与比较」，不证明「对」；对错看首分歧与分歧帧。

## 4. L1 / L2

- **L1 = PASS-ENDING**（引 #442 的整片读数，`docs/findings/tas-fceux-wine.md:63`）：f120784 `AtEnding=1`、f121988 `EndingType=5`、f122565 `IsCredits=1`、f122700 仍 `5/1/1`。旧 `FAIL-UNREACHED` 是截在 f120540 的读数。
- **L2 = L2-DEGRADED，无外部真值**（规格 §5）：本机拿不到逐帧外部 RAM/savestate；只做内部一致性抽检。本次对 120347 帧按 2000 帧步长抽 61 点，`GameMode/MainRoutine` 全部落在 ROM 合法相位 `(1,4)` 标题/credits、`(0,3)` 游戏、`(0,8)` boot、`(1,0)` 上电；无越界组合。

## 5. 与 2400 帧读数交叉核对

- 与本卡 checklist 一致：default 首分歧 **f467 `$0405` 5B**；effective 首分歧按 profile 现状 = **f467**（边界待 #471）。
- 2400 帧专用读数（`--frames 2400`）与全片在此 run 上同值；早前出现过的「2400 default 首分歧 f1 `$0404` 128B」来自另一次带 `--start 1` 的判等面，不是本命令口径。

## 6. 边界与下一步

- `crates/` 零改动；本卡只产报告与文档。
- 分歧主体（119889 帧窗口外）是 **#471 的边界问题**：profile 窗止于 466，f467 起的相位差未被吸收；#471 决定是否扩窗/加规则后重跑本命令。
- 本基线用于后续每次核心改动的「有效对拍」对照：default 与 effective 两段必须同报，不得只报 effective。
