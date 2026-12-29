# MZM（零点任务）资源格式 / 房间布局 / 渲染形式分析

- 日期：2026-12-29
- 证据锚点：`refs/mzm` @ `900e72e58684add737110a9244e75a71128e6d42`（子模块，只读参考）
- 证据级别：**A（直接读源码常量/结构体/表）+ B（调用图与数据流推理）**；推断与未验证项单独标 C。
- 规范：第三方命名只作线索（D5）；不改 `refs/mzm`。

## 1. 资源格式

| 资源 | 格式与加载 | 证据 |
|---|---|---|
| 房间条目 `RoomEntryRom` | 每区一个静态表（`Brinstar[42]`/`Kraid[42]`/`Norfair[57]`/`Ridley[33]`/`Tourian[20]`/`Crateria[22]`/`Chozodia[99]`）。字段：`tileset`、`bg0..3Prop`（压缩/滚动属性）、`pBg0Data`、`pBg1Data`、`pBg2Data`、`pClipData`、`pBg3Data`、`bg3Scrolling`、`transparency`、默认/第一/第二 sprite layer 指针 + spriteset + 事件门槛、`mapX`/`mapY`、`effect/effectY`、`musicTrack` | `refs/mzm/include/structs/room.h:62-88`；`refs/mzm/src/data/rooms_data.c:9329/10466/11608/13150/14044/14587/15184` |
| 瓦片集 `TilesetEntry` | 每 tileset：`pTileGraphics`、`pPalette`、`pBackgroundGraphics`、`pTilemap`、`animatedTileset`、`animatedPalette` | `refs/mzm/include/structs/room.h:90-97`；`refs/mzm/src/data/rooms_data.c:32`（`sTilesetEntries[79]`） |
| 背景/瓦片图 | ROM→提取（`tools/extractor.py`）生成 C 数组，房间数据文件用 `#include "extracted/data/rooms/..."` 引用；本地 `refs/mzm/include/extracted/`（gitignore）已由 `make REGION=eu extract` 生成 | `refs/mzm/src/data/rooms/brinstar/brinstar_0.c`；`refs/mzm/Makefile:179-186`；本地提取目录 |
| 压缩 | LZ77 与 RLE 两套。BG3 恒 LZ77（源指针 +4 跳过头）；BG0 按 `bg0Prop` 选 RLE/LZ77；clipdata 假定 RLE；BG1/BG2 RLE | `refs/mzm/src/room.c:342-420`；`refs/mzm/src/room.c:752`（`RoomRleDecompress` 两遍低/高字节） |
| 精灵层/出生点 | `SpriteSpawn{y,x,id}` 3 字节 + `SPRITE_SPAWN_TERMINATOR`；每房间默认/第一/第二层，由 spriteset 与事件门槛选择 | `refs/mzm/include/structs/room.h:13-17`；`refs/mzm/src/data/rooms/brinstar/brinstar_0.c` 的 `sBrinstar_0_SpriteLayer0` |
| 存读档数据 | `SaveWorldData`：`visitedMinimapTiles[AREAS][32]`、`neverReformBlocksBroken[2048]`、`itemsCollected[512]`、`hatchesOpened[AREAS][8]`、`eventsTriggered[8]`；`Sram` 有 `files[3]`/`filesCopy[3]`；写入入口 `SramSaveFile` | `refs/mzm/include/structs/save_file.h:62-68,212-217`；`refs/mzm/src/save_file.c:628` |

**要点（B 级）**：MZM 资源是「静态数据表（C）+ 提取图形（inc）+ 运行期解压到固定大小缓冲」的模型。任何移植都只能是格式/结构参考——图形与关卡数据本身不得复制（`docs/design/modern-architecture-foundation.md` §9）。

## 2. 房间布局

### 2.1 空间尺寸与门连接

- 房间条目不存宽高；`clipdata` 流头显式给出 `clipdataWidth = *src++; clipdataHeight = *src++;`（`refs/mzm/src/room.c:381-382`），随后 RLE 解压到 `gDecompClipdataMap`；`scroll` 段表定义相机边界/分段。**推断（B）**：clipdata 宽高图加滚动分段共同定义可行走区域与房间边界。
- 门用 `Door{type,sourceRoom,xStart,xEnd,yStart,yEnd,destinationDoor,xExit,yExit}` 跨房间连接；事件门 `EventBasedConnection`；`MAX_AMOUNT_OF_HATCHES 16`。证据：`refs/mzm/include/structs/connection.h:16-34,45+`；`refs/mzm/src/room.c:43`（`sAreaDoorsPointers`）。

### 2.2 滚动/相机分段

