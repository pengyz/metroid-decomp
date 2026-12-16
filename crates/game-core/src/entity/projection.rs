//! 实体内存的 **NES 装载/投影边界**——地址常量只活在这里。
//!
//! 口径：`docs/design/entity-owned-memory-plan.md` §2.3/§2.4 与
//! `docs/spec/entity-ownership-0091-00fb.md` §10（v3.5：不改零页机制，只留语义状态）。
//! 敌域的槽地址、槽长、零页语义字段地址都是 NES 布局细节：域类型里不出现基址常量，
//! `Enemy`/`Explosion` 也不提供「任意基址」的公开装载接口——只在这里按固定槽表读写。
//!
//! 证据（A 级）：
//! - RAM 槽池 `$0400`（`constants_ram.asm:963-978`）：`Ens` 6×16 B `$0400-$045F`、
//!   `EnProjectiles` 6×16 B `$0460-$04BF`、`EnExplosions` 4×8 B `$04C0-$04DF`、
//!   `EnMotherBrain` `$04E0`、`EnMellowHandler` `$04F0`；
//! - WRAM 槽池（`:1294-1298`）：`EnsExtra` `$6AF4`（6×16）、`EnProjectilesExtra` `$6B54`
//!   （6×16，独立表）、`EnExplosionsExtra` `$6BB4`（4×8）、`EnMotherBrainExtra` `$6BD4`、
//!   `EnMellowHandlerExtra` `$6BE4`；
//! - 零页语义状态：`$0097-$00AF`（CannonIndex/MotherBrainState/SkreeProjectiles）与
//!   `$00B0-$00CF`（Mellow 4 槽 active 字段，`constants_ram.asm:706-738`、`prg3_tourian.asm:1238`）。

use super::enemy::{
    Enemy, EnemyRam, EnemyWram, Enemies, Explosion, ExplosionRam, ExplosionWram, Mellow,
    MotherBrainState, SkreeProjectile,
};
use super::world::{ObjectPoolTail, RoomBuffer, World};
use super::Title;
use crate::memmap::storage::NesImage;
use crate::samus::state::SamusState;
use crate::state::RenderState;

// ─────────────────────────────── 敌域 NES 地址（私有） ───────────────────────────────

/// RAM 面基址（`Ens.0 = $0400`）。
const RAM_ENS_BASE: u16 = 0x0400;
/// WRAM 面基址（`EnsExtra.0 = $6AF4`）。
const WRAM_ENS_BASE: u16 = 0x6AF4;
/// `En` 槽长（16 B）。
const EN_SLOT_LEN: u16 = 16;
/// 爆散槽 RAM 基址（`EnExplosions = $04C0`）。
const RAM_EXPLOSION_BASE: u16 = 0x04C0;
/// 爆散槽 WRAM 基址（`EnExplosionsExtra = $6BB4`）。
const WRAM_EXPLOSION_BASE: u16 = 0x6BB4;
/// 爆散槽长（8 B）。
const EXPLOSION_SLOT_LEN: u16 = 8;
/// 母脑 RAM 基址（`EnMotherBrain = $04E0`）。
const RAM_MOTHER_BRAIN: u16 = 0x04E0;
/// 母脑 WRAM 基址（`EnMotherBrainExtra = $6BD4`）。
const WRAM_MOTHER_BRAIN: u16 = 0x6BD4;
/// Mellow 处理器 RAM 基址（`EnMellowHandler = $04F0`）。
const RAM_MELLOW: u16 = 0x04F0;
/// Mellow 处理器 WRAM 基址（`EnMellowHandlerExtra = $6BE4`）。
const WRAM_MELLOW: u16 = 0x6BE4;
/// RAM 面跨度（`$0400-$04FF` = 256 B）。
const RAM_SPAN: u16 = 0x100;
/// WRAM 面跨度（`$6AF4-$6BF3` = 256 B）。
const WRAM_SPAN: u16 = 0x100;

/// 零页语义状态基址：CannonIndex `$0097`、MotherBrain `$0098-$009F`、Skree `$00A0-$00AF`。
const CANNON_INDEX: u16 = 0x0097;
const MOTHER_BRAIN_STATE: u16 = 0x0098;
const SKREE_PROJECTILES: u16 = 0x00A0;
/// Mellow 4 槽基址（每槽 8 B，`$00B0-$00CF`；+7 为 asm `unused`，不读不写）。
const MELLOWS_BASE: u16 = 0x00B0;

/// RAM 槽在 2KB 镜像里的起始下标（`$0400 & 0x7FF`）。
#[inline]
pub(crate) fn ram_at(addr: u16) -> usize {
    usize::from(addr & 0x7FF)
}

/// WRAM 槽在 `NesImage::wram`（`$6000-$7FFF`）里的起始下标。
#[inline]
pub(crate) fn wram_at(addr: u16) -> usize {
    usize::from(addr - 0x6000)
}

// ─────────────────────────────── 装载 / 投影（边界） ───────────────────────────────

fn load_enemy(img: &NesImage, ram_base: u16, wram_base: u16) -> Enemy {
    let mut ram = [0u8; 16];
    let mut wram = [0u8; 16];
    ram.copy_from_slice(&img.ram[ram_at(ram_base)..ram_at(ram_base) + 16]);
    wram.copy_from_slice(&img.wram[wram_at(wram_base)..wram_at(wram_base) + 16]);
    Enemy {
        ram: EnemyRam::decode(&ram),
        wram: EnemyWram::decode(&wram),
    }
}

fn write_enemy(enemy: &Enemy, dst: &mut NesImage, ram_base: u16, wram_base: u16) {
    let at = ram_at(ram_base);
    enemy.ram.encode(
        (&mut dst.ram[at..at + 16])
            .try_into()
            .expect("16 B 槽切片"),
    );
    let wat = wram_at(wram_base);
    enemy.wram.encode(
        (&mut dst.wram[wat..wat + 16])
            .try_into()
            .expect("16 B 槽切片"),
    );
}

fn load_explosion(img: &NesImage, ram_base: u16, wram_base: u16) -> Explosion {
    let mut ram = [0u8; 8];
    let mut wram = [0u8; 8];
    ram.copy_from_slice(&img.ram[ram_at(ram_base)..ram_at(ram_base) + 8]);
    wram.copy_from_slice(&img.wram[wram_at(wram_base)..wram_at(wram_base) + 8]);
    Explosion {
        ram: ExplosionRam::decode(&ram),
        wram: ExplosionWram::decode(&wram),
    }
}

fn write_explosion(explosion: &Explosion, dst: &mut NesImage, ram_base: u16, wram_base: u16) {
    let at = ram_at(ram_base);
    explosion
        .ram
        .encode((&mut dst.ram[at..at + 8]).try_into().expect("8 B 槽切片"));
    let wat = wram_at(wram_base);
    explosion
        .wram
        .encode((&mut dst.wram[wat..wat + 8]).try_into().expect("8 B 槽切片"));
}

