# 渲染/可玩性修复落地记录（2026-12-26，帧对拍）

> 任务来源：用户 m72368/m73822/m73994/m74031（能力球不绘制、子弹不绘制、射击动画、移动射击虚影、
> 受击行为、死亡行为、竖井上跳 Y 错位/卡地板）；交接文件 `HANDOFF-render-fixes.md`（本次工作后删除）。
> 本文只记**已证实结论**（A 级证据=ROM ASM 地址+字节 / FCEUX 实测 / 对拍数字）与显式标注的缺口/假设；
> 纪律：不 push、不改阈值/白名单、Stage A 不改原版 quirks。

## 1. 对拍结果（像素面，现代 p face f = 状态 f−1；FCEUX 2.2.3 wine）

| 窗口 | 帧数 | 修复前一致 | 修复后一致 | 剩余差异帧 |
|---|---|---|---|---|
| bullets 1285–1320 | 36 | 29/36 | **31/36** | f1308(5870px)/f1309(5884px) 全屏；f1310(321px bbox 122..142,100..146)、f1316(25px 122..128,118..124)、f1320(184px 112..127,100..123) |
| item 480–700 | 221 | 127/221 | **215/221** | f484(9741)/f485(10049)/f486(266 bbox 94..207,25..40)；f673/f674(7789)/f675(7845) |
| rolling 940–1010 | 71 | 69/71 | 69/71 | f947(7693)/f948(7572) 全屏 |
| damage 2175–2210 | 36 | 0/36 | **36/36**（`/tmp/repro_out/damage4`、`/tmp/repro_out/dmg5` 均 0 像素差） | 无 |
| death 42050–42150 | 101 | 0/101 | 0/101 | 101 帧全屏 14166–14513px（根因见 §3，**f6150 起状态相位即分歧**，非死亡链本身） |

修复前数字来自 `HANDOFF-render-fixes.md` §4（repro_base vs repro_modern）；修复后为
`/tmp/repro_out/{bullets2,item2,rolling2,damage2,death2}/summary.json`（2026-12-26 05:15 用当前源码
`cargo build --release -p game-pc --locked` 重建后以 `repro_lag.sched` 重采；`summary.json` 为 list：
`{f,diff,first,bbox}`）。此前的旧目录（bullets_final / item_final / rolling_final / damage4 / dmg5 /
death_final）数字一致，但二进制早于 B1/B2/B3 修正，以 `*2` 目录为准。

状态时间线（`/tmp/cmp_timeline.py`，`/tmp/t7_full_o/oracle.jsonl` vs `/tmp/ds5.txt`，0–42150）：
共 24 个差异 run = 23 个 1–2 帧瞬态（483–484、674、947、1135、1308、2209、2211–2213、2215–2216、
2519、3001–3002、3122–3123、3240–3241、3364–3365、3486–3487、3623–3624、3741–3742、4469–4470、
4594–4595、4644–4645、4702–4703、5203–5204、5392、5565）+ 6150–42149 持续段：x(首差 6150)、
scroll_x(6150)、y(6298)、health(6298)、action(6308)。逐帧：NES 6147 room21 触发、6148 冻结、
6149 x111、6150 x109/sx253；现代 6147 触发、6148 冻结、6149 finish x111、**6150 末冻拍仍 x111**，
6151 才 x109/sx253 → 现代 f6150 起 x/scroll 永久落后 1 拍。此脉络见 §3/BUG-093。
注：此时间线在 B1/B2/B3 修正之后用同一 sched 重跑确认（`/tmp/ds6.txt` vs `/tmp/t7_full_o/oracle.jsonl`，
`python3 /tmp/cmp_timeline.py /tmp/t7_full_o/oracle.jsonl /tmp/ds6.txt 42150` → 仍 24 runs：23 瞬态 +
6150 起持续段，数字与修正前一致）。

## 2. 已落地根因与证据（全部 A 级：`refs/m1disasm/SRC/prg7_engine.asm` + FCEUX 实测）

