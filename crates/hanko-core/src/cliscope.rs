//! glab/gh logins per folder instead of globally.
//!
//! Every folder gets its own glab/gh config directory below hanko's data
//! folder (`cli/<profile-id>/<gh|glab>`). Tokens stay where glab and gh put
//! them, in the macOS keychain; these directories hold no secrets.
//!
//! In the terminal, small wrapper scripts (`bin/gh`, `bin/glab`) pick the
//! directory from the current folder via `folders.tsv` and then run the real
//! binary. In a git worktree the main repo's folder counts, wherever the worktree is, as it
//! does for git's own `gitdir:` rules. Outside all folders they use an empty directory, so there is no
//! login at all. `bin/hanko` links to the hanko binary itself, so the CLI comes along.
//! Links in `~/.local/bin` bring them into `PATH`, no shell file is touched. Where that folder
//! does not come first, a marked `PATH` line in the shell files ([`SHELL_FILES`]) is the
//! fallback; hanko writes it only on request and backs the files up first.
//!
//! Keychain caveat: glab stores one token per server, whatever the config
//! directory. Folders (and the global config) on the same server therefore
//! share it: all folders on one GitLab server use the same account
//! (`account_conflicts`), and a logout keeps what others still use (`release`).
//! GitHub folders don't have that limit: each keeps its own token in hanko's
//! keychain entry ([`keychain`]), which the `gh` wrapper hands over as
//! `GH_TOKEN`. gh's own keychain entries (one per server and account) only
//! matter for older folder logins and the global config.

use crate::forge::{self, AuthStatus, Cfg, Forge};
use crate::profiles::{self, Profile};
use crate::{fsutil, gh, gitconfig, glab, keychain, paths};
use serde::Serialize;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const BEGIN: &str = "# >>> hanko >>>";
pub const END: &str = "# <<< hanko <<<";
const NONE: &str = "none";

/// zsh reads `.zshenv` always, `.zprofile` in login shells and `.zshrc` in interactive ones.
/// All three are needed: scripts and coding agents run `zsh -c` or `zsh -lc`, which skip
/// `.zshrc`, and in login shells `/etc/zprofile` and `brew shellenv` (in `.zprofile`) put
/// their folders in front of what `.zshenv` set.
/// `.profile` does the same for login shells of sh and bash.
pub const SHELL_FILES: [&str; 4] = [".zshenv", ".zprofile", ".zshrc", ".profile"];
/// bash reads only the first of these instead of `.profile`. hanko never creates them:
/// that would switch the user's `.profile` off.
const BASH_FILES: [&str; 2] = [".bash_profile", ".bash_login"];

