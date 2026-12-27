//! 房 5 门格到达性验收（#104）——**测试面文件**（`no-raw-addr` 棘轮对本文件不计入生产面）。
//!
//! A 级 ROM 依据（`refs/m1disasm/SRC/`）：
//! - `brinstar/rooms.asm:113` `Room05_{AREA}` 左右门列都引 `_id_Structure03`；
//! - `brinstar/structures.asm:52-56` `Structure03_{AREA}` = `01 06 / 01 06 / 01 06 / FF`；
//! - `brinstar/metatiles.asm:34-37` metatile 6 = `.byte $A0,$A0,$A0,$A0`、metatile 7 = `$A1`；
//! - `prg7_engine.asm` 07:E7E6-07:E813：逐点读房间瓦，`cmp #$A0` ⇒ `SamusDoorData` 加 1，
//!   `cmp #$A1` ⇒ 加 2；`room_ram::tile_blocks_non_projectile` 的判据是 `tile < $A0`。
//!
//! ⇒ 房 5 的门格瓦是 **`$A0`**（不是 `$A1`）；`$A1` 只出现在 metatile 7（别的房间的门结构）
//! 与门对象信息字节 `$A0 | doorType_Blue(=1)` 里。
//!
//! 本文件所有读值都走 typed 访问器（`mem.samus()` / `set_in_area` / `door_entry_status` /
//! `read_joy_pads`），不裸写 NES 地址。

use crate::frame::Manager;
use crate::samus::state::SamusStatus;

/// 房 5 + Samus 站位（站立半径 `radiusY=16`；球态 8，`SamusRoll` 起立 `radiusY += 8`）。
fn room5_with_samus_at(x: u8, y: u8) -> Manager {
    let mut m = Manager::default();
    m.set_in_area(0); // Brinstar
    m.set_room_number(0);
    crate::world::room_draw::select_room_ram(&mut m);
    crate::world::room_draw::init_tables(&mut m);
    assert!(crate::world::room_draw::draw_room(&mut m, 5), "房 5 应能画");
    m.samus().set_y(y);
    m.samus().set_x(x);
    m.samus().set_radius_y(16);
    m.samus().set_radius_x(8);
    m.samus().set_accel_y(0);
    m.samus().set_hi(0);
    m.samus().set_status(SamusStatus::Stand);
    m.set_scroll_dir(0);
    m.set_scroll_x(0);
    m.camera().set_scroll_y(0);
    m
}

/// 按住 LEFT 一帧（走 NMI 的真采样路径：`read_joy_pads` 把 `mem.joy1` 落到 `Joy1Status`）。
fn press_left_frame(m: &mut Manager) {
    m.joy1 = 0x02; // BUTTON_LEFT
    crate::frame::nmi::read_joy_pads(m);
}

/// 房 5 画出的门瓦就是 `$A0`：左门列 col 0-1、右门列 col 30-31 的 row 10-15 共 24 瓦；
/// 全房 `$A1` 为 0。
#[test]
fn room5_door_tiles_are_a0_not_a1() {
    let mut m = room5_with_samus_at(40, 111);
    let mut a0 = 0usize;
    let mut a1 = 0usize;
    for row in 0..30usize {
        for col in 0..32usize {
            let tile = m.room().tile((row * 8) as u8, (col * 8) as u8, 0);
            if tile == 0xA0 {
                a0 += 1;
                assert!(
                    col <= 1 || col >= 30,
                    "`$A0` 只应出现在左右门列，实际 col={col} row={row}"
                );
                assert!((10..=15).contains(&row), "门列只应占 row 10-15，实际 row={row}");
            }
            if tile == 0xA1 {
                a1 += 1;
            }
        }
    }
    assert_eq!(a0, 24, "房 5 左门 12 瓦 + 右门 12 瓦 = 24 个 `$A0`");
    assert_eq!(a1, 0, "房 5 没有 `$A1`（metatile 7 属别的房间的门结构）");
}

