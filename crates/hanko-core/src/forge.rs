//! Shared model for code forges (GitLab via `glab`, GitHub via `gh`) and
//! dispatch to the respective CLI module.
//!
//! Tokens are only ever passed on stdin, never as arguments, never logged or
//! written to a file by this app, and wiped after use. One exception to "no
//! env vars": gh gets a folder's own token as `GH_TOKEN` (see [`crate::keychain`]);
//! only the same user (who can read the keychain entry anyway) and root can
//! read a process's environment. Before
//! anything is stored or changed, `check_token` asks the server whether the
//! token is valid and whose it is.

use crate::{gh, glab, paths, proc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    Gitlab,
    Github,
}

impl Forge {
    pub fn label(self) -> &'static str {
        match self {
            Forge::Gitlab => "GitLab",
            Forge::Github => "GitHub",
        }
    }
    pub fn cli(self) -> &'static str {
        match self {
            Forge::Gitlab => "glab",
            Forge::Github => "gh",
        }
    }
    pub fn default_host(self) -> Option<&'static str> {
        match self {
            Forge::Gitlab => None,
            Forge::Github => Some("github.com"),
        }
    }
    /// Text the forge prints on a successful `ssh -T git@<host>`.
    pub fn ssh_success_marker(self) -> &'static str {
        match self {
            Forge::Gitlab => "Welcome to GitLab",
            Forge::Github => "successfully authenticated",
        }
    }
    pub fn token_page_url(self, host: &str) -> String {
        match self {
            Forge::Gitlab => format!(
                "https://{host}/-/user_settings/personal_access_tokens?name=hanko&scopes=api,write_repository"
            ),
            Forge::Github => {
                format!("https://{host}/settings/tokens/new?description=hanko&scopes=repo,read:org,gist")
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub login: String,
    pub active: bool,
    pub ok: bool,
    /// The token is in glab/gh's shared keychain entry (or their config file),
    /// not handed over through the environment from hanko's own entry.
    pub shared: bool,
    /// The CLI keeps renewing this token (browser login), so a copy soon stops working.
    #[serde(skip)]
    pub expires: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub forge: Forge,
    pub host: String,
    /// An active account with a valid token exists.
    pub authenticated: bool,
    /// Login of the active account.
    pub user: Option<String>,
    pub accounts: Vec<Account>,
    pub lines: Vec<String>,
}

impl AuthStatus {
    /// No login at all (e.g. a folder that never logged in).
    pub fn logged_out(forge: Forge, host: &str) -> Self {
        AuthStatus {
            forge,
            host: host.to_string(),
            authenticated: false,
            user: None,
            accounts: vec![],
            lines: vec![format!("x Nicht bei {host} angemeldet")],
        }
    }

    /// Someone is logged in here, even if the token no longer works.
    pub fn has_login(&self) -> bool {
        self.authenticated || !self.accounts.is_empty()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResult {
    pub status: AuthStatus,
    pub warning: Option<String>,
}

/// Which glab/gh configuration a call uses: the global one (`~/.config/gh`,
/// glab's default) or a folder's own directory below hanko's data folder.
/// Tokens stay in the keychain either way; the directories hold no secrets.
#[derive(Debug, Clone)]
pub enum Cfg {
    Global,
    Folder(PathBuf),
}

impl Cfg {
    pub fn env(&self, forge: Forge) -> proc::Env {
        let var = match forge {
            Forge::Gitlab => "GLAB_CONFIG_DIR",
            Forge::Github => "GH_CONFIG_DIR",
        };
        match self {
            // Never inherit a config dir from wherever hanko was started.
            Cfg::Global => vec![("GLAB_CONFIG_DIR", None), ("GH_CONFIG_DIR", None)],
            Cfg::Folder(dir) => vec![(var, Some(dir.clone().into_os_string()))],
        }
    }
}

pub fn status(cfg: &Cfg, forge: Forge, host: &str) -> Result<AuthStatus, String> {
    match forge {
        Forge::Gitlab => glab::status(cfg, host),
        Forge::Github => gh::status(cfg, host),
    }
}

/// All hosts one CLI knows about, plus `extra_hosts` (from profiles) that
/// are not logged in.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAccounts {
    pub forge: Forge,
    pub cli: &'static str,
    pub installed: bool,
    pub error: Option<String>,
    pub hosts: Vec<AuthStatus>,
}

pub fn accounts(cfg: &Cfg, forge: Forge, extra_hosts: &[String]) -> ForgeAccounts {
    let installed = paths::resolve_bin(forge.cli()).is_ok();
    let (mut hosts, error) = if !installed {
        (vec![], None)
    } else {
        match forge {
            Forge::Gitlab => glab::status_all(cfg),
            Forge::Github => gh::status_all(cfg),
        }
        .map_or_else(|e| (vec![], Some(e)), |h| (h, None))
    };
    if installed {
        for h in extra_hosts {
            if !hosts.iter().any(|s| &s.host == h) {
                hosts.push(AuthStatus::logged_out(forge, h));
            }
        }
    }
    ForgeAccounts { forge, cli: forge.cli(), installed, error, hosts }
}

/// Stores a token that `check_token` has accepted in the CLI's keychain.
/// The caller owns the token and wipes it.
pub fn login(cfg: &Cfg, forge: Forge, host: &str, token: &str) -> Result<LoginResult, String> {
    validate_token(token)?;
    match forge {
        Forge::Gitlab => glab::login(cfg, host, token),
        Forge::Github => gh::login(cfg, host, token),
    }
}

/// The token glab/gh have stored for `host`, to reuse it for a folder. `user`: which of gh's
/// accounts, otherwise the active one. Refuses logins that are renewed (see [`Account::expires`]).
/// The caller wipes it.
pub fn stored_token(cfg: &Cfg, forge: Forge, host: &str, user: Option<&str>) -> Result<String, String> {
    let (mut token, expires) = match forge {
        Forge::Gitlab => {
            let oauth = glab::is_oauth(cfg, host)?;
            (glab::token(cfg, host)?, oauth)
        }
        Forge::Github => gh::token(cfg, host, user)?,
    };
    if expires {
        wipe(&mut token);
        return Err(format!(
            "Diese Anmeldung bei {host} lässt sich nicht übernehmen\n{} erneuert ihr Token laufend (Anmeldung über den Browser), eine Kopie würde bald \
             nicht mehr gelten. Bitte ein eigenes Token für den Ordner erstellen. Es wurde nichts geändert.",
            forge.cli()
        ));
    }
    Ok(token)
}

/// Asks the server who the token belongs to, before glab/gh store anything
/// and before hanko changes any login. The token goes to curl on stdin as a
/// header (`-H @-`), never as an argument. Returns the account name.
pub fn check_token(forge: Forge, host: &str, token: &str) -> Result<String, String> {
    validate_token(token)?;
    let (url, header) = match forge {
        Forge::Gitlab => (format!("https://{host}/api/v4/user"), format!("PRIVATE-TOKEN: {token}\n")),
        Forge::Github if host == "github.com" => ("https://api.github.com/user".to_string(), format!("Authorization: token {token}\n")),
        // GHE.com (data residency) is GitHub cloud: its API lives at `api.<host>`.
        Forge::Github if host.ends_with(".ghe.com") => (format!("https://api.{host}/user"), format!("Authorization: token {token}\n")),
        // GitHub Enterprise Server.
        Forge::Github => (format!("https://{host}/api/v3/user"), format!("Authorization: token {token}\n")),
    };
    let curl = paths::resolve_bin("curl")?;
    let mut input = header;
    // `-q` (must come first): no `~/.curlrc`. A `--location` there would follow a
    // redirect to another host and take the custom token header along; a proxy or
    // `--insecure` there would decide where the token goes. HTTPS only, no redirects.
    // The host may be mistyped or hostile, so its answer is capped (a user record is a few KB).
    // curl before 8.4 ignores that if the size is not announced; then `proc` stops it.
    let out = proc::run(
        &curl,
        &["-q", "--proto", "=https", "--max-redirs", "0", "-sS", "--max-time", "20", "--max-filesize", "1048576", "-H", "@-", "-H", "Accept: application/json", "-w", "\n%header{x-oauth-scopes}\n%{http_code}", &url],
        Some(input.as_bytes()),
        Duration::from_secs(25),
    );
    wipe(&mut input);
    let out = out?;
    if !out.success() {
        let err = redact(&out.combined(), token);
        return Err(format!("{host} ist nicht erreichbar\nhanko konnte das Token nicht prüfen und hat nichts geändert.{DETAILS}{err}"));
    }
    parse_token_check(forge, host, &redact(&proc::strip_ansi(&out.stdout), token))
}

/// curl's output for `check_token`: body, then the `X-OAuth-Scopes` header
/// (GitHub classic tokens only), then the HTTP status.
pub fn parse_token_check(forge: Forge, host: &str, out: &str) -> Result<String, String> {
    let mut parts = out.rsplitn(3, '\n');
    let code: u16 = parts.next().unwrap_or("").trim().parse().unwrap_or(0);
    let scopes = parts.next().unwrap_or("").trim();
    let body = parts.next().unwrap_or("").trim();
    if code != 200 {
        return Err(match forge {
            Forge::Gitlab => glab::rejection_message(host, code, body),
            Forge::Github => gh::rejection_message(host, code, body),
        });
    }
    let field = match forge {
        Forge::Gitlab => "username",
        Forge::Github => "login",
    };
    let login = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get(field)?.as_str().map(str::to_string))
        .ok_or_else(|| format!("{host} hat unerwartet geantwortet\nIst das wirklich ein {}-Server?{DETAILS}{body}", forge.label()))?;
    validate_login(&login)?;
    if forge == Forge::Github && !scopes.is_empty() {
        let have: Vec<&str> = scopes.split(',').map(str::trim).collect();
        let missing: Vec<&str> = ["repo", "read:org"].into_iter().filter(|s| !have.contains(s)).collect();
        if !missing.is_empty() {
            return Err(format!(
                "Dem Token fehlen Rechte: {}\ngh braucht repo und read:org. Es wurde nichts gespeichert und nichts geändert.{DETAILS}Scopes des Tokens: {scopes}",
                missing.join(", ")
            ));
        }
    }
    Ok(login)
}

pub fn open_token_page(forge: Forge, host: &str) -> Result<(), String> {
    let open = paths::resolve_bin("open")?;
    let url = forge.token_page_url(host);
    let out = proc::run(&open, &[&url], None, Duration::from_secs(10))?;
    if out.success() { Ok(()) } else { Err(format!("Browser öffnen fehlgeschlagen: {}", out.combined())) }
}

// ---- shared helpers for the CLI modules ----

/// Overwrites a secret with zeros. Volatile, because the compiler may drop plain writes to
/// memory that is freed right afterwards.
pub fn wipe(s: &mut String) {
    // SAFETY: zero bytes are valid UTF-8.
    wipe_bytes(unsafe { s.as_bytes_mut() });
    s.clear();
}

pub fn wipe_bytes(bytes: &mut [u8]) {
    for b in bytes {
        // SAFETY: `b` is a valid, exclusive reference.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

pub fn redact(text: &str, token: &str) -> String {
    if token.len() >= 4 { text.replace(token, "***") } else { text.to_string() }
}

pub fn validate_token(token: &str) -> Result<(), String> {
    if token.is_empty() {
        return Err("Token fehlt".into());
    }
    if token.len() > 1024 || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Token enthält ungültige Zeichen".into());
    }
    Ok(())
}

pub fn validate_login(user: &str) -> Result<(), String> {
    let ok = !user.is_empty()
        && user.len() <= 100
        && !user.starts_with('-')
        && user.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok { Ok(()) } else { Err(format!("Ungültiger Benutzername: {:?}", proc::short(user, 40))) }
}

/// Separates the user-facing message of an error from technical details
/// (CLI output) that the UI folds away and offers to copy.
pub const DETAILS: &str = "\n\n--- Details ---\n";

/// Runs `<cli> auth login ...` with the token on stdin.
pub fn run_login(cli: &str, args: &[&str], token: &str, env: &proc::Env) -> Result<proc::Output, String> {
    let bin = paths::resolve_bin(cli)?;
    let mut input = format!("{token}\n");
    let out = proc::run_env(&bin, args, Some(input.as_bytes()), Duration::from_secs(45), env);
    wipe(&mut input);
    let out = out?;
    if !out.success() {
        let msg = redact(&out.combined(), token);
        return Err(if out.timed_out {
            format!("{cli} auth login: Zeitüberschreitung")
        } else if msg.is_empty() {
            format!("{cli} auth login ist fehlgeschlagen")
        } else {
            format!("{cli} auth login ist fehlgeschlagen\n{cli} hat die Anmeldung abgebrochen. Was genau schiefging, steht in den Details.{DETAILS}{msg}")
        });
    }
    Ok(out)
}

/// Safety net: did the CLI fall back to plaintext storage?
pub fn plaintext_warning(cli: &str, files: &[PathBuf], token: &str) -> Option<String> {
    files
        .iter()
        .any(|p| std::fs::read_to_string(p).map(|s| s.contains(token)).unwrap_or(false))
        .then(|| format!("Achtung: {cli} hat das Token im Klartext in die Konfigurationsdatei geschrieben (kein Schlüsselbund verfügbar?)."))
}

/// Removes `key`'s block from a YAML file, line by line so comments and
/// formatting survive: below the top-level `parent:` key, or at the top level
/// with `None`. `None` if the key isn't there.
pub fn without_yaml_key(text: &str, parent: Option<&str>, key: &str) -> Option<String> {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let lines: Vec<&str> = text.lines().collect();
    let first = match parent {
        Some(p) => lines.iter().position(|l| l.trim_end() == format!("{p}:"))? + 1,
        None => 0,
    };
    let is_key = |l: &str| [format!("{key}:"), format!("\"{key}\":"), format!("'{key}':")].iter().any(|k| l.trim() == k);
    let mut start = None;
    let mut child = None;
    for (i, l) in lines.iter().enumerate().skip(first) {
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            continue;
        }
        if parent.is_some() && indent(l) == 0 {
            break; // end of `parent:`
        }
        if indent(l) == *child.get_or_insert(indent(l)) && is_key(l) {
            start = Some(i);
            break;
        }
    }
    let (start, child) = (start?, child?);
    let end = lines[start + 1..]
        .iter()
        .position(|l| !l.trim().is_empty() && indent(l) <= child)
        .map_or(lines.len(), |p| start + 1 + p);
    let mut out: Vec<&str> = lines[..start].to_vec();
    out.extend_from_slice(&lines[end..]);
    let mut s = out.join("\n");
    if text.ends_with('\n') && !s.is_empty() {
        s.push('\n');
    }
    Some(s)
}

/// Drops `host` from YAML config files (no keychain access), keeping each
/// file's permissions.
pub fn forget_host(files: &[PathBuf], parent: Option<&str>, host: &str) -> Result<(), String> {
    for file in files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        if let Some(new) = without_yaml_key(&text, parent, host) {
            crate::fsutil::write_atomic(file, new.as_bytes())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_and_login_validation() {
        assert!(validate_token("glpat-abc_DEF").is_ok());
        assert!(validate_token("").is_err());
        assert!(validate_token("a b").is_err());
        assert_eq!(redact("bad token glpat-secret", "glpat-secret"), "bad token ***");
        assert!(validate_login("timosg").is_ok());
        assert!(validate_login("--user=x").is_err());
        assert!(validate_login("a b").is_err());
    }

    #[test]
    fn removes_yaml_blocks() {
        let cfg = "git_protocol: ssh\nhosts:\n    gitlab.com:\n        # comment\n        token:\n        api_host: gitlab.com\n    git.example.org:\n        git_protocol: ssh\n        custom_headers: []\n    other.org:\n        token:\nlast_key: x\n";
        assert_eq!(
            without_yaml_key(cfg, Some("hosts"), "git.example.org").unwrap(),
            "git_protocol: ssh\nhosts:\n    gitlab.com:\n        # comment\n        token:\n        api_host: gitlab.com\n    other.org:\n        token:\nlast_key: x\n"
        );
        assert_eq!(
            without_yaml_key(cfg, Some("hosts"), "other.org").unwrap(),
            "git_protocol: ssh\nhosts:\n    gitlab.com:\n        # comment\n        token:\n        api_host: gitlab.com\n    git.example.org:\n        git_protocol: ssh\n        custom_headers: []\nlast_key: x\n"
        );
        assert!(without_yaml_key(cfg, Some("hosts"), "example.org").is_none());
        assert!(without_yaml_key(cfg, Some("hosts"), "api_host").is_none());
        // gh's hosts.yml: hosts at the top level.
        let gh = "github.com:\n    users:\n        timosg:\n    git_protocol: ssh\n    user: timosg\nghe.example.org:\n    user: w\n";
        assert_eq!(without_yaml_key(gh, None, "github.com").unwrap(), "ghe.example.org:\n    user: w\n");
        assert_eq!(without_yaml_key(gh, None, "ghe.example.org").unwrap(), "github.com:\n    users:\n        timosg:\n    git_protocol: ssh\n    user: timosg\n");
        assert_eq!(without_yaml_key("github.com:\n    user: x\n", None, "github.com").unwrap(), "");
        assert!(without_yaml_key(gh, None, "timosg").is_none());
    }

    #[test]
    fn checks_token_answers() {
        let ok = "{\"id\":1,\"username\":\"max.muster\"}\n\n200";
        assert_eq!(parse_token_check(Forge::Gitlab, "git.x.de", ok).unwrap(), "max.muster");
        let gh_ok = "{\"login\":\"timosg\"}\nrepo, read:org, gist\n200";
        assert_eq!(parse_token_check(Forge::Github, "github.com", gh_ok).unwrap(), "timosg");
        // Fine-grained GitHub tokens send no scopes header.
        assert!(parse_token_check(Forge::Github, "github.com", "{\"login\":\"x\"}\n\n200").is_ok());
        let e = parse_token_check(Forge::Github, "github.com", "{\"login\":\"x\"}\nrepo, gist\n200").unwrap_err();
        assert!(e.starts_with("Dem Token fehlen Rechte: read:org\n"), "{e}");
        let e = parse_token_check(Forge::Github, "github.com", "{\"message\":\"Bad credentials\"}\n\n401").unwrap_err();
        assert!(e.starts_with("github.com kennt das Token nicht"), "{e}");
        let e = parse_token_check(Forge::Gitlab, "git.x.de", "<html>\n\n200").unwrap_err();
        assert!(e.starts_with("git.x.de hat unerwartet geantwortet"), "{e}");
    }

    #[test]
    fn urls() {
        assert!(Forge::Github.token_page_url("github.com").starts_with("https://github.com/settings/tokens/new?"));
        assert!(Forge::Gitlab.token_page_url("git.x.de").starts_with("https://git.x.de/-/user_settings/"));
    }
}
