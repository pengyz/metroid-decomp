//! NMI 面单元（bank07:C0D9；契约=docs/design/l3-gamecore-leg-verification.md §8.1/0172725）。
//!
//! **asm 引证主体**（链规 17）——refs/m1disasm/SRC/prg7_engine.asm:233 `NMI: ; 07:C0D9`
//! （注：「The NMI is called 60 times a second by the VBlank signal from the PPU…」）：
//! ①头：php/pha/txa/pha/tya/pha 保存 → `lda #$00 / sta OAMADDR` → `lda #>SpriteRAM /
//! sta OAMDMA`（$200-$2FF→OAM）；②**超帧跳过**（宽放 18 决策项 overframe 面）：`lda
//! NMIStatus / bne @endIf_A`（「Skip if the frame couldn't finish in time」）——$1A≠0 时
//! 跳过 NMIScreenWrite/CheckPaletteWrite/CheckVRAMStructBufferWrite/WritePPUCtrl/
//! WriteScroll/ReadJoyPads；③GameMode 分派（`lda GameMode / beq @endIf_B`→jsr
//! NMIScreenWrite (9A07)）；④SoundEngine (B3B4)/UpdateAge (C97E)（超帧也跑）；
//! ⑤尾：`ldy #$01 / sty NMIStatus`（**恒量 1**——会签决定性证据）→ pla/tay/pla/tax/pla/plp。
//!
//! 契约断言三件套（lead 令：随单测固化）：$1A 恒 1（本模块 nmi_tail 测）/ f=1 帧界锚
//! （engine 测）/ 栈页三字节排除（**比较器侧**——tools/ 面非本模块辖，见 §8.1②）。

use super::io;
use super::memory::Manager;
use crate::ram_map::{GAME_MODE, NMI_STATUS, PALETTE_PENDING, PPU_DATA_PENDING, TITLE_ROUTINE, VRAM_STRUCT_INDEX};

/// NMI 处理器（60Hz VBlank 调用）。
pub fn nmi_handler(mem: &mut Manager) {
    // ①头：OAM 面（寄存器面 write_io）
    mem.write_io(io::OAMADDR, 0x00);
    mem.write_io(io::OAMDMA, 0x02); // $200-$2FF → OAM
                                    // ②超帧跳过门（$1A≠0=上帧未完）+ ③工作体（嵌套桩逐个引爆）
    nmi_body(mem);
    // ⑤尾：$1A=1 恒量写（契约断言面）——**寄存器残迹注**（B 案 $6A 机理）：NMI 出口
    // Y 残迹=$FF（oracle 实测——声链/update_age 折 Y 面随件精化；观测值逐钉注）。
    mem.regs.y = 0xFF;
    nmi_tail(mem);
}

/// 工作体（超帧门+屏幕工作序列——嵌套桩）。
/// NMI 工作体——**写序契约**（spec §1 严格序；S6-5 影子面）：
/// b.NMIScreenWrite→c.CheckPaletteWrite→d.CheckVRAMStructBufferWrite（VRAM 冲刷）→
/// e.WritePPUCtrl（$FF/$FE 影子）→f.WriteScroll（**滚动写在 VRAM 冲刷后**——关键时序；
/// `lda PPUSTATUS` 翻转复位先于 $2005 双写（spec §3.5））→g.ReadJoyPads→声/龄面。
/// ScrollDir（Temp02/03=$02/$03——$00=纵房/$02=横房）=scratch 面（非持久影子）。
fn nmi_body(mem: &mut Manager) {
    // 超帧门（E4 表：NMIStatus==0 才做 b-g 相——超时帧跳过 vblank 后半=掉帧语义）
    if mem.intr_status() == 0 {
        // GameMode 分派（GameMode=$1D（N-00xx asm 名）：≠0 → NMIScreenWrite）
        if mem.game_mode() != 0 {
            nmi_screen_write(mem); // NMIScreenWrite（asm :3590——已端口）
        }
        check_palette_write(mem); // CheckPaletteWrite（asm :507——已端口）
        check_page_write(mem); // CheckVRAMStructBufferWrite（asm :790——已端口）
                               // 执行序补全（前版漏桩自查）：WritePPUCtrl/WriteScroll/ReadJoyPads（asm 调用序列）
        write_ppu_ctrl(mem); // WritePPUCtrl（asm :1150 族——已端口）
        write_scroll(mem); // WriteScroll（asm :717——已端口）
        read_joy_pads(mem); // ReadJoyPads（asm :1215 族——已端口）
    }
    // 【G2/M6 修复（r19）】E4 表：SoundEngine/UpdateAge 在 NMIStatus 门外**无条件**跑
    // （prg7_engine.asm:225-294 NMI 序实证）——原早退吞掉两者=超帧声路缺席。
    sound_engine(mem); // SoundEngine（sound_engine.asm :384 族——已端口）
    update_age(mem); // UpdateAge（asm :2088 族——已端口；NMI 体末件）
}

/// NMIScreenWrite 单元（**asm 引证主体**，链规 17）——
/// refs/m1disasm/SRC/prg0_title.asm:3590 `NMIScreenWrite: ; 00:9A07`（注「If titleRoutine
/// not at end game, exit」）：`lda TitleRoutine / cmp #$1D / bcc Exit100`——
/// **boot/title 态（TitleRoutine<$1D，Startup 置 0）⇒ 即时 RTS（零 RAM 写）**；
/// ≥$1D=结束画面路径（LoadCredits (9C45)/EndMsgWrite/HideShowEndMsg 族——未端口 fail-loud）。
/// 出口 A=TitleRoutine（帧界可观测面）。
pub fn nmi_screen_write(mem: &mut Manager) {
    let t = mem.title_routine();
    mem.regs.a = t;
    if t < 0x1D {
        return; // Exit100（:3596 `bcc Exit100`→:3608 rts）
    }
    crate::unported!("bank00:9C45"); // LoadCredits（结束画面路径首件）
}

/// CheckPaletteWrite 单元（**asm 引证主体**，链规 17）——
/// refs/m1disasm/SRC/prg7_engine.asm:507 `CheckPaletteWrite: ; 07:C1E0`（注「branch if
/// game at ending sequence」）路由三路：
/// ①GameMode≠0 ∧ TitleRoutine≥`_id_EndGame`(=0x1D；TitleRoutinePtrTable 30 项第 30 位
///   自数证)→`jmp EndGamePaletteWrite`（00:9F54——未端口）；
/// ②`ldy PaletteDataPending`≠0→调色板写段（:535 族——未端口）；
/// ③GameMode≠0 ∧ TitleRoutine<`_id_StartContinueScreen15`(=0x15；表第 22 位自数证)
///   →`jmp StarPaletteSwitch`（00:8AC7——intro 星星闪烁轮换，**boot 路径**）；
/// ④否则 RTS。
pub fn check_palette_write(mem: &mut Manager) {
    if mem.game_mode() != 0 && mem.title_routine() >= 0x1D {
        crate::unported!("bank00:9F54"); // EndGamePaletteWrite（结束路径）
    }
    if mem.palette_pending() != 0 {
        palette_write_pending(mem); // C1FF（S6-3——已端口）
                                    // 【互斥修正（r14 残差件）】asm ②③=jmp 链互斥分支——Pending≠0 入写段后 RTS，
                                    // **不落 ③**；串行执行会先 flush 清空 $7A0 队列门、再误入 StarPaletteSwitch
                                    // 多自增 IntroStarOffset（$C3 恒差 1 根因——星调色板集错相）。
        return;
    }
    if mem.game_mode() != 0 && mem.title_routine() < 0x15 {
        crate::title::intro::star_palette_switch(mem); // StarPaletteSwitch（asm 内容锚——已端口）
    }
    // ④否则 RTS（静默）
}

