# 声音缺口定界：游戏内 BGM、跳跃/射击 SFX 的触发链

> 范围：只读取证。写面 `docs/findings/sound-gaps.md`；`crates/` 零改动。
> 输入：Human 实测 6 项（标题 BGM ✅ / 开场声音 ✅ / 走路脚步 ✅ / 游戏内 BGM ❌ / 跳跃 ❌ / 射击 ❌）。

## 0. 结论（先看这张表）

| 现象 | ROM 触发点 | Rust 现状 | 归因 |
|---|---|---|---|
| 标题 BGM ✅ | 标题曲经 `SFXMultiInitFlags($0684)` 的 `IntroMusic` 路径 | `title`/`sound` 已接 | 输出链正常，作为对照 |
| 开场声音 ✅ | `SamusIntro` 的调色/精灵事件 | 已接 | 对照 |
| 走路脚步 ✅ | `SFX_SamusWalk ;07:CB96` → `SFXNoiseInitFlags($0680)` bit3 | `walk_sound_tick` 已置旗（`handler.rs:356`，锚 `$CB96`） | 对照：旗+引擎都通 |
| **游戏内 BGM ❌** | `SamusIntro` 收尾 `StartMusic ;07:D92C` → `MusicInitFlags($0685) |= AreaMusicFlag` → NMI `SoundEngine` 的 MusicInit/MusicLoop cycle → `$065D`/`$065E` → 音乐流 | 触发链已端口：`tick.rs:604`（SamusIntro 收尾）、`:400`（WaitTimer 后）、`elevator.rs:314`；`start_music` 在 `tick.rs:642`，消费在 `sound/hook.rs` 的 `B2B1/B2B6` 分支 | **不是「旗没置 / id 未端口 / 引擎 cycle 未跑」**（A 级触发链 + emu 实测）；静音点在 MusicInit→MusicLoop 的**音乐流消费/合成**面（B） |
| **跳跃 ❌** | `SetSamusJump` 共体 `07:CFF0` `jsr SFX_SamusJump`；`SFX_SamusJump ;07:CBAC` `lda #sfxSQ1_SamusJump($02)` → `SetSFXSQ1InitFlag ;07:CBC2` → `$0681 |= $02` | `set_samus_jump_anim`（`handler.rs:599`）写动画/位移/speedY/accelY，**没有写 `$0681`**；`set_samus_jump`/`PntUp` 都走它 | **旗没置**（A） |
| **射击 ❌** | 普通束：`FireSamusProjectile` 的 `@exit` 前 `ldx Objects.0.status,y / dex / bne @exit / jsr SFX_BulletFire`（`prg7_engine.asm:3893` 附近）；`SFX_BulletFire ;07:CBB4` `lda #sfxSQ1_BulletFire($10)` → `$0681 |= $10`。波束/冰束另有 `SFX_WaveFire`/`SFX_BulletFire` 分支 | `fire_samus_projectile_forwards`（`handler.rs:473`）与 upwards（`:530`）只经 `apply_wave_beam`（`:405`，置 `$0681|$04`）和 `apply_ice_beam`（`:424`，置 `$0681|$01`）；**普通 power beam（status=1、无波/冰）直接落 `@exit`，没有 `$0681|=0x10`** | **旗没置（仅普通束）**；波束/冰束 id 已端口（A） |

**一句话**：跳跃与普通束是两个明确的「旗没置」缺口；游戏内 BGM 的触发旗在 `f466` 已置、`f467` 被 SoundEngine 消费、`f481` 起有 APU 写，所以 BGM 不是触发链缺口，而是音乐流消费/合成面的下游缺口，下一步应做 Rust 侧 APU 写探针，不要先改 `start_music`。

## 1. 游戏内 BGM：ROM 链 + emu 实测

### 1.1 ROM 链（A）

