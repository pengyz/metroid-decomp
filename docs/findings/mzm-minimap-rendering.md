# MZM 小地图与暂停地图绘制考证（供小地图设计决策）

> 状态：考证记录（只读 `refs/mzm` 源码 + 解压 `refs/mzm/include/extracted/data` 资源，未改任何代码）。
> 目的：回应用户「游戏内小地图和暂停后完整地图肯定不能是纯色块，看看 MZM 地图怎么绘制、展示哪些信息，再决策我们的小地图怎么做」。
> 对比图：`target/mzm-map-comparison.png`（未入库；生成脚本 `target/render_mzm_minimap.py`，可从 extracted 数据复现）。

## 结论摘要（已证实，A 级：源码行 + 解压数据）

MZM 的地图**不是纯色块，也不是游戏地形按比例缩小**，而是一张**按屏幕格手工编排的图块地图**：

- 每个区域一张 **32×32 格**（一格 = 一屏）的 u16 表；每格是一个 **8×8 px 的 4bpp 小图形**（房间形状/房间大小，共 384 个 8×8 tile），可带翻转与 5 套 16 色调色板之一。
- 每区另有一张 **32×32 bit 的「已访问」位图**，进入屏幕格即置位并随存档保存。
- 每区有一个 **「地图已下载」位**（`gEquipment.downloadedMapStatus`），由地图室下载写入。
- 颜色/显隐由「已下载 × 已访问 × 基础格 palette」三者决定：
  - **未下载**：只有已访问格 + 基础格 palette 0（竖井/电梯等常显格）可见，其余隐藏；
  - **已下载**：全图暗色轮廓可见（未访问格 palette 1/2 降为 0，palette 3+ 隐藏），已访问格转亮色（palette 1 蓝/绿/红，实例中 palette 0→1）。
- 地图上还叠加：玩家图标（suit / suitless）、区域名字母（tile 0x141..0x15E，随探索逐格揭示）+ 顶部区域名图标、道具格图标（获得后 tile+1 换图）、Boss 图标（已击败画叉，Crateria 飞船已毁不显示）、世界图（7 区域名 + 高亮框 + chozo hint 目标点）。
- **HUD 小地图**就是同一张 32×32 背景图的 **3×3 局部窗**（以当前屏幕格为中心，每格 8×8 px 图形 = 24×24 px），右上角显示，白色闪烁 8×8 方块标当前屏幕格；**不是纯色块**。
- **暂停地图**是整区 32×32 格 × 8px = 256×256 px 的 BG 地图，可在地图边界内滚动；方向键滚动、A/B 切世界图、Select 切可查看区域（可查看 = 已下载 | 有已访问格 | 有 hint）、R 状态页、L Easy Sleep；地图室下载时有扫描线逐行揭示动画。

## 证据

### 1. 数据格式与图块来源
- 每区地图是 GBA LZ77（首字 `0x10`，解压 2048 字节）→ 2048/2 = 1024 个 u16 = 32×32 格：`refs/mzm/include/extracted/data/menus/pause_screen/<area>_minimap.tt.inc`。
  - 格编码：低 10 位 tile 索引、位 10–11 翻转、位 12–15 palette；背景 `0x140`：`refs/mzm/include/constants/minimap.h`（`MINIMAP_TILE_BACKGROUND 0x140`）、`refs/mzm/src/minimap.c:466-630`（tile 取 `e & 0x3FF`、palette/pFlip 使用见 `:384-445` `MinimapDraw`）。
  - 解压统计（8 个区域）：非背景格 67–578；tile 范围 0..350；palette 集合多为 `{0,1,3}`（Norfair 另含 2/4；Chozodia/Test 为 `{1,3}`）；区域名字母 tile（0x141..0x15E）每区 0–26 格。
- 图块图形：`sMinimapTilesGfx[5120]`（`refs/mzm/src/data/menus/pause_screen_map_data.c:4`，5120 字节 = 160 个 8×8 4bpp tile），紧随其后的是 `sPauseScreen_40f4c4[1792]`（`:7`，7168 字节 = 224 tile）；暂停初始化 `DmaTransfer(3, sMinimapTilesGfx, VRAM_BASE + 0x8000, 0x3000, 16)`（`refs/mzm/src/menus/pause_screen.c:2278`）一次拷 0x3000 字节 = 384 tile（5120+7168=12288），所以 tile 0..159 来自 `minimap_tiles.gfx.inc`、tile 160..383 来自 `40f4c4.gfx.inc`。tile 0x140(320) 起包含区域名字母与特殊图块。
- 调色板：`minimap_tiles.pal.inc` 5×16 个 RGB555 色；`40d6fc.gfx.inc`（80 字节）与 `40d74c.gfx.inc`（= 前者<<4）是每 palette 的 4bpp nibble 重映射表，绘制时 `pal = sMinimapTilesPal[palette*16 + f6[nibble]]`（`refs/mzm/src/minimap.c:477-481` 及 4 个翻转拷贝函数 `:466-630`）。
  - 语义（渲染验证）：palette 0 = 暗色/未访问（黄/白/灰）；palette 1 = 亮色/已访问（蓝/绿/红）；palette 2/4 = 橙（Norfair 特殊区）；palette 3 = 绿/红特殊（Chozodia、Boss 区等）。

