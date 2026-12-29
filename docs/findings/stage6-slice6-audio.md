# S6 切片 6 音频考证与实现记录

权威规格见 `docs/spec/stage6-slice6-audio.md`，实施计划见
`docs/superpowers/plans/2026-12-21-stage6-slice6-audio.md`。本文件记录实现期间的
证据、触发映射、缺口与验证命令；结论标注“已证实 / 假设 / 缺口”。

## 1. 已证实证据（旧 SoundEngine 语义）

- 旧 `crates/game-core/src/sound/hook.rs` 是 SFX/音乐请求语义账本：运行时只写请求旗，
  `SoundEngine` 每帧扫描请求，按 SFX 表 4 字节写入目标通道状态（证据级别 A：旧 core 可执行实现 +
  `refs/m1disasm/SRC/prg7_engine.asm` 的 `SFX_*` 子程序）。
- 旧 `SFX_SamusWalk`（`prg7_engine.asm` `CB96`；调用点 `SamusRun` `samL08`/`CD2B`）使用 `WalkSoundDelay`：进入
  Running（`SetSamusRun`，含 Running 中转身）时置 9，Running 地面帧在动画切换 early-return
  之后先递减，归零时重载 9 并请求 `SFX_SamusWalk`，随后才处理跳跃/射击/停步/转身；
  `SamusMoveVertically` 向下撞地且非滚球时 `@landingNoBall` 无条件请求 `SFX_SamusWalk`
  （`prg7_engine.asm:7260-7263`）；`SetSamusStand` 在 `SamusAccelX==0` 时另请求一次
  `SFX_SamusWalk`（`3359-3364`），Running 停步走 `SetSamusStand_NoFootstep` 不播。
  modern `player.rs` 的 `walk_sound_delay`/`walk_sound_requested` 对应 `tick_running_ground`，
  `step_physics` 在向下的地面碰撞处无条件置 `footstep_requested`（非 Rolling），
  `settle_to_stand` 保留 `SetSamusStand` 的 `accel_x==0` 判断。
- 旧 `SetSamusJump` / `SetSamusJumpPntUp` 共用 `LCFC5`：无条件请求 `SFX_SamusJump`；
  ScrewAttack 判定为 `ldx Samus.status; dex; bne`，仅 `samus.status==sa_Run(1)`（跑跳；
  跑跳时 status 保持 1）先请求 `SFX_ScrewAttack`，站立跳（`SamusStand` 置 `sa_Jump=2`）
  与 UP+JUMP（`SamusPntUp` 置 `sa_PntJump=6`）跳过。modern 由
  `Player::take_jump_sound()` 标记三种跳跃并请求 `SamusJump`，仅跑跳且持有 ScrewAttack
  时先请求 `ScrewAttack`；`PlayerEvent::Jumped` 契约范围（仅站立跳）不变。`SetSamusRun`
  重置 walk delay 9、`SetSamusRoll` 对应 `SamusBall`。
- 旧 `CheckHealthStatus`（`$CDFA`）：当 `Samus.isHit & 0x20 != 0` 时检查 `$73`（受击/击退
  语义字节）：`$73==0` 跳过、`$73` 符号位为 0（正值）也跳过，只有符号位为 1（默认 `$FF`）
  才请求 `SFX_SamusHit`（`prg7_engine.asm:3082-3099`）。死亡时 `SubtractHealth` 在血量归零
  路径直接请求 `SFX_SamusDie`（`3270-3276`）；`CheckHealthStatus` 死亡分支只调用
  `CheckHealthBeep`。低生命节拍 `CheckHealthBeep` 为 `hi==0 || (hi==1 && low<0x70)`
  （BCD 能量 < 170），每 16 帧请求 `SFX_Beep`，死亡路径同样调用。modern `sim.rs` 以
  `player.health.energy < 170 && tick_count & 15 == 0` 触发 Beep，不排除死亡态。
  > 【2026-12-21 更正】旧 T2 oracle 证据（`analysis/contract/s6-sfx-flow/raw/oracle.raw.jsonl`：f1006 受伤、f1008 `$0653=1,$0654=2`；f1086 受伤、f1088 同样）表明 Skree 命中（非致死与致死）都会走 `CheckHealthStatus` 请求 `SamusHit`，且契约观测相对受伤帧晚 2 帧；T1 oracle 死亡记录（f8945 `player_died`→f8946 SamusDie→f8947 SamusHit；f17425→f17426→f17427）进一步证明致死时 `SamusDie` 在死亡帧、`SamusHit` 在 T+2 并存。modern 已改为所有 `Damaged`（含致死）统一延迟两帧提交 `SamusHit`，致死 `Died` 同帧提交 `SamusDie`（旧 NMI 下 `SamusDie` 可晚 1 帧，属既有 Task4 帧序模型）；先前的“Skree 非致死不播 SamusHit”“致死只播 SamusDie”记录都是错的。"
- 旧射击音优先级：`samus_fire` 先置 Wave（SQ1 bit0）再置 Ice（SQ1 bit4），`scan_sound_flags`
  按 MSB 扫描，因此同时持有时先播 `IceBeam`，其次 `WaveBeam`，再 `LongRangeShot`/`ShortRangeShot`。
- 旧 `SFX_Door` 在 `DoorSubRoutine8C76/8C7E`（开门/关门动画）和 `UpdateDoor_Scroll` 配对门
  进入 phase 6 时请求：`UpdateDoor_Closed` HP 归零→status3（`areas_common.asm:1480-1515`，
  `8C7E`）、`UpdateDoor_LetSamusIn` phase4→5（`1605-1614`，`8C76`）、pair 门 phase6。
  modern `door.rs` 在 phase2→3、phase4→5、phase6、pair phase6 与蓝门 HP 归零 close 推 `Door`。
- 旧 `SFX_StatueRaise` 在 `StatueSystem::update_start_raising` 命中有效（未升起、raise_state=1、
  is_hit!=0）时请求。
- 旧 `SamusProjectileHitDoorOrStatue`：Samus 弹体命中非蓝门时，Missile 或 `BulletExplode`
  （anim_reset=145）播 `SamusBall`，否则播 `Metal`；蓝门家族不播。modern 在
  `DoorSystem::apply_weapon_hits` 对每个命中的非蓝门推一次对应 SFX（蓝门静默）。
- 旧 `EnemyReactToSamusProjectile`（`enemies/common.rs` 的 `react_to_player_projectile`）：
  - Ice 冻结静默；health==255 时非 Metroid → `Metal`，Metroid → `MetroidHit`；
  - 非冻结 Metroid 且非 Missile 时先按表播受击音，再 `@ineffective` 播 `MetroidHit`
    （同一命中可产生两个请求）；
  - miniboss → `BossHitLead1`；
  - 其余按 `rom_table_968b(area_window, enemy_type) & 0x0C`：0/4→`EnemyHit`，
    8→`BigEnemyHit`，其他→`MetroidHit`；
  - 受击音在 `ExplodeEnemy` 之前请求；普通敌人被 Missile/ScrewAttack 秒杀时仍先播受击音。
