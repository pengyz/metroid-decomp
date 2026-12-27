//! NES 2A03 APU 合成核心（纯逻辑、零平台依赖、零第三方库）。
//!
//! 存在理由：引擎侧（`game-core::sound`）已把正确的寄存器值写进 `$4000-$4017`
//! （音乐四磁道 + SFX 全族），但壳侧 `AudioSink` 此前只是**计数**——整条链最后一环
//! （寄存器 → 波形）缺失，游戏绝对静音。本模块补这一环。
//!
//! 覆盖范围：
//! - frame counter（240 Hz 四步/五步序列、`$4017` mode 位与写入复位延迟）；
//! - length counter（`$4015` 使能 + 32 项查找表）；
//! - 硬件包络（`$4000` bit4 选择恒定音量 / 包络衰减）、sweep；
//! - pulse ×2（duty 四档、周期定时器、长度/包络/sweep 联合静音）；
//! - triangle（`$400B` bit7 线性计数与长度耦合）、noise（15 位 LFSR / 短模式）；
//! - mixer（pulse + triangle + noise 非线性公式）+ 44.1 kHz 重采样。
//!
//! 未实现：DMC（本游戏不用）。
//!
//! 证据锚：`refs/m1disasm/SRC/sound_engine.asm` 只负责**写寄存器**，波形语义以
//! 2A03 硬件规格为准（本项目唯一非 ROM 证据源，属硬件文档级 A 证据）。

use game_domain::sound::ToneWrite;
use game_present::AudioRenderer;

/// 把语义音频写入映射到与硬件一致的寄存器地址/值（供音频日志与证据核对）。
pub fn tone_write_register(write: ToneWrite) -> (u16, u8) {
    use ToneWrite::*;
    match write {
        Lead1Control(value) => (16384, value),
        Lead1Sweep(value) => (16385, value),
        Lead1TimerLow(value) => (16386, value),
        Lead1TimerHigh(value) => (16387, value),
        Lead2Control(value) => (16388, value),
        Lead2Sweep(value) => (16389, value),
        Lead2TimerLow(value) => (16390, value),
        Lead2TimerHigh(value) => (16391, value),
        WaveLinear(value) => (16392, value),
        WaveAux(value) => (16393, value),
        WaveTimerLow(value) => (16394, value),
        WaveTimerHigh(value) => (16395, value),
        PercussionControl(value) => (16396, value),
        PercussionAux(value) => (16397, value),
        PercussionPeriod(value) => (16398, value),
        PercussionLength(value) => (16399, value),
        DirectLoad(value) => (16401, value),
        EnableVoices(value) => (16405, value),
        FrameCounter(value) => (16407, value),
    }
}

/// NTSC CPU 主频（2A03 = 1.789773 MHz）。
pub const CPU_HZ: u32 = 1_789_773;
/// 输出采样率。
pub const SAMPLE_RATE: u32 = 44_100;

/// pulse 声道长度计数器查找表（`$4003` 高 5 位索引；2A03 硬件表，A 级）。
pub const LENGTH_TABLE: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22, 192, 24, 72, 26, 16,
    28, 32, 30,
];

/// duty 序列（四档 × 8 步）。
const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0],
    [1, 0, 0, 1, 1, 1, 1, 1],
];

/// 硬件包络 / 常量音量。
#[derive(Clone, Copy, Debug, Default)]
pub struct Envelope {
    start: bool,
    loop_flag: bool,
    constant_volume: bool,
    volume: u8,
    divider: u8,
    decay: u8,
}

impl Envelope {
    /// `$4000` / `$4004` 写注册。
    pub fn write(&mut self, value: u8) {
        self.loop_flag = value & 0x20 != 0;
        self.constant_volume = value & 0x10 != 0;
        self.volume = value & 0x0F;
    }

    /// 每次 quarter-frame 递减；返回当前输出音量（0-15）。
    pub fn output(&self) -> u8 {
        if self.constant_volume {
            self.volume
        } else {
            self.decay
        }
    }

    /// quarter-frame 时钟。
    pub fn clock(&mut self) {
        if self.start {
            self.start = false;
            self.decay = 15;
            self.divider = self.volume;
        } else if self.divider == 0 {
            self.divider = self.volume;
            if self.decay > 0 {
                self.decay -= 1;
            } else if self.loop_flag {
                self.decay = 15;
            }
        } else {
            self.divider -= 1;
        }
    }

    /// length counter 归零或 `$4003` 写：重置起振。
    pub fn restart(&mut self) {
        self.start = true;
    }
}

/// sweep 单元（`$4001` / `$4005`）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Sweep {
    enabled: bool,
    period: u8,
    negate: bool,
    shift: u8,
    reload: bool,
    divider: u8,
    /// pulse1 的负向取补码（一字反），pulse2 取二补（2A03 的不对称 quirk）。
    ones_complement: bool,
}

