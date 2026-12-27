//! #237 能力链集成测试（B0 架构耦合门禁：`crates/game-core/src/{pickup,samus}/`
//! 内的 `#[cfg(test)]` 不许新增裸地址依赖；集成测试目录不在扫描面，故在此用
//! `Manager::write_ram` 构置）。
//!
//! 覆盖两处真实缺陷的回归：
//! 1. 导弹发射 `apply_wave_beam/apply_ice_beam/apply_missile_launch` 把对象 RAM
//!    偏移（`0xD0/0xE0/0xF0`）直接传给 `Manager::object`（要 0..=15 槽索引）⇒
//!    `对象槽号越界：208` panic；修法 `slot >> 4`。
//! 2. `UpdateAllPowerUps` 弹药件写 `$6877`（`EnergyTankCount`）而非
//!    `MissileCount $6879`/`MaxMissiles $687A`；能量罐读 `$6874`（ROM 未定义）。

use game_core::frame::Manager;
use game_core::pickup::spawn::update_all_power_ups;
use game_core::ram_map;
use game_core::samus::handler::samus_jump_check_fire;

fn room_item(m: &mut Manager, item_type: u8, y: u8, x: u8) {
    m.write_ram(0x0748, item_type); // PowerUps.0.type
    m.write_ram(0x0749, y); // y
    m.write_ram(0x074A, x); // x
    m.write_ram(0x074B, 0); // hi
    let idx = (((y & 0xF8) as u16) << 2) | ((x >> 3) as u16);
    m.write_wram(0x6000 | (idx & 0x3FF), 0xA0); // 非实心块 ⇒ 可画/可拾
    m.write_ram(0x030D, y); // Samus.y（屏位）
    m.write_ram(0x030E, x); // Samus.x
    m.write_ram(0x0301, 15); // radiusY
    m.write_ram(0x0302, 8); // radiusX
}

/// 导弹罐（`pu_MISSILES`，type=0x09）：`$6879/$687A` 各 +5，`$6877` 不动。
#[test]
fn missile_pickup_grants_count_and_max_via_update() {
    let mut m = Manager::default();
    room_item(&mut m, 0x09, 140, 44);
    m.set_missile_count(0x0A);
    m.set_max_missiles(0x0A);
    let picked = update_all_power_ups(&mut m);
    assert_eq!(picked, Some(0x09), "应拾取导弹罐");
    assert_eq!(m.missile_count(), 0x0F, "MissileCount +5");
    assert_eq!(m.max_missiles(), 0x0F, "MaxMissiles +5");
    assert_eq!(m.energy_tank_count(), 0x00, "EnergyTankCount 不得被导弹罐改写");
    assert_eq!(m.read_ram(0x0748), 0xFF, "物品槽清空");
}

/// 导弹罐溢出钳：`FE+5 -> FF`。
#[test]
fn missile_pickup_caps_at_ff() {
    let mut m = Manager::default();
    room_item(&mut m, 0x09, 140, 44);
    m.set_missile_count(0xFE);
    m.set_max_missiles(0xFE);
    assert_eq!(update_all_power_ups(&mut m), Some(0x09));
    assert_eq!(m.missile_count(), 0xFF);
    assert_eq!(m.max_missiles(), 0xFF);
}

/// 能量罐（type=0x0A）：`EnergyTankCount $6877` 计数、`Health+1 $0107=(n<<4)|9`、`Health=$99`。
#[test]
fn energy_tank_pickup_counts_via_6877() {
    let mut m = Manager::default();
    room_item(&mut m, 0x0A, 140, 44);
    m.set_energy_tank_count(0x02);
    assert_eq!(update_all_power_ups(&mut m), Some(0x0A));
    assert_eq!(m.energy_tank_count(), 0x03, "EnergyTankCount = n+1");
    assert_eq!(m.read_ram(0x0107), (3 << 4) | 0x09, "Health+1 = (3<<4)|9");
    assert_eq!(m.read_ram(0x0106), 0x99, "Health 满");
}

/// 导弹发射链：`samus_jump_check_fire` 空中按 B、导弹模式 ⇒ 扣 1 发、槽 13 置导弹。
/// 改前（`mem.object(slot)`）此处 `对象槽号越界：208` panic。
#[test]
fn missile_launch_does_not_panic_and_fills_slot_13() {
    let mut m = Manager::default();
    m.set_missile_count(3);
    m.set_missile_toggle(1);
    m.write_ram(ram_map::JOY1_CHANGE, 0x40); // B 新按下（RLDUTSBA：B=0x40）
    samus_jump_check_fire(&mut m);
    assert_eq!(m.missile_count(), 2, "发射扣 1");
    assert_eq!(m.object(13).status(), 0x0B, "槽 13 = 导弹");
    assert_eq!(m.object(13).anim_index(), 0x8D, "导弹动画");
}

