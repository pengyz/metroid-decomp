//! 真实后端场景投影回归：game-app SceneView + ModernSceneProjection，
//! 并与迁移前的 legacy build_scene 构建器逐项等价校验。

use game_app::view::{scene_view, screen_view};
use game_core::input::{Buttons, InputFrame};
use game_core::sim::Sim;
use game_core::ScrollDirection;
use game_render::{Rgb, Scene, SceneProjection, ScreenView, Sprite, TileGrid, TileRef};
use game_render_modern::{ModernSceneProjection, SMALL_SPRITE_FLAG};

fn ensure_test_content_pack() {
    static INIT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INIT.get_or_init(|| {
        let bundle = game_data::test_support::ensure_test_content_bundle().expect("准备测试内容包失败");
        game_app::install_content_pack_from_path(&bundle).expect("安装测试内容包失败");
    });
    game_contract::runner::ensure_content_pack().expect("内容包初始化失败");
}

fn test_sim() -> Option<Sim> {
    ensure_test_content_pack();
    Sim::new()
}

fn press(start: bool) -> InputFrame {
    InputFrame {
        held: Buttons {
            start,
            ..Buttons::none()
        },
        player2: Buttons::none(),
    }
}

fn project(sim: &Sim, projection: &mut ModernSceneProjection, smooth: bool) -> (Scene, i32, i32) {
    projection.project(&screen_view(sim, smooth))
}

mod legacy_scene {
    use super::*;
    use game_core::sim::Sim;
    const SPRITE_DATA_BASE: u16 = 34162;

    fn sprite_blob(addr: u16) -> u8 {
        let off = usize::from(addr.wrapping_sub(SPRITE_DATA_BASE));
        game_data::assets::sprite_data().get(off).copied().unwrap_or(255)
    }

    fn read_u16_le(data: &[u8], off: usize) -> Option<u16> {
        let lo = *data.get(off)?;
        let hi = *data.get(off + 1)?;
        Some(u16::from(lo) | (u16::from(hi) << 8))
    }

    /// 按旧对象精灵帧流（`ObjDrawFrame`）解码指定动画首帧的精灵元组。
    /// `screen_x`/`screen_y` 为旧周 `u8` 屏幕坐标，`$FC` 偏移按旧语义做字节回绕。
    fn frame_sprites(frame_id: usize, screen_x: u8, screen_y: u8) -> Vec<Sprite> {
        frame_sprites_with_override(frame_id, screen_x, screen_y, None)
    }

    /// 旧 `DrawDoor` 的 `ObjectCntrl` 覆盖形：类型调色板（红 0/蓝 1/导弹 2）|
    /// MSB 标记 | 优先级（BG 后）| 槽位镜像位（`(slot&0x10)^0x10`：槽 0/32 镜像）。
    fn door_object_control(door: &game_core::door::DoorRuntime) -> u8 {
        let palette = match door.kind {
            game_core::DoorKind::Red => 0,
            game_core::DoorKind::Blue | game_core::DoorKind::BlueWithMusicSwap => 1,
            game_core::DoorKind::Missile => 2,
        };
        let mirror = ((door.slot & 16) ^ 16) & 16;
        palette | 128 | 32 | mirror
    }

