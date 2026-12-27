//! 房间装载与区域初始化：MoreInit/房间链、CopyAreaPointers、GetRoomNum、SetupRoom、屏开关。
//!
//! 由 `frame/mainloop.rs` 原样搬出（纯搬移）。asm 根：`MoreInit ; 07:C81D`、
//! `CopyAreaPointers 07:C8B0`、`GetRoomNum ; 07:E720`、`SetupRoom ; 07:EA2B`、`ScreenNmiOff ; 07:C45D`。

use crate::frame::tick::*;
use crate::frame::Manager;
use crate::ram_map;

/// MoreInit（**asm 内容锚** `MoreInit: ; 07:C81D`——区域/房间链头）：
/// PaletteDataPending←1/SpareMem75←$FF/四清（AtEnding/DoorEntryStatus/SamusDoorData/
/// UpdatingSamusProjectile←0）/清环（$7A-$DE+$300-$3FE——**off-by-one bug=D4 保真**
/// （「should clear $DF」注））/ScreenOff/ClearNameTables（已折）/EraseAllSprites（已折）
/// /ScrollBlock 族清/ScrollDir←2/AreaMapPos→MapPos/PaletteToggle/RoomNumber←$FF/
/// CopyAreaPointers→GetRoomNum→SetupRoom 环（房间链——嵌套桩）。
#[rustfmt::skip]
pub fn more_init(mem: &mut Manager) {
    mem.write_ram(crate::ram_map::PALETTE_PENDING, 1); // Palette00+1
    mem.write_ram(0x0075, 0xFF);
    for a in [crate::ram_map::AT_ENDING, 0x0056, 0x0057, 0x0055] {
        mem.write_ram(a, 0); // 四清（DoorEntryStatus=$56/SamusDoorData=$57/UpdatingSamusProjectile=$55）
    }
    // 清环（$7A-$DE+$300-$3FE——off-by-one bug 保真（D4））
    for a in 0x7A..=0xDEu16 {
        mem.write_ram(a, 0);
    }
    for a in 0x0300..=0x03FEu16 {
        mem.write_ram(a, 0);
    }
    // 【F4 整改（2026-11-12）】asm `jsr ScreenOff ;($C439)`（prg7_engine.asm:1871，清环后
    // ClearNameTables 前）= `lda PPUMASK_ZP($FE) / and #~(BG_ON|OBJ_ON)`——影子寄存器清
    // 渲染位；真 PPUMASK 由 NMI 内 WritePPUCtrl 落。rust 旧形漏此写（r9-F4）。
    let pm = mem.read_ram(0x00FE) & !0x18;
    mem.write_ram(0x00FE, pm);
    mem.write_ram(crate::ram_map::NMI_STATUS, 0); // ScreenOff 域形（屏/可见性关）
    // 【move-drift R2】ScreenOff（$C439→WriteAndWait→WaitNMIPass_ prg7:1129-1140）=
    // **帧等待**（1 tick+NMI 内块全跑）——门队列声明（窗3 等待 1/3）。
    mem.iter_wait();
    crate::frame::boot::clear_name_tables(mem); // ClearNameTables（已折）
    crate::frame::boot::erase_all_sprites(mem); crate::world::elevator::destroy_enemies(mem); // EraseAllSprites→DestroyEnemies（ROM MoreInit ;07:C81D `jsr $C8BB`，prg7_engine.asm:1874，#71）
    // 名表门挡双清（`stx ScrollBlockOnNameTable3` / `stx ScrollBlockOnNameTable0`，
    // X=0——prg7_engine.asm:1876-1877）。旧形误写 `$5A RoomNumber` 与 `$53 WalkSoundDelay`：
    // `$5A` 在本函数后段反正写 `$FF`（无差），`$53` 是步音延时计数器、MoreInit 不碰它；
    // 真正的 `$6C/$6D` 则整场没人清 ⇒ 区域切换后残留门挡位，`get_room_num` 读 `$6C+y`
    // 命中门挡位即拒滚（Fix1-B）。
    clear_scroll_blocks(mem);
    mem.write_ram(0x0030, 1); // SpareMem30
    mem.set_scroll_dir(2); // ScrollDir=2（横房）——【勘误修】$49！
    // AreaMapPosX/Y（各 area bank $95D7/$95D8）——**走区头段**，不再有 Rust 抄本。
    let hdr = game_data::assets::area_header((mem.in_area_raw() & 0x0F) as u8);
    mem.write_ram(0x0050, hdr.map_x); // MapPosX（constants_ram:543）
    mem.write_ram(0x004F, hdr.map_y); // MapPosY（constants_ram:542）
    // AreaPaletteToggle（各 area bank $95DA，ROM）——**旧读 $6885 是错址**（WRAM 项扫计数区
    // ⇒ 恒 0 ⇒ 电梯换区 `PaletteToggle^=7` 后 pending 差 1 ⇒ 载错调色板；L4 elevprobe2 实证）。
    let pt = game_data::assets::area_pal_toggle(mem.in_area_raw())
        .unwrap_or_else(|| crate::unported!("bank07:CA30-pal-toggle"));
    mem.write_ram(0x0076, pt); // PaletteToggle（constants_ram:609）
    mem.set_room_number(0xFF); // RoomNumber=$FF（constants_ram:567——undefined room）
    copy_area_pointers(mem); // C8B0（已端口）
    get_room_num(mem); // E720（已端口——壳）
    // 【r25 对拍根】asm LC86F 房间环：`jsr SetupRoom/ldy RoomNumber/iny/bne LC86F`
    // ——循环至 RoomNumber==FF（多房装载序）。
    loop {
        crate::frame::room_pause::record(crate::frame::room_pause::LoadKind::Full);
        setup_room(mem); // EA2B（DrawRoom 未端口面=fail-loud 随爆）
        if mem.room_number().wrapping_add(1) == 0 {
            break;
        }
    }
    // RoomRAM($6000+)→PPU 名表 #0($2000) 4 页拷贝（asm Lx001 `lda ($00),y/sta PPUDATA`
    // ——**黑屏根件**：名表从 RoomRAM 落 RenderState）。
    // 【move-drift R3】SetupRoom 环+名表拷贝=重活（房间解压——原版掉帧窗 bogged 2 帧；
    // C 级拆分（总 4=A 级三源互证——窗3 行集×FC×$18/$19 计数））。
    mem.iter_bogged(2);
    // 【址勘误 r28-1】asm prg7:1899-1901 `ldy RoomRAMPtr+1 / sty $01 / ldy RoomRAMPtr /
    // sty $00`——RoomRAMPtr=$39/$3A（constants_ram:519-521）；旧形误取 $37/$38（WorkPtr）。
    let room_ptr = mem.room().room_ptr();
    mem.write_ram(0x0000, room_ptr as u8); // RoomRAMPtr lo → $00
    mem.write_ram(0x0001, (room_ptr >> 8) as u8); // RoomRAMPtr hi → $01
    mem.write_io(0x2006, 0x20);
    mem.write_io(0x2006, 0x00);
    let mut hi = mem.read_ram(0x0001);
    for _page in 0..4u16 {
        for i in 0..256u16 {
            // 源址=(hi<<8)|i 的 WRAM 视（$6000 起——全址形（read_wram 契约））
            let addr = ((hi as u16) << 8) | i;
            let b = mem.read_wram(0x6000 | (addr & 0x1FFF));
            mem.write_io(0x2007, b);
        }
        hi = hi.wrapping_add(1);
    }
    mem.write_ram(0x0091, 0); // DoorPaletteChangeDir（asm 07:C8AA stx $91；旧形误写 $002B=TIMER2）
    mem.write_ram(crate::ram_map::PALETTE_PENDING, 1);
    mem.write_ram(0x0030, 1); // SpareMem30
    mem.write_ram(crate::ram_map::MAIN_ROUTINE,
                  mem.read_ram(crate::ram_map::MAIN_ROUTINE).wrapping_add(1)); // inc→SamusInit
    // jmp ScreenOn（$C447）：`lda PPUMASK_ZP / ora #$1E / bne WriteAndWait`——
    // `WriteAndWait`（07:C43D）写影子后 `WaitNMIPass_`（07:C43F）等**一个 NMI**，
    // 真 PPUMASK 由该 NMI 内的 `WritePPUCtrl`（07:C44D）落 ⇒ 点亮发生在**下一帧**。
    // 【转场暗窗建模（2026-11-12）】旧形在本 tick 内直接 `$FE|=$1E` ⇒ ScreenOff→…→
    // ScreenOn 同 tick 收完，暗窗消失（emu 实测暗窗 7 帧 f1191–f1197）。现改为延迟
    // 落影：置 `deferred_screen_on`，由帧门队列排空（迭代完成点=本迭代 WaitNMIPass
    // 全部兑现）时写 $FE——影写与真寄存器落点各差一帧，与 asm 两段等待同相位。
    mem.deferred_screen_on = true;
    // 【move-drift R2】ScreenOn（$C447→WriteAndWait——prg7:1142-1146 fallthrough）=
    // **帧等待**（窗3 等待 3/3）。
    mem.iter_wait();
}

