fn main() {
    std::process::exit(game_tools::cmd::slot_timeline::run(std::env::args().skip(1).collect()));
}
