# NMI 首拍音乐 tick：`$0640/$0642` 恒差 1 的最小变更规格

状态：规格（crates 零改动）。证据等级 A=ROM 字节/双侧实测，B=代码语境推断，C=假设。
写面：本文件。上游：#252/#255。

## 0. 结论

1. **不是漏调用**。ROM `NMI 07:C0D9` 在 `$1A` 超帧门之外无条件 `jsr SoundEngine`（`prg7_engine.asm:225-294`，调用点 `07:C103`）；`SoundEngine $B3B4` 的四条 jsr 是 NoiseInit→MultiInit→TriInit→MusicLoop（`refs/m1disasm/SRC/sound_engine.asm:400-403`）。Rust `frame/nmi.rs:55` 同样在 `$1A` 门外调用 `sound_engine`，四链表 `nmi.rs:236-244` 与 ROM 同序，**没有漏链项**。
2. **差 1 是开局音乐计数起点**：f7 两侧是 emu `$0640=0x51` / Rust `0x50`（`0x53` 是 f5 的值，见 §1.3），此后每帧同速递减，差值恒 1（f7/f8/f30/f60/f120）。方向要说清：`$0640` 是**剩余长度计数**，数值小=已多推进；所以不是「Rust 慢一拍」，而是 **Rust 在音乐 init 那一拍多推进了一次**。这与 `bgm-fix.md` §2.5 原文「Rust 慢一拍」相反，按本卡实测更正。
3. 机制候选（B）：`RunMusicLoopRoutine $BC36`→MusicNNInit→`InitializeMusic $BF19` 把 `$0640-$0643` 写成 `1`，随后 `jmp UpdateAllMusicChannels` 在同一拍进入 `UpdateMusicChannel`；ROM 的这一拍只完成「装载首音符 + 设长度」，Rust 在同一拍又多走了一次长度递减/音符装载。结果：新曲第一个可观测长度比 emu 小 1。
4. 最小变更（不改 NMI 调用、不改 SoundEngine 四链）：给「本拍刚初始化」的 SQ1/SQ2/Tri 通道加**一次性跳过**，让 init 那一拍不执行 `dec $0640-$0642`；Noise `$0643` 不覆盖（它两侧本就匹配）。不是跳过整个 `SoundEngine`（会丢 `$4017` 与 SFX 链），也不是给 `$0640` 初值+1（会污染所有曲目、且与 ROM `InitializeMusic` 初值1 不符）。

## 1. ROM 侧：首拍调用时点与次数（A）

### 1.1 NMI

`prg7_engine.asm`（`NMI: ; 07:C0D9`）：

```text
lda NMIStatus / bne @endIf_A     ; $1A!=0 跳过 PPU 工作体
... CheckPaletteWrite/CheckVRAM/WritePPUCtrl/WriteScroll/ReadJoyPads ...
@endIf_A: jsr SoundEngine         ; 07:C103 —— 无条件
jsr UpdateAge
ldy #$01 / sty NMIStatus
rti
```

- `SoundEngine` 在 `$1A` 门**外**，超帧也执行（与 Rust 一致）。
- `SoundEngine` 每次调用固定 4 条 jsr（`:400-403`），`ClearInitFlags $B3D6` 清 6 旗；无「首帧特判」。

### 1.2 MusicLoop → init 链

```text
RunMusicLoopRoutine $BC36
  lda MusicInitFlags / beq ...     ; $0685
  FindMusicInitIndex               ; $BE5E 族
  GotoMusicNNInit                  ; $BC3D/$BC... 表
  InitializeMusic $BF19            ; $0640-$0643←1；13B 曲头
  jmp UpdateAllMusicChannels $BAA5
```

关键：`InitializeMusic` 只写初值 `1`；同拍 `jmp UpdateAllMusicChannels` 装载首音符并把长度改成曲头给出的值。ROM 的首个可观测长度 = 曲头值，之后每帧减 1。

### 1.3 emu 实测（A）

探针 `analysis/traces/case-nmi255.*`（16 帧，capture 1–8）与 `case-nmi255b.*`（130 帧，capture 7/8/30/60/120）：`inputlog movies/lordtom-metroid-100p.inputlog`、`sample_point endFrame`、watch `$0640-$0643/$066A/$066B/$066E/$065E/$068D`、cputrace `C0D9/C103/B3B4/B2B6`。

