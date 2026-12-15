//! 实体内存：`GameState` 与各实体类型骨架（批次 0 阶段 A）。
//!
//! 【为什么存在】用户架构裁定（2026-12-15）：**不存在全局 mem 对象**——Samus、Enemy 等实体
//! 各自持有自己的内存，实体方法只碰自身字段、内部不写全局内存；跨实体数据只以显式传参交换，
//! NES 字节布局只活在装载/投影边界。方案见 `docs/design/entity-owned-memory-plan.md`。
//!
//! 【本模块的定位】批次 0 的产物是**类型骨架**：把 `GameState` 与各实体 struct 的字段形状立起来，
//! 每个字段写明地址与证据指针；**不含逻辑迁移**（批次 1-5 阶段 B 才迁）。
//! 骨架先行的理由是依赖倒置：`enemies` 依赖 `world`/`samus`/`oam`，若等批次 1 再设计这些类型，
//! 批次 1 就得违规传 `&mut Manager`。
//!
//! 【与既有 typed face 的关系】既有 typed 面（`HealthChange`/`SoundInitFlags`/`ObjectGlobals`/
//! `ScrollBlocks`/`SamusProjectileFace`/`TileBlastFace`/`RoomSpriteTablesFace`/`StackPageFace`）
//! 是**装载/投影边界的编解码器**，不是运行期存储；运行期存储归本模块的实体字段。
//! 它们在 `GameState` 里以字段形式持有（见 `GameState` 的 8 个 face 字段）。
//!
//! 【纪律】本模块内**不得**出现 `read_ram`/`write_ram`/`ram()` 这类按地址 API；
//! 地址常量只允许出现在 `from_nes`/`write_nes` 边界编解码（批次 1 起落地）。

use crate::memmap::room_sprite_table_face::RoomSpriteTablesFace;
use crate::memmap::storage::NesImage;
use crate::memmap::samus_projectile_face::SamusProjectileFace;
use crate::memmap::stack_page_face::StackPageFace;
use crate::memmap::tile_blast_face::TileBlastFace;
use crate::samus::health_change::HealthChange;
use crate::samus::state::SamusState;
use crate::sound::state::SoundInitFlags;
use crate::state::RenderState;
use crate::world::object_globals::ObjectGlobals;
use crate::world::scroll_blocks::ScrollBlocks;

pub mod enemy;

/// `Render` 实体在 RAM 里拥有的字节跨度（`$00FE` ppuctrl_zp / `$00FF` PPUMASK 影子，2 B）。
/// `RenderState` 是既有类型（`crate::state::RenderState`），跨度登记在此。
pub const RENDER_SPANS: &[(u16, u16)] = &[(0x00FE, 2)];

/// 整机状态：所有实体字段的单一持有处（不再有全局字节数组）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameState {
    pub samus: SamusState,
    pub enemies: Enemies,
    pub world: World,
    pub render: RenderState,
    pub oam: Oam,
    pub apu_log: ApuLog,
    pub frame: FrameState,
    pub shared_zp: SharedZp,
    pub hud: Hud,
    pub elevator: Elevator,
    pub title: Title,
    // ── 既有 typed face（8 个）逐个给家 ──
    pub samus_projectiles: SamusProjectileFace, // $03D0-$03FF（48 B）
    pub sound_init: SoundInitFlags,              // $0683/$0684
    pub health_change: HealthChange,             // $006E/$006F
    pub object_globals: ObjectGlobals,           // $004B/$005A/$005B/$006B/$0065
    pub scroll_blocks: ScrollBlocks,             // $006C/$006D
    pub tile_blasts: TileBlastFace,              // $0500-$05CF
    pub room_sprite_tables: RoomSpriteTablesFace, // $0700-$077F
    pub stack_page: StackPageFace,               // $0108-$010F
}

/// 敌域类型（**批次 1 起持有型**，装载/投影边界见 [`enemy`]）。
///
/// 地址与字段证据集中在 [`enemy`] 模块（`refs/m1disasm/SRC/constants_ram.asm`），
/// 本处只 re-export，避免同一结构两处声明漂移。
pub use enemy::{Enemies, Enemy, EnemyRam, EnemyWram, Explosion, ExplosionRam, ExplosionWram};
use enemy::{ram_at, wram_at};

/// `EnsExtra.status`——**复用既有类型**（`crate::enemy::state::EnemyStatus`），
/// 本模块不另造同名 enum（避免两个同名类型）。
pub use crate::enemy::state::EnemyStatus;

