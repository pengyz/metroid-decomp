//! 仿真态 → 中立展示输入：应用层只采样语义状态，不接触具体后端类型。

use std::collections::HashMap;

use game_core::content::{installed_content_pack, load_room_layout, ContentPack, PROJECT_ASSET_ID_BASE};
use game_core::enemies::{EnemyExplosionSlot, EnemySlot, SkreeProjectileSlot};
use game_core::flow::TitlePhase;
use game_core::sim::Sim;
use game_core::world::world_room_number_in;
use game_core::{AreaId, Facing, MapCell, Mode, PlayerAction, RoomKey, RoomLayout, StatueKind};
use game_render::{
    CameraOffset, DoorView, ElevatorView, EnemyExplosionView, EnemyView, EnteringView, IntroView, ItemView,
    MenuSelection, MenuView, PageGrid, PlayerView, ProjectileView, Scene, SceneProjection, SceneView, ScreenKind,
    ScreenView, SkreeProjectileView, Sprite, StatueView, TitleView, WideView, WorldPage,
};

/// 敌人/敌弹六槽 → OAM 写入序（旧 `UpdateAllEnemies 07:F345` /
/// `UpdateAllEnProjectiles 07:F93B` 都从槽 5 递减到槽 0：低 OAM 编号优先显示）。
fn project_enemy_slots(slots: &[EnemySlot]) -> Vec<EnemyView> {
    slots
        .iter()
        .rev()
        .filter(|slot| slot.status != 0 && slot.status < 7 && slot.anim_frame != u8::MAX)
        .map(|slot| EnemyView {
            status: slot.status,
            x: slot.x,
            y: slot.y,
            name_table_page: slot.name_table_page,
            anim_frame: slot.anim_frame,
            radius_x: slot.radius_x,
            special_attributes: slot.special_attributes,
        })
        .collect()
}

/// 敌人爆炸子槽（旧 `UpdateAllEnemyExplosions 07:FA9D`，槽 0→3 顺序写 OAM）。
///
/// 以“本拍是否真的执行了 `DrawEnemy`”标志投影（旧 `UpdateEnemyExplosion 07:FAB4`
/// 在 `RemoveEnemy` 后仍 `jmp AnimDrawEnemy`；status 清 0 当拍仍画最后有效帧）。
fn project_explosion_slots(
    slots: &[EnemyExplosionSlot; game_core::enemies::ENEMY_EXPLOSION_SLOT_COUNT],
    drawn: &[bool; game_core::enemies::ENEMY_EXPLOSION_SLOT_COUNT],
) -> Vec<EnemyExplosionView> {
    slots
        .iter()
        .zip(drawn.iter())
        .filter(|(slot, drawn)| **drawn && slot.anim_frame != u8::MAX && slot.anim_frame != 247)
        .map(|(slot, _)| EnemyExplosionView {
            x: slot.x,
            y: slot.y,
            name_table_page: slot.name_table_page,
            anim_frame: slot.anim_frame,
        })
        .collect()
}

/// Skree 爆体弹（旧 `UpdateAllSkreeProjectiles 07:FBDD`，槽 3→0 顺序写 OAM）。
///
/// 同样按“本拍已写 OAM”标志投影：`dieDelay` 由 1 减到 0 的成功移动当拍
/// 旧 `UpdateSkreeProjectile 07:FBEC` 仍 `jsr ObjDrawFrame`。
fn project_skree_projectile_slots(
    slots: &[SkreeProjectileSlot; game_core::enemies::SKREE_PROJECTILE_SLOT_COUNT],
    drawn: &[bool; game_core::enemies::SKREE_PROJECTILE_SLOT_COUNT],
) -> Vec<SkreeProjectileView> {
    slots
        .iter()
        .rev()
        .zip(drawn.iter().rev())
        .filter(|(_, drawn)| **drawn)
        .map(|(slot, _)| SkreeProjectileView {
            x: slot.x,
            y: slot.y,
            name_table_page: slot.name_table_page,
        })
        .collect()
}

/// 一页房间网格 → 中立 `PageGrid`。
pub fn page_grid(layout: &RoomLayout) -> PageGrid {
    page_grid_with_tileset(layout, None)
}

/// 一页房间网格 → 中立 `PageGrid`，并登记该页项目 tileset id。
pub fn page_grid_with_tileset(layout: &RoomLayout, tileset: Option<u16>) -> PageGrid {
    PageGrid {
        columns: layout.columns,
        rows: layout.rows,
        cells: layout
            .cells
            .iter()
            .map(|cell| game_render::TileRef {
                tile: cell.tile.tile,
                palette: cell.tile.palette,
            })
            .collect(),
        tileset,
    }
}

fn project_tileset(id: u16) -> Option<u16> {
    (id >= PROJECT_ASSET_ID_BASE).then_some(id)
}

fn tileset_for_room(pack: &ContentPack, area: AreaId, room: u8) -> Option<u16> {
    pack.room(RoomKey::new(area, room))
        .and_then(|definition| definition.tileset)
        .and_then(project_tileset)
}

