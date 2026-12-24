//! [`Hanko`]: every operation the CLI and the desktop app offer, on one data folder.
//!
//! Writes to profiles.json, `~/.gitconfig` and the glab/gh folder configs run under an
//! exclusive lock on `<data folder>/.lock`, so the app and any number of `hanko` processes
//! never write at the same time.

use crate::cliscope::{self, CliScope};
use crate::forge::{self, Cfg, Forge};
use crate::gitconfig::{Conflict, GitConfigPaths};
use crate::profiles::{self, Profile, ProfileStore};
use crate::{checks, fsutil, gh, keychain, native, paths, proc, ssh, uninstall};
use serde::Serialize;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    #[serde(flatten)]
    pub profile: Profile,
    /// The folder's rule is in hanko's block in `~/.gitconfig`.
    pub applied: bool,
    pub profile_file: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub profile_file: String,
    /// Backup of `~/.gitconfig`, if it changed.
    pub backup: Option<String>,
    /// Backup of an adopted native identity file, if it changed.
    pub file_backup: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    #[serde(flatten)]
    pub profile: ProfileView,
    /// Something on the side went wrong, e.g. the old login could not be removed.
    pub warning: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    /// The folder went back to the user's own rule in `~/.gitconfig`.
    pub restored: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptResult {
    pub profile: ProfileView,
    pub backup: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderLogin {
    #[serde(flatten)]
    pub result: forge::LoginResult,
    /// Global logins for this server that were removed first, e.g. "timosg@github.com".
    pub removed_global: Vec<String>,
}

/// The identity commits get in one place (see [`Hanko::identity_at`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityAt {
    /// `folder` (hanko), `handmade` (the user's own rule), `repo` (set in the repo itself) or `global`.
    pub source: &'static str,
    /// Short name of hanko's folder, or folder/condition of the user's own rule.
    pub folder: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub ssh_key: Option<String>,
}

pub struct Hanko {
    /// `~/Library/Application Support/io.github.timosg.hanko` (see [`paths::data_dir`]).
    pub data_dir: PathBuf,
    pub home: PathBuf,
    pub(crate) store: ProfileStore,
    pub(crate) scope: CliScope,
}

impl Hanko {
    /// With the data folder from [`paths::data_dir`].
    pub fn open() -> Result<Self, String> {
        Self::at(paths::data_dir()?)
    }

    pub fn at(data_dir: PathBuf) -> Result<Self, String> {
        let home = paths::home_dir()?;
        Ok(Self {
            store: ProfileStore::new(data_dir.join("profiles.json")),
            scope: CliScope { base: data_dir.clone(), home: home.clone() },
            data_dir,
            home,
        })
    }

    /// Keeps the wrappers' view of the folders, the real glab/gh binaries and the `hanko`
    /// command in the wrapper folder current. Cheap; the app runs it on every start.
    pub fn refresh(&self) -> Result<(), String> {
        self.locked(|| {
            self.scope.write_map(&self.store.load()?)?;
            if self.scope.status().installed {
                self.scope.write_wrappers()?;
            }
            Ok(())
        })
    }

    fn git(&self) -> GitConfigPaths {
        GitConfigPaths { home: self.home.clone() }
    }

