# 内容包运行产物格式（MDPK，Task 4.5）

> 来源：`docs/design/content-sources-and-overrides.md` §3.2；Task 4.5 实施细化。**本文件是内容构建产物格式的唯一规格**（`ContentPack` 数据模型见 `docs/spec/room-content-format.md`）。发布产物只写入 `target/`，不入库。

## 1. dev bundle（`pack-tool build --profile dev --out target/content`）

```
target/content/dev/
  content.json          # 规范 ContentPack JSON（schema v2，含 checksum；无报告字段）
  assets/index.json     # 资产 id/name/kind/sha256/byte_len/source/license/attribution + blob 文件路径（AssetIndex/AssetIndexEntry，见 pack_format.rs）
  assets/<sha256>.<ext> # content-addressed blobs（按 sha256 去重；ext: png/json/bin 等）
target/content/report.json  # BuildReport（包外；不内嵌 ContentPack）
```

## 2. release pack（`pack-tool build --profile release --out target/content`）

单个文件 `target/content/content.pak`（无先导长度也可独立解析）：

| 偏移 | 字段 | 说明 |
|---|---|---|
| 0 | `magic: [u8;4]` | `MDPK` |
| 4 | `pack_format_version: u16` | `1`（与 `CONTENT_SCHEMA_VERSION` 独立） |
| 6 | `flags: u16` | `0`（保留） |
| 8 | `index_len: u32`（小端） | 其后 JSON 索引字节长度 |
| 12 | `index_json: [u8; index_len]` | 规范 JSON 索引（见下） |
| 12+index_len | 对齐到 8 字节后的 blobs | 按 `sha256` 字典序排序；每个 blob 原始字节；重复 sha256 只存一份 |
| 末尾 32B | `integrity_sha256: [u8;32]` | 覆盖以上全部字节（含 blobs）的 sha256；解码前校验 |

`index_json` 规范字段（serde 序列化，键序稳定）：

```json
{
  "content_schema_version": 2,
  "pack_format_version": 1,
  "content_pack": { "...ContentPack（checksum 已计算）..." },
  "assets": [
    { "id": 0, "sha256": "…", "kind": "tileset", "byte_len": 4, "offset": 8, "ext": "bin" }
  ]
}
```

- `offset` 是 blob 在**解码后偏移表**中的位置（从第一个 blob 起算，文件绝对偏移 = `12+index_len` 向上对齐 8 字节 + `offset`）；blobs 解码后拼接顺序同 `assets` 按 sha256 排序。
- 解码等价：dev bundle 与 release pack 解码出**相同 `ContentPack`**（canonical checksum 相等；由 `decode_pack` API 与 build 往返测试断言）。
- 完整性：`integrity_sha256` 校验失败报错；截断/多余字节报错；`content_schema_version != CONTENT_SCHEMA_VERSION` 报错。
- 确定性：同输入两次构建字节全等（index 键序/资产排序/对齐/尾部 hash 全部确定性）。
- release 构建也写包外 `target/content/report.json`（BuildReport）；不嵌入 `ContentPack`。

## 2.1 运行时资产加载（2026-12-31 现代渲染内容资产切片）
- 项目 tileset 资产（`id >= 1000`，`kind=tileset`）：`game-app::load_content_bundle` 已把 blob 收进全局资产表；`game-render-modern` 解码 PNG（宽高非零且为 8 的倍数，支持 RGBA/RGB/灰度+alpha/灰度，`EXPAND|STRIP_16` 后 RGBA 化；alpha=0 透明，alpha=255 实色，0<alpha<255 按 `(src*a + dst*(255-a) + 127)/255` 与已绘制像素混合（2027-01-01 切片 26））生成每格背景瓦片，透明像素露出 backdrop/下层的合成按 `TileGrid.tilesets` 逐格选择；PNG 格式非法、尺寸非法、颜色类型不支持/资产缺失时回退 NES CHR 渲染（不因项目纹理损坏中断启动）。
- 项目精灵页资产（帧元素 index 必须小于 256；`Sprite.tile` 的 bit 8 保留给 `SMALL_SPRITE_FLAG`）（`id >= 1000`，`kind=sprite_page`，2026-12-31 路线图切片 9）：帧表 `FrameElement.asset` 可引用项目 SpritePage PNG（8×8 瓦片，PNG 语义同项目 tileset：宽高非零且为 8 的倍数、RGBA/RGB/灰度+alpha/灰度、alpha=0 透明、alpha=255 实色、0<alpha<255 与已绘制像素混合、不重映射 NES 调色板、`flip_h`/`flip_v` 翻转）；`ContentPack::validate` 校验帧元素资产存在、`kind=sprite_page`、`asset == 6 || asset >= 1000` 且 `index < 256`。现代渲染器按 `Sprite.asset` 选择项目 PNG 精灵页并在 `draw_sprite` 中绘制，缺失/非法/未注册时回退 NES CHR 精灵；`asset: None` 仍走 NES CHR（`nes.sprites` id6）。
- 项目 PNG 资产构建期校验（2026-12-31 路线图切片 10）：`pack-tool build` 对扩展名为 `.png` 或带 PNG 签名的项目资产校验 PNG 签名、长度≥24、首块为 13 字节 IHDR、宽高非零，`kind=tileset`/`kind=sprite_page` 宽高必须为 8 的倍数，失败拒绝构建；其余颜色类型/调色板等完整解码校验仍由运行时渲染器完成（非法/损坏回退 NES CHR）。


