//! 表现层契约测试台：唯一 manifest/observer 实现与 modern headless 采集运行器。
//!
//! 组合根（可注入 NES 呈现/APU 后端）；不依赖旧核心。

#![forbid(unsafe_code)]

pub mod manifest;
pub mod observer;
pub mod runner;

pub use manifest::{
    file_sha256, header_line, is_hex64, load_scenario, local_frame, parse_json, JsonValue,
    Provision, ScenarioSpec, DEFAULT_SCENARIOS_PATH, EVENT_ORDER, OBSERVED_FIELDS, PROFILE,
    SCHEMA_VERSION,
};
pub use observer::{apply_provisions, ModernObserver};
pub use runner::{run_scripted_modern, run_scripted_modern_with_audio};
