# #267 主 BGM 杂音：前提核查与可听质量基线

日期：2026-12-01　卡：`tsk_01M8R3HPVSW9S99M25F392`

## 0. 结论先说

- 卡面第 ① 条要求「噪声通道包络闭环，改前必红」——**HEAD 已有该闭环**：
  `crates/game-platform/src/apu.rs` 的 `Noise` 自带 `Envelope`（`$400C` 写包络参数），
  `Apu::clock_cpu` 在 240 Hz quarter-frame 处时钟它（`apu.rs:491-493`），
  `Noise::output` 读 `envelope.output()`（`apu.rs:408-413`）。该实现随 `36dc32c5`
  （APU 第 2 增量：triangle + noise）入库，不是空白。
- 乐曲数据项（卡的「乐曲数据」一侧）同样已闭环：`crates/game-core/src/sound/music.rs`
  的 `update_volume_envelope_frame` 把 `env_index` 写到 `$EB`、把字面量写到 `$EA`，
  包络字节按 `(duty & 0xF0) | byte` 落到 `$4000/$4004`。
- 因此本卡**没有可“修”的断点**；我把差的部分补成可回归的证据：
  新增一条噪声包络闭环测试，并做 PCM 越界与三区可听基线。

## 1. 新增回归测试（先红后绿）

`crates/game-platform/src/apu.rs::tests::noise_envelope_closes_loop_from_400c`：

- 恒定音量：`$400C=0x1F` ⇒ 输出 15；`$400C=0x10` ⇒ 输出 0（不得漏成 15）。
- 包络模式：`$400C=0x08` + `$400F` 重起振 ⇒ 走 `Apu::clock_cpu` 1.2 个 quarter 帧后 decay=15，
  再走 9 个 quarter 帧后输出 < 15（证明 240 Hz 时钟真的在推进 decay）。

改前必红（把 `Apu::clock_cpu` 里的 `self.noise.envelope.clock()` 注释掉）：

```
thread 'apu::tests::noise_envelope_closes_loop_from_400c' panicked at ...:700:9
test result: FAILED. 0 passed; 2 failed
```

恢复后：

```
test result: ok. 2 passed; 0 failed
```

> 说明：这是“去掉既有接线”的红，不是“从零实现”的红——避免为了满足卡面措辞伪造一次修复。

## 2. PCM 是否削波/溢出（卡面第 ② 条）

命令（Brinstar，START 进游戏后 60 s）：

```
./target/debug/game-shell-pc --headless --script /tmp/s267br.script --frames 3600 \
  --audio-dump /tmp/k267br.wav --audio-log /tmp/k267br.jsonl
```

读数：2,645,951 采样（60.0 s），峰值 **14758**、饱和样本（|x|≥32760）**0**、RMS **2561.3**。
⇒ 没有 PCM 削波/溢出；`mix()` 的 2A03 非线性公式+隔直高通输出在 i16 内。

APU 写入分布（同一次 60 s，`--audio-log`）：`$4000` 3599 次、`$4004` 3599 次、`$400C` 82 次
（值分布 0×73、1×8、16×1）、`$4008` 66 次、`$400A` 65 次。
⇒ 噪声通道不是持续噪声源（音量几乎恒为 0），「杂音」不可能来自噪声包络未闭环。

## 3. 三区可听基线（卡面第 ③ 条）

三区各跑 2400 帧（`--start-frame 60` + f470 poke 拾导弹 ⇒ 物品音结束回区曲），
取 WAV 后 2/3 窗口（约 30 s）算 RMS/峰值：

| 区域 | 命令 | RMS | 峰值 |
|---|---|---|---|
| Brinstar（默认） | `--frames 3600`（START 进游戏） | 2561.3 | 14758 |
| Norfair | `--start-area 1` + poke | 1426.8 | 4034 |
| Kraid | `--start-area 2 --start-map 0x1D,0x06` + poke | 1426.8 | 4034 |

**相邻缺陷（不在本卡写面，建议另卡）**：Norfair 与 Kraid 的 WAV 逐字节相同
（sha1 `e9468773f70e9fdffbd5299aa6c2ceca21f23999` 两者一致），说明区域音乐选择
没有按 `InArea` 变化——与 #260 的三区不同 RMS 读数（1430/712/306）不一致。
这条会让「三区 BGM 各有各的曲子」失效，比本卡标称的噪声包络更值得追。

## 4. 边界与未覆盖

- 本卡未改合成器语义（未改 `apu.rs` 生产逻辑，只加测试）；未改音乐表/数据。
- 「主观杂音」没有被声学工具见证：没有原版 emu 音频作参照，也没有频谱对比；
  若要判「听起来像不像 NES」，需要 emu 侧录音或人耳复核（建议规格卡）。
- 已知未覆盖：三角/噪声的混音权重、`$4017` 每帧复位 frame counter 的相位影响，
  都可能造成音色差异，但没有 A 级对照读数，不在此卡下结论。
