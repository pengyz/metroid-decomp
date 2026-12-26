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
  `crates/game-sim/src/sim.rs:place_room`）：保留开场 SamusIntro 锁、不立即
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

## 已知差 3：截图对照口径（Samus 可见性为原版行为）

> 【2026-12-26 更正】此前把 FCEUX 截图 f1000/1070 未见 Samus 记为“视觉已知差
> （原因待查）”，现证伪为**原版正确行为**：`ObjDrawFrame 07:DE4A → IsObjectVisible
> 07:DFDF` 按 `Samus.hi` 与当前显示页（`PPUCTRL_ZP`）裁剪——夹具注入 pan 后显示页
> 为 1 而 `Samus.hi=0`（`$030C` 夹具写 0，`ToggleNameTable` 不改 `hi`），原版
> 不绘制 Samus。modern 已按同规则裁剪（`PlayerView.name_table_page` +
> `crates/game-present-nes/src/scene.rs` 的 `visible_at`），与 FCEUX 一致。

FCEUX `gui.savescreenshotas` 输出 256×224：实测 800 帧无 HUD/Samus，1000/1070
有 HUD 与敌人、无 Samus（modern 现无 Samus，与原版一致）；modern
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
- **房间 43 对照（无敌人无洞）**：960–1080 共 121 帧逐像素一致（`place-room-43-slice`）；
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
