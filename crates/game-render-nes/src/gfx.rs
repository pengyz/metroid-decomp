//! GFXInfo 描述子 id（纯常量；P1 乙批从 `legacy-core::present_nes::gfx` 迁入）。
//!
//! 表序与 ROM 真值见 `legacy-core/src/present_nes/gfx.rs` 的 `load_gfx` 与
//! `crates/game-data/src/extract.rs`；本件只持 id，零逻辑依赖。

pub mod gfx_id {
    pub const SAMUS: u8 = 0;
    // Brinstar 背景/精灵件（InitBrinstarGFX 消费——asm :1523 `InitBrinstarGFX: ; 07:C604`）
    pub const BRIN_BG1: u8 = 3;
    pub const BRINSTAR_SPRITES: u8 = 6;
    // 区域背景/精灵件（InitNorfairGFX/Tourian/Kraid/Ridley 消费；r25 批次 3 补烘焙）
    pub const CREBG1: u8 = 4;
    pub const CREBG2: u8 = 5;
    pub const NORF_BG1: u8 = 7;
    pub const NORF_BG2: u8 = 8;
    pub const NORFAIR_SPRITES: u8 = 9;
    pub const INTRO_SPRITES: u8 = 20;
    pub const TITLE: u8 = 21;
    pub const SOLID_1FC0: u8 = 22;
    pub const FONT_COMPLETE: u8 = 23;
    pub const FONT_HUD: u8 = 24;
    pub const SOLID_0FC0: u8 = 25;
    pub const SAMUS_SUITLESS: u8 = 27;
    // 后三区件（GFXInfo 表序自证：prg7_engine.asm:1686-1755 条目注释 Entry 10-19/26/28）
    pub const BOSS_BG: u8 = 10; // Entry 10 (0A) [BGR]Boss areas (Kr,Rd,Tr)
    pub const TOUR_BG: u8 = 11; // Entry 11 (0B) [BGR]Tourian rooms
    pub const ZEBETITE: u8 = 12; // Entry 12 (0C) [BGR]Mother Brain room
    pub const TOURIAN_FONT: u8 = 13; // Entry 13 (0D) [BGR]Misc. object
    pub const TOURIAN_SPRITES: u8 = 14; // Entry 14 (0E) [SPR]Tourian enemies
    pub const KRAI_BG2: u8 = 15; // Entry 15 (0F) [BGR]More Kraid rooms
    pub const KRAI_BG3: u8 = 16; // Entry 16 (10) [BGR]More Kraid rooms
    pub const KRAID_SPRITES: u8 = 17; // Entry 17 (11) [SPR]Miniboss I enemies
    pub const RIDL_BG: u8 = 18; // Entry 18 (12) [BGR]More Ridley rooms
    pub const RIDLEY_SPRITES: u8 = 19; // Entry 19 (13) [SPR]Miniboss II enemies
    pub const FONT_TOURIAN: u8 = 26; // Entry 26 (1A) [BGR]Tourian font
    pub const EXCLAMATION: u8 = 28; // Entry 28 (1C) [BGR]Exclamation point
}
