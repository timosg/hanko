//! Reading the user's native git configuration: the global identity and
//! every `include` / `includeIf` rule in `~/.gitconfig` (inside and outside
//! the app's block), together with the identity each rule points to.
//!
//! Writes outside the managed block happen only through `git config --file`
//! (git's own writer) and only after a backup; see `gitconfig.rs`.

use crate::gitconfig::{is_begin, is_end};
use crate::profiles::{self, Profile};
use crate::{paths, proc};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One `[include]` / `[includeIf "<condition>"]` section as written in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRule {
    /// Empty for a plain `[include]`.
    pub condition: String,
    pub paths: Vec<String>,
    /// Inside the app's marker block.
    pub managed: bool,
    /// 1-based line of the section header.
    pub line: usize,
}

pub(crate) fn unquote(value: &str) -> String {
    let mut out = String::new();
    let mut in_quotes = false;
    let mut chars = value.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => in_quotes = !in_quotes,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(o) => out.push(o),
                None => {}
            },
            '#' | ';' if !in_quotes => break,
            _ => out.push(c),
        }
    }
    out.trim_end().to_string()
}

/// `[includeIf "gitdir:~/x/"]` -> Some(("includeif", Some("gitdir:~/x/"))).
pub(crate) fn parse_header(line: &str) -> Option<(String, Option<String>)> {
    let inner = line.trim().strip_prefix('[')?;
    let end = inner.rfind(']')?;
    let inner = &inner[..end];
    match inner.find('"') {
        None => Some((inner.trim().to_ascii_lowercase(), None)),
        Some(q) => {
            let name = inner[..q].trim().to_ascii_lowercase();
            let rest = inner[q + 1..].strip_suffix('"')?;
            Some((name, Some(rest.replace("\\\"", "\"").replace("\\\\", "\\"))))
        }
    }
}

/// Minimal parser for the parts of a git config file this app cares about.
pub fn parse_rules(content: &str) -> Vec<RawRule> {
    let mut rules: Vec<RawRule> = vec![];
    let mut in_block = false;
    let mut current: Option<usize> = None;
    for (idx, raw) in content.lines().enumerate() {
        let line = raw.trim();
        if is_begin(line) {
            in_block = true;
            continue;
        }
        if is_end(line) {
            in_block = false;
            current = None;
            continue;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            current = match parse_header(line) {
                Some((name, sub)) if name == "include" && sub.is_none() || name == "includeif" && sub.is_some() => {
                    rules.push(RawRule { condition: sub.unwrap_or_default(), paths: vec![], managed: in_block, line: idx + 1 });
                    Some(rules.len() - 1)
                }
                _ => None,
            };
            continue;
        }
        if let (Some(i), Some((key, value))) = (current, line.split_once('='))
            && key.trim().eq_ignore_ascii_case("path") {
                rules[i].paths.push(unquote(value));
            }
    }
    rules
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub name: Option<String>,
    pub email: Option<String>,
    /// `-i <key>` from `core.sshCommand`.
    pub ssh_key: Option<String>,
    pub ssh_command: Option<String>,
    pub signing_key: Option<String>,
}

pub fn ssh_key_from_command(cmd: &str) -> Option<String> {
    let mut it = cmd.split_whitespace();
    while let Some(tok) = it.next() {
        if tok == "-i" {
            return it.next().map(|s| s.trim_matches(['"', '\'']).to_string());
        }
        if let Some(rest) = tok.strip_prefix("-i").filter(|r| !r.is_empty() && !r.starts_with('-')) {
            return Some(rest.trim_matches(['"', '\'']).to_string());
        }
    }
    None
}

/// All keys of one config file (without following its includes), via
/// `git config --file <f> --list -z`. Keys are lower-cased by git.
pub fn read_file_values(file: &Path) -> Result<HashMap<String, String>, String> {
    let git = paths::resolve_bin("git")?;
    let f = file.to_string_lossy();
    let out = proc::run(&git, &["config", "--file", &f, "--list", "-z"], None, Duration::from_secs(10))?;
    if !out.success() {
        return Err(format!("{} lesen: {}", file.display(), out.combined()));
    }
    let mut map = HashMap::new();
    for entry in out.stdout.split('\0').filter(|e| !e.is_empty()) {
        let (k, v) = entry.split_once('\n').unwrap_or((entry, ""));
        map.insert(k.to_string(), v.to_string());
    }
    Ok(map)
}