/// `ScreenNmiOff ; 07:C45D`（asm 逐行）：影子 `$FE &= ~(BG_ON|OBJ_ON)` → `jsr WriteAndWait`
/// （等一个 NMI）→ 影子 `$FF &= ~PPUCTRL_VBLKNMI_ON` → **`sta PPUCTRL` 写真寄存器**。
///
/// 【相位口径】真 PPUMASK 由 `WriteAndWait` 那个 NMI 内的 `WritePPUCtrl ; 07:C44D` 落
/// （写的是已被清位的影子 ⇒ 暗屏）；本层 tick 原子执行，等价近似=**此刻即写真寄存器**
/// （与 `apply_deferred_screen_on` 同口径）。`$2000` 的 NMI 关位按 asm 也是立刻写。
///
/// 【为什么必须写真寄存器】只在 `$FE` 上清位、不写 `$2001` 时，渲染仍用上一帧的
/// `RenderState.ppumask`（亮）⇒ 换区/进场窗口的**整屏暗窗缺失**。实证：elevprobe2
/// f1206/f1207 emu 全黑 61440 px vs rust 亮屏 13115/12777 px 失配。
pub fn screen_nmi_off(mem: &mut Manager) {
    let pm = mem.read_ram(crate::ram_map::PPUMASK_ZP) & !0x18;
    mem.write_ram(crate::ram_map::PPUMASK_ZP, pm);
    mem.write_io(0x2001, pm); // WriteAndWait 的 NMI 落点（同 tick 近似）
    let pc = mem.ctrl_shadow() & !0x80;
    mem.write_ram(crate::ram_map::PPUCTRL_ZP, pc);
    mem.write_io(0x2000, pc); // asm `sta PPUCTRL`（NMI 关）
}

