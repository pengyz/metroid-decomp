# 内容数据源、素材管线与房间内容所有权方案

> 2026-12-30 用户 m47913/m47925/m47972 决策：NES 转换内容与新增数据共存；**房间数据由项目完全接管**（后续会大幅修改房间布局，房间布局是内容改动重点）；素材管线同时覆盖旧 NES 素材与新增素材；开发格式是**可读 JSON 配置**，发布时打包成**运行结构**。本文为吸收四轮 `verifier-content-overlay` 复核（rd1 fail：2 P0 + P1/P2；rd2 fail：2 P0 + P1×9 + P2；rd3/rd4 pass-with-changes，P1/P2 已收口）后的最终版；实施落在 Task 4.5/Task 5（Task 4 仍只验 NES 种子转换器）。

## 1. 决策摘要

| 议题 | 决定 | 说明 |
|---|---|---|
| 内容所有权 | **项目完全接管**：`data/content/` 是唯一作者内容源（房间布局、地图、区域、tileset 元数据、帧表、现代素材）；NES 转换只作**种子生成**（seed），不再是运行时 Base | 不再有 Base 只读 + overlay ops + attestation 模型 |
| 版权/作者来源边界 | `data/content/` **只提交项目自有内容**（重写/新增房间与素材）；NES 派生的 seed（含房间布局/地图/区域元数据/tileset 元数据）**只在 `target/seed/` 生成，不入库**；`.gitignore` 与 AGENTS §2 红线继续生效；`data/content/manifest.json` 禁止 `seed`/`seed_provenance` 字段（由 Task 4.5 `content-boundary` 门禁强制并测试「复制 seed manifest 到 data/content → FAIL」） | 解决 rd2 P0-B 与 rd3 P1-2；若未来要提交 NES 派生 seed，须用户明确豁免并改 AGENTS/.gitignore/门禁 |
| seed 的角色 | `pack-tool import-nes --rom ... --out target/seed/` 生成 seed 开发格式（JSON，含 `raw_only_cells`）；**可选**作为构建输入 `pack-tool build --seed target/seed/content.json`，为 `data/content/` 未覆盖的对象提供初始内容（文件级 fallback）；作者内容同 key/区域覆盖 seed；不提交 seed，不提供 cell 级 patch | 承接「完全接管」路径：编辑 `data/content/` 逐步替换 seed；seed 只是引导/参考，非运行时固定 Base |
| 内容源目录 | `data/content/{manifest.json, rooms/<area>/<index>.json, maps/<area>.json, areas/<area>.json, tilesets/, frames/, assets/}` | JSON 可读配置；逐房间文件便于 diff/编辑；`tilesets/` 只放项目自有 tileset |
| 房间 ID | `RoomKey{area: AreaId, index: u8}`：NES 房号 `0..=46`；**新增房间 `128..=254`**；`47..=127` 保留（validate 拒绝）；`255` 保留（无房/空格） | 复用 `ids.rs`/存档身份；v3 存档引用不存在/被删房间明确报错 |
| 房间布局格式（dev JSON） | `width_tiles/height_tiles` 参数化（本轮 validate 限 32×30）；源 `layout.rows`（每行 width 个 `tileId[:palette]`）+ `objects`（door/enemy/statue/pipe_bug_hole 像素坐标）+ `modern_objects` + 可选 `cell_overrides`；编译由 `tilesets/<id>.json` 填 `TileCell.passable/collision_type/behavior_type` | 人类可读；编译产物为规范 `ContentPack`；多屏/大房间排 schema v3 |
| 地图格源 | `maps/<area>.json`：`cells[]`（有房间格：`room` + `specials`）**+ 可选 `raw_only_cells[]`**（仅 seed 导入/越界 raw 保留用：`{map_x,map_y,raw_room_number}`）；两列表外一律空（raw=255、instance=None） | `raw_only_cells` 解决 rd2 P0-A：seed 的 277 个越界 raw 格可 round-trip；实例格编译为 `raw_room_number = instance.room.index` |
| 统一 resolver | `resolve_cell_target(grid, x, y)`：越界→`OutOfBounds`；`instance Some`→`Ok`；`raw==255`→`EmptyCell`；`raw!=255 && 无 instance`：若该区存在 index==raw 的房间→`NoInstance`，否则→`OutOfRangeRoom` | seed 越界格沿用 `OutOfRangeRoom`（rd2 P1-1，Task 4 等价保持）；`NoInstance` 仅用于「房间存在但实例缺失」的现代内容；Task 4.5 更新 spec §4.2–§4.4 与 convert/resolver 同步 |
| validate（v2） | schema/checksum；房间 key 唯一、index 0..=46 或 128..=254、tiles 长度、门位置固定、房间宽高 32×30；网格 `raw == instance.room.index`（有 instance）、`instance.room.area == grid.area`、instance 引用房间存在、`raw_only_cells` 与 cells 不重叠且无 instance、`raw_only_cells.raw_room_number != 255`；门/电梯/开放边目标同 resolver；areas `start_cell/start_room` 不悬空且 `start_cell` 必须有 instance、`start_room == instance.room`；`raw_only_cells` 允许（仅历史/seed 数据；若同区存在 index==raw 房间则 resolver 归 NoInstance——文档约定，seed 等价测试基于空作者内容）；重复格报错 | 覆盖 rd1/rd2/rd3 validate 意见 |
| 资产 ID 与表 | `ContentPack.assets` 改为单一全局 `assets: Vec<AssetRef>`（按 `id` 排序）：`AssetRef{id: u16, name: String, kind: AssetKind, sha256: String, byte_len: u32, source: AssetSource, license: Option<String>, attribution: Option<String>}`；**NES 固定 ID 表（保留 0..=999）**：`0=nes.tileset.0`（GFXData 全量平面，运行时构建 CHR 源）、`1..=5=nes.palette.0..4`、`6=nes.sprites`（sprites 页以页序号入 blob 元数据）、`7=nes.gfxinfo`（29 项×7B GFX 转运描述表，运行时按区域 GFX 描述符集合构建 CHR；2026-12-31 现代渲染内容资产切片新增）、`8..=12=nes.enemy_sprites.0..4`（5 区敌人精灵复合块，由 `en_spr_sections` 切 7 段）、`13=nes.pal.data`（调色板流数据）、`14=nes.pal.offs`（159×8B 调色板流 offset/len 表）、`15=nes.intro_screen`（开场 VRAM 数据）、`16=nes.start_screen`（开始/继续 VRAM 数据）、`17=nes.intro_stars_data`（160B）、`18=nes.intro_star_palettes`（80B）、`19=nes.runtime_pack`（完整 NES 运行时资产包原始字节；过渡桥接，`game-app` 安装内容包时经 `game_data::pack::init_from_bytes` 装入全局包视图，使 `game-core` 现存 `game_data::assets::*` 表读取来自 ContentPack 而非磁盘 `assets/metroid.pack`；2026-12-31 路线图切片 7 新增）；项目现代素材 `1000..=65535` 在 `data/content/manifest.json` 显式登记（id/name/kind/path/source/license/attribution），不得复用或冲突；`AssetKind{Tileset,Palette,SpritePage,Image,FrameTable,Audio,Other}`（serde 标签为 snake_case：`tileset`/`palette`/`sprite_page`/`image`/`frame_table`/`audio`/`other`；v2 使用 Tileset/Palette/SpritePage/FrameTable；项目 tileset 的 PNG/字节文件归 `Tileset` 资产（`source` 为 ProjectFile），`Image` 预留给 UI 等非瓦片图片，`Audio` 后置）；`AssetSource{GeneratedFromRom{rom_sha256}, ProjectFile{path}}`；NES 生成资产 license=None，项目资产 license/source 必填（`content-boundary` 校验）；blob 按 sha256 去重，逻辑 id 各自保留 source/license/attribution；`RoomDefinition.tileset: Option<u16>`、`FrameElement.asset: u16` | 解决 rd2 P1-3 与 rd3 P1-3；现有 convert 的 tileset 0/palettes 0..4/sprites 0 分类 id 在 v2 合并为上述全局表（palettes 1..=5、sprites 6），转换器与 spec 同步 |
| 现代动作帧 | 源 `data/content/frames/<name>.json`；数值表类型（`FrameTable/Frame/FrameElement{asset: u16（6 nes.sprites 或项目 sprite page id ≥ 1000）, index, palette, x, y, flip_h, flip_v, layer}`）归 `game-core`（无 render 类型）；**选择条件（pose/aim/shot direction/animation_frame 例外 53/0xF7、开火臂）留在 `game-render-scene` 代码**，帧表只存已解析的几何元素；`ARM_TILES` 静态几何剔除由导出器展开进帧表（render-nes 不再剔除）；导出当前 `modern_frames.rs` 的元素到帧表（排除已展开），加 `flip_v`（2026-12-31 Task 5C 落地：`data/content/frames/samus_modern.json` 208 帧/1458 元素，`aim_diag_up_<frame>`/`aim_diag_down_<frame>`/`aim_down_<frame>` 覆盖 0..=66 除 53（避免 56/57/64-66 瞄准缺失），`layer` 为同帧元素绘制顺序（aim 帧基准元素在前、现代手臂最后），导出器 `crates/game-render-scene/src/scene.rs::tests::export_full_aim_frames` 自包含作者帧常量可从 NES 数据完整重建；共享场景投影使用已登记的项目 sprite page 或 asset 6 精灵页的帧表否则回退 NES，frame 7 基准不镜像/手臂镜像） | 解决 rd2 P1-4 与 rd3 P1-3（示例 asset 改为 6=nes.sprites）；依赖方向 game-render-nes → game-core |
| 现代对象 | schema v2 给 `RoomDefinition` 加 `modern_objects: Vec<ModernObject>`，首批 `SaveStation{pixel_x,pixel_y}`、`MapStation{pixel_x,pixel_y}`；`RoomType::{Normal,Start,Elevator,Boss,Save,Map}` 在源中显式填写（不自动推导）；传统 `objects` 不含 save_station | 解决 rd2 P1-5 |
| NES tileset 元数据 | 构建期由 `game-data` 从 ROM 生成到 `target/content/cache/` 并嵌入 dev/release 产物；**不提交**到 `data/content/tilesets/`（该目录只放项目自有 tileset 元数据，`source.kind` 仅允许 `"project"`；`nes` kind 只存在于 `target/seed` 与构建缓存，由门禁/validate 拒绝出现在 `data/content`） | 解决 rd2 P1-6 与 rd3 P2 |
| 素材管线 | ① NES 旧素材：ROM 在构建期经 `game-data` 提取（tileset/palette/sprite；音频见 §7），记 sha256，缓存 `target/content/cache/`，不入库；② 新增素材：`data/content/assets/`（PNG/JSON，音频按 §7），逐项在 manifest 登记 `id/name/kind/path/source/license/attribution`，构建校验存在且许可非空 | 旧/新素材共用一套资产表与 content-addressed 存储 |
| 构建产物 | `pack-tool build --profile dev|release --content data/content [--seed target/seed/content.json] [--rom ...] --out target/content`：**dev** = `target/content/dev/content.json` + `assets/<sha256>.<ext>` + `report.json`；**release** = 单文件 `target/content/content.pak`：4B `MDPK` + u16 pack_format_version=1（独立于 CONTENT_SCHEMA_VERSION=2）+ u16 flags=0 + u32 index_len + 规范 JSON 索引（ContentPack 无报告字段 + 资产 id→{sha256,kind,byte_len,offset}）+ blobs（按 sha256 排序去重、8 字节对齐）+ 32B 完整性 sha256（覆盖前面全部字节，写在末尾）；解码为同一 `ContentPack`，其 canonical checksum 相等，pack 完整性另验；两种 profile 均在包外写 `target/content/report.json`（验收/调试报告，不内嵌、不入库） | 统一 CLI `--profile`；格式细节 Task 4.5 落 `docs/spec/content-pack-format.md`；产物只在 `target/` |
| 构建输入语义 | `--rom` 仅当内容（作者内容或 seed/NES tileset 引用）依赖 NES 素材时必需；纯项目素材内容可无 ROM 构建；`--synthetic` 仅测试 fixture provider，不是生产模式；`--seed` 可选（无 seed 时 `data/content/` 必须覆盖所有被引用对象，否则报错） | 解决 rd2 P1-9 |
| 存档 | v4 记录 `RoomKey`+当前格+内容 schema 版本（**是否绑定内容 checksum 在 Task 5 决定**，见 §7）；v1–v3 读取迁移以 `(room, map_x, map_y)` 为准，未知/被删房间明确报错 | 解决 rd2 P2 v4 矛盾；运行时默认自动发现内容包，显式 `--content <path>` 作为覆盖项，不用 env |
| 与门禁关系 | `content-equivalence` 只验 NES seed 转换器（Task 4 建 v1 基线；Task 4.5 升 v2 并重算基线留 commit 说明）；作者内容正确性由 `pack-tool build` 校验、单测/集成测试、功能脚本保障；**Task 4.5 同步落盘 `data/content` 门禁**（单独 gate commit）：`content-boundary` 扫 `data/content/**`——禁止 `.nes/.fds/.gba/.pak`、拒绝非白名单二进制（白名单 `.json/.png`，`>`2MiB 或未登记 PNG FAIL）、拒绝 `manifest.seed`/`seed_provenance` 字段与 `tilesets` 中 `source.kind=nes`、要求现代素材 license/source 非空、生成物只允许 `target/`、测试 fixture（复制 seed 的 rooms/maps JSON 无法仅凭扩展名机械识别，列为作者规范与人工 review 责任）；不再有 attestation | 解决 rd2 P1-7、rd3 P1-2；任务顺序 Task 4 → 4.5 → 5 → 6 |