### P3 跑动 + 上指 + 开火动画（f1296/f1302，bullets 窗）
- ASM `SamusRun_Fire 07:CDD7`：先 `FireSamusProjectile` 置 `animIndex=9, delay=0`；若 `Joy1&UP` →
  `A=(animIndex−animResetIndex)&3`，查表 `07:CDF6=[63,59,61,63]`（RunPntUpFire3/1/2/3）→
  `SetSamusNextAnim 07:CF6E`（`animIndex=A; animDelay=0`，**不动 animResetIndex**）；否则 `animIndex=34`。
  `SamusRun_SetAnim 07:CDBF` 的 `wanted!=animResetIndex` 分支 `SetSamusAnim+SetSamusData_3FrameAnimDelay`
  后 `pla pla` 跳过 fire 判定。`FireSamusProjectileUpwards 07:D2D9` 的 sa_Run 分支只 `rts`。
- 现代 `crates/game-rules-nes/src/player.rs tick_running_ground` 补上指分支（`ANIM_RUN_POINT_UP_FIRE_TABLE`，
  `i = anim_index.wrapping_sub(anim_reset) & 3`，表 `[63,59,61,63]`，不写 anim_reset），
  单测 `running_ground_up_fire_uses_phase_table_and_keeps_anim_reset`、
  `running_ground_up_fire_phase_table_matches_cdf6`、`running_ground_fire_without_up_uses_run_fire_animation`。
- 新弹生成拍不绘制：`FireSamusProjectile 07:D1EE` 建槽只写 `animResetIndex=27`（RegularBullet）不写
  `animFrame`；`UpdateWorld 07:CB29` 先 `UpdateSamusProjectiles 07:D4BF` 后 `UpdateSamus 07:CC0D`，新弹
  下一 tick 经 `UpdateObjAnim 07:DC8F` 才写帧（RegularBullet frame=40）。现代
  `crates/game-rules-nes/src/weapons.rs fire()/place_bomb()` 建槽置 `anim_frame=255` 哨兵；
  `crates/game-render-nes/src/scene.rs projectile_sprites` 精确跳过 `0xF7/0xFF`；
  测试 `newly_spawned_projectile_is_not_drawn_until_next_tick_animation_update`。

### OAM 优先级与绘制次序（虚影 / 子弹被盖 / 道具球）
- NES：`WriteSpriteRAM 07:DEE6` 按 OAM 槽序写入 $0200，低号优先；PPU 规则「像素由编号最小的不透明
  精灵决定，即使该精灵 priority=0 被背景挡住，后面的精灵也不透出」。`UpdateWorld 07:CB29` 顺序：
  `UpdateAllEnemies`（槽 5→0）→ `UpdateSamusProjectiles`（0→1→2）→ `UpdateSamus` → `UpdateElevator`
  → `UpdateAllEnProjectiles`（5→0）→ `UpdateAllDoors` → `DisplayHUD` → `UpdateAllPowerUps`。
- 现代：`crates/game-render-nes/src/present.rs rasterize` 增 `sprite_claimed: Vec<bool>` 首占遮罩
  （`draw_sprite`/`draw_sprite_small` 参数 `claimed: &mut [bool]`：`if claimed[idx]{continue;} claimed[idx]=true; if !sprite.priority && bg_opaque[idx]{continue;}`）；
  `crates/game-render-nes/src/scene.rs project_game` 顺序改为 enemies(5→0)→玩家 projectiles(0→2)→Samus
  →elevator→enemy_projectiles(5→0)→doors→HUD→items；`crates/game-app/src/view.rs project_enemy_slots` 倒序；
  `SceneView` 增 `enemy_projectiles`。测试 `lower_oam_sprite_behind_background_still_blocks_later_sprite`、
  `project_game_emits_sprites_in_nes_oam_order_with_enemy_projectiles_after_samus`、
  `enemy_slots_project_in_low_index_order_five_to_zero`。

### P1 统一「绘制时 FrameCount」
- NES `FrameCount($2D)` 在 tick 末尾 `inc`（07:C0C5）；同一 tick 内的绘制消费的是**当 tick 的 FC**。
  现代此前混用 `tick_count`/`enemy_frame_count`。现 `SceneView` 增 `draw_frame_count: u8`（最近一次
  UpdateWorld 绘制 OAM 时的 FC 快照；`Sim::drawn_frame_count`），消费点：
  `scene.rs enemy_object_control`（status5 `(fc&2)>>1`；status6 `0x80|0x20`）、道具调色板
  `(=(fc>>1)&3)`、电梯 `fc&1 != 1`；`view.rs` 填 `sim.drawn_frame_count()`。
  测试 `pickup_flash_and_item_palette_follow_draw_frame_count`、
  `scene_view_reads_draw_frame_count_and_items_from_shadow_snapshot`。
