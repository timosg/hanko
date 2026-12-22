//! hanko's own keychain entries: one GitHub token per folder.
//!
//! gh keeps one token per server and account in the keychain, shared by every
//! config directory. That allows only one token per GitHub account, but
//! organisations often need their own (fine-grained tokens belong to one
//! organisation, SSO approval is per token). So a folder's GitHub token lives
//! in its own entry (service `hanko-gh`, account = profile id), and hanko and
//! the `gh` wrapper hand it to gh as `GH_TOKEN` / `GH_ENTERPRISE_TOKEN`.
//!
//! All access goes through `/usr/bin/security`, the way gh itself does it: the
//! entry trusts that tool, so the wrapper reads it without a prompt. The token
//! is written through `security -i` on stdin, never as an argument.

use crate::{forge, profiles, proc};
use std::path::Path;
use std::time::Duration;

pub const SERVICE: &str = "hanko-gh";
pub const SECURITY: &str = "/usr/bin/security";

/// Tests only: a separate keychain file instead of the login keychain.
pub fn keychain_override() -> Option<String> {
    std::env::var("HANKO_KEYCHAIN").ok().filter(|k| !k.is_empty())
}

fn account(profile_id: &str) -> Result<&str, String> {
    if profiles::is_valid_id(profile_id) { Ok(profile_id) } else { Err(format!("Ungültige Profil-ID {profile_id:?}")) }
}

fn args<'a>(base: &[&'a str], keychain: &'a Option<String>) -> Vec<&'a str> {
    let mut v = base.to_vec();
    if let Some(k) = keychain {
        v.push(k);
    }
    v
}

/// Stores (or replaces) the folder's token. `label` is what Keychain Access shows.
pub fn store(profile_id: &str, label: &str, token: &str) -> Result<(), String> {
    forge::validate_token(token)?;
    // `find-generic-password -w` prints anything else as hex.
    if !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Token enthält ungültige Zeichen".into());
    }
    let acct = account(profile_id)?;
    if label.chars().any(|c| matches!(c, '"' | '\\') || c.is_control()) {
        return Err("Ungültige Bezeichnung für den Schlüsselbund".into());
    }
    let mut hex: String = token.bytes().map(|b| format!("{b:02x}")).collect();
    let mut line = format!("add-generic-password -U -s {SERVICE} -a {acct} -l \"{label}\" -X {hex}");
    forge::wipe(&mut hex);
    if let Some(k) = keychain_override() {
        line.push_str(&format!(" \"{}\"", k.replace(['"', '\\'], "")));
    }
    line.push('\n');
    let out = proc::run(Path::new(SECURITY), &["-i"], Some(line.as_bytes()), Duration::from_secs(20));
    forge::wipe(&mut line);
    let out = out?;
    if !out.success() {
        return Err(format!(
            "Token ließ sich nicht im Schlüsselbund speichern{}{}",
            forge::DETAILS,
            forge::redact(&out.combined(), token)
        ));
    }
    Ok(())
}

/// The folder's token, `None` if it has none.
pub fn read(profile_id: &str) -> Result<Option<String>, String> {
    let acct = account(profile_id)?;
    let k = keychain_override();
    let mut out = proc::run(Path::new(SECURITY), &args(&["find-generic-password", "-s", SERVICE, "-a", acct, "-w"], &k), None, Duration::from_secs(20))?;
    match out.code {
        Some(0) if !out.timed_out => {
            let token = out.stdout.trim().to_string();
            forge::wipe(&mut out.stdout);
            Ok((!token.is_empty()).then_some(token))
        }
        // errSecItemNotFound
        Some(44) => Ok(None),
        _ => Err(format!("Schlüsselbund lesen ist fehlgeschlagen: {}", out.stderr.trim())),
    }
}

/// The folder has a token (without reading it).
pub fn exists(profile_id: &str) -> Result<bool, String> {
    let acct = account(profile_id)?;
    let k = keychain_override();
    let out = proc::run(Path::new(SECURITY), &args(&["find-generic-password", "-s", SERVICE, "-a", acct], &k), None, Duration::from_secs(20))?;
    match out.code {
        Some(0) if !out.timed_out => Ok(true),
        Some(44) => Ok(false),
        _ => Err(format!("Schlüsselbund lesen ist fehlgeschlagen: {}", out.stderr.trim())),
    }
}

/// Deletes the folder's token. `false` if there was none.
pub fn delete(profile_id: &str) -> Result<bool, String> {
    let acct = account(profile_id)?;
    let k = keychain_override();
    let out = proc::run(Path::new(SECURITY), &args(&["delete-generic-password", "-s", SERVICE, "-a", acct], &k), None, Duration::from_secs(20))?;
    match out.code {
        Some(0) if !out.timed_out => Ok(true),
        Some(44) => Ok(false),
        _ => Err(format!("Token im Schlüsselbund löschen ist fehlgeschlagen: {}", out.stderr.trim())),
    }
}

/// Environment that hands a folder's token to gh: `GH_TOKEN` for github.com
/// (and GHE.com), `GH_ENTERPRISE_TOKEN` plus `GH_HOST` for GitHub Enterprise Server.
pub fn gh_env(host: &str, token: &str) -> proc::Env {
    let t = Some(std::ffi::OsString::from(token));
    if is_github_cloud(host) {
        vec![("GH_TOKEN", t)]
    } else {
        vec![("GH_ENTERPRISE_TOKEN", t), ("GH_HOST", Some(host.into()))]
    }
}

pub fn is_github_cloud(host: &str) -> bool {
    host == "github.com" || host.ends_with(".ghe.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_per_host_kind() {
        assert_eq!(gh_env("github.com", "t")[0].0, "GH_TOKEN");
        assert_eq!(gh_env("acme.ghe.com", "t")[0].0, "GH_TOKEN");
        let e = gh_env("git.example.org", "t");
        assert_eq!(e.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["GH_ENTERPRISE_TOKEN", "GH_HOST"]);
    }

    #[test]
    fn refuses_bad_ids() {
        assert!(read("../x").is_err());
        assert!(store("a b", "x", "tok").is_err());
        assert!(store("abc", "x\"y", "tok").is_err());
    }
}
