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

### 1.1 端到端：键按下帧 → 首个可听样本（连续 20 次，A 级组合量）

窗口/信宿读数只覆盖「播放器→信宿」一段；端到端还要含「输入→帧→采样→写 ring」。用同一台机的真实 `paplay` + 真实信宿测（**临时探针，未提交，测完已 revert**）：

- `script.rs`：在应用按键前打 `KEYWALL f=<frame> us=<epoch微秒>`；`frame_boundary` 后按 60Hz `sleep 16.666ms` 喂信宿（不加节拍时 headless 会以 >60× 速度把 Pulse 缓冲堆到秒级，见下）。
- `lib.rs`：`LiveSink` 每帧写 stdin 前打 `WRITEWALL f=<frame> us=<epoch微秒> n=735`。
- 同跑期间每 100ms `pacmd list-sink-inputs | grep "current latency"` 采样，取本轮**中位**。
- **端到端 = (WRITEWALL f=600 − KEYWALL f=600) + 并发信宿 current latency 中位**。前半段是键帧处理到该帧 PCM 写入 sink 的墙钟（A 级时钟），后半段是写入到可听的设备队列（A 级读数）——不是预算推算。
- 脚本与 #239 的 APU 声事件同帧：jump `1-599 NONE / 600-601 A`；fire `1-599 NONE / 600-640 B`。

| 试次 | 跳跃端到端(ms) | 射击端到端(ms) |
|---|---|---|
| 1 | 27.09 | 25.26 |
| 2 | 25.73 | 25.93 |
| 3 | 27.82 | 25.38 |
| 4 | 26.08 | 26.80 |
| 5 | 26.45 | 32.38 |
| 6 | 26.19 | 26.11 |
| 7 | 26.06 | 25.63 |
| 8 | 25.71 | 25.52 |
| 9 | 25.60 | 25.27 |
| 10 | 25.36 | 26.73 |
| 11 | 26.72 | 26.56 |
| 12 | 25.89 | 25.53 |
| 13 | 27.04 | 25.48 |
| 14 | 26.90 | 25.41 |
| 15 | 27.55 | 25.51 |
| 16 | 33.22 | 25.82 |
| 17 | 26.97 | 25.42 |
| 18 | 26.08 | 27.03 |
| 19 | 25.26 | 26.70 |
| 20 | 29.02 | 25.43 |

| 汇总 | 跳跃 | 射击 |
|---|---|---|
| 中位 | **26.32ms** | **25.58ms** |
| p95（sorted[18]） | **29.02ms** | **27.03ms** |
| 最大 | 33.22ms | 32.38ms |
| 样本数 | 20 | 20 |


两点必须写明：

1. **未加 60Hz 节拍的首批读数不可用**：同一探针下 `current latency` 后期出现 1986ms，原因是 headless 以远高于实时的速度喂 PCM，Pulse 缓冲被堆大（读取的是「积压量」，不是播放延迟）。加节拍后中位 16.67ms（= 一帧量子），复测表如上。注：键→写入分量随每次运行在 8.6–15.7ms 抖动；信宿中位在本批 20 次里稳定 16.67ms。
2. **`rc=8` 与延迟无关**：`--start-preset bridge-tourian --headless` 在当前树落坐标未站稳触发 `[start] 坐标没有被落成`（`POS_DEADLINE_FRAMES`）；620 帧照跑、f600 键帧与写帧齐全，测量只用时间戳，不受影响。生产窗口径没有这条 exit。

未采用 `parec` 录 monitor 求波形起点：BGM 与 SFX 共享同一信宿，波形起点无法唯一归因到被按键触发的 SFX；本表用两段 A 级时钟/读数组合，并已标注为组合法。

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