impl Sweep {
    pub fn new(ones_complement: bool) -> Self {
        Self {
            ones_complement,
            ..Self::default()
        }
    }

    pub fn write(&mut self, value: u8) {
        self.enabled = value & 0x80 != 0;
        self.period = (value >> 4) & 0x07;
        self.negate = value & 0x08 != 0;
        self.shift = value & 0x07;
        self.reload = true;
    }

    /// 目标周期**未掩码**值（溢出判定用；硬件在 > `$7FF` 时置 overflow 并静音）。
    pub fn target_raw(&self, period: u16) -> u16 {
        let delta = period >> self.shift;
        if self.negate {
            if self.ones_complement {
                period.wrapping_sub(delta).wrapping_sub(1)
            } else {
                period.wrapping_sub(delta)
            }
        } else {
            period.wrapping_add(delta)
        }
    }

    /// 目标周期（掩码到 11 位——写回 `$4002/$4003` 用）。
    pub fn target_period(&self, period: u16) -> u16 {
        self.target_raw(period) & 0x7FF
    }

    /// half-frame（120 Hz）时钟：周期到 0 时把 `$4002/$4003` 换成目标周期。
    pub fn clock(&mut self, period: &mut u16) {
        if self.divider == 0 && self.enabled && self.shift > 0 && !self.muting(*period) {
            *period = self.target_period(*period);
        }
        if self.divider == 0 || self.reload {
            self.divider = self.period;
            self.reload = false;
        } else {
            self.divider -= 1;
        }
    }

    /// 静音硬门：目标周期 > `$7FF` 或当前周期 < 8（硬件规格）。
    pub fn muting(&self, period: u16) -> bool {
        period < 8 || self.target_raw(period) > 0x7FF
    }
}

/// 单个 pulse 声道。
#[derive(Clone, Copy, Debug, Default)]
pub struct Pulse {
    pub envelope: Envelope,
    pub sweep: Sweep,
    duty: u8,
    timer_period: u16,
    timer: u16,
    sequencer: u8,
    length: u8,
    enabled: bool,
}

impl Pulse {
    pub fn new(ones_complement: bool) -> Self {
        Self {
            sweep: Sweep::new(ones_complement),
            ..Self::default()
        }
    }

    /// `$4000-$4003`（`base` = 0x4000 或 0x4004）。
    pub fn write_reg(&mut self, base: u16, addr: u16, value: u8) {
        match addr - base {
            0 => {
                self.duty = (value >> 6) & 0x03;
                self.envelope.write(value);
            }
            1 => self.sweep.write(value),
            2 => {
                self.timer_period = (self.timer_period & 0x700) | value as u16;
            }
            3 => {
                self.timer_period = (self.timer_period & 0x0FF) | (((value as u16) & 0x07) << 8);
                if self.enabled {
                    self.length = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.sequencer = 0;
                self.envelope.restart();
            }
            _ => {}
        }
    }

    /// `$4015` 使能位。
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.length = 0;
        }
    }

    /// half-frame（120 Hz）：长度计数 + sweep。
    pub fn clock_half(&mut self) {
        if self.enabled && self.length > 0 && !self.envelope.loop_flag {
            self.length -= 1;
        }
        let mut p = self.timer_period;
        self.sweep.clock(&mut p);
        self.timer_period = p;
    }

    /// CPU 周期步进（pulse 定时器每 2 个 CPU 周期走一步）。
    pub fn clock_cpu(&mut self, even_cycle: bool) {
        if !even_cycle {
            return;
        }
        if self.timer == 0 {
            self.timer = self.timer_period;
            self.sequencer = (self.sequencer + 1) & 0x07;
        } else {
            self.timer -= 1;
        }
    }

    /// 当前输出（0-15）。静音条件：长度 0 / sweep 静音 / 当前 duty 步为低。
    pub fn output(&self) -> u8 {
        if self.length == 0 || self.timer_period < 8 || self.sweep.muting(self.timer_period) {
            return 0;
        }
        if DUTY_TABLE[self.duty as usize][self.sequencer as usize] == 0 {
            0
        } else {
            self.envelope.output()
        }
    }
}

/// 三角波 32 步序列（15→0→15，硬件表）。
const TRI_SEQUENCE: [u8; 32] = [
    15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];

/// NTSC 噪声周期表（`$400E` 低 4 位索引）。
pub const NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

/// 三角波声道。
///
/// 硬件坑（本模块显式建模）：`$400B` bit7 是**控制/长度 halt**，它同时决定
/// linear counter 的 reload 标志是否在半帧被清除——两者耦合，不是独立两个开关。
#[derive(Clone, Copy, Debug, Default)]
pub struct Triangle {
    control: u8,
    timer_period: u16,
    timer: u16,
    sequencer: u8,
    length: u8,
    linear: u8,
    reload: bool,
    enabled: bool,
}

