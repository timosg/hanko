// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::Path;

/// One binary, two faces: the `hanko` CLI or the window.
/// - With arguments it is always the CLI (`hanko.app/Contents/MacOS/hanko status`).
/// - Without arguments it is the CLI when started through the `hanko` link in the
///   wrapper folder (plain `hanko` in the terminal shows the overview), else the window
///   (Finder, `open`, `tauri dev` start the binary itself under its full path).
fn main() {
    let mut args = std::env::args_os();
    let argv0 = args.next().unwrap_or_default();
    // Old macOS passes `-psn_…` when Finder launches the app: not a CLI call.
    let has_args = args.any(|a| !a.to_string_lossy().starts_with("-psn_"));
    if has_args || via_link(Path::new(&argv0)) {
        std::process::exit(hanko_cli::run(std::env::args_os()));
    }
    hanko_lib::run()
}

/// Started by a shell through `PATH` (a bare name) or through a symlink.
fn via_link(argv0: &Path) -> bool {
    argv0.components().count() == 1 || argv0.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink())
}
