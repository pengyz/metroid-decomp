//! 世界域实体：`World`（对象池尾部 / 房间缓冲 / 滚动与房间 RAM 字段）。
//!
//! 方案：`docs/design/entity-owned-memory-plan.md` §2.4（v3.5：258 B 语义实体，World 199 B）
//! 与 §3.2 批次 2。
//!
//! 【真实布局（A 级）】`refs/m1disasm/SRC/constants_ram.asm:855-900`：
//! `$0300-$03FF` 是 16 个 16 B 的 `Object` 槽（`Objects instanceof Object $10`），
//! 其中 slot 0-1 归 Samus（`Samus` + `Object0310`）、slot D-F 归 `SamusProjectiles`；
//! 本模块持有 `$0317-$03CF`（slot 1 尾部 9 B + slot 2..C）共 185 B。
//! 房间缓冲 `$6000-$67FF`（2 KB）在 WRAM，布局见 `world/room_ram.rs:17-30`。

use crate::memmap::storage::NesImage;

/// 对象池尾部在 RAM 的基址（`$0317` = `Object0310` 的 `data07` 偏移）。
pub const POOL_TAIL_BASE: u16 = 0x0317;
/// 对象池尾部字节数（`$0317-$03CF`）。
pub const POOL_TAIL_LEN: u16 = 185;
/// 房间缓冲在 WRAM 的基址。
pub const ROOM_BUFFER_BASE: u16 = 0x6000;
/// 房间缓冲字节数（2 KB）。
pub const ROOM_BUFFER_LEN: usize = 0x800;

/// RAM 2KB 镜像里的起始下标（`$0317 & 0x7FF`）。
#[inline]
pub(crate) fn ram_at(addr: u16) -> usize {
    usize::from(addr & 0x7FF)
}

/// WRAM（`$6000-$7FFF`）里的起始下标。
#[inline]
pub(crate) fn wram_at(addr: u16) -> usize {
    usize::from(addr - 0x6000)
}

// ─────────────────────────────── Object 槽（16 B） ───────────────────────────────

/// 单个 `Object` 槽的字段布局（`refs/m1disasm/SRC/constants_ram.asm:217-245`）。
/// 与 `world/object.rs` 的 `obj` 偏移常量逐字同值（两边各自锚定 asm，不互相引用）。
mod object_off {
    pub const STATUS: usize = 0x00;
    pub const RADIUS_Y: usize = 0x01;
    pub const RADIUS_X: usize = 0x02;
    pub const ANIM_FRAME: usize = 0x03;
    pub const ANIM_DELAY: usize = 0x04;
    pub const ANIM_RESET: usize = 0x05;
    pub const ANIM_INDEX: usize = 0x06;
    pub const DATA07: usize = 0x07;
    pub const SPEED_Y: usize = 0x08;
    pub const SPEED_X: usize = 0x09;
    pub const IS_HIT: usize = 0x0A;
    pub const ON_SCREEN: usize = 0x0B;
    pub const HI: usize = 0x0C;
    pub const Y: usize = 0x0D;
    pub const X: usize = 0x0E;
    pub const DATA0F: usize = 0x0F;
}

/// 对象槽（`Object`，16 B）——门 / 道具台 / 雕像 / 电梯等的活状态。
///
/// 同址多义按 asm 原样保留、不美化：`data07` 在门槽是 `DoorType`（`Samus.data07` 则是
/// `SamusOnElevator`）；`data0f` 在门槽是 `DoorHitPoints`、炸弹槽是引信计数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoolObject {
    /// +0 状态。
    pub status: u8,
    /// +1 判定盒半高（门槽同址多义为 `DoorHitPoints`）。
    pub radius_y: u8,
    /// +2 判定盒半宽。
    pub radius_x: u8,
    /// +3 当前动画帧。
    pub anim_frame: u8,
    /// +4 帧内倒计时。
    pub anim_delay: u8,
    /// +5 回卷目标。
    pub anim_reset_index: u8,
    /// +6 当前动画索引。
    pub anim_index: u8,
    /// +7 `data07`（门槽 = `DoorType`）。
    pub data07: u8,
    /// +8 竖速（`speedY`，i8）。
    pub speed_y: i8,
    /// +9 横速（`speedX`，i8）。
    pub speed_x: i8,
    /// +A 被弹命中标记。
    pub is_hit: u8,
    /// +B 已上屏标记。
    pub on_screen: u8,
    /// +C 名称表号高位 / 目标名表。
    pub hi: u8,
    /// +D 房间内 Y。
    pub y: u8,
    /// +E 房间内 X。
    pub x: u8,
    /// +F `data0F`（门槽 = `DoorHitPoints`；炸弹槽 = 引信计数）。
    pub data0f: u8,
}

