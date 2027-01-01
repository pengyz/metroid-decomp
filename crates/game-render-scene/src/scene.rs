//! 共享场景投影：把应用层中立 `SceneView` 转成 `Scene`。
//!
//! 调色板、对象精灵帧流与 NES 专属小精灵标记封装在本 crate；由
//! `game-render-nes`（NES 诊断）与 `game-render-modern`（默认现代渲染）共享。

use crate::content_assets::{enemy_frame_off, enemy_frames, enemy_place_off, enemy_places, sprite_data};
use game_data::assets::{OBJ_FRAME_PTR_TABLE, OBJ_PLACE_PTR_TABLE};
use game_render::{
    CameraOffset, DoorKind, DoorSide, DoorView, EnemyExplosionView, EnemyView, Facing, ItemView, Scene,
    SceneProjection, SceneView, ScreenView, SkreeProjectileView, Sprite, StatueView, TileGrid, TileRef, WideView,
};

use crate::modern_frames;
use crate::palette::RoomPalette;
use crate::SMALL_SPRITE_FLAG;

/// 精灵数据笔块基址（帧/位件指针均为绝对地址）。
const SPRITE_DATA_BASE: u16 = 34162;

fn sprite_blob(addr: u16) -> u8 {
    let off = usize::from(addr.wrapping_sub(SPRITE_DATA_BASE));
    sprite_data().get(off).copied().unwrap_or(255)
}

fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
    let lo = *data.get(off)?;
    let hi = *data.get(off + 1)?;
    Some(u16::from(lo) | (u16::from(hi) << 8))
}

/// 旧 `ExplodeIndexTbl 07:E049`：爆炸动画 Y 位移组偏移（Top/Middle/Bottom）。
const EXPLODE_INDEX_TABLE: [u8; 3] = [0, 24, 48];
/// 旧 `ExplodePlacementTbl 07:E04C`：爆炸动画 Y 位移表
/// （Top/Middle/Bottom 各 24 字节；索引 = 组偏移 + `ObjectCounter` − 1）。
const EXPLODE_PLACEMENT_TABLE: [u8; 72] = [
    0xFC, 0xF8, 0xF4, 0xF0, 0xEE, 0xEC, 0xEA, 0xE8, 0xE7, 0xE6, 0xE6, 0xE5, 0xE5, 0xE4, 0xE4, 0xE3, 0xE5, 0xE7, 0xE9,
    0xEB, 0xEF, 0xF3, 0xF7, 0xFB, 0xFE, 0xFC, 0xFA, 0xF8, 0xF6, 0xF4, 0xF2, 0xF0, 0xEE, 0xED, 0xEB, 0xEA, 0xE9, 0xE8,
    0xE7, 0xE6, 0xE6, 0xE6, 0xE6, 0xE6, 0xE8, 0xEA, 0xEC, 0xEE, 0xFE, 0xFC, 0xFA, 0xF8, 0xF7, 0xF6, 0xF5, 0xF4, 0xF3,
    0xF2, 0xF1, 0xF1, 0xF0, 0xF0, 0xEF, 0xEF, 0xEF, 0xEF, 0xEF, 0xEF, 0xF0, 0xF0, 0xF1, 0xF2,
];

/// 旧 `ExplodeYDisplace 07:DF7B` / `ExplodeXDisplace 07:DFB8`：place 字节高半字节
/// 为 0x8 时按 `ObjectCounter` 计算爆炸精灵的位移（含静态 place 偏移与镜像翻转：
/// 翻转时 `NegativeDisplacement = -(v + 8)`，同 `place_disp`）。
fn explode_displacement(place: u8, static_displacement: u8, counter: u8, flip_flags: u8, is_y: bool) -> i8 {
    let value: i32 = if is_y {
        let group = usize::from((place & 0x0E) >> 1).min(EXPLODE_INDEX_TABLE.len() - 1);
        let index = usize::from(EXPLODE_INDEX_TABLE[group]) + usize::from(counter.saturating_sub(1));
        i32::from(EXPLODE_PLACEMENT_TABLE[index.min(EXPLODE_PLACEMENT_TABLE.len() - 1)] as i8)
            + i32::from(static_displacement as i8)
    } else {
        let magnitude = i32::from(counter) * 2;
        let signed = if place & 1 != 0 { magnitude } else { -magnitude };
        signed + i32::from(static_displacement as i8)
    };
    let flip_bit = if is_y { 0x80 } else { 0x40 };
    let value = if flip_flags & flip_bit != 0 {
        -(value + 8)
    } else {
        value
    };
    value as i8
}

fn frame_sprites(frame_id: usize, screen_x: u8, screen_y: u8) -> Vec<Sprite> {
    frame_sprites_with_override(frame_id, screen_x, screen_y, None)
}

fn door_object_control(door: &DoorView) -> u8 {
    let palette = match door.kind {
        DoorKind::Red => 0,
        DoorKind::Blue | DoorKind::BlueWithMusicSwap => 1,
        DoorKind::Missile => 2,
    };
    let mirror = ((door.slot & 16) ^ 16) & 16;
    palette | 128 | 32 | mirror
}

fn decode_sprite_stream<F, G>(
    frame_byte: F,
    place_byte: G,
    ctrl: u8,
    obj_cntrl: Option<u8>,
    screen_x: u8,
    screen_y: u8,
    explode_counter: Option<u8>,
) -> Vec<Sprite>
where
    F: Fn(u16) -> u8,
    G: Fn(u16) -> u8,
{
    let mut attr = if let Some(obj) = obj_cntrl.filter(|o| o & 128 != 0) {
        (ctrl & 192) | (obj & 127)
    } else {
        ((ctrl >> 4) & 3) | (ctrl & 192) | 32
    };
    // 旧 `ObjDrawFrame 07:DE4A` place7 特例：`(Temp05_Cntrl & 0x3F) | ExplodeRotationTbl[ObjectCounter & 3]`。
    if let Some(counter) = explode_counter {
        if ctrl & 0x0F == 7 {
            attr = (attr & 0x3F) | crate::oam_impl::EXPLODE_ROTATION[(counter & 3) as usize];
        }
    }
    let mirror = if obj_cntrl.is_some_and(|o| o & 16 != 0) {
        64u8
    } else {
        0
    };
    let flip_flags = ctrl ^ mirror;
    let mut frame_i: u16 = 3;
    let mut place_i: u16 = 0;
    let mut sx = screen_x;
    let mut sy = screen_y;
    let mut out = Vec::new();
    loop {
        let b = frame_byte(frame_i);
        if b < 252 {
            let (dy, dx) = if let Some(counter) = explode_counter.filter(|_| place_byte(place_i) & 0xF0 == 0x80) {
                (
                    explode_displacement(
                        place_byte(place_i),
                        place_byte(place_i.wrapping_add(12)),
                        counter,
                        flip_flags,
                        true,
                    ),
                    explode_displacement(
                        place_byte(place_i.wrapping_add(1)),
                        place_byte(place_i.wrapping_add(13)),
                        counter,
                        flip_flags,
                        false,
                    ),
                )
            } else {
                (
                    crate::oam_impl::place_disp(place_byte(place_i), flip_flags, true),
                    crate::oam_impl::place_disp(place_byte(place_i.wrapping_add(1)), flip_flags, false),
                )
            };
            let final_attr = attr ^ mirror;
            out.push(Sprite {
                x: i32::from(sx.wrapping_add(dx as u8)),
                y: i32::from(sy.wrapping_add(dy as u8)),
                tile: u16::from(b),
                palette: final_attr & 3,
                flip_horizontal: final_attr & 64 != 0,
                flip_vertical: final_attr & 128 != 0,
                priority: final_attr & 32 == 0,
                asset: None,
            });
            place_i += 2;
            frame_i += 1;
        } else if b == 252 {
            sy = sy.wrapping_add(frame_byte(frame_i.wrapping_add(1)));
            sx = sx.wrapping_add(frame_byte(frame_i.wrapping_add(2)));
            frame_i += 3;
        } else if b == 253 {
            let raw = frame_byte(frame_i.wrapping_add(1));
            attr = crate::oam_impl::new_ctrl_byte(raw, obj_cntrl.unwrap_or(0));
            frame_i += 2;
        } else if b == 254 {
            place_i += 2;
            frame_i += 1;
        } else {
            break;
        }
        if frame_i > 64 {
            break;
        }
    }
    out
}

fn frame_sprites_with_override(frame_id: usize, screen_x: u8, screen_y: u8, obj_cntrl: Option<u8>) -> Vec<Sprite> {
    frame_sprites_with_explode(frame_id, screen_x, screen_y, obj_cntrl, None)
}

fn frame_sprites_with_explode(
    frame_id: usize,
    screen_x: u8,
    screen_y: u8,
    obj_cntrl: Option<u8>,
    explode_counter: Option<u8>,
) -> Vec<Sprite> {
    let data = sprite_data();
    if frame_id >= 252 {
        return Vec::new();
    }
    let Some(fptr) = read_u16_le(data, usize::from(OBJ_FRAME_PTR_TABLE) + frame_id * 2) else {
        return Vec::new();
    };
    let ctrl = sprite_blob(fptr);
    let Some(place_ptr) = read_u16_le(data, usize::from(OBJ_PLACE_PTR_TABLE) + usize::from(ctrl & 15) * 2) else {
        return Vec::new();
    };
    decode_sprite_stream(
        |i| sprite_blob(fptr.wrapping_add(i)),
        |i| sprite_blob(place_ptr.wrapping_add(i)),
        ctrl,
        obj_cntrl,
        screen_x,
        screen_y,
        explode_counter,
    )
}

fn enemy_screen_y(y: u8, scroll_y: u8, horizontal: bool, hi: u8, ppuctrl: u8) -> u8 {
    if horizontal {
        return y;
    }
    let mut sy = y.wrapping_sub(scroll_y);
    if (hi ^ ppuctrl) & 1 != 0 && y < scroll_y {
        sy = sy.wrapping_sub(0x10);
    }
    sy
}

/// 旧 `IsObjectVisible 07:DFDF`：按给定滚动（`ScrollX/ScrollY` 与 `PPUCTRL_ZP` 显示页）
/// 计算对象的屏幕坐标可见性；`radius_x` 取帧数据第 3 字节（`ObjDrawFrame` 写入
/// `Objects.0.radiusX`）。异名表分支的边界判定保留旧 bug 语义
/// （`radius_x + screen_y < 0xF0` 等）。
fn visible_at(
    x: u8,
    y: u8,
    radius_x: u8,
    name_table_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    display_page: u8,
    horizontal: bool,
) -> bool {
    let screen_y = y.wrapping_sub(scroll_y);
    let screen_x = x.wrapping_sub(scroll_x);
    let same_nt = (name_table_page ^ display_page) & 1 == 0;
    if horizontal {
        let carry = x >= scroll_x;
        if !same_nt {
            if carry {
                return false;
            }
            return u16::from(radius_x) + u16::from(screen_x) < 0x100;
        }
        if !carry {
            return false;
        }
        return radius_x < screen_x;
    }
    let carry = y >= scroll_y;
    if !same_nt {
        if carry {
            return false;
        }
        let sy2 = screen_y.wrapping_sub(16);
        return radius_x.wrapping_add(sy2) < 0xF0;
    }
    if !carry {
        return false;
    }
    radius_x < screen_y
}

/// 旧 `IsObjectVisible 07:DFDF`：敌人/投射物按**绘制滚动**（`draw_scroll_*`，即
/// `UpdateWorld` 中 `UpdateAllEnemies`/`UpdateSamusProjectiles` 执行时的 `ScrollX/ScrollY`）
/// 计算屏幕坐标与可见性。
fn object_visible(x: u8, y: u8, radius_x: u8, name_table_page: u8, view: &SceneView) -> bool {
    visible_at(
        x,
        y,
        radius_x,
        name_table_page,
        view.draw_scroll_x,
        view.draw_scroll_y,
        view.draw_display_page,
        view.horizontal,
    )
}

fn enemy_visible(enemy: &EnemyView, view: &SceneView) -> bool {
    object_visible(enemy.x, enemy.y, enemy.radius_x, enemy.name_table_page, view)
}

fn enemy_object_control(enemy: &EnemyView, draw_frame_count: u8) -> Option<u8> {
    match enemy.status {
        6 => Some(0x80 | 0x20),
        5 => Some(0x80 | 0x20 | ((draw_frame_count & 2) >> 1)),
        _ if enemy.special_attributes & 0x80 != 0 => Some(0x80 | 0x03 | 0x20),
        _ => None,
    }
}

