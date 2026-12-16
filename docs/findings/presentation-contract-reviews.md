# 阶段 0 工作包独立对抗复核记录

各工作包（WP）完成后由独立 verifier 以证伪立场复核；只有 verdict=pass 才视为该 WP 收口（AGENTS §5、计划全局约束）。

## WP0.1（Task 1–3：schema/清单校验、三份清单、oracle_adapter）

- 复核链：`3f73d1aa` fail（6 处变异未捕获：item total、sfx channel start=1、ending prev、room_entered 模式门、jump 状态集、mode 边界；提交信息缺 Evidence/Confidence）→ `d2bc4261`（补测试，38 passed）→ fail（`T1_REQUIRED_EVENTS` 自引用导致删元素测试仍绿）→ `62fc283a`。
- **终审 verdict: pass（HEAD `62fc283a`，无阻断）**。
- 读数：pytest `tools/tests/test_contract_*.py` 38 passed；`run.py check` rc=0（9 字段 / 11 事件 / 12 场景 / 0 容差，mapping_version `4435802f751d542220d9876af78afad1a6c639dcc5443d2bfb5cd111e809e394`）；`run.py list` 12 行；`gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1。
- 验证要点：五项 T1_REQUIRED_EVENTS 删除变异均使测试失败；地址映射证据锚为实测行号。

## WP0.2（Task 4–5：流校验、比较器、报告、容差/T1/selftest）

- 复核链：`74b9ab9d` fail（B1 read_stream 未捕获 IO/解码错误导致 compare CLI traceback rc=1；B2 首分歧帧取列表首项而非首个失败事件帧；B3 header.frames/input.start_frame/end_frame 缺 int 类型校验）→ `984c68d0` fail（B4 窗口多分歧取帧非最早；B5 两处修复无变异回归测试）→ `c6927e53`。
- **终审 verdict: pass（HEAD `c6927e53`，无阻断）**。
- 读数（干净 worktree）：pytest 77 passed（不含并发中的 WP0.3 5 个测试）；`run.py selftest` rc=0；`run.py check` rc=0。主树提交时读数：pytest 82 passed。
- 验证要点：`_match_event_pairs_detail` 枚举全部失败候选取最早帧并按同帧优先级 event_mismatch > phase_tolerance_exceeded > order_reversed；变异 M3/M4/M6 被捕获，M5（同帧优先级交换）未捕获记非阻断。

## WP0.4（Task 7–8：实现侧边界观测导出、输入转换、capture-impl/run）

- 复核链：`f0a950ba` fail（B1 缺 FCEUX 时 SystemExit 泄漏：capture-oracle rc=1（应 2）、run 无 error 报告；非阻断：Rust 事件检测缺行为测试、item_collected 口径按 total 而非原始字节、Lua 写模式 "w" 与计划 "a" 不一致等）→ `0bc53ecb` pass（B1 修复 + 事件测试 + item_raw 口径）→ NB-1（item_collected 测试 prev.item_total 自相矛盾导致改回 total 比较时变异存活）→ `05408ffb`（prev.item_total=1；变异 `cur.item_total > p.item_total` 使测试失败，恢复后 29 passed）。
- **终审 verdict: pass（HEAD `05408ffb`，无阻断）**。
- 读数：pytest 91 passed；`run.py selftest` 90 passed / 1 deselected；`run.py check` rc=0；`cargo test -p game-shell-pc --lib` 29 passed、`-p game-core --lib` 1350 passed、`--workspace` 1564 passed；`gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1。
- 验证要点（干净 worktree 无 FCEUX）：`capture-oracle boot-title-start` rc=2 报「找不到 FCEUX 2.2.3」；`run boot-title-start` rc=2 且 report.json `result=error`、`errors` 记录原因、impl 3 次 sha 一致；room_entered 模式门删除、enemy_killed 槽 0..6→0..5、SystemExit→RuntimeError 删除、`except (Exception, SystemExit)` 回退为 `except Exception` 均使测试失败。未改 `gates/`、未放宽阈值/白名单、无产物入库；baseline 仅 rust_test_count 1560→1564（只升不降）。

## WP0.3（Task 3/6/9：oracle 适配器、采集驱动、相位实测与 T1 any% 输入路径）

- 复核链：Task 3 随 WP0.1 已 PASS；`v-wp03` 对 `45ebfd01`+`c229c4de` fail（B1 phase finding 把 elev-norfair-transition 的 `room_entered@1500` 写成事实；B2 Lua 地址排序测试未覆盖乱序；B3 缺 raw 帧与非法 raw 记录无测试）→ `45cb5588` 修复。
- **终审 verdict: pass（HEAD `45cb5588`，无阻断）**；残留非阻断（phase 文档示例 anchor、raw_only 旧 oracle.jsonl）已在后续提交处理。
- 读数（worktree）：pytest 93 passed；`run.py selftest` 92 passed/1 deselected；`run.py check` rc=0；主树 `gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1。
- 验证要点：B1 实测 elev-norf-room-load 两侧有 `room_entered@1500(area=1,room=0)`，elev-norfair-transition 两侧无（1500 帧状态 area=1,room=255）；B2 乱序输入+顺序断言反排序变异变红；B3 raw 缺帧 `.get()`→`by_frame[f]` 与非法记录 `rec.get` 变异均变红；地址隔离、T1 缺口登记、PHASE P 结论与 T1 事件计数全部核对通过。

## WP0.5（Task 10：基线报告与缺口清单）

- 复核：`v-wp56` 对 `9914e2e5`（基线报告）+ `71449b3d`（账本）同批复核，**WP0.5 verdict: pass（无阻断）**。
- 读数核对：11 个场景 `report.json` 每行 3 次 runs sha 与报告 §2.1 一致；status/result/field checks/event checks/first_divergence/not_covered 与 §2.3 表一致（killenemy=not_covered，无 match/error）；T1 `oracle.jsonl` 28,690 帧、事件计数与 §3 完全一致（ending_reached/item_collected/enemy_killed/password_submitted 全 0，末帧 mode=game/ending_kind=0/health=768）；缺口表覆盖六类；未改门禁/阈值、未入库产物。
- 非阻断建议已订正（提交 `45e31ecc`）：§2.2 boot-title-start 帧/room 示例 off-by-one；注明 T1 读数来自 `oracle.jsonl`；password-justin 口径明确为列入 T2 基线但如实记 diverge。
- 复算：pytest `test_contract_manifests.py` 18 passed；`run.py check` rc=0；`run.py selftest` 90 passed/1 deselected；`gates/cli.py check` PASS=25 FAIL=0 SKIP=3 TOLERATED=1。

## WP0.6（Task 11：旧架构退役账本）

- 复核链：`71449b3d` 对 `v-wp56` **fail**（5 阻断：`runtime` 位置错误、`sound/addrs` 路径不存在、`ui/` 整域漏登记、game-leaf/game-oracle/game-present-nes 测试分类缺失、测试数 1560 过期）→ `45e31ecc`（逐项修复；测试数 1564 且注明 1553→1560→1564 来源）→ **终审 verdict: pass（无阻断）**。
- 复核要点：`runtime`/`sound mod addrs`/`apu.rs` 路径核实、`ui/{hud,password}.rs` 登记、§5 四类测试归类与 crate 计数复算 1376/66/16/19/11/18/7/31/20=1564、1560→1564 来源与 `71449b3d` 快照一致；未改门禁/阈值。非阻断：`game-oracle` 退役口径与宪章 WP4.1 的措辞张力留待阶段 4 同步；基线报告措辞可按需再订正。
