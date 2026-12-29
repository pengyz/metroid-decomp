# 分段验证覆盖矩阵（placement coverage matrix）

> 状态：2026-12-28（Task 9 落盘：M12 vjump 场景 1000..1200 match，并修复 i-frame 击退撞墙取消起跳 quirk（BUG-116）；Task 12 落盘：M15 岩浆/Varia/高跳场景已建——高跳 pass(match)、岩浆与 Varia 行为 fail 归因 known-gap 1/6（pan 1 帧相位）与 known-gap 12（岩浆伤害相位 3 帧）；Task 6 落盘：M8 Kraid 场景 fail 归因已知差 6/7/11、M9 标题屏 f360 1 帧相位（根因未定位）、密码/Game Over 屏按用户 m22534/m22559 裁定忽略；M1–M7 见下；Task 10 落盘：M13/M14 红门场景（五发导弹开启门、穿门 map_x 15→16→17，940..1300 行为 match）；门开场动画已按 NES `DrawDoor`/`UpdateObjAnim` 修正（HP0 当拍不画、status=0 当拍仍绘一帧、表 41/42→49、43→51），红门渲染 940..1300 229/361 一致，余 132 帧（f1168 起）为门滚/换屏 1 拍渲染相位（known-gap 5）；雕像场景 `place-room-statue-slice` 行为 960..1400 match、渲染 441 帧 289 一致 152 差全部归因 FrameCount 相位（known-gap 14）；桥生成由「立即铺实心」改为 8 块 TileBlast 复原（`tile_blast.rs spawn_bridge`）；雕像终值修复为 `$82`（130）；**最终路径已落盘**：`place-room-tourian-route-slice` 落盘（2026-12-28）——room43 桥补全→左蓝门→Room2C→电梯 $03 下行→Tourian Room0E；行为双端 compare 2361..3600 **pass (match)**（21 字段），f800..1479 亦 match；转场段 f1480–2360 有相位差（已知差 16：门滚载入窗 1 帧、竖滚 1 帧、换区后第二段竖滚/到站 7 帧），f2361 起恢复一致；到达房经 raw `$005A` 确认 Room0E（f2095=0x0E；合同 21 字段不含 `world.room`，Room0E 为 oracle-only 证据）；sim 侧 `switch_area` 按 NES 语义只换区不重载房间（9d59ad0f，verifier-switch-area pass）
**M10 结局已落盘**（2026-12-28）：`place-room-ending-slice` 建场景并对拍——`fail(diverge)`，首分歧 f1100 `player.position_y` 18/17；结局链自然触发（$8F 结局电梯放置 + hold up：f1249 EndGame、f2451 EndingType 5、credits 滚屏、Restart 段）；差异归 known-gap 6/17/18，`world.scroll_y` 投影已按 credits `$FC` 接通；M1–M15 矩阵全部有场景（fail 项均归因 known-gap）。
> 功能用例覆盖清单（Task 2）：`docs/findings/functional-coverage.md`（84 场景 strict/functional 结论、M1–M15 功能验收出口判定、待修真差清单、人看录像）。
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
| M3 | 能力（gear：Bombs/High Jump/Long Beam/Screw/Morph/Varia/Wave/Ice） | `place-room-10-abilities-slice`（gear=23：Bombs+HighJump+LongBeam+Morph） | 18 字段 `frame_compare` 950..1350 **match**；事件 game_mode_changed/player_damaged/player_shot/player_bomb_placed/player_beam_fired/player_jumped 全一致（f975 炸弹、f1070/1082/1100/1102/1134/1142/1150 长束、f1100 高跳） | 401/401 逐像素一致（`analysis/contract/place-room-10-abilities-slice/render.json`） | — | 见 Task 4 提交 |
| M4 | 导弹（missiles/max_missiles/missile_mode 发射/消耗/命中） | `place-room-10-missile-slice`（missiles=10 max_missiles=10 missile_mode=1） | 20 字段 `frame_compare` 950..1250 **match**；事件 game_mode_changed/player_shot/player_beam_fired/player_missile_fired/player_damaged 全一致（f960/1000/1040/1200 导弹消耗 10→9→8→7→6、f1080/f1160 SELECT 切模式、f1120 光束） | 301/301 逐像素一致（`analysis/contract/place-room-10-missile-slice/render.json`） | — | 见 Task 4 提交 |
| M5 | 能力/导弹/能量罐拾取（item.power_up_slots/history、item_collected） | `place-room-27-pickup-slice`（room27 EnergyTank (120,136)，放置 (113,129) dir2） | 21 字段 `frame_compare` 1000..1150 **match**；事件 game_mode_changed/item_collected/player_damaged 一致（f1008 x=114 拾取：health 768→6553、energy_tanks 0→1、power_up_slots 清空、history 记原位置） | 151/151 帧有差（f1000 438px bbox[28,6,163,209]）：能量罐道具调色板快 2 帧（FrameCount +2 = 已知差 8）、Rio/Crawler 敌动画（已知差 7）、道具/敌精灵动画帧差；Samus 本体调色板一致 | 已知差 7、8 | 见 Task 4 提交 |
| M6 | 过门（door_entry_status/door_scroll_status、换房） | `s2-s2-door`（补 frame_compare/shot_range） | 15 字段 `frame_compare` 1300..1484：仅 `world.room` f1326–1328 差（oracle 241/241/243 vs modern 24/255/255，已知差 9）；其余 430 帧与 checkpoints 1305/1330/1450/1456/1484/1600 全 match | 1300..1484 共 185 帧：5 一致 / 180 差（f1300 206px bbox[176,24,216,150]、f1305 114px bbox[172,136,188,150] 等，门/滚动/敌人精灵相位，见分析） | 已知差 1/5/9 | 见 Task 5 提交 |
| M7 | 电梯/换区（真实电梯房；停梯过门） | `place-room-elevator-slice`（area0 room11 map(22,11) → area1 Norfair；另有 `place-room-area1-slice` 技术跨区） | 14 字段 `frame_compare` 1550..2400 **match**（稳态）；事件仅 game_mode_changed；转场段 1031–1549 1 帧相位差登记 known-gap 10 | 1550..1650 101 帧 0 一致 / 101 差：每帧 234px bbox[112,119,143,126] 电梯平台奇偶帧反相（known-gap 10；行为稳态 match） | 已知差 6/10 | 见 Task 5 提交 |
| M8 | Kraid Boss | `place-room-kraid-slice`（area2 room29 map(26,3)，槽0 Kraid；provisions area=2/player(128,161)/missiles40/missile_mode1；press_every 12 900-1700 b） | 窗口 850..1200 **fail(diverge)**（窗口外首差 f802 `world.scroll_x` 2 vs 3）：窗口内首分歧 `world.scroll_x` f850 84 vs 92（跨区 pan 4–5 tick，已知差 6）；`enemy.slots` f805 起差（槽1–5 残留 + Kraid 槽0 f851 起 behavior/delay/anim_delay 差，f860 oracle 24/15/8 vs modern 90/13/4）；player.* 首差 f902 projectile_0 / f912 missiles / f918 health / f919 position；`world.map_x` f940 起 27 vs 26；4 事件全 diverge（shot/missile 帧列不同） | 850..950 101/101 帧差（全屏 bbox，8px 跨区滚动相位=已知差 6）；对照图 `analysis/contract/place-room-kraid-slice/render-cmp` | 已知差 6/7/11 + Kraid AI 时序（Task 8/M11） | 见 Task 6 提交 |
| M9 | 标题 / 密码 / Game Over 屏渲染 | 既有行为对拍 `s5-title-flow`/`s5-password-flow`/`s5-gameover-password`（各加 shot_range） | title **match**；password 仅恢复态检查点 match（密码屏未实现）；gameover `player_died` 2403 vs 3255（既有分歧，根因未入仓证，见 M9 详情） | title 300..400：100/101 一致，仅 f360 13272px（SamusIntro reveal 现代早 1 帧，oracle f361==impl f360，根因未定位）；password 61/61 差、gameover 3390..3420 31/31 差（两屏未实现，用户 m22534/m22559 裁定忽略：后续存档系统淘汰密码屏、死亡回存档点不显示 GameOver） | known-gap 20（title f360 1 帧相位未定位 + gameover `player_died` 2403/3255 根因未证）；password/gameover 屏按裁定不实现 | 见 Task 6 提交 |
| M10 | 结局（MOTHER BRAIN 及后续） | **`place-room-ending-slice`**（area3 room0x0E map(1,3) (128,112) dir2；hold up 1000-3000；10000 帧） | 18 字段 `fail(diverge)`（首分歧 f1100 `player.position_y` 18 vs 17；f802–935 跨区 pan 6 帧、f1004–1245 电梯上升 1px/1 帧（除 f1005 外）、f1248–1249 1 帧（事件 ending_reached oracle f1249/modern f1248、game_mode_changed f1250/f1249）、f1256 起 `player.action`、f2451/f2465 `ending_kind` 14 帧、credits `world.scroll_y` 相位；checkpoints 800/940/1000 一致；无 frame_compare） | 已采 impl 截图（230 帧），未跑渲染对照（`shot_range [2000,2200]`） | 已知差 1/6/8/10/17/18 | 见 M10 详情（2026-12-28 提交） |
| M11 | 全敌人 AI（m15175） | Task 8 场景与类型覆盖已齐：机械扫描表与缺口清单见 `docs/findings/enemy-ai-coverage.md`（每区 16 项类型→房间；缺口 area0 t0/t1/t8-0F、area1 t1/t3-5/t8-0A/tF、area2 t2/t6/t9/tA/tB-0F、area3 t2/t3/t5-0F、area4 t1/tE/t4/t5/t8/tB/tD/tF）；`s3-enemy-*` 场景 checkpoints 的 `enemy.slots` 已 diverge；`probe-r21-enemy`（25 字段）；`place-room-kraid-slice`（Kraid 槽0 行为时序）；M2 slot4 Crawler 激活差 2 拍（f804 vs f806）、Rio anim_delay 415 帧、PipeBugHole type 7/255 残留。批次 A（Brinstar 6 场景 Waver/RipperI+Rio/Skree/Crawler/Rio/PipeBug）已建并对拍：均 fail(diverge) f921 `enemy.slots`，skree 另 player.health f1000 起；逐槽 shift：Waver −1、RipperI −3、PipeBug +1 对齐，Skree/Crawler/Rio 与残留槽不对齐；空槽 bit6 互反→modern FrameCount 奇偶反（known-gap 8 族）。批次 B（Norfair 8 场景 Swooper00/RipperII/Crawler/PipeBug/Squeept/Multiviola/Dragon/Polyp）已建并对拍：均 fail(diverge) f921 `world.scroll_x`（area 夹具 BankInit GFX 帧耗，known-gap 6，pan 启动晚 5 帧、结束晚 4–5 帧）；整数 shift 对齐者=相位差（Swooper slot3 −6、RipperII −8/−2、PipeBug −4/−5、Multiviola −6/−4/−5），Squeept slot4 激活差 28 帧、Crawler slot4/5 与 Dragon/Polyp projectile 为真差异（known-gap 7 域）。批次 C（Kraid 6 + Tourian 3 场景 SidehopperFloor/SidehopperCeiling/RipperI/Skree/Crawler/PipeBug/Metroid×2/Rinka）已建并对拍：均 fail(diverge) f921 scroll_x（known-gap 6）；PipeBug 洞槽 shift −4/−6 全对齐，其余目标槽无完整对齐（Sidehopper/RipperI 部分/Crawler 部分/Metroid/Rinka/Skree 未激活）为真差异（known-gap 7 域）；批次 D（Ridley 7 场景 Swooper/SidehopperFloor/SidehopperCeiling/Crawler/PipeBug/Ridley/Multiviola）已建并对拍：均 fail(diverge) f921 scroll_x；Swooper slot4 −6、PipeBug −4/−6、Multiviola −6/−4 全对齐；Sidehopper/Crawler/Ridley/RidleyFireball 及 Swooper slot3（部分）真差异或混合 | enemy.slots 全帧差（非统一 1 拍） | — | 已知差 1/6/7/8、11 | 批次 A/B/C/D 已建（类型覆盖已齐，对拍仍 fail）：批次 A 6 场景首分歧 f921 `enemy.slots`（known-gap 1/7/8）；批次 B/C/D 24 场景首分歧 f921 `world.scroll_x`（known-gap 6，域内 7/11） |
| M12 | 连续 y 轴跳跃（m15175/m08623） | `place-room-21-vjump-slice`（room21 竖井 x=92 短按/长按/连跳；hold a 1060-1080 被 i-frame 击退撞墙取消起跳） | 21 字段 `frame_compare` 1000..1200 **match**（窗口止于 1200；f1208-1209 受击后 1 帧 scroll_x/position_x 相位差登记 known-gap 13）；事件 game_mode_changed/player_jumped 一致 | 1000..1200 渲染 201/201 差（f1000 253px bbox[40,21,218,151]；敌动画/FrameCount 已知差 7/8，见 known-gaps） | known-gap 13、BUG-116 | 见 Task 9 提交 |
| M13 | 换房门行为（m15199） | `place-room-10-red-door-slice`（红门五发导弹开启后穿门换房）、既有 `s2-s2-door`（蓝门过渡，M6） | `place-room-10-red-door-slice` frame_compare 940..1300 **pass (match)**（事件 game_mode_changed f351、player_shot/player_missile_fired 五发 1000/1020/1040/1060/1080；f1150 entering_door、f1200–1250 map_x 15→16 门滚 62→162、f1300 map_x 16 entry=5、f1350 running、f1450 map_x 17；门槽逐项状态无 `world.doors` 字段，以现有字段 + 渲染为准） | 940..1300 共 361 帧：229 一致、132 差（首差 f1168 门滚/换屏 5953px→24k px；f1297 198 / f1298 103 / f1299 0 / f1300 176 px；f1087–1101 门开场动画已按 NES 修正、双端 0 差） | 已知差 1/5/9；门槽字段缺口；余门滚渲染相位归 known-gap 5 | 见 Task 10 提交 |
| M14 | 红蓝门 / 雕像 / 最终路径（m15199） | `place-room-10-red-door-slice`（红门）、既有蓝门 `s2-s2-door`；`place-room-statue-slice`（雕像）；**`place-room-tourian-route-slice`**（最终路径：room43 桥补全→左蓝门→Room2C→电梯 $03 下行→Tourian Room0E） | 红门 940..1300 match；雕像 960..1400 match；**最终路径 frame_compare 2361..3600 pass (match)**（21 字段；f800..1479 亦 match；到达房 raw `$005A` f2095=0x0E=Room0E（oracle-only，合同 21 字段不含 world.room）、f2337 到站 standing area 3 map(3,4)） | 红门 229/361 一致、132 差（known-gap 5）；雕像 441 帧 289/152（known-gap 14）；最终路径渲染未单独跑（shot_range 2361..2460 已采集） | 已知差 1/5/9/14/15/16；转场段 f1480–2360 相位差（已知差 16） | 见 Task 10/11 提交 + 本次最终路径提交 |
| M15 | 岩浆 / 地形伤害 / 重力服 / 高跳（m15216） | `place-room-10-lava-slice`（room10 map(15,2) player(128,180) dir2 下落穿 y>216 岩浆线、横滚）；`place-room-10-varia-slice`（同场景 + gear=32 Varia 半伤）；`place-room-10-highjump-slice`（player(200,113) 站地、gear=2 HIGH_JUMP、press 1000 a（f1000 跳起，峰 y=80 @f1009-1013，f1041 落地 standing；1040 a 在空中被忽略）） | lava/varia frame_compare 940..1250 **fail(diverge)** 首分歧 `world.scroll_x` f957 255 vs 254（pan 1 帧相位，已知差 1/6）；`player.health` 伤害相位错位 3 帧（oracle 首降 f973 vs modern f970，FrameCount+2 不能单独解释、待采 $002D，known-gap 12）；exploding 段 oracle f1159 至 f1400（≥242 帧）vs modern f1155–f1228 回 standing（73 帧）（死亡动画口径，见 stage5-slice5-flow-narrative）；highjump 940..1150 **pass (match)** | lava/varia 940..1250 311 帧 17 一致 294 差（f957 起 9614px→22279/23212px，pan 相位+岩浆伤害+死亡动画）；highjump 940..1150 211/211 逐像素一致 | 已知差 1/6/8/12、exploding 死亡动画差 | 见 Task 12 提交 |
| P1 | 21-slice 渲染 1 拍相位（121/121 帧有差） | `place-room-21-slice` | 行为 17 字段 match | 121/121 帧差（190/12083 px ≈1.6%） | 已知差 5 | `b9125fa7` |
| P2 | 敌人动画/出生相位差（Crawler/Rio/PipeBug 等） | `probe-r21`（25 字段分析见 known-gaps:247）、`s3-enemy-*` | enemy.slots 全帧差（非统一 1 拍） | — | 已知差 7 | `analysis/contract/probe-r21/report.json`、`analysis/contract/s3-enemy-*/report.json` |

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

