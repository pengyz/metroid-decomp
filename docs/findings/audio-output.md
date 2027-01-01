# 音频出声：APU 寄存器流 → 合成 → PC 实时播放（#234）

> 结论：合成器与离线导出在 #126 后已存在（提交 `b59d5d48` / `36dc32c5` / `b8e5fe95`）；
> 本次补的是**最后一环**——PC 壳实时播放（`aplay` 子进程），以及验收要求的
> **离线出声 + 寄存器写流落盘**（`--audio-dump` / `--audio-log`），两者共用同一合成代码。

## §1 现状与缺口（动手前）

- 合成：`crates/game-platform/src/apu.rs` 已实现 2A03 全通道（pulse×2/triangle/noise/DMC 禁用位、
  长度计数、包络、扫频、frame counter 模式位），`Apu::render` 输出 44.1k 单声道 i16。
- 离线导出：`crates/game-shell/game-shell-pc/src/bin/apu_dump.rs --frames N`（早于此卡）；
  实测 240 帧 → 176,396 采样、非零 155,003（≈4s，44100/60×240）。
- 壳层消费：窗口主循环 `game-platform::runtime::run_frame` 每帧 `drain_apu` → `AudioSink::write_reg`
  → `frame_boundary`；此前 `PcAudio` 只写 WAV，没有设备。
- **缺口**：没有实时输出设备；也没有「带时间轴」的离线导出与寄存器写流（验收第 2/3 条）。

## §2 实现

1. `crates/game-shell/game-shell-pc/src/lib.rs`：`LiveSink`——启动
   `aplay -q -t raw -f S16_LE -r 44100 -c 1 -`，每帧 `frame_boundary` 把该帧 PCM 写入 stdin；
   设备缺失/写失败 → 降级静默（不 panic）；`Drop` 先关 stdin 再 `wait`（防僵尸）。
   `PcShell::new` 初始化后 `start_live()`，窗口启动打印 `[audio] 实时播放已启用（aplay, S16_LE/44100/mono）`。
2. `game-pc --headless`（`crates/game-pc/src/main.rs`；早期文档写的 `script.rs::run_scripted` 已过时）：新增 `--audio-dump out.wav`（累积 PCM，结束写 WAV）与
   `--audio-log out.jsonl`（每帧 `{"frame":N,"writes":[["0x4015",15],...],"events":[{"kind":"music_init","id":11},...]}`；`events` 来自 `SoundFrame.events`，`game-pc`/`game-contract` 逐帧记录并共用 `game_app::audio_log::audio_event_json`，`game-app` 侧已逐事件转发给 `AudioRenderer::write_event`），
   每帧顺序与 `run_frame` 相同：`step → drain_apu → write_reg → frame_boundary`。
3. 生产入口不读环境变量（AGENTS §3.8）；参数显式传入。
4. 无新 Cargo 依赖。运行时依赖 **alsa-utils 的 `aplay` 1.2.6**（GPL-2.0+，系统包，不 vendored）。

## §3 实测（可复跑）

### 3.1 实时播放（窗口）
```
xvfb-run -a ./target/debug/game-pc --content target/content/dev --frames 180 --scale 1
# 输出：[audio] 实时播放已启用（aplay, S16_LE/44100/mono）；180 帧后 rc=0
```

### 3.2 离线导出（开场音乐 + SFX 各一次）
脚本：`1-299 NONE / 300-315 START / 316-380 NONE / 381-430 A`（任意按键关键字，无十六进制）。
```
./target/debug/game-pc --content target/content/dev --headless --script /tmp/a234.script --frames 430 \
  --audio-dump /tmp/a234.wav --audio-log /tmp/a234.jsonl
```
- WAV：`frames=316044, rate=44100, ch=1, width=2`（=430×44100/60），非零 288,221 ⇒ RMS>0、头正确。
- 写流：430 帧全有写；19 个地址：`$4000-$400B`、`$400C/$400E/$400F`、`$4011`、`$4014`、`$4015`、`$4017`。
- 预设实跑（`--start-preset bridge-tourian --frames 1500`，601–900 按 A）：
  f1157 起 `$4008-$400B`（三角 SFX）与 `$4000-$4003` 音乐同时存在 ⇒ 覆盖「开场音乐 + 一次 SFX」。
- `$4014`（OAM DMA，不是 APU 寄存器）也会出现在原始写流里；`Apu::write_reg` 按地址白名单忽略它。

### 3.3 寄存器序列 vs `SoundEngine` 期望通道（`docs/spec/audio-engine.md` §1.2、§3）
- SQ1：`$4000-$4003`；SQ2：`$4004-$4007`；三角：`$4008-$400B`；噪声：`$400C-$400F`；
  `$4015` 通道使能；`$4017` frame counter。实测写集与规格通道一一对应，未出现规格外的寄存器
  （`$4014` 为 OAM DMA，非 SoundEngine 输出）。

## §4 未覆盖 / 风险

- 未做「人耳/回采」波形确认：只有子进程写入成功 + 设备存在的证据；如需波形级，可把 PCM 落盘与
  emu APU 采样对表。
- 本卡窗口内噪声通道（`$400C-$400F`）只在启动瞬时被写（`$4015=15` 之前），没有捕获完整噪声 SFX；
  三角 SFX 已覆盖。
- `--audio-log` 的 `writes` 记录原始寄存器流（含 `$4014`），不按通道过滤；`events` 记录高层语义事件（2027-01-01 切片 31，`SimSession.last_audio_events` 生产路径，`game-pc` 与 `game-contract` 共用 `game_app::audio_log::audio_event_json`），若验收要求纯 APU 面，可加白名单过滤。
- 音量语义（2027-01-01 起）：`--audio-dump`/实时播放输出的是**应用音量档位后**的 PCM（`settings.volume` 0..=4，默认 4=100%，`trunc(sample*v/4)`，0 全静音；headless 也按配置音量缩放）；`--audio-log` 记录合成器寄存器写流与语义事件，是**增益前**的 pre-gain 数据，不随音量档位变化。