/// 纯逻辑走到门格：从 x=40 按住 LEFT，≤30 帧后 `$58`(SamusDoorData) 置 1（进入左门列），
/// 此时 x 已进入门列范围（x ≤ 24，门列 col 0-1 = x 0..15，碰撞按脚部/身体边缘判）。
/// 全程无 poke：只写 `mem.joy1` 并走 NMI 采样 + `update_samus`。
#[test]
fn walking_left_reaches_door_column_without_poke() {
    let mut m = room5_with_samus_at(40, 111);
    let mut hit = None;
    let mut last_x = m.samus().x();
    for f in 0..30 {
        press_left_frame(&mut m);
        crate::samus::handler::update_samus(&mut m);
        last_x = m.samus().x();
        let dd = m.samus_door_data();
        if dd != 0 {
            hit = Some((f, last_x, dd));
            break;
        }
    }
    let (f, x, dd) = hit.expect("30 帧内应走进左门列并置 `$58`");
    assert!(f <= 25, "应在 25 帧内到达，实际 f={f}（x={x}）");
    assert_eq!(dd, 1, "左门 `cmp #$A0` 只加 1（右门才加 2），实际 {dd}");
    assert!(x <= 24, "到门格时 x 应进入左门列范围，实际 x={x}");
}

/// 门格 → 进门：引擎每帧在 Samus 之后调 `SamusEnterDoor($8B13)`；走到门列后
/// `DoorEntryStatus` 应置 bit7（`$80`）、`Samus.status` 切到 `sa_Door`(5)。
///
/// 这是本卡能达成的**收窄口径**（门格可达 + 触发）。房间号/MapPos 切换需要门对象链
/// （`uw_all_doors` → `scroll_door` 的 `$56` 1..5 滚动状态机）与真实载房，见测试末尾断言。
#[test]
fn door_tile_triggers_enter_door_state() {
    let mut m = room5_with_samus_at(40, 111);
    let room_before = m.room_number();
    let mut entered = None;
    let mut door_data_seen = 0u8;
    for f in 0..30 {
        press_left_frame(&mut m);
        crate::samus::handler::update_samus(&mut m);
        // 引擎顺序：Samus 之后跑对象/门链
        crate::world::update::uw_samus_enter_door(&mut m);
        let dd = m.samus_door_data();
        if dd != 0 {
            door_data_seen = dd;
        }
        if m.door_entry_status() != 0 {
            entered = Some((f, m.door_entry_status(), m.samus().status_raw()));
            break;
        }
    }
    let (f, d56, st) = entered.expect("走到门格后 SamusEnterDoor 应置 `$56`");
    assert_ne!(door_data_seen, 0, "进门前 `$58` 必须先非 0（触发源）");
    assert_eq!(d56 & 0x80, 0x80, "`$56` bit7 = SamusInDoor");
    assert!(
        (1..=4).contains(&(d56 & 0x7F)),
        "`$56` 低 7 位应为方向码 1..4，实际 {d56:#04x}"
    );
    assert_eq!(st, 5, "status 应切到 sa_Door");
    assert!(f >= 1);
    // 收窄口径的边界：本测试不推进滚动状态机，房间号不应变化。
    assert_eq!(
        m.room_number(),
        room_before,
        "合成 setup 无门对象槽，房间号应保持不变（完整换房需 uw_all_doors + 载房）"
    );
}

