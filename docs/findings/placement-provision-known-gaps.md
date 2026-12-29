# 分段验证放置 provision（room/map/player）——口径与已知差

> 状态：2026-12-26。对应提交 `7d538f97 feat(contract): 分段验证放置机制` +
> `64fa0011 docs(contract): 放置 provision 已知差登记与校验` + `bd75a1bd`
> （frame_compare/shot_range/render_compare）+ 场景
> `place-room-21-slice` / `place-room-43-slice`。本文件登记夹具放置语义的**已知差**，不是验收通过
> 证据；verifier-3 对 7d538f97 的 P1 意见由本文件口径收缩处理（对 64fa0011 判
> pass-with-known-gap），2026-12-26 后续修复 pan 启动/载房时序后原“3–4 拍”差已
> 收窄为 1 拍相位（见已知差 1）。`place-room-43-slice`（无敌人/无洞的房间 43）
> 用于渲染逐帧对拍的干净基线：修雕像投影后 960–1080 共 121 帧逐像素一致（见已知差 5）。

## 机制（两端同一套）

同一份 scenario 输入（`cases/*.txt` + `scenarios.json`）同时驱动 FCEUX（oracle）与
modern `game-contract`。放置组 provision（`room`/`map_x`/`map_y`/可选
`player_x`/`player_y`/`direction`，同帧成组）在两侧按同一规则生效：

- FCEUX（`tools/contract/oracle_driver.py:provision_fixtures`）：写原版
  `room_sweep` 验证过的四字节触发门滚 pan——`$005A=room`、`$0049=3`(ScrollDir
  Right)、`$00FD=2`(ScrollX)、`$0056=1`(DoorEntryStatus)，加地图格
  `$0050/$004F` 与玩家坐标 `$030E/$030D`+`$030C=0`；`frame+140` 写回
  `direction`（缺省 2=Left）。
- modern（`crates/game-contract/src/observer.rs:apply_provisions` →
  `crates/game-rules-nes/src/sim.rs:place_room`）：保留开场 SamusIntro 锁、不立即
  `finish_room_load`——只预置 `viewport.scroll_x=2`、方向 Right、
  `DoorEntryStatus=1`、`pending_room=目标房` 与玩家坐标；开场锁结束（802）后的
  首个 GameEngine tick 由门滚 `ScrollDoor` 把 ScrollX 推进到 3 并让出本拍（模拟原版
  `CheckUpdateNameTable→SetupRoom` 占用）；随后载入窗（pre_freeze=1）下一拍完成
  `finish_room_load`（目标房装进页 1，旧房布局留活动页 0；`GetNameTableAtScrollDir
  =(PPUCTRL_ZP^ScrollDir)&1`=1）并补第二次 ScrollDoor；再一拍末冻拍；806 起与
  NES 的 805 齐平（1 拍相位，见已知差 1）。`frame+140` 同规则
  `set_scroll_direction` 写回。

## 已知差 1：pan 启动/载房后 1 拍相位（原 3–4 拍已修，1 拍为 known-gap）

`analysis/contract/place-room-21-slice/raw/oracle.raw.jsonl`（NES 真实 raw，
本地帧 800 注入后）：

```
f    0049 0056 005A 00FD
800    3    1    21    2     <- 写入帧
801    3    1    21    2
802    3    1    21    3
803    3    1    21    3
804    3    1   241    4     <- SetupRoom 属性链推进（$5A 21->F1->F3->FF）
805    3    1   243    6
806    3    1   255    8
...
929    3    1   255  254
930    0    5   255    0     <- entry=5, ScrollDir=Up（ToggleScroll 3^3=0）
940    2    5   255    0     <- +140 写回横向方向（与 observer 对齐）
```

- 原版时序：800/801 `ScrollX` 停在 2（800 SamusIntro，801 `sa_Begin`），802 才
  3，804 才 4，之后 +2/帧；`$5A` 走 `SetupRoom`/`AttribTableWrite` 链
  21→F1→F3→FF（804–806）。从 `ScrollX=2` 到 `entry=5` 共 **130 帧**（930）。
  804 是 `SetupRoom` 完成拍（`$5A=241`）兼第二次 `ScrollDoor` 把 `ScrollX` 3→4；
  **805 才是首个完整 +2 世界 tick**（`ScrollX` 4→6、`$5A=243`）。802–804 每个
  GameEngine tick 其实都执行了 `UpdateWorld`（`ScrollDoor` 两步在前，随后照常更新
  世界）；现代把 802（让出）、803（pre_freeze 冻结）、805（末冻拍）当冻结拍 → 少
  一个完整世界 tick。
- 修复后 modern：800/801 保留开场锁（不滚、不更新、不装怪）；802 首个 GameEngine
  tick 由 `ScrollDoor` 把 ScrollX 2→3 后让出；803 pre_freeze 冻结；804 载入窗完成
  `finish_room_load` 并补第二次 `ScrollDoor`（ScrollX 3→4）；805 末冻拍；806 起
  正常（+2px/帧）。`sim.rs` 单测 `place_room_starts_door_scroll_into_target_room`
  钉住该节奏；`enemy.slots`/`enemy.mellows` 不在场景 `observe_fields` 中；早前用
  独立探针（临时加观测字段）测得 800–949（含 `enemy.slots`）一致，该探针证据
  可复现方式：临时把 `enemy.slots` 加入观测字段重跑即可（见报告 not covered）。
- 仍存 1 拍相位：现代首个世界 tick 在 806、NES 在 804 ⇒ 现代世界状态恒滞后 NES
  1 拍（pan 结束 `entry=5` 现代 931 / NES 930），与 `BUG-093` 类载入窗后 1 拍相位
  同源。场景 950 的 `enemy.slots` 上表现为 3 槽差 1 拍（anim_frame 6 vs 7、y 100
  vs 99、x/anim_index 等）；玩家 6 个观测字段（flow.mode/health/position_x/y/
  area/action）在 checkpoint 800/950/1000/1020/1040/1070 全部 match（站立无输入
  时无物理，不体现 1 拍相位）。
- 该 1 拍相位是现行载入窗机（触发拍 + pre_freeze 冻结 + 完成拍 + 末冻拍）的产物；
  按用户 2026-12-26 红线不改载入窗机器长度/末冻拍语义，故登记为 known-gap。
  `enemy.slots`/`enemy.mellows` 不列入场景 `observe_fields`（会观察到该 1 拍差），
  `world.room` 与 `room_entered` 事件也已排除（NES `$5A` 21→F1/F3→FF 链 vs modern
  `contract_room_number` 255 的暂态口径差；开场载房 events 351 vs 358/360 为既有
  相位差）。
- 结论（2026-12-26 用户 m11771 裁定 A 语境）：最小竖切验收口径 =「放置后状态（pan
  后）+ pan 之后操作」的语义对拍；pan 启动的逐帧 `$5A` 链与 1 拍相位为 known-gap，
  若要逐帧一致需另开任务卡建模 `$5A` 链并重新审议载入窗机。

## 已知差 2：pan 结束 `DoorEntryStatus` 残留 5

两端一致：注入不改 Samus 动作态（`sa_Stand`），pan 结束 `DoOneDoorScroll` 置
`entry=5` 后没有 `SamusDoor` handler 清它（NES `SamusEnterDoor
areas_common.asm:1317-1340` 要求 `entry=0`；modern `door.rs:604-608` 同义）。
之后普通门进不去，后续「过门」场景须显式写回 `$0056=0`（及/或 Samus 动作）；
本条即该设计约束的出处。

## 已知差 3：截图对照口径（Samus 可见性与页对齐）

> 【2026-12-27 更正】此前把 FCEUX 截图 f1000/1070 未见 Samus 记为“原版正确行为”
> 并让夹具写 `$030C=0`；现证伪为**夹具页位错误**：原版过门时 `MoveOutDoor
> 07:D3F7` 在 `Samus.x` 回绕 255↔0 时调 `ToggleSamusHi 07:E249`，使 `Samus.hi`
> 与目标房所在页对齐（目标房经 `GetNameTableAtScrollDir 07:EB85` =
> `(PPUCTRL_ZP^ScrollDir)&1` 画入页 1：注入时 `PPUCTRL_ZP=0`、夹具写
> `$0049=3`）。夹具写 `$030C=0` 会让放置后的玩家与房间敌人/实体分处两页（Samus
> 不绘制、子弹/接触不命中），与真实过门语义不符。现改为：`oracle_driver.py`
> 放置组写 `$030C=1`；modern `place_room` 保留 `display_page` 并同样把玩家页
> 对齐目标页（`name_table_page()`=1），目标房成为活动页、旧房留 `other_layout`
> （`ToggleSamusHi 07:E249` / `GetNameTableAtScrollDir 07:EB85` 证据）。21/43/
> area1 三个场景在页对齐后重采双端 `frame_compare` 均 pass（960..1080）。
>
> 历史证据（保留）：`ObjDrawFrame 07:DE4A → IsObjectVisible 07:DFDF` 按
> `Samus.hi` 与当前显示页（`PPUCTRL_ZP`）裁剪；modern 按同规则裁剪
> （`PlayerView.name_table_page` + `crates/game-render-nes/src/scene.rs` 的
> `visible_at`），两侧规则一致，只是夹具先前写错了页位。