## M3–M5 详情（Task 4，2026-12-27）

- 场景/输入：
  - `cases/place-room-10-abilities-slice.txt`（frames 1400）：provisions frame800
    room=10 map(15,2) player(200,113) dir2 gear=23；`hold 960-1000 down`（进入变形球）、
    `press 975 b`（放炸弹）、`hold 1005-1040 right`、`hold 1070-1150 b`（长束）、
    `press 1100 a`（高跳）。
  - `cases/place-room-10-missile-slice.txt`（frames 1300）：provisions room=10
    map(15,2) player(200,113) dir2 missiles=10 max_missiles=10 missile_mode=1；
    `press 960/1000/1040 b`（导弹）、`press 1080 select`（切光束）、`press 1120 b`
    （光束）、`press 1160 select`（切回导弹）、`press 1200 b`。
  - `cases/place-room-27-pickup-slice.txt`（frames 1300）：provisions frame800
    room=27 map(27,3) player(113,129) dir2；`hold 1005-1100 right`。
- 命令：`python3 tools/contract/run.py run <sid> --kernel modern --build dev --runs 1
  --contract-shots analysis/contract/<sid>/shots`；`render_compare.py
  analysis/contract/<sid>/shots <sid> --from-frame <a> --to-frame <b> --out
  analysis/contract/<sid>/render.json --images analysis/contract/<sid>/render-cmp`。
