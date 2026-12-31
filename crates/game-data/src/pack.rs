//! 资产包（`.pack`）——ROM 派生数据的**唯一**运行期载体。
//!
//! 设计见 [docs/spec/data-code-separation.md](../../../docs/spec/data-code-separation.md)。
//! 一句话：仓库里只有代码与「段清单」（本文件的 [`PackKey`]），ROM 字节由用户在本地用
//! `pack-tool extract` 提取成包，运行期从包读取。
//!
//! 格式（小端）：
//! ```text
//! Header 32B: magic "MTPK" | version u16 | flags u16 | rom_crc32 u32 | rom_size u32 |
//!              section_count u16 | reserved u16 | reserved2 u32 | reserved3 u32 |
//!              payload_off u32（偏移 28）
//! Entry 20B : key_id u16 | flags u16 | off u32 | len u32 | crc32 u32 | reserved u32
//! ```
//! `off` 相对 `payload_off`。

use std::sync::OnceLock;

/// 包 magic。
pub const MAGIC: [u8; 4] = *b"MTPK";
/// 包格式版本。**任何字段语义变化都必须 +1**（旧包直接拒绝，不许猜）。
pub const VERSION: u16 = 1;
/// 头长度。
pub const HEADER_LEN: usize = 32;
/// 索引项长度。
pub const ENTRY_LEN: usize = 20;

