//! Semantic state for the game sound scheduler.

use crate::sound::{AudioEvent, MusicId, SfxChannel, SfxId, ToneWrite};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SfxState {
    pub id: Option<SfxId>,
    pub length: u8,
    pub frame: u8,
    pub var0: u8,
    pub var1: u8,
    pub var2: u8,
    pub used: u8,
    pub cont: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MusicBlock {
    pub instr_length: u8,
    pub repeat_counter: u8,
    pub instr_id: u8,
    pub repeat_id: u8,
    pub instr_delay: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MusicState {
    pub id: Option<MusicId>,
    pub playing: bool,
    pub blocks: [MusicBlock; 4],
    pub note_len_offset: u8,
    pub loops_on_end: bool,
    pub tri_counter_control: u8,
    pub duty: [u8; 4],
    pub env_index: [u8; 4],
    pub sweep: [u8; 4],
    pub used_by_sfx: [u8; 4],
    pub period_lo: [u8; 4],
    pub period_hi: [u8; 4],
    pub volume_index: [u8; 2],
    pub volume_data: [u8; 2],
    pub load_periods_flag: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEngine {
    pub percussion_init: u8,
    pub multi_init: u8,
    pub lead1_init: u8,
    pub lead2_init: u8,
    pub wave_init: u8,
    pub music_init_flags: u8,
    pub music_loop_flags: u8,
    pub music_cont_flags: u8,
    pub current_sound_flags: u8,
    pub silence: bool,
    pub pause_active: bool,
    pub sfx_paused: bool,
    pub pause_status: u8,
    pub sfx: [SfxState; 5],
    pub slot_ids: [[Option<SfxId>; 8]; 5],
    pub music: MusicState,
    pub music_init_index: u8,
    pub music_frame_started: Option<MusicId>,
    pub frame_counter: u8,
    pub beam_flags: u8,
    pub random_number: u8,
    /// Shared wave-channel SFX period state (period low/high and glide).
    pub wave_period_low: u8,
    pub wave_period_high: u8,
    pub wave_change_low: u8,
    pub wave_change_high: u8,
    pub wave_divisor: u8,
    pub wave_remainder: u8,
    /// 引擎接受但尚未随 `tick` 发出的事件队列。
    pub pending_events: Vec<AudioEvent>,
}

impl Default for SoundEngine {
    fn default() -> Self {
        Self {
            percussion_init: 0,
            multi_init: 0,
            lead1_init: 0,
            lead2_init: 0,
            wave_init: 0,
            music_init_flags: 0,
            music_loop_flags: 0,
            music_cont_flags: 0,
            current_sound_flags: 0,
            silence: false,
            pause_active: false,
            sfx_paused: false,
            pause_status: 0,
            sfx: [SfxState::default(); 5],
            slot_ids: [[None; 8]; 5],
            music: MusicState::default(),
            music_init_index: 0,
            music_frame_started: None,
            frame_counter: 192,
            beam_flags: 0,
            random_number: 0,
            wave_period_low: 0,
            wave_period_high: 0,
            wave_change_low: 0,
            wave_change_high: 0,
            wave_divisor: 0,
            wave_remainder: 0,
            pending_events: Vec::new(),
        }
    }
}

impl SoundEngine {
    pub fn new() -> Self {
        Self::default()
    }
}

pub fn bit_value(bit: u8) -> u8 {
    1u8 << bit
}

pub fn tone_for_channel(channel: SfxChannel, record: &[u8; 4]) -> Vec<ToneWrite> {
    match channel {
        SfxChannel::Percussion => vec![
            ToneWrite::PercussionControl(record[0]),
            ToneWrite::PercussionAux(record[1]),
            ToneWrite::PercussionPeriod(record[2]),
            ToneWrite::PercussionLength(record[3]),
        ],
        SfxChannel::Lead1 => vec![
            ToneWrite::Lead1Control(record[0]),
            ToneWrite::Lead1Sweep(record[1]),
            ToneWrite::Lead1TimerLow(record[2]),
            ToneWrite::Lead1TimerHigh(record[3]),
        ],
        SfxChannel::Lead2 | SfxChannel::Multi => vec![
            ToneWrite::Lead2Control(record[0]),
            ToneWrite::Lead2Sweep(record[1]),
            ToneWrite::Lead2TimerLow(record[2]),
            ToneWrite::Lead2TimerHigh(record[3]),
        ],
        SfxChannel::Wave => vec![
            ToneWrite::WaveLinear(record[0]),
            ToneWrite::WaveAux(record[1]),
            ToneWrite::WaveTimerLow(record[2]),
            ToneWrite::WaveTimerHigh(record[3]),
        ],
    }
}

pub fn clear_sounds() -> Vec<ToneWrite> {
    vec![
        ToneWrite::Lead1Control(16),
        ToneWrite::Lead2Control(16),
        ToneWrite::PercussionControl(16),
        ToneWrite::WaveLinear(0),
        ToneWrite::DirectLoad(0),
    ]
}

pub fn silence_tone(channel: SfxChannel) -> Vec<ToneWrite> {
    match channel {
        SfxChannel::Percussion => vec![ToneWrite::PercussionControl(16)],
        SfxChannel::Lead1 => vec![ToneWrite::Lead1Control(16)],
        SfxChannel::Lead2 => vec![ToneWrite::Lead2Control(16)],
        SfxChannel::Wave => vec![ToneWrite::WaveLinear(0), ToneWrite::WaveTimerHigh(24)],
        SfxChannel::Multi => vec![
            ToneWrite::Lead1Control(16),
            ToneWrite::Lead1Sweep(127),
            ToneWrite::Lead2Control(16),
            ToneWrite::Lead2Sweep(127),
        ],
    }
}
