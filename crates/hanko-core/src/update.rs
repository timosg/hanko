//! Is there a newer hanko, and installing it.
//!
//! The newest version is the one in the Homebrew formula, not the newest release: the formula
//! can follow a little later, and until then `hanko upgrade` would have nothing to install.
//! The request says nothing about the user or this version. The answer only ever becomes three
//! numbers; what gets installed is up to Homebrew, which checks the archive's checksum.

use crate::{fsutil, paths, proc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

/// Remembers the last answer, in the data folder.
pub const STATE: &str = "update.json";
/// Set to anything: hanko never looks by itself. `hanko upgrade` still does.
pub const OPT_OUT: &str = "HANKO_NO_UPDATE_CHECK";

const FORMULA_URL: &str = "https://raw.githubusercontent.com/timosg/homebrew-tap/HEAD/Formula/hanko.rb";
const FORMULA: &str = "timosg/tap/hanko";
const DAY: u64 = 24 * 60 * 60;
/// After a failed attempt (offline): not on every call, but well before the next day.
const RETRY: u64 = 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    /// `1.2.3` and nothing else.
    pub fn parse(s: &str) -> Option<Self> {
        let parts: Vec<u32> = s.split('.').map(|p| p.bytes().all(|b| b.is_ascii_digit()).then(|| p.parse().ok()).flatten()).collect::<Option<_>>()?;
        Some(Self(parts.try_into().ok()?))
    }

    /// The version of this program.
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("the package version is x.y.z")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [a, b, c] = self.0;
        write!(f, "{a}.{b}.{c}")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub current: String,
    pub latest: String,
    pub available: bool,
    /// Installed with Homebrew, so `hanko upgrade` can do it.
    pub homebrew: bool,
    /// The release page of `latest`.
    pub url: String,
}