fn enemy_sprites(enemies: &[EnemyView], view: &SceneView, fine_x: i32, fine_y: i32) -> Vec<Sprite> {
    let area = view.area;
    let frames = enemy_frames(area);
    let places = enemy_places(area);
    let mut out = Vec::new();
    for enemy in enemies {
        if enemy.status == 0 || enemy.anim_frame == 0xFF || !enemy_visible(enemy, view) {
            continue;
        }
        let table2 = enemy.anim_frame & 0x80 != 0;
        let frame_idx = usize::from(enemy.anim_frame & 0x7F) + if table2 { 128 } else { 0 };
        let Some((fo, fl)) = enemy_frame_off(area, frame_idx) else {
            continue;
        };
        if fl == 0 {
            continue;
        }
        let frame_byte = |i: u16| -> u8 { frames.get(fo as usize + usize::from(i)).copied().unwrap_or(0xFF) };
        let ctrl = frame_byte(0);
        let place_idx = usize::from(ctrl & 0x0F).min(127);
        let Some((po, pl)) = enemy_place_off(area, place_idx) else {
            continue;
        };
        let place_byte = |i: u16| -> u8 {
            if usize::from(i) >= pl as usize {
                0
            } else {
                places.get(po as usize + usize::from(i)).copied().unwrap_or(0)
            }
        };
        let sy = enemy_screen_y(
            enemy.y,
            view.draw_scroll_y,
            view.horizontal,
            enemy.name_table_page,
            view.draw_display_page,
        );
        let sx = enemy.x.wrapping_sub(view.draw_scroll_x);
        let obj_cntrl = enemy_object_control(enemy, view.draw_frame_count);
        for mut sprite in decode_sprite_stream(frame_byte, place_byte, ctrl, obj_cntrl, sx, sy, None) {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

/// 敌人爆炸子槽精灵（旧 `UpdateAllEnemyExplosions 07:FA9D` → `UpdateEnemyExplosion` →
/// `AnimDrawEnemy`（`AnimDelay=3`）+ `DrawEnemy 07:DD8B`）。
///
/// 绘制发生在 `UpdateSamus` 之后 → 屏幕坐标/可见性用当前 `scroll_*`/`display_page`。
/// 爆炸槽不更新 `radius_x` 字段，帧数据第 3 字节是当拍 `DrawEnemy` 写入的半径；
/// `ObjectCntrl` 在 `UpdateEnemyExplosion` 里固定为 `0x80` → 属性覆写为
/// palette 0、前景（NES 属性 bit5=0；本渲染器 `Sprite.priority=true`），翻转位取帧 ctrl。帧号为 `FrameNone(0xF7)` 时不画。
fn enemy_explosion_sprites(
    explosions: &[EnemyExplosionView],
    view: &SceneView,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let area = view.area;
    let frames = enemy_frames(area);
    let places = enemy_places(area);
    let mut out = Vec::new();
    for explosion in explosions {
        if explosion.anim_frame == 0xFF || explosion.anim_frame == 0xF7 {
            continue;
        }
        let table2 = explosion.anim_frame & 0x80 != 0;
        let frame_idx = usize::from(explosion.anim_frame & 0x7F) + if table2 { 128 } else { 0 };
        let Some((fo, fl)) = enemy_frame_off(area, frame_idx) else {
            continue;
        };
        if fl == 0 {
            continue;
        }
        let frame_byte = |i: u16| -> u8 { frames.get(fo as usize + usize::from(i)).copied().unwrap_or(0xFF) };
        let ctrl = frame_byte(0);
        let radius_x = frame_byte(2);
        if !visible_at(
            explosion.x,
            explosion.y,
            radius_x,
            explosion.name_table_page,
            view.scroll_x,
            view.scroll_y,
            view.display_page,
            view.horizontal,
        ) {
            continue;
        }
        let place_idx = usize::from(ctrl & 0x0F).min(127);
        let Some((po, pl)) = enemy_place_off(area, place_idx) else {
            continue;
        };
        let place_byte = |i: u16| -> u8 {
            if usize::from(i) >= pl as usize {
                0
            } else {
                places.get(po as usize + usize::from(i)).copied().unwrap_or(0)
            }
        };
        let sy = enemy_screen_y(
            explosion.y,
            view.scroll_y,
            view.horizontal,
            explosion.name_table_page,
            view.display_page,
        );
        let sx = explosion.x.wrapping_sub(view.scroll_x);
        for mut sprite in decode_sprite_stream(frame_byte, place_byte, ctrl, Some(0x80), sx, sy, None) {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

/// Skree 爆体弹精灵（旧 `UpdateAllSkreeProjectiles 07:FBDD` → `UpdateSkreeProjectile` →
/// `ObjDrawFrame 07:DE4A`，帧 `_id_ObjFrame_SkreeProjectile = 0x5A`）。
///
/// 单 8x8 精灵（帧 `ObjFrame_SkreeProjectile`：`ctrl=(3<<4)|place4`、radius 4/4、
/// tile `$F2`）；`UpdateAllSkreeProjectiles` 在 `UpdateAllEnProjectiles` 之后、
/// `UpdateAllDoors` 之前执行，屏幕坐标/可见性用当前 `scroll_*`/`display_page`。
fn skree_projectile_sprites(
    projectiles: &[SkreeProjectileView],
    view: &SceneView,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    const OBJ_FRAME_SKREE_PROJECTILE: usize = 0x5A;
    let Some(radius_x) = frame_radius_x(OBJ_FRAME_SKREE_PROJECTILE) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for projectile in projectiles {
        if !visible_at(
            projectile.x,
            projectile.y,
            radius_x,
            projectile.name_table_page,
            view.scroll_x,
            view.scroll_y,
            view.display_page,
            view.horizontal,
        ) {
            continue;
        }
        let sx = projectile.x.wrapping_sub(view.scroll_x);
        let sy = enemy_screen_y(
            projectile.y,
            view.scroll_y,
            view.horizontal,
            projectile.name_table_page,
            view.display_page,
        );
        for mut sprite in frame_sprites(OBJ_FRAME_SKREE_PROJECTILE, sx, sy) {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

/// 帧数据里的水平半径（旧 `ObjDrawFrame`: `radiusX = frame[2]`；用于 `IsObjectVisible`）。
fn frame_radius_x(frame_id: usize) -> Option<u8> {
    if frame_id >= 252 {
        return None;
    }
    let data = sprite_data();
    let fptr = read_u16_le(data, usize::from(OBJ_FRAME_PTR_TABLE) + frame_id * 2)?;
    Some(sprite_blob(fptr.wrapping_add(2)))
}

/// 玩家投射物精灵（旧 `UpdateSamusProjectiles` → `DrawBullet`/`DrawBomb` →
/// `AnimDrawObject`/`ObjDrawFrame`）。
///
/// 绘制发生在 `UpdateSamus` 的移动/滚屏之前 → 屏幕坐标用绘制滚动（`draw_scroll_*`）。
/// `Objects.0.hi` 是跨页位（`projectile.name_table_page`）：横滚房 X 跨 0/256 回绕时
/// 与显示页异页；竖滚房异页时 `IsObjectVisible 07:DFDF`/绘制 Y 会再减 0x10
/// （见 `enemy_screen_y`）。
fn projectile_sprites(
    projectiles: &[game_render::ProjectileView],
    view: &SceneView,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let frame_table = modern_frames::frame_table(view.content.as_deref());
    let mut out = Vec::new();
    for projectile in projectiles {
        let frame_id = usize::from(projectile.anim_frame);
        // 旧 `ObjDrawFrame 07:DE4A` 只对精确的 `_id_FrameNone`（0xF7）跳过不画；
        // 0xFF 是本实现「新槽尚未经 `UpdateObjAnim 07:DC8F` 写帧」的哨兵
        // （NES 在该槽生成拍不把它写进 OAM）。
        if frame_id == 0xF7 || frame_id == 0xFF {
            continue;
        }
        let Some(radius_x) = frame_radius_x(frame_id) else {
            continue;
        };
        let x = projectile.position_x as u8;
        let y = projectile.position_y as u8;
        if !object_visible(x, y, radius_x, projectile.name_table_page, view) {
            continue;
        }
        let sx = x.wrapping_sub(view.draw_scroll_x);
        let sy = enemy_screen_y(
            y,
            view.draw_scroll_y,
            view.horizontal,
            projectile.name_table_page,
            view.draw_display_page,
        );
        let sprites = match modern_frames::projectile_tiles(frame_table, projectile.direction, projectile.anim_frame) {
            Some(tiles) => modern_frames::place(&tiles, sx, sy, false),
            None => frame_sprites(frame_id, sx, sy),
        };
        for mut sprite in sprites {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

/// 地图上的 PowerUp 道具球精灵（旧 `UpdateAllPowerUps 07:DB37` → `UpdateOnePowerUp
/// 07:DB42` → `ObjDrawFrame`）。
///
/// 绘制发生在 `UpdateWorld` 的 `UpdateSamus`（含移动/滚屏）与 `DisplayHUD` 之后
/// → 屏幕坐标与可见性用**当前滚动**（`scroll_*`/`display_page`），不是 `draw_scroll_*`。
/// 帧号 = `(type & 0x0F) | ObjFrame_BombItem(0x50)`；`ObjectCntrl = 0x80 |
/// ((FrameCount >> 1) & 3)`（每两帧轮换调色板 0..3）；光束类道具把第二个精灵的调色板
/// 固定为 0（Long/Wave）或 1（Ice）（旧 `SpriteRAM.1.attrib` 改写）。
/// PowerUp 道具球调色板相位：`UpdateAllPowerUps` 在 `UpdateWorld` 内以 NES
/// `FrameCount` bit1..2 取色，绘制发生在 `inc FrameCount` 之前，故用
/// `view.draw_frame_count`。
fn item_palette(draw_frame_count: u8) -> u8 {
    (draw_frame_count >> 1) & 3
}

fn item_sprites(items: &[ItemView], view: &SceneView, fine_x: i32, fine_y: i32) -> Vec<Sprite> {
    const OBJ_FRAME_BOMB_ITEM: u8 = 0x50;
    let mut out = Vec::new();
    for item in items {
        let frame_id = usize::from(OBJ_FRAME_BOMB_ITEM | (item.kind & 0x0F));
        let Some(radius_x) = frame_radius_x(frame_id) else {
            continue;
        };
        if !visible_at(
            item.x,
            item.y,
            radius_x,
            item.name_table_page,
            view.scroll_x,
            view.scroll_y,
            view.display_page,
            view.horizontal,
        ) {
            continue;
        }
        let sx = item.x.wrapping_sub(view.scroll_x);
        let sy = enemy_screen_y(
            item.y,
            view.scroll_y,
            view.horizontal,
            item.name_table_page,
            view.display_page,
        );
        let palette = item_palette(view.draw_frame_count);
        let mut sprites = frame_sprites_with_override(frame_id, sx, sy, Some(0x80 | palette));
        let beam_palette = match item.kind {
            7 => Some(1u8),     // pu_ICEBEAM
            2 | 6 => Some(0u8), // pu_LONGBEAM / pu_WAVEBEAM
            _ => None,
        };
        if let Some(beam_palette) = beam_palette {
            if let Some(second) = sprites.get_mut(1) {
                second.palette = beam_palette;
                second.flip_horizontal = false;
                second.flip_vertical = false;
                second.priority = true;
            }
        }
        for mut sprite in sprites {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

fn samus_screen_coords(
    position_x: i32,
    position_y: i32,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
    name_table_page: u8,
    display_page: u8,
) -> (u8, u8) {
    let sx = (position_x as u8).wrapping_sub(scroll_x);
    let py = position_y as u8;
    let sy = if horizontal {
        py
    } else {
        let mut sy = py.wrapping_sub(scroll_y);
        // 旧 `VertScrollCheck 07:DFF6` / `ObjDrawFrame 07:DE4A`：竖滚异名表且
        // `y < ScrollY` 时按 `y - ScrollY - 0x10` 回绕（mod 240 在 u8 上的补码），
        // 与 `enemy_screen_y`/`visible_at` 同规则；否则 `-16` 缺失会把 Samus
        // 精灵多画 16px（旧 `crates/legacy-core/src/present_nes/oam.rs` 同分支）。
        if (name_table_page ^ display_page) & 1 != 0 && py < scroll_y {
            sy = sy.wrapping_sub(0x10);
        }
        sy
    };
    (sx, sy)
}

/// 玩家精灵帧解码：朝左时按旧 `SetMirrorCntrlBit` 给 `ObjectCntrl` 置 bit4
/// （镜像位 0x10）；旧 `ObjDrawFrame` 对正面帧（`animFrame == SamusFront` = 7）
/// 强制清镜像位，故正面帧始终不镜像。
pub(crate) fn samus_frame_sprites(
    animation_frame: u8,
    screen_x: u8,
    screen_y: u8,
    mirror: bool,
    explode_counter: Option<u8>,
) -> Vec<Sprite> {
    // `_id_FrameNone`（0xF7）：旧 `ObjDrawFrame 07:DE4A` 走 `ClearObjectCntrl`，
    // 受击闪烁（`CheckHealthStatus` 偶帧隐藏）与死亡等路径都用它表示不绘制。
    if animation_frame == 0xF7 {
        return Vec::new();
    }
    let obj_cntrl = if mirror && animation_frame != 7 {
        Some(0x10)
    } else {
        None
    };
    // 爆炸动画帧 `ObjFrame_SamusExplode`（53）的 `place7` 特例需要 `ObjectCounter`
    // 选择 `ExplodePlacementTbl` 位移与旋转位；其他帧保持普通 place 解码。
    frame_sprites_with_explode(
        usize::from(animation_frame),
        screen_x,
        screen_y,
        obj_cntrl,
        if animation_frame == 53 { explode_counter } else { None },
    )
}

fn object_screen_coords(
    local_x: u8,
    local_y: u8,
    page: u8,
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
) -> (i32, i32) {
    let rel = (page ^ display_page) & 1;
    if horizontal {
        let x = i32::from(local_x) - i32::from(scroll_x) + i32::from(rel) * 256;
        (x, i32::from(local_y))
    } else {
        let y = i32::from(local_y) - i32::from(scroll_y) + i32::from(rel) * 240;
        (i32::from(local_x), y)
    }
}

fn on_screen(screen_x: i32, screen_y: i32) -> bool {
    (-64..272).contains(&screen_x) && (-64..256).contains(&screen_y)
}

fn door_sprites(
    doors: &[DoorView],
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let mut out = Vec::new();
    for door in doors {
        if !door.drawn {
            continue;
        }
        let local_x: u8 = if matches!(door.side, DoorSide::Left) { 16 } else { 240 };
        // 旧 `ObjDrawFrame 07:DE4A`：`animFrame` 为 `FrameNone(0xF7)` 时走
        // `GotoClearObjectCntrl` 不绘制本帧；门动画由 UpdateObjAnim 先推进再画。
        // 显式跳过 0xF7/0xFF（与 projectile_sprites 一致）：FrameNone 的帧指针是
        // 越界值 0xFD44，靠首字节 255 解码空，不该依赖越界解码。
        let frame_id = door.anim_frame;
        if frame_id == 0xF7 || frame_id == 0xFF {
            continue;
        }
        // 旧 `DrawDoor` → `AnimDrawObject` → `ObjDrawFrame 07:DE4A`：先用帧数据
        // 第 3 字节（`radiusX`）调 `IsObjectVisible 07:DFDF`，再写 OAM。门的
        // `radiusX` 随帧变化（关帧 $08 / 开合帧 $04），且同一名表分支按
        // `radius_x < screen_x` 判定；`UpdateAllDoors` 晚于 `UpdateSamus`，
        // 故用当前 tick 的 `scroll_*`/`display_page`，不是 `draw_scroll_*`。
        let Some(radius_x) = frame_radius_x(usize::from(frame_id)) else {
            continue;
        };
        if !visible_at(
            local_x,
            104,
            radius_x,
            door.page,
            scroll_x,
            scroll_y,
            display_page,
            horizontal,
        ) {
            continue;
        }
        let (sx, sy) = object_screen_coords(local_x, 104, door.page, display_page, scroll_x, scroll_y, horizontal);
        let obj_cntrl = Some(door_object_control(door));
        for mut sprite in frame_sprites_with_override(usize::from(frame_id), sx as u8, sy as u8, obj_cntrl) {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

fn elevator_sprites(
    elevator: Option<game_render::ElevatorView>,
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
    draw_frame_count: u8,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let Some(elevator) = elevator else {
        return Vec::new();
    };
    if draw_frame_count & 1 != 1 {
        return Vec::new();
    }
    let (sx, sy) = object_screen_coords(
        elevator.position_x,
        elevator.position_y,
        elevator.page,
        display_page,
        scroll_x,
        scroll_y,
        horizontal,
    );
    if !on_screen(sx, sy) {
        return Vec::new();
    }
    frame_sprites(usize::from(elevator.anim_frame), sx as u8, sy as u8)
        .into_iter()
        .map(|mut sprite| {
            sprite.x += fine_x;
            sprite.y += fine_y;
            sprite
        })
        .collect()
}

/// 雕像精灵（旧 `UpdateAllStatues 07:D9D4` → `UpdateStatue 07:DA1A` →
/// `ObjDrawFrame 07:DE4A`；OAM 写入序在 `UpdateElevator` 之后、敌人爆炸之前）。
///
/// `UpdateStatue` 用 `StatueAnimFrameTable 07:DA3B` 选帧（Kraid=101/Ridley=102），
/// 并按 `KraidStatueStatus`/`RidleyStatueStatus` 决定闪烁：状态 0 或 bit7 置位
/// （已抬起）时总显示；否则只在奇数 `FrameCount` 帧显示（`lda FrameCount; lsr;
/// bcc RTS_X127`）。绘制发生在 `UpdateSamus` 之后，屏幕坐标/可见性用当前滚动。
fn statue_sprites(statues: &[StatueView], view: &SceneView, fine_x: i32, fine_y: i32) -> Vec<Sprite> {
    let display_page = view.display_page & 1;
    let mut out = Vec::new();
    for statue in statues {
        if statue.status != 0 && statue.status & 0x80 == 0 && view.draw_frame_count & 1 == 0 {
            continue;
        }
        let Some(radius_x) = frame_radius_x(usize::from(statue.frame_id)) else {
            continue;
        };
        if !visible_at(
            statue.x,
            statue.y,
            radius_x,
            statue.name_table_page,
            view.scroll_x,
            view.scroll_y,
            display_page,
            view.horizontal,
        ) {
            continue;
        }
        let sy = enemy_screen_y(
            statue.y,
            view.scroll_y,
            view.horizontal,
            statue.name_table_page,
            display_page,
        );
        let sx = statue.x.wrapping_sub(view.scroll_x);
        for mut sprite in frame_sprites(usize::from(statue.frame_id), sx, sy) {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

/// NES 后端投影：持有房间调色板状态与标题/菜单素材缓存。
pub struct ModernSceneProjection {
    palette: Option<RoomPalette>,
    title: Option<crate::title::TitleAssets>,
    last_palette: Option<[u8; 32]>,
}

impl ModernSceneProjection {
    pub fn new() -> Self {
        Self {
            palette: None,
            title: None,
            last_palette: None,
        }
    }

    /// 把 `SceneView`（gameplay）投影为 `Scene` 与视口细偏移。
    fn project_game(&mut self, view: &SceneView) -> (Scene, i32, i32) {
        let frame_table = modern_frames::frame_table(view.content.as_deref());
        let scroll_x = i32::from(view.scroll_x);
        let scroll_y = i32::from(view.scroll_y);
        let (fine_x, fine_y) = if view.smooth {
            (scroll_x.rem_euclid(8), scroll_y.rem_euclid(8))
        } else {
            (0, 0)
        };
        let base_x = scroll_x - fine_x;
        let base_y = scroll_y - fine_y;
        let columns = if fine_x == 0 { 32 } else { 33 };
        let rows = if fine_y == 0 { 30 } else { 31 };
        let display_page = view.display_page & 1;
        let has_tilesets = view.layout.tileset.is_some()
            || view
                .other_layout
                .as_ref()
                .is_some_and(|layout| layout.tileset.is_some());
        let mut cells = Vec::with_capacity(columns * rows);
        let mut tilesets = if has_tilesets {
            Vec::with_capacity(columns * rows)
        } else {
            Vec::new()
        };
        for ty in 0..rows {
            for tx in 0..columns {
                let wx_full = base_x + i32::try_from(tx * 8).unwrap_or(0);
                let wy_full = base_y + i32::try_from(ty * 8).unwrap_or(0);
                let carry_x = ((wx_full / 256) & 1) as u8;
                let carry_y = ((wy_full / 240) & 1) as u8;
                let page = (display_page ^ carry_x ^ carry_y) & 1;
                let layout = if page == (view.active_page & 1) {
                    &view.layout
                } else {
                    view.other_layout.as_ref().unwrap_or(&view.layout)
                };
                let col = u16::try_from(wx_full.rem_euclid(256) / 8).unwrap_or(0);
                let row = u16::try_from(wy_full.rem_euclid(240) / 8).unwrap_or(0);
                cells.push(layout.cell(col, row).unwrap_or(TileRef { tile: 0, palette: 0 }));
                if has_tilesets {
                    tilesets.push(layout.tileset);
                }
            }
        }
        let background = TileGrid {
            columns: u16::try_from(columns).unwrap_or(32),
            rows: u16::try_from(rows).unwrap_or(30),
            cells,
            tilesets,
        };
        if self.palette.is_none() {
            self.palette = RoomPalette::for_area(view.area);
        }
        let palette_applied = self
            .palette
            .as_mut()
            .map(|state| state.apply_request(view.area, view.palette_request))
            .unwrap_or(false);
        let (palette_background, palette_sprite, backdrop) = if palette_applied {
            self.palette.as_ref().map(RoomPalette::colors).unwrap_or_default()
        } else {
            crate::palette::room_palette_for_area(view.area, view.palette_request).unwrap_or((
                [[game_render::Rgb::default(); 4]; 4],
                [[game_render::Rgb::default(); 4]; 4],
                game_render::Rgb::default(),
            ))
        };
        let mut sprites = Vec::new();
        if let Some(player) = view.player {
            // OAM 写入顺序 = 旧 `UpdateWorld 07:CB29` 调用序（低编号在前、优先显示，
            // 故 `present.rs` 的 claimed 掩码按 `scene.sprites` 顺序裁决覆盖）：
            // UpdateAllEnemies 07:F345 → UpdateSamusProjectiles 07:D4BF → UpdateSamus 07:CC0D
            // →（AreaRoutine/Mellows：当前未投影）→ UpdateElevator 07:D7B3
            // → UpdateAllStatues 07:D9D4 → UpdateAllEnemyExplosions 07:FA9D
            // → UpdateAllEnProjectiles 07:F93B（Skree 已投影）→ UpdateAllDoors
            // → DisplayHUD 07:E0C1 → UpdateAllPowerUps 07:DB37。
            // 普通敌人与敌弹各自由 `view.rs` 按槽 5→0 投影。
            sprites.extend(enemy_sprites(&view.enemies, view, fine_x, fine_y));
            sprites.extend(projectile_sprites(&view.projectiles, view, fine_x, fine_y));
            let (sx, sy) = samus_screen_coords(
                player.position_x,
                player.position_y,
                view.scroll_x,
                view.scroll_y,
                view.horizontal,
                player.name_table_page,
                display_page,
            );
            // 旧 `SamusDead2`（Exploding）每 tick 只 `dec animDelay`，不调用
            // `ObjDrawFrame`，故该阶段不写入 Samus 精灵。`ObjDrawFrame 07:DE4A`
            // 在写 OAM 前调用 `IsObjectVisible 07:DFDF`：`Samus.hi`（玩家跨页位）
            // 与当前显示页不同页时按跨页可见性裁剪（场景注入后 `Samus.hi=0` 而
            // 门滚翻到页 1 即不绘制 Samus，见 docs/findings/placement-provision-known-gaps.md）。
            let player_visible = !player.hidden
                && frame_radius_x(usize::from(player.animation_frame)).is_some_and(|radius_x| {
                    visible_at(
                        player.position_x as u8,
                        player.position_y as u8,
                        radius_x,
                        player.name_table_page,
                        view.scroll_x,
                        view.scroll_y,
                        display_page,
                        view.horizontal,
                    )
                });
            if player_visible {
                let mirror = player.facing == Facing::Left;
                // 现代下蹲/斜向向下瞄准走数据驱动帧表（aim 帧已由导出器展开为
                // 去手臂基准帧 + 现代手臂整帧）；其余走原 NES 帧表。
                let mut drawn = match modern_frames::crouch_tiles(
                    frame_table,
                    player.animation_frame,
                    player.modern_pose,
                    player.modern_aim,
                ) {
                    Some(tiles) => modern_frames::place(&tiles, sx, sy, mirror),
                    None => match modern_frames::aim_overlay(
                        frame_table,
                        player.animation_frame,
                        player.modern_pose,
                        player.modern_aim,
                    ) {
                        Some(tiles) if player.animation_frame == 7 => {
                            // 旧 NES 渲染对正面帧 7 有 `mirror && animation_frame != 7`
                            // 例外（正面帧不镜像），现代手臂叠加仍按朝向镜像。
                            let (base, arm): (Vec<_>, Vec<_>) =
                                tiles.iter().cloned().partition(|element| element.layer == 0);
                            let mut drawn = modern_frames::place(&base, sx, sy, false);
                            drawn.extend(modern_frames::place(&arm, sx, sy, mirror));
                            drawn
                        }
                        Some(tiles) => modern_frames::place(&tiles, sx, sy, mirror),
                        None => samus_frame_sprites(
                            player.animation_frame,
                            sx,
                            sy,
                            mirror,
                            Some(player.explode_draw_counter),
                        ),
                    },
                };
                for sprite in &mut drawn {
                    sprite.x += fine_x;
                    sprite.y += fine_y;
                }
                sprites.extend(drawn);
            }
            sprites.extend(elevator_sprites(
                view.elevator,
                display_page,
                view.scroll_x,
                view.scroll_y,
                view.horizontal,
                view.draw_frame_count,
                fine_x,
                fine_y,
            ));
            sprites.extend(statue_sprites(&view.statues, view, fine_x, fine_y));
            sprites.extend(enemy_explosion_sprites(&view.enemy_explosions, view, fine_x, fine_y));
            sprites.extend(enemy_sprites(&view.enemy_projectiles, view, fine_x, fine_y));
            sprites.extend(skree_projectile_sprites(&view.skree_projectiles, view, fine_x, fine_y));
            sprites.extend(door_sprites(
                &view.doors,
                display_page,
                view.scroll_x,
                view.scroll_y,
                view.horizontal,
                fine_x,
                fine_y,
            ));
            for hud in &view.hud_sprites {
                let mut sprite = *hud;
                sprite.tile |= SMALL_SPRITE_FLAG;
                sprites.push(sprite);
            }
            sprites.extend(item_sprites(&view.items, view, fine_x, fine_y));
        }
        (
            Scene {
                background_layers: Vec::new(),
                overlays: Vec::new(),
                background,
                sprites,
                palette_background,
                palette_sprite,
                backdrop,
            },
            fine_x,
            fine_y,
        )
    }

    /// 宽视口连续世界取景：先按 NES 单屏投影取得精灵/调色板与细偏移，
    /// 再用 `world.pages` 重建覆盖整个视口的背景网格。
    fn project_wide_game(&mut self, view: &SceneView, wide: &WideView) -> (Scene, i32, i32) {
        let (mut scene, fine_x, fine_y) = self.project_game(view);
        if wide.viewport_width <= 256 || wide.pages.is_empty() {
            return (scene, fine_x, fine_y);
        }
        if let Some(camera) = wide.camera {
            if camera.x != i32::from(view.scroll_x) || camera.y != i32::from(view.scroll_y) {
                return self.project_wide_camera(view, wide, camera, scene);
            }
        }
        let scroll_x = i32::from(view.scroll_x);
        let scroll_y = i32::from(view.scroll_y);
        let base_x = scroll_x - fine_x;
        let base_y = scroll_y - fine_y;
        let columns = u16::try_from((i32::from(wide.viewport_width) + fine_x + 7) / 8).unwrap_or(32);
        let rows = u16::try_from((240 + fine_y + 7) / 8).unwrap_or(30);
        // NES 单屏窗口（与 `project_game` 完全相同的列/行范围）必须逐格一致：
        // 页奇偶进位、`active_page` 与 `other_layout` 的选用沿用 `project_game`，
        // 不能假定显示页布局的世界格就等于 `wide.map_x`（滚动刚触发 `pending_room`
        // 的一帧里 `other_layout_cell` 还可能是旧邻房，见 verifier-s2 P1 回归）。
        let nes_columns = if fine_x == 0 { 32 } else { 33 };
        let display_page = view.display_page & 1;
        let mut cells = Vec::with_capacity(usize::from(columns) * usize::from(rows));
        let mut tilesets = Vec::new();
        let mut has_tilesets = false;
        for ty in 0..rows {
            for tx in 0..columns {
                let (tile, tileset) = if i32::from(tx) < nes_columns {
                    let wx_full = base_x + i32::from(tx) * 8;
                    let wy_full = base_y + i32::from(ty) * 8;
                    let carry_x = ((wx_full / 256) & 1) as u8;
                    let carry_y = ((wy_full / 240) & 1) as u8;
                    let page = (display_page ^ carry_x ^ carry_y) & 1;
                    let layout = if page == (view.active_page & 1) {
                        &view.layout
                    } else {
                        view.other_layout.as_ref().unwrap_or(&view.layout)
                    };
                    let col = u16::try_from(wx_full.rem_euclid(256) / 8).unwrap_or(0);
                    let row = u16::try_from(wy_full.rem_euclid(240) / 8).unwrap_or(0);
                    (
                        layout.cell(col, row).unwrap_or(TileRef { tile: 0, palette: 0 }),
                        layout.tileset,
                    )
                } else {
                    let wx = i32::from(wide.map_x) * 256 + base_x + i32::from(tx) * 8;
                    let wy = i32::from(wide.map_y) * 240 + base_y + i32::from(ty) * 8;
                    let cell_x = u8::try_from(wx.div_euclid(256)).unwrap_or(0);
                    let cell_y = u8::try_from(wy.div_euclid(240)).unwrap_or(0);
                    let col = u16::try_from(wx.rem_euclid(256) / 8).unwrap_or(0);
                    let row = u16::try_from(wy.rem_euclid(240) / 8).unwrap_or(0);
                    let page = wide
                        .pages
                        .iter()
                        .find(|page| page.map_x == cell_x && page.map_y == cell_y);
                    (
                        page.and_then(|page| page.grid.cell(col, row))
                            .unwrap_or(TileRef { tile: 0, palette: 0 }),
                        page.and_then(|page| page.grid.tileset),
                    )
                };
                cells.push(tile);
                if tileset.is_some() {
                    has_tilesets = true;
                }
                tilesets.push(tileset);
            }
        }
        if !has_tilesets {
            tilesets.clear();
        }
        scene.background = TileGrid {
            columns,
            rows,
            cells,
            tilesets,
        };
        (scene, fine_x, fine_y)
    }
}

impl ModernSceneProjection {
    /// 相机取景宽屏：视口左上角以相机像素偏移为基准，从世界图格取所有列。
    ///
    /// 精灵仍由 NES 投影按 scroll 放置（`project_game` 输出已加 NES fine），
    /// 渲染器再减本函数返回的相机 fine；因此给非小精灵补差
    /// `(scroll - nes_fine) - (camera - camera_fine)`，使其最终落在
    /// `world - camera` 屏幕坐标。HUD 小精灵（`SMALL_SPRITE_FLAG`）固定屏幕坐标，
    /// 不平移。（现代相机与精灵坐标系完全解耦属后续切片。）
    fn project_wide_camera(
        &mut self,
        view: &SceneView,
        wide: &WideView,
        camera: CameraOffset,
        mut scene: Scene,
    ) -> (Scene, i32, i32) {
        let (nes_fine_x, nes_fine_y) = if view.smooth {
            (
                i32::from(view.scroll_x).rem_euclid(8),
                i32::from(view.scroll_y).rem_euclid(8),
            )
        } else {
            (0, 0)
        };
        let fine_x = if view.smooth { camera.x.rem_euclid(8) } else { 0 };
        let fine_y = if view.smooth { camera.y.rem_euclid(8) } else { 0 };
        let base_x = camera.x - fine_x;
        let base_y = camera.y - fine_y;
        let columns = u16::try_from((i32::from(wide.viewport_width) + fine_x + 7) / 8).unwrap_or(32);
        let rows = u16::try_from((240 + fine_y + 7) / 8).unwrap_or(30);
        let mut cells = Vec::with_capacity(usize::from(columns) * usize::from(rows));
        let mut tilesets = Vec::new();
        let mut has_tilesets = false;
        for ty in 0..rows {
            for tx in 0..columns {
                let wx = i32::from(wide.map_x) * 256 + base_x + i32::from(tx) * 8;
                let wy = i32::from(wide.map_y) * 240 + base_y + i32::from(ty) * 8;
                let cell_x = u8::try_from(wx.div_euclid(256)).unwrap_or(0);
                let cell_y = u8::try_from(wy.div_euclid(240)).unwrap_or(0);
                let col = u16::try_from(wx.rem_euclid(256) / 8).unwrap_or(0);
                let row = u16::try_from(wy.rem_euclid(240) / 8).unwrap_or(0);
                let page = wide
                    .pages
                    .iter()
                    .find(|page| page.map_x == cell_x && page.map_y == cell_y);
                let tile = page
                    .and_then(|page| page.grid.cell(col, row))
                    .unwrap_or(TileRef { tile: 0, palette: 0 });
                cells.push(tile);
                let tileset = page.and_then(|page| page.grid.tileset);
                if tileset.is_some() {
                    has_tilesets = true;
                }
                tilesets.push(tileset);
            }
        }
        if !has_tilesets {
            tilesets.clear();
        }
        scene.background = TileGrid {
            columns,
            rows,
            cells,
            tilesets,
        };
        let nes_base_x = i32::from(view.scroll_x) - nes_fine_x;
        let nes_base_y = i32::from(view.scroll_y) - nes_fine_y;
        let dx = nes_base_x - base_x;
        let dy = nes_base_y - base_y;
        if dx != 0 || dy != 0 {
            for sprite in &mut scene.sprites {
                if sprite.tile & SMALL_SPRITE_FLAG != 0 {
                    continue;
                }
                sprite.x += dx;
                sprite.y += dy;
            }
        }
        (scene, fine_x, fine_y)
    }
}

impl SceneProjection for ModernSceneProjection {
    fn project(&mut self, view: &ScreenView) -> (Scene, i32, i32) {
        match view {
            ScreenView::Game(view) => {
                let result = self.project_game(view);
                self.last_palette = self.palette.as_ref().map(|palette| *palette.bytes());
                result
            }
            ScreenView::Title(title) => {
                if self.title.is_none() {
                    self.title = crate::title::TitleAssets::load();
                }
                let (scene, bytes) = crate::title::project_title(
                    self.title.as_ref(),
                    title.visible,
                    title.fade_step,
                    title.star_override,
                );
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
            ScreenView::Menu(menu) => {
                if self.title.is_none() {
                    self.title = crate::title::TitleAssets::load();
                }
                let (scene, bytes) = crate::title::project_menu(self.title.as_ref(), menu.selection, menu.show_cursor);
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
            ScreenView::Intro(intro) => {
                let (scene, bytes) =
                    crate::title::project_intro(&intro.layout, intro.samus.as_ref(), intro.samus_palette_stage);
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
            ScreenView::Entering(entering) => {
                let (scene, bytes) = crate::title::project_entering(&entering.layout, entering.room_visible);
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
        }
    }

    fn project_wide(&mut self, view: &ScreenView, wide: &WideView) -> (Scene, i32, i32) {
        match view {
            ScreenView::Game(game) => {
                let result = self.project_wide_game(game, wide);
                self.last_palette = self.palette.as_ref().map(|palette| *palette.bytes());
                result
            }
            _ => self.project(view),
        }
    }

    fn palette_bytes(&self) -> Option<[u8; 32]> {
        self.last_palette
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_render::{
        AssetKind, AssetRef, AssetSource, ContentPack, DoorKind, DoorSide, DoorView, ElevatorView, EnteringView,
        FrameElement, FrameTable, IntroView, ModernAim, ModernPose, PlayerView, ProjectileView, RoomGraph,
        ShotDirection, CONTENT_SCHEMA_VERSION,
    };
    use std::sync::Arc;

    fn assets_ready_for_test() -> bool {
        if game_data::assets::ensure_ready() {
            return true;
        }
        eprintln!("SKIP: NES 资产包不可用（需要 assets/metroid.pack 或 METROID_PACK），跳过该 NES 渲染测试");
        false
    }

    fn modern_content() -> Arc<ContentPack> {
        let table: FrameTable = serde_json::from_str(include_str!("../../../data/content/frames/samus_modern.json"))
            .expect("samus_modern frame table parses");
        Arc::new(ContentPack {
            schema_version: CONTENT_SCHEMA_VERSION,
            areas: Vec::new(),
            grids: Vec::new(),
            rooms: Vec::new(),
            graph: RoomGraph::default(),
            assets: vec![
                AssetRef {
                    id: 6,
                    name: "nes.sprites".to_string(),
                    kind: AssetKind::SpritePage,
                    sha256: "test".to_string(),
                    byte_len: 0,
                    source: AssetSource::GeneratedFromRom {
                        rom_sha256: "test".to_string(),
                    },
                    license: None,
                    attribution: None,
                },
                AssetRef {
                    id: 1001,
                    name: "modern.sprite.samus_crouch".to_string(),
                    kind: AssetKind::SpritePage,
                    sha256: "test".to_string(),
                    byte_len: 0,
                    source: AssetSource::ProjectFile {
                        path: "assets/sprites/modern_samus_crouch_1001.png".to_string(),
                    },
                    license: Some("CC0-1.0".to_string()),
                    attribution: Some("metroid-decomp project".to_string()),
                },
                AssetRef {
                    id: 1002,
                    name: "modern.sprite.samus_crouch_fire".to_string(),
                    kind: AssetKind::SpritePage,
                    sha256: "test".to_string(),
                    byte_len: 0,
                    source: AssetSource::ProjectFile {
                        path: "assets/sprites/modern_samus_crouch_fire_1002.png".to_string(),
                    },
                    license: Some("CC0-1.0".to_string()),
                    attribution: Some("metroid-decomp project".to_string()),
                },
                AssetRef {
                    id: 1003,
                    name: "modern.sprite.samus_aim_diag_up".to_string(),
                    kind: AssetKind::SpritePage,
                    sha256: "test".to_string(),
                    byte_len: 0,
                    source: AssetSource::ProjectFile {
                        path: "assets/sprites/modern_samus_aim_diag_up_1003.png".to_string(),
                    },
                    license: Some("CC0-1.0".to_string()),
                    attribution: Some("metroid-decomp project".to_string()),
                },
            ],
            frames: vec![table],
            checksum: String::new(),
        })
    }

    #[test]
    fn door_object_control_applies_palette_and_mirror() {
        if !assets_ready_for_test() {
            return;
        }
        let plain = frame_sprites(48, 100, 100);
        assert!(!plain.is_empty());
        for (obj_cntrl, palette) in [(129, 1), (128, 0), (130, 2)] {
            let sprites = frame_sprites_with_override(48, 100, 100, Some(obj_cntrl | 32));
            assert!(!sprites.is_empty());
            assert!(
                sprites.iter().all(|s| s.palette == palette && !s.priority),
                "ObjectCntrl={obj_cntrl:#x} 应全部使用类型调色板与 BG 后优先级"
            );
        }
        let base = frame_sprites_with_override(48, 100, 100, Some(129 | 32));
        let mirrored = frame_sprites_with_override(48, 100, 100, Some(129 | 32 | 16));
        assert_eq!(base.len(), mirrored.len());
        for (b, m) in base.iter().zip(&mirrored) {
            assert_eq!(m.flip_horizontal, !b.flip_horizontal);
        }
        let door = DoorView {
            page: 0,
            side: DoorSide::Left,
            kind: DoorKind::Missile,
            slot: 16,
            phase: 4,
            anim_frame: 0,
            drawn: true,
        };
        assert_eq!(door_object_control(&door), 2 | 128 | 32);
    }

    #[test]
    fn samus_screen_coordinates_wrap_low_byte_and_page_scroll() {
        assert_eq!(samus_screen_coords(399, 176, 0, 0, true, 0, 0), (143, 176));
        assert_eq!(samus_screen_coords(128, 176, 0, 100, true, 0, 0), (128, 176));
        assert_eq!(
            samus_screen_coords(128, 50, 0, 100, false, 0, 0),
            (128, 50u8.wrapping_sub(100))
        );
        assert_eq!(object_screen_coords(16, 104, 1, 0, 200, 0, true), (72, 104));
        assert_eq!(object_screen_coords(16, 104, 0, 0, 200, 0, true), (-184, 104));
    }

    #[test]
    fn samus_screen_coordinates_vertical_other_nametable_subtracts_16() {
        // 同页（hi == display_page）不适用 -0x10：保持 `y - scroll_y`。
        assert_eq!(samus_screen_coords(128, 50, 0, 100, false, 0, 0), (128, 206));
        assert_eq!(samus_screen_coords(128, 50, 0, 100, false, 1, 1), (128, 206));
        // 异名表且 y < scroll_y（竖滚跨页回绕）：u8 回绕后再补 -0x10（mod 240 语义）。
        assert_eq!(samus_screen_coords(128, 50, 0, 100, false, 1, 0), (128, 190));
        assert_eq!(samus_screen_coords(128, 0, 0, 1, false, 1, 0), (128, 239));
        // y == scroll_y：carry 成立（与 `visible_at` 的不可见分支一致），不补 -0x10。
        assert_eq!(samus_screen_coords(128, 100, 0, 100, false, 1, 0), (128, 0));
        // y > scroll_y：不补 -0x10。
        assert_eq!(samus_screen_coords(128, 150, 0, 100, false, 1, 0), (128, 50));
        // 横滚不受异名表影响。
        assert_eq!(samus_screen_coords(128, 50, 0, 100, true, 1, 0), (128, 50));
        // 与 `enemy_screen_y` 的异名表竖滚公式逐点一致。
        for (y, scroll_y, hi, display) in [
            (0u8, 0u8, 1u8, 0u8),
            (0, 1, 1, 0),
            (10, 20, 1, 0),
            (10, 20, 0, 1),
            (10, 20, 1, 1),
            (200, 239, 1, 0),
            (239, 0, 1, 0),
            (50, 50, 1, 0),
            (51, 50, 1, 0),
        ] {
            let (_, sy) = samus_screen_coords(0, i32::from(y), 0, scroll_y, false, hi, display);
            assert_eq!(sy, enemy_screen_y(y, scroll_y, false, hi, display));
        }
    }

    #[test]
    fn frame_decoder_projects_elevator_sprite_stream() {
        if !assets_ready_for_test() {
            return;
        }
        let sprites = frame_sprites(35, 128, 131);
        assert!(!sprites.is_empty());
        assert!(sprites.iter().all(|s| s.x >= 0 && s.x < 256 && s.y >= 0 && s.y < 256));
        assert!(sprites
            .iter()
            .any(|s| s.tile == 4 || s.tile == 16 || s.tile == 40 || s.tile == 56));
    }

    #[test]
    fn elevator_sprites_respect_page_visibility_and_frame_parity() {
        if !assets_ready_for_test() {
            return;
        }
        let elevator = Some(ElevatorView {
            page: 0,
            position_x: 128,
            position_y: 131,
            anim_frame: 35,
        });
        assert!(!elevator_sprites(elevator, 0, 0, 0, true, 1, 0, 0).is_empty());
        assert!(elevator_sprites(elevator, 0, 0, 0, true, 0, 0, 0).is_empty());
        let page1 = Some(ElevatorView {
            page: 1,
            ..elevator.unwrap()
        });
        assert!(elevator_sprites(page1, 0, 0, 0, true, 1, 0, 0).is_empty());
        let visited = elevator_sprites(page1, 0, 200, 0, true, 1, 0, 0);
        assert!(!visited.is_empty());
        assert!(visited.iter().all(|s| s.x >= 0 && s.x < 256));
    }
    #[test]
    fn projection_palette_persists_and_tracks_request() {
        if !assets_ready_for_test() {
            return;
        }
        let mut projection = ModernSceneProjection::new();
        let mut view = SceneView {
            area: 0,
            palette_request: 0,
            ..SceneView::default()
        };
        let _ = projection.project(&ScreenView::Game(view.clone()));
        let initial = RoomPalette::for_area(0).expect("palette");
        assert_eq!(projection.palette.as_ref().unwrap().bytes(), initial.bytes());
        view.palette_request = 6;
        let _ = projection.project(&ScreenView::Game(view.clone()));
        let mut expected = RoomPalette::for_area(0).expect("palette");
        assert!(expected.apply_request(0, 6));
        assert_eq!(projection.palette.as_ref().unwrap().bytes(), expected.bytes());
        view.palette_request = 2;
        let _ = projection.project(&ScreenView::Game(view.clone()));
        assert_eq!(projection.palette.as_ref().unwrap().bytes(), expected.bytes());
    }

    #[test]
    fn samus_frame_sprites_use_current_frame_not_reset() {
        if !assets_ready_for_test() {
            return;
        }
        let stand = samus_frame_sprites(0x08, 100, 100, false, None);
        let current = samus_frame_sprites(0x18, 100, 100, false, None);
        assert!(!stand.is_empty());
        assert!(!current.is_empty());
        assert_ne!(stand, current);
    }

    #[test]
    fn modern_crouch_and_aim_frames_use_recomposed_tiles() {
        let content = modern_content();
        let table = modern_frames::frame_table(Some(&content));
        // 默认 Standing+Forward 不走现代帧路径。
        assert!(modern_frames::crouch_tiles(table, 8, ModernPose::Standing, ModernAim::Forward).is_none());
        assert!(modern_frames::aim_overlay(table, 8, ModernPose::Standing, ModernAim::Forward).is_none());
        assert!(modern_frames::aim_overlay(table, 8, ModernPose::Standing, ModernAim::Up).is_none());
        // 下蹲空闲帧：项目精灵页 2×3 瓦片（16×24），行列相对锚点 -12/-4/+4。
        let crouch = modern_frames::crouch_tiles(table, 8, ModernPose::Crouching, ModernAim::Forward).unwrap();
        assert_eq!(crouch.len(), 6);
        assert_eq!(
            (
                crouch[0].asset,
                crouch[0].index,
                crouch[0].x,
                crouch[0].y,
                crouch[0].flip_h,
                crouch[0].flip_v
            ),
            (1001, 0, -8, -12, false, false)
        );
        assert_eq!(
            (crouch[5].asset, crouch[5].index, crouch[5].x, crouch[5].y),
            (1001, 5, 0, 4)
        );
        // 开火下蹲帧为 6 项目躯干（1002）+ 1 NES 开火臂；斜向/向下下蹲帧为
        // 6 项目躯干（1001）+ 1 NES 瞄准臂（切片 42）。
        let crouch_fire = modern_frames::crouch_tiles(table, 34, ModernPose::Crouching, ModernAim::Forward).unwrap();
        assert_eq!(crouch_fire.len(), 7);
        assert_eq!(
            (
                crouch_fire[0].asset,
                crouch_fire[0].index,
                crouch_fire[0].x,
                crouch_fire[0].y
            ),
            (1002, 0, -8, -12)
        );
        assert_eq!(
            (
                crouch_fire[5].asset,
                crouch_fire[5].index,
                crouch_fire[5].x,
                crouch_fire[5].y
            ),
            (1002, 5, 0, 4)
        );
        assert_eq!(
            (
                crouch_fire[6].asset,
                crouch_fire[6].index,
                crouch_fire[6].x,
                crouch_fire[6].y
            ),
            (6, 23, 2, -4)
        );
        let crouch_diag_up =
            modern_frames::crouch_tiles(table, 8, ModernPose::Crouching, ModernAim::DiagonalUp).unwrap();
        assert_eq!(crouch_diag_up.len(), 7);
        for (i, element) in crouch_diag_up.iter().take(6).enumerate() {
            assert_eq!(element.asset, 1001, "下蹲斜上瞄准躯干应为项目精灵页 1001");
            assert_eq!(element.index, i as u16);
            assert_eq!(element.x, if i % 2 == 0 { -8 } else { 0 });
            assert_eq!(element.y, -12 + (i / 2) as i32 * 8);
            assert!(!element.flip_h && !element.flip_v);
            assert_eq!(element.layer, i as i32);
        }
        assert_eq!((crouch_diag_up[6].asset, crouch_diag_up[6].index), (6, 105));
        assert_eq!((crouch_diag_up[6].x, crouch_diag_up[6].y), (4, -12));
        assert!(crouch_diag_up[6].flip_h && !crouch_diag_up[6].flip_v);
        assert_eq!(crouch_diag_up[6].layer, 6);
        let crouch_diag_down =
            modern_frames::crouch_tiles(table, 8, ModernPose::Crouching, ModernAim::DiagonalDown).unwrap();
        assert_eq!(crouch_diag_down.len(), 7);
        for (i, element) in crouch_diag_down.iter().take(6).enumerate() {
            assert_eq!(element.asset, 1001, "下蹲斜下瞄准躯干应为项目精灵页 1001");
            assert_eq!(element.index, i as u16);
            assert_eq!(element.x, if i % 2 == 0 { -8 } else { 0 });
            assert_eq!(element.y, -12 + (i / 2) as i32 * 8);
            assert!(!element.flip_h && !element.flip_v);
            assert_eq!(element.layer, i as i32);
        }
        assert_eq!((crouch_diag_down[6].asset, crouch_diag_down[6].index), (6, 105));
        assert_eq!((crouch_diag_down[6].x, crouch_diag_down[6].y), (4, -4));
        assert!(crouch_diag_down[6].flip_h && crouch_diag_down[6].flip_v);
        assert_eq!(crouch_diag_down[6].layer, 6);
        let crouch_down = modern_frames::crouch_tiles(table, 8, ModernPose::Crouching, ModernAim::Down).unwrap();
        assert_eq!(crouch_down.len(), 7);
        for (i, element) in crouch_down.iter().take(6).enumerate() {
            assert_eq!(element.asset, 1001, "下蹲向下瞄准躯干应为项目精灵页 1001");
            assert_eq!(element.index, i as u16);
            assert_eq!(element.x, if i % 2 == 0 { -8 } else { 0 });
            assert_eq!(element.y, -12 + (i / 2) as i32 * 8);
            assert!(!element.flip_h && !element.flip_v);
            assert_eq!(element.layer, i as i32);
        }
        assert_eq!((crouch_down[6].asset, crouch_down[6].index), (6, 105));
        assert_eq!((crouch_down[6].x, crouch_down[6].y), (-4, -4));
        assert!(crouch_down[6].flip_h && crouch_down[6].flip_v);
        assert_eq!(crouch_down[6].layer, 6);
        // 爆炸帧 53 / 空帧 0xF7 不走现代帧。
        assert!(modern_frames::crouch_tiles(table, 53, ModernPose::Crouching, ModernAim::Forward).is_none());
        assert!(modern_frames::crouch_tiles(table, 0xF7, ModernPose::Crouching, ModernAim::Forward).is_none());
        // 站立斜上/斜下/向下瞄准整帧（基准帧去手臂 + 现代手臂，已由导出器展开）。
        let diag_up = modern_frames::aim_overlay(table, 16, ModernPose::Standing, ModernAim::DiagonalUp).unwrap();
        assert_eq!(diag_up.len(), 9);
        assert_eq!(
            (
                diag_up[0].x,
                diag_up[0].y,
                diag_up[0].index,
                diag_up[0].flip_h,
                diag_up[0].flip_v
            ),
            (0, -16, 0, true, false)
        );
        let arm = diag_up.last().unwrap();
        assert_eq!(
            (arm.x, arm.y, arm.index, arm.flip_h, arm.flip_v),
            (4, -16, 105, true, false)
        );
        let diag_down = modern_frames::aim_overlay(table, 16, ModernPose::Standing, ModernAim::DiagonalDown).unwrap();
        assert_eq!(diag_down.len(), 9);
        assert_eq!((diag_down[8].x, diag_down[8].y), (4, 0));
        assert!(diag_down[8].flip_v);
        let down = modern_frames::aim_overlay(table, 8, ModernPose::Standing, ModernAim::Down).unwrap();
        assert_eq!(down.len(), 9);
        assert_eq!((down[8].x, down[8].y), (-4, 0));
        // 缺表或未安装内容包时各分支回退 NES 路径。
        assert!(modern_frames::crouch_tiles(None, 8, ModernPose::Crouching, ModernAim::Forward).is_none());
        assert!(modern_frames::aim_overlay(None, 16, ModernPose::Standing, ModernAim::DiagonalUp).is_none());
        assert!(modern_frames::projectile_tiles(None, ShotDirection::DiagonalUp, 37).is_none());
    }

    #[test]
    fn modern_frames_place_mirrors_and_keeps_default_pixels() {
        // 朝右：相对锚点原样；朝左：dx' = -dx - 8 且水平翻转取反。
        let tiles = [FrameElement {
            asset: 6,
            index: 105,
            palette: 0,
            x: 4,
            y: -16,
            flip_h: true,
            flip_v: false,
            layer: 0,
        }];
        let right = modern_frames::place(&tiles, 100, 120, false);
        assert_eq!((right[0].x, right[0].y), (104, 104));
        assert!(right[0].flip_horizontal);
        let left = modern_frames::place(&tiles, 100, 120, true);
        assert_eq!((left[0].x, left[0].y), (88, 104));
        assert!(!left[0].flip_horizontal);
        assert_eq!(left[0].tile, 105);
        assert_eq!(left[0].palette, 0);
        // 默认 Standing+Forward：投影与 NES 帧表逐项一致。
        if !assets_ready_for_test() {
            return;
        }
        let view = SceneView {
            area: 0,
            player: Some(PlayerView {
                position_x: 100,
                position_y: 120,
                animation_frame: 16,
                facing: Facing::Right,
                modern_pose: ModernPose::Standing,
                modern_aim: ModernAim::Forward,
                ..PlayerView::default()
            }),
            content: Some(modern_content()),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(view));
        let expected = samus_frame_sprites(16, 100, 120, false, Some(0));
        assert_eq!(scene.sprites, expected);
    }

    #[test]
    fn modern_player_view_changes_samus_sprites_and_default_stays_identical() {
        if !assets_ready_for_test() {
            return;
        }
        let view = |pose: ModernPose, aim: ModernAim| SceneView {
            area: 0,
            player: Some(PlayerView {
                position_x: 100,
                position_y: 120,
                animation_frame: 16,
                facing: Facing::Right,
                modern_pose: pose,
                modern_aim: aim,
                ..PlayerView::default()
            }),
            content: Some(modern_content()),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (default_scene, _, _) =
            projection.project(&ScreenView::Game(view(ModernPose::Standing, ModernAim::Forward)));
        // 与直接 NES 帧表调用（非现代路径）逐项一致，避免「默认 vs 默认」恒真断言。
        let nes_expected = samus_frame_sprites(16, 100, 120, false, Some(0));
        assert_eq!(default_scene.sprites, nes_expected);
        let (explicit_scene, _, _) =
            projection.project(&ScreenView::Game(view(ModernPose::Standing, ModernAim::Forward)));
        assert_eq!(default_scene.sprites, explicit_scene.sprites);
        let (diagonal, _, _) = projection.project(&ScreenView::Game(view(ModernPose::Standing, ModernAim::DiagonalUp)));
        assert_ne!(diagonal.sprites, explicit_scene.sprites, "斜上瞄准必须叠加斜向手臂");
        let mut expected = samus_frame_sprites(16, 100, 120, false, Some(0));
        expected.push(Sprite {
            x: 104,
            y: 104,
            tile: 105,
            palette: 0,
            flip_horizontal: true,
            flip_vertical: false,
            priority: false,
            asset: None,
        });
        assert_eq!(diagonal.sprites, expected);
        // 下蹲空闲帧由项目精灵页 2×3 瓦片组成（6 个精灵，asset=Some(1001)）。
        let (crouch, _, _) = projection.project(&ScreenView::Game(view(ModernPose::Crouching, ModernAim::Forward)));
        assert_eq!(crouch.sprites.len(), 6);
        assert_eq!(
            (
                crouch.sprites[0].x,
                crouch.sprites[0].y,
                crouch.sprites[0].tile,
                crouch.sprites[0].asset
            ),
            (92, 108, 0, Some(1001))
        );
    }

    #[test]
    fn modern_aim_frame_0_projects_authored_1003_body_for_all_directions() {
        if !assets_ready_for_test() {
            return;
        }
        for (aim, arm_x, arm_y, arm_flip_v) in [
            (ModernAim::DiagonalUp, 104, 104, false),
            (ModernAim::DiagonalDown, 104, 120, true),
            (ModernAim::Down, 96, 120, true),
        ] {
            let view = SceneView {
                area: 0,
                player: Some(PlayerView {
                    position_x: 100,
                    position_y: 120,
                    animation_frame: 0,
                    facing: Facing::Right,
                    modern_pose: ModernPose::Standing,
                    modern_aim: aim,
                    ..PlayerView::default()
                }),
                content: Some(modern_content()),
                ..SceneView::default()
            };
            let mut projection = ModernSceneProjection::new();
            let (scene, _, _) = projection.project(&ScreenView::Game(view));
            assert_eq!(scene.sprites.len(), 9, "{aim:?}");
            for (i, sprite) in scene.sprites[..8].iter().enumerate() {
                assert_eq!(sprite.asset, Some(1003), "{aim:?} sprite {i}");
                assert_eq!(sprite.tile, i as u16, "{aim:?} sprite {i}");
                assert_eq!(sprite.x, 92 + if i % 2 == 0 { 0 } else { 8 }, "{aim:?} sprite {i}");
                assert_eq!(sprite.y, 104 + (i as i32 / 2) * 8, "{aim:?} sprite {i}");
                assert_eq!(sprite.palette, 0, "{aim:?} sprite {i}");
                assert!(!sprite.flip_horizontal && !sprite.flip_vertical, "{aim:?} sprite {i}");
                assert!(!sprite.priority, "{aim:?} sprite {i}");
            }
            let arm = &scene.sprites[8];
            assert_eq!(arm.asset, None, "{aim:?}");
            assert_eq!(arm.tile, 105, "{aim:?}");
            assert_eq!((arm.x, arm.y), (arm_x, arm_y), "{aim:?}");
            assert!(arm.flip_horizontal, "{aim:?}");
            assert_eq!(arm.flip_vertical, arm_flip_v, "{aim:?}");
            assert!(!arm.priority, "{aim:?}");
        }
    }

    #[test]
    fn modern_aim_frame_7_keeps_front_base_unmirrored_and_mirrors_arm() {
        if !assets_ready_for_test() {
            return;
        }
        let view = SceneView {
            area: 0,
            player: Some(PlayerView {
                position_x: 100,
                position_y: 120,
                animation_frame: 7,
                facing: Facing::Left,
                modern_pose: ModernPose::Standing,
                modern_aim: ModernAim::DiagonalUp,
                ..PlayerView::default()
            }),
            content: Some(modern_content()),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(view));
        let mut expected = samus_frame_sprites(7, 100, 120, true, None);
        assert!(!expected.is_empty());
        expected.push(Sprite {
            x: 88,
            y: 104,
            tile: 105,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: false,
            asset: None,
        });
        assert_eq!(scene.sprites, expected);
    }

    #[test]
    fn modern_frame_table_requires_registered_sprite_page_asset() {
        let mut content = (*modern_content()).clone();
        content.assets.clear();
        assert!(modern_frames::frame_table(Some(&content)).is_none());
        let mixed = [
            FrameElement {
                asset: 1000,
                index: 13,
                palette: 0,
                x: 0,
                y: 0,
                flip_h: false,
                flip_v: false,
                layer: 0,
            },
            FrameElement {
                asset: 6,
                index: 14,
                palette: 0,
                x: 0,
                y: 0,
                flip_h: false,
                flip_v: false,
                layer: 0,
            },
        ];
        let placed = modern_frames::place(&mixed, 10, 20, false);
        assert_eq!(placed.len(), 2);
        assert_eq!((placed[0].tile, placed[0].asset), (13, Some(1000)));
        assert_eq!((placed[1].tile, placed[1].asset), (14, None));
        if !assets_ready_for_test() {
            return;
        }
        let view = SceneView {
            area: 0,
            player: Some(PlayerView {
                position_x: 100,
                position_y: 120,
                animation_frame: 16,
                facing: Facing::Right,
                modern_pose: ModernPose::Standing,
                modern_aim: ModernAim::DiagonalUp,
                ..PlayerView::default()
            }),
            content: Some(Arc::new(content)),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(view));
        assert_eq!(scene.sprites, samus_frame_sprites(16, 100, 120, false, Some(0)));
    }

    #[test]
    fn enemy_visibility_uses_page_and_radius() {
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 20,
            scroll_y: 0,
            display_page: 0,
            draw_scroll_x: 20,
            draw_scroll_y: 0,
            draw_display_page: 0,
            ..SceneView::default()
        };
        let enemy = EnemyView {
            status: 2,
            x: 30,
            y: 50,
            name_table_page: 0,
            anim_frame: 0,
            radius_x: 5,
            special_attributes: 0,
        };
        assert!(enemy_visible(&enemy, &view));
        assert!(!enemy_visible(&EnemyView { radius_x: 20, ..enemy }, &view));
        assert!(!enemy_visible(&EnemyView { x: 10, ..enemy }, &view));
        assert!(enemy_visible(
            &EnemyView {
                name_table_page: 1,
                x: 5,
                ..enemy
            },
            &view
        ));
        assert_eq!(
            enemy_screen_y(10, 20, false, 1, 0),
            10u8.wrapping_sub(20).wrapping_sub(16)
        );
        assert_eq!(enemy_screen_y(10, 20, false, 0, 0), 10u8.wrapping_sub(20));
        assert_eq!(enemy_screen_y(10, 20, true, 1, 0), 10);
    }

    #[test]
    fn pickup_flash_and_item_palette_follow_draw_frame_count() {
        let pickup = EnemyView {
            status: 5,
            x: 0,
            y: 0,
            name_table_page: 0,
            anim_frame: 0,
            radius_x: 0,
            special_attributes: 0,
        };
        // 拾取闪（UpdateEnemy_Pickup 07:F4E2）取 FrameCount bit1。
        assert_eq!(enemy_object_control(&pickup, 0), Some(0x80 | 0x20));
        assert_eq!(enemy_object_control(&pickup, 1), Some(0x80 | 0x20));
        assert_eq!(enemy_object_control(&pickup, 2), Some(0x80 | 0x20 | 1));
        assert_eq!(enemy_object_control(&pickup, 3), Some(0x80 | 0x20 | 1));
        assert_eq!(
            enemy_object_control(&EnemyView { status: 6, ..pickup }, 2),
            Some(0x80 | 0x20)
        );
        // 道具球调色板相位取 FrameCount bit1..2。
        for (draw_fc, palette) in [(0u8, 0u8), (1, 0), (2, 1), (3, 1), (4, 2), (7, 3), (255, 3)] {
            assert_eq!(item_palette(draw_fc), palette, "draw_frame_count={draw_fc}");
        }
    }

    #[test]
    fn projectile_sprites_skip_exact_frame_none_and_unset_sentinel() {
        if !assets_ready_for_test() {
            return;
        }
        let view = SceneView {
            area: 0,
            horizontal: false,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            draw_scroll_x: 0,
            draw_scroll_y: 0,
            draw_display_page: 0,
            ..SceneView::default()
        };
        let with_frame = |anim_frame: u8| {
            vec![ProjectileView {
                position_x: 100,
                position_y: 120,
                name_table_page: 0,
                anim_frame,
                ..ProjectileView::default()
            }]
        };
        // `_id_FrameNone`(0xF7) 与「新槽尚未经 UpdateObjAnim 写帧」的 0xFF 哨兵都不画。
        assert!(projectile_sprites(&with_frame(0xF7), &view, 0, 0).is_empty());
        assert!(projectile_sprites(&with_frame(0xFF), &view, 0, 0).is_empty());
        // 普通子弹帧仍绘制。
        assert!(!projectile_sprites(&with_frame(40), &view, 0, 0).is_empty());
    }

    #[test]
    fn modern_projectile_directions_recompose_missile_sprites() {
        if !assets_ready_for_test() {
            return;
        }
        let view = SceneView {
            area: 0,
            horizontal: false,
            content: Some(modern_content()),
            ..SceneView::default()
        };
        let sprites_for = |direction: ShotDirection, anim_frame: u8| {
            projectile_sprites(
                &[ProjectileView {
                    position_x: 100,
                    position_y: 120,
                    name_table_page: 0,
                    anim_frame,
                    direction,
                    ..ProjectileView::default()
                }],
                &view,
                0,
                0,
            )
        };
        // 斜上朝右导弹（帧 37）：94 右上、95 左下。
        let diag_up = sprites_for(ShotDirection::DiagonalUp, 37);
        assert_eq!(diag_up.len(), 2);
        assert_eq!((diag_up[0].x, diag_up[0].y, diag_up[0].tile), (100, 112, 94));
        assert_eq!((diag_up[1].x, diag_up[1].y, diag_up[1].tile), (92, 120, 95));
        // 斜下朝左导弹（帧 38）：94 左下、95 右上。
        let diag_down_left = sprites_for(ShotDirection::DiagonalDown, 38);
        assert_eq!(diag_down_left.len(), 2);
        assert_eq!(
            (diag_down_left[0].x, diag_down_left[0].y, diag_down_left[0].tile),
            (92, 120, 94)
        );
        assert_eq!(
            (diag_down_left[1].x, diag_down_left[1].y, diag_down_left[1].tile),
            (100, 112, 95)
        );
        // 向下导弹（帧 37）：20 在底、36 在顶（竖直翻转）。
        let down = sprites_for(ShotDirection::Downwards, 37);
        assert_eq!(down.len(), 2);
        assert_eq!((down[0].x, down[0].y, down[0].tile), (96, 120, 20));
        assert!(down[0].flip_vertical);
        assert_eq!((down[1].x, down[1].y, down[1].tile), (96, 112, 36));
        // 波束（帧 75）与普通弹（帧 40）仍走 NES 帧表。
        let wave = sprites_for(ShotDirection::DiagonalUp, 75);
        assert_eq!(wave.len(), 1);
        assert_eq!(wave[0].tile, 76);
        let ball = sprites_for(ShotDirection::Downwards, 40);
        assert_eq!(ball.len(), 1);
        assert_eq!(ball[0].tile, 48);
        // 默认方向恒等：与直接 NES 帧一致。
        for frame in [37u8, 38, 39] {
            let plain = sprites_for(ShotDirection::Forwards, frame);
            let expected = frame_sprites(usize::from(frame), 100, 120);
            assert_eq!(plain, expected);
        }
    }

    #[test]
    fn projectile_sprites_cross_page_vertical_room_subtracts_16_from_y() {
        if !assets_ready_for_test() {
            return;
        }
        // 竖滚房、显示页 0、弹体在异名表页 1 且 y < draw_scroll_y：
        // 旧 `IsObjectVisible 07:DFDF`/`ObjDrawFrame` 对异页对象把屏幕 Y 再减 0x10。
        let view = SceneView {
            area: 0,
            horizontal: false,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            draw_scroll_x: 0,
            draw_scroll_y: 100,
            draw_display_page: 0,
            ..SceneView::default()
        };
        let cross_page = projectile_sprites(
            &[ProjectileView {
                position_x: 100,
                position_y: 90,
                name_table_page: 1,
                anim_frame: 40,
                ..ProjectileView::default()
            }],
            &view,
            0,
            0,
        );
        assert!(!cross_page.is_empty());
        let expected = frame_sprites(40, 100, 230);
        assert_eq!(cross_page.len(), expected.len());
        for (actual, want) in cross_page.iter().zip(expected.iter()) {
            assert_eq!(actual.x, want.x);
            assert_eq!(actual.y, want.y);
        }
    }

    #[test]
    fn project_game_emits_sprites_in_nes_oam_order_with_enemy_projectiles_after_samus() {
        if !assets_ready_for_test() {
            return;
        }
        let enemy = EnemyView {
            status: 2,
            x: 60,
            y: 80,
            name_table_page: 0,
            anim_frame: 0,
            radius_x: 0,
            special_attributes: 0,
        };
        let enemy_projectile = EnemyView {
            status: 2,
            x: 140,
            y: 90,
            name_table_page: 0,
            anim_frame: 0,
            radius_x: 0,
            special_attributes: 0,
        };
        let view = SceneView {
            area: 0,
            horizontal: false,
            player: Some(PlayerView {
                position_x: 100,
                position_y: 120,
                name_table_page: 0,
                animation_reset_index: 0,
                animation_frame: 0x08,
                facing: Facing::Right,
                explode_draw_counter: 0,
                hidden: false,
                ..PlayerView::default()
            }),
            enemies: vec![enemy],
            projectiles: vec![ProjectileView {
                position_x: 100,
                position_y: 100,
                name_table_page: 0,
                anim_frame: 40,
                ..ProjectileView::default()
            }],
            enemy_projectiles: vec![enemy_projectile],
            ..SceneView::default()
        };
        let expected_enemies = enemy_sprites(&view.enemies, &view, 0, 0);
        let expected_projectiles = projectile_sprites(&view.projectiles, &view, 0, 0);
        let (sx, sy) = samus_screen_coords(100, 120, 0, 0, false, 0, 0);
        let expected_samus = samus_frame_sprites(0x08, sx, sy, false, None);
        let expected_enemy_projectiles = enemy_sprites(&view.enemy_projectiles, &view, 0, 0);
        assert!(!expected_enemies.is_empty(), "敌人测试帧需有效");
        assert!(!expected_projectiles.is_empty());
        assert!(!expected_samus.is_empty());
        assert!(!expected_enemy_projectiles.is_empty(), "敌弹测试帧需有效");

        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(view));
        let mut expected = Vec::new();
        expected.extend(expected_enemies);
        expected.extend(expected_projectiles);
        expected.extend(expected_samus);
        expected.extend(expected_enemy_projectiles);
        // NES OAM 顺序：enemies → 玩家弹 → Samus → 电梯 → 敌弹 → 门 → HUD → items。
        assert_eq!(scene.sprites, expected);
    }
    #[test]
    fn samus_frame_none_hides_player_sprite() {
        // 受击 i-frames 偶帧闪烁（`CheckHealthStatus` 写 `_id_FrameNone` 0xF7）不绘制。
        assert!(samus_frame_sprites(0xF7, 100, 100, false, None).is_empty());
        assert!(!samus_frame_sprites(7, 100, 100, false, None).is_empty());
    }

    #[test]
    fn samus_explode_place7_uses_counter_displacement_and_rotation() {
        if !assets_ready_for_test() {
            return;
        }
        // 旧 `ObjFrame_SamusExplode`（53）：ctrl=7（place7）、ry=0、rx=0、
        // `$FC,$FC,$00`（y−4、x−4 偏移）、tile 0B/0C/1B/1C/2B/2C。
        let sprites = samus_frame_sprites(53, 100, 100, false, Some(1));
        assert_eq!(sprites.len(), 6);
        let tiles: Vec<u16> = sprites.iter().map(|s| s.tile).collect();
        assert_eq!(tiles, vec![0x0B, 0x0C, 0x1B, 0x1C, 0x2B, 0x2C]);
        // `$FC,$FC,$00`：frame[4]=0xFC → sy−4（96），frame[5]=0 → sx 不变（100）；counter=1 时：
        // Y = ExplodePlacementTbl[组偏移 + 0] + 静态 Y；
        // X = ±(counter*2) + 静态 X（place 字节 LSB：ov 偶负奇正）。
        let positions: Vec<(i32, i32)> = sprites.iter().map(|s| (s.x, s.y)).collect();
        assert_eq!(
            positions,
            vec![(90, 80), (102, 80), (90, 90), (102, 90), (90, 98), (102, 98)]
        );
        // ObjectCounter=1 → ExplodeRotationTbl[1]=0x80（VFLIP）并进 attr 高 2 位；
        // palette 仍为 0、priority=false（behind background）。
        for sprite in &sprites {
            assert_eq!(sprite.palette, 0);
            assert!(!sprite.priority);
            assert!(!sprite.flip_horizontal);
            assert!(sprite.flip_vertical);
        }
        // 镜像（朝左）时 HFLIP 位置 0x40 进 attr 且 X 位移再取 −(v+8)：
        // sp0 X 值 = −2 + (−8) = −10 → −(−10+8) = +2 → x = 102。
        let mirrored = samus_frame_sprites(53, 100, 100, true, Some(1));
        assert_eq!(mirrored[0].x, 102);
        assert!(mirrored[0].flip_horizontal);
        // counter 变化会改变 ExplodePlacementTbl 索引；无 explode 计数时退回普通 place 解码。
        let counter_two = samus_frame_sprites(53, 100, 100, false, Some(2));
        assert_ne!(sprites[0].y, counter_two[0].y);
    }

    #[test]
    fn project_game_hides_samus_while_exploding_stage_has_no_draw() {
        if !assets_ready_for_test() {
            return;
        }
        let player = PlayerView {
            position_x: 100,
            position_y: 120,
            name_table_page: 0,
            animation_reset_index: 50,
            animation_frame: 53,
            facing: Facing::Right,
            explode_draw_counter: 25,
            hidden: true,
            ..PlayerView::default()
        };
        let view = SceneView {
            area: 0,
            horizontal: false,
            player: Some(player),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(view));
        // 旧 `SamusDead2` 不调用 `ObjDrawFrame`：无 Samus 精灵（无其他对象时 sprites 为空）。
        assert!(scene.sprites.is_empty());
    }

    #[test]
    fn project_game_hides_samus_when_player_page_differs_from_display_page() {
        if !assets_ready_for_test() {
            return;
        }
        let player = PlayerView {
            position_x: 64,
            position_y: 176,
            name_table_page: 0,
            animation_reset_index: 0,
            animation_frame: 0x08,
            facing: Facing::Right,
            explode_draw_counter: 0,
            hidden: false,
            ..PlayerView::default()
        };
        // 横向房、显示页 1、玩家页 0：`IsObjectVisible 07:DFDF` 跨页分支要求
        // `x < scroll_x`（此处 64 < 2 不成立）→ 不绘制 Samus。
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 2,
            scroll_y: 0,
            display_page: 1,
            player: Some(player),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(view));
        assert!(scene.sprites.is_empty());
        // 同页（显示页 0）时 `radius_x < screen_x`（frame 8 的 radius_x < 64-2=62）→ 绘制。
        let same_page = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 2,
            scroll_y: 0,
            display_page: 0,
            player: Some(player),
            ..SceneView::default()
        };
        let (scene, _, _) = projection.project(&ScreenView::Game(same_page));
        assert!(!scene.sprites.is_empty());
    }
    #[test]
    fn statue_sprites_follow_blink_parity_and_page_visibility() {
        if !assets_ready_for_test() {
            return;
        }
        let statue = StatueView {
            x: 136,
            y: 96,
            name_table_page: 0,
            status: 0,
            frame_id: 101,
        };
        let base = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            draw_frame_count: 1,
            // 场景对象绘制块按原版序挂在玩家存在时；用 hidden 玩家避免 Samus 精灵干扰断言
            player: Some(PlayerView {
                hidden: true,
                ..PlayerView::default()
            }),
            statues: vec![statue],
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, _, _) = projection.project(&ScreenView::Game(base.clone()));
        assert!(!scene.sprites.is_empty());
        // 未抬起（status 非 0 且 bit7 未置位）时只在奇数 FrameCount 帧显示
        let blinking = SceneView {
            statues: vec![StatueView {
                status: 1,
                ..base.statues[0]
            }],
            draw_frame_count: 2,
            ..base.clone()
        };
        let (scene, _, _) = projection.project(&ScreenView::Game(blinking));
        assert!(scene.sprites.is_empty());
        // 已抬起（bit7 置位）即使偶数帧也显示
        let raised = SceneView {
            statues: vec![StatueView {
                status: 0x80,
                ..base.statues[0]
            }],
            draw_frame_count: 2,
            ..base.clone()
        };
        let (scene, _, _) = projection.project(&ScreenView::Game(raised));
        assert!(!scene.sprites.is_empty());
        // 名表页与显示页不同 → IsObjectVisible 跨页裁剪不绘制
        let other_page = SceneView {
            statues: vec![StatueView {
                name_table_page: 1,
                ..base.statues[0]
            }],
            ..base.clone()
        };
        let (scene, _, _) = projection.project(&ScreenView::Game(other_page));
        assert!(scene.sprites.is_empty());
    }
    #[test]
    fn enemy_explosion_sprites_use_frame_radius_and_palette_zero() {
        if !assets_ready_for_test() {
            return;
        }
        let anim_table = game_data::assets::enemy_anim_table(0);
        let frame = anim_table[usize::from(game_data::assets::explosion_anim(0))];
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            ..SceneView::default()
        };
        let explosion = EnemyExplosionView {
            x: 100,
            y: 100,
            name_table_page: 0,
            anim_frame: frame,
        };
        let sprites = enemy_explosion_sprites(&[explosion], &view, 0, 0);
        assert!(!sprites.is_empty());
        assert!(sprites.iter().all(|sprite| sprite.palette == 0));
        assert!(sprites.iter().all(|sprite| sprite.priority));
        let hidden = EnemyExplosionView {
            anim_frame: 0xF7,
            ..explosion
        };
        assert!(enemy_explosion_sprites(&[hidden], &view, 0, 0).is_empty());
    }

    #[test]
    fn skree_projectile_draws_single_sprite_with_frame_palette() {
        if !assets_ready_for_test() {
            return;
        }
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            ..SceneView::default()
        };
        let projectile = SkreeProjectileView {
            x: 100,
            y: 100,
            name_table_page: 0,
        };
        let sprites = skree_projectile_sprites(&[projectile], &view, 0, 0);
        assert_eq!(sprites.len(), 1);
        assert_eq!(sprites[0].palette, 3);
        assert_eq!(sprites[0].tile, 0xF2);
    }

    fn camera_test_grid(base_tile: u16) -> game_render::PageGrid {
        let mut cells = Vec::with_capacity(32 * 30);
        for _row in 0..30 {
            for col in 0..32u16 {
                cells.push(TileRef {
                    tile: base_tile + col,
                    palette: 0,
                });
            }
        }
        game_render::PageGrid {
            columns: 32,
            rows: 30,
            cells,
            tileset: None,
        }
    }

    #[test]
    fn project_wide_camera_offset_shifts_background_by_one_tile_column() {
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            smooth: true,
            active_page: 0,
            layout: solid_grid(1, 32, 30),
            ..SceneView::default()
        };
        let pages = vec![
            game_render::WorldPage {
                map_x: 5,
                map_y: 5,
                grid: camera_test_grid(500),
            },
            game_render::WorldPage {
                map_x: 6,
                map_y: 5,
                grid: camera_test_grid(600),
            },
            game_render::WorldPage {
                map_x: 7,
                map_y: 5,
                grid: camera_test_grid(700),
            },
        ];
        let mut projection = ModernSceneProjection::new();
        let base = game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            pages: pages.clone(),
            camera: Some(game_render::CameraOffset { x: 8, y: 0 }),
        };
        let (scene0, _, _) = projection.project_wide(&ScreenView::Game(view.clone()), &base);
        let shifted = game_render::WideView {
            camera: Some(game_render::CameraOffset { x: 16, y: 0 }),
            ..base
        };
        let (scene1, fine_x, fine_y) = projection.project_wide(&ScreenView::Game(view), &shifted);
        assert_eq!((fine_x, fine_y), (0, 0));
        assert_eq!(scene0.background.columns, 48);
        assert_eq!(scene1.background.columns, 48);
        // 相机右移 8px（一格）：新画面第 tx 列 = 原画面第 tx+1 列。
        for tx in 0..47u16 {
            assert_eq!(
                scene1.background.cells[usize::from(tx)],
                scene0.background.cells[usize::from(tx + 1)],
                "相机右移 8px 后第 {tx} 列应等于原第 {} 列",
                tx + 1
            );
        }
        assert_eq!(scene0.background.cells[0], TileRef { tile: 501, palette: 0 });
        assert_eq!(scene1.background.cells[0], TileRef { tile: 502, palette: 0 });
    }

    #[test]
    fn project_wide_camera_shift_moves_sprites_and_fixes_hud() {
        let player = PlayerView {
            position_x: 120,
            position_y: 100,
            name_table_page: 0,
            animation_reset_index: 0,
            animation_frame: 0x08,
            facing: Facing::Right,
            explode_draw_counter: 0,
            hidden: false,
            ..PlayerView::default()
        };
        let hud = Sprite {
            x: 16,
            y: 16,
            tile: 7,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: false,
            asset: None,
        };
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            smooth: true,
            active_page: 0,
            layout: solid_grid(1, 32, 30),
            player: Some(player),
            hud_sprites: vec![hud],
            ..SceneView::default()
        };
        let pages = vec![game_render::WorldPage {
            map_x: 5,
            map_y: 5,
            grid: camera_test_grid(500),
        }];
        let wide = |camera_x: i32| game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            pages: pages.clone(),
            camera: Some(game_render::CameraOffset { x: camera_x, y: 0 }),
        };
        let mut projection = ModernSceneProjection::new();
        let (base, _, _) = projection.project_wide(&ScreenView::Game(view.clone()), &wide(0));
        let base_sprite = base
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("基础取景应绘制玩家精灵");
        let base_hud = base
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG != 0)
            .copied()
            .expect("基础取景应绘制 HUD 小精灵");

        // 相机右移 8px（整格）：精灵屏幕坐标应左移 8px，HUD 固定。
        let (shifted, fine_x, fine_y) = projection.project_wide(&ScreenView::Game(view.clone()), &wide(8));
        assert_eq!((fine_x, fine_y), (0, 0));
        let moved = shifted
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("平移取景应绘制玩家精灵");
        assert_eq!(moved.x, base_sprite.x - 8);
        assert_eq!(moved.y, base_sprite.y);
        let hud_after = shifted
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG != 0)
            .copied()
            .expect("平移取景应绘制 HUD 小精灵");
        assert_eq!((hud_after.x, hud_after.y), (base_hud.x, base_hud.y));

        // 相机右移 1px（fine=1）：精灵坐标不变，渲染器减 fine=1 后屏幕左移 1px。
        let (shifted_fine, fine_x, fine_y) = projection.project_wide(&ScreenView::Game(view), &wide(1));
        assert_eq!((fine_x, fine_y), (1, 0));
        let moved_fine = shifted_fine
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("细偏移取景应绘制玩家精灵");
        assert_eq!((moved_fine.x, moved_fine.y), (base_sprite.x, base_sprite.y));
    }

    #[test]
    fn project_wide_camera_with_scroll_fine_and_smooth_off_shifts_sprites() {
        let player = PlayerView {
            position_x: 130,
            position_y: 108,
            name_table_page: 0,
            animation_reset_index: 0,
            animation_frame: 0x08,
            facing: Facing::Right,
            explode_draw_counter: 0,
            hidden: false,
            ..PlayerView::default()
        };
        let hud = Sprite {
            x: 16,
            y: 16,
            tile: 7,
            palette: 0,
            flip_horizontal: false,
            flip_vertical: false,
            priority: false,
            asset: None,
        };
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 10,
            scroll_y: 8,
            display_page: 0,
            smooth: true,
            active_page: 0,
            layout: solid_grid(1, 32, 30),
            player: Some(player),
            hud_sprites: vec![hud],
            ..SceneView::default()
        };
        let pages = vec![
            game_render::WorldPage {
                map_x: 5,
                map_y: 5,
                grid: camera_test_grid(500),
            },
            game_render::WorldPage {
                map_x: 6,
                map_y: 5,
                grid: camera_test_grid(600),
            },
        ];
        let wide = |x: i32, y: i32| game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            pages: pages.clone(),
            camera: Some(game_render::CameraOffset { x, y }),
        };
        let mut projection = ModernSceneProjection::new();

        // smooth=true、camera=(12,13)：细像素 (4,5)，基格 (8,8) 与 NES scroll 基格一致 → 精灵不额外平移。
        let (base, fine_x, fine_y) = projection.project_wide(&ScreenView::Game(view.clone()), &wide(12, 13));
        assert_eq!((fine_x, fine_y), (4, 5));
        assert_eq!(base.background.cells[0], TileRef { tile: 501, palette: 0 });
        let base_sprite = base
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("基准取景应绘制玩家精灵");
        let base_hud = base
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG != 0)
            .copied()
            .expect("基准取景应绘制 HUD 小精灵");

        // smooth=true、camera=(16,16)：基格 (16,16) 相对 NES 基格 (8,8) 偏 (-8,-8)，精灵补差后对齐。
        let (shifted, fine_x, fine_y) = projection.project_wide(&ScreenView::Game(view.clone()), &wide(16, 16));
        assert_eq!((fine_x, fine_y), (0, 0));
        assert_eq!(shifted.background.cells[0], TileRef { tile: 502, palette: 0 });
        let moved = shifted
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("相机平移取景应绘制玩家精灵");
        assert_eq!((moved.x, moved.y), (base_sprite.x - 8, base_sprite.y - 8));
        let moved_hud = shifted
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG != 0)
            .copied()
            .expect("相机平移取景应绘制 HUD 小精灵");
        assert_eq!((moved_hud.x, moved_hud.y), (base_hud.x, base_hud.y));

        // smooth=false：fine 强制 0，camera=(14,11) 原值作基格，NES 基格仍是 scroll=(10,8)，
        // 精灵补差 (10-14, 8-11)=(-4,-3)；背景基格 (14,11) 落在 page5 col1 row1。
        let mut no_smooth = view.clone();
        no_smooth.smooth = false;
        let (ref_scene, ref_fine_x, ref_fine_y) =
            projection.project_wide(&ScreenView::Game(no_smooth.clone()), &wide(10, 8));
        assert_eq!((ref_fine_x, ref_fine_y), (0, 0));
        let ref_sprite = ref_scene
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("smooth=false 基准应绘制玩家精灵");
        let (off, off_fine_x, off_fine_y) = projection.project_wide(&ScreenView::Game(no_smooth), &wide(14, 11));
        assert_eq!((off_fine_x, off_fine_y), (0, 0));
        assert_eq!(off.background.cells[0], TileRef { tile: 501, palette: 0 });
        let off_sprite = off
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG == 0)
            .copied()
            .expect("smooth=false 取景应绘制玩家精灵");
        assert_eq!((off_sprite.x, off_sprite.y), (ref_sprite.x - 4, ref_sprite.y - 3));
        let off_hud = off
            .sprites
            .iter()
            .find(|sprite| sprite.tile & SMALL_SPRITE_FLAG != 0)
            .copied()
            .expect("smooth=false 取景应绘制 HUD 小精灵");
        assert_eq!((off_hud.x, off_hud.y), (base_hud.x, base_hud.y));
    }

    #[test]
    fn project_wide_camera_at_scroll_keeps_default_path() {
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 255,
            scroll_y: 0,
            display_page: 0,
            smooth: true,
            active_page: 1,
            layout: solid_grid(1, 32, 30),
            other_layout: Some(solid_grid(2, 32, 30)),
            ..SceneView::default()
        };
        let pages = vec![
            game_render::WorldPage {
                map_x: 5,
                map_y: 5,
                grid: solid_grid(2, 32, 30),
            },
            game_render::WorldPage {
                map_x: 6,
                map_y: 5,
                grid: solid_grid(3, 32, 30),
            },
            game_render::WorldPage {
                map_x: 7,
                map_y: 5,
                grid: solid_grid(4, 32, 30),
            },
        ];
        let wide = game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            pages,
            camera: None,
        };
        let mut default_projection = ModernSceneProjection::new();
        let (default_scene, default_fine_x, default_fine_y) =
            default_projection.project_wide(&ScreenView::Game(view.clone()), &wide);
        let with_camera = game_render::WideView {
            camera: Some(game_render::CameraOffset { x: 255, y: 0 }),
            ..wide
        };
        let mut camera_projection = ModernSceneProjection::new();
        let (camera_scene, camera_fine_x, camera_fine_y) =
            camera_projection.project_wide(&ScreenView::Game(view), &with_camera);
        // 相机偏移等于 NES scroll 输出时必须与默认路径逐像素一致。
        assert_eq!((default_fine_x, default_fine_y), (camera_fine_x, camera_fine_y));
        assert_eq!(default_scene.background, camera_scene.background);
    }

    fn solid_grid(tile: u16, columns: u16, rows: u16) -> game_render::PageGrid {
        solid_grid_with_tileset(tile, columns, rows, None)
    }

    fn solid_grid_with_tileset(tile: u16, columns: u16, rows: u16, tileset: Option<u16>) -> game_render::PageGrid {
        game_render::PageGrid {
            columns,
            rows,
            cells: vec![TileRef { tile, palette: 0 }; usize::from(columns) * usize::from(rows)],
            tileset,
        }
    }

    #[test]
    fn project_wide_uses_neighbor_page_tiles_for_columns_beyond_256() {
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 1,
            smooth: true,
            active_page: 0,
            layout: solid_grid_with_tileset(1, 32, 30, Some(1000)),
            other_layout: Some(solid_grid_with_tileset(2, 32, 30, Some(1001))),
            ..SceneView::default()
        };
        let wide = game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            camera: None,
            pages: vec![
                game_render::WorldPage {
                    map_x: 5,
                    map_y: 5,
                    grid: solid_grid_with_tileset(1, 32, 30, Some(1000)),
                },
                game_render::WorldPage {
                    map_x: 6,
                    map_y: 5,
                    grid: solid_grid_with_tileset(3, 32, 30, Some(1002)),
                },
                game_render::WorldPage {
                    map_x: 7,
                    map_y: 5,
                    grid: solid_grid_with_tileset(4, 32, 30, Some(1003)),
                },
            ],
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, fine_x, fine_y) = projection.project_wide(&ScreenView::Game(view), &wide);
        assert_eq!((fine_x, fine_y), (0, 0));
        assert_eq!(scene.background.columns, 48);
        assert_eq!(scene.background.rows, 30);
        for tx in 0..32usize {
            assert_eq!(scene.background.cells[tx].tile, 2);
            assert_eq!(scene.background.tilesets[tx], Some(1001));
        }
        for tx in 32..48usize {
            assert_eq!(scene.background.cells[tx].tile, 3);
            assert_eq!(scene.background.tilesets[tx], Some(1002));
        }
    }

    #[test]
    fn content_room_tiles_project_identically_to_page_grid() {
        // Task 5E §3.4：房间内容模型的 32×30 tile 网格经渲染适配成为 PageGrid，
        // 投影出的背景 TileGrid 必须逐格等于输入网格（tile/palette 无损失）。
        if !assets_ready_for_test() {
            return;
        }
        let cells: Vec<TileRef> = (0..32u16 * 30u16)
            .map(|i| TileRef {
                tile: 500 + (i % 7),
                palette: (i % 4) as u8,
            })
            .collect();
        let layout = game_render::PageGrid {
            columns: 32,
            rows: 30,
            cells,
            tileset: Some(1000),
        };
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 0,
            scroll_y: 0,
            display_page: 0,
            smooth: false,
            active_page: 0,
            layout: layout.clone(),
            ..SceneView::default()
        };
        let mut projection = ModernSceneProjection::new();
        let (scene, fine_x, fine_y) = projection.project(&ScreenView::Game(view));
        assert_eq!((fine_x, fine_y), (0, 0));
        assert_eq!(scene.background.columns, 32);
        assert_eq!(scene.background.rows, 30);
        for y in 0..30u16 {
            for x in 0..32u16 {
                let index = usize::from(y) * 32 + usize::from(x);
                assert_eq!(
                    scene.background.cells[index],
                    layout.cell(x, y).expect("输入网格格存在"),
                    "background tile ({x},{y}) 必须与内容网格一致"
                );
                assert_eq!(scene.background.tilesets[index], Some(1000));
            }
        }
    }

    #[test]
    fn project_wide_returns_same_background_for_nes_viewport() {
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 7,
            scroll_y: 3,
            display_page: 0,
            smooth: true,
            active_page: 0,
            layout: solid_grid(1, 32, 30),
            other_layout: Some(solid_grid(2, 32, 30)),
            ..SceneView::default()
        };
        let mut single_projection = ModernSceneProjection::new();
        let mut wide_projection = ModernSceneProjection::new();
        let (single, fine_x, fine_y) = single_projection.project(&ScreenView::Game(view.clone()));
        let wide = game_render::WideView {
            viewport_width: 256,
            ..Default::default()
        };
        let (wide_scene, wide_fine_x, wide_fine_y) = wide_projection.project_wide(&ScreenView::Game(view), &wide);
        assert_eq!((fine_x, fine_y), (wide_fine_x, wide_fine_y));
        assert_eq!(single.background, wide_scene.background);
    }

    #[test]
    fn project_wide_nes_window_matches_single_screen_when_display_page_differs() {
        // 回归（verifier-s2 P1）：滚动刚触发 pending_room 的一帧里
        // display_page != active_page，NES 单屏窗口的页选择必须与 project_game
        // 逐格一致；只有超出 256 的扩展列才按宽视口世界图取邻格。
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 255,
            scroll_y: 0,
            display_page: 0,
            smooth: true,
            active_page: 1,
            layout: solid_grid(1, 32, 30),
            other_layout: Some(solid_grid(2, 32, 30)),
            ..SceneView::default()
        };
        let wide = game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            camera: None,
            pages: vec![
                game_render::WorldPage {
                    map_x: 5,
                    map_y: 5,
                    grid: solid_grid(2, 32, 30),
                },
                game_render::WorldPage {
                    map_x: 6,
                    map_y: 5,
                    grid: solid_grid(3, 32, 30),
                },
                game_render::WorldPage {
                    map_x: 7,
                    map_y: 5,
                    grid: solid_grid(4, 32, 30),
                },
            ],
        };
        let mut single_projection = ModernSceneProjection::new();
        let mut wide_projection = ModernSceneProjection::new();
        let (single, fine_x, fine_y) = single_projection.project(&ScreenView::Game(view.clone()));
        let (scene, wide_fine_x, wide_fine_y) = wide_projection.project_wide(&ScreenView::Game(view), &wide);
        assert_eq!((fine_x, fine_y), (wide_fine_x, wide_fine_y));
        assert_eq!(single.background.columns, 33);
        // fine_x=7 → ceil((384+7)/8) = 49 列。
        assert_eq!(scene.background.columns, 49);
        assert_eq!(scene.background.rows, single.background.rows);
        for ty in 0..single.background.rows {
            for tx in 0..single.background.columns {
                let a =
                    single.background.cells[usize::from(ty) * usize::from(single.background.columns) + usize::from(tx)];
                let b =
                    scene.background.cells[usize::from(ty) * usize::from(scene.background.columns) + usize::from(tx)];
                assert_eq!(a, b, "NES 单屏窗口 ({tx},{ty}) 必须与单屏投影一致");
            }
        }
        // 扩展列 tx=33：世界 x = 5*256 + 248 + 264 = 1792 → 格 (7,5) 列 0（pages 里的 4）。
        assert_eq!(scene.background.cells[33].tile, 4);
    }

    #[test]
    fn project_wide_nes_window_matches_single_screen_when_vertical_scroll_pending() {
        // 竖滚同构回归：display_page != active_page 且 scroll_y 回绕到 239。
        let view = SceneView {
            area: 0,
            horizontal: false,
            scroll_x: 0,
            scroll_y: 239,
            display_page: 0,
            smooth: true,
            active_page: 1,
            layout: solid_grid(1, 32, 30),
            other_layout: Some(solid_grid(2, 32, 30)),
            ..SceneView::default()
        };
        let wide = game_render::WideView {
            viewport_width: 384,
            map_x: 5,
            map_y: 5,
            camera: None,
            pages: vec![
                game_render::WorldPage {
                    map_x: 5,
                    map_y: 5,
                    grid: solid_grid(2, 32, 30),
                },
                game_render::WorldPage {
                    map_x: 6,
                    map_y: 5,
                    grid: solid_grid(3, 32, 30),
                },
                game_render::WorldPage {
                    map_x: 7,
                    map_y: 5,
                    grid: solid_grid(4, 32, 30),
                },
                game_render::WorldPage {
                    map_x: 6,
                    map_y: 6,
                    grid: solid_grid(5, 32, 30),
                },
            ],
        };
        let mut single_projection = ModernSceneProjection::new();
        let mut wide_projection = ModernSceneProjection::new();
        let (single, fine_x, fine_y) = single_projection.project(&ScreenView::Game(view.clone()));
        let (scene, wide_fine_x, wide_fine_y) = wide_projection.project_wide(&ScreenView::Game(view), &wide);
        assert_eq!((fine_x, fine_y), (wide_fine_x, wide_fine_y));
        assert_eq!(single.background.columns, 32);
        for ty in 0..single.background.rows {
            for tx in 0..single.background.columns {
                let a =
                    single.background.cells[usize::from(ty) * usize::from(single.background.columns) + usize::from(tx)];
                let b =
                    scene.background.cells[usize::from(ty) * usize::from(scene.background.columns) + usize::from(tx)];
                assert_eq!(a, b, "竖滚 NES 单屏窗口 ({tx},{ty}) 必须与单屏投影一致");
            }
        }
        // 扩展列同样必须取 pages 的世界格（横滚测试的竖滚对称断言）：tx32 跨入 map_x 6（tile 3）；
        // 底部行 ty30 落在 map_y 6 行 29（tile 5）。
        assert_eq!(scene.background.columns, 48);
        let top_extension = scene.background.cells[32];
        assert_eq!(top_extension.tile, 3);
        let bottom_row = usize::from(single.background.rows) - 1;
        let bottom_extension = scene.background.cells[bottom_row * usize::from(scene.background.columns) + 32];
        assert_eq!(bottom_extension.tile, 5);
    }

    #[test]
    fn modern_aim_frames_expand_arm_stripping_for_every_nes_frame() {
        if !assets_ready_for_test() {
            return;
        }
        let content = modern_content();
        let table = modern_frames::frame_table(Some(&content)).unwrap();
        let arm_tiles = [23u16, 73, 74, 75, 105];
        let overlays = [
            ("aim_diag_up", ModernAim::DiagonalUp, (4, -16, false)),
            ("aim_diag_down", ModernAim::DiagonalDown, (4, 0, true)),
            ("aim_down", ModernAim::Down, (-4, 0, true)),
        ];
        for frame_id in 0u8..=66 {
            if frame_id == 53 {
                continue;
            }
            let base = samus_frame_sprites(frame_id, 0, 0, false, None);
            for (name, aim, (arm_x, arm_y, arm_flip_v)) in overlays {
                let frame = modern_frames::aim_overlay(Some(table), frame_id, ModernPose::Standing, aim).unwrap();
                if frame_id == 0 {
                    let authored_name = format!("{name}_0");
                    assert_eq!(frame.len(), 9, "作者 {authored_name} 为 8 项目躯干瓦片 + 1 NES 手臂");
                    for (i, element) in frame.iter().take(8).enumerate() {
                        assert_eq!(element.asset, 1003, "{authored_name}");
                        assert_eq!(element.index, i as u16);
                        assert_eq!(element.x, if i % 2 == 0 { -8 } else { 0 });
                        assert_eq!(element.y, -16 + (i / 2) as i32 * 8);
                        assert!(!element.flip_h && !element.flip_v);
                        assert_eq!(element.layer, i as i32);
                    }
                    let arm = frame.last().unwrap();
                    assert_eq!(
                        (arm.asset, arm.index, arm.x, arm.y, arm.flip_h, arm.flip_v, arm.layer),
                        (6, 105, arm_x, arm_y, true, arm_flip_v, 8),
                        "{authored_name}"
                    );
                    continue;
                }
                let expected: Vec<_> = base.iter().filter(|s| !arm_tiles.contains(&s.tile)).collect();
                assert_eq!(frame.len(), expected.len() + 1, "frame {frame_id} {name}");
                for (element, sprite) in frame.iter().zip(expected) {
                    assert_eq!(element.asset, 6);
                    assert_eq!(element.layer, 0);
                    assert_eq!(
                        (
                            element.index,
                            element.palette,
                            element.x,
                            element.y,
                            element.flip_h,
                            element.flip_v
                        ),
                        (
                            sprite.tile,
                            sprite.palette,
                            i32::from(sprite.x as i8),
                            i32::from(sprite.y as i8),
                            sprite.flip_horizontal,
                            sprite.flip_vertical
                        ),
                        "frame {frame_id} {name}"
                    );
                }
                let arm = frame.last().unwrap();
                assert_eq!(arm.layer, 1);
                assert_eq!(
                    (arm.index, arm.x, arm.y, arm.flip_h, arm.flip_v),
                    (105, arm_x, arm_y, true, arm_flip_v),
                    "frame {frame_id} {name}"
                );
            }
        }
        assert!(modern_frames::aim_overlay(Some(table), 53, ModernPose::Standing, ModernAim::DiagonalUp).is_none());
        assert!(modern_frames::aim_overlay(Some(table), 0xF7, ModernPose::Standing, ModernAim::DiagonalUp).is_none());
        assert!(modern_frames::aim_overlay(Some(table), 67, ModernPose::Standing, ModernAim::DiagonalUp).is_none());
    }

    /// 导出器（人工运行）：`cargo test -p game-render-scene --lib export_full_aim_frames -- --ignored --nocapture`，
    /// 然后把 `target/samus_modern.json` 复制到 `data/content/frames/samus_modern.json`。
    ///
    /// 下蹲/弹丸及作者瞄准帧是作者定义，随导出器固定在本测试常量里，因此导出器不依赖
    /// 既有 `samus_modern.json` 即可从 NES 精灵数据完整重建整张表。
    const AUTHORED_FRAMES: &str = r#"[{"name":"crouch_idle","elements":[{"asset":1001,"index":0,"palette":0,"x":-8,"y":-12,"flip_h":false,"flip_v":false,"layer":0},{"asset":1001,"index":1,"palette":0,"x":0,"y":-12,"flip_h":false,"flip_v":false,"layer":1},{"asset":1001,"index":2,"palette":0,"x":-8,"y":-4,"flip_h":false,"flip_v":false,"layer":2},{"asset":1001,"index":3,"palette":0,"x":0,"y":-4,"flip_h":false,"flip_v":false,"layer":3},{"asset":1001,"index":4,"palette":0,"x":-8,"y":4,"flip_h":false,"flip_v":false,"layer":4},{"asset":1001,"index":5,"palette":0,"x":0,"y":4,"flip_h":false,"flip_v":false,"layer":5}],"bbox":null},{"name":"crouch_fire","elements":[{"asset":1002,"index":0,"palette":0,"x":-8,"y":-12,"flip_h":false,"flip_v":false,"layer":0},{"asset":1002,"index":1,"palette":0,"x":0,"y":-12,"flip_h":false,"flip_v":false,"layer":1},{"asset":1002,"index":2,"palette":0,"x":-8,"y":-4,"flip_h":false,"flip_v":false,"layer":2},{"asset":1002,"index":3,"palette":0,"x":0,"y":-4,"flip_h":false,"flip_v":false,"layer":3},{"asset":1002,"index":4,"palette":0,"x":-8,"y":4,"flip_h":false,"flip_v":false,"layer":4},{"asset":1002,"index":5,"palette":0,"x":0,"y":4,"flip_h":false,"flip_v":false,"layer":5},{"asset":6,"index":23,"palette":0,"x":2,"y":-4,"flip_h":true,"flip_v":false,"layer":6}],"bbox":null},{"name":"crouch_aim_diag_up","elements":[{"asset":1001,"index":0,"palette":0,"x":-8,"y":-12,"flip_h":false,"flip_v":false,"layer":0},{"asset":1001,"index":1,"palette":0,"x":0,"y":-12,"flip_h":false,"flip_v":false,"layer":1},{"asset":1001,"index":2,"palette":0,"x":-8,"y":-4,"flip_h":false,"flip_v":false,"layer":2},{"asset":1001,"index":3,"palette":0,"x":0,"y":-4,"flip_h":false,"flip_v":false,"layer":3},{"asset":1001,"index":4,"palette":0,"x":-8,"y":4,"flip_h":false,"flip_v":false,"layer":4},{"asset":1001,"index":5,"palette":0,"x":0,"y":4,"flip_h":false,"flip_v":false,"layer":5},{"asset":6,"index":105,"palette":0,"x":4,"y":-12,"flip_h":true,"flip_v":false,"layer":6}],"bbox":{"x":-8,"y":-12,"width":20,"height":24}},{"name":"crouch_aim_diag_down","elements":[{"asset":1001,"index":0,"palette":0,"x":-8,"y":-12,"flip_h":false,"flip_v":false,"layer":0},{"asset":1001,"index":1,"palette":0,"x":0,"y":-12,"flip_h":false,"flip_v":false,"layer":1},{"asset":1001,"index":2,"palette":0,"x":-8,"y":-4,"flip_h":false,"flip_v":false,"layer":2},{"asset":1001,"index":3,"palette":0,"x":0,"y":-4,"flip_h":false,"flip_v":false,"layer":3},{"asset":1001,"index":4,"palette":0,"x":-8,"y":4,"flip_h":false,"flip_v":false,"layer":4},{"asset":1001,"index":5,"palette":0,"x":0,"y":4,"flip_h":false,"flip_v":false,"layer":5},{"asset":6,"index":105,"palette":0,"x":4,"y":-4,"flip_h":true,"flip_v":true,"layer":6}],"bbox":{"x":-8,"y":-12,"width":20,"height":24}},{"name":"crouch_aim_down","elements":[{"asset":1001,"index":0,"palette":0,"x":-8,"y":-12,"flip_h":false,"flip_v":false,"layer":0},{"asset":1001,"index":1,"palette":0,"x":0,"y":-12,"flip_h":false,"flip_v":false,"layer":1},{"asset":1001,"index":2,"palette":0,"x":-8,"y":-4,"flip_h":false,"flip_v":false,"layer":2},{"asset":1001,"index":3,"palette":0,"x":0,"y":-4,"flip_h":false,"flip_v":false,"layer":3},{"asset":1001,"index":4,"palette":0,"x":-8,"y":4,"flip_h":false,"flip_v":false,"layer":4},{"asset":1001,"index":5,"palette":0,"x":0,"y":4,"flip_h":false,"flip_v":false,"layer":5},{"asset":6,"index":105,"palette":0,"x":-4,"y":-4,"flip_h":true,"flip_v":true,"layer":6}],"bbox":{"x":-8,"y":-12,"width":20,"height":24}},{"name":"projectile_diag_up_37","elements":[{"asset":6,"index":94,"palette":0,"x":0,"y":-8,"flip_h":true,"flip_v":false,"layer":0},{"asset":6,"index":95,"palette":0,"x":-8,"y":0,"flip_h":true,"flip_v":false,"layer":1}],"bbox":null},{"name":"projectile_diag_up_38","elements":[{"asset":6,"index":94,"palette":0,"x":-8,"y":-8,"flip_h":false,"flip_v":false,"layer":0},{"asset":6,"index":95,"palette":0,"x":0,"y":0,"flip_h":false,"flip_v":false,"layer":1}],"bbox":null},{"name":"projectile_diag_down_37","elements":[{"asset":6,"index":94,"palette":0,"x":0,"y":0,"flip_h":true,"flip_v":false,"layer":0},{"asset":6,"index":95,"palette":0,"x":-8,"y":-8,"flip_h":true,"flip_v":false,"layer":1}],"bbox":null},{"name":"projectile_diag_down_38","elements":[{"asset":6,"index":94,"palette":0,"x":-8,"y":0,"flip_h":false,"flip_v":false,"layer":0},{"asset":6,"index":95,"palette":0,"x":0,"y":-8,"flip_h":false,"flip_v":false,"layer":1}],"bbox":null},{"name":"projectile_down_37_38_39","elements":[{"asset":6,"index":20,"palette":0,"x":-4,"y":0,"flip_h":false,"flip_v":true,"layer":0},{"asset":6,"index":36,"palette":0,"x":-4,"y":-8,"flip_h":false,"flip_v":true,"layer":1}],"bbox":null},{"name":"aim_diag_up_0","elements":[{"asset":1003,"index":0,"palette":0,"x":-8,"y":-16,"flip_h":false,"flip_v":false,"layer":0},{"asset":1003,"index":1,"palette":0,"x":0,"y":-16,"flip_h":false,"flip_v":false,"layer":1},{"asset":1003,"index":2,"palette":0,"x":-8,"y":-8,"flip_h":false,"flip_v":false,"layer":2},{"asset":1003,"index":3,"palette":0,"x":0,"y":-8,"flip_h":false,"flip_v":false,"layer":3},{"asset":1003,"index":4,"palette":0,"x":-8,"y":0,"flip_h":false,"flip_v":false,"layer":4},{"asset":1003,"index":5,"palette":0,"x":0,"y":0,"flip_h":false,"flip_v":false,"layer":5},{"asset":1003,"index":6,"palette":0,"x":-8,"y":8,"flip_h":false,"flip_v":false,"layer":6},{"asset":1003,"index":7,"palette":0,"x":0,"y":8,"flip_h":false,"flip_v":false,"layer":7},{"asset":6,"index":105,"palette":0,"x":4,"y":-16,"flip_h":true,"flip_v":false,"layer":8}],"bbox":{"x":-8,"y":-16,"width":20,"height":32}},{"name":"aim_diag_down_0","elements":[{"asset":1003,"index":0,"palette":0,"x":-8,"y":-16,"flip_h":false,"flip_v":false,"layer":0},{"asset":1003,"index":1,"palette":0,"x":0,"y":-16,"flip_h":false,"flip_v":false,"layer":1},{"asset":1003,"index":2,"palette":0,"x":-8,"y":-8,"flip_h":false,"flip_v":false,"layer":2},{"asset":1003,"index":3,"palette":0,"x":0,"y":-8,"flip_h":false,"flip_v":false,"layer":3},{"asset":1003,"index":4,"palette":0,"x":-8,"y":0,"flip_h":false,"flip_v":false,"layer":4},{"asset":1003,"index":5,"palette":0,"x":0,"y":0,"flip_h":false,"flip_v":false,"layer":5},{"asset":1003,"index":6,"palette":0,"x":-8,"y":8,"flip_h":false,"flip_v":false,"layer":6},{"asset":1003,"index":7,"palette":0,"x":0,"y":8,"flip_h":false,"flip_v":false,"layer":7},{"asset":6,"index":105,"palette":0,"x":4,"y":0,"flip_h":true,"flip_v":true,"layer":8}],"bbox":{"x":-8,"y":-16,"width":20,"height":32}},{"name":"aim_down_0","elements":[{"asset":1003,"index":0,"palette":0,"x":-8,"y":-16,"flip_h":false,"flip_v":false,"layer":0},{"asset":1003,"index":1,"palette":0,"x":0,"y":-16,"flip_h":false,"flip_v":false,"layer":1},{"asset":1003,"index":2,"palette":0,"x":-8,"y":-8,"flip_h":false,"flip_v":false,"layer":2},{"asset":1003,"index":3,"palette":0,"x":0,"y":-8,"flip_h":false,"flip_v":false,"layer":3},{"asset":1003,"index":4,"palette":0,"x":-8,"y":0,"flip_h":false,"flip_v":false,"layer":4},{"asset":1003,"index":5,"palette":0,"x":0,"y":0,"flip_h":false,"flip_v":false,"layer":5},{"asset":1003,"index":6,"palette":0,"x":-8,"y":8,"flip_h":false,"flip_v":false,"layer":6},{"asset":1003,"index":7,"palette":0,"x":0,"y":8,"flip_h":false,"flip_v":false,"layer":7},{"asset":6,"index":105,"palette":0,"x":-4,"y":0,"flip_h":true,"flip_v":true,"layer":8}],"bbox":{"x":-8,"y":-16,"width":20,"height":32}}]"#;

    #[test]
    #[ignore]
    fn export_full_aim_frames() {
        if !game_data::assets::ensure_ready() {
            panic!("assets not ready");
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let authored: Vec<game_render::FrameDef> = serde_json::from_str(AUTHORED_FRAMES).unwrap();
        let mut table = FrameTable {
            name: modern_frames::TABLE_NAME.to_string(),
            frames: authored,
        };
        let arm_tiles = [23u16, 73, 74, 75, 105];
        let overlays = [
            ("aim_diag_up", (4, -16, false)),
            ("aim_diag_down", (4, 0, true)),
            ("aim_down", (-4, 0, true)),
        ];
        let bbox = |elements: &[FrameElement]| -> game_render::BBox {
            if elements.is_empty() {
                return game_render::BBox {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                };
            }
            let min_x = elements.iter().map(|e| e.x).min().unwrap();
            let min_y = elements.iter().map(|e| e.y).min().unwrap();
            let max_x = elements.iter().map(|e| e.x + 8).max().unwrap();
            let max_y = elements.iter().map(|e| e.y + 8).max().unwrap();
            game_render::BBox {
                x: min_x,
                y: min_y,
                width: (max_x - min_x) as u16,
                height: (max_y - min_y) as u16,
            }
        };
        // 覆盖 Samus 动画索引 0..=55 经 `ObjAnimIndexTbl` 可达的全部帧号 0..=66
        // （53 为爆炸帧，现代瞄准不套帧）；不导出不可达的 67+。
        for frame_id in 0u8..=66 {
            if frame_id == 53 {
                continue;
            }
            let base = samus_frame_sprites(frame_id, 0, 0, false, None);
            for (prefix, (arm_x, arm_y, arm_flip_v)) in overlays {
                let mut elements: Vec<FrameElement> = Vec::new();
                for sprite in base.iter().filter(|s| !arm_tiles.contains(&s.tile)) {
                    elements.push(FrameElement {
                        asset: 6,
                        index: sprite.tile,
                        palette: sprite.palette,
                        x: i32::from(sprite.x as i8),
                        y: i32::from(sprite.y as i8),
                        flip_h: sprite.flip_horizontal,
                        flip_v: sprite.flip_vertical,
                        layer: 0,
                    });
                }
                elements.push(FrameElement {
                    asset: 6,
                    index: 105,
                    palette: 0,
                    x: arm_x,
                    y: arm_y,
                    flip_h: true,
                    flip_v: arm_flip_v,
                    layer: 1,
                });
                let name = format!("{prefix}_{frame_id}");
                if table.frames.iter().any(|frame| frame.name == name) {
                    continue;
                }
                table.frames.push(game_render::FrameDef {
                    name,
                    bbox: Some(bbox(&elements)),
                    elements,
                });
            }
        }
        let out = root.join("target/samus_modern.json");
        std::fs::create_dir_all(out.parent().unwrap()).unwrap();
        std::fs::write(&out, serde_json::to_string_pretty(&table).unwrap()).unwrap();
        println!(
            "wrote {} frames={} elements={}",
            out.display(),
            table.frames.len(),
            table.frames.iter().map(|f| f.elements.len()).sum::<usize>()
        );
    }

    #[test]
    fn frame_table_data_contains_all_authored_modern_frames() {
        let table: FrameTable =
            serde_json::from_str(include_str!("../../../data/content/frames/samus_modern.json")).unwrap();
        let authored: Vec<game_render::FrameDef> = serde_json::from_str(AUTHORED_FRAMES).unwrap();
        for frame in authored {
            let stored = table
                .frames
                .iter()
                .find(|candidate| candidate.name == frame.name)
                .unwrap_or_else(|| panic!("data/content 帧表缺少作者帧 {}", frame.name));
            assert_eq!(stored, &frame, "data/content 与 AUTHORED_FRAMES 不一致：{}", frame.name);
        }
        assert_eq!(table.frames.len(), 208, "帧表应含 5 下蹲 + 198 瞄准 + 5 弹丸");
    }

    #[test]
    fn intro_and_entering_projections_drop_project_tilesets_for_nes_fade() {
        if !assets_ready_for_test() {
            return;
        }
        let layout = game_render::PageGrid {
            columns: 1,
            rows: 1,
            cells: vec![TileRef { tile: 0, palette: 0 }],
            tileset: Some(1000),
        };
        let mut projection = ModernSceneProjection::new();
        for screen in [
            ScreenView::Intro(IntroView {
                area: 0,
                layout: layout.clone(),
                samus: None,
                samus_palette_stage: 0,
            }),
            ScreenView::Entering(EnteringView {
                layout: layout.clone(),
                room_visible: true,
            }),
        ] {
            let (scene, _, _) = projection.project(&screen);
            assert!(
                scene.background.tilesets.is_empty(),
                "Intro/Entering 走 NES 调色板淡入，不应传递项目 tileset"
            );
            assert_eq!(scene.background.cells.len(), 1);
        }
    }
}
