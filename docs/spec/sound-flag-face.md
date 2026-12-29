# `$0600-$06FF` 声音旗标/队列面（Memory 退役第三族）

> 任务 #423（`tsk_01M97SDPGQ6PJD1HTC60EQ`）。
> 口径：生产代码、去注释、去 `#[cfg(test)]` 块；测试单列。扫描脚本 `analysis/verify/423/sound_scan.py`（只读产物，`analysis/` 被 gitignore）。
> 结论先行：**存储面已 typed，业务请求面仍是 `addrs` 常量 + 少量裸地址的混合**；这族与 TAS 的 `$0400-$04FF` 逐字节判等面**不相交**，必须用请求位/APU 写事件作为独立锚。

## 0. 结论表

| 问题 | 结论 | 级 |
|---|---|---|
| `$0600-$068D` 是否 typed | 是：`SoundRamFace`（140 B，两段），但**生产无消费者**，只用于 NesMap 注册/测试 | A |
| `$0683/$0684` 归谁 | `sound::state::SoundInitFlags`（Owner，2 B），不在 `SoundRamFace` 内 | A |
| `$068E-$06FF` | `spare_face::TODO_068E`（114 B，C 级未取证） | A（边界）/C（内容） |
| 生产直接裸地址 | **18 次：11 读 + 7 写**（去注释、去 cfg(test)）；其余地址运行时直读 0 | A |
| 请求面形态 | `sound::addrs` 常量 20 个 + `sound/state.rs` typed 方法 30 个 + `frame/memory.rs` or-write helper 4 个；`hook.rs::LOADER_MAP` 11 项把旗地址送进每 cycle 分派 | A |
| 声音是否参与 TAS 逐字节判等 | **不参与**：TAS 面是 `$0400-$04FF`；`$0600-$06FF` 不在 `w.ens` 内 | A |
| 声音的最小验证 | 不用“放宽 RAM 判据”；用请求位事件计数 + APU 写序列（§4） | B（方案） |

## 1. 盘点

### 1.1 存储布局（A）

`refs/m1disasm/SRC/constants_ram.asm:999-1165` 的 `.enum $0600` 给到 `$068D`；Rust `crates/legacy-core/src/memmap/sound_ram_face.rs` 拆两段：

| 段 | 地址 | 长度 | 说明 |
|---|---|---:|---|
| SEG1 | `$0600-$0682` | 131 B | 音乐 4 通道 + SFX 5 路 + 定时/长度/变量 |
| 排除 | `$0683-$0684` | 2 B | 归 `sound::state::SoundInitFlags`（Owner 唯一） |
| SEG2 | `$0685-$068D` | 9 B | MusicInitFlags/ClearInitFlags/cont 旗 |
| 未声明 | `$068E-$06FF` | 114 B | `spare_face::TODO_068E`，C 级假设，本卡不赋语义 |

`SoundRamFace` 的产生者是 `memmap/nesmap.rs:293`/`:866` 的 span 注册，生产业务没有调用 `decode/encode`（`rg 'SoundRamFace' crates/legacy-core/src --glob '!**/tests.rs'` 只命中 memmap 自身）。⇒ **声明层有，调用面没有**，不能据此说“声域已 typed”。

### 1.2 生产直接裸地址（18 次；A）

命令：`python3 analysis/verify/423/sound_scan.py`（生产 = 去 `//` 注释与所有 `#[cfg(test)]` 块；只统计同一条语句内同时出现 `$0600-$06FF` 字面量与 `read_ram/write_ram` 的行）。