fn tileset_for_cell(pack: &ContentPack, area: AreaId, cell: MapCell) -> Option<u16> {
    let x = u8::try_from(cell.x).ok()?;
    let y = u8::try_from(cell.y).ok()?;
    let room = pack.grid(area)?.cell(x, y)?.instance.as_ref()?.room;
    pack.room(room)?.tileset.and_then(project_tileset)
}

fn room_layout_tileset(pack: Option<&ContentPack>, room: &game_core::room::RoomState) -> Option<u16> {
    pack.and_then(|pack| tileset_for_cell(pack, room.area, room.layout_cell))
}

fn other_layout_tileset(pack: Option<&ContentPack>, room: &game_core::room::RoomState) -> Option<u16> {
    pack.and_then(|pack| {
        room.other_layout_cell
            .and_then(|cell| tileset_for_cell(pack, room.area, cell))
    })
}

/// 构造一帧中立场景输入。
pub fn scene_view(sim: &Sim, smooth: bool) -> SceneView {
    let room = sim.room_state();
    let pack = installed_content_pack();
    let layout_tileset = room_layout_tileset(pack.as_deref(), room);
    let other_tileset = other_layout_tileset(pack.as_deref(), room);
    let doors = sim
        .door_system()
        .pages()
        .iter()
        .flatten()
        .map(|door| DoorView {
            page: door.page,
            side: door.side,
            kind: door.kind,
            slot: door.slot,
            phase: door.phase,
            anim_frame: door.anim_frame,
            drawn: door.drawn,
        })
        .collect();
    let elevator = sim.elevator_system().elevator.as_ref().map(|elevator| ElevatorView {
        page: elevator.page,
        position_x: elevator.position_x,
        position_y: elevator.position_y,
        anim_frame: elevator.anim_frame,
    });
    // 旧 `SamusElevator 07:D423`：电梯移动/居中/滚动相位只在奇数 FrameCount 帧
    // 调 `AnimDrawObject`（status 5=FadeOut、7=FadeIn 除外，每帧画）；
    // `ElevatorIdle 07:D7D1` 的 `SetSamusAnim(SamusFront)` 已在 begin_elevator_ride 落地。
    // 偶数帧不写 OAM → 乘梯期间 Samus 隔帧闪烁（与电梯平台同奇偶）。
    let elevator_phase = sim.elevator_system().phase();
    let elevator_hidden_on_even = !matches!(
        elevator_phase,
        game_core::ElevatorPhase::FadeOut | game_core::ElevatorPhase::FadeIn
    ) && sim.drawn_frame_count() & 1 == 0;
    let player = sim.player().map(|player| PlayerView {
        position_x: player.position.x,
        position_y: player.position.y,
        name_table_page: player.name_table_page(),
        animation_reset_index: player.animation_reset_index(),
        animation_frame: player.animation_frame(),
        facing: player.facing,
        explode_draw_counter: player.explode_draw_counter,
        hidden: player.action == PlayerAction::Exploding
            || (player.action == PlayerAction::Elevator && elevator_hidden_on_even),
        modern_pose: player.modern_pose,
        modern_aim: player.modern_aim,
    });
    let projectiles: Vec<ProjectileView> = sim
        .projectiles()
        .iter()
        .filter(|projectile| projectile.is_active() || projectile.draw_after_clear)
        .map(|projectile| ProjectileView {
            position_x: projectile.position.x,
            position_y: projectile.position.y,
            name_table_page: projectile.name_table_page,
            anim_frame: projectile.anim_frame,
            direction: projectile.direction,
        })
        .collect();
    let enemies = project_enemy_slots(sim.enemy_slots());
    let enemy_projectiles = project_enemy_slots(sim.enemy_projectile_slots());
    // 敌人爆炸子槽（旧 UpdateAllEnemyExplosions 07:FA9D，槽 0→3 顺序写 OAM）。
    let enemy_explosions = project_explosion_slots(sim.enemy_explosions(), sim.drawn_enemy_explosions());
    let skree_projectiles =
        project_skree_projectile_slots(sim.enemy_skree_projectiles(), sim.drawn_enemy_skree_projectiles());
    // 地图上的 PowerUp 道具球（旧 `UpdateAllPowerUps 07:DB37`）：投影自最近一次
    // `UpdateWorld` 写入 OAM 阴影的槽快照——先画 OAM 后判拾取，冻结期（WaitTimer/暂停/载房）
    // 不重写 OAM 故球保留。快照由 `Sim` 记录当拍真正写入 OAM 的道具（已按当拍房间
    // 可通行性过滤）；此处不得用当前房间布局重新过滤（载房冻结帧的 `room` 已切换，
    // 重过滤会把旧 OAM 阴影按新房间裁剪）。
    let items: Vec<ItemView> = sim
        .drawn_items()
        .iter()
        .filter_map(|slot| {
            let kind = slot.kind?;
            Some(ItemView {
                kind: kind.as_u8(),
                x: slot.x,
                y: slot.y,
                name_table_page: slot.name_table & 1,
            })
        })
        .collect();
    // 雕像（旧 `UpdateAllStatues 07:D9D4` → `UpdateStatue 07:DA1A`）：`Statue.hi`
    // 由 `LoadStatues 07:EC2F` 的 `GetNameTableAtScrollDir` 决定；`UpdateStatue` 的
    // 闪烁判定读 `KraidStatueStatus`/`RidleyStatueStatus`（= `progress.status(kind)`）。
    let statues: Vec<StatueView> = sim
        .statues()
        .slots()
        .iter()
        .map(|slot| StatueView {
            x: slot.x,
            y: slot.y,
            name_table_page: sim.statues().hi(),
            status: sim.progress().status(slot.kind),
            frame_id: match slot.kind {
                StatueKind::Kraid => 101,
                StatueKind::Ridley => 102,
            },
        })
        .collect();
    let hud_sprites = if sim.player().is_some() {
        game_core::hud::project_hud(&sim.hud())
            .sprites
            .into_iter()
            .map(|hud| Sprite {
                x: hud.x,
                y: hud.y,
                tile: hud.tile,
                palette: hud.palette,
                flip_horizontal: hud.flip_horizontal,
                flip_vertical: hud.flip_vertical,
                priority: hud.priority,
            })
            .collect()
    } else {
        Vec::new()
    };
    let draw_scroll = sim.draw_scroll();
    SceneView {
        area: sim.world().area.raw(),
        palette_request: sim.elevator_system().palette_request,
        scroll_x: sim.scroll_x(),
        scroll_y: sim.scroll_y(),
        display_page: sim.world().scroll.display_page,
        draw_scroll_x: draw_scroll.scroll_x,
        draw_scroll_y: draw_scroll.scroll_y,
        draw_display_page: draw_scroll.display_page,
        horizontal: sim.scroll_direction().code() & 2 != 0,
        smooth,
        active_page: room.active_page,
        layout: page_grid_with_tileset(&room.layout, layout_tileset),
        other_layout: room
            .other_layout
            .as_ref()
            .map(|layout| page_grid_with_tileset(layout, other_tileset)),
        player,
        projectiles,
        enemies,
        enemy_projectiles,
        enemy_explosions,
        skree_projectiles,
        items,
        doors,
        elevator,
        statues,
        frame_count: sim.tick_count(),
        // OAM 阴影绘制拍的 NES FrameCount（冻结期保持，供 item 调色板/闪烁消费）。
        draw_frame_count: sim.drawn_frame_count(),
        hud_sprites,
        content: pack,
    }
}

