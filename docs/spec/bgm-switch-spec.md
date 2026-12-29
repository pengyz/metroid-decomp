# BGM 切换链规格：开场→场景 BGM、物品获取 BGM

> 结论：两条链的**请求入口不同**，但在 `GotoMusicNNInit → InitializeMusic → MusicContFlags → ContinueMusic/UpdateAllMusicChannels` 汇合。
> - **场景 BGM**：请求已发出（`StartMusic` 写 `MusicInitFlags`），Rust 也有端口；`$0685` 在开场淡入完成帧被消费（`$065E` 出现区域曲 index），剩余静音在**消费面**，不在请求面。
> - **物品获取 BGM**：Rust 在拾取处只记账 `0x0CBF9`，**没有置 `SFXMultiInitFlags` bit6**，请求根本没发出——这是一条真缺口。

## 0. 结论表

| 现象 | ROM 请求点 | Rust 现状 | 判定 |
|---|---|---|---|
| 开场 BGM 能响 | `IntroMusic $CBFD` → `SFXMultiInit $0684` bit4 → `GotoMusic01Init` | `title`/`SamusIntro` 路径已端口；sound hook 有 0xBC7A 臂 | 通 |
| 开场结束后场景 BGM 不响 | `SamusIntro` 淡入完 → `jsr StartMusic $D92C` | `frame/tick.rs:600-604` 调 `start_music`（`:642-654`） | **请求通，下游断**（B，需 §4 探针定位） |
| 吃到变形球无物品 BGM | `PowerUpMusic $CBF9` → `$0684 |= $40` | `world/update.rs:266-272` 只 `DIVERGENCES.push(0x0CBF9)` | **请求未发**（A，代码缺口） |
| 物品 BGM 结束后恢复场景 BGM | `SetMainRoutine $C49A` 前 `jsr StartMusic` | `tick.rs` WaitTimer 分支已调 `start_music` | 通（但场景 BGM 仍受下游静音影响） |

## 1. 开场 BGM → 场景 BGM（ROM 逐跳）

1. **开场曲请求**（标题/新档）：`IntroMusic ;07:CBFD`（`prg7_engine.asm:2685-2686`）`lda #sfxMulti_IntroMusic($10)` → `SetSFXMultiInitFlag $CBFF` → `ldx #(SFXMultiInitFlags-SFXNoiseInitFlags)` → `SetSoundInitFlag $CBE8`：`ora $0680,x / sta $0680,x`。`SFXMultiInitFlags=$0684`。
2. **引擎分派**：NMI `jsr SoundEngine $B3B4`（`prg7_engine.asm:272`）；第 3 个 cycle `RunSFXMultiInitRoutine` 读 `$0684`，`SFXMultiInitRoutineTbl $BC06` 命中 bit4 → `GotoMusic01Init $BCA4` → `Music01Init`（SQ1 duty `$B6` / SQ2 `$F6`）→ `LBC8D: SetVolumeAndDisableSweep/InitializeMusic/UpdateAllMusicChannels`。
3. **淡入结束**：`SamusIntro ;07:C9D7`，`lda Timer3 / bne LC9F2`（`prg7_engine.asm:2192-2196`）——`Timer3==0` 时：
   - `sta ItemRoomMusicStatus`（清 `$79`）
   - `Samus.status ← sa_Begin`
   - **`jsr StartMusic $D92C`**（`:2201`）
   - `SelectSamusPalette`、`MainRoutine ← _id_GameEngine`。
4. **请求区乐**：`StartMusic ;07:D92C`（`:5061-5083`）：
   - 若 `Elevator.status==6` 且 `ElevatorType` 负（上行）→ 走 item 径；
   - 否则 `lda AreaMusicFlag`；`ldy ItemRoomMusicStatus`：`beq` 或 `bmi` 走区乐，否则 item；
   - **区乐**：`ora MusicInitFlags / sta MusicInitFlags`（`$0685`）。
   - **item 径**：`ItemRoomMusicStatus ← $81`、`A=music_ItemRoom($20)` 后同样 OR 进 `$0685`。
   - 区音乐的 flag：bank1 Brinstar `$01`、bank2 Norfair `$08`、bank3 Tourian `$40`、bank4 Kraid `$10`、bank5 Ridley `$80`（各 bank `$95CD`）。
