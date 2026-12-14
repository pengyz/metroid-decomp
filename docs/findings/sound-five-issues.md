# 声音五现象结论：首区错曲 / 长播杂音 / SFX 后恢复 / 低血量警报 / 击中敌无音效

- 任务：#579（把 #568 的五条声音结论落成仓库文档）。
- 取证 HEAD：`e4ddfbaf`；本文件只读，`crates/` 零改动。
- 五条中 **两条有 A 级可复现证据**（#1 曲头、#5 击中 SFX 缺口）；#2/#3 是「本会话未复现」，#4 是「未触发，不能判」。
- 统一口径：`A`=运行时断点/日志/全仓 grep 可直接复算；`B`=静态调用链推断；`C`=听感/猜测。

## TL;DR

| # | 现象 | 本轮结论 | 级别 | 可复现 |
|---|---|---|---|---|
| 1 | 首区 BGM 错 | f4 先载 **End** 曲头，f28 FadeIn，f466 才是 Brinstar；首区选曲表本身正确 | A | 是 |
| 2 | 长播后变纯杂音 | 3600 帧无「持续只写 noise」窗；本会话未复现，指向 `game-platform` APU 合成层 | A（未复现） | 否 |
| 3 | SFX 后 BGM 不恢复 | SFX 帧的下一帧都恢复音乐通道写，状态层无「抢了不还」 | A（未复现） | 否 |
| 4 | 低血量警报不复播 | `check_health_beep` 存在且与 ROM 同构；本会话高血，0 次触发 | 未定 | 否 |
| 5 | 击中敌人无音效 | ROM `UpdateEnemy` 会发 `SFX_EnemyHit`；Rust 生产代码无 `$0681 & $04` 写点 | A | 是（静态） |

## 1. 首区错曲：f4 载 End 曲头

**现象**：进入游戏后的首区 BGM 不正确，像是结束曲或错曲。

**复现命令**（当前 HEAD 实测，600 帧即可）：

```bash
cat > /tmp/init.gdb <<'GDB'
set pagination off
set confirm off
set $fc=0
break game_core::frame::engine::FrameEngine::tick_frame
commands
silent
set $fc=$fc+1
continue
end
break game_core::sound::initialize_music
commands
silent
printf "FRAME=%d flags=0x%x\n", $fc, $rsi & 0xff
x/13xb $rdx
continue
end
run --headless --start-preset missile-start --frames 600
GDB
gdb -q -batch -x /tmp/init.gdb --args ./target/release/game-shell-pc
```

**实测**：

```text
FRAME=4 flags=0x10
17 00 f0 02 05 b9 b0 00 b0 76 b0 15 b1   # SongEndHeader $BD7F
FRAME=28 flags=0x80
0b 00 f0 02 00 3e be 1d be 36 be 00 00   # SongFadeInHeader $BD99
FRAME=466 flags=0x1
0b ff 00 02 03 00 b0 57 b0 c1 b0 2b b1   # SongBrinstarHeader $BDB3
```

**ROM 写/读点**：

- `SongEndHeader ; $BD7F`、`SongFadeInHeader ; $BD99`、`SongBrinstarHeader ; $BDB3`
  （`refs/m1disasm/SRC/sound_engine.asm:2356/:2387/:2418`）。
- `SongHeaderOffsetTable ; $BBFA` 第 7 项=130=10×13（`music-boot-source.md`）。
- `SFXMultiInitFlags ($0684)←$10` 的触发来自 title `PrepIntroRestart`：Rust
  `crates/game-core/src/title/mod.rs:189 prep_restart`、`:214 writes SFX_MULTI_INIT 0x10`；
  ROM `PrepIntroRestart ; bank00:$82A3-$82EC`。
- `initialize_music` 当前在 `crates/game-core/src/sound/mod.rs:843`（入参 `(current_flags,
  &[u8;13])`）；唯一调用者是声引擎组合臂。

**判读**：首区选曲链在 f466 是对的；错的是 f4 先载 End、f28 再换 FadeIn。若听感是
「一开始就放结束曲」，f4 是唯一可疑点；若听感是「进 Brinstar 后仍错」，本证据不支持。

**最小修复方向（禁帧号特判）**：不要按 f4 写死；把 `$0684=0x10` 的消费/`initialize_music`
推迟到真正的 Intro/FadeIn 起拍，或在选曲函数里拒绝 `SongEndHeader`（End 不是 BGM）。
验收：f4 不再出现 `$17` 曲头，f28/f466 曲头不变。

## 2. 长播后变纯杂音

**现象**：播放一段时间后只剩噪声音。

**复现命令**：

