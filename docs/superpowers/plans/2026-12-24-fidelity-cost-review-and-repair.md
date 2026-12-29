# 保真成本复盘与修复方案（2026-12-24）

> 回应：用户 m67005「停下来复盘：我们为了保真是否付出了过度的成本？判定标准是我们是否被迫引入了原游戏特定的，逻辑无关的实现方式？比如帧概念，特定的更新语义，NIM等硬件约束带来的时序相位？」；用户 m67025「不认可结论，使用子agent对抗复核给出正确的修复方案」。
> 输入：`wp-shell-task7-task1` 工作树（HEAD `f155c162`，未提交 14 文件 +1010/-175）；独立诊断（auditor）、方案设计（planner）、红队对抗复核（redteam，verdict=PASS-with-required-fixes，本稿已按必改项修订）。

## 1. 结论

**自选过度成本成立；把「被迫引入」与「自选过度」混为一谈并用「冻结」开方，是 m67024 的错误。**

m67024 被否决的四点，本方案分别修正：

1. 未区分「被迫/规则内」与「自选过度」——把应还原的逻辑（hit_pending、ror16、竖滚逐点环绕、end_timer）与不该进内核的拟合并列，建议一并冻结。
2. 未识别本 diff 新增的 `LOAD_WINDOW_CYCLE_OFFSET`/`load_window_span_ticks` 属于已冻结的载入窗 hard 拟合投入（acceptance「冻结投入」），不是「保留现状」。
3. 漏报硬门禁 FAIL（`architecture_boundary.py` strict=11，全为本 diff 新增）与调试残留（`sim.rs` 4 处 `eprintln!`、`player.rs debug_probe_line`、`runner.rs` 测试读 `/tmp/movie.sched` 等）。
4. 只给「停止/冻结/改验收」口号，没有「保留哪些、撤回哪些、如何剥离、如何证明」的落地机制。

| 用户名下 | 定性 | 处置 |
|---|---|---|
| 帧概念（60Hz tick、逐帧移动/计速/生成/计时） | **逻辑/手感**，必须还原；但不得以 NMI/FrameCount 当领域状态，tick 是领域时钟 | 保留；tick 语义化为 `UpdateTick`（见 §4） |
| 特定更新语义（受击结算延迟到下一 tick、离屏敌人不更新、30Hz 半速、竖滚逐像素/逐点 Y 环绕、可变跳截断、开场 438 tick、f983 弹跳、end_timer） | **逻辑/手感**，必须还原 | 保留、提交、加单测 |
| NMI/载入时序相位（载入窗长度、lag hold、boot 相位、RoomNumber 游标、调色板差异） | **非逻辑**（加载-掉帧相位/参考代际） | 不进内核；对拍/回放适配层吸收并登记；T1 不作逐帧验收 |
| NES 页面编码（name_table_page、display_page、vertical_page_flip、active_page、RoomLoadWindow） | **原版实现细节**（历史债，非"被迫"新引入） | 判定≠立即拆除；Task7b/Stage B 分层迁移（§4） |
| 逐帧 T3 全等当 Task1 完成判据 | **自选过度**（判据层级错位） | 改成 T3 定位器，不作验收（§5） |
| 载入窗周期公式（26 门窗标定→套 190 个 L≥3 窗，164 非门窗未标定） | **自选、且属已冻结投入** | 立即撤回新增部分（不拆 HEAD 已建窗机） |

**「是否被迫引入逻辑无关实现」的判据（操作化）**：把两侧按事件轴（首 GE、RoomEntered、门完成、敌人激活、首个敌/子弹动作、输入沿）对齐后比较；对齐后数量/顺序/碰撞/拾取/世界坐标不同 = 逻辑相位（修内核、落对照 ASM+单测）；仅整体早晚 k 帧且有界可复算 = 加载-掉帧相位（适配层吸收+登记）；仅来自参考代际 = 登记不修。

