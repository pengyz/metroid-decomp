//! 敌域实体：**持有自己的内存**（NES 字节布局只在装载/投影边界出现）。
//!
//! 方案：`docs/design/entity-owned-memory-plan.md` §2.1.2 / §3.2 批次 1。
//!
//! 【真实布局（A 级）】`refs/m1disasm/SRC/constants_ram.asm:963-978` 的 RAM 槽池
//! （`.enum $0400`）与 `:1294-1298` 的 WRAM 槽池（`instanceof EnExtra`）：
//!
//! | 面 | 地址 | 槽 × 长 | 语义 |
//! |---|---|---|---|
//! | RAM | `$0400-$045F` | 6 × 16 B | `Ens` |
//! | RAM | `$0460-$04BF` | 6 × 16 B | `EnProjectiles` |
//! | RAM | `$04C0-$04DF` | 4 × 8 B | `EnExplosions` |
//! | RAM | `$04E0-$04EF` | 1 × 16 B | `EnMotherBrain` |
//! | RAM | `$04F0-$04FF` | 1 × 16 B | `EnMellowHandler` |
//! | WRAM | `$6AF4-$6B53` | 6 × 16 B | `EnsExtra` |
//! | WRAM | `$6B54-$6BB3` | 6 × 16 B | `EnProjectilesExtra` |
//! | WRAM | `$6BB4-$6BD3` | 4 × 8 B | `EnExplosionsExtra` |
//! | WRAM | `$6BD4-$6BE3` | 1 × 16 B | `EnMotherBrainExtra` |
//! | WRAM | `$6BE4-$6BF3` | 1 × 16 B | `EnMellowHandlerExtra` |
//!
//! 地址锚：`refs/m1disasm/out/M1_NES_NTSC.sym`（`EnsExtra.0 = $6AF4` :12485、
//! `EnProjectilesExtra` :12588、`EnExplosionsExtra` :12691、`EnMotherBrainExtra` :12728）。
//! 12 个 `En` 槽（Ens 6 + EnProjectiles 6）的 WRAM 面连续且步长同为 16 B，故可用
//! `$6AF4 + slot*16` 一条式子（slot 0..11）——与 `state.rs` 现行投影一致。
//!
//! 【为什么拆成两个结构体】`Enemy` 同时拥有 RAM 面与 WRAM 面（v3.1 R2 裁定 A），
//! 但两个面的字段集不同（`EnExtra` 有 `type`/`jumpDsplcmnt`，`En` 有 `health`/
//! `weaponAction`）。用 `ram`/`wram` 两个具名子结构显式分开，避免 30 个平铺字段里
//! 分不清哪个字节属于哪一面。

use crate::enemy::state::EnemyStatus;
use crate::memmap::storage::NesImage;

// ─────────────────────────────── 地址常量（只活在本边界） ───────────────────────────────

/// RAM 面基址（`Ens.0 = $0400`）。
pub const RAM_ENS_BASE: u16 = 0x0400;
/// WRAM 面基址（`EnsExtra.0 = $6AF4`）。
pub const WRAM_ENS_BASE: u16 = 0x6AF4;
/// `En` 槽长（16 B）。
pub const EN_SLOT_LEN: u16 = 16;
/// 敌槽数（`Ens` 6 + `EnProjectiles` 6 = 12）。
pub const EN_SLOT_COUNT: usize = 12;
/// 爆散槽 RAM 基址（`EnExplosions = $04C0`）。
pub const RAM_EXPLOSION_BASE: u16 = 0x04C0;
/// 爆散槽 WRAM 基址（`EnExplosionsExtra = $6BB4`）。
pub const WRAM_EXPLOSION_BASE: u16 = 0x6BB4;
/// 爆散槽长（8 B）。
pub const EXPLOSION_SLOT_LEN: u16 = 8;
/// 爆散槽数。
pub const EXPLOSION_SLOT_COUNT: usize = 4;
/// 母脑 RAM 基址（`EnMotherBrain = $04E0`）。
pub const RAM_MOTHER_BRAIN: u16 = 0x04E0;
/// 母脑 WRAM 基址（`EnMotherBrainExtra = $6BD4`）。
pub const WRAM_MOTHER_BRAIN: u16 = 0x6BD4;
/// Mellow 处理器 RAM 基址（`EnMellowHandler = $04F0`）。
pub const RAM_MELLOW: u16 = 0x04F0;
/// Mellow 处理器 WRAM 基址（`EnMellowHandlerExtra = $6BE4`）。
pub const WRAM_MELLOW: u16 = 0x6BE4;