## 2. 内容源目录与文件格式

```
data/content/
  manifest.json                 # schema、作者内容元信息、现代素材登记（id/name/kind/path/source/license/attribution）
  rooms/<area>/<index>.json     # RoomDefinition（layout.rows + objects + modern_objects + 元数据）
  maps/<area>.json              # cells[] + raw_only_cells[]
  areas/<area>.json             # AreaDefinition
  tilesets/<id>.json            # 项目自有 tile 元数据（source.kind=project）
  frames/<name>.json            # 现代帧表
  assets/                       # 现代素材文件（PNG/JSON/…），逐项 license 登记在 manifest
```

`import-nes --out target/seed/` 生成的 seed 使用同一 JSON 结构（含 `raw_only_cells`、NES tilesets 元数据、`manifest.seed` provenance），只存在 `target/`；构建时 `--seed` 作为文件级 fallback：同 key 房间/同区地图/同区区域/同 id tileset/同 name 帧表被 `data/content/` 覆盖。seed 不进 git（`.gitignore` 已忽略 `target/`）。

### 2.1 房间文件（dev JSON）示例

```json
{
  "key": { "area": 0, "index": 9 },
  "width_tiles": 32,
  "height_tiles": 30,
  "base_palette": 0,
  "tileset": 0,
  "room_type": "Save",
  "music": null,
  "effect": null,
  "layout": {
    "rows": ["13:0 13:0 ... (32 tokens)", "... (30 rows)"],
    "cell_overrides": [ { "x": 1, "y": 2, "passable": true, "collision_type": null, "behavior_type": null } ]
  },
  "objects": [
    { "kind": "door", "side": "Left", "lock_kind": "Blue", "pixel_x": 16, "pixel_y": 104, "raw_record_index": 0 },
    { "kind": "enemy", "slot": 0, "enemy_type": 5, "special_attributes": 0, "pixel_x": 120, "pixel_y": 88 }
  ],
  "modern_objects": [
    { "kind": "save_station", "pixel_x": 96, "pixel_y": 152 }
  ]
}
```