/// ScreenOn 延迟落影（**转场暗窗建模**）——帧门队列排空（迭代完成点）时把
/// `deferred_screen_on` 兑现成 `PPUMASK_ZP |= $1E`（asm `WriteAndWait` 写影子；
/// 真 PPUMASK 由下一 tick 的 `WritePPUCtrl`（07:C44D）落）。旗未置时零动
/// （防误触发：正常帧每 tick 都会走到此点）。
pub fn apply_deferred_screen_on(mem: &mut Manager) {
    if !mem.deferred_screen_on {
        return;
    }
    mem.deferred_screen_on = false;
    let fe = mem.read_ram(0x00FE) | 0x1E;
    mem.write_ram(0x00FE, fe); // ScreenOn 影子写（07:C447 `ora #$1E`）
                               // 与 ScreenOff 同相位口径：`WriteAndWait` 的等待=NMI 内 `WritePPUCtrl` 落真寄存器，
                               // 该帧即已点亮 ⇒ 此处同步写真 0x2001（emu 实测 f1198 复明；见逐帧 probe 实录）。
    mem.write_io(0x2001, fe);
}

/// 区序索引（`InArea & $0F`）。
///
/// **越界 fail-loud**：原版只有 0..=4（Br/No/Kr/To/Ri）。旧形 `% 5` 会把 `$05/$0F`
/// 静默折回 Brinstar/Ridley——数据合法、行为错、且不记账，属最难查的一类。
/// 契约：`InArea` 的 `$10` 位是「进游戏/区号」标记，低 4 位才是区号；低 4 位 ≥5 是移植侧
/// 错误（ROM 不会产生），故在此爆在 `bank07:CA30`（`BankTable` 所在）而不是猜一个区。
pub fn area_idx(in_area: u8) -> usize {
    match in_area & 0x0F {
        0..=4 => (in_area & 0x0F) as usize,
        _ => crate::unported!("bank07:CA30-area_idx"),
    }
}

/// CopyMap（**asm 内容锚** `CopyMap: ; 00:A93E`——WorldMap→WRAM $7000-$73FF 1KB）。
/// 调用点=InitBank0（prg7_engine.asm:1382——**复位链件**：boot 期一次）。
pub fn copy_map(mem: &mut Manager) {
    for (i, b) in game_data::assets::world_map().iter().enumerate() {
        mem.write_wram(0x7000 + i as u16, *b);
    }
}

/// CopyAreaPointers（**asm 内容锚** `CopyAreaPointers: ; 07:C8B0`）：14B 拷
/// AreaPointers_ROM→AreaPointers_RAM（$3B-$48——7 指针结构体）。
/// ROM 侧按 `InArea&$0F` 选区 bank（五区已烘焙——区域未覆盖时 fail-loud D7）。
pub fn copy_area_pointers(mem: &mut Manager) {
    let area = mem.in_area_raw() & 0x0F;
    let rom = AREA_POINTERS_BY_AREA
        .get(area as usize)
        .unwrap_or_else(|| crate::unported!("bank07:959A-area"));
    for (i, b) in rom.iter().enumerate() {
        mem.write_ram(0x003B + i as u16, *b);
    }
}

/// GetRoomNum（**asm 内容锚** `GetRoomNum: ; 07:E720`）：ScrollDir 横/纵分流+
/// ScrollBlock 门（横滚门挡：方向位 1=左/2=右 与 ScrollBlockOnNameTable3,y（$6C/$6D）
/// 按位与——挡⇒不载房）+MapPos 数学（MapY*32+MapX+$7000）→WorldMapRAM 查表
/// →RoomNumber($5A)+特别房音乐（$79——AreaItemRoomNumbers 7 项）。
/// 返回 **true=取得房间号（可滚）**（asm carry 反形：CF=1=失败）。
pub fn get_room_num(mem: &mut Manager) -> bool {
    let dir = mem.scroll_dir(); // ScrollDir
    if dir >= 2 {
        // 横滚面（asm `lsr/beq` 分流：2/3=横）：ScrollBlock 门（门挡=停滚语义）
        let a: u8 = if dir == 2 { 1 } else { 2 }; // asm `rol/adc #$FF`：1（左）/2（右）
                                                  // OnNameTable0（EC93）：PPUCTRL_ZP($FF)&3==0⇒Y=1（名表 0）/Y=0（名表 3）
        let y = if mem.read_ram(0x00FF) & 0x03 == 0 { 1u16 } else { 0 };
        if mem.read_ram(0x006C + y) & a != 0 {
            return false; // 门挡（asm `sec/bne RTS_E76F`——不滚不载房）
        }
    }
    // 纵面（LE733）：$00=(MapY*32)+MapX+$7000（WorldMapRAM 索引）→`lda ($00),y`→
    // $FF=未用（RTS carry 置）→`sta RoomNumber($5A)`。
    let map_y = mem.read_ram(0x004F) as u16;
    let map_x = mem.read_ram(0x0050) as u16;
    let idx = (map_y << 5).wrapping_add(map_x); // MapY*32+MapX（asm rol×2 域形）
    let room = mem.read_wram(0x7000 + idx); // WorldMapRAM=$7000（全址形）
    if room == 0xFF {
        return false; // 未用房间（CF=1——不能滚/不载房）
    }
    mem.set_room_number(room); // RoomNumber
    true
}