- 与 P2 同源：`UpdateAllPowerUps 07:DB37` 每 tick 先 `ObjDrawFrame` 写 OAM 再 `AreObjectsTouching`
  判拾取清槽；冻结期（WaitTimer/暂停/PrepareGameOver/载房窗）NMI 仍 DMA 旧 OAM。

### P2 暂停期道具球保留（item f685–700）
- 根因（verifier 证伪旧设想后取证）：`itemram.ram.txt` f685 起 `MainRoutine=9`（WaitTimer）、
  `PowerUps.0.type=255`（已清）、FC 继续递增；`/tmp/oam_item.txt` f685–700 全部 22 个 OAM 槽冻结
  （球槽 18–21 attr=3→2 冻结）。→ OAM shadow 不重写 + NMI 继续 DMA 旧 OAM → 球仍显示。
- 现代 `crates/game-rules-nes/src/sim.rs` 增 `drawn_items: [PowerUpSlot;2]`、`drawn_frame_count: u8`
  （初值 255），每 tick 相位⑱在 `power_ups.update` 前把**当拍真正写入 OAM 的道具**（kind 存在且
  `room.layout_for_page(slot.name_table).is_passable(col,row)`）快照；冻结拍不更新；
  `reset_new_game_world`/`apply_password_world_restore` 清空；`view.rs items` 直接用
  `sim.drawn_items()`（不再用当前布局重过滤）。
  测试 `drawn_items_persist_through_pickup_wait_timer_freeze`。

### 门动画
- ASM `UpdateDoor_Closed` 每 tick `DrawDoor → AnimDrawObject(A=6) → UpdateObjAnim 07:DC8F` 推进
  动画基值 46→47→48（data[48]=`ObjFrame_DoorClosed` 49）。现代 `crates/game-rules-nes/src/door.rs`
  `advance_open_animation` 改名 `advance_door_animation`，phase 2 未命中/Hp>0 拍也推进；
  `close_door` 后基值从 46 重播。测试 `closed_door_animation_advances_to_door_closed_frame`。

### 受击闪烁与 0xF7 隐藏
- ASM `CheckHealthStatus 07:CDFA`：非受击帧仍递减无敌并闪烁（`KnockbackIsBomb77` bit7 置位且
  `FrameCount&1==0` → animDelay=0、animFrame=0xF7）；受击分支 `jsr IsSamusDead; bne @endIf_A`
  死时跳过闪烁。现代 `player.rs apply_invincibility_blink(fc)`；`scene.rs samus_frame_sprites`
  0xF7 → 空。测试 `invincibility_blink_hides_samus_on_even_frame_count_only`、
  `samus_frame_none_hides_player_sprite`。
- **末拍闪烁（verifier B1）**：`CheckHealthStatus` 在 `invincibleDelay 1→0` 的末拍仍执行闪烁判定
  （A 为 `dec` 前值，`delay=1` → `Adiv16(1)=0`，仍走 `KnockbackIsBomb77` 分支），下一拍
  `delay==0` 才不再闪。
  现代 `tick_invulnerability` 原先在递减到 0 时清 `knockback_flicker` 导致末拍少隐藏 1 帧；
  已改为只在 `delay==0` 分支清 `knockback_dir`（`knockback_flicker` 留到下一拍）。
  测试：`invulnerability_decrements_and_pushes_velocity_on_old_schedule`（50 拍后 flicker 仍 true、
  再 1 拍 false）、`invulnerability_and_knockback_run_through_tick_before_physics` 同改、
  新增 `last_invincibility_tick_still_hides_samus_on_even_frame_count`（delay=1 → tick → 0，
  偶数 FC 仍隐藏 247；下一拍清 flicker 后不再隐藏）。
- damage 窗口（2175–2210）此前 0/36 的像素差源于受击闪帧时点与状态，修复后 36/36 零差
  （`repro_lag.sched` 含 291 条 lag 行；用无 lag 的 `repro.sched` 会全屏差）。