    /// Runs `f` while holding the exclusive lock on the data folder. Not reentrant: calling a
    /// public method of [`Hanko`] in `f` that locks as well (most do) would hang forever.
    pub(crate) fn locked<T>(&self, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        fs::create_dir_all(&self.data_dir).map_err(|e| format!("{} anlegen: {e}", self.data_dir.display()))?;
        let path = self.data_dir.join(".lock");
        let file = File::options().create(true).truncate(false).write(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.lock().map_err(|e| format!("{} sperren: {e}", path.display()))?;
        let out = f();
        let _ = file.unlock();
        out
    }

    fn tilde(&self, p: Option<PathBuf>) -> Option<String> {
        p.map(|b| paths::contract_tilde_with(&b.to_string_lossy(), &self.home))
    }

    fn view(entries: &[(String, String)], p: Profile) -> ProfileView {
        ProfileView { applied: GitConfigPaths::is_applied_in(entries, &p), profile_file: p.include_path(), profile: p }
    }

    /* ---------- folders ---------- */

    pub fn profiles(&self) -> Result<Vec<ProfileView>, String> {
        self.locked(|| {
            let entries = self.git().block_entries()?;
            Ok(self.store.load()?.into_iter().map(|p| Self::view(&entries, p)).collect())
        })
    }

    pub fn profile(&self, id: &str) -> Result<Profile, String> {
        self.locked(|| self.store.get(id))
    }

    /// A folder by id, short name or directory (`~/code/x`, `./x`, `.`).
    pub fn find(&self, query: &str) -> Result<Profile, String> {
        let all = self.locked(|| self.store.load())?;
        if let Some(p) = all.iter().find(|p| p.id == query || p.name == query) {
            return Ok(p.clone());
        }
        if let Some(dir) = self.normalize_dir(Path::new(query)) {
            let is = |d: &String| self.normalize_dir(Path::new(d)).as_ref() == Some(&dir);
            if let Some(p) = all.iter().find(|p| is(&p.directory)) {
                return Ok(p.clone());
            }
            // Never stands for the whole folder: `hanko rm <companion>` would remove that.
            if let Some(p) = all.iter().find(|p| p.linked.iter().any(is)) {
                return Err(format!(
                    "{query} gehört nur zusätzlich zu „{0}“\nZuordnung aufheben: hanko unlink {query}\nDen ganzen Ordner meinst du mit „{0}“.",
                    p.name
                ));
            }
        }
        let names: Vec<&str> = all.iter().map(|p| p.name.as_str()).collect();
        Err(if names.is_empty() {
            format!("Kein Ordner „{query}“: hanko verwaltet noch keinen Ordner")
        } else {
            format!("Kein Ordner „{query}“. Bekannt sind: {}", names.join(", "))
        })
    }

    /// The managed folder that contains `path` (the most specific one), if any.
    pub fn folder_for(&self, path: &Path) -> Result<Option<ProfileView>, String> {
        Ok(self.folders_for(path)?.into_iter().next())
    }

    /// Every managed folder that contains `path`, the most specific first. In a worktree the
    /// main repo counts, as for git and the glab/gh wrappers, unless it is in no folder.
    pub fn folders_for(&self, path: &Path) -> Result<Vec<ProfileView>, String> {
        let Some(here) = self.normalize_dir(path) else { return Ok(vec![]) };
        let views = self.profiles()?;
        if let Some(git_dir) = self.git_dir(&here) {
            let root = if git_dir.ends_with(".git") { git_dir.parent().unwrap_or(&git_dir) } else { &git_dir };
            let found = if here.starts_with(root) { vec![] } else { self.containing(&views, &git_dir) };
            if !found.is_empty() {
                return Ok(found);
            }
        }
        Ok(self.containing(&views, &here))
    }

    /// The folders `target` (a real path) lies in, linked ones included, the most specific first.
    pub(crate) fn containing(&self, views: &[ProfileView], target: &Path) -> Vec<ProfileView> {
        let mut found: Vec<(usize, ProfileView)> = views
            .iter()
            .filter_map(|v| {
                let len = v.profile.directories().filter_map(|d| self.normalize_dir(Path::new(d))).filter(|d| target.starts_with(d)).map(|d| d.as_os_str().len()).max()?;
                Some((len, v.clone()))
            })
            .collect();
        found.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        found.into_iter().map(|(_, v)| v).collect()
    }

    /// `path` is `dir` or inside it. Both may use `~`, relative parts or symlinks.
    pub fn is_within(&self, path: &Path, dir: &str) -> bool {
        matches!((self.normalize_dir(path), self.normalize_dir(Path::new(dir))), (Some(p), Some(d)) if p.starts_with(&d))
    }

    /// `a` and `b` name the same folder.
    pub fn is_same_dir(&self, a: &Path, b: &str) -> bool {
        matches!((self.normalize_dir(a), self.normalize_dir(Path::new(b))), (Some(x), Some(y)) if x == y)
    }

    pub(crate) fn normalize_dir(&self, path: &Path) -> Option<PathBuf> {
        paths::real_dir(&path.to_string_lossy(), &self.home)
    }

    /// Creates (`id` empty) or updates a folder. An applied folder stays in sync with its edits;
    /// a new one is not applied yet (see [`Hanko::apply`]). If the applied folder cannot be
    /// updated in `~/.gitconfig`, nothing changes.
    pub fn save_profile(&self, mut profile: Profile) -> Result<SaveResult, String> {
        self.locked(|| {
            // The adopted identity file is only ever set by `adopt_rule`, never by a caller:
            // otherwise anyone could point git's writer at an arbitrary file (`~/.ssh/config`, …).
            // Linked folders likewise: the window's form does not know them.
            let old = Some(&profile.id).filter(|id| !id.is_empty()).and_then(|id| self.store.get(id).ok());
            (profile.config_file, profile.linked) = old.map(|o| (o.config_file, o.linked)).unwrap_or_default();
            self.save_locked(profile)
        })
    }

    /// Stores `profile` as it is and brings an applied folder up to date. Under the lock.
    /// The keychain entry of a GitHub token does not say which server it is for. So before the
    /// folder moves to another one, the token is gone: if hanko is interrupted, the folder is
    /// signed out, and the old token never goes to the new server.
    pub(crate) fn save_locked(&self, profile: Profile) -> Result<SaveResult, String> {
        let Some((prev, mut token)) = self.withdraw_token(&profile)? else { return self.save_moved(profile) };
        let result = self.save_moved(profile);
        // Back only if the folder is still at the old server.
        let stayed = result.is_err() && self.store.get(&prev.id).is_ok_and(|p| (p.forge, &p.forge_host) == (prev.forge, &prev.forge_host));
        let host = prev.forge_host.as_deref().unwrap_or_default();
        let back = if stayed { keychain::store(&prev.id, &format!("hanko: GitHub-Token für {} ({host})", prev.name), &token) } else { Ok(()) };
        forge::wipe(&mut token);
        match (result, back) {
            (Err(e), Err(_)) => Err(with_note(&e, "Das GitHub-Token des Ordners ließ sich dabei nicht wiederherstellen. Bitte neu anmelden.")),
            (r, _) => r,
        }
    }

    /// Takes the folder's GitHub token out of the keychain if `new` is on another server.
    fn withdraw_token(&self, new: &Profile) -> Result<Option<(Profile, String)>, String> {
        let Ok(prev) = self.store.get(&new.id) else { return Ok(None) };
        let draft = profiles::normalize(new.clone(), &self.home)?;
        if prev.forge != Some(Forge::Github) || (prev.forge, &prev.forge_host) == (draft.forge, &draft.forge_host) {
            return Ok(None);
        }
        let refuse = |e: String| {
            format!("Das bisherige GitHub-Token ließ sich nicht löschen\nEs würde sonst an den neuen Server gehen. Der Ordner bleibt beim bisherigen Server.{}{e}", forge::DETAILS)
        };
        let Some(mut token) = keychain::read(&prev.id).map_err(refuse)? else { return Ok(None) };
        if let Err(e) = keychain::delete(&prev.id) {
            forge::wipe(&mut token);
            return Err(refuse(e));
        }
        Ok(Some((prev, token)))
    }

    /// [`Hanko::save_locked`] once no token can go to a wrong server any more.
    fn save_moved(&self, profile: Profile) -> Result<SaveResult, String> {
        let g = self.git();
        let (s, scope) = (&self.store, &self.scope);
        let entries = g.block_entries()?;
        let was_applied = s.get(&profile.id).is_ok_and(|o| GitConfigPaths::is_applied_in(&entries, &o));
        // Renamed and active: the new identity file must be free, checked before anything is stored.
        if was_applied && profile.config_file.is_none() {
            let draft = profiles::normalize(profile.clone(), &g.home)?;
            let file = g.identity_file(&draft)?;
            if file.exists() && !GitConfigPaths::is_managed_file(&file) {
                return Err(format!("{} existiert schon und wird nicht von hanko verwaltet. Bitte umbenennen oder löschen. Es wurde nichts geändert.", draft.include_path()));
            }
        }
        // Every file the update below may touch, as it is now, so a failure can put them back.
        let snapshot = match s.get(&profile.id).ok().filter(|_| was_applied) {
            Some(old) => {
                let draft = profiles::normalize(profile.clone(), &g.home)?;
                let mut files = vec![g.gitconfig(), g.identity_file(&old)?, g.identity_file(&draft)?];
                files.dedup();
                Some(Snapshot::take(&files)?)
            }
            None => None,
        };
        let (saved, previous) = s.upsert(profile, &g.home)?;
        if let (Some(prev), Some(snapshot)) = (previous.as_ref().filter(|_| was_applied), &snapshot) {
            let result = g.conflicts().and_then(|known| self.apply_profile(&g, &saved, Some(prev), &known, &mut None)).and_then(|_| {
                if prev.include_path() != saved.include_path() { g.remove_managed_file(prev) } else { Ok(()) }
            });
            if let Err(e) = result {
                // Back to the folder as it was: ~/.gitconfig, both identity files, the store.
                let restored = snapshot.restore();
                let _ = s.upsert(prev.clone(), &g.home);
                return Err(match restored {
                    Ok(()) => format!("{e}\nEs wurde nichts geändert."),
                    Err(r) => format!("{e}\nZurücksetzen fehlgeschlagen: {r}"),
                });
            }
        }
        let mut warning = None;
        // Another server or forge: the old folder login no longer applies.
        if let Some(prev) = previous.as_ref().filter(|prev| prev.forge.is_some() && (prev.forge, &prev.forge_host) != (saved.forge, &saved.forge_host)) {
            let others: Vec<Profile> = s.load()?.into_iter().filter(|o| o.id != prev.id).collect();
            warning = scope.folder_purge(prev, &others).err().map(|e| logout_warning(prev, &e));
        }
        scope.write_map(&s.load()?)?;
        Ok(SaveResult { profile: Self::view(&g.block_entries()?, saved), warning })
    }

    /// Removes a folder from hanko. A folder adopted from the user's own rule gets that rule
    /// back, so it keeps working as before hanko; others fall back to the global identity.
    pub fn delete_profile(&self, profile_id: &str) -> Result<DeleteResult, String> {
        let g = self.git();
        self.locked(|| {
            let (s, scope) = (&self.store, &self.scope);
            let removed = s.get(profile_id)?;
            let mut entries = g.block_entries()?;
            let was_applied = GitConfigPaths::is_applied_in(&entries, &removed);
            let own = removed.entries();
            entries.retain(|e| !own.contains(e));
            let native = removed.config_file.as_ref().filter(|_| was_applied && g.identity_file(&removed).is_ok_and(|f| f.exists()));
            match native {
                Some(file) => g.release_rule(&entries, &removed.directory, file)?,
                None => g.write_block(&entries)?,
            };
            g.remove_managed_file(&removed)?;
            s.remove(profile_id)?;
            let rest = s.load()?;
            scope.write_map(&rest)?;
            // Logout last: if a step above fails, the folder is still complete, login included.
            // glab/gh login of the folder: gone with it (shared keychain entries stay).
            let mut warning = scope.folder_purge(&removed, &rest).err().map(|e| logout_warning(&removed, &e));
            if let Err(e) = scope.remove_folder_dirs(&removed.id) {
                warning = Some(warning.map_or(e.clone(), |w| format!("{w}\n{e}")));
            }
            Ok(DeleteResult { restored: native.is_some(), warning })
        })
    }

    /// Writes the folder's identity file and its `includeIf` rule ("Aktivieren").
    pub fn apply(&self, profile_id: &str) -> Result<ApplyResult, String> {
        let g = self.git();
        self.locked(|| {
            let old = self.store.get(profile_id)?;
            let checked = checked(&old, &g.home)?;
            if checked == old {
                return self.apply_profile(&g, &old, None, &g.conflicts()?, &mut None);
            }
            // Not in the form hanko writes, so not written by hanko: store what gets applied,
            // or the folder would not count as active. Rules in the old form go away with it.
            let before = self.store.load()?;
            let (new, _) = self.store.upsert(checked, &g.home)?;
            let result = self
                .scope
                .write_map(&self.store.load()?)
                .and_then(|()| self.apply_profile(&g, &new, Some(&old), &g.conflicts()?, &mut None));
            if result.is_err() {
                // The next try has to know the old form again.
                let _ = self.store.save_all(&before).and_then(|()| self.scope.write_map(&before));
            }
            result
        })
    }

    /// Writes the identity file and puts the profile into the block, replacing
    /// a previous version of it (`prev`) and any stale entry for its folder.
    /// Refuses, before writing anything, if a nested folder would get another identity by it;
    /// `known`: such conflicts from before the change, which are not this call's business.
    /// `file_backup` gets the backup of an adopted identity file as soon as it exists,
    /// so a caller can put the file back even if a later step fails.
    fn apply_profile(&self, g: &GitConfigPaths, p: &Profile, prev: Option<&Profile>, known: &[Conflict], file_backup: &mut Option<PathBuf>) -> Result<ApplyResult, String> {
        // Only the checked copy is used from here on: normalising drops what stands before a `..`,
        // so a raw path can hold more than the check has seen.
        let p = &checked(p, &g.home)?;
        let mut entries = g.block_entries()?;
        let stale = prev.map(Profile::entries).unwrap_or_default();
        entries.retain(|e| !p.directories().any(|d| *d == e.0) && !stale.contains(e));
        entries.extend(p.entries());
        g.check_block(&entries, known)?;
        *file_backup = g.write_identity(p)?;
        let backup = g.write_block(&entries)?;
        Ok(ApplyResult { profile_file: p.include_path(), backup: self.tilde(backup), file_backup: self.tilde(file_backup.clone()) })
    }

    /* ---------- ~/.gitconfig ---------- */

    fn overview_of(&self, g: &GitConfigPaths, profiles: &[Profile]) -> Result<native::GitOverview, String> {
        let content = g.read_gitconfig()?.unwrap_or_default();
        let mut o = native::build_overview(&content, &g.home, profiles);
        if g.gitconfig().exists() {
            o.global = native::identity_of(&native::read_file_values(&fsutil::resolve_target(&g.gitconfig()))?);
        }
        Ok(o)
    }

    /// Global identity and every include rule in `~/.gitconfig`.
    pub fn overview(&self) -> Result<native::GitOverview, String> {
        let g = self.git();
        self.locked(|| self.overview_of(&g, &self.store.load()?))
    }

    /// Who commits in `path`. Inside a repo git itself answers, so every rule, its order and the
    /// repo's own settings count. Elsewhere: the last matching folder rule, as in a new repo.
    pub fn identity_at(&self, path: &Path) -> Result<IdentityAt, String> {
        let o = self.overview()?;
        let profiles = self.profiles()?;
        let of_rule = |r: &native::Rule| match profiles.iter().find(|v| r.managed && Some(&v.profile.id) == r.profile_id.as_ref()) {
            Some(v) => ("folder", Some(v.profile.name.clone())),
            None => ("handmade", Some(r.directory.clone().unwrap_or_else(|| r.condition.clone())).filter(|f| !f.is_empty())),
        };
        // Inside a repo git compares its rules with the git folder, for a worktree the main repo's.
        let target = self.git_dir(path).unwrap_or_else(|| path.to_path_buf());
        let applies = |r: &&native::Rule| r.directory.as_deref().is_none_or(|d| self.is_within(&target, d));

        if let Some((scope, file, email)) = self.git_value(path, "user.email") {
            let file = paths::contract_tilde_with(&file, &self.home);
            let (source, folder) = match o.rules.iter().rev().filter(applies).find(|r| r.file == file) {
                Some(r) => of_rule(r),
                None if matches!(scope.as_str(), "local" | "worktree") => ("repo", None),
                None => ("global", None),
            };
            let value = |key| self.git_value(path, key).map(|(_, _, v)| v);
            let ssh_key = value("core.sshCommand").as_deref().and_then(native::ssh_key_from_command);
            return Ok(IdentityAt { source, folder, name: value("user.name"), email: Some(email), ssh_key });
        }
        let rule = o.rules.iter().rev().filter(|r| r.directory.is_some()).filter(applies).find(|r| r.identity.as_ref().is_some_and(|i| i.email.is_some()));
        let (source, folder) = rule.map_or(("global", None), of_rule);
        let own = rule.and_then(|r| r.identity.clone()).unwrap_or_default();
        Ok(IdentityAt { source, folder, name: own.name.or(o.global.name), email: own.email.or(o.global.email), ssh_key: own.ssh_key.or(o.global.ssh_key) })
    }

    /// Output of git in `path`, `None` if it fails.
    pub(crate) fn git_in(&self, path: &Path, args: &[&str]) -> Option<String> {
        self.git_run(path, args).ok().filter(|o| o.success()).map(|o| o.stdout)
    }

    /// Runs git in `path`, for callers that need to know why it failed.
    pub(crate) fn git_run(&self, path: &Path, args: &[&str]) -> Result<proc::Output, String> {
        let git = paths::resolve_bin("git")?;
        let dir = paths::expand_tilde_with(&path.to_string_lossy(), &self.home)?;
        // git is started elsewhere (see `proc::run_env`).
        let dir = std::path::absolute(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let dir = dir.to_string_lossy();
        // `GIT_DIR` (set in hooks) would name another repo than `path`.
        let env = [("HOME", Some(self.home.clone().into_os_string())), ("GIT_DIR", None), ("GIT_WORK_TREE", None)];
        proc::run_env(&git, &[&["-C", &dir], args].concat(), None, Duration::from_secs(10), &env)
    }

    /// The git folder of the repo at `path`: `<repo>/.git`, or `<main repo>/.git/worktrees/<name>`
    /// in a worktree. `None` outside a repo.
    pub(crate) fn git_dir(&self, path: &Path) -> Option<PathBuf> {
        let out = self.git_in(path, &["rev-parse", "--absolute-git-dir"])?;
        Some(PathBuf::from(out.trim_end_matches('\n')))
    }

    /// `(scope, file, value)` of a setting as git sees it in the repo at `path`. `None` outside
    /// a repo (rules for folders don't apply there) or if it is not set.
    fn git_value(&self, path: &Path, key: &str) -> Option<(String, String, String)> {
        self.git_dir(path)?;
        let out = self.git_in(path, &["config", "--show-scope", "--show-origin", "-z", "--get", key])?;
        let mut parts = out.split('\0').map(str::to_string);
        let (scope, origin, value) = (parts.next()?, parts.next()?, parts.next()?);
        Some((scope, origin.strip_prefix("file:").unwrap_or(&origin).to_string(), value))
    }

    /// Turns a native `gitdir:` rule into a folder: the rule moves from the user's part of
    /// `~/.gitconfig` into hanko's block (one backup before); the included file stays.
    pub fn adopt_rule(&self, condition: &str) -> Result<AdoptResult, String> {
        let g = self.git();
        self.locked(|| {
            let (s, scope) = (&self.store, &self.scope);
            let profiles = s.load()?;
            let o = self.overview_of(&g, &profiles)?;
            let rule = o
                .rules
                .iter()
                .find(|r| !r.managed && r.condition == condition)
                .ok_or_else(|| format!("Regel {condition:?} nicht gefunden"))?;
            let draft = native::profile_from_rule(rule, &o.global, &profiles)?;
            // Backup first: if it fails, nothing has been touched yet.
            let backup = g.backup()?;
            let (saved, _) = match s.upsert(draft, &g.home) {
                Ok(r) => r,
                Err(e) => {
                    let _ = fs::remove_file(&backup);
                    return Err(e);
                }
            };
            let file = fsutil::resolve_target(&g.identity_file(&saved)?);
            let file_existed = file.exists();
            let mut file_backup = None;
            let result = g.conflicts().and_then(|known| {
                g.remove_native_section(condition)?;
                self.apply_profile(&g, &saved, None, &known, &mut file_backup)
            });
            if let Err(e) = result {
                // Roll back: original ~/.gitconfig, the user's identity file as it was, no new profile.
                let _ = fs::copy(&backup, fsutil::resolve_target(&g.gitconfig()));
                match &file_backup {
                    Some(b) => drop(fs::copy(b, &file)),
                    None if !file_existed => drop(fs::remove_file(&file)),
                    None => {}
                }
                let _ = s.remove(&saved.id);
                return Err(format!("{e}\nEs wurde nichts geändert."));
            }
            scope.write_map(&s.load()?)?;
            Ok(AdoptResult { profile: Self::view(&g.block_entries()?, saved), backup: self.tilde(Some(backup)) })
        })
    }

    /// `[user]` in `~/.gitconfig`: the identity outside all folders. Returns the backup.
    pub fn set_global_identity(&self, name: &str, email: &str) -> Result<Option<String>, String> {
        let (name, email) = profiles::validate_identity(name, email)?;
        let g = self.git();
        self.locked(|| Ok(self.tilde(g.set_global_identity(&name, &email)?)))
    }

    /* ---------- glab / gh ---------- */

    /// Logins in glab/gh's global configuration. With the wrapper they no longer apply in the
    /// terminal, but tools calling glab/gh directly still see them.
    pub fn global_logins() -> Result<Vec<forge::ForgeAccounts>, String> {
        let t = std::thread::spawn(|| forge::accounts(&Cfg::Global, Forge::Gitlab, &[]));
        let github = forge::accounts(&Cfg::Global, Forge::Github, &[]);
        let mut gitlab = t.join().map_err(|_| "glab-Abfrage abgestürzt".to_string())?;
        // glab lists gitlab.com even without any login; only real logins count.
        gitlab.hosts.retain(|h| !h.accounts.is_empty() || h.authenticated);
        Ok(vec![gitlab, github])
    }

    /// Removes a global login for one server: from the config, and from the keychain unless
    /// a folder still uses the entry.
    pub fn global_logout(&self, forge: Forge, host: &str) -> Result<(), String> {
        let host = profiles::validate_host(host)?;
        self.locked(|| self.scope.global_logout(forge, &host, &self.store.load()?, None))
    }

    /// glab/gh login of one folder, read from the folder's own config.
    pub fn auth_status(&self, profile_id: &str) -> Result<forge::AuthStatus, String> {
        let p = self.profile(profile_id)?;
        self.scope.folder_status(&p)
    }

    /// Logs the folder in. The caller wipes `token` afterwards.
    /// 1. Ask the server whose token it is; nothing changes if it says no.
    /// 2. GitLab: refuse if another folder on the server uses another account: glab has
    ///    one token per server; it would switch silently. GitHub folders each keep their
    ///    own token, so any number of tokens (e.g. one per organisation) can coexist.
    /// 3. Remove a global login for the server: it would apply everywhere.
    /// 4. Store the token for the folder: glab in its own config (keychain), GitHub in
    ///    hanko's keychain entry for the folder, then drop an older gh login of the folder.
    pub fn login(&self, profile_id: &str, token: &str) -> Result<FolderLogin, String> {
        self.locked(|| {
            let (s, scope) = (&self.store, &self.scope);
            let (p, forge, host) = folder_cli(s, profile_id)?;
            let login = forge::check_token(forge, &host, token)?;
            let profiles = s.load()?;
            self.check_account(&p, forge, &host, &login, &profiles)?;
            let mut removed_global = vec![];
            // Unknown is not "none": it would stay unnoticed, and with GitLab use the new token.
            let global = forge::status(&Cfg::Global, forge, &host).map_err(|e| {
                format!("Globale Anmeldung bei {host} ließ sich nicht prüfen\nSie würde weiter überall gelten. Der Ordner ist nicht angemeldet, es wurde nichts geändert. Bitte erneut versuchen.{}{e}", forge::DETAILS)
            })?;
            if global.has_login() {
                scope
                    .global_logout(forge, &host, &profiles, Some(token))
                    .map_err(|e| format!("Globale Anmeldung bei {host} ließ sich nicht entfernen\nDer Ordner ist nicht angemeldet. Bei mehreren globalen Konten können einzelne schon abgemeldet sein.{}{e}", forge::DETAILS))?;
                removed_global = global.accounts.iter().map(|a| format!("{}@{host}", a.login)).collect();
            }
            let result = self.store_login(&p, forge, &host, &login, token, &profiles).map_err(|e| {
                if removed_global.is_empty() {
                    return e;
                }
                with_note(&e, &format!("Die globale Anmeldung ({}) wurde vorher schon entfernt.", removed_global.join(", ")))
            })?;
            Ok(FolderLogin { result, removed_global })
        })
    }

    /// Refuses `login` if another folder on the GitLab server uses another account.
    pub(crate) fn check_account(&self, p: &Profile, forge: Forge, host: &str, login: &str, profiles: &[Profile]) -> Result<(), String> {
        let taken = self.scope.account_conflicts(forge, p, host, login, profiles)?;
        if taken.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{host} ist schon mit einem anderen Konto angemeldet\n{} nutzt pro Server ein Konto für alle Ordner. Angemeldet sind: {}. \
             Das Token gehört zu {login}. Bitte dort zuerst abmelden oder ein Token von diesem Konto verwenden. Es wurde nichts geändert.",
            forge.cli(),
            taken.join(", ")
        ))
    }

