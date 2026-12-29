# 现代玩家动作素材登记（Phase 1）

- 日期：2026-12-30
- 状态：**占位阶段（Task 8）**；正式帧替换见 Task 9（`docs/superpowers/plans/2026-12-30-phase1-modern-player-actions.md`）。
- 范围：现代下蹲、斜上/斜下瞄准、空中向下/斜下瞄准与开火、斜向/向下弹道所需的精灵帧。
- 规范：不搬运 MZM 的 GBA 图形/数据（D5）；先查社区 NES 风格素材（记录来源、许可、下载指针），不可得则自制并按下表登记。

## 1. 占位阶段映射（Task 8）

占位帧复用现有 NES 帧表（`crates/game-render-nes/src/scene.rs::modern_samus_frame`），规则关闭或 `Standing + Forward` 时恒等，默认 NES 像素不变：

| 现代姿态/瞄准 | 占位规则 | 说明 |
|---|---|---|
| Standing + Forward（默认） | 恒等 | 原 NES 帧路径不变 |
| Crouching（任意瞄准） | 复用 Standing 帧（恒等） | 下蹲尚无独立帧 |
| 地面斜上/斜下/向下 | 复用 Forwards/Upwards 帧（恒等） | 与 `game-core` 当前 `anim_reset` 选择一致 |
| 空中 DiagonalUp | 跳跃帧 16/18 → 跳跃向上瞄准帧 56/57 | 借用「跳跃瞄准向上」帧作斜上占位 |
| 空中 DiagonalDown / Down | 跳跃向上瞄准帧 56/57 → 跳跃帧 16/18 | 避免沿用向上瞄准帧 |
| 空中 Up / Forward | 恒等 | 原有帧 |

弹道帧占位：斜向/向下导弹暂用帧 141；斜向/向下波束仍用水平波束帧 125（计划 Task 6/7 后续扩展波束轨迹）。相关证据见 spec §4.5 与 `crates/game-core/src/weapons.rs`。Salto 空中帧 23–26（跑跳/滚球空中 Salto0 阶段）未做占位映射，保持原 NES 帧不变。

## 2. 正式素材登记模板（Task 9 填写）

| 帧 ID | 动作/朝向 | 尺寸 | 来源 | 许可 | 指针 |
|---|---|---|---|---|---|
| TBD | 下蹲待机 | 8×8 / NES 调色板索引 | 待定 | 待定 | 待登记 |
| TBD | 下蹲开火 | 8×8 / NES 调色板索引 | 待定 | 待定 | 待登记 |
| TBD | 斜上瞄准/开火 | 8×8 / NES 调色板索引 | 待定 | 待定 | 待登记 |
| TBD | 斜下瞄准/开火 | 8×8 / NES 调色板索引 | 待定 | 待定 | 待登记 |
| TBD | 空中正下/斜下瞄准/开火 | 8×8 / NES 调色板索引 | 待定 | 待定 | 待登记 |
| TBD | 斜向/向下弹道 | 8×8 / NES 调色板索引 | 待定 | 待定 | 待登记 |

## 3. 证据指针

- 现有 NES 帧号与精灵数据：`refs/m1disasm/SRC/common_sprite_data.asm`（`ObjFramePtrTable` 顺序）；`crates/game-render-nes/src/scene.rs` 帧解码。
- 现代帧选择入口：`crates/game-render-nes/src/scene.rs::modern_samus_frame`（占位，Task 9 改为独立现代帧表模块）。
- 姿态/瞄准类型：`crates/game-domain/src/modern.rs`（`ModernPose`/`ModernAim`）；视图透传：`crates/game-render/src/view.rs`（`PlayerView.modern_pose`/`modern_aim`）、`crates/game-app/src/view.rs`。
