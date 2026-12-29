# MZM 概念对齐 S2–S6 实施计划

> 执行者：按任务顺序逐项落地；每完成一个切片提交后，派独立 verifier 以证伪立场复核（verdict=pass 才算完成）。本计划实现 `docs/spec/mzm-concept-alignment.md` 的 S2–S6；S7（小地图/地图 UI）按 2026-12-30 提案选项 A 实施（HUD 3×3 局部窗 + 暂停整区图，详见 `docs/superpowers/plans/2026-12-30-s7-minimap-ui-proposal.md`），待用户复核。

**Goal:** 把 `game-engine` 从仅视口/相机/地图投影/模式状态，推进到 MZM 概念对齐的引擎语义，并把 NES 保真规则与渲染后端接上新语义；默认 256×224 NES 路径像素不变。

**Architecture:** `game-engine` 只依赖 `game-domain`，承载规则无关语义（视口、相机、地图网格、房间定义/实例、世界数据、模式状态、语义图层契约）；`game-core` 只依赖 domain/data/engine，负责 NES 规则与数据装载；`game-render` 只依赖 domain/engine，定义中立 Scene 与 Renderer 契约；`game-render-nes` 依赖 render/data；`game-app` 不依赖后端；`game-pc`/`game-contract` 为组合根。

