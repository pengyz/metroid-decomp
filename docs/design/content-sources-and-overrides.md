# 内容数据源、素材管线与房间内容所有权方案

> 2026-12-30 用户 m47913/m47925/m47972 决策：NES 转换内容与新增数据共存；**房间数据由项目完全接管**（后续会大幅修改房间布局，房间布局是内容改动重点）；素材管线同时覆盖旧 NES 素材与新增素材；开发格式是**可读 JSON 配置**，发布时打包成**运行结构**。本文吸收独立 `verifier-content-overlay` 复核（fail：2 P0 + P1/P2）后的修订版；实施落在 Task 4.5/Task 5（Task 4 仍只验 NES 种子转换器）。

## 1. 决策摘要

| 议题 | 决定 | 说明 |
|---|---|---|
| 房间内容所有权 | **项目完全接管**：`data/content/` 是唯一内容源；NES 转换只作**一次性种子导入**（seed）；不再有 Base 只读 + overlay 覆盖 + attestation 模型 | 房间布局可自由编辑；seed 转换等价由 Task 4 `content-equivalence` 验证转换器本身，不再约束已接管内容 |
| 内容源目录 | `data/content/{manifest.json, rooms/<area>/<index>.json, maps/<area>.json, areas/<area>.json, tilesets/, frames/, assets/}` | JSON 可读配置；逐房间文件便于 diff/编辑 |
| 房间 ID | `RoomKey{area: AreaId, index: u8}`：seed 导入用 NES 房号 `0..=46`；**新增房间用 `128..=254`**（文档约定，避免重导入 seed 覆盖）；`255` 保留；删除房间必须清理所有引用 | 复用 `ids.rs`/存档身份；旧 v3 存档引用被删房间时明确报错，不静默回落（见 §5） |
| 房间布局格式（dev JSON） | `RoomDefinition.width_tiles/height_tiles` 参数化；源文件 `layout.rows`（每行 width 个 token，`tileId[:palette]`）+ `objects`（像素坐标）+ 可选 `cell_overrides`；编译时由 `tilesets/<id>.json` 元数据填充 `TileCell.passable/collision_type/behavior_type` | 人类可读、可手改；编译产物是规范 `ContentPack`；本轮所有房间 `32×30`（validate 强制），多屏/大房间排 schema v3，不是本轮等价方案 |
| 地图格 | `maps/<area>.json` 以 `cells` 列表表达有房间的格（room key + `CellSpecials`）；编译生成 `AreaMapGrid`：有 instance 的格 `raw_room_number = instance.room.index`，空/无 instance 的格 `raw_room_number = 255` | 取代“现代格 raw=255+instance Some”。统一 resolver：**instance 优先**；`instance none && raw==255` → `EmptyCell`；`instance none && raw!=255` → `NoInstance`（仅 seed 越界格存在） |
| 地图格校验（validate） | `raw == instance.room.index`（有 instance 时）；`instance.room.area == grid.area`；instance 引用房间存在；门/电梯/开放边目标必须按同一 resolver 解析；补 areas 校验（`start_cell/start_room` 不悬空） | 修复 verifier P0-1/Q1/Q3 |
| 素材来源 | ① **NES 旧素材**：ROM 经 `game-data` 在构建期提取（不提交，缓存 `target/`；稳定逻辑 id 如 `nes.tileset.<n>`/`nes.palette.<bank>.<idx>`/`nes.sprites`）；② **新增素材**：`data/content/assets/`（PNG/JSON/音频，逐项登记 `source`/`license`） | 旧素材与新增素材共用一套资产表；源素材不进 `data/content/` |
| 开发/发布产物 | **dev 格式** JSON 源可读；`pack-tool build --dev` 输出 `target/content/dev/`（`content.json` + `assets/<sha256>.<ext>`）；`pack-tool build --release` 输出单文件运行结构 `target/content/content.pak`（magic/版本 + 规范 JSON 索引 + content-addressed blobs + sha256 校验）；两种产物经同一 loader 解码为同一 `ContentPack` | 开发期可用 dev bundle 快速迭代；发布用 pack；运行时只加载构建产物，不读 ROM bank |
| 资产表 | `ContentAssets`（schema v2）：逻辑 `id: u16` → `{kind, name, sha256, byte_len, source}`；重复 hash 去重；`RoomDefinition.tileset` 引用逻辑 id；`tilesets/<id>.json` 同时是 tile 元数据表 | 解决 id↔hash 映射与帧/tileset 引用；路径相对、顺序确定 |
| 现代动作帧 | 源 `data/content/frames/<name>.json`：显式绘制元素列表（tile 引用、palette、flip、偏移、层序，可表达 ARM_TILES 排除/例外帧/手臂帧）；`game-core` 存数值表类型，`game-render-nes` 负责解释与绘制（core 不依赖 render） | 修复 verifier Q4：帧表不只是 tile 表；依赖方向保持 `game-render → game-core` |
| 现代对象（存档站/地图站等） | schema v2 给 `RoomDefinition` 加 `modern_objects: Vec<ModernObject>`；首批：`SaveStation{pixel_x,pixel_y}`、`MapStation{pixel_x,pixel_y}`；`RoomType::{Save,Map}` 表示房间类型 | 房间类型/对象分离；坐标校验在房间像素范围内；后续扩展点明确 |
| Schema 版本 | `CONTENT_SCHEMA_VERSION=2`（Task 4.5）：新增 `modern_objects`、资产 `sha256/kind/source`、frame tables、resolver/validate 规则；seed 转换器（Task 3/4）同步输出 v2 并重算 `content-equivalence` 基线；多屏/大房间排 **v3** | 修复 verifier Q5：v2 与 v3 范围不重叠 |
| 与门禁关系 | `content-equivalence` **只验 NES seed 转换器**（ROM→ContentPack vs 旧解码，Task 4）；authored 内容正确性由 `pack-tool build` 校验（schema/引用/tile 元数据/RoomGraph 重算/checksum）、单元/集成测试与功能脚本保障；overlay attestation 取消 | 任务顺序：Task 4（v1 等价 gate）→ Task 4.5（schema v2 + 编译/素材管线）→ Task 5（运行时切换） |
| 版权与仓库边界 | `data/content/` 提交项目自有内容源（房间布局/地图/区域/tileset 元数据/现代素材，素材逐项许可；房间可源自 NES 导入但之后由项目接管、预期大幅改写；`manifest.json` 记录 seed 来源 hash 作 provenance）；NES 原始字节/ROM/`.pack`/生成 bundle 不入库（只在 `target/`）；`assets/*.pack` 既有 ignore 保留 | 修复 verifier P0-2/Q4 的版权路径矛盾；不提交使用 NES 素材的构建产物 |
| 运行时 | Task 5 起只加载构建产物（dev bundle 或 release pack，经 `--content <path>` 指定，不用 env 钩子）；`game-core` 内容模型 `serde` feature（纯数据、无 I/O）；存档 v4 绑定 schema 版本/内容校验；未知 RoomKey 明确报错 | 无 Base/覆盖分支；单一内容语义路径 |

