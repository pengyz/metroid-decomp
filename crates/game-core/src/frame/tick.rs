//! 调度：主循环入口、主例程表分派、暂停/密码/死亡/换区、区域初始化、计时与音乐起播。
//!
//! 由 `frame/mainloop.rs` 原样搬出（纯搬移）。asm 根：`MainLoop ; 07:C0BC`、
//! `GoMainRoutine ; 07:C114`、`MainRoutinePtrTable 07:C141`、`UpdateTimer ; 07:C266`、
//! `IsEngineRunning ; 07:CA18`。

pub(crate) use crate::enemy::motion::*;
pub(crate) use crate::enemy::prep::*;
pub(crate) use crate::enemy::slot_cycle::*;
pub(crate) use crate::enemy::{anim_tick::*, crawler::*, framework::*, skree::*};
use crate::ram_map::{FRAME_COUNT, GAME_MODE, NMI_STATUS, RANDOM1, RANDOM2, TIMER1, TIMER_DELAY};
pub(crate) use crate::ui::hud::*;
pub(crate) use crate::weapon::projectile::*;
pub use crate::world::room_load::copy_area_pointers;
pub(crate) use crate::world::room_load::*;
pub(crate) use crate::world::update::*;

/// 主循环一迭代（C0BC 体；spin 唤醒已由本 tick NMI 完成）。
///
/// **迭代序门**（r14 复核 F3/F4 修订版——asm 内容锚）：主循环体四件
/// （RandomNumbers C000/CheckBankSwitch/UpdateTimer C266/inc FrameCount）=**每迭代恰好
/// 一次**；spin/等待段 CPU 自旋在 GoMainRoutine 内部 ⇒ 迭代未完成、四件全冻结
/// （O f3→f7 四帧窗口仅 1 次 UpdateTimer dec 实证）。
/// · 续段判定=入口 title_cursor>0 且**归属相位==当前相位**（F4：相位推进后残留的
///   孤儿 cursor=新相位首个真迭代——禁误门为续段）。
/// · 迭代收尾（inc FrameCount）在**步骤完成点**执行：游标归零 或 分发推进了相位
///   （孤儿游标=步骤边界）。
/// · regs.a 连续性：续段不跑 random_numbers（其写 regs.a）——分发臂继承段间 A 态（F3）。

/// MainRoutinePtrTable 烘焙（07:C141——10 项；表址自证）。
pub(crate) const MAIN_ROUTINE_PTR_TABLE: [u16; 10] = [
    0xC801, 0xC81D, 0xC8D1, 0xC92B, 0xC9A6, // AreaInit/MoreInit/SamusInit/GameEngine/PrepareGameOver
    0xC9B1, 0xC9C4, 0xC155, 0xC9D7, 0xC494, // PauseMode/GoPassword/IncrementRoutine/SamusIntro/WaitTimer
];

#[cfg(test)]
mod tests_pause_chain {
    use super::*;
    use crate::frame::memory::Manager;
    use crate::ram_map;

    /// `GoMainRoutine` START 开关：3↔5 双向 + `GamePaused ^= 1` + `PauseMusic`（$CB92=%10）
    /// ——A 级锚 `prg7_engine.asm:311-338`。
    #[test]
    fn start_toggles_between_engine_and_pause() {
        let mut m = Manager::default();
        m.set_main_routine(3);
        m.set_joy1_change(0x10); // START
        assert!(start_pause_toggle(&mut m), "3 + START 应切换");
        assert_eq!(m.main_routine(), 5, "GameEngine → PauseMode");
        assert_eq!(m.game_paused(), 1, "GamePaused ^= 1（0→1）");
        assert_eq!(
            m.read_ram(ram_map::SFX_NOISE_INIT) & 0x02,
            0x02,
            "PauseMusic 置 noise init bit1"
        );
    }

    #[test]
    fn start_unpauses_back_to_engine() {
        let mut m = Manager::default();
        m.set_main_routine(5);
        m.set_game_paused(1);
        m.set_joy1_change(0x10);
        assert!(start_pause_toggle(&mut m));
        assert_eq!(m.main_routine(), 3, "PauseMode → GameEngine");
        assert_eq!(m.game_paused(), 0, "GamePaused ^= 1（1→0）");
    }

    /// 对照（防空对照）：非 3/5 态必须忽略 START（asm `cmp #5 / bne @endIf_B`）。
    #[test]
    fn start_ignored_outside_engine_and_pause() {
        for mr in [0u8, 1, 2, 4, 8, 9] {
            let mut m = Manager::default();
            m.set_main_routine(mr);
            m.set_joy1_change(0x10);
            assert!(!start_pause_toggle(&mut m), "mr={mr} 不应被 START 改变");
            assert_eq!(m.main_routine(), mr);
            assert_eq!(m.read_ram(ram_map::SFX_NOISE_INIT), 0, "不得起 PauseMusic");
        }
        // 无 START 也不切
        let mut m = Manager::default();
        m.set_main_routine(3);
        m.set_joy1_change(0x00);
        assert!(!start_pause_toggle(&mut m));
        assert_eq!(m.main_routine(), 3);
    }

    /// PauseMode 成功退出：**2P 的 A+UP 同按** + `EndTimer+1==0` ⇒ `GamePaused←0` + `inc MainRoutine`
    /// （5→6 = GoPassword，**mr=6 的唯一产生点**）。A 级锚 `prg7_engine.asm:2139-2166`。
    #[test]
    fn pause_mode_exits_to_go_password() {
        let mut m = Manager::default();
        m.set_main_routine(5);
        m.set_game_paused(1);
        m.set_joy2_status_raw(0x88); // BUTTON_A|BUTTON_UP
        pause_mode(&mut m);
        assert_eq!(m.main_routine(), 6, "5 → 6（inc MainRoutine = GoPassword）");
        assert_eq!(m.game_paused(), 0, "sta GamePaused（A=0）");
    }

    /// 对照三态：只按 A / 只按 UP / 逃脱计时器活动 —— 都不得退出。
    #[test]
    fn pause_mode_blocked_when_gate_not_met() {
        for joy2 in [0x80u8, 0x08, 0x00] {
            let mut m = Manager::default();
            m.set_main_routine(5);
            m.set_joy2_status_raw(joy2);
            pause_mode(&mut m);
            assert_eq!(m.main_routine(), 5, "joy2={joy2:02X} 不应退出");
        }
        // 逃脱场景（EndTimer+1≠0）禁止退出
        let mut m = Manager::default();
        m.set_main_routine(5);
        m.set_joy2_status_raw(0x88);
        m.write_ram(ram_map::END_TIMER + 1, 1);
        pause_mode(&mut m);
        assert_eq!(m.main_routine(), 5, "逃脱场景中不能退出暂停");
    }

    /// GoPassword：`TitleRoutine←0x19` + `$24←1` + `SilenceMusic` + ScreenOff（三件 + 关屏）。
    #[test]
    fn go_password_switches_to_title_bank_for_display_password() {
        let mut m = Manager::default();
        m.set_main_routine(6);
        m.write_ram(0x00FE, 0x1E);
        go_password(&mut m);
        assert_eq!(m.title_routine(), 0x19, "TitleRoutine←_id_DisplayPassword");
        assert_eq!(m.read_ram(ram_map::BANK_SWITCH_PENDING), 0x01, "BankSwitchPending←1");
        assert_eq!(m.read_ram(ram_map::SFX_NOISE_INIT) & 0x01, 0x01, "SilenceMusic 置 bit0");
        assert_eq!(m.read_ram(0x00FE), 0x06, "ScreenOff（0x1E & ~0x18）");
        assert_eq!(m.render.ppumask, 0x06, "真 PPUMASK 同拍落地");
    }

    /// 端到端：3 + START → 5（暂停）→ 2P A+UP → 6 → 帧界换页 → GameMode=1 且 TitleRoutine=0x19。
    #[test]
    fn pause_to_password_is_reachable_end_to_end() {
        let mut m = Manager::default();
        m.set_main_routine(3);
        m.set_joy1_change(0x10);
        // 第一拍：START ⇒ 暂停（同帧分派 PauseMode；Joy2 未按 ⇒ 停在 5）
        game_main_routine(&mut m);
        assert_eq!(m.main_routine(), 5, "第一拍后应处暂停");
        // 第二拍：2P A+UP ⇒ GoPassword ⇒ 关屏 + 切页
        m.set_joy1_change(0);
        m.set_joy2_status_raw(0x88);
        game_main_routine(&mut m);
        assert_eq!(m.main_routine(), 6, "第二拍应进 GoPassword（PauseMode 的 inc 已生效）");
        // 第三拍：mr=6 才被分派（asm `PauseMode` 的 inc 在 JumpEngine 之后 ⇒ 新值下一帧才跑）
        game_main_routine(&mut m);
        assert_eq!(m.title_routine(), 0x19, "DisplayPassword 相位");
        // 帧界：消费 $24=1 ⇒ InitBank0 ⇒ GameMode←1（标题轴接管）
        crate::frame::boot::check_bank_switch(&mut m);
        assert_eq!(m.game_mode(), 1, "InitBank0 置 GameMode←1");
    }

    /// IncrementRoutine（$C155）= `inc MainRoutine / rts`。
    #[test]
    fn increment_routine_advances_one() {
        let mut m = Manager::default();
        m.set_main_routine(7);
        increment_routine(&mut m);
        assert_eq!(m.main_routine(), 8);
    }
}

#[cfg(test)]
mod tests_prepare_game_over {
    use super::*;
    use crate::frame::memory::Manager;
    use crate::ram_map;

    /// 死亡链端到端（state 机层，A 级 asm 锚）：
    /// `GameEngine` 置 `NextRoutine←4`（prg7:2074-2075 `ldx #$04/jmp SetTimer`）→
    /// `WaitTimer(mr=9)` 等 `Timer3` 尽 → `MainRoutine←4`（prg7:1224-1231）→
    /// `PrepareGameOver(4)` 三写（prg7:2124-2130）→ 帧界 `CheckBankSwitch` 消费 `$24=1`
    /// → `InitBank0`（`GameMode←1`）。
    /// 修前此链在 `mr=4` 处 `unported!("bank07:C9A6")` panic（审计 §6 件 #1）。
    #[test]
    fn death_chain_reaches_game_over_and_switches_to_title_bank() {
        let mut m = Manager::default();
        // 死亡前置：GameEngine 已 SetTimer(#$04, x=4) 且 Timer3 已尽（WaitTimer 待跑）
        m.set_main_routine(9); // WaitTimer
        m.set_timer3(0);
        m.write_ram(0x0020, 4); // NextRoutine←PrepareGameOver
        m.write_ram(0x00FE, 0x1E); // 屏亮态（ScreenOff 前）

        // 第一拍：WaitTimer 尽 ⇒ MainRoutine←NextRoutine(4)，且不得起乐（NextRoutine∈{4,6}）
        game_main_routine(&mut m);
        assert_eq!(m.main_routine(), 4, "WaitTimer 尽应置 PrepareGameOver");

        // 第二拍：PrepareGameOver 三写
        game_main_routine(&mut m);
        assert_eq!(m.title_routine(), 0x1C, "TitleRoutine←_id_GameOver");
        assert_eq!(
            m.read_ram(ram_map::BANK_SWITCH_PENDING),
            0x01,
            "BankSwitchPending←1（切标题页）"
        );
        assert_eq!(
            m.read_ram(0x00FE) & 0x18,
            0,
            "ScreenOff：PPUMASK_ZP 关 BG/OBJ（and #~$18）"
        );
        assert_eq!(m.render.ppumask & 0x18, 0, "WriteAndWait：真 PPUMASK 同拍落地");

        // 帧界：CheckBankSwitch 消费 $24=1 ⇒ InitBank0 ⇒ GameMode←1（标题轴接管）
        crate::frame::boot::check_bank_switch(&mut m);
        assert_eq!(m.read_ram(ram_map::BANK_SWITCH_PENDING), 0, "CheckBankSwitch 先清 $24");
        assert_eq!(m.game_mode(), 1, "InitBank0 置 GameMode←1");
    }