/// 正面站姿帧号（`ObjFrame_SamusFront`，`obj_anim_index_tbl()[4]=7`；与侧面站姿 8 区分）。
const FRONT_STANDING_FRAME: u8 = 7;

/// 标题第一可见帧号（像素帧；= tick + 1）。
const TITLE_FIRST_VISIBLE_FRAME: u32 = 19;
/// 标题淡入可见步进的首帧（7 步：100,116,132,148,164,180,196）。
const TITLE_FADE_FRAMES: [u32; 7] = [100, 116, 132, 148, 164, 180, 196];

/// 画面类别：由仿真模式/相位判定（纯函数）。
pub fn screen_kind(sim: &Sim) -> ScreenKind {
    match sim.mode() {
        Mode::Title => match sim.title_phase() {
            TitlePhase::StartMenu => ScreenKind::Menu,
            TitlePhase::StartTransition
            | TitlePhase::PowerOn
            | TitlePhase::IntroInit
            | TitlePhase::IntroBackground
            | TitlePhase::IntroFadeDelay
            | TitlePhase::IntroFade
            | TitlePhase::TitleReady => ScreenKind::Title,
            // 密码屏/GameOver/Ending 等：当前按 gameplay 投影（范围外，另立任务）。
            _ => ScreenKind::Game,
        },
        Mode::Game => {
            if sim.player().is_none() {
                ScreenKind::Entering
            } else if sim.intro_lock_total() > 0 && sim.intro_lock_elapsed() < sim.intro_lock_total() {
                ScreenKind::Intro
            } else {
                ScreenKind::Game
            }
        }
        // 结局/credits 渲染不在本阶段范围（另立任务）：按 gameplay 视图兜底。
        Mode::Ending => ScreenKind::Game,
    }
}

/// 星调色板条目（按 FCEUX 逐帧实测；`None` = 基础色）。
///
/// 注意（限制）：这是**绝对帧号表**，只对「标题自 tick 0 进入、无重入」的当前路线成立
/// （标准路线实测 f19..539 全对，见 docs/findings/title-intro-rendering.md §3）。
/// 若将来标题可重入或从其他相位进入，须改由 `IntroStarOffset`/`PaletteDataPending`
/// 等仿真态推导（当前 Sim 未导出这两个字段，属范围外）。
fn star_override(frame: u32) -> Option<u8> {
    match frame {
        // 早期：35 起每 16 帧换档；99 单帧 @6
        35..=98 => Some(((frame - 35) / 16 + 2) as u8),
        99 => Some(6),
        // 淡入写回调色板 base：每个写入帧（100,116,...,212）后到下一档前为 None
        115 => Some(7),
        131 => Some(0),
        147 => Some(1),
        163 => Some(2),
        179 => Some(3),
        195 => Some(4),
        211 => Some(5),
        100..=114 | 116..=130 | 132..=146 | 148..=162 | 164..=178 | 180..=194 | 196..=210 | 212..=226 => None,
        // 227 起恢复 16 帧连续窗口：227–242 @6、243–258 @7、259–274 @0、…
        227.. => Some((((frame - 227) / 16 + 6) % 8) as u8),
        _ => None,
    }
}

