# sound 批（第 4 批）S1 — 声音 RAM 面字段契约与访问器面

状态：**本批关闭**（S1 契约经两轮独立复核 fail→pass；S2 实现 `4c148010` 经实施方自验 + 5 条变异实测；S4/S5 读数见 §7.1）。
范围裁定见 `docs/design/ram-layer-retirement-plan.md` 第 4 批行；本文只裁「字段 / 访问器 / 迁移与验收」，不改行为。

## 1. 范围

- **本批收口对象**：声音状态区 `$0600-$068D`（140 B，`refs/m1disasm/SRC/constants_ram.asm` 的
  `Music*`/`SFX*` 族）的**生产面裸调用**，以及 zp `$E0-$E5`（瞬时指针 scratch）的具名化。
- **非目标（明确不迁）**：

| 项 | 理由 |
|---|---|
| APU `$4000-$4013` 写（`write_io`） | 硬件寄存器面，不是 RAM 业务字段 |
| `apu_log` 观测器（`frame/engine.rs drain_apu_log` 等） | 计划明令「别把 apu_log 误迁」 |
| 曲谱 / SFX 数据（`$B200-$B289`、曲头、流） | ROM 数据面，走 `game_data::assets` |
| zp `$E0-$E5` 并入业务 struct | 双语义 scratch（见 §2.4），只做显式命名访问器 |
| `$0682 SFXSQ2InitFlags` | asm 注「never used」（CR 1147），不建访问器。**限定**：`frame/nmi.rs:184-195 clear_init_flags` 经 `ram_map::SFX_SQ2_INIT` 每帧写 0，字节并非无人触碰，只是无人置位/读旗 |
| `$060C/$060D SpareMem060A` | 保留区，不建访问器（见 §7.2） |
| `sound/hook.rs` 内 `LOADER_MAP` 的 ROM 窗口址 | ROM 地址，非 RAM 状态 |

## 2. 面与字段表（asm 锚，A 级）

### 2.1 音乐通道帧态（`$0600-$064B`）

| 地址 | asm 名 | CR 行 | 语义 / 使用点 |
|---|---|---|---|
| `$0600/$0601` | `MusicSQ1PeriodLow/High` | 1001-1002 | 音乐周期（SE 1902-1914 `sta MusicSQ1PeriodLow,x`，x=0,4,8） |
| `$0604/$0605` | `MusicSQ2PeriodLow/High` | 1007-1008 | 同上（x=4） |
| `$0608/$0609` | `MusicTriPeriodLow/High` | 1014-1015 | 同上（x=8） |
| `$0607` | `LoadMusicSQ1SQ2PeriodsFlag` | 1012 | SFX 刚结束时置非 0，表示需把音乐周期/扫频恢复到 APU；恢复后清零（SE 802/1020 `inc`、1622-1628 读到即清） |
| `$0620-$0623` | `MusicSQ1..NoiseInstrLength` | 1036-1039 | 音符剩余帧数（SE 1756-1986） |
| `$0624-$0627` | `MusicSQ1..NoiseRepeatCounter` | 1041-1044 | 重复计数 |
| `$0628/$0629` | `MusicSQ1/SQ2DutyEnvelope` | 1046-1047 | 音量+占空比（SE 1595-1603 `SetVolumeAndDisableSweep`） |
| `$062A` | `MusicTriLinearCount` | 1048 | 三角线性计数 |
| `$062B` | `NoteLengthTblOffset` | 1050 | 音长表偏移 |
| `$062C` | `MusicLoopsOnEnd` | 1051 | 曲终是否循环（SE 421-427 `EndOrLoopMusic`） |
| `$062D` | `MusicTriCounterCntrl` | 1052 | 三角 length 控制 |
| `$062E/$062F` | `MusicSQ1/SQ2VolumeEnvelopeIndex` | 1055-1056 | 音量包络表项号 |
| `$0630-$0637` | `MusicSQ1/SQ2/Tri/NoiseBase`（4×2B） | 1057-1064 | 通道流基址（SE 1786-1798 `UpdateMusicChannel`） |
| `$0638-$063B` | `MusicSQ1..NoiseInstrID` | 1066-1069 | 指令号 |
| `$063C-$063F` | `MusicSQ1..NoiseRepeatID` | 1071-1074 | 重复指令号 |
| `$0640-$0643` | `MusicSQ1..NoiseInstrDelay` | 1076-1079 | 指令延迟 |
| `$0648/$0649` | `MusicSQ1/SQ2Sweep` | 1083-1084 | SE 1595-1599 写 `$7F` 关扫频 |
| `$064A` | `MusicTriSweep` | 1085 | asm 注「not used」 |
| `$064B` | `ThisSoundChannel` | 1087 | 当前通道（0/4/8/0C） |

