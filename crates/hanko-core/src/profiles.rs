//! Profile model, validation and the JSON store (no secrets in here).

use crate::forge::Forge;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// Always stored with a trailing `/`, below `$HOME` as `~/...`.
    pub directory: String,
    pub git_user_name: String,
    pub git_user_email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_key_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forge: Option<Forge>,
    /// `gitlabHost` is the field name of the first version (GitLab only).
    #[serde(default, alias = "gitlabHost", skip_serializing_if = "Option::is_none")]
    pub forge_host: Option<String>,
    /// Existing identity file adopted from a native rule (e.g.
    /// `~/.config/git/work`). The app only edits `user.name`, `user.email`
    /// and `core.sshCommand` in it. `None`: `~/.gitconfig-<name>`, fully
    /// written by the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_file: Option<String>,
    /// More folders with the same identity and login, somewhere else on disk (e.g. a mate
    /// companion below `~/.mate`). Same form as `directory`. Never taken from a caller's profile,
    /// only `Hanko::link`, `unlink` and `sync_companions` set it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked: Vec<String>,
}

impl Profile {
    /// The identity file as written into the `includeIf` block.
    pub fn include_path(&self) -> String {
        self.config_file.clone().unwrap_or_else(|| format!("~/.gitconfig-{}", self.name))
    }

    /// `directory` and every linked folder.
    pub fn directories(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.directory).chain(&self.linked)
    }

    /// The folder's rules in hanko's block, as `(directory, path)`.
    pub fn entries(&self) -> Vec<(String, String)> {
        self.directories().map(|d| (d.clone(), self.include_path())).collect()
    }
}

fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

/// No quoting needed in git config values or shell commands: the SSH key
/// path ends up unquoted in `core.sshCommand`, which git runs through
/// `sh -c`. An allowlist, not a blocklist: `|`, `&`, `<`, `>`, `(`, `*`,
/// `?`, `[`, … would be shell syntax there (or globs in `gitdir:`).
pub fn is_safe_path(s: &str) -> bool {
    !s.is_empty()
        && (s.starts_with("~/") || s.starts_with('/'))
        && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | '@' | '~'))
}

/// Profile ids name directories and go into `folders.tsv`: a UUID, or
/// anything made of letters, digits and `-`.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn is_valid_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['-', '.'])
        && !host.ends_with(['-', '.'])
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

pub fn validate_host(host: &str) -> Result<String, String> {
    let h = host.trim().to_ascii_lowercase();
    if is_valid_host(&h) {
        Ok(h)
    } else {
        Err(format!("Ungültiger Hostname: {host:?}"))
    }
}

pub fn validate_identity(name: &str, email: &str) -> Result<(String, String), String> {
    let name = name.trim();
    if name.is_empty() || has_control(name) {
        return Err("Git-Name fehlt oder enthält Steuerzeichen".into());
    }
    let e = email.trim();
    // Read from a file that is not UTF-8 (see `proc`): would be written back broken.
    if name.contains('\u{fffd}') || e.contains('\u{fffd}') {
        return Err("Git-Name oder E-Mail enthält unlesbare Zeichen\nDie Git-Konfiguration ist dort nicht in UTF-8 gespeichert. Bitte neu eintragen.".into());
    }
    let email_ok = e.contains('@')
        && !e.starts_with('@')
        && !e.ends_with('@')
        && !e.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'));
    if !email_ok {
        return Err("Git-E-Mail ist ungültig".into());
    }
    Ok((name.to_string(), e.to_string()))
}

fn normalize_dir(dir: &str, home: &Path) -> Result<String, String> {
    let mut dir = paths::tidy_with(dir.trim(), home);
    if !dir.ends_with('/') {
        dir.push('/');
    }
    if !is_safe_path(&dir) || dir == "~/" || dir == "/" {
        return Err("Ordner: absoluter Pfad oder ~/…, ohne Leerzeichen und Sonderzeichen".into());
    }
    Ok(dir)
}

