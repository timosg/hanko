//! Running external tools with a timeout and optional stdin.
//!
//! Secrets are only ever passed through stdin, never as arguments, and the
//! command line is never logged.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Most a tool may print per stream. A server decides how much ssh and curl pass on.
const MAX_OUTPUT: usize = 4 << 20;
/// How long to wait for the rest of the output once the tool itself has ended. A helper it
/// started (ssh's ProxyCommand) may keep the pipe open for as long as it likes.
const GRACE: Duration = Duration::from_secs(2);
/// For git on local files. That takes milliseconds, but macOS sometimes stalls a program for
/// about ten seconds before it starts.
pub const GIT_TIMEOUT: Duration = Duration::from_secs(30);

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
    /// stdout + stderr, ANSI-stripped and trimmed. Says so if the tool was stopped without a word.
    pub fn combined(&self) -> String {
        let mut s = strip_ansi(&self.stdout);
        let err = strip_ansi(&self.stderr);
        if !s.trim().is_empty() && !err.trim().is_empty() {
            s.push('\n');
        }
        s.push_str(&err);
        if self.timed_out && s.trim().is_empty() {
            return "timed out".into();
        }
        s.trim().to_string()
    }
}

pub fn run(bin: &Path, args: &[&str], stdin: Option<&[u8]>, timeout: Duration) -> Result<Output, String> {
    run_env(bin, args, stdin, timeout, &[])
}

/// Extra environment for one call: `Some` sets a variable, `None` removes it.
pub type Env = Vec<(&'static str, Option<std::ffi::OsString>)>;

/// Runs in `/`, so paths in `args` must be absolute: glab also reads `.git/glab-cli/config.yml` of
/// the repo it is started in, and an unpacked archive could name a server for the token there.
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
        .current_dir("/")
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
    let mut child = cmd.spawn().map_err(|e| format!("Could not start {name}: {e}"))?;

    if let Some(data) = stdin {
        let mut pipe = child.stdin.take().expect("stdin is piped");
        // Write and close stdin so the tool sees EOF.
        if let Err(e) = pipe.write_all(data) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name}: could not write to stdin: {e}"));
        }
    }

    let out_reader = Reader::start(child.stdout.take().expect("stdout is piped"));
    let err_reader = Reader::start(child.stderr.take().expect("stderr is piped"));
    let too_much = || out_reader.too_much() || err_reader.too_much();

    let start = Instant::now();
    let mut timed_out = false;
    // Most calls are git and done within milliseconds.
    let mut pause = Duration::from_millis(1);
    let status = loop {
        match child.try_wait().map_err(|e| format!("{name}: {e}"))? {
            Some(status) => break Some(status),
            None if too_much() => {
                let _ = child.kill();
                break child.wait().ok();
            }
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

    let deadline = Instant::now() + GRACE;
    let (stdout, stderr) = (out_reader.finish(deadline), err_reader.finish(deadline));
    match (stdout, stderr) {
        (Some(stdout), Some(stderr)) => Ok(Output { code: status.and_then(|s| s.code()), stdout, stderr, timed_out }),
        _ => Err(format!("{name}: stopped after more than {} MB of output", MAX_OUTPUT >> 20)),
    }
}

/// Collects one output stream in the background, up to [`MAX_OUTPUT`].
struct Reader {
    data: Arc<Mutex<Vec<u8>>>,
    too_much: Arc<AtomicBool>,
    done: mpsc::Receiver<()>,
}

impl Reader {
    fn start(mut pipe: impl Read + Send + 'static) -> Self {
        let (data, too_much) = (Arc::new(Mutex::new(vec![])), Arc::new(AtomicBool::new(false)));
        let (tx, done) = mpsc::channel();
        let (d, t) = (data.clone(), too_much.clone());
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            loop {
                let n = match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let mut d: std::sync::MutexGuard<Vec<u8>> = d.lock().unwrap_or_else(|e| e.into_inner());
                if d.len() + n > MAX_OUTPUT {
                    // Leaving closes the pipe, so the tool cannot go on writing.
                    t.store(true, Ordering::Relaxed);
                    break;
                }
                d.extend_from_slice(&chunk[..n]);
            }
            // May have held a token.
            crate::forge::wipe_bytes(&mut chunk);
            let _ = tx.send(());
        });
        Reader { data, too_much, done }
    }

    fn too_much(&self) -> bool {
        self.too_much.load(Ordering::Relaxed)
    }

    /// What has arrived by the end of the stream or by `deadline`; `None` if it was too much.
    fn finish(self, deadline: Instant) -> Option<String> {
        let _ = self.done.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        if self.too_much() {
            return None;
        }
        let bytes = std::mem::take(&mut *self.data.lock().unwrap_or_else(|e| e.into_inner()));
        // One bad byte (a server's banner in Latin-1) must not cost the rest.
        Some(String::from_utf8(bytes).unwrap_or_else(|e| {
            let mut bytes = e.into_bytes();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            crate::forge::wipe_bytes(&mut bytes);
            text
        }))
    }
}