/// 面跨度（`from_nes`/`write_nes` 覆盖的字节数，用于边界断言）。
pub const RAM_SPAN: u16 = 0x100;
/// WRAM 面跨度（`$6AF4-$6BF3` = 256 B）。
pub const WRAM_SPAN: u16 = 0x100;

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

// ─────────────────────────────── 字段偏移 ───────────────────────────────

/// RAM 面（`En`）字段偏移——与 `enemy/state.rs` 的 `ens` 常量同值。
mod ens_off {
    pub const Y: usize = 0;
    pub const X: usize = 1;
    pub const SPEED_Y: usize = 2;
    pub const SPEED_X: usize = 3;
    pub const IS_HIT: usize = 4;
    pub const DATA05: usize = 5;
    pub const DATA06: usize = 6;
    pub const SPEED_SUBPIXEL_X: usize = 7;
    pub const MOVEMENT_INDEX: usize = 8;
    pub const DELAY: usize = 9;
    pub const DATA0A: usize = 10;
    pub const HEALTH: usize = 11;
    pub const PREV_STATUS: usize = 12;
    pub const DATA0D: usize = 13;
    pub const WEAPON_ACTION: usize = 14;
    pub const SPECIAL_ATTRIBS: usize = 15;
}

/// WRAM 面（`EnExtra`）字段偏移——与 `enemy/state.rs` 的 `ens_extra` 常量同值。
mod ens_extra_off {
    pub const STATUS: usize = 0;
    pub const RADIUS_Y: usize = 1;
    pub const RADIUS_X: usize = 2;
    pub const ANIM_FRAME: usize = 3;
    pub const ANIM_DELAY: usize = 4;
    pub const RESET_ANIM_INDEX: usize = 5;
    pub const ANIM_INDEX: usize = 6;
    pub const HI: usize = 7;
    pub const SUB_PIXEL_Y: usize = 8;
    pub const SUB_PIXEL_X: usize = 9;
    pub const ACCEL_Y: usize = 10;
    pub const ACCEL_X: usize = 11;
    /// +12 = `spare1C`（`constants_ram.asm:137`，asm 标注 Unused，代码无常量）。
    pub const SPARE1C: usize = 12;
    pub const JUMP_DSPLCMNT: usize = 13;
    pub const TYPE: usize = 14;
    pub const DATA1F: usize = 15;
}

// ─────────────────────────────── RAM 面 ───────────────────────────────

/// 敌槽 RAM 面（`En`，16 B）。
///
/// 字段锚：`refs/m1disasm/SRC/constants_ram.asm:963` 起的 `.enum $0400`；
/// 偏移常量与 `enemy/state.rs` 的 `ens` 模块逐字同值（本模块是实体侧的独立声明，
/// 两边各自锚定 asm 结构，不互相引用以免形成循环）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyRam {
    /// +0 房间内 Y（非屏幕坐标）。
    pub y: u8,
    /// +1 房间内 X。
    pub x: u8,
    /// +2 竖速（符号由调用方约定，本层只存字节）。
    pub speed_y: u8,
    /// +3 横速。
    pub speed_x: u8,
    /// +4 被弹命中标记。
    pub is_hit: u8,
    /// +5 asm `data05`（未赋义，原字节往返）。
    pub data05: u8,
    /// +6 **同址三语义**：`chunkyExplosionTimer` / `movementInstrIndex` /
    /// `speedSubPixelY`（`enemy/state.rs:22-26`）。本层不合并命名（一字段三名，
    /// 语义由消费者按语境取用）。
    pub data06: u8,
    /// +7 横速小数。
    pub speed_subpixel_x: u8,
    /// +8 移动指令指针。
    pub movement_index: u8,
    /// +9 延迟计数。
    pub delay: u8,
    /// +10 asm `data0a`（未赋义）。
    pub data0a: u8,
    /// +11 生命值。
    pub health: u8,
    /// +12 上一帧状态。
    pub prev_status: u8,
    /// +13 asm `data0d`（未赋义）。
    pub data0d: u8,
    /// +14 击杀该敌的武器类型（`$040E`）。
    pub weapon_action: u8,
    /// +15 强化/小 boss 标志（bit6/bit7；`$040F`）。
    pub special_attribs: u8,
}