/// 段 id（**名字只在代码里**；包里只存数值——包里不含任何可读语义）。
///
/// 新增段：先在这里加枚举 + id，再在 `extract` feature 里加提取函数，
/// 最后在消费侧加访问器。三处同源，禁止只改两处。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum PackKey {
    /// 资产元信息（JSON 文本；**运行时从不读**，只由 `pack-tool list/verify` 消费）。
    Meta = 0,
    /// `GFXInfo`（ROM `07:C6E0`，29 项 × 7B）——图形装载描述子表。
    GfxInfo = 1,
    /// GFX 数据体（29 项数据按 info 顺序拼接，共 23 712 B）。
    GfxData = 2,

    // ---- 敌帧/位数据面（area/enemy_gfx；bank1 $9D6A-$9F0E 族）----
    /// `EnemyAnimIndexTbl`（bank1 `$9D6A`，128 B）。
    EnAnimTable = 3,
    /// `EnFramePtrTable1`（`$9DE0`，128 项 ×2 B）。
    EnFramePtrs1 = 4,
    /// `EnFramePtrTable2`（`$9EE0`，128 项 ×2 B）。
    EnFramePtrs2 = 5,
    /// `EnPlacePtrTable`（`$9F0E`，128 项 ×2 B）。
    EnPlacePtrs = 6,
    /// 帧数据体（帧流 `[ctrl][ry][rx][流…$FF]` 拼接）。
    EnFrames = 7,
    /// 位件数据体（y/x 对流拼接）。
    EnPlaces = 8,
    /// 帧项表（256 × `(off u32, len u32)` LE）——**烘焙侧算，运行侧只读**：
    /// 帧流自界规则只在提取器里实现一份，运行侧不再解析（避免第二处实现）。
    EnFrameOffs = 9,
    /// 位件项表（128 × `(off u32, len u32)` LE）。
    EnPlaceOffs = 10,
    /// 世界地图（`WorldMap $A53E`，32×32=1 KB；行=MapY 列=MapX，`$FF`=无房）。
    WorldMap = 11,
    // ---- 区域房流（Brinstar bank1 / Norfair bank2；指针表 + 4B 元tile 组 + 房流/结构体）----
    BrRoomPtrs = 12,
    BrStructPtrs = 13,
    BrMetatiles = 14,
    BrRoomStreams = 15,
    BrRoomOffs = 16,
    BrStructures = 17,
    BrStructOffs = 18,
    NoRoomPtrs = 19,
    NoStructPtrs = 20,
    NoMetatiles = 21,
    NoRoomStreams = 22,
    NoRoomOffs = 23,
    NoStructures = 24,
    NoStructOffs = 25,
    BrEnemyHealth = 26,
    BrEnemyRestingAnim = 27,
    BrEnemyActiveAnim = 28,
    BrEnemyActiveAnimInitOffset = 29,
    BrEnemyForceAttribs = 30,
    BrEnemyForceSpeedDelay = 31,
    BrEnemyDistanceThreshold = 32,
    BrEnemyInitDelay = 33,
    BrEnemyFacing = 34,
    RomTable968B = 35,
    RomVec95CE = 36,
    MusicNotes = 38,
    NoteLen4 = 39,
    NoteLen6 = 40,
    NoteLen7 = 41,
    SongStreams = 42,
    SongStreamOffs = 43,
    StreamBases = 44,
    EnvPtrs = 45,
    EnvBody = 46,
    EnvOffs = 47,
    SfxData = 48,
    PalPtrs = 49,
    PalData = 50,
    PalOffs = 51,
    SpriteData = 52,
    SndRegion = 53,
    BrItems = 54,
    NoItems = 55,
    KrItems = 56,
    ToItems = 57,
    RiItems = 58,
    /// SFX 4B 记录窗 `$B211..$B289`（W2/W3/W4 三族 + SamusHit/Beep，按地址引用）。
    SfxTables = 59,
    /// `SongHeaders ; $BD31` 12×13B（曲头表本体；流与偏移表另有段）。
    SongHdrs = 60,
    /// 标题屏 VRAMStruct blob（`VRAMStructWriteData` 源，四态各自入段）。
    VramIntro = 61,
    VramStart = 62,
    VramPass = 63,
    VramOver = 64,
    /// Samus 三张小表（`ActionTable` $CC87 / PntUp 状态表 $D1EB / `RunAccelerationTbl` $CCC0）。
    SamusActions = 65,
    SamusPntUp = 66,
    SamusAccel = 67,
    /// `IntroStarPalette0..7 ; 00:8B0F`（8×10B，星闪调色板）。
    IntroStarPal = 68,
    /// 标题屏 13 张小表（bank0；表址与真长见 `extract::TITLE_TABLES`）。
    Fade = 69,
    PalSelect = 70,
    StartCont = 71,
    EndStar = 72,
    PwErr = 73,
    PwRows = 74,
    PwGrid = 75,
    CursorX = 76,
    CharselY = 77,
    CharselX = 78,
    SparkleTop = 79,
    SparkleBottom = 80,
    SparkleInit = 81,
    ScreenFlashPal = 82,
    InitCross = 83,
    CrossLen = 84,
    CrossData = 85,
    BrEnMovPtrs = 86,
    BrEnMovStr = 87,
    NametableHi = 37,
    // ---- 后三区（Tourian bank3 / Kraid bank4 / Ridley bank5）房流与敌表 ----
    KrRoomPtrs = 88,
    KrStructPtrs = 89,
    KrMetatiles = 90,
    KrRoomStreams = 91,
    KrRoomOffs = 92,
    KrStructures = 93,
    KrStructOffs = 94,
    ToRoomPtrs = 95,
    ToStructPtrs = 96,
    ToMetatiles = 97,
    ToRoomStreams = 98,
    ToRoomOffs = 99,
    ToStructures = 100,
    ToStructOffs = 101,
    RiRoomPtrs = 102,
    RiStructPtrs = 103,
    RiMetatiles = 104,
    RiRoomStreams = 105,
    RiRoomOffs = 106,
    RiStructures = 107,
    RiStructOffs = 108,
    KrEnemyHealth = 109,
    KrEnemyRestingAnim = 110,
    KrEnemyActiveAnim = 111,
    KrEnemyActiveAnimInitOffset = 112,
    KrEnemyForceAttribs = 113,
    KrEnemyForceSpeedDelay = 114,
    KrEnemyDistanceThreshold = 115,
    KrEnemyInitDelay = 116,
    KrEnemyFacing = 117,
    KrEnMovPtrs = 118,
    KrEnMovStr = 119,
    ToEnemyHealth = 120,
    ToEnemyRestingAnim = 121,
    ToEnemyActiveAnim = 122,
    ToEnemyActiveAnimInitOffset = 123,
    ToEnemyForceAttribs = 124,
    ToEnemyForceSpeedDelay = 125,
    ToEnemyDistanceThreshold = 126,
    ToEnemyInitDelay = 127,
    ToEnemyFacing = 128,
    ToEnMovPtrs = 129,
    ToEnMovStr = 130,
    RiEnemyHealth = 131,
    RiEnemyRestingAnim = 132,
    RiEnemyActiveAnim = 133,
    RiEnemyActiveAnimInitOffset = 134,
    RiEnemyForceAttribs = 135,
    RiEnemyForceSpeedDelay = 136,
    RiEnemyDistanceThreshold = 137,
    RiEnemyInitDelay = 138,
    RiEnemyFacing = 139,
    RiEnMovPtrs = 140,
    RiEnMovStr = 141,
    // ---- Norfair 敌表（bank2，同址布局）----
    NoEnemyHealth = 142,
    NoEnemyRestingAnim = 143,
    NoEnemyActiveAnim = 144,
    NoEnemyActiveAnimInitOffset = 145,
    NoEnemyForceAttribs = 146,
    NoEnemyForceSpeedDelay = 147,
    NoEnemyDistanceThreshold = 148,
    NoEnemyInitDelay = 149,
    NoEnemyFacing = 150,
    NoEnMovPtrs = 151,
    NoEnMovStr = 152,
    // ---- Tourian 初始化数据（bank7，InitBank3 消费）----
    TourianMetroidData = 153,
    // ---- A 类内嵌 ROM 表（#468；与 ROM 逐字节已验证，见 docs/spec/rom-data-inventory.md §3.2）----
    /// `IntroStarsData ; 00:98C0`（160 B）——boot 逐字节写 WRAM `$6E00-$6E9F`。
    IntroStarsData = 215,
    /// `ItemData ; 00:9029`（118 B = 59×u16）——`UniqueItemSearch` 读 59 项。
    ItemData = 216,
    /// `DataDisplayTbl ; 07:E1B9`（40 B）——HUD 40 B 拷 OAM。
    DataDisplayTbl = 217,
    /// `PasswordVram ; 00:937F`（21 B）——DisplayPassword 的 VRAMStruct。
    PasswordVram = 218,
    /// `BankTable ; 07:CA30`（16 B）——LoadPasswordData/区域 bank 选择。
    BankTable = 219,
    /// `NarPasswordTbl ; 00:8E07`（16 B）——NARPASSWORD 识别/回填。
    NarPasswordTbl = 220,
    /// `ObjectAnimIndexTbl ; 01:8572`（153 B，bank1-5 镜面）——`update_obj_anim` 取帧。
    ObjAnimIndexTbl = 221,
    /// `TileBlastAnim ; 07:FF86`（40 B = 10×4）——`UpdateTileBlast` 选 VRAM 串。
    TileBlastAnim = 222,

    /// `AreaPaletteToggle`（各 area bank `$95DA`，1 B/区，area 序 Br/No/Kr/To/Ri）。
    /// 修：`MoreInit` 把它写进 `PaletteToggle`；旧 rust 读 WRAM $6885（**错址**）⇒ 恒 0
    /// ⇒ 电梯换区 `PaletteToggle^=7` 后 pending 差 1 ⇒ 载错调色板（L4 实证 12421px）。
    AreaPalToggle = 154,
    /// 各区**区头参数窗** `$95CD-$95D9`（13 B，`AreaMusicFlag..AreaSamusY`）。
    AreaBrHeader = 165,
    AreaNoHeader = 166,
    AreaKrHeader = 167,
    AreaToHeader = 168,
    AreaRiHeader = 169,
    /// 各区**敌辅助表窗**（`$96CB` 16 B + `$972B-$97D5` 170 B，拼接 186 B）。
    AreaBrEnAux = 170,
    AreaNoEnAux = 171,
    AreaKrEnAux = 172,
    AreaToEnAux = 173,
    AreaRiEnAux = 174,
    /// `$95DC-$95E4`（9 B）：弹体/爆炸/梅洛姆动画索引（**按区**）。
    AreaBrEnAnimIdx = 175,
    AreaNoEnAnimIdx = 176,
    AreaKrEnAnimIdx = 177,
    AreaToEnAnimIdx = 178,
    AreaRiEnAnimIdx = 179,
    /// `$97D1-$97EE`（30 B）：`EnemyMovementChoices` 移动索引候选集（**按区**）。
    AreaBrEnMovChoices = 180,
    AreaNoEnMovChoices = 181,
    AreaKrEnMovChoices = 182,
    AreaToEnMovChoices = 183,
    AreaRiEnMovChoices = 184,
    /// `SqueeptSpeedYTable ; 02:9AD2`（4 B：`F6 F8 F6 FA`——Squeept 跳起初速按
    /// movementIndex 查）。asm 侧 `squeept.asm` 只被 prg2_norfair.asm include ⇒ 仅 Norfair。
    AreaNoSqueeptSpeedY = 185,
    /// `EnProjectileMovement0..3 ; 各 bank $97xx`（**按区**的敌弹移动串窗）——
    /// `EnProjectileMovementPtrTable ; $97A7`（已在包内）的 4 个字指针指向本窗内地址。
    /// 窗界=各区 4 串（或别名）的并集：
    /// Br bank01:$9965(60B) / No bank02:$97F7(60B) / To bank03:$97D5(7B，M0/M1 同址别名)
    /// / Kr bank04:$98C9(60B) / Ri bank05:$97FD(45B，M0 同址别名)。
    /// asm 依据：prg1_brinstar.asm:117-125 等（`{AREA}` 宏五区实例化）+
    /// prg7_engine.asm:11915（`lda EnProjectileMovementPtrTable,y` → `lda (Temp0A),y`）。
    AreaBrEnProjMoveStr = 186,
    AreaNoEnProjMoveStr = 187,
    AreaToEnProjMoveStr = 188,
    AreaKrEnProjMoveStr = 189,
    AreaRiEnProjMoveStr = 190,
    /// 瓦片爆的 17 条 VRAM 字符串（**按区**的碎块图案）——`VRAMStringPtrTable ; 各 bank $97AF`
    /// （已在 `en_aux` 段内，34 B = 17 × u16）指向的串体。
    /// 每段 = `17 × u16`（相对本段字节体起点的偏移）+ 串体（各串 `1 + height*width` 字节，
    /// 头字节 %hhhhwwww）。消费点 `DrawTileBlast ; 07:FEDC`（`GetVRAMStringPtr ; 07:FECC`）。
    AreaBrVramStrings = 191,
    AreaNoVramStrings = 192,
    AreaToVramStrings = 193,
    AreaKrVramStrings = 194,
    AreaRiVramStrings = 195,
    /// 结局背景名表（`VRAMStruct_EndBackground ; 00:A052`，`hi==0` 自界 **360 B**）。
    EndBackground = 196,
    /// 结局调色板 11 张（`EndGamePalette00..0A ; 00:9F9B..A052`，每张 36 B 的
    /// `$3F00` 写结构；`EndGamePaletteWrite 00:9F54` 按 `PaletteDataPending-1` 取）。
    EndPalettes = 197,
    /// 结局职员表六页（`CreditsPtrTable ; 00:A291` 六指针 ⇒ 页体 $A2E9..$A34F =
    /// **102 B**；段布局 = 6×u16 相对偏移 + 页体，页 2 只有终止符 `00`（1 B））。
    EndCredits = 198,
    /// 结局 Samus 六帧精灵（`EndSamusAddrTbl ; 00:9D5A` 六指针 + 数据 `$9D66..$9EB8` =
    /// **338 B**；段布局 = 6×u16 相对偏移 + 数据）。
    EndSamus = 199,
    /// 结局挥手手型四表（`WavePointerTable ; 00:9D12` 四指针 → `$9D1A..$9D5A`，
    /// 每表 4 精灵 × 4 B ⇒ 整段 **64 B**）。
    EndWave = 200,
    // 敌死亡动画索引表 `EnemyDeathAnimIndex ; 各 bank $960B`（32 B = type×2+facing）。
    // **按区不同**（bank1 `27 27 29 29…` vs bank3 `08 08 08 08…`）——先前 Rust 侧是单常量
    // 取 bank1，等于让其余四区的爆体帧全用 Brinstar 的表。
    BrEnemyDeathAnim = 155,
    NoEnemyDeathAnim = 156,
    KrEnemyDeathAnim = 157,
    ToEnemyDeathAnim = 158,
    RiEnemyDeathAnim = 159,
    // ---- 敌帧/位数据面（**按区**；bank1/2/3/4/5 的 anim/fptr/pptr/frames/places 各一套）----
    // 复合段布局见 `extract.rs::extract_enemy_sprites_all`：头 6×u32 + 七块顺序拼接。
    // 旧形（id 3-10）是 bank1 单表 ⇒ 非 Brinstar 的 animIndex 查错表（证据：
    // docs/findings/per-bank-assets.md §1/§3）。
    BrEnSprites = 160,
    NoEnSprites = 161,
    KrEnSprites = 162,
    ToEnSprites = 163,
    RiEnSprites = 164,
    // ---- 敌人「重新取向」动画索引表（**按区**；`CrawlerAnimIndexTable_{AREA}` 8 B）----
    // 值 = `EnAnim_X - EnAnimTable`，随各区 anim 表不同而不同；旧形硬编码 bank1
    // （Zoomer）⇒ 非 Brinstar 的 Crawler 重取向取错帧（证据：ROM 02:99ED / 05:99BE）。
    // **Tourian 无 Crawler**（`prg3_tourian.asm` 的 AI 表无该 type）⇒ 该区不给段。
    BrCrawlerAnim = 207,
    NoCrawlerAnim = 208,
    KrCrawlerAnim = 209,
    RiCrawlerAnim = 210,
    // ---- 敌人专属常量表（ROM 裸表，迁移自 `legacy-core/src/enemy/` 硬编码）----
    /// `KraidProjectileOffsetX ; 04:9BD1` 10×i8（5 槽 × [朝右, 朝左]；`01:9CBD` 同字节副本）。
    KrProjOffsetX = 211,
    /// `MetroidLatchOffsetY ; 03:99D8` 12×i8（吸附后相对 Samus 的 y 偏移）。
    MetroidLatchOffsetY = 212,
    /// `CannonInstrLists ; 03:9D99` 45 B（五张指令表首尾相接）。
    CannonInstrLists = 213,
    /// `RinkaSpawnPosTbl ; 03:A1DB` 12 B（2 生成器 × 6 位置，高 nibble=Y 低 nibble=X）。
    RinkaSpawnPos = 214,
}

