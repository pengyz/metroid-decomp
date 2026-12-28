# 功能用例覆盖报告（functional coverage）

> 日期：2026-12-28（Task 2）。依据：用户 m31185 裁定——验收出口改为**功能用例覆盖游戏主要玩法 + 人看录像**（不再要求完整可通关；保留人看录像）；差一帧相位在不影响手感/核心逻辑时可显式放宽（`frame_compare.phase_tolerance`，见 `AGENTS.md` D8、`docs/spec/acceptance-paradigm.md`）。
> 方案：`docs/superpowers/plans/2026-12-28-functional-gameplay-coverage-and-y-offset-fix.md`。数据源：`data/contract/scenarios.json`（84 场景）与 `analysis/contract/<id>/report.json`（可再生；复现命令 `python3 tools/contract/run.py run <id> --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1`）。

## 摘要

- 84 场景 strict 结果：**match 29 / fail(diverge) 54 / fail(not_covered) 1**。

> 【2026-12-29 Task 7b 复跑】按 `python3 tools/contract/run.py check` + 逐场景 `python3 tools/contract/run.py run <id> --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1`（84 次，日志 `/tmp/contract-all-20261229.log`；其中 `place-room-enemy-sidehopper-ceiling-kraid`/`-ridley` 两条 oracle FCEUX rc=137 后重跑成功）重生成 `analysis/contract/<id>/report.json`，由 `python3 tools/contract/summarize.py` 汇总读数：`counts={"diverge": 54, "match": 29, "not_covered": 1} missing=0 tolerance_ids=0`。
- functional 结果：本轮**无任何场景声明 `phase_tolerance`**（迁移评估：35 个含 `frame_compare` 的 diverge 场景在统一 `k∈{-1,0,1}` 下无一对齐），故 `functional_result` 与 strict 结果相同；`functional_pass` 之外仍为 0。
- 归因完备性：54 diverge + 1 not_covered **全部有归因**（known-gap 1/5/6/7/8/9/10/12/13/14/15/16/17/18 或本轮新增 known-gap 19/20，或用户裁定不实现），无未解释 fail；`not_covered` 仅 `killenemy`（历史探针，已登记）。
- 功能验收出口（M1–M15，见 §2）：每行均有功能用例；结论为 strict match、已登记 known-gap（原版 quirk/裁定不修）或裁定不实现；**无未解释 fail**。
- **待修真差清单见 §3**（不可仅凭登记通过验收）：known-gap 7 域（Crawler slot4/5、Squeept slot4、Dragon/Polyp 投射物、Ridley 槽 1–4、Sidehopper/RipperI/Metroid/Rinka/Skree 真差异）、known-gap 8（FrameCount +2，需改 boot 时序）、known-gap 11（Kraid AI/弹体时序）、known-gap 13（vjump 击退 1 帧）、known-gap 12（岩浆伤害 3 帧未解释部分）、known-gap 20（M9 title f360 / gameover player_died 2403 vs 3255 根因未证）。
  > 【2026-12-29 用户裁定】上述 6 项（known-gap 7/8/11/12/13/20）登记为残留 known-gap，不阻塞旧核心退役，退役后继续定位修复（挂任务卡）。
- 人看录像：见 §4。

## 1 场景逐条表（84 场景）

> 注（2026-12-29 更新）：`analysis/contract/<id>/report.json` 为 Task 7b/8 复跑产物，含 `functional_result`（全部场景未声明 `phase_tolerance`，`functional_result` 恒等于 strict `result`；由 `tools/contract/compare.py` 默认行为保证）；Task 1 前 strict-only 产物注记已过期。