/// Validates and normalises a profile in place.
pub fn normalize(mut p: Profile, home: &Path) -> Result<Profile, String> {
    if !p.id.is_empty() && !is_valid_id(&p.id) {
        return Err(format!("Ungültige Profil-ID {:?}", p.id));
    }
    p.name = p.name.trim().to_string();
    let name_ok = !p.name.is_empty()
        && p.name.len() <= 64
        && p.name.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && p
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !name_ok {
        return Err("Name: nur Buchstaben, Ziffern, '-', '_' und '.' (beginnt mit Buchstabe/Ziffer)".into());
    }

    p.directory = normalize_dir(&p.directory, home)?;
    let mut linked: Vec<String> = vec![];
    for d in &p.linked {
        let d = normalize_dir(d, home)?;
        if d != p.directory && !linked.contains(&d) {
            linked.push(d);
        }
    }
    p.linked = linked;

    (p.git_user_name, p.git_user_email) = validate_identity(&p.git_user_name, &p.git_user_email)?;

    p.ssh_key_path = match p.ssh_key_path.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(k) => {
            let k = paths::tidy_with(k, home);
            if !is_safe_path(&k) || k.ends_with('/') {
                return Err("SSH-Key: absoluter Pfad oder ~/…, ohne Leerzeichen und Sonderzeichen".into());
            }
            Some(k)
        }
    };

    p.config_file = match p.config_file.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(f) => {
            let f = paths::tidy_with(f, home);
            if !is_safe_path(&f) || f.ends_with('/') || f == "~/.gitconfig" {
                return Err("Identitätsdatei: absoluter Pfad oder ~/…, ohne Leerzeichen und Sonderzeichen".into());
            }
            Some(f)
        }
    };

    p.forge_host = match p.forge {
        None => None,
        Some(forge) => {
            let host = p.forge_host.as_deref().map(str::trim).filter(|h| !h.is_empty());
            match host.or(forge.default_host()) {
                Some(h) => Some(validate_host(h)?),
                None => return Err(format!("{}-Host fehlt", forge.label())),
            }
        }
    };

    Ok(p)
}

pub struct ProfileStore {
    path: PathBuf,
}

impl ProfileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Result<Vec<Profile>, String> {
        match fs::read_to_string(&self.path) {
            Ok(s) if s.trim().is_empty() => Ok(vec![]),
            Ok(s) => {
                let mut profiles: Vec<Profile> =
                    serde_json::from_str(&s).map_err(|e| format!("profiles.json ist ungültig: {e}"))?;
                // Migrate v1 profiles that only had `gitlabHost`.
                for p in &mut profiles {
                    if p.forge.is_none() && p.forge_host.is_some() {
                        p.forge = Some(Forge::Gitlab);
                    }
                }
                Ok(profiles)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(format!("profiles.json lesen: {e}")),
        }
    }