/// 敌帧/位复合段头长（6 × u32：anim_len / fptr_entries / place_cnt / frames_len / places_len / pad）。
pub const EN_SPR_HDR: usize = 24;

/// 敌帧/位复合段的分块偏移：`[(off, len); 7]` = anim / fptr / pptr / frames / places / foffs / poffs。
///
/// **提取侧写、消费侧读，双方共用这一个函数**（避免两处各写一套偏移算错）。
pub fn en_spr_sections(blob: &[u8]) -> Option<[(usize, usize); 7]> {
    if blob.len() < EN_SPR_HDR {
        return None;
    }
    let u = |i: usize| -> Option<usize> {
        let b = blob.get(i * 4..i * 4 + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let anim_len = u(0)?;
    let fptr_entries = u(1)?;
    let place_cnt = u(2)?;
    let frames_len = u(3)?;
    let places_len = u(4)?;
    let fptr_len = fptr_entries * 2;
    let pptr_len = place_cnt * 2;
    let foffs_len = fptr_entries * 8;
    let poffs_len = place_cnt * 8;
    let mut off = EN_SPR_HDR;
    let mut out = [(0usize, 0usize); 7];
    for (i, len) in [
        anim_len, fptr_len, pptr_len, frames_len, places_len, foffs_len, poffs_len,
    ]
    .into_iter()
    .enumerate()
    {
        if off + len > blob.len() {
            return None;
        }
        out[i] = (off, len);
        off += len;
    }
    Some(out)
}

impl PackKey {
    /// 包内数值 id。
    pub fn id(self) -> u16 {
        self as u16
    }

    /// 调试用名字（**只用于日志/错误信息，不参与匹配**）。
    pub fn name(self) -> &'static str {
        match self {
            PackKey::GfxInfo => "gfx.info",
            PackKey::GfxData => "gfx.data",
            PackKey::EnAnimTable => "en.anim",
            PackKey::EnFramePtrs1 => "en.fptr1",
            PackKey::EnFramePtrs2 => "en.fptr2",
            PackKey::EnPlacePtrs => "en.pptr",
            PackKey::EnFrames => "en.frames",
            PackKey::EnPlaces => "en.places",
            PackKey::EnFrameOffs => "en.foffs",
            PackKey::EnPlaceOffs => "en.poffs",
            PackKey::WorldMap => "world.map",
            PackKey::Meta => "meta.json",
            PackKey::BrRoomPtrs => "area.br.room_ptrs",
            PackKey::BrStructPtrs => "area.br.struct_ptrs",
            PackKey::BrMetatiles => "area.br.metatiles",
            PackKey::BrRoomStreams => "area.br.room_streams",
            PackKey::BrRoomOffs => "area.br.room_offs",
            PackKey::BrStructures => "area.br.structs",
            PackKey::BrStructOffs => "area.br.struct_offs",
            PackKey::NoRoomPtrs => "area.no.room_ptrs",
            PackKey::NoStructPtrs => "area.no.struct_ptrs",
            PackKey::NoMetatiles => "area.no.metatiles",
            PackKey::NoRoomStreams => "area.no.room_streams",
            PackKey::NoRoomOffs => "area.no.room_offs",
            PackKey::NoStructures => "area.no.structs",
            PackKey::NoStructOffs => "area.no.struct_offs",
            PackKey::BrEnemyHealth => "area.br.en_health",
            PackKey::BrEnemyRestingAnim => "area.br.en_rest_anim",
            PackKey::BrEnemyActiveAnim => "area.br.en_act_anim",
            PackKey::BrEnemyActiveAnimInitOffset => "area.br.en_act_init",
            PackKey::BrEnemyForceAttribs => "area.br.en_force_attr",
            PackKey::BrEnemyForceSpeedDelay => "area.br.en_force_speed",
            PackKey::BrEnemyDistanceThreshold => "area.br.en_dist_thr",
            PackKey::BrEnemyInitDelay => "area.br.en_init_delay",
            PackKey::BrEnemyFacing => "area.br.en_facing",
            PackKey::IntroStarsData => "rom.intro_stars",
            PackKey::ItemData => "rom.item_data",
            PackKey::DataDisplayTbl => "rom.data_display",
            PackKey::PasswordVram => "rom.password_vram",
            PackKey::BankTable => "rom.bank_table",
            PackKey::NarPasswordTbl => "rom.nar_password",
            PackKey::ObjAnimIndexTbl => "rom.obj_anim_index",
            PackKey::TileBlastAnim => "rom.tile_blast_anim",
            PackKey::RomTable968B => "rom.tbl968b",
            PackKey::RomVec95CE => "rom.vec95ce",
            PackKey::MusicNotes => "sound.notes",
            PackKey::NoteLen4 => "sound.note_len4",
            PackKey::NoteLen6 => "sound.note_len6",
            PackKey::NoteLen7 => "sound.note_len7",
            PackKey::SongStreams => "sound.streams",
            PackKey::SongStreamOffs => "sound.stream_offs",
            PackKey::StreamBases => "sound.stream_bases",
            PackKey::EnvPtrs => "sound.env_ptrs",
            PackKey::EnvBody => "sound.env_body",
            PackKey::EnvOffs => "sound.env_offs",
            PackKey::SfxData => "sound.sfx_data",
            PackKey::PalPtrs => "pal.ptrs",
            PackKey::PalData => "pal.data",
            PackKey::PalOffs => "pal.offs",
            PackKey::SpriteData => "sprite.data",
            PackKey::SndRegion => "sound.region",
            PackKey::BrItems => "area.br.items",
            PackKey::NoItems => "area.no.items",
            PackKey::KrItems => "area.kr.items",
            PackKey::ToItems => "area.to.items",
            PackKey::RiItems => "area.ri.items",
            PackKey::SfxTables => "sound.sfx_tables",
            PackKey::SongHdrs => "song.headers",
            PackKey::VramIntro => "title.vram_intro",
            PackKey::VramStart => "title.vram_start",
            PackKey::VramPass => "title.vram_pass",
            PackKey::VramOver => "title.vram_over",
            PackKey::SamusActions => "samus.actions",
            PackKey::SamusPntUp => "samus.pnt_up",
            PackKey::SamusAccel => "samus.accel",
            PackKey::IntroStarPal => "title.star_pal",
            PackKey::Fade => "title.fade",
            PackKey::PalSelect => "title.pal_select",
            PackKey::StartCont => "title.start_cont",
            PackKey::EndStar => "title.end_star",
            PackKey::PwErr => "title.pw_err",
            PackKey::PwRows => "title.pw_rows",
            PackKey::PwGrid => "title.pw_grid",
            PackKey::CursorX => "title.cursor_x",
            PackKey::CharselY => "title.charsel_y",
            PackKey::CharselX => "title.charsel_x",
            PackKey::SparkleTop => "title.sparkle_top",
            PackKey::SparkleBottom => "title.sparkle_bottom",
            PackKey::SparkleInit => "title.sparkle_init",
            PackKey::ScreenFlashPal => "title.flash_pal",
            PackKey::InitCross => "title.init_cross",
            PackKey::CrossLen => "title.cross_len",
            PackKey::CrossData => "title.cross_data",
            PackKey::BrEnMovPtrs => "area.br.enemy_mov_ptrs",
            PackKey::BrEnMovStr => "area.br.enemy_mov_str",
            PackKey::NametableHi => "rom.nt_hi",
            PackKey::KrRoomPtrs => "area.kr.room_ptrs",
            PackKey::KrStructPtrs => "area.kr.struct_ptrs",
            PackKey::KrMetatiles => "area.kr.metatiles",
            PackKey::KrRoomStreams => "area.kr.room_streams",
            PackKey::KrRoomOffs => "area.kr.room_offs",
            PackKey::KrStructures => "area.kr.structs",
            PackKey::KrStructOffs => "area.kr.struct_offs",
            PackKey::KrEnemyHealth => "area.kr.en_health",
            PackKey::KrEnemyRestingAnim => "area.kr.en_rest_anim",
            PackKey::KrEnemyActiveAnim => "area.kr.en_act_anim",
            PackKey::KrEnemyActiveAnimInitOffset => "area.kr.en_act_init",
            PackKey::KrEnemyForceAttribs => "area.kr.en_force_attr",
            PackKey::KrEnemyForceSpeedDelay => "area.kr.en_force_speed",
            PackKey::KrEnemyDistanceThreshold => "area.kr.en_dist_thr",
            PackKey::KrEnemyInitDelay => "area.kr.en_init_delay",
            PackKey::KrEnemyFacing => "area.kr.en_facing",
            PackKey::KrEnMovPtrs => "area.kr.en_mov_ptrs",
            PackKey::KrEnMovStr => "area.kr.en_mov_str",
            PackKey::ToRoomPtrs => "area.to.room_ptrs",
            PackKey::ToStructPtrs => "area.to.struct_ptrs",
            PackKey::ToMetatiles => "area.to.metatiles",
            PackKey::ToRoomStreams => "area.to.room_streams",
            PackKey::ToRoomOffs => "area.to.room_offs",
            PackKey::ToStructures => "area.to.structs",
            PackKey::ToStructOffs => "area.to.struct_offs",
            PackKey::ToEnemyHealth => "area.to.en_health",
            PackKey::ToEnemyRestingAnim => "area.to.en_rest_anim",
            PackKey::ToEnemyActiveAnim => "area.to.en_act_anim",
            PackKey::ToEnemyActiveAnimInitOffset => "area.to.en_act_init",
            PackKey::ToEnemyForceAttribs => "area.to.en_force_attr",
            PackKey::ToEnemyForceSpeedDelay => "area.to.en_force_speed",
            PackKey::ToEnemyDistanceThreshold => "area.to.en_dist_thr",
            PackKey::ToEnemyInitDelay => "area.to.en_init_delay",
            PackKey::ToEnemyFacing => "area.to.en_facing",
            PackKey::ToEnMovPtrs => "area.to.en_mov_ptrs",
            PackKey::ToEnMovStr => "area.to.en_mov_str",
            PackKey::RiRoomPtrs => "area.ri.room_ptrs",
            PackKey::RiStructPtrs => "area.ri.struct_ptrs",
            PackKey::RiMetatiles => "area.ri.metatiles",
            PackKey::RiRoomStreams => "area.ri.room_streams",
            PackKey::RiRoomOffs => "area.ri.room_offs",
            PackKey::RiStructures => "area.ri.structs",
            PackKey::RiStructOffs => "area.ri.struct_offs",
            PackKey::RiEnemyHealth => "area.ri.en_health",
            PackKey::RiEnemyRestingAnim => "area.ri.en_rest_anim",
            PackKey::RiEnemyActiveAnim => "area.ri.en_act_anim",
            PackKey::RiEnemyActiveAnimInitOffset => "area.ri.en_act_init",
            PackKey::RiEnemyForceAttribs => "area.ri.en_force_attr",
            PackKey::RiEnemyForceSpeedDelay => "area.ri.en_force_speed",
            PackKey::RiEnemyDistanceThreshold => "area.ri.en_dist_thr",
            PackKey::RiEnemyInitDelay => "area.ri.en_init_delay",
            PackKey::RiEnemyFacing => "area.ri.en_facing",
            PackKey::RiEnMovPtrs => "area.ri.en_mov_ptrs",
            PackKey::RiEnMovStr => "area.ri.en_mov_str",
            PackKey::NoEnemyHealth => "area.no.en_health",
            PackKey::NoEnemyRestingAnim => "area.no.en_rest_anim",
            PackKey::NoEnemyActiveAnim => "area.no.en_act_anim",
            PackKey::NoEnemyActiveAnimInitOffset => "area.no.en_act_anim_init",
            PackKey::NoEnemyForceAttribs => "area.no.en_force_attr",
            PackKey::NoEnemyForceSpeedDelay => "area.no.en_force_delay",
            PackKey::NoEnemyDistanceThreshold => "area.no.en_dist_thr",
            PackKey::NoEnemyInitDelay => "area.no.en_init_delay",
            PackKey::NoEnemyFacing => "area.no.en_facing",
            PackKey::NoEnMovPtrs => "area.no.en_mov_ptrs",
            PackKey::NoEnMovStr => "area.no.en_mov_str",
            PackKey::BrEnemyDeathAnim => "area.br.en_death_anim",
            PackKey::NoEnemyDeathAnim => "area.no.en_death_anim",
            PackKey::KrEnemyDeathAnim => "area.kr.en_death_anim",
            PackKey::ToEnemyDeathAnim => "area.to.en_death_anim",
            PackKey::RiEnemyDeathAnim => "area.ri.en_death_anim",
            PackKey::TourianMetroidData => "tourian.metroid_data",
            PackKey::AreaPalToggle => "area.pal_toggle",
            PackKey::AreaBrHeader => "area.br.header",
            PackKey::AreaNoHeader => "area.no.header",
            PackKey::AreaKrHeader => "area.kr.header",
            PackKey::AreaToHeader => "area.to.header",
            PackKey::AreaRiHeader => "area.ri.header",
            PackKey::AreaBrEnAux => "area.br.en_aux",
            PackKey::AreaNoEnAux => "area.no.en_aux",
            PackKey::AreaKrEnAux => "area.kr.en_aux",
            PackKey::AreaToEnAux => "area.to.en_aux",
            PackKey::AreaRiEnAux => "area.ri.en_aux",
            PackKey::AreaBrEnAnimIdx => "area.br.en_anim_idx",
            PackKey::AreaNoEnAnimIdx => "area.no.en_anim_idx",
            PackKey::AreaKrEnAnimIdx => "area.kr.en_anim_idx",
            PackKey::AreaToEnAnimIdx => "area.to.en_anim_idx",
            PackKey::AreaRiEnAnimIdx => "area.ri.en_anim_idx",
            PackKey::AreaBrEnMovChoices => "area.br.en_mov_choices",
            PackKey::AreaNoEnMovChoices => "area.no.en_mov_choices",
            PackKey::AreaKrEnMovChoices => "area.kr.en_mov_choices",
            PackKey::AreaToEnMovChoices => "area.to.en_mov_choices",
            PackKey::AreaRiEnMovChoices => "area.ri.en_mov_choices",
            PackKey::AreaNoSqueeptSpeedY => "area.no.squeept_speed_y",
            PackKey::AreaBrEnProjMoveStr => "area.br.en_proj_move_str",
            PackKey::AreaNoEnProjMoveStr => "area.no.en_proj_move_str",
            PackKey::AreaToEnProjMoveStr => "area.to.en_proj_move_str",
            PackKey::AreaKrEnProjMoveStr => "area.kr.en_proj_move_str",
            PackKey::AreaRiEnProjMoveStr => "area.ri.en_proj_move_str",
            PackKey::AreaBrVramStrings => "area.br.vram_strings",
            PackKey::AreaNoVramStrings => "area.no.vram_strings",
            PackKey::AreaToVramStrings => "area.to.vram_strings",
            PackKey::AreaKrVramStrings => "area.kr.vram_strings",
            PackKey::AreaRiVramStrings => "area.ri.vram_strings",
            PackKey::EndBackground => "title.end_background",
            PackKey::EndPalettes => "title.end_palettes",
            PackKey::EndCredits => "title.end_credits",
            PackKey::EndSamus => "title.end_samus",
            PackKey::EndWave => "title.end_wave",
            PackKey::BrEnSprites => "area.br.en_sprites",
            PackKey::NoEnSprites => "area.no.en_sprites",
            PackKey::KrEnSprites => "area.kr.en_sprites",
            PackKey::ToEnSprites => "area.to.en_sprites",
            PackKey::RiEnSprites => "area.ri.en_sprites",
            PackKey::BrCrawlerAnim => "area.br.crawler_anim",
            PackKey::NoCrawlerAnim => "area.no.crawler_anim",
            PackKey::KrCrawlerAnim => "area.kr.crawler_anim",
            PackKey::RiCrawlerAnim => "area.ri.crawler_anim",
            PackKey::KrProjOffsetX => "enemy.kr.proj_offset_x",
            PackKey::MetroidLatchOffsetY => "enemy.metroid.latch_offset_y",
            PackKey::CannonInstrLists => "enemy.cannon.instr_lists",
            PackKey::RinkaSpawnPos => "enemy.rinka.spawn_pos",
        }
    }

    /// 由数值 id 反查（未知 id ⇒ `None`——包里出现代码不认识的段不算错，只是用不到）。
    pub fn from_id(id: u16) -> Option<PackKey> {
        Some(match id {
            0 => PackKey::Meta,
            1 => PackKey::GfxInfo,
            2 => PackKey::GfxData,
            3 => PackKey::EnAnimTable,
            4 => PackKey::EnFramePtrs1,
            5 => PackKey::EnFramePtrs2,
            6 => PackKey::EnPlacePtrs,
            7 => PackKey::EnFrames,
            8 => PackKey::EnPlaces,
            9 => PackKey::EnFrameOffs,
            10 => PackKey::EnPlaceOffs,
            11 => PackKey::WorldMap,
            12 => PackKey::BrRoomPtrs,
            13 => PackKey::BrStructPtrs,
            14 => PackKey::BrMetatiles,
            15 => PackKey::BrRoomStreams,
            16 => PackKey::BrRoomOffs,
            17 => PackKey::BrStructures,
            18 => PackKey::BrStructOffs,
            19 => PackKey::NoRoomPtrs,
            20 => PackKey::NoStructPtrs,
            21 => PackKey::NoMetatiles,
            22 => PackKey::NoRoomStreams,
            23 => PackKey::NoRoomOffs,
            24 => PackKey::NoStructures,
            25 => PackKey::NoStructOffs,
            26 => PackKey::BrEnemyHealth,
            27 => PackKey::BrEnemyRestingAnim,
            28 => PackKey::BrEnemyActiveAnim,
            29 => PackKey::BrEnemyActiveAnimInitOffset,
            30 => PackKey::BrEnemyForceAttribs,
            31 => PackKey::BrEnemyForceSpeedDelay,
            32 => PackKey::BrEnemyDistanceThreshold,
            33 => PackKey::BrEnemyInitDelay,
            34 => PackKey::BrEnemyFacing,
            35 => PackKey::RomTable968B,
            36 => PackKey::RomVec95CE,
            37 => PackKey::NametableHi,
            38 => PackKey::MusicNotes,
            39 => PackKey::NoteLen4,
            40 => PackKey::NoteLen6,
            41 => PackKey::NoteLen7,
            42 => PackKey::SongStreams,
            43 => PackKey::SongStreamOffs,
            44 => PackKey::StreamBases,
            45 => PackKey::EnvPtrs,
            46 => PackKey::EnvBody,
            47 => PackKey::EnvOffs,
            48 => PackKey::SfxData,
            49 => PackKey::PalPtrs,
            50 => PackKey::PalData,
            51 => PackKey::PalOffs,
            52 => PackKey::SpriteData,
            53 => PackKey::SndRegion,
            54 => PackKey::BrItems,
            55 => PackKey::NoItems,
            56 => PackKey::KrItems,
            57 => PackKey::ToItems,
            58 => PackKey::RiItems,
            59 => PackKey::SfxTables,
            60 => PackKey::SongHdrs,
            61 => PackKey::VramIntro,
            62 => PackKey::VramStart,
            63 => PackKey::VramPass,
            64 => PackKey::VramOver,
            65 => PackKey::SamusActions,
            66 => PackKey::SamusPntUp,
            67 => PackKey::SamusAccel,
            68 => PackKey::IntroStarPal,
            69 => PackKey::Fade,
            70 => PackKey::PalSelect,
            71 => PackKey::StartCont,
            72 => PackKey::EndStar,
            73 => PackKey::PwErr,
            74 => PackKey::PwRows,
            75 => PackKey::PwGrid,
            76 => PackKey::CursorX,
            77 => PackKey::CharselY,
            78 => PackKey::CharselX,
            79 => PackKey::SparkleTop,
            80 => PackKey::SparkleBottom,
            81 => PackKey::SparkleInit,
            82 => PackKey::ScreenFlashPal,
            83 => PackKey::InitCross,
            84 => PackKey::CrossLen,
            85 => PackKey::CrossData,
            86 => PackKey::BrEnMovPtrs,
            87 => PackKey::BrEnMovStr,
            88 => PackKey::KrRoomPtrs,
            89 => PackKey::KrStructPtrs,
            90 => PackKey::KrMetatiles,
            91 => PackKey::KrRoomStreams,
            92 => PackKey::KrRoomOffs,
            93 => PackKey::KrStructures,
            94 => PackKey::KrStructOffs,
            95 => PackKey::KrEnemyHealth,
            96 => PackKey::KrEnemyRestingAnim,
            97 => PackKey::KrEnemyActiveAnim,
            98 => PackKey::KrEnemyActiveAnimInitOffset,
            99 => PackKey::KrEnemyForceAttribs,
            100 => PackKey::KrEnemyForceSpeedDelay,
            101 => PackKey::KrEnemyDistanceThreshold,
            102 => PackKey::KrEnemyInitDelay,
            103 => PackKey::KrEnemyFacing,
            104 => PackKey::KrEnMovPtrs,
            105 => PackKey::KrEnMovStr,
            106 => PackKey::ToRoomPtrs,
            107 => PackKey::ToStructPtrs,
            108 => PackKey::ToMetatiles,
            109 => PackKey::ToRoomStreams,
            110 => PackKey::ToRoomOffs,
            111 => PackKey::ToStructures,
            112 => PackKey::ToStructOffs,
            113 => PackKey::ToEnemyHealth,
            114 => PackKey::ToEnemyRestingAnim,
            115 => PackKey::ToEnemyActiveAnim,
            116 => PackKey::ToEnemyActiveAnimInitOffset,
            117 => PackKey::ToEnemyForceAttribs,
            118 => PackKey::ToEnemyForceSpeedDelay,
            119 => PackKey::ToEnemyDistanceThreshold,
            120 => PackKey::ToEnemyInitDelay,
            121 => PackKey::ToEnemyFacing,
            122 => PackKey::ToEnMovPtrs,
            123 => PackKey::ToEnMovStr,
            124 => PackKey::RiRoomPtrs,
            125 => PackKey::RiStructPtrs,
            126 => PackKey::RiMetatiles,
            127 => PackKey::RiRoomStreams,
            128 => PackKey::RiRoomOffs,
            129 => PackKey::RiStructures,
            130 => PackKey::RiStructOffs,
            131 => PackKey::RiEnemyHealth,
            132 => PackKey::RiEnemyRestingAnim,
            133 => PackKey::RiEnemyActiveAnim,
            134 => PackKey::RiEnemyActiveAnimInitOffset,
            135 => PackKey::RiEnemyForceAttribs,
            136 => PackKey::RiEnemyForceSpeedDelay,
            137 => PackKey::RiEnemyDistanceThreshold,
            138 => PackKey::RiEnemyInitDelay,
            139 => PackKey::RiEnemyFacing,
            140 => PackKey::RiEnMovPtrs,
            141 => PackKey::RiEnMovStr,
            142 => PackKey::NoEnemyHealth,
            143 => PackKey::NoEnemyRestingAnim,
            144 => PackKey::NoEnemyActiveAnim,
            145 => PackKey::NoEnemyActiveAnimInitOffset,
            146 => PackKey::NoEnemyForceAttribs,
            147 => PackKey::NoEnemyForceSpeedDelay,
            148 => PackKey::NoEnemyDistanceThreshold,
            149 => PackKey::NoEnemyInitDelay,
            150 => PackKey::NoEnemyFacing,
            151 => PackKey::NoEnMovPtrs,
            152 => PackKey::NoEnMovStr,
            155 => PackKey::BrEnemyDeathAnim,
            156 => PackKey::NoEnemyDeathAnim,
            157 => PackKey::KrEnemyDeathAnim,
            158 => PackKey::ToEnemyDeathAnim,
            159 => PackKey::RiEnemyDeathAnim,
            160 => PackKey::BrEnSprites,
            161 => PackKey::NoEnSprites,
            162 => PackKey::KrEnSprites,
            163 => PackKey::ToEnSprites,
            164 => PackKey::RiEnSprites,
            207 => PackKey::BrCrawlerAnim,
            208 => PackKey::NoCrawlerAnim,
            209 => PackKey::KrCrawlerAnim,
            210 => PackKey::RiCrawlerAnim,
            211 => PackKey::KrProjOffsetX,
            212 => PackKey::MetroidLatchOffsetY,
            213 => PackKey::CannonInstrLists,
            214 => PackKey::RinkaSpawnPos,
            215 => PackKey::IntroStarsData,
            216 => PackKey::ItemData,
            217 => PackKey::DataDisplayTbl,
            218 => PackKey::PasswordVram,
            219 => PackKey::BankTable,
            220 => PackKey::NarPasswordTbl,
            221 => PackKey::ObjAnimIndexTbl,
            222 => PackKey::TileBlastAnim,
            153 => PackKey::TourianMetroidData,
            154 => PackKey::AreaPalToggle,
            165 => PackKey::AreaBrHeader,
            166 => PackKey::AreaNoHeader,
            167 => PackKey::AreaKrHeader,
            168 => PackKey::AreaToHeader,
            169 => PackKey::AreaRiHeader,
            170 => PackKey::AreaBrEnAux,
            171 => PackKey::AreaNoEnAux,
            172 => PackKey::AreaKrEnAux,
            173 => PackKey::AreaToEnAux,
            174 => PackKey::AreaRiEnAux,
            175 => PackKey::AreaBrEnAnimIdx,
            176 => PackKey::AreaNoEnAnimIdx,
            177 => PackKey::AreaKrEnAnimIdx,
            178 => PackKey::AreaToEnAnimIdx,
            179 => PackKey::AreaRiEnAnimIdx,
            180 => PackKey::AreaBrEnMovChoices,
            181 => PackKey::AreaNoEnMovChoices,
            182 => PackKey::AreaKrEnMovChoices,
            183 => PackKey::AreaToEnMovChoices,
            184 => PackKey::AreaRiEnMovChoices,
            185 => PackKey::AreaNoSqueeptSpeedY,
            186 => PackKey::AreaBrEnProjMoveStr,
            187 => PackKey::AreaNoEnProjMoveStr,
            188 => PackKey::AreaToEnProjMoveStr,
            189 => PackKey::AreaKrEnProjMoveStr,
            190 => PackKey::AreaRiEnProjMoveStr,
            191 => PackKey::AreaBrVramStrings,
            192 => PackKey::AreaNoVramStrings,
            193 => PackKey::AreaToVramStrings,
            194 => PackKey::AreaKrVramStrings,
            195 => PackKey::AreaRiVramStrings,
            196 => PackKey::EndBackground,
            197 => PackKey::EndPalettes,
            198 => PackKey::EndCredits,
            199 => PackKey::EndSamus,
            200 => PackKey::EndWave,
            _ => return None,
        })
    }
}

/// 包错误（**全部 fail-loud**：不静默回落任何内置副本）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    /// 长度不足头+索引。
    Truncated { need: usize, got: usize },
    /// magic 不符（不是我们的包）。
    BadMagic([u8; 4]),
    /// 版本不符（旧包或新包）。
    BadVersion { expect: u16, got: u16 },
    /// ROM 身份不符（用户用了别的版本的 ROM 提取）。
    RomMismatch { expect_crc: u32, got_crc: u32 },
    /// 某个段的偏移/长度越界。
    BadEntry {
        key: u16,
        off: u32,
        len: u32,
        payload: usize,
    },
    /// 某段 crc32 不符（包被截断/被拼接）。
    BadCrc { key: u16, expect: u32, got: u32 },
    /// 重复段 id。
    DuplicateKey(u16),
    /// 已初始化过（不同包）。
    AlreadyInitialized,
    /// 找不到包文件。
    NotFound { path: String },
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::Truncated { need, got } => write!(f, "包太短：需要 {need} B，实际 {got} B"),
            PackError::BadMagic(m) => write!(f, "不是资产包（magic={m:02X?}，应为 MTPK）"),
            PackError::BadVersion { expect, got } => write!(f, "包版本不符：期望 v{expect}，实际 v{got}"),
            PackError::RomMismatch { expect_crc, got_crc } => write!(
                f,
                "ROM 身份不符：包由 crc32={expect_crc:08X} 的 ROM 提取，代码期望 {got_crc:08X}"
            ),
            PackError::BadEntry { key, off, len, payload } => {
                write!(f, "段 {key} 越界：off={off} len={len} payload={payload}")
            }
            PackError::BadCrc { key, expect, got } => {
                write!(f, "段 {key} 校验失败：记录 crc32={expect:08X}，实算 {got:08X}")
            }
            PackError::DuplicateKey(k) => write!(f, "段 {k} 重复"),
            PackError::AlreadyInitialized => write!(f, "资产包已初始化（不同包被拒绝）"),
            PackError::NotFound { path } => write!(f, "找不到资产包：{path}"),
        }
    }
}

