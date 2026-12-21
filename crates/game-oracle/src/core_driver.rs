//! legacy 宿主驱动：game-core FrameEngine + 保真音频后端适配器。
//!
//! 旧 APU 寄存器日志 → `game-audio-apu::Apu` 合成，逐样本与 Task3 迁移前
//! 的 `PcAudio`（寄存器流 + frame_boundary）一致。

use game_audio_apu::{Apu, CPU_HZ};
use game_core::frame::FrameEngine;
use game_platform::runtime::GameDriver;
use game_platform::FRAME_RGB_LEN;

/// legacy CoreDriver（ADR r24 平台壳迁移 Task4 后从 game-shell-pc 移入）。
pub struct CoreDriver {
    pub engine: FrameEngine,
    rgb: Vec<u8>,
    apu: Apu,
    pending_regs: Vec<(u16, u8)>,
}

impl CoreDriver {
    /// #204：显式启用编译进二进制的 lag oracle 表（默认关闭；只由命令行
    /// `--lag-oracle <path>` 校验通过后调用，非 env 钩子）。
    pub fn enable_lag_oracle(&mut self) {
        self.engine.enable_lag_oracle();
    }

    pub fn new() -> Self {
        Self {
            engine: FrameEngine::new(),
            rgb: vec![0u8; FRAME_RGB_LEN],
            apu: Apu::new(),
            pending_regs: Vec::with_capacity(64),
        }
    }

    /// 本帧待输出到 audio-log 的 APU 寄存器写（在 `drain_audio` 前可读）。
    pub fn pending_regs(&self) -> &[(u16, u8)] {
        &self.pending_regs
    }
}

impl Default for CoreDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl GameDriver for CoreDriver {
    fn step(&mut self, joy1: u8, joy2: u8) {
        self.engine.mem.joy1 = joy1;
        self.engine.mem.joy2 = joy2;
        self.engine.tick_frame();
        self.engine.render_rgb_into(&mut self.rgb);
        self.pending_regs.clear();
        self.engine.drain_apu_log(&mut self.pending_regs);
    }

    fn video_frame(&self) -> &[u8] {
        &self.rgb
    }

    fn drain_audio(&mut self, out: &mut Vec<i16>) {
        for &(addr, value) in &self.pending_regs {
            self.apu.write_reg(addr, value);
        }
        const CYCLES_PER_FRAME: u32 = CPU_HZ / 60;
        for _ in 0..CYCLES_PER_FRAME {
            self.apu.clock_cpu();
        }
        out.extend_from_slice(&self.apu.take_samples());
        self.pending_regs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_then_drain_audio_yields_samples_and_clears_registers() {
        let mut d = CoreDriver::new();
        let mut pcm = Vec::new();
        d.drain_audio(&mut pcm);
        assert!(!pcm.is_empty());
        assert!(d.pending_regs().is_empty());
    }

    #[test]
    fn drain_audio_emits_one_frame_of_samples() {
        let mut d = CoreDriver::new();
        let mut pcm = Vec::new();
        d.step(0, 0);
        d.drain_audio(&mut pcm);
        assert!((734..=735).contains(&pcm.len()), "PCM 帧样本数={}", pcm.len());
    }

    #[test]
    fn deterministic_run_produces_identical_pcm() {
        let mut a = CoreDriver::new();
        let mut b = CoreDriver::new();
        for _ in 0..3 {
            a.step(0, 0);
            b.step(0, 0);
            let mut pa = Vec::new();
            let mut pb = Vec::new();
            a.drain_audio(&mut pa);
            b.drain_audio(&mut pb);
            assert_eq!(pa, pb);
        }
    }

    #[test]
    fn pending_registers_are_cleared_after_drain_audio() {
        let mut d = CoreDriver::new();
        d.step(0, 0);
        assert!(!d.pending_regs().is_empty());
        let mut pcm = Vec::new();
        d.drain_audio(&mut pcm);
        assert!(d.pending_regs().is_empty());
    }

    #[test]
    fn video_frame_has_fixed_rgb_length() {
        let d = CoreDriver::new();
        assert_eq!(d.video_frame().len(), FRAME_RGB_LEN);
    }
}
