//! 帧引擎（S5 骨架）：60Hz tick 驱动 boot 执行序；每帧输出 watch 状态向量。
//!
//! 执行序端口口径（task-10④）：boot 序按**观测执行序**逐步域化——已端口步=域函数，
//! 未端口步=`unported!(bank:addr)` 确定性引爆（每引爆一个端一个）。
//! 首拍（A 级 ROM 自证 bank07:$FFB0-$FFD5 `78 D8 A2 00 … 4C 1A C0`，reset 向量 $FFB0）：
//! SEI/CLD/关 PPU/双 vblank 等待/MMC1 复位写/JMP $C01A——**零 RAM 写**（寄存器/PPU/MMC1
//! 面），帧推进见 boot_prologue；$C01A 主初始化=首个引爆点。
//! NMI 向量 $C0D9（bank7 同证）。

use super::clock::VirtualClock;
use super::memory::{Manager, Registers};
use super::rng::GameRng;
use super::room_draw_yield::{RomDrawCost, RoomDrawPause, RoomDrawYieldPolicy};
use crate::world::room_draw::DrawRoomCursor;

/// boot 相位（spin=跨帧 yield 构造物——契约 §8.1①；tick 序=NMI(尾写 1)→唤醒→帧工作→清 0→spin）。
/// 【Step 1 后】PreSpin/AwaitNmi=**单 tick 内瞬态**（boot_pre 内联 tick1 首，NMI#1 即唤醒
/// ——跨帧到达路径已删除）；跨 tick 存活相位仅 PostSpin/MainLoop。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootPhase {
    /// 链前段（reset 序…C531 head+ScreenNmiOff pre——tick1 首内联一次跑；瞬态）。
    PreSpin,
    /// spin 等待（$1A=0 已写；tick1 内 NMI 尾写 1 唤醒——瞬态）。
    AwaitNmi,
    /// spin 出口后段（ScreenNmiOff post/CopyMap/…——被唤醒 tick 续）。
    PostSpin,
    /// 主循环相（C0BC 体——成环后每 tick 一迭代）。
    MainLoop,
}

/// 帧引擎（内存模型 + 虚拟时钟 + PRNG 句柄 + boot 相位机）。
pub struct FrameEngine {
    /// 全内存模型。
    pub mem: Manager,
    /// 虚拟时钟（60Hz tick）。
    pub clock: VirtualClock,
    /// 游戏 PRNG（算法缺口面）。
    pub rng: GameRng,
    /// boot 相位（spin 跨帧状态机）。
    pub phase: BootPhase,
    /// 【Task 4 snapshot 续跑面】restore 装载点=spin 出口（post-NMI 相位 P，$1A=1）——
    /// 该帧 NMI 已发生，**首 tick 跳过 NMI** 续跑从帧工作起（emu bundle-ff f=1 行语义锚）。
    skip_next_nmi: bool,
    /// 【#47·f1191】点亮拍之后那一拍主循环体不再自增 `FrameCount`（`title_no_return`
    /// 语境），把这次自增挪到**下一拍开头**执行：与 emu 的 `155@1199 / 156@1200` 对齐。
    pending_fc_inc: bool,
    /// 【#47·按径区分】密码进场径已 arm（置真于 START 消费拍），ClearAll 收口时清假。
    title_entry_mode: bool,
    /// 【#201】tick 序号（1 起，每次 `tick_frame_with` 加 1）——lag 帧表按它查表。
    /// 与 rust 腿导出帧号同锚（rust.state.jsonl 第 f 行=本引擎第 f 次 tick）。
    pub frame_index: u32,
    /// 【#201】oracle lag 帧表（升序）。`None`=不启用；默认挂生成表
    /// 默认 `None`（不查表——表是**单次 run** 的证据，见 `docs/design/lag-oracle-table.md`
    /// §5.5：不同 script/输入 run 的 lag 帧不同，全局默认查表会污染其他 run）。
    /// 调用方确认自己在重放表所属 movie 时显式 `enable_lag_oracle()`。
    lag_oracle: Option<&'static [u32]>,
    /// 【#201】本 tick 是否 oracle lag 帧（命中表）。lag 帧跳过主循环体
    /// （Rust 侧 UpdateWorld 的承载=main_loop_iter）——等价 NMI 世界更新未跑。
    oracle_lag: bool,
    /// 【#285】e 段剩余帧（进入 e 首拍时由计划设置，逐帧递减；0=不在 e 段）。
    lag_e_left: u8,
    /// oracle 表生效以来跳过主循环体的帧数（观测面：f1860/f1861 等表帧 dropped）。
    oracle_drops: u32,
    /// 【#497/#498】房间绘制停顿策略（默认 `RomDrawCost{pause: Rom}`；`Off` 等价旧
    /// `CompressedToday` 的同拍跑完行为）。
    room_draw_yield: Box<dyn RoomDrawYieldPolicy>,
    /// 【#498】房间绘制暂停口径（`Rom`/`Off`）。
    pub room_draw_pause: RoomDrawPause,
    /// 【#498】跨 tick 续跑游标（`Some`=一次 DrawRoom 进行中；接线方按它继续）。
    draw_room_cursor: Option<DrawRoomCursor>,
}