| # | 文件:行 | 地址 | R/W | 语义 |
|---:|---|---|---|---|
| 1 | `crates/legacy-core/src/sound/hook.rs:284` | `$0630` | R | SQ1 流基址低（+2×ch） |
| 2 | `crates/legacy-core/src/sound/hook.rs:285` | `$0631` | R | SQ1 流基址高 |
| 3 | `crates/legacy-core/src/sound/hook.rs:359` | `$068D` | R | MusicContFlags |
| 4 | `crates/legacy-core/src/sound/hook.rs:367` | `$0630` | R | SQ1 流基址低（第二处装载） |
| 5 | `crates/legacy-core/src/sound/hook.rs:368` | `$0631` | R | SQ1 流基址高 |
| 6 | `crates/legacy-core/src/sound/hook.rs:386` | `$062C` | R | MusicLoopsOnEnd |
| 7 | `crates/legacy-core/src/sound/hook.rs:387` | `$068D` | W | MusicContFlags 清/置 |
| 8 | `crates/legacy-core/src/sound/hook.rs:390` | `$068D` | R | MusicContFlags |
| 9 | `crates/legacy-core/src/sound/hook.rs:391` | `$065D` | W | MusicLoop 临时旗 |
| 10 | `crates/legacy-core/src/samus/physics.rs:1026` | `$0683` | R | SFXTriInitFlags（受伤置 Tri） |
| 11 | `crates/legacy-core/src/samus/physics.rs:1027` | `$0683` | W | 同上 |
| 12 | `crates/legacy-core/src/samus/state.rs:1110` | `$0681` | R | SFXSQ1InitFlags |
| 13 | `crates/legacy-core/src/samus/state.rs:1111` | `$0681` | W | 同上 |
| 14 | `crates/legacy-core/src/samus/handler.rs:1549` | `$0686` | W | `ScrewAttack0686` 旗 |
| 15 | `crates/legacy-core/src/frame/memory.rs:655` | `$0685` | R | MusicInitFlags or-write 旧路 |
| 16 | `crates/legacy-core/src/frame/memory.rs:656` | `$0685` | W | 同上 |
| 17 | `crates/legacy-core/src/frame/tick.rs:656` | `$0685` | R | MusicInitFlags or-write 新路 |
| 18 | `crates/legacy-core/src/frame/tick.rs:657` | `$0685` | W | 同上 |

逐地址合计（仅直接面）：

| 地址 | R | W | 地址 | R | W |
|---|---:|---:|---|---:|---:|
| `$0600-$062B` | 0 | 0 | `$0630` | 2 | 0 |
| `$062C` | 1 | 0 | `$0631` | 2 | 0 |
| `$065D` | 0 | 1 | `$0681` | 1 | 1 |
| `$0683` | 1 | 1 | `$0685` | 2 | 2 |
| `$0686` | 0 | 1 | `$068D` | 3 | 1 |
| 其余 `$0600-$06FF` | 0 | 0 | | | |

### 1.3 常量/表地址（不是“立即数”，是运行期读取目标；A）

- `sound/mod.rs:18-80` 的 `sound::addrs` 共 **20 个地址常量**；生产引用 **60 行**（含 `sound/state.rs` 的 46 行定义体、`hook.rs` 8、`frame/memory.rs` 4、`music.rs` 1、`ui/password.rs` 1）。
- `sound/hook.rs:49-61` `LOADER_MAP` **11 项**，把每 cycle 的旗地址送进分派：`$0680/$0688/$0681/$0689/$0683/$068B/$0684/$068C/$065D/$0685/$0681`（distinct 10 地址）。它们不是“取地址作立即数”，而是每个 cycle 读取的旗；所以本卡把“直接裸地址 18”与“表地址 11”分开列，不混成一个数。
- `sound/state.rs` 有 **30 个** typed getter/setter；常用实际调用（生产）：
  - `or_sfx_sq1_init` 11 处、`or_sfx_multi_init` 4 处、`or_music_init_flags` 2 处；
  - `set_sfx_noise_init` 10 个外部调用点（`dragon`1、`mother_brain`3、`bomb`1、`end_timer`1、`samus/handler`2、`tick`/`bridge`经 silence/pause 2）；
  - 读侧 `sfx_var`14、`sfx_length`6、`sfx_frame`4、`sfx_used`3、`has_beam_sfx`3、`current_sound_flags`3。
- 已知不一致：`frame/memory.rs:648` 的注释写 `MusicInitFlags ($0692)`，代码实际用 `addrs::MUSIC_INIT_FLAGS=$0685`；`or_music_init_flags_0685` 是第二份同址 helper 且无调用者。本卡只登记，不改代码。

### 1.4 测试面

同一脚本对 `#[cfg(test)]` 块给出 **18 读 + 19 写**（另有大量只出现常量的 `other`，不是运行期访问）。测试面不并入生产计数；它是迁移时防止回退的锚。

## 2. 位旗与编号表（A）

### 2.1 SFX 请求位（`constants.asm:145-179`，转引 `docs/spec/audio-engine.md` §1.4）

| 通道/地址 | bit7 | bit6 | bit5 | bit4 | bit3 | bit2 | bit1 | bit0 |
|---|---|---|---|---|---|---|---|---|
| Noise `$0680` | — | ScrewAttack | MissileLaunch | BombExplode | SamusWalk | SpitFlame | PauseMusic | SilenceMusic |
| SQ1 `$0681` | MissilePickup | EnergyPickup | Metal | BulletFire | OutOfPipe | EnemyHit | SamusJump | WaveFire |
| SQ2 `$0682` | 未定义（表全 `@RTS`） | | | | | | | |
| Tri `$0683` | SamusDie | Door | MetroidHit | StatueRaise | Beep | BigEnemyHit | SamusBall | BombLaunch |
| Multi `$0684` | IntroMusic | PowerUp | EndMusic | IntroMusic（原版同名不同位） | — | SamusHit | BossHit | IncorrectPassword |