## 2. 内容源目录与文件格式

```
data/content/
  manifest.json                 # schema、seed 来源(rom_sha256/converter_version)、少量默认值
  rooms/<area>/<index>.json     # RoomDefinition（layout.rows + objects + 元数据）
  maps/<area>.json              # AreaMapGrid 源：cells[]（map_x/map_y/room/specials）
  areas/<area>.json             # AreaDefinition
  tilesets/<id>.json            # tile 元数据表（tile_id → passable/collision_type/behavior_type）
  frames/<name>.json            # 现代动作帧/动画帧表
  assets/                       # 现代素材（PNG/JSON/音频）+ LICENSE/来源登记
```

### 2.1 房间文件（dev JSON）示例

```json
{
  "key": { "area": 0, "index": 9 },
  "width_tiles": 32,
  "height_tiles": 30,
  "base_palette": 0,
  "tileset": 0,
  "room_type": "Normal",
  "music": null,
  "effect": null,
  "layout": {
    "rows": [
      "13:0 13:0 13:0 ... (32 tokens)",
      "... (30 rows)"
    ],
    "cell_overrides": [
      { "x": 1, "y": 2, "passable": true, "collision_type": null, "behavior_type": null }
    ]
  },
  "objects": [
    { "kind": "door", "side": "Left", "lock_kind": "Blue", "pixel_x": 16, "pixel_y": 104, "raw_record_index": 0 },
    { "kind": "enemy", "slot": 0, "enemy_type": 5, "special_attributes": 0, "pixel_x": 120, "pixel_y": 88 },
    { "kind": "save_station", "pixel_x": 96, "pixel_y": 152 }
  ],
  "modern_objects": [
    { "kind": "save_station", "pixel_x": 96, "pixel_y": 152 }
  ]
}
```