impl PoolObject {
    /// 从 16 字节槽解码。
    pub fn decode(b: &[u8; 16]) -> Self {
        Self {
            status: b[object_off::STATUS],
            radius_y: b[object_off::RADIUS_Y],
            radius_x: b[object_off::RADIUS_X],
            anim_frame: b[object_off::ANIM_FRAME],
            anim_delay: b[object_off::ANIM_DELAY],
            anim_reset_index: b[object_off::ANIM_RESET],
            anim_index: b[object_off::ANIM_INDEX],
            data07: b[object_off::DATA07],
            speed_y: b[object_off::SPEED_Y] as i8,
            speed_x: b[object_off::SPEED_X] as i8,
            is_hit: b[object_off::IS_HIT],
            on_screen: b[object_off::ON_SCREEN],
            hi: b[object_off::HI],
            y: b[object_off::Y],
            x: b[object_off::X],
            data0f: b[object_off::DATA0F],
        }
    }

    /// 编码回 16 字节槽。
    pub fn encode(&self, b: &mut [u8; 16]) {
        b[object_off::STATUS] = self.status;
        b[object_off::RADIUS_Y] = self.radius_y;
        b[object_off::RADIUS_X] = self.radius_x;
        b[object_off::ANIM_FRAME] = self.anim_frame;
        b[object_off::ANIM_DELAY] = self.anim_delay;
        b[object_off::ANIM_RESET] = self.anim_reset_index;
        b[object_off::ANIM_INDEX] = self.anim_index;
        b[object_off::DATA07] = self.data07;
        b[object_off::SPEED_Y] = self.speed_y as u8;
        b[object_off::SPEED_X] = self.speed_x as u8;
        b[object_off::IS_HIT] = self.is_hit;
        b[object_off::ON_SCREEN] = self.on_screen;
        b[object_off::HI] = self.hi;
        b[object_off::Y] = self.y;
        b[object_off::X] = self.x;
        b[object_off::DATA0F] = self.data0f;
    }
}

// ─────────────────────────────── 对象池尾部（185 B） ───────────────────────────────

/// 对象池尾部（`$0317-$03CF`，185 B）——门 / 子弹 / 道具的活状态。
/// 布局依据 `refs/m1disasm/SRC/constants_ram.asm:857-880`（A 级）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjectPoolTail {
    /// `$0317-$031F`（9 B）——`Object0310` 的 `data07..data0F` 尾部。
    ///
    /// 保留为边界字节：`$0310-$0316` 已归 Samus 字段（subpixel/accel/horz_speed_max），
    /// 该槽跨两个实体，按方案 §2.4 与 §3.1（批次 4 samus）待批次 4 一并字段化。
    pub object0310_tail: [u8; 9],
    /// `$0320-$032F`（16 B）——电梯对象槽（`Elevator instanceof Object`，asm slot 2）。
    pub elevator: PoolObject,
    /// `$0330-$033F`（16 B）——Object0330。
    pub object0330: PoolObject,
    /// `$0340-$034F`（16 B）——PowerUpDraw（道具台绘制临时 RAM）。
    pub power_up_draw: PoolObject,
    /// `$0350-$035F`（16 B）——Object0350。
    pub object0350: PoolObject,
    /// `$0360-$036F`（16 B）——Statue（雕像）。
    pub statue: PoolObject,
    /// `$0370-$037F`（16 B）——Object0370。
    pub object0370: PoolObject,
    /// `$0380-$03BF`（64 B = 4×16 B）——门（`Doors instanceof Object 4`）。
    pub doors: [PoolObject; 4],
    /// `$03C0-$03CF`（16 B）——Object03C0。
    pub object03c0: PoolObject,
}

