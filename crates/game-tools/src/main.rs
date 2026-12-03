//! game-tools 入口：`game-tools --help` 列子命令；其余参数转交同名兄弟二进制。
use std::process::{Command, ExitCode};

const USAGE: &str = "game-tools：观察面工具集（Rust 基座）\n\n用法:\n  game-tools <slot-timeline|event-join|frozen-replay> [参数...]\n  game-tools --help\n\n子命令:\n  slot-timeline   敌槽 data05 bit6 首个翻转帧（FCEUX/Rust 双端）\n  event-join      按 (帧,地址) 双端逐帧事件对照\n  frozen-replay   帧对齐回放骨架（校验调度表，执行器后续接入）\n\n各子命令帮助: game-tools <子命令> --help\n";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    };
    if cmd == "--help" || cmd == "-h" {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if !matches!(cmd.as_str(), "slot-timeline" | "event-join" | "frozen-replay") {
        eprintln!("game-tools: 未知子命令 {cmd}\n\n{USAGE}");
        return ExitCode::from(2);
    }
    let exe = std::env::current_exe().expect("current_exe");
    let sibling = exe.with_file_name(&cmd);
    match Command::new(&sibling).args(args).status() {
        Ok(s) => ExitCode::from(s.code().unwrap_or(1) as u8),
        Err(e) => {
            eprintln!("game-tools: 无法启动 {}: {e}（先 `cargo build -p game-tools`）", sibling.display());
            ExitCode::from(127)
        }
    }
}
