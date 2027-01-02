# 仓库结构地图：crate 边界与概念所有权

> 面向读代码的人：先看这张地图，再决定去哪个 crate。依赖方向由 `gates/cli.py` 的
> `dependency-direction` 与 `gates/architecture_boundary.py` 机械检查，本文与门禁一致；
> 概念归属见 [concept-ownership.md](concept-ownership.md)。
>
> 【2026-12-30 D0.1】原 `game-engine` 已并入 `game-core`（视口/相机/小地图投影/模式移入
> `crates/game-core/src/{viewport,camera,map,mode}.rs`）。
> 【2026-12-30 D0.2】原 `game-domain` 已按概念所有权解散并入 `game-core` 对应概念模块
> （见 [de-nes-fidelity.md](../superpowers/plans/2026-12-30-de-nes-fidelity.md) §1.2 与 Task 0）。
> 相关：[modern-architecture-foundation.md](modern-architecture-foundation.md)、
> [modern-rewrite-charter.md](modern-rewrite-charter.md)、[legacy-retirement-ledger.md](legacy-retirement-ledger.md)。

## 摘要

本仓按**概念所有权**拆 crate：`game-core` 是规则、状态、内容模型与引擎语义（视口/相机/地图投影/模式）的唯一所有者；
`game-data` 负责 ROM 原始数据解析；`pack-tool` 负责 ROM → 资产包转换；`game-render` 是中立呈现契约，`game-render-scene` 是共享场景投影/内容资产支持，
`game-render-nes` / `game-render-modern` / `game-audio-apu` 是后端；`game-app` 负责会话装配，`game-pc` 与 `game-contract` 是组合根。
保真时代遗留的按层拆 crate（`game-engine`、`game-domain`）已按 D0.1 / D0.2 清理。

## 分层总览

```
┌──────────────────────────────────────────────────────────────┐
│ 组合根 / 入口                                                 │
│ game-pc（窗口/headless）      game-contract（契约测试台）        │
└───────────────────────────┬──────────────────────────────────┘
                            │
┌───────────────────────────▼──────────────────────────────────┐
│ 装配层 game-app（SimSession / 驱动 / 脚本 / UI / 场景投影）      │
└───────┬──────────────┬──────────────┬──────────────┬─────────┘
        │              │              │              │
┌───────▼───────┐ ┌─────▼────────┐ ┌─▼────────────┐ ┌▼──────────┐
│规则/状态/内容  │ │呈现契约       │ │平台 trait     │ │数据解析    │
│game-core      │ │game-render    │ │game-platform  │ │game-data   │
│(data)         │ │(core)         │ │               │ │            │
└───────┬───────┘ └─────┬────────┘ └┬──────────────┘ └───────────┘
        │               │           │
┌───────▼───────┐ ┌─────▼────────┐ ┌─▼────────────┐
│保真后端        │ │保真音频后端    │ │平台壳         │
│game-render-nes│ │game-audio-apu │ │game-shell-pc  │
│(data+render)   │ │(render+core)  │ │(platform)     │
└───────────────┘ └──────────────┘ └───────────────┘
```

工具 crate（不在运行时链路）：`pack-tool`（ROM → 资产包）、`game-tools`（观察面 dump/state 读取）。

## crate 职责

| crate | 职责 | 依赖 |
|---|---|---|
| `game-core` | 规则、状态、内容模型与引擎语义：玩家、敌人、门/电梯/滚屏、相机/地图投影/模式/视口、密码、流程、结局、领域值对象与纯编解码 | `game-data` |
| `game-data` | ROM 原始数据解析（房间/结构/metatile/CHR、敌人表、世界图、声音表） | 无内部依赖 |
| `game-render` | 中立呈现契约：场景/视图数据与 `Renderer`/`AudioRenderer` trait | `game-core` |
| `game-render-scene` | 共享场景投影/内容资产/标题/调色板支持（`ModernSceneProjection`、`install_content_assets`；不实现 `Renderer`） | `game-data` + `game-render` |
| `game-render-nes` | NES 保真呈现后端（PPU/OAM/VRAM/GFX 诊断渲染；`--index-face` 诊断仍用） | `game-data` + `game-render` + `game-render-scene` |
| `game-render-modern` | 现代呈现后端（无 NES 每线 8 精灵/OAM 抢占限制；默认渲染器；重导出共享场景投影/内容资产） | `game-data` + `game-render` + `game-render-scene` |
| `game-audio-apu` | 保真音频后端：2A03 APU 状态机与混音 | `game-render` + `game-core` |
| `game-app` | 应用装配：会话、驱动、脚本、UI、core 状态到 `SceneView` 的投影 | `game-platform` + `game-core` + `game-data` + `game-render` |
| `game-platform` | 平台壳 trait（video/audio/input/clock）与泛型运行环 | 零内部依赖 |
| `game-shell/game-shell-pc` | PC 平台壳实现（minifb 窗口/键盘/时钟；键位重绑定/JSON 配置） | `game-platform` + `minifb` + `serde`/`serde_json` |
| `game-contract` | 表现层契约测试台：manifest/观测器/headless 采集 | 组合根 |
| `game-pc` | 产品入口（窗口/headless） | `game-app` + `game-audio-apu` + `game-platform` + `game-render-modern`（默认渲染器 + 场景投影）+ `game-render-nes`（仅 `--index-face` 诊断渲染器）+ `game-shell-pc` |
| `game-tools` | 观察面工具 Rust 基座（dump/state/事件读取） | 工具，独立 |
| `pack-tool` | ROM 资产提取（ROM → 资产包） | `game-data`（extract feature） |

依赖方向硬规则（`gates/cli.py` 的 `DEP_FORBIDDEN` 与 `gates/architecture_boundary.py` 的 `STRICT_DIRS`）：

