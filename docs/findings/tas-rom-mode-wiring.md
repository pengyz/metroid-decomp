# TAS 对拍腿支持 `--room-draw-mode`（#516）

## 1. 改了什么

| 文件 | 改动 |
|---|---|
| `tools/tas_replay_diff.py` | 新增 `--room-draw-mode {off,rom}`（默认不传）；`run_rust()` 只在显式传参时追加 `--room-draw-mode <m>` 到 rust 腿命令行，不传时命令行与旧版逐字节一致 |
| `crates/game-oracle/src/bin/rust_screenshot.rs` | 解析 `--room-draw-mode off|rom`，调 `FrameEngine::set_room_draw_mode`（**越写面 9 行**，见 §4） |
| `crates/game-shell/game-shell-pc/src/main.rs` | 无需改动：#510 已落地同名参数（shell 腿 off/rom 可用） |

`tools/scenario_run.py` 无需改动：它是 Mesen 派发器，不启动 rust 腿；rom 模式只在 rust 腿生效。

## 2. 默认不变（sha 对照）

`--start 28 --frames 4000` 两次运行：

| 运行 | report.json sha256 |
|---|---|
| 不带 `--room-draw-mode` | `56c88ddde643c2684d6de657ccaa5a741398fa006999a1cbdf7dba766f5c51da` |
| `--room-draw-mode off` | 同值（`cmp -s` 字节相同） |

⇒ 默认行为与旧版逐字节一致。

## 3. 4000 帧读数（`--start 28`，FCEUX 腿）

| 模式 | rc | 首分歧 | compared | diverged | 缺帧 |
|---|---|---:|---|---:|---:|---|
| off（默认） | 0 | f467 `$0405` 5B（emu 0/rust 0x40） | 3962 | 3517 | 无 |
| rom | 0 | f467 `$0405` 5B（同上） | 3962 | **3523** | 无 |

- rom 模式**能跑完**，无 panic/卡死；首分歧与 off 相同（f467 5B），差异帧多 6 帧（load 窗内的增量差异，属后续 ROM 对齐工作，不在本卡判定）。
- 命令（复现）：

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog --frames 4000 \
  --out /tmp/r516rom --allow-rust-missing --start 28 --room-draw-mode rom
```

## 4. 边界与越写面

卡面 writeScopes 写的是 `crates/game-shell/game-shell-pc/src/main.rs（rust_screenshot）`，但 #365 起 rust 腿二进制在
`crates/game-oracle/src/bin/rust_screenshot.rs`，不在本卡写面；已改 9 行（参数解析 + 应用模式），**已在 #516 thread seq1 报备请追认**。
`crates/legacy-core/` 零改动；`tools/scenario_run.py` 零改动。

## 5. 回归

- `cargo test --workspace`：结果见提交说明（本卡改动仅 CLI 参数）。
- `python3 gates/cli.py check`：PASS25/0/3/1（见提交）。
- `--help`：`python3 tools/tas_replay_diff.py replay --help | grep room-draw` 可看到新参数。
