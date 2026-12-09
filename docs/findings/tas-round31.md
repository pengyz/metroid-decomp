# 相位配置档 v3：clamp 尾迹 + 垂直步进拍（#478）

## 1. 交付

- `tools/phase_profiles/crawler-phase-v3.json`：`boot_prefix`(1–470) + `crawler_move_gate_phase`(predicate 471–500) + `post_crawler_clamp_phase`(clamp_tail) + `crawler_vertical_beat_phase`(beat)。
- `tools/tas_replay_diff.py`：
  - `PHASE_CATEGORIES` 注册 `post_crawler_clamp_phase`、`crawler_vertical_beat_phase`；
  - `clamp_tail`：扫描窗内先找「整页重新相等」的停止帧（`max_frames` 上限），并要求窗内出现锚事件（Rust 侧 `slot4.x == 200`），然后吸收 `[start, stop)` 内的差异帧；锚/停止点都不是裸帧号。
  - `beat`：从游标起，若 `f..f+beat_len-1` 内差异地址 ⊆ 槽 4/5 的 `y,x`、每处 `|d| ≤ max_delta`、Rust 侧该槽 `type=5/status=2`、且第 `beat_len` 帧整页相等，则吸收 `f..f+beat_len-2`；否则停止。
  - 加载期校验：`clamp_tail.anchor/max_frames`、`beat.slots/beat_len/max_delta∈1..2`。
- `tools/tests/test_phase_profile.py`：+6 条（clamp 正例/无收敛不吸收、beat 正例/非 y-x 字段拒绝/拍末不相等拒绝、beat max_delta 校验），共 17 passed。

## 2. 2400 帧读数（`--emu fceux --start 1`，profile v3）

| 口径 | effective first | 吸收 | 规则命中 |
|---|---|---|---|
| 默认（无 profile） | f1 `$0404` 128B | — | — |
| `crawler-phase-v3`（beat `max_delta=1`，卡面口径） | **f491 `$0440` 1B（emu 45 / rust 44）** | 22 | boot 7 + crawler 9 + clamp 6 + beat 0 |
| 敏感性：同一 profile 但 beat `max_delta=2`（/tmp，不入库） | **f515 `$0440` 1B（emu 63 / rust 62）** | 43 | boot 7 + crawler 9 + clamp 6 + beat 21 |

吸收清单（v3 严格版）：`1,3,27,467,468,469,470`（boot）、`471,473,474,475,476,477,478,479,481`（crawler predicate）、`484,485,486,487,488,489`（clamp）。

## 3. 为什么 beat 在严格口径下命中 0

#477 的判据说「8 帧拍内每帧 |d|≤1」，但同一份 dump 里 **f494 槽 5 的 `$0450` 是 emu 46 / rust 48（2px）**；因此 `491..497` 这一拍按 1px 严格判定不成立，`491` 保持为首分歧。放宽到 ≤2 时三拍（491–497 / 499–505 / 507–513）全部闭合（拍末 f498/f506/f514 整页相等），首分歧后移到 f515。

结论：**beat 类别实现可用，但 #477 的「每帧 ≤1px」在本 run 数据上不成立**（A 级：f494 `$0450` 46/48）。是否把 beat 的 `max_delta` 定为 2 需 PMO 裁定；本卡按卡面口径用 1，另给 2 的敏感性读数。

## 4. 负例

- clamp 端正例吸收到「整页相等」；无相等帧（或超过 `max_frames`）不吸收（单测）。
- beat 含非 `y/x` 字段（如 `$0445`）→ 不吸收；拍末不相等 → 不吸收；非 Crawler 槽 → 不吸收。

## 5. 边界与局限

- `crates/` 零改动；默认口径 `report.json` sha256=`ea29c6b6…b872bc` 与 #473 一致；`check` PASS25/0/3/1。
- 类型/状态只读 Rust 侧 `EnsExtra`（`$6AF4-$6BF3`）；FCEUX 不采该面，emu 侧依据 #474 离架 dump（B 级）。
- 只验 2400 帧；整片另批。