    /// `LC95F` 的分支址：asm 读 **`MotherBrainStatus ; $0098`**（`constants_ram.asm:708`），
    /// `cmp #$0A` 相等 ⇒ `inc MainRoutine`（立即 GameOver），否则 40 帧计时器。
    ///
    /// 旧形读 `$687B`（= KraidStatueStatus）——本测同时钉住两点：①`$0098=#$0A` 走立即
    /// 分支；②`$687B=#$0A` 不得影响分支（防再次用错址）。
    #[test]
    fn death_chain_branches_on_mother_brain_status_not_kraid_statue() {
        let mut m = Manager::default();
        m.set_main_routine(3);
        m.samus().set_status(crate::samus::state::SamusStatus::Dead2);
        m.samus().set_anim_delay(1);
        m.write_ram(ram_map::MOTHER_BRAIN_STATUS, 0x0A);
        m.write_ram(0x687B, 0x00); // 雕像状态与判据无关
        game_engine(&mut m);
        assert_eq!(m.main_routine(), 4, "MB 已死 ⇒ inc MainRoutine 直接到 PrepareGameOver");
        assert_eq!(m.read_ram(0x0020), 0, "不得写 NextRoutine（那条是 40 帧径）");

        // 反向：MB 未死但雕像状态是 $0A ⇒ 必须走 40 帧计时器那条
        let mut n = Manager::default();
        n.set_main_routine(3);
        n.samus().set_status(crate::samus::state::SamusStatus::Dead2);
        n.samus().set_anim_delay(1);
        n.write_ram(ram_map::MOTHER_BRAIN_STATUS, 0x01);
        n.write_ram(0x687B, 0x0A);
        game_engine(&mut n);
        assert_eq!(n.main_routine(), 9, "走 WaitTimer 径");
        assert_eq!(n.read_ram(0x0020), 4);
    }

    /// 对照（防空对照）：只清 BG/OBJ 两位（`and #~$18`），**其余位保持**，
    /// 且绝不把 `$1E` 写回（那是 ScreenOn 的形）——防「用点屏冒充关屏」的假绿。
    #[test]
    fn prepare_game_over_clears_only_bg_obj_bits() {
        let mut m = Manager::default();
        m.set_main_routine(4);
        m.write_ram(0x00FE, 0x1E);
        prepare_game_over(&mut m);
        assert_eq!(
            m.read_ram(0x00FE),
            0x06,
            "0x1E & ~0x18 = 0x06（低位保留，asm 只清 $18）"
        );
        assert_ne!(m.read_ram(0x00FE), 0x1E, "不得点屏");
        assert_eq!(m.render.ppumask, 0x06, "真 PPUMASK 同形落地");
    }

    /// 死亡链触发判据（`LC95F`）：`status==sa_Dead2(8)` **且** `animDelay==0` 才转
    /// GameOver。旧形误比 `0xFD` ⇒ 永不触发 ⇒ `samus_dead2` 每帧继续 `dec`
    /// （B0 回绕 FF/FE…），emu 停在 0。100% 录像 f3979 起的分歧即此。
    #[test]
    fn death_chain_fires_on_status_eight_and_zero_delay() {
        let mut m = Manager::default();
        m.set_main_routine(3);
        m.samus().set_status(crate::samus::state::SamusStatus::Dead2);
        // 真序列：`UpdateWorld`（Dead2 handler `dec animDelay`）先跑，1→0，随后死链读到 0。
        m.samus().set_anim_delay(1);
        game_engine(&mut m);
        assert_eq!(m.main_routine(), 9, "SetTimer ⇒ MainRoutine←WaitTimer(9)");
        assert_eq!(m.read_ram(0x0020), 4, "NextRoutine←PrepareGameOver(4)");
        assert_eq!(m.timer3(), 0x04);

        // 对照：还有延时 ⇒ 不转（否则死亡爆炸会被提前截断）
        let mut m2 = Manager::default();
        m2.set_main_routine(3);
        m2.samus().set_status(crate::samus::state::SamusStatus::Dead2);
        m2.samus().set_anim_delay(5);
        game_engine(&mut m2);
        assert_eq!(m2.main_routine(), 3);
    }
}

pub use crate::enemy::slot_cycle::update_all_enemies;

use crate::frame::Manager;
use crate::ram_map;
use crate::ram_map::*;

pub fn main_loop_iter(mem: &mut Manager) {
    // 【#500】跨拍 DrawRoom 续跑拍：不跑 prelude/分发，只推绘制；完成拍补跑 post-samus 尾段并单增 FC。
    if let Some(mut cur) = mem.room_draw_cursor.take() {
        let mut finished = false;
        let mut enemies: Option<bool> = None;
        for _ in 0..9 {
            match crate::world::room_draw::draw_room_step(mem, &mut cur) {
                crate::world::room_draw::DrawRoomStep::Continue => {}
                crate::world::room_draw::DrawRoomStep::Done => {
                    finished = true;
                    break;
                }
                crate::world::room_draw::DrawRoomStep::Enemies(ok) => {
                    finished = true;
                    enemies = Some(ok);
                    break;
                }
            }
        }
        if !finished {
            mem.room_draw_cursor = Some(cur);
            mem.write_ram(crate::ram_map::NMI_STATUS, 0);
            return;
        }
        if let Some(ok) = enemies {
            if !ok {
                crate::unported!("bank07:EAD4");
            }
        }
        mem.draw_interrupted = false;
        crate::world::update::update_world_post_samus(mem);
        {
            crate::frame::rom_trace::note_c0c5();
            mem.set_frame_count(mem.frame_count().wrapping_add(1));
        }
        mem.write_ram(crate::ram_map::NMI_STATUS, 0);
        return;
    }
    // 【Step 4 完成拍哨兵】cursor==0xFF=臂末窗（asm：例程体尾段自旋窗——rts 后迭代
    // 收尾 `inc FrameCount`（prg7:207）落本窗尾）。无 prelude（同迭代早过 RandomNumbers/
    // CheckBankSwitch/UpdateTimer——emu 0x01/0x1B 窗各仅 1 次 TD dec 实录，map-v2 §3）；
    // 无行（title_continuation 的 0xFF 项挡缝——单源谓词同源）。0xFF 不在合法相位/
    // 游标值域（<0x1E）——与 F4 孤儿规则零碰撞。
    if mem.title_cursor == 0xFF {
        mem.title_cursor = 0;
        {
            crate::frame::rom_trace::note_c0c5();
            mem.set_frame_count(mem.frame_count().wrapping_add(1));
        }
        mem.write_ram(crate::ram_map::NMI_STATUS, 0);
        return;
    }
    // 【Step 3 谓词单源】续段/完成拍/spin 判定=Manager::title_continuation（唯一实现
    // ——engine 缝抑制同源；0xFF 完成拍哨兵显式排除出续段，Step 4 启用）。
    // 【#88 迭代边界（v10）】title 多段链的一次迭代可能在体内含多次 WaitNMIPass（asm
    // `GameOver 00:939E` → `ClearAll 00:909F` 的 2 次等待 + `ScreenOn 07:C447` 的 1 次）。
    // ROM 的 `inc FrameCount`（prg7:207）在这串等待**之后**才执行一次；Rust 每拍尾 inc，
    // 于是把「等待拍」各算一次。判据只在 **title 链内** 生效（`title_cursor>0 && !=0xFF`）：
    // 敌人/载房/引擎的帧门不是迭代边界（v9 把判据挂到所有门 ⇒ 13 个敌人测试被挪位）。
    let title_chain_iter = mem.title_cursor > 0 && mem.title_cursor != 0xFF && mem.title_routine() != 0;
    let continuation = mem.title_continuation();
    // 【#311】uip=新迭代入口计数：续段拍（例程体内 WaitNMIPass/SpinWait 冻结）不是
    // 新的 MainLoop 入口（asm `inc FrameCount`/`jmp C0BC` 未执行）——不计 UIP。
    if !continuation {
        crate::frame::rom_trace::note_uip();
        crate::frame::rom_trace::note_c0bc();
    }
    if !continuation {
        random_numbers(mem); // C000（唤醒后首件）
        super::boot::check_bank_switch(mem); // CheckBankSwitch（已端口复用）
        update_timer(mem); // C266
    }
    go_main_routine(mem); // C114（分发壳——会师点；续段=GoMainRoutine 内部续跑）
                          // 【#500】载房绘制在对象环边界交出：本迭代无 C0C5/无 inc。
                          // 【#502】只认「DrawRoom 主动交出」（cursor 存在），不碰 door/滚动置位的 draw_interrupted。
    if mem.room_draw_cursor.is_some() {
        mem.title_no_return = false;
        mem.fc_inced_this_tick = false;
        mem.write_ram(crate::ram_map::NMI_STATUS, 0);
        return;
    }
    // 【goal-轮56 证伪更正（§3.6）】FC 前置增量（轮26 形重试）L4 判定证伪——match 骤降
    // （1/13 等 vs 基线 55/97）⇒回退。金腿 FC=+1 恒差（ram.hex 直证）=**症状非根**——
    // FC 依赖行为（gate/toggle/相位）随移全错；真根=FC 读面各自的相位语义（非全局移）。
    if title_chain_iter && !mem.iter_gates.is_empty() {
        // 本拍声明了等待门 ⇒ 迭代未结束：inc 推到排空拍（`settle_iteration` 的
        // `iter_span_fc` 收口，单增不重）——与 asm「等待全部兑现后才 inc」同相。
        mem.iter_span_fc = true;
    } else if !mem.title_no_return && !mem.fc_inced_this_tick {
        {
            crate::frame::rom_trace::note_c0c5();
            mem.set_frame_count(mem.frame_count().wrapping_add(1));
        }
    }
    mem.title_no_return = false;
    mem.fc_inced_this_tick = false;
    mem.write_ram(crate::ram_map::NMI_STATUS, 0); // 清 0（spin 入口）
}

/// RandomNumbers 单元（**asm 内容锚+结构互核注**）——
/// refs/m1disasm/SRC/prg7_engine.asm `RandomNumbers: ; 07:C000`（注「RandomNumber1 is
/// increased by #$19 every frame / RandomNumber2 … by #$5F every frame」；体：
/// `ldx #$05` 循环内 `RandomNumber1+=5/RandomNumber2+=$13`×5=**每调 +$19/+$5F**）。
///
/// **结构互核注**：注释值=循环体×5 的合成值（$05×5=$19 ✓/$13×5=$5F ✓——注与体互证）；
/// A 终值=RandomNumber1。
pub fn random_numbers(mem: &mut Manager) {
    let n1 = mem.read_ram(RANDOM1).wrapping_add(0x19);
    let n2 = mem.read_ram(RANDOM2).wrapping_add(0x5F);
    mem.write_ram(RANDOM1, n1);
    mem.write_ram(RANDOM2, n2);
    mem.regs.a = n1;
}

