//! "Remove hanko completely": undoes everything hanko changed, so the app
//! can be thrown away and the machine is back to its state before hanko.
//!
//! Order: Git first (one write, aborts everything on failure), then the
//! per-file and CLI steps best-effort, hanko's own data folder last.
//! Stays on purpose: SSH keys (may be registered at a server, not
//! recoverable) and the backups (the way back if anything was wrong).

use crate::cliscope::{self, CliScope};
use crate::gitconfig::GitConfigPaths;
use crate::{instance, paths};
use crate::profiles::{self, Profile};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Login {
    pub folder: String,
    pub cli: &'static str,
    pub host: String,
}

/// What `run` would do, for the confirmation dialog.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// `~/.gitconfig` has hanko's block.
    pub gitconfig_block: bool,
    /// Folders set up by hand before hanko: `(folder, file)`, rule goes back.
    pub restore_rules: Vec<(String, String)>,
    /// `~/.gitconfig-<name>` files hanko wrote.
    pub managed_files: Vec<String>,
    /// At least one shell file (see `cliscope::SHELL_FILES`) has hanko's block.
    pub shell_block: bool,
    pub wrapper: bool,
    /// Folders with their own glab/gh config (logged out, token removed).
    pub logins: Vec<Login>,
    pub data_dir: String,
    /// Stay: SSH keys that exist.
    pub ssh_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub done: Vec<String>,
    pub backups: Vec<String>,
    pub errors: Vec<String>,
    pub kept_ssh_keys: Vec<String>,
}

fn tilde(g: &GitConfigPaths, p: &std::path::Path) -> String {
    paths::contract_tilde_with(&p.to_string_lossy(), &g.home)
}

/// Adopted folders whose rule is active and whose file still exists.
fn adopted(g: &GitConfigPaths, profiles: &[Profile], entries: &[(String, String)]) -> Vec<(String, String)> {
    profiles
        .iter()
        .filter(|p| p.config_file.is_some() && GitConfigPaths::is_applied_in(entries, p))
        .filter(|p| g.identity_file(p).is_ok_and(|f| f.exists()))
        .map(|p| (p.directory.clone(), p.include_path()))
        .collect()
}

fn managed_files(g: &GitConfigPaths, profiles: &[Profile]) -> Vec<std::path::PathBuf> {
    profiles
        .iter()
        .filter(|p| p.config_file.is_none())
        .filter_map(|p| g.identity_file(p).ok())
        .filter(|f| GitConfigPaths::is_managed_file(f))
        .collect()
}

fn logins(scope: &CliScope, profiles: &[Profile]) -> Vec<Login> {
    profiles
        .iter()
        .filter_map(|p| {
            let (forge, host) = (p.forge?, p.forge_host.clone()?);
            scope.has_folder_login(p).then(|| Login { folder: p.name.clone(), cli: forge.cli(), host })
        })
        .collect()
}

fn ssh_keys(g: &GitConfigPaths, profiles: &[Profile]) -> Vec<String> {
    let mut keys: Vec<String> = profiles
        .iter()
        .filter_map(|p| p.ssh_key_path.clone())
        .filter(|k| paths::expand_tilde_with(k, &g.home).is_ok_and(|f| f.exists()))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Everything hanko itself creates in its data folder (plus write_atomic's
/// temp files and Finder's `.DS_Store`).
const OWN_ENTRIES: &[&str] = &["profiles.json", "folders.tsv", ".lock", instance::LOCK, instance::SOCKET, "known_hosts", crate::companions::STATE, crate::update::STATE, "bin", "cli", ".DS_Store"];

fn is_own_entry(name: &str) -> bool {
    OWN_ENTRIES.contains(&name)
        || name
            .strip_prefix('.')
            .and_then(|n| n.split_once(".tmp-"))
            .is_some_and(|(file, _)| OWN_ENTRIES.contains(&file))
}

/// Entries of `dir` (as paths below the data folder) that `own` does not recognise.
/// A missing folder has none; one that cannot be read is an error, never "nothing foreign".
fn foreign_in(base: &Path, dir: &Path, own: impl Fn(&Path, &str) -> bool) -> std::io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut out = vec![];
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if name != ".DS_Store" && !own(&path, &name) {
            out.push(path.strip_prefix(base).unwrap_or(&path).to_string_lossy().into_owned());
        }
    }
    Ok(out)
}