编译规则：token `tileId[:palette]`（缺省 palette=0）→ `TileCell{tile_id,palette,passable,collision_type,behavior_type}`（后三项来自 `tilesets/<tileset>.json`），`cell_overrides` 单独覆盖；传统 `objects` 仅 door/enemy/statue/pipe_bug_hole；现代对象只写 `modern_objects`；`room_type` 显式填写。

### 2.2 地图与区域文件

```json
// maps/0.json
{ "area": 0, "width": 32, "height": 32,
  "cells": [
    { "map_x": 3, "map_y": 14, "room": { "area": 0, "index": 9 },
      "specials": { "special_doors": [], "power_ups": [], "special_spawns": [], "elevators": [], "tourian": [], "palette_change": false } }
  ],
  "raw_only_cells": [
    { "map_x": 1, "map_y": 3, "raw_room_number": 50 }
  ] }
```

- 编译：`cells[]` 生成 `RoomInstance{cell,room,specials}` 且 `raw_room_number = room.index`；`raw_only_cells[]` 生成 `instance=None, raw_room_number=raw`；两列表外为 `raw=255, instance=None`。两列表坐标不得重叠、不得越界、无重复。
- 作者地图不需要 `raw_only_cells`（删掉即丢弃 seed 越界格）；seed 地图用它保留 277 个越界 raw（Task 4/4.5 seed 等价必需）。
- `RoomGraph` 由编译结果统一重算（resolver 如上），不直接覆盖。
- `areas/<area>.json` 覆盖整份 `AreaDefinition`；无 `--seed` 时所有区域必须存在。

### 2.3 tilesets 与 frames

- `tilesets/<id>.json`：`{ "id": 1000, "name": "...", "source": {"kind": "project", "path": "assets/tilesets/foo.png", "palette_path": "..."}, "tiles": { "<tile_id>": {"passable": true, "collision_type": null, "behavior_type": null} } }`；项目自有 tileset 元数据入库；NES tileset 元数据由构建期从 ROM 生成到 `target/content/cache/`（不入库、不嵌入源）；`tilesets/<id>.json` 的 `<id>` 即 `ContentPack.assets` 全局 asset id，必须 ≥1000。
- 项目 tileset 在 dev/release 产物中为 `kind=tileset` 的 PNG blob（id≥1000，`assets/` 登记 license/source）。现代渲染器（2026-12-31 路线图切片 8）按 8×8 像素瓦片解码该 PNG：图片宽高必须非零且是 8 的倍数，瓦片按行优先编号（`row * columns + column`）；支持 RGBA、RGB、灰度+alpha、灰度（`EXPAND | STRIP_16` 处理调色板/tRNS，16 位降为 8 位），其他颜色类型视为无效。像素 RGBA 化后 alpha=0 视为透明，alpha=255 直接作为背景颜色，0<alpha<255 按 `(src*a + dst*(255-a) + 127)/255` 与已绘制像素（backdrop 或更早的背景层）混合（不按 NES 调色板重映射；2027-01-01 路线图切片 26 起）；`TileGrid.tilesets` 每格记录 tileset id，无项目 tileset 的房间/格子回退 NES CHR 瓦片渲染。房间 JSON 的 `tileset` 字段仍只引用 id；PNG 解码失败、尺寸非法、颜色类型不支持或未登记该 id 时该格回退 NES 路径。构建期（2026-12-31 路线图切片 10）对扩展名为 `.png` 或带 PNG 签名的项目资产校验 PNG 签名、长度≥24、首块为 13 字节 IHDR、宽高非零，`Tileset`/`SpritePage` 宽高必须为 8 的倍数，校验失败直接拒绝构建；非 PNG 的 Tileset 字节文件仍按作者声明的格式保留。项目 tileset 只在 Game 画面（含宽视口）渲染；开场（Intro）与进入窗（Entering）的 NES 调色板淡入不携带项目 tileset，背景仍走 NES CHR（2026-12-31 切片 8 P2-1）。
- 项目精灵页（2026-12-31 路线图切片 9）：`frames/<name>.json` 的 `FrameElement.asset` 可取 `6`（NES 精灵页，后端按 CHR 绘制）或项目 `kind=sprite_page` PNG 资产 id≥1000。项目 SpritePage 与项目 tileset 采用相同 PNG 语义（8×8 瓦片、宽高非零且为 8 倍数、RGBA/RGB/灰度+alpha/灰度、alpha=0 透明、alpha=255 实色、0<alpha<255 与已绘制像素混合、不重映射 NES 调色板；2027-01-01 路线图切片 26 起）；`FrameElement.index` 必须 < 256（`Sprite.tile` 的 bit 8 保留给 `SMALL_SPRITE_FLAG`，项目精灵页最多 256 个 8×8 瓦片），`flip_h`/`flip_v` 按瓦片翻转；`ContentPack::validate` 要求帧元素资产存在、`kind=sprite_page` 且为 `asset==6` 或 `asset>=1000`（asset 8..12 虽也是 SpritePage 但不属于帧表支持集）；现代渲染器按 `Sprite.asset` 选择项目 PNG 精灵页，缺失/非法/未注册时回退 NES CHR 精灵（`asset:None`），`priority`/OAM 顺序语义不变；帧表资产未登记时投影回退 NES 帧表（`modern_frames::frame_table` 仍要求 id6 SpritePage 存在）。
- `frames/<name>.json`：`{ "name": "samus_modern", "frames": [ { "name": "aim_up", "elements": [ {"asset": 6, "index": 13, "palette": 0, "x": 4, "y": 8, "flip_h": false, "flip_v": false, "layer": 0}, ... ], "bbox": {...} } ] }`；元素为已解析几何（ARM_TILES 排除/例外帧由导出器展开；`layer` 为同帧元素绘制顺序（aim 帧基准在前、手臂最后）；选择条件（含 frame 7 正面基准不镜像/手臂镜像例外）留在 render-scene 代码）；`game-core` 只存数值类型（`FrameTable/Frame/FrameElement`，`asset: u16`），`game-render-scene` 解释绘制（依赖方向 core ← render-scene）。