/// 世界域：房间 / 滚动 / 地形 / 房间缓冲 / 对象池尾部 / camera。
///
/// 350 B 归属（`data/status/entity_ownership.json`）：对象池尾部 `$0317-$03CF` 185 B、
/// room_ram `$0033/$0037-$0038/$0039-$003A` 5 B、camera `$0049/$004F-$0052/$00FC-$00FD` 7 B。
impl World {
    /// 本实体在 RAM 里拥有的字节跨度（`$0317-$03CF` 对象池尾部 185 B + room_ram 5 B
    /// + camera 7 B = 197 B）。批次 1 起 `from_nes`/`write_nes` 以此为准。
    pub const SPANS: &'static [(u16, u16)] = &[
        (0x0317, 185),
        (0x0033, 1),
        (0x0037, 2),
        (0x0039, 2),
        (0x0049, 1),
        (0x004F, 4),
        (0x00FC, 2),
    ];

    /// 装载：从 NesImage 读 World 拥有的 197 B（RAM 185 B 对象池尾部 + 7 B 滚动/相机
    /// + WRAM 2 KB 房间缓冲）。
    pub fn from_nes(img: &NesImage) -> Self {
        let mut object_pool_bytes = [0u8; 185];
        object_pool_bytes.copy_from_slice(&img.ram[ram_at(0x0317)..ram_at(0x0317) + 185]);
        let object_pool_tail = ObjectPoolTail::from_bytes(&object_pool_bytes);
        let mut room_buffer = [0u8; 0x800];
        room_buffer.copy_from_slice(&img.wram[wram_at(0x6000)..wram_at(0x6000) + 0x800]);
        Self {
            object_pool_tail: object_pool_tail,
            room_buffer: RoomBuffer(room_buffer),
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
        }
    }

    /// 投影：把 World 拥有的 197 B 写回 NesImage。
    pub fn write_nes(&self, dst: &mut NesImage) {
        let at = ram_at(0x0317);
        dst.ram[at..at + 185].copy_from_slice(&self.object_pool_tail.to_bytes());
        let wat = wram_at(0x6000);
        dst.wram[wat..wat + 0x800].copy_from_slice(&self.room_buffer.0);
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
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// 对象池尾部（`$0317-$03CF`，185 B）——门/子弹/道具的活状态。
    /// **边界字节缓冲**（newtype），批次 2 按对象槽拆成具名字段。
    pub object_pool_tail: ObjectPoolTail,
    /// 房间缓冲（`$6000-$67FF`，2KB 字节缓冲，非游戏状态）——**边界状态**，
    /// 以具名类型存在、带具名访问器，不暴露裸 `[u8;N]`（方案 §7 Q1）。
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
    /// 归属表条目 51/55/57，共 5 B。
    pub room_number: u8,
    pub work_ptr: u16,
    pub room_ptr: u16,
}

/// 对象池尾部（`$0317-$03CF`，185 B）——门/子弹/道具的活状态。
/// 布局依据 `refs/m1disasm/SRC/constants_ram.asm:860-880`（A 级）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectPoolTail {
    /// `$0317-$031F`（9 B）——Object0310 尾部（Samus 运动数据续）。
    pub object0310_tail: [u8; 9],
    /// `$0320-$032F`（16 B）——电梯。
    pub elevator: [u8; 16],
    /// `$0330-$033F`（16 B）——Object0330。
    pub object0330: [u8; 16],
    /// `$0340-$034F`（16 B）——PowerUpDraw（道具台绘制临时 RAM）。
    pub power_up_draw: [u8; 16],
    /// `$0350-$035F`（16 B）——Object0350。
    pub object0350: [u8; 16],
    /// `$0360-$036F`（16 B）——Statue（雕像）。
    pub statue: [u8; 16],
    /// `$0370-$037F`（16 B）——Object0370。
    pub object0370: [u8; 16],
    /// `$0380-$03BF`（64 B = 4×16 B）——门。
    pub doors: [[u8; 16]; 4],
    /// `$03C0-$03CF`（16 B）——Object03C0。
    pub object03c0: [u8; 16],
}

impl Default for ObjectPoolTail {
    fn default() -> Self {
        Self {
            object0310_tail: [0; 9],
            elevator: [0; 16],
            object0330: [0; 16],
            power_up_draw: [0; 16],
            object0350: [0; 16],
            statue: [0; 16],
            object0370: [0; 16],
            doors: [[0; 16]; 4],
            object03c0: [0; 16],
        }
    }
}

impl ObjectPoolTail {
    /// 从 185 B 切片装载（`$0317-$03CF`）。
    pub fn from_bytes(src: &[u8; 185]) -> Self {
        let mut s = Self::default();
        s.object0310_tail.copy_from_slice(&src[0..9]);
        s.elevator.copy_from_slice(&src[9..25]);
        s.object0330.copy_from_slice(&src[25..41]);
        s.power_up_draw.copy_from_slice(&src[41..57]);
        s.object0350.copy_from_slice(&src[57..73]);
        s.statue.copy_from_slice(&src[73..89]);
        s.object0370.copy_from_slice(&src[89..105]);
        for i in 0..4 {
            s.doors[i].copy_from_slice(&src[105 + i * 16..105 + (i + 1) * 16]);
        }
        s.object03c0.copy_from_slice(&src[169..185]);
        s
    }

