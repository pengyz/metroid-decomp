//! 现代产品驱动：把 `GameDriver` 平台接口适配到 `SimSession`。

use game_platform::GameDriver;

use crate::session::{input_from_pads, SimSession};

/// 现代驱动（无窗口；窗口/视频由平台壳负责）。
pub struct ModernDriver {
    session: SimSession,
}

impl ModernDriver {
    pub fn new(session: SimSession) -> Self {
        Self { session }
    }

    pub fn session(&self) -> &SimSession {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut SimSession {
        &mut self.session
    }
}

impl GameDriver for ModernDriver {
    fn step(&mut self, joy1: u8, joy2: u8) {
        let input = input_from_pads(joy1, joy2);
        let _ = self.session.step(&input);
        let _ = self.session.render();
    }

    fn video_frame(&self) -> &[u8] {
        self.session.video_frame()
    }


    fn drain_audio(&mut self, out: &mut Vec<i16>) {
        self.session.take_audio(out);
    }
}