### 2. 探索与下载状态（`refs/mzm/src/minimap.c`）
- 已访问位图：`sVisitedMinimapTilesPointer[area*32+mapY] |= 1 << mapX`（`MinimapSetTileAsExplored`，`:232-289`；`gShipLandingFlag` 时不写）。
- 进入新屏幕格时标记：`MinimapUpdate`（`:336`）+ `MinimapCheckOnTransition`（`:291-335`，换区重载本区基础地图 + `MinimapSetDownloadedTiles`）。
- 地图下载后的着色规则：`MinimapSetDownloadedTiles(area, dst)`（`:675-727`）：
  - 已下载（`((gEquipment.downloadedMapStatus >> area) & 1)` 或测试区 area 8..10）：
    - 已访问：若 palette 位为 0 则 `|= 0x1000`（变 palette 1 亮色）；
    - 未访问且 `*dst >= 0x3000`（palette 3+）→ 背景 `0x140`；
    - 未访问且 `*dst` 的 `0x3000` 位非零（palette 1/2）→ 清 palette 位（变暗）。
  - 未下载：
    - 已访问：palette 0 → 1；
    - 未访问且有 palette 位（`& 0xF000`）→ 背景 `0x140`。
- 下载位写入：`refs/mzm/src/menus/pause_screen.c:2380`（地图室/下载类型时 `gEquipment.downloadedMapStatus |= (1 << gCurrentArea)`，随后 `PauseScreenGetMinimapData` + `MinimapSetDownloadedTiles` + `PauseScreenInitMapDownload`）；下载动画逐行揭示 `PauseScreenMapDownload`（`refs/mzm/src/menus/pause_screen_map.c:481`）。
- 区域名探索：地图上用 tile 0x141..0x15E 拼出区域名，`MinimapCheckSetAreaNameAsExplored`（`:125-225`）读取 `sMinimapAreaNames`（`refs/mzm/src/data/menus/pause_screen_data.c:3990`）记录的区域名坐标，把连续名字 tile 的 visited 位逐格置位（逐字揭示）。

### 3. 图标与信息层
- 道具：`MinimapSetTilesWithObtainedItems`（`:640-667`）按 `gMinimapTilesWithObtainedItems[area]` 位图把已获得道具格 tile+1（换图标/状态）；`MinimapUpdateForCollectedItem`（`:735-761`）获得瞬间同时更新地图与已访问表并触发重绘。
- Boss：`PauseScreenGetMinimapData`（`refs/mzm/src/menus/pause_screen.c:2688-2735`）在解压基础地图后叠加 boss 事件改动（Crateria 飞船 3×1；Kraid/Ridley 2×2；Brinstar 跳过 Varia 换格）；`PauseScreenUpdateBossIcons`（`:488-534`）按 `sBossIcons[area]` 事件画图标，已死画叉 `BOSS_ICON_OAM_ID_CROSSMARK`（Crateria 飞船已毁不画）。
- 玩家位置与战衣：`samusIconOam` 位置 = `gMinimapX * HALF_BLOCK_SIZE`、`gMinimapY * HALF_BLOCK_SIZE`（8px/格），按 `suitType != SUIT_SUITLESS` 选 suit/suitless 图标（`:1031-1045`）。
- 区域名/世界图：`PauseScreenLoadAreaNamesAndIcons`（`:1002-1075`）建立区域名图标（当前区高亮描边 `overlayOam[2]`）、世界图 OAM（`[0]` Samus 图标、`[1..7]` 区域名、`[8..23]` chozo hint 目标点）；`PauseScreenUpdateWorldMap`（`:924-999`）按 `areasViewable` 显示区域名、按 `chozoHintTarget.activatedTargets` 显示目标点；`MapScreenToggleWorldMap`（`refs/mzm/src/menus/pause_screen_map.c:1086-1134`）切换 overlay tilemap 与世界图调色板；`PauseScreenUpdateWorldMapHighlight`（`:902-920`）。
- 可查看区域：`PauseScreenDetermineMapsViewable`（`:2588-2625`）`areasViewable = downloadedMapStatus | areasWithVisitedTiles | areasWithHints`，可查看区域数 ≤1 时移除「press select」提示；`MapScreenChangeMap`（`pause_screen_map.c:1135-1229`）按 `sMapScreenAreasViewOrder` 轮流切换。
- 暂停地图 UI：`PauseScreenMapSetSpawnPosition`（`pause_screen_map.c:661-771`）与 `PauseScreenMapGetAbsoluteMapBordersPositions`（`:777-854`）用非背景格求边界；`PauseScreenUpdateMapArrows`（`pause_screen.c:436-482`）按可滚方向画箭头、世界图时隐藏；`PauseScreenDrawIgtAndTanks`（`pause_screen_map.c:116`）在暂停地图右下画 IGT 与四类 tank 当前/总数及完成勾（`PauseScreenCountTanksInArea` `:43`）；L Easy Sleep。

