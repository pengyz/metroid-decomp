# L4 参考图 FCEUX 重录执行与重判（#342）

> 结论：172/172 格已用 FCEUX 2.2.3 重录并双跑 sha 全等；重判矩阵 **match 19 / diff 153 / blocked 0**。
> 未改 `data/status/l4_ratchet_baseline.json`（语义重基需 PMO 先裁 §4 的两处口径偏离）。旧 `shots/` 未覆盖。
> 日期 2026-12-03；HEAD 采集时 `359c1403`。

## §0 交付物

| 对象 | 路径 | 说明 |
|---|---|---|
| 采集/重判工具 | `tools/fceux_capture.py`、`tools/l4_fceux_judge.py` | 复用 `scenario_run` 的 parse/expand，不写第二套解析 |
| 新参考图 | `shots_fceux/gen1/<case>_f<NNNNN>_<tag>.png` | 172 格；`shots/` 未动 |
| 新存证 | `shots_fceux/gen1/<case>.l4prov.json` | `schema=3`：oracle、fceux/rom/scenario/schedule sha、逐格 png sha、双跑结论 |
| 新旧对照 | `data/status/l4_ref_manifest.fceux_gen1.json` | 172 格 old Mesen sha ↔ new FCEUX sha |
| 重判矩阵 | `shots_fceux/gen1/matrix.json`（`--md` 可生成人读 md，未入库以免重复行触发文档门） | 172 格 match/diff/blocked |

## §1 采集路径（一条命令可复跑单 case 单帧）

```bash
python3 tools/fceux_capture.py capture --case cases/case-fcprobe.txt --out shots_fceux/gen1 \
  --fceux analysis/traces/fceux-poc/fceux223.exe --double-run
```

- 每帧 `joypad.set(1, buttons)` → `emu.frameadvance()`；`capture` 帧 `gui.savescreenshotas`；退出前再推进 3 帧（实测立刻 `os.exit` 会丢图）。
- `fixture <frame> <addr> <value>` 在该帧 `frameadvance` 之前写 RAM（与 Rust `.sched` 同帧）；寄存器 fixture 直接 fail-loud。
- 双跑：两遍逐格 sha 比对，任一不同 exit 2。**172 格里 0 处不一致**（`/tmp/double_summary.txt`：`double-run fail=0`）。

## §2 两处口径发现（A 级）

1. **几何**：FCEUX 2.2.3 截图 **256×224**（不含 overscan 8+8 行），Rust/Mesen 为 **256×240**。
   `case-fcprobe` f420：FCEUX 256×224 与 Rust 240 的行 8..231 **逐像素完全相等**（0 px）。
2. **调色板**：同一帧直接比有差异，根因是 FCEUX 默认调色板与 Rust/Mesen LUT 不同（4 色帧：FCEUX `(0,128,136)` vs Rust `(0,124,141)` 等）。
   用「调色板最近邻映射」后上述同帧差为 **0** ⇒ 采集像素本身正确，差异不是重录错误。

因此 `tools/l4_fceux_judge.py` 的口径是：Rust 裁行 8..231 对 FCEUX 224 行、调色板最近邻映射、无容差、白名单仍读 `gates/visual_whitelist.json`。**这偏离 #340 规格 §4「256×240」**，需 PMO 裁定：接受 visible-224 口径，或让生成器出 240 行（FCEUX 侧无此能力）/改 Rust 几何。

## §3 重判结果

```
{"cells": 172, "match": 19, "diff": 153, "blocked": 0}
```

- match 19 主要集中在帧 <467 的对照面与少数静止帧；帧 ≥467 的差异与已知 Rust-vs-FCEUX 分歧（#327 f467 `$0405` 5B、槽相位）同源。
- 逐格清单：`python3 tools/l4_fceux_judge.py --md` 生成；新旧 sha：`data/status/l4_ref_manifest.fceux_gen1.json`。

## §4 交叉校验（3 case，人工对照）

| case | frame | 结果 | 归因 |
|---|---|---|---|
| `case-001` | 420 game-in | **0 px** | 同帧同画面；证明采集相位/调色板链路正确 |
| `case-001` | 960 after-right | 12,613 px，分散在上下 HUD+场景 | 已知 f467 后相位分歧，非重录错误 |
| `case-002` | 1460 neighbor-room | 2,266 px；中段 playfield **0 px**，差异全在上下 HUD | 计数器/相位不同步；场景内容一致 |

## §5 边界与未做

- 未改判据/白名单/容差；未改 `crates/`；未改 `data/status/l4_ratchet_baseline.json`（重基按规格 §6 须 `--rebase --evidence` 且逐格人工确认）。
- 旧 Mesen 图归档（`analysis/l4_ref_archive/`）按规格属后续卡，本卡只保证 `shots/` 未被覆盖。
- `case-mechanism-input-conflict` 的 Rust 采集在 `l4_diff_run run --skip-emu` 下退出码 1（该 case 对旧 Mesen 有既有 1 格 diff），但 `shots_rust/` 产物齐全，本卡重判已使用。
## §2.1 PMO 裁定与复核口径（#342）

- PMO 裁定（洞渊 thread seq9）：写面追加 `shots_fceux/`，`46708ef8` 保留；**接受 `visible-224 + palette-remap`** 为 FCEUX 腿正式判据，条件：文档与 judge help 写明几何/颜色口径、矩阵给可见窗双数与 clip-band 标记、白名单/容差/ratchet/旧 Mesen 矩阵不动。
- 已落实：`docs/spec/l4-fceux-rerecord.md` §7；`tools/l4_fceux_judge.py` 的 `--help` epilog 与每格 `window/diff_rows/diff_only_clip_band/uncompared_rows` 字段；本矩阵 clip-band 格数 **0**（153 个 diff 均非「只在上下 8 行」）。