## 3. 素材管线与构建产物

### 3.1 构建输入与来源

`pack-tool build --profile dev|release --content data/content [--seed target/seed/content.json] [--rom path] --out target/content`：
- 读 `data/content/` 源（rooms/maps/areas/tilesets/frames/manifest/assets）。
- 若给 `--seed`：读 seed JSON，作为未覆盖对象的文件级 fallback；同 key 房间/同区地图/同区区域/同 id tileset/同 name 帧表由作者内容整份覆盖。
- NES 素材：`--rom` 时由 `game-data` 提取（图块/调色板/CHR/精灵；音频见 §7），注册到稳定逻辑 id（0..=999），sha256 缓存 `target/content/cache/`；仅在内容/seed 引用 NES tileset/palette/sprite/音频时需要 `--rom` 与 `--seed` 对应物，否则缺失自动以 validate 报错定位。
- 现代素材：读 `data/content/assets/` 与 `manifest.json` 登记（id 1000..=65535、name、kind、path、source、license、attribution），校验文件存在、license 非空、sha256 计算；与 NES 资产共用表；blob 去重。
- `--synthetic`：仅测试 fixture provider（伪造小内容，无 ROM）；不用于生产。

### 3.2 dev 与 release 产物

- **dev bundle**（`target/content/dev/`）：`content.json`（规范 `ContentPack` JSON）+ `assets/<sha256>.<ext>` + `assets/index.json`。
- **release pack**（`target/content/content.pak`）：单文件——魔数 `MDPK`、version u16、flags u16、规范 JSON 索引（`ContentPack` + 资产 id→{sha256,kind,byte_len,offset}）、对齐的 content-addressed blobs（按 sha256 排序去重）、末尾/头部完整性 sha256；确定性构建。
- 解码等价：dev bundle 与 release pack 解码出**相同 `ContentPack`**，其 canonical checksum 相等（测试断言）；pack 完整性 sha256 另行校验（损坏测试）。
- 发布：dev/release 产物目录与 `.pak` 均只在 `target/`，不入库。

### 3.3 内容构建校验

`pack-tool build` 全有或全无：解析源/seed → schema/引用/坐标校验 → 展开 tileset 元数据/门位置/对象 → 构建 grids/instances（cells + raw_only_cells）→ 统一 `resolve_cell_target` 与 `build_room_graph` 重算边 → `ContentPack::validate()`（含 areas/raw 一致性/resolver 分类）→ canonical checksum（规范序列化，不用 Debug 串）→ 写出产物+报告（含 seed 来源、作者覆盖对象清单、license 汇总）。无 overlay ops / attestation。

## 4. 房间内容生产流程

1. **种子参考（可选）**：开发者 `pack-tool import-nes --rom ... --out target/seed/` 得 seed JSON（含 `raw_only_cells`、NES tileset 元数据、provenance）；**seed 不入库**。可 `pack-tool build --profile dev --content data/content --seed target/seed/content.json --rom ...` 直接跑当前内容。
2. **接管与编辑**：要修改的房间/地图/区域在 `data/content/` 写同 key 文件（整份覆盖 seed）；新房间用 `128..=254`；改布局/对象/类型/现代对象；现代素材放 `data/content/assets/` 并在 manifest 登记许可。无需 NES Base、无 patch 语法。
3. **构建/验证**：`--profile dev` 产 dev bundle 给游戏/功能脚本；`--profile release` 产 `content.pak`；validate 失败给 (文件,字段,期望/实际)。
4. **存档**：v4 记 `RoomKey`+格+内容 schema 版本；房间被删/改号后旧档恢复明确报错（v3→v4 以 (room,cell) 迁移，冲突报错）；未来可绑定 checksum（§7）。

## 5. 与 NES 种子等价的关系（`content-equivalence`）

- Task 4 gate 比较 **Task 3 转换器输出（ROM→seed ContentPack）与旧 NES 解码 D_nes**（字段级 exhaustive、负向扰动、确定性、277 越界格/2278 实例等计数），与 `data/content/` 当前内容无关。
- Task 4.5 升 schema v2（`modern_objects=[]`、资产 hash/kind/source/license、空 frame table 可选、resolver 规则、`raw_only_cells` 表达、canonical checksum）并重算 `content-equivalence` 基线（基线由 Task 4 首次生成，4.5 更新并注明）。
- seed 可复现性：`import-nes` 两次输出字节一致（确定性 JSON 键序）；测试 `build(空作者内容, seed=import-nes(rom), rom)` 与 `convert(rom)` 产出 **同 `ContentPack`（v2 输出、房间/实例/边/raw_only/unresolved/checksum 全等）**；报告数值统计分别比较：`convert` 返回 `(ContentPack, ConversionReport)`、`build` 返回 `(ContentPack, BuildReport)`，两者 rooms_converted/instances/out_of_range_cells/unresolved_edges/legacy_quirks 与 `package_stats(&ContentPack)` 一致；`notes` 为人类可读日志不参与等价比较；seed JSON 不带报告；`import-nes` 后 seed 只做参考/fallback，编辑从 `data/content/` 覆盖。