/// 游戏侧主例程分发（**asm 内容锚**——T45-3 移动臂首靶；C11B+ 面）：
/// START 检查（暂停切换）→`lda MainRoutine($1E)/jsr JumpEngine`→MainRoutinePtrTable
/// 10 项分派。未武装臂=per-entry 爆（移动臂迭代分类面）。
pub fn game_main_routine(mem: &mut Manager) {
    // 【抢救件#2（A 级）】asm `GoMainRoutine: ; 07:C114` @endIf_A 段（prg7_engine.asm:311-338）：
    // `lda Joy1Change / and #BUTTON_START / beq @endIf_B` → 命中后
    // `lda MainRoutine / cmp #_id_GameEngine(3) / beq → PauseMode(5)` 或
    // `cmp #_id_PauseMode(5) / bne @endIf_B`（既非 3 也非 5 ⇒ 忽略 START）→
    // `sta MainRoutine` / `lda GamePaused / eor #$01 / sta GamePaused` / `jsr PauseMusic($CB92)`。
    // **注意顺序**：切换发生在本帧分派**之前**，故同一帧就跑新例程（asm 原序）。
    start_pause_toggle(mem);
    let mr = mem.main_routine();
    if (mr as usize) < 10 {
        let target = MAIN_ROUTINE_PTR_TABLE[mr as usize];
        // JumpEngine 指针写（$0C/$0D——typed 入口，见 memmap::asm_temp_face）
        mem.set_jump_engine_routine_ptr(target);
    }
    match mr {
        0 => {
            // 【move-drift R1 链合一】asm AreaInit（C801）**无 RTS fallthrough 进 MoreInit**
            // （prg7:1826-1843——:1839 `jsr IsEngineRunning` 后直落 C81D）：一迭代双步
            // （mr 00→02——金腿窗3 状态差实证）。原拆两迭代=同迭代链断裂（定谳 R1）。
            // 【能力移植（2026-10-31）】PowerUps 槽空标初值=**$FF**（SpawnPowerUp（EDFE）
            // `lda #$FF/cmp type` 空槽判/UpdateOnePowerUp 同标——游戏起始面（RAM 填充面
            // 细节随核；观测=开局无物品 ✓）。
            // PowerUps 两槽空标（`SpawnPowerUp` 用 `cmp #$FF`；面真相见
            // `crates/game-core/src/memmap/room_sprite_table_face.rs` 真源边界注）
            for i in 0..2 {
                if let Some(cell) = mem.room_sprites.power_up_mut(i) {
                    cell.kind = 0xFF;
                }
            }
            area_init(mem);
            mem.world_more_init();
        }
        1 => mem.world_more_init(), // MoreInit 独派（mr=01 直设路径——asm 分派表项 1）
        2 => samus_init(mem),       // SamusInit（r25 端口——萨姆斯出场态）
        3 => game_engine(mem),      // GameEngine（已端口——移动帧环壳）
        8 => samus_intro(mem),      // SamusIntro（r25 端口——淡入序+sprite 装载）
        9 => {
            // 【缝会计卡】WaitTimer（$C494——SetTimer 计时等待径）：Timer3≠0⇒出（冻结
            // 保持——能力动画/GameOver 前置窗）；尽⇒NextRoutine($20)→MainRoutine
            // （GameOver(4)/GoPassword(6) 免起乐；否则 StartMusic（D92C）后置——
            // asm :2494-2505 全径）。
            if mem.timer3() == 0 {
                let next = mem.next_routine(); // NextRoutine（constants_ram:480）
                if next != 4 && next != 6 {
                    start_music(mem); // D92C（区乐/ItemRoom 乐——声链消费面）
                }
                mem.set_main_routine(next);
            }
        }
        4 => prepare_game_over(mem), // PrepareGameOver（$C9A6——死亡链第二段；见函数注释）
        5 => pause_mode(mem),        // PauseMode（$C9B1——暂停退出→密码屏）
        6 => go_password(mem),       // GoPassword（$C9C4——切标题页显示密码）
        7 => increment_routine(mem), // IncrementRoutine（$C155——`inc MainRoutine/rts`）
        _ => {
            let loc = format!(
                "bank07:{:04X}",
                MAIN_ROUTINE_PTR_TABLE.get(mr as usize).copied().unwrap_or(0)
            );
            crate::unported!(&loc); // 其余态（MoreInit 起——迭代分类）
        }
    }
}

/// PrepareGameOver（**asm 内容锚** `PrepareGameOver: ; 07:C9A6`——`prg7_engine.asm:2124-2130`）：
/// ```text
/// lda #_id_GameOver.b      ; $1C
/// sta TitleRoutine($1F)
/// lda #$00+1
/// sta BankSwitchPending($24)
/// jmp ScreenOff            ; $C439 = `and #~(BG_ON|OBJ_ON)` → WriteAndWait 写影子 → WaitNMIPass 等一 NMI
/// ```
/// **触发链（A 级，全 asm 逐行）**：`GameEngine` 检 `Samus.status==sa_Dead2 ∧ animDelay==0`
/// → `SilenceMusic` → `MotherBrainStatus==$0A ? inc MainRoutine : SetTimer(#$04, x=4)`
/// （prg7:2066-2075，两条死亡径最终都落 **mr=4**）→ `WaitTimer(mr=9)` 等 `Timer3` 尽 →
/// `MainRoutine←NextRoutine(4)`（prg7:1224-1231，`NextRoutine∈{4,6}` 免起乐）→ 本函数。
/// 之后：下一帧帧界 `CheckBankSwitch` 消费 `$24=1` → `InitBank0`（`GameMode←1`）→
/// 标题轴接管 → `TitleRoutine=0x1C GameOver $939E`（GAME OVER 2.6s）→ `0x19 DisplayPassword`
/// → `0x1A WaitForSTART` → `jmp CheckPassword` → 有效密码回 `InitializeGame`。
///
/// **ScreenOff 的落地相位**：asm 只写影子 `PPUMASK_ZP`，真寄存器由 `WriteAndWait` 等的
/// 那个 NMI 里 `WritePPUCtrl`（`sta PPUMASK`）落 —— 与 `initialize_game` 的 ScreenNmiOff
/// 同构（实测不显式写 `$2001` 会晚一帧，见 b92 暗窗定谳），故此处同样双写。
pub fn prepare_game_over(mem: &mut Manager) {
    mem.set_title_routine(0x1C); // _id_GameOver
    mem.write_ram(crate::ram_map::BANK_SWITCH_PENDING, 0x01); // 切标题页（BankTable[0]=bank0）
    let pm = mem.mask_shadow() & !0x18; // PPUMASK_ZP &= ~(BG_ON|OBJ_ON)
    mem.set_mask_shadow(pm);
    mem.write_io(0x2001, pm); // WriteAndWait → 该 NMI 落真寄存器
}

/// `GoMainRoutine` 的 START 暂停开关（**asm 内容锚** `07:C114` @endIf_A 段，`prg7_engine.asm:311-338`）：
/// `Joy1Change & BUTTON_START` 命中且 `MainRoutine ∈ {3 GameEngine, 5 PauseMode}` 时
/// 双向切换 + `GamePaused ^= 1` + `PauseMusic`；其余态忽略 START（asm `bne @endIf_B`）。
/// 返回是否发生切换（供单测；生产路径不依赖返回值）。
pub fn start_pause_toggle(mem: &mut Manager) -> bool {
    if mem.joy1_change() & 0x10 == 0 {
        return false; // BUTTON_START=%0001_0000（hardware.asm:93）
    }
    let now = mem.main_routine();
    let next = match now {
        3 => 5u8, // GameEngine → PauseMode
        5 => 3u8, // PauseMode → GameEngine
        _ => return false,
    };
    mem.set_main_routine(next);
    let gp = mem.game_paused() ^ 1; // `eor #$01`
    mem.set_game_paused(gp);
    crate::sound::hook::pause_music(mem); // `jsr PauseMusic($CB92)`
    true
}

/// PauseMode（**asm 内容锚** `PauseMode: ; 07:C9B1`——`prg7_engine.asm:2139-2166`）：
/// ```text
/// lda Joy2Status($15)
/// and #BUTTON_A|BUTTON_UP   ; $88
/// eor #BUTTON_A|BUTTON_UP
/// bne @RTS                  ; 不是「P2 的 A+UP 同时按住」⇒ 出
/// ldy EndTimer+1($010B) / iny / bne @RTS   ; 逃脱计时器活动 ⇒ 不能退出
/// sta GamePaused            ; A=0（eor 结果）⇒ GamePaused←0
/// inc MainRoutine           ; 5 → 6 = GoPassword
/// ```
/// **这是 mr=6 的唯一产生点**（不是 `NextRoutine`——`NextRoutine` 从不置 6，
/// `WaitTimer` 里对 6 的比较是死分支）。原版语义：暂停画面上按住 **2P 的 A+UP**
/// 即退出到「显示密码」屏。
pub fn pause_mode(mem: &mut Manager) {
    // `and #$88 / eor #$88` ⇒ 全按才为 0
    if mem.joy2_status_raw() & 0x88 != 0x88 {
        return;
    }
    // `ldy EndTimer+1 / iny / bne` ⇒ 高字节非 0 则出
    if mem.read_ram(crate::ram_map::END_TIMER + 1) != 0 {
        return;
    }
    mem.set_game_paused(0); // `sta GamePaused`（A=0）
    let mr = mem.main_routine();
    mem.set_main_routine(mr.wrapping_add(1)); // `inc MainRoutine`
}

/// GoPassword（**asm 内容锚** `GoPassword: ; 07:C9C4`——`prg7_engine.asm:2170-2182`）：
/// ```text
/// lda #_id_DisplayPassword($19) / sta TitleRoutine
/// lda #$00+1 / sta BankSwitchPending     ; 切标题页
/// SFXNoiseInitFlags |= sfxNoise_SilenceMusic
/// jmp ScreenOff
/// ```
/// 之后：帧界 `CheckBankSwitch` → `InitBank0`（`GameMode←1`）→ 标题轴 `0x19 DisplayPassword`
/// （`ClearAll` + `PreparePPUProcess($937F)` "PASS WORD" + `InitPasswordFontGFX` +
/// `CalculatePassword` + `NMIOn` + `PasswordToScreen` + `PaletteDataPending←Palette12+1`）
/// → 相位→`0x1A WaitForSTART` → `jmp CheckPassword` → 有效密码回 `InitializeGame`。
pub fn go_password(mem: &mut Manager) {
    mem.set_title_routine(0x19); // _id_DisplayPassword
    mem.write_ram(crate::ram_map::BANK_SWITCH_PENDING, 0x01);
    crate::sound::hook::silence_music(mem); // $CB8E
    let pm = mem.mask_shadow() & !0x18;
    mem.set_mask_shadow(pm);
    mem.write_io(0x2001, pm); // WriteAndWait 的 NMI 落真寄存器（同 prepare_game_over）
}

/// IncrementRoutine（**asm 内容锚** `IncrementRoutine: ; 07:C155`）= `inc MainRoutine / rts`。
pub fn increment_routine(mem: &mut Manager) {
    let mr = mem.main_routine();
    mem.set_main_routine(mr.wrapping_add(1));
}

/// AreaInit（**asm 内容锚** `AreaInit: ; 07:C801`——游戏侧区域初始化）：
/// `ScrollX($26)/ScrollY($25)←0`/`PPUCTRL_ZP($FF)&=$FC`（名表 0）/`inc MainRoutine`
/// （→MoreInit）/`ABStatus←Joy1Status&(A|B)`/`jsr EraseAllSprites`（C1A3 已折）/
/// `lda #$10/jsr IsEngineRunning`（CA18——页切检桩）。
pub fn area_init(mem: &mut Manager) {
    mem.write_ram(crate::ram_map::SCROLL_X, 0);
    mem.write_ram(crate::ram_map::SCROLL_Y, 0);
    let ff = mem.read_ram(crate::ram_map::PPUCTRL_ZP) & 0xFC;
    mem.write_ram(crate::ram_map::PPUCTRL_ZP, ff);
    mem.set_main_routine(mem.main_routine().wrapping_add(1));
    let ab = mem.read_ram(crate::title::state::JOY1_STATUS) & 0xC0;
    mem.write_ram(0x00F0, ab); // ABStatus（asm 07:C80D sta $F0；旧形误写 $0027）
    crate::frame::boot::erase_all_sprites(mem); // EraseAllSprites（已折）
    is_engine_running(mem, 0x10); // CA18（已端口——A=$10 Brinstar 页备）
}