- `game-core` 只依赖 `game-data`，不依赖 render/app/platform。
- `game-render` 只依赖 `game-core`；`game-render-scene` 依赖 `game-render`+`game-data`（共享呈现支持，不是后端）；`game-render-nes`/`game-render-modern` 依赖各自契约/数据/共享场景支持，不依赖规则内核；`game-audio-apu` 依赖 `game-core` 的类型属 D0.2 后的登记例外。
- `game-app` 不依赖具体呈现/音频/平台后端（后端经 trait 注入）。
- `game-pc`、`game-contract` 是组合根；`game-pc` 不直接依赖 core/data/render/domain。
- 生产逻辑（`crates/*/src/`）禁止 `std::env::var*` 诊断钩子；strict 目录禁 NES 机器标识符与地址字面量。
- 现代渲染状态（2026-12-31 路线图切片 6）：`game-pc` 默认会话与 `game-contract` 已改用 `game_render_modern::ModernSceneProjection`（共享 `game-render-scene` 的投影/标题/调色板/内容资产）；`game-render-nes` 仅保留 `NesRenderer` 供 `--index-face` NES PPU 诊断，不再承载场景投影；`game-render-modern` 从运行时 ContentPack 全局资产（id0 `nes.tileset.0` + id7 `nes.gfxinfo`）构建 CHR；共享场景投影经 `game-render-scene::content_assets` 读取 ContentPack 的 NES 投影/标题/调色板/GFX 资产（id0/1..=5/6/7..=18），仅在未安装内容资产时保留 `game-data` 过渡回退（产品入口 `game-pc` 默认自动发现内容包（显式 `--content` 可覆盖）与 `game-contract` 均检查 NES 内容资产安装失败即报错）；ContentPack 另携带 `19=nes.runtime_pack`（完整 NES 运行时资产包原始字节），由 `game-app::install_content_pack_from_path` 安装到 `game-data` 全局包视图，`game-core` 现存 `game_data::assets::*` 表读取因此来自 ContentPack 而不是磁盘资产包（含 NES 资产（`id < 1000`）的内容包缺失该资产时 `game-app::install_content_pack_from_path` 拒绝安装并给出 pack-tool 重建命令（2026-12-31 verifier-slice7 收口）；纯项目内容包不提供该资产时不初始化 NES 包视图，产品路径应避免在无 NES 资产的内容上访问 NES 表）；`game-data` 的 `init_from_env`/磁盘 `assets/metroid.pack` 仅保留给测试与离线工具，`game-core` 的 `game_data::assets::*` API 名称仍属过渡（后续现代化资产管线再更名/迁表）。`game-render-modern` 与 `game-render-nes` 的 GFX id 常量仍重复（待共享常量源）；`data/status/layer-ledger.json` 的 `game-render-modern`/`game-render-scene.admission.zero_diff_evidence` 暂沿用 NES 模板路径（现代渲染不以 FCEUX 零差为验收，后续补现代证据或改口径）。
- 现代精灵 PNG（2026-12-31 路线图切片 9）：`Sprite` 增 `asset: Option<u16>`（`Some(id)` 为项目 `kind=sprite_page` PNG，`None` 为 NES CHR）；`modern_frames::place` 接受 `asset==6` 与 `asset>=1000` 并把非 6 资产写入 `Sprite.asset`；`ContentPack::validate` 校验帧元素资产 `kind=sprite_page`、支持集 `asset==6 || asset>=1000` 且 `index<256`；`game-render-modern` 以 ContentPack 项目 PNG 精灵页绘制 `draw_sprite`（8×8 瓦片、alpha=0 透明、alpha=255 实色、0<alpha<255 与已绘制像素混合、flip 支持；缺失/非法回退 NES CHR），`priority=false` 仍只画在背景透明处；测试覆盖项目精灵绘制/透明、缺失回退与 priority。`game-render-scene` 投影把资产 id 透传给 `Sprite`；`FrameTable` 资产仍检查 `asset==6` 存在性，帧元素样式选择条件保持在 render-scene。
- 项目 PNG 资产构建期校验（2026-12-31 路线图切片 10）：`crates/pack-tool/src/build.rs` 对扩展名为 `.png` 或带 PNG 签名的项目资产校验头部（长度≥24、PNG 签名、首块 13 字节 IHDR、宽高非零，`Tileset`/`SpritePage` 宽高为 8 的倍数）；非 PNG 的 Tileset 作者字节文件保留；构建期只校验头部，完整解码在运行时，解码失败回退 NES CHR。
- 现代窗口缩放设置（2027-01-01 路线图切片 29）：`UiSettings.scale: u8`（默认 2，`INPUT_CONFIG_SCALE_LEVELS=4`，`compile` 校验 1..=4）；`game-app` `SettingsMenuItem::Scale` 在 VOLUME 后、BACK 前，`settings_menu_overlays(..., scale)` 显示 `SCALE: {n}x`，会话 A 键循环 1→2→3→4→1 并置 settings dirty；`SimSession::scale()/set_scale()`（clamp）；`game-pc` `--scale N` 限 1..=4 并覆盖配置、`persist_settings` 写回 `settings.scale`、`run_window` 检测会话缩放变化后用 `PcShell::with_frame_options` 热重建窗口/重新设置绑定/重开实时音频；跨 crate 测试守护 `INPUT_CONFIG_SCALE_LEVELS == game_app::ui::SCALE_LEVELS` 与默认值；`resolve_initial_scale`/`initial_scale_from_args`/`scale_change`/`window_pixel_size` 单测覆盖初始缩放优先级（已解析 CLI 参数经 `initial_scale_from_args` 覆盖配置档位）、同档位不重建与 1x..=4x 窗口像素（256×224→256×224/512×448/768×672/1024×896，宽屏 2x=768×448）；CLI 非法值/缺值 stderr、headless 不改写配置、会话回绕与 clamp、持久化到 `settings.scale` 均有自动化回归。
- 现代输入配置（2026-12-31 路线图切片 13）：`crates/game-shell/game-shell-pc/src/input_config.rs` 定义 `InputConfig{schema_version,bindings}`/`InputBindings`/`CompiledInputBindings`，支持 13 个动作（a/b/select/start/up/down/left/right/save/load/map_toggle/diagonal_aim_1/2）的键名解析、重复/未知校验、`rebind`、缺失文件默认与 `save_atomic` 原子写回；`PcInput` 持编译后绑定并按绑定轮询（默认键位与旧行为一致）；`game-pc` 增 `--config PATH`（默认 `./config.json`）与可重复 `--rebind ACTION=KEY`（加载→重绑定→校验→写回，失败不改写配置/不写文件）；手柄与现代按钮仍未支持（后续能力切片）。
- 现代 UI 文本标签（2026-12-31 路线图切片 12）：`game-app/src/ui.rs` 的 `pause_map_overlays` 在暂停地图底板/网格之后追加 `Overlay::Text("PAUSE MAP", x=8, y=6, 白, scale=1)`；`save_feedback_overlays` 在左上角色块之后追加 `Overlay::Text` 标签（`SaveFeedbackKind::label`：`SAVED`/`LOADED`/`FAILED`，x=20, y=6，颜色与反馈色一致）；NES 诊断后端仍忽略 `Overlay::Text`（NES 像素输出不变），现代渲染器按 5×7 字体绘制；UI 测试更新暂停地图/存档反馈叠加层断言并覆盖三种标签/颜色。
- 现代 UI 文本叠加层（2026-12-31 路线图切片 11）：`game-render` 新增 `TextOverlay{x,y,text,color,scale}` 与 `Overlay::Text`（`Overlay` 不再 `Copy`）；`game-render-modern` 内嵌 5×7 位图字体（A-Z、0-9、常用标点；小写映射大写、未知字符留空前进），支持整数缩放、`\n` 换行、可见视口裁剪与 `y_base` 偏移，按实色绘制不做混合；`game-render-nes` 诊断后端忽略 `Overlay::Text` 保持 NES 像素输出；测试覆盖文本图元记录、缩放/新行/裁剪/未知字符与现代/NES 后端行为。
- 现代项目 tileset 背景（2026-12-31 路线图切片 8）：`TileGrid` 带逐格 `tilesets: Vec<Option<u16>>`、`PageGrid` 带 `tileset: Option<u16>`；`game-app` 从 `ContentPack` 房间定义填充项目 tileset（仅 `id >= 1000`，NES tileset 0 视为无），`game-render-scene` 投影逐格携带；`game-render-modern` 从 ContentPack 全局资产中解码项目 tileset PNG（`png` crate，宽高非零且为 8 的倍数，支持 RGBA/RGB/灰度+alpha/灰度，`EXPAND|STRIP_16` 后 RGBA 化；alpha=0 透明，alpha=255 实色，0<alpha<255 与已绘制像素混合）并在背景格上渲染，无项目 tileset、尺寸/颜色类型非法或资产缺失时回退 NES CHR；精灵/标题/宽视口/HUD 逻辑不变，精灵仍走 NES 精灵资产（后续素材切片再迁）。开场（Intro）与进入窗（Entering）画面保持 NES 调色板淡入语义，不传入项目 PNG tileset（`PageGrid.tileset` 保持 `None`，`project_intro` 丢弃 tilesets），项目 tileset 仅用于 Game 画面与宽视口（2026-12-31 切片 8 P2-1 收口）。
- 现代 PNG 半透明混合（2027-01-01 路线图切片 26）：`game-render-modern` 新增 `blend_pixel(dst, src, alpha)`（整数四舍五入 `(src*a + dst*(255-a) + 127)/255`）并用于项目 tileset 背景与项目精灵页 PNG：alpha=0 透明、alpha=255 原样、0<alpha<255 与已绘制像素混合（背景与 backdrop/更早背景层混合，精灵与背景/先前精灵混合）；`bg_opaque` 与 `priority=false` 约束不变；测试覆盖背景/精灵半透明混合与既有 0/255 边界；文档同步。
- 现代示例项目内容（2027-01-01 路线图切片 27）：`data/content` 入库首个作者示例项目 tileset 1000（`assets/tilesets/modern_tileset_1000.png` 128×128 程序生成洞穴风格 PNG + `tilesets/1000.json` 项目原创 256 tile 元数据 + manifest `kind=tileset`/`license=CC0-1.0` 声明，名称 `modern.tileset.1000`）与作者原创房间覆盖 `rooms/4/40.json`（`tileset=1000`，无 NES 对象）；PNG/元数据/房间由 `tools/gen_modern_sample_content.py` 确定性生成（不复制 NES seed/ROM）；`pack-tool build` 实测 `rooms=193 (content=1 seed=192)`、`tilesets=2 (content=1 seed=1)`、`assets_project=1`，并校验项目 tileset 的 source.path/name/kind 与 manifest 一致；`game-app` 集成测试断言项目资产 id1000 为 `Tileset`、sha256/字节长度/PNG 头/许可/来源、运行时字节存在与房间 4:40 `tileset=Some(1000)`。
- 现代示例项目精灵页（2027-01-01 路线图切片 28）：`data/content/assets/sprites/modern_samus_crouch_1001.png`（16×24、2×3 个 8×8 瓦片，原创 CC0，id1001，名称 `modern.sprite.samus_crouch`）与 `data/content/frames/samus_modern.json` 的 `crouch_idle` 6 个 `asset=1001` 元素（均由 `tools/gen_modern_sample_content.py` 确定性生成，其余帧仍为 `asset=6` NES 精灵页重组）；`pack-tool build` 实测 `assets_project=2`、`unique_blobs=22`、`frames=1`、checksum `cc3c739f5816e19fbd0f1a9f424bab017629729d14948bc63a4d44825b193d66`；`game-app` 集成测试断言资产 1001 的 kind/sha256/license/source/path/PNG 16×24 与 `crouch_idle` 元素几何；`game-render-scene` 测试断言下蹲投影为 6 精灵 `Sprite.asset=Some(1001)`、其余帧 `None`；`NesRenderer` 诊断后端显式跳过 `Sprite.asset.is_some()` 的精灵（不把项目 tile 索引当 NES 图案画；项目精灵仅现代渲染器绘制，测试 `present::tests::project_asset_sprites_are_skipped_by_nes_diagnostic_renderer` 锁定）；`game-render-modern` 用真实 1001 PNG 做解码/渲染回归（`authored_project_sprite_page_1001_decodes_and_renders_real_asset`）；生成器在 manifest 资产声明缺失时追加完整声明（含 name/kind/path/source/license/attribution），缺失 `crouch_idle` 时插回首位；/tmp 零声明实测 pack-tool build 通过且重跑幂等；NES 小精灵路径的 `draw_sprite_small` 项目资产跳过亦有测试（`small_project_asset_sprite_is_skipped_by_nes_diagnostic_renderer`）。

