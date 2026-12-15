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
pub mod world;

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

/// 世界域类型（**批次 2 起持有型**，装载/投影边界见 [`world`]）。
pub use world::{ObjectPoolTail, PoolObject, RoomBuffer, World};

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

impl FrameState {
    /// 本实体在 350 B 归属分母里拥有的字节：`$00F0` ABStatus（只写兼容位，§9 Q6）。
    pub const SPANS: &'static [(u16, u16)] = &[(0x00F0, 1)];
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

impl SharedZp {
    /// 本实体在 350 B 归属分母里拥有的字节：Mellow/Title union `$00B0-$00CF`（32 B）、
    /// 声音指针 `$00E0-$00E7`（8 B）、声音零页活跃 `$00EA-$00ED`（4 B），共 44 B（§9 Q2/Q3）。
    pub const SPANS: &'static [(u16, u16)] = &[(0x00B0, 32), (0x00E0, 8), (0x00EA, 4)];
}

/// Samus 实体在 350 B 归属分母里拥有的字节：`$0092` MetroidOnSamus（§9）。
///
/// 注意：`SamusState::SPANS` 已是 typed face 声明面（`memmap/nesmap.rs:262`），
/// 此处用独立常量名避免与既有面冲突。
pub const SAMUS_ENTITY_SPANS: &[(u16, u16)] = &[(0x0092, 1)];

/// HUD（**不拥有任何 RAM 字节**）。
///
/// 【2026-12-16 更正（批 9）】原骨架把 `$01D0-$01FF`（48 B）当「HUD 暂存」并给 `buffer: [u8; 48]`。
/// 该 48 B 是 6502 硬件栈：`docs/spec/stack-face-0108.md` §0 段 C 判它「只能 ephemeral」，
/// `crates/game-core/src/memmap/stack_page_face.rs` 裁定留 Undeclared（php/pha/jsr/rts 隐式写，
/// Rust 侧不存在这个栈）。`crates/game-core/src/ui/hud.rs` 写的是 `$0200+x` OAM 影子、读的是
/// `$0106/$0107/$010A/$010B`（其它实体的字节），HUD 自己不持有 RAM。
impl Hud {
    /// 无字节跨度（`$01D0-$01FF` 是栈，不归实体）。
    pub const SPANS: &'static [(u16, u16)] = &[];
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hud;

/// 标题/控制面状态机（真标题态；帧/迭代级状态归 `FrameState`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub title_cursor: u8,
    pub title_spin: u8,
    pub deferred_screen_on: u8,
    pub check_password_pending: u8,
}

impl Title {
    /// 本实体在 350 B 归属分母里拥有的字节：`$00D0-$00DF` 共 16 B（只写 $D0-$D3/$D7、
    /// 清环写入 $D4-$D6/$D9-$DF、$D8 IntroMusicRestart；§9 Q4）。
    pub const SPANS: &'static [(u16, u16)] = &[(0x00D0, 16)];
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 批次 10 判据：实体声明的字节跨度两两不相交，且合计 288 B
    /// （`data/status/entity_ownership.json` 的 288 B 实体分母；另有 62 B 排除：48 B 栈 + 14 B 零访问）。
    #[test]
    fn entity_spans_are_disjoint_and_total_288() {
        let all: Vec<(u16, u16)> = World::SPANS
            .iter()
            .chain(SAMUS_ENTITY_SPANS.iter())
            .chain(Enemies::SPANS.iter())
            .chain(SharedZp::SPANS.iter())
            .chain(Title::SPANS.iter())
            .chain(FrameState::SPANS.iter())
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
        assert_eq!(total, 288, "实体跨度合计应为 288 B（350 B 减 48 B 栈减 14 B 零访问）");
        // 排除字节不得落入任何实体跨度：栈 $01D0-$01FF（48 B）与 gameplay 零访问 14 B
        let excluded: [(u16, u16); 5] = [
            (0x01D0, 48),
            (0x00E8, 2),
            (0x00EE, 2),
            (0x00F1, 9),
            (0x00FB, 1),
        ];
        for (s, n) in &all {
            let (a0, a1) = (*s, *s + *n);
            for (es, en) in excluded {
                let (e0, e1) = (es, es + en);
                assert!(
                    a1 <= e0 || e1 <= a0,
                    "实体跨度 {:04X}+{} 覆盖了排除字节 {:04X}+{}",
                    s,
                    n,
                    es,
                    en
                );
            }
        }
    }

