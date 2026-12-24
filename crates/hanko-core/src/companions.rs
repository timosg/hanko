//! Folders elsewhere on disk with the identity and login of a hanko folder: linked by the user
//! ([`Hanko::link`]), or by hanko itself for mate companions ([`Hanko::sync_companions`]).
//!
//! hanko assigns a companion only if it is in the user's own mate list and exactly one folder is
//! set up for the companion's git server. What lies in the folders (remotes, `.mate/companion`
//! links) may come from a stranger and only shapes the suggestion the user confirms.

use crate::hanko::{Hanko, ProfileView, SaveResult};
use crate::profiles::Profile;
use crate::{fsutil, native, paths, proc, profiles};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// In the data folder: what hanko assigned by itself and what it must not assign.
pub const STATE: &str = "companions.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct State {
    /// Entries of some `Profile::linked` that hanko made. Only these may move or go again.
    auto: Vec<String>,
    /// Taken out with `Hanko::unlink`. Kept apart from the folders, so removing one forgets nothing.
    opted_out: Vec<String>,
    /// The active folders the entries in `auto` were last checked against.
    folders: Vec<String>,
}

/// A mate companion as [`Hanko::companions`] lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Companion {
    pub path: String,
    /// Short names of the folders whose repos link to it (`.mate/companion`).
    pub linked_from: Vec<String>,
    /// The folder that applies in the companion today, if any.
    pub folder: Option<String>,
    /// The folder set up for the same server, or if there is none, whose repos mostly use it; of
    /// several, the only one linking to it.
    pub suggested: Option<String>,
    /// Only one folder is set up for its server; inactive ones count only if no active one fits.
    /// hanko assigns nothing by itself otherwise.
    pub clear: bool,
    /// Listed in the user's own `~/.mate/config.yaml`.
    pub registered: bool,
    /// Taken out with `hanko unlink`.
    pub opted_out: bool,
}