## 概念所有权

同名文件不再跨层重复定义：`world.rs`、`progress.rs`、`save.rs`、`mode.rs`、`door.rs`、`elevator.rs`、
`scroll.rs`、`player`、`enemies`、`room.rs`、`password.rs` 等概念各自在 `crates/game-core/src/` 内唯一所有。
原 `game-domain` 的 `TileRef/RoomCell/RoomLayout`、`MapCell/Minimap/WorldExtent`、`Progress`、
`SaveSnapshotV4/RunState`、`Mode` 等已分别归入对应概念；`save.rs`/`password.rs` 的纯编解码保留在 `game-core`（2026-12-31 更正：Task 5D 起现行快照为 `SaveSnapshotV4`，`V1–V3` 仅作兼容读入迁移；见 `docs/spec/save-snapshot-format.md`）
（无第二个格式消费者，暂不拆 `game-format`）。完整表见 [concept-ownership.md](concept-ownership.md)。

## 想改什么去哪找

- 玩法规则、敌人行为、关卡流程、密码校验 → `game-core`。
- 类型、枚举、存档格式、密码格式、进度结构 → `game-core` 对应概念模块。
- 视口几何、相机机制、小地图投影、模式镜像 → `game-core`（D0.1 自 game-engine 并入）。
- 场景/视图数据结构、Renderer 接口 → `game-render`；共享场景投影/内容资产/标题/调色板 → `game-render-scene`；NES 像素呈现（含 `--index-face` 诊断）→ `game-render-nes`；现代像素呈现（默认）→ `game-render-modern`；APU → `game-audio-apu`。
- 会话驱动、输入路由、存档读写、UI 叠加层、core→SceneView 投影 → `game-app`。
- 窗口、平台壳、运行环 → `game-shell/game-shell-pc`、`game-platform`、`game-pc`。
- 契约测试台、manifest、headless 观测 → `game-contract`。
- ROM 表解析 → `game-data`；资产提取 → `pack-tool`。

