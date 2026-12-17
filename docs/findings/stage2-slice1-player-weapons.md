# 阶段 2 切片 S1（玩家与武器）实施与复核记录

> 规格：`docs/spec/stage2-slice1-player-weapons.md`（通过 `v-spec2-s1` 复核，2026-12-17）。
> 计划：`docs/superpowers/plans/2026-12-17-stage2-slice1-player-weapons.md`。
> 上位：`docs/design/modern-rewrite-charter.md` §3–§4、`docs/design/modern-rewrite-development-plan.md` §5 切片 S1。

## 0. 规格/计划独立复核记录（2026-12-17）

计划与规格草案提交 `5da0e2a6`，经独立 verifier（只读、隔离 worktree、证伪立场）多轮复核：

| 轮次 | 对象 | 结论 | 阻断 / 修复 | 提交 |
|---|---|---|---|---|
| v-spec2-s1 | 5da0e2a6 | fail | B1–B8（`player_shot` 兼容/T1 基线、`player.action` 开场淡入映射、受击 `$73/$77` 语义、判死式、伤害 u16、provisions 落点、开火/炸弹相位与帧序、类型与归属）；首轮按「保留 `player_shot` 旧义 + 新增 `player_beam_fired`」修 | 180f398e |
| v-spec2-s1-r2 | 180f398e | fail | B3 DamageSource 三源方向/闪烁（旧 `weapon/projectile.rs:478/531-536/610-760`）；B7 开火/炸弹相位（`origin`/`facing` 需在位移前捕获）；B8 `InputIntent` 归属；其余非阻断 | 394d504c |
| v-spec2-s1-r3 | 394d504c | fail | B7 残留：Run 地面开火早于转向（旧 `samus/handler.rs:303-304/318-322`）须用转向前 `facing`；炸弹门 `speed_y==0 && !on_elevator` 须在物理前求值（旧 `:1543` 早于 `:1551`），WeaponSystem 不重查 post-tick | 071e8ce1 |
| v-spec2-s1-r4 | 071e8ce1 | pass | 另提 a/b/c 建议：`on_elevator` 字段、炸弹门仅 Rolling 路径、空中开火按 `anim_reset_index==0x35` | c3fe794d |
| v-spec2-s1-r4（增量） | c3fe794d | fail | r4 建议写入的两处括注与旧核心矛盾：①Standing+DOWN+B 同 tick 照常开火（有 MORPH 转滚），只不放置；②跑跳上升写下的 0x35 在下落 `disp>=0x18` 期间保持，`disp<0x18` 转 Jump 后才横射 | f8dcd22c |
| v-spec2-s1-r4（增量） | f8dcd22c | **pass** | 无阻断；非阻断观察（§8.2 #3 验收句可后续补；plan 简写；文档重复行无回归） | — |

核对读数：`f8dcd22c` 工作树干净；`gates/cli.py check` PASS=26 FAIL=0 SKIP=3 TOLERATED=1；规格 317 行、计划 318 行；计划未勾选 checkbox（实施中逐 Task 勾选）。
