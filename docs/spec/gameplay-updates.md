# 游戏更新轴（gameplay updates）：定界、相位与 fail-closed（#363）

> 机制移植自 GuardicGaidenRemake `docs/findings/tas-update-boundary-adr.md`，边界锚点全部由
> **本 ROM 实测**得到（未照抄 `$D68A` / `NATIVE_TO_INPUT_OFFSET=-1`）。
> 实现：`tools/fceux_updates.py`；接线：`tools/parity.py tas --axis updates ...`；
> 证据：`analysis/verify/363/`。

## 1. 边界候选（1200 帧，`memory.registerexec` 逐指令计数）

| 候选 | 地址 / 语义 | 命中 | 命中帧 | 每帧最大 | 同帧多次的帧数 | 判定 |
|---|---|---|---|---|---|---|
| MainLoop 入口 | `07:C0BC`（`reference/seed/metroid.asm:100223`） | 1165 | 1165 | 1 | 0 | 与 C0C5 同迭代；可作配对起点 |
| GoMainRoutine 入口 | `07:C114`（`metroid.asm:100266`） | 1165 | 1165 | 1 | 0 | 每迭代一次，但 boot 等待时也经此 |
| `INC $2D` | `07:C0C5`（`metroid.asm:100226`） | 1165 | 1165 | 1 | 0 | **采用**：FrameCount 唯一写点，一次迭代完成 |
| ReadJoyPads RTS | `07:C265`（`metroid.asm:100435`，caller `07:C100` NMI） | 2344 | 1172 | **2** | **1172** | **拒绝**：lag/等待帧同帧多次，不能当更新 |

**采用边界**：`07:C0C5` **且其入口 `07:C0BC` 有未消费配对**（caller 白名单 = MainLoop 路径）。
配对可跨帧（NMI 在 `C0BC` 后、`C0C5` 前发生），因此实现按「入口-完成」队列配对，而不是要求同帧。
`$1D==0 && $1E==3` 的 `C0C5` 计为 **gameplay 更新**；boot/title 迭代不计。

ROM 出处：`MainLoop: ; 07:C0BC` 为 `jsr CheckBankSwitch; jsr UpdateTimer; jsr GoMainRoutine;
INC FrameCount($2D); sta NMIStatus`（`reference/seed/metroid.asm:100223-100228`）；
`ReadJoyPads ; 07:C215..C265` 由 NMI `07:C100` 调用（`:100254`）。

## 2. 输入相位（本 ROM 实测，偏移 = 0）

口径：取逐帧 `$14(Joy1Status)` 与上一帧不同、且前后都非 `0xFF`（boot 未初始化读）的边；
要求 `joy(F) == inputlog[F+off-1]` 的边命中率 ≥0.95。

- 1200 帧窗口：变更边 **19** 条；候选 off −2..+2 命中 `{-2:6, -1:1, 0:19, 1:11, 2:11}` ⇒
  **唯一最优 off=0（19/19）**；并列或 <0.95 直接 fail-closed。
- 首 3 条更新（720 视频帧前）：`update=1 nativeFrame=466 sourceFrame=466 held=0x02 pressed=0x00`、
  `update=2 f467 held=0x02 pressed=0x00`、`update=3 f468 held=0x02 pressed=0x00`。
- 结论：**sourceFrame == nativeFrame**（本窗口实测），与 Guardic 的 `-1` 不同——不照抄。

## 3. boot prelude

首条 gameplay 更新在 f466；f1–f465 全部排除：`bootPrelude{firstGameplayFrame:466,
lastExcludedFrame:465, videoFrames:465}`、`bootPreludeInputsExcluded=465`。
标题/密码屏的输入读不进更新轴（这些帧 `$1E` 不是 3 或 `$1D≠0`）。

## 4. fail-closed

`tools/tests/test_fceux_updates.py`（5 项）：

1. `C0C5` 同帧多次 → `SystemExit("同帧多次")`；
2. `C0C5` 无未消费 `C0BC`（未知 caller）→ `SystemExit("未知 caller")`；
3. `F` 行帧号非连续 → `SystemExit("连续")`；
4. 输入变更边不足 3 条 → `SystemExit("变更边不足")`（相位不可判不猜）；
5. 更新 `nativeFrame` 无输入记录 → 报错。

`ambiguities[]`：连续 ≥2 帧无更新、无输入（`$14==0`）、无载入证据（`$1A==0` 且 `$2D` 未变）→
只登记不折叠。1200 帧窗口持 `B` 键、无可疑空档 ⇒ `ambiguities=[]`。

## 5. 对拍（更新轴首个分歧）

```bash
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 1200 --out /tmp/r363 --allow-rust-missing --start 28 --emu fceux
python3 tools/fceux_updates.py compare --updates analysis/verify/363/updates-lv1200.json \
  --rust /tmp/r363/rust.state.jsonl --emu /tmp/r363/emu-traces/frames.jsonl
# parity 接线（同一 compare）：
python3 tools/parity.py tas --axis updates --updates-json analysis/verify/363/updates-lv1200.json \
  --rust /tmp/r363/rust.state.jsonl --emu /tmp/r363/emu-traces/frames.jsonl
```

1200 帧结果：**首个分歧 update=3、nativeFrame=468、sourceFrame=468、`0x0405` emu=0x00 rust=0x40**；
帧轴同一 run 首分歧 `f468 $0405` 8B（`report.json`）。两条轴都保留；更新轴忽略 `C265` 的 lag 重入。

## 6. 边界与未做

- 只改 `tools/` 与本文档；crates/gates/基线/阈值未动。
- 未覆盖：全片 120540 的 updates.json（本卡窗口 1200）；`pressed` 目前用相邻帧 `$14` 差分，
  与 ROM `$12/$16` 读键边缘的等价性未单独取证；`loader` 证据目前仅 `$1A` 非零，未引入 PPU-off 面板。