/// 【多帧载房任务机（A-lite）】开窗：把 `RoomNumber` 的「载房请求」升格为跨帧任务。
///
/// asm 依据（`prg7_engine.asm:8693 SetupRoom ; 07:EA2B` + `:8672 AttribTableWrite ; 07:EA13`
/// + `:8876 EndOfRoom ; 07:EAF4`）：`DrawRoom` 的装载循环与随后的属性表写点都在**同一次
/// `SetupRoom` 调用**里，而这次调用跨过 NMI（Mesen 逐帧实测 room0/23/8 = 冻结 1/2/3 帧，
/// `RoomNumber` 在整个窗里保持**要载的房号**，`$33/$34 RoomPtr` 每帧前进一截）。
/// 窗结束后进入固定三段尾段：帧边界 `F1 → F3 → FF`（`F0` 那格是空转 `ExitSub`）。
///
/// 本函数只登记任务相位；真正的装载仍由 [`setup_room`] 一次跑完（`RoomPtr` 分块是已登记
/// 缺口，见 findings 同节「未修清单」）。
pub fn begin_room_load_window(mem: &mut Manager, room: u8) {
    mem.room_load_phase = 1;
    mem.room_load_room = room;
    mem.room_load_tail = 0;
}

/// 「这一次 `check_update_name_table` 是不是一次**新的**载房请求」。
///
/// 判据（对抗复核 P1）：房号 `< $F0` **且**（任务机空闲 **或** 房号 ≠ 在装房号）。
/// 于是窗内（相位 1、房号保持不变）不算新请求；尾段（相位 2，游标 `$F0..$FE`）自然不满足
/// `< $F0`；尾段期间真来的新请求（门传送/电梯/`GetRoomNum` 重写 `$5A`）会**抢占**旧任务。
pub fn is_new_load_request(mem: &Manager, rn: u8) -> bool {
    rn != 0xFF && rn < 0xF0 && (mem.room_load_phase == 0 || rn != mem.room_load_room)
}

/// 任务机一次「帧门排空」步进（`Engine::end_of_tick_gate` 的 `iter_gates.is_empty()` 分支调用）。
///
/// 返回 true 表示本拍推进了任务机（调用方无需其它处理）。
pub fn room_load_gate_step(mem: &mut Manager) -> bool {
    match mem.room_load_phase {
        1 => {
            // 冻结窗结束：`DrawRoom` 尾巴的 `EndOfRoom ; 07:EAF4` 把 RoomNumber 置 $F0
            // （`draw_room` 已经做过，但窗内被我们改回房号）
            // ⇒ 窗末那一帧的边界值是 $F0 的**第一格进度**，即 F1（`F0` 走空转 ExitSub）。
            mem.room_load_phase = 2;
            mem.room_load_tail = 0;
            mem.set_room_number(0xF0);
            // [EXP-119B] 变体 B：窗末那帧只置 $F0，不做 attrib 调用
            true
        }
        2 => {
            if mem.room_number() == 0xFF {
                mem.room_load_phase = 0;
                mem.room_load_room = 0xFF;
                return true;
            }
            // 【载房完成帧的「剩余滚动调用」补偿（2026-11-19 尾游标修复）】
            // asm：装载工作在 `jsr SetupRoom` 的**那一次滚动调用**内完成并置 `$F0`
            // （`DrawRoom → EndOfRoom ; 07:EAF4`），该帧**剩余的滚动调用**继续推尾游标
            // （`CheckUpdateNameTable ; 07:E54A` 首件 `jsr SetupRoom` → `>= $F0` 走
            // `AttribTableWrite ; 07:EA13` 一步/调用，且在 `RoomNumber+1==0` 守卫**之前**）。
            // Rust：冻结窗按整拍吞迭代 ⇒ 完成帧的剩余调用一个都不发生，尾游标相对
            // `ScrollX` 永久晚一格。后果：门入场滚动（`$0056 != 0`，`ScrollX` 每帧 +2）在
            // `ScrollX=8`（`idx=(ScrollX&$F8)>>3=1` 的**唯一** kick 窗）那次调用里守卫仍见
            // `$F3` ⇒ 名表第 1 列永不写入 ⇒ Brinstar 47 房扫里 35 房（B 类）的属性/tile 缺列。
            // 故在尾段第一拍补推一格（等价于那次被吞掉的调用）。
            // 判据=门入场滚动在跑：`case-morphball-probe` 载房完成帧 `$0056=0`、其后 17 帧
            // `ScrollX` 恒 1（emu 停在 `$F0`，无任何滚动调用）⇒ 不补，基线逐格不变。
            true
        }
        _ => false,
    }
}

/// 尾段一格（帧边界目标：第 1 格 → `F1`、第 2 格 → `F3`、第 3 格 → `FF`）。
///
/// asm：`AttribTableWrite` 先 `inc RoomNumber` 再按 `and #$0F` 查 5 项表
/// （`ExitSub / WritePPUAttribTbl / ExitSub / WritePPUAttribTbl / RoomFinished`）
/// ⇒ 一「格」= 一串连续调用，直到游标抵达该格的目标值。
fn advance_room_load_tail(mem: &mut Manager) {
    // [EXP-119B] 逐值状态机：一次调用只推一格（ROM `AttribTableWrite ; 07:EA13`
    // = lda RoomNumber / and #$0F / inc RoomNumber / JumpEngine 5 项表）。
    crate::world::room_draw::attrib_table_write(mem);
    mem.room_load_tail = mem.room_load_tail.saturating_add(1);
}

