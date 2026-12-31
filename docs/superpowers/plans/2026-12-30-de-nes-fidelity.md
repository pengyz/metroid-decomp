# 去 NES 保真语义：现代化语义迁移、房间格式对齐与等价证明方案

> 状态：修订版 2026-12-30（按 `verifier-de-nes-plan`/`verifier-de-nes-plan2` P0/P1/P2 修订；按用户 m47143/m47164 加入 Task 0 架构债清理与概念所有权重构）；分支 `feat/modern-map-16px`，legacy 基线 tag `legacy-nes-semantics`（`004316da`），HEAD 见 `git log -1`。
> 落地记录（2026-12-30）：D0.1 合并 `game-engine`→`game-core` 提交 `c89ca8ba`（`verifier-d01` pass-with-changes：P1 `tools/tests/test_architecture_boundary.py` 已随 D0.2 改为 game-core fixture；P2 `map.rs` 模块文档已恢复 `//!`）；D0.2 解散 `game-domain` 按概念并入 `game-core` 提交 `74ffd12d`（`verifier-d02` verdict=pass，无 P0/P1；P2 已收口：selftest build-dependencies 断言收紧为 `==2` 并断言两条消息、残留 domain 设计文档更正注记与过时注释修正、`concept-ownership.md` 旧导出描述修正）；Task 0 四命令实测：fmt 通过、`cargo test --workspace --locked` 1098 passed/0 failed、contract 43 字段/15 事件/84 场景/0 容差、`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（dependency crates=12 edges=27 violations=0；core-shape `modules=36 files=82 lines=46591 module_scc=0 max_file=player/mod.rs:2992/3000 max_module=enemies:10201/16000`）。
> 落地记录（2026-12-30，Task 1）：治理与文档就地更正——`AGENTS.md` D2/D3/D4/D6/D7/D8 与 §1/§5/§6（保留保真期历史结论，加现行裁判/门禁/台账说明）、`docs/spec/acceptance-paradigm.md` 顶部现行验收范式、`docs/design/modern-rewrite-charter.md` 等价口径更正、`docs/spec/mzm-concept-alignment.md` 顶部恢复 MZM 式房间模型说明、`docs/design/legacy-retirement-ledger.md` §17（D0.1/D0.2 与 Task 1 退役/改名清单）。验证：`cargo fmt --all -- --check` 通过、`cargo test --workspace --locked` 1098 passed/0 failed、`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（docs-links 1079 md/312 链接有效）；提交 `d0d05aaa`。独立 `verifier-task1-docs` 首轮 verdict=pass-with-changes（无 P0；P1：`modern-rewrite-charter.md` §1.3 不变量未加更正、`AGENTS.md` §5 仍写不存在的 `visual` 命令且 §1/§2/§7 旧前提残留；P2：backlog 与 modern-map 计划旧 crate 名/过期读数），P1/P2 已收口：charter §1.3 与 T1 加更正注；AGENTS Stage A/oracle/完备性段加更正、`visual` 行删除改 `l4`；backlog 顶部加 Task 2 方向更正；modern-map 计划改 `game-core::minimap`/`game-core`；core-shape 读数改 `46591`。复核通过后 Task 1 完成（本轮复核结果以 Task 2 收口 verifier 为准）。
> 落地记录（2026-12-30，Task 2）：新增 `docs/spec/room-content-format.md` 与 `crates/game-core/src/content/format.rs`（`content/mod.rs` 导出 `format::*`）：MZM 对齐的 `RoomDefinition`（8px tile 网格/tile/palette/passable、像素对象、默认 32×30 参数化）、`RoomInstance`/`CellSpecials`（逐格特项）、`AreaMapGrid`/`AreaMapCell`（32×32、raw 房号保留 + 越界 instance=None）、`AreaDefinition`、`RoomGraph` 显式 `DoorEdge/ElevatorEdge/OpenEdge`、`ContentPack`/`ConversionReport`/`ContentAssets` + `validate()` + 5 个单测（block 2×2 掩码/奇数边/网格 raw 保留/fixture validate 通过与断开引用拒绝）；纯值对象，不接运行时、不依赖 `game-data`。验证：`cargo fmt --all -- --check` 通过、`cargo test --workspace --locked` 1105 passed/0 failed（新增 5+2 个测试）、contract 通过（43/15/84/0）、`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（docs-links 1080 md/312 链接、core-shape report-only `modules=36 files=83 lines=47665 module_scc=0 max_file=player/mod.rs:2992/3000 max_module=enemies:10201/16000`、dependency crates=12 edges=27 violations=0）；独立 `verifier-task2-format` 首轮 pass-with-changes（无 P0；P1：`validate()` 未校验电梯/开放边 unresolved 且与 §4.4 矛盾、`DoorEdge` 键在 §3/§4.3 自相矛盾、缺字段覆盖矩阵；P2：类型表/方法/计数/管道虫 y/门 target_cell/fixture 语义/计划读数/派生表分界），P1/P2 已收口：`validate()` 补 special_doors 位置、DoorEdge 键唯一、ElevatorEdge 仅 `!ending && !legacy_quirk` 要求 unresolved、OpenEdge 要求 unresolved（+2 个测试），spec 补字段覆盖矩阵与仍为 NES 派生表分界、补类型行、删不存在方法、AreaHeader 6 字段、管道虫 y 公式、DoorEdge target_cell 说明、`instance_mut`；复核 P1/P2 收口提交（`fix(core): 收口 Task 2 房间内容格式复核 P1/P2`）；基线 1103→1105 由后续单独 commit 更新。`verifier-task1-docs` 结论已在 Task 2 收口 verifier 中复核通过。
> 落地记录（2026-12-30，Task 3）：`crates/game-core/src/room.rs` 新增 `room_template_objects(area, room)`（按房间流对象段出现顺序解码模板对象，保留 `raw_record_index`；kind 3/4/5 按原版长度跳过）。新增 `crates/pack-tool/src/lib.rs` 与 `src/convert.rs`（`pack-tool` 加 `game-core` 依赖与 lib target）：`convert_from_assets()` 生成 `ContentPack`（193 房间定义、5×32×32 网格、2278 个实例、越界房号统计 Br 0 / Norfair 1 / Kraid 50 / Tourian 210 / Ridley 16、11 条电梯边含 2 条 legacy_quirk + 1 条结局 + 8 条正常连接、门边/开放边、区域定义、转换报告、确定性 checksum、`validate()`）；辅助函数 `convert_specials_for_cell`/`resolve_cell_target`/`door_target`/`is_legacy_quirk_elevator`。5 个单元测试（特项全类型、unresolved 原因、门目标/换侧、legacy_quirk、端到端转换与 checksum 稳定/validate 通过）。`game-data` 保持独立；不接运行时；旧解码保留作 Task 4 参考。验证：`cargo fmt --all -- --check` 通过、`cargo test --workspace --locked` 1110 passed/0 failed、contract 通过（43/15/84/0）、`gates/cli.py check` PASS=22 FAIL=0 SKIP=1 TOLERATED=0（dependency crates=12 edges=28 violations=0；core-shape report-only `modules=36 files=83 lines=47752 module_scc=0 max_file=player/mod.rs:2992/3000 max_module=enemies:10201/16000`；rust-tests 1110 待 baseline 1105→1110 单独 commit）。
> 落地记录（2026-12-31，Task 4）：新增 `crates/pack-tool/src/equivalence.rs`（从旧解码路径独立重建 `ReferencePack` + `compare_pack_detailed` 全字段差分 + 独立 `expected_graph` + `reference_report` + `EquivalenceReport` JSON + `run_synthetic_fixture` 含 9 项负向扰动 + 2 个单测）；`pack-tool` 增 `equivalence --synthetic|--report`（`lib.rs`/`main.rs`/`Cargo.toml` 加 `serde_json`）；`gates/cli.py` 新增 G-CONTENT `content-equivalence` 门禁（synthetic 常跑；缺 ROM/pack 显式 SKIP 并给生成命令；有资产时跑 `pack-tool equivalence --report` 并与基线 `data/status/baselines/content_equivalence.json` 逐字段比对），GATES 22→23 项、`gates/README.md` 同步；基线入库。验证：`cargo fmt --all -- --check` 通过、`cargo test --workspace --locked` 1112 passed/0 failed、contract 通过（43/15/84/0）、`gates/cli.py check` PASS=23 FAIL=0 SKIP=1 TOLERATED=0（content-equivalence 0 差异：193 房 / 2278 实例 / 1386 门边 / 11 电梯边 / 9112 开放边 / 3604 unresolved / 2 legacy / 越界 1,50,210,16；checksum 082574b52b1c…）；提交 `fd910caa`（feat(tools) 比较器）、`bfe4d757`（gate(gates) 注册+基线）、`d27deda7`（chore(status) 1110→1112）；工作树干净。
> 落地记录（2026-12-31，Task 4 复核收口）：`verifier-task3-4` 首轮 pass-with-changes（无 P0；P1：参考侧 objects/特项 4/9 复用 Task 3 `room_template_objects` 与同构 items 映射、未按 spec §5.1 使用旧 `RoomState::load` 字段；P2：synthetic 缺 §5.8 部分扰动、spec §2 PowerUp/Tourian 坐标公式笔误、GATES 计数文字）。修正：`crates/pack-tool/src/equivalence.rs` 参考侧改为 `RoomState::load` 字段 + 本地独立 `parse_room` 对象段扫描（逐项与 `RoomState` 计数/值交叉校验），删除 `room_template_objects`/`crate::convert` 常量依赖（本地 AREA_COUNT/MAP_SIDE/AREA_NAMES）；synthetic 增 tile palette、删特项、电梯 raw_type、删实例、越界 raw 等扰动；修 `docs/spec/room-content-format.md` §2 坐标公式（PowerUp x/y 用 args[1]；Tourian 炮台 x/y 用 args[0]）。验证：fmt 通过、workspace 1112 passed/0 failed、equivalence --synthetic PASS、报告 0 差异 checksum 082574b52b1c… 不变、`gates/cli.py check` PASS=23 FAIL=0 SKIP=1 TOLERATED=0。
>
> 落地记录（2026-12-30，内容数据源/素材管线/房间内容所有权，最终版；吸收 `verifier-content-overlay` 四轮复核 rd1–rd4 全部 P1/P2）：[content-sources-and-overrides.md](../../design/content-sources-and-overrides.md)（用户 m47913/m47925/m47972；吸收 `verifier-content-overlay` 三轮复核与方向修订）：房间内容由项目**完全接管**（`data/content/` 唯一作者内容源、JSON 可读配置；seed 只在 `target/seed/` 生成、不入库，`--seed` 构建期可选文件级 fallback；`content-equivalence` 只验 seed 转换器）；素材管线覆盖 NES 旧素材（构建期从 ROM 提取缓存 `target/`、不提交）与新增素材（`data/content/assets/` 逐项 license/source/attribution 登记），全局 `assets: Vec<AssetRef>` + 固定 NES id 表（tileset 0/palettes 1..=5/sprites 6/project 1000+）；`pack-tool build --profile dev|release` 输出 dev bundle / 单文件 `content.pak`（`MDPK`+index+blobs+完整性 sha256）；schema v2（modern_objects、全局资产、FrameTable 数值表（选择条件留 render-nes）、`ConversionReport` 移出 ContentPack、resolver（raw_only/OutOfRange/NoInstance）、validate 新规则），多屏 v3；Task 4.5 含 data/content 门禁（单独 gate commit，拒 seed provenance/ROM/.pak、license 必填、生成物只 target/）；Task 4.5/Task 5 拆分与复核回应表。
> 依据（用户裁定）：m46941「给出完整实现方案，尤其要考虑现有NES房间数据格式如何更新成新格式，如何证明新旧数据格式逻辑等价，给出方案后使用子agent对抗复核」；m46965「我认可方案，我认为应该先把现代化地图记录下来作为待实现项；我们的中心转到去NES保真语义，只保留现代化语义」。
> 关联文档：[现代地图方案（待实现项）](2026-12-30-modern-map-16px.md)、[验收范式](../../spec/acceptance-paradigm.md)、[现代化重写宪章](../../design/modern-rewrite-charter.md)、[现代引擎能力缺口清单](../../design/modern-engine-capability-backlog.md)、[NES 房间数据格式](../../spec/room-data-format.md)、[MZM 概念对齐](../../spec/mzm-concept-alignment.md)、[MZM 小地图考证](../../findings/mzm-minimap-rendering.md)。

## 1. 决策与目标

**用户裁定（m46965）**：正式放弃 NES 保真兼容；中心转向「去 NES 保真语义，只保留现代化语义」；先把现代化地图记录下来作为待实现项（暂缓）。

**完成态目标**：

1. **运行时只有一种语义**：没有 NES 保真/现代双路径。`ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 等开关与补丁删除，现代动作（下蹲、斜向瞄准、空中下斜瞄准、下蹲同帧开火等）成为普通逻辑，无条件生效。
2. **内容格式现代化**：MZM 式房间模型（`RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`RoomGraph`/`ContentPack`）成为唯一规范内容格式与运行时模型；NES ROM 只作为**内容源**，经确定性转换器生成版本化内容包；运行时不再按 NES 房间流格式直接解释、不再有固定 32×30 屏的隐式语义（32×30 只是一类内容）。
3. **正确性判据替换**：内容转换字段级等价 + 现代行为规格/不变量 + 确定性功能测试/脚本 + 人看录像；不再以 NES oracle 帧/像素/事件对拍、默认 NES 路径零变化、`unported!` 覆盖为验收门。
4. **旧保真门禁/基线/桩/文档按清单退役或原地更正**（保留历史证据，不静默删历史结论）。

**非目标**：不搬运 MZM 代码/数据/美术（D5，仅参考格式与设计）；不做通用 NES 模拟器；不保留 NES 内存布局/硬件时序（8 sprites/scanline、闪烁、掉帧、NMI 相位）为约束；不实现现代化地图 UI（待实现项，见 Task 7）；不再新增保真测试/基线。

### 1.2 架构债清理（用户 m47143/m47164 裁定，Task 0）

用户裁定：去 NES 保真语义本质是一次重构；保真期为了隔离 NES 语义/保真投影付出的架构成本必须立刻偿还——不再假定存在一个独立的「NES 语义层」，不为它保留模块、crate 或代码实现成本。典型债务：
- `game-domain`（零依赖共享类型 crate，22 模块 4278 行）实际是「没有明确语义的共享词汇表」：装着 NES 音频写流、视口页语义、密码表、存档二进制、`RoomLayout` 几何、`ModernRules` 开关；被 game-core(252)/app(50)/contract(28)/render(8)/engine(3)/audio(1) 引用，其 `lib.rs` 自称「唯一真源/无机器概念」与内容矛盾。
- `game-engine`（1238 行，camera/map/mode/viewport）自述「game-core 不依赖本 crate」，其「规则无关引擎语义层」理由同样来自保真层。
- 同名 rs 文件跨 crate/模块拆散同一概念：`door`/`elevator`/`player`/`scroll`/`world`/`input`/`hud`/`room`/`save`/`mode`/`map`/`projectile`/`password` 等（domain/core/engine/app/render 各一份），概念无单一所有者、两套类型+转换胶水、改字段跨 5 crate 联动。

目标架构（概念所有权优先，不按保真层切分）：
- `game-core`：唯一游戏语义/状态/内容模型所有者（概念模块：`player/`、`enemies/`、`weapons/`+`projectile/`、`door/`、`elevator/`、`room/`、`world/`+`map/`、`items/`、`progress/`+`ability/`、`flow/`+`mode/`、`hud/`、`sound/`、`save/`、`camera/`+`scroll/`+`viewport/`、`input/` 等）；规则无关机制（camera/map/mode/viewport/滚动）与规则一起归 core；无 I/O。
- `game-data` + `pack-tool`：离线 ROM 解码 → ContentPack 转换/校验/资产打包（可依赖 `game-core` 的内容类型接收输出）；NES 旧解码只在此与工具/测试。
- `game-render`（呈现契约，只读依赖 `game-core` 类型）+ `game-render-nes`（后端）；`game-audio-apu`（音频后端）依赖 `game-core` 音频事件类型。
- `game-app`（会话/输入/UI/脚本）、`game-pc`/`game-shell`（平台与入口）、`game-contract`（测试契约）。
- 合法拆分（保留但必须单一概念所有权内声明）：契约/后端（render 契约 vs render-nes；音频契约 vs audio-apu）、定义/实例（如 `RoomDefinition` vs `RoomInstance`，同一概念模块/所有权内）、格式/IO（存档编解码 vs 槽位文件 I/O）。
- 禁止：按层拆分的同名概念文件/第二套状态与不变量；新增 `domain`/`engine` 式共享层。所有权表见 `docs/design/concept-ownership.md`（Task 0 产出）。

### 1.1 去 NES 语义的作用域（封闭清单）

| 类别 | 明确清单 |
|---|---|
| **保留为现代基线**（NES 派生，但不再称「保真」、不再由 NES oracle 验收） | 基础玩法数值与规则：移动/重力/跳跃物理、武器伤害与计时、敌人 AI/生成参数、Boss/结局流程、密码系统、道具经济、房间/地图内容、现有渲染/音频后端（另切片替换）。这些规则以 `docs/spec/` 的现代规格为准，测试作为现代回归基线；`docs/spec/` 各 `R-*` 规则与 `crates/game-core/src/{player,enemies,weapons,ending,password}.rs` 保留并标注「现代基线」。 |
| **本次丢弃**（不再作为约束或验收） | NES 硬件/时序行为（8 sprite/scanline、闪烁、掉帧、lag、NMI 相位、240px 固定滚动触发阈值）；NES 房间流运行时格式与 WorldMap 共享坐标运行时依赖；`ModernRules` 双路径与补丁开关；NES oracle 验收门（`tools/contract/run.py` 84 场景、L4 像素矩阵）；`unported!` 保真完备性；bug 台账 TOLERATED 机制；「默认 NES 路径像素不变」；ROM 作为验收 oracle（仍作为内容源与取证锚点）。 |
| **新增/升级为默认语义** | Phase 1 现代玩家动作（下蹲、斜向瞄准、空中下斜瞄准、下蹲同帧开火等）无条件生效；后续现代功能按各自规格实施。 |

## 2. 去 NES 保真语义清单（保留 / 去除 / 降级）

| 范畴 | 现状（证据位置） | 处置 |
|---|---|---|
| 运行时现代开关 | `crates/game-domain/src/modern.rs` `ModernRules`；`crates/game-core/src/player/mod.rs`（21 处 `modern_rules` + 4 处 `ModernRules`）、`sim/mod.rs`（8）、`sim/password.rs`（1）、`player/tests/*`、`sim/tests/part1.rs`、`crates/game-app/src/{lib.rs,session/mod.rs,session/tests.rs}`、`crates/game-domain/src/{lib.rs,modern.rs}`、`crates/game-pc/src/main.rs`（`--modern-actions`） | **删除开关**：现代语义成为唯一逻辑；`player/modern.rs` 内容并入正常模块 |
| NES 硬件拟合 | 8 sprite/scanline、闪烁、掉帧、lag、NMI 时序、240px 固定滚屏触发（`crates/game-core/src/scroll.rs:16,18` `SCROLL_LEFT_TRIGGER=113`/`SCROLL_RIGHT_TRIGGER=143`、`crates/game-core/src/player/mod.rs:49,51` `SCROLL_DOWN_EDGE=132`/`SCROLL_UP_EDGE=102`） | 删除/不作为约束；保留 60Hz 确定性逻辑 tick（属于逻辑）；替换的现代滚动/相机语义在 Task 2 spec 中定义 |
| NES 房间数据形状 | `crates/game-domain/src/room.rs:19` `RoomLayout{columns, rows, cells}`（参数化，NES 内容为 32×30）；`crates/game-core/src/content.rs:299 load_room_layout`；`crates/game-core/src/room.rs:200 RoomState::load` 解析 NES 流；`crates/game-core/src/map.rs:18 world_room_number`；`crates/game-core/src/player/mod.rs` 固定 32×30 滚屏边界 | 运行时改用新房间模型（§3–§4）；NES 流解码只保留在转换器/对照测试 |
| 门语义 | `crates/game-core/src/room.rs:21` `RoomDoor{side,kind}`、`:586 decode_door_info`；门位固定 `x=$10/$F0, y=$68`；目标由 WorldMap 邻格+滚屏决定 | 新模型显式 `DoorEdge`（源房/像素位置/锁型/目标房/到达位置）；转换器按 §4.3 算法解析 |
| 电梯语义 | `items.asm` 11 条 `it_Elevator`；`crates/game-core/src/elevator.rs` 十态机；终点由 `$8F`/bit7/低半字节决定 | 新模型显式 `ElevatorEdge`（源/目标区+格、方向、行程 2 屏）；转换器全量保留（含 2 条 `legacy_quirk`） |
| NES oracle 验收 | `tools/contract/run.py` 43 字段/15 事件/84 场景；`gates/cli.py` `l4`；默认 256×224 像素不变；`--modern-actions` 双路径测试 | 退役/移出验收门（脚本与基线保留为历史证据）；新功能测试+人看录像 |
| 完备性/保真桩 | `gates/cli.py` `completeness-ratchet`/`coverage-ratchet`；`unported!`：仅 `crates/game-render-nes/src/lib.rs:48` 为真实宏调用，`crates/game-data/src/extract.rs:393`、`crates/game-data/src/area/mod.rs:10` 是注释 | 退役 NES 完备性计数门禁，替换为内容覆盖矩阵 + 现代场景覆盖台账；清理运行时真实 `unported!` |
| Bug 台账 | `docs/bug-ledger.md` D4「Stage A 只登记不修」；TOLERATED 基线 | 保真保留义务终止；台账保留为历史与行为决策参考；验收无 bug 路线继续 |
| ROM | `rom/Metroid (USA).nes` sha256 `e6e6b701…`；`rom-integrity` 门 | **保留**：ROM 仍为唯一初始内容源与取证锚点，绝不修改 |
| 反汇编/规格/findings | `reference/`、`docs/spec/`、`docs/findings/`、`docs/knowledge/` | 保留为历史取证资料（标注保真期用途/在新模型 spec 中引用）；新运行时不再依赖地址语义 |
| 存档 | `SaveSnapshotV3`（`crates/game-domain/src/save.rs:296`）、`Minimap` 32×32、v1/v2 迁移 | 新 `SaveSnapshotV4` 语义 schema（§4.9），v1–v3 读取迁移，删 NES viewport 页字段 |
| 渲染/音频 | `game-render-nes`/`game-audio-apu` 的 NES 后端 | 本次只保证可运行；须经 §3.4 适配层消费新模型；现代渲染/音频替换另切片 |
| 其余 NES 派生数据表 | 区域级敌人定义表（移动选择/伤害/动画参数）、密码表、标题/音频表、Samus 图形表（`game-data`/pack） | 暂保留为 `game-data` 只读 NES 派生数据（不进入 ContentPack 的房间内容，也不称为保真）；在 `docs/spec/room-content-format.md` 列出「已迁入 ContentPack」与「仍为 NES 派生表」分界，后续可独立迁移 |

### 2.1 门禁处置表（对应 `gates/cli.py` GATES 实际清单；Task 6 后 22 项 + report-only）

> 事实更正：`core-shape` 不在 `GATES`/`check` 中，是 report-only（`gates/cli.py:1866,2022`）；`visual` 门早已从 GATES 移除（仅历史注释/帮助字符串），没有可退役的 `visual` 门。

| 门禁 | 处置 |
|---|---|
| `rom-integrity`、`seed-integrity` | 保留（ROM/冻结投影完整性，取证锚点；不再作验收裁判） |
| `assets-manifest` | 适配：改为 ContentPack/资产生成清单校验 |
| `naming-ledger`、`knowledge-format`、`docs-links`、`staged-surface`、`tree-coherence`、`doc-sync`、`shared-inode-locks`、`arch-contract`、`data-boundary`、`tools-boundary`、`no-env-hooks` | 保留（通用质量/边界门禁；逐个核对是否仍引用保真概念） |
| `rust-tests`、`rust-fmt` | 保留（基线随测试重建更新） |
| `dependency-direction`、`architecture-boundary` | 保留并适配新 crate/类型落点（strict 目录、允许依赖图） |
| `asset-pack` | 保留直到 ContentPack 取代 pack 流程；Task 3/6 改为 ContentPack 构建/校验 |
| `l4` | 退役出默认 `check`（单独 commit、基线归档历史）；替换为现代功能脚本+人看录像 |
| `completeness-ratchet` | 退役（原 NES 完备性分母）；替换为内容字段/房间/对象覆盖矩阵报告 |
| `coverage-ratchet` | 适配并更名/改口径为「现代场景覆盖台账」 |
| `bankvars` | 退役出默认 `check`（NES 按区变量账本改为历史文档核对或归档） |
| report-only：`core-shape`、`layer-ledger` | 保留（`core-shape` 不在 `check` 计数中） |
| report-only：`l4-reference-provenance` | 随 `l4` 退役归档（历史证据） |
| `visual`（不存在） | 无需处置（早已退役） |

## 3. 目标内容/房间模型（MZM 对齐，不复制代码）

概念参考 [MZM 概念对齐 §3.1](../../spec/mzm-concept-alignment.md) 与历史实现 `git show 95ddb925:crates/game-domain/src/room_graph.rs`、`git show f2efaa66:crates/game-engine/src/room.rs`（被 `9121ee0b` 删除的薄包装不够完整，需按本节重建）。

### 3.1 坐标与粒度（可逆性保证）

- **规范（canonical）单位**：
  - 房间瓦片/碰撞：**每个 8×8 tile** 一条记录（`tile_id: u16`、`palette: u8`、`passable: bool`、可选 `collision_type: Option<u8>`、`behavior_type: Option<u8>`）。NES 房间为 `32×30` tile（`width_tiles`/`height_tiles` 参数化，支持多屏）；`passable` 逐 tile 保留旧值（旧 `tile_passable(tile)=tile>=160` 只用于转换器派生，不再作为运行时魔法数）。
  - 16×16 block 视图（`blocks = tiles/2`）是**派生层**：每 block 携带 `2×2` tile 的 `passable` 子掩码（`submask: u8`）；block 级 `collision_type`/`behavior_type` 仅当 2×2 一致时派生，否则保留 per-tile 值。`behavior_type` 在 NES 迁移中恒为 `None`（旧数据无此字段，属 authored/派生）。MZM 式多屏房间用 `width_tiles`/`height_tiles` 与 block 网格表达，但以 tile 层为真源。
  - **对象位置一律以像素坐标 `(x: i32, y: i32)` 为规范**：敌人 `y=(third&0xF0)|8, x=(third<<4)|12`、管道虫 `y=(third&0xF0)|8, x=third<<4`、门 `x=$10/$F0, y=$68`（104）、PowerUp `y=(pos&0xF0)|8, x=((pos<<4)&0xF0)|8`、Tourian 炮台 `x=((byte<<4)&0xFF)|7` 等全部原值保留；`block_position`/`tile_position` 只是 `(x/16,y/16)`、`(x/8,y/8)` 派生视图（不另存、不做有损取整比较）。因此 `$68=104`、`0x0C=12` 等非 8/16 对齐位置可逐位还原。
  - 电梯坐标用**地图查看格（area, map_x, map_y）**为规范，并另存 `RoomRef{area, room_index}`（由房号经房表解析）。
- **内容包存储约束**：`ContentPack` 保存上述结构化字段与资产引用，**不得保存 NES 房间原始流字节**或「运行时再按 NES 格式解释」的字段。

### 3.2 类型

- **`RoomDefinition`**（唯一房间模板，`RoomId{area, index}`）：
  - 几何：`width_tiles`/`height_tiles`；`tiles: Vec<TileCell>`（canonical 8px tile 层，含 tile id/palette/passable、可选 collision/behavior）；派生 `blocks`（16px，submask）；
  - 图层/资产：tileset 引用（图形+调色板）、背景层属性（滚动相关字段为 MZM 式 authored/派生，NES 迁移默认单屏无滚动区，见 §4.2）、默认精灵层/精灵集事件；调色板 `base_palette`；
  - 元数据（NES 无字段者标 `derived`/`authored`）：地图原点/占用屏幕格、`RoomType`（Normal/Start/Elevator/Boss/Save/Map）、音乐/环境 effect、区域名引用；
  - 对象/生成：`EntitySpawn`（敌人/管道虫/雕像/炮台，像素坐标+槽位/类型/attr）、`ItemSpawn`/`SpecialSpawn`（PowerUp/特项/电梯/调色板切换/Tourian 项），位置用像素坐标，顺序保留。
- **`RoomInstance`**：`AreaMapGrid` 上的屏幕格 → `RoomDefinition` 引用；同一定义可多格复用（NES 同房号多格保留）；记录 `cell(x,y)` 与 `raw_room_number`（§4.6）。
- **`AreaMapGrid`/`AreaDefinition`**：每区独立地图网格（`width=32,height=32` 参数化），`cell → AreaMapCell{raw_room_number: u8, instance: Option<RoomRef>}`；`AreaDefinition` 含区域名、起始格/起始房、`AreaHeader` 派生字段（music/effect/item_rooms 等）。5 区不再共享一张 WorldMap 坐标表（NES 共享表仅是转换输入）。
- **`RoomGraph`**（显式边，规则无关查询，归 `game-core` 的 content/map 概念模块）：
  - `DoorEdge{source: RoomRef, side, pixel_position(x,y), lock_kind, target: Option<RoomRef>, target_side, arrival_pixel, raw_record_index}`；目标解析算法见 §4.3；解析失败进 unresolved 列表（不静默丢）；
  - `ElevatorEdge{source: RoomRef, source_cell, target_area, target_cell, target: Option<RoomRef>, upward, ending, travel_screens=2, legacy_quirk: bool}`；`$8F` → `Ending` 边；算法见 §4.4；
  - `OpenEdge`（无门开放过渡：相邻格的开放边界/滚屏过渡，由 §4.2 规则从 `AreaMapGrid` + 房间边界派生）；
  - 事件门 `EventGate` 后续扩展；
  - 约束：`RoomGraph` 内所有边引用的 `RoomRef`/`AreaId` 必须存在；无法解析的记录保留在 `RoomDefinition` 原始记录 + `ConversionReport.unresolved` 中并计数。
- **`ContentPack`**：版本化 schema（`content_schema_version`），包含 `areas`、`rooms`、`graph`、资产、生成表、`conversion_report`、`checksum/derived_hash`。
- **分层/所有权落点（Task 0 后；以 `dependency-direction` 门为准）**：
  - `game-core`：唯一游戏语义/状态/内容模型所有者；`RoomDefinition`/`RoomInstance`/`AreaMapGrid`/`RoomGraph`/`ContentPack` 类型、`camera`/`scroll`/`viewport`/`mode`、`player`/`enemies`/`weapons`/`items`/`doors`/`elevators`/`sound` 事件/`save` schema 一律在 core 的概念模块内；无 I/O；
  - `game-data` + `pack-tool`：NES 旧解码只在此与工具/测试；离线转换 ROM→ContentPack、资产打包与校验；
  - `game-render`：呈现契约，只读依赖 `game-core` 类型；`game-render-nes` 依赖 `game-render`；
  - `game-audio-apu`：音频后端，依赖 `game-core` 音频事件类型（或音频契约）；
  - `game-app`/`game-pc`/`game-shell`：会话/输入/UI/入口；
  - `game-contract`：测试契约。
- 内容包存储：构建产物由 `pack-tool build --profile dev|release` 生成到 `target/content/`（dev bundle / release `content.pak`，可再生、不入库）；NES 种子 `pack-tool import-nes --out target/seed/` 只在 `target/` 生成、不入库；schema 版本化 + canonical 校验和；CI/本地可从 ROM+内容源重建并比对派生哈希；运行时只加载 ContentPack（经 `--content` 指定），不直接读 ROM bank 字节。

### 3.4 渲染适配（`game-render-nes`）

- `RoomDefinition` 的 canonical 8px tile 层 → 渲染页/名表投影：`width_tiles×height_tiles` 的房间按屏切页（NES 32×30 单屏 → 一页），`RoomInstance` 切换边界由 `AreaMapGrid` 单元格决定；渲染器不再解析 NES 房间流，不依赖 `load_room_layout`。
- 过渡期不变量（Task 5 测试）：对同一 NES 房间内容，新模型经渲染适配产出的页/名表像素与旧路径（`game-render-nes` 原 32×30 tile 布局渲染）逐 tile 一致；多屏房间后续扩展时该不变量以单屏子集/新测试定义。
- 现有后端保留；现代渲染/音频替换另切片（§7.5）。

## 4. NES 数据 → 新格式迁移（逐字段映射）

**输入源（旧解码基准，现存代码）**：`crates/game-data/src/lib.rs:36 parse_room`、`crates/game-data/src/assets.rs:153 world_map`、`:208 room_ptrs`、`:258 room_streams`、`:1470 area_header`；`crates/game-core/src/content.rs:299 load_room_layout`；`crates/game-core/src/room.rs:200 RoomState::load`、`:586 decode_door_info`、`:606 decode_elevator_info`；`crates/game-core/src/elevator.rs:119 decode_destination`；`crates/game-core/src/map.rs:18 world_room_number`；`refs/m1disasm/SRC/*/items.asm` `SpecItmsTbl`（已考证 11 条 `it_Elevator`）。

| # | 旧数据（NES 解码） | 新格式 | 转换/校验要点 |
|---|---|---|---|
| 1 | `RoomLayout{columns:32, rows:30, cells[RoomCell{tile:TileRef{tile:u16,palette:u8}, passable:bool}], palette}` | `RoomDefinition`：`width_tiles/height_tiles` + canonical `tiles`（tile/palette/passable）+ 派生 blocks（16px、2×2 submask）+ `base_palette` | tile 索引/调色板/逐 8px `passable` 原样保留；block 视图是派生层（2×2 子掩码）；投影回旧视图在 canonical 字段上全等（不承诺派生字段逐值可逆） |
| 2 | 结构记录/元 tile/属性（`parse_room`、`overlay_structure` 结果） | BG tile 层 + attribute/palette 层 | 逐 tile 比对；metatile→tile 展开与属性继承在转换器内完成，运行时不再读 metatile |
| 3 | `RoomDoor{side: Left/Right, kind: Red/Blue/Missile/BlueWithMusicSwap}`（无位置，固定 `x=$10/$F0, y=$68`）、`decode_door_info` | `DoorEdge{source, side, pixel_position(x=$10/$F0, y=$68), lock_kind, target: Option<RoomRef>, target_side, arrival_pixel, raw_record_index}` | 位置保留像素值；target 按 §4.3 算法解析；无法解析的记录保留原始记录+unresolved 原因并计数（不静默丢） |
| 4 | `RoomElevator{destination, upward}` + `elevator_types`；`items.asm` 11 条 `it_Elevator`：Brinstar (3,2)$03、(22,11)$01、(7,18)$02；Norfair (22,11)$81、(22,13)$81、(25,22)$04；Kraid (7,18)$81、(7,20)$82；Tourian (1,3)$8F、(3,4)$83；Ridley (25,24)$84 | `ElevatorEdge{source, source_cell, target_area, target_cell, target: Option<RoomRef>, upward, ending, travel_screens=2, legacy_quirk}` + 原始 `SpecialSpawn::Elevator` 记录 | 全 11 条全量保留；`$8F`→Ending；bit7 上行/低半字节下行；目标格=(map_x, map_y∓2) 见 §4.4；Norfair(22,11)/Kraid(7,18) 两条 `from Brinstar` 标 `legacy_quirk=true`（不进入正常 `RoomGraph` 边，原始记录保留，行为基线见 §4.4） |
| 5 | 对象段：`RoomEnemyRecord`、`RoomPipeBugHoleRecord`、`RoomStatueRecord`、`RoomPowerUpRecord`、`RoomSpecialSpawn`、`RoomTourianItem`、`palette_change` | `EntitySpawn`/`ItemSpawn`/`SpecialSpawn`/`PaletteChange`（位置=像素坐标 `(x,y)` + 槽位/参数；顺序保留） | 按旧记录顺序与字段全量映射；槽位/类型/attr 保留；特项表（Y 节点+X 链）每条→物品/电梯/门锁/调色板切换/敌人池触发，数量与字段校验；像素坐标原值保留 |
| 6 | `WorldMap` 32×32（`WorldMap` 1KB，`$7000`，值=房号，`$FF` 空；非空 511 格，值 0..46） | 每区独立 `AreaMapGrid`：`cell(x,y) → AreaMapCell{raw_room_number: u8, instance: Option<RoomRef>}`；`AreaHeader`→`AreaDefinition` | 房号按当前区 `RoomPtrs` 解释；`$FF` ⇒ instance None、raw 保留 0xFF；**区房表越界**（Br 0/Norfair 1/Kraid 50/Tourian 210/Ridley 16 = 277 格）⇒ instance None、raw 保留并在 report 按区计数；非 `$FF` 但无实例的格子不算空、不得静默丢弃；每区 1024 格逐格比对 |
| 7 | `RoomPtrs` 房表（47/46/37/21/42=193 项）、空房/全实心房（area0 r8）、重复房号格 | 全部 `RoomDefinition` + 每区网格实例 | 193 项全量转换（含无效/未用项）；异常写入报告不静默 drop |
| 8 | 调色板/metatile/CHR/瓦片图形（`game-data` 解析、pack 资产） | `ContentPack` 资产（tileset/palette/CHR 引用） | **tile id 保持原 u16 值**（`tile_map` 在 NES 迁移中为恒等）；如未来重编号须显式提供 `tile_map` 并记录；逐字节/逐像素一致校验；palette 值域检查 |
| 9 | 滚动/房间元数据（旧无字段；`docs/spec/room-data-format.md` A 级负面结论）：`SCROLL_*` 触发常量、`AreaMapGrid` 邻格、`AreaHeader`、特项/`item_rooms` | `RoomDefinition.width_tiles/height_tiles`（NES 默认 32×30）；`RoomGraph.OpenEdge`（邻格开放过渡）与滚动/相机区（现代语义 spec 定义）；`RoomType`/music/effect（`derived`/`authored`） | 不虚构 NES 旧值：`width/height` 默认 32×30；`OpenEdge` 由 `AreaMapGrid` 邻格 + 房间边界/旧 `scroll.rs` 规则派生并逐格对照；旧 `SCROLL_*` 常量仅保留在旧路径 reference，不进入新运行时；`room_type`/music/effect 来源表写入字段覆盖矩阵；现代滚动/相机规则在 `docs/spec/room-content-format.md` + 现代语义 spec 定义并有功能脚本 |
| 10 | 存档 `SaveSnapshotV3`（`crates/game-domain/src/save.rs:296`）含 NES viewport 页语义 | `SaveSnapshotV4` 语义 schema（§4.9） | 默认决策：v4 保留语义字段（玩家/进度/能力/道具/事件/minimap 32×32 位图/当前区域-房间-格-出生点），删除 NES viewport 页/scroll 页字段；v1–v3 读取迁移（映射当前房间到 `RoomRef`；不可映射则显式报错并记录）；迁移单测+基线 |

### 4.2 滚动/房间元数据派生规则（补 P1-2）

- NES 房间格式无 width/height/scroll 字段（`docs/spec/room-data-format.md`）；新模型 `width_tiles=32,height_tiles=30` 为 NES 内容默认值，多屏房间由 `width_tiles/height_tiles` 与 block 网格表达（现代 authored 内容）。
- `OpenEdge` 派生：对每个可达/已定义 `RoomInstance` cell，按四方向检查 `AreaMapGrid` 邻格是否存在 `RoomRef`（同一区）且边界可通/可滚屏（旧 reference 规则：`scroll.rs` 邻格 + `scroll_blocks`）；该派生结果在 Task 4 与旧 reference 的邻格检查逐一对照并计数；运行时按新现代滚动/相机规格（`docs/spec/room-content-format.md` + 现代语义 spec）实现，不再使用 113/143/102/132 魔法数（旧常量仅留在转换对照中）。
- `RoomType`/music/effect 来源：`AreaHeader.item_rooms`/起始格、`SpecItmsTbl` 特项（电梯/门/雕像等）、`AreaHeader` 音乐标志；NES 无字段的标 `derived`（来源函数注明）或 `authored`（默认 None）；不得把推导失败当旧字段值参与等价断言。

### 4.3 门目标解析算法（补 P1-3）

- 源房位于 `(area, map_x, map_y)`、`RoomRef` 已知：
  - `side=Left`：目标格 `(map_x-1, map_y)`，同区；`side=Right`：目标格 `(map_x+1, map_y)`，同区。
  - 目标格查 `AreaMapGrid`：若 `instance=Some(target)` 则成边；`target_side = Right`（Left 门）或 `Left`（Right 门）；`arrival_pixel = ($F0, $68)`（源 Left 门到达目标右侧）或 `($10, $68)`（源 Right 门到达目标左侧）。
  - 目标格为空/越界/无实例：`DoorEdge.target=None` + `unresolved_reason=Empty/OutOfBounds/OutOfRangeRoom`，保留 `raw_record_index` 并在 report 计数。
- 旧门对象没有行/位置字段，门位像素 = `(x=$10 左 / $F0 右, y=$68)` 直接写入 canonical `pixel_position`。

### 4.4 电梯目标解析算法（补 P1-3）

- `decode_destination`：`$8F`→`Ending`；bit7=1 上行 → 默认 `Area0`（Brinstar），`$84`→`Area1`（Norfair）；bit7=0 下行 → 低半字节区号。
- 目标格：上行 `(map_x, map_y-2)`；下行 `(map_x, map_y+2)`（每趟 2 屏=480px=2 行）；目标 `RoomRef` = 目标区 `AreaMapGrid` 目标格的 `instance`；若 None → `target=None` + unresolved 原因，report 计数。
- 4 对正常电梯：B(22,11)↓↔N(22,13)↑、B(7,18)↓↔K(7,20)↑、B(3,2)↓↔T(3,4)↑、N(25,22)↓↔R(25,24)↑；Tourian(1,3) `$8F`→Ending 单向。
- 两条 `legacy_quirk`：Norfair(22,11) `$81`（房间 0x0B 电梯埋在地板内，玩家不可站立触发）、Kraid(7,18) `$81`（滚屏上方 `(7,17)=FF` 回滚，原地换区到 Brinstar(7,18)）。处置：原始 `SpecialSpawn::Elevator` 记录保留（供内容等价与历史），`legacy_quirk=true` 不进入正常 `RoomGraph` 双向边；现代语义默认不纳入可乘电梯（Task 2 spec 显式记录行为）。

### 4.9 存档 schema 默认决策（补 P1-8）

- 新 `SaveSnapshotV4`：schema 版本 4，字段按现代语义组织：玩家状态（位置/生命/弹药/姿态）、能力/道具/energy_tanks/missile_tanks、进度/事件标志、minimap（8 区 × 32×32 visited 位图）、当前 `AreaId`/`RoomRef`/cell；**不保存** NES viewport 页/scroll 页语义，也不单独存出生点（玩家位置即 `player.position`，区域出生点由内容包 AreaDefinition 决定）；现代暂停/相机偏移按 spec 存储。
- 迁移：v1/v2/v3 读取器保留于 `game-core` 存档迁移模块/测试（Task 0 后 `game-domain` 已解散）；v1/v2/v3→v4：视口页/scroll 丢弃，当前房间映射 `RoomRef`（不可映射或旧 `legacy_explored` 房间已删除→显式 `UnknownRoom`/`RoomCellMismatch`，不静默丢探索），其余语义字段原样；迁移测试覆盖 5 区/电梯/存档点（用例清单从 `data/status/baselines/save_migration_cases.json` 读取）。
- 基线：`data/status/baselines/` 增存档迁移用例清单；不因旧 NES 存档字段而保留运行时 NES 语义。
- Task 5 验收包含 v1–v3→v4 往返/迁移测试；若用户后改策略（只保留 v4 新档）按开放决策记录。

**转换器流程**：`ROM → 旧解码 D_nes（reference） → normalize（坐标系/顺序/已知规则） → 新模型 ContentPack → 序列化（schema 版本 + 确定性 hash） → 运行时加载`；两次构建 hash 一致；转换器与旧解码器不进入 `game-core` 运行时。

## 5. 新旧格式逻辑等价证明

### 5.1 字段级等价（exhaustive，必需 gate）

实现 `content-equivalence` 差分检查：对 NES 旧解码输出 `D_nes` 与「ContentPack → 新模型 → 投影回旧视图」的 `D_new` 逐项比较；任何不一致即失败（无静默 skip/无白名单；单位/顺序归一化函数写入 spec 并有测试）。

**防循环/防空洞约束（补 P1-4）**：
- (a) `ContentPack` 不得包含 NES 房间原始流字节（也不得包含可回退到旧解码器/读 ROM 的原始数据）；
- (b) 投影函数与等价检查只读新模型字段，不调用 `game-data` 旧解码器、不读 ROM；
- (c) 负向测试：等价检查在 `ContentPack` 中逐字段扰动（tile id/palette/passable/对象坐标/门位/电梯目标/WorldMap instance/资产 tile 等）后，投影必须相应变化；若某 canonical 字段未被投影覆盖则测试失败；
- (d) `D_nes` 基准由现存旧路径（`load_room_layout`/`RoomState::load`/旧 `WorldMap`/`parse_room`/items 表）独立生成，不能复用转换器内部中间结构。

**覆盖域（含派生边/越界格）**：
- 5 区 × 全部 193 个房间定义（`RoomPtrs` 全部项）：每房 32×30 tile 全格 `tile/palette/passable`（canonical）、结构与调色板；
- 全部对象记录按出现顺序（enemies/doors/elevators/statues/pipe-bug-holes/special items/tourian/palette_change），**像素坐标逐值**；
- 11 条电梯特殊项（含 2 条 `legacy_quirk` 标记）与派生的 `ElevatorEdge` 目标解析结果（4 对+ending，目标 `RoomRef` 可加载性，legacy 不入正常边）；
- 全部门对象派生的 `DoorEdge` 目标解析结果（resolved/unresolved 逐条计数与清单；目标房可加载性）；
- `OpenEdge` 派生结果 vs 旧 `scroll.rs` 邻格检查（逐格计数，差异明确）；
- `WorldMap` 32×32 × 5 个区 = 每区 1024 格逐格比对：`raw_room_number`、`instance`、`$FF`/越界分类；**越界统计基线：Br 0、Norfair 1、Kraid 50、Tourian 210、Ridley 16（共 277 格）**；
- 5 个 `AreaHeader`、全部物品/特殊项表；
- 资产（调色板/metatile/CHR）逐字节或按 tile map 逐像素（`tile_map` 迁移期恒等）。

**canonical vs 派生字段（补 P0-1）**：
- 可逆（canonical）字段：tile id/palette/逐 8px `passable`、调色板、对象像素坐标与记录顺序、门位/锁型、电梯记录/坐标、WorldMap raw 值、房表、资产、`AreaHeader`。要求 old→new 后再投影回旧视图**全等**；round-trip 只对这些字段断言。
- 派生字段：16px block 视图（submask 由 2×2 tile 导出）、`RoomType`/music/effect、`OpenEdge`、`DoorEdge/ElevatorEdge` 目标（由 §4.3/§4.4 算法确定性导出）、`ContentPack` 校验和。不承诺逐值可逆；用「派生函数有测试 + 与旧 reference 对照」证明，不写 round-trip 断言。
- 新增/authored 字段（clipdata behavior、现代滚动区等）：NES 迁移默认 `None`/默认单屏，来源标 `authored`/`derived`；字段覆盖矩阵逐项标注，不得与旧字段混淆。
- 不变量（Task 4 测试）：对 canonical 字段，`project(convert(old)) == old`；`convert(project(new)) == new`（canonical 子集）；越界 WorldMap 格 raw 值保留且 instance None；unresolved 边清单与计数稳定。

**确定性**：同一 ROM+工具两次转换输出 hash 一致；不依赖文件顺序/哈希表迭代序。

**字段覆盖矩阵**：每个旧字段有明确目标；每个新字段注明来源（old/derived/authored）；覆盖率 100%，矩阵写入 spec 并由测试核对（防漏字段）。

**性质/边界测试**：合成 fixture 覆盖空对象段/`$FD` 缺失或存在、`$FE` 占位、全实心房、无门/多门、WorldMap 空/重复房号/越界房号、电梯上下行/`$8F` 结局、特项空表、边界 tile/palette、异常门（无目标）等，要求不 panic、不丢数据。

**失败输出与运行环境（补 P1-4）**：
- 报告 `(area, room, field, index, old, new)` 定位；完整报告与基线写入 `data/status/baselines/content_equivalence.json`（入库；计数、0 diff、派生 hash、覆盖矩阵版本），`target/content-equivalence-report.{json,md}` 仅为可再生临时输出。
- 缺 ROM/pack 环境：采用与 `asset-pack` 一致的显式 SKIP 策略（打印生成命令，**绝不静默通过**）；synthetic fixture 子测试始终运行；带 ROM/pack 环境必须真正运行完整比对（CI/本地门禁若无 ROM 则显式 SKIP 并在门禁状态/汇总中打印）。
- 门禁进 `gates/cli.py`（单独 commit 并写基线影响）。

### 5.2 行为级差分（过渡期安全网，非最终验收 gate；补 P1-5）

- **定义**：只比较「内容加载路径切换」：同一现代运行时（`game-core` 现代语义、同一输入脚本、同一 60Hz tick、固定 RNG 种子），旧 content loader（NES 房间流解码 + 旧 `WorldMap` 预载）与新 ContentPack loader 的语义状态快照；不比较 NES 旧 `ModernRules` 双路径（Task 5 已删除）。
- **脚本清单（预先列出）**：`data/scenarios/` 下逐条列出并版本化：开局→移动/跳跃/射击→下蹲/蹲射→斜向瞄准/斜射（含空中下斜）→门（各锁型）→滚屏切换（四方向/角）→电梯（4 对+结局）→敌人/道具拾取→Boss/结局→存读档（v3 迁移/v4 读写）。每条脚本给出输入序列/长度/断言点。
- **快照 schema（固定字段）**：`area, room_ref, map_cell, player{pos_x,pos_y,vel_x,vel_y,pose,health,ammo,crouching,aim}`, `entities（按稳定 ID 排序：类型/位置/状态）`, `progress{flags,items,abilities}`, `minimap(per-area 32x32)`, `events（按 tick 记录）`；字段集合写入 spec，比较时按 schema 归一化。
- **允许差异登记**：任何有意差异必须在运行前登记到 `docs/spec/de-nes-diff-allowlist.md`（字段/场景/原因/生效版本），并从 zero-diff 断言中扣除；**不允许运行后临时加白名单**。若不允许差异：`in-scope zero diff`；覆盖缺口（未覆盖玩法）单独列出，不得藏在「零 diff 通过」中。
- **退出**：zero diff（扣除登记允许项）后删除旧 content loader 与过渡开关；随后验收只依赖 §5.3。行为差分工具保留为测试/历史或删除（Task 6 决定）。
- 明确：不再要求「旧 NES 运行时（含 8 sprites/掉帧/NMI）等价」；§1.1 的丢弃清单不进入比较。

### 5.3 最终验收（去保真后）

不再做 NES oracle trace/pixel 对拍；改为：内容等价 gate + 现代语义规格/不变量测试 + 确定性功能脚本 + 人看录像（`docs/spec/acceptance-paradigm.md` 更新）。场景覆盖清单与缺口单独声明。

## 6. 实施切片（小步、可独立复核；每个 Task 末尾独立 verifier pass）

- **Task 0 架构债清理（去保真重构第一步；用户 m47143/m47164 裁定）**：不改变游戏行为，只把保真期按「层」拆散的概念归位、偿还架构债。每切片先跑基线（`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`tools/contract/run.py check`、`gates/cli.py check`），纯移动/改名不改逻辑，小步 commit 并跑验证，每切片独立 verifier pass。
  - **D0.1 合并 `game-engine` → `game-core`**：把 `crates/game-engine/src/{camera,map,mode,viewport}.rs` 并入 `game-core` 对应概念模块（`camera.rs`、`map.rs` 合并 `MapProjection`/`MAP_GRID`/`project_minimap`、`mode.rs`、`viewport.rs`），删除 `crates/game-engine` 与 workspace/Cargo.toml 成员；消费者（`game-app`/`game-render`/`game-contract`）改 `game_core::…`。
  - **D0.2 按概念所有权解散 `game-domain`**（不设 `domain`/`model` 壳模块，直接并入 `game-core` 概念模块并 `pub use` 等价路径）：`door.rs`→`core/door.rs`；`elevator.rs`→`core/elevator.rs`；`room.rs`（RoomLayout/RoomCell/TileRef）→`core/room.rs`；`scroll.rs`→`core/scroll.rs`；`world.rs`→`core/world.rs`/`core/map.rs`；`input.rs`→`core/input.rs`；`hud.rs`→`core/hud.rs`；`player.rs`→`core/player/`（新增 `types.rs` 避免 `mod.rs` 超 3000 行）；`progress.rs`+`ability.rs`→`core/progress.rs`；`item.rs`→`core/pickup.rs`（同一概念）；`projectile.rs`→`core/projectile.rs`；`enemy.rs`→`core/enemies/`；`sound.rs`→`core/sound/`（`ToneWrite` 等）；`mode.rs`→`core/mode.rs`；`modern.rs`→`core/player/modern.rs`（Task 5 删除开关时统一清理）；`password.rs`（密码表编解码）并入 `core/password` 概念（与 `core/password.rs`/`sim/password.rs` 归并）；`save.rs`（快照 schema/编解码）→`core/save.rs`（`game-app/src/session/save.rs` 仅保留槽位 I/O）；`event.rs`→`core/event.rs` 或并入 `flow`/`progress`；`ids.rs`/`hash.rs`→所属概念或 `core/ids.rs`/`core/hash.rs`；逐个模块机械移动+合并同名概念（`door`/`elevator`/`player`/`scroll`/`world`/`input`/`hud`/`room`/`save`/`mode`/`map`/`projectile`/`password`/`sound`），更新全部 `game_domain::` 引用为 `game_core::`（路径保持等价）。
  - **D0.3 删除 `crates/game-domain`**、更新 workspace `Cargo.toml` 与各 crate `Cargo.toml`（`game-app`/`game-contract`/`game-render`/`game-audio-apu`/`game-core` 及过渡的 `game-data` 仅按新图依赖 `game-core`）；`Cargo.lock` 更新。
  - **D0.4 门禁/账本/文档同步**：`gates/cli.py` `dependency-direction`（`DEP_KNOWN_PACKAGES`/`DEP_FORBIDDEN`：删 domain/engine；允许 `game-render`/`game-audio-apu`/`game-contract`/`game-app`/`game-data`/`pack-tool` 按新图依赖 `game-core`；保留 `game-core` 不得依赖 render/audio/app/pc 等方向；`game-pc`/`game-shell` 约束按新图）；`gates/architecture_boundary.py` `STRICT_DIRS` 去 `crates/game-domain/src`、`crates/game-engine/src`；`gates/cli.py` selftest fixtures 同步；`docs/status/layer-ledger.json` 改证据/退役、`docs/design/repo-map.md` 更新 crate 图与路径；历史文档中保真层引用注明归档。
  - **D0.5 概念所有权表**：`docs/design/concept-ownership.md`（概念→唯一所有模块/文件；合法拆分=契约/后端、定义/实例、格式/I/O；禁止同名概念重复定义/新增 domain/engine 层；表中注明 domain/engine 解散前位置与去向）。
  - **Task 0 验收**：`game-domain`/`game-engine` 目录与依赖清零；`grep -rn "game_domain::\|game_engine::" crates/` 为空（历史文档除外）；同名概念文件仅单一所有权（合法边界除外，逐项列于所有权表）；`cargo fmt --all -- --check`、`cargo test --workspace --locked`（不减少既有测试数）、`tools/contract/run.py check`、`gates/cli.py check` 通过；行为零回退；独立 verifier pass。