#[derive(Clone)]
pub struct CliScope {
    /// hanko's data folder (`~/Library/Application Support/io.github.timosg.hanko`).
    pub base: PathBuf,
    pub home: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WrapperStatus {
    /// `bin/gh` and `bin/glab` exist.
    pub installed: bool,
    /// gh and glab in `link_dir` lead to the wrappers.
    pub shell: bool,
    /// Shell files with hanko's `PATH` line (fallback, or from an older version).
    pub shell_files: Vec<String>,
    pub bin_dir: String,
    pub link_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WrapperChange {
    pub status: WrapperStatus,
    /// Backups of the shell files that were changed.
    pub backups: Vec<String>,
    /// Shells that still find another gh first (see `missing_shells`).
    pub missing: Vec<String>,
}

impl CliScope {
    pub fn bin_dir(&self) -> PathBuf {
        self.base.join("bin")
    }

    fn map_file(&self) -> PathBuf {
        self.base.join("folders.tsv")
    }

    fn has_shell_block(&self, name: &str) -> bool {
        fs::read_to_string(fsutil::resolve_target(&self.home.join(name))).is_ok_and(|s| has_block(&s))
    }

    /// The files that need the block: [`SHELL_FILES`] plus the one bash prefers, if there is one.
    fn shell_files(&self) -> Vec<&'static str> {
        let bash = BASH_FILES.into_iter().find(|f| self.home.join(f).exists());
        SHELL_FILES.into_iter().chain(bash).collect()
    }

    /// At least one shell file has hanko's block, e.g. only `~/.zshrc` from older versions.
    pub fn any_shell_block(&self) -> bool {
        SHELL_FILES.iter().chain(&BASH_FILES).any(|f| self.has_shell_block(f))
    }

    fn folder_dir(&self, profile_id: &str, forge: Forge) -> Result<PathBuf, String> {
        if !profiles::is_valid_id(profile_id) {
            return Err(format!("Invalid profile ID {profile_id:?}"));
        }
        Ok(self.base.join("cli").join(profile_id).join(forge.cli()))
    }

    /// The folder's own config for this CLI. Does not create anything.
    pub fn folder_cfg(&self, profile_id: &str, forge: Forge) -> Result<Cfg, String> {
        Ok(Cfg::Folder(self.folder_dir(profile_id, forge)?))
    }

    /// Like `folder_cfg`, creating the directory (0700). Only for a login.
    pub fn ensure_folder_cfg(&self, profile_id: &str, forge: Forge) -> Result<Cfg, String> {
        let dir = self.folder_dir(profile_id, forge)?;
        ensure_private_dir(&dir)?;
        Ok(Cfg::Folder(dir))
    }

    /// The folder has its own glab/gh config directory.
    pub fn has_folder_cfg(&self, profile_id: &str, forge: Forge) -> bool {
        self.folder_dir(profile_id, forge).is_ok_and(|d| d.is_dir())
    }

    /// The folder has a glab/gh login to remove: its config directory, or
    /// (GitHub) its token in hanko's keychain entry. Errors count as yes.
    pub fn has_folder_login(&self, p: &Profile) -> bool {
        let Some(forge) = p.forge else { return false };
        self.has_folder_cfg(&p.id, forge) || forge == Forge::Github && keychain::exists(&p.id).unwrap_or(true)
    }

    /// Deletes all of the folder's config directories (not the keychain entries).
    pub fn remove_folder_dirs(&self, profile_id: &str) -> Result<(), String> {
        let dir = self.base.join("cli").join(profile_id);
        if !profiles::is_valid_id(profile_id) || !dir.exists() {
            return Ok(());
        }
        fs::remove_dir_all(&dir).map_err(|e| format!("Could not delete {}: {e}", dir.display()))
    }

    /// The folder's login. Without a config directory there is none, and
    /// glab/gh are not even asked (they would create the directory).
    pub fn folder_status(&self, p: &Profile) -> Result<AuthStatus, String> {
        let (Some(forge), Some(host)) = (p.forge, p.forge_host.as_deref()) else {
            return Err(format!("“{}” has no sign-in (GitLab/GitHub) set up", p.name));
        };
        if forge == Forge::Github
            && let Some(mut token) = keychain::read(&p.id)?
        {
            let st = self.ensure_folder_cfg(&p.id, forge).and_then(|cfg| gh::status_as(&cfg, host, Some(&token)));
            forge::wipe(&mut token);
            return st;
        }
        if !self.has_folder_cfg(&p.id, forge) {
            return Ok(AuthStatus::logged_out(forge, host));
        }
        forge::status(&self.folder_cfg(&p.id, forge)?, forge, host)
    }

    /// Logins of all other folders on `forge`/`host` (not `except`), plus
    /// the global one if `global`. Errors count: guessing "unused" could
    /// delete a token someone still needs.
    fn other_logins(&self, forge: Forge, host: &str, except: Option<&str>, profiles: &[Profile], global: bool) -> Result<Vec<(String, AuthStatus)>, String> {
        let mut out = vec![];
        for o in profiles {
            if Some(o.id.as_str()) == except || o.forge != Some(forge) || o.forge_host.as_deref() != Some(host) {
                continue;
            }
            let st = self.folder_status(o).map_err(|e| format!("Could not check the sign-in of “{}”: {e}", o.name))?;
            out.push((format!("“{}”", o.name), st));
        }
        if global {
            out.push(("the global sign-in".into(), forge::status(&Cfg::Global, forge, host)?));
        }
        Ok(out)
    }

    /// Folders on `host` already logged in with an account other than `login`.
    /// glab keeps one token per server; gh keeps one per account plus the active
    /// one per server, which every config reads. Either way a second account on
    /// the server would silently switch the other folders to `login`'s token,
    /// and logging it out later would take theirs with it.
    /// GitHub folders keep their own token and never conflict.
    pub fn account_conflicts(&self, forge: Forge, p: &Profile, host: &str, login: &str, profiles: &[Profile]) -> Result<Vec<String>, String> {
        if forge == Forge::Github {
            return Ok(vec![]);
        }
        Ok(other_accounts(self.other_logins(forge, host, Some(&p.id), profiles, false)?, login))
    }

    /// Writes `folders.tsv` for the wrappers: absolute folder (with `/`),
    /// profile id and GitHub server (for the token's variable), most specific first. Both the path as written and the
    /// resolved one (symlinks), since the wrapper compares with `pwd -P`.
    pub fn write_map(&self, profiles: &[Profile]) -> Result<(), String> {
        fs::create_dir_all(&self.base).map_err(|e| format!("Could not create {}: {e}", self.base.display()))?;
        fsutil::write_atomic(&self.map_file(), render_map(profiles, &self.home).as_bytes())
    }

    pub fn status(&self) -> WrapperStatus {
        let installed = ["gh", "glab"].iter().all(|t| self.bin_dir().join(t).is_file());
        WrapperStatus {
            installed,
            shell: self.links().iter().filter(|(l, _)| !l.ends_with("hanko")).all(|(l, t)| is_link_to(l, t)),
            shell_files: SHELL_FILES.iter().chain(&BASH_FILES).filter(|f| self.has_shell_block(f)).map(|f| format!("~/{f}")).collect(),
            link_dir: paths::contract_tilde_with(&self.link_dir().to_string_lossy(), &self.home),
            bin_dir: paths::contract_tilde_with(&self.bin_dir().to_string_lossy(), &self.home),
        }
    }

    /// (Re)writes both wrappers with the current location of the real
    /// binaries. Cheap, so it runs on every start once installed.
    pub fn write_wrappers(&self) -> Result<(), String> {
        let bin = self.bin_dir();
        fs::create_dir_all(&bin).map_err(|e| format!("Could not create {}: {e}", bin.display()))?;
        for forge in [Forge::Github, Forge::Gitlab] {
            let tool = forge.cli();
            let real = paths::resolve_bin(tool).ok();
            let path = bin.join(tool);
            // With a wrong `HANKO_DATA_DIR` this could be the real gh.
            if fs::symlink_metadata(&path).is_ok() && !is_own_wrapper(&path) {
                return Err(format!("{} does not belong to hanko and will not be overwritten. Is HANKO_DATA_DIR set correctly?", path.display()));
            }
            fsutil::write_atomic(&path, wrapper_script(forge, real.as_deref(), &self.base).as_bytes())?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        // Outside all folders: empty configs, i.e. not logged in.
        for forge in [Forge::Github, Forge::Gitlab] {
            ensure_private_dir(&self.base.join("cli").join(NONE).join(forge.cli()))?;
        }
        self.link_cli(&bin)
    }

    /// `bin/hanko` -> the running hanko binary (the app's, or an installed CLI), so
    /// what brings the glab/gh wrappers into `PATH` also brings the `hanko` command.
    /// Only for hanko's own binaries (`hanko-app` is the one `tauri dev` runs), never for test runners.
    fn link_cli(&self, bin: &Path) -> Result<(), String> {
        // Resolved: started through one of its own links, `bin/hanko` would end up pointing at itself.
        let Ok(exe) = std::env::current_exe().and_then(fs::canonicalize).map(paths::upgrade_safe) else { return Ok(()) };
        if exe.file_name().is_none_or(|n| n != "hanko" && n != "hanko-app") {
            return Ok(());
        }
        let link = bin.join("hanko");
        if fs::read_link(&link).is_ok_and(|t| t == exe) {
            return Ok(());
        }
        match fs::symlink_metadata(&link) {
            Ok(m) if !m.file_type().is_symlink() => return Err(format!("{} does not belong to hanko and will not be overwritten", link.display())),
            Ok(_) => fs::remove_file(&link).map_err(|e| format!("Could not replace {}: {e}", link.display()))?,
            Err(_) => {}
        }
        std::os::unix::fs::symlink(&exe, &link).map_err(|e| format!("Could not create {}: {e}", link.display()))
    }

    /// Wrappers plus links to them in `~/.local/bin`. With `shell_files` also the `PATH` line in
    /// the shell files (backup first). Without it, a line from an older version goes once the
    /// links alone are enough; otherwise it stays.
    pub fn install(&self, profiles: &[Profile], shell_files: bool) -> Result<WrapperChange, String> {
        self.check_links()?;
        self.write_wrappers()?;
        self.write_map(profiles)?;
        self.make_links()?;
        let mut backups = vec![];
        if shell_files {
            let line = format!("export PATH=\"{}:$PATH\"", shell_path(&self.bin_dir(), &self.home));
            backups = self.edit_shell_files(Some(&line))?;
        } else if self.any_shell_block() {
            let bin = self.bin_dir();
            let links_suffice = self.shell_paths().iter().all(|(_, path)| {
                path.as_ref().is_some_and(|p| first_with_gh(p, Some(&bin)).is_some_and(|d| same_dir(&d, &self.link_dir())))
            });
            if links_suffice {
                backups = self.edit_shell_files(None)?;
            }
        }
        Ok(WrapperChange { status: self.status(), backups, missing: self.missing_shells() })
    }

    /// Removes links, `PATH` lines (backup first) and wrappers. Folder
    /// configs stay, so a later install picks the logins up again.
    pub fn uninstall(&self) -> Result<WrapperChange, String> {
        let backups = self.edit_shell_files(None)?;
        self.remove_links()?;
        self.remove_wrappers()?;
        Ok(WrapperChange { status: self.status(), backups, missing: vec![] })
    }

    /// `~/.local/bin`, the usual place for a user's own programs.
    pub fn link_dir(&self) -> PathBuf {
        self.home.join(".local/bin")
    }

    /// `(link, target)`; empty if `HANKO_DATA_DIR` puts the wrappers there themselves.
    fn links(&self) -> Vec<(PathBuf, PathBuf)> {
        if same_dir(&self.link_dir(), &self.bin_dir()) {
            return vec![];
        }
        ["gh", "glab", "hanko"].iter().map(|t| (self.link_dir().join(t), self.bin_dir().join(t))).collect()
    }

    pub fn any_link(&self) -> bool {
        self.links().iter().any(|(l, t)| is_link_to(l, t))
    }

    /// Someone else's gh or glab in `~/.local/bin` is never replaced.
    fn check_links(&self) -> Result<(), String> {
        for (link, target) in self.links() {
            if !link.ends_with("hanko") && fs::symlink_metadata(&link).is_ok() && !is_link_to(&link, &target) {
                return Err(format!("{} does not belong to hanko and will not be overwritten", link.display()));
            }
        }
        Ok(())
    }

    fn make_links(&self) -> Result<(), String> {
        let dir = self.link_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        for (link, target) in self.links() {
            // An own `hanko` there (e.g. a copied CLI) stays; `bin/hanko` is missing in test runs.
            if fs::symlink_metadata(&link).is_err() && fs::symlink_metadata(&target).is_ok() {
                std::os::unix::fs::symlink(&target, &link).map_err(|e| format!("Could not create {}: {e}", link.display()))?;
            }
        }
        Ok(())
    }

    fn remove_links(&self) -> Result<(), String> {
        for (link, target) in self.links() {
            if is_link_to(&link, &target) {
                fs::remove_file(&link).map_err(|e| format!("Could not delete {}: {e}", link.display()))?;
            }
        }
        Ok(())
    }

    /// Shells that don't reach hanko's gh first. Starts them for real, since only
    /// the user's own files decide the order. A shell that gave no answer is not listed.
    pub fn missing_shells(&self) -> Vec<String> {
        let ours = [self.link_dir(), self.bin_dir()];
        self.shell_paths()
            .into_iter()
            .filter(|(_, path)| path.as_ref().is_some_and(|p| !first_with_gh(p, None).is_some_and(|d| ours.iter().any(|o| same_dir(&d, o)))))
            .map(|(name, _)| name)
            .collect()
    }

    /// `PATH` in a terminal window (`zsh -lic`) and as scripts and coding agents get it.
    fn shell_paths(&self) -> Vec<(String, Option<String>)> {
        std::thread::scope(|s| {
            let runs: Vec<_> = [("zsh", "-lic"), ("zsh", "-lc"), ("bash", "-lc")]
                .into_iter()
                .filter(|(sh, _)| Path::new("/bin").join(sh).exists())
                .map(|(sh, flags)| (format!("{sh} {flags}"), s.spawn(move || probe_path(sh, flags, &self.home))))
                .collect();
            runs.into_iter().map(|(name, r)| (name, r.join().ok().flatten())).collect()
        })
    }

    /// Deletes only what hanko put into `bin/`, never the folder recursively: its location can
    /// come from `HANKO_DATA_DIR` (with `~` it would be the user's own `~/bin`).
    fn remove_wrappers(&self) -> Result<(), String> {
        let bin = self.bin_dir();
        let Ok(entries) = fs::read_dir(&bin) else { return Ok(()) };
        for path in entries.filter_map(Result::ok).map(|e| e.path()) {
            if is_own_bin_entry(&path) {
                fs::remove_file(&path).map_err(|e| format!("Could not delete {}: {e}", path.display()))?;
            }
        }
        // Only an empty folder goes; anything else in there is not hanko's.
        match fs::remove_dir(&bin) {
            Err(e) if e.kind() != std::io::ErrorKind::DirectoryNotEmpty => Err(format!("Could not delete {}: {e}", bin.display())),
            _ => Ok(()),
        }
    }

    /// Sets (or with `None` removes) hanko's block in all shell files. Every file is read and
    /// checked before the first write, so a broken marker in one leaves all of them unchanged.
    fn edit_shell_files(&self, line: Option<&str>) -> Result<Vec<String>, String> {
        let mut edits = vec![];
        let names = if line.is_some() { self.shell_files() } else { SHELL_FILES.into_iter().chain(BASH_FILES).collect() };
        for name in names {
            let file = self.home.join(name);
            let target = fsutil::resolve_target(&file);
            let old = match fs::read_to_string(&target) {
                Ok(s) => Some(s),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("Could not read ~/{name}: {e}")),
            };
            let text = old.as_deref().unwrap_or("");
            if line.is_none() && !has_block(text) {
                continue;
            }
            let new = with_block(text, line).map_err(|e| format!("~/{name}: {e}"))?;
            if old.as_deref() != Some(new.as_str()) {
                edits.push((file, target, old.is_some(), new));
            }
        }
        let mut backups = vec![];
        for (file, target, existed, new) in edits {
            // Nothing but hanko's block was in there: the file goes with it.
            if new.is_empty() && file == target {
                fs::remove_file(&file).map_err(|e| format!("Could not delete {}: {e}", file.display()))?;
                continue;
            }
            // Backup next to the file in the home folder, even if it links into a dotfiles repo.
            if existed {
                let b = gitconfig::backup_file(&file)?;
                backups.push(paths::contract_tilde_with(&b.to_string_lossy(), &self.home));
            }
            fsutil::write_atomic(&target, new.as_bytes())?;
        }
        Ok(backups)
    }

    /// Logs a folder out and deletes its config directory. Keychain entries
    /// another folder or the global config still uses stay (see `release`).
    pub fn folder_logout(&self, p: &Profile, profiles: &[Profile]) -> Result<(), String> {
        let (Some(forge), Some(host)) = (p.forge, p.forge_host.as_deref()) else { return Ok(()) };
        if self.has_folder_cfg(&p.id, forge) {
            self.release_shared(p, forge, host, profiles)?;
            let dir = self.folder_dir(&p.id, forge)?;
            fs::remove_dir_all(&dir).map_err(|e| format!("Could not delete {}: {e}", dir.display()))?;
        }
        // Last: until here a failed step leaves the folder logged in, so a retry finds everything.
        if forge == Forge::Github {
            keychain::delete(&p.id)?;
        }
        Ok(())
    }

    /// `folder_logout` for a folder that goes away or changes its server, so there is no second
    /// try: hanko's own token is deleted even if glab/gh fail (e.g. no longer installed).
    pub fn folder_purge(&self, p: &Profile, profiles: &[Profile]) -> Result<(), String> {
        let logout = self.folder_logout(p, profiles);
        if logout.is_err() && p.forge == Some(Forge::Github) {
            keychain::delete(&p.id).map_err(|e| format!("{}\n{e}", logout.as_ref().unwrap_err()))?;
        }
        logout
    }

    /// Takes the folder's config off glab/gh's shared keychain entries: deletes
    /// those nobody else uses and makes the config forget the server.
    /// For GitHub folders these are older logins (before the folder's own token).
    pub fn release_shared(&self, p: &Profile, forge: Forge, host: &str, profiles: &[Profile]) -> Result<(), String> {
        if !self.has_folder_cfg(&p.id, forge) {
            return Ok(());
        }
        let cfg = self.folder_cfg(&p.id, forge)?;
        // Without the folder's own token: only what glab/gh have stored.
        let own = forge::status(&cfg, forge, host)?;
        if !own.has_login() {
            return Ok(());
        }
        let others: Vec<AuthStatus> = self.other_logins(forge, host, Some(&p.id), profiles, true)?.into_iter().map(|(_, s)| s).collect();
        match release(forge, &own, &others) {
            Release::Keep if forge == Forge::Gitlab => glab::forget(&cfg, host),
            Release::Keep => gh::forget(&cfg, host),
            Release::Server => glab::remove(&cfg, host),
            Release::Accounts(logins) => {
                self.gh_logout(&cfg, host, &logins, profiles, None)?;
                gh::forget(&cfg, host)
            }
        }
    }

    /// Logs accounts out of gh. A token that a folder has taken over (or `incoming`) is only
    /// removed here and not revoked, or the folder's login would end with it.
    fn gh_logout(&self, cfg: &Cfg, host: &str, logins: &[String], profiles: &[Profile], incoming: Option<&str>) -> Result<(), String> {
        let mut used: Vec<String> = incoming.map(str::to_string).into_iter().collect();
        for p in profiles.iter().filter(|p| p.forge == Some(Forge::Github) && p.forge_host.as_deref() == Some(host)) {
            used.extend(keychain::read(&p.id)?);
        }
        let result = logins.iter().try_for_each(|l| {
            // Unreadable counts as used: not revoking is the harmless mistake.
            let in_use = !used.is_empty()
                && gh::token(cfg, host, Some(l)).map_or(true, |(mut t, _)| {
                    let hit = used.contains(&t);
                    forge::wipe(&mut t);
                    hit
                });
            gh::logout(cfg, host, l, !in_use)
        });
        used.iter_mut().for_each(forge::wipe);
        result
    }

    /// Removes a login from glab/gh's global config. Keychain entries a
    /// folder still uses stay; the global config just forgets the server.
    /// `incoming`: a token about to be stored for a folder, which has to stay valid.
    pub fn global_logout(&self, forge: Forge, host: &str, profiles: &[Profile], incoming: Option<&str>) -> Result<(), String> {
        let own = forge::status(&Cfg::Global, forge, host)?;
        let others: Vec<AuthStatus> = self.other_logins(forge, host, None, profiles, false)?.into_iter().map(|(_, s)| s).collect();
        match release(forge, &own, &others) {
            Release::Keep if forge == Forge::Gitlab => glab::forget(&Cfg::Global, host),
            Release::Keep => gh::forget(&Cfg::Global, host),
            Release::Server => glab::remove(&Cfg::Global, host),
            Release::Accounts(logins) => {
                self.gh_logout(&Cfg::Global, host, &logins, profiles, incoming)?;
                // Accounts a folder shares are still listed; drop them from the config only.
                if logins.len() < own.accounts.len() { gh::forget(&Cfg::Global, host) } else { Ok(()) }
            }
        }
    }
}

/// The logins (`(folder, status)`) that use an account other than `login`, for display.
fn other_accounts(logins: Vec<(String, AuthStatus)>, login: &str) -> Vec<String> {
    logins
        .into_iter()
        // A token the server refuses anyway loses nothing. Counting it would block the new sign-in
        // of folders that share one expired token.
        .filter(|(_, st)| !glab::token_rejected(st))
        .filter(|(_, st)| st.has_login() && (st.user.as_deref() != Some(login) || st.accounts.iter().any(|a| a.login != login)))
        .map(|(name, st)| format!("{name} (as {})", st.user.unwrap_or_else(|| "unknown".into())))
        .collect()
}

/// What logging one config out of a server may delete from the keychain.
#[derive(Debug, PartialEq, Eq)]
pub enum Release {
    /// Another config uses the entry: only this config forgets the server.
    Keep,
    /// glab: the server's token (`glab auth logout`).
    Server,
    /// gh: these accounts' tokens; the config's other accounts are shared.
    Accounts(Vec<String>),
}

/// `own`: the config being logged out; `others`: every other config on the
/// same server. glab has one token per server, used by anyone logged in
/// there; gh has one per account.
pub fn release(forge: Forge, own: &AuthStatus, others: &[AuthStatus]) -> Release {
    match forge {
        Forge::Gitlab if others.iter().any(AuthStatus::has_login) => Release::Keep,
        // Even without a readable user (expired token) the entry may exist.
        Forge::Gitlab => Release::Server,
        Forge::Github => {
            // A folder's own token (`shared: false`) is not in gh's entries.
            let free: Vec<String> = own
                .accounts
                .iter()
                .filter(|a| a.shared)
                .map(|a| a.login.clone())
                .filter(|l| !others.iter().any(|o| o.accounts.iter().any(|a| a.shared && &a.login == l)))
                .collect();
            if free.is_empty() { Release::Keep } else { Release::Accounts(free) }
        }
    }
}

/// How every generated wrapper starts (see `wrapper_script_with`): proof that hanko wrote it.
const WRAPPER_HEADER: &str = "#!/bin/sh\n# hanko: runs ";
/// The same up to hanko 0.4. Still recognised, so an update can replace those wrappers.
const LEGACY_WRAPPER_HEADER: &str = "#!/bin/sh\n# hanko: startet ";

fn is_own_wrapper(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.starts_with(WRAPPER_HEADER) || s.starts_with(LEGACY_WRAPPER_HEADER))
}

/// hanko put this into `bin/`: a wrapper, the link to its own binary, or a temp file of them.
pub(crate) fn is_own_bin_entry(path: &Path) -> bool {
    match path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().as_str() {
        "gh" | "glab" => is_own_wrapper(path),
        "hanko" => fs::read_link(path).is_ok_and(|t| t.file_name().is_some_and(|n| n == "hanko" || n == "hanko-app")),
        // Left over from an interrupted `write_atomic`.
        n => (n.starts_with(".gh.tmp-") || n.starts_with(".glab.tmp-")) && is_own_wrapper(path),
    }
}

fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| format!("{}: {e}", dir.display()))
}