/// SamusInit（**asm 内容锚** `SamusInit: ; 07:C8D1`——r25 端口：萨姆斯出场态）：
/// ①MainRoutine←SamusIntro(9) ②Timer3←$2C（440 帧淡入）③IntroMusic（$CBFD——
/// SFXMultiInitFlags($0684)←$10 音乐起）④Samus.status←_id_Palette13+1=**$14**（淡入态）
/// ⑤InvincibleDelay←0 ⑥敌槽清（X=$FF：PipeBugHoles .0/.1.status+.1.y（**BUG 保留**（D4）
/// asm 注「should be .2/.3」）+.2.status=$728/$730/$732/$738、EndTimer($010A/$010B)、
/// RinkaSpawners .0/.1=$8B/$8E）⑦InArea&$0F：0=Brinstar（Y=$27）/else=$2F+
/// `lsr ScrollDir($49)`（`07:C902` ROM=46 49，已定谳端口）⑧MirrorCntrl($FA)/MissilePickupQtyMax($93)/
/// EnergyPickupQtyMax($94)←Y ⑨Samus.y←AreaSamusY[area]（$95D9 五值烘焙）/x←$80/
/// hi←PPUCTRL_ZP&1 ⑩Health($0106)←30（$00/$03）。
pub fn samus_init(mem: &mut Manager) {
    use crate::ram_map::{IN_AREA, MAIN_ROUTINE, MIRROR_CNTRL, SAMUS_STATUS, SAMUS_Y};
    mem.set_main_routine(8); // SamusIntro（下一帧——表序 _id_SamusIntro=8（r25 正））
    mem.set_timer3(0x2C); // Timer3（440 帧淡入）
                          // `SamusInit ; 07:C8D1` 尾 `jsr IntroMusic ; ($CBFD)`：
                          //   IntroMusic: lda #sfxMulti_Intro(%10000000) / ldx #SFXMultiInitFlags-SFXNoiseInitFlags
                          //   → SetSoundInitFlag: ora/sta $0684
                          // 注意 sfxMulti_Intro(0x80) ≠ sfxMulti_IntroMusic(0x10)（后者是 title 屏自己的引子乐，
                          // 见 prg0_title.asm:184）。写 0x10 会经 MultiInit 落到 GotoMusic01Init（$B6/音乐01），
                          // 而 0x80 落到 SFXMultiInitRoutineTbl[0]=GotoMusic03Init（$34/淡入乐）——emu 实测 f375 为 $34。
    mem.write_ram(crate::ram_map::SFX_MULTI_INIT, 0x80); // IntroMusic（$CBFD，sfxMulti_Intro）
    mem.write_ram(SAMUS_STATUS, 0x14); // _id_Palette13+1（淡入态）
    mem.write_ram(0x0070, 0); // SamusInvincibleDelay
    for a in [0x0728u16, 0x0730, 0x0732, 0x0738] {
        mem.write_ram(a, 0xFF); // PipeBugHoles（含 .1.y BUG 位——D4 保留）
    }
    mem.write_ram(0x010A, 0xFF);
    mem.write_ram(0x010B, 0xFF); // EndTimer（escape 未活）
    mem.write_ram(0x008B, 0xFF);
    mem.write_ram(0x008E, 0xFF); // RinkaSpawners.0/.1
    let y = if mem.in_area_raw() & 0x0F == 0 {
        0x27u8 // Brinstar
    } else {
        // 非 Brinstar（asm `SamusInit` prg7_engine.asm:1996-2005，`07:C900`）：
        //   lda InArea / and #$0F / beq Lx002(07:C908)
        //   lsr ScrollDir  ; 07:C902  ROM 逐字节 = 46 49（lsr $49 zp）
        //   ldy #$2F       ; 横向镜像 + 拾取上限
        // ROM 实证（bank7 fixed, file 0x1C900）= 29 0F F0 04 **46 49** A0 2F。
        // 旧形为 fail-loud 桩（注释「ScrollAddr 未定谳」）——ROM 直读后地址已定谳，
        // 按 asm 真形端口：lsr 的 carry 出被随后 ldy 丢弃，故只写回右移结果。
        let sd = mem.scroll_dir();
        mem.set_scroll_dir(sd >> 1);
        0x2F
    };
    mem.write_ram(MIRROR_CNTRL, y);
    mem.write_ram(0x0093, y); // MissilePickupQtyMax
    mem.write_ram(0x0094, y); // EnergyPickupQtyMax
                              // AreaSamusY（各 area bank $95D9）——走区头段（旧形是 Rust 抄本 `AREA_SAMUS_Y`）。
    let y_pos = game_data::assets::area_header((mem.in_area_raw() & 0x0F) as u8).samus_y;
    mem.write_ram(SAMUS_Y, y_pos);
    mem.samus().set_x(0x80); // Samus.x
    let hi = mem.read_ram(crate::ram_map::PPUCTRL_ZP) & 0x01;
    mem.samus().set_hi(hi); // Samus.hi
    mem.write_ram(0x0106, 0x00);
    mem.write_ram(0x0107, 0x03); // Health=30
}

/// SamusIntro（**asm 内容锚** `SamusIntro: ; 07:C9D7`——r25 端口：淡入序+sprite 装载）：
/// ①EraseAllSprites ②Timer3==0⇒淡入完成（ItemRoomMusicStatus←0/Samus.status←sa_Begin(255)/
/// StartMusic($D92C)/SelectSamusPalette($CB73)/MainRoutine←GameEngine(3)——双音乐件随件）
/// ③Timer3≥$1F⇒退出（310 帧内不画）④SamusFadeInTimeTbl($CA13: 1E/14/0B/04/FF) 对照：
/// Timer3==表[y-$14]⇒inc Samus.status+PaletteDataPending←y（淡入调色步进）⑤奇帧（FC&1）
/// 闪现：SetSamusAnim(SamusFront)+SpritePagePos←0+PageIndex←0+AnimDrawObject($DE47)。
pub fn samus_intro(mem: &mut Manager) {
    crate::frame::boot::erase_all_sprites(mem); // EraseAllSprites（$C1A3）
    let status = mem.samus().status_raw(); // Samus.status（$300）
    let t3 = mem.timer3(); // Timer3（$2C）
    if t3 == 0 {
        // 淡入完成（r26 端口——asm 逐字）：ItemRoomMusicStatus($79)←0/Samus.status←
        // sa_Begin(255)/StartMusic($D92C)/SelectSamusPalette($CB73)/MainRoutine←3
        mem.write_ram(0x0079, 0); // ItemRoomMusicStatus（constants:614）
        mem.samus().set_status_byte(0xFF); // sa_Begin（constants.asm:121 export=255）
        start_music(mem); // $D92C
        select_samus_palette(mem); // $CB73
        mem.set_main_routine(3);
        return;
    }
    if t3 >= 0x1F {
        return; // 310 帧内不画（asm `cmp #$1F / bcs`）
    }
    // SamusFadeInTimeTbl（$CA13）：Timer3==表[y-$14]⇒inc status+PaletteDataPending←y
    let idx = status.wrapping_sub(0x14) as usize;
    const FADE_TBL: [u8; 5] = [0x1E, 0x14, 0x0B, 0x04, 0xFF]; // $CA13 五值（ROM 锚）
    if idx < FADE_TBL.len() && t3 == FADE_TBL[idx] {
        mem.samus().set_status_byte(status.wrapping_add(1));
        mem.set_palette_pending(status); // sty（Y=status）
    }
    // 奇帧闪现（FC&1）——sprite 装载径（r25 端口：AnimDrawObject 全径）
    if mem.frame_count() & 1 == 1 {
        // SetSamusAnim(SamusFront)（$CF6B）：animResetIndex/animIndex←表偏 **4**
        // （ObjAnim_SamusFront $8576-$8572——common_sprite_data 1c）+animDelay←0
        mem.samus().set_anim_reset_index(4);
        mem.samus().set_anim_index(4);
        mem.samus().set_anim_delay(0);
        // 【r25 修】SpritePagePos($5B)/PageIndex($4B)←0（asm `lda #$00/sta`——每帧重置！
        // 漏写致 sprite 指针跨帧累加溢写 $300+（Samus.status 擦除根））
        mem.write_ram(0x005B, 0);
        mem.write_ram(0x004B, 0);
        // 【goal-r16 修】asm DE47(AnimDrawObject)=`jsr UpdateObjAnim`(A=0)+DE4A——首句走表。
        // 旧形（拆分后）漏走表⇒animFrame 停留 0(Stand 帧 id)⇒渲染 Stand（emu 渲 Front 帧——L4 f550 差 210px）。
        // 【r14 双调根修】DE47 形=单走表（旧形显式走表+anim_draw_object 内再走=双调 ✗）
        crate::render::oam::anim_draw_object(mem, 0, 0); // AnimDrawObject（$DE47——A=0 单走）
    }
}

/// StartMusic（**asm 内容锚** `StartMusic: ; 07:D92C`——r26 端口）：
/// ①电梯检（Elevator.status($0320)==6 且 ElevatorType($032F) MSB=1（上行）⇒item 径）
/// ②正常径：AreaMusicFlag（ROM 区 bank $95CD）+ItemRoomMusicStatus($79) 判
/// （bmi/beq⇒Lx114）③item 径：ItemRoomMusicStatus←$81/A←music_ItemRoom($20)
/// ④Lx114：`ora MusicInitFlags($0685) / sta MusicInitFlags`（**音乐起**——声链消费面）。
pub fn start_music(mem: &mut Manager) {
    // AreaMusicFlag（各 area bank $95CD）——走区头段（旧形是 Rust 抄本 `AREA_MUSIC_FLAG`）。
    let mut a = game_data::assets::area_header((mem.in_area_raw() & 0x0F) as u8).music_flag;
    let elevator_up = mem.read_ram(0x0320) == 0x06 && mem.read_ram(0x032F) & 0x80 != 0;
    let item_room = mem.read_ram(0x0079);
    if elevator_up || (item_room != 0 && item_room & 0x80 == 0) {
        mem.write_ram(0x0079, 0x81); // ItemRoomMusicStatus←$81（item room music 标）
        a = 0x20; // music_ItemRoom（constants.asm export=%00100000）
    }
    let f = mem.read_ram(0x0685) | a; // ora MusicInitFlags / sta MusicInitFlags
    mem.write_ram(0x0685, f);
}

/// SelectSamusPalette（**asm 内容锚** `SelectSamusPalette: ; 07:CB73`——r26 端口）：
/// SamusGear($6878) bit5（Varia）→carry；MissileToggle($010E) rol⇒A=(m<<1)|v；
/// adc #_id_Palette01+1(=2)；JustInBailey($69B3)≠0⇒adc #$17（no-suit 族）；
/// sta PaletteDataPending($1C)（下一 NMI 写调色板）。
pub fn select_samus_palette(mem: &mut Manager) {
    let gear = mem.read_ram(0x6878);
    let varia = (gear >> 5) & 1; // asl×3 出 carry=bit5
    let missile = mem.read_ram(0x010E) & 0x01;
    let mut id = 2u8.wrapping_add((missile << 1) | varia); // _id_Palette01+1=2
    if mem.read_ram(0x69B3) != 0 {
        id = id.wrapping_add(0x17); // _id_Palette18-_id_Palette01=$17（no-suit 族）
    }
    mem.set_palette_pending(id);
}

/// GameEngine 移动帧环壳（**asm 内容锚** `GameEngine: ; 07:C92B`——r26 端口）：
/// ScrollDoor×2（E1F1 双调=双速滚门）/NARPASSWORD quirk（**D4 保真**）/UpdateWorld
/// （CB29——19 件环：敌人/弹/萨姆斯/区域/梯/像/爆/虫/门/瓦碰/状态栏/能力件）/
/// 延时旗（MiniBossKill/PowerUp→SetTimer 240 帧）/死亡链（SilenceMusic→GameOver）。
pub fn game_engine(mem: &mut Manager) {
    mem.frame_streamed = false; // 每帧工作量计费 V1：本拍流送旗起清
    mem.world_scroll_door(); // E1F1×2（双速滚门——2 调=2 px/帧）
    mem.world_scroll_door();
    if mem.read_ram(0x69B2) != 0 {
        // NARPASSWORD quirk（D4 保真）：每帧满血/满装/满弹（$69B2——constants:1263）
        mem.write_ram(0x0107, 0x03); // Health+1=3（血 30）
        mem.write_ram(0x6878, 0xFF); // SamusGear（全能力！）
        mem.write_ram(0x6879, 0x05); // MissileCount（$6879——constants:1210）
    }
    mem.world_update_world(); // CB29（19 件环——渐进端口面）
                              // 延时旗（MiniBossKill/PowerUp→SetTimer 240 帧→routine 3）
                              // 【缝会计卡·检点勘误（2026-11-05）】asm 旗址=MiniBossKillDelayFlag($0108)/
                              // PowerUpDelayFlag($0109)（constants_ram:809-810）——旧形读 $0083/$0084（错位）
                              // ⇒拾取旗永不可见⇒SetTimer 链不发（emu f1521 拾取即冻 240 帧实录差源）。
    if mem.read_ram(0x0108) != 0 || mem.read_ram(0x0109) != 0 {
        mem.write_ram(0x0108, 0);
        mem.write_ram(0x0109, 0);
        // 【缝会计卡·SetTimer 写面勘误（2026-11-05）】asm C4AA 三写=Timer3←A（$18=24×10
        // =240 帧）+NextRoutine($20)←X（3=GameEngine）+**MainRoutine←_id_WaitTimer(9)**
        // （`lda #_id_WaitTimer/bne SetMainRoutine`）——旧形只写 Timer3+MainRoutine←3
        // （下例行误当本行）⇒无 WaitTimer 冻结⇒拾取后萨姆斯续动（emu 冻 240 帧能力
        // 动画实录（f1522 起 MainRoutine=9 恒驻））。
        mem.set_timer3(0x18);
        mem.set_next_routine(3); // NextRoutine（constants_ram:480）
        mem.set_main_routine(9); // _id_WaitTimer
    }
    // 死亡链（Samus.status==sa_Dead2(=$FD?) 且 animDelay==0⇒SilenceMusic+GameOver）
    // 【2026-11-17 修】旧形比 `0xFD`（错值）⇒ 死亡链永不触发：Samus 停在 sa_Dead2 而
    // `samus_dead2` 每帧继续 `dec`（B0 回绕 FF/FE…），emu 则在 `animDelay==0` 这一帧
    // 就转 GameOver（`inc/SetTimer`）→ MainRoutine 离开 3 → 死亡 handler 不再分派
    // ⇒ animDelay 停在 0。100% 录像 f3979 起的分歧即此（每帧差 1 的累计形）。
    let status = mem.samus().status_raw();
    if status == 8 && mem.samus().anim_delay() == 0 {
        // SilenceMusic（$B283 族——SFXNoiseInitFlags|=sfxNoise_SilenceMusic）
        mem.or_sfx_multi_init(0x01);
        // 【2026-11-20 修】旧形读 `$687B`（= KraidStatueStatus）当 MotherBrainStatus：
        // asm `GameEngine ; 07:C92A`（`prg7_engine.asm:2063-2080`）读的是
        // `MotherBrainStatus ; $0098`（`constants_ram.asm:708`）。用错址 ⇒「MB 已死 ⇒
        // 立即 GameOver」这条边永不触发，进 Tourian 死亡必走 40 帧计时器。
        if mem.read_ram(crate::ram_map::MOTHER_BRAIN_STATUS) == 0x0A {
            // MotherBrainStatus==0x0A ⇒ inc MainRoutine（→GameOver）
            let mr = mem.main_routine();
            mem.set_main_routine(mr.wrapping_add(1));
        } else {
            // SetTimer 40 帧→routine 4（GameOver）——同 C4AA 三写形（缝会计卡勘误）
            mem.set_timer3(0x04);
            mem.set_next_routine(4); // NextRoutine←4（_id_PrepareGameOver）
            mem.set_main_routine(9); // _id_WaitTimer
        }
    }
    account_iteration_work(mem); // 每帧工作量计费 V1（超帧预算 ⇒ 下一拍 bogged）
}

