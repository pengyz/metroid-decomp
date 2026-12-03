fn main() {
    std::process::exit(game_tools::cmd::event_join::run(std::env::args().skip(1).collect()));
}
