//! `game-core::state` —— 周期态类型层（G11 类型下沉——r19）。
//!
//! 【消环声明】`Manager`/`RenderState`/`Registers` 的**定义**归本层（frame/ 之下），
//! 域件（samus/title/…）与 render/ 经本层取型 ⇒ **frame↔域件环消除**（原域件反向借用
//! frame 类型）。方法实现（impl 块）留原位（frame/memory.rs、frame/render.rs——同 crate
//! 跨模块 impl 合法）；frame/ 保留 re-export（兼容径）。依赖方向正典：域件←frame 会师
//! 调用；类型依赖一律向下（state/memmap）。

/// 寄存器面（6502 程序员态 + PC）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub p: u8,
    pub sp: u8,
    pub pc: u16,
}

impl Manager {
    /// RAM 2KB 镜像面只读视图（跨 crate 消费方唯一入口；域代码请用 `read_ram` 或域句柄）。
    pub fn ram(&self) -> &[u8; 0x800] {
        &self.storage.ram
    }

    /// WRAM 8KB 只读视图（同上）。
    pub fn wram(&self) -> &[u8; 0x2000] {
        &self.storage.wram
    }

    /// RAM 可变视图（仅 memmap 层与测试装配使用；生产域代码走域句柄）。
    pub(crate) fn ram_mut(&mut self) -> &mut [u8; 0x800] {
        &mut self.storage.ram
    }

    /// WRAM 可变视图（同上）。
    pub(crate) fn wram_mut(&mut self) -> &mut [u8; 0x2000] {
        &mut self.storage.wram
    }

