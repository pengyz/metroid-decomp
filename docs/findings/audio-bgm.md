# 窗口实时播放的 BGM 静音：设备层三层排除与修复（#240）

> 卡：`tsk_01M8NRH70AYRF0YY91STGC`；基线 commit `962eebca`（#239 收尾）。
> 主机：Linux，`pactl`/`paplay`/`pw-cat`/`aplay` 均在；`/dev/snd` 有播放节点。

## 1. 现状：窗口启动 vs `--audio-dump`

| 路径 | 命令 | 实测输出 |
|---|---|---|
| 窗口 | `xvfb-run -a game-shell-pc --frames 600 --scale 1` | `[audio] 实时播放已启用（aplay, S16_LE/44100/mono）` / `600 帧后退出` |
| 离线 | `game-shell-pc --headless --script /tmp/none600.script --frames 600 --audio-dump /tmp/dump600.wav` | `600 帧；房间/地图格变化 1 次` |

两路不是同一个 `PcAudio` 实例：窗口用 `shell.audio`（`PcShell::new` 内），离线用 `script.rs` 里新建的 `PcAudio`；
但走同一实现 `PcAudio::write_reg → frame_boundary`（`crates/game-shell/game-shell-pc/src/lib.rs:199-230`），
窗口径的逐帧消费在 `crates/game-platform/src/runtime.rs:18-40`（`drain_apu → write_reg → frame_boundary`），
与 `--audio-log` 是同一段 drain。

**同一段 PCM 对照**（600 帧、无输入，标题曲起播段）：

| 指标 | 窗口（假播放器捕获 stdin，a24bc342 后=假 `paplay`） | 离线 `--audio-dump` |
|---|---|---|
| 采样数 | 440,991 | 440,991 |
| RMS | 2273.4 | 2273.4 |
| 峰值 | 11926 | 11926 |
| 字节一致 | **完全相同**（`live.pcm == dump 的 frames`） | — |

**版本口径**：上表窗口读数最初在 `8a25a42c`（回退链 aplay 优先、假 `aplay` 捕获）阶段取得；`a24bc342` 后本机窗口改走假 `paplay`（`/tmp/live_pa2.pcm`，120 帧 88,198 采样、RMS 1437.8），最终 HEAD（`a24bc342`）
已改为「有 `/run/user/<uid>/pulse/native` → `paplay` 优先」，本机窗口现在打印
`[audio] 实时播放已启用（paplay, S16_LE/44100/mono）`。两次只是「选中哪个播放器」不同，
合成的 PCM 同源（同一 `PcAudio`），故 §1 的逐字节一致结论对最终代码同样成立。

复现（假播放器只做 `cat` 到文件，不依赖设备）：

```
mkdir -p /tmp/fakebin && printf '#!/bin/sh\ncat > /tmp/live.pcm\n' > /tmp/fakebin/aplay && chmod +x /tmp/fakebin/aplay
PATH=/tmp/fakebin:$PATH xvfb-run -a game-shell-pc --frames 600 --scale 1
printf '1-600 NONE\n' > /tmp/none600.script
game-shell-pc --headless --script /tmp/none600.script --frames 600 --audio-dump /tmp/dump600.wav
```

## 2. 三层排除（点名唯一失败层）

| 层 | 判据 | 读数 | 结论 |
|---|---|---|---|
| ① 合成器无输出 | 离线 WAV 是否非零 | 440,991 采样、RMS 2273.4、峰值 11926 | 排除 |
| ② sink 有数据但设备未启动 | 窗口 sink 的 stdin 是否收到 PCM | 假 `aplay` 捕获 440,991 采样，与离线逐字节相同 | 排除（数据确实到达播放器进程） |
| ③ 设备在跑但只出部分通道 | 窗口 PCM 与离线 PCM 是否同形 | 字节完全一致，四通道内容都在（含音乐包络与 `$4006/$4007` 音高写造成的波形） | 排除 |

