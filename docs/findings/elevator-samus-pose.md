# 电梯乘梯 Samus 正面站姿与隔帧绘制（2026-12-28）

> 触发：用户 m32811 观看 `place-room-tourian-route-slice.mp4`：「萨姆斯的站姿不对，和萨姆斯出场的姿势一致才对；电梯上如果按上，萨姆斯也应该保持这个姿势，而不是向上举枪」。
> 修复提交：`935a49d1`（sim：`begin_elevator_ride` 置 `ANIM_FRONT`；乘梯中不按方向键改动作）、`2c5f6908`（app：乘梯移动相位偶数 `draw_frame_count` 帧不画 Samus）。

## 结论（A 级）

- **乘梯正面站姿**：`ElevatorIdle 07:D7D1`（`refs/m1disasm/SRC/prg7_engine.asm:4842-4848`）触发时 `inc Elevator.status`、`Samus.status = sa_Elevator`、`jsr SetSamusAnim(ObjAnim_SamusFront=$04)`；`ObjectAnimIndexTbl[4]=7`（`refs/m1disasm/SRC/common_sprite_data.asm`）→ 电梯上 Samus 为正面站姿（与开场 `SamusIntro` 出场姿势同款）。
- **乘梯中方向键不改动作**：`GoSamusHandler 07:CC1A`（`prg7_engine.asm:2718-2731`）把 `Samus.status=9`（`sa_Elevator`）分派到 `SamusElevator 07:D423`（`:4169-4228`）；`SamusElevator` 不处理 Stand/Jump/方向键/开火输入（乘梯中按方向键/开火不改动作）。到站 `ElevatorStop 07:D94E`（`:5089-5114`）才 `Samus.status=sa_Stand; jsr SetSamusStand`，`SetSamusStand 07:CF55`（`:3359-3381`）按 `BUTTON_UP` 才进 `SetSamusPntUp 07:CF77`。
- **乘梯隔帧绘制**：`SamusElevator` 对 `Elevator.status ∈ {2,3,4,6,8,9}` 执行 `lda FrameCount; lsr; bcc RTS_X064`（偶数帧直接返回、不写 OAM），仅奇数 `FrameCount` 帧 `AnimDrawObject`；`status=5`（FadeOut）/`7`（FadeIn）走 `Lx063` 绕过门控每帧绘制。
- 现代根因：`crates/game-rules-nes/src/player.rs begin_elevator_ride` 未按 NES 设 `set_samus_anim(ANIM_FRONT)`，且 `tick_with_room` 的 `PlayerAction::Elevator => {}` 不推进动画、`PlayerView.hidden` 仅判 `Exploding`。

## 渲染验证（route 场景，oracle `/tmp/route-oracle-shots/png` vs 现代 `/tmp/verify-shots3`）

固定框非黑像素（Samus x=112..143,y=95..127；平台 x=112..143,y=128..135；oracle 对应 y 减 8）：

| 帧 | 现代 Samus / 平台 | oracle Samus / 平台 | 结论 |
|---|---|---|---|
| f1798 | 295 / 232 | 295 / 232 | 一致 |
| f1799 | 275 / 66 | 275 / 67 | 1px 差（既存脚部形态） |
| f1800（触发拍） | 305 / 232 | 295 / 232 | **不一致（既存 OAM 阴影/姿态时序差）** |
| f1801 | 0 / 64 | 0 / 64 | 一致（Samus 隐藏、平台未画） |
| f1802 | 276 / 256 | 276 / 256 | 一致（正面站姿） |
| f1803 | 0 / 64 | 0 / 64 | 一致 |
| f1804 | 256 / 228 | 256 / 228 | 一致 |

目视：f1802/f1900/f2300 双端均为电梯上正面站姿；f2500 到站后站姿一致。

## 提交说明更正（2026-12-28）

- 采样框口径：`935a49d1` 正文「f1802 像素带 167/54」为早期采样框（x96..160；Samus y88..113、平台 y119..127）口径，`2c5f6908` 正文「f1802 218/360」为较宽采样框（x80..176；Samus y95..119 得 218、平台 y115..130 得 360）口径；本文件表格用固定框（Samus x112..143,y95..127；平台 x112..143,y128..135）得 276/256。三种口径均显示双端一致，非矛盾。

