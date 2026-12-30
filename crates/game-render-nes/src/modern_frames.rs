//! 现代玩家动作自制帧表（Phase 1 M5 Task 9）。
//!
//! 正式帧由现有 CHR 图块（头/胸/腿/手臂/弹丸）重排组合，不读 pack 帧表，
//! 独立于 NES 帧表；不搬运 MZM 图形。规则关闭或 `Standing + Forward/Up` 不经过
//! 本模块，默认 NES 路径像素不变。素材来源与许可登记见
//! `docs/findings/modern-player-action-assets.md`。

use game_render::{ModernAim, ModernPose, ShotDirection, Sprite};

/// 相对玩家锚点的 8×8 图块（朝右为基准；镜像由 `place` 统一处理）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameTile {
    pub dx: i32,
    pub dy: i32,
    pub tile: u16,
    pub flip_h: bool,
    pub flip_v: bool,
}

const fn tile(dx: i32, dy: i32, tile: u16, flip_h: bool, flip_v: bool) -> FrameTile {
    FrameTile {
        dx,
        dy,
        tile,
        flip_h,
        flip_v,
    }
}

/// 基准帧中属于“手臂”的图块（叠加现代手臂前移除，避免画两条手臂）：
/// 28/34 帧的手臂 tile 23；跑/跳开火帧 12-14/18 的手臂 73/74/75；
/// 上瞄帧 43/47/56/57/64 的竖直手臂 105。
const ARM_TILES: [u16; 5] = [23, 73, 74, 75, 105];

/// 下蹲躯干：头/胸/腿三行（下蹲中心 = 站立中心 + 4px，故相对锚点行距为 -12/-4/+4，
/// 顶 y-12、脚底 y+12 与站立帧脚底一致）。
const CROUCH_BODY: [FrameTile; 6] = [
    tile(-8, -12, 13, false, false),
    tile(0, -12, 14, false, false),
    tile(-8, -4, 29, false, false),
    tile(0, -4, 30, false, false),
    tile(-8, 4, 60, true, false),
    tile(0, 4, 59, true, false),
];

const CROUCH_ARM_IDLE: FrameTile = tile(4, -4, 23, true, false);
const CROUCH_ARM_FIRE: FrameTile = tile(2, -4, 23, true, false);
const CROUCH_ARM_DIAG_UP: FrameTile = tile(4, -12, 105, true, false);
const CROUCH_ARM_DIAG_DOWN: FrameTile = tile(4, -4, 105, true, true);
const CROUCH_ARM_DOWN: FrameTile = tile(-4, -4, 105, true, true);

const AIM_OVERLAY_DIAG_UP: FrameTile = tile(4, -16, 105, true, false);
const AIM_OVERLAY_DIAG_DOWN: FrameTile = tile(4, 0, 105, true, true);
const AIM_OVERLAY_DOWN: FrameTile = tile(-4, 0, 105, true, true);

/// 下蹲帧（躯干三行 + 手臂）。`animation_frame` 为 34（站立开火帧）表示开火臂。
/// 爆炸帧 53 / 空帧 0xF7 不套现代帧（返回 None 走原 NES 路径）。
pub(crate) fn crouch_tiles(animation_frame: u8, pose: ModernPose, aim: ModernAim) -> Option<Vec<FrameTile>> {
    if pose != ModernPose::Crouching || animation_frame == 53 || animation_frame == 0xF7 {
        return None;
    }
    let mut tiles = CROUCH_BODY.to_vec();
    tiles.push(match aim {
        ModernAim::DiagonalUp => CROUCH_ARM_DIAG_UP,
        ModernAim::DiagonalDown => CROUCH_ARM_DIAG_DOWN,
        ModernAim::Down => CROUCH_ARM_DOWN,
        ModernAim::Forward | ModernAim::Up => {
            if animation_frame == 34 {
                CROUCH_ARM_FIRE
            } else {
                CROUCH_ARM_IDLE
            }
        }
    });
    Some(tiles)
}

/// 站立/行走/跳跃的现代斜向/向下瞄准手臂（叠加在基准帧上，调用方先 `strip_arms`）。
pub(crate) fn aim_overlay(animation_frame: u8, pose: ModernPose, aim: ModernAim) -> Option<[FrameTile; 1]> {
    if pose != ModernPose::Standing || animation_frame == 53 || animation_frame == 0xF7 {
        return None;
    }
    match aim {
        ModernAim::DiagonalUp => Some([AIM_OVERLAY_DIAG_UP]),
        ModernAim::DiagonalDown => Some([AIM_OVERLAY_DIAG_DOWN]),
        ModernAim::Down => Some([AIM_OVERLAY_DOWN]),
        ModernAim::Forward | ModernAim::Up => None,
    }
}

/// 从基准帧精灵列表里移除 NES 手臂图块。
pub(crate) fn strip_arms(sprites: &mut Vec<Sprite>) {
    sprites.retain(|sprite| !ARM_TILES.contains(&sprite.tile));
}

/// 现代弹丸自制帧（斜向/向下导弹）；波束与常规弹复用现有圆球帧（返回 None）。
pub(crate) fn projectile_tiles(direction: ShotDirection, frame_id: u8) -> Option<Vec<FrameTile>> {
    match (direction, frame_id) {
        (ShotDirection::DiagonalUp, 37) => Some(vec![tile(0, -8, 94, true, false), tile(-8, 0, 95, true, false)]),
        (ShotDirection::DiagonalUp, 38) => Some(vec![tile(-8, -8, 94, false, false), tile(0, 0, 95, false, false)]),
        (ShotDirection::DiagonalDown, 37) => Some(vec![tile(0, 0, 94, true, false), tile(-8, -8, 95, true, false)]),
        (ShotDirection::DiagonalDown, 38) => Some(vec![tile(-8, 0, 94, false, false), tile(0, -8, 95, false, false)]),
        (ShotDirection::Downwards, 39 | 37 | 38) => {
            Some(vec![tile(-4, 0, 20, false, true), tile(-4, -8, 36, false, true)])
        }
        _ => None,
    }
}

/// 把图块表放到场景锚点（`sx`/`sy` 为玩家/弹丸屏幕坐标，`mirror` 镜像朝左）。
pub(crate) fn place(tiles: &[FrameTile], sx: u8, sy: u8, mirror: bool) -> Vec<Sprite> {
    tiles
        .iter()
        .map(|t| {
            let (dx, flip_h) = if mirror {
                (-t.dx - 8, !t.flip_h)
            } else {
                (t.dx, t.flip_h)
            };
            Sprite {
                x: i32::from(sx.wrapping_add(dx as u8)),
                y: i32::from(sy.wrapping_add(t.dy as u8)),
                tile: t.tile,
                palette: 0,
                flip_horizontal: flip_h,
                flip_vertical: t.flip_v,
                priority: false,
            }
        })
        .collect()
}