impl std::error::Error for PackError {}

/// 解析后的包视图（**纯结构**，不碰全局——单测可直接用）。
#[derive(Debug)]
pub struct PackView {
    bytes: &'static [u8],
    payload_off: usize,
    rom_crc32: u32,
    rom_size: u32,
    entries: Vec<(u16, u32, u32)>,
}

impl PackView {
    /// 解析包。`expect_rom_crc32` 非 `None` 时校验 ROM 身份。
    pub fn parse(bytes: &'static [u8], expect_rom_crc32: Option<u32>) -> Result<Self, PackError> {
        if bytes.len() < HEADER_LEN {
            return Err(PackError::Truncated {
                need: HEADER_LEN,
                got: bytes.len(),
            });
        }
        let magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if magic != MAGIC {
            return Err(PackError::BadMagic(magic));
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != VERSION {
            return Err(PackError::BadVersion {
                expect: VERSION,
                got: version,
            });
        }
        let rom_crc32 = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let rom_size = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        if let Some(expect) = expect_rom_crc32 {
            if expect != rom_crc32 {
                return Err(PackError::RomMismatch {
                    expect_crc: rom_crc32,
                    got_crc: expect,
                });
            }
        }
        let section_count = u16::from_le_bytes([bytes[16], bytes[17]]) as usize;
        let payload_off = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as usize;
        let idx_end = HEADER_LEN + section_count * ENTRY_LEN;
        if bytes.len() < idx_end {
            return Err(PackError::Truncated {
                need: idx_end,
                got: bytes.len(),
            });
        }
        let mut entries = Vec::with_capacity(section_count);
        for i in 0..section_count {
            let base = HEADER_LEN + i * ENTRY_LEN;
            let key = u16::from_le_bytes([bytes[base], bytes[base + 1]]);
            let off = u32::from_le_bytes([bytes[base + 4], bytes[base + 5], bytes[base + 6], bytes[base + 7]]);
            let len = u32::from_le_bytes([bytes[base + 8], bytes[base + 9], bytes[base + 10], bytes[base + 11]]);
            let crc = u32::from_le_bytes([bytes[base + 12], bytes[base + 13], bytes[base + 14], bytes[base + 15]]);
            let start = payload_off.checked_add(off as usize).ok_or(PackError::BadEntry {
                key,
                off,
                len,
                payload: bytes.len(),
            })?;
            let end = start.checked_add(len as usize).ok_or(PackError::BadEntry {
                key,
                off,
                len,
                payload: bytes.len(),
            })?;
            if end > bytes.len() {
                return Err(PackError::BadEntry {
                    key,
                    off,
                    len,
                    payload: bytes.len(),
                });
            }
            let got = crc32(&bytes[start..end]);
            if got != crc {
                return Err(PackError::BadCrc { key, expect: crc, got });
            }
            if entries.iter().any(|(k, _, _)| *k == key) {
                return Err(PackError::DuplicateKey(key));
            }
            entries.push((key, off, len));
        }
        Ok(PackView {
            bytes,
            payload_off,
            rom_crc32,
            rom_size,
            entries,
        })
    }

    /// 取段（未命中 ⇒ `None`）。
    pub fn get(&self, key: PackKey) -> Option<&'static [u8]> {
        let (_, off, len) = self.entries.iter().find(|(k, _, _)| *k == key.id())?;
        let start = self.payload_off + *off as usize;
        Some(&self.bytes[start..start + *len as usize])
    }