- 旧敌人激活路径 `07:F7xx`：`EN.delay` 归零且 `data05&0x08 != 0` 激活，`enemy_type==7`
  时请求 `SFX_OutOfPipe`；modern 在 `try_becoming_active` 激活成功且类型 7 时推 `OutOfPipe`。
- 旧敌人掉落拾取 `UpdateEnemy_Pickup 07:F483`：接触（`is_hit & 36 != 0`）先移除槽，
  `animFrame==128` → `MissilePickup`，其他 → `EnergyPickup`，并结算能量/导弹奖励；
  静态物品房 `PickupSystem` 只请求 PowerUp 音乐（Task6），没有 Energy/MissilePickup 音效。
- 旧 Tourian：EndTimer 每 32 帧 `OutOfPipe`（SQ1 bit3）、归零 `SilenceMusic`（noise bit）；
  MotherBrain Idle 命中 `BossHit`（Multi bit1）、`KILLED→DISAPPEAR` 请求静音、
  `MOTHER_BRAIN_DISAPPEAR` 每帧 `BombExplode`（noise）；modern 在
  `tourian.rs` 对应状态转移推 `pending_sfx`/`pending_silence`。
- 旧 Mellow 爆炸 `UpdateMellow_Explode`（`prg7_engine.asm:12502-12506`）：status3 清槽前请求
  `SFX_EnemyHit`；modern `enemies/mellow.rs` 在 status3 转 0 时向 EnemyPool pending 推
  `EnemyHit`，Sim 相位③ drain。
- 旧 Dragon 发射弹体触发 `SpitFlame`（`enemies/ai.rs` → `enemies/dragon.rs`）。
- 旧非有效密码路径请求 Multi 0x01 `IncorrectPassword`（`bridge.rs`）；modern
  `FlowOutcome::PasswordRejected` 推 `SfxId::IncorrectPasswordLead1`（`request_slot` 路由 Multi 槽）。

## 2. 旧调用点 → modern Sim 点 → 测试映射

| 语义 | 旧调用点（线索/证据） | modern 触发点 | 测试 |
|---|---|---|---|
| Jump / ScrewAttack | `prg7_engine.asm` `SetSamusJump`/`SetSamusJumpPntUp`/`LCFC5` | `player.rs` `take_jump_sound`（站立/跑跳/UP跳都播 SamusJump；仅跑跳 status=sa_Run 且持 ScrewAttack 先播 ScrewAttack） | `task5_player_event_sfx_mapping_covers_beams_and_survival`、`task5_running_jump_plays_screw_attack_but_standing_jump_does_not`、`task5_up_jump_plays_jump_but_not_screw_attack` |
| Walk / 转身 / 落地 / 停步 / SamusBall | `SetSamusRun`、`SetSamusStand`、`SetSamusStand_NoFootstep`、`SamusMoveVertically @landingNoBall` | `player.rs` `walk_sound_delay`、`tick_running_ground`、`step_physics` 落地无条件 `footstep_requested`、`settle_to_stand`；`sim.rs` drain | `task5_player_jump_shoot_and_walk_route_semantic_sfx`、`task5_running_turn_reloads_walk_delay_and_landing_plays_footstep`、`task5_running_jump_landing_with_direction_plays_walk_footstep` |
| Beam 射击 | `prg7_engine.asm` Fire / `handler.rs` | `sim.rs` `PlayerEvent::BeamFired` → Ice/Wave/Long/Short | `task5_player_event_sfx_mapping_covers_beams_and_survival` |
| Missile / Bomb launch | `prg7_engine.asm` Missile/Bomb 子程序 | `sim.rs` `PlayerEvent::MissileFired/BombPlaced` | `task5_player_event_sfx_mapping_covers_beams_and_survival` |
| Bomb explode | `weapons.rs` 旧 `BombExplode` | `weapons.rs` `update_bomb_countdown` 转 BombExplode | 既有 bomb 测试 + `task5` bomb pending 断言（见 `weapons.rs` 测试） |
| SamusHit / SamusDie / Beep | `CheckHealthStatus`、`SubtractHealth`、`CheckHealthBeep`、`UpdateSkreeProjectile` | `sim.rs` 所有 `Damaged`（碰撞/玩家事件/MotherBrain/Skree 弹）统一延迟 2 帧推 `SamusHit`、致死 `Died` 同帧推 `SamusDie`、低血 `<170` 每 16 帧网格 | `task5_player_event_sfx_mapping_covers_beams_and_survival`、`task5_low_health_beep_fires_on_sixteen_frame_grid`、`task5_skree_lethal_hit_plays_samus_die_sfx`（含致死 T+2 SamusHit 断言）、`task7_skree_hit_plays_samus_hit_two_frames_after_damage` |
| Pickup Energy/Missile | `UpdateEnemy_Pickup 07:F483` | `enemies/common.rs` status5 接触 `settle_pickup_reward` 后推 MissilePickup/EnergyPickup；静态 `PickupSystem` 不推 | `task5_enemy_drop_pickup_sfx_matches_anim_frame`、`task5_static_tank_pickup_does_not_play_drop_pickup_sfx` |
| EnemyHit / BigEnemyHit / BossHit / MetroidHit / Metal（含 Missile/Screw 秒杀、Metroid 双音效） | `EnemyReactToSamusProjectile` | `enemies/common.rs::react_to_player_projectile`（hurt 音先于 `explode_enemy`，Metroid 先表音再 MetroidHit） | `task5_react_classifies_metal_boss_and_normal_hit_sfx`、`task5_miniboss_complete_death_queues_boss_progress_and_delay_once` |
| OutOfPipe（type 7 激活） | 旧敌人激活 `07:F7xx` | `enemies/common.rs::try_becoming_active` + `update_slot` | `task5_enemy_type7_activation_queues_out_of_pipe` |
| SpitFlame | Dragon AI 旧弹体生成 | `enemies/ai.rs`/`dragon.rs` pending | `dragon_shoots_on_phase_zero_but_not_on_misfire` |
| Door open/LetSamusIn/close/pair-open | `DoorSubRoutine8C76/8C7E`、`UpdateDoor_Closed`、`UpdateDoor_LetSamusIn`、`UpdateDoor_Scroll` | `door.rs` phase2→3、phase4→5、close、pair-open pending | `task5_opening_and_let_samus_in_queue_door_sfx`、`task5_closing_pair_door_queues_door_sfx` |
| Mellow explode EnemyHit | `UpdateMellow_Explode 07:...` `prg7_engine.asm:12502-12506` | `enemies/mellow.rs` status3→0 pending → Sim 相位③ drain | `task5_mellow_explode_queues_enemy_hit_sfx` |
| 非蓝门弹体命中 SamusBall/Metal（蓝门静默） | `SamusProjectileHitDoorOrStatue` | `door.rs` `apply_weapon_hits` | `task5_missile_door_hit_plays_missile_or_metal_sfx` |
| StatueRaise | `Statue` 旧 raising | `statues.rs` `update_start_raising` pending | `hit_raises_kraid_after_16_pixels_and_sets_bit7` |
| EndTimer alarm / zero Silence | `prg7_engine.asm` Tourian | `tourian.rs` `update_end_timer` pending_sfx/pending_silence | `task5_end_timer_alarm_and_zero_queue_sfx` |
| MotherBrain hit / Silence / Disappear BombExplode | `prg3_tourian.asm` | `tourian.rs` MotherBrain 状态转移 | `task5_mother_brain_idle_hit_and_disappear_queue_sfx` |
| 密码错误 IncorrectPassword | `bridge.rs` | `sim.rs` `FlowOutcome::PasswordRejected` | `task5_password_rejected_queues_incorrect_password_sfx` |

