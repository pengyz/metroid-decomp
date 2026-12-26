# 分段验证覆盖矩阵（placement coverage matrix）

> 状态：2026-12-27（Task 3 落盘：M1 已证、M2 已证但含 enemy known-gap）。
> 计划：`docs/superpowers/plans/2026-12-26-placement-coverage-matrix.md`
> 目标：每项机制至少一条场景，由同一输入脚本驱动 FCEUX（oracle）与 modern
> `game-contract`；行为按 `frame_compare` 逐帧对拍、渲染按 `shot_range` +
> `tools/contract/render_compare.py` 逐帧对拍并出对照图供人看；已知差必须登记
> `docs/findings/placement-provision-known-gaps.md`（不默认放宽、不用 `shift` 掩盖
> 非统一拍相位差）。本文件是**覆盖矩阵**，不是「已全覆盖」声明（绿≠完整，D7）。

## 列说明

- **行为帧对拍**：`tools/contract/run.py compare` 的 `frame_compare` 窗口逐字段结果；
  逐字段/逐事件口径以场景 `observe_fields`/`observe_events` 为准。
- **渲染逐帧**：`tools/contract/render_compare.py` 的 `shot_range` 结果（FCEUX 256x224
  PNG vs modern 256x240 `.rgb` 裁 top 8 行、54 色调色板映射）；对照图 `--images`
  输出在 `analysis/contract/<场景>/shots/` 下（不入库，可再生）。
- **已知差**：`docs/findings/placement-provision-known-gaps.md` 条目号；`—` 表示无已登记差。
- **证据**：可复现命令/commit；与场景相关的提交 hash。

## 覆盖矩阵（M1–M15 + P1/P2）

| ID | 机制 | 场景 | 行为帧对拍 | 渲染逐帧 | 已知差 | 证据 |
|---|---|---|---|---|---|---|
| M1 | 技术放置 / 房间装载（room/map/player/direction，可选 area；夹具 pan + modern `place_room`） | `place-room-21-slice`、`place-room-43-slice`、`place-room-area1-slice` | 17 字段 `frame_compare` 960..1080 三场景 **match**（impl5 vs oracle3）；事件 game_mode_changed/player_jumped/player_shot match | 21-slice：121/121 帧有差（190/12083 px ≈1.6%，敌人 1-2px 与 HUD 能量数字 1 拍相位）；43-slice：120/121 一致（仅 f1072 16px bbox[146,16,149,20]）；21 对照图 `analysis/contract/render-crop21-960` | 已知差 1/3/4/5/6（3 的页对齐、PipeBugHole 半径、雕像实心瓦已修；6 为 area1 BankInit 4-5 拍） | `80fa9644`/`1ee2c446`（Task 2 area）；`b9125fa7`（页对齐+PipeBugHole 半径+雕像瓦）；`d36bcb06`（baseline 2339→2342） |
| M2 | 敌人击杀 / 接触伤害（放置后同页敌人可被 regular beam 击杀、可接触受伤） | `place-room-21-enemy-slice` | 窗口 950..1000：**fail(diverge)**——仅 `enemy.slots` 全帧差（known-gap 7，Task 8 范围）；checkpoints 800/921/950/1000/1161/1239 中玩家字段与事件一致（f921 因 pan 相位先报 `world.scroll_x` 237 vs 235；f921 Crawler 槽5 移除、f950 PipeBug 槽1 移除、f1161/f1239 `player_damaged` health 544/320） | 900..1000 共 101 帧：50 帧一致、51 帧有差（900..931 全屏差 9k-11k px = pan 1 拍相位；932..1000 仅 19 帧差：HUD 能量数字 109px、PipeBug 16px、f951/f952 洞/重生 76/39px）；对照图 `analysis/contract/place-room-21-enemy-slice/render-cmp` | 已知差 7 + 已知差 1/5（pan 与 1 拍相位） | 见 Task 3 提交 |
| M3 | 能力（gear：Bombs/High Jump/Long Beam/Screw/Morph/Varia/Wave/Ice） | 待做（Task 4） | — | — | — | — |
| M4 | 导弹（missiles/max_missiles/missile_mode 发射/消耗/命中） | 待做（Task 4） | — | — | — | — |
| M5 | 能力/导弹/能量罐拾取（item.power_up_slots/history、item_collected） | 待做（Task 4） | — | — | — | — |
| M6 | 过门（door_entry_status/door_scroll_status、换房） | 待做（Task 5） | — | — | — | — |
| M7 | 电梯/换区（真实电梯房；停梯过门） | 仅 `place-room-area1-slice`（技术跨区放置，非电梯房）；真实电梯房待 Task 5 | — | — | 已知差 6 | `80fa9644`/`2725781a` |
| M8 | Kraid Boss | 待做（Task 6） | — | — | — | — |
| M9 | 标题 / 密码 / Game Over 屏渲染 | 待做（Task 6；既有行为对拍 s5-title-flow/s5-password-flow/s5-gameover-password） | — | — | — | — |
| M10 | 结局（MOTHER BRAIN 及后续） | 待做（Task 7） | — | — | — | — |
| M11 | 全敌人 AI（m15175） | 未收敛：`s3-enemy-*` 场景 checkpoints 的 `enemy.slots` 已 diverge；`probe-r21-enemy`（25 字段）统计见已知差 7 | — | — | 已知差 7 | — |
| M12 | 连续 y 轴跳跃（m15175/m08623） | 待做（Task 9） | — | — | — | — |
| M13 | 换房门行为（m15199） | 待做（Task 10） | — | — | — | — |
| M14 | 红蓝门 / 雕像 / 最终路径（m15199） | 待做（Task 11；雕像瓦与投影已修，见 M1） | — | — | — | — |
| M15 | 岩浆 / 地形伤害 / 重力服 / 高跳（m15216） | 待做（Task 12；玩家侧岩浆未移植） | — | — | — | — |
| P1 | 21-slice 渲染 1 拍相位（121/121 帧有差） | `place-room-21-slice` | 行为 17 字段 match | 121/121 帧差（190/12083 px ≈1.6%） | 已知差 5 | `b9125fa7` |
| P2 | 敌人动画/出生相位差（Crawler/Rio/PipeBug 等） | `probe-r21-enemy`、`s3-enemy-*` | enemy.slots 全帧差（非统一 1 拍） | — | 已知差 7 | — |

