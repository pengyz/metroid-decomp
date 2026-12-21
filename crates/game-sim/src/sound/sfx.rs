//! Request-slot mapping and per-effect parameter helpers.

use crate::sound::state::SfxState;
use game_data::assets;
use game_domain::sound::{SfxChannel, SfxId};

pub fn request_slot(id: SfxId) -> (SfxChannel, u8) {
    use SfxId::*;
    match id {
        GamePaused => (SfxChannel::Lead1, 3),
        ScrewAttack => (SfxChannel::Percussion, 6),
        MissileLaunch => (SfxChannel::Percussion, 5),
        BombExplode => (SfxChannel::Percussion, 4),
        SamusWalk => (SfxChannel::Percussion, 3),
        SpitFlame => (SfxChannel::Percussion, 2),
        SamusHit => (SfxChannel::Multi, 2),
        BossHitLead2 | BossHitLead1 => (SfxChannel::Multi, 1),
        IncorrectPasswordLead1 | IncorrectPasswordLead2 => (SfxChannel::Multi, 0),
        TimeBombTick | OutOfPipe => (SfxChannel::Lead1, 3),
        EnergyPickup => (SfxChannel::Lead1, 6),
        MissilePickup => (SfxChannel::Lead1, 7),
        Metal => (SfxChannel::Lead1, 5),
        LongRangeShot | ShortRangeShot | IceBeam => (SfxChannel::Lead1, 4),
        SamusJump => (SfxChannel::Lead1, 1),
        EnemyHit => (SfxChannel::Lead1, 2),
        WaveBeam => (SfxChannel::Lead1, 0),
        BombLaunch1 | BombLaunch2 => (SfxChannel::Wave, 0),
        SamusBall => (SfxChannel::Wave, 1),
        MetroidHit => (SfxChannel::Wave, 5),
        SamusDie => (SfxChannel::Wave, 7),
        Beep => (SfxChannel::Wave, 3),
        BigEnemyHit => (SfxChannel::Wave, 2),
        StatueRaise => (SfxChannel::Wave, 4),
        Door => (SfxChannel::Wave, 6),
    }
}

pub fn default_id_for_slot(channel: SfxChannel, bit: u8) -> Option<SfxId> {
    use SfxId::*;
    let id = match (channel, bit) {
        (SfxChannel::Percussion, 6) => ScrewAttack,
        (SfxChannel::Percussion, 5) => MissileLaunch,
        (SfxChannel::Percussion, 4) => BombExplode,
        (SfxChannel::Percussion, 3) => SamusWalk,
        (SfxChannel::Percussion, 2) => SpitFlame,
        (SfxChannel::Lead1, 7) => MissilePickup,
        (SfxChannel::Lead1, 6) => EnergyPickup,
        (SfxChannel::Lead1, 5) => Metal,
        (SfxChannel::Lead1, 4) => ShortRangeShot,
        (SfxChannel::Lead1, 3) => OutOfPipe,
        (SfxChannel::Lead1, 2) => EnemyHit,
        (SfxChannel::Lead1, 1) => SamusJump,
        (SfxChannel::Lead1, 0) => WaveBeam,
        (SfxChannel::Wave, 7) => SamusDie,
        (SfxChannel::Wave, 6) => Door,
        (SfxChannel::Wave, 5) => MetroidHit,
        (SfxChannel::Wave, 4) => StatueRaise,
        (SfxChannel::Wave, 3) => Beep,
        (SfxChannel::Wave, 2) => BigEnemyHit,
        (SfxChannel::Wave, 1) => SamusBall,
        (SfxChannel::Wave, 0) => BombLaunch1,
        (SfxChannel::Multi, 2) => SamusHit,
        (SfxChannel::Multi, 1) => BossHitLead1,
        (SfxChannel::Multi, 0) => IncorrectPasswordLead1,
        _ => return None,
    };
    Some(id)
}

pub fn length_for_id(id: SfxId) -> u8 {
    use SfxId::*;
    match id {
        GamePaused => 3,
        ScrewAttack => 5,
        MissileLaunch => 24,
        BombExplode => 48,
        SamusWalk => 3,
        SpitFlame => 20,
        SamusHit => 2,
        BossHitLead2 | BossHitLead1 => 4,
        IncorrectPasswordLead1 | IncorrectPasswordLead2 => 32,
        TimeBombTick => 7,
        EnergyPickup => 6,
        MissilePickup => 5,
        Metal => 11,
        LongRangeShot | IceBeam => 7,
        ShortRangeShot => 3,
        SamusJump => 12,
        EnemyHit => 8,
        OutOfPipe => 22,
        WaveBeam => 8,
        BombLaunch1 | BombLaunch2 => 4,
        SamusBall => 8,
        MetroidHit => 3,
        SamusDie => 14,
        Beep => 3,
        BigEnemyHit => 10,
        StatueRaise => 6,
        Door => 31,
    }
}

pub fn record_for_id(id: SfxId) -> Option<&'static [u8; 4]> {
    assets::sfx_record_by_id(id.index())
}

pub fn random_low(index: u8, random: u8) -> u8 {
    (random >> (index & 3)) & 15
}

pub fn init_state(id: SfxId, channel: SfxChannel, length: u8, current_flags: u8) -> SfxState {
    SfxState {
        id: Some(id),
        length,
        frame: 0,
        var0: 0,
        var1: 0,
        var2: 0,
        used: channel.index(),
        cont: current_flags,
    }
}