⇒ **排除 ①②③ 后，剩余最可能层 = 设备/播放器集成层**：本机追加观测——真 `paplay` 起播后
`pactl list sink-inputs` 出现 `application.name = "paplay"` 的 sink input（即流确实进了 Pulse 默认 sink），
故「设备在跑且收到流」在本机是 A 级；对**用户机器**仍是 B 级推断（无直接观测）：本机 `aplay -q -t raw -f S16_LE -r 44100 -c 1 -` 直喂数据 `rc=0`，
PCM 也确认非静音；因此「窗口无声」只可能发生在「选错播放器/播放器打不开默认设备」这一步——
而原实现 `PcAudio::start_live()` **只写死 `aplay`**，spawn 失败才提示，PulseAudio/PipeWire 会话里
默认设备常只经 `paplay`/`pw-cat` 可见；spawn 成功但进程随后打不开设备时，写失败会**永久静默降级**，
用户只看到启动时那句「已启用」。

## 3. 修复（`crates/game-shell/game-shell-pc/src/main.rs`）

窗口启动改为播放器回退链（最终代码见 `crates/game-shell/game-shell-pc/src/main.rs:443-486`
`start_live_playback` / `pulse_socket_present`），命中谁就报谁：

```rust
aplay -q -t raw -f S16_LE -r 44100 -c 1 -
paplay --raw --rate=44100 --channels=1 --format=s16le
pw-cat --playback --format=s16le --rate=44100 --channels=1 -
```

`start_live_playback(&mut shell.audio)` 逐个尝试 `start_live_with(program,args)`（已有注入缝，不读 env），
成功返回程序名；全部失败才打印「未找到可用播放器（aplay/paplay/pw-cat），本次静默运行」。

**顺序不是死链**：存在 `/run/user/<uid>/pulse/native`（PulseAudio/PipeWire per-user 套接字）时
先试 `paplay`，否则先试 `aplay`。原因：`aplay` 走 ALSA 默认设备，常落到另一张声卡/另一个 ALSA 设备，
而桌面音量控制的默认 sink 是 Pulse 的——这正是「aplay 启动成功但人耳无声」的典型形态。
套接字判定只看文件系统（`pulse_socket_present()`），不读环境变量（AGENTS §3.8）。

本机实测（有 Pulse 套接字，假 `paplay` 捕获）：窗口启动打印 `[audio] 实时播放已启用（paplay, …）`，
`/tmp/live_pa2.pcm` 120 帧 88,198 采样、RMS 1437.8（标题淡入段），`paplay --raw …` 直喂静音数据 `rc=0`。

## 4. 回归

| 项 | 命令 | 读数 |
|---|---|---|
| 跳跃音不复退 | `--start-preset bridge-tourian --script 1-599 NONE/600-601 A/...` + `--audio-log` | f601 `$4000=0x95,$4003=0xB9`（同 #239） |
| 射击音不复退 | #239 的开火脚本 | （核心未改，见 #239 证据；本轮未复跑） |
| 首分歧不动 | `replay --frames 2400 --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --allow-rust-missing` | 首分歧 **f1904 `$0431` 4B**，493/2366（与基线一致；默认无 lag 表时为 f1861 `$0401` 8B） |
| 门禁 | `python3 gates/cli.py check` | PASS=24 FAIL=0 SKIP=3 TOLERATED=1 |

## 5. 未覆盖 / 边界

- 人耳可听性无法在 CI 证明：本机 `aplay` 接受数据 `rc=0`、PCM 与 dump 一致；请 Human 用窗口模式复测，
  或 `game-shell-pc --headless --start-preset bridge-tourian --frames 900 --audio-dump /tmp/bgm.wav` 区分合成与设备。
- 播放器**启动后死亡**（设备被占用/挂起）仍会静默降级——检测子进程存活需要改
  `crates/game-shell/game-shell-pc/src/lib.rs`（本卡写面外），建议单开小卡。
- **`pulse_socket_present()` 是启发式**：只判「存在某个 `/run/user/*/pulse`」，多用户机上可能命中别人的套接字而优先 `paplay`；此后 spawn 成功但连不上自己的 Pulse ⇒ 又退回静默，且当前检测不到「启动后死亡」（同上一条缺陷）。改成按当前 uid 取套接字需要 `$XDG_RUNTIME_DIR`/getuid，会引入 env 钩子或 libc 依赖，未做。
- 只改 `main.rs`（+34 行）；未动合成器/引擎阈值/判定面。