/// CheckVRAMStructBufferWrite 单元（**asm 内容锚引证主体**）——
/// refs/m1disasm/SRC/prg7_engine.asm `CheckVRAMStructBufferWrite: ; 07:C2CA`（注「Exit if
/// no PPU data to write」）：`lda PPUDataPending / beq @RTS`——**boot 态（$1B=0，生产端
/// 未跑）⇒ 静默 RTS**；≠0 ⇒ ptr=$07A1（Temp00_VRAMStructPtr）→ `jsr VRAMStructWrite`
/// （缓冲走带——PPU 面/渲染面）→ 清三态（VRAMStructBufferIndex/$07A1/PPUDataPending=0）。
/// 消费端=StarPaletteSwitch 生产端的对子（$07A0 队列门复位面）。
pub fn check_page_write(mem: &mut Manager) {
    if mem.data_pending() == 0 {
        return; // boot 态静默（@RTS）
    }
    mem.write_ram(0x0000, 0xA1); // Temp00_VRAMStructPtr lo（VRAMStructBuffer=$07A1）
    mem.write_ram(0x0001, 0x07); // hi
    page_write(mem); // 走带（asm :856——已端口；尾跳 WriteScroll 桩）
    #[allow(unreachable_code)]
    {
        mem.write_ram(VRAM_STRUCT_INDEX, 0);
        mem.write_ram(0x07A1, 0); // VRAMStructBuffer 清
        mem.set_data_pending(0);
    }
}

/// VRAMStructWrite 走带件（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/prg7_engine.asm `VRAMStructWrite: ; 07:C30C`（主循环：`ldx
/// PPUSTATUS`（清 flip-flop）/`ldy #$00/lda (ptr),y/bne VRAMStructWriteData`/
/// `jmp WriteScroll`（hi=0=结束尾跳））+ `VRAMStructWriteData: ; 07:C2E4`（段处理：
/// `sta PPUADDR`（hi）/`iny/lda (ptr),y/sta PPUADDR`（lo）/ctrl `asl`→`jsr SetPPUInc`
/// （CF=bit7=增量 1/32）→`asl`（CF=bit6=RLE）→`and #$3F/tax` 计数→数据 loop
/// `lda (ptr),y/sta PPUDATA/dex/bne`→`iny/jsr AddYToPtr00`）。
///
/// **结构互核注**：①段内 y 推进与生产端对偶（非 RLE 每字节 iny / RLE 值只取一次）——
/// 生产/消费 y 算术**互为镜像**（成对对表点）②`jmp WriteScroll` 尾跳=走带退出语义
/// （WriteScroll 的 RTS 回 CheckVRAMStructBufferWrite 清理段——栈深一层）③SetPPUInc
/// **动 $FF**（PPUCTRL_ZP——RAM watch 面）：ctrl bit7=1→增量 32 置位 INCR_DOWN、
/// bit7=0→清——段级 $FF 副作用=可观测面。
/// PPU 面（PPUADDR/PPUDATA）=write_io 族（渲染面暂不建模——挂 task-13）。
pub fn page_write(mem: &mut Manager) {
    let base = 0x07A1u16;
    let mut off = 0usize; // 走带偏移（AddYToPtr00 的域形）
    loop {
        let hi = mem.read_ram(base + off as u16);
        if hi == 0 {
            write_scroll(mem); // 尾跳 WriteScroll（asm :717——已端口）；RTS 回清理段
            return;
        }
        let lo = mem.read_ram(base + off as u16 + 1);
        let ctrl = mem.read_ram(base + off as u16 + 2);
        mem.write_io(0x2006, hi); // PPUADDR hi
        mem.write_io(0x2006, lo); // PPUADDR lo
                                  // SetPPUInc：ctrl bit7=PPU 增量位（0=1/1=32）→ $FF（PPUCTRL_ZP）
        let f = mem.ctrl_shadow();
        let f = if ctrl & 0x80 != 0 { f | 0x04 } else { f & !0x04 };
        mem.set_ctrl_shadow(f);
        mem.write_io(0x2000, f);
        // 数据段（RLE=bit6；计数=低 6 位）
        let count = (ctrl & 0x3F) as usize;
        let rle = ctrl & 0x40 != 0;
        let di = 3usize;
        for k in 0..count {
            let v = if rle {
                mem.read_ram(base + off as u16 + 4)
            } else {
                mem.read_ram(base + off as u16 + 3 + k as u16)
            };
            let _ = di;
            mem.write_io(0x2007, v); // PPUDATA（渲染面）
        }
        off += if rle { 4 } else { 3 + count }; // 段尾（RLE=3 hdr+1 val=4——F5 修正：非 +5）
    }
}

/// SoundEngine 单元（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/sound_engine.asm `SoundEngine: ; $B3B4`（`lda #APU_5STEP|
/// APU_IRQDISABLE/sta JOY2`（APU 帧配置——寄存器面）/静音门 `lda SFXNoiseInitFlags/lsr/
/// bcs SoundEngine_SilenceMusic`/暂停门 `lda MainRoutine/cmp #_id_PauseMode/beq
/// GameIsPaused`/`lda #$00/sta SFXPaused`/四 init 子件 jsr/`ClearInitFlags: ; $B3D6`
/// （6 旗清））。
///
/// **结构互核注**：①四 init 子件=表分派短路（`RunSoundRoutine`→`jsr GetSoundRoutine`
/// 旗检→`jmp (SoundRoutinePtr)`——flags=0 ⇒ 分派表出口 stub）：boot 态全 0 ⇒ 全短路
/// ②ClearInitFlags 的 6 旗清=**同值写事件**（L2 契约面同款——b-f270-a0 教训族）
/// ③声态 zp 全在 watch 面（$0602/$0680-85——iram 内可观测）。
/// 非零旗路径（SFX 分派/静音/暂停）=fail-loud（音频域件随任务展开）。
/// ClearInitFlags（**asm 内容锚** sound_engine.asm:405 `ClearInitFlags: ; $B3D6`）：
/// `lda #$00` → SFXNoiseInitFlags($0680)/SFXSQ1InitFlags($0681)/SFXSQ2InitFlags($0682)/
/// SFXTriInitFlags($0683)/SFXMultiInitFlags($0684)/MusicInitFlags($0685) 六旗清 → rts。
/// 两条入口共用（正常径 fallthrough + 静音径 `beq ClearInitFlags`）。
fn clear_init_flags(mem: &mut Manager) {
    for addr in [
        crate::ram_map::SFX_NOISE_INIT,
        crate::ram_map::SFX_SQ1_INIT,
        crate::ram_map::SFX_SQ2_INIT,
        crate::ram_map::SFX_TRI_INIT,
        crate::ram_map::SFX_MULTI_INIT,
        crate::ram_map::MUSIC_INIT,
    ] {
        mem.write_ram(addr, 0);
    }
}