### 死亡链（用户「萨姆斯死亡行为异常」）
- ASM：`SubtractHealth` 死分支 status=sa_Dead(7)、`SetSamusExplode 07:CC8B`（jumpDisplcmnt=$50、
  animReset=animIndex=50=ObjAnim_SamusExplode [53,0xFF]、animDelay=0、ObjectCounter=0）；
  `SamusDead 07:D41A = lda #1; jmp SetSamusData`（UpdateObjAnim(1)→CheckHealthStatus→LavaAndMoveCheck→
  …→ObjDrawFrame）；`SamusDead2 07:D41F = dec Samus.animDelay; rts`。
- `ObjDrawFrame 07:DE4A` 对 Samus 且 place7（ctrl&0x0F==7）分支：`inc ObjectCounter`、
  `ExplodeRotationTbl 07:DC8B=[00,80,C0,40]` OR 进 attr 低 6 位、`cmp #$19(25)` → status=sa_Dead2(8)、
  animDelay=$28(40)、该帧 `ClearObjectCntrl` 不画；否则画 6 精灵（`ObjFrame_SamusExplode` frame 53：
  `[07,00,00,FC,FC,00, 0B,0C,1B,1C,2B,2C, FF]`）。探针 `/tmp/death_probe/death.ram.txt`：
  42074 死、42122 counter 25 转 Dead2。
- 爆炸位移（`refs/m1disasm/SRC/prg7_engine.asm:6395-6670`）：`ExplodePlacementTbl` 24B×3 段
  （Top/Middle/Bottom）+ `ObjPlace7 $875D` 12B `[80,80,81,81,82,82,83,83,84,84,85,85]` 静态位移
  `[F4,F8,F4,00,FC,F8,FC,00,04,F8,04,00]`；`ExplodeYDisplace 07:DF6B`/`ExplodeXDisplace 07:DF7B`；
  flip_flags bit7(Y)/bit6(X) 置位 → `-(v+8)`。`GetSpriteCntrlData 07:DCC3`。
- 现代实现：`crates/game-rules-nes/src/player.rs` 增 `ANIM_SAMUS_EXPLODE=50`、`SAMUS_EXPLODE_FRAME=53`、
  `FRAME_NONE=247`、`explode_draw_counter`、`suppress_invincibility_blink`、`begin_samus_explode_death()`、
  `apply_explode_draw()`（仅 Dead 且 frame==53 时 counter+1，25 → Exploding + anim_delay=40）、
  `tick_death`（Dead：`advance_animation_sequence(1)`+`tick_invulnerability()`；Exploding：
  40 拍后 `death_complete`）；`crates/game-rules-nes/src/sim.rs:1433` 后调 `apply_explode_draw()`；
  `crates/game-render/src/lib.rs PlayerView` 增 `explode_draw_counter`、`hidden`；
  `crates/game-app/src/view.rs` 填 `hidden = action==Exploding`；`scene.rs` 增
  `EXPLODE_INDEX_TABLE=[0,24,48]`、72B `EXPLODE_PLACEMENT_TABLE`、`explode_displacement()`，
  `decode_sprite_stream` 增 `explode_counter: Option<u8>`；`samus_frame_sprites(..., explode_counter)`；
  `project_game` 在 `!player.hidden` 时画 Samus。测试 `samus_explode_place7_uses_counter_displacement_and_rotation`、
  `project_game_hides_samus_while_exploding_stage_has_no_draw`、
  `dead_hit_tick_suppresses_blink_and_even_frames_counting`（见 `player.rs`）、
  `explode_draw_stays_clear_outside_visible_explosion_frame`、
  `death_timeline_explodes_then_requests_game_over_and_resets`（按 NES 语义重写）。
- **death 窗口 42050–42150 仍 0/101 的归因**：由 §3 的 f6150 起 1 拍相位差导致现代状态链提前分歧
  （f6298 hp、f6556 现代 Dead；NES 42074 Dead）。**注意该窗在 42050–42150 时现代状态已是
  Dead→Exploding→Title 之后（f25012 前已死多次，f42050 现代处于 Title 画面），与 NES 死亡动画
  帧无对应像素；因此这只证明「状态链分歧」，对死亡链绘制没有验证力**（死亡链语义目前仅由上述
  单测 + NES 探针 `death_probe/death.ram.txt` 的帧序列验证）。像素对拍需先解决 BUG-093 家族
  （Stage A 保留）。