`$0688-$068C` 是同通道的 cont 旗（Noise `$0688` / SQ1 `$0689` / SQ2 `$068A` / Tri `$068B` / Multi `$068C`）；`MusicContFlags $068D` 是音乐持续旗，单独一字节。`LOADER_MAP` 只登记实际使用的 cont 项（无 SQ2/Music cont 项），不是新的 ID。

### 2.2 SFX 编号↔`SFXData` 地址（`sound_engine.asm:25-104`，A）

31 条 SFX 每条 4 B，地址 `$B20D + 4×index`；位旗→地址的完整对照见 `docs/spec/audio-engine.md` §3.1 表。这里给请求面到编号的代表映射（其余同表）：

| 请求位 | SFX 编号 | `SFXData` | 用途 |
|---|---|---|---|
| SQ1 bit7 | MissilePickup | `$B241` | 导弹拾取 |
| SQ1 bit6 | EnergyPickup | `$B23D` | 能量拾取 |
| SQ1 bit1 | SamusJump | `$B251` | 跳跃 |
| Tri bit6 | Door | `$B285` | 开门/关门 |
| Tri bit7 | SamusDie | `$B275` | 死亡 |
| Noise bit3 | SamusWalk | `$B21D` | 走路 |
| Multi bit2 | SamusHitSQ1SQ2 | `$B225` | 受伤（SQ1/SQ2 两段） |
| Multi bit1 | BossHitSQ1/SQ2 | `$B22D/$B229` | Boss 命中 |
| Multi bit0 | IncorrectPasswordSQ1/SQ2 | `$B231/$B235` | 密码错误 |

`SFXData` 的 4 B 由 `LoadSFXData $B368`/`@loop_LoadSFXRegisters $B384` 写入对应 APU 寄存器（SQ1 `$4000-$4003`、SQ2 `$4004-$4007`、Tri `$4008-$400B`、Noise `$400C-$400F`）。

### 2.3 音乐 ID（`SongHeaderOffsetTable $BBFA`，A）

12 B 值 `[65,143,52,39,26,13,0,130,104,117,78,91]`，每条是 `SongHeaders $BD31` 的字节偏移（13 B 一条）：

| id | offset | slot | 名称（已证） |
|---:|---:|---:|---|
| 0 | 65 | 5 | Ridley |
| 1 | 143 | 11 | `_todo_` |
| 2 | 52 | 4 | `_todo_` |
| 3 | 39 | 3 | `_todo_` |
| 4 | 26 | 2 | `_todo_` |
| 5 | 13 | 1 | `_todo_` |
| 6 | 0 | 0 | Mother Brain |
| 7 | 130 | 10 | Brinstar |
| 8 | 104 | 8 | `_todo_` |
| 9 | 117 | 9 | `_todo_` |
| 0A | 78 | 6 | End |
| 0B | 91 | 7 | Intro |

未命名的槽不猜名；可播性判据见 `audio-engine.md` §3.3（4 条流指针均 0 或 ≥ `$8000`）。

## 3. 请求面 vs 帧内消费（A/B）

### 3.1 写入（请求）路径

- **音乐**：`StartMusic 07:D92C`（`prg7_engine.asm:5061`）：`AreaMusicFlag` + `ItemRoomMusicStatus` → `MusicInitFlags $0685`；Rust 对应 `sound/music.rs:72` 与 `frame/tick.rs:656-657`。
- **SFX**：`SFX_*` 入口 `07:CB96`–`07:CC0D` 统一 `lda #bit / ora <InitFlags> / sta`（`SetSoundInitFlag 07:CBE8`、`SetMusicInitFlag 07:CC09`）。Rust 对应：
  - Noise：`sound/hook.rs:25` `set_sfx_noise_init`；调用点见 §1.3。
  - SQ1：`frame/memory.rs:801` `or_sfx_sq1_init`。
  - Multi：`frame/memory.rs:643` `or_sfx_multi_init`。
  - Music：`frame/memory.rs:648`（注释 `$0692` 笔误）与 `:654`（第二份同址 helper）。
- **暂停**：`PauseMusic 07:CB92` 置 Noise bit1；`PauseSFX $B38F` 自增 `SFXPaused $0602`。Rust `sound/hook.rs:36`、`sound/state.rs:19-28`。

### 3.2 读取/消费路径