### 2.2 通道控制与全局（`$064D-$066D`）

| 地址 | asm 名 | CR 行 | 语义 / 使用点 |
|---|---|---|---|
| `$064D` | `CurrentSoundFlags` | 1091 | 本轮 SFX/music 旗副本（SE 563） |
| `$0652` | `NoiseUsedBySFX` | 1095 | 噪声通道被 SFX 占用 |
| `$0653-$0655` | `SQ1/SQ2/TriUsedBySFX` | 1096-1098 | 通道被 SFX 占用 |
| `$065C` | `ChannelType` | 1102 | 通道类型（0..4，SE 581 `sta ChannelType`，580 取数） |
| `$065D` | `MusicLoopFlags` | 1103 | 循环旗（SE 425-426） |
| `$065E` | `MusicInitIndex` | 1104 | 曲号（SE 2128-2143 `FindMusicInitIndex`） |
| `$066A/$066B` | `MusicSQ1/SQ2VolumeIndex` | 1120-1121 | 音量数据下标 |
| `$066C/$066D` | `MusicSQ1/SQ2VolumeData` | 1123-1124 | 占空比+本帧音量 |

### 2.3 init / cont 旗（`$0680-$068D`）

| 地址 | asm 名 | CR 行 | 语义 / 使用点 |
|---|---|---|---|
| `$0680` | `SFXNoiseInitFlags` | 1145 | 噪声 SFX init；bit0=`SilenceMusic`（SE 390-392 `lsr/bcs`） |
| `$0681` | `SFXSQ1InitFlags` | 1146 | SQ1 SFX init |
| `$0683/$0684` | `SFXTriInitFlags`/`SFXMultiInitFlags` | 1148-1149 | 已由 `sound::state::SoundInitFlags` 认领（**不新增**同址访问器） |
| `$0685` | `MusicInitFlags` | 1151 | 音乐 init |
| `$0688-$068C` | `SFXNoise..MultiContFlags` | 1157-1161 | SFX continue 旗 |
| `$068D` | `MusicContFlags` | 1163 | 当前播放音乐旗（SE 2115-2121 `ContinueMusic`） |

### 2.4 zp `$E0-$E5`（双语义）

| 地址 | 语义 A | CR | 语义 B | CR |
|---|---|---|---|---|
| `$E0/$E1` | `APURegisterPtr`（SE 313-318 `LoadSFXData@Common`） | 781-782 | `SoundRoutineTablePtr`（SE 570-579 `GetSoundRoutine`） | 783-784 |
| `$E2/$E3` | `SFXDataPtr`（SE 320-324） | 786-787 | `SoundRoutinePtr`（SE 611-615） | 788-789 |
| `$E4/$E5` | `GetSoundRoutineDataPtr`（SE 565 `stx`、567 `sty`） | 791-792 | — | — |

同址不同名是**两条互不相交的执行路径**（SFX 数据装载 vs 声音例程分派），不是同一状态。

## 3. 生产面盘点（A 级，本次实测）

口径：`tools/raw_surface.py --list` + `gates/cli.py arch_coupling_scan`。

