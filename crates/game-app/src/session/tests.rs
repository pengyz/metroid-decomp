use super::*;
use crate::ui::SaveFeedbackKind;
use crate::view::screen_kind;
use game_core::player::Player;
use game_core::sound::{AudioEvent, ToneWrite};
use game_core::InGamePhase;
use game_core::{
    check_slot, AbilitySet, AreaId, DiagonalAim, Facing, ItemId, ItemKind, ModernAim, ModernInput, ModernPose,
    PlayerAction, Position, RoomKey, RunState, SaveError, SaveSnapshotV4, SaveStorage, SaveWorldData, ShotDirection,
};
use game_render::{
    AudioRenderer, Frame, Overlay, Renderer, Rgb, Scene, SceneProjection, ScreenKind, ScreenView, TileGrid,
    ViewportGeometry, WideView, FRAMEBUFFER_HEIGHT, NES_VIEWPORT, WIDESCREEN_VIEWPORT,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

struct StubAudio;

impl AudioRenderer for StubAudio {
    fn write_tone(&mut self, _write: ToneWrite) {}

    fn render_frame(&mut self, _out: &mut Vec<i16>) {}
}

struct RecordingAudio {
    events: Rc<RefCell<Vec<AudioEvent>>>,
    writes: Rc<RefCell<Vec<ToneWrite>>>,
    order: Rc<RefCell<Vec<&'static str>>>,
}

impl AudioRenderer for RecordingAudio {
    fn write_tone(&mut self, write: ToneWrite) {
        self.writes.borrow_mut().push(write);
        self.order.borrow_mut().push("write");
    }

    fn write_event(&mut self, event: &AudioEvent) {
        self.events.borrow_mut().push(*event);
        self.order.borrow_mut().push("event");
    }

    fn render_frame(&mut self, _out: &mut Vec<i16>) {}
}

struct StubProjection;

impl SceneProjection for StubProjection {
    fn project(&mut self, _view: &ScreenView) -> (Scene, i32, i32) {
        (
            Scene {
                background_layers: Vec::new(),
                overlays: Vec::new(),
                background: TileGrid::default(),
                sprites: Vec::new(),
                palette_background: Default::default(),
                palette_sprite: Default::default(),
                backdrop: Default::default(),
            },
            0,
            0,
        )
    }
}

fn stub_scene() -> (Scene, i32, i32) {
    (
        Scene {
            background_layers: Vec::new(),
            overlays: Vec::new(),
            background: TileGrid::default(),
            sprites: Vec::new(),
            palette_background: Default::default(),
            palette_sprite: Default::default(),
            backdrop: Default::default(),
        },
        0,
        0,
    )
}

struct RecordingProjection {
    seen: Rc<RefCell<Vec<Option<WideView>>>>,
}

impl SceneProjection for RecordingProjection {
    fn project(&mut self, _view: &ScreenView) -> (Scene, i32, i32) {
        self.seen.borrow_mut().push(None);
        stub_scene()
    }

    fn project_wide(&mut self, _view: &ScreenView, wide: &WideView) -> (Scene, i32, i32) {
        self.seen.borrow_mut().push(Some(wide.clone()));
        stub_scene()
    }
}

struct RecordingRenderer {
    seen: Rc<RefCell<Option<ViewportGeometry>>>,
}

impl Renderer for RecordingRenderer {
    fn render(&self, _scene: &Scene) -> Frame {
        Frame {
            width: 256,
            height: 240,
            rgb: vec![0u8; 256 * 240 * 3],
        }
    }

    fn select(&mut self, _kind: ScreenKind, _area: u8) {}

    fn render_scrolled_viewport(
        &self,
        _scene: &Scene,
        _offset_x: i32,
        _offset_y: i32,
        geometry: ViewportGeometry,
    ) -> Frame {
        *self.seen.borrow_mut() = Some(geometry);
        let height = u32::from(FRAMEBUFFER_HEIGHT);
        let width = u32::from(geometry.width);
        Frame {
            width,
            height,
            rgb: vec![0u8; (width * height * 3) as usize],
        }
    }
}

#[test]
fn session_forwards_modern_input_default_off() {
    let Some(mut session) = SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(StubProjection),
        Box::new(StubAudio),
    ) else {
        return;
    };
    assert_eq!(session.modern_input(), game_core::ModernInput::default());
    session.set_modern_input(game_core::ModernInput { diagonal_aim: true });
    assert!(session.modern_input().diagonal_aim);
    assert!(session.sim().modern_input().diagonal_aim);
}

#[test]
fn session_defaults_to_nes_viewport_and_passes_geometry_to_renderer() {
    let seen = Rc::new(RefCell::new(None));
    let renderer = RecordingRenderer { seen: seen.clone() };
    let Some(mut session) = SimSession::new(Box::new(renderer), Box::new(StubProjection), Box::new(StubAudio)) else {
        return;
    };
    assert_eq!(session.viewport(), NES_VIEWPORT);
    session.render();
    assert_eq!(*seen.borrow(), Some(NES_VIEWPORT));
    session.set_viewport(WIDESCREEN_VIEWPORT);
    let frame = session.render();
    assert_eq!(frame.len(), 384 * 240 * 3);
    assert_eq!(*seen.borrow(), Some(WIDESCREEN_VIEWPORT));
}

#[test]
fn session_wide_viewport_projects_wide_world_and_nes_viewport_uses_single_screen() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let Some(mut session) = SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(RecordingProjection { seen: seen.clone() }),
        Box::new(StubAudio),
    ) else {
        return;
    };
    for frame in 1..=801u64 {
        let p1 = if frame == 310 || frame == 350 {
            PadState::START
        } else {
            0
        };
        let _ = session.step_pad(p1, 0);
    }
    assert_eq!(session.sim().mode(), Mode::Game);
    for _ in 0..3000 {
        if screen_kind(session.sim()) == ScreenKind::Game {
            break;
        }
        let _ = session.step_pad(0, 0);
    }
    assert_eq!(
        screen_kind(session.sim()),
        ScreenKind::Game,
        "开场锁结束后应进入 Game 画面"
    );
    session.set_viewport(WIDESCREEN_VIEWPORT);
    let _ = session.render();
    {
        let guard = seen.borrow();
        assert_eq!(guard.len(), 1);
        let wide = guard[0].as_ref().expect("384 视口应调用 project_wide");
        assert_eq!(wide.viewport_width, 384);
        assert!(!wide.pages.is_empty());
    }
    session.set_viewport(NES_VIEWPORT);
    let _ = session.render();
    {
        let guard = seen.borrow();
        assert_eq!(guard.len(), 2);
        assert!(guard[1].is_none(), "256 视口应走单屏 project");
    }
}

struct MemoryStorage {
    slots: HashMap<u8, Vec<u8>>,
}

impl SaveStorage for MemoryStorage {
    fn load_slot(&mut self, slot: u8) -> Result<Option<Vec<u8>>, SaveError> {
        check_slot(slot)?;
        Ok(self.slots.get(&slot).cloned())
    }

    fn save_slot(&mut self, slot: u8, bytes: &[u8]) -> Result<(), SaveError> {
        check_slot(slot)?;
        self.slots.insert(slot, bytes.to_vec());
        Ok(())
    }

    fn list_slots(&mut self) -> Result<Vec<u8>, SaveError> {
        let mut slots: Vec<u8> = self.slots.keys().copied().collect();
        slots.sort_unstable();
        Ok(slots)
    }