FCEUX `gui.savescreenshotas` 输出 256×224：实测 800 帧无 HUD/Samus，1000/1070
有 HUD 与敌人（页对齐后 Samus 按显示页 1 绘制）；modern
`--contract-shots` 输出 256×240 `.rgb`（原始 RGB）。两侧调色板/裁切不同，像素
对比须经 `tools/contract/render_compare.py`（裁 top 8 行、`PALETTE_MAP` 按
FCEUX 默认 `FCEUX.pal` 与 `NES_PALETTE` 逐索引配对共 54 个去重颜色、逐像素相等
diff）；对照图在
`analysis/contract/place-room-21-slice/shots/compare/`（analysis 不入库，可再生）。

房间 43（`place-room-43-slice`）的 615px 差异是**modern 缺雕像投影**（原版
`UpdateAllStatues 07:D9D4 → UpdateStatue 07:DA1A → ObjDrawFrame`：Kraid/Ridley
帧 101/102、`Statue.hi` 由 `GetNameTableAtScrollDir` 决定、未抬起时奇数
`FrameCount` 才画）；已补 `StatueView` + `statue_sprites` 后该房 960–1080 逐帧
121/121 像素一致。

## 已知差 4：direction 语义与跨区

> 【2026-12-27 更正】原「`place_room` 仅限当前区域（夹具不写 `InArea`），跨 area
> 返回 false 且不改状态」已被 Task 2 取代：placement 组可带可选 `area`（0..=4，
> 缺省当前区），`Sim::place_room` 跨区时先调 `Sim::switch_area_placement`
> （仅置 `world.area` + 按 `DestroyEnemies 07:C8BB` 清敌池/`MetroidOnSamus`/
> MetroidLatch，保持 room/layout/doors/power_ups/music/statues 不变），目标房由
> pan 的 `finish_room_load` 按 `world.area` 装载；FCEUX 夹具同步写
> `$0074=0x10|area`、`$0024=BankTable[area]`、`$3B..$48`=目标区 AreaPointers
> 14 字节、清 `$0097..$00DE`/`$6AF4..$6BF3`/`$92`/`$77F8..$77FD`。详见已知差 6。

placement 组的 `direction` 只用于 `frame+140` 写回横向方向（pan 起始固定 Right
= 原版夹具 `$0049=3`），不决定 pan 起始方向。schema/manifest 校验
`direction` 0..3、`map_x/map_y` 0..31、`area` 0..4（缺省当前区）、放置组须有
`room` 且需 `map_x/map_y`，并要求放置组间隔 ≥141 帧（避免 +140 写回与另一段
pan 交错）。

## 已知差 5：逐帧渲染对拍的 1 拍相位

`tools/contract/render_compare.py` 对 `place-room-21-slice` 的 shot_range
960–1080（121 帧）逐帧比对（FCEUX PNG 经裁切+调色板映射 vs modern RGB 裁 top 8）：

- 121/121 帧有差异，但差异局限在**一个小敌人精灵**（bbox 约 16×15，y≈137–157，
  每帧 100–200 px）与偶发 **HUD 能量数字**（f964 bbox [48,21,71,35] 109 px：
  FCEUX `EN 368` vs modern `EN 367`）；背景/房间 tile/其他敌人/其余 HUD 一致。
- 实测（2026-12-26 `place-room-21-slice` 960–1080，121 帧全量）：**121/121 帧有
  差异**，每帧 diff 像素数 59–224；差异集中在 16×15 小敌人精灵（1 拍相位）与
  HUD 能量数字的周期更新（16 帧从 y=21 起覆盖 HUD 区；f964 bbox [48,21,71,35]，
  f1020 224 px、f1074 178 px 等）。根因与已知差 1 同源：载入窗后 1 拍相位（现代
  世界 tick 晚 1 拍）→ 敌人动画帧、位置与 HUD 血量逐拍更新差 1 拍。未改载入窗机
  长度/末冻拍语义，故登记 known-gap；渲染比较为**报告型**（默认退出 0，
  `--fail-on-diff` 才把差异当失败），不设像素阈值/白名单。
- 同一窗口 960–1080 的 **行为帧对拍**（`frame_compare`，17 个观测字段）全 match：
  `flow.mode`、`player.health/position_x/position_y/action/facing/projectile_0..2`、
  `world.area/scroll_x/scroll_y/scroll_direction/map_x/map_y/door_entry_status/door_scroll_status`。
- **房间 43 对照**：页对齐前 960–1080 共 121 帧逐像素一致（`place-room-43-slice`）
  是「Samus 页不匹配不绘制 + 无敌人」下的结果；2026-12-27 页对齐修复后重采双端
  121 帧中 120 帧逐像素一致，仅 f1072 有 16 px 差（bbox [146,16,149,20]，敌弹/敌人
  精灵 1 拍相位，与已知差 1 同源；`render_compare.py --images` 对照图可再生）。
  修复前的 615px/帧差异（bbox 约 [96,32,146,103]）不是 Samus，而是 modern 缺
  Kraid/Ridley 雕像投影；补齐 `UpdateAllStatues 07:D9D4 → UpdateStatue 07:DA1A`
  后消除。

## 已修行为差：Begin 态敌人接触（IsSamusDead 语义）

逐帧对拍 `place-room-43-slice` 时发现：夹具写 `$030E/$030D/$030C=0` 后 801
`SamusIntro` 末拍把 `Samus.status` 置 `sa_Begin(0xFF)`；`$0300` 未再改时原版
`IsSamusDead 07:CE84`（`lda Samus.status; cmp #sa_Dead/beq; cmp #sa_Dead2/beq;
cmp #sa_Begin; rts`）返回 Z 置位 → 所有接触循环（`CollisionDetection`
mellow/门/敌人/敌弹/炸弹）跳过，玩家不受伤。modern 原先没有 Begin 等价态，
f806 被旧房残留 Crawler 接触扣 80（health 768→544）。已按 `!player.is_ready()`
（`physics_active=false`，等价 Begin）一并跳过并加 `collision.rs` 回归测试
（`begin_state_player_is_skipped_by_enemy_contact_like_is_samus_dead`）。

## 已知差 6：跨区放置夹具的 BankInit GFX 帧耗（Task 2 硬门结论）

> 2026-12-27，Task 2 硬门 probe（临时探针**不入库**：`analysis/contract/probe-area1/`，
> FCEUX 原始 fixture 写 vs modern 临时 example 调 `switch_area_placement(area)` +
> `place_room`，逐帧对比 790..1000）。

- FCEUX 夹具路径：同一帧写 `$0074=0x11`、`$0024=0x03`（BankSwitchPending）、
  `$3B..$48`=area1 AreaPointers 14 字节、清 DestroyEnemies 区（`$0097..$00DE`、
  `$6AF4..$6BF3`、`$92`、`$77F8..$77FD`），并把 `room` 组夹具写进同一帧
  （`$005A=21/$0049=3/$00FD=2/$0056=1`、`$0050=20/$004F=11`、`$030E=64/$030D=176`）。
  下一 MainLoop 的 `CheckBankSwitch 07:C4DE` 看到 pending 触发
  `GoBankInit 07:C510 → InitBank2 07:C583`（Norfair：`GameMode=0`、
  `ScreenNmiOff`、`InitNorfairGFX`（`LoadGFX` 写 CHR，带 `WriteAndWait` 等待
  帧）、`NMIOn`），因此 pan 启动被推迟：FCEUX `ScrollX` 806 仍为 2、807 才 3；
  到 936 才 `entry=5`（`ScrollDir=Up`）。
- modern 数据切换（`switch_area_placement` 只置 `world.area` + 清敌池，
  不建模 BankInit GFX 重载）：802 首个 GameEngine tick 起 pan（ScrollX 3），
  932 `entry=5`。方向与已知差 1 的同区路径相反：同区路径现代滞后 1 拍（见已知差 1），
  跨区夹具因原版 BankInit GFX 帧耗，FCEUX 晚 4–5 拍。
- 逐帧状态对比：FCEUX `$0024` 在 f800 写入后被 `CheckBankSwitch_OK` 清 0；
  `$3B..$48`=area1 指针；`$92=0`、MetroidLatch 全 0；`$005A` 在 f800–809=21、
  f810=241/f811=243/…/f812=255（`SetupRoom` 属性链），modern `contract_room_number`
  非窗内为 255（定义口径）；**f940 起**（`+140` 写回方向后）两端映射字段一致
  （area=1、room=255、scroll=0/0、dir=2、map=(20,11)、entry=5、door_scroll=0、
  standing、x=64、y=176、enemy 槽活动集合一致），仅 `enemy.slots` 的位置/计时器/
  动画字段有相位差（世界 tick 相位差 + 敌 AI 相位，不列入场景 `observe_fields`）。
- 结论：硬门按计划登记 known-gap（不退回「仅同区」）。新场景
  `place-room-area1-slice` 与 `place-room-21-slice` 同用 `frame_compare`/
  `shot_range` **960..1080** 稳定窗口；跨区夹具路径的 pan 启动/结束相位差
  （FCEUX 807/936 vs modern 802/932）与 `$5A` 链等价差同源（InitBank GFX 帧耗），
  不改阈值、不用 `shift` 掩盖；真实电梯换区（含调色板/音乐/淡入）仍由 Task 5
  电梯房场景覆盖。


## 已修行为差：PipeBugHole 生敌重叠判定半径（2026-12-27）