impl Triangle {
    /// `$4008-$400B`。
    pub fn write_reg(&mut self, addr: u16, value: u8) {
        match addr {
            0x4008 => {
                self.control = value;
                self.reload = true;
            }
            0x400A => self.timer_period = (self.timer_period & 0x700) | value as u16,
            0x400B => {
                self.timer_period = (self.timer_period & 0x0FF) | (((value as u16) & 0x07) << 8);
                if self.enabled {
                    self.length = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.reload = true;
            }
            _ => {}
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.length = 0;
        }
    }

    /// quarter-frame：linear counter 装载/递减。
    pub fn clock_quarter(&mut self) {
        if self.reload {
            self.linear = self.control & 0x7F;
        } else if self.linear > 0 {
            self.linear -= 1;
        }
    }

    /// half-frame：长度计数 + （控制位 bit7 为 0 时）清 reload 标志。
    pub fn clock_half(&mut self) {
        if self.enabled && self.length > 0 && (self.control & 0x80) == 0 {
            self.length -= 1;
        }
        if self.control & 0x80 == 0 {
            self.reload = false;
        }
    }

    /// 三角波定时器每 CPU 周期走一步（不是每 2 周期——与 pulse 不同）。
    pub fn clock_cpu(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_period;
            self.sequencer = (self.sequencer + 1) & 0x1F;
        } else {
            self.timer -= 1;
        }
    }

    pub fn output(&self) -> u8 {
        if self.length == 0 || self.linear == 0 {
            return 0;
        }
        TRI_SEQUENCE[self.sequencer as usize]
    }
}

/// 噪声声道（15 位 LFSR）。
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub envelope: Envelope,
    timer_period: u16,
    timer: u16,
    shift: u16,
    mode_short: bool,
    length: u8,
    enabled: bool,
}

impl Default for Noise {
    fn default() -> Self {
        Self {
            envelope: Envelope::default(),
            timer_period: NOISE_PERIODS[0],
            timer: NOISE_PERIODS[0],
            shift: 1,
            mode_short: false,
            length: 0,
            enabled: false,
        }
    }
}

impl Noise {
    /// `$400C-$400F`。
    pub fn write_reg(&mut self, addr: u16, value: u8) {
        match addr {
            0x400C => self.envelope.write(value),
            0x400E => {
                self.mode_short = value & 0x80 != 0;
                self.timer_period = NOISE_PERIODS[(value & 0x0F) as usize];
            }
            0x400F => {
                if self.enabled {
                    self.length = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.envelope.restart();
            }
            _ => {}
        }
    }

    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.length = 0;
        }
    }

    pub fn clock_half(&mut self) {
        if self.enabled && self.length > 0 && !self.envelope.loop_flag {
            self.length -= 1;
        }
    }

    /// 定时器每 CPU 周期一步；到点时钟 LFSR。
    pub fn clock_cpu(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_period;
            let tap = if self.mode_short { 6 } else { 1 };
            let feedback = (self.shift & 1) ^ ((self.shift >> tap) & 1);
            self.shift = (self.shift >> 1) | (feedback << 14);
        } else {
            self.timer -= 1;
        }
    }

    /// 当前 LFSR 位（bit0 为输出）。
    pub fn lfsr(&self) -> u16 {
        self.shift
    }

    pub fn output(&self) -> u8 {
        if self.length == 0 || self.shift & 1 != 0 {
            return 0;
        }
        self.envelope.output()
    }
}

/// APU 顶层（pulse×2 + triangle + noise；DMC 本游戏不用）。
#[derive(Clone, Debug)]
pub struct Apu {
    pub pulse1: Pulse,
    pub pulse2: Pulse,
    pub triangle: Triangle,
    pub noise: Noise,
    /// `$4015` 原始值（读回/使能位）。
    pub status: u8,
    /// `$4017` bit7 置 = 五步序列（不做 IRQ）。
    five_step: bool,
    /// 当前帧序列器分频计数（复位后从 0 开始）。
    frame_cycle: u32,
    /// `$4017` 写入后的 3–4 CPU 周期复位延迟（建模为 4 周期）。
    frame_reset_delay: u8,
    /// 诊断计数：quarter/half 事件次数。
    quarter_events: u32,
    half_events: u32,
    /// CPU 周期计数（frame counter 用）。
    cycles: u64,
    /// 重采样累加器（CPU 周期 / 采样）。
    sample_acc: u32,
    /// 直流阻断器状态（硬件输出经耦合电容；2A03 混音结果本身是单极性的）。
    hp_x: f32,
    hp_y: f32,
    samples: Vec<i16>,
}

