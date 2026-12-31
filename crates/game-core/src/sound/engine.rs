//! Sound engine frame scheduler and semantic state transitions.
//!
//! The engine is a pure, deterministic model of the original per-frame sound
//! scheduler. It emits neutral register writes; hardware mapping and sample
//! synthesis are platform concerns.

use crate::sound::music;
use crate::sound::sfx::{length_for_id, request_slot};
use crate::sound::state::{bit_value, clear_sounds, tone_for_channel, SfxState, SoundEngine};
use crate::sound::{AudioEvent, MusicId, SfxChannel, SfxId, SoundFrame, SoundRequest, ToneWrite};
use game_data::assets;

#[derive(Debug, Clone, Default)]
pub struct EngineOutput {
    pub frame: SoundFrame,
}

pub fn highest_bit(value: u8) -> u8 {
    value.ilog2() as u8
}

fn highest_set(value: u8) -> Option<u8> {
    if value == 0 {
        None
    } else {
        Some(highest_bit(value))
    }
}

fn music_index(flags: u8, add8: bool) -> Option<u8> {
    let bit = highest_set(flags)?;
    let idx = 7u8.saturating_sub(bit);
    Some(if add8 { idx.wrapping_add(8) } else { idx })
}

fn tri_linear_control(control: u8, frames: u8) -> u8 {
    music::tri_linear_count(control, frames)
}

fn record(id: SfxId) -> [u8; 4] {
    assets::sfx_record_by_id(id.index()).copied().unwrap_or([0, 0, 0, 0])
}

impl SoundEngine {
    pub fn submit(&mut self, request: SoundRequest) {
        match request {
            SoundRequest::Silence(value) => {
                self.silence = value;
                self.pending_events.push(AudioEvent::Silence(value));
            }
            SoundRequest::Pause(value) => {
                if value {
                    if !self.pause_active {
                        self.pause_active = true;
                        self.pause_status = 0;
                        self.sfx_paused = false;
                    }
                } else {
                    self.pause_active = false;
                    self.sfx_paused = false;
                }
                self.pending_events.push(AudioEvent::Pause(value));
            }
            SoundRequest::SfxInit { channel, id } => {
                if id == SfxId::GamePaused {
                    return;
                }
                self.pending_events.push(AudioEvent::SfxInit { channel, id });
                let (target, bit) = request_slot(id);
                let slot = bit as usize;
                self.slot_ids[target.index() as usize][slot] = Some(id);
                match target {
                    SfxChannel::Percussion => self.percussion_init |= bit_value(bit),
                    SfxChannel::Lead1 => self.lead1_init |= bit_value(bit),
                    SfxChannel::Wave => self.wave_init |= bit_value(bit),
                    SfxChannel::Multi | SfxChannel::Lead2 => self.multi_init |= bit_value(bit),
                }
            }
            SoundRequest::SfxContinue { channel, id } => {
                self.pending_events.push(AudioEvent::SfxContinue { channel, id });
                let (target, bit) = request_slot(id);
                let ct = target.index() as usize;
                if ct < self.sfx.len() {
                    self.sfx[ct].cont |= bit_value(bit);
                }
            }
            SoundRequest::MusicInit(id) => {
                self.pending_events.push(AudioEvent::MusicInit(id));
                if id.index() < 8 {
                    self.music_init_flags |= bit_value(7 - id.index());
                } else {
                    self.multi_init |= bit_value(15 - id.index());
                }
            }
            SoundRequest::MusicContinue(id) => {
                self.pending_events.push(AudioEvent::MusicContinue(id));
                if self.music.id == Some(id) && self.music_cont_flags != 0 {
                    // Already playing: keep the continuing flags.
                } else if id.index() < 8 {
                    self.music_init_flags |= bit_value(7 - id.index());
                } else {
                    self.multi_init |= bit_value(15 - id.index());
                }
            }
            SoundRequest::MusicLoop => {
                self.pending_events.push(AudioEvent::MusicLoop);
                if self.music_cont_flags != 0 {
                    self.music_loop_flags = self.music_cont_flags;
                }
            }
        }
    }

    fn used_triplet(&self) -> [u8; 3] {
        [self.sfx[1].used, self.sfx[2].used, self.sfx[3].used]
    }

    fn clear_init_flags(&mut self) {
        self.percussion_init = 0;
        self.lead1_init = 0;
        self.lead2_init = 0;
        self.wave_init = 0;
        self.multi_init = 0;
        self.music_init_flags = 0;
    }

    fn initialize_sound_addresses(&mut self, writes: &mut Vec<ToneWrite>) {
        for state in self.sfx.iter_mut() {
            state.used = 0;
            state.cont = 0;
        }
        self.music.load_periods_flag = 0;
        self.music_cont_flags = 0;
        self.music.tri_counter_control = 0;
        self.sfx_paused = false;
        self.music_loop_flags = 0;
        self.music.loops_on_end = false;
        writes.extend(clear_sounds());
    }

    fn clear_special_addresses(&mut self) {
        self.music.tri_counter_control = 0;
        self.sfx_paused = false;
        self.music_loop_flags = 0;
        self.music.loops_on_end = false;
    }

    pub fn tick(&mut self, _frame_count: u8) -> SoundFrame {
        let mut writes = vec![ToneWrite::FrameCounter(self.frame_counter)];
        let mut events = std::mem::take(&mut self.pending_events);
        self.music_frame_started = None;

        if self.silence {
            self.silence = false;
            self.initialize_sound_addresses(&mut writes);
            self.clear_init_flags();
            return SoundFrame {
                writes,
                sfx_used: self.used_triplet(),
                music_started: None,
                events,
            };
        }

        if self.pause_active {
            if !self.sfx_paused {
                self.sfx_paused = true;
                self.pause_status = 0;
                writes.extend(clear_sounds());
            } else if self.pause_status != 18 {
                if self.pause_status & 3 == 3 {
                    let rec = record(SfxId::GamePaused);
                    writes.extend(tone_for_channel(SfxChannel::Lead1, &rec));
                }
                self.pause_status = self.pause_status.wrapping_add(1);
            }
            return SoundFrame {
                writes,
                sfx_used: self.used_triplet(),
                music_started: None,
                events,
            };
        }

        self.sfx_paused = false;

        // Four independent top-level groups run every frame, in this order.
        self.run_percussion(&mut writes);
        self.run_multi_and_lead1(&mut writes);
        self.run_wave(&mut writes);
        let _ = self.run_music(&mut writes);

        self.clear_init_flags();
        let music_started = self.music_frame_started;
        if let Some(id) = music_started {
            events.push(AudioEvent::MusicStarted(id));
        }
        SoundFrame {
            writes,
            sfx_used: self.used_triplet(),
            music_started,
            events,
        }
    }

