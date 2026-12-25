//! Writing identity files and the managed `includeIf` block in
//! `~/.gitconfig`.
//!
//! The block is rewritten by the app itself; bytes outside it stay
//! identical. Outside the block the app only changes things on explicit
//! request (adopting a rule, editing the global identity), and then only via
//! `git config --file` (git's own writer). Every write of `~/.gitconfig`
//! or of an adopted native file is preceded by a timestamped backup.

use crate::{fsutil, native, proc};
use crate::profiles::{self, Profile};
use std::fs;
use std::path::{Path, PathBuf};

pub const BEGIN: &str = "# >>> hanko >>>";
pub const END: &str = "# <<< hanko <<<";
const HEADER: &str = "# Managed by hanko";
// Names from before the app was called hanko. Still recognised, so existing blocks and
// files keep working; the next write replaces them with the new names.
const LEGACY_BEGIN: &str = "# >>> git-identity-manager >>>";
const LEGACY_END: &str = "# <<< git-identity-manager <<<";
const LEGACY_HEADER: &str = "# Managed by git-identity-manager";

/// Start line of the managed block, under its current or its old name.
pub fn is_begin(line: &str) -> bool {
    line == BEGIN || line == LEGACY_BEGIN
}

/// End line of the managed block, under its current or its old name.
pub fn is_end(line: &str) -> bool {
    line == END || line == LEGACY_END
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn render_profile_config(p: &Profile) -> String {
    let mut s = format!(
        "{HEADER} (profile {:?}). Changes here are overwritten.\n[user]\n\tname = {}\n\temail = {}\n",
        p.name,
        quote(&p.git_user_name),
        quote(&p.git_user_email)
    );
    if let Some(key) = &p.ssh_key_path {
        s.push_str(&format!("[core]\n\tsshCommand = ssh -i {key} -o IdentitiesOnly=yes\n"));
    }
    s
}

/// One rule as hanko writes it. The path is quoted only if it needs to be.
fn render_rule(dir: &str, path: &str) -> String {
    let path = if profiles::is_safe_path(path) { path.to_string() } else { quote(path) };
    format!("[includeIf \"gitdir:{dir}\"]\n    path = {path}\n")
}

pub fn render_block(entries: &[(String, String)]) -> String {
    let mut sorted: Vec<_> = entries.to_vec();
    // More specific (longer) directories last, so they win on nested folders.
    sorted.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| a.0.cmp(&b.0)));
    let mut s = format!("{BEGIN}\n");
    for (dir, path) in &sorted {
        s.push_str(&render_rule(dir, path));
    }
    s.push_str(END);
    s.push('\n');
    s
}

/// Byte range `[start, end)` of the managed block (end includes the
/// trailing newline of the END line, if any).
fn find_block(content: &str) -> Result<Option<(usize, usize)>, String> {
    let mut offset = 0;
    let mut begin: Option<usize> = None;
    let mut found: Option<(usize, usize)> = None;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if is_begin(trimmed) {
            if begin.is_some() || found.is_some() {
                return Err("~/.gitconfig contains the hanko block more than once. Please clean it up by hand.".into());
            }
            begin = Some(offset);
        } else if is_end(trimmed) {
            let b = begin.take().ok_or("~/.gitconfig: end marker without a start marker")?;
            found = Some((b, offset + line.len()));
        }
        offset += line.len();
    }
    if begin.is_some() {
        return Err("~/.gitconfig: start marker without an end marker".into());
    }
    Ok(found)
}

/// Where a rule handed back to the user goes. git's last matching rule wins, so for nested
/// folders the side of the block matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Above,
    Below,
}

/// `update_block` plus a native `gitdir:` rule for `dir` outside the block, directly above or
/// below it. If the block disappears, the rule takes its place (without any block: the end).
pub fn release_in(content: &str, entries: &[(String, String)], dir: &str, path: &str, place: Place) -> Result<String, String> {
    // `update_block` never touches anything before the block, so this offset stays valid.
    let start = find_block(content)?.map(|(start, _)| start);
    let updated = update_block(content, entries)?;
    let at = match (find_block(&updated)?, place) {
        (Some((start, _)), Place::Above) => start,
        (Some((_, end)), Place::Below) => end,
        (None, _) => start.unwrap_or(updated.len()),
    };
    let (before, after) = updated.split_at(at);
    let newline = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
    Ok(format!("{before}{newline}{}{after}", render_rule(dir, path)))
}

/// Two `gitdir:` rules for nested folders in the wrong order: git takes the last matching
/// rule, so in `loser` the identity of the enclosing (or same) folder `winner` applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub loser: String,
    pub winner: String,
    /// The loser is in hanko's block (then the winner is the user's own rule).
    loser_managed: bool,
}

impl Conflict {
    fn message(&self) -> String {
        let (own, side) = if self.loser_managed { (&self.winner, "above") } else { (&self.loser, "below") };
        format!(
            "Your own rule for {own} in ~/.gitconfig conflicts with this\n\
             Git uses the last matching rule, so {} would get the identity of {}. \
             Please let hanko take over {own} first (`hanko adopt {}`), or move the rule {side} the hanko block by hand.",
            self.loser, self.winner, crate::paths::shell_arg(own)
        )
    }
}