    /// Stores a checked token of the account `login` for the folder. Under the lock.
    pub(crate) fn store_login(&self, p: &Profile, forge: Forge, host: &str, login: &str, token: &str, profiles: &[Profile]) -> Result<forge::LoginResult, String> {
        // The gh wrapper reads the server from here: after an interrupted change it may be the old one.
        self.scope.write_map(profiles)?;
        let cfg = self.scope.ensure_folder_cfg(&p.id, forge)?;
        match forge {
            Forge::Gitlab => forge::login(&cfg, forge, host, token),
            Forge::Github => gh::login_folder(&cfg, &p.id, &format!("hanko: GitHub-Token für {} ({login}@{host})", p.name), host, token).map(|mut r| {
                // Older login of the folder in gh's shared entries: no longer used.
                if let Err(e) = self.scope.release_shared(p, forge, host, profiles) {
                    r.warning = Some(format!("Die alte gh-Anmeldung des Ordners ließ sich nicht entfernen: {e}"));
                }
                r
            }),
        }
    }

    /// Logs the folder out; a keychain entry another folder still uses stays.
    pub fn logout(&self, profile_id: &str) -> Result<forge::AuthStatus, String> {
        self.locked(|| {
            let (p, _, _) = folder_cli(&self.store, profile_id)?;
            self.scope.folder_logout(&p, &self.store.load()?)?;
            self.scope.folder_status(&p)
        })
    }

