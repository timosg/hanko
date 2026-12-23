//! Running external tools with a timeout and optional stdin.
//!
//! Secrets are only ever passed through stdin, never as arguments, and the
//! command line is never logged.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl Output {
    pub fn success(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
    /// stdout + stderr, ANSI-stripped and trimmed.
    pub fn combined(&self) -> String {
        let mut s = strip_ansi(&self.stdout);
        let err = strip_ansi(&self.stderr);
        if !s.trim().is_empty() && !err.trim().is_empty() {
            s.push('\n');
        }
        s.push_str(&err);
        s.trim().to_string()
    }
}

pub fn run(bin: &Path, args: &[&str], stdin: Option<&[u8]>, timeout: Duration) -> Result<Output, String> {
    run_env(bin, args, stdin, timeout, &[])
}

/// Extra environment for one call: `Some` sets a variable, `None` removes it.
pub type Env = Vec<(&'static str, Option<std::ffi::OsString>)>;

pub fn run_env(
    bin: &Path,
    args: &[&str],
    stdin: Option<&[u8]>,
    timeout: Duration,
    env: &[(&'static str, Option<std::ffi::OsString>)],
) -> Result<Output, String> {
    let name = bin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // Plain, non-interactive output.
        .env("NO_COLOR", "1")
        .env("GLAB_NO_PROMPT", "1")
        .env("GLAB_CHECK_UPDATE", "false")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("GH_SPINNER_DISABLED", "1")
        .env("TERM", "dumb")
        // GUI apps get a minimal PATH; give child tools (git -> ssh) a sane one.
        .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin");
    // Token env vars would override the stored credentials and make the
    // status misleading; the app only works with keychain-stored logins.
    for var in ["GITLAB_TOKEN", "GITLAB_ACCESS_TOKEN", "OAUTH_TOKEN", "GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"] {
        cmd.env_remove(var);
    }
    for (k, v) in env {
        match v {
            Some(v) => cmd.env(k, v),
            None => cmd.env_remove(k),
        };
    }
    let mut child = cmd.spawn().map_err(|e| format!("{name} starten: {e}"))?;

    if let Some(data) = stdin {
        let mut pipe = child.stdin.take().expect("stdin is piped");
        // Write and close stdin so the tool sees EOF.
        if let Err(e) = pipe.write_all(data) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name}: stdin schreiben: {e}"));
        }
    }

    let mut out_pipe = child.stdout.take().expect("stdout is piped");
    let mut err_pipe = child.stderr.take().expect("stderr is piped");
    let out_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out_pipe.read_to_string(&mut s);
        s
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });

    let start = Instant::now();
    let mut timed_out = false;
    // Most calls are git and done within milliseconds.
    let mut pause = Duration::from_millis(1);
    let status = loop {
        match child.try_wait().map_err(|e| format!("{name}: {e}"))? {
            Some(status) => break Some(status),
            None if start.elapsed() >= timeout => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().ok();
            }
            None => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(25));
            }
        }
    };

    Ok(Output {
        code: status.and_then(|s| s.code()),
        stdout: out_reader.join().unwrap_or_default(),
        stderr: err_reader.join().unwrap_or_default(),
        timed_out,
    })
}

/// Text from a server or another tool, safe to print in a terminal: no colour codes and no
/// other control characters (a raw ESC could set the clipboard or the window title).
/// Newlines and tabs stay.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if !c.is_control() || matches!(c, '\n' | '\t') {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_every_terminal_escape() {
        assert_eq!(strip_ansi("\u{1b}[31mrot\u{1b}[0m\r\n\tok ✓"), "rot\n\tok ✓");
        // OSC 52 (clipboard), C1 introducer, bell, backspace: nothing the terminal would act on.
        let s = strip_ansi("a\u{1b}]52;c;eA==\u{7}b\u{9b}2Jc\u{8}");
        assert!(!s.chars().any(char::is_control), "{s:?}");
    }
}
