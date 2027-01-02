//! 现代玩家动作帧表选择（几何存于内容包帧表 `samus_modern`）。
//!
//! 选择条件（姿态/瞄准/开火帧 34/爆炸帧 53/空帧 0xF7 例外）保留在本渲染后端；
//! 站立/行走/跳跃的斜上瞄准复用 NES 原版上瞄整帧（身体+臂炮一体），不再把手臂
//! 图块贴到原版身体上；斜下/向下瞄准不造贴片，直接回退完整原版帧。
//! 具体几何元素由 `ContentPack.frames` 的 `FrameTable` 提供
//! （作者源 `data/content/frames/samus_modern.json`）。素材来源与许可登记见
//! `docs/findings/modern-player-action-assets.md`。

use game_render::{
    AssetKind, ContentPack, FrameElement, FrameTable, ModernAim, ModernPose, ShotDirection, Sprite,
    NES_SPRITES_ASSET_ID, PROJECT_ASSET_ID_BASE,
};

/// 现代玩家动作帧表名（`data/content/frames/samus_modern.json`）。
pub(crate) const TABLE_NAME: &str = "samus_modern";

/// 从已安装内容包中取现代帧表。
///
/// 帧表元素可引用 `asset == 6`（NES 精灵页）或项目 `SpritePage`（id >= 1000）；
/// 该表仍要求资产 6 已登记才启用（未登记时整张表不可用，渲染回退 NES 路径）。
/// 元素支持集与 `index < 256` 由 `ContentPack::validate` 强制。
pub(crate) fn frame_table(content: Option<&ContentPack>) -> Option<&FrameTable> {
    let content = content?;
    if !content
        .assets
        .iter()
        .any(|asset| asset.id == NES_SPRITES_ASSET_ID && asset.kind == AssetKind::SpritePage)
    {
        return None;
    }
    content.frames.iter().find(|table| table.name == TABLE_NAME)
}

fn frame_elements(table: Option<&FrameTable>, name: &str) -> Option<Vec<FrameElement>> {
    let frame = table?.frames.iter().find(|frame| frame.name == name)?;
    Some(frame.elements.clone())
}

/// 下蹲帧（躯干三行 + 手臂）。蹲姿不区分待机/开火：前向开火复用 `crouch_idle`，
/// 不绘制额外枪管；斜向/向下瞄准仍用对应瞄准帧。
/// 爆炸帧 53 / 空帧 0xF7 不套现代帧（返回 None 走原 NES 路径）。
pub(crate) fn crouch_tiles(
    table: Option<&FrameTable>,
    animation_frame: u8,
    pose: ModernPose,
    aim: ModernAim,
) -> Option<Vec<FrameElement>> {
    if pose != ModernPose::Crouching || animation_frame == 53 || animation_frame == 0xF7 {
        return None;
    }
    let name = match aim {
        ModernAim::DiagonalUp => "crouch_aim_diag_up",
        ModernAim::DiagonalDown => "crouch_aim_diag_down",
        ModernAim::Down => "crouch_aim_down",
        ModernAim::Forward | ModernAim::Up => "crouch_idle",
    };
    frame_elements(table, name)
}

/// 站立/行走/跳跃的斜上瞄准整帧（NES 上瞄整帧，非贴片）；斜下/向下不造贴片，
/// 返回 None 让渲染走完整原版 NES 帧。
pub(crate) fn aim_overlay(
    table: Option<&FrameTable>,
    animation_frame: u8,
    pose: ModernPose,
    aim: ModernAim,
) -> Option<Vec<FrameElement>> {
    if pose != ModernPose::Standing || animation_frame == 53 || animation_frame == 0xF7 {
        return None;
    }
    match aim {
        ModernAim::DiagonalUp => frame_elements(table, &format!("aim_diag_up_{animation_frame}")),
        ModernAim::DiagonalDown | ModernAim::Down | ModernAim::Forward | ModernAim::Up => None,
    }
}

/// 现代弹丸自制帧（斜向/向下导弹）；波束与常规弹复用现有圆球帧（返回 None）。
pub(crate) fn projectile_tiles(
    table: Option<&FrameTable>,
    direction: ShotDirection,
    frame_id: u8,
) -> Option<Vec<FrameElement>> {
    let name = match (direction, frame_id) {
        (ShotDirection::DiagonalUp, 37) => "projectile_diag_up_37",
        (ShotDirection::DiagonalUp, 38) => "projectile_diag_up_38",
        (ShotDirection::DiagonalDown, 37) => "projectile_diag_down_37",
        (ShotDirection::DiagonalDown, 38) => "projectile_diag_down_38",
        (ShotDirection::Downwards, 39 | 37 | 38) => "projectile_down_37_38_39",
        _ => return None,
    };
    frame_elements(table, name)
}

/// 把图块表放到场景锚点（`sx`/`sy` 为玩家/弹丸屏幕坐标，`mirror` 镜像朝左）。
///
/// 绘制 `asset == 6`（NES 精灵页，后端按 CHR 绘制）与 `asset >= PROJECT_ASSET_ID_BASE`
/// （项目 SpritePage PNG，现代渲染器按 PNG 绘制）的元素；其它资产类型跳过，
/// 避免按 tile 序号误读 NES 精灵。
pub(crate) fn place(tiles: &[FrameElement], sx: u8, sy: u8, mirror: bool) -> Vec<Sprite> {
    tiles
        .iter()
        .filter(|t| t.asset == NES_SPRITES_ASSET_ID || t.asset >= PROJECT_ASSET_ID_BASE)
        .map(|t| {
            let (dx, flip_h) = if mirror { (-t.x - 8, !t.flip_h) } else { (t.x, t.flip_h) };
            Sprite {
                x: i32::from(sx.wrapping_add(dx as u8)),
                y: i32::from(sy.wrapping_add(t.y as u8)),
                tile: t.index,
                palette: t.palette,
                flip_horizontal: flip_h,
                flip_vertical: t.flip_v,
                priority: false,
                asset: (t.asset != NES_SPRITES_ASSET_ID).then_some(t.asset),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_render::FrameDef;

    fn element(asset: u16, index: u16) -> FrameElement {
        FrameElement {
            asset,
            index,
            palette: 0,
            x: 0,
            y: 0,
            flip_h: false,
            flip_v: false,
            layer: 0,
        }
    }

    #[test]
    fn place_maps_nes_and_project_sprite_assets_and_skips_other_assets() {
        let sprites = place(&[element(6, 1), element(1000, 2), element(1, 3)], 10, 20, false);
        assert_eq!(sprites.len(), 2);
        assert_eq!((sprites[0].tile, sprites[0].asset), (1, None));
        assert_eq!((sprites[1].tile, sprites[1].asset), (2, Some(1000)));
    }

    #[test]
    fn crouch_forward_fire_reuses_idle_and_never_selects_extra_barrel() {
        let table = FrameTable {
            name: TABLE_NAME.to_string(),
            frames: vec![
                FrameDef {
                    name: "crouch_idle".to_string(),
                    bbox: None,
                    elements: vec![element(6, 0), element(6, 7)],
                },
                FrameDef {
                    name: "crouch_fire".to_string(),
                    bbox: None,
                    elements: vec![element(6, 0), element(6, 23)],
                },
            ],
        };
        let tiles = crouch_tiles(Some(&table), 34, ModernPose::Crouching, ModernAim::Forward).unwrap();
        assert_eq!(tiles.len(), 2);
        assert!(tiles.iter().all(|tile| tile.asset == 6 && tile.index != 23));
        assert_eq!(tiles, table.frames[0].elements);
    }
}
