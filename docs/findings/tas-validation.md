# TAS 对拍验证：差异分类与收敛判定

> 2026-12-24。用户裁定（m68624）：先收敛；目标不是「一次性逐帧对拍通过」，而是**区分应修的逻辑差与无需对齐的偏差**。
> 数据基线：HEAD `3204fcc9`。T1 全片 oracle `/tmp/t7_full_o/oracle.jsonl`（122700 帧，FCEUX 2.2.3）
> vs modern impl `/tmp/t7_full_i7/impl.jsonl`（`capture-impl t7-full --kernel modern`）；
> 5000 前缀 oracle `analysis/contract/t7-5000/oracle.jsonl` vs `/tmp/t7_p5000_i7/impl.jsonl`。
> 对拍面：40 状态字段/帧 + 15 事件（`data/contract/observation_map.json`，mapping_version `16185985b34b2582…`）。

## 1. 现状摘要

- **T1 全片**：状态逐帧一致到 **f5692**（除 §3 冻结项与 enemy.slots 长时段差）；首个持续分歧 **f5693**；
  现代首死 **f9401**（oracle 首死 f42074），未到结局（`AtEnding`/`EndingType=5`/`IsCredits` 未达）。
- **T2 36 场景**（`tools/contract/run.py run all --skip-oracle --kernel modern`）：**18 pass / 18 fail**。
  失败项在 `f155c162`（Task1 前）复验同现象（如 s3-enemy-activate-kill f900 槽5 anim_delay O=3/I=1、
  s5-gameover-password f2403 vs 期望 3255）→ **pre-existing，不构成今日回归**；旧「22 pass」报告相对当前
  oracle/观测面已过期。失败大多属 §4 口径差与 §3 相位差，而非可玩性逻辑差。
- **已合入的逻辑修复**（P0/P1，见 plan `2026-12-24-fidelity-cost-review-and-repair.md`）：
  受击副作用延迟到下一 tick（CheckHealthStatus）、ror16 16 位实现、f983 弹跳、end_timer 初值、
  竖滚逐像素 + 逐点 Y 环绕、竖移碰撞逐块取页、Salto 门控/起身 y 环绕/竖井门方向、lag 表 FIFO 慢迭代配对。
  提交：`8ceeecdd`、`7dc91afe`、`da5473ff`、`a28488cf`、`1825983b`、`d31f0286`、`3204fcc9`。

## 2. 应修（逻辑差：影响玩法/敌人行为/通关）

| # | 差异 | 证据 | 根因/状态 |
|---|---|---|---|
| A1 | **可炸瓦破坏范围**：光束/炸弹命中可炸瓦，原版破坏整个 **2×2 元瓦**；现代只清单格 | f5693 首持续差：oracle RoomRAM rows12–17 col8–9 在 f5656/5674/5679 三发 R+B 后由 80/81/82/83 变 ff（`/tmp/roomdump8.txt`）；现代 `load_room_layout(0,7)` 竖墙仍在 → 玩家 x 卡 60、落穿平台（f5688–5715） | ASM `IsBlastTile 07:E9BE`：`roomRAMPtr = $04 & 0xDE`（元瓦左上对齐）；`DrawTileBlast 07:FEDC` 把 2×2 VRAM 字符串**写进 RoomRAM**（4 格同时替换）→ 对 Samus 变可通行。现代 `weapons.rs record_blast_at` 只记录单格 `(column,row)` → `room.rs destroy_tile` 单格。**待修**（炸弹各相位是否同按元瓦待核） |
| A2 | **敌人离屏/激活门控**：f1570–2345、f2803–122700 `enemy.slots` 长时段差 | f1572 进 room 24 后 3 个 Crawler（type 5）槽：oracle s0/s2 保持 resting 到 f1652/f1660、s3 到 f1627；现代 f1574 即激活；behavior bit1(visible)/bit6(half-rate) 差 0x40 | 现代载房完成拍未跑敌相位、触发拍却跑了（oracle 相反，FrameCount 奇偶亦不符）；新槽可见位继承旧槽残留 0x5A → 提前走 resting body 激活。ASM `UpdateEnemy` 先 `CheckIfVisible`（不可见双返回跳过 bit6/激活）再 `UpdateEnData05Bit6`。**待修**（含载入窗与敌相位时序） |
| A3 | **切房敌人槽瞬态**：f672–673、f947、f1307–1308 | 旧房敌人多活 1–3 帧（status=2/1 残留）或新房敌人早 1 帧 | 清槽/装槽时序（`DestroyEnemies`/`DeleteOffscreenRoomSprites` 语义 vs 现代 `clear_for_room`/`load_room_records`）。**待修**（与 A2 同族） |
| A4 | **s5-gameover-password 早死 852 帧** | f2403 vs 期望 f3255（f155c162 复验同） | pre-existing，待定位（属健康/受击时序逻辑差） |
| A5 | **用户手动试玩：连续左右跳 7 次后异常**（底部掉落/穿越屏幕/不能起跳） | 用户 m67640 体感报告 | 待用 TAS/交互复现定位（可能属跳跃/落地/转向状态机） |
| A6 | **T1 首死 f9401**（oracle f42074） | 全片对比 | 由 A1/A2/A3 级联；修 A1–A3 后复测 |