impl Default for ObjectPoolTail {
    fn default() -> Self {
        Self {
            object0310_tail: [0; 9],
            elevator: PoolObject::default(),
            object0330: PoolObject::default(),
            power_up_draw: PoolObject::default(),
            object0350: PoolObject::default(),
            statue: PoolObject::default(),
            object0370: PoolObject::default(),
            doors: [PoolObject::default(); 4],
            object03c0: PoolObject::default(),
        }
    }
}

impl ObjectPoolTail {
    /// 从 185 B 切片装载（`$0317-$03CF`）。
    pub fn from_bytes(src: &[u8; 185]) -> Self {
        let mut s = Self::default();
        s.object0310_tail.copy_from_slice(&src[0..9]);
        s.elevator = PoolObject::decode((&src[9..25]).try_into().expect("elevator 16 B"));
        s.object0330 = PoolObject::decode((&src[25..41]).try_into().expect("object0330 16 B"));
        s.power_up_draw = PoolObject::decode((&src[41..57]).try_into().expect("power_up_draw 16 B"));
        s.object0350 = PoolObject::decode((&src[57..73]).try_into().expect("object0350 16 B"));
        s.statue = PoolObject::decode((&src[73..89]).try_into().expect("statue 16 B"));
        s.object0370 = PoolObject::decode((&src[89..105]).try_into().expect("object0370 16 B"));
        for i in 0..4 {
            s.doors[i] = PoolObject::decode(
                (&src[105 + i * 16..105 + (i + 1) * 16])
                    .try_into()
                    .expect("door 16 B"),
            );
        }
        s.object03c0 = PoolObject::decode((&src[169..185]).try_into().expect("object03c0 16 B"));
        s
    }

    /// 投影回 185 B 切片。
    pub fn to_bytes(&self) -> [u8; 185] {
        let mut dst = [0u8; 185];
        dst[0..9].copy_from_slice(&self.object0310_tail);
        self.elevator
            .encode((&mut dst[9..25]).try_into().expect("elevator 16 B"));
        self.object0330
            .encode((&mut dst[25..41]).try_into().expect("object0330 16 B"));
        self.power_up_draw
            .encode((&mut dst[41..57]).try_into().expect("power_up_draw 16 B"));
        self.object0350
            .encode((&mut dst[57..73]).try_into().expect("object0350 16 B"));
        self.statue
            .encode((&mut dst[73..89]).try_into().expect("statue 16 B"));
        self.object0370
            .encode((&mut dst[89..105]).try_into().expect("object0370 16 B"));
        for i in 0..4 {
            self.doors[i].encode(
                (&mut dst[105 + i * 16..105 + (i + 1) * 16])
                    .try_into()
                    .expect("door 16 B"),
            );
        }
        self.object03c0
            .encode((&mut dst[169..185]).try_into().expect("object03c0 16 B"));
        dst
    }
}

// ─────────────────────────────── 房间缓冲（2 KB） ───────────────────────────────

/// 房间缓冲（`$6000-$67FF`，2 KB）：64 行 × 32 列瓦片矩阵。
///
/// 行号 = `(hi & 7) * 8 + ((y >> 3) & 7)`，列号 = `x >> 3`，其中
/// `hi = ((y >> 7) & 1) << 1 | ((y >> 6) & 1) | (nt_hi & 4)`——与
/// `world/room_ram.rs` 的 `Room::addr`（`(hi&7)<<8 | (y&0x38)<<2 | x>>3`）逐位等价：
/// 每块 256 B = 8 行 × 32 列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomBuffer {
    /// 8 块 × 8 行 × 32 列。
    pub rows: [[u8; 32]; 64],
}