编译规则：token `tileId[:palette]`（缺省 palette=0）→ `TileCell{tile_id, palette, passable, collision_type, behavior_type}`，后三项来自 `tilesets/<tileset>.json`（`tileset=null` 用默认 tileset），`cell_overrides` 单独覆盖该格；`objects` 区分传统对象（door/enemy/statue/pipe_bug_hole）与现代对象（`modern_objects`）；新房间只写 `modern_objects`。`layout.rows` 是权威源；`pack-tool` 提供 `export-dev`/`format` 保持与 `ContentPack` 一致（测试 round-trip）。

### 2.2 地图与区域文件

```json
// maps/0.json
{ "area": 0, "width": 32, "height": 32, "cells": [
  { "map_x": 3, "map_y": 14, "room": { "area": 0, "index": 9 }, "specials": { "special_doors": [], "power_ups": [], "special_spawns": [], "elevators": [], "tourian": [], "palette_change": false } }
] }
```

- 编译 `AreaMapGrid`：cells 列表外全部为空格（`instance=None`、`raw_room_number=255`）；`cells[]` 中每个有 `room` 的格生成 `RoomInstance{cell, room, specials}`，并令 `raw_room_number = room.index`。
- `RoomGraph` 由编译后的 maps + rooms 统一生成（门/电梯/开放边；算法共享 `docs/spec/room-content-format.md` §4.2–§4.4 的 resolver）；任何改动后重算，无“直接覆盖图”。
- 删除/移动格只改 `cells[]`；校验无悬空 room 引用、无重复格。

### 2.3 tilesets 与 frames

- `tilesets/<id>.json`：`{ "id": 0, "name": "...", "source": {"kind": "nes", "tileset": 0} | {"kind": "project", "path": "assets/tilesets/foo.png", "palette_path": "..."}, "tiles": { "<tile_id>": {"passable": true, "collision_type": null, "behavior_type": null} } }`；NES tileset 元数据由 `game-data` 在编译期生成缓存（`target/`）并写入 dev/release 包；项目 tileset 元数据+图来自 `data/content/assets/`。
- `frames/<name>.json`：`{ "name": "samus_modern", "frames": [ { "id": "aim_up", "elements": [ {"tile": {"asset": "nes.sprites", "index": 13}, "palette": 0, "x": 4, "y": 8, "flip_h": false, "layer": 0}, ... ], "bbox": {...} } ] }`；元素列表显式表达 `modern_frames.rs` 的 `ARM_TILES` 排除/例外帧/开火臂/调色板等，不再用代码硬编码组合。`game-core` 内容模型只存数值表（`FrameTable/Frame/FrameElement`，不含 render 类型）；`game-render-nes` 按 `(ModernPose, ModernAim)` 选 frame 并绘制。

## 3. 素材管线与构建产物

### 3.1 构建输入与来源

`pack-tool build --profile dev|release --content data/content --rom rom/Metroid (USA).nes --out target/content`（无 ROM 时只能 `--synthetic` 跑 fixture 测试）：
- 读 `data/content/` 源（rooms/maps/areas/tilesets/frames/manifest/现代 assets）。
- NES 素材：`game-data` 从 ROM 提取（图块/调色板/CHR/精灵/音频等），以稳定逻辑 id 注册并计算 sha256；缓存 `target/content/cache/`（不入库）。
- 现代素材：读 `data/content/assets/`，校验 manifest 中的 `source`/`license` 条目；计算 sha256。
- 所有被引用的资产（tileset、palette、sprite、frame、audio）必须能解析；缺报错。

### 3.2 dev 与 release 产物

- **dev bundle**（`target/content/dev/`）：`content.json`（规范 `ContentPack` JSON，可读/可 diff）+ `assets/<sha256>.<ext>` + `assets/index.json`；供开发调试/快速迭代（JSON 直接检查）。
- **release pack**（`target/content/content.pak`）：单文件二进制——魔数 `MDPK`、version u16、flags u16、规范 JSON 索引（`ContentPack` + 资产 id→{sha256,kind,byte_len,offset}）、对齐的 asset blobs（内容寻址、去重、按 sha256 排序）、末尾/头部 sha256（覆盖索引+blobs）；确定性构建（同一输入 → 同一字节）。内容检查器/运行时只读此文件。
- 共同语义：dev bundle 与 release pack 解码为相同 `ContentPack`（`pack-tool` 测试断言两者 checksum 一致）；内容模型与 serde 在 `game-core` `serde` feature 下，无 I/O；bundle/pack 读取由 app/pack-tool 负责。
- 发布：不把 dev bundle 的 JSON/资产目录或 `.pak` 提交进仓库；`.gitignore` 保持生成物只在 `target/`。