    // ----- SFX init/continue dispatch -----

    fn init_single(&mut self, ct: usize, id: SfxId, length: u8, writes: &mut Vec<ToneWrite>) {
        let rec = record(id);
        let channel = SfxChannel::from_index(ct as u8).unwrap_or(SfxChannel::Percussion);
        self.music.load_periods_flag = 0;
        self.sfx[ct] = SfxState {
            id: Some(id),
            length,
            frame: 0,
            var0: 0,
            var1: 0,
            var2: 0,
            used: ct as u8,
            cont: self.current_sound_flags,
        };
        writes.extend(tone_for_channel(channel, &rec));
    }

    fn init_multi(&mut self, sq1: SfxId, sq2: SfxId, length: u8, writes: &mut Vec<ToneWrite>) {
        let r1 = record(sq1);
        let r2 = record(sq2);
        self.music.load_periods_flag = 0;
        self.sfx[4] = SfxState {
            id: Some(sq1),
            length,
            frame: 0,
            var0: 0,
            var1: 0,
            var2: 0,
            used: 0,
            cont: self.current_sound_flags,
        };
        self.sfx[1].used = 1;
        self.sfx[2].used = 2;
        self.sfx[1].cont = 0;
        self.sfx[1].var0 = 0;
        self.sfx[1].var1 = 0;
        self.sfx[1].var2 = 0;
        self.sfx[4].frame = 0;
        writes.extend(tone_for_channel(SfxChannel::Lead1, &r1));
        writes.extend(tone_for_channel(SfxChannel::Lead2, &r2));
    }

    fn init_samus_hit(&mut self, writes: &mut Vec<ToneWrite>) {
        let rng = self.random_number;
        let frames = (rng & 3).wrapping_add(1);
        let r = record(SfxId::SamusHit);
        self.music.load_periods_flag = 0;
        self.sfx[4] = SfxState {
            id: Some(SfxId::SamusHit),
            length: frames,
            frame: 0,
            var0: 0,
            var1: 0,
            var2: 0,
            used: 0,
            cont: self.current_sound_flags,
        };
        self.sfx[1].used = 1;
        self.sfx[2].used = 2;
        self.sfx[1].cont = 0;
        self.sfx[1].var0 = 0;
        self.sfx[1].var1 = 0;
        self.sfx[1].var2 = 0;
        self.sfx[4].frame = 0;
        writes.extend(tone_for_channel(SfxChannel::Lead1, &r));
        writes.push(ToneWrite::Lead1TimerLow(rng & 15));
        writes.extend(tone_for_channel(SfxChannel::Lead2, &r));
        writes.push(ToneWrite::Lead2TimerLow((rng >> 2) & 15));
    }