impl Default for Apu {
    fn default() -> Self {
        Self::new()
    }
}

impl Apu {
    /// 上电初始化语义：旧 boot 一次性写 `$4011=0`、`$4015=$0F` 使能四通道。
    pub fn boot(&mut self) {
        self.write_reg(16401, 0);
        self.write_reg(16405, 15);
    }

    pub fn new() -> Self {
        Self {
            pulse1: Pulse::new(true),
            pulse2: Pulse::new(false),
            triangle: Triangle::default(),
            noise: Noise::default(),
            status: 0,
            five_step: false,
            frame_cycle: 0,
            frame_reset_delay: 0,
            quarter_events: 0,
            half_events: 0,
            cycles: 0,
            sample_acc: 0,
            hp_x: 0.0,
            hp_y: 0.0,
            samples: Vec::new(),
        }
    }

    /// 寄存器写（`$4000-$4017`；未覆盖范围忽略）。
    pub fn write_reg(&mut self, addr: u16, value: u8) {
        match addr {
            0x4000..=0x4003 => self.pulse1.write_reg(0x4000, addr, value),
            0x4004..=0x4007 => self.pulse2.write_reg(0x4004, addr, value),
            0x4008..=0x400B => self.triangle.write_reg(addr, value),
            0x400C..=0x400F => self.noise.write_reg(addr, value),
            0x4015 => {
                self.status = value;
                self.pulse1.set_enabled(value & 0x01 != 0);
                self.pulse2.set_enabled(value & 0x02 != 0);
                self.triangle.set_enabled(value & 0x04 != 0);
                self.noise.set_enabled(value & 0x08 != 0);
            }
            0x4017 => {
                self.five_step = value & 0x80 != 0;
                self.frame_cycle = 0;
                self.frame_reset_delay = 4;
                if self.five_step {
                    self.frame_quarter();
                    self.frame_half();
                }
            }
            _ => {}
        }
    }

    /// 时钟一次 quarter frame（包络与三角 linear）。
    fn frame_quarter(&mut self) {
        self.quarter_events = self.quarter_events.wrapping_add(1);
        self.pulse1.envelope.clock();
        self.pulse2.envelope.clock();
        self.noise.envelope.clock();
        self.triangle.clock_quarter();
    }

    /// 时钟一次 half frame（长度、sweep、三角 halt 清 reload）。
    fn frame_half(&mut self) {
        self.half_events = self.half_events.wrapping_add(1);
        self.pulse1.clock_half();
        self.pulse2.clock_half();
        self.triangle.clock_half();
        self.noise.clock_half();
    }

    #[cfg(test)]
    fn lead1_length(&self) -> u8 {
        self.pulse1.length
    }
    #[cfg(test)]
    fn lead2_length(&self) -> u8 {
        self.pulse2.length
    }
    #[cfg(test)]
    fn lead1_volume(&self) -> u8 {
        self.pulse1.envelope.output()
    }
    #[cfg(test)]
    fn lead1_output(&self) -> u8 {
        self.pulse1.output()
    }
    #[cfg(test)]
    fn lead1_sweep_muted(&self) -> bool {
        self.pulse1.sweep.muting(self.pulse1.timer_period)
    }
    #[cfg(test)]
    fn wave_length(&self) -> u8 {
        self.triangle.length
    }
    #[cfg(test)]
    fn wave_output(&self) -> u8 {
        self.triangle.output()
    }
    #[cfg(test)]
    fn wave_linear_state(&self) -> (u8, bool) {
        (self.triangle.linear, self.triangle.reload)
    }
    #[cfg(test)]
    fn percussion_length(&self) -> u8 {
        self.noise.length
    }
    #[cfg(test)]
    fn percussion_volume(&self) -> u8 {
        self.noise.output()
    }
    #[cfg(test)]
    fn percussion_timer(&self) -> u16 {
        self.noise.timer
    }
    #[cfg(test)]
    fn percussion_lfsr(&self) -> u16 {
        self.noise.lfsr()
    }
    #[cfg(test)]
    fn percussion_zero_shift(&mut self) {
        self.noise.shift = 0;
    }

