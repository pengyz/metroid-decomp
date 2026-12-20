//! 声音引擎在模拟内核中的接入点。
//!
//! S6 Task1 先重导出领域声音语义类型；帧调度/状态机在后续 Task 补入。

pub use game_domain::sound::{
    MusicId, SfxChannel, SfxId, SoundFrame, SoundRequest, ToneWrite,
};
