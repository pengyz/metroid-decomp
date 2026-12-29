# 全部敌人 AI 覆盖矩阵（M11 / Task 8）

> 2026-12-28 建立。数据来源：`crates/game-data/src/enemy/routing.rs`（每区 16 项 `EnemyAi` 表）+ 一次性机械扫描（`game-data` 房间解析 → 每间房的 `enemies` / `pipe_bug_holes` / `special_spawns` / `tourian_items`（RinkaSpawner）/ `statues`，并映射到 `world_map` 的 `map_x/ map_y`）。编码统一 `& 63`（`room.rs:625` 敌录已归一并保留特殊位；`spawn_map_enemy` 内部 `& 63`；`enemy_ai(area, type)` 同样 mask），扫描表记录归一后的 type 并保留 special 位。Boss 衍生类型（KraidLint/KraidNail/RidleyFireball）无房间记录，由 Boss AI 发射/生成（`enemies/boss.rs`），以现有 Boss 场景/单测覆盖；TourianSpecial 为 `no_move(1)`（`ai.rs:441`，非未实现）。

## 方法

- 机械枚举每区 16 项（不先过滤 Remove/Rts95Cb/NullPointer）。
- 一次性扫描（`crates/game-rules-nes/examples/enemy_scan.rs`，**不入库**）遍历每区 `room_ptrs` 全部房间 → `world_room_number` 找 map 格 → `RoomState::load` → 按类型输出「类型 → 房间（area/room/map/slot）」。
- 按 ASM 分类：real（真实 AI）/ remove（`RemoveEnemy` 消失语义）/ no-op（`TourianSpecial` no_move）/ crash（NULL）/ Rts95Cb（不清理的未用类型）/ boss-child（Boss 发射）。
- 实现文件：`crates/game-rules-nes/src/enemies/ai.rs`（dispatch :372-414）与 `enemies/*.rs`（sidehopper/waver/ripper/skree/crawler/rio/pipe_bug/squeept/swooper/multiviola/dragon/polyp/metroid/rinka/tourian/boss）。

## 覆盖表（每区 16 项）

### area 0（Brinstar，47 房）

| type | EnemyAi | ASM 分类 | 实现 | 候选房间（room / map / 槽位） | 场景 | 状态 |
|---|---|---|---|---|---|---|
| 0 | SidehopperFloor | crash（Kraid 家族崩溃桩，`prg1_brinstar.asm:167-169`） | 同枚举 | 无房 | — | 缺口：区内无该怪（crash 桩） |
| 1 | SidehopperCeiling | 同上 | 同枚举 | 无房 | — | 缺口：区内无该怪（crash 桩） |
| 2 | Waver | real | `ai.rs` waver | 0C / (14,7) / slot3,5（仅 Waver） | `place-room-enemy-waver` | 已建：fail(diverge)，目标槽 shift −1 对齐、残留槽不对齐（known-gap 1/7/8） |
| 3 | RipperI | real | `ai.rs` ripper | 22 / (25,3) / slot2（与 Rio 同房）；1E / (20,3) / slot0 | `place-room-enemy-ripper-i-rio` | 已建：fail(diverge)，目标槽 shift −3 对齐、Rio/残留槽不对齐（known-gap 1/7/8） |
| 4 | Skree | real | `ai.rs` skree | 27 / (5,2) / slot1（与 Rio slot3 同房） | `place-room-enemy-skree` | 已建：fail(diverge)，目标槽不对齐；player.health f1000 起差（known-gap 1/7/8） |
| 5 | Crawler | real | `ai.rs` crawler | 17 / (2,14) / slot4（仅 Crawler） | `place-room-enemy-crawler` | 已建：fail(diverge)，目标槽 slot4 不对齐、slot5 旧房残留不可对齐（known-gap 1/7/8） |
| 6 | Rio | real | `ai.rs` rio | 1D / (26,3) / slot3（仅 Rio） | `place-room-enemy-rio` | 已建：fail(diverge)，目标槽不对齐（known-gap 1/7/8） |
| 7 | PipeBug | real（hole 重生） | `spawn.rs` spawn_pipe_bug_hole | 16 / (8,2) / hole slot0,64（仅 2 洞） | `place-room-enemy-pipebug` | 已建：fail(diverge)，slot0 shift +1 对齐、slot4（同房第二洞）与残留槽不对齐（known-gap 1/7/8） |
| 8 | Kraid | boss（区内无房） | `boss.rs` | 无房（Kraid 在 area 2 room 1D） | — | 缺口：区内无房（真 Boss 在 area2） |
| 9 | KraidLint | boss-child | `boss.rs` | 无房（Kraid AI 发射） | — | 缺口：Boss 衍生（area2 Kraid 场景覆盖） |
| A | KraidNail | boss-child | `boss.rs` | 无房（Kraid AI 发射） | — | 缺口：Boss 衍生 |
| B–F | NullPointer | crash（硬崩） | 无 | 无房 | — | 缺口：不可触发（硬崩） |

