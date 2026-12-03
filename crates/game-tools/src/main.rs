//! game-tools 入口：`game-tools <子命令> ...` 与三个独立 bin 共用库内实现。
use std::process::ExitCode;

const USAGE: &str = "game-tools：观察面工具集（Rust 基座）\n\n用法:\n  game-tools <slot-timeline|event-join|frozen-replay> [参数...]\n  game-tools --help\n\n子命令:\n  slot-timeline   敌槽 data05 bit6 首个翻转帧（FCEUX/Rust 双端）\n  event-join      按 (帧,地址) 双端逐帧事件对照\n  frozen-replay   调度表校验（.sched DSL，执行器后续接入）\n\n各子命令帮助: game-tools <子命令> --help\n";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().cloned() else {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    };
    if cmd == "--help" || cmd == "-h" {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    args.remove(0);
    let code = match cmd.as_str() {
        "slot-timeline" => game_tools::cmd::slot_timeline::run(args),
        "event-join" => game_tools::cmd::event_join::run(args),
        "frozen-replay" => game_tools::cmd::frozen_replay::run(args),
        other => {
            eprintln!("game-tools: 未知子命令 {other}\n\n{USAGE}");
            2
        }
    };
    ExitCode::from(code as u8)
}