/// hanko's whole footprint out of `~/.gitconfig`: adopted rules (`(dir, path)`)
/// go back above the block as the user's own, then the block disappears.
pub fn release_all_in(content: &str, entries: &[(String, String)], adopted: &[(String, String)]) -> Result<String, String> {
    let mut c = content.to_string();
    let mut remaining = entries.to_vec();
    // Same order as in the block: more specific folders last, so they still win.
    let mut adopted = adopted.to_vec();
    adopted.sort_by_key(|(dir, _)| dir.len());
    for (dir, path) in &adopted {
        remaining.retain(|(d, f)| !(d == dir && f == path));
        c = release_in(&c, &remaining, dir, path, Place::Above)?;
    }
    update_block(&c, &[])
}

/// Returns the new file content. Bytes outside the block stay identical;
/// the only exception is a missing final newline before a newly appended
/// block.
pub fn update_block(content: &str, entries: &[(String, String)]) -> Result<String, String> {
    let block = if entries.is_empty() { String::new() } else { render_block(entries) };
    match find_block(content)? {
        Some((start, end)) => {
            let mut block = block;
            // Keep the original "no trailing newline" state if the block was last.
            if end == content.len() && !content.ends_with('\n') && block.ends_with('\n') {
                block.pop();
            }
            Ok(format!("{}{}{}", &content[..start], block, &content[end..]))
        }
        None if block.is_empty() => Ok(content.to_string()),
        None => {
            let mut out = content.to_string();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&block);
            Ok(out)
        }
    }
}

/// Stands in for hanko's block while git edits the rest of the file. A section
/// header, so git never treats it as a comment belonging to the section above.
const BLOCK_PLACEHOLDER: &str = "[hanko-block-placeholder-7f3a9c]\n";

/// Replaces the managed block by [`BLOCK_PLACEHOLDER`]. Returns the masked
/// text and the block (`None` if there is none).
fn mask_block(content: &str) -> (String, Option<String>) {
    match find_block(content) {
        Ok(Some((start, end))) => {
            let mut block = content[start..end].to_string();
            // The placeholder is a whole line; remember a missing final newline.
            if !block.ends_with('\n') {
                block.push('\n');
            }
            (format!("{}{BLOCK_PLACEHOLDER}{}", &content[..start], &content[end..]), Some(block))
        }
        _ => (content.to_string(), None),
    }
}

/// Puts the block back where the placeholder is. Errors (and nothing gets
/// written) if git dropped or duplicated the placeholder.
fn unmask_block(edited: &str, block: Option<&str>) -> Result<String, String> {
    let Some(block) = block else { return Ok(edited.to_string()) };
    if edited.matches(BLOCK_PLACEHOLDER).count() != 1 {
        return Err("~/.gitconfig: the hanko block could not be kept while removing the rule. Nothing was changed.".into());
    }
    Ok(edited.replacen(BLOCK_PLACEHOLDER, block, 1))
}

/// A private scratch file (mode 0600) in the temp folder, deleted on drop.
struct ScratchFile(PathBuf);

impl ScratchFile {
    fn create(contents: &str) -> Result<Self, String> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        loop {
            let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("hanko-gitconfig-{}-{n}", std::process::id()));
            match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path) {
                Ok(mut f) => {
                    let scratch = ScratchFile(path);
                    f.write_all(contents.as_bytes()).map_err(|e| format!("Could not write the working copy of ~/.gitconfig: {e}"))?;
                    return Ok(scratch);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("Could not create the working copy of ~/.gitconfig: {e}")),
            }
        }
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub struct GitConfigPaths {
    pub home: PathBuf,
}

fn stamp() -> String {
    jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string()
}

/// Copies `file` to `<file>.bak-<timestamp>` (with `-n` on collision). For a
/// symlink the backup sits next to the link and holds the linked content.
pub fn backup_file(file: &Path) -> Result<PathBuf, String> {
    let s = stamp();
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut target = file.with_file_name(format!("{name}.bak-{s}"));
    let mut n = 1;
    while target.exists() {
        target = file.with_file_name(format!("{name}.bak-{s}-{n}"));
        n += 1;
    }
    fs::copy(file, &target).map_err(|e| format!("Could not create the backup {}: {e}", target.display()))?;
    Ok(target)
}

/// Sets (`Some`) or removes (`None`) keys with git's own config writer, so
/// everything else in the file (comments, other keys) stays as it is.
fn git_set(file: &Path, changes: &[(&str, Option<String>)]) -> Result<(), String> {
    let git = crate::paths::resolve_bin("git")?;
    let f = file.to_string_lossy();
    for (key, value) in changes {
        let out = match value {
            Some(v) => proc::run(&git, &["config", "--file", &f, key, v], None, proc::GIT_TIMEOUT)?,
            None => proc::run(&git, &["config", "--file", &f, "--unset-all", key], None, proc::GIT_TIMEOUT)?,
        };
        // Exit 5: key to unset did not exist.
        if !out.success() && !(value.is_none() && out.code == Some(5)) {
            return Err(format!("git config {key} in {}: {}", file.display(), out.combined()));
        }
    }
    Ok(())
}

impl GitConfigPaths {
    pub fn gitconfig(&self) -> PathBuf {
        self.home.join(".gitconfig")
    }

    fn gitconfig_target(&self) -> PathBuf {
        fsutil::resolve_target(&self.gitconfig())
    }