    /// 走一个 CPU 周期并可能产出一个采样点。
    pub fn clock_cpu(&mut self) {
        let even = self.cycles % 2 == 0;
        self.pulse1.clock_cpu(even);
        self.pulse2.clock_cpu(even);
        self.triangle.clock_cpu();
        self.noise.clock_cpu();

        // frame counter：由 `$4017` 写复位驱动；复位延迟 4 CPU 周期。
        // 4 步模式：Q@7457、H@14913、Q@22371、H@29829。
        // 5 步模式：Q@7457、H@14913、Q@22371、无事件@29829、Q@37281、H@37282。
        if self.frame_reset_delay > 0 {
            self.frame_reset_delay -= 1;
        } else {
            self.frame_cycle = self.frame_cycle.wrapping_add(1);
            if self.five_step {
                match self.frame_cycle {
                    7457 => self.frame_quarter(),
                    14913 => self.frame_half(),
                    22371 => self.frame_quarter(),
                    37281 => self.frame_quarter(),
                    37282 => {
                        self.frame_half();
                        self.frame_cycle = 0;
                    }
                    _ => {}
                }
            } else {
                match self.frame_cycle {
                    7457 => self.frame_quarter(),
                    14913 => self.frame_half(),
                    22371 => self.frame_quarter(),
                    29829 => {
                        self.frame_half();
                        self.frame_cycle = 0;
                    }
                    _ => {}
                }
            }
        }
        self.cycles += 1;

        // 重采样：CPU_HZ / SAMPLE_RATE ≈ 40.585 周期/样本。
        self.sample_acc += SAMPLE_RATE;
        if self.sample_acc >= CPU_HZ {
            self.sample_acc -= CPU_HZ;
            let s = self.mix();
            self.samples.push(s);
        }
    }

    /// 取走已合成采样（壳侧调用）。
    pub fn take_samples(&mut self) -> Vec<i16> {
        core::mem::take(&mut self.samples)
    }

    /// 三路混音（2A03 非线性公式：pulse + triangle + noise）。
    fn mix(&mut self) -> i16 {
        let p = self.pulse1.output() as f32 + self.pulse2.output() as f32;
        let pulse_out = if p == 0.0 { 0.0 } else { 95.88 / (8128.0 / p + 100.0) };
        let t = self.triangle.output() as f32;
        let n = self.noise.output() as f32;
        let tnd = if t == 0.0 && n == 0.0 {
            0.0
        } else {
            159.79 / (1.0 / (t / 8227.0 + n / 12241.0) + 100.0)
        };
        // 2A03 混音输出是单极性（0..1）；硬件后级靠耦合电容隔直，等价于高通。
        // 一阶高通：y[n] = x[n] - x[n-1] + R*y[n-1]（R≈0.995 ⇒ 转折 ~35 Hz）。
        let x = pulse_out + tnd;
        let y = x - self.hp_x + 0.995 * self.hp_y;
        self.hp_x = x;
        self.hp_y = y;
        (y.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
    }
}

impl AudioRenderer for Apu {
    fn start(&mut self) {
        self.boot();
    }

    fn write_tone(&mut self, write: ToneWrite) {
        let (addr, value) = tone_write_register(write);
        self.write_reg(addr, value);
    }