### area 1（Norfair，46 房）

| type | EnemyAi | ASM 分类 | 实现 | 候选房间 | 场景 | 状态 |
|---|---|---|---|---|---|---|
| 0 | Swooper00 | real | `ai.rs` swooper | 19 / (27,10) / slot3 | `place-room-enemy-swooper00` | 已建：fail(diverge) f921 scroll_x（pan +5 拍，known-gap 6）；槽 3 出生后 type 0→1（targeting），shift −6 全对齐；known-gap 1/7/8 |
| 1 | Swooper01 | real | `ai.rs` swooper | 无独立房 | `place-room-enemy-swooper00` | **同一 Swooper 的 targeting AI 状态**（`prg2_norfair.asm:154-158`：00=has not seen samus / 01=targetting samus；oracle room 0x19 槽 3 出生后 type 0→1），非独立怪种 |
| 2 | RipperII | real | `ai.rs` ripper_ii | 0C / (14,7) / slot0,3 | `place-room-enemy-ripper-ii` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0 shift −8、槽 3 shift −2 全对齐；known-gap 1/7/8 |
| 3–5 | Remove | remove（区外无房） | `ai.rs` Remove→Ok | 无房 | — | 缺口：无房（Remove 类型） |
| 6 | Crawler | real | `ai.rs` crawler | 17 / (2,14) / slot4,5 | `place-room-enemy-crawler-norfair` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 2 PipeBug(7)/槽 3 Swooper(0) shift −4 对齐；槽 4/5 Crawler(6) 无 shift 对齐（known-gap 7）；known-gap 1/8 |
| 7 | PipeBug | real（hole） | `spawn.rs` | 25 / (16,3) / hole slot48；1A / (16,2) / hole 32,48 | `place-room-enemy-pipebug-norfair` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0 Multiviola(12)、槽 3 PipeBug(7) shift −5 全对齐；known-gap 1/7/8 |
| 8–A | Remove | remove | — | 无房 | — | 缺口：无房 |
| B | Squeept | real | `ai.rs` squeept | 1B / (27,3) / slot4（与 Multiviola 同房）；2A / (29,10) / slot4,5 | `place-room-enemy-squeept` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0/1/3 Multiviola −6/−4/−4 全对齐；槽 4 Squeept 无对齐、激活 oracle 978 / modern 950（差 28 帧，known-gap 7）；known-gap 1/8 |
| C | Multiviola | real | `ai.rs` multiviola | 2C / (3,2) / slot0（仅 Multiviola）；15 / (6,2) / slot3 | `place-room-enemy-multiviola` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0 shift −5 全对齐（446/446）；known-gap 1/7/8 |
| D | Dragon | real | `ai.rs` dragon | 27 / (5,2) / slot5（仅 Dragon） | `place-room-enemy-dragon` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 5 shift −2 仅 151/449 对齐，`enemy.projectile_slots` f1031..1400 差 370 帧（known-gap 7）；known-gap 1/8 |
| E | Polyp | real | `ai.rs` polyp | 1D / (26,3) / slot0（与 Swooper00 slot2 同房）；1C / (21,14) / slot4 | `place-room-enemy-polyp` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0 Polyp(14) shift −6 部分 416/445、槽 2 Swooper(1) shift −4 全对齐；`enemy.projectile_slots` 950..1400 全 451 帧差（known-gap 7）；known-gap 1/8 |
| F | Remove | remove | — | 无房 | — | 缺口：无房 |

### area 2（Kraid，37 房）