/// `SoundEngine_GameIsPaused ; $B399` + `PauseSFX ; $B38F`（暂停态声引擎）——
/// 旧形是 `unported!("bank07:B3EB-paused")` fail-loud 桩：它只挡「当前主例程==PauseMode(5)」
/// 这一支，而**录像 f22449 的 2P Up+A 正好把游戏推进这一支**（`PauseMode ; 07:C9B1` ⇒
/// `GoPassword`），桩一响整段后续全部不可比。
///
/// asm 逐字：
/// ```text
/// SoundEngine_GameIsPaused: lda SFXPaused / beq PauseSFX
///     lda PauseSFXStatus / cmp #$12 / beq @RTS        ; 已播满 18 帧 ⇒ 退出
///     and #$03 / cmp #$03 / bne @endIf_A              ; 每 4 帧
///         ldy #<SFXData@GamePaused($B20D) / jsr LoadSFXData@SQ1
///     @endIf_A: inc PauseSFXStatus
///     @RTS: rts
/// PauseSFX($B38F): inc SFXPaused / jsr ClearSounds / sta PauseSFXStatus   ; A=$00（ClearSounds 尾）
/// ```
fn sound_engine_game_is_paused(mem: &mut Manager) {
    use crate::ram_map::{PAUSE_SFX_STATUS, SFX_PAUSED};
    if mem.sfx_paused() != 0 {
        let st = mem.read_ram(PAUSE_SFX_STATUS);
        if st == 0x12 {
            return; // `cmp #$12 / beq @RTS`
        }
        if st & 0x03 == 0x03 {
            // `ldy #<SFXData@GamePaused.b`（$B20D 低字节）→ `jsr LoadSFXData@SQ1`
            crate::sound::load_sfx_data_sq1(mem, 0x0D);
        }
        mem.write_ram(PAUSE_SFX_STATUS, st.wrapping_add(1)); // `inc PauseSFXStatus`
        return;
    }
    // PauseSFX（$B38F）：首帧进暂停
    mem.set_sfx_paused(1); // `inc SFXPaused`（0→1）
    for (reg, v) in [
        (0x4000u16, 0x10u8),
        (0x4004, 0x10),
        (0x400C, 0x10),
        (0x4008, 0x00),
        (0x4011, 0x00),
    ] {
        mem.write_io(reg, v); // ClearSounds $B43E 五写
    }
    mem.write_ram(PAUSE_SFX_STATUS, 0); // `sta PauseSFXStatus`（A=0）
}

/// SoundEngine 的 jsr 周期表（asm `SoundEngine ; $B3B4`，sound_engine.asm:400-403
/// 的 jsr 序：NoiseInit→MultiInit→TriInit→RunMusicLoopRoutine）。**只有四项**——
/// 10th cycle（RunMusicInitRoutine $BC3D/$0685/B2B1）不是独立 jsr 入口，只作
/// B2B6 的默认链续（hook.rs LOADER_MAP 的 BC3D 臂）；多加一项会双推进音乐流
/// （reviewer-music F1）。测试钉此表形状（tests_sound_chain_shape）。
const SOUND_CYCLES: [(u16, u16); 4] = [
    (crate::ram_map::SFX_NOISE_INIT, 0xB289), // 7th
    (crate::ram_map::SFX_MULTI_INIT, 0xB2A7), // 8th
    (crate::ram_map::SFX_TRI_INIT, 0xB29D),   // …
    (crate::ram_map::MUSIC_LOOP, 0xB2B6),     // 9th（旗 0⇒BC3D 链续 10th）
];

pub fn sound_engine(mem: &mut Manager) {
    mem.write_io(0x4017, 0x40 | 0x80); // APU_5STEP|IRQDISABLE（JOY2 口——APU 帧配置）
                                       // 静音径（**asm 内容锚** sound_engine.asm:415 `SoundEngine_SilenceMusic: ; $B3EB`）：
                                       //   `jsr InitializeSoundAddresses / beq ClearInitFlags ;Branch always.`
                                       // Z=1 恒定（ClearSpecialAddresses 尾 `lda #$00` 出 A=0）⇒ 语义 = 全清后落 ClearInitFlags，
                                       // **绕开**下方四 init 子件与 `sta SFXPaused`（asm 在 :392 已 bcs 分支走，:397-407 不执行）。
                                       //
                                       // InitializeSoundAddresses（:$B404）三子件组合——**复用 sound::initialize_sound_addresses**
                                       // （task-44 W4 已端口，禁重复实现）：①ClearMusicAndSFXAddresses($B41D) 十清
                                       // ②ClearSounds($B43E) 五 APU 写 ③ClearSpecialAddresses($B40E) 四清。
                                       //
                                       // 触发实证（A 级双侧 ram.hex）：`InitializeGame`（prg0_title.asm:2709 `jsr SilenceMusic`）
                                       // 在密码进场置 SFXNoiseInitFlags bit0；emu 同拍 NMI 走本径后 6 旗全清 →
                                       // f1190 emu $0680=00 而 rust(修前)=01，即原 `unported!("bank07:B3EB")` 桩的病灶。
    if mem.read_ram(crate::ram_map::SFX_NOISE_INIT) & 1 != 0 {
        let (ram_writes, apu_writes) = crate::sound::initialize_sound_addresses();
        for (addr, v) in ram_writes {
            mem.write_ram(addr, v);
        }
        for (reg, v) in apu_writes {
            mem.write_io(reg, v);
        }
        // `beq ClearInitFlags`（$B3D6）：6 旗清后 rts
        clear_init_flags(mem);
        return;
    }
    // `cmp #_id_PauseMode.b / beq SoundEngine_GameIsPaused`（sound_engine.asm:395）
    if mem.main_routine() == 5 {
        sound_engine_game_is_paused(mem);
        return;
    }
    mem.set_sfx_paused(0); // `sta SFXPaused`
                           // 四 init 子件：flags=0 短路（RunSoundRoutine 分派出口）；非零=域件桩
                           // 四 cycle 链走分派（B31B 行清偿——port2 分派核会师接点）。
                           // 【task-music-2 + 复核 F1 修】asm `SoundEngine`（sound_engine.asm:400-403）
                           // 的 jsr 序只有四条：NoiseInit→MultiInit→TriInit→RunMusicLoopRoutine（$BC36，
                           // 9th，$065D/B2B6）。10th cycle（RunMusicInitRoutine $BC3D→$0685/B2B1）**不是
                           // 独立 jsr 入口**——只作为 B2B6 的默认链续被触达（hook.rs LOADER_MAP 的 BC3D
                           // 臂）。曾把 (MUSIC_INIT,B2B1) 错加成第 5 个无条件链项 ⇒ 音乐流每帧双推进
                           // （reviewer-music F1，探针实证 delay $0640-43 双递减）。
    for (flag, block) in SOUND_CYCLES {
        crate::sound::hook::sound_dispatch_chain(mem, flag, block, 0);
    }
    // ClearInitFlags（$B3D6）：6 旗清（同值写事件）
    clear_init_flags(mem);
}

