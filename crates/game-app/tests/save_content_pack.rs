//! Task 5D 复核：已安装内容包时 `SimSession::load_from` 的完整链路（decode→validate→restore）。

use game_app::{AreaId, RunState, SaveError, SaveSnapshotV4, SaveStorage, SaveWorldData, SimSession};
use game_core::content::{
    install_content_pack, AreaDefinition, AreaMapGrid, CellSpecials, ContentPack, RoomCellRef, RoomDefinition,
    RoomGraph, RoomInstance, RoomType, TileCell, CONTENT_SCHEMA_VERSION,
};
use game_core::player::Player;
use game_core::{Minimap, RoomKey};
use game_render::{AudioRenderer, Frame, Renderer, Scene, SceneProjection, ScreenView};
use std::collections::HashMap;

struct StubAudio;

impl AudioRenderer for StubAudio {
    fn write_tone(&mut self, _write: game_core::sound::ToneWrite) {}

    fn render_frame(&mut self, _out: &mut Vec<i16>) {}
}

struct StubProjection;

impl SceneProjection for StubProjection {
    fn project(&mut self, _view: &ScreenView) -> (Scene, i32, i32) {
        (
            Scene {
                background: Default::default(),
                background_layers: Vec::new(),
                sprites: Vec::new(),
                overlays: Vec::new(),
                palette_background: Default::default(),
                palette_sprite: Default::default(),
                backdrop: Default::default(),
            },
            0,
            0,
        )
    }
}

struct StubRenderer;

impl Renderer for StubRenderer {
    fn render(&self, _scene: &Scene) -> Frame {
        Frame {
            width: 256,
            height: 240,
            rgb: Vec::new(),
        }
    }
}

#[derive(Default)]
struct MemoryStorage {
    slots: HashMap<u8, Vec<u8>>,
}

impl SaveStorage for MemoryStorage {
    fn load_slot(&mut self, slot: u8) -> Result<Option<Vec<u8>>, SaveError> {
        Ok(self.slots.get(&slot).cloned())
    }

    fn save_slot(&mut self, slot: u8, bytes: &[u8]) -> Result<(), SaveError> {
        self.slots.insert(slot, bytes.to_vec());
        Ok(())
    }

    fn list_slots(&mut self) -> Result<Vec<u8>, SaveError> {
        let mut slots: Vec<u8> = self.slots.keys().copied().collect();
        slots.sort_unstable();
        Ok(slots)
    }

    fn delete_slot(&mut self, slot: u8) -> Result<(), SaveError> {
        self.slots.remove(&slot);
        Ok(())
    }
}

fn start_pack() -> ContentPack {
    let area = AreaId::from_raw(0);
    let key = RoomKey::new(area, 9);
    let room = RoomDefinition {
        key,
        width_tiles: 32,
        height_tiles: 30,
        tiles: vec![TileCell::new(0, 0, true); 32 * 30],
        base_palette: 0,
        tileset: None,
        room_type: RoomType::Start,
        music: None,
        effect: None,
        objects: Vec::new(),
        modern_objects: Vec::new(),
    };
    let mut grid = AreaMapGrid::empty(area, 32, 32);
    assert!(grid.set_cell(
        3,
        14,
        9,
        Some(RoomInstance {
            cell: RoomCellRef::new(area, 3, 14),
            room: key,
            specials: CellSpecials::default(),
        }),
    ));
    let mut pack = ContentPack {
        schema_version: CONTENT_SCHEMA_VERSION,
        areas: vec![AreaDefinition {
            area,
            name: "Brinstar".to_string(),
            start_cell: (3, 14),
            start_room: key,
            music_flag: 0,
            enemy_damage: 0,
            item_rooms: [255; 7],
            samus_y: 112,
        }],
        grids: vec![grid],
        rooms: vec![room],
        graph: RoomGraph {
            door_edges: Vec::new(),
            elevator_edges: Vec::new(),
            open_edges: Vec::new(),
        },
        assets: Vec::new(),
        frames: Vec::new(),
        checksum: String::new(),
    };
    pack.reseal();
    pack
}

fn start_snapshot() -> SaveSnapshotV4 {
    let area = AreaId::from_raw(0);
    SaveSnapshotV4::from_parts(
        SaveWorldData {
            kraid_status: 0,
            ridley_status: 0,
            bridge_spawned: false,
            item_history: Vec::new(),
            missile_tanks: 0,
            minimap: Minimap::new(),
            legacy_explored: Vec::new(),
        },
        RunState {
            area,
            room: RoomKey::new(area, 9),
            map_x: 3,
            map_y: 14,
            paused: false,
            player: Player::new_ready().export_snapshot(),
            camera_x: 0,
            camera_y: 0,
        },
    )
}

#[test]
fn load_from_validates_and_restores_with_installed_pack() {
    install_content_pack(start_pack()).expect("合成内容包应可安装");
    let mut session = SimSession::new(Box::new(StubRenderer), Box::new(StubProjection), Box::new(StubAudio))
        .expect("安装内容包后应能创建会话");

    let mut storage = MemoryStorage::default();
    let bytes = start_snapshot().encode();

    // 1) 正常 v4 存档：decode → validate → restore 成功。
    storage.save_slot(0, &bytes).expect("写槽");
    assert_eq!(session.load_from(&mut storage, 0), Ok(true));

    // 2) 未知房间：load_from 必须显式传播 UnknownRoom。
    let mut unknown = start_snapshot();
    unknown.run.room = RoomKey::new(AreaId::from_raw(0), 200);
    storage.save_slot(1, &unknown.encode()).expect("写槽");
    assert_eq!(
        session.load_from(&mut storage, 1),
        Err(SaveError::UnknownRoom { area: 0, room: 200 })
    );

    // 3) 地图格不再对应房间：load_from 必须显式传播 RoomCellMismatch。
    let mut mismatch = start_snapshot();
    mismatch.run.map_x = 4;
    storage.save_slot(2, &mismatch.encode()).expect("写槽");
    assert_eq!(
        session.load_from(&mut storage, 2),
        Err(SaveError::RoomCellMismatch {
            area: 0,
            room: 9,
            map_x: 4,
            map_y: 14,
        })
    );

    game_core::content::runtime::clear_content_pack();
}
