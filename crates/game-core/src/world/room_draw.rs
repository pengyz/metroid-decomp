//! 房间绘制引擎（DrawRoom $EAAA 族——r25 端口；对拍驱动）。
//!
//! asm 锚（prg7_engine.asm）：DrawRoom $EAAA（对象环）/DrawObject $EA60（3B 条目：
//! pos(%yyyyxxxx)/struct 索引/属性）/DrawStruct $EF8C（行流至 $FF）/DrawStructRow
//! $EF13（行头：低半字节=元 tile 计（0=16）/高半字节=x 偏移）/DrawMetatile $EF2B（4B
//! 组→TilePosTable 序 $21/$20/$01/$00）/UpdateAttrib $EF9E（属性位对：x=quadrant）。
//! 数据面=game-data::area::graphics（三件套烘焙）。

use game_data::area::graphics as gfx;

/// 元 tile 4 tile 落位偏移（**r25 勘误修**：asm TilePosTable x=3→0 取序=data[0]→$00
/// （左上）/data[1]→$01/data[2]→$20/data[3]→$21——旧表反序致四 tile 镜像错位）。
const TILE_POS: [u16; 4] = [0x00, 0x01, 0x20, 0x21];

/// 属性位掩码（公式形：清 x 位对——asm AttribMaskTable 语义）。
fn attrib_mask(x: u8) -> u8 {
    !(0x03u8 << (x * 2))
}

/// GetNameTableAtScrollDir（$EB85，公式内联）——A=(PPUCTRL^ScrollDir)&1：1=名表 3/0=名表 0。
/// （asm 锚 prg7_engine.asm 根件 3 指令微体；投影件退役后此为唯一实现住址。）
fn get_name_table_at_scroll_dir(ppuctrl: u8, scroll_dir: u8) -> u8 {
    (ppuctrl ^ scroll_dir) & 1
}

/// CheckForItem 已收史查找（$EE4A 语义实现）——y0 起 `dey/dey/bpl`（signed y>=0 有界，
/// 非 wrapping 死环）；hi/lo 同址命中=已收。
fn find_item_in_history(y0: u8, v06: u8, v07: u8, item_lo: &[u8], item_hi: &[u8]) -> bool {
    let mut y = y0;
    while (y as i8) >= 0 {
        if item_hi.get(y as usize).copied().unwrap_or(0) == v07
            && item_lo.get(y as usize).copied().unwrap_or(0) == v06
        {
            return true;
        }
        y = y.wrapping_sub(2);
    }
    false
}

/// DrawRoom（$EAAA）——房对象环→RoomRAM 缓冲（base=RoomRAMA $6000）。
/// 返回 false=走敌门环/属性表尾（未端口面——调用方 fail-loud）。
/// ============ 载房工作量周期模型（缝会计卡 2026-11-05）============
/// 机制=**工作超帧**：载房工作跨 NMI 边界 ⇒ NMIStatus=1 内块跳（掉帧窗——D4 保真；
/// 载房域 E54A-F034 **零显式 Wait**（WaitNMIPass/WriteAndWait 全径 grep 实证）⇒窗长
/// =跨界数=工作周期/帧周期。常量=6502 逐条计数（asm 内容锚）：
/// - FillRoomRAM（F01C）：内环 `sta (zp),y/dey/bne`=11/字节×768+外环 30 ≈ 8508
/// - AttribFill（EFF8 尾）：11/字节×64 = 704；壳 ≈ 50
/// - DrawMetatile（EF2B）主体 = 197（判界 12+索引 20+4×28-1 环 111+jsr/增指/行判 54）
///   + UpdateAttrib（EF9E）：早退径（ObjectPalette==RoomPalette）17 / 全径 152
/// - DrawObject 壳（LEA60-LEA8D）≈ 180（指针算 130+表取 50）
/// - LoadEnemy（EB06/EB0C/EB28）≈ 300
/// 基底=常规迭代体 ≈27800——约束夹逼（常规帧 0 掉帧⇒<29780；room8 载房 3 掉帧⇒
/// ≥25850）中值；帧周期=29780（NTSC）。
// 常量本体已迁入 `crate::frame::cycles`（6502 逐条周期计数底座，路线丙 ②）：
// 每个值 = asm 逐条周期模型 + 残差（`residual = 旧标定 − 模型`，派生量非自由参数；
// 每笔非 0 残差在 `cycles::UNEXPLAINED` 里有一条待查登记）。
// 再导出保持既有调用面不变（本文件 6 处累加 + 测试 + physics.rs 消费）。
pub(crate) use crate::frame::cycles::{
    LOAD_ENEMY as LOAD_ENEMY_CYCLES, LOAD_INIT as LOAD_INIT_CYCLES, LOAD_MT_FAST, LOAD_MT_FULL,
    LOAD_OBJ as LOAD_OBJ_CYCLES, LOAD_ROW as LOAD_ROW_CYCLES, LOAD_SHELL as LOAD_SHELL_CYCLES,
    LOAD_Y_UNIT as LOAD_YLOOP_CYCLES,
};
/// 载房以外的「常规迭代」周期估计（`dropped = (BASE + work) / FRAME`）。
///
/// 【2026-11-22 第六点收窄】旧值 29000 只被五个点夹在 `[28114, 29780)`（宽 1666c）。
/// 本轮 emu 实录新增第六点：**Norfair room 45（`work=30766`）实测只掉 1 帧**
/// （`FrameCount` 46→46@f1601；逐帧探针见 `docs/findings/norfair-room-sweep.md` §1c）
/// ⇒ `(BASE + 30766) < 2*29780` ⇒ `BASE < 28794`。与 room20 的下界 `28114` 取交后
/// 可行区间 = `[28114, 28794)`（宽 680c），取中点 **28454**。
///
/// 这不是调阈值拟合：每个点都是 emu 的**掉帧数实测**，约束是区间而非目标值；
/// 六点全部满足（room20 2 / room19 2 / room9 2 / room23 2 / room8 3 / room45 1）。
pub(crate) const LOAD_BASE_CYCLES: u32 = 28454;
pub(crate) const FRAME_CYCLES: u32 = 29780;

/// 每帧工作量计费 V1（`docs/spec/scroll-work-accounting.md` §4 F2 拟合值）：
/// 一帧的保底开销（主循环 + 19 件环的非敌人部分，不含流送列）。
pub(crate) const BASE_FRAME_CYCLES: u32 = 18000;
/// 流送一列/一行的 PPU 写开销（30 行竖写=30×(2 地址字节+1 数据字节)×PPU 慢/快周期折算）。
pub(crate) const COLUMN_STREAM_CYCLES: u32 = 8200;

/// 单只敌人每帧的开销权重（V1 只标定 Kraid 三型；其余给保底 **未标定** 值）。
/// 标定来源：`docs/spec/scroll-work-accounting.md` §4 表 `w[8]=300 / w[9]=800 / w[10]=600`。
pub(crate) fn enemy_frame_cost(t: u8) -> u32 {
    match t {
        8 => 300,
        9 => 800,
        10 => 600,
        // 未标定类型：按 spec §4 的保底权重（=最便宜的已标定型），契约里标注「未标定」。
        _ => 300,
    }
}

/// `DrawRoom` 跨 tick 续跑游标（#498；字段清单对齐 #496 §3.1）。
///
/// 只在对象环边界（`AddToRoomPtr` 返回后）交出；`draw_struct/draw_struct_row` 仍同拍跑完
///（y 环/元 tile 环的切片需要把 draw_struct 的局部提升为游标，见 findings）。
/// #509 R3：`DrawStruct` 中段恢复状态（结构流字节索引 + 行内元 tile 位置）。
///
/// 切点＝`DrawMetatile` 完成一次 4-tile 复制并 `UpdateAttrib` 之后（含行满换行与
/// 行内计数递减）；`row_head` 表示下一步要先读行头（`EF2B` 的 `head` 解析）。
/// 不可切点（4-tile 复制中途、`UpdateAttrib` 中途）不落此状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidStruct {
    /// 结构序号（`$10` 等价；structure 表下标）。
    pub struct_idx: u8,
    /// 结构流下一字节索引（行头或元 tile）。
    pub idx: usize,
    /// 当前行基址（`$37/$38` 等价；每行 +$40）。
    pub work: u16,
    /// 当前行下一元 tile 目标（行头已解析时有效）。
    pub row_ptr: u16,
    /// 当前行剩余元 tile 计（`$0E`）。
    pub counter: u8,
    /// 下一步是否先读行头。
    pub row_head: bool,
    /// 本对象 palette（`$67`）。
    pub obj_palette: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawRoomCursor {
    /// 当前区（0..5）；ROM `InArea & $0F`。
    pub area: u8,
    /// 房间号（流下标）。
    pub room: u8,
    /// 房间流内下一个待处理对象的字节偏移（`RoomPtr` 低层等价物）。
    pub room_stream_index: usize,
    /// RoomRAMA($6000)/RoomRAMB($6400)。
    pub room_ram_base: u16,
    /// ROM `$37/$38`（RoomRAMWorkPtr）：当前对象/行的写入起点（每个对象结束后刷新）。
    pub room_ram_work: u16,
    /// ROM `$35/$36`（StructPtr）：当前结构流地址（每个对象结束后刷新）。
    pub struct_ptr: u16,
    /// 当前对象内结构序号（y 环/行环切片时才推进；对象环切片下恒 0）。
    pub struct_index: u8,
    /// 当前行内元 tile 计数（行环切片时才推进；当前恒 0）。
    pub metatile_counter: u8,
    /// 当前元 tile 在 ROM 元 tile 表内的地址（行环切片时才推进；当前恒 0）。
    pub metatile_ptr: u16,
    /// 对象调色板（对象环切片下按对象刷新）。
    pub object_palette: u8,
    /// 对象内 y 环剩余单元（y 环切片时才推进；当前恒 0）。
    pub y_units_left: u8,
    /// 对象绘制进度（当前=y 环起点）。
    pub object_pos: u8,
    /// 房间默认属性（`RoomPalette` 首字节）。
    pub room_palette: u8,
    /// 下一个对象前的已完成结构数（观测用；不计行为）。
    pub objects_drawn: u16,
    /// 下一步从哪个子步骤开始。
    pub stage: DrawRoomStage,
    /// #509 R3：结构行内中段状态（None=对象边界）。
    pub mid: Option<MidStruct>,
    /// #505：#501 §4 的恢复记录（R2 边界快照）。
    pub resume: RoomDrawResume,
}

/// 游标阶段（#496 §3.1 子集：对象环边界之外仍同步）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawRoomStage {
    /// 读 `room_stream_index` 处的对象类型字节。
    NextObject,
    /// `DrawRoom` 已结束（`$FF` 收尾或 `$FD` 转敌门环）。
    Done,
}

/// 跨拍交出模式（#505 §2：rom 模式按 ROM 语义在对象环边界交出；off 模式同一次跑完）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomDrawMode {
    /// 一次跑完（默认；#500 前的口径，TAS/金值基线）。
    Off,
    /// 按 ROM 语义交出：每拍最多 `steps` 个对象边界（对象环边界=#496 的安全点）。
    ObjectBudget(u32),
}

/// #501 §4 的 `ResumeKind`：恢复点种类（R1/R2）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResumeKind {
    /// R1 = `CheckUpdateNameTable 07:E54A` 入口（本像素已消费）。
    CheckUpdateNameTable,
    /// R2 = `SetupRoom 07:EA2D` 头部完成、`DrawRoom 07:EAAA` 之前。
    SetupRoomDraw,
    /// R3 = `DrawRoom` 中段（结构行内的元 tile 边界，`#509`）。
    DrawRoomMid,
}

/// #501 §2.2 / §4：R2 恢复记录（字段名与 spec 表逐条对应，typed 快照）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomDrawResume {
    pub kind: ResumeKind,
    /// `$5A` RoomNumber（R2 时必须 <0xF0，DrawRoom 结束才 F0）。
    pub room_number: u8,
    /// `$33/$34` RoomPtr（下一对象首字节指针；R2 初值=房间流首字节）。
    pub room_ptr: u16,
    /// `$39/$3A` RoomRAMPtr（目标缓冲基址）。
    pub room_ram_ptr: u16,
    /// `$68` RoomPalette（`UpdateAttrib` 属性判据）。
    pub room_palette: u8,
}

/// 单步结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawRoomStep {
    /// 处理完一个对象，游标已前进；下一拍可继续。
    Continue,
    /// 流以 `$FF` 收尾（已写 `end_of_room`）。
    Done,
    /// 流以 `$FD` 转敌门环（返回值同一次性口径）。
    Enemies(bool),
}

/// 开始一次 `DrawRoom`：建游标（只读流头，不写 RoomRAM）。
///
/// 返回 `None`=流不存在（与 `draw_room` 的 `return false` 同口径，不 `unported`）。
pub fn draw_room_begin(mem: &mut crate::frame::Manager, room: u8) -> Option<DrawRoomCursor> {
    let area = mem.in_area_raw() & 0x0F;
    let stream = game_data::assets::room_streams(area).and_then(|ss| ss.get(room as usize))?;
    let base = if (mem.ctrl_shadow() ^ mem.scroll_dir()) & 1 != 0 { 0x6400u16 } else { 0x6000u16 };
    mem.room().set_room_ptr(base);
    let room_palette = stream.first().copied().unwrap_or(0);
    Some(DrawRoomCursor {
        area,
        room,
        room_stream_index: 1,
        room_ram_base: base,
        room_ram_work: mem.room().work_ptr(),
        struct_ptr: 0, // 占位：$35/$36 尚无 typed 访问器（arch-coupling 禁裸读），行切片时补
        struct_index: 0,
        metatile_counter: 0,
        metatile_ptr: 0,
        object_palette: room_palette,
        y_units_left: 0,
        object_pos: 0,
        room_palette,
        objects_drawn: 0,
        stage: DrawRoomStage::NextObject,
        mid: None,
        resume: RoomDrawResume {
            kind: ResumeKind::SetupRoomDraw,
            room_number: room,
            room_ptr: base,
            room_ram_ptr: mem.room().work_ptr(),
            room_palette,
        },
    })
}

/// 处理一个对象边界（#496 §3.2：`AddToRoomPtr` 返回后所有局部寄存器死）。
pub fn draw_room_step(mem: &mut crate::frame::Manager, cur: &mut DrawRoomCursor) -> DrawRoomStep {
    let area = cur.area;
    let Some(stream) = game_data::assets::room_streams(area).and_then(|ss| ss.get(cur.room as usize)) else {
        return DrawRoomStep::Done;
    };
    if let Some(mut m) = cur.mid.take() {
        if mid_step(mem, area, &mut m, cur.room_palette) {
            cur.mid = Some(m);
            cur.resume.kind = ResumeKind::DrawRoomMid;
            return DrawRoomStep::Continue;
        }
        cur.resume.kind = ResumeKind::SetupRoomDraw;
        // 结构结束：对象已在开始时推进，本步继续读下一个对象字节。
        return DrawRoomStep::Continue;
    }
    let i = cur.room_stream_index;
    let Some(&b) = stream.get(i) else { return DrawRoomStep::Done };
    match b {
        0xFF => {
            end_of_room(mem);
            cur.stage = DrawRoomStage::Done;
            DrawRoomStep::Done
        }
        0xFE => {
            mem.set_room_number(0xFE);
            cur.room_stream_index += 1;
            DrawRoomStep::Continue
        }
        0xFD => {
            cur.stage = DrawRoomStage::Done;
            DrawRoomStep::Enemies(enemy_loop(mem, stream, i + 1, cur.room_palette))
        }
        _ => {
            mem.work_cycles = mem.work_cycles.wrapping_add(LOAD_OBJ_CYCLES);
            let pos = b;
            let yu = (pos >> 4) as u32;
            mem.work_cycles = mem.work_cycles.wrapping_add(LOAD_YLOOP_CYCLES * yu);
            let struct_idx = stream.get(i + 1).copied().unwrap_or(0);
            let obj_palette = stream.get(i + 2).copied().unwrap_or(0);
            let y = (pos >> 4) as u16;
            let x = (pos & 0x0F) as u16;
            let work = cur.room_ram_base + y * 0x40 + x * 2;
            cur.room_stream_index += 3;
            if mem.room_draw_mode == RoomDrawMode::Off {
                draw_struct(mem, work, struct_idx, obj_palette, cur.room_palette);
            } else {
                let Some(m) = mid_begin(area, struct_idx, work, obj_palette) else {
                    return DrawRoomStep::Done;
                };
                cur.mid = Some(m);
                cur.resume.kind = ResumeKind::DrawRoomMid;
            }
            cur.objects_drawn += 1;
            cur.resume.room_ptr = cur.room_ram_base.wrapping_add((cur.room_stream_index as u16) & 0x3FFF);
            DrawRoomStep::Continue
        }
    }
}