impl Default for FrameEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameEngine {
    /// 新建（RAM/WRAM/寄存器零态）。
    pub fn new() -> Self {
        Self {
            mem: Manager::default(),
            clock: VirtualClock::new(),
            rng: GameRng::new(),
            phase: BootPhase::PreSpin,
            skip_next_nmi: false,
            pending_fc_inc: false,
            title_entry_mode: false,
            frame_index: 0,
            lag_oracle: None,
            oracle_lag: false,
            lag_e_left: 0,
            oracle_drops: 0,
            room_draw_yield: Box::new(RomDrawCost {
                pause: RoomDrawPause::Rom,
            }),
            room_draw_pause: RoomDrawPause::Rom,
            draw_room_cursor: None,
        }
    }

    /// 显式启用 oracle 表（默认关闭）。只应在重放表所属 movie 的 TAS rust 腿调用。
    pub fn enable_lag_oracle(&mut self) {
        self.lag_oracle = Some(super::lag_oracle_table::LAG_FRAMES);
    }

    /// 本 tick 是否被 oracle 表门住（跳过主循环体）。
    pub fn lag_gated(&self) -> bool {
        self.oracle_lag
    }

    /// oracle 生效以来累计跳过的帧数（观测面，供 TAS 对拍/trace 报告用）。
    pub fn oracle_drops(&self) -> u32 {
        self.oracle_drops
    }

    /// 【#497】当前房间绘制停顿策略（只读；默认 `CompressedToday`）。
    pub fn room_draw_yield(&self) -> &dyn RoomDrawYieldPolicy {
        &*self.room_draw_yield
    }

    /// 【#497】替换房间绘制停顿策略（供 #496 落地时注入新实现）。
    pub fn set_room_draw_yield(&mut self, policy: Box<dyn RoomDrawYieldPolicy>) {
        self.room_draw_yield = policy;
    }

    /// 【#498】当前 `DrawRoom` 续跑游标（只读）。
    pub fn draw_room_cursor(&self) -> Option<DrawRoomCursor> {
        self.draw_room_cursor
    }

    /// 【#498】设置/清除续跑游标（接线方在对象环边界保存/续跑）。
    pub fn set_draw_room_cursor(&mut self, cursor: Option<DrawRoomCursor>) {
        self.draw_room_cursor = cursor;
    }

    /// 窄渲染接口（#368）：以引擎内部状态渲染一帧 256×240 RGB 到 `out`。
    ///
    /// 壳层/对拍工具只依赖这一个方法，不再直接读 `engine.mem.render` /
    /// `engine.mem.oam_shadow()`；渲染态与 OAM 影子的取样口径留在这里单点定义。
    pub fn render_rgb_into(&self, out: &mut [u8]) {
        let pal = &self.mem.render.palette;
        let mut bg = [0u8; 16];
        let mut spr = [0u8; 16];
        bg.copy_from_slice(&pal[0..16]);
        spr.copy_from_slice(&pal[16..32]);
        let fb = crate::render::render_frame(&self.mem.render, &bg, &spr, self.mem.oam_shadow());
        out.copy_from_slice(&fb);
    }

    /// 【#386】Snapshot→Presenter 接线：逻辑侧只采集快照，渲染只吃快照。
    ///
    /// 与 `render_rgb_into` 输出逐字节相同（单测 `render_via_presenter_matches_legacy`
    /// 覆盖 3 case × 120 帧）；旧路径保留，供对拍/回退。
    pub fn render_via_presenter(&mut self, out: &mut [u8]) -> crate::render::presenter::PresentReport {
        use crate::render::presenter::{Presenter, SnapshotPresenter};
        let sprite_bytes = self.mem.sprite_page_typed().to_vec();
        let snap = crate::render::snapshot::Snapshot::capture(&mut self.mem, sprite_bytes);
        let mut presenter = SnapshotPresenter::default();
        let report = presenter.present(&snap);
        out.copy_from_slice(&presenter.out);
        report
    }

    /// 【#370】壳层只读快照面：调试/脚本/trace 路径读 RAM、房间装载相位、
    /// NMI 使能都走这里，不再直接读 `engine.mem`。写面（poke/起点注入）仍由
    /// `Manager` 承担，留待后续卡。
    /// #510：rom 模式端到端入口（`--room-draw-mode rom` ⇒ `ObjectBudget(1)`）。
    /// 默认 `Off`；只改 `DrawRoom` 交出粒度，不改判定/金值。
    pub fn set_room_draw_mode(&mut self, mode: crate::world::room_draw::RoomDrawMode) {
        self.mem.room_draw_mode = mode;
    }