| type | EnemyAi | ASM 分类 | 实现 | 候选房间 | 场景 | 状态 |
|---|---|---|---|---|---|---|
| 0 | SidehopperFloor | real | `ai.rs` sidehopper | 15 / (6,2) / slot0（仅） | `place-room-enemy-sidehopper-floor-kraid` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0 无 shift 对齐、窗口内首次激活 oracle 958 / modern 950（全段首次 f898/f892，真差异，known-gap 7） |
| 1 | SidehopperCeiling | real | `ai.rs` sidehopper | 1E / (20,3) / slot1（仅）；16 / (8,2) / slot2（与 PipeBug 洞同房） | `place-room-enemy-sidehopper-ceiling-kraid`、`place-room-enemy-pipebug-kraid` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 1/2 无 shift 对齐（f950 位置 oracle(104,70)/modern(34,97)，真差异） |
| 2 | Rts95Cb | unused（不清理自身） | 无 | 无房 | — | 缺口：无房（未用类型） |
| 3 | RipperI | real | `ai.rs` ripper | 23 / (15,3) / slot0（仅）；05 / (13,7) / slot0,1,5（仅） | `place-room-enemy-ripper-i-kraid` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0 shift −7 仅 363/444 部分对齐（真差异，known-gap 7） |
| 4 | Skree | real | `ai.rs` skree | 0F / (3,7) / slot4（与 PipeBug 洞同房）；17 / (2,14) / slot3（与 SidehopperFloor/slot4 同房） | `place-room-enemy-skree-kraid` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 4 两端口未激活（resting status 1），无 shift 对齐；同房槽 0/5 PipeBug(7) shift −4/−6 全对齐 |
| 5 | Crawler | real | `ai.rs` crawler | 03 / (13,3) / slot3（仅） | `place-room-enemy-crawler-kraid` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 3 shift −6 仅 184/445、−4 仅 59/447（真差异，known-gap 7） |
| 6 | Rts95Cb | unused | 无 | 无房 | — | 缺口：无房 |
| 7 | PipeBug | real（hole） | `spawn.rs` | 16 / (8,2) / hole slot0,16 | `place-room-enemy-pipebug-kraid` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0/1 PipeBug(7) shift −4/−6 全对齐，槽 2 SidehopperCeiling 无对齐；槽 0 窗口内首次激活 oracle 950 / modern 965（全段首次 f859/f855，差 15 帧） |
| 8 | Kraid | boss | `boss.rs` | 1D / (26,3) / slot0（M8 place-room-kraid-slice） | 已建（M8） | 已有场景（行为 fail 归 known-gap 6/7/11，Task 8 处理） |
| 9 | KraidLint | boss-child | `boss.rs` | 无房（Kraid AI 发射，Kraid 房覆盖） | — | Boss 衍生（area2 Kraid 场景） |
| A | KraidNail | boss-child | `boss.rs` | 无房 | — | Boss 衍生 |
| B–F | Rts95Cb | unused | 无 | 无房 | — | 缺口：无房 |

### area 3（Tourian，21 房）

| type | EnemyAi | ASM 分类 | 实现 | 候选房间 | 场景 | 状态 |
|---|---|---|---|---|---|---|
| 0 | Metroid | real | `ai.rs` metroid | 0C / (14,7) / slot5；14 / (9,2) / slot2（与 t1 同房） | `place-room-enemy-metroid-0` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 5/0 无 shift 对齐（f950 槽 5 位置 oracle(153,188)/modern(147,188)，真差异，known-gap 7） |
| 1 | Metroid | real | `ai.rs` metroid | 06 / (13,2) / slot0,2；0A / (15,2) / slot3,5 | `place-room-enemy-metroid-1` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0/1/2 无 shift 对齐（真差异，known-gap 7） |
| 2 | TourianSpecial | no-op（`no_move(1)`，`ai.rs:441`；`stage3-slice3-enemies-projectiles.md:176-177`） | `ai.rs` | 无房 | — | 缺口：无房（no-op 已实现） |
| 3 | Remove | remove | — | 无房 | — | 缺口：无房 |
| 4 | Rinka | real（RinkaSpawner） | `tourian.rs:785`（`sim.rs:1808` 调用） | 11 / (4,7) / rinkaSpawner（仅）；12 / (9,7) | `place-room-enemy-rinka` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；槽 0/1/2 Rinka(4) 无 shift 对齐（真差异，known-gap 7） |
| 5–F | Remove | remove | — | 无房 | — | 缺口：无房 |