impl Default for RoomBuffer {
    fn default() -> Self {
        Self { rows: [[0; 32]; 64] }
    }
}

impl RoomBuffer {
    /// 从 2 KB 切片装载。
    pub fn from_bytes(src: &[u8; ROOM_BUFFER_LEN]) -> Self {
        let mut rows = [[0u8; 32]; 64];
        for (i, row) in rows.iter_mut().enumerate() {
            row.copy_from_slice(&src[i * 32..(i + 1) * 32]);
        }
        Self { rows }
    }

    /// 投影回 2 KB 切片。
    pub fn to_bytes(&self) -> [u8; ROOM_BUFFER_LEN] {
        let mut dst = [0u8; ROOM_BUFFER_LEN];
        for (i, row) in self.rows.iter().enumerate() {
            dst[i * 32..(i + 1) * 32].copy_from_slice(row);
        }
        dst
    }

    /// 读瓦片（行 0..64、列 0..32，越界是编程错误）。
    pub fn tile(&self, row: usize, col: usize) -> u8 {
        self.rows[row][col]
    }

    /// 写瓦片。
    pub fn set_tile(&mut self, row: usize, col: usize, v: u8) {
        self.rows[row][col] = v;
    }
}

// ─────────────────────────────── World ───────────────────────────────

/// 世界域：房间 / 滚动 / 地形 / 房间缓冲 / 对象池尾部 / camera。
///
/// 语义实体归属（`data/status/entity_ownership.json` v4；`docs/spec/entity-ownership-0091-00fb.md` §10）中的 World 199 B：对象池尾部 `$0317-$03CF` 185 B、
/// room_ram `$0033/$0037-$0038/$0039-$003A` 5 B、camera `$0049/$004F-$0052/$00FC-$00FD` 7 B、
/// `$0091` DoorPaletteChangeDir 1 B、`$00FA` MirrorCntrl 1 B。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// 对象池尾部（`$0317-$03CF`，185 B）——门/子弹/道具的活状态。
    pub object_pool_tail: ObjectPoolTail,
    /// 房间缓冲（`$6000-$67FF`，2KB 瓦片矩阵）——**边界状态**。
    pub room_buffer: RoomBuffer,
    /// 滚动/地图定位（`$0049` SCROLL_DIR、`$004F` MAP_POS_Y、`$0050` MAP_POS_X、
    /// `$0051` SAMUS_SCR_X、`$0052` SAMUS_SCR_Y、`$00FC`/`$00FD` camera）。
    pub scroll_dir: u8,
    pub map_pos_x: u8,
    pub map_pos_y: u8,
    pub samus_scr_x: u8,
    pub samus_scr_y: u8,
    pub camera_fc: u8,
    pub camera_fd: u8,
    /// 房间 RAM（`$0033` 房间号、`$0037-$0038` 工作指针、`$0039-$003A` 房间指针）——
    /// 归属表条目 51/55/57，共 5 B。指针按 asm `dw` 小端存取。
    pub room_number: u8,
    pub work_ptr: u16,
    pub room_ptr: u16,
    /// `$0091` DoorPaletteChangeDir（门滚动开始后切调色板并清 0；spec §9 Q6）。
    pub door_palette_change_dir: u8,
    /// `$00FA` MirrorCntrl（镜像控制；spec §9 Q6）。
    pub mirror_ctrl: u8,
}