| 文件 | 生产裸调用 | 具体点 | 处置 |
|---|---|---|---|
| `sound/hook.rs` | 20（行 1-415；416 起为 `#[cfg(test)]`） | `:26/:27` `$0680` RMW；`:107` 动态 `flag_addr` 读；`:113` 事件写环；`:120` `FindMusicInitIndex` 写环；`:127/:128` `$00E0/$00E1`；`:299` MusicNNInit 事件写；`:304/:305` `$0630/$0631` 基址；`:325` `HandlerOutcome.ram_events`；`:346` `read_music_frame_state` 读闭包；`:379` `$068D`；`:387/:388` 基址；`:399` `out.events`；`:406` `$062C`；`:407` `$068D←0`；`:410` `$068D`；`:411` `$065D` | **迁 11**（`:127/:128/:304/:305/:379/:387/:388/:406/:407/:410/:411`）；`:26/:27` = `$0680` RMW，已用具名常量 `sound::addrs::NOISE_INIT`（单一实现面，不计 arch-coupling，保留）；`:107/:113/:120/:299/:325/:399` = 事件写环 / 动态地址（§5.2，本批不做）；`:346` = 字面量字段**读**闭包（§5.2） |
| `sound/mod.rs` | 4（`:296-:299` `load_sfx_data_sq1`，调用者 `frame/nmi.rs:221`） | `$00E0-$00E3` | **全迁**（复用 `set_apu_register_ptr` / `set_sfx_data_ptr`） |
| `sound/state.rs` | 2（`SoundInitFlags::project` `:295/:296`；arch-coupling **direct** 口径，raw_surface 整文件豁免、不计 846） | `out.ram[lo]` / `out.ram[lo+1]` 直接索引 | **仍留**（本批不做，见 §7.1；§4.3 的 `set_ram_byte` 计划**未执行**） |

**棘轮基线（迁移前实测）**：
- `data/status/raw_surface.json` 总数 **846**；`sound/hook.rs=20`、`sound/mod.rs=4`（`mod.rs` 的 4 处被误算为 test，因 `:206` 就有 `#[cfg(test)]`，见 §7.1）。
- `gates/cli.py` arch-coupling 全局 **1008 指纹 / 1429 点**（账本 1312/1893）；sound 当前 **46 点** = hook 35（11 生产 + 24 测试）+ state 4（2 生产 + 2 测试）+ state lit 3 + mod 4。

## 4. 访问器契约

放置位置：**`crates/legacy-core/src/frame/memory.rs`** 的 `impl Manager`。理由（门禁事实，非偏好）：
`tools/raw_surface.py` 豁免 `frame/memory.rs`、`memmap/raw.rs`、`memmap/storage.rs`、`memmap/observe/frame_face.rs`；
`gates/cli.py` 的 `ARCH_COUPLING_DIRS` 含 `sound`、**不含 `frame`/`memmap`**。放在 `sound/` 或 `memmap/` 只会把点搬到另一个棘轮下。

### 4.1 单字段

| 访问器 | 地址 | 方向 | asm 锚 |
|---|---|---|---|
| `music_loops_on_end()` | `$062C` | R | CR 1051 / SE 423 |
| `music_cont_flags()`（已有 `sound/state.rs:202`）+ `set_music_cont_flags(v)`（`frame/memory.rs`） | `$068D` | R/W | CR 1163 / SE 2117、457-469；读写分置两文件，S3 随 `:346` 迁移统一到同一文件 |
| └ 读写分置说明：getter 留在 `sound/state.rs`（已被 `:379/:410` 消费），setter 落 `frame/memory.rs`（唯一写入口）；同字段分置不触发编译错误，但写侧仍只有一个实现面 | | | |
| `set_music_loop_flags(v)` | `$065D` | W | CR 1103 / SE 425-426 |
| `music_init_index()` / `set_music_init_index(v)`（**已有** `sound/state.rs:49/:53`，同为 `Manager` 固有方法、跨 impl 块亦触发 E0592 ⇒ 本批**不新增**） | `$065E` | R/W | CR 1104 / SE 2128-2143 |
| `note_length_tbl_offset()` | `$062B` | R | CR 1050 |
| `tri_counter_cntrl()` | `$062D` | R | CR 1052 |
| `load_music_sq12_periods_flag()`（**已有** `sound/state.rs:199`；setter `set_load_music_periods_flag` 已有 `:141`） | `$0607` | R | CR 1012 |
| `this_sound_channel()` | `$064B` | R | CR 1087 |
| `current_sound_flags()`（已有 `sound/state.rs:31`） | `$064D` | R | CR 1091 |
| `apu_register_ptr()`/`set_apu_register_ptr(lo,hi)`（**已有** `sound/state.rs:146/:152`，同址 `$E0/$E1` 的**唯一**写点） | `$00E0/$00E1` | R/W | CR 781-782（语义 A）/ CR 783-784（语义 B） |
| `get_sound_routine_data_ptr()` / `set_get_sound_routine_data_ptr(lo,hi)` | `$00E4/$00E5` | R/W | CR 791-792 / SE 565、567 |