    /// 包声明的 ROM 身份（`(crc32, size)`）。
    pub fn rom_identity(&self) -> (u32, u32) {
        (self.rom_crc32, self.rom_size)
    }

    /// 已解析段数。
    pub fn section_count(&self) -> usize {
        self.entries.len()
    }

    /// 段清单（id/off/len）——`pack-tool list` 用。
    pub fn entries(&self) -> &[(u16, u32, u32)] {
        &self.entries
    }
}

static PACK: OnceLock<PackView> = OnceLock::new();

/// 进程级初始化（幂等：同包重复调用返回 `Ok`）。
///
/// 包字节 `Box::leak` 成 `&'static`——访问器才能返回 `&'static [u8]`，
/// 从而让 180+ 个数据访问点只改 `CONST` → `fn()`，不必把 `&Pack` 穿进每一层。
/// 代价：一次进程泄漏（包体量 MB 级，游戏单实例，可接受）。
pub fn init_from_bytes(bytes: Vec<u8>) -> Result<(), PackError> {
    let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    let crc = u32::from_le_bytes([leaked[8], leaked[9], leaked[10], leaked[11]]);
    let view = PackView::parse(leaked, Some(crc))?;
    match PACK.set(view) {
        Ok(()) => Ok(()),
        Err(_) => Ok(()), // 已初始化：视为幂等成功（同包/异包都只保留首个）
    }
}