impl EnemyRam {
    /// 从 16 字节槽解码。
    pub fn decode(b: &[u8; 16]) -> Self {
        Self {
            y: b[ens_off::Y],
            x: b[ens_off::X],
            speed_y: b[ens_off::SPEED_Y],
            speed_x: b[ens_off::SPEED_X],
            is_hit: b[ens_off::IS_HIT],
            data05: b[ens_off::DATA05],
            data06: b[ens_off::DATA06],
            speed_subpixel_x: b[ens_off::SPEED_SUBPIXEL_X],
            movement_index: b[ens_off::MOVEMENT_INDEX],
            delay: b[ens_off::DELAY],
            data0a: b[ens_off::DATA0A],
            health: b[ens_off::HEALTH],
            prev_status: b[ens_off::PREV_STATUS],
            data0d: b[ens_off::DATA0D],
            weapon_action: b[ens_off::WEAPON_ACTION],
            special_attribs: b[ens_off::SPECIAL_ATTRIBS],
        }
    }

    /// 编码回 16 字节槽。
    pub fn encode(&self, b: &mut [u8; 16]) {
        b[ens_off::Y] = self.y;
        b[ens_off::X] = self.x;
        b[ens_off::SPEED_Y] = self.speed_y;
        b[ens_off::SPEED_X] = self.speed_x;
        b[ens_off::IS_HIT] = self.is_hit;
        b[ens_off::DATA05] = self.data05;
        b[ens_off::DATA06] = self.data06;
        b[ens_off::SPEED_SUBPIXEL_X] = self.speed_subpixel_x;
        b[ens_off::MOVEMENT_INDEX] = self.movement_index;
        b[ens_off::DELAY] = self.delay;
        b[ens_off::DATA0A] = self.data0a;
        b[ens_off::HEALTH] = self.health;
        b[ens_off::PREV_STATUS] = self.prev_status;
        b[ens_off::DATA0D] = self.data0d;
        b[ens_off::WEAPON_ACTION] = self.weapon_action;
        b[ens_off::SPECIAL_ATTRIBS] = self.special_attribs;
    }
}

// ─────────────────────────────── WRAM 面 ───────────────────────────────

/// 敌槽 WRAM 面（`EnExtra`，16 B）。
///
/// 字段锚：`refs/m1disasm/SRC/constants_ram.asm:125-152` 的 `.struct EnExtra`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyWram {
    /// +0 状态（`$00`=空槽 / `$04`=冻结；复用 `enemy::state::EnemyStatus`）。
    pub status: EnemyStatus,
    /// +1 判定盒上半高。
    pub radius_y: u8,
    /// +2 判定盒半宽。
    pub radius_x: u8,
    /// +3 当前动画帧。
    pub anim_frame: u8,
    /// +4 帧内倒计时。
    pub anim_delay: u8,
    /// +5 回卷目标。
    pub reset_anim_index: u8,
    /// +6 当前动画索引。
    pub anim_index: u8,
    /// +7 名称表号（`$00`=NT0 / `$01`=NT3）。
    pub hi: u8,
    /// +8 竖速小数。
    pub sub_pixel_y: u8,
    /// +9 横速小数。
    pub sub_pixel_x: u8,
    /// +10 竖加速。
    pub accel_y: u8,
    /// +11 横加速。
    pub accel_x: u8,
    /// +12 asm `spare1C`（Unused，原字节往返、不赋义）。
    pub spare1c: u8,
    /// +13 跳跃位移（Skree 跳跃倒数）。
    pub jump_dsplcmnt: u8,
    /// +14 敌类型（敌数据表索引）。
    pub enemy_type: u8,
    /// +15 位移/失败行为选择位（见 asm 注释）。
    pub data1f: u8,
}