/// 标题淡入步进 0..=7。
fn fade_step(frame: u32) -> u8 {
    TITLE_FADE_FRAMES.iter().filter(|start| frame >= **start).count() as u8
}

/// 开场 Samus 的淡入档位（0=不画；1..=4=Palette13..16）。
fn samus_palette_stage(timer: u8) -> u8 {
    if timer > 30 {
        0
    } else if timer <= 4 {
        4
    } else if timer <= 11 {
        3
    } else if timer <= 20 {
        2
    } else {
        1
    }
}

/// 构造一帧画面视图（`frame = tick + 1`：FCEUX 像素帧 f 显示的是 tick f-1 的结果）。
pub fn screen_view(sim: &Sim, smooth: bool) -> ScreenView {
    let frame = sim.tick_count() + 1;
    match screen_kind(sim) {
        ScreenKind::Title => {
            let phase = sim.title_phase();
            let visible = frame >= TITLE_FIRST_VISIBLE_FRAME && phase != TitlePhase::StartTransition;
            ScreenView::Title(TitleView {
                visible,
                fade_step: if visible { fade_step(frame) } else { 0 },
                star_override: if visible { star_override(frame) } else { None },
            })
        }
        ScreenKind::Menu => {
            let selection = if sim.continue_selected() {
                MenuSelection::Continue
            } else {
                MenuSelection::Start
            };
            let age = sim.menu_age();
            // `age>=3`（确认拍后延迟）分支：标准路线 confirm 时 age=38，TAS 路线属 A10 不严格，
            // 两条实测路线均未触发该分支；规则由方案审计给出（P13），待新路线补测。
            let show_cursor = match selection {
                MenuSelection::Start if sim.menu_confirmed() => age >= 3,
                _ => age >= 2,
            };
            ScreenView::Menu(MenuView { selection, show_cursor })
        }
        ScreenKind::Intro => {
            let room = sim.room_state();
            let pack = installed_content_pack();
            let tileset = room_layout_tileset(pack.as_deref(), room);
            let timer = sim.intro_timer();
            let stage = samus_palette_stage(timer);
            let draw = stage > 0 && frame % 2 == 0;
            let samus = if draw {
                sim.player().map(|player| PlayerView {
                    position_x: player.position.x,
                    position_y: player.position.y,
                    name_table_page: 0,
                    animation_reset_index: 0,
                    animation_frame: FRONT_STANDING_FRAME,
                    facing: Facing::Right,
                    explode_draw_counter: 0,
                    hidden: false,
                    modern_pose: game_core::ModernPose::Standing,
                    modern_aim: game_core::ModernAim::Forward,
                })
            } else {
                None
            };
            ScreenView::Intro(IntroView {
                area: sim.world().area.raw(),
                layout: page_grid_with_tileset(&room.layout, tileset),
                samus,
                samus_palette_stage: stage,
            })
        }
        ScreenKind::Entering => {
            let room = sim.room_state();
            let pack = installed_content_pack();
            let tileset = room_layout_tileset(pack.as_deref(), room);
            ScreenView::Entering(EnteringView {
                layout: page_grid_with_tileset(&room.layout, tileset),
                room_visible: sim.entering_remaining() <= 1,
            })
        }
        ScreenKind::Game => ScreenView::Game(scene_view(sim, smooth)),
    }
}

