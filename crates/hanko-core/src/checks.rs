//! Per-profile health checks, shown as a traffic light.

use crate::forge;
use crate::paths;
use crate::proc;
use crate::profiles::Profile;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Skip,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: &'static str,
    pub label: String,
    pub level: Level,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckReport {
    pub overall: Level,
    pub test_repo: Option<String>,
    pub checks: Vec<Check>,
}

/// Most characters of foreign text (a repo's setting, a server's answer) in a message.
const MAX_QUOTE: usize = 300;

fn is_repo(dir: &Path) -> bool {
    dir.join(".git").exists()
}

/// The profile directory itself if it is a repo, otherwise the first
/// (alphabetical) direct child that is one. Worktrees (`.git` is a file) only if there is
/// nothing else: git goes by their main repo, which may belong to another folder.
pub fn find_test_repo(dir: &Path) -> Option<PathBuf> {
    if is_repo(dir) {
        return Some(dir.to_path_buf());
    }
    let mut children: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && is_repo(p))
        .collect();
    children.sort_by_key(|p| (p.join(".git").is_file(), p.clone()));
    children.into_iter().next()
}

fn check_email(p: &Profile, repo: Option<&Path>) -> Check {
    let label = "Git-E-Mail".to_string();
    let Some(repo) = repo else {
        return Check { id: "email", label, level: Level::Warn, message: "Kein Git-Repo im Ordner gefunden".into() };
    };
    let result = paths::resolve_bin("git").and_then(|git| {
        let repo_s = repo.to_string_lossy();
        proc::run(&git, &["-C", &repo_s, "config", "user.email"], None, Duration::from_secs(10))
    });
    match result {
        Ok(out) => {
            let email = out.stdout.trim();
            if email == p.git_user_email {
                Check { id: "email", label, level: Level::Ok, message: format!("{email} ✓") }
            } else if email.is_empty() {
                Check { id: "email", label, level: Level::Fail, message: "Keine user.email gesetzt".into() }
            } else {
                Check {
                    id: "email",
                    label,
                    level: Level::Fail,
                    // The repo may set it itself, so it can hold anything, terminal escapes included.
                    message: format!("Git liefert {}, erwartet {}. Git-Config angewendet?", proc::short(email, MAX_QUOTE), p.git_user_email),
                }
            }
        }
        Err(e) => Check { id: "email", label, level: Level::Fail, message: e },
    }
}

/// Published host keys of the public forges
/// (docs.github.com "GitHub's SSH key fingerprints", docs.gitlab.com
/// "SSH host keys fingerprints"), so the check never trusts a first contact.
pub const PINNED_HOST_KEYS: &str = "\
github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl
gitlab.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAfuCHKVTjquxvt6CM6tdG4SLp1Btn/nOeHHE5UOzRdf
";

/// `UserKnownHostsFile` for the check: hanko's pinned keys (written to
/// `pinned`) plus the user's own files. ssh only connects to hosts already
/// known there (`StrictHostKeyChecking=yes`) and never adds new ones.
fn known_hosts_option(pinned: Option<&Path>) -> String {
    let own = "~/.ssh/known_hosts ~/.ssh/known_hosts2";
    // Written only when missing or changed: parallel checks then just read the same file.
    let current = |p: &Path| std::fs::read(p).is_ok_and(|b| b == PINNED_HOST_KEYS.as_bytes());
    let pinned = pinned
        .filter(|p| !p.to_string_lossy().contains('"'))
        .filter(|p| current(p) || crate::fsutil::write_atomic(p, PINNED_HOST_KEYS.as_bytes()).is_ok() || current(p));
    match pinned {
        Some(p) => format!("UserKnownHostsFile=\"{}\" {own}", p.display()),
        None => format!("UserKnownHostsFile={own}"),
    }
}

/// ssh refused the server's host key: unknown, or different from the known one.
fn host_key_message(host: &str, text: &str) -> Option<String> {
    if !text.contains("Host key verification failed") {
        return None;
    }
    Some(if text.contains("IDENTIFICATION HAS CHANGED") {
        format!(
            "Der Host-Schlüssel von {host} passt nicht zum gespeicherten\nDas kann ein Angriff oder ein Serverumzug sein. Bitte beim Admin von {host} nachfragen und erst dann ~/.ssh/known_hosts anpassen."
        )
    } else if PINNED_HOST_KEYS.lines().any(|l| l.split(' ').next() == Some(host)) {
        // hanko knows this server's key, so this is never a normal first contact.
        format!(
            "Der Host-Schlüssel von {host} ist nicht der veröffentlichte\nDas kann ein Angriff im Netzwerk sein. Bitte nicht mit „yes“ bestätigen, sondern in einem anderen Netz erneut prüfen und mit den Fingerprints in der Doku von {host} vergleichen."
        )
    } else {
        format!(
            "Der Host-Schlüssel von {host} ist noch unbekannt\nhanko vertraut keinem Server beim ersten Kontakt. Einmal im Terminal `ssh -T git@{host}` ausführen, den angezeigten Fingerprint mit dem vom Admin vergleichen und mit „yes“ bestätigen."
        )
    })
}