    fn init_percussion(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            6 => {
                let rec = record(SfxId::ScrewAttack);
                self.init_single(0, SfxId::ScrewAttack, 5, writes);
                self.sfx[0].var0 = rec[2];
            }
            5 => {
                self.init_single(0, SfxId::MissileLaunch, 24, writes);
                self.sfx[0].var0 = 10;
            }
            4 => self.init_single(0, SfxId::BombExplode, 48, writes),
            3 => {
                if self.sfx[0].cont & 52 == 0 {
                    self.init_single(0, SfxId::SamusWalk, 3, writes);
                }
            }
            2 => self.init_single(0, SfxId::SpitFlame, 20, writes),
            _ => {}
        }
    }

    fn init_lead1(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            7 => self.init_single(1, SfxId::MissilePickup, 5, writes),
            6 => self.init_single(1, SfxId::EnergyPickup, 6, writes),
            5 => self.init_single(1, SfxId::Metal, 11, writes),
            4 => {
                if self.beam_flags & 1 != 0 {
                    self.init_single(1, SfxId::IceBeam, 7, writes);
                } else if self.sfx[1].cont & 204 == 0 {
                    if self.beam_flags & 128 != 0 {
                        self.init_single(1, SfxId::LongRangeShot, 7, writes);
                    } else {
                        self.init_single(1, SfxId::ShortRangeShot, 3, writes);
                    }
                }
            }
            3 => {
                if self.music_cont_flags == 4 {
                    self.init_single(1, SfxId::TimeBombTick, 7, writes);
                } else {
                    self.init_single(1, SfxId::OutOfPipe, 22, writes);
                }
            }
            2 => self.init_single(1, SfxId::EnemyHit, 8, writes),
            1 => {
                if self.music_cont_flags != 4 {
                    self.init_single(1, SfxId::SamusJump, 12, writes);
                }
            }
            0 => self.init_single(1, SfxId::WaveBeam, 8, writes),
            _ => {}
        }
    }

    fn init_wave(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            7 => {
                self.initialize_sound_addresses(writes);
                self.init_single(3, SfxId::SamusDie, 14, writes);
                self.wave_divisor = 21;
                self.wave_period_low = 64;
                self.wave_period_high = 0;
                self.wave_change_low = 0;
                self.wave_change_high = 0;
            }
            6 => {
                self.init_single(3, SfxId::Door, 31, writes);
                self.wave_period_low = 48;
                self.wave_period_high = 2;
                self.wave_change_low = 15;
                self.wave_change_high = 0;
            }
            5 => {
                self.init_single(3, SfxId::MetroidHit, 3, writes);
                let rng = self.random_number;
                writes.push(ToneWrite::WaveTimerLow(rng | 108));
                writes.push(ToneWrite::WaveTimerHigh((rng & 1) | 248));
            }
            4 => {
                self.init_single(3, SfxId::StatueRaise, 6, writes);
                self.wave_period_low = 17;
                self.wave_period_high = 1;
                self.wave_change_low = 11;
                self.wave_change_high = 0;
            }
            3 => {
                if self.sfx[3].cont & 128 == 0 {
                    self.init_single(3, SfxId::Beep, 3, writes);
                }
            }
            2 => {
                self.init_single(3, SfxId::BigEnemyHit, 10, writes);
                self.wave_period_low = 66;
                self.wave_period_high = 0;
                self.wave_change_low = 18;
                self.wave_change_high = 0;
            }
            1 => {
                self.init_single(3, SfxId::SamusBall, 8, writes);
                self.wave_divisor = 5;
                self.wave_period_low = 221;
                self.wave_period_high = 3;
            }
            0 => self.init_single(3, SfxId::BombLaunch1, 4, writes),
            _ => {}
        }
    }

    fn dispatch_multi_init(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            7 | 6 | 5 | 4 => {
                let idx = 8u8.wrapping_add(7u8.saturating_sub(bit));
                self.start_music(idx, writes);
            }
            2 => self.init_samus_hit(writes),
            1 => self.init_multi(SfxId::BossHitLead1, SfxId::BossHitLead2, 4, writes),
            0 => self.init_multi(SfxId::IncorrectPasswordLead1, SfxId::IncorrectPasswordLead2, 32, writes),
            _ => {}
        }
    }

    fn increment_frame(&mut self, ct: usize) -> bool {
        let state = &mut self.sfx[ct];
        state.frame = state.frame.wrapping_add(1);
        if state.frame == state.length {
            state.frame = 0;
            true
        } else {
            false
        }
    }

    fn end_percussion(&mut self, writes: &mut Vec<ToneWrite>) {
        self.sfx[0].cont = 0;
        self.current_sound_flags = 0;
        writes.push(ToneWrite::PercussionControl(16));
    }

    fn end_lead1(&mut self, writes: &mut Vec<ToneWrite>) {
        self.sfx[1].used = 0;
        self.sfx[1].cont = 0;
        self.current_sound_flags = 0;
        self.music.load_periods_flag = self.music.load_periods_flag.wrapping_add(1);
        writes.push(ToneWrite::Lead1Control(16));
    }

    fn end_wave(&mut self, writes: &mut Vec<ToneWrite>) {
        self.sfx[3].used = 0;
        self.sfx[3].cont = 0;
        self.current_sound_flags = 0;
        writes.push(ToneWrite::WaveLinear(0));
        writes.push(ToneWrite::WaveTimerHigh(24));
    }

    fn end_multi(&mut self, writes: &mut Vec<ToneWrite>) {
        self.sfx[4].cont = 0;
        self.current_sound_flags = 0;
        self.sfx[1].used = 0;
        self.sfx[2].used = 0;
        self.music.load_periods_flag = self.music.load_periods_flag.wrapping_add(1);
        writes.push(ToneWrite::Lead1Control(16));
        writes.push(ToneWrite::Lead2Control(16));
        writes.push(ToneWrite::Lead1Sweep(127));
        writes.push(ToneWrite::Lead2Sweep(127));
    }

    fn cont_percussion(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            6 => {
                let ended = self.increment_frame(0);
                let var2 = self.sfx[0].var2;
                if var2 < 2 {
                    if ended {
                        self.sfx[0].var2 = var2.wrapping_add(1);
                    }
                    return;
                }
                if !ended {
                    self.sfx[0].var0 = self.sfx[0].var0.wrapping_add(1);
                    writes.push(ToneWrite::PercussionPeriod(self.sfx[0].var0));
                } else {
                    self.sfx[0].var0 = self.sfx[0].var0.wrapping_sub(3);
                    self.sfx[0].var1 = self.sfx[0].var1.wrapping_add(1);
                    if self.sfx[0].var1 == 15 {
                        self.end_percussion(writes);
                    }
                }
            }
            5 => {
                let ended = self.increment_frame(0);
                if ended {
                    self.end_percussion(writes);
                } else {
                    self.sfx[0].var0 = self.sfx[0].var0.wrapping_add(1);
                    writes.push(ToneWrite::PercussionPeriod(self.sfx[0].var0));
                }
            }
            4 | 3 => {
                if self.increment_frame(0) {
                    self.end_percussion(writes);
                }
            }
            2 => {
                let ended = self.increment_frame(0);
                if ended {
                    self.end_percussion(writes);
                } else {
                    let idx = self.sfx[0].var0 as usize;
                    let env = assets::flame_envelope();
                    let value = env.get(idx).copied().unwrap_or(0);
                    writes.push(ToneWrite::PercussionControl(value));
                    self.sfx[0].var0 = self.sfx[0].var0.wrapping_add(1);
                }
            }
            _ => {}
        }
    }

    fn cont_lead1(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            7 => {
                if self.increment_frame(1) {
                    let idx = self.sfx[1].var0 as usize;
                    let value = assets::missile_pickup_tones().get(idx).copied().unwrap_or(0);
                    if value == 0 {
                        self.end_lead1(writes);
                    } else {
                        writes.push(ToneWrite::Lead1TimerLow(value));
                        writes.push(ToneWrite::Lead1TimerHigh(40));
                        self.sfx[1].var0 = self.sfx[1].var0.wrapping_add(1);
                    }
                }
            }
            6 => {
                if self.increment_frame(1) {
                    self.sfx[1].var0 = self.sfx[1].var0.wrapping_add(1);
                    if self.sfx[1].var0 == 3 {
                        self.end_lead1(writes);
                    } else {
                        let rec = record(SfxId::EnergyPickup);
                        writes.extend(tone_for_channel(SfxChannel::Lead1, &rec));
                    }
                }
            }
            5 | 3 | 2 | 1 => {
                if self.increment_frame(1) {
                    self.end_lead1(writes);
                }
            }
            4 => {
                if self.beam_flags & 1 != 0 {
                    let ended = self.increment_frame(1);
                    if ended {
                        self.end_lead1(writes);
                    } else {
                        let idx = (self.sfx[1].var0 & 1) as usize;
                        let value = assets::ice_beam_tones().get(idx).copied().unwrap_or(0);
                        writes.push(ToneWrite::Lead1TimerLow(value));
                        self.sfx[1].var0 = self.sfx[1].var0.wrapping_add(1);
                    }
                } else if self.increment_frame(1) {
                    self.end_lead1(writes);
                }
            }
            0 => {
                let ended = self.increment_frame(1);
                if ended {
                    let idx = self.sfx[1].var1 as usize;
                    let volume = assets::wave_beam_volumes().get(idx).copied().unwrap_or(0);
                    writes.push(ToneWrite::Lead1Control(volume));
                    self.sfx[1].var1 = self.sfx[1].var1.wrapping_add(1);
                    if volume == 0 {
                        self.end_lead1(writes);
                    }
                } else {
                    let idx = (self.sfx[1].var0 & 1) as usize;
                    let value = assets::wave_beam_tones().get(idx).copied().unwrap_or(0);
                    writes.push(ToneWrite::Lead1TimerLow(value));
                    self.sfx[1].var0 = self.sfx[1].var0.wrapping_add(1);
                }
            }
            _ => {}
        }
    }

    fn inc_period(&mut self) {
        let lo = self.wave_period_low.wrapping_add(self.wave_change_low);
        let carry = if lo < self.wave_period_low { 1 } else { 0 };
        self.wave_period_high = self
            .wave_period_high
            .wrapping_add(self.wave_change_high)
            .wrapping_add(carry);
        self.wave_period_low = lo;
    }

    fn dec_period(&mut self, change_low: u8, change_high: u8) {
        let lo = self.wave_period_low.wrapping_sub(change_low);
        let borrow = if self.wave_period_low < change_low { 1 } else { 0 };
        self.wave_period_high = self.wave_period_high.wrapping_sub(change_high).wrapping_sub(borrow);
        self.wave_period_low = lo;
    }

    fn divide_period(&mut self) -> (u8, u8) {
        let divisor = self.wave_divisor;
        let mut value = ((self.wave_period_high as u16) << 8) | self.wave_period_low as u16;
        let mut rem: u8 = 0;
        let mut carry = ((value >> 15) & 1) as u8;
        value = (value << 1) & 65535;
        for _ in 0..16 {
            rem = (rem << 1) | (carry & 1);
            if rem >= divisor {
                rem = rem.wrapping_sub(divisor);
                carry = 1;
            } else {
                carry = 0;
            }
            let out = ((value >> 15) & 1) as u8;
            value = ((value << 1) | carry as u16) & 65535;
            carry = out;
        }
        self.wave_remainder = rem;
        ((value & 255) as u8, (value >> 8) as u8)
    }

    fn write_wave_period(&self, writes: &mut Vec<ToneWrite>) {
        writes.push(ToneWrite::WaveTimerLow(self.wave_period_low));
        writes.push(ToneWrite::WaveTimerHigh(self.wave_period_high | 8));
    }

    fn cont_wave(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            7 => {
                let ended = self.increment_frame(3);
                if !ended {
                    let (dlo, dhi) = self.divide_period();
                    self.wave_change_low = dlo;
                    self.wave_change_high = dhi;
                    self.inc_period();
                    self.write_wave_period(writes);
                } else {
                    self.dec_period(32, 0);
                    self.sfx[3].var0 = self.sfx[3].var0.wrapping_add(1);
                    if self.sfx[3].var0 == 6 {
                        self.end_wave(writes);
                    }
                }
            }
            6 => {
                if self.increment_frame(3) {
                    self.end_wave(writes);
                } else {
                    let (cl, ch) = (self.wave_change_low, self.wave_change_high);
                    self.dec_period(cl, ch);
                    self.write_wave_period(writes);
                }
            }
            5 => {
                let ended = self.increment_frame(3);
                if ended {
                    let rng = self.random_number;
                    writes.push(ToneWrite::WaveTimerLow(rng | 108));
                    writes.push(ToneWrite::WaveTimerHigh((rng & 1) | 248));
                } else {
                    self.sfx[3].var0 = self.sfx[3].var0.wrapping_add(1);
                    if self.sfx[3].var0 == 9 {
                        self.end_wave(writes);
                    }
                }
            }
            4 => {
                let ended = self.increment_frame(3);
                if !ended {
                    let (cl, ch) = (self.wave_change_low, self.wave_change_high);
                    self.dec_period(cl, ch);
                    self.write_wave_period(writes);
                } else {
                    self.sfx[3].var0 = self.sfx[3].var0.wrapping_add(1);
                    if self.sfx[3].var0 == 9 {
                        self.end_wave(writes);
                    } else {
                        let lo = self.wave_period_low.wrapping_add(37);
                        let carry = if lo < self.wave_period_low { 1 } else { 0 };
                        self.wave_period_high = self.wave_period_high.wrapping_add(carry);
                        self.wave_period_low = lo;
                        self.write_wave_period(writes);
                    }
                }
            }
            3 => {
                if self.increment_frame(3) {
                    self.end_wave(writes);
                }
            }
            2 => {
                let ended = self.increment_frame(3);
                if ended {
                    self.end_wave(writes);
                } else {
                    self.inc_period();
                    let rng = self.random_number;
                    self.sfx[3].var0 = rng & 60;
                    writes.push(ToneWrite::WaveTimerLow((self.wave_period_low & 195) | (rng & 60)));
                    writes.push(ToneWrite::WaveTimerHigh(self.wave_period_high | 64));
                }
            }
            1 => {
                let ended = self.increment_frame(3);
                if ended {
                    self.end_wave(writes);
                } else {
                    let (dlo, dhi) = self.divide_period();
                    self.wave_change_low = dlo;
                    self.wave_change_high = dhi;
                    self.dec_period(dlo, dhi);
                    self.write_wave_period(writes);
                }
            }
            0 => {
                if self.increment_frame(3) {
                    self.sfx[3].var0 = self.sfx[3].var0.wrapping_add(1);
                    if self.sfx[3].var0 == 2 {
                        self.end_wave(writes);
                    } else {
                        let rec = record(SfxId::BombLaunch2);
                        writes.extend(tone_for_channel(SfxChannel::Wave, &rec));
                    }
                }
            }
            _ => {}
        }
    }

    fn cont_multi(&mut self, bit: u8, writes: &mut Vec<ToneWrite>) {
        match bit {
            2 => {
                let ended = self.increment_frame(4);
                if ended {
                    self.end_multi(writes);
                } else {
                    let rng = self.random_number;
                    let r = record(SfxId::SamusHit);
                    writes.extend(tone_for_channel(SfxChannel::Lead1, &r));
                    writes.push(ToneWrite::Lead1TimerLow(rng & 15));
                    writes.extend(tone_for_channel(SfxChannel::Lead2, &r));
                    writes.push(ToneWrite::Lead2TimerLow((rng >> 2) & 15));
                }
            }
            1 => {
                self.sfx[1].var0 = self.sfx[1].var0.wrapping_add(1);
                let nv0 = self.sfx[1].var0;
                let env = assets::boss_hit_envelope();
                let value = env.get(nv0 as usize).copied().unwrap_or(0);
                writes.push(ToneWrite::Lead1Control(value));
                writes.push(ToneWrite::Lead2Control(value));
                if nv0 == 20 {
                    self.end_multi(writes);
                    return;
                }
                let (nv1, nv2) = if nv0 >= 6 {
                    let rng = self.random_number;
                    let v2 = (rng | 16) & 127;
                    let v1 = (v2 << 1) | 1;
                    (v1, v2)
                } else {
                    (self.sfx[1].var1.wrapping_add(2), self.sfx[1].var2.wrapping_add(2))
                };
                self.sfx[1].var1 = nv1;
                self.sfx[1].var2 = nv2;
                writes.push(ToneWrite::Lead2TimerLow(nv1));
                writes.push(ToneWrite::Lead1TimerLow(nv2));
            }
            0 => {
                if self.increment_frame(4) {
                    self.end_multi(writes);
                }
            }
            _ => {}
        }
    }

    // ----- top-level groups -----

    fn run_percussion(&mut self, writes: &mut Vec<ToneWrite>) {
        if self.percussion_init != 0 {
            self.current_sound_flags = self.percussion_init;
            if let Some(bit) = highest_set(self.percussion_init) {
                self.init_percussion(bit, writes);
            }
            return;
        }
        if self.sfx[0].cont != 0 {
            self.current_sound_flags = self.sfx[0].cont;
            if let Some(bit) = highest_set(self.sfx[0].cont) {
                self.cont_percussion(bit, writes);
            }
        }
    }

    fn run_multi_and_lead1(&mut self, writes: &mut Vec<ToneWrite>) {
        if self.multi_init != 0 {
            self.current_sound_flags = self.multi_init;
            if let Some(bit) = highest_set(self.multi_init) {
                self.dispatch_multi_init(bit, writes);
            }
            return;
        }
        if self.sfx[4].cont != 0 {
            self.current_sound_flags = self.sfx[4].cont;
            if let Some(bit) = highest_set(self.sfx[4].cont) {
                self.cont_multi(bit, writes);
            }
            return;
        }
        if self.lead1_init != 0 {
            self.current_sound_flags = self.lead1_init;
            if let Some(bit) = highest_set(self.lead1_init) {
                self.init_lead1(bit, writes);
            }
            return;
        }
        if self.sfx[1].cont != 0 {
            self.current_sound_flags = self.sfx[1].cont;
            if let Some(bit) = highest_set(self.sfx[1].cont) {
                self.cont_lead1(bit, writes);
            }
        }
    }

    fn run_wave(&mut self, writes: &mut Vec<ToneWrite>) {
        if self.wave_init != 0 {
            self.current_sound_flags = self.wave_init;
            if let Some(bit) = highest_set(self.wave_init) {
                self.init_wave(bit, writes);
            }
            return;
        }
        if self.sfx[3].cont != 0 {
            self.current_sound_flags = self.sfx[3].cont;
            if let Some(bit) = highest_set(self.sfx[3].cont) {
                self.cont_wave(bit, writes);
            }
        }
    }

    fn end_or_loop_music(&mut self, writes: &mut Vec<ToneWrite>) {
        if self.music.loops_on_end {
            self.music_loop_flags = self.music_cont_flags;
        } else {
            self.initialize_sound_addresses(writes);
        }
    }

    fn continue_music(&mut self, writes: &mut Vec<ToneWrite>) {
        if self.music_cont_flags == 0 {
            return;
        }
        let children = music::streams_for(self.music.id.unwrap_or(MusicId::Brinstar));
        self.music.used_by_sfx = [self.sfx[1].used, self.sfx[2].used, self.sfx[3].used, self.sfx[0].cont];
        let (w, ended) = music::update_all(&mut self.music, children, assets::sfx_data(), 0);
        writes.extend(w);
        if ended {
            self.end_or_loop_music(writes);
        }
    }

    fn start_music(&mut self, index: u8, writes: &mut Vec<ToneWrite>) -> Option<MusicId> {
        let id = MusicId::from_index(index)?;
        let same = self.music_cont_flags == self.current_sound_flags;
        if same {
            self.clear_special_addresses();
        } else {
            self.initialize_sound_addresses(writes);
        }
        self.music_cont_flags = self.current_sound_flags;
        self.music_init_index = index;
        music::start(&mut self.music, id);
        self.music.used_by_sfx = [self.sfx[1].used, self.sfx[2].used, self.sfx[3].used, self.sfx[0].cont];
        let children = music::streams_for(id);
        let (w, ended) = music::update_all(&mut self.music, children, assets::sfx_data(), 0);
        writes.extend(w);
        if ended {
            self.end_or_loop_music(writes);
        }
        self.music_frame_started = Some(id);
        Some(id)
    }

    fn run_music(&mut self, writes: &mut Vec<ToneWrite>) -> Option<MusicId> {
        if self.music_loop_flags != 0 {
            self.current_sound_flags = self.music_loop_flags;
            let idx = music_index(self.music_loop_flags, false);
            if let Some(idx) = idx {
                let started = self.start_music(idx, writes);
                return started;
            }
            return None;
        }
        if self.music_init_flags != 0 {
            self.current_sound_flags = self.music_init_flags;
            let idx = music_index(self.music_init_flags, false);
            if let Some(idx) = idx {
                return self.start_music(idx, writes);
            }
            return None;
        }
        self.continue_music(writes);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::SoundRequest;

    fn tone_summary(frame: &SoundFrame) -> Vec<ToneWrite> {
        frame.writes.clone()
    }

    #[test]
    fn frame_cycle_starts_with_frame_counter() {
        let mut engine = SoundEngine::new();
        let out = engine.tick(0);
        assert_eq!(out.writes[0], ToneWrite::FrameCounter(192));
    }

    #[test]
    fn percussion_idle_runs_without_writes() {
        let mut engine = SoundEngine::new();
        let out = engine.tick(0);
        assert_eq!(tone_summary(&out), vec![ToneWrite::FrameCounter(192)]);
    }

    #[test]
    fn request_flags_prefer_highest_bit_and_clear_after_frame() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::SamusWalk,
        });
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::BombExplode,
        });
        assert_eq!(engine.percussion_init, bit_value(4) | bit_value(3));
        let out = engine.tick(0);
        // BombExplode wins the highest flag bit.
        assert!(out
            .writes
            .contains(&ToneWrite::PercussionControl(record(SfxId::BombExplode)[0])));
        assert_eq!(engine.percussion_init, 0);
    }

    #[test]
    fn silence_suppresses_everything_and_clears_requests() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::WaveBeam,
        });
        engine.submit(SoundRequest::Silence(true));
        let out = engine.tick(0);
        assert_eq!(
            out.writes,
            vec![
                ToneWrite::FrameCounter(192),
                ToneWrite::Lead1Control(16),
                ToneWrite::Lead2Control(16),
                ToneWrite::PercussionControl(16),
                ToneWrite::WaveLinear(0),
                ToneWrite::DirectLoad(0),
            ]
        );
        assert_eq!(engine.lead1_init, 0);
        assert_eq!(engine.current_sound_flags, 0);
    }

    #[test]
    fn pause_first_frame_silences_but_does_not_replay() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::Pause(true));
        let first = engine.tick(0);
        assert_eq!(*first.writes.last().unwrap(), ToneWrite::DirectLoad(0));
        assert!(!first.writes.contains(&ToneWrite::Lead1Control(128)));
        assert!(engine.sfx_paused);
        assert_eq!(engine.pause_status, 0);
    }

    #[test]
    fn pause_replays_every_fourth_frame_and_stops_at_eighteen() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::Pause(true));
        let _ = engine.tick(0); // enter pause
        let mut replay_ticks = Vec::new();
        for i in 1..=18u8 {
            let out = engine.tick(0);
            if out.writes.iter().any(|w| matches!(w, ToneWrite::Lead1Control(128))) {
                replay_ticks.push(i);
            }
        }
        assert_eq!(replay_ticks, vec![4, 8, 12, 16]);
        assert_eq!(engine.pause_status, 18);
        let after = engine.tick(0);
        assert_eq!(after.writes, vec![ToneWrite::FrameCounter(192)]);
    }

    #[test]
    fn game_paused_uses_lead1_four_byte_record() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::Pause(true));
        let _ = engine.tick(0);
        for _ in 0..3 {
            let _ = engine.tick(0);
        }
        let out = engine.tick(0);
        let rec = record(SfxId::GamePaused);
        let expected = tone_for_channel(SfxChannel::Lead1, &rec);
        for w in expected {
            assert!(out.writes.contains(&w), "missing {w:?}");
        }
    }

    #[test]
    fn lead1_sfx_init_has_four_writes_in_order() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::MissilePickup,
        });
        let out = engine.tick(0);
        let rec = record(SfxId::MissilePickup);
        assert_eq!(
            out.writes[1..5],
            [
                ToneWrite::Lead1Control(rec[0]),
                ToneWrite::Lead1Sweep(rec[1]),
                ToneWrite::Lead1TimerLow(rec[2]),
                ToneWrite::Lead1TimerHigh(rec[3]),
            ]
        );
    }

    #[test]
    fn wave_sfx_init_has_four_writes_in_order() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Wave,
            id: SfxId::Door,
        });
        let out = engine.tick(0);
        let rec = record(SfxId::Door);
        assert_eq!(
            out.writes[1..5],
            [
                ToneWrite::WaveLinear(rec[0]),
                ToneWrite::WaveAux(rec[1]),
                ToneWrite::WaveTimerLow(rec[2]),
                ToneWrite::WaveTimerHigh(rec[3]),
            ]
        );
    }

    #[test]
    fn percussion_sfx_init_has_four_writes_in_order() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::BombExplode,
        });
        let out = engine.tick(0);
        let rec = record(SfxId::BombExplode);
        assert_eq!(
            out.writes[1..5],
            [
                ToneWrite::PercussionControl(rec[0]),
                ToneWrite::PercussionAux(rec[1]),
                ToneWrite::PercussionPeriod(rec[2]),
                ToneWrite::PercussionLength(rec[3]),
            ]
        );
    }

    #[test]
    fn sfx_used_reports_channel_types_not_one_based_ids() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::EnemyHit,
        });
        let out = engine.tick(0);
        assert_eq!(out.sfx_used, [1, 0, 0]);

        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Wave,
            id: SfxId::Door,
        });
        let out = engine.tick(0);
        assert_eq!(out.sfx_used, [1, 0, 3]);
    }

    #[test]
    fn samus_hit_sets_both_lead_used_flags() {
        let mut engine = SoundEngine::new();
        engine.random_number = 85;
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Multi,
            id: SfxId::SamusHit,
        });
        let out = engine.tick(0);
        assert_eq!(out.sfx_used, [1, 2, 0]);
        let rec = record(SfxId::SamusHit);
        let n = rec.len();
        let has_sq1 = out.writes.windows(n + 1).any(|w| {
            w[..n].iter().eq(tone_for_channel(SfxChannel::Lead1, &rec).iter())
                && w[n] == ToneWrite::Lead1TimerLow(85 & 15)
        });
        assert!(has_sq1);
    }

    #[test]
    fn lead1_cont_counts_frames_and_silences_on_end() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::ShortRangeShot,
        });
        let _ = engine.tick(0);
        let out = engine.tick(0);
        assert_eq!(out.sfx_used, [1, 0, 0]);
        let out = engine.tick(0);
        assert_eq!(out.sfx_used, [1, 0, 0]);
        let out = engine.tick(0);
        assert_eq!(out.sfx_used, [0, 0, 0]);
        assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
    }

    #[test]
    fn percussion_cont_reends_and_fades() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::MissileLaunch,
        });
        let init = engine.tick(0);
        assert!(init
            .writes
            .contains(&ToneWrite::PercussionControl(record(SfxId::MissileLaunch)[0])));
        let out = engine.tick(0);
        assert!(out.writes.contains(&ToneWrite::PercussionPeriod(11)));
    }

    #[test]
    fn wave_sfx_init_sets_period_state() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Wave,
            id: SfxId::Beep,
        });
        let _ = engine.tick(0);
        assert_eq!(engine.wave_period_low, 0);
    }

    #[test]
    fn wave_cont_door_decays_period() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Wave,
            id: SfxId::Door,
        });
        let _ = engine.tick(0);
        let out = engine.tick(0);
        assert!(out.writes.contains(&ToneWrite::WaveTimerLow(33)));
        assert!(out.writes.contains(&ToneWrite::WaveTimerHigh(10)));
    }

    #[test]
    fn music_init_loads_header_and_starts_four_blocks() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let out = engine.tick(0);
        assert_eq!(out.music_started, Some(MusicId::Brinstar));
        let headers = assets::song_headers();
        let base = MusicId::Brinstar.index() as usize * 13;
        assert_eq!(engine.music.note_len_offset, headers[base]);
        assert_eq!(engine.music.loops_on_end, headers[base + 1] != 0);
        assert_eq!(engine.music.tri_counter_control, headers[base + 2]);
        assert_eq!(engine.music.blocks[0].instr_delay, assets::note_length_at(15));
        assert!(out
            .writes
            .contains(&ToneWrite::Lead1TimerLow(assets::music_notes()[47])));
        assert!(out
            .writes
            .contains(&ToneWrite::Lead1TimerHigh(assets::music_notes()[46] | 8)));
        assert_eq!(engine.music_cont_flags, 1);
    }

    #[test]
    fn music_continue_advances_delay() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let _ = engine.tick(0);
        let out = engine.tick(0);
        assert!(out.writes.iter().any(|w| matches!(w, ToneWrite::Lead1Control(_))));
        assert_eq!(engine.music_cont_flags, 1);
    }

    #[test]
    fn multi_init_can_trigger_music_init_via_high_bits() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::PowerUp));
        let out = engine.tick(0);
        assert_eq!(out.music_started, Some(MusicId::PowerUp));
        assert_eq!(engine.music_cont_flags, 64);
    }

    #[test]
    fn wave_sfx_samus_die_clears_sound_addresses_then_starts() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let _ = engine.tick(0);
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Wave,
            id: SfxId::SamusDie,
        });
        let out = engine.tick(0);
        assert_eq!(engine.music_cont_flags, 0);
        assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
        assert_eq!(engine.wave_divisor, 21);
    }

    #[test]
    fn same_music_flags_restart_only_clears_special_addresses() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let _ = engine.tick(0);
        engine.sfx[1].used = 1;
        engine.music.load_periods_flag = 2;
        engine.music_loop_flags = 1;
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let out = engine.tick(0);
        assert_eq!(engine.music_cont_flags, 1);
        assert_eq!(engine.sfx[1].used, 1);
        // The same-frame envelope update consumes the pending period flag.
        assert_eq!(engine.music.load_periods_flag, 0);
        assert_eq!(engine.music_loop_flags, 0);
        assert!(!out.writes.contains(&ToneWrite::Lead1Control(16)));
    }

    #[test]
    fn music_init_loads_first_note_same_frame() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let out = engine.tick(0);
        assert_eq!(engine.music.blocks[0].instr_delay, assets::note_length_at(15));
        assert!(out
            .writes
            .contains(&ToneWrite::Lead1TimerLow(assets::music_notes()[47])));
        assert!(out
            .writes
            .contains(&ToneWrite::Lead1TimerHigh(assets::music_notes()[46] | 8)));
    }

    #[test]
    fn pause_and_silence_are_independent_flags() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::Pause(true));
        let _ = engine.tick(0);
        engine.submit(SoundRequest::Silence(true));
        let out = engine.tick(0);
        assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
        assert!(!engine.sfx_paused);
    }
    #[test]
    fn loop_end_restores_full_clean_sound_addresses() {
        let mut engine = SoundEngine::new();
        engine.music.loops_on_end = false;
        engine.music_cont_flags = 5;
        engine.music.load_periods_flag = 3;
        engine.music.tri_counter_control = 7;
        engine.music_loop_flags = 9;
        engine.sfx_paused = true;
        engine.sfx[0].cont = 4;
        engine.sfx[1].used = 1;
        engine.sfx[1].cont = 64;
        engine.sfx[2].used = 2;
        engine.sfx[2].cont = 32;
        engine.sfx[3].used = 3;
        engine.sfx[3].cont = 16;
        engine.sfx[4].cont = 4;
        let mut writes = Vec::new();
        engine.end_or_loop_music(&mut writes);
        assert_eq!(writes, clear_sounds());
        for state in &engine.sfx {
            assert_eq!((state.used, state.cont), (0, 0));
        }
        assert_eq!(engine.music_cont_flags, 0);
        assert_eq!(engine.music.load_periods_flag, 0);
        assert_eq!(engine.music.tri_counter_control, 0);
        assert!(!engine.sfx_paused);
        assert_eq!(engine.music_loop_flags, 0);
        assert!(!engine.music.loops_on_end);
    }

    #[test]
    fn looping_music_keeps_state_and_sets_loop_flags() {
        let mut engine = SoundEngine::new();
        engine.music.loops_on_end = true;
        engine.music_cont_flags = 1;
        engine.sfx[1].used = 1;
        let mut writes = Vec::new();
        engine.end_or_loop_music(&mut writes);
        assert!(writes.is_empty());
        assert_eq!(engine.music_loop_flags, 1);
        assert_eq!(engine.music_cont_flags, 1);
        assert_eq!(engine.sfx[1].used, 1);
    }

    #[test]
    fn continue_music_passes_percussion_sfx_cont_to_music_channel() {
        assert!(assets::song_stream(MusicId::Brinstar.index() as usize, 3).is_some());
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let _ = engine.tick(0);
        engine.music.blocks[3].instr_delay = 1;
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::BombExplode,
        });
        let out = engine.tick(0);
        assert_ne!(engine.sfx[0].cont & 252, 0);
        assert_eq!(engine.music.used_by_sfx[3], engine.sfx[0].cont);
        let percussion_writes = out
            .writes
            .iter()
            .filter(|w| {
                matches!(
                    w,
                    ToneWrite::PercussionControl(_)
                        | ToneWrite::PercussionAux(_)
                        | ToneWrite::PercussionPeriod(_)
                        | ToneWrite::PercussionLength(_)
                )
            })
            .count();
        assert_eq!(percussion_writes, 4);
    }

    #[test]
    fn samus_hit_multi_cont_repeats_then_ends_after_random_length() {
        let mut engine = SoundEngine::new();
        engine.random_number = 85;
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Multi,
            id: SfxId::SamusHit,
        });
        let init = engine.tick(0);
        assert_eq!(init.sfx_used, [1, 2, 0]);
        assert_eq!(engine.sfx[4].length, 2);
        let cont = engine.tick(0);
        assert_eq!(cont.sfx_used, [1, 2, 0]);
        let rec = record(SfxId::SamusHit);
        assert!(cont.writes.contains(&ToneWrite::Lead1Control(rec[0])));
        let end = engine.tick(0);
        assert_eq!(end.sfx_used, [0, 0, 0]);
        assert!(end.writes.contains(&ToneWrite::Lead1Control(16)));
        assert!(end.writes.contains(&ToneWrite::Lead2Control(16)));
        assert!(end.writes.contains(&ToneWrite::Lead1Sweep(127)));
        assert!(end.writes.contains(&ToneWrite::Lead2Sweep(127)));
        assert_eq!(engine.music.load_periods_flag, 1);
    }

    #[test]
    fn boss_hit_multi_cont_uses_envelope_and_ends_at_twenty_steps() {
        let mut engine = SoundEngine::new();
        engine.random_number = 0;
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Multi,
            id: SfxId::BossHitLead1,
        });
        let init = engine.tick(0);
        assert_eq!(init.sfx_used, [1, 2, 0]);
        for step in 1..=19u8 {
            let out = engine.tick(0);
            assert_eq!(out.sfx_used, [1, 2, 0]);
            if step == 6 {
                assert!(out.writes.contains(&ToneWrite::Lead2TimerLow(33)));
                assert!(out.writes.contains(&ToneWrite::Lead1TimerLow(16)));
            }
            assert!(out
                .writes
                .contains(&ToneWrite::Lead1Control(assets::boss_hit_envelope()[step as usize])));
        }
        let end = engine.tick(0);
        assert_eq!(end.sfx_used, [0, 0, 0]);
        assert!(end.writes.contains(&ToneWrite::Lead1Control(16)));
    }

    #[test]
    fn incorrect_password_multi_cont_lasts_thirty_two_frames() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Multi,
            id: SfxId::IncorrectPasswordLead1,
        });
        let init = engine.tick(0);
        assert_eq!(init.sfx_used, [1, 2, 0]);
        for tick in 1..32u8 {
            let out = engine.tick(0);
            assert_eq!(out.sfx_used, [1, 2, 0], "tick={tick}");
        }
        let end = engine.tick(0);
        assert_eq!(end.sfx_used, [0, 0, 0]);
        assert!(end.writes.contains(&ToneWrite::Lead1Control(16)));
    }

    #[test]
    fn spit_flame_cont_writes_envelope_then_silences() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::SpitFlame,
        });
        let _ = engine.tick(0);
        let first = engine.tick(0);
        assert!(first
            .writes
            .contains(&ToneWrite::PercussionControl(assets::flame_envelope()[0])));
        let mut ended = false;
        for _ in 0..19 {
            let out = engine.tick(0);
            if engine.sfx[0].cont == 0 {
                assert!(out.writes.contains(&ToneWrite::PercussionControl(16)));
                ended = true;
                break;
            }
        }
        assert!(ended);
    }

    #[test]
    fn screw_attack_cont_steps_period_and_ends_after_glide() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Percussion,
            id: SfxId::ScrewAttack,
        });
        let _ = engine.tick(0);
        let mut saw_period = false;
        let mut ended = false;
        for _ in 0..200 {
            let out = engine.tick(0);
            if out.writes.iter().any(|w| matches!(w, ToneWrite::PercussionPeriod(_))) {
                saw_period = true;
            }
            if engine.sfx[0].cont == 0 {
                assert!(out.writes.contains(&ToneWrite::PercussionControl(16)));
                ended = true;
                break;
            }
        }
        assert!(saw_period);
        assert!(ended);
    }

    #[test]
    fn energy_pickup_cont_reloads_twice_then_ends() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::EnergyPickup,
        });
        let _ = engine.tick(0);
        let rec = record(SfxId::EnergyPickup);
        for tick in 1..=18u8 {
            let out = engine.tick(0);
            if tick == 6 || tick == 12 {
                assert_eq!(out.sfx_used, [1, 0, 0]);
                assert!(out.writes.contains(&ToneWrite::Lead1Control(rec[0])));
            }
            if tick == 18 {
                assert_eq!(out.sfx_used, [0, 0, 0]);
                assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
            }
        }
    }

    #[test]
    fn missile_pickup_cont_cycles_tone_table_then_ends() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::MissilePickup,
        });
        let _ = engine.tick(0);
        let mut saw_tone = false;
        let mut ended = false;
        for _ in 0..100 {
            let out = engine.tick(0);
            if out.writes.iter().any(|w| matches!(w, ToneWrite::Lead1TimerLow(_))) {
                saw_tone = true;
            }
            if engine.sfx[1].used == 0 {
                ended = true;
                assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
                break;
            }
        }
        assert!(saw_tone);
        assert!(ended);
    }

    #[test]
    fn ice_beam_cont_writes_alternating_tone_then_ends() {
        let mut engine = SoundEngine::new();
        engine.beam_flags = 1;
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::IceBeam,
        });
        let init = engine.tick(0);
        assert_eq!(engine.sfx[1].length, 7);
        let first = engine.tick(0);
        assert!(init
            .writes
            .contains(&ToneWrite::Lead1Control(record(SfxId::IceBeam)[0])));
        assert!(first
            .writes
            .contains(&ToneWrite::Lead1TimerLow(assets::ice_beam_tones()[0])));
        let mut ended = false;
        for _ in 0..20 {
            let out = engine.tick(0);
            if engine.sfx[1].used == 0 {
                assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
                ended = true;
                break;
            }
        }
        assert!(ended);
    }

    #[test]
    fn wave_beam_cont_writes_tones_and_volume_steps_then_ends() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::WaveBeam,
        });
        let _ = engine.tick(0);
        let first = engine.tick(0);
        assert!(first
            .writes
            .contains(&ToneWrite::Lead1TimerLow(assets::wave_beam_tones()[0])));
        let mut saw_volume = false;
        let mut ended = false;
        for _ in 0..100 {
            let out = engine.tick(0);
            if out
                .writes
                .iter()
                .any(|w| matches!(w, ToneWrite::Lead1Control(v) if assets::wave_beam_volumes().contains(v)))
            {
                saw_volume = true;
            }
            if engine.sfx[1].used == 0 {
                ended = true;
                assert!(out.writes.contains(&ToneWrite::Lead1Control(16)));
                break;
            }
        }
        assert!(saw_volume);
        assert!(ended);
    }

    #[test]
    fn tick_reports_high_level_audio_events_and_keeps_tone_writes() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::WaveBeam,
        });
        engine.submit(SoundRequest::Silence(true));
        let out = engine.tick(0);
        assert_eq!(
            out.events,
            vec![
                AudioEvent::MusicInit(MusicId::Brinstar),
                AudioEvent::SfxInit {
                    channel: SfxChannel::Lead1,
                    id: SfxId::WaveBeam
                },
                AudioEvent::Silence(true),
            ]
        );
        // NES 写流保持原有 silence 清理行为：帧计数器 + 清除各通道。
        assert_eq!(
            out.writes,
            vec![
                ToneWrite::FrameCounter(192),
                ToneWrite::Lead1Control(16),
                ToneWrite::Lead2Control(16),
                ToneWrite::PercussionControl(16),
                ToneWrite::WaveLinear(0),
                ToneWrite::DirectLoad(0),
            ]
        );
        assert_eq!(out.music_started, None);
        assert!(engine.tick(0).events.is_empty(), "事件只应随接受它的那一帧发出");
    }

    #[test]
    fn music_start_is_emitted_after_requested_events() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::MusicInit(MusicId::Brinstar));
        let out = engine.tick(0);
        assert_eq!(out.music_started, Some(MusicId::Brinstar));
        assert_eq!(
            out.events,
            vec![
                AudioEvent::MusicInit(MusicId::Brinstar),
                AudioEvent::MusicStarted(MusicId::Brinstar),
            ]
        );
    }

    #[test]
    fn ignored_pause_sfx_request_is_not_reported_as_event() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::GamePaused,
        });
        let out = engine.tick(0);
        assert!(out.events.is_empty());
        assert_eq!(out.music_started, None);
    }

    #[test]
    fn pause_branch_carries_events_and_clears_queue() {
        let mut engine = SoundEngine::new();
        engine.submit(SoundRequest::Pause(true));
        engine.submit(SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::WaveBeam,
        });
        let out = engine.tick(0);
        assert_eq!(
            out.events,
            vec![
                AudioEvent::Pause(true),
                AudioEvent::SfxInit {
                    channel: SfxChannel::Lead1,
                    id: SfxId::WaveBeam
                },
            ]
        );
        assert_eq!(out.music_started, None);
        assert!(out.writes.contains(&ToneWrite::FrameCounter(192)));
        assert!(engine.tick(0).events.is_empty(), "暂停分支同样只发一帧事件");
    }
}
