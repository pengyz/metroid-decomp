# 现代地图（16px/格 程序生成房间图）实施方案

> 状态：2026-12-30 起草，分支 `feat/modern-map-16px`；HUD 形态/标记细节待用户确认后进入实现。
> 【2026-12-30 更正：用户 m46965】**待实现项（暂缓）**：先把现代化地图记录下来作为待实现项；项目中心转向「去 NES 保真语义、只保留现代化语义」（方案见 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md`）。本文件保留已确认需求、MZM 考证与任务分解，待去保真迁移完成后再排期实施。
> 依据（用户裁定）：m45378「直接做16px的，先出一个版本，截图给我看看效果」；m45642「你现在绘制的图似乎是按“屏”投影的，我们需要的是“房间”语义，一个“房间”应该是一个方块，大房间可以绘制的更长/宽，它的边界是通过门/和其他区域的连接点决定的」；m46268「颜色方面，使用 3 态: 未探索=灰(黑),已探索=蓝，隐藏房间=绿色（步进到隐藏空间点亮）. 能量罐/超级导弹/等彩蛋要展示. 地图房要展示. 区域名称要展示. 但是未拿到的隐藏/特殊物品不要展示. 进房间过程中，可以不要实时更新地图记录，可以进入后再算」；m46214/m46188/m46708（区域重叠、电梯连接与 93 格缺口调查）。
> MZM 参考考证：`docs/findings/mzm-minimap-rendering.md`（commit `b8038c9c`）。

## 需求（已确认）

1. 放弃纯色块小地图/暂停地图；按 **16px/格**（1px = 一个 8×8 房间 tile）用真实房间布局程序生成形状，隐藏地形细节。
   > 【2026-12-30 更正】去保真后数据源改为新 `ContentPack` 的 `RoomDefinition`（canonical 8px tile 层）；`game-core::content::load_room_layout`（32×30 为 NES 内容默认，新模型宽高参数化）仅作迁移前参考。见 `2026-12-30-de-nes-fidelity.md`。
2. **房间语义**：一个房间是一个方块；大房间可更长/更宽；房间边界由门/与其他区域的连接点决定。临时原型 `target/map-rooms-brinstar.png` 用「相邻屏幕边缘可通行且两边均无门对象则合并，有门/跨区断开」得到 54 个房间组，作为初始算法（去保真后由 `RoomGraph` 显式门/电梯边替代该启发式）。
3. **三态配色**：未探索=灰/黑、已探索=蓝、隐藏房间=绿（进入隐藏空间后点亮）。
4. **显示信息**：区域名称、已获得道具（能量罐/超级导弹等）、地图房、Boss 房、电梯房、存档房、恢复房等特殊房间使用文字/特殊图案标识、当前位置；**不显示未拿到的隐藏/特殊物品**。
5. 探索记录在**进入房间后**更新（进入过程可逐帧变化，但不实时写地图）。
6. 默认 NES 路径像素不变（256×224）；既有 84 场景不回归；新增测试+独立 verifier pass。
   > 【2026-12-30 更正】本条随去 NES 保真语义退役：实现时改为内容等价/现代语义功能脚本验收（见 `docs/superpowers/plans/2026-12-30-de-nes-fidelity.md` §5）。

## 现状（2026-12-30）

- `master` HEAD `b8038c9c`（`docs(findings): 考证 MZM 小地图与暂停地图绘制`），工作树唯一未跟踪 `crates/game-core/examples/diag_map.rs`（连通性诊断探针，309 行）。
- 之前分析均为只读调研 + 临时原型，无代码提交：临时 `map_proto.rs`/`roomgroup.rs`/`fullmap.rs`/`probe_rooms.rs`/`elev_probe.rs`/`probe_room.rs`/`probe_missing.rs`/`dump_wm.rs` 等已在运行后删除。
- 原型产物（`target/`，gitignore，不入库）：`map-rooms-brinstar.png`（16px 房间语义）、`map-proto-a0..a4.png`、`map-proto-brinstar.png`、`all-areas-map.png`、`render_mzm_minimap.py`、`mzm-*.png`。
- 数据/显示链路：`game-core::Minimap` 每区 32×32 visited 位图 + `SaveSnapshotV3`；`game-core::minimap::{MapProjection, project_minimap}`（`is_visible` 为 `MapProjection` 方法）；`crates/game-app/src/ui.rs::minimap_overlays`（右上 3×3，8px/格，灰/黄）与 `pause_map_overlays`（深色底+32×32 网格）；`crates/game-app/src/session/mod.rs` 每帧标记视口格；`--map-overlay` 开启、暂停 `M` 键切换。
- 电梯/区域结论：5 区共用 32×32 WorldMap（格值=房间号，按当前区 `RoomPtrs` 解释）；4 对双向电梯（B(22,11)↔N(22,13)、B(7,18)↔K(7,20)、B(3,2)↔T(3,4)、N(25,22)↔R(25,24)），每趟 2 屏=480px=2 行；Tourian(1,3) `$8F` 结局；Norfair(22,11)/Kraid(7,18) 两条 "from Brinstar" 不构成额外正常连接。共享坐标下跨区重叠 34 格（a0∩a1=10、a0∩a2=12、a0∩a4=9、a1∩a4=3）。

## 未决问题

1. **连通性 BFS 规则错误（93 格缺口）**：overlap-only 并集 418/511；door_either 并集 448/511。滚屏在屏幕中部触发（`SCROLL_RIGHT_TRIGGER=143`、`SCROLL_LEFT_TRIGGER=113`），`ScrollState::scroll_right/left` 只在 `scroll_x==0` 查门挡字（`scroll_blocks`）与目标格非空，不以邻房边缘可通行判定；门对象固定 y=0x68（行 13）、只有侧+锁型（`RoomDoor{side,kind}` 无行位置）。需按真实滚屏模型（房内可达触发区 + 目标格非空 + 门挡 + 竖直触发阈值）重算，并核对同房号重复格（例 Norfair (22,15)/(23,15)=0x06）与全实心房（area0 r8）。
2. **区域布局**：共享 WorldMap 坐标下区域重叠（34 格）；现代图是否按区独立平铺（只在电梯端点连 2 格竖线），以及房间语义分组后的相对位置算法。
3. **HUD 尺寸**：16px/格下 3×3 局部窗=48×48 偏大；HUD 是否缩放/用更小格、暂停图 16px/格。
4. **标记数据来源**：已拿道具（`Progress`/`WorldState`）、Boss（事件位）、地图/存档/恢复/电梯房（房间对象/特殊物品表）、区域名（`AreaHeader`）。
5. **隐藏房间绿色**的判定语义（哪些房间算隐藏/如何「点亮」）。
6. 存档是否需要新增下载态/区域名等字段。

## 任务分解（待评审）

1. **连通性与分组**：按真实滚屏模型修正全图可达（解释/消除 93 缺口），给出 `game-core` 可测 API；房间语义分组（门/跨区断开）；按区独立布局。
2. **渲染**：16px/格 房间形状、三态配色，替换 `ui.rs` 纯色块；`Overlay` 像素输出测试；去保真后不再以「默认 256×224 路径像素不变」为验收（按现代语义功能脚本+人看录像）。
3. **标记与信息**：区域名、已获道具、地图/存档/恢复/电梯/Boss 房、当前位置；不显示未拿隐藏物品。
4. **交互/更新**：进房后写探索记录；`--map-overlay`/`M` 键/HUD 尺寸。
5. **验收**：`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`python3 gates/cli.py check`、截图/脚本（`data/scenarios/`+人看录像）、独立 verifier pass（`tools/contract/run.py check` 随去保真退役，不再作为本方案验收项）。

## 下一步

先请用户确认 HUD/标记形态与区域布局（或按暂定：暂停图 16px/格、HUD 暂按缩放/保留开关）；随后修正连通性模型（Task 1）并实现。