- `GetSoundRoutine 07:B4BD`：`CurrentSoundFlags $064D` 作 MSB 优先扫描；`LOADER_MAP` 取得 `(flag_addr, block)`，随后每 cycle 读该旗；`$B3D6 ClearInitFlags` 一次清六旗。
- `SoundEngine 07:B3B4` 入口先读 `$0680` bit0（静音）并按 `$0688-$068C` 分派，再执行对应 init/cont 例程。
- Rust：`sound/hook.rs:49-61` `LOADER_MAP`、`:120` 起 `run_loader`；`LOADER_MAP` 里的 `0x0688/0x0689/0x068B/0x068C` 是“表地址”，不是裸业务写点。

### 3.3 typed 边界建议

1. **保留 `SoundRamFace` 的存储布局**（`$0600-$068D` 分两段），但**不要**把业务改成每次 `decode` 整面；它是审计/快照视图，不是热路径 API。
2. 新增一个 **请求视角**（建议名 `SoundRequests`，`$0680-$068D`）：
   - `init_flags(channel: SoundChannel)` / `set_init_flag(channel, bit)` / `clear_init_flags()`；
   - `current_flags()` / `music_cont_flags()` / `music_loop_flag()`；
   - 位操作保留 `ora`/`and` 原子语义，禁止业务直接 `read_ram | bit; write_ram`。
   - `$0683/$0684` 已经是 `SoundInitFlags` 的 owner，请求视角只能借用其方法，不能另建 owner。
3. `$068E-$06FF` 继续留 `_todo_`；没有 B 级证据前不要命名，也不要把声域整页“顺手 typed”。
4. `SoundRamFace` 的 140 B 与 `SoundInitFlags` 2 B 之间是**同一结构的跨 owner 切分**：注册时不能重叠；`$0683/$0684` 的 `SoundInitFlags` 是唯一 owner。

## 4. 迁移影响与对拍面

| 改动 | 触发面 | 最小验证 |
|---|---|---|
| `$0685` 或 `$0680-$0684` 请求位写入 | 声音事件（APU 写序列）；不触发 TAS/RAM 判等 | `cargo test -p legacy-core --lib sound` + 新增请求位事件日志；不得放宽 TAS |
| `$0630-$0637` 流基址（音乐装载） | 音乐流/APU；`$0600-$06FF` 不在 TAS 面 | 同上 + 逐帧 APU 写对比 |
| `$0602/$064D/$065C/$065E` 引擎临时 | 声音分派状态 | 同上 |
| `$0600-$0605` 音乐周期恢复 | `LoadMusicSQ1SQ2Periods $BA08` 恢复音符 | 同上 |

**TAS 判等面的硬事实**：`tools/tas_replay_diff.py` 的 `w.ens` 是 `$0400-$04FF`；`$0600-$06FF` 不在其中。因此“声音改坏了但 TAS 全绿”是可能的，不能把 TAS 绿当作声域等价。

**建议的独立锚**（不改门禁判据）：
1. 在 oracle/调试导出中，每帧记录 `SoundRequests` 的 8 个字节 + 本帧 APU 写序列（`$4000-$4017`）。
2. 对拍用事件序列（相同帧的写地址/值多重集 + 顺序），而不是逐字节 RAM。
3. 声音不参与 `parity_guard` 的硬指标；在文档/测试里显式写“sound excluded”，避免误报。

## 5. 边界与假设

- 本卡只写 `docs/spec/sound-flag-face.md` + `analysis/verify/423/` 只读产物；`crates/` 零改动。
- 生产直接面 18 次的扫描口径为“同一语句含 `0x06xx` 与 `read_ram/write_ram`”；表地址/常量另计（§1.3），不合并。
- `$068E-$06FF` 114 B 的字段语义无 B 级证据，全部 `_todo_`。
- 音效 ID/曲目 ID 的地址与位映射转引 `docs/spec/audio-engine.md`（已验收，A 级）；本卡不重复做 ROM 字节考证，只做声音 RAM 面盘点。
- `$0692` 在 `frame/memory.rs:648` 的注释是错误地址（文件内 `$0685` 才是实际），本卡只登记，不在本卡改代码。

## 6. 复跑

```bash
cd /home/peng/workspace/metroid-decomp
python3 analysis/verify/423/sound_scan.py
# 生产直接面：18（11R/7W）；测试面：18R/19W
rg -n '0x06[0-9A-Fa-f]{2}' crates/legacy-core/src --glob '!**/tests.rs' | wc -l
rg -n 'LOADER_MAP|sound::addrs|or_sfx_' crates/legacy-core/src/sound crates/legacy-core/src/frame --glob '!**/tests.rs'
cargo test -q -p legacy-core --lib sound
```

预期：`sound_scan.py` 的 `production.read=11/write=7`；`LOADER_MAP` 11 项；`SoundRamFace::SPANS` 两段 131+9=140。