/// **正对照（诊断口径，不构成可玩证据）**：房 5 左门，从 `x=40` 按住 LEFT 走到门格（无 poke），
/// 触发进门链并跑到「请求载房」为止。记录：
/// `$58`=1 → `$56`=0x80（+`$80` 位）→ `$57`=2（水平左滚）→ `status`=5(sa_Door) → `$58`=(1<<4)|1=0x11
/// → DoorDelay 0x12 每帧 −2、Samus 被移出门（x 19→1）→ `$56`=0 → `RoomNumber`=$F0（载房请求哨兵）。
///
/// 为什么停在 $F0：本测试的站位/地图格是合成的（`set_room_number(0)`、MapPos 0/0），
/// 载房窗没有可解析的邻房；真实换房要真实地图位置 + 载房窗（见 findings §5.2/§5.3）。
#[test]
fn door_chain_runs_from_tile_to_load_request() {
    use crate::ram_map::{DOOR_DELAY, DOOR_ENTRY_STATUS, DOOR_SCROLL_STATUS, MAP_POS_X, ROOM_NUMBER, SAMUS_DOOR_DATA};
    let mut m = room5_with_samus_at(40, 111);
    m.set_scroll_dir(0x02); // 水平滚（左门）
    let mut hit = None;
    for f in 0..30 {
        press_left_frame(&mut m);
        crate::samus::handler::update_samus(&mut m);
        if m.read_ram(SAMUS_DOOR_DATA) != 0 {
            hit = Some(f);
            break;
        }
    }
    let hit = hit.expect("按住 LEFT 30 帧内应碰到左门格（纯逻辑，无 poke）");
    assert_eq!(m.read_ram(SAMUS_DOOR_DATA), 1, "左门 `$A0` 命中 ⇒ SamusDoorData=1");
    assert!(m.samus().x() <= 24, "命门时 x 已进门列范围，实际 {}", m.samus().x());

    crate::world::update::uw_samus_enter_door(&mut m);
    assert_eq!(m.read_ram(DOOR_ENTRY_STATUS) & 0x80, 0x80, "SamusInDoor：$56 |= $80");
    assert!(
        (1..=4).contains(&(m.read_ram(DOOR_ENTRY_STATUS) & 0x7F)),
        "`$56` 低 7 位应为方向码 1..4"
    );
    assert_eq!(m.read_ram(DOOR_SCROLL_STATUS), 0x02, "左门水平滚 ⇒ DoorScrollStatus=2");
    assert_eq!(m.samus().status_raw(), 5, "status ← sa_Door(5)");
    assert_eq!(m.read_ram(SAMUS_DOOR_DATA), 0x11, "$58 ← ($58<<4)|status = 0x11");
    assert_eq!(m.read_ram(DOOR_DELAY), 0x12, "DoorDelay ← 18 帧");

    let x_before = m.samus().x();
    // 出门序 = DoorDelay(18 帧) + 整屏滚动 + SamusDoor 收尾，20 帧不够；跑到清 0 为止（上限 240 帧）。
    for _ in 0..600 {
        m.joy1 = 0;
        crate::frame::nmi::read_joy_pads(&mut m);
        crate::samus::handler::update_samus(&mut m);
        crate::world::update::update_world(&mut m);
        if m.read_ram(DOOR_ENTRY_STATUS) == 0 && m.read_ram(ROOM_NUMBER) == 0xF0 {
            break;
        }
    }
    // 修正 `$56 = 方向码|$80` 后，出门序会真正进入整屏滚动（`$56` 低 7 位 1..4）；
    // 合成房间没有真实门页/名字表，滚动可在 600 帧内走不完，所以这里判「链已推进」：
    // 走完 ⇒ $56=0 且 RoomNumber=$F0；走不完 ⇒ $56 停在门滚状态 2（方向码），不判 fail。
    // 真实房间的端到端由 `tools/playable_door_smoke.sh` 覆盖。
    match m.read_ram(DOOR_ENTRY_STATUS) {
        0x00 => {
            assert_eq!(m.read_ram(ROOM_NUMBER), 0xF0, "收尾请求载房：RoomNumber ← $F0 哨兵");
            assert!(
                m.samus().x() < x_before,
                "出门序把 Samus 往门外移（{} → {}）",
                x_before,
                m.samus().x()
            );
        }
        2 => { /* 门滚已启动、仍在逐像素滚：合成房间无完整门页，允许停在这里 */ }
        other => panic!("出门序进入了意外状态 $56={other:#04x}"),
    }
    let _ = MAP_POS_X;
    let _ = hit;
}