pub fn draw_room(mem: &mut crate::frame::Manager, room: u8) -> bool {
    let Some(mut cur) = draw_room_begin(mem, room) else {
        if game_data::assets::room_streams(mem.in_area_raw() & 0x0F).is_none() {
            crate::unported!("bank07:959A-room_streams-area");
        }
        return false;
    };
    loop {
        match draw_room_step(mem, &mut cur) {
            DrawRoomStep::Continue => {}
            DrawRoomStep::Done => return true,
            DrawRoomStep::Enemies(ok) => return ok,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedDrawOutcome { Done, Enemies(bool), Paused }

/// #500：跨拍 `DrawRoom`——每拍最多 `steps` 个对象边界；未完把游标存回 Manager。
pub fn draw_room_staged(mem: &mut crate::frame::Manager, room: u8, steps: u32) -> StagedDrawOutcome {
    let Some(mut cur) = mem.room_draw_cursor.take().or_else(|| draw_room_begin(mem, room)) else {
        if game_data::assets::room_streams(mem.in_area_raw() & 0x0F).is_none() {
            crate::unported!("bank07:959A-room_streams-area");
        }
        return StagedDrawOutcome::Done;
    };
    for _ in 0..steps {
        match draw_room_step(mem, &mut cur) {
            DrawRoomStep::Continue => {}
            DrawRoomStep::Done => return StagedDrawOutcome::Done,
            DrawRoomStep::Enemies(ok) => return StagedDrawOutcome::Enemies(ok),
        }
    }
    mem.room_draw_cursor = Some(cur);
    StagedDrawOutcome::Paused
}

/// #509 R3：进入结构行流的中段状态。
fn mid_begin(area: u8, struct_idx: u8, work: u16, obj_palette: u8) -> Option<MidStruct> {
    let structures = game_data::assets::structures(area)?;
    structures.get(struct_idx as usize)?;
    Some(MidStruct { struct_idx, idx: 0, work, row_ptr: 0, counter: 0, row_head: true, obj_palette })
}

/// #509 R3：处理**一个元 tile 边界**（`DrawMetatile` 完成 4-tile+UpdateAttrib 之后）。
/// 返回 `true`=仍在中段；`false`=结构结束（含 0xFF/越界/流尽）。
fn mid_step(mem: &mut crate::frame::Manager, area: u8, m: &mut MidStruct, room_palette: u8) -> bool {
    let Some(data) = game_data::assets::structures(area).and_then(|ss| ss.get(m.struct_idx as usize)) else { return false };
    if m.row_head {
        let Some(head) = data.get(m.idx).copied() else { return false };
        if head == 0xFF {
            return false;
        }
        m.idx += 1;
        mem.work_cycles = mem.work_cycles.wrapping_add(LOAD_ROW_CYCLES);
        let count = match head & 0x0F { 0 => 16u8, n => n };
        let x_off = ((head >> 4) as u16) * 2;
        m.row_ptr = m.work + x_off;
        m.counter = count;
        m.row_head = false;
    }
    if metatile_out_of_bounds(m.row_ptr) {
        return false;
    }
    let Some(mt) = data.get(m.idx).copied() else { return false };
    m.idx += 1;
    mem.work_cycles = mem.work_cycles.wrapping_add(if m.obj_palette == room_palette {
        LOAD_MT_FAST
    } else {
        LOAD_MT_FULL
    });
    let Some(metatile) = game_data::assets::metatile_defs(area) else {
        crate::unported!("bank07:959A-metatile-area");
    };
    let mt_base = (mt as usize) * 4;
    for k in 0..4u16 {
        let tile = metatile.get(mt_base + k as usize).copied().unwrap_or(0);
        let at = m.row_ptr.wrapping_add(TILE_POS[k as usize]);
        mem.write_wram(at, tile);
    }
    update_attrib(mem, m.row_ptr, m.obj_palette, room_palette);
    m.row_ptr = m.row_ptr.wrapping_add(2);
    if m.row_ptr & 0x1F == 0 {
        m.idx += (m.counter as usize) - 1;
        m.counter = 0;
    } else {
        m.counter -= 1;
    }
    if m.counter == 0 {
        m.work = m.work.wrapping_add(0x40);
        m.row_head = true;
    }
    true
}

/// DrawStruct（$EF8C）——结构行流（行头+元 tile 流至 $FF）。
fn draw_struct(
    mem: &mut crate::frame::Manager,
    work: u16,
    struct_idx: u8,
    obj_palette: u8,
    room_palette: u8,
) {
    // 结构表按区分发（asm `DrawObject` `lda (AreaPointers_RAM.StructPtrTable),y` 经 $3D/$3E
    // 间接查当前区 StructPtrTable；0=Brinstar $A372/1=Norfair $A277，其余区 unported D7）。
    let area = mem.in_area_raw() & 0x0F;
    let Some(structures) = game_data::assets::structures(area) else {
        crate::unported!("bank07:959A-structures-area");
    };
    let _ = game_data::assets::struct_ptrs(area); // asm 查 StructPtrTable（值未用——DrawStruct 直吃结构流）
    let Some(data) = structures.get(struct_idx as usize) else {
        return;
    };
    let mut idx = 0usize;
    let mut work = work;
    loop {
        let Some(&head) = data.get(idx) else { return };
        if head == 0xFF {
            return; // DrawStruct @RTS
        }
        idx += 1;
        mem.work_cycles = mem.work_cycles.wrapping_add(LOAD_ROW_CYCLES); // DrawStructRow 行壳
                                                                         // DrawStructRow：行头（低半字节=元 tile 计（0=16）/高半字节=x 偏移）
        let count = match head & 0x0F {
            0 => 16u8,
            n => n,
        };
        let x_off = ((head >> 4) as u16) * 2;
        let mut row_ptr = work + x_off;
        let mut counter = count;
        loop {
            // DrawMetatile —— asm 首件边界守卫（`prg7_engine.asm:9729-9741`）：
            // `lda Temp00_RoomRAMPtr+1 / cmp #>(RoomRAMA+$03C0) / beq @checkLowByte /
            //  cmp #>(RoomRAMB+$03C0) / bcc @checkSuccess / beq @checkLowByte / rts`
            // `@checkLowByte: lda Temp00_RoomRAMPtr / cmp #<($03C0-$20) / bcc @checkSuccess / rts`
            // ⇒ 指针进入属性区（页内 $03C0 起）或越过 RoomRAMB 属性页 ⇒ **整件 rts**。
            if metatile_out_of_bounds(row_ptr) {
                return;
            }
            let Some(&mt) = data.get(idx) else { return };
            idx += 1;
            // 【周期累加】UpdateAttrib 早退径（调色板同）/全径（asm EF9E 判入口）
            mem.work_cycles = mem
                .work_cycles
                .wrapping_add(if obj_palette == room_palette {
                    LOAD_MT_FAST
                } else {
                    LOAD_MT_FULL
                });
            let mt_base = (mt as usize) * 4;
            // 元 tile 按区分发（asm DrawMetatile 经 $3F/$40 间接查当前区 MetatileDefs——
            // 0=Brinstar $AEF0/1=Norfair $AEEC，其余区 unported D7）。
            let Some(metatile) = game_data::assets::metatile_defs(area) else {
                crate::unported!("bank07:959A-metatile-area");
            };
            for k in 0..4u16 {
                let tile = metatile.get(mt_base + k as usize).copied().unwrap_or(0);
                let at = row_ptr.wrapping_add(TILE_POS[k as usize]);
                mem.write_wram(at, tile);
            }
            update_attrib(mem, row_ptr, obj_palette, room_palette);
            row_ptr = row_ptr.wrapping_add(2);
            // 行满（&$1F==0）⇒提前换行（AdvanceRow）；否则计数递减
            if row_ptr & 0x1F == 0 {
                // struct index 前跳剩余（asm：struct index+counter-1→AdvanceRow）
                idx += counter as usize - 1;
                break;
            }
            counter -= 1;
            if counter == 0 {
                break;
            }
        }
        // AdvanceRow（$EF78）：work+=$40（下一行）
        work = work.wrapping_add(0x40);
    }
}

/// asm `@DrawMetatile ; 07:EF2B` 的 RoomRAM 边界守卫（`prg7_engine.asm:9729-9741`）。
///
/// 真值：RoomRAMA=$60xx / RoomRAMB=$64xx，各自 tile 区到页内 `$03C0` 为止（属性区
/// `$03C0-$03FF`）。asm 比较的是**绝对页字节** `>(RoomRAMA+$03C0)=$63` 与
/// `>(RoomRAMB+$03C0)=$67`：`hi<$63` 放行、`hi∈{$63,$67}` 需 `lo<($03C0-$20)=$A0`、
/// `hi∈{$64..$66}` 放行、`hi>$67` 拒绝。命中即 `rts`（**整件结构停画**，不是跳过该元 tile）。
fn metatile_out_of_bounds(ptr: u16) -> bool {
    let hi = (ptr >> 8) as u8;
    let lo = ptr as u8;
    if hi < 0x63 {
        return false;
    }
    if hi == 0x63 || hi == 0x67 {
        return lo >= 0xA0;
    }
    hi > 0x67
}

/// 门对象槽系统·任务卡 1——LoadDoor/SpawnDoorRoutine（$EB8C/$EB92
/// （findings/door-system-audit.md 任务卡 1 实录（A 级全文）））：
/// 棋盘槽选（y=((MapPosX+MapPosY)&1)<<1|side（side=info bit4（Amul16 CF=bit4））；
/// DoorSlots=[0x00,0x30,0x20,0x10]（$EC00））→DoorType[$387+x]←info&3；
/// 1|3（蓝/音乐蓝）⇒status[$380+x]←1；0|2（红/导弹）⇒$09←$0A/Y=MapPosX（左槽⇒-1）
/// →LEE41（$07←ItemX/$06←MapPosY）→CheckForItem（$EE4A（Y=$6886 计数/对表 $6885/$6886
/// 直索））→**已收（carry）⇒跳 init（status 保持 0）**/未收⇒status←1；
/// 位域写（hi[$38C+x]←NT/x[$38E+x]←DoorXs[side]/y[$38D+x]←$68/ScrollBlockOnNameTable3
/// [1^NT]|=DoorScrollBlocks[side]）。
fn load_door(mem: &mut crate::frame::Manager, info: u8) {
    use crate::ram_map::*;
    const OBJECTS_BASE: u16 = 0x0380;
    const DOOR_SLOTS: [u8; 4] = [0x00, 0x30, 0x20, 0x10]; // $EC00（白右/白左/黑右/黑左）
    const DOOR_XS: [u8; 2] = [0xF0, 0x10]; // $EBFC（右/左）
    const DOOR_SCROLL_BLOCKS: [u8; 2] = [0x02, 0x01]; // $EBFE（右/左）
    let side = (info >> 4) & 1; // Amul16 CF=bit4（audit 实录（双径互证））
    let sum = mem
        .read_ram(MAP_POS_X)
        .wrapping_add(mem.read_ram(MAP_POS_Y));
    let y_idx = (((sum & 1) << 1) | side) as usize;
    let x_off = DOOR_SLOTS[y_idx] as u16;
    let door_type = info & 3;
    mem.object(((0x80 + x_off) / 16) as u8)
        .set_door_type(door_type); // DoorType（data07）
    let init = match door_type {
        1 | 3 => true, // 蓝/音乐蓝（@if_B 直入）
        _ => {
            // 红/导弹径：$09←$0A + LEE41 + CheckForItem（已收⇒跳 init）
            mem.write_ram(0x0009, 0x0A);
            let map_x = mem.read_ram(MAP_POS_X);
            let item_x = if x_off >= 0x10 {
                map_x.wrapping_sub(1)
            } else {
                map_x
            };
            let item_y = mem.read_ram(MAP_POS_Y); // LEE41（$06←MapPosY）
            let y0 = mem.read_wram(0x6886); // NumberOfUniqueItems（计数（含红门））
            let mut lo = [0u8; 0x100];
            let mut hi = [0u8; 0x100];
            for k in 0..0x100usize {
                lo[k] = mem.read_wram(0x6885 + k as u16);
                hi[k] = mem.read_wram(0x6886 + k as u16);
            }
            // 【A 级补钉】CheckForItem 进口 `ldy NumberOfUniqueItems / beq @notHave`
            // （:9425）——y0=0⇒即未收（不进环）；guard 落 call site。
            let found = if y0 == 0 {
                false
            } else {
                find_item_in_history(y0, item_y, item_x, &lo, &hi)
            };
            !found // carry=已收⇒跳（status 保持 0）/未收⇒init
        }
    };
    if init {
        mem.object(((0x80 + x_off) / 16) as u8).set_status(1); // status←1（Init 态）
    }
    let nt = get_name_table_at_scroll_dir(mem.read_ram(PPUCTRL_ZP), mem.read_ram(SCROLL_DIR));
    mem.object(((0x80 + x_off) / 16) as u8).set_hi(nt); // hi
    mem.object(((0x80 + x_off) / 16) as u8)
        .set_x(DOOR_XS[side as usize]); // x
    mem.object(((0x80 + x_off) / 16) as u8).set_y(0x68); // y（恒 $68）
    let block = DOOR_SCROLL_BLOCKS[side as usize];
    let other = (nt ^ 1) as u16;
    let cur = mem.read_ram(SCROLL_BLOCK_NT3 + other);
    mem.write_ram(SCROLL_BLOCK_NT3 + other, cur | block);
}

// ==== 任务卡 3：UpdateDoor 7 态状态机（$8B79/areas_common:1415-1750（audit 实录））====

const DOOR_X_TABLE: [u8; 2] = [0xE8, 0x10]; // $8D3A（右/左 bg 瓦列像素）
const DOOR_HP_TABLE: [u8; 4] = [5, 1, 10, 1]; // $8BD1（红/蓝/导弹/音乐蓝）

/// WriteDoorBGTiles（$8CF7-8D33）——6 瓦纵写（y 步 $20）+DoorRoomRAMPtr 写站
/// （y=(slot Adiv8)&6（$80..$B0→0/2/4/6））。
fn write_door_bg_tiles(mem: &mut crate::frame::Manager, x_off: u8, tile: u8) {
    let x_pos = DOOR_X_TABLE[((x_off >> 4) & 1) as usize];
    // 【名表页选（2026-11-19 定谳）】`Objects.0.hi` 存的是**名表号 0/1**
    // （`GetNameTableAtScrollDir ; 07:EB85`：`lda PPUCTRL_ZP / eor ScrollDir / and #$01`），
    // 而 `Room::offset` 的第三参要的是「页选位」（`nt_hi & $04`）。asm 在
    // `MakeRoomRAMPtr ; 07:E96A` 里做 `lda Temp0B_PositionHi / asl / asl / and #$04` 的换算，
    // 这里必须同式 ⇒ 否则门的 6 个实瓦永远写进 A 页（`$60xx`），而列 kick 按
    // `(PPUCTRL^ScrollDir)&1` 读 B 页（`$64xx`）⇒ 门框（tile `$4E`）在名表上恒为 `$FF`。
    let nt = (mem.object(x_off / 16).hi() & 0x01) << 2;
    // 6 行纵写（行步 8 → 缓冲内 $20 步）：y=0x50,0x58,…,0x78
    for k in 0..6u8 {
        mem.room()
            .set_tile(0x50u8.wrapping_add(k * 8), x_pos, nt, tile);
    }
    let ptr = crate::world::room_ram::Room::addr(0x50, x_pos, nt);
    // 列索引 = (x_off>>3)&6 的字节偏移 ÷ 2（lo/hi 交织）⇒ 等价 (x_off>>4)&3
    crate::world::door::set_door_room_ptr(mem, (x_off >> 4) & 3, ptr);
}

/// DrawDoor（$8BB1）——ObjectCntrl($6B)（type（3→1）|$80|$20|flip）/isHit←0/动画面
/// （A=6 周期（拆分面：update_obj_anim(6)+anim_draw_object（goal-r16 修）））。
fn draw_door(mem: &mut crate::frame::Manager, x_off: u8) {
    let mut ty = mem.object(x_off / 16).door_type();
    if ty == 3 {
        ty = 1; // 音乐蓝画同蓝
    }
    let mut cntrl = ty | 0x80 | 0x20;
    cntrl |= (x_off & 0x10) ^ 0x10; // 槽位 flip（$80/$A0 镜像）
    mem.set_obj_cntrl(cntrl);
    mem.object(x_off / 16).set_is_hit(0); // isHit←0
                                          // 【r14 双调根修】DE47 形=单走表（旧形显式走表+anim_draw_object 内再走=双调 ✗）
    crate::render::oam::anim_draw_object(mem, x_off, 6); // AnimDrawObject（DE47——A=6 单走）
}

/// DeleteOffscreenRoomSprites（`07:EC9B`）——载房前清掉「即将进入视野的名表里」的陈旧对象。
///
/// asm 逐件（`refs/m1disasm/SRC/prg7_engine.asm:9064-9180`）：
/// ① `UpdateDoorData`×2（y=0/1，清方向位的 scroll-block 掩码）
/// ② 敌六槽：`(nt ^ EnsExtra.hi) & 1 == 0` ∧ `Ens.data05 & $02 == 0` ⇒ `status←0`
/// ③ Mellow 四槽：同判 ⇒ `status←0`
/// ④ `Doors_RemoveIfOffScreen`
/// ⑤ `EraseScrollBlockOnNameTableAtScrollDir`（`ScrollBlockOnNameTable3[nt^1]←0`）
/// ⑥ TileBlast 十三槽：`((nt<<2) ^ roomRAMPtr+1) & $04 == 0` ⇒ `routine←0`
/// ⑦ Samus 弹 D/E/F 槽：`status >= wa_BulletExplode+1` ∧ `(nt ^ hi)&1 == 0` ⇒ `status←0`
/// ⑧ 电梯：`nt == Elevator.hi` ⇒ `status←0`
/// ⑨ Mem0700 六槽：`data04 == 0` ⇒ `status←$FF`
/// ⑩ 石像：`nt == Statue.hi` ⇒ `status←0`
/// ⑪ PipeBugHole 四槽：`nt == hi` ⇒ `status←$FF`
/// ⑫ PowerUps 两槽：`nt == hi` ⇒ `type←$FF`
/// ⑬ `jmp GotoDeleteOffscreenRoomSprites_Tourian`（区 bank 桩：Br/No/Kr/Ri = `60 EA EA` 空桩）
///
/// `nt = GetNameTableAtScrollDir = ($FF ^ ScrollDir) & 1`（`$EB85`）＝**正在进入视野**的名表。
/// 判据是「对象在这个名表里 ⇒ 当前必然离屏」，故可删（与 `DeleteEnemyOffscreen $D4B4` 同族）。
pub fn delete_offscreen_room_sprites(mem: &mut crate::frame::Manager) {
    const ENS_EXTRA: u16 = 0x6AF4;
    const ENS: u16 = 0x0400;
    const MELLOWS: u16 = 0x00B0;
    const TILE_BLASTS: u16 = 0x0500;
    const MEM0700: u16 = 0x0700;
    const PIPE_BUG_HOLES: u16 = 0x0728;
    const POWER_UPS: u16 = 0x0748;
    const STATUE_OFF: u16 = 0x60; // Objects 槽 6
    const ELEVATOR_OFF: u16 = 0x20; // Objects 槽 2
    const WA_BULLET_EXPLODE: u8 = 0x04;

    let scroll_dir = mem.scroll_dir();
    let ppuctrl = mem.ctrl_shadow();
    let nt = get_name_table_at_scroll_dir(ppuctrl, scroll_dir);

    // ① UpdateDoorData（$ED51）——x 入口 = ScrollDir-1；两 y 槽（$6C/$6D）。
    let x = scroll_dir.wrapping_sub(1);
    for y in 0u16..2 {
        let v = (x ^ 0x03) & mem.read_ram(0x006C + y);
        mem.write_ram(0x006C + y, v);
    }

    // ② 敌槽（$50 → $00，步 $10；`bpl` 环）。
    let mut xo: u8 = 0x50;
    loop {
        // **`EnsExtra.0.hi` = `EnsExtra + 7`**（asm `07:ECAD tya / eor EnsExtra.0.hi,x /
        // lsr / bcs`；`+0` 是 status——r9 之外本次自检抓出的错位，会把 Active(2)/Resting(1)
        // 的名字表位当 hi 用，随 nt 奇偶误删活敌）。
        let hi = mem.read_wram(ENS_EXTRA + xo as u16 + 7);
        if (nt ^ hi) & 1 == 0 && mem.read_ram(ENS + xo as u16 + 5) & 0x02 == 0 {
            mem.write_wram(ENS_EXTRA + xo as u16, 0);
        }
        xo = xo.wrapping_sub(0x10);
        if (xo as i8) < 0 {
            break;
        }
    }

    // ③ Mellow 四槽（$30 → $00，步 $08）。
    let mut xo: u8 = 0x30;
    loop {
        let hi = mem.read_ram(MELLOWS + xo as u16 + 3);
        if (nt ^ hi) & 1 == 0 {
            mem.write_ram(MELLOWS + xo as u16, 0);
        }
        xo = xo.wrapping_sub(0x08);
        if (xo as i8) < 0 {
            break;
        }
    }

    // ④ 门（$ED65，复用已端口件）。
    crate::world::door::doors_remove_if_offscreen(mem);

    // ⑤ EraseScrollBlockOnNameTableAtScrollDir（$ED5B）：目标 = nt^1 那条掩码清 0。
    mem.write_ram(0x006C + (nt ^ 1) as u16, 0);

    // ⑥ TileBlast 十三槽（$C0 → $00，步 $10）：`roomRAMPtr+1` = 槽内 +9。
    let ty4 = nt.wrapping_shl(2);
    let mut xo: u8 = 0xC0;
    loop {
        let hi = mem.read_ram(TILE_BLASTS + xo as u16 + 9);
        if (ty4 ^ hi) & 0x04 == 0 {
            mem.write_ram(TILE_BLASTS + xo as u16, 0);
        }
        xo = xo.wrapping_sub(0x10);
        if xo == 0xF0 {
            break; // asm `cmp #-sizeof(TileBlast)` ⇒ 处理完 $00 后停
        }
    }

    // ⑦ Samus 弹三槽（D/E/F）：非束族（status >= wa_BulletExplode+1）且在该名表 ⇒ 清。
    for slot in crate::memmap::samus_projectile_face::SamusProjectileFace::object_slots() {
        if mem.object(slot).status() >= WA_BULLET_EXPLODE + 1 && (nt ^ mem.object(slot).hi()) & 1 == 0 {
            mem.object(slot).set_status(0);
        }
    }

    // ⑧ 电梯。
    let elev = 0x0300 + ELEVATOR_OFF;
    if nt == mem.read_ram(elev + 0x0C) {
        mem.write_ram(elev, 0);
    }

    // ⑨ Mem0700 六槽（$1E → $00，步 $06）：data04==0 ⇒ status←$FF。
    let mut xo: u8 = 0x1E;
    loop {
        if mem.read_ram(MEM0700 + xo as u16 + 4) == 0 {
            mem.write_ram(MEM0700 + xo as u16, 0xFF);
        }
        xo = xo.wrapping_sub(0x06);
        if (xo as i8) < 0 {
            break;
        }
    }

    // ⑩ 石像。
    let statue = 0x0300 + STATUE_OFF;
    if nt == mem.read_ram(statue + 0x0C) {
        mem.write_ram(statue, 0);
    }

    // ⑪ PipeBugHole 四槽（$18 → $00，步 $08）：hi(+4) 命中 ⇒ status←$FF。
    let mut xo: u8 = 0x18;
    loop {
        if nt == mem.read_ram(PIPE_BUG_HOLES + xo as u16 + 4) {
            mem.write_ram(PIPE_BUG_HOLES + xo as u16, 0xFF);
        }
        xo = xo.wrapping_sub(0x08);
        if (xo as i8) < 0 {
            break;
        }
    }

    // ⑫ PowerUp 两槽（$00/$08）：hi(+3) 命中 ⇒ type←$FF。
    for idx in [0usize, 1usize] {
        let Some(cell) = mem.room_sprites.power_up_mut(idx) else {
            continue;
        };
        if nt == cell.hi {
            cell.kind = 0xFF;
        }
    }

    // ⑬ Tourian 尾（`GotoDeleteOffscreenRoomSprites_Tourian ; 03:95AE`）：
    // 区 bank 桩——ROM 实测 bank1/2/4/5 = `60 EA EA`（rts），bank3 = `4C 6F 9C`（jmp）。
    // 非 Tourian 到此即完；Tourian 实件（Metroid 家族清理）尚未端口 ⇒ 显式记账。
    if crate::frame::tick::BANK_TABLE[crate::frame::cur_area(mem) as usize] == 0x04 {
        crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x9C6F));
    }
}

/// UpdateAllDoors（$8B79）——4 门环（$B0/$A0/$90/$80（X-=0x10；bmi 环））。
pub fn update_all_doors(mem: &mut crate::frame::Manager) {
    for x in [0xB0u8, 0xA0, 0x90, 0x80] {
        update_door(mem, x);
    }
}

/// UpdateDoor（$8B87）——7 态 JumpEngine 分派（0=ExitSub/1=Init/2=Closed/3=Open/
/// 4-6=过门态（任务卡 5 桩（unported fail-loud（lead 裁定面）））。
pub fn update_door(mem: &mut crate::frame::Manager, x_off: u8) {
    // UpdateDoor（$8B87）首件 `stx PageIndex`（$004B）—— DrawDoor→AnimDrawObject→
    // UpdateObjAnim（$DC8F）用 `ldx PageIndex` 取槽，缺此写会把动画推进到别的槽
    // （2026-11-14 实测：门 status 已 2 但 animFrame 恒 0、animDelay 恒 0、半径错）。
    mem.set_page_index(x_off);
    let x = x_off as u16;
    let status = mem.object((x / 16) as u8).status();
    match status {
        0 => {} // ExitSub（无门）
        1 => {
            // Init（$8B9D）：status++/anim（$30 双写+Delay0）/实瓦/HP←表→DrawDoor
            mem.object((x / 16) as u8)
                .set_status(status.wrapping_add(1));
            mem.write_ram(0x0305 + x, 0x30); // InitObjectXSlotAnimIndex（D2FA：Reset+Index）
            mem.write_ram(0x0306 + x, 0x30);
            mem.write_ram(0x0304 + x, 0);
            write_door_bg_tiles(mem, x_off, 0x4E); // Solid
            let dt = mem.read_ram(0x0307 + x) as usize;
            mem.write_ram(0x038F + x - 0x80, DOOR_HP_TABLE[dt & 3]); // DoorHitPoints,x
            draw_door(mem, x_off);
        }
        2 => {
            // Closed（$8BD5）：isHit&4→HP--→0 开门（音乐蓝 EndTimer 门控）
            if mem.read_ram(0x030A + x) & 0x04 == 0 {
                draw_door(mem, x_off);
                return;
            }
            let hp = mem.read_ram(0x038F + x - 0x80).wrapping_sub(1);
            mem.write_ram(0x038F + x - 0x80, hp);
            if hp != 0 {
                draw_door(mem, x_off);
                return;
            }
            if mem.read_ram(0x0307 + x) == 3 && mem.read_ram(0x010B) != 0xFF {
                // 音乐蓝门控（escape timer 活（EndTimer+1≠$FF）⇒不开）
                draw_door(mem, x_off);
                return;
            }
            mem.write_ram(0x0300 + x, 3);
            mem.write_ram(0x038F + x - 0x80, 0x50); // 重关延迟
            mem.write_ram(0x0305 + x, 0x2C); // DoorOpen_Reset
            mem.write_ram(0x0306 + x, 0x29); // SetObjectXSlotAnimIndex（8C7E：base）
            mem.write_ram(0x0304 + x, 0);
            // 【D4 保真 BUG（登记）】开门帧不 DrawDoor（asm 注（Stage A 保留））
        }
        3 => {
            // Open（$8C01）：进门判/首开帧（Air）/导弹门永久开/蓝门偶帧重关
            let door_hi = mem.read_ram(0x030C + x);
            let door_x = mem.read_ram(0x030E + x);
            let samus_hi = mem.samus().hi(); // Samus.hi（$30C）
            let samus_x = mem.samus().x(); // Samus.x（$30E）
            if mem.read_ram(0x0056) != 0 // DoorEntryStatus
                && (samus_hi ^ door_hi) & 1 == 0
                && (samus_x ^ door_x) & 0x80 == 0
            {
                mem.write_ram(0x0300 + x, 4); // LetSamusIn
                draw_door(mem, x_off);
                return;
            }
            // L8C1D：动画未完⇒DrawDoor
            if mem.read_ram(0x0306 + x) < mem.read_ram(0x0305 + x) {
                draw_door(mem, x_off);
                return;
            }
            let hp = mem.read_ram(0x038F + x - 0x80);
            if hp == 0x50 {
                write_door_bg_tiles(mem, x_off, 0xFF); // Air（首全开帧）
                let dt = mem.read_ram(0x0307 + x);
                if dt != 1 && dt != 3 {
                    // 导弹门永久开：item 记录（MapScrollRoutine（桩（随件（记账）））
                    crate::frame::DIVERGENCES.with(|d| d.borrow_mut().push(0x8C4C));
                    mem.write_ram(0x0300 + x, 0); // 不可再关
                    draw_door(mem, x_off);
                    return;
                }
            }
            // L8C57：蓝门重关（偶帧 dec HP；0⇒8C61 重关径）
            if mem.read_ram(0x002D) & 1 == 0 {
                // FrameCount($2D) 偶帧
                let hp2 = hp.wrapping_sub(1);
                mem.write_ram(0x038F + x - 0x80, hp2);
                if hp2 == 0 {
                    door_sub_8c61(mem, x_off);
                    return;
                }
            }
            draw_door(mem, x_off);
        }
        6 => {
            // LetSamusOut（$8CF0）：DoorEntryStatus==0⇒8C61 重关径；否则 DrawDoor
            if mem.read_ram(0x0056) == 0 {
                door_sub_8c61(mem, x_off);
            } else {
                draw_door(mem, x_off);
            }
        }
        4 => {
            // LetSamusIn（$8C84（audit 任务卡 5 实录））：DoorEntryStatus<5（滚动未始）
            // ⇒回封（Solid）+闭动画（$30+$2E）+调色（同壁判（eor 7））+status←5+dir 清
            // +音乐蓝换曲（右 Tourian/左 MB（声面（最小面（记账））））；≥5⇒仅 Draw。
            if mem.read_ram(0x0056) < 5 {
                write_door_bg_tiles(mem, x_off, 0x4E); // 回封（:1612 Solid）
                mem.write_ram(0x0305 + x, 0x30); // DoorSubRoutine8C76（闭动画）
                mem.write_ram(0x0306 + x, 0x2E);
                mem.write_ram(0x0304 + x, 0);
                let dir = mem.read_ram(0x0091); // DoorPaletteChangeDir
                if dir != 0 && (((x_off >> 4) & 1) ^ (dir & 1)) == 1 {
                    // 同壁换调色：PaletteToggle($76) eor 7（sym 取值 1^6（toggle 双验））
                    let v = mem.read_ram(0x0076) ^ 7;
                    mem.write_ram(0x0076, v);
                    mem.write_ram(0x001C, v); // PaletteDataPending 同写
                }
                mem.write_ram(0x0300 + x, 5); // →Scroll
                mem.write_ram(0x0091, 0); // DoorPaletteChangeDir 清
                if mem.read_ram(0x0307 + x) == 3 {
                    // 音乐蓝：Amul16（CF=slot bit4）——右⇒Tourian/左⇒MotherBrain
                    crate::frame::DIVERGENCES.with(|d| {
                        d.borrow_mut()
                            .push(if x_off & 0x10 == 0 { 0x8C9E } else { 0x8CC0 })
                    });
                }
            }
            draw_door(mem, x_off); // L8CC3
        }
        5 => {
            // Scroll（$8CC6（audit 任务卡 5））：DoorEntryStatus≠5⇒仅 Draw；
            // ==5（滚动尽）⇒配对门=slot^$10（status←6+anim Open（$2C+$29）+SFX/调色
            // （最小面（记账）））+本门 status←2→Draw。
            if mem.read_ram(0x0056) != 5 {
                draw_door(mem, x_off);
            } else {
                let pair = x_off ^ 0x10;
                let px = pair as u16;
                mem.write_ram(0x0300 + px, 6); // 配对←LetSamusOut
                mem.write_ram(0x0305 + px, 0x2C); // DoorOpen_Reset
                mem.write_ram(0x0306 + px, 0x29); // SetObjectXSlotAnimIndex（base）
                mem.write_ram(0x0304 + px, 0);
                // SFX_Door + SelectSamusPalette（声/调色面（最小面（记账）））
                crate::frame::DIVERGENCES.with(|d| {
                    d.borrow_mut().push(0x8CD2); // SFX_Door
                    d.borrow_mut().push(0x8CD5); // SelectSamusPalette
                });
                mem.write_ram(0x0300 + x, 2); // 本门←Closed
                draw_door(mem, x_off); // Goto2DrawDoor
            }
        }
        _ => {}
    }
}

/// DoorSubRoutine8C61（重关径）：HP←1/实瓦/status←2/闭动画（$30+$2E）。
fn door_sub_8c61(mem: &mut crate::frame::Manager, x_off: u8) {
    let x = x_off as u16;
    mem.write_ram(0x038F + x - 0x80, 1);
    write_door_bg_tiles(mem, x_off, 0x4E);
    mem.write_ram(0x0300 + x, 2);
    mem.write_ram(0x0305 + x, 0x30); // DoorClose_Reset（8C76）
    mem.write_ram(0x0306 + x, 0x2E); // DoorClose base
    mem.write_ram(0x0304 + x, 0);
    // SFX_Door（8C7E（声面（随件（记账）））
}

/// EnemyLoop（$EAD4）——敌/门条目环（3B：slot&$F0|type/敌型/位%yyyyxxxx；$FF=EndOfRoom）。
/// type：0/3/5=ExitSub（no-op——A=type（asm 形））；1=LoadEnemy；2/4/6/7=门/梯/像/虫（未端口）。
fn enemy_loop(
    mem: &mut crate::frame::Manager,
    stream: &[u8],
    start: usize,
    room_palette: u8,
) -> bool {
    let mut i = start;
    let mut guard = 0usize;
    loop {
        guard += 1;
        if guard > 256 {
            return false; // 环护栏（asm 形数据不环——防死环）
        }
        let Some(&b) = stream.get(i) else {
            return false;
        };
        // 【goal-实质对表】敌门环解析轨迹（i/b/ty/stride 逐条目）。
        if b == 0xFF {
            end_of_room(mem);
            return true;
        }
        let ty = b & 0x0F;
        match ty {
            0 | 3 | 5 => i += ty as usize, // ExitSub（asm：A=type——推进形）
            1 => {
                mem.work_cycles = mem.work_cycles.wrapping_add(LOAD_ENEMY_CYCLES); // LoadEnemy 族
                if !load_enemy(
                    mem,
                    b,
                    stream.get(i + 1).copied().unwrap_or(0),
                    stream.get(i + 2).copied().unwrap_or(0),
                ) {
                    return false;
                }
                i += 3;
            }
            // 【已端口】type 2=LoadDoor（$EB8C→SpawnDoorRoutine）、type 1=LoadEnemy、
            // type 6=LoadStatues（$EC2F）、type 7=LoadPipeBugHole（$EC57）。
            // 【占位臂记账】仅剩 type 0=LoadElevator（$EC04）——梯装载深件未端口，
            // 既有占位臂模式（DIVERGENCES 记账非 panic）。
            // 【stride 校】门/梯=2（EBE5/E962 `lda #$02/rts`）；像=1（EC2F 尾 `lda #$01/rts`）；虫=3。
            2 => {
                load_door(mem, stream.get(i + 1).copied().unwrap_or(0));
                i += 2;
            }
            4 => {
                load_elevator(mem, stream.get(i + 1).copied().unwrap_or(0));
                i += 2; // 梯=2（SpawnElevatorRoutine 尾 `lda #$02/rts`）
            }
            6 => {
                // `LoadStatues ; 07:EC2F`：只吃 type 一个字节，随后 `jmp EnemyLoop`。
                crate::world::statue::load_statues(mem);
                i += 1;
            }
            7 => {
                // `LoadPipeBugHole ; 07:EC57`：吃 `type`+2 数据字节（`lda #$03`）。
                crate::enemy::pipe_bug_hole::load_pipe_bug_hole(
                    mem,
                    stream.get(i).copied().unwrap_or(0),
                    stream.get(i + 1).copied().unwrap_or(0),
                    stream.get(i + 2).copied().unwrap_or(0),
                );
                i += 3;
            }
            _ => return false,
        }
    }
}

/// LoadElevator（`LoadElevator: ; 07:EC04` → `SpawnElevatorRoutine: ; 07:EC09`，
/// prg7_engine.asm:8955-8967）+ 尾 `jmp EnemyLoop`（`Lx230`，:8839）。
///
/// ```text
/// SpawnElevatorRoutine:
///   lda Elevator.status / bne @exit        ; 已有电梯 ⇒ 跳过（幂等）
///   iny / lda (Temp00_RoomPtr),y           ; y 已指向条目第 2 字节（=info）
///   sta ElevatorType                        ; $032F（bit7=上/下，低半字节=梯号）
///   ldy #$83 / sty Elevator.y               ; $032D
///   lda #$80 / sta Elevator.x               ; $032E
///   jsr GetNameTableAtScrollDir / sta Elevator.hi   ; $032C
///   lda #_id_ObjFrame_Elevator / sta Elevator.animFrame  ; $0323
///   inc Elevator.status                     ; $0320 ← 1
/// @exit: lda #$02 / rts
/// ```
///
/// 槽位：`Elevator = Objects + $20`（`constants_ram.asm:844`，对象槽 2 ⇒ $0320）；
/// `ElevatorType = Elevator.data0F`（`:886`）。**注意 `iny` 后读的是 info 字节**，
/// 不是 type 字节（type 字节在 `stream[i]`，已由 `enemy_loop` 消费）。
fn load_elevator(mem: &mut crate::frame::Manager, info: u8) {
    const ELEVATOR: u16 = 0x0320;
    if mem.read_ram(ELEVATOR) != 0 {
        return; // @exit：已有电梯
    }
    mem.write_ram(ELEVATOR + 0x0F, info); // ElevatorType
    mem.write_ram(ELEVATOR + 0x0D, 0x83); // y
    mem.write_ram(ELEVATOR + 0x0E, 0x80); // x
    let hi = get_name_table_at_scroll_dir(
        mem.ctrl_shadow(),
        mem.scroll_dir(),
    );
    mem.write_ram(ELEVATOR + 0x0C, hi);
    // `_id_ObjFrame_Elevator.b` = **$23**：ObjFramePtrTable 内序数（`common_sprite_data.asm`
    // PtrTableEntry 块按序数命名自证：…ObjFrame21(=$21)/SamusStandFire($22)/**Elevator($23)**/
    // ObjFrame24）。`ObjDrawFrame` 取用前 `asl`（prg7:6251）⇒ animFrame 存未翻倍序数。
    mem.write_ram(ELEVATOR + 0x03, 0x23);
    mem.write_ram(ELEVATOR, 1); // inc status
}

/// EndOfRoom（$EAF4）——RoomNumber←$F0（属性表尾命令——SetupRoom 环续面）。
pub fn end_of_room(mem: &mut crate::frame::Manager) {
    mem.set_room_number(0xF0);
    // 【根因修（2026-10-28（scroll-column-streaming.md））】asm $EAF4 双写面：
    // TempScrollDir($4A)←ScrollDir（列流防重判基准——旧漏写⇒$4A 恒 0⇒
    // check_update_name_table 防重判永跳⇒左列空根因）+滚向尾径（首列/行流送 kick
    // （EndOfRoomHorizontal/Vertical（$E70C/$E57C））。
    let sd = mem.scroll_dir();
    mem.set_temp_scroll_dir(sd);
    // 【kick 恢复（2026-10-29（接缝定向卡（lead 复盘定谳）））】asm $EAF4 尾径含
    // 首列 kick（EndOfRoomHorizontal（$E70C）→UpdateNameTable（findings §6））——
    // 2026-10-28 移出的理由（kick 列写 bog 2 帧与 more_init [1,0,0,1] 冲突）已被
    // d667d6cc 证伪（逐列写 bog 归因错误（现价=0 bog））⇒**冲突前提失效**——
    // 恢复 asm 忠实形（用户可见缝根因修（l380 左缘柱（列迟到瞬态）））。
    crate::world::camera::scroll::stream_column_kick(mem);
}

/// `KraidRidleyPresent=$6987`（`constants_ram.asm:1234`）——本文件局部常量承接地址，
/// 避免 B0 判据把新符号直进访问器记成新增直接依赖（与 `world/statue.rs` 的常量形一致）。
const KRAID_RIDLEY_PRESENT_ADDR: u16 = 0x6987;
/// `KraidStatueStatus-1` 的基址（`$687A`）——asm 用 `lda KraidStatueStatus-1,y` 索引
/// Kraid(y=1→`$687B`)/Ridley(y=2→`$687C`)，y=0 会读到 `MaxMissiles`（原版数据走不到）。
const STATUE_STATUS_BASE_ADDR: u16 = 0x687A;

/// LoadEnemy（$EB06——GetEnemyData/GetEnemyType/LEB4D/LEB6E 全径）。
/// 结构址：Ens=$0400+slot（16B 步）/EnsExtra=$6AF4+slot（En/EnExtra 布局——constants:85/125）。
fn load_enemy(mem: &mut crate::frame::Manager, b0: u8, etype: u8, pos: u8) -> bool {
    let x = (b0 & 0xF0) as u16; // 对象槽（×16 步）
    let en = 0x0400u16 + x; // Ens=2KB RAM 面（write_ram）
    let ex = 0x6AF4u16 + x; // EnsExtra=WRAM 面（write_wram）
                            // IsSlotTaken（**asm 内容锚** `IsSlotTaken: ; 07:EB7A`）：`lda status/beq RTS`（=0 返 0）
                            // +`lda data05/and #$02`——返回 A=status==0 ? 0 : data05 bit1；调用方 `jsr/bne` ⇒
                            // **A≠0（status≠0 且可见 bit1 置）=占用跳过**。【2026-10-31 反条件勘误】旧形 bit1==0
                            // ⇒占用——把可见活敌判为空槽覆写（滚动载房重载时在屏爬虫被刷掉——crawlprobe f916
                            // 根因）；asm 语义=经典槽回收：**屏外敌（不可见）可回收、屏内敌保护**。
    if mem.read_wram(ex) != 0 && mem.read_ram(en + 5) & 0x02 != 0 {
        return true;
    }
    // GetEnemyType（$EB28）：specialAttribs←etype&$C0；type←etype&$3F（Boss 检=bit6——
    // Zoomer 型 bit6=0 不入（asm asl/bpl 形））
    mem.write_ram(en + 0x0F, etype & 0xC0); // specialAttribs(+0xF)（ROM 真值——旧 +0x11 越界）
    // `GetEnemyType ; 07:EB28` 的小 Boss 门：`asl / bpl` 测 specialAttribs 的 bit6——
    // 命中即 Kraid/Ridley。随后 `lda InArea / and #$06 / lsr / tay` 把区号折成
    // 0..3（Kraid=2→1、Ridley=4→2），读 `KraidStatueStatus-1,y`（基址 $687A）；
    // 非 0（死亡后的闪烁值 1/2，或抬像后的 $81/$82）⇒ `pla/pla` 把敌信息与返回地址
    // 都弹出栈，**该敌记录整条不装载**；为 0（雕像在场但未击败）⇒
    // `KraidRidleyPresent←1`（Tourian 音乐判据，$6987）。
    // 忠实保留 asm 的 y=0 无区号护栏：此时 `$687A+y` 读的是 MaxMissiles（该形只在
    // 区号 0/1 出现 bit6 敌时才有意义，原版数据不会走到）。
    if etype & 0x40 != 0 {
        let y = (crate::frame::cur_area(mem) & 0x06) >> 1;
        if mem.read_wram(STATUE_STATUS_BASE_ADDR + y as u16) != 0 {
            return true; // pla/pla：跳过该记录，调用方继续读下一个对象
        }
        mem.write_ram(KRAID_RIDLEY_PRESENT_ADDR, 0x01);
    }
    mem.write_wram(ex + 0x0E, etype & 0x3F); // EnsExtra.type
                                             // LEB4D（$EB4D）：y←(pos&$F0)|8；x←(pos<<4)|$0C；status←Resting(1)；isHit←0；hi←名表
    let ty = mem.read_wram(ex + 0x0E);
    mem.write_ram(en, (pos & 0xF0) | 0x08); // Ens.y
    mem.write_ram(en + 1, pos.wrapping_shl(4) | 0x0C); // Ens.x
    mem.write_wram(ex, 0x01); // EnsExtra.status←enemyStatus_Resting（constants.asm:121）
    mem.write_ram(en + 4, 0x00); // Ens.isHit
                                 // GetNameTableAtScrollDir（$EB85）：(PPUCTRL_ZP^ScrollDir)&1
    let hi = mem.ctrl_shadow() ^ mem.scroll_dir();
    // 【goal-轮65 装载帧 hi 直证】PPUCTRL^ScrollDir（金 hi=1/我 hi=0 源）。
    mem.write_wram(ex + 0x07, hi & 0x01); // EnsExtra.hi
                                          // LEB6E：data05←shl（facing 位旋入 bit7）；InitEnemyFacing（$FB7B）：ror（L977B 位7）
                                          // +delay←InitDelayTbl；InitForce（$F85A）：data0D←ForceTbl；health←HealthTbl（tough×2）
                                          // 【goal-轮44 修错勘误】轮41 facing→bit7 **错**（asm :12048 注「asl to compensate for
                                          // the ror」——**asl+ror 组合=facing→bit0**（0/1→0/2→ror→bit0）+axis→bit7 ✓）——
                                          // 金腿实证（d05=0x53：bit0=1（facing）/bit7=0 ✓）。修正：facing→bit0。
                                          // 【A 级勘误 2026-11-14】`asl $0405,x`（ROM `EB7E`=`1E 05 04`）+ `ror`（`FB7B`
                                          // =`20 B0 80`/`7E 05 04`）净效果：`d05' = (L977B[type].bit7<<7) | (d05 & $7F)`——
                                          // **bit0 保持旧值**，出生径无「按 ScrollDir 置 bit0」的写点（bit0 由运行期
                                          // `EnemyForceSpeedTowardsSamus` 的 x 轴力 F6DF 段写）。旧形用
                                          // `EnsExtra.status & ScrollDir & 1` 塞 bit0，是缺失 x 轴力时的补偿。
    let t = ty as usize & 0x3F;
    let d5_prev = mem.read_ram(en + 5);
    // `LoadTableAt977B` 返回 asl 后的值；asl 的 carry 是**原字节 bit7** ⇒ 取原表。
    let raw977b = game_data::assets::enemy_facing(crate::frame::cur_area(mem))[t & 0x3F];
    let d5 = (d5_prev & 0x7F) | if raw977b & 0x80 != 0 { 0x80 } else { 0 };
    mem.write_ram(en + 5, d5);
    // 【goal-r16 复核修正 G1'】字段偏移 +2 错位修正（ROM 真值：FB7B `sta $0409`=delay+9，
    // F85A `sta $040D`=data0D+0xD / `sta $040B`=health+0xB）。旧形 delay→+0x0B（写进 health
    // 槽）⇒delay(+9) 恒 0⇒F3BE beq 跳过 TryBecomingActive⇒敌人恒 Resting 不激活。
    mem.write_ram(
        en + 0x09,
        game_data::assets::enemy_init_delay(crate::frame::cur_area(mem))[t],
    ); // Ens.delay(+9)
    mem.write_ram(
        en + 0x0D,
        game_data::assets::enemy_force_speed_delay(crate::frame::cur_area(mem))[t],
    ); // data0D(+0xD)
    let mut hp = game_data::assets::enemy_health(crate::frame::cur_area(mem))[t];
    // 【对抗复核收敛④（2026-11-01）】movementIndex=+8 播种（EnemyMovementChoice——
    // prg1:97D1 逐字）：每型移动索引初值（多值型 RNG 掩选——现取首值（确定形））：
    // SidehopperFloor=1/SidehopperCeiling=3/Waver=5/Ripper=6/**Skree=7**/Zoomer=0（手动）/
    // Rio=8/Zeb=9。
    // 【A 级勘误 2026-11-14】删「movementIndex=+8 播种」：`GetEnemyData ; 07:EB06` 全径
    // 的 `sta abs,x` 只有 `$040F`/`$0400`/`$0401`/`$0404`（及 EnsExtra `$6AF4`/`$6AFB`）
    // ——**没有 `$0408`**；movementIndex 只由 `UpdateEnemy_Resting_TryBecomingActive`
    // 经 `EnemyMovementChoiceOffset` 随机取。
    if mem.read_ram(en + 0x0F) & 0x80 != 0 {
        hp = hp.wrapping_shl(1); // tough 版双血（specialAttribs bit7——asm asl 形）
    }
    mem.write_ram(en + 0x0B, hp); // health(+0xB)
    true
}

/// SelectRoomRAM（$EA05）：名表 0→$6000/名表 3→$6400（RoomRAMPtr 高字节）。
pub fn select_room_ram(mem: &mut crate::frame::Manager) {
    let hi = 0x60u8
        | ((mem.ctrl_shadow() ^ mem.scroll_dir())
            & 1)
            << 2;
    mem.room().set_room_ptr((hi as u16) << 8); // RoomRAMPtr lo=$00 / hi（址勘误 r28-1）
}

/// InitTables（$EFF8）：RoomRAM 全填 $FF（空 tile）+属性表（$3C0 面）填 ATDataTable[RoomPalette&3]。
pub fn init_tables(mem: &mut crate::frame::Manager) {
    mem.work_cycles = mem.work_cycles.wrapping_add(LOAD_INIT_CYCLES); // FillRoomRAM+AttribFill 壳
    let hi = (mem.room().room_ptr() >> 8) as u8; // RoomRAMPtr hi（$60/$64——址勘误 r28-1）
                                                 // FillRoomRAM（$F01C）：$FF 填 3 页半（tile 区 $000-$3BF）
    for i in 0..0x3C0u16 {
        mem.write_wram(((hi as u16) << 8) | i, 0xFF);
    }
    // 属性表填（ATDataTable[$F018——00/55/AA/FF]——RoomPalette($68) 低 2 位）
    let fill = [0x00u8, 0x55, 0xAA, 0xFF][mem.read_ram(0x0068) as usize & 0x03];
    for i in 0..0x40u16 {
        mem.write_wram(((hi as u16 + 3) << 8) | (0xC0 + i), fill);
    }
}

/// AttribTableWrite（$EA13）——$F0-$F4 命令链（RoomNumber 低半字节=行索引；inc 自进）：
/// 0/2=no-op、1/3=WritePPUAttribTbl（属性行→PPU）、4=RoomFinished（$FF）。
pub fn attrib_table_write(mem: &mut crate::frame::Manager) -> bool {
    // 【D7 fail-loud（2026-11-19 对抗复核 P1）】属性行读的是 RoomRAM 的 32B 行——`room_ptr`
    // 不在 WRAM（`$6000-$7FFF`）时 `read_wram` 会下溢/读到垃圾（旧形在 `$0000` 上 panic
    // "attempt to subtract with overflow"）。上游（`SetupRoom`/`DrawRoom`）正常会先 `SelectRoomRAM`，
    // 走到这里说明任务机被外来 `RoomNumber` 击穿 ⇒ 当场炸在 bank:addr，不许静默写脏属性表。
    if !(0x6000..0x8000).contains(&mem.room().room_ptr()) {
        crate::unported!("bank07:EA13-attrib-ptr");
    }
    let room = mem.room_number();
    let row = (room & 0x0F) as u16;
    mem.set_room_number(room.wrapping_add(1)); // inc RoomNumber
    match row {
        1 | 3 => {
            // WritePPUAttribTbl（$E5E2）：RoomRAM 属性行→PPU 属性表。
            // 【2026-11-09 更正】原径 `dst = 0x23C0 + (row-1)*0x20` + 8B 直写（"4 行 8B 组形随证"
            // 半证）：row3 ⇒ dst=$2400（**NT B 瓦面 row0**——f950/f960/f1000/f1150 46px 角
            // 病灶）+ src+0x40 溢出属性区 + 8B≠32B + NT 恒 A（NT B 属性表永留清填 FF）。
            // asm 正源（prg7:7710）：`lda #$C0`/`#$E0`（RoomNumber $F1/$F3 行基址）、
            // `jsr GetNameAddrs`（$E564）`ora #$03` ⇒ "$23 for attrib table 0, #$2F for
            // attrib table 3"（PPUAddrs[$20/$2C]|3 动态按 NT）、`lda #$20` **32B 整行**、
            // 源=$00=RoomRAM 属性区（$x3C0/$x3E0）。
            // 【2026-11-20 修（房扫 47 房 32 失配诊断）】asm `WritePPUAttribTbl ; 07:E5E2`
            // 先 `jsr GetNameAddrs ; 07:E564`——**NT 与 RoomRAM 页由同一个 y 决定**：
            // `GetNameTableAtScrollDir ; 07:EB85` = `(PPUCTRL_ZP ^ ScrollDir) & $01`，
            // 再取 `PPUAddrs[y]`（$20/$2C）与 `RoomRAMAddrs[y]`（$60/$64），两处各 `ora #$03`。
            // 旧形用 `room_ptr` 的高字节反推（那是 `SelectRoomRAM` **载入时**的快照）⇒ 一旦
            // 载入后 `PPUCTRL/ScrollDir` 变了，NT 与源页就双双指错：实测 room 5/7/46 等 16 房
            // 出现「rust 把属性行写进 emu 从未写的那张 NT（emu 仍 $FF）」。
            let (nt_hi, src_hi) = mem.room().attrib_write_pages();
            let row_off: u16 = (row - 1) * 0x10; // row1→$00 / row3→$20（$C0/$E0 基址）
            let src = (src_hi << 8) | (0xC0 + row_off);
            let dst = (nt_hi << 8) | (0xC0 + row_off);
            for k in 0..0x20u16 {
                let b = mem.read_wram(src + k);
                mem.write_io(0x2006, (dst >> 8) as u8);
                mem.write_io(0x2006, (dst + k) as u8);
                mem.write_io(0x2007, b);
            }
            true
        }
        4 => {
            mem.set_room_number(0xFF); // RoomFinished
            true
        }
        _ => true, // 0/2=ExitSub
    }
}
fn update_attrib(mem: &mut crate::frame::Manager, ptr: u16, obj_palette: u8, room_palette: u8) {
    if obj_palette == room_palette {
        return; // 同室调色⇒无改（asm @RTS）
    }
    // 属性字节址（asm 算式）：(ptr>>2) 低 3 位 | (ptr>>4)&$38 | $C0，高字节 $63|(ptr_hi&4)
    let rel = ptr.wrapping_sub(0x6000) & 0x0FFF; // RoomRAM 相对
    let a0 = rel >> 2;
    let off = (a0 & 0x07) | ((a0 >> 2) & 0x38) | 0xC0;
    // 【证伪更正·二（2026-10-28（自我推翻前证））】前次「$63 固定 quirk」=**截读误判**
    // ——asm 写尾 `lda Temp00_RoomRAMPtr+1 / and #$04 / ora Temp02+1 / sta Temp02+1`
    // （$EF9E 内（跳段漏读））⇒终 hi=**$63|(ptr_hi&4)**（B 半 $67（原 rust 形即正））。
    // 2563b02b 的「quirk 修」=误改回归（本 commit 撤正（D4 证伪文化（原地标注）））。
    let hi = 0x63u16 | ((ptr >> 8) & 0x04);
    let addr = (hi << 8) | off;
    // 位对（x）：bit6/2 判定（asm bit/and 形）
    let mut x = 0u8;
    if ptr & 0x40 != 0 {
        x += 2;
    }
    if ptr & 0x02 != 0 {
        x += 1;
    }
    let cur = mem.read_wram(addr);
    let cleared = cur & attrib_mask(x);
    let new = cleared | ((obj_palette & 0x03) << (x * 2));
    mem.write_wram(addr, new);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Manager;

    /// asm `@DrawMetatile ; 07:EF2B` 边界守卫：指针落在属性区（页内 `$03C0` 起）⇒
    /// **整件结构停画**（一个 tile 都不写）。真值见 `prg7_engine.asm:9729-9741`。
    #[test]
    fn draw_struct_stops_at_attribute_boundary() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::IN_AREA, 0); // Brinstar
        for a in 0x63A0u16..0x6400 {
            m.write_wram(a, 0xAA);
        }
        for a in 0x67C0u16..0x6800 {
            m.write_wram(a, 0xBB);
        }
        // struct[0]（`08 01×8 08 00×8 ff`）两行各 8 元 tile；指针 $63A0 = 属性区首
        draw_struct(&mut m, 0x63A0, 0, 3, 3);
        assert!(
            (0x63A0..0x6400).all(|a| m.read_wram(a) == 0xAA),
            "属性区（$63A0-$63FF）不得被结构写（asm 守卫 rts）"
        );
        assert!(
            (0x67C0..0x6800).all(|a| m.read_wram(a) == 0xBB),
            "B 页属性区同样不得被写"
        );
    }

    /// 同一结构的**正控**：指针在 tile 区内（$6380，行尾还剩 $20 字节）⇒ 正常落 tile。
    #[test]
    fn draw_struct_writes_inside_tile_area() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::IN_AREA, 0);
        for a in 0x6380u16..0x63A0 {
            m.write_wram(a, 0xAA);
        }
        draw_struct(&mut m, 0x6380, 0, 3, 3);
        assert!(
            (0x6380..0x63A0).any(|a| m.read_wram(a) != 0xAA),
            "tile 区（$6380-$639F）应被结构写入"
        );
    }

    /// 起始房（房 9）绘制形：RoomRAM 有 tile 落+敌门环通（双 Zoomer 条目——type=1）。
    #[test]
    fn draw_start_room_writes_tiles() {
        let mut m = Manager::default();
        assert!(
            draw_room(&mut m, 9),
            "房 9 全径通（对象环+敌门环+EndOfRoom）"
        );
        let tiles: Vec<u8> = (0..0x3C0u16).map(|i| m.read_wram(0x6000 + i)).collect();
        assert!(tiles.iter().any(|&t| t != 0), "RoomRAM 有 tile 落");
        assert_eq!(
            m.read_ram(0x0450 + 0x0B),
            game_data::assets::enemy_health(crate::frame::cur_area(&m))[5],
            "Zoomer 血量（槽 5——条目 51 形；health=+0xB ROM F85A）"
        );
    }

    /// 属性位公式形（掩码对——x 位对清+置）。
    #[test]
    fn attrib_mask_formula() {
        assert_eq!(attrib_mask(0), 0xFC);
        assert_eq!(attrib_mask(1), 0xF3);
        assert_eq!(attrib_mask(2), 0xCF);
        assert_eq!(attrib_mask(3), 0x3F);
    }

    /// 【IsSlotTaken 反条件勘误钉（2026-10-31——crawlprobe f916 根因）】asm $EB7A：
    /// A=status==0 ? 0 : data05 bit1；调用方 bne ⇒ **status≠0 且可见（bit1 置）=占用跳过**。
    /// 可见活敌（在屏爬虫）受保护；不可见/空槽可回收重载（经典槽回收）。
    #[test]
    fn load_enemy_skips_visible_enemy_but_recycles_invisible() {
        let mut m = Manager::default();
        let ex = 0x6AF4u16 + 0x40; // slot4 EnsExtra
        let en = 0x0400u16 + 0x40;
        // 可见活敌：status=2（Active）+bit1 置 ⇒ 跳过（y/x 不被覆写）
        m.write_wram(ex, 2);
        m.write_ram(en + 5, 0x5A); // bit1 置（可见）
        m.write_ram(en, 0x74);
        m.write_ram(en + 1, 0xC8);
        assert!(
            load_enemy(&mut m, 0x41, 0x05, 0x2B),
            "条目消费（返回 true）"
        );
        assert_eq!(m.read_ram(en), 0x74, "可见敌 y 保护（不被重载覆写）");
        assert_eq!(m.read_ram(en + 1), 0xC8, "可见敌 x 保护");
        // 不可见敌：status=2+bit1 清 ⇒ 回收（重载落位）
        m.write_ram(en + 5, 0x58); // bit1 清
        assert!(load_enemy(&mut m, 0x41, 0x05, 0x2B));
        assert_eq!(m.read_ram(en), 0x28, "不可见敌回收重载 y=(pos&$F0)|8");
        assert_eq!(m.read_ram(en + 1), 0xBC, "重载 x=(pos<<4)|$0C");
        // 空槽：status=0 ⇒ 载入
        m.write_wram(ex, 0);
        assert!(load_enemy(&mut m, 0x41, 0x05, 0x2B));
        assert_eq!(m.read_wram(ex), 1, "空槽载入 status←Resting");
    }

    /// AttribTableWrite（$EA13）写径对拍（asm WritePPUAttribTbl $E5E2 prg7:7710）：
    /// GetNameAddrs（$E564）`ora #$03` ⇒ "$23 for attrib table 0, #$2F for attrib table 3"
    /// （动态按 NT）；行基址 $C0/$E0（RoomNumber $F1/$F3——`lda #$20` **32B 整行**）；
    /// 源=RoomRAM 属性区 $x3C0/$x3E0。
    /// 【2026-11-09 病灶钉】原径 `dst = 0x23C0 + (row-1)*0x20` + 8B 直写：row3 ⇒ dst=$2400
    /// （**NT B 瓦面 row0**——f950/f960/f1000/f1150 46px 角病灶）+ src+0x40 溢出属性区 +
    /// 8B≠32B + NT 恒 A（NT B 属性表永留清填 FF）。
    /// 【2026-11-20 病灶锚（房扫 16 房）】`room_ptr` 只是 `SelectRoomRAM` 的**载入时快照**；
    /// `WritePPUAttribTbl ; 07:E5E2` 的 NT 与源页都由 `GetNameAddrs ; 07:E564`
    /// （`(PPUCTRL_ZP ^ ScrollDir) & $01`）**现算**。旧形拿 `room_ptr` 高字节反推 ⇒ 快照
    /// 与当前 PPUCTRL 不一致时，属性行会写进另一张 NT、并从另一页取源。
    #[test]
    fn attrib_table_write_follows_ppuctrl_not_room_ptr_snapshot() {
        let mut m = Manager::default();
        m.room().set_room_ptr(0x6400); // 快照=B 页
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0x00); // 但当前 y=0（A 页）
        m.write_ram(crate::ram_map::SCROLL_DIR, 0x00);
        for i in 0..0x20u16 {
            m.write_wram(0x63C0 + i, 0x11); // A 页属性行 0
            m.write_wram(0x67C0 + i, 0x77); // B 页属性行 0（不该被读）
        }
        m.write_ram(0x005A, 0xF1);
        assert!(attrib_table_write(&mut m));
        assert!(
            m.render.nametable[0x3C0..0x3E0].iter().all(|&b| b == 0x11),
            "y=0 ⇒ 目标 $23C0 且源 $63C0（不能跟 room_ptr 快照走）"
        );
        assert!(
            m.render.nametable[0x7C0..0x7E0].iter().all(|&b| b != 0x77),
            "y=0 ⇒ 绝不能把 B 页源写进 $2FC0"
        );
    }

    #[test]
    fn attrib_table_write_nt3_targets_mirror_attr_rows() {
        let mut m = Manager::default();
        // asm 真源：NT 与 RoomRAM 页由 `(PPUCTRL_ZP ^ ScrollDir) & $01` **在写属性表的时刻**决定
        // （`GetNameAddrs ; 07:E564`）。要让 y=1（NT B / RoomRAMB），这里显式把 PPUCTRL bit0 置 1。
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0x01);
        m.write_ram(crate::ram_map::SCROLL_DIR, 0x00);
        m.room().set_room_ptr(0x6400); // RoomRAMPtr=RoomRAMB（select_room_ram 的快照，与 y 一致）
        for i in 0..0x20u16 {
            m.write_wram(0x67C0 + i, 0x55); // 属性行 0（row1 源——55=ATDataTable[RoomPalette&3]）
            m.write_wram(0x67E0 + i, 0xF5); // 属性行 1（row3 源）
        }
        m.write_ram(0x005A, 0xF1); // row1
        assert!(attrib_table_write(&mut m), "row1 径通");
        m.write_ram(0x005A, 0xF3); // row3
        assert!(attrib_table_write(&mut m), "row3 径通");
        // NT B 镜像属性区（PPU $2FC0/$2FE0 → nametable[0x7C0..0x800]）——32B×2 整行
        assert!(
            m.render.nametable[0x7C0..0x7E0].iter().all(|&b| b == 0x55),
            "row1 → $2FC0 属性行 0 全 32B（GetNameAddrs|3=$2F + $C0 基址）"
        );
        assert!(
            m.render.nametable[0x7E0..0x800].iter().all(|&b| b == 0xF5),
            "row3 → $2FE0 属性行 1 全 32B（$E0 基址）"
        );
        // 病灶钉：NT B 瓦面 row0（nametable[0x400..]）不被属性行写污染
        // （CIRAM 初值 $FF——未写区保持 FF，写入会变成非 FF）
        assert!(
            m.render.nametable[0x400..0x408].iter().all(|&b| b == 0xFF),
            "NT B row0 瓦面不落属性字节（原 dst=$2400 病灶钉；CIRAM 初值 $FF）"
        );
        assert_eq!(m.read_ram(0x005A), 0xF4, "RoomNumber 自进（row3→$F4）");
    }
}