- 已修行为差（2026-12-27，见 `placement-provision-known-gaps.md` 同节）：
  - 变形球半径按 `ObjDrawFrame 07:DE4A` 帧末写回（`player.rs` `apply_anim_frame_radii`），
    修 abilities f965 `player.position_y` 113/114（早 7 帧下落）。
  - Samus 调色板请求 `SelectSamusPalette 07:CB73` 更新点（intro 完成/SELECT/最后一发
    导弹/拾取）补齐（`sim.rs`），修 missile Samus 调色板差（222→0 帧）。
  - 爆炸清槽那拍补画 reset 首帧（`UpdateBulletExplode 07:D5C8` → `DrawBullet`；
    `projectile.rs draw_after_clear`/`weapons.rs`/`view.rs`），修 missile 5 帧门区爆炸
    差 50px。
- 已知差 8（新增）：FrameCount($2D) 与现代 `enemy_frame_count` 恒差 +2（boot f15 vs
  f17、START f310-312、载入窗 f802-805 相位），导致道具球调色板 `(FrameCount>>1)&3`
  快 2 帧（M5 渲染差）；不属 placement 语义，登记待后续 Task（不改载入窗红线）。

## 待做队列（与计划 Task 4–12 对应）

- Task 4：M3/M4/M5 已完成（见上节；渲染已知差归 7/8）。
- Task 5：M6/M7（过门/电梯，真实电梯房）。
- Task 6：M8/M9（Kraid Boss、标题/密码/Game Over 渲染）。
- Task 7：M10 结局。
- Task 8：M11 全敌人 AI（含本文件 known-gap 7 的收敛；用户 m15175）。
- Task 9：M12 连续 y 轴跳跃 bug（用户 m15175/m08623）。
- Task 10：M13 换房门行为（用户 m15199）。
- Task 11：M14 红蓝门/雕像/最终路径（用户 m15199）。
- Task 12：M15 岩浆/地形伤害/重力服/高跳（用户 m15216）——已完成场景落盘（见下「M15 详情」）。