**Tech Stack:** Rust workspace（edition 2021）、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`。

**Spec:** `docs/spec/mzm-concept-alignment.md`

## Global Constraints

- 默认 256×224 NES 渲染路径像素不变；D4 保真行为不改（BUG 只登记不修）。
- 不搬 GBA 硬件细节（240×160、15×10 块、4 BG/VRAM/DMA/硬件滚动、BG3 视差、RLE/LZ77）与 MZM 代码/数据；只借鉴语义与结构。
- strict 目录（`crates/game-domain/src`、`crates/game-engine/src`、`crates/game-core/src`、`crates/game-render/src`、`crates/game-app/src`）禁 NES 标识符与地址字面量；生产逻辑禁 `std::env::var*` 诊断钩子。
- 依赖方向：domain 零依赖；engine 仅 domain；game-core 允许 domain/data/engine；render 允许 domain/engine；render-nes 允许 render/data；audio 允许 render/domain；app 允许 platform/engine/core/render/domain/data；contract/pc 为组合根（pc 禁止直接依赖 engine/core/domain）。
- 门禁改动单独 commit 并写明基线影响；不绕过/弱化门禁；文档交付只放最终结论与证据，不写返工/轮次过程。
- 每切片完成后跑：`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`，并派独立 verifier 对抗复核。

## Review Focus

- 宽屏视口（384×224）时，房间边缘/世界图边缘（map_x=0 或 31、空房 0xFF）取景不得 panic 或读出别房间数据；超出世界图/空房格应为空（背景色）。
- 开启 `--map-overlay` 后，小地图/暂停地图/存档反馈必须锚定在**可见视口**（宽屏时在 384×224 视口内、不落到右侧 128 像素外），且默认 256×224 下与旧像素位置一致。
- NES 页翻转滚动（scroll_x 0→255→0 / scroll_y 0→239→0）时宽屏扩展列必须跟随当前活动页与邻房，不能永远显示同一房间或黑边。
- 未开启 `--map-overlay` 时，Scene 不得含任何叠加层（默认路径像素不变）；headless/契约路径不受叠加层影响。
- 存档/读档反馈的帧生命周期与原实现一致（30 帧、每帧 tick、渲染后显示），宽屏/窗口模式下不提前消失。

---

## 切片 S2：语义图层与宽屏连续世界取景

### Task 1: Scene 语义图层契约（game-render）

**Files (1):**
- Modify: `crates/game-render/src/lib.rs`

**Interfaces (1):**
- Produces:
  - `pub struct ColorRect { pub x: i32, pub y: i32, pub width: u16, pub height: u16, pub color: Rgb }`
  - `pub enum Overlay { Rect(ColorRect) }`
  - `Scene { background: TileGrid, background_layers: Vec<TileGrid>, sprites: Vec<Sprite>, overlays: Vec<Overlay>, palette_background, palette_sprite, backdrop }`
  - `pub struct WorldPage { pub map_x: u8, pub map_y: u8, pub grid: PageGrid }`
  - `pub struct WideView { pub viewport_width: u16, pub map_x: u8, pub map_y: u8, pub pages: Vec<WorldPage> }`
  - `SceneProjection::project_wide(&mut self, view: &ScreenView, wide: &WideView) -> (Scene, i32, i32)` 默认委托 `project(view)`。

- [x] **Step 1: 写失败测试（切片 S2 任务 1）**
  - `scene_overlay_rect_is_recorded`: 构造 `Scene`，加入 `Overlay::Rect(ColorRect { x: 10, y: 4, width: 8, height: 8, color: Rgb::new(1, 2, 3) })`，断言 `overlays.len()==1` 且字段往返。
  - `wide_view_pages_recorded`: 构造 `WideView { viewport_width: 384, map_x: 2, map_y: 3, pages: vec![WorldPage { map_x: 3, map_y: 3, grid: 空 PageGrid }] }`，断言字段。
- [x] **Step 2: 跑 `cargo test -p game-render --lib`**，确认因类型不存在失败。
- [x] **Step 3: 实现类型与 `SceneProjection::project_wide` 默认方法**，更新 `game-render` 内 `Scene` 字面量补 `background_layers: Vec::new(), overlays: Vec::new()`。
- [x] **Step 4: 跑 `cargo test -p game-render --lib`**，全绿。
- [ ] **Step 5: 提交** `feat(engine): Scene 增加语义图层与 WideView 契约`。

### Task 2: NES 渲染后端消费图层（game-render-nes）

**Files (2):**
- Modify: `crates/game-render-nes/src/present.rs`
- Modify: `crates/game-render-nes/src/scene.rs`（`SceneView` 字面量补 `Scene` 新字段）

**Interfaces (2):**
- Consumes: `Scene.{background_layers, overlays}`、`Overlay::Rect(ColorRect)`。
- Produces: `NesRenderer` 渲染流程：背景（并逐层画 `background_layers`）→ 精灵 → overlay 矩形；overlay 坐标以**可见视口**为原点，`render_layers_with_geometry(width,height)` 内按 `y_base = (height - 224)/2` 偏移（height=240 时 y_base=8）。

- [x] **Step 1: 写失败测试（切片 S2 任务 2）**
  - `render_scrolled_viewport_paints_overlay_rect_in_viewport_coordinates`: `Scene` 仅含 overlay `ColorRect { x: 10, y: 6, width: 4, height: 4, color: Rgb::new(255, 0, 0) }`；以 `NES_VIEWPORT` 调 `render_scrolled_viewport`；断言输出帧 `(10, 14)`（240 高帧中的 6+8）为红；且 `(10, 6)` 不为红。
  - `render_scrolled_viewport_without_overlays_matches_previous_pixels`: 空 overlay 的同一场景渲染帧与旧路径（`render_scrolled` 结果裁剪）逐字节一致（或与 fixture 期望一致）。
- [x] **Step 2: 跑 `cargo test -p game-render-nes --lib`**，确认失败。
- [x] **Step 3: 实现**：`rasterize` 背景循环迭代 `once(&scene.background).chain(scene.background_layers.iter())`；`render_layers_with_geometry` 在 `rasterize` 后调用 `paint_overlays(&mut rgb, width, height, y_base, &scene.overlays)`，`paint_overlays` 裁剪到帧内逐像素写 RGB。
- [x] **Step 4: 跑测试**，全绿；同时跑 `cargo test -p game-render-nes --lib` 既有 39 项不回退。
- [ ] **Step 5: 提交** `feat(render): NES 后端渲染语义背景层与叠加层`（S2 统一提交）。

### Task 3: 宽屏连续世界取景（game-render-nes + game-app）

**Files (3):**
- Modify: `crates/game-render-nes/src/scene.rs`
- Modify: `crates/game-app/src/view.rs`
- Modify: `crates/game-app/src/session.rs`
- Test: `crates/game-render-nes/src/scene.rs`（单测）、`crates/game-app/src/view.rs`（单测）

**Interfaces (3):**
- Consumes: `WideView`、`SceneProjection::project_wide`、`game_core::world::world_room_number`、`game_core::content::load_room_layout(area: u8, room: u8) -> Option<RoomLayout>`。
- Produces: `NesSceneProjection::project_wide` 对 `ScreenView::Game(view)`：
  - 先用 `project_game` 得到 `(scene, fine_x, fine_y)` 与精灵/调色板；
  - 若 `wide.viewport_width <= 256 || wide.pages.is_empty()` 直接返回；
  - 世界格原点：横向房间（`view.horizontal`）`left_cell_x = if (view.display_page & 1)==(view.active_page & 1) { wide.map_x } else { wide.map_x.wrapping_sub(1) }`，`top_cell_y = wide.map_y`；纵向房间对称。
  - `columns = (wide.viewport_width + fine_x + 7) / 8`，`rows = (240 + fine_y + 7) / 8`；每格世界 tile 坐标 = `(left_cell_x*32 + (view.scroll_x - fine_x)/8 + tx, top_cell_y*30 + (view.scroll_y - fine_y)/8 + ty)`；按 32×30 rem_euclid 取格内 tile、div_euclid 取世界格；
  - 世界格匹配顺序：当前 `wide.map_x/map_y` → `view.layout`；`view.other_layout` 的世界格 → 该布局；否则 `wide.pages` 中同坐标 `WorldPage.grid`；都没有 → `TileRef { tile: 0, palette: 0 }`（空/世界外）。
  - 【2026-12-29 更正（verifier-s2 P1）】原计划「世界格原点按 display/active 奇偶推导 + 逐格按 wide.pages 查」在滚动刚触发 `pending_room` 的瞬态帧取景错误（此时 `other_layout_cell` 仍是旧邻房，当前 `view.layout` 的真实世界格不在 pages 中）。实现改为：NES 单屏窗口（`tx < nes_columns`，`nes_columns = if fine_x == 0 { 32 } else { 33 }`）逐格沿用 `project_game` 的 `carry_x/carry_y/page/active_page/other_layout.unwrap_or(layout)` 选择；只有超出 NES 窗口的扩展列才按 `wide.map_x/map_y + (scroll_x - fine_x) + tx*8` 的世界格查 `wide.pages`。回归测试：`project_wide_nes_window_matches_single_screen_when_display_page_differs`、`project_wide_nes_window_matches_single_screen_when_vertical_scroll_pending`（scene.rs）、`wide_view_anchors_to_displayed_page_cell_during_pending_room_transition`（view.rs）；verifier 复现 `wide_matches_single_screen_across_scroll` 3200 帧 `mismatch_frames=0`。
  - `view::scene_view_wide(sim, smooth, viewport_width) -> (SceneView, Option<WideView>)`（或等价名字）：仅当 `viewport_width > 256` 时用 `world_room_number` + `load_room_layout` 装载所需邻格（横向：`left_cell_x-1..=left_cell_x+2` × `top_cell_y..=top_cell_y+1`；纵向对称），`SimSession` 内用 `HashMap<(u8,u8,u8), Option<PageGrid>>` 按 (area, cell_x, cell_y) 缓存。
  - `project_scene` 增参 `wide: Option<&WideView>`；`SimSession::render/render_with` 视口宽 >256 时用 `project_wide`，否则走原 `project`。
- [x] **Step 1: 写失败测试（切片 S2 任务 3）**
  - render-nes：`project_wide_uses_neighbor_page_tiles_for_columns_beyond_256`：构造 33 列 SceneView（layout 全 tile 1、other_layout 全 tile 2）+ `WideView { viewport_width: 384, map_x: 5, map_y: 5, pages: [WorldPage{map_x:6,map_y:5, grid 全 tile 3}] }`；断言背景 `columns >= 48`、前 32 列 tile 1、后 16 列中来自邻格列为 tile 3 或（同页 wrap 时的 tile 2，按映射明确断言）。
  - `project_wide_returns_same_background_for_nes_viewport`：`viewport_width=256` → 与 `project` 输出 background 等值。
  - app：`wide_view_loads_neighbor_room_layout`：在默认房间调用 `scene_view_wide(sim, true, 384)`，断言 `Some(WideView)` 且 `pages` 非空/列数与 256 不同（依赖 ROM 默认包）。
  - `default_viewport_does_not_build_wide_view`：`viewport_width=256` → `None`。
- [x] **Step 2: 跑测试确认失败**（新增测试编译失败/断言失败）。
- [x] **Step 3: 实现**（上述映射与缓存；`SimSession` 增加 `world_page_cache` 与构造函数初始化）。
- [x] **Step 4: 跑 `cargo test --workspace --locked`** 全绿；契约 `python3 tools/contract/run.py check` 通过（默认视口输出不变）。
- [x] **Step 5: 提交** `feat(render): 宽屏视口从连续世界取景`（随 S2 统一提交 241bdf5a 合入）.

### Task 4: 叠加层迁入 app/Scene（game-app + game-pc）

**Files (4):**
- Modify: `crates/game-app/src/ui.rs`
- Modify: `crates/game-app/src/session.rs`
- Modify: `crates/game-app/src/lib.rs`
- Modify: `crates/game-pc/src/main.rs`

**Interfaces (4):**
- `SimSession` 增：
  - `pub fn set_map_overlay_enabled(&mut self, enabled: bool)`、`pub fn map_overlay_enabled(&self) -> bool`
  - `pub fn notify_saved(&mut self)` / `notify_loaded()` / `notify_failed()`；`pub fn save_feedback(&self) -> Option<SaveFeedback>`（30 帧 tick 由 `render/render_with` 逐帧推进，与原窗口循环逐帧 tick 一致；`scene_overlays()` 只读）
  - `pub fn scene_overlays(&self) -> Vec<Overlay>`：
    - `map_overlay_enabled` 且 `map_projection()` 有 `current.is_some() || !explored.is_empty()`：
      - `activity().is_map()` → 全视口 `PAUSE_BACKDROP` 矩形 + 居中网格（`cell_px = (min(w,h)-16)/32 max 1`，`origin = (w-grid_px)/2`，同旧 `draw_pause_map`），每格 `Explored`/`Current` 颜色矩形（历史文本；`Explored` 枚举随 S3 删除）；
      - 否则小地图：`origin_x = w.saturating_sub(64+4)`, `y=4`, `cell_px=2`，每可见格 2×2 颜色矩形；
    - `save_feedback` 活跃：`(4,4,12,12)` `FEEDBACK_BACKDROP` + `(6,6,8,8)` `feedback.color()` 两矩形。
  - `SimSession::render_with`/`render` 在投影后执行 `scene.0.overlays = self.scene_overlays()`（`render_index` 不叠加）。
- `game-pc`：`session.set_map_overlay_enabled(map_overlay.enabled)`；F5/F9 后调用 `session.notify_*()`；删除本地 `save_feedback`、`draw_pause_map/draw_minimap/draw_save_feedback` 调用与 `MapOverlay`/`SaveFeedback` 相关导入；只保留 `crop_visible_rgb` + `shell.video().present`。
- [x] **Step 1: 写失败测试**（game-app）
  - `minimap_overlay_is_added_to_scene_and_pixels_match_legacy_draw`: 构造 session（或调用内部 `scene_overlays` 测试入口），`set_viewport(WIDESCREEN_VIEWPORT)`、`set_map_overlay_enabled(true)`，断言 `scene_overlays()` 含至少一个 `Overlay::Rect`，且其 x+y 落在 384×224 内（右侧锚定 x = 384-68 = 316）；默认视口下等价旧 `draw_minimap` 像素位置。（2026-12-30 注：S7 选项 A 已把 HUD 小地图改为 3×3 局部窗，384 视口锚定 x=356；本行 316 为 S7 前历史描述）
  - `pause_map_overlay_has_full_viewport_backdrop`: `activity().is_map()` 为真时（暂停+打开地图）overlay 含覆盖 0..w × 0..h 的 `PAUSE_BACKDROP` 矩形。
  - `save_feedback_overlay_lifetime`: `notify_saved()` → `scene_overlays()` 含两矩形；`render()` 30 次后消失；`notify_failed()` 颜色为红。
  - 现有 `ui.rs` 绘制测试保持通过（函数保留作为像素参考）。
- [x] **Step 2: 跑测试确认失败**。
- [x] **Step 3: 实现**（`scene_overlays` 与 `Scene` 注入；pc 清理）。
- [x] **Step 4: 跑 `cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`cargo fmt --all --check`；跑 `python3 gates/cli.py check` 确认全绿**。
- [x] **Step 5: 提交** `feat(app): 叠加层进 Scene 并移除壳层后处理`（S2 统一提交 241bdf5a）。

