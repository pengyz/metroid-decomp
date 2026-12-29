# BGM 修复（#252）：物品获取请求位 + 场景 BGM 下游断点

规格：[bgm-switch-spec.md](../spec/bgm-switch-spec.md)（#250 定谳）。

## 1. 物品获取 BGM：请求位缺失（A 级缺口）→ 已修

**改前（红）**：`crates/legacy-core/tests/ability_pickup.rs::pickup_sets_power_up_music_request_bit`
实跑 `cargo test -p legacy-core --test ability_pickup pickup_sets_power_up_music_request_bit`：

```
left: 0
right: 64
test pickup_sets_power_up_music_request_bit ... FAILED
```

即拾取确实发生（物品槽清空 `$0748=0xFF`），但 `SFXMultiInitFlags($0684)` bit6 从未置位——请求根本没发出；
原代码只 `DIVERGENCES.push(0x0CBF9)`（记账），没有任何 RAM 写。

**改后（绿）**：`crates/legacy-core/src/world/update.rs::uw_all_power_ups` 在拾取分支加

```rust
mem.or_sfx_multi_init(0x40);   // `PowerUpMusic ;07:CBF9`: `lda #sfxMulti_PowerUp($40)` → `$0684 |= $40`
```

同命令 8 passed。`SFX_MULTI_INIT` 由 NMI 的 `SOUND_CYCLES` 每帧分派（`crates/legacy-core/src/frame/nmi.rs:288`），
置位后当帧即可被音乐轮消费，符合「拾取当帧请求」。

披露：集成测试经 `crates/legacy-core/src/world/mod.rs` 的 `pub use update::uw_all_power_ups`
（只读导出 1 行，越出本卡写面，随提交披露）。`tests/ability_pickup.rs` 与 `world/mod.rs` 是 #251 交付文件，
本卡在其上追加一条回归用例。

## 2. 场景 BGM 下游断点：三层排除

### 2.1 A 层：请求是否发出 / 初始化是否命中

临时探针（`crates/legacy-core/src/frame/tick.rs`，每帧打印、已删）：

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
$0630-$0637 非 0）。修改该层需要改 `find_music_init_index_writes` 的写序面（`crates/legacy-core/src/sound/`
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
cargo test -p legacy-core --test ability_pickup
python3 tools/tas_replay_diff.py replay --inputlog movies/lordtom-metroid-100p.inputlog --frames 2400 \
  --range 0600-06ff --allow-rust-missing --lag-oracle tools/lag_oracle/lag-frames-full-gameplay.json --out /tmp/r252
python3 gates/cli.py check
```

## 6. 边界与披露

- 写面内：`crates/legacy-core/src/world/update.rs`（请求位）、`crates/legacy-core/src/sound/`（未改）、
  `crates/legacy-core/src/frame/tick.rs`（探针已删，净零）、`docs/findings/bgm-fix.md`。
- 越界 1 行：`crates/legacy-core/src/world/mod.rs` 的只读导出（测试入口），随提交披露。
- 探针临时用 `eprintln!` 落在 `tick.rs`，提交前已删（`git status` 干净）。

## 7. 物品 BGM 回场（B 级机制证据）

`crates/legacy-core/tests/ability_pickup.rs::item_music_request_advances_then_returns_to_area_music`：
物品乐请求（`$0685=0x20`）经 `frame::nmi::sound_engine` 初始化后 `$068D=0x20`（物品乐位）；
`ItemRoomMusicStatus=0x81` + `start_music`（Rom `Lx049`，`samus/handler.rs` 出门段）→ 请求改回
区域乐位（Brinstar=0x01），再初始化后 `$068D=0x01`。9 passed。
披露：这是机制级（A 级 RAM 写序）而非音频捕获；`--audio-log` 的实物录音需要 poke 摆物品+重叠拾取，
超出本卡写面与剩余时间，未做。

### 2.5 更正（2026-11-30，按 IRAM 口径重解；旧表作废）

旧表把 `$0600-$06FF` 的 rust 侧按 `zp` 解码（`$065E` 应从 IRAM 取，索引 `(addr-0x100)*2`），读出的「rust 全 0x00」是**假读数**。同一次 `replay --frames 120 --range 0600-06ff` 产物 `/tmp/v252c` 按正确口径逐地址重算：