## M8/M9 详情（Task 6，2026-12-27）

- M8 场景 `place-room-kraid-slice`：`cases/place-room-kraid-slice.txt`（frames 1800；
  press 310/350 start；capture 800；press 850 left；press_every 12 900-1700 b；
  capture 900..1700）；provisions frame800 `area=2/room=29/map_x=26/map_y=3/
  player_x=128/player_y=161/direction=2/missiles=40/max_missiles=40/
  missile_mode=1/health=300`；observe_fields 21 项（17 基础去掉 door_entry_status/
  door_scroll_status/scroll_direction 3 项，加 missiles/max_missiles/missile_mode/
  world.kraid_status/enemy.slots/enemy.explosions/enemy.projectile_slots 7 项
  = 17−3+7）；observe_events = game_mode_changed/player_damaged/player_shot/
  player_missile_fired（本输入未发射光束，无 player_beam_fired；导弹击杀未发生 →
  不要求 enemy_killed）；checkpoints 800/900/1000/1100/1200/1300/1400/1500/1600/
  1700；frame_compare {850,1200,shift 0}；shot_range [850,950]。
  - 房间取证：Boss Kraid 房 = area2 room29 map(26,3)，`RoomState::load` 得
    enemies=[slot0 type8 special_attributes=64 x92/y152]，doors=[Right Red]，
    地面 top row22（y=176→Samus 站立 y=161，x=128 可站）；`GetEnemyType 07:EB28`
    的 bit6（KraidRidleyPresent）为 Boss 加载标记。
  - 行为对拍：窗口外首差 f802 `world.scroll_x`（oracle 2 vs modern 3，oracle f807
    才起滚）；窗口 850..1200 内首分歧 `world.scroll_x` f850 84 vs 92（跨区 pan
    4–5 tick，已知差 6，与 area1 场景一致）；`enemy.slots` f805 起差（槽 1–5
    残留 + Kraid 槽0 f851 起差：oracle 0/16/0 vs modern 24/15/8，f860 为
    24/15/8 vs 90/13/4）、Lint/Nail 副槽状态轨道；player.* 首差 f902 projectile_0、
    f912 missiles、f918 health（oracle f945 才 768→256）、f919 position_x/y、
    f1042 action；`world.map_x` f940 起 oracle 27 / modern 26；flow.mode 死亡时序
    oracle 1213 / modern 1167；4 事件（game_mode_changed/player_damaged/player_shot/
    player_missile_fired）帧列均 diverge。差异归因于 `placement-provision-known-gaps.md`
    已知差 6/7/11，不调阈值/不用 shift。
  - 渲染：`render_compare.py analysis/contract/place-room-kraid-slice/shots
    place-room-kraid-slice --from-frame 850 --to-frame 950 --out
    analysis/contract/place-room-kraid-slice/render.json --images
    analysis/contract/place-room-kraid-slice/render-cmp` → 101 帧全差，bbox 全屏
    （8px 跨区滚动相位，已知差 6）。
  - 证据命令：`python3 tools/contract/run.py run place-room-kraid-slice --kernel
    modern --build dev --runs 1 --bin target/release/game-contract --contract-shots
    analysis/contract/place-room-kraid-slice/shots`（oracle 1800 帧 + modern 采集 +
    compare）。