/// 一帧工作量计费的明细（#182 可观测面；不做 I/O，只把 `account_iteration_work`
/// 的同一份计算暴露给壳层导出）。
///
/// 字段与 `frame/tick.rs::account_iteration_work`、`world/room_draw.rs` 的常量
/// **同源**：`base`/`columns`/`slots[i].cost`/`frame_cycles` 全部直接取那里的常量，
/// 这里不定义任何新的权重魔数（#181 对账的前提）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkBreakdown {
    /// 本帧是否计费：载房窗（`room_load_phase != 0`）不计，与 `account_iteration_work` 同门。
    pub applied: bool,
    /// 保底开销（`BASE_FRAME_CYCLES`，V1 判定面用）。
    pub base: u32,
    /// 相位模型用的体部成本：`LAG_BASE_BODY_CYCLES`（14,164）+ 列流 + 活跃槽×1,782。
    /// 与 `total`（V1 的 18,000 底）同源但底数不同——V1 底里有等待/固定开销的粗估，
    /// 实测体只算主循环体本身（#185 §4.2）。判定仍走 V1，此字段只喂模型。
    pub body_model: u32,
    /// 逐帧体成本预测（#191，`lag_body_pred`）：同一 §5.2 公式 + 可观测驱动项
    /// （本帧 `Samus.status=Run` 时 samus 段取上界 5,415）。`decide()` 用它。
    pub body_pred: u32,
    /// 本拍流送列/行的开销（`COLUMN_STREAM_CYCLES` 或 0）。
    pub columns: u32,
    /// 活跃槽的逐槽贡献（只含 `status != 0` 的槽，按槽号升序）。
    pub slots: Vec<SlotWork>,
    /// Σ`slots[i].cost`（便于对账时不用自己求和）。
    pub enemy_total: u32,
    /// `base + columns + enemy_total`（饱和加，与计费实现一致）。
    pub total: u32,
    /// 帧预算（`FRAME_CYCLES`）。
    pub frame_cycles: u32,
    /// 本帧是否判 bogged（#199 判定面：`dropped > 0`，由实测体口径给出）。
    pub bogged: bool,
    /// 本帧掉帧判定（#199，0/1）：体+carry 超 24,680 或上一帧 carry 迟到 ⇒ 1。
    pub dropped: u32,
    /// 观测面与判定面是否不一致（模型说要冻、V1 说不用，或反之）。
    pub predicted_diverges: bool,
    /// 本帧开头 NMI 已消耗的周期（`phase_used`，相位模型决策后值）。
    pub phase_used: u32,
    /// 本帧 NMI 要补写的字节数（上一帧 body 遗留 + 积压，钳 `$4F`）。
    pub pending_bytes: u16,
    /// 跨帧未付预算余数（只在掉帧时非零）。
    pub phase_credit: u32,
    /// 累计掉帧数（仅统计）。
    pub dropped_total: u32,
}

/// 单个活跃敌槽的计费贡献。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotWork {
    pub slot: u8,
    /// `$6AF4+slot*16+14` 的 enemy type。
    pub enemy_type: u8,
    /// `enemy_frame_cost(enemy_type)`（未标定类型按保底权重）。
    pub cost: u32,
}

/// 计算本帧计费明细（#182）。纯函数：只读 Manager，不改任何状态。
pub fn work_breakdown(mem: &mut crate::frame::Manager) -> WorkBreakdown {
    use crate::world::room_draw::{enemy_frame_cost, BASE_FRAME_CYCLES, COLUMN_STREAM_CYCLES, FRAME_CYCLES};
    if mem.room_load_phase != 0 {
        return WorkBreakdown {
            applied: false,
            base: 0,
            body_model: 0,
            body_pred: 0,
            columns: 0,
            slots: Vec::new(),
            enemy_total: 0,
            total: 0,
            frame_cycles: FRAME_CYCLES,
            bogged: false,
            dropped: 0,
            predicted_diverges: false,
            phase_used: 0,
            pending_bytes: 0,
            phase_credit: 0,
            dropped_total: mem.lag_phase.dropped_total,
        };
    }
    let base = BASE_FRAME_CYCLES;
    let columns = if mem.frame_streamed { COLUMN_STREAM_CYCLES } else { 0 };
    let mut slots = Vec::new();
    let mut enemy_total = 0u32;
    for slot in 0..crate::enemy::state::SLOT_COUNT as u8 {
        let e = mem.enemy(slot);
        if e.status_raw() == 0 {
            continue;
        }
        let enemy_type = e.enemy_type();
        let cost = enemy_frame_cost(enemy_type);
        enemy_total = enemy_total.saturating_add(cost);
        slots.push(SlotWork { slot, enemy_type, cost });
    }
    let total = base.saturating_add(columns).saturating_add(enemy_total);
    // 相位模型的体部成本用**实测底**（#188）：`LAG_BASE_BODY_CYCLES` + 列流 + Σ槽。
    // V1 的 `total` 仍以 18,000 为底驱动判定，两者不混用。
    // 观测面（#190 §5.2 图）：中位口径的 `body_model`，与旧 #188 同值。
    let body_model = LAG_BASE_BODY_CYCLES
        .saturating_add(columns)
        .saturating_add((slots.len() as u32).saturating_mul(LAG_ENEMY_BODY_CYCLES));
    // 逐帧预测（#191）：用同公式的可观测驱动项（本帧 Samus 是否 Run）抬高 samus 段。
    let body_pred = lag_body_pred(slots.len() as u32, mem.samus_read().status_byte() == 1);
    // 队列字节取 body 结束时 `$07A0`（`VRAMStructBufferIndex` = 本帧排入的 PPU 写字节数，
    // 下一帧 NMI 补写）。
    let queued = mem.page_ram_index() as u16;
    let cfg = lag_config();
    // #199：判定体取 #190 §5.2 的分段预测（`body_pred`），不再叠加 V1 的流送列 8,200——
    // 分段项已含门/tile/碰撞/HUD 等世界侧成本（#192 §2 段表），再计列流会把同一帧算两遍；
    // 列流成本只留在观测面（`columns`）与 V1 对照里，不参与判定。
    let (dropped, carry_next) = lag_decision_measured(&cfg, body_pred, mem.lag_phase.phase_credit);
    mem.lag_phase.phase_credit = carry_next;
    mem.lag_phase.dropped_total = mem.lag_phase.dropped_total.saturating_add(dropped);
    // 队列字节取 body 结束时 `$07A0`（`VRAMStructBufferIndex` = 本帧排入的 PPU 写字节数，
    // 下一帧 NMI 补写）。判定面只用固定 NMI 成本，待写字节数保留为观测（#199 卡面）。
    mem.lag_phase.pending_bytes = queued.min(crate::frame::lag_phase::PENDING_BYTES_MAX);
    let v1_bogged = total > FRAME_CYCLES;
    WorkBreakdown {
        applied: true,
        base,
        body_model,
        body_pred,
        columns,
        slots,
        enemy_total,
        total,
        frame_cycles: FRAME_CYCLES,
        // 判定面（#199）：实测体口径 `body+carry > 24,680` 与 carry 迟到；V1 总权重式退役。
        bogged: dropped > 0,
        // `dropped` 现在是判定面读数（0/1），不再只是 `decide` 的观测输出。
        dropped,
        // 与 V1 判定并列展示：两套口径在哪些帧不一致必须可见（#199 回归解读用）。
        predicted_diverges: (dropped > 0) != v1_bogged,
        phase_used: mem.lag_phase.phase_used,
        pending_bytes: mem.lag_phase.pending_bytes,
        phase_credit: mem.lag_phase.phase_credit,
        dropped_total: mem.lag_phase.dropped_total,
    }
}

/// 逐帧体成本预测（#190 §5.2 公式）。
///
/// ```text
/// body = PRE + SETUP + N_active*ENEMY_W + BULLET_W + SAMUS_W
///      + DOOR_W + COLLISION_W + HUD_W + FIXED_SMALL
/// ```
/// `BULLET_W` 取中位 252（本模型没有可观测的「本帧有没有弹」计数，上界 1,249 只记录不启用）；
/// `SAMUS_W` 在 `Samus.status=Run(1)` 时取上界 5,415，其余取中位 3,620。
pub(crate) fn lag_body_pred(slots: u32, samus_running: bool) -> u32 {
    let samus = if samus_running {
        LAG_BODY_SAMUS_RUN_CYCLES
    } else {
        LAG_BODY_SAMUS_CYCLES
    };
    LAG_BODY_FIXED_CYCLES
        .saturating_add(LAG_BODY_BULLET_CYCLES)
        .saturating_add(samus)
        .saturating_add(slots.saturating_mul(LAG_ENEMY_BODY_CYCLES))
}
/// 每帧工作量计费（#199：判定面 = 实测体口径，V1 权重式退役）：
/// `body = 分段实测预测(#190)`，`NMI 5,100 + body + carry > 29,780`（即 `body+carry > 24,680`）
/// 或上一帧 carry 迟到 ⇒ 本帧掉帧（`iter_bogged(1)`，D4 保真保留）。V1 的
/// `BASE_FRAME + Σw[type] + COLUMN_COST` 仍由 `work_breakdown.total` 导出作对账，但不再决定 bogged。
///
/// 只在游戏引擎拍计费：载房窗（`room_load_phase != 0`）由 `check_update_name_table`
/// 的 `is_load` 分支按 `dropped` 自行 bog，不重复计。
fn account_iteration_work(mem: &mut Manager) {
    // #182：计费与可观测面共用 `work_breakdown`，保证「导出的 total/bogged」
    // 与「真正用于 bog 的判定」逐值同源（不是两份并行实现）。
    let b = work_breakdown(mem);
    // 【#201】oracle 表启用时，掉帧只由 `frame/engine.rs` 的帧表门决定（表外无门）；
    // 模型判定（#199）退成观测面——否则表帧与模型帧会叠加成双跳。空表时保持 #199 原行为。
    if !crate::frame::lag_oracle_table::ACTIVE && b.applied && b.bogged {
        mem.iter_bogged(1);
    }
}