    fn delete_slot(&mut self, slot: u8) -> Result<(), SaveError> {
        check_slot(slot)?;
        self.slots.remove(&slot);
        Ok(())
    }
}

#[test]
fn snapshot_round_trips_through_session_and_storage() {
    let Some(mut session) = SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(StubProjection),
        Box::new(StubAudio),
    ) else {
        return;
    };
    let start = game_core::world::start_viewport_for(0);
    let mut player = Player::new_ready().export_snapshot();
    player.position = Position { x: 140, y: 160 };
    player.action = PlayerAction::Running;
    player.facing = Facing::Left;
    player.energy = 420;
    player.energy_tank_count = 1;
    player.abilities = AbilitySet::MISSILES;
    player.missiles = 8;
    player.max_missiles = 10;
    let snapshot = SaveSnapshotV4 {
        content_schema_version: game_core::content::CONTENT_SCHEMA_VERSION,
        world: SaveWorldData {
            kraid_status: 129,

            ridley_status: 2,

            bridge_spawned: true,

            item_history: vec![ItemId {
                kind: ItemKind::MissileTank,
                map_x: 3,
                map_y: 4,
            }],

            missile_tanks: 2,

            minimap: minimap_for(
                AreaId::from_raw(0),
                &[
                    RoomKey::new(AreaId::from_raw(0), 9),
                    RoomKey::new(AreaId::from_raw(0), 10),
                ],
                start.map_x,
                start.map_y,
            ),

            legacy_explored: Vec::new(),
        },
        run: RunState {
            area: AreaId::from_raw(0),

            room: RoomKey::new(AreaId::from_raw(0), 9),

            map_x: start.map_x,

            map_y: start.map_y,

            paused: false,

            player,

            camera_x: 12,

            camera_y: 34,
        },
    };
    assert!(session.restore_snapshot(&snapshot));
    assert_eq!(session.snapshot().expect("恢复后应可快照"), snapshot);

    let mut storage = MemoryStorage { slots: HashMap::new() };
    session.save_to(&mut storage, 0).expect("保存成功");

    // 回到标题：快照不可用；读档后逐字段恢复。
    session.sim_mut().reset_power_on();
    assert!(session.snapshot().is_none());
    assert!(session.load_from(&mut storage, 0).expect("读档成功"));
    assert_eq!(session.snapshot().expect("读档后可快照"), snapshot);

    // 空槽位返回 false；损坏存档拒绝且不修改当前状态。
    assert!(!session.load_from(&mut storage, 2).expect("空槽位可读"));
    let mut bad = storage.slots.get(&0).cloned().expect("槽位 0 已写入");
    bad[0] ^= 255;
    storage.slots.insert(1, bad);
    let before = session.snapshot().expect("当前状态可快照");
    assert!(session.load_from(&mut storage, 1).is_err());
    assert_eq!(session.snapshot().expect("损坏存档不应修改状态"), before);
}

fn test_session() -> Option<SimSession> {
    SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(StubProjection),
        Box::new(StubAudio),
    )
}

/// 由旧 RoomKey 探索列表 + 当前视口格构造小地图（房号→同房号全部屏幕格）。
fn minimap_for(area: AreaId, rooms: &[RoomKey], map_x: u8, map_y: u8) -> game_core::Minimap {
    let mut minimap = game_core::Minimap::new();
    for room in rooms {
        if room.area != area {
            continue;
        }
        for y in 0..game_core::world::WORLD_MAP_ROWS {
            for x in 0..game_core::world::WORLD_MAP_COLUMNS {
                if game_core::world::world_room_number_in(area.raw(), x, y) == Some(room.index) {
                    minimap.mark(area, MapCell::new(u16::from(x), u16::from(y)));
                }
            }
        }
    }
    minimap.mark(area, MapCell::new(u16::from(map_x), u16::from(map_y)));
    minimap
}

fn snapshot_with_full_player(paused: bool, missile_tanks: u8) -> SaveSnapshotV4 {
    let start = game_core::world::start_viewport_for(0);
    let mut player = Player::new_ready().export_snapshot();
    player.position = Position { x: 140, y: 160 };
    player.action = PlayerAction::Running;
    player.facing = Facing::Left;
    player.energy = 420;
    player.energy_tank_count = 1;
    player.abilities = AbilitySet::MISSILES;
    player.missiles = 8;
    player.max_missiles = 10;
    player.missile_mode = true;
    player.invulnerable_frames = 33;
    player.story_invulnerable = true;
    player.knockback_dir = Some(Facing::Right);
    player.knockback_flicker = true;
    player.hit_pending = true;
    player.death_frame_counter = 5;
    player.explode_draw_counter = 6;
    player.suppress_invincibility_blink = true;
    player.low_health_beep = true;
    player.on_elevator = true;
    player.in_lava = true;
    player.door_data = 2;
    player.door_direction = -1;
    player.radius_y = 9;
    player.physics_active = true;
    player.load_consumed_frame = true;
    player.load_deferred_horz_px = -17;
    player.vertical_page_flip = true;
    player.velocity_x_int = 4;
    player.velocity_x_frac = 200;
    player.velocity_y_int = 250;
    player.velocity_y_frac = 9;
    player.accel_x = -3;
    player.accel_y = 4;
    player.subpixel_x = 11;
    player.subpixel_y = 22;
    player.jump_displacement = 33;
    player.max_speed_source = 2;
    player.anim_reset = 4;
    player.anim_index = 5;
    player.anim_delay = 6;
    player.anim_frame = 7;
    player.on_ground = false;
    player.walk_sound_delay = 8;
    player.death_complete = false;
    player.frame_count = 77;
    SaveSnapshotV4 {
        content_schema_version: game_core::content::CONTENT_SCHEMA_VERSION,
        world: SaveWorldData {
            kraid_status: 2,

            ridley_status: 1,

            bridge_spawned: true,

            item_history: vec![
                ItemId {
                    kind: ItemKind::MissileTank,
                    map_x: 3,
                    map_y: 4,
                },
                ItemId {
                    kind: ItemKind::MissileTank,
                    map_x: 5,
                    map_y: 6,
                },
                ItemId {
                    kind: ItemKind::Bombs,
                    map_x: 7,
                    map_y: 8,
                },
            ],

            missile_tanks,

            minimap: minimap_for(
                AreaId::from_raw(0),
                &[
                    RoomKey::new(AreaId::from_raw(0), 9),
                    RoomKey::new(AreaId::from_raw(0), 10),
                ],
                start.map_x,
                start.map_y,
            ),

            legacy_explored: Vec::new(),
        },
        run: RunState {
            area: AreaId::from_raw(0),

            room: RoomKey::new(AreaId::from_raw(0), 9),

            map_x: start.map_x,

            map_y: start.map_y,

            paused,

            player,

            camera_x: 12,

            camera_y: 34,
        },
    }
}

#[test]
fn restore_snapshot_preserves_full_player_fields_and_syncs_missile_tanks() {
    let Some(mut session) = test_session() else {
        return;
    };
    let snapshot = snapshot_with_full_player(false, 0);
    assert!(session.restore_snapshot(&snapshot));
    assert_eq!(session.snapshot().expect("恢复后可快照"), snapshot);

    // step() 从已拾取道具历史同步导弹罐计数（快照里的 0 是陈旧值）。
    let neutral = input_from_pads(0, 0);
    session.step(&neutral);
    assert_eq!(session.progress().missile_tanks, 2);
}

