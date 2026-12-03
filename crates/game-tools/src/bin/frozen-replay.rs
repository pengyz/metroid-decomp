fn main() {
    std::process::exit(game_tools::cmd::frozen_replay::run(std::env::args().skip(1).collect()));
}
