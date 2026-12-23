//! The full `hanko`: the CLI, plus the window behind `hanko app`. One plain binary, no `.app`.
fn main() {
    std::process::exit(hanko_cli::run(std::env::args_os(), Some(hanko_lib::run)));
}
