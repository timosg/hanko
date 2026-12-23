//! The real `hanko` binary against real git, each test in its own throwaway HOME.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Home(tempfile::TempDir);

impl Home {
    /// Own rules `(folder, file)` in `~/.gitconfig`; each file sets `<file>@x`.
    fn new(rules: &[(&str, &str)]) -> Self {
        let h = Home(tempfile::tempdir().unwrap());
        let mut c = "[user]\n\tname = G\n\temail = global@x\n".to_string();
        for (dir, file) in rules {
            c += &format!("[includeIf \"gitdir:{dir}\"]\n\tpath = ~/{file}\n");
            std::fs::write(h.path().join(file), format!("[user]\n\tname = N\n\temail = {file}@x\n")).unwrap();
        }
        std::fs::write(h.path().join(".gitconfig"), c).unwrap();
        for repo in ["code/kunde/repo", "code/other"] {
            assert!(h.run("/usr/bin/git", &["init", "-q", &h.path().join(repo).to_string_lossy()]).status.success());
        }
        h
    }

    fn path(&self) -> PathBuf {
        self.0.path().canonicalize().unwrap()
    }

    fn run(&self, bin: &str, args: &[&str]) -> Output {
        Command::new(bin)
            .args(args)
            .current_dir(self.path())
            .env("HOME", self.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HANKO_KEYCHAIN", self.keychain())
            .env_remove("HANKO_DATA_DIR")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("GIT_CONFIG_GLOBAL")
            .env_remove("GIT_DIR")
            .output()
            .unwrap()
    }

    fn keychain(&self) -> PathBuf {
        self.path().join("test.keychain-db")
    }

    fn hanko(&self, args: &[&str]) -> Result<String, String> {
        let out = self.run(env!("CARGO_BIN_EXE_hanko"), args);
        if out.status.success() { Ok(String::from_utf8(out.stdout).unwrap()) } else { Err(String::from_utf8(out.stderr).unwrap()) }
    }

    /// The e-mail git uses in `repo`; `hanko which` has to say the same.
    fn email(&self, repo: &str) -> String {
        let repo = self.path().join(repo).to_string_lossy().into_owned();
        let git = String::from_utf8(self.run("/usr/bin/git", &["-C", &repo, "config", "user.email"]).stdout).unwrap().trim().to_string();
        assert_eq!(self.which(&repo)["email"], git.as_str());
        git
    }

    fn which(&self, path: &str) -> serde_json::Value {
        serde_json::from_str(&self.hanko(&["which", "--json", path]).unwrap()).unwrap()
    }
}

const NESTED: &[(&str, &str)] = &[("~/code/", "parent"), ("~/code/kunde/", "child")];
const KUNDE: &str = "code/kunde/repo";
const OTHER: &str = "code/other";

#[test]
fn enclosing_folder_never_takes_over_a_nested_own_rule() {
    let h = Home::new(NESTED);
    assert!(h.hanko(&["adopt", "~/code"]).unwrap_err().contains("hanko adopt ~/code/kunde/"));
    assert_eq!((h.email(KUNDE), h.email(OTHER)), ("child@x".into(), "parent@x".into()));

    let h = Home::new(&NESTED[1..]);
    assert!(h.hanko(&["add", "~/code", "--email", "new@x"]).unwrap_err().contains("hanko adopt ~/code/kunde/"));
    assert_eq!((h.email(KUNDE), h.email(OTHER)), ("child@x".into(), "global@x".into()));
    assert!(!h.path().join(".gitconfig-code").exists());
    // As the message says: the nested one first.
    h.hanko(&["adopt", "~/code/kunde"]).unwrap();
    h.hanko(&["add", "~/code", "--email", "new@x"]).unwrap();
    assert_eq!((h.email(KUNDE), h.email(OTHER)), ("child@x".into(), "new@x".into()));
}

#[test]
fn nested_folders_keep_their_identity_when_removed_or_uninstalled() {
    for last_step in [&["rm", "child", "--yes"][..], &["uninstall", "--yes"]] {
        let h = Home::new(NESTED);
        h.hanko(&["adopt", "~/code/kunde"]).unwrap();
        h.hanko(&["adopt", "~/code"]).unwrap();
        assert_eq!((h.email(KUNDE), h.email(OTHER)), ("child@x".into(), "parent@x".into()));
        h.hanko(last_step).unwrap();
        assert_eq!((h.email(KUNDE), h.email(OTHER)), ("child@x".into(), "parent@x".into()), "{last_step:?}");
    }
}

#[test]
fn which_names_the_source() {
    let h = Home::new(NESTED);
    let at = |p: &str| h.which(&h.path().join(p).to_string_lossy());
    let w = at(KUNDE);
    assert_eq!((w["source"].as_str(), w["folder"].as_str(), w["name"].as_str()), (Some("handmade"), Some("~/code/kunde/"), Some("N")));
    // Not a repo (yet): the same rule, by path.
    assert_eq!(at("code/kunde")["email"], "child@x");
    assert_eq!(at("elsewhere")["source"], "global");
    h.hanko(&["adopt", "~/code/kunde"]).unwrap();
    let w = at(KUNDE);
    assert_eq!((w["source"].as_str(), w["folder"].as_str()), (Some("folder"), Some("child")));
    // The repo's own setting beats every rule.
    let repo = h.path().join(KUNDE);
    h.run("/usr/bin/git", &["-C", &repo.to_string_lossy(), "config", "user.email", "local@x"]);
    assert_eq!((h.email(KUNDE).as_str(), at(KUNDE)["source"].as_str()), ("local@x", Some("repo")));
}

/// An unpacked archive brings its own `.git/config`. What it sets must not reach the terminal
/// as escape sequences (OSC 52 writes the clipboard) or as extra lines.
#[test]
fn repo_values_cannot_control_the_terminal() {
    let h = Home::new(&[]);
    let repo = h.path().join(OTHER);
    let evil = "[user]\n\tname = \"a\u{1b}]0;x\u{7}\\nb\"\n\temail = \"x\u{1b}]52;c;eA==\u{7}@y\"\n[core]\n\tsshCommand = ssh -i ~/k\u{1b}[2J\n";
    std::fs::write(repo.join(".git/config"), evil).unwrap();
    let repo = repo.to_string_lossy().into_owned();
    let which = h.run(env!("CARGO_BIN_EXE_hanko"), &["which", &repo]);
    h.hanko(&["add", &repo, "--email", "a@x"]).unwrap();
    let check = h.run(env!("CARGO_BIN_EXE_hanko"), &["check", "other"]);
    let (which, check) = (String::from_utf8(which.stdout).unwrap(), String::from_utf8(check.stdout).unwrap());
    assert!(which.starts_with("a]0;x b <x]52;c;eA==@y>\n") && which.contains("SSH: ~/k\n"), "{which:?}");
    assert!(check.contains("Git liefert x]52;c;eA==@y,"), "{check:?}");
    for out in [which, check] {
        assert!(!out.chars().any(|c| c.is_control() && c != '\n'), "{out:?}");
    }
}

/// gh cannot answer (here: broken config, same path as "not installed"): the folder's own token
/// must still leave the keychain, because nothing remembers it afterwards.
#[test]
fn own_github_token_is_deleted_even_if_gh_fails() {
    for last_step in [&["rm", "code", "--yes"][..], &["uninstall", "--yes"]] {
        let h = Home::new(&[]);
        let keychain = h.keychain().to_string_lossy().into_owned();
        let security = |args: &[&str]| h.run("/usr/bin/security", &[args, &[keychain.as_str()]].concat()).status.success();
        assert!(security(&["create-keychain", "-p", "test"]));
        h.hanko(&["add", "~/code", "--email", "a@x", "--github"]).unwrap();
        let list: serde_json::Value = serde_json::from_str(&h.hanko(&["list", "--json"]).unwrap()).unwrap();
        let id = list[0]["id"].as_str().unwrap();
        assert!(security(&["add-generic-password", "-s", "hanko-gh", "-a", id, "-w", "dummy"]));
        let cfg = h.path().join("Library/Application Support/io.github.timosg.hanko/cli").join(id).join("gh");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(Path::new(&cfg).join("hosts.yml"), "{ broken").unwrap();

        let find = ["find-generic-password", "-s", "hanko-gh", "-a", id];
        assert!(security(&find));
        // `uninstall` reports the gh failure through its exit code, `rm` as a warning.
        let out = h.hanko(last_step);
        assert!(!security(&find), "{last_step:?}: {out:?}");
    }
}

/// This binary has no window: it has to say so instead of pretending to open one.
#[test]
fn app_without_a_window_is_an_error() {
    let h = Home::new(&[]);
    for args in [&["app"][..], &["app", "--foreground"]] {
        assert!(h.hanko(args).unwrap_err().contains("ohne Oberfläche gebaut"), "{args:?}");
    }
}