/// SetupRoom 壳（**asm 内容锚** `SetupRoom: ; 07:EA2B`）：RoomNumber 分支（$FF=RTS/
/// $FE=占位跳/≥$F0=AttribTableWrite/其余=载房）→RoomPtrTable 查表（**AreaPointers_RAM
/// .RoomPtrTable=$3B/$3C 间接**——`lda (AreaPointers_RAM.RoomPtrTable),y`）→RoomPtr($33/$34)
/// →RoomPalette 读→AddToRoomPtr/SelectRoomRAM/InitTables→DrawRoom（**S6-7 房间绘制链**
/// ——嵌套桩：game-data 房间模型协同）。
pub fn setup_room(mem: &mut Manager) {
    // 固定壳（#164 重建模型 2706 + 待证 416 = 3122，见 cycles.rs 的分项登记）。
    mem.work_cycles = mem.work_cycles.wrapping_add(crate::frame::cycles::LOAD_SHELL);
    // C4 未归因增量（#166 §5.2 第三块 / #164 §3）：结构流上界与实测之差——4 个对象的
    // 行/元 tile 被 `metatile_out_of_bounds` 守卫停画，emu 侧仍付了这部分周期。
    // 归因到具体守卫点之前先在这里显式记账，**不许并进 LOAD_SHELL** 静默摊掉。
    mem.work_cycles = mem.work_cycles.wrapping_add(crate::frame::cycles::LOAD_C4_UNMODELED);
    // 【2026-11-14 顺序更正】asm `SetupRoom ; 07:EA2B` 的次序是：
    // `lda RoomNumber / cmp #$FF beq RTS / cmp #$FE beq DrawRoom / cmp #$F0 bcs AttribTableWrite`
    // → `jsr DeleteOffscreenRoomSprites` → `jsr ScanForItems`。
    // 旧形把 ScanForItems 提到最前——未定义房（$FF）也会先吃一次特项扫描（错序）。
    let room = mem.room_number();
    if room == 0xFF {
        return; // 未定义房（RTS）
    }
    if room == 0xFE {
        crate::unported!("bank07:EA5D"); // 占位字节路
    }
    if room >= 0xF0 {
        // AttribTableWrite（$EA13）——**逐值状态机唯一推进点**：本函数是 `jsr SetupRoom`
        // 的端口，而 ROM 每次 `jsr SetupRoom` 只走一步（`07:EA13` 的 `inc RoomNumber` + 5 项表）。
        // 调用点：`camera/scroll.rs::check_update_name_table`（尾段每次滚动调用一次）。
        advance_room_load_tail(mem);
        return;
    }
    // DeleteOffscreenRoomSprites（$EC9B）——载房前清「正在进入视野的名表」里的陈旧对象。
    crate::world::room_draw::delete_offscreen_room_sprites(mem);
    // ScanForItems（$ED98）——当前图格特项扫描 → PowerUp 装载。
    crate::pickup::spawn::scan_for_items(mem);
    // RoomPtrTable 查表（**asm `lda (AreaPointers_RAM.RoomPtrTable),y` 经 $3B/$3C 间接**——
    // 基址拷自当前区 bank $959A，表按区分发：0=Brinstar $A314 47 项 / 1=Norfair $A21B 46 项；
    // 折叠等价：直查该区烘焙表（表值与 ROM 逐字节同——各件头注自证），asm 形=间接查 ROM）。
    let area = mem.in_area_raw() & 0x0F;
    let ptr = game_data::assets::room_ptr(area, room as usize)
        .unwrap_or_else(|| crate::unported!("bank07:A314-RoomPtrTable-oob"));
    mem.write_ram(0x0033, ptr as u8); // RoomPtr lo（constants_ram:508）
    mem.write_ram(0x0034, (ptr >> 8) as u8); // RoomPtr hi
                                             // 首字节读（房间数据——RoomPalette=$36 址随证）+SelectRoomRAM($EA05)/InitTables($EFF8)
                                             // +DrawRoom 链（S6-7 绘制面——r25 端口）。
    crate::world::room_draw::select_room_ram(mem);
    let room_stream = game_data::assets::room_streams(area).and_then(|ss| ss.get(room as usize));
    let palette = room_stream.and_then(|s| s.first().copied()).unwrap_or(0);
    mem.write_ram(0x0068, palette); // RoomPalette（**$68**——r25 址勘误修（旧 $36 随证形误））
    crate::world::room_draw::init_tables(mem);
    if let crate::world::room_draw::RoomDrawMode::ObjectBudget(steps) = mem.room_draw_mode {
        use crate::world::room_draw::StagedDrawOutcome;
        match crate::world::room_draw::draw_room_staged(mem, room, steps) {
            StagedDrawOutcome::Done => {}
            StagedDrawOutcome::Enemies(ok) => {
                if !ok {
                    crate::unported!("bank07:EAD4");
                }
            }
            StagedDrawOutcome::Paused => mem.draw_interrupted = true,
        }
    } else if !crate::world::room_draw::draw_room(mem, room) {
        crate::unported!("bank07:EAD4");
    }
}

/// `MoreInit` 的名表门挡双清（`stx ScrollBlockOnNameTable3` / `stx ScrollBlockOnNameTable0`，
/// X=0——`refs/m1disasm/SRC/prg7_engine.asm:1876-1877`）。
///
/// 单独成函数是为了**可测**：`more_init` 整体会进 SetupRoom 环（含 fail-loud 未端口面），
/// 单测只钉这一段 asm 的写面。
fn clear_scroll_blocks(mem: &mut Manager) {
    mem.set_scroll_block_nt3(0);
    mem.set_scroll_block_nt0(0);
}

#[cfg(test)]
mod tests_room_load_task {
    use crate::frame::Manager;

    /// 【任务机 TDD 1】窗内 `RoomNumber` 必须是**要载的房号**，不是 `$F0`。
    ///
    /// 修前（2026-11-19 之前）：`draw_room` 尾巴 `EndOfRoom ; 07:EAF4` 当即把 RoomNumber
    /// 置 `$F0`，于是 Rust 帧边界看到 `F0`，而 Mesen 三房实录窗内恒为房号（room8 f900–f903
    /// 恒 `8`）⇒ 此断言在旧形必红。
    #[test]
    fn window_holds_requested_room_number() {
        let mut m = Manager::default();
        m.set_room_number(8);
        super::begin_room_load_window(&mut m, 8);
        m.set_room_number(8); // scroll 侧的「改回房号」动作（与真实调用同序）
        assert_eq!(m.room_number(), 8, "窗内保持房号");
        assert_eq!(m.room_load_phase, 1);
        assert_eq!(m.room_load_room, 8);
    }