/// Everything in the data folder that hanko did not put there. `bin` and `cli` are common
/// names, so their contents count too: `bin/` holds only wrappers and the link to hanko,
/// `cli/` only `<profile id>/<gh|glab>/` (what is in those belongs to gh and glab).
fn foreign_entries(base: &Path) -> std::io::Result<Vec<String>> {
    let mut out = foreign_in(base, base, |_, n| is_own_entry(n))?;
    if !out.is_empty() {
        return Ok(out);
    }
    out.extend(foreign_in(base, &base.join("bin"), |p, _| cliscope::is_own_bin_entry(p))?);
    let cli = base.join("cli");
    let unknown = foreign_in(base, &cli, |p, n| profiles::is_valid_id(n) && p.is_dir())?;
    if !unknown.is_empty() {
        out.extend(unknown);
        return Ok(out);
    }
    if cli.is_dir() {
        for entry in std::fs::read_dir(&cli)? {
            let dir = entry?.path();
            if dir.is_dir() {
                out.extend(foreign_in(base, &dir, |p, n| matches!(n, "gh" | "glab") && p.is_dir())?);
            }
        }
    }
    Ok(out)
}

/// The data folder is deleted recursively, and its location can come from
/// `HANKO_DATA_DIR`. So it must be provably hanko's before anything happens:
/// a real folder (no symlink), not `/`, the home folder or above it, and
/// holding nothing but hanko's own entries, also inside `bin` and `cli`. A missing folder is fine.
pub fn check_data_dir(dir: &std::path::Path, home: &std::path::Path) -> Result<(), String> {
    let shown = paths::contract_tilde_with(&dir.to_string_lossy(), home);
    let refuse = |why: &str| Err(format!("{shown} will not be deleted: {why}\nNothing was changed. Is HANKO_DATA_DIR set correctly?"));
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{shown}: {e}")),
    };
    if !meta.is_dir() {
        return refuse("not a folder (or a symlink)");
    }
    let real = std::fs::canonicalize(dir).map_err(|e| format!("{shown}: {e}"))?;
    let real_home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    if real.parent().is_none() || real_home.starts_with(&real) {
        return refuse("this is the home folder or a folder above it");
    }
    let mut list = foreign_entries(&real).map_err(|e| format!("Could not read {shown}: {e}"))?;
    if !list.is_empty() {
        list.sort();
        list.truncate(5);
        return refuse(&format!("it holds files that do not belong to hanko ({})", list.join(", ")));
    }
    Ok(())
}

pub fn plan(g: &GitConfigPaths, scope: &CliScope, profiles: &[Profile]) -> Result<Plan, String> {
    check_data_dir(&scope.base, &g.home)?;
    let entries = g.block_entries()?;
    let w = scope.status();
    Ok(Plan {
        gitconfig_block: g.has_block()?,
        restore_rules: adopted(g, profiles, &entries),
        managed_files: managed_files(g, profiles).iter().map(|f| tilde(g, f)).collect(),
        shell_block: scope.any_shell_block(),
        wrapper: w.installed || scope.any_link(),
        logins: logins(scope, profiles),
        data_dir: tilde(g, &scope.base),
        ssh_keys: ssh_keys(g, profiles),
    })
}