impl World {
    /// 本实体在 RAM 里拥有的字节跨度（`$0317-$03CF` 对象池尾部 185 B + room_ram 5 B
    /// + camera 7 B + `$0091` DoorPaletteChangeDir 1 B + `$00FA` MirrorCntrl 1 B = 199 B）。
    pub const SPANS: &'static [(u16, u16)] = &[
        (0x0317, 185),
        (0x0033, 1),
        (0x0037, 2),
        (0x0039, 2),
        (0x0049, 1),
        (0x004F, 4),
        (0x00FC, 2),
        (0x0091, 1),
        (0x00FA, 1),
    ];

    /// 装载：从 NesImage 读 World 拥有的 199 B（RAM 185 B 对象池尾部 + 5 B room_ram
    /// + 7 B 滚动/相机 + `$0091`/`$00FA` 2 B + WRAM 2 KB 房间缓冲）。
    pub fn from_nes(img: &NesImage) -> Self {
        let mut object_pool_bytes = [0u8; 185];
        object_pool_bytes.copy_from_slice(&img.ram[ram_at(0x0317)..ram_at(0x0317) + 185]);
        let mut room_buffer = [0u8; ROOM_BUFFER_LEN];
        room_buffer.copy_from_slice(&img.wram[wram_at(0x6000)..wram_at(0x6000) + ROOM_BUFFER_LEN]);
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
        let at = ram_at(0x0317);
        dst.ram[at..at + 185].copy_from_slice(&self.object_pool_tail.to_bytes());
        let wat = wram_at(0x6000);
        dst.wram[wat..wat + ROOM_BUFFER_LEN].copy_from_slice(&self.room_buffer.to_bytes());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_object_roundtrips_all_16_bytes() {
        let mut src = [0u8; 16];
        for (i, b) in src.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(7).wrapping_add(3);
        }
        let obj = PoolObject::decode(&src);
        let mut dst = [0u8; 16];
        obj.encode(&mut dst);
        assert_eq!(dst, src, "PoolObject 编解码必须逐字节往返");
    }

    #[test]
    fn pool_object_speed_fields_are_signed_bytes() {
        let mut src = [0u8; 16];
        src[object_off::SPEED_Y] = 0xFF;
        src[object_off::SPEED_X] = 0x80;
        let obj = PoolObject::decode(&src);
        assert_eq!(obj.speed_y, -1);
        assert_eq!(obj.speed_x, -128);
    }

    #[test]
    fn object_pool_tail_decodes_asm_object_layout() {
        let mut src = [0u8; 185];
        for (i, b) in src.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(3).wrapping_add(1);
        }
        // asm: slot 2 = Elevator => 尾部偏移 9；slot 8..B = Doors => 尾部偏移 105..
        src[9 + 0x07] = 0x5A; // elevator.data07
        src[105 + 16 + 0x07] = 0xC3; // doors[1].data07
        src[169 + 0x0D] = 0x77; // object03c0.y
        let tail = ObjectPoolTail::from_bytes(&src);
        assert_eq!(tail.elevator.data07, 0x5A);
        assert_eq!(tail.doors[1].data07, 0xC3);
        assert_eq!(tail.object03c0.y, 0x77);
        assert_eq!(tail.object0310_tail, src[0..9]);
        assert_eq!(tail.to_bytes(), src, "185 B 编解码必须逐字节往返");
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

    #[test]
    fn room_buffer_rows_match_room_addr_mapping() {
        // 与 world/room_ram.rs::Room::addr 的位映射一致：
        // offset = (hi&7)<<8 | (y&0x38)<<2 | (x>>3) = row*32 + col，
        // 其中 row = (hi&7)*8 + ((y>>3)&7)、col = x>>3。
        let mut buf = RoomBuffer::default();
        buf.set_tile(0x50usize / 8, 0xE8usize / 8, 0x9C);
        let bytes = buf.to_bytes();
        // y=0x50: hi = ((y>>7)&1)<<1 | ((y>>6)&1) = 1 => 块 1、行内 (0x50>>3)&7 = 2，
        // 即 row = 1*8+2 = 10；col = 0xE8>>3 = 29；offset = 10*32+29 = 349。
        assert_eq!(bytes[349], 0x9C);
        // 与 Room::offset 的位映射交叉验证（含 nt_hi bit2 的页选）：
        assert_eq!(crate::world::room_ram::Room::offset(0x50, 0xE8, 0), 349);
        assert_eq!(crate::world::room_ram::Room::offset(0x00, 0x00, 4), 1024);
        assert_eq!(crate::world::room_ram::Room::offset(0xC0, 0xE8, 4), 1821);
    }
}