- 原版 `UpdatePipeBugHole`（`prg7_engine.asm:07:FAFF` 段）判与 Samus 重叠用
  `Objects.0.radiusY`：Standing 帧数据 `HALF_HEIGHT=15`（`crates/game-rules-nes/src/player.rs:34`）、
  滚球 `ROLL_HALF_HEIGHT=8`。modern 原先写死 `12u8.wrapping_add(12)`（12 是
  Samus 旧半径常量之一）→ 与 Samus(64,176)/洞(80,200) 的 dy=24 判为不重叠，
  f806 就生成 PipeBug，原版用半径 15（和 27）判为重叠而拒绝每帧 spawn
  （1613-1012 期间 status0/type 7/255 交替，f1013 才 Resting、f1029 才下降）；
  page 对齐后现代 f857 即活动、f967 下移接触 Samus 扣血（health 768→544），
  暴露该差（`place-room-21-slice` 首分歧 f967 player.health）。
- 已修：`crates/game-rules-nes/src/enemies/pipe_bug_holes.rs` 两个函数加
  `player_radius_y: u8` 参数，y 半径 `12u8.wrapping_add(player_radius_y)`；两处
  调用（`sim.rs` 相位⑯ 与 `update_pipe_bug_holes_after_load`）传
  `player.collision_half_height()`。测试 9 项通过。

## 已修行为差：雕像背景实心瓦未写入 RoomRAM（2026-12-27）

- 原版 `UpdateAllStatues 07:D9D4` → `UpdateStatueBGTiles 07:DAB0` →
  `DrawTileBlast 07:FEDC` 在 `Statue.hi` 页写 `animFrame=$09` 的 2×3 实心空白瓦
  （`LoTable 07:DAD2` = `$30/$AC/$F0/$6C`、`HiTable 07:DAD6` = `$61/$60/$60/$60`，
  Brinstar 串 9 = `[0x32, 0x4E×6]`，tile 78 阻挡）；modern `statues.rs` 只画
  精灵、不写 layout，room43 f960 起 hold right 时 FCEUX 被 Ridley 下降图挡在
  (92,33)（3 拍 running + 1 拍 standing 周期），modern 认为可通行并右移/下落
  （`place-room-43-slice` 首分歧 f963 player.action standing vs running）。
- 已修：`crates/game-rules-nes/src/statues.rs` 新增 `draw_bg_tiles`（按页写 2×3 格并更新
  passable），`update_all(room, area, progress, entry_status)` 的 status1 写
  下降图 0/1、status2 对已抬起像写 2/3，`update_raise` 升到位时先重画下降图再画
  抬起图；`sim.rs` 相位⑥ 传入 `&mut self.room` 与 `world.area`。测试 +3 项
  （lowered/raised/raise 完成写瓦），room43 960..1080 frame_compare 复测 pass。

## 已知差 7：放置后敌人槽位对拍差异（M2 暴露，Task 8 范围）

> 2026-12-27，Task 3（`place-room-21-enemy-slice` 场景）与临时探针
> `probe-r21-enemy`（`analysis/contract/probe-r21/data`，25 字段，21-slice 输入）
> 证伪「enemy.slots 只是 1 拍相位」的旧假设：差异不是统一 1 拍相位，而是敌人
> 出生初始化/AI/动画/洞尝试状态的多项真差异，登记 known-gap，不设 `shift`、不放宽阈值。

- 场景 `place-room-21-enemy-slice`（v4，见 `cases/place-room-21-enemy-slice.txt`）
  oracle3 vs impl7：窗口 950..1000 `frame_compare` fail(diverge)，唯一差异字段
  `enemy.slots`（51/51 帧）；全范围 800..1250 的差异仅有：`enemy.slots`（f804 起
  全帧，447 帧）、`enemy.explosions`（f921..949，29 帧）、`world.scroll_x`
  （f805..931 pan 1 拍相位 + f1162 单帧）、`world.door_entry_status`/`world.scroll_direction`
  （f931 1 帧）。玩家字段（health/position_x/y/action/facing/projectile_0..2）、
  world.area/map/scroll_y、item.power_up_slots、enemy.projectile_slots 与全部事件
  （game_mode_changed 1、player_damaged 3、player_shot 30）**全一致**。
- 逐字段差异统计（`probe-r21-enemy` oracle3 vs impl5，800..1250；每项为「次数：首差帧
  oracle/modern」）：
  - slot4 Crawler：`anim_delay` 444 (804: 8/0)、`y` 430 (820: 41/40)、
    `jump_displacement` 430 (820: 255/0)、`anim_frame` 412 (804: 88/0)、
    `anim_index` 412 (804: 54/0)、`behavior` 354 (804: 26/0)、`x` 17 (805: 189/188)、
    `reset_anim_index` 4 (804: 53/0)、`status/radius/delay` 2 (804: 2/1 等)。
  - slot5 Crawler：`x` 280 (885: 157/156)、`anim_frame` 250 (881: 88/0)、
    `anim_index` 250 (881: 54/0)、`anim_delay` 170 (881: 3/0)、`y` 86
    (900: 137/136)、`jump_displacement` 86 (900: 255/0)、`reset_anim_index` 14
    (881: 53/0)、`movement_pattern` 12 (900: 1/0)、`behavior` 6 (881: 24/0)。
  - slot2 Rio：`anim_delay` 414 (833: 8/0)、`anim_index` 137 (833: 1/0)、
    `anim_frame` 136 (844: 100/99)、`behavior` 4 (833: 64/0)、`radius_x/radius_y` 1
    (833: 2/0)。
  - slot1 PipeBug：`type` 209 (805: 7/255)、`delay` 209 (805: 0/1)、
    `behavior` 2 (804: 64/0)、`status/health/state_timer` 1 (1013)、`x/y/page` 1
    (805)、`anim_index/anim_delay` 1 (1014)。
  - slot3 PipeBug：`status` 99 (805: 1/0)、`type` 99 (805: 7/255)、`delay` 99
    (805: 8/1)、`behavior` 3 (804: 64/0)、`health/state_timer/special_attributes`
    1 (805)、`anim_index/anim_delay` 1 (904)。
- 根因分类（均属 Task 8 全敌人 AI / 载入窗 1 拍相位的范围，不是 placement 夹具
  语义问题）：
  1. 敌人出生初始化字段：Crawler/Rio 的 `anim_frame/anim_index/anim_delay/
     behavior/movement_instruction/radius` 在放置载房的 `load_records_into_pool`
     路径下未按原版初始化（modern 常为 0/1）；`crawler.rs` 的 resting 出口用
     `update_enemy_anim(...,3)`，原版 area 0 该处为 8（`prg7_engine.asm:6661
     UpdateEnemyAnim` / `:11284 InitEnRestingAnimIndex`），`Crawler` 激活时序也差
     ~16 拍（oracle f804 已 active 2，modern f819 仍 resting 1）。
  2. `PipeBugHole` 洞尝试生敌被拒绝时的 `type 7 / type 255` 残留语义（`003`-`004`
     等）；本场景 21-slice 输入下 FCEUX f805-1012 status 0 且 type 7/255 交替，
     modern 旧实现 f806 即 Resting（半径修复后已一致到 f1013 才 Resting，但槽残留
     字段仍有差）。
  3. 载入窗/pan 1 拍相位（已知差 1）放大到敌人槽与 `enemy.explosions`
     （f921..949）、`world.scroll_x`（f805..931、f1162 单帧）。
- 影响：M2 场景行为 `frame_compare` 报 fail(diverge)（仅 enemy.slots），玩家/事件
  对拍一致；矩阵 M2/M11/P2 行如实保留该差，待 Task 8 收敛。`enemy.slots` 的完整
  32 字段编码见 `crates/game-contract/src/observer.rs:90-120`。

## 已修行为差：M2 击杀/接触（2026-12-27）

- 场景 `place-room-21-enemy-slice`（v4）在页对齐+PipeBugHole 半径+雕像瓦修复后，
  玩家字段与事件 800..1250 与 FCEUX 全一致：f921 Crawler 槽5 移除（regular beam
  两次命中 f912/f920，is_hit=48）、f950 PipeBug 槽1 移除（f949 命中 is_hit=32）
  与 f951 从洞 (80,200) 重生、f1161/f1239 `player_damaged`（health 544/320）。
- regular-beam 击杀走 `EnemyCompleteDeath@SkipChunkyExplosion`（`prg7_engine.asm`
  07:DCFC，status→5 Pickup 或直接移除），不会触发 `enemy_killed` 事件
  （`oracle_adapter.py:399` 只认 status 3 Explode）——既有引擎/观察者语义，非 bug。
- v3 尝试（placed (200,145) 连射 up+b）曾暴露 knockback 1-2 拍/1-2px 差（f978 起
  position/projectile 差），原因是受击方/敌人在页 0 与页 1 交错时被命中路径不同；
  v4 改放在同页 (200,145) 面向左连射后 player/projectile/health 全一致，无需
  known-gap 吸收。

## 已修行为差：M3–M5 暴露的三项（2026-12-27）

- **变形球半径按动画帧末写回**（`crates/game-rules-nes/src/player.rs`）：`tick_rolling`
  不再无条件 `radius_y = ROLL_HALF_HEIGHT`；`tick_with_room` 末尾（含死亡分支）
  调 `apply_anim_frame_radii`，按 `assets::obj_frame_radius_y(anim_frame)` 写
  `radius_y`（`ObjDrawFrame 07:DE4A` 帧末写 radiusY/radiusX，FrameNone 帧不写）。
  原版入球后 `SamusRoll 07:D0E1` 每 tick `SetSamusData(2)`，`SamusStand` 设
  `animDelay=4` → f964 取 Run0(15)→f966 Salto0(15)→f968 取 Roll0(8) 帧末才变 8；
  现代旧实现 1 拍即 8，早 7 帧下落（abilities 场景 f965 `player.position_y` 113/114）。