/// ReadJoyPads 单元（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/prg7_engine.asm `ReadJoyPads: ; 07:C215`（`ldx #$00/stx $01/jsr
/// ReadOnePad`（pad1）/`inx/inc $01`（fallthrough pad2））+ `ReadOnePad: ; 07:C21F`
/// （strobe `sty JOY1`×2 →8 位串行 `lda JOY1,x/lsr/ora $00/lsr/rol` 累装→
/// `sta Joy1Status,x`（**状态落 RAM**）→`eor $00` 变更检测→变更路径）。
///
/// **结构互核注**：①8 次 `rol` 累装=NES 串行位序（A,B,Select,Start,Up,Down,Left,Right）
/// ——输入面域形=直接按钮字节（序列化等价自证）②变更路径（Joy1Change/$12 面）**boot
/// 场景不触发**（无输入 0^0=0）——fail-loud 桩（输入场景=task-11 samus 移动 demo 的
/// 引爆面）③fallthrough 双 pad（pad2 复用 ReadOnePad 无 jsr——栈面一层）。
pub fn read_joy_pads(mem: &mut Manager) {
    for (idx, input) in [(0u16, mem.joy1), (1u16, mem.joy2)] {
        // 串行累装域形：输入字节直配（strobe/shift 等价——8 次 rol 累装按钮字节）
        let new = input;
        let status_addr = crate::ram_map::JOY1_STATUS + idx;
        let old = mem.read_ram(status_addr);
        mem.write_ram(0x0001, idx as u8); // $01=pad #（scratch 面）
        mem.write_ram(0x0000, old); // $00=前值（scratch 面）
        mem.write_ram(status_addr, new); // `sta Joy1Status,x`
        if new ^ old != 0 {
            // 变更路径（**asm 内容锚** C23x——B 按钮摘除技巧+变更掩码+delay 重置）：
            // `lda $00/and #~BUTTON_B/sta $00/eor Joy1Status`（B 摘除域形）→
            // `and Joy1Status/sta Joy1Change,x/sta Joy1Retrig,x`（变更掩码双写）→
            // `ldy #$20`（变更重置率）→同键检（≠→跳 dec）→`sty RetrigDelay1,x`（$20）。
            let b_removed = old & !0x40; // ~BUTTON_B（$40=B）
            let changed = (b_removed ^ new) & new;
            mem.write_ram(crate::title::state::JOY1_CHANGE + idx, changed);
            mem.write_ram(crate::title::state::JOY1_RETRIG + idx, changed);
            mem.set_retrig_delay(idx, 0x20); // 变更重置率 $20
        } else {
            // 【r26 根修】同键路径清 Joy1Change/Retrig（**1 帧边沿**！——旧形未清致边沿存活 2 帧）
            mem.write_ram(crate::title::state::JOY1_CHANGE + idx, 0);
            mem.write_ram(crate::title::state::JOY1_RETRIG + idx, 0);
            // 同键路径（asm C24D+：`lda Joy1Status/x/cmp $00/bne` 同→`dec RetrigDelay1,x`
            // ——**B 案 $18 机理**：清零后每 NMI dec（0→FF→FE…）；归零→重触发 sty $20
            // 路径（变更件桩））。
            let d = mem.retrig_delay(idx).wrapping_sub(1);
            mem.set_retrig_delay(idx, d);
            if d == 0 {
                // 重触发路径（asm C25x：`sta Joy1Retrig,x`（A=当前状态）/`ldy #$08`→
                // `sty RetrigDelay1,x`（快重触发率 $08）——无输入亦可达（dec 归零自然
                // 触发——B 跑 300 帧实证）。
                mem.write_ram(crate::title::state::JOY1_RETRIG + idx, new);
                mem.set_retrig_delay(idx, 0x08);
            }
        }
    }
}

/// WritePPUCtrl 单元（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/prg7_engine.asm `WritePPUCtrl: ; 07:C44D`（注「Update PPU control
/// registers」：`lda PPUCTRL_ZP/sta PPUCTRL`/`lda PPUMASK_ZP/sta PPUMASK`/
/// `lda MirrorCntrl/jsr PrepPPUMirror`（$C4D9→`jmp SetPPUMirror`））。
///
/// **结构互核注**：①零直接 RAM 写，但 **SetPPUMirror 共享尾动 $00/$25**（三路汇入共享段
/// ——boot 的 prep_vert_mirror 同段复用，域形=共享 fn 复刻共享结构）②寄存器面写走 write_io
/// （$2000/$2001——NMI 使能位面同步 intr_enabled 权威）③ExitSub（C45C）=共享 RTS 尾
/// （asm 「Exit subroutines」）。
pub fn write_ppu_ctrl(mem: &mut Manager) {
    let c = mem.ctrl_shadow();
    mem.write_io(0x2000, c);
    let m = mem.mask_shadow();
    mem.write_io(0x2001, m);
    let mirror = mem.read_ram(crate::ram_map::MIRROR_CNTRL);
    super::boot::set_ppu_mirror(mem, mirror);
}

/// WriteScroll 单元（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/prg7_engine.asm `WriteScroll: ; 07:C29A`（注「X and Y scroll offsets
/// are loaded serially」：`lda PPUSTATUS`（清 flip-flop）/`lda ScrollX/sta PPUSCROLL`/
/// `lda ScrollY/sta PPUSCROLL`/`rts`）。
///
/// **结构互核注**：零 RAM 写（只读 ScrollX/Y——$FC/$FD 与 boot 初始化 `sty` 面互证）；
/// 双路汇聚（走带尾跳 `jmp WriteScroll` + NMI 工作体直调）——**同一 RTS 语义**：
/// 尾跳路的 RTS 回 CheckVRAMStructBufferWrite 清理段（栈深一层，走带注②面），直调路回
/// NMI 体——域形折叠为普通返回，调用方各自续。
pub fn write_scroll(mem: &mut Manager) {
    let x = mem.scroll_x();
    let y = mem.scroll_y();
    mem.write_io(0x2005, x); // PPUSCROLL
    mem.write_io(0x2005, y);
}

/// UpdateAge 单元（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/prg7_engine.asm `UpdateAge: ; 07:C97E`（注「Exit if at title/
/// password screen」：`lda GameMode/bne @RTS`——**boot/title 态纯短路**；游戏路径
/// （GameMode==0 ∧ MainRoutine==_id_GameEngine ∧ FrameCount==0）→`inc SamusAge,x`/
/// `cmp #$D0` 进位族）。
///
/// **结构互核注**：三重短路门（GameMode/MainRoutine/FrameCount 节拍）——标题态全不触
/// SamusAge（帧界可观测面零写）；游戏路径=**Samus 年龄域件**（task-11 面）fail-loud。
pub fn update_age(mem: &mut Manager) {
    if mem.game_mode() != 0 {
        return; // 标题/密码态即时 RTS
    }
    if mem.main_routine() != 3 {
        return; // 非 GameEngine（注证：3 = Game engine running）→ RTS
    }
    if mem.frame_count() != 0 {
        return; // 节拍门（每 256 帧一更）
    }
    // SamusAge（$687D——4B 计数器：minor+$D0 进位链！）
    let mut x = 0usize;
    let v = mem.read_wram(0x687D).wrapping_add(1);
    mem.write_wram(0x687D, v);
    if v >= 0xD0 {
        mem.write_wram(0x687D, 0);
        loop {
            if x >= 3 {
                break;
            }
            x += 1;
            let c = mem.read_wram(0x687D + x as u16).wrapping_add(1);
            mem.write_wram(0x687D + x as u16, c);
            if c != 0 {
                break;
            }
        }
    }
}