所有触发都经 `SoundRequest::SfxInit`/`Silence` 提交（不写硬件寄存器）；`Sim::tick` 在
`tick_world` 末尾 drain 各系统 pending 队列并 tick 一次 `SoundEngine`（Task4 接线），因此
同 tick 进入 `SoundFrame`。

## 3. 显式缺口 / 未覆盖登记

- **电梯无专属 SFX（已证实）**：旧电梯/区域切换只触发区域音乐切换与 OutOfPipe 等流程，
  Task6 处理区域 BGM/音乐；Task5 不伪造电梯 SFX。
- **密码显示/GameOver/暂停/结局音乐/标题/物品房 BGM/PauseMusic**：属于 S6 Task6
  流程触发点，不在 Task5 范围；Task5 仅接入玩法 SFX（含低血 Beep、密码错误 SFX）。
- **`Damaged` 音效 `$73` 逐源条件（缺口）**：旧 `CheckHealthStatus` 仅在 `Samus.isHit & 0x20`
  且 `$73` 符号位为 1（默认 FF）时播放 `SamusHit`；现代 `DamageSource` 已有
  `EnemyBody`/`EnemyProjectile`/`SkreeProjectile` 三源（`game-domain/src/player.rs:75`）。
  > 【2026-12-21 更正】此前称 Skree 非致死静默是错误结论；oracle `s6-sfx-flow`/`t1-any-6725m` 已证实 Skree 非致死与致死都会触发 `SamusHit`（致死时 `SamusDie` T+0、`SamusHit` T+2）。现代映射对所有 `Damaged` 统一延迟 2 帧触发 `SamusHit`；未逐源证明 `$73` 在所有命中组合下等价，保留为机制缺口。
- **`BulletExplode` 非 145 的 Samus 弹路径（线索/限制）**：旧逻辑覆盖 `BulletExplode`
  的 anim_reset==145 与非 145；modern 当前生产路径构造 `DoorHitKind::BulletExplode` 的情况
  有限（`weapons.rs` 主要构造 Missile/Beam），但 `DoorSystem::apply_weapon_hits` 已按
  anim_reset==145 → SamusBall、否则 Metal 实现并用单元测试覆盖两种取值；若未来生产路径
  新增其他 anim_reset 需复用该语义。
- **部分旧 SFX 触发（Pause/Intro/PowerUp/音乐切换/多通道特殊路由等）**：由 Task6/后续 Task 逐项接入；
  Task5 未接入的点不在本文件宣称覆盖。
- **玩家岩浆跳跃（缺口）**：旧 `prg7_engine.asm:7145` 有岩浆中跳跃的 SFX 路径；现代尚无
  玩家岩浆机制，Task5 未接入该音效，待对应玩法移植时补。
- **Tourian/Statue/敌人/Door/Enemy 的 pending 单元测试**：部分测试只断言待发队列（pending），
  未逐条穿透到 `SoundFrame`；Sim 集成由 `task5_*` 路由测试覆盖，后续按需补端到端断言。
- **T2 自然场景覆盖**：Task5 的 Boss/Tourian 等事件依赖单测/集成测试；Task7 再新增
  `s6-sfx-flow`/`s6-bgm-flow` 场景并登记不可自然到达路径缺口，不伪造 `pass`。

## 4. 验证命令与结果（2026-12-21）

- 首次独立 `v-stage6-task5`：verdict=blocked，3 个阻断（普通敌人 Missile/Screw 秒杀丢 hurt 音、
  非蓝门弹体命中无 SamusBall/Metal、walk 转身重载与 SetSamusStand 脚步缺失）+ 核实非冻结
  Metroid 非导弹的双音效顺序。均已修复并补测。
- 第二次独立 `v-stage6-task5`：verdict=blocked，5 个阻断（Beep 阈值应为 BCD <170 且含死亡分支、
  Pickup SFX 应来自敌人掉落而非静态 PickupSystem、Wave+Ice 同时持有应播 IceBeam、
  Running walk 递减帧序/停步帧漏减、`PasswordRejected` 缺 IncorrectPassword）+
  非阻断建议（蓝门静默/BulletExplode 非145、SpitFlame/StatueRaise 断言）。均已修复：
  `player.rs` 将 walk delay/request 移入 Player 并保持旧帧序；`sim.rs` Beep <170、Ice 优先、
  PasswordRejected 推 `IncorrectPasswordLead1`、移除静态 Pickup SFX；`enemies/common.rs`
  敌人掉落接触推 Missile/EnergyPickup、hurt 音前置、Metroid 双音效、type7 OutOfPipe；
  `door.rs` 覆盖蓝门静默与非145 BulletExplode→Metal；Dragon/Statue 断言 pending；
- 修复后验证：`cargo test -p game-rules-nes --lib task5` **26 passed**；`cargo test --workspace --locked`
  **2190 passed / 0 failed / 1 ignored**（Game Paused 既有 ignored）；`rust_test_count` 基线
  2185→2190 已 `baseline update --reason` 留痕。