## M1 详情（已有证据，2026-12-27）

- 场景：`place-room-21-slice`（room21 map 16,11 player 64,176 dir2）、
  `place-room-43-slice`（room43 map 4,2 player 92,33 dir2；Kraid/Ridley 雕像房）、
  `place-room-area1-slice`（area1 Norfair，room21；map 取 area1 实际格）。
- 行为：`python3 tools/contract/run.py compare --scenario <sid> --oracle
  analysis/contract/<sid>/oracle3/oracle.jsonl --impl analysis/contract/<sid>/impl5
  --report ...` → 三场景 **match**（17 字段，960..1080）。
- 渲染：`python3 tools/contract/render_compare.py analysis/contract/<sid>/shots5
  <sid> --from-frame 960 --to-frame 1080`（shots5 目录同时含 FCEUX `<sid>-f<n>.png` 与
  modern `<sid>-f<n>.rgb`）→ 21-slice 121/121 有差（1 拍相位/HUD 能量数字，对照图
  `analysis/contract/render-crop21-960`）；43-slice 120/121 一致（f1072 16px）。
- 已修行为差（提交 `b9125fa7`/`d36bcb06`）：
  - **页对齐**：FCEUX 放置组写 `$030C=1`（`(PPUCTRL_ZP^ScrollDir)&1`=目标房页），
    modern `place_room` 保留 `display_page` 并把玩家页对齐目标页（此前写 0 导致玩家
    与敌人分处两页：Samus 不绘制、子弹/接触不命中）。
  - **PipeBugHole 半径**：生敌重叠判定 y 半径改用 `player.collision_half_height()`
    （15 站立 / 8 滚球），不再写死 12。
  - **雕像实心瓦**：`statues.rs` 写 decline/raised 2x3 实心瓦（原版
    `UpdateStatueBGTiles 07:DAB0` → `DrawTileBlast`，Brinstar 串 9 = tile 78），
    修复 43-slice f963 后 FCEUX 被雕像瓦挡而 modern 可走的分歧。
- 已知差：1（pan 后 1 拍相位）、2（pan 结束 `DoorEntryStatus=5` 残留）、3（页对齐
  口径，已更正）、4（direction/跨区语义）、5（渲染 1 拍相位）、6（跨区 BankInit
  4-5 拍）。详情见 `placement-provision-known-gaps.md`。

## M2 详情（Task 3，2026-12-27）

- 场景 `place-room-21-enemy-slice`：`cases/place-room-21-enemy-slice.txt`，frames
  1250；provisions frame800 `room=21, map_x=16, map_y=11, player_x=200,
  player_y=145, direction=2`；输入 `press 310 start`、`press 350 start`、`press 850
  left`（面向左）、`hold 860-1120 b`（连射 30 发）；checkpoints 800/921/950/1000/
  1161/1239；observe_fields 21 项（17 基础 + `enemy.slots`/`enemy.explosions`/
  `enemy.projectile_slots`/`item.power_up_slots`）；observe_events
  `game_mode_changed`/`player_damaged`/`player_shot`；`frame_compare` 950..1000；
  `shot_range` 900..1000。
