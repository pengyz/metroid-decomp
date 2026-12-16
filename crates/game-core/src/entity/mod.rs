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
//!
//! 【v3.5 口径（用户裁定 2026-12-16）】不对零页机制建模：运行期只留语义状态，
//! 地址只活在装载/投影边界与证据账本；没有共享零页容器、union 视图或 `::SPANS` 地址表。
//! 证据见 `docs/spec/entity-ownership-0091-00fb.md` §10。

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
pub use enemy::{
    Enemies, Enemy, EnemyRam, EnemyWram, Explosion, ExplosionRam, ExplosionWram, Mellow,
    MotherBrainState, SkreeProjectile,
};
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
// `$00F0` ABStatus 只写不读（asm "Never used"），不是语义状态，不入字段；
// 写入保留由 `frame/tick.rs` 的 `area_init` 边界承担（账本 class = write-only）。

impl SamusState {
    /// 装载边界（实体归属 `$0092`，批次 11）：从 NES 镜像读入 `metroid_on_samus`。
    /// 放在 `entity` 模块内（本模块是 NES 字节布局唯一合法处；`samus/state.rs` 不得直索 `.ram`）。
    pub fn load_metroid_on_samus(&mut self, img: &NesImage) {
        self.set_metroid_on_samus(img.ram[0x0092]);
    }

    /// 投影边界（实体归属 `$0092`，批次 11）：把 `metroid_on_samus` 写回 NES 镜像。
    pub fn write_metroid_on_samus(&self, dst: &mut NesImage) {
        dst.ram[0x0092] = self.metroid_on_samus();
    }
}

/// HUD（**不拥有任何 RAM 字节**）。
///
/// 【2026-12-16 更正（批 9）】原骨架把 `$01D0-$01FF`（48 B）当「HUD 暂存」并给 `buffer: [u8; 48]`。
/// 该 48 B 是 6502 硬件栈：`docs/spec/stack-face-0108.md` §0 段 C 判它「只能 ephemeral」，
/// `crates/game-core/src/memmap/stack_page_face.rs` 裁定留 Undeclared（php/pha/jsr/rts 隐式写，
/// Rust 侧不存在这个栈）。`crates/game-core/src/ui/hud.rs` 写的是 `$0200+x` OAM 影子、读的是
/// `$0106/$0107/$010A/$010B`（其它实体的字节），HUD 自己不持有 RAM。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hud;

/// 标题/控制面状态机（真标题态；帧/迭代级状态归 `FrameState`）。
///
/// 归属（spec §10 / 账本 v4）：只持有 12 个语义活跃字段（`$00BC-$00BD/$00BF/$00C0-$00C4/`
/// `$00C6-$00C8/$00D8`）；其中 9 B（`$00BC-$00BD/$00C0-$00C4/$00C6/$00C8`）与 Mellow 4 槽
/// phase-shared。只写不读保留字节不入字段。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub title_cursor: u8,
    pub title_spin: u8,
    pub deferred_screen_on: u8,
    pub check_password_pending: u8,
    /// `$00BC` `CrossMsl0to3SlowDelay`（与 Mellow 槽 1 的 attack_state 同址）。
    pub cross_msl_0to3_slow_delay: u8,
    /// `$00BD` `CrossMsl4to7SpawnDelay`（与 Mellow 槽 1 的 attack_timer 同址）。
    pub cross_msl_4to7_spawn_delay: u8,
    /// `$00BF` `SecondCrosshairSprites`。
    pub second_crosshair_sprites: u8,
    /// `$00C0` `FlashScreen`（与 Mellow 槽 2 的 status 同址）。
    pub flash_screen: u8,
    /// `$00C1` `PaletteDataIndex`（与 Mellow 槽 2 的 y 同址）。
    pub palette_data_index: u8,
    /// `$00C2` `ScreenFlashPaletteIndex`（与 Mellow 槽 2 的 x 同址）。
    pub screen_flash_palette_index: u8,
    /// `$00C3` `IntroStarOffset`（与 Mellow 槽 2 的 hi 同址）。
    pub intro_star_offset: u8,
    /// `$00C4` `FadeDataIndex`（与 Mellow 槽 2 的 attack_state 同址）。
    pub fade_data_index: u8,
    /// `$00C6` `CrossExplodeLengthIndex`（与 Mellow 槽 2 的 is_hit 同址）。
    pub cross_explode_length_index: u8,
    /// `$00C7` `IsUpdatingCrossExplode`。
    pub is_updating_cross_explode: u8,
    /// `$00C8` `SpriteLoadPending`（与 Mellow 槽 3 的 status 同址）。
    pub sprite_load_pending: u8,
    /// `$00D8` `IntroMusicRestart`。
    pub intro_music_restart: u8,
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

#[cfg(test)]
mod tests {
    use super::*;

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
        for a in [0x00B7u16, 0x00CF, 0x00D0, 0x00D1, 0x00D2, 0x00D3, 0x00D7, 0x00D9, 0x00DF, 0x00E0, 0x00E8, 0x00EE, 0x00F0, 0x00FB] {
            dst.ram[ram_at(a)] = 0xA5;
        }
        dst.ram[ram_at(0x01D0)] = 0x5A;
        t.write_nes(&mut dst);
        for (i, a) in OWNED.iter().enumerate() {
            assert_eq!(dst.ram[ram_at(*a)], 0x40 + i as u8, "Title $00{a:02X} 往返不一致");
        }
        for a in [0x00B7u16, 0x00CF, 0x00D0, 0x00D1, 0x00D2, 0x00D3, 0x00D7, 0x00D9, 0x00DF, 0x00E0, 0x00E8, 0x00EE, 0x00F0, 0x00FB] {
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
}
