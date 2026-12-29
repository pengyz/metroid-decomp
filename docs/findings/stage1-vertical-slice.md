# 阶段 1 现代内核第一竖切：读数与复核记录

各工作包/任务完成后由独立 verifier 以证伪立场复核；只有 verdict=pass 才视为步骤完成（AGENTS §5、阶段 1 计划 Global Constraints）。

## WP1.1（Task 1 `architecture-boundary` 门禁 + Task 2 领域/呈现值对象）

### Task 1 `574148e7`（门禁单独提交）

- 独立 verifier `v-wp1-gate` 复核：**VERDICT: pass（无阻断）**。
- 读数：`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`architecture-boundary` PASS（strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0）；`dependency-direction` PASS（crates=12 edges=17 path_edges=12 violations=0 unknown_crates=0 manifest_errors=0）；`python3 -m pytest tools/tests/test_architecture_boundary.py -q` 7 passed；`cargo test -p game-domain` 16 passed；`gates/cli.py report-only --gate dependency-direction` PASS。
- 证据锚：基线 `data/status/architecture_boundary_legacy_baseline.json` 为 2026-12-16 快照（684 条 / 2058 次），`data/status/architecture_boundary_allowlist.json` 初始为空；`gates/cli.py` 依赖表/子表解析修改、`gates/README.md` 门禁清单同步；`crates/game-domain/src/world.rs` `0xFFFF`→`u16::MAX`。
- 非阻断记录（后续随任务需要处理）：`DEP_FORBIDDEN["game-render-nes"]` 未反向禁止 game-rules-nes/game-tools/pack-tool；禁用标识符按 token 子串匹配有误报风险；白名单 schema 校验较宽；`write_baseline` 的 snapshot 写死；基线未校验路径落在 `LEGACY_DIRS`；schema 测试缺白名单豁免 strict 与全覆盖依赖方向验证。

### Task 2 `607c3d05`（领域/呈现值对象 + `game-rules-nes` 骨架）

- 独立 verifier `v-wp11` 复核：**VERDICT: pass（无阻断）**（Task 1 + Task 2 同批 WP1.1 复核）。
- 读数：`cargo test -p game-domain` 20 passed、`-p game-render` 2 passed、`-p game-rules-nes` 0 passed；`cargo test --workspace` 1570 passed（基线 1570；1564→1570 留痕于 `baseline_history.jsonl`）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`layer-ledger` PASS（entries=12 crates=12 min_n_min=3）；`architecture-boundary` strict_hits=0、`dependency-direction` violations=0。
- 验证要点：`game-domain` 零依赖；`game-render` 只依赖 `game-domain`；`game-rules-nes` 只依赖 `game-domain`+`game-data`；strict 目录零 NES 概念命中（变异 `vram` 标识符命中、新 crate 加 `game-core` 依赖、present 引后端均被门禁/测试捕获）；`RoomLayout::cell` 越界返回 None、`is_passable` 越界 false；`Buttons::none` 无按键。
- 计划勾选：Task 1 Steps 1–8、Task 2 Steps 1–6 已勾选（Step 5/6 在 verdict=pass 后记账）。

## WP1.3 Task 3 `731cebc2`（`game-rules-nes` 房间内容加载器）

- 独立 verifier `v-wp13-content` 首轮对草稿 `3a9eac96` 判 **fail**（2 阻断）：
  1. 调色板属性语义与旧核心不符：`attr == room_palette` 时应按旧 `UpdateAttrib` 直接返回（保留该格已有调色板组），草稿却写回房间调色板；
  2. 越界结构索引、元 tile 截断、列裁剪、`passable` 阈值与 `attr & 3` 掩码的变异抽验存活（测试未覆盖这些守卫）。
- 修复（`731cebc2`，父 `dbf124d6`）：`overlay_structure` 改 `palette: Option<u8>`，仅 `attr != room_palette` 时写 `attr & 3`；`empty_cells` 初始网格按旧 `InitTables` 填 tile 255、调色板组 `base_attr & 3`；删除冗余列守卫与未使用变量；新增 7 个回归测试（房 9 全网格调色板逐格对照旧核心 `room9_attrib_table` 实测 64 B 属性表、阈值 159/160、初始填充/调色板组、同调色板保持旧组、`attr & 3` 掩码、越界结构索引跳过后继续、元 tile 截断与整块列越界）；规格 §5 与计划 Task 3 文字同步旧核心语义（结构流直接按行头解析而非 `parse_structure`）。
- 独立 verifier `v-wp13-content` 复审 `731cebc2`：**VERDICT: pass（无阻断）**；变异抽验全部被捕获（同调色板写回、结构索引/元 tile `.get` 删除、`tile_passable` 160→161、`attr & 3` 删除、初始 `&3` 删除、填充 255→0 均变红）；房 9 属性表 64 B 与旧核心实测逐项一致（默认 palette 分布 {1:136, 3:768, 0:56}）。
- 读数：`cargo test -p game-rules-nes` 13 passed；`cargo test --workspace` 1583 passed（1576→1583 为 +7 回归测试）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0；dependency-direction crates=12 edges=17 path_edges=12 violations=0；rust_test_count 1583/基线 1583）；`layer-ledger` PASS（entries=12 crates=12 min_n_min=3）；`trace-diff` TOLERATED（已知 `l3-samus-move3`）。
- 非阻断记录：外层 `if column >= TILE_COLUMNS` 为防御性冗余（逐格越界检查已兜底）；裸 worktree 缺少未跟踪资产时门禁读数需注入主树只读资产；`baseline_history.jsonl` 保留 1576→1583 的真实演进记录。

## WP1.2（Task 4 标题 / 开始语义状态机）

### Task 4 `e83f1e7c`

- 独立 verifier `v-wp12-flow2` 复核：
  - 首轮（`80cf0aa8`）**VERDICT: fail**（唯一阻断 B1：提交误把计划 Task 6 Step 3 从未勾选改成已勾选；Task 4 代码/测试/基线/门禁均无阻断）。
  - 修复：Task 6 Step 3 改回 `[ ]`，amend 为 `e83f1e7c`；对 `e83f1e7c` 复审 **VERDICT: pass（无阻断）**。
- 读数：`cargo test -p game-rules-nes` 20 passed（flow 7 + content 13）；`cargo test --workspace` 1590 passed（+7 测试，基线 1583→1590）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058；dependency-direction crates=12 edges=17 path_edges=12 violations=0；rust_test_count 1590/1590；trace-diff 既有 TOLERATED `l3-samus-move3`）。
- 复核要点：相位常量 7/7/3/2/207 与 oracle f1..7…f312..350 对齐；下一 tick 前进/同 tick shortcut/StartTransition 2 tick/StartMenu 仅确认一次/PowerOn 忽略 START 均核对；7 项变异（INTRO_FADE 207→206、shortcut 延后、PowerOn shortcut、StartMenu 无 START、去沿判定、去 started latch、START_TRANSITION 2→1）全被测试捕获。
- 计划 Task 4 Steps 1–5 勾选（Step 4/5 在 verdict=pass 后记账）。

## WP1.3（Task 5 玩家移动 / 跳跃 / 射击语义与静态碰撞）

### Task 5 `31c368c2`（父 `b038434b`，`wp1-task5-draft`）

- 独立 verifier `v-wp13-player` 复核：
  - 首轮（`1810bcc8`）**VERDICT: fail**（4 个测试缺口：变高跳 `>=32` 阈值未钉住——既有测试因激活 tick 残留小数部跳过 32 且只比 `held_min < released_min`；未对齐像素不查撞测试使用 row23 可走房间无法区分是否查询；START/SELECT 不激活物理无测试；跑跳落地回 Running 无断言，测试名实不符）。非阻断：提交消息 tests 计数应为 player 11（workspace 1601 与 +11 对 allocations 一致）、Evidence 指向不存在的 `analysis/contract/s1-*` 帧读数（实际 A 级证据为 `analysis/contract/boot-title-start/oracle.jsonl` 108 帧平移与 `crates/game-core/src/samus/physics.rs:1748`）。
  - 修复（`31c368c2`，仅测试与基线变更，生产代码哈希不变）：补 `variable_jump_cuts_exactly_at_32_pixels_of_rise`（shoot@362 激活落地 → jump 900..=909 → f909 y=145 且 `jump_displacement==32` → f910 松开本 tick 不位移）、`start_and_select_do_not_activate_physics`、`unaligned_rise_pixel_does_not_query_collision`（row18 固实）、`unaligned_horizontal_pixels_do_not_query_collision`（col16/col14 固实），并把 `unaligned_fall_pixel_does_not_query_collision` 改为 row23/24 固实（y 落 177）、`running_jump_does_not_emit_jumped_and_lands_back_to_running` 改为 right 持续按住并在落地 tick f914 断言 `(y, action)==(177, Running)`；提交消息更正为 player 15 tests / workspace 1605，并改写 Evidence 指针。
  - 复审（`31c368c2`）**VERDICT: pass（无阻断）**：7 组变异全部命中（两处 `>=VARIABLE_JUMP_THRESHOLD`→`>`；向下循环+内部两门、向上循环+内部两门、左/右门分别拆；`has_control_input` 加 start/select；跑跳落地后强制 Standing 变红）。向上门是循环与 `check_move_up` 两道等价模 8 保护，任一层保留均满足“未对齐不查询”，属冗余保护非语义漏洞。
- 读数：`cargo test -p game-rules-nes` 35 passed（player 15）；`cargo test --workspace` 1605 passed / 1 ignored；基线 `rust_test_count` 1601→1605（+4；无回退，既有 crate 全部保持通过）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0；dependency-direction crates=12 edges=17 path_edges=12 violations=0；trace-diff 既有 TOLERATED `l3-samus-move3`）；`analysis/contract/boot-title-start/oracle.jsonl` f913 x=129、f918 x=134、f925 x=143、f927 x=145、f958 x=191、f960 x=194 经 108 帧平移对应 s1-walk f805/f810/f817/f819/f850/f852，与 `physics.rs:1748` `defer_if_load_consumed` 一致。
- 计划勾选：Task 5 Steps 1–5 已勾选（Step 4/5 在 verdict=pass 后记账）。
- 非阻断记录：`shoot` 松开后再次按下的重按沿缺测试；`player.rs:39 ANIM_SALTO=32` 与旧核心 `0x20 JumpFire`/旧 `Salto=0x0E` 有语义偏差且空中转向/动画门与旧 `handler.rs:152-174` 不完全一致（当前 `anim_reset` 私有未渲染，接入动画/渲染前修正或登记）；s1-walk 194 证据来自 boot-title-start oracle 108 帧平移而非直接 s1-walk 采集（Task 7 建正式 s1 场景后补直接采集闭合）；`gates/cli.py check` 12.8s 提示 `rust-tests`/`trace-diff` 未列入 `SLOW_GATES`。

### Task 6 `1a8ef01b`（父 `fcd3ea7e`，`wp1-task6-draft`）

- 实现：新增 `crates/game-rules-nes/src/sim.rs`（`Sim` 组合 `Mode`/`TitleFlow`/`Player`/`RoomLayout`，`new()->Option<Self>` 内容缺失返回 None；tick 顺序：pending 模式切换在 f351 发 `GameModeChanged{Game}` 且本 tick 跳过②③仍更新 `prev_held`/`tick_count`；Title 推进 `TitleFlow`，f350 StartGame 置 pending；Game 352..=361 递减 10 次且不建玩家，f362 建 `Player::new_ready()` 并启动 440 tick 开场锁 f362..=f801，f802 起 tick 玩家并映射 `PlayerEvent`→`GameEvent`；同 tick 事件由 `event_rank`+`push_event` 固定为 `[GameModeChanged, PlayerJumped, PlayerShot]`）。测试 7 个（全时间线/锁期轨迹/跳跃射击事件/无 START 等 TitleReady/同 tick 顺序/确定性）；`lib.rs` 导出 `sim`；计划 Task 6 Steps 1–3 勾选。
- 独立 verifier `v-wp12-sim`（独立 worktree，只读）**VERDICT: pass（无阻断）**：对照 `docs/spec/modern-kernel-foundation.md` §4.1–§4.5 与 `analysis/contract/boot-title-start/oracle.jsonl`（f351 唯一 `game_mode_changed`、f352..=361 无玩家、f362 health 768/pos 128,176、f400/f801 保持），实现与计划语义一致；测试真实驱动 `Sim::tick`。
- 变异敏感性（均在独立 worktree 副本执行并还原，主树未动）：f350 立刻切换、f351 多递减、切换延后 f352、过渡 10→9/11、开场锁 440→439/441、直接 push 绕顺序、rank 对调、`tick_count` 缺失、pending 提前 return 均被现有测试捕获（2–3 failed 或 1 failed）；**存活变异（非阻断盲点）**：`prev_held` 只在 player tick 更新/完全不更新在当前测试下 42 passed（探针显示真实影响：持续 START 跨 StartMenu 会误切模式；按住 jump 跨 f802 会误起跳），tick 内绕 `push_event` 直接 `events.push` 当前无同 tick 多类事件测试。
- 读数：`cargo test -p game-rules-nes` 42 passed（实查 content 13 + flow 7 + player 15 + sim 7；提交消息写的“content 12 + doc 1”有误，非阻断需知悉）；`cargo test --workspace` 1612 passed / 0 failed / 1 ignored；基线 `rust_test_count` 1605→1612（+7，无回退）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（SKIP=visual-diff/l4/proof-checks；TOLERATED=trace-diff 既有 l3-samus-move3 缓存 0 字节）；architecture strict_hits=0 legacy_hits=2058；dependency-direction violations=0。
- 非阻断记录：提交消息的测试分项与“f950 事件 tick y=176”表述不准确（当前 Sim 测试只在 f900 断言 y=176、f960 断言 177；s1-shoot f950 y=176 由规范 §4.3 与 Task 5 `player.rs` 测试及 verifier 独立探针确认，真实行为正确）；建议后续补 `prev_held` 在 title/switch/lock 每 tick 更新的测试、Sim::tick 层同 tick 多事件顺序测试、`Sim::new()` 缺内容返回 None 的直接测试；Task 7 注意 boot-title-start oracle f351 health=65535 与契约适配“缺失 player 投影 health=0”的差异（f352 起 oracle 为 0）。
- 计划勾选：Task 6 Steps 1–5 已勾（Step 4/5 在 verdict=pass 后记账）。

### Task 7 `6a6ecc25`（父 `348fcb8b`，`wp1-task7-draft`）

- 实现：新增 `crates/game-shell/game-shell-pc/src/modern.rs`（`buttons_from_pad`/`mode_name`/`health_raw` 两字节 BCD 300→768/`ModernObserver` create+observe+finish/`run_scripted_modern` 用 `Sim::new()`+`Script::pad_at` 逐帧驱动，场外帧跳过、仅接受 flow.mode/player.health/player.position_x/player.position_y 与 game_mode_changed/player_jumped/player_shot，否则显式报错）；`main.rs` 增 `--kernel legacy|modern`（缺省 legacy、非法值/无头外 modern 退 2、modern 拒绝 legacy 专用参数）并接入 modern 分支，legacy 路径不变；`contract.rs` `json_string`/`header_line` 提升 `pub(crate)`；`Cargo.toml` 加 game-rules-nes/game-render/game-render-nes/game-data 路径依赖；`run.py` `capture_impl_for`/`run_scenario` 增 `--kernel` 透传与 `--contract-shots`（未实现端处理，见非阻断）；`scenarios.json` 增 4 个 s1 场景（字段、checkpoints、事件严格按规格 §7.1，无 `world.room`/`room_entered`）与 `cases/s1-{title-start,walk,jump,shoot}.txt`；测试补 `inputs`/`run` 断言与 `modern.rs` 单测；基线 `rust_test_count` 1612→1616。
- 独立 verifier `v-wp12-modern`（独立 worktree `/tmp/v-wp12-modern`，只读）**VERDICT: pass（无阻断）**：实测 `cargo test --workspace` 1616 passed；`pytest tools/tests/test_contract_*.py` 99 passed；`run.py selftest` 98 passed/1 deselected；`run.py check` 9 字段/11 事件/16 场景；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；真实 FCEUX+impl 四场景 `--kernel modern --runs 1` 全部 `pass (match)` 且非空洞（f351 game_mode_changed、f362/p400 (128,176)、walk f805=(129,177)/f810/f900=(134,177)、jump f900 player_jumped{player_status:2}/f901 y=172/f920 y=147/f960 y=177、shoot f950 player_shot{}/f953/f960 y=177）；legacy capture-impl boot-title-start 1610 帧不变；健康值 BCD 独立取证（oracle raw f362 0x0106=0/0x0107=3→768）；不支持字段/事件显式退 2。
- 变异抽验（独立 worktree 执行并还原）：翻转 buttons 位单测漏检但 s1-walk compare 捕获；health_raw 直返被单测+compare 捕获；header emitter 改错被单测捕获但 compare 仍 pass（缺口）；jump data 改错单测漏检、compare 捕获；移除不支持字段校验后 capture-impl 静默丢字段（缺口，全部仅测试缺口，无生产逻辑错误）。
- 非阻断记录：`--contract-shots` 已在 run.py 暴露透传但 shell main 尚未解析（Task 9 才写截图，按阶段划分非阻断；Task 9 前需显式处理或避免误用）；`main.rs` 在 modern 分支前无条件 `pack::init_from_env()`/`CoreDriver::new()`（modern 不 tick 旧 driver、无行为分叉，属顺序债务）；测试假绿风险（`buttons_from_pad_maps_all_bits` 只测全位置位、modern 单测遇缺资产静默早退、缺 health/jump/shoot/不支持字段拒绝单测）；compare 不检查 header emitter；`scenarios.json` 既有 12 场景顺序重排产生 diff 噪声。
- 计划勾选：Task 7 Steps 1–6 已勾（Step 5/6 在 verdict=pass 后记账）；下一步 Task 8（四场景 `--kernel modern --runs 3` 全绿与 WP1.2/WP1.3 收口复核）。

## WP1.2/WP1.3 收口（Task 8 契约 T2 全绿）

### Task 8 读数（HEAD `25e7b07e` + 待复核工作树；Step 1–5 完成）

- Step 1 重采 oracle（`capture-oracle`）：`s1-title-start` 400 帧、`s1-walk` 900 帧、`s1-jump` 960 帧、`s1-shoot` 960 帧；`schema.validate_stream` 对四条流均 `errs=[]`、0 错误。
- Step 2 四场景 `run.py run <id> --kernel modern --runs 3` 全部 `status=pass result=match`（每侧 3 次流 sha256 全同、无 not_covered/error/diverge）；读数（规范流 sha256 `schema.stream_sha256`，与 report `runs` 一致）：

| id | frames (oracle/impl) | oracle stream sha256 | impl stream sha256 |
|---|---|---|---|
| s1-title-start | 400 / 400 | `1d68ea71ad9be865475d9943462051d98427a1be1492d0b375048563c93b47dc` | `51b9bfda98c859c56855170b5bfd5081f76ad2a1ad45971c930c34bdac437530` |
| s1-walk | 900 / 900 | `416a5e8e771de621252dd177d9dfd6f1629d14d3d5d4e4e07277b345e3a2dabb` | `cbfbc2d81349c88128c7fec3cee6a1faa8b65f0720eea80ad81db47674116232` |
| s1-jump | 960 / 960 | `6c9f4659de41fcca822c29620565c5fd740995902e18a8ddfb67bf6c444d4016` | `86b64b3f91b1815743c720a4341ad0ada51f7c3794ec8bb733e441a3d5c3dd94` |
| s1-shoot | 960 / 960 | `526f88c98cd33a45347ae9f38e22f686b8c50a4984146ff3d40a1563be1dd2bf` | `50053ae3a695d990705cc2c54fe69de246074f220f0cb5c3174eb7f976dbd1d7` |

> 【2026-12-18 更新（阶段 2 S1 Task 7）】`mapping_version` 更新为 `13ae7d54c568a44201b6217d56cca9ab73206e1d89a4c4557aedc9d609d63db6` 后，四个 s1 场景 oracle 已重采且 body 逐字节不变（仅 header 变），跑 `run.py run <id> --kernel modern --runs 3` 均 `pass (match)`（每侧 3 次唯一 sha）；上表为旧 mapping 历史值保留，新流 sha：

| id | 新 oracle 流 sha256 | 新 modern impl 流 sha256（mapping_version 变） |
|---|---|---|
| s1-title-start | `24194bb4eca7d2361d2714052115e8f40d45ff1a17d00c0ca1b30930667054d8` | `3f4d9910b0ab5bd635f5f57e1aa3c4f2439cbe8038afb299b8e8d827ffcad137` |
| s1-walk | `248d474d8bde60afc8f81d4a88216c37f53e20a36d913bbfec30b00f14994277` | `af040a6624bd2d03dd2b3f056e3bc0234035ba6e9b7f7ff778c6dd3240db4783` |
| s1-jump | `fba05e31ee76c254727156ff3c25d6bbbb6d26552ee4a48bc003f54392780672` | `6942ca4e6bf07b6f9fdd728cce206717f5190b17faf67a93f9ab05b79949298d` |
| s1-shoot | `c9989dc298c6f33f784787b99d68f5ef16a202bfe51d1a438bb1bd19a33f7ddb` | `db0ce96965bc73c4a6183a68e27aebc57ccca1619d1511ebb9737ff5acf5adbd` |

- 检查点值核对（非空洞）：`s1-title-start` f100/300/350 title (0,0)、f362/400 game (128,176)；`s1-walk` f362/400 health=768 (128,176)、f805=(129,177)、f810/f900=(134,177)；`s1-jump` f900 事件 `player_jumped{player_status:2}` 且 pos=(128,176)、f901 y=172、f920 y=147、f960=(128,177)；`s1-shoot` f950 事件 `player_shot{}`、f950 y=176、f953/f960 y=177；四场景 f351 均 `game_mode_changed{mode:game}`；无 `world.room`/`room_entered` 观测。Step 2 无首分歧需修正（未改比较器/场景/旧路径）。
- Step 3 旧内核回归（`--kernel legacy --runs 1 --out-root /tmp/s1-legacy`）：`s1-title-start`、`s1-jump`、`s1-shoot` 为 `pass (match)`；`s1-walk` 为 `fail (diverge) state_mismatch player.position_x f810 expected 134 actual 137`。独立证据：`348fcb8b`（Task 7 前）二进制在同场景同 sched 下输出的 impl JSONL 与当前 `--kernel legacy` 输出文件 sha256 完全相同（`110f4916ded8683db1e6351f6f2ad6e96dedac8d26056bf425c5a6f3134fe03b`），且 Task 7 diff 只新增 `--kernel` 解析/现代分支、不改 legacy tick 语义 → legacy s1-walk 偏差为旧核心既有读数，非 Task 7/8 引入；modern 与 oracle 对齐（134）。旧核心冻结，不修，结论登记为既有偏差。
- Step 5：`cargo test --workspace` 1616 passed / 1 ignored（基线 1616 不变）；`pytest tools/tests/test_contract_*.py` 99 passed；`run.py selftest` 98 passed / 1 deselected；`run.py check` 通过（9 字段/11 事件/16 场景/0 容差）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`cargo fmt --check -p game-domain -p game-rules-nes -p game-render` 通过、新文件 `modern.rs` rustfmt 通过（本步仅做新 crate/新代码格式化：`game-domain/{input,room}.rs`、`game-render/src/lib.rs`、`game-rules-nes/src/{content,flow,player,sim}.rs`、`modern.rs`，不改旧代码；旧 `game-core` 等既有 fmt 差异不处理）。
- 独立复核（Step 6，`v-wp12-s1`，独立 worktree `/tmp/v-wp12-s1` @ `25e7b07e` + `/tmp/task8-working.patch`；只读，2026-12-17）：**VERDICT: pass，无阻断**。独立重采 oracle 四场景（`validate_stream` 0 错、帧数 400/900/960/960、oracle shas 与 findings 一致）；独立跑 `run.py run <id> --kernel modern --runs 3` 四场景全 `pass/match`、`first_divergence=None`、每侧 3 跑唯一 sha 与 findings impl shas 一致；独立打印检查点值与事件非空洞；legacy 回归 title/jump/shoot match、walk f810 x=137（以 `348fcb8b` 二进制复现 `110f4916…`，与当前 legacy 一致，Task 7 diff 不改 legacy tick）；workspace 1616 passed/1 ignored、pytest 99、selftest 98/1、run.py check、gates check PASS=26/FAIL=0/SKIP=3/TOLERATED=1、architecture strict=0；确认 8 个 `.rs` 改动均为纯 rustfmt、无比较器/场景/oracle/阈值/测试删除；错误路径（非法 kernel/非 headless/legacy-only 参数/缺 sched/未知字段事件/`--contract-shots`）均 rc=2 显式报错；变异抽验（mode_name Game→title、health_raw 非 BCD、A/B 位交换、锁 440→439、删 prev_held 更新）均被单测+契约/契约层至少一层捕获。非阻断：Task 8 Files 列表可补全实际格式化的新 crate 文件；`--contract-shots` 未实现但 run.py 透传时 rc=2 显式报错（Task 9 范围，验收命令暂勿用）；modern 单测缺资产静默早退；compare 不校验 header emitter；`buttons_from_pad`/`prev_held` 单测盲点由契约对比兜底；main.rs 先无条件 init pack/CoreDriver；Task 5/6 遗留记录债。WP1.2（开机/标题/开始）与 WP1.3（第一房间移动/跳跃/射击 + T2 全绿）**均可判完成**（复核记录随 Task 8 提交入库；完成闭环需 Step 7 提交）。

### Task 9（WP1.4 中性场景 → 保真呈现后端；`117507a9`，父 `1a1a57a7`，`wp1-task9-draft`）

- 实现：
  - 新增 `crates/game-render-nes/src/present.rs`：`NesRenderer::new()` 只读 `game-data::assets` 的 `gfx_info`/`parse_gfx_info`/`gfx_block` 装载 `SAMUS(0)` + Brinstar 六块 gfx 到 8KB CHR；`impl Renderer` 输出 256×240 RGB（backdrop 铺底、32×30 背景瓦片 2bpp→索引（0 透明留底）、4 组背景色；8×16 精灵双瓦片、flip_h/flip_v、`priority=true` 覆盖不透明背景/`false` 仅画透明底、越界安全）；`brinstar_room_palette()` 解码 `palette_stream(1,0)`（Brinstar 区域 bank1 首项；`PALETTE_ENTRIES` bank0=标题 19 项、bank1–5=区域 28 项）经 `parse_vram_struct` 读 `$3F00-$3F1F` 32 B → `NES_PALETTE[raw&0x3F]` 得 4×4 背景/精灵色 + backdrop。11 lib 单测（空场景、单瓦片、调色板、翻转、priority、确定性/资产门）；`game-render` 本次仅新增 `pub use game_domain::TileRef`，未新增测试。因架构门禁（`modern.rs` 属存量目录新增命中 `0x003F`/`ppu`/`vram`）而把调色板解码移入新的 `game-render-nes`（门禁豁免目录），`modern.rs` 只调 `brinstar_room_palette()`。
  - `crates/game-render-nes/Cargo.toml` 增 `game-render` 依赖；`lib.rs` 导出 `present`；`game-render/src/lib.rs` `pub use game_domain::TileRef`；`crates/game-domain/src/room.rs` `RoomLayout` 增 `pub palette: u8`（`content.rs` 填 `room_palette`，即未掩码的 `base_attr`；消费方按低 2 位取背景属性组；`player.rs` 测试字面量补 `palette: 0`）。
  - `crates/game-shell/game-shell-pc/src/contract.rs`：`ScenarioSpec` 增 `pub checkpoints: Vec<u32>`（`load_scenario` 解析：非数组/非负整数错误；现有 spec 字面量补空/值，新增非法 checkpoints 拒绝测试）。
  - `modern.rs`：`ModernObserver` 增 `shots_dir: Option<PathBuf>`；`create(..., shots_dir: Option<&Path>)`；`observe` 在 `local_frame == spec.checkpoints` 时用 `NesRenderer::new()`+`build_scene(sim)` 渲染写 `<dir>/<id>-f<frame>.rgb`（256×240×3；`NesRenderer` None→io::Error，不从 shell 静默退）；`build_scene(sim)->Scene`（`RoomLayout`→`TileGrid`；调色板取 `brinstar_room_palette()`；有 Player 时加 `Sprite{x, y, tile:0, palette:0, priority:false}`；标题期无玩家精灵、背景语义场景）；新增 2 测试（room grid/player sprite；shots 仅 checkpoints 写、字节确定性）。
  - `main.rs`：解析 `--contract-shots DIR`（help 已列）；仅 `--kernel modern` 且同时 `--contract-observe`+`--contract-out` 允许，否则退 2；传入 `ModernObserver::create`；缺省/legacy 不写截图。
- 读数：`cargo test --workspace` **1622 passed / 0 failed / 1 ignored**（+6；基线 `rust_test_count` 1616→1622，reason 已落 `baseline_history.jsonl`）；`cargo test -p game-render-nes --lib` 11 passed；`pytest tools/tests/test_contract_*.py` 99 passed；`run.py selftest` 98 passed / 1 deselected；`run.py check` 通过（9 字段/11 事件/16 场景/0 容差）；`gates/cli.py l4` **PASS** 172 格（match 21 / diff 151 / blocked 0，与阶段 0 一致、无回退）；`gates/cli.py all` 输出 `SUMMARY: PASS=26 FAIL=0 SKIP=3 TOLERATED=1`，**退出码 1**（唯一失败为既有 SELFTEST 172/173 `T1⑥` 的 `0xCB96` sidecar；含既存 TOLERATED `trace-diff` `l3-samus-move3` 缓存 0 字节）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1。
- 截图诊断（4 场景 `run.py run <id> --kernel modern --runs 1 --contract-shots analysis/contract/shots/<id>` 全部 `pass (match)`；每文件 184320 B = 256×240×3；同输入两次截图字节一致）：

| 场景 | 检查点帧 sha256 |
|---|---|
| s1-title-start | f100/f300/f350 `0e1ccbdaa5395774669533e4c7457fe975f8c8819b5d6b3377c7b02cfaaa165a`；f362/f400 `ee9f7af6503a7a8faffbd6458b7d9ed4b8c9ae22edfa9f80052f556c49b4f28e` |
| s1-walk | f362/f400/f800 `ee9f7af6503a7a8faffbd6458b7d9ed4b8c9ae22edfa9f80052f556c49b4f28e`；f810/f900 `b4abb58ccd7b0789237c562bdfab7b23ad4a63890bff4e840315c204657b29ef` |
| s1-jump | f362/f400/f900 `ee9f7af6…`；f901 `55e3c352f728447d1df044a17994ffc383d5fd43cd8aaed88587fb3f941825c2`；f920 `8125a3ad950a65f367092795d06b292b81065b599d1d215495c5afe72be3e962`；f960 `8298b8dbf0cbb04e9e644c0f9ea9e6f9b630c8f8597394edff95b90807b03866` |
| s1-shoot | f362/f400/f950 `ee9f7af6…`；f960 `8298b8db…` |

  - 像素非空洞说明：标题期（无玩家）三帧同图、f362 起玩家占位可见；walk f810 相对 f800 右移 6px 图像变化；jump f901/f920 空中 y 不同图像变化；shoot f960 回到地面 (128,177) 与 jump f960 同图（`8298b8db…`）；同输入重复执行截图 sha 一致（确定性）。初版未加载 `SAMUS` gfx 致 tile 0 全空、所有帧同 sha `0e1ccbda…`，加载 gfx id0（dest 0x0000，size 0x09a0）后修复（A 级调试记录）。
- 独立复核（Step 5，`v-wp14`，独立 worktree `/tmp/v-wp14` @ `117507a9`；只读，2026-12-17）：**VERDICT: pass，无阻断**。独立重跑：`cargo test --workspace` 1622 passed/1 ignored；`cargo test -p game-render-nes --lib` 11 passed；`pytest tools/tests/test_contract_*.py` 99 passed；`run.py selftest` 98 passed/1 deselected；`run.py check` PASS；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture strict=0/legacy=2058/baseline=684/allowlist=0、no-env-hooks PASS）；`gates/cli.py l4` PASS 172 格（match 21 / diff 151 / blocked 0）；`gates/cli.py all` SUMMARY 同上但退出码 1（既有 SELFTEST 失败，见上）。独立复算 4 场景 20 张截图：全 184320 B，sha 与本节表格逐项一致；同输入两次标题帧字节一致；不传 `--contract-shots`/legacy 产生 0 个 `.rgb`；标题帧 4 色/游戏帧 7 色，f350→f362 差异 bbox (128,177)-(135,191)、f800→f810 bbox (128,177)-(141,192)、f900→f901 y=173-191（84 px）、f901→f920 y=148-187（110 px）、f950→f960 40 px 差异、无全黑/全同色；独立解码 `palette_stream(1,0)` 为 `3f 00 20` + 32 B（`0f 22 12 1c 0f 22 12 1c 0f 27 11 07 … 0f 15 21 38`）与截图颜色吻合；gfx 条目 0/3/4/5/6/22/25 dest 为 0x0/0x1000/0x1200/0x1800/0xc00/0x1fc0/0xfc0。变异：瓦片位序/flip/priority/checkpoint 恒真被单测捕获；调色板改 `(0,0)` 或移除 `SAMUS` 装载单测与契约均不捕获（仍 pass，仅截图 sha 变为 `c69e56ae…`/`88cd0e28…`/`0e1ccbda…`）；关闭 main 拒绝块无测试捕获。
- `v-wp14` 非阻断项（已记录，复核通过后未改代码，留待后续）：1) 与真实资产绑定的渲染路径无回归保护（`asset_backed_renderer_*` 只断长度/确定性；`present.rs` 注释 `2KB CHR 模式表` 实为 8KB、`形表` 错字）；2) `--contract-shots` 缺值/空串时静默忽略（缺值 rc0 不写；空串 rc0 写 cwd 游离文件；`main.rs:120`）；3) checkpoint 解析缺非数组/负/浮点/>u32/重复用例，main 拒绝块无测试；4) `build_scene` 调色板失败 `unwrap_or` 静默回退黑色（`modern.rs:250-255`）；5) findings 两处表述已据此更正；6) `main.rs:261` 新增长行未 rustfmt（`cargo fmt --check -p game-shell-pc` 报该行）；7) `RoomLayout.palette` 暂无消费者。
- 计划勾选：Task 9 Steps 1–6 全部完成（Step 5/6 于复核 pass 后记账）。

---

## 阶段 1 收口与出口验收（Task 10 / WP1.5，2026-12-17）

### 各工作包独立复核 verdict

| 工作包 | 任务 / 提交 | 独立 verifier | verdict | 记录位置 |
|---|---|---|---|---|
| WP1.1 新内核骨架与边界门禁 | Task 1 `574148e7`；Task 2 `607c3d05` | `v-wp1-gate`、`v-wp11` | pass（无阻断） | 本文件 WP1.1 节 |
| WP1.2 开机/标题/开始流程 | Task 4 `e83f1e7c`；Task 7 `6a6ecc25` | `v-wp12-flow2`、`v-wp12-modern` | pass（`v-wp12-flow2` 首轮 fail、修复复审 pass；无阻断） | 本文件 Task 4/Task 7 节 |
| WP1.3 第一房间玩家动作 | Task 3 `731cebc2`；Task 5 `31c368c2`；Task 6 `1a8ef01b` | `v-wp13-content`、`v-wp13-player`、`v-wp12-sim` | pass（`content`/`player` 首轮 fail、修复复审 pass；无阻断） | 本文件 Task 3/Task 5/Task 6 节 |
| WP1.2/WP1.3 契约收口 | Task 8 `1a1a57a7` | `v-wp12-s1` | pass（无阻断） | 本文件 Task 8 节 |
| WP1.4 保真呈现后端 | Task 9 `117507a9`；收口 `2b73e6b2` | `v-wp14` | pass（无阻断；8 项非阻断已记录） | 本文件 Task 9 节 |
| WP1.5 阶段 1 出口 | Task 10（本文件/账本/规划/规格更新） | `v-stage1-exit` | pass（无阻断；非阻断建议已登记） | 本文件「出口独立复核」节 |

### 出口验收读数（2026-12-17；HEAD `2b73e6b2` + Task 10 文档改动）

- `cargo test --workspace` → **1622 passed / 0 failed / 1 ignored**（基线 `rust_test_count=1622`）。
- `python3 -m pytest tools/tests/test_contract_*.py -q` → **99 passed**；`python3 tools/contract/run.py selftest` → **98 passed, 1 deselected**；`python3 tools/contract/run.py check` → 通过（9 字段 / 11 事件 / 16 场景 / 0 容差，`mapping_version=4435802f751d542220d9876af78afad1a6c639dcc5443d2bfb5cd111e809e394`）。
- 4 个 `s1-*` 场景 `python3 tools/contract/run.py run <id> --kernel modern --runs 3` 全部 `pass (match)`、`first_divergence=None`、`not_covered=[]`；每侧 3 次运行唯一流 sha256：

| 场景 | oracle 流 sha256 | impl 流 sha256 |
|---|---|---|
| s1-title-start（400 帧） | `1d68ea71ad9be865475d9943462051d98427a1be1492d0b375048563c93b47dc` | `51b9bfda98c859c56855170b5bfd5081f76ad2a1ad45971c930c34bdac437530` |
| s1-walk（900 帧） | `416a5e8e771de621252dd177d9dfd6f1629d14d3d5d4e4e07277b345e3a2dabb` | `cbfbc2d81349c88128c7fec3cee6a1faa8b65f0720eea80ad81db47674116232` |
| s1-jump（960 帧） | `6c9f4659de41fcca822c29620565c5fd740995902e18a8ddfb67bf6c444d4016` | `86b64b3f91b1815743c720a4341ad0ada51f7c3794ec8bb733e441a3d5c3dd94` |
| s1-shoot（960 帧） | `526f88c98cd33a45347ae9f38e22f686b8c50a4984146ff3d40a1563be1dd2bf` | `50053ae3a695d990705cc2c54fe69de246074f220f0cb5c3174eb7f976dbd1d7` |

> 【2026-12-18 更新】上表为旧 `mapping_version=4435802f…` 历史流 sha；阶段 2 S1 Task 7 新 `mapping_version=13ae7d54…` 的重采 oracle / modern impl 流 sha 与回归读数见本文件「WP1.2/WP1.3 收口（Task 8 契约 T2 全绿）」表下的更新注记（body 逐字节不变，仅 header 变，结果仍全 match）。

- `python3 gates/cli.py check` → **PASS=26 FAIL=0 SKIP=3 TOLERATED=1**（无静默 SKIP；`architecture-boundary` strict=0/legacy=2058/baseline=684/allowlist=0；`dependency-direction` violations=0；`rust-tests` 1622=基线 1622；`no-env-hooks` PASS；`l4`/`visual-diff` 为慢层显式 SKIP）。
- `python3 gates/cli.py l4` → **PASS**：172 格（match 21 / diff 151 / blocked 0），与阶段 0 相同、无回退。
- `python3 gates/cli.py all` → SUMMARY 同上，**退出码 1**；唯一失败为既有 SELFTEST `T1⑥ 真仓库现态`（14 个 sidecar 中 `0xCB96` 不在触达清单、`0xCBAC` 条目陈旧；既有项，本次未改 `analysis/`）；TOLERATED 为既有 `trace-diff`/`l3-samus-move3` 缓存 0 字节。如实记录，不掩盖。
- 缺省 legacy 回归：对 11 个既有 T2 场景以 `run.py run <id> --kernel legacy --runs 1 --skip-oracle --build 0bc53ecb` 复跑，`status`/首分歧/`not_covered` 与 `docs/findings/presentation-contract-baseline.md` §2 逐项一致，且 oracle/impl 流 sha256 与该报告 §2.1 表逐字相同；`t1-any-6725m` legacy `--runs 1 --skip-oracle` 实测 `diverge`（首分歧 `game_mode_changed@18`；阶段 0 未跑 T1 impl，非回归）。
- 截图诊断：见 Task 9 节（20 张 184320 B，sha 已由 `v-wp14` 独立复算一致）。
- 门禁/基线：`rust_test_count` 基线 1622；architecture legacy 快照 2058 命中 / 基线 684 / 白名单 0；无新白名单或阈值放宽。

### 非阻断与遗留（如实登记）

- 阶段 1 未替代范围见 `docs/design/legacy-retirement-ledger.md` §9.2（滚动/相机/房间切换/门/电梯、敌人/伤害/死亡/道具、音频、密码/Continue/结局、弹体飞行、HUD/标题完整图形、T1 整片通关）；默认路径仍为 `--kernel legacy`。
- T1 any%：阶段 0 遗留的 oracle 输入路径可运行但未达结局（`ending_reached=0`），未纳入阶段 1 验收，登记缺口。
- `v-wp14` 非阻断 8 项（Task 9 节）：资产绑定渲染路径测试盲区（删 `SAMUS` 装载/调色板 bank 写错时单测与契约均不捕获）、`--contract-shots` 缺值/空串时静默忽略、`checkpoints` 解析与 main 拒绝路径测试不足、`build_scene` 调色板失败静默回退、`RoomLayout.palette` 暂无消费者、`main.rs:261` 新增长行未 rustfmt、注释细节。复核通过后未改代码，留待后续处理。
- `v-wp12-modern` 非阻断（Task 7 节）：`main.rs` 在 modern 分支前无条件 `pack::init_from_env()`/`CoreDriver::new()`（modern 不 tick 旧 driver，无行为分叉，属顺序债务）；compare 不校验 header emitter；`buttons_from_pad`/`prev_held` 单测盲点由契约对比兜底。
- 既有环境项：`gates/cli.py all` 的 SELFTEST `T1⑥` 失败与 TOLERATED `trace-diff` 均为阶段 1 前既有；`cargo fmt --check` 全仓受既有旧代码阻断（只格式化新 crate/新代码，记录于 Task 8/9 节）。
- 阶段 1 出口独立复核：**已通过**（`v-stage1-exit`，见下节）。

### 出口独立复核（`v-stage1-exit`，Task 10 Step 4，2026-12-17）

- 对象：提交 `9c0eb2e2`（父 `2b73e6b2`），独立 worktree `/tmp/v-stage1-exit`（只读；忽略路径链入 `rom/`、`assets/`、`movies/`）。复核期间只读访问主仓库，未修改被跟踪文件。
- **VERDICT: pass，无阻断**。逐条独立核验（不复述文档）：
  - 提交完整性：10 个实现/复核提交（574148e7、607c3d05、731cebc2、e83f1e7c、31c368c2、1a8ef01b、6a6ecc25、1a1a57a7、117507a9、2b73e6b2）均为 9c0eb2e2 祖先；`git show --stat 9c0eb2e2` 仅 5 个文档（+94/-5）；草稿对象存在；文档任务序号、退役账本 §9.1–§9.3、规格 §10、规划 §4.1 与提交/代码一致；Task 10 Steps 1–3 已勾、4–5 未勾，findings 中未提前写成已通过。
  - 测试/契约：`cargo test --workspace` **1622 passed / 0 failed / 1 ignored**；`pytest tools/tests/test_contract_*.py` **99 passed**；`run.py selftest` **98 passed / 1 deselected**；`run.py check` RC=0（9 字段 / 11 事件 / 16 场景 / 0 容差；mapping_version=`4435802f…e394`）。
  - s1 四场景：独立重采 oracle 后运行 `run.py run <id> --kernel modern --runs 3`（默认 build，约 3m0.7s）全 `pass (match)`、`first_divergence=None`、`not_covered=[]`，每侧 3 次唯一流 sha 与对外表格逐字一致（oracle/impl：title `1d68ea71…`/`51b9bfda…`；walk `416a5e8e…`/`cbfbc2d8…`；jump `6c9f4659…`/`86b64b3f…`；shoot `526f88c9…`/`50053ae3…`）；实读双侧流核验检查点：title f100/300/350 title (0,0)、f351 `game_mode_changed{mode:game}`、f362/400 (128,176)；walk f805 (129,177)、f810/f900 (134,177)；jump f900 `player_jumped{player_status:2}` y=176、f901 (128,172)、f920 (128,147)、f960 (128,177)；shoot f950 `player_shot{}` y=176、f953/f960 (128,177)。
  - 截图诊断：20 张 `.rgb` 均 184320 B，sha 独立复算与 Task 9 表一致；title 重跑 5 张逐字节相同；独立像素差异（非空洞）：title f100/f350 0 px，f350→f362 55 px，walk f800→f810 107 px，jump f920→f960 108 px，shoot f950→f960 40 px；标题帧 4 色、游戏帧 7 色。
  - 门禁：`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`rust-tests` 1622=基线；`architecture-boundary` strict=0/legacy=2058/baseline=684/allowlist=0；`dependency-direction` violations=0；`no-env-hooks` PASS；`l4` PASS 172 格（match 21 / diff 151 / blocked 0，与阶段 0 相同）；`all` RC=1，唯一失败既有 SELFTEST `T1⑥`（14 条 `0xCB96` + `0xCBAC` 条目陈旧；主树 `shots_rust/matrix.json` 早于阶段 1，阶段 1 未改门禁判定逻辑/game-core ⇒ 非本次引入）；TOLERATED `trace-diff`/`l3-samus-move3` 既有。全仓 `cargo fmt --check` 既有旧文件阻断已披露；新 crate 与 present.rs/modern.rs 检查通过。
  - legacy 缺省：新采/复用 oracle 复跑 11 个既有 T2 场景（`--kernel legacy --runs 1 --build 0bc53ecb`，约 4m49.6s），status/首分歧/not_covered 与 22 条流 sha 与阶段 0 基线报告逐项一致；`t1-any-6725m` legacy `diverge` 首分歧 `event_mismatch game_mode_changed@18`（oracle 5 事件帧 `[5998,9072,14156,17549,25571]` vs impl `[18,4432,…]`），阶段 0 未跑 T1 impl，非回归；legacy 路径代码未变。
  - 过程真实性：各 WP verdict 与首轮 fail→修复→复审记录、提交正文一致；未实现范围（滚动/房间切换/敌人/音频/密码/Continue/结局/T1 等）在规格 §10、账本 §9.2、规划 §4.1、findings 中明确声明；反例抽查（给 s1-title-start 增加 checkpoint=1 后运行 → `diverge state_mismatch player.position_x@1 expected 255 actual 0`）证明比较器/检查点非恒绿。