    pub fn identity_file(&self, p: &Profile) -> Result<PathBuf, String> {
        crate::paths::expand_tilde_with(&p.include_path(), &self.home)
    }

    /// `~/.gitconfig` contains hanko's marked block.
    pub fn has_block(&self) -> Result<bool, String> {
        Ok(find_block(&self.read_gitconfig()?.unwrap_or_default())?.is_some())
    }

    /// The file starts with hanko's header, i.e. hanko wrote all of it.
    pub fn is_managed_file(path: &Path) -> bool {
        fs::read_to_string(path).map(|s| s.starts_with(HEADER) || s.starts_with(LEGACY_HEADER)).unwrap_or(false)
    }

    pub fn read_gitconfig(&self) -> Result<Option<String>, String> {
        match fs::read_to_string(self.gitconfig_target()) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Could not read ~/.gitconfig: {e}")),
        }
    }

    /// `(directory, path)` of every rule currently in the managed block.
    pub fn block_entries(&self) -> Result<Vec<(String, String)>, String> {
        let content = self.read_gitconfig()?.unwrap_or_default();
        find_block(&content)?;
        Ok(native::parse_rules(&content)
            .into_iter()
            .filter(|r| r.managed)
            .filter_map(|r| {
                let dir = r.condition.strip_prefix("gitdir:")?.to_string();
                Some(r.paths.into_iter().map(move |p| (dir.clone(), p)))
            })
            .flatten()
            .collect())
    }

    /// Every pair of nested rules in the wrong order (see [`Conflict`]), except a rule in
    /// hanko's block replacing the user's own rule for the very same folder. Own rules that
    /// set no identity don't count: nothing in them gets overridden.
    fn conflicts_in(&self, content: &str) -> Vec<Conflict> {
        let rules: Vec<(String, native::RawRule)> =
            native::parse_rules(content).into_iter().filter_map(|r| Some((native::rule_dir(&r.condition, &self.home)?, r))).collect();
        let counts = |r: &native::RawRule| r.managed || r.paths.iter().any(|p| native::sets_identity(&native::resolve_include(p, &self.home)));
        let mut out = vec![];
        for (i, (loser, l)) in rules.iter().enumerate() {
            for (winner, w) in &rules[i + 1..] {
                if loser.starts_with(winner.as_str()) && !(loser == winner && w.managed) && counts(l) && counts(w) {
                    out.push(Conflict { loser: loser.clone(), winner: winner.clone(), loser_managed: l.managed });
                }
            }
        }
        out
    }

    pub fn conflicts(&self) -> Result<Vec<Conflict>, String> {
        Ok(self.conflicts_in(&self.read_gitconfig()?.unwrap_or_default()))
    }

    /// Conflicts in `new` that `known` does not have yet. Old ones are the user's (or an older
    /// version's) doing and must not block unrelated edits.
    fn new_conflicts(&self, new: &str, known: &[Conflict]) -> Vec<Conflict> {
        self.conflicts_in(new).into_iter().filter(|c| !known.iter().any(|k| k.loser == c.loser && k.winner == c.winner)).collect()
    }

    /// Errors if writing `entries` would silently switch the identity in a nested folder.
    /// Writes nothing.
    pub fn check_block(&self, entries: &[(String, String)], known: &[Conflict]) -> Result<(), String> {
        let new = update_block(&self.read_gitconfig()?.unwrap_or_default(), entries)?;
        self.new_conflicts(&new, known).first().map_or(Ok(()), |c| Err(c.message()))
    }

    pub fn is_applied_in(entries: &[(String, String)], p: &Profile) -> bool {
        entries.iter().any(|(d, f)| *d == p.directory && *f == p.include_path())
    }

    /// Writes the profile's identity. App-owned files are rendered in full;
    /// adopted native files only get `user.name`, `user.email` and
    /// `core.sshCommand` changed (with a backup, only if something differs).
    /// Returns the backup of a native file, if one was made.
    pub fn write_identity(&self, p: &Profile) -> Result<Option<PathBuf>, String> {
        let path = self.identity_file(p)?;
        if p.config_file.is_none() || Self::is_managed_file(&path) {
            if path.exists() && !Self::is_managed_file(&path) {
                return Err(format!(
                    "{} already exists and is not managed by hanko. Please rename or delete it.",
                    path.display()
                ));
            }
            fsutil::write_atomic(&path, render_profile_config(p).as_bytes())?;
            return Ok(None);
        }
        let target = fsutil::resolve_target(&path);
        let current = if target.exists() { native::identity_of(&native::read_file_values(&target)?) } else { Default::default() };
        let mut changes: Vec<(&str, Option<String>)> = vec![];
        if current.name.as_deref() != Some(p.git_user_name.as_str()) {
            changes.push(("user.name", Some(p.git_user_name.clone())));
        }
        if current.email.as_deref() != Some(p.git_user_email.as_str()) {
            changes.push(("user.email", Some(p.git_user_email.clone())));
        }
        // The stored key is normalised (`~/…`); the file may spell the same key differently.
        let same_key = |cur: &str| crate::paths::tidy_with(cur, &self.home) == *p.ssh_key_path.as_deref().unwrap_or_default();
        match (&p.ssh_key_path, &current.ssh_key) {
            (Some(_), Some(cur)) if same_key(cur) => {}
            // Another key: swap only the key, so options like `-p`, `-F` or `ProxyJump` stay.
            (Some(k), Some(cur)) if current.ssh_command.as_deref().is_some_and(|c| c.matches(cur.as_str()).count() == 1) => {
                let cmd = current.ssh_command.as_deref().unwrap_or_default().replacen(cur.as_str(), k, 1);
                changes.push(("core.sshCommand", Some(cmd)))
            }
            (Some(k), _) => {
                let cmd = with_ssh_key(current.ssh_command.as_deref().unwrap_or_default(), k).ok_or_else(|| {
                    format!(
                        "The SSH command in {} cannot be changed\nhanko cannot safely replace the key in it without losing your own options. Please edit core.sshCommand there yourself.",
                        path.display()
                    )
                })?;
                changes.push(("core.sshCommand", Some(cmd)))
            }
            // Drop only the key: a command that is nothing else goes, custom options stay.
            (None, Some(_)) => {
                let cmd = current.ssh_command.as_deref().unwrap_or_default();
                changes.push(("core.sshCommand", strip_ssh_key(cmd)))
            }
            _ => {}
        }
        if changes.is_empty() {
            return Ok(None);
        }
        let backup = if target.exists() { Some(backup_file(&target)?) } else { None };
        git_set(&target, &changes)?;
        Ok(backup)
    }

    /// Deletes `~/.gitconfig-<name>` if the app wrote it. Adopted native
    /// files are never deleted.
    pub fn remove_managed_file(&self, p: &Profile) -> Result<(), String> {
        let path = self.identity_file(p)?;
        if Self::is_managed_file(&path) {
            fs::remove_file(&path).map_err(|e| format!("Could not delete {}: {e}", path.display()))?;
        }
        Ok(())
    }

    /// Rewrites the managed block with exactly these entries. Returns the
    /// backup path if `~/.gitconfig` was changed.
    pub fn write_block(&self, entries: &[(String, String)]) -> Result<Option<PathBuf>, String> {
        let current = self.read_gitconfig()?;
        let old = current.clone().unwrap_or_default();
        let new = update_block(&old, entries)?;
        if current.is_some() && new == old || current.is_none() && entries.is_empty() {
            return Ok(None);
        }
        let backup = if current.is_some() { Some(self.backup()?) } else { None };
        fsutil::write_atomic(&self.gitconfig_target(), new.as_bytes())?;
        Ok(backup)
    }

    /// Like `write_block`, but also hands a folder back to the user: its
    /// rule goes back into the user's part of `~/.gitconfig`, right above
    /// the block, or right below it if an enclosing folder in the block would
    /// override it. One backup, one write.
    pub fn release_rule(&self, entries: &[(String, String)], dir: &str, path: &str) -> Result<Option<PathBuf>, String> {
        let current = self.read_gitconfig()?;
        let old = current.clone().unwrap_or_default();
        let known = self.conflicts_in(&old);
        let mut new = release_in(&old, entries, dir, path, Place::Above)?;
        if !self.new_conflicts(&new, &known).is_empty() {
            new = release_in(&old, entries, dir, path, Place::Below)?;
            // Enclosing and nested folders are both in the block: no single place is right.
            if let Some(c) = self.new_conflicts(&new, &known).first() {
                return Err(format!(
                    "{dir} cannot be removed yet\nYour own rule for it would override {}. Please remove {} from hanko first. Nothing was changed.",
                    c.loser, c.loser
                ));
            }
        }
        let backup = if current.is_some() { Some(self.backup()?) } else { None };
        fsutil::write_atomic(&self.gitconfig_target(), new.as_bytes())?;
        Ok(backup)
    }

    /// Removes hanko's block, handing adopted rules back first. One backup,
    /// one write; `None` if nothing changed.
    pub fn release_all(&self, adopted: &[(String, String)]) -> Result<Option<PathBuf>, String> {
        let Some(old) = self.read_gitconfig()? else { return Ok(None) };
        let new = release_all_in(&old, &self.block_entries()?, adopted)?;
        if new == old {
            return Ok(None);
        }
        let backup = self.backup()?;
        fsutil::write_atomic(&self.gitconfig_target(), new.as_bytes())?;
        Ok(Some(backup))
    }

    /// Removes a native `[includeIf "<condition>"]` section outside the
    /// block (after adopting it), using `git config --remove-section`.
    /// The caller makes the backup.
    ///
    /// git counts comment lines that follow a section as part of it and
    /// removes them too, which would take `# >>> hanko >>>` with it when the
    /// block sits right below the section. So git works on a copy in which
    /// the block is a one-line placeholder section (git stops at a section
    /// header); the block goes back in unchanged and the result is written
    /// atomically.
    pub fn remove_native_section(&self, condition: &str) -> Result<(), String> {
        let content = self.read_gitconfig()?.unwrap_or_default();
        let matches: Vec<_> = native::parse_rules(&content).into_iter().filter(|r| r.condition == condition).collect();
        if matches.len() != 1 || matches[0].managed {
            return Err(format!("There is not exactly one rule {condition:?} outside the hanko block"));
        }
        let target = self.gitconfig_target();
        let (masked, block) = mask_block(&content);
        let copy = ScratchFile::create(&masked)?;
        let git = crate::paths::resolve_bin("git")?;
        let section = format!("includeIf.{condition}");
        let out = proc::run(
            &git,
            &["config", "--file", &copy.0.to_string_lossy(), "--remove-section", &section],
            None,
            proc::GIT_TIMEOUT,
        )?;
        if !out.success() {
            return Err(format!("Could not remove the rule from ~/.gitconfig: {}", out.combined()));
        }
        let edited = fs::read_to_string(&copy.0).map_err(|e| format!("Could not read the working copy of ~/.gitconfig: {e}"))?;
        let new = unmask_block(&edited, block.as_deref())?;
        fsutil::write_atomic(&target, new.as_bytes())
    }

    /// Changes `[user]` in `~/.gitconfig` (the identity outside all rules).
    pub fn set_global_identity(&self, name: &str, email: &str) -> Result<Option<PathBuf>, String> {
        let target = self.gitconfig_target();
        let current = if target.exists() { native::identity_of(&native::read_file_values(&target)?) } else { Default::default() };
        let mut changes: Vec<(&str, Option<String>)> = vec![];
        if current.name.as_deref() != Some(name) {
            changes.push(("user.name", Some(name.to_string())));
        }
        if current.email.as_deref() != Some(email) {
            changes.push(("user.email", Some(email.to_string())));
        }
        if changes.is_empty() {
            return Ok(None);
        }
        let backup = if target.exists() { Some(self.backup()?) } else { None };
        git_set(&target, &changes)?;
        Ok(backup)
    }

    /// `~/.gitconfig.bak-<timestamp>` in the home folder.
    pub fn backup(&self) -> Result<PathBuf, String> {
        backup_file(&self.gitconfig())
    }
}

