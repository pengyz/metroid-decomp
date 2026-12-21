//! Music-channel virtual machine and volume-envelope state.

use crate::sound::state::{MusicBlock, MusicState};
use game_data::assets;
use game_domain::sound::{MusicId, ToneWrite};

fn duty_for(id: MusicId) -> [u8; 2] {
    match id {
        MusicId::Ridley => [179, 179],
        MusicId::Tourian
        | MusicId::ItemRoom
        | MusicId::Kraid
        | MusicId::MotherBrain => [146, 150],
        MusicId::Norfair | MusicId::Brinstar => [52, 52],
        MusicId::Escape => [244, 244],
        MusicId::FadeIn => [52, 52],
        MusicId::PowerUp | MusicId::Intro => [182, 246],
        MusicId::End => [245, 246],
    }
}

pub fn streams_for(id: MusicId) -> [Option<&'static [u8]>; 4] {
    [
        assets::song_stream(id.index() as usize, 0),
        assets::song_stream(id.index() as usize, 1),
        assets::song_stream(id.index() as usize, 2),
        assets::song_stream(id.index() as usize, 3),
    ]
}

pub fn start(music: &mut MusicState, id: MusicId) {
    let headers = assets::song_headers();
    let base = id.index() as usize * 13;
    let header = headers.get(base..base + 13).unwrap_or(&[0; 13]);
    music.id = Some(id);
    music.playing = true;
    music.note_len_offset = header[0];
    music.loops_on_end = header[1] != 0;
    music.tri_counter_control = header[2];
    music.env_index = [header[3], header[4], 0, 0];
    let d = duty_for(id);
    music.duty = [d[0], d[1], 0, 0];
    music.sweep = [127, 127, 0, 0];
    for block in &mut music.blocks {
        block.instr_delay = 1;
        block.instr_id = 0;
    }
}

pub fn tri_linear_count(control: u8, frames: u8) -> u8 {
    if control & 15 != 0 {
        return control & 15;
    }
    if control & 240 != 0 {
        return 255;
    }
    let value = frames.wrapping_sub(1).wrapping_mul(4);
    value.min(60)
}