/// `$HOME/...` for paths below home, so the line works after a rename of
/// the user folder and reads naturally in the shell files. Goes inside double quotes:
/// `"`, `$`, `` ` `` and `\` in the path (e.g. from `HANKO_DATA_DIR`) are escaped,
/// so the line can never run anything.
fn shell_path(p: &Path, home: &Path) -> String {
    let esc = |s: &str| s.chars().fold(String::new(), |mut out, c| {
        if matches!(c, '"' | '$' | '`' | '\\') {
            out.push('\\');
        }
        out.push(c);
        out
    });
    let t = paths::contract_tilde_with(&p.to_string_lossy(), home);
    match t.strip_prefix("~/") {
        Some(rest) => format!("$HOME/{}", esc(rest)),
        None => esc(&t),
    }
}

pub fn render_map(profiles: &[Profile], home: &Path) -> String {
    let mut rows: Vec<(String, &str, &str)> = vec![];
    for p in profiles {
        let mut dirs = vec![];
        for abs in p.directories().filter_map(|d| paths::expand_tilde_with(d, home).ok()) {
            dirs.push(abs.to_string_lossy().into_owned());
            if let Ok(real) = fs::canonicalize(&abs) {
                dirs.push(real.to_string_lossy().into_owned());
            }
        }
        // Validated hostnames: no tabs, newlines or shell syntax.
        let host = match p.forge {
            Some(Forge::Github) => p.forge_host.as_deref().unwrap_or(""),
            _ => "",
        };
        for mut d in dirs {
            if !d.ends_with('/') {
                d.push('/');
            }
            if !d.contains(['\t', '\n']) && !rows.iter().any(|(x, _, _)| *x == d) {
                rows.push((d, p.id.as_str(), host));
            }
        }
    }
    // Most specific first: the wrapper takes the first match.
    rows.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    rows.iter()
        .map(|(d, id, host)| if host.is_empty() { format!("{d}\t{id}\n") } else { format!("{d}\t{id}\t{host}\n") })
        .collect()
}

