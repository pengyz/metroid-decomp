# 阶段 1 现代内核第一竖切：读数与复核记录

各工作包/任务完成后由独立 verifier 以证伪立场复核；只有 verdict=pass 才视为步骤完成（AGENTS §5、阶段 1 计划 Global Constraints）。

## WP1.1（Task 1 `architecture-boundary` 门禁 + Task 2 领域/呈现值对象）

### Task 1 `574148e7`（门禁单独提交）

- 独立 verifier `v-wp1-gate` 复核：**VERDICT: pass（无阻断）**。
- 读数：`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`architecture-boundary` PASS（strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0）；`dependency-direction` PASS（crates=12 edges=17 path_edges=12 violations=0 unknown_crates=0 manifest_errors=0）；`python3 -m pytest tools/tests/test_architecture_boundary.py -q` 7 passed；`cargo test -p game-domain` 16 passed；`gates/cli.py report-only --gate dependency-direction` PASS。
- 证据锚：基线 `data/status/architecture_boundary_legacy_baseline.json` 为 2026-12-16 快照（684 条 / 2058 次），`data/status/architecture_boundary_allowlist.json` 初始为空；`gates/cli.py` 依赖表/子表解析修改、`gates/README.md` 门禁清单同步；`crates/game-domain/src/world.rs` `0xFFFF`→`u16::MAX`。
- 非阻断记录（后续随任务需要处理）：`DEP_FORBIDDEN["game-present-nes"]` 未反向禁止 game-sim/game-tools/pack-tool；禁用标识符按 token 子串匹配有误报风险；白名单 schema 校验较宽；`write_baseline` 的 snapshot 写死；基线未校验路径落在 `LEGACY_DIRS`；schema 测试缺白名单豁免 strict 与全覆盖依赖方向验证。

### Task 2 `607c3d05`（领域/呈现值对象 + `game-sim` 骨架）

- 独立 verifier `v-wp11` 复核：**VERDICT: pass（无阻断）**（Task 1 + Task 2 同批 WP1.1 复核）。
- 读数：`cargo test -p game-domain` 20 passed、`-p game-present` 2 passed、`-p game-sim` 0 passed；`cargo test --workspace` 1570 passed（基线 1570；1564→1570 留痕于 `baseline_history.jsonl`）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`layer-ledger` PASS（entries=12 crates=12 min_n_min=3）；`architecture-boundary` strict_hits=0、`dependency-direction` violations=0。
- 验证要点：`game-domain` 零依赖；`game-present` 只依赖 `game-domain`；`game-sim` 只依赖 `game-domain`+`game-data`；strict 目录零 NES 概念命中（变异 `vram` 标识符命中、新 crate 加 `game-core` 依赖、present 引后端均被门禁/测试捕获）；`RoomLayout::cell` 越界返回 None、`is_passable` 越界 false；`Buttons::none` 无按键。
- 计划勾选：Task 1 Steps 1–8、Task 2 Steps 1–6 已勾选（Step 5/6 在 verdict=pass 后记账）。

## WP1.3 Task 3 `731cebc2`（`game-sim` 房间内容加载器）

- 独立 verifier `v-wp13-content` 首轮对草稿 `3a9eac96` 判 **fail**（2 阻断）：
  1. 调色板属性语义与旧核心不符：`attr == room_palette` 时应按旧 `UpdateAttrib` 直接返回（保留该格已有调色板组），草稿却写回房间调色板；
  2. 越界结构索引、元 tile 截断、列裁剪、`passable` 阈值与 `attr & 3` 掩码的变异抽验存活（测试未覆盖这些守卫）。
- 修复（`731cebc2`，父 `dbf124d6`）：`overlay_structure` 改 `palette: Option<u8>`，仅 `attr != room_palette` 时写 `attr & 3`；`empty_cells` 初始网格按旧 `InitTables` 填 tile 255、调色板组 `base_attr & 3`；删除冗余列守卫与未使用变量；新增 7 个回归测试（房 9 全网格调色板逐格对照旧核心 `room9_attrib_table` 实测 64 B 属性表、阈值 159/160、初始填充/调色板组、同调色板保持旧组、`attr & 3` 掩码、越界结构索引跳过后继续、元 tile 截断与整块列越界）；规格 §5 与计划 Task 3 文字同步旧核心语义（结构流直接按行头解析而非 `parse_structure`）。
- 独立 verifier `v-wp13-content` 复审 `731cebc2`：**VERDICT: pass（无阻断）**；变异抽验全部被捕获（同调色板写回、结构索引/元 tile `.get` 删除、`tile_passable` 160→161、`attr & 3` 删除、初始 `&3` 删除、填充 255→0 均变红）；房 9 属性表 64 B 与旧核心实测逐项一致（默认 palette 分布 {1:136, 3:768, 0:56}）。
- 读数：`cargo test -p game-sim` 13 passed；`cargo test --workspace` 1583 passed（1576→1583 为 +7 回归测试）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0；dependency-direction crates=12 edges=17 path_edges=12 violations=0；rust_test_count 1583/基线 1583）；`layer-ledger` PASS（entries=12 crates=12 min_n_min=3）；`trace-diff` TOLERATED（已知 `l3-samus-move3`）。
- 非阻断记录：外层 `if column >= TILE_COLUMNS` 为防御性冗余（逐格越界检查已兜底）；裸 worktree 缺少未跟踪资产时门禁读数需注入主树只读资产；`baseline_history.jsonl` 保留 1576→1583 的真实演进记录。

## WP1.2（Task 4 标题 / 开始语义状态机）

### Task 4 `e83f1e7c`

- 独立 verifier `v-wp12-flow2` 复核：
  - 首轮（`80cf0aa8`）**VERDICT: fail**（唯一阻断 B1：提交误把计划 Task 6 Step 3 从未勾选改成已勾选；Task 4 代码/测试/基线/门禁均无阻断）。
  - 修复：Task 6 Step 3 改回 `[ ]`，amend 为 `e83f1e7c`；对 `e83f1e7c` 复审 **VERDICT: pass（无阻断）**。
- 读数：`cargo test -p game-sim` 20 passed（flow 7 + content 13）；`cargo test --workspace` 1590 passed（+7 测试，基线 1583→1590）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058；dependency-direction crates=12 edges=17 path_edges=12 violations=0；rust_test_count 1590/1590；trace-diff 既有 TOLERATED `l3-samus-move3`）。
- 复核要点：相位常量 7/7/3/2/207 与 oracle f1..7…f312..350 对齐；下一 tick 前进/同 tick shortcut/StartTransition 2 tick/StartMenu 仅确认一次/PowerOn 忽略 START 均核对；7 项变异（INTRO_FADE 207→206、shortcut 延后、PowerOn shortcut、StartMenu 无 START、去沿判定、去 started latch、START_TRANSITION 2→1）全被测试捕获。
- 计划 Task 4 Steps 1–5 勾选（Step 4/5 在 verdict=pass 后记账）。

## WP1.3（Task 5 玩家移动 / 跳跃 / 射击语义与静态碰撞）

### Task 5 `31c368c2`（父 `b038434b`，`wp1-task5-draft`）

- 独立 verifier `v-wp13-player` 复核：
  - 首轮（`1810bcc8`）**VERDICT: fail**（4 个测试缺口：变高跳 `>=32` 阈值未钉住——既有测试因激活 tick 残留小数部跳过 32 且只比 `held_min < released_min`；未对齐像素不查撞测试使用 row23 可走房间无法区分是否查询；START/SELECT 不激活物理无测试；跑跳落地回 Running 无断言，测试名实不符）。非阻断：提交消息 tests 计数应为 player 11（workspace 1601 与 +11 对 allocations 一致）、Evidence 指向不存在的 `analysis/contract/s1-*` 帧读数（实际 A 级证据为 `analysis/contract/boot-title-start/oracle.jsonl` 108 帧平移与 `crates/game-core/src/samus/physics.rs:1748`）。
  - 修复（`31c368c2`，仅测试与基线变更，生产代码哈希不变）：补 `variable_jump_cuts_exactly_at_32_pixels_of_rise`（shoot@362 激活落地 → jump 900..=909 → f909 y=145 且 `jump_displacement==32` → f910 松开本 tick 不位移）、`start_and_select_do_not_activate_physics`、`unaligned_rise_pixel_does_not_query_collision`（row18 固实）、`unaligned_horizontal_pixels_do_not_query_collision`（col16/col14 固实），并把 `unaligned_fall_pixel_does_not_query_collision` 改为 row23/24 固实（y 落 177）、`running_jump_does_not_emit_jumped_and_lands_back_to_running` 改为 right 持续按住并在落地 tick f914 断言 `(y, action)==(177, Running)`；提交消息更正为 player 15 tests / workspace 1605，并改写 Evidence 指针。
  - 复审（`31c368c2`）**VERDICT: pass（无阻断）**：7 组变异全部命中（两处 `>=VARIABLE_JUMP_THRESHOLD`→`>`；向下循环+内部两门、向上循环+内部两门、左/右门分别拆；`has_control_input` 加 start/select；跑跳落地后强制 Standing 变红）。向上门是循环与 `check_move_up` 两道等价模 8 保护，任一层保留均满足“未对齐不查询”，属冗余保护非语义漏洞。
- 读数：`cargo test -p game-sim` 35 passed（player 15）；`cargo test --workspace` 1605 passed / 1 ignored；基线 `rust_test_count` 1601→1605（+4；无回退，既有 crate 全部保持通过）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（architecture-boundary strict_hits=0 legacy_hits=2058 baseline=684 allowlist=0；dependency-direction crates=12 edges=17 path_edges=12 violations=0；trace-diff 既有 TOLERATED `l3-samus-move3`）；`analysis/contract/boot-title-start/oracle.jsonl` f913 x=129、f918 x=134、f925 x=143、f927 x=145、f958 x=191、f960 x=194 经 108 帧平移对应 s1-walk f805/f810/f817/f819/f850/f852，与 `physics.rs:1748` `defer_if_load_consumed` 一致。
- 计划勾选：Task 5 Steps 1–5 已勾选（Step 4/5 在 verdict=pass 后记账）。
- 非阻断记录：`shoot` 松开后再次按下的重按沿缺测试；`player.rs:39 ANIM_SALTO=32` 与旧核心 `0x20 JumpFire`/旧 `Salto=0x0E` 有语义偏差且空中转向/动画门与旧 `handler.rs:152-174` 不完全一致（当前 `anim_reset` 私有未渲染，接入动画/渲染前修正或登记）；s1-walk 194 证据来自 boot-title-start oracle 108 帧平移而非直接 s1-walk 采集（Task 7 建正式 s1 场景后补直接采集闭合）；`gates/cli.py check` 12.8s 提示 `rust-tests`/`trace-diff` 未列入 `SLOW_GATES`。

### Task 6 `1a8ef01b`（父 `fcd3ea7e`，`wp1-task6-draft`）

- 实现：新增 `crates/game-sim/src/sim.rs`（`Sim` 组合 `Mode`/`TitleFlow`/`Player`/`RoomLayout`，`new()->Option<Self>` 内容缺失返回 None；tick 顺序：pending 模式切换在 f351 发 `GameModeChanged{Game}` 且本 tick 跳过②③仍更新 `prev_held`/`tick_count`；Title 推进 `TitleFlow`，f350 StartGame 置 pending；Game 352..=361 递减 10 次且不建玩家，f362 建 `Player::new_ready()` 并启动 440 tick 开场锁 f362..=f801，f802 起 tick 玩家并映射 `PlayerEvent`→`GameEvent`；同 tick 事件由 `event_rank`+`push_event` 固定为 `[GameModeChanged, PlayerJumped, PlayerShot]`）。测试 7 个（全时间线/锁期轨迹/跳跃射击事件/无 START 等 TitleReady/同 tick 顺序/确定性）；`lib.rs` 导出 `sim`；计划 Task 6 Steps 1–3 勾选。
- 独立 verifier `v-wp12-sim`（独立 worktree，只读）**VERDICT: pass（无阻断）**：对照 `docs/spec/modern-kernel-foundation.md` §4.1–§4.5 与 `analysis/contract/boot-title-start/oracle.jsonl`（f351 唯一 `game_mode_changed`、f352..=361 无玩家、f362 health 768/pos 128,176、f400/f801 保持），实现与计划语义一致；测试真实驱动 `Sim::tick`。
- 变异敏感性（均在独立 worktree 副本执行并还原，主树未动）：f350 立刻切换、f351 多递减、切换延后 f352、过渡 10→9/11、开场锁 440→439/441、直接 push 绕顺序、rank 对调、`tick_count` 缺失、pending 提前 return 均被现有测试捕获（2–3 failed 或 1 failed）；**存活变异（非阻断盲点）**：`prev_held` 只在 player tick 更新/完全不更新在当前测试下 42 passed（探针显示真实影响：持续 START 跨 StartMenu 会误切模式；按住 jump 跨 f802 会误起跳），tick 内绕 `push_event` 直接 `events.push` 当前无同 tick 多类事件测试。
- 读数：`cargo test -p game-sim` 42 passed（实查 content 13 + flow 7 + player 15 + sim 7；提交消息写的“content 12 + doc 1”有误，非阻断需知悉）；`cargo test --workspace` 1612 passed / 0 failed / 1 ignored；基线 `rust_test_count` 1605→1612（+7，无回退）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1（SKIP=visual-diff/l4/proof-checks；TOLERATED=trace-diff 既有 l3-samus-move3 缓存 0 字节）；architecture strict_hits=0 legacy_hits=2058；dependency-direction violations=0。
- 非阻断记录：提交消息的测试分项与“f950 事件 tick y=176”表述不准确（当前 Sim 测试只在 f900 断言 y=176、f960 断言 177；s1-shoot f950 y=176 由规范 §4.3 与 Task 5 `player.rs` 测试及 verifier 独立探针确认，真实行为正确）；建议后续补 `prev_held` 在 title/switch/lock 每 tick 更新的测试、Sim::tick 层同 tick 多事件顺序测试、`Sim::new()` 缺内容返回 None 的直接测试；Task 7 注意 boot-title-start oracle f351 health=65535 与契约适配“缺失 player 投影 health=0”的差异（f352 起 oracle 为 0）。
- 计划勾选：Task 6 Steps 1–5 已勾（Step 4/5 在 verdict=pass 后记账）。

### Task 7 `6a6ecc25`（父 `348fcb8b`，`wp1-task7-draft`）

- 实现：新增 `crates/game-shell/game-shell-pc/src/modern.rs`（`buttons_from_pad`/`mode_name`/`health_raw` 两字节 BCD 300→768/`ModernObserver` create+observe+finish/`run_scripted_modern` 用 `Sim::new()`+`Script::pad_at` 逐帧驱动，场外帧跳过、仅接受 flow.mode/player.health/player.position_x/player.position_y 与 game_mode_changed/player_jumped/player_shot，否则显式报错）；`main.rs` 增 `--kernel legacy|modern`（缺省 legacy、非法值/无头外 modern 退 2、modern 拒绝 legacy 专用参数）并接入 modern 分支，legacy 路径不变；`contract.rs` `json_string`/`header_line` 提升 `pub(crate)`；`Cargo.toml` 加 game-sim/game-present/game-present-nes/game-data 路径依赖；`run.py` `capture_impl_for`/`run_scenario` 增 `--kernel` 透传与 `--contract-shots`（未实现端处理，见非阻断）；`scenarios.json` 增 4 个 s1 场景（字段、checkpoints、事件严格按规格 §7.1，无 `world.room`/`room_entered`）与 `cases/s1-{title-start,walk,jump,shoot}.txt`；测试补 `inputs`/`run` 断言与 `modern.rs` 单测；基线 `rust_test_count` 1612→1616。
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

- 检查点值核对（非空洞）：`s1-title-start` f100/300/350 title (0,0)、f362/400 game (128,176)；`s1-walk` f362/400 health=768 (128,176)、f805=(129,177)、f810/f900=(134,177)；`s1-jump` f900 事件 `player_jumped{player_status:2}` 且 pos=(128,176)、f901 y=172、f920 y=147、f960=(128,177)；`s1-shoot` f950 事件 `player_shot{}`、f950 y=176、f953/f960 y=177；四场景 f351 均 `game_mode_changed{mode:game}`；无 `world.room`/`room_entered` 观测。Step 2 无首分歧需修正（未改比较器/场景/旧路径）。
- Step 3 旧内核回归（`--kernel legacy --runs 1 --out-root /tmp/s1-legacy`）：`s1-title-start`、`s1-jump`、`s1-shoot` 为 `pass (match)`；`s1-walk` 为 `fail (diverge) state_mismatch player.position_x f810 expected 134 actual 137`。独立证据：`348fcb8b`（Task 7 前）二进制在同场景同 sched 下输出的 impl JSONL 与当前 `--kernel legacy` 输出文件 sha256 完全相同（`110f4916ded8683db1e6351f6f2ad6e96dedac8d26056bf425c5a6f3134fe03b`），且 Task 7 diff 只新增 `--kernel` 解析/现代分支、不改 legacy tick 语义 → legacy s1-walk 偏差为旧核心既有读数，非 Task 7/8 引入；modern 与 oracle 对齐（134）。旧核心冻结，不修，结论登记为既有偏差。
- Step 5：`cargo test --workspace` 1616 passed / 1 ignored（基线 1616 不变）；`pytest tools/tests/test_contract_*.py` 99 passed；`run.py selftest` 98 passed / 1 deselected；`run.py check` 通过（9 字段/11 事件/16 场景/0 容差）；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；`cargo fmt --check -p game-domain -p game-sim -p game-present` 通过、新文件 `modern.rs` rustfmt 通过（本步仅做新 crate/新代码格式化：`game-domain/{input,room}.rs`、`game-present/src/lib.rs`、`game-sim/src/{content,flow,player,sim}.rs`、`modern.rs`，不改旧代码；旧 `game-core` 等既有 fmt 差异不处理）。
- 独立复核（Step 6，`v-wp12-s1`，独立 worktree `/tmp/v-wp12-s1` @ `25e7b07e` + `/tmp/task8-working.patch`；只读，2016-12-17）：**VERDICT: pass，无阻断**。独立重采 oracle 四场景（`validate_stream` 0 错、帧数 400/900/960/960、oracle shas 与 findings 一致）；独立跑 `run.py run <id> --kernel modern --runs 3` 四场景全 `pass/match`、`first_divergence=None`、每侧 3 跑唯一 sha 与 findings impl shas 一致；独立打印检查点值与事件非空洞；legacy 回归 title/jump/shoot match、walk f810 x=137（以 `348fcb8b` 二进制复现 `110f4916…`，与当前 legacy 一致，Task 7 diff 不改 legacy tick）；workspace 1616 passed/1 ignored、pytest 99、selftest 98/1、run.py check、gates check PASS=26/FAIL=0/SKIP=3/TOLERATED=1、architecture strict=0；确认 8 个 `.rs` 改动均为纯 rustfmt、无比较器/场景/oracle/阈值/测试删除；错误路径（非法 kernel/非 headless/legacy-only 参数/缺 sched/未知字段事件/`--contract-shots`）均 rc=2 显式报错；变异抽验（mode_name Game→title、health_raw 非 BCD、A/B 位交换、锁 440→439、删 prev_held 更新）均被单测+契约/契约层至少一层捕获。非阻断：Task 8 Files 列表可补全实际格式化的新 crate 文件；`--contract-shots` 未实现但 run.py 透传时 rc=2 显式报错（Task 9 范围，验收命令暂勿用）；modern 单测缺资产静默早退；compare 不校验 header emitter；`buttons_from_pad`/`prev_held` 单测盲点由契约对比兜底；main.rs 先无条件 init pack/CoreDriver；Task 5/6 遗留记录债。WP1.2（开机/标题/开始）与 WP1.3（第一房间移动/跳跃/射击 + T2 全绿）**均可判完成**（复核记录随 Task 8 提交入库；完成闭环需 Step 7 提交）。