fn step_channel(
    ch: usize,
    stream: &[u8],
    sfx_data: &[u8],
    guard_mask: u8,
    music: &mut MusicState,
) -> (Vec<ToneWrite>, bool) {
    let mut writes = Vec::new();
    let mut block = music.blocks[ch];
    if guard_mask & (1u8 << ch) == 0 {
        block.instr_delay = block.instr_delay.wrapping_sub(1);
    }
    if block.instr_delay != 0 {
        music.blocks[ch] = block;
        return (writes, false);
    }

    let note: u8 = loop {
        let y = block.instr_id;
        block.instr_id = block.instr_id.wrapping_add(1);
        let instr = stream.get(y as usize).copied().unwrap_or(0);
        if instr == 0 {
            music.blocks[ch] = block;
            return (writes, true);
        }
        if instr == 255 {
            if block.repeat_counter != 0 {
                block.repeat_counter = block.repeat_counter.wrapping_sub(1);
                block.instr_id = block.repeat_id;
            }
            continue;
        }
        if instr & 192 == 192 {
            block.repeat_counter = (instr & 63).wrapping_sub(1);
            block.repeat_id = block.instr_id;
            continue;
        }
        if instr & 176 == 176 {
            let idx = (instr & 15).wrapping_add(music.note_len_offset);
            let frames = assets::note_length_at(idx);
            block.instr_length = frames;
            let ny = block.instr_id;
            block.instr_id = block.instr_id.wrapping_add(1);
            break stream.get(ny as usize).copied().unwrap_or(0);
        }
        break instr;
    };

    if ch == 3 {
        if music.used_by_sfx[3] & 252 == 0 {
            writes.push(ToneWrite::PercussionControl(
                sfx_data.get(note as usize).copied().unwrap_or(0),
            ));
            writes.push(ToneWrite::PercussionPeriod(
                sfx_data.get(note as usize + 1).copied().unwrap_or(0),
            ));
            writes.push(ToneWrite::PercussionLength(
                sfx_data.get(note as usize + 2).copied().unwrap_or(0),
            ));
        }
        block.instr_delay = block.instr_length;
        music.blocks[ch] = block;
        return (writes, false);
    }

    let notes = assets::music_notes();
    let high = notes.get(note as usize).copied().unwrap_or(0);
    let low = notes.get(note as usize + 1).copied().unwrap_or(0);
    if low != 0 {
        music.period_lo[ch] = low;
        music.period_hi[ch] = high | 8;
    }
    let control = if low == 0 {
        if ch == 2 { 0 } else { 16 }
    } else {
        music.duty[ch]
    };
    let used = music.used_by_sfx[ch];
    if used.wrapping_sub(1) == ch as u8 {
        block.instr_delay = block.instr_length;
        music.blocks[ch] = block;
        return (writes, false);
    }
    if ch == 2 {
        // Triangle: the linear counter is driven from the note-length
        // calculation; rests silence it.
        let linear = if low == 0 {
            0
        } else {
            tri_linear_count(music.tri_counter_control, block.instr_length)
        };
        writes.push(ToneWrite::WaveLinear(linear));
        writes.push(ToneWrite::WaveTimerLow(music.period_lo[2]));
        writes.push(ToneWrite::WaveTimerHigh(music.period_hi[2]));
        writes.push(ToneWrite::WaveAux(music.sweep[2]));
    } else {
        if music.env_index[ch] == 0 {
            let w = if ch == 0 {
                ToneWrite::Lead1Control(control)
            } else {
                ToneWrite::Lead2Control(control)
            };
            writes.push(w);
        }
        music.volume_data[ch] = control;
        if ch == 0 {
            writes.push(ToneWrite::Lead1TimerLow(music.period_lo[0]));
            writes.push(ToneWrite::Lead1TimerHigh(music.period_hi[0]));
            writes.push(ToneWrite::Lead1Sweep(music.sweep[0]));
        } else {
            writes.push(ToneWrite::Lead2TimerLow(music.period_lo[1]));
            writes.push(ToneWrite::Lead2TimerHigh(music.period_hi[1]));
            writes.push(ToneWrite::Lead2Sweep(music.sweep[1]));
        }
    }
    block.instr_delay = block.instr_length;
    music.blocks[ch] = block;
    (writes, false)
}

fn update_envelope(x: usize, writes: &mut Vec<ToneWrite>, music: &mut MusicState) {
    let env_index = music.env_index[x];
    if env_index == 0 {
        return;
    }
    if music.load_periods_flag != 0 {
        writes.push(ToneWrite::Lead1Sweep(music.sweep[0]));
        writes.push(ToneWrite::Lead1TimerLow(music.period_lo[0]));
        writes.push(ToneWrite::Lead1TimerHigh(music.period_hi[0]));
        writes.push(ToneWrite::Lead2Sweep(music.sweep[1]));
        writes.push(ToneWrite::Lead2TimerLow(music.period_lo[1]));
        writes.push(ToneWrite::Lead2TimerHigh(music.period_hi[1]));
        music.load_periods_flag = 0;
    }
    let (y, byte_event) = if music.volume_data[x] == 16 {
        music.volume_index[x] = music.volume_index[x].wrapping_add(1);
        (16, None)
    } else {
        let env = assets::volume_envelope(env_index.wrapping_sub(1) as usize);
        let byte = env
            .get(music.volume_index[x] as usize)
            .copied()
            .unwrap_or(255);
        let y = match byte {
            255 => music.duty[x],
            240 => 16,
            other => {
                music.volume_index[x] = music.volume_index[x].wrapping_add(1);
                (music.duty[x] & 240) | other
            }
        };
        (y, Some(byte))
    };
    let _ = byte_event;
    if music.used_by_sfx[x] != 0 {
        return;
    }
    let w = if x == 0 {
        ToneWrite::Lead1Control(y)
    } else {
        ToneWrite::Lead2Control(y)
    };
    writes.push(w);
}

