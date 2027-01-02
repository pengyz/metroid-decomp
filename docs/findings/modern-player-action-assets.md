# 现代玩家动作素材登记（Phase 1）

- 日期：2026-12-30
- 状态：**正式素材（Task 9）**：现代帧由现有 CHR 图块重排组合（自制布局），独立模块
  `crates/game-render-nes/src/modern_frames.rs`；不读 ROM pack 帧表，不引入外部素材。
- 范围：现代下蹲、斜上/斜下瞄准、空中向下/斜下瞄准与开火、斜向/向下弹道所需的精灵帧。
- 规范：不搬运 MZM 的 GBA 图形/数据（D5）；先查社区 NES 风格素材（记录来源、许可、下载指针），
  不可得则自制并按下表登记。本次未取得可登记许可的社区现成素材，按优先级落为自制（图块重排）。

## 1. 现代自制帧表（Task 9）

> 【2027-01-02 更正】`crouch_*` 已在 `3254d82e` 改回 NES 帧16 重组（不再使用项目精灵页 1001/1002）；本次再收拢：去掉左侧延伸腿瓦片 8，膝瓦片 34/7 上提 2px 到 y=1，脚瓦片 50 保持 y=3。下蹲空闲/开火/瞄准分别为 7/8/8 个精灵；基础身位 bbox 16×24（含臂瞄准 bbox 20/20/16×24，空闲/开火 bbox 为 null）。帧表模块现为 `crates/game-render-scene/src/modern_frames.rs`（上文 `game-render-nes` 为历史路径）；下表首段为历史方案，以本条与 `data/content/frames/samus_modern.json` 为准。
> 【2027-01-02 更正】项目 Samus 占位精灵页 1001–1003 已全部删除；现代帧表只使用 NES 精灵页 asset 6。`crouch_fire` 帧已删除，蹲姿前向开火复用 `crouch_idle`（7 元素），不绘制额外枪管。蹲姿开火请求中心改为下蹲中心 +5（武器前向 -6 后，子弹位于立绘高度中点）。


帧表模块 `crates/game-render-nes/src/modern_frames.rs`。全部图块来自现有 CHR 图案表：
头 `13/14`、胸 `29/30`、腿 `59/60`、水平臂 `23`、竖直臂 `105`、
导弹左右半 `94/95`、导弹上下半 `20/36`；仅重排位置与翻转，无新图形。
规则关闭或 `Standing + Forward/Up` 不经过本模块，默认 NES 路径像素不变。

| 帧 | 组合（朝右基准） | 尺寸 |
|---|---|---|
| 下蹲待机 | 头 13/14@(-8,-12)/(0,-12)、胸 29/30@(-8,-4)/(0,-4)、腿 60/59 fh@(-8,4)/(0,4)、臂 23 fh@(4,-4) | 20×24（7 精灵；x[-8,+12) y[-12,+12)） |
| 下蹲开火 | 同上，臂 23 fh@(2,-4) | 同上 |
| 下蹲斜上瞄准 | 同上，臂 105 fh@(4,-12) | 同上 |
| 下蹲斜下瞄准 | 同上，臂 105 fh+fv@(4,-4) | 同上 |
| 下蹲向下瞄准 | 同上，臂 105 fh+fv@(-4,-4) | 同上 |
| 站立/行走/跳跃斜上瞄准 | 完整 NES 上瞄帧（身体+臂炮一体，如 43/48/56/57/64-66/70-72） | 不再剥离或贴片 |
| 站立/行走/跳跃斜下瞄准 | 完整 NES 原版帧（无斜下原版帧） | 不造贴片，回退原版 |
| 站立/行走/跳跃向下瞄准 | 完整 NES 原版帧（无向下原版帧） | 不造贴片，回退原版 |
| 斜上/斜下导弹 | 94/95 斜排（帧 37 朝右 / 38 朝左） | 16×16（2 精灵） |
| 向下导弹 | 20 fv 在下、36 fv 在上 | 8×16（2 精灵） |
| 波束/常规弹 | 复用 NES 帧 75/40 | — |

镜像朝左由 `place` 统一处理（`dx' = -dx - 8`、水平翻转取反），与 NES `place_disp` 一致。
爆炸帧 53 与空帧 0xF7 不走现代帧路径。

## 2. 许可与来源

- 全部图块是 ROM CHR 图案表已有 tile 的重新布局（随 BYO-ROM 资产，不新增版权数据入库）；
  重排布局为本项目自制。
- 没有搬运 MZM 的 GBA 图形/数据；没有引入外部素材文件。
- 验证：`cargo test -p game-render-nes --locked` 54 tests 通过。

## 3. 证据指针

- 帧表模块：`crates/game-render-nes/src/modern_frames.rs`
- 测试：`crates/game-render-nes/src/scene.rs` 的 `modern_crouch_and_aim_frames_use_recomposed_tiles`、
  `modern_frames_place_mirrors_and_keeps_default_pixels`、
  `modern_player_view_changes_samus_sprites_and_default_stays_identical`、
  `modern_projectile_directions_recompose_missile_sprites`
- 现有 NES 帧号与精灵数据：`refs/m1disasm/SRC/common_sprite_data.asm`（`ObjFramePtrTable` 顺序）；
  `crates/game-render-nes/src/scene.rs` 帧解码。
- 姿态/瞄准类型：`crates/game-domain/src/modern.rs`（`ModernPose`/`ModernAim`/`ShotDirection`）；
  视图透传：`crates/game-render/src/view.rs`（`PlayerView.modern_pose`/`modern_aim`、
  `ProjectileView.direction`）、`crates/game-app/src/view.rs`。