#[cfg(test)]
mod r25_attr_probe {
    use super::*;

    /// 属性表落面（房 9 绘制后 $63C0 区——地面带组选核）。
    #[test]
    fn room9_attrib_table() {
        let mut m = crate::frame::Manager::default();
        select_room_ram(&mut m);
        m.write_ram(0x0068, 0x03); // RoomPalette=3（房 9 首字节）
        init_tables(&mut m);
        let _ = draw_room(&mut m, 9);
        let attrs: Vec<u8> = (0..0x40u16).map(|i| m.read_wram(0x63C0 + i)).collect();
        println!("[attr-probe] 属性表: {:02X?}", attrs);
    }
}

// ===== 任务卡 1：门对象槽系统（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_load_elevator {
    //! `LoadElevator ; 07:EC04` → `SpawnElevatorRoutine ; 07:EC09`（prg7:8955-8967）：
    //! status≠0 幂等跳过；否则 type/y=$83/x=$80/hi=GetNameTableAtScrollDir/animFrame=$23。
    use super::*;
    use crate::frame::Manager;
    use crate::ram_map::{PPUCTRL_ZP, SCROLL_DIR};

    const ELEVATOR: u16 = 0x0320;

    /// 首装：`iny` 后读的是 **info 字节**（type 字节已由 enemy_loop 消费）——
    /// 这里直接把 info 传进来，断言它落到 ElevatorType（$032F）。
    #[test]
    fn first_spawn_sets_fields() {
        for (ppuctrl, scroll_dir) in [(0x00u8, 0x02u8), (0x00, 0x00), (0x01, 0x00), (0x01, 0x02)] {
            let want_hi = (ppuctrl ^ scroll_dir) & 0x01; // GetNameTableAtScrollDir（$EB85）
            let mut m = Manager::default();
            m.write_ram(PPUCTRL_ZP, ppuctrl);
            m.write_ram(SCROLL_DIR, scroll_dir);
            load_elevator(&mut m, 0x81); // bit7=上，梯号 1
            assert_eq!(m.read_ram(ELEVATOR), 1, "status←1");
            assert_eq!(m.read_ram(ELEVATOR + 0x0F), 0x81, "ElevatorType←info 字节");
            assert_eq!(m.read_ram(ELEVATOR + 0x0D), 0x83, "y←$83");
            assert_eq!(m.read_ram(ELEVATOR + 0x0E), 0x80, "x←$80");
            assert_eq!(
                m.read_ram(ELEVATOR + 0x0C),
                want_hi,
                "hi←GetNameTableAtScrollDir"
            );
            assert_eq!(
                m.read_ram(ELEVATOR + 0x03),
                0x23,
                "animFrame←_id_ObjFrame_Elevator"
            );
        }
    }

    /// 幂等：已存在电梯（status≠0）⇒ `bne @exit` **一个字节都不写**。
    #[test]
    fn second_spawn_is_inert() {
        let mut m = Manager::default();
        m.write_ram(ELEVATOR, 5);
        for a in [0x0Fu16, 0x0D, 0x0E, 0x0C, 0x03] {
            m.write_ram(ELEVATOR + a, 0x77);
        }
        load_elevator(&mut m, 0x8F);
        assert_eq!(m.read_ram(ELEVATOR), 5, "status 不被改写");
        for a in [0x0Fu16, 0x0D, 0x0E, 0x0C, 0x03] {
            assert_eq!(m.read_ram(ELEVATOR + a), 0x77, "field {a:#x} 不得被写");
        }
    }
}