### area 4（Ridley，42 房）

| type | EnemyAi | ASM 分类 | 实现 | 候选房间 | 场景 | 状态 |
|---|---|---|---|---|---|---|
| 0 | Swooper00 | real | `ai.rs` swooper | 11 / (4,7) / slot3,4（仅） | `place-room-enemy-swooper-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot4 shift −6（445/445）全对齐、slot3 −4 仅 442/447（激活 oracle 959 / modern 955） |
| 1 | Swooper01 | real | `ai.rs` swooper | 无独立房 | — | 同 area1：Swooper 的 targeting AI 状态（非独立怪种） |
| 2 | SidehopperFloor | real | `ai.rs` sidehopper | 0C / (14,7) / slot3,4（仅） | `place-room-enemy-sidehopper-floor-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot3/4 无 shift 对齐（f950 位置 oracle(54,106)/(110,106) vs modern(74,71)/(96,50)，真差异，known-gap 7） |
| 3 | SidehopperCeiling | real | `ai.rs` sidehopper | 27 / (5,2) / slot1（与 PipeBug 洞同房）；1E 无 | `place-room-enemy-sidehopper-ceiling-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot1 无 shift 对齐（f950 位置 oracle(174,60) vs modern(96,109)，真差异）；slot0 PipeBug 洞 type 7/255 残留（未激活） |
| 4,5 | Remove | remove | — | 无房 | — | 缺口：无房 |
| 6 | Crawler | real | `ai.rs` crawler | 09 / (9,11) / slot3,4（仅） | `place-room-enemy-crawler-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot3 shift −5 仅 188/446、slot4 无对齐（真差异，known-gap 7） |
| 7 | PipeBug | real（hole） | `spawn.rs` | 1B / (27,3) / hole slot32,48（仅 2 洞） | `place-room-enemy-pipebug-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot2/3 PipeBug(7) shift −4（447/447）、−6（445/445）全对齐 |
| 8 | Remove | remove | — | 无房 | — | 缺口：无房 |
| 9 | Ridley | boss | `boss.rs` | 12 / (9,7) / slot0（与？同房：仅 t9） | `place-room-enemy-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot0 无 shift 对齐（窗口内首次激活 oracle 950 / modern 980，全段首次 O903/M896，差 30 帧）；槽1-4 分段/间歇非零（首次激活 O957–1007/M954–1001；modern 激活后基本持续至 f1400，oracle 分段）、槽5 RidleyFireball(10) 无对齐 |
| A | RidleyFireball | boss-child（`PROJECTILE_TYPE` 含 type 10，`boss.rs:20/:247-289`） | `boss.rs` | 无房（Ridley 房触发） | Ridley 场景覆盖 | Boss 衍生 |
| B | Remove | remove | — | 无房 | — | 缺口：无房 |
| C | Multiviola | real | `ai.rs` multiviola | 1C / (21,14) / slot0,1,2,3（仅） | `place-room-enemy-multiviola-ridley` | 已建：fail(diverge) f921 scroll_x（known-gap 6）；slot0/2 shift −6（445/445）、slot1/3 −4（447/447）全对齐 |
| D | Remove | remove | — | 无房 | — | 缺口：无房 |
| E | Polyp | real | `ai.rs` polyp | **无房** | — | 缺口：无房 |
| F | Remove | remove | — | 无房 | — | 缺口：无房 |

## 批次 A 对拍结果（2026-12-28）

六场景已建：`cases/place-room-enemy-{waver,ripper-i-rio,skree,crawler,rio,pipebug}.txt` +
`data/contract/scenarios.json`（provisions 放置 f800、pan 结束 f930–f931（按房间）；`frame_compare` 950..1400；
`shot_range` 900..1400；`observe_fields` 21 个基础字段，pipebug 22（+enemy.pipe_bug_holes）、skree 23（+enemy.skree_projectiles/enemy.mellows））。双端 `run.py run` 均 `fail (diverge)`，
首分歧 checkpoint f921 `enemy.slots`（skree 另有 `player.health` f1000 起与 `player_damaged` 事件 diverge）；`player_shot`
因无射击输入两侧都未触发（not_covered）。