## 6. 对 `verifier-content-overlay` 各轮复核的逐项回应（rd1–rd4）

| 复核发现 | 解决 |
|---|---|
| P0-A `maps` 无法表达 seed 277 越界 raw 格 | `maps` 增 `raw_only_cells[]`；seed 导入保留全部越界 raw；作者地图可省略即丢弃；测试覆盖 277 格 round-trip |
| P0-B 提交 NES 派生 seed 与 `.gitignore:1-2`/AGENTS §2 冲突 | **seed 不提交**（只在 `target/seed/`）；`data/content/` 只提交项目自有内容（重写/新增）；`--seed` 仅构建期可选 fallback；Task 4.5 同步 data/content 门禁（见 P1-7）；未来提交 seed 需用户明确豁免并改规则 |
| P1-1 丢 `OutOfRangeRoom` | resolver 规则：instance→Ok；raw==255→EmptyCell；raw≠255 无 instance 且该区存在该 index 房间→NoInstance；否则→OutOfRangeRoom（seed 277 格仍 OutOfRangeRoom；Task 4 等价保持） |
| P1-2 seed import 可复现性无验收 | 加确定性测试（两次字节一致）+ `build(empty,seed=import-nes(rom))==convert(rom)` 等价测试（Task 4.5 验收） |
| P1-3 资产 id 类型矛盾 | 统一 u16 逻辑 id（NES 0..=999 固定分配表入 spec；项目 1000..=65535 在 manifest 显式分配）；`name` 为稳定 key；`RoomDefinition.tileset`/`FrameElement.asset` 用 u16；license/attribution 入 AssetRef |
| P1-4 帧表能力不足 | 帧表只存已解析几何（含 `flip_v`、layer、bbox）；选择条件/53/0xF7 例外留 render-nes 代码；ARM_TILES 静态几何剔除由导出器展开；帧表元素仅 asset 6（NES 精灵页）且需资产表登记，缺失回退 NES；core 无 render 依赖 |
| P1-5 示例矛盾 | 示例 `room_type:"Save"`、save_station 仅 `modern_objects`、`objects` 仅传统对象；RoomType 显式、不推导 |
| P1-6 NES tileset 元数据位置 | NES tileset 元数据构建期生成到 `target/content/cache/`（不入库）；`data/content/tilesets/` 仅项目 tileset |
| P1-7 data/content 门禁时机 | 提前到 Task 4.5（与 schema v2 同阶段，gate 改动单独 commit）：`data-boundary`/新 `content-boundary` 扫 `data/content/**`（拒 ROM/`.pak`/大二进制；要求现代素材 license/source；生成物只允许 target/）、测试 fixture；`.gitignore` 加 `*.pak`/target 已有规则 |
| P1-8 计划 :122 旧路径 | 计划改 `target/content/`（dev/release）与 `target/seed/`（seed）；不再写 `assets/` |
| P1-9 `--rom`/`--synthetic` 语义 | `--rom` 仅在引用 NES 素材/seed 时必需；纯项目内容可无 ROM 构建；`--synthetic` 仅测试 fixture |
| P2 v4 checksum 矛盾 | §1 改「v4 记录 schema 版本；checksum 绑定 Task 5 决定」；§7 保留开放 |
| P2 CLI 不一致 | 统一 `--profile dev|release` |
| P2 缺 license/attribution | `AssetRef` 增 `license`/`attribution`；pack 保留 |
| P2 RoomKey 47..127 | 保留段，validate 拒绝；seed 0..=46，新 128..=254，255 保留 |
| P2 content-equivalence 基线 | Task 4 生成 v1 基线；Task 4.5 升 v2 重算并留 commit 说明 |
| P2 ContentAssets 去重/source | blob 按 sha256 去重；逻辑 id 保留各自 source/license/attribution；manifest 顺序确定 |
| P2 音频管线时机 | 明确 Task 4.5 不含音频管线（§7 开放）；本轮素材=图块/调色板顏/精灵/帧表 |
| P2 manifest schema | §2 manifest 字段：schema_version、作者内容元信息、assets 登记（id/name/kind/path/source/license/attribution）、可选 seed provenance（仅 target seed 文件） |
| P2 dev/release 等价 | canonical checksum 只覆盖解码后的 ContentPack；pack 完整性另以 sha256 校验；往返/损坏测试 |
| rd3 P1-1 conversion_report 与 checksum 等价 | `conversion_report` 移出运行时 ContentPack（v2）：`convert` 返回 `(ContentPack, ConversionReport)`、`build` 返回 `(ContentPack, BuildReport)`，报告写 `report.json`；seed JSON 不带报告；`build(empty,seed=import-nes(rom))` 与 `convert(rom)` 比较同 ContentPack；等价比较只比数值统计（rooms_converted/instances/out_of_range_cells/unresolved_edges/legacy_quirks 与 `package_stats(&ContentPack)` 一致），`notes` 不比较 |
| rd4 P1-1 报告比较语义 | 明确 `ConversionReport`（convert）与 `BuildReport`（build，含 rooms_from_seed/rooms_from_content/overridden 等计数与 notes）分离；等价测试比较 ContentPack 字节 + 数值统计，不做 notes 全等 |
| rd3 P1-2 content-boundary 未识别 seed JSON 被复制 | 门禁拒绝 `data/content/manifest.json` 的 `seed`/`seed_provenance` 字段与 `tilesets` 的 `source.kind=nes`；测试「复制 seed manifest 到 data/content → FAIL」；复制 seed 的 rooms/maps JSON 无扩展名可机械识别，明确为作者规范 + 人工 review 责任（后续可加 seed 指纹表）；生成物/ROM/pak 规则见上 |
| rd3 P1-3 帧表示例 asset id | 统一 NES 固定 ID 表：tileset 0、palettes 1..=5、sprites 6；示例 `asset: 6`；`ContentPack.assets` 改为 `assets: Vec<AssetRef>` 全局表，转换器同步 |
| rd4 P1-2 ARM_TILES 归属 | `ARM_TILES` 静态几何剔除由导出器展开进帧表（render-nes 不再剔除）；`game-render-scene` 只保留 pose/aim/shot/animation_frame(53/0xF7)/开火臂 等选择条件 |
| rd4 P1-3 项目 tileset 示例 id | `data/content/tilesets/<id>.json` 示例改为 `id: 1000`（≥1000 项目段），`<id>` 为 `ContentPack.assets` 全局 id；validate 校验 id 段与唯一性 |
| rd3 P2 计划落地记录/帧表选择契约/交付基线 | 计划头部同步 `--profile`/v2 字段；Task 5 改「几何迁入帧表、选择逻辑留 render-nes 并加渲染等价测试」；Task 5 接受 `data/content + target/seed`（种子由 ROM 构建期生成、不入库）的过渡产物，作者内容自足列为 §7 目标 |
| rd3 P2 manifest/tileset/areas/raw_only/阈值/音频 | manifest 合并规则见 §3.1；`tilesets` 仅 project；areas 校验 `start_cell` 必须有 instance 且 `start_room==instance.room`；`raw_only` raw!=255 且与房间存在时的 NoInstance 语义已注明；`content-boundary` 白名单扩展名/2MiB 阈值/项目 license 必填；音频管线 §7 后置且 Task 4.5 不含音频 |