**A 卡措辞更正**（红队）：A 卡指「载入窗周期驱动调度（NMI 边界按剩余周期决定每帧 ScrollDoor 次数）」；本 diff 未改 NMI 调度，只是用 work 周期反推冻结长度。定性依据应为「载入窗 hard 拟合不再作为验收标准」+ acceptance「冻结投入」+「已建窗不扩展」。

## 2. 事实清单（已核验）

- diff：14 文件 +1010/-175；未跟踪 `crates/game-rules-nes/examples/{t7_ticks,t7_room}.rs`、`crates/game-pc/examples/t7_shot.rs`、`data/contract/lag_frames.json`、`tools/fceux_lag_frames.py`。
- 门禁：`python3 gates/architecture_boundary.py` exit=1；strict=11（`movement.rs` 0x0001/0x0020/0x0080/0x00FF/0x8000 ×5、`player.rs` 0x000F×2/0x0066/0x0084、`sim.rs` 0xFFFF×2；含测试 `movement.rs:1154/1156/1163`、`sim.rs:4918-4919`）；HEAD 对这批 hex 计数 0。legacy=1511 / baseline=545 / allowlist=0。
- 调试残留：`sim.rs:838/1851/1866/2272`（在 `if (1564..=1576)` 窗口内，非全片热路径）；`player.rs:273` `debug_probe_line`；`runner.rs:162/166` `debug_probe_samus` 读 `/tmp/movie.sched`（干净环境/CI 必 panic）。
- 新增拟合：`content.rs:160-161,275-291` `LOAD_WINDOW_CYCLE_OFFSET=10700`、`load_window_span_ticks`（`2+floor((work+10700)/29780)`）及测试 594-625；`sim.rs:56-62` 统一窗 `split_pre_freeze`；26 门窗标定→套 190 个 L≥3 窗（164 非门未标定）；L=4 声称 3 个只列 2 个（漏 71946）。`docs/spec/room-load-window-calibration.md:13,59` 同口径。
- 相位数据：`data/contract/lag_frames.json` 305 lag / 516 slow_iterations；`{start:1570, complete:1573, frames:4}`、`{start:3122, complete:3124, frames:3}`；`docs/findings/tas-validation.md` 缺失；docstring 指 `docs/findings/tas-validation.md`、`docs/findings/room-load-window-sweep.md`（存在）。
- 逻辑性改动（保留）：`hit_pending`（player.rs:189,1271-1305,1531）；ror16 修正（movement.rs）；竖滚逐像素/逐点 Y 环绕（player.rs:1450-1480,1969）；`end_timer=u16::MAX`（sim.rs:1248-1249）；`world.room` 语义；deferred horz（`deferred_horz_px`）。
- HEAD 既有（非本 diff）：`RoomLoadWindow`（sim.rs:56-62）、`enemy_clock_boot_frames:153/334`（16）、`hold_enemy_frame_increment`、`pending_samus_hits`、`load_consumed_frame/load_deferred_horz_px`、`name_table_page/display_page/active_page`、`session.lag_frame`（session.rs:98-103）、`script.rs`/`main.rs` lag 回放、`l4_diff_run.py`/`inputs.py`/`run.py`/`oracle_driver.py` 回放改动。
- 工具现状：`tools/event_axis.py`（#534 首版：按 InArea($74) 分段、面 `$0400-$04FF`、`skipped/compared`、不做相位吸收）；`tools/tas_exec_align.py`（`--emu/--emu-rams/--rust/--frames/--start/--anchor-first-engine/--rust-shift/--band/--max-lag-fraction/--segments`，无 `--events/--align-shift`）；`data/contract/scenarios.json` 仅 36 个 T2 场景（无 `t1-100p-lordtom`；`t1-any-6725m` 未入 D 文件，见 Task7 计划）。
- 文档口径：`acceptance-paradigm.md`（m41866：通关+看录屏；冻结：A 卡取消、dx=2 族挂账、已建载入窗/暗窗 1 帧保留不改、不扩展；逻辑内嵌帧节奏保留；逐帧数据/像素为强证据/回归仪器，不替代验收）；`phase-classification.md`（逻辑相位必须还原/加载-掉帧不还原）；`modern-kernel-foundation.md:83`「tick N 完成态=契约帧 N」——lag 帧下需定义墙钟帧↔tick 映射；Task7 计划:39、:197（T1 逐帧像素零容差；录屏覆盖 gameplay 至结局、标题/结局/credits 屏阶段 1 范围外）。