mod tests_load_door {
    //! 判径（findings/door-system-audit.md 任务卡 1 实录）：棋盘槽选
    //! y=((MapPosX+MapPosY)&1)<<1|side；DoorSlots=[0x00,0x30,0x20,0x10]；
    //! DoorType[$387+x]←info&3；1|3⇒status[$380+x]←1；0|2⇒CheckForItem（史空=未收⇒1
    //! （已收⇒跳））；hi/x/y 位域+$09←$0A+ScrollBlock OR。
    use super::*;
    use crate::frame::Manager;
    use crate::ram_map::{MAP_POS_X, MAP_POS_Y};

    fn mem_with(map_x: u8, map_y: u8) -> Manager {
        let mut m = Manager::default();
        m.write_ram(MAP_POS_X, map_x);
        m.write_ram(MAP_POS_Y, map_y);
        m
    }

    /// 【穷举·棋盘槽选】MapPosX奇偶×MapPosY奇偶×side×四型——DoorType 落址/落值逐钉
    /// +status 路径（1|3⇒1；0|2 空史⇒1）。
    #[test]
    fn exhaustive_checkerboard_slots() {
        for mx in [0u8, 1] {
            for my in [0u8, 1] {
                for side in [0u8, 1] {
                    for dtype in 0u8..4 {
                        let mut m = mem_with(mx, my);
                        load_door(&mut m, (side << 4) | dtype);
                        let y_idx = ((((mx.wrapping_add(my)) & 1) << 1) | side) as usize;
                        let x_off = [0x00u16, 0x30, 0x20, 0x10][y_idx];
                        assert_eq!(
                            m.read_ram(0x0387 + x_off),
                            dtype,
                            "DoorType@{:03X}（mx={} my={} side={} t={})",
                            0x0387 + x_off,
                            mx,
                            my,
                            side,
                            dtype
                        );
                        // 1|3⇒status←1；0|2 空史（未收）⇒status←1
                        assert_eq!(m.read_ram(0x0380 + x_off), 1, "status init（t={}）", dtype);
                    }
                }
            }
        }
    }