/// What [`Hanko::sync_companions`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionSync {
    pub assigned: Vec<Assigned>,
    /// Assigned by hanko before, but now several folders fit: back to the default identity.
    pub released: Vec<Released>,
    pub failed: Vec<Failed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assigned {
    pub path: String,
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Released {
    pub path: String,
    pub candidates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failed {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unlinked {
    pub path: String,
    /// The folder it belonged to; `None` if it had none and is only kept out from now on.
    pub folder: Option<String>,
}

/// Paths in mate's own list: the entries below the top-level `companions:`, nothing else.
fn mate_registry(yaml: &str) -> Vec<String> {
    let mut inside = false;
    let mut out = vec![];
    for line in yaml.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')) {
        if !line.starts_with([' ', '\t', '-']) {
            inside = line.trim_end() == "companions:";
        } else if inside && let Some(p) = line.trim().trim_start_matches("- ").trim_start().strip_prefix("path:") {
            let p = p.trim().trim_matches(['"', '\'']);
            if p.starts_with('/') || p.starts_with("~/") {
                out.push(p.to_string());
            }
        }
    }
    out
}

/// Server in a remote URL: `ssh://git@host:22/x`, `https://host/x` or `git@host:x`.
fn url_host(url: &str) -> Option<String> {
    let rest = match url.split_once("://") {
        Some((_, r)) => r.split('/').next()?,
        None => url.split_once(':').filter(|(h, _)| !h.contains('/'))?.0,
    };
    let host = rest.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// The server a repo lives on: that of `origin`, otherwise of its only remote.
fn server_in(config: &str) -> Option<String> {
    let mut remotes: BTreeMap<String, String> = BTreeMap::new();
    let mut current = None;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            current = native::parse_header(line).filter(|(name, _)| name == "remote").and_then(|(_, sub)| sub);
        } else if let (Some(remote), Some((key, value))) = (&current, line.split_once('='))
            && key.trim().eq_ignore_ascii_case("url")
        {
            remotes.entry(remote.clone()).or_insert_with(|| native::unquote(value));
        }
    }
    let url = remotes.get("origin").or_else(|| remotes.values().next().filter(|_| remotes.len() == 1))?;
    url_host(url)
}

/// The real git folder of the repo whose root is `dir`, read without starting git.
fn git_dir_of(dir: &Path) -> Option<PathBuf> {
    let git = dir.join(".git");
    if git.is_dir() {
        return fs::canonicalize(git).ok();
    }
    let text = fsutil::read_untrusted(&git)?;
    fs::canonicalize(dir.join(text.strip_prefix("gitdir:")?.trim())).ok()
}

/// Like [`git_dir_of`], but only for a repo of its own: a `.git` folder, or a `.git` file that
/// points into the same folder (bare repo plus worktrees). `None` for a worktree or submodule,
/// which git counts to the main repo's folder.
fn own_git_dir(dir: &Path) -> Option<PathBuf> {
    git_dir_of(dir).filter(|g| fs::canonicalize(dir).is_ok_and(|d| g.starts_with(d)))
}

fn server_of(repo: &Path) -> Option<String> {
    server_in(&fsutil::read_untrusted(&own_git_dir(repo)?.join("config"))?)
}

/// `server` is the one a folder is set up for, or the name it uses for SSH.
fn is_server_of(p: &Profile, server: &str) -> bool {
    p.forge_host.as_deref().is_some_and(|h| server == h || ["ssh.", "altssh."].iter().any(|s| server.strip_prefix(s) == Some(h)))
}

/// The folders set up for the companion's server. Only the user's own settings count, not the
/// repos in the folders: an unpacked archive could bring any number of those.
fn set_up_for(views: &[ProfileView], companion: &Path) -> Vec<String> {
    let Some(server) = server_of(companion) else { return vec![] };
    views.iter().filter(|v| is_server_of(&v.profile, &server)).map(|v| v.profile.name.clone()).collect()
}

/// The first symlink on the way to `path` that is not the system's (`/tmp`, `/var`) or part of `home`.
fn symlink_in(path: &Path, home: &Path) -> Option<PathBuf> {
    // By components: with a trailing `/` the system would follow the last link.
    let abs: PathBuf = std::path::absolute(path).ok()?.components().collect();
    let trusted: Vec<&Path> = home.ancestors().collect();
    let mut on_the_way: Vec<&Path> = abs.ancestors().filter(|a| a.components().count() > 2 && !trusted.contains(a)).collect();
    on_the_way.reverse();
    on_the_way.into_iter().find(|a| fs::symlink_metadata(a).is_ok_and(|m| m.is_symlink())).map(Path::to_path_buf)
}

/// Calls `visit` for `dir` and up to `depth` levels below. Follows no links and leaves out
/// hidden folders, `node_modules` and `skip` (other folders of hanko).
fn walk(dir: &Path, depth: usize, skip: &[PathBuf], visit: &mut impl FnMut(&Path)) {
    visit(dir);
    if depth == 0 {
        return;
    }
    for entry in fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
        let name = entry.file_name();
        if entry.file_type().is_ok_and(|t| t.is_dir()) && !name.to_string_lossy().starts_with('.') && name != "node_modules" && !skip.contains(&entry.path()) {
            walk(&entry.path(), depth - 1, skip, visit);
        }
    }
}

/// What the repos in hanko's folders say.
struct Survey {
    /// Companion → short names of the folders linking to it.
    links: BTreeMap<PathBuf, Vec<String>>,
    /// Folder → the server most of its repos use, if one leads.
    servers: Vec<(String, String)>,
}

impl Survey {
    fn fits(&self, companion: &Path) -> Vec<String> {
        let Some(server) = server_of(companion) else { return vec![] };
        self.servers.iter().filter(|(_, s)| *s == server).map(|(n, _)| n.clone()).collect()
    }
}