    pub fn wrapper_status(&self) -> cliscope::WrapperStatus {
        self.scope.status()
    }

    /// Shells that find another gh before hanko's. Starts them, so it takes a moment.
    pub fn wrapper_missing(&self) -> Vec<String> {
        self.scope.missing_shells()
    }

    /// Wrappers for glab/gh (and `hanko`) plus links in `~/.local/bin`; with `shell_files`
    /// also a marked `PATH` line in the shell files (backup first).
    pub fn wrapper_install(&self, shell_files: bool) -> Result<cliscope::WrapperChange, String> {
        self.locked(|| self.scope.install(&self.store.load()?, shell_files))
    }

    pub fn wrapper_remove(&self) -> Result<cliscope::WrapperChange, String> {
        self.locked(|| self.scope.uninstall())
    }

    /* ---------- SSH, checks, uninstall ---------- */

    fn key_of(&self, profile_id: &str) -> Result<(Profile, String), String> {
        let p = self.profile(profile_id)?;
        let key = p.ssh_key_path.clone().ok_or("Im Profil ist kein SSH-Key-Pfad eingetragen")?;
        Ok((p, key))
    }

    /// Generates a key at the folder's `sshKeyPath`; returns the public key.
    pub fn generate_ssh_key(&self, profile_id: &str) -> Result<String, String> {
        let (p, key) = self.key_of(profile_id)?;
        ssh::generate(&key, &p.git_user_email)
    }