### 弹体跨名表页与可见性（子弹不绘制 / 虚影 / 竖滚）
- ASM `ApplySpeedToPosition 07:FD8F`：横滚房（`ScrollDir&2≠0`）X 越 0/256 → 回绕 + `inc Temp0B_PositionHi`
  （页翻转）；Y 越 0..240 失败。竖滚房 X 越界失败、Y 越界回绕 mod240 + 页翻转。
  `UpdateBullet_DeleteIfOffScreen 07:D5FC` 读 `Objects.0.onScreen` bit0（0 清槽）；
  `ObjDrawFrame→IsObjectVisible 07:DFDF` 写 onScreen；`FireSamusProjectile*` 建槽置 onScreen=1。
- 现代：`crates/game-rules-nes/src/projectile.rs` 删 `is_on_screen`、增 `pub on_screen: bool`；
  `crates/game-data/src/assets.rs` 增 `pub fn obj_frame_radius_x(frame_id: u8) -> Option<u8>`
  （`OBJ_FRAME_DATA_BASE=34162`=$8572，`OBJ_FRAME_PTR_TABLE=0x99`；40→2、49→8、51→4，≥252 None；
  测试 `obj_frame_radius_x_reads_rom_frame_stream`）；`weapons.rs` 增
  `ProjectileContext{layout,other_layout,active_page,scroll_x,scroll_y,display_page,scroll_direction}` +
  `single_page/layout_for/horizontal` + `update_projectiles_with_context`；`move_projectile(projectile,horizontal)`
  按上述回绕并翻页；`update_straight/wave` 顶部 `if !projectile.on_screen { clear; return }`；
  `update_one` 末尾按 `obj_frame_radius_x`+`is_object_visible` 更新 on_screen；fire/place_bomb 置 true；
  `sim.rs:1185` 改调 `update_projectiles_with_context`；`collision.rs projectile_page` 改用
  `projectile.name_table_page`；测试 `horizontal_room_wraps_bullet_across_left_edge_and_flips_page`、
  `horizontal_room_clears_bullet_when_y_goes_out_of_bounds`、
  `vertical_room_clears_bullet_on_x_escape_and_wraps_y_with_page_flip`、
  `projectile_sprites_skip_exact_frame_none_and_unset_sentinel` 等。
- **跨页投射物绘制 Y−16（verifier B2）**：`ObjDrawFrame` 的显隐/坐标用对象自己的 `hi`；
  `scene.rs projectile_sprites` 之前给 `enemy_screen_y` 传 `hi=0`，跨名表页投射物 Y 少减 16px
  （可见性判断却已用 `projectile.name_table_page`）。已改为传 `projectile.name_table_page`；
  新增测试 `projectile_sprites_cross_page_vertical_room_subtracts_16_from_y`。
- **ScrollDoor 相位（verifier B3）**：ASM `GameEngine 07:C92B` 的 `jsr ScrollDoor`×2 在
  `UpdateWorld 07:CB29`（UpdateAllEnemies/UpdateSamusProjectiles）之前；现代原先在玩家阶段③
  才滚门，敌人/投射物的 `IsObjectVisible`/`draw_scroll` 用了旧滚动。已在 `sim.rs` 阶段①之前调用
  新方法 `apply_scroll_door_before_world()`（同步世界滚动→门挡→滚门两次→写 `self.draw_scroll`→
  写回玩家滚动状态），`ProjectileContext` 的 scroll/display_page 也取 `player.scroll_state()`；
  玩家阶段③不再重复滚门。
- **已知缺口（本次未修，待后续任务）**：`weapons.rs fire()` 的 Y 直接用 `origin.y+offset_y`
  未归一化（NES 建槽后 `ApplySpeedToPosition` 在竖滚房 Y 回绕并翻页、横滚房 Y 越界失败保持
  Samus 坐标）；竖井顶部上射 y<16 时仍与 NES 不完全一致。只做 X 方向越 0/256 翻页。

### TileBlast 2×2 metatile（可破坏砖块）
- ASM `IsBlastTile 07:E9BE`：`lda $04; and #$DE; sta roomRAMPtr` — 可炸瓦按 2×2 metatile（偶列偶行）
  对齐。现代 `crates/game-rules-nes/src/weapons.rs record_blast_metatile` 改为 `column & !1, row & !1`
  写 4 格（`blast_bomb_phase` 5 相位、`record_blast_at` 都调用），测试预期同步（beam (17,21)→4 格等）。