- **Task 1 治理与文档**（docs commit）：`AGENTS.md` 决策表 D2/D3/D4/D6/D7/D8 与 §1 哲学/§5 门禁表就地日期更正（保留历史结论）；`docs/spec/acceptance-paradigm.md`（新判据=内容等价+规格/功能测试+人看录像；降级/退役 L4/contract/trace/默认路径不变/`unported!`）；`docs/design/modern-rewrite-charter.md`（不变量/等价口径）；`docs/design/modern-engine-capability-backlog.md`（状态+现代地图待实现项；同步修正 §1/§6/§9 保真表述）；`docs/superpowers/plans/2026-12-30-modern-map-16px.md`（状态=待实现项；同步修正 §需求 1/§任务 2/§任务 5 的旧保真前提：32×30 改为「旧内容默认，新模型参数化」、去掉「默认 256×224 路径不变」、去掉 `tools/contract/run.py check` 验收句）；`docs/spec/mzm-concept-alignment.md` 链接新 spec；**退役/改名清单具体化**：`data/contract/{observation_map.json,scenarios.json,tolerances.json}`（实测 43 字段/15 事件/84 场景）、`data/scenarios/phase1-modern-actions.script`（转为现代功能脚本）、`data/status/{completeness_matrix,coverage_ledger*,l4_*}`、`docs/spec/acceptance-paradigm.md`、NES 测试（`crates/game-core/src/{room,content,map,scroll,world,elevator}.rs`、`save.rs` v1/v2 迁移、`player/sim` 现代开关测试等）、`gates/cli.py` `l4`/`completeness-ratchet`/`bankvars` 等；门禁改动单独 commit 并写基线影响；每 commit 独立 verifier 复核 pass。
- **Task 2 新格式规格与类型**：`docs/spec/room-content-format.md`（MZM 对齐字段/坐标/单位/资产模型/图映射/迁移表/等价定义/所有权/引用完整性；含 §4.2/§4.3/§4.4 算法与字段覆盖矩阵）；`game-core` 加入类型与单测（纯值对象、查询/投影；不接运行时）；独立 verifier 复核 pass。
- **Task 3 转换器与内容包**：`game-data`/`pack-tool` 实现 NES→ContentPack（旧解码保留为 reference/测试；可依赖 `game-core` 内容类型接收输出）；schema 版本、确定性 hash、资产打包；覆盖全部 193 房间/WorldMap/特项/越界统计；生成报告；不接运行时；独立 verifier 复核 pass。
- **Task 4 等价 gate 与过渡差分**：新增 `content-equivalence` gate（单独 commit 含基线说明；缺 ROM 显式 SKIP+synthetic 常跑；基线入库 `data/status/baselines/content_equivalence.json`）；exhaustive 比较、往返、性质/边界测试、负向扰动测试；可选行为差分脚本按 §5.2 定义；独立 verifier 复核 pass。
- **Task 4.5 内容编译、素材管线与 schema v2**（用户 m47913/m47925/m47972，设计见 [content-sources-and-overrides.md](../../design/content-sources-and-overrides.md)，含对 verifier 各轮复核（rd1–rd4，含第二轮 fail）的 P0/P1/P2 回应）：`game-core` schema v2（`serde` feature、`modern_objects`、全局 `ContentPack.assets: Vec<AssetRef>`（`AssetRef{id:u16,name,kind,sha256,byte_len,source,license,attribution}`，NES 固定 id：tileset 0/palettes 1..=5/sprites 6；项目 1000..=65535）、`FrameTable/Frame/FrameElement` 数值类型含 `flip_v`（选择条件留 render-nes）、**`ConversionReport` 移出 ContentPack**（`convert` 返回 `(ContentPack, ConversionReport)`、`build` 返回 `(ContentPack, BuildReport)`；报告写 report.json；seed JSON 不带报告，checksum 不覆盖报告；等价比较只比数值统计，notes 不比较）、resolver 规则（instance→Ok；raw==255→EmptyCell；raw!=255 无 instance 且同区有该 index 房间→NoInstance；否则→OutOfRangeRoom）、validate 新规则（raw==instance.room.index、实例引用、门位置、raw_only_cells 不重叠且 raw!=255、RoomKey 0..=46/128..=254、47..=127 保留、areas start_cell 必须有 instance 且 start_room==instance.room、32×30 限制）、canonical checksum）；`pack-tool` 内容源模型（rooms/maps/areas/tilesets/frames/assets，JSON dev 格式；maps 支持 `cells[]` + `raw_only_cells[]`）解析/校验/编译；**seed 只生成到 `target/seed/` 不入库**（`import-nes`，含 `raw_only_cells` 保留 277 越界格）；`build --profile dev|release --content data/content [--seed target/seed/content.json] [--rom ...] --out target/content`：seed 作为未覆盖对象的文件级 fallback（同 key 房间/同区地图/同区区域/同 id tileset/同 name 帧表由作者内容整份覆盖），无 seed 时作者内容必须完整；`--rom` 仅在引用 NES 素材/seed 时必需，纯项目内容可无 ROM 构建，`--synthetic` 仅测试 fixture；dev bundle `target/content/dev/content.json`+assets，release 单文件 `target/content/content.pak`（MDPK+规范 JSON 索引+content-addressed blobs+完整性 sha256），两者解码同 `ContentPack`；素材 provider（NES 旧素材构建期从 ROM 提取缓存 `target/content/cache/` 不入库 + 项目 `data/content/assets/` 逐项 license/source/attribution 登记），blob 按 sha256 去重；`pack-tool` 内容源 `--profile` 统一；`data/content` 门禁提前到本任务（单独 gate commit：data-boundary/新 content-boundary 扫 `data/content/**`——禁 `.nes/.fds/.gba/.pak` 与非白名单二进制（白名单 `.json/.png`，>2MiB 或未登记 PNG FAIL）、拒 `manifest.json` 的 `seed`/`seed_provenance` 字段与 `tilesets` 的 `source.kind=nes`（测试复制 seed manifest → FAIL）、项目素材 license/source 必填、生成物只允许 `target/`、测试 fixture；`.gitignore` 调整）；synthetic 测试（无 ROM 可跑）+ 确定性测试（`import-nes` 两次字节一致）+ `build(空作者内容, seed=import-nes(rom), rom) == convert(rom)` 等价测试；更新 spec `room-content-format.md` §3/§4.2–§4.4/§5（resolver/raw_only_cells/RoomKey/资产/帧表/validate）与转换器输出 v2、重算 `content-equivalence` 基线（Task 4 先生成 v1 基线，本任务升 v2 并留 commit 说明）；独立 verifier 复核 pass。