fn load_zero_page(
    img: &NesImage,
) -> (u8, MotherBrainState, [SkreeProjectile; 4], [Mellow; 4]) {
    let cannon_index = img.ram[ram_at(CANNON_INDEX)];
    let mb = ram_at(MOTHER_BRAIN_STATE);
    let mother_brain_state = MotherBrainState {
        status: img.ram[mb],
        qty_hits: img.ram[mb + 1],
        brain_delay: img.ram[mb + 2],
        anim_eye_delay: img.ram[mb + 3],
        anim_frame_table_id: img.ram[mb + 4],
        hi: img.ram[mb + 5],
        is_hit: img.ram[mb + 6],
        flash_delay: img.ram[mb + 7],
    };
    let mut skree = [SkreeProjectile::default(); 4];
    for (i, slot) in skree.iter_mut().enumerate() {
        let base = ram_at(SKREE_PROJECTILES + (i as u16) * 4);
        slot.die_delay = img.ram[base];
        slot.y = img.ram[base + 1];
        slot.x = img.ram[base + 2];
        slot.hi = img.ram[base + 3];
    }
    let mut mellows = [Mellow::default(); 4];
    for (i, slot) in mellows.iter_mut().enumerate() {
        let base = ram_at(MELLOWS_BASE + (i as u16) * 8);
        slot.status = img.ram[base];
        slot.y = img.ram[base + 1];
        slot.x = img.ram[base + 2];
        slot.hi = img.ram[base + 3];
        slot.attack_state = img.ram[base + 4];
        slot.attack_timer = img.ram[base + 5];
        slot.is_hit = img.ram[base + 6];
    }
    (cannon_index, mother_brain_state, skree, mellows)
}

impl Enemies {
    /// 装载整个敌域（RAM 256 B + WRAM 256 B + 零页语义状态）。
    pub fn from_nes(img: &NesImage) -> Self {
        let mut slots = [Enemy::default(); 12];
        for (i, slot) in slots.iter_mut().enumerate() {
            let off = (i as u16) * EN_SLOT_LEN;
            *slot = load_enemy(img, RAM_ENS_BASE + off, WRAM_ENS_BASE + off);
        }
        let mut explosions = [Explosion::default(); 4];
        for (i, slot) in explosions.iter_mut().enumerate() {
            let off = (i as u16) * EXPLOSION_SLOT_LEN;
            *slot = load_explosion(
                img,
                RAM_EXPLOSION_BASE + off,
                WRAM_EXPLOSION_BASE + off,
            );
        }
        let (cannon_index, mother_brain_state, skree_projectiles, mellows) = load_zero_page(img);
        Self {
            slots,
            explosions,
            mother_brain: load_enemy(img, RAM_MOTHER_BRAIN, WRAM_MOTHER_BRAIN),
            mellow: load_enemy(img, RAM_MELLOW, WRAM_MELLOW),
            cannon_index,
            mother_brain_state,
            skree_projectiles,
            mellows,
        }
    }

    /// 投影整个敌域（只写 RAM 256 B + WRAM 256 B + 零页语义状态，面外字节不动）。
    pub fn write_nes(&self, dst: &mut NesImage) {
        for (i, slot) in self.slots.iter().enumerate() {
            let off = (i as u16) * EN_SLOT_LEN;
            write_enemy(slot, dst, RAM_ENS_BASE + off, WRAM_ENS_BASE + off);
        }
        for (i, slot) in self.explosions.iter().enumerate() {
            let off = (i as u16) * EXPLOSION_SLOT_LEN;
            write_explosion(
                slot,
                dst,
                RAM_EXPLOSION_BASE + off,
                WRAM_EXPLOSION_BASE + off,
            );
        }
        write_enemy(&self.mother_brain, dst, RAM_MOTHER_BRAIN, WRAM_MOTHER_BRAIN);
        write_enemy(&self.mellow, dst, RAM_MELLOW, WRAM_MELLOW);

        dst.ram[ram_at(CANNON_INDEX)] = self.cannon_index;
        let mb = ram_at(MOTHER_BRAIN_STATE);
        dst.ram[mb] = self.mother_brain_state.status;
        dst.ram[mb + 1] = self.mother_brain_state.qty_hits;
        dst.ram[mb + 2] = self.mother_brain_state.brain_delay;
        dst.ram[mb + 3] = self.mother_brain_state.anim_eye_delay;
        dst.ram[mb + 4] = self.mother_brain_state.anim_frame_table_id;
        dst.ram[mb + 5] = self.mother_brain_state.hi;
        dst.ram[mb + 6] = self.mother_brain_state.is_hit;
        dst.ram[mb + 7] = self.mother_brain_state.flash_delay;
        for (i, slot) in self.skree_projectiles.iter().enumerate() {
            let base = ram_at(SKREE_PROJECTILES + (i as u16) * 4);
            dst.ram[base] = slot.die_delay;
            dst.ram[base + 1] = slot.y;
            dst.ram[base + 2] = slot.x;
            dst.ram[base + 3] = slot.hi;
        }
        for (i, slot) in self.mellows.iter().enumerate() {
            let base = ram_at(MELLOWS_BASE + (i as u16) * 8);
            dst.ram[base] = slot.status;
            dst.ram[base + 1] = slot.y;
            dst.ram[base + 2] = slot.x;
            dst.ram[base + 3] = slot.hi;
            dst.ram[base + 4] = slot.attack_state;
            dst.ram[base + 5] = slot.attack_timer;
            dst.ram[base + 6] = slot.is_hit;
        }
    }
}

/// 敌域 RAM 面字节读：`addr` 落在 `$0400-$04FF` 时按槽表分派到 `Enemies`，否则 `None`。
///
/// 这是运行期 `Manager::read_ram` 的敌域路由入口——地址算术只在边界层；
/// `Enemies`/`Enemy`/`Explosion` 自身只认槽内偏移。
pub(crate) fn read_enemy_ram(enemies: &Enemies, addr: u16) -> Option<u8> {
    if !(RAM_ENS_BASE..RAM_ENS_BASE + RAM_SPAN).contains(&addr) {
        return None;
    }
    let off = addr - RAM_ENS_BASE;
    if off < RAM_EXPLOSION_BASE - RAM_ENS_BASE {
        let slot = usize::from(off / EN_SLOT_LEN);
        return enemies.slots[slot].ram.get_byte(off % EN_SLOT_LEN);
    }
    if off < RAM_MOTHER_BRAIN - RAM_ENS_BASE {
        let rel = off - (RAM_EXPLOSION_BASE - RAM_ENS_BASE);
        let slot = usize::from(rel / EXPLOSION_SLOT_LEN);
        return enemies.explosions[slot].ram.get_byte(rel % EXPLOSION_SLOT_LEN);
    }
    if off < RAM_MELLOW - RAM_ENS_BASE {
        return enemies
            .mother_brain
            .ram
            .get_byte(off - (RAM_MOTHER_BRAIN - RAM_ENS_BASE));
    }
    enemies
        .mellow
        .ram
        .get_byte(off - (RAM_MELLOW - RAM_ENS_BASE))
}