    fn render_frame(&mut self, out: &mut Vec<i16>) {
        const CYCLES_PER_FRAME: u32 = CPU_HZ / 60;
        for _ in 0..CYCLES_PER_FRAME {
            self.clock_cpu();
        }
        out.extend(self.take_samples());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Apu {
        Apu::new()
    }

    /// `$4003` 高 5 位装载长度计数（硬件表）。
    #[test]
    fn length_loads_from_table() {
        let mut a = fresh();
        a.write_reg(16405, 3);
        a.write_reg(16387, 8);
        assert_eq!(a.lead1_length(), 254);
        a.write_reg(16387, 0);
        assert_eq!(a.lead1_length(), 10);
    }

    /// `$4015` 关断立即清长度计数（⇒ 静音）。
    #[test]
    fn disabling_channel_clears_length() {
        let mut a = fresh();
        a.write_reg(16405, 15);
        a.write_reg(16387, 8);
        a.write_reg(16391, 8);
        a.write_reg(16395, 8);
        a.write_reg(16399, 8);
        assert_eq!(a.lead1_length(), 254);
        assert_eq!(a.lead2_length(), 254);
        assert_eq!(a.wave_length(), 254);
        assert_eq!(a.percussion_length(), 254);
        a.write_reg(16405, 0);
        assert_eq!(a.lead1_length(), 0);
        assert_eq!(a.lead2_length(), 0);
        assert_eq!(a.wave_length(), 0);
        assert_eq!(a.percussion_length(), 0);
        assert_eq!(a.lead1_output(), 0);
    }

    /// 恒定音量下 duty=50% 的采样里高低占比接近 1:1。
    #[test]
    fn duty_50_has_balanced_high_low() {
        let mut a = fresh();
        a.write_reg(16405, 3);
        a.write_reg(16384, 191);
        a.write_reg(16386, 64);
        a.write_reg(16387, 8);
        for _ in 0..CPU_HZ / 20 {
            a.clock_cpu();
        }
        let s = a.take_samples();
        assert!(s.len() > 100, "应有采样输出，实得 {}", s.len());
        let high = s.iter().filter(|&&v| v > 0).count();
        let ratio = high as f32 / s.len() as f32;
        assert!((0.30..=0.70).contains(&ratio), "duty50 高电平占比应≈50%，实得 {ratio}");
    }

    /// 全静音时输出恒 0。
    #[test]
    fn silence_yields_zero_samples() {
        let mut a = fresh();
        for _ in 0..CPU_HZ / 100 {
            a.clock_cpu();
        }
        let s = a.take_samples();
        assert!(!s.is_empty());
        assert!(s.iter().all(|&v| v == 0));
    }

    /// 包络起振后按 quarter-frame 阶梯衰减：15→14→…→0，loop 置位则回 15。
    #[test]
    fn envelope_decays_then_loops() {
        let mut a = fresh();
        a.write_reg(16405, 3);
        a.write_reg(16384, 160);
        a.write_reg(16386, 64);
        a.write_reg(16387, 8);
        assert_eq!(a.lead1_volume(), 0, "写 $4003 只置 start，下一 quarter 才装载");
        a.frame_quarter();
        assert_eq!(a.lead1_volume(), 15);
        let mut seq = Vec::new();
        for _ in 0..17 {
            a.frame_quarter();
            seq.push(a.lead1_volume());
        }
        assert_eq!(&seq[..4], &[14, 13, 12, 11], "逐 quarter 递减，实得 {seq:?}");
        assert_eq!(seq[14], 0, "第 15 个 quarter 到 0，实得 {seq:?}");
        assert_eq!(seq[15], 15, "loop 置位 ⇒ 到底后回到 15，实得 {seq:?}");
    }

    /// 写 `$4017=$C0`：立即先 quarter 再 half（三角 linear 装载后 reload 被 half 清掉）。
    #[test]
    fn frame_write_c0_clocks_quarter_then_half_immediately() {
        let mut a = fresh();
        a.write_reg(16405, 7);
        a.write_reg(16392, 10);
        a.write_reg(16394, 64);
        a.write_reg(16395, 8);
        a.write_reg(16384, 159);
        a.write_reg(16387, 8);
        a.write_reg(16407, 192);
        assert_eq!(a.quarter_events, 1);
        assert_eq!(a.half_events, 1);
        assert_eq!(
            a.wave_linear_state(),
            (10, false),
            "quarter 先装 linear，half 后清 reload"
        );
        assert_eq!(a.lead1_length(), 253, "立即 half 也推进长度计数");
        assert_eq!(a.lead1_volume(), 15, "立即 quarter 装载包络 start");
    }

    /// 写 `$4017` 后 4 周期复位延迟，再按 4 步序列触发事件。
    #[test]
    fn frame_four_step_cycle_events() {
        let mut a = fresh();
        for _ in 0..7456 {
            a.clock_cpu();
        }
        assert_eq!(a.quarter_events, 0);
        a.clock_cpu();
        assert_eq!(a.quarter_events, 1);
        for _ in 0..(22370 - 7457) {
            a.clock_cpu();
        }
        assert_eq!((a.quarter_events, a.half_events), (1, 1));
        a.clock_cpu();
        assert_eq!((a.quarter_events, a.half_events), (2, 1));
        for _ in 0..(29828 - 22371) {
            a.clock_cpu();
        }
        assert_eq!((a.quarter_events, a.half_events), (2, 1));
        assert_eq!(a.frame_cycle, 29828);
        a.clock_cpu();
        assert_eq!((a.quarter_events, a.half_events), (2, 2));
        assert_eq!(a.frame_cycle, 0, "H2@29829 后归零");
    }

    /// 本作每帧：写 `$4017=$C0` 立即 Q+H，+7457 Q、+14913 H、+22371 Q ⇒ 3Q+2H。
    #[test]
    fn frame_immediate_plus_one_frame_is_three_quarters_two_halves() {
        let mut a = fresh();
        a.write_reg(16405, 15);
        a.write_reg(16384, 159);
        a.write_reg(16387, 8);
        a.write_reg(16407, 192);
        assert_eq!(a.lead1_length(), 253);
        for _ in 0..29_780 {
            a.clock_cpu();
        }
        assert_eq!((a.quarter_events, a.half_events), (3, 2));
        assert_eq!(a.lead1_length(), 252, "两次 half 递减");
    }

    /// 5 步模式：7457 Q、14913 H、22371 Q、29829 无事件、37281 Q、37282 H 后归零。
    #[test]
    fn frame_five_step_cycle_events() {
        let mut a = fresh();
        a.write_reg(16407, 128);
        assert_eq!((a.quarter_events, a.half_events), (1, 1));
        for _ in 0..(4 + 29_829) {
            a.clock_cpu();
        }
        assert_eq!((a.quarter_events, a.half_events), (3, 2), "29829 不得触发事件");
        for _ in 0..(37_281 - 29_829) {
            a.clock_cpu();
        }
        assert_eq!((a.quarter_events, a.half_events), (4, 2));
        a.clock_cpu();
        assert_eq!((a.quarter_events, a.half_events), (4, 3));
        assert_eq!(a.frame_cycle, 0);
    }

    /// `$4017` bit7=0 复位分频器但不立即 clock；从 5 步切回 4 步同样无立即事件。
    #[test]
    fn frame_low_write_resets_without_immediate_clock() {
        let mut a = fresh();
        a.write_reg(16407, 64);
        assert_eq!((a.quarter_events, a.half_events), (0, 0));
        assert!(!a.five_step);
        assert_eq!(a.frame_reset_delay, 4);
        a.write_reg(16407, 192);
        assert_eq!((a.quarter_events, a.half_events), (1, 1));
        a.write_reg(16407, 64);
        assert_eq!((a.quarter_events, a.half_events), (1, 1), "bit7=0 写不立即 clock");
        assert!(!a.five_step);
    }

    /// 三角波 linear counter：halt 位（`$4008` bit7）置位时计数器不递减。
    #[test]
    fn wave_linear_halt_holds_value() {
        let mut a = fresh();
        a.write_reg(16405, 4);
        a.write_reg(16392, 138);
        a.write_reg(16394, 64);
        a.write_reg(16395, 0);
        a.frame_quarter();
        assert_eq!(a.wave_linear_state(), (10, true));
        for _ in 0..5 {
            a.frame_quarter();
            a.frame_half();
        }
        assert_eq!(a.wave_linear_state(), (10, true), "halt 置位 ⇒ linear 不减/reload 不清");

        let mut b = fresh();
        b.write_reg(16405, 4);
        b.write_reg(16392, 10);
        b.write_reg(16395, 0);
        b.frame_quarter();
        assert_eq!(b.wave_linear_state(), (10, true));
        for _ in 0..3 {
            b.frame_quarter();
            b.frame_half();
        }
        assert!(b.wave_linear_state().0 < 10, "halt 清 ⇒ 逐 quarter 递减");
    }

    /// 三角波出声：linear/length 都非零时输出非零，且序列在 15→0→15 之间摆动。
    #[test]
    fn wave_produces_waveform() {
        let mut a = fresh();
        a.write_reg(16405, 7);
        a.write_reg(16392, 255);
        a.write_reg(16394, 64);
        a.write_reg(16395, 8);
        a.write_reg(16407, 192);
        let mut seen_low = false;
        let mut seen_high = false;
        for _ in 0..2000 {
            a.clock_cpu();
            let v = a.wave_output();
            if v == 0 {
                seen_low = true;
            }
            if v >= 14 {
                seen_high = true;
            }
        }
        assert!(seen_high, "应出现 14/15 档");
        assert!(seen_low, "应出现 0 档（32 步序列走完一轮）");
    }

    /// 噪声包络闭环：`$400C` 写入决定恒定音量/包络模式，quarter-frame 推进 decay。
    #[test]
    fn percussion_envelope_responds_to_400c() {
        let mut a = fresh();
        a.write_reg(16405, 11);
        a.write_reg(16398, 4);
        a.write_reg(16399, 8);
        a.write_reg(16396, 31);
        a.percussion_zero_shift();
        assert_eq!(a.percussion_volume(), 15);
        a.write_reg(16396, 16);
        assert_eq!(a.percussion_volume(), 0);
        a.write_reg(16396, 8);
        a.write_reg(16399, 8);
        a.frame_quarter();
        assert_eq!(a.percussion_volume(), 15, "起振后从 15 开始");
        for _ in 0..9 {
            a.frame_quarter();
        }
        assert!(a.percussion_volume() < 15, "包络在 quarter-frame 时钟下衰减");
    }

    /// 噪声 LFSR：短模式（tap=6）周期远短于长模式（tap=1）。
    #[test]
    fn percussion_short_mode_cycles_faster() {
        fn period_steps(short: bool) -> usize {
            let mut a = fresh();
            a.write_reg(16405, 8);
            a.write_reg(16396, 63);
            a.write_reg(16398, if short { 128 } else { 0 });
            a.write_reg(16399, 8);
            let start = a.percussion_lfsr();
            let mut steps = 0usize;
            for _ in 0..200_000 {
                a.clock_cpu();
                if a.percussion_timer() == 4 {
                    steps += 1;
                    if a.percussion_lfsr() == start {
                        return steps;
                    }
                }
            }
            usize::MAX
        }
        let s = period_steps(true);
        let l = period_steps(false);
        assert!(s < 200, "短模式周期应 ≈93 步，实得 {s}");
        assert!(l > 20_000, "长模式周期应 ≈32767 步，实得 {l}");
    }

    /// 三角波单独也能出声（tnd 支路接上了）。
    #[test]
    fn wave_alone_mixes_to_nonzero() {
        let mut a = fresh();
        a.write_reg(16405, 7);
        a.write_reg(16392, 255);
        a.write_reg(16394, 64);
        a.write_reg(16395, 8);
        a.write_reg(16407, 192);
        for _ in 0..CPU_HZ / 20 {
            a.clock_cpu();
        }
        let s = a.take_samples();
        assert!(s.iter().any(|&v| v > 0), "三角波应产生非零采样");
    }

    /// lead1 单独出声。
    #[test]
    fn lead1_alone_mixes_to_nonzero() {
        let mut a = fresh();
        a.write_reg(16405, 1);
        a.write_reg(16384, 191);
        a.write_reg(16386, 64);
        a.write_reg(16387, 8);
        for _ in 0..CPU_HZ / 20 {
            a.clock_cpu();
        }
        let s = a.take_samples();
        let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
        assert!(peak > 1000, "lead1 应产生非零采样，实得峰值 {peak}");
    }

    /// 音量差应体现在采样幅度：满音量峰值 > 四分之一音量峰值。
    #[test]
    fn mixer_output_scales_with_lead_volume() {
        fn peak(vol: u8) -> u16 {
            let mut a = fresh();
            a.write_reg(16405, 1);
            a.write_reg(16384, 176 | (vol & 15));
            a.write_reg(16386, 64);
            a.write_reg(16387, 8);
            for _ in 0..CPU_HZ / 20 {
                a.clock_cpu();
            }
            a.take_samples().iter().map(|v| v.unsigned_abs()).max().unwrap_or(0)
        }
        let full = peak(15);
        let quarter = peak(4);
        assert!(full > quarter, "满音量峰值应更大：{full} vs {quarter}");
    }

    /// half frame（长度/扫频）在 14913 周期处触发一次。
    #[test]
    fn half_clock_fires_at_14913_cycles() {
        let mut a = fresh();
        a.write_reg(16405, 1);
        a.write_reg(16384, 159);
        a.write_reg(16387, 8);
        for _ in 0..14_912 {
            a.clock_cpu();
        }
        assert_eq!(a.half_events, 0);
        a.clock_cpu();
        assert_eq!(a.half_events, 1);
        assert!(a.lead1_length() < 254, "half-clock 应递减长度");
    }

    /// sweep 静音硬门：目标周期越界 ⇒ 声道静音。
    #[test]
    fn sweep_muting_gate() {
        let mut a = fresh();
        a.write_reg(16405, 3);
        a.write_reg(16385, 135);
        a.write_reg(16386, 255);
        a.write_reg(16387, 7);
        assert!(a.lead1_sweep_muted());
        assert_eq!(a.lead1_output(), 0);
    }
    #[test]
    fn tone_write_register_maps_every_variant() {
        use ToneWrite::*;
        assert_eq!(tone_write_register(Lead1Control(1)), (16384, 1));
        assert_eq!(tone_write_register(Lead1TimerHigh(2)), (16387, 2));
        assert_eq!(tone_write_register(Lead2Sweep(3)), (16389, 3));
        assert_eq!(tone_write_register(WaveAux(4)), (16393, 4));
        assert_eq!(tone_write_register(WaveTimerHigh(5)), (16395, 5));
        assert_eq!(tone_write_register(PercussionLength(6)), (16399, 6));
        assert_eq!(tone_write_register(DirectLoad(7)), (16401, 7));
        assert_eq!(tone_write_register(EnableVoices(8)), (16405, 8));
        assert_eq!(tone_write_register(FrameCounter(9)), (16407, 9));
    }

    #[test]
    fn audio_renderer_start_boots_and_writes_pcm() {
        let mut a = Apu::new();
        a.start();
        assert_eq!(a.status & 15, 15, "boot 使能四通道");
        a.write_tone(ToneWrite::FrameCounter(192));
        assert_eq!(a.status & 15, 15);
        let mut pcm = Vec::new();
        a.render_frame(&mut pcm);
        assert!((734..=735).contains(&pcm.len()), "44100/60 的一个 NTSC 帧采样数");
    }

    #[test]
    fn boot_enables_voice_channels() {
        let mut a = Apu::new();
        a.boot();
        a.write_reg(16384, 191);
        a.write_reg(16386, 64);
        a.write_reg(16387, 8);
        assert_eq!(a.status & 15, 15, "boot 开启 Pulse1/Pulse2/Triangle/Noise");
        assert!(a.lead1_length() > 0, "boot 后写 $4003 装载长度计数");
    }
}