    /// 按旧 `ObjDrawFrame` 解码帧流，`obj_cntrl` 为 `Some` 且 MSB=1 时应用
    /// `ObjectCntrl` 属性覆盖（`attr=(ctrl&0xC0)|(obj_cntrl&0x7F)`、bit4 追加水平镜像）。
    fn frame_sprites_with_override(frame_id: usize, screen_x: u8, screen_y: u8, obj_cntrl: Option<u8>) -> Vec<Sprite> {
        let data = game_data::assets::sprite_data();
        if frame_id >= 252 {
            return Vec::new();
        }
        let Some(fptr) = read_u16_le(data, usize::from(game_data::assets::OBJ_FRAME_PTR_TABLE) + frame_id * 2) else {
            return Vec::new();
        };
        let ctrl = sprite_blob(fptr);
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
        let Some(place_ptr) = read_u16_le(
            data,
            usize::from(game_data::assets::OBJ_PLACE_PTR_TABLE) + usize::from(ctrl & 15) * 2,
        ) else {
            return Vec::new();
        };
        let mut sx = screen_x;
        let mut sy = screen_y;
        let mut out = Vec::new();
        loop {
            let b = sprite_blob(fptr.wrapping_add(frame_i));
            if b < 252 {
                let dy = game_render_nes::present::sprite_placement_delta(
                    sprite_blob(place_ptr.wrapping_add(place_i)),
                    flip_flags,
                    true,
                );
                let dx = game_render_nes::present::sprite_placement_delta(
                    sprite_blob(place_ptr.wrapping_add(place_i + 1)),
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
                    asset: None,
                });
                place_i += 2;
                frame_i += 1;
            } else if b == 252 {
                // OffsetObjectPosition：旧 `clc adc` 无符号字节回绕。
                sy = sy.wrapping_add(sprite_blob(fptr.wrapping_add(frame_i + 1)));
                sx = sx.wrapping_add(sprite_blob(fptr.wrapping_add(frame_i + 2)));
                frame_i += 3;
            } else if b == 253 {
                let raw = sprite_blob(fptr.wrapping_add(frame_i + 1));
                attr = game_render_nes::present::new_ctrl_byte(raw, obj_cntrl.unwrap_or(0));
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

    /// 旧 Samus 屏幕坐标：位置低字节与 ScrollX 做 `u8` 回绕减法；横向滚动房
    /// 不减 ScrollY（与旧 `ObjDrawFrame` 的横/竖轴分支一致）；竖滚异名表且
    /// `y < ScrollY` 时按 `VertScrollCheck 07:DFF6` 再减 0x10（mod 240 回绕）。
    pub fn samus_screen_coords(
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
            if (name_table_page ^ display_page) & 1 != 0 && py < scroll_y {
                sy = sy.wrapping_sub(0x10);
            }
            sy
        };
        (sx, sy)
    }

    fn samus_frame_sprites(player: &game_core::player::Player, screen_x: u8, screen_y: u8) -> Vec<Sprite> {
        // 旧 `SetMirrorCntrlBit`（`ObjectCntrl` bit4=朝向）+ `ObjDrawFrame` 对
        // 正面帧（帧 7）清镜像位。
        let mirror = player.facing == game_core::Facing::Left && player.animation_frame() != 7;
        frame_sprites_with_override(
            usize::from(player.animation_frame()),
            screen_x,
            screen_y,
            if mirror { Some(0x10) } else { None },
        )
    }

    /// 对象屏幕坐标：按门/电梯所在名表页（`page`）与当前显示页关系换算成
    /// 屏幕坐标（横滚用 256、竖滚用 240 为页距），返回有符号坐标供可见性过滤。
    pub fn object_screen_coords(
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

    /// 门精灵：旧 `DrawDoor` 在门对象位置按 `animIndex` 查 `ObjectAnimIndexTbl`
    /// 得到帧号；门位于左/右边界 x=16/240、y=104，按门所在页投影。
    fn door_sprites(
        sim: &Sim,
        display_page: u8,
        scroll_x: u8,
        scroll_y: u8,
        horizontal: bool,
        fine_x: i32,
        fine_y: i32,
    ) -> Vec<Sprite> {
        let mut out = Vec::new();
        for door in sim.door_system().pages().iter().flatten() {
            if !door.drawn {
                continue;
            }
            let local_x: u8 = if matches!(door.side, game_core::DoorSide::Left) {
                16
            } else {
                240
            };
            let (sx, sy) = object_screen_coords(local_x, 104, door.page, display_page, scroll_x, scroll_y, horizontal);
            if !on_screen(sx, sy) {
                continue;
            }
            let frame_id = door.anim_frame;
            if frame_id == 0xF7 || frame_id == 0xFF {
                continue;
            }
            let obj_cntrl = Some(door_object_control(door));
            for mut sprite in frame_sprites_with_override(usize::from(frame_id), sx as u8, sy as u8, obj_cntrl) {
                sprite.x += fine_x;
                sprite.y += fine_y;
                out.push(sprite);
            }
        }
        out
    }

    /// 旧 `DrawElevator` 隔帧判定：`FrameCount` 为奇数才显示。
    fn elevator_visible_on_frame(frame_count: u32) -> bool {
        frame_count & 1 == 1
    }

    /// 电梯精灵：旧 `Elevator` 对象固定 `animFrame=$23`（电梯图案帧），位置为
    /// 电梯槽中心坐标、按当前页/滚动方向投影。
    fn elevator_sprites(
        sim: &Sim,
        display_page: u8,
        scroll_x: u8,
        scroll_y: u8,
        horizontal: bool,
        fine_x: i32,
        fine_y: i32,
    ) -> Vec<Sprite> {
        let Some(elevator) = sim.elevator_system().elevator.as_ref() else {
            return Vec::new();
        };
        // 旧 `DrawElevator`（$D806）：`lda FrameCount / lsr / bcc RTS`——隔帧显示
        // （FrameCount bit0=1 才画）。
        if !elevator_visible_on_frame(sim.tick_count()) {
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

    /// 语义场景核心：按滚动视口采样名表页（`scroll.display_page` + 行/列进位切页）。
    /// `smooth=true` 时输出比屏幕多出的尾列/行，并返回视口细偏移（0..7），由
    /// `NesRenderer::render_scrolled` 平移背景与大精灵；HUD 8×8 小精灵固定屏幕坐标。
    fn build_scene_parts(
        sim: &Sim,
        smooth: bool,
        palette: &mut Option<game_render_nes::present::RoomPalette>,
    ) -> (Scene, i32, i32) {
        let scroll_x_u8 = sim.scroll_x();
        let scroll_y_u8 = sim.scroll_y();
        let scroll_x = i32::from(scroll_x_u8);
        let scroll_y = i32::from(scroll_y_u8);
        let (fine_x, fine_y) = if smooth {
            (scroll_x.rem_euclid(8), scroll_y.rem_euclid(8))
        } else {
            (0, 0)
        };
        let base_x = scroll_x - fine_x;
        let base_y = scroll_y - fine_y;
        let columns = if fine_x == 0 { 32 } else { 33 };
        let rows = if fine_y == 0 { 30 } else { 31 };
        let room = sim.room_state();
        let display_page = sim.world().scroll.display_page & 1;
        let mut cells = Vec::with_capacity(columns * rows);
        for ty in 0..rows {
            for tx in 0..columns {
                let wx_full = base_x + i32::try_from(tx * 8).unwrap_or(0);
                let wy_full = base_y + i32::try_from(ty * 8).unwrap_or(0);
                let carry_x = ((wx_full / 256) & 1) as u8;
                let carry_y = ((wy_full / 240) & 1) as u8;
                let page = (display_page ^ carry_x ^ carry_y) & 1;
                let layout = if page == (room.active_page & 1) {
                    &room.layout
                } else {
                    room.other_layout.as_ref().unwrap_or(&room.layout)
                };
                let col = usize::try_from((wx_full.rem_euclid(256)) / 8).unwrap_or(0);
                let row = usize::try_from((wy_full.rem_euclid(240)) / 8).unwrap_or(0);
                let tile = layout
                    .cells
                    .get(row * usize::from(layout.columns) + col)
                    .map(|cell| TileRef {
                        tile: cell.tile.tile,
                        palette: cell.tile.palette,
                    })
                    .unwrap_or(TileRef { tile: 0, palette: 0 });
                cells.push(tile);
            }
        }
        let background = TileGrid {
            columns: u16::try_from(columns).unwrap_or(32),
            rows: u16::try_from(rows).unwrap_or(30),
            cells,
            tilesets: Vec::new(),
        };
        let area = sim.world().area.raw();
        // 房间显示调色板同步请求（旧 `PaletteDataPending` 的 `PaletteToggle`/Palette00
        // 写入），不是帧末被 `SelectSamusPalette` 覆写的精灵调色板选择值 `palette_pending`。
        let palette_request = sim.elevator_system().palette_request;
        if palette.is_none() {
            *palette = game_render_nes::present::RoomPalette::for_area(area);
        }
        let palette_applied = palette
            .as_mut()
            .map(|state| state.apply_request(area, palette_request))
            .unwrap_or(false);
        let (palette_background, palette_sprite, backdrop) = if palette_applied {
            palette
                .as_ref()
                .map(game_render_nes::present::RoomPalette::colors)
                .unwrap_or_default()
        } else {
            game_render_nes::present::room_palette_for_area(area, palette_request).unwrap_or((
                [[Rgb::default(); 4]; 4],
                [[Rgb::default(); 4]; 4],
                Rgb::default(),
            ))
        };
        let mut sprites = Vec::new();
        let horizontal = sim.scroll_direction().code() & 2 != 0;
        let display_page = sim.world().scroll.display_page & 1;
        if let Some(player) = sim.player() {
            let (sx, sy) = samus_screen_coords(
                player.position.x,
                player.position.y,
                scroll_x_u8,
                scroll_y_u8,
                horizontal,
                player.name_table_page(),
                display_page,
            );
            for mut sprite in samus_frame_sprites(player, sx, sy) {
                sprite.x += fine_x;
                sprite.y += fine_y;
                sprites.push(sprite);
            }
            sprites.extend(door_sprites(
                sim,
                display_page,
                scroll_x_u8,
                scroll_y_u8,
                horizontal,
                fine_x,
                fine_y,
            ));
            sprites.extend(elevator_sprites(
                sim,
                display_page,
                scroll_x_u8,
                scroll_y_u8,
                horizontal,
                fine_x,
                fine_y,
            ));
            for hud in game_core::hud::project_hud(&sim.hud()).sprites {
                sprites.push(Sprite {
                    x: hud.x,
                    y: hud.y,
                    tile: hud.tile | game_render_nes::present::SMALL_SPRITE_FLAG,
                    palette: hud.palette,
                    flip_horizontal: hud.flip_horizontal,
                    flip_vertical: hud.flip_vertical,
                    priority: hud.priority,
                    asset: None,
                });
            }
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

    /// 语义场景：当前房间/视口（32×30 语义格）+ 当前区域调色板 + 玩家/门/电梯帧流精灵 + HUD 语义精灵。
    pub fn build_scene(sim: &Sim) -> Scene {
        let mut palette = None;
        build_scene_parts(sim, false, &mut palette).0
    }

    /// 检查点截图用场景：含视口细偏移的尾列/行，返回渲染器需平移的细偏移。
    fn build_scene_scrolled(sim: &Sim) -> (Scene, i32, i32) {
        let mut palette = None;
        build_scene_parts(sim, true, &mut palette)
    }

    pub fn build_scene_scrolled_with_palette(
        sim: &Sim,
        palette: &mut Option<game_render_nes::present::RoomPalette>,
    ) -> (Scene, i32, i32) {
        build_scene_parts(sim, true, palette)
    }
}

#[test]
fn build_scene_uses_room_grid_and_player_sprite() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
    let mut projection = ModernSceneProjection::new();
    // tick 0..17 为 boot 黑屏；标题首可见帧 f19 ← tick 18。
    let boot = project(&sim, &mut projection, false).0;
    assert_eq!(boot.background.cells.len(), 0, "boot 帧应为黑屏");
    let mut title = None;
    let mut intro_samus = None;
    let mut first_hud = None;
    for frame in 1..=900u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
        if frame == 18 {
            title = Some(project(&sim, &mut projection, false).0);
        }
        // 像素帧 = tick+1：首 Samus 可见帧 f502 ← tick 501；首 HUD 帧 f803 ← tick 802。
        if frame == 501 {
            intro_samus = Some(project(&sim, &mut projection, false).0);
        }
        if frame == 802 {
            first_hud = Some(project(&sim, &mut projection, false).0);
        }
    }
    let title = title.expect("tick 18 应有标题画面");
    assert_eq!(title.background.columns, 32);
    assert_eq!(title.background.rows, 30);
    assert_eq!(title.background.cells.len(), 960);
    assert_eq!(title.sprites.len(), 40, "标题屏应投影 40 颗星 (8×8)");
    let intro = intro_samus.expect("tick 501 应有开场 Samus");
    assert_eq!(
        intro.sprites.len(),
        8,
        "开场正面 Samus（ObjFrame07）应恰好投影 8 颗 8×8 精灵"
    );
    assert!(
        intro.sprites.iter().all(|s| s.tile & SMALL_SPRITE_FLAG == 0),
        "开场不应有 HUD 小精灵"
    );
    let scene = first_hud.expect("tick 802 后应有 gameplay 画面");
    assert_eq!(
        scene.sprites.len(),
        23,
        "tick 802 首批 gameplay 帧应恰好投影 23 颗精灵（HUD 10 + Samus + 敌人）"
    );
    let hud_count = scene.sprites.iter().filter(|s| s.tile & SMALL_SPRITE_FLAG != 0).count();
    assert_eq!(hud_count, 10, "DisplayBar 基础 10 个 8×8 HUD 精灵应可见");
    assert!(scene.sprites.iter().any(|s| s.tile & SMALL_SPRITE_FLAG == 0));
    assert_eq!(
        scene.palette_background,
        project(&sim, &mut projection, false).0.palette_background
    );
}

#[test]
fn scene_projects_door_sprites_at_fixed_door_positions() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
    let mut projection = ModernSceneProjection::new();
    let mut door_tiles = 0usize;
    let mut frames = 0u32;
    for frame in 1..=2000u32 {
        let held = if frame == 310 || frame == 350 {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else if frame > 400 {
            Buttons {
                right: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        sim.tick(&InputFrame {
            held,
            player2: Buttons::none(),
        });
        frames = frame;
        if frame > 400 {
            let scene = project(&sim, &mut projection, false).0;
            door_tiles = scene
                .sprites
                .iter()
                .filter(|s| s.tile & SMALL_SPRITE_FLAG == 0)
                .filter(|s| matches!(s.tile, 15 | 31 | 47))
                .count();
            if door_tiles >= 6 {
                break;
            }
        }
    }
    assert!(
        door_tiles >= 6,
        "第 {frames} 帧仍未投影到门关闭帧 6 个精灵，实际 {door_tiles}"
    );
    let scene = project(&sim, &mut projection, false).0;
    let horizontal = sim.scroll_direction().code() & 2 != 0;
    let display_page = sim.world().scroll.display_page & 1;
    let expected: std::collections::BTreeSet<(u8, bool)> = sim
        .door_system()
        .pages()
        .iter()
        .flatten()
        .filter(|door| door.phase != 0)
        .filter(|door| {
            let local_x = if matches!(door.side, game_core::DoorSide::Left) {
                16
            } else {
                240
            };
            let (sx, sy) = legacy_scene::object_screen_coords(
                local_x,
                104,
                door.page,
                display_page,
                sim.scroll_x(),
                sim.scroll_y(),
                horizontal,
            );
            (-64..272).contains(&sx) && (-64..256).contains(&sy)
        })
        .map(|door| {
            let palette = match door.kind {
                game_core::DoorKind::Red => 0,
                game_core::DoorKind::Blue | game_core::DoorKind::BlueWithMusicSwap => 1,
                game_core::DoorKind::Missile => 2,
            };
            (palette, ((door.slot & 16) ^ 16) & 16 != 0)
        })
        .collect();
    let observed: std::collections::BTreeSet<(u8, bool)> = scene
        .sprites
        .iter()
        .filter(|s| s.tile & SMALL_SPRITE_FLAG == 0)
        .filter(|s| matches!(s.tile, 15 | 31 | 47))
        .map(|s| (s.palette, s.flip_horizontal))
        .collect();
    assert!(!observed.is_empty());
    assert!(
        observed.is_subset(&expected),
        "门精灵 palette/flip 应为 {expected:?}，实际 {observed:?}"
    );
}

#[test]
fn scene_palette_tracks_room_request_over_persistent_state() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().unwrap();
    for frame in 1..=362u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        sim.tick(&input);
    }
    let mut projection = ModernSceneProjection::new();
    let scene = project(&sim, &mut projection, false).0;
    let expected = game_render_nes::present::RoomPalette::for_area(0).unwrap();
    assert_eq!(scene.palette_background, expected.colors().0);
}

#[test]
fn scene_palette_uses_request_not_pending_and_persists() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().unwrap();
    // 到达 Game 阶段（标准路线：tick 802 起）后再验证 gameplay 调色板请求语义。
    for frame in 1..=802u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        sim.tick(&input);
    }
    sim.elevator_system_mut().palette_request = 6;
    sim.elevator_system_mut().palette_pending = 2;
    let mut expected = game_render_nes::present::RoomPalette::for_area(0).unwrap();
    assert!(expected.apply_request(0, 6));
    let mut pending_only = game_render_nes::present::RoomPalette::for_area(0).unwrap();
    assert!(pending_only.apply_request(0, 2));
    assert_ne!(expected, pending_only);
    let mut projection = ModernSceneProjection::new();
    let scene1 = project(&sim, &mut projection, false).0;
    assert_eq!(scene1.palette_background, expected.colors().0);
    assert_eq!(scene1.palette_sprite, expected.colors().1);
    assert_eq!(scene1.backdrop, expected.colors().2);
    let scene2 = project(&sim, &mut projection, false).0;
    assert_eq!(scene2.palette_background, scene1.palette_background);
    assert_eq!(scene2.palette_sprite, scene1.palette_sprite);
}

#[test]
fn build_scene_uses_hud_projection_and_scrolled_view() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
    // 到达 Game 阶段（首 HUD 帧 f803 ← tick 802）后再验证 HUD/滚动投影。
    for frame in 1..=803u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
    }
    let mut projection = ModernSceneProjection::new();
    let (scene, fine_x, fine_y) = project(&sim, &mut projection, true);
    assert_eq!(scene.background.columns, 32 + u16::from(fine_x != 0));
    assert_eq!(scene.background.rows, 30 + u16::from(fine_y != 0));
    let hud = game_core::hud::project_hud(&sim.hud());
    let hud_sprites: Vec<_> = scene
        .sprites
        .iter()
        .filter(|s| s.tile & SMALL_SPRITE_FLAG != 0)
        .collect();
    assert_eq!(hud_sprites.len(), hud.sprites.len());
    for (scene_sprite, expected) in hud_sprites.iter().zip(hud.sprites.iter()) {
        assert_eq!(scene_sprite.tile & !SMALL_SPRITE_FLAG, expected.tile);
        assert_eq!((scene_sprite.x, scene_sprite.y), (expected.x, expected.y));
    }
}

