//! 相机滚动行为：`ScrollLeft ; 07:E69E` / `ScrollRight ; 07:E6D2` / `ScrollUp ; 07:E4F1` /
//! `ScrollDown ; 07:E519` 与名表流式装载（列/行 kick）。
//!
//! 这些函数原本住在 `samus/physics.rs`——它们与萨姆斯只有一处耦合（由碰撞结果触发），
//! 语义上属于相机：唯一允许写 `SCROLL_*` / `MAP_POS_*` / 名表的一方。

use crate::frame::Manager;
use crate::ram_map;

/// `SCRN_VY` = 240（一屏高）。asm 宏值见 `constants.asm`（`SCRN_VY = $F0`）。
const SCRN_VY: u8 = 240;

/// CheckUpdateNameTable（**asm 内容锚** `CheckUpdateNameTable: ; 07:E54A`）：
/// ①`jsr SetupRoom`（**邻房装载**——RoomNumber≠FF（任务未竟）⇒出；多帧装载径）②横滚
/// 列流送门（`ScrollX&7==阈值`（右 0/左 7））③EndOfRoomHorizontal（`ScrollDir==
/// TempScrollDir($4A)` 防重流）④UpdateNameTable（E590）：列流送——tile index=
/// (ScrollX&0xF8)/8；源=RoomRAM 缓冲（$6000/$6400 按名表位（EB85：PPUCTRL^ScrollDir））/
/// 目标=PPU 名表（$2000/$2C00——PPUAddrs 表 E560）；30 块竖写（控制位 $1E|$80）。
/// 【V2-lite】流送直写 PPU 面（金径=VRAMStructBuffer+NMI 刷（WritePPUByte $C36B）——
/// 行级等价；缓冲面 $07A0+ 的 L3 对拍差异随 V2 收敛）。
/// R1 恢复点门（#505 / #501 §0.3）：`CheckUpdateNameTable 07:E54A` 入口。
///
/// 语义：本拍若已在 DrawRoom 里交出（`draw_interrupted`），本拍不再重跑名表核，
/// 只记 resume；下一拍进入时清记录并继续跑 `E54A..E549` 的剩余体。
/// 默认 `Off` 模式不生效（TAS/金值基线不变）。
pub(crate) fn name_table_r1_gate(mem: &mut Manager) -> bool {
    use crate::world::room_draw::RoomDrawMode;
    if mem.room_draw_mode == RoomDrawMode::Off {
        return false;
    }
    if mem.check_name_table_resume {
        mem.check_name_table_resume = false;
        return false; // 恢复拍：放行，继续跑 E54A 余下体
    }
    if mem.draw_interrupted {
        mem.check_name_table_resume = true;
        return true; // 暂停拍：本拍不跑名表核
    }
    false
}

