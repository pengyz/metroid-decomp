//! 泛型壳运行环（写给 trait 的可移植编排——零平台依赖）。
//!
//! 环序契约（TDD 钉死）：事件泵→输入→驱动 step→PCM 音频→音频面→视频呈现→帧钟。

use crate::{AudioSink, FrameClock, InputSource, PlatformShell, VideoSink};

/// 游戏驱动界面（壳对引擎的消费面——引擎适配器实现此 trait）。
///
/// 契约：`step` 一帧（输入位形进→引擎 tick+渲染）；`video_frame` 出 256×240 RGB888；
/// `drain_audio` 出本帧合成好的 PCM（44.1 kHz 单声道 i16）。
pub trait GameDriver {
    fn step(&mut self, joy1: u8, joy2: u8);
    fn video_frame(&self) -> &[u8];
    /// 取本帧合成好的 PCM。
    fn drain_audio(&mut self, out: &mut Vec<i16>);
}

/// 一帧的壳侧编排（可测核心）。
pub fn run_frame<D: GameDriver, S: PlatformShell>(driver: &mut D, shell: &mut S, audio_scratch: &mut Vec<i16>) -> bool {
    if !shell.video().pump_events() {
        return false; // 用户请求退出
    }
    let (joy1, joy2) = shell.input().poll();
    driver.step(joy1.bits, joy2.bits);
    audio_scratch.clear();
    driver.drain_audio(audio_scratch);
    shell.audio().push_frame(audio_scratch);
    let frame = driver.video_frame();
    shell.video().present(frame);
    shell.clock().wait_next();
    true
}