| f | 差异地址数 | 差异（emu / rust） |
|---|---|---|
| 1 | 1 | `$065E` 00 / **FF**（watch 采样 vs NMI 相位差） |
| 2 | 0 | 一致 |
| 3 | 0 | 一致 |
| 7 | 7 | `$0640` 51/50、`$0641` 6D/6C、`$0642` 51/50、`$0643` 6D/6C、`$066A` 05/06、`$066B` 05/06、`$066E` FF/00 |
| 8 | 7 | `$0640` 50/4F、`$0641` 6C/6B、`$0642` 50/4F、`$0643` 6C/6B、`$066A` 06/07、`$066B` 06/07、`$066E` FF/00 |
| 30 | 4 | `$0640` 2F/2E、`$0641` 05/04、`$0642` 2F/2E、`$066A` 03/04 |
| 60 | 3 | `$0640` 11/10、`$0641` 05/04、`$0642` 11/10 |
| 120 | 3 | `$0640` 05/04、`$0641` 05/04、`$0642` 05/04 |

结论改写（撤回「扫描未执行 / nmi 分派未触达」）：
1. `$065E` 在 f1 写 FF、f2 起双端 FF ⇒ **FindMusicInitIndex 扫描确实执行**，f1 差异只是采样相位；
2. 真实断点是**音乐 tick 计数器相位**：`$0640/$0642`（音长计数）emu 比 rust 恰好大 1 帧、`$0641/$0643` 同步偏 1；`$066A/$066B`（曲内计数）同理；`$066E` 只在 f7-f10 段差（emu FF / rust 00），第 30 帧后消失；
3. 即：**下游并没有「静音」，而是音乐 loop 的推进比 ROM 慢一拍**（或音乐队列起点晚一拍）；`$064D`/`beq` 提前退出的假设不再必需——先定位 `RunMusicLoopRoutine` 在 rust 里相对 emu 的调用相位。

进一步的量化（同一产物逐帧看差量形状）：
- f7/f8/f9/f10/f30/f60/f90/f120 的 `$0640/$0642` 差值**恒为 1**（emu=rust+1），`$0641/$0643/$066A/$066B` 同样 +1，说明不是「每帧越拉越开」，而是**开局少跑了一次音乐 loop 的 tick**（一次性 +1 的起点差），之后两边同速递增；
- `$066E` 只在 f7–f10 差（emu FF / rust 00），f30 起回归一致；
- 由于 `SOUND_CYCLES` 四链项与 asm `$B3B4` 的 jsr 序逐项一致（`crates/legacy-core/src/frame/nmi.rs:236-262`），差量形状更像**首帧 NMI 里 rust 少进一次 SoundEngine/MusicLoop**（初始化窗口），而非循环内计数逻辑错。
⇒ 待验证的断点：`crates/legacy-core/src/frame/nmi.rs` 的 NMI→SoundEngine 调用时机在 `FrameCount` 起点前后是否比 ROM 少一拍（B 级候选）。



---

# 附：#530 首区 BGM 曲头索引修复（2026-12-12）

## 结论

`sound/hook.rs` 取曲头时把 `SongHeaderOffsetTable($BBFA)` 的**字节偏移**当成了 packed
`song_headers()` 的行下标：Brinstar `MusicInitIndex=7`，表项 `130`（= `$BD31` blob 第 10 个
13B 行），却被当作 `rows[130..143]`（= 曲号 10 的 End 曲头）。修法：行号=曲号，新增
`music_header_for_index(idx)`（`idx*13`）。

## 改前/改后曲头字节

| | 13B |
|---|---|
| 改前（off=130 当行号） | `17 00 00 02 01 00 AC 00 C5 AD F5 AC 8E AE`（End 曲头；与 #528 §3.1 GDB 读数逐字节相同） |
| 改后（行号=idx=7） | `0B FF 00 02 03 00 B0 57 B0 C1 B0 2B B1`（ROM `$BD31+130` = `$BDB3`） |

复算：`cargo test -p legacy-core --lib music_header_index`。

## 单测与红证据

`music_header_index_is_song_number_not_blob_offset`：钉 `offsets[7]==130`、`130/13==10 ≠ 7`，
断言 `music_header_for_index(7)` 逐字节等于 Brinstar 头；把实现临时还原为旧语义后该测试失败
（实得 `[23,0,0,2,1,0,172,197,...]`，即 End 曲头）。

## 回归与限制

`cargo test -p legacy-core --lib` 1259 passed；`check` PASS25/0/3/1。首区是否真实播放 Brinstar
主题、其它区是否各回其曲，**需人工听感确认**；本卡只证曲头 13B 与 ROM 逐字节一致，音序器/
声道层未在本卡比对。