pub(crate) fn check_update_name_table(mem: &mut Manager) {
    // ①邻房装载（E54A 首件——ScrollRight/Left 每像素调；多帧（RoomNumber 任务机））
    // 【载房窗 bog（2026-10-31 重考定谳）】ScrollRight/Left 的 ScrollX==0 特殊径（asm
    // E6E4-E6EA：inc MapPosX+GetRoomNum）⇒ RoomNumber←新地图格房号 ⇒ 本调用 setup_room
    // **全房重载**（InitTables+DrawRoom+EnemyLoop×LoadEnemy+EndOfRoom+kick）——emu 实测
    // 每次载房=2 bogged 窗（crawlprobe f916-917 FC 冻 132（0x84→f918=0x85 单 inc）/
    // TD 冻 9；goal-r22 注 f1064-1065 同族第二窗）。「逐列写 bog」归因已证伪摘除
    // （本文件 2026-10-28 更正注），载房窗归因正确但当时未落门。NMIStatus=1⇒NMI 内块跳
    // （asm prg7:251）。FC 不走 iter_span_fc（滚动迭代=普通游戏迭代——main_loop_iter 尾
    // inc 即该迭代唯一一次；emu 实录 f915=132→f918=133→f919=134 每 iteration 单 inc；
    // span_fc 只适用于工作拍 FC 被冻结的 title 臂形——双加=+1 相位差根因，f918 实录）。
    if name_table_r1_gate(mem) {
        return;
    }
    let rn = mem.room_number();
    // 【多帧载房任务机（2026-11-19 A-lite）】`RoomNumber` 在冻结窗内保持**要载的房号**
    // （emu 帧边界实录），所以「这是不是一次载房请求」不能只看 `RoomNumber < $F0`——
    // 必须叠加任务机相位，否则窗内每个像素都会重触发整房装载。
    //
    // 判据（对抗复核 P1 修正）：**请求新 = 房号 < $F0 且（任务机空闲 或 房号 != 在装房号）**。
    // · 窗内（相位 1）：同一房号 ⇒ 不是新请求 ⇒ 连 `setup_room` 都不调（否则重装一遍）。
    // · 尾段（相位 2）：`RoomNumber` 是游标 $F0..$FE ⇒ 不满足 < $F0 ⇒ 不调；尾段由
    //   `room_load_gate_step` 独占驱动（避免「主循环 + 门步」双驱动的步进耦合）。
    // · 尾段期间真来了新请求（`GetRoomNum ; 07:E808` 重写 `$5A`／门传送／电梯）⇒ 房号
    //   与在装房号不同 ⇒ 按新请求处理并**抢占**旧任务（旧任务的掉帧窗作废——emu 侧这次
    //   装载同样会重新冻结，故不丢相位）。
    let is_load = crate::world::room_load::is_new_load_request(mem, rn);
    if is_load {
        mem.work_cycles = 0; // 周期累加起点（载房工作量——room.rs LOAD_* 模型）
        mem.room_load_phase = 0; // 抢占旧任务：让 setup_room 走完整装载径
        crate::frame::room_pause::record(crate::frame::room_pause::LoadKind::Full);
        crate::frame::tick::setup_room(mem);
        // 开窗：`draw_room` 尾巴的 `EndOfRoom ; 07:EAF4` 把 RoomNumber 置了 $F0，但 emu 在整个
        // 冻结窗里保持**房号**（room8：f900–f903 恒 8）⇒ 这里改回房号，$F0 留到窗末。
        crate::world::room_load::begin_room_load_window(mem, rn);
        mem.set_room_number(rn);
        // 【#27 原型】对象环中途抬起的载房 ⇒ 中止本帧剩余绘制并保留精灵页游标。
        if mem.in_update_world && mem.in_samus_update {
            mem.draw_interrupted = true;
        }
    } else if mem.room_load_phase != 1 {
        // 空闲，或尾段（相位 2）：ROM 每次滚动调用都 `jsr SetupRoom`(07:E54A 首件)——尾段
        // `RoomNumber >= $F0` 时 `setup_room` 正是 `AttribTableWrite ; 07:EA13` 的一步。
        // 冻结窗（相位 1）不调（窗内像素不重触发装载）。
        crate::frame::room_pause::record(crate::frame::room_pause::LoadKind::ScrollTail);
        crate::frame::tick::setup_room(mem);
    }
    if is_load {
        // 【缝会计卡·掉帧窗模型（2026-11-05——findings/morphball-trajectory-root.md
        // §12）】旧形硬编码 2——emu 实测随工作量变（room23（504 tile）=2 / room8
        // （1024 tile）=3——morphball 812/1344 双窗实录；「每次载房=2」系 crawlprobe
        // 2 例校准的以偏概全（2026-11-05 证伪更正））。机制=工作超帧跨 NMI 数：
        // dropped=floor((基底+载房工作周期)/29780)（常量=asm 6502 逐条计数——
        // room.rs LOAD_* 注）。行为后果=消费端输入相位（同 FC 迭代喂 joy[label]——
        // 窗长差 1 ⇒转脚帧 accel 滞 1 帧（goal-轮134 下游链））。
        // 【防御性下界 1（2026-11-19 复核 P3 校正理由）】`LOAD_BASE_CYCLES=29000 <
        // FRAME_CYCLES=29780` 时公式**可能**得 0，但按现有周期常量**不可达**：
        // `setup_room` 至少累加 `LOAD_INIT=9262` + `LOAD_SHELL=1300` = 10562 > 780（得 0 所需的
        // work 上界）⇒ 真实载房 `dropped >= 1`，与本处 `.max(1)` 无关。
        // 保留 `.max(1)` 只为把「0 ⇒ 窗同拍关闭、尾段整体提前一帧」这类症状挡在定义域外
        // （Mesen 三房实录 room 0/23/8 冻结帧数最小也是 1）。
        let dropped = ((crate::world::room_draw::LOAD_BASE_CYCLES + mem.work_cycles)
            / crate::world::room_draw::FRAME_CYCLES)
            .max(1);
        // 【case-002 归因卡·临时探针（2026-11-05）】载房工作量+计数实测。
        // #526：完整装载若已按 ROM 表在 `setup_room` 末尾冻结（iter_wait），这里不再叠加
        // iter_bogged 的周期估算，避免双重冻结（#519 morphball 整窗 -1 拍）。
        mem.iter_bogged(dropped.min(255) as u8);
        // 【f673 载房超帧卡（2026-11-19）】本帧被载房窗吞掉：asm 的像素写点
        // （`Lx180: ; 07:E65E` / `inc Samus.x ; go right` = `07:E692`）在 `jsr ScrollLeft`
        // **之后**，故该写必然落到装载窗结束那一帧（emu 探针 f673 DECx=0、f674/f675 纯
        // lag、f676 DECx=1 落地）。标位由 `move_samus_left/right` 消费（挂起 1 px），
        // 由 `Engine::end_of_tick_gate` 门队列排空那一拍兑现。
        mem.samus().set_load_consumed_frame(true);
    }
    if mem.room_number().wrapping_add(1) != 0 {
        return; // RoomNumber≠FF：装载任务未竟
    }
    let dir = mem.scroll_dir();
    if dir & 2 == 0 {
        // 竖滚径（CheckUpdateNameTableVertical ; 07:E571 → EndOfRoomVertical $E57C）
        // 阈值表 `CheckUpdateNameTableVertical_ScrollYThresholds ; 07:E55E` = `07 00`
        // （ScrollDir 0=向上⇒7 / 1=向下⇒0）。
        let threshold: u8 = if dir == 1 { 0 } else { 7 };
        if mem.scroll_y() & 0x07 != threshold {
            return;
        }
        if dir != mem.temp_scroll_dir() {
            return; // TempScrollDir 防重流
        }
        stream_row_kick(mem);
        return;
    }
    let threshold: u8 = if dir == 3 { 0 } else { 7 };
    if mem.scroll_x() & 0x07 != threshold {
        return;
    }
    if dir != mem.temp_scroll_dir() {
        return; // TempScrollDir 防重流
    }
    // ④列流送（E590——30 块竖写：PPU inc=32）——共用核（stream_column_kick）
    stream_column_kick(mem);
}

