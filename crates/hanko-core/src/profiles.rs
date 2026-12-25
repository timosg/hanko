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

/// For folders and identity files. They only ever end up quoted in a git config file (`"` and `\`
/// would need escaping there) and in `folders.tsv`, never in a shell command, so unlike in
/// [`is_safe_path`] spaces and harmless punctuation are fine. Not globs (`*`, `?`, `[`), which
/// `gitdir:` would expand, and nothing git would cut off at the end of a line.
/// macOS keeps some names decomposed (`ü` as `u` and a mark), so marks are letters here, too.
pub fn is_safe_dir(s: &str) -> bool {
    !s.ends_with(' ')
        && (s.starts_with("~/") || s.starts_with('/'))
        && s.chars().all(|c| c.is_alphanumeric() || is_mark(c) || matches!(c, '/' | '.' | '_' | '-' | '+' | '@' | '~' | ' ' | '(' | ')' | '&' | '\'' | ','))
}

/// Marks of decomposed letters: accents and dots, and the two of Japanese kana.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{3099}' | '\u{309a}')
}

/// A valid short name made from a folder's name: `Meine Projekte` becomes `Meine-Projekte`.
/// `None` if nothing usable is left. A decomposed letter gives the same as the letter in one piece.
pub fn short_name(folder: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = folder.chars().peekable();
    while let Some(c) = chars.next() {
        let mut marks = String::new();
        while c.is_ascii_alphanumeric() && let Some(m) = chars.next_if(|m| ('\u{300}'..='\u{36f}').contains(m)) {
            marks.push(m);
        }
        let c = match (c, marks.as_str()) {
            (c, "") => c,
            ('a', "\u{308}") => 'ä',
            ('o', "\u{308}") => 'ö',
            ('u', "\u{308}") => 'ü',
            ('A', "\u{308}") => 'Ä',
            ('O', "\u{308}") => 'Ö',
            ('U', "\u{308}") => 'Ü',
            // As `é` in one piece: not a letter for the short name.
            _ => '-',
        };
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            c if c.is_ascii_alphanumeric() || matches!(c, '_' | '.') => out.push(c),
            _ if out.is_empty() || out.ends_with('-') => {}
            _ => out.push('-'),
        }
    }
    // Only ASCII in here, so any byte is a character boundary.
    let start = out.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let name = start[..start.len().min(64)].trim_end_matches('-');
    (!name.is_empty()).then(|| name.to_string())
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
        Err(format!("Invalid host name: {host:?}"))
    }
}

pub fn validate_identity(name: &str, email: &str) -> Result<(String, String), String> {
    let name = name.trim();
    if name.is_empty() || has_control(name) {
        return Err("The Git name is missing or contains control characters".into());
    }
    let e = email.trim();
    // Read from a file that is not UTF-8 (see `proc`): would be written back broken.
    if name.contains('\u{fffd}') || e.contains('\u{fffd}') {
        return Err("The Git name or email contains unreadable characters\nThe Git configuration there is not saved as UTF-8. Please enter them again.".into());
    }
    let email_ok = e.contains('@')
        && !e.starts_with('@')
        && !e.ends_with('@')
        && !e.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'));
    if !email_ok {
        return Err("The Git email is not valid".into());
    }
    Ok((name.to_string(), e.to_string()))
}

fn normalize_dir(dir: &str, home: &Path) -> Result<String, String> {
    let mut dir = paths::as_on_disk(&paths::tidy_with(dir.trim(), home), home);
    if !dir.ends_with('/') {
        dir.push('/');
    }
    if !is_safe_dir(&dir) || dir == "~/" || dir == "/" {
        return Err("Folder: must be an absolute path or ~/…, and cannot contain quotes, backslashes or any of * ? [ ] # ; $".into());
    }
    Ok(dir)
}

/// Validates and normalises a profile in place.
pub fn normalize(mut p: Profile, home: &Path) -> Result<Profile, String> {
    if !p.id.is_empty() && !is_valid_id(&p.id) {
        return Err(format!("Invalid profile ID {:?}", p.id));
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
        return Err("Short name: only letters (a-z), digits, '-', '_' and '.', starting with a letter or digit".into());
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
                return Err("SSH key: must be an absolute path or ~/…, without spaces or special characters".into());
            }
            Some(k)
        }
    };

    p.config_file = match p.config_file.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(f) => {
            let f = paths::tidy_with(f, home);
            if !is_safe_dir(&f) || f.ends_with('/') || f == "~/.gitconfig" {
                return Err("Identity file: must be an absolute path or ~/…, without special characters".into());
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
                None => return Err(format!("The {} server is missing", forge.label())),
            }
        }
    };

    Ok(p)
}

/// Version of the format of profiles.json. Raise it with every change that an older hanko would
/// not understand, or would lose when it saves the file: it then refuses the file instead.
/// - 1: just the list of folders, without a version (up to hanko 0.4)
/// - 2: `{ "version": 2, "folders": [...] }`
const FORMAT: u64 = 2;

#[derive(Serialize)]
struct StoreFile<'a> {
    version: u64,
    folders: &'a [Profile],
}

