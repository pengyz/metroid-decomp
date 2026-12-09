# 对拍第 35 轮：crawler 垂直步进拍 max_delta 从 1 改为 2（profile v3.1）

## §1 卡面与依据

- #480（`tsk_01M9DHM6H7H9Q7ETVT02DR`）：把 `crawler_vertical_beat_phase.max_delta` 从 1 改为 2，并在 profile 的 evidence 里写入 f494 的 A 级读数；复跑 2400 帧要求 effective first = **f515 `$0440` 1B（emu 63 / rust 62）**、吸收 43。
- 依据来自 #478 实测：**f494 `$0450` emu=46 / rust=48（2px）**，与 #477 的「每帧 ≤1px」冲突；按 PMO 裁定以数据为准把上限定为 2，收敛条件（拍末整页相等）不变。

## §2 改动

- `tools/phase_profiles/crawler-phase-v3.json`：`crawler_vertical_beat_phase.max_delta` 1→2；evidence 写入 f494 读数与 #478/#480 依据；`description` 标注 v3.1 语义。
- 加载期校验（既有）仍拒绝 `beat.max_delta` 不在 1..2 的 profile（`tools/tas_replay_diff.py:112-114`）。

## §3 2400 帧实测（`--inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 --start 1 --emu fceux --profile crawler-phase-v3`）

| 项 | 值 |
|---|---|
| effective first | **f515 `$0440` 1B（emu 63 / rust 62，offset 64）** |
| 吸收帧数 | **43**（boot_prefix 7 + crawler_move_gate 9 + post_crawler_clamp 6 + crawler_vertical_beat 21） |
| 比较帧 | 2375 |
| 默认口径 report.json sha256 | `ea29c6b6…b872bc`（与 #473 基线同值，默认路径不读 profile） |

`/tmp/r480/report.json`（profile）、`/tmp/r480d/report.json`（默认）为本轮产物。

## §4 负例与回归

- `tools/tests/test_phase_profile.py`：**17 passed**；含非 y/x 字段报红、拍末不收敛报红、非 Crawler 槽不吸收、`max_delta>2` 拒跑（加载期 `ProfileError`）。
- `gates/cli.py check`：PASS25/0/3/1（本轮提交后复跑）。

## §5 边界

- 写面：`tools/phase_profiles/` + `docs/findings/tas-round32.md`；`crates/` 零改动；不重跑整片。
- 未做：没有把 beat 的 `max_delta` 与 clamp 的 `max_frames` 之外的新参数引入；没有改默认轴行为。