### Task 5: S2 验收与对抗复核

- [x] 生成截图（默认 256×224 与 `--widescreen --map-overlay`，重点验证宽屏无右侧空白、minimap 在视口右上角）并人工确认。
- [x] 派独立 verifier 子 agent（证伪立场），复核 S2 全部 commit 与默认路径像素不变性；verdict=pass 才进入 S3。（`verifier-s2` 2026-12-29 第二轮对 HEAD `f1eb1131`：VERDICT pass，985 passed/0 failed，独立 3200 帧复现 `mismatch_frames=0`，正常帧扩展列 2497 帧 0 错格，零回退。P2 三项：① view.rs 新测试只验基准格，已在注释中标明定位与真正 P1 覆盖在 scene.rs；② pending_room 瞬态帧扩展列沿用旧邻房格 1 帧错格，按本计划的更正记录判为可接受 P2；③ 竖滚测试已补扩展列断言。）

---

## 切片 E：敌人模块内聚化（参考 MZM；S2 之后插入执行）

> 目标：新增一个敌人只需新增一个垂直切片模块 + 注册一项；敌人的 AI、状态机/pose、动画帧选择、常量、命中盒、生成与初始化、攻击逻辑集中在同一模块内，共享框架只保留跨敌人机制（槽位、动画计时推进、移动/碰撞基元、弹幕池、可见性）。参考 MZM `src/sprites_ai/<enemy>.c`（整敌人状态机/pose/常量/动画指针）+ `src/data/sprites/<enemy>.c`（图形/调色板/帧数据）+ `src/sprite.c` 集中注册表；不复制其代码/数据。
>
> 约束：NES 保真行为与随机数/槽位顺序不变；`ai.rs` 不再堆叠按敌人的大 `match`；默认行为逐 tick 等价；既有用例零回退（若出现差异必须逐项判定为可接受容差或逻辑错误，不能含糊）。

