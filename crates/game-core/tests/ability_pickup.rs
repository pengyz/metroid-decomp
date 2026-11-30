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