> **落地记录（2026-12-31，Task 4.5 已完成）**：`game-core` `content::format` 升 `CONTENT_SCHEMA_VERSION=2`：`serde` feature（`serde`/`serde_json` optional）、`ModernObject`、`RoomDefinition.modern_objects`、`AssetKind/AssetSource/AssetRef{id,name,kind,sha256,byte_len,source,license,attribution}`、`FrameTable/Frame/FrameElement/BBox`（数值类型）、`ContentPack.assets: Vec<AssetRef>`（NES 固定 id 0/1..=5/6、项目 1000+）且 `ConversationReport` 移出 `ContentPack`、`canonical_json/canonical_checksum/reseal/verify_checksum/to_json/from_json`；`RoomKey` validate 限 `0..=46/128..=254`、房间 32×30、网格 raw==instance.room.index、instance.room.area==grid.area、areas start_cell 必须有实例且 `start_room==instance.room`；`AreaMapGrid::resolve_cell_target` / `ContentPack::resolve_cell_target` 统一分类（instance→Ok、raw==255→EmptyCell、raw!=255 无 instance 且同区有该 index 房间→NoInstance、否则→OutOfRangeRoom）；codecs 8 文件加 `serde` derive。`pack-tool`：`Cargo.toml` 启用 `game-core` `serde` feature；`convert_from_assets() -> Result<(ContentPack, ConversionReport), String>`（NES 7 条全局资产含 sha256/GeneratedFromRom；canonical checksum）；`equivalence.rs` 适配 v2（全局资产、modern_objects、报告独立比较 `compare_report_detailed`、synthetic 32×30/合法资产与 14 项负向扰动含 report）；`cargo test --workspace --locked` 1112 passed/0 failed；`pack-tool equivalence --synthetic` PASS、真实资产 0 diff（`schema=2 rooms=193 instances=2278 door_edges=1386 elevator_edges=11 open_edges=9112 legacy_quirks=2 unresolved=3604 comparisons=15835`，新 checksum `04d74e24718d48229b8b6844634bfa60b811a99a14ad4f25d06a3efe8dab53cd`）；基线 `data/status/baselines/content_equivalence.json` 升 v2（提交说明：schema v1→v2 / checksum 086→04d 为 v2 有意变更）；新增 `docs/spec/content-pack-format.md`（MDPK release pack/dev bundle 最小规格），`docs/spec/room-content-format.md` 升 v2 表述（§3/§8）。**尚未完成**：内容源 rooms/maps/areas/tilesets/frames 解析/编译、`import-nes`/`build --profile dev|release`/`--seed`/`--rom`/`--synthetic`、素材 provider（ROM 提取缓存+项目 assets/license/manifest，blob 去重）、`content-boundary` 门禁（单独 gate commit）、seed 可复现/`build(empty,seed)==convert` 等价测试、独立 verifier 复核。
> 完成补充（2026-12-31）：`game-core` `ContentPack` 增 `frames: Vec<FrameTable>` 并纳入 validate/canonical checksum；`pack-tool` 新增 `source.rs`（作者源 JSON 模型/加载/合并/seed 单文件 bundle 写出 + 6 单测）、`build.rs`（tileset 元数据→TileCell 编译、对象/modern_objects、图边统一 `graph::build_room_graph`、NES/项目素材 provider 与 blob 去重、`import-nes` seed 导出与 `export_seed`、`build --profile dev|release` 输出 dev bundle/release MDPK 与 `report.json` + 5 单测）、`pack_format.rs`（MDPK 编码/解码/完整性 + 3 单测）、`graph.rs`（统一门/电梯/开放边构建）；`main.rs` 加 `import-nes`/`build --profile` CLI 与 `--rom` 资产包初始化（`sections`/`write_pack`/`init_from_bytes`）；`data/content/manifest.json`（schema=2、assets=[]）；`content-boundary` 门禁落盘（gates/cli.py + README 行 + selftest 8 项 + `.gitignore` 加 `*.pak`，单独 gate commit）；`docs/spec/room-content-format.md` 增 frames/validate/§9 落地记录、`docs/spec/content-pack-format.md` 增实现落点、`docs/design/content-sources-and-overrides.md` 增 §10；验证：`cargo test --workspace --locked` 1126 passed、`equivalence --report` 0 diff checksum `3bd7cc6a1bd32fceec72388ad70211d8088f5de46656c80b1a69403c15690a7f`、`import-nes`/`build` CLI 冒烟通过、`gates/cli.py check` PASS=23 FAIL=0 SKIP=1 TOLERATED=0（新增 content-boundary 后 PASS=24）；`content-equivalence` 基线重算为 v2 新 checksum；`rust_test_count` 基线 1112→1126；Task 4.5 verifier 收口（2026-12-31）：`AssetKind` serde snake_case（docs/spec 同步）、`PackIndex` 补 `content_schema_version`/`pack_format_version`、offset 改为相对 blob 起点并按连续/无重叠/未知字段严格校验、dev 资产索引补 name/source/license/attribution、palette 省略默认 0 + 测试、等价参考 tile/palette 独立解码（`reference_tile_layout`）、checksum 重算 `b2044a879d4cadade9c8e444bff2f7eb6b6e4e9d179400ddc0eabb72975a170d`；`rust_test_count` 1126→1127。
- **Task 5 运行时切换到新模型并去双路径**：`game-core` 房间/门/电梯/滚动/物品加载改 ContentPack（只读构建产物：dev bundle 或 release pack，经 `--content` 指定，无 ROM bank 读取；Task 5 过渡期接受 `data/content + target/seed` 经 pack-tool 构建的产物，seed 不入库；作者内容自足列为 §7 目标）；删除 `ModernRules`/`modern_rules`/`--modern-actions`/`player/modern.rs` 开关，现代动作无条件；`modern_frames.rs` 几何迁入 `data/content/frames` 帧表（game-core 数值表、render-nes 解释；选择条件/53/0xF7 例外留 render-nes 代码；ARM_TILES 静态几何剔除由导出器展开，加导出前后渲染等价测试）；`SaveSnapshotV4` 与 v1–v3 迁移（未知/删除房间明确报错，§4.9 更新）；渲染适配 §3.4 过渡期不变量测试；测试重建；每切片独立 verifier pass。
  - 进度（2026-12-31）Task 5A：`game-core` 新增 `content::runtime`（`install_content_pack`/`installed_content_pack`/`is_content_pack_installed`/`clear_content_pack`）与 `content::pack_format`（自 pack-tool 迁入，MDPK 编解码/校验），`load_room_layout`/`RoomState::load`/地图/区域/滚屏/敌人伤害查询在已安装内容包时走新内容模型并保留旧资产 fallback；`game-app` 新增 `load_content_pack`/`install_content_pack_from_path`（dev bundle 目录 `content.json` 或 release `.pak`，校验 schema/checksum）；`game-pc` 新增 `--content PATH`（main 启动时安装，失败退出非零）；新增 game-app 3 项加载测试，workspace 1130 passed；Task 5A verifier pass-with-changes，P1 收口（2026-12-31）：`serde`/`serde_json` 改为 `game-core` 必需依赖（`--no-default-features` 可构建）、新增 `crates/game-core/tests/runtime_pack.rs` 3 项集成测试（安装/校验失败不替换旧包/清理 fallback、`RoomState::load` 映射、地图/视口查询与 JSON 往返）、同步文档旧 `pack_format` 路径与 serde 描述；`modern_objects` 暂未映射到 `RoomState`（现代交互/存档站在后续任务接入）。
  - 进度（2026-12-31）Task 5B：删除 `ModernRules`/`modern_rules`/`--modern-actions` 双路径（`game-core` `player/modern.rs` 规则结构体/impl/5 单测、`player/mod.rs` 双分支、`sim/password`、`game-app` 转发/导出、`game-pc` 参数与测试）；现代动作（下蹲/斜向瞄准/空中向下）无条件生效；删除 15 条 NES down-roll/旧瞄准/off 开关测试（现代语义由 phase1 测试覆盖）并改写滚球进入用例（现代下蹲→第二次 DOWN 边沿）；`cargo test --workspace --locked` 1115 passed/0 failed，`rust_test_count` 基线 retire 1130→1115（去保真测试重建，计划 §2.1）。
  - 进度（2026-12-31）Task 5C：`modern_frames.rs` 几何迁入 `data/content/frames/samus_modern.json`（`FrameTable`，208 帧/1458 元素：下蹲 5 帧、`aim_diag_up_<frame>`/`aim_diag_down_<frame>`/`aim_down_<frame>` 整帧 198 帧（0..=66 除 53）、弹丸 5 帧；layer 为同帧元素绘制顺序（aim 帧基准元素在前、现代手臂最后））；`game-render` re-export `AssetKind/AssetRef/AssetSource/ContentPack/FrameDef/FrameElement/FrameTable/BBox`，`SceneView` 增 `content: Option<Arc<ContentPack>>` 由 `game-app` `scene_view` 注入 `installed_content_pack()`；`render-nes` 删除内置几何与 `ARM_TILES`/`strip_arms`，按 pose/aim/53/0xF7/34 选择帧表整帧，frame 7 正面基准不镜像/手臂按朝向镜像，帧表需资产 6 精灵页登记否则回退 NES，元素 asset≠6 跳过；导出器（ignored 测试 `export_full_aim_frames`，自包含作者帧常量）把 NES 基准帧去手臂 + 现代手臂展开；补 `modern_aim_frames_expand_arm_stripping_for_every_nes_frame` 全帧等价测试、`modern_aim_frame_7_*` 与 `modern_frame_table_requires_registered_sprite_page_asset` 及缺表 fallback 断言；`cargo test --workspace --locked` 1122 passed/0 failed，`gates check` PASS=24 FAIL=0 SKIP=1（基线已更新）；P2/P3 收口：资产包缺失跳过测试改为显式 `eprintln! SKIP`（`assets_ready_for_test`）、帧表 `layer` 语义文档更正为同帧绘制顺序、新增非 ignored `frame_table_data_contains_all_authored_modern_frames` 一致性测试、过期注释修正（1130 计），`build` frames=1（content=1 seed=0）转发内容包冒烟通过；Task 5C verifier P1/P2 收口（缺 56/57/64-66、frame 7 镜像、自举、asset 6 门控），待 verifier 复核。
  - 进度（2026-12-31）Task 5D：`SaveSnapshotV4`（schema=4，`content_schema_version` + 玩家/进度/能力/道具/energy_tanks/missile_tanks/minimap 32×32/AreaId+RoomKey+cell/camera/paused）替代 V3；删除 NES `scroll_x/scroll_y/display_page/direction/scroll_blocks`；`SaveSnapshotV4::decode` 兼容读取 v1/v2/v3（视口字段丢弃、v1/v2 `legacy_explored`/`cells` 迁移保留、v3 minimap 保留）；`validate_against(&ContentPack)` 校验内容 schema/房间存在/地图格映射（`UnsupportedContentSchema`/`UnknownRoom`/`RoomCellMismatch`），`SimSession::load_from` 在已装内容包时先校验；`Sim::restore_snapshot(&SaveSnapshotV4)` 规范化视口（scroll=0/display_page=0/Left/门重建）；新增 5 区/电梯/存档点 V1–V3 迁移用例（`data/status/baselines/save_migration_cases.json`）与内容包校验单测；文档 `docs/spec/save-snapshot-format.md`；`cargo test --workspace --locked` 1126 tests（1125 passed + 1 ignored 导出器测试）/0 failed，`gates check` PASS=24 FAIL=0 SKIP=1，`rust_test_count` 基线 1122→1126；待 verifier 复核。
  - 进度（2026-12-31）Task 5D verifier 收口：`validate_against` 补 `content_schema_version` 校验（`UnsupportedContentSchema`）、校验 `legacy_explored` 每项房间存在且有地图实例（`UnknownRoom`）、区无地图网格改为 `RoomCellMismatch`；迁移用例测试改为从基线 JSON 读取并逐项对当前内容包 `validate_against`；补 schema=99/未知旧房/已知旧房/无网格单测；新增 `crates/game-app/tests/save_content_pack.rs` 集成测试（安装合成 pack 后 `SimSession::load_from` 正常恢复与 UnknownRoom/RoomCellMismatch 传播）；spec 修正 minimap 8×32 与 `Sim`/`SimSession` 恢复分层、出生点语义。
  - 进度（2026-12-31）Task 5E：补 §3.4 渲染适配过渡期不变量测试（`crates/game-core/src/content/mod.rs` `room_definition_layout_projection_matches_nes_layout` 与 `crates/game-render-nes/src/scene.rs` `content_room_tiles_project_identically_to_page_grid`）；清理 `unported!`/`GfxMem::unported`/`impl_gfx_mem!` 宏与历史注释（`crates/game-render-nes/src/{lib.rs,gfx_impl.rs}`、`crates/game-data/src/{extract.rs,area/mod.rs}`）；`cargo test --workspace --locked` 1128 计（1127 passed + 1 ignored）；`rust_test_count` 基线 1126→1128；待 verifier 复核。
