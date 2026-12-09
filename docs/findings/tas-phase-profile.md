# 对拍相位配置档：声明式可跳过相位 + 有效对拍报告（#470）

> 目标：把 #463 的相位分类 + #464 的开关，升级成**声明式配置档**——先识别可跳过相位，
> 再按 profile 逐条吸收，报告里给出「有效对拍」读数；逻辑相位永不被吸收。

## 1. 配置档（`tools/phase_profiles/*.json`）

```json
{
  "name": "boot-prefix",
  "description": "只吸收 boot 前缀的相位差",
  "rules": [
    {"category": "boot_prefix",
     "evidence": "#463 §2 P1–P3 / docs/spec/phase-classification.md ...",
     "window": {"start": 1, "end": 466},
     "expected_absorbed": 0}
  ]
}
```

允许的类别：`boot_prefix` / `room_load` / `lag_compensation` / `capture_phase`；
`logical_phase` 与任何未知类别一律 `ProfileError` 拒跑（不做默认猜测）。每条规则必须有
`evidence`（可证伪依据，指向 #463 P1–P8 或 spec）与显式 `window`；`expected_absorbed` 可空。
窗口只允许整段（固定前缀需在 evidence 里写清理由），**不允许按具体帧号散点特判**。

## 2. 工具改动

- `tools/tas_replay_diff.py replay --profile <name|path>`：加载并校验 profile，逐条应用。
- `compare.profile`：字段只在传 profile 时出现；**未传时报告与改动前逐字节相同**
  （2400 帧实跑：`report.json` sha256 `ea29c6b6c24aa1d1808cbe04d0b98bacd778085989ddb2093d135e70b4b872bc`
  与 `git stash` 前一致）。
- 报告新增 `compare.effective`（profile 名、参与比较帧数、吸收帧数、吸收后首分歧、每条规则命中数）
  与 markdown「有效对拍（`effective`）」段；被吸收帧仍逐条列在 `suppressed_phases`，不静默跳过。

## 3. 实跑证据（2400 帧，FCEUX 腿，`--allow-rust-missing`）

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --emu fceux --frames 2400 \
  --out /tmp/p470def --allow-rust-missing
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --emu fceux --frames 2400 \
  --out /tmp/p470prof --allow-rust-missing --profile boot-prefix
```

| 口径 | 首分歧 | 吸收帧 | 说明 |
|---|---|---|---|
| 默认 | f1 `$0404` 128B（emu FF/rust 00） | — | 上电 RAM 初始化，非逻辑行为 |
| `boot-prefix` | **f467 `$0405` 5B**（emu 00/rust 40） | [1, 3, 27] | 吸收 3 帧 boot 前缀后，剩余首分歧回到已知 f467 |

两份报告在 `/tmp/p470def/report.json`、`/tmp/p470prof/report.json`（不进仓；命令可复跑）。

## 4. 边界

- 写面内只改 `tools/` 与本文档；`crates/` 零改动。
- 吸收类别以 #463 判定为准；若未来把某项判成逻辑相位，profile 命中只会拒跑，不会静默绿。
- 本卡不改 `data/status/baselines/`、不改判定阈值；`effective` 与默认段并列输出，调用方自行裁定。