### 3.3 内容构建校验

`pack-tool build` 全有或全无：解析全部源 → 校验 schema/引用/坐标 → 展开 rooms（tile 元数据/对象）→ 构建 grids/instances（raw 规则）→ 统一 `build_room_graph` 重算边（resolver instance-first）→ `ContentPack::validate()`（含 areas 校验）→ 计算 checksum（规范序列化，不使用 Debug 串）→ 写出 dev bundle 与/或 release pack + 构建报告。无生成的 overlay attestation；“空覆盖恒等”变为“种子导入转换器等价”（Task 4）与“dev/release 产物一致”（Task 4.5 测试）。

## 4. 房间内容生产流程

1. **种子导入（bootstrap）**：`pack-tool import-nes --rom ... --out data/content`（或 `convert --source-format dev`）从 ROM 生成初始 `data/content/` JSON（rooms/maps/areas/tilesets 元数据），manifest 记录 `seed: {rom_sha256, converter_version}`。种子内容提交后由项目接管。
2. **编辑**：直接编辑 `data/content/` JSON（房间布局是重点）；新房间 `index 128..=254`，改布局/对象/类型/现代对象，改 `maps/*.json` 的格与 specials；现代素材放 `data/content/assets/` 并登记许可。无需同步 NES Base，也不存在 patch 语法。
3. **构建/验证**：`pack-tool build --profile dev` → 启动游戏（`--content target/content/dev`）或跑功能脚本；`pack-tool build --profile release` → 发布 `content.pak`；`validate` 失败给出 (文件, 字段, 期望/实际) 定位。
4. **存档**：v4 存档记录 `RoomKey`+当前格+内容 schema 版本（及可选内容校验）；房间被删除/改号后旧存档恢复明确报错；v3→v4 以 `(room, map_x, map_y)` 迁移，不一致时显式报错或用户选择回起点（默认报错）。Task 5 写入/测试。

## 5. 与 NES 种子等价的关系（`content-equivalence`）

- Task 4 gate 仍比较 **Task 3 转换器输出（ROM→seed ContentPack）与旧 NES 解码 D_nes**（字段级 exhaustive、负向扰动、确定性），与 `data/content/` 当前内容无关——内容接管后可自由偏离 NES。
- Task 4.5 引入 schema v2 后，转换器输出升级 v2（新增 `modern_objects=[]`、资产 hash/kind/source、frame table 可选为空），`content-equivalence` 基线重算；v1 不再作为运行格式（读取迁移仅测试）。
- `data/content/` 的种子文件由转换器导出（可选 `--format dev`）；导入后不做等价校验，改由编译校验 + 现代功能测试保证。

## 6. 对 verifier-content-overlay 复核的逐项回应