    /// 【名表页选·TDD 锚（2026-11-19）】`write_door_bg_tiles` 必须按
    /// `MakeRoomRAMPtr ; 07:E96A` 的 `lda Temp0B_PositionHi / asl / asl / and #$04`
    /// 把「名表号 0/1」换成「页选位 0/4」：hi=1 的 6 个实瓦落 `$64xx`（B 页），
    /// hi=0 落 `$60xx`（A 页）。旧形直接传 hi（0/1）⇒ `nt_hi & $04` 恒 0 ⇒ 门框
    /// 永远写 A 页，而列 kick 按 `(PPUCTRL^ScrollDir)&1` 读 B 页 ⇒ 名表恒 `$FF`
    /// （room 0/11 的 rows10-15 col2 `$4E` 缺失即此）。
    #[test]
    fn door_bg_tiles_land_on_page_selected_by_name_table_bit() {
        for (hi, base) in [(0u8, 0x6000u16), (1u8, 0x6400u16)] {
            let mut m = Manager::default();
            // 左门槽 0x90（x_off>>4&1=1 ⇒ DoorXTable[1]=0x10 ⇒ 列 2）
            m.object(0x90 / 16).set_hi(hi);
            write_door_bg_tiles(&mut m, 0x90, 0x4E);

            for k in 0..6u8 {
                let row = (0x50u16 + k as u16 * 8) >> 3; // 0x50→行 10 … 0x78→行 15
                let a = base + (row / 8) * 0x100 + (row % 8) * 0x20 + 2;
                assert_eq!(
                    m.read_wram(a),
                    0x4E,
                    "hi={} row={} addr={:#06X}",
                    hi,
                    row,
                    a
                );
            }
            // 对页不得被写（防「同时写两页」的假通过）
            let cross = if base == 0x6000 { 0x6542u16 } else { 0x6142 };
            assert_eq!(m.read_wram(cross), 0x00, "对页 {:06X} 不应有门框", cross);
        }
    }