- **Task 6 门禁与文档收尾**：按 §2.1 表退役/改写门禁（l4、contract NES 基线、completeness-ratchet、`unported!`、bug-ledger 验收引用、bankvars 等）并更新基线（单独 commit 说明）；清理 `unported!`；文档统一更正；删除过渡旧加载器/脚本；最终全量验收（cargo test、content-equivalence、gates、功能脚本+人看录像）+独立 verifier pass。

- 【2026-12-31 Task 6 切片 1】门禁退役：`gates/cli.py` `GATES` 移除 `l4`/`completeness-ratchet`/`bankvars`（脚本/函数/基线保留为历史证据），CLI `l4` 子命令与 report-only `l4-reference-provenance` 入口移除（report-only 保留 dependency-direction/core-shape/layer-ledger），`SLOW_GATES=()`，`gates/README.md` 命令表/门禁清单同步并注明退役；`gates selftest` 95/95，`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0；单独 gate commit `9d93cb31` 并记录基线影响（默认门禁 25→22，无指标下调）。剩余 Task 6：coverage-ratchet 口径适配/更名、assets-manifest/asset-pack 内容包口径、清理过渡旧加载器/脚本（旧 `load_from_assets`/contract 脚本归档）、文档全量去保真更正、最终全量验收 + verifier。
- 【2026-12-31 Task 6 切片 2】`coverage-ratchet` 更名/改口径为 `scenario-coverage-ledger`（GATES/README/自检同步）；`assets-manifest` 在 baseline assets 为空时校验 `data/content/manifest.json` 作者资产路径；`asset-pack` 优先跑 ContentPack release MDPK 构建校验（`data/content`+`target/seed`），否则回退历史 `pack-tool verify`；`gates selftest` 95/95、`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0。
- 【2026-12-31 Task 6 切片 3（verifier-task6-1 P1/P2/P3 收口）】`asset-pack`：ContentPack 分支改为先判 `data/content/manifest.json`+`target/seed/content.json`（`--rom` 仅在存在时追加），缺 rom/pack 的历史 SKIP 仅作用于回退 `pack-tool verify` 分支，纯 ContentPack 环境（无 legacy pack）进入 release MDPK 构建校验（补 selftest 覆盖）；`assets-manifest` 缺 `data/content/manifest.json` 改 FAIL（与 content-boundary 同判）；`completeness-ratchet` gate 已退役但 `completeness_cells` metric 保留历史下界 57，`data/status/completeness_matrix.json` 不得删除（否则 check 57→0 FAIL），在 `gates/cli.py`/`gates/README.md` 记录；`AGENTS.md` §5 门禁表 l4 行改为历史退役说明；`gates/README.md`/`gates/cli.py` 帮助/输出清除现行 l4/PASS24 表述；`scenario-coverage-ledger` 自检标签更名；验证 `selftest` 96/96、`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0。
- 【2026-12-31 Task 6 切片 4（verifier-task6-2 P2/P3 收口）】`asset-pack` 在 `data/content/manifest.json` 与 `target/seed/content.json` 只存在其一时显式 SKIP 并给出 ContentPack 生成命令，不再回退历史 `pack-tool verify`（补 selftest：无 ROM 不传 `--rom`、有 ROM 传 `--rom`、build 失败 FAIL、仅 manifest/仅 seed 均 SKIP 且不调用 verify）；`README.md` 去除现行 L4 表述、selftest 计数同步 100/100；`docs/design/modern-engine-capability-backlog.md` `SaveSnapshotV3`→`SaveSnapshotV4`（含日期更正）；`docs/spec/modern-player-actions.md:45` 存档行改 V4 并更新 `crates/game-core/src/save.rs:411` 指针；`gates/README.md:45` L4 现行措辞改历史；验证 `selftest` 100/100、`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0。
- 【2026-12-31 Task 6 切片 5（verifier-task6-2 终评 P2/P3 收口）】补齐保真期文档的退役/更正注：`docs/design/parity-guard.md`、`docs/design/parity-pipeline-contract.md`、`docs/design/nes-hardware-inventory.md`、`docs/design/completeness-metrics.md`、`docs/spec/core-state-machine.md` 顶部加 2026-12-31 去 NES 保真 + Task 6 门禁退役注；`docs/spec/modern-player-actions.md:82` V3→V4；`docs/design/modern-engine-capability-backlog.md` 存档行补日期更正；验证 `gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0。
- 【2026-12-31 Task 6 切片 6（删除过渡旧 content loader）】新增 `crates/pack-tool/src/reference.rs` 承接旧 NES 房间参考解码（door/elevator 解码、`tile_layout`、`template_objects`），`convert.rs`/`equivalence.rs` 不再调用 `game_core::room` 旧解码（等价参考侧保持独立扫描）；`crates/game-core/src/room.rs` 删除 `load_from_assets`/`parse_room_objects`/`decode_*`/`room_connection_records`/`room_template_objects` 与旧测试，`RoomState::load` 仅读 `installed_content_pack()`；`crates/game-core/src/content/mod.rs` 删除旧 layout helpers/fallback 及旧 helper 测试，`load_room_layout` 仅读已装内容包；删除 `crates/game-core/examples/diag_map.rs`；测试内容包由 `game-data` 新 feature `test-support`（`test_support.rs` 经外部 `pack-tool` 生成并缓存 `target/test-content/dev`，不新增依赖边）提供，`crates/{game-core,game-app,game-contract,game-pc}` 的测试内容包来源改为 `game-data` `test-support`（这些 crate 的 Cargo.toml 本就没有 `pack-tool` 依赖边；本切片只新增/保留 `game-data` dev-dependency 或 normal dependency）；`game-contract` 加 `--content PATH` 显式安装，`docs/spec/save-snapshot-format.md` 去旧 fallback 表述；`cargo test --workspace --offline` 全绿（1116 计），`rust_test_count` 基线 retire 1131→1116（删除过时旧解码测试，非弱化现有测试），`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0，`content-equivalence` 193 房/2278 实例/1386 门边/11 电梯边/9112 开放边 0 差异；待 verifier 复核。
- 【2026-12-31 Task 6 切片 7（verifier-task6-6 P1/P2/P3 收口）】**P1** 删除 `crates/game-core/src/content/mod.rs` 的 NES 载房工作量/预冻结模型（`room_load_work_cycles`/`room_load_freeze_ticks`/`load_window_pre_freeze_ticks` 及 2 个旧校准测试），`sim` 载房窗口改现代固定 `MODERN_ROOM_LOAD_PRE_FREEZE_TICKS=0`（三处调用点），更新 `sim/tests/part1.rs` 两个窗口时序测试并说明变化；`crates/game-core/src/world.rs`/`map.rs`/`sim/mod.rs` 去掉 area_header/world_map 旧资产 fallback（仅 ContentPack + 无包默认值）；**P2-1 残余旧资产表读取显式登记债务**：`game-core` 生产仍有 `game_data::assets` 无条件读取（`hud.rs:73-78` `data_display_tbl`、`sim/password.rs:311-315` `item_data_at`、`door.rs:723` `sprite_data`、`elevator.rs:160` `area_pal_toggle`、`statues.rs:151` `background_tile_pattern` 及 sound/projectile/tourian/collision/hud 等旧表），本轮不宣称「全部数据零旧资产」，登记为后续现代化资产管线工作（backlog §11）；**P2-2** `content/mod.rs`/`room.rs`/`scroll.rs`/`world.rs`/`sim/tests/*` 去掉 `require_assets()`/`ensure_ready()` 旧包前置，改 ContentPack 的 area/grid 查询，`runtime_pack` 集成测试强化为卸载后 room/map/state 均 None（仅 ContentPack smoke）；`sim/tests/mod.rs::item_id_from_data` 仍用旧 `item_data_at`（随 P2-1 债务）；**P2-3** `game-data::test_support` 加输入指纹（Cargo.toml/Cargo.lock/三 crate Cargo/ROM/data/content/pack-tool/src/game-data/src/game-core/src/content），缓存需指纹匹配，嵌套 cargo 加 `--offline`，锁写 owner pid 并回收 stale 锁；**P3-2** `equivalence.rs` 自带独立 `eq_decode_door_info`/`eq_decode_elevator_info`（不共用 reference/convert 解码）；**P3-3** `game-contract --content` 缺值/空值诊断；**P3-5** 删除等价器 `remaining=0` 死赋值；**P3-1**（2026-12-31 复核更正）本切片没有删除 `pack-tool` 依赖边，commit 说明改为记录“测试内容包来源迁到 `game-data` `test-support`”，不声称单一 commit 归因依赖移除；验证：`cargo fmt --all`、`cargo test --workspace --offline` 1113 passed/0 failed/1 ignored（合计 1114），`rust_test_count` 基线 retire 1116→1114（2 个旧模型校准测试删除），`content-equivalence` 0 diff checksum `b2044a879d4c…`，待重新派 `verifier-task6-6` 复核。
- 【2026-12-31 Task 6 切片 8（verifier-task6-6 终评 P2/P3 收口）】`game-data::test_support` 锁 drop 删除 `owner` 后移除锁目录；缓存指纹纳入整个 `crates/game-core/src`；stale 锁按 Linux `/proc` 判断并处理缺 owner/超时诊断（带 owner pid）；`player/tests/part2.rs` 两处滚动测试改 ContentPack 地图网格；`sim/mod.rs` 三处未用 `area` 提示清理、`sim/tests/mod.rs` 错误文案与 `map.rs`/`world.rs` 注释更正；`game-contract --content` 拒绝以 `-` 开头的下一参数；`content-sources-and-overrides.md`/backlog §11 增等价器独立推导与残余债务点名；计划切片 6/7 文本更正；验证：cargo fmt/test、gates 22 项、content-equivalence 0 差异。
- 【2026-12-31 路线图切片 1：现代呈现后端 `game-render-modern`】新增 `crates/game-render-modern`（依赖 `game-render`+`game-data`，实现 `Renderer`）：保留 `Scene`/宽视口/overlays/`SMALL_SPRITE_FLAG` 契约，去掉 NES 每扫描线 8 精灵限制与低 OAM `claimed` 抢占掩码，精灵按场景顺序 painter's order 绘制；`render_index` 用默认 `None`（`--index-face` 保留 NES 后端诊断）；首版仍沿用 `game-data` 烘焙 GFX/CHR 资产源，像素/调色板迁移内容资产留后续切片。`game-pc` 默认 `create_session`/`area_renderer` 切换为 `ModernRenderer`，`--index-face` 使用 `NesRenderer`；`gates/cli.py` 登记新 crate 依赖白名单/后端集/禁止集；`data/status/layer-ledger.json` 增 leaf 条目；README/AGENTS/repo-map 同步；测试 `game-render-modern` 9 单测 + game-pc CLI 5 通过，`rust_test_count` 基线 1114→1123，待独立 verifier 复核。
- 【2026-12-31 路线图切片 2：契约运行器切换现代渲染器】`crates/game-contract/src/runner.rs` 的 `screenshot_renderer`/`create_session` 从 `NesRenderer` 切换为 `game_render_modern::ModernRenderer`（`Cargo.toml` 增 `game-render-modern` 依赖），投影仍暂用 `NesSceneProjection`（后续切片替换为现代场景投影）；`cargo test -p game-contract --offline` 全绿（lib 39 + 集成 8/3 等），`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0（`rust_test_count` 1123 不变）。
- 【2026-12-31 路线图切片 3：verifier-modern-render 收口】`game-pc` 增单测锁定默认会话使用不提供索引面的现代渲染器、NES 诊断会话仍提供索引面；`game-pc/tests/cli.rs` 增 `--index-face` 输出回归测试（4 帧 `.p` 长度 4×256×224 与 meta 字段）；`game-render-modern` 补 flip、`priority=false` 透明背景可见、`render_with_small_sprites` 参数顺序、宽视口背景超 256 宽与裁剪单测，area GFX 资产测试改显式 `#[ignore]` 不再静默通过；`create_session_nes` 错误文案改为 NES 诊断；README 测试读数更新为 `1127 passed/2 ignored`（`rust_test_count` 基线 1129）；repo-map 登记 `NesSceneProjection` 过渡投影、GFX id 重复常量、layer-ledger `zero_diff_evidence` 沿用 NES 模板三项 P3 债务；`cargo fmt --all`、`cargo test --workspace --locked`、`gates check`（PASS=22）。
- 【2026-12-31 路线图切片 4：内容包运行时资产 + 现代渲染器消费内容资产】`game-core::content::format` 增 NES 固定资产常量（`NES_TILESET_ASSET_ID=0`/`NES_PALETTE_ASSET_ID_BASE=1`/`NES_SPRITES_ASSET_ID=6`/`NES_GFX_INFO_ASSET_ID=7`）并在 `game-render` 重导出；`pack-tool` `build.rs`/`convert.rs`/`equivalence.rs` 资产表新增 `7=nes.gfxinfo`（`AssetKind::Other`，`GeneratedFromRom`，29×7B），`pack_format` 增 `AssetIndex/AssetIndexEntry` 供 dev 资产索引；`game-app` 新增 `content_assets` 模块（`load_dev_assets`/`release_assets`/`install_content_assets`/`installed_content_assets`/`clear_content_assets`，校验 schema/checksum/资产逐字段/文件名安全/blob 长度+sha256）并 `load_content_bundle`、`install_content_pack_from_path` 同时安装 pack+资产；`game-render-modern` 改为 `from_content_assets`/`for_area_with_assets` 从 id0 `nes.tileset.0` + id7 `nes.gfxinfo` 构建 CHR（移除 `game-data::assets` 运行时读取，仅保留 `parse_gfx_info` 解析），`game-pc`/`game-contract` 从 `game_app::installed_content_assets()` 构造渲染器；测试：`game-app` 内容测试 4 项 + `tests/content_assets.rs` 真实 bundle 集成测试、`game-render-modern` 13 单测（区域 GFX 改合成内容资产不再 ignore）、`pack-tool` 19 单测；`cargo test --workspace --offline` 1130 passed/0 failed/1 ignored（合计 1131，基线 1129→1131）；`content-equivalence` 基线 checksum `b2044a879d4c…`→`d4908e60a294…`（资产表新增 id7 有意变更，0 差异）；`gates check` PASS=22；文档同步（content-sources 资产 ID 表、content-pack-format §2.1、repo-map 过渡债务、README 读数）。待独立 verifier 复核。
- 【2026-12-31 路线图切片 5：NES 投影/标题/调色板资产迁入 ContentPack】`game-core::content::format` 增常量 `NES_ENEMY_SPRITES_ASSET_ID_BASE=8`（8..=12 五区）、`NES_PAL_DATA_ASSET_ID=13`、`NES_PAL_OFFS_ASSET_ID=14`、`NES_INTRO_SCREEN_ASSET_ID=15`、`NES_START_SCREEN_ASSET_ID=16`、`NES_INTRO_STARS_DATA_ASSET_ID=17`、`NES_INTRO_STAR_PALETTES_ASSET_ID=18` 并由 `game-render` 重导出；`game-data::assets` 增 `enemy_sprites_blob/pal_data/pal_offs`；`pack-tool` `convert`/`build`/`equivalence` 资产表增 id8..=18（共 19 资产），`content-equivalence` 基线 checksum 更新为 `a57b3770bd94e55c5a1b0a0ce151f5163b5d0aba973cd35b5e442d69e1637f81`（0 差异，资产表有意扩展；先取 `93c386…`，verifier P1-1 名称统一后为 `a57b3770…`）；`game-render-nes` 新增 `content_assets` 模块（`NesContentAssets::from_content_assets` 校验 gfx/enemy/pal/sprite/title 资产并采用，`install_content_assets` 全局安装，资产 helper 优先内容资产、未安装回退 `game-data`），`scene.rs`/`present.rs`/`title.rs`/`gfx_impl.rs` 改为经 `content_assets` 读取；`game-pc`/`game-contract` 安装内容包后调用 `game_render_nes::install_content_assets`；测试：`game-render-nes` 新增内容资产校验/拒绝/与旧资产逐项一致测试，`game-render-modern` 新增 `content_chr_matches_legacy_gfx_blocks` 回归测试，`game-contract` 区域渲染测试去除旧资产前置，`game-app` 新增安装失败保持原状态测试；`cargo test --workspace --offline` 1135（1134 passed + 1 ignored；基线 1131→1134→1135 按实测）；`gates check` 22 项 PASS。待独立 verifier 复核。
- **Task 7（暂缓）现代化地图**：待去保真迁移完成后按 [2026-12-30-modern-map-16px.md](2026-12-30-modern-map-16px.md) 排期；实现使用新 `RoomGraph` 显式门/电梯边，不再沿用旧 BFS 93 缺口规则；实施前独立 verifier 复核 pass。