/// 壳主环（退出=事件泵 false 或帧数上限）。
pub fn run_game<D: GameDriver, S: PlatformShell>(driver: &mut D, shell: &mut S, max_frames: Option<u64>) -> u64 {
    let mut audio_scratch = Vec::with_capacity(1024);
    let mut frames = 0u64;
    while max_frames.map_or(true, |m| frames < m) {
        if !run_frame(driver, shell, &mut audio_scratch) {
            break;
        }
        frames += 1;
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PadState, FRAME_RGB_LEN};

    #[derive(Default)]
    struct MockVideo {
        presented: Vec<usize>,
        alive: bool,
    }
    impl VideoSink for MockVideo {
        fn present(&mut self, frame: &[u8]) {
            self.presented.push(frame.len());
        }
        fn pump_events(&mut self) -> bool {
            let a = self.alive;
            self.alive = !self.alive;
            a
        }
    }
    #[derive(Default)]
    struct MockAudio {
        frames: Vec<Vec<i16>>,
    }
    impl AudioSink for MockAudio {
        fn push_frame(&mut self, samples: &[i16]) {
            self.frames.push(samples.to_vec());
        }
    }
    #[derive(Default)]
    struct MockInput;
    impl InputSource for MockInput {
        fn poll(&mut self) -> (PadState, PadState) {
            (PadState::default().with(PadState::START, true), PadState::default())
        }
    }
    #[derive(Default)]
    struct MockClock {
        ticks: u32,
    }
    impl FrameClock for MockClock {
        fn wait_next(&mut self) {
            self.ticks += 1;
        }
    }
    struct MockShell {
        v: MockVideo,
        a: MockAudio,
        i: MockInput,
        c: MockClock,
    }
    impl PlatformShell for MockShell {
        type Video = MockVideo;
        type Audio = MockAudio;
        type Input = MockInput;
        type Clock = MockClock;
        fn video(&mut self) -> &mut Self::Video {
            &mut self.v
        }
        fn audio(&mut self) -> &mut Self::Audio {
            &mut self.a
        }
        fn input(&mut self) -> &mut Self::Input {
            &mut self.i
        }
        fn clock(&mut self) -> &mut Self::Clock {
            &mut self.c
        }
    }
    struct MockDriver {
        steps: Vec<u8>,
        frame: Vec<u8>,
    }
    impl GameDriver for MockDriver {
        fn step(&mut self, joy1: u8, _joy2: u8) {
            self.steps.push(joy1);
        }
        fn video_frame(&self) -> &[u8] {
            &self.frame
        }
        fn drain_audio(&mut self, out: &mut Vec<i16>) {
            out.push(self.steps.len() as i16);
        }
    }

    /// 环序契约：事件泵→输入→驱动→APU→音频→视频→帧钟。
    #[test]
    fn run_frame_orders_host_calls() {
        let mut d = MockDriver {
            steps: vec![],
            frame: vec![0u8; FRAME_RGB_LEN],
        };
        let mut s = MockShell {
            v: MockVideo {
                presented: vec![],
                alive: true,
            },
            a: MockAudio::default(),
            i: MockInput,
            c: MockClock::default(),
        };
        let mut scratch = Vec::new();
        assert!(run_frame(&mut d, &mut s, &mut scratch));
        assert_eq!(d.steps, vec![PadState::START], "输入进驱动");
        assert_eq!(s.a.frames, vec![vec![1]], "PCM 帧进音频面");
        assert_eq!(s.a.frames.len(), 1, "音频每帧一次");
        assert_eq!(s.v.presented, vec![FRAME_RGB_LEN], "视频呈现一次");
        assert_eq!(s.c.ticks, 1, "帧钟一次");
    }

    /// 退出路径：事件泵 false⇒环止；帧数上限亦止。
    #[test]
    fn run_game_stops_on_exit_and_cap() {
        let mut d = MockDriver {
            steps: vec![],
            frame: vec![0u8; FRAME_RGB_LEN],
        };
        let mut s = MockShell {
            v: MockVideo {
                presented: vec![],
                alive: true,
            },
            a: MockAudio::default(),
            i: MockInput,
            c: MockClock::default(),
        };
        assert_eq!(run_game(&mut d, &mut s, None), 1);
        let mut d2 = MockDriver {
            steps: vec![],
            frame: vec![0u8; FRAME_RGB_LEN],
        };
        let mut s2 = MockShell {
            v: MockVideo {
                presented: vec![],
                alive: false,
            },
            a: MockAudio::default(),
            i: MockInput,
            c: MockClock::default(),
        };
        assert_eq!(run_game(&mut d2, &mut s2, Some(5)), 0, "事件泵即退");
    }
    #[test]
    fn run_frame_clears_reused_audio_scratch() {
        let mut d = MockDriver {
            steps: vec![],
            frame: vec![0u8; FRAME_RGB_LEN],
        };
        let mut s = MockShell {
            v: MockVideo {
                presented: vec![],
                alive: true,
            },
            a: MockAudio::default(),
            i: MockInput,
            c: MockClock::default(),
        };
        let mut scratch = vec![999i16, -999];
        assert!(run_frame(&mut d, &mut s, &mut scratch));
        assert_eq!(scratch, vec![1], "旧音频样本必须在每帧开始时清空");
    }

    #[test]
    fn run_frame_stops_before_step_when_pump_returns_false() {
        let mut d = MockDriver {
            steps: vec![],
            frame: vec![0u8; FRAME_RGB_LEN],
        };
        let mut s = MockShell {
            v: MockVideo {
                presented: vec![],
                alive: false,
            },
            a: MockAudio::default(),
            i: MockInput,
            c: MockClock::default(),
        };
        let mut scratch = Vec::new();
        assert!(!run_frame(&mut d, &mut s, &mut scratch));
        assert!(d.steps.is_empty());
        assert!(s.a.frames.is_empty());
        assert!(s.v.presented.is_empty());
        assert_eq!(s.c.ticks, 0);
    }

    #[test]
    fn run_game_returns_zero_for_zero_frame_cap() {
        let mut d = MockDriver {
            steps: vec![],
            frame: vec![0u8; FRAME_RGB_LEN],
        };
        let mut s = MockShell {
            v: MockVideo {
                presented: vec![],
                alive: true,
            },
            a: MockAudio::default(),
            i: MockInput,
            c: MockClock::default(),
        };
        assert_eq!(run_game(&mut d, &mut s, Some(0)), 0);
        assert!(d.steps.is_empty());
        assert!(s.a.frames.is_empty());
    }
}