## 维护约定

- 默认不新增 `game-domain`/`game-engine` 式按层 crate；确需变更时单独评估并在计划中记录理由与迁移成本。
- 一个概念只有一位所有者；合法拆分仅限契约/后端、定义/实例、格式/I/O、解码/转换/运行四类边界。
- 新增抽象必须立刻有生产消费者与测试；没有消费者的“现代化模型类型”不落地。
- 改动后跑：`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；
  每轮提交后独立 verifier 对抗复核 pass 才算完成。

- 现代音频事件层（2027-01-01 路线图切片 14）：`game-core::sound` 新增 `AudioEvent`（Silence/Pause/SfxInit/SfxContinue/MusicInit/MusicContinue/MusicLoop/MusicStarted），`SoundFrame` 新增 `events: Vec<AudioEvent>`；`SoundEngine::submit` 记录被接受的请求事件，`tick` 随该帧 `SoundFrame` 发出并在音乐实际启动时追加 `MusicStarted`（忽略的 `SfxInit(GamePaused)` 不发事件），既有 `ToneWrite` 输出不变；`AudioRenderer` 新增默认空实现 `write_event(&mut self, &AudioEvent)`，`game-app` session 在消费 `SoundFrame` 时把事件转发给音频后端；测试覆盖事件顺序/单帧发出/音乐启动追加/忽略请求与 session 转发。NES APU 仍消费 `ToneWrite`，通用现代音频后端仍为后续切片。

- 现代 HUD 文本读数（2027-01-01 路线图切片 16）：`game-app/src/ui.rs` 新增 `hud_text_overlays(energy, missiles)`，在视口左下角输出 `Overlay::Text` `ENERGY {energy}`（x=8,y=208）与 `MISSILES {missiles:02}`（x=8,y=216）；`game-app/src/session/render.rs::scene_overlays` 仅在 `GameMode::in_game()` 且 `!activity().is_paused()` 且 `sim.player()` 存在时追加，暂停/地图时隐藏；`ui` 测试覆盖能量/两位导弹文本与坐标，`session` 测试覆盖玩家读数、暂停隐藏与既有宽视口 overlay 断言。
- 现代 UI 区域名横幅（2027-01-01 路线图切片 15）：`game-app/src/ui.rs` 新增 `AreaBanner{name, remaining_frames}` 与 `AREA_BANNER_FRAMES=180`（约 3 秒 @60Hz），`area_banner_overlays` 输出 `Overlay::Text(TextOverlay{x:8,y:48,scale:1,白色})`；`game-app/src/session/mod.rs` 的 `SimSession` 维护 `last_area` 与 `area_banner`，在 `Mode::Game` 下检测 `sim.world().area` 变化时取 `installed_area_definition(area).name`（trim 非空）创建横幅，否则逐帧 tick 到 0 清除（`step` 末尾与 `lag_frame`），`scene_overlays` 追加横幅文本；`ui` 与 `session` 测试覆盖内容/坐标/180 帧过期与 `Norfair` 切换显示。

- 现代窗口显示选项（2027-01-01 路线图切片 17）：`game-shell-pc` 新增 `PcWindowOptions{borderless, topmost}` 与 `PcShell::with_frame_options`（`with_frame_size` 保持默认 resize=true/非无边框/非置顶）；`game-pc` CLI 新增 `--borderless`/`--topmost`（仅窗口模式，headless 报错；`--topmost` 仅 Windows/macOS 生效，Linux/minifb 0.27 忽略并打印提示），`parse_args_from`/`window_options` 纯函数传给 `run_window` 创建窗口；测试覆盖参数解析→`PcWindowOptions` 传递、选项到 `minifb::WindowOptions` 映射与 headless 拒绝。
- 现代暂停叠加层（2027-01-01 路线图切片 18）：`crates/game-app/src/ui.rs` 新增 `pause_overlays(width, height, hints: &PauseKeyHints)`（全屏暗底 + 居中 `PAUSED`（scale 2）；2027-01-01 切片 20 已由 `pause_menu_overlays` 取代并从 `ui.rs` 删除）+ 三行居中操作提示（`hint_lines()`：`<RESUME> RESUME` / `<SAVE> SAVE` / `<LOAD> LOAD`，键名 trim 后大写；默认 `ENTER`/`F5`/`F9` 与 `InputBindings::default()` 一致；`game-pc` 按重绑定后的 `InputConfig` 注入 `session.set_pause_key_hints`），256 宽下最长合法键名 `NUMPADASTERISK` 也完整可见）；`crates/game-app/src/session/render.rs::scene_overlays` 在 `activity().is_paused() && !(map_overlay_enabled && activity().is_map())` 时追加（暂停时 HUD/区域横幅隐藏、minimap 在暗底之前、存档反馈 Rect/Text 在暂停层之上）；`SimSession::toggle_map` 仅在 `map_overlay_enabled && is_paused()` 切换，`set_map_overlay_enabled(false)` 同步关闭已打开的暂停大地图（`Map` 态不变量）；`ui`/`session` 测试覆盖居中、256 宽长键名、重绑定、暂停+disabled 拒绝、minimap/暗底/反馈层叠顺序、暂停地图接管与关闭叠加后恢复。
- 现代输入语义层（2027-01-01 路线图切片 19）：`crates/game-core/src/modern_input.rs` 新增 `ModernButton`（8 键稳定索引）、`InputEdges{held, pressed, released}`、`EdgeDecoder`（帧间边沿，不产生 NES 连发，首帧按住算按下沿）与 `InputBuffer`（`Default`/`new` 默认 6 帧窗口，`record/age/is_buffered/consume/clear`；按住不重复记录、窗口耗尽自动清除）；与 NES `InputDecoder` 的 B 位屏蔽/连发语义保持独立；`lib.rs` 重导出 `EdgeDecoder/InputBuffer/InputEdges/ModernButton/DEFAULT_BUFFER_FRAMES`；9 个单测覆盖边沿（含 shoot 普通边沿/无 B 位屏蔽）、长按无连发、reset、缓冲记录/过期/刷新/消费、0 窗口（真实按下沿）、按键索引与默认窗口；玩家/UI 消费接入、动作映射与 charge 待后续切片。

- 现代暂停菜单（2027-01-01 路线图切片 20）：`crates/game-app/src/ui.rs` 新增 `PauseMenuItem{Save,Load}`、`PauseMenu`（默认 SAVE，`toggle()` 切换）与 `pause_menu_overlays(width, height, &menu, &hints)`（全屏暗底 + 居中 `PAUSED` + 两行 `> SAVE`/`  LOAD` 选中高亮 + 三行居中操作提示）；`crates/game-app/src/session/mod.rs` 的 `SimSession` 维护 `pause_menu`/`menu_edges`/`menu_open`/`pending_pause_action`，`step_pad` 在暂停（非暂停地图）时用 `EdgeDecoder` 处理上/下切换与 A 确认（进入暂停首帧只用当前按住状态 prime 历史、丢弃首帧边沿；同帧 START 恢复时清空待取动作），`take_pause_menu_action()` 供组合根取动作；`game-pc` 仅在非脚本模式执行该动作（脚本/TAS 回放只消费不落盘，保持确定性）；`crates/game-app/src/session/render.rs::scene_overlays` 用 `pause_menu_overlays` 替换 `pause_overlays`；`crates/game-pc/src/main.rs` 在 `step_pad` 后取暂停菜单动作并复用 `apply_save`/`apply_load`（与 F5/F9 同实现）；`game-app` lib 重导出 `PauseMenu`/`PauseMenuItem`；测试覆盖菜单默认/切换/256 宽布局/选中色、session 暂停导航与动作、既有暂停层叠顺序。

- 现代帧呈现截图钩子（2027-01-01 路线图切片 21）：`crates/game-shell/game-shell-pc/src/lib.rs` 的 `PcInput::pressed_screenshot()` 绑定 F12 边沿；`crates/game-pc/src/main.rs` 新增 `--screenshot-dir DIR`（默认 `./screenshots`，仅窗口模式）与 `write_screenshot`/`screenshot_path`，在每帧裁剪可见视口后按 `screenshot-<step:06>.png`（8-bit RGB PNG）保存当前画面，失败只提示不中断；`game-pc` 新增 PNG 编码/尺寸校验/参数测试；`.gitignore` 忽略 `screenshots/`；文档同步。

  - verifier-slice21 P1/P2 收口：F12 与 Esc 同为系统保留键（`input_config::parse_key_name` 拒绝 F12，`--rebind`/配置加载不可绑定；`KEY_NAMES` 不再列出 F12）；补充 `write_screenshot` 0 宽/0 高/目录不可创建、384 宽视口、headless 拒绝 `--screenshot-dir`、缺值拒绝、F12 不可重绑 CLI 测试；README 注明同名文件覆盖与相对 cwd 路径语义。

- 现代暂停设置菜单（2027-01-01 路线图切片 22）：`PauseMenuItem` 增 `Settings`（SAVE/LOAD/SETTINGS 循环导航），`game-app/src/ui.rs` 增 `SettingsMenu`/`SettingsMenuItem` 与 `settings_menu_overlays`（MAP OVERLAY / HUD TEXT 开关 + BACK，暗底居中，A 切换/确认）；`SimSession` 增 `settings_menu`/`settings_open`/`hud_text_enabled`，暂停中 Up/Down 选项、A 切换设置（START 同帧不切换）、BACK 回暂停菜单、打开暂停地图时关闭设置；`scene_overlays` 设置打开时用设置叠加替换暂停菜单并让 HUD 文本读数受开关控制；`game-pc` 暂停菜单动作 match 补 `Settings` 空分支；`game-app` 新增 UI/session 4 个测试。

- 现代设置持久化（2027-01-01 路线图切片 23）：`game-shell-pc/src/input_config.rs` `InputConfig` 增 `settings: UiSettings`（`map_overlay: bool`（2027-01-02 更正：现代默认 true）、`hud_text: bool` 默认 true；`#[serde(default)]` 兼容旧配置），`UiSettings` 随 `config.json` 原子写回；`game-app/src/session/mod.rs` 增 `settings_dirty`/`take_settings_changed()`（设置菜单切换 MAP OVERLAY/HUD TEXT 时置位）；`game-pc/src/main.rs` `run_window` 启动时应用配置开关（`--map-overlay` 仍可强制开启），设置菜单修改后在非脚本/TAS 模式调用 `persist_settings_if_changed()` 写回 `config.json`（失败告警并保留 dirty 以在后续帧重试；脚本/TAS 只取走标志保持确定性）。