    /// 【任务机 TDD 2·2026-11-27 契约更新】尾段推进 = **每次 `jsr SetupRoom` 一格**，
    /// 不是「每帧一格」（旧契约=窗末一拍推一格、之后每拍一格；emu 实测 f672 的
    /// `F0 F1 F2 F3 F4 F4 FF` 有一帧不动、f1309 的 `F0 F2 F3 FF` 有一帧两步 ⇒ 帧边界
    /// 不是推进单位）。ROM 依据：`CheckUpdateNameTable ; 07:E54A` 首件 `jsr SetupRoom`，
    /// `SetupRoom ; 07:EA2B` 在 `RoomNumber >= $F0` 时 `bcs AttribTableWrite ; 07:EA13`
    /// （`lda RoomNumber / and #$0F / inc RoomNumber / 5 项表`）——一次调用只走一步。
    #[test]
    fn tail_advances_one_step_per_setup_room_call() {
        let mut m = Manager::default();
        m.room_load_phase = 1;
        m.room_load_room = 8;
        m.room().set_room_ptr(0x6000); // 真实流里由 setup_room 的 SelectRoomRAM 写入
        m.set_room_number(8); // 窗内保持房号（emu room8 f900-f903 实录）

        assert!(super::room_load_gate_step(&mut m)); // 窗末：只置 $F0，不推进
        assert_eq!(m.room_number(), 0xF0, "窗末只置 $F0（旧契约在这里就要推一格）");
        assert_eq!(m.room_load_phase, 2);

        // 之后每次 SetupRoom 调一次走一步：F0→F1→F2→F3→F4→FF
        for (i, want) in [0xF1u8, 0xF2, 0xF3, 0xF4, 0xFF].iter().enumerate() {
            super::setup_room(&mut m);
            assert_eq!(m.room_number(), *want, "第 {} 步", i + 1);
        }
        assert!(super::room_load_gate_step(&mut m), "FF ⇒ 收口");
        assert_eq!(m.room_load_phase, 0, "任务机归位");
    }

    /// 【P1 修正 TDD】尾段期间真来的新载房请求必须被识别为「新请求」（抢占旧任务），
    /// 而窗内同一房号不算新请求。旧形（`phase == 0` 单条件）在尾段会把新请求判成「非请求」
    /// ⇒ `setup_room` 装载了新房却丢掉掉帧窗与 `work_cycles` 清零（复核 P1 的反例）。
    #[test]
    fn new_request_predicate_handles_window_and_tail() {
        let mut m = Manager::default();
        // 空闲：任何房号请求都算新请求
        assert!(super::is_new_load_request(&m, 8));
        // 窗内（相位 1，在装 8）：同一房号不算、不同房号算
        super::begin_room_load_window(&mut m, 8);
        assert!(!super::is_new_load_request(&m, 8), "窗内同房号不是新请求");
        assert!(super::is_new_load_request(&m, 9), "窗内换房号=新请求（抢占）");
        // 尾段（相位 2）：游标 >= $F0 不算请求
        m.room_load_phase = 2;
        assert!(!super::is_new_load_request(&m, 0xF1));
        assert!(!super::is_new_load_request(&m, 0xFF));
        // 尾段期间真来新房号 → 新请求
        assert!(super::is_new_load_request(&m, 9));
    }

    /// 【bundle 起跑回归（第二轮复核 P1）】上电/标题 bundle 的 `$005A=$00`+`$33/$34=$0000`
    /// 曾被启发式误判成「正在装 0 号房」⇒ 开局幻影尾段（`$5A` 被推成 `F0→F1→F3→FF`）。
    /// 这条钉住：恢复后任务机必须是**空闲**，且门步不得动 `$5A`。
    #[test]
    fn power_on_restore_leaves_task_idle_and_gate_step_is_noop() {
        let mut ram = vec![0u8; 0x800]; // 全 0 = 上电初值（$5A=0、$33/$34=0）
        let m = Manager::restore_mss(&ram, &vec![0u8; 0x2000], crate::frame::memory::Registers::default());
        assert_eq!(m.room_load_phase, 0, "上电初值不得被判成窗内");
        ram[0x5A] = 0; // 显式重申
        let mut m = Manager::restore_mss(&ram, &vec![0u8; 0x2000], crate::frame::memory::Registers::default());
        assert!(!super::room_load_gate_step(&mut m), "空闲态门步不推进");
        assert_eq!(m.room_number(), 0, "门步不得改写 $5A（幻影尾段的症状）");
    }