| 复核发现 | 本修订的解决 |
|---|---|
| P0-1 `raw=255+instance Some` 与 resolver/spec 冲突 | 取消该语义：有 instance 的格 `raw_room_number = room.index`；resolver 统一 instance 优先（instance none+raw255→EmptyCell；instance none+raw≠255→NoInstance）；Task 4.5 更新 spec §4.2–§4.4 与 `resolve_cell_target` 测试 |
| P0-2 Base JSON 无资产字节，build 无法构建 bundle | 取消 Base JSON 输入：build 输入 = `data/content/` 源 + `--rom`（NES 素材经 game-data 提取）+ 现代素材；输出 dev bundle/release pack 含资产字节；版权产物只在 `target/` |
| overlay ops 语义（null/patch/specials/record 序号等） | 取消 overlay ops 模型：内容为完整 authored 文件；无 patch/replace、无 raw_record_index 自建问题（对象自带序号/由编译按顺序分配） |
| Base checksum/attestation 闭包 | 取消 base 锁定与 overlay attestation；改为 seed provenance（记录 ROM hash/converter 版本）与编译校验（validate + 共享 graph builder + canonical checksum） |
| validate 缺 areas / raw 一致性 / RoomKey 边界 | 新增 validate 规则（raw==index、room.area==grid.area、areas start 校验、房间 index 0..=254、seed 0..=46/新增 128..=254 约定）；convert 的 Debug checksum 改规范序列化（Task 4.5） |
| 资产 id↔hash / 帧表所有权 / 依赖方向 / 版权路径 | 逻辑 id + sha256 映射（`ContentAssets` v2）、现代 assets 许可登记、帧表数值类型归 game-core/绘制归 render-nes（依赖方向不变）、NES 派生素材只落 `target/`；补 gate/测试检查（Task 4.5 单独 commit） |
| schema v1/v2 与多屏 v2 过载 | 统一 `CONTENT_SCHEMA_VERSION=2`（Task 4.5；含 modern_objects/资产/frames/validate）；多屏 v3 另行排期；多屏本轮明确 32×30 临时限制 |
| 存档 v3 RoomKey/旧档策略 | RoomKey 沿用；v4 记录 schema+内容校验；旧档未知/被删房间明确报错；迁移以 (room,cell) 为准，冲突报错 |
| 未决当已决 | 未定项列 §7（多屏 v3、音频资产管线、v4 细节、现代对象后续变体） |

## 7. 开放问题（明确后置）

1. **多屏/大房间（schema v3）**：`RoomInstance` 跨格/spans 与连续滚动；本轮 32×30 单屏是临时限制，不视为 MZM 多屏等价实现。
2. **音频/音乐资产管线**：旧 NES 音频从 ROM 提取；现代音频（WAV/OGG/JSON 序列）格式、打包与播放器契约留 Task 4.5/5 细化。
3. **存档 v4 细节**：是否绑定内容 checksum、支持“内容不匹配仍加载”策略；默认仅报警告/报错待 Task 5 细化。
4. **现代对象变体全集**：首批 `SaveStation`/`MapStation`；后续 `ChozoHint`/门/机关等按需扩展。
5. **地图 UI（Task 7）**：待实现，使用新房间语义/RoomGraph；不属本轮。

## 8. 实施切片（Task 4.5 与 Task 5）

- **Task 4.5**：`game-core` schema v2（serde feature、modern_objects、ContentAssets hash/kind/source、FrameTable 数值类型、validate 新规则、instance-first resolver）；`pack-tool` 内容源模型（rooms/maps/areas/tilesets/frames）/编译→dev bundle 与 release pack（含资产 provider：ROM+project、内容哈希、确定性、报告）/`import-nes` 种子导出/CLI；synthetic fixture 测试（无 ROM）；更新 spec `room-content-format.md` §3/§4.2–§4.4/§5、converter 输出 v2 与 content-equivalence 基线；独立 verifier 复核。
- **Task 5**：运行时只加载构建产物（`--content` dev bundle 或 release pack）；游戏内读取 ContentPack；删除 `ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 开关（现代动作无条件）；`modern_frames.rs` 迁移至 `data/content/frames` 表；`SaveSnapshotV4` 与 v1–v3 迁移；渲染适配过渡期不变量；测试重建；每切片独立 verifier pass。
- **Task 6**：门禁/文档收尾（data-boundary 改检查 `data/content` 资产与产物边界、更新 `content-equivalence`/docs/README/plan、清理 `unported!`、NES contract/gates 退役等）；Task 7 现代地图暂缓。

## 9. 验收判据

- `pack-tool build --dev/--release`：同输入确定性输出；dev/release 解码同 `ContentPack`；validate 通过；RoomGraph 由内容重算；未知/悬空引用/越界坐标/重复格报错。
- `content-equivalence` 继续只验 NES seed 转换器（v2 更新后 0 diff 基线 `data/status/baselines/content_equivalence.json` 重算）。
- 种子导入→`data/content/` 后房间可编辑（修改布局/对象/现代对象/地图格）并由构建重算；空种子+现代内容可编译（无 NES 依赖的 synthetic fixture 常跑）。
- 素材管线：NES 旧素材从 ROM 构建期提取、现代素材许可登记、release pack 自包含且 sha256 校验通过；仓库只提交 `data/content/` 项目源、不含 ROM 原始字节/生成包。
- 运行时无 ROM bank 读取路径；无 `ModernRules` 开关；存档 v4/v3 迁移测试通过；每步独立 verifier pass。