| 场景 | strict | 首分歧 | 归因 | 证据 |
|---|---|---|---|---|
| `boot-title-start` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/boot-title-start/report.json` |
| `door-transition` | fail / diverge | flow.mode f600 | known-gap 19（阶段 0 历史探针） | `analysis/contract/door-transition/report.json` |
| `elev-norf-room-load` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/elev-norf-room-load/report.json` |
| `elev-norfair-transition` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/elev-norfair-transition/report.json` |
| `input-conflict` | fail / diverge | 事件 room_entered f18 | known-gap 19（阶段 0 历史探针） | `analysis/contract/input-conflict/report.json` |
| `jumpledge` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/jumpledge/report.json` |
| `killenemy` | fail / not_covered | — | not_covered（登记缺口：enemy_killed 双侧缺失） | `analysis/contract/killenemy/report.json` |
| `leftwalk` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/leftwalk/report.json` |
| `password-justin` | fail / diverge | 事件 room_entered f1196 | known-gap 19（阶段 0 历史探针） | `analysis/contract/password-justin/report.json` |
| `place-room-10-abilities-slice` | pass / match | — | — | `analysis/contract/place-room-10-abilities-slice/report.json` |
| `place-room-10-highjump-slice` | pass / match | — | — | `analysis/contract/place-room-10-highjump-slice/report.json` |
| `place-room-10-lava-slice` | fail / diverge | world.scroll_x f957 | known-gap 1/6/8/12 | `analysis/contract/place-room-10-lava-slice/report.json` |
| `place-room-10-missile-slice` | pass / match | — | — | `analysis/contract/place-room-10-missile-slice/report.json` |
| `place-room-10-red-door-slice` | pass / match | — | — | `analysis/contract/place-room-10-red-door-slice/report.json` |
| `place-room-10-varia-slice` | fail / diverge | world.scroll_x f957 | known-gap 1/6/8/12（同 lava） | `analysis/contract/place-room-10-varia-slice/report.json` |
| `place-room-21-enemy-slice` | fail / diverge | world.scroll_x f921 | known-gap 7/1（同区 pan 相位） | `analysis/contract/place-room-21-enemy-slice/report.json` |
| `place-room-21-slice` | pass / match | — | — | `analysis/contract/place-room-21-slice/report.json` |
| `place-room-21-vjump-slice` | pass / match | — | — | `analysis/contract/place-room-21-vjump-slice/report.json` |
| `place-room-27-pickup-slice` | pass / match | — | — | `analysis/contract/place-room-27-pickup-slice/report.json` |
| `place-room-43-slice` | pass / match | — | — | `analysis/contract/place-room-43-slice/report.json` |
| `place-room-area1-slice` | pass / match | — | — | `analysis/contract/place-room-area1-slice/report.json` |
| `place-room-elevator-slice` | pass / match | — | — | `analysis/contract/place-room-elevator-slice/report.json` |
| `place-room-ending-slice` | fail / diverge | player.position_y f1100 | known-gap 1/6/8/10/17/18 | `analysis/contract/place-room-ending-slice/report.json` |
| `place-room-enemy-crawler` | fail / diverge | enemy.slots f921 | known-gap 1/7 | `analysis/contract/place-room-enemy-crawler/report.json` |
| `place-room-enemy-crawler-kraid` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-crawler-kraid/report.json` |
| `place-room-enemy-crawler-norfair` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-crawler-norfair/report.json` |
| `place-room-enemy-crawler-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-crawler-ridley/report.json` |
| `place-room-enemy-dragon` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-dragon/report.json` |
| `place-room-enemy-metroid-0` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-metroid-0/report.json` |
| `place-room-enemy-metroid-1` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-metroid-1/report.json` |
| `place-room-enemy-multiviola` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-multiviola/report.json` |
| `place-room-enemy-multiviola-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-multiviola-ridley/report.json` |
| `place-room-enemy-pipebug` | fail / diverge | enemy.slots f921 | known-gap 1/7 | `analysis/contract/place-room-enemy-pipebug/report.json` |
| `place-room-enemy-pipebug-kraid` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-pipebug-kraid/report.json` |
| `place-room-enemy-pipebug-norfair` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-pipebug-norfair/report.json` |
| `place-room-enemy-pipebug-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-pipebug-ridley/report.json` |
| `place-room-enemy-polyp` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-polyp/report.json` |
| `place-room-enemy-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-ridley/report.json` |
| `place-room-enemy-rinka` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-rinka/report.json` |
| `place-room-enemy-rio` | fail / diverge | enemy.slots f921 | known-gap 1/7 | `analysis/contract/place-room-enemy-rio/report.json` |
| `place-room-enemy-ripper-i-kraid` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-ripper-i-kraid/report.json` |
| `place-room-enemy-ripper-i-rio` | fail / diverge | enemy.slots f921 | known-gap 1/7 | `analysis/contract/place-room-enemy-ripper-i-rio/report.json` |
| `place-room-enemy-ripper-ii` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-ripper-ii/report.json` |
| `place-room-enemy-sidehopper-ceiling-kraid` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-sidehopper-ceiling-kraid/report.json` |
| `place-room-enemy-sidehopper-ceiling-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-sidehopper-ceiling-ridley/report.json` |
| `place-room-enemy-sidehopper-floor-kraid` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-sidehopper-floor-kraid/report.json` |
| `place-room-enemy-sidehopper-floor-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-sidehopper-floor-ridley/report.json` |
| `place-room-enemy-skree` | fail / diverge | enemy.slots f921 | known-gap 1/7 | `analysis/contract/place-room-enemy-skree/report.json` |
| `place-room-enemy-skree-kraid` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-skree-kraid/report.json` |
| `place-room-enemy-squeept` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-squeept/report.json` |
| `place-room-enemy-swooper-ridley` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-swooper-ridley/report.json` |
| `place-room-enemy-swooper00` | fail / diverge | world.scroll_x f921 | known-gap 6/7 | `analysis/contract/place-room-enemy-swooper00/report.json` |
| `place-room-enemy-waver` | fail / diverge | enemy.slots f921 | known-gap 1/7 | `analysis/contract/place-room-enemy-waver/report.json` |
| `place-room-kraid-slice` | fail / diverge | world.scroll_x f850 | known-gap 6/7 | `analysis/contract/place-room-kraid-slice/report.json` |
| `place-room-statue-slice` | pass / match | — | — | `analysis/contract/place-room-statue-slice/report.json` |
| `place-room-tourian-route-slice` | pass / match | — | — | `analysis/contract/place-room-tourian-route-slice/report.json` |
| `place-room-vertical-y-slice` | fail / diverge | player.position_y f1004 | known-gap 1/13（f1004 单帧相位；渲染修复已验证） | `analysis/contract/place-room-vertical-y-slice/report.json` |
| `s1-jump` | pass / match | — | — | `analysis/contract/s1-jump/report.json` |
| `s1-shoot` | pass / match | — | — | `analysis/contract/s1-shoot/report.json` |
| `s1-title-start` | pass / match | — | — | `analysis/contract/s1-title-start/report.json` |
| `s1-walk` | pass / match | — | — | `analysis/contract/s1-walk/report.json` |
| `s2-s1-actions` | pass / match | — | — | `analysis/contract/s2-s1-actions/report.json` |
| `s2-s1-aim` | pass / match | — | — | `analysis/contract/s2-s1-aim/report.json` |
| `s2-s1-beam` | pass / match | — | — | `analysis/contract/s2-s1-beam/report.json` |
| `s2-s1-bombs` | pass / match | — | — | `analysis/contract/s2-s1-bombs/report.json` |
| `s2-s1-guard` | pass / match | — | — | `analysis/contract/s2-s1-guard/report.json` |
| `s2-s1-missile` | pass / match | — | — | `analysis/contract/s2-s1-missile/report.json` |
| `s2-s2-door` | fail / diverge | world.room f1326 | known-gap 9 | `analysis/contract/s2-s2-door/report.json` |
| `s2-s2-room-load` | pass / match | — | — | `analysis/contract/s2-s2-room-load/report.json` |
| `s2-s2-scroll` | pass / match | — | — | `analysis/contract/s2-s2-scroll/report.json` |
| `s3-enemy-activate-kill` | fail / diverge | enemy.slots f900 | known-gap 7 | `analysis/contract/s3-enemy-activate-kill/report.json` |
| `s3-enemy-death-drop` | fail / diverge | enemy.slots f900 | known-gap 7 | `analysis/contract/s3-enemy-death-drop/report.json` |
| `s3-enemy-touch-damage` | fail / diverge | enemy.slots f1200 | known-gap 7 | `analysis/contract/s3-enemy-touch-damage/report.json` |
| `s3-skree-mellow` | fail / diverge | enemy.slots f1000 | known-gap 7 | `analysis/contract/s3-skree-mellow/report.json` |
| `s4-drop-pickup` | fail / diverge | enemy.slots f1230 | known-gap 7 | `analysis/contract/s4-drop-pickup/report.json` |
| `s4-item-pickup` | pass / match | — | — | `analysis/contract/s4-item-pickup/report.json` |
| `s5-gameover-password` | fail / diverge | 事件 player_died f2403 | known-gap 20（M9 根因未证）+ 密码/GameOver 屏按 m22534/m22559 裁定不实现 | `analysis/contract/s5-gameover-password/report.json` |
| `s5-password-flow` | pass / match | — | — | `analysis/contract/s5-password-flow/report.json` |
| `s5-title-flow` | pass / match | — | — | `analysis/contract/s5-title-flow/report.json` |
| `s6-bgm-flow` | pass / match | — | — | `analysis/contract/s6-bgm-flow/report.json` |
| `s6-sfx-flow` | pass / match | — | — | `analysis/contract/s6-sfx-flow/report.json` |
| `shoot-aim-down` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/shoot-aim-down/report.json` |
| `shootprobe` | fail / diverge | 事件 room_entered f351 | known-gap 19（阶段 0 历史探针） | `analysis/contract/shootprobe/report.json` |
| `t1-any-6725m` | fail / diverge | 事件 game_mode_changed f18 | known-gap 19（启动瞬态/事件序列） | `analysis/contract/t1-any-6725m/report.json` |

## 2 功能验收出口判定（矩阵 M1–M15）

> 判定口径：每行玩法都要有功能用例且结论为 strict match / functional_pass / 已登记 known-gap（原版 quirk 或裁定不修）/ 裁定不实现；无未解释 fail；not_covered 仅限已登记项。

| 玩法 | 功能用例 | 行为结论 | 归因 | 证据 |
|---|---|---|---|---|
| M1 技术放置/房间装载 | `place-room-21-slice`、`place-room-43-slice`、`place-room-area1-slice` | strict match | — | `analysis/contract/<id>/report.json` |
| M2 敌人击杀/接触伤害 | `place-room-21-enemy-slice` | fail(diverge)（checkpoints 玩家字段/事件一致） | known-gap 7/1 | `analysis/contract/place-room-21-enemy-slice/report.json` |
| M3 能力（Bombs/HighJump/LongBeam/Morph 等） | `place-room-10-abilities-slice` | strict match | — | `analysis/contract/place-room-10-abilities-slice/report.json` |
| M4 导弹 | `place-room-10-missile-slice` | strict match | — | `analysis/contract/place-room-10-missile-slice/report.json` |
| M5 能力/导弹/能量罐拾取 | `place-room-27-pickup-slice` | strict match | — | `analysis/contract/place-room-27-pickup-slice/report.json` |
| M6 过门（门滚/换房） | `s2-s2-door` | fail(diverge)（仅 world.room f1326–1328 差，其余 match） | known-gap 9（+1/5 渲染） | `analysis/contract/s2-s2-door/report.json` |
| M7 电梯/换区 | `place-room-elevator-slice` | strict match（稳态）；转场段 known-gap 10 | known-gap 10 | `analysis/contract/place-room-elevator-slice/report.json` |
| M8 Kraid Boss | `place-room-kraid-slice` | fail(diverge) | known-gap 6/7/11 | `analysis/contract/place-room-kraid-slice/report.json` |
| M9 标题/密码/Game Over 屏 | `s5-title-flow`、`s5-password-flow`、`s5-gameover-password` | title match；password 恢复态 match；gameover fail(diverge) | known-gap 20；密码/GameOver 屏按 m22534/m22559 裁定不实现 | `analysis/contract/s5-*/report.json` |
| M10 结局 | `place-room-ending-slice` | fail(diverge) | known-gap 1/6/8/10/17/18 | `analysis/contract/place-room-ending-slice/report.json` |
| M11 全敌人 AI | 30 个 `place-room-enemy-*` 场景 + `s3-enemy-*`/`s4-drop-pickup` | fail(diverge) | known-gap 1/6/7/8 + 待修真差（§3） | `analysis/contract/place-room-enemy-*/report.json`、`docs/findings/enemy-ai-coverage.md` |
| M12 连续 y 轴跳跃 | `place-room-21-vjump-slice` | strict match（窗口 1000..1200） | known-gap 13（窗口外 f1208–1209） | `analysis/contract/place-room-21-vjump-slice/report.json` |
| M13 换房门行为 | `place-room-10-red-door-slice` | strict match | — | `analysis/contract/place-room-10-red-door-slice/report.json` |
| M14 红蓝门/雕像/最终路径 | `place-room-10-red-door-slice`、`place-room-statue-slice`、`place-room-tourian-route-slice` | 全部 strict match | 渲染差归 known-gap 5/14/16 | `analysis/contract/place-room-*/report.json` |
| M15 岩浆/地形伤害/重力服/高跳 | `place-room-10-highjump-slice`、`place-room-10-lava-slice`、`place-room-10-varia-slice` | highjump strict match；lava/varia fail(diverge) | known-gap 1/6/8/12 | `analysis/contract/place-room-10-*/report.json` |
| P1/P2 旧探针与敌人动画相位 | `place-room-21-slice` 渲染、`probe-r21`、`s3-enemy-*` | 非功能验收项（渲染/敌人相位旧探针） | known-gap 5/7/8 | `analysis/contract/probe-r21/report.json` |

**判定**：M1–M15 每行均已有功能用例；无未解释 fail；`not_covered` 仅历史探针 `killenemy`（已登记）。「原版 quirk / 已裁定不修」与「裁定不实现」的项不阻塞功能验收出口，但**待修真差（§3）需继续收敛**。

## 3 待修真差清单（不以相位放宽掩盖）

| 编号 | 帧号 / 字段 | 现象与证据 | 责任任务 / 状态 |
|---|---|---|---|
| known-gap 7 | `enemy.slots` 全窗；Crawler slot4/5、Squeept slot4、Dragon `enemy.projectile_slots` f1031–1400、Polyp `enemy.projectile_slots` 950–1400、Ridley 槽 1–4、Sidehopper/RipperI/Metroid/Rinka/Skree 目标槽 | 无整数 shift 可对齐（真差异或混合）；细节 `docs/findings/placement-provision-known-gaps.md` known-gap 7、`docs/findings/enemy-ai-coverage.md` 批次 A–D | Task 8 后（后续任务）：按层定位后修或登记原版 quirk |
| known-gap 11 | `place-room-kraid-slice` 窗口 850..1200 `enemy.slots`（Kraid 槽 0 f851 起 behavior/delay/anim_delay 差；f860 oracle 24/15/8 vs modern 90/13/4） | Kraid Boss AI/弹体行为时序 | Task 8 后（后续任务）：按层定位 |
| known-gap 13 | `place-room-21-vjump-slice` f1208–1209（窗口 1000..1200 外）`world.scroll_x`/`player.position_x` 1 帧相位（受击击退向左滚屏起拍） | 不得用 `phase_tolerance` 放宽（已评估无统一 k）；根因待定位 | 待根因定位/修复 |
| known-gap 12 | `place-room-10-lava-slice` / `place-room-10-varia-slice` `player.health` 首降 f973 vs f970（3 帧；FrameCount+2 不能单独解释） | 岩浆伤害相位，部分归 known-gap 8 | 待查未解释 1 帧 |
| known-gap 20 | `s5-title-flow` 渲染 f360 13272px（SamusIntro reveal 现代早 1 帧）；`s5-gameover-password` `player_died` modern f2403 vs oracle f3255 | 根因未入仓证；密码/GameOver 屏按 m22534/m22559 不实现 | 待证 root cause |
| known-gap 8 | FrameCount `$002D` 现代恒 +2（boot 首次 INC f17 vs NES f15、START 过渡、载入窗 hold 差）；影响 ending_kind 14 帧相位、credits 时序等 | 待修，但修正需改 boot 启动时序/载入窗机（红线，需立任务评估） | 待立任务 |

其他 known-gap（1/5/6/9/10/14/15/16/17/18/19）为已登记不修（相位/夹具/原版 quirk/红线）；详见 `docs/findings/placement-provision-known-gaps.md`。known-gap 8 见上表（待修，需任务）。

## 4 人看录像

- 录屏方式：用 `target/release/game-contract`（modern，`--kernel modern --contract-shots <dir>`，把场景 `shot_range` 扩到全段帧范围）采集逐帧 RGB，再 `ffmpeg` 合成 mp4（`-f rawvideo -pix_fmt rgb24 -s 256x240 -r 60 -vf crop=256:224:0:8 -c:v libx264 -pix_fmt yuv420p`）。脚本 `/tmp/record_gameplay.py`、日志 `/tmp/record_gameplay.log`；产物 `analysis/contract/_recordings/<scenario>.mp4`（`analysis/` 不入库，可再生）。
- 录制清单（13 条，覆盖移动/跳跃/射击/能力/导弹/拾取/竖滚显示/红门/敌人/电梯/结局）：
  - 基础移动/跳跃/射击：`s1-walk.mp4`（900 帧）、`s1-jump.mp4`（960 帧）、`s1-shoot.mp4`（960 帧）、`place-room-21-slice.mp4`（1250 帧）
  - 能力/导弹/高跳：`place-room-10-abilities-slice.mp4`（1400 帧）、`place-room-10-missile-slice.mp4`（1300 帧）、`place-room-10-highjump-slice.mp4`（1200 帧）
  - 拾取/竖滚显示：`place-room-27-pickup-slice.mp4`（1300 帧）
  - 门/敌人：`place-room-10-red-door-slice.mp4`（1600 帧）、`place-room-21-enemy-slice.mp4`（1250 帧）、`place-room-kraid-slice.mp4`（1800 帧）
  - 电梯/换区/最终路径：`place-room-tourian-route-slice.mp4`（3600 帧）
  - 结局链：`place-room-ending-slice.mp4`（3810 帧，覆盖 f800–4600：结局电梯 → EndGame → EndingType → credits 滚屏）
- 人看结论：**部分观看，待确认**（用户 m31185 验收出口=功能用例+人看录像）。【2026-12-29 用户裁定】13 条中用户只看过部分，不登记「人看录像通过」，保留待确认；退役按用户 m33845「通过后落地」指令推进，验收记录如实标注部分观看。观看完整后在此登记「已看/未看 + 异常项」。

## 5 复现

```bash
python3 tools/contract/run.py check
python3 tools/contract/run.py run <scenario-id> --kernel modern --build dev --bin target/release/game-contract --out-root analysis/contract --runs 1
python3 tools/contract/run.py compare --scenario <scenario-id> --oracle analysis/contract/<id>/oracle.jsonl --impl analysis/contract/<id>/impl.jsonl --report /tmp/report.json
```

> 本报告是**功能用例覆盖清单**，不是「行为空间已全覆盖」声明（D7）；`match` 只表示本场景观测窗口/字段一致，不代表整机语义完整。

