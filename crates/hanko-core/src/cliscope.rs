//! glab/gh logins per folder instead of globally.
//!
//! Every folder gets its own glab/gh config directory below hanko's data
//! folder (`cli/<profile-id>/<gh|glab>`). Tokens stay where glab and gh put
//! them, in the macOS keychain; these directories hold no secrets.
//!
//! In the terminal, small wrapper scripts (`bin/gh`, `bin/glab`) pick the
//! directory from the current folder via `folders.tsv` and then run the real
//! binary. Outside all folders they use an empty directory, so there is no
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
            return Err(format!("Ungültige Profil-ID {profile_id:?}"));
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
        fs::remove_dir_all(&dir).map_err(|e| format!("{} löschen: {e}", dir.display()))
    }

    /// The folder's login. Without a config directory there is none, and
    /// glab/gh are not even asked (they would create the directory).
    pub fn folder_status(&self, p: &Profile) -> Result<AuthStatus, String> {
        let (Some(forge), Some(host)) = (p.forge, p.forge_host.as_deref()) else {
            return Err(format!("„{}“ hat keine Anmeldung (GitLab/GitHub) eingestellt", p.name));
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
            let st = self.folder_status(o).map_err(|e| format!("Anmeldung von „{}“ prüfen: {e}", o.name))?;
            out.push((format!("„{}“", o.name), st));
        }
        if global {
            out.push(("die globale Anmeldung".into(), forge::status(&Cfg::Global, forge, host)?));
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
        fs::create_dir_all(&self.base).map_err(|e| format!("{} anlegen: {e}", self.base.display()))?;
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
        fs::create_dir_all(&bin).map_err(|e| format!("{} anlegen: {e}", bin.display()))?;
        for forge in [Forge::Github, Forge::Gitlab] {
            let tool = forge.cli();
            let real = paths::resolve_bin(tool).ok();
            let path = bin.join(tool);
            // With a wrong `HANKO_DATA_DIR` this could be the real gh.
            if fs::symlink_metadata(&path).is_ok() && !is_own_wrapper(&path) {
                return Err(format!("{} ist nicht von hanko und wird nicht überschrieben. Ist HANKO_DATA_DIR richtig gesetzt?", path.display()));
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
    /// Only for hanko's own binaries (`hanko-app` is the app before bundling), never for test runners.
    fn link_cli(&self, bin: &Path) -> Result<(), String> {
        // Resolved: started through one of its own links, `bin/hanko` would end up pointing at itself.
        let Ok(exe) = std::env::current_exe().and_then(fs::canonicalize) else { return Ok(()) };
        if exe.file_name().is_none_or(|n| n != "hanko" && n != "hanko-app") {
            return Ok(());
        }
        let link = bin.join("hanko");
        if fs::read_link(&link).is_ok_and(|t| t == exe) {
            return Ok(());
        }
        match fs::symlink_metadata(&link) {
            Ok(m) if !m.file_type().is_symlink() => return Err(format!("{} ist nicht von hanko und wird nicht überschrieben", link.display())),
            Ok(_) => fs::remove_file(&link).map_err(|e| format!("{} ersetzen: {e}", link.display()))?,
            Err(_) => {}
        }
        std::os::unix::fs::symlink(&exe, &link).map_err(|e| format!("{} anlegen: {e}", link.display()))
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
                return Err(format!("{} ist nicht von hanko und wird nicht überschrieben", link.display()));
            }
        }
        Ok(())
    }

    fn make_links(&self) -> Result<(), String> {
        let dir = self.link_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("{} anlegen: {e}", dir.display()))?;
        for (link, target) in self.links() {
            // An own `hanko` there (e.g. a copied CLI) stays; `bin/hanko` is missing in test runs.
            if fs::symlink_metadata(&link).is_err() && fs::symlink_metadata(&target).is_ok() {
                std::os::unix::fs::symlink(&target, &link).map_err(|e| format!("{} anlegen: {e}", link.display()))?;
            }
        }
        Ok(())
    }

    fn remove_links(&self) -> Result<(), String> {
        for (link, target) in self.links() {
            if is_link_to(&link, &target) {
                fs::remove_file(&link).map_err(|e| format!("{} löschen: {e}", link.display()))?;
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
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let own = match name.as_str() {
                "gh" | "glab" => is_own_wrapper(&path),
                "hanko" => fs::read_link(&path).is_ok_and(|t| t.file_name().is_some_and(|n| n == "hanko" || n == "hanko-app")),
                // Left over from an interrupted `write_atomic`.
                n => (n.starts_with(".gh.tmp-") || n.starts_with(".glab.tmp-")) && is_own_wrapper(&path),
            };
            if own {
                fs::remove_file(&path).map_err(|e| format!("{} löschen: {e}", path.display()))?;
            }
        }
        // Only an empty folder goes; anything else in there is not hanko's.
        match fs::remove_dir(&bin) {
            Err(e) if e.kind() != std::io::ErrorKind::DirectoryNotEmpty => Err(format!("{} löschen: {e}", bin.display())),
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
                Err(e) => return Err(format!("~/{name} lesen: {e}")),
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
                fs::remove_file(&file).map_err(|e| format!("{} löschen: {e}", file.display()))?;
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
            fs::remove_dir_all(&dir).map_err(|e| format!("{} löschen: {e}", dir.display()))?;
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
                for l in &logins {
                    gh::logout(&cfg, host, l)?;
                }
                gh::forget(&cfg, host)
            }
        }
    }

    /// Removes a login from glab/gh's global config. Keychain entries a
    /// folder still uses stay; the global config just forgets the server.
    pub fn global_logout(&self, forge: Forge, host: &str, profiles: &[Profile]) -> Result<(), String> {
        let own = forge::status(&Cfg::Global, forge, host)?;
        let others: Vec<AuthStatus> = self.other_logins(forge, host, None, profiles, false)?.into_iter().map(|(_, s)| s).collect();
        match release(forge, &own, &others) {
            Release::Keep if forge == Forge::Gitlab => glab::forget(&Cfg::Global, host),
            Release::Keep => gh::forget(&Cfg::Global, host),
            Release::Server => glab::remove(&Cfg::Global, host),
            Release::Accounts(logins) => {
                for l in &logins {
                    gh::logout(&Cfg::Global, host, l)?;
                }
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
        .filter(|(_, st)| st.has_login() && (st.user.as_deref() != Some(login) || st.accounts.iter().any(|a| a.login != login)))
        .map(|(name, st)| format!("{name} (als {})", st.user.unwrap_or_else(|| "unbekannt".into())))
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
const WRAPPER_HEADER: &str = "#!/bin/sh\n# hanko: startet ";

fn is_own_wrapper(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.starts_with(WRAPPER_HEADER))
}

fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("{} anlegen: {e}", dir.display()))?;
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
        let Ok(abs) = paths::expand_tilde_with(&p.directory, home) else { continue };
        let mut dirs = vec![abs.to_string_lossy().into_owned()];
        if let Ok(real) = fs::canonicalize(&abs) {
            dirs.push(real.to_string_lossy().into_owned());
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
            BEGIN if inside => return Err("hanko-Startmarker doppelt ohne Endmarker; bitte manuell bereinigen".into()),
            BEGIN => inside = true,
            END if inside => inside = false,
            _ if !inside => out.push(l),
            _ => {}
        }
    }
    if inside {
        return Err(format!("„{BEGIN}“ ohne „{END}“; bitte manuell bereinigen, es wurde nichts geändert"));
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut s = out.join("\n");
    if let Some(line) = line {
        if !s.is_empty() {
            s.push_str("\n\n");
        }
        s.push_str(&format!("{BEGIN}\n# glab/gh nur mit der Anmeldung des jeweiligen Ordners (verwaltet von hanko)\n{line}\n{END}"));
    }
    if !s.is_empty() {
        s.push('\n');
    }
    Ok(s)
}

/// gh sends `GH_ENTERPRISE_TOKEN` to every server that is not GitHub's own cloud, so one
/// pasted link (`gh pr view https://evil.example/…`) would hand the token to a stranger.
/// Defines `guard "$@"`: exits if an argument or `GH_REPO` names a server other than `$host`.
/// Values of pure text flags (`--body`, `--title`, …) may contain any link. Foreign git
/// remotes need no check: gh ignores them because of `GH_HOST`.
/// Not covered: hosts hidden in gh aliases and extensions.
const HOST_GUARD: &str = r#"lower() { printf '%s' "$1" | LC_ALL=C /usr/bin/tr 'A-Z' 'a-z'; }
foreign() { # [user@]host[:port]; github.com and *.ghe.com never get the enterprise token
  h=${1##*@}; h=$(lower "${h%%:*}")
  case "$h" in "$host"|github.com|*.github.com|*.ghe.com) return 1 ;; esac
  other=$h
}
foreign_url() { # scheme://host/… or user@host:path
  case "$1" in
    *://*)
      case "${1%%://*}" in ''|*[!a-zA-Z0-9+.-]*) return 1 ;; esac
      h=${1#*://}; foreign "${h%%[/?#]*}" ;;
    *@*:*)
      case "${1%%:*}" in *[!a-zA-Z0-9_.@-]*) return 1 ;; esac
      foreign "${1%%:*}" ;;
    *) return 1 ;;
  esac
}
foreign_repo() { # URL or HOST/OWNER/REPO
  case "$1" in
    *://*|*@*:*) foreign_url "$1" ;;
    */*/*) foreign "${1%%/*}" ;;
    *) return 1 ;;
  esac
}
refuse() {
  printf 'hanko: %s ist nicht der Server dieses Ordners (%s). gh würde das Token dorthin schicken, deshalb abgebrochen.\n' "$(printf '%s' "$other" | LC_ALL=C /usr/bin/tr -d '\000-\037\177')" "$host" >&2
  exit 1
}
guard() {
  if foreign_repo "${GH_REPO-}"; then refuse; fi
  cmd=${1-}; next=
  for a in "$@"; do
    was=$next; next=
    case "$was" in
      text) continue ;;
      repo) if foreign_repo "$a"; then refuse; fi; continue ;;
      host) if foreign "$a"; then refuse; fi; continue ;;
    esac
    case "$a" in
      --repo) next=repo ;;
      --repo=*) if foreign_repo "${a#*=}"; then refuse; fi ;;
      --hostname) next=host ;;
      --hostname=*) if foreign "${a#*=}"; then refuse; fi ;;
      --body|--title|--notes|--description|--homepage) next=text ;;
      --body=*|--title=*|--notes=*|--description=*|--homepage=*) ;;
      --*=*) if foreign_url "${a#*=}"; then refuse; fi ;;
      --*) ;;
      -h) if [ "$cmd" = auth ]; then next=host; fi ;;
      -R|-[a-zA-Z]R) next=repo ;;
      -R*|-[a-zA-Z]R*) v=${a#*R}; if foreign_repo "${v#=}"; then refuse; fi ;;
      -?*) v=${a#-?}; if foreign_url "${v#=}"; then refuse; fi ;;
      *)
        if foreign_url "$a"; then refuse; fi
        # `gh repo view HOST/OWNER/REPO`; the dot tells a server from a local path.
        case "$cmd:$a" in
          repo:.*|repo:/*) ;;
          repo:*/*/*) case "${a%%/*}" in *.*) if foreign_repo "$a"; then refuse; fi ;; esac ;;
        esac ;;
    esac
  done
}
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
        None => format!("echo \"hanko: {tool} ist nicht installiert (brew install {tool})\" >&2\nexit 127"),
    };
    // gh: the folder's own token from hanko's keychain entry, if it has one.
    let token = match forge {
        Forge::Gitlab => String::new(),
        Forge::Github => format!(
            r#"{HOST_GUARD}token=
if [ "$profile" != {NONE} ] && token="$({sec} find-generic-password -s {svc} -a "$profile" -w{kc} 2>/dev/null)" && [ -n "$token" ]; then
  case "$host" in
    ""|github.com|*.ghe.com) GH_TOKEN=$token; export GH_TOKEN ;;
    *) guard "$@"; GH_ENTERPRISE_TOKEN=$token GH_HOST=$host; export GH_ENTERPRISE_TOKEN GH_HOST ;;
  esac
fi
# Without a login here gh would still hand out the global token from the keychain.
if [ -z "$token" ] && [ ! -s "$base/cli/$profile/gh/hosts.yml" ] && [ "$1" = auth ]; then
  case "$2" in token|git-credential)
    echo "hanko: gh ist hier nicht angemeldet." >&2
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
        r#"{WRAPPER_HEADER}{tool} mit der Anmeldung des aktuellen Ordners.
# Außerhalb der Ordner in hanko gibt es keine Anmeldung. Verwaltet von hanko,
# Änderungen werden überschrieben.
base={base}
here="$(pwd -P 2>/dev/null || pwd)/"
profile={NONE}
host=
if [ -r "$base/folders.tsv" ]; then
  while IFS='	' read -r folder id host; do
    case "$here" in "$folder"*) profile=$id; break ;; esac
  done < "$base/folders.tsv"
fi
if [ "$profile" = {NONE} ] && [ "$1" = auth ] && [ "$2" = login ]; then
  echo "hanko: {tool}-Anmeldungen gelten nur pro Ordner. Bitte in hanko oder in einem Ordner aus hanko anmelden." >&2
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
        }
    }

    fn st(forge: Forge, user: Option<&str>, authenticated: bool, accounts: &[&str]) -> AuthStatus {
        AuthStatus {
            forge,
            host: "h".into(),
            authenticated,
            user: user.map(Into::into),
            accounts: accounts.iter().map(|l| forge::Account { login: (*l).into(), active: Some(*l) == user, ok: authenticated, shared: true }).collect(),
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
        let logins = |s: AuthStatus| vec![("„x“".to_string(), s)];
        assert!(other_accounts(logins(st(Forge::Gitlab, Some("t"), true, &["t"])), "t").is_empty());
        assert_eq!(other_accounts(logins(st(Forge::Gitlab, Some("a"), true, &["a"])), "t"), ["„x“ (als a)"]);
        // Expired: the user is still someone else. No login at all: nobody to disturb.
        assert_eq!(other_accounts(logins(st(Forge::Gitlab, Some("a"), false, &["a"])), "t").len(), 1);
        assert_eq!(other_accounts(logins(st(Forge::Gitlab, None, true, &[])), "t"), ["„x“ (als unbekannt)"]);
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
        assert!(scope.install(&[], false).unwrap_err().contains("nicht von hanko"));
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
        assert!(scope.install(&[], false).unwrap_err().contains("nicht von hanko"));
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
        ];
        for args in refused {
            assert_eq!(call(&c, args, None), (Some(1), String::new()), "{args:?}");
        }
        assert_eq!(call(&c, &["pr", "list"], Some("evil.example/o/r")), (Some(1), String::new()));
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
        ];
        for args in allowed {
            assert_eq!(call(&c, args, None), (Some(0), "|tok-c|ghe.firma.de|".into()), "{args:?}");
        }
        // github.com folders: no guard, gh keeps GH_TOKEN to GitHub's cloud itself.
        assert_eq!(call(&a, &["pr", "view", "https://evil.example/o/r/pull/1"], None).0, Some(0));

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
    }
}