fn check_ssh(p: &Profile, pinned: Option<&Path>) -> Check {
    let label = "SSH-Verbindung".to_string();
    let (Some(forge), Some(host), Some(key)) = (p.forge, &p.forge_host, &p.ssh_key_path) else {
        return Check { id: "ssh", label, level: Level::Skip, message: "Forge-Host oder SSH-Key fehlt".into() };
    };
    let result = paths::resolve_bin("ssh").and_then(|ssh| {
        let key = paths::expand_tilde(key)?;
        let key_s = key.to_string_lossy();
        let target = format!("git@{host}");
        let known = known_hosts_option(pinned);
        proc::run(
            &ssh,
            &[
                "-i", &key_s,
                "-o", "IdentitiesOnly=yes",
                "-o", "BatchMode=yes",
                "-o", "ConnectTimeout=8",
                "-o", "StrictHostKeyChecking=yes",
                "-o", &known,
                "-T", &target,
            ],
            None,
            Duration::from_secs(20),
        )
    });
    match result {
        Ok(out) => {
            // The server writes most of this. Only single lines of it get into the report.
            let text = out.combined();
            let welcome = text.lines().find(|l| l.contains(forge.ssh_success_marker())).map(str::trim);
            match welcome {
                Some(w) => Check { id: "ssh", label, level: Level::Ok, message: proc::short(w, MAX_QUOTE) },
                None if out.timed_out => Check { id: "ssh", label, level: Level::Fail, message: "Zeitüberschreitung".into() },
                None if let Some(m) = host_key_message(host, &text) => Check { id: "ssh", label, level: Level::Fail, message: m },
                None => Check {
                    id: "ssh",
                    label,
                    level: Level::Fail,
                    message: if text.is_empty() { format!("ssh beendet mit {:?}", out.code) } else { format!("ssh meldet: {}", proc::short(&text, MAX_QUOTE)) },
                },
            }
        }
        Err(e) => Check { id: "ssh", label, level: Level::Fail, message: e },
    }
}

fn check_cli(p: &Profile, status: impl FnOnce() -> Result<forge::AuthStatus, String>) -> Check {
    let Some(forge) = p.forge.filter(|_| p.forge_host.is_some()) else {
        return Check { id: "cli", label: "CLI-Login".into(), level: Level::Skip, message: "Keine Forge konfiguriert".into() };
    };
    let label = format!("{}-Login", forge.cli());
    match status() {
        Ok(s) if s.authenticated => Check {
            id: "cli",
            label,
            level: Level::Ok,
            message: match s.user {
                Some(u) => format!("Angemeldet als {}", proc::short(&u, 100)),
                None => "Angemeldet".into(),
            },
        },
        Ok(s) => Check {
            id: "cli",
            label,
            level: Level::Fail,
            message: s.lines.first().map_or_else(|| "Nicht angemeldet".into(), |l| proc::short(l, MAX_QUOTE)),
        },
        Err(e) => Check { id: "cli", label, level: Level::Fail, message: e },
    }
}

/// `cli_status`: the folder's own glab/gh login. `pinned_hosts`: where the
/// pinned forge host keys are written for ssh (hanko's data folder).
pub fn run(
    p: &Profile,
    pinned_hosts: Option<&Path>,
    cli_status: impl FnOnce() -> Result<forge::AuthStatus, String> + Send,
) -> Result<CheckReport, String> {
    let dir = paths::expand_tilde(&p.directory)?;
    let repo = find_test_repo(&dir);
    // Run the slow network checks in parallel.
    let (ssh, cli) = std::thread::scope(|s| {
        let ssh = s.spawn(|| check_ssh(p, pinned_hosts));
        let cli = s.spawn(|| check_cli(p, cli_status));
        (ssh.join().expect("ssh check"), cli.join().expect("cli check"))
    });
    let checks = vec![check_email(p, repo.as_deref()), ssh, cli];
    let overall = checks.iter().map(|c| c.level).filter(|l| *l != Level::Skip).max().unwrap_or(Level::Skip);
    Ok(CheckReport {
        overall,
        test_repo: repo.map(|r| r.to_string_lossy().into_owned()),
        checks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// git counts a worktree to its main repo, maybe another folder's: only if there is nothing else.
    #[test]
    fn test_repo_is_a_main_repo_if_there_is_one() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        std::fs::create_dir_all(t.join("a")).unwrap();
        std::fs::write(t.join("a/.git"), "gitdir: /x/.git/worktrees/a\n").unwrap();
        assert_eq!(find_test_repo(t), Some(t.join("a")));
        std::fs::create_dir_all(t.join("b/.git")).unwrap();
        assert_eq!(find_test_repo(t), Some(t.join("b")));
    }

    #[test]
    fn explains_host_key_refusals() {
        assert!(host_key_message("git.x.de", "Permission denied (publickey).").is_none());
        let unknown = "No ED25519 host key is known for git.x.de and you have requested strict checking.\nHost key verification failed.";
        assert!(host_key_message("git.x.de", unknown).unwrap().contains("noch unbekannt"));
        let pinned = host_key_message("github.com", &unknown.replace("git.x.de", "github.com")).unwrap();
        assert!(pinned.contains("nicht der veröffentlichte") && !pinned.contains("ssh -T"), "{pinned}");
        let changed = "@@@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @@@\nHost key verification failed.";
        assert!(host_key_message("git.x.de", changed).unwrap().contains("passt nicht"));
    }

    #[test]
    fn pins_forge_keys_next_to_the_users_own() {
        let tmp = tempfile::tempdir().unwrap();
        let pinned = tmp.path().join("with space/known_hosts");
        let opt = known_hosts_option(Some(&pinned));
        assert_eq!(opt, format!("UserKnownHostsFile=\"{}\" ~/.ssh/known_hosts ~/.ssh/known_hosts2", pinned.display()));
        assert_eq!(std::fs::read_to_string(&pinned).unwrap(), PINNED_HOST_KEYS);
        // A path ssh could not parse is left out instead of breaking the option.
        assert_eq!(known_hosts_option(Some(Path::new("/a\"b/k"))), "UserKnownHostsFile=~/.ssh/known_hosts ~/.ssh/known_hosts2");
    }
}
