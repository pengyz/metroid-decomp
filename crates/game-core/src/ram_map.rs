//! game-core::ram_map —— 已自证 RAM 常量图（A 级地址 + B 级语义，证据指针随注）。
//!
//! 纪律（D5/AGENTS §3）：地址经 seed 字节自证=A 级；语义经 trace 行为相关性=B 级；
//! 第三方命名（m1disasm）仅作线索，本模块名字为自证后采用的候选名（台账登记待批量期统一）。

/// asm 命名采纳（链规 17/task-16 流：refs 候选→自证→台账 N-0014+）：

/// PPUMASK_ZP=$FE（refs/m1disasm/SRC/constants_ram.asm:797「Data byte to be loaded into
/// PPU control register 1」；ScreenNmiOff/WriteAndWait 面）。
pub const PPUMASK_ZP: u16 = 0x00FE;

/// PPUCTRL_ZP=$FF（constants_ram.asm:798「Data byte to be loaded into PPU control
/// register 0」；NMI 使能位镜像面）。
pub const PPUCTRL_ZP: u16 = 0x00FF;

/// NMIStatus=$1A（constants_ram.asm:474「0=NMI in progress. anything else, NMI not in
/// progress」）——**成环标志同源**（decomp e3f2473：$C0C9 清/NMI 端置，C0CC 轮询）。
/// `EnemyStatusPreAI`（`constants_ram.asm:633`，zp `$81`）——`UpdateEnemy` 在
/// `JumpEngine` 分派前写入的 status 快照；**AI 例程读它，不是现役 `EnsExtra.status`**。
pub const ENEMY_STATUS_PRE_AI: u16 = 0x0081;

/// `KraidLintCounter`（`constants_ram.asm:649`，zp `$7E`）——Kraid 的 Lint 发射周期计数器
/// （每 2 帧减 1；`$40..=$7F` 是 128 帧停顿段）。asm 注释：**Ridley 也误用了它**。
pub const KRAID_LINT_COUNTER: u16 = 0x007E;

/// `KraidNailCounter`（`constants_ram.asm:650`，zp `$7F`）——Kraid 的 Nail 发射周期计数器
/// （与 Lint 同构，初值 `$60`、低 nibble 判据为 0）。
pub const KRAID_NAIL_COUNTER: u16 = 0x007F;

/// `RidleyFireballCounter`（`constants_ram.asm:651`，zp `$80`）——Ridley 火球周期计数器
/// （Ridley 卡接入时用；与 [`KRAID_LINT_COUNTER`] 同族 asm 全局量）。
pub const RIDLEY_FIREBALL_COUNTER: u16 = 0x0080;

pub const NMI_STATUS: u16 = 0x001A;

/// TitleRoutine=$1F（constants_ram.asm:479「Stores title routine number currently
/// running」；Startup `sty TitleRoutine`（Y=0）——boot/title 态 < $1D 短路面）。
pub const TITLE_ROUTINE: u16 = 0x001F;

/// GameMode=$1D（asm 名；InitBank0 `iny / sty GameMode`=1（title）自证；
/// prg7_engine NMI/CheckPaletteWrite 分派面）。
pub const GAME_MODE: u16 = 0x001D;

/// PaletteDataPending=$1C（constants_ram.asm:476「Pending palette data. Palette # =
/// PaletteDataPending - 1」）。
pub const PALETTE_PENDING: u16 = 0x001C;

/// FrameCount=$2D（constants_ram 内容锚「Increments every frame(overflows every 256
/// frames)」；主循环 `inc FrameCount`）。
pub const FRAME_COUNT: u16 = 0x002D;

/// IntroStarOffset=$C3（constants_ram 内容锚「Contains offset into IntroStarPntr table
/// for twinkle effect」）。
pub const INTRO_STAR_OFFSET: u16 = 0x00C3;

/// VRAMStructBufferIndex=$07A0（constants_ram 内容锚「# of bytes of data in
/// VRAMStructBuffer. #$4F bytes max」）——**RAM watch 面内**（iram $0100-$07FF）。
pub const VRAM_STRUCT_INDEX: u16 = 0x07A0;

