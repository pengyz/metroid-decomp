//! 相位 lag 模型：pending/phase 状态机（#184，规格 `docs/spec/lag-phase-model.md` rev5 §3）。
//!
//! 为什么要把 V1 的「本帧 work > 阈值」换成状态机：ROM 的让位判据不是单帧总量，而是
//! **本帧 VBlank 之后还能用多少时间**——上一帧 body 排入 PPU 写队列的字节要在本帧 NMI 里
//! 补写（`prg7_engine.asm:250-252`，`$1A != 0` 时整段跳过 PPU 写，队列留在
//! `VRAMStructBuffer ($07A1-$07EF)`），补写成本落在本帧主循环体之前。输入相同、f1859 不停
//! 而 f1860 停，就是这条相位差（#179/#180/#181）。
//!
//! **常数来源**：`NMI_FIXED` / `BYTE_COST` / `BASE_BODY` / `COLUMN` 由 #183 的 NMI cycle
//! 探针实测（`docs/findings/lag-nmi-probe.md`）。规格 `:248` 明令：未实测前只能留符号名，
//! 不得把占位数字写进代码。因此本模块**不内置任何常数**：所有成本都通过
//! [`LagPhaseConfig`] 传入，接线方（`account_iteration_work`）在 #183 回填后才实例化。
//!
//! 本文件只做纯计算：无 I/O、无 RAM 读写、无时间源，便于先红后绿与独立复算。

/// 待写队列字节上限 `$4F`（`VRAMStructBuffer` 79 字节；规格 §3.2/§6 R2）。
pub const PENDING_BYTES_MAX: u16 = 0x4F;

/// 相位模型的四个成本输入（单位：CPU 周期）。
///
/// 四个字段都来自实测，不在代码里写字面量：
/// - `nmi_fixed`：一次成功 NMI 的固定段（保存寄存器 + OAM DMA + SoundEngine + UpdateAge）；
/// - `byte_cost`：`VRAMStructWrite` 每字节成本（含固定头，按 32 字节批测）；
/// - `base_body`：主循环体保底成本（替代 V1 的 `BASE_FRAME_CYCLES`）；
/// - `column`：流送列/行的成本（替代 V1 的 `COLUMN_STREAM_CYCLES`）；
/// - `frame_cycles`：一帧预算（沿用现有 `FRAME_CYCLES`，不是新标定量）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LagPhaseConfig {
    pub nmi_fixed: u32,
    /// 每次非空 flush 的固定头（#183 实测 187；pending==0 时不计）。
    pub pending_header: u32,
    pub byte_cost: u32,
    pub base_body: u32,
    pub column: u32,
    pub frame_cycles: u32,
}

/// 跨帧相位状态（规格 §3.1 的四个变量）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LagPhase {
    /// 本帧 VBlank 之后、主循环体开始前已消耗的周期（NMI 收尾）。
    pub phase_used: u32,
    /// 上一帧遗留给本帧 NMI 的待写字节（上限 [`PENDING_BYTES_MAX`]）。
    pub pending_bytes: u16,
    /// 跨帧累计的未付预算（只在掉帧时保留余数）。
    pub phase_credit: u32,
    /// 累计掉帧数（仅统计，不参与判定）。
    pub dropped_total: u32,
}

/// 一帧的决策结果（掉帧数 + 本帧总占用，后者供 `--trace lag` 导出）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LagDecision {
    /// 本帧显示冻结的 VBlank 数（`total / frame_cycles`）。
    pub dropped: u32,
    /// 本帧计入的总周期（`phase_used + nmi + body + credit`）。
    pub total: u32,
    /// 本帧 NMI 相位成本（`nmi_fixed + pending_bytes*byte_cost`）。
    pub nmi_cycles: u32,
}

impl LagPhase {
    /// 初值：四个状态全 0。
    ///
    /// 【#188 更正】规格 §3.1 原文写 `phase_used = NMI_FIXED`，而 `decide` 的
    /// `total` 又把 `nmi_cycles` 整项加进去 ⇒ 同一帧 NMI 被计两次（每帧多 5,100），
    /// 任何 `BASE_BODY` 都会让 total 越过 29,780、模型对每帧都预测掉帧（#184 §4.3 实测）。
    /// NMI 成本已由 `nmi_cycles` 单独表示，`phase_used` 只留作「本帧此前已消耗」的
    /// 累计位，初值与每帧收尾都归 0；掉帧余数由 `phase_credit` 承担。
    pub fn new(_cfg: &LagPhaseConfig) -> Self {
        Self {
            phase_used: 0,
            pending_bytes: 0,
            phase_credit: 0,
            dropped_total: 0,
        }
    }

