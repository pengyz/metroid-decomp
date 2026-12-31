//! 声音语义类型（纯数据，无 I/O、无平台依赖）。
//!
//! 这里只表达「请求/结果/写流」的语义；具体帧调度、通道状态与合成规则由
//! 模拟内核与平台层实现。

/// 声音通道的语义类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxChannel {
    Percussion,
    Lead1,
    Lead2,
    Wave,
    Multi,
}

impl SfxChannel {
    pub const ALL: [SfxChannel; 5] = [
        SfxChannel::Percussion,
        SfxChannel::Lead1,
        SfxChannel::Lead2,
        SfxChannel::Wave,
        SfxChannel::Multi,
    ];

    pub const fn index(self) -> u8 {
        match self {
            SfxChannel::Percussion => 0,
            SfxChannel::Lead1 => 1,
            SfxChannel::Lead2 => 2,
            SfxChannel::Wave => 3,
            SfxChannel::Multi => 4,
        }
    }

    pub const fn from_index(index: u8) -> Option<SfxChannel> {
        match index {
            0 => Some(SfxChannel::Percussion),
            1 => Some(SfxChannel::Lead1),
            2 => Some(SfxChannel::Lead2),
            3 => Some(SfxChannel::Wave),
            4 => Some(SfxChannel::Multi),
            _ => None,
        }
    }
}

/// 音效曲目语义标识（按声音表顺序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxId {
    GamePaused,
    ScrewAttack,
    MissileLaunch,
    BombExplode,
    SamusWalk,
    SpitFlame,
    SamusHit,
    BossHitLead2,
    BossHitLead1,
    IncorrectPasswordLead1,
    IncorrectPasswordLead2,
    TimeBombTick,
    EnergyPickup,
    MissilePickup,
    Metal,
    LongRangeShot,
    ShortRangeShot,
    SamusJump,
    EnemyHit,
    OutOfPipe,
    WaveBeam,
    IceBeam,
    BombLaunch1,
    BombLaunch2,
    SamusBall,
    MetroidHit,
    SamusDie,
    Beep,
    BigEnemyHit,
    StatueRaise,
    Door,
}

impl SfxId {
    pub const ALL: [SfxId; 31] = [
        SfxId::GamePaused,
        SfxId::ScrewAttack,
        SfxId::MissileLaunch,
        SfxId::BombExplode,
        SfxId::SamusWalk,
        SfxId::SpitFlame,
        SfxId::SamusHit,
        SfxId::BossHitLead2,
        SfxId::BossHitLead1,
        SfxId::IncorrectPasswordLead1,
        SfxId::IncorrectPasswordLead2,
        SfxId::TimeBombTick,
        SfxId::EnergyPickup,
        SfxId::MissilePickup,
        SfxId::Metal,
        SfxId::LongRangeShot,
        SfxId::ShortRangeShot,
        SfxId::SamusJump,
        SfxId::EnemyHit,
        SfxId::OutOfPipe,
        SfxId::WaveBeam,
        SfxId::IceBeam,
        SfxId::BombLaunch1,
        SfxId::BombLaunch2,
        SfxId::SamusBall,
        SfxId::MetroidHit,
        SfxId::SamusDie,
        SfxId::Beep,
        SfxId::BigEnemyHit,
        SfxId::StatueRaise,
        SfxId::Door,
    ];

    pub const fn index(self) -> u8 {
        self as u8
    }

    pub const fn from_index(index: u8) -> Option<SfxId> {
        if (index as usize) < Self::ALL.len() {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }
}

/// 区域/标题音乐的语义标识（顺序与曲头偏移表一致）。
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MusicId {
    Ridley,
    Tourian,
    ItemRoom,
    Kraid,
    Norfair,
    Escape,
    MotherBrain,
    Brinstar,
    FadeIn,
    PowerUp,
    End,
    Intro,
}

impl MusicId {
    pub const ALL: [MusicId; 12] = [
        MusicId::Ridley,
        MusicId::Tourian,
        MusicId::ItemRoom,
        MusicId::Kraid,
        MusicId::Norfair,
        MusicId::Escape,
        MusicId::MotherBrain,
        MusicId::Brinstar,
        MusicId::FadeIn,
        MusicId::PowerUp,
        MusicId::End,
        MusicId::Intro,
    ];

    pub const fn index(self) -> u8 {
        self as u8
    }