## 7. 开放决策 / 风险

1. **存档兼容**：已定默认 §4.9（v4 语义 schema + v1–v3 读取迁移；删除 NES viewport 页字段）。如用户改策略按记录调整。
2. **旧保真行为清单**：8 sprite 闪烁、掉帧、NMI 相位、NES 滚动触发等丢弃；60Hz 确定性逻辑保留；写入现代语义 spec（§1.1）。
3. **内容源与房间所有权**：已决（2026-12-30 m47972，见 [content-sources-and-overrides.md](../../design/content-sources-and-overrides.md)）：房间内容项目完全接管（`data/content/` 唯一作者源、JSON dev 格式、NES 转换仅作 seed 生成）；**seed 不入库**（`import-nes` 输出 `target/seed/`，仅构建期可选 fallback；`data/content/` 只提交项目自有内容，遵守 `.gitignore`/AGENTS 版权红线）；素材 = 旧 NES 素材（ROM 构建期提取到 `target/`、不入库）+ 新增素材（`data/content/assets/` 逐项 license/source/attribution 登记）；dev 产物 JSON bundle、release 产物单文件 `content.pak`（均只在 `target/content/`），运行时只读构建产物；schema v2（modern_objects/资产/帧表/validate/resolver/raw_only_cells），多屏 v3；`content-equivalence` 只验 seed 转换器（Task 4 v1，Task 4.5 v2 重算基线）。
4. **非 NES 字段**（房间类型/名称/区域名/特殊标记）：NES 无字段，标注 `derived`/`authored`；现代地图待实现项使用。
5. **渲染/音频范围**：本次先切换内容模型+核心逻辑，NES 渲染/音频后端保留或替换另切片；渲染适配 §3.4 是 Task 5 必需不变量。
6. **门禁清理边界**：保留历史证据 vs 删除不可用门禁脚本；按 `AGENTS.md` 证伪更正文化原地标注；每项门禁改动单独 commit 并写基线影响（§2.1 表为起点）。
7. **风险**：转换漏字段（字段矩阵+193 房全量+负向扰动测试兜底）；运行时切换回归（行为差分+功能脚本+人看录像）；门禁退役过度/不足（逐条登记、§2.1 表逐项确认）；93 格/区域可达性属于旧 BFS 规则错误，不进入新格式逻辑（按表映射，派生 `OpenEdge` 与旧 reference 对照）。