- FCEUX oracle 时间线（`analysis/contract/place-room-21-enemy-slice/oracle/oracle.jsonl`）：
  - f352 `player_damaged` health 0（放置前 pre-start artifact，双端一致）。
  - **击杀 1（Crawler 槽5，page1，(168,137)，hp2）**：regular beam 命中 f912、
    f920（is_hit=48）→ f921 status 0/type 0/hp0（移除）。
  - **击杀 2（PipeBug 槽1，page1，横穿 y=130，hp1）**：f949 命中（is_hit=32）→
    f950 status 0/type 255/hp0 → f951 从洞 (80,200) 重生（status 1）。
  - **接触伤害**：f1161 `player_damaged` health 544；f1239 `player_damaged` health
    320。
  - 无 `enemy_killed` 事件：regular-beam 击杀走 `EnemyCompleteDeath@SkipChunkyExplosion`
    （status 2→5 或直接移除），`detect_enemy_killed` 只认 status 3（Explode），
    属既有引擎/观察者语义（同 `s3-enemy-activate-kill` notes）。
- 双端对拍（`analysis/contract/place-room-21-enemy-slice/impl.jsonl` vs oracle）：
  - 窗口 950..1000：`frame_compare` **fail(diverge)**，唯一差异字段 `enemy.slots`
    （51/51 帧）；玩家字段与事件全一致。
  - 全范围 800..1250 差异字段：`enemy.slots`（f804 起全帧，447 帧）、
    `enemy.explosions`（f921..949，29 帧）、`world.scroll_x`（f805..931 pan 1 拍
    相位 + f1162 单帧）、`world.door_entry_status`/`world.scroll_direction`（f931
    1 帧）。其余字段（player.health/position/action/facing/projectile_0..2、
    world.area/map/scroll_y、item.power_up_slots、enemy.projectile_slots）与事件
    （game_mode_changed 1、player_damaged 3、player_shot 30）**全部一致**。
  - 结论：不是统一 1 拍相位（逐帧字段差 3925 个，见已知差 7），**不**用 `shift: 1`
    掩盖；登记 known-gap 7，矩阵内保留 fail(diverge) 事实。M2 的「玩家/事件对拍
    一致 + 敌人槽位语义（命中/击杀/重生/接触）在两端同帧发生」已证；敌人槽位
    动画/行为字段收敛归 Task 8（M11 全敌人 AI）。
- 渲染（`analysis/contract/place-room-21-enemy-slice/render.json`）：
  `python3 tools/contract/render_compare.py analysis/contract/place-room-21-enemy-slice/shots
  place-room-21-enemy-slice --from-frame 900 --to-frame 1000 --out
  analysis/contract/place-room-21-enemy-slice/render.json --images
  analysis/contract/place-room-21-enemy-slice/render-cmp` → 101 帧比较，逐像素一致
  50 帧、有差 51 帧、缺失 0 帧。差异构成：f900..931 全屏大差（9212–11071 px，
  pan 1 拍相位，与已知差 1 同源）；f932..1000 仅 19 帧有差（HUD 能量数字 109 px
  bbox[48,21,71,35]、PipeBug 16 px bbox[141,128,144,132]、f951 76 px
  bbox[68,184,91,190]、f952 39 px bbox[90,127,153,199]，为敌人/1 拍相位）。
  对照图 `analysis/contract/place-room-21-enemy-slice/render-cmp/diff-f*.png` 与
  `cmp-f*.png`（analysis 不入库，可再生）。
- 证据命令：`python3 tools/contract/run.py run place-room-21-enemy-slice --kernel
  modern --build dev --runs 1 --contract-shots
  analysis/contract/place-room-21-enemy-slice/shots`。

## 待做队列（与计划 Task 4–12 对应）

- Task 4：M3/M4/M5（能力/导弹/拾取场景，provisions gear/missiles/max_missiles/
  missile_mode/health）。
- Task 5：M6/M7（过门/电梯，真实电梯房）。
- Task 6：M8/M9（Kraid Boss、标题/密码/Game Over 渲染）。
- Task 7：M10 结局。
- Task 8：M11 全敌人 AI（含本文件 known-gap 7 的收敛；用户 m15175）。
- Task 9：M12 连续 y 轴跳跃 bug（用户 m15175/m08623）。
- Task 10：M13 换房门行为（用户 m15199）。
- Task 11：M14 红蓝门/雕像/最终路径（用户 m15199）。
- Task 12：M15 岩浆/地形伤害/重力服/高跳（用户 m15216）。