/// [`strip_ansi`] on one line: no line break that could pass for a line of hanko's own.
pub fn one_line(s: &str) -> String {
    strip_ansi(s).replace(['\n', '\t'], " ")
}

/// Foreign text quoted in a sentence of hanko's own: one line without padding, at most `max`
/// characters, so it can neither flood the output nor wrap into something like a line of its own.
pub fn short(s: &str, max: usize) -> String {
    let line = one_line(s).split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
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

    fn sh(script: &str, timeout: Duration) -> Result<Output, String> {
        run(Path::new("/bin/sh"), &["-c", script], None, timeout)
    }

    #[test]
    fn runs_outside_the_current_repo() {
        assert_eq!(sh("pwd; echo e >&2; exit 3", GRACE).map(|o| (o.stdout, o.stderr, o.code)), Ok(("/\n".into(), "e\n".into(), Some(3))));
    }

    #[test]
    fn keeps_output_that_is_not_utf8() {
        let out = sh(r"printf 'f\374r alle\n'; printf 'gr\374n\nHost key verification failed.\n' >&2", GRACE).unwrap();
        assert_eq!((out.stdout.as_str(), out.stderr.as_str()), ("f\u{fffd}r alle\n", "gr\u{fffd}n\nHost key verification failed.\n"));
    }

    #[test]
    fn stops_a_tool_that_prints_without_end() {
        let start = Instant::now();
        for script in ["yes", "yes >&2"] {
            assert!(sh(script, Duration::from_secs(60)).err().unwrap().contains("more than 4 MB"));
        }
        assert!(start.elapsed() < Duration::from_secs(30));
        let size = MAX_OUTPUT;
        assert_eq!(sh(&format!("head -c {size} /dev/zero | tr '\\0' x"), Duration::from_secs(60)).unwrap().stdout.len(), size);
    }

    /// A helper that outlives the tool holds the pipes open: neither a timeout nor a normal end waits for it.
    #[test]
    fn does_not_wait_for_a_helper_with_the_pipe_open() {
        std::thread::scope(|s| {
            for (script, timed_out) in [("echo a; sleep 30 & sleep 30", true), ("echo a; sleep 30 & exit 0", false)] {
                s.spawn(move || {
                    let start = Instant::now();
                    let out = sh(script, Duration::from_secs(1)).unwrap();
                    assert_eq!((out.stdout.as_str(), out.timed_out), ("a\n", timed_out));
                    assert_eq!(out.combined(), "a");
                    assert!(start.elapsed() < Duration::from_secs(15), "{script}");
                });
            }
        });
    }

    #[test]
    fn a_silent_timeout_has_a_reason() {
        assert_eq!(sh("sleep 30", Duration::from_millis(50)).unwrap().combined(), "timed out");
    }

    #[test]
    fn quotes_foreign_text_briefly() {
        assert_eq!(short(" a\n\n  ● b\t\u{1b}[31mc ", 200), "a ● b c");
        assert_eq!((short("äöü", 3), short("äöüß", 3)), ("äöü".into(), "äöü…".into()));
    }

    #[test]
    fn strips_every_terminal_escape() {
        assert_eq!(strip_ansi("\u{1b}[31mrot\u{1b}[0m\r\n\tok ✓"), "rot\n\tok ✓");
        // OSC 52 (clipboard), C1 introducer, bell, backspace: nothing the terminal would act on.
        let s = strip_ansi("a\u{1b}]52;c;eA==\u{7}b\u{9b}2Jc\u{8}");
        assert!(!s.chars().any(char::is_control), "{s:?}");
    }
}