#[test]
fn session_map_projection_marks_explored_screen_cells_and_current_viewport() {
    let Some(mut session) = test_session() else {
        return;
    };
    let snapshot = snapshot_with_full_player(false, 0);
    assert!(session.restore_snapshot(&snapshot));

    let projection = session.map_projection().expect("进入游戏后有地图投影");
    let current = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
    assert_eq!(projection.area, snapshot.run.area);
    assert_eq!(projection.current, Some(current));
    assert!(projection.is_explored(current), "当前视口格应标记为已探索");

    let expected: Vec<_> = snapshot.world.minimap.cells(snapshot.run.area).collect();
    assert!(!expected.is_empty(), "快照小地图应含已探索屏幕格");
    assert_eq!(projection.explored, expected);
}

#[test]
fn session_modern_map_projection_marks_whole_room_group() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    snapshot.world.minimap = game_core::Minimap::new();
    snapshot.run.player.on_elevator = false;
    snapshot.run.player.door_data = 0;
    assert!(session.restore_snapshot(&snapshot));
    let neutral = input_from_pads(0, 0);
    session.step(&neutral);
    assert!(!session.activity().is_transitioning());

    let projection = session.modern_map_projection().expect("进入游戏后有现代地图投影");
    let current = projection.current.expect("当前视口格");
    assert_eq!(projection.area_name, "Brinstar");
    let room = projection.current_room().expect("当前房间组");
    assert!(room.current, "当前组应标记 current");
    assert!(room.contains(current), "当前组应包含当前视口格");
    assert!(room.explored, "进入房间后当前组应已探索");
    assert!(
        room.cells.len() > 1,
        "房间语义分组应覆盖多屏幕格（实际 {} 格）",
        room.cells.len()
    );
    for cell in &room.cells {
        assert!(
            session.progress().minimap.is_explored(projection.area, *cell),
            "当前房间组全部格应写入探索位图：{cell:?}"
        );
    }
}

#[test]
fn session_modern_map_does_not_write_while_door_transition_is_active() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    snapshot.world.minimap = game_core::Minimap::new();
    assert!(session.restore_snapshot(&snapshot));
    let before = session.progress().minimap.cells(snapshot.run.area).count();
    let neutral = input_from_pads(0, 0);
    session.step(&neutral);
    assert!(session.activity().is_transitioning());
    assert_eq!(
        session.progress().minimap.cells(snapshot.run.area).count(),
        before,
        "门过渡期间不应提前点亮目的房间"
    );
}

#[test]
fn session_migrates_v1_snapshot_explored_rooms_to_screen_cells() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    let rooms = vec![
        RoomKey::new(AreaId::from_raw(0), 9),
        RoomKey::new(AreaId::from_raw(0), 10),
    ];
    let expected = minimap_for(snapshot.run.area, &rooms, snapshot.run.map_x, snapshot.run.map_y);
    snapshot.world.minimap = game_core::Minimap::new();
    snapshot.world.legacy_explored = rooms;
    assert!(session.restore_snapshot(&snapshot));

    let projection = session.map_projection().expect("进入游戏后有地图投影");
    let expected_cells: Vec<_> = expected.cells(snapshot.run.area).collect();
    assert_eq!(projection.explored, expected_cells);
    for cell in expected_cells {
        assert!(projection.is_explored(cell), "v1 RoomKey 迁移应覆盖屏幕格：{cell:?}");
    }
}

#[test]
fn session_snapshot_keeps_minimap_cells_of_other_areas() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    snapshot.world.minimap.mark(AreaId::from_raw(1), MapCell::new(2, 3));
    assert!(session.restore_snapshot(&snapshot));
    let round = session.snapshot().expect("可快照");
    assert_eq!(round.world.minimap, snapshot.world.minimap);
    assert!(
        round.world.minimap.is_explored(AreaId::from_raw(1), MapCell::new(2, 3)),
        "全区小地图随存档往返，不只当前区"
    );
}

#[test]
fn session_minimap_marks_new_viewport_cell_after_step() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    let area = snapshot.run.area;
    let other = MapCell::new(1, 2);
    let mut minimap = game_core::Minimap::new();
    minimap.mark(area, other);
    snapshot.world.minimap = minimap;
    assert!(session.restore_snapshot(&snapshot));
    let neutral = input_from_pads(0, 0);
    session.step(&neutral);
    let projection = session.map_projection().expect("进入游戏后有地图投影");
    assert!(projection.is_explored(other), "快照里的既有已探索格保留");
    let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
    assert!(projection.is_explored(viewport), "step 后当前视口格记入小地图");
}

#[test]
fn session_uses_minimap_bitmap_as_authoritative() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    let area = snapshot.run.area;
    let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
    let other = MapCell::new(0, 0);
    let mut minimap = game_core::Minimap::new();
    minimap.mark(area, viewport);
    minimap.mark(area, other);
    snapshot.world.minimap = minimap;
    snapshot.world.legacy_explored = vec![RoomKey::new(area, 9), RoomKey::new(AreaId::from_raw(1), 9)];
    assert!(session.restore_snapshot(&snapshot));

    let projection = session.map_projection().expect("进入游戏后有地图投影");
    assert_eq!(
        projection.explored,
        vec![other, viewport],
        "小地图位图权威：当前区不从旧 RoomKey 列表扩张出全部屏幕格"
    );
    let round = session.snapshot().expect("恢复后可快照");
    assert!(
        round.world.minimap.cells(AreaId::from_raw(1)).count() > 0,
        "其他区的旧 RoomKey 仍应在恢复时迁移"
    );
}

#[test]
fn session_migrates_legacy_explored_rooms_of_other_areas() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    let rooms = vec![RoomKey::new(AreaId::from_raw(1), 0)];
    snapshot.world.minimap = game_core::Minimap::new();
    snapshot.world.legacy_explored = rooms;
    assert!(session.restore_snapshot(&snapshot));

    let round = session.snapshot().expect("恢复后可快照");
    let restored: Vec<_> = round.world.minimap.cells(AreaId::from_raw(1)).collect();
    let mut expected = Vec::new();
    for y in 0..game_core::world::WORLD_MAP_ROWS {
        for x in 0..game_core::world::WORLD_MAP_COLUMNS {
            if game_core::world::world_room_number_in(1, x, y) == Some(0) {
                expected.push(MapCell::new(u16::from(x), u16::from(y)));
            }
        }
    }
    assert!(!expected.is_empty());
    assert_eq!(restored, expected, "v1 旧档跨区 RoomKey 应展开迁移到各自区域");

    let projection = session.map_projection().expect("进入游戏后有地图投影");
    let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
    assert_eq!(
        projection.explored,
        vec![viewport],
        "当前区没有旧记录时只标记当前视口格"
    );
}

#[test]
fn session_restore_marks_current_viewport_cell_when_minimap_empty() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    snapshot.world.minimap = game_core::Minimap::new();
    snapshot.world.legacy_explored = Vec::new();
    assert!(session.restore_snapshot(&snapshot));

    let projection = session.map_projection().expect("进入游戏后有地图投影");
    let viewport = MapCell::new(u16::from(snapshot.run.map_x), u16::from(snapshot.run.map_y));
    assert_eq!(projection.explored, vec![viewport]);
}

#[test]
fn session_snapshot_round_trips_minimap_for_multiple_areas() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    snapshot.world.minimap.mark(AreaId::from_raw(0), MapCell::new(0, 0));
    snapshot.world.minimap.mark(AreaId::from_raw(2), MapCell::new(7, 8));
    assert!(session.restore_snapshot(&snapshot));
    let round_trip = session.snapshot().expect("恢复后可快照");
    assert_eq!(round_trip.world.minimap, snapshot.world.minimap);
    assert!(round_trip.world.legacy_explored.is_empty());
}