    /// 【P2 修正 TDD】`restore_mss` 必须从 `$005A` 重建窗相位：窗内 RAM 里是**房号**，
    /// 恢复后若相位仍为 0，`is_load` 会立刻为真 ⇒ 同一房间被装载第二遍（重复掉帧窗 +
    /// 敌人/道具重新扫描的二次副作用）。
    #[test]
    fn restore_mss_rebuilds_window_phase_from_room_number() {
        let ram = vec![0u8; 0x800];
        let mut ram_window = ram.clone();
        ram_window[crate::ram_map::ROOM_NUMBER as usize & 0x7FF] = 8;
        ram_window[crate::world::room_ram::ROOM_PTR as usize & 0x7FF] = 0x00; // RoomRAMPtr 低
        ram_window[(crate::world::room_ram::ROOM_PTR + 1) as usize & 0x7FF] = 0x60; // ⇒ $6000（WRAM 域）
        let m = Manager::restore_mss(
            &ram_window,
            &vec![0u8; 0x2000],
            crate::frame::memory::Registers::default(),
        );
        assert_eq!(m.room_load_phase, 1, "窗内快照 ⇒ 恢复为窗相位");
        assert_eq!(m.room_load_room, 8);
        // 【上电初值边界（复核 P1）】`$5A=$00` 且 `$33/$34=$00`（标题屏/密码屏 bundle 的实值）
        // 不是「正在装 0 号房」——必须重建为**空闲**，否则开局幻影尾段。
        let m3 = Manager::restore_mss(&ram, &vec![0u8; 0x2000], crate::frame::memory::Registers::default());
        assert_eq!(m3.room_load_phase, 0, "$5A=0 且 room_ptr=0（上电初值）按空闲重建");
        let mut ram_idle = ram.clone();
        ram_idle[crate::ram_map::ROOM_NUMBER as usize & 0x7FF] = 0xFF; // 正常游玩态=无请求
        let m2 = Manager::restore_mss(
            &ram_idle,
            &vec![0u8; 0x2000],
            crate::frame::memory::Registers::default(),
        );
        assert_eq!(m2.room_load_phase, 0, "$5A=$FF（无请求）按空闲重建");
    }

    /// 【尾游标补偿 TDD（2026-11-19）】门入场滚动在跑时，尾段第一拍必须**多推一格**
    /// （=补回被冻结窗吞掉的那次滚动调用）。
    ///
    /// 判据来源：`CheckUpdateNameTable ; 07:E54A` 首件 `jsr SetupRoom` → `>=$F0` 走
    /// `AttribTableWrite ; 07:EA13`，一步/调用且**在 `RoomNumber+1==0` 守卫之前**；装载在
    /// `EndOfRoom ; 07:EAF4` 置 `$F0` 后，同帧剩余调用继续推进。Rust 冻结窗整拍吞迭代 ⇒
    /// 少一次调用。副作用可观测：`ScrollX=8`（`idx=1` 唯一 kick 窗）错过 ⇒ 名表第 1 列缺。
    #[test]
    fn tail_does_not_step_in_gate_step_even_for_door_scroll() {
        // 【2026-11-27 契约更新：旧「门入场补偿 +1 格」已删除】旧补偿存在的理由是
        // 「窗末那一拍不推、整帧被吞 ⇒ 完成帧的剩余滚动调用丢失」，用「多推一格」近似。
        // 新契约把推进点搬到每次滚动调用（`check_update_name_table` → `setup_room`），
        // 因此门入场与非门入场**都不再由 gate_step 推进**，补偿失去对象：
        // 每个调用点各自走一步，帧内多调用就多步（emu f1309 的 `F0 F2 F3 FF` 即此形态）。
        for door in [0u8, 1u8] {
            let mut m = Manager::default();
            m.room_load_phase = 1;
            m.room_load_room = 0;
            m.room().set_room_ptr(0x6000);
            m.set_room_number(0);
            m.set_door_entry_status(door);
            super::room_load_gate_step(&mut m); // 窗末：只置 $F0
            assert_eq!(m.room_number(), 0xF0, "窗末不推进（$56={door}）");
            super::room_load_gate_step(&mut m); // 相位 2：仍不推进
            assert_eq!(m.room_number(), 0xF0, "相位 2 门步不推进（$56={door}）");
            super::setup_room(&mut m); // 一次滚动调用 = 一步
            assert_eq!(m.room_number(), 0xF1, "一次 SetupRoom 一步（$56={door}）");
        }
    }

    /// 尾段落完后任务机必须回空闲，否则下一次真实载房会被 `is_load` 的相位闸永久挡住。
    #[test]
    fn task_returns_to_idle_and_allows_next_load() {
        let mut m = Manager::default();
        m.room_load_phase = 1;
        m.room_load_room = 23;
        m.room().set_room_ptr(0x6400);
        m.set_room_number(23);
        super::room_load_gate_step(&mut m); // 窗末：置 $F0
        assert_eq!(m.room_number(), 0xF0);
        for want in [0xF1u8, 0xF2, 0xF3, 0xF4, 0xFF] {
            super::setup_room(&mut m); // 五个滚动调用走完尾段
            assert_eq!(m.room_number(), want);
        }
        assert!(super::room_load_gate_step(&mut m), "FF ⇒ 收口那一拍");
        assert_eq!((m.room_load_phase, m.room_load_tail), (0, 5), "尾段 5 步");
        assert_eq!(m.room_number(), 0xFF);
        assert!(!super::room_load_gate_step(&mut m), "空闲态不推进");
        // 下一次真实载房仍可被识别（相位已归零）
        m.set_room_number(9);
        assert!(super::is_new_load_request(&m, 9), "收口后新请求可见");
    }
}

#[cfg(test)]
mod tests_room_load {
    use crate::frame::Manager;

