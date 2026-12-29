# 声音五现象结论：首区错曲 / 长播杂音 / SFX 后恢复 / 低血量警报 / 击中敌无音效

- 任务：#579（把 #568 的五条声音结论落成仓库文档）。
- 取证 HEAD：`e4ddfbaf`；本文件只读，`crates/` 零改动。
- 五条中 **两条有 A 级可复现证据**（#1 曲头、#5 击中 SFX 缺口）；#2/#3 是「本会话未复现」，#4 是「未触发，不能判」。
  > 【2026-12-14 更正】本行已失效：见卷首更正块——#1 原主张被证伪、#5 降 B，仅 #4 保留未定。
- 统一口径：`A`=运行时断点/日志/全仓 grep 可直接复算；`B`=静态调用链推断；`C`=听感/猜测。
  > 【2026-12-14 更正】该口径与 AGENTS.md §3 冲突：A 级=ROM 字节/汇编行/Mesen trace/RAM dump/资源 hexdump；
  > **全仓 grep 缺失属 B 级**。本文后续按项目口径重分级。

> 【2026-12-14 更正（R13 对抗复核，见 [docs/rounds/r13-fix-correctness-review.md](../rounds/r13-fix-correctness-review.md)）】
> 复核以证伪立场独立复导 ROM 字节与运行时读数，推翻/下调了本文四处结论，历史主张保留如下：
> 1. **§1「f4 载 End 曲头」被本文自己贴的字节证伪**：`FRAME=4` 的 `17 00 f0 02 05 b9 b0 00 b0 76 b0 15 b1`
>    恰是 **Intro（`$BD8C`）**；`$BD7F`（End）是 `17 00 00 02 01 00 AC C5 AD F5 AC 8E AE`。旧代码在 f4 只会读到
>    **Brinstar**，End 只在旧代码的 f466 出现 ⇒「f4 载 End」既非改前也非改后（两条曲头同以 `17 00` 开头，
>    疑为只看首字节）。**复现**：`xxd -p -s 0x3d9c -l 13 "rom/Metroid (USA).nes"`（Intro）、
>    `xxd -p -s 0x3d8f -l 13`（End）。正确读数：f4=Intro、f28=FadeIn、f466=Brinstar。
> 2. **§5 由 A 降为 B**：`UpdateEnemy` 的**伤害反应已移植**（`crates/legacy-core/src/enemy/framework.rs:176
>    enemy_react_to_projectile`，调用点 `:737/:764`）；缺的是 `07:F589–F5AA` 的 **SFX 请求分支**（Metal
>    `F56C` / BossHit `F583` / EnemyHit `F59D` / BigEnemyHit `F5A7` / MetroidHit），且 `$0683` tri 请求需新增
>    `or_sfx_tri_init`（全仓只有 `or_sfx_sq1_init`/`or_sfx_multi_init`）。本文引用的
>    `crates/legacy-core/src/enemy/framework.rs:610` 是掉落路径错行（命中路径在 `:176`）。
> 3. **「生产代码无 `$0681 & $04` 写点」不成立**：`crates/legacy-core/src/samus/handler.rs:419`（`apply_wave_beam`）
>    写 `or_sfx_sq1_init(0x04)`，而 ROM `07:CBC6 SFX_WaveFire`=`#$01`、`#$04` 是 `sfxSQ1_EnemyHit`；
>    `handler.rs:431`（冰束）写 `#$01`，ROM `07:D38E → SFX_BulletFire=$10`。ROM 字节旁证 `$CBB0=A9 04`、
>    `$CBB4=A9 10`、`$CBC6=A9 01`。⇒ 补 SFX 前须先修 wave/ice 位，否则「击中敌 `$0681&4` 恒 0」是假命题。
> 4. **§3 判据恒真、§2 表格算术错**：f467–f3600 中 3133/3134 帧本就有 `$4000/$4004` 写，"下一帧有音乐写"
>    无鉴别力；所谓 noise 帧就是 BGM 自身 noise 通道（f466 写 `$400C=16`）⇒ §3 降为「判据无效，未验证」。
>    §2 末行 `2401–3600 | 3600 | 900` 实为 2401–3300；前两行行计数不可复现（HEAD 复跑 1168/1133，非 1158/1131）。
> 结论：本文宣称的「两条 A 级可复现」均不成立 ⇒ 更正后**仅 #4 保留未定，其余全部降为 B/C**；
> 「首区错曲」的根因仍未定位（f4 End 说已证伪）。