/// PPUDataPending=$1B（constants_ram 内容锚「1=not PPU data pending, 1=data pending」
/// （社区注自相矛盾，取 PrepPPUPaletteString 写 1=待写语义））。
pub const PPU_DATA_PENDING: u16 = 0x001B;

/// ScrollX=$FD（constants_ram 内容锚「X value loaded into scroll register」；
/// boot 初始化 `sty $FD`（Y=0）自证）。
pub const SCROLL_X: u16 = 0x00FD;

/// ScrollY=$FC（constants_ram 内容锚「Y value loaded into scroll register」）。
pub const SCROLL_Y: u16 = 0x00FC;

/// ScrollDir=**$49**（constants_ram:530 内容锚「0=Up, 1=Down, 2=Left, 3=Right」）。
/// 【勘误群】旧 frame//samus 域误用 $03（=Temp03_ScrollDir 临时名——L2 单元写面
/// `2 & r($49)`（engine/mod.rs:5961）自证）；$25=MMC1CTRL_ZP/$26=Temp 族同案。
/// 金腿实证（samus-move3 f1100：$49 02→03、$FD 00→0x92——摄像机滚动）。
pub const SCROLL_DIR: u16 = 0x0049;

/// MirrorCntrl=$FA（constants_ram 内容锚「If bit 3 is set, PPU set to horizontal
/// mirroring」；boot 初始化 `sta MirrorCntrl`（$47）自证）。
pub const MIRROR_CNTRL: u16 = 0x00FA;

/// MMC1CTRL_ZP=$25（constants_ram 内容锚「Stores bits to be loaded into MMC1 Register 0」）。
pub const MMC1CTRL_ZP: u16 = 0x0025;

/// Joy1Status=$14（constants_ram 内容锚「These two addresses store all buttons currently
/// being pressed on the two controllers」）。
pub const JOY1_STATUS: u16 = 0x0014;

/// Joy2Status=$15（同上注）。
pub const JOY2_STATUS: u16 = 0x0015;

/// Joy1Change=$12（constants_ram 内容锚「These addresses store any button changes」）。
pub const JOY1_CHANGE: u16 = 0x0012;

/// GamePaused=$31（constants_ram:504 内容锚「0=Game not paused, 1=Game paused」）——
/// `GoMainRoutine` 的 START 开关 `eor #$01` 翻转、`PauseMode` 成功退出时清 0。
pub const GAME_PAUSED: u16 = 0x0031;

/// EndTimer=$010A（dw，constants_ram:812-813「Lower byte of end game escape timer」；
/// `+1`=$010B 高字节）。`PauseMode` 用 `EndTimer+1` 判「逃脱场景中不能退出暂停」。
pub const END_TIMER: u16 = 0x010A;

/// 声态面（SFX/Music 初始化旗——constants_ram 内容锚族）：
/// SFXPaused=$0602（「0=Game not paused, 1=Game paused」）。
pub const SFX_PAUSED: u16 = 0x0602;
/// `PauseSFXStatus ; $0603`（`constants_ram.asm:1005`）：暂停音已播帧数（`< #$12`）。
pub const PAUSE_SFX_STATUS: u16 = 0x0603;
/// SFXNoiseInitFlags=$0680（「Initialization flags for noise SFX」）。
pub const SFX_NOISE_INIT: u16 = 0x0680;
/// SFXSQ1InitFlags=$0681。
pub const SFX_SQ1_INIT: u16 = 0x0681;
/// SFXSQ2InitFlags=$0682（「never used」——社区注）。
pub const SFX_SQ2_INIT: u16 = 0x0682;
/// SFXTriInitFlags=$0683。
pub const SFX_TRI_INIT: u16 = 0x0683;
/// SFXMultiInitFlags=$0684。
pub const SFX_MULTI_INIT: u16 = 0x0684;
/// MusicInitFlags=$0685（「Music init flags」）。
pub const MUSIC_INIT: u16 = 0x0685;
/// MusicLoopFlags=$065D（「Stores flags of music to loop」——9th SFX cycle 临时旗；
/// `EndOrLoopMusic: ; $B3F0` 曲终重复径写入，`RunMusicLoopRoutine: ; $BC36` 消费）。
pub const MUSIC_LOOP: u16 = 0x065D;