- 独立 `v-stage6-task5`（第三轮）：verdict=blocked（5 个行为阻断 + findings/验证记录纠正）：
  1) Door 缺 phase2→3 开门与 phase4→5 LetSamusIn 的 `SFX_Door`（`areas_common.asm:1480-1515/1605-1614`）；
  2) Mellow status3 爆炸缺 `SFX_EnemyHit`（`prg7_engine.asm:12502-12506`）；
  3) 跑跳与 UP+JUMP 缺 `SamusJump`，且旧 ScrewAttack 仅在跑跳 status=sa_Run 时触发；
  4) 跑跳带方向落地 `@landingNoBall` 缺无条件 `SamusWalk`；
  5) Skree 致死经 `SubtractHealth` 漏 `SamusDie`；
  > 【2026-12-21 更正】“非致命 Skree 旧 `$73` 条件不播 SamusHit”已被 Task7 oracle 推翻；非致命 Skree 也播 `SamusHit`。
  另纠正 findings 的落地/击退符号/Door 映射/DamageSource 缺口/测试数 20→21 等。
  上述 5 行为已修复并补测试（`task5_opening_and_let_samus_in_queue_door_sfx`、
  `task5_mellow_explode_queues_enemy_hit_sfx`、`task5_running_jump_plays_screw_attack_but_standing_jump_does_not`、
  `task5_up_jump_plays_jump_but_not_screw_attack`、`task5_running_jump_landing_with_direction_plays_walk_footstep`、
  `task5_skree_lethal_hit_plays_samus_die_sfx`），`task5` 测试 **26 passed**。
- 独立 `v-stage6-task5-r4`：verdict=**pass**（2026-12-21 只读证伪复核，详见 §4）。


## 4. 独立复核（2026-12-21）

- `v-stage6-task5-r4`（只读证伪复核）：**verdict: pass**，第三轮 5 项阻断
  （Door 开门/LetSamusIn、Mellow explode EnemyHit、跑跳/UP跳 SamusJump+ScrewAttack 语义、
  跑跳带方向落地 SamusWalk、Skree 致死 SamusDie）均已修复并补测；workspace 2190 passed、
  gates PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、rust_test_count 2190/2190）。
- 已处理非阻断：配对门 phase5→6 pending 断言、Skree 致死测试文案、SFX_SamusWalk 标签更正。
- 非阻断遗留：蓝门换音乐 quirk（既有 S2）、同 tick SamusHit/SamusDie 帧序
  （既有 Task4 模型）、玩家岩浆跳跃 3 处缺口；非致死 Skree 与 2 帧延迟已在 Task7 补测。

## 5. Task6 音乐与流程触发点（2026-12-21）

### 5.1 证据与映射

| 旧语义 | 旧证据 | 现代接入点 | 测试 |
|---|---|---|---|
| 标题开场曲 Intro | `prg0_title.asm:182-186`（`DrawIntroBackground`，`:184` `lda #sfxMulti_IntroMusic`；旧 `title/mod.rs:1314`）：写 `SFX_MULTI_INIT=0x10`（`MusicId::Intro`） | `sim.rs` `TitlePhase::IntroBackground` 进入拍 `MusicInit(Intro)` | `task6_title_intro_background_requests_intro_music_once`（f15） |
| 新游戏开场曲 FadeIn + 淡入完区乐/物品曲 | `SamusInit` 调 `IntroMusic`（`prg7_engine.asm:1971-1982`；`:2686` `lda #sfxMulti_Intro`，`constants.asm:172` `sfxMulti_Intro=%10000000`，现代 `MusicId::FadeIn`）；`SamusIntro` Timer3==0 清 `ItemRoomMusicStatus` + `StartMusic`（`prg7_engine.asm:2192-2201`） | 创建玩家提交 `MusicInit(FadeIn)`；`intro_lock_remaining` 归零 `clear_item_room_music`+`start_music(false)` | `task6_new_game_plays_fade_in_then_area_music_after_intro_lock`（f362/f801） |
| `GetRoomNum` 物品房状态 | `prg7_engine.asm:8046-8100`：命中 `AreaItemRoomNumbers`→1；否则旧值非0→`0x80`；`$FF`（旧 WorldMap 未用单元）直接返回不改；门阻挡由滚动调用点拦截不改 | `sim.rs::update_item_room_music_for_room` 在 `finish_room_load`/起始房恢复调用；`room_no==255` 为防御性参数 guard，与旧 `$FF` 条件近似而非同一值域 | `task6_item_room_music_update_and_door_completion` |
| `StartMusic` 四调用点 | `WaitTimer:1232`、`SamusIntro:2201`、`SamusDoor:4114`、`ElevatorD8BF:5034`（`prg7_engine.asm`） | `start_music(upward)` helper：电梯换区以 `is_upward()`（Transition 期间上行位未翻转，等价旧 status6 分支）或 status 非0且bit7未置→`0x81`+`ItemRoom`，否则区乐（Brinstar1/Norfair8/Kraid16/Tourian64/Ridley128） | 同上 + `task6_elevator_upward_forces_item_room_music_quirk` |
| 门完成音乐/`KraidRidleyPresent` | `crates/game-core/src/samus/handler.rs:1720-1739`：status!=0→StartMusic，bit7清0；KraidRidleyPresent!=0→TourianMusic+清 present+status=`0x80` | `door.rs::samus_door_handler` 返回完成 bool；`sim.rs::finish_door_music` | `task6_item_room_music_update_and_door_completion` |
| PowerUp BGM + WaitTimer240 恢复 | 旧 `PowerUpMusic` `$0684|=0x40`；`PowerUpDelayFlag`/`MiniBossKillDelayFlag`→WaitTimer：`NextRoutine!=4/6` 才 `StartMusic`（`prg7_engine.asm:1232`；旧 core `crates/game-core/src/frame/tick.rs:425-437`） | 拾取/miniboss delay 提交 `MusicInit(PowerUp)`；WaitTimer(next=GameEngine) 完成 `start_music(false)`；PrepareGameOver/GoPassword 不恢复 | `task6_power_up_music_and_wait_timer_restores_area_music` |
| 暂停/恢复 Pause | `GoMainRoutine` 写 `PauseMusic`（无效位：`constants.asm:151` `sfxNoise_PauseMusic=0x02` 映射 `sound_engine.asm:151-160` 噪声 init index6=`RTS`）；暂停切换由 `MainRoutine=PauseMode` 驱动，`SoundEngine_GameIsPaused`（`sound_engine.asm:349-369`，MainRoutine==PauseMode 入口 `:394-396`）首帧清声、18 帧内每4帧 GamePaused；恢复不自动 StartMusic | `sim.rs` 进入暂停 `SoundRequest::Pause(true)`，恢复/转 GoPassword `Pause(false)` | `task6_death_and_pause_submit_silence_and_pause_music` |
| 死亡/GoPassword 静音 | `GameEngine` Dead2/anim0→`SilenceMusic`；`GoPassword`→`SilenceMusic`；WaitTimer next=PrepareGameOver/GoPassword 不 StartMusic | `game_engine_tail` 死亡完成 `Silence(true)`；`pending_go_password` 拍 `Silence(true)` | `task6_death_and_pause_submit_silence_and_pause_music` + 既有 GameOver/password 测试 |
| 结局 End BGM | `LoadEndGFX` 写 `lda #sfxMulti_EndMusic; sta SFXMultiInitFlags`（`prg0_title.asm:3759-3760`；`constants.asm:174` `sfxMulti_EndMusic=$20` bit5）→`MusicId::End`；旧 core `title/mod.rs:1035-1056` 写 `0x80` 是其错误投影（0x80 实为 `sfxMulti_Intro`，现代 `MusicId::FadeIn`），现代按 asm `0x20` | `pending_ending_switch` 切 `Mode::Ending` 后 `MusicInit(End)` | `task6_ending_requests_end_music` |
| 跨区/密码恢复音乐状态 | 旧 `ElevatorD8BF` 换区后按 `Elevator.status==6` 上行 quirk 播 ItemRoom；密码恢复 `InitializeGame`（`prg0_title.asm:2704`）调 `ClearRAM_33_DF`（`prg7_engine.asm:493-504`，清 `$33-$DF` 含 `$79 ItemRoomMusicStatus`）+ `SilenceMusic`，之后 `SamusInit`/`StartMusic` 重开。备注：旧 WorldMap 起始房 Norfair2/Kraid2/Tourian14/Ridley2 与现代非 Brinstar 固定 room 2 的差异是既有 S5 问题；Tourian item_rooms 全 FF，本项 item_room_music 结果仍为0 | `switch_area` 尾 `start_music(elevator.is_upward())`；`apply_password_world_restore` `reset_sound` + 显式 `clear_item_room_music` 后按新起始房 GetRoomNum，随后创建玩家 FadeIn/区乐 | `task6_switch_area_requests_target_area_music`、`task6_password_restore_clears_sound_and_restarts_area_music`（预置 129 验证清为 0） |