- `935a49d1` 消息中 `ElevatorStop 07:D8E6` 应为 **`07:D94E`**（`:5089`）；
- `SetSamusStand 07:CC5C` 应为 **`07:CF55`**（`:3359`；`07:CC36` 是 `SamusStand`）；
- 「`:3788-3796` handler 表（sa_Elevator=9 无 handler）」应为：`:3788-3799` 是 `SamusStand` 尾部 `JumpEngine` 表（entry 9=ExitSub）；全局分派在 `GoSamusHandler 07:CC1A`，`status=9` 明确有 `SamusElevator`（`:2718-2731`）。
- 「乘梯全程正面站姿」对 NES 是过度陈述：`ElevatorScrollY` 进入 status 5 时设 `SamusFadeOutArea`（`:4934-4944`）、`ElevatorD8BF` 进入 status 7 时设 `SamusFadeInArea`（`:5044-5055`）；现代 `crates/game-rules-nes/src/elevator.rs` 只写了电梯对象的 `passenger_anim_*` 字段、未改玩家动画，属既存缺口（非本修复引入）。

## 残留已知差（登记于 `docs/findings/placement-provision-known-gaps.md` 已知差 10 补注）

1. **平台侧 status 5/7 语义**：`crates/game-render-nes/src/scene.rs:715-729 elevator_sprites` 对所有相位统一 `draw_frame_count & 1 != 1` 跳过；NES 平台规则为 status 5 `ElevatorFade` `inc` 到 6 → `AnimDrawObject` **每帧画**（`:4963-4978`）、status 6 `ElevatorD8BF` 不调 `DrawElevator`（不画，`:4980-5059`）、status 7 `inc` 到 8 → `jmp DrawElevator`（仍奇数帧才画，`:4965-4974`）。`SceneView/ElevatorView` 未携带相位。
2. **Samus 触发/到站拍 OAM 边界**：`scene_view` 以整拍结束后的 `player.action` 判定隐藏，而 NES 在当拍 `UpdateSamus` 按当时 `Samus.status` 写 OAM、`UpdateElevator` 在之后改状态。偶数帧触发拍（现代已隐藏、NES 仍 Stand 每帧画）与偶数帧到站拍（现代不隐藏、NES 仍 sa_Elevator 奇数门控）可能差 1 帧。route 场景因触发拍 f1800 为奇数且到站相位已错位未暴露。
3. **FadeOut/FadeIn 乘客动画**：`SamusFadeOutArea`/`SamusFadeInArea` 未移植到现代玩家动画；当前现代在这些相位仍为 `ANIM_FRONT`。
4. **known-gap 10 反相**：Samus 隔帧隐藏已并入 `draw_frame_count` 奇偶语义（与平台同源）；`place-room-elevator-slice` 等场景 `draw_frame_count` 与 NES `FrameCount` 奇偶反相时，Samus 会与平台一起反相（不修复 vs oracle 的奇偶差）。

## 测试

- `crates/game-rules-nes/src/player.rs`：`elevator_ride_keeps_front_standing_pose_and_ignores_up_until_stop`（先置 `ANIM_STAND` 再 `begin_elevator_ride` 断言 `ANIM_FRONT`/`anim_index`/`anim_delay`，奇数帧推进、偶数帧不推进）。
- `crates/game-app/src/view.rs`：`elevator_ride_hides_samus_on_even_draw_frames_and_fade_phases_stay_visible`（驱动 Sim 进入 $8F 电梯：奇/偶帧隐藏与 FadeOut 偶数帧可见）；`elevator_ride_fade_in_phase_stays_visible_on_even_frames`（普通电梯 area0 room11→area1：走完 FadeOut→Transition→FadeIn→ArrivalMove→Stop，断言 FadeIn 偶数帧仍绘制 Samus 且 ArrivalMove/Stop 均观测到后才结束）。两个测试均用 `Sim::new().expect(...)`（无静默跳过）；删掉 `FadeIn` 分支时后者失败（已实测）。