impl EnemyWram {
    /// 从 16 字节槽解码。
    pub fn decode(b: &[u8; 16]) -> Self {
        Self {
            status: EnemyStatus::from_byte(b[ens_extra_off::STATUS]),
            radius_y: b[ens_extra_off::RADIUS_Y],
            radius_x: b[ens_extra_off::RADIUS_X],
            anim_frame: b[ens_extra_off::ANIM_FRAME],
            anim_delay: b[ens_extra_off::ANIM_DELAY],
            reset_anim_index: b[ens_extra_off::RESET_ANIM_INDEX],
            anim_index: b[ens_extra_off::ANIM_INDEX],
            hi: b[ens_extra_off::HI],
            sub_pixel_y: b[ens_extra_off::SUB_PIXEL_Y],
            sub_pixel_x: b[ens_extra_off::SUB_PIXEL_X],
            accel_y: b[ens_extra_off::ACCEL_Y],
            accel_x: b[ens_extra_off::ACCEL_X],
            spare1c: b[ens_extra_off::SPARE1C],
            jump_dsplcmnt: b[ens_extra_off::JUMP_DSPLCMNT],
            enemy_type: b[ens_extra_off::TYPE],
            data1f: b[ens_extra_off::DATA1F],
        }
    }

    /// 编码回 16 字节槽。
    pub fn encode(&self, b: &mut [u8; 16]) {
        b[ens_extra_off::STATUS] = self.status.to_byte();
        b[ens_extra_off::RADIUS_Y] = self.radius_y;
        b[ens_extra_off::RADIUS_X] = self.radius_x;
        b[ens_extra_off::ANIM_FRAME] = self.anim_frame;
        b[ens_extra_off::ANIM_DELAY] = self.anim_delay;
        b[ens_extra_off::RESET_ANIM_INDEX] = self.reset_anim_index;
        b[ens_extra_off::ANIM_INDEX] = self.anim_index;
        b[ens_extra_off::HI] = self.hi;
        b[ens_extra_off::SUB_PIXEL_Y] = self.sub_pixel_y;
        b[ens_extra_off::SUB_PIXEL_X] = self.sub_pixel_x;
        b[ens_extra_off::ACCEL_Y] = self.accel_y;
        b[ens_extra_off::ACCEL_X] = self.accel_x;
        b[ens_extra_off::SPARE1C] = self.spare1c;
        b[ens_extra_off::JUMP_DSPLCMNT] = self.jump_dsplcmnt;
        b[ens_extra_off::TYPE] = self.enemy_type;
        b[ens_extra_off::DATA1F] = self.data1f;
    }
}

// ─────────────────────────────── 敌槽 / 爆散 ───────────────────────────────

/// 单个敌槽：**RAM 面 + WRAM 面**（v3.1 R2 裁定 A，32 B）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enemy {
    /// RAM 面 `$0400+i*16`（`En`，16 B）。
    pub ram: EnemyRam,
    /// WRAM 面 `$6AF4+i*16`（`EnExtra`，16 B）。
    pub wram: EnemyWram,
}

impl Enemy {
    /// 装载：从 RAM 面与 WRAM 面各读 16 B。
    pub fn from_nes(img: &NesImage, ram_base: u16, wram_base: u16) -> Self {
        let mut ram = [0u8; 16];
        let mut wram = [0u8; 16];
        ram.copy_from_slice(&img.ram[ram_at(ram_base)..ram_at(ram_base) + 16]);
        wram.copy_from_slice(&img.wram[wram_at(wram_base)..wram_at(wram_base) + 16]);
        Self {
            ram: EnemyRam::decode(&ram),
            wram: EnemyWram::decode(&wram),
        }
    }

    /// 投影：把两个面各写回 16 B。
    pub fn write_nes(&self, dst: &mut NesImage, ram_base: u16, wram_base: u16) {
        let at = ram_at(ram_base);
        self.ram.encode(
            (&mut dst.ram[at..at + 16])
                .try_into()
                .expect("16 B 槽切片"),
        );
        let wat = wram_at(wram_base);
        self.wram.encode(
            (&mut dst.wram[wat..wat + 16])
                .try_into()
                .expect("16 B 槽切片"),
        );
    }
}

/// 爆散槽 RAM 面（`EnExplosion`，8 B）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExplosionRam {
    /// +0 房间内 Y。
    pub y: u8,
    /// +1 房间内 X。
    pub x: u8,
    /// +2..5 asm `unused ds 3`（原字节往返、不赋义）。
    pub unused: [u8; 3],
    /// +5 bit1 = `IsObjectVisible`。
    pub data05: u8,
    /// +6 当前爆散结束倒计时。
    pub delay: u8,
    /// +7 剩余爆散数。
    pub quantity: u8,
}

impl ExplosionRam {
    /// 从 8 字节槽解码。
    pub fn decode(b: &[u8; 8]) -> Self {
        Self {
            y: b[0],
            x: b[1],
            unused: [b[2], b[3], b[4]],
            data05: b[5],
            delay: b[6],
            quantity: b[7],
        }
    }