/// 相位 lag 模型常数（#184）。
///
/// 来源：`docs/findings/lag-nmi-probe.md`（#183，A 级）与 `docs/spec/lag-phase-model.md` §3.2。
/// 集中在此一处，禁止散落魔数。
pub(crate) const LAG_INTR_FIXED_CYCLES: u32 = 5100; // 实测中位（IQR 4967–5121，p90 5180）
pub(crate) const LAG_PENDING_HEADER_CYCLES: u32 = 187; // 每次非空 flush 的固定头
pub(crate) const LAG_BYTE_COST_CYCLES: u32 = 19; // 每 PPU data byte（C2FD 循环体）
/// `BASE_BODY`：主循环体里**与敌人数量无关**的固定段之和（实测中位）。
///
/// 来源：`docs/findings/lag-body-segments.md` §5.2（#189，B）——把体切成
/// 前置/setup/子弹/Samus/门与 tile/碰撞/HUD/固定小项后取中位求和：
/// `PRE 354 + SETUP 11 + BULLET 252 + SAMUS 3,620 + DOOR 4,228 + COLLISION 3,071
///  + HUD 1,866 + FIXED_SMALL 762 = 14,164`。敌人段单列（见 `LAG_ENEMY_BODY_CYCLES`）。
/// 与 V1 的 `BASE_FRAME_CYCLES=18,000`（含等待/固定开销的粗估）不是同一个量，也不要把
/// f1860 的单帧体 25,012 当常数（它 = 固定 14,164 + 4 只的高分位，见下）。
/// #190 §5.2 分段常数（一处定义，公式见 `lag_body_pred`）。
pub(crate) const LAG_BODY_PRE_CYCLES: u32 = 354;
pub(crate) const LAG_BODY_SETUP_CYCLES: u32 = 11;
pub(crate) const LAG_BODY_BULLET_CYCLES: u32 = 252;
/// 有弹时的子弹段上界（#190 §5.2 误差带 252–1,249）。
pub(crate) const LAG_BODY_BULLET_HOT_CYCLES: u32 = 1_249;
pub(crate) const LAG_BODY_SAMUS_CYCLES: u32 = 3_620;
/// `Samus.status=Run(1)` 时的上界（#190 §5.2 误差带 1,988–5,415）。
pub(crate) const LAG_BODY_SAMUS_RUN_CYCLES: u32 = 5_415;
pub(crate) const LAG_BODY_DOOR_CYCLES: u32 = 4_228;
pub(crate) const LAG_BODY_COLLISION_CYCLES: u32 = 3_071;
pub(crate) const LAG_BODY_HUD_CYCLES: u32 = 1_866;
pub(crate) const LAG_BODY_FIXED_SMALL_CYCLES: u32 = 762;
/// 每只活跃敌人在 `UpdateAllEnemies` 段的中位成本（#189 §5.1：4 只 Crawler 7,126 ⇒ 1,782/只）。
/// V1 的 `enemy_frame_cost(5)=300` 只用于判定面，模型面用这个实测值，两者不混。
pub(crate) const LAG_ENEMY_BODY_CYCLES: u32 = 1_782;
/// 与敌人/子弹/Samus 无关的固定段之和（`PRE+SETUP+HUD+DOOR+COLLISION+FIXED_SMALL`=10,292）。
pub(crate) const LAG_BODY_FIXED_CYCLES: u32 = LAG_BODY_PRE_CYCLES
    + LAG_BODY_SETUP_CYCLES
    + LAG_BODY_HUD_CYCLES
    + LAG_BODY_DOOR_CYCLES
    + LAG_BODY_COLLISION_CYCLES
    + LAG_BODY_FIXED_SMALL_CYCLES;
/// 中位口径的固定体（`LAG_BODY_FIXED + BULLET + SAMUS` = 14,164，即 #189 §5.2 的旧 BASE_BODY）。
pub(crate) const LAG_BASE_BODY_CYCLES: u32 = LAG_BODY_FIXED_CYCLES + LAG_BODY_BULLET_CYCLES + LAG_BODY_SAMUS_CYCLES;
pub(crate) const LAG_BASE_BODY_MIN_CYCLES: u32 = 20_400;
pub(crate) const LAG_BASE_BODY_MAX_CYCLES: u32 = 23_600;
/// f1860 那一帧的体实测（`docs/findings/lag-f1860-gate.md` §5，#186，A）：
/// 24,671（体窗口）+ 341（NMI 之后才收尾）= **25,012**。这是**单帧读数**，
/// 不是每帧常数——把它当 `BASE_BODY` 会让每帧体都超预算（见 `tests_body_baseline`）。
pub(crate) const LAG_BODY_F1860_MEASURED_CYCLES: u32 = 25_012;
pub(crate) const LAG_COLUMN_CYCLES: u32 = Manager::WORLD_COLUMN_STREAM_CYCLES;

/// 体预算线（#195 §1）：`FRAME_CYCLES(29,780) - NMI_FIXED(5,100) = 24,680`。
/// **判定面的唯一门限**——`body + carry > 该值` ⇔ 本帧迭代干不完（#195 §2.2）。
pub(crate) const LAG_BODY_BUDGET_CYCLES: u32 = Manager::WORLD_FRAME_CYCLES - LAG_INTR_FIXED_CYCLES;

/// #199 判定面：实测体口径的掉帧判定（V1 权重式退役）。
///
/// 输入是**主循环体成本**（`body_pred + 流送列`，单位 CPU 周期）与上一帧未付余量
/// `carry_prev`（即 `LagPhase.phase_credit`）。判据取 #195 §2.2 的 R_MEASURED 规则形：
///
/// ```text
/// body+carry > 24,680      ⇒ 本帧超预算（f1860 型：体 25,012，超 332）
/// carry_prev > 0           ⇒ 本帧迭代在帧顶没开跑（D 集定义；f1861 型 carry）
/// dropped = 超预算 || 迟到
/// carry_next = 超预算 ? NMI_FIXED + body + carry - FRAME_CYCLES : 0
/// ```
///
/// 常数只取 [`lag_config`] 的实测值（NMI 5,100 / 帧预算 29,780），不引入 V1 的
/// `BASE_FRAME_CYCLES` 或 `enemy_frame_cost` 权重（#199 ①）。
pub(crate) fn lag_decision_measured(
    cfg: &crate::frame::lag_phase::LagPhaseConfig,
    body_cycles: u32,
    carry_prev: u32,
) -> (u32, u32) {
    let over_budget = body_cycles.saturating_add(carry_prev) > LAG_BODY_BUDGET_CYCLES;
    let late = carry_prev > 0;
    let dropped = u32::from(over_budget || late);
    let carry_next = if over_budget {
        cfg.nmi_fixed
            .saturating_add(body_cycles)
            .saturating_add(carry_prev)
            .saturating_sub(cfg.frame_cycles)
    } else {
        0
    };
    (dropped, carry_next)
}

/// 相位模型配置（唯一构造点）。
pub(crate) fn lag_config() -> crate::frame::lag_phase::LagPhaseConfig {
    crate::frame::lag_phase::LagPhaseConfig {
        nmi_fixed: LAG_INTR_FIXED_CYCLES,
        pending_header: LAG_PENDING_HEADER_CYCLES,
        byte_cost: LAG_BYTE_COST_CYCLES,
        base_body: LAG_BASE_BODY_CYCLES,
        column: LAG_COLUMN_CYCLES,
        frame_cycles: Manager::WORLD_FRAME_CYCLES,
    }
}

/// IsEngineRunning（**asm 内容锚** `IsEngineRunning: ; 07:CA18`）：
/// `ldy MainRoutine/cpy #IncrementRoutine(7)/beq RTS`（淡入/等待）→`cpy #GameEngine(3)/
/// beq SwitchBank`→否则 RTS。SwitchBank（CA23）：`sta InArea($74)/and #$0F/tay/
/// lda BankTable,y/sta BankSwitchPending($28)/jmp CheckBankSwitch`（已折）。
pub fn is_engine_running(mem: &mut Manager, a_in: u8) {
    let mr = mem.main_routine();
    if mr == 7 {
        return; // IncrementRoutine（淡入/等待——RTS）
    }
    if mr != 3 {
        return; // 非 GameEngine——RTS（AreaInit 调用点=此路（MainRoutine=1））
    }
    // SwitchBank
    mem.set_in_area(a_in);
    let idx = (a_in & 0x0F) as usize;
    mem.write_ram(crate::ram_map::BANK_SWITCH_PENDING, BANK_TABLE[idx]);
    crate::frame::boot::check_bank_switch(mem); // CheckBankSwitch（已折）
}

// （UpdateWorld 旧壳已并入上方 r26 dispatch——原块删除）
/// UpdateTimer 单元（**asm 内容锚**）——`UpdateTimer: ; 07:C266`：TimerDelay 预分频
/// （dec/bpl——10 帧节拍，归零重置 9 并含 Timer3）→ Timer1/2/3 非零递减。
pub fn update_timer(mem: &mut Manager) {
    // 寄存器残迹注（B 案 $69 机理）：asm 定时环 `ldx #$02/lda $2A,x/dex/bpl`——
    // **dex 出口 X=$FF**（JumpEngine `stx TempX($69)` 保存面源）。
    mem.regs.x = 0xFF;
    let delay = mem.timer_delay().wrapping_sub(1);
    mem.set_timer_delay(delay);
    let last = if (delay as i8) >= 0 {
        1
    } else {
        mem.set_timer_delay(0x09);
        2
    };
    for i in (0..=last).rev() {
        let addr = TIMER1 + i as u16;
        let v = mem.read_ram(addr);
        if v != 0 {
            mem.write_ram(addr, v - 1);
        }
    }
}

/// GoMainRoutine 分发壳（**asm 内容锚+结构互核注**）——`GoMainRoutine: ; 07:C114`：
/// GameMode≠0 ⇒ `jmp MainTitleRoutine`（**00:8000 会师点**——port2 title 簇头）；
/// GameMode=0 ⇒ START 检查/主例程分发（游戏面——task-11 面 fail-loud）。
pub fn go_main_routine(mem: &mut Manager) {
    if mem.game_mode() != 0 {
        crate::title::bridge::main_title_routine(mem); // **会师接线**（bank00:8000 穿越）
        return; // 标题路终（asm：`jmp MainTitleRoutine` 尾跳语义）
    }
    game_main_routine(mem); // 游戏侧分发（C11B+——T45-3 移动臂首靶）
}

pub(crate) const BANK_TABLE: [u8; 16] = [
    0x02, 0x03, 0x05, 0x04, 0x06, 0x48, 0x48, 0x20, 0x96, 0xCA, 0xAD, 0x84, 0x68, 0x10, 0x0D, 0x29,
];

pub(crate) const AREA_POINTERS_BY_AREA: [[u8; 14]; 5] = [
    [
        0x14, 0xA3, 0x72, 0xA3, 0xF0, 0xAE, 0xE0, 0x9D, 0xE0, 0x9E, 0x0E, 0x9F, 0x6A, 0x9D,
    ], // Brinstar (bank1 $959A)
    [
        0x1B, 0xA2, 0x77, 0xA2, 0xEC, 0xAE, 0x64, 0x9C, 0x64, 0x9D, 0x78, 0x9D, 0xDA, 0x9B,
    ], // Norfair (bank2 $959A)
    [
        0xD5, 0xA1, 0x1F, 0xA2, 0x32, 0xAC, 0xF7, 0x9C, 0xF7, 0x9D, 0x25, 0x9E, 0x86, 0x9C,
    ], // Kraid (bank4 $959A)
    [
        0xD1, 0xA7, 0xFB, 0xA7, 0x49, 0xAE, 0x2C, 0xA4, 0x2C, 0xA5, 0x40, 0xA5, 0x06, 0xA4,
    ], // Tourian (bank3 $959A)
    [
        0x7F, 0xA1, 0xD3, 0xA1, 0x23, 0xAB, 0xF0, 0x9B, 0xF0, 0x9C, 0x04, 0x9D, 0x85, 0x9B,
    ], // Ridley (bank5 $959A)
];

/// 【证伪更正 2026-11-18】撤除"换区拍跳过 UpdateTimer"补丁后的回归护栏。
///
/// 依据：asm `CheckBankSwitch ; 07:C4DE` 尾 `jmp GoBankInit`（`07:C510` 间接跳）→
/// `InitBank0..5 ; 07:C531..` 六段全以 `jmp NMIOn` 收尾 ⇒ `rts` 落回 `jsr CheckBankSwitch`
/// 之后，**同一 MainLoop 迭代内本来就会执行 `jsr UpdateTimer`**。此前 b286df3f 的
/// "切换拍早退"缺 emu cputrace 佐证（仓库无 f4017-4019 日志、探针未注册 C266），
/// 实测反而让 timerphase 由 12/13 降到 10/13 ⇒ 已回退，并在本模块钉住 asm 形。
mod tests_bank_switch_same_iteration {
    use super::*;
    use crate::frame::memory::Manager;
    use crate::ram_map;