/// SamusAge=$687D（asm 名；constants_ram 内容锚「ds 4 ;$687D ;In-game time used for
/// ending. Units of 256 frames」+ $687E/$687F/$6880 进位族——**WRAM 面 4 字节**；
/// UpdateAge `inc SamusAge,x` 面；标题态不触）。
pub const SAMUS_AGE: u16 = 0x687D;

/// SamusGear=$6878（constants_ram 内容锚「Stores power-up items Samus has」——能力
/// 回环位面（T45-4 考证窗核心））。
pub const SAMUS_GEAR: u16 = 0x6878;

/// InitializeStats 清零族（prg0_title `InitializeStats: ; 00:932B`——13 写面）。
/// 【卡 B G3 勘误（A 级——ROM 字节执行探针：$932B 实跑预置 $FF 面 $6871-$6885+
/// $69B2/$69B3，被清零实测=$6876-$6880/$6883/$69B3，$69B2 不动）】旧 0x6871/0x6874/
/// 0x6876/0x6877/0x69B2 系常数表错位（constants_ram.asm:1207-1221：SamusStat00=$6876/
/// EnergyTankCount=$6877/SamusGear=$6878/MissileCount=$6879/MaxMissiles=$687A/
/// AtEnding=$6883——与探针逐位吻合）。
pub const SAMUS_STAT00: u16 = 0x6876;
pub const ENERGY_TANK_COUNT: u16 = 0x6877;
pub const MISSILE_COUNT: u16 = 0x6879;
/// `MissileToggle=$010E`（`constants_ram.asm:840`）：0=普通弹 1=导弹。
pub const MISSILE_TOGGLE: u16 = 0x010E;
pub const MAX_MISSILES: u16 = 0x687A;
/// `EndingType`（`refs/m1disasm/SRC/constants_ram.asm:1223`，`$6872`）。
pub const ENDING_TYPE: u16 = 0x6872;
pub const AT_ENDING: u16 = 0x6883;
/// SamusStat0B dw=$6881（死亡/通关计数——InitializeGame 每次 inc）。
pub const SAMUS_STAT0B: u16 = 0x6881;
/// KraidStatueStatus=$687B/RidleyStatueStatus=$687C（constants_ram.asm:1212-1213）。
pub const KRAID_STATUE_STATUS: u16 = 0x687B;
pub const RIDLEY_STATUE_STATUS: u16 = 0x687C;
/// `StatuesBridgeIsSpawned`（`constants_ram.asm:1334`，bit7=桥已生成）。
pub const STATUES_BRIDGE_SPAWNED: u16 = 0x0054;
/// NumberOfUniqueItems=$6886/UniqueItemHistory=$6887 ds $100（constants_ram.asm:1234-1237）。
pub const NUMBER_OF_UNIQUE_ITEMS: u16 = 0x6886;
pub const UNIQUE_ITEM_HISTORY: u16 = 0x6887;
/// PasswordByte=$6988 ds $12/PasswordChar=$699A ds $18（constants_ram.asm:1237-1261；
/// $6988 面=ROM 字节执行铁证——密码族 1014 组对拍）。
pub const PASSWORD_BYTE: u16 = 0x6988;
pub const PASSWORD_CHAR: u16 = 0x699A;
/// NARPASSWORD=$69B2（=0/1 无敌 Samus 旗——旧 AT_ENDING 误占此址已勘误）。
pub const NAR_PASSWORD: u16 = 0x69B2;
/// Samus.animFrame=$0303/Samus.x=$030E（constants_ram.asm:210-232 结构体面）。
pub const SAMUS_ANIM_FRAME: u16 = 0x0303;
pub const SAMUS_X: u16 = 0x030E;
/// SpritePagePos=$5B/ObjectCntrl=$6B（constants_ram zp 面——InitializeGame 清零四件）。
pub const SPRITE_PAGE_POS: u16 = 0x005B;
pub const OBJECT_CNTRL: u16 = 0x006B;
/// BankSwitchPending=**$24**（【$24/$28 erratum 修正】InitializeStats 尾 `a9 02 85 24 60`
/// （`lda #$02/sta $24/rts`）A 级铁证；$28=SwitchUpperBits（prg7:1319-1324 独立常量）。
/// 旧 0x0028 误形致写读双方同错位（win3seq 双腿实证：金 $24=02/我 $28=02）——
/// docs/findings/move-drift-iteration-scheduling.md 随件。
pub const BANK_SWITCH_PENDING: u16 = 0x0024;