- **缺口（未实现，Stage A 保真未覆盖）**：NES 还有 6 帧破坏动画（`TileBlastAnim` 9C/9D→9E/9F→FF）+
  320 帧重生（`WaitToRespawn` delay $50 每 4 帧减 1）+ 重生碰撞伤害（`Respawned` 半径+4 撞 Samus →
  `KnockSamusBackIfCollided`+`HealthChange=$50`+`SubtractHealth`），现代未实现 → 列 findings gap。

## 3. 剩余差异归因：NES 慢帧伪影 + 载入窗 1 拍相位（BUG-093 家族）

- **NES 慢帧（body lag/慢迭代）**：主循环一次迭代跨 NMI 时 `NMIStatus=1`，`NMI 07:C0D9` 跳过
  `WritePPUCtrl/WriteScroll/...`（OAM DMA 仍用旧 $0200 阴影）→ FCEUX 在 `frameadvance()` 后采到的是
  迭代中段 RAM/冻结画面。`data/contract/lag_frames.json` 的 `slow_iterations` 含
  `{483,len3}`、`{672,len4}`、`{946,len3}`、`{1307,len3}`、`{6147,len3}`，与剩余像素差帧在时间上
  相关：bullets f1308/1309、item f484–486/f673–675、rolling f947–948 全屏/大 bbox 差。**这是假设
  （C 级时间相关性，未逐像素证伪）**：未排除慢帧窗口内其它投影/状态相位差；且状态时间线的 23 个
  瞬态 run 中有 1135、2209、3001–3002、5203–5204、5392、5565 等**不在** `slow_iterations` 内，
  「剩余差全是慢帧伪影」的说法不能成立为已证实结论。item f486 仅 266px（bbox 94..207,25..40），
  不是全屏差。
- **载入窗 1 拍相位（f6150 起）**：现代 `crates/game-rules-nes/src/sim.rs:990-1070` 载入窗 =
  「触发拍 + pre_freeze 纯冻结 + finish（finish_room_load，兑现 deferred_horz_px）+ 末冻拍」；
  `sim.rs:2363 apply_scroll_after_tick` 置 `remaining_ticks = pre_freeze+2`、
  `pre_freeze = load_window_pre_freeze_ticks(area, room, 24576)`（`content.rs:284-288`，
  `LOAD_WINDOW_CYCLE_OFFSET=10700`、`FRAME_CYCLE_BASE=29780`）。这是对 oracle 载入窗长度的**拟合**
  （commit a28488c 自陈），不是 NES 状态机。NES 真实装填（A 级）：
  `CheckUpdateNameTable 07:E54A` 先 `jsr SetupRoom 07:EA2B`，`RoomNumber!=0xFF` 即退；`SetupRoom`：
  0xFE→`jmp DrawRoom` 续画；≥0xF0→`AttribTableWrite`（0xF0..0xF4 分拍写 attr，`RoomFinished` 置 FF）；
  否则删屏外精灵/`ScanForItems`/取 RoomPtr/调色板/`SelectRoomRAM`/`InitTables`/`DrawRoom`；
  `DrawRoom 07:EAAA` 遇 `$FE` 占位符 `sta RoomNumber; lda #1; AddToRoomPtr; rts`（**主动让出一帧**）、
  `$FF`→`EndOfRoom`（置 0xF0）、`$FD`→`EndOfRoomObjects`。→ 冻结位置/长度随房号、方向、速度变化
  （oracle 全片 166 次载入事件：room20 冻 +2、room19 +1、room24 +1/+3、room25 +1/+3、room21 右 +1/+3
  但左向 6147 仅 +1、竖滚 room6 多次无冻结…）。现代四段窗对多数窗暂时对齐，但 room21 左向多 1 冻拍
  （f6150），造成 x/scroll 永久落后 1 拍 → 连锁 f6298 hp、f6308 action、f6556 现代 Dead。
  **该偏差属 BUG-093（`docs/bug-ledger.md:121`「DrawRoom 跨帧停顿的落帧模型未还原，D4 保留」）**，
  Stage A 不修内核窗模型；**是否值得改窗**（例如按方向修正 `pre_freeze`，或实现 0xFE 让出状态机）
  列为待决（需另立任务+verifier），不在本次改动中。