逐槽最佳 shift（`o[f]` vs `m[f+shift]`，950..1400，0=完全对齐）：

| 场景（房间） | 目标槽（类型） | 最佳 shift | 残留/同房槽（类型） |
|---|---|---|---|
| waver（0C） | slot3/5 Waver(2) | −1（0 差） | slot4 旧房 Crawler(5) 不可对齐 |
| ripper-i-rio（22） | slot2 RipperI(3) | −3（0 差） | slot4 Rio(6)、slot5 不可对齐 |
| pipebug（16） | slot0 PipeBug(7) | +1（0 差） | slot4 PipeBug(7)（同房第二洞）不可对齐、slot5 旧房残留不可对齐 |
| skree（27） | slot1 Skree(4)、slot3 Rio(6) | 无（−8..8） | slot4/5 不可对齐 |
| crawler（17） | slot4 Crawler(5) | 无 | slot5 旧房 Crawler(5) 不可对齐 |
| rio（1D） | slot3 Rio(6) | 无 | slot4/5 不可对齐 |

- 空槽 `behavior` bit6 双端逐帧互反（rio 场景 f900 oracle 64 / modern 0，f901 相反）：
  `enemies/mod.rs:245` `half_rate_skip = ((slot_id ^ FrameCount) & 1) != 0` 推得 modern
  `enemy_frame_count` 在本场景与 NES 奇偶相反（与 known-gap 1/8 合并后的时钟相位差，pan/载入窗后）；该位控制
  resting 延迟递减（`common.rs:712`）与动画/移动跳拍 → 逐槽 ±1 拍相位。
- status→2 激活帧（oracle/modern）：waver slot3/5 895/894；ripper slot2 855/850；
  skree slot1 879/878、slot3 897/898；crawler slot4 842/841（slot5 残留 805/806）；rio slot3 858/859；
  pipebug slot0 886/887。
- 判读：Waver slot3/5、RipperI slot2、PipeBug slot0 仅差相位；PipeBug slot4（同房第二洞）、Skree/Crawler/Rio 与旧房残留槽差异还含激活拍/
  初始化字段（同 known-gap 7）。按红线不改载入窗机与 FrameCount 时钟 → 六场景如实保留
  `fail (diverge)`，不设 shift、不放宽阈值。见 `placement-provision-known-gaps.md` 已知差 1/7/8。


## 批次 B 对拍结果（2026-12-28）

八场景已建：`cases/place-room-enemy-{swooper00,ripper-ii,crawler-norfair,pipebug-norfair,squeept,multiviola,dragon,polyp}.txt` +
`data/contract/scenarios.json`（provisions 均含 `area=1` + 放置组，f800；`frame_compare` 950..1400；`shot_range` 900..1400；
`observe_fields` 21 个基础字段（pipebug-norfair 22，+`enemy.pipe_bug_holes`）；checkpoints 800/921/1000/1161/1250/1400）。双端 `run.py run` **全部 fail(diverge)**，
首分歧均为 checkpoint f921 `world.scroll_x`：oracle 228/226，modern 236/238（差 8–10 px ≈ 5 帧）。原因：oracle 的
`area` provision 写 `$0024=BankTable[area]`（`tools/contract/oracle_driver.py:163-190`）→ 下一 MainLoop
`CheckBankSwitch`→`InitBankN` GFX 重载停顿；modern `place_room` 只设 area 不建模该停顿 → pan 在 oracle 晚 5 帧启动（结束：modern f930/f931、oracle f935/f936，即晚 4–5 帧）。
证据（swooper00 scroll_x）：oracle 800=2、801..806=2、807=3、808=4、809=4、810=6；modern 802=3、803=4、804=4、805=6；
八个 area1 房同一形态（已登记 known-gap 6）。pan 完成后 950..1400 的 `world.*`/`player.*`/`item.*` 全一致（dragon/polyp
的 `enemy.projectile_slots` 除外）。

逐槽最佳 shift（`o[f]` vs `m[f+shift]`，950..1400，0=完全对齐）：

