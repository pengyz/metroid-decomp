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
//! 【纪律】实体类型模块（本文件与 `enemy.rs`/`world.rs`）内**不得**出现 `read_ram`/`write_ram`/`ram()`
//! 这类按地址 API，也不得定义地址基址常量或 `::SPANS` 表；全部 NES 装机/投影边界与地址表
//! 集中在私有模块 `entity/projection.rs`（批次 11 后落地）。
//!
//! 【v3.5 口径（用户裁定 2026-12-16）】不对零页机制建模：运行期只留语义状态，
//! 地址只活在装载/投影边界与证据账本；没有共享零页容器、union 视图或 `::SPANS` 地址表。
//! 证据见 `docs/spec/entity-ownership-0091-00fb.md` §10。

use crate::memmap::room_sprite_table_face::RoomSpriteTablesFace;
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
mod projection;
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
    pub samus_projectiles: SamusProjectileFace,   // $03D0-$03FF（48 B）
    pub sound_init: SoundInitFlags,               // $0683/$0684
    pub health_change: HealthChange,              // $006E/$006F
    pub object_globals: ObjectGlobals,            // $004B/$005A/$005B/$006B/$0065
    pub scroll_blocks: ScrollBlocks,              // $006C/$006D
    pub tile_blasts: TileBlastFace,               // $0500-$05CF
    pub room_sprite_tables: RoomSpriteTablesFace, // $0700-$077F
    pub stack_page: StackPageFace,                // $0108-$010F
}

pub use enemy::{
    Enemies, Enemy, EnemyRam, EnemyWram, Explosion, ExplosionRam, ExplosionWram, Mellow, MotherBrainState,
    SkreeProjectile,
};
/// 敌域类型（**批次 1 起持有型**，装载/投影边界见 [`enemy`]）。
///
/// 地址与字段证据集中在 [`enemy`] 模块（`refs/m1disasm/SRC/constants_ram.asm`），
/// 本处只 re-export，避免同一结构两处声明漂移。
pub(crate) use projection::{
    enemy_ram_addrs, enemy_wram_addrs, enemy_zero_page_addrs, read_enemy_ram, read_enemy_wram, read_enemy_zero_page,
    write_enemy_ram, write_enemy_wram, write_enemy_zero_page,
};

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