### 5.2 显式缺口/限制

- **标题 `IntroMusicRestart` 循环**：旧标题在 `IntroMusicRestart` 计数（初值2，`prg0_title.asm:118-119`）归零时重播
  Intro 曲（`PrepIntroRestart` `prg0_title.asm:588-601`），现代 `TitleFlow` 无循环/计数，只播一次 Intro；登记缺口，不伪造。
- **暂停恢复后的 StartMusic**：按旧/规范恢复 Pause 不自动重启音乐（需外部 StartMusic）；`start_music(false)` 在非电梯调用点代表旧 `Elevator.status==6` 恒不成立的等价假设；现代暂停恢复只
  解除 Pause，不额外伪造 StartMusic。
- **`$0684` 旧 core 地址语义**：现代只用 `MusicInit(MusicId)` 语义请求，不写地址；`SoundFrame.music_started`
  仅内部输出事实，契约不新增 `music_started` 事件。旧 core `title/mod.rs:1056` 把结局 End 误写为 `0x80`（Intro 位），现代按 asm `LoadEndGFX` 的 `$20` 映射。旧 `DrawIntroBackground` 用 `sta` 赋值而现代 `MusicInit` 为 OR 置位；标题拍无并发 multi 位，当前等价。
- **蓝门换音乐 quirk**：沿用 S2/既有缺口（未建模），Task6 未新增。
- **T1/自然场景音乐观测**：契约不观测 BGM；Task7 的 `s6-bgm-flow` 只作流程回归，不宣称观测音乐。

### 5.3 验证结果（2026-12-21）

- `cargo test -p game-rules-nes --lib task6`：33 passed（含 Task6 9 项音乐/流程测 + 既有 task6 命名测试）。
- `cargo test --workspace --locked`：**2199 passed / 0 failed / 1 ignored**；`rust_test_count` 基线
  2190→2199（`baseline update --reason` 留痕）。
- `gates/cli.py check`：PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=1935 未涨）。
- 独立复核：`v-stage6-task6` 首轮 blocked（findings 旧证据两处 + 密码恢复 item_room_music 未清）→修复后 r2 blocked（findings 3 处旧证据/行号）→r3 blocked（findings 3 处行号/符号）→r4 **pass（无阻断）**；最终 `cargo test -p game-rules-nes --lib task6` 33 passed/0 failed（498 filtered）、workspace 2199 passed/0 failed/1 ignored、gates PASS=26 FAIL=0 SKIP=3 TOLERATED=1（strict_hits=0、legacy_hits=1935 未涨）。显式缺口见 §5.2。

## 6. Task7 音频场景与 SamusHit 时序证据（2026-12-21）

- 新增 T2 场景 `s6-sfx-flow`（自然输入 `cases/s6-sfx-flow.txt`，clone `s3-skree-mellow` 路线；
  观察 `sfx_triggered`）与 `s6-bgm-flow`（自然输入 `cases/s6-bgm-flow.txt`，clone
  `s4-item-pickup` 路线，帧数延至 2500 覆盖 WaitTimer 结束后的暂停/恢复：f2285 起按住 right，
  f2330 暂停、f2390 恢复，checkpoint f2340=f2380 位置冻结、f2400 恢复移动证明暂停；流程回归，
  不声明观测音乐）；契约场景总数 34→36。首版 f2060/f2080 的 start 落在 240 帧 WaitTimer 内
  （旧 WaitTimer 不读手柄）被 `v-stage6-task7` 指出未实际触发暂停，已重采 oracle 修正。
- `s6-sfx-flow` oracle（`analysis/contract/s6-sfx-flow/raw/oracle.raw.jsonl`）：f1006 血量
  768→544、f1008 `$0653/$0654=1/2`；f1086 血量 544→368、f1088 同样出现通道占用。
  modern 首跑仅 f1006 一条事件且早 2 帧：① `sim.rs` 原有映射在 Players/碰撞同帧立即提交
  `SamusHit`，而旧 `CheckHealthStatus` 在下一游戏帧采样受击并设置请求，NMI SoundEngine
  再消费，契约观测暗含 2 帧延迟；② `enemies/skree.rs` 的 `SkreeProjectile` 伤害路径只映射
  致死 `SamusDie`，漏了非致死 `Damaged→SamusHit`。证据：旧 `prg7_engine.asm:3082-3099`
  `CheckHealthStatus` 与 `12351-12427` `UpdateSkreeProjectile`（先 `KnockSamusBackIfCollided`
  后 `SubtractHealth`）；oracle raw 帧号/used 字段为 A 级运行时证据。
- 修复：`Sim` 新增 `pending_samus_hits: Vec<u32>`（按 `tick_count+2` 到期），集齐玩家事件 /
  MotherBrain 接触 / Skree 弹 / 碰撞事件里的所有 `Damaged`（含致死）；到期在 `sound.tick` 前统一
  `submit(SfxInit{SamusHit})`，`reset_sound` 清空队列；致死 `Died` 同帧提交 `SamusDie`，
  不再抑制 T+2 的 `SamusHit`。`enemies/skree.rs` 命中路径经 Sim 入队。
  `v-stage6-task7` 首次复核 blocked 发现“致死只播 SamusDie”被 T1 oracle 推翻（f8945→f8946→f8947、
  f17425→f17426→f17427），已删去按同组 `Died` 抑制的逻辑并补断言。