| f | `$0640` | `$0641` | `$0642` | `$0643` | `$066A` | `$066B` | `$066E` | `$065E` | `$068D` |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | 00 |
| 2 | 00 | 00 | 00 | 00 | 00 | 00 | 00 | FF | 00 |
| 5 | 53 | 6F | 53 | 6F | 03 | 03 | FF | FF | 10 |
| 6 | 52 | 6E | 52 | 6E | 04 | 04 | FF | FF | 10 |
| 7 | 51 | 6D | 51 | 6D | 05 | 05 | FF | FF | 10 |
| 8 | 50 | 6C | 50 | 6C | 06 | 06 | FF | FF | 10 |
| 30 | 2F | 05 | 2F | 01 | 03 | 01 | FF | FF | 80 |
| 60 | 11 | 05 | 11 | 01 | 09 | 01 | FF | FF | 80 |
| 120 | 05 | 05 | 05 | 01 | 09 | 01 | FF | FF | 80 |

注意：cputrace 的 `f=` 是 Mesen `frameCount`，与 capture 的本地帧号不同源；本卡**不**用 cputrace 帧号当比较帧，只用它证明每次 NMI 恰好一次 `C0D9→C103→B3B4→B2B6`（`case-nmi255.cputrace.log` 的 hf=1..16 每行组恰好一组）。

## 2. Rust 侧逐项对照（A/B）

| 项 | ROM | Rust | 判断 |
|---|---|---|---|
| NMI 调 SoundEngine | `C103` 无条件 | `frame/nmi.rs:55` `nmi_body` 末 `sound_engine`，在 `$1A` 门外 | 一致 |
| 四链顺序 | Noise→Multi→Tri→MusicLoop | `nmi.rs:236-244` 四元组同序 | 一致 |
| MusicLoop 旗 | `$065D`（B2B6） | `MUSIC_LOOP`→`0xB2B6` | 一致 |
| init 与 update 同拍 | `InitializeMusic`→`jmp UpdateAllMusicChannels` | `sound/hook.rs:275` `initialize_music` 后 `update_all_music_channels` 同拍 | 结构一致，但首拍多推进 |
| `$0640-$0643` 初值 | `InitializeMusic $BF19` 写1 | `sound/mod.rs:816-828` 写1 | 一致 |

Rust 实测（`/tmp/r242/rust.state.jsonl`，IRAM 偏移 `(addr-0x100)*2`；按本卡复核逐地址解出）：

| f | `$0640` | `$0641` | `$0642` | `$0643` | `$066A` | `$066B` |
|---|---|---|---|---|---|---|
| 7 | 50 | 6C | 50 | 6C | 06 | 06 |
| 8 | 4F | 6B | 4F | 6B | 07 | 07 |
| 30 | 2E | 04 | 2E | **01** | 04 | **01** |
| 60 | 10 | 04 | 10 | **01** | 09 | **01** |
| 120 | 04 | 04 | 04 | **01** | 09 | **01** |

与 emu 同帧差：

- `$0640/$0641/$0642` 在 f7/f8/f30/f60/f120 全部 **emu = Rust + 1**；
- `$0643` 在 f30/f60/f120 **两侧都=01**，f29 从 `57` 跳到 `01`（通道 B 换音符/重置）；它不是「少跑一拍」的通道，guard 不能覆盖它；
- `$066A` f7/f8/f30 是 Rust 大 1（emu05/rust06…），f60/f120 两侧都=09；`$066B` f30 起两侧都=01。⇒ `$066A/$066B` 是首拍差的后效，不是独立常差；本卡只把 `$0640-$0642` 当主判据，`$066A/$066B` 作旁证。

## 3. 最小变更规格（伪代码）

### 3.1 方案 A（推荐）：init 拍一次性 guard（只覆盖 `$0640-$0642`，且只跳 dec）

在 `FrameEngine`（`frame/engine.rs`）加一个 **Rust-only** 字节 `music_init_guard: u8`（bit0=SQ1、bit1=SQ2、bit2=Tri；bit3=Noise **不置位**；不进 RAM、不进存档）。

**guard 的置位点在 init 的首个 update 完成之后，不是 init 之前**。ROM 的实际时序是：
`InitializeMusic` 写 1 → 同拍 `UpdateAllMusicChannels`：通道更新先 `dec`（1→0）→ 命中 0 → 装载首音符/长度（得到 `0x51`）。这一拍必须完整保留；多出来的是**同一 SoundEngine 里该通道的第二次 update**（再 `dec` 一次，`0x51→0x50`）。guard 只拦第二次的 `dec`，不拦装载。