同址双语义（`$E0/$E1`、`$E2/$E3`）：**写侧只允许一个 setter**（`set_apu_register_ptr` / `set_sfx_data_ptr`），避免同一地址两个写入口；读侧如需区分语义，用注释标明当前调用点属哪条路径，不新增第二个 getter。

### 4.2 数组 / 基址 + 通道索引（`ch` 只在 asm 合法域内暴露）

| 访问器 | 地址式 | 合法 ch | asm 锚 |
|---|---|---|---|
| `music_channel_base(ch) -> u16` / `set_music_channel_base(ch, u16)` | `$0630 + ch*2` | 0..4 | CR 1057-1064 / SE 1786-1798 |
| `music_instr_length(ch)` | `$0620 + ch` | 0..4 | CR 1036-1039 |
| `music_repeat_counter(ch)` | `$0624 + ch` | 0..4 | CR 1041-1044 |
| `music_instr_id(ch)` | `$0638 + ch` | 0..4 | CR 1066-1069 |
| `music_repeat_id(ch)` | `$063C + ch` | 0..4 | CR 1071-1074 |
| `music_instr_delay(ch)` | `$0640 + ch` | 0..4 | CR 1076-1079 |
| `music_duty_envelope(ch)` | `$0628 + ch` | **0..2** | CR 1046-1047（ch2/ch3 落 `$062A/$062B`，别名，不暴露） |
| `music_volume_envelope_index(ch)` | `$062E + ch` | **0..2** | CR 1055-1056（ch2/ch3 越界到 `$0630/$0631`，不暴露） |
| `music_sweep(ch)` | `$0648 + ch` | **0..3** | CR 1083-1085（ch3 越界到 `$064B`，不暴露） |
| `music_used_by_sfx(ch)` | `$0653 + ch` | **0..3** | CR 1096-1098（ch3 越界到 `$0656`，不暴露） |
| `music_period_lo(ch)` / `music_period_hi(ch)` | `$0600 + ch*4` / `$0601 + ch*4` | **0..3** | CR 1001-1002/1007-1008/1014-1015（SE 1902-1914 只对 x=0,4,8 存周期；ch3 = `$060C/$060D SpareMem060A`，不建） |
| `music_volume_index(i)` / `music_volume_data(i)` | `$066A + i` / `$066C + i` | **0..2** | CR 1120-1124 |

**S2 落地子集（有生产消费点）**：`music_channel_base(ch)`（消费点 `:304/:305/:387/:388`）、§4.1 的 `music_loops_on_end()`（`:406`）、
`set_music_cont_flags(v)`（`:407/:410`）、`set_music_loop_flags(v)`（`:411`）、`set_apu_register_ptr`（已有，`:127/:128`）。
**S3 预备 API（本批仅测试消费，非死 API）**：`set_music_channel_base(ch, v)`、`set_music_loops_on_end(v)`、`music_loop_flags()`——
对应写点/读点：`set_music_loops_on_end` 写点 `SE 453`（`ClearSpecialAddresses` 清 `$062C`）；`music_loop_flags` 读点 `SE 2097`
（`RunMusicLoopRoutine`）；`set_music_channel_base` 写点 `SE 1786-1798` 初始化路径；`music_channel_base` 读点在 `:346` 读闭包——均随 S3 接入；
本批由 `tests_sound_ram_face` 与 `end_or_loop_music_*` 测试覆盖，删除反而会失去回归锚。
**其余单字段 / 数组访问器登记为 S3 预备 API**：`note_length_tbl_offset`、`tri_counter_cntrl`、`this_sound_channel` 等的唯一读点是
`:346` 读闭包（§5.2），S2 不迁该闭包，随它迁移时一并落；`get_sound_routine_data_ptr`（`$E4/$E5`）不在该闭包 18 个地址内，
其唯一写点是 `sound/mod.rs:137-138` 的事件产出（`ev.push((0x00E4, low))`/`(0x00E5, 0xB2)`），S2 无消费点，同样延后。
先建无人调用的访问器即死 API，故本批只落有生产消费点的子集。