/// 导弹罐边界：已 0xFF 再拾取不变（`$FF + 5` 饱和钳回 `$FF`）。
#[test]
fn missile_pickup_already_full_stays_ff() {
    let mut m = Manager::default();
    room_item(&mut m, 0x09, 140, 44);
    m.set_missile_count(0xFF);
    m.set_max_missiles(0xFF);
    assert_eq!(update_all_power_ups(&mut m), Some(0x09));
    assert_eq!(m.missile_count(), 0xFF);
    assert_eq!(m.max_missiles(), 0xFF);
}

/// 导弹罐：当前数从 0 补到 5、上限从 0 到 5（原版「同时补满当前数」的零基边界）。
#[test]
fn missile_pickup_from_zero_grants_five_and_five() {
    let mut m = Manager::default();
    room_item(&mut m, 0x09, 140, 44);
    m.set_missile_count(0);
    m.set_max_missiles(0);
    assert_eq!(update_all_power_ups(&mut m), Some(0x09));
    assert_eq!(m.missile_count(), 0x05);
    assert_eq!(m.max_missiles(), 0x05);
}

/// 能量罐上限：第 7 罐（n=6）不再加罐，但仍 `Health=$99`、`$0107=(6<<4)|9`。
#[test]
fn energy_tank_seventh_caps_count_but_refills_health() {
    let mut m = Manager::default();
    room_item(&mut m, 0x0A, 140, 44);
    m.set_energy_tank_count(0x06);
    assert_eq!(update_all_power_ups(&mut m), Some(0x0A));
    assert_eq!(m.energy_tank_count(), 0x06, "min(6, n+1) 钳在 6");
    assert_eq!(m.read_ram(0x0107), (6 << 4) | 0x09, "Health+1 = (6<<4)|9");
    assert_eq!(m.read_ram(0x0106), 0x99, "Health 满");
}

/// 拾取当帧置 `SFXMultiInitFlags($0684)` bit6（`PowerUpMusic ;07:CBF9 → |=$40`）。
#[test]
fn pickup_sets_power_up_music_request_bit() {
    let mut m = Manager::default();
    room_item(&mut m, 0x03, 140, 44); // pu_MARUMARI，变形球
    assert_eq!(m.read_ram(ram_map::SFX_MULTI_INIT) & 0x40, 0, "起始不应有请求位");
    game_core::world::uw_all_power_ups(&mut m);
    assert_eq!(m.read_ram(0x0748), 0xFF, "物品槽应清空（确实拾取）");
    assert_eq!(
        m.read_ram(ram_map::SFX_MULTI_INIT) & 0x40,
        0x40,
        "拾取当帧必须置 PowerUpMusic 请求位（$0684 bit6）"
    );
}

/// 物品 BGM「回场」机制（B 级，非音频捕获）：`$0684|=$40` 请求被 NMI sound 循环消费后，
/// 物品乐初始化把 `$068D MusicContFlags` 置为物品乐位（0x20）；出门时
/// `ItemRoomMusicStatus≠0 → start_music` 把请求改回区域乐位（Brinstar=0x01），
/// 再经同一循环初始化，`$068D` 回到区域乐位。
#[test]
fn item_music_request_advances_then_returns_to_area_music() {
    let mut m = Manager::default();
    m.write_ram(ram_map::IN_AREA, 0x00); // Brinstar
                                         // 物品乐请求（RAM `$0685` bit5=music_ItemRoom）
    m.write_ram(ram_map::MUSIC_INIT, 0x20);
    game_core::frame::nmi::sound_engine(&mut m);
    assert_eq!(m.read_ram(0x068D), 0x20, "物品乐初始化后 MusicContFlags=物品乐位");
    // 出门：`Lx049`（samus/handler）ItemRoomMusicStatus≠0 ⇒ start_music 回区域乐
    m.write_ram(ram_map::ITEM_ROOM_MUSIC_STATUS, 0x81);
    game_core::frame::tick::start_music(&mut m);
    game_core::frame::nmi::sound_engine(&mut m);
    assert_eq!(m.read_ram(0x068D), 0x01, "回场 MusicContFlags=Brinstar 区域乐位");
}
