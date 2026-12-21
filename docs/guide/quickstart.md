# Quickstart：六条命令（一页）

> 面向第一次接触本仓的人。只列命令、预期输出与退出码；每条都在本机 release 构建上实跑过一次。
> 架构与目录说明不在这里，见 `README.md` / `docs/design/`。ROM 需自备（`rom/Metroid (USA).nes`，见 AGENTS §2）。
> 2026-12-22 起有两个入口：现代产品入口 `game-pc`（新内核，当前主要开发路径）与
> legacy 兼容入口 `game-oracle` 的 `game-shell-pc` bin（旧内核，显式回退；阶段 4 删除）。
> 契约测试台的现代采集入口是 `game-contract`。

## 0. 前提

```bash
cd /home/peng/workspace/metroid-decomp   # 仓库根
python3 gates/cli.py status               # 只读预检；PASS/FAIL/SKIP/TOLERATED 全显式打印
```

## 1. 构建（release）

现代产品入口（当前主路径）：

```bash
cargo build --release -p game-pc
```

legacy 兼容入口（旧内核回退/旧夹具）：

```bash
cargo build --release -p game-oracle --bin game-shell-pc
```

modern 契约测试台（T2/T1 采集与 TAS 验证）：

```bash
cargo build --release -p game-contract
```

预期：rc=0，末行 `Finished \`release\` profile [optimized] target(s) …`（增量构建 0.2s；冷构建数分钟）。
**debug vs release**（引 #529，不新测）：debug 整帧 p50 **22,056µs**（超 16.7ms，595/600 帧），release
整帧 **16,666µs**（锁 60fps），帧内 step 15,959µs → 1,074µs。窗口模式卡顿先看构建类型。

## 2. 运行（headless）

现代产品入口（窗口用 `./target/release/game-pc --scale 1 --fps 60`）：

```bash
./target/release/game-pc --headless --frames 60
```

无脚本时默认 60 帧；`--script`/`--tas-sched` 为可选的显式输入来源。现代入口不接受 legacy 的 `--poke`/`--start-*`；需要的初始状态用 `game-contract` 的 manifest `provisions`。

legacy 兼容入口（旧内核；逐帧 `$` 状态 CSV 输出）：

```bash
./target/release/game-shell-pc --headless --frames 60
```

预期：rc=0；每帧一行 `$` 状态 CSV，末行 `game-shell-pc headless: 60 帧；…`。无输入时角色不动（正常）。

现代契约采集示例（T2 场景，需先构建 `game-contract`）：

```bash
python3 tools/contract/run.py run s1-title-start --kernel modern --runs 1 --out-root /tmp/qk-contract
```

预期：pass（match；无 `--skip-oracle` 时自动采集 FCEUX oracle，需要 FCEUX/wine/xvfb）；产物在 `/tmp/qk-contract/s1-title-start/`。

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
python3 gates/cli.py check     # PASS26 / FAIL0 / SKIP3 / TOLERATED1
```


## 音频门禁（legacy + modern）

```bash
# legacy 3 条（game-oracle 宿主）
tools/audio_gate.sh --kernel legacy
# modern 5 组（JSON 6 条；game-contract；含 s2-s1-bombs provisions/manifest 入口）
tools/audio_gate.sh --kernel modern
```

预期：两条命令均 rc=0，末行 `[audio-gate] PASS（kernel=…）`；失败时 rc=1（断言不过）或 rc=2（二进制/输入/生成失败）。
脚本默认调用 `target/debug/game-shell-pc`（legacy）/`target/debug/game-contract`（modern）；若只构建了 release，
用 `GAME_SHELL_BIN=target/release/game-shell-pc GAME_CONTRACT_BIN=target/release/game-contract` 覆盖，或先
`cargo build -p game-oracle --bin game-shell-pc -p game-contract`。modern jump 用合法起跳时机（两次 START 后 f850）
并与无 A 基线做 WAV 差分 + Lead1 寄存器写断言，不是纯 RMS 阈值。