越界分支（ch 超出合法域）**不提供访问器**，调用方须按 asm 语义另走既有通道。

### 4.3 `NesImage` 写口

`crates/legacy-core/src/memmap/storage.rs` 增加 `pub fn set_ram_byte(&mut self, addr: u16, v: u8)`（写 `self.ram[(addr & 0x7FF) as usize]`）。
`SoundInitFlags::project` 改走该口，消除 `sound/state.rs` 的两条 direct 点。

## 5. 迁移路线

### 5.1 S2（本批）

迁 §3 表列的 **15 个生产点**（hook 11 + mod 4；`state.rs` 2 处按 §3 判「仍留」）。迁移后预期：
- `raw_surface.json`：总数 **846 → 835**（hook 20→9；`mod.rs` 的 4 处属 test 面、`sound/state.rs` 整文件豁免，两者均不影响 846）；
  `sound/hook.rs` 仍在账本，值 9。
- arch-coupling：sound **46 → 31**（hook 11 处生产点已迁；`state.rs` 2 处生产 direct + 5 处测试点仍留）；下调用 `gates/README.md:217-239`（代码体 `:219-237`）的重生成片段，
  **单独 commit** 说明（会顺带清掉全仓 304 条 stale）。

### 5.2 S3（本批不做，登记为独立工卡）

两类残留，**性质不同**，不混为一谈：

1. **事件写环 / 动态地址**（`:107` 动态 `flag_addr` 读、`:113`、`:120`、`:299`、`:325`、`:399`）：由 ROM 表或例程产出
   `(addr, v)` 事件集、逐条 `write_ram`。它们不是字段访问，硬套单字段访问器会造出「一个入口写十几个地址」的假 typed 面。
   替代方案（独立工卡）：新增 `Manager::apply_sound_event(addr, v)` 分派器，按 §2 地址表路由到 typed setter，
   未命中地址 `write_ram` 兜底并在 debug 断言里暴露未登记地址。
2. **`:346` 读闭包**（`read_music_frame_state`）：`let r = |a: u16| mem.read_ram(a);`，18 处字面量字段读（16 个源行，`:351-368`）
   （`$0620+ch` … `$0607`），**不是写环**。S3 改为按 §4.1/§4.2 的具名访问器逐字段读；届时本节登记的
   S3 预备 API（`music_instr_length` 等 11 个数组访问器 + `note_length_tbl_offset` 等）获得真实消费点。

**本批不做这两类**，避免与字段迁移混在一起无法归因。

## 6. 验收判据

1. `cargo test -p legacy-core --lib` 全绿，新增用例至少覆盖：
   - `$0680` RMW：调 `set_sfx_noise_init(mem, bit)`（`sound/hook.rs:25-28`，函数内 `mem.read_ram(NOISE_INIT) | bit`）后断言
     `noise_init_flags()`；预置 `$0680=0x81`、`bit=0x04` ⇒ 期望 `0x85`，且 `bit=0x00` 时高位不受影响；
   - `music_channel_base(ch)` 对 ch=0..3 分别读 `$0630/$0632/$0634/$0636`（写哨兵到对应字节再断言）；
   - `EndOrLoopMusic` 分支：`$062C==0` ⇒ `$068D←0`；`$062C≠0` ⇒ `$065D←$068D`
     （构造法：`$0630/$0631←45090(0xB022)`、`$0638←28`（流长-1）、`$0640←1`、`$062B←0x0B`、`$068D←0x10`，
     其余通道基址 0 ⇒ `song_end=true`；**实现为直调 `end_or_loop_music(mem)`**（生产路径仍由 `continue_music_face` 在 `song_end` 时调用，asm 语义不变））；
   - `set_apu_register_ptr(0x00,0x40)` + `set_sfx_data_ptr(low,0xB2)` 后 `$E0-$E3` 逐字节等于 asm 形。