/// 列写核（EndOfRoomHorizontal（$E70C）/CheckUpdateNameTableHorizontal 共用径
/// （audit（scroll-column-streaming.md §1）））：Temp00=(ScrollX&0xF8)/8（列 idx）；
/// GetNameAddrs（GetNT=(PPUCTRL^ScrollDir)&1→PPU $20/$2C+RoomRAM $60/$64）；
/// 30 行竖写（dst+idx+row*32（PPU inc=32 形））。
pub fn stream_column_kick(mem: &mut Manager) {
    mem.frame_streamed = true; // 每帧工作量计费 V1：本拍含流送列写
                               // 【证伪更正（2026-10-28）】goal-r22「列写=PPU 重活⇒NMI bogged 2 帧」=**误归因**
                               // ——emu 实测 f916-917/f1064-1065 各停 2 帧=**载房窗 bog**（GetRoomNum 越界载房
                               // （more_init 序列 [1,0,0,1] 已模））非逐列写 bog。逐列写 bog⇒移动相移：
                               // L4 实证（摘除前后）：f950 18574→1134px（回基线）/l380 8645→1105px。**已永久移除**。
                               // 【asm 正源】VRAMStructWrite 入口复位地址锁存（$2002 读（render.rs reset_addr_latch
                               // 注））——防 2006 对相位错位（列写落错址根因面）。
    mem.render.reset_addr_latch();
    let dir = mem.scroll_dir();
    let idx = (mem.scroll_x() & 0xF8) >> 3;
    let y = (mem.ctrl_shadow() ^ dir) & 1; // GetNameTableAtScrollDir（EB85）
    let src = 0x6000u16 + (y as u16) * 0x400; // RoomRAMAddrs（E562）
    let dst = if y == 0 { 0x2000u16 } else { 0x2C00 }; // PPUAddrs（E560）
    for row in 0..30u16 {
        let addr = dst + idx as u16 + row * 32;
        let v = mem.read_wram(src + idx as u16 + row * 32);
        mem.write_io(0x2006, (addr >> 8) as u8);
        mem.write_io(0x2006, (addr & 0xFF) as u8);
        mem.write_io(0x2007, v);
    }
}