1. `SamusIntro ;07:C9D7` 在 `Timer3==0` 时写 `ItemRoomMusicStatus←0`、`Samus.status←sa_Begin`、`jsr StartMusic ;07:D92C`、`SelectSamusPalette`、`MainRoutine←3`（`prg7_engine.asm:2192-2210`，Rust 对应 `tick.rs:604`）。
2. `StartMusic ;07:D92C`：电梯上行/item room 判后，`lda AreaMusicFlag`（各区 `$95CD`）`ora MusicInitFlags($0685) / sta`（`prg7_engine.asm:5070-5086`）。
3. NMI `SoundEngine ;07:B3B4`：四 init 子件后 `RunMusicLoopRoutine ;$BC36`（`$065D`/`B2B6`），其默认链续 `RunMusicInitRoutine ;$BC3D`（`$0685`/`B2B1`）→ `FindMusicInitIndex` 写 `$065E` → `GotoMusic0NInit` 置通道基址/曲头。
4. 之后每帧 `RunMusicLoopRoutine` 从 `$0630+2X` 基址取流，`UpdateAllMusicChannels` 写 `$4000-$400F`；`ClearInitFlags ;$B3D6` 在同一 NMI 末尾清六旗。

### 1.2 emu 实测（A，探针 `analysis/traces/case-sound238.frames.jsonl` / `case-sound238b.ctwrite.log`）

- `case-sound238`（600 帧、同 inputlog、watch `$0685/$065D/$065E/$0648/$002C`）：
  - f1–465 `$0685=0`；**f466 `$0685=1`（Brinstar AreaMusicFlag）**；**f467 `$0685=0`（SoundEngine 消费）**；f467 `$065E=7`（FindMusicInitIndex 写入的 index），f468 起 `$065E=$FF`；**`$065D`（MusicLoopFlags）全程 600 帧都是 0**。
  - f29 `$002C=0x2C`（SamusIntro 起），f466 前后到 0 —— 与 `StartMusic` 时点吻合。
- `case-sound238b`（600 帧、`ctwrite $4000-$4015`、`ctwindow 450 600`）：**f481 起有 127 笔 APU 写**，首帧：
  - `$4000=10`、`$4004=10`、`$400C=10`（Silence/clear）、`$4008=00`；
  - `$4002=C4`、`$4003=09`、`$4001=7F`；`$4006=75`、`$4007=0C`、`$4005=7F`；`$400A=F9`、`$400B=0A`、`$400E=01`、`$400F=38`；
  - f481 起 `$4000/$4004` 每帧变值（`34/3D→35/39→36/37→…`）⇒ MusicLoop 在推进音符。
- 这证明「ROM/emu 侧 BGM 的旗→消费→APU 写」链路完整，且 `$0685` 不是常驻（只在 f466 一帧），不能用「`$0685=0`」判断 BGM 没起。

### 1.3 Rust 现状（A 代码事实 / B 静音点）

- `frame/tick.rs:604`（`samus_intro` 收尾）调 `start_music`；`:400`（WaitTimer 后）也调；`world/elevator.rs:314` 在电梯转场调。
- `frame/tick.rs:642 start_music`：`area_header(IN_AREA&0x0F).music_flag` + item room 判，`$0685 |= a`；区头值已由 `game-data/assets.rs` 从 ROM `$95CD` 提取（测试 `area_header_rom_anchor_five_areas` 钉死 Brinstar=0x01）。
- `frame/nmi.rs` 的 SoundEngine 链：`SOUND_CYCLES` 四 init → `sound_dispatch_chain`；`sound/hook.rs` 的 `B2B1`（MusicInit）与 `B2B6`（MusicLoop）分支存在，`B2B6` 会读 `stream_by_base($0630+2X)`，`B2B1` 会写 `$065E`/曲头。
- 因此静态链上 **没有「BGM 旗没置」的缺口**；若 Human 实测静音，剩余候选按可能性：
  - C1（B）：`stream_by_base` 对 Brinstar 曲的 base 返回 `None`，`music.rs` 的 `None =>` 分支跳过该通道 ⇒ 四通道全静音；需在 Rust 侧打印 `$0630-$0637` 与 `game_data::assets::stream_by_base` 返回值。
  - C2（B）：`update_all_music_channels` 的 APU 事件未落到 PC 后端（`sound/hook.rs` 的 `for (a,v) in out.apu_events { mem.write_io }` 只在事件路径；主机 sink 是否消费需查 `game-shell-pc`）。
  - C3（C）：曲头/流数据包缺失；用 `song_stream(0,*).is_some()` 与 `stream_bases()` 表可一小时排除。