```bash
./target/release/game-shell-pc --headless --start-preset missile-start \
  --frames 3600 --audio-log /tmp/audio3600.jsonl \
  --state-out /tmp/state3600.jsonl
```

**实测统计**（按帧聚合 `$4000-$4017` 写；音乐帧=`$4000-$400F` 至少一写）：

| 帧窗 | 总写 | 音乐帧 |
|---|---:|---:|
| 1–300 | 1158 | 297 |
| 301–600 | 1131 | 246 |
| 601–900 | 1336 | 300 |
| 901–1200 | 1398 | 300 |
| 1201–1800 | 2811 | 600 |
| 1801–2400 | 2528 | 599 |
| 2401–3600 | 3600 | 900 |

- 音乐空窗只有 f411→f466（54 帧，boot 曲结束→首区载入）与 f2002→f2004（1 帧）。
- 没有从某帧起只剩 `$400C-$400F` 的持续噪声窗 ⇒ **本轮未复现**，不能判根因。
- 若复现，优先层是 `crates/game-platform/src/apu.rs` 的 LFSR/包络/混音，而不是
  `$0600-$068D` 的状态；FCEUX headless 不能导出 WAV（`--soundrecord` rc124），没有 ROM 波形 A/B。

**最小修复方向**：先在 `apu.rs` 加「同一寄存器流重放是否确定性」测试，再查 LFSR 位宽/包络
下溢；不对房间/曲目做特判。

## 3. SFX 后 BGM 不恢复

**现象**：音效播放后音乐不回来。

**复现命令**：同 §2 的 `audio3600.jsonl`，再查 noise 帧的下一帧：

```bash
python3 - <<'PY'
import json
rows=[json.loads(l) for l in open('/tmp/audio3600.jsonl')]
by={r['frame']:r for r in rows}
for f,r in by.items():
    ws={int(w[0],16) for w in r['writes']}
    if any(0x400C<=a<=0x400F for a in ws):
        nxt=by.get(f+1,{})
        nw={int(w[0],16) for w in nxt.get('writes',[])}
        print(f, 'next_music', any(0x4000<=a<=0x4007 for a in nw))
PY
```

**实测**：f466 后 noise 帧 `466,467,491,515,539,547,555,563,587`，下一帧均有 `$4000-$4007` 写
（如 f467→f468 `$4000=53/$4004=57`）⇒ **状态层未复现「抢了不还」**。

**ROM/Rust 恢复链**：

- ROM `EndSQ1SFX ; $B6F2` / `EndTriSFX ; $B896` / `EndNoiseSFX ; $B58F` /
  `EndMultiSFX ; $B5CD`（`sound_engine.asm`）。
- Rust `sound/mod.rs:1473 end_sq1_sfx`、`:1483 end_tri_sfx`、`:1467 end_noise_sfx`；
  `inc LoadMusicSQ1SQ2PeriodsFlag` 与 `load_music_sq1_sq2_periods`（`sound/mod.rs:1068-1096`）。

**最小修复方向**：若现场能复现「不恢复」，先在 `load_music_sq1_sq2_periods` 的 flag/占用位
加断言，再查 APU 通道是否被 noise 覆盖；不按房间/帧号改。

## 4. 低血量警报不复播

**现象**：血量低时没有重复的警报音。

**复现命令**（需要低血态；当前 TAS 起点是高血，不能直接复现）：

```bash
# 从低血存档/调度进入，再录 APU 写流：
./target/release/game-shell-pc --headless --tas-sched <low-health.sched> \
  --frames 600 --audio-log /tmp/lowhp.jsonl --state-out /tmp/lowhp_state.jsonl
# 查每 16 帧的 $0683 bit3：
python3 - <<'PY'
import json
for l in open('/tmp/lowhp_state.jsonl'):
    d=json.loads(l); im=bytes.fromhex(d['w']['iram'])
    v=im[0x0683-0x0100]          # iram 从 $0100 起
    if v&0x08: print(d['f'], hex(v))
PY
```

**ROM 写/读点**：`CheckHealthBeep ; 07:CE66`（`prg7_engine.asm:3164-3182`）：`Health+1` 减 1
为负（hi=0）或 `hi==1 && low<$70` ⇒ 每 `FrameCount & 0x0F == 0` 调 `SFX_Beep`，置
`SFXTriInitFlags($0683)|=sfxTri_Beep($08)`。

**Rust 位置**：`crates/game-core/src/samus/physics.rs:1014 check_health_beep`，分支逐条同构；
调用 `set_samus_data → check_health_status`（`:1041`）每帧。