- 验证：`task7_skree_hit_plays_samus_hit_two_frames_after_damage` 与扩展的
  `task5_skree_lethal_hit_plays_samus_die_sfx`（T+0 SamusDie、T+2 SamusHit）覆盖延迟/致死分支；
  `python3 tools/contract/run.py run s6-sfx-flow --kernel modern --skip-oracle` → pass；
  `s6-bgm-flow` → pass（已重采 2500 帧 oracle；f2340/f2380 位置 159 冻结、f2400 位置 172 恢复）。
  Task7 已完成：`v-stage6-task7-r2` verdict=pass，提交 `885e125c` 并合并 master。

### 6.1 T1 `t1-any-6725m` 重采计数与首分歧（2026-12-21，现代 `sfx_triggered` 启用后）

- 命令：`python3 tools/contract/run.py run t1-any-6725m --kernel modern --skip-oracle`（oracle 为现有 28690 帧采集；
  `report.json` 状态 fail(diverge)）。
- 首个分歧：`game_mode_changed` frame 18；oracle 模式变化帧为 5998/9072/14156/17549/25571，modern 为
  18/3153/5857/9730/14159/17535/25574——既有 T1 时序/流程分歧，不是本 Task 新场景回归。该输入本身未到结局：
  两侧均未覆盖 `ending_reached`/`enemy_killed`/`item_collected`/`password_submitted`，oracle
  `area_changed`=1 而 modern 未覆盖 `area_changed`；不得宣称 T1 音频等价或 T1 到结局。
- 致死音频证据：T1 oracle 两次死亡均为 f8945/f17425 `player_died` → 下一帧 `sfx_triggered` ch3
  （SamusDie）→ 再下一帧 ch1+ch2（SamusHit）；modern 原先只在死亡帧 ch3、缺后续 ch1+ch2，
  修复后统一延迟队列；T1 modern 已重采，`sfx_triggered` 374（192/12/170）较修复前 368 增 6 条（三处死亡后各补 ch1+ch2 延迟事件），与致死 T+2 语义一致（该 T1 整体仍 fail(diverge)，逐帧等价未宣称）。
- 事件计数（28690 帧）：oracle `game_mode_changed` 5、`room_entered` 47、`player_shot` 42、`player_jumped` 1、
  `player_died` 2、`sfx_triggered` 238（channel1=57、channel2=8、channel3=173；首个 sfx f7138）；
  modern `game_mode_changed` 7、`room_entered` 24、`player_shot` 216、`player_jumped` 10、`player_died` 3、
  `sfx_triggered` 374（修复后重采；channel1=192、channel2=12、channel3=170；首个 sfx f570，最早差异 f570 oracle=0/modern=1）。
  差异随 T1 既有流程/动作分歧发散，登记为 S6 T1 覆盖证据，不作帧级等价声称。
- 场景契约：`run.py check` 通过 40 字段/15 事件/36 场景/0 容差（新增 `s6-sfx-flow`、`s6-bgm-flow`）。

### 6.2 Task7 验证记录（2026-12-21）

- 场景：`s6-sfx-flow`（modern pass，两次独立 0→非0；通道占用期间再次触发未覆盖，登记 route gap）、`s6-bgm-flow`（modern pass，2500 帧，WaitTimer 后真实暂停/恢复），自然输入无 provisions；
  `run.py check` 40 字段/15 事件/36 场景/0 容差；`pytest tools/tests/test_contract_manifests.py
  tools/tests/test_contract_inputs.py` 28 passed。
- 全量测试：`cargo test --workspace --locked` **2200 passed / 0 failed / 1 ignored**；
  `baseline update rust_test_count` 2199→2200；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1
  （strict_hits=0、legacy 1935 未涨、rust_test_count 2200/2200）。
- L4/all：`gates/cli.py l4` 退出 0（PASS：172 格 21 match/151 diff/0 blocked；判定腿 FCEUX-wine/gen4，
  本机 judge 子步骤报 numpy 缺失，属既有环境缺口）；`gates/cli.py all` check PASS=26 FAIL=0，
  selftest 169/173：3 项为 numpy 缺失（I1③/④/⑤），1 项 T1⑥ 为既有 sidecar 触达清单陈旧
  （多案 `0xCB96` 未登记、`0xCBAC` 计数陈旧），非 Task7 修改引入，如实记录不掩盖。
- 全量 `pytest tools/tests`：45 failed/487 passed（既有环境/历史用例失败，如 tools 包导入与
  test_nes_map/test_tas；Task7 改动域内契约测试 28 passed），不以此宣称全套绿。
- 独立复核：`v-stage6-task7` r1 verdict=blocked（① 致死仍须经 `CheckHealthStatus` 在 T+2 请求 `SamusHit`，T1 oracle f8945→8946→8947/f17425→17426→17427 证明；② `s6-bgm-flow` 原 press2060/2080 落在 WaitTimer 冻结期、未实际暂停）。均已修复：移除按 Died 抑制逻辑、扩展致死测试断言 T+0 SamusDie/T+2 SamusHit；`s6-bgm-flow` 延至 2500 帧并在 WaitTimer 后按键，重采 oracle 与 modern 均 pass（f2340=f2380 位置冻结/f2400 恢复）；T1 modern 修复后重采 sfx_triggered 374。`v-stage6-task7-r2` verdict=**pass**（无阻断；非阻断项——占用期再次触发未覆盖、T1 pre-fix 采集、Died 帧序措辞、笔误——均已登记/修正）。

## 7. Task8 离线出声、客观读数与 BUG-090 重估（2026-12-21）

### 7.1 复现命令与产物

```bash
# 与 s6 场景等价的最小输入（由 cases/s6-*.txt 的 press/hold 直接改写为 Script 行）
# /tmp/s6_sfx_flow.script: 310 START; 350 START; 802-999 RIGHT; frames=1100
# /tmp/s6_bgm_flow.script: 310/350 START; 910-1880 LEFT; 1590-1645 A; 1700-1755 A;
#   1880-1980 RIGHT; 1960-1985 RIGHT; 1962-2018 A; 2285-2450 RIGHT; 2330 START; 2390 START; frames=2500
RUSTFLAGS="-C linker=clang" cargo build --release -p game-shell-pc
./target/release/game-shell-pc --kernel modern --headless --script /tmp/s6_sfx_flow.script \
  --frames 1100 --audio-dump /tmp/s6_sfx_flow.wav --audio-log /tmp/s6_sfx_flow.jsonl
./target/release/game-shell-pc --kernel modern --headless --script /tmp/s6_bgm_flow.script \
  --frames 2500 --audio-dump /tmp/s6_bgm_flow.wav --audio-log /tmp/s6_bgm_flow.jsonl
```