    pub fn public_key(&self, profile_id: &str) -> Result<String, String> {
        ssh::read_public_key(&self.key_of(profile_id)?.1)
    }

    /// Copies the public key to the clipboard and returns it.
    pub fn copy_public_key(&self, profile_id: &str) -> Result<String, String> {
        ssh::copy_public_key(&self.key_of(profile_id)?.1)
    }

    pub fn run_checks(&self, profile_id: &str) -> Result<checks::CheckReport, String> {
        let p = self.profile(profile_id)?;
        let scope = self.scope.clone();
        let pinned = self.data_dir.join("known_hosts");
        checks::run(&p, Some(&pinned), || scope.folder_status(&p))
    }

    /// What "hanko vollständig entfernen" would do.
    pub fn uninstall_plan(&self) -> Result<uninstall::Plan, String> {
        let g = self.git();
        // Before the lock: taking it would create `.lock` in a folder that is not hanko's.
        uninstall::check_data_dir(&self.data_dir, &self.home)?;
        self.locked(|| uninstall::plan(&g, &self.scope, &self.store.load()?))
    }

    /// Undoes everything hanko changed. SSH keys and backups stay.
    pub fn uninstall_all(&self) -> Result<uninstall::Report, String> {
        let g = self.git();
        // Before the lock: taking it would create `.lock` in a folder that is not hanko's.
        uninstall::check_data_dir(&self.data_dir, &self.home)?;
        self.locked(|| uninstall::run(&g, &self.scope, &self.store.load()?))
    }
}