**未复现依据**：3600 帧会话 `health=0x4563`（17763），远高于阈值，`$0683` 请求 0 次。
不是 `$0685`/`MusicInitIndex` 的音乐重触发（`sfxTri_Beep` 是 tri 通道 SFX）。

**最小修复方向**：先验证低血时 `$0683 & 8` 每 16 帧出现；若出现而无声，根因在 triangle
合成（`apu.rs`）；若不出现，查 `check_health_beep` 调用/血量地址。不按房间改。

## 5. 击中敌人无音效

**现象**：打中敌人没有命中音效。

**复现命令（静态，可复算）**：

```bash
grep -RIn 'EnemyHit\|BigEnemyHit\|MetroidHit' crates/game-core/src/enemy | head
grep -RIn 'or_sfx_sq1_init' crates/game-core/src | head
```

**ROM 写/读点**：

```asm
SFX_EnemyHit: ; 07:CBB0
    lda #sfxSQ1_EnemyHit      ; %00000100
    bne SetSFXSQ1InitFlag     ; 07:CBC2 → SFXSQ1InitFlags($0681) |= $04
```

调用点：`UpdateEnemy 07:F59D/:F5A2`（`prg7_engine.asm:11112/:11115`）、
`UpdateMellow_Explode 07:FCBA:12506`；`BossHit/MetroidHit/BigEnemyHit` 从 `07:F589` 起按
`L968B[type]&0x0C` 分流。

**Rust 侧**：

- `crates/game-core/src/memmap/sound_ram_face.rs:143 OFF_SFXSQ1INITFLAGS=0x0681`；
  `sound/mod.rs:39 SQ1_INIT=0x0681`，`:43 TRI_INIT=0x0683`。
- `frame/memory.rs:801 or_sfx_sq1_init` 是统一写入口，但生产调用者只有
  `enemy/framework.rs:51`（OutOfPipe 0x08）、`:478`（0x80）、`:499`（0x40）、
  `samus/handler.rs`（Wave/Bullet/Jump）、`world/end_timer.rs`（0x08）。
- 敌命中路径（`enemy/framework.rs:610 ReadTableAt968B` 之后）**没有** `$0681|=0x04`；
  `$0683` 的 `BigEnemyHit/MetroidHit` 位也无生产写点。
- `sound/mod.rs` 已有 `EnemyHitSFXInit $B710`/`BigEnemyHitSFXInit $B7EF`/
  `MetroidHitSFXInit $B8A7` 初始化函数，但**请求层没有把它们接上**。

**判读**：不是「敌目录没有音效」，是命中判定后没有发出 SFX 请求（A 级缺口）。

**最小修复方向**：在与 ROM `UpdateEnemy` 同一判定点，按 `L968B[type]&0x0C` 写
`or_sfx_sq1_init(0x04)`（普通敌，已有入口）；BigEnemyHit/MetroidHit 需先补一个与
`or_sfx_sq1_init` 同形的 `or_sfx_tri_init`（底层走 `SoundInitFlags::set_tri`，不要绕 typed
真源裸写 `$0683`），再分别置 `0x04`/`0x20`。不按敌人编号/房间特判。

## 6. 可证伪预测

| # | 预测 | 判据 |
|---|---|---|
| P1 | 把 f4 `$0684=0x10` 的消费推到真正 Intro/FadeIn 后，f4 不再载 End 曲头，f28/f466 曲头不变 | §1 GDB 三连：f4 不再是 `$17` |
| P2 | 首区选曲本身正确 | 从 f466 起导出 WAV 能听出 Brinstar；若仍错，查 `SongBrinstarHeader` 四个流地址 `$B000/$57B0/$C1B0/$2BB1` |
| P3 | 长播杂音在 APU 合成层，不在 `$0600-$068D` | 重放同一 `audio3600.jsonl` 应稳定；改 LFSR/包络会变，状态字节不变 |
| P4 | 低血时 `$0683 & 8` 每 16 帧为 1；若为 1 仍无声，根因在 triangle 合成 | 低血调度 + §4 脚本 |
| P5 | 当前击中敌时 `$0681 & 4` 恒 0；补请求后同帧/下一帧为 1 | 敌命中帧 `$0681` 读数；若仍 0，写点未接 |

## 7. 边界

- #1/#5 是可复现 A 级；#2/#3 是**本会话未复现**，不冒充「已证 APU 根因」；#4 未触发。
- 没有 FCEUX 音频波形对照（headless 不能导 WAV），所以听感类结论最高只能到状态位 A 级。
- 本文件不实现修复；所有「最小方向」都要求走真实判定点，禁止帧号/房间特判。