/// 行写核（`EndOfRoomVertical ; 07:E57C` → `UpdateNameTable ; 07:E590` 的竖滚分支）：
/// `Temp00 = (ScrollY & $F8) << 2`（= 行号×32，RoomRAM/PPU 同偏移）；`GetNameAddrs`
/// 给 NT 高低字节；control byte = `@controlBitsTable[ScrollDir>>1]` = **$20**
/// （PPU inc=1、长度 32）⇒ 竖滚一次写**一整行 32 字节线性**（与横滚的 30 行竖写对偶）。
pub fn stream_row_kick(mem: &mut Manager) {
    mem.frame_streamed = true; // 每帧工作量计费 V1：本拍含流送行写
    mem.render.reset_addr_latch();
    let dir = mem.scroll_dir();
    let off = ((mem.scroll_y() & 0xF8) as u16) << 2;
    let y = (mem.ctrl_shadow() ^ dir) & 1; // GetNameAddrs（$E564 经 GetNameTableAtScrollDir）
    let src = 0x6000u16 + (y as u16) * 0x400 + off;
    let dst = if y == 0 { 0x2000u16 } else { 0x2C00 } + off;
    for i in 0..32u16 {
        let v = mem.read_wram(src + i);
        let a = dst + i;
        mem.write_io(0x2006, (a >> 8) as u8);
        mem.write_io(0x2006, (a & 0xFF) as u8);
        mem.write_io(0x2007, v);
    }
}

/// GetRoomNum 横滚门（asm E720——门检+图格查房已并入 get_room_num 单径）。返回
/// true=可滚（asm carry 反形）。
pub(crate) fn scroll_block_gate(mem: &mut Manager) -> bool {
    crate::frame::tick::get_room_num(mem)
}

/// ScrollLeft（**asm 内容锚** `ScrollLeft: ; 07:E6A7`）：滚屏 1px。返回 carry
/// （true=滚动成功——屏内 x 不动；false=不能滚）。
pub(crate) fn scroll_left(mem: &mut Manager) -> bool {
    let dir = mem.camera().dir();
    if dir != crate::world::camera::dir::LEFT {
        if dir != crate::world::camera::dir::RIGHT {
            return false; // 竖滚不能横滚（@cantScroll sec）
        }
        mem.camera().set_dir(crate::world::camera::dir::LEFT); // dec ScrollDir（3→2=左）
        if mem.camera().scroll_x() != 0 {
            let mx = mem.camera().map_x().wrapping_sub(1);
            mem.camera().set_map_x(mx);
        }
    }
    if mem.camera().scroll_x() == 0 {
        let mx = mem.camera().map_x().wrapping_sub(1);
        mem.camera().set_map_x(mx);
        if !scroll_block_gate(mem) {
            // @atLeftBound：MapPosX 复位（inc）——CF=1 不能滚
            let mx = mem.camera().map_x().wrapping_add(1);
            mem.camera().set_map_x(mx);
            return false;
        }
        toggle_name_table(mem);
    }
    let sx = mem.camera().scroll_x().wrapping_sub(1);
    mem.camera().set_scroll_x(sx);
    check_update_name_table(mem);
    true
}

