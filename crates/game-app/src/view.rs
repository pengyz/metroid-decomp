//! 仿真态 → 中立展示输入：应用层只采样语义状态，不接触具体后端类型。

use game_domain::RoomLayout;
use game_present::{
    DoorView, ElevatorView, EnemyView, PageGrid, PlayerView, Scene, SceneProjection, SceneView,
    Sprite,
};
use game_sim::sim::Sim;

/// 一页房间网格 → 中立 `PageGrid`。
pub fn page_grid(layout: &RoomLayout) -> PageGrid {
    PageGrid {
        columns: layout.columns,
        rows: layout.rows,
        cells: layout
            .cells
            .iter()
            .map(|cell| game_present::TileRef {
                tile: cell.tile.tile,
                palette: cell.tile.palette,
            })
            .collect(),
    }
}

/// 构造一帧中立场景输入。
pub fn scene_view(sim: &Sim, smooth: bool) -> SceneView {
    let room = sim.room_state();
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
            anim_base: door.anim_base,
        })
        .collect();
    let elevator = sim
        .elevator_system()
        .elevator
        .as_ref()
        .map(|elevator| ElevatorView {
            page: elevator.page,
            position_x: elevator.position_x,
            position_y: elevator.position_y,
            anim_frame: elevator.anim_frame,
        });
    let player = sim.player().map(|player| PlayerView {
        position_x: player.position.x,
        position_y: player.position.y,
        animation_reset_index: player.animation_reset_index(),
        animation_frame: player.animation_frame(),
    });
    let enemies: Vec<EnemyView> = sim
        .enemy_slots()
        .iter()
        .chain(sim.enemy_projectile_slots().iter())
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
        .collect();
    let hud_sprites = if sim.player().is_some() {
        game_sim::hud::project_hud(&sim.hud())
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
    SceneView {
        area: sim.world().area.raw(),
        palette_request: sim.elevator_system().palette_request,
        scroll_x: sim.scroll_x(),
        scroll_y: sim.scroll_y(),
        display_page: sim.world().scroll.display_page,
        horizontal: sim.scroll_direction().code() & 2 != 0,
        smooth,
        active_page: room.active_page,
        layout: page_grid(&room.layout),
        other_layout: room.other_layout.as_ref().map(page_grid),
        player,
        enemies,
        doors,
        elevator,
        frame_count: sim.tick_count(),
        hud_sprites,
    }
}

/// 调用注入的投影后端，产出场景与视口细偏移。
pub fn project_scene(
    sim: &Sim,
    projection: &mut dyn SceneProjection,
    smooth: bool,
) -> (Scene, i32, i32) {
    projection.project(&scene_view(sim, smooth))
}