## 7. 开放问题（明确后置）

1. **多屏/大房间（schema v3）**：`RoomInstance` 跨格/spans 与连续滚动；本轮 32×30 单屏限制。
2. **音频/音乐资产管线**：旧 NES 音频提取、现代音频格式/打包/播放器契约；Task 4.5 暂不做。
3. **存档 v4 细节**：是否绑定内容 checksum、不匹配策略；Task 5 决定。
4. **现代对象变体全集**：首批 `SaveStation`/`MapStation`；后续按需扩展（ChozoHint/门/机关等）。
5. **地图 UI（Task 7）**：待实现，使用新房间语义/RoomGraph；不属本轮。
6. **作者内容自足交付状态**：Task 5 过渡期允许 `data/content + target/seed` 构建产物（seed 由 ROM 构建期生成、不入库）；仓库作者内容最终是否自足（不依赖 ROM/seed）待后续决定。

## 8. 实施切片（Task 4.5 与 Task 5）

- **Task 4.5**：`game-core` schema v2（`serde` feature、`modern_objects`、全局 `assets: Vec<AssetRef>{id,name,kind,sha256,byte_len,source,license,attribution}`（NES 固定 id 表：0 tileset、1..=5 palettes、6 sprites；项目 1000..=65535）、`ConversionReport` 移出 ContentPack（`convert` 返回 `(ContentPack, ConversionReport)`，`build` 返回 `(ContentPack, BuildReport)`）、帧表数值类型、resolver 规则、validate 新规则、canonical checksum）；`pack-tool` 内容源（rooms/maps/areas/tilesets/frames）解析/校验/合并 seed fallback/编译（dev bundle、release pack、`import-nes` 输出 target/seed、`--profile`、`--rom` 可选）；素材 provider（ROM 构建期提取 + 项目 assets + sha256 去重 + license 校验）；`data/content` 门禁（单独 commit：data-boundary 扩展或新 gate + 测试 + `.gitignore` 调整）；synthetic fixture 测试（无 ROM）；spec `room-content-format.md` §3/§4.2–§4.4/§5 更新与转换器 v2 + `content-equivalence` 基线重算；独立 verifier 复核。
- **Task 5**（**2026-12-31 已完成**，见 §10 落地记录）：运行时只加载构建产物（默认自动发现 dev bundle 或 release pack，显式 `--content` 可覆盖）；删除 `ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 开关；`modern_frames.rs` 迁移至 `data/content/frames` 表；`SaveSnapshotV4` 与 v1–v3 迁移；渲染适配过渡期不变量；测试重建；每切片独立 verifier pass。
- **Task 6**：门禁/文档收尾（content-equivalence 文档、退役 NES contract/L4/unported!、README/plan）；Task 7 现代地图暂缓。（**2026-12-31 切片 1–3 已落地**：l4/completeness-ratchet/bankvars 退役，coverage 更名，assets/asset-pack 内容包口径；详见计划 Task 6。）

## 9. 验收判据

- `pack-tool build --profile dev|release`：同输入确定性；dev/release 解码同 `ContentPack`（checksum 相等）；pack 完整性校验；validate 通过；RoomGraph 重算；未知/悬空引用/越界坐标/重复格报错；seed fallback 覆盖语义测试；空作者内容+seed 与 convert 输出等价（Task 4.5）。
- `content-equivalence` 只验 seed 转换器，v2 基线重算 0 diff（`data/status/baselines/content_equivalence.json`）。
- 素材管线：NES 素材构建期提取缓存 target/、项目素材 license 登记、release pack 自包含；`data/content` 门禁通过（无 ROM 字节/.pak、license 齐全、生成物只在 target/）。
- 运行时无 ROM bank 读取；无 `ModernRules` 开关；存档 v4/v3 迁移测试；每步独立 verifier pass。（2026-12-31：Task 5A–5E 已实现并通过复核）

## 10. 落地记录（2026-12-31，Task 4.5）

- `game-core` `content::format` v2：`frames: Vec<FrameTable>`、`ContentPack` 无报告、全局 `AssetRef`、`ModernObject`、统一 resolver、validate 帧表/资产引用规则、`serde`/`serde_json` 必需依赖（Task 5A 复核起）、canonical checksum；`crates/pack-tool/src/{source.rs,build.rs,graph.rs}` + `crates/game-core/src/content/pack_format.rs`（Task 5A 迁入） 内容源编译/seed `import-nes`/`build --profile dev|release`/`content.pak` 读写/统一 RoomGraph 构建；`main.rs` 新 CLI；`data/content/manifest.json` 最小作者源（schema=2、assets=[]）。
- `import-nes --out target/seed` 输出确定性 seed（193 房/5 图/5 区/1 tileset/0 frames，checksum `3bd7cc6a…`）；`build --profile dev --content data/content --seed target/seed/content.json --out target/content` 产物与 seed 同 checksum（`target/content/dev/content.json` + assets + `target/content/report.json`）；真实资产测试 `build(空作者源, seed=import-nes(rom), rom) == convert(rom)` 通过。
- `content-boundary` 门禁落盘（单独 gate commit）：扫描 `data/content/**` 的白名单/尺寸/manifest/资产 license/seed 字段/`tilesets` source.kind/生成物规则；`gates/README.md` 同步、selftest 8 项正负 fixture；`.gitignore` 增 `*.pak`。
- 基线：`data/status/baselines/content_equivalence.json` 升 v2（`checksum=3bd7cc6a…`，因 ContentPack 增 frames 空表导致 canonical checksum 变更，属有意变更）；`rust_test_count` 1112→1126（新增 source 6/pack_format 3/build 5 单测）。Task 4.5 verifier 收口（2026-12-31）：`AssetKind` serde snake_case、`PackIndex` 版本字段/相对 offset/连续严格校验、dev 资产索引补 name/source/license/attribution、palette 省略默认 0 且加测试、等价参考 tile/palette 独立解码，checksum 重算为 b2044a879d4c…；`rust_test_count` 1126→1127。

## 11. 落地记录（2026-12-31，Task 5/6）

- **Task 5A**：`content::runtime` 安装/校验/清理 + `content::pack_format` 迁入 game-core；`--content dev|pak` 启动装载；`RoomState::load`/`load_room_layout`/地图/区域/滚屏/敌人伤害在已装内容包时走新内容模型（过渡期旧资产 fallback）；`serde`/`serde_json` 必需依赖；`game-core/tests/runtime_pack.rs` 3 项集成测试。【2026-12-31 Task 6 更正】过渡期旧资产 fallback 已删除：`RoomState::load`/`load_room_layout` 仅读已安装内容包，旧 NES 房间参考解码保留在 `crates/pack-tool/src/reference.rs`（转换参考）与 `crates/pack-tool/src/equivalence.rs`（等价器独立实现；门/电梯位域推导目前与 reference 同结论，属独立推导薄弱点，见 Task 6 复核 P3-3）。
- **Task 5B**：删除 `ModernRules`/`modern_rules`/`--modern-actions` 双路径，现代动作（下蹲/斜向瞄准/空中向下）无条件生效；删除 NES down-roll 旧测并重建滚球进入用例。
- **Task 5C**：`data/content/frames/samus_modern.json`（208 帧/1458 元素）；`game-render` 导出帧表类型，`SceneView.content` 携带 `ContentPack`；render-nes 由帧表驱动（pose/aim/shot/53/0xF7/34 选择条件保留，`ARM_TILES` 由导出器展开），frame 7 基准不镜像/手臂镜像，帧表需资产 6 精灵页登记否则回退 NES；等价测试与自包含导出器。
- **Task 5D**：`SaveSnapshotV4`（schema=4，content_schema_version，删除 NES viewport 页/scroll 字段，minimap 8×32×u32），V1–V3 读入迁移 + `validate_against(&ContentPack)`（`UnsupportedContentSchema`/`UnknownRoom`/`RoomCellMismatch`），5 区/电梯/存档点迁移用例基线 + 内容包加载集成测试。
- **Task 5E**：§3.4 布局投影/渲染等价不变量测试；清理 `unported!`/`GfxMem::unported`/`impl_gfx_mem!` 与历史注释。
- **Task 6**：l4/completeness-ratchet/bankvars 从 GATES 退役（脚本/基线保留历史证据）；`scenario-coverage-ledger`；`assets-manifest`/`asset-pack` 内容包口径；README/AGENTS/gates README 去保真更正；`completeness_cells` metric 保留历史下界 57（矩阵文件不得删除）。
- 验证（2026-12-31 Task 6 切片 7 后）：`cargo test --workspace --locked` 1113 passed/1 ignored（`rust_test_count` 基线 1114，随旧 NES loader 与载房工作量模型测试删除 retire）；`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0；`content-equivalence` 0 diff checksum `b2044a879d4c…`；`selftest` 100/100。
- 【2026-12-31 Task 6 切片 7】去 NES 保真收口：`game-core` 删除 NES 载房工作量/预冻结模型（`room_load_work_cycles`/`room_load_freeze_ticks`/`load_window_pre_freeze_ticks` 及旧校准测试），`sim` 载房窗口改为现代固定 0 预冻结拍；`RoomState::load`/`load_room_layout`/地图/区域/视口查询仅读已安装 `ContentPack`（无旧资产 fallback）；残余旧资产表读取登记为后续债务（见 `docs/design/modern-engine-capability-backlog.md` §11）。

## 12. 落地记录（2027-01-01，路线图切片 26/27）

- 切片 26：`game-render-modern` 对项目 PNG tileset/精灵页支持真实半透明混合（alpha=0 透明、0<alpha<255 与已绘制像素混合、alpha=255 原样），语义已同步 §2.3。
- 切片 27：`data/content` 入库首个示例项目 tileset 1000（`assets/tilesets/modern_tileset_1000.png` + `tilesets/1000.json`，manifest 声明 `kind=tileset`/`license=CC0-1.0`，名称 `modern.tileset.1000`）与作者原创房间覆盖 `rooms/4/40.json`（`tileset=1000`，原创布局，无 NES 对象）；PNG、tileset 通行元数据与房间布局均由 `tools/gen_modern_sample_content.py` 确定性生成，不读取/复制 NES seed 或 ROM 字节；`pack-tool build` 实测 `rooms=193 (content=1 seed=192)`、`tilesets=2 (content=1 seed=1)`、`assets_project=1`，并校验项目 tileset 的 `source.path`/`name`/`kind` 与 manifest 资产一致；`game-app` 集成测试断言项目资产 id1000 的 sha256/字节长度/PNG 头/许可/来源、运行时字节存在与房间 4:40 `tileset=Some(1000)`。
- 切片 28：`data/content` 增原创项目精灵页资产 1001（`assets/sprites/modern_samus_crouch_1001.png`，16×24、2×3 个 8×8 瓦片的程序生成蹲姿装甲，`kind=sprite_page`/`license=CC0-1.0`，名称 `modern.sprite.samus_crouch`），同样由 `tools/gen_modern_sample_content.py` 确定性生成、不读取 NES/seed 字节；`frames/samus_modern.json` 的 `crouch_idle` 帧改为 6 个 `asset=1001` 元素（index 0..5、x=-8/0、y=-12/-4/4、layer 0..5，移除原 NES 手臂元素），其余帧仍引用 `asset=6` 的 NES 精灵页重组；`pack-tool build` 实测 `rooms=193 (content=1 seed=192)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=2`、`unique_blobs=22`、checksum `cc3c739f5816e19fbd0f1a9f424bab017629729d14948bc63a4d44825b193d66`；`game-app/tests/content_assets.rs` 断言资产 1001 的 kind/sha256/license/source/PNG 尺寸与 `crouch_idle` 几何；`game-render-scene` 测试断言下蹲投影为 6 精灵且 `Sprite.asset=Some(1001)`（`NesRenderer` 诊断后端显式跳过 `Sprite.asset.is_some()` 的精灵；`game-render-modern` 用真实 1001 PNG 做解码/渲染回归）。
- 切片 36：`data/content` 增原创项目精灵页资产 1002（`assets/sprites/modern_samus_crouch_fire_1002.png`，16×24、2×3 个 8×8 瓦片、CC0-1.0，名称 `modern.sprite.samus_crouch_fire`），由 `tools/gen_modern_sample_content.py` 确定性生成、不读取 NES/seed 字节；`frames/samus_modern.json` 的 `crouch_fire` 前 6 个元素改为 `asset=1002`（index 0..5、x=-8/0、y=-12/-4/4、layer 0..5），第 7 个元素保留 NES 开火臂（`asset=6`/index 23/x=2/y=-4）；`game-app/tests/content_assets.rs` 断言资产元数据/PNG 尺寸/固定 sha256 与帧表 7 元素几何；`game-render-scene` 同步 `modern_content()`/`AUTHORED_FRAMES`/投影测试；`pack-tool build` 实测 `rooms=193 (content=1 seed=192)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=3`、`unique_blobs=23`、checksum `e5463e70a3f9884ec55eeee0254678642db47679a8c708e54d84fcc85ed02e19`。
- 切片 37：`tools/gen_modern_sample_content.py` 的 `build_room(index)` 同时生成两个原创作者房间覆盖 `rooms/4/40.json` 与 `rooms/4/41.json`；4:41 为 32×30 布局（墙面/地面 + 4 层平台，tileset 1000，无对象，不读取 NES/seed 字节）；`game-app/tests/content_assets.rs` 断言房间 4:41 存在、tileset=Some(1000)、尺寸 32×30、960 个 tile；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=3`、`unique_blobs=23`、`unresolved_edges=3603`、checksum `33f937c05ae064c2ba7ecd334671c170e2e998c5b2d684b1e869b183f3b5d878`。

- 切片 39：`data/content` 增原创项目精灵页资产 1003（`assets/sprites/modern_samus_aim_diag_up_1003.png`，16×32、2×4 个 8×8 瓦片、CC0-1.0，名称 `modern.sprite.samus_aim_diag_up`），由 `tools/gen_modern_sample_content.py` 确定性生成、不读取 NES/seed 字节；`frames/samus_modern.json` 的 `aim_diag_up_0` 帧改为 9 元素（8 个 `asset=1003` 躯干瓦片 x=-8/0、y=-16/-8/0/8、layer 0..7 + 1 个 NES 手臂 `asset=6`/index 105/x=4/y=-16/flip_h=true/layer=8）；`game-app/tests/content_assets.rs` 断言资产元数据/PNG 16×32/固定 sha256 与帧表 9 元素几何；`game-render-scene` 同步 `AUTHORED_FRAMES`/瞄准帧测试并更新导出器跳过作者帧；`pack-tool build` 实测 `assets_project=4`、`unique_blobs=24`、checksum `b87c8a1d595a0a91f32cfec0ab74b88e0b2662008494b5d34f19428ff51ca1b7`。
- 切片 40：`aim_diag_up_0`/`aim_diag_down_0`/`aim_down_0` 三个站姿瞄准帧统一复用原创项目躯干 1003（8 个 `asset=1003`/index 0..7/x=-8/0/y=-16+(i/2)*8/layer 0..7），手臂保留 NES `asset=6`/index 105 并随方向取 x=4/y=-16、x=4/y=0/flip_v、x=-4/y=0/flip_v（layer 8）；生成器 `build_aim_frame(name, arm_x, arm_y, arm_flip_v)` 确定性生成并同步 `samus_modern.json`，`AUTHORED_FRAMES`/导出器、`content_assets` 断言与 `game-render-scene` 三方向投影回归测试同步；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=4`、`unique_blobs=24`、checksum `798f9adbbeab9040138b51b0158c666a0b290894052458c7ed61bbd4711c9612`。
- 切片 41：`data/content` 增原创项目精灵页资产 1004（`assets/sprites/modern_missile_icon_1004.png`，8×8、1 个 8×8 瓦片、CC0-1.0，名称 `modern.sprite.missile_icon`，由 `tools/gen_modern_sample_content.py` 确定性生成）；现代 HUD 增导弹图标叠加：`Overlay::Sprite(SpriteOverlay{x,y,asset,index,flip_h,flip_v})`，`game-app::ui::hud_overlays(energy,missiles)` 在 `(8,216)` 输出 `asset=1004/index=0` 的 8×8 图标并把 `MISSILES` 文本移到 x=18；`game-render-modern::paint_overlays` 按项目精灵页 RGBA（alpha=0 透明、0<alpha<255 混合、flip/clip）绘制、`game-render-nes` 忽略；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=5`、`unique_blobs=25`、checksum `fed253f2427ba4f7c29fdf9279f5f7d5ebe1e35e520556ae6323fbca8e62c24c`。
- 切片 42：`crouch_aim_diag_up`/`crouch_aim_diag_down`/`crouch_aim_down` 三个蹲姿瞄准帧统一复用原创项目下蹲躯干 1001（6 个 `asset=1001`/index 0..5/x=-8/0/y=-12+(i/2)*8/layer 0..5），手臂保留 NES `asset=6`/index 105 并随方向取 x=4/y=-12/flip_v=false、x=4/y=-4/flip_v=true、x=-4/y=-4/flip_v=true（layer 6，bbox `{x:-8,y:-12,width:20,height:24}`）；生成器 `build_crouch_aim_frame(name, arm_x, arm_y, arm_flip_v)` 确定性生成并同步 `samus_modern.json`，`AUTHORED_FRAMES`/导出器、`content_assets` 断言与 `game-render-scene` 下蹲投影测试同步；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=5`、`unique_blobs=25`、checksum `1584ad6ea163cebeadbbfe96a34f4399725cd47f9c7d81cb3f89a1704d7633f2`。
- 【2027-01-02 更正】切片 28/36/39/40/42 引入的项目 Samus 精灵页 1001–1003、`crouch_fire` 帧与项目躯干方案已按用户要求删除；`data/content` 的 Samus 现代帧表全部复用 NES 精灵页 6（`crouch_idle` 7 元素，`crouch_aim_*` 各 8 元素），蹲姿前向开火不绘制额外枪管；`tools/gen_modern_sample_content.py`、`manifest.json`、`AUTHORED_FRAMES` 与相关测试同步清理。

- 切片 43：`data/content` 增原创项目精灵页资产 1005（`assets/sprites/modern_energy_icon_1005.png`，8×8、1 个 8×8 瓦片、CC0-1.0，名称 `modern.sprite.energy_icon`，sha256 `69297a696166c6d18ab72d96b8d3f213493975b1c9d0d9dddd2a94483d64929a`），由 `tools/gen_modern_sample_content.py` 确定性生成；现代 HUD 增能量图标叠加：`game-app::ui::hud_overlays(energy,missiles)` 在 `(8,208)` 输出 `asset=1005/index=0` 的 8×8 图标并把 `ENERGY` 文本移到 x=18（导弹图标仍在 `(8,216)`、导弹文本 `(18,216)`）；`content_assets` 断言 1005 元数据/PNG 8×8/固定 sha256，`ui`/`session` 测试断言图标与宽视口边界，`game-render-modern` 新增 `authored_project_sprite_page_1005_renders_hud_energy_icon_overlay`（1005 PNG 像素/alpha/翻转/裁剪）；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`tilesets=2 (content=1 seed=1)`、`frames=1 (content=1 seed=0)`、`assets_project=6`、`unique_blobs=26`、checksum `f318c00cf9787f62e697c06ad114423f1954cd03af56a0f4a01e0628a804a28d`。