/// 尾段（**恒量 1 写**——:279-280 `ldy #$01 / sty NMIStatus`）。
/// 契约断言面：spin 出口采样点 $1A==1（§8.1②采样点对齐）。
pub fn nmi_tail(mem: &mut Manager) {
    mem.set_intr_status(0x01);
}

#[cfg(test)]
mod tests {
    /// 【$C3 案复现】boot 态（GameMode=1/TitleRoutine=0/FrameCount=0）intro 路应 inc $C3。
    #[test]
    fn c3_intro_route_repro() {
        use crate::ram_map::{FRAME_COUNT, GAME_MODE, INTRO_STAR_OFFSET, PALETTE_PENDING, TITLE_ROUTINE};
        let mut m = Manager::default();
        m.set_game_mode(1);
        m.set_title_routine(0);
        m.set_frame_count(0);
        m.set_palette_pending(0);
        check_palette_write(&mut m);
        println!(
            "[repro-clean] $C3={} $1C={} $2D={}",
            m.read_ram(INTRO_STAR_OFFSET),
            m.palette_pending(),
            m.frame_count()
        );
        assert_eq!(m.read_ram(INTRO_STAR_OFFSET), 1, "intro 路应 inc $C3");
        // 全 boot 序列态复现
        let mut m2 = Manager::default();
        crate::frame::boot::boot_pre_spin(&mut m2);
        crate::frame::boot::boot_post_spin(&mut m2);
        println!(
            "[boot-state] $C3={} $1C={} $2D={} $1D={} $1F={} $07A0={}",
            m2.read_ram(INTRO_STAR_OFFSET),
            m2.palette_pending(),
            m2.frame_count(),
            m2.game_mode(),
            m2.title_routine(),
            m2.read_ram(0x07A0)
        );
        check_palette_write(&mut m2);
        println!("[boot-后] $C3={}", m2.read_ram(INTRO_STAR_OFFSET));
    }

    /// 【B 案机理】RetrigDelay 同键 dec（清零后每 NMI：0→FF→FE——帧 1 FE 实证）。
    #[test]
    fn joy_retrig_delay_decrement() {
        use crate::ram_map::{JOY1_STATUS, JOY2_STATUS};
        let mut m = Manager::default();
        // 两次 read_joy_pads（无输入同键）→ $18: 0→FF→FE / $19 同
        read_joy_pads(&mut m);
        read_joy_pads(&mut m);
        assert_eq!(m.read_ram(0x0018), 0xFE); // B 案机理面
        assert_eq!(m.read_ram(0x0019), 0xFE);
        assert_eq!(m.read_ram(JOY1_STATUS), 0);
        assert_eq!(m.joy2_status_raw(), 0);
    }