### Task E1: 敌人注册表与共享框架
- 新建/重组 `crates/game-core/src/enemies/`：`registry`（敌人种类 → 实现/表）、`framework`（槽位、动画计时、移动/碰撞/可见性基元、弹幕池）；`ai.rs` 只保留通用入口/公共阶段，不再做按敌人的长分派。
- 测试：所有既有敌人都在注册表中可查（遍历种类断言无遗漏）；旧入口行为与迁移前一致。

- [x] E1 已落地（2026-12-29）：`registry.rs` 26 项注册表 + `framework.rs` 共享 `AiCall`/原语 + 8 个敌人 AI 迁入各自模块（sidehopper/waver/ripper/rio/crawler/pipe_bug/squeept/skree），`ai.rs` 仅保留 `AiOutcome`/`run_ai` 入口；注册表遍历测试 2 个。

### Task E2: 逐敌人垂直切片迁移
- 顺序建议：`skree` → `polyp` → `swooper` → `multiviola` → `mellow` → `metroid` → `dragon` → `rinka` → `pipe_bug_holes` → `projectile`/`explosions` → `boss`。
- 每个敌人模块内包含：pose/状态枚举与常量、初始化/生成、AI 步进、动画帧/精灵描述选择、命中盒与接触响应、攻击/弹幕配置；共享数据（槽位数组等）通过框架类型访问，不新增分散表项。
- 每个迁移步骤：保留旧实现对照测试或逐 tick 等价测试，迁移后旧分支/表项删除；`cargo test --workspace --locked` 全绿。