- M9：`data/contract/scenarios.json` 给 `s5-title-flow`（shot_range [300,400]）、
  `s5-password-flow`（[500,560]）、`s5-gameover-password`（[3390,3420]）加
  shot_range。title 行为 pass；password 仅恢复态检查点（1207/1400）pass（密码屏
  未实现）；gameover 行为 fail（`player_died` modern 2403 vs oracle 3255），本地用
  Task 0 提交（`377bf6e6`）构建的 modern 复现同样 2403（该运行日志未入仓，属待证
  假设）；是否非 Task 1–5 引入亦待证；根因「enemy.slots 自 f802 起 1–2px 相位级联」为假设
  （gameover 场景 `observe_fields` 不含 enemy.slots），需补证据或由 Task 8 敌人
  对拍验证。渲染：title 100/101 一致（仅 f360 13272px，oracle f361 与 impl f360
  逐像素相等 → SamusIntro reveal 现代早 1 帧，根因未定位，不归已知差 5）；
  password 61/61 差（密码屏未实现）、gameover 31/31 差（GameOver 屏未实现）。
  用户裁定 m22534「password 可以先不做，后续增加存档系统，密码存档会淘汰」、
  m22559「按照超级银河战士这类带存档的实现，死亡自动回到最后存档点，不显示
  GameOver，它也先忽略」→ 两屏不实现、不覆盖，记入已知差/忽略口径。

## M15 详情（Task 12，2026-12-27）

- 场景（已写入 `data/contract/scenarios.json`，当前 50 场景；43 字段）：
  - `place-room-10-lava-slice`：`cases/place-room-10-lava-slice.txt`（frames 1400；press 310/350 start；capture 800/940；hold 940-1200 left；capture 1000/1100/1200）；provisions frame800 `room=10/map_x=15/map_y=2/player_x=128/player_y=180/direction=2`；observe_fields 20 项（17 基础 + gear/invulnerable + world.samus_in_lava/player.jump_displacement/player.velocity_y）；observe_events [game_mode_changed,player_damaged,player_died]；checkpoints 800/940/1000/1100/1200；frame_compare {940,1250,shift 0}；shot_range [940,1250]。
  - `place-room-10-varia-slice`：同输入/provisions + `gear=32`（Varia）；observe_events [game_mode_changed,player_damaged]；其余同 lava。
  - `place-room-10-highjump-slice`：`cases/place-room-10-highjump-slice.txt`（frames 1200；press 310/350 start；capture 800/940；press 1000 a；press 1040 a）；provisions `room=10/map_x=15/map_y=2/player_x=200/player_y=113/direction=2/gear=2`（HIGH_JUMP）；observe_events [game_mode_changed,player_jumped,player_damaged]；checkpoints 800/940/1000/1010/1040/1050/1100；frame_compare {940,1150,0}；shot_range [940,1150]。
- 行为（`run.py run` 三步/采集见 `analysis/contract/place-room-10-*-slice/`）：
  - lava：fail(diverge) 首分歧 `world.scroll_x` f957（255 vs 254，pan 1 帧相位）；差异统计：`player.facing` 524、`world.samus_in_lava` 524、`player.health` 435、`world.map_x/map_y/scroll_direction` 357、`world.area/door_entry_status/door_scroll_status` 351、`player.action` 180、`player.jump_displacement` 179、`player.position_x` 177；关键帧：oracle 首降 f973 768→659 vs modern f970，Varia oracle f974 vs modern f971，死亡 oracle f1134 vs modern f1131（相位错位 3 帧）；f970 in_lava/jump_displacement 218/velocity_y 2 双端一致；exploding 段 oracle f1159 持续到采集结束 f1400（≥242 帧）vs modern f1155–f1228 回 standing（73 帧）后回 standing（死亡动画口径，见 `docs/findings/stage5-slice5-flow-narrative.md`，非 known-gap 5）。→ 伤害相位差归因 known-gap 8 + 待查 1 帧（known-gap 12）；不调阈值/不用 shift。
  - varia：fail(diverge) 同首分歧 f957；差异统计 `player.health` 513、map_x/map_y/scroll_direction 357、facing/area/door_entry/scroll/in_lava 351、scroll_x 10、scroll_y 6、position_x 4；f970 768 双端、f1250 405 双端 successful；同归 known-gap 8。
  - highjump：pass(match)（940..1150 全一致；f1000 跳起 y 113→80 峰（f1009-1011）、f1041 落地 standing；f1040 的 a 在空中被忽略，仅一次 `player_jumped`）。