#[test]
fn session_step_marks_current_viewport_cell_idempotently() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    snapshot.world.minimap = game_core::Minimap::new();
    snapshot.world.legacy_explored = Vec::new();
    snapshot.run.player.on_elevator = false;
    snapshot.run.player.door_data = 0;
    assert!(session.restore_snapshot(&snapshot));
    let neutral = input_from_pads(0, 0);
    session.step(&neutral);
    let projection = session.map_projection().expect("进入游戏后有地图投影");
    let modern = session.modern_map_projection().expect("进入游戏后有现代地图投影");
    let expected = modern.current_room().expect("当前房间组").cells.clone();
    assert_eq!(projection.explored, expected, "step 应标记整个当前房间组且幂等");
}

#[test]
fn session_clears_explored_world_cache_when_leaving_game() {
    let Some(mut session) = test_session() else {
        return;
    };
    let snapshot = snapshot_with_full_player(false, 0);
    assert!(session.restore_snapshot(&snapshot));
    let before = session.map_projection().expect("进入游戏后有地图投影");
    assert!(before.explored.len() > 1, "快照应含多个已探索屏幕格");

    // 复位回标题/断电：离开游戏内必须清空按区域的探索缓存，
    // 否则新一局会把上一局的屏幕格带进地图投影与 v2 存档。
    session.sim_mut().reset_power_on();
    let neutral = input_from_pads(0, 0);
    session.step(&neutral);
    assert!(session.snapshot().is_none(), "离开游戏后不应可快照");
    let after = session.map_projection().expect("离开游戏后仍可投影初始世界");
    assert!(
        after.explored.is_empty(),
        "离开游戏后不应保留上一局的探索屏幕格，实际 {} 格",
        after.explored.len()
    );

    // 按真实标题流程 START→新游戏：起始房间只应标记当前视口格，
    // 不应把整个房号的 9 个屏幕格都迁移为已探索。
    for frame in 1..=801u32 {
        let p1 = if frame == 310 || frame == 350 {
            PadState::START
        } else {
            0
        };
        let _ = session.step_pad(p1, 0);
        if session.sim().mode() == Mode::Game {
            break;
        }
    }
    assert_eq!(session.sim().mode(), Mode::Game, "应按标题流程进入新游戏");
    let projection = session.map_projection().expect("新游戏有地图投影");
    let modern = session.modern_map_projection().expect("新游戏有现代地图投影");
    let expected = modern.current_room().expect("当前房间组").cells.clone();
    assert_eq!(
        projection.explored,
        expected,
        "新游戏应标记当前整个房间组，实际 {} 格",
        projection.explored.len()
    );
}

#[test]
fn paused_map_toggle_routes_start_and_only_toggles_while_paused() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert_eq!(session.activity(), Activity::Explore);
    session.toggle_map();
    assert!(!session.map_open());

    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 2)));
    assert_eq!(session.activity(), Activity::Paused);
    // 未启用地图叠加时，暂停中切换地图应被忽略。
    session.toggle_map();
    assert!(!session.map_open());
    assert_eq!(session.activity(), Activity::Paused);
    session.set_map_overlay_enabled(true);
    session.toggle_map();
    assert_eq!(session.activity(), Activity::Map);
    assert!(session.map_open());

    // Map 状态下 START 被路由屏蔽：不会退出暂停。
    session.step_pad(PadState::START, 0);
    assert!(session.sim().paused());
    session.toggle_map();
    assert_eq!(session.activity(), Activity::Paused);
    session.step_pad(PadState::START, 0);
    assert!(!session.sim().paused());
    assert!(!session.map_open());
}

#[test]
fn disabling_map_overlay_clears_open_pause_map_and_allows_resume() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    session.set_map_overlay_enabled(true);
    session.toggle_map();
    assert_eq!(session.activity(), Activity::Map);
    assert!(session.map_open());

    session.set_map_overlay_enabled(false);
    assert!(!session.map_open());
    assert_eq!(session.activity(), Activity::Paused);
    assert!(session.sim().paused());

    session.step_pad(PadState::START, 0);
    assert!(!session.sim().paused());
}

#[test]
fn scene_overlays_do_not_draw_the_map_on_the_title_screen() {
    let Some(mut session) = test_session() else {
        return;
    };
    session.set_map_overlay_enabled(true);
    assert_eq!(session.game_mode(), GameMode::Title);
    let overlays = session.scene_overlays();
    assert!(
        !overlays
            .iter()
            .any(|overlay| matches!(overlay, Overlay::Rect(rect) if rect.width == 16 && rect.height == 16)),
        "标题画面不应绘制现代地图"
    );
}

#[test]
fn session_game_mode_tracks_title_game_pause_and_map() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert_eq!(session.game_mode(), GameMode::Title);
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 2)));
    assert_eq!(session.game_mode(), GameMode::Pause);
    session.set_map_overlay_enabled(true);
    session.toggle_map();
    assert_eq!(session.game_mode(), GameMode::Map);
    assert!(session.activity().is_map());
    session.toggle_map();
    session.step_pad(PadState::START, 0);
    assert!(session.game_mode().in_game());
    assert_eq!(session.game_mode(), GameMode::InGame(InGamePhase::DoorTransition));
    assert!(session.activity().is_transitioning());
}

struct RecordingOverlayRenderer {
    seen: Rc<RefCell<Vec<Vec<Overlay>>>>,
}

impl Renderer for RecordingOverlayRenderer {
    fn render(&self, _scene: &Scene) -> Frame {
        Frame {
            width: 256,
            height: 240,
            rgb: vec![0u8; 256 * 240 * 3],
        }
    }

    fn select(&mut self, _kind: ScreenKind, _area: u8) {}

    fn render_scrolled_viewport(
        &self,
        scene: &Scene,
        _offset_x: i32,
        _offset_y: i32,
        geometry: ViewportGeometry,
    ) -> Frame {
        self.seen.borrow_mut().push(scene.overlays.clone());
        let height = u32::from(FRAMEBUFFER_HEIGHT);
        let width = u32::from(geometry.width);
        Frame {
            width,
            height,
            rgb: vec![0u8; (width * height * 3) as usize],
        }
    }
}