impl Update {
    fn new(latest: Version) -> Self {
        let current = Version::current();
        Self {
            current: current.to_string(),
            latest: latest.to_string(),
            available: latest > current,
            homebrew: Homebrew::of_this_program().is_some(),
            url: format!("https://github.com/timosg/hanko/releases/tag/v{latest}"),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    /// Seconds since 1970; ask again from then on.
    next: u64,
    latest: Option<String>,
}

/// Asks now.
pub fn check(data_dir: &Path) -> Result<Update, String> {
    let latest = fetch(Duration::from_secs(20))?;
    remember(data_dir, now() + DAY, Some(latest));
    Ok(Update::new(latest))
}

/// For the hint that comes along with something else: asks at most once a day, briefly, and
/// keeps quiet about errors. `None` if there is nothing newer.
pub fn hint(data_dir: &Path) -> Option<Update> {
    // Without a data folder there is nowhere to remember the answer, and hanko is not in use.
    if std::env::var_os(OPT_OUT).is_some_and(|v| !v.is_empty()) || !data_dir.is_dir() {
        return None;
    }
    let state: State = fsutil::read_untrusted(&data_dir.join(STATE)).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut latest = state.latest.as_deref().and_then(Version::parse);
    let now = now();
    // Further away than a day: the clock was wrong back then.
    if state.next <= now || state.next > now + DAY {
        let new = fetch(Duration::from_secs(3)).ok();
        latest = new.or(latest);
        remember(data_dir, now + if new.is_some() { DAY } else { RETRY }, latest);
    }
    Some(Update::new(latest?)).filter(|u| u.available)
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Best effort: without it, hanko just asks again next time.
fn remember(data_dir: &Path, next: u64, latest: Option<Version>) {
    if data_dir.is_dir() {
        let state = State { next, latest: latest.map(|v| v.to_string()) };
        let _ = fsutil::write_atomic(&data_dir.join(STATE), &serde_json::to_vec(&state).unwrap_or_default());
    }
}

fn fetch(timeout: Duration) -> Result<Version, String> {
    let curl = paths::resolve_bin("curl")?;
    let secs = timeout.as_secs().to_string();
    // As in `forge::check_token`: no `~/.curlrc`, HTTPS only, no redirects, a small answer.
    let args = ["-q", "--proto", "=https", "--max-redirs", "0", "-fsS", "--max-time", &secs, "--max-filesize", "1048576", FORMULA_URL];
    let out = proc::run(&curl, &args, None, timeout + Duration::from_secs(1))?;
    if !out.success() {
        return Err(format!("Neueste Version nicht abrufbar\nIst das Internet erreichbar?{}{}", crate::forge::DETAILS, out.combined()));
    }
    formula_version(&out.stdout).ok_or_else(|| "Neueste Version nicht erkannt: Die Homebrew-Formel sieht anders aus als erwartet".into())
}

/// The `version "x.y.z"` line of the formula (see `scripts/formula.sh`).
fn formula_version(formula: &str) -> Option<Version> {
    formula.lines().find_map(|l| l.trim().strip_prefix("version \"")?.strip_suffix('"')).and_then(Version::parse)
}

/// The Homebrew that installed this program.
pub struct Homebrew {
    prefix: PathBuf,
}

impl Homebrew {
    pub fn of_this_program() -> Option<Self> {
        Self::of(&std::env::current_exe().ok()?.canonicalize().ok()?)
    }

    /// From `<prefix>/Cellar/hanko/<version>/bin/hanko`. A Mac can have two Homebrews.
    fn of(exe: &Path) -> Option<Self> {
        let keg = exe.parent()?.parent()?;
        let rack = keg.parent()?;
        let cellar = rack.parent()?;
        (rack.file_name()? == "hanko" && cellar.file_name()? == "Cellar").then_some(())?;
        Some(Self { prefix: cellar.parent()?.to_path_buf() })
    }

    /// Always the installed version, also right after an upgrade.
    pub fn hanko(&self) -> PathBuf {
        self.prefix.join("opt/hanko/bin/hanko")
    }

    /// Installs `latest`. Homebrew's output goes to stderr as it comes, and it may ask something.
    pub fn upgrade(&self, latest: &str) -> Result<(), String> {
        // Homebrew looks for new formulas only once a day by itself.
        // It also fails if any other tap cannot be fetched, so whether hanko's own is up to date
        // only shows below.
        let updated = self.brew(&["update"]);
        if updated.is_err() {
            eprintln!("`brew update` meldet Fehler, hanko versucht die Aktualisierung trotzdem.");
        }
        self.brew(&["upgrade", "--formula", FORMULA])?;
        // `brew upgrade` also succeeds without doing anything, e.g. for a pinned formula.
        let installed = proc::run(&self.hanko(), &["--version"], None, Duration::from_secs(20))?;
        let installed = installed.stdout.trim().strip_prefix("hanko ").and_then(Version::parse);
        if installed.is_none() || installed < Version::parse(latest) {
            let why = match updated {
                Ok(()) => format!("Festgehalten? Dann hilft `brew unpin {FORMULA}`."),
                Err(_) => "Vorher ist schon `brew update` fehlgeschlagen.".into(),
            };
            return Err(format!("Homebrew hat hanko {latest} nicht installiert\nMehr dazu steht in der Ausgabe von Homebrew. {why}"));
        }
        Ok(())
    }

    fn brew(&self, args: &[&str]) -> Result<(), String> {
        let shown = format!("brew {}", args.join(" "));
        let status = Command::new(self.prefix.join("bin/brew"))
            .args(args)
            .current_dir("/")
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_ENV_HINTS", "1")
            .stdout(Stdio::from(std::io::stderr()))
            .status()
            .map_err(|e| format!("{shown}: {e}"))?;
        if status.success() { Ok(()) } else { Err(format!("`{shown}` ist fehlgeschlagen\nMehr dazu steht in der Ausgabe von Homebrew.")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.10.0") > v("0.9.9") && v("1.0.0") > v("0.99.0") && v("0.2.0") == v("0.2.0"));
        assert_eq!(v("0.10.3").to_string(), "0.10.3");
        for bad in ["", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-rc1", "1.2.+3", "1..3", "1.2.99999999999", "1.2.3\u{1b}[2J"] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
        assert_eq!(formula_version("class Hanko < Formula\n  desc \"x\"\n  version \"0.3.1\"\n  license \"MIT\"\n"), Some(v("0.3.1")));
        assert_eq!(formula_version("<html>"), None);
    }

    #[test]
    fn finds_its_homebrew() {
        let of = |p: &str| Homebrew::of(Path::new(p)).map(|b| b.prefix);
        assert_eq!(of("/opt/homebrew/Cellar/hanko/0.2.0/bin/hanko"), Some("/opt/homebrew".into()));
        for other in ["/Users/me/.local/bin/hanko", "/opt/homebrew/Cellar/other/1/bin/hanko", "/hanko"] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    /// Within the time remembered, the hint comes from the file alone.
    #[test]
    fn hint_uses_the_remembered_answer() {
        let dir = tempfile::tempdir().unwrap();
        let hint_for = |latest: &str| {
            remember(dir.path(), now() + 1000, Version::parse(latest));
            hint(dir.path()).map(|u| u.latest)
        };
        assert_eq!(hint_for("999.0.0"), Some("999.0.0".into()));
        assert_eq!(hint_for(env!("CARGO_PKG_VERSION")), None);
        assert_eq!(hint_for("0.0.1"), None);
        assert!(hint(&dir.path().join("missing")).is_none());
    }
}