## 8. 方案完成后的验收判据

- Task 0 架构债清理完成：`game-domain`/`game-engine` 目录与 crate 依赖清零；`crates/` 内 `game_domain::`/`game_engine::` 引用清零（历史文档除外）；同名概念单一所有者（合法边界逐项列于 `docs/design/concept-ownership.md`）；`cargo fmt --all -- --check`、`cargo test --workspace --locked`、`tools/contract/run.py check`、`gates/cli.py check` 通过且既有测试数不减少；独立 verifier pass；
- `cargo fmt --all -- --check`、`cargo test --workspace --locked` 通过；
- `content-equivalence` gate 通过（193 房间/WorldMap 1024×5/特项/边/越界计数/资产 0 diff；基线 `data/status/baselines/content_equivalence.json` 入库；缺 ROM 显式 SKIP 并打印生成命令；synthetic 负向测试通过）；
- 运行时无双路径/NES 房间流直接解码：`ModernRules`/`modern_rules`/`--modern-actions` 清零（历史文档除外）；`game-core` 不调用旧 NES 房间解码；`ContentPack` 不含 NES 房间原始流；
- 派生字段与 canonical 字段的测试（投影往返仅 canonical；派生规则函数测试；负向扰动测试）通过；
- 新语义功能脚本 + 人看录像通过；存档 v1–v3→v4 迁移测试通过；渲染适配过渡期像素一致测试通过；
- `gates/cli.py check` 无意外失败（SKIP/TOLERATED 显式打印）；§2.1 表逐项落实；
- 独立 verifier 对抗复核 verdict=pass（每个 Task 各一次）；现代化地图已记录为待实现项（本方案不实现其 UI）。