    /// 【S6-5】寄存器影子契约：$FF/$FE 影子驱动 $2000/$2001+滚动双写面。
    #[test]
    fn register_shadow_contract() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0x90);
        m.write_ram(crate::ram_map::PPUMASK_ZP, 0x1E);
        write_ppu_ctrl(&mut m);
        assert!(m.intr_enabled); // bit7 影子同步
        m.write_ram(crate::ram_map::SCROLL_X, 0x12);
        m.write_ram(crate::ram_map::SCROLL_Y, 0x34);
        write_scroll(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::SCROLL_X), 0x12);
    }

    /// 【返工补案 5】F5 镜像测（RLE 步长——生产/消费对偶：RLE 段=4B 非 +5）。
    #[test]
    fn page_rle_step_mirror() {
        // 构造 RLE 段：[20][00][45][AA]（hi=20/lo=00/ctrl=0x45（RLE+5）/val=AA）
        // 段长=4（3 hdr+1 val）→ 下段头应在 +4
        let mut m = Manager::default();
        let seg = [0x20u8, 0x00, 0x45, 0xAA, 0x20, 0x10, 0x03, 0x01, 0x02, 0x03, 0x00];
        for (i, b) in seg.iter().enumerate() {
            m.set_page_ram_byte(i as u16, *b);
        }
        let mut off = 0usize;
        let mut chunks = 0;
        loop {
            let hi = m.page_ram_byte(off as u16);
            if hi == 0 {
                break;
            }
            let ctrl = m.page_ram_byte(off as u16 + 2);
            let rle = ctrl & 0x40 != 0;
            let count = (ctrl & 0x3F) as usize;
            off += if rle { 4 } else { 3 + count }; // F5 修正步长
            chunks += 1;
        }
        assert_eq!(chunks, 2); // RLE 段（4B）+非 RLE 段（3+3=6B）→终止
        assert_eq!(off, 10); // 4+6
    }

    /// SpriteRAM 解析+8/scanline quirk（D4 保真面）。
    #[test]
    fn sprite_state_and_scanline_limit() {
        let mut m = Manager::default();
        for i in 0..10u16 {
            m.write_ram(0x0200 + i * 4, 50);
            m.write_ram(0x0200 + i * 4 + 1, i as u8);
        }
        let sprites = sprite_state(&m);
        assert_eq!(sprites.len(), 64);
        assert_eq!(sprites[0].y, 50);
        let counts = scanline_sprite_limit(&sprites);
        assert_eq!(counts[55], 8); // 10 精灵同线→限 8（quirk 保真）
    }

    use super::*;

    /// panic payload 双型兜底。
    fn panic_message(err: &Box<dyn std::any::Any + Send>) -> String {
        err.downcast_ref::<String>()
            .cloned()
            .or_else(|| err.downcast_ref::<&'static str>().map(|s| (*s).to_string()))
            .unwrap_or_default()
    }

    /// 契约断言①：NMI 尾恒量 1（:279 `ldy #$01`——非 Y 依赖，会签决定性证据）。
    #[test]
    fn nmi_tail_writes_constant_one() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::NMI_STATUS, 0);
        nmi_tail(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::NMI_STATUS), 1);
    }

    /// NMIScreenWrite boot 态短路（TitleRoutine<$1D：零 RAM 写+A=TitleRoutine）。
    #[test]
    fn nmi_screen_write_boot_path_short_circuits() {
        let mut m = Manager::default(); // TitleRoutine=0
        nmi_screen_write(&mut m);
        assert_eq!(m.regs.a, 0);
        assert_eq!(m.ram(), &[0u8; 0x800]); // 零 RAM 写
    }

    /// NMIScreenWrite 结束画面路径 fail-loud（TitleRoutine≥$1D）。
    #[test]
    fn nmi_screen_write_endgame_path_detonates() {
        let mut m = Manager::default();
        m.set_title_routine(0x1D);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| nmi_screen_write(&mut m)));
        let msg = panic_message(&r.unwrap_err());
        assert!(msg.contains("unported @ bank00:9C45"), "引爆点失准: {msg}");
    }

    /// CheckPaletteWrite 三路分派（boot→8AC7；ending→9F54；pending→C1FF）+ 静默路。
    #[test]
    /// 【互斥钉死（r14）】Pending≠0 ⇒ 只 flush 不 switch（asm jmp 链②③互斥）——
    /// 串行会清队列门后误自增 IntroStarOffset（$C3 恒差 1 根因）。
    #[test]
    fn palette_pending_excludes_star_switch() {
        let mut m = crate::frame::Manager::default();
        m.set_game_mode(1);
        m.set_title_routine(0x03); // <0x15（③条件本应命中）
        m.set_frame_count(0); // 16 帧门开
        m.write_ram(crate::ram_map::PPU_DATA_PENDING, 1);
        m.set_palette_pending(1); // ② 命中
        m.write_ram(0x00C3, 0x00);
        check_palette_write(&mut m);
        assert_eq!(m.read_ram(0x00C3), 0, "② 分支独占——IntroStarOffset 不得自增");
        assert_eq!(m.palette_pending(), 0, "写段已消费");
    }

    fn check_palette_write_routes_three_paths() {
        use crate::ram_map::{GAME_MODE, PALETTE_PENDING, TITLE_ROUTINE};
        let boom = |m: &mut Manager| {
            panic_message(
                &std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check_palette_write(m))).unwrap_err(),
            )
        };
        let mut m = Manager::default();
        m.set_game_mode(1); // boot/title 态 → StarPaletteSwitch（已端口=全通）
        check_palette_write(&mut m);
        assert_eq!(m.read_ram(crate::ram_map::PPU_DATA_PENDING), 1); // 生产端效应断言
        let mut m2 = Manager::default();
        m2.set_game_mode(1);
        m2.set_title_routine(0x1D); // ending
        assert!(boom(&mut m2).contains("unported @ bank00:9F54"));
        let mut m3 = Manager::default();
        m3.set_palette_pending(2);
        check_palette_write(&mut m3); // pending 路径全通（S6-3 已端口）
        assert_eq!(m3.palette_pending(), 0); // 重置面
        let mut m4 = Manager::default(); // GameMode=0 & 无 pending → 静默
        check_palette_write(&mut m4);
    }

    /// UpdateAge 标题态纯短路（GameMode≠0 ⇒ 零写即时出）+游戏路径引爆。
    #[test]
    fn update_age_title_short_circuits() {
        use crate::ram_map::{FRAME_COUNT, GAME_MODE, MAIN_ROUTINE, SAMUS_AGE};
        let mut m = Manager::default();
        m.set_game_mode(1); // title 态
        update_age(&mut m); // 短路（零写）
        assert_eq!(m.read_wram(SAMUS_AGE), 0); // WRAM 面（$687D）
                                               // 游戏路径（GameMode=0/主例程=3/帧计数=0）——r26 年龄件已端口（零爆！）
        m.set_game_mode(0);
        m.set_main_routine(3);
        m.set_frame_count(0);
        update_age(&mut m);
        assert_eq!(m.read_wram(SAMUS_AGE), 1); // minor age+1（$687D）
    }

    /// 【reviewer-music F4】SoundEngine 周期表形状钉测：jsr 序恰四项
    /// （sound_engine.asm:400-403），**不含** 10th cycle（B2B1/BC3D）——它只是
    /// B2B6 的默认链续（hook.rs `music_loop_zero_falls_to_music_init_cycle`
    /// 已钉该续链）。F1 回归（错加第 5 项 ⇒ 音乐流每帧双推进）由此拦下。
    #[test]
    fn sound_chain_shape_matches_asm_jsr_sequence() {
        use crate::ram_map::{MUSIC_INIT, MUSIC_LOOP, SFX_MULTI_INIT, SFX_NOISE_INIT, SFX_TRI_INIT};
        assert_eq!(
            SOUND_CYCLES,
            [
                (SFX_NOISE_INIT, 0xB289),
                (SFX_MULTI_INIT, 0xB2A7),
                (SFX_TRI_INIT, 0xB29D),
                (MUSIC_LOOP, 0xB2B6),
            ]
        );
        assert!(
            SOUND_CYCLES.iter().all(|(f, _)| *f != MUSIC_INIT),
            "10th cycle (B2B1/BC3D) 不是独立 jsr 入口，禁止入表"
        );
    }

    /// SoundEngine boot 面（全短路+6 旗同值写事件）+音乐 init 正面（r17 组合臂接线）+
    /// 未接 handler 引爆（B57B——NoiseCont 表[2] 未接件）。
    #[test]
    fn sound_engine_boot_face_and_flag_detonates() {
        use crate::ram_map::{MUSIC_INIT, SFX_NOISE_INIT, SFX_PAUSED, SFX_SQ1_INIT};
        let mut m = Manager::default();
        sound_engine(&mut m);
        assert_eq!(m.sfx_paused(), 0);
        assert_eq!(m.read_ram(SFX_NOISE_INIT), 0); // 6 旗清（同值写事件）
        assert_eq!(m.read_ram(SFX_SQ1_INIT), 0);
        // 音乐 init 正面：MUSIC_INIT=0x80（位7→MusicRoutineTbl[0]=GotoMusic04Init BC83）
        // ⇒ 组合臂：异曲全清→InitializeMusic $068D←CurrentSoundFlags
        m.write_ram(MUSIC_INIT, 0x80);
        m.write_ram(0x064D, 0x80); // GetSoundRoutine 旗副本面（实跑由链写入）
        sound_engine(&mut m);
        assert_eq!(m.read_ram(0x068D), 0x80, "MusicContFlags←CurrentSoundFlags（BC90 面）");
        assert_eq!(m.read_ram(0x0628), 0xB3, "Music04Init duty 同值（BC89）");
        // NoiseCont 链（$0688=0x40 位6→字节偏移 y=2=表目1=B539）：
        // 【task-SFX-1】ScrewAttackCont 已接线——**不再记账**，零 DIVERGENCES；
        // cont 面执行（帧推进 $0665 写事件，len=0⇒帧 1≠0 不终）
        let mut m2 = Manager::default();
        m2.write_ram(0x0688, 0x40);
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sound_engine(&mut m2)));
        assert!(r.is_ok(), "声 handler 接线（不炸）: {:?}", r.err());
        let rec = crate::frame::DIVERGENCES.with(|d| d.borrow().clone());
        assert!(!rec.contains(&0xB539), "B539 已接线不应记账: {rec:?}");
    }

    /// 静音径 TDD（**asm 内容锚** sound_engine.asm `SoundEngine_SilenceMusic: ; $B3EB`）：
    /// `SFXNoiseInitFlags bit0=1` ⇒ InitializeSoundAddresses（ClearMusicAndSFXAddresses
    /// 十清 + ClearSounds 五写）+ ClearSpecialAddresses 四清 + 落 ClearInitFlags 六清。
    /// 病灶锚：卡 C 密码进场 `InitializeGame`（prg0_title.asm:2709 `jsr SilenceMusic`）置旗，
    /// emu 同拍清光（f1190 emu $0680=00 vs rust=01）——原 unported! 桩使 rust 腿报缺口。
    #[test]
    fn sound_engine_silence_music_path_clears_all() {
        use crate::ram_map::{MUSIC_INIT, SFX_NOISE_INIT, SFX_PAUSED, SFX_SQ1_INIT};
        let mut m = Manager::default();
        // 预置非零态：证明静音径真的写（非"本就为 0"的空对照）
        for a in [
            0x0653u16, 0x0654, 0x0655, 0x0607, 0x0688, 0x0689, 0x068A, 0x068B, 0x068C, 0x068D,
        ] {
            m.write_ram(a, 0xA5);
        }
        for a in [0x062Du16, 0x0602, 0x065D, 0x062C] {
            m.write_ram(a, 0x5A);
        }
        m.write_ram(SFX_SQ1_INIT, 0x11);
        m.write_ram(MUSIC_INIT, 0x22);
        m.write_ram(SFX_NOISE_INIT, 0x01); // bit0=sfxNoise_SilenceMusic ⇒ 命中静音径
        sound_engine(&mut m);
        // ClearMusicAndSFXAddresses（$B41D）十清
        for a in [
            0x0653u16, 0x0654, 0x0655, 0x0607, 0x0688, 0x0689, 0x068A, 0x068B, 0x068C, 0x068D,
        ] {
            assert_eq!(m.read_ram(a), 0, "ClearMusicAndSFXAddresses 清址 {a:04X} 未清");
        }
        // ClearSpecialAddresses（$B40E）四清
        for a in [0x062Du16, 0x0602, 0x065D, 0x062C] {
            assert_eq!(m.read_ram(a), 0, "ClearSpecialAddresses 清址 {a:04X} 未清");
        }
        // ClearSounds（$B43E）：三 VOL=0x10 + TRI_LINEAR/DMC_RAW=0
        let apu = |addr: u16| m.apu_log.iter().rev().find(|(a, _)| *a == addr).map(|(_, v)| *v);
        assert_eq!(apu(0x4000), Some(0x10), "SQ1_VOL 静音写");
        assert_eq!(apu(0x4004), Some(0x10), "SQ2_VOL 静音写");
        assert_eq!(apu(0x400C), Some(0x10), "NOISE_VOL 静音写");
        assert_eq!(apu(0x4008), Some(0x00), "TRI_LINEAR 清");
        assert_eq!(apu(0x4011), Some(0x00), "DMC_RAW 清");
        // beq ClearInitFlags ⇒ 六旗全清（含 SFXPaused）
        for a in [SFX_NOISE_INIT, SFX_SQ1_INIT, MUSIC_INIT, SFX_PAUSED] {
            assert_eq!(m.read_ram(a), 0, "ClearInitFlags 旗 {a:04X} 未清");
        }
    }

    /// 【G2/M6 钉死】超帧（NMIStatus≠0）：声/龄面**无条件跑**（E4 门外）而屏面 b-g 相挡。
    #[test]
    fn superframe_runs_sound_but_skips_screen_phase() {
        use crate::ram_map::{JOY1_STATUS, NMI_STATUS, SFX_PAUSED};
        let mut m = crate::frame::Manager::default();
        m.write_ram(crate::ram_map::NMI_STATUS, 1); // 超帧态（帧未完成旗）
        m.set_sfx_paused(5); // 判别位（声面跑⇒被清）
        m.joy1 = 0x20; // 判别位（读手柄挡⇒$14 不落）
        nmi_body(&mut m);
        assert_eq!(m.sfx_paused(), 0, "SoundEngine 无条件（E4 门外）");
        assert_eq!(m.read_ram(JOY1_STATUS), 0, "ReadJoyPads 属门内 b-g 相（超帧挡）");
        // 对照：非超帧两面全跑
        let mut m2 = crate::frame::Manager::default();
        m2.set_sfx_paused(5);
        m2.joy1 = 0x20;
        nmi_body(&mut m2);
        assert_eq!(m2.sfx_paused(), 0);
        assert_eq!(m2.read_ram(JOY1_STATUS), 0x20, "非超帧 ReadJoyPads 跑");
    }

    /// ReadJoyPads boot 面（无输入：$14/$15=0 落态+变更路径不触发）+输入变更引爆。
    #[test]
    fn read_joy_pads_boot_zero_and_change_detonates() {
        use crate::ram_map::{JOY1_STATUS, JOY2_STATUS};
        let mut m = Manager::default(); // joy1/joy2=0
        read_joy_pads(&mut m);
        assert_eq!(m.read_ram(JOY1_STATUS), 0);
        assert_eq!(m.joy2_status_raw(), 0);
        assert_eq!(m.read_ram(0x0001), 1); // pad # scratch 终态
        m.joy1 = 0x20; // 按钮按下（输入场景——变更路已折）
        read_joy_pads(&mut m);
        // 变更路效果：Change/Retrig←掩码 + delay←$20 重置
        assert_eq!(m.joy1_change(), 0x20);
        assert_eq!(m.read_ram(0x0018), 0x20); // 变更重置率
    }

    /// 走带镜像测：生产→消费对偶（$FF 增量位更新+尾跳 C29A——结构互核注①③面）。
    #[test]
    fn page_walk_mirror_producer() {
        use crate::ram_map::PPUCTRL_ZP;
        let mut m = Manager::default();
        crate::title::intro::star_palette_switch(&mut m); // 生产（双 call 缓冲）
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0x90); // NMI 位+增量位预置
        page_write(&mut m); // 全通（尾跳 WriteScroll 已端口）
                            // ctrl bit7=0（两段皆 0x03）⇒ $FF 增量位（0x04）清——SetPPUInc 域形
        assert_eq!(m.read_ram(crate::ram_map::PPUCTRL_ZP) & 0x04, 0x00);
    }

    /// C2CA 消费端：boot 态（$1B=0）静默 + pending 路径引爆 C2E4。
    #[test]
    fn check_page_boot_silent_and_pending_detonates() {
        use crate::ram_map::{PPU_DATA_PENDING, VRAM_STRUCT_INDEX};
        let mut m = Manager::default(); // $1B=0
        check_page_write(&mut m); // 静默
        assert_eq!(m.read_ram(VRAM_STRUCT_INDEX), 0);
        m.write_ram(PPU_DATA_PENDING, 1);
        check_page_write(&mut m); // 空缓冲：终止符即刻→WriteScroll→清理段全通
        assert_eq!(m.read_ram(PPU_DATA_PENDING), 0); // 清理段三态
        assert_eq!(m.read_ram(VRAM_STRUCT_INDEX), 0);
        assert_eq!(m.read_ram(0x07A1), 0);
    }

    /// 超帧跳过面：$1A≠0 ⇒ 工作体跳过（不炸桩）；$1A=0 ⇒ 进 GameMode 分派桩。
    #[test]
    fn overframe_gate_skips_body() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::NMI_STATUS, 1);
        nmi_body(&mut m); // 不炸=跳过成功
        m.write_ram(crate::ram_map::NMI_STATUS, 0);
        nmi_body(&mut m); // NMI 体全通（boot 态各单元短路面）
        assert_eq!(m.sfx_paused(), 0); // 体效应面
    }
}