/// An error message with one more sentence of hanko's own, before the details.
fn with_note(e: &str, note: &str) -> String {
    match e.split_once(forge::DETAILS) {
        Some((msg, details)) => format!("{msg}\n{note}{}{details}", forge::DETAILS),
        None => format!("{e}\n{note}"),
    }
}

/// The profile plus its forge and server.
pub(crate) fn folder_cli(store: &ProfileStore, profile_id: &str) -> Result<(Profile, Forge, String), String> {
    let p = store.get(profile_id)?;
    let (Some(forge), Some(host)) = (p.forge, p.forge_host.clone()) else {
        return Err(format!("„{}“ hat keine Anmeldung (GitLab/GitHub) eingestellt", p.name));
    };
    Ok((p, forge, profiles::validate_host(&host)?))
}

/// Files as they were, to put back after a failed multi-file update.
/// `None`: the file did not exist (and is removed again on restore).
struct Snapshot(Vec<(PathBuf, Option<Vec<u8>>)>);

impl Snapshot {
    fn take(files: &[PathBuf]) -> Result<Self, String> {
        files
            .iter()
            .map(|f| {
                let target = fsutil::resolve_target(f);
                match fs::read(&target) {
                    Ok(b) => Ok((target, Some(b))),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((target, None)),
                    Err(e) => Err(format!("{} lesen: {e}", f.display())),
                }
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    fn restore(&self) -> Result<(), String> {
        let mut errors = vec![];
        for (path, content) in &self.0 {
            let r = match content {
                Some(b) if fs::read(path).ok().as_ref() != Some(b) => fsutil::write_atomic(path, b),
                Some(_) => Ok(()),
                None if path.exists() => fs::remove_file(path).map_err(|e| format!("{} löschen: {e}", path.display())),
                None => Ok(()),
            };
            errors.extend(r.err());
        }
        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
    }
}

/// profiles.json may have been edited or copied from elsewhere, and the key path ends up in
/// `core.sshCommand`, which git runs through a shell. So a folder is checked again before writing.
fn checked(p: &Profile, home: &Path) -> Result<Profile, String> {
    profiles::normalize(p.clone(), home).map_err(|e| format!("„{}“ in profiles.json ist ungültig: {e}", proc::one_line(&p.name)))
}

/// Warning for a folder login that could not be removed.
fn logout_warning(p: &Profile, e: &str) -> String {
    let cli = p.forge.map_or("CLI", |f| f.cli());
    let host = p.forge_host.as_deref().unwrap_or("?");
    format!("Die {cli}-Anmeldung von „{}“ bei {host} ließ sich nicht entfernen. Das Token liegt eventuell noch im macOS-Schlüsselbund.\n{e}", p.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rollback after a failed save: changed files get their bytes back, new ones go away.
    #[test]
    fn snapshot_restores_changed_deleted_and_new_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (changed, deleted, new) = (tmp.path().join("a"), tmp.path().join("b"), tmp.path().join("c"));
        fs::write(&changed, "old a").unwrap();
        fs::write(&deleted, "old b").unwrap();
        let snap = Snapshot::take(&[changed.clone(), deleted.clone(), new.clone()]).unwrap();
        fs::write(&changed, "new a").unwrap();
        fs::remove_file(&deleted).unwrap();
        fs::write(&new, "new c").unwrap();
        snap.restore().unwrap();
        assert_eq!(fs::read_to_string(&changed).unwrap(), "old a");
        assert_eq!(fs::read_to_string(&deleted).unwrap(), "old b");
        assert!(!new.exists());
    }

    fn draft(name: &str, dir: &str) -> Profile {
        Profile {
            id: String::new(),
            name: name.into(),
            directory: dir.into(),
            git_user_name: "Max Muster".into(),
            git_user_email: format!("max@{name}.example"),
            ssh_key_path: None,
            forge: None,
            forge_host: None,
            config_file: None,
            linked: vec![],
        }
    }

    fn hanko_in(home: &Path) -> Hanko {
        let data = home.join("data");
        Hanko { data_dir: data.clone(), home: home.into(), store: ProfileStore::new(data.join("profiles.json")), scope: CliScope { base: data, home: home.into() } }
    }

    fn read(p: PathBuf) -> String {
        fs::read_to_string(p).unwrap()
    }

    /// `~/.gitconfig` with the user's own rules `(folder, file)`, each file with `<file>@x`.
    fn own_rules(home: &Path, rules: &[(&str, &str)]) {
        let mut c = "[user]\n\tname = G\n\temail = global@x\n".to_string();
        for (dir, file) in rules {
            c += &format!("[includeIf \"gitdir:{dir}\"]\n\tpath = ~/{file}\n");
            fs::write(home.join(file), format!("[user]\n\tname = N\n\temail = {file}@x\n")).unwrap();
        }
        fs::write(home.join(".gitconfig"), c).unwrap();
    }

    /// An active folder can be edited; renaming it onto a file that is not hanko's is refused
    /// and leaves everything as it was.
    #[test]
    fn active_folder_is_edited_but_never_onto_a_foreign_file() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        let p = h.save_profile(draft("work", "~/code/work/")).unwrap().profile.profile;
        h.apply(&p.id).unwrap();
        let p = h.save_profile(Profile { git_user_email: "new@work.example".into(), ..p }).unwrap().profile.profile;
        assert!(read(tmp.path().join(".gitconfig-work")).contains("new@work.example"));

        fs::write(tmp.path().join(".gitconfig-mine"), "[user]\n\tname = mine\n").unwrap();
        let before = read(tmp.path().join(".gitconfig"));
        let e = h.save_profile(Profile { name: "mine".into(), ..p.clone() }).unwrap_err();
        assert!(e.contains("nicht von hanko verwaltet"), "{e}");
        assert_eq!(read(tmp.path().join(".gitconfig-mine")), "[user]\n\tname = mine\n");
        assert_eq!(read(tmp.path().join(".gitconfig")), before);
        assert_eq!(h.profile(&p.id).unwrap(), p);
    }

    /// `~/.gitconfig` links into a folder that cannot be written: the new identity file is
    /// already there when the update fails, and has to go again.
    #[test]
    fn failed_save_rolls_everything_back() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let dotfiles = home.join("dotfiles");
        fs::create_dir(&dotfiles).unwrap();
        fs::write(dotfiles.join("gitconfig"), "").unwrap();
        std::os::unix::fs::symlink(dotfiles.join("gitconfig"), home.join(".gitconfig")).unwrap();
        let h = hanko_in(home);
        let p = h.save_profile(draft("work", "~/code/work/")).unwrap().profile.profile;
        h.apply(&p.id).unwrap();
        let (config, identity) = (read(home.join(".gitconfig")), read(home.join(".gitconfig-work")));

        fs::set_permissions(&dotfiles, fs::Permissions::from_mode(0o500)).unwrap();
        let result = h.save_profile(Profile { name: "renamed".into(), git_user_email: "new@x.example".into(), ..p.clone() });
        fs::set_permissions(&dotfiles, fs::Permissions::from_mode(0o700)).unwrap();

        assert!(result.unwrap_err().contains("Es wurde nichts geändert"));
        assert!(!home.join(".gitconfig-renamed").exists());
        assert_eq!(read(home.join(".gitconfig")), config);
        assert_eq!(read(home.join(".gitconfig-work")), identity);
        assert_eq!(h.profile(&p.id).unwrap(), p);
    }

    /// The enclosing folder's rule would override the nested one. adopt has already taken the
    /// rule out of the user's part by then, so this also covers its rollback.
    #[test]
    fn adopting_over_a_nested_rule_is_refused_and_rolled_back() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        own_rules(tmp.path(), &[("~/code/", "parent"), ("~/code/kunde/", "child")]);
        let before = read(tmp.path().join(".gitconfig"));
        let e = h.adopt_rule("gitdir:~/code/").unwrap_err();
        assert!(e.contains("hanko adopt ~/code/kunde/") && e.contains("nichts geändert"), "{e}");
        assert_eq!(read(tmp.path().join(".gitconfig")), before);
        assert!(h.profiles().unwrap().is_empty());
        // The nested one first works, then the enclosing one too.
        h.adopt_rule("gitdir:~/code/kunde/").unwrap();
        h.adopt_rule("gitdir:~/code/").unwrap();
    }

