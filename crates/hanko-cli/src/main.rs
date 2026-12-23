//! `hanko` without the window (`cargo install --path crates/hanko-cli`).
fn main() {
    std::process::exit(hanko_cli::run(std::env::args_os(), None));
}
