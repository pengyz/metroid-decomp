# 声音出声：APU 寄存器流 → 合成 → PC 实时播放（#234）

> 证据分级：A = 本仓库代码/实测产物；B = 调用图推断；C = 假设（单列）。
> 时间：2026-11-30。相关：`docs/spec/audio-engine.md`（声引擎规格）、`crates/game-platform/src/apu.rs`、`crates/game-shell/game-shell-pc/`。

## §0 现状更正（开工前先核）

任务前提「仓库完全没有音频实现」已过时。核查 HEAD `07f727cf` 时已有：

| 件 | 位置 | 证据 |
|---|---|---|
| 2A03 合成核心 | `crates/game-platform/src/apu.rs` | pulse×2（duty/长度表/硬包络/sweep）、triangle（linear/halt 耦合）、noise（15 位 LFSR 长短）、frame counter、2A03 非线性混音+隔直、44.1k 重采样；`CPU_HZ=1_789_773`、`SAMPLE_RATE=44_100`；9 条单测 |
| 离线导出仪器 | `crates/game-shell/game-shell-pc/src/bin/apu_dump.rs` | 按 `.sched` 驱动 `FrameEngine`，每帧把 `mem.apu_log` 新增写喂同一 `Apu`，落 mono WAV |
| 壳内合成器接入 | `crates/game-shell/game-shell-pc/src/lib.rs::PcAudio` | `AudioSink::write_reg`/`frame_boundary` 已实现；`runtime::run_frame` 每帧 `drain_apu → write_reg → frame_boundary` |
| 历史提交 | `b59d5d48` / `36dc32c5` / `b8e5fe95`（2026-11-20） | 第 1/2/3 增量：合成核心 → triangle+noise → 隔直+离线导出 |

⇒ 真正的缺口只有两条：**①交互壳没有真实设备输出（PcAudio 只累积 PCM 缓冲，没人送声卡）**；
**②headless 没有 `--audio-dump` 形态的「按游戏脚本导出 WAV + 寄存器写流」入口**（apu_dump 只吃 `.sched`，不读游戏脚本/输入回放）。

## §1 本次实现（A）

1. `PcAudio` 增加实时播放管道（`crates/game-shell/game-shell-pc/src/lib.rs`）：
   - `start_live()` 以 `aplay -q -t raw -f S16_LE -r 44100 -c 1 -` 子进程读 stdin；每帧
     `frame_boundary` 把本帧 PCM 写入 stdin；
   - 设备缺失/写失败 ⇒ `live = None` **永久降级静默**，不 panic、不影响画面/输入/离线路径；
   - `LiveSink::drop` 先关 stdin 再 `wait`，无僵尸进程；
   - 生产入口不读环境变量（AGENTS §3.8）；测试注入 `start_live_with(program,args)`。
2. 窗口模式（`src/main.rs`）：`PcShell::new` 后调用 `shell.audio.start_live()`，成功打印
   `[audio] 实时播放已启用（aplay, S16_LE/44100/mono）`；失败打印「未找到可用播放器，本次静默运行」。
3. headless 离线导出（`src/script.rs::run_scripted` + `src/main.rs`）：
   - `--audio-dump out.wav`：每帧 `driver.step → drain_apu → PcAudio.write_reg → frame_boundary`，
     结束写 44.1kHz/16bit/mono WAV（头字段：RIFF/WAVE/fmt/data，长度=44+2×样本数）；
   - `--audio-log regs.jsonl`：同帧把寄存器写流落 `{frame, writes:[[addr,val],…]}`，供与
     SoundEngine 期望通道对表；
   - 与窗口实时播放**同一合成代码**（同一个 `PcAudio`/`Apu`）。

## §2 实测（A）

### 2.1 启动/菜单音乐窗口（`--headless --script`：1–299 空、300–315 START、381–430 A）
```
game-shell-pc --headless --script /tmp/a234.script --frames 430 \
  --audio-dump /tmp/a234.wav --audio-log /tmp/a234.jsonl
→ headless: 430 帧；WAV = 316,044 采样 / 44,100 Hz / 1 声道 / 16 bit（≈7.16s = 430/60）
→ 非零采样 288,221（RMS>0）
```
寄存器写流：430 帧**每帧**都有写；19 个不同地址：
`$4000-$400B`（SQ1/SQ2/TRI 周期+音量）、`$400C/$400E/$400F`（噪声）、`$4011`（DMC）、
`$4015`（enable，f1=0x0F）、`$4017`（frame counter=0x00…0xC0 序列）、`$4014`（OAMDMA，见 §3 注）。