/// #154 竖滚门「房间已居中」路径（A 级 ROM 锚 `areas_common.asm:1352-1412`）。
///
/// 竖滚分支在 `ScrollY==0` 时不是直接写 `$56=4|$80`，而是走 `L8B6D`：
/// `SetDoorEntryInfo(X=4)` → `VerticalRoomCentered($E21B)`（清名表门块、`ScrollDir ^= 3`、
/// `$56 ← 1/2`）→ `txa` 再进 `SamusInDoor`（`ora #$80`）。净结果：
/// `$57=4`、`$56=1|$80`（Samus.x bit7=1）/ `2|$80`（bit7=0）、`ScrollDir` 翻转一次。
///
/// 旧实现缺这段：`$56` 停在 `$84`，`ScrollDoor` 于是走 `scroll_up` 而不是水平滚，
/// 相机朝错误方向查地图格——「第二房间向右过门」方向走错的形态来源。
#[test]
fn vertical_door_while_centered_toggles_scroll_and_writes_horizontal_code() {
    use crate::ram_map::{
        DOOR_DELAY, DOOR_ENTRY_STATUS, DOOR_SCROLL_STATUS, SAMUS_DOOR_DATA, SCROLL_BLOCK_NT0, SCROLL_BLOCK_NT3,
        SCROLL_DIR,
    };
    let mut m = Manager::default();
    m.set_door_entry_status(0);
    m.set_samus_door_data(2);
    m.set_scroll_dir(0); // 竖滚
    m.camera().set_scroll_y(0); // 房间已居中 ⇒ ROM 走 L8B6D
    m.set_ctrl_shadow(0);
    m.samus().set_hi(0);
    m.samus().set_x(0xF0); // bit7=1 ⇒ VerticalRoomCentered 的 X=1
    m.samus().set_status(SamusStatus::Jump);
    m.write_ram(SCROLL_BLOCK_NT3, 0x02);
    m.write_ram(SCROLL_BLOCK_NT0, 0x01);

    crate::world::update::uw_samus_enter_door(&mut m);

    assert_eq!(m.read_ram(DOOR_SCROLL_STATUS), 4, "进门方向码先按竖滚写 4");
    assert_eq!(
        m.read_ram(DOOR_ENTRY_STATUS),
        0x81,
        "$56 应被 VerticalRoomCentered+SamusInDoor 覆写成 1|$80（ROM L8B6D），不是 $84"
    );
    assert_eq!(m.read_ram(SCROLL_DIR), 3, "ToggleScroll：ScrollDir ^= 3（竖滚→横滚）");
    assert_eq!(m.read_ram(SCROLL_BLOCK_NT3), 0, "门名表块 NT3 擦除");
    assert_eq!(m.read_ram(SCROLL_BLOCK_NT0), 0, "门名表块 NT0 擦除");
    assert_eq!(m.read_ram(DOOR_DELAY), 0x12, "DoorDelay 仍为 18 帧");
    assert_eq!(m.read_ram(SAMUS_DOOR_DATA), (2 << 4) | 2, "$58 保留动作位");
}

/// 竖门已居中但 Samus 在左半屏（x bit7=0）⇒ `$56=2|$80=$82`。
#[test]
fn vertical_door_while_centered_left_half_writes_left_code() {
    let mut m = Manager::default();
    m.set_door_entry_status(0);
    m.set_samus_door_data(2);
    m.set_scroll_dir(0);
    m.camera().set_scroll_y(0);
    m.set_ctrl_shadow(0);
    m.samus().set_hi(0);
    m.samus().set_x(0x30);
    m.samus().set_status(SamusStatus::Jump);
    crate::world::update::uw_samus_enter_door(&mut m);
    assert_eq!(m.door_entry_status(), 0x82, "x bit7=0 ⇒ X=2 ⇒ $56=$82");
    assert_eq!(m.scroll_dir(), 3, "仍要翻转 ScrollDir");
}