#[test]
fn vertical_scroll_samus_sprite_uses_cross_nametable_offset() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
    for frame in 1..=800u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
    }
    // area0 room 0x1C @ map(3,22)：竖滚邻接同房、房间无敌人（渲染对照干净）。
    assert!(sim.place_room(0, 0x1C, 3, 22, 100, 113));
    for frame in 801..=940u32 {
        if frame == 940 {
            sim.set_scroll_direction(ScrollDirection::Up);
        }
        let _ = sim.tick(&press(false));
    }
    let mut triggered = None;
    for frame in 941..=1120u32 {
        let held = Buttons {
            up: frame >= 1000,
            jump: frame == 1000,
            ..Buttons::none()
        };
        let _ = sim.tick(&InputFrame {
            held,
            player2: Buttons::none(),
        });
        let player = sim.player().expect("player");
        let scroll_y = sim.scroll_y();
        let display_page = sim.world().scroll.display_page & 1;
        if (player.name_table_page() ^ display_page) & 1 != 0 && (player.position.y as u8) < scroll_y {
            triggered = Some((
                frame,
                player.position.x,
                player.position.y,
                scroll_y,
                player.name_table_page(),
                display_page,
            ));
            break;
        }
    }
    let (frame, px, py, scroll_y, hi, display) =
        triggered.expect("竖滚跳跃应跨名表页（hi != display_page 且 y < scroll_y）");
    assert!(frame >= 1004, "应在跳跃竖滚后触发，实际 f{}", frame);
    let py8 = py as u8;
    let (_, sy) = legacy_scene::samus_screen_coords(px, py, 0, scroll_y, false, hi, display);
    assert_eq!(sy, py8.wrapping_sub(scroll_y).wrapping_sub(0x10));
    assert_ne!(sy, py8.wrapping_sub(scroll_y));
    let mut old_palette = None;
    let (old_scene, old_fx, old_fy) = legacy_scene::build_scene_scrolled_with_palette(&sim, &mut old_palette);
    let mut projection = ModernSceneProjection::new();
    let view_full = scene_view(&sim, true);
    let (new_scene, new_fx, new_fy) = projection.project(&ScreenView::Game(view_full));
    assert_eq!((old_fx, old_fy), (new_fx, new_fy));
    assert_eq!(old_scene, new_scene, "竖滚跨名表时旧/新 Samus 投影应一致");
}