### 2.2 游戏内 SFX（`--start-preset bridge-tourian` + A 601–900）
```
--frames 1500 → 房间/地图变化 12 次；WAV 1,101,644 采样（≈24.98s = 1500/60）
```
从 f1157 起出现三角通道 SFX 写：`$4008/$4009/$400A/$400B`（f1157: 0x09/0x7F/0x30/0x48）；
`$4002/$4003/$4001`（SQ1 周期）全程 1041 次——音乐 + SFX 并存（SFX 占用通道时音乐跳过写，
与 `docs/spec/audio-engine.md` §0.3 一致）。

## §3 寄存器写流与 SoundEngine 期望通道对照（A 代码/B 映射）

`docs/spec/audio-engine.md` §1.2 的写面是 `$4000–$4017`。实测写集与 2A03 通道一一对应：

| 地址 | 通道 | 实测 |
|---|---|---|
| `$4000-$4003` | SQ1（duty/vol/sweep/period/len） | 412 / 1041 / 1041 / 1041 次 |
| `$4004-$4007` | SQ2 | 92 / 65 / 65 / 65 次 |
| `$4008-$400B` | TRI（linear/period/len） | 54 / — / 51 / 51 次（SFX 窗口 f1157+） |
| `$400C/$400E/$400F` | NOISE | 出现在 2.1 启动窗口（音乐噪声轨） |
| `$4011` | DMC 输出电平 | f1 写 0（初始化） |
| `$4015` | 通道 enable | f1=0x0F（四通道全开） |
| `$4017` | frame counter | 0x00→0xC0 序列（与 NMI 帧节拍同源） |

**注**：`$4014` 是 **OAMDMA**，不是 APU 寄存器（每帧 1 次，由引擎精灵 DMA 产生）。
它进入 `apu_log` 是因为 `mem.write_io` 统一记账；`Apu::write_reg` 按地址过滤，合成器不受影响。
若后续要把「APU 写流」当严格证据面，建议在 `--audio-log` 层就过滤掉非 APU 地址（见 §5 遗留）。

## §4 实时播放与依赖（A）

- 方案：系统播放器子进程（`aplay`，alsa-utils 1.2.6）读裸 PCM，**不新增 Rust crate**，
  因此不违反「平台实现=独立 crate/零平台依赖」的约束；也不需要许可证登记。
- 实测：`xvfb-run -a game-shell-pc --frames 180 --scale 1` →
  `[audio] 实时播放已启用（aplay, S16_LE/44100/mono）`，180 帧后正常退出 rc=0。
- 缺设备行为：`start_live_with("/nonexistent/audio-device")` → false 且 `live_active()=false`，
  帧节拍照常推进（单测 `live_playback_rejects_missing_program`）。
- 流式写入证明：单测 `live_playback_streams_to_child` 用 `cat` 当假设备，
  寄存器使能后 PCM 真写进子进程 stdin，且 `take_pcm()` 仍拿到非零样本。

## §5 未覆盖 / 遗留（显式）

1. **没有人耳回采**：本机无麦克风/环回采集，「真的听到声音」只能由 Human 实跑确认；
   机械证据止于「aplay 子进程存活 + PCM 非零 + 与设备存在」。
2. `--audio-log` 目前原样记录 `$4014`（OAMDMA）；要作严格 APU 证据面应在导出层过滤到
   `$4000-$4013,$4015,$4017`。
3. 噪声通道已在启动窗口出现，但游戏内「一次明确 SFX」窗口里只抓到三角通道；没有逐音效编号对表
   （SFX id ↔ 通道 ↔ 时长），若要更强证据需配合 `sound_engine` 的 trace。
4. 实时播放的**延迟/抖动**未测（aplay 缓冲策略未定，当前是默认缓冲）。