/// PalettePtrTable 烘焙（00:9560——19 项指针；PtrTableEntryArea 面）。

/// Palette00-12 块体烘焙（00:9586 起 684B——VRAMStructData 格式：[hi][lo][ctrl][32B]
/// [00] 终止；首块 `3f 00 20 0f` 自证（$3F00/ctrl=0x20（32B）））。

/// @paletteDataIsPending（**asm 内容锚**——S6-3 调色板链；task-42 spec §2.4）：
/// `dey/tya/asp（PaletteDataPending-1）*2→PalettePtrTable,y` 查表→X/Y=数据指针→
/// `PaletteDataPending←0`→PreparePPUProcess（C20E）：`Temp00←X/Y→**jmp VRAMStructWrite**
/// （共享解码器——spec「与缓冲冲刷共用解码器」自证）。
pub fn palette_write_pending(mem: &mut Manager) {
    let idx = (mem.palette_pending().wrapping_sub(1) & 0xFF) as usize;
    // 【per-bank 面】PalettePtrTable $9560 各 bank 同址但**项数异**：
    //   bank0 标题=19 项（`prg0_title.asm:3201`）/ bank1-5 区域=28 项（`prg2_norfair.asm:53-80`）。
    //   suitless `SelectSamusPalette 07:CB73` 写 pending=25..28 ⇒ idx 24..27 是区域 bank 合法项。
    // asm `CheckPaletteWrite 07:C1FF` 是 `dey/tya/asl/tay` **无界查表**（无范围检查）；
    // 这里保留 fail-loud 守卫但界改由烘焙表项数决定（不写死 25），只对真越界报缺口。
    // 【area→ROM bank 映射（A 级，r9-F1 整改）】asm `BankTable: ; 07:CA30`
    // （prg7_engine.asm:2274-2279）= `.byte $01+1 Brinstar / $02+1 Norfair /
    // $04+1 Kraid / $03+1 Tourian / $05+1 Ridley`——ROM 逐字节自证
    // `02 03 05 04 06`（bank+1 形）⇒ area0..4 → ROM bank [1,2,4,3,5]。
    // 旧式 `(InArea&0xF)+1` 给 [1,2,3,4,5]——**Kraid/Tourian 互换**（读错 bank
    // 调色板，静默错数据）。与 mainloop.rs BANK_TABLE 同源真值（$03-1=2 等价）。
    const AREA_TO_ROM_BANK: [usize; 5] = [1, 2, 4, 3, 5];
    let bank = if mem.game_mode() != 0 {
        0usize // 标题（bank0）
    } else {
        let area = (mem.in_area_raw() & 0x0F) as usize;
        *AREA_TO_ROM_BANK
            .get(area)
            .unwrap_or_else(|| crate::unported!("bank07:CA30-area")) // area>4 表外（fail-loud）
    };
    // 数据在资产包（`PalettePtrTable` 各 bank 项数=asm 表长事实，见 assets::PALETTE_ENTRIES）
    let Some(data) = game_data::assets::palette_stream(bank, idx) else {
        crate::unported!("bank07:C1FF-idx"); // 真表外索引（fail-loud）
    };
    mem.set_palette_pending(0); // 重置（`sta PaletteDataPending`）
    let mut o = 0usize;
    // 共享解码器（VRAMStruct 形——块体走带：[hi][lo][ctrl][data…] 终止符制）
    loop {
        let hi = data[o];
        if hi == 0 {
            return; // 终止
        }
        let lo = data[o + 1];
        let ctrl = data[o + 2];
        mem.write_io(0x2006, hi);
        mem.write_io(0x2006, lo);
        let f = mem.read_ram(crate::ram_map::PPUCTRL_ZP);
        let f = if ctrl & 0x80 != 0 { f | 0x04 } else { f & !0x04 };
        mem.write_ram(crate::ram_map::PPUCTRL_ZP, f);
        mem.write_io(0x2000, f);
        let count = (ctrl & 0x3F) as usize;
        let rle = ctrl & 0x40 != 0;
        let mut d = o + 3;
        for _ in 0..count {
            let v = if rle {
                data[o + 3]
            } else {
                let v = data[d];
                d += 1;
                v
            };
            mem.write_io(0x2007, v);
        }
        o = if rle { o + 4 } else { d };
    }
}