/// 构造宽视口连续世界取景输入（仅游戏画面使用）。
///
/// 基准格取当前显示页对应的房间格（显示页奇偶 == 活动页奇偶时取
/// `layout_cell`，否则取 `other_layout_cell`，另一页尚未装载时退化为
/// `layout_cell`）。`pages` 覆盖基准格向右 3 格、向下 2 格的可见范围；
/// 当前/邻格布局优先，其余按世界图房号读布局并复用 `cache`
/// （键 `(area, map_x, map_y)`）。注意：滚动刚触发 `pending_room` 的一帧里
/// 另一页可能还是旧邻房，NES 单屏窗口由投影层按页奇偶直接选用
/// `layout`/`other_layout`，只有超出 256 的扩展列才依赖本函数的世界格。
pub fn wide_view(sim: &Sim, viewport_width: u16, cache: &mut HashMap<(u8, u8, u8), Option<PageGrid>>) -> WideView {
    let room = sim.room_state();
    let pack = installed_content_pack();
    let layout_tileset = room_layout_tileset(pack.as_deref(), room);
    let other_tileset = other_layout_tileset(pack.as_deref(), room);
    let layout_cell = room.layout_cell();
    let other_cell = room.other_layout_cell();
    let display_page = sim.world().scroll.display_page;
    let base_cell = if (display_page & 1) == (room.active_page & 1) {
        layout_cell
    } else {
        other_cell.unwrap_or(layout_cell)
    };
    let area = sim.world().area.raw();
    let mut pages = Vec::new();
    for dy in 0..2u16 {
        for dx in 0..3u16 {
            let cell = MapCell::new(base_cell.x.saturating_add(dx), base_cell.y.saturating_add(dy));
            let grid = if cell == layout_cell {
                Some(page_grid_with_tileset(&room.layout, layout_tileset))
            } else if Some(cell) == other_cell {
                room.other_layout
                    .as_ref()
                    .map(|layout| page_grid_with_tileset(layout, other_tileset))
            } else {
                let (Ok(cell_x), Ok(cell_y)) = (u8::try_from(cell.x), u8::try_from(cell.y)) else {
                    continue;
                };
                let key = (area, cell_x, cell_y);
                if let Some(cached) = cache.get(&key) {
                    cached.clone()
                } else {
                    let grid = world_room_number_in(area, cell_x, cell_y).and_then(|number| {
                        let layout = load_room_layout(area, number)?;
                        let tileset = pack
                            .as_deref()
                            .and_then(|pack| tileset_for_room(pack, AreaId::from_raw(area), number));
                        Some(page_grid_with_tileset(&layout, tileset))
                    });
                    cache.insert(key, grid.clone());
                    grid
                }
            };
            if let Some(grid) = grid {
                let Ok(map_x) = u8::try_from(cell.x) else {
                    continue;
                };
                let Ok(map_y) = u8::try_from(cell.y) else {
                    continue;
                };
                pages.push(WorldPage { map_x, map_y, grid });
            }
        }
    }
    WideView {
        viewport_width,
        map_x: u8::try_from(base_cell.x).unwrap_or(0),
        map_y: u8::try_from(base_cell.y).unwrap_or(0),
        pages,
        // 默认路径：相机偏移等于 NES 滚动输出，像素不变。
        camera: Some(CameraOffset {
            x: sim.scroll_x().into(),
            y: sim.scroll_y().into(),
        }),
    }
}

/// 构造一帧画面视图与可选的宽视口连续世界取景（视口宽于 256 且为游戏画面时）。
pub fn screen_view_wide(
    sim: &Sim,
    smooth: bool,
    viewport_width: u16,
    cache: &mut HashMap<(u8, u8, u8), Option<PageGrid>>,
) -> (ScreenView, Option<WideView>) {
    let view = screen_view(sim, smooth);
    if viewport_width <= 256 || screen_kind(sim) != ScreenKind::Game {
        return (view, None);
    }
    let wide = wide_view(sim, viewport_width, cache);
    (view, Some(wide))
}