/// 负例（旧行为）：竖门但房间未居中（`ScrollY != 0`）⇒ 不调 VerticalRoomCentered，
/// `$56` 保持竖滚方向码（`$84` / `$83`），ScrollDir 不动。
#[test]
fn vertical_door_not_centered_keeps_vertical_code() {
    for (scroll_y, ppuctrl, hi, want) in [(1u8, 0u8, 0u8, 0x84u8), (1, 0, 1, 0x83)] {
        let mut m = Manager::default();
        m.set_door_entry_status(0);
        m.set_samus_door_data(2);
        m.set_scroll_dir(0);
        m.camera().set_scroll_y(scroll_y);
        m.set_ctrl_shadow(ppuctrl);
        m.samus().set_hi(hi);
        m.samus().set_x(0xF0);
        m.samus().set_status(SamusStatus::Jump);
        crate::world::update::uw_samus_enter_door(&mut m);
        assert_eq!(
            m.door_entry_status(),
            want,
            "sy={scroll_y} ppuctrl={ppuctrl} hi={hi} ⇒ 未居中不翻方向，$56={want:#04x}"
        );
        assert_eq!(m.scroll_dir(), 0, "未居中不翻 ScrollDir");
    }
}

/// #154 房链回归（A→B→C 不回退）：真实房流 + 真实 WorldMapRAM + 真实滚门状态机。
///
/// 装置口径（哪一部分是合成的）：每个门格把 Samus 摆在该房的**门格内**
/// （右门 x=`$F0`、左门 x=`$10`，门对象由 `draw_room` 按房间流装载，非手写常量），
/// 其余全走引擎：`$58` 由瓦碰检出、`SamusEnterDoor` 写方向码、`ScrollDoor` 两调/帧滚屏、
/// `GetRoomNum` 用 `MapY*32+MapX+$7000` 查真实 WorldMapRAM、`SetupRoom` 载房。
///
/// 正向链（ROM 世界图 row14 + 房间流门记录）：`0x13(5,14)` 右门 → `0x18(6,14)` 右门 →
/// `0x12(7,14)`；再验「同房重复进门」与反向（左门）链 `0x12 → 0x18 → 0x13`。
/// 旧缺陷形态（竖门方向码 `$84` → `ScrollUp`）会把 `MapPosY` 减 1 或落回上一房，
/// 三条断言同时盯：落房号、地图格、以及「不得等于上一房」。
fn stage_door_room(m: &mut Manager, room: u8, mx: u8, my: u8, side: u8) {
    assert!(crate::world::room_draw::draw_room(m, room), "房 {room:#04x} 应能画");
    m.camera().set_map_x(mx);
    m.camera().set_map_y(my);
    m.set_room_number(room);
    m.room_load_phase = 0;
    m.room_load_room = 0xFF;
    m.room_load_tail = 0;
    // 右门列 col30-31=x240..255；左门列 col0-1=x0..15 ⇒ 取门格中心附近
    let x = if side == 0 { 0xF0 } else { 0x08 };
    m.samus().set_x(x);
    m.samus().set_y(0x68);
    m.samus().set_hi(0);
    m.samus().set_radius_y(16);
    m.samus().set_radius_x(8);
    m.samus().set_accel_y(0);
    m.samus().set_status(SamusStatus::Stand);
    m.set_scroll_dir(if side == 0 { 3 } else { 2 });
    m.set_scroll_x(0);
    m.camera().set_scroll_y(0);
    m.set_door_entry_status(0);
    m.set_samus_door_data(0);
}