5. **引擎换曲**：第 10 cycle `RunMusicInitRoutine $BC3D` 读 `$0685` → `GetSoundRoutine $B4BD` → `FindMusicInitIndex $BC53` 首次置位得 index（Brinstar=比特0→index7）→ `MusicRoutineTbl $BC26` → Brinstar `GotoMusic03Init $BC96`（duty `$34/$34`）→ `InitializeMusic $BF19`：`MusicContFlags $068D ← CurrentSoundFlags $064D`；按 `SongHeaderOffsetTable $BBFA[7]` 从 `SongHeaders $BD31` 装 13B 到 `$062B-$0637`；`UpdateAllMusicChannels $BAA5` 开始逐帧出声；之后每帧 `ContinueMusic $BC4B` 走 `$068D≠0`。
6. **Rust 落点**：`crates/legacy-core/src/frame/tick.rs:600-604`（淡入完）→ `start_music`（`:642-654`，OR `$0685`）；`sound/hook.rs:58-59` 把 `$BC36/$BC3D` 接到 `$065D/$0685`；`:238-270` 有 `GotoMusic00..05Init` 与 `InitializeMusic` 13B 头装载。
7. **断点判定**：在现场抓 `$0685`（请求）、`$065E`（index）、`$068D`（在播）、`$062B-$0637`（曲头）、`$0630-$0637`（通道流指针）。
   - `$0685` 有 bit、`$065E` 为该区 index、`$068D` 有 bit、`$0630..` 非 0：请求与初始化都通，断在**逐帧流/合成**（B，参 #238 §3/#240）。
   - `$068D=0`：断在 `InitializeMusic`（`CheckMusicFlags` 早退 / handler 未命中）。
   - `$0630..=0` 且 `stream_by_base(base)==None`：断在**曲头流指针/资产包**，不是请求。

## 2. 物品获取 BGM（ROM 逐跳）

1. **触碰判定**：`UpdateAllPowerUps $DB37` 槽环；`AreObjectsTouching`（Samus 对 powerup）carry clear ⇒ 触碰（`prg7_engine.asm:5595-5612`）。
2. **请求**：`jsr PowerUpMusic $CBF9`（`:5613`；miniboss 死亡径另见 `$DD75` `:6047`）：
   - `PowerUpMusic ;07:CBF9`：`lda #sfxMulti_PowerUp($40)` → `SetSFXMultiInitFlag $CBFF` → `ldx #(SFXMultiInitFlags-SFXNoiseInitFlags)` → `ora $0680,x / sta $0680,x`，即 **`$0684 |= $40`**。
3. **引擎分派**：`RunSFXMultiInitRoutine` 读 `$0684`，index1 → `GotoMusic01Init $BCA4` → `Music01Init`（`$B6/$F6`）→ `InitializeMusic` 按 `MusicInitIndex=9`（PowerUp）取 `SongPowerUpHeader` → `MusicContFlags` → 出声。
4. **授予与延迟**：`:5646-5658` `PowerUpDelayFlag($0109) ← $FF`、清槽、`ItemRoomMusicStatus←1`（若之前在 item room）；`GameEngine` 的延时分支 `:2039-2050` 清两旗并 `SetTimer(240 帧, routine3)`；`WaitTimer` 到点后 `:1232` `jsr StartMusic` 恢复区乐。
5. **Rust 现状**：
   - `pickup/spawn.rs:282-287` 已写 `PowerUpDelayFlag←$FF`、清槽、`ItemRoomMusicStatus`；
   - `world/update.rs:266-272` 拾取成功只 `DIVERGENCES.push(0x0CBF9)`，**没有 `or_sfx_multi_init(0x40)`**；`frame/memory.rs:642-644` 已有该 setter。
   - 因此 `$0684` 不会被置位，`SFXMultiInitRoutineTbl` 不派发，物品 BGM 请求缺失（A）。
   - 这是新缺口：`PowerUpMusic $CBF9` 请求面未端口（不是队列/音量问题）。**建议在 `docs/spec/porting-backlog.md` 登记为 backlog 新条目**；本卡写面只有本文件，未修改 backlog。

## 3. 共用机制与“修一处能否覆盖”

- 两条**请求入口分开**：场景 BGM 走 `StartMusic → MusicInitFlags($0685)`；物品 BGM 走 `PowerUpMusic → SFXMultiInitFlags($0684)`。
- 二者在 **`GotoMusicNNInit → LBC8D → InitializeMusic → MusicContFlags($068D) → UpdateAllMusicChannels`** 汇合。
- 所以：
  - 物品 BGM 只需补 `$0684 |= $40`，就能复用已端口的 `GotoMusic01Init/InitializeMusic` 链；
  - 场景 BGM 若断在消费面，修 `$0684` 不会让它响；两者不能互相证明。
