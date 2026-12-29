# boot 迭代计数落地：可实现，但与既有金值互斥（#344 否证）

**结论**：卡面主判据（首 GE `$2D`=184、f468 8B 消失、`$0410/$0411`=00/00）**已实测可达**，
但落地后必定打穿一个既有金值测试，而该测试不在本卡写面：

- 方案 A「首 GE 帧纪元对齐」（`FIRST_ENGINE_FRAME_COUNT=184`，只在首次 `MainRoutine==3` 迭代写一次）：
  480 帧 FC=184/185/186、f468 8B=0；**card E PASS**；但 `h3_enemy_slot_anchor`
  FAIL（Ens4.x=190 vs 金值 189，差 1px）⇒ `check` 无法 PASS24。
- 方案 B「boot 前导 11 次迭代不自增」：480 帧 FC 同 184/185/186、f468 8B=0；
  **card E FAIL**（f350 Timer3 19 vs 18）⇒ 同样打穿金值。

两个金值测试（`card_e_animi_anchor`、`h3_enemy_slot_anchor`）都是 Mesen 相位基线产物；
FC 纪元一变，`F3AA` bit6 槽相位与 `F351` 调用/槽序下游整体挪 1 拍。换 FCEUX 主基准
（#318/#342）后它们尚未重录——这是 #344 的真正前置缺口，不是实现技巧问题。

## 实测

| 项 | clean HEAD | 方案 A | 方案 B |
|---|---|---|---|
| 首 GE `$2D`（f466） | 195 | **184** | **184** |
| emu468↔rust467 页差 | 8B | **0B** | **0B** |
| `$0410/$0411` | 00/00 | 00/00 | 00/00 |
| card E f350 Timer3 | PASS | PASS | **FAIL(19≠18)** |
| h3 anchor Ens4.x | PASS | **FAIL(190≠189)** | 未测（同机理预计 FAIL） |
| 2400 FCEUX anchor diverged | 1917/2362 | 1920/2362 | 1920/2362 |
| L4 FCEUX judge match | 19/172 | 19/172 | 20/172 |

- 复跑：`replay --frames 480 --emu fceux --allow-rust-missing`；
  `tools/fceux_compare.py --start 28`；`cargo test -p legacy-core --test card_e_animi_anchor`；
  `cargo test -p legacy-core --test h3_enemy_slot_anchor`；
  `tools/l4_diff_run.py run-all --skip-emu --allow-dirty` + `tools/l4_fceux_judge.py`。
- 方案 A 补丁留在 `analysis/verify/344/engine-fc-epoch.patch`（analysis/ 被 .gitignore，不入库）。

## 缺口与下一步

1. 重录 `card_e_animi_anchor`、`h3_enemy_slot_anchor` 金值到 FCEUX 相位（新卡，写面含
   `crates/legacy-core/tests/`），或在 #344 扩写面授权改金值——二选一后本卡可实现并 PASS24。
2. 2400/6000 的 diverged +3/+6 需在槽相位修复后逐帧归因（#327/#328）。
3. 未做：FCEUX 的 h3 对照（当前 h3 只有 Mesen 金值）；建议重录时同时给两腿。
