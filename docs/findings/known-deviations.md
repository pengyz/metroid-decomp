# 已知偏差台账（Stage A 保留，D4）

本文件是 `docs/bug-ledger.md` 的引用视图：只列 Stage A **已知、不修、被对拍报告引用**的偏差，
每条给编号、边界与引用命令。门禁阈值不因本文件调整，白名单不因本文件扩容。

## BUG-093：DrawRoom 跨帧停顿落帧模型未还原

- **边界**：仅 `is_load`（Full）装载与 `DrawRoom` 在途的门厅；单次最大偏差 5–8 帧；
  600 帧窗读数 Rust `571/126` vs ROM 期望 `569/128`（f484/f485 两页各差 1 帧/1 字节）。
- **对 T1/T2/T3 的影响**：T1 无影响（可玩/通关判据不依赖该窗像素）；T2 只在 `S2 InArea=0`
  段出现 1–2 帧相位（事件序仍等价）；T3 帧轴在该窗记 1–10B 差，按本编号解释、不计「新回归」。
- **五次否证指针**：#517 `drawroom-pause-model.md`、#526 `drawroom-pause-frames.md`、
  #531 `drawroom-pause-binding.md`、#532 `drawroom-pause-wiring-v2.md`、#537 `drawroom-r3.md`。
- **保留理由**：原版停顿存在，Rust 仅落帧模型不同（时序/相位差，非新增行为）；修复需显式
  `LoadKind` 或房号特判，属 Stage B 设计。

## 对拍报告引用方式

```bash
# 帧轴：该窗差异按 BUG-093 解释（不当作新回归）；本机实跑 compared=571 diverge=126 首分歧 f467
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 600 --start 28 --emu fceux --allow-rust-missing --out /tmp/bug093
# 事件轴：同一产物切段（S2 InArea=0 段，相位片段见 #533）
python3 tools/event_axis.py --emu-rams /tmp/bug093/emu-traces/run1/rams.bin \
  --rust-states /tmp/bug093/rust.state.jsonl --start 28 --end 600 --segments builtin
# 可玩门：T1 不受影响
python3 tools/playable_gate.py --inputlog movies/lordtom-metroid-100p.inputlog
```

引用格式（报告/工单）：`BUG-093`（见 `docs/bug-ledger.md` 与 `docs/findings/known-deviations.md`）。

## 实跑证据（2026-12-12，本机）

- 帧轴（命令见上）：`compared=571 diverge=126 first=f467 $0405 5B`，coverage `compared=584 rust_missing=16`。
- 事件轴（同一产物）：`S2 InArea=0 [28,600] compared=571 diverge=126 first=f467($0405/$0425/$0445/$0455/$0459) skipped=2(no_rust)`。
- 报告产物：`/tmp/bug093/report.json`（帧轴）与同一 `rams.bin`/`rust.state.jsonl`（事件轴）。
- `tools/playable_gate.py` 只读 `$6883/$6872/$7B`，不读该窗像素 ⇒ T1 判定不受 BUG-093 影响。