- 渲染（`render_compare.py analysis/contract/<sid>/shots <sid> --from-frame .. --to-frame .. --out .../render.json --images .../render-cmp`）：lava/varia 940..1250 共 311 帧，17 一致 294 差（f957 起 9614px、f960 26905px，末帧 22279/23212px 全屏 bbox）——pan 1 帧相位 + 岩浆伤害相位 + 死亡动画时长差；highjump 940..1150 共 211 帧 211/211 逐像素一致。
- 实现/字段：岩浆（`crates/game-rules-nes/src/player.rs` `in_lava()` / `lava_and_move_check` / 位移减半 / 再跳（SamusJump 07:D002，`refs/m1disasm/SRC/prg7_engine.asm:3494-3499`；SamusRun 岩浆再跳 :2937-2938）） + 新观测字段（`world.samus_in_lava`←$0064、`player.jump_displacement`←$030F、`player.velocity_y`←$0308，四端同步，mapping_version `02dff616...`）已在 22804c6e/61aa541a 提交；高跳/重力服实现既有（HIGH_JUMP_GRAVITY=18 vs 24）。

## M13/M14 详情（Task 10，2026-12-27）

- 红门场景 `place-room-10-red-door-slice`：`cases/place-room-10-red-door-slice.txt`
  （frames 1600；press 310/350 start；capture 800/940；press 1000/1020/1040/1060/1080 b；
  capture 1100；hold 1120-1480 right；capture 1200/1300/1400/1500）；
  provisions frame800 `room=10/map_x=15/map_y=2/player_x=200/player_y=113/direction=2/
  missiles=10/max_missiles=10/missile_mode=1` + frame940 `door_entry_status=0`
  （清掉放置 pan 残留 5）；observe_fields 20 项（同 missile 场景）；observe_events
  [game_mode_changed,player_missile_fired,player_shot]；checkpoints
  [800,1000,1100,1200,1300,1400,1500]；frame_compare {940,1300,0}；
  shot_range [940,1300]。
- 门机制取证（`refs/m1disasm/SRC/areas_common.asm:1415-1560`）：`UpdateDoor_Closed 07:8BD5`
  按 `isHit & #$04` 递减 `DoorHitPoints`，`DoorHitPointTable 07:8BD1` = `.byte 5(红)/1(蓝)/
  10(10 导弹门)/1(蓝换音乐)` → 红门需 5 发导弹（单发导弹撞门只置 isHit 一次：
  `SamusProjectileHitDoorOrStatue 07:E81E` 置 `isHit=$04`，`UpdateBulletExplode 07:D5C8`
  不再调用 `CollisionWithBG`）；hp=0 后 status=3、DoorHitPoints=0x50（80*2 帧重关）；
  `UpdateDoor_Open 07:8C01` 首帧全开写 air tiles（`WriteDoorBGTiles_Air`）并记录 `UniqueItemHistory`。
- 行为：`run.py run place-room-10-red-door-slice --kernel modern --build dev --runs 1
  --bin target/release/game-contract --out-root analysis/contract --contract-shots
  analysis/contract/place-room-10-red-door-slice/shots` → **pass (match)**；轨迹：f940
  entry=0；f1000/1020/1040/1060/1080 五发导弹（missiles 10→9→8→7→6→5）；f1150
  entering_door x=239 entry=129；f1200 map_x 15→16 scroll_x=62；f1250 scroll_x=162；
  f1300 map_x 16 entry=5 x=3；f1350 running x=64；f1400 x=139；f1450 map_x=17；f1500+
  standing x=224 scroll_x=81。
- 渲染：`render_compare.py analysis/contract/place-room-10-red-door-slice/shots
  place-room-10-red-door-slice --from-frame 940 --to-frame 1300 --out
  analysis/contract/place-room-10-red-door-slice/render.json --images
  analysis/contract/place-room-10-red-door-slice/render-cmp` → 361 帧 229 一致、132 差；
  门开场动画已按 NES 修正（`UpdateDoor_Closed 01:8BD5`（`areas_common.asm:1480-1515`）
  HP0 当拍不调 `DrawDoor`；`UpdateDoor_Open 01:8C01`（`areas_common.asm:1517`）
  status=0 当拍仍绘一帧（`beq GotoDrawDoor` $8C55）；`UpdateObjAnim 07:DC8F` 表 41/42→
  DoorClosed 49、43→DoorOpenClose 51，每 6 拍推进），f1087–1101 双端逐像素一致；
  剩余首差 f1168（门滚/换屏全屏差 5953px 起，f1295–1296 24k px），f1297 198 / f1298 103 /
  f1299 0 / f1300 176 px（门滚 1 拍渲染相位，known-gap 5）。