- 非阻断建议（登记，不阻断出口；后续处理）：
  1) 已在本节改正的笔误：原 line 88「2016-12-17」→「2026-12-17」；
  2) verifier 命名历史差异：计划 Task 4 Step 4 写 `v-wp12-flow`，findings/规划用 `v-wp12-flow2`（建议后续统一命名）；
  3) T1⑥ 既有失败描述已补 `0xCBAC` 陈旧条目；
  4) 流程建议：规格/规划状态行「已完成」与 Task 10 的 Step 4–5 勾选/verdict 记录宜在同一次收口提交后一起生效，避免出现「待复核」与「已完成」并存的状态窗口；
  5) `main.rs` 文档行号 `:261` 与实际新增长行（~258/262）略有偏差；modern 分支前仍无条件构造旧 `CoreDriver`/资产包（不 tick，属顺序债务，已披露）；
  6) `s1-walk` f351 `player.health` oracle=65535 vs impl=0 的非 checkpoint 差异已由 `v-wp12-sim` 记录，建议后续切片保持记录。
- 未执行项（非阻断，原因如 verifier 报告）：`gates/cli.py visual`/`check --full`（非阶段 1 出口要求）；生产代码变异测试（只读约束，替代以反例+单测审阅+像素差异实测）；T1 oracle 未重采（使用主树既有 oracle.jsonl 并核对 input sha/事件计数；`--skip-oracle`）。

