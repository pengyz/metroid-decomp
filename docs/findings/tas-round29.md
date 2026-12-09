# boot-prefix profile v2：事件锚边界与 f471 验证

> 任务 #473。落地 #471 的 v2 事件锚并复验；`crates/` 零改动；不改判定口径与阈值。

## 1. 配置档 v2

`tools/phase_profiles/boot-prefix.json`：

- `window`：`[1, 470]`（原 `[1, 466]`）。
- `anchor`：`event=first_slot_data05_write`、`leg=fceux`、`event_frame_observed=468`、`plus_frames=2`、`end_frame_resolved=470`，并写 `why_not_466` 与 `re_measure_if`。
- 依据：#471 §2.3/§4——466 只覆盖 f1/f3/f27；f467–f470 是同一 boot 相位差的槽位追赶（`x5` emu/rust 5C/5C…5D/5E），f471 才同为 5E、f472 整页 0B。
- `expected_absorbed=7`。

工具侧未改：`window` 仍是唯一执行字段，`anchor` 作为可复算的声明式元数据（加载器忽略未知键）。

## 2. 2400 帧（`--start 1`）

```bash
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 1 --emu fceux --out analysis/verify/473v2/def2400 --allow-rust-missing
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --start 1 --emu fceux --out analysis/verify/473v2/prof2400 --allow-rust-missing --profile boot-prefix
```

| 跑法 | 首分歧 | 被吸收 |
|---|---|---|
| default | f1 `$0404` 128B（emu FF / rust 00） | — |
| `--profile boot-prefix` | **f471 `$0441` 1B（emu 0xBE / rust 0xBF）** | `[1,3,27,467,468,469,470]`（7 项） |

- default report sha `ea29c6b6c24aa1d1808cbe04d0b98bacd778085989ddb2093d135e70b4b872bc` = #470 基线 default 的同 sha ⇒ 默认口径未变（默认路径不读 profile 文件）。
- profile report sha `e903267b532b8ba9b1b4c69e9b514e1703108b1beaf156b80e41a3988f254f17`。
- #471 P1/P2 成立。

## 3. 整片 120540

| 跑法 | 首分歧 | diverge | compared | 报告 sha |
|---|---|---:|---:|---|
| default（无 profile） | f1 `$0404` 128B | 119892 | 120347 | `5223b79f16d0714d6699d401769a0972a5d8c370a1ce88e459a38fc8c1641329` |
| `--profile boot-prefix` | **effective f471 `$0441` 1B（BE/BF）** | 119892 | 120347 | `db0b799fb050a37e694f187b9ed4eacd0778e1d5aaf68710de29a515fecb6ccc` |

- profile 段 `rules=[('boot_prefix',[1,470],7)]`，absorbed=`[1,3,27,467,468,469,470]`，与 2400 帧一致。
- 整片默认首分歧是 **f1 `$0404` 128B**，与 2400 默认一致。

## 4. 口径更正（#472）

#472 报告里「default 首分歧 f467 5B」其实是 profile 生效后的 **effective** 值：`report.json` 的 `compare.first_divergence` 在带 profile 时被 effective 覆盖，且当时 profile 窗止 466、effective 恰为 f467，两者同值造成误标。**不带 profile 的默认首分歧是 f1 `$0404` 128B。** 本文以实测为准；#472 的 effective 读数本身无效（窗止 466 时 effective=f467，与本文 v2 的 f471 不矛盾）。

## 5. 否证记录：#471 P3 不成立

#471 P3 预测「f471 之后下一个差异不早于 f483」。实测（整片 profile 报告）：

- f472 两边整页相等；
- **f473 即出现 1B：`$0441` emu `0xC0` / rust `0xBF`**；
- f474 起继续。

即 f471 只是「boot 尾迹被吸收的末端」，不是「两侧差异结束」。v2 的 `window=[1,470]` 只声明被吸收的相位窗，不声称此后一致；P3 的「不早于 f483」应删除或改为「f472 整页相等，f473 起恢复常规分歧」。

## 6. 边界

- 写面：`tools/phase_profiles/boot-prefix.json`、本文件；`crates/` 零改动。
- `pytest tools/tests/test_phase_profile.py` 7 passed（含逻辑相位拒跑）；`python3 gates/cli.py check` PASS25/0/3/1。
- 证据：`analysis/verify/473v2/{def2400,prof2400,full,full-default}/report.json` 与 `.log`。