- 蓝门：`s2-s2-door`（M6，行为仅 world.room 中间值差 = known-gap 9）。
- 雕像（Task 11 已落盘）：`place-room-statue-slice`
  （`cases/place-room-statue-slice.txt`：frames 1500；press 310/350 start；capture 800/940；
  press 990 b（Kraid）；press 1025 left；hold 1032-1046 a；press 1040 b（Ridley）；
  capture 1060/1100/1200；provisions frame800 room=43/map_x=4/map_y=2/player_x=120/
  player_y=81/direction=2/kraid_status=1/ridley_status=2 + frame1000 door_entry_status=0；
  observe 20 字段；checkpoints [800,1000,1060,1100,1200]；frame_compare {960,1400,0}；
  shot_range [960,1400]）。行为 **pass (match)**：f1006 Kraid 1→130、f1056 Ridley 2→130、
  f1056 `bridge_spawned` 0→1。修复两处移植差：雕像抬满终值按 `UpdateStatue_Raise 07:DA3D`
  `status←raise_state|$80`（先 `set_status(kind, raise_state)` 再 inc，恒 `$82`=130）而非
  bit7-only 的 129；桥生成按 `UpdateAllStatues_Bridge 07:DADA` 不立即铺实心，占 8 个
  TileBlast 槽（routine=3/type=4/delay=y*2/页=`Statue.hi`、cols `10+2*s` 行16–17），由
  `UpdateAllTileBlasts 07:FE1B` 逐块复原写 `$80..$83` 桥面。渲染 `render_compare.py`
  960..1400：441 帧 289 一致、152 差（f960..1055 雕像闪烁相位差 1 帧；f1061..1123 桥块
  复原动画相位差 3 帧；均归因 known-gap 14 = FrameCount 相位 +3 的因，f1124..1400 0 差）。
  文档：`docs/spec/statue-bridge-chain.md` §0/§1/§4/§8 已按证伪更正文化原位更正。
- 最终路径（2026-12-28 落盘）：`place-room-tourian-route-slice`
  （`cases/place-room-tourian-route-slice.txt`：frames 3600；press 310/350 start；hold 950-1150
  left；hold 1160-1180 down；hold 1200-1360 left；press 1400 up；press 1430 b；hold 1450-1700
  left；hold 1800-2600 down）。provisions frame800 room=43/map_x=4/map_y=2/player_x=224/
  player_y=113/direction=2/gear=16/kraid_status=130/ridley_status=130 + frame940
  door_entry_status=0（放置 pan 完成后清零，否则 `update_bridge` 不生成桥）；observe 21 字段；
  checkpoints [800,940,1100,1300,1400,2500,2700,2900,3100,3300,3500]；frame_compare
  {2361,3600,0}；shot_range [2361,2460]。**行为 pass (match)**（f800..1479 与 f2361..3600
  逐帧一致）。oracle 关键帧：f1479 门滚换房 room44（map_x 4→3、scroll_x 255）；f1608
  entry=5 scroll_x=0；f1800 电梯启动；f1822 map_y 2→3（`$005A`=240，Room01）；f2065 area 0→3
  （ElevatorD8BF 不调 AreaInit/MoreInit）；f2095 map_y 3→4 且 `$005A`=14=0x0E（**Room0E**）；
  f2337 到站 standing (128,112) area 3 map(3,4)。已知差 16（转场段 f1480–2360）：门滚启动后的载入窗相位 1 帧
  （f1480 oracle scroll_x=254 vs modern 255；f1482 起 modern 恒落后 1 帧）；f1822 竖滚起
  position_y/scroll_y 相位差 1；换区后第二段竖滚/到站相位 7 帧（换区 f2065/f2066、map_y 3→4
  oracle f2095 / modern f2088、到站 oracle f2337 / modern f2330）；f2361 起恢复一致。sim 侧 `switch_area` 已按 NES 语义只换区不重载房间
  （9d59ad0f，verifier-switch-area pass）；`vertical_room_centered` 清双页门挡（5265707d）。
  详见 `placement-provision-known-gaps.md` 已知差 15/16。最终 Tourian/Mother Brain/结局链归 Task 7/M10。

## Task 7 总验收（2026-12-28）

- `cargo test --workspace --locked`：exit 0（全 workspace 测试通过）。
- `python3 gates/cli.py check`：PASS=27 FAIL=0 SKIP=3 TOLERATED=1（SKIP=visual-diff/l4/proof-checks；
  TOLERATED=trace-diff 既有 samus-move3 缓存缺损；rust-tests 2359/2359）。
- 全量 82 场景（Task 7 时点；M10 落盘后共 83 场景）逐条 `python3 tools/contract/run.py run <id> --kernel modern --build dev --bin
  target/release/game-contract --out-root analysis/contract --runs 1 --contract-shots
  analysis/contract/<id>/shots` 全量重跑（2026-12-28，日志 `/tmp/run_all_scenarios.log`、
  汇总 `/tmp/run_all_summary.json`）：**52 fail(diverge) + 29 pass(match) + 1 fail(not_covered:
  killenemy)** —— 与重跑前状态一致；`place-room-21-slice` 首跑遇 FCEUX 采集瞬时错误（rc=137），
  单独重跑 pass (match)。
- 全量 `/home/peng/.pyenv/versions/3.10.14/bin/python3 -m pytest tools/tests -q` 的一次运行
  （/tmp/pytest_all.log）在 `test_fceux_leg_movie_path_ok` 处卡住未结束（该次运行该用例挂起，原因未复现）；
  单独复跑该用例 `1 passed in 1.76s`。随后以 `--deselect tools/tests/test_tas_replay_diff_gates.py::test_fceux_leg_movie_path_ok`
  重跑：**44 failed / 515 passed / 1 deselected**。44 项失败为既有 L4/nes_map/TAS 工具测试
  （test_nes_map 23、test_l4_ratchet 6、test_l4_matrix 5、test_l4_anchors 3、
  test_tas_suppressed_phases 2、test_emu_cache 2、test_tas_replay_diff_gates 1、test_l4_flaky 1、
  test_classify_episodes 1），与本轮改动无关；契约测试 29 passed。
- 独立 verifier-task7 复核本 Task 7 轮提交（95c73291/7b1cea22/509ee5a8）最终 **pass**（无剩余 P0/P1/P2）。
- 统计口径：`analysis/contract/` 另有 5 个未入 `data/contract/scenarios.json` 的探针报告
  （exp-room6/exp-m2/probe-r21/exp-kraid/exp-lava，均 fail），不计入场景统计（Task 7 时点 82 场景；M10 落盘后共 83 场景）。