- **Samus 调色板请求（`SelectSamusPalette 07:CB73`）更新点**
  （`crates/game-rules-nes/src/sim.rs`）：intro lock 完成（07:C9DE）、导弹最后一发
  （07:D33E）、SELECT 导弹/光束切换（07:DB17）、道具拾取（07:DBE3）都同步
  `elevators.palette_request = selected_palette_pending(player)`（公式
  `2 + ((missile_mode<<1)|varia_suit)`，suitless 加 0x17）。此前只在换区/电梯更新，
  missile 场景 FCEUX f801/f1080/f1160 palette_pending=4/2/4 而现代不变（Samus 精灵
  调色板差，missile 渲染 222/301 帧有差）。
- **爆炸清槽那拍补画 reset 首帧**（`crates/game-rules-nes/src/projectile.rs` 新增
  `draw_after_clear`、`crates/game-rules-nes/src/weapons.rs`、`crates/game-app/src/view.rs`）：
  `UpdateBulletExplode 07:D5C8` 在 `animFrame==FrameNone` 时清 status=0 但仍
  `jmp DrawBullet`→`UpdateObjAnim` 重取 reset 首帧并画 1 帧 OAM。现代旧实现在
  状态清掉那拍即不画（missile 场景 f974/f1014/f1054/f1129/f1214 5 帧门区爆炸
  差 50px）。修后 missile 渲染 301/301、abilities 401/401 逐像素一致。
- 测试：`crates/game-rules-nes/src/player.rs` `rolling_radius_follows_old_frame_data_lag`
  更新；`sim.rs` `samus_palette_request_follows_intro_and_missile_changes`；
  `weapons.rs` `exploding_projectile_draws_one_frame_after_status_cleared`。

> 【2026-12-28 批次 A 对拍补充】Task 8 批次 A 六场景（`place-room-enemy-{waver,ripper-i-rio,skree,crawler,rio,pipebug}`，provisions f800、pan 结束 f931、`frame_compare` 950..1400）双端均 `fail (diverge)`，首分歧 f921 `enemy.slots`（另 `player.health` f1000 起）。逐槽最佳 shift：Waver slot3/5 −1 对齐、RipperI slot2 −3 对齐、PipeBug slot0 +1 对齐（均 0 差）；Skree/Crawler/Rio 目标槽、PipeBug slot4（同房第二洞）与旧房残留槽在 −8..8 内无对齐 shift。空槽 `behavior` bit6 双端逐帧互反（rio f900 oracle 64 / modern 0，f901 相反）→ modern `enemy_frame_count` 与本场景 NES 奇偶相反（与 known-gap 1/8 合并后的时钟相位差），`half_rate_skip` 控制 resting 延迟递减与动画/移动跳拍，造成逐槽 ±1 拍相位；激活帧差 −5..+1（waver 895/894、ripper 855/850、skree 879/878 与 897/898、crawler slot4 842/841（slot5 残留 805/806）、rio 858/859、pipebug 886/887）。Waver slot3/5、RipperI slot2 与 PipeBug slot0 仅差相位；PipeBug slot4（同房第二洞）、Skree/Crawler/Rio 与残留槽另含初始化字段差（本条前述）。详见 `docs/findings/enemy-ai-coverage.md`「批次 A 对拍结果」；按红线不修载入窗机/FrameCount 时钟，六场景不设 shift。

## 已知差 8：FrameCount($2D) 与现代 `enemy_frame_count` 恒差 +2（M5 渲染暴露）

- 2026-12-27，M5 场景 `place-room-27-pickup-slice` 渲染差异定位：f1000 的 Samus
  区域色差其实是能量罐道具球叠在手臂上——FCEUX OAM attr 显示道具精灵
  `attr&3 = (FrameCount>>1)&3`（`UpdateAllPowerUps 07:DB37`：`lda FrameCount;
  lsr; and #$03; ora #$80; sta ObjectCntrl`），而 `prnsim item_palette` 用
  `enemy_frame_count>>1&3`。FCEUX 道具 palette f1000=3（米黄）、f1002=0、f1004=1；
  现代 f1000=0（橙）、f1002=1、f1004=2 → 现代快 2 帧。Samus 本体 OAM attr
  `0x20/0x60` → palette 0，双端一致，非 Samus 调色板 bug。
- 逐帧 `$2D` 对比（临时探针 `/tmp/probe-pal2/oracle4/raw/oracle.raw.jsonl` 53 字段；
  现代临时 example 打印 `enemy_frame_count`/`drawn_frame_count`）：
  - FCEUX：f1-14=255、f15=0、f16-18=0、f19=1、f20=2 → 首次 INC 在 **f15**；
    f310-312 保持 35（START→Game 过渡不增 3 帧）；f800=1、f801=2、f802-803=2、
    f804=3、f805=4、f806=5；f1000=199。
  - 现代：f1-16=255、f17=0、f18=1、f19=2 → 首次 INC 在 **f17**（`sim.rs:1188`
    `enemy_clock_boot_frames` 注释“f1..f16 未迭代”与探针矛盾）；f310-312 增
    （36/37/38）；f802-805=6、f806=7；f1000=201。
  - 增量不一致仅 8 帧：f15（NES 255→0）、f17/f18（现代 255→0→1）、f310/f311/f312
    （NES 不增、现代增）、f804/f805（NES 增、现代不增）。→ f18 起现代 = 原版 +2
    恒定（995 帧；`enemy_frame_count` f1000 现代 201 / NES 199）。
  - 影响：所有以 FrameCount 驱动的原版行为（道具球调色板 `(FrameCount>>1)&3`、
    雕像素 blink、敌人 `FrameCount` 派生的闪烁/计时）在现代快 2 帧（动画相位差）；
    本 Task 4 三场景 `frame_compare`（'watch 字段未含 FC）与行为事件均 match，
    仅 pickup 渲染差暴露。**修复需改动 boot 首次 INC 拍、START 过渡 hold 与载入窗
    hold 相位（f802-805，计划红线：不改载入窗机长度/末冻拍语义）** → 登记，不在
    Task 4 修；建议归 Task 5/8 或单列任务（需先补 FCEUX 在无任何输入下 boot/START
    时序证据并改对应现代时钟初始化，评估全量场景影响）。
- 渲染残余（pickup 151/151 帧差，f1000 438px bbox[28,6,163,209]）：除 2 帧道具
  调色板相位外，还有 Rio/Crawler 敌翼动画（`enemy.slots` Task 8 known-gap 7）与
  道具/敌精灵动画帧差；不属 placement provision 语义。

## 已知差 9：房间载入属性写阶段 `RoomNumber($005A)` 暂态值（M6 暴露）

- 2026-12-27，M6 场景 `s2-s2-door` 加 `frame_compare 1300..1484` 后，唯一分歧是
  `world.room` 三帧：f1326 oracle=241、f1327 oracle=241、f1328 oracle=243，而
  modern f1326=24、f1327 起=255；其余 14 个观测字段（position/action/scroll/map/
  door_entry_status/door_scroll_status/health/facing/flow.mode）与 checkpoints 全一致。
- 根因（A 级 asm）：NES `RoomNumber`（`$005A`）在 `SetupRoom` 数据流与属性表命令链中
  被复用作暂存：`DrawRoom 07:EAAA` 读 0xFE 占位写 `RoomNumber`（`prg7_engine.asm:8824`）、
  `EndOfRoom` 写 `#0xF0` 后经 `AttribTableWrite 07:EA13`（:8673）`inc RoomNumber`
  逐行走 row（0xF0→0xF1→…），`RoomFinished` 写 `#0xFF`（:8687）；
  `SetupRoom 07:EA2B`（:8694）按 `RoomNumber` 分派。现代已在
  `crates/game-rules-nes/src/room.rs:530 setup_room_step` 建模该命令链与 `next_room_number`
  （测试 `:760-810`），但 `world.room` 的观测投影保持“语义房间号”（24 → 255），
  不暴露 NES 复用 `$005A` 的 0xF1/0xF3 中间字节。
- 影响：`world.room` 在房间载入（换房/过门后 SetupRoom）的 2–3 帧暂态差；不改变
  房间内容装载、行为/滚动/玩家字段。场景处理：`s2-s2-door` 的 `notes` 注明该
  口径，`frame_compare` 窗口含此暂态（记录 diverge 来源=known-gap 9），
  checkpoints 仍避开中间值；不改阈值、不加宽、不用 shift 掩盖。
- 证据/复现：`analysis/contract/exp-task5/s2-s2-door/{oracle.jsonl,impl.jsonl}`
  f1320-1340；复跑命令 `python3 tools/contract/run.py run s2-s2-door --kernel
  modern --build dev --data-dir analysis/contract/exp-task5/data --bin
  target/release/game-contract --runs 1`。

## 已知差 10：电梯转场 1 帧相位与平台奇偶帧渲染（M7 暴露）

- 2026-12-27，M7 场景 `place-room-elevator-slice`（area0 room11 map(22,11)
  → area1 Norfair，真实电梯房）取证：放置到梯顶 (128,109)、hold 1000-2100 down。