impl Hanko {
    fn companion_state(&self) -> Result<State, String> {
        match fs::read_to_string(self.data_dir.join(STATE)) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{STATE} ist ungültig: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(format!("{STATE} lesen: {e}")),
        }
    }

    /// Changes the state file. Only under the lock.
    fn update_state(&self, change: impl FnOnce(&mut State)) -> Result<(), String> {
        let old = self.companion_state()?;
        let mut new = old.clone();
        change(&mut new);
        if new == old {
            return Ok(());
        }
        let json = serde_json::to_string_pretty(&new).map_err(|e| e.to_string())?;
        fsutil::write_atomic(&self.data_dir.join(STATE), format!("{json}\n").as_bytes())
    }

    /// A real path as hanko stores folders: `~/…/` below home, also if home itself is a symlink.
    fn stored_dir(&self, real: &Path) -> String {
        let home = self.normalize_dir(&self.home).unwrap_or_else(|| self.home.clone());
        format!("{}/", paths::contract_tilde_with(&real.to_string_lossy(), &home))
    }

    /// Companions in mate's own list that are there, as real paths.
    fn registered_companions(&self) -> Vec<PathBuf> {
        let yaml = fs::read_to_string(self.home.join(".mate/config.yaml")).unwrap_or_default();
        mate_registry(&yaml).iter().filter_map(|p| self.normalize_dir(Path::new(p))).filter(|p| own_git_dir(p).is_some()).collect()
    }

    fn survey(&self, views: &[ProfileView]) -> Survey {
        let mut out = Survey { links: BTreeMap::new(), servers: vec![] };
        let dirs: Vec<PathBuf> = views.iter().filter_map(|v| self.normalize_dir(Path::new(&v.profile.directory))).collect();
        for v in views {
            let Some(dir) = self.normalize_dir(Path::new(&v.profile.directory)) else { continue };
            let name = &v.profile.name;
            let mut count: BTreeMap<String, usize> = BTreeMap::new();
            walk(&dir, 3, &dirs, &mut |repo| {
                if let Some(server) = server_of(repo) {
                    *count.entry(server).or_default() += 1;
                }
                let link = repo.join(".mate/companion");
                if fs::read_link(&link).is_err() {
                    return;
                }
                let Some(companion) = fs::canonicalize(&link).ok().filter(|c| own_git_dir(c).is_some()) else { return };
                // A worktree in here may belong to another folder's repo.
                let owner = git_dir_of(repo).and_then(|g| self.containing(views, &g).into_iter().next());
                if owner.is_none_or(|o| o.profile.id == v.profile.id) {
                    let names = out.links.entry(companion).or_default();
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
            });
            let most = count.values().max().copied().unwrap_or(0);
            let mut leading = count.into_iter().filter(|(_, n)| *n == most);
            if let (Some((server, _)), None) = (leading.next(), leading.next()) {
                out.servers.push((name.clone(), server));
            }
        }
        out
    }

    /// mate companions: those in mate's list, and those that repos in hanko's folders link to.
    /// Changes nothing.
    pub fn companions(&self) -> Result<Vec<Companion>, String> {
        let views = self.profiles()?;
        let state = self.locked(|| self.companion_state())?;
        let registered = self.registered_companions();
        let survey = self.survey(&views);
        let mut found = survey.links.clone();
        for r in &registered {
            found.entry(r.clone()).or_default();
        }
        let list = found.into_iter().map(|(real, linked_from)| {
            let active = |n: &String| views.iter().any(|v| v.applied && v.profile.name == *n);
            let prefer_active = |mut names: Vec<String>| {
                if names.iter().any(active) {
                    names.retain(active);
                }
                names
            };
            let mut fits = prefer_active(set_up_for(&views, &real));
            let clear = fits.len() == 1;
            if fits.is_empty() {
                fits = prefer_active(survey.fits(&real));
            }
            if fits.len() != 1 {
                fits.retain(|n| linked_from.contains(n));
            }
            let path = self.stored_dir(&real);
            Companion {
                suggested: if let [one] = &fits[..] { Some(one.clone()) } else { None },
                clear,
                folder: self.containing(&views, &real).first().map(|v| v.profile.name.clone()),
                registered: registered.contains(&real),
                opted_out: state.opted_out.contains(&path),
                linked_from,
                path,
            }
        });
        Ok(list.filter(|c| profiles::is_safe_path(&c.path)).collect())
    }

    /// Name, e-mail or SSH command in the repo come from a rule of the user's own. git itself
    /// answers, so every config file and kind of condition counts; what the repo sets for itself
    /// does not. A rule is what gives another file here than outside any repo.
    fn has_own_rule(&self, repo: &Path) -> Result<bool, String> {
        for key in ["user.email", "user.name", "core.sshCommand"] {
            let here = self.global_origin(repo, key)?;
            if here.is_some() && here != self.global_origin(Path::new("/"), key)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The file that sets `key` in `dir`, leaving out the repo's own and the system's settings.
    fn global_origin(&self, dir: &Path, key: &str) -> Result<Option<String>, String> {
        // Not `--global`: that leaves out `~/.config/git/config` once `~/.gitconfig` exists.
        let out = self.git_run(dir, &["config", "--includes", "--show-scope", "--show-origin", "-z", "--get-all", key])?;
        match out.code {
            Some(0) => {}
            // Not set.
            Some(1) => return Ok(None),
            _ => return Err(format!("git config {key}: {}", out.combined())),
        }
        // Scope, file and value in turn; the last one wins.
        let fields: Vec<&str> = out.stdout.split('\0').collect();
        Ok(fields.as_chunks::<3>().0.iter().rfind(|[scope, ..]| *scope == "global").map(|[_, file, _]| file.to_string()))
    }

    /// Brings the companions in mate's own list to their folders. Assigns what has no folder,
    /// no rule of the user's own, was not taken out with `unlink` and is on the server that exactly
    /// one active folder is set up for; inactive ones do not count. When the active folders have changed, checks its earlier
    /// assignments again, so the order in which folders are set up does not matter. Never touches the
    /// user's own links. One failure does not stop the others.
    pub fn sync_companions(&self) -> Result<CompanionSync, String> {
        let mut report = CompanionSync::default();
        let registered = self.registered_companions();
        let state = self.locked(|| self.companion_state())?;
        if registered.is_empty() && state.auto.is_empty() {
            return Ok(report);
        }
        let views = self.profiles()?;
        let active: Vec<ProfileView> = views.iter().filter(|v| v.applied).cloned().collect();
        let mut folders: Vec<String> = active.iter().map(|v| format!("{} {} {}", v.profile.id, v.profile.directory, v.profile.forge_host.as_deref().unwrap_or(""))).collect();
        folders.sort();
        let auto: Vec<(&String, &ProfileView)> = state.auto.iter().filter_map(|d| Some((d, views.iter().find(|v| v.profile.linked.contains(d))?))).collect();

        // Moved or deleted, and mate no longer lists it: the rule goes too.
        for (dir, _) in &auto {
            if let Some(real) = self.normalize_dir(Path::new(dir))
                && !real.exists()
                && !self.is_registered(&real)
                && let Err(error) = self.unassign(dir)
            {
                report.failed.push(Failed { path: dir.to_string(), error });
            }
        }
        let open: Vec<&PathBuf> = registered.iter().filter(|r| !state.opted_out.contains(&self.stored_dir(r)) && self.containing(&views, r).is_empty()).collect();
        let recheck = !auto.is_empty() && state.folders != folders;
        if open.is_empty() && !recheck {
            return Ok(report);
        }

        let folder = |name: &str| active.iter().find(|v| v.profile.name == name);
        let mut plan: Vec<(&ProfileView, PathBuf)> = vec![];
        let mut checked = true;
        for (dir, now) in auto.iter().filter(|_| recheck) {
            let Some(real) = self.normalize_dir(Path::new(dir)).filter(|r| r.exists()) else { continue };
            let fits = set_up_for(&active, &real);
            let target = match &fits[..] {
                [] => continue,
                [one] if *one == now.profile.name => continue,
                [one] => folder(one),
                _ => None,
            };
            match (self.unassign(dir), target) {
                (Err(error), _) => {
                    checked = false;
                    report.failed.push(Failed { path: dir.to_string(), error });
                }
                (Ok(()), Some(v)) => plan.push((v, real)),
                (Ok(()), None) => report.released.push(Released { path: dir.to_string(), candidates: fits }),
            }
        }
        for real in open {
            if let [one] = &set_up_for(&active, real)[..]
                && let Some(v) = folder(one)
            {
                match self.has_own_rule(real) {
                    Ok(true) => {}
                    Ok(false) => plan.push((v, real.clone())),
                    Err(error) => report.failed.push(Failed { path: self.stored_dir(real), error }),
                }
            }
        }
        for v in &active {
            let reals: Vec<PathBuf> = plan.iter().filter(|(p, _)| p.profile.id == v.profile.id).map(|(_, r)| r.clone()).collect();
            let done = |paths: Vec<String>| paths.into_iter().map(|path| Assigned { path, folder: v.profile.name.clone() });
            // Together, so ~/.gitconfig changes (and is backed up) once. If that fails, one by one.
            if let Ok(paths) = self.assign(&v.profile.id, &reals) {
                report.assigned.extend(done(paths));
                continue;
            }
            for real in &reals {
                match self.assign(&v.profile.id, std::slice::from_ref(real)) {
                    Ok(paths) => report.assigned.extend(done(paths)),
                    Err(error) => report.failed.push(Failed { path: self.stored_dir(real), error }),
                }
            }
        }
        // Otherwise the next sync checks again.
        if checked {
            self.locked(|| self.update_state(|s| s.folders = folders))?;
        }
        Ok(report)
    }

    fn is_registered(&self, real: &Path) -> bool {
        let yaml = fs::read_to_string(self.home.join(".mate/config.yaml")).unwrap_or_default();
        mate_registry(&yaml).iter().any(|p| self.normalize_dir(Path::new(p)).as_deref() == Some(real))
    }

    /// Links for [`Hanko::sync_companions`]. Looks again under the lock: what got a folder or was
    /// taken out since is left alone. Returns the new ones.
    fn assign(&self, profile_id: &str, reals: &[PathBuf]) -> Result<Vec<String>, String> {
        self.locked(|| {
            let state = self.companion_state()?;
            let all = self.store.load()?;
            let taken = |d: &String| state.opted_out.contains(d) || all.iter().any(|p| p.directories().any(|x| x == d));
            let new: Vec<String> = reals.iter().map(|r| self.stored_dir(r)).filter(|d| !taken(d)).collect();
            if new.is_empty() {
                return Ok(new);
            }
            let mut p = self.store.get(profile_id)?;
            p.linked.extend(new.iter().cloned());
            self.save_locked(p)?;
            self.update_state(|s| {
                s.auto.retain(|d| !new.contains(d));
                s.auto.extend(new.iter().cloned());
            })?;
            Ok(new)
        })
    }

    /// Takes back one of hanko's own assignments, unless the user has made it theirs since.
    fn unassign(&self, dir: &str) -> Result<(), String> {
        self.locked(|| {
            if !self.companion_state()?.auto.iter().any(|d| d == dir) {
                return Ok(());
            }
            if let Some(mut p) = self.store.load()?.into_iter().find(|p| p.linked.iter().any(|d| d == dir)) {
                p.linked.retain(|d| d != dir);
                self.save_locked(p)?;
            }
            self.update_state(|s| s.auto.retain(|d| d != dir))
        })
    }

    /// Gives another folder, anywhere on disk, the identity and login of `profile_id`. Moves it
    /// if it was linked to another one. From then on it is the user's choice, hanko keeps it.
    pub fn link(&self, profile_id: &str, path: &Path) -> Result<SaveResult, String> {
        // git compares its rules with the real path, so `<repo>/.mate/companion` has to be resolved.
        // Folder names may come from a foreign repo, line breaks included.
        let shown = |p: &Path| proc::one_line(&p.to_string_lossy());
        let real = self.normalize_dir(path).filter(|p| p.is_dir()).ok_or_else(|| format!("Kein Ordner: {}", shown(path)))?;
        if self.normalize_dir(&self.home).is_some_and(|h| h.starts_with(&real)) {
            return Err(format!("{} enthält dein ganzes Home-Verzeichnis", shown(&real)));
        }
        // The link may have come with a cloned repo and lead anywhere, e.g. to all of `~/code` or
        // to another repo of the user. So the user has to name the real folder.
        let typed = paths::expand_tilde_with(&path.to_string_lossy(), &self.home)?;
        if let Some(link) = symlink_in(&typed, &self.home) {
            return Err(format!(
                "{} führt über einen Link zu {}\nDer Link kann aus einem fremden Repo stammen ({}). Wenn du diesen Ordner meinst, gib ihn direkt an.",
                shown(path),
                proc::one_line(&self.stored_dir(&real)),
                shown(&link)
            ));
        }
        // A rule for it would never match: git goes by the main repo's folder.
        if real.join(".git").exists() && own_git_dir(&real).is_none() {
            return Err(format!("{} ist ein Worktree oder Submodul\nDafür gilt automatisch der Ordner des Haupt-Repos. Ordne bei Bedarf das Haupt-Repo zu.", shown(&real)));
        }
        let dir = self.stored_dir(&real);
        let mut result = self.locked(|| {
            let mut p = self.store.get(profile_id)?;
            let auto = self.companion_state()?.auto.contains(&dir);
            if p.directories().any(|d| self.is_same_dir(&real, d)) {
                if !auto {
                    return Err(format!("{dir} gehört schon zu „{}“", p.name));
                }
                self.update_state(|s| s.auto.retain(|d| *d != dir))?;
                return self.save_locked(p);
            }
            let from = self.store.load()?.into_iter().find(|o| o.linked.iter().any(|d| self.is_same_dir(&real, d)));
            if let Some(from) = &from {
                let mut without = from.clone();
                without.linked.retain(|d| !self.is_same_dir(&real, d));
                self.save_locked(without)?;
            }
            p.linked.push(dir.clone());
            let saved = match (self.save_locked(p), from) {
                (Err(e), Some(from)) => {
                    self.save_locked(from)?;
                    return Err(e);
                }
                (r, _) => r?,
            };
            self.update_state(|s| {
                s.auto.retain(|d| *d != dir);
                s.opted_out.retain(|d| *d != dir);
            })?;
            Ok(saved)
        })?;
        // A folder inside a repo: git goes by the repo's root, only repos of its own below count.
        if !real.join(".git").exists()
            && let Some(git) = self.git_dir(&real).filter(|g| !g.starts_with(&real))
        {
            let root = if git.ends_with(".git") { git.parent().unwrap_or(&git) } else { &git };
            let note = format!("{dir} liegt im Repo {}\nCommits in diesem Repo behalten ihre bisherige Identität. Soll sie wechseln, ordne das ganze Repo zu.", self.stored_dir(root));
            result.warning = Some(result.warning.map_or(note.clone(), |w| format!("{w}\n{note}")));
        }
        Ok(result)
    }

    /// Undoes a link. For a companion this also keeps hanko from assigning it again, even if it
    /// has no folder right now. Works for a folder that no longer exists on disk, too.
    pub fn unlink(&self, path: &Path) -> Result<Unlinked, String> {
        let real = self.normalize_dir(path).ok_or_else(|| format!("Kein Ordner: {}", path.display()))?;
        let dir = self.stored_dir(&real);
        self.locked(|| {
            let from: Option<Profile> = self.store.load()?.into_iter().find(|p| p.linked.iter().any(|d| self.is_same_dir(&real, d)));
            let companion = self.is_registered(&real) || self.companion_state()?.auto.contains(&dir);
            if from.is_none() && !companion {
                return Err(format!("{dir} ist keinem Ordner zusätzlich zugeordnet"));
            }
            let folder = from.as_ref().map(|p| p.name.clone());
            if let Some(mut p) = from {
                p.linked.retain(|d| !self.is_same_dir(&real, d));
                self.save_locked(p)?;
            }
            self.update_state(|s| {
                s.auto.retain(|d| *d != dir);
                if companion && !s.opted_out.contains(&dir) {
                    s.opted_out.push(dir.clone());
                }
            })?;
            Ok(Unlinked { path: dir, folder })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_only_the_companions_block() {
        let yaml = "version: 1\nprojects:\n  - path: /no\ncompanions:\n  # x\n  - path: /a/b\n  - path: \"~/c d\"\n\n  - name: x\n    path: '/e'\n  - path: rel\nother:\n  path: /no\n";
        assert_eq!(mate_registry(yaml), ["/a/b", "~/c d", "/e"]);
        assert_eq!(mate_registry("companions:\n- path: /a\nx: 1\n- path: /no\n"), ["/a"]);
        assert!(mate_registry("companions: []\nprojects:\n  - path: /no\n").is_empty());
    }

    #[test]
    fn server_comes_from_origin_or_the_only_remote() {
        for (url, host) in [
            ("ssh://git@SSH.git.x.de:22222/a/b.git", Some("ssh.git.x.de")),
            ("git@git.x.de:a/b.git", Some("git.x.de")),
            ("https://u:p@git.x.de/a", Some("git.x.de")),
            ("/local/repo", None),
            ("../a:b", None),
            ("file:///x", None),
        ] {
            assert_eq!(url_host(url).as_deref(), host, "{url}");
        }
        let remote = |n: &str, h: &str| format!("[remote \"{n}\"]\n\turl = git@{h}:x\n\tfetch = +refs/heads/*:refs/remotes/{n}/*\n");
        let fork = format!("[core]\n\tbare = false\n{}{}[branch \"main\"]\n\turl = git@no:x\n", remote("upstream", "up"), remote("origin", "mine"));
        assert_eq!(server_in(&fork).as_deref(), Some("mine"));
        assert_eq!(server_in(&remote("gitlab", "a")).as_deref(), Some("a"));
        assert_eq!(server_in(&(remote("x", "a") + &remote("y", "b"))), None);
    }

    /// An unpacked repo cannot make hanko wait forever or fill the memory.
    #[test]
    fn reads_only_small_regular_files() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join(".git/config");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        let ok = "[remote \"origin\"]\n\turl = git@x.de:a/b\n";
        fs::write(&config, ok).unwrap();
        assert_eq!(server_of(tmp.path()).as_deref(), Some("x.de"));
        fs::write(&config, format!("{ok}#{}", "x".repeat(1 << 20))).unwrap();
        assert_eq!(server_of(tmp.path()), None);
        fs::remove_file(&config).unwrap();
        std::os::unix::fs::symlink("/dev/zero", &config).unwrap();
        assert_eq!(server_of(tmp.path()), None);
        fs::remove_dir_all(tmp.path().join(".git")).unwrap();
        assert!(std::process::Command::new("/usr/bin/mkfifo").arg(tmp.path().join(".git")).status().unwrap().success());
        assert_eq!(server_of(tmp.path()), None);
    }

    /// Bare repo plus worktrees is a repo of its own; worktrees and forged `.git` files are not.
    #[test]
    fn tells_own_repos_from_worktrees() {
        let tmp = tempfile::tempdir().unwrap();
        let t = fs::canonicalize(tmp.path()).unwrap();
        for d in ["proj/.bare", "main/.git/worktrees/wt", "wt", "forged"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        fs::write(t.join("proj/.git"), "gitdir: ./.bare\n").unwrap();
        fs::write(t.join("wt/.git"), format!("gitdir: {}\n", t.join("main/.git/worktrees/wt").display())).unwrap();
        std::os::unix::fs::symlink(t.join("main/.git"), t.join("forged/.git")).unwrap();
        assert_eq!(own_git_dir(&t.join("proj")), Some(t.join("proj/.bare")));
        assert_eq!(own_git_dir(&t.join("main")), Some(t.join("main/.git")));
        assert_eq!(git_dir_of(&t.join("wt")), Some(t.join("main/.git/worktrees/wt")));
        assert!(own_git_dir(&t.join("wt")).is_none() && own_git_dir(&t.join("forged")).is_none() && own_git_dir(&t).is_none());
    }
}
