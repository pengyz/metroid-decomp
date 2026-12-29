# S7 小地图/地图 UI 提案（选项 A 暂定实施，待用户确认）

> 状态：2026-12-30 按用户 m41556「继续推进计划」与 m40621「地图语义优先对齐 MZM」以选项 A **暂定实施**（用户尚未明确选择，保留下方「待用户确认」各项供调整；如用户改选 B/C 则按确认回退/替换）。
> 依据：用户 m40621「我们的地图语义应该是优先对齐mzm的」、m40788「可能一个小地图，和一份存档就足够了」、m41556「继续推进计划」。

## 现状（本仓，2026-12-30）

- 数据模型：`game-domain::Minimap` 每区域 32×32 已探索位图；`game-engine::map::{MapProjection, project_minimap}` 只读投影；存档 `SaveSnapshotV3` 保存全部区域位图。
- 会话：`crates/game-app/src/session/mod.rs` 在 `Mode::Game` 时每帧标记当前视口格；`map_overlay_enabled` 默认关闭，`--map-overlay` 启动参数开启；暂停时 `M` 键切换 `map_open`。
- 叠加层：`crates/game-app/src/ui.rs` 的 `minimap_overlays` 以当前格为中心在视口右上角画 3×3 窗口（每格 8px，越界/窗口外不画；S7 前为 32×32、每格 2px 的整区缩略图，已被选项 A 替代）；`pause_map_overlays` 铺深色底板并居中画 32×32 网格。二者都通过 `Scene::overlays` 渲染，默认 256×224 路径像素不变。

## MZM 显示形态（真源）

- HUD 小地图：`refs/mzm/src/hud.c:31-35` 常量 `HUD_MINIMAP_Y/X`、`HUD_MINIMAP_SQUARE_Y/X`；`refs/mzm/src/hud.c:182-210` 两个 OAM 物体——8×8 闪烁方块与 32×32 小地图（`OAM_SIZE_S_32x32`，palette 5）。
- 小地图内容：`refs/mzm/src/minimap.c:384-445` `MinimapDraw` 以 `gMinimapX/gMinimapY` 为中心取 3×3 地图瓦片（每行 3 个 8×8 瓦片、共 3 行），写入 `gMinimapTilesGfx`；越界位置回退到 `limit` 瓦片。`refs/mzm/src/hud.c:1221-1226` 每帧只 DMA 一行更新到 VRAM。
- 当前位置：`refs/mzm/src/minimap.c:231-285` 的 `gMinimapX/Y = 屏幕格 + RoomEntry.mapX/mapY`；探索置位在 `refs/mzm/src/minimap.c:84-123`（`gVisitedMinimapTiles[area][32]` 行位图）。
- 暂停地图：`refs/mzm/src/menus/pause_screen_map.c:320,552,601-616,905-940` 把整区 32×32 `gDecompressedMinimapVisitedTiles` 搬入 VRAM 显示，逐行下载。

## 可选显示形态

1. **选项 A（推荐，已暂定实施）：HUD 3×3 局部窗 + 暂停整区图**。HUD 小地图只显示当前格周围 3×3 格（越界格不画；MZM 在越界时改为绘制 (31,31) 的 `limit` 瓦片，见 `refs/mzm/src/minimap.c:421-439`，此为本实现的已知差异），暂停界面显示整区 32×32 已探索位图；仍用灰/黄纯色块（已探索/当前格），不引入 MZM 的地图瓦片图形。
2. **选项 B：保持现状**。HUD 仍是整区 32×32 缩略图（2px/格），暂停大地图不变；只修文档与测试。
3. **选项 C：房间形状瓦片**。HUD 小地图用房间布局图形（类似 MZM 的 `gDecompressedMinimapData`/瓦片）而非色块；需要从 NES 房间布局导出或重新设计图形数据，成本明显更高，建议后续另评估。

## 待用户确认（选项 A 已暂定实施，以下各项仍待答复）

- 采用哪个选项（当前暂定 A；B=回退 32×32 缩略图，C=房间形状瓦片）？
- HUD 小地图默认开启还是保持 `--map-overlay` 开关（当前保持 `--map-overlay` 开启）？
- 是否只在游戏画面显示（标题/菜单/暂停时隐藏或替换）？
- 暂停地图显示整区 32×32（当前实现）还是仅当前 3×3/5×5 视野？
- 是否需要 5×5 而非 3×3（当前 3×3，是 MZM 原版尺寸）？
- 颜色：保持灰=已探索/黄=当前（当前实现），还是采用 MZM 风格配色？
- 边缘越界格：保持本实现「不画」还是改成 MZM 的 `limit` 瓦片回退？

## 若采纳选项 A 的预估改动面

- `crates/game-app/src/ui.rs`：`minimap_overlays` 改为以 `projection.current` 为中心的 3×3 窗口（含越界处理），新增/调整测试。
- `crates/game-app/src/session/mod.rs`、`crates/game-app/src/ui.rs` 测试与 `crates/game-render` 的 overlay 类型（若需新增，按用户确认后再定）。
- 文档：`docs/spec/mzm-concept-alignment.md` S7 行与计划记录；不新增 crate 依赖，不改数据模型与存档格式。
- 验收：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 tools/contract/run.py check`、`python3 gates/cli.py check`、默认 256×224 像素不变、独立 verifier 复核 pass。

## 已实施（2026-12-30，选项 A，暂定待用户确认）

- `crates/game-app/src/ui.rs`：`minimap_overlays` 改为以 `projection.current` 为中心的 3×3 窗口（每格 8px，锚定视口右上角，越界格/窗口外格不画，`current` 为空时无小地图），对应 MZM `MinimapDraw` 的 3×3 局部显示。
- `pause_map_overlays` 保持整区 32×32 全图（MZM 暂停地图整区数据语义）。
- 测试：`minimap_overlays_anchor_to_viewport_corner_and_mark_explored_current`（坐标更新为 3×3 窗口）、新增 `minimap_overlays_show_only_3x3_window_around_current` 与 `minimap_overlays_clip_at_grid_edge`；`crates/game-app/src/session/tests.rs` 的小地图锚定断言同步为 `x >= 356`（384 视口）。
- 文档：`docs/spec/mzm-concept-alignment.md` S7 行与计划 S7 记录已更新。
- 待确认项（可后续调整）：HUD 默认开关仍为 `--map-overlay`；5×5 选项；颜色/瓦片形态；暂停地图显示范围。
