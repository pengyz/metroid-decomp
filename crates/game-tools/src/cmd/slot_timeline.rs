// 卡面命令 `cargo run -p game-tools -- slot-timeline --dump …` 由 main.rs 分派到这里；
// 实现与 `--bin slot-timeline` 共用同一份 CLI（include 复用，无第二份实现）。
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/bin/slot_timeline.rs"));

pub fn run(args: Vec<String>) -> i32 {
    cli(args)
}