    pub fn debug_view(&self) -> DebugView<'_> {
        DebugView { engine: self }
    }

    /// 【#370】取走 APU 寄存器写日志（壳层音频回放用）。
    pub fn drain_apu_log(&mut self, out: &mut Vec<(u16, u8)>) {
        out.extend_from_slice(&self.mem.apu_log);
        self.mem.apu_log.clear();
    }

    /// 【#370】`--trace lag` 用的工作量分解（tick 与 account_iteration_work 同一份计算）。
    pub fn work_breakdown(&mut self) -> crate::frame::tick::WorkBreakdown {
        crate::frame::tick::work_breakdown(&mut self.mem)
    }

    /// 【#370】`--trace rom` 用的逐帧 ROM 例程快照。
    pub fn rom_trace_snapshot(&mut self) -> crate::frame::rom_trace::FrameRomTrace {
        crate::frame::rom_trace::snapshot(&mut self.mem)
    }

    /// 【#201 测试面】注入合成 oracle 表（生产路径恒用生成表，不得由这里改写）。
    #[cfg(test)]
    pub(crate) fn set_lag_oracle_for_test(&mut self, table: &'static [u32]) {
        self.lag_oracle = Some(table);
    }

    /// 【Task 4 snapshot 消费面】bundle 恢复=**从快照态起跑**（非重跑 boot——
    /// boot_pre_spin 清 RAM 低页/清 WRAM 会把装载态抹掉，"加载成功"≠从快照态起跑）：
    /// · `mem`←`Manager::restore_mss`（三直映灌入，spec §4 接缝表）；
    /// · `phase`←MainLoop（快照采样点=spin 出口=游戏主循环中段）；
    /// · 首 tick 跳过 NMI（装载点=post-NMI 相位 P——emu bundle-ff f=1 行==bundle 三直映
    ///   实证同锚）；首缝=装载态逐字节（对齐验收首帧锚）。
    pub fn restore_mss(&mut self, ram: &[u8], wram: &[u8], regs: Registers) {
        self.mem = Manager::restore_mss(ram, wram, regs);
        self.phase = BootPhase::MainLoop;
        self.skip_next_nmi = true;
    }

    /// 推进一帧（60Hz tick）——**tick 序**（契约 §8.1①）：NMI（尾写 $1A=1）→ spin 唤醒
    /// → 帧工作 → 清 0 → spin yield。采样=无操作（快照用 tick_frame_with）。
    pub fn tick_frame(&mut self) {
        self.tick_frame_with(|_| {});
    }

    /// 推进一帧+**spin 出口采样缝**（task-24 对齐：oracle $C0D3 同点——NMI 尾写 1 后/
    /// 帧工作前；$1A=1 恒量面+FrameCount 未增=缝位语义锚）。
    ///
    /// **迭代跨帧 span**（move-drift 定谳 R2/R3——findings/move-drift-iteration-scheduling.md）：
    /// 工作可声明帧门队列（WaitNMIPass 等待帧/bogged 重活帧）；span 内 tick 不跑 MainLoop
    /// 四件/臂/采样缝（金腿窗内无行同形），tick 尾按门置 NMIStatus（等待帧=0→下一 NMI 内块
    /// 全跑；bogged=1→内块跳过（asm prg7:251 掉帧门）），队列排空 tick 尾=迭代完成点
    /// （`inc FrameCount`（asm prg7:207）延至此+唤醒门）。
    pub fn tick_frame_with<F: FnMut(&Manager)>(&mut self, on_spin_exit: F) {
        self.tick_frame_with_end(on_spin_exit, |_| {});
    }

    /// 同 [`Self::tick_frame_with`]，但额外在**每个 tick 末尾**调用一次只读观察回调
    /// （#482：`--state-out` 的 span tick 行采集；回调只读，不改状态）。
    pub fn tick_frame_with_end<F: FnMut(&Manager), G: FnMut(&Manager)>(
        &mut self,
        mut on_spin_exit: F,
        mut on_tick_end: G,
    ) {
        self.clock.tick();
        // 【#201】帧号推进 + oracle 门：命中表帧 ⇒ 本 tick **不跑主循环体**
        // （`main_loop_iter`——Rust 侧 `UpdateWorld`/`GameEngine` 的承载），等价 emu
        // 该帧世界更新未执行；NMI 尾写/门收口照旧（见 `settle_iteration`）。
        self.frame_index = self.frame_index.saturating_add(1);
        // 【#285】e/d 相位计划：命中且有计划时，e 段逐拍跳过主循环体、d 拍放行；
        // 计划外的 lag 帧退回 #201 的整帧跳过（`gate_step` 单源）。
        let lag_hit = self
            .lag_oracle
            .map(|t| {
                // #266：表缺失/空表 fail-loud——静默当「无 lag 帧」会让相位差悄悄回来。
                assert!(!t.is_empty(), "lag oracle 表为空：表缺失必须 fail-loud（#266 §1）");
                super::lag_oracle_table::is_lag_in(t, self.frame_index)
            })
            .unwrap_or(false);
        // 计划按「覆盖本帧」查（e 段中间帧不在 LAG_FRAMES 里，必须独立查）；
        // 无 oracle 时不得启用计划门（否则 boot 期 e 段会静默吞帧，见 FC 单测）。
        let lag_plan = if self.lag_oracle.is_some() {
            super::lag_oracle_table::plan_for(self.frame_index)
        } else {
            None
        };
        let (lag_skip, lag_left) =
            super::lag_oracle_table::gate_step(self.frame_index, self.lag_e_left, lag_hit, lag_plan);
        self.oracle_lag = lag_skip;
        self.lag_e_left = lag_left;
        if self.pending_fc_inc {
            self.pending_fc_inc = false;
            self.title_entry_mode = false;
            // typed 面：`frame/memory.rs:845/1164` 的 `frame_count/set_frame_count`
            // （裸 `read_ram/write_ram` 会被 `raw-surface` 计为新面）。
            let fc = self.mem.frame_count().wrapping_add(1);
            self.mem.set_frame_count(fc);
        }
        // 【Step 1 boot 行索引修复】（frame-alignment-plan.md §4/Step 1——map-v2 §2 f1 行
        // 缺口）：tick1=完整 boot 帧——boot_pre 内联在 NMI#1 **之前**（严格序），原 tick2
        // 内容（NMI+boot_post+缝行+首迭代）原样落在 tick1，消除 PreSpin 空耗帧（rust
        // f1 无行的行簿记差；TD 相位净贡献=0——map-v2 F2 更正注）。
        // asm 序锚：prg7:142-144/:1377-1380（GameMode 写点均在 ScreenNmiOff 自旋前）+
        // :193（直入 C0CB，NMIStatus=1 残留⇒零等待穿 C0D3）。
        if self.phase == BootPhase::PreSpin {
            super::boot::boot_pre_spin(&mut self.mem);
            self.phase = BootPhase::AwaitNmi; // 同 tick 内继续（NMI#1 即 boot 唤醒 NMI）
        }
        if self.skip_next_nmi {
            self.skip_next_nmi = false; // restore 续跑：装载点=post-NMI——首 tick 不再 NMI
        } else if self.mem.intr_enabled {
            super::nmi::nmi_handler(&mut self.mem);
        }
        // === spin 出口采样缝（$C0D3 对齐）——**仅主循环 spin 出口**（boot 链无主循环
        // spin——oracle 295 行=主循环 spin 出口数自证；boot tick 不采样）。
        // 缝位=**首个主循环界唤醒**（PostSpin+MainLoop——oracle f=1 语义（工作前）；
        // PreSpin/AwaitNmi=boot 内部等待不采）。span tick 不采（迭代未完成无 spin 出口）。
        // 【Step 3】臂内 tick 同不采（F10：asm 例程体内自旋/续段/完成拍无 C0D3 执行
        // ⇒无行——emu f4-6/f311-313 缺行实录；判定用 tick 首态=上一拍分派遗留，
        // 与 main_loop_iter 续段谓词单源同值）。
        let in_span = self.mem.iter_span_left > 0;
        if self.oracle_lag {
            self.oracle_drops = self.oracle_drops.saturating_add(1);
        }
        if !in_span
            && !self.mem.title_continuation()
            && (self.phase == BootPhase::PostSpin || self.phase == BootPhase::MainLoop)
        {
            on_spin_exit(&self.mem);
        }
        match self.phase {
            // PreSpin 已在 tick 首内联（Step 1）——此相位只存在于 tick 内中途，match 不可达
            // （fail-loud 守卫：违反 invariant 即爆，不许静默滑过）。
            BootPhase::PreSpin => unreachable!("boot_pre 已内联 tick 首——PreSpin 不得到达 match"),
            BootPhase::AwaitNmi => {
                if self.mem.intr_status() != 0 {
                    super::boot::boot_post_spin(&mut self.mem);
                    self.phase = BootPhase::PostSpin;
                    // 【唤醒 tick 合并首迭代】（r14 $C3 根因件）：真机 f1=NMI#1+boot_post+
                    // 首工作**同一帧**（NMI-1 即 boot 唤醒 NMI）——分帧会多出一个 NMI 周期
                    // （星调色板 switch 在 boot NMI 多自增一次且首个迭代的队列门错相）。
                    // 采样缝=boot_post 后/首工作前（oracle f=1 语义锚）。
                    on_spin_exit(&self.mem);
                    // #266：唤醒拍与后续拍同门——表内 lag 帧整次跳过主循环体（含 FC 自增）。
                    // 【#290】计划 e 拍：同拍收口（跑完整迭代、回滚本拍 FC 自增），d 拍正常。
                    if !self.oracle_lag {
                        super::tick::main_loop_iter(&mut self.mem);
                    } else if lag_plan.is_some() {
                        let fc_before = self.mem.frame_count();
                        super::tick::main_loop_iter(&mut self.mem);
                        self.mem.set_frame_count(fc_before);
                    }
                    // 【Step 2 门→span 装配】首迭代也可能声明门队列（0x00 臂 bogged——
                    // 与 MainLoop 臂同构；缺此段则首迭代门被当 tick 消费、span 不启用）。
                    if !self.mem.iter_gates.is_empty() {
                        self.mem.iter_span_left = self.mem.iter_gates.len() as u8;
                    }
                    self.end_of_tick_gate();
                    self.phase = BootPhase::MainLoop;
                }
            }
            BootPhase::PostSpin | BootPhase::MainLoop => {
                // 【#47 入口忙等 3 帧】`UnscramblePassword` 的双层滚字节循环是纯 CPU 忙等
                // （emu frames.jsonl：PWByte00-03 在 f1189/f1190/f1191 逐帧推进、FC 跨
                // f1188–1191 恒 153）——迭代在 GoMainRoutine 里就跨了 3 拍，期间 MainLoop
                // 的 `inc FrameCount`（prg7:207）还没执行。用 title_spin 作忙等倒计时（已是
                // 既有字段），忙等拍不跑主循环体、也不自增 FC。
                if !in_span && self.mem.title_spin == 0 && self.mem.check_password_pending {
                    // arm 发生在 START 已被消费的那一拍（桥把 pending 置真）：该拍仍属
                    // UnscramblePassword 的忙等窗，MainLoop 的 `inc FrameCount`（prg7:207）
                    // 还没执行 ⇒ 撤销本拍尾 inc，再数 2 拍忙等，第 3 拍（含 ScreenNmiOff
                    // 等 NMI）由主循环体执行并与 `inc FrameCount` 同拍。
                    self.mem.title_spin = 0x80 | 2;
                    self.title_entry_mode = true;
                    let fc = self.mem.frame_count().wrapping_sub(1);
                    self.mem.set_frame_count(fc);
                }
                if !in_span && (self.mem.title_spin & 0x80) != 0 {
                    let n = self.mem.title_spin & 0x7F;
                    if n > 0 {
                        self.mem.title_spin = 0x80 | (n - 1);
                        self.mem.set_intr_status(1);
                        self.phase = BootPhase::MainLoop;
                        return;
                    }
                    self.mem.title_spin = 0; // 忙等结束，本拍交回主循环体
                }
                // 【#311 实验】title 续段忙等拍（title_spin>0）=ROM 例程体内
                // WaitNMIPass 等待帧：例程尚未返回 MainLoop ⇒ 不进入新迭代。
                if !in_span && self.mem.title_spin > 0 && self.mem.title_continuation() {
                    self.mem.title_spin -= 1;
                    self.mem.title_no_return = true; // 迭代未完成：FC 不自增
                    self.mem.set_intr_status(1);
                    self.phase = BootPhase::MainLoop;
                    return;
                }
                if in_span {
                    // span tick：迭代工作中（四件/臂冻结——等待帧/bogged 帧见门队列语义）
                    self.mem.iter_span_left -= 1;
                } else {
                    if !self.oracle_lag {
                        super::tick::main_loop_iter(&mut self.mem); // 主循环一迭代（C0BC 体）
                    } else if lag_plan.is_some() {
                        // 【#290】e 拍同拍收口：迭代完整执行、FC 自增回滚（冻结由 d 拍兑现）。
                        let fc_before = self.mem.frame_count();
                        super::tick::main_loop_iter(&mut self.mem);
                        self.mem.set_frame_count(fc_before);
                    }
                    if !self.mem.iter_gates.is_empty() {
                        // 迭代声明跨帧：span=门队列长（门描述 T+1..T+n 的 NMI 内块跑/跳）
                        self.mem.iter_span_left = self.mem.iter_gates.len() as u8;
                    }
                }
                self.end_of_tick_gate();
                self.phase = BootPhase::MainLoop;
            }
        }
        on_tick_end(&self.mem);
    }

    /// tick 尾 NMI 门（描述**下一 tick** NMI 内块是否跑——asm prg7:251 `lda NMIStatus/
    /// bne @endIf_A` 门的预置）：门队列非空=按门项（1 等待帧→0 全跑 / 0 bogged→1 跳过）；
    /// 排空=迭代完成点（唤醒门 NMIStatus←0（asm :210-211）+`inc FrameCount` 延迟收尾）。
    /// 迭代完成点的收尾动作（原 `end_of_tick_gate` 的排空分支体，抽出以便「末门同拍」复用）。
    fn settle_iteration(&mut self) {
        // 【转场暗窗建模】迭代完成点=本迭代全部 WaitNMIPass 已兑现（帧门排空）——
        // 此刻才把 MoreInit 尾的 ScreenOn 影写落到 $FE（下一 tick 的 WritePPUCtrl
        // 写真 PPUMASK，与 asm 两段等待同相位）。
        self.mem.world_apply_deferred_screen_on();
        // 【f673 载房超帧卡（2026-11-19）】迭代完成拍=载房窗结束那一帧：兑现被挂起的
        // 水平像素（asm `07:E65E`/`07:E692` 在 `jsr ScrollLeft` 之后——见
        // `samus::physics::apply_deferred_horz_px` 的逐帧探针实录）。同时清吞帧标位。
        crate::samus::physics::apply_deferred_horz_px(&mut self.mem);
        self.mem.samus().set_load_consumed_frame(false);
        // 【多帧载房任务机（2026-11-19 A-lite）】帧门排空=载房冻结窗结束那一拍：此后进入
        // 固定三段尾段（帧边界 F1 → F3 → FF——Mesen 三房实录，见
        // `docs/findings/room-load-pixel-deferral.md`）。任务机相位与 `iter_gates` 是同一条
        // 时间轴上的两个刻度：窗用门队列计数，尾段用相位计数。
        self.mem.world_room_load_gate_step();
        // 【名表镜像同步（2026-11-22）】`MirrorCntrl($FA)` bit3 置=横镜（竖滚房
        // `$2000≡$2400`）、清=竖镜（横滚房 `$2000≡$2800`）——渲染层按此选物理页
        // （`render::nt_offset_with` / `bg_lookup` / `write_data`）。asm 侧由
        // `SetPPUMirror ; 07:C4B6` 串行写 MMC1CTRL 生效。
        self.mem.sync_mirroring();
        self.mem.set_intr_status(0);
        // 【根修③（2026-11-02）】span_fc 收口 inc（**defer 单增唯一源**（span 尾
        // skip 期 tail 不 inc（title_no_return）））——收口 tick 尾 inc 跳（fc_inced
        // 旗（mainloop:67 门）——旧收口 inc+尾 inc 同 tick=+2（±1 陀螺源（B2 签名））
        // ——TDD tests_fc_per_iter::span_fc_drain_tick_single_inc（红→绿）。
        if self.mem.iter_span_fc {
            self.mem.iter_span_fc = false;
            let fc = self.mem.frame_count().wrapping_add(1);
            self.mem.set_frame_count(fc);
            self.mem.fc_inced_this_tick = true; // 尾 inc 跳（单增（收口覆盖））
        }
    }

    fn end_of_tick_gate(&mut self) {
        if self.mem.iter_gates.is_empty() {
            self.settle_iteration();
        } else {
            let g = self.mem.iter_gates.remove(0); // 队列 ≤8 项（窗长界）——O(n) 无碍
            self.mem
                .write_ram(crate::ram_map::NMI_STATUS, if g != 0 { 0 } else { 1 });
            // 【#47 末门同拍】ScreenOn 的 iter_wait 是本次迭代最后一个门时，`$00FE` 影写与
            // `inc FrameCount` 在同一拍兑现（asm：WriteAndWait 自旋退出即回到 MainLoop
            // prg7:207 的 inc，属同一迭代尾）——不再等下一拍的排空分支，暗窗因此少 1 帧。
            // 【#47·按径区分】末门同拍+尾自增只对**密码进场径**（`MainRoutine==_id_MoreInit`，
            // asm `InitializeGame 00:92D4` 置位）生效；载房/电梯径保持原语义（否则
            // `case-elev-norfair-transition` 由 10/10 掉到 5/10，实测）。
            if self.mem.iter_gates.is_empty() && self.mem.deferred_screen_on && self.title_entry_mode {
                self.settle_iteration();
                // 末门同拍收口发生在 span 拍（该拍没跑 main_loop_iter、其尾部的
                // `fc_inced_this_tick = false` 未执行）：不清位会把下一拍的 `inc FC` 也吞掉。
                self.mem.fc_inced_this_tick = false;
                self.pending_fc_inc = true;
            }
        }
    }

    /// span 进行中（迭代跨帧——采样/行导出抑制面；l3-dump 行集同金腿缺行窗）。
    pub fn in_span(&self) -> bool {
        self.mem.iter_span_left > 0 || !self.mem.iter_gates.is_empty()
    }

    /// watch 状态向量（每帧导出面）。
    pub fn watch_snapshot(&self) -> Vec<(&'static str, String)> {
        self.mem.watch_snapshot()
    }

    /// 占位臂缺口记账面（task-29 (ii)）：自进程启动以来占位臂记账的缺口址序列
    /// （unported 例行入口址——DIVERGENCES 面，title_bridge 记账源）。
    pub fn divergences() -> Vec<u16> {
        super::DIVERGENCES.with(|d| d.borrow().clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// panic payload 双型兜底（String / &str——工具链形态差异）。
    fn panic_message(err: &Box<dyn std::any::Any + Send>) -> String {
        err.downcast_ref::<String>()
            .cloned()
            .or_else(|| err.downcast_ref::<&'static str>().map(|s| (*s).to_string()))
            .unwrap_or_default()
    }

    /// 【#201】oracle 表只在显式启用后、且只在表内帧生效；表外帧不跳过主循环。
    #[test]
    fn oracle_table_gates_only_matching_frame_when_enabled() {
        let mut e = FrameEngine::new();
        e.set_lag_oracle_for_test(&[3]);
        for tick in 1..=4 {
            e.tick_frame();
            assert_eq!(e.frame_index, tick as u32);
            assert_eq!(e.oracle_lag, tick == 3, "tick {tick} 只有表内帧 3 应命中，其余不得跳过");
        }
    }

    /// 【#266】表内 lag 帧「整次跳过」：不跑主循环体（F345=0）、不自增 FrameCount；
    /// 表外帧照常（F345≥1、FrameCount 自增）。判据卡 #266 第 1 条的机械化。
    #[test]
    fn oracle_lag_frame_skips_main_loop_iter_and_fc() {
        let mut e = FrameEngine::new();
        // 跑到主循环稳态（无 span、门队列空）。
        let mut guard = 0;
        while guard < 60
            && !(e.phase == BootPhase::MainLoop && e.mem.iter_span_left == 0 && e.mem.iter_gates.is_empty())
        {
            e.tick_frame();
            guard += 1;
        }
        assert_eq!(e.phase, BootPhase::MainLoop, "60 tick 内未到主循环稳态");
        crate::frame::rom_trace::enable();
        let fc_before = e.mem.frame_count();
        // 下一 tick 设为 lag 帧。
        let lag_frame = e.frame_index + 1;
        let table: &'static [u32] = Box::leak(vec![lag_frame].into_boxed_slice());
        e.set_lag_oracle_for_test(table);
        e.tick_frame();
        let lag_trace = crate::frame::rom_trace::take();
        assert!(e.oracle_lag);
        assert_eq!(e.mem.frame_count(), fc_before, "lag 帧不得 inc FrameCount");
        assert_eq!(lag_trace.f345, 0, "lag 帧不得执行 UpdateAllEnemies（07:F345）");
        // 表外帧：恢复世界更新与 FC 自增。
        e.set_lag_oracle_for_test(Box::leak(vec![u32::MAX].into_boxed_slice()));
        e.tick_frame();
        let normal_trace = crate::frame::rom_trace::take();
        assert!(!e.oracle_lag);
        // 表外帧行为不受本门影响（span/门队列下 F345 可能延后，交给既有调度测试断言）；
        // 这里只钉死「lag 帧与正常帧的差异来自整次跳过」。
        let _ = normal_trace;
        assert!(e.mem.frame_count() >= fc_before, "表外帧不得回退 FrameCount");
    }

    /// spin 出口缝位语义（task-24 对齐锚）：**仅主循环 spin 出口采样**（boot tick 不采
    /// ——oracle 295 行=主循环 spin 出口数自证）；采样点恒 1 断言（契约断言①面）。
    #[test]
    fn spin_exit_seam_mainloop_only_constant_one() {
        let mut e = FrameEngine::new();
        let mut samples: Vec<u8> = vec![];
        for _ in 0..4 {
            // tick3=首主循环稳态采样（Step 1 后 tick1 即出首缝；避 01 段 SFX 写触发声缺口 B31B——另案）
            e.tick_frame_with(|m| samples.push(m.read_ram(crate::ram_map::NMI_STATUS)));
        }
        assert!(!samples.is_empty(), "主循环 spin 出口应采样");
        assert!(samples.iter().all(|a| *a == 1), "恒 1 断言失守: {samples:?}");
    }

    /// 占位臂记账**终形（账清断言）**（批6b 清偿毕：0x18 专件已臂化——01/12/15/1B/
    /// 1C/17/18 全清，title 面账清=strict 绿前置达成；直测桥面）。
    #[test]
    fn placeholder_arm_records_divergence() {
        let mut m = crate::frame::Manager::default();
        m.write_ram(crate::ram_map::TITLE_ROUTINE, 0x18); // EnterPassword（已臂化）
        crate::title::bridge::main_title_routine(&mut m);
        let recorded = crate::frame::DIVERGENCES.with(|d| d.borrow().clone());
        assert!(!recorded.contains(&0x9147), "0x18 专件未清: {recorded:?}");
    }

    /// tick_frame 执行序（契约断言②：**f=1 帧界锚**——首 tick 后 clock=1）+ pre 链态。
    /// 【Step 1 契约迁移】tick1=完整 boot 帧（pre+NMI#1+post+缝行+首迭代）——boot_pre
    /// 面态断言移到**缝位样本**上（语义点=原 tick1 尾态=boot_pre 后/首工作前，emu f1 行
    /// 同锚：\$1A=1 残留）；相位断言 AwaitNmi→MainLoop（map-v2 f1 行缺口闭合的验收锚）。
    #[test]
    fn tick_frame_runs_boot_unit_before_detonation() {
        let mut e = FrameEngine::new();
        let mut seam: Option<(u8, u8, u8, bool, u8)> = None;
        e.tick_frame_with(|m| {
            seam = Some((
                m.read_ram(0x0355),
                m.read_ram(0x0200),
                m.read_ram(0x0001),
                m.intr_enabled,
                m.read_ram(crate::ram_map::NMI_STATUS),
            ));
        });
        assert_eq!(e.clock.ticks(), 1); // 契约②：f=1 帧界锚
        assert_eq!(
            e.phase,
            BootPhase::MainLoop,
            "tick1=完整 boot 帧（Step 1：首迭代同 tick）"
        );
        let (zeroed, oam, ptr_hi, nmi_on, intr_status) = seam.expect("tick1 必出缝行（boot 唤醒即穿 C0D3）");
        assert_eq!(zeroed, 0x00); // 清零环已跑（**零填充**——更正案）
        assert_eq!(oam, 0xF0); // C1A3 OAM 影子 F0 填充（帧 1 实测面）
        assert_eq!(
            ptr_hi, 0x80,
            "ptr 高位缝位值（NMI/boot_post 中途转用——emu f1 行实测 0x80；旧值 2=旧锚 pre-NMI）"
        );
        assert!(nmi_on); // C08A $2000=$90
        assert_eq!(intr_status, 1); // 缝位=post-NMI#1（\$1A=1 残留——emu f1 行实测同值）
    }

    /// 【move-drift R2/R3】span 机制：迭代声明帧门后——span tick 无采样缝（金腿窗内无行
    /// 同形）/FC 延至 span 尾（`inc FrameCount` 在迭代真正完成点）/tick 尾按门置 NMIStatus。
    #[test]
    fn span_gates_suppress_seam_and_defer_fc() {
        let mut e = FrameEngine::new();
        for _ in 0..8 {
            // 【Step 4 锚迁移】8 tick：boot(t1)+0x00 span(t2)+0x01 臂(t3-6：cursor0/段拍/
            // bogged/哨兵)+0x02/0x03 常规(t7-8)——臂全毕 cursor=0 稳态，注入不撞游标
            e.tick_frame();
        }
        let fc0 = e.mem.frame_count();
        // 手工注入声明径结果（门件生产=more_init/check_bank_switch iter_wait/iter_bogged——另测）；
        // 形态=工作 tick 尾已弹首门后（不变量 span_left=gates.len()+1）。
        e.mem.iter_gates = vec![1, 0];
        e.mem.iter_span_left = 3;
        e.mem.iter_span_fc = true;
        let mut samples = 0;
        for _ in 0..3 {
            e.tick_frame_with(|_| samples += 1);
        }
        assert_eq!(samples, 0, "span tick 无采样缝（迭代跨帧无 spin 出口）");
        assert_eq!(e.mem.iter_span_left, 0);
        assert_eq!(
            e.mem.frame_count(),
            fc0.wrapping_add(1),
            "FC 延至 span 尾收尾（一迭代恰一次 inc）"
        );
        assert_eq!(e.mem.intr_status(), 0, "排空 tick 尾=唤醒门");
        e.tick_frame_with(|_| samples += 1);
        assert_eq!(samples, 1, "span 后采样缝恢复（新迭代界）");
    }

    /// 【Task 4 snapshot 消费面】restore_mss=**从快照态起跑**（非重跑 boot）：
    /// ① phase 直入 MainLoop——boot_pre_spin（清 RAM 低页+清 WRAM $6000-$7FFF）不得跑，
    ///   否则装载态被抹掉（"加载成功"≠从快照态起跑）；
    /// ② 首 tick **skip NMI**——bundle 采集点=spin 出口（post-NMI 相位 P，$1A=1 实证
    ///   analysis/bundles/mid-move.json），NMI 已发生，续跑从帧工作起；
    /// ③ 首缝（tick1 采样缝）=装载态逐字节（emu bundle-ff f=1 行语义同锚：
    ///   emu f=1 行 == bundle 三直映（2026-10-26 实测））。
    #[test]
    fn restore_mss_starts_from_snapshot_state_not_boot() {
        let mut ram = vec![0u8; 0x800];
        ram[0x0300] = 0xAB; // boot 清页区（$0200-$07FF）标志值——boot 重跑会抹
        ram[0x00FF] = 0x90; // NMI 开（bit7）——skip 首 NMI 语义的测试面
        ram[0x001A] = 0x01; // spin 出口相位 P 常量 1（$1A=NMIStatus）
        let wram = vec![0x5Au8; 0x2000]; // boot 清 WRAM 区标志值
        let regs = Registers {
            a: 1,
            x: 2,
            y: 3,
            sp: 4,
            pc: 0xC0D3,
            p: 0x24,
        };
        let expect = Manager::restore_mss(&ram, &wram, regs).watch_snapshot();

        let mut e = FrameEngine::new();
        e.restore_mss(&ram, &wram, regs);
        assert!(
            matches!(e.phase, BootPhase::MainLoop),
            "restore 须直入 MainLoop（快照=游戏主循环中段——boot 重跑会抹装载态）"
        );

        // 首缝==装载态（skip 首 NMI：若 nmi 先跑，缝位=后 NMI 态≠装载态）
        let mut first: Option<Vec<(String, String)>> = None;
        let tick = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            e.tick_frame_with(|m| {
                first = Some(
                    m.watch_snapshot()
                        .into_iter()
                        .map(|(k, v)| (k.to_string(), v))
                        .collect(),
                );
            });
        }));
        let first = first.expect("首 tick 必出采样缝（MainLoop 相位——boot 相位不采样即缺陷）");
        let expect_named: Vec<(String, String)> = expect.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert_eq!(
            first, expect_named,
            "首缝须=装载态逐字节（三面 zp/iram/wram）——加载成功≠对齐成功的首帧锚"
        );
        // boot 重跑判别：boot_pre_spin 后 phase=AwaitNmi；帧工作 panic 时无法看尾相位
        if tick.is_ok() {
            assert!(
                matches!(e.phase, BootPhase::MainLoop),
                "tick 尾 phase 仍须 MainLoop（boot 臂会把 phase 推去 AwaitNmi）"
            );
        }
    }
}