/// ScrollRight（**asm 内容锚** `ScrollRight: ; 07:E6D2`）：滚屏 1px。返回 carry。
/// 【goal-轮47 asm 理解（用户令：问题定位优先读 refs/m1disasm）】E6D2 全径语义：
/// ScrollDir 2=左/3=右（cmp #$03 beq 续/`cmp #$02 bne` 竖滚禁横+inc ScrollDir 转向）
/// +ScrollX==0 特殊径（inc MapPosX/GetRoomNum CF=1⇒界（dec MapPosX/sec））+inc ScrollX
/// +0 环绕⇒ToggleNameTable+CheckUpdateNameTable——**MapPosX/名表切/界判定三联动**。
pub(crate) fn scroll_right(mem: &mut Manager) -> bool {
    let dir = mem.camera().dir();
    if dir != crate::world::camera::dir::RIGHT {
        if dir != crate::world::camera::dir::LEFT {
            return false; // 竖滚不能横滚
        }
        mem.camera().set_dir(crate::world::camera::dir::RIGHT); // inc ScrollDir（2→3=右）
        if mem.camera().scroll_x() != 0 {
            let mx = mem.camera().map_x().wrapping_add(1);
            mem.camera().set_map_x(mx);
        }
    }
    if mem.camera().scroll_x() == 0 {
        let mx = mem.camera().map_x().wrapping_add(1);
        mem.camera().set_map_x(mx);
        if !scroll_block_gate(mem) {
            // @atRightBound：MapPosX 复位（dec）——CF=1 不能滚
            let mx = mem.camera().map_x().wrapping_sub(1);
            mem.camera().set_map_x(mx);
            return false;
        }
    }
    let sx = mem.camera().scroll_x().wrapping_add(1);
    mem.camera().set_scroll_x(sx);
    if sx == 0 {
        toggle_name_table(mem); // inc 溢出（FF→00）⇒名表换
    }
    check_update_name_table(mem);
    true
}

pub(crate) fn scroll_up(mem: &mut Manager) -> bool {
    let dir = mem.scroll_dir();
    if dir != 0 {
        if dir != 1 {
            return false; // 横滚不能竖滚（@cantScroll）
        }
        mem.set_scroll_dir(0);
        if mem.scroll_y() != 0 {
            {
                let y = mem.map_pos_y();
                mem.set_map_pos_y(y.wrapping_sub(1));
            }
        }
    }
    let mut x = mem.scroll_y();
    if x == 0 {
        {
            let y = mem.map_pos_y();
            mem.set_map_pos_y(y.wrapping_sub(1));
        }
        if !scroll_block_gate(mem) {
            // @atTopBound：上界（GetRoomNum CF=1）——MapPosY 复位
            {
                let y = mem.map_pos_y();
                mem.set_map_pos_y(y.wrapping_add(1));
            }
            return false;
        }
        toggle_name_table(mem);
        x = SCRN_VY;
    }
    x = x.wrapping_sub(1);
    // ScrollVertically_Merge
    mem.set_scroll_y(x);
    check_update_name_table(mem);
    true
}

/// ScrollDown（**asm 内容锚** `ScrollDown: ; 07:E519`——prg7:7549-7556）：竖滚 1px 向下。
///
/// ```text
/// ldx ScrollDir / dex / beq @currentlyScrollingDown  ; 1=正在向下
///   bpl cantScroll                                    ; 2/3=横滚⇒禁
///   inc ScrollDir              ; 0（向上）⇒1
///   lda ScrollY / beq @currentlyScrollingDown
///   inc MapPosY
/// @currentlyScrollingDown:
///   lda ScrollY / bne @noNewRoom
///     inc MapPosY / jsr GetRoomNum / bcs atBottomBound
/// @noNewRoom:
///   ldx ScrollY / cpx #SCRN_VY-1 / bne @noNameTableSwitch
///     jsr ToggleNameTable / ldx #$FF
/// @noNameTableSwitch: inx / ScrollVertically_Merge: stx ScrollY
/// ```
pub(crate) fn scroll_down(mem: &mut Manager) -> bool {
    let dir = mem.scroll_dir();
    if dir != 1 {
        if dir != 0 {
            return false; // 横滚（2/3）不能竖滚（dex 后 bpl ⇒ cantScroll）
        }
        mem.set_scroll_dir(1);
        if mem.scroll_y() != 0 {
            {
                let y = mem.map_pos_y();
                mem.set_map_pos_y(y.wrapping_add(1));
            }
        }
    }
    if mem.scroll_y() == 0 {
        {
            let y = mem.map_pos_y();
            mem.set_map_pos_y(y.wrapping_add(1));
        }
        if !scroll_block_gate(mem) {
            // atBottomBound：下界——MapPosY 复位
            {
                let y = mem.map_pos_y();
                mem.set_map_pos_y(y.wrapping_sub(1));
            }
            return false;
        }
    }
    let mut x = mem.scroll_y();
    if x == SCRN_VY - 1 {
        toggle_name_table(mem);
        x = 0xFF;
    }
    x = x.wrapping_add(1);
    mem.set_scroll_y(x);
    check_update_name_table(mem);
    true
}