- 每房间一张 `Scroll` 段表（例如 `brinstar_0` 3 段，静态数据含 room 号、段数、各段 X/Y 边界、`breakable block position`（2 字节位置 + 方向 + Y 边界 extension），见 `refs/mzm/src/data/rooms/brinstar/brinstar_0.c:4-28`），另有 `LockScreen` 与速度上限表。`within` 不是静态表字段，而是运行时 `Scroll.within` 标志（`SCROLL_WITHIN_FLAG=2`，`refs/mzm/include/structs/scroll.h:36,72-78`）。证据：`refs/mzm/include/structs/scroll.h:66-92`。
- 相机为像素坐标 + 速度（`Camera{xPosition,yPosition,xVelocity,yVelocity}`，`refs/mzm/include/structs/scroll.h:80-85`），按当前角色所在 Scroll 段与边界做锁定/跟随；水平与垂直可分阶段更新（`ScrollProcessGeneral`、`ScrollWithNoScrolls`/`ScrollWithNoScrollsX`）。证据：`refs/mzm/src/scroll.c:240/282/415/446/578/723/803`。
- 背景分层滚动：`ScrollAutoBg0` / `ScrollBg2` / `ScrollBg3`（以及 `ScrollAutoBg3`，`refs/mzm/src/scroll.c:1180`）与 `bg3Scrolling` 属性决定视差/半速滚动；`bg3Scrolling` 有 NONE/NORMAL/HALVED/QUARTERED 与 X/Y ONly HALVED 等多模式（`refs/mzm/include/structs/scroll.h:46-60`）。证据：`refs/mzm/src/scroll.c:1004/1097/1196`（`ScrollUpdateEffectAndHazePosition:863` 非背景滚动，不列）。

### 2.3 地图

- 地图是每区 32×32 位图（`u32[32]` 位数组），运行时全局符号 `gVisitedMinimapTiles`（已探索）与 `gMinimapTilesWithObtainedItems`（道具完成标记）（`refs/mzm/include/structs/minimap.h:28,31,34,37`）；存档字段 `SaveWorldData.visitedMinimapTiles`（无 g 前缀，`refs/mzm/include/structs/save_file.h:63`）。房间的 `mapX`/`mapY` 为地图格坐标。证据：`refs/mzm/include/structs/minimap.h:10,28-37`；`refs/mzm/src/minimap.c:84-109`。
- 解压后的 `gDecompressedMinimapVisitedTiles[32*32]` 与 `gDecompressedMinimapData[32*32]` 供绘制；`MinimapDrawRoomInfo` 仅在 `#ifdef DEBUG` 下编译（`refs/mzm/src/minimap.c:20,33,78`，调试构建专用，不是 release 现有显示路径）。地图室揭示与探索着色就是这套位图在房间效果触发时被翻转（待取证，C）。
- `visitedMinimapTiles[AREAS][32]` 同时被写入存档（§1），**探索是持久状态**。

## 3. 渲染形式

- GBA 单屏 240×160 图形层 BG0–BG3 + OBJ：BG0–BG3 是图形层，碰撞由独立 clipdata 决定（`refs/mzm/src/room.c:378-383` 解压 clipdata）；BG0 的 RLE/LZ77 由 `bg0Prop` 决定；BG1 为相机/基准层（`ScrollBg3` 以 `gBg1XPosition/YPosition` 为相机基准，`refs/mzm/src/scroll.c:1097-1154`），BG2/BG3 为相对滚动层（`ScrollBg2:1196`、`ScrollBg3:1097`），BG3 滚动方式由 `bg3Scrolling` 枚举决定（非恒半速，`refs/mzm/include/structs/scroll.h:46-60`）。透明/亮度叠加由 `transparency` 属性控制（`refs/mzm/include/constants/transparency.h`）。证据：`RoomEntryRom` 字段（§1）、`refs/mzm/src/room.c:342-420`。
- 精灵：房间的 sprite layer 由世界事件解锁（如 `EVENT_HARD` 后第一层 spriteset 生效），默认层常驻。证据：`RoomEntryRom` 字段与 `refs/mzm/src/room.c:269`（`RoomLoadEntry`）。
- 角色：pose→(pose×朝向) 动画指针表；动画为帧数组 + 时长；图形由 `samus_graphics.c` 引用提取后的 `.gfx.inc`。证据：`refs/mzm/src/data/samus/samus_animation_pointers.c:22`；`refs/mzm/src/data/samus/samus_graphics.c`。
- 角色动作状态机：`sSamusPoseFunctionPointers[SPOSE_COUNT]` 按 pose 分发；`SamusUpdate` 入口；蹲伏/爬行/斜向瞄准等由 pose 函数与 `SamusData` 字段（`WeaponInfo.diagonalAim`、`SamusPose` 枚举）表达。证据：`refs/mzm/src/samus.c:27/2767/2609/3805/4217/2957-2993/6661`；`refs/mzm/include/structs/samus.h:36-46`；`refs/mzm/include/constants/samus.h:51+`。

## 4. 对 metroid-decomp 当前架构的映射（现状核对，A 级）