/// 敌域 RAM 面字节写（与 [`read_enemy_ram`] 同一分派）；地址不在敌域时返回 false。
pub(crate) fn write_enemy_ram(enemies: &mut Enemies, addr: u16, v: u8) -> bool {
    if !(RAM_ENS_BASE..RAM_ENS_BASE + RAM_SPAN).contains(&addr) {
        return false;
    }
    let off = addr - RAM_ENS_BASE;
    if off < RAM_EXPLOSION_BASE - RAM_ENS_BASE {
        let slot = usize::from(off / EN_SLOT_LEN);
        return enemies.slots[slot].ram.set_byte(off % EN_SLOT_LEN, v);
    }
    if off < RAM_MOTHER_BRAIN - RAM_ENS_BASE {
        let rel = off - (RAM_EXPLOSION_BASE - RAM_ENS_BASE);
        let slot = usize::from(rel / EXPLOSION_SLOT_LEN);
        return enemies.explosions[slot].ram.set_byte(rel % EXPLOSION_SLOT_LEN, v);
    }
    if off < RAM_MELLOW - RAM_ENS_BASE {
        return enemies
            .mother_brain
            .ram
            .set_byte(off - (RAM_MOTHER_BRAIN - RAM_ENS_BASE), v);
    }
    enemies
        .mellow
        .ram
        .set_byte(off - (RAM_MELLOW - RAM_ENS_BASE), v)
}

/// 敌域 WRAM 面字节读：`addr` 落在 `$6AF4-$6BF3` 时按槽表分派，否则 `None`。
pub(crate) fn read_enemy_wram(enemies: &Enemies, addr: u16) -> Option<u8> {
    if !(WRAM_ENS_BASE..WRAM_ENS_BASE + WRAM_SPAN).contains(&addr) {
        return None;
    }
    let off = addr - WRAM_ENS_BASE;
    if off < WRAM_EXPLOSION_BASE - WRAM_ENS_BASE {
        let slot = usize::from(off / EN_SLOT_LEN);
        return enemies.slots[slot].wram.get_byte(off % EN_SLOT_LEN);
    }
    if off < WRAM_MOTHER_BRAIN - WRAM_ENS_BASE {
        let rel = off - (WRAM_EXPLOSION_BASE - WRAM_ENS_BASE);
        let slot = usize::from(rel / EXPLOSION_SLOT_LEN);
        return enemies.explosions[slot].wram.get_byte(rel % EXPLOSION_SLOT_LEN);
    }
    if off < WRAM_MELLOW - WRAM_ENS_BASE {
        return enemies
            .mother_brain
            .wram
            .get_byte(off - (WRAM_MOTHER_BRAIN - WRAM_ENS_BASE));
    }
    enemies
        .mellow
        .wram
        .get_byte(off - (WRAM_MELLOW - WRAM_ENS_BASE))
}

/// 敌域 WRAM 面字节写（与 [`read_enemy_wram`] 同一分派）；地址不在敌域时返回 false。
pub(crate) fn write_enemy_wram(enemies: &mut Enemies, addr: u16, v: u8) -> bool {
    if !(WRAM_ENS_BASE..WRAM_ENS_BASE + WRAM_SPAN).contains(&addr) {
        return false;
    }
    let off = addr - WRAM_ENS_BASE;
    if off < WRAM_EXPLOSION_BASE - WRAM_ENS_BASE {
        let slot = usize::from(off / EN_SLOT_LEN);
        return enemies.slots[slot].wram.set_byte(off % EN_SLOT_LEN, v);
    }
    if off < WRAM_MOTHER_BRAIN - WRAM_ENS_BASE {
        let rel = off - (WRAM_EXPLOSION_BASE - WRAM_ENS_BASE);
        let slot = usize::from(rel / EXPLOSION_SLOT_LEN);
        return enemies.explosions[slot].wram.set_byte(rel % EXPLOSION_SLOT_LEN, v);
    }
    if off < WRAM_MELLOW - WRAM_ENS_BASE {
        return enemies
            .mother_brain
            .wram
            .set_byte(off - (WRAM_MOTHER_BRAIN - WRAM_ENS_BASE), v);
    }
    enemies
        .mellow
        .wram
        .set_byte(off - (WRAM_MELLOW - WRAM_ENS_BASE), v)
}

/// 敌域零页语义状态字节读：`$0097`（CannonIndex）、`$0098-$009F`（MotherBrainState）、
/// `$00A0-$00AF`（Skree 4 槽）、`$00B0-$00CE` 的每槽 `+0..+6`（Mellow 4 槽）。
///
/// `$00B7/$00BF/$00C7/$00CF`（每槽 +7 asm `unused`）不归实体，返回 `None` 让它留在字节面。
pub(crate) fn read_enemy_zero_page(enemies: &Enemies, addr: u16) -> Option<u8> {
    if addr == CANNON_INDEX {
        return Some(enemies.cannon_index);
    }
    if (MOTHER_BRAIN_STATE..MOTHER_BRAIN_STATE + 8).contains(&addr) {
        return enemies
            .mother_brain_state
            .get_byte(addr - MOTHER_BRAIN_STATE);
    }
    if (SKREE_PROJECTILES..SKREE_PROJECTILES + 16).contains(&addr) {
        let rel = addr - SKREE_PROJECTILES;
        let slot = usize::from(rel / 4);
        return enemies.skree_projectiles[slot].get_byte(rel % 4);
    }
    if (MELLOWS_BASE..MELLOWS_BASE + 32).contains(&addr) {
        let rel = addr - MELLOWS_BASE;
        let slot = usize::from(rel / 8);
        return enemies.mellows[slot].get_byte(rel % 8);
    }
    None
}

/// 敌域零页语义状态字节写（与 [`read_enemy_zero_page`] 同一分派）；
/// 未归实体的字节（每槽 `unused` `+7`）返回 false 留在字节面。
pub(crate) fn write_enemy_zero_page(enemies: &mut Enemies, addr: u16, v: u8) -> bool {
    if addr == CANNON_INDEX {
        enemies.cannon_index = v;
        return true;
    }
    if (MOTHER_BRAIN_STATE..MOTHER_BRAIN_STATE + 8).contains(&addr) {
        return enemies
            .mother_brain_state
            .set_byte(addr - MOTHER_BRAIN_STATE, v);
    }
    if (SKREE_PROJECTILES..SKREE_PROJECTILES + 16).contains(&addr) {
        let rel = addr - SKREE_PROJECTILES;
        let slot = usize::from(rel / 4);
        return enemies.skree_projectiles[slot].set_byte(rel % 4, v);
    }
    if (MELLOWS_BASE..MELLOWS_BASE + 32).contains(&addr) {
        let rel = addr - MELLOWS_BASE;
        let slot = usize::from(rel / 8);
        return enemies.mellows[slot].set_byte(rel % 8, v);
    }
    false
}