#[test]
fn session_scene_overlays_cover_wide_viewport_with_minimap_and_pause_map() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
    session.set_viewport(WIDESCREEN_VIEWPORT);
    assert!(!session.map_overlay_enabled());
    let hud = session.scene_overlays();
    assert!(hud.iter().all(|overlay| match overlay {
        Overlay::Rect(rect) => {
            rect.x >= 0
                && rect.y >= 0
                && rect.x + i32::from(rect.width) <= i32::from(WIDESCREEN_VIEWPORT.width)
                && rect.y + i32::from(rect.height) <= i32::from(WIDESCREEN_VIEWPORT.height)
        }
        Overlay::Text(text) => {
            text.x >= 0
                && text.y >= 0
                && text.x < i32::from(WIDESCREEN_VIEWPORT.width)
                && text.y < i32::from(WIDESCREEN_VIEWPORT.height)
        }
        Overlay::Sprite(sprite) => {
            sprite.x >= 0
                && sprite.y >= 0
                && sprite.x + 8 <= i32::from(WIDESCREEN_VIEWPORT.width)
                && sprite.y + 8 <= i32::from(WIDESCREEN_VIEWPORT.height)
        }
    }));
    assert!(hud
        .iter()
        .any(|overlay| matches!(overlay, Overlay::Text(text) if text.text == "ENERGY 420")));
    assert!(hud
        .iter()
        .any(|overlay| matches!(overlay, Overlay::Text(text) if text.text == "MISSILES 08")));
    assert!(
        hud.iter().any(
            |overlay| matches!(overlay, Overlay::Sprite(icon) if icon.asset == 1005 && (icon.x, icon.y) == (8, 208))
        ),
        "HUD 应包含能量项目精灵图标"
    );
    assert!(
        hud.iter().any(
            |overlay| matches!(overlay, Overlay::Sprite(icon) if icon.asset == 1004 && (icon.x, icon.y) == (8, 216))
        ),
        "HUD 应包含导弹项目精灵图标"
    );

    session.set_map_overlay_enabled(true);
    let overlays = session.scene_overlays();
    assert!(!overlays.is_empty());
    assert!(overlays.iter().all(|overlay| match overlay {
        Overlay::Rect(rect) => {
            rect.x >= 0
                && rect.y >= 0
                && rect.x + i32::from(rect.width) <= i32::from(WIDESCREEN_VIEWPORT.width)
                && rect.y + i32::from(rect.height) <= i32::from(WIDESCREEN_VIEWPORT.height)
        }
        Overlay::Text(text) => {
            text.x >= 0
                && text.y >= 0
                && text.x < i32::from(WIDESCREEN_VIEWPORT.width)
                && text.y < i32::from(WIDESCREEN_VIEWPORT.height)
        }
        Overlay::Sprite(sprite) => {
            sprite.x >= 0
                && sprite.y >= 0
                && sprite.x + 8 <= i32::from(WIDESCREEN_VIEWPORT.width)
                && sprite.y + 8 <= i32::from(WIDESCREEN_VIEWPORT.height)
        }
    }));
    assert!(
        overlays
            .iter()
            .any(|overlay| matches!(overlay, Overlay::Rect(rect) if rect.x >= 332 && rect.y >= 4 && rect.width == 16)),
        "minimap 应锚定宽视口右上角"
    );

    // 暂停大地图：全视口底板 + 居中网格。
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    session.set_viewport(WIDESCREEN_VIEWPORT);
    session.set_map_overlay_enabled(true);
    session.toggle_map();
    assert!(session.activity().is_map());
    let overlays = session.scene_overlays();
    assert_eq!(
        overlays.first(),
        Some(&Overlay::Rect(game_render::ColorRect {
            x: 0,
            y: 0,
            width: 384,
            height: 224,
            color: Rgb { r: 10, g: 12, b: 20 },
        }))
    );
}

#[test]
fn session_render_injects_scene_overlays_and_feedback_expires_after_default_frames() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let Some(mut session) = SimSession::new(
        Box::new(RecordingOverlayRenderer { seen: seen.clone() }),
        Box::new(StubProjection),
        Box::new(StubAudio),
    ) else {
        return;
    };
    session.set_viewport(WIDESCREEN_VIEWPORT);
    session.set_map_overlay_enabled(true);
    session.notify_saved();
    assert_eq!(
        session.save_feedback().map(|feedback| feedback.kind),
        Some(SaveFeedbackKind::Saved)
    );
    assert!(session
        .scene_overlays()
        .iter()
        .any(|overlay| { matches!(overlay, Overlay::Rect(rect) if rect.color == Rgb { r: 64, g: 224, b: 96 }) }));

    let _ = session.render_with(&mut RecordingOverlayRenderer { seen: seen.clone() });
    {
        let guard = seen.borrow();
        assert_eq!(guard.len(), 1);
        assert!(guard[0]
            .iter()
            .any(|overlay| { matches!(overlay, Overlay::Rect(rect) if rect.color == Rgb { r: 64, g: 224, b: 96 }) }));
    }
    for _ in 1..SaveFeedback::DEFAULT_FRAMES {
        let _ = session.render();
    }
    assert!(session.save_feedback().is_none(), "30 帧后反馈应自动清除");

    session.notify_failed();
    assert!(session
        .scene_overlays()
        .iter()
        .any(|overlay| { matches!(overlay, Overlay::Rect(rect) if rect.color == Rgb { r: 255, g: 80, b: 80 }) }));
}

#[test]
fn set_volume_clamps_out_of_range_to_max() {
    let Some(mut session) = test_session() else {
        return;
    };
    session.set_volume(0);
    assert_eq!(session.volume(), 0);
    session.set_volume(2);
    assert_eq!(session.volume(), 2);
    session.set_volume(game_app_volume_max());
    assert_eq!(session.volume(), game_app_volume_max());
    session.set_volume(5);
    assert_eq!(session.volume(), game_app_volume_max(), "越界音量钳制到最高档");
    session.set_volume(u8::MAX);
    assert_eq!(session.volume(), game_app_volume_max(), "u8::MAX 钳制到最高档");
}

const fn game_app_volume_max() -> u8 {
    crate::ui::VOLUME_MAX
}

#[test]
fn save_reports_not_in_game_with_distinct_message() {
    let Some(session) = test_session() else {
        return;
    };
    let mut storage = MemoryStorage { slots: HashMap::new() };
    let err = session.save_to(&mut storage, 0).unwrap_err();
    assert!(err.to_string().contains("尚未进入游戏内"), "{err}");
}

#[test]
fn save_reports_transition_state_with_distinct_message() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
    session.sim_mut().set_door_entry_status(1);
    let mut storage = MemoryStorage { slots: HashMap::new() };
    assert!(session.snapshot().is_none(), "门过渡态不可快照");
    let err = session.save_to(&mut storage, 0).unwrap_err();
    assert!(err.to_string().contains("过渡"), "{err}");
}

#[test]
fn session_restore_resets_modern_player_state() {
    let Some(mut session) = test_session() else {
        return;
    };
    let snapshot = snapshot_with_full_player(false, 0);
    session.set_modern_input(ModernInput { diagonal_aim: true });
    assert!(session.restore_snapshot(&snapshot));
    {
        let player = session.sim_mut().player_mut().expect("恢复后玩家存在");
        player.modern_pose = ModernPose::Crouching;
        player.modern_aim = ModernAim::DiagonalUp;
        player.diagonal_aim_state = DiagonalAim::Up;
        player.modern_crouch_timer = 5;
    }
    assert!(session.restore_snapshot(&snapshot));
    let player = session.sim().player().expect("恢复后玩家存在");
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.diagonal_aim_state, DiagonalAim::None);
    assert_eq!(player.modern_crouch_timer, 0);
    assert!(player.modern_input().diagonal_aim, "恢复时立即注入输入");
}