    /// 换区拍仍消费 BankSwitchPending 并落 InitBank0 效果（asm `07:C4E8` 清 `$24`、
    /// `InitBank0 ; 07:C531` 置 `GameMode←1`）——不得因"跳过 UT"补丁把整拍吃掉。
    #[test]
    fn bank_switch_iteration_consumes_pending_and_sets_game_mode() {
        let mut m = Manager::default();
        m.write_ram(0x0024, 1); // BankSwitchPending=1 ⇒ InitBank0
        main_loop_iter(&mut m);
        assert_eq!(m.read_ram(0x0024), 0, "C4E8 应清 BankSwitchPending");
        assert_eq!(m.game_mode(), 1, "InitBank0 应置 GameMode←1");
    }

    /// 换区拍仍执行 UpdateTimer（asm：CBS→UT 同迭代顺序；UT 的可见面=TimerDelay 递减）。
    #[test]
    fn bank_switch_iteration_still_runs_update_timer() {
        let mut m = Manager::default();
        m.write_ram(0x0024, 1);
        m.set_timer_delay(6);
        main_loop_iter(&mut m);
        assert_eq!(m.timer_delay(), 5, "换区拍不得跳过 UpdateTimer 的 TimerDelay 递减");
    }

    /// 换区拍照常派发 MainRoutine（CBS→UT→GoMainRoutine 三段同迭代）。
    #[test]
    fn bank_switch_iteration_dispatches_main_routine() {
        let mut m = Manager::default();
        m.write_ram(0x0024, 1);
        m.set_main_routine(0); // AreaInit/MoreInit 段（非 3/7，IsEngineRunning 早出）
        main_loop_iter(&mut m);
        assert_eq!(
            m.read_ram(crate::ram_map::NMI_STATUS),
            0,
            "迭代尾清 NMIStatus（spin 入口）"
        );
    }
}

#[cfg(test)]
mod tests_music_init_chain {
    //! 音乐 init 链路端到端钉测（f346 分歧取证用）：start_music → $0685 → dispatch → duty。
    #[test]
    fn brinstar_music_flag_reaches_music03_init() {
        let mut m = crate::state::Manager::default();
        m.set_in_area(0x00); // Brinstar
        crate::frame::tick::start_music(&mut m);
        assert_eq!(
            m.read_ram(crate::ram_map::MUSIC_INIT),
            0x01,
            "AreaMusicFlag[Brinstar]=0x01（constants.asm:188 music_Brinstar）应进 $0685"
        );
        // 旗 $01 ⇒ FindMusicInitIndex 走 FF 回绕 8 步 ⇒ idx7 ⇒ Music03Init(lda #$34)
        crate::sound::hook::sound_dispatch_chain(&mut m, crate::ram_map::MUSIC_LOOP, 0xB2B6, 0);
        assert_eq!(m.read_ram(0x0628), 0x34, "Music03Init 应写 MusicSQ1DutyEnvelope=$34");
    }
}

#[cfg(test)]
mod tests_samus_intro_music {
    //! SamusIntro 淡入收尾那一拍必须起乐（f346 分歧取证：emu 在 f346 切 Brinstar 音乐）。
    #[test]
    fn fade_end_starts_area_music_and_enters_game_engine() {
        let mut m = crate::state::Manager::default();
        m.set_timer3(0x00); // 淡入完成
        m.set_main_routine(0x08); // SamusIntro
        m.set_in_area(0x00); // Brinstar
        crate::frame::tick::samus_intro(&mut m);
        assert_eq!(
            m.read_ram(crate::ram_map::MUSIC_INIT),
            0x01,
            "SamusIntro 收尾应写 MusicInitFlags=AreaMusicFlag(Brinstar)=0x01"
        );
        assert_eq!(m.main_routine(), 3, "应收尾进 GameEngine");
    }
}

#[cfg(test)]
mod tests_samus_init_intro_flag {
    /// `SamusInit ; 07:C8D1` 尾 `jsr IntroMusic ; ($CBFD)` 写的是 `sfxMulti_Intro(0x80)`
    /// （`prg7_engine.asm:2685-2693` + `constants.asm:172`），不是 `sfxMulti_IntroMusic(0x10)`。
    #[test]
    fn samus_init_sets_sfx_multi_intro_flag() {
        let mut m = crate::state::Manager::default();
        crate::frame::tick::samus_init(&mut m);
        assert_eq!(
            m.read_ram(crate::ram_map::SFX_MULTI_INIT) & 0x80,
            0x80,
            "IntroMusic($CBFD)=sfxMulti_Intro(0x80)"
        );
    }
}

#[cfg(test)]
mod tests_work_breakdown {
    use super::*;
    use crate::enemy::state::EnemyStatus;
    use crate::frame::memory::Manager;
    use crate::world::room_draw::{BASE_FRAME_CYCLES, COLUMN_STREAM_CYCLES, FRAME_CYCLES};

    /// 空帧：只有保底开销，不 bog。字段必须与 `account_iteration_work` 的常量同源
    /// （#182 判据「不新造权重」）——这里直接拿 `room_draw` 的常量断言，而不是字面量。
    #[test]
    fn empty_frame_is_base_only() {
        let mut m = Manager::default();
        let b = work_breakdown(&mut m);
        assert!(b.applied);
        assert_eq!(b.base, BASE_FRAME_CYCLES);
        assert_eq!(b.columns, 0);
        assert!(b.slots.is_empty());
        assert_eq!(b.enemy_total, 0);
        assert_eq!(b.total, BASE_FRAME_CYCLES);
        assert_eq!(b.frame_cycles, FRAME_CYCLES);
        assert!(!b.bogged, "base 18000 < 29780，不判 bogged");
    }

    /// 列流送 + 四只 type5：total 必须等于「基常量 + 列常量 + 4×权重」，
    /// 与 #179 手算的 19200 同口径（18000+8200? 不——该帧 columns=0）。
    #[test]
    fn slots_and_columns_sum_to_total() {
        let mut m = Manager::default();
        m.frame_streamed = true;
        for slot in 0..4u8 {
            let mut e = m.enemy(slot);
            e.set_status(EnemyStatus::Active);
            e.set_enemy_type(5);
        }
        let b = work_breakdown(&mut m);
        assert!(b.applied);
        assert_eq!(b.columns, COLUMN_STREAM_CYCLES);
        assert_eq!(b.slots.len(), 4, "只列活跃槽");
        assert_eq!(b.slots[0].slot, 0);
        assert_eq!(b.slots[0].enemy_type, 5);
        let w5 = b.slots[0].cost;
        assert_eq!(b.enemy_total, 4 * w5);
        assert_eq!(b.total, BASE_FRAME_CYCLES + COLUMN_STREAM_CYCLES + 4 * w5);
        // #199 判定面：实测体口径、体只取 #190 分段预测（列流留在观测面，不重复计）。
        // body_pred = 固定10,292 + 子弹252 + Samus3,620 + 4×1,782 = 21,292 < 24,680 ⇒ 不 dropped。
        assert_eq!(b.body_pred, 21_292, "4 槽 + 中位 Samus");
        assert_eq!(b.columns, COLUMN_STREAM_CYCLES, "列流仍在观测面");
        assert_eq!(b.dropped, 0, "21,292 < 24,680 ⇒ 不 dropped（#199）");
        assert_eq!(b.phase_credit, 0);
        assert!(!b.bogged, "V1 total 27400<29780 与新判据都不冻");
        assert!(!b.predicted_diverges);
    }

    /// #199 判定面按体成本驱动：6 只活跃槽（=10,292+252+3,620+6×1,782=24,856）超线 176。
    #[test]
    fn six_active_slots_trigger_measured_budget() {
        let mut m = Manager::default();
        for slot in 0..6u8 {
            let mut e = m.enemy(slot);
            e.set_status(EnemyStatus::Active);
            e.set_enemy_type(5);
        }
        let b = work_breakdown(&mut m);
        assert_eq!(b.body_pred, 24_856, "10,292+252+3,620+6×1,782");
        assert_eq!(b.dropped, 1, "24,856 > 24,680");
        assert_eq!(b.phase_credit, 176, "5,100+24,856-29,780");
        assert!(b.bogged, "判定面由实测体口径给出");
    }

    /// #199 锚点：把 #192 的**实测体**喂给判定规则，逐帧读数必须是
    /// f1859=false / f1860=true / f1861=true（carry 型）。
    ///
    /// 这是规则层的锚（#195 §2.2 的 R_MEASURED 规则形）；运行时体成本仍是估计值，
    /// 估计式无法区分 f1859/f1860（#195 §0.2 的不可识别性，另测钉住）。
    #[test]
    fn measured_rule_anchors_from_192_bodies() {
        let cfg = lag_config();
        assert_eq!(LAG_BODY_BUDGET_CYCLES, 24_680, "29,780-5,100");
        // f1859：体 23,445（#192 §2）
        let (d0, c0) = lag_decision_measured(&cfg, 23_445, 0);
        assert_eq!((d0, c0), (0, 0), "f1859 不 dropped、无 carry");
        // f1860：体 25,012，超预算 332
        let (d1, c1) = lag_decision_measured(&cfg, LAG_BODY_F1860_MEASURED_CYCLES, 0);
        assert_eq!(d1, 1, "f1860 超预算 ⇒ dropped");
        assert_eq!(c1, 332, "5,100+25,012-29,780");
        // f1861：本帧无体（被 NMI 截断），只有上一帧 carry 332 ⇒ 迟到型 dropped
        let (d2, c2) = lag_decision_measured(&cfg, 0, c1);
        assert_eq!((d2, c2), (1, 0), "f1861 carry ⇒ dropped，debt 由迟到消费");
    }

    /// `BASE_BODY` 必须是实测中位（#185 §4.2），不是 V1 的 18,000，也不能拿 f1860 的
    /// 单帧实测 25,012 当常数——两者含义不同，混用会让每帧都超预算。
    #[test]
    fn base_body_is_measured_median_not_v1_nor_stall_frame() {
        assert_eq!(LAG_BASE_BODY_CYCLES, 14_164, "#189 §5.2 固定段中位之和");
        assert_eq!(LAG_ENEMY_BODY_CYCLES, 1_782, "#189 §5.1 每只中位（4 只 7,126）");
        // 场景体总（4 只）= 14,164 + 4×1,782 = 21,292，必须落在 #185 的样本带内。
        let scene = LAG_BASE_BODY_CYCLES + 4 * LAG_ENEMY_BODY_CYCLES;
        assert_eq!(scene, 21_292, "与 #189 中位 21,363 差 71（0.3%）");
        assert!(
            (LAG_BASE_BODY_MIN_CYCLES..=LAG_BASE_BODY_MAX_CYCLES).contains(&scene),
            "场景体总必须落在实测样本带 [{}, {}] 内",
            LAG_BASE_BODY_MIN_CYCLES,
            LAG_BASE_BODY_MAX_CYCLES
        );
        assert_ne!(
            LAG_BASE_BODY_CYCLES, BASE_FRAME_CYCLES,
            "V1 的 18,000 是粗估底，不是实测体"
        );
        assert_eq!(LAG_BODY_F1860_MEASURED_CYCLES, 25_012, "#186：24,671 窗口 + 341 收尾");
        assert!(
            LAG_BODY_F1860_MEASURED_CYCLES > LAG_BASE_BODY_MAX_CYCLES,
            "f1860 的单帧体在实测样本带之外 ⇒ 它是内容跳动（body jitter），不是每帧常数"
        );
    }

    /// **常数模型无法区分 f1859 与 f1860。**
    ///
    /// 两帧的确定性输入完全相同（同房、同 4 只 type5、`columns=0`、队列 `$07A0=0`），
    /// 模型 total = `NMI_FIXED + body_model` 与帧号无关 ⇒ 两帧的 `dropped` 必然相等：
    /// - 用实测中位体（14,164+4×1,782=21,292）：total = 26,392 < 29,780 ⇒ 两帧都 0；
    /// - 用 f1860 单帧体（25,012）：total = 30,112 ≥ 29,780 ⇒ 两帧都 1。
    /// 因此卡面「f1859=0 且 f1860=1」在常数模型下不可满足；缺口是「逐帧体成本必须来自
    /// 实测（trace）而不能由常数+类型权重推出」。本测试把这条不变量钉住，防止后来者
    /// 调常数把某一帧「凑」出来。
    #[test]
    fn body_pred_follows_190_formula_with_samus_branch() {
        // #190 §5.2：固定段 8,426 + BULLET 252 + SAMUS + N*1,782。
        assert_eq!(LAG_BODY_FIXED_CYCLES, 10_292);
        assert_eq!(lag_body_pred(4, false), 10_292 + 252 + 3_620 + 4 * 1_782);
        assert_eq!(lag_body_pred(4, false), 21_292, "中位口径与 #188 的 body_model 同值");
        assert_eq!(
            lag_body_pred(4, true),
            21_292 - 3_620 + 5_415,
            "Samus.status=Run 时 SAMUS_W 取上界 5,415"
        );
    }

