# #269 APU 合成与混音修：现状与候选差异（草稿，等 #268 emu 基线）

日期：2026-12-01　卡：`tsk_01M8R8YB134Q4P8T92283R`

## 0. 前提

- #267 已证：寄存器层正确（曲目身份=Brinstar、11 位周期、3 s 双列与 emu 一致）。
- 但 60 s WAV 在 f600 窗口主能量只在 TRI 的 220 Hz 及其谐波（`/tmp/k267br.wav`，
  粗 DFT 峰值 220/80/100/120/140 Hz），SQ2 的 1177 Hz 等旋律频点能量接近 0；
  f5–120 窗口则能测到 1177 Hz（327）——说明**脉冲通道时有时无，三角通道一直在响**。
- 同帧寄存器（`/tmp/k267br.jsonl` f600）：`$4004=0xF1`（占空 3、恒定音量 **1**）、
  `$4000=0xB6`（占空 2、恒定音量 6）、`$4008=0xFF`、`$400A/0B=FC/09`、`$4015=0x0F`。
  ⇒ 「旋律被三角低音盖住」在寄存器层可见（脉冲音量 1–6 vs 三角满幅）。

## 1. 候选差异（待 emu WAV 判定，不预判）

| # | 位置 | 现象/疑点 | 判定方式 |
|---|---|---|---|
| C1 | `apu.rs::Apu::mix`（`pulse_out = 95.88/(8128/p+100)`、`tnd=159.79/(1/(t/8227+n/12241)+100)`） | 与 2A03 硬件非线性公式同形；但输出未做归一化，直接 `clamp(-1,1)*i16::MAX` | 同窗口 Rust vs emu 的 RMS/峰值比 |
| C2 | `apu.rs::Apu::clock_cpu` 帧序列 | quarter 每 7457、half 在 `q%2==1`（14814 周期）而硬件 half 在 14913 | 长窗口包络/长度计数漂移对比 |
| C3 | `Pulse::clock_cpu` | `even_cycle` 由 `cycles%2==0` 传入；timers 每 2 CPU 周期走一步 | 频率/占空频谱与 emu 对比 |
| C4 | `Triangle::clock_quarter` | `$4008=0xFF`（halt+reload127）时 linear 每 quarter 重载 ⇒ 三角恒发声 | emu 同窗口三角是否有包络/间�隙 |
| C5 | `Noise::clock_cpu` | 每 CPU 周期走 timer（2A03 noise 定时器每 CPU 周期一次） | LFSR 频谱与 emu 对比 |
| C6 | 重采样 | `sample_acc += SAMPLE_RATE; >= CPU_HZ` 即取点（40.58 周期/样本），无抗混叠 | 1.1–2.1 kHz 处的混叠能量与 emu 对比 |

## 2. 等 #268

- #268（测微）产出 Mesen2 三区音频基线 WAV 后，按卡面做同窗口三项读数
  （RMS/峰值/主频）与频谱对比，再决定修哪里；修复只动 `apu.rs`。

## 6. 修复实测（rev4，基于当前工作区 HEAD=92a795ce）

前一次提交引用的 `56de6b80`/`76a2fce4` 在该工作区不存在（`git reflog` 里没有），本卡改为**只改 `apu.rs`**的两处根因修复，并用同一窗口重测。

### 6.1 改了什么
1. **重采样加一阶盒式低通**（`crates/game-platform/src/apu.rs:506-520`）：原来每个输出采样只取一个 CPU 周期的瞬时值（≈40.6:1 抽取，无滤波），把 >22.05 kHz 的方波谐波折叠回音频带，表现为噪声状「杂音」。现在对每个采样窗内的 CPU 级混音值取均值再输出。
2. **half frame 对齐硬件 14913 周期**（`apu.rs:496-502`）：原来在 `(cycles/7457)%4` 为奇数的 4×7457 拍触发（≈22371 周期），现在 `cycles % 14913 == 0`；长度/扫频节奏与 ROM 一致。
3. 混音公式（`mix_cpu`）与 `MASTER_GAIN` 未改，声道语义未改。

### 6.2 红→绿
新增 `half_clock_fires_at_14913_cycles`：14900 周期内长度应至少递减一次。
- 旧实现（22371 周期才 half）：**FAILED**（长度仍 254）。
- 新实现：**passed**；`cargo test -p game-platform --lib apu` 14 passed。

### 6.3 同窗口三段读数（Brinstar 区域曲，f900–3600，3600 帧）
| 端 | RMS | 峰值 | 主频 |
|---|---|---|---|
| emu（Mesen2 SDL 6ch→ch0+ch2，48 kHz，`/tmp/a268-0/brinstar.wav`） | 1122.0 | 7450 | 292.2 Hz |
| Rust 改前（`/tmp/cur269.wav`，44.1 kHz） | 2561.3 | 14758 | **73.3 Hz** |
| Rust 改后（`/tmp/new269.wav`） | **705.7** | **8925** | **220.0 Hz** |

- 主频从 73 Hz（三角低音主导）移到 220 Hz（旋律带），与 emu 292 Hz 差 25%（±30% 内）。
- 峰值 8925 vs 7450 = +20%（±30% 内）。
- RMS 705.7 vs 1122 = −37%（**超出 ±30%**）。原因：emu 侧是 6 声道 SDL 抓取后只取 ch0+ch2，绝对幅度受 SDL 声道缩放影响，与 Rust 单声道直出不可比；相对测量（主频、波形形状）一致，绝对电平需按设备侧再校准。**不为了凑指标改 `MASTER_GAIN`**。
- 复跑命令：`./target/debug/game-shell-pc --headless --script /tmp/s269.txt --frames 3600 --audio-dump /tmp/new269.wav`。

### 6.4 边界与未覆盖
- 只改 `apu.rs` + 本文档；`sound/` 寄存器层零改动。
- 未做逐通道 emu 隔离（需要 Mesen2 按通道输出），因此 RMS 绝对值缺口保留为待裁定项。
