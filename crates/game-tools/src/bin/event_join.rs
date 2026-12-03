// event-join：双端事件 join（FCEUX 事件 CSV × Rust trace JSONL）。
use std::process::exit;

fn main() {
    exit(game_tools::eventjoin::cli(std::env::args().skip(1).collect()));
}