    /// #191 的核心结论：即使把 §5.2 公式逐项算成 `body_pred`，f1859/f1860/f1861
    /// 的**可观测输入完全相同**（4 活跃槽、columns=0、Samus 均在 Run），公式对三帧给同一个值。
    /// 因此「f1859=0/f1860=1/f1861=0」在该公式下不可达（#190 §5 也只在事后取高分位才到 25,012）。
    #[test]
    fn per_frame_formula_gives_identical_body_for_the_three_frames() {
        let a = lag_body_pred(4, true);
        let b = lag_body_pred(4, true);
        let c = lag_body_pred(4, true);
        assert_eq!((a, b, c), (a, a, a));
        // 同输入 ⇒ 同 total ⇒ 同 dropped；三帧判定必然是 (x,x,x)，不可能是 (0,1,0)。
        let cfg = lag_config();
        let total = LAG_INTR_FIXED_CYCLES + a;
        assert!(total < Manager::WORLD_FRAME_CYCLES, "6,000+21,292 < 29,780 ⇒ 三帧都 0");
    }

    #[test]
    fn constant_body_cannot_separate_f1859_and_f1860() {
        let cfg = lag_config();
        let median_body = LAG_BASE_BODY_CYCLES + 4 * LAG_ENEMY_BODY_CYCLES; // 21,292
        let stall_body = LAG_BODY_F1860_MEASURED_CYCLES; // 25,012（已含 4 只的高分位）
        let mut p_median = crate::frame::lag_phase::LagPhase::new(&cfg);
        let mut p_stall = crate::frame::lag_phase::LagPhase::new(&cfg);
        let (mut a, mut b) = (0u32, 0u32);
        for _ in 0..3 {
            a = p_median.decide(&cfg, median_body, 0).dropped;
            b = p_stall.decide(&cfg, stall_body, 0).dropped;
        }
        assert_eq!(
            a, 0,
            "中位体 21,292 ⇒ total 26,392 < 29,780 ⇒ 三帧都不掉（f1860 应为 1）"
        );
        assert_eq!(
            b, 1,
            "f1860 体 25,012 ⇒ total 30,112 ≥ 29,780 ⇒ 三帧都掉（f1859 应为 0）"
        );
    }

    /// 载房窗：不计费（`applied=false`、全 0），与 `account_iteration_work` 的早退同门。
    #[test]
    fn load_window_is_not_applied() {
        let mut m = Manager::default();
        m.room_load_phase = 1;
        let b = work_breakdown(&mut m);
        assert!(!b.applied);
        assert_eq!(b.total, 0);
        assert_eq!(b.frame_cycles, FRAME_CYCLES, "预算常量仍要给出，便于对账");
        assert!(!b.bogged);
    }

    /// 超预算判 bogged：塞满 type9（800）直到 total > FRAME_CYCLES（12 槽 = 18000+9600=27600
    /// 仍不超；换成 12 槽 type9 + 列流 8200 = 35800 超）。
    #[test]
    fn over_budget_sets_bogged() {
        let mut m = Manager::default();
        m.frame_streamed = true;
        for slot in 0..12u8 {
            let mut e = m.enemy(slot);
            e.set_status(EnemyStatus::Active);
            e.set_enemy_type(9);
        }
        let b = work_breakdown(&mut m);
        assert!(b.applied);
        assert!(b.total > b.frame_cycles, "total={} 应 > {}", b.total, b.frame_cycles);
        assert!(b.bogged, "超预算必须与 account_iteration_work 同判");
    }

    /// #201 契约变更：oracle 表启用（`ACTIVE`）时，模型判定只留观测面——
    /// `account_iteration_work` 不再 push 掉帧门（门由帧表在 `frame/engine.rs` 施加，
    /// 二者叠加会双跳）；`work_breakdown().bogged` 仍如实报告模型侧读数。
    #[test]
    fn model_bog_is_observational_when_oracle_active() {
        assert!(crate::frame::lag_oracle_table::ACTIVE, "生成表非空 ⇒ oracle 生效");
        let mut m = Manager::default();
        m.room_load_phase = 0;
        m.frame_streamed = true;
        for slot in 0..12u8 {
            let mut e = m.enemy(slot);
            e.set_status(EnemyStatus::Active);
            e.set_enemy_type(9);
        }
        assert!(work_breakdown(&mut m).bogged, "模型侧仍应报超预算");
        let before = m.iter_gates.len();
        account_iteration_work(&mut m);
        assert_eq!(m.iter_gates.len(), before, "oracle 生效时模型不得再 push 掉帧门");
    }
}

/// #201：生成表与 sidecar 校验的单测（表来自 `frame/lag_oracle_table.rs`，本文件不重算规则）。
#[cfg(test)]
mod tests_lag_oracle_table {
    use crate::frame::lag_oracle_table::{is_lag_in, verify_table_text, TableError, LAG_FRAMES};

    /// 卡面③：启用表后 f1859/f1860/f1861 的门读数。
    ///
    /// #207（`docs/spec/boot-phase-lag.md` §5）：D 集只含 1861，且落到 Rust tick 要 apply −1，
    /// 因此**门落在 1860**、1861 不门、1859 不门。1861 与 1860 不得同时门（会多跳一拍）。
    #[test]
    fn oracle_gates_gameplay_apply_frames_1860_1861() {
        use crate::frame::engine::FrameEngine;
        let mut e = FrameEngine::new();
        e.enable_lag_oracle();
        let mut seen = Vec::new();
        while e.frame_index < 1861 {
            e.tick_frame();
            if (1859..=1861).contains(&e.frame_index) {
                seen.push((e.frame_index, e.lag_gated()));
            }
        }
        // 【#285】e/d 模型：f1860–1861 都是 e 拍（emu 页面静止），f1862 是 d 拍。
        // 旧测试断言 1861 不得被门是 #207 的旧口径；规格 `span-phase-model.md` §1.1
        // 的 emu 页表（1861 相对 1860 0 B）要求 1861 同样跳过世界更新。
        assert_eq!(
            seen,
            vec![(1859, false), (1860, true), (1861, true)],
            "#285：e=[1860,1861] 两拍都跳过，d=1862 放行"
        );
        assert!(e.oracle_drops() >= 2, "累计跳过帧数应 ≥2");
    }

    /// 卡面③①：表 = 全片 gameplay 段 D 集 apply 后的结果。
    ///
    /// 全片 107 帧不能与 21 帧 D 集直接比（boot 3/7/14 被 #207 排除、全片含 26 帧之外的 lag）。
    /// 这里只钉窗口一致性：表在窗口内（tick ≤ 5200）的切片必须等于 D 集（tick ≥ 21 的帧）
    /// 整体 −1，即 18 帧 `D−1`。
    #[test]
    fn table_equals_gameplay_apply_d_set_within_window() {
        let d = [
            3u32, 7, 14, 28, 484, 675, 949, 1138, 1311, 1575, 1861, 1905, 1929, 2139, 2167, 2349, 4521, 4834, 4841,
            5056, 5065,
        ];
        let expected: Vec<u32> = d.iter().copied().filter(|f| *f >= 21).map(|f| f - 1).collect();
        let window: Vec<u32> = LAG_FRAMES.iter().copied().filter(|f| *f <= 5200).collect();
        assert_eq!(window, expected, "窗口切片必须等于 gameplay+apply 后的 D 集");
    }

    /// 卡面③②：二分边界——首帧/末帧命中，前/后一帧与越界不命中。
    #[test]
    fn binary_search_boundaries() {
        let table = [3u32, 7, 14, 28, 1861, 5065];
        assert!(is_lag_in(&table, 3));
        assert!(is_lag_in(&table, 5065));
        assert!(!is_lag_in(&table, 2));
        assert!(!is_lag_in(&table, 4));
        assert!(!is_lag_in(&table, 5064));
        assert!(!is_lag_in(&table, 0));
        assert!(!is_lag_in(&table, u32::MAX));
        assert!(!is_lag_in(&[], 0));
    }

    /// 卡面③③：sha 不符/缺键/帧非法 ⇒ 明确 Err，不静默返回空表。
    #[test]
    fn verify_rejects_bad_sidecar() {
        let movie = "a".repeat(64);
        let trace = "b".repeat(64);
        let good = format!(
            concat!(
                "{{\"rule\":\"x\",\"movie_sha256\":\"{}\",",
                "\"trace_sha256\":\"{}\",\"lag_frames\":[3,7,14]}}"
            ),
            movie, trace
        );
        assert_eq!(verify_table_text(&good, &movie, &trace), Ok(vec![3, 7, 14]));

        let bad_movie = good.replace(&movie, &"c".repeat(64));
        assert_eq!(
            verify_table_text(&bad_movie, &movie, &trace),
            Err(TableError::MovieShaMismatch)
        );
        let bad_trace = good.replace(&trace, &"d".repeat(64));
        assert_eq!(
            verify_table_text(&bad_trace, &movie, &trace),
            Err(TableError::TraceShaMismatch)
        );

        let no_frames = format!(
            concat!("{{\"movie_sha256\":\"{}\",\"trace_sha256\":\"{}\"}}"),
            movie, trace
        );
        assert_eq!(
            verify_table_text(&no_frames, &movie, &trace),
            Err(TableError::MissingFrames)
        );

        let bad_frame = good.replace("[3,7,14]", "[3,x,14]");
        assert_eq!(
            verify_table_text(&bad_frame, &movie, &trace),
            Err(TableError::BadFrame("x".into()))
        );

        let unsorted = good.replace("[3,7,14]", "[7,3,14]");
        assert_eq!(verify_table_text(&unsorted, &movie, &trace), Err(TableError::NotSorted));
    }
}

#[cfg(test)]
mod tests_311_iteration_count {
    use super::*;

    /// #311：续段拍（例程体内 WaitNMIPass/SpinWait 冻结）不是新的 MainLoop 入口。
    /// 可注入起点：`title_cursor==0xFF`（迭代内完成拍）/ 普通起点——不写死帧号。
    #[test]
    fn continuation_tick_is_not_counted_as_new_iteration() {
        crate::frame::rom_trace::enable();
        // 续段拍：0xFF 完成拍（迭代尚未返回 MainLoop）
        let mut m = Manager::default();
        m.title_cursor = 0xFF;
        let _ = crate::frame::rom_trace::take();
        main_loop_iter(&mut m);
        assert_eq!(crate::frame::rom_trace::take().uip, 0, "续段拍不应计入 uip");
        // 普通拍：cursor=0/相位一致=新迭代入口
        m.title_cursor = 0;
        m.title_cursor_phase = 0;
        crate::frame::rom_trace::enable();
        let _ = crate::frame::rom_trace::take();
        main_loop_iter(&mut m);
        assert_eq!(crate::frame::rom_trace::take().uip, 1, "普通拍应计 1 次 uip");
    }
}

#[cfg(test)]
mod tests_startup_powerup_slots {
    use super::*;

    /// Startup 0 臂把两槽 PowerUp 标 $FF（SpawnPowerUp 以 `cmp #$FF` 判空）。
    /// v-s3-pickup：该写此前**零覆盖**。注意变异实测：把本处 `0xFF` 改成 `0x00`
    /// 要在本测里真正**看见**它，必须挡住后续
    /// `world_more_init → setup_room → delete_offscreen_room_sprites` 的 ⑫ 段重标：
    /// 把两槽 `hi` 置 1（≠ 当前名表 nt）即可令 ⑫ 早退。变异实测（本形）：
    /// 生产 `cell.kind = 0xFF` → `0x00` ⇒ 1287 passed / 1 failed（本测红）。
    #[test]
    fn startup_marks_both_power_up_slots_empty() {
        let mut m = Manager::default();
        for i in 0..2 {
            if let Some(c) = m.room_sprites.power_up_mut(i) {
                c.kind = 0x05;
                c.hi = 1; // ≠ nt(0)：挡住 ⑫ 段重标，使本测看到 Startup 自己的写
            }
        }
        assert_eq!(m.main_routine(), 0, "默认走 Startup 臂");
        game_main_routine(&mut m);
        for i in 0..2 {
            assert_eq!(
                m.room_sprites.power_up(i).map(|c| c.kind),
                Some(0xFF),
                "第 {i} 槽必须在 Startup 后被标空"
            );
        }
    }
}