> 5. **wave/ice SFX 位互换已修（2026-12-14，本轮）**：`crates/legacy-core/src/samus/handler.rs` 的波束由
>    `or_sfx_sq1_init(0x04)` 改为 `0x01`（ROM `07:CBC6 lda #$01`）、冰束由 `0x01` 改为 `0x10`（`07:CBB4 lda #$10`）；
>    回归用例 `wave_beam_fire_sets_sfx_sq1_init_bit0` / `ice_beam_fire_sets_sfx_sq1_init_bit4`。
>    原文第 3 点里「补 SFX 前须先修 wave/ice 位」的前置条件已消除。
>
> 6. **`07:F589–F5AA` 受伤/无效 SFX 请求分支已移植（2026-12-14，本轮）**：`crates/legacy-core/src/enemy/framework.rs`
>    的 `enemy_react_to_projectile` 按 ROM 全序补齐——L968B×`$0C` 三档（`$00/$04 ⇒ SFX_EnemyHit`、
>    `$08 ⇒ SFX_BigEnemyHit`、`$0C ⇒ SFX_MetroidHit`）、miniboss ⇒ `SFX_BossHit`（`$0684` bit1）、
>    `health==$FF` 的 `SFX_Metal` + 清 `isHit`/`weaponAction`、metroid 挡、`prevStatus` 记账、瞬杀、扣血；
>    新增 `frame/memory.rs` 的 `or_sfx_tri_init`（`$0683`）与三个 SFX 只读取值器，回归用例
>    `crates/legacy-core/src/frame/tests_enemy_react_sfx.rs`（首版 11 例，现 16 例）。**级 B**（ROM 静态 + 单测）——
>    尚无「击中敌人出声」的正向运行时观测量。
>    L968B 是 16 项（ROM `$968B..$969A`，`extract.rs:571` count:16 与 ROM 逐字节一致；旧记「128 项」有误）。
>    ROM 以 `type` 全 8 位索引（`GetEnemyType` 写 `etype & $3F`），`type≥16` 时是**表尾读**——落到紧随其后
>    的 `EnemyForceSpeedDelay`（`$969B`，64 项）；`force_attribs_byte` 复刻该窗口，用例
>    `force_attribs_overread_follows_rom_adjacent_table` 锁 `$96A3=0x20`。
>
> 7. **R15 对抗复核钉出的 tough 误判已修（2026-12-14，本轮）**：复核以证伪立场复导 `prg7_engine.asm:11136-11210`，
>    指出第 6 条首版把 `:11140 asl / bmi` 误读成 specialAttribs **bit7/tough**——`asl` 搬的是 **bit6**，
>    与 `:11138 bit Temp0A / bvs` 同一位（miniboss）；该函数全程无 bit7 判据。修正：① 去掉 `!tough` 豁免
>    （带 bit7 的敌人吃导弹照常 `ExplodeEnemy`）；② `y_reg` 只在 miniboss / metroid 取 `type`，其余径取
>    `weaponAction`（`:11152 ldy Ens.0.weaponAction,x` 只在该径执行）；③ `explode_enemy` 改用入口 `Temp0A`，
>    不再重读此刻已被改写成 `$0A/$03` 的 `Ens.0.specialAttribs`（否则 miniboss 被普通束打死会误走
>    `SkipChunkyExplosion`）。用例改名/补测（bit7 吃导弹瞬杀、bit7 吃波束 −2），metroid 用例改用
>    Tourian（area3）type 0（`L977B[0]=$50` 才是真 metroid；旧用法 area0 type45 是 `EnProjectileMovementPtrTable`
>    窗口里的巧合字节 $99）⇒ 首版 13 例（后续增至 16 例）。第 6 条「按 ROM 全序补齐」的表述以此为界不再成立。
>
> 8. **两项「残留缺口」经复核后撤回（2026-12-14）**：① L968B 表长 16 B 是 ROM 原样，扩到 128 会引入
>    原版没有的行为（D4 违规），提案撤回；② 「`$0500` 波束与 TileBlasts 重叠」是漏看 `y` 的误判——
>    `Objects` 基址 `$0300`、`SamusProjectiles.0=$03D0` ⇒ `y=$D0/$E0/$F0`，`WeaponWaveDir,y=$05D2`
>    ⇒ wave 面有效地址 `$05D0-$05F2`，与 `$0500-$05CF` 不重叠。地址链与推翻过程见
>    [docs/findings/sfx-residual-closures.md](sfx-residual-closures.md)。

## TL;DR

