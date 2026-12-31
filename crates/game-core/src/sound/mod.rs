//! Sound engine state machine and sound request scheduling.

pub mod engine;
pub mod music;
pub mod sfx;
pub mod state;
mod types;

pub use engine::{highest_bit, EngineOutput};
pub use state::{MusicBlock, MusicState, SfxState, SoundEngine};
pub use types::{AudioEvent, MusicId, SfxChannel, SfxId, SoundFrame, SoundRequest, ToneWrite};