| 场景（房间） | 目标槽（类型） | 最佳 shift | 残留/同房槽 |
|---|---|---|---|
| swooper00（19） | slot3 Swooper（type 出生后 0→1） | −6（445/445） | —（空槽仅 f805–f808 载入窗短暂差） |
| ripper-ii（0C） | slot0 RipperII(2)、slot3 RipperII(2) | −8（443/443）、−2（449/449） | — |
| crawler-norfair（17） | slot2 PipeBug(7)、slot3 Swooper(0) | −4（447/447，两槽） | slot4/5 Crawler(6) 无 shift（−8..8）对齐 |
| pipebug-norfair（25） | slot0 Multiviola(12)、slot3 PipeBug(7) | −5（446/446，两槽） | 空槽 1/2/4/5 bit6 差（shift −1 对齐） |
| squeept（1B） | slot0/1/3 Multiviola(12) | −6 / −4 / −4 全对齐 | slot4 Squeept(11) 无对齐；窗口内首次激活 oracle 978 / modern 950（全段首次 f896/f890） |
| multiviola（2C） | slot0 Multiviola(12) | −5（446/446） | 空槽 1–5 bit6 差（shift −1 对齐） |
| dragon（27） | slot5 Dragon(13) | −2 仅 151/449 | `enemy.projectile_slots` f1031..1400 差 370 帧 |
| polyp（1D） | slot0 Polyp(14)；slot2 Swooper(1) | −6 仅 416/445；−4 全对齐（447/447） | `enemy.projectile_slots` 950..1400 全 451 帧差 |

- Swooper 00/01 语义：area1 room 0x19 尾流 `[fd, 31, 80, 17, ff]`（槽 3、info 0x80→special 0x80+type 0、y=24、x=124）；
  oracle raw `$6AF4` 槽 3 的 type 在出生后变为 1。`refs/m1disasm/SRC/prg2_norfair.asm:154-158` 注释
  00=SwooperAIRoutine00（has not seen samus）、01=SwooperAIRoutine01（targetting samus）⇒ 同一 Swooper 的 AI 状态，
  非独立怪种；`GetEnemyType 07:EB28` 的 `and #$3F` 取 type。
- 判读：整数 shift 对齐者=相位差（known-gap 1/7/8 族）；Crawler slot4/5、Squeept slot4、Dragon/Polyp 的 projectile
  为真差异（known-gap 7 域）。pan 启动晚 5 帧（结束晚 4–5 帧）来自 `area` 夹具的 BankInit GFX 帧耗（known-gap 6）。按红线不改载入窗机/FrameCount 时钟 →
  八场景如实保留 `fail (diverge)`，不设 shift、不放宽阈值。

## 批次 C 对拍结果（2026-12-28）

九场景已建（`cases/place-room-enemy-*.txt` + `data/contract/scenarios.json`，provisions 含 `area=2/3` + 放置组 f800，
`frame_compare` 950..1400、`shot_range` 900..1400、`observe_fields` 21（pipebug-kraid +`enemy.pipe_bug_holes`、
skree-kraid +`enemy.skree_projectiles`/`enemy.mellows`）、checkpoints 800/921/1000/1161/1250/1400）：

| 场景（区/房间） | 槽（类型） | 最佳 shift | 备注 |
|---|---|---|---|
| sidehopper-floor-kraid（a2/15） | slot0 SidehopperFloor(0) | 无对齐 | 窗口内首次激活 oracle 958 / modern 950（全段 f898/f892） |
| sidehopper-ceiling-kraid（a2/1E） | slot1 SidehopperCeiling(1) | 无对齐 | f950 位置 oracle(104,70)/modern(34,97) |
| ripper-i-kraid（a2/23） | slot0 RipperI(3) | −7 仅 363/444 | 非完整相位 |
| skree-kraid（a2/0F） | slot4 Skree(4)；slot0/5 PipeBug(7) | slot4 无；−4(447/447)、−6(445/445) | Skree 两端口未激活（resting status 1） |
| crawler-kraid（a2/03） | slot3 Crawler(5) | −6 仅 184/445、−4 仅 59/447 | 真差异 |
| pipebug-kraid（a2/16） | slot0/1 PipeBug(7)；slot2 SidehopperCeiling(1) | −4(447/447)、−6(445/445)；slot2 无 | 槽 0 窗口内首次激活 oracle 950 / modern 965（全段 f859/f855） |
| metroid-0（a3/0C） | slot5 Metroid(0)、slot0 Metroid(1) | 两者均无 | f950 槽 5 位置 oracle(153,188)/modern(147,188) |
| metroid-1（a3/06） | slot0/1/2 Metroid(1/0/1) | 三者均无 | 真差异 |
| rinka（a3/11） | slot0/1/2 Rinka(4) | 三者均无 | 真差异 |