## 3. m67024 五错（保留摘要）

误读裁定（把被冻结的拟合当保留现状）；分层不可操作一锅端冻结；漏报门禁 FAIL 与调试残留；处方空泛无落地；未给修复方案。

## 4. 修复方案

### P0 立即清理与阻断（先做；不加新拟合；不做新相位钻探）
1. 删调试残留（`sim.rs` 4 处 eprintln、`player.rs debug_probe_line`、`runner.rs debug_probe_samus`、`crates/game-*/examples/t7_*.rs` 移出/删除）；`cargo test --workspace --locked` 全绿（干净环境、无 `/tmp` 依赖）。
2. 门禁归零（不改阈值/白名单）：11 处 hex → 语义常量（ror16 域常量/`i16`、Y 环绕/滚动同名常量、`u16::MAX`）。目标 strict=0。
3. 撤回**新增**拟合、恢复 HEAD 已建窗机：
   - 删除 `LOAD_WINDOW_CYCLE_OFFSET`、`load_window_span_ticks` 及测试；
   - `sim.rs` 窗恢复 HEAD 语义（`remaining_ticks`/`split_step`/门固定 s+3 形态，`split_pre_freeze` 改回仅门）；`apply_scroll_after_tick` 用 `room_load_freeze_ticks`；同步改 `sim.rs` 相关测试（3746/3997/4204 等）；
   - 保留 `deferred_horz_px`/`load_consumed_frame`（HEAD 既有）；HEAD 的 `RoomLoadWindow`/`enemy_clock_boot_frames`/`pending_samus_hits` 按「保留现状」不拆、不扩展；彻底剥离归 Task7b/Stage B（附「门滚动可见动画/录制帧」副作用分析后再动）。
   - **撤回/保留双清单**（每文件）：撤回=content.rs 的 span 常量/函数+测试、sim.rs 统一窗 split 与调用点、相关测试；保留不动=session.rs/script.rs/main.rs 的 lag 回放与 reset、tools/contract/{inputs,oracle_driver,run}.py 与 l4_diff_run.py 的回放/工具改动、`data/contract/lag_frames.json`、`tools/fceux_lag_frames.py`、`world.room` 语义改动（核对 oracle 侧 `room_entered` 检测器联动）；保留待语义化=player.rs 竖滚/逐点环绕/hit_pending/ror16、sim.rs end_timer/门窗固定形态。
4. 更新 Task7 方案：Task1 范围据实（逻辑收尾 + 事件轴/T1 首跑，不宣称逐帧全等）；补 Task2（观测语义/T2 36 场景）/Task3（`observe_from=30`、`checkpoints:"all"`、`compare_jsonl` 流式、T1 场景+oracle dense 采集）前置与工作量。

### P1 逻辑修复收尾（保留、提交；每项独立 commit + 单测 + 独立 verifier）
- 保留并语义化：`hit_pending` 延迟受击（更新 collision/player 测试与「受击不触发可变跳截断」回归）；ror16→`halve_and_negate_speed`（去 hex）；竖滚逐像素 + 逐点 Y 环绕（去 hex，保留 3 个 horizontal_collision 测试 + 回归）；`end_timer=u16::MAX`；`world.room` 语义与事件（核对 oracle 检测器）。
- f1570 组：逻辑部分（离屏敌人不更新、激活延迟、30Hz 半速、可见位残留）用事件轴验证与 oracle 一致；窗长归相位吸收，不再用 hold 硬凑。
- f3171：先因果 trace 判性；逻辑则修，单帧朝向/采样则登记。
- 换 tick 定义前先跑现有 2257 测试基线，评估影响。

