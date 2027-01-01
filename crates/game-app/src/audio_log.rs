//! 音频语义事件 JSON 序列化（`--audio-log` 事件字段；`game-pc` 与 `game-contract` 共用）。

use game_core::sound::AudioEvent;

/// 将一个高层 `AudioEvent` 序列化为单行 JSON 对象（字段固定为 `kind` 与语义索引）。
pub fn audio_event_json(event: &AudioEvent) -> String {
    match event {
        AudioEvent::Silence(value) => format!("{{\"kind\":\"silence\",\"value\":{value}}}"),
        AudioEvent::Pause(value) => format!("{{\"kind\":\"pause\",\"value\":{value}}}"),
        AudioEvent::SfxInit { channel, id } => format!(
            "{{\"kind\":\"sfx_init\",\"channel\":{},\"id\":{}}}",
            channel.index(),
            id.index()
        ),
        AudioEvent::SfxContinue { channel, id } => format!(
            "{{\"kind\":\"sfx_continue\",\"channel\":{},\"id\":{}}}",
            channel.index(),
            id.index()
        ),
        AudioEvent::MusicInit(id) => format!("{{\"kind\":\"music_init\",\"id\":{}}}", id.index()),
        AudioEvent::MusicContinue(id) => format!("{{\"kind\":\"music_continue\",\"id\":{}}}", id.index()),
        AudioEvent::MusicLoop => "{\"kind\":\"music_loop\"}".to_string(),
        AudioEvent::MusicStarted(id) => format!("{{\"kind\":\"music_started\",\"id\":{}}}", id.index()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::sound::{MusicId, SfxChannel, SfxId};

    #[test]
    fn audio_event_json_covers_all_semantic_events() {
        assert_eq!(
            audio_event_json(&AudioEvent::Silence(true)),
            "{\"kind\":\"silence\",\"value\":true}"
        );
        assert_eq!(
            audio_event_json(&AudioEvent::Pause(false)),
            "{\"kind\":\"pause\",\"value\":false}"
        );
        assert_eq!(
            audio_event_json(&AudioEvent::SfxInit {
                channel: SfxChannel::Lead1,
                id: SfxId::Door,
            }),
            "{\"kind\":\"sfx_init\",\"channel\":1,\"id\":30}"
        );
        assert_eq!(
            audio_event_json(&AudioEvent::SfxContinue {
                channel: SfxChannel::Multi,
                id: SfxId::SamusJump,
            }),
            "{\"kind\":\"sfx_continue\",\"channel\":4,\"id\":17}"
        );
        assert_eq!(
            audio_event_json(&AudioEvent::MusicInit(MusicId::Brinstar)),
            "{\"kind\":\"music_init\",\"id\":7}"
        );
        assert_eq!(
            audio_event_json(&AudioEvent::MusicContinue(MusicId::Intro)),
            "{\"kind\":\"music_continue\",\"id\":11}"
        );
        assert_eq!(audio_event_json(&AudioEvent::MusicLoop), "{\"kind\":\"music_loop\"}");
        assert_eq!(
            audio_event_json(&AudioEvent::MusicStarted(MusicId::Tourian)),
            "{\"kind\":\"music_started\",\"id\":1}"
        );
    }
}