- 九场景均 `fail(diverge)`，首分歧均 checkpoint f921 `world.scroll_x`（oracle 224–228 / modern 236–238）：
  跨区 `area` 夹具 BankInit GFX 帧耗（known-gap 6，oracle pan 晚启动）。
- 950..1400 非槽字段（`world.*`/`player.*`/`item.*`）九场景全一致。
- 判读：PipeBug 槽（洞生成）与同房 PipeBug 槽为整数 shift 全对齐（相位）；Sidehopper/RipperI 部分/Crawler 部分/
  Metroid/Rinka/Skree(未激活) 为真差异（known-gap 7 域，Task 8 待收敛）；skree-kraid 的 Skree 在 950..1400 内
  两侧均为 resting（未激活），未覆盖其攻击行为（需更长窗或不同放置）。
- 空槽 `behavior` bit6 奇偶差（shift ±1 对齐，450/450，1 帧边界无对应）：ripper-i-kraid 槽 1–5、sidehopper-ceiling-kraid 槽 0/2/3/4/5、
  metroid-0 槽 1–4（known-gap 1/8 时钟相位族）。
- 本批不设 shift、不放宽阈值；场景 notes 记录对拍结果。

## 批次 D 对拍结果（2026-12-28）

七场景已建（`cases/place-room-enemy-{swooper,sidehopper-floor,sidehopper-ceiling,crawler,pipebug,multiviola}-ridley.txt` + `cases/place-room-enemy-ridley.txt`
+ `data/contract/scenarios.json`，provisions 含 `area=4` + 放置组 f800，`frame_compare` 950..1400、`shot_range` 900..1400、
`observe_fields` 21（pipebug-ridley +`enemy.pipe_bug_holes`）、checkpoints 800/921/1000/1161/1250/1400）：

| 场景（房间） | 目标槽（类型） | 最佳 shift | 备注 |
|---|---|---|---|
| swooper-ridley（11） | slot3(0)、slot4(0) | −4 仅 442/447；−6（445/445） | 激活 O/M 959/955、950/950 |
| sidehopper-floor-ridley（0C） | slot3/4(2) | 无对齐 | f950 O(54,106)/(110,106) vs M(74,71)/(96,50) |
| sidehopper-ceiling-ridley（27） | slot1(3)、slot0 PipeBug(7/255) | 无对齐 | f950 O(174,60) vs M(96,109)；slot0 type 7/255 残留未激活 |
| crawler-ridley（09） | slot3(6)、slot4(6) | −5 仅 188/446；无 | 真差异 |
| pipebug-ridley（1B） | slot2/3(7) | −4（447/447）、−6（445/445） | 全对齐 |
| ridley（12） | slot0 Ridley(9)、槽1-4 分段/间歇非零、slot5(10) | 无 | 槽0 窗口内首次激活 O 950/M 980（全段首次 O903/M896，差 30 帧）；槽1-4 首次激活 O 957–1007/M 954–1001（modern 激活后基本持续至 f1400，oracle 分段）；slot5 RidleyFireball 无对齐 |
| multiviola-ridley（1C） | slot0-3(12) | −6/−4 全对齐 | 445/445、447/447 |

- 七场景均 `fail(diverge)`，首分歧均 f921 `world.scroll_x`（oracle 226–228 / modern 236–238；跨区 `area` 夹具
  BankInit GFX 帧耗，known-gap 6）；950..1400 非槽字段全一致。
- 判读：Swooper slot4 / PipeBug 槽 / Multiviola 槽为整数 shift 全对齐（相位）；Sidehopper / Crawler / Ridley /
  Swooper slot3（部分）/ RidleyFireball 为真差异或混合（known-gap 7 域，Task 8 待收敛）。