/// 从环境变量 `METROID_PACK` 或默认路径加载。
///
/// 默认路径顺序：`$METROID_PACK` → `./assets/metroid.pack` → 可执行文件同级 `metroid.pack`。
pub fn init_from_env() -> Result<(), PackError> {
    let mut cands: Vec<String> = Vec::new();
    if let Ok(p) = std::env::var("METROID_PACK") {
        cands.push(p);
    }
    cands.push("assets/metroid.pack".to_string());
    // 开发/测试便利：编译期记录的源目录（`cargo test` 的 CWD 是各 crate 根，不是工作区根）。
    // 安装后的二进制没有这个目录，命中不到就跳过——不影响发行形态。
    cands.push(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/metroid.pack").to_string());
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("metroid.pack").to_string_lossy().to_string());
            cands.push(dir.join("assets/metroid.pack").to_string_lossy().to_string());
        }
    }
    for c in &cands {
        if let Ok(bytes) = std::fs::read(c) {
            return init_from_bytes(bytes);
        }
    }
    Err(PackError::NotFound {
        path: cands.join(" | "),
    })
}

/// 是否已就绪（**只查状态，不触发加载**）。
///
/// 注意：本函数回答的是「此刻是否已就绪」，而不是「这个包能不能加载」。把它当作
/// 测试的前置门会引入**执行序依赖**——先跑的测试若取过段，`is_ready()` 事后为真；
/// 没跑过则为假，同一个测试因此在并行/单线程下表现不同。测试前置门应改用
/// [`ensure_ready`]。
pub fn is_ready() -> bool {
    PACK.get().is_some()
}