/// UpdatingSamusProjectile=$71（constants_ram:600 内容锚「0=not updating, 1=updating
/// samus projectile」——`IsBlastTile ; 07:E9BE` 首件 `ldy UpdatingSamusProjectile / beq @RTS`
/// 的门：**非弹更新径下可炸瓦（$80-$9F）一律固实**）。
pub const UPDATING_SAMUS_PROJECTILE: u16 = 0x0071;

/// InArea=$74（constants_ram 内容锚「Samus is in the following area」）。
pub const IN_AREA: u16 = 0x0074;

/// SamusInvincibleDelay=$70（constants_ram 内容锚「Samus's invincibility frames delay
/// counter」——受击 50 帧闪烁面）。
pub const SAMUS_INVINCIBLE_DELAY: u16 = 0x0070;
/// SamusKnockbackDir=$72（内容锚「#\$00=Push left/#\$01=Push right/#\$FF=No push」）。
pub const SAMUS_KNOCKBACK_DIR: u16 = 0x0072;
/// SamusKnockbackIsBomb=$73（内容锚「bit 7: 0=hurt, 1=bombed」）。
pub const SAMUS_KNOCKBACK_IS_BOMB: u16 = 0x0073;
/// SamusKnockbackIsBomb77=$77（内容锚「set to SamusKnockbackIsBomb」——镜像面）。
pub const SAMUS_KNOCKBACK_IS_BOMB77: u16 = 0x0077;

/// SamusInLava=$64（constants_ram 内容锚「#\$01=Samus in lava, #\$00=She is not」）。
pub const SAMUS_IN_LAVA: u16 = 0x0064;

/// HealthChange=$6E（内容锚「Amount to add/subtract from Health」——dw 双字节）。
/// `Samus` 血量低位（`constants_ram.asm:806` `Health`）；高字节 = `+1`。BCD。
/// 属 Samus 资源面（`$0106/$0107` 在 `Samus` 结构体之外，与 `$0316` 同理）。
pub const SAMUS_HEALTH: u16 = 0x0106;
pub const HEALTH_CHANGE: u16 = 0x006E;

/// SamusHurt010F=$010F（`constants_ram.asm:841`「never read. takes on different values
/// depending on how samus was hit.」）——**原版只写不读的 quirk**，D4 保真保留：
/// `CollisionDetectionEnProjectile_ReactToCollisionWithSamus ; 07:F2ED` 非螺旋转写 `$80`。
pub const SAMUS_HURT_010F: u16 = 0x010F;

/// MetroidOnSamus=$92（constants_ram 内容锚「#\$01=Metroid on Samus, #\$00=Metroid not
/// on Samus」——蓝化面（CD6D 链尾件））。
pub const METROID_ON_SAMUS: u16 = 0x0092;