### 4. HUD 小地图（`refs/mzm/src/hud.c` + `minimap.c:384-465`）
- `MinimapDraw` 以 `gMinimapX/Y` 为中心取 3×3 格，逐格 8×8 px 4bpp 图形写入 `gMinimapTilesGfx` 三段（每段 3 个 8×8 tile，共 24 u32 = 96 字节）；`hud.c:1218-1226` 每帧把对应段 DMA 到 `VRAM_BASE + 0x11F80 + flag*1024`。
- OBJ 32×32 小地图 OAM（`hud.c:182-216`）：tile `0x20*6+0x1C`、palette 5、位置 `HUD_MINIMAP_X=214px`、`HUD_MINIMAP_Y=-6px`；3×3 内容位于 OAM (0,8)-(24,32) → 屏幕 (214,2)-(238,26) 区域；8×8 闪烁白方块（tile `0x20*5+0x1F`/`0x20*10`，palette 5）位于 `HUD_MINIMAP_SQUARE_X=222px`、`HUD_MINIMAP_SQUARE_Y=10px`，覆盖 3×3 的中心格（当前屏幕格）。
- 所以：HUD 小地图 = 3×3 屏幕格的房间形状小图形 + 当前格白框；与暂停地图同一份数据/图块，仅取局部窗。

## 我们当前实现与差距（证据在仓库内）
- `crates/game-app/src/ui.rs:234-270` `minimap_overlays`：HUD 3×3 每格 8px **纯色矩形**（`EXPLORED_COLOR=[136,136,136]`、`CURRENT_COLOR=[255,224,64]`，`ui.rs:28-30`）。
- `crates/game-app/src/ui.rs:272-...` `pause_map_overlays`：整区 32×32 **纯色**格子。
- `crates/game-domain/src/world.rs:20` `Minimap`：每区 32×32 bit 已访问位图（与 MZM 位图语义一致）；`SaveSnapshotV3`/`SaveWorldData`（`crates/game-domain/src/save.rs`）已持久化。
- 差距：没有房间形状图形层、没有下载/未下载二态、没有玩家/Boss/道具/区域名图标与世界图、没有地图室交互、没有暂停地图滚动/切换区域。

## 对「我们的小地图怎么做」的启示（供决策）
- MZM 的「地形形状」是**独立的手工 32×32 屏幕格图块表**（每格 8×8 px 小图），不是把游戏地形缩放；我们若要做形状化地图，需要先决定形状来源：
  1. 现代层/内容包逐区提供 32×32 图块表（可复用现有房间布局数据程序生成简图，或手工编排 8×8 形状图块；不搬运 MZM 图形数据，D5）；
  2. 仅对已访问/已下载做双色区分（暗=未访问、亮=已访问）并在 8×8 格中画房间形状，HUD 取 3×3 局部窗。
- 建议的最小可决策分歧点：①是否采用「每格 8×8 px 房间形状图」而非纯色块；②是否引入地图下载位（地图室）与六区完整暗色轮廓；③图标信息层（玩家/Boss/道具/区域名/世界图）是否纳入 Phase 2。

## 复现
- 渲染脚本：`target/render_mzm_minimap.py`（读 `refs/mzm/include/extracted/data/menus/pause_screen/`，解 LZ77 32×32 图 tilemap、按 `MinimapSetDownloadedTiles` 语义合成三种状态，输出 `target/mzm-map-comparison.png` 与 `/tmp/mzm_<area>.png`）。
- 数字复核：`python3 - <<'PY'` 解压 `*_minimap.tt.inc` 统计见上（非背景格/tile 范围/palette 集合）。