fn parse_store(text: &str) -> Result<Vec<Profile>, String> {
    let invalid = |e: &dyn std::fmt::Display| format!("profiles.json is not valid: {e}");
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| invalid(&e))?;
    let folders = match value {
        serde_json::Value::Array(_) => value,
        serde_json::Value::Object(mut file) => {
            // Before anything else in it is read: the rest may look different by then.
            let version = file.get("version").and_then(serde_json::Value::as_u64).ok_or_else(|| invalid(&"it has no version"))?;
            if version > FORMAT {
                return Err(format!(
                    "profiles.json was written by a newer hanko (format {version}, this one knows up to {FORMAT})\nPlease update with `hanko upgrade`. Nothing was changed."
                ));
            }
            file.remove("folders").ok_or_else(|| invalid(&"it has no folders"))?
        }
        _ => return Err(invalid(&"neither a list nor an object")),
    };
    serde_json::from_value(folders).map_err(|e| invalid(&e))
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
                let mut profiles = parse_store(&s)?;
                // Migrate v1 profiles that only had `gitlabHost`.
                for p in &mut profiles {
                    if p.forge.is_none() && p.forge_host.is_some() {
                        p.forge = Some(Forge::Gitlab);
                    }
                }
                Ok(profiles)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
            Err(e) => Err(format!("Could not read profiles.json: {e}")),
        }
    }

    pub fn save_all(&self, profiles: &[Profile]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&StoreFile { version: FORMAT, folders: profiles }).map_err(|e| e.to_string())?;
        crate::fsutil::write_atomic(&self.path, format!("{json}\n").as_bytes())
    }

    pub fn get(&self, id: &str) -> Result<Profile, String> {
        self.load()?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("Folder {id} not found"))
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
            return Err(format!("There is already a folder with the short name {:?}", o.name));
        }
        // Also the same folder written differently (`~/x/` and a symlinked `/private/…/x/`).
        let same = |a: &str, b: &str| a == b || paths::real_dir(a, home).is_some_and(|r| paths::real_dir(b, home) == Some(r));
        if let Some(o) = all.iter().find(|o| o.id != p.id && o.directories().any(|a| p.directories().any(|b| same(a, b)))) {
            return Err(match o.linked.iter().find(|a| p.directories().any(|b| same(a, b))) {
                Some(d) => format!("{d} is already linked to “{}”\nUnlink it first: hanko unlink {}", o.name, paths::shell_arg(d)),
                None => format!("hanko already manages this folder as {:?}", o.name),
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
            .ok_or_else(|| format!("Folder {id} not found"))?;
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
            Profile { directory: "~/code/a\\b/".into(), ..sample() },
            Profile { directory: "~/code/a\tb/".into(), ..sample() },
            Profile { config_file: Some("~/a #b".into()), ..sample() },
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
    fn folders_may_contain_spaces() {
        let home = Path::new("/Users/me");
        let p = Profile { directory: "/Users/me/Meine Projekte/R&D (alt)".into(), config_file: Some("~/My Config/work".into()), linked: vec!["~/it's/".into()], ..sample() };
        let p = normalize(p, home).unwrap();
        assert_eq!((p.directory.as_str(), p.config_file.as_deref()), ("~/Meine Projekte/R&D (alt)/", Some("~/My Config/work")));
        assert_eq!(p.linked, ["~/it's/"]);
    }

    #[test]
    fn short_names_come_from_the_folder() {
        for (folder, name) in [("work", "work"), ("Meine Projekte", "Meine-Projekte"), ("R&D (alt)", "R-D-alt"), ("Büro", "Buero"), (".dotfiles", "dotfiles"), ("a - b", "a-b")] {
            assert_eq!(short_name(folder).as_deref(), Some(name));
            assert!(normalize(Profile { name: name.into(), ..sample() }, Path::new("/Users/me")).is_ok());
        }
        // Decomposed, as macOS keeps some names: the same as in one piece.
        for (decomposed, composed) in [("Bu\u{308}ro", "Büro"), ("A\u{308}rzte", "Ärzte"), ("Cafe\u{301} x", "Café x"), ("u\u{308}\u{301}x", "ǘx")] {
            assert_eq!(short_name(decomposed), short_name(composed), "{composed}");
        }
        assert_eq!(short_name("仕事"), None);
        assert_eq!(short_name(&"a".repeat(80)).unwrap().len(), 64);
    }

    /// The list without a version from hanko 0.4 is read and gets one with the next change.
    /// A file from a newer hanko is refused and stays as it is.
    #[test]
    fn store_format_has_a_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.json");
        let home = Path::new("/Users/me");
        fs::write(&path, r#"[{"id":"1","name":"u","directory":"~/u/","gitUserName":"U","gitUserEmail":"u@x.de"}]"#).unwrap();
        let store = ProfileStore::new(path.clone());
        assert_eq!(store.load().unwrap().len(), 1);
        store.upsert(sample(), home).unwrap();
        let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((json["version"].as_u64(), json["folders"].as_array().unwrap().len()), (Some(FORMAT), 2));
        assert_eq!(store.load().unwrap().len(), 2);

        let newer = r#"{"version":99,"folders":{"something":"else"}}"#;
        fs::write(&path, newer).unwrap();
        assert!(store.load().unwrap_err().contains("newer hanko"));
        assert!(store.upsert(sample(), home).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), newer);
        for broken in ["{}", r#"{"version":2}"#, "3", r#"{"version":"2","folders":[]}"#] {
            fs::write(&path, broken).unwrap();
            assert!(store.load().unwrap_err().contains("not valid"), "{broken}");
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
