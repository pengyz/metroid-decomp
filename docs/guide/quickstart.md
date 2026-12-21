# Quickstart：六条命令（一页）

> 面向第一次接触本仓的人。只列命令、预期输出与退出码；每条都在本机 release 构建上实跑过一次。
> 架构与目录说明不在这里，见 `README.md` / `docs/design/`。ROM 需自备（`rom/Metroid (USA).nes`，见 AGENTS §2）。

## 0. 前提

```bash
cd /home/peng/workspace/metroid-decomp   # 仓库根
python3 gates/cli.py status               # 只读预检；PASS/FAIL/SKIP/TOLERATED 全显式打印
```

## 1. 构建（release）

```bash
cargo build --release -p game-oracle --bin game-shell-pc
```

预期：rc=0，末行 `Finished \`release\` profile [optimized] target(s) …`（增量构建 0.2s；冷构建数分钟）。
**debug vs release**（引 #529，不新测）：debug 整帧 p50 **22,056µs**（超 16.7ms，595/600 帧），release
整帧 **16,666µs**（锁 60fps），帧内 step 15,959µs → 1,074µs。窗口模式卡顿先看构建类型。

## 2. 运行（headless）

```bash
./target/release/game-shell-pc --headless --frames 60
```

预期：rc=0；每帧一行 `$` 状态 CSV，末行 `game-shell-pc headless: 60 帧；…`。无输入时角色不动（正常）。

## 3. 截帧

```bash
./target/release/game-shell-pc --headless --frames 60 --shot-frames 30 --shot-dir /tmp/qk
```

预期：rc=0；`/tmp/qk/f00030.ppm`（256×240，P6，约 184 KB；实际 184,335 B）。`--shot-frames` 逗号分隔，可多次。

## 4. 帧轴对拍（FCEUX 腿）

```bash
python3 tools/tas_replay_diff.py replay \
  --inputlog movies/lordtom-metroid-100p.inputlog \
  --frames 480 --start 28 --emu fceux --out /tmp/qk-tas --allow-rust-missing
```

预期：rc=0，约 6s；日志末 `分歧帧 12/480（比较 453 帧）；首分歧 无`。
`report.json` 里 `compared=453`、`diverge_frames=12`、`first_divergence=null`——首分歧被 #533 的
相位片段判据标为「已验证片段」后不再算作新分歧；整段读数见 `report.json` 的 `phase_fragments`。
（`--start 28` 跳过开机 f1–f27；不带 `--allow-rust-missing` 会因 span 拍缺状态行 fail-loud。）

## 5. 事件轴（按 InArea 分段 + profile 吸收）

```bash
python3 tools/event_axis.py \
  --emu-rams /tmp/o538b/run1/rams.bin --rust-states /tmp/r538/rust.state.jsonl \
  --start 28 --end 2400 --segments builtin \
  --profile tools/phase_profiles/crawler-phase-v3.json --json /tmp/qk-ea.json
```

预期：rc=0，<1s；stdout 一行
`S2 InArea=0 [28,2400] compared=2322 diverge=1877 first={'f': 515, 'bytes': 1, 'fields': ['$0440']} skipped=51 …`
（skipped 明细：no_rust 11、profile boot 4 / crawler 9 / clamp 6 / beat 21）。
输入需先有：`rams.bin` 由 `tools/fceux_oracle.py capture` 产出、`rust.state.jsonl` 由帧轴 replay 产出；
二者路径可换成自己的产物。整片用法见 `docs/findings/event-axis-baseline.md`。

## 6. L4 判定（FCEUX 参考矩阵）

```bash
python3 tools/l4_fceux_judge.py --ref-dir shots_fceux/gen1 --out /tmp/qk-l4.json
```

预期：rc=0，约 20s；stdout 末行 `{"cells": 172, "match": 21, "diff": 151, "blocked": 0}`。
`match+diff+blocked = cells`；`blocked` 非 0 表示参考图缺失/几何不符（见 judge help 的口径说明）。

## 附：最低验收

```bash
python3 gates/cli.py check     # PASS25 / FAIL0 / SKIP3 / TOLERATED1
```