#[test]
fn game_app_view_matches_legacy_scene_builder() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
    for frame in 1..=400u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
    }
    let mut old_palette = None;
    let (old_scene, old_fx, old_fy) = legacy_scene::build_scene_scrolled_with_palette(&sim, &mut old_palette);
    let mut projection = ModernSceneProjection::new();
    let view_full = scene_view(&sim, true);
    let (new_scene, new_fx, new_fy) = projection.project(&ScreenView::Game(view_full.clone()));
    assert_eq!((old_fx, old_fy), (new_fx, new_fy));
    let mut view_without_enemies = view_full.clone();
    view_without_enemies.enemies.clear();
    let (without_enemy_scene, _, _) = projection.project(&ScreenView::Game(view_without_enemies));
    assert_eq!(old_scene, without_enemy_scene);
    assert!(
        new_scene.sprites.len() > without_enemy_scene.sprites.len(),
        "the full projection must include enemy sprites that the old builder omitted"
    );
}

#[test]
fn projection_includes_sim_enemies_and_player_animation_frame() {
    if !game_data::assets::ensure_ready() {
        return;
    }
    let mut sim = test_sim().expect("Sim::new 需要资产包与起始房间内容");
    for frame in 1..=400u32 {
        let input = if frame == 310 || frame == 350 {
            press(true)
        } else {
            press(false)
        };
        let _ = sim.tick(&input);
    }
    let view = scene_view(&sim, true);
    assert_eq!(
        view.player.expect("player").animation_frame,
        sim.player().expect("sim player").animation_frame()
    );
    assert!(!view.enemies.is_empty(), "room should expose enemy slots to render");
    let mut projection = ModernSceneProjection::new();
    let (full, _, _) = projection.project(&ScreenView::Game(view.clone()));
    let mut without = view.clone();
    without.enemies.clear();
    let (no_enemies, _, _) = projection.project(&ScreenView::Game(without));
    assert!(
        full.sprites.len() > no_enemies.sprites.len(),
        "projection must append enemy sprites"
    );
}