    /// 编码回 8 字节槽。
    pub fn encode(&self, b: &mut [u8; 8]) {
        b[0] = self.y;
        b[1] = self.x;
        b[2..5].copy_from_slice(&self.unused);
        b[5] = self.data05;
        b[6] = self.delay;
        b[7] = self.quantity;
    }
}

/// 爆散槽 WRAM 面（`EnExplosionExtra`，8 B——只有前 7 个语义字段 + hi）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExplosionWram {
    /// +0 状态。
    pub status: EnemyStatus,
    /// +1 判定盒上半高。
    pub radius_y: u8,
    /// +2 判定盒半宽。
    pub radius_x: u8,
    /// +3 当前动画帧。
    pub anim_frame: u8,
    /// +4 帧内倒计时。
    pub anim_delay: u8,
    /// +5 回卷目标。
    pub reset_anim_index: u8,
    /// +6 当前动画索引。
    pub anim_index: u8,
    /// +7 名称表号。
    pub hi: u8,
}

impl ExplosionWram {
    /// 从 8 字节槽解码。
    pub fn decode(b: &[u8; 8]) -> Self {
        Self {
            status: EnemyStatus::from_byte(b[0]),
            radius_y: b[1],
            radius_x: b[2],
            anim_frame: b[3],
            anim_delay: b[4],
            reset_anim_index: b[5],
            anim_index: b[6],
            hi: b[7],
        }
    }

    /// 编码回 8 字节槽。
    pub fn encode(&self, b: &mut [u8; 8]) {
        b[0] = self.status.to_byte();
        b[1] = self.radius_y;
        b[2] = self.radius_x;
        b[3] = self.anim_frame;
        b[4] = self.anim_delay;
        b[5] = self.reset_anim_index;
        b[6] = self.anim_index;
        b[7] = self.hi;
    }
}

/// 单个爆散槽：RAM 面 + WRAM 面（各 8 B）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Explosion {
    /// RAM 面 `$04C0+i*8`。
    pub ram: ExplosionRam,
    /// WRAM 面 `$6BB4+i*8`。
    pub wram: ExplosionWram,
}

impl Explosion {
    /// 装载。
    pub fn from_nes(img: &NesImage, ram_base: u16, wram_base: u16) -> Self {
        let mut ram = [0u8; 8];
        let mut wram = [0u8; 8];
        ram.copy_from_slice(&img.ram[ram_at(ram_base)..ram_at(ram_base) + 8]);
        wram.copy_from_slice(&img.wram[wram_at(wram_base)..wram_at(wram_base) + 8]);
        Self {
            ram: ExplosionRam::decode(&ram),
            wram: ExplosionWram::decode(&wram),
        }
    }

    /// 投影。
    pub fn write_nes(&self, dst: &mut NesImage, ram_base: u16, wram_base: u16) {
        let at = ram_at(ram_base);
        self.ram
            .encode((&mut dst.ram[at..at + 8]).try_into().expect("8 B 槽切片"));
        let wat = wram_at(wram_base);
        self.wram
            .encode((&mut dst.wram[wat..wat + 8]).try_into().expect("8 B 槽切片"));
    }
}

// ─────────────────────────────── 敌域聚合 ───────────────────────────────

/// 敌域（`Ens`/`EnProjectiles`/`EnExplosions`/`EnMotherBrain`/`EnMellowHandler`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enemies {
    /// 12 个 `En` 槽（0..5 = `Ens`，6..11 = `EnProjectiles`）。
    pub slots: [Enemy; EN_SLOT_COUNT],
    /// 4 个爆散槽。
    pub explosions: [Explosion; EXPLOSION_SLOT_COUNT],
    /// Mother Brain 槽（RAM `$04E0` + WRAM `$6BD4`）。
    pub mother_brain: Enemy,
    /// Mellow 处理器槽（RAM `$04F0` + WRAM `$6BE4`）。
    pub mellow: Enemy,
}

impl Enemies {
    /// 本实体在 350 B 归属分母里拥有的字节：CannonIndex `$0097`（1 B）、
    /// MotherBrainStatus…FlashDelay `$0098-$009F`（8 B）、SkreeProjectiles `$00A0-$00AF`（16 B），
    /// 共 25 B（spec §9 Q1/Q5）。RAM 面其余字节（`$0400-$04FF`）是另一张图（nes_map Owner）。
    pub const SPANS: &'static [(u16, u16)] = &[(0x0097, 1), (0x0098, 8), (0x00A0, 16)];

