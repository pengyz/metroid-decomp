//! NES 后端场景投影：把应用层中立 `SceneView` 转成 `Scene`。
//!
//! 调色板、对象精灵帧流与 NES 专属小精灵标记全部封装在本后端实现内；
//! 应用层不依赖本 crate。

use game_data::assets::{
    enemy_frame_off, enemy_frames, enemy_place_off, enemy_places, sprite_data,
    OBJ_FRAME_PTR_TABLE, OBJ_PLACE_PTR_TABLE,
};
use game_present::{
    DoorKind, DoorSide, DoorView, EnemyView, Facing, Scene, SceneProjection, SceneView, ScreenView,
    Sprite, TileGrid, TileRef,
};

use crate::present::{RoomPalette, SMALL_SPRITE_FLAG};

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
            let dy = crate::present::sprite_placement_delta(place_byte(place_i), flip_flags, true);
            let dx = crate::present::sprite_placement_delta(
                place_byte(place_i.wrapping_add(1)),
                flip_flags,
                false,
            );
            let final_attr = attr ^ mirror;
            out.push(Sprite {
                x: i32::from(sx.wrapping_add(dx as u8)),
                y: i32::from(sy.wrapping_add(dy as u8)),
                tile: u16::from(b),
                palette: final_attr & 3,
                flip_horizontal: final_attr & 64 != 0,
                flip_vertical: final_attr & 128 != 0,
                priority: final_attr & 32 == 0,
            });
            place_i += 2;
            frame_i += 1;
        } else if b == 252 {
            sy = sy.wrapping_add(frame_byte(frame_i.wrapping_add(1)));
            sx = sx.wrapping_add(frame_byte(frame_i.wrapping_add(2)));
            frame_i += 3;
        } else if b == 253 {
            let raw = frame_byte(frame_i.wrapping_add(1));
            attr = crate::present::new_ctrl_byte(raw, obj_cntrl.unwrap_or(0));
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

fn frame_sprites_with_override(
    frame_id: usize,
    screen_x: u8,
    screen_y: u8,
    obj_cntrl: Option<u8>,
) -> Vec<Sprite> {
    let data = sprite_data();
    if frame_id >= 252 {
        return Vec::new();
    }
    let Some(fptr) = read_u16_le(data, usize::from(OBJ_FRAME_PTR_TABLE) + frame_id * 2) else {
        return Vec::new();
    };
    let ctrl = sprite_blob(fptr);
    let Some(place_ptr) = read_u16_le(
        data,
        usize::from(OBJ_PLACE_PTR_TABLE) + usize::from(ctrl & 15) * 2,
    ) else {
        return Vec::new();
    };
    decode_sprite_stream(
        |i| sprite_blob(fptr.wrapping_add(i)),
        |i| sprite_blob(place_ptr.wrapping_add(i)),
        ctrl,
        obj_cntrl,
        screen_x,
        screen_y,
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

fn enemy_visible(enemy: &EnemyView, view: &SceneView) -> bool {
    let screen_y = enemy.y.wrapping_sub(view.scroll_y);
    let screen_x = enemy.x.wrapping_sub(view.scroll_x);
    let same_nt = (enemy.name_table_page ^ view.display_page) & 1 == 0;
    if view.horizontal {
        let carry = enemy.x >= view.scroll_x;
        if !same_nt {
            if carry {
                return false;
            }
            return u16::from(enemy.radius_x) + u16::from(screen_x) < 0x100;
        }
        if !carry {
            return false;
        }
        return enemy.radius_x < screen_x;
    }
    let carry = enemy.y >= view.scroll_y;
    if !same_nt {
        if carry {
            return false;
        }
        let sy2 = screen_y.wrapping_sub(16);
        return enemy.radius_x.wrapping_add(sy2) < 0xF0;
    }
    if !carry {
        return false;
    }
    enemy.radius_x < screen_y
}

fn enemy_object_control(enemy: &EnemyView, frame_count: u32) -> Option<u8> {
    match enemy.status {
        6 => Some(0x80 | 0x20),
        5 => Some(0x80 | 0x20 | (((frame_count & 2) >> 1) as u8)),
        _ if enemy.special_attributes & 0x80 != 0 => Some(0x80 | 0x03 | 0x20),
        _ => None,
    }
}

fn enemy_sprites(
    enemies: &[EnemyView],
    view: &SceneView,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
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
        let frame_byte = |i: u16| -> u8 {
            frames
                .get(fo as usize + usize::from(i))
                .copied()
                .unwrap_or(0xFF)
        };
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
            view.scroll_y,
            view.horizontal,
            enemy.name_table_page,
            view.display_page,
        );
        let sx = enemy.x.wrapping_sub(view.scroll_x);
        let obj_cntrl = enemy_object_control(enemy, view.frame_count);
        for mut sprite in decode_sprite_stream(
            frame_byte, place_byte, ctrl, obj_cntrl, sx, sy,
        ) {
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
) -> (u8, u8) {
    let sx = (position_x as u8).wrapping_sub(scroll_x);
    let py = position_y as u8;
    let sy = if horizontal {
        py
    } else {
        py.wrapping_sub(scroll_y)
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
) -> Vec<Sprite> {
    let obj_cntrl = if mirror && animation_frame != 7 {
        Some(0x10)
    } else {
        None
    };
    frame_sprites_with_override(usize::from(animation_frame), screen_x, screen_y, obj_cntrl)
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
    let data = sprite_data();
    let mut out = Vec::new();
    for door in doors {
        if door.phase == 0 {
            continue;
        }
        let local_x: u8 = if matches!(door.side, DoorSide::Left) {
            16
        } else {
            240
        };
        let (sx, sy) = object_screen_coords(
            local_x,
            104,
            door.page,
            display_page,
            scroll_x,
            scroll_y,
            horizontal,
        );
        if !on_screen(sx, sy) {
            continue;
        }
        let Some(frame_id) = data.get(usize::from(door.anim_base)).copied() else {
            continue;
        };
        let obj_cntrl = Some(door_object_control(door));
        for mut sprite in
            frame_sprites_with_override(usize::from(frame_id), sx as u8, sy as u8, obj_cntrl)
        {
            sprite.x += fine_x;
            sprite.y += fine_y;
            out.push(sprite);
        }
    }
    out
}

fn elevator_sprites(
    elevator: Option<game_present::ElevatorView>,
    display_page: u8,
    scroll_x: u8,
    scroll_y: u8,
    horizontal: bool,
    frame_count: u32,
    fine_x: i32,
    fine_y: i32,
) -> Vec<Sprite> {
    let Some(elevator) = elevator else {
        return Vec::new();
    };
    if frame_count & 1 != 1 {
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

/// NES 后端投影：持有房间调色板状态与标题/菜单素材缓存。
pub struct NesSceneProjection {
    palette: Option<RoomPalette>,
    title: Option<crate::title::TitleAssets>,
    last_palette: Option<[u8; 32]>,
}

impl NesSceneProjection {
    pub fn new() -> Self {
        Self {
            palette: None,
            title: None,
            last_palette: None,
        }
    }

    /// 把 `SceneView`（gameplay）投影为 `Scene` 与视口细偏移。
    fn project_game(&mut self, view: &SceneView) -> (Scene, i32, i32) {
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
        let mut cells = Vec::with_capacity(columns * rows);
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
                cells.push(layout.cell(col, row).unwrap_or(TileRef {
                    tile: 0,
                    palette: 0,
                }));
            }
        }
        let background = TileGrid {
            columns: u16::try_from(columns).unwrap_or(32),
            rows: u16::try_from(rows).unwrap_or(30),
            cells,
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
            self.palette
                .as_ref()
                .map(RoomPalette::colors)
                .unwrap_or_default()
        } else {
            crate::present::room_palette_for_area(view.area, view.palette_request).unwrap_or((
                [[game_present::Rgb::default(); 4]; 4],
                [[game_present::Rgb::default(); 4]; 4],
                game_present::Rgb::default(),
            ))
        };
        let mut sprites = Vec::new();
        if let Some(player) = view.player {
            let (sx, sy) = samus_screen_coords(
                player.position_x,
                player.position_y,
                view.scroll_x,
                view.scroll_y,
                view.horizontal,
            );
            for mut sprite in samus_frame_sprites(
                player.animation_frame,
                sx,
                sy,
                player.facing == Facing::Left,
            ) {
                sprite.x += fine_x;
                sprite.y += fine_y;
                sprites.push(sprite);
            }
            sprites.extend(enemy_sprites(
                &view.enemies,
                view,
                fine_x,
                fine_y,
            ));
            sprites.extend(door_sprites(
                &view.doors,
                display_page,
                view.scroll_x,
                view.scroll_y,
                view.horizontal,
                fine_x,
                fine_y,
            ));
            sprites.extend(elevator_sprites(
                view.elevator,
                display_page,
                view.scroll_x,
                view.scroll_y,
                view.horizontal,
                view.frame_count,
                fine_x,
                fine_y,
            ));
            for hud in &view.hud_sprites {
                let mut sprite = *hud;
                sprite.tile |= SMALL_SPRITE_FLAG;
                sprites.push(sprite);
            }
        }
        (
            Scene {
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
}

impl SceneProjection for NesSceneProjection {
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
                let (scene, bytes) =
                    crate::title::project_menu(self.title.as_ref(), menu.selection, menu.show_cursor);
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
            ScreenView::Intro(intro) => {
                let (scene, bytes) = crate::title::project_intro(
                    &intro.layout,
                    intro.samus.as_ref(),
                    intro.samus_palette_stage,
                );
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
            ScreenView::Entering(entering) => {
                let (scene, bytes) =
                    crate::title::project_entering(&entering.layout, entering.room_visible);
                self.last_palette = Some(bytes);
                (scene, 0, 0)
            }
        }
    }

    fn palette_bytes(&self) -> Option<[u8; 32]> {
        self.last_palette
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_present::{DoorKind, DoorSide, DoorView, ElevatorView};

    #[test]
    fn door_object_control_applies_palette_and_mirror() {
        if !game_data::assets::ensure_ready() {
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
            anim_base: 0,
        };
        assert_eq!(door_object_control(&door), 2 | 128 | 32);
    }

    #[test]
    fn samus_screen_coordinates_wrap_low_byte_and_page_scroll() {
        assert_eq!(samus_screen_coords(399, 176, 0, 0, true), (143, 176));
        assert_eq!(samus_screen_coords(128, 176, 0, 100, true), (128, 176));
        assert_eq!(
            samus_screen_coords(128, 50, 0, 100, false),
            (128, 50u8.wrapping_sub(100))
        );
        assert_eq!(object_screen_coords(16, 104, 1, 0, 200, 0, true), (72, 104));
        assert_eq!(object_screen_coords(16, 104, 0, 0, 200, 0, true), (-184, 104));
    }

    #[test]
    fn frame_decoder_projects_elevator_sprite_stream() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let sprites = frame_sprites(35, 128, 131);
        assert!(!sprites.is_empty());
        assert!(sprites.iter().all(|s| s.x >= 0 && s.x < 256 && s.y >= 0 && s.y < 256));
        assert!(sprites.iter().any(|s| s.tile == 4 || s.tile == 16 || s.tile == 40 || s.tile == 56));
    }

    #[test]
    fn elevator_sprites_respect_page_visibility_and_frame_parity() {
        if !game_data::assets::ensure_ready() {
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
        let page1 = Some(ElevatorView { page: 1, ..elevator.unwrap() });
        assert!(elevator_sprites(page1, 0, 0, 0, true, 1, 0, 0).is_empty());
        let visited = elevator_sprites(page1, 0, 200, 0, true, 1, 0, 0);
        assert!(!visited.is_empty());
        assert!(visited.iter().all(|s| s.x >= 0 && s.x < 256));
    }
    #[test]
    fn projection_palette_persists_and_tracks_request() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut projection = NesSceneProjection::new();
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
        if !game_data::assets::ensure_ready() {
            return;
        }
        let stand = samus_frame_sprites(0x08, 100, 100, false);
        let current = samus_frame_sprites(0x18, 100, 100, false);
        assert!(!stand.is_empty());
        assert!(!current.is_empty());
        assert_ne!(stand, current);
    }

    #[test]
    fn enemy_visibility_uses_page_and_radius() {
        let view = SceneView {
            area: 0,
            horizontal: true,
            scroll_x: 20,
            scroll_y: 0,
            display_page: 0,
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
        assert_eq!(enemy_screen_y(10, 20, false, 1, 0), 10u8.wrapping_sub(20).wrapping_sub(16));
        assert_eq!(enemy_screen_y(10, 20, false, 0, 0), 10u8.wrapping_sub(20));
        assert_eq!(enemy_screen_y(10, 20, true, 1, 0), 10);
    }
}