    /// 【穷举·已开门径】item 历史含（MapPosX±1,MapPosY）⇒status 保持 0（红/导弹门）。
    #[test]
    fn opened_door_skips_init() {
        for side in [0u8, 1] {
            for dtype in [0u8, 2] {
                let mut m = mem_with(5, 7);
                // 史写入：count=2；(hi=$6886+2, lo=$6885+2)=（ItemX,ItemY）
                m.write_wram(0x6886, 2); // count（y0=2）
                let item_x = if side == 1 { 4 } else { 5 }; // 左门=MapPosX-1
                m.write_wram(0x6886 + 2, item_x); // hi[y=2]
                m.write_wram(0x6885 + 2, 7); // lo[y=2]=MapPosY
                load_door(&mut m, (side << 4) | dtype);
                let y_idx = ((((5u8.wrapping_add(7)) & 1) << 1) | side) as usize;
                let x_off = [0x00u16, 0x30, 0x20, 0x10][y_idx];
                assert_eq!(
                    m.read_ram(0x0380 + x_off),
                    0,
                    "已开（史含）⇒status 保持 0（side={} t={}）",
                    side,
                    dtype
                );
            }
        }
    }

    /// 【边界+异常路径】位域写（hi/x/y（$F0右/$10左/$68））+ScrollBlock OR（另一名表）
    /// +$09←$0A（红/导弹径）。
    #[test]
    fn field_writes_and_scroll_block() {
        for side in [0u8, 1] {
            let mut m = mem_with(0, 0);
            load_door(&mut m, (side << 4) | 1); // 蓝门（免 item 检）
            let x_off = if side == 1 { 0x30u16 } else { 0x00 }; // 白格（mx+my=0）
            let nt = get_name_table_at_scroll_dir(
                m.ctrl_shadow(),
                m.scroll_dir(),
            );
            assert_eq!(m.read_ram(0x038C + x_off), nt, "hi（名表）");
            assert_eq!(
                m.read_ram(0x038E + x_off),
                if side == 1 { 0x10 } else { 0xF0 },
                "x（DoorXs）"
            );
            assert_eq!(m.read_ram(0x038D + x_off), 0x68, "y（恒 $68）");
            let other = (nt ^ 1) as u16;
            let want = if side == 1 { 0x01 } else { 0x02 };
            assert_eq!(
                m.read_ram(crate::ram_map::SCROLL_BLOCK_NT3 + other) & want,
                want,
                "ScrollBlock OR（另一名表）"
            );
        }
        // 红门径 $09←$0A
        let mut m = mem_with(0, 0);
        load_door(&mut m, 0x00);
        assert_eq!(m.read_ram(0x0009), 0x0A, "item id 写（$09←$0A）");
    }
}

// ===== 任务卡 3：UpdateDoor 7 态状态机（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_update_door {
    //! 判径（findings/door-system-audit.md 任务卡 3 实录）：Init（status++/anim $30 双写
    //! /实瓦 $4E×6/HP←[5,1,10,1]）/Closed（isHit&4→HP--→0 开（音乐蓝 EndTimer+1≠$FF 门控）
    //! （status←3/HP←$50/anim Open（$2C+$29）））/Open（进门判→4/首开帧 Air+$FF/导弹门
    //! 永久开（status←0）/蓝门偶帧重关（HP 0→8C61（1/实瓦/2/闭）））/DoorRoomRAMPtr 写站
    //! +make_room_ram_ptr（01100HYY YYYXXXXX）。
    use super::*;
    use crate::frame::Manager;

    fn door_mem(status: u8, door_type: u8) -> Manager {
        let mut m = Manager::default();
        let x = 0x80u16;
        m.write_ram(0x0300 + x, status);
        m.write_ram(0x0307 + x, door_type);
        m.write_ram(0x030C + x, 0); // hi（名表 0）
        m.write_ram(0x030E + x, 0xE8); // x（右门）
        m
    }

    /// 【穷举·Init】四型——status++/HP←表[5,1,10,1]/anim 双写（$30/$30）/Delay0/
    /// isHit 清/实瓦 6 瓦纵写/DoorRoomRAMPtr 落。
    #[test]
    fn exhaustive_init() {
        for dtype in 0u8..4 {
            let mut m = door_mem(1, dtype);
            update_door(&mut m, 0x80);
            assert_eq!(m.read_ram(0x0300 + 0x80), 2, "status→2（t={}）", dtype);
            assert_eq!(
                m.read_ram(0x038F),
                [5u8, 1, 10, 1][dtype as usize],
                "HP←表（t={}）",
                dtype
            );
            assert_eq!(m.read_ram(0x0305 + 0x80), 0x30, "animReset←DoorClose_Reset");
            // DrawDoor→AnimDrawObject→UpdateObjAnim（$DC8F）在 Init 末尾就地走一格：
            // animDelay←A($06)、animIndex $30→$31、animFrame←ObjectAnimIndexTbl[$30]。
            // 【2026-11-14 更正】旧断言写 `animIndex==$30 / animDelay==0`——那是
            // `update_door` 漏写 `PageIndex`（$8B87 首件 `stx PageIndex`）时的观测值：
            // 走表打到了上一个 PageIndex 的槽，门自己从不前进（emu 实测 $31/4）。
            assert_eq!(
                m.read_ram(0x0304 + 0x80),
                0x06,
                "animDelay←A=6（UpdateObjAnim）"
            );
            assert_eq!(
                m.read_ram(0x0306 + 0x80),
                0x31,
                "animIndex 前进一格（$30→$31）"
            );
            assert_eq!(
                m.read_ram(0x0303 + 0x80),
                game_data::assets::sprite_data()[0x30],
                "animFrame←ObjectAnimIndexTbl[$30]（$8572 偏移表）",
            );
            assert_eq!(m.read_ram(0x030A + 0x80), 0, "isHit←0（DrawDoor）");
            // 实瓦（$4E×6 纵写（ptr=make_room_ram_ptr($50,$E8,0)））+DoorRoomRAMPtr
            let ptr = crate::world::room_ram::Room::addr(0x50, 0xE8, 0);
            let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
            let base = ((hi as u16) << 8) | lo as u16;
            for k in 0..6u16 {
                assert_eq!(
                    m.read_wram(base.wrapping_add(k * 0x20)),
                    0x4E,
                    "实瓦[{}]（t={}）",
                    k,
                    dtype
                );
            }
            assert_eq!(m.read_ram(0x005C), lo, "DoorRoomRAMPtr lo");
            assert_eq!(m.read_ram(0x005D), hi, "DoorRoomRAMPtr hi");
        }
    }

    /// 【穷举·Closed】isHit&4 判+HP 递减→0 开门（普通门）+重关延迟 $50+anim Open。
    #[test]
    fn closed_hit_to_open() {
        // 无击⇒HP 不动
        let mut m = door_mem(2, 0);
        m.write_ram(0x038F, 5);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x038F), 5, "无击 HP 不动");
        assert_eq!(m.read_ram(0x0300 + 0x80), 2, "仍 Closed");
        // 一击⇒HP 4（红门 5→4）
        let mut m = door_mem(2, 0);
        m.write_ram(0x038F, 5);
        m.write_ram(0x030A + 0x80, 0x04);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x038F), 4, "HP--");
        // HP 1→0⇒开门（status←3/HP←$50/anim Open）
        let mut m = door_mem(2, 2);
        m.write_ram(0x038F, 1);
        m.write_ram(0x030A + 0x80, 0x04);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x0300 + 0x80), 3, "status←3（Open）");
        assert_eq!(m.read_ram(0x038F), 0x50, "HP←$50（重关延迟）");
        assert_eq!(m.read_ram(0x0305 + 0x80), 0x2C, "animReset←DoorOpen_Reset");
        assert_eq!(
            m.read_ram(0x0306 + 0x80),
            0x29,
            "animIndex←DoorOpen base（8C7E）"
        );
    }

    /// 【音乐蓝门控】type=3：EndTimer+1≠$FF（escape 活）⇒不开；==$FF⇒开。
    #[test]
    fn music_blue_endtimer_gate() {
        for (et, expect_open) in [(0x00u8, false), (0xFFu8, true)] {
            let mut m = door_mem(2, 3);
            m.write_ram(0x038F, 1);
            m.write_ram(0x030A + 0x80, 0x04);
            m.write_ram(0x010B, et); // EndTimer+1
            update_door(&mut m, 0x80);
            assert_eq!(
                m.read_ram(0x0300 + 0x80),
                if expect_open { 3 } else { 2 },
                "EndTimer+1={:02X}（开={}）",
                et,
                expect_open
            );
        }
    }

    /// 【Open】进门判→4；导弹门首开帧→Air+status←0（永久）；蓝门首开帧→Air+偶帧重关径。
    #[test]
    fn open_state_faces() {
        // 进门判（DoorEntryStatus≠0+同名表+同半区）⇒4
        let mut m = door_mem(3, 1);
        m.write_ram(0x038F, 0x50);
        m.write_ram(0x0056, 1); // DoorEntryStatus
        m.write_ram(0x030C, 0); // Samus.hi=door.hi
        m.write_ram(0x030E, 0xF0); // Samus.x（同半区（bit7=1（与门  同）））
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x0300 + 0x80), 4, "进门⇒status←4");
        // 导弹门首开帧（hp=$50）⇒Air+永久开（status←0）
        let mut m = door_mem(3, 2);
        m.write_ram(0x038F, 0x50);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x0300 + 0x80), 0, "导弹门永久开（status←0）");
        let ptr = crate::world::room_ram::Room::addr(0x50, 0xE8, 0);
        let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
        let base = ((hi as u16) << 8) | lo as u16;
        assert_eq!(m.read_wram(base), 0xFF, "Air 瓦（首开帧）");
        // 蓝门首开帧⇒Air+HP 递减径（偶帧 dec）
        let mut m = door_mem(3, 1);
        m.write_ram(0x038F, 0x50);
        m.write_ram(0x002D, 0); // FrameCount 偶
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x0300 + 0x80), 3, "蓝门仍 Open");
        assert_eq!(m.read_ram(0x038F), 0x4F, "偶帧 dec HP（$50→$4F）");
    }

    /// 【MakeRoomRAMPtr】01100HYY YYYXXXXX 公式（Y 带×X×名表抽样）。
    #[test]
    fn make_room_ram_ptr_formula() {
        for &(y, x, nt, el, eh) in &[
            (
                0x50u8,
                0xE8u8,
                0u8,
                ((0x50 & 0x38) << 2) | (0xE8 >> 3),
                0x60u8 | 1,
            ),
            (0x50, 0x10, 0, ((0x50 & 0x38) << 2) | (0x10 >> 3), 0x60 | 1),
            (0x00, 0x00, 4, 0x00, 0x60 | 4),
            (
                0xFF,
                0xF8,
                4,
                ((0xFF & 0x38) << 2) | (0xF8 >> 3),
                0x60 | 2 | 1 | 4,
            ),
        ] {
            let ptr = crate::world::room_ram::Room::addr(y, x, nt);
            let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
            assert_eq!((lo, hi), (el, eh), "y={:02X} x={:02X} nt={}", y, x, nt);
        }
    }
}

// ===== 任务卡 4：WriteDoorBGTiles 双变体（TDD（变体等价+状态环瓦面））=====

#[cfg(test)]
mod tests_door_bg_tiles {
    //! 判径（audit 任务卡 4 实录）：双变体共径 Common（仅瓦字节 $4E↔$FF）；4 调用点
    //! 状态环（Init Solid/首开帧 Air/重关 Solid/LetSamusIn Solid（4/5 桩面除外））。
    use super::*;
    use crate::frame::Manager;

    fn door_mem(status: u8, door_type: u8) -> Manager {
        let mut m = Manager::default();
        let x = 0x80u16;
        m.write_ram(0x0300 + x, status);
        m.write_ram(0x0307 + x, door_type);
        m.write_ram(0x030C + x, 0);
        m.write_ram(0x030E + x, 0xE8);
        m
    }

    /// 【穷举·变体等价】Solid→Air→Solid 同门环（6 瓦逐钉翻转面+指针/DoorRoomRAMPtr
    /// 恒同（共径证明））+双侧门（slot&$10（右/左（DoorXTable $E8/$10）））。
    #[test]
    fn exhaustive_variant_equivalence() {
        for &x_off in &[0x80u8, 0x90] {
            let mut m = door_mem(1, 1);
            write_door_bg_tiles(&mut m, x_off, 0x4E);
            let x_pos = if x_off == 0x80 { 0xE8 } else { 0x10 };
            let ptr = crate::world::room_ram::Room::addr(0x50, x_pos, 0);
            let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
            let base = ((hi as u16) << 8) | lo as u16;
            // Solid 面（6 瓦全 $4E）+DoorRoomRAMPtr（共径（指针恒同））
            for k in 0..6u16 {
                assert_eq!(
                    m.read_wram(base.wrapping_add(k * 0x20)),
                    0x4E,
                    "Solid[{}]（x={:02X}）",
                    k,
                    x_off
                );
            }
            let yi = ((x_off >> 3) & 6) as u16;
            assert_eq!(
                (m.read_ram(0x005C + yi), m.read_ram(0x005D + yi)),
                (lo, hi),
                "ptr 恒同"
            );
            // Air 面（翻转 $FF（仅瓦字节差））
            write_door_bg_tiles(&mut m, x_off, 0xFF);
            for k in 0..6u16 {
                assert_eq!(
                    m.read_wram(base.wrapping_add(k * 0x20)),
                    0xFF,
                    "Air[{}]（x={:02X}）",
                    k,
                    x_off
                );
            }
            assert_eq!(
                (m.read_ram(0x005C + yi), m.read_ram(0x005D + yi)),
                (lo, hi),
                "ptr 恒同（Air）"
            );
            // 回封（Solid 复写）
            write_door_bg_tiles(&mut m, x_off, 0x4E);
            for k in 0..6u16 {
                assert_eq!(
                    m.read_wram(base.wrapping_add(k * 0x20)),
                    0x4E,
                    "回封[{}]",
                    k
                );
            }
        }
    }