- 竖井（m74031）：`player.rs:1888-1958 check_move_down/check_move_up` 与 ASM
  `CheckMoveVertical 07:E7BD`（`CalculateFirstBGCollisionPoint 07:E90F`/`CalculateNextBGCollisionPoint 07:E98E`/
  `MakeRoomRAMPtr 07:E96A`/`GetNumBlocksToCheck 07:E8CE`）逐条一致（mod8 门、y_wrapped 进位、+16、
  `base_flipped = name_page_flip ^ carry`、逐点页翻转、`vertical_span_cols`）。`scroll.rs:158-278`
  `scroll_up/down/left/right` 对照 `ScrollUp 07:E4F1/ScrollDown 07:E519/ScrollLeft 07:E6A7/ScrollRight 07:E6D2`
  一致（`y==0→239`、`y==239→0` 翻页、方向翻转的 MapPos 修正、阈值）；`scene.rs samus_screen_coords`
  `sy = py`（横滚，ScrollY 恒 0）/ `py - scroll_y`（竖滚）与 `IsObjectVisible 07:DFDF` 的
  `Temp10_ScreenY = Temp0A_PositionY - ScrollY` 一致。→ 未发现独立竖井 bug；TAS 时间线在 f6150 前无
  持续 y 分歧，观测到的「Y 错位/卡地板」与 §3 相位差+慢帧同族，Story/假设。
  > 【2026-12-28 更正】该结论有误：上述对照只核了 `Temp10_ScreenY = Temp0A_PositionY - ScrollY` 的
  > 基础式，漏了**竖滚异名表**（`(name_table_page ^ display_page) & 1 != 0`）且 `position_y < scroll_y`
  > 时再 `-0x10` 的调整。NES `VertScrollCheck 07:DFF6`（`refs/m1disasm/SRC/prg7_engine.asm`）与
  > `ObjDrawFrame 07:DE4A` 对**所有对象含 Samus 槽 0**做：竖滚时 `sy = y - ScrollY`；异名表且
  > `y < ScrollY` 则 `sy -= 0x10`（mod 240 回绕），可见性同式（旧 `crates/game-core/src/present_nes/oam.rs:230-320`、
  > 现 `crates/game-render-nes/src/scene.rs enemy_screen_y` 均如此）。现代 `samus_screen_coords`
  > （`crates/game-render-nes/src/scene.rs:580-604`）原先只算 `py - scroll_y`、无 hi/display_page 参数，
  > 导致竖滚跨名表页时 Samus 精灵**低 16px（卡进地板）**；子弹/敌人/道具用 `enemy_screen_y` 有 -0x10
  > 故位置正确——与用户 m31229「Y 滚动跳跃落地卡进地板、子弹不错位」完全吻合。已修复（`samus_screen_coords`
  > 加 `name_table_page`/`display_page`，`project_game` 传 `player.name_table_page()` 与 `display_page & 1`，
  > 与 `visible_at` 同源；`legacy_scene` 重复实现同步；新增单测与真实竖滚回归测试
  > `vertical_scroll_samus_sprite_uses_cross_nametable_offset`；场景 `place-room-vertical-y-slice`
  > red/green 渲染证据摘要见 plan 2026-12-28 执行记录（`analysis/contract/place-room-vertical-y-slice/` 仅存当前 green 阶段 state compare，以及 shots 目录的 oracle PNG 与 green impl RGB 截图；`analysis/` 不入库、red 旧截图已被覆盖，red 数字需 checkout 5e0a6e97^ 构建旧二进制后重采复现））。
- 移动射击虚影（m73994）：P3 上指跑射表 + 新弹 0xFF 哨兵 + OAM 首占遮罩 + 投影次序修复后，
  bullets 窗 f1296/1302 消失（f1308/1309 为 slow_iterations 伪影；f1310/1316/1320 待证）。无独立遗留项。

## 4. 新增/改动测试与门禁