/// 敌域 RAM 面地址集合（`$0400-$04FF`）——`TypedRestoreManifest` 的唯一枚举源之一。
pub(crate) fn enemy_ram_addrs() -> impl Iterator<Item = u16> {
    RAM_ENS_BASE..RAM_ENS_BASE + RAM_SPAN
}

/// 敌域 WRAM 面地址集合（`$6AF4-$6BF3`）。
pub(crate) fn enemy_wram_addrs() -> impl Iterator<Item = u16> {
    WRAM_ENS_BASE..WRAM_ENS_BASE + WRAM_SPAN
}

/// 敌域零页语义状态地址集合（53 B：`$0097` 1 + `$0098-$009F` 8 + `$00A0-$00AF` 16 +
/// Mellow 4×7=28；每槽 `+7` unused 不在内）。
pub(crate) fn enemy_zero_page_addrs() -> impl Iterator<Item = u16> {
    [
        CANNON_INDEX..CANNON_INDEX + 1,
        MOTHER_BRAIN_STATE..MOTHER_BRAIN_STATE + 8,
        SKREE_PROJECTILES..SKREE_PROJECTILES + 16,
    ]
    .into_iter()
    .flatten()
    .chain((0..4u16).flat_map(|slot| {
        let base = MELLOWS_BASE + slot * 8;
        (0..7u16).map(move |off| base + off)
    }))
}

// ─────────────────────────────── 其它域（World / Title / Samus / Render） ───────────────────────────────

/// 对象池尾部 RAM 基址（`$0317` = `Object0310` 的 `data07` 偏移）。
const POOL_TAIL_BASE: u16 = 0x0317;
/// 房间缓冲 WRAM 基址。
const ROOM_BUFFER_BASE: u16 = 0x6000;

impl World {
    /// 装载：从 NesImage 读 World 拥有的 199 B（RAM 185 B 对象池尾部 + 5 B room_ram
    /// + 7 B 滚动/相机 + `$0091`/`$00FA` 2 B + WRAM 2 KB 房间缓冲）。
    pub fn from_nes(img: &NesImage) -> Self {
        let mut object_pool_bytes = [0u8; 185];
        object_pool_bytes
            .copy_from_slice(&img.ram[ram_at(POOL_TAIL_BASE)..ram_at(POOL_TAIL_BASE) + 185]);
        let mut room_buffer = [0u8; super::world::ROOM_BUFFER_LEN];
        room_buffer.copy_from_slice(
            &img.wram[wram_at(ROOM_BUFFER_BASE)
                ..wram_at(ROOM_BUFFER_BASE) + super::world::ROOM_BUFFER_LEN],
        );
        Self {
            object_pool_tail: ObjectPoolTail::from_bytes(&object_pool_bytes),
            room_buffer: RoomBuffer::from_bytes(&room_buffer),
            scroll_dir: img.ram[ram_at(0x0049)],
            map_pos_y: img.ram[ram_at(0x004F)],
            map_pos_x: img.ram[ram_at(0x0050)],
            samus_scr_x: img.ram[ram_at(0x0051)],
            samus_scr_y: img.ram[ram_at(0x0052)],
            camera_fc: img.ram[ram_at(0x00FC)],
            camera_fd: img.ram[ram_at(0x00FD)],
            room_number: img.ram[ram_at(0x0033)],
            work_ptr: u16::from_le_bytes([img.ram[ram_at(0x0037)], img.ram[ram_at(0x0038)]]),
            room_ptr: u16::from_le_bytes([img.ram[ram_at(0x0039)], img.ram[ram_at(0x003A)]]),
            door_palette_change_dir: img.ram[ram_at(0x0091)],
            mirror_ctrl: img.ram[ram_at(0x00FA)],
        }
    }

    /// 投影：把 World 拥有的 199 B 写回 NesImage。
    pub fn write_nes(&self, dst: &mut NesImage) {
        let at = ram_at(POOL_TAIL_BASE);
        dst.ram[at..at + 185].copy_from_slice(&self.object_pool_tail.to_bytes());
        let wat = wram_at(ROOM_BUFFER_BASE);
        dst.wram[wat..wat + super::world::ROOM_BUFFER_LEN]
            .copy_from_slice(&self.room_buffer.to_bytes());
        dst.ram[ram_at(0x0049)] = self.scroll_dir;
        dst.ram[ram_at(0x004F)] = self.map_pos_y;
        dst.ram[ram_at(0x0050)] = self.map_pos_x;
        dst.ram[ram_at(0x0051)] = self.samus_scr_x;
        dst.ram[ram_at(0x0052)] = self.samus_scr_y;
        dst.ram[ram_at(0x00FC)] = self.camera_fc;
        dst.ram[ram_at(0x00FD)] = self.camera_fd;
        dst.ram[ram_at(0x0033)] = self.room_number;
        let wp = self.work_ptr.to_le_bytes();
        dst.ram[ram_at(0x0037)] = wp[0];
        dst.ram[ram_at(0x0038)] = wp[1];
        let rp = self.room_ptr.to_le_bytes();
        dst.ram[ram_at(0x0039)] = rp[0];
        dst.ram[ram_at(0x003A)] = rp[1];
        dst.ram[ram_at(0x0091)] = self.door_palette_change_dir;
        dst.ram[ram_at(0x00FA)] = self.mirror_ctrl;
    }
}

impl Title {
    /// 装载边界：只读 Title 的 12 个语义活跃字段；其余控制字段保持 `Default`。
    pub fn from_nes(img: &NesImage) -> Self {
        Self {
            cross_msl_0to3_slow_delay: img.ram[ram_at(0x00BC)],
            cross_msl_4to7_spawn_delay: img.ram[ram_at(0x00BD)],
            second_crosshair_sprites: img.ram[ram_at(0x00BF)],
            flash_screen: img.ram[ram_at(0x00C0)],
            palette_data_index: img.ram[ram_at(0x00C1)],
            screen_flash_palette_index: img.ram[ram_at(0x00C2)],
            intro_star_offset: img.ram[ram_at(0x00C3)],
            fade_data_index: img.ram[ram_at(0x00C4)],
            cross_explode_length_index: img.ram[ram_at(0x00C6)],
            is_updating_cross_explode: img.ram[ram_at(0x00C7)],
            sprite_load_pending: img.ram[ram_at(0x00C8)],
            intro_music_restart: img.ram[ram_at(0x00D8)],
            ..Self::default()
        }
    }