#[test]
fn session_phase1_script_drives_modern_crouch_and_air_aim() {
    let Some(mut session) = SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(StubProjection),
        Box::new(StubAudio),
    ) else {
        return;
    };
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/scenarios/phase1-modern-actions.script"
    );
    let script = crate::script::Script::parse(&std::fs::read_to_string(path).expect("读取 Phase 1 输入脚本"))
        .expect("解析 Phase 1 输入脚本");
    let mut crouch_fire_center = None;
    let mut running_diagonal_up_fire = false;
    let mut air_down_fire = false;
    let mut air_diagonal_down_fire = false;
    for frame in 1..=970u64 {
        session.set_modern_input(script.modern_input_at(frame));
        let (p1, p2) = script.pads_at(frame);
        let _ = session.step_pad(p1.bits, p2.bits);
        let Some(player) = session.sim().player() else {
            continue;
        };
        let fires: Vec<_> = session
            .sim()
            .projectiles()
            .iter()
            .filter(|projectile| projectile.is_active())
            .map(|projectile| projectile.direction)
            .collect();
        if player.modern_pose == ModernPose::Crouching && fires.contains(&ShotDirection::Forwards) {
            crouch_fire_center = Some(player.position.y);
        }
        if player.action == PlayerAction::Running
            && player.modern_aim == ModernAim::DiagonalUp
            && fires.contains(&ShotDirection::DiagonalUp)
        {
            running_diagonal_up_fire = true;
        }
        if player.action == PlayerAction::Jumping
            && player.modern_aim == ModernAim::Down
            && fires.contains(&ShotDirection::Downwards)
        {
            air_down_fire = true;
        }
        if player.action == PlayerAction::Jumping
            && player.modern_aim == ModernAim::DiagonalDown
            && fires.contains(&ShotDirection::DiagonalDown)
        {
            air_diagonal_down_fire = true;
        }
    }
    // 蹲姿中心 = 站立中心 177 + 4；开火方向映射为 Forwards。
    assert_eq!(crouch_fire_center, Some(181));
    assert!(running_diagonal_up_fire, "行走斜上瞄准与斜上开火");
    assert!(air_down_fire, "空中正下瞄准与向下开火");
    assert!(air_diagonal_down_fire, "空中斜下瞄准与斜下开火");
    let player = session.sim().player().expect("脚本结束时玩家存在");
    assert_eq!(player.modern_pose, ModernPose::Standing);
    assert_eq!(player.modern_aim, ModernAim::Forward);
    assert_eq!(player.action, PlayerAction::Standing);
    assert_eq!(player.modern_crouch_timer, 0);
    assert_ne!(player.action, PlayerAction::Rolling);
}

#[test]
fn session_forwards_audio_events_to_renderer() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let writes = Rc::new(RefCell::new(Vec::new()));
    let order = Rc::new(RefCell::new(Vec::new()));
    let mut session = SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(StubProjection),
        Box::new(RecordingAudio {
            events: events.clone(),
            writes: writes.clone(),
            order: order.clone(),
        }),
    )
    .expect("测试内容包应可加载");
    session.sim_mut().submit_sound(game_core::sound::SoundRequest::SfxInit {
        channel: game_core::sound::SfxChannel::Lead1,
        id: game_core::sound::SfxId::Door,
    });
    let _ = session.step(&InputFrame::default());
    let forwarded_events = events.borrow();
    assert_eq!(
        forwarded_events.as_slice(),
        &[AudioEvent::SfxInit {
            channel: game_core::sound::SfxChannel::Lead1,
            id: game_core::sound::SfxId::Door,
        }]
    );
    assert_eq!(session.last_audio_events(), forwarded_events.as_slice());
    let forwarded_writes = writes.borrow();
    assert_eq!(forwarded_writes.as_slice(), session.last_sound_writes.as_slice());
    assert!(!forwarded_writes.is_empty(), "SfxInit 应产生 APU 写入");
    let order = order.borrow();
    let first_write = order.iter().position(|call| *call == "write").expect("应有写入转发");
    assert!(order[..first_write].iter().all(|call| *call == "event"));
    assert_eq!(
        order[..first_write].iter().filter(|call| **call == "event").count(),
        forwarded_events.len()
    );
    drop(order);
    drop(forwarded_writes);
    drop(forwarded_events);
    session.lag_frame();
    assert!(session.last_sound_writes().is_empty(), "lag 帧应清空写流");
    assert!(session.last_audio_events().is_empty(), "lag 帧应清空语义事件");
}

#[test]
fn session_shows_area_banner_on_area_change_and_expires_after_180_frames() {
    let Some(mut session) = SimSession::new(
        Box::new(RecordingRenderer {
            seen: Rc::new(RefCell::new(None)),
        }),
        Box::new(StubProjection),
        Box::new(StubAudio),
    ) else {
        return;
    };
    for tick in 1..=801u32 {
        let held = if tick == 310 || tick == 350 {
            Buttons {
                start: true,
                ..Buttons::none()
            }
        } else {
            Buttons::none()
        };
        let _ = session.step(&InputFrame {
            held,
            player2: Buttons::none(),
        });
    }
    assert_eq!(session.sim().mode(), Mode::Game);
    assert!(area_banner_text(&session).is_none());
    assert!(session.sim_mut().place_room(1, 8, 11, 1, 128, 112));
    let _ = session.step(&InputFrame::default());
    assert_eq!(area_banner_text(&session).as_deref(), Some("Norfair"));
    for _ in 0..179 {
        let _ = session.step(&InputFrame::default());
    }
    assert_eq!(area_banner_text(&session).as_deref(), Some("Norfair"));
    let _ = session.step(&InputFrame::default());
    assert!(area_banner_text(&session).is_none());
}

#[test]
fn session_shows_area_banner_after_restoring_snapshot_into_another_area() {
    let Some(mut session) = test_session() else {
        return;
    };
    let mut snapshot = snapshot_with_full_player(false, 0);
    let area = game_core::content::installed_area_definition(1).expect("area 1 definition");
    snapshot.run.area = AreaId::from_raw(1);
    snapshot.run.room = area.start_room;
    snapshot.run.map_x = area.start_cell.0;
    snapshot.run.map_y = area.start_cell.1;
    assert!(session.restore_snapshot(&snapshot));
    let _ = session.step(&InputFrame::default());
    assert_eq!(area_banner_text(&session), Some(area.name.trim().to_owned()));
}

#[test]
fn session_hud_text_reflects_player_and_hides_when_paused() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
    let texts = |session: &SimSession| -> Vec<String> {
        session
            .scene_overlays()
            .into_iter()
            .filter_map(|overlay| match overlay {
                Overlay::Text(text) => Some(text.text),
                Overlay::Rect(_) | Overlay::Sprite(_) => None,
            })
            .collect()
    };
    let playing = texts(&session);
    assert!(playing.iter().any(|text| text == "ENERGY 420"));
    assert!(playing.iter().any(|text| text == "MISSILES 08"));

    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    let paused = texts(&session);
    assert!(
        !paused.iter().any(|text| text.starts_with("ENERGY ")),
        "暂停时 HUD 文本应隐藏"
    );
    assert!(
        !paused.iter().any(|text| text.starts_with("MISSILES ")),
        "暂停时 HUD 文本应隐藏"
    );
}