/// SamusGear 位组（constants.asm 内容锚逐位）：BOMBS=01/HIGHJUMP=02/LONGBEAM=04/
/// SCREWATTACK=08/MARUMARI=10/VARIA=20/WAVEBEAM=40/ICEBEAM=80。
pub mod gear {
    pub const BOMBS: u8 = 0x01;
    pub const HIGHJUMP: u8 = 0x02;
    pub const LONGBEAM: u8 = 0x04;
    pub const SCREWATTACK: u8 = 0x08;
    pub const MARUMARI: u8 = 0x10;
    pub const VARIA: u8 = 0x20;
    pub const WAVEBEAM: u8 = 0x40;
    pub const ICEBEAM: u8 = 0x80;
}

/// CurrentBank=$23（asm 名；c4de 面 `sty CurrentBank` 自证）。
pub const CURRENT_BANK: u16 = 0x0023;

/// SwitchUpperBits=$28（asm 名；BankSwitch `lda SwitchUpperBits/and #$18/ora` 面）。
pub const SWITCH_UPPER: u16 = 0x0028;

/// JustInBailey=$69B3（asm 名；constants_ram 内容锚「0 = Samus has suit, 1 = Samus is
/// without suit」——WRAM 面；InitTitleGFX `lda JustInBailey/beq` 门）。
pub const JUST_IN_BAILEY: u16 = 0x69B3;

/// TimerDelay=$29（constants_ram 内容锚「Count down from 9 to 0. Decremented every frame」
/// ——10 帧预分频）。
pub const TIMER_DELAY: u16 = 0x0029;
/// Timer1=$2A（「Decremented every frame after set」）。
pub const TIMER1: u16 = 0x002A;
/// Timer2=$2B（同上）。
pub const TIMER2: u16 = 0x002B;
/// Timer3=$2C（「Decremented every 10 frames after set」）。
pub const TIMER3: u16 = 0x002C;
/// RandomNumber1=$2E（「Random numbers used throughout the game」）。
pub const RANDOM1: u16 = 0x002E;
/// RandomNumber2=$2F（同上）。
pub const RANDOM2: u16 = 0x002F;

/// PageIndex=$4B（constants_ram 内容锚「Index to object data」）。
pub const PAGE_INDEX: u16 = 0x004B;
/// `$5A RoomNumber`——当前房间号（`constants_ram.asm:567`；`$FF`=未定义房间）。
pub const ROOM_NUMBER: u16 = 0x005A;

/// IsSamus=$55（constants_ram 内容锚「1=Samus object being accessed, 0=not Samus」）。
pub const IS_SAMUS: u16 = 0x0055;

/// Samus.status=$0300（`.struct Object` 首字段内容锚「Status of object. 0=object slot
/// not in use」+位 7=站立旗（GoSamusHandler `bmi` 面））。
pub const SAMUS_STATUS: u16 = 0x0300;

/// SamusDir=$4D（asm 名；SamusStand `sta SamusDir`（「1=left, 0=right」注）+
/// SamusRun `ldx SamusDir` 字节自证 `a6 4d`——【速核更正第 3 案】假设 $031A 作废）。
/// `$004C` = `ItemIndex`（asm `constants_ram.asm:559 ItemIndex db ;$4C`）——**本仓无消费者**：
/// Rust 侧道具扫描/唯一性判定都走 typed 视图，不经过这一格。`nes_map.json` 里它落在那条
/// `$004C-$004E` 的 undeclared 段中，`$004D`/`$004E` 各有真读写点，`$004C` 没有。
/// 见 `docs/findings/room-load-pixel-deferral.md`「两条曾被踩错的措辞」。
pub const ITEM_INDEX_UNMODELED_NOTE: () = ();

pub const SAMUS_DIR: u16 = 0x004D;

/// SamusJumpDsplcmnt=$030F（字节自证 `ac 0f 03`（SamusRun `ldy SamusJumpDsplcmnt`）
/// ——跳跃位移面（$18/$20 阈值族）。
pub const SAMUS_JUMP_DISP: u16 = 0x030F;

/// DoorEntryStatus=$56（constants_ram 内容锚「0=Not in door, 1=In right door, 2=In
/// left door, 3=Scroll up…」）。
pub const DOOR_ENTRY_STATUS: u16 = 0x0056;
pub const DOOR_SCROLL_STATUS: u16 = 0x0057;

