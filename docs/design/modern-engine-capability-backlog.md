# 现代引擎底层能力缺口清单（MZM 现代化参考）

> 【2026-12-30 更正：用户 m46965】中心转向「去 NES 保真语义、只保留现代化语义」；现代化地图记录为**待实现项（暂缓）**（见 §10；方案 [2026-12-30-modern-map-16px.md](../superpowers/plans/2026-12-30-modern-map-16px.md)）；去保真迁移方案见 [2026-12-30-de-nes-fidelity.md](../superpowers/plans/2026-12-30-de-nes-fidelity.md)。
>
> 【2026-12-30 更正：Task 2 方向】简化地图模型（2026-12-29 按 m40788 删 `RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`RoomGraph`）已被去 NES 保真重构推翻：`docs/spec/mzm-concept-alignment.md` 顶部更正确认 Task 2 将恢复 MZM 对齐的 `RoomDefinition/RoomInstance/AreaMapGrid/RoomGraph` 为唯一内容模型。本文多处「每区 32×32 `Minimap` 位图、原 `RoomGraph` 已删除」的现状描述为历史记录。
>
> 状态：**设计评估（C 级）+ Phase 0 部分扩展缝实现**。> 【2026-12-29 更正】按用户 m40788 裁定，地图模型简化为每区 32×32 `Minimap` 位图 + 当前屏幕格；本文多处提及的 `RoomGraph`/`RoomMetadata`/`project_area_map`/`Progress.explored` 已从代码删除（当前实现见 `docs/spec/mzm-concept-alignment.md` §3.1/3.2/3.7），相关描述为历史记录。日期 2026-12-29（2026-12-29 更新：P0-1 `9153ba3a`、P0-2 `fbaebec6`、P0-3..P0-6 `caf805ff` 已提交推送）。来源：用户 m36543 范围（只做底层能力支持；美术资源、关卡数据、玩法逻辑由后续填充；目前尚未开发过任何游戏逻辑功能）。
> 参考：[适配计划](../superpowers/plans/2026-12-29-mzm-modernization-adaptation-plan.md)、[MZM 资源/房间/渲染分析](../findings/mzm-resource-room-rendering-analysis.md)、[现代架构基础](modern-architecture-foundation.md)、[阶段 B 路线图](stage-b-roadmap.md)。
> 本文件不含美术/关卡内容，不含 MZM 数据/代码复制（D5/§9）。本文件是**能力缺口清单**（后续要做什么）；其中部分 Phase 0 扩展缝已实现并提交推送（P0-1/P0-2；P0-3 视口参数化/宽屏/相机、P0-4 版本化快照 + SaveStorage + F5/F9 存读档、P0-5 地图投影 + HUD 小地图/暂停大地图叠加（2027-01-02 更正：现代默认开启，见切片 44 后更正）、P0-6 Activity Explore/Paused/Map/DoorTransition + SaveFeedback + 输入路由）；各节「需要增加」保留未完成能力，已实现项在对应节标注。

## 0. 当前基线（已具备）

- **分层骨架（D0.2 后）**：`game-core`（唯一规则/状态/内容模型所有者：`Sim::tick`、`RoomLayout`/`Viewport`/`Minimap`/`Progress`/`InputFrame`/`AbilitySet`、相机与地图投影；原 `game-domain`/`game-engine` 已于 2026-12-30 D0.1/D0.2 并入）、`game-render`/`game-render-scene`/`game-render-nes`/`game-render-modern`（`SceneView`/`Renderer`/`Frame`、共享场景投影、NES 诊断渲染后端与现代渲染后端）、`game-audio-apu`（NES APU 合成）、`game-app`（`SimSession`/`scene_view`/脚本）、`game-contract`（NES 场景契约测试台）、`game-platform`+`game-shell/game-shell-pc`（平台 trait + minifb 窗口壳）、`game-pc`（产品入口）。
- **P0-1/P0-2 已实现并推送**：`RoomGraph`/`RoomMetadata` 与 NES 默认房间图（2026-12-29 地图模型简化后曾删除，2026-12-30 Task 2 将恢复 MZM 对齐内容模型，见顶部更正）；网格工具按 `columns/rows` 参数化（NES 默认仍 32×30）。
- **当前缺口本质**：仿真/呈现/音频/数据链都是「NES 形状」——8 键手柄位、固定 256×240 帧缓冲、tile/OAM 渲染、NES APU `ToneWrite`、ROM 字节解析、无动画状态机/实体框架（UI 活动状态与按键存档基础见 Phase 0 已实现项）。

## 1. 内容与数据管线（后续美术/关卡的入口）

| 现状 | 需要增加 |
|---|---|
| `game-data` 按 NES ROM bank 字节解析（`crates/game-data/src/lib.rs` 读 `rom/`/PRG 原字节）；`pack-tool` 服务 NES 资产包 | **通用内容包格式**（rooms/tilesets/palettes/sprites/animations/enemies/items/doors/scripts/music/text）：schema 版本、校验和、确定性构建、manifest、与 ROM 解耦 |
| 道/MZM 资源格式只有取证文档 | **现代资源编解码**：LZ77/RLE、4bpp tile 与 tilemap、clipdata 碰撞层、BG 图层数据、调色板/tileset 动画的数据模型与加载器 |
| 小地图为每区 32×32 `Minimap` 位图（2026-12-29 起；原 `RoomGraph` 已删除——2026-12-30 Task 2 将恢复，见顶部更正） | **连接边/地图格/门与 hatch/事件/区域** 由内容包声明并加载；进入房间更新探索；世界持久化项的可序列化定义 |
| 无内容校验工具 | **内容校验/打包工具**：房间合法性（尺寸/碰撞/出入口）、引用完整性、资源来源与许可台账（后续社区素材用） |
| ROM 表只是默认内容（架构决策） | 【2026-12-30 更正：去保真】不再维持 `nes1986` 为运行时内容包；唯一规范格式为 ContentPack（NES ROM 经转换器生成初始包）；禁止逻辑层散落 `if modern` |

## 2. 仿真/玩法逻辑框架（缺口核心）

| 现状 | 需要增加 |
|---|---|
| `player.rs` 直接复刻 NES pose 逻辑；敌人/道具/弹体是 NES 固定槽位与类型语义（`crates/game-core/src/`） | **实体/对象系统**：通用 entity ID、生成/销毁、房间内实体生命周期、生成表与槽位策略（确定性） |
| 无动作/动画状态机抽象 | **动作/动画状态机框架**：姿态 + 物理 + 动画 + 判定 + 音效事件可组合；支持新动作（下蹲、斜向攻击、跳跃下刺）、输入缓冲/优先级/蓄力；帧表/延迟/结束事件 |
| `crates/game-core/src/input.rs` 为 NES 8 键 `Buttons`/`InputFrame`/`InputIntent` | **现代输入语义层**：held/pressed/released、buffer、charge、动作映射（去保真方向：不再保留 NES 8 键保真双路径） |
| `game-app/src/script.rs` 仅测试/回放脚本 | **事件/脚本/演出系统**：过场、门、存档反馈、UI 流程的时间线与回调（确定性） |
| **P0-4 已有基础**：`SaveSnapshotV4`（【2026-12-31 更正】原记 `SaveSnapshotV3`；现 schema 为 V4，`crates/game-core/src/save.rs`，v1–v3 读入迁移；初版 `SaveSnapshotV1`，含 PlayerSnapshot/进度/道具历史/相机/小地图位图）、`SaveStorage` trait、CRC/校验、`Sim::restore_snapshot`；仍需：迁移/版本升级、多槽管理 UI、完整世界持久项 | **存档/读档**：扩展 schema 与迁移、UI 入口、更多持久项 |
| `game-contract` 面向 NES 场景 | **确定性重放与回放框架**：输入日志、快照回放、新内容可复算测试 |

- **2027-01-01 切片 19 已落地（部分）**：`game-core::modern_input` 新增 `EdgeDecoder`（`InputEdges{held, pressed, released}`，与 NES `InputDecoder` 的 B 位屏蔽/连发语义分离）与 `InputBuffer`（`Default`/`new` 默认 6 帧窗口，`record/age/is_buffered/consume/clear`，按住不重复记录）；设备/按键映射仍由 `game-shell-pc::input_config` 提供；待办：charge、动作映射、以及去除 NES 8 键双路径/扩展键位模型（当前 `Buttons` 与 `ModernButton` 仍为 8 键容器）；UI 菜单导航用 `EdgeDecoder`，玩家跳跃缓冲已在切片 30 接入生产路径。

- **2027-01-01 切片 30 已落地**：`Sim` 集成 `EdgeDecoder` 与 `InputBuffer`（默认 6 帧）；`tick_world` 活跃帧记录按下沿并每帧 `age()`，非活跃帧 `clear()`；玩家 tick 前若缓冲有 Jump 且可缓冲起跳（`is_ready && vertical_accel_zero && modern_pose != Crouching && action ∈ {Standing, Running, AimingUp}`）则合成 `intent.held/changed/retrig.jump=true`，玩家 `jump_requested()` 消费缓冲；`restore_snapshot` 清空缓冲；`SimSession::step_pad` 生产路径端到端测试覆盖 6 帧窗口内落地起跳（窗口外不触发由核心单元测试覆盖）。

- **2027-01-01 切片 40 已落地（站姿三方向瞄准复用项目躯干 1003）**：`aim_diag_up_0`/`aim_diag_down_0`/`aim_down_0` 三个帧改为 8 个 `asset=1003` 躯干（index 0..7/x=-8/0/y=-16+(i/2)*8/layer 0..7）+ 方向对应 NES 手臂（`asset=6`/index 105：上 x=4/y=-16，下斜 x=4/y=0/flip_v，正下 x=-4/y=0/flip_v，layer 8）；生成器 `build_aim_frame` 与 `samus_modern.json`/`AUTHORED_FRAMES` 同步；`game-app/tests/content_assets.rs` 与 `game-render-scene` 三方向投影测试覆盖；`pack-tool build` checksum `798f9adbbeab9040138b51b0158c666a0b290894052458c7ed61bbd4711c9612`（`assets_project=4`、`unique_blobs=24`）。
- **2027-01-01 切片 41 已落地（HUD 导弹图标项目精灵叠加层）**：`game-render` 增 `SpriteOverlay`/`Overlay::Sprite`；`game-render-modern::paint_overlays` 按项目精灵页 RGBA 绘制 8×8 瓦片（alpha 透明/混合/翻转/裁剪）；`game-render-nes` 忽略；`data/content` 增原创 8×8 项目精灵页 1004（`modern.sprite.missile_icon`，CC0-1.0）；`game-app` HUD 改为 `hud_overlays`（能量文本 + 导弹图标 + 导弹文本），图标位于 `(8,216)` 文本移到 `(18,216)`；`content_assets`/`modern-renderer`/`ui`/`session` 测试覆盖；`pack-tool build` checksum `fed253f2427ba4f7c29fdf9279f5f7d5ebe1e35e520556ae6323fbca8e62c24c`（`assets_project=5`、`unique_blobs=25`）。
- **2027-01-01 切片 42 已落地（蹲姿三方向瞄准复用项目躯干 1001）**：`crouch_aim_diag_up`/`crouch_aim_diag_down`/`crouch_aim_down` 三个帧改为 6 个 `asset=1001` 躯干（index 0..5/x=-8/0/y=-12+(i/2)*8/layer 0..5）+ 方向对应 NES 手臂（`asset=6`/index 105：上 x=4/y=-12/flip_v=false，下斜 x=4/y=-4/flip_v=true，正下 x=-4/y=-4/flip_v=true，layer 6，bbox `{x:-8,y:-12,width:20,height:24}`）；生成器 `build_crouch_aim_frame` 与 `samus_modern.json`/`AUTHORED_FRAMES` 同步；`content_assets` 与 `game-render-scene` 下蹲投影断言覆盖；`pack-tool build` checksum `1584ad6ea163cebeadbbfe96a34f4399725cd47f9c7d81cb3f89a1704d7633f2`（`assets_project=5`、`unique_blobs=25`）。
- **【2027-01-02 更正】占位 Samus 精灵页 1001–1003 已全部删除**：用户要求萨姆斯必须使用原版 NES 精灵，禁止自绘占位机器人进入游戏。`data/content` 只保留 tileset 1000 与 HUD 图标 1004/1005；Samus 现代帧表全部复用 asset 6，`crouch_idle` 7 元素、`crouch_aim_*` 各 8 元素，`crouch_fire` 删除；蹲姿前向开火不绘制额外枪管，子弹起点取立绘半高（`CROUCH_FIRE_ORIGIN_Y_SHIFT=5`）。

- **2027-01-01 切片 43 已落地（现代 HUD 能量图标项目精灵叠加层）**：`data/content` 增原创 8×8 项目精灵页 1005（`modern.sprite.energy_icon`，CC0-1.0，sha256 `69297a696166c6d18ab72d96b8d3f213493975b1c9d0d9dddd2a94483d64929a`）；`game-app` HUD `hud_overlays` 增能量图标 `Overlay::Sprite{asset:1005,index:0}` 位于 `(8,208)`，能量文本移到 `(18,208)`（导弹图标/文本保持 `(8,216)`/`(18,216)`）；`content_assets`/`ui`/`session` 与 `game-render-modern` 真实 1005 PNG 渲染/翻转/裁剪测试覆盖；`pack-tool build` checksum `f318c00cf9787f62e697c06ad114423f1954cd03af56a0f4a01e0628a804a28d`（`assets_project=6`、`unique_blobs=26`）。
- **2027-01-01 切片 44 已落地（宽屏设置项持久化与运行时切换）**：`InputConfig.settings.widescreen`（2027-01-02 更正：现代默认 true）；暂停菜单 SETTINGS 增 WIDESCREEN 项（`SettingsMenuItem::Widescreen`、`WIDESCREEN: ON/OFF`），A 切换后写回配置；`SimSession::widescreen()/set_widescreen()` 同步 `ViewportGeometry`（256×224/384×224）；`game-pc` 初始视口按显式 `--viewport`/`--widescreen` > `settings.widescreen`（缺省 true）解析，`--index-face` 未显式传视口时固定 NES 视口，窗口模式视口变化实时重建窗口，headless 截图遵循配置宽屏。

## 3. 呈现与交互（UI）层

| 现状 | 需要增加 |
|---|---|
| **P0-3 已把帧缓冲宽度参数化**（`ViewportGeometry`，默认 256×224/384×224，帧缓冲高 240；`RgbPainter`/`IndexPainter` 宽度字段化）；仍缺通用渲染命令抽象 | **通用渲染命令/场景抽象**：多层 BG（视差比例、自动滚动、图层偏移）、sprite/OAM（属性、优先级、调色板、翻转、尺寸表）、半透明/混合（项目 PNG 像素 alpha 混合已落地 2027-01-01 切片 26；文本/矩形等 overlay 仍实色）、遮罩、独立 HUD/UI 层 |
| `SceneView` 以 `scroll_x/scroll_y:u8`、`display_page` 等 NES 字段为主（`crates/game-render/src/lib.rs`） | **视口/相机/宽屏（P0-3）**：`ViewportGeometry{width,height}`（类型默认 256×224，宽屏 384×224，帧缓冲高 240；现代产品默认宽屏）、`--viewport/--widescreen`、`--scale`、相机跟随（边界夹取/死区/平滑/转场）、`SceneView` 平滑迁移 |
| 无 UI 状态机/菜单/文字/叠加层 | **UI 场景栈与输入路由**：Explore / Pause / Map / DoorTransition / SaveFeedback；暂停冻结策略；UI 不污染 sim tick |
| **P0-5 已有基础**：`MapProjection`/`project_minimap`（每区 32×32 `Minimap` 位图投影；2026-12-30 Task 2 后将改由内容包地图格/房间图派生，见顶部更正）、`draw_minimap`/`draw_pause_map`（二态+当前高亮；2027-01-02 更正：现代默认开启，`--map-overlay` 仍可强制开启）；`draw_save_feedback` 像素反馈；仍缺文本/字体/菜单/真实关卡地图格数据 | **UI 绘制**：文本/字体、菜单、完整 HUD/UI 层、真实地图数据 |
| **2026-12-31 切片 11 已落地（部分）**：`game-render` 新增 `TextOverlay`/`Overlay::Text`，`game-render-modern` 内嵌 5×7 位图字体并支持缩放/换行/裁剪/实色绘制，`game-render-nes` 诊断后端忽略文本图元 | 仍缺菜单/完整 HUD/UI 状态机与真实地图数据 |
| **2026-12-31 切片 12 已落地（部分）**：`game-app` 暂停地图叠加 `"PAUSE MAP"` 文本标签，存档/读档反馈叠加 `"SAVED"`/`"LOADED"`/`"FAILED"` 文本标签（颜色与反馈色一致）；NES 诊断后端仍忽略文本 | 仍缺菜单/完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 15 已落地（部分）**：`game-app` 进入新区域显示区域名横幅（`AreaBanner`，`AreaDefinition.name`，180 帧/约 3 秒，视口上部 `TextOverlay`），计时在 `SimSession` 应用层，不污染 sim tick | 仍缺菜单/完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 16 已落地（部分）**：`game-app` 现代 HUD 文本读数（`hud_text_overlays(energy, missiles)`，视口左下 `ENERGY {n}`/`MISSILES {nn}`，暂停/地图隐藏） | 仍缺菜单/完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 18 已落地（部分）**：`game-app` 暂停叠加层（切片 18 `pause_overlays` 已由切片 20 `pause_menu_overlays` 取代：全屏暗底、居中 `PAUSED`、菜单与三行居中 `PauseKeyHints::hint_lines()` 提示，键名随 `--rebind`/配置更新且 256 宽下最长合法键名完整可见；暂停时显示，仅 `map_overlay_enabled && activity().is_map()` 时由 `pause_map_overlays` 接管；`toggle_map` 在未启用地图叠加时拒绝切换；关闭地图叠加同步清除已打开的暂停大地图） | 仍缺菜单/设置/完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 20 已落地（部分）**：`game-app` 暂停菜单（`PauseMenu`/`PauseMenuItem` + `pause_menu_overlays`，SAVE/LOAD 上下选择、A 确认，暂停时显示、暂停地图接管；`SimSession::take_pause_menu_action` 交组合根执行存档/读档；脚本/TAS 回放只取走动作不执行宿主存档/读档，headless 不消费） | 仍缺设置菜单/完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 21 已落地（部分）**：`game-shell-pc` `PcInput::pressed_screenshot()`（F12 固定截图键，Esc/F12 为系统保留键不可重绑）；`game-pc` `--screenshot-dir DIR`（默认 `./screenshots`，相对 cwd，同名覆盖；仅窗口模式）与 `write_screenshot`（可见帧 8-bit RGB PNG `screenshot-<step:06>.png`，失败提示不中断；0 尺寸/目录不可创建拒绝）；仍缺 vsync/帧率策略与录制 | 仍缺全屏/滤波/完整呈现管线 |
| **2027-01-01 切片 22 已落地（部分）**：暂停菜单增 SETTINGS 项与设置子菜单（`SettingsMenu`/`SettingsMenuItem`/`settings_menu_overlays`）；可开关地图叠加（minimap/pause map；2027-01-02 更正：现代默认开启）与 HUD 文本读数（默认开启）；UP/DOWN 导航、A 切换/BACK 返回、START 同帧不切换、打开暂停地图时关闭设置 | 仍缺持久化配置、音量/显示选项、完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 23/24/25 已落地（部分）**：界面开关持久化（`InputConfig.settings`：`map_overlay`/`hud_text`/`save_slot`/`volume`；2027-01-02 更正：`map_overlay` 与 `widescreen` 现代默认 true），设置菜单切换后 `game-pc` 原子写回 `config.json`；旧配置缺 `settings` 按默认值补全；启动时应用配置/`--map-overlay`/`--save-slot` 覆盖；设置菜单 SAVE SLOT 项循环 0→1→2 并持久化，VOLUME 项循环 0..=4（0 静音/4=100%）并持久化；暂停菜单/F5/F9 使用会话槽位；窗口与 headless 音频输出前按音量档位缩放 PCM；脚本/TAS 模式不落盘 | 仍缺完整 HUD/UI 状态机与真实地图数据 |
| **2027-01-01 切片 29 已落地（部分）**：窗口显示缩放持久化与设置菜单 SCALE 项（1x..=4x 循环，`InputConfig.settings.scale` 默认 2；配置校验 1..=4；`--scale N` 覆盖配置；`game-pc` 检测 `SimSession::scale()` 变化后以 `PcShell::with_frame_options` 重建窗口并重启实时音频；`game-app` `settings_menu_overlays(..., scale)` 显示 `SCALE: {n}x`；verifier 收口补窗口尺寸/切换判定的纯函数单测、CLI 非法值/覆盖、会话 2→3→4→1 回绕与 clamp、设置菜单到配置落盘的完整链路测试；人工探针记录见计划切片 29 记录） | 仍缺全屏/滤波/vsync 策略、完整 HUD/UI 状态机与真实地图数据；切片 44 已补宽屏设置项持久化与运行时切换 |
| `Renderer`/`Frame` 直接产出完整帧 | **帧呈现管线**：整数缩放/窗口适配/全屏、vsync、截图/录制 hook、可选插值 |
| **2027-01-01 切片 32 已落地（部分）**：`game-pc --headless --screenshot FILE` 在最终帧写出可见视口 PNG（2027-01-02 更正：现代默认 384×224；`--viewport/--widescreen` 决定裁剪尺寸（256×224 或 384×224）；与窗口 F12 共用 `write_png_file` 与 `crop_visible_rgb`；窗口模式拒绝 `--screenshot`）；切片 34 补上 headless 逐帧/序列截图（`--record-dir`/`--record-every`） | 仍缺全屏/滤波/vsync 策略、完整 HUD/UI 状态机与真实地图数据 |

## 4. 音频

| 现状 | 需要增加 |
|---|---|
| `game-audio-apu` 为 NES APU；`AudioRenderer` 收 `ToneWrite` 与默认空实现 `write_event(&AudioEvent)`（2027-01-01 切片 14 起 `SoundFrame.events` 提供高层音频事件；`crates/game-render/src/renderer.rs`）；`game-pc` 与 `game-contract` 的 `--audio-log` 已在每帧记录 `events` 语义事件（切片 31，生产路径消费 `SimSession.last_audio_events`，共用 `game_app::audio_log::audio_event_json`） | **通用音频事件层**：音乐/音效事件（track/channel、tempo、loop、优先级、音量/声像）与 NES APU 解耦（高层事件流与 `--audio-log` 落盘已落地；现代音频后端/完整事件语义/真实设备事件消费待后续切片） |
| `game-platform::AudioSink::push_frame` 已有 PCM 推送口 | **混音器/输出**：SFX+音乐混合、采样率/声道适配、平台设备输出 |

## 5. 平台壳、输入与持久化

| 现状 | 需要增加 |
|---|---|
| `game-shell-pc` 已支持 `PcShell::with_frame_size` 动态帧尺寸与 F5/F9 边沿检测；键盘仍映射到 NES `PadState`（`crates/game-shell/game-shell-pc/src/lib.rs`）；2026-12-31 路线图切片 13 增键位重绑定与 JSON 配置持久化（`input_config.rs`：`--config`/`--rebind`、原子保存、冲突校验），默认键位不变 | **输入设备层**：手柄、现代按钮（X/Y/L/R 等）与 intent 映射；设置 UI/用户数据目录（键位/音量/视频） |
| `game-platform` `VideoSink` 仍以 256×240 为主；`game-shell-pc` 已支持动态帧尺寸与无边框/置顶选项（2027-01-01 切片 17；`--topmost` 仅 Windows/macOS 生效，Linux/minifb 0.27 忽略并提示）；切片 35 增 `--data-dir DIR` 为未显式指定的 `--config`/`--save-dir`/`--screenshot-dir` 提供默认路径（显式参数优先，不读 HOME/XDG） | **动态视频面**：缩放/全屏/滤波、窗口与帧钟策略 |
| 无设置/存档持久化；2027-01-01 切片 35 增 `--data-dir` 统一默认配置/存档/截图路径（显式参数优先） | **配置存储**：原子写入、设置（键位/音量/视频）；与存档分开 |

## 6. 工具、验证与调试

| 现状 | 需要增加 |
|---|---|
| `game-contract` 场景 + `tools/contract/run.py`（NES，43/15/84 基线） | 现代场景脚本扩展（新功能/UI/相机/存档）、快照 diff、音频/地图/UI 可复算测试、性能基线 |
| 无现代内容工具 | 内容编译/校验、房间/地图预览、开发期调试器与 inspector（通过启动参数，禁止 env 钩子——AGENTS §3.8） |
| 门禁 `check`/`l4` 维护回归 | 【2026-12-30 更正】去保真后 `l4`/`run.py check` 退役为历史；新能力各自可复算验收（内容等价 + 现代语义功能脚本 + 人看录像） |

## 7. MZM 侧需要建模的数据能力（只建格式/结构，不填数据）

- 房间滚屏段（scrolls 等价物）、clipdata 碰撞、BG1 基准层/BG2/BG3 相对滚动层、tileset/调色板动画的**数据模型与加载器**（MZM 证据见 [分析](../findings/mzm-resource-room-rendering-analysis.md)）。
- 地图投影：每区 32×32 `Minimap` 位图（2026-12-29 起；原 `Progress.explored`/`RoomMetadata.map` 已删除；MZM 侧 `RoomMetadata.map` 对应本仓已删除，当前用 `Minimap`；2026-12-30 Task 2 将恢复 MZM 对齐内容模型，见顶部更正）；`visitedMinimapTiles` 式位图、hatch/event/item/never-reform 持久位集的结构定义（为地图室/地形揭示留接口）。
- 动作数据表格式（pose/瞄准方向/武器标志）供 Phase 1 使用。
- 房间类型：`RoomType::{Normal,Start,Elevator,Boss,Save,Map}`（P0-1 已建枚举；本批不新增存档室/地图室房间布局）。

## 8. 与阶段划分的关系与建议顺序

| 阶段 | 内容 | 说明 |
|---|---|---|
| Phase 0（当前批次，已提交推送；手动录屏后续补录、DoorTransition UI 动画接受留后续切片——用户 m37136） | 内容包/房间图（P0-1 已推送）、解除 32×30（P0-2 已推送）、视口/相机/宽屏（P0-3）、按键存档（P0-4）、实时小地图+暂停大地图（P0-5）、UI 活动状态（P0-6） | 只做扩展缝，不引入新能力/不改地形；每项独立验收、verifier pass、提交 push（P0-1 `9153ba3a`、P0-2 `fbaebec6`、P0-3..P0-6 `caf805ff`；verifier-phase0 第五轮 pass（无剩余 P0/P1/P2 代码问题；用户 m37136 确认：手动录屏后续补录、DoorTransition UI 过渡动画接受留后续切片）） |
| Phase 0.5（骨架建议） | 通用内容包+压缩/校验、通用渲染命令抽象、UI 栈、音频事件层 | 不补这三类，后续新房间/新动作/宽屏 UI 会反复改 NES 专用代码 |
| Phase 1（待用户评估） | 动作/动画状态机 + 实体系统 + 输入语义 → 下蹲/斜向/跳跃下刺 | 动作帧优先社区素材（记来源/许可） |
| Phase 2（更后） | 存档室、地图室、地形揭示/探索变色、MZM 能力/地图设计 | 当前批次明确不做 |

## 9. 明确不做（本清单范围外）

- 不填充美术资源、关卡/地图数据、剧情、音乐；不复制 MZM 的数据/代码/美术/音乐（D5/§9）。
- 不设计具体玩法逻辑（新动作手感、敌人 AI 等）；只为它们提供数据格式、状态机与接口。
- 不改既有关卡地形；不做存档室/地图室房间布局（本批）。【2026-12-30 更正】「NES 保真默认路径」约束随去保真方向退役。

## 10. 待实现项（暂缓）

- **现代化地图（16px/格 房间语义、三态配色、区域名/道具/地图房/Boss 房/电梯房/存档房/恢复房标记、HUD/暂停地图）**：方案见 [2026-12-30-modern-map-16px.md](../superpowers/plans/2026-12-30-modern-map-16px.md)。2026-12-30 用户 m46965 裁定先记录为待实现项；待去 NES 保真语义迁移（[2026-12-30-de-nes-fidelity.md](../superpowers/plans/2026-12-30-de-nes-fidelity.md)）完成后再排期实施。

## 11. 残余旧 NES 资产表读取债务（2026-12-31 Task 6 切片 7 登记）

- `crates/game-core/src/hud.rs:73-78`（`data_display_tbl`）、`crates/game-core/src/sim/password.rs:311-315`（`item_data_at`）、`crates/game-core/src/door.rs:723`（`sprite_data`）、`crates/game-core/src/elevator.rs:160`（`area_pal_toggle`）、`crates/game-core/src/statues.rs:151`（`background_tile_pattern`）；
- `crates/game-core/src/collision.rs:123` 仍无条件读 `assets::area_header(area).enemy_damage`（原 §11「collision」泛指，复核 P2 补点名）；
- 以及 `sound`/`projectile`/`tourian`/`collision`/`hud`/`password`/`sim` 等模块中仍存在的事件/音效/精灵/区域表旧读取（`grep -rn "game_data::assets" crates/game-core/src` 为准）。

【2026-12-31 路线图切片 7 更新】以上旧表读取的数据源已统一改为 ContentPack 资产 `19=nes.runtime_pack`：`game-app::install_content_pack_from_path` 在启动安装内容包时把完整 NES 运行时资产包原始字节装入 `game-data` 全局包视图（`game_data::pack::init_from_bytes`），`game-core`/`game-data::assets` 的访问器名称不变但数据来自 ContentPack；产品入口不再需要磁盘 `assets/metroid.pack`（测试与离线 pack-tool 仍可用该磁盘包）。剩余债务是 API 命名仍为 `game_data::assets`、以及测试/工具侧可能经 `init_from_env` 回退读取磁盘包，后续再迁为 ContentPack 资产表接口。【2026-12-31 verifier-slice7 收口】含 NES 资产（`id < 1000`）的内容包必须携带 `nes.runtime_pack`，缺失时 `game-app::install_content_pack_from_path` 拒绝安装并给出 pack-tool 重建命令（纯项目内容包仍可省略）；`game-pc`/`game-contract` 产品启动路径不再存在缺 id19 静默回退磁盘包的旧包通道。

这些读取不阻塞 Task 6 的房间/地图/区域/视口/载房窗口从 ContentPack 读取。测试侧残留：`sim/tests/mod.rs::item_id_from_data` 用 `item_data_at`；`player/tests/part2.rs` 两处滚动触发测试已改用 ContentPack 地图网格，不再依赖旧 `world_map`。
- 等价器独立推导薄弱点：`crates/pack-tool/src/equivalence.rs` 的 `eq_decode_door_info`/`eq_decode_elevator_info` 与 `reference.rs` 的 `decode_*` 目前为同一份位域公式的独立副本（不共享函数），后续如再改位域应优先在等价器侧另做按位域表驱动推导；不阻塞 Task 6。

- **2027-01-01 切片 27 已落地（内容/美术首个示例）**：`data/content` 入库示例项目 tileset 1000（128×128 洞穴风格 PNG + 256 tile 通行元数据）与作者房间覆盖 4:40（`tileset=1000`），`pack-tool build` 实测 `rooms=193 (content=1 seed=192)`、`tilesets=2 (content=1 seed=1)`、`assets_project=1`；`game-app` 集成测试断言项目资产 id1000/kind=`Tileset`/字节存在与房间 4:40 `tileset=Some(1000)`。后续可继续扩充更多房间/素材（像素 alpha 混合已由切片 26 落地）。
- **2027-01-01 切片 28 已落地（项目精灵页示例）**：`data/content` 增原创项目精灵页 1001（`assets/sprites/modern_samus_crouch_1001.png`，16×24、2×3 瓦片，CC0-1.0）并在 `frames/samus_modern.json` 的 `crouch_idle` 使用 6 个 `asset=1001` 元素；`pack-tool build` 实测 `assets_project=2`、`unique_blobs=22`；`game-app` 集成测试断言资产 kind/sha256/license/source/path/PNG 尺寸与帧表几何，`game-render-scene` 投影测试断言下蹲精灵 `Sprite.asset=Some(1001)`；`NesRenderer` 诊断后端显式跳过项目资产（`Sprite.asset.is_some()`）并由测试锁定；生成器可在 manifest 资产声明/帧缺失时自补完整声明（含元数据）并插回首位；`game-render-modern` 有真实 1001 PNG 解码/渲染回归测试。剩余：更多项目精灵/动画帧与 UI/HUD 图标内容；项目 PNG 瓦片数校验已在 loader 层落地（见切片 33）。2027-01-01 切片 36 已把开火下蹲帧 `crouch_fire` 的 6 个躯干元素切到原创项目精灵页 1002（`assets/sprites/modern_samus_crouch_fire_1002.png`，16×24、2×3 瓦片、CC0-1.0），保留第 7 个 NES 开火臂元素（`asset=6`/index 23）；`content_assets`/`game-render-scene` 测试断言项目躯干与手臂几何，`pack-tool build` 实测 `assets_project=3`、`unique_blobs=23`。2027-01-01 切片 37 新增第二个原创作者房间覆盖 4:41（32×30 布局、4 层平台、项目 tileset 1000），生成器同时产出 4:40/4:41，`content_assets` 断言 4:41 尺寸与 tileset；`pack-tool build` 实测 `rooms=193 (content=2 seed=191)`、`unresolved_edges=3603`、checksum `33f937c05ae064c2ba7ecd334671c170e2e998c5b2d684b1e869b183f3b5d878`。

- **2027-01-01 切片 33 已落地（项目 PNG 实际瓦片数校验）**：`game-app::content::load_bundle` 在 dev/release 两条加载路径统一调用 `validate_project_png_tiles`：解析项目 `Tileset`/`SpritePage` PNG 的签名/13 字节 IHDR/宽高非零且为 8 的倍数，计算真实瓦片数；帧表元素引用项目精灵页时 `index` 不得大于等于瓦片数，房间使用项目 tileset 时 `tile_id` 不得大于等于瓦片数；NES `GeneratedFromRom` 资产豁免；`game-app` 新增 4 个 loader 测试覆盖越界拒绝/合法通过/PNG 头校验/NES 豁免。
- **2027-01-01 切片 31 已落地**：`SimSession` 增 `last_audio_events: Vec<AudioEvent>`（`step` 记录 `SoundFrame.events` 并转发给 `AudioRenderer::write_event`，`lag_frame` 清空）与访问器；`game-app` 重导出 `sound` 模块并提供 `audio_log::audio_event_json`；`game-pc` 与 `game-contract` 的 `--audio-log` 每行输出 `"events":[...]`（覆盖 `Silence/Pause/SfxInit/SfxContinue/MusicInit/MusicContinue/MusicLoop/MusicStarted`，`channel/id` 用语义索引）；`game-app` 单测断言 8 种事件 JSON，两端 CLI 集成测试断言 400 帧 audio-log 每行含 `events` 且记录开场/开局 `music_init` 语义事件；`lag_frame` 清空语义事件在会话测试中断言；文档 `audio-output.md`、`shell-layering-reintegration.md`、repo-map、计划与 README 同步。

- **2027-01-01 切片 34 已落地（headless 逐帧/序列截图）**：`game-pc --headless` 新增 `--record-dir DIR` 与 `--record-every N`（正整数，默认 1，需配合 `--record-dir`；与 `--screenshot` 共存；拒绝 `--index-face` 与窗口模式）；每 `(frame-1)%N==0` 帧渲染并按 `--viewport/--widescreen` 裁剪后写 `frame-<frame:06>.png`；CLI 测试覆盖 401 帧采样间隔、末帧与 `--screenshot` 逐字节一致、非法值/窗口模式拒绝。
- **2027-01-01 切片 38 已落地（headless 输入记录/回放）**：`game-app::input_log` 提供每帧 JSONL 输入记录/解析（`frame/lag/reset/pad1/pad2/diagonal_aim`，帧号连续校验与字段集校验）；`game-pc --headless` 新增 `--record-input FILE` 与 `--replay-input FILE`（仅 headless、互斥、拒绝 `--index-face`，replay 拒绝与 `--script/--tas-sched` 同用，未指定 `--frames` 时按日志长度运行），录制实际应用的输入（含 reset/lag/diagonal_aim），回放按日志逐帧应用 reset/lag/modern_input/step_pad；CLI 测试断言逐帧日志、录制/回放截图/音频/音频日志逐字节一致、lag/reset 保留与错误日志/组合拒绝。
- **2027-01-01 切片 39 已落地（站姿对角瞄准项目精灵页）**：`data/content` 增原创项目精灵页资产 1003（`assets/sprites/modern_samus_aim_diag_up_1003.png`，16×32、2×4 瓦片、CC0-1.0，名称 `modern.sprite.samus_aim_diag_up`；`tools/gen_modern_sample_content.py` 确定性生成）；`frames/samus_modern.json` 的 `aim_diag_up_0` 改为 8 个 `asset=1003` 躯干瓦片（x=-8/0、y=-16/-8/0/8、layer 0..7）+ 1 个 NES 手臂（`asset=6`/index 105/x=4/y=-16/flip_h=true/layer=8）；`game-app/tests/content_assets.rs` 断言资产元数据/PNG 16×32/固定 sha256 与帧表 9 元素几何；`game-render-scene` 的 `AUTHORED_FRAMES`/瞄准帧测试同步并让导出器跳过已定义作者帧；`game-render-modern` 加 1003 真实 PNG 解码/渲染回归（visor `(4,4)`、躯干高亮 `(6,15)`、透明像素）；`pack-tool build` 实测 `assets_project=4`、`unique_blobs=24`、checksum `b87c8a1d595a0a91f32cfec0ab74b88e0b2662008494b5d34f19428ff51ca1b7`。