/// 当前已加载资产包的原始字节（未加载时 `None`）。
///
/// 供内容构建与运行时把完整资产包随 ContentPack 分发；返回已泄漏的 `'static`
/// 切片，不复制字节。已加载的包在进程生命周期内不变。
pub fn current_bytes() -> Option<&'static [u8]> {
    PACK.get().map(|view| view.bytes)
}

/// 先按 [`init_from_env`] 的同一候选路径表惰性加载一次，再回答是否就绪。
///
/// 与各取段访问器（`get` → `ensure_loaded`）走同一条加载路径且幂等，因此它的返回值
/// **只取决于包文件是否存在**，与「本次运行中是否已有别的代码取过段」无关。测试前置门
/// 用它而不是 [`is_ready`]，才能让同一测试在串行与并行下得到同一个判定。
pub(crate) fn ensure_ready() -> bool {
    ensure_loaded();
    is_ready()
}

/// 惰性初始化：首次取段时若未就绪，尝试 [`init_from_env`]。
///
/// 二进制入口仍会**显式**调一次 `init_from_env`（fail-fast 退出码 3）；本函数只是
/// 保证单测与工具不必各自记得初始化，且行为与显式初始化完全一致（同一候选路径表）。
fn ensure_loaded() {
    if !is_ready() {
        let _ = init_from_env();
    }
}