/// DoorDelay=$59（内容锚「Number of frames to delay when Samus entering/exiting doors」）。
pub const DOOR_DELAY: u16 = 0x0059;

/// SamusHorzSpeedMax=$0316（内容锚「Used to calc maximum horizontal speed Samus can
/// reach」——R-mv 跑速面）。
pub const SAMUS_HORZ_SPEED_MAX: u16 = 0x0316;


/// SamusOnElevator=$0307（=Samus.data07；内容锚「0=Samus not on elevator, 1=on」）。
pub const SAMUS_ON_ELEVATOR: u16 = 0x0307;

/// OnFrozenEnemy=$7D（内容锚「#$01=Samus standing on frozen enemy」）。
pub const ON_FROZEN_ENEMY: u16 = 0x007D;

/// Samus.radiusY=$0301（`.struct Object` radiusY——N-0032 同构族）。
pub const SAMUS_RADIUS_Y: u16 = 0x0301;
/// Samus.radiusX=$0302（`.struct Object` radiusX）。
pub const SAMUS_RADIUS_X: u16 = 0x0302;
/// Samus.hi=$030C（`.struct Object` hi（constants_ram:236）——x 第 9 位/名表位；字节锚
/// bank07:F186 `BD 0C 03`。**勘误**：旧 physics.rs 误 $307（「域址随核」未决）。
pub const SAMUS_HI: u16 = 0x030C;
/// Samus.isHit=$030A（constants_ram:228「Samus hit by enemy」——MoveSamus± 碰撞判位
/// `and #$41/cmp #$40|#$41`）。
pub const SAMUS_IS_HIT: u16 = 0x030A;
/// SamusScrX=$51（「Samus x position on screen」——滚动跟随阈值面（右 $8F/左 $71））。
/// （SAMUS_SCR_X 已有——见下。）
/// `RoomPtr`（`constants_ram.asm:508` `RoomPtr dw ;$33`——当前房间指针低/高字节，
/// 结局径 `sty RoomPtr` 清 0；`CopyAreaPointers` 消费）。
pub const ROOM_PTR: u16 = 0x0033;
pub const SAMUS_DOOR_DIR: u16 = 0x004E;
pub const MAP_POS_X: u16 = 0x0050;
pub const MAP_POS_Y: u16 = 0x004F;
pub const SAMUS_DOOR_DATA: u16 = 0x0058;
pub const OBJECT_COUNTER: u16 = 0x0065;
pub const SCROLL_BLOCK_NT3: u16 = 0x006C;
pub const SCROLL_BLOCK_NT0: u16 = 0x006D;
pub const ITEM_ROOM_MUSIC_STATUS: u16 = 0x0079;
/// `KraidRidleyPresent db ;$6987`（constants_ram.asm:1234）——#$01=Kraid/Ridley 在场。
pub const KRAID_RIDLEY_PRESENT: u16 = 0x6987;

/// Samus.y=$030D（`.struct Object` y——「Object y position in room」）。
pub const SAMUS_Y: u16 = 0x030D;

/// MainRoutine=$1E（constants_ram.asm:478「5 = Game paused, 3 = Game engine running」）。
pub const MAIN_ROUTINE: u16 = 0x001E;

/// Samus 屏幕 X 坐标。
/// 语义证据（B 级）：samus-move3 trace——右行窗口 0x00→8E、左行 8F→70（单调随行向变化）；
/// 地址证据（A 级）：m1disasm constants_ram.asm 线索 $51 + seed 移动反应面（G4 findings A4）。
pub const SAMUS_SCR_X: u16 = 0x0051;

/// Samus 屏幕 Y 坐标。
/// 语义证据（B 级）：samus-move3 trace——过门后下落 B1→B9→C1 稳定（y 随下落增大）。
pub const SAMUS_SCR_Y: u16 = 0x0052;