- 不把 BGM 归到「引擎 cycle 未跑」：`nmi.rs` 的 SoundEngine 每帧无条件跑四 init + MusicLoop；emu 里 `$065D` 全程 0，MusicLoop 走的是 `B2B6` 默认链续 `B2B1`（不是靠 `$065D≠0`），Rust 侧同链在 `hook.rs:58-59/102-110`。

## 2. 跳跃 SFX（确认缺口）

- ROM：`SetSamusJump` 共体在写 `jumpDsplcmnt←0/speedY←$FC` 后 `jsr SFX_SamusJump`（`prg7_engine.asm:3450-3460`，`07:CFF0`）；`SFX_SamusJump ;07:CBAC` = `lda #$02`，`SetSFXSQ1InitFlag ;07:CBC2` 做 `ora SFXSQ1InitFlags($0681)/sta`。
- Rust：`handler.rs:586 set_samus_jump` / `:593 set_samus_jump_pnt_up` → `:599 set_samus_jump_anim`；后者写 `animResetIndex/animIndex/animDelay/jump_displacement/speedY/accelY`，**没有 `or_sfx_sq1_init(0x02)`**。全仓 `or_sfx_sq1_init(0x02)` 不存在；`$0681` 的 `0x02` 只在 `samus/state.rs:1110`（岩浆态每4帧）与 `physics.rs:2497`（同）写。
- 结论：跳跃的「旗没置」是 A 级代码缺口；SFX id/数据/引擎均已端口（`sound/mod.rs:768 samus_jump_sfx_init`、`hook.rs:159`），只差触发。

## 3. 射击 SFX（确认缺口，范围=普通束）

- ROM：`FireSamusProjectile` 在装弹/放位后，`ldx Objects.0.status,y / dex / bne @exit / jsr SFX_BulletFire`（`prg7_engine.asm:3888-3895`）；只有 status==1（普通束）走 `SFX_BulletFire`；波束/冰束在各自 `Check...Wave/Ice` 分支置 `SFX_WaveFire`/`SFX_BulletFire`。`SFX_BulletFire ;07:CBB4` = `lda #sfxSQ1_BulletFire($10)` → `$0681|=$10`。
- Rust：`handler.rs:405 apply_wave_beam` 置 `0x04`（WaveFire）；`:424 apply_ice_beam` 置 `0x01`（BulletFire）；`:473 forwards` 与 `:530 upwards` 在二者都未命中（无波/无冰/非导弹）时只写 `DieDelay=$0C`，**没有普通束的 `$0681|=0x10`**。全仓 `or_sfx_sq1_init(0x10)` 不存在。
- 结论：普通 power beam 的「旗没置」是 A 级代码缺口；id/数据/引擎已端口（`SFX_BulletFire` 的 Sq1 记录、`sq1_sfx_cont` 分支在 `sound/mod.rs`）。导弹走 noise init，另行已验证；波束/冰束已有旗。

## 4. 可证伪预测

### 4.1 跳跃

在 `set_samus_jump_anim` 末尾（`speedY←$FC` 之后、`accelY` 之前或之后均可，asm 顺序是 CFF0 跳完 `jsr` 后 `ldy #$18`）加：

```rust
mem.or_sfx_sq1_init(0x02); // SFX_SamusJump（sfxSQ1_SamusJump）
```

预测（A）：按下跳的那一帧 `$0681` 出现 `0x02`；**下一帧 NMI** 的 SQ1 init 分支把 `$4000/$4001/$4002/$4003` 写成 `95/8C/40/B9`（`@SamusJump $B251`，12 帧软件时长），且 `$4000` 在 12 帧后由 end 路径写 `$10` 关闭。
**否证**：若跳跃帧 `$0681` 已置而 APU 无上述写，则 `samus_jump_sfx_init`/hook 路径另有缺口；若 `$0681` 仍未置，则 `set_samus_jump_anim` 未被调用（调用点问题，另查 `handler.rs:264/294`）。