/// 取段（未初始化/缺段 ⇒ panic，并打印**如何生成包**）。
pub(crate) fn get(key: PackKey) -> &'static [u8] {
    ensure_loaded();
    match try_get(key) {
        Some(s) => s,
        None if !is_ready() => panic!(
            "资产包未加载：缺少段 `{}`。\n\
             生成方法：cargo run -p pack-tool -- extract --rom \"rom/Metroid (USA).nes\" --out assets/metroid.pack\n\
             （或设置环境变量 METROID_PACK 指向已有包；设计见 docs/spec/data-code-separation.md）",
            key.name()
        ),
        None => panic!(
            "资产包缺少段 `{}`（包版本可能落后于代码）。\n\
             重新生成：cargo run -p pack-tool -- extract --rom \"rom/Metroid (USA).nes\" --out assets/metroid.pack",
            key.name()
        ),
    }
}

/// 取段（未命中 ⇒ `None`，测试用）。
pub(crate) fn try_get(key: PackKey) -> Option<&'static [u8]> {
    PACK.get()?.get(key)
}

/// crc32（IEEE，与 `gates/cli.py` 同多项式；零依赖实现）。
/// `GFX_INFO` 描述子 → 该项在 `gfx.data` 平面里的 `(偏移, 尺寸)`。
///
/// **格式知识在提取侧**：描述子 7 B = `[bank][src lo][src hi][dest lo][dest hi][size lo][size hi]`
/// （`GFXInfo ; 07:C6E0`），尺寸取 `+5..+7` LE，偏移按前序项尺寸累加——
/// 这两条约定只由 `extract.rs` 的 `extract_gfx_info`/`extract_gfx_data` 定义。
pub(crate) fn gfx_block_offs(id: usize) -> Option<(usize, usize)> {
    let info = get(PackKey::GfxInfo);
    if id >= info.len() / 7 {
        return None;
    }
    let mut off = 0usize;
    for i in 0..=id {
        let rec = info.get(i * 7..i * 7 + 7)?;
        let size = usize::from(u16::from_le_bytes([rec[5], rec[6]]));
        if i == id {
            return Some((off, size));
        }
        off += size;
    }
    None
}

/// 项表（`(off u32, len u32)` LE）第 `idx` 项——越界 ⇒ `None`。
pub(crate) fn offs_entry(key: PackKey, idx: usize) -> Option<(u32, u32)> {
    let t = get(key);
    let e = t.get(idx * 8..idx * 8 + 8)?;
    Some((
        u32::from_le_bytes([e[0], e[1], e[2], e[3]]),
        u32::from_le_bytes([e[4], e[5], e[6], e[7]]),
    ))
}

pub fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 合成包构造（与 `extract::write_pack` 同格式，但数据可任意——测的是格式不是 ROM）。
    fn build_pack(rom_crc32: u32, rom_size: u32, sections: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&rom_crc32.to_le_bytes());
        out.extend_from_slice(&rom_size.to_le_bytes());
        out.extend_from_slice(&(sections.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // reserved2
        out.extend_from_slice(&0u32.to_le_bytes()); // reserved3
        let payload_off = (HEADER_LEN + sections.len() * ENTRY_LEN) as u32;
        out.extend_from_slice(&payload_off.to_le_bytes()); // 0x20
        assert_eq!(out.len(), HEADER_LEN);
        let mut off = 0u32;
        for (key, data) in sections {
            out.extend_from_slice(&key.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&crc32(data).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            off += data.len() as u32;
        }
        for (_, data) in sections {
            out.extend_from_slice(data);
        }
        out
    }

    fn leak(v: Vec<u8>) -> &'static [u8] {
        Box::leak(v.into_boxed_slice())
    }

    #[test]
    fn parses_and_returns_sections() {
        let a = vec![1u8, 2, 3, 4];
        let b = vec![9u8; 300];
        let bytes = leak(build_pack(0xDEAD_BEEF, 245_776, &[(1, a.clone()), (2, b.clone())]));
        let p = PackView::parse(bytes, Some(0xDEAD_BEEF)).expect("解析应成功");
        assert_eq!(p.get(PackKey::GfxInfo), Some(&a[..]));
        assert_eq!(p.get(PackKey::GfxData), Some(&b[..]));
        assert_eq!(p.rom_identity(), (0xDEAD_BEEF, 245_776));
        assert_eq!(p.section_count(), 2);
    }

    #[test]
    fn rejects_wrong_rom_identity() {
        let bytes = leak(build_pack(0x1111_2222, 1, &[(1, vec![7u8; 8])]));
        match PackView::parse(bytes, Some(0x3333_4444)) {
            Err(PackError::RomMismatch { expect_crc, got_crc }) => {
                assert_eq!((expect_crc, got_crc), (0x1111_2222, 0x3333_4444));
            }
            other => panic!("应报 RomMismatch，实际 {other:?}"),
        }
    }

    #[test]
    fn rejects_bad_magic_and_version() {
        let mut bytes = build_pack(0, 0, &[(1, vec![0u8; 4])]);
        bytes[0] = b'X';
        match PackView::parse(leak(bytes), None) {
            Err(PackError::BadMagic(_)) => {}
            other => panic!("应报 BadMagic，实际 {other:?}"),
        }
        let mut bytes = build_pack(0, 0, &[(1, vec![0u8; 4])]);
        bytes[4] = 0xFF;
        match PackView::parse(leak(bytes), None) {
            Err(PackError::BadVersion { .. }) => {}
            other => panic!("应报 BadVersion，实际 {other:?}"),
        }
    }

    #[test]
    fn rejects_corrupted_payload() {
        let mut bytes = build_pack(0, 0, &[(1, vec![1u8, 2, 3, 4])]);
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF; // 改一个字节 ⇒ crc 必须报
        match PackView::parse(leak(bytes), None) {
            Err(PackError::BadCrc { key, .. }) => assert_eq!(key, 1),
            other => panic!("应报 BadCrc，实际 {other:?}"),
        }
    }

    #[test]
    fn missing_section_is_none_not_panic() {
        let bytes = leak(build_pack(0, 0, &[(1, vec![5u8; 4])]));
        let p = PackView::parse(bytes, None).expect("解析应成功");
        assert!(p.get(PackKey::GfxData).is_none(), "缺段应为 None（访问器负责 panic）");
    }

    #[test]
    fn crc32_matches_known_vector() {
        // "123456789" 的 IEEE crc32 = 0xCBF43926（标准测试向量）
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