    /// Rules already in the wrong order (an older hanko did that) can still be adopted, in
    /// either order, and are right afterwards.
    #[test]
    fn adopting_repairs_an_old_wrong_order() {
        for order in [["gitdir:~/code/", "gitdir:~/code/kunde/"], ["gitdir:~/code/kunde/", "gitdir:~/code/"]] {
            let tmp = tempfile::tempdir().unwrap();
            let h = hanko_in(tmp.path());
            own_rules(tmp.path(), &[("~/code/kunde/", "child"), ("~/code/", "parent")]);
            let o = h.overview().unwrap();
            assert_eq!(o.rules[0].overridden_by.as_deref(), Some("~/code/"));
            assert_eq!(o.rules[1].overridden_by, None);
            for c in order {
                h.adopt_rule(c).unwrap();
            }
            assert!(h.overview().unwrap().rules.iter().all(|r| r.overridden_by.is_none()));
        }
    }

    /// Removing an adopted folder gives the user's own rule back.
    #[test]
    fn deleting_an_adopted_folder_restores_the_own_rule() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        own_rules(tmp.path(), &[("~/code/kunde/", "child")]);
        let p = h.adopt_rule("gitdir:~/code/kunde/").unwrap().profile.profile;
        assert!(h.delete_profile(&p.id).unwrap().restored);
        let o = h.overview().unwrap();
        assert_eq!(o.rules.iter().map(|r| (r.condition.as_str(), r.managed)).collect::<Vec<_>>(), [("gitdir:~/code/kunde/", false)]);
        assert!(tmp.path().join("child").exists());
    }

    /// Enclosing and nested folder both in the block: the one in between has no right place.
    #[test]
    fn middle_folder_is_removed_after_the_nested_one() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        own_rules(tmp.path(), &[("~/a/", "a"), ("~/a/b/", "b"), ("~/a/b/c/", "c")]);
        let [c, b, _] = ["~/a/b/c/", "~/a/b/", "~/a/"].map(|d| h.adopt_rule(&format!("gitdir:{d}")).unwrap().profile.profile.id);
        let before = read(tmp.path().join(".gitconfig"));
        assert!(h.delete_profile(&b).unwrap_err().contains("~/a/b/c/"));
        assert_eq!(read(tmp.path().join(".gitconfig")), before);
        h.delete_profile(&c).unwrap();
        h.delete_profile(&b).unwrap();
        assert!(h.overview().unwrap().rules.iter().all(|r| r.overridden_by.is_none()));
    }

    /// A key path with shell syntax in a tampered profiles.json never reaches `core.sshCommand`.
    #[test]
    fn apply_refuses_a_tampered_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let h = Hanko { data_dir: data.clone(), home: tmp.path().into(), store: ProfileStore::new(data.join("profiles.json")), scope: CliScope { base: data, home: tmp.path().into() } };
        let p = Profile { id: "abc".into(), ssh_key_path: Some("~/.ssh/k;touch /tmp/x".into()), ..draft("work", "~/code/work/") };
        h.store.save_all(&[p]).unwrap();
        assert!(h.apply("abc").unwrap_err().contains("SSH-Key"));
        assert!(!tmp.path().join(".gitconfig-work").exists() && !tmp.path().join(".gitconfig").exists());

        // `$(…)/..` vanishes when the path is checked, so it must not be written either.
        let p = Profile { id: "abc".into(), ssh_key_path: Some("~/.ssh/$(id>pwn)/../k".into()), ..draft("work", "~/code/x\"]\n[core]/../work") };
        h.store.save_all(&[p]).unwrap();
        h.apply("abc").unwrap();
        let written = [".gitconfig-work", ".gitconfig"].map(|f| fs::read_to_string(tmp.path().join(f)).unwrap());
        assert!(written[0].contains("ssh -i ~/.ssh/k ") && !written.concat().contains("pwn") && !written.concat().contains("x\""), "{written:?}");
        let view = &h.profiles().unwrap()[0];
        assert!(view.applied && view.profile.directory == "~/code/work/", "{view:?}");
    }

    #[test]
    fn finds_folders_by_name_and_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let work = tmp.path().join("code/work");
        let nested = work.join("inner");
        fs::create_dir_all(&nested).unwrap();
        let h = Hanko { data_dir: tmp.path().join("data"), home: tmp.path().into(), store: ProfileStore::new(tmp.path().join("data/profiles.json")), scope: CliScope { base: tmp.path().join("data"), home: tmp.path().into() } };
        let saved = h.save_profile(draft("work", &work.to_string_lossy())).unwrap().profile.profile;
        h.save_profile(draft("inner", &nested.to_string_lossy())).unwrap();

        assert_eq!(h.find("work").unwrap().id, saved.id);
        assert_eq!(h.find(&saved.id).unwrap().name, "work");
        assert_eq!(h.find("~/code/work").unwrap().id, saved.id);
        assert!(h.find("nope").unwrap_err().contains("Bekannt sind: work, inner"));

        // The most specific folder wins.
        assert_eq!(h.folder_for(&nested.join("repo")).unwrap().unwrap().profile.name, "inner");
        assert_eq!(h.folder_for(&work.join("x")).unwrap().unwrap().profile.name, "work");
        assert!(h.folder_for(tmp.path()).unwrap().is_none());

        // Also inside a plain repo around both.
        assert!(std::process::Command::new("/usr/bin/git").args(["init", "-q"]).arg(&work).status().unwrap().success());
        assert_eq!(h.folder_for(&nested).unwrap().unwrap().profile.name, "inner");

        // A caller's profile, such as an old one from the window's form, never undoes a link.
        let other = tmp.path().join("other");
        fs::create_dir_all(&other).unwrap();
        h.link(&saved.id, &other).unwrap();
        assert_eq!(h.save_profile(saved.clone()).unwrap().profile.profile.linked, ["~/other/"]);

        // `~`, symlinked temp folders (/var vs /private/var) and folders not created yet.
        assert!(h.is_within(&nested.join("repo"), "~/code/work/"));
        assert!(!h.is_within(tmp.path(), "~/code/work/"));
        assert!(h.is_same_dir(&work, "~/code/work/"));
        assert!(h.is_same_dir(&tmp.path().join("code/new"), "~/code/new"));
    }
}