- [x] E2 已落地（2026-12-29）：skree/waver/ripper/rio/crawler/pipe_bug/squeept/sidehopper AI 迁入各自模块；`pipe_bug_holes.rs` 承接 spawn/empty 槽；`metroid.rs` 承接 `is_metroid_type`；boss 家族由注册表直接指向 `ai_kraid/ai_ridley/ai_kraid_lint/ai_ridley_fireball`（无二次分派）。mellow 生成/更新、projectile/explosions 池原已在各自模块。共享框架 `common.rs` 仍保留少量按敌人类型分支的既有交互特判（Tourian 区类型 2/4 直接消亡、管道虫音效 `enemy_type & 15 == 7`、拾取奖励按 `enemy_type != 0` 区分 Metroid），本次未迁移，属后续 E2 残余（verifier-e P2-2 记录）。

### Task E3: 清理、验收与对抗复核
- 删除旧分散的按关注点切分的敌人表/分支；确认加新敌人的改动面（模块 + 注册一项）。
- 跑 `cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`；既有用例零回退，差异逐项列出并明确分类（可接受容差 / 逻辑错误必修）。
- 提交后派独立 verifier 子 agent 证伪复核，verdict=pass 才进入 S3。

- [x] E3 已落地（2026-12-29）：`registry.rs` 为唯一敌人 AI 注册表（26 项，测试由五区×16 路由表反推变体集合）；`ai.rs` 无按敌人分派；`run_boss_ai` 仅测试保留（`#[cfg(test)]`）；验证 `cargo test --workspace --locked` 987 passed、`tools/contract/run.py check` 通过、`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0。

---

## 切片 S3：房间定义/实例与地图网格

> 2026-12-29 更正（用户 m40788 裁定）：本切片原设计的 `RoomDefinition`/`RoomDefinitionKey`/`RoomInstance`/`CellCoord`/`AreaMapGrid`/`WorldData`/`Explored` 与 `project_world_map`/`project_area_map`/`area_map_grid`，以及 S5 Task 14 的 `RoomGraph`/`RoomMetadata`/`RoomEdge`/`default_room_graph`，已被用户判定为照搬 MZM 且无必要；地图模型简化为「每区域 32×32 已探索屏幕格位图（`game_domain::Minimap`，MZM `visitedMinimapTiles[area][32]` 语义）+ 一份存档（`SaveSnapshotV3` 存全区位图；v1/v2 读入迁移）」，`game-engine::map` 只保留 `MapProjection`/`project_minimap`。下列 Task 6-10、14 的 `[x]` 记录为历史落地记录，其引入的中间抽象随后被删除；当前有效实现以 `crates/game-domain/src/world.rs`、`crates/game-engine/src/map.rs`、`crates/game-domain/src/save.rs`、`crates/game-app/src/session/mod.rs`（2026-12-30 拆分后为 `session/{mod,render,save,tests}.rs`）为准。

> 目标：引入 `RoomDefinition`（布局模板）与 `RoomInstance`（地图格上的屏幕实例）两层；`AreaMapGrid` 基于 NES WorldMap 32×32 格（每格房号 → 模板实例）；探索从 `Vec<RoomKey>` 改为屏幕位图（`Explored` 集合/位图）；地图投影改为按世界图格而非 `RoomMetadata.map`；存档 v2 迁移。默认 NES 行为不变；数据常量（511 格/47 房号）用 ROM 资产包测试。

### Task 6: game-engine 房间/地图语义
- 新增 `RoomDefinitionKey { area: AreaId, index: u8 }`、`RoomDefinition { key, layout: RoomLayout }`、`CellCoord { map_x: u8, map_y: u8 }`、`RoomInstance { cell: CellCoord, definition: RoomDefinitionKey }`、`AreaMapGrid { width: u8, height: u8, cells: Vec<Option<RoomInstance>> }`、`WorldData { area: AreaId, map: AreaMapGrid, explored: ... }`；
- 测试：`area_map_grid_stores_instances_per_cell`、`empty_cell_is_none`、`world_data_starts_empty`。
- 提交 `feat(engine): 房间定义/实例与区域地图网格类型`。
- [x] Task 6 已落地（2026-12-29）：`crates/game-engine/src/room.rs` 类型（`RoomDefinitionKey/RoomDefinition/CellCoord/RoomInstance/AreaMapGrid/WorldData/Explored`）+ 7 个引擎测试（Task 6 类型 5 个 + Task 8 位图 2 个）。

### Task 7: NES 世界图 → AreaMapGrid 派生
- `game-core::content`（或新 `world` 模块）提供 `area_map_grid(area: AreaId) -> AreaMapGrid`，对 32×32 WorldMap 每格非 0xFF 房号填 `RoomInstance { cell, definition: { area, index: room } }`；
- 测试：默认资产 511 格非空、47 个不同房号、房号 6 占 44 格；越界/0xFF 为空；`start_viewport_for` 仍正确。
- 提交 `feat(engine): NES 世界图派生区域地图网格`。
- [x] Task 7 已落地（2026-12-29）：`crates/game-core/src/world.rs::area_map_grid` + 2 个测试（511 非空格/47 房号/房号 6 占 44 格、各区域 definition 一致）。

### Task 8: 探索位图与世界数据
- `WorldData.explored` 用按格位图（每格 1 bit，`explored.contains(cell)` / `mark_explored(cell)` / 迭代已探索格）；`Progress` 保留能力/坦克，探索改由 `WorldData` 或 `game-engine` 提供；
- 测试：标记/查询幂等、32×32 边界、bit 布局稳定（与 MZM 行位图可比）。
- 提交 `feat(engine): 世界数据承载屏幕级探索位图`。
- [x] Task 8 已落地（2026-12-29）：`Explored` 32×32 位图（行 `Vec<u32>`，`mark/cells/rows`）+ `WorldData` 挂接；位图布局与幂等/边界 2 个测试。

### Task 9: 地图投影改按地图网格
- `game-engine::map` 的投影从 `&RoomGraph`/`RoomKey` 改为 `&WorldData`/`&AreaMapGrid`（或新增函数，旧 API 保留到 S6 迁移完成）；`game-app::session.progress/map_projection` 改用世界数据；默认资产投影结果与旧路径一致（NES 默认房号逐格）。
- 测试：511 格投影 = 旧 `project_area_map` 对默认内容的结果；探索 2 格 → 投影高亮 2 格。
- 提交 `feat(engine): 地图投影改按房间实例/地图格`。
- [x] Task 9 已落地（2026-12-29）：`project_world_map(&WorldData, Option<CellCoord>)`（旧 `project_area_map` 保留到 S6）；`SimSession` 按区域缓存 `WorldData`（`area_map_grid` 派生 + `Progress.explored` RoomKey 迁移为同房号全部屏幕格），`step()` 标记当前视口格、`restore_snapshot()` 重建并标记快照视口格、`map_projection()` 改用世界图；测试：511 格默认投影（game-core）、2 格高亮/空网格回退（game-engine）、session 屏幕格迁移与当前格。更正（verifier-s3b P2-1）：默认资产旧 `project_area_map` 路径是 row-major 占位（`RoomMetadata.map` 未声明，`fallback=true`），S3 改用 NES 世界图真实坐标属有意的行为升级，不再追求与旧路径逐格等价。

### Task 10: 存档 v2 与迁移
- `SaveSnapshotV1` → 新版本（v2）增加 `explored_cells` 位图/世界数据；旧 v1 读入按 RoomKey→当前地图格迁移；`crates/game-domain/src/save.rs` 版本化 + CRC；测试迁移往返/损坏拒绝。
- 提交 `feat(engine): 存档 v2 承载屏幕探索位图`。
- [x] Task 10 已落地（2026-12-29）：`SaveSnapshotV1` → `SaveSnapshotV2`（`SAVE_SCHEMA_VERSION=2`），新增 `explored_cells: Vec<MapCell>`（32×32 内坐标，`MAX_EXPLORED_CELLS=1024`）；`decode` 兼容 v1（位图为空）与 v2（位图权威），v1 由会话按 RoomKey→世界图屏幕格迁移；测试：v2 往返、v1 读入迁移、越界屏幕格拒绝、域损坏拒绝（game-domain 80、game-app 41）。

## 切片 S4：相机与滚动语义

### Task 11: CameraState / ScrollRegion 类型与规则无关语义
- `game-engine`：`CameraState { position_x, position_y, velocity_x, velocity_y }`、`ScrollRegion { x_start,y_start,x_end,y_end, breakable_x, breakable_y, extended_direction, extended_value }`、`CameraConfig`/`follow` 保留；
- 测试：区域包含判定、速度限制、锚点居中（X=50%、Y=60%）。
- [x] Task 11 已落地（2026-12-29）：`crates/game-engine/src/camera.rs` 新增 `CameraState`（位置/速度 + `step_toward` 按速度帽推进）、`CameraVelocityCaps`、`ScrollRegion`（`x_start/y_start/x_end/y_end/breakable_x/breakable_y/extended_direction/extended_value`，`contains/clamped/extended/camera_x/camera_y`）、`ExtendedBound`；`CameraConfig`/`follow` 保留；测试 3 个（区域包含与夹取/扩展、速度帽与逐帧位移、锚点 50%/60% 与区域/无区域取景）。

### Task 12: 现代 camera ruleset
- `game-engine` 新增 `CameraRules`（MZM 语义：最多 2 个同时生效区域取平均、速度帽、锁屏 None/Position/Middle、无区域退化锚点、morph 偏移）；单元测试用 MZM 语义样例（给定 Samus/区域 → 期望相机）。
- 提交 `feat(engine): 相机与滚动区域语义规则`。
- [x] Task 12 已落地（2026-12-29）：`CameraRules`（`anchor_x_percent`/`anchor_y_percent`/`padding_x`/`padding_y`/`velocity_caps`/`CameraLock{None,Position,Middle}`/`morph_offset_y`）与 `CameraTarget`、`desired_position`/`step`；MZM 语义样例测试（两区域取平均且最多 2 个、锁屏 Position/Middle、变形球偏移、无区域退化锚点、速度帽步进）。
- 更正（2026-12-30，verifier-map P2-1）：`CameraRules` 当前无生产消费者（`game-app::session` 使用 `Camera::follow`），`CameraTarget.room_has_scrolls` 仅在规则层测试中验证；后续接入相机规则时由调用方按房间 scrollsFlag 传入。

### Task 13: NES 页滚动保留 + 相机成为渲染输入
- `SceneView` 增加相机/视口字段（或 `WideView` 带相机偏移），默认 NES 路径相机值等于旧 scroll 输出（像素不变）；现代宽屏用相机取景；
- 测试：默认路径像素回归；相机平移 8px 时背景偏移一致。
- 提交 `feat(render): 相机成为渲染输入`。
- [x] Task 13 已落地（2026-12-29）：`game-render` `WideView` 新增 `camera: Option<CameraOffset>`；`game-app::view::wide_view` 以 NES scroll 填充相机（默认路径像素不变）；`game-render-nes::project_wide_camera` 以相机像素偏移从世界图格取景（相机等于 scroll 时沿用页奇偶路径）；测试：默认相机=scroll 与默认路径背景逐格一致、相机右移 8px 背景左移一格（render-nes 48 tests）。
- 更正（2026-12-29，verifier-s4 P1/P2）：相机路径精灵补差改为 `(scroll - nes_fine) - (camera - camera_fine)` 且跳过 `SMALL_SPRITE_FLAG`（HUD 固定屏幕坐标），新增精灵位移/HUD 固定断言（render-nes 49 tests）；`CameraState` 分离 `desired_*`（gCamera）与 `displayed_*`（gBg1），速度帽只作用显示偏移；`CameraVelocityCaps::default()` 改 ±2 可见像素（`EIGHTH_BLOCK_SIZE=8` 子像素）；变形球 `morph_offset_y` 仅在无生效区域退化路径生效；`view.rs` 测试补 `wide_view.camera == Some(scroll)` 断言。
- 更正（2026-12-29，verifier-s5 P2-1/P2-2）：相机 morph 判定改为房间级 scrollsFlag（MZM `refs/mzm/src/scroll.c` `ROOM_SCROLLS_FLAG_HAS_SCROLLS`）——`CameraTarget` 新增 `room_has_scrolls: bool`，`desired_position` 仅在 `morphing && !room_has_scrolls` 时应用 `morph_offset_y`，规则输入由调用方传入，`game-engine` 不持有游戏规则；新增 `project_wide_camera_with_scroll_fine_and_smooth_off_shifts_sprites` 覆盖 scroll+fine、smooth=false 与精灵补差/HUD 固定（render-nes 50 tests）。

## 切片 S5：连接与模式

### Task 14: 连接数据进入 RoomGraph
- `game-domain::room_graph` 增加 `RoomEdge { from: RoomKey, kind, to: RoomKey, door: Option<DoorLink> }`；NES 门/电梯/世界图派生连接；测试 `default_room_graph` 有门边/电梯边/世界图邻边（取真实门表样例）。
- 提交 `feat(engine): 房间图连接边数据化`。
- [x] Task 14 已落地（2026-12-29）：`RoomEdge` 增 `kind: RoomEdgeKind{WorldMap,Door,Elevator}`、`door: Option<DoorLink>`，`connect_edge` 校验同向唯一、电梯边允许跨区目标；`game-core::content::default_room_graph` 由 `area_map_grid` 给节点 `map`，从 `room_connection_records` 派生门边（`DoorLink`）、从房间流/特项（`item_type&15==4`）派生电梯边（目标同房号跨区）、补齐世界图邻边（area0: 47 节点 182 边=28 门+154 世界图；电梯边 3 条等）；测试 `default_room_graph_derives_nes_door_elevator_and_world_map_edges`、`default_room_graph_links_every_room_to_its_edges`、`connect_edge_records_kind_and_door_link`（既有节点数断言保留，仅更新 map/边非空）。

### Task 15: GameMode / InGamePhase 状态机
- `game-engine::mode` 增加 `GameMode { Title, Menu, Intro, InGame(InGamePhase), Pause, Map, Ending }`、`InGamePhase { DoorTransition, LoadingRoom, Playing, Dying, NoClip }`；`Activity` 从模式派生；app 路由/暂停从 sim 状态推导模式；测试模式映射。
- 提交 `feat(engine): 游戏模式与局内阶段状态机`。
- [x] Task 15 已落地（2026-12-29）：`game-engine::mode` 新增 `GameMode{Title,Menu,Intro,InGame(InGamePhase),Pause,Map,Ending}`、`InGamePhase{DoorTransition,LoadingRoom,Playing,Dying,NoClip}`、`GameMode::derive`（由 `game_domain::Mode`+暂停/地图/门过渡/载房/死亡只读标志推导）与 `activity()`；`SimSession::game_mode()` 由 sim 状态推导、`activity()` 改为派生；`game-app` 再导出 `GameMode/InGamePhase`；测试：模式映射、活动映射、会话 title→pause→map→door transition。

## 切片 S6：存档分层

### Task 16: SaveWorldData / RunState 分层
- `game-engine::save`/`game-domain::save`：`SaveWorldData`（探索位图、道具、hatch、事件、不再生砖块）与 `RunState`（房间/玩家/相机/实体瞬态）；NES v1 快照转换成世界数据；测试 v1→v2 迁移与往返。
- 提交 `feat(engine): 存档世界数据与运行态分层`。
- [x] Task 16 已落地（2026-12-29）：`game-domain::save` 拆 `SaveWorldData{kraid_status,ridley_status,bridge_spawned,item_history,missile_tanks,explored,explored_cells}` 与 `RunState{area,room,map_x,map_y,scroll_x,scroll_y,display_page,direction,scroll_blocks,paused,player,camera_x,camera_y}`，`SaveSnapshotV2{world,run}` + `from_parts/world()/run()`；v2 二进制布局不变、v1 读入 `explored_cells` 为空并标 `is_legacy_v1()` 由会话按 RoomKey 迁移；`Sim::restore_snapshot` 与 `SimSession` 读写分层字段；`game-domain`/`game-app` 再导出 `SaveWorldData/RunState`；测试：分层往返、v1→v2 迁移（空位图）、v2 位图权威、旧 RoomKey 屏幕格迁移。
- 更正（2026-12-29，用户 m40788 裁定）：地图模型简化后存档升级为 `SaveSnapshotV3`，`SaveWorldData` 以每区 32×32 `Minimap` 位图承载探索（`legacy_explored: Vec<RoomKey>` 仅用于 v1/v2 旧档读入迁移），旧 `explored`/`explored_cells` 字段已删除；v1/v2 跨区 `RoomKey` 由会话按各自区域展开迁移（verifier-map P1 修复）。

## 切片 R：仓库结构与模块边界整理（2026-12-30，用户 m41514/m41543 指示）

原则：不新增、不重命名 crate（除非有独立评估与理由）；保持现有依赖方向门禁；新增抽象必须立刻有生产消费者与测试（`AreaMapGrid/WorldData/RoomGraph` 已删的教训）。

### Task 17: 仓库地图与 crate 元数据
- 新增 `docs/design/repo-map.md`（或 `crates/README.md`）：14 个 crate 的职责与依赖图（domain 零依赖 → engine 仅 domain → core domain+data → render domain+engine → app 装配 → pc/contract 组合根；后端 trait），同名模块对照表（room/world/mode/enemy/save/sound 等），"想改什么去哪找"。
- 给缺 `description` 的 crate（game-domain/game-core/game-render/game-render-nes/game-engine）补齐 Cargo.toml 描述；`game-engine` 的 lib.rs 写明边界：仅规则无关机制，游戏专属输入由调用方传入（不持有游戏规则）；`game-domain` 文档写明含纯编解码（save/password）的现状或后续拆分评估。
- 验证：`python3 gates/cli.py check`（docs-links/元数据）；提交 `docs(design): 仓库地图与 crate 职责`。

### Task 18: game-app 会话模块拆分
- `crates/game-app/src/session.rs`（1373 行）按职责拆为子模块（会话核心、存档/恢复、音频、输入/覆盖层/脚本等；不新增 crate，公开 API 与行为不变；测试覆盖不减少）。
- 验证：`cargo test --workspace --locked` 全绿、既有用例零回退、`tools/contract/run.py check`、`gates/cli.py check`；提交 `refactor(app): 拆分会话模块`。
- [x] Task 18 已落地（2026-12-30）：`session.rs` 拆为 `session/{mod,render,save,tests}.rs`（核心步进/模式/小地图/视口/相机/访问器、渲染/叠加层/反馈/音频、快照/恢复/存储槽；公开 API 与行为不变，测试 1026 不变）；验证 fmt、全量测试、contract check、gates PASS=22。

### Task 19: 命名与编解码边界（评估项）
- 评估 `game-domain/src/save.rs`/`password.rs` 的编解码职责是否留在 domain（文档明确）或后续拆 `game-format`；评估 `game-contract` 名称是否改为测试台描述（不急于重命名）。
- 只做最小文档更正，避免未经评估的大改名；验证同 Task 17。
- [x] Task 19 已落地（2026-12-30）：评估结论写入 `docs/design/repo-map.md`「编解码与命名边界」——`save.rs`/`password.rs` 暂留 domain（纯编解码、无第二消费者，触发条件=独立格式消费者或多版本格式并存时再拆 `game-format`）；`game-contract` 暂不重命名（契约测试台，与门禁/清单命名一致）。