    /// 归属表分母：World 199 + Samus 1 + Enemies 25 + SharedZp 44 + Title 16 + Frame 1
    /// + Render 2 = 288（spec §9.1）。
    #[test]
    fn entity_span_totals_match_ownership_table() {
        let sum = |spans: &[(u16, u16)]| -> u16 { spans.iter().map(|(_, n)| *n).sum() };
        assert_eq!(sum(World::SPANS), 199);
        assert_eq!(sum(SAMUS_ENTITY_SPANS), 1);
        assert_eq!(sum(Enemies::SPANS), 25);
        assert_eq!(sum(SharedZp::SPANS), 44);
        assert_eq!(sum(Title::SPANS), 16);
        assert_eq!(sum(FrameState::SPANS), 1);
        assert_eq!(sum(Hud::SPANS), 0, "Hud 不拥有 RAM：$01D0-$01FF 是 6502 硬件栈（ephemeral）");
        assert_eq!(sum(RENDER_SPANS), 2);
    }

    /// World 装载/投影最小闭环：from_nes 读入的 199 B 经 write_nes 写回后逐字节相等，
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
        // v3.4: $0091 DoorPaletteChangeDir / $00FA MirrorCntrl
        img.ram[ram_at(0x0091)] = 0x71;
        img.ram[ram_at(0x00FA)] = 0x72;
        // B2: room_ram 5 B
        img.ram[ram_at(0x0033)] = 0x01;
        img.ram[ram_at(0x0037)] = 0x34;
        img.ram[ram_at(0x0038)] = 0x12;
        img.ram[ram_at(0x0039)] = 0x78;
        img.ram[ram_at(0x003A)] = 0x56;

        let w = World::from_nes(&img);
        let mut dst = NesImage::default();
        // 零访问排除字节与栈的哨兵：World 不得写它们
        dst.ram[ram_at(0x00FB)] = 0x9A;
        dst.ram[ram_at(0x01D0)] = 0x9B;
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
        assert_eq!(dst.ram[ram_at(0x0091)], 0x71, "write_nes door_palette_change_dir 投影不一致");
        assert_eq!(dst.ram[ram_at(0x00FA)], 0x72, "write_nes mirror_ctrl 投影不一致");
        assert_eq!(dst.ram[ram_at(0x0033)], 0x01, "write_nes room_number 投影不一致");
        assert_eq!(u16::from_le_bytes([dst.ram[ram_at(0x0037)], dst.ram[ram_at(0x0038)]]), 0x1234, "write_nes work_ptr 投影不一致");
        assert_eq!(u16::from_le_bytes([dst.ram[ram_at(0x0039)], dst.ram[ram_at(0x003A)]]), 0x5678, "write_nes room_ptr 投影不一致");

        // 面外哨兵不被覆盖
        assert_eq!(dst.ram[ram_at(0x00FB)], 0x9A, "write_nes 写入了零访问排除字节 $00FB");
        assert_eq!(dst.ram[ram_at(0x01D0)], 0x9B, "write_nes 写入了 6502 栈 $01D0");
        assert_eq!(dst.ram[ram_at(0x0317) - 1], 0, "哨兵前字节未被写");
        assert_eq!(dst.ram[ram_at(0x0317) + 185], 0, "哨兵后字节未被写");
        assert_eq!(dst.wram[0x800], 0, "WRAM哨兵后字节未被写");
    }
}
