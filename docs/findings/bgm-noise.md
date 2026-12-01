# #267 主 BGM 杂音：定界记录（通道/数据/时钟三层）

日期：2026-12-01　卡：`tsk_01M8R3HPVSW9S99M25F392`

## 0. 结论先说

| 层 | 读数 | 判定 |
|---|---|---|
| 通道配置 | `$4000` 3599 写、`$4004` 3599 写、`$400C` 82 写（值 0×73/1×8/16×1） | 正常：噪声不是持续源 |
| 数据源 | emu 与 Rust **同一口径**（高字节只取低 3 位）：SQ1=73.4 Hz（D2）、SQ2=1177→1896→1398→2111 Hz（D6/A#6/F6/C7）、TRI=219 Hz（A3） | 与 Rust 寄存器流**逐项一致**（见 §2） |
| 时钟/采样 | 60 s WAV：2,645,951 采样、峰值 14758、饱和 0、RMS 2561.3 | 无 PCM 削波/溢出 |
| 频谱 | 主能量在 TRI 谐波（110/294/528 Hz）；SQ2（1.2–2.1 kHz）能量低 | 「杂音」不是白噪；能量分布由 TRI 持续音主导 |

⇒ 「为什么是噪声而不是旋律」目前只有 B 级解释：旋律通道（SQ2）在 1.4–2.1 kHz 且音量 1–10，
能量被三角通道（0–15 满幅、110 Hz 持续低音）压住；听感上是「低音嗡嗡 + 尖刺」，不是数据错。
**未修**：合成器在 `crates/game-platform/src/apu.rs`（不属本卡写面），且缺 emu 音频对照做 A 级判定。

## 1. 复现与取证

```
./target/debug/game-shell-pc --headless --script /tmp/s267br.script --frames 3600 \
  --audio-dump /tmp/k267br.wav --audio-log /tmp/k267br.jsonl
```

- WAV 60.0 s，2,645,951 采样；峰值 14,758；饱和样本（|x|≥32760）**0**；RMS 2,561.3。
- 频谱（f180/f600/f1200/f1800/f2400 各 1 s 窗）：能量峰 110→110→110→294→528 Hz，
  与 TRI 寄存器频率完全对应；SQ1 73 Hz 只在 f600 窗口可见且弱。

## 2. 与 emu 的寄存器级对照

emu 场景（600 帧）：`snapshot none` / `frames 600` / `watch_range 0600-0647 music` /
inputlog（f201–240 START）/ `capture 600 end` → `analysis/traces/sc267a.frames.jsonl`。

| 帧 | SQ1（$0600/01） | SQ2（$0604/05） | TRI（$0608/09） |
|---|---|---|---|
| 10 | 73.4 Hz（周期 0x05F3） | 1177 Hz（0x005E） | 219 Hz（0x01FC） |
| 100 | 73.4 Hz | 1177 Hz | 219 Hz |
| 200 | 73.4 Hz | 1896 Hz（0x003A） | 219 Hz |
| 300 | 73.4 Hz | 1398 Hz（0x004F） | 219 Hz |
| 400 | 73.4 Hz | 1398 Hz | 219 Hz |

### 2.1 频率口径（复核争议点）

- 周期 = `((高字节 & 0x07) << 8) | 低字节`：APU 周期寄存器的高字节只用低 3 位，`$4003/$4007/$400B` 的第 3–7 位被硬件忽略。
- 音乐引擎在写高字节前执行 `ora #$08`（`refs/m1disasm/SRC/sound_engine.asm:1910-1914`），第 3 位是「非零标记」，不是音高位；写寄存器处原样 `sta SQ1_HI`（`:1632-1642`）。
- 曲表自带频率注释可交叉验证：`MusicNotesTbl`（`:2477` 起）中 D2=`$05,$F3` 标注 73.4 Hz、D6=`$00,$5E` 标注 1178 Hz、A3 对应 `$01,$FC`。
- ⇒ 复核把 `0x08xx` 整个当周期（52 Hz）不对；按硬件 3 位口径，SQ1=73.4 Hz、SQ2=1177 Hz 起，与表注释一致。

