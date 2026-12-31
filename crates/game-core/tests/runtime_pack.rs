//! Task 5A P1-2：运行时内容包的安装/校验/清理与规则内核读取路径的进程内集成测试。
//!
//! 集成测试独占全局运行时内容包，用 `SERIAL` 串行化所有用例。

use std::sync::{Mutex, MutexGuard};

use game_core::content::runtime::clear_content_pack;
use game_core::content::{
    install_content_pack, installed_content_pack, is_content_pack_installed, load_room_layout, AreaDefinition,
    AreaMapGrid, CellSpecials, ContentPack, DoorTemplate, ElevatorRecord, EnemySpawn, PowerUpSpawn, RoomCellRef,
    RoomDefinition, RoomGraph, RoomInstance, RoomObject, RoomType, TileCell, CONTENT_SCHEMA_VERSION, DOOR_PIXEL_Y,
    DOOR_RIGHT_PIXEL_X,
};
use game_core::map::world_room_number_in;
use game_core::room::RoomState;
use game_core::world::{neighbor_room_in, start_viewport_for};
use game_core::{AreaId, DoorKind, DoorSide, ElevatorDestination, ItemKind, RoomKey, ScrollDirection};

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn minimal_pack() -> ContentPack {
    let area = AreaId::from_raw(0);
    let key = RoomKey::new(area, 11);
    let mut tiles = vec![TileCell::new(0, 0, false); 32 * 30];
    tiles[0] = TileCell::new(160, 0, true);
    let room = RoomDefinition {
        key,
        width_tiles: 32,
        height_tiles: 30,
        tiles,
        base_palette: 0,
        tileset: None,
        room_type: RoomType::Normal,
        music: None,
        effect: None,
        objects: vec![
            RoomObject::Door(DoorTemplate {
                side: DoorSide::Right,
                lock_kind: DoorKind::Blue,
                pixel_x: DOOR_RIGHT_PIXEL_X,
                pixel_y: DOOR_PIXEL_Y,
                raw_record_index: 0,
            }),
            RoomObject::Enemy(EnemySpawn {
                slot: 1,
                enemy_type: 5,
                special_attributes: 0,
                pixel_x: 48,
                pixel_y: 80,
            }),
        ],
        modern_objects: Vec::new(),
    };
    let mut grid = AreaMapGrid::empty(area, 32, 32);
    let cell = RoomCellRef::new(area, 22, 11);
    assert!(grid.set_cell(
        22,
        11,
        11,
        Some(RoomInstance {
            cell,
            room: key,
            specials: CellSpecials {
                power_ups: vec![PowerUpSpawn {
                    kind: ItemKind::MissileTank,
                    pixel_x: 40,
                    pixel_y: 56,
                }],
                elevators: vec![ElevatorRecord {
                    raw_type: 0x81,
                    upward: true,
                    destination: ElevatorDestination::Area(AreaId::from_raw(1)),
                    raw_record_index: 0,
                }],
                palette_change: true,
                ..CellSpecials::default()
            },
        })
    ));
    let mut pack = ContentPack {
        schema_version: CONTENT_SCHEMA_VERSION,
        areas: vec![AreaDefinition {
            area,
            name: "Brinstar".to_string(),
            start_cell: (22, 11),
            start_room: key,
            music_flag: 0,
            enemy_damage: 16,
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
    assert!(pack.validate().is_ok(), "{:?}", pack.validate());
    assert!(pack.verify_checksum());
    pack
}

#[test]
fn install_content_pack_serves_room_and_map_queries_then_clear_leaves_no_fallback() {
    let _guard = serial();
    clear_content_pack();
    assert!(!is_content_pack_installed());
    install_content_pack(minimal_pack()).expect("valid pack installs");
    assert!(is_content_pack_installed());
    assert_eq!(
        installed_content_pack().expect("installed").rooms[0].key,
        RoomKey::new(AreaId::from_raw(0), 11)
    );

    let layout = load_room_layout(0, 11).expect("room loaded from pack without ROM assets");
    assert_eq!((layout.columns, layout.rows), (32, 30));
    assert_eq!(layout.cells[0].tile.tile, 160);
    assert!(layout.cells[0].passable);
    assert!(load_room_layout(0, 10).is_none());
    assert_eq!(world_room_number_in(0, 22, 11), Some(11));
    assert_eq!(world_room_number_in(0, 23, 11), None);
    assert_eq!(neighbor_room_in(0, 21, 11, ScrollDirection::Right), Some(11));
    assert_eq!(neighbor_room_in(0, 22, 11, ScrollDirection::Right), None);
    let viewport = start_viewport_for(0);
    assert_eq!((viewport.map_x, viewport.map_y), (22, 11));

    let state = RoomState::load(0, 11, 22, 11, ScrollDirection::Left).expect("room state loaded");
    assert_eq!(state.doors.len(), 1);
    assert_eq!(state.doors[0].kind, DoorKind::Blue);
    assert_eq!(state.enemies.len(), 1);
    assert_eq!(state.enemies[0].enemy_type, 5);
    assert_eq!(state.special_items.len(), 1);
    assert_eq!((state.special_items[0].x, state.special_items[0].y), (40, 56));
    assert_eq!(state.elevator_types, vec![0x81]);
    assert_eq!(state.palette_change, Some(ScrollDirection::Left));

    clear_content_pack();
    assert!(!is_content_pack_installed());
    assert!(installed_content_pack().is_none());
    // 未安装内容包时没有旧 NES 资产 fallback：房间/地图查询一律 None。
    assert!(load_room_layout(0, 11).is_none());
    assert!(world_room_number_in(0, 22, 11).is_none());
    assert!(RoomState::load(0, 11, 22, 11, ScrollDirection::Left).is_none());
}

#[test]
fn invalid_content_pack_does_not_replace_installed_pack() {
    let _guard = serial();
    clear_content_pack();
    let valid = minimal_pack();
    install_content_pack(valid.clone()).expect("valid pack installs");

    // checksum 被篡改（未 reseal）。
    let mut tampered = valid.clone();
    tampered.checksum = "sha256:not-the-checksum".to_string();
    let err = install_content_pack(tampered).expect_err("bad checksum rejected");
    assert!(err.contains("checksum"), "{err}");
    assert_eq!(
        installed_content_pack().expect("previous pack kept").checksum,
        valid.checksum
    );

    // schema 版本错误（即便 checksum 已 reseal 也必须被 validate 拒绝）。
    let mut bad_schema = valid.clone();
    bad_schema.schema_version = CONTENT_SCHEMA_VERSION - 1;
    bad_schema.reseal();
    let err = install_content_pack(bad_schema).expect_err("bad schema rejected");
    assert!(err.contains("schema_version"), "{err}");
    assert_eq!(
        installed_content_pack().expect("previous pack kept").checksum,
        valid.checksum
    );

    // 引用缺失（房间格数不符）也必须拒绝且保留旧包。
    let mut broken = valid.clone();
    broken.rooms[0].tiles.pop();
    broken.reseal();
    let err = install_content_pack(broken).expect_err("broken pack rejected");
    assert!(err.contains("tiles"), "{err}");
    assert_eq!(
        installed_content_pack().expect("previous pack kept").checksum,
        valid.checksum
    );

    clear_content_pack();
}

#[test]
fn content_pack_json_roundtrip_keeps_checksum_and_version() {
    let _guard = serial();
    let pack = minimal_pack();
    let json = pack.to_json();
    let decoded = ContentPack::from_json(&json).expect("roundtrip");
    assert_eq!(decoded, pack);
    assert_eq!(decoded.schema_version, CONTENT_SCHEMA_VERSION);
    assert!(decoded.validate().is_ok());
    assert!(decoded.verify_checksum());
}