/// ToggleNameTable（**asm 内容锚** `ToggleNameTable: ; 07:E9B7`）：PPUCTRL_ZP^=3。
pub(crate) fn toggle_name_table(mem: &mut Manager) {
    let ff = mem.ctrl_shadow() ^ 0x03;
    mem.set_ctrl_shadow(ff);
}

#[cfg(test)]
mod tests_505_name_table_resume {
    use super::*;
    use crate::frame::Manager;
    use crate::world::room_draw::RoomDrawMode;

    #[test]
    fn r1_gate_pauses_once_then_resumes_only_in_mode() {
        let mut m = Manager::default();
        m.room_draw_mode = RoomDrawMode::ObjectBudget(1);
        m.draw_interrupted = true;
        assert!(name_table_r1_gate(&mut m), "interrupted 拍必须暂停并记 resume");
        assert!(m.check_name_table_resume);
        assert!(!name_table_r1_gate(&mut m), "恢复拍必须放行");
        assert!(!m.check_name_table_resume, "恢复拍必须清记录");
        m.draw_interrupted = false;
        assert!(!name_table_r1_gate(&mut m), "无中断时不得暂停");
        m.room_draw_mode = RoomDrawMode::Off;
        m.draw_interrupted = true;
        assert!(!name_table_r1_gate(&mut m), "Off 模式不得改变口径");
    }
}

#[cfg(test)]
mod accessor_476_checks {
    use super::*;
    use crate::frame::Manager;

    /// 负例判据（#515 / #514 §5.3）：`set_map_pos_y` 只写 `$4F`，不得连带改 `$50`。
    /// 若把实现误换成 `set_map_pos(x, v)`（先写 `$0050` 再写 `$004F`），本测试红。
    #[test]
    fn set_map_pos_y_does_not_touch_map_pos_x() {
        let mut m = Manager::default();
        m.set_map_pos(0xAB, 0xCD);
        assert_eq!(m.map_pos(), (0xAB, 0xCD));

        m.set_map_pos_y(0x22);

        assert_eq!(m.map_pos_y(), 0x22, "MapPosY 必须被写入");
        assert_eq!(
            m.map_pos().0,
            0xAB,
            "MapPosX($0050) 必须保持不变（set_map_pos_y 只写 Y）"
        );
        assert_eq!(m.map_pos(), (0xAB, 0x22));
    }

    /// 字段互换负例：`map_pos_y()` 必须读 `$4F`，不能读成 `$50`。
    /// 若访问器误用 MAP_POS_X，本测试红。
    #[test]
    fn map_pos_y_reads_4f_not_50() {
        let mut m = Manager::default();
        m.set_map_pos(0xAB, 0x22);
        assert_eq!(m.map_pos_y(), 0x22, "map_pos_y() 必须读 $4F(MapPosY)");
        assert_ne!(m.map_pos_y(), m.map_pos().0, "$4F 与 $50 是不同字节");
    }

    /// 读改写守卫：走 `scroll_up` 的 MapPosY 递减路径时，`$50` 也不得被连带写。
    #[test]
    fn scroll_up_pair_keeps_map_pos_x() {
        let mut m = Manager::default();
        m.set_map_pos(0x33, 0x44);
        m.set_scroll_y(0x00);
        let _ = scroll_up(&mut m);
        assert_eq!(m.map_pos().0, 0x33, "scroll_up 的 Y 递减不得写 MapPosX");
    }
}