## 9. 待实现项记录

- 现代化地图（16px/格 房间语义、3 态配色、标记、HUD/暂停地图）：见 [2026-12-30-modern-map-16px.md](2026-12-30-modern-map-16px.md)，2026-12-30 用户 m46965 裁定暂缓，待去保真迁移完成后再排期；记录同步在 [现代化能力缺口清单](../../design/modern-engine-capability-backlog.md)。
- 多屏/大房间支持：本轮保持单屏 32×30（`width_tiles/height_tiles` 参数化保留）；schema v3 扩展多屏定义/跨格实例（见 [content-sources-and-overrides.md](../../design/content-sources-and-overrides.md) §7）；音频/音乐资产管线、现代对象后续变体、`data/content/` 作者内容自足交付状态同样在 §7 开放问题。

- 2026-12-31 Task 5D/5E verifier 收口：`verifier-task5d` 对 `cf2d2581`（含 `1fed8ee1`+`0f8e9437`）判 pass-with-changes（无 P0/P1）；P2 收口：`docs/spec/save-snapshot-format.md` 更正 Sim 恢复为玩家/进度/道具 + 按房间重建敌人/门/电梯瞬态、移除不存在的双向电梯端点声明；P3 收口：`crates/game-data/src/extract.rs:393` 历史桩注释去掉 `unported!` 措辞、`crates/game-render-nes/src/scene.rs` §3.4 投影测试改用显式 `assets_ready_for_test`、`crates/game-core/src/save.rs` 新增 `v1_v2_legacy_explored_entries_flow_through_decode_and_validate_against`（非空 explored 合法+未知房间经 decode→validate_against）；`cargo test --workspace --locked` 1131 passed/1 ignored，`gates check` PASS=24 FAIL=0 SKIP=1（基线 1131），提交并请 `verifier-task5d` 复核。