    /// 每帧决策（规格 §3.2 伪代码逐行实现）。
    ///
    /// `body_cycles` 是主循环体成本总量（`base_body + Σ world_work + 流送列`），由接线方按
    /// 现有 `enemy_frame_cost` 等作为初值算出；`queued_bytes` 是本帧 body 期间**新排入**的
    /// 待写字节数（不是队列总量——上一帧遗留的量已经通过 `self.pending_bytes` 参与本帧 NMI）。
    pub fn decide(
        &mut self,
        cfg: &LagPhaseConfig,
        body_cycles: u32,
        queued_bytes: u16,
    ) -> LagDecision {
        let header = if self.pending_bytes > 0 {
            cfg.pending_header
        } else {
            0
        };
        let nmi_cycles = cfg
            .nmi_fixed
            .saturating_add(header)
            .saturating_add((self.pending_bytes as u32).saturating_mul(cfg.byte_cost));
        let total = self
            .phase_used
            .saturating_add(nmi_cycles)
            .saturating_add(body_cycles)
            .saturating_add(self.phase_credit);

        // 判据取 `>=`：卡面验收要求 `total=29780 → dropped=1`（规格 §4 的样本写 29781→1，
        // 两者在 `>=` 下同为 1；`>` 会让 29780 判 0，与本卡 checklist 冲突）。
        if total >= cfg.frame_cycles {
            // 掉帧：显示冻结 k 个 VBlank。被跳过的 NMI 不清队列，本帧新写与上一帧积压叠加；
            // 超出预算的周数按 byte_cost 折算成额外待写量，一并等下一次成功 NMI 补写。
            let dropped = total / cfg.frame_cycles;
            let overflow = total - dropped.saturating_mul(cfg.frame_cycles);
            self.phase_credit = overflow;
            let extra_bytes = if cfg.byte_cost == 0 {
                0
            } else {
                overflow / cfg.byte_cost
            };
            let stacked = (self.pending_bytes as u32)
                .saturating_add(queued_bytes as u32)
                .saturating_add(extra_bytes);
            self.pending_bytes = stacked.min(PENDING_BYTES_MAX as u32) as u16;
            self.phase_used = 0; // 见 `new` 的 #188 更正：NMI 成本只在 `nmi_cycles` 里计一次
            self.dropped_total = self.dropped_total.saturating_add(dropped);
            LagDecision {
                dropped,
                total,
                nmi_cycles,
            }
        } else {
            // 正常帧：本帧开头的 NMI 已把上一帧 pending 写掉；本帧 body 期间新排入的写留在
            // 队列里等下一帧 NMI 补写 ⇒ pending 必须是 queued_bytes（不是队列总量）。
            self.phase_credit = 0;
            self.pending_bytes = queued_bytes.min(PENDING_BYTES_MAX);
            self.phase_used = 0; // 同上
            LagDecision {
                dropped: 0,
                total,
                nmi_cycles,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试用配置：相位项置零，只让 total 由 body 决定，便于逐值对照规格 §4 的单测。
    fn flat_cfg(frame_cycles: u32) -> LagPhaseConfig {
        LagPhaseConfig {
            nmi_fixed: 0,
            pending_header: 0,
            byte_cost: 1,
            base_body: 0,
            column: 0,
            frame_cycles,
        }
    }

    #[test]
    fn total_just_below_budget_does_not_drop() {
        let cfg = flat_cfg(29780);
        let mut phase = LagPhase::new(&cfg);
        let d = phase.decide(&cfg, 29779, 0);
        assert_eq!(d.dropped, 0, "29779 < 29780 不应掉帧");
        assert_eq!(phase.pending_bytes, 0);
        assert_eq!(phase.phase_credit, 0);
    }

    #[test]
    fn total_equal_budget_drops_once() {
        let cfg = flat_cfg(29780);
        let mut phase = LagPhase::new(&cfg);
        let d = phase.decide(&cfg, 29780, 0);
        assert_eq!(d.dropped, 1, "total==FRAME_CYCLES 时 dropped=total/frame=1（规格 §3.2 整数商）");
        assert_eq!(phase.phase_credit, 0, "整倍时余数为 0");
    }

    #[test]
    fn two_frames_of_work_drops_twice_not_once() {
        let cfg = flat_cfg(29780);
        let mut phase = LagPhase::new(&cfg);
        let d = phase.decide(&cfg, 59561, 0);
        assert_eq!(d.dropped, 2, "59561/29780=2.0000…，不得只返回 1");
        assert_eq!(phase.phase_credit, 1, "59561-2*29780=1");
        assert_eq!(phase.dropped_total, 2, "dropped_total 累计 2");
    }

    #[test]
    fn normal_frame_sets_pending_to_queued_bytes_clamped() {
        let cfg = flat_cfg(29780);
        let mut phase = LagPhase::new(&cfg);
        phase.decide(&cfg, 1000, 0x20);
        assert_eq!(phase.pending_bytes, 0x20, "正常帧：本帧新写就是下一帧 NMI 的 pending");
        phase.decide(&cfg, 1000, 0x60);
        assert_eq!(
            phase.pending_bytes, PENDING_BYTES_MAX,
            "超过 $4F 时钳到上限（VRAMStructBuffer 79 字节）"
        );
    }

    #[test]
    fn dropped_frame_stacks_pending_and_keeps_remainder() {
        let cfg = flat_cfg(29780);
        let mut phase = LagPhase::new(&cfg);
        // 先造一个非零 pending（正常帧 queued=0x10）
        phase.decide(&cfg, 1000, 0x10);
        assert_eq!(phase.pending_bytes, 0x10);
        // 掉帧帧：pending=0x10 ⇒ nmi=16，total=0+16+30000=30016 ⇒ k=1、余数 236；
        // byte_cost=1 ⇒ 额外 236 字节，叠加后钳到 0x4F。
        let d = phase.decide(&cfg, 30000, 0x10);
        assert_eq!(d.dropped, 1);
        assert_eq!(phase.phase_credit, 236);
        assert_eq!(
            phase.pending_bytes, PENDING_BYTES_MAX,
            "积压 + 新写 + 溢出折算后仍须钳在上限"
        );
    }

    #[test]
    fn success_after_drop_clears_pending_and_credit() {
        let cfg = flat_cfg(29780);
        let mut phase = LagPhase::new(&cfg);
        phase.decide(&cfg, 30000, 0x10); // 掉一帧
        assert!(phase.pending_bytes > 0 && phase.phase_credit > 0);
        let d = phase.decide(&cfg, 1000, 0x04); // 成功 NMI 消费上一帧 pending，本帧新写重置
        assert_eq!(d.dropped, 0);
        assert_eq!(phase.phase_credit, 0, "正常帧不累计空闲时间");
        assert_eq!(phase.pending_bytes, 0x04, "pending 重置为本帧新写，不是沿用积压");
    }

    #[test]
    fn phase_cost_uses_pending_times_byte_cost() {
        let cfg = LagPhaseConfig {
            nmi_fixed: 900,
            pending_header: 0,
            byte_cost: 12,
            base_body: 0,
            column: 0,
            frame_cycles: 29780,
        };
        let mut phase = LagPhase::new(&cfg);
        phase.pending_bytes = 10;
        let d = phase.decide(&cfg, 1000, 0);
        assert_eq!(d.nmi_cycles, 900 + 10 * 12, "NMI 相位 = 固定段 + pending×每字节成本");
        // 【#188 更正】旧形按规格字面让 `phase_used` 初值=900、total 再加 nmi ⇒ 同一帧
        // NMI 计两次（2,920）。NMI 成本已由 `nmi_cycles` 单独表示，`phase_used` 归 0，
        // total = nmi(=1,020) + body(=1,000) = 2,020。
        assert_eq!(d.total, (900 + 120) + 1000, "NMI 只计一次（#188 去双计）");
    }

    #[test]
    fn zero_byte_cost_does_not_divide_by_zero() {
        let cfg = LagPhaseConfig {
            nmi_fixed: 0,
            pending_header: 0,
            byte_cost: 0,
            base_body: 0,
            column: 0,
            frame_cycles: 29780,
        };
        let mut phase = LagPhase::new(&cfg);
        let d = phase.decide(&cfg, 60000, 0);
        assert_eq!(d.dropped, 2, "未标定 byte_cost 时仍按整数商判掉帧");
        assert_eq!(phase.pending_bytes, 0, "无每字节成本时不做字节折算（不是除零）");
    }
}