- 现代设置菜单存档槽选择（2027-01-01 路线图切片 24）：`game-shell-pc` `UiSettings` 增 `save_slot: u8`（默认 0，`InputConfig::compile` 校验 0..=2，`INPUT_CONFIG_SAVE_SLOT_COUNT=3`）；`game-app` `SettingsMenuItem::SaveSlot`（MAP OVERLAY→HUD TEXT→SAVE SLOT→BACK）、`settings_menu_overlays` 增 `SAVE SLOT: {n}` 项、`SimSession` 增 `save_slot`/`set_save_slot`/`save_slot()`，设置菜单 A 循环 0→1→2→0 并置 `settings_dirty`；`game-pc` `--save-slot` 为可选覆盖（`Option<u8>`，`unwrap_or(input_config.settings.save_slot)`），`run_window` 启动设 session 槽位，F5/F9/暂停菜单 SAVE/LOAD 使用 `session.save_slot()`，`persist_settings` 写回 `save_slot`；配置写回与 UI 测试扩展。

- 现代音量设置与音频增益（2027-01-01 路线图切片 25）：`game-shell-pc/src/input_config.rs` `UiSettings` 增 `volume: u8`（默认 4；`INPUT_CONFIG_VOLUME_LEVELS=5`，`compile` 校验 0..=4）；`game-app/src/ui.rs` `SettingsMenuItem::Volume`（顺序 MAP OVERLAY→HUD TEXT→SAVE SLOT→VOLUME→BACK），`settings_menu_overlays` 显示 `VOLUME: {n}%`（0/25/50/75/100%）；`SimSession` 增 `volume`/`volume()`/`set_volume()`，设置菜单 A 4→0 回绕并置 `settings_dirty`；`game-pc` 启动从配置注入音量、`persist_settings` 写回 `settings.volume`、`scale_pcm` 在窗口与 headless 音频输出前按档位缩放 PCM（0 静音、4 原样）；配置/会话/UI/纯函数测试扩展。