| # | 现象 | 本轮结论 | 级别 | 可复现 |
|---|---|---|---|---|
| 1 | 首区 BGM 错 | **【2026-12-14 更正】**f4 = **Intro**、f28 FadeIn、f466 Brinstar；原「f4 载 End」已被 ROM 字节证伪（见卷首更正块 #1） | A（原主张证伪） | 是 |
| 2 | 长播后变纯杂音 | 3600 帧无「持续只写 noise」窗；本会话未复现，指向 `game-platform` APU 合成层 | B（未复现，根因未判） | 否 |
| 3 | SFX 后 BGM 不恢复 | **【2026-12-14 更正】**原判据（「每 16 帧有写」）恒真、无鉴别力（见更正块 #4）；现象本会话未复现 | B（未验证） | 否 |
| 4 | 低血量警报不复播 | `check_health_beep` 存在且与 ROM 同构；本会话高血，0 次触发 | 未定 | 否 |
| 5 | 击中敌人无音效 | **【2026-12-14 更正】**ROM 发 `SFX_EnemyHit`；伤害反应与 `07:F589–F5AA` 请求分支均已移植（更正块 #5/#6/#7；`frame/tests_enemy_react_sfx.rs` 16 例） | B（静态+单测） | 否 |

## 1. 首区错曲：f4 载 End 曲头【2026-12-14 更正：f4 实为 Intro，见卷首更正块 #1；本标题为历史主张】

**现象**：进入游戏后的首区 BGM 不正确，像是结束曲或错曲。

**复现命令**（当前 HEAD 实测，600 帧即可）：

```bash
cat > /tmp/init.gdb <<'GDB'
set pagination off
set confirm off
set $fc=0
break legacy_core::frame::engine::FrameEngine::tick_frame
commands
silent
set $fc=$fc+1
continue
end
break legacy_core::sound::initialize_music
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
  `crates/legacy-core/src/title/mod.rs:189 prep_restart`、`:214 writes SFX_MULTI_INIT 0x10`；
  ROM `PrepIntroRestart ; bank00:$82A3-$82EC`。
- `initialize_music` 当前在 `crates/legacy-core/src/sound/mod.rs:843`（入参 `(current_flags,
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
| 2401–3300 | 3300 | 900 |　← **【2026-12-14 更正】**原写 2401–3600（算术错）；且各行行计数与 HEAD 复跑不符（1168/1133 vs 1158/1131），此表降 B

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

**Rust 位置**：`crates/legacy-core/src/samus/physics.rs:1014 check_health_beep`，分支逐条同构；
调用 `set_samus_data → check_health_status`（`:1041`）每帧。

**未复现依据**：3600 帧会话 `health=0x4563`（17763），远高于阈值，`$0683` 请求 0 次。
不是 `$0685`/`MusicInitIndex` 的音乐重触发（`sfxTri_Beep` 是 tri 通道 SFX）。

**最小修复方向**：先验证低血时 `$0683 & 8` 每 16 帧出现；若出现而无声，根因在 triangle
合成（`apu.rs`）；若不出现，查 `check_health_beep` 调用/血量地址。不按房间改。

## 5. 击中敌人无音效

**现象**：打中敌人没有命中音效。

**复现命令（静态，可复算）**：

```bash
grep -RIn 'EnemyHit\|BigEnemyHit\|MetroidHit' crates/legacy-core/src/enemy | head
grep -RIn 'or_sfx_sq1_init' crates/legacy-core/src | head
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

- `crates/legacy-core/src/memmap/sound_ram_face.rs:143 OFF_SFXSQ1INITFLAGS=0x0681`；
  `sound/mod.rs:39 SQ1_INIT=0x0681`，`:43 TRI_INIT=0x0683`。
- `frame/memory.rs:801 or_sfx_sq1_init` 是统一写入口，但生产调用者只有
  `enemy/framework.rs:51`（OutOfPipe 0x08）、`:478`（0x80）、`:499`（0x40）、
  `samus/handler.rs`（Wave/Bullet/Jump）、`world/end_timer.rs`（0x08）。
- 敌命中路径（`enemy/framework.rs:610 ReadTableAt968B` 之后）**没有** `$0681|=0x04`；
  `$0683` 的 `BigEnemyHit/MetroidHit` 位也无生产写点。
- `sound/mod.rs` 已有 `EnemyHitSFXInit $B710`/`BigEnemyHitSFXInit $B7EF`/
  `MetroidHitSFXInit $B8A7` 初始化函数，但**请求层没有把它们接上**。

**判读**：不是「敌目录没有音效」，是命中判定后没有发出 SFX 请求（【2026-12-14 更正】B 级缺口——静态推断；见卷首更正块 #2）。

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

- #1 的原主张已被 ROM 字节证伪（f4=Intro 而非 End）；#5 降 B（缺的是 `07:F589–F5AA` 请求分支，不是「无写点」）；#2/#3 是**本会话未复现/判据无效**，不冒充「已证 APU 根因」；#4 未触发。
- 没有 FCEUX 音频波形对照（headless 不能导 WAV），所以听感类结论最高只能到状态位 A 级。
- 本文件不实现修复；所有「最小方向」都要求走真实判定点，禁止帧号/房间特判。