- 新测试（部分见 §2）：`running_ground_up_fire_uses_phase_table_and_keeps_anim_reset`、
  `running_ground_up_fire_phase_table_matches_cdf6`、`running_ground_fire_without_up_uses_run_fire_animation`、
  `newly_spawned_projectile_is_not_drawn_until_next_tick_animation_update`、
  `lower_oam_sprite_behind_background_still_blocks_later_sprite`、
  `project_game_emits_sprites_in_nes_oam_order_with_enemy_projectiles_after_samus`、
  `enemy_slots_project_in_low_index_order_five_to_zero`、`pickup_flash_and_item_palette_follow_draw_frame_count`、
  `scene_view_reads_draw_frame_count_and_items_from_shadow_snapshot`、
  `drawn_items_persist_through_pickup_wait_timer_freeze`、
  `closed_door_animation_advances_to_door_closed_frame`、`invincibility_blink_hides_samus_on_even_frame_count_only`、
  `samus_frame_none_hides_player_sprite`、`samus_explode_place7_uses_counter_displacement_and_rotation`、
  `project_game_hides_samus_while_exploding_stage_has_no_draw`、
  `dead_hit_tick_suppresses_blink_and_even_frames_hide_without_counting`（`player.rs`）、
  `explode_draw_stays_clear_outside_visible_explosion_frame`、
  `horizontal_room_wraps_bullet_across_left_edge_and_flips_page`、
  `horizontal_room_clears_bullet_when_y_goes_out_of_bounds`、
  `vertical_room_clears_bullet_on_x_escape_and_wraps_y_with_page_flip`、
  `projectile_sprites_skip_exact_frame_none_and_unset_sentinel`、
  `obj_frame_radius_x_reads_rom_frame_stream`、
  `last_invincibility_tick_still_hides_samus_on_even_frame_count`、
  `projectile_sprites_cross_page_vertical_room_subtracts_16_from_y`。
- `cargo test --workspace`：全部通过（B1/B2/B3 修正后 `cargo test -p game-rules-nes -p game-render
  -p game-render-nes --offline` → 560 / 4 / 32 passed；全量 workspace 见门禁）。
  `python3 gates/architecture_boundary.py` PASS（strict 0；legacy `assets.rs` 0x8572 已改十进制
  34162 不再命中）。
- 门禁 `python3 gates/cli.py check` → PASS=26 FAIL=0 SKIP=3 TOLERATED=1；
  `rust_test_count` 基线已按新增回归测试带 reason 上调 2275→2297→2299
  （`data/status/baselines/{baseline.json,baseline_history.jsonl,SHA256SUMS}`；确认无回退：
  `cargo test --workspace` 全绿 2299 passed / 0 failed）；`dependency-direction` 已还原
  `crates/game-app/Cargo.toml` 临时 dev-dep 与 Cargo.lock；`architecture-boundary` PASS
  （strict 0）。提交时须在 commit message 写明 baseline 上调理由与无回退证据。
- 临时物已清：`crates/game-app/examples/{dbg_anim,dbg_items,dbg_state,dbg_death,tl_check}.rs`、
  `crates/game-render-nes/src/present.rs tmp_dump_tiles` 测试已删除。

## 5. 复现

```bash
# 全量测试（仓库根）
cargo test --workspace

# 现代任意窗口采面（示例：death 42050–42150；五窗分别把 name/frames 换成
# repro-bullets/1320、repro-item/700、repro-rolling/1010、repro-damage/2210）
cargo build --release -p game-pc --locked
./target/release/game-pc --headless --tas-sched /tmp/repro_modern/repro_lag.sched \
  --frames 42150 --index-face /tmp/repro_modern --index-case repro-death

# 像素对比（现代 p face f = 状态 f-1；--from/--to 用 face 号；窗口：bullets 1285–1320、
# item 480–700、rolling 940–1010、damage 2175–2210、death 42050–42150）
python3 /tmp/repro_cmp.py --fceux /tmp/repro_base/repro-death.p \
  --modern /tmp/repro_modern/repro-death.p --from 42050 --to 42150 \
  --out /tmp/repro_out/death2

# 状态时间线对比（oracle.jsonl vs ds5.txt）
python3 /tmp/cmp_timeline.py
```

注：`cargo build` 必须 `-p game-pc`（默认成员不含）；`joy N` 的 N 是帧号（1-based），但 sched 行号≠帧号；
`summary.json` 是 list。FCEUX 基线：`/tmp/repro_base/*.p`（repro-bullets/rolling/damage/death/item 及
`-lag` 变体）+ `/tmp/repro_modern/repro{,_lag}.sched`；全片状态 `/tmp/t7_full_o/oracle.jsonl`
（122700 帧，FCEUX 2.2.3）；`data/contract/lag_frames.json`（慢迭代表）。