- 2026-12-31 verifier-slice5 收口：`verifier-slice5` 对 `ce5e5442` 判 pass-with-changes（无 P0/P1 除资产名不一致）：P1-1 资产 id15/16 名称统一为规格书/提交说明的 `nes.intro_screen`/`nes.start_screen`（原实现误用 `nes.vram_intro`/`nes.vram_start_continue`）；P2-1 组合根检查 `install_content_assets` 返回值，失败即报错退出（`game-pc`/`game-contract`），已装内容包但 NES 资产缺失/损坏时不回退 game-data，`enemy_sprites` 超范围不再回退；P2-2 `NesContentAssets::from_content_assets` 全部校验通过后才泄漏敌精灵 blob，`install_content_assets` 首次安装生效、重复调用返回 true 不重建/不泄漏，文档明确运行时不支持热切换；P2-3 `game-pc` usage 补 `--content PATH`（必填）并澄清 `game-render-nes` 测试/过渡回退；P2-4 `game-app` 全局安装测试与同进程测试经 `TEST_CONTENT_LOCK` 串行并在结束时恢复真实测试内容包，读锁中毒恢复一致；P3 `sprite_data` 长度校验提升到 `0x016D + 32`、原子性表述精确化、补拒绝测试。`content-equivalence` 基线更新为 `a57b3770…`；`cargo test --workspace --locked` 1135（1134 passed + 1 ignored）、`gates check` PASS=22，提交并请 `verifier-slice5` 复核。

- 2026-12-31 verifier-slice5 第二轮收口：`verifier-slice5` 对 `1f938a6c` 判 pass-with-changes（无 P0/P1）：P2-1 `game-app` 全局安装失败测试从库内单元测试移到独立集成测试 `crates/game-app/tests/install_atomicity.rs`（独立进程，避免与同进程测试共享全局内容包/资产状态）；P3-1 `crates/game-render-nes/src/content_assets.rs` 文档限定「组合根检查失败并拒绝启动后产品路径不回退；未检查返回值的调用方仍可能回退」；P3-2 `game-pc` 模块文档 `--content` 标为必填；P3-3 文档明确 `install_content_assets` 仅支持启动时单线程调用（并发安装不受支持）；P3-4 `crates/game-core/src/content/runtime.rs` 读写锁中毒恢复内部值（与 `game-app` 一致）；P3-5 `game-pc` 损坏存档测试显式准备测试内容包并断言创建会话；P3-6 文档明确安装 API 只接受已由内容包加载器校验的资产表。`cargo test --workspace --locked --offline` 1134 passed/1 ignored（合计 1135，测试数不变）；`gates check` PASS=22 FAIL=0 SKIP=0 TOLERATED=0；待 verifier 复核。

- 2026-12-31 verifier-slice5 第三轮（仅 P3）：`verifier-slice5` 复核 `4709f3bb` 判 pass-with-changes（仅 P3，无 P2）：①`game-pc` 模块 rustdoc 仍未去掉 `--content` 方括号（已改必填）；②`install_content_assets` 文档未注明「只接受已由内容包加载器校验的资产表/本函数只校验 NES 结构」已补；③`crates/game-app/tests/install_atomicity.rs` 删除未使用 `encode_pack` 导入；④`game-pc` 同进程两个测试并发调用安装 API，加 `TEST_INSTALL_LOCK` 静态 Mutex 串行；⑤计划记录此前夸大的两项现已落实。`cargo test --workspace --locked --offline` 1134 passed/1 ignored（1135）、`gates check` PASS=22 待复验。