- 行为：FCEUX f1009 触发（电梯 `status` 1→2、`player.action=elevator`、
  y=112；事件 `game_mode_changed` 等），现代同帧触发（`player_is_on_top`
  用物理前坐标 + 电梯半径 `$04/$10` = 4/16，`common_sprite_data.asm:1070`；
  `SamusCollisionWithSolidEntities 07:D976` 站顶实体支撑已移植到
  `crates/game-rules-nes/src/player.rs` `standing_on_elevator`）。**转场段
  f1031–1549 仍有统一 1 帧相位差**：NES 在 f1031 滚动越界进入新屏（
  `SetupRoom` 同步装载多帧、NMI 中途采样：oracle room 240..244 中间值、
  f1031 只滚不增 y），现代载入窗（`RoomLoadWindow` 固定 pre_freeze+2 拍）
  在 f1031 同拍完成滚动+位移，此后 y/scroll_y 恒差 1 帧（约 2px）；
  `world.area` 切换 oracle f1274 / modern f1275（late by 1）。到站后
  稳态 f1550–2600 14 个观测字段逐帧一致（y=113 standing、scroll_y=0、
  map_y=13、x=128、area=1、door_entry_status=5）。场景登记采用稳态窗口
  `frame_compare 1550..2400`、`shot_range 1550..1650`，not shift、不改
  载入窗窗长。
- 渲染：`render_compare` 1550..1650 共 101 帧 0 一致 / 101 差，每帧
  234px `bbox=[112,119,143,126]` = 电梯平台精灵（缺/多）。逐帧非黑像素：
  oracle 偶数帧 14、奇数帧 248；modern 偶数帧 248、奇数帧 14 → **平台
  奇偶相位反相**。NES `ElevatorIdle` 末 `DrawElevator 07:D806`：
  `lda FrameCount; lsr; bcc RTS_X098`（仅奇数 FrameCount 画电梯）。现代
  `crates/game-render-nes/src/scene.rs elevator_sprites` 以
  `view.draw_frame_count & 1 == 1` 判定；`draw_frame_count` 与 NES
  `FrameCount` 在转场后奇偶反相（源于已知差 8 的 FrameCount 增量差异 +
  本场景转场相位）。**不在本 Task 改 draw_frame_count 语义**（同时影响
  道具球调色板 `(FrameCount>>1)&3`、雕像素 blink 等），登记 known-gap；
  后续修正 FrameCount 时钟（已知差 8）时一并复验。
- 行为已知差残余（转场段，不进 frame_compare 窗口）：f1031 y 132 vs 133
  起 1 帧相位、area 切换 f1274 vs f1275、map_y/scroll_y 随之 1 帧差、
  `player.action` 6 帧（转场末 standing/elevator 切换拍）。证据：
  `analysis/contract/exp-task5/{elev-oracle,place-room-elevator-slice/impl2}.jsonl`
  与 `probe-elev` raw（`system.*` 字段）。

- 【2026-12-28 补注】Samus 乘梯站姿修复（`docs/findings/elevator-samus-pose.md`、`935a49d1`/`2c5f6908`）后，Samus 隔帧隐藏使用 `sim.drawn_frame_count()`（与平台 `elevator_sprites` 的 `view.draw_frame_count` 同源），故在本条记录的反相场景中 Samus 与平台会一起反相；Samus 自身奇偶逻辑与 NES `SamusElevator 07:D423` 一致（非 FadeOut/FadeIn 相位仅奇数帧画）。平台侧 status 5/7 语义（status 5 每帧画、6 不画、7 奇数画）与 Samus 触发/到站拍 OAM 边界、FadeOut/FadeIn 乘客动画未移植仍为残留缺口（见该 findings 文档 §残留已知差）。

## 已知差 11：Kraid Boss AI / 弹体行为时序（M8 暴露，Task 8 范围）

- 2026-12-27，M8 场景 `place-room-kraid-slice`（area2 room29 map(26,3)，Boss 房；
  槽0 Kraid type8 special_attributes=64 x92/y152，1 红门 Right）取证：provisions
  frame800 `area=2/room=29/map_x=26/map_y=3/player_x=128/player_y=161/direction=2`
  + `missiles=40/max_missiles=40/missile_mode=1/health=300`；输入 `press 850 left`
  + `press_every 12 900-1700 b`。双端对拍（`analysis/contract/place-room-kraid-slice/
  {oracle.jsonl,impl.jsonl}`）：
  - 跨区 pan：`world.scroll_x` 首差 f802（oracle 2 vs modern 3；oracle f807 起才滚，
    modern f802 起），f850 差 84 vs 92（8px ≈4 tick）——属**已知差 6**（跨区 BankInit
    GFX 使 NES pan 延迟 4–5 tick），与既有 `place-room-area1-slice` 场景的 f850
    84 vs 92 一致，不是已知差 1（同区 1 tick）。场景 `frame_compare` 窗口从 850
    开始，故 report 的 `first_divergence` 记为 f850（窗口内首点）。
  - `world.map_x` 首次差 f940（oracle 27 vs modern 26）；f961 起双端 scroll_x=0。
  - `enemy.slots` 首差 f805（oracle 槽0 空，modern 槽0 已加载 Kraid；槽 4/5 双方同为残留）；
    **f851 起 Kraid 槽0 自身差**：oracle `behavior/delay/anim_delay` = 0/16/0（待机）
    vs modern 24/15/8（活跃循环）；f860 为 oracle 24/15/8 vs modern 90/13/4；oracle f855 首次写 `behavior=64`，f856 回到 `24/15/8`，
    f861 起 `90`/`26` 交替。随后 Lint/Nail 副槽（type9/10）状态与轨道也差
    → 现代 `crates/game-rules-nes/src/enemies/boss.rs kraid_ai` 有实现，但风险/行为计数节奏
    与原版不一致（Task 8 全敌人 AI / M11；不属 Task 6 范围）。
  - 首差帧：`player.projectile_0` f902（oracle missile / modern exploding）、
    `player.missiles` f912（39 vs 38）、`player.health` f918（768 vs 256；oracle
    768→256 在 f945）、`player.position_x/y` f919、`player.action` f1042
    （standing vs dead）、`flow.mode` f1167（game vs title）。
  - 4 个事件检查全部 diverge：`game_mode_changed` oracle [351,1213] vs modern
    [351,1167]；`player_damaged` oracle [352,945,1088] vs modern [352,918,1042]；
    `player_shot` 与 `player_missile_fired` oracle [900,924,948,972,1045,1068]
    vs modern [900,912,924,936,984,1008,1032]。差异为上述 pan/敌人/接触/死亡级联。
  - 渲染（`render_compare` 850..950）：101/101 帧全差（全屏 bbox，8px 跨区滚动相位
    = 已知差 6）；场景登记 fail(diverge) 事实，不调阈值/不加宽/不用 shift。
  - 复跑：`python3 tools/contract/run.py run place-room-kraid-slice --kernel modern
    --build dev --runs 1 --bin target/release/game-contract --contract-shots
    analysis/contract/place-room-kraid-slice/shots`。

## 已知差 12：玩家岩浆伤害相位（M15 暴露，归因已知差 8）

- 现象：`place-room-10-lava-slice` / `place-room-10-varia-slice` 双端行为 fail(diverge)，首分歧 `world.scroll_x` f957（oracle 255 vs modern 254，pan 1 帧相位，已知差 1/6）；**`player.health` 相位错位 3 帧**（无 Varia：oracle 首降 f973 768→659，modern f970；Varia：oracle f974 768→663，modern f971；死亡帧 oracle f1134 vs modern f1131）。
- 根因（部分证实）：岩浆伤害 `LavaAndMoveCheck 07:E269` 的节奏条件 `(FrameCount>>1)&3==0`（无 Varia 每 8 帧两次、有 Varia 仅奇数 FrameCount 一次）依赖 `FrameCount($2D)`；现代 `enemy_frame_count` 恒为 NES+2（known-gap 8）。**+2 单独解释不了 3 帧错位**（疑 provision/pan 相位 +1 或玩家 `frame_count` 同步点差 1 帧；待采 `$002D` 实测后修正本条）。
- 另：lava 场景 exploding 段 oracle f1159 持续到采集结束（f1400，≥242 帧）而 modern f1155–f1228 回 standing（73 帧） —— 死亡动画时长口径差异，引 `docs/findings/stage5-slice5-flow-narrative.md` §（原记「oracle 73 vs modern 40」不准，非已知差 5 的逐帧渲染 1 拍相位）。
- 证据：`analysis/contract/place-room-10-lava-slice/{oracle.jsonl,impl.jsonl,report.json}`、`analysis/contract/place-room-10-varia-slice/...`；已知差 8；`refs/m1disasm/SRC/prg7_engine.asm:7116`（LavaAndMoveCheck 07:E269）；岩浆实现提交 22804c6e。
- 处置：按 m11771/红线不改载入窗机长度/末冻拍、不调阈值/不用 shift 掩盖 → 登记为 known-gap 12（归因 8 + 待查 1 帧）；待未来单独「FrameCount 对齐」任务处理（与 known-gap 8 同批）。

## 已知差 13：受击击退向左滚屏起拍 1 帧相位（M12 暴露）

- 现象：`place-room-21-vjump-slice` 中 f1207 被敌接触受伤（health 320→96，进入 i-frame）；
  f1208-1209 双端 `world.scroll_x` / `player.position_x` 差 1 帧（f1208 仅 scroll_x 差：oracle 255 vs modern 254，position_x 双端=92；f1209 scroll_x 255 vs 254 且 position_x 92 vs 90；f1210 起一致）。f1210 起重新一致（f1210-1300 除已登记项无差）。
- 归因（假设）：受击 i-frame 击退向左 + 屏幕左缘（ScrX<113）触发 `ScrollLeft`，现代
  在 `try_move_left` 逐像素里 `on_left_pixel` 先于 `position.x` 写回（挂起像素
  `load_deferred_horz_px` 机制），与 NES `MoveSamusLeft 07:E626` 的 ScrX/滚动/dec x 顺序
  在新房间载入拍（map_x 15）上错开 1 帧；待对齐用例后专门修（不属 known-gap 8）。