#[test]
fn session_pause_overlay_shows_paused_and_hides_for_pause_map() {
    let Some(mut session) = test_session() else {
        return;
    };
    let texts = |overlays: &[Overlay]| -> Vec<String> {
        overlays
            .iter()
            .filter_map(|overlay| match overlay {
                Overlay::Text(text) => Some(text.text.clone()),
                Overlay::Rect(_) | Overlay::Sprite(_) => None,
            })
            .collect()
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
    assert!(!texts(&session.scene_overlays()).iter().any(|text| text == "PAUSED"));

    // 启用地图叠加后再暂停，验证 minimap 位于暂停暗底之前。
    session.set_map_overlay_enabled(true);
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    let paused_overlays = session.scene_overlays();
    let paused = texts(&paused_overlays);
    assert!(paused.iter().any(|text| text == "PAUSED"));
    assert!(paused.iter().any(|text| text == "ENTER RESUME"));
    assert!(paused.iter().any(|text| text == "F5 SAVE"));
    assert!(paused.iter().any(|text| text == "F9 LOAD"));
    let minimap_index = paused_overlays
        .iter()
        .position(
            |overlay| matches!(overlay, Overlay::Rect(rect) if rect.width == 16 && rect.height == 16 && rect.x >= 204),
        )
        .expect("minimap");
    let backdrop_index = paused_overlays
        .iter()
        .position(|overlay| {
            matches!(
                overlay,
                Overlay::Rect(rect) if (rect.x, rect.y, rect.width, rect.height) == (0, 0, 256, 224)
            )
        })
        .expect("pause backdrop");
    let title_index = paused_overlays
        .iter()
        .position(|overlay| matches!(overlay, Overlay::Text(text) if text.text == "PAUSED"))
        .expect("paused title");
    assert!(minimap_index < backdrop_index, "minimap 应在暂停暗底之前");
    assert!(title_index > backdrop_index);

    // 存档反馈（Rect + Text）全部绘制在暂停叠加层之上。
    session.notify_saved();
    let with_feedback = session.scene_overlays();
    let last_pause_text_index = with_feedback
        .iter()
        .rposition(|overlay| matches!(overlay, Overlay::Text(text) if text.text == "PAUSED" || text.text == "F9 LOAD"))
        .expect("pause text");
    for (x, y) in [(4, 4), (6, 6)] {
        let rect_index = with_feedback
            .iter()
            .rposition(|overlay| matches!(overlay, Overlay::Rect(rect) if rect.x == x && rect.y == y))
            .expect("save feedback rect");
        assert!(rect_index > last_pause_text_index, "反馈 Rect ({x},{y}) 应在暂停层之上");
    }
    let feedback_index = with_feedback
        .iter()
        .position(|overlay| matches!(overlay, Overlay::Text(text) if text.text == "SAVED"))
        .expect("save feedback");
    assert!(feedback_index > last_pause_text_index);

    // 重绑定后的键名标签会出现在提示里。
    session.set_pause_key_hints(crate::ui::PauseKeyHints {
        resume: "Space".to_owned(),
        save: "F6".to_owned(),
        load: "F7".to_owned(),
    });
    let rebound = texts(&session.scene_overlays());
    assert!(rebound.iter().any(|text| text == "SPACE RESUME"));
    assert!(rebound.iter().any(|text| text == "F6 SAVE"));
    assert!(rebound.iter().any(|text| text == "F7 LOAD"));

    // 暂停地图（需启用地图叠加）接管，不显示 PAUSED。
    session.set_map_overlay_enabled(true);
    session.toggle_map();
    let mapped = texts(&session.scene_overlays());
    assert!(mapped.iter().any(|text| text.starts_with("BRINSTAR")));
    assert!(mapped.iter().any(|text| text.contains("ET ")));
    assert!(!mapped.iter().any(|text| text == "PAUSED"));

    // 关闭地图后回到 Paused；按开始键恢复游戏，暂停叠加层消失。
    session.toggle_map();
    assert!(texts(&session.scene_overlays()).iter().any(|text| text == "PAUSED"));
    session.step_pad(PadState::START, 0);
    assert!(!session.sim().paused());
    assert!(!texts(&session.scene_overlays()).iter().any(|text| text == "PAUSED"));
}

#[test]
fn session_pause_menu_navigates_and_reports_save_or_load_actions() {
    let Some(mut session) = test_session() else {
        return;
    };
    let texts = |overlays: &[Overlay]| -> Vec<String> {
        overlays
            .iter()
            .filter_map(|overlay| match overlay {
                Overlay::Text(text) => Some(text.text.clone()),
                Overlay::Rect(_) | Overlay::Sprite(_) => None,
            })
            .collect()
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    session.step_pad(0, 0);
    let paused = texts(&session.scene_overlays());
    assert!(paused.iter().any(|text| text == "> SAVE"));
    assert!(paused.iter().any(|text| text == "  LOAD"));
    assert!(session.take_pause_menu_action().is_none());

    session.step_pad(PadState::DOWN, 0);
    let paused = texts(&session.scene_overlays());
    assert!(paused.iter().any(|text| text == "  SAVE"));
    assert!(paused.iter().any(|text| text == "> LOAD"));
    session.step_pad(PadState::A, 0);
    assert_eq!(session.take_pause_menu_action(), Some(crate::ui::PauseMenuItem::Load));
    assert!(session.take_pause_menu_action().is_none());

    session.step_pad(0, 0);
    session.step_pad(PadState::UP, 0);
    assert!(texts(&session.scene_overlays()).iter().any(|text| text == "> SAVE"));
    session.step_pad(PadState::A, 0);
    assert_eq!(session.take_pause_menu_action(), Some(crate::ui::PauseMenuItem::Save));

    session.step_pad(PadState::START, 0);
    assert!(!session.sim().paused());
    assert!(!texts(&session.scene_overlays()).iter().any(|text| text == "> SAVE"));
}

#[test]
fn session_pause_menu_ignores_held_a_on_entry_and_clears_action_on_same_frame_start() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(false, 0)));
    assert!(!session.sim().paused());

    // Explore 帧按住 A 并按下 START：下一帧进入暂停时仍按住的 A 不能被当作确认。
    session.step_pad(PadState::A | PadState::START, 0);
    assert!(session.sim().paused());
    assert!(session.take_pause_menu_action().is_none());
    session.step_pad(PadState::A, 0);
    assert!(session.sim().paused());
    assert!(session.take_pause_menu_action().is_none());

    // 松开后再新按 A 才确认 SAVE。
    session.step_pad(0, 0);
    assert!(session.take_pause_menu_action().is_none());
    session.step_pad(PadState::A, 0);
    assert_eq!(session.take_pause_menu_action(), Some(crate::ui::PauseMenuItem::Save));

    // 暂停中 START 与 A 同帧：恢复游戏时丢弃本帧待取动作。
    session.step_pad(0, 0);
    session.step_pad(PadState::START | PadState::A, 0);
    assert!(!session.sim().paused());
    assert!(session.take_pause_menu_action().is_none());
}

fn area_banner_text(session: &SimSession) -> Option<String> {
    session.scene_overlays().into_iter().find_map(|overlay| match overlay {
        Overlay::Text(text) if text.y == 48 => Some(text.text),
        Overlay::Text(_) | Overlay::Rect(_) | Overlay::Sprite(_) => None,
    })
}

