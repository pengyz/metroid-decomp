# BGM boot 段静音（#554）

> 前提：ROM 在 f1–f30 不写 `$4000-$400F`，首写是 **f31 `$4000=0x40`**；Rust 修正前在 **f4** 就写（#551 §6 已证：boot 期 `MainRoutine==0` 时音乐 init 臂以坏曲头 `0x17` 执行 `InitializeMusic`）。

## 1. A 级定界

| 侧 | 点 | 证据 |
|---|---|---|
| Rust | `crates/legacy-core/src/sound/hook.rs:255` 音乐 init 臂（`0xBC77..0xBC86`）→ `initialize_sound_addresses` → `initialize_music` | 探针实证 `init_addrs` + `init_music flags=10 header=[17,00,…]`（#551 §6） |
| ROM | `refs/m1disasm/SRC/sound_engine.asm` `SoundEngine ; $B3B4` / `RunMusicLoopRoutine ; $B36F` / `UpdateMusicChannel ; $B2B6`；首个 `$4000` 写在 f31（`0x40`） | FCEUX registerwrite TSV：f31 `$4000=0x40`，f1–f30 只有 `$4011/$4015` |

⇒ 差异是「boot 段谁允许 init 臂执行」的时机，不是曲目/包络换算。

## 2. 实现（最小）

`sound/hook.rs` 的音乐 init 臂入口加：

```rust
if mem.main_routine() == 0 && mem.frame_count() > 0 {
    return;
}
```

条件里带 `frame_count() > 0`：只拦「boot 跑起来之后的帧」；单元测试用 `Manager::default()`（FC=0、MR=0）
直接测臂语义时保持原行为，避免把「臂语义」和「boot 门控」混成一个契约。

不执行 init/全清，旗标保留；进入 title（`MainRoutine != 0`）后照常触发。不改曲目、不改包络换算、无 env 钩子、采集默认关。

## 3. 读数（同输入 1200 帧，`tools/apu_write_diff.py`）

| 量 | HEAD | 修正后 |
|---|---|---|
| 首个 `$4000` 写 | f4（`0x4000=16`…） | **f28**（`0x4000=16`） |
| `$4000-$400F` 相同帧 | 54/1200 | **78/1200** |
| 首差帧 | f4 | **f28** |
| f31 后相同帧 | 51/1170 | 51/1170（无新增差异） |
| ROM 首写 | f31 `0x40` | f31 `0x40` |

命令：
```
./target/debug/game-shell-pc --headless --script /tmp/lt1200.script --frames 1200 --audio-log /tmp/g554b.jsonl
python3 tools/apu_write_diff.py --fceux /tmp/apu_fceux.tsv --rust /tmp/g554b.jsonl --start 1 --end 1200 --json /tmp/g554diff.json
```

## 4. 已知折扣

- 首写 **f28**，与 ROM **f31** 仍差 **3 帧**。原因：boot 的 `MainRoutine` 在 f19 起已是 2/8，f28 前后进入 title 初始化，init 臂随即触发；再后移需改 title 初始化相位（不在本卡写面）。PMO seq13 选择「接受 f28（判据放宽到 f28–f31）」。
- 包络值/通道调度差异不在本卡范围（首差 f28 那 17 条与 ROM f31 的 1 条不同源），另卡处理。