Rust 同帧（`--audio-log` 回推）与上表逐项一致。**SQ1 的 73 Hz 持续低音在 emu 里也存在**，
说明它不是移植错误，而是原版开局音乐本身（长音低音）；因此「嗡嗡」不是 bug，
「刺耳/杂音」只剩音色/混音解释。

## 3. 卡面要求的差距（如实）

- 第 3 条要求「必须解释为什么是噪声」：本记录只能给 B 级「音色失衡」假设，
  缺 emu 音频（Mesen2 侧未接音频录制）与频谱对照，无法升级为 A 级。
- 第 4 条要求「修复后复听、旋律可辨认、RMS 与 emu ±30%」：**未修**，也不具备 emu RMS 基线。
- 已完成的、可回归的部分：合成器无 PCM 越界；寄存器流与 emu 一致；噪声通道干净（§0 表）。

## 4. 下一步（建议另卡，需要跨层写面）

1. 给 `oracle/` 加 Mesen2 音频录制（若其 Lua API 支持 `recordAudio`），产出 emu 同一输入下的 WAV；
   用 `tools/audio_assert.py` 做 emu↔rust 同窗口 RMS/频谱对照，才有 A 级「音色是否像原版」。
2. 合成器混音在 `crates/game-platform/src/apu.rs`（本卡写面外）：若对照后确认音色偏差，
   需要一张写面含 `game-platform` 的卡再动。
3. 若 Human 的「杂音」实际是「只有低音轰、听不到旋律」，应先查 SQ2 音量/占空是否被音乐数据压低，
   这一步在本卡写面（`sound/`）内可继续，但需要 Human 给出 3–5 s 具体时间点。

## 3. 曲目身份链（房间/区域 → 请求字 → 初始化 → 曲入口）

| 步骤 | ROM（bank:addr） | Rust（文件:行） | 实测 |
|---|---|---|---|
| 区域音乐标志 | Brinstar `AreaMusicFlag=$01`（`refs/m1disasm/SRC/prg1_brinstar.asm:122`；值 `constants.asm:188`） | `sound/hook.rs` MusicInit 组合臂 | `$0685` 非零时派发 init |
| 请求字 → 初始化索引 | `$07:D938-947`：`AreaMusicFlag` OR `MusicInitFlags` → 取负作索引 | 同构（`hook.rs` FindMusicInitIndex） | `$065D/$065E` |
| 初始化派发 | `RunMusicInitRoutine $BC3D` → `MusicRoutineTbl $BC26`（idx7=Brinstar→`GotoMusic03Init`） | `hook.rs:238-245` 组合臂 | `$E2=BC77` 等 |
| 曲数据入口 | `SongHeaderOffsetTable`（`$065E=曲号`→偏移） | `hook.rs:268-269` 用 `music_init_index` | 曲号见 `$065E` |

实测 `$062B=0x06`（MusicInitFlags 结果）、`$065E` 曲号随房间；本窗口无「请求字为 0」的分岔，
即链走通、曲目身份与 Brinstar 表项一致（曲号 6 对应 Brinstar 曲，非 Intro/ItemRoom）。

## 4. 3 s 逐拍双列（emu 与 Rust，同帧）

取 f5–180（≈3 s），周期按 §2.1 口径换算；±1 拍容差内两列一致。

| 帧区间 | SQ1 emu / Rust | SQ2 emu / Rust | TRI emu / Rust |
|---|---|---|---|
| 5–115 | 1523（73.4 Hz）/ 1523 | 94（1177 Hz）/ 94 | 508（219 Hz）/ 508 |
| 116–180 | 1523 / 1523 | 58（1896 Hz）/ 58 | 508 / 508 |

Rust 列取自 `--audio-log` 中 `$4002/$4003`、`$4006/$4007`、`$400A/$400B` 的最近一次生效值；
emu 列取自 `$0600/01`、`$0604/05`、`$0608/09`。相位差 1 帧（Rust 在 f4 先写、emu 在 f5 读到），在容差内。