    /// 装载整个敌域（RAM 256 B + WRAM 256 B）。
    pub fn from_nes(img: &NesImage) -> Self {
        let mut slots = [Enemy::default(); EN_SLOT_COUNT];
        for (i, slot) in slots.iter_mut().enumerate() {
            let off = (i as u16) * EN_SLOT_LEN;
            *slot = Enemy::from_nes(img, RAM_ENS_BASE + off, WRAM_ENS_BASE + off);
        }
        let mut explosions = [Explosion::default(); EXPLOSION_SLOT_COUNT];
        for (i, slot) in explosions.iter_mut().enumerate() {
            let off = (i as u16) * EXPLOSION_SLOT_LEN;
            *slot = Explosion::from_nes(img, RAM_EXPLOSION_BASE + off, WRAM_EXPLOSION_BASE + off);
        }
        Self {
            slots,
            explosions,
            mother_brain: Enemy::from_nes(img, RAM_MOTHER_BRAIN, WRAM_MOTHER_BRAIN),
            mellow: Enemy::from_nes(img, RAM_MELLOW, WRAM_MELLOW),
        }
    }

    /// 投影整个敌域（只写 RAM 256 B + WRAM 256 B，面外字节不动）。
    pub fn write_nes(&self, dst: &mut NesImage) {
        for (i, slot) in self.slots.iter().enumerate() {
            let off = (i as u16) * EN_SLOT_LEN;
            slot.write_nes(dst, RAM_ENS_BASE + off, WRAM_ENS_BASE + off);
        }
        for (i, slot) in self.explosions.iter().enumerate() {
            let off = (i as u16) * EXPLOSION_SLOT_LEN;
            slot.write_nes(dst, RAM_EXPLOSION_BASE + off, WRAM_EXPLOSION_BASE + off);
        }
        self.mother_brain
            .write_nes(dst, RAM_MOTHER_BRAIN, WRAM_MOTHER_BRAIN);
        self.mellow.write_nes(dst, RAM_MELLOW, WRAM_MELLOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 造一张只填敌域两个面、其余字节全 0 的镜像。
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
        // 面外哨兵：RAM 面之前（$03FF）与之后（$0500）、WRAM 面之前（$6AF3）与之后（$6BF4）。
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
        // 面外哨兵未被覆盖。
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
        for i in 0..EN_SLOT_COUNT {
            mark(RAM_ENS_BASE + (i as u16) * EN_SLOT_LEN, EN_SLOT_LEN, "En");
        }
        for i in 0..EXPLOSION_SLOT_COUNT {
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
        // 哨兵：把槽 3 的 +12 写成 0x5A。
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
    /// 步长公式必须让 slot 6 恰好落在 EnProjectilesExtra 起点。
    #[test]
    fn projectile_wram_face_starts_at_independent_table_base() {
        // A 级：refs/m1disasm/out/M1_NES_NTSC.sym:12588 EnProjectilesExtra
        const EN_PROJECTILES_EXTRA: u16 = 0x6B54;
        let slot6 = WRAM_ENS_BASE + 6 * EN_SLOT_LEN;
        assert_eq!(
            slot6, EN_PROJECTILES_EXTRA,
            "slot 6 的 WRAM 面必须落在 EnProjectilesExtra 起点"
        );
        // 两表连续、步长同为 16 B ⇒ 12 槽公式恰好覆盖两张表。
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
        for i in 0..EN_SLOT_COUNT {
            mark(WRAM_ENS_BASE + (i as u16) * EN_SLOT_LEN, EN_SLOT_LEN);
        }
        for i in 0..EXPLOSION_SLOT_COUNT {
            mark(
                WRAM_EXPLOSION_BASE + (i as u16) * EXPLOSION_SLOT_LEN,
                EXPLOSION_SLOT_LEN,
            );
        }
        mark(WRAM_MOTHER_BRAIN, EN_SLOT_LEN);
        mark(WRAM_MELLOW, EN_SLOT_LEN);
        assert!(used.iter().all(|&u| u), "WRAM 面 256 B 未被槽集完整覆盖");
    }
}