#[test]
fn session_settings_menu_toggles_map_overlay_and_hud_text_and_returns_to_pause_menu() {
    let Some(mut session) = test_session() else {
        return;
    };
    let texts = |overlays: &[Overlay]| -> Vec<String> {
        overlays
            .iter()
            .filter_map(|overlay| match overlay {
                Overlay::Text(text) => Some(text.text.clone()),
                Overlay::Rect(_) | Overlay::Sprite(_) => None,
            })
            .collect()
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    session.step_pad(0, 0);

    session.step_pad(PadState::UP, 0);
    assert!(texts(&session.scene_overlays()).iter().any(|text| text == "> SETTINGS"));
    session.step_pad(PadState::A, 0);
    let settings = texts(&session.scene_overlays());
    assert!(settings.iter().any(|text| text == "SETTINGS"));
    assert!(settings.iter().any(|text| text == "> MAP OVERLAY: OFF"));
    assert!(settings.iter().any(|text| text == "  HUD TEXT: ON"));
    assert!(settings.iter().any(|text| text == "  SAVE SLOT: 0"));
    assert!(settings.iter().any(|text| text == "  VOLUME: 100%"));
    assert!(settings.iter().any(|text| text == "  WIDESCREEN: OFF"));

    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert!(session.map_overlay_enabled());
    assert!(session.take_settings_changed());
    session.step_pad(PadState::DOWN, 0);
    assert!(!session.take_settings_changed());
    let settings = texts(&session.scene_overlays());
    assert!(settings.iter().any(|text| text == "  MAP OVERLAY: ON"));
    assert!(settings.iter().any(|text| text == "> HUD TEXT: ON"));
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert!(!session.hud_text_enabled());
    assert!(session.take_settings_changed());
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> HUD TEXT: OFF"));

    session.step_pad(0, 0);
    session.step_pad(PadState::DOWN, 0);
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> SAVE SLOT: 0"));
    assert!(!session.take_settings_changed(), "仅导航不应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.save_slot(), 1);
    assert!(session.take_settings_changed(), "切换存档槽应置位设置修改标志");
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> SAVE SLOT: 1"));
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.save_slot(), 2);
    assert!(session.take_settings_changed(), "2 次切换应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.save_slot(), 0, "SAVE SLOT 应从 2 回绕到 0");
    assert!(session.take_settings_changed(), "回绕切换应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::DOWN, 0);
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> VOLUME: 100%"));
    assert!(!session.take_settings_changed(), "仅导航不应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.volume(), 0, "VOLUME 应从 4 回绕到 0");
    assert!(session.take_settings_changed(), "切换音量应置位设置修改标志");
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> VOLUME: 0%"));
    session.step_pad(0, 0);
    session.step_pad(PadState::DOWN, 0);
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> SCALE: 2x"));
    assert!(!session.take_settings_changed(), "仅导航不应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.scale(), 3, "SCALE 应从 2 切到 3");
    assert!(session.take_settings_changed(), "切换缩放应置位设置修改标志");
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> SCALE: 3x"));
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.scale(), 4, "SCALE 应从 3 切到 4");
    assert!(session.take_settings_changed(), "切换缩放应置位设置修改标志");
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> SCALE: 4x"));
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert_eq!(session.scale(), 1, "SCALE 应从 4 回绕到 1");
    assert!(session.take_settings_changed(), "回绕切换应置位设置修改标志");
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> SCALE: 1x"));
    session.step_pad(0, 0);
    session.step_pad(PadState::DOWN, 0);
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> WIDESCREEN: OFF"));
    assert!(!session.widescreen());
    assert!(!session.take_settings_changed(), "仅导航不应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert!(session.widescreen(), "WIDESCREEN 应从 OFF 切到 ON");
    assert_eq!(session.viewport(), WIDESCREEN_VIEWPORT);
    assert!(session.take_settings_changed(), "切换宽屏应置位设置修改标志");
    assert!(texts(&session.scene_overlays())
        .iter()
        .any(|text| text == "> WIDESCREEN: ON"));
    session.step_pad(0, 0);
    session.step_pad(PadState::DOWN, 0);
    assert!(texts(&session.scene_overlays()).iter().any(|text| text == "> BACK"));
    assert!(!session.take_settings_changed(), "仅导航不应置位设置修改标志");
    session.step_pad(0, 0);
    session.step_pad(PadState::A, 0);
    assert!(!session.take_settings_changed(), "BACK 返回不应置位设置修改标志");
    let paused = texts(&session.scene_overlays());
    assert!(paused.iter().any(|text| text == "PAUSED"));
    assert!(paused.iter().any(|text| text == "> SETTINGS"));
    assert!(!paused.iter().any(|text| text == "SETTINGS"));

    session.step_pad(PadState::START, 0);
    assert!(!session.sim().paused());
    assert!(!texts(&session.scene_overlays())
        .iter()
        .any(|text| text.contains("ENERGY")));
}

#[test]
fn session_widescreen_defaults_off_and_tracks_viewport() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(!session.widescreen(), "默认应关闭宽屏");
    assert_eq!(session.viewport(), NES_VIEWPORT);
    session.set_widescreen(true);
    assert!(session.widescreen());
    assert_eq!(session.viewport(), WIDESCREEN_VIEWPORT);
    session.set_widescreen(false);
    assert!(!session.widescreen());
    assert_eq!(session.viewport(), NES_VIEWPORT);
    session.set_viewport(WIDESCREEN_VIEWPORT);
    assert!(session.widescreen(), "set_viewport 宽屏应与 widescreen 同步");
}

#[test]
fn session_scale_defaults_to_two_and_clamps_injected_values() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert_eq!(session.scale(), 2, "默认窗口缩放应为 2x");
    session.set_scale(0);
    assert_eq!(session.scale(), 1, "低于下限应钳制到 1");
    session.set_scale(5);
    assert_eq!(session.scale(), 4, "高于上限应钳制到 4");
    session.set_scale(u8::MAX);
    assert_eq!(session.scale(), 4, "极大值应钳制到 4");
    session.set_scale(3);
    assert_eq!(session.scale(), 3, "范围内值应原样保留");
}

#[test]
fn session_settings_toggle_is_ignored_when_start_is_pressed_same_frame() {
    let Some(mut session) = test_session() else {
        return;
    };
    assert!(session.restore_snapshot(&snapshot_with_full_player(true, 0)));
    session.step_pad(0, 0);
    session.step_pad(PadState::UP, 0);
    session.step_pad(PadState::A, 0);
    session.step_pad(0, 0);
    session.step_pad(PadState::START | PadState::A, 0);
    assert!(!session.sim().paused());
    assert!(!session.map_overlay_enabled());
    assert!(
        !session.take_settings_changed(),
        "START 同帧的 A 不应切换设置或置位修改标志"
    );
}

fn boot_session_to_ready_game() -> Option<SimSession> {
    let mut session = test_session()?;
    for frame in 1..=802u32 {
        let p1 = if frame == 310 || frame == 350 {
            PadState::START
        } else {
            0
        };
        let _ = session.step_pad(p1, 0);
    }
    assert_eq!(session.sim().mode(), Mode::Game);
    assert!(session.sim().player().is_some());
    Some(session)
}

#[test]
fn session_step_pad_buffers_jump_press_until_landing() {
    let Some(mut baseline) = boot_session_to_ready_game() else {
        return;
    };
    let events = baseline.step_pad(PadState::A, 0);
    assert!(
        events.contains(&game_core::GameEvent::PlayerJumped),
        "基准地面按 A 应起跳"
    );
    let mut landing = 0u32;
    for frame in 2..=200u32 {
        let _ = baseline.step_pad(0, 0);
        let player = baseline.sim().player().expect("玩家已就绪");
        if matches!(player.action, PlayerAction::Standing | PlayerAction::Running) && player.vertical_accel_zero() {
            landing = frame;
            break;
        }
    }
    assert!(landing > 5, "基准跳跃应可落地");

    let Some(mut session) = boot_session_to_ready_game() else {
        return;
    };
    let press_frame = landing - 3;
    let events = session.step_pad(PadState::A, 0);
    assert!(events.contains(&game_core::GameEvent::PlayerJumped));
    for frame in 2..=landing + 2 {
        let pad = if frame == press_frame { PadState::A } else { 0 };
        let events = session.step_pad(pad, 0);
        if frame < landing + 1 {
            assert!(
                !events.contains(&game_core::GameEvent::PlayerJumped),
                "第 {frame} 帧落地前不应因缓冲再次起跳"
            );
        }
        if frame == landing + 1 {
            assert!(
                events.contains(&game_core::GameEvent::PlayerJumped),
                "生产会话路径的缓冲按下应在落地后下一 tick 起跳"
            );
            assert_eq!(session.sim().player().expect("玩家").action, PlayerAction::Jumping);
        }
    }
}
