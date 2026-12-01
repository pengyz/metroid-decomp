# TAS 判等轴切到「更新」：忽略 lag（#254）

日期：2026-12-01。上游：#150（`--axis updates` 工具侧近似）、#199/#208（运行时 lag 表）。
口径来源：Human 裁定「对拍照开源项目（SuperMetroidDecomp）方案、忽略 lag」。

## 1. 口径

- `tools/tas_replay_diff.py --axis` 的**默认值改为 `updates`**：只比 inputlog 输入字变更帧，
  无输入变化帧（含 lag 帧）不计入差异，报告里显式记 `axis_skipped_no_input_frames` 与
  `axis: "updates"`，不静默。
- `--axis frames` 保留可用（旧口径不删）。
- lag 的识别只来自 emu 侧实测（Mesen/FCEUX 停顿帧），工具不再默认注入任何 Rust 侧 lag 模型。

## 2. 2400 帧同片双轴对比

同一 movie、同一 HEAD、不注入 lag 表（不传 `--lag-oracle`）：

```
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/axu2400 --allow-rust-missing            # 默认 axis=updates
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 2400 --out /tmp/axf2400 --allow-rust-missing --axis frames
```

| 轴 | 首分歧 | 差异帧 / 比较帧 | 报告 |
|---|---|---|---|
| frames（旧） | f1861 `$0401` 8B（emu110 / rust109） | 536 / 2368 | `/tmp/axf2400/report.json` |
| **updates（新默认）** | **f1864 `$0401` 7B（emu109 / rust108）** | **20 / 63** | `/tmp/axu2400/report.json` |

- 差异帧 536 → 20：被跳过的 516 帧是「本帧没有输入变化」的帧（lag 帧在其中），
  不再参与判等，符合开源项目的 update 轴口径。
- 首分歧 1861 → 1864：f1861 的差异出现在一个**无输入变化的帧**上（被 updates 轴跳过），
  到 f1864 的输入变化帧才落到同一字段 `$0401`（`$0401` 同时被键边界更新与本帧更新写）。
- f1904 `$0431` 4B 是**注入 lag 表后**才出现的次生首分歧（#199/#208 的观测口径）；
  本卡不注入 lag，因此「忽略 lag 后首分歧离开 f1904」在本口径下成立，剩余 f1864 `$0401`
  属于内容差（与 #174 记录的 8 字节族同一族），不是 lag 假象。

## 3. 运行时 lag 表接线处置：保留 + 默认关（观测用）

三选一取「保留为观测」：

- `crates/game-core/src/frame/lag_oracle_table.rs` 保留（生成文件，禁手改；生成命令见文件头）。
- `Engine.lag_oracle` 字段默认 `None`，只有显式调用 `enable_lag_oracle()`（或测试用
  `set_lag_oracle_for_test`）才启用；TAS 对拍默认不启用。
- 不会出现「帧轴与更新轴两套判据并存造成假绿」：两轴都写在报告 `input.axis` 里，
  同一份报告只有一种判等轴；lag 表仅作观测/诊断（`rust_screenshot` sidecar 校验仍用它）。

## 4. 回归

- `python3 gates/cli.py check`：PASS24 / 0 / 3 / 1。
- 2400 帧两次 run 均 `rc=0`；updates 轴报告 `axis: "updates"`、比较 63 帧、差异 20 帧。
- `--axis frames` 仍可用（`/tmp/axf2400` 正常产出 536/2368）。
- #252（BGM 请求位）与 #249（实时音频延迟）不涉及本工具判等轴，无倒退。

## 5. 边界

- 改动仅 `tools/tas_replay_diff.py`（`--axis` 默认值/帮助文案）与本文档。
- `crates/` 未改（lag 表接线本来就是默认关，本次只把它写成口径，没有新增开关代码）。
- 不改判据阈值、不碰 #252 写面、无 env 钩子。
