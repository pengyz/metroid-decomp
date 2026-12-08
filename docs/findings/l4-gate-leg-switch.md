# L4 判定腿切换：Mesen2 → FCEUX-wine / gen4（#455）

日期：2026-12-09　HEAD：`4f548975` + 本卡提交
承接：`#452`（gen4 参考重采）、`#445`（Mesen2 退役清单）、`docs/spec/fceux-mesen-unification.md`

## §1 旧腿 → 新腿映射

| 项 | 旧（Mesen2） | 新（FCEUX-wine / gen4） |
|---|---|---|
| 判定入口 | `gates/cli.py::gate_l4` → `tools/l4_diff_run.py run-all` | 同入口先尝试 `gate_l4_fceux()` → `tools/l4_fceux_judge.py` |
| emu 参考来源 | `shots/`（Mesen 现采，进程内启动 `tools/mesen2`） | `shots_fceux/gen4/`（#452 重采，172 png + l4prov） |
| 参考几何 | 256×240（与 Rust 同尺寸） | 256×224（无 overscan）；Rust 裁行 8..231 后比较 |
| 颜色 | 与 Rust 同调色板 | FCEUX 调色板 → Rust 调色板最近邻映射（无容差） |
| 产物 | `shots_rust/matrix.json` | `shots_rust/matrix.fceux.json` |
| 验收判据 | 逐采集点 ratchet（旧 Mesen 世代） | 同代际计数（cells/match/diff/blocked）；旧 ratchet 基线不动、跨代不比 |

## §2 参考缺失时的 fail-closed 行为

- `tools/l4_fceux_judge.py` 不存在 ⇒ 退回旧 Mesen 径（仅在旧工具仍在的过渡树里；当前仓不会走）。
- 判定器在、但 `shots_fceux/gen4/` 缺位 ⇒ **FAIL**（`L4 FCEUX 参考缺位…不得回退旧腿`），不静默 SKIP、不回退 Mesen。
- judge exit ∉ {0,1}、矩阵缺失/不可解析、`schema != l4-fceux-gen4`、`match+diff+blocked != cells`、`cells<=0`、`blocked>0` ⇒ 全部 FAIL。
- `gates/cli.py l4` 现读数：**PASS**，`172 格（match 21 diff 151 blocked 0）`，12.5 s（旧 Mesen 腿实测约 440 s）。
- 与 #452 的 `21/151/0` 对齐（同一套 gen4 参考与 judge 口径）。

## §3 回滚方法（把腿切回旧产物）

1. 代码回滚：`git revert <本卡 gates commit>`（只改 `gates/cli.py`，不动 ratchet/白名单/容差）。
2. 产物回滚：旧 Mesen 腿的矩阵是 `shots_rust/matrix.json`，参考在 `shots/`；这些文件仍在树内（`shots/` 未删），
   前提是旧 Mesen 可执行仍存在（`tools/mesen2` 已被 #445 标退役，若已移除则旧腿按 fail-closed 报错）。
3. 只想临时看旧口径：`git checkout <本卡 commit>~1 -- gates/cli.py` 后跑 `python3 gates/cli.py l4`；
   恢复新腿：`git checkout <本卡 commit> -- gates/cli.py`。

## §4 基线影响（显式）

- 不改 `data/status/l4_ratchet_baseline.json`、不改 `gates/visual_whitelist.json`、不改任何容差。
- 旧 ratchet 基线按 Mesen 世代登记；本代际（gen4）参考与旧基线不可比，故 `gate_l4_fceux` 不跑
  `l4_ratchet_violations`，并在 PASS 消息里显式注记「旧 Mesen ratchet 基线未改、本代际不比 ratchet」。
  若将来要恢复 ratchet，需为 gen4 单独立基线（另卡，须 Human/PMO 批准）。
- `crates/` 零改动；`check` PASS25/0/3/1（1421 tests）。

## §5 复现命令

```bash
python3 gates/cli.py l4
# 直接跑判定器：
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen4 --out shots_rust/matrix.fceux.json
```