/// 调用注入的投影后端，产出场景与视口细偏移。
pub fn project_scene(sim: &Sim, projection: &mut dyn SceneProjection, smooth: bool) -> (Scene, i32, i32) {
    projection.project(&screen_view(sim, smooth))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_sim() -> Option<Sim> {
        crate::ensure_test_content_pack();
        Sim::new()
    }
    use game_core::{Buttons, InputFrame};

    #[test]
    fn page_grid_keeps_layout_dimensions_for_wide_rooms() {
        // P0-2：页网格尺寸直接取自 RoomLayout，不再假定固定 32×30 或固定页数。
        let columns = 48u16;
        let rows = 30u16;
        let layout = RoomLayout {
            columns,
            rows,
            cells: vec![
                game_core::RoomCell {
                    tile: game_core::TileRef { tile: 200, palette: 0 },
                    passable: true,
                };
                48 * 30
            ],
            palette: 0,
        };
        let grid = page_grid(&layout);
        assert_eq!(grid.columns, 48);
        assert_eq!(grid.rows, 30);
        assert_eq!(grid.cells.len(), 48 * 30);
        assert_eq!(grid.cells[47].tile, 200);
        assert_eq!(grid.cells[grid.cells.len() - 1].tile, 200);
        // 32×30 默认尺寸保持原样。
        let default = page_grid(&RoomLayout {
            columns: game_core::content::TILE_COLUMNS,
            rows: game_core::content::TILE_ROWS,
            cells: vec![
                game_core::RoomCell {
                    tile: game_core::TileRef { tile: 255, palette: 0 },
                    passable: true,
                };
                32 * 30
            ],
            palette: 0,
        });
        assert_eq!((default.columns, default.rows), (32, 30));
        assert_eq!(default.cells.len(), 960);
    }

    #[test]
    fn scene_view_reads_draw_frame_count_and_items_from_shadow_snapshot() {
        let Some(mut sim) = test_sim() else {
            return;
        };
        // 标题阶段不跑 `UpdateWorld`：OAM 阴影快照保持初值（未写入过道具/FC=0xFF）。
        for _ in 0..3 {
            let _ = sim.tick(&InputFrame {
                held: Buttons::none(),
                player2: Buttons::none(),
            });
        }
        let view = scene_view(&sim, true);
        assert_eq!(view.frame_count, sim.tick_count());
        assert_eq!(view.draw_frame_count, sim.drawn_frame_count());
        assert_eq!(view.draw_frame_count, 255);
        assert!(view.items.is_empty(), "未绘制过的 OAM 阴影不含道具");
    }

    #[test]
    fn enemy_slots_project_in_low_index_order_five_to_zero() {
        // 旧 `UpdateAllEnemies 07:F345` / `UpdateAllEnProjectiles 07:F93B` 都从槽 5 递减到
        // 槽 0 写入 OAM：低编号精灵优先显示，故投影顺序必须 5→0（激活槽跳过）。
        let mut slots = [EnemySlot::default(); 6];
        for (index, slot) in slots.iter_mut().enumerate() {
            slot.status = 2;
            slot.anim_frame = 1;
            slot.x = 10 + index as u8;
        }
        slots[3].status = 0;
        let xs: Vec<u8> = project_enemy_slots(&slots).iter().map(|enemy| enemy.x).collect();
        assert_eq!(xs, vec![15, 14, 12, 11, 10]);
    }

    #[test]
    fn explosion_removed_this_tick_is_still_projected_until_drawn_flag_clears() {
        let mut slots = [EnemyExplosionSlot::default(); 4];
        slots[0].status = 0;
        slots[0].x = 10;
        slots[0].y = 20;
        slots[0].anim_frame = 1;
        let mut drawn = [false; 4];
        drawn[0] = true;
        let projected = project_explosion_slots(&slots, &drawn);
        assert_eq!(projected.len(), 1);
        assert_eq!((projected[0].x, projected[0].y), (10, 20));
        drawn[0] = false;
        assert!(project_explosion_slots(&slots, &drawn).is_empty());
    }

    #[test]
    fn elevator_ride_hides_samus_on_even_draw_frames_and_fade_phases_stay_visible() {
        // 旧 `SamusElevator 07:D423`：电梯移动/居中/滚动相位（status 2/3/4/8/9）
        // 仅奇数 FrameCount 帧调 `AnimDrawObject`（偶数帧不写 OAM），
        // status 5/7（FadeOut/FadeIn）例外每帧绘制。
        let mut sim = test_sim().expect("测试前置失败：起始房间内容未就绪");
        // 复刻 `boot_to_active_game`：f310/f350 按 start 进入游戏。
        for tick in 1..=801u32 {
            let held = if tick == 310 || tick == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        assert_eq!(sim.mode(), Mode::Game);
        // area3 room14(0x0E) map(1,3)：$8F 结局电梯，玩家置于电梯顶 (128,112)。
        assert!(sim.place_room(3, 14, 1, 3, 128, 112));
        for _ in 0..200 {
            let _ = sim.tick(&InputFrame {
                held: Buttons::none(),
                player2: Buttons::none(),
            });
            if sim.player().map(|player| player.action) == Some(PlayerAction::Standing) {
                break;
            }
        }
        let up = InputFrame {
            held: Buttons {
                up: true,
                ..Buttons::none()
            },
            player2: Buttons::none(),
        };
        let mut saw_hidden_even = false;
        let mut saw_visible_odd = false;
        let mut saw_visible_fade_even = false;
        for _ in 0..900 {
            let _ = sim.tick(&up);
            let Some(player) = sim.player() else {
                break;
            };
            if player.action != PlayerAction::Elevator {
                if sim.mode() != Mode::Game {
                    break;
                }
                continue;
            }
            let phase = sim.elevator_system().phase();
            let view = scene_view(&sim, true);
            let hidden = view.player.as_ref().map(|p| p.hidden).unwrap_or(false);
            let fade = matches!(
                phase,
                game_core::ElevatorPhase::FadeOut | game_core::ElevatorPhase::FadeIn
            );
            if fade {
                assert!(!hidden, "FadeOut/FadeIn 相位应每帧绘制 Samus（phase={phase:?}）");
                if sim.drawn_frame_count() & 1 == 0 {
                    saw_visible_fade_even = true;
                }
            } else if sim.drawn_frame_count() & 1 == 0 {
                assert!(hidden, "偶数 drawn_frame_count 帧应隐藏 Samus（phase={phase:?}）");
                saw_hidden_even = true;
            } else {
                assert!(!hidden, "奇数 drawn_frame_count 帧应显示 Samus（phase={phase:?}）");
                saw_visible_odd = true;
            }
            if saw_hidden_even && saw_visible_odd && saw_visible_fade_even {
                break;
            }
        }
        assert!(saw_hidden_even && saw_visible_odd, "应观察到电梯乘梯奇偶帧两种隐藏状态");
        assert!(saw_visible_fade_even, "应观察到 FadeOut/FadeIn 偶数帧仍绘制 Samus");
    }

    #[test]
    fn elevator_ride_fade_in_phase_stays_visible_on_even_frames() {
        // 普通电梯（area0 room11 map(22,11) → area1 Norfair，可走完
        // FadeOut → Transition → FadeIn → ArrivalMove → Stop，$8F 结局电梯在
        // Transition 后直接进结局，FadeIn 不可达）：FadeIn（status 7）同样
        // 绕过 `SamusElevator` 的偶数帧门控，偶数帧仍应绘制 Samus。
        let mut sim = test_sim().expect("测试前置失败：起始房间内容未就绪");
        for tick in 1..=800u32 {
            let held = if tick == 310 || tick == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        assert_eq!(sim.mode(), Mode::Game);
        assert!(sim.place_room(0, 11, 22, 11, 128, 109));
        // 等放置后的门滚/载房窗结束（drawn_frame_count 在载房窗内保持 255，
        // 结束后从 1 起算）；之后再空两拍把奇偶相位错开，让 FadeIn 落在
        // 偶数 drawn_frame_count 帧。
        for _ in 0..400 {
            let _ = sim.tick(&InputFrame {
                held: Buttons::none(),
                player2: Buttons::none(),
            });
            if sim.drawn_frame_count() != 255 && sim.player().map(|p| p.action) == Some(PlayerAction::Standing) {
                break;
            }
        }
        for _ in 0..2 {
            let _ = sim.tick(&InputFrame {
                held: Buttons::none(),
                player2: Buttons::none(),
            });
        }
        let down = InputFrame {
            held: Buttons {
                down: true,
                ..Buttons::none()
            },
            player2: Buttons::none(),
        };
        let mut saw_fade_in_even = false;
        let mut saw_arrival_move = false;
        let mut saw_stop = false;
        for _ in 0..1200 {
            let _ = sim.tick(&down);
            let Some(player) = sim.player() else {
                break;
            };
            if player.action != PlayerAction::Elevator || sim.mode() != Mode::Game {
                continue;
            }
            let phase = sim.elevator_system().phase();
            let view = scene_view(&sim, true);
            let hidden = view.player.as_ref().map(|p| p.hidden).unwrap_or(false);
            if phase == game_core::ElevatorPhase::FadeIn {
                assert!(!hidden, "FadeIn 相位应每帧绘制 Samus");
                if sim.drawn_frame_count() & 1 == 0 {
                    saw_fade_in_even = true;
                }
            }
            if phase == game_core::ElevatorPhase::ArrivalMove {
                saw_arrival_move = true;
            }
            if phase == game_core::ElevatorPhase::Stop {
                saw_stop = true;
            }
            if saw_fade_in_even && saw_arrival_move && saw_stop {
                break;
            }
        }
        assert!(saw_fade_in_even, "应观察到 FadeIn 偶数帧仍绘制 Samus");
        assert!(saw_arrival_move && saw_stop, "普通电梯乘梯应走完 ArrivalMove→Stop");
    }

    #[test]
    fn skree_projectile_die_delay_zero_is_still_projected_on_its_last_drawn_tick() {
        let mut slots = [SkreeProjectileSlot::default(); 4];
        slots[1].die_delay = 0;
        slots[1].x = 50;
        slots[1].y = 60;
        let mut drawn = [false; 4];
        drawn[1] = true;
        let projected = project_skree_projectile_slots(&slots, &drawn);
        assert_eq!(projected.len(), 1);
        assert_eq!((projected[0].x, projected[0].y), (50, 60));
        drawn[1] = false;
        assert!(project_skree_projectile_slots(&slots, &drawn).is_empty());
    }

    fn boot_to_active_game() -> Sim {
        let mut sim = test_sim().expect("测试前置失败：起始房间内容未就绪");
        for tick in 1..=801u32 {
            let held = if tick == 310 || tick == 350 {
                Buttons {
                    start: true,
                    ..Buttons::none()
                }
            } else {
                Buttons::none()
            };
            let _ = sim.tick(&InputFrame {
                held,
                player2: Buttons::none(),
            });
        }
        assert_eq!(sim.mode(), Mode::Game);
        for _ in 0..3000 {
            if screen_kind(&sim) == ScreenKind::Game {
                break;
            }
            let _ = sim.tick(&InputFrame {
                held: Buttons::none(),
                player2: Buttons::none(),
            });
        }
        assert_eq!(screen_kind(&sim), ScreenKind::Game, "开场锁结束后应进入 Game 画面");
        sim
    }

    #[test]
    fn wide_view_covers_three_by_two_cells_starting_at_displayed_room_cell() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let sim = boot_to_active_game();
        let room = sim.room_state();
        let base = room.layout_cell();
        let mut cache = HashMap::new();
        let wide = wide_view(&sim, 384, &mut cache);
        assert_eq!(wide.viewport_width, 384);
        assert_eq!(
            wide.camera,
            Some(game_render::CameraOffset {
                x: sim.scroll_x().into(),
                y: sim.scroll_y().into(),
            }),
            "默认 NES 路径的宽视口相机应等于当前 scroll（渲染走默认取景路径）"
        );
        assert_eq!(
            (wide.map_x, wide.map_y),
            (
                u8::try_from(base.x).expect("起始格 x 在 0..=255"),
                u8::try_from(base.y).expect("起始格 y 在 0..=255"),
            )
        );
        let base_page = wide
            .pages
            .iter()
            .find(|page| (page.map_x, page.map_y) == (wide.map_x, wide.map_y))
            .expect("宽视口 pages 应包含基准格");
        assert_eq!(
            base_page.grid,
            page_grid_with_tileset(
                &room.layout,
                installed_content_pack().as_deref().and_then(|pack| tileset_for_cell(
                    pack,
                    room.area,
                    room.layout_cell
                ))
            )
        );
        assert!(wide.pages.iter().all(|page| {
            page.map_x >= wide.map_x
                && page.map_x <= wide.map_x.saturating_add(2)
                && page.map_y >= wide.map_y
                && page.map_y <= wide.map_y.saturating_add(1)
        }));
        let first = wide.pages.clone();
        let again = wide_view(&sim, 384, &mut cache);
        assert_eq!(first, again.pages, "布局缓存复用后结果一致");
    }

    #[test]
    fn screen_view_wide_is_none_for_nes_viewport_and_non_game_screen() {
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut cache = HashMap::new();
        let Some(title_sim) = test_sim() else {
            return;
        };
        let (_, wide) = screen_view_wide(&title_sim, true, 384, &mut cache);
        assert!(wide.is_none(), "标题画面不构建宽视口世界取景");
        let sim = boot_to_active_game();
        let (_, wide) = screen_view_wide(&sim, true, 256, &mut cache);
        assert!(wide.is_none(), "NES 256 视口不构建宽视口世界取景");
        let (_, wide) = screen_view_wide(&sim, true, 384, &mut cache);
        assert!(wide.is_some(), "384 视口游戏画面应构建连续世界取景");
    }

    #[test]
    fn wide_view_anchors_to_displayed_page_cell_during_pending_room_transition() {
        // verifier-s2 P2 定位说明：本用例只覆盖 `wide_view` 的基准格 anchor（基准格取当前
        // 显示页对应世界格、base page 等于该布局），不覆盖 `project_wide_game` 的 NES 单屏窗口
        // 投影（该投影的回归由 game-render-nes 的
        // `project_wide_nes_window_matches_single_screen_when_display_page_differs` /
        // `..._vertical_scroll_pending` 覆盖）；瞬态帧扩展列沿用旧邻房格属已知 P2。
        // 回归（verifier-s2 P2 测试缺口）：滚动刚触发 pending_room 的瞬态帧里
        // display_page 与 active_page 奇偶不一致——宽视口基准格必须取当前显示页
        // 对应的房间格（other_layout_cell；未装载时退化为 layout_cell）。
        if !game_data::assets::ensure_ready() {
            return;
        }
        let mut sim = boot_to_active_game();
        let mut cache = HashMap::new();
        let right = InputFrame {
            held: Buttons {
                right: true,
                ..Buttons::none()
            },
            player2: Buttons::none(),
        };
        let left = InputFrame {
            held: Buttons {
                left: true,
                ..Buttons::none()
            },
            player2: Buttons::none(),
        };
        let mut saw_with_other = false;
        for input in [&right, &left] {
            for _ in 0..1200 {
                let _ = sim.tick(input);
                let room = sim.room_state();
                if (sim.world().scroll.display_page & 1) == (room.active_page & 1) {
                    continue;
                }
                let wide = wide_view(&sim, 384, &mut cache);
                let base = room.other_layout_cell().unwrap_or_else(|| room.layout_cell());
                assert_eq!(
                    (wide.map_x, wide.map_y),
                    (
                        u8::try_from(base.x).expect("基准格 x 在 0..=255"),
                        u8::try_from(base.y).expect("基准格 y 在 0..=255"),
                    ),
                    "瞬态帧基准格应取当前显示页对应的房间格"
                );
                let base_page = wide
                    .pages
                    .iter()
                    .find(|page| (page.map_x, page.map_y) == (wide.map_x, wide.map_y))
                    .expect("基准格必须在 pages 中");
                if let Some(other) = room.other_layout.as_ref() {
                    assert_eq!(
                        base_page.grid,
                        page_grid_with_tileset(
                            other,
                            installed_content_pack().as_deref().and_then(|pack| {
                                room.other_layout_cell
                                    .and_then(|cell| tileset_for_cell(pack, room.area, cell))
                            })
                        )
                    );
                    saw_with_other = true;
                } else {
                    assert_eq!(
                        base_page.grid,
                        page_grid_with_tileset(
                            &room.layout,
                            installed_content_pack().as_deref().and_then(|pack| tileset_for_cell(
                                pack,
                                room.area,
                                room.layout_cell
                            ))
                        )
                    );
                }
                if saw_with_other {
                    break;
                }
            }
            if saw_with_other {
                break;
            }
        }
        assert!(
            saw_with_other,
            "应观察到 display/active 页奇偶不一致且已装载另一页的瞬态帧"
        );
    }
}
