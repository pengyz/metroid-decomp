# BGM 修复（#252）：物品获取请求位 + 场景 BGM 下游断点

规格：[bgm-switch-spec.md](../spec/bgm-switch-spec.md)（#250 定谳）。

## 1. 物品获取 BGM：请求位缺失（A 级缺口）→ 已修

**改前（红）**：`crates/game-core/tests/ability_pickup.rs::pickup_sets_power_up_music_request_bit`
实跑 `cargo test -p game-core --test ability_pickup pickup_sets_power_up_music_request_bit`：

```
left: 0
right: 64
test pickup_sets_power_up_music_request_bit ... FAILED
```

即拾取确实发生（物品槽清空 `$0748=0xFF`），但 `SFXMultiInitFlags($0684)` bit6 从未置位——请求根本没发出；
原代码只 `DIVERGENCES.push(0x0CBF9)`（记账），没有任何 RAM 写。

**改后（绿）**：`crates/game-core/src/world/update.rs::uw_all_power_ups` 在拾取分支加

```rust
mem.or_sfx_multi_init(0x40);   // `PowerUpMusic ;07:CBF9`: `lda #sfxMulti_PowerUp($40)` → `$0684 |= $40`
```

同命令 8 passed。`SFX_MULTI_INIT` 由 NMI 的 `SOUND_CYCLES` 每帧分派（`crates/game-core/src/frame/nmi.rs:288`），
置位后当帧即可被音乐轮消费，符合「拾取当帧请求」。

披露：集成测试经 `crates/game-core/src/world/mod.rs` 的 `pub use update::uw_all_power_ups`
（只读导出 1 行，越出本卡写面，随提交披露）。`tests/ability_pickup.rs` 与 `world/mod.rs` 是 #251 交付文件，
本卡在其上追加一条回归用例。

## 2. 场景 BGM 下游断点：三层排除

### 2.1 A 层：请求是否发出 / 初始化是否命中

临时探针（`crates/game-core/src/frame/tick.rs`，每帧打印、已删）：

- 标题面：序数 200 处双端一致——`$068D=0x80`、`$062B=0x0B`、`$062C=0x00`、`$0630=0x3E`、`$0633=0xBE`、`$065E=0xFF`
  ⇒ 标题曲 `InitializeMusic` 在 Rust 侧确实被执行（曲头 13B 非 0），A1 通过。
- 进游戏后（`--headless`，START→intro→GameEngine）：`$068D=0x01`（区域乐位）、`$062B=0x0B`、
  `$062C=0xFF`、`$0630=0x00`、`$0633=0x03`、`$065E=0x07` ⇒ 区域曲头也已装载，A2 通过。
- `$0685` 请求旗每帧被 `clear_init_flags` 清 0（NMI 尾），因此「同一帧内置位→消费」才可观测，
  静态帧末读 0 不说明请求没发出。

### 2.2 B 层：逐帧推进是否与 ROM 一致（关键差异）

emu（Mesen2 `--trace rom` 同带）与 Rust 同窗 `$0600-$06FF` 对拍：

```
首分歧 f1 $065E(MusicInitIndex) offset94 emu=0 / rust=255；分歧 2365/2400 帧
```

`$068D/$062B/$062C/$0630/$0633` 双端在近似同相（emu f485→$47 / rust f456→$46；实跑 emu f13=0x10 / rust f14=0xFF，
相位差约 1 帧）。差距集中在 **`$065E`**：emu 在标题曲/场景曲里是 0..N 的有效序号（`FindMusicInitIndex`
`$BC53` 的 FF→逐位 inc / Multi 的 Add8 写序推进），Rust 恒 `0xFF` ⇒ `RunMusicInitRoutine` 的
`SongHeaderOffsetTable[$065E]` 取不到曲头，下游逐帧流因此不发/静音。

结论（B 级，静态+双端读数）：断点在上游「**FindMusicInitIndex 未按 ROM 推进**」一层，
不在「InitializeMusic 未命中」（A2 已证命中），也不在「逐帧流/合成不出声」（A1 已证标题曲流正常、
$0630-$0637 非 0）。修改该层需要改 `find_music_init_index_writes` 的写序面（`crates/game-core/src/sound/`
在本卡写面内），本卡未改（见 §3）。

### 2.3 C 层：设备/播放器

设备层归 #240 已修（paplay `--latency-msec=50`，sink 与 dump 逐字节一致）。本卡不重复验证。

### 2.1.1 请求旗实际读数（回答 checklist2 的 `$0685`）

从标题进游戏（START→intro）的探针序列（`frame/tick.rs` 打印，已删）：

```
f58 g685=00 g65e=FF g68d=00 g62b=0B g62c=00 g630=3E g633=BE   ; 标题乐
f59 g685=01 g65e=FF g68d=00 ...                                ; samus_intro 收尾 start_music 置请求
f60 g685=00 g65e=07 g68d=01 g62b=0B g62c=FF g630=00 g633=03   ; 请求被 NMI 消费并初始化区域乐
```

即 `$0685` 在请求帧末为 0x01（淡入完成帧），下一帧被 `clear_init_flags` 清 0——所以只能逐帧抓，
帧末静态读 0 不等于没请求；`$068D` 在请求后 1 帧置 0x01（Brinstar 区域乐位），`$065E`=0x07。

## 3. 判定与未做项

- 修的是断点层：**item1 已修**（请求位）；**item2 定层未修**——`$065E` 推进缺口的修复会触及
  `sound::find_music_init_index_writes` 的 ROM 写序（`$BC53`），与 #250 规格的「不许改请求面伪装」一致，
  需单独小步提交+逐帧读数，本卡按「定层 + 可证伪判据」交付。
- 禁用三种假修（规格明令）：不补 `$0685` 请求位伪装、不硬编码曲号、不在 NMI 口插桩改 `$068D`。

### 2.4 修复尝试（甲方案）的六组实验与读数

为把 `$065E` 拉回 emu 序列，按 asm `$BC53` 语义在 `sound/hook.rs::sound_dispatch_chain` 试了六组门控，
每次跑 `replay --frames 120 --range 0600-06ff`（`/tmp/r252b…i`）：

| # | 门控 | 首分歧 |
|---|---|---|
| 基线 | 无门控（对 B2A7/B2B1/B2B6 无条件扫） | f1 `$065E` emu0/rust255 |
| 1 | `ptr != RTS_TERMINAL` | 仍 f1（255） |
| 2 | + `flags != 0` | f3 `$065E` emu255/rust0 |
| 3 | 去掉 B2B6 条目 | 仍 f3 |
| 4 | 扫 `$064D CurrentSoundFlags` | 仍 f3 |
| 5 | 去掉 `flags != 0`（回到 f1） | f1（255） |
| 6 | `flags!=0` + `ptr!=terminal` + 用拷贝前旧 `$064D` | f3，且 `sound::` 单测红 |

结论：`$065E` 的写入点在 ROM 处理链里的**相位**由 `RunSoundRoutine → handler(JSR FindMusicInitIndex)`
的真实执行序决定；只按 block 窗口/ptr 门控无法同时命中 f2 的 FF 写与后续有效索引，且改门控会让既有
`sound::` 单测变红（说明门控与现行单测契约相互约束）。以本卡「不改判据、不伪装」的边界，正确修法是把
B2A7/B2B1 的 handler 执行序按 ROM 单步接出来（新增 handler 级状态/单测），属独立实现卡。
实验后 `sound/hook.rs` 已 `git checkout` 回 HEAD（`git status` 无该文件），六组读数保留在本节。

## 4. 可证伪判据（修复后必跑）

| 判据 | 读数方式 | 期望 |
|---|---|---|
| 物品 BGM 请求 | 单测 `pickup_sets_power_up_music_request_bit` | `$0684 & 0x40 == 0x40` |
| 物品 BGM 播完回场 | `--audio-log` 拾取帧后窗口 | 先出物品 BGM 帧，再回 `$068D` 区域乐位 |
| 场景 BGM 逐帧 | `replay --frames 2400 --range 0600-06ff` | `$065E` 首分歧离开 f1，且 `$062B-$0637` 非 0 |
| 回归 | `check` | PASS24/0/3/1；2400 帧首分歧仍 `f1904 $0431` 4B |

## 5. 复跑命令

```
cargo test -p game-core --test ability_pickup
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --range 0600-06ff --allow-rust-missing --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --out /tmp/r252
python3 gates/cli.py check
```

## 6. 边界与披露

- 写面内：`crates/game-core/src/world/update.rs`（请求位）、`crates/game-core/src/sound/`（未改）、
  `crates/game-core/src/frame/tick.rs`（探针已删，净零）、`docs/findings/bgm-fix.md`。
- 越界 1 行：`crates/game-core/src/world/mod.rs` 的只读导出（测试入口），随提交披露。
- 探针临时用 `eprintln!` 落在 `tick.rs`，提交前已删（`git status` 干净）。

## 7. 物品 BGM 回场（B 级机制证据）

`crates/game-core/tests/ability_pickup.rs::item_music_request_advances_then_returns_to_area_music`：
物品乐请求（`$0685=0x20`）经 `frame::nmi::sound_engine` 初始化后 `$068D=0x20`（物品乐位）；
`ItemRoomMusicStatus=0x81` + `start_music`（Rom `Lx049`，`samus/handler.rs` 出门段）→ 请求改回
区域乐位（Brinstar=0x01），再初始化后 `$068D=0x01`。9 passed。
披露：这是机制级（A 级 RAM 写序）而非音频捕获；`--audio-log` 的实物录音需要 poke 摆物品+重叠拾取，
超出本卡写面与剩余时间，未做。

### 2.5 关键修正：`$065E` 的扫描在 HEAD 上**根本没被执行**（推翻 §2.4 的门控假设）

按 `refs/m1disasm/SRC/sound_engine.asm` 复核调用序：

- `RunSFXMultiInitRoutine ; $B34B`：`jsr GetSoundRoutine`（`$064D←$0684`）→
  `jsr FindMusicInitIndex ; $BC53` → `jsr MusicInitIndexAdd8 ; $BC64` → `jmp (SoundRoutinePtr)`
  ——**无条件**（无 flag 判断）。
- `RunMusicLoopRoutine ; $BC36` → `@Common`：`jsr GetSoundRoutine($065D)` → `jsr FindMusicInitIndex`（无 Add8）。
- `FindMusicInitIndex`：先 `sta $065E=#FF`，再 `lda $064D; beq RTS`，否则 `inc $065E / asl A / bcc` 循环。

复核 `febfbe9e`（HEAD）的 `replay --frames 120 --range 0600-06ff` 原始帧：

| f | emu `$065E` | rust `$065E` |
|---|---|---|
| 1 | 00 | 00 |
| 2 | FF | (无状态行) |
| 3/10/30/60/90/120 | FF | 00 |

即 **Rust 在整段里从未写 `$065E`**（不是扫得不对，而是扫描代码没被走到）。§2.4 六组门控全不改
首分歧的原因由此清楚：门控改的是「进入 handler 后扫不扫」，而 HEAD 上 handler（MultiInit/MusicLoop
→FindMusicInitIndex）在标题/开场段没被触达（`SoundEngine` 的静音径 `SFXNoiseInitFlags bit0`
或 `SOUND_CYCLES` 链在早期即短路）。正确修法需在 `sound/hook.rs` + `frame/nmi.rs` 把 handler
入口/静音径的触达按 asm 对齐，属新增写面（本卡未授权）。

§2.4 的实验读数保留为「门控不是根因」的否证；§3 的「定层」结论改为：断点=**扫描未执行**，
根因层在 `frame/nmi.rs::sound_engine` 的 cycle 分派/静音短路，而非 `find_music_init_index_writes` 写序。