- 未覆盖项：**M10 结局（MOTHER BRAIN 及后续/credits）未建差分场景**（需状态注入或 100% TAS 到结局路线）；
  下一步：100% TAS 对拍 f10454/f10597、room6 跳跃/卡墙（m08623）、无 bug 验收输入。
  （2026-12-28 更新：M10 场景 `place-room-ending-slice` 已落盘——结局链可由 area3 room0x0E map(1,3) 放置 + hold up 自然触发，见 M10 详情与 known-gap 17/18；上句保留为 Task 7 时点记录。）

## M10 详情（2026-12-28）

- 场景：`place-room-ending-slice`（`cases/place-room-ending-slice.txt`：frames 10000；snapshot none；
  press 310/350 start；hold 1000-3000 up）。provisions frame800：area=3、room=14、map_x=1、map_y=3、
  player_x=128、player_y=112、direction=2（Tourian room 0x0E，map(1,3) 格有 `it_Elevator $8F`
  ——`refs/m1disasm/SRC/tourian/items.asm` @y03 @@x01；`WorldMap 00:A53E` 中 (1,3) 与 (3,4) 均为 0x0E）。
  observe_fields 18 个（flow 4 + player.action/position_x/position_y/facing/health/gear + world 8）；
  observe_events game_mode_changed/ending_reached；checkpoints 800/940/1000/1100/1300/…/10000；
  shot_range [2000,2200]；无 frame_compare（无稳态对齐窗）；tolerances 空。
- oracle 关键帧（`analysis/contract/place-room-ending-slice/oracle.jsonl`）：f800 放置后 area3 map(1,3)
  entry_status=1；f940 pan 完成；hold up 1000 → f1003 y=113、f1005 进入电梯；f1249 `$001F`=29/
  `$6883`(AtEnding)=1（排入 EndGame；f1256 起执行）；f1256 `$0300`=0x7C（LoadEndStarSprites 写溢，known-gap 18）；
  f2451 `$6872`(EndingType)=5；f3241 起 `$FC`(ScrollY) 每 4 帧 +1（credits 滚屏）；f9999 仍
  title_routine=29/ending_kind=5/at_ending=1。FCEUX raw `$2D`(FrameCount) f1248=185、
  f1249–f1260 恒 186（冻结 12 帧）、f1261=187（`tools/contract/ending_trace_probe.py` 复现；
  两段：f1250–1255 BankInit/InitTitleGFX、f1256–1260 LoadEndGFX/ClearAll，见 known-gap 17）。
- 双端 compare（`place-room-ending-slice: fail (diverge)`）：首分歧 f1100 `player.position_y`
  oracle 18 / modern 17；diff runs f1–357（placement 前开机差异）、f802–935（跨区 pan 6 帧，
  known-gap 6）、f1004–1245（电梯上升 1 帧，player.position_y 除 f1005 外差 1px，known-gap 17）、f1248–1249
  （at_ending/title_routine/mode 1 帧；事件 ending_reached oracle f1249/modern f1248、
  game_mode_changed oracle f1250/modern f1249；known-gap 17）、f1256–10000（`player.action`='other' vs
  'elevator'，known-gap 18；`ending_kind` 14 帧与 credits `world.scroll_y` 相位，known-gap 17）；
  checkpoints 800/940/1000 一致。
- 修复：`crates/game-rules-nes/src/sim.rs scroll_y()`——Ending 模式投影 `EndingState::scroll_y`
  （NES 同一 `$FC ScrollY` 变量，原版 EndGame/RollCredits 滚动量）；单测
  `task10_ending_credits_scroll_projects_world_scroll_y`。`player.action`/`ending_kind`/`FrameCount`
  差异按 known-gap 登记不修（用户 m30577「早一帧/晚一帧可忽略」+ 红线不改 FrameCount 时钟）。
- 规格：`docs/spec/ending-routine.md` §10 补写溢 quirk 与实测帧（见下）。

## 验收出口调整与相位放宽机制（2026-12-28，用户 m31185）

- 验收出口：**功能用例覆盖游戏主要玩法 + 人看录像**；不再要求「完整可通关」（取代 m41866 的「能通关」出口，保留人看录像）。`AGENTS.md` D8、`docs/spec/acceptance-paradigm.md` 已记录。
- 相位放宽机制：`frame_compare.phase_tolerance`（`frames` ∈ {0,1}、`fields` ⊆ `observe_fields`、`reason` 为证据指针、可选 `evidence`）；strict 判定与退出码不变，报告增 `functional_result`，`compare`/`run` CLI 增 `--functional-exit`；详见 `docs/spec/presentation-contract.md` §7.1/§7.2。
- 迁移评估（2026-12-28，84 场景）：29 pass(match)、54 fail(diverge)、1 fail(not_covered=killenemy)；对含 `frame_compare` 的 35 个 diverge 场景逐个测试统一 `k∈{-1,0,1}`（未声明字段保持 base shift 严格），**无任一可对齐** → 本轮不声明任何 `phase_tolerance`，全部保持 strict；差异继续按 known-gap 1/5/6/7/8/9/10/11/12/13/14/15/16/17/18 与真差清单（plan Task 2）收敛。
- 功能用例覆盖：见 `docs/superpowers/plans/2026-12-28-functional-gameplay-coverage-and-y-offset-fix.md` 功能用例清单与附录 A（84 场景覆盖主要玩法：移动/跳跃/射击/门/电梯/敌人 AI 全类型/Boss/岩浆/高跳/雕像/最终路径/结局/标题与密码）。