```text
sound_engine(mem, guard):
    ... 现有静音/暂停分支不变 ...
    for (flag, block) in SOUND_CYCLES:
        sound_dispatch_chain(mem, flag, block, guard)
    clear_init_flags(mem)

# 仅 MusicLoop 分支、且本次消费到 InitializeMusic：
if MusicInitFlags != 0:
    initialize_music(...)                       # $0640-$0643 ← 1
    update_all_music_channels(mem, guard=0)     # 第一次：正常 dec 1→0 并装载首音符，$0640=0x51
    guard |= 0x07                               # 只标 SQ1/SQ2/Tri；arm 给同拍第二次 update
    # 若同一 SoundEngine 内 MusicLoop 还会再次 update（现实现即如此），第二次带 guard 调用
    update_all_music_channels(mem, guard=0x07)
    guard = 0                                   # 本拍末清
else:
    update_all_music_channels(mem, guard)
```

`UpdateMusicChannel` 的最小改动——**只跳过前导 `dec`，其余照跑**：

```text
fn update_music_channel(..., guard_bit: bool):
    # 原：b.instr_delay = b.instr_delay - 1
    if !guard_bit:
        b.instr_delay = b.instr_delay.wrapping_sub(1)
        ev.push((0x0640 + ch_addr, b.instr_delay))
    # 不 return！继续走下面的 instr_delay != 0 判定与装载链
    ... 原逻辑 ...
```

这样：guard 那一次调用不递减（`0x51` 保持），`instr_delay!=0` 正常进入「未到点移交」返回；首音符与长度装载仍由第一次 update 完成。`$066A/$066B` 的期望值因此保持 05/06，不需要放宽。

Noise 通道（`$0643`）不置 guard：emu/Rust 在 f30+ 都=01，若跳过会把它改成02，反而制造新差。

### 3.2 方案 B（备选，不推荐）

把 `sound_engine` 从 `nmi_body` 末尾整体前移到 `nmi_handler` 开头、`$1A` 门之前。形态上更接近「NMI 先于主循环」，但会改变 `$4017` 与 PPU 写序、影响所有 SoundEngine 事件时序；diff 面远大于方案 A，且无法解释「只差1次 dec」。

### 3.3 禁止项

- 不把 `$0640-$0643` 初值从1改成2（所有曲目、所有重开都会偏）。
- 不跳过整个 `SoundEngine` 或 `ClearInitFlags`。
- 不给 Noise `$0643` 置 guard。
- 不加 `if f==7` 之类帧号特判；按「本拍刚初始化」状态判定。
- 不改 `$0640/$0642` 的位宽/递减方向。

## 4. 可证伪判据

### 4.1 期望值表（修复后，双侧逐值相等；emu 值来自 `case-nmi255b` captures f7/f8/f30/f60/f120）

| f | `$0640` | `$0641` | `$0642` | `$0643` | `$066A` | `$066B` |
|---|---|---|---|---|---|---|
| 7 | 51 | 6D | 51 | 6D | 05 | 05 |
| 8 | 50 | 6C | 50 | 6C | 06 | 06 |
| 30 | 2F | 05 | 2F | 01 | 03 | 01 |
| 60 | 11 | 05 | 11 | 01 | 09 | 01 |
| 120 | 05 | 05 | 05 | 01 | 09 | 01 |

`$0640/$0641/$0642` 是主判据；`$0643` 保持匹配（f29 重置）；`$066A/$066B` 作旁证，f60 起必须自然收敛。

### 4.2 失败长什么样

- f7 `$0640` 仍 `50`：guard 没生效（或只跳过 MusicLoop 的 init，没跳过 update）。
- f7 变 `52`：跳了两次（init 和下一拍都被 guard 命中）。
- f7 对齐但 f8 起又开始拉大：guard 清空点错，应在本拍末清。
- `$0640` 对齐但 `$0643` 变 `02`：guard 覆盖到了 Noise，违反 §3.3；应只置 bit0..2。
- f30/f60 `$0643` 仍 `01` 但期望也 `01` ⇒ 正常；若把 01 当失败会误判。

### 4.3 否证后的替代解释

若方案 A 修后 f7 对齐但 f30 又不齐，说明不是 init 拍问题，而是 `UpdateMusicChannel` 的帧率/长度表口径；此时应把规格改列「`$0640-$0643` 递减点与 `$066A/$066B` 递增点的帧内先后」，不得继续加 offset。

## 5. 边界

- 本卡只写本文件；`crates/` 零改动；实现卡须改 `frame/nmi.rs`、`frame/engine.rs`、`sound/hook.rs`、`sound/music.rs` 四处（写面不在本卡）。
- A 级：ROM 调用点/四链、NMI 无条件、双侧 f7/f8/f30/f60/f120 值、`$0640` 是递减计数。
- B 级：init 拍多一次更新、guard 的位置与清空点。
- C 级：`$066E` 的 FF/00 差属于同族但不是本卡判据。
- 复跑命令：
  `python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 120 --range 0600-06ff --out /tmp/v255`
  `analysis/traces/case-nmi255.*`（Mesen 探针，16 帧，capture 1–8）