### P2 验收与对拍（顺序按红队修订）
1. **Task1 收尾**（逻辑）→ 2. **最小事件轴对齐器**（复用/扩展 #534 判据：`tools/event_axis.py` 的按 InArea 分段、面 `$0400-$04FF`、`skipped/compared` 口径；新 `tools/tas_exec_align.py --events/--align-shift` 或复用 event_axis；事件来源 oracle/rust 双流；输出 logical（多/少/顺序/世界坐标/碰撞/拾取不同→FAIL）、phase_only（有界可复算+登记）、payload_divergent（→FAIL）、unobserved_gap（单列不静默）；exit 0/3/1/2）→ 3. **`t1-100p-lordtom` 场景 + oracle dense**（f30..f122700，122671 帧 × 43 字段；`observe_from=30`、`checkpoints:"all"`）→ 4. **T1 首跑**（内核到结局 + 事件分类；标题缺口如实登记）→ 5. **P3 标题/开场渲染**（§P3）→ 6. **T1 硬门**（全片录屏；标题→开场→可玩→结局）+ 全片检查点：f120784 `AtEnding`、f121988 `EndingType=5`、f122565 `IsCredits`、f122700 rc=0；必备事件 ending_reached/area_changed/item_collected/enemy_killed/room_entered；用户看录屏确认前不宣称通过。
- **tick↔frame 契约**：契约投影在墙钟帧；`frame_ticks` 映射（每墙钟帧→0/1 tick + class=lag/load/boot）下沉回放适配层（`data/contract/frame_ticks.json` 或等效），`lag <frame>` 解析移到 game-contract；在 `modern-kernel-foundation.md` 补「tick N 完成态对应墙钟帧 N'（映射定义）」，消解与 :83 的冲突。
- **T3 定位器**：逐帧 dense 仅定位，non-gate、不刷新基线；输出首分歧+前后帧+自动归类（lag/load 相位、参考代际、BUG、逻辑、采样/未知）。
- **T1 逐帧像素**（task7:39 硬门）明确定性：gameplay 帧逐帧零容差（白名单既有、无新增）作为 T1 验收的强证据硬门；现状发现调色板表与 FCEUX 不同（`/tmp/pc_ref` vs FCEUX f600：结构一致、仅 RGB 表不同）→ 先核对既有 L4 白名单「调色板映射」条目是否覆盖；未覆盖则把 modern 基色表对齐 FCEUX 2.2.3 或登记参考代际；**不得静默降级/新增白名单/放宽容差**。标题/暂停/结局/credits 屏仍登记为阶段 1 范围外缺口。
- **T2**：36 场景检查点/事件（modern 门禁；legacy 诊断）；收尾/回归看 `gates/cli.py check`、`tools/contract/run.py check`、`cargo test --workspace`、T1/T2；`docs/findings/tas-validation.md`、`tas-alignment-policy.md` 为交付物（`tas-validation.md` 现缺失）。

### P3 标题 / 开场 / 可玩性（用户 m65044/m65978/m66304）

