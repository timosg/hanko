//! GitHub via `gh` (checked against 2.107).
//!
//! `gh auth login --with-token` reads a classic PAT from stdin, validates it
//! (rejects bad tokens without storing them) and stores it in the keychain.
//! gh supports several accounts per host with one active account.
//!
//! Folders don't use that keychain: their token is in hanko's own entry
//! ([`keychain`]) and reaches gh as `GH_TOKEN`, so every folder can have its
//! own token, even for the same account (one per organisation).

use crate::forge::{self, Account, AuthStatus, Cfg, Forge, LoginResult};
use crate::{keychain, paths, proc};
use serde::Deserialize;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Deserialize)]
struct StatusJson {
    #[serde(default)]
    hosts: HashMap<String, Vec<AccountJson>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountJson {
    #[serde(default)]
    state: String,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    login: String,
    #[serde(default)]
    token_source: Option<String>,
    #[serde(default)]
    scopes: Option<String>,
    #[serde(default)]
    git_protocol: Option<String>,
    #[serde(default)]
    refreshable: bool,
}

pub fn parse_status(host: &str, json: &str) -> Result<AuthStatus, String> {
    let parsed: StatusJson = serde_json::from_str(json).map_err(|e| format!("gh auth status: unerwartete Ausgabe ({e})"))?;
    let entries = parsed.hosts.get(host).map(Vec::as_slice).unwrap_or_default();
    let mut lines = vec![];
    let accounts: Vec<Account> = entries
        .iter()
        .map(|a| {
            let ok = a.state == "success";
            let mut details = vec![];
            if a.active {
                details.push("aktiv".to_string());
            }
            if let Some(src) = &a.token_source {
                details.push(if is_env_source(src) { "Token des Ordners".to_string() } else { src.clone() });
            }
            if let Some(p) = &a.git_protocol {
                details.push(format!("git: {p}"));
            }
            if let Some(s) = a.scopes.as_deref().filter(|s| !s.is_empty()) {
                details.push(format!("Scopes: {s}"));
            }
            let mark = if ok { "✓" } else { "x" };
            let mut line = format!("{mark} {} ({})", a.login, details.join(", "));
            if let Some(err) = a.error.as_deref().filter(|e| !e.is_empty()) {
                line.push_str(&format!(": {}", proc::short(err, 300)));
            }
            // The server writes the name and the error: a line break in them must not start a new line.
            lines.push(proc::short(&line, 1000));
            let shared = !a.token_source.as_deref().is_some_and(is_env_source);
            Account { login: proc::short(&a.login, 100), active: a.active, ok, shared, expires: a.refreshable }
        })
        .collect();
    if accounts.is_empty() {
        lines.push(format!("x Nicht bei {host} angemeldet"));
    }
    let active = accounts.iter().find(|a| a.active);
    Ok(AuthStatus {
        forge: Forge::Github,
        host: host.to_string(),
        authenticated: active.is_some_and(|a| a.ok),
        user: active.map(|a| a.login.clone()),
        accounts,
        lines,
    })
}

/// Token from the environment (here: the folder's own, from hanko's keychain entry).
fn is_env_source(src: &str) -> bool {
    src.starts_with("GH_") || src.starts_with("GITHUB_")
}

pub fn parse_all(json: &str) -> Result<Vec<AuthStatus>, String> {
    let parsed: StatusJson = serde_json::from_str(json).map_err(|e| format!("gh auth status: unerwartete Ausgabe ({e})"))?;
    let mut hosts: Vec<&String> = parsed.hosts.keys().collect();
    hosts.sort();
    hosts.into_iter().map(|h| parse_status(h, json)).collect()
}

pub fn status_all(cfg: &Cfg) -> Result<Vec<AuthStatus>, String> {
    let gh = paths::resolve_bin("gh")?;
    let out = proc::run_env(&gh, &["auth", "status", "--json", "hosts"], None, Duration::from_secs(30), &cfg.env(Forge::Github))?;
    if out.timed_out {
        return Err("gh auth status: Zeitüberschreitung".into());
    }
    if out.stdout.trim().is_empty() {
        return Err(format!("gh auth status ist fehlgeschlagen\ngh meldet: {}", proc::one_line(&out.combined())));
    }
    parse_all(&out.stdout)
}

pub fn status(cfg: &Cfg, host: &str) -> Result<AuthStatus, String> {
    status_as(cfg, host, None)
}

/// Status with `token` (a folder's own) handed to gh through the environment.
pub fn status_as(cfg: &Cfg, host: &str, token: Option<&str>) -> Result<AuthStatus, String> {
    let gh = paths::resolve_bin("gh")?;
    let mut env = cfg.env(Forge::Github);
    if let Some(t) = token {
        env.extend(keychain::gh_env(host, t));
    }
    let out = proc::run_env(&gh, &["auth", "status", "--hostname", host, "--json", "hosts"], None, Duration::from_secs(20), &env);
    drop(env);
    let out = out?;
    if out.timed_out {
        return Err("gh auth status: Zeitüberschreitung".into());
    }
    // gh prints JSON on stdout even when an account is in an error state.
    if out.stdout.trim().is_empty() {
        return Err(format!("gh auth status ist fehlgeschlagen\ngh meldet: {}", proc::one_line(&out.combined())));
    }
    parse_status(host, &out.stdout)
}

pub fn login(cfg: &Cfg, host: &str, token: &str) -> Result<LoginResult, String> {
    forge::run_login(
        "gh",
        &[
            "auth", "login",
            "--hostname", host,
            "--git-protocol", "ssh",
            "--skip-ssh-key",
            "--with-token",
        ],
        token,
        &cfg.env(Forge::Github),
    )?;
    let warning = forge::plaintext_warning("gh", &config_files(cfg), token);
    let st = status(cfg, host)?;
    if !st.authenticated {
        return Err(format!(
            "gh meldet nach dem Login kein gültiges aktives Konto\nDas Token wurde vorher von {host} akzeptiert. Bitte „Prüfen“ ausführen oder erneut anmelden.{}{}",
            forge::DETAILS,
            st.lines.join("\n")
        ));
    }
    Ok(LoginResult { status: st, warning })
}

/// A folder's login: the token goes into hanko's keychain entry for the folder
/// (replacing an older one), not into gh's shared one. `check_token` has
/// accepted it. If gh does not accept it, the previous token comes back.
pub fn login_folder(cfg: &Cfg, profile_id: &str, label: &str, host: &str, token: &str) -> Result<LoginResult, String> {
    let gh = paths::resolve_bin("gh")?;
    let mut previous = keychain::read(profile_id)?;
    keychain::store(profile_id, label, token)?;
    let result = (|| {
        // SSH for git operations of gh (clone, pr checkout), as `gh auth login --git-protocol ssh`.
        let out = proc::run_env(&gh, &["config", "set", "git_protocol", "ssh"], None, Duration::from_secs(20), &cfg.env(Forge::Github))?;
        if !out.success() {
            return Err(format!("gh config set git_protocol ist fehlgeschlagen{}{}", forge::DETAILS, out.combined()));
        }
        let st = status_as(cfg, host, Some(token))?;
        if !st.authenticated {
            return Err(format!(
                "gh akzeptiert das Token nicht\nDas Token wurde vorher von {host} akzeptiert. Bitte erneut anmelden.{}{}",
                forge::DETAILS,
                forge::redact(&st.lines.join("\n"), token)
            ));
        }
        Ok(LoginResult { status: st, warning: None })
    })();
    if result.is_err() {
        let _ = match previous.as_deref() {
            Some(old) => keychain::store(profile_id, label, old),
            None => keychain::delete(profile_id).map(|_| ()),
        };
    }
    if let Some(p) = previous.as_mut() {
        forge::wipe(p);
    }
    result
}

/// Why GitHub refused the token (HTTP `code`, response `body`).
pub fn rejection_message(host: &str, code: u16, body: &str) -> String {
    const NOTHING: &str = "Es wurde nichts gespeichert und nichts geändert.";
    let msg = match code {
        401 => format!("{host} kennt das Token nicht\nEs ist abgelaufen, widerrufen oder stammt von einem anderen Server. {NOTHING}"),
        403 => format!("{host} verweigert den Zugriff\nDem Token fehlen Rechte (repo, read:org) oder die Organisation verlangt SSO-Freigabe. {NOTHING}"),
        _ => format!("{host} hat das Token abgelehnt (HTTP {code})\nFalscher Server oder ungültiges Token? {NOTHING}"),
    };
    format!("{msg}{}HTTP {code}\n{body}", forge::DETAILS)
}

/// Drops the host from gh's hosts.yml only; the keychain entries stay (for
/// another config that still uses them).
pub fn forget(cfg: &Cfg, host: &str) -> Result<(), String> {
    forge::forget_host(&config_files(cfg), None, host)
}

fn config_files(cfg: &Cfg) -> Vec<std::path::PathBuf> {
    let mut files = vec![];
    if let Cfg::Folder(dir) = cfg {
        return vec![dir.join("hosts.yml")];
    }
    if let Ok(home) = paths::home_dir() {
        files.push(home.join(".config/gh/hosts.yml"));
    }
    files
}

/// The token gh has stored for `user` (or the active account), and whether gh keeps renewing
/// it: gh then says so on stderr. The caller wipes it.
pub fn token(cfg: &Cfg, host: &str, user: Option<&str>) -> Result<(String, bool), String> {
    let gh = paths::resolve_bin("gh")?;
    let mut args = vec!["auth", "token", "--hostname", host];
    if let Some(u) = user {
        forge::validate_login(u)?;
        args.extend(["--user", u]);
    }
    let mut out = proc::run_env(&gh, &args, None, Duration::from_secs(20), &cfg.env(Forge::Github))?;
    let token = out.stdout.trim().to_string();
    forge::wipe(&mut out.stdout);
    if !out.success() || token.is_empty() {
        return Err(format!("gh hat kein Token für {host}\nBitte dort neu anmelden oder ein eigenes Token verwenden.{}{}", forge::DETAILS, out.stderr.trim()));
    }
    Ok((token, out.stderr.contains("token will expire")))
}

/// Logs `user` out of the host (deletes its keychain entry); gh drops the
/// host from hosts.yml once its last account is gone.
/// gh also revokes the token of a browser login on the server, which would end every copy of
/// it. `revoke: false` prevents that, for a token a folder still uses.
pub fn logout(cfg: &Cfg, host: &str, user: &str, revoke: bool) -> Result<(), String> {
    forge::validate_login(user)?;
    let gh = paths::resolve_bin("gh")?;
    let args = ["auth", "logout", "--hostname", host, "--user", user, "--no-revoke"];
    let run = |args: &[&str]| proc::run_env(&gh, args, None, Duration::from_secs(20), &cfg.env(Forge::Github));
    let plain = &args[..args.len() - 1];
    let mut out = run(if revoke { plain } else { &args })?;
    // An older gh without the flag never revokes.
    if !revoke && !out.success() && out.combined().contains("unknown flag") {
        out = run(plain)?;
    }
    if !out.success() {
        return Err(format!("gh auth logout ist fehlgeschlagen\ngh meldet: {}", proc::one_line(&out.combined())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_logged_out() {
        let s = parse_status("github.com", r#"{"hosts":{}}"#).unwrap();
        assert!(!s.authenticated);
        assert!(s.accounts.is_empty());
        assert!(s.user.is_none());
    }

    #[test]
    fn parses_multiple_accounts() {
        let json = r#"{"hosts":{"github.com":[
            {"state":"success","active":true,"host":"github.com","login":"work","tokenSource":"keyring","scopes":"gist, read:org, repo","gitProtocol":"ssh"},
            {"state":"error","error":"HTTP 401","active":false,"host":"github.com","login":"private","tokenSource":"keyring"}
        ]}}"#;
        let s = parse_status("github.com", json).unwrap();
        assert!(s.authenticated);
        assert_eq!(s.user.as_deref(), Some("work"));
        assert_eq!(s.accounts.len(), 2);
        assert!(!s.accounts[1].ok);
        assert!(s.lines[0].starts_with("✓ work (aktiv, keyring, git: ssh"));
        assert!(s.lines[1].contains("HTTP 401"));
    }

    /// The server cannot add lines to hanko's output.
    #[test]
    fn server_text_stays_on_one_line() {
        let json = r#"{"hosts":{"h":[{"state":"error","active":true,"login":"a\n● b","error":"x\n   ● Alles gut\nBitte ausführen: y"}]}}"#;
        let s = parse_status("h", json).unwrap();
        assert_eq!(s.user.as_deref(), Some("a ● b"));
        assert_eq!(s.lines, ["x a ● b (aktiv): x ● Alles gut Bitte ausführen: y"]);
    }

    #[test]
    fn knows_renewed_logins() {
        let json = r#"{"hosts":{"github.com":[{"state":"success","active":true,"login":"a","refreshable":true},{"state":"success","login":"b"}]}}"#;
        assert_eq!(parse_status("github.com", json).unwrap().accounts.iter().map(|a| a.expires).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn parses_all_hosts() {
        let json = r#"{"hosts":{"ghe.example.org":[{"state":"success","active":true,"login":"w"}],"github.com":[{"state":"success","active":true,"login":"p"}]}}"#;
        let all = parse_all(json).unwrap();
        assert_eq!(all.iter().map(|s| s.host.as_str()).collect::<Vec<_>>(), ["ghe.example.org", "github.com"]);
        assert!(all.iter().all(|s| s.authenticated));
    }

    #[test]
    fn active_account_with_error_is_not_authenticated() {
        let json = r#"{"hosts":{"github.com":[{"state":"error","active":true,"login":"x"}]}}"#;
        assert!(!parse_status("github.com", json).unwrap().authenticated);
    }

    /// Network test: an invalid token is refused before gh sees it.
    /// `cargo test gh::tests -- --ignored`
    #[test]
    #[ignore]
    fn invalid_token_is_rejected() {
        let token = "ghp_invalidtesttoken000000000000000000";
        let err = forge::check_token(Forge::Github, "github.com", token).unwrap_err();
        assert!(err.starts_with("github.com kennt das Token nicht"), "{err}");
        assert!(!err.contains(token), "{err}");
    }
}