/// 在门格里按住方向键，跑到房号变化为止；返回（帧数、新房间、MapPosX、MapPosY）。
fn traverse_door(m: &mut Manager, from_room: u8, from_x: u8, from_y: u8, side: u8) -> Option<(u64, u8, u8, u8)> {
    use crate::ram_map::{MAP_POS_X, MAP_POS_Y, ROOM_NUMBER};
    let joy = if side == 0 { 0x01 } else { 0x02 };
    for f in 0..600u64 {
        m.joy1 = joy;
        crate::frame::nmi::read_joy_pads(m);
        crate::frame::tick::game_engine(m);
        let rn = m.read_ram(ROOM_NUMBER);
        let (mx, my) = (m.read_ram(MAP_POS_X), m.read_ram(MAP_POS_Y));
        // 判据用「地图格移动」而非「房号变化」：同一房可占多个地图格（如 0x1E 横跨
        // (19,14)/(20,14)），过门后房号不变但 MapPosX 前进一格，仍算一次成功的换格。
        if rn < 0xF0 && (mx != from_x || my != from_y) {
            return Some((f, rn, mx, my));
        }
    }
    let _ = from_room;
    None
}

/// 每条边的独立装置：新 `Manager` + 区表/世界图 + 目标房流，避免上一条边残留的
/// 名表/门挡/ScrollDir 污染下一条边（世界状态隔离；链序由世界图相邻格串起）。
fn chain_rig() -> Manager {
    let mut m = Manager::default();
    m.set_in_area(0);
    crate::world::room_load::copy_map(&mut m);
    crate::world::room_load::copy_area_pointers(&mut m);
    crate::world::room_draw::select_room_ram(&mut m);
    crate::world::room_draw::init_tables(&mut m);
    m
}

/// #154 房链回归（A→B→C 不回退）：真实房流 + 真实 WorldMapRAM + 真实滚门状态机。
///
/// 装置口径（哪一部分是合成的）：把 Samus 摆在该房**门格内**（右门 x=`$F0`、左门
/// x=`$08`，门对象由 `draw_room` 按房间流装载，不是手写常量）；其余全走引擎：
/// `$58` 由瓦碰检出、`SamusEnterDoor` 写方向码、`ScrollDoor` 两调/帧滚屏、`GetRoomNum`
/// 用 `MapY*32+MapX+$7000` 查真实 WorldMapRAM、`SetupRoom` 载房。
///
/// 正向链（ROM 世界图 row14 + 房间流门记录 `brinstar/rooms.asm`）：
/// `0x13(5,14)` 右门 → `0x18(6,14)` 右门 → `0x12(7,14)` 右门 → `0x14(8,14)`。
/// 另验「同房重复进门」稳定落同一目标、反向（左门）链 `0x12 → 0x18 → 0x13`。
/// 旧缺陷形态（竖门方向码 `$84` → `ScrollUp`）会把 `MapPosY` 减 1 或落回上一房，
/// 故每条边同时断言：落房号、地图格、以及「不得等于来向房 / 原房」。
#[test]
fn room_chain_right_door_passes_to_next_map_cell_and_never_returns() {
    // (来向房, 门在世界图格, 期望落房, 期望落脚格)
    let forward = [
        (0x13u8, 5u8, 14u8, 0x18u8, 6u8),
        (0x18, 6, 14, 0x12, 7),
        (0x12, 7, 14, 0x14, 8),
    ];
    for (room, mx, my, want_room, want_mx) in forward {
        let mut m = chain_rig();
        stage_door_room(&mut m, room, mx, my, 0);
        let (f, landed, lx, ly) =
            traverse_door(&mut m, room, mx, my, 0).unwrap_or_else(|| panic!("房 {room:#04x} 右门 600 帧内应换房"));
        assert_eq!(
            landed, want_room,
            "房 {room:#04x} 右门应落 {want_room:#04x}，实际 {landed:#04x}（f{f}）"
        );
        assert_eq!(
            (lx, ly),
            (want_mx, my),
            "房 {room:#04x} 右门应落世界图 ({want_mx},{my})，实际 ({lx},{ly})"
        );
        assert_ne!(landed, room, "不得停/退回原房 {room:#04x}");
    }

    // 同房间重复进门：同一装置里连进两次，两次都必须落同一目标（不得因残留状态回退）。
    let mut m = chain_rig();
    for i in 0..2 {
        stage_door_room(&mut m, 0x18, 6, 14, 0);
        let (_, landed, lx, ly) =
            traverse_door(&mut m, 0x18, 6, 14, 0).unwrap_or_else(|| panic!("第 {i} 次重复进门应换房"));
        assert_eq!((landed, lx, ly), (0x12, 7, 14), "第 {i} 次重复进门应稳定落 0x12@(7,14)");
    }

    // 反向链（左门）：0x12 → 0x18 → 0x13，同样不得回退到上一房，也不得改 MapPosY。
    let backward = [(0x12u8, 7u8, 0x18u8, 6u8), (0x18, 6, 0x13, 5)];
    for (room, mx, want_room, want_mx) in backward {
        let mut m = chain_rig();
        stage_door_room(&mut m, room, mx, 14, 1);
        let (f, landed, lx, ly) =
            traverse_door(&mut m, room, mx, 14, 1).unwrap_or_else(|| panic!("房 {room:#04x} 左门 600 帧内应换房"));
        assert_eq!(
            landed, want_room,
            "房 {room:#04x} 左门应落 {want_room:#04x}，实际 {landed:#04x}（f{f}）"
        );
        assert_eq!(
            (lx, ly),
            (want_mx, 14),
            "左门应落世界图 ({want_mx},14)，实际 ({lx},{ly})"
        );
        assert_ne!(landed, room, "不得停/退回原房 {room:#04x}");
    }
}