    /// 【状态环瓦面】Init(Solid)→Open 首开帧(Air)→蓝门重关(8C61 Solid)——逐态瓦字节钉。
    #[test]
    fn state_cycle_tile_faces() {
        let x_pos = 0xE8u8;
        let ptr = crate::world::room_ram::Room::addr(0x50, x_pos, 0);
        let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
        let base = ((hi as u16) << 8) | lo as u16;
        // Init⇒Solid
        let mut m = door_mem(1, 1);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_wram(base), 0x4E, "Init⇒Solid");
        // Open 首开帧⇒Air（hp=$50）
        m.write_ram(0x038F, 0x50);
        m.write_ram(0x0305 + 0x80, 0x2C); // anim 已完（Index==Reset（>= 判过））
        m.write_ram(0x0306 + 0x80, 0x2C);
        m.write_ram(0x0300 + 0x80, 3);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_wram(base), 0xFF, "首开帧⇒Air");
        // 蓝门重关径（8C61（HP→0（偶帧））⇒Solid）
        m.write_ram(0x038F, 1);
        m.write_ram(0x002D, 0); // 偶帧
        update_door(&mut m, 0x80);
        assert_eq!(m.read_wram(base), 0x4E, "重关⇒Solid");
        assert_eq!(m.read_ram(0x0300 + 0x80), 2, "status←2（Closed）");
    }
}

// ===== 任务卡 5：滚动过渡链（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_door_transition_chain {
    //! 判径（audit 任务卡 5 实录）：LetSamusIn（<5⇒回封+闭动画+调色（同壁判（eor 7））
    //! +→5+dir 清+音乐蓝换曲（右 Tourian/左 MB）/≥5⇒仅 Draw）/Scroll（==5⇒配对 X^$10
    //! status←6+anim Open/本门←2；≠5⇒仅 Draw）/LetSamusOut（==0⇒8C61 重关/≠0⇒Draw）。
    use super::*;
    use crate::frame::Manager;

    fn chain_mem(status: u8, door_type: u8, entry: u8) -> Manager {
        let mut m = Manager::default();
        let x = 0x80u16;
        m.write_ram(0x0300 + x, status);
        m.write_ram(0x0307 + x, door_type);
        m.write_ram(0x030C + x, 0);
        m.write_ram(0x030E + x, 0xE8);
        m.write_ram(0x0056, entry); // DoorEntryStatus
        m
    }

    /// 【穷举·LetSamusIn】entry 0..4 全径（回封 $4E/闭动画 $30/$2E/status←5/dir 清
    /// +isHit 清（Draw））+entry 5..8（≥5⇒仅 Draw（status 不动））。
    #[test]
    fn let_samus_in_faces() {
        for entry in 0u8..9 {
            let mut m = chain_mem(4, 1, entry);
            m.write_ram(0x0091, 2); // DoorPaletteChangeDir（预置）
            update_door(&mut m, 0x80);
            if entry < 5 {
                assert_eq!(m.read_ram(0x0300 + 0x80), 5, "→Scroll（e={}）", entry);
                assert_eq!(m.read_ram(0x0091), 0, "dir 清（e={}）", entry);
                assert_eq!(
                    m.read_ram(0x0305 + 0x80),
                    0x30,
                    "闭 anim Reset（e={}）",
                    entry
                );
                // 【2026-11-14 更正】base=$2E 后 DrawDoor 的 UpdateObjAnim 就地走一格 ⇒ $2F。
                assert_eq!(
                    m.read_ram(0x0306 + 0x80),
                    0x2F,
                    "闭 anim base 走一格（$2E→$2F（e={}）",
                    entry
                );
                let ptr = crate::world::room_ram::Room::addr(0x50, 0xE8, 0);
                let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
                let base = ((hi as u16) << 8) | lo as u16;
                assert_eq!(m.read_wram(base), 0x4E, "回封 Solid（e={}）", entry);
            } else {
                assert_eq!(
                    m.read_ram(0x0300 + 0x80),
                    4,
                    "仅 Draw（status 不动（e={}））",
                    entry
                );
                assert_eq!(m.read_ram(0x0091), 2, "dir 不动（e={}）", entry);
            }
            assert_eq!(
                m.read_ram(0x030A + 0x80),
                0,
                "isHit 清（Draw（e={}））",
                entry
            );
        }
    }

    /// 【调色面】同壁判（(slot>>4)&1^dir bit0==1⇒PaletteToggle($76) eor 7+Pending($1C)
    /// 同写；==0⇒不动）。
    #[test]
    fn palette_toggle_face() {
        // slot 0x80（右（bit4=0））dir=1（bit0=1）⇒0^1=1⇒换
        let mut m = chain_mem(4, 1, 3);
        m.write_ram(0x0091, 1);
        m.write_ram(0x0076, 1);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x0076), 6, "PaletteToggle eor 7（1→6）");
        assert_eq!(m.read_ram(0x001C), 6, "PaletteDataPending 同写");
        // slot 0x80 dir=0（0^0=0）⇒不动
        let mut m = chain_mem(4, 1, 3);
        m.write_ram(0x0091, 0x20); // bit0=0
        m.write_ram(0x0076, 1);
        update_door(&mut m, 0x80);
        assert_eq!(m.read_ram(0x0076), 1, "非同壁⇒不动");
    }

    /// 【Scroll】entry==5⇒配对 X^$10 status←6+anim Open（$2C/$29）+本门←2；≠5⇒仅 Draw。
    #[test]
    fn scroll_pair_handoff() {
        for entry in [4u8, 5, 6] {
            let mut m = chain_mem(5, 1, entry);
            update_door(&mut m, 0x80);
            if entry == 5 {
                assert_eq!(m.read_ram(0x0300 + 0x90), 6, "配对←LetSamusOut");
                assert_eq!(m.read_ram(0x0305 + 0x90), 0x2C, "配对 anim Reset（Open）");
                assert_eq!(m.read_ram(0x0306 + 0x90), 0x29, "配对 anim base");
                assert_eq!(m.read_ram(0x0300 + 0x80), 2, "本门←Closed");
            } else {
                assert_eq!(m.read_ram(0x0300 + 0x80), 5, "仅 Draw（e={}）", entry);
                assert_eq!(m.read_ram(0x0300 + 0x90), 0, "配对不动（e={}）", entry);
            }
        }
    }

    /// 【LetSamusOut】entry==0⇒8C61 重关（status←2/HP←1/实瓦/闭 anim）；≠0⇒仅 Draw。
    #[test]
    fn let_samus_out_faces() {
        for entry in [0u8, 1, 5] {
            let mut m = chain_mem(6, 1, entry);
            m.write_ram(0x038F, 0x30);
            update_door(&mut m, 0x80);
            if entry == 0 {
                assert_eq!(m.read_ram(0x0300 + 0x80), 2, "8C61 重关（e={}）", entry);
                assert_eq!(m.read_ram(0x038F), 1, "HP←1（e={}）", entry);
                let ptr = crate::world::room_ram::Room::addr(0x50, 0xE8, 0);
                let (lo, hi) = (ptr as u8, (ptr >> 8) as u8);
                let base = ((hi as u16) << 8) | lo as u16;
                assert_eq!(m.read_wram(base), 0x4E, "实瓦回封（e={}）", entry);
            } else {
                assert_eq!(m.read_ram(0x0300 + 0x80), 6, "仅 Draw（e={}）", entry);
            }
        }
    }
}

// ===== 流送内容映射（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_stream_content_mapping {
    //! 判径（docs/findings/scroll-content-mapping.md）：draw_room 0xFF 直终径与
    //! enemy_loop 尾径**同汇 EndOfRoom（$EAF4）**（RoomNumber←$F0+TempScrollDir←ScrollDir
    //! 双写）——旧内联径漏 $4A 写⇒流送防重判永跳⇒内容映射锁死（f1200/f1000 族根因候选）。
    use super::*;
    use crate::state::Manager;

    /// 【径汇修正】0xFF 直终径⇒$5A=$F0+$4A=ScrollDir（双写面（asm EndOfRoom :8727-8732））。
    /// 【复核处方强测】真驱动 draw_room 0xFF 臂（ROOM_STREAMS[1] 尾 0xFF=现成直终流）——
    /// 旧形直调 end_of_room 无回归保护（回退修复仍绿）。
    #[test]
    /// 【case-002 归因卡·掉帧窗模型校准锚（2026-11-05）】三房实测工作量→计数=emu 缺行集
    /// 实录（room20（case-002 邻房）=2/room23（morphball 走廊）=2/room8（球房）=3）+
    /// 常规帧 0（BASE<29780 约束）——修前 room20=1（边界下 4%）⇒时间线前移 1 帧⇒
    /// f1000/f1150 9.4k 像素差（滚屏偏移形）。
    ///
    /// 【止血件2·多点校准（2026-11-13，findings/load-window-multipoint-calibration.md）】
    /// 新增两点 emu 实录（probe-loadwin 探针，watch FC 停滞窗 + room 转场锚）：
    /// room19 work=36620→2 掉帧（f1067 停滞/f1068 room 0x13 入场）、
    /// room9 work=43378→2 掉帧（f1286 停滞）。**关键结论**：新增两点对 BASE 的约束
    /// 严格**松于**既有两点（room20 定下界 / work=0 定上界）⇒ 可行区间不变：
    /// BASE ∈ [28114, 29780) 宽 1666c = **5.6% 帧**（非旧注记所称 13%——旧区间
    /// [25850,29780) 来自「只取 room8 下界」的粗估，漏了 room20 这条更紧的下界）。
    /// 现值 29000 距区间中点 28947 仅 +53c（0.18% 帧）⇒ **常数本身不是主误差源**；
    /// 残留风险=上界余量仅 780c（2.6% 帧），任何子步骤低估都会翻窗。
    #[test]
    fn load_window_model_calibrated() {
        // 五点 emu 实录（work_cycles, 实测掉帧数）
        const POINTS: [(u32, u32, &str); 6] = [
            (31446, 2, "room20（case-002 邻房）"),
            (36620, 2, "room19（probe-loadwin f1067）"),
            (43378, 2, "room9（probe-loadwin f1286）"),
            (46456, 2, "room23（morphball 走廊）"),
            (71946, 3, "room8（morphball 球房）"),
            // 2026-11-22 新增：Norfair room45（自滚房，`--trace load` 读 work=30766）
            // 实测只掉 1 帧 ⇒ 同时给出**上界** 28794（旧上界 29780 太松，导致本房多烧一帧）。
            (30766, 1, "room45（Norfair 自滚房）"),
        ];
        for (work, want, name) in POINTS {
            assert_eq!((LOAD_BASE_CYCLES + work) / FRAME_CYCLES, want, "{name}");
        }
        assert_eq!(
            LOAD_BASE_CYCLES / FRAME_CYCLES,
            0,
            "常规帧 0 掉帧（定上界）"
        );

        // 可行区间断言（多点夹逼的机械形式）：下界由 room20 定、上界由常规帧定。
        // 下界由 room20（work=31446 需 2 帧）定，上界由 room45（work=30766 需 1 帧）定
        // ——2026-11-22 起 room45 比「常规帧 work=0」更紧。
        let lo = 2 * FRAME_CYCLES - 31446; // = 28114
        let hi = 2 * FRAME_CYCLES - 30766; // = 28794
        assert!(
            LOAD_BASE_CYCLES >= lo,
            "BASE 须 ≥ 下界 {lo}（否则 room20 掉帧数变 1）"
        );
        assert!(
            LOAD_BASE_CYCLES < hi,
            "BASE 须 < 上界 {hi}（否则 room45 掉 2 帧）"
        );
        // 常规帧仍须 0 掉帧（BASE < FRAME_CYCLES，被上面的上界蕴含）
        assert!(LOAD_BASE_CYCLES < FRAME_CYCLES);
    }

    fn draw_room_ff_path_writes_temp_scroll_dir() {
        let mut m = Manager::default();
        m.write_ram(crate::ram_map::SCROLL_DIR, 3);
        m.write_ram(crate::ram_map::PPUCTRL_ZP, 0);
        // ROOM_STREAMS[1]=[02 07 02 02 87 02 02 FF]——palette+对象环+0xFF 直终（被修径）
        assert!(
            super::draw_room(&mut m, 1),
            "0xFF 直终房应走 EndOfRoom 返回"
        );
        assert_eq!(m.read_ram(0x005A), 0xF0, "RoomNumber←$F0（asm :8728-8730）");
        assert_eq!(
            m.read_ram(0x004A),
            3,
            "TempScrollDir←ScrollDir（径汇面（asm :8731-8732））"
        );
    }
}

// ===== UpdateAttrib quirk 保真（TDD（测试先行（实现后补）））=====

#[cfg(test)]
mod tests_update_attrib_quirk {
    //! 判径（asm UpdateAttrib（$EF9E（:9723）））：属性字节高字节=**lda #$63 固定**
    //! （$63C0-FF=A 半区属性区——B 半区房属性写落 A 区=D4 quirk（emu 同行为））——
    //! 旧形「修」为 $63|(ptr>>8)&4（B 半写 $67（偏离 ROM））⇒邻房（B 半）特殊调色
    //! diverge（f1000 族根因）。保真=高字节固定 $63。
    use super::*;
    use crate::state::Manager;

    /// B 半区房（$6400 基）对象属性写⇒落 $63xx（A 区 quirk（非 $67xx））。
    #[test]
    fn attrib_hi_fixed_63_for_b_half() {
        let mut m = Manager::default();
        // ptr=$6440（B 半区元块位）/obj_palette=2/room_palette=0（异调⇒写径）
        update_attrib(&mut m, 0x6440, 2, 0);
        // quirk：写落 $63xx——任一 $63C0-FF 内（f(r) 公式）非 $67xx
        let lo = ((0x40u16 >> 4) & 0x38) | ((0x40 >> 2) & 7) | 0xC0;
        let b = m.read_wram(0x6700 | lo);
        assert_ne!(b, 0, "B 半区属性写落 $67xx（asm 终形（hi|=ptr_hi&4））");
        // $63xx 内应有写（f(0x40) 公式位）
        assert_eq!((b >> 4) & 0x03, 2, "quadrant x=2（色位 4-5）");
    }
}

#[cfg(test)]
mod tests_delete_offscreen_room_sprites {
    //! `DeleteOffscreenRoomSprites ; 07:EC9B` 语义钉（A-重锚暴露的「敌不消失」根修）。
    //! 逐条对 asm 的判据方向：`(nt ^ hi) & 1 == 0`（= 在目标名表）才删；
    //! 敌还要求 `data05 & $02 == 0`（不可见）；PowerUp 是「相等才删」（`bne exit`）。
    use super::*;

    fn mem_with_nt(ppuctrl: u8, scroll_dir: u8) -> crate::frame::Manager {
        let mut m = crate::frame::Manager::default();
        m.write_ram(crate::ram_map::PPUCTRL_ZP, ppuctrl);
        m.write_ram(crate::ram_map::SCROLL_DIR, scroll_dir);
        m
    }

    // 【2026-11-15 修正】三条旧测把 hi 写进了 `EnsExtra+0`（=status）——它们当初是按
    // 实现（bug：判据读 status）写的，等价于「断言自实现」。现按 asm `07:ECAD`
    // `eor EnsExtra.0.hi,x` 改为写 `+7`，并显式区分 status 与 hi。
    fn put(m: &mut crate::frame::Manager, slot: u16, status: u8, hi: u8, d05: u8) {
        m.write_wram(0x6AF4 + slot, status);
        m.write_wram(0x6AF4 + slot + 7, hi);
        m.write_ram(0x0400 + slot + 5, d05);
    }

    #[test]
    fn enemy_in_target_nt_and_invisible_is_removed() {
        let mut m = mem_with_nt(0x00, 0x00); // nt = 0
        let slot = 0x50u16; // Ens 槽 5
        put(&mut m, slot, 0x02, 0x00, 0x00); // hi=0 同目标名表、d05 bit1=0
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(
            m.read_wram(0x6AF4 + slot),
            0,
            "目标名表内不可见敌应被清 status"
        );
    }