2. **变异必红**（实测读数，5/5 全红）：`$0680` RMW `|`→`&` ⇒ `noise_init_rmw_uses_or_of_existing_value` 1 红；
   `music_channel_base` 的 `ch*2`→`ch*3`（getter+setter 同改）⇒ 1 红；`end_or_loop_music` 判零反转 ⇒ 2 红；
   `set_music_loop_flags(cont)`→`(!cont)` ⇒ 1 红；`set_apu_register_ptr` lo/hi 互换 ⇒ 1 红。
3. `python3 tools/raw_surface.py --write` 后总数 = **835**，且与手工差值（-11）一致。
4. `python3 gates/cli.py check`：PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1（TOLERATED 项见 §7.3，属既有非本批）。
5. `python3 gates/cli.py trace` 不回退（实测 26 条用例 1 失败记账容忍，`samus-move3` 0 字节缓存，非本批引入）；
   L4 smoke 三案读数不劣于迁移前（实测见 §7.1）。

## 7. 已知偏差与风险

### 7.1 S4/S5 读数（`4c148010`）

- `cargo test -p legacy-core --lib` = **1299 通过**（新增 9 测：`frame/memory.rs` 5 + `sound/hook.rs` 3 + `sound/mod.rs` 1）；`cargo test --workspace` 全绿；
  `rust_test_count` 基线 **1492 → 1503**（`baseline update` 留痕，确认无回退）。
- `python3 gates/cli.py check` = **PASS=25 / FAIL=0 / SKIP=3 / TOLERATED=1**；`raw_surface` **846 → 835**（`sound/hook.rs` 20→9，手工差值 -11）。
- `python3 gates/cli.py trace`：26 条用例、1 失败记账容忍（`samus-move3.frames.jsonl` 0 字节，既有非本批）。
- L4 smoke（emu 腿复用既有缓存，未重采）：`case-shootprobe-probe` **4 一致 / 0 失配**；`case-mechanism-door-transition` **6/0**；
  `case-leftwalk-probe` **6/0**；三案均「缺口阻塞 0 / 错误 0」。
- arch-coupling：sound 域 **46 → 31**（迁移 11 生产 + 4 mod lit；`state.rs` 2 处生产 direct + 5 处测试点仍留）——门禁通过，账本未重写。

1. **raw_surface 的 test 尾切分**：`tools/raw_surface.py` 在首个 `#[cfg(test)]\nmod` 处截断，
   `sound/mod.rs:206` 之后仍有生产函数 `load_sfx_data_sq1`（:295），故该 4 处当前被计入 test 面（prod 0 / test 4）。
   迁移后该文件不再有裸调用，此误分类自然消失；**不改工具口径**（改口径属门禁变更，须单独 commit 且会重排全局基线）。
2. **ch 越界**：`$0628+ch`、`$062E+ch`、`$0648+ch`、`$0653+ch`、`$0600+ch*4` 在 ch 越界时读到的是别名或保留区
   （`$062A/$062B`、`$0630/$0631`、`$064B`、`$0656`、`$060C/$060D`）。访问器只对合法域暴露，越界分支不建访问器；
   若日后确需 ch2/ch3 的「别名读」，必须先有 asm 证据说明该路径被消费（当前无）。
3. **TOLERATED=1**：`analysis/traces/samus-move3.frames.jsonl` 为 0 字节（既有，非本批引入），本批不改。
4. **行为缺口（非本批）**：`docs/findings/sound-five-issues.md`（#579）记「击中敌 SFX 派发整段未移植」，已更正为 A→B：
   `07:F589-F5AA` 的请求分支已在 `crates/legacy-core/src/enemy/framework.rs enemy_react_to_projectile`（定义 `:210`，
   调用点 `:832/:859`）移植并走 `or_sfx_tri_init`（`$0683`，调用点 `:252/:268/:269/:277`）；残留是运行时观测缺口，不是 RAM 层任务。