两次命令均退出码 0。WAV 为单声道 44100 Hz、16-bit PCM；audio-log 每帧一行，行数=帧数
（1100/2500），首行均为 `{"frame":1,"writes":[["0x4017",192]]}`。日志由 `SoundFrame.writes`
经 `tone_write_register` 逐条映射（`modern.rs` audio 路径），并与 `ModernObserver` 的 `sfx_triggered`
同一帧观测并行；`modern_audio_export_writes_wav_and_log` 验证 400 帧日志与 WAV 生成。**本日志只含 SoundFrame 语义写流，不含 modern 平台开机 `$4011/$4015` 硬件初始化写**（该初始化在帧循环前直接送 PcAudio，为保持 `writes`/SoundFrame 逐条对应而不入日志；legacy 日志含 boot 写）。

- **初次生成发现静音缺口**：修复前两 WAV 虽然日志有 3452/8121 条寄存器写，但 PCM 全部为 0
  （整体/分段 RMS=0、peak=0、nonzero=0）。根因是旧 boot 在 `prg7_engine.asm:175-177` 只写一次
  `$4011=0`、`$4015=$0F`，现代 APU 四通道默认禁用而 modern runner 未写开机使能；SoundEngine 语义
  不产 `EnableVoices`。已在 `crates/game-shell/game-shell-pc/src/modern.rs` 帧循环前显式写
  `$4011=0`、`$4015=$0F`（不进入 SoundFrame/audio-log，保持日志逐条对应写入），并把
  `modern_audio_export_writes_wav_and_log` 扩展为 400 帧且断言 WAV 含 >1000 个非零样本（持续非静默，防全零回归）。
- **修复后客观读数**（Python `wave`/RMS，同一产物）：

| 产物 | 帧/退出 | WAV 字节 | 样本(44100Hz 单声道) | 非零样本 | 削波 | 分段 RMS（帧区间为左闭右开） |
|---|---:|---:|---:|---:|---:|---|
| `/tmp/s6_sfx_flow.wav` | 1100 / 0 | 1,617,014 | 808,485 (18.33s) | 733,425 | 0 | title[0,300)=2433.0；game[350,1000)=2034.0；hits[1000,1100)=1420.6 |
| `/tmp/s6_bgm_flow.wav` | 2500 / 0 | 3,674,976 | 1,837,466 (41.67s) | 1,732,129 | 0 | title[0,300)=2433.0；intro[350,850)=2199.5；item[850,1990)=2261.0；pickup[1990,2269)=2598.9；move[2269,2330)=1123.6；paused[2330,2390)=921.1；resumed[2390,2500)=1314.2 |

  采样数比 `frames*735` 少 15/34 样本（WAV 尾部取整），音频峰值未削波；s6-bgm 在 f2350-2389
  出现约 0.64s 的低/零能量段与暂停窗口吻合，其余零段为 f0 开机与标题/区域切换短段。
- **主观人听项（2026-12-21 用户确认）**：用户试听后确认“音效和音乐都能听到，没有明显卡顿或爆音”
  （两段产物 `/tmp/s6_sfx_flow.wav`、`/tmp/s6_bgm_flow.wav`，或由上文命令重生成）。此前执行环境无法
  播放音频的缺口已由用户主观确认闭合；客观读数与主观听感一致，不声称波形等价。

### 7.2 BUG-090 重估

- `docs/bug-ledger.md` BUG-090 原记录（2026-10-28）描述“PcAudio v1 桩、写流记数不合成、无设备输出”。
  该根因在阶段1/2 音频链演进中已消除：legacy `PcAudio` 已可合成并可 `--audio-dump`；modern
  `--audio-dump/--audio-log` 于 Task4 接通，本 Task8 又补齐现代开机 `$4015=$0F`，两场景 WAV 均
  有非零 PCM。故 BUG-090 按新验收**关闭（已解决；2026-12-21 用户听感确认音效/音乐可听、无明显卡顿或爆音）**，保留历史原文与日期更正记录。
- 遗留仍属阶段2整体出口/后续：默认路径仍为 legacy（modern 仅 `--headless`），T1 到结局与用户看录屏仍待；不在 Task8 冒充完成。

## 8. Task9 收口证据索引与遗留（2026-12-21）

### 8.1 证据索引（文件/提交）

| 主题 | 指针 |
|---|---|
| 规格/计划 | `docs/spec/stage6-slice6-audio.md`（§1 验收/§6 缺口）；`docs/superpowers/plans/2026-12-21-stage6-slice6-audio.md`（Tasks 1–10） |
| 结论/证据 | 本文件 §1–§7；旧核心语义依据 `docs/spec/audio-engine.md`、`docs/spec/apu-synth.md`、`docs/spec/bgm-switch-spec.md`；门禁/基线 `data/status/baselines/*` |
| 提交（master） | 规格/计划 `7144da8b`；Task1 `fcb077ab`；Task2 `957ffd63`；Task3 `c8f2d182`；Task4 `11c0a173`；Task5 `c0915efc`；Task6 `8388b849`；Task7 `885e125c`；Task8 `ff463458` |
| 音频代码 | `crates/game-domain/src/sound.rs`；`crates/game-data/src/assets.rs` SFX/音乐语义访问器；`crates/game-rules-nes/src/sound/{state,engine,music,sfx}.rs`；`crates/game-rules-nes/src/{sim.rs,player.rs,weapons.rs,door.rs,statues.rs,tourian.rs,enemies/{common.rs,ai.rs,dragon.rs,mellow.rs,skree.rs}}`；`crates/game-platform/src/apu.rs`；`crates/game-shell/game-shell-pc/src/{lib.rs,modern.rs,main.rs}` |
| 契约/场景 | `tools/contract/{oracle_adapter.py,schema.py}`；`data/contract/{scenarios.json,observation_map.json}`；`cases/s6-sfx-flow.txt`、`cases/s6-bgm-flow.txt`；`tools/tests/test_contract_{manifests,inputs}.py`；`crates/game-shell/game-shell-pc/tests/modern_audio_cli.rs` |
| 离线产物 | `/tmp/s6_sfx_flow.{wav,jsonl}`（1100 帧）、`/tmp/s6_bgm_flow.{wav,jsonl}`（2500 帧）；生成命令见 §7.1。SHA-256：sfx wav `b62b314fce3a6c037684726e367bd4ab978e158ea5e61ed07a8778bdadbc8ebb`、sfx log `ca93370ee52daddb97cb28ce2cd1f9654ad0ed661094d27b58b9dddae679e76c`、bgm wav `9ff6c27e0bf68dadf3a25f5c1a4d4f4bca91979e1550d798e5441b90b479ecd5`、bgm log `dbb0016d161b09c34435f9ac5f38a035a0dc0becc23e349aca83b3d904d65318`（重跑逐字节一致） |
| 人听/BUG | 用户 2026-12-21 试听确认见 §7.1；`docs/bug-ledger.md` BUG-090（2026-12-21 关闭/重估，历史保留） |
| 切片登记 | `docs/design/legacy-retirement-ledger.md` §15；`docs/design/modern-rewrite-development-plan.md` §5.1 S6 行 |