    /// 投影边界：只写这 12 个语义活跃字段（面外字节不动：含只写保留字节与排除字节）。
    pub fn write_nes(&self, dst: &mut NesImage) {
        dst.ram[ram_at(0x00BC)] = self.cross_msl_0to3_slow_delay;
        dst.ram[ram_at(0x00BD)] = self.cross_msl_4to7_spawn_delay;
        dst.ram[ram_at(0x00BF)] = self.second_crosshair_sprites;
        dst.ram[ram_at(0x00C0)] = self.flash_screen;
        dst.ram[ram_at(0x00C1)] = self.palette_data_index;
        dst.ram[ram_at(0x00C2)] = self.screen_flash_palette_index;
        dst.ram[ram_at(0x00C3)] = self.intro_star_offset;
        dst.ram[ram_at(0x00C4)] = self.fade_data_index;
        dst.ram[ram_at(0x00C6)] = self.cross_explode_length_index;
        dst.ram[ram_at(0x00C7)] = self.is_updating_cross_explode;
        dst.ram[ram_at(0x00C8)] = self.sprite_load_pending;
        dst.ram[ram_at(0x00D8)] = self.intro_music_restart;
    }
}

impl SamusState {
    /// 装载边界（实体归属 `$0092`，批次 11）：从 NES 镜像读入 `metroid_on_samus`。
    pub fn load_metroid_on_samus(&mut self, img: &NesImage) {
        self.set_metroid_on_samus(img.ram[ram_at(0x0092)]);
    }

    /// 投影边界（实体归属 `$0092`，批次 11）：把 `metroid_on_samus` 写回 NES 镜像。
    pub fn write_metroid_on_samus(&self, dst: &mut NesImage) {
        dst.ram[ram_at(0x0092)] = self.metroid_on_samus();
    }
}

impl RenderState {
    /// 装载边界：从镜像读入下一 vblank 提交的 mask/ctrl（`$00FE`/`$00FF`）。
    pub fn load_staged_registers(&mut self, img: &NesImage) {
        self.staged_mask = img.ram[ram_at(0x00FE)];
        self.staged_ctrl = img.ram[ram_at(0x00FF)];
    }

    /// 投影边界：把下一 vblank 提交的 mask/ctrl 写回镜像（`$00FE`/`$00FF`，面外不动）。
    pub fn write_staged_registers(&self, dst: &mut NesImage) {
        dst.ram[ram_at(0x00FE)] = self.staged_mask;
        dst.ram[ram_at(0x00FF)] = self.staged_ctrl;
    }
}

