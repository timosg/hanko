//! `hanko` without the desktop app (`cargo install --path crates/hanko-cli`).
fn main() {
    std::process::exit(hanko_cli::run(std::env::args_os()));
}
