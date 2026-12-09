# TAS 相位配置档：crawler_move_gate_phase（#475）

## 1. 交付

- `tools/phase_profiles/crawler-move-gate.json`：`boot_prefix`（事件锚 window 1–470，沿用 #473）+ 新类别 `crawler_move_gate_phase`（逐帧谓词，window 471–500）。
- `tools/tas_replay_diff.py`：
  - `PHASE_CATEGORIES` 注册 `crawler_move_gate_phase`；
  - `load_phase_profile` 校验 predicate 字段：`slots`、`field_offset`、`max_delta ∈ 1..2`、`x_limit`、`type_value`/`status_value`；`require_convergence=false` 直接拒跑；
  - `_predicate_absorb`：逐帧判定 + 收敛证据检查；`rust_frames` 额外携带 `$6AF4-$6BF3` 的 `EnsExtra` 面（只在谓词需要时使用）。
- `tools/tests/test_phase_profile.py`：新增 5 条（正例吸收到非 x 差、非 Crawler 槽拒绝、dx 超限拒绝、无收敛拒绝、max_delta>2 拒绝）。

## 2. 谓词语义（不可放宽）

一帧被吸收，必须同时满足：

1. 该帧差异地址 ⊆ `{0x0400 + 16*slot + 1}`（`slot ∈ {4,5}`，即 Crawler 的 `x`）；
2. 每个命中槽 `|emu.x - rust.x| ≤ 2`，且两侧 `x < 200`；
3. Rust 侧该槽 `EnsExtra.type=5`（Crawler）且 `status=2`；
4. **收敛证据**：窗口内更晚的某一帧，这些槽位的 x 在两腿完全相等（不是永不收敛的漂移）。

一旦出现非 x 字段（例：f484 的 `$0405/$0415/$0425/$0435/$0440/$0445/$044A`），谓词为假，吸收停止。

## 3. 实测（2400 帧，`--emu fceux --start 1`）

| 口径 | 首分歧 | 差异 | 比较帧 | 吸收帧 |
|---|---|---|---|---|
| 默认（无 `--profile`） | f1 `$0404` 128B | 1920 | 2375 | — |
| `--profile crawler-move-gate` | **f484 `$0405` 10B（emu 0x40 / rust 0x00）** | 1920 | 2375 | 16（boot 7 + crawler 9） |

默认口径 `report.json` sha256 = `ea29c6b6c24aa1d1808cbe04d0b98bacd778085989ddb2093d135e70b4b872bc`（与 #473 基线相同，默认行为零变化）。

吸收帧：`[1,3,27,467,468,469,470]`（boot_prefix）+ `[471,473,474,475,476,477,478,479,481]`（crawler predicate）。

## 4. 2px 的合法性（收敛证据）

- f475/f476/f477 槽 5 的 x 差为 **2px**（emu 96→96→97 vs rust 98→99→100），其余帧 1px；这与 `07:F852` 同一条移动门在 FC 相位差下的跳步一致（不是两套规则）。
- 收敛帧：f472（x4 0xBF/0xBF、x5 0x5F/0x5F）、f480（0xC5/0xC5、0x65/0x65）、f490（0xC8/0xC8、0x68/0x68）两腿 x 完全相等。
- f481 在 f482/f483 无 Rust 状态行（`rust_missing`），其收敛证据取 f490；因此谓词窗口取到 500，而吸收只发生在 x 差帧。

## 5. 负例（必须报红）

1. **非 x 字段差**：f484 本身即负例——谓词判假，报告首分歧停在 f484 的 10B，不吸收。
2. **非 Crawler 槽的 x 差**：单测 `test_predicate_rejects_non_crawler_slot`（槽 4 type=4）→ 首分歧停在 f1。
3. 另两条：`dx=3` 拒绝、无收敛帧拒绝。

## 6. 局限（B 级）

- FCEUX capture 只采 `$0400-$04FF` + `$0014`，**emu 侧没有 EnsExtra.type/status**；谓词的 Crawler 判定只用 Rust 侧类型，emu 侧依据 #474 的离架 dump（同一帧槽 4/5 的 type=5/status=2）。本卡不扩 FCEUX capture（另卡）。
- 本卡只验 2400 帧；整片 120540 的 profile 复跑放第二批。