    /// 投影回 185 B 切片。
    pub fn to_bytes(&self) -> [u8; 185] {
        let mut dst = [0u8; 185];
        dst[0..9].copy_from_slice(&self.object0310_tail);
        dst[9..25].copy_from_slice(&self.elevator);
        dst[25..41].copy_from_slice(&self.object0330);
        dst[41..57].copy_from_slice(&self.power_up_draw);
        dst[57..73].copy_from_slice(&self.object0350);
        dst[73..89].copy_from_slice(&self.statue);
        dst[89..105].copy_from_slice(&self.object0370);
        for i in 0..4 {
            dst[105 + i * 16..105 + (i + 1) * 16].copy_from_slice(&self.doors[i]);
        }
        dst[169..185].copy_from_slice(&self.object03c0);
        dst
    }
}

/// 房间缓冲（`$6000-$67FF`）。带具名访问器的字节缓冲，不暴露裸 `[u8;N]`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomBuffer(pub [u8; 0x800]);

impl Default for RoomBuffer {
    fn default() -> Self {
        Self([0; 0x800])
    }
}

/// OAM 精灵表（`$0200-$02FF`，256 B）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oam {
    pub shadow: [u8; 0x100],
}

impl Default for Oam {
    fn default() -> Self {
        Self { shadow: [0; 0x100] }
    }
}

/// APU 写日志（`$4000-$4017`）——**保写序、写次、字节值**（`frame/memory.rs:19-48` 的 `write_io`
/// 只对 APU 8 个寄存器做到这一点；PPU 只保终态，DMA/手柄/MMC1 未建模）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApuLog {
    pub writes: Vec<u16>, // (reg << 8) | value，与现有 `apu_log` 同形
}

/// 帧级状态：帧计数 / 手柄 / 区域 / NMI / 中断相位 / 迭代级状态。
///
/// 归属订正（v3.1 R5）：`iter_gates` / `work_cycles` / `lag_phase` 是帧/迭代级状态，归此处。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameState {
    pub frame_count: u8,
    pub nmi_phase: u8,
    pub iter_gates: u8,
    pub work_cycles: u8,
    pub lag_phase: u8,
    pub area: u8,
    pub pad: u8,
}

/// 跨例程/跨帧共享的 zero-page 具名字段（方案 §2.3 class B）。
///
/// 反例证据：`title/intro.rs:58/61` 置 `ptr00` → `:331` 读作 dst → `:358` 写回推进后 dst；
/// `frame/nmi.rs:110` 写 `$00/$01=$07A1` 后调 `page_write`——**跨例程、跨帧共享可变变量**，
/// 不能"参数贯穿、不进内存"。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharedZp {
    pub ptr00: u16,
    pub ptr02: u16,
    pub temp00: u8,
}

/// HUD 暂存（`$01D0-$01FF`，48 B）。
impl Hud {
    /// `$01D0-$01FF`（48 B）。
    pub const SPANS: &'static [(u16, u16)] = &[(0x01D0, 48)];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hud {
    pub buffer: [u8; 48],
}

impl Default for Hud {
    fn default() -> Self {
        Self { buffer: [0; 48] }
    }
}

/// 电梯（`$0091-$0092` + `$0097-$00FB`，含 MotherBrain status `$0098-$009F`）。
impl Elevator {
    /// `$0091-$0092`（2 B）+ `$0097-$00FB`（101 B）= 103 B。
    pub const SPANS: &'static [(u16, u16)] = &[(0x0091, 2), (0x0097, 101)];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elevator {
    pub lo: u8,   // $0091
    pub hi: u8,   // $0092
    /// `$0097-$00FB`（101 B）：MotherBrain status 联合区 + skree 弹 `$00A0` + 杂项。
    /// **边界字节缓冲**，批次 2 按字段拆分。
    pub status_area: [u8; 101],
}

impl Default for Elevator {
    fn default() -> Self {
        Self { lo: 0, hi: 0, status_area: [0; 101] }
    }
}

