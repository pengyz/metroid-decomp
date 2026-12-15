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
use crate::memmap::samus_projectile_face::SamusProjectileFace;
use crate::memmap::stack_page_face::StackPageFace;
use crate::memmap::tile_blast_face::TileBlastFace;
use crate::samus::health_change::HealthChange;
use crate::samus::state::SamusState;
use crate::sound::state::SoundInitFlags;
use crate::state::RenderState;
use crate::world::object_globals::ObjectGlobals;
use crate::world::scroll_blocks::ScrollBlocks;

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

/// 敌域（`Ens`/`EnProjectiles`/`EnExplosions`/`EnMotherBrain`/`EnMellowHandler`）。
///
/// 布局证据：`crates/game-core/src/memmap/object_slot_face.rs:10-16`
/// （`$0400-$045F` Ens 6×16、`$0460-$04BF` EnProjectiles 6×16、`$04C0-$04DF` EnExplosions 4×8、
/// `$04E0-$04EF` EnMotherBrain 16、`$04F0-$04FF` EnMellowHandler 16）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Enemies {
    /// 每槽**双存储面**：RAM `$0400+i*16` + WRAM `$6AF4+i*16`（EnsExtra 16 B）。
    /// i=0..5 → Ens；i=6..11 → EnProjectiles（同 En 布局）。
    pub slots: [Enemy; 12],
    /// `$04C0+i*8`，4 槽，每槽 8 B（字段集与 `Enemy` 不同）。
    pub explosions: [Explosion; 4],
    /// `$04E0`（1 槽）。
    pub mother_brain: Enemy,
    /// `$04F0`（1 槽）。
    pub mellow: Enemy,
}

/// 单个敌槽：RAM 面 16 B + WRAM 面 16 B，共 32 B。
///
/// 字段偏移证据：`crates/game-core/src/enemy/state.rs` 的 `ens` / `ens_extra` 常量模块
/// （`Ens.0 = $0400`、`EnsExtra.0 = $6AF4`，槽步长 16 B，共 12 槽）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enemy {
    // ── RAM 面 $0400+i*16 ──
    pub y: u8,                  // +0
    pub x: u8,                  // +1
    pub speed_y: u8,            // +2
    pub speed_x: u8,            // +3
    pub is_hit: u8,             // +4
    pub data05: u8,             // +5
    /// +6 `$0406` —— **同址三语义**（`chunkyExplosionTimer` / `movementInstrIndex` /
    /// `speedSubPixelY`，`enemy/state.rs:22-26`）。一个存储字段 + 三个语义读方法，
    /// **不合并命名**（`frame/memory.rs:1031-1034` 现行纪律）。
    pub data06: u8,
    pub speed_subpixel_x: u8,   // +7
    pub movement_index: u8,     // +8（MOVEMENT_INDEX=8）
    pub delay: u8,              // +9
    pub data0a: u8,             // +10
    pub health: u8,             // +11
    pub prev_status: u8,        // +12
    pub data0d: u8,             // +13
    pub weapon_action: u8,      // +14（$040E；击杀它的武器类型）
    pub special_attribs: u8,    // +15（$040F；$40=miniboss）
    // ── WRAM 面 $6AF4+i*16（EnsExtra）──
    pub status: EnemyStatus,    // +0
    pub radius_y: u8,           // +1
    pub radius_x: u8,           // +2
    pub anim_frame: u8,         // +3
    pub anim_delay: u8,         // +4
    pub reset_anim_index: u8,   // +5
    pub anim_index: u8,         // +6
    pub hi: u8,                 // +7
    pub sub_pixel_y: u8,        // +8
    pub sub_pixel_x: u8,        // +9
    pub accel_y: u8,            // +10
    pub accel_x: u8,            // +11
    pub jump_dsplcmnt: u8,      // +13（$6B01；Skree 跳跃位移倒数）
    pub type_flags: u8,         // +14（$6B02；位域，保持 u8）
    pub data1f: u8,             // +15（$6B03）
}

/// `EnsExtra.status`——**复用既有类型**（`crate::enemy::state::EnemyStatus`），
/// 本模块不另造同名 enum（避免两个同名类型）。
pub use crate::enemy::state::EnemyStatus;

/// 爆散槽（`$04C0+i*8`，8 B）。字段偏移待批次 1 按 `EnExplosions` 布局考证后填。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Explosion {
    pub y: u8,
    pub x: u8,
    pub data: [u8; 6],
}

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
}

/// 对象池尾部字节缓冲（`$0317-$03CF`）。批次 2 拆字段前保持字节缓冲形态。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectPoolTail(pub [u8; 185]);

impl Default for ObjectPoolTail {
    fn default() -> Self {
        Self([0; 185])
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
}