### 4.2 射击（普通束）

在 `fire_samus_projectile_{forwards,upwards}` 的导弹/波/冰分派之后、`@exit` 之前，按 ROM 条件补：

```rust
// 仅普通束：status==1（InitBullet 后）；波/冰会先改 status=2/3
if mem.read_ram(base) == 1 {
    mem.or_sfx_sq1_init(0x10); // SFX_BulletFire（sfxSQ1_BulletFire）
}
```

预测：开火帧 `$0681` 出现 `0x10`；下一帧 NMI 的 SQ1 init 写 `$4000/$4001/...`（`SFXData` 的 `BulletFire` 记录），并在 `sq1_sfx_cont` 结束帧写 `$4000=$10`/清 cont 旗。
**否证**：若 `$0681` 置位但 APU 无写，检查 `B2B1` 的 id 映射；若 `$0681` 仍为0，检查 `fire_samus_projectile` 是否被 `SamusAttack` 调用（`handler.rs` 的 fire 分支）。

### 4.3 BGM（先分类再修）

在 PC 抓 `$0685/$065D/$065E/$0630-$0637` 与 `$4000-$400F` 写：

- 若 f≈466 `$0685=1`→f467 0、`$065E=7`（`$065D` 仍 0 属正常）、`$0630-$0637` 非0，但 `$4000` 无音乐写 ⇒ **音乐流消费/合成**（C1/C2），不要改 `start_music`。
- 若 `$0685` 从未置1 ⇒ `start_music` 未被调用/`AreaMusicFlag=0`，查 `tick.rs:604/:400`、`elevator.rs:314` 与 `assets.rs` 区头。
- 若 `$0630-$0637` 为0 ⇒ `stream_by_base`/曲头数据缺口（C3）。

## 5. 边界与分级

- A：RAM 写点/常量/ROM 行号、Rust 代码行号；B：BGM 静音点归到音乐流消费；C：曲头/流数据包缺失。
- 本卡不修 `crates/`，不新增 sound 探针；BGM 的下一步（Rust APU 写探针）建议另开一张小卡，避免把「触发链」和「音频后端」混在一起。
- 复跑：`python3 tools/scenario_run.py run /tmp/probe238.txt`、`/tmp/probe238b.txt`；产物 `analysis/traces/case-sound238*.frames.jsonl`、`case-sound238b.ctwrite.log`（本机 Mesen2.1.1，sha 见 run.json）。

## 6. 证据索引

- ROM：`prg7_engine.asm:3450-3460`（CFF0 jsr SFX_SamusJump）、`:2601-2625`（CBAC/CBC2）、`:3888-3895`（BulletFire）、`:5070-5086`（StartMusic）、`:2192-2210`（SamusIntro）。
- Rust：`samus/handler.rs:599`（set_samus_jump_anim）、`:356`（walk 旗）、`:405/:424/:473/:530`（波/冰/前/上）、`frame/tick.rs:604/:642`、`frame/nmi.rs`（SoundEngine 链）、`sound/hook.rs`（B2B1/B2B6）。
- emu：`analysis/traces/case-sound238.frames.jsonl`（f466 `$0685=1`、f467 `$0685=0` 且 `$065E=7`；`$065D` 全程 0）、`case-sound238b.ctwrite.log`（f481 起 127 笔 APU 写）。
- 证据分级：表内「归因」列逐项标 A/B/C；`BGM=下游 B` 不作为已修结论。

## 7. 门禁实测（提交时）

- 本卡写面仅 `docs/findings/sound-gaps.md`，`crates/` 零改动。
- `python3 gates/cli.py check` 当前树：**PASS=23 FAIL=1 SKIP=3 TOLERATED=1**；唯一红为 `arch-coupling`，指向 `crates/legacy-core/src/pickup/spawn.rs:270-273` 的 4 处新直接字面量（属 #238 之外的在途改动，不是本卡文件）；`rust_test_count` 1355/1360 仅 WARN。该项在本人改动前即存在，提交后由修复方复跑；本卡不把红项说成绿。