/// 标题/控制面状态机（真标题态；帧/迭代级状态归 `FrameState`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub title_cursor: u8,
    pub title_spin: u8,
    pub deferred_screen_on: u8,
    pub check_password_pending: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 批次 0 判据：三个实体声明的字节跨度两两不相交，且合计 350 B
    /// （`data/status/entity_ownership.json` 的 350 B 分母）。
    #[test]
    fn entity_spans_are_disjoint_and_total_350() {
        // Render 的 `$00FE-$00FF`（ppuctrl_zp / PPUMASK 影子，2 B）——RenderState 是既有类型，
        // 跨度登记在 `RENDER_SPANS` 常量里。
        let all: Vec<(u16, u16)> = World::SPANS
            .iter()
            .chain(Elevator::SPANS.iter())
            .chain(Hud::SPANS.iter())
            .chain(RENDER_SPANS.iter())
            .copied()
            .collect();

        // 两两不相交
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                let (a0, a1) = (a.0, a.0 + a.1);
                let (b0, b1) = (b.0, b.0 + b.1);
                assert!(a1 <= b0 || b1 <= a0, "跨度重叠: {:04X}+{} vs {:04X}+{}", a.0, a.1, b.0, b.1);
            }
        }

        let total: u16 = all.iter().map(|(_, n)| *n).sum();
        assert_eq!(total, 350, "实体跨度合计应为 350 B（nes_map unmodeled 197 + undeclared 153）");
    }

    /// 归属表分母：World 197 + Elevator 103 + Hud 48 + Render 2 = 350。
    #[test]
    fn entity_span_totals_match_ownership_table() {
        let w: u16 = World::SPANS.iter().map(|(_, n)| *n).sum();
        let e: u16 = Elevator::SPANS.iter().map(|(_, n)| *n).sum();
        let h: u16 = Hud::SPANS.iter().map(|(_, n)| *n).sum();
        let r: u16 = RENDER_SPANS.iter().map(|(_, n)| *n).sum();
        assert_eq!(w, 197);
        assert_eq!(e, 103);
        assert_eq!(h, 48);
        assert_eq!(r, 2);
    }

    /// World 装载/投影最小闭环：from_nes 读入的 197 B 经 write_nes 写回后逐字节相等，
    /// 面外哨兵不被覆盖。
    #[test]
    fn world_roundtrip_is_byte_exact_and_touches_only_owned_faces() {
        let mut img = NesImage::default();
        // 哨兵：对象池尾部前后各 1 B
        img.ram[ram_at(0x0317) - 1] = 0xAA;
        img.ram[ram_at(0x0317) + 185] = 0xBB;
        // 哨兵：房间缓冲后 1 B（wram[0] 在房间缓冲内，不能用）
        img.wram[0x800] = 0xDD;
        // 写入可识别模式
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
        // B2: room_ram 5 B
        img.ram[ram_at(0x0033)] = 0x01;
        img.ram[ram_at(0x0037)] = 0x34;
        img.ram[ram_at(0x0038)] = 0x12;
        img.ram[ram_at(0x0039)] = 0x78;
        img.ram[ram_at(0x003A)] = 0x56;

        let w = World::from_nes(&img);
        let mut dst = NesImage::default();
        w.write_nes(&mut dst);

        // B1: 投影方向——dst 的 owned 区域与 img 逐字节相等
        assert_eq!(dst.ram[ram_at(0x0317)..ram_at(0x0317) + 185], img.ram[ram_at(0x0317)..ram_at(0x0317) + 185], "write_nes 对象池尾部投影不一致");
        assert_eq!(dst.wram[wram_at(0x6000)..wram_at(0x6000) + 0x800], img.wram[wram_at(0x6000)..wram_at(0x6000) + 0x800], "write_nes 房间缓冲投影不一致");
        // 7 个标量 + room_ram 5 B 逐字段比较
        assert_eq!(dst.ram[ram_at(0x0049)], 0x42, "write_nes scroll_dir 投影不一致");
        assert_eq!(dst.ram[ram_at(0x004F)], 0x10, "write_nes map_pos_y 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0050)], 0x20, "write_nes map_pos_x 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0051)], 0x30, "write_nes samus_scr_x 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0052)], 0x40, "write_nes samus_scr_y 投影不一致");
        assert_eq!(dst.ram[ram_at(0x00FC)], 0x50, "write_nes camera_fc 投影不一致");
        assert_eq!(dst.ram[ram_at(0x00FD)], 0x60, "write_nes camera_fd 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0033)], 0x01, "write_nes room_number 投影不一致");
        assert_eq!(u16::from_le_bytes([dst.ram[ram_at(0x0037)], dst.ram[ram_at(0x0038)]]), 0x1234, "write_nes work_ptr 投影不一致");
        assert_eq!(u16::from_le_bytes([dst.ram[ram_at(0x0039)], dst.ram[ram_at(0x003A)]]), 0x5678, "write_nes room_ptr 投影不一致");

        // 面外哨兵不被覆盖
        assert_eq!(dst.ram[ram_at(0x0317) - 1], 0, "哨兵前字节未被写");
        assert_eq!(dst.ram[ram_at(0x0317) + 185], 0, "哨兵后字节未被写");
        assert_eq!(dst.wram[0x800], 0, "WRAM哨兵后字节未被写");
    }
}