- 否定式判据：补 `$0684` 后物品 BGM 仍不响 ⇒ 消费面也坏；场景 BGM 修好而物品仍不响 ⇒ 请求面缺口独立成立。

## 4. 可证伪判据

| # | 操作 | 期望（A 级观测） | 失败含义 |
|---|---|---|---|
| P1 | 补 `PowerUpMusic` 后吃变形球 | 拾取帧次帧 `$0684` bit6=1；再下一次 NMI `$065E=9`；`$068D` bit1（PowerUp） | `$0684` 有但 `$065E≠9` ⇒ SFXMulti 分派断 |
| P2 | 同帧 APU | SQ1 `$4000` 出现 PowerUp 头 duty/vol（`$B6` 族），`$4002/$4003` 周期初值 | 无 APU 写 ⇒ InitializeMusic/流断 |
| P3 | 开场淡入完 | `$0685` bit0/区 bit；次帧 `$065E=7`（Brinstar）；`$068D=1`；`$0630-$0637` 非0 | `$065E=7` 但 `$068D=0` ⇒ InitializeMusic 早退 |
| P4 | 240 帧后 | 物品曲停、`StartMusic` 再置 `$0685` 区 bit，`$065E=7` | 不恢复 ⇒ WaitTimer/StartMusic 调用断 |

采集命令（只读探针）：watch `0079/0684/0685/065E/068D/062B/0630..37/0109/001D/001E/002D`，ctwrite `0684/0685`；用 `tools/scenario_run.py`。

## 5. 边界与证据级别

- ROM 链、flag 地址、调用点：A（`refs/m1disasm/SRC` 行号 + 字节；`docs/spec/audio-engine.md` §1.4 交叉）。
- 场景 BGM“请求通、断在消费面”：B（#238 `case-sound238` 观测 `$0685=1→0`、`$065E=7→FF`；本卡未重跑同一探针）。
- 物品 BGM“请求未发”：A（`world/update.rs:266-272` 无 `$0684` 写；全仓 grep 只有 `DIVERGENCES`）。
- 本卡只写规格；`crates/` 零改动。

## 6. 复跑/定位命令

```bash
# 1) 全仓确认拾取请求面没有 $0684
grep -RIn "or_sfx_multi_init\|0x0684\|SFXMultiInitFlags" crates/legacy-core/src | grep -v test

# 2) 现有 BGM 探针帧表
python3 - <<'PY'
import json
for l in open('analysis/traces/case-sound238.frames.jsonl'):
 d=json.loads(l)
 if d.get('f') in (466,467,468,481):
  w=d['w']; print(d['f'], {k:w.get(k) for k in ('001d','001e','0079','065e','0685','068d')})
PY

# 3) 下一次探针（本卡未跑，规格给出）
# watch 0079 0684 0685 065e 068d 062b 0630 0631 0632 0633 0634 0635 0636 0637 0109 001d 001e 002d
# ctwrite 0684
# ctwrite 0685
```

## 7. 证据清单

- `refs/m1disasm/SRC/prg7_engine.asm:2192-2201`（SamusIntro→StartMusic）、`:5061-5083`（StartMusic）、`:5595-5658`（拾取→PowerUpMusic→延迟）、`:2039-2050`（延时旗）、`:1232`（恢复区乐）、`:2681-2686`（PowerUpMusic/IntroMusic）。
- `refs/m1disasm/SRC/sound_engine.asm:2040-2135`（SongHeader/SFXMulti/MusicRoutine 表与分派）、`:2660-2680`（InitializeMusic）。
- `refs/m1disasm/SRC/constants.asm:172-188`（sfxMulti/music 位值）。
- `crates/legacy-core/src/frame/tick.rs:600-604,642-654`；`crates/legacy-core/src/world/update.rs:266-272`；`crates/legacy-core/src/pickup/spawn.rs:282-287`；`crates/legacy-core/src/sound/hook.rs:58-59,238-270`；`crates/legacy-core/src/sound/mod.rs:805-819`；`crates/legacy-core/src/frame/memory.rs:642-644`。
- `docs/spec/audio-engine.md` §1.4、§3.2、§3.3；`docs/findings/sound-gaps.md`（#238）。