## 3. 无需对齐（冻结；不修内核）

- **B1 载入窗/触发拍采样瞬态**：`position_x/y`、`scroll_x/y` 在窗内/触发拍 1–2 帧的差（oracle 在 bogged 迭代中途被 VBlank 采样；现代按整 tick 原子更新）。登记为窗内瞬态，
  例：5000 前缀 `position_x` 瞬态帧 (484),(674),(947),(1308),(2519),(3001,3002),(3122,3123),(3741,3742),(4469,4470)。
- **B2 音效 1 帧差**：`sfx` 事件早 1 帧成对出现（如 530/531、570/571、583/584）——音频调度相位，非玩法。
- **B3 调色板**：modern RGB 与 FCEUX 默认 RGB 表不同（结构 100% 对应；`/tmp/pc_ref-f000600.ppm` vs FCEUX f600）——参考代际，像素 smoke 用映射。
- **B4 动画计时相位**：30FPS bit6 / `anim_delay` 2 帧差（不影响激活/伤害/移动时）——相位冻结；若影响行为归 A。
- **B5 回放对齐仪器**：载入窗长度 `pre_freeze`（`content.rs load_window_pre_freeze_ticks`）与 `data/contract/lag_frames.json`（FIFO 慢迭代；305→307 lag）
  仅用于让同一输入在墙钟帧轴上落同一个 tick，**不是验收门**、不扩展新拟合。
- **B6 NES 抽象债**：`name_table_page`/`display_page`/`active_page`/`RoomLoadWindow` 等 NES 页面/帧概念在 game-rules-nes 中的存量——
  冻结扩展，迁 Stage B / Task7b（见 plan §P4）。

## 4. 口径修正（contract/事件层，非 sim 逻辑）

- **C1 room 游标**：`world.room` oracle 读 `$005A`（载房游标 241/243/244/255）；逻辑房号 = `WorldMap[map_y*32+map_x]`。
  `room_entered`/`area_changed` 应只把有效房间切换当事件（现有失败场景 boot-title-start、door-transition、elev-*、t1-any 等大量由此而来）。
- **C2 T2 期望/基线**：按 C1/C3 与 §3 冻结项重写检查点判据；失败分类后只对 A 类开卡。
- **C3 T1 验收**：结局级里程碑（f120784 AtEnding、f121988 EndingType=5、f122565 IsCredits、f122700 rc=0）+ **事件轴**（必备事件 ending_reached/area_changed/item_collected/enemy_killed/room_entered）；
  逐帧 dense 仅作 **T3 定位器**（non-gate，不刷新基线）。

## 5. 收敛动作（本次起）

1. 分类落档（本文件）+ plan §6.6 进度更新。
2. 只按 §2 顺序修：**A1 可炸瓦 2×2 元瓦 → A2/A3 敌门控与切房清槽 → A5/A4 试玩/早死定位 → A6 复跑 T1 到结局**。
3. §3 冻结项只登记、不再花时间追；§4 口径项在事件轴/契约层处理后再看 T2 数字。
4. 之后依次：T1 事件轴/结局 → P3 标题/开场/可玩性渲染与帧对拍 → P4 防复发门禁。