- `game-app::load_content_bundle(path)`：目录按 dev bundle 读 `content.json` + `assets/index.json` + 各 blob；文件按 release `.pak` 解码 blobs；返回 `(ContentPack, BTreeMap<u16, Vec<u8>>)`（资产 id → 原始字节）。
- 校验：pack `validate`/`verify_checksum`；dev `index.schema_version/pack_format_version/content_checksum` 与 pack 一致，条目与 `ContentPack.assets` 逐字段一致，blob 文件名 `<sha256>.<ext>` 安全（无路径分隔/`..`，扩展名 ASCII 字母数字），blob 长度与 sha256 与资产表一致；release blob 长度与 sha256 校验。
- `install_content_pack_from_path(path)` 同时安装 pack 与全局资产字节（`game-app::installed_content_assets()`）；失败保持原安装状态。
- NES 固定资产 `7=nes.gfxinfo`（29×7B，`kind=Other`，`GeneratedFromRom`）随内容包携带，供 `game-render-modern` 构建 CHR；dev 与 release 产物均含该 blob。
- NES 投影/标题固定资产（`GeneratedFromRom`，2026-12-31 路线图切片 5 新增）：`8..=12=nes.enemy_sprites.0..4`（`SpritePage`，5 区敌人精灵复合块）、`13=nes.pal.data`（`Palette`）、`14=nes.pal.offs`（`Other`，159×8B）、`15=nes.intro_screen`（`Other`）、`16=nes.start_screen`（`Other`）、`17=nes.intro_stars_data`（`Other`，160B）、`18=nes.intro_star_palettes`（`Palette`，80B）；`game-render-scene` 的 `NesContentAssets` 从这些资产读取投影/标题/调色板数据（未安装内容资产时保留 game-data 过渡回退；产品/契约组合根在安装内容包后调用 `install_content_assets` 并检查返回值，失败即拒绝启动，不对产品路径回退 game-data；首次安装生效，运行时不支持热切换）。 另有过渡桥接资产 `19=nes.runtime_pack`（`Other`，完整 NES 运行时资产包原始字节）：`game-app::install_content_pack_from_path` 安装内容包时把它装入 `game-data` 全局包视图（`game_data::pack::init_from_bytes`），使 `game-core` 现存 `game_data::assets::*` 访问器的数据源来自 ContentPack；若全局包已加载且与内容包字节不一致则报错（避免开发机资产包污染发布内容）。含 NES 资产（`id < 1000`）的内容包必须携带 `nes.runtime_pack`：缺失时 `game-app::install_content_pack_from_path` 拒绝安装并给出 pack-tool 重建命令（含资产 id 校验），避免产品路径静默回退磁盘 `assets/metroid.pack`；纯项目内容包（仅 `id >= 1000`）可以不携带该资产，此时不安装 NES 包视图，`game-core` 若在运行期访问 NES 表会在 `game_data` 层报未就绪（测试/离线工具仍可回退磁盘 `assets/metroid.pack`）。

## 3. 校验清单

- `magic`/version/flags/index_len 边界；JSON 解析严格（未知字段按 `serde` 规则拒绝或记录）；index 内 sha256/byte_len/offset 连续且无重叠；每个 blob 的 sha256 与文件名一致；尾部完整性 hash 覆盖全部前导字节；`ContentPack::validate()` 通过；`verify_checksum()` 通过。
- 测试（Task 4.5）：dev/release 往返一致；损坏尾部 hash FAIL；篡改 blob FAIL；截断 FAIL；不同构建两次字节一致；缺 blob FAIL。

## 4. 实现落点（Task 4.5，2026-12-31）

- 实现：`crates/game-core/src/content/pack_format.rs`（原 `crates/pack-tool/src/pack_format.rs`，Task 5A 迁入游戏内核，`encode_pack`/`decode_pack`，单元测试 3 项）、`crates/pack-tool/src/build.rs`（dev bundle/release pak 写出与 `report.json`，往返测试 2 项）。
- index 中 `kind` 为 `AssetKind` serde 标签（snake_case：`"tileset"`/`"palette"`/`"sprite_page"`/`"image"`/`"frame_table"`/`"audio"`/`"other"`）；`offset` 自第一个 blob 起算（8 字节对齐），解码校验版本字段、`deny_unknown_fields`、偏移连续无重叠且 blob 区恰好填满到尾部。
- 确定性/完整性/篡改/截断测试在 `build::tests`；`pack-tool equivalence --synthetic` 独立于 ROM 运行。