> 【2026-12-25 状态】**已实施并完成 FCEUX 逐帧对拍**：方案/口径/结果见 `docs/superpowers/plans/2026-12-25-title-intro-rendering.md`（P3-0 `3b30463d`、P3-1 `7402eb6b`、P3-2/3 见提交）与 `docs/findings/title-intro-rendering.md`；`title-none` 302/302 PASS、`title-start` 310..804 494/495（f361 半写冻结）、`intro-tas` 450/452（f19 A10、f29 半写冻结）；title-start 805–810 为既有 Skree 敌人逻辑差（A2，不计入 P3 窗）。窗口冒烟通过（标题→菜单→进入→开场→可玩）。
- 标题屏：`crates/game-app/src/view.rs::scene_view` 按 `Mode` 投影标题 Scene（METROID logo/PUSH START/©1986/星空+地面；素材在资产包 `title.vram_*`/`title.star_pal` 等，`extract.rs:671`）。
- 开场 SamusIntro（f30–f466，438 tick≈7.3s）：只画房间背景；奇数帧 Samus 正面闪烁（Timer3<31）；按 status 20→24 淡入调色板；无 HUD/无敌人；播开场曲；f467 解锁+区乐+gameplay 全元素。现 `scene_view` 无条件投影 player/enemies/HUD → 开场期错误显示静态 Skree+HUD+Samus，是用户「乱码/不可玩」主因（开场结束后实测移动/射击/跳跃/敌人俯冲/扣血正常）。
- FCEUX 基准帧对拍（标题 f40–240、开场偶/奇帧 f439–467、f467 解锁）+ 交互验证（X=A、Z=B、Enter=Start、RShift=Select、方向键；两次 Enter 进游戏；7.3s 控制锁）；基础可玩性帧对拍为独立卡（用户 m65978），排在 Task1 收尾之后。
- 操作说明同步给用户。

### P4 防复发（按红队重写）
- 任务卡强制「相位分类」（逻辑/加载-掉帧/参考代际 + 证据）先行；非逻辑类禁改内核。
- **架构门禁**：先盘点 strict 目录存量（HE 已含 name_table 382、display_page 68、room_load_window 31、load_window 31、boot_frame 6；本 diff 新增 page_flip 15、vertical_page_flip 9、lag_frame 2）。baseline 机制只允许存量迁移目录（strict 目录基线条目直接 FAIL），**删「存量入 baseline」**；只对「HEAD 零存量」的新词禁增（如 `lag_frame`、`frame_ticks`、`LOAD_WINDOW_`、`load_window_span` 等新符号）；page 系词留 Stage B 迁移清单（新代码禁增、存量告警）；解决 P1（保留 `vertical_page_flip`）与 P4 禁词冲突（现在不禁 page 系词）。
- DoD 前移：每 Task 验收含 T1 结局/事件轴、T2 事件全等/登记、用户录屏；逐帧全等仅 T3（non-gate，不刷新基线）。
- 差分 SOP：先事件轴对齐→判性→仅逻辑开卡；1px/1 帧先查相位/采样/映射表/frozen findings。
- `docs/findings/tas-validation.md` 记录分类/映射表 sha/冻结项；frozen findings 编号；PR 模板加「是否引入 NES 时序/内存概念、为何必须在此层」。
- 阶段顺序：Task1 收尾（逻辑）→ 事件轴对齐器 → T1 场景+首跑 → 标题/开场渲染 → 全片录屏硬门 → 像素 smoke → Stage B 第一刀。

## 5. 边界与风险
- 与「已建载入窗任务机保留现状」张力：本方案不拆 HEAD 已建窗，只撤回新增拟合；彻底剥离放 Task7b/Stage B（届时仪器链重锚）。若需立即拆，单独立项并先给门滚动可见动画/录制帧副作用分析。
- 换 tick/验收口径后旧逐帧 dense 基线失效：不得用旧逐帧回退判失败；T3 输出保留作定位参考、不刷新基线。
- 原子换房/语义化重构可能扰动门滚动/敌人激活：用 f1551–1731、f1570 回归 + T2 事件轴守。
- 调色板/音频若录屏不接受：只在 present/audio 层处理，不动内核。
- 证据不足处：f3171 因果未 trace；`tas-validation.md` 缺失；`world.room` 与 oracle 检测器联动待核；`modern-kernel-foundation.md:83` 与 lag 帧映射冲突待补文档。

## 6. 实施计划（逐步落地）