- 现代输入跳跃缓冲接线（2027-01-01 路线图切片 30）：`crates/game-core/src/sim/mod.rs` 的 `Sim` 持有 `modern_edges: EdgeDecoder` 与 `input_buffer: InputBuffer`（6 帧）；`tick_world` 在游戏内、玩家就绪且非加载窗/非进场锁定/非暂停时记录 `InputEdges` 并 `age()`，否则 `clear()`；玩家 tick 前若 `input_buffer.is_buffered(ModernButton::Jump)` 且 `can_buffer_jump`（`is_ready/vertical_accel_zero/非下蹲/Standing|Running|AimingUp`）则合成 `held/changed/retrig.jump=true`（仅玩家 intent，不改外部 `intent`），玩家 tick 后 `jump_requested()` 消费；`restore_snapshot` 清空缓冲但保留边沿解码器避免读档按住键误触发；`game-core` 4 个新测试（窗口内落地起跳/窗口外不触发/暂停清空且按住不重触发/读档清空）与 `game-app` `session_step_pad_buffers_jump_press_until_landing` 覆盖 `SimSession::step_pad` 生产路径。
- 音频语义事件落盘（2027-01-01 路线图切片 31）：`game-app/src/session/{mod,render}.rs` 的 `SimSession` 增 `last_audio_events: Vec<AudioEvent>`（`step` 从 `SoundFrame.events` 记录并继续逐事件 `AudioRenderer::write_event`，`lag_frame` 清空），`game-app` 重导出 `game_core::sound` 并提供 `audio_log::audio_event_json` 共享序列化；`game-pc` 与 `game-contract` 的 `--audio-log` 每行在 `writes` 后输出 `"events":[...]`（序列化 8 种 `AudioEvent`，`SfxInit/SfxContinue` 带 `channel`/`id` 索引，`Music*` 带 `id`）；`game-app` `audio_event_json_covers_all_semantic_events` 单测与两端 CLI 集成测试断言 400 帧含开场/开局 `music_init`（`game-pc` 带 START 脚本、`game-contract` 无脚本仅开场）。
- headless 最终帧截图与可见视口应用（2027-01-01 路线图切片 32）：`game-pc --headless` 新增 `--screenshot FILE`（仅 headless；最终帧经 `crop_visible_rgb` 按 `--viewport/--widescreen` 裁剪可见视口后由共享 `write_png_file` 写 8-bit RGB PNG，2027-01-02 更正：现代默认 384×224，`--viewport 256x224` 可回到 NES 视口；父目录自动创建；窗口模式报错）；`run_headless` 接收并应用 `ViewportGeometry`；`write_screenshot` 复用 `write_png_file` 保持 F12 行为；CLI 测试覆盖默认/宽屏尺寸与非空画面、暂停菜单 `PAUSED` 标题像素、窗口模式拒绝。
- 项目 PNG 实际瓦片数校验（2027-01-01 路线图切片 33）：`crates/game-app/src/content.rs` 新增 `png_tile_count` 与 `validate_project_png_tiles`，在 `load_bundle`（dev/release 共用）校验项目 `Tileset`/`SpritePage` PNG 签名、IHDR、宽高非零且为 8 的倍数并计算瓦片数；帧表元素引用项目精灵页时 `index < 瓦片数`，房间引用项目 tileset 时 `tile_id < 瓦片数`，NES `GeneratedFromRom` 资产豁免；4 个 loader 测试覆盖越界拒绝/合法通过/PNG 头校验/NES 豁免。