    pub fn save_all(&self, profiles: &[Profile]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())?;
        crate::fsutil::write_atomic(&self.path, format!("{json}\n").as_bytes())
    }

    pub fn get(&self, id: &str) -> Result<Profile, String> {
        self.load()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("Profil {id} nicht gefunden"))
    }

    /// Inserts or updates. Returns the stored profile and, on rename, the
    /// previous version (so callers can clean up the old include file).
    pub fn upsert(&self, profile: Profile, home: &Path) -> Result<(Profile, Option<Profile>), String> {
        let mut p = normalize(profile, home)?;
        let mut all = self.load()?;
        if p.id.is_empty() {
            p.id = uuid::Uuid::new_v4().to_string();
        }
        if let Some(o) = all.iter().find(|o| o.id != p.id && o.name.eq_ignore_ascii_case(&p.name)) {
            return Err(format!("Es gibt schon ein Profil namens {:?}", o.name));
        }
        // Also the same folder written differently (`~/x/` and a symlinked `/private/…/x/`).
        let same = |a: &str, b: &str| a == b || paths::real_dir(a, home).is_some_and(|r| paths::real_dir(b, home) == Some(r));
        if let Some(o) = all.iter().find(|o| o.id != p.id && o.directories().any(|a| p.directories().any(|b| same(a, b)))) {
            return Err(match o.linked.iter().find(|a| p.directories().any(|b| same(a, b))) {
                Some(d) => format!("{d} gehört schon zusätzlich zu „{}“\nZuerst aufheben: hanko unlink {d}", o.name),
                None => format!("Der Ordner gehört schon zum Profil {:?}", o.name),
            });
        }
        let previous = match all.iter_mut().find(|o| o.id == p.id) {
            Some(existing) => Some(std::mem::replace(existing, p.clone())),
            None => {
                all.push(p.clone());
                None
            }
        };
        self.save_all(&all)?;
        Ok((p, previous))
    }

    pub fn remove(&self, id: &str) -> Result<Profile, String> {
        let mut all = self.load()?;
        let idx = all
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| format!("Profil {id} nicht gefunden"))?;
        let removed = all.remove(idx);
        self.save_all(&all)?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Profile {
        Profile {
            id: String::new(),
            name: "firma".into(),
            directory: "/Users/me/Documents/code/firma".into(),
            git_user_name: "Timo".into(),
            git_user_email: "t@example.org".into(),
            ssh_key_path: Some("/Users/me/.ssh/id_firma".into()),
            forge: Some(Forge::Gitlab),
            forge_host: Some(" Git.Example.org ".into()),
            config_file: None,
            linked: vec![],
        }
    }

    #[test]
    fn normalizes() {
        let p = normalize(sample(), Path::new("/Users/me")).unwrap();
        assert_eq!(p.directory, "~/Documents/code/firma/");
        assert_eq!(p.ssh_key_path.as_deref(), Some("~/.ssh/id_firma"));
        assert_eq!(p.forge_host.as_deref(), Some("git.example.org"));
        // `.`, `..` and `//` would end up in the `gitdir:` rule, which then never matches.
        let messy = normalize(Profile { directory: "/Users/me/code/./x//y/../firma".into(), ..sample() }, Path::new("/Users/me")).unwrap();
        assert_eq!(messy.directory, "~/code/x/firma/");
    }

    #[test]
    fn rejects_bad_input() {
        let home = Path::new("/Users/me");
        let bad = [
            Profile { name: "a b".into(), ..sample() },
            Profile { name: "../x".into(), ..sample() },
            Profile { directory: "relative/dir".into(), ..sample() },
            Profile { directory: "~/".into(), ..sample() },
            Profile { directory: "~/x\"]\n[core]".into(), ..sample() },
            Profile { git_user_name: "x\n[core]".into(), ..sample() },
            Profile { git_user_name: "M\u{fffd}ller".into(), ..sample() },
            Profile { git_user_email: "nope".into(), ..sample() },
            Profile { ssh_key_path: Some("~/.ssh/a b".into()), ..sample() },
            Profile { ssh_key_path: Some("~/.ssh/a;rm".into()), ..sample() },
            Profile { ssh_key_path: Some("~/.ssh/a#b".into()), ..sample() },
            Profile { ssh_key_path: Some("~/.ssh/k&/tmp/x".into()), ..sample() },
            Profile { ssh_key_path: Some("~/.ssh/k|id>/tmp/p".into()), ..sample() },
            Profile { ssh_key_path: Some("~/.ssh/k(x)".into()), ..sample() },
            Profile { directory: "~/code/*/".into(), ..sample() },
            Profile { linked: vec!["~/".into()], ..sample() },
            Profile { linked: vec!["~/x\"]\n[core]".into()], ..sample() },
            Profile { config_file: Some("~/x<y".into()), ..sample() },
            Profile { id: "x\tother".into(), ..sample() },
            Profile { id: "../x".into(), ..sample() },
            Profile { forge_host: Some("-oProxyCommand=x".into()), ..sample() },
            Profile { forge_host: Some("host/path".into()), ..sample() },
            Profile { forge_host: None, ..sample() },
        ];
        for p in bad {
            assert!(normalize(p.clone(), home).is_err(), "should reject {p:?}");
        }
    }

    #[test]
    fn forge_defaults_and_migration() {
        let home = Path::new("/Users/me");
        let gh = normalize(Profile { forge: Some(Forge::Github), forge_host: None, ..sample() }, home).unwrap();
        assert_eq!(gh.forge_host.as_deref(), Some("github.com"));
        let none = normalize(Profile { forge: None, ..sample() }, home).unwrap();
        assert_eq!(none.forge_host, None);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        fs::write(&path, r#"[{"id":"1","name":"u","directory":"~/u/","gitUserName":"U","gitUserEmail":"u@x.de","gitlabHost":"git.x.de"}]"#).unwrap();
        let p = &ProfileStore::new(path).load().unwrap()[0];
        assert_eq!(p.forge, Some(Forge::Gitlab));
        assert_eq!(p.forge_host.as_deref(), Some("git.x.de"));
        let json = serde_json::to_string(p).unwrap();
        assert!(json.contains(r#""forge":"gitlab""#) && json.contains(r#""forgeHost":"git.x.de""#), "{json}");
    }

    #[test]
    fn store_roundtrip_and_uniqueness() {
        let dir = tempfile::tempdir().unwrap();
        let store = ProfileStore::new(dir.path().join("sub/profiles.json"));
        let home = Path::new("/Users/me");
        let (p, prev) = store.upsert(sample(), home).unwrap();
        assert!(prev.is_none());
        assert!(!p.id.is_empty());
        assert!(store.upsert(sample(), home).is_err(), "duplicate name");
        let same_dir = Profile { name: "other".into(), directory: "/Users/me/Documents/./code//firma/".into(), ..sample() };
        assert!(store.upsert(same_dir, home).is_err(), "same folder, written differently");
        let other = |linked: &str| Profile { name: "other".into(), directory: "~/other".into(), linked: vec![linked.into()], ..sample() };
        assert!(store.upsert(other("~/Documents/code/firma"), home).is_err(), "linking another profile's folder");
        let (_, prev) = store
            .upsert(Profile { git_user_email: "new@example.org".into(), ..p.clone() }, home)
            .unwrap();
        assert_eq!(prev.unwrap().git_user_email, "t@example.org");
        assert_eq!(store.load().unwrap().len(), 1);
        store.remove(&p.id).unwrap();
        assert!(store.load().unwrap().is_empty());
    }
}