pub fn run(g: &GitConfigPaths, scope: &CliScope, profiles: &[Profile]) -> Result<Report, String> {
    // 0. Before anything changes: the data folder deleted in step 4 is hanko's.
    check_data_dir(&scope.base, &g.home)?;
    let mut r = Report { done: vec![], backups: vec![], errors: vec![], kept_ssh_keys: ssh_keys(g, profiles) };

    // 1. Git, in one write. If this fails nothing else is touched.
    let entries = g.block_entries()?;
    let handed_back = adopted(g, profiles, &entries);
    if let Some(b) = g.release_all(&handed_back)? {
        r.backups.push(tilde(g, &b));
        r.done.push("Removed the hanko block from ~/.gitconfig".into());
        for (dir, file) in &handed_back {
            r.done.push(format!("{dir} uses your own rule with {file} again"));
        }
    }
    for f in managed_files(g, profiles) {
        match std::fs::remove_file(&f) {
            Ok(()) => r.done.push(format!("Deleted {}", tilde(g, &f))),
            Err(e) => r.errors.push(format!("Could not delete {}: {e}", tilde(g, &f))),
        }
    }

    // 2. glab/gh logins of the folders (keychain tokens included).
    for p in profiles {
        let (Some(forge), Some(host)) = (p.forge, p.forge_host.as_deref()) else { continue };
        if !scope.has_folder_login(p) {
            continue;
        }
        match scope.folder_purge(p, profiles) {
            Ok(()) => r.done.push(format!("Signed out of {} in “{}” ({host})", forge.cli(), p.name)),
            Err(e) => r.errors.push(format!("Could not sign out of {} in “{}”: {e}", forge.cli(), p.name)),
        }
    }

    // 3. Links in ~/.local/bin, blocks in the shell files and the wrapper scripts.
    let had = scope.status().shell_files;
    let had_links = scope.any_link();
    match scope.uninstall() {
        Ok(c) => {
            r.backups.extend(c.backups);
            if had_links {
                r.done.push(format!("Removed the links in {}", c.status.link_dir));
            }
            if !had.is_empty() {
                r.done.push(format!("Removed the hanko block from {}", had.join(", ")));
            }
        }
        Err(e) => r.errors.push(format!("Could not remove the wrappers: {e}")),
    }

    // 4. hanko's own data: folder list, CLI configs, profiles.json.
    let dir = &scope.base;
    if dir.exists() {
        // Checked again right before the delete: steps 1-3 ran in between.
        if let Err(e) = check_data_dir(dir, &g.home) {
            r.errors.push(e);
        } else {
            match std::fs::remove_dir_all(dir) {
                Ok(()) => r.done.push(format!("Deleted {}", tilde(g, dir))),
                Err(e) => r.errors.push(format!("Could not delete {}: {e}", tilde(g, dir))),
            }
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitconfig::{BEGIN, END};
    use std::fs;

    fn profile(id: &str, name: &str, dir: &str, config_file: Option<&str>) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            directory: dir.into(),
            git_user_name: "A".into(),
            git_user_email: "a@b.c".into(),
            ssh_key_path: Some("~/.ssh/id_test".into()),
            forge: None,
            forge_host: None,
            config_file: config_file.map(Into::into),
            linked: vec![],
        }
    }

    /// A wrong `HANKO_DATA_DIR` (home, a folder above it, a folder with
    /// other files, a symlink) stops the uninstall before anything changes.
    #[test]
    fn refuses_data_dirs_that_are_not_hankos() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir_all(home.join("code")).unwrap();
        fs::write(home.join("code/main.rs"), "fn main() {}").unwrap();
        fs::write(home.join(".gitconfig"), format!("{BEGIN}\n[includeIf \"gitdir:~/a/\"]\n    path = ~/.gitconfig-a\n{END}\n")).unwrap();
        let g = GitConfigPaths { home: home.clone() };
        for (base, why) in [
            (home.clone(), "home folder"),
            (tmp.path().to_path_buf(), "home folder"),
            (home.join("code"), "do not belong to hanko (main.rs)"),
        ] {
            let scope = CliScope { base: base.clone(), home: home.clone() };
            let e = run(&g, &scope, &[]).unwrap_err();
            assert!(e.contains(why), "{e}");
            assert!(plan(&g, &scope, &[]).is_err());
        }
        // The real folder behind a symlink is not followed either.
        let real = tmp.path().join("real");
        fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, tmp.path().join("link")).unwrap();
        let scope = CliScope { base: tmp.path().join("link"), home: home.clone() };
        assert!(run(&g, &scope, &[]).unwrap_err().contains("symlink"));
        // Nothing was touched.
        assert!(home.join("code/main.rs").exists() && real.exists());
        assert!(fs::read_to_string(home.join(".gitconfig")).unwrap().contains(BEGIN));

        // hanko's own entries and temp files are fine; a missing folder too.
        let own = home.join("Library/Application Support/io.github.timosg.hanko");
        fs::create_dir_all(own.join("cli")).unwrap();
        for f in ["profiles.json", "folders.tsv", ".lock", "app.lock", "app.sock", ".profiles.json.tmp-42"] {
            fs::write(own.join(f), "").unwrap();
        }
        assert!(check_data_dir(&own, &home).is_ok());
        assert!(check_data_dir(&home.join("missing"), &home).is_ok());
        fs::write(own.join(".other.tmp-1"), "").unwrap();
        assert!(check_data_dir(&own, &home).is_err());
    }

    /// `bin` and `cli` are common names: someone else's folder with just those (e.g.
    /// `HANKO_DATA_DIR=~/work`) must survive with everything in it.
    #[test]
    fn refuses_foreign_files_inside_bin_and_cli() {
        for file in ["bin/deploy.sh", "bin/gh", "cli/src/main.rs", "cli/notes.txt", "cli/none/gh.txt"] {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path().join("home");
            let base = home.join("work");
            let path = base.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "mine").unwrap();
            let g = GitConfigPaths { home: home.clone() };
            let scope = CliScope { base: base.clone(), home: home.clone() };
            let r = run(&g, &scope, &[]);
            assert!(path.exists(), "{file} was deleted");
            assert!(r.unwrap_err().contains("do not belong to hanko"), "{file}");
            assert!(plan(&g, &scope, &[]).is_err());
        }
    }

    /// Everything hanko wrote in a throwaway HOME goes; the adopted rule,
    /// the user's own file, SSH keys and the rest of the files stay.
    #[test]
    fn removes_everything_and_hands_adopted_rules_back() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        let g = GitConfigPaths { home: home.clone() };
        let base = home.join("Library/Application Support/io.github.timosg.hanko");
        let scope = CliScope { base: base.clone(), home: home.clone() };

        fs::create_dir_all(home.join(".config/git")).unwrap();
        fs::create_dir_all(home.join(".ssh")).unwrap();
        fs::write(home.join(".ssh/id_test"), "key").unwrap();
        fs::write(home.join(".config/git/k"), "[user]\n    email = k@k.k\n").unwrap();
        fs::write(home.join(".gitconfig-a"), "# Managed by hanko\n[user]\n    email = a@b.c\n").unwrap();
        fs::write(
            home.join(".gitconfig"),
            format!("[user]\n    name = A\n{BEGIN}\n[includeIf \"gitdir:~/a/\"]\n    path = ~/.gitconfig-a\n[includeIf \"gitdir:~/k/\"]\n    path = ~/.config/git/k\n{END}\n"),
        )
        .unwrap();
        fs::write(home.join(".zshrc"), "alias ll='ls -l'\n").unwrap();
        let profiles = [profile("1", "a", "~/a/", None), profile("2", "k", "~/k/", Some("~/.config/git/k"))];
        scope.install(&profiles, true).unwrap();

        let plan = plan(&g, &scope, &profiles).unwrap();
        assert!(plan.gitconfig_block && plan.shell_block && plan.wrapper);
        assert_eq!(plan.restore_rules, [("~/k/".to_string(), "~/.config/git/k".to_string())]);
        assert_eq!(plan.managed_files, ["~/.gitconfig-a"]);
        assert_eq!(plan.ssh_keys, ["~/.ssh/id_test"]);

        let r = run(&g, &scope, &profiles).unwrap();
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(
            fs::read_to_string(home.join(".gitconfig")).unwrap(),
            "[user]\n    name = A\n[includeIf \"gitdir:~/k/\"]\n    path = ~/.config/git/k\n"
        );
        assert_eq!(fs::read_to_string(home.join(".zshrc")).unwrap(), "alias ll='ls -l'\n");
        assert!(!home.join(".gitconfig-a").exists());
        assert!(home.join(".config/git/k").exists() && home.join(".ssh/id_test").exists());
        assert!(!base.exists());
        assert_eq!(r.backups.len(), 2, "{:?}", r.backups);
        assert_eq!(r.kept_ssh_keys, ["~/.ssh/id_test"]);
    }
}