pub fn update_all(
    music: &mut MusicState,
    streams: [Option<&[u8]>; 4],
    sfx_data: &[u8],
    guard_mask: u8,
) -> (Vec<ToneWrite>, bool) {
    let mut writes = Vec::new();
    if music.blocks[0].instr_delay == 1 {
        music.volume_index[0] = 1;
    }
    if music.blocks[1].instr_delay == 1 {
        music.volume_index[1] = 1;
    }
    for ch in 0..4 {
        let Some(stream) = streams[ch] else {
            continue;
        };
        if stream.is_empty() {
            continue;
        }
        let (w, ended) = step_channel(ch, stream, sfx_data, guard_mask, music);
        writes.extend(w);
        if ended {
            return (writes, true);
        }
    }
    update_envelope(0, &mut writes, music);
    update_envelope(1, &mut writes, music);
    (writes, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_domain::sound::ToneWrite;

    fn stream_step(ch: usize, stream: &[u8], guard: u8, music: &mut MusicState) -> (Vec<ToneWrite>, bool) {
        step_channel(ch, stream, assets::sfx_data(), guard, music)
    }

    #[test]
    fn percussion_channel_skips_writes_when_sfx_cont_has_real_bits() {
        let stream = [176u8, 0u8];
        let data = assets::sfx_data();
        for (cont, expected) in [(1u8, true), (2u8, true), (4u8, false), (16u8, false)] {
            let mut music = MusicState {
                used_by_sfx: [0, 0, 0, cont],
                ..MusicState::default()
            };
            music.blocks[3] = MusicBlock {
                instr_delay: 0,
                ..MusicBlock::default()
            };
            let (writes, ended) = stream_step(3, &stream, 8, &mut music);
            assert!(!ended);
            if expected {
                assert_eq!(
                    writes,
                    vec![
                        ToneWrite::PercussionControl(data[0]),
                        ToneWrite::PercussionPeriod(data[1]),
                        ToneWrite::PercussionLength(data[2]),
                    ],
                    "cont={cont}"
                );
            } else {
                assert!(writes.is_empty(), "cont={cont}");
            }
            assert_eq!(music.blocks[3].instr_delay, assets::note_length_at(0));
        }
    }

    #[test]
    fn lead_and_wave_channels_skip_writes_while_sfx_owns_them() {
        let stream = [176u8, 0u8];
        let mut music = MusicState {
            used_by_sfx: [1, 2, 3, 0],
            ..MusicState::default()
        };
        music.blocks[0] = MusicBlock {
            instr_delay: 0,
            ..MusicBlock::default()
        };
        let (writes, ended) = stream_step(0, &stream, 1, &mut music);
        assert!(!ended);
        assert!(writes.is_empty());
        assert_eq!(music.blocks[0].instr_delay, assets::note_length_at(0));

        music.blocks[2] = MusicBlock {
            instr_delay: 0,
            ..MusicBlock::default()
        };
        let (writes, ended) = stream_step(2, &stream, 4, &mut music);
        assert!(!ended);
        assert!(writes.is_empty());
    }

    #[test]
    fn repeat_instruction_only_loops_while_counter_is_nonzero() {
        let stream = [194u8, 176u8, 0u8, 255u8, 0u8];
        let mut music = MusicState::default();
        music.blocks[0] = MusicBlock {
            instr_delay: 0,
            ..MusicBlock::default()
        };
        let (_, ended) = stream_step(0, &stream, 1, &mut music);
        assert!(!ended);
        assert_eq!(music.blocks[0].repeat_counter, 1);
        assert_eq!(music.blocks[0].instr_id, 3);

        music.blocks[0].instr_delay = 0;
        let (_, ended) = stream_step(0, &stream, 1, &mut music);
        assert!(!ended);
        assert_eq!(music.blocks[0].repeat_counter, 0);
        assert_eq!(music.blocks[0].instr_id, 3);

        music.blocks[0].instr_delay = 0;
        let (_, ended) = stream_step(0, &stream, 1, &mut music);
        assert!(ended);
    }

    #[test]
    fn repeat_marker_with_zero_counter_does_not_rewind() {
        let stream = [255u8, 0u8];
        let mut music = MusicState::default();
        music.blocks[0] = MusicBlock {
            instr_delay: 0,
            repeat_counter: 0,
            ..MusicBlock::default()
        };
        let (writes, ended) = stream_step(0, &stream, 1, &mut music);
        assert!(ended);
        assert!(writes.is_empty());
        assert_eq!(music.blocks[0].instr_id, 2);
    }

    #[test]
    fn rest_note_silences_lead_without_changing_period() {
        let stream = [176u8, 2u8];
        let mut music = MusicState::default();
        music.blocks[0] = MusicBlock {
            instr_delay: 0,
            ..MusicBlock::default()
        };
        let (writes, ended) = stream_step(0, &stream, 1, &mut music);
        assert!(!ended);
        assert_eq!(writes[0], ToneWrite::Lead1Control(16));
        assert!(writes.contains(&ToneWrite::Lead1TimerLow(0)));
        assert_eq!(music.period_lo[0], 0);
        assert_eq!(music.blocks[0].instr_delay, assets::note_length_at(0));
    }

    #[test]
    fn envelope_period_restore_writes_six_values_before_volume_step() {
        let mut music = MusicState {
            duty: [182, 182, 0, 0],
            env_index: [2, 0, 0, 0],
            sweep: [127, 127, 0, 0],
            period_lo: [10, 20, 0, 0],
            period_hi: [18, 28, 0, 0],
            load_periods_flag: 1,
            ..MusicState::default()
        };
        let mut writes = Vec::new();
        update_envelope(0, &mut writes, &mut music);
        assert_eq!(
            writes,
            vec![
                ToneWrite::Lead1Sweep(127),
                ToneWrite::Lead1TimerLow(10),
                ToneWrite::Lead1TimerHigh(18),
                ToneWrite::Lead2Sweep(127),
                ToneWrite::Lead2TimerLow(20),
                ToneWrite::Lead2TimerHigh(28),
                ToneWrite::Lead1Control(178),
            ]
        );
        assert_eq!(music.load_periods_flag, 0);
        assert_eq!(music.volume_index[0], 1);
    }

    #[test]
    fn envelope_terminators_hold_or_silence_volume() {
        let env = assets::volume_envelope(1);
        assert_eq!(env, &[2, 4, 5, 6, 7, 8, 7, 6, 5, 255]);
        let mut music = MusicState {
            duty: [182, 0, 0, 0],
            env_index: [2, 0, 0, 0],
            volume_index: [9, 0],
            load_periods_flag: 1,
            ..MusicState::default()
        };
        let mut writes = Vec::new();
        update_envelope(0, &mut writes, &mut music);
        assert_eq!(writes.last(), Some(&ToneWrite::Lead1Control(182)));
        assert_eq!(music.volume_index[0], 9);

        let (env_idx, byte_idx) = (0..5usize)
            .find_map(|e| {
                assets::volume_envelope(e)
                    .iter()
                    .position(|&b| b == 240)
                    .map(|pos| (e, pos))
            })
            .expect("an envelope with a silent terminator");
        let mut music = MusicState {
            duty: [182, 0, 0, 0],
            env_index: [(env_idx + 1) as u8, 0, 0, 0],
            volume_index: [byte_idx as u8, 0],
            ..MusicState::default()
        };
        let mut writes = Vec::new();
        update_envelope(0, &mut writes, &mut music);
        assert_eq!(writes, vec![ToneWrite::Lead1Control(16)]);
        assert_eq!(music.volume_index[0], byte_idx as u8);
    }

    #[test]
    fn envelope_keeps_advancing_but_skips_control_while_sfx_owns_channel() {
        let mut music = MusicState {
            duty: [182, 0, 0, 0],
            env_index: [2, 0, 0, 0],
            load_periods_flag: 1,
            used_by_sfx: [1, 0, 0, 0],
            ..MusicState::default()
        };
        let mut writes = Vec::new();
        update_envelope(0, &mut writes, &mut music);
        assert_eq!(writes.len(), 6);
        assert_eq!(music.volume_index[0], 1);
        assert_eq!(music.load_periods_flag, 0);
    }

    #[test]
    fn reset_volume_index_runs_at_one_for_first_delay() {
        let mut music = MusicState::default();
        music.blocks[0].instr_delay = 1;
        music.blocks[1].instr_delay = 2;
        let (_, ended) = update_all(&mut music, [None, None, None, None], assets::sfx_data(), 0);
        assert!(!ended);
        assert_eq!(music.volume_index, [1, 0]);
    }
}