- 处置：M12 场景 `frame_compare` 窗口取 1000..1200（本差在窗口外，窗口内 match）、
  `checkpoints` 不含 1208-1209；按红线不调阈值/不用 shift 掩盖 → 登记 known-gap 13。
- 证据：`analysis/contract/place-room-21-vjump-slice/{oracle.jsonl,impl.jsonl}`；
  `refs/m1disasm/SRC/prg7_engine.asm:7864-7907`（MoveSamusLeft）；`crates/game-rules-nes/src/player.rs:2168-2208`。

## 已修行为差：门开场动画（M13/M14，2026-12-27）

`place-room-10-red-door-slice` 渲染逐帧对拍（verifier-task10 P1）暴露现代门开场动画与
NES 不一致：f1087（HP 归零那拍）oracle 不画门而 modern 画；f1094–1101 现代提前一帧
换帧/隐藏。根因（A 级）：`refs/m1disasm/SRC/areas_common.asm:1480-1515 UpdateDoor_Closed
（$8BD5，bank1 镜像 `01:8BD5`）` HP 归零分支 `:1501-1515` 注释「(BUG! there is no
call to DrawDoor, so the door isn't drawn on this frame)」；`UpdateDoor_Open 07:8C01`
（`areas_common.asm:1517`）首拍全开（hp==0x50）置 status=0 后 `beq GotoDrawDoor`
（`areas_common.asm:1569`，`$8C55`）仍调 DrawDoor 一帧；`prg7_engine.asm:5837-5866
UpdateObjAnim 07:DC8F`：delay 非 0 递减，为 0 时重设 6 拍并从 `animIndex` 查
`ObjectAnimIndexTbl`（`common_sprite_data.asm:101-115`：41/42=DoorClosed(49)、
43=DoorOpenClose(51)、44=FrameNone(0xF7)、45=FrameEnd；46/47=DoorOpenClose、
48=DoorClosed、49=FrameEnd），读到 0xFF 走 resetIndex 重读，否则写 `animFrame`
并 `animIndex += 1`。现代原先以单个 `anim_base`（reset 语义）充当显示帧并在
显示前递增，且只按 `phase != 0` 绘制。

已按 NES 语义改 `crates/game-rules-nes/src/door.rs`：`DoorRuntime` 拆出
`anim_reset`/`anim_index`/`anim_delay`/`anim_frame`/`drawn`；`draw_door` 置
`drawn=true` 并调用 `update_obj_anim`（逐字节查表，0xFF 回 `anim_reset`）；
`update_all` 每 tick 清 `drawn=false`；HP0 拍**不改** `anim_frame`（保持闭门帧 49）
且不设 drawn；status=0 当拍仍 `drawn=true`；`DoorView` 传 `anim_frame`/`drawn`，
`crates/game-render-nes/src/scene.rs door_sprites` 按 `drawn` 过滤并显式跳过
`0xF7/0xFF`（`FrameNone` 的帧指针 $FD44 越界，仅靠首字节 255 解码空）。
回归：`cargo test --workspace --locked` 全绿（game-rules-nes 600）；红门渲染重采
940..1300：f1087–1101 双端 0 差，229/361 一致、132 差为门滚/换屏 1 拍渲染相位
（known-gap 5）。新增单测 `opening_door_follows_nes_anim_table_and_hp_zero_tick_is_not_drawn`。

## 已知差 14：雕像场景 FrameCount 相位（雕像闪烁 1 帧 + 桥块复原动画 3 帧；M14 暴露）

- 场景：`place-room-statue-slice`（`cases/place-room-statue-slice.txt`；provisions
  frame800 room=43/map(4,2)/player(120,81)/direction=2/kraid_status=1/ridley_status=2、
  frame1000 door_entry_status=0；observe 20 字段含 `world.kraid_status/ridley_status/bridge_spawned`）。
  行为 `frame_compare` 960..1400：**pass (match)**（f1006 Kraid 1→130、f1056 Ridley 2→130 +
  `bridge_spawned` 0→1 双端一致）。
- 渲染（`render_compare.py analysis/contract/place-room-statue-slice/shots place-room-statue-slice
  --from-frame 960 --to-frame 1400 ...`）：441 帧 289 一致 / 152 差，**全部为 FrameCount 相位差**：
  1. f960..1055（96 帧）雕像差异，按帧分布：f960..989 每帧 593px bbox[96,32,146,103]
     （两座闪烁雕像精灵）；f990 612px；f991..1005 597~696px（雕像升起动画）；
     f1006..1039 246~275px bbox[96,32,111,71]（仅 Ridley 在闪，Kraid 已达 0x82）；
     f1040 252px；f1041..1055 266~464px（雕像差异区）+ HUD「EN」标签精灵 x=24..46,y=26..33
     7~98px（雕像精灵叠加触发 NES 8 sprites/scanline 溢出，HUD 随闪烁奇偶变化；f960..1040 无
     HUD 差、f1056 后两像每帧都画 HUD 一致——次生效应，非第二个移植 bug）。oracle `o960==o962`、
     `o961!=o960`，modern 同；且 `o960==i961`、`o961==i960` → 现代渲染拍相对 oracle 提前 1 帧，
     非奇偶逻辑错（`crates/game-render-nes/src/scene.rs:744` 与 NES `UpdateStatue 07:DA1A`
     `lda FrameCount; lsr; bcc RTS` 等价）。
  2. f1061..1123 桥 8 块 TileBlast 复原动画：每块 66/96/126/166/167 px（bbox 16×16 该块范围，
     x=80..207 逐块推进），相位差 3 帧（现代早 3 帧）；实心完成帧一致，f1124..1400 **0 差**。
     动画序列本身与 NES 一致（07 `$9E/$9F` → 06 `$9C/$9D` → 01 `$80..$83`，每 2 帧一帧）；
     之前现代「桥生成拍立即整桥铺实心」的移植缺口已修（见 `statues.rs`/`tile_blast.rs` 改动）。
- 根因（A 级，探针实测）：现代 `enemy_frame_count` 在放置场景逻辑拍 = NES `FrameCount`（逻辑值
  = 观测值−1）**+3（奇数）**——`/tmp/probe-statue`（临时把 `system.frame_count` 映射 `0x002D`：
  f960 NES 观测 158 / modern `enemy_frame_count`=161 / `drawn_frame_count`=160；f1056 NES 254 /
  modern 1 / 0；f805 起稳定（f805 modern=6/NES=3，f806=7/4））。+3 = known-gap 8 的固有 +2（boot 首 INC、START 过渡帧）+
  placement pan 载入窗 1 帧（known-gap 1/6 同源）。后果：`draw_frame_count`（=enemy−1）奇偶与
  NES 逻辑 FrameCount 相反 → 雕像闪烁反相；`TileBlast` `WaitToRespawn` 用 `enemy_frame_count & 3`
  → 日常量相位提前 3 帧。
- 处置：按 m11771/红线不改 `draw_frame_count` 语义、不改载入窗/阈值/白名单/不用 shift 掩盖 →
  登记 known-gap 14（归因 known-gap 8/1），待未来「FrameCount 对齐」任务一并处理；M14 渲染
  验收按本条目豁免这两个相位差。雕像场景 notes 已说明。Bridge 行为（桥块生成/实体/复原）已
  按 NES 语义修复并单测（`tile_blast.rs:bridge_spawn_fills_eight_await_respawn_slots_like_nes`、
  `bridge_blasts_respawn_progressively_and_write_bridge_tiles`、`sim.rs:task5_bridge_application_and_boss_respawn_gate`）。
- 证据：`analysis/contract/place-room-statue-slice/{oracle.jsonl,impl.jsonl,render.json,render-cmp/}`；
  `refs/m1disasm/SRC/prg7_engine.asm:5416-5462`（`UpdateAllStatues_Bridge 07:DADA`）、
  `:5289-5322`（`UpdateStatue_Raise 07:DA3D`，raise 写指令在 5313-5319）、`:12830-13129`（TileBlast）、`:2499-2511`（UpdateWorld 相位顺序）；
  `refs/m1disasm/SRC/prg1_brinstar.asm:925-983`（VRAM 串 01/06/07）、`:207`（`inc FrameCount`）。

## 已知差 15：门挡按名表页（放置 pan 方向）与门滚换图条件（M14 最终路径探针，2026-12-28）

- 现象（oracle v18/v19，`/tmp/route-oracle18`、`/tmp/route-oracle19`；FCEUX 实测）：放置夹具
  `Sim::place_room` 的 pan 恒以 ScrollDir=right 开屏（`DoorEntryStatus=1` 门滚屏 2px/帧），
  本房间的门挡字节落在 `ScrollBlockOnNameTable3[(PPUCTRL_ZP ^ ScrollDir) ^ 1]`（`nt`=`GetNameTableAtScrollDir` 的门所在名表页）→ 滚动检查读的是
  `ScrollBlockOnNameTable3[(PPUCTRL_ZP&1)^1]`（当前显示页的反页）。oracle18 实测 f804 后
  `scroll_block_nt3=3`（左蓝门 bit1 + 右红门 bit2）、`nt0=0`、`ppuctrl=0x90` → 左滚读页 nt0
  不挡：v19 从 room 39 左走时 f1109 触发 `ScrollLeft` 边界分支**直接载入左邻 room 43**
  （map_x 5→4、scroll_x=255，`world.room`=43，随后 240/241/254 为载入中间值；242→243→244→255 出现在 f2402-2406），而不是走到房间门洞触发 `SamusEnterDoor`。
- 机制（A/B 级，`refs/m1disasm/SRC/prg7_engine.asm`）：`GetNameTableAtScrollDir 07:EB85`
  = `(PPUCTRL_ZP ^ ScrollDir) & 1`；`SpawnDoorRoutine 07:EB92` 用
  `ScrollBlockOnNameTable3[nt ^ 1] |= DoorScrollBlocks[side]`（right=$02、left=$01）；
  `GetRoomNum 07:E720` 用 `OnNameTable0 07:EC93`（Y=(PPUCTRL_ZP^1)&1）读
  `ScrollBlockOnNameTable3,y`；`DeleteOffscreenRoomSprites 07:EC9B` 装载时
  `UpdateDoorData` 两页 `&= (ScrollDir-1)^3` + `EraseScrollBlockOnNameTableAtScrollDir` 清目标页；
  `SamusEnterDoor 07:8B13` 清 `(PPUCTRL_ZP^1)&1` 读页索引的门挡（与 `GetRoomNum` 同一页，不是当前显示页）。
  写索引=`(PPUCTRL^ScrollDir^1)&1`、读索引=`(PPUCTRL^1)&1`，两者相等 iff ScrollDir∈{0 up, 2 left}。
  → **ScrollDir=left(2)/up(0) 时门挡落读页（阻挡），right(3)/down(1) 时门挡落非读页（不挡）**（A 级代码，与 oracle18 实测一致）。
- 门滚换图条件（A 级，oracle M13 红门对照 `analysis/contract/place-room-10-red-door-slice/oracle.jsonl`）：
  f1149 `entering_door` entry=129（0x81，右门）x=238 → f1167 entry=1 x=255 scroll_x=0 →
  **f1168 map_x 15→16**（`ScrollDoor` entry=1 → `ScrollRight` 在 scroll_x==0 时
  `inc MapPosX; GetRoomNum` 成功 → `ToggleNameTable` → `inc ScrollX`）→ f1169+ scroll_x
  1→254（+2/帧）。v19 左门 `entering_door` entry=130（0x82）在 **scroll_x=244** 起步：
  `ScrollLeft` 逐帧递减到 0 时 `ScrollDoor` 已走 `ScrollX==0` → `DoOneDoorScroll` 置 entry=5，
  不再进边界分支 → **map_x 仍 4、未进 room 44**（f2550 entry=5 scroll_x=0 x=0；f2585 起下落（f2585 y=114，f3100 到 y=193；继续按住 down 时 f3112-3200 到 y=200）；f2585 起 `world.room`=255，
  「room 43」指 map(4,2) 对应的 0x2B 房号，不是 `world.room`）。→ 门滚换图要求进入门时 camera scroll_x=0
  （真机门挡阻挡边界载房，玩家才能走到门瓦；放置 pan 方向 right 使门挡落错页，复现不了）。
- 电梯 hi 页/销毁（A 级，oracle v23 `route-oracle23`；B 级推断真机存活）：`SpawnElevatorRoutine
  07:EC09` 置 `Elevator.hi = GetNameTableAtScrollDir`；放置 pan（right）进 room 44 时
  hi=(PPUCTRL^3)&1，下行 `ScrollDown` 目标页=(PPUCTRL^1)&1 与之相同 → f986 `ScrollDown`
  进 (3,3)=Room01 同帧 `world.elevator_status` 3→0（f985=3、f986=0）（`DeleteOffscreenRoomSprites 07:EC9B`
  `tya; sec; sbc Elevator.hi; bne; sta Elevator.status`），Samus.y 133 冻结。真机经左蓝门
  （ScrollDir=left）进门时 hi=(PPUCTRL^2)&1 与向下目标页 (PPUCTRL^1)&1 奇偶相反，电梯
  理论上保留（待门路径实测）。
- 到达房号（已实测，v28 门路径 oracle `/tmp/route-oracle28/oracle.jsonl` + raw）：门进路径
  room 43（pan 完成、f940 `door_entry_status=0` 生成桥）→ morph 滚平台下 → 左蓝门（shutter
  打开后走入）→ `SamusEnterDoor`（entry=0x82、dscr=2）→ f1479 `map_x 4→3`、`scroll_x 255`
  （room 44 载入，`$005A` f1479=44）→ ScrollDir=Left、电梯存活（hi=(P^2)&1 与向下目标页
  奇偶相反）→ 到 x=128 按 down → f1800 电梯启动 → f1822 `map_y 2→3`（`$005A`=240，Room01）
  → f2065 area 0→3（`ElevatorD8BF`，电梯 status 6，map 仍 (3,3)）→ status 7 fade-in → status 8
  `ElevatorMove` 中第二个 `ScrollDown`：f2095 `map_y 3→4` 时 `GetRoomNum` 读全局 WorldMapRAM
  （`prg7_engine.asm:8046-8082`）得 (3,4)=0x0E（`$005A`=14），`SetupRoom 07:EA2B` 按 area 3 的
  RoomPtrTable 载入 **Room0E** → f2337 到站 standing (128,112)、area 3、map(3,4)（电梯
  status 9→1）。注：`$005A`=240(f1822) 是 known-gap 9 的 EndOfRoom 载入暂态、不是房号；
  Room01 依据是 WorldMap (3,3)=0x01（`prg0_title.asm:5118-5149`）。→ **到达房确认是 Room0E**；
  `ElevatorD8BF` 不调 `AreaInit/MoreInit`（`InitBank3 07:C590` 主体 `:1449-1460` + MetroidData
  表 `:1465-1469` 写 `$77F0-$77FD`），Room0E 由「换区后继续竖滚（status 8 ElevatorMove 的
  ScrollDown）」载入，不是 `AreaInit→AreaMapPos` 重定位。
  `docs/spec/tourian-gate.md` §0.5/§4.3 已按此原地更正。
- 处置：sim 侧已修 `switch_area` 按 NES 语义只换区不重载房间（`9d59ad0f`，verifier-switch-area
  pass）、`vertical_room_centered` 清双页门挡（`5265707d`，verifier-sim-fixes P1）；
  本条 quirk 归 known-gap 15，scope = placement/probe；不改夹具语义、不改门挡/载入窗阈值。
  正式 `place-room-tourian-route-slice` 场景（v28 输入：放置 room 43 + f940 entry=0 → 桥 →
  morph → 左蓝门 → 电梯 → Tourian Room0E）已落盘：双端行为 compare 2361..3600 逐帧 match
  （21 字段），f800..1479 亦 match；转场段 f1480–2360 有相位差（见已知差 16）：门滚启动后的载入窗相位 1 帧（f1480
  oracle scroll_x=254 / modern 255，f1482 起 modern 恒落后 1 帧；f1608 起 door_entry_status/
  position_x 差 1）；f1822 竖滚起始 position_y/scroll_y 相位 1 帧；换区后第二个竖滚/到站相位
  **7 帧**（map_y 3→4 oracle f2095 / modern f2088，到站 oracle f2337 / modern f2330；换区
  f2065 / f2066）；f2361 起恢复一致。矩阵 M14「最终路径」状态已更新。

## 已知差 16：Tourian 入口链转场段相位差（门滚载入窗 1 帧、竖滚 1 帧、换区后第二段竖滚/到站 7 帧）（M14 最终路径暴露，2026-12-28）

- 场景 `place-room-tourian-route-slice`（`frame_compare 2361..3600` 逐帧 match、f800..1479 亦 match）
  的转场段 f1480..2360 存在相位差，逐帧读数（`analysis/contract/place-room-tourian-route-slice/{oracle,impl}.jsonl`，
  可复现：`python3 tools/contract/run.py run place-room-tourian-route-slice --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1 --contract-shots $PWD/analysis/contract/place-room-tourian-route-slice/shots`）：
  - 门滚启动后的载入窗相位 1 帧：f1480 oracle `scroll_x`=254 / modern 255；f1482 起 modern 恒落后 1 帧；
    f1608 oracle `door_entry_status`=5/position_x=0 vs modern 2/1（f1609 起一致）。
  - 竖滚起始相位 1 帧：f1822 `map_y 2→3`，`position_y`/`scroll_y` 现代 133/0 vs oracle 132/1（f1824 现代 133/1）。
  - 换区后第二段竖滚/到站相位 **7 帧**：换区 area 0→3 oracle f2065 / modern f2066；`map_y 3→4` oracle f2095 /
    modern f2088；到站 standing oracle f2337 / modern f2330。
- 归因：载入窗/冻结机长度（已知差 1 的 pan 1 拍、known-gap 10 的 M7 电梯转场 1 帧同族）+ 竖滚期间 modern
  的载入窗多冻结拍；按用户 2026-12-26 红线（载入窗逐帧冻结不再投入）登记不修。
- 范围：只影响 Toiuan 入口链转场段（f1480–2360）的逐帧 `frame_compare`；稳态段 f2361..3600 与行为前段
  f800..1479 逐帧一致，checkpoints（800/940/1100/1300/1400/2500/2700/2900/3100/3300/3500）全部 match。
- 处置：场景 `frame_compare` 用稳态窗 2361..3600；矩阵 M14 行与场景 notes 指向本条；不改载入窗机
  长度/末冻拍语义。

## 已知差 17：结局链时序相位——TitleRoutine 排入/EndGame 入口 FrameCount 冻结 12 帧、1 帧切换相位、ending_kind 14 帧（M10 结局暴露，2026-12-28）

- 场景 `place-room-ending-slice`（area3 room0x0E map(1,3) (128,112) dir2；hold up 1000-3000；10000 帧；
  18 字段；无 `frame_compare`）双端 `fail(diverge)`，首分歧 f1100 `player.position_y` oracle 18 / modern 17。
- 逐段读数（正式产物 `analysis/contract/place-room-ending-slice/`，可复现：`python3 tools/contract/run.py run place-room-ending-slice --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1`）：
  - f802–935：跨区 pan 6 帧（area 夹具 BankInit GFX 帧耗，已知差 6；oracle scroll_x f807=2/f808=3，
    modern f801=2/f802=3；pan 结束 oracle f936=0/entry=5、modern f930=0/entry=5）。
  - f1004–1245：电梯上升 `position_y` 除 f1005 外差 1px（241/242 帧；oracle f1010 y=108 / modern 107；
    f1245 113 / 112；f1004 是 player.action 差、f1005 是 world.scroll_direction 差）
    → 1 帧相位（known-gap 1/10 同族）。
  - f1248/f1249：`flow.at_ending`/`flow.title_routine` 各 1 帧差（modern 早 1 帧：modern f1248
    at_ending=true/title=29，oracle f1249）；`flow.mode` 1 帧差（modern f1249/ending，oracle f1250）；
    对应事件 `ending_reached` oracle f1249 / modern f1248、`game_mode_changed` oracle f1250 / modern f1249。
  - f2451 vs f2465：`flow.ending_kind` 从 0 → 5（oracle f2451 / modern f2465，14 帧）。根因：FCEUX raw
    `$2D FrameCount` 实测（仓库探针 `tools/contract/ending_trace_probe.py`，`--out-dir /tmp/ending-trace`：
    f1248=185、**f1249–f1260 恒 186（冻结 12 帧）**、f1261=187）——两段：
    ① f1250–f1255 是 `ElevatorD8BF`（`prg7_engine.asm:4980-4998`）置 `BankSwitchPending=1`/`TitleRoutine=EndGame`/`inc AtEnding`
    （`$001D` f1249=0→f1250=1）后下一帧 `MainLoop`（`:201`）`CheckBankSwitch` 进入 `InitBank0`
    （`:1376-1394`，`:1380` 置 `GameMode=1`、拷 GFX、`InitTitleGFX` 7 块、NMIOn）；
    ② f1256–f1260 是 EndGame 入口的 `LoadEndGFX`（`refs/m1disasm/SRC/prg0_title.asm:3742-3757`；
    先 `ClearAll` :3743（`prg0_title.asm:2320-2332`，含 WaitNMIPass_），再 `InitEndGFX` :3744
    → `InitGFX6`，`prg7_engine.asm:1487-1490` / `:1642`）阻塞主循环的 `inc FrameCount`（`$0300` 到 f1256
    才变，佐证 f1250–1255 不是 EndGame 段）。
    modern `tick_ending` 每 tick 都 `tick_count += 1`，`ending.advance(self.tick_count as u8, …)`
    在 `(frame_count & 31)==0` 处选 EndingType，与 NES 的 `FrameCount` 相位不齐（已知差 8 族）。
    credits 滚屏 `world.scroll_y` 相位同源：`$FC` 每 4 帧 +1，5 次递增=20 视频帧；f3241 oracle 1 /
    modern 6（modern 自 f3221 已为 1，oracle 0）、f3500 65 / 70、f8580 oracle 135 / modern 136、
    f8581 起均为 136。
- 范围：f1004–1245 与 f1248 起的逐帧字段；checkpoints 800/940/1000 一致；结局链可自然触发
  （f1249 AtEnding=1/TitleRoutine=29、f2451 EndingType=5、credits 滚屏、Restart 段等 START）。
- 处置：按用户 2026-12-28 裁定（m30577「早一帧/晚一帧可忽略，不追求绝对相位一致」）+ 红线不改
  FrameCount 时钟（已知差 8），登记不修；credits `world.scroll_y` 投影已在
  `crates/game-rules-nes/src/sim.rs scroll_y()` 接通（Ending 模式读 `EndingState::scroll_y`，NES 同一 `$FC`）。

## 已知差 18：结局星精灵表拷贝写溢覆盖 Samus 对象槽（`player.action`='other'）（M10 结局暴露，2026-12-28）

- 现象：f1256 起 oracle `player.action`='other'、modern 恒 'elevator'（结局段 f1256–10000 共 8745 帧；
  含 f1004 单帧的 player.action 总计 8746 帧）。
- 根因（A）：`EndGame 00:9AA7`（`refs/m1disasm/SRC/prg0_title.asm:3712-3714`）每帧 `jsr LoadEndStarSprites`
  （`prg0_title.asm:4384-4396`）：`ldy #$00; @loop: lda EndStarDataTable,y; sta SpriteRAM.28,y; iny;
  cpy #$9C; bne @loop`；`SpriteRAM.28 = $0200 + 28*4 = $0270`，0x9C 字节写 `$0270..$030B`，
  越过 `$0200..$02FF` SpriteRAM 覆盖 Objects 槽 0（Samus；每个 Objects 槽 `$10` 字节，
  `constants_ram.asm:866`，前 12 字节 `$0300..$030B` 被覆盖）——`$0300` 被写 0x7C
  （f1256 起 `$0300` 由 9 变 124(0x7C)；FCEUX 写跟踪：`python3 tools/contract/ending_trace_probe.py
  --out-dir /tmp/ending-trace`，`watch300.txt` 里 f1256 起写 PC=9EB2：20 条回调记录 / 10 个不同帧
  （f1256 与 f1262–f1270 各 2 条，f1257–f1261 无记录；全部写记录共 54 条）。
  合同 `player.action` 的 oracle 投影由 `$0300` 语义归一（`data/contract/observation_map.json:474-483`，
  0x7C→'other'）；modern 侧投影在 `crates/game-contract/src/observer.rs:435`（`p.action.contract_name()`）。
- 范围：`player.action` 一个字段（结局段 f1256–10000）；不影响 `ending_kind`/AtEnding 等结算逻辑。
- 处置：modern sim 不建 `$0200` SpriteRAM 字节缓冲，不模拟该越界写；登记 known-gap，Stage B 评估。

## 已知差 19：阶段 0 历史探针的启动瞬态与事件序列差（Task 2 功能覆盖清点，2026-12-28）

- 受影响场景（阶段 0 legacy 探针，非功能验收用例）：`boot-title-start`、`leftwalk`、`jumpledge`、`shootprobe`、`shoot-aim-down`、`input-conflict`、`elev-norf-room-load`、`elev-norfair-transition`、`door-transition`、`password-justin`，以及整片 any% 夹具 `t1-any-6725m`。
- 现象（证据：`docs/findings/presentation-contract-baseline.md` §2.2、`docs/findings/presentation-contract-phase.md` §3/§5、各场景 `analysis/contract/<id>/report.json`）：
  - `room_entered` 两侧事件序列长度/帧号/room 值不同：oracle 侧先出现启动瞬态 room 9（f358）与 room 255（f360），modern 侧首事件 f351（room 255）；此后房间序列普遍相差 1 帧与 room 值差 1。
  - `input-conflict` 实测 pre_roll=16（P=0 标题未就绪吞键、P=20 位移早 4 帧），残余启动瞬态/room 值差仍在。
  - `password-justin`：当前 report 首分歧为 `room_entered` @ f1196（actual f1196 room 255 vs expected f1203/1204/1205 序列），`game_mode_changed` 事件序列 match；阶段 0 基线曾记 `game_mode_changed` oracle f1196 / modern f1192（`presentation-contract-baseline.md:40`，历史读数，非当前 modern report）。
  - `door-transition`：f600 `flow.mode` oracle=title / modern=game。
  - `t1-any-6725m`：整片 any% 28690 帧，当前 report 首分歧为 `game_mode_changed` @ f18（同启动瞬态/事件序列族）；并含 `player_died`/`game_mode` 序列差与 `ending_reached` 双侧缺失（report 未带 `enemy.slots` 观测，不归 known-gap 7）。
  - 另有 `enemy_killed` 事件在两侧均缺失（`killenemy`/`t1-any-6725m` 的 `not_covered`，既有登记缺口）。
- 处置：登记不修（阶段 0 旧探针的既有行为分歧；本轮功能验收不以这些旧探针判定出口）；若需与 modern 对齐，另立「阶段 0 探针事件序列对齐」任务，须先定位启动瞬态再决定是否修。

## 已知差 20：M9 标题屏 1 帧渲染相位与 GameOver/密码屏（Task 2 功能覆盖清点，2026-12-28）

- 标题屏渲染 `s5-title-flow` 窗口 300..400：100/101 一致，仅 f360 13272px（SamusIntro reveal 现代早 1 帧：oracle f361 == modern f360；根因未定位）。
- 密码屏/GameOver 屏：按用户 m22534/m22559 裁定不实现（后续超级银河战士式存档：死亡回最后存档点，不显示 GameOver）；渲染 `s5-password-flow` 61/61 差、`s5-gameover-password` 3390..3420 31/31 差。`s5-password-flow` 恢复态检查点行为 match。
- `s5-gameover-password` 行为 `fail(diverge)`：`player_died` modern f2403 vs oracle f3255（根因及是否由早期任务引入待证，未入仓证）；`Exploding` 动画 modern 40 vs oracle 73 帧仍未收敛。
- 处置：密码/GameOver 屏按用户裁定不实现（不阻塞功能验收出口）；标题 f360 1 帧相位与 `player_died` 时点**待根因定位**（列入 `docs/findings/functional-coverage.md` §3 待修真差清单），不得用 `phase_tolerance` 掩盖（未评估到统一 k）。