/// 垂直亚像素累加器。
/// 地址证据（A 级）：seed bank07:E3DA `8D 10 03` STA $0310（metroid.asm:105413）。
pub const SAMUS_SUBPIXEL_Y: u16 = 0x0310;

/// 水平亚像素累加器。
/// 地址证据（A 级）：seed bank07:E43E `8D 11 03` STA $0311（metroid.asm:105458）。
/// 语义证据（B 级）：右行稳态 0x40 恒相位、停步后 0x80/50/70 游走（亚像素特征）。
pub const SAMUS_SUBPIXEL_X: u16 = 0x0311;

/// 垂直速度线性计数器。
/// 地址证据（A 级）：seed bank07:E2FD `8D 12 03` STA $0312（metroid.asm:105317）。
pub const SAMUS_SPEED_SUBPIXEL_Y: u16 = 0x0312;

/// 水平速度线性计数器。
/// 地址证据（A 级）：seed bank07:E400 `8D 13 03` STA $0313（metroid.asm:105429）。
/// 语义证据（B 级）：右行稳态恒 0x80（等速相位）、左行 0xD0（反向速度态）。
pub const SAMUS_SPEED_SUBPIXEL_X: u16 = 0x0313;

/// 跳跃起点垂直位移（补码像素计）。
/// 地址证据（A 级）：m1disasm 线索 $030F（Samus.data0F）+ seed 跳跃例程引用；
/// 语义证据（B 级）：trace FF→F7→EF 递增位移后稳定（落地）。

/// UpdateSamus 例程入口（显示/移动总控）。
/// 地址证据（A 级）：seed bank07:CC0D `A2 00` LDX #$00（metroid.asm:101625），
/// 被 bank07:CB33 `JSR sub_CC0D`（metroid.asm:101522）调用。
pub const UPDATE_SAMUS_ENTRY: u16 = 0xCC0D;

/// 跳跃引擎分发表入口（ASL A 取 word 跳转）。
/// 地址证据（A 级）：seed bank07:C27C（metroid.asm:100448）；调用点 C13E/CC1F/CC7A。
pub const JUMP_ENGINE_ENTRY: u16 = 0xC27C;

/// 垂直速度整数部（有符号 16 位的高字节；与 SAMUS_SPEED_SUBPIXEL_Y 构成 frac+int）。
/// 地址证据（A 级）：seed bank07:E3B1 `AD 08 03` / E3B6 `8D 08 03`（metroid.asm:105395±）。
pub const SAMUS_SPEED_Y_INT: u16 = 0x0308;

/// 水平速度整数部（与 SAMUS_SPEED_SUBPIXEL_X 构成 frac+int）。
/// 地址证据（A 级）：seed bank07:E40D `6D 09 03` / E410 `8D 09 03`。
pub const SAMUS_SPEED_X_INT: u16 = 0x0309;

/// 垂直加速度增量输入。
/// 地址证据（A 级）：seed bank07:E3AB `6D 14 03` ADC $314。
pub const SAMUS_ACCEL_Y: u16 = 0x0314;

/// 水平加速度增量输入。
/// 地址证据（A 级）：seed bank07:E3FD `6D 15 03` ADC $315。
pub const SAMUS_ACCEL_X: u16 = 0x0315;

/// 水平最大速度来源输入（经 sub_E449 生成幅值钳位上限）。
/// 地址证据（A 级）：seed bank07:E3E5 `AD 16 03` LDA $316。
pub const SAMUS_MAXSPEED_X_SRC: u16 = 0x0316;