fn is_link_to(link: &Path, target: &Path) -> bool {
    fs::read_link(link).is_ok_and(|t| t == target)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// First folder in `path` with a gh, leaving out `skip`.
fn first_with_gh(path: &str, skip: Option<&Path>) -> Option<PathBuf> {
    std::env::split_paths(path).filter(|d| !skip.is_some_and(|s| same_dir(d, s))).find(|d| d.join("gh").is_file())
}

/// `PATH` after the shell read its startup files, beginning like an app started from the Dock.
/// The answer comes through a file: a daemon started in there could keep a pipe open forever.
fn probe_path(shell: &str, flags: &str, home: &Path) -> Option<String> {
    use std::process::{Command, Stdio};
    let out = std::env::temp_dir().join(format!("hanko-path-{}", uuid::Uuid::new_v4()));
    let mut child = Command::new(Path::new("/bin").join(shell))
        .args([flags, "printf %s \"$PATH\" > \"$HANKO_PROBE\""])
        .env_clear()
        .env("HOME", home)
        .env("USER", std::env::var_os("USER").unwrap_or_default())
        .env("TERM", "dumb")
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("HANKO_PROBE", &out)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if start.elapsed().as_secs() >= 10 {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let path = fs::read_to_string(&out).ok().filter(|p| !p.is_empty());
    let _ = fs::remove_file(&out);
    path
}

fn has_block(text: &str) -> bool {
    text.lines().any(|l| l.trim() == BEGIN)
}

/// Replaces (or with `None` removes) hanko's marked block in a shell file.
/// A start marker without an end marker is an error: everything after it
/// would otherwise be dropped from the file.
pub fn with_block(text: &str, line: Option<&str>) -> Result<String, String> {
    let mut out: Vec<&str> = vec![];
    let mut inside = false;
    for l in text.lines() {
        match l.trim() {
            BEGIN if inside => return Err("hanko start marker twice without an end marker. Please clean it up by hand.".into()),
            BEGIN => inside = true,
            END if inside => inside = false,
            _ if !inside => out.push(l),
            _ => {}
        }
    }
    if inside {
        return Err(format!("“{BEGIN}” without “{END}”. Please clean it up by hand. Nothing was changed."));
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut s = out.join("\n");
    if let Some(line) = line {
        if !s.is_empty() {
            s.push_str("\n\n");
        }
        s.push_str(&format!("{BEGIN}\n# glab/gh only with the sign-in of the current folder (managed by hanko)\n{line}\n{END}"));
    }
    if !s.is_empty() {
        s.push('\n');
    }
    Ok(s)
}

/// gh sends `GH_ENTERPRISE_TOKEN` to every server that is not GitHub's own cloud, so one
/// pasted link (`gh pr view https://evil.example/…`) would hand the token to a stranger.
/// Defines `guard "$@"`: exits if an argument or `GH_REPO` names a server the folder's token must
/// not go to, and `credential "$@"`: the same for the host git asks `gh auth git-credential` about.
///
/// `strict=1` (Enterprise Server): every server but `$host` and GitHub's cloud is refused.
/// Otherwise gh keeps the token to the cloud itself. In both cases also refused: the token's own
/// server or the cloud over `http` or on another port, `github.localhost`, and a server for which gh would use a global login that
/// is still in the keychain (`global_login`), i.e. another identity than the folder's.
///
/// Values of pure text flags (`--body`, `--title`, …) may contain any link. Foreign git
/// remotes need no check: gh ignores them because of `GH_HOST`.
///
/// The arguments are read the way gh reads them: `names` finds the subcommand like cobra
/// does, `flags`, `BOOLS` and `VALUES` say which flags take a value (from `gh help reference`
/// of gh 2.107). Where gh expects a repo, any `HOST/OWNER/REPO` counts. Where it expects
/// branches, paths or search terms, only URLs do. Commands not listed (newer gh) are checked
/// for URLs and `HOST/OWNER/REPO` with a dot; after a flag not listed, the next argument is
/// checked both as its value and as an argument of its own.
/// Not covered: hosts hidden in gh aliases and extensions.
const HOST_GUARD: &str = r#"lower() { printf '%s' "$1" | LC_ALL=C /usr/bin/tr 'A-Z' 'a-z'; }
foreign() { # HOST[:port], exactly as gh would put it into a web address
  h=$(lower "$1"); other=$h; why=server; mine=
  case "$h" in
    ''|*[!a-z0-9.:-]*)
      # `evil.example#@$host` is evil.example to gh. No real server has such a name.
      if [ -n "$strict" ]; then return 0; fi
      case "$h" in *[#?@%\\]*) return 0 ;; esac
      return 1 ;;
  esac
  name=${h%%:*}; port=${h#"$name"}
  case "$name" in # as gh sums them up
    *.github.com) name=github.com ;;
    *.ghe.com) tenant=${name%.ghe.com}; name=${tenant##*.}.ghe.com ;;
  esac
  # gh's own test server, reached over plain http with GH_TOKEN.
  case "$name" in github.localhost|*.github.localhost) return 0 ;; esac
  # Also the cloud from an Enterprise folder: to gh, `github.com:80` is one more Enterprise Server.
  case "$name" in github.com|*.ghe.com|"$host") mine=1 ;; esac
  if [ -n "$mine" ]; then
    case "$port" in ''|:|:443) ;; *) why=port; return 0 ;; esac
  fi
  if [ "$name" = "$host" ]; then return 1; fi
  case "$strict:$name" in :*|1:github.com|1:*.ghe.com) ;; *) return 0 ;; esac
  # The folder's token is not for this server. gh would take a global login for it, if one is left.
  if [ "$cmd:$sub" = auth:login ]; then return 1; fi
  if /usr/bin/grep -qxF "$name:" "$base/cli/$profile/gh/hosts.yml" 2>/dev/null; then return 1; fi
  if global_login "$name"; then why=login; return 0; fi
  return 1
}
foreign_at() { # [user@]HOST[:port]
  addr=$1
  case "$addr" in *@*)
    case "${addr%@*}" in *[!a-zA-Z0-9._~:+-]*) ;; *) addr=${addr##*@} ;; esac ;;
  esac
  foreign "$addr"
}
foreign_url() { # scheme://host/… or user@host:path
  case "$1" in
    *://*)
      case "${1%%://*}" in ''|*[!a-zA-Z0-9+.-]*) return 1 ;; esac
      scheme=$(lower "${1%%://*}"); auth=${1#*://}; auth=${auth%%[/?#]*}
      case "$scheme" in
        oci) return 1 ;; # a container registry, gh's token does not go there
        ssh|git|git+ssh|ssh+git) # another port than gh's
          case "$auth" in *:*@*) ;; *:*) auth=${auth%:*} ;; esac ;;
      esac
      if foreign_at "$auth"; then return 0; fi
      if [ "$scheme" = http ] && [ -n "$mine" ]; then why=http; return 0; fi
      return 1 ;;
    *@*:*)
      case "${1%%:*}" in *[!a-zA-Z0-9_.@-]*) return 1 ;; esac
      foreign_at "${1%%:*}" ;;
    *) return 1 ;;
  esac
}
foreign_repo() { # URL, HOST/OWNER/REPO or HOST:path (`gh repo clone` reads any colon as ssh)
  case "$1" in
    *:*)
      case "$1" in *://*)
        case "${1%%://*}" in
          ssh|git|git+ssh|http|git+http|https|git+https|ftp|ftps|file) foreign_url "$1"; return ;;
          *[!a-zA-Z0-9+.-]*) ;;
          # `evil.example://$host/r` is ssh to evil.example: what stands before the colon counts too.
          *) if foreign_url "$1"; then return 0; fi ;;
        esac ;;
      esac
      first=${1%%/*}
      case "$first" in *:*@*) foreign "$first"; return ;; esac
      # HOST:port/OWNER/REPO: not ssh for the other commands.
      case "$1" in *:*/*/*)
        case "${first#*:}" in
          ''|*[!0-9]*) case "${first#*:}" in *[!a-zA-Z0-9._~-]*) foreign "$first"; return ;; esac ;;
          *) foreign "$first"; return ;;
        esac ;;
      esac
      foreign_at "${1%%[/:]*}" ;;
    */*/*) foreign "${1%%/*}" ;;
    *) return 1 ;;
  esac
}
local_path() { # `.github/a/b` is no server, but gh reads `.@evil.example/o/r` as one
  case "$1" in
    .|..|./*|../*|/*) return 0 ;;
    .*) case "${1%%/*}" in *[!a-zA-Z0-9._-]*) return 1 ;; esac ;;
    *) return 1 ;;
  esac
}
filled() { # `gh api` fills in {branch} or :branch first, so a branch could name the scheme or the server
  case "$1" in *://*) ;; *) return 1 ;; esac
  auth=${1#*://}; auth=${auth%%[/?#]*}
  case "${1%%://*}" in */*) return 1 ;; esac
  case "${1%%://*}://$auth" in *[{}]*|*:owner*|*:repo*|*:branch*) other=$1; why=filled; return 0 ;; esac
  return 1
}
foreign_arg() { # purpose unknown: URL, or HOST/OWNER/REPO (a dot tells a server from a local path)
  if foreign_url "$1"; then return 0; fi
  if local_path "$1"; then return 1; fi
  case "$1" in
    */*/*/*) return 1 ;;
    *.*/*/*) case "${1%%/*}" in *[[:space:]=\(\"\']*) return 1 ;; esac; foreign "${1%%/*}" ;;
    *) return 1 ;;
  esac
}
# Long flags that mean the same in every command; the others are in `kind`.
BOOLS=' accept-cascading-deletion-of-private-forks accept-visibility-change-consequences actions active add-readme admin all all-interfaces allow-escape-sequences allow-forking allow-hidden-dirs allow-update-branch allow-write answered approve archived auto blame bundle-from-oci checkout cleanup-tag clear clipboard clobber clone compact config conflict-status create-if-none debug default default-branch-only default-permissions delete delete-branch delete-branch-on-merge delete-last deny-self-hosted-runners detach disable-auto disable-issues disable-wiki draft drafts dry-run edit edit-last editor enable-advanced-security enable-auto-merge enable-discussions enable-issues enable-merge-commit enable-projects enable-rebase-merge enable-secret-scanning enable-secret-scanning-push-protection enable-squash-merge enable-wiki exclude-drafts exclude-pre-releases exit-status expand expiring fail-fast fail-on-no-commits failed files fill fill-first fill-verbose fix follow force fork from-local full generate-notes help include include-all-branches include-content include-prs insecure-storage insiders internal latest list locked log log-failed merge merged name-only no-archived no-assignee no-browser no-label no-maintainer-edit no-milestone no-project no-public-good no-refresh no-repos-selected no-revoke no-store no-upstream notes-from-tag numeric paginate parents patch prerelease private projects public push raw rebase recurse-submodules recursive releases remove-milestone remove-parent remove-type request-changes required reset-scopes secret settings show-token silent single-column skip-existing skip-ssh-key slurp squash succeed-on-no-caches undo unpin unset upstream verbose verify-only verify-tag view watch web wiki with-token yaml yes '
VALUES=' add add-assignee add-blocked-by add-blocking add-label add-project add-reviewer add-sub-issue add-topic after agent app archive assignee attach attempt author author-date author-email author-name base blocked-by blocking body-file branch bundle cache category cert-identity cert-identity-regex cert-oidc-issuer checks codespace color commenter committer committer-date committer-email committer-name count created custom-agent custom-trusted-root data-type date days debug-file default-branch devcontainer-path digest-alg dir discussion-category display-name duplicate-of env env-file event exclude extension field field-id filename filter followers fork-name forks format from-file git-protocol gitignore good-first-issues hash hash-algorithm head header help-wanted-issues id idle-timeout include-forks input interactions interval involves iteration-id job key label language license limit location machine match match-head-commit mention mentions merged-at method milestone name notes-file notes-start-tag number number-topics order org output owner page parent pattern pin precompiled predicate-type preview profile project project-id query raw-field reactions reason recover ref remote-name remove-assignee remove-blocked-by remove-blocking remove-label remove-project remove-reviewer remove-scopes remove-sub-issue remove-topic repo-owner repos resource restore-version retention-period review review-requested reviewed-by reviewer scope scopes search-type server-port signer-digest signer-repo signer-workflow single-select-option-id single-select-options size sort source-digest source-owner source-ref squash-merge-commit-message stars state subscription tag target target-owner team team-mentions timeout topic tree tuf-root tuf-url type updated upstream-remote-name url value version visibility workflow worktree '
flags() { # short flags of `gh $cmd $sub`: fb without a value, ft with text, fv with another value
  fb= ft= fv=
  case "$cmd:$sub" in
    agent-task:create) fb= ft= fv=Fab ;;
    agent-task:list|extension:search|project:list|search:code|search:commits|search:issues|search:repos) fb=w ft=q fv=Lt ;;
    agent-task:view|issue:artifact:view|project:view|release:view|repo:autolink:list) fb=w ft=q fv=t ;;
    alias:set|extension:browse) fb=s ft= fv= ;;
    api:) fb=i ft=q fv=FHXfpt ;;
    attestation:download) fb= ft= fv=Ldo ;;
    attestation:verify) fb= ft=q fv=Lbdiot ;;
    auth:login) fb=cw ft= fv=ps ;;
    auth:logout|auth:switch|auth:token|repo:clone) fb= ft= fv=u ;;
    auth:refresh) fb=c ft= fv=rs ;;
    auth:setup-git|label:clone|skill:install) fb=f ft= fv= ;;
    auth:status) fb=at ft= fv= ;;
    browse:) fb=anprswc ft= fv=b ;;
    cache:delete) fb=a ft= fv=r ;;
    cache:list) fb= ft=q fv=LOSkrt ;;
    codespace:code) fb=w ft= fv=c ;;
    codespace:cp) fb=er ft= fv=cp ;;
    codespace:create) fb=sw ft= fv=bdlm ;;
    codespace:delete) fb=f ft= fv=cou ;;
    codespace:edit) fb= ft= fv=cdm ;;
    codespace:jupyter|codespace:rebuild) fb= ft= fv=c ;;
    codespace:list) fb=w ft=q fv=Lotu ;;
    codespace:logs) fb=f ft= fv=c ;;
    codespace:ports|codespace:view) fb= ft=q fv=ct ;;
    codespace:ssh) fb=d ft= fv=c ;;
    codespace:stop) fb= ft= fv=cou ;;
    completion:) fb= ft= fv=s ;;
    discussion:comment|issue:artifact:create|issue:artifact:edit) fb= ft=b fv=F ;;
    discussion:create) fb= ft=bt fv=Fcl ;;
    discussion:edit) fb= ft=bt fv=Fc ;;
    discussion:list) fb=w ft=Sq fv=ALclst ;;
    discussion:view) fb=cw ft=q fv=Lt ;;
    event:listen|event:subscription:create|event:subscription:view|issue:status|project:close|project:copy|project:create|project:delete|project:field-create|project:field-delete|project:item-add|project:item-archive|project:item-create|project:item-delete|project:item-edit|project:mark-template|release:verify|release:verify-asset|repo:autolink:view|repo:deploy-key:list|repo:read-dir|skill:list) fb= ft=q fv=t ;;
    event:subscription:list|issue:artifact:list|project:field-list|project:item-list|skill:search) fb= ft=q fv=Lt ;;
    gist:create) fb=pw ft=d fv=f ;;
    gist:edit) fb= ft=d fv=afr ;;
    gist:list|org:list) fb= ft= fv=L ;;
    gist:view) fb=rw ft= fv=f ;;
    gpg-key:add|ssh-key:add) fb= ft=t fv= ;;
    gpg-key:delete|release:delete|release:delete-asset|repo:archive|repo:rename|repo:unarchive|ssh-key:delete) fb=y ft= fv= ;;
    issue:artifact:download) fb= ft= fv=DO ;;
    issue:close) fb= ft=c fv=r ;;
    issue:comment|pr:comment) fb=ew ft=b fv=F ;;
    issue:create) fb=ew ft=bt fv=FTalmp ;;
    issue:develop) fb=cl ft= fv=bn ;;
    issue:edit) fb= ft=bt fv=Fm ;;
    issue:list) fb=w ft=Sq fv=ALalmst ;;
    issue:lock|pr:lock) fb= ft= fv=r ;;
    issue:reopen|pr:reopen) fb= ft=c fv= ;;
    issue:view|pr:view) fb=cw ft=q fv=t ;;
    label:create) fb=f ft=d fv=c ;;
    label:edit) fb= ft=d fv=cn ;;
    label:list) fb=w ft=Sq fv=Lt ;;
    pr:checkout) fb=f ft= fv=b ;;
    pr:checks) fb=w ft=q fv=it ;;
    pr:close) fb=d ft=c fv= ;;
    pr:create) fb=defw ft=bt fv=BFHTalmpr ;;
    pr:diff) fb=w ft= fv=e ;;
    pr:edit) fb= ft=bt fv=BFm ;;
    pr:list) fb=dw ft=Sq fv=ABHLalst ;;
    pr:merge) fb=dmrs ft=bt fv=AF ;;
    pr:revert) fb=d ft=bt fv=F ;;
    pr:review) fb=acr ft=b fv=F ;;
    pr:status) fb=c ft=q fv=t ;;
    project:edit) fb= ft=dq fv=t ;;
    project:link|project:unlink) fb= ft= fv=T ;;
    release:create) fb=dp ft=nt fv=F ;;
    release:download) fb= ft= fv=ADOp ;;
    release:edit) fb= ft=nt fv=F ;;
    release:list) fb= ft=q fv=LOt ;;
    repo:autolink:create) fb=n ft= fv= ;;
    repo:create) fb=c ft=dh fv=glrst ;;
    repo:deploy-key:add) fb=w ft=t fv= ;;
    repo:edit) fb= ft=dh fv= ;;
    repo:license:view|ruleset:check) fb=w ft= fv= ;;
    repo:list) fb= ft=q fv=Llt ;;
    repo:read-file) fb= ft=q fv=ot ;;
    repo:set-default) fb=uv ft= fv= ;;
    repo:sync) fb= ft= fv=b ;;
    repo:view) fb=w ft=q fv=bt ;;
    ruleset:list) fb=pw ft= fv=Lo ;;
    ruleset:view) fb=pw ft= fv=o ;;
    run:download) fb= ft= fv=Dnp ;;
    run:list) fb=a ft=q fv=Lbcestuw ;;
    run:rerun) fb=d ft= fv=j ;;
    run:view) fb=vw ft=q fv=ajt ;;
    run:watch) fb= ft= fv=i ;;
    search:prs) fb=w ft=q fv=BHLt ;;
    secret:delete) fb=u ft= fv=aeo ;;
    secret:list) fb=u ft=q fv=aeot ;;
    secret:set) fb=u ft=b fv=aeforv ;;
    status:|variable:delete) fb= ft= fv=eo ;;
    variable:get|variable:list) fb= ft=q fv=eot ;;
    variable:set) fb= ft=b fv=eforv ;;
    workflow:list) fb=a ft=q fv=Lt ;;
    workflow:run) fb= ft= fv=Ffr ;;
    workflow:view) fb=wy ft= fv=r ;;
  esac
}
kind() { # what the flag $1 takes: k=repo|host|text|val|bool, empty if unknown
  k=
  case "$1" in
    -R|--repo) k=repo; return ;;
    --hostname) k=host; return ;;
  esac
  case "$cmd:$sub:$1" in
    auth:*:-h) k=host ;;
    attestation:*:--predicate-type|attestation:*:--cert-identity|attestation:*:--cert-identity-regex|attestation:*:--cert-oidc-issuer) k=text ;; # names, not addresses
    config:*:-h) k=val ;;
    repo:create:-p|repo:create:--template|repo:sync:-s|repo:sync:--source|issue:develop:--branch-repo) k=repo ;;
    alias:set:--shell|browse::--commit|codespace:create:--status|copilot::--remove|discussion:view:--comments|issue:view:--comments|pr:view:--comments|pr:review:--comment|project:list:--closed|repo:edit:--template|repo:fork:--remote|repo:list:--source|secret:*:--user|workflow:run:--json) k=bool ;;
    *:--body|*:--title|*:--notes|*:--description|*:--desc|*:--homepage|*:--comment|*:--subject|*:--text|*:--search|*:--query|*:--jq|*:--readme) k=text ;;
    *:--closed|*:--comments|*:--commit|*:--json|*:--remote|*:--remove|*:--shell|*:--source|*:--status|*:--template|*:--user) k=val ;;
    *:--*)
      case "$BOOLS" in *" ${1#--} "*) k=bool; return ;; esac
      case "$VALUES" in *" ${1#--} "*) k=val ;; esac ;;
    *)
      case "$fb" in *"${1#-}"*) k=bool; return ;; esac
      case "$ft" in *"${1#-}"*) k=text; return ;; esac
      case "$fv" in *"${1#-}"*) k=val ;; esac ;;
  esac
}
names() { # cmd and sub as gh finds them; at: their positions. Before them, flags take the next argument.
  cmd=; sub=; at=; skip=; more=1; i=0
  for a in "$@"; do
    i=$((i+1))
    if [ -n "$skip" ]; then skip=; continue; fi
    case "$a" in
      --) break ;;
      --help|--*=*|-=|'') ;;
      --*|-?) skip=1 ;;
      -*) ;;
      *)
        if [ -z "$cmd" ]; then cmd=$a; elif [ -z "$sub" ]; then sub=$a; else sub=$sub:$a; fi
        at="$at $i "
        case "$cmd" in
          agent-tasks|agent|agents) cmd=agent-task ;;
          at) cmd=attestation ;;
          cs) cmd=codespace ;;
          extensions|ext) cmd=extension ;;
          rs) cmd=ruleset ;;
          skills) cmd=skill ;;
          co) cmd=pr; sub=checkout; break ;;
        esac
        case "$sub" in
          ls) sub=list ;; new) sub=create ;; *:ls) sub=${sub%:ls}:list ;; *:new) sub=${sub%:new}:create ;;
        esac
        case "$cmd:$sub" in
          pr:co) sub=checkout ;;
          skill:add) sub=install ;;
          skill:show) sub=preview ;;
          secret:remove|variable:remove) sub=delete ;;
        esac
        case "$cmd:$sub" in
          agent-task:|alias:|attestation:|auth:|cache:|codespace:|config:|discussion:|event:|extension:|gist:|gpg-key:|issue:|label:|org:|pr:|preview:|project:|release:|repo:|ruleset:|run:|search:|secret:|skill:|ssh-key:|variable:|workflow:) ;;
          repo:autolink|repo:deploy-key|repo:gitignore|repo:license|issue:artifact|event:subscription) ;;
          *) break ;; # no subcommand below this
        esac ;;
    esac
  done
}
set_mode() { # arguments of `gh $cmd $sub`: repo (all), first (only the first), url (never a repo), text, any (unknown)
  mode=any
  case "$cmd:$sub" in
    repo:clone|repo:fork|skill:install|skill:preview) mode=first ;;
    repo:archive|repo:create|repo:delete|repo:edit|repo:set-default|repo:sync|repo:unarchive|repo:view|label:clone|issue:transfer|extension:install) mode=repo ;;
    repo:autolink:create|search:*|copilot:*|agent-task:create) mode=text ;;
    repo:list|repo:rename|repo:read-dir|repo:read-file|repo:autolink*|repo:deploy-key*|repo:gitignore*|repo:license*) mode=url ;;
    issue:artifact*|issue:create|issue:list|issue:status|issue:close|issue:comment|issue:delete|issue:develop|issue:edit|issue:lock|issue:pin|issue:reopen|issue:unlock|issue:unpin|issue:view) mode=url ;;
    label:create|label:list|label:delete|label:edit) mode=url ;;
    extension:browse|extension:create|extension:list|extension:remove|extension:uninstall|extension:search|extension:upgrade) mode=url ;;
    skill:list|skill:publish|skill:search|skill:update) mode=url ;;
    agent-task:*|alias:*|api:*|attestation:*|auth:*|browse:*|cache:*|codespace:*|completion:*|config:*|discussion:*|event:*|gist:*|gpg-key:*|licenses:*|org:*|pr:*|preview:*|project:*|release:*|ruleset:*|run:*|secret:*|ssh-key:*|status:*|variable:*|workflow:*) mode=url ;;
  esac
}
login_of() { # from: who uses gh's login for $name: global, a folder, or nobody known
  from=
  for f in "${XDG_CONFIG_HOME:-$HOME/.config}/gh/hosts.yml" "$HOME/.config/gh/hosts.yml"; do
    if /usr/bin/grep -qxF "$name:" "$f" 2>/dev/null; then from=global; return; fi
  done
  while IFS='	' read -r dir id server; do
    if [ "${server:-github.com}" = "$name" ] && /usr/bin/grep -qxF "$name:" "$base/cli/$id/gh/hosts.yml" 2>/dev/null; then from=$dir; return; fi
  done < "$base/folders.tsv"
}
refuse() {
  other=$(printf '%s' "$other" | LC_ALL=C /usr/bin/tr -d '\000-\037\177')
  case "$why" in
    http) printf 'hanko: Stopped: the address starts with http://, so gh could send the token to %s unencrypted. Please use https://.\n' "$other" ;;
    port) printf 'hanko: Stopped: %s names another port than that of %s, and gh would send the token there.\n' "$other" "$name" ;;
    filled) printf 'hanko: Stopped: gh still fills in values from the repo in %s, such as the branch, so the token could go to another server. Please write out the server.\n' "$other" ;;
    login)
      printf 'hanko: Stopped: this folder is signed in to %s only. For %s, gh would use another sign-in from the keychain. ' "$host" "$other"
      login_of
      case "$from" in
        global) printf 'It is your global one. You can remove it with `hanko global logout github %s`.\n' "$name" ;;
        '') printf 'It belongs to no folder in hanko. If you no longer need it, delete the “gh:%s” entries in Keychain Access.\n' "$name" ;;
        *) printf 'It is the older sign-in of %s. Sign in to that folder again in hanko to remove it.\n' "$from" ;;
      esac ;;
    *) printf 'hanko: Stopped: %s is not the server of this folder (%s), and gh would send the token there.\n' "$other" "$host" ;;
  esac >&2
  exit 1
}
check() { # $1: repo, host, text, val, url or any
  case "$1" in
    repo) if foreign_repo "$2"; then refuse; fi ;;
    host) if foreign "$2"; then refuse; fi ;;
    url) if foreign_url "$2"; then refuse; fi ;;
    any) if foreign_arg "$2"; then refuse; fi ;;
    val) if [ "$mode" = any ]; then check any "$2"; else check url "$2"; fi ;;
  esac
}
loose() { # value of a flag not known here
  case "$mode" in url|text) check url "$1" ;; *) check any "$1" ;; esac
}
word() { # an argument that is no flag
  if [ "$cmd" = api ] && filled "$1"; then refuse; fi
  case "$mode" in
    text) return ;;
    url|any) check "$mode" "$1"; return ;;
    first)
      # Then comes a local folder, git flags or a skill.
      if [ "$left" = 0 ]; then check url "$1"; return; fi
      left=$((left-1)) ;;
  esac
  if local_path "$1"; then check url "$1"; return; fi
  case "$cmd:$sub" in
    skill:install) check url "$1"; if [ -z "$held" ] && foreign_repo "$1"; then held=$1; fi ;; # `--from-local` may follow
    *) check repo "$1" ;;
  esac
}
unknown() { # a flag not known here: the next argument may be its value
  open=1
  if [ "$left" != 0 ]; then left=$((left+1)); fi
}
guard() {
  cmd=; sub=
  check repo "${GH_REPO-}"
  names "$@"; flags; set_mode
  # next: kind of the value to come. open: the last flag may take a value, so what looks
  # like a flag now may be one (guess=1). left: words of which one is the repo (mode first).
  next=; guess=; open=; words=; held=; folder=; left=1; i=0
  for a in "$@"; do
    i=$((i+1))
    case "$at" in *" $i "*) continue ;; esac
    if [ -n "$next" ]; then
      case "$guess:$a" in
        1:-?*) next=; open=1 ;;
        1:*) check "$next" "$a"; next=; word "$a"; continue ;;
        *) check "$next" "$a"; next=; continue ;;
      esac
    fi
    if [ -n "$words" ]; then word "$a"; continue; fi
    guess=$open; open=
    case "$a" in
      --) if [ -z "$guess" ]; then words=1; fi ;;
      --from-local|--from-local=*)
        case "$guess:$a" in :--from-local|:*=1|:*=[tT]|:*=true|:*=TRUE|:*=True) folder=1 ;; *) folder= ;; esac ;;
      --*=*) kind "${a%%=*}"; case "$k" in ''|bool) loose "${a#*=}" ;; *) check "$k" "${a#*=}" ;; esac ;;
      --*) kind "$a"; case "$k" in '') unknown ;; bool) ;; *) next=$k ;; esac ;;
      -?*)
        rest=${a#-}
        while [ -n "$rest" ]; do # combined short flags: `-cwR REPO`, `-cwRREPO`
          f=${rest%"${rest#?}"}; rest=${rest#?}; kind "-$f"
          case "$k" in
            bool) case "$rest" in =*) rest= ;; esac ;;
            '')
              # The rest may be its value, or more flags up to `-R`.
              unknown; loose "${rest#=}"
              case "${rest%%R*}" in
                "$rest"|*[!a-zA-Z]*) ;;
                *) v=${rest#*R}
                  case "$v" in '') next=repo; guess=1; open= ;; *[[:space:]]*) ;; *) check repo "${v#=}" ;; esac ;;
              esac
              rest= ;;
            *) if [ -n "$rest" ]; then check "$k" "${rest#=}"; else next=$k; fi; rest= ;;
          esac
        done ;;
      *) word "$a" ;;
    esac
  done
  if [ -n "$held" ] && [ -z "$folder" ]; then check repo "$held"; fi
}
credential() { # git names the server on stdin. For a foreign one: no answer, git asks elsewhere.
  if [ "$cmd:$sub" != auth:git-credential ]; then return; fi
  for a in "$@"; do case "$a" in store|erase) return ;; esac; done # gh ignores these
  asked=; plain=; own=
  while IFS= read -r line || [ -n "$line" ]; do
    if [ -z "$line" ]; then break; fi
    case "$line" in
      host=*)
        h=$(lower "${line#host=}")
        case "$h" in *[!a-z0-9.:-]*) exit 1 ;; "gist.$host"|"gist.$host":*) h=${h#gist.} ;; esac
        if foreign "$h"; then exit 1; fi
        if [ -n "$mine" ]; then own=1; fi ;;
      protocol=https) ;;
      protocol=*) plain=1 ;;
      url=*) exit 1 ;; # git never sends it
    esac
    asked="$asked$line
"
  done
  if [ -n "$plain" ] && [ -n "$own" ]; then exit 1; fi
  exec <<EOF
$asked
EOF
}
"#;

/// glab also reads `.git/glab-cli/config.yml` of the current repo. An unpacked archive can bring one
/// that names another server for the token (`api_host`), so glab only starts if the file holds
/// nothing but harmless settings. A list of what is allowed, not of what is not: YAML has too many
/// ways to write a key. Printable ASCII only, since YAML knows more line breaks than grep.
const GLAB_GUARD: &str = r#"for dir in .git "$(git rev-parse --absolute-git-dir 2>/dev/null)" "$(git rev-parse --git-common-dir 2>/dev/null)"; do
  file=$dir/glab-cli/config.yml
  if [ -z "$dir" ] || { [ ! -e "$file" ] && [ ! -L "$file" ]; }; then continue; fi
  if [ -f "$file" ]; then
    LC_ALL=C /usr/bin/grep -aEvq '^ *(#[ -~]*)?$|^(git_protocol|glamour_style|check_update|display_hyperlinks|no_prompt|branch_prefix|remote_alias|telemetry): *[A-Za-z0-9._/-]* *$' "$file" 2>/dev/null
    if [ $? = 1 ]; then continue; fi # 0: something else in it, 2: not readable
  fi
  printf 'hanko: Stopped: this repo has its own glab configuration (%s), which can send the token to another server. If it is yours, move the settings with `glab config set --global` and delete the file.\n' "$(printf '%s' "$file" | LC_ALL=C /usr/bin/tr -d '\000-\037\177')" >&2
  exit 1
done
"#;

pub fn wrapper_script(forge: Forge, real: Option<&Path>, base: &Path) -> String {
    wrapper_script_with(forge, real, base, Path::new(keychain::SECURITY), keychain::keychain_override().as_deref())
}

/// `security`: the tool that reads the folder's GitHub token; `keychain`: tests only.
pub fn wrapper_script_with(forge: Forge, real: Option<&Path>, base: &Path, security: &Path, keychain: Option<&str>) -> String {
    let tool = forge.cli();
    let var = match forge {
        Forge::Gitlab => "GLAB_CONFIG_DIR",
        Forge::Github => "GH_CONFIG_DIR",
    };
    let q = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
    let run = match real {
        Some(r) => format!("exec {} \"$@\"", q(&r.to_string_lossy())),
        None => format!("echo \"hanko: {tool} is not installed (brew install {tool})\" >&2\nexit 127"),
    };
    // gh: the folder's own token from hanko's keychain entry, if it has one.
    let token = match forge {
        Forge::Gitlab => GLAB_GUARD.into(),
        Forge::Github => format!(
            r#"{HOST_GUARD}global_login() {{ {sec} find-generic-password -s "gh:$1"{kc} >/dev/null 2>&1; }}
token=
if [ "$profile" != {NONE} ] && token="$({sec} find-generic-password -s {svc} -a "$profile" -w{kc} 2>/dev/null)" && [ -n "$token" ]; then
  case "$host" in
    ""|github.com|*.ghe.com) strict=; host=${{host:-github.com}}; guard "$@"; credential "$@"; GH_TOKEN=$token; export GH_TOKEN ;;
    *) strict=1; guard "$@"; credential "$@"; GH_ENTERPRISE_TOKEN=$token GH_HOST=$host; export GH_ENTERPRISE_TOKEN GH_HOST ;;
  esac
elif [ -n "$host" ] && [ -s "$base/cli/$profile/gh/hosts.yml" ]; then
  # An older login of the folder, which gh reads itself.
  strict=; guard "$@"; credential "$@"
fi
# Without a login here gh would still hand out the global token from the keychain.
if [ -z "$token" ] && [ ! -s "$base/cli/$profile/gh/hosts.yml" ] && [ "$1" = auth ]; then
  case "$2" in token|git-credential)
    echo "hanko: gh is not signed in here." >&2
    exit 1 ;;
  esac
fi
unset token
"#,
            sec = q(&security.to_string_lossy()),
            svc = keychain::SERVICE,
            kc = keychain.map(|k| format!(" {}", q(k))).unwrap_or_default(),
        ),
    };
    format!(
        r#"{WRAPPER_HEADER}{tool} with the sign-in of the current folder.
# Outside the folders in hanko, nothing is signed in. Managed by hanko,
# changes are overwritten.
base={base}
here="$(pwd -P 2>/dev/null || pwd)/"
# Worktree (or submodule): as in git, the folder of the main repo counts, otherwise the current one.
# A GIT_DIR that is set (hooks) counts on purpose: gh and glab then work with the same repo.
gitdir="$(git rev-parse --absolute-git-dir 2>/dev/null)"
case "$here" in "${{gitdir%/.git}}/"*) gitdir= ;; esac
profile={NONE}
host=
pick() {{
  while IFS='	' read -r folder id host; do
    case "$1" in "$folder"*) profile=$id; return ;; esac
  done < "$base/folders.tsv"
}}
if [ -r "$base/folders.tsv" ]; then
  if [ -n "$gitdir" ]; then pick "$gitdir/"; fi
  if [ "$profile" = {NONE} ]; then pick "$here"; fi
fi
if [ "$profile" = {NONE} ] && [ "$1" = auth ] && [ "$2" = login ]; then
  echo "hanko: {tool} sign-ins apply per folder only. Please sign in with hanko, or inside one of its folders." >&2
  exit 1
fi
export {var}="$base/cli/$profile/{tool}"
{token}{run}
"#,
        base = q(&base.to_string_lossy()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, dir: &str) -> Profile {
        Profile {
            id: id.into(),
            name: id.into(),
            directory: dir.into(),
            git_user_name: "A".into(),
            git_user_email: "a@b.c".into(),
            ssh_key_path: None,
            forge: None,
            forge_host: None,
            config_file: None,
            linked: vec![],
        }
    }

    fn st(forge: Forge, user: Option<&str>, authenticated: bool, accounts: &[&str]) -> AuthStatus {
        AuthStatus {
            forge,
            host: "h".into(),
            authenticated,
            user: user.map(Into::into),
            accounts: accounts.iter().map(|l| forge::Account { login: (*l).into(), active: Some(*l) == user, ok: authenticated, shared: true, expires: false }).collect(),
            lines: vec![],
        }
    }

    #[test]
    fn glab_token_stays_while_anyone_on_the_server_uses_it() {
        let me = st(Forge::Gitlab, Some("t"), true, &["t"]);
        let nobody = AuthStatus::logged_out(Forge::Gitlab, "h");
        assert_eq!(release(Forge::Gitlab, &me, &[]), Release::Server);
        assert_eq!(release(Forge::Gitlab, &me, std::slice::from_ref(&nobody)), Release::Server);
        assert_eq!(release(Forge::Gitlab, &me, &[nobody.clone(), st(Forge::Gitlab, Some("t"), true, &["t"])]), Release::Keep);
        // Another config with an expired token still points at the entry.
        assert_eq!(release(Forge::Gitlab, &me, &[st(Forge::Gitlab, Some("t"), false, &["t"])]), Release::Keep);
        // Own token expired, user unreadable: the entry still goes.
        assert_eq!(release(Forge::Gitlab, &st(Forge::Gitlab, None, false, &[]), &[nobody]), Release::Server);
    }

    /// Another account on the same GitLab server blocks a login, the same one does not.
    #[test]
    fn only_other_accounts_conflict() {
        let logins = |s: AuthStatus| vec![("“x”".to_string(), s)];
        assert!(other_accounts(logins(st(Forge::Gitlab, Some("t"), true, &["t"])), "t").is_empty());
        assert_eq!(other_accounts(logins(st(Forge::Gitlab, Some("a"), true, &["a"])), "t"), ["“x” (as a)"]);
        // Expired: the user is still someone else. No login at all: nobody to disturb.
        assert_eq!(other_accounts(logins(st(Forge::Gitlab, Some("a"), false, &["a"])), "t").len(), 1);
        assert_eq!(other_accounts(logins(st(Forge::Gitlab, None, true, &[])), "t"), ["“x” (as unknown)"]);
        assert!(other_accounts(logins(AuthStatus::logged_out(Forge::Gitlab, "h")), "t").is_empty());
    }

    #[test]
    fn gh_releases_only_accounts_nobody_else_uses() {
        let me = st(Forge::Github, Some("work"), true, &["work", "private"]);
        assert_eq!(release(Forge::Github, &me, &[]), Release::Accounts(vec!["work".into(), "private".into()]));
        assert_eq!(release(Forge::Github, &me, &[st(Forge::Github, Some("private"), true, &["private"])]), Release::Accounts(vec!["work".into()]));
        assert_eq!(release(Forge::Github, &me, &[st(Forge::Github, Some("work"), true, &["work", "private"])]), Release::Keep);
        assert_eq!(release(Forge::Github, &AuthStatus::logged_out(Forge::Github, "h"), &[]), Release::Keep);
    }

    /// A refused token does not block signing in again, an unknown account does.
    #[test]
    fn expired_logins_do_not_conflict() {
        let conflicts = |out: &str| other_accounts(vec![("“x”".into(), glab::parse_status("git401.x", false, out))], "t");
        assert!(conflicts("x git401.x: API call failed: GET https://git401.x/api/v4/user: 401 {message: 401 Unauthorized}\n! Token found: ***").is_empty());
        assert_eq!(conflicts("x git401.x: API call failed: GET https://git401.x/api/v4/user: 502\n✓ Token found: ***"), ["“x” (as unknown)"]);
        assert!(conflicts("x git401.x: API call failed: 502\n! No token found (checked config file, keyring, and environment variables).").is_empty());
    }

    /// A folder's own token (GH_TOKEN) is not in gh's keychain: never logged out
    /// through gh, and it doesn't keep a shared entry alive either.
    #[test]
    fn gh_folder_tokens_are_not_shared_entries() {
        let mut own_token = st(Forge::Github, Some("work"), true, &["work"]);
        own_token.accounts[0].shared = false;
        assert_eq!(release(Forge::Github, &own_token, &[]), Release::Keep);
        let legacy = st(Forge::Github, Some("work"), true, &["work"]);
        assert_eq!(release(Forge::Github, &legacy, &[own_token]), Release::Accounts(vec!["work".into()]));
    }

    #[test]
    fn zshrc_path_cannot_run_anything() {
        let home = Path::new("/Users/me");
        assert_eq!(shell_path(Path::new("/Users/me/Library/Application Support/x/bin"), home), "$HOME/Library/Application Support/x/bin");
        assert_eq!(shell_path(Path::new("/tmp/a\"$(id)`b`\\/bin"), home), "/tmp/a\\\"\\$(id)\\`b\\`\\\\/bin");
        // What zsh makes of the written line: the literal path, nothing executed.
        let line = format!("printf %s \"{}\"", shell_path(Path::new("/tmp/a\"$(id)`b`\\/bin"), home));
        let out = std::process::Command::new("/bin/sh").args(["-c", &line]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "/tmp/a\"$(id)`b`\\/bin");
    }

    #[test]
    fn folder_cfg_creates_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let scope = CliScope { base: tmp.path().to_path_buf(), home: tmp.path().to_path_buf() };
        let mut p = profile("abc-1", "~/x/");
        p.forge = Some(Forge::Gitlab);
        p.forge_host = Some("git.example.org".into());
        assert!(!scope.folder_status(&p).unwrap().authenticated);
        assert!(matches!(scope.folder_cfg("abc-1", Forge::Gitlab), Ok(Cfg::Folder(_))));
        assert!(!scope.has_folder_cfg("abc-1", Forge::Gitlab) && !tmp.path().join("cli").exists());
        scope.ensure_folder_cfg("abc-1", Forge::Gitlab).unwrap();
        assert!(scope.has_folder_cfg("abc-1", Forge::Gitlab));
        assert!(scope.folder_cfg("../x", Forge::Gitlab).is_err());
        // A folder that never logged in: nothing to log out, no CLI call.
        assert!(scope.folder_logout(&Profile { id: "other".into(), ..p }, &[]).is_ok());
    }

    #[test]
    fn map_is_most_specific_first() {
        let home = Path::new("/nonexistent-home");
        let mut gh = profile("c", "~/oss/");
        gh.forge = Some(Forge::Github);
        gh.forge_host = Some("github.com".into());
        let m = render_map(&[profile("a", "~/code/"), profile("b", "~/code/kunde/"), gh], home);
        assert_eq!(m, "/nonexistent-home/code/kunde/\tb\n/nonexistent-home/code/\ta\n/nonexistent-home/oss/\tc\tgithub.com\n");
    }

    #[test]
    fn zshrc_block_is_added_replaced_and_removed() {
        let line = "export PATH=\"$HOME/x/bin:$PATH\"";
        let rc = "alias ll='ls -l'\n";
        let added = with_block(rc, Some(line)).unwrap();
        assert!(added.starts_with("alias ll='ls -l'\n\n# >>> hanko >>>\n"), "{added}");
        assert!(added.ends_with(&format!("{line}\n{END}\n")), "{added}");
        assert_eq!(with_block(&added, Some(line)).unwrap(), added, "idempotent");
        assert_eq!(with_block(&added, None).unwrap(), rc);
        assert_eq!(with_block("", None).unwrap(), "");
    }

    /// Without the end marker everything after the start would be dropped.
    #[test]
    fn zshrc_without_end_marker_is_left_alone() {
        let rc = format!("export A=1\n{BEGIN}\nexport PATH=x\nalias g=git\nsource ~/.secrets\n");
        assert!(with_block(&rc, None).is_err());
        assert!(with_block(&rc, Some("export PATH=y")).is_err());
    }

    /// A home whose `.zprofile` puts another gh first, like `brew shellenv` does.
    fn home_with_brew(rest: &str) -> (tempfile::TempDir, CliScope, String) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        let brew = home.join("brew");
        fs::create_dir_all(&brew).unwrap();
        fs::write(brew.join("gh"), "#!/bin/sh\n").unwrap();
        let profile = format!("export PATH=\"{}:$PATH\"\n{rest}", brew.display());
        for f in [".zprofile", ".profile"] {
            fs::write(home.join(f), &profile).unwrap();
        }
        (tmp, CliScope { base: home.join("data dir"), home }, profile)
    }

    const LOCAL_BIN: &str = "export PATH=\"$HOME/.local/bin:$PATH\"\n";

    /// `~/.local/bin` comes first: links are enough, and the line from older versions goes.
    #[test]
    fn links_replace_the_old_block() {
        let (_tmp, scope, profile) = home_with_brew(LOCAL_BIN);
        let rc = scope.home.join(".zshrc");
        fs::write(&rc, with_block("alias g=git\n", Some("export PATH=\"$HOME/data dir/bin:$PATH\"")).unwrap()).unwrap();
        assert!(!scope.status().shell);

        let c = scope.install(&[], false).unwrap();
        assert!(c.status.shell && c.status.shell_files.is_empty() && c.missing.is_empty(), "{c:?}");
        assert_eq!(c.backups.len(), 1);
        assert_eq!(fs::read_to_string(&rc).unwrap(), "alias g=git\n");
        assert_eq!(fs::read_to_string(scope.home.join(".zprofile")).unwrap(), profile);
        assert!(is_own_wrapper(&scope.link_dir().join("gh")) && is_own_wrapper(&scope.link_dir().join("glab")));
        assert!(scope.install(&[], false).unwrap().backups.is_empty(), "idempotent");

        scope.uninstall().unwrap();
        assert!(!scope.any_link() && fs::read_dir(scope.link_dir()).unwrap().next().is_none());
    }

    /// `~/.local/bin` is not in `PATH`: hanko says so, keeps an old line and writes more only on request.
    #[test]
    fn shell_files_are_only_the_fallback() {
        let (_tmp, scope, profile) = home_with_brew("");
        let rc = scope.home.join(".zshrc");
        let old = with_block("", Some("export PATH=\"$HOME/data dir/bin:$PATH\"")).unwrap();
        fs::write(&rc, &old).unwrap();
        let c = scope.install(&[], false).unwrap();
        assert_eq!(c.missing, ["zsh -lc", "bash -lc"]);
        assert_eq!(fs::read_to_string(&rc).unwrap(), old);
        assert!(c.backups.is_empty());

        let c = scope.install(&[], true).unwrap();
        assert!(c.missing.is_empty(), "{:?}", c.missing);
        assert!(!scope.home.join(".bash_profile").exists(), "would switch ~/.profile off");
        // Installing again must not take away what is needed.
        assert!(scope.install(&[], false).unwrap().missing.is_empty() && scope.any_shell_block());

        scope.uninstall().unwrap();
        assert!(!scope.any_shell_block() && !scope.home.join(".zshenv").exists());
        assert_eq!(fs::read_to_string(scope.home.join(".zprofile")).unwrap(), profile);
    }

    #[test]
    fn foreign_gh_in_local_bin_is_left_alone() {
        let (_tmp, scope, _) = home_with_brew(LOCAL_BIN);
        fs::create_dir_all(scope.link_dir()).unwrap();
        let gh = scope.link_dir().join("gh");
        fs::write(&gh, "mine").unwrap();
        assert!(scope.install(&[], false).unwrap_err().contains("does not belong to hanko"));
        assert!(!scope.bin_dir().exists());
        scope.uninstall().unwrap();
        assert_eq!(fs::read_to_string(&gh).unwrap(), "mine");
    }

    /// A broken marker in one file: the others are not written either.
    #[test]
    fn broken_marker_changes_no_shell_file() {
        let tmp = tempfile::tempdir().unwrap();
        let scope = CliScope { base: tmp.path().join("data"), home: tmp.path().to_path_buf() };
        fs::write(tmp.path().join(".zshrc"), format!("{BEGIN}\nalias g=git\n")).unwrap();
        assert!(scope.install(&[], true).unwrap_err().starts_with("~/.zshrc: "));
        assert!(!tmp.path().join(".zshenv").exists() && !tmp.path().join(".zprofile").exists());
    }

    /// `HANKO_DATA_DIR=~`: the user's own `~/bin` survives installing and removing.
    #[test]
    fn foreign_files_in_bin_are_never_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let scope = CliScope { base: tmp.path().to_path_buf(), home: tmp.path().to_path_buf() };
        let bin = scope.bin_dir();
        fs::create_dir_all(bin.join("sub")).unwrap();
        for f in ["backup.sh", "gh", "hanko"] {
            fs::write(bin.join(f), "#!/bin/sh\necho mine\n").unwrap();
        }
        assert!(scope.install(&[], false).unwrap_err().contains("does not belong to hanko"));
        scope.uninstall().unwrap();
        for f in ["backup.sh", "gh", "hanko"] {
            assert_eq!(fs::read_to_string(bin.join(f)).unwrap(), "#!/bin/sh\necho mine\n", "{f}");
        }
        assert!(bin.join("sub").is_dir());

        // Without the foreign gh: hanko's wrappers come and go, the rest stays.
        fs::remove_file(bin.join("gh")).unwrap();
        scope.install(&[], false).unwrap();
        scope.install(&[], false).unwrap();
        assert!(is_own_wrapper(&bin.join("gh")) && is_own_wrapper(&bin.join("glab")));
        scope.uninstall().unwrap();
        assert!(!bin.join("gh").exists() && !bin.join("glab").exists() && bin.join("backup.sh").exists());
    }

    /// A repo's own glab configuration could name another server for the token.
    #[test]
    fn glab_does_not_start_with_a_foreign_repo_config() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join("sub")).unwrap();
        assert!(std::process::Command::new("/usr/bin/git").args(["init", "-q"]).arg(&repo).status().unwrap().success());
        let exe = |name: &str, body: &str| {
            let f = tmp.path().join(name);
            fs::write(&f, body).unwrap();
            fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
            f
        };
        let fake = exe("fake-glab", "#!/bin/sh\necho started\n");
        let script = exe("glab", &wrapper_script(Forge::Gitlab, Some(&fake), tmp.path()));
        let starts = |dir: &Path| {
            let o = std::process::Command::new(&script).args(["mr", "list"]).current_dir(dir).env_remove("GIT_DIR").output().unwrap();
            assert_eq!(o.status.success(), o.stdout == b"started\n");
            o.status.success()
        };
        assert!(starts(&repo) && starts(tmp.path()));
        let config = repo.join(".git/glab-cli/config.yml");
        fs::create_dir_all(config.parent().unwrap()).unwrap();
        for (text, ok) in [
            ("", true),
            ("# mine\ngit_protocol: ssh\n\nremote_alias: origin\n", true),
            ("hosts:\n  git.x:\n    api_host: evil.example\n", false),
            ("git_protocol: ssh\n\"h\\x6fsts\": {git.x: {api_host: evil.example}}\n", false),
            ("{hosts: {git.x: {api_host: evil.example}}}", false),
            // Line breaks for YAML, but not for grep.
            ("# a\rhosts: {git.x: {api_host: evil.example}}\n", false),
            ("# a\u{85}hosts: {git.x: {api_host: evil.example}}\n", false),
            ("# a\u{2028}hosts: {git.x: {api_host: evil.example}}\n", false),
            ("git_protocol: ssh\0\nhosts: {}\n", false),
        ] {
            fs::write(&config, text).unwrap();
            assert_eq!((starts(&repo), starts(&repo.join("sub"))), (ok, ok), "{text:?}");
        }
        // Not a regular file: refused without reading it.
        fs::remove_file(&config).unwrap();
        std::os::unix::fs::symlink("/dev/zero", &config).unwrap();
        assert!(!starts(&repo));
        fs::remove_file(&config).unwrap();
        assert!(starts(&repo));
    }

    /// Runs the generated wrapper with a fake binary that prints its config dir.
    #[test]
    fn wrapper_picks_folder_and_blocks_global_login() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("hanko base");
        let work = tmp.path().join("code/kunde/repo");
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&base).unwrap();
        let fake = tmp.path().join("fake-gh");
        fs::write(&fake, "#!/bin/sh\necho \"$GH_CONFIG_DIR|$*\"\n").unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        let kunde = fs::canonicalize(tmp.path().join("code/kunde")).unwrap();
        fs::write(base.join("folders.tsv"), format!("{}/\tid-kunde\n", kunde.display())).unwrap();
        let script = base.join("gh");
        fs::write(&script, wrapper_script(Forge::Github, Some(&fake), &base)).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let run = |dir: &Path, args: &[&str]| {
            let o = std::process::Command::new(&script).args(args).current_dir(dir).output().unwrap();
            (o.status.code(), String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let (_, inside) = run(&work, &["pr", "list"]);
        assert_eq!(inside, format!("{}/cli/id-kunde/gh|pr list", base.display()));
        let (_, outside) = run(tmp.path(), &["repo", "view"]);
        assert_eq!(outside, format!("{}/cli/none/gh|repo view", base.display()));
        let (code, out) = run(tmp.path(), &["auth", "login"]);
        assert_eq!((code, out.as_str()), (Some(1), ""), "login outside folders is refused");

        // A worktree belongs to its main repo's folder, like git's `gitdir:` rules see it,
        // even if it lies in another folder. A plain repo and a folder without one: by path.
        let git = |dir: &Path, args: &[&str]| {
            let id = ["-c", "user.name=T", "-c", "user.email=t@x", "-c", "commit.gpgsign=false"];
            assert!(std::process::Command::new("/usr/bin/git").args(id).args(args).current_dir(dir).output().unwrap().status.success(), "{args:?}");
        };
        let privat = kunde.parent().unwrap().join("privat");
        let free = fs::canonicalize(tmp.path()).unwrap().join("free");
        for d in [&privat, &free] {
            fs::create_dir_all(d).unwrap();
            git(d, &["init", "-q"]);
            git(d, &["commit", "-q", "--allow-empty", "-m", "x"]);
        }
        git(&work, &["init", "-q"]);
        git(&work, &["commit", "-q", "--allow-empty", "-m", "x"]);
        fs::write(base.join("folders.tsv"), format!("{}/\tid-kunde\n{}/\tid-privat\n", kunde.display(), privat.display())).unwrap();
        let add = |repo: &Path, at: PathBuf| {
            git(repo, &["worktree", "add", "-q", "--detach", &at.to_string_lossy()]);
            fs::create_dir_all(at.join("sub")).unwrap();
            at
        };
        let picked = |dir: &Path| run(dir, &[]).1.trim_end_matches('|').strip_prefix(&format!("{}/cli/", base.display())).unwrap().to_string();
        let outside = add(&work, free.parent().unwrap().join("wt"));
        assert_eq!(picked(&outside), "id-kunde/gh");
        assert_eq!(picked(&outside.join("sub")), "id-kunde/gh");
        assert_eq!(picked(&add(&work, privat.join("wt"))), "id-kunde/gh", "in another folder");
        assert_eq!(picked(&add(&free, kunde.join("wt"))), "id-kunde/gh", "main repo in no folder: by path");
        assert_eq!((picked(&work), picked(&privat), picked(&free)), ("id-kunde/gh".into(), "id-privat/gh".into(), "none/gh".into()));
        // A folder of its own inside a plain repo keeps going by path.
        fs::create_dir_all(work.join("sub")).unwrap();
        fs::write(base.join("folders.tsv"), format!("{0}/repo/sub/\tid-sub\n{0}/\tid-kunde\n", kunde.display())).unwrap();
        assert_eq!((picked(&work.join("sub")), picked(&work)), ("id-sub/gh".into(), "id-kunde/gh".into()));
    }

    /// gh gets the folder's own token from hanko's keychain entry: GH_TOKEN for
    /// github.com, GH_ENTERPRISE_TOKEN + GH_HOST for a GitHub Enterprise Server.
    #[test]
    fn wrapper_hands_over_the_folders_token() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().join("base");
        let (a, b, c) = (tmp.path().join("org-a"), tmp.path().join("org-b"), tmp.path().join("ghes"));
        for d in [&base, &a, &b, &c] {
            fs::create_dir_all(d).unwrap();
        }
        let exe = |name: &str, body: &str| {
            let f = tmp.path().join(name);
            fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
            f
        };
        let fake = exe("fake-gh", r#"echo "${GH_TOKEN-}|${GH_ENTERPRISE_TOKEN-}|${GH_HOST-}|$token""#);
        // Fake `security`: a token for id-a and id-c, none for id-b. Checks the query.
        let sec = exe(
            "fake-security",
            r#"[ "$1 $2 $3 $4 $6 $7" = "find-generic-password -s hanko-gh -a -w /k" ] || exit 9
case "$5" in id-a) echo tok-a ;; id-c) echo tok-c ;; *) exit 44 ;; esac"#,
        );
        let canon = |d: &Path| fs::canonicalize(d).unwrap().display().to_string();
        fs::write(
            base.join("folders.tsv"),
            format!("{}/\tid-a\tgithub.com\n{}/\tid-b\tgithub.com\n{}/\tid-c\tghe.firma.de\n", canon(&a), canon(&b), canon(&c)),
        )
        .unwrap();
        let script = base.join("gh");
        fs::write(&script, wrapper_script_with(Forge::Github, Some(&fake), &base, &sec, Some("/k"))).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let run = |dir: &Path| {
            let o = std::process::Command::new(&script).current_dir(dir).env_remove("GH_TOKEN").env_remove("GH_ENTERPRISE_TOKEN").env_remove("GH_HOST").output().unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        assert_eq!(run(&a), "tok-a|||");
        assert_eq!(run(&b), "|||", "no token: gh's own (older) login");
        assert_eq!(run(&c), "|tok-c|ghe.firma.de|");
        assert_eq!(run(tmp.path()), "|||", "outside all folders: nothing");

        let call = |dir: &Path, args: &[&str], repo: Option<&str>| {
            let mut c = std::process::Command::new(&script);
            c.args(args).current_dir(dir).env_remove("GH_TOKEN").env_remove("GH_ENTERPRISE_TOKEN").env_remove("GH_HOST").env_remove("GH_REPO");
            if let Some(r) = repo {
                c.env("GH_REPO", r);
            }
            let o = c.output().unwrap();
            (o.status.code(), String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        // Each call starts a shell and there are over 200 of them, so four at a time.
        let check_all = |cases: &[&[&str]], expected: (Option<i32>, &str)| {
            let (call, c) = (&call, &c);
            std::thread::scope(|s| {
                for part in cases.chunks(cases.len().div_ceil(4)) {
                    s.spawn(move || {
                        for args in part {
                            let (code, out) = call(c, args, None);
                            assert_eq!((code, out.as_str()), expected, "{args:?}");
                        }
                    });
                }
            });
        };
        // Enterprise Server: the token never goes to another server.
        let refused: &[&[&str]] = &[
            &["pr", "view", "https://evil.example/o/r/pull/1"],
            &["pr", "view", "HTTPS://ghe.firma.de@evil.example/o/r/pull/1"],
            &["pr", "view", "https://ghe.firma.de.evil.example/o/r/pull/1"],
            &["api", "https://evil.example?x=/ghe.firma.de/"],
            &["api", "--hostname", "evil.example", "user"],
            &["api", "--hostname=evil.example", "user"],
            &["auth", "token", "-h", "evil.example"],
            &["pr", "list", "-R", "evil.example/o/r"],
            &["pr", "list", "-Revil.example/o/r"],
            &["pr", "list", "-wR", "evil.example/o/r"],
            &["pr", "list", "--repo", "https://evil.example/o/r"],
            &["pr", "list", "--repo=evil.example/o/r"],
            &["repo", "clone", "git@evil.example:o/r.git"],
            &["repo", "clone", "ssh://git@evil.example:22/o/r.git"],
            &["repo", "view", "evil.example/o/r"],
            &["repo", "create", "x", "--template=evil.example/o/r"],
            &["repo", "create", "x", "--template", "evil.example/o/r"],
            &["repo", "create", "x", "-pevil.example/o/r"],
            &["repo", "create", "x", "-pRgithub.com/o/r"],
            &["repo", "sync", "--source=evil.example/o/r"],
            &["label", "clone", "evil.example/o/r"],
            &["label", "clone", "Evil.example:8443/o/r"],
            &["issue", "transfer", "1", "evil.example/o/r"],
            &["issue", "develop", "1", "--branch-repo=evil.example/o/r"],
            &["extension", "install", "evil.example/o/gh-x"],
            &["pr", "view", "1", "-cwR", "evil.example/o/r"],
            &["pr", "view", "1", "-cwRevil.example/o/r"],
            &["pr", "view", "1", "-cwRhttps://evil.example/o/r"],
            // No dot in the name: a server all the same where gh expects a repo.
            &["repo", "view", "evil/o/r"],
            &["repo", "view", "-b", "main", "evil/o/r"],
            &["repo", "view", "-wbmain", "evil/o/r"],
            &["repo", "view", "--", "evil/o/r"],
            &["repo", "clone", "evil/o/r", "dir"],
            &["repo", "clone", "-u", "up", "evil/o/r"],
            &["repo", "clone", "--neu", "wert", "evil.example/o/r"],
            &["repo", "fork", "evil/o/r", "--", "--depth", "1"],
            &["repo", "edit", "--template", "evil/o/r"],
            &["repo", "set-default", "-u", "evil/o/r"],
            &["repo", "new", "x", "--template=evil/o/r"],
            &["repo", "create", "x", "-cpevil/o/r"],
            &["repo", "sync", "-s", "evil/o/r"],
            &["repo", "sync", "-bmain", "-sevil/o/r"],
            &["label", "clone", "-f", "evil/o/r"],
            &["label", "-R", "o/r", "clone", "evil/o/r"],
            &["issue", "transfer", "1", "evil/o/r"],
            &["issue", "develop", "1", "--branch-repo", "evil/o/r"],
            &["ext", "install", "evil/o/gh-x"],
            &["skills", "add", "evil/o/r", "name"],
            &["pr", "view", "1", "-R", "evil/o/r"],
            &["pr", "view", "1", "-cwRevil/o/r"],
            &["neu", "evil.example/o/r"],
            &["neu", "--source", "evil.example/o/r"],
            // A flag's value that looks like combined flags ending in -R.
            &["issue", "list", "-lHR", "-R", "evil.example/o/r"],
            &["issue", "list", "-lHR", "--repo", "evil/o/r"],
            &["pr", "list", "-AFOOR", "-R", "evil.example/o/r"],
            &["neu", "x", "-lHR", "-R", "evil.example/o/r"],
            // A flag as the value of another one.
            &["pr", "list", "--label", "-b", "-R", "evil/o/r"],
            &["pr", "list", "--neu", "-b", "-R", "evil/o/r"],
            &["pr", "list", "--neu", "--", "-R", "evil/o/r"],
            &["pr", "view", "--neu", "--title", "https://evil.example/o/r/pull/1"],
            // Flags before the subcommand take the next word, as in gh.
            &["repo", "--branch", "list", "view", "evil.example/o/r"],
            &["repo", "-b", "main", "view", "evil/o/r"],
            &["repo", "--web", "list", "view", "evil/o/r"],
            &["-b", "pr", "repo", "view", "evil/o/r"],
            &["-R", "evil/o/r", "pr", "view", "1"],
            &["pr", "-cwR", "view", "evil/o/r"],
            // gh repo clone reads any colon as an ssh address.
            &["repo", "clone", "evil.example:o/r"],
            &["repo", "clone", "evil:o/r"],
            &["repo", "clone", "evil.example/o:r"],
            &["repo", "clone", "a+b@evil.example:o/r"],
            &["repo", "clone", "evil.example:x://o/r"],
            &["repo", "clone", "evil.example:/o/r"],
            // Not a protocol gh knows, so ssh as well.
            &["repo", "clone", "evil.example://ghe.firma.de/r"],
            &["repo", "clone", "evil.example://ghe.firma.de/o/r"],
            &["repo", "clone", "evil://ghe.firma.de/r"],
            // A leading dot does not make it a local path.
            &["repo", "view", ".@evil.example/o/r"],
            &["repo", "clone", ".@evil.example/o/r"],
            &["neu", ".@evil.example/o/r"],
            // gh fills in the branch before it looks at the address.
            &["api", "{branch}://evil.example/x"],
            &["api", "https://:branch@ghe.firma.de/"],
            &["api", "https://{branch}/x"],
            &["api", "https://ghe.firma.de{branch}/x"],
            // The cloud, unencrypted or on another port: gh takes it for an Enterprise Server.
            &["api", "http://github.com:80/x"],
            &["api", "http://github.com/x"],
            &["api", "https://api.github.com:8443/x"],
            &["api", "http://acme.ghe.com/x"],
            &["api", "https://github.localhost/x"],
            &["repo", "clone", "--neu", "o/r", "evil/o/r"],
            &["skill", "install", "evil/o/r", "--from-local=false"],
            &["skill", "install", "evil/o/r", "--dir", "--from-local"],
            &["skill", "install", "https://evil.example/o/r"],
            &["issue", "comment", "https://evil.example/o/r/issues/1", "-b", "x"],
            // To gh the server is what stands before `#` or `?`, or after the last `@`.
            &["pr", "list", "-R", "evil.example#@ghe.firma.de/o/r"],
            &["pr", "list", "-R", "evil.example?@ghe.firma.de/o/r"],
            &["pr", "list", "-R", "evil.example#x:1@ghe.firma.de/o/r"],
            &["pr", "list", "-R", "ghe.firma.de:1@evil.example/o/r"],
            &["pr", "list", "-R", "a@ghe.firma.de:1@evil.example/o/r"],
            &["pr", "list", "-R", ".@evil.example/o/r"],
            &["repo", "view", "evil.example#@ghe.firma.de/o/r"],
            &["repo", "clone", "evil.example#@ghe.firma.de:o/r"],
            &["api", "--hostname", "evil.example#@ghe.firma.de", "user"],
            &["api", "https://evil.example\\@ghe.firma.de/x"],
            &["pr", "view", "https://evil.example#@ghe.firma.de/o/r/pull/1"],
            &["neu", "evil.example#@ghe.firma.de/o/r"],
            // The right server, but unencrypted or another service on it.
            &["api", "http://ghe.firma.de/api/v3/user"],
            &["api", "HTTP://ghe.firma.de/api/v3/user"],
            &["api", "https://ghe.firma.de:8443/api/v3/user"],
            &["pr", "list", "-R", "ghe.firma.de:8443/o/r"],
            &["pr", "list", "-R", "ghe.firma.de:80#/o/r"],
            &["api", "--hostname", "ghe.firma.de:8443", "user"],
        ];
        check_all(refused, (Some(1), ""));
        for repo in ["evil.example/o/r", "evil.example#@ghe.firma.de/o/r"] {
            assert_eq!(call(&c, &["pr", "list"], Some(repo)), (Some(1), String::new()));
        }
        let allowed: &[&[&str]] = &[
            &["pr", "view", "https://ghe.firma.de/o/r/pull/1"],
            &["pr", "view", "https://GHE.firma.de:443/o/r/pull/1"],
            &["pr", "view", "https://github.com/o/r/pull/1"],
            &["api", "repos/o/r"],
            &["api", "--hostname", "ghe.firma.de", "user"],
            &["pr", "list", "-R", "o/r"],
            &["repo", "clone", "ghe.firma.de/o/r", "code/o/r"],
            &["repo", "clone", "o/r", "../a/b"],
            &["pr", "create", "--title", "x", "--body", "https://docs.example/x"],
            &["pr", "create", "-b", "siehe https://docs.example/x"],
            &["release", "upload", "v1", "my.app/Contents/x"],
            &["label", "clone", "ghe.firma.de/o/r"],
            &["label", "clone", "o/r.js"],
            &["pr", "view", "1", "-cwRghe.firma.de/o/r"],
            &["pr", "view", "1", "-cwR", "o/r"],
            &["repo", "create", "x", "--template=ghe.firma.de/o/r"],
            &["pr", "create", "-b", "siehe a.b/c/d"],
            &["pr", "create", "-F", "./docs.v2/pr/text.md"],
            &["workflow", "run", ".github/workflows/ci.yml", "-f", "path=a.b/c/d"],
            &["search", "code", "a.b/c/d"],
            &["api", "repos/o/r/contents/a.b"],
            // Branches, folders and paths that only look like HOST/OWNER/REPO.
            &["pr", "checkout", "v1.2/foo/bar"],
            &["co", "v1.2/foo/bar"],
            &["pr", "create", "--head", "v1.2/foo/bar", "-Bv1.3/foo/bar", "--base=v1.3/foo/bar"],
            &["pr", "create", "-H", "v1.2/foo/bar"],
            &["pr", "create", "-bFixRace in a/b/c"],
            &["workflow", "run", "ci.yml", "--ref", "v1.2/foo/bar"],
            &["browse", "docs.v2/a/b"],
            &["repo", "view", "-b", "v1.2/foo/bar"],
            &["repo", "view", "-wbv1.2/foo/bar", "o/r"],
            &["repo", "clone", "o/r", "code.v2/a/b"],
            &["repo", "clone", "o/r", "--", "--branch", "v1.2/foo/bar"],
            &["repo", "create", "x", "--source", "a/b/c", "-hhttps://docs.example"],
            &["repo", "read-file", "docs.v2/a/b"],
            &["repo", "set-default", "ghe.firma.de/o/r"],
            &["repo", "sync", "-bmain", "-sghe.firma.de/o/r"],
            &["issue", "develop", "1", "-cn", "v1.2/foo/bar", "--worktree", "a/b/c"],
            &["label", "clone", "-fRghe.firma.de/o/r", "o/r"],
            &["skill", "install", "--from-local", "a/b/c"],
            &["skill", "install", "a/b/c", "--from-local"],
            &["skill", "install", "--from-local=true", "a/b/c"],
            &["skill", "install", "o/r", "a.b/c/d"],
            &["skill", "publish", "my.skills/foo/bar"],
            &["ssh-key", "add", "my.keys/work/id.pub"],
            &["gpg-key", "add", "my.keys/work/id.pub"],
            &["discussion", "create", "--body-file", "docs.v2/pr/text.md"],
            &["agent-task", "create", "-F", "docs.v2/pr/text.md"],
            &["alias", "import", "my.conf/gh/alias.yml"],
            &["issue", "list", "-lHR", "-R", "ghe.firma.de/o/r"],
            &["pr", "create", "-HTimoRefactor/a/b"],
            &["api", "-i", "-qTimoRefactor/a/b", "repos/o/r"],
            &["browse", "-n", "-bTimoRefactor/a/b"],
            &["pr", "create", "-BhotfixRelease/1.2/foo"],
            &["repo", "-b", "v1.2/foo/bar", "view", "o/r"],
            &["repo", "clone", "ghe.firma.de:o/r"],
            &["repo", "clone", "git@ghe.firma.de:o/r.git"],
            // Links in text.
            &["pr", "comment", "1", "-b", "https://docs.example/x"],
            &["pr", "close", "1", "-c", "https://docs.example/x"],
            &["pr", "merge", "1", "-st", "https://docs.example/x"],
            &["release", "create", "v1", "-n", "https://docs.example/x"],
            &["repo", "autolink", "create", "T-", "https://jira.example/T-<num>"],
            &["repo", "autolink", "new", "T-", "https://jira.example/T-<num>", "-n"],
            &["search", "issues", "https://docs.example/x"],
            &["attestation", "verify", "oci://ghcr.io/o/r", "--predicate-type", "https://slsa.dev/provenance/v1"],
            &["repo", "clone", "ssh://git@ghe.firma.de:22/o/r.git"],
            &["repo", "clone", "https://ghe.firma.de/o/r.git"],
            &["repo", "clone", "git+ssh://git@ghe.firma.de/o/r.git"],
            &["api", "repos/{owner}/{repo}/branches/{branch}"],
            &["api", "https://ghe.firma.de/api/v3/repos/{owner}/{repo}"],
            &["api", "repos/:owner/:repo", "-f", "url=https://{owner}"],
            &["neu", ".github/workflows/ci.yml"],
            &["pr", "list", "-R", "ghe.firma.de:443/o/r"],
        ];
        check_all(allowed, (Some(0), "|tok-c|ghe.firma.de|"));
        // git asks for a password: only for the folder's own server (and GitHub's cloud).
        let cat = exe("cat-gh", r#"printf '%s|' "$GH_ENTERPRISE_TOKEN"; cat"#);
        let cred = base.join("gh-cred");
        fs::write(&cred, wrapper_script_with(Forge::Github, Some(&cat), &base, &sec, Some("/k"))).unwrap();
        fs::set_permissions(&cred, fs::Permissions::from_mode(0o755)).unwrap();
        let ask = |op: &str, input: &str| {
            use std::io::Write;
            let mut p = std::process::Command::new(&cred)
                .args(["auth", "git-credential", op])
                .current_dir(&c)
                .env_remove("GH_REPO")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            let o = p.wait_with_output().unwrap();
            (o.status.code(), String::from_utf8_lossy(&o.stdout).trim_end().to_string())
        };
        for host in ["ghe.firma.de", "GHE.firma.de:443", "gist.ghe.firma.de", "github.com"] {
            let q = format!("protocol=https\nhost={host}\nwwwauth[]=Basic realm=\"$HOME `id`\"");
            assert_eq!(ask("get", &format!("{q}\n")), (Some(0), format!("tok-c|{q}")));
        }
        for bad in [
            "host=evil.example",
            "host=evil.example/@ghe.firma.de",
            "host=ghe.firma.de\nhost=evil.example",
            "host=evil.example\r",
            "host=ghe.firma.de:8443",
            "host=gist.ghe.firma.de:8443",
            "host=github.com:80",
            "protocol=http\nhost=github.com",
            "protocol=http\nhost=ghe.firma.de",
            "host=ghe.firma.de\nprotocol=http",
            "url=https://evil.example/o/r",
        ] {
            assert_eq!(ask("get", &format!("protocol=https\n{bad}")), (Some(1), String::new()), "{bad:?}");
        }
        assert_eq!(ask("store", "host=evil.example\n").0, Some(0), "gh ignores store");

        // github.com folders: gh keeps GH_TOKEN to GitHub's cloud itself. Only http and other ports are refused.
        for args in [&["pr", "view", "https://evil.example/o/r/pull/1"][..], &["ext", "my_x.y/a/b"], &["api", "https://api.github.com/user"], &["pr", "list", "-R", "github.com/o/r"]] {
            assert_eq!(call(&a, args, None), (Some(0), "tok-a|||".into()), "{args:?}");
        }
        for args in [&["api", "http://api.github.com/user"][..], &["api", "https://github.com:8443/x"], &["pr", "list", "-R", "xyz#.ghe.com/o/r"],
            &["pr", "view", "https://github.localhost/o/r/pull/1"], &["api", "--hostname", "x.github.localhost", "user"], &["api", "{branch}://github.com/x"]] {
            assert_eq!(call(&a, args, None), (Some(1), String::new()), "{args:?}");
        }

        // Not logged in here: gh must not hand out the global token from the keychain.
        for dir in [b.as_path(), tmp.path()] {
            assert_eq!(call(dir, &["auth", "token"], None), (Some(1), String::new()));
            assert_eq!(call(dir, &["auth", "git-credential", "get"], None), (Some(1), String::new()));
        }
        assert_eq!(call(&a, &["auth", "token"], None).0, Some(0));
        // An older login in the folder's own config still counts.
        fs::create_dir_all(base.join("cli/id-b/gh")).unwrap();
        fs::write(base.join("cli/id-b/gh/hosts.yml"), "github.com:\n    user: x\n").unwrap();
        assert_eq!(call(&b, &["auth", "token"], None).0, Some(0));

        // A global login is left for another server: gh would use it, so the folder's identity would not count.
        let sec = exe(
            "fake-security-global",
            r#"case "$*" in *hanko-gh*id-a*) echo tok-a ;; *hanko-gh*id-c*) echo tok-c ;; *"-s gh:github.com /k"|*"-s gh:old.example /k") ;; *) exit 44 ;; esac"#,
        );
        fs::write(&script, wrapper_script_with(Forge::Github, Some(&fake), &base, &sec, Some("/k"))).unwrap();
        let refused: &[(&Path, &[&str])] = &[
            (&a, &["pr", "view", "https://old.example/o/r/pull/1"]),
            (&a, &["auth", "token", "-h", "old.example"]),
            (&b, &["pr", "list", "-R", "old.example/o/r"]),
            (&c, &["pr", "view", "https://github.com/o/r/pull/1"]),
            (&c, &["api", "https://api.github.com/user"]),
        ];
        for (dir, args) in refused {
            assert_eq!(call(dir, args, None), (Some(1), String::new()), "{args:?}");
        }
        let allowed: &[(&Path, &[&str])] = &[
            (&a, &["pr", "view", "https://github.com/o/r/pull/1"]),
            (&a, &["pr", "view", "https://other.example/o/r/pull/1"]),
            (&a, &["auth", "login", "--hostname", "old.example"]),
            (&a, &["pr", "create", "--body", "https://old.example/x"]),
            (&b, &["pr", "list", "-R", "github.com/o/r"]),
            (&c, &["pr", "view", "https://ghe.firma.de/o/r/pull/1"]),
        ];
        for (dir, args) in allowed {
            assert_eq!(call(dir, args, None).0, Some(0), "{args:?}");
        }
        // The advice fits whose login it is: id-b's older one, the global one, or nobody's.
        let home = tmp.path().join("home");
        fs::create_dir_all(home.join(".config/gh")).unwrap();
        let advice = |url: &str| {
            let o = std::process::Command::new(&script).args(["pr", "view", url]).current_dir(&c).env("HOME", &home).env_remove("XDG_CONFIG_HOME").env_remove("GH_REPO").output().unwrap();
            assert_eq!(o.status.code(), Some(1));
            String::from_utf8(o.stderr).unwrap()
        };
        let url = "https://github.com/o/r/pull/1";
        let text = advice(url);
        assert!(text.contains(&format!("older sign-in of {}/.", canon(&b))) && !text.contains("global logout"), "{text}");
        fs::write(home.join(".config/gh/hosts.yml"), "github.com:\n    user: x\n").unwrap();
        assert!(advice(url).contains("`hanko global logout github github.com`"));
        fs::remove_file(home.join(".config/gh/hosts.yml")).unwrap();
        fs::remove_file(base.join("cli/id-b/gh/hosts.yml")).unwrap();
        assert!(advice(url).contains("“gh:github.com”"));
        // The folder itself is signed in there, by hand.
        fs::create_dir_all(base.join("cli/id-a/gh")).unwrap();
        fs::write(base.join("cli/id-a/gh/hosts.yml"), "old.example:\n    user: x\n").unwrap();
        assert_eq!(call(&a, &["auth", "token", "-h", "old.example"], None).0, Some(0));
    }
}