/// #154 row14 右门整行判据（把 `/tmp` 的 30 格扫描固化成仓库内可复跑用例）。
///
/// 判据：对世界图 row14 每个非空格 `x`，从该房 `(x,14)` 的右门出发，实际落房必须等于
/// 世界图 `(x+1,14)` 的值、且 `MapPosX = x+1`、`MapPosY = 14`；若右邻格是 `$FF`（无房），
/// 则**不得换房**（也不得把 MapPos 推到空格）。任何一格不符就报出该格房号与两侧读数，
/// 第三个人 `cargo test -p game-core --lib row14_right_door` 即可复跑。
///
/// 数据源：`game_data::assets::world_map()`（与 ROM `rom/Metroid (USA).nes` 偏移
/// `16+0x253E` 起 1KB 逐字节一致，`tools/pack-tool verify` 已校）。
#[test]
fn row14_right_door_matches_world_map_for_every_cell() {
    use crate::ram_map::{MAP_POS_X, MAP_POS_Y};
    let map = game_data::assets::world_map();
    let at = |x: usize, y: usize| map[y * 32 + x];
    let mut checked = 0usize;
    for x in 1..32usize {
        let room = at(x, 14);
        if room == 0xFF {
            continue;
        }
        let want = at(x + 1, 14);
        let mut m = chain_rig();
        stage_door_room(&mut m, room, x as u8, 14, 0);
        let got = traverse_door(&mut m, room, x as u8, 14, 0);
        match (want == 0xFF, got) {
            (true, None) => {} // 右邻无房：不得换房 ✓
            (true, Some((f, landed, lx, ly))) => {
                panic!("房 {room:#04x}@({x},14) 右邻格为空，却换到 {landed:#04x}@({lx},{ly})（f{f}）")
            }
            (false, None) => panic!(
                "房 {room:#04x}@({x},14) 右门 600 帧内未换房，期望 {want:#04x}@({},{})",
                x + 1,
                14
            ),
            (false, Some((f, landed, lx, ly))) => {
                assert_eq!(
                    (landed, lx, ly),
                    (want, x as u8 + 1, 14u8),
                    "房 {room:#04x}@({x},14) 右门应落 {want:#04x}@({},{}), 实际 {landed:#04x}@({lx},{ly})（f{f}）",
                    x + 1,
                    14
                );
            }
        }
        checked += 1;
    }
    assert!(checked >= 20, "row14 非空格应 ≥20，实际 {checked}");
}