pub fn identity_of(values: &HashMap<String, String>) -> Identity {
    let get = |k: &str| values.get(k).cloned().filter(|v| !v.is_empty());
    let ssh_command = get("core.sshcommand");
    Identity {
        name: get("user.name"),
        email: get("user.email"),
        ssh_key: ssh_command.as_deref().and_then(ssh_key_from_command),
        ssh_command,
        signing_key: get("user.signingkey"),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    /// The condition as written (`gitdir:…`, `hasconfig:…`, …); empty for `[include]`.
    pub condition: String,
    /// `gitdir`, `gitdir/i`, `onbranch`, `hasconfig`, `include` or `other`.
    pub kind: String,
    /// For `gitdir` rules: the directory, contracted to `~/…`.
    pub directory: Option<String>,
    pub path: String,
    /// The included file, resolved and contracted to `~/…`.
    pub file: String,
    pub exists: bool,
    pub managed: bool,
    pub line: usize,
    /// App profile this rule belongs to (managed) or collides with (native).
    pub profile_id: Option<String>,
    pub identity: Option<Identity>,
    pub adoptable: bool,
    /// Folder of a later rule that replaces this one's e-mail (git: the last match wins).
    pub overridden_by: Option<String>,
    /// Why it cannot be adopted, conflicts, …
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitOverview {
    pub gitconfig: String,
    pub global: Identity,
    pub rules: Vec<Rule>,
}

pub fn kind_of(condition: &str) -> &'static str {
    if condition.is_empty() {
        "include"
    } else if condition.starts_with("gitdir:") {
        "gitdir"
    } else if condition.starts_with("gitdir/i:") {
        "gitdir/i"
    } else if condition.starts_with("onbranch:") {
        "onbranch"
    } else if condition.starts_with("hasconfig:") {
        "hasconfig"
    } else {
        "other"
    }
}

/// Resolves an include path the way git does: `~/` against HOME, relative
/// paths against the directory of the including file (`~`).
pub fn resolve_include(path: &str, home: &Path) -> PathBuf {
    if path.starts_with('~') {
        paths::expand_tilde_with(path, home).unwrap_or_else(|_| PathBuf::from(path))
    } else if path.starts_with('/') {
        PathBuf::from(path)
    } else {
        home.join(path)
    }
}

/// The folder of a `gitdir:` / `gitdir/i:` rule without wildcards, as `~/…` where possible.
/// Unlike [`plain_gitdir`] also for folders hanko cannot manage (spaces, …).
pub fn rule_dir(condition: &str, home: &Path) -> Option<String> {
    let dir = condition.strip_prefix("gitdir:").or_else(|| condition.strip_prefix("gitdir/i:"))?;
    (dir.ends_with('/') && !dir.contains(['*', '?', '['])).then(|| paths::contract_tilde_with(dir, home))
}

/// The file sets something hanko manages: name, e-mail or SSH command.
pub fn sets_identity(file: &Path) -> bool {
    file.is_file() && read_file_values(file).is_ok_and(|v| {
        let i = identity_of(&v);
        i.name.is_some() || i.email.is_some() || i.ssh_command.is_some()
    })
}

/// The directory of a `gitdir:` rule if it is a plain folder the app can
/// manage (no globs, trailing `/`), contracted to `~/…`.
fn plain_gitdir(condition: &str, home: &Path) -> Option<String> {
    let pattern = condition.strip_prefix("gitdir:")?;
    if pattern.contains(['*', '?', '[']) || !pattern.ends_with('/') {
        return None;
    }
    let dir = paths::contract_tilde_with(pattern, home);
    profiles::is_safe_path(&dir).then_some(dir).filter(|d| d != "~/" && d != "/")
}

/// No key, or a plain absolute / `~/` key path hanko can store and write back as it is.
fn ssh_key_supported(i: &Identity, home: &Path) -> bool {
    let Some(key) = &i.ssh_key else { return true };
    let quoted = i.ssh_command.as_deref().is_some_and(|c| c.contains(['"', '\'', '\\']));
    let k = paths::tidy_with(key, home);
    !quoted && profiles::is_safe_path(&k) && !k.ends_with('/')
}

fn overlaps(a: &str, b: &str) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

pub fn build_overview(content: &str, home: &Path, profiles: &[Profile]) -> GitOverview {
    let raw = parse_rules(content);
    let mut rules = vec![];
    for r in &raw {
        let kind = kind_of(&r.condition);
        let directory = if kind == "gitdir" {
            r.condition
                .strip_prefix("gitdir:")
                .map(|d| paths::contract_tilde_with(d, home))
        } else {
            None
        };
        let duplicates = raw.iter().filter(|o| !o.managed && o.condition == r.condition).count();
        for path in &r.paths {
            let resolved = resolve_include(path, home);
            let file = paths::contract_tilde_with(&resolved.to_string_lossy(), home);
            let exists = resolved.is_file();
            let identity = exists.then(|| read_file_values(&resolved).ok()).flatten().map(|v| identity_of(&v));
            let mut notes = vec![];
            let profile_id = if r.managed {
                profiles
                    .iter()
                    .find(|p| p.directories().any(|d| Some(d) == directory.as_ref()) && p.include_path() == *path)
                    .map(|p| p.id.clone())
            } else {
                directory.as_ref().and_then(|d| profiles.iter().find(|p| p.directories().any(|x| x == d))).map(|p| p.id.clone())
            };
            if !r.managed
                && let Some(d) = &directory {
                    for (p, dir) in profiles.iter().flat_map(|p| p.directories().map(move |dir| (p, dir))).filter(|(_, dir)| overlaps(dir, d)) {
                        let block_wins = raw.iter().any(|o| o.managed && o.line > r.line);
                        notes.push(if dir == d && block_wins {
                            format!("Gleicher Ordner wie Profil „{}“; der App-Block steht weiter unten und gewinnt", p.name)
                        } else {
                            format!("Überschneidet sich mit Profil „{}“ ({dir})", p.name)
                        });
                    }
                }
            let plain = plain_gitdir(&r.condition, home);
            // The key must survive `profiles::normalize`, or adopting would fail (or rewrite it).
            let key_ok = identity.as_ref().is_none_or(|i| ssh_key_supported(i, home));
            let adoptable = !r.managed
                && plain.is_some()
                && exists
                && r.paths.len() == 1
                && duplicates == 1
                && profile_id.is_none()
                && profiles::is_safe_path(&file)
                && key_ok
                && identity.as_ref().is_some_and(|i| i.email.is_some());
            if !r.managed && !adoptable {
                if kind != "gitdir" {
                    notes.push("Wird nur angezeigt: die App verwaltet nur gitdir-Regeln".into());
                } else if plain.is_none() {
                    notes.push("Wird nur angezeigt: Muster mit Platzhaltern oder ohne abschließendes /".into());
                } else if !exists {
                    notes.push("Die eingebundene Datei existiert nicht".into());
                } else if r.paths.len() > 1 || duplicates > 1 {
                    notes.push("Mehrere Einträge für dieselbe Bedingung; bitte von Hand zusammenführen".into());
                } else if identity.as_ref().is_some_and(|i| i.email.is_none()) {
                    notes.push("Die Datei setzt keine user.email".into());
                } else if !profiles::is_safe_path(&file) {
                    notes.push("Dateipfad mit Leer- oder Sonderzeichen wird nicht unterstützt".into());
                } else if !key_ok {
                    notes.push("Der SSH-Key in core.sshCommand muss ein absoluter Pfad oder ~/… ohne Anführungszeichen, Variablen und Sonderzeichen sein".into());
                }
            }
            rules.push(Rule {
                condition: r.condition.clone(),
                kind: kind.to_string(),
                directory: directory.clone(),
                path: path.clone(),
                file,
                exists,
                managed: r.managed,
                line: r.line,
                profile_id,
                identity,
                adoptable,
                overridden_by: None,
                notes,
            });
        }
    }
    // Editing a file shared by several rules affects all of them.
    // Linked folders share theirs on purpose.
    let files: Vec<(String, usize, Option<String>)> = rules.iter().map(|r| (r.file.clone(), r.line, r.profile_id.clone().filter(|_| r.managed))).collect();
    for r in &mut rules {
        let others = files.iter().filter(|(f, l, p)| *f == r.file && *l != r.line && !(r.managed && p.is_some() && *p == r.profile_id)).count();
        if others > 0 && r.kind == "gitdir" {
            r.notes.push(format!("{} wird auch von {others} weiteren Regel(n) eingebunden", r.file));
        }
    }
    let emails: Vec<Option<(String, usize)>> = rules
        .iter()
        .map(|r| {
            r.identity.as_ref()?.email.as_ref()?;
            Some((rule_dir(&r.condition, home)?, r.line))
        })
        .collect();
    for (r, own) in rules.iter_mut().zip(&emails) {
        let Some((dir, line)) = own else { continue };
        r.overridden_by = emails.iter().flatten().rfind(|(d, l)| l > line && dir.starts_with(d.as_str())).map(|(d, _)| d.clone());
        if let Some(by) = r.overridden_by.as_ref().filter(|by| *by != dir) {
            r.notes.push(format!("Gilt gerade nicht: Die Regel für {by} steht weiter unten in ~/.gitconfig, Git nimmt deren Identität"));
        }
    }
    GitOverview { gitconfig: "~/.gitconfig".into(), global: Identity::default(), rules }
}

fn file_stem_name(file: &str) -> String {
    let base = file.rsplit('/').next().unwrap_or(file);
    let base = base.strip_prefix(".gitconfig-").or_else(|| base.strip_prefix(".gitconfig_")).unwrap_or(base);
    let cleaned: String = base
        .trim_start_matches('.')
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .collect();
    let cleaned = cleaned.trim_matches(['-', '.', '_']).to_string();
    if cleaned.is_empty() { "profil".into() } else { cleaned }
}

/// A profile prefilled from an adoptable native rule.
pub fn profile_from_rule(rule: &Rule, global: &Identity, existing: &[Profile]) -> Result<Profile, String> {
    if !rule.adoptable {
        return Err(format!("Die Regel {:?} kann nicht übernommen werden", rule.condition));
    }
    let identity = rule.identity.clone().unwrap_or_default();
    let base = file_stem_name(&rule.file);
    let mut name = base.clone();
    let mut n = 2;
    while existing.iter().any(|p| p.name.eq_ignore_ascii_case(&name)) {
        name = format!("{base}-{n}");
        n += 1;
    }
    let email = identity.email.ok_or("Die Datei setzt keine user.email")?;
    let forge = email.ends_with("users.noreply.github.com").then_some(crate::forge::Forge::Github);
    Ok(Profile {
        id: String::new(),
        name,
        directory: rule.directory.clone().ok_or("Kein Ordner")?,
        git_user_name: identity
            .name
            .or_else(|| global.name.clone())
            .ok_or("Weder die Datei noch ~/.gitconfig setzen user.name")?,
        git_user_email: email,
        ssh_key_path: identity.ssh_key,
        forge,
        forge_host: forge.and_then(|f| f.default_host()).map(str::to_string),
        config_file: Some(rule.file.clone()),
        linked: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[user]
	name = Global
	email = global@example.org
[includeIf "hasconfig:remote.*.url:git@github.com:*/**"]
	path = /home/me/.config/git/github

[includeIf "gitdir:/home/me/code/u/"]
	path = /home/me/.config/git/u ; comment
[IncludeIf "gitdir:~/code/glob/**"]
	path = "~/.config/git/glob"
[include]
	path = extra.inc
# >>> git-identity-manager >>>
[includeIf "gitdir:~/code/m/"]
    path = ~/.gitconfig-m
# <<< git-identity-manager <<<
"#;

    #[test]
    fn parses_rules() {
        let r = parse_rules(SAMPLE);
        assert_eq!(r.len(), 5);
        assert_eq!(r[0].condition, "hasconfig:remote.*.url:git@github.com:*/**");
        assert_eq!(r[1].paths, vec!["/home/me/.config/git/u"]);
        assert_eq!(r[1].line, 7);
        assert_eq!(r[2].paths, vec!["~/.config/git/glob"]);
        assert_eq!(r[3].condition, "");
        assert!(!r[3].managed);
        assert!(r[4].managed);
        assert_eq!(r[4].paths, vec!["~/.gitconfig-m"]);
    }

    #[test]
    fn ssh_key_parsing() {
        assert_eq!(ssh_key_from_command("ssh -i ~/.ssh/id_x -o IdentitiesOnly=yes").as_deref(), Some("~/.ssh/id_x"));
        assert_eq!(ssh_key_from_command("ssh -i\"/k\"").as_deref(), Some("/k"));
        assert_eq!(ssh_key_from_command("ssh -o IdentitiesOnly=yes"), None);
    }

    #[test]
    fn overview_and_adoption() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        std::fs::create_dir_all(home.join(".config/git")).unwrap();
        std::fs::write(
            home.join(".config/git/u"),
            "[user]\n\temail = u@example.org\n[core]\n\tsshCommand = ssh -i ~/.ssh/id_u -o IdentitiesOnly=yes\n",
        )
        .unwrap();
        let content = format!(
            "[includeIf \"gitdir:{h}/code/u/\"]\n\tpath = {h}/.config/git/u\n[includeIf \"onbranch:main\"]\n\tpath = x\n",
            h = home.display()
        );
        let o = build_overview(&content, home, &[]);
        assert_eq!(o.rules.len(), 2);
        let u = &o.rules[0];
        assert_eq!(u.directory.as_deref(), Some("~/code/u/"));
        assert_eq!(u.file, "~/.config/git/u");
        assert!(u.adoptable, "{:?}", u.notes);
        assert!(!o.rules[1].adoptable);

        let global = Identity { name: Some("Global".into()), ..Default::default() };
        let p = profile_from_rule(u, &global, &[]).unwrap();
        assert_eq!(p.name, "u");
        assert_eq!(p.git_user_name, "Global");
        assert_eq!(p.ssh_key_path.as_deref(), Some("~/.ssh/id_u"));
        assert_eq!(p.config_file.as_deref(), Some("~/.config/git/u"));

        // Once a profile owns the folder, the native rule is a conflict, not adoptable.
        let o = build_overview(&content, home, &[Profile { id: "1".into(), ..p }]);
        assert!(!o.rules[0].adoptable);
        assert_eq!(o.rules[0].profile_id.as_deref(), Some("1"));
        assert!(!o.rules[0].notes.is_empty());
    }

    #[test]
    fn unsupported_ssh_keys_are_not_adoptable() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let mut content = String::new();
        for (n, cmd) in ["ssh -i $HOME/.ssh/k", "ssh -i \\\"/x/my key\\\"", "ssh -i id_rel", "ssh -i /x/.ssh/k -o ProxyJump=b"].iter().enumerate() {
            std::fs::write(home.join(format!("f{n}")), format!("[user]\n\temail = a@b.c\n[core]\n\tsshCommand = {cmd}\n")).unwrap();
            content += &format!("[includeIf \"gitdir:~/c{n}/\"]\n\tpath = ~/f{n}\n");
        }
        let o = build_overview(&content, home, &[]);
        let adoptable: Vec<bool> = o.rules.iter().map(|r| r.adoptable).collect();
        assert_eq!(adoptable, [false, false, false, true], "{:?}", o.rules.iter().map(|r| &r.notes).collect::<Vec<_>>());
    }

    #[test]
    fn stem_names() {
        assert_eq!(file_stem_name("~/.gitconfig-work"), "work");
        assert_eq!(file_stem_name("~/.config/git/firma"), "firma");
        assert_eq!(file_stem_name("~/x/my file"), "my-file");
    }
}

#[cfg(test)]
mod real {
    /// Read-only look at the real ~/.gitconfig: `cargo test native::real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn print_real_overview() {
        let home = crate::paths::home_dir().unwrap();
        let content = std::fs::read_to_string(home.join(".gitconfig")).unwrap();
        for r in super::build_overview(&content, &home, &[]).rules {
            println!("{:<10} {:<45} -> {:<24} adoptable={} email={:?} notes={:?}", r.kind, r.condition, r.file, r.adoptable, r.identity.and_then(|i| i.email), r.notes);
        }
        for s in crate::glab::status_all(&crate::forge::Cfg::Global).unwrap().into_iter().chain(crate::gh::status_all(&crate::forge::Cfg::Global).unwrap()) {
            println!("{:?} {} auth={} user={:?}", s.forge, s.host, s.authenticated, s.user);
        }
    }
}