    /// **NES 字节布局快照**：当前状态 → NES 字节的单向投影。
    ///
    /// 用途只有两个：①对拍腿（`ram.hex`/`ppu.hex` 与 `--state-out`）②验证"存储层换实现
    /// 不改变行为"（域 typed 化前后 `snapshot_nes()` 必须逐字节相同）。**不是第二真相源**：
    /// 真相在域状态里，本函数只做投影。
    pub fn snapshot_nes(&self) -> crate::memmap::storage::NesImage {
        let mut img = crate::memmap::storage::NesImage {
            ram: self.storage.ram,
            wram: self.storage.wram,
        };
        // typed 域投影：逐项取 `SamusState::TYPED_ADDRS`（唯一投影源，加字段只改那张表）。
        // 未迁字段仍在 ram 里，天然一致。
        for a in crate::samus::state::SamusState::TYPED_ADDRS {
            if let Some(v) = self.samus.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // `HealthChange`（`$006E/$006F`）typed 域投影——低字节在前。
        for a in crate::samus::health_change::HealthChange::ADDRS {
            if let Some(v) = self.health_change.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // 血量 face（`$0106/$0107`）typed 域投影——B1 权威翻转（`SamusVitals`）。
        for a in crate::memmap::samus_vitals_face::SamusVitals::ADDRS {
            if let Some(v) = self.samus.vitals.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // 声引擎 init 旗（`$0683/$0684`）typed 域投影。
        for a in crate::sound::state::SoundInitFlags::ADDRS {
            if let Some(v) = self.sound_init.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // 对象全局伪寄存器（`$4B/$5A/$5B`）typed 域投影。
        for a in crate::world::object_globals::ObjectGlobals::ADDRS {
            if let Some(v) = self.object_globals.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // 名表门挡字（`$6C/$6D`）typed 域投影。
        for a in crate::world::scroll_blocks::ScrollBlocks::ADDRS {
            if let Some(v) = self.scroll_blocks.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // Samus 弹体槽（`$03D0-$03FF`）typed 域投影（3 槽 × 16 B）。
        for a in crate::memmap::samus_projectile_face::SamusProjectileFace::addrs() {
            if let Some(v) = self.samus_projectiles.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // PowerUps 段（`$0748-$0757`）typed 域投影（2 槽 × 8 B）。
        for a in crate::memmap::room_sprite_table_face::RoomSpriteTablesFace::power_up_addrs() {
            if let Some(v) = self.room_sprites.get_byte(a) {
                img.ram[a as usize & 0x7FF] = v;
            }
        }
        // OAM 整页（`$0200-$02FF`）typed 域投影（64 槽 × 4 B）。
        img.ram[0x200..0x300].copy_from_slice(self.oam.page());
        // 敌槽 typed 域（`EnsExtra` 前 7 字节）：`$6AF4` 在 WRAM 面 ⇒ 投影到 `wram`。
        for (slot, st) in self.enemies.iter().enumerate() {
            for off in 0..=crate::enemy::state::ensx::TYPED_MAX {
                if let Some(v) = st.get_byte(off) {
                    let a = 0x6AF4u16 + slot as u16 * 16 + off;
                    img.wram[(a - 0x6000) as usize & 0x1FFF] = v;
                }
            }
        }
        img
    }
}

/// 全内存模型（定义=态层；方法实现见 frame/memory.rs）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manager {
    /// 私有存储层（NES 字节容器）。**未来被 typed struct 逐域替换的那一层**：
    /// 上层只见 `ram()/wram()` 只读视图与域句柄（`manager.samus()`），字段不出本模块。
    storage: crate::memmap::storage::NesStorage,
    /// Samus 域 typed 状态（试点：`status`）。真相面；`snapshot_nes()` 把它投影回 `$0300`。
    pub(crate) samus: crate::samus::state::SamusState,
    /// `HealthChange`（`$006E/$006F`）typed 状态。真相面；`snapshot_nes()` 投影回字节面。
    pub(crate) health_change: crate::samus::health_change::HealthChange,
    /// 声引擎 init 旗（`$0683/$0684`）typed 状态。真相面；`snapshot_nes()` 投影回字节面。
    pub(crate) sound_init: crate::sound::state::SoundInitFlags,
    /// 对象全局伪寄存器（`$4B PageIndex/$5A RoomNumber/$5B SpritePagePos`）typed 状态。
    /// 真相面；`snapshot_nes()` 投影回字节面。
    pub(crate) object_globals: crate::world::object_globals::ObjectGlobals,
    /// 名表门挡字（`$6C/$6D` ScrollBlockOnNameTable3/0）typed 状态。真相面；
    /// `snapshot_nes()` 投影回字节面。原 `$6C` 在 Camera 的 Unmodeled 面、`$6D` 在
    /// Undeclared 面——两半属于同一逻辑量（门挡位），故收成一个 2 B Owner。
    pub(crate) scroll_blocks: crate::world::scroll_blocks::ScrollBlocks,
    /// OAM 整页（`$0200-$02FF`）typed 状态。真相面；`snapshot_nes()` 投影回字节面。
    pub(crate) oam: crate::render::oam_shadow::OamShadow,
    /// Samus 弹体槽（`$03D0-$03FF` 三槽 × `Object` 16 B）typed 状态。
    /// 真相面；`snapshot_nes()` 投影回字节面。原为 `memmap` 旁路视图（卡 #138 声明层），
    /// RAM 层退役第 1 批 S2 起升为唯一持有者（`docs/spec/weapon-proj-slot.md`）。
    pub(crate) samus_projectiles: crate::memmap::samus_projectile_face::SamusProjectileFace,
    /// 房间精灵表 typed 状态（`$0748-$0757` 的 `PowerUps` 段；面本身覆盖 `$0700-$077F`）。
    /// 真相面；`snapshot_nes()` 投影回字节面。RAM 层退役第 2 批（pickup）S2 起接管该段。
    pub(crate) room_sprites: crate::memmap::room_sprite_table_face::RoomSpriteTablesFace,
    /// 敌槽 typed 状态（`EnsExtra` 前 7 字节 × 12 槽）。真相面；`snapshot_nes()` 投影回
    /// `$6AF4 + slot*16`。其余 `EnsExtra` 字节仍在 `storage`。
    pub(crate) enemies: [crate::enemy::state::SlotState; crate::enemy::state::SLOT_COUNT as usize],
    /// 寄存器面。
    pub regs: Registers,
    /// NMI 使能态（PPUCTRL bit7——write_io($2000) 权威面；60Hz VBlank 调度开关）。
    pub intr_enabled: bool,
    /// title 子步游标（跨帧件段索引——port2 契约面：next_cursor>0=spin 续点/0=完成复位）。
    pub title_cursor: u8,
    /// 续段归属相位（**同相位续段判定**（r14 复核 F4）：cursor 由该相位的段序列发出——
    /// 相位推进后残留的 cursor=孤儿段，下 tick=新相位首个真迭代（禁误门为续段））。
    pub title_cursor_phase: u8,
    /// spin 等待计数（r23：臂的跨帧 spin 等待段——>0=等待 tick（工作零动）；与 cursor
    /// 机构正交（孤儿游标 F4 语义不动））。
    pub title_spin: u8,
    /// ScreenOn 延迟落影旗（**转场暗窗建模** A 级锚）：asm `MoreInit ; 07:C81D` 尾
    /// `jmp ScreenOn`（prg7_engine.asm:1927）写影子 `PPUMASK_ZP|=$1E`，随后
    /// `WriteAndWait` 等一个 NMI 才由 `WritePPUCtrl`（07:C44D）落到真 PPUMASK——即
    /// 「点亮」发生在**下一帧**。emu 实测转场暗窗 f1191–f1197（7 帧，$FE=06 全程、
    /// PNG 单色黑），rust 旧形在同一 tick 内 ScreenOff→…→ScreenOn 收完 ⇒ 无暗窗。
    /// 本旗=「ScreenOn 影子写已发生、待帧门排空（迭代完成点）后落 $FE」。
    pub deferred_screen_on: bool,
    /// CheckPassword（00:8C5E→Consolidate/Validate/Unscramble→InitializeGame）延拍门：
    /// emu 侧 UnscramblePassword 双层滚字节循环（prg0_title.asm:2078）纯 CPU 忙跨 2 tick
    /// ⇒ JIB($69B3)/InitializeGame 落后 START 消费 1 拍；rust 同拍一气呵成会早 1 帧（f1190 2063px）。
    /// 首拍命中只置位，下一 tick 才执行链（对齐 emu 忙跨相位）。
    pub check_password_pending: bool,
    /// 本 tick 标题臂**不返回主循环**旗（r9 FC 冻结考证——findings/fc-phase-residual.md：
    /// asm `inc FrameCount`（prg7:207）在 MainLoop 迭代尾，例程内部 WaitNMIPass_ 自旋
    /// 跨帧时迭代未完成⇒FC 不自增；emu 上电 f4-6/title→menu f311-313 各冻 3 帧实录。
    /// 桥侧按相位（$00/$01/$15/$1B=内旋族）置位，main_loop_iter 消费后清）。
    pub title_no_return: bool,
    /// 迭代内帧门队列（move-drift 定谳 R2/R3——findings/move-drift-iteration-scheduling.md）：
    /// 1=帧等待（WaitNMIPass/WriteAndWait 族——下一 tick NMI 内块全跑含 ReadJoyPads）/
    /// 0=bogged 重活帧（NMIStatus 跳过门（asm prg7:251）——内块跳过=掉帧窗，D4 保真）。
    pub iter_gates: Vec<u8>,
    /// span 剩余 tick 数（>0=迭代跨帧中——采样缝/MainLoop 四件/臂全冻结）。
    pub iter_span_left: u8,
    /// span 尾 FC 收尾旗（`inc FrameCount`（asm prg7:207 每迭代一次）延至迭代真正完成点
    /// ——UpdateAge FC==0 相位保真）。
    pub iter_span_fc: bool,
    /// 【根修③】收口 tick FC 已增旗（尾 inc 跳（单增（span 收口覆盖）））。
    pub fc_inced_this_tick: bool,
    /// APU 寄存器写捕获（$4000-$4017——壳层音频面消费源；驱动每帧 drain 后清）。
    pub apu_log: Vec<(u16, u8)>,
    /// 载房工作量周期累加（缝会计卡 2026-11-05——findings/morphball-trajectory-root.md
    /// §12：掉帧窗=工作超帧跨 NMI 数（载房域 E54A-F034 零显式 Wait 实证）；各工作
    /// 单元按 asm 6502 逐条计数累加（常量见 frame/room.rs LOAD_*）。
    pub work_cycles: u32,
    /// 相位 lag 状态机跨帧状态（#184；`phase_used/pending_bytes/phase_credit/dropped_total`）。
    /// 每帧由 `tick::account_iteration_work` 推进一次；常数见 `frame/tick.rs::LAG_*`。
    pub(crate) lag_phase: crate::frame::lag_phase::LagPhase,
    /// 本拍是否做了「流送列/行写」（`world/camera/scroll.rs` 的 `stream_*_kick` 置位）。
    /// 每帧工作量计费 V1（`docs/spec/scroll-work-accounting.md` F2）叠加 `COLUMN_STREAM_CYCLES`。
    /// `game_engine` 每拍起清、尾读。
    pub frame_streamed: bool,
    /// 当前是否处在 `update_world` 的对象环内：进入置位、正常返回复位。
    /// 结构性旗（载房窗判定的正确性依赖它不复用旧值，见 `world/update.rs` 尾注）。
    pub in_update_world: bool,
    /// 载房窗把精灵页写切开：本迭代绘制被中止（保留 `sprite_page_pos` 断点）。
    pub draw_interrupted: bool,
    /// 本拍正在跑 `UpdateSamus`（门链/电梯链的载房不得置打断：那些件序在 Samus 之后，
    /// 误置会把门精灵一起拦掉——#27 f486 的 98px 即此）。
    pub in_samus_update: bool,
    /// 本拍的载房请求是不是「这一拍才抬起」（进入本拍时 phase==0）。区分它对错判很关键：
    /// 门转场的载房在 `SamusEnterDoor`/门链里抬起，起拍仍要把门精灵画完；
    /// 窗后续写拍（进入时 phase!=0）才该停笔。
    pub load_started_this_frame: bool,
    /// 窗后第一个迭代不重置 `sprite_page_pos`（从断点续写）。
    pub sprite_resume_pending: bool,
    /// 【多帧载房任务机（2026-11-19 A-lite，findings/room-load-pixel-deferral.md §任务机）】
    /// 相位：`0`=空闲 / `1`=冻结窗（`dropped` 帧，`RoomNumber` 保持**要载的房号**）/
    /// `2`=属性表尾段（帧边界 `F1 → F3 → FF`，见 `world::room_load::room_load_gate_step`）。
    pub room_load_phase: u8,
    /// 任务机当前房号（窗内 `RoomNumber` 的保持值；相位 0 时无意义）。
    pub room_load_room: u8,
    /// 尾段已推进格数（0..3）。
    pub room_load_tail: u8,
    /// #500：跨拍 `DrawRoom` 续跑游标（`None`=无挂起）。
    pub room_draw_cursor: Option<crate::world::room_draw::DrawRoomCursor>,
    /// #505：DrawRoom 跨拍交出模式（默认 Off=一次跑完；ObjectBudget 按对象边界交出）。
    pub room_draw_mode: crate::world::room_draw::RoomDrawMode,
    /// R1 恢复记录：`CheckUpdateNameTable` 入口已暂停、下一拍续跑（#505）。
    pub check_name_table_resume: bool,
    /// 手柄 1 输入面（场景驱动；boot-title=无输入 0）。
    pub joy1: u8,
    /// 手柄 2 输入面。
    pub joy2: u8,
    /// 渲染态（S6-6/7 建模+S6-10 喂入面——L4 视觉腿底座）。
    pub render: RenderState,
}

impl Default for Manager {
    fn default() -> Self {
        Self { storage: crate::memmap::storage::NesStorage::default(), samus: Default::default(), samus_projectiles: Default::default(), room_sprites: Default::default(), health_change: Default::default(), sound_init: Default::default(), object_globals: Default::default(), scroll_blocks: Default::default(), oam: Default::default(), enemies: Default::default(), regs: Registers::default(), intr_enabled: false,
               title_cursor: 0, title_cursor_phase: 0, title_spin: 0, check_password_pending: false, deferred_screen_on: false, title_no_return: false,
               iter_gates: Vec::new(), iter_span_left: 0, iter_span_fc: false, fc_inced_this_tick: false,
               apu_log: Vec::new(), work_cycles: 0, lag_phase: Default::default(), frame_streamed: false, in_update_world: false, draw_interrupted: false, in_samus_update: false, load_started_this_frame: false, sprite_resume_pending: false, room_load_phase: 0, room_load_room: 0xFF, room_load_tail: 0, room_draw_cursor: None, room_draw_mode: crate::world::room_draw::RoomDrawMode::Off, check_name_table_resume: false,
               joy1: 0, joy2: 0,
               render: RenderState::default() }
    }
}

/// 渲染态（PPU 地址空间视图；方法实现见 frame/render.rs）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderState {
    /// CHR-RAM 8KB（图案表）。
    pub chr: Vec<u8>,
    /// 名表 2KB（$2000-$2FFF）。
    pub nametable: Vec<u8>,
    /// PPUADDR 当前地址（$2006 双写累积）。
    pub addr_reg: u16,
    /// $2006 flip-flop（true=下一写为 hi）。
    pub latch_hi: bool,
    /// PPU 调色板 RAM（$3F00-$3F1F 32B——S6-10 渲染腿供面）。
    pub palette: [u8; 32],
    /// PPUCTRL（$2000）寄存器面——bit4=BG 图案表选、bit3=精灵图案表选、bit5=精灵尺寸。
    pub ppuctrl: u8,
    /// PPUSCROLL X（$2005 首写——V1 摄像机面）。
    pub scroll_x: u8,
    /// PPUSCROLL Y（$2005 次写）。
    pub scroll_y: u8,
    /// 名表镜像排布（`MirrorCntrl($FA)` bit3：置=横镜（竖滚房 `$2000≡$2400`）、
    /// 清=竖镜（横滚房 `$2000≡$2800`））。【2026-11-22】渲染层此前固定按竖镜排布，
    /// 使竖滚房（Norfair 竖井/电梯房）第二竖屏不可见——见 `render::nt_offset`。
    pub mirror: bool,
    /// PPUMASK（$2001）寄存器面——bit3=BG 可见、bit4=精灵可见（asm `WritePPUCtrl`
    /// `lda PPUMASK_ZP / sta PPUMASK`（prg7_engine.asm:517）落点；`ScreenOff`/
    /// `ScreenNmiOff` 只改影子 $FE，真寄存器等 NMI 里 WritePPUCtrl 才落）。
    pub ppumask: u8,
    /// 下一 vblank 提交的 PPUMASK 值（NES 零页影子 `$00FE`；`constants_ram.asm:797`、
    /// `ram_map.rs:10`）。`ScreenOff`/`ScreenNmiOff` 只改这里，真寄存器在 NMI 里落。
    pub staged_mask: u8,
    /// 下一 vblank 提交的 PPUCTRL 值（NES 零页影子 `$00FF`；`constants_ram.asm:798`、
    /// `ram_map.rs:14`）。
    pub staged_ctrl: u8,
}

impl Default for RenderState {
    fn default() -> Self {
        // emu CIRAM 未写区实测=$FF（case-password-justin ppu.hex 未写页全 FF）；
        // 旧形初值 0 使未写名表渲染成 tile0（属性区也归调色板组 0）——A 级对拍定谳。
        Self { chr: vec![0; 0x2000], nametable: vec![0xFF; 0x800], addr_reg: 0, latch_hi: true,
               scroll_x: 0, scroll_y: 0,
               // 渲染开（BG|OBJ|左 8 掩码=$1E 面）；测试面默认，真实路径由 $2001 写同步。
               ppumask: 0x1E,
               palette: [0x0F; 32], ppuctrl: 0,
               // 默认竖镜排布（横滚房 `$2000/$2400` 对）——与既有 47 房 Brinstar 行为一致。
               mirror: false, staged_mask: 0, staged_ctrl: 0 }
    }
}

impl RenderState {
    /// 装载边界：从镜像读入下一 vblank 提交的 mask/ctrl（`$00FE`/`$00FF`）。
    pub fn load_staged_registers(&mut self, img: &crate::memmap::storage::NesImage) {
        self.staged_mask = img.ram[0x00FE];
        self.staged_ctrl = img.ram[0x00FF];
    }

    /// 投影边界：把下一 vblank 提交的 mask/ctrl 写回镜像（`$00FE`/`$00FF`，面外不动）。
    pub fn write_staged_registers(&self, dst: &mut crate::memmap::storage::NesImage) {
        dst.ram[0x00FE] = self.staged_mask;
        dst.ram[0x00FF] = self.staged_ctrl;
    }
}