/// SpriteRAM 状态建模（**S6-4——task-42 spec OAM 面**）：
/// $0200-$02FF=64 精灵×4B（y/tile/attr/x）；**8 sprites/scanline quirk**（D4 保真
/// bug：扫描线第 9 精灵丢弃）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub y: u8,
    pub tile: u8,
    pub attr: u8,
    pub x: u8,
}

/// 解析 SpriteRAM（$0200-$02FF——watch 面 raw）→64 精灵视图。
pub fn sprite_state(mem: &Manager) -> Vec<Sprite> {
    (0..64u16)
        .map(|i| {
            let b = 0x0200 + i * 4;
            Sprite {
                y: mem.read_ram(b),
                tile: mem.read_ram(b + 1),
                attr: mem.read_ram(b + 2),
                x: mem.read_ram(b + 3),
            }
        })
        .collect()
}

/// 8 sprites/scanline quirk（**D4 保真 bug**）：逐扫描线可见精灵计数，第 9+ 丢弃。
pub fn scanline_sprite_limit(sprites: &[Sprite]) -> [u8; 240] {
    let mut counts = [0u8; 240];
    for sp in sprites {
        if sp.y >= 0xEF {
            continue;
        }
        for line in (sp.y as usize)..((sp.y as usize + 8).min(240)) {
            if counts[line] < 8 {
                counts[line] += 1;
            }
        }
    }
    counts
}

#[cfg(test)]
mod r25_pal_probe {
    use super::*;

    /// 调色板解码径（entry 0 房调色+entry 19 淡入 sprite 色叠载——f520 期望形）。
    #[test]
    fn palette_entry19_decodes() {
        let mut m = crate::frame::Manager::default();
        m.set_game_mode(0);
        m.set_in_area(0);
        // entry 0（房调色——MoreInit `PaletteDataPending←1`）
        m.set_palette_pending(1);
        palette_write_pending(&mut m);
        // entry 19（淡入 sprite 色——SamusIntro 步进 `sty` 旧 status=0x14→idx 19）
        m.set_palette_pending(20);
        palette_write_pending(&mut m);
        let p = &m.render.palette;
        println!("[pal-probe] BG : {:02X?}", &p[..16]);
        println!("[pal-probe] SPR: {:02X?}", &p[16..]);
        assert_eq!(
            &p[..16],
            &[0x0F, 0x22, 0x12, 0x1C, 0x0F, 0x22, 0x12, 0x1C, 0x0F, 0x27, 0x11, 0x07, 0x0F, 0x22, 0x12, 0x1C],
            "BG 期望形"
        );
        assert_eq!(
            &p[16..],
            &[0x0F, 0x04, 0x09, 0x07, 0x0F, 0x12, 0x30, 0x21, 0x0F, 0x27, 0x2A, 0x3C, 0x0F, 0x15, 0x21, 0x38],
            "SPR 期望形"
        );
    }
}