/// 垂直速度整数钳位常量（积分器语义，A 级指令证据）。
/// seed bank07:E3C3 `C9 06`（负向限幅 -6，LDX #$FA）/ E3C9 `C9 05`（正向限幅 5）。
pub const SAMUS_SPEED_Y_CLAMP_POS: i8 = 5;
pub const SAMUS_SPEED_Y_CLAMP_NEG: i8 = -6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram_map_addresses_match_evidence() {
        // 防手滑回归：地址改动必须连带证据指针更新（本测试=最小锚）
        assert_eq!(SAMUS_SCR_X, 0x51);
        assert_eq!(SAMUS_SCR_Y, 0x52);
        assert_eq!(SAMUS_SUBPIXEL_Y, 0x310);
        assert_eq!(SAMUS_SUBPIXEL_X, 0x311);
        assert_eq!(SAMUS_SPEED_SUBPIXEL_Y, 0x312);
        assert_eq!(SAMUS_SPEED_SUBPIXEL_X, 0x313);
        assert_eq!(UPDATE_SAMUS_ENTRY, 0xCC0D);
        assert_eq!(JUMP_ENGINE_ENTRY, 0xC27C);
        assert_eq!(SAMUS_SPEED_Y_INT, 0x308);
        assert_eq!(SAMUS_SPEED_X_INT, 0x309);
        assert_eq!(SAMUS_ACCEL_Y, 0x314);
        assert_eq!(SAMUS_ACCEL_X, 0x315);
        assert_eq!(SAMUS_MAXSPEED_X_SRC, 0x316);
    }

    /// asm 命名采纳常量的地址自证锁（N-0014/15/16：constants_ram.asm 797/798/474 注址）。
    #[test]
    fn boot_face_constants_match_asm_addresses() {
        assert_eq!(PPUMASK_ZP, 0x00FE); // constants_ram.asm:797
        assert_eq!(PPUCTRL_ZP, 0x00FF); // constants_ram.asm:798
        assert_eq!(NMI_STATUS, 0x001A); // constants_ram.asm:474
    }
}

/// FlashScreen=$C0（:734「#$01=Flash screen during crosshairs routine」）。
pub const FLASH_SCREEN: u16 = 0x00C0;

/// `MotherBrainStatus`（`$0098`，`constants_ram.asm:708`）——`$00`=MB 不在房内、
/// `$01`=在房内…`#$0A`=已死。`GameEngine ; 07:C92A` 的死亡收尾读它决定
/// 「直接 GameOver」还是「40 帧后 GameOver」（`prg7_engine.asm:2063-2080`）。
pub const MOTHER_BRAIN_STATUS: u16 = 0x0098;

/// `MotherBrainQtyHits`（`$0099`，`constants_ram.asm:717`）——union 同址三义：
/// 存活期=命中计数（32 击死）、消融期=`DeathStringID`、已死期=`TimeBombCounter`（`-$80`→0）。
pub const MOTHER_BRAIN_QTY_HITS: u16 = 0x0099;
/// `MotherBrainAnimBrainDelay`（`$009A`）——union：消融期同址为 `DeathInstrID`。
pub const MOTHER_BRAIN_BRAIN_DELAY: u16 = 0x009A;
/// `MotherBrainAnimEyeDelay`（`$009B`，bit7=眼闭）。
pub const MOTHER_BRAIN_EYE_DELAY: u16 = 0x009B;
/// `MotherBrainAnimFrameTableID`（`$009C`）。
pub const MOTHER_BRAIN_FRAME_ID: u16 = 0x009C;
/// `MotherBrainHi`（`$009D`）。
pub const MOTHER_BRAIN_HI: u16 = 0x009D;
/// `MotherBrainIsHit`（`$009E`）。
pub const MOTHER_BRAIN_IS_HIT: u16 = 0x009E;
/// `MotherBrainFlashDelay`（`$009F`）——受击闪烁/消融批次共用的延时。
pub const MOTHER_BRAIN_FLASH_DELAY: u16 = 0x009F;
/// `EndTimerEnemyHi`（`$010C`，`constants_ram.asm:837`）。
pub const END_TIMER_ENEMY_HI: u16 = 0x010C;
/// `EndTimerEnemyIsEnabled`（`$010D`，`constants_ram.asm:838`）。
pub const END_TIMER_ENEMY_ENABLED: u16 = 0x010D;

/// RoomRAM 高字节里的名表页位（$6000/$6400 两页之差 = $0400）。
pub const NAMETABLE_BIT: u16 = 0x0400;