// ─────────────────────────────── 测试（数据布局与往返） ───────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed() -> NesImage {
        NesImage::default()
    }

    fn image_with_pattern() -> NesImage {
        let mut img = zeroed();
        for i in 0..usize::from(RAM_SPAN) {
            img.ram[ram_at(RAM_ENS_BASE) + i] = ((i * 7 + 3) & 0xFF) as u8;
        }
        for i in 0..usize::from(WRAM_SPAN) {
            img.wram[wram_at(WRAM_ENS_BASE) + i] = ((i * 13 + 5) & 0xFF) as u8;
        }
        img
    }

    /// **往返逐字节**：装载 → 投影到新镜像 → 两个面必须与原镜像逐字节相等，
    /// 且面外字节不得被写（用哨兵验证）。
    #[test]
    fn roundtrip_is_byte_exact_and_touches_only_owned_faces() {
        let src = image_with_pattern();
        let enemies = Enemies::from_nes(&src);

        let mut dst = zeroed();
        dst.ram[ram_at(RAM_ENS_BASE) - 1] = 0xAA;
        dst.ram[ram_at(RAM_ENS_BASE) + usize::from(RAM_SPAN)] = 0xBB;
        dst.wram[wram_at(WRAM_ENS_BASE) - 1] = 0xCC;
        dst.wram[wram_at(WRAM_ENS_BASE) + usize::from(WRAM_SPAN)] = 0xDD;

        enemies.write_nes(&mut dst);

        for i in 0..usize::from(RAM_SPAN) {
            assert_eq!(
                dst.ram[ram_at(RAM_ENS_BASE) + i],
                src.ram[ram_at(RAM_ENS_BASE) + i],
                "RAM 面第 {i} 字节（$04{:02X}）往返不一致",
                0x00 + i
            );
        }
        for i in 0..usize::from(WRAM_SPAN) {
            assert_eq!(
                dst.wram[wram_at(WRAM_ENS_BASE) + i],
                src.wram[wram_at(WRAM_ENS_BASE) + i],
                "WRAM 面第 {i} 字节（${:04X}）往返不一致",
                u32::from(WRAM_ENS_BASE) + i as u32
            );
        }
        assert_eq!(dst.ram[ram_at(RAM_ENS_BASE) - 1], 0xAA, "RAM 面之前被写");
        assert_eq!(
            dst.ram[ram_at(RAM_ENS_BASE) + usize::from(RAM_SPAN)],
            0xBB,
            "RAM 面之后被写"
        );
        assert_eq!(
            dst.wram[wram_at(WRAM_ENS_BASE) - 1],
            0xCC,
            "WRAM 面之前被写"
        );
        assert_eq!(
            dst.wram[wram_at(WRAM_ENS_BASE) + usize::from(WRAM_SPAN)],
            0xDD,
            "WRAM 面之后被写"
        );
    }

    /// 槽边界：12 个 `En` 槽 + 4 个爆散槽 + 2 个首领槽的地址互不重叠，且都在面跨度内。
    #[test]
    fn slot_addresses_are_within_span_and_disjoint() {
        let mut used = vec![false; usize::from(RAM_SPAN)];
        let mut mark = |base: u16, len: u16, name: &str| {
            let at = usize::from(base - RAM_ENS_BASE);
            for k in 0..usize::from(len) {
                assert!(!used[at + k], "{name} 的字节 {k} 与其它槽重叠");
                used[at + k] = true;
            }
        };
        for i in 0..12 {
            mark(RAM_ENS_BASE + (i as u16) * EN_SLOT_LEN, EN_SLOT_LEN, "En");
        }
        for i in 0..4 {
            mark(
                RAM_EXPLOSION_BASE + (i as u16) * EXPLOSION_SLOT_LEN,
                EXPLOSION_SLOT_LEN,
                "Explosion",
            );
        }
        mark(RAM_MOTHER_BRAIN, EN_SLOT_LEN, "MotherBrain");
        mark(RAM_MELLOW, EN_SLOT_LEN, "Mellow");
        assert!(used.iter().all(|&u| u), "RAM 面 256 B 未被槽集完整覆盖");
    }

    /// `+12 spare1C`（asm `spare1C db ; Unused`，constants_ram.asm:139）必须原样往返——
    /// 解码后丢掉会让实体状态与镜像不一致。
    #[test]
    fn spare1c_roundtrip_preserves_unused_byte() {
        let mut img = zeroed();
        let slot = 3usize;
        img.wram[wram_at(WRAM_ENS_BASE) + slot * usize::from(EN_SLOT_LEN) + 12] = 0x5A;

        let enemies = Enemies::from_nes(&img);
        assert_eq!(
            enemies.slots[slot].wram.spare1c, 0x5A,
            "装载必须读到 +12 spare1C"
        );

        let mut dst = zeroed();
        enemies.write_nes(&mut dst);
        assert_eq!(
            dst.wram[wram_at(WRAM_ENS_BASE) + slot * usize::from(EN_SLOT_LEN) + 12],
            0x5A,
            "投影必须写回 +12 spare1C（丢弃=破坏性编解码）"
        );
    }

    /// 12 槽 WRAM 面横跨**两张独立表**：slot 0..5 = `EnsExtra`（$6AF4），
    /// slot 6..11 = `EnProjectilesExtra`（$6B54，独立 instance）。
    #[test]
    fn projectile_wram_face_starts_at_independent_table_base() {
        // A 级：refs/m1disasm/out/M1_NES_NTSC.sym:12588 EnProjectilesExtra
        const EN_PROJECTILES_EXTRA: u16 = 0x6B54;
        let slot6 = WRAM_ENS_BASE + 6 * EN_SLOT_LEN;
        assert_eq!(
            slot6, EN_PROJECTILES_EXTRA,
            "slot 6 的 WRAM 面必须落在 EnProjectilesExtra 起点"
        );
        assert_eq!(
            WRAM_ENS_BASE + 12 * EN_SLOT_LEN,
            WRAM_EXPLOSION_BASE,
            "12 槽 WRAM 面终点必须接上 EnExplosionsExtra 起点"
        );
    }

    /// WRAM 面同理：12 + 4 + 2 槽恰好铺满 256 B。
    #[test]
    fn wram_slot_addresses_fill_span() {
        let mut used = vec![false; usize::from(WRAM_SPAN)];
        let mut mark = |base: u16, len: u16| {
            let at = usize::from(base - WRAM_ENS_BASE);
            for k in 0..usize::from(len) {
                assert!(!used[at + k], "WRAM 字节 {k} 重叠");
                used[at + k] = true;
            }
        };
        for i in 0..12 {
            mark(WRAM_ENS_BASE + (i as u16) * EN_SLOT_LEN, EN_SLOT_LEN);
        }
        for i in 0..4 {
            mark(
                WRAM_EXPLOSION_BASE + (i as u16) * EXPLOSION_SLOT_LEN,
                EXPLOSION_SLOT_LEN,
            );
        }
        mark(WRAM_MOTHER_BRAIN, EN_SLOT_LEN);
        mark(WRAM_MELLOW, EN_SLOT_LEN);
        assert!(used.iter().all(|&u| u), "WRAM 面 256 B 未被槽集完整覆盖");
    }

    /// 两个首领槽基址钉死：RAM `$04E0`/`$04F0` 与 WRAM `$6BD4`/`$6BE4`。
    /// 整面对称往返分不出两者互换（都落在 256 B 内），这条测试直接按地址装载并断言归属。
    #[test]
    fn boss_slot_bases_are_pinned_in_both_faces() {
        let mut src = zeroed();
        src.ram[ram_at(RAM_MOTHER_BRAIN)] = 0x11;
        src.ram[ram_at(RAM_MELLOW)] = 0x22;
        src.wram[wram_at(WRAM_MOTHER_BRAIN)] = 2;
        src.wram[wram_at(WRAM_MELLOW)] = 3;
        let enemies = Enemies::from_nes(&src);
        assert_eq!(enemies.mother_brain.ram.y, 0x11);
        assert_eq!(enemies.mellow.ram.y, 0x22);
        assert_eq!(enemies.mother_brain.wram.status.to_byte(), 2);
        assert_eq!(enemies.mellow.wram.status.to_byte(), 3);

        let mut dst = zeroed();
        enemies.write_nes(&mut dst);
        assert_eq!(dst.ram[ram_at(0x04E0)], 0x11);
        assert_eq!(dst.ram[ram_at(0x04F0)], 0x22);
        assert_eq!(dst.wram[wram_at(0x6BD4)], 2);
        assert_eq!(dst.wram[wram_at(0x6BE4)], 3);
    }

    /// 零页敌域语义状态（`$0097-$00AF` 25 B + Mellow 4 槽活跃字节 28 B = 53 B）
    /// 装载/投影往返；只写保留字节（$B7/$BF/$C7/$CF）与排除字节哨兵不被写。
    #[test]
    fn zero_page_semantic_state_roundtrip_is_byte_exact_and_touches_only_owned_bytes() {
        let mut src = image_with_pattern();
        for i in 0..25u16 {
            src.ram[ram_at(0x0097 + i)] = (0x80 + i) as u8;
        }
        for slot in 0..4u16 {
            let base = 0x00B0 + slot * 8;
            for k in 0..7u16 {
                src.ram[ram_at(base + k)] = (0x20 + slot as u8 * 8 + k as u8) as u8;
            }
        }
        let enemies = Enemies::from_nes(&src);

        let mut dst = zeroed();
        dst.ram[ram_at(0x0096)] = 0xAA;
        for a in [
            0x00B7u16, 0x00BF, 0x00C7, 0x00CF, 0x00D0, 0x00D8, 0x00E0, 0x00E8, 0x00EE, 0x00F0,
            0x00FB,
        ] {
            dst.ram[ram_at(a)] = 0xBB;
        }
        dst.ram[ram_at(0x01D0)] = 0xF0;
        enemies.write_nes(&mut dst);

        for i in 0..25u16 {
            assert_eq!(
                dst.ram[ram_at(0x0097 + i)],
                src.ram[ram_at(0x0097 + i)],
                "敌域零页 $00{:02X} 往返不一致",
                0x97 + i
            );
        }
        for slot in 0..4u16 {
            let base = 0x00B0 + slot * 8;
            for k in 0..7u16 {
                assert_eq!(
                    dst.ram[ram_at(base + k)],
                    src.ram[ram_at(base + k)],
                    "Mellow 槽 {slot} +{k} 往返不一致"
                );
            }
        }
        assert_eq!(dst.ram[ram_at(0x0096)], 0xAA, "写了两侧 $0096");
        for a in [
            0x00B7u16, 0x00BF, 0x00C7, 0x00CF, 0x00D0, 0x00D8, 0x00E0, 0x00E8, 0x00EE, 0x00F0,
            0x00FB,
        ] {
            assert_eq!(dst.ram[ram_at(a)], 0xBB, "敌域写了非归属字节 $00{a:02X}");
        }
        assert_eq!(dst.ram[ram_at(0x01D0)], 0xF0, "写了 6502 栈 $01D0");

        assert_eq!(enemies.cannon_index, 0x80);
        assert_eq!(enemies.mother_brain_state.status, 0x81);
        assert_eq!(enemies.mother_brain_state.flash_delay, 0x88);
        assert_eq!(enemies.skree_projectiles[0].die_delay, 0x89);
        assert_eq!(enemies.skree_projectiles[2].y, 0x92);
        assert_eq!(enemies.mellows[0].status, 0x20);
        assert_eq!(enemies.mellows[3].is_hit, 0x20 + 24 + 6);
    }


    /// World 199 B + 房间缓冲 2 KB 装载/投影最小闭环：from_nes 读入的字节经 write_nes
    /// 写回后逐字节相等，面外哨兵不被覆盖。
    #[test]
    fn world_roundtrip_is_byte_exact_and_touches_only_owned_faces() {
        let mut img = NesImage::default();
        img.ram[ram_at(0x0317) - 1] = 0xAA;
        img.ram[ram_at(0x0317) + 185] = 0xBB;
        img.wram[0x800] = 0xDD;
        for i in 0..185u16 {
            img.ram[ram_at(0x0317 + i)] = (i as u8).wrapping_mul(3).wrapping_add(7);
        }
        for i in 0..0x800u16 {
            img.wram[wram_at(0x6000 + i)] = (i as u8).wrapping_mul(5).wrapping_add(11);
        }
        img.ram[ram_at(0x0049)] = 0x42;
        img.ram[ram_at(0x004F)] = 0x10;
        img.ram[ram_at(0x0050)] = 0x20;
        img.ram[ram_at(0x0051)] = 0x30;
        img.ram[ram_at(0x0052)] = 0x40;
        img.ram[ram_at(0x00FC)] = 0x50;
        img.ram[ram_at(0x00FD)] = 0x60;
        img.ram[ram_at(0x0091)] = 0x71;
        img.ram[ram_at(0x00FA)] = 0x72;
        img.ram[ram_at(0x0033)] = 0x01;
        img.ram[ram_at(0x0037)] = 0x34;
        img.ram[ram_at(0x0038)] = 0x12;
        img.ram[ram_at(0x0039)] = 0x78;
        img.ram[ram_at(0x003A)] = 0x56;

        let w = World::from_nes(&img);
        let mut dst = NesImage::default();
        dst.ram[ram_at(0x00FB)] = 0x9A;
        dst.ram[ram_at(0x01D0)] = 0x9B;
        w.write_nes(&mut dst);

        assert_eq!(dst.ram[ram_at(0x0317)..ram_at(0x0317) + 185], img.ram[ram_at(0x0317)..ram_at(0x0317) + 185], "write_nes 对象池尾部投影不一致");
        assert_eq!(dst.wram[wram_at(0x6000)..wram_at(0x6000) + 0x800], img.wram[wram_at(0x6000)..wram_at(0x6000) + 0x800], "write_nes 房间缓冲投影不一致");
        assert_eq!(dst.ram[ram_at(0x0049)], 0x42, "write_nes scroll_dir 投影不一致");
        assert_eq!(dst.ram[ram_at(0x004F)], 0x10, "write_nes map_pos_y 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0050)], 0x20, "write_nes map_pos_x 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0051)], 0x30, "write_nes samus_scr_x 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0052)], 0x40, "write_nes samus_scr_y 投影不一致");
        assert_eq!(dst.ram[ram_at(0x00FC)], 0x50, "write_nes camera_fc 投影不一致");
        assert_eq!(dst.ram[ram_at(0x00FD)], 0x60, "write_nes camera_fd 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0091)], 0x71, "write_nes door_palette_change_dir 投影不一致");
        assert_eq!(dst.ram[ram_at(0x00FA)], 0x72, "write_nes mirror_ctrl 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0033)], 0x01, "write_nes room_number 投影不一致");
        assert_eq!(u16::from_le_bytes([dst.ram[ram_at(0x0037)], dst.ram[ram_at(0x0038)]]), 0x1234, "write_nes work_ptr 投影不一致");
        assert_eq!(u16::from_le_bytes([dst.ram[ram_at(0x0039)], dst.ram[ram_at(0x003A)]]), 0x5678, "write_nes room_ptr 投影不一致");

        assert_eq!(dst.ram[ram_at(0x00FB)], 0x9A, "write_nes 写入了零访问排除字节 $00FB");
        assert_eq!(dst.ram[ram_at(0x01D0)], 0x9B, "write_nes 写入了 6502 栈 $01D0");
        assert_eq!(dst.ram[ram_at(0x0317) - 1], 0, "哨兵前字节未被写");
        assert_eq!(dst.ram[ram_at(0x0317) + 185], 0, "哨兵后字节未被写");
        assert_eq!(dst.wram[0x800], 0, "WRAM哨兵后字节未被写");
    }

    /// Title 12 个语义活跃字节（`$00BC-$00BD/$00BF/$00C0-$00C4/$00C6-$00C8/$00D8`）
    /// 装载/投影往返；只写保留字节（$B7/$CF/$D0-$D7/$D9-$DF/$F0）与排除字节哨兵不被写。
    #[test]
    fn title_roundtrip_is_byte_exact_and_touches_only_owned_bytes() {
        const OWNED: [u16; 12] = [
            0x00BC, 0x00BD, 0x00BF, 0x00C0, 0x00C1, 0x00C2, 0x00C3, 0x00C4, 0x00C6, 0x00C7,
            0x00C8, 0x00D8,
        ];
        let mut src = NesImage::default();
        for (i, a) in OWNED.iter().enumerate() {
            src.ram[ram_at(*a)] = 0x40 + i as u8;
        }
        let t = Title::from_nes(&src);
        let mut dst = NesImage::default();
        // 只写保留字节与排除字节的哨兵
        for a in [0x00B7u16, 0x00CF, 0x00D0, 0x00D1, 0x00D2, 0x00D3, 0x00D4, 0x00D5, 0x00D6, 0x00D7, 0x00D9, 0x00DF, 0x00E0, 0x00E8, 0x00EE, 0x00F0, 0x00FB] {
            dst.ram[ram_at(a)] = 0xA5;
        }
        dst.ram[ram_at(0x01D0)] = 0x5A;
        t.write_nes(&mut dst);
        for (i, a) in OWNED.iter().enumerate() {
            assert_eq!(dst.ram[ram_at(*a)], 0x40 + i as u8, "Title $00{a:02X} 往返不一致");
        }
        for a in [0x00B7u16, 0x00CF, 0x00D0, 0x00D1, 0x00D2, 0x00D3, 0x00D4, 0x00D5, 0x00D6, 0x00D7, 0x00D9, 0x00DF, 0x00E0, 0x00E8, 0x00EE, 0x00F0, 0x00FB] {
            assert_eq!(dst.ram[ram_at(a)], 0xA5, "Title 写了非归属字节 $00{a:02X}");
        }
        assert_eq!(dst.ram[ram_at(0x01D0)], 0x5A, "Title 写了 6502 栈 $01D0");
    }

    /// Render 2 个语义字节（`$00FE`/`$00FF` 下一 vblank 提交值）装载/投影往返，面外哨兵不动。
    #[test]
    fn render_staged_registers_roundtrip_is_byte_exact_and_touches_only_owned_bytes() {
        let mut src = NesImage::default();
        src.ram[ram_at(0x00FE)] = 0x1E;
        src.ram[ram_at(0x00FF)] = 0x88;
        let mut r = RenderState::default();
        r.load_staged_registers(&src);
        assert_eq!(r.staged_mask, 0x1E);
        assert_eq!(r.staged_ctrl, 0x88);
        let mut dst = NesImage::default();
        dst.ram[ram_at(0x00FD)] = 0xAA;
        dst.ram[ram_at(0x00F1)] = 0xBB;
        dst.ram[ram_at(0x01D0)] = 0xCC;
        r.write_staged_registers(&mut dst);
        assert_eq!(dst.ram[ram_at(0x00FE)], 0x1E);
        assert_eq!(dst.ram[ram_at(0x00FF)], 0x88);
        assert_eq!(dst.ram[ram_at(0x00FD)], 0xAA);
        assert_eq!(dst.ram[ram_at(0x00F1)], 0xBB);
        assert_eq!(dst.ram[ram_at(0x01D0)], 0xCC);
    }

    /// Samus 1 B（`$0092` MetroidOnSamus）装载/投影往返，邻字节哨兵不动。
    #[test]
    fn samus_metroid_on_samus_roundtrip_is_byte_exact_and_touches_only_owned_bytes() {
        let mut src = NesImage::default();
        src.ram[ram_at(0x0092)] = 0x5A;
        let mut s = SamusState::default();
        s.load_metroid_on_samus(&src);
        assert_eq!(s.metroid_on_samus(), 0x5A);
        let mut dst = NesImage::default();
        dst.ram[ram_at(0x0091)] = 0xAA;
        dst.ram[ram_at(0x0093)] = 0xBB;
        dst.ram[ram_at(0x01D0)] = 0xCC;
        s.write_metroid_on_samus(&mut dst);
        assert_eq!(dst.ram[ram_at(0x0092)], 0x5A);
        assert_eq!(dst.ram[ram_at(0x0091)], 0xAA);
        assert_eq!(dst.ram[ram_at(0x0093)], 0xBB);
        assert_eq!(dst.ram[ram_at(0x01D0)], 0xCC);
    }

    #[test]
    fn room_ram_bytes_use_rom_order() {
        // asm `RoomRAMWorkPtr dw ;$37` / `RoomRAMPtr dw ;$39`：小端（低字节在低地址），
        // 与 world/room_ram.rs::work_ptr/room_ptr 的 from_le_bytes 一致。
        let mut img = NesImage::default();
        img.ram[ram_at(0x0037)] = 0x34;
        img.ram[ram_at(0x0038)] = 0x12;
        img.ram[ram_at(0x0039)] = 0x78;
        img.ram[ram_at(0x003A)] = 0x56;
        let w = World::from_nes(&img);
        assert_eq!(w.work_ptr, 0x1234);
        assert_eq!(w.room_ptr, 0x5678);

        let mut dst = NesImage::default();
        let w2 = World {
            work_ptr: 0x6412,
            room_ptr: 0x6000,
            ..World::default()
        };
        w2.write_nes(&mut dst);
        assert_eq!(dst.ram[ram_at(0x0037)], 0x12);
        assert_eq!(dst.ram[ram_at(0x0038)], 0x64);
        assert_eq!(dst.ram[ram_at(0x0039)], 0x00);
        assert_eq!(dst.ram[ram_at(0x003A)], 0x60);
    }

    /// `$0099` 三义与 `$009A` 二义共用一份存储：访问器读写必须落在同一个字节上，
    /// 且经 `Enemies::from_nes`/`write_nes` 往返保持（`prg3_tourian.asm:1206` 写 0、`:1238` 直接 inc）。
    #[test]
    fn mother_brain_state_multiview_accessors_share_the_same_byte() {
        let mut s = MotherBrainState::default();
        s.set_death_string_id(0x11);
        assert_eq!(s.qty_hits, 0x11, "写 DeathStringID 必须落在 $0099 存储");
        assert_eq!(s.time_bomb_counter(), 0x11, "$0099 三义读同一存储");
        s.set_time_bomb_counter(0x22);
        assert_eq!(s.death_string_id(), 0x22);
        s.set_death_instr_id(0x33);
        assert_eq!(s.brain_delay, 0x33, "写 DeathInstrID 必须落在 $009A 存储");
        assert_eq!(s.death_instr_id(), 0x33);

        let mut img = NesImage::default();
        img.ram[ram_at(0x0099)] = 0x07;
        img.ram[ram_at(0x009A)] = 0x80;
        let enemies = Enemies::from_nes(&img);
        assert_eq!(enemies.mother_brain_state.death_string_id(), 0x07);
        assert_eq!(enemies.mother_brain_state.time_bomb_counter(), 0x07);
        assert_eq!(enemies.mother_brain_state.death_instr_id(), 0x80);
        let mut dst = NesImage::default();
        enemies.write_nes(&mut dst);
        assert_eq!(dst.ram[ram_at(0x0099)], 0x07);
        assert_eq!(dst.ram[ram_at(0x009A)], 0x80);
    }

    /// 批次 1 阶段 B：`Manager` 的字节面路由（read/write_ram、read/write_wram）对敌域
    /// 以实体字段为真相——RAM `$0400-$04FF`、WRAM `$6AF4-$6BF3`、零页 53 B 都不再落 storage。
    #[test]
    fn manager_routing_reaches_entity_fields_for_enemy_domain() {
        let mut mem = crate::state::Manager::default();

        // RAM 面：槽 0 y / 爆散槽 0 y。
        mem.write_ram(0x0400, 0x21);
        assert_eq!(mem.enemies.slots[0].ram.y, 0x21);
        assert_eq!(mem.ram()[0x0400], 0, "storage 不再保存敌域 RAM 真相");
        assert_eq!(mem.read_ram(0x0400), 0x21);
        mem.write_ram(0x04C0, 0x33);
        assert_eq!(mem.enemies.explosions[0].ram.y, 0x33);
        assert_eq!(mem.read_ram(0x04C0), 0x33);

        // WRAM 面：槽 0 status 走 EnemyStatus 取值域。
        mem.write_wram(0x6AF4, 0x05);
        assert_eq!(
            mem.enemies.slots[0].wram.status,
            crate::enemy::state::EnemyStatus::from_byte(0x05)
        );
        assert_eq!(mem.wram()[0x0AF4], 0, "storage 不再保存敌域 WRAM 真相");
        assert_eq!(mem.read_wram(0x6AF4), 0x05);

        // 零页语义状态：CannonIndex / Skree / Mellow。
        mem.write_ram(0x0097, 0x07);
        assert_eq!(mem.enemies.cannon_index, 0x07);
        assert_eq!(mem.read_ram(0x0097), 0x07);
        mem.write_ram(0x00A0, 0x09);
        assert_eq!(mem.enemies.skree_projectiles[0].die_delay, 0x09);
        assert_eq!(mem.read_ram(0x00A0), 0x09);
        mem.write_ram(0x00B0, 0x0B);
        assert_eq!(mem.enemies.mellows[0].status, 0x0B);
        assert_eq!(mem.read_ram(0x00B0), 0x0B);

        // 每槽 +7 是 asm `unused`（不建模）：留在字节面，路由不接管。
        mem.write_ram(0x00B7, 0x7F);
        assert_eq!(mem.ram()[0x00B7], 0x7F);
        assert_eq!(mem.read_ram(0x00B7), 0x7F);
    }
}