    pub const fn from_index(index: u8) -> Option<MusicId> {
        if (index as usize) < Self::ALL.len() {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }
}

/// 一帧内对发声通道的语义写入。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToneWrite {
    Lead1Control(u8),
    Lead1Sweep(u8),
    Lead1TimerLow(u8),
    Lead1TimerHigh(u8),
    Lead2Control(u8),
    Lead2Sweep(u8),
    Lead2TimerLow(u8),
    Lead2TimerHigh(u8),
    WaveLinear(u8),
    WaveAux(u8),
    WaveTimerLow(u8),
    WaveTimerHigh(u8),
    PercussionControl(u8),
    PercussionAux(u8),
    PercussionPeriod(u8),
    PercussionLength(u8),
    EnableVoices(u8),
    FrameCounter(u8),
    DirectLoad(u8),
}

/// 声音流水线对一帧输出的全部语义写入。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundFrame {
    pub writes: Vec<ToneWrite>,
    pub sfx_used: [u8; 3],
    pub music_started: Option<MusicId>,
    /// 本帧内引擎接受的高层音频请求事件（`AudioEvent` 语义见其文档；
    /// 含 `Silence`/`Pause` 早退分支与 `MusicStarted` 实际启动事件）。
    pub events: Vec<AudioEvent>,
}

/// 高层音频事件：与 NES APU 写流解耦的语义流。
///
/// 语义是「引擎接受的声音请求」而非「本帧实际发声」：`submit` 接受的
/// 请求在本帧 `tick` 随 `SoundFrame.events` 发出，包括 `SoundRequest::Silence`
/// 与 `SoundRequest::Pause` 早退分支中的队列事件；`MusicStarted` 仅在音乐
/// 实际启动时追加。`Silence(true)` 会清空初始化标志并使同帧后续请求不发声，
/// 但被接受的请求仍会出现在事件流中。现代后端消费时应把事件视为请求日志，
/// 不要假定每个事件都已实际播放。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEvent {
    Silence(bool),
    Pause(bool),
    SfxInit { channel: SfxChannel, id: SfxId },
    SfxContinue { channel: SfxChannel, id: SfxId },
    MusicInit(MusicId),
    MusicContinue(MusicId),
    MusicLoop,
    MusicStarted(MusicId),
}

/// 调用方提交给声音引擎的语义请求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundRequest {
    Silence(bool),
    Pause(bool),
    SfxInit { channel: SfxChannel, id: SfxId },
    SfxContinue { channel: SfxChannel, id: SfxId },
    MusicInit(MusicId),
    MusicContinue(MusicId),
    MusicLoop,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sfx_ids_cover_all_table_entries() {
        assert_eq!(SfxId::ALL.len(), 31);
        assert_eq!(SfxId::from_index(0), Some(SfxId::GamePaused));
        assert_eq!(SfxId::from_index(11), Some(SfxId::TimeBombTick));
        assert_eq!(SfxId::from_index(30), Some(SfxId::Door));
        assert_eq!(SfxId::from_index(31), None);
        for (i, id) in SfxId::ALL.iter().enumerate() {
            assert_eq!(id.index() as usize, i);
            assert_eq!(SfxId::from_index(i as u8), Some(*id));
        }
    }

    #[test]
    fn music_ids_cover_all_headers() {
        assert_eq!(MusicId::ALL.len(), 12);
        assert_eq!(MusicId::from_index(0), Some(MusicId::Ridley));
        assert_eq!(MusicId::from_index(1), Some(MusicId::Tourian));
        assert_eq!(MusicId::from_index(7), Some(MusicId::Brinstar));
        assert_eq!(MusicId::from_index(11), Some(MusicId::Intro));
        assert_eq!(MusicId::from_index(12), None);
    }

    #[test]
    fn channels_map_both_directions() {
        assert_eq!(SfxChannel::ALL.len(), 5);
        for (i, ch) in SfxChannel::ALL.iter().enumerate() {
            assert_eq!(ch.index() as usize, i);
            assert_eq!(SfxChannel::from_index(i as u8), Some(*ch));
        }
        assert_eq!(SfxChannel::from_index(5), None);
    }

    #[test]
    fn sound_frame_is_composable_and_deterministic() {
        let a = SoundFrame {
            writes: vec![
                ToneWrite::Lead1Control(191),
                ToneWrite::Lead1Sweep(0),
                ToneWrite::EnableVoices(15),
            ],
            sfx_used: [1, 0, 0],
            music_started: Some(MusicId::Brinstar),
            events: vec![AudioEvent::MusicInit(MusicId::Brinstar)],
        };
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(a.sfx_used, [1, 0, 0]);
        let request = SoundRequest::SfxInit {
            channel: SfxChannel::Lead1,
            id: SfxId::ScrewAttack,
        };
        assert_eq!(
            request,
            SoundRequest::SfxInit {
                channel: SfxChannel::Lead1,
                id: SfxId::ScrewAttack
            }
        );
    }
}