- headless 逐帧/序列截图（2027-01-01 路线图切片 34）：`crates/game-pc/src/main.rs` 新增 `--record-dir DIR` 与 `--record-every N`（仅 headless、默认每 1 帧、与 `--screenshot` 共存、拒绝 `--index-face`），每 `(frame-1)%N==0` 帧经 `session.render()`→`crop_visible_rgb(viewport)`→`write_png_file(DIR/frame-{frame:06}.png)` 输出可见视口 PNG；`crates/game-pc/tests/cli.rs` 新增 401 帧序列（间隔/存在性/末帧与 `--screenshot` 逐字节一致）与非法用法/窗口模式拒绝测试，`parse_args_carries_record_options` 单测覆盖解析。
- 用户数据目录（2027-01-01 路线图切片 35）：`crates/game-pc/src/main.rs` 新增 `--data-dir DIR`（拒绝空字符串），未显式指定的 `--config`/`--save-dir`/`--screenshot-dir` 默认解析为 `DIR/config.json`、`DIR/saves`、`DIR/screenshots`，显式参数优先，保持不读 HOME/XDG 环境变量；`parse_args_data_dir_sets_default_paths_and_explicit_overrides_win` 单测与 CLI 集成测试（`--data-dir` 下 `--rebind` 写 `DIR/config.json` 且 cwd 不落盘、显式 `--config` 优先且不改写默认配置、空值 exit 2）。
- 第二个原创作者房间（2027-01-01 路线图切片 37）：`tools/gen_modern_sample_content.py` 的 `build_room(index)` 同时生成原创房间 `data/content/rooms/4/40.json` 与 `rooms/4/41.json`；4:41 为 32×30 布局（墙面/地面 + 4 层原创平台，使用项目 tileset 1000，无对象），不读取 NES/seed 字节；`game-app/tests/content_assets.rs` 断言房间 4:41 存在、`tileset=Some(1000)`、尺寸 32×30 与 960 个 tile；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`unresolved_edges=3603`、checksum `33f937c05ae064c2ba7ecd334671c170e2e998c5b2d684b1e869b183f3b5d878`。
- 开火下蹲项目精灵页（2027-01-01 路线图切片 36）：`data/content` 增原创项目精灵页资产 1002（`assets/sprites/modern_samus_crouch_fire_1002.png`，16×24、2×3 瓦片、CC0-1.0，名称 `modern.sprite.samus_crouch_fire`），由 `tools/gen_modern_sample_content.py` 确定性生成；`frames/samus_modern.json` 的 `crouch_fire` 前 6 个元素改为 `asset=1002`/`index 0..5`（与原蹲姿同坐标），保留第 7 个 NES 开火臂元素（`asset=6`/index 23/x=2/y=-4）；`game-app/tests/content_assets.rs` 断言资产元数据/PNG 尺寸/固定 sha256 与帧表 7 元素几何；`game-render-scene` 的 `modern_content()`（含资产 1002 声明）、`AUTHORED_FRAMES` 与下蹲瞄准投影测试同步（6 项目躯干 + 1 NES 手臂）；`game-render-modern` 有 1002 真实 PNG 解码/渲染回归测试（visor/枪口高亮/透明像素）。
- headless 输入记录/回放（2027-01-01 路线图切片 38）：`crates/game-app/src/input_log.rs` 新增 `InputReset`/`InputRecord`/`parse_input_log` 与确定性 JSONL 序列化（每帧 `frame/lag/reset/pad1/pad2/diagonal_aim`，要求帧号从 1 连续、字段集合固定）；`game-pc --headless` 新增 `--record-input FILE` 与 `--replay-input FILE`（仅 headless、互斥、拒绝 `--index-face`、replay 拒绝与 `--script/--tas-sched` 同用，未指定 `--frames` 时按日志长度运行、超出日志长度报错），录制分支记录实际应用的 pad/reset/lag/diagonal 输入，回放分支按日志应用 `reset_soft`/`reset_power_on`/`lag_frame`/`set_modern_input`/`step_pad`；`game-pc/tests/cli.rs` 3 个集成测试断言逐帧日志内容、录制/回放截图/音频/音频日志逐字节一致、lag/reset 保留与错误组合拒绝。
- 站姿对角瞄准项目精灵页（2027-01-01 路线图切片 39）：`data/content` 增原创项目精灵页资产 1003（`assets/sprites/modern_samus_aim_diag_up_1003.png`，16×32、2×4 瓦片、CC0-1.0，名称 `modern.sprite.samus_aim_diag_up`），由 `tools/gen_modern_sample_content.py` 确定性生成；`frames/samus_modern.json` 的 `aim_diag_up_0` 改为 8 个 `asset=1003`/index 0..7 躯干元素（x=-8/0、y=-16/-8/0/8、layer 0..7）并保留 1 个 NES 手臂元素（`asset=6`/index 105/x=4/y=-16/flip_h=true/layer=8）；`game-app/tests/content_assets.rs` 断言资产元数据/PNG 尺寸/固定 sha256 与帧表 9 元素几何；`game-render-scene` 的 `modern_content()`/`AUTHORED_FRAMES` 同步并更新瞄准帧测试/导出器；`game-render-modern` 有 1003 真实 PNG 解码/渲染回归测试（visor/躯干高亮/透明像素）。
- 站姿三方向瞄准复用项目躯干（2027-01-01 路线图切片 40）：`tools/gen_modern_sample_content.py` 的 `build_aim_frame(name, arm_x, arm_y, arm_flip_v)` 把 `aim_diag_up_0`/`aim_diag_down_0`/`aim_down_0` 的躯干统一为 8 个 `asset=1003` 瓦片（index 0..7/x=-8/0/y=-16+(i/2)*8/layer 0..7），手臂保留 NES `asset=6`/index 105 并按方向取 x=4/y=-16、x=4/y=0/flip_v、x=-4/y=0/flip_v（layer 8）；`samus_modern.json`、`AUTHORED_FRAMES`/导出器、`game-app/tests/content_assets.rs` 与 `game-render-scene` 三方向投影测试同步；`pack-tool build` checksum `798f9adbbeab9040138b51b0158c666a0b290894052458c7ed61bbd4711c9612`。
- 现代 HUD 导弹图标（2027-01-01 路线图切片 41）：`game-render/src/scene.rs` 增 `SpriteOverlay{x,y,asset,index,flip_h,flip_v}` 与 `Overlay::Sprite(SpriteOverlay)`（`lib.rs` 重导出）；`game-render-modern::paint_overlays` 按项目精灵页 RGBA 绘制 8×8 瓦片（alpha=0 透明、0<alpha<255 混合、翻转/裁剪），`game-render-nes` 诊断后端忽略；`data/content` 增原创项目精灵页资产 1004（`assets/sprites/modern_missile_icon_1004.png`，8×8、CC0-1.0，`modern.sprite.missile_icon`，生成器确定性生成）；`game-app/src/ui.rs` 的 HUD 改名为 `hud_overlays(energy,missiles)`（能量 `(8,208)`、导弹图标 `(8,216)` asset=1004/index=0、导弹文本 `(18,216)`），`session/render.rs` 调用之；`game-app` UI/session 测试、`content_assets` 资产 1004 元数据/sha256/PNG 尺寸断言与 `game-render-modern` 真实 1004 PNG 叠加渲染/翻转/裁剪测试覆盖；checksum `fed253f2427ba4f7c29fdf9279f5f7d5ebe1e35e520556ae6323fbca8e62c24c`。
- 蹲姿三方向瞄准复用项目躯干（2027-01-01 路线图切片 42）：`tools/gen_modern_sample_content.py` 新增 `build_crouch_aim_frame(name, arm_x, arm_y, arm_flip_v)`，把 `crouch_aim_diag_up`/`crouch_aim_diag_down`/`crouch_aim_down` 统一为 6 个 `asset=1001` 躯干瓦片（index 0..5、x=-8/0、y=-12+(i/2)*8、layer 0..5）+ NES 手臂 `asset=6`/index 105（上 x=4/y=-12/flip_v=false，下斜 x=4/y=-4/flip_v=true，正下 x=-4/y=-4/flip_v=true，layer 6，bbox `{x:-8,y:-12,width:20,height:24}`）；`data/content/frames/samus_modern.json`、`AUTHORED_FRAMES`/导出器、`game-app/tests/content_assets.rs` 与 `game-render-scene` 下蹲投影测试同步；`pack-tool build` checksum `1584ad6ea163cebeadbbfe96a34f4399725cd47f9c7d81cb3f89a1704d7633f2`。
- 【2027-01-02 更正】项目 Samus 精灵页 1001–1003 与 `crouch_fire` 已删除，Samus 现代帧表仅复用 NES 精灵页 6；蹲姿前向开火复用 `crouch_idle`（7 元素），不绘制额外枪管。