### 6.1 P0 清理（已落工作树 → 提交）
1. 删除调试残留：`sim.rs` 4 处 `eprintln!`、`player.rs debug_probe_line`、`runner.rs debug_probe_samus`（读 `/tmp/movie.sched`）、`crates/game-*/examples/t7_*.rs`。
2. 语义化 hex（不改阈值/白名单）：`movement.rs` `ror16` 改 16 位实现（无 hex）；`player.rs` 常量具名；`sim.rs` `u16::MAX`。
3. 撤回新增拟合：`content.rs` 恢复 HEAD（删 `LOAD_WINDOW_CYCLE_OFFSET`/`load_window_span_ticks` 及测试）；`sim.rs` 窗口恢复 HEAD 已建窗机（删 `split_pre_freeze`/统一窗）；保留 `deferred_horz_px`/`load_consumed_frame` 与 HEAD 窗口机（「保留现状」不拆）。
- 验证：`gates/architecture_boundary.py` strict=0；`cargo test -p game-rules-nes --locked` 全绿；`gates/cli.py check` PASS。

### 6.2 P1 逻辑收尾（保留、提交）
- `hit_pending` 受击延迟（player.rs / collision.rs 测试）；`ror16` 修正（movement.rs）；竖滚逐像素 + 逐点 Y 环绕 + 页语义（player.rs/sim.rs）；`end_timer=u16::MAX`（sim.rs + 测试）；deferred 横移（scroll.rs/player.rs）。
- 每项提交信息列 ASM 依据与验证命令；测试数增加需同步 `baseline update --reason`。

### 6.3 P2 验收与对拍
1. 事件轴对齐器（`tools/event_axis.py` 扩展或 `tools/tas_exec_align.py --events`；logical/phase_only/payload_divergent/unobserved_gap；exit 0/3/1/2）。
2. `t1-100p-lordtom` 场景（`observe_from=30`、`checkpoints:"all"`、`compare_jsonl` 流式、dense oracle）。
3. 帧↔tick 映射表（`data/contract/frame_ticks.json`）+ `lag <frame>` 解析移入 game-contract；补 `modern-kernel-foundation.md` 冲突口径。
4. T1 首跑：modern 全片 → f122700；检查点 `AtEnding@120784`、`EndingType=5@121988`、`IsCredits@122565`；事件分类。
5. 用户录屏确认；T3 逐帧仅定位器/non-gate。

### 6.4 P3 标题 / 开场 / 可玩性（用户 m65044/m65978/m66304）
- `view.rs::scene_view` 按 Mode/Title 投影；开场 SamusIntro（438 tick）：仅房间背景、奇数帧 Samus 闪烁、调色板 status 20→24、无 HUD/敌人、开场曲；f467 解锁+区乐+gameplay。
- 标题屏 VRAM 渲染（资产包 `title.*`）；FCEUX 基准帧对拍（标题 f40–240、开场偶/奇帧 f439–467、f467 解锁）；操作说明（X=A/Z=B/Enter=Start/RShift=Select/方向键）。

### 6.5 P4 防复发
- 相位分类先行；架构门禁禁 HEAD 零存量新词（lag_frame/frame_ticks/LOAD_WINDOW_/load_window_span 等；page 系留 Stage B 清单）；DoD 前移；差分 SOP；`docs/findings/tas-validation.md`；PR 模板；阶段顺序。

### 6.6 进度
- [x] P0 清理 + P1 逻辑收尾（已提交：8ceeecdd/7dc91afe/da5473ff/a28488cf/1825983b/d31f0286/3204fcc9）
- [ ] P2 验收与对拍（**已收敛**：差异分类见 `docs/findings/tas-validation.md`；应修 A1–A6、冻结 B1–B6、口径 C1–C3；逐帧 dense 降为 T3 定位器）
  - [x] T2 重跑（18 pass/18 fail；f155c162 复验证明失败 pre-existing）
  - [ ] A1 可炸瓦 2×2 元瓦破坏（f5693 根因已定位）
  - [ ] A2/A3 敌人离屏门控/激活 + 切房清槽
  - [ ] A4/A5 早死与手动试玩异常定位
  - [ ] A6 复跑 T1 至结局 + 事件轴
- [ ] P3 标题/开场/可玩性
- [ ] P4 防复发门禁