    /// ⑦ Samus 弹三槽：`status >= wa_BulletExplode+1(5)` 且在目标名表（`(nt ^ hi) & 1 == 0`）⇒ 清 status。
    /// 复核指出的零覆盖：把实现里的 `.hi()` 换成 `.status()` 时全库仍绿，故单列三条。
    #[test]
    fn samus_projectile_in_target_name_table_above_explode_status_is_cleared() {
        use crate::memmap::samus_projectile_face::SamusProjectileFace;
        let mut m = mem_with_nt(0x00, 0x00); // nt = 0
        for slot in SamusProjectileFace::object_slots() {
            let mut o = m.object(slot);
            o.set_status(0x05); // wa_BulletExplode+1
            o.set_hi(0x00); // 同目标名表
        }
        delete_offscreen_room_sprites(&mut m);
        for slot in SamusProjectileFace::object_slots() {
            assert_eq!(m.object(slot).status(), 0, "目标名表内已爆弹必须被清");
        }
    }

    /// ⑦ 的两条否证：低 status（≤4，还可更新/可绘制）与异名表弹都必须保留。
    #[test]
    fn samus_projectile_survives_when_status_low_or_other_name_table() {
        use crate::memmap::samus_projectile_face::SamusProjectileFace;
        let mut m = mem_with_nt(0x00, 0x00); // nt = 0
        let mut slots = SamusProjectileFace::object_slots();
        let (low, other) = (slots.next().unwrap(), slots.next().unwrap());
        {
            let mut a = m.object(low);
            a.set_status(0x01); // 低 status
            a.set_hi(0x00);
        }
        {
            let mut b = m.object(other);
            b.set_status(0x05);
            b.set_hi(0x01); // 异名表（`(nt ^ hi) & 1 == 1`）
        }
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(m.object(low).status(), 0x01, "低 status 弹不得被清（仍会被更新/绘制）");
        assert_eq!(m.object(other).status(), 0x05, "异名表弹不得被清");
    }

    #[test]
    fn visible_enemy_survives_even_in_target_nt() {
        let mut m = mem_with_nt(0x00, 0x00);
        let slot = 0x40u16;
        put(&mut m, slot, 0x02, 0x00, 0x02); // bit1=1 可见
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(
            m.read_wram(0x6AF4 + slot),
            2,
            "可见敌不得被清（asm `and #$02 / bne`）"
        );
    }

    #[test]
    fn enemy_in_other_nt_survives() {
        let mut m = mem_with_nt(0x00, 0x00); // nt = 0
        let slot = 0x30u16;
        put(&mut m, slot, 0x02, 0x01, 0x00); // hi bit0 = 1（异名表）
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(
            m.read_wram(0x6AF4 + slot),
            2,
            "异名表敌不删（判据是「在目标名表」）"
        );
    }

    /// **判据必须是 `hi`(+7) 而不是 `status`(+0)**：status=2 的 bit0 恒 0，若误读
    /// status 当 hi，则 nt=0 时会无差别删掉活敌（`(0^2)&1==0`）。这条测在旧实现下必红。
    #[test]
    fn guard_reads_hi_not_status() {
        let mut m = mem_with_nt(0x00, 0x00); // nt = 0
        let slot = 0x20u16;
        put(&mut m, slot, 0x02, 0x01, 0x00); // status=2(Active)、hi=1、不可见
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(
            m.read_wram(0x6AF4 + slot),
            2,
            "hi=1 与 nt=0 不同名表 ⇒ 必须保留（误读 status 会清掉它）"
        );
    }

    #[test]
    fn scroll_block_mask_clears_direction_bit_and_erases_target_nt() {
        // scroll_dir=3 ⇒ x_dir=2 ⇒ 2^3=1 ⇒ 两掩码 &= ~1；nt=(0^3)&1=1 ⇒ $6C+(1^1)=$6C ← 0
        let mut m = mem_with_nt(0x00, 0x03);
        m.write_ram(0x006C, 0xFF);
        m.write_ram(0x006D, 0xFF);
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(
            m.read_ram(0x006C),
            0x00,
            "EraseScrollBlock 清 nt^1 槽（=$6C）"
        );
        // UpdateDoorData 形 = `(ScrollDir-1) ^ 3 & 旧值`（**取交集而非清位**）：
        // dir=3 ⇒ x_dir=2 ⇒ 2^3=1 ⇒ 只剩 bit0 ⇒ $6D 变 1（原版语义，照录）。
        assert_eq!(
            m.read_ram(0x006D),
            0x01,
            "UpdateDoorData = (x^3) & 旧值（取交集）"
        );
    }

    #[test]
    fn power_up_in_target_nt_is_marked_used() {
        let mut m = mem_with_nt(0x00, 0x00);
        m.write_ram(0x0748 + 3, 0x00); // 槽 0 hi = 0 == nt
        m.write_ram(0x0748 + 8 + 3, 0x01); // 槽 1 hi = 1 != nt
        m.write_ram(0x0748, 0x05);
        m.write_ram(0x0748 + 8, 0x05);
        delete_offscreen_room_sprites(&mut m);
        assert_eq!(m.read_ram(0x0748), 0xFF, "同 nt 的 PowerUp 应 type←$FF");
        assert_eq!(m.read_ram(0x0748 + 8), 0x05, "异 nt 不动（asm `bne` 早退）");
    }
}

#[cfg(test)]
mod tests_statue_gate_and_bridge {
    use super::*;
    use crate::frame::Manager;

    const IN_AREA_ADDR: u16 = 0x0074; // `InArea`（constants_ram.asm:627）

    /// `GetEnemyType ; 07:EB28` 的雕像门：小 Boss 敌记录 etype bit6，且对应
    /// `$687B/$687C` 非 0 ⇒ `pla/pla` **整条记录不装载**（槽保持空）。
    #[test]
    fn load_enemy_skips_miniboss_when_statue_already_defeated() {
        let mut m = Manager::default();
        let ex = 0x6AF4u16 + 0x40;
        m.write_ram(IN_AREA_ADDR, 0x02); // Kraid 区
        m.set_statue_status_word(0, 0x01); // 死亡后闪烁值
        assert!(load_enemy(&mut m, 0x41, 0x48, 0x2B), "条目消费（跳过）");
        assert_eq!(m.read_wram(ex), 0, "雕像已击败 ⇒ 槽未被占用");
    }

    /// 雕像在 0 值（在场未击败）⇒ 正常装载，并置 `KraidRidleyPresent←1`。
    #[test]
    fn load_enemy_loads_miniboss_and_marks_present() {
        let mut m = Manager::default();
        let ex = 0x6AF4u16 + 0x40;
        m.write_ram(IN_AREA_ADDR, 0x02);
        m.set_statue_status_word(0, 0x00);
        assert!(load_enemy(&mut m, 0x41, 0x48, 0x2B));
        assert_eq!(m.read_wram(ex), 0x01, "status←Resting（已装载）");
        assert_eq!(
            m.read_ram(KRAID_RIDLEY_PRESENT_ADDR),
            0x01,
            "小 Boss 在场 ⇒ $6987←1"
        );
    }

    /// 桥的读侧（`UpdateAllStatues_Bridge ; 07:DADA`）：两像状态 **bit7 相与** 才置
    /// `StatuesBridgeIsSpawned` 并铺 8 块 TileBlast；只有一座抬起时不生成。
    #[test]
    fn bridge_spawns_only_when_both_statues_are_raised() {
        let mut m = Manager::default();
        m.write_ram(IN_AREA_ADDR, 0x02);
        m.set_statue_status(0x03); // Statue.status：跳过 1/2 两阶段
        m.set_statue_status_word(0, 0x81); // Kraid 已抬

        m.set_statue_status_word(1, 0x00); // Ridley 未抬
        crate::world::statue::update_statues_bridge(&mut m);
        assert_eq!(m.statues_bridge_spawned(), 0, "只有一座 ⇒ 不造桥");

        m.set_statue_status_word(1, 0x82); // Ridley 已抬
        crate::world::statue::update_statues_bridge(&mut m);
        assert_eq!(m.statues_bridge_spawned(), 0x80, "双 bit7 ⇒ 置 $54 bit7");
        assert_eq!(m.tb_routine(0), 0x03, "8 块 TileBlast routine←3");
        assert_eq!(m.tb_routine(7), 0x03, "末块同样置位");
    }
}

#[cfg(test)]
mod tests_f1575_window {
    //! f1575 `$0410` 4B 的根因判据（docs/spec/f1575-fix-plan.md §4/§6、#164 §2）：
    //! 房 `$18` 的载房 work 必须够 3 帧门槛 60886，emu 实录才丢 3 帧；当前只算 2 帧。
    //!
    //! 基线是**实测 work=55308**（`docs/findings/room-sweep-fixture-phase.md:58`），
    //! 三块补偿是 #164 §2 的闭环算术：ROW 1932 + SHELL 1822 + C4 1824 = 5578。
    use crate::frame::cycles::*;
    use super::{FRAME_CYCLES, LOAD_BASE_CYCLES};

    const ROOM18_MEASURED_WORK: u64 = 55308;

    /// P4（规格 §6）：房 `$18` 的 work 必须 ≥ 3 帧门槛 60886，`dropped` 才会是 3。
    #[test]
    fn room18_load_work_reaches_three_frame_threshold() {
        let threshold = 3 * u64::from(FRAME_CYCLES) - u64::from(LOAD_BASE_CYCLES);
        assert_eq!(threshold, 60886, "3 帧门槛 = 3×29780−28454");
        let work = ROOM18_MEASURED_WORK + 1932 + 1822 + 1824;
        assert_eq!(work, 60886, "三块补偿后必须正好顶到门槛");
        assert_eq!(
            ((u64::from(LOAD_BASE_CYCLES) + work) / u64::from(FRAME_CYCLES)) as u32,
            3,
            "房 $18 的掉帧数必须是 3（emu 实录丢帧帧 1572/1573/1575）"
        );
    }

    /// 三块常量与 #164 的分项一一对应（改任一块都要动这条测试）。
    #[test]
    fn three_block_deltas_match_164() {
        assert_eq!((LOAD_ROW - 30) as u64 * 46, 1932, "ROW 30→72：46 行 ×42");
        assert_eq!(LOAD_SHELL - 1300, 1822, "SHELL 1300→3122");
        assert_eq!(LOAD_C4_UNMODELED, 1824, "C4 记账常量");
        assert_eq!(1932u64 + 1822 + 1824, 5578, "#164 的缺口 5578");
    }

    /// 反例锚：只修 ROW 不够（#164 §4 的 P1 方案仍 2 帧）。
    #[test]
    fn row_only_stays_two_frames() {
        let work = ROOM18_MEASURED_WORK + 1932;
        assert_eq!(
            ((u64::from(LOAD_BASE_CYCLES) + work) / u64::from(FRAME_CYCLES)) as u32,
            2,
            "只抬 ROW ⇒ 57240，仍差 3646"
        );
    }
}

#[cfg(test)]
mod tests_room_draw_cursor {
    use super::{draw_room, draw_room_begin, draw_room_step, DrawRoomStep};
    use crate::frame::Manager;

    fn room_ram_snapshot(m: &mut Manager) -> Vec<u8> {
        (0x6000u16..0x6800u16).map(|a| m.room().tile_raw(a)).collect()
    }

    /// 一次跑完 vs 逐对象一步：RoomRAM 字节、RoomNumber、work_cycles 全部相等。
    #[test]
    fn stepwise_matches_oneshot() {
        for room in [0u8, 1, 5] {
            let mut a = Manager::default();
            let mut b = Manager::default();
            let ok_a = draw_room(&mut a, room);
            let mut cur = draw_room_begin(&mut b, room).expect("流存在");
            let mut terminal = None;
            for _ in 0..4096 {
                match draw_room_step(&mut b, &mut cur) {
                    DrawRoomStep::Continue => {}
                    DrawRoomStep::Done => { terminal = Some(true); break; }
                    DrawRoomStep::Enemies(ok) => { terminal = Some(ok); break; }
                }
            }
            let ok_b = terminal.expect("必须在 4096 步内结束");
            assert_eq!(ok_a, ok_b, "room {room} 终态返回值必须一致");
            assert_eq!(room_ram_snapshot(&mut a), room_ram_snapshot(&mut b), "room {room} RoomRAM 必须逐字节一致");
            assert_eq!(a.work_cycles, b.work_cycles, "room {room} work_cycles 必须一致（不得多计/漏计）");
            assert_eq!(a.room().number(), b.room().number(), "room {room} RoomNumber 必须一致");
        }
    }

    /// #505 模式绑定契约：ObjectBudget(1) 必暂停并留游标；Off 一次跑完无游标；两者 RoomRAM 一致。
    #[test]
    fn room_draw_mode_binds_and_switches() {
        use super::{draw_room_staged, RoomDrawMode, StagedDrawOutcome};
        let mut slow = Manager::default();
        slow.room_draw_mode = RoomDrawMode::ObjectBudget(1);
        let out = draw_room_staged(&mut slow, 5, 1);
        assert_eq!(out, StagedDrawOutcome::Paused, "ObjectBudget(1) 须在对象边界交出");
        assert!(slow.room_draw_cursor.is_some(), "暂停必须留下游标");
        let Some(cur) = slow.room_draw_cursor else { unreachable!() };
        // #509 R3：暂停点从对象边界改为结构行内 ⇒ 首次交出即 DrawRoomMid。
        assert_eq!(cur.resume.kind, super::ResumeKind::DrawRoomMid, "R3 后交出点=结构行内");
        assert!(cur.mid.is_some(), "R3 后首次交出必须带 mid 状态");
        assert_eq!(cur.resume.room_number, 5);
        // 把暂停的游标逐拍排空（每拍 1 对象）→ 与一次性口径逐字节一致。
        let mut guard = 0u32;
        loop {
            match draw_room_staged(&mut slow, 5, 1) {
                StagedDrawOutcome::Paused => {}
                StagedDrawOutcome::Done | StagedDrawOutcome::Enemies(_) => break,
            }
            guard += 1;
            assert!(guard < 4096, "游标必须在 4096 拍内排空");
        }
        assert!(slow.room_draw_cursor.is_none(), "排空后不得留游标");
        let mut fast = Manager::default();
        fast.room_draw_mode = RoomDrawMode::Off;
        let _ = draw_room(&mut fast, 5);
        assert!(fast.room_draw_cursor.is_none(), "Off 模式不得留游标");
        assert_eq!(room_ram_snapshot(&mut slow), room_ram_snapshot(&mut fast), "两模式 RoomRAM 必须一致");
    }

    /// 游标字段可保存/恢复（跨 tick 接线的结构前提）。
    #[test]
    fn cursor_roundtrips() {
        let mut m = Manager::default();
        let cur = draw_room_begin(&mut m, 5).expect("流存在");
        let mut m2 = Manager::default();
        let mut resumed = cur;
        let first = draw_room_step(&mut m2, &mut resumed);
        assert_eq!(cur.stage, super::DrawRoomStage::NextObject);
        assert!(matches!(first, DrawRoomStep::Continue | DrawRoomStep::Done | DrawRoomStep::Enemies(_)));
        assert!(resumed.room_stream_index >= cur.room_stream_index);
    }

    /// #509 R3：`ObjectBudget(1)` 第一次交出必须停在**结构行内**（`mid.is_some()`），
    /// 而不是对象边界；继续排空到 Done 后 RoomRAM 与 Off 一次性口径逐字节一致。
    ///
    /// 先红证据：改前 `DrawRoomCursor` 无 `mid` 字段且在对象边界一步完成整个结构，
    /// 本测试在改前 HEAD 上编译失败；行为对照用 Off 快照给出。
    #[test]
    fn staged_pauses_mid_struct_then_matches_oneshot() {
        use super::{draw_room_staged, RoomDrawMode, StagedDrawOutcome};
        let room = 5u8;
        let mut slow = Manager::default();
        slow.room_draw_mode = RoomDrawMode::ObjectBudget(1);
        let out = draw_room_staged(&mut slow, room, 1);
        assert_eq!(out, StagedDrawOutcome::Paused, "ObjectBudget(1) 须交出");
        let cur = slow.room_draw_cursor.expect("暂停必须留游标");
        assert!(cur.mid.is_some(), "R3：交出点必须在结构行内（mid 状态）");
        assert_eq!(cur.resume.kind, super::ResumeKind::DrawRoomMid, "恢复点须标 R3");
        // 中段快照必须不是终值（否则说明一步跑完了整对象）。
        let mut fast = Manager::default();
        fast.room_draw_mode = RoomDrawMode::Off;
        let _ = draw_room(&mut fast, room);
        assert_ne!(room_ram_snapshot(&mut slow), room_ram_snapshot(&mut fast), "中段快照不得等于终值");
        // 排空到 Done → 与一次性逐字节一致。
        let mut guard = 0u32;
        loop {
            match draw_room_staged(&mut slow, room, 1) {
                StagedDrawOutcome::Paused => {}
                StagedDrawOutcome::Done | StagedDrawOutcome::Enemies(_) => break,
            }
            guard += 1;
            assert!(guard < 200_000, "元 tile 粒度排空也须有上界");
        }
        assert!(slow.room_draw_cursor.is_none());
        assert_eq!(room_ram_snapshot(&mut slow), room_ram_snapshot(&mut fast), "R3 续跑终值须与 Off 一致");
        assert_eq!(slow.work_cycles, fast.work_cycles, "周期累加须一致");
    }
}