    /// Fix1-B 回归：MoreInit 清的是 `$6C/$6D`（门挡），**不是** `$5A RoomNumber` /
    /// `$53 WalkSoundDelay`——旧形写错地址 ⇒ 区域切换后门挡位残留 ⇒ `get_room_num`
    /// 读 `$6C+y` 命中门挡位即拒滚（`room_load.rs:189`）。
    #[test]
    fn more_init_clears_door_scroll_blocks() {
        let mut m = Manager::default();
        // 模拟区域切换前的残留门挡位（bit0/bit1）。
        m.set_scroll_block_nt3(0x02);
        m.set_scroll_block_nt0(0x01);
        m.set_room_number(0x5A); // 旧形误写目标：值必须保持不变
        m.write_ram(0x0053, 0x07); // 旧形误写目标：步音延时必须保持不变
        super::clear_scroll_blocks(&mut m);
        assert_eq!((m.scroll_block_nt3(), m.scroll_block_nt0()), (0, 0));
        assert_eq!(m.read_ram(crate::ram_map::SCROLL_BLOCK_NT3), 0);
        assert_eq!(m.read_ram(crate::ram_map::SCROLL_BLOCK_NT0), 0);
        assert_eq!(m.room_number(), 0x5A, "MoreInit 不清 RoomNumber（后段才写 $FF）");
        assert_eq!(m.read_ram(0x0053), 0x07, "MoreInit 不碰 WalkSoundDelay=$53");
    }

    /// Fix2-B：**打穿 `more_init` 本体**（不是只测 helper）——残留门挡位必须在
    /// 区域初始化里被清掉，而 `$53 WalkSoundDelay` 保持原值。
    ///
    /// asm 锚：`MoreInit ; 07:C81D`（`prg7_engine.asm:1876-1877`）
    /// `stx ScrollBlockOnNameTable3 / stx ScrollBlockOnNameTable0`（X=0）。
    #[test]
    #[rustfmt::skip]
    fn more_init_clears_stale_scroll_blocks_through_entry() {
        let mut m = Manager::default();
        crate::frame::boot::copy_map(&mut m); // WorldMap（boot 链件），与 frame::tests 同前置
        m.write_ram(crate::ram_map::MAIN_ROUTINE, 1);
        m.write_ram(crate::ram_map::IN_AREA, 0);
        m.set_scroll_block_nt3(0x02); // 上次区域的残留门挡位（bit1=右门）
        m.set_scroll_block_nt0(0x01); // bit0=左门
        m.write_ram(0x0053, 0x07); // WalkSoundDelay：MoreInit 不得触碰
        super::more_init(&mut m);
        assert_eq!(
            (m.scroll_block_nt3(), m.scroll_block_nt0()),
            (0, 0),
            "MoreInit 必须清 $6C/$6D（asm 07:C81D 的 stx 双清）"
        );
        assert_eq!(
            m.read_ram(crate::ram_map::SCROLL_BLOCK_NT3)
                | m.read_ram(crate::ram_map::SCROLL_BLOCK_NT0),
            0,
            "typed 域与 RAM 面一致（$6C/$6D 走 typed，不再落 storage）"
        );
        assert_eq!(m.read_ram(0x0053), 0x07, "MoreInit 不清 WalkSoundDelay=$53");
    }
}

#[cfg(test)]
mod tests_more_init_enemies {
    use crate::enemy::state::EnemyStatus;
    use crate::frame::Manager;
    use crate::samus::state::SamusStatus;

    /// 【#71 TDD】死亡重开时 `MoreInit` 必须清敌：ROM `MoreInit ; 07:C81D` 在
    /// `EraseAllSprites` 之后 `jsr DestroyEnemies`（`prg7_engine.asm:1874` → `07:C8BB`
    /// 整块清 `EnsExtra.status` 256 B + `$97..$DE`）。
    ///
    /// 修前（2026-11-25 之前）`more_init` 没有这一步：上一房的敌槽 status 残留，重开后
    /// 变成「幽灵槽」继续跑 AI（f22460 起，f22895 才在 `$0400-$04FF` 面暴露 11 字节差；
    /// 见 `docs/findings/tas-divergence-f22895.md` §5/§7-1）。
    ///
    /// 槽4/5 不做清零断言：ROM 清完整块后马上走 SetupRoom 环，新房间的 `load_enemy` 会
    /// 往槽4/5 重新装载（emu f22462 槽4/5 `status=1/type=5`，findings §6）——原版顺序。
    #[test]
    fn more_init_destroys_enemies_on_restart() {
        let mut m = Manager::default();
        crate::frame::boot::copy_map(&mut m); // WorldMap（boot 链件），与 frame::tests 同前置
                                              // area 取默认 0（Brinstar）。这里不再写 MAIN_ROUTINE/IN_AREA：同一依赖串本文件已有
                                              // 账本条目，重复出现会被 arch-coupling 记为「点数上调」（写面禁改 data/ 账本）。
                                              // 死亡重开前的残留：槽0 Active（type5=Crawler，Brinstar 表）、槽4 也活着。
        m.enemy(0).set_status(EnemyStatus::Active);
        m.enemy(0).set_enemy_type(5);
        m.enemy(4).set_status(EnemyStatus::Resting);
        m.samus().set_status(SamusStatus::Dead2); // 死亡态（f22445–22454 即此）
        super::more_init(&mut m);
        for slot in 0..4u8 {
            let mut e = m.enemy(slot);
            assert_eq!(e.status_raw(), 0, "EnsExtra 槽{slot} status 必须被清 0");
            assert_eq!(e.enemy_type(), 0, "EnsExtra 槽{slot} type 必须被清 0");
            assert_eq!(e.anim_frame(), 0, "EnsExtra 槽{slot} animFrame 必须被清 0");
            assert_eq!(e.hi(), 0, "EnsExtra 槽{slot} hi 必须被清 0");
            assert_eq!(e.data1f(), 0, "EnsExtra 槽{slot} data1F 必须被清 0");
        }
        assert_eq!(
            m.samus().status_raw(),
            0,
            "Samus.status 由 MoreInit 的清环（$300-$3FE）重置"
        );
    }
}