/// `cmd` with `key` instead of its own key, all other options kept. `None` if it is not a plain
/// `ssh` call, or if quotes make it unclear where the old key ends.
fn with_ssh_key(cmd: &str, key: &str) -> Option<String> {
    let mut rest = cmd.split_whitespace();
    let ssh = rest.next().unwrap_or("ssh");
    let quoted_key = cmd.split_whitespace().zip(cmd.split_whitespace().skip(1)).any(|(a, b)| a == "-i" && b.starts_with(['"', '\'']) || a.starts_with("-i\"") || a.starts_with("-i'"));
    if !(ssh == "ssh" || ssh.ends_with("/ssh")) || ssh.contains(['"', '\'', '=']) || quoted_key {
        return None;
    }
    let kept = strip_ssh_key(cmd).unwrap_or_default();
    let options: String = kept.split_whitespace().skip(1).map(|o| format!(" {o}")).collect();
    Some(format!("{ssh} -i {key} -o IdentitiesOnly=yes{options}"))
}

/// `core.sshCommand` without its `-i <key>` and `-o IdentitiesOnly=yes`.
/// `None` when nothing but `ssh` is left, so the setting can be removed.
fn strip_ssh_key(cmd: &str) -> Option<String> {
    let mut kept = vec![];
    let mut it = cmd.split_whitespace().peekable();
    while let Some(tok) = it.next() {
        match tok {
            "-i" => {
                it.next();
            }
            "-o" if it.peek().is_some_and(|o| o.eq_ignore_ascii_case("IdentitiesOnly=yes")) => {
                it.next();
            }
            t if t.strip_prefix("-i").is_some_and(|r| !r.is_empty() && !r.starts_with('-')) => {}
            t if t.strip_prefix("-o").is_some_and(|o| o.eq_ignore_ascii_case("IdentitiesOnly=yes")) => {}
            t => kept.push(t),
        }
    }
    (kept.len() > 1 || kept.first().is_some_and(|t| *t != "ssh")).then(|| kept.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(d: &str, n: &str) -> (String, String) {
        (d.into(), format!("~/.gitconfig-{n}"))
    }

    #[test]
    fn appends_block_and_keeps_rest() {
        let orig = "[user]\n\tname = X\n";
        let out = update_block(orig, &[entry("~/code/u/", "u")]).unwrap();
        assert!(out.starts_with(orig));
        assert_eq!(
            &out[orig.len()..],
            "# >>> hanko >>>\n[includeIf \"gitdir:~/code/u/\"]\n    path = ~/.gitconfig-u\n# <<< hanko <<<\n"
        );
    }

    #[test]
    fn replaces_block_in_the_middle_byte_identical() {
        let before = "[user]\n\tname = X\n\n";
        let after = "\n[alias]\n\tco = checkout\n";
        let orig = format!("{before}{}{after}", render_block(&[entry("~/a/", "a")]));
        let out = update_block(&orig, &[entry("~/a/", "a"), entry("~/b/", "b")]).unwrap();
        assert!(out.starts_with(before));
        assert!(out.ends_with(after));
        assert!(out.contains("gitdir:~/b/"));
        // Removing all entries removes the block, restoring the original bytes.
        assert_eq!(update_block(&out, &[]).unwrap(), format!("{before}{after}"));
    }

    #[test]
    fn roundtrip_restores_original() {
        for orig in ["", "[user]\n\tname = X\n", "[user]\n\tname = X", "a\r\nb\r\n"] {
            let added = update_block(orig, &[entry("~/x/", "x")]).unwrap();
            let removed = update_block(&added, &[]).unwrap();
            let expected = if !orig.is_empty() && !orig.ends_with('\n') {
                format!("{orig}\n")
            } else {
                orig.to_string()
            };
            assert_eq!(removed, expected, "orig={orig:?}");
        }
    }

    #[test]
    fn nested_dirs_more_specific_last() {
        let b = render_block(&[entry("~/code/u/sub/", "sub"), entry("~/code/u/", "u")]);
        assert!(b.find("~/code/u/\"").unwrap() < b.find("~/code/u/sub/").unwrap());
    }

    #[test]
    fn rejects_broken_markers() {
        assert!(update_block(&format!("{BEGIN}\nfoo\n"), &[]).is_err());
        assert!(update_block(&format!("{END}\n"), &[]).is_err());
        let two = format!("{0}{0}", render_block(&[entry("~/a/", "a")]));
        assert!(update_block(&two, &[]).is_err());
    }

    #[test]
    fn renders_profile() {
        let p = Profile {
            id: "1".into(),
            name: "u".into(),
            directory: "~/code/u/".into(),
            git_user_name: "Max \"M\" Muster".into(),
            git_user_email: "t@example.org".into(),
            ssh_key_path: Some("~/.ssh/id_u".into()),
            forge: None,
            forge_host: None,
            config_file: None,
            linked: vec![],
        };
        let s = render_profile_config(&p);
        assert!(s.contains("\tname = \"Max \\\"M\\\" Muster\"\n"));
        assert!(s.contains("\temail = \"t@example.org\"\n"));
        assert!(s.contains("sshCommand = ssh -i ~/.ssh/id_u -o IdentitiesOnly=yes\n"));
    }

    fn profile(name: &str, dir: &str, config_file: Option<&str>) -> Profile {
        Profile {
            id: "1".into(),
            name: name.into(),
            directory: dir.into(),
            git_user_name: "U".into(),
            git_user_email: "u@example.org".into(),
            ssh_key_path: None,
            forge: None,
            forge_host: None,
            config_file: config_file.map(str::to_string),
            linked: vec![],
        }
    }

    fn git(home: &Path, args: &[&str]) -> String {
        let git = crate::paths::resolve_bin("git").unwrap();
        let out = std::process::Command::new(git)
            .env("HOME", home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn write_block_with_backup_and_real_git() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        let original = "[user]\n\tname = Global\n\temail = global@example.org\n[alias]\n\tst = status\n";
        fs::write(home.join(".gitconfig"), original).unwrap();
        let g = GitConfigPaths { home: home.clone() };
        let p = profile("u", "~/code/u/", None);
        g.write_identity(&p).unwrap();
        let entries = vec![(p.directory.clone(), p.include_path())];
        let backup = g.write_block(&entries).unwrap().expect("backup");
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        assert!(fs::read_to_string(home.join(".gitconfig")).unwrap().starts_with(original));
        assert_eq!(g.block_entries().unwrap(), entries);
        assert!(GitConfigPaths::is_applied_in(&entries, &p));

        // Real git resolves the includeIf with `~/` against HOME.
        let repo = home.join("code/u/repo");
        let other = home.join("other/repo");
        for r in [&repo, &other] {
            fs::create_dir_all(r).unwrap();
            git(&home, &["init", "-q", &r.to_string_lossy()]);
        }
        assert_eq!(git(&home, &["-C", &repo.to_string_lossy(), "config", "user.email"]), "u@example.org");
        assert_eq!(git(&home, &["-C", &other.to_string_lossy(), "config", "user.email"]), "global@example.org");

        // Unchanged -> no rewrite, no extra backup.
        assert!(g.write_block(&entries).unwrap().is_none());

        // Removing restores the original bytes.
        g.remove_managed_file(&p).unwrap();
        assert!(!home.join(".gitconfig-u").exists());
        g.write_block(&[]).unwrap();
        assert_eq!(fs::read_to_string(home.join(".gitconfig")).unwrap(), original);
    }

    /// An adopted file keeps its own sshCommand: same key in another spelling is no change,
    /// a new key only replaces the key.
    #[test]
    fn adopted_ssh_command_keeps_its_options() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let file = home.join("work");
        let h = home.display();
        fs::write(&file, format!("[user]\n\tname = U\n\temail = u@example.org\n[core]\n\tsshCommand = ssh -i {h}/.ssh/id_work -o ProxyJump=bastion\n")).unwrap();
        let g = GitConfigPaths { home: home.to_path_buf() };
        let mut p = profile("work", "~/w/", Some("~/work"));
        p.ssh_key_path = Some("~/.ssh/id_work".into());
        assert_eq!(g.write_identity(&p).unwrap(), None, "same key, nothing written");
        p.ssh_key_path = Some("~/.ssh/id_new".into());
        g.write_identity(&p).unwrap().expect("backup");
        let cmd = native::identity_of(&native::read_file_values(&file).unwrap()).ssh_command.unwrap();
        assert_eq!(cmd, "ssh -i ~/.ssh/id_new -o ProxyJump=bastion");

        // Clearing the key keeps the other options.
        p.ssh_key_path = None;
        g.write_identity(&p).unwrap().expect("backup");
        let cmd = native::identity_of(&native::read_file_values(&file).unwrap()).ssh_command.unwrap();
        assert_eq!(cmd, "ssh -o ProxyJump=bastion");
    }

    #[test]
    fn strip_ssh_key_keeps_only_custom_options() {
        assert_eq!(strip_ssh_key("ssh -i ~/.ssh/k -o IdentitiesOnly=yes"), None);
        assert_eq!(strip_ssh_key("ssh -i~/.ssh/k"), None);
        assert_eq!(strip_ssh_key("ssh -i ~/.ssh/k -p 2222 -oIdentitiesOnly=yes").as_deref(), Some("ssh -p 2222"));
        assert_eq!(strip_ssh_key("ssh -F ~/.ssh/cfg -i ~/.ssh/k").as_deref(), Some("ssh -F ~/.ssh/cfg"));
    }

    #[test]
    fn with_ssh_key_keeps_the_users_options() {
        let with = |cmd: &str| with_ssh_key(cmd, "~/k");
        assert_eq!(with("").as_deref(), Some("ssh -i ~/k -o IdentitiesOnly=yes"));
        assert_eq!(with("ssh -p 22 -o StrictHostKeyChecking=yes").as_deref(), Some("ssh -i ~/k -o IdentitiesOnly=yes -p 22 -o StrictHostKeyChecking=yes"));
        assert_eq!(with("/usr/bin/ssh -i a -F a.cfg").as_deref(), Some("/usr/bin/ssh -i ~/k -o IdentitiesOnly=yes -F a.cfg"));
        for unclear in ["my-wrapper -x", "A=1 ssh -p 22", "ssh -i \"a b\" -p 22", "ssh -p 22 -i'a b'"] {
            assert_eq!(with(unclear), None, "{unclear}");
        }
    }

    #[test]
    fn refuses_to_overwrite_foreign_profile_file() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join(".gitconfig-u"), "[user]\n\tname = mine\n").unwrap();
        let g = GitConfigPaths { home: tmp.path().to_path_buf() };
        assert!(g.write_identity(&profile("u", "~/u/", None)).is_err());
    }

    #[test]
    fn release_all_removes_block_and_keeps_adopted_rules() {
        let content = format!(
            "[user]\n    name = A\n{BEGIN}\n[includeIf \"gitdir:~/a/\"]\n    path = ~/.gitconfig-a\n[includeIf \"gitdir:~/k/\"]\n    path = ~/.config/git/k\n{END}\n[alias]\n    st = status\n"
        );
        let entries = [("~/a/".to_string(), "~/.gitconfig-a".to_string()), ("~/k/".to_string(), "~/.config/git/k".to_string())];
        let out = release_all_in(&content, &entries, &[("~/k/".into(), "~/.config/git/k".into())]).unwrap();
        assert_eq!(out, "[user]\n    name = A\n[includeIf \"gitdir:~/k/\"]\n    path = ~/.config/git/k\n[alias]\n    st = status\n");
        // Nothing adopted: only the block goes.
        let out = release_all_in(&content, &entries, &[]).unwrap();
        assert_eq!(out, "[user]\n    name = A\n[alias]\n    st = status\n");
    }

    #[test]
    fn release_puts_rule_back_above_the_block() {
        let content = format!(
            "[user]\n    name = A\n{BEGIN}\n[includeIf \"gitdir:~/a/\"]\n    path = ~/.gitconfig-a\n[includeIf \"gitdir:~/k/\"]\n    path = ~/.config/git/k\n{END}\n"
        );
        let out = release_in(&content, &[("~/a/".into(), "~/.gitconfig-a".into())], "~/k/", "~/.config/git/k", Place::Above).unwrap();
        let native_at = out.find("[includeIf \"gitdir:~/k/\"]").unwrap();
        assert!(native_at < out.find(BEGIN).unwrap(), "{out}");
        assert_eq!(out.matches("gitdir:~/k/").count(), 1, "{out}");
        let rules = native::parse_rules(&out);
        assert!(rules.iter().any(|r| r.condition == "gitdir:~/k/" && !r.managed), "{out}");
        // Last folder in the block: the block disappears, the rule stays.
        let out = release_in(&content, &[], "~/k/", "~/.config/git/k", Place::Above).unwrap();
        assert!(!out.contains(BEGIN), "{out}");
        assert!(out.ends_with("[includeIf \"gitdir:~/k/\"]\n    path = ~/.config/git/k\n"), "{out}");
    }

    #[test]
    fn adopt_native_rule_and_edit_native_file() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        fs::create_dir_all(home.join(".config/git")).unwrap();
        let native_file = "# my work identity\n[user]\n\tname = U\n\temail = old@example.org\n\tsigningkey = ~/.ssh/k.pub\n[gpg]\n\tformat = ssh\n";
        fs::write(home.join(".config/git/w"), native_file).unwrap();
        let cfg = format!(
            "[user]\n\temail = global@example.org\n\n[includeIf \"gitdir:{h}/code/w/\"]\n\tpath = {h}/.config/git/w\n\n[alias]\n\tst = status\n",
            h = home.display()
        );
        fs::write(home.join(".gitconfig"), &cfg).unwrap();
        let g = GitConfigPaths { home: home.clone() };

        let condition = format!("gitdir:{}/code/w/", home.display());
        g.backup().unwrap();
        g.remove_native_section(&condition).unwrap();
        let after = fs::read_to_string(home.join(".gitconfig")).unwrap();
        assert!(!after.contains("includeIf"), "{after}");
        assert!(after.contains("[alias]") && after.contains("global@example.org"));

        let mut p = profile("w", "~/code/w/", Some("~/.config/git/w"));
        p.git_user_email = "old@example.org".into();
        // Nothing differs -> no write, no backup.
        assert!(g.write_identity(&p).unwrap().is_none());
        g.write_block(&[(p.directory.clone(), p.include_path())]).unwrap();

        p.git_user_email = "new@example.org".into();
        p.ssh_key_path = Some("~/.ssh/id_w".into());
        let backup = g.write_identity(&p).unwrap().expect("backup of native file");
        assert_eq!(fs::read_to_string(backup).unwrap(), native_file);
        let edited = fs::read_to_string(home.join(".config/git/w")).unwrap();
        assert!(edited.contains("# my work identity") && edited.contains("signingkey") && edited.contains("[gpg]"), "{edited}");
        assert!(edited.contains("new@example.org") && edited.contains("ssh -i ~/.ssh/id_w -o IdentitiesOnly=yes"));

        let repo = home.join("code/w/r");
        fs::create_dir_all(&repo).unwrap();
        git(&home, &["init", "-q", &repo.to_string_lossy()]);
        assert_eq!(git(&home, &["-C", &repo.to_string_lossy(), "config", "user.email"]), "new@example.org");

        // Deleting the profile never deletes the native file.
        g.remove_managed_file(&p).unwrap();
        assert!(home.join(".config/git/w").exists());

        // Global identity edit keeps the rest of the file.
        let b = g.set_global_identity("G", "g@example.org").unwrap();
        assert!(b.is_some());
        let s = fs::read_to_string(home.join(".gitconfig")).unwrap();
        assert!(s.contains("g@example.org") && s.contains("[alias]") && s.contains(BEGIN));
        assert!(g.set_global_identity("G", "g@example.org").unwrap().is_none());
    }

    /// git removes comments that follow a section together with it; the
    /// block's start marker directly below the adopted rule must survive.
    #[test]
    fn removing_a_rule_right_above_the_block_keeps_the_block() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        let block = format!("{BEGIN}\n[includeIf \"gitdir:~/e/\"]\n    path = ~/.config/git/e\n{END}\n");
        let cfg = format!(
            "[user]\n\tname = U\n\n[includeIf \"gitdir:{h}/u/\"]\n\tpath = {h}/.config/git/u\n\n[includeIf \"gitdir:{h}/g/\"]\n\tpath = {h}/.config/git/g\n{block}",
            h = home.display()
        );
        fs::write(home.join(".gitconfig"), &cfg).unwrap();
        let g = GitConfigPaths { home: home.clone() };

        g.remove_native_section(&format!("gitdir:{}/g/", home.display())).unwrap();
        let after = fs::read_to_string(home.join(".gitconfig")).unwrap();
        assert!(!after.contains("/g/"), "{after}");
        assert!(after.contains("/u/") && after.ends_with(&block), "{after}");
        assert!(g.has_block().unwrap());
        assert!(!after.contains("placeholder"), "{after}");

        // No block at all: plain removal.
        fs::write(home.join(".gitconfig"), "[includeIf \"gitdir:~/x/\"]\n\tpath = ~/x\n# note\n").unwrap();
        g.remove_native_section("gitdir:~/x/").unwrap();
        assert!(!fs::read_to_string(home.join(".gitconfig")).unwrap().contains("includeIf"));
    }

    #[test]
    fn unmask_refuses_a_lost_placeholder() {
        let (masked, block) = mask_block(&format!("[a]\n{BEGIN}\n{END}\n"));
        assert_eq!(masked, format!("[a]\n{BLOCK_PLACEHOLDER}"));
        assert!(unmask_block("[a]\n", block.as_deref()).is_err());
        assert_eq!(unmask_block(&masked, block.as_deref()).unwrap(), format!("[a]\n{BEGIN}\n{END}\n"));
    }

    #[test]
    fn legacy_block_is_recognised_and_renamed_on_write() {
        let old = "[user]\n\tname = G\n# >>> git-identity-manager >>>\n[includeIf \"gitdir:~/code/u/\"]\n    path = ~/.gitconfig-u\n# <<< git-identity-manager <<<\n[alias]\n\tst = status\n";
        // Same entries: nothing changes in meaning, but the markers get the new name in place.
        let entries = vec![("~/code/u/".to_string(), "~/.gitconfig-u".to_string())];
        let new = update_block(old, &entries).unwrap();
        assert_eq!(
            new,
            "[user]\n\tname = G\n# >>> hanko >>>\n[includeIf \"gitdir:~/code/u/\"]\n    path = ~/.gitconfig-u\n# <<< hanko <<<\n[alias]\n\tst = status\n"
        );
        // A file with both an old and a new block is ambiguous and refused.
        assert!(update_block(&format!("{new}{old}"), &entries).is_err());
    }

    #[test]
    fn legacy_header_still_counts_as_managed() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join(".gitconfig-u");
        fs::write(&f, "# Managed by git-identity-manager (profile \"u\"). Changes here are overwritten.\n[user]\n").unwrap();
        assert!(GitConfigPaths::is_managed_file(&f));
        fs::write(&f, "[user]\n\tname = mine\n").unwrap();
        assert!(!GitConfigPaths::is_managed_file(&f));
    }
}
