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

## 3. 判定与未做项

- 修的是断点层：**item1 已修**（请求位）；**item2 定层未修**——`$065E` 推进缺口的修复会触及
  `sound::find_music_init_index_writes` 的 ROM 写序（`$BC53`），与 #250 规格的「不许改请求面伪装」一致，
  需单独小步提交+逐帧读数，本卡按「定层 + 可证伪判据」交付。
- 禁用三种假修（规格明令）：不补 `$0685` 请求位伪装、不硬编码曲号、不在 NMI 口插桩改 `$068D`。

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