// TDD: FC 应每 tick(帧)递增（asm inc FrameCount=GoMainRoutine 返回+wait-NMI=60Hz）
#[cfg(test)]
mod tests_fc_per_tick {
    use super::*;
    #[test]
    fn fc_increments_per_tick_not_delayed_by_span() {
        let mut e = FrameEngine::new();
        // 跑 30 tick（boot 后 FC 应 ≈ tick 数（每帧递增））
        for _ in 0..30 {
            e.tick_frame();
        }
        let fc = e.mem.frame_count();
        // 修复后：FC 每 tick 递增（跨度不延迟）——FC 应接近 30（boot 期少量偏移）
        assert!(fc >= 25, "FC 应每帧递增（asm 60Hz），实际 FC={}（延迟于 span）", fc);
    }
}

/// 【#370】壳层只读快照（见 `FrameEngine::debug_view`）。
///
/// 只暴露调试/观测需要的读操作；不提供 `Manager` 的可写句柄，
/// 防止壳层绕过 typed 域直接改玩法状态。
pub struct DebugView<'a> {
    engine: &'a FrameEngine,
}

impl DebugView<'_> {
    pub fn read_ram(&self, addr: u16) -> u8 {
        self.engine.mem.read_ram(addr)
    }
    pub fn read_wram(&self, addr: u16) -> u8 {
        self.engine.mem.read_wram(addr)
    }
    pub fn room_load_phase(&self) -> u8 {
        self.engine.mem.room_load_phase
    }
    pub fn intr_enabled(&self) -> bool {
        self.engine.mem.intr_enabled
    }
    pub fn joy1(&self) -> u8 {
        self.engine.mem.joy1
    }
}
