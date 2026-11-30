# 实时音频延迟：缓冲层定位与 ≤100ms 修复

- 日期：2026-11-30
- 任务：#249（owner 承宇）
- 结论级别：**A**（本机 `pactl list sink-inputs` 实测读数，逐层量到硬件信宿）

## 1. 现象与量法

Human 复测：游戏内跳跃/射击**有声但延迟约 2s**（1 帧 = 16.7ms，差两个数量级 ⇒ 缓冲/排队层）。

量法（窗口模式，同一条 3s 440Hz 裸 PCM，s16le / 44100 / mono）：

```bash
# 起播后立刻读 Pulse 侧两个延迟分量
pactl list sink-inputs | grep -E "Sink Input|Buffer Latency|Sink Latency|application.name"
```

- **Buffer Latency** = 客户端环形缓冲（软件层，随播放器参数变化）
- **Sink Latency** = 驱动/重采样/硬件信宿侧（固定开销，随参数几乎不变）

## 2. 逐层排除（A 级读数）

| 层 | 假设 | 读数 | 判定 |
|---|---|---|---|
| 引擎生成 | 合成慢导致出样慢 | 离线 `--audio-dump` 与窗口 sink 逐字节一致（#240 已验证） | 排除 |
| 软件环形缓冲 | 播放器默认缓冲过大 | `aplay` 默认 495,079µs；`paplay` 默认 1,041,451µs | **aplay 占 0.6s，paplay 占 1.04s** |
| 驱动/硬件信宿 | 设备侧排队 | `aplay` 91,259µs；`paplay` 1,462,291µs | 两者合计 paplay≈**2.50s**（= Human 报的 2s 量级） |
| 写入线程节拍 | 每帧写一次仍是 16.7ms 粒度 | `frame_boundary` 每帧写 735 采样 | 排除（粒度远小于 2s） |

⇒ **唯一失败层 = 播放器默认的软件缓冲 + paplay/Pulse 信宿队列**；根因不是合成器、也不是写入节拍。

## 3. 修复：显式低延迟参数

`crates/game-shell/game-shell-pc/src/main.rs::start_live_playback`（并经 `lib.rs::start_live`）为三种播放器分别加参数：

| 播放器 | 参数 | 缓冲 | 信宿 | 合计 |
|---|---|---|---|---|
| `aplay` | `-B80000 -F20000`（80ms 缓冲 / 20ms 周期） | 72,290µs | 20,213µs | **≈92ms** |
| `paplay` | `--latency-msec=50` | 32,244µs | 13,281µs | **≈45ms** |
| `pw-cat` | `--latency=50ms` | — | — | （未在本机命中） |

游戏窗口实跑（`paplay` 命中）：**缓冲 37,505µs + 信宿 11,286µs ≈ 49ms**，满足 ≤100ms。

## 4. 复现命令

```bash
cargo build -p game-shell-pc
# 窗口（需要 X/显示）：
xvfb-run -a ./target/debug/game-shell-pc --start-preset bridge-tourian --frames 300
# 另一终端：
pactl list sink-inputs | grep -E "application.name|Buffer Latency|Sink Latency"
# 按键用 A/B/SELECT/START 关键字；跳跃=A，射击=B（见 docs/spec/controls.md）
```

## 5. 回归

- `cargo test -p game-shell-pc --lib` 17 passed（含 `live_playback_rejects_missing_program` / `live_playback_streams_to_child`）；
- 2400 帧 TAS：首分歧仍 **f1904 `$0431` 4B**（493/2366 比较帧）；
- `python3 gates/cli.py check` PASS24/0/3/1。

## 6. 边界与未覆盖

- 只改播放器参数，不改合成器语义与取样率；
- 不检测「播放器启动后死亡」（需读写 sink 生命周期，属 #240 已披露的写面外问题）；
- 本机读数基于 PulseAudio；PipeWire-only 环境走 `pw-cat --latency=50ms` 路径但未在本机实跑命中。