- 空槽 `behavior` bit6 奇偶差（shift ±1 对齐，450/450，1 帧边界无对应）：crawler-ridley 槽 0/1/2/5（known-gap 1/8 时钟相位族）。
- 本批不设 shift、不放宽阈值。

## 缺口清单（无房间）

- area 0：t0/t1（Kraid 家族 crash 桩）、t8–tA（真 Boss 家族在 area 2）、tB–tF（NullPointer 硬崩）。
- area 1：t1 Swooper01（同一 Swooper 的 targeting AI 状态，见批次 B）、t3/t4/t5/t8/t9/tA/tF Remove。
- area 2：t2/t6/tB–tF（Rts95Cb 未用类型）、t9/tA（Boss 发射派生，Kraid 房场景覆盖）。
- area 3：t2 TourianSpecial（no-op 已实现）、t3/t5–tF Remove。
- area 4：**t1 Swooper01（同 area 1：同一 Swooper 的 targeting AI 状态，非独立怪种）、tE Polyp（预计覆盖表回填时留意是否为真缺口）**、t4/t5/t8/tB/tD/tF Remove、tA RidleyFireball（Boss 衍生，Ridley 场景覆盖）。

## 当前差异状态（2026-12-28）

- M2 `place-room-21-enemy-slice`（`analysis/contract/place-room-21-enemy-slice/`）当前 impl 对照差异（800..1250 全槽 32 字段）：slot4 Crawler 激活差 2 拍（oracle f804 active / impl f806 active），连带 `status` 2 帧、`behavior` 354 帧（bit6 parity）、`x` 17 帧（f804 189 vs 188…）、`anim_frame/anim_index` 62 帧（f804 88/0）、`jump_displacement` 431 帧等；slot5 Crawler 同因；slot2 Rio `anim_delay` 415 帧（f833 8 vs 0）/`anim_index` 51/`behavior` 4；slot1/3 PipeBugHole `type` 7 vs 255、`delay` 8 vs 1 残留（各 51/358 帧）。
- 推断主因：`UpdateEnemy_UpdateEnData05Bit6 07:F3AA`（bit6 = (slot_id ^ FrameCount) & 1）使 FrameCount 相位差（pan 1 帧，known-gap 1）放大为 2 帧激活差；`InitEnRestingAnimIndex 07:F682` / `InitEnActiveAnimIndex 07:F699` / `try_becoming_active` 逻辑与 sim 对照一致。待批次场景按 §4.2 裁定修或登记。

## 批次计划

1. 批次 A（Brinstar 6 真实 AI）：room 0C Waver、22 RipperI(+Rio)、27 Skree、17 Crawler、1D Rio、16 PipeBug。
2. 批次 B（Norfair）：19 Swooper00、0C RipperII、17 Crawler、25 PipeBug、1B Squeept、2C Multiviola、27 Dragon、1D Polyp。
3. 批次 C（Kraid 6 + Tourian 3）：15 SidehopperFloor、1E SidehopperCeiling、23 RipperI、0F Skree、03 Crawler、16 PipeBug、1D Kraid（M8）；Tourian：06/0C Metroid、11 RinkaSpawner。
4. 批次 D（Ridley 7）：11 Swooper00、0C SidehopperFloor、27 SidehopperCeiling、09 Crawler、1B PipeBug、12 Ridley、1C Multiviola。
5. 每批：case + `data/contract/scenarios.json` + `run.py run`（oracle/impl/compare）+ `render_compare.py` 截图人看 + 独立 verifier + commit。
（早期计划把 Tourian 单列批次 E、Ridley 单列批次 E；实际合并为 C/D 两批。历史批次 A/B/C/D 已建。）

## 复现命令

```
METROID_PACK=$PWD/assets/metroid.pack python3 tools/contract/run.py check
METROID_PACK=$PWD/assets/metroid.pack python3 tools/contract/run.py run <sid> --kernel modern --build dev --bin target/release/game-contract --runs 1 --contract-shots $PWD/analysis/contract/<sid>/shots
python3 tools/contract/render_compare.py analysis/contract/<sid>/shots <sid> --from-frame <a> --to-frame <b> --out analysis/contract/<sid>/render.json --images analysis/contract/<sid>/render-cmp
```