- 现代 HUD 能量图标（2027-01-01 路线图切片 43）：`data/content` 增原创项目精灵页资产 1005（`assets/sprites/modern_energy_icon_1005.png`，8×8、CC0-1.0，`modern.sprite.energy_icon`，生成器确定性生成，sha256 `69297a696166c6d18ab72d96b8d3f213493975b1c9d0d9dddd2a94483d64929a`）；`game-app/src/ui.rs` 的 `hud_overlays(energy,missiles)` 在 `(8,208)` 输出 `asset=1005/index=0` 能量图标、能量文本移到 `(18,208)`（导弹图标仍 `(8,216)`、导弹文本 `(18,216)`）；`content_assets`/`ui`/`session` 与 `game-render-modern` 真实 1005 PNG 叠加渲染测试覆盖；`pack-tool build` checksum `f318c00cf9787f62e697c06ad114423f1954cd03af56a0f4a01e0628a804a28d`（`assets_project=6`、`unique_blobs=26`）。
- 宽屏设置项持久化与运行时切换（2027-01-01 路线图切片 44）：`game-shell-pc` `UiSettings` 增 `widescreen: bool`（2027-01-02 更正：现代默认 true）；`game-app` `SettingsMenuItem::Widescreen` 在 SCALE 后、BACK 前，`settings_menu_overlays(..., scale, widescreen)` 显示 `WIDESCREEN: ON/OFF`，会话 A 键切换并置 settings dirty；`SimSession::widescreen()`（`viewport == WIDESCREEN_VIEWPORT`）与 `set_widescreen(bool)` 同步视口几何；`game-pc` `--viewport`/`--widescreen` 解析为 `Option<ViewportGeometry>`，新增 `resolve_initial_viewport`（显式 CLI 优先，否则 `config.settings.widescreen`；2027-01-02 更正：现代默认宽屏；`--index-face` 未显式传视口时固定 NES 诊断视口），`--index-face` 要求 NES 视口；`persist_settings` 写回 `settings.widescreen`；`run_window` 同时检测 scale 与视口变化并用 `PcShell::with_frame_options` 重建窗口；CLI 测试覆盖配置宽屏、显式 `--viewport` 覆盖与 headless 不改写配置。