### 8.2 命令/日志/退出码与读数

- 退出码记录：cargo=0、契约 pytest=0、`run.py check`=0、`gates check`=0、`gates l4`=0（Task7 读数）、`gates all`=1（SELFTEST 169/173：既有 numpy 缺失 3 项 + T1⑥ sidecar 陈旧 1 项）、`run.py run t1-any-6725m --kernel modern --skip-oracle`=1（fail(diverge)，首分歧 game_mode_changed f18）。Task8 仅 shell/docs 改动不影响 Task7 的 l4/all 读数；阶段 2 整体出口仍未达成。
- 契约检查：`python3 tools/contract/run.py check` → 退出码 0；40 字段、15 事件、36 场景、0 容差，mapping `16185985b34b25827ba1a163f2a6231be7298e45547c279ac3fcc90ed0a4b13d`。
- 契约清单 pytest：`/home/peng/.vtf_tox_venvs/py310/bin/pytest tools/tests/test_contract_manifests.py tools/tests/test_contract_inputs.py -q` → **28 passed**（当前默认 `pytest`/`python3 -m pytest` 缺 `_pytest`，用既有 py310 venv）。
- 全量测试：`RUSTFLAGS="-C linker=clang" cargo test --workspace --locked` → **2200 passed / 0 failed / 1 ignored**；`rust_test_count` 基线 2200。
- 门禁：`python3 gates/cli.py check` → `PASS=26 FAIL=0 SKIP=3 TOLERATED=1`（strict_hits=0，legacy_hits=1935 未涨，`trace-diff` TOLERATED 为既有 samus-move3 缓存缺损项）。
- 场景：`s6-sfx-flow` pass、`s6-bgm-flow` pass（均 modern、自然输入无 provisions/fixtures）；36 场景报告汇总 22 pass / 12 fail / 2 error（未变的后两类为既有场景/环境/已知偏差，T1 fail 为已知 diverge，不宣称全 36 场景全绿）。
- L4/all（Task7 读数，Task8 仅 shell/docs 改动未改渲染/trace）：`gates/cli.py l4` exit0 PASS 172 格（21 match/151 diff/0 blocked）；`gates/cli.py all` check PASS=26/FAIL=0，selftest 169/173（既有 numpy 缺失 3 项 + sidecar 0xCB96 名单陈旧 1 项）。
- T1：`run.py run t1-any-6725m --kernel modern --skip-oracle` fail(diverge)，首分歧 `game_mode_changed` f18；oracle sfx_triggered 238（57/8/173），modern 374（192/12/170）；28690 帧，两侧无 `ending_reached`/`enemy_killed`/`item_collected`/`password_submitted`，oracle `area_changed`=1、modern 未覆盖；既有时序/流程分歧，不作音频等价或到结局声明。
- 人听：两段 WAV 非零/无削波/RMS 分段非零；2026-12-21 用户确认“音效和音乐都能听到，没有明显卡顿或爆音”；主观结论不扩展为逐波形等价。

### 8.3 缺口与遗留（不伪装关闭）

- 契约 T2 覆盖：`s6-sfx-flow` 只覆盖两次独立 0→非0（间隔 80 帧），**未覆盖通道占用期间再次触发**（route gap）；`s6-bgm-flow` 只作流程回归，**契约不新增 `music_started`、不直接观测音乐切换**，音乐由引擎单测/WAV 人听验证。
- 音乐/流程语义缺口（既有/未建模）：标题 `IntroMusicRestart` 循环、暂停恢复不自动 `StartMusic`、蓝门换音乐 quirk、物品房/秘密房间完整选曲边界等，均按 §5.2/Task6 findings 登记，不声称全路径音乐等价。
- T1/阶段 2 整体出口：T1 未到结局（无 `ending_reached`）、100% 整片回放未处置、默认路径仍为 legacy（modern 仅 `--headless`）、用户看录屏与阶段 2 整体出口独立复核仍待；本切片完成 S6 自身规格/计划/Task1–10（Task10 出口复核 pass，见 §8.5），不据此宣称阶段 2 完成。
- 旧核心/噪声：`crates/game-core/src/sound/**`、`crates/game-data/src/sound/**` 冻结作 legacy 缺省路径与交叉参考，阶段 4 统一删除；既有 `password-justin`/S3 时序偏差等旧账未由 S6 修复。

### 8.4 Task9 独立复核记录（2026-12-21）

`v-stage6-task9` 只读复核：首轮 blocked 两项（证据索引中 `tools/contract/observation_map.json` 不存在；Task9 要求“命令/日志/退出码”而 §8.2 缺各命令退出码、`gates all` 实际 EXIT=1 未记录），修复后 **verdict=pass**（无阻断）。复核重跑 `run.py check`=0、`gates check`=0（PASS=26 FAIL=0 SKIP=3 TOLERATED=1）、契约 pytest=28 passed、workspace=2200、两 T2 pass；路径更正与退出码记录与实测一致。非阻断：ledger `pytest=28 passed/0` 写法略异、`l4`/`all` 为 Task7 读数未重跑（Task8 diff 未改渲染/trace）。阶段 2 整体出口仍未达成。


### 8.5 Task10 出口复核记录（2026-12-21）

`v-stage6-exit` 独立只读出口复核（证伪抽检实现/测试/契约/缺口/验收范式）：**verdict=pass（无阻断）**。逐项核实 Task1–10 交付与证据、架构红线（game-rules-nes 无 game-core 依赖、strict 0/legacy 1935 未涨、无逻辑层 env 钩子、无新增 `unported!/todo!`、门禁与契约未弱化）、文档数字与实测一致、无过度宣称阶段 2 整体出口；S6 出口通过，阶段 2 整体出口仍未达成。

复核期间发现并已修复一项证据失效：`s6-sfx-flow` 的旧 oracle 流（header input sha `efbd18b1…`）采集于 case 补 route-gap 注释之前，与提交输入 `cases/s6-sfx-flow.txt`（sha `08909a06…`）不符，`run.py` 因 `oracle: header.input.sha256 与输入文件实际 SHA-256 不符` 拒绝复用；旧流与 impl 流的 4 条 `sfx_triggered` 语义相同，属证据哈希失效而非语义分歧。已用当前 case 重采 oracle（3 次流 sha 一致 `aaeb2cd1…`），重跑 `s6-sfx-flow` 与 `s6-bgm-flow` 均 pass/match（25/90 checks 全 match），并记录教训：场景输入文本变更须重采 oracle。非阻断缺口沿用 §8.3/§5.2 登记。