| metroid-decomp 现有能力 | 位置 | 与 MZM 需求的差距 |
|---|---|---|
| 房间矩形网格 | `crates/game-domain/src/room.rs:19`（`columns/rows: u16`、`Vec<RoomCell>`） | 容器够用；但缺少房间连接图/地图坐标/分层背景/命名房间 |
| 区域/房间标识 | `crates/game-domain/src/ids.rs:8,34`（`AreaId(u8)` 在 :8、`impl AreaId` 在 :10、`RoomKey` 在 :34） | 7 区 315 房规模够用；缺房间元数据表 |
| 进度 | `crates/game-domain/src/progress.rs:134`（abilities/energy/missiles/`explored: Vec<RoomKey>`） | 只有房间级 explored；无逐格探索、道具收集位图、hatch/事件位 |
| 能力位 | `crates/game-domain/src/ability.rs:8`（`AbilitySet(u16)`） | 15 位以上新动作位需扩容或改结构 |
| 输入 | `crates/game-domain/src/input.rs:5-14,34,46`（`Buttons` 在 :5-14、`InputFrame` 在 :34、`InputIntent` 在 :46） | 无蹲/斜向/下刺绑定；无硬件无关动作意图 |
| 模拟内核 | `crates/game-rules-nes/src/content.rs:13,15`（`TILE_COLUMNS=32`、`TILE_ROWS=30`）；`crates/game-rules-nes/src/room.rs:127`（`RoomState` 固定 32×30/门/电梯）；`crates/game-rules-nes/src/world.rs:12,23,77`（`WORLD_MAP_COLUMNS=32`、`WorldState`）；`crates/game-rules-nes/src/sim.rs:147,1155`（`Sim::tick(&InputFrame)->Vec<GameEvent>`）；`crates/game-rules-nes/src/scroll.rs:28-45,71-76`（`ScrollRuntime`/`ScrollState`，页面式滚动状态） | 32×30 固定网格、门/电梯写死、帧计数值（`enemy_frame_count`/`drawn_frame_count` 奇偶）与 NES 时序耦合；缺可配置房间尺寸、像素级世界相机/视口几何、宽屏能力、房间图、存档 |
| 视口/滚动状态 | `crates/game-domain/src/scroll.rs:54-65` `Viewport{scroll_x:u8,scroll_y:u8,map_x:u8,map_y:u8,direction}`（滚动偏移+世界图房间格坐标，u8）；`crates/game-domain/src/world.rs:8,51` `MapCell`/`WorldExtent` | 只有 u8 滚动偏移与房间格坐标，缺像素级世界相机/视口几何/宽屏能力；宽屏需扩到更大坐标空间 |
| 呈现 | `crates/game-render/src/lib.rs:212`（`SceneView{scroll_x:u8,scroll_y:u8,display_page:u8,...}`）、:316 `Renderer`；`crates/game-app/src/view.rs:91` `scene_view`；`crates/game-render-nes/src/present.rs:12,14`（`WIDTH=256`、`HEIGHT=240`）；`crates/game-pc/src/main.rs:45-55,339-381` 选 `NesRenderer` 并 `session.render_with(&mut renderer)`（`:312` 说明文本为 256×224） | 视口固定 NES 尺寸、u8 坐标、无宽屏/相机/小地图/暂停界面层、分层渲染缺概念 |
| 存档 | grep 无 `SaveStorage`/存档序列化设施 | 全新领域端口 + 平台存储实现 |

## 5. 结论（供规划用）

1. **资源层**：MZM 是「C 表 + RLE/LZ77 运行期解压 + 分层背景 + 精灵层事件门槛」；metroid-decomp 的 `game-data` 资产包与 `game-domain` 类型可以承接，但需先把「内容包/房间图/房间元数据/分层背景」数据化。
2. **房间层**：MZM 房间=clipdata 可行走图 + Scroll 段表 + Door 连接 + mapX/mapY；这与当前固定 32×30 `RoomLayout` 的差距最大，且是宽屏/相机/地图/存档室的前置。
3. **渲染层**：当前 `SceneView` 只有 u8 滚动 + 显示页 + 固定页网格，缺「世界坐标相机 + 视口尺寸 + 图层」；宽屏与实时小地图要求先做这一层参数化。
4. **状态层**：MZM 把探索/道具/hatch/事件都放进存档世界数据；metroid-decomp 的 `Progress` 目前只有 `explored: Vec<RoomKey>`，做地图探索变色/地图室前必须先补齐逐格/位图探索与持久化。
5. **动作层**：MZM `SamusPose` 共 68 个 pose（`refs/mzm/include/constants/samus.h:52-120`，`SPOSE_COUNT` :120）；蹲/斜向有对应 pose/状态，**下刺不是独立 pose**，向下瞄准/下刺由 `DiagonalAim`（`samus.h:38-42`，`DIAG_AIM_DOWN`）与 `ArmCannonDirection`（`:144-152`，`ACD_DOWN` :149、`ACD_DIAGONALLY_DOWN` :147）字段表达；但帧图是 GBA 素材（不得复制），本批先不引入新动作（用户裁定），动作帧另行取证社区 NES 风格实现。
