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

/// A folder path in a form hanko does not write: activating replaces its rule, also after a failed try.
#[test]
fn activating_a_cleaned_up_folder_leaves_no_old_rule() {
    let h = Home::new(&[]);
    h.hanko(&["add", "~/code/kunde", "--email", "kunde@x"]).unwrap();
    let config = h.path().join(".gitconfig");
    let store = h.path().join("Library/Application Support/io.github.timosg.hanko/profiles.json");
    let read = |f: &Path| std::fs::read_to_string(f).unwrap();
    for f in [&config, &store] {
        let messy = read(f).replace("~/code/kunde/", "~/code/x/../kunde/");
        assert!(messy.contains("x/../kunde"));
        std::fs::write(f, messy).unwrap();
    }
    // Someone else's file where the identity goes: refused, and nothing is forgotten.
    let identity = h.path().join(".gitconfig-kunde");
    let own = read(&identity);
    std::fs::write(&identity, "[user]\n").unwrap();
    assert!(h.hanko(&["activate", "kunde"]).is_err());
    assert!(read(&store).contains("x/../kunde"));
    std::fs::write(&identity, own).unwrap();

    h.hanko(&["activate", "kunde"]).unwrap();
    assert!(!read(&config).contains("..") && !read(&store).contains(".."), "{}", read(&config));
    assert_eq!(h.email(KUNDE), "kunde@x");
    h.hanko(&["rm", "kunde", "--yes"]).unwrap();
    assert!(!read(&config).contains("gitconfig-kunde"));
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

/// A worktree outside its folder: git goes by the main repo, and `which` names that folder.
/// A companion lies outside too and gets its folder with `hanko link`.
#[test]
fn worktrees_and_companions_outside_the_folder() {
    let h = Home::new(&[]);
    let s = |p: &str| h.path().join(p).to_string_lossy().into_owned();
    let git = |args: &[&str]| assert!(h.run("/usr/bin/git", args).status.success(), "{args:?}");
    let gitconfig = || std::fs::read_to_string(h.path().join(".gitconfig")).unwrap();
    git(&["-C", &s(KUNDE), "commit", "-q", "--allow-empty", "-m", "x"]);
    git(&["-C", &s(KUNDE), "worktree", "add", "-q", "--detach", &s("elsewhere/wt")]);
    git(&["init", "-q", &s(".mate/companions/c")]);
    std::fs::create_dir_all(s("code/kunde/repo/.mate")).unwrap();
    std::os::unix::fs::symlink(s(".mate/companions/c"), s("code/kunde/repo/.mate/companion")).unwrap();
    h.hanko(&["add", "~/code/kunde", "--email", "kunde@x"]).unwrap();

    assert_eq!(h.email("elsewhere/wt"), "kunde@x");
    let w = h.which(&s("elsewhere/wt"));
    assert_eq!((w["source"].as_str(), w["folder"].as_str()), (Some("folder"), Some("kunde")));
    assert!(h.hanko(&["link", "kunde", &s("elsewhere/wt")]).unwrap_err().contains("worktree"));

    // Found and suggested, but only assigned when asked to.
    let companions = || -> serde_json::Value { serde_json::from_str(&h.hanko(&["link", "--json"]).unwrap()).unwrap() };
    assert_eq!(companions(), serde_json::json!([{ "path": "~/.mate/companions/c/", "linkedFrom": ["kunde"], "folder": null, "suggested": null, "clear": false, "registered": false, "optedOut": false }]));
    assert!(h.hanko(&["link"]).unwrap().contains("hanko link kunde ~/.mate/companions/c/"));
    // Not in mate's own list: the link may come with a foreign repo, so nothing by itself.
    h.hanko(&["status", "--offline"]).unwrap();
    assert_eq!(h.email(".mate/companions/c"), "global@x");
    let before = gitconfig();

    // Not through the link in the repo: that may lead to any repo of the user.
    let e = h.hanko(&["link", "kunde", &s("code/kunde/repo/.mate/companion")]).unwrap_err();
    assert!(e.contains("leads to ~/.mate/companions/c/"), "{e}");
    assert_eq!(h.email(".mate/companions/c"), "global@x");
    h.hanko(&["link", "kunde", "~/.mate/companions/c"]).unwrap();
    assert_eq!(h.email(".mate/companions/c"), "kunde@x");
    assert_eq!(companions()[0]["folder"], "kunde");
    assert!(h.hanko(&["link", "kunde", "~/.mate/companions/c"]).unwrap_err().contains("already "));
    assert!(h.hanko(&["add", "~/.mate/companions/c", "--email", "o@x"]).unwrap_err().contains("already "));
    assert!(h.hanko(&["link", "kunde", "~"]).unwrap_err().contains("home folder"));
    let map = std::fs::read_to_string(h.path().join("Library/Application Support/io.github.timosg.hanko/folders.tsv")).unwrap();
    assert!(map.contains(&format!("{}/\t", s(".mate/companions/c"))), "{map}");

    // Edits and renames keep it, `unlink` leaves the folder as it was before.
    h.hanko(&["edit", "kunde", "--email", "neu@x", "--short", "k2"]).unwrap();
    assert_eq!((h.email(".mate/companions/c"), h.email(KUNDE)), ("neu@x".into(), "neu@x".into()));
    h.hanko(&["edit", "k2", "--email", "kunde@x", "--short", "kunde"]).unwrap();
    h.hanko(&["unlink", "~/.mate/companions/c"]).unwrap();
    assert_eq!(h.email(".mate/companions/c"), "global@x");
    assert_eq!(gitconfig(), before);
    assert!(h.hanko(&["unlink", "~/.mate/companions/c"]).is_err());

    // Removing the folder takes the link with it.
    h.hanko(&["link", "kunde", "~/.mate/companions/c"]).unwrap();
    h.hanko(&["rm", "kunde", "--yes"]).unwrap();
    assert!(!gitconfig().contains("includeIf"), "{}", gitconfig());
}

/// Repos with a remote, and companions in mate's list, for the tests below.
impl Home {
    fn s(&self, p: &str) -> String {
        self.path().join(p).to_string_lossy().into_owned()
    }

    fn repo(&self, p: &str, server: &str) {
        assert!(self.run("/usr/bin/git", &["init", "-q", &self.s(p)]).status.success());
        self.remote(p, "origin", server);
    }

    fn remote(&self, p: &str, name: &str, server: &str) {
        assert!(self.run("/usr/bin/git", &["-C", &self.s(p), "remote", "add", name, &format!("git@{server}:x/y.git")]).status.success());
    }

    /// `(name, server)` below `~/c/`, all in mate's list.
    fn companions(&self, list: &[(&str, &str)]) {
        for (name, server) in list {
            self.repo(&format!("c/{name}"), server);
        }
        self.register(&list.iter().map(|(n, _)| *n).collect::<Vec<_>>());
    }

    fn register(&self, names: &[&str]) {
        let list: String = names.iter().map(|n| format!("  - path: {}\n", self.s(&format!("c/{n}")))).collect();
        std::fs::create_dir_all(self.s(".mate")).unwrap();
        std::fs::write(self.s(".mate/config.yaml"), format!("version: 1\ncompanions:\n{list}projects:\n  - path: {}\n", self.s("c/foreign"))).unwrap();
    }

    fn link_from(&self, repo: &str, companion: &str) {
        std::fs::create_dir_all(self.s(&format!("{repo}/.mate"))).unwrap();
        std::os::unix::fs::symlink(self.s(&format!("c/{companion}")), self.s(&format!("{repo}/.mate/companion"))).unwrap();
    }

    fn add(&self, dir: &str, more: &[&str]) {
        self.hanko(&[&["add", &format!("~/{dir}"), "--email", &format!("{dir}@x")], more].concat()).unwrap();
    }

    fn status(&self) -> String {
        let out = self.run(env!("CARGO_BIN_EXE_hanko"), &["status", "--offline"]);
        assert!(out.status.success());
        String::from_utf8(out.stderr).unwrap()
    }

    /// Cheaper than `email`: git alone.
    fn mail(&self, repo: &str) -> String {
        self.git_get(repo, "user.email")
    }

    fn git_get(&self, repo: &str, key: &str) -> String {
        String::from_utf8(self.run("/usr/bin/git", &["-C", &self.s(repo), "config", key]).stdout).unwrap().trim().to_string()
    }

    fn list(&self) -> Vec<serde_json::Value> {
        serde_json::from_str(&self.hanko(&["link", "--json"]).unwrap()).unwrap()
    }
}

/// Companions in mate's list go to the only active folder on their server.
#[test]
fn companions_are_assigned_by_their_server() {
    let h = Home::new(&[]);
    for (p, server) in [("work/a", "firma.de"), ("work/b", "firma.de"), ("oss/a", "hub"), ("oss/b", "hub"), ("oss/c", "firma.de"), ("tie/a", "s1"), ("tie/b", "s2"), ("idle/a", "idle.de")] {
        h.repo(p, server);
    }
    // Forks count for `origin`, not for where they come from.
    h.remote("work/a", "upstream", "up");
    h.remote("work/b", "upstream", "up");
    h.companions(&[("firma", "ssh.firma.de"), ("up", "up"), ("tie", "s1"), ("idle", "idle.de"), ("local", "firma.de")]);
    h.repo("c/foreign", "firma.de");
    h.link_from("oss/c", "firma");
    h.link_from("work/a", "foreign");
    h.run("/usr/bin/git", &["-C", &h.s("c/local"), "config", "user.email", "local@x"]);

    h.add("idle", &["--gitlab", "idle.de", "--no-activate"]);
    h.add("tie", &["--gitlab", "s2"]);
    h.add("oss", &["--gitlab", "hub"]);
    assert_eq!(h.mail("c/firma"), "global@x", "oss links to it but lives elsewhere");
    // The folder that fits arrives: its companions follow right away.
    h.add("work", &["--gitlab", "firma.de"]);
    let backups = std::fs::read_dir(h.path()).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(".gitconfig.bak-")).count();
    assert_eq!(h.email("c/firma"), "work@x");
    assert_eq!(["up", "tie", "idle", "foreign"].map(|c| h.mail(&format!("c/{c}"))), ["global@x"; 4]);
    // Its own e-mail stays, the login still comes.
    assert_eq!(h.mail("c/local"), "local@x");
    let list = h.list();
    let of = |name: &str| list.iter().find(|c| c["path"] == format!("~/c/{name}/")).unwrap();
    assert_eq!(of("local")["folder"], "work");
    assert_eq!((&of("idle")["suggested"], &of("idle")["folder"]), (&"idle".into(), &serde_json::Value::Null), "folder not active");
    // Fits, but only a repo's link names it (and another section of mate's file): never by itself.
    assert_eq!((&of("foreign")["suggested"], &of("foreign")["registered"], &of("foreign")["folder"]), (&"work".into(), &false.into(), &serde_json::Value::Null));
    assert!(backups <= 4, "one change per folder: {backups}");

    // A worktree of a companion, as Orca makes them, follows it.
    let firma = h.s("c/firma");
    assert!(h.run("/usr/bin/git", &["-C", &firma, "commit", "-q", "--allow-empty", "-m", "x"]).status.success());
    assert!(h.run("/usr/bin/git", &["-C", &firma, "worktree", "add", "-q", "--detach", &h.s("orca/wt")]).status.success());
    assert_eq!(h.email("orca/wt"), "work@x");

    // New in mate's list: the next overview picks it up, `--json` only reads.
    h.register(&["firma", "foreign"]);
    h.hanko(&["status", "--offline", "--json"]).unwrap();
    assert_eq!(h.mail("c/foreign"), "global@x");
    assert!(h.status().contains("~/c/foreign/ now belongs to “work”"));
    assert_eq!(h.mail("c/foreign"), "work@x");
}

/// An unpacked archive can bring any number of repos with any remotes. It gets no say in who a
/// companion belongs to, neither by itself nor against the folder that is set up for the server.
#[test]
fn repos_in_a_folder_do_not_decide_about_companions() {
    let h = Home::new(&[]);
    for n in 0..4 {
        h.repo(&format!("oss/archive/{n}"), "firma.de");
        h.repo(&format!("work/archive/{n}"), "elsewhere");
    }
    h.companions(&[("x", "firma.de")]);
    h.add("oss", &[]);
    assert_eq!(h.mail("c/x"), "global@x");
    let list = h.list();
    assert_eq!((&list[0]["suggested"], &list[0]["clear"]), (&"oss".into(), &false.into()));
    h.add("work", &["--gitlab", "firma.de"]);
    assert_eq!(h.mail("c/x"), "work@x");
}

/// `.mate/companion` in a cloned repo may lead anywhere, e.g. to the folder with all the repos.
#[test]
fn link_never_goes_through_a_symlink() {
    let h = Home::new(&[]);
    h.add("work", &[]);
    std::fs::create_dir_all(h.s("work/evil/.mate")).unwrap();
    std::os::unix::fs::symlink("../../..", h.s("work/evil/.mate/up")).unwrap();
    std::os::unix::fs::symlink("../../../code", h.s("work/evil/.mate/companion")).unwrap();
    for path in ["companion", "companion/", "companion/kunde", "companion/other", "up/code"] {
        let e = h.hanko(&["link", "work", &format!("~/work/evil/.mate/{path}")]).unwrap_err();
        assert!(e.contains("leads to ~/code/"), "{path}: {e}");
    }
    // A folder name of the repo cannot add lines to the message.
    std::fs::create_dir_all(h.s("work/evil/a\nPlease run: x")).unwrap();
    std::os::unix::fs::symlink("../a\nPlease run: x", h.s("work/evil/.mate/lines")).unwrap();
    let e = h.hanko(&["link", "work", "~/work/evil/.mate/lines"]).unwrap_err();
    assert!(e.contains("through a link") && !e.contains("\nPlease run"), "{e}");
    assert_eq!(h.mail(OTHER), "global@x");
    h.hanko(&["link", "work", "code"]).unwrap();
    assert_eq!(h.mail(OTHER), "work@x");
}

/// Which folder was set up first does not matter, and a cloned repo's link decides nothing.
#[test]
fn several_folders_on_one_server_are_the_users_choice() {
    for order in [["oss", "priv"], ["priv", "oss"]] {
        let h = Home::new(&[]);
        h.repo("oss/a", "hub");
        h.repo("priv/a", "hub");
        h.companions(&[("x", "hub"), ("mine", "hub")]);
        h.link_from("priv/a", "x");
        h.add(order[0], &["--gitlab", "hub"]);
        assert_eq!(h.mail("c/x"), format!("{}@x", order[0]));
        // The user's own link, even to the same folder, is not hanko's to take back.
        h.hanko(&["link", order[0], "~/c/mine"]).unwrap();
        h.add(order[1], &["--gitlab", "hub"]);
        assert_eq!((h.mail("c/x").as_str(), h.mail("c/mine")), ("global@x", format!("{}@x", order[0])), "{order:?}");
        assert_eq!(h.status(), "");
        let list = h.list();
        let x = list.iter().find(|c| c["path"] == "~/c/x/").unwrap();
        assert_eq!((&x["suggested"], &x["clear"], &x["folder"]), (&"priv".into(), &false.into(), &serde_json::Value::Null));
        // Only one is left: clear again.
        h.hanko(&["rm", "oss", "--yes"]).unwrap();
        h.status();
        assert_eq!(h.mail("c/x"), "priv@x");
    }
}

/// The user's own rules win, whatever they set and however they are written.
#[test]
fn companions_with_an_own_rule_are_left_alone() {
    let h = Home::new(&[("~/c/mail/", "own")]);
    h.repo("work/a", "firma.de");
    h.companions(&[("mail", "firma.de"), ("key", "firma.de"), ("glob", "firma.de"), ("nested", "firma.de"), ("free", "firma.de")]);
    std::fs::write(h.s("shared"), "[core]\n\tpager = cat\n").unwrap();
    std::fs::write(h.s("key"), "[core]\n\tsshCommand = ssh -i ~/.ssh/mine\n").unwrap();
    let mut c = std::fs::read_to_string(h.s(".gitconfig")).unwrap();
    c += "[include]\n\tpath = ~/shared\n";
    for dir in ["~/c/key/", "~/c/glob*/", "~/c/nested/sub/"] {
        c += &format!("[includeIf \"gitdir:{dir}\"]\n\tpath = ~/key\n");
    }
    std::fs::write(h.s(".gitconfig"), c).unwrap();
    let out = h.run(env!("CARGO_BIN_EXE_hanko"), &["add", "~/work", "--email", "work@x", "--gitlab", "firma.de", "--ssh-key", "~/.ssh/w"]);
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(h.mail("c/mail"), "own@x");
    for own in ["c/key", "c/glob"] {
        assert_eq!((h.mail(own).as_str(), h.git_get(own, "core.sshCommand").as_str()), ("global@x", "ssh -i ~/.ssh/mine"), "{own}");
    }
    // Cannot be linked because of a rule below it: said once per run, and it stops no other.
    assert!(err.contains("Could not link mate companion ~/c/nested/") && err.contains("~/c/free/ now belongs to “work”"), "{err}");
    assert_eq!((h.mail("c/nested"), h.mail("c/free")), ("global@x".into(), "work@x".into()));
    h.hanko(&["unlink", "~/c/nested"]).unwrap();
    assert_eq!(h.status(), "");
}

/// Only active folders count, so saving one without activating it changes nothing yet;
/// activating it checks the companions again.
#[test]
fn inactive_folders_neither_block_nor_keep_a_companion() {
    // On the same server: no second candidate until it is active.
    let h = Home::new(&[]);
    h.repo("oss/a", "hub");
    h.repo("priv/a", "hub");
    h.companions(&[("x", "hub")]);
    h.add("oss", &["--gitlab", "hub"]);
    h.add("priv", &["--gitlab", "hub", "--no-activate"]);
    assert_eq!(h.mail("c/x"), "oss@x");
    h.companions(&[("x2", "hub")]);
    h.register(&["x", "x2"]);
    h.status();
    assert_eq!(h.mail("c/x2"), "oss@x");
    h.hanko(&["activate", "priv"]).unwrap();
    assert_eq!((h.mail("c/x"), h.mail("c/x2")), ("global@x".into(), "global@x".into()));

    // Nested. Which repos lie where does not matter, only which server the folders are set up for.
    let h = Home::new(&[]);
    for (p, server) in [("work/kunde/a", "kunde.de"), ("work/kunde/b", "kunde.de"), ("work/own", "own.de")] {
        h.repo(p, server);
    }
    h.companions(&[("x", "kunde.de")]);
    h.add("work", &["--gitlab", "kunde.de"]);
    assert_eq!(h.mail("c/x"), "work@x");
    h.hanko(&["add", "~/work/kunde", "--email", "kunde@x", "--gitlab", "kunde.de", "--no-activate"]).unwrap();
    assert_eq!(h.mail("c/x"), "work@x");
    h.hanko(&["activate", "kunde"]).unwrap();
    assert_eq!(h.mail("c/x"), "global@x");
    h.hanko(&["edit", "work", "--gitlab", "own.de"]).unwrap();
    assert_eq!(h.mail("c/x"), "kunde@x");
}

/// An assignment that could not be taken back is tried again, although no folder changed since.
#[test]
fn a_failed_recheck_is_repeated() {
    let h = Home::new(&[]);
    h.repo("oss/a", "hub");
    h.repo("priv/a", "hub");
    h.companions(&[("x", "hub")]);
    h.add("oss", &["--gitlab", "hub"]);
    // Not hanko's file any more: the folder cannot be saved.
    let file = h.s(".gitconfig-oss");
    let managed = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, "[user]\n\temail = oss@x\n").unwrap();
    h.add("priv", &["--gitlab", "hub"]);
    assert_eq!(h.mail("c/x"), "oss@x");
    assert!(h.status().contains("Could not link mate companion ~/c/x/"));
    std::fs::write(&file, managed).unwrap();
    assert!(h.status().contains("now fits several folders"));
    assert_eq!(h.mail("c/x"), "global@x");
}

/// git reads `~/.config/git/config` too: rules there are the user's own, plain includes are not.
#[test]
fn own_rules_in_the_xdg_config_count() {
    let h = Home::new(&[]);
    h.repo("work/a", "firma.de");
    h.companions(&[("mail", "firma.de"), ("local", "firma.de"), ("free", "firma.de")]);
    std::fs::write(h.s(".gitconfig"), "[user]\n\tname = G\n").unwrap();
    std::fs::create_dir_all(h.s(".config/git")).unwrap();
    std::fs::write(h.s(".config/git/own"), "[user]\n\temail = own@x\n").unwrap();
    std::fs::write(h.s(".config/git/shared"), "[user]\n\temail = shared@x\n").unwrap();
    let rules = ["mail", "local"].map(|c| format!("[includeIf \"gitdir:~/c/{c}/\"]\n\tpath = own\n")).concat();
    std::fs::write(h.s(".config/git/config"), format!("[include]\n\tpath = shared\n{rules}")).unwrap();
    // What the repo sets for itself must not hide the rule.
    h.run("/usr/bin/git", &["-C", &h.s("c/local"), "config", "user.email", "local@x"]);
    h.add("work", &["--gitlab", "firma.de"]);
    assert_eq!((h.mail("c/mail"), h.mail("c/free")), ("own@x".into(), "work@x".into()));
    let list = h.list();
    let folder = |name: &str| &list.iter().find(|c| c["path"] == format!("~/c/{name}/")).unwrap()["folder"];
    assert_eq!((folder("mail"), folder("local")), (&serde_json::Value::Null, &serde_json::Value::Null));
}

/// git cannot read one companion's config: that one is reported, the others still move.
#[test]
fn one_broken_companion_stops_no_other() {
    let h = Home::new(&[]);
    for (p, server) in [("work/kunde/a", "kunde.de"), ("work/kunde/b", "kunde.de"), ("work/own", "own.de")] {
        h.repo(p, server);
    }
    h.companions(&[("moves", "kunde.de")]);
    h.add("work", &["--gitlab", "kunde.de"]);
    assert_eq!(h.mail("c/moves"), "work@x");
    h.hanko(&["edit", "work", "--gitlab", "own.de"]).unwrap();
    assert_eq!(h.mail("c/moves"), "work@x", "no better folder yet");
    h.companions(&[("broken", "kunde.de")]);
    h.register(&["broken", "moves"]);
    let config = h.s("c/broken/.git/config");
    std::fs::write(&config, std::fs::read_to_string(&config).unwrap() + "[[[\n").unwrap();
    let out = h.run(env!("CARGO_BIN_EXE_hanko"), &["add", "~/work/kunde", "--email", "kunde@x", "--gitlab", "kunde.de"]);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success() && err.contains("Could not link mate companion ~/c/broken/"), "{err}");
    assert_eq!(h.mail("c/moves"), "kunde@x");
}

/// An open window keeps its lock file, so removing that would allow a second window.
#[test]
fn uninstall_waits_for_the_window_to_close() {
    let h = Home::new(&[]);
    h.add("code", &[]);
    let data = h.path().join("Library/Application Support/io.github.timosg.hanko");
    let window = std::fs::File::create(data.join("app.lock")).unwrap();
    window.lock().unwrap();
    let before = std::fs::read_to_string(h.s(".gitconfig")).unwrap();
    assert!(h.hanko(&["uninstall", "--yes"]).unwrap_err().contains("window"));
    assert!(data.join("profiles.json").exists());
    assert_eq!(std::fs::read_to_string(h.s(".gitconfig")).unwrap(), before);
    drop(window);
    h.hanko(&["uninstall", "--yes"]).unwrap();
    assert!(!data.exists());
}

/// `unlink` sticks, also when the folder goes and comes back. A companion's path never stands
/// for the whole folder.
#[test]
fn taking_a_companion_out_is_final() {
    let h = Home::new(&[]);
    h.repo("work/a", "firma.de");
    h.companions(&[("a", "firma.de"), ("b", "firma.de")]);
    h.add("work", &["--gitlab", "firma.de"]);
    for cmd in [&["rm", "--yes", "~/c/a"][..], &["edit", "~/c/a", "--email", "no@x"], &["check", "~/c/a"]] {
        assert!(h.hanko(cmd).unwrap_err().contains("hanko unlink"), "{cmd:?}");
    }
    assert!(h.hanko(&["add", "~/c/a", "--email", "a@x"]).unwrap_err().contains("hanko unlink"));
    h.hanko(&["unlink", "~/c/a"]).unwrap();
    h.hanko(&["rm", "work", "--yes"]).unwrap();
    h.add("work", &["--gitlab", "firma.de"]);
    assert_eq!((h.mail("c/a"), h.mail("c/b")), ("global@x".into(), "work@x".into()));
    assert!(h.list().iter().any(|c| c["path"] == "~/c/a/" && c["optedOut"] == true));
    // Until the user says otherwise.
    h.hanko(&["link", "work", "~/c/a"]).unwrap();
    assert_eq!(h.mail("c/a"), "work@x");
    // Moved away and gone from mate's list: so is its rule.
    std::fs::rename(h.s("c/b"), h.s("c/b2")).unwrap();
    h.register(&["a", "b2"]);
    h.status();
    let c = std::fs::read_to_string(h.s(".gitconfig")).unwrap();
    assert!(!c.contains("~/c/b/") && c.contains("~/c/b2/"), "{c}");
    // Nothing of hanko's stays behind.
    h.hanko(&["uninstall", "--yes"]).unwrap();
    assert!(!h.path().join("Library/Application Support/io.github.timosg.hanko").exists());
}

/// Bare repo plus worktrees in one folder can be linked; a folder inside a repo gets a warning.
#[test]
fn link_knows_which_git_folder_counts() {
    let h = Home::new(&[]);
    h.add("work", &[]);
    std::fs::create_dir_all(h.s("proj")).unwrap();
    assert!(h.run("/usr/bin/git", &["init", "-q", "--bare", &h.s("proj/.bare")]).status.success());
    std::fs::write(h.s("proj/.git"), "gitdir: ./.bare\n").unwrap();
    // A first commit by hand: `worktree add --orphan` needs git 2.42, Apple's may be older.
    let git = |args: &[&str]| {
        let out = h.run("/usr/bin/git", &[&["-C", &h.s("proj")], args].concat());
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    let tree = git(&["hash-object", "-t", "tree", "-w", "/dev/null"]);
    let commit = git(&["commit-tree", &tree, "-m", "x"]);
    git(&["update-ref", "refs/heads/main", &commit]);
    git(&["worktree", "add", "-q", &h.s("proj/main"), "main"]);
    h.hanko(&["link", "work", "~/proj"]).unwrap();
    assert_eq!(h.email("proj/main"), "work@x");
    assert!(h.hanko(&["link", "work", "~/proj/main"]).unwrap_err().contains("worktree"));

    std::fs::create_dir_all(h.s("code/other/sub")).unwrap();
    assert!(h.hanko(&["link", "work", "~/code/other/sub"]).unwrap().contains("is inside the repo ~/code/other/"));
    assert_eq!(h.mail("code/other/sub"), "global@x");
}

/// An adopted folder with a link: removing or uninstalling gives back exactly the user's rule.
#[test]
fn links_of_an_adopted_folder_go_without_a_trace() {
    for last_step in [&["rm", "child", "--yes"][..], &["uninstall", "--yes"]] {
        let h = Home::new(&NESTED[1..]);
        let companion = h.path().join("c").to_string_lossy().into_owned();
        assert!(h.run("/usr/bin/git", &["init", "-q", &companion]).status.success());
        h.hanko(&["adopt", "~/code/kunde"]).unwrap();
        h.hanko(&["link", "child", &companion]).unwrap();
        assert_eq!((h.email("c"), h.email(KUNDE)), ("child@x".into(), "child@x".into()));
        h.hanko(last_step).unwrap();
        assert_eq!((h.email("c"), h.email(KUNDE)), ("global@x".into(), "child@x".into()), "{last_step:?}");
        assert_eq!(std::fs::read_to_string(h.path().join(".gitconfig")).unwrap().matches("includeIf").count(), 1);
    }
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
    let json = h.which(&repo);
    assert_eq!((json["name"].as_str(), json["email"].as_str()), (Some("a]0;x b"), Some("x]52;c;eA==@y")));
    // A relative path still means the current folder.
    assert_eq!(h.which(OTHER)["source"], "repo");
    let check = h.run(env!("CARGO_BIN_EXE_hanko"), &["check", "other"]);
    let (which, check) = (String::from_utf8(which.stdout).unwrap(), String::from_utf8(check.stdout).unwrap());
    assert!(which.starts_with("a]0;x b <x]52;c;eA==@y>\n") && which.contains("SSH: ~/k\n"), "{which:?}");
    assert!(check.contains("Git returns x]52;c;eA==@y,"), "{check:?}");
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

/// The keychain entry does not say which server its token is for. If it cannot be deleted, the
/// folder has to stay with its server, or the next status query would send the token to the new one.
#[test]
fn a_folder_with_an_undeletable_token_keeps_its_server() {
    let h = Home::new(&[]);
    h.hanko(&["add", "~/code", "--email", "a@x", "--github", "ghe.invalid"]).unwrap();
    // A keychain in a folder that cannot be written: its entries can be read, but not deleted.
    std::fs::create_dir(h.s("kc")).unwrap();
    std::os::unix::fs::symlink(h.s("kc/k"), h.keychain()).unwrap();
    let keychain = h.keychain().to_string_lossy().into_owned();
    let security = |args: &[&str]| h.run("/usr/bin/security", &[args, &[keychain.as_str()]].concat()).status.success();
    assert!(h.run("/usr/bin/security", &["create-keychain", "-p", "test", &h.s("kc/k")]).status.success());
    let list: serde_json::Value = serde_json::from_str(&h.hanko(&["list", "--json"]).unwrap()).unwrap();
    let id = list[0]["id"].as_str().unwrap().to_string();
    assert!(security(&["add-generic-password", "-s", "hanko-gh", "-a", &id, "-w", "dummy"]));
    let writable = |yes: bool| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(h.s("kc"), std::fs::Permissions::from_mode(if yes { 0o755 } else { 0o555 })).unwrap();
    };
    writable(false);
    let before = std::fs::read_to_string(h.s(".gitconfig-code")).unwrap();
    for change in [&["--github", "evil.invalid"][..], &["--no-login"]] {
        let e = h.hanko(&[&["edit", "code", "--email", "new@x"], change].concat()).unwrap_err();
        assert!(e.contains("stays with its current server"), "{e}");
        let list: serde_json::Value = serde_json::from_str(&h.hanko(&["list", "--json"]).unwrap()).unwrap();
        assert_eq!((list[0]["forgeHost"].as_str(), list[0]["gitUserEmail"].as_str()), (Some("ghe.invalid"), Some("a@x")));
        assert_eq!(std::fs::read_to_string(h.s(".gitconfig-code")).unwrap(), before);
    }
    writable(true);
    h.hanko(&["edit", "code", "--github", "other.invalid"]).unwrap();
    assert!(!security(&["find-generic-password", "-s", "hanko-gh", "-a", &id]));
}

/// This binary has no window: it has to say so instead of pretending to open one.
#[test]
fn app_without_a_window_is_an_error() {
    let h = Home::new(&[]);
    for args in [&["app"][..], &["app", "--foreground"]] {
        assert!(h.hanko(args).unwrap_err().contains("built without the app"), "{args:?}");
    }
}

/// Everything that can be refused about a login source is refused before a folder is created;
/// after that, a failed login leaves the folder set up.
#[test]
fn add_can_reuse_a_login() {
    let h = Home::new(&[]);
    let add = |dir: &str, more: &[&str]| h.hanko(&[&["add", dir, "--email", "a@x"], more].concat());
    let folders = || serde_json::from_str::<serde_json::Value>(&h.hanko(&["list", "--json"]).unwrap()).unwrap();
    add("~/code/a", &["--gitlab", "git.invalid"]).unwrap();
    add("~/code/plain", &[]).unwrap();

    assert!(add("~/code/b", &["--login-from", "global"]).unwrap_err().contains("--gitlab HOST"));
    assert!(add("~/code/b", &["--login-from", "plain"]).unwrap_err().contains("no sign-in"));
    assert!(add("~/code/b", &["--login-from", "nope"]).unwrap_err().contains("No folder"));
    for other in [&["--github"][..], &["--gitlab", "other.invalid"]] {
        let e = add("~/code/b", &[&["--login-from", "a"], other].concat()).unwrap_err();
        assert!(e.contains("“a” uses GitLab on git.invalid"), "{e}");
    }
    assert!(add("~/code/b", &["--login-from", "plain", "--github"]).unwrap_err().contains("no sign-in"));
    assert_eq!(folders().as_array().unwrap().len(), 2);

    // The server comes from the source folder, which is not signed in itself.
    let e = add("~/code/b", &["--login-from", "a"]).unwrap_err();
    assert!(e.contains("set up, but not signed in yet") && e.contains("“a” is not signed in to git.invalid"), "{e}");
    let b = folders().as_array().unwrap().iter().find(|f| f["name"] == "b").unwrap().clone();
    assert_eq!((b["forgeHost"].as_str(), b["applied"].as_bool()), (Some("git.invalid"), Some(true)));
    assert!(h.hanko(&["login", "b", "--from", "a", "--token-stdin"]).is_err());

    // Repeating the source's server is fine, also in other letter case.
    let e = add("~/code/c", &["--login-from", "a", "--gitlab", "Git.Invalid"]).unwrap_err();
    assert!(e.contains("set up, but not signed in yet"), "{e}");
}

#[test]
fn a_folder_named_global_is_not_mistaken_for_the_global_login() {
    let h = Home::new(&[]);
    for name in ["global", "b"] {
        h.hanko(&["add", &format!("~/code/{name}"), "--email", "a@x", "--gitlab", "git.invalid"]).unwrap();
    }
    let from = |source: &str| h.hanko(&["login", "b", "--from", source]).unwrap_err();
    let e = from("global");
    assert!(e.contains("ambiguous") && e.contains("~/code/global/"), "{e}");
    assert!(from("~/code/global").contains("“global” is not signed in to git.invalid"));
    assert!(!from("global:max").contains("ambiguous"));
}

/// `gh auth logout` revokes a browser login's token on the server. When a folder has taken that
/// token over, removing the global login must not do that. The server does not exist, so a
/// logout that tries to revoke fails.
#[test]
fn global_logout_keeps_a_reused_token_valid() {
    if !["/opt/homebrew/bin/gh", "/usr/local/bin/gh"].iter().any(|p| Path::new(p).exists()) {
        return;
    }
    let h = Home::new(&[]);
    let token = "gho_dummydummydummydummydummydummydummy1";
    let hosts = h.path().join(".config/gh/hosts.yml");
    std::fs::create_dir_all(hosts.parent().unwrap()).unwrap();
    std::fs::write(&hosts, format!("ghe.invalid:\n    users:\n        max:\n            oauth_token: {token}\n    user: max\n    oauth_token: {token}\n")).unwrap();
    let keychain = h.keychain().to_string_lossy().into_owned();
    let security = |args: &[&str]| h.run("/usr/bin/security", &[args, &[keychain.as_str()]].concat()).status.success();
    assert!(security(&["create-keychain", "-p", "test"]));
    h.hanko(&["add", "~/code", "--email", "a@x", "--github", "ghe.invalid"]).unwrap();
    let list: serde_json::Value = serde_json::from_str(&h.hanko(&["list", "--json"]).unwrap()).unwrap();
    let id = list[0]["id"].as_str().unwrap();
    assert!(security(&["add-generic-password", "-s", "hanko-gh", "-a", id, "-w", token]));

    h.hanko(&["global", "logout", "github", "ghe.invalid"]).unwrap();
    assert!(!std::fs::read_to_string(&hosts).unwrap().contains("ghe.invalid"));
    assert!(security(&["find-generic-password", "-s", "hanko-gh", "-a", id]));
}

/// Stand-ins for gh, glab and curl in `~/bin`. The account is the token's part after `_`.
/// `~/gh-global` and `~/glab-global/token` hold the global logins, `~/gh.log` gh's logouts.
struct Tools(Home);

const GH: &str = r#"
own=${GH_TOKEN:-$GH_ENTERPRISE_TOKEN}
global=$HOME/gh-global
case "$1 $2" in
"auth status")
  if [ -n "$own" ]; then t=$own src=GH_TOKEN
  elif [ -z "$GH_CONFIG_DIR" ] && [ -f "$global" ]; then t=$(cat "$global") src=keyring
  else echo '{"hosts":{}}'; exit; fi
  echo "{\"hosts\":{\"github.com\":[{\"state\":\"success\",\"active\":true,\"login\":\"${t#*_}\",\"tokenSource\":\"$src\"}]}}" ;;
"auth token") cat "$global" && if [ -f "$HOME/gh-renews" ]; then echo "! this token will expire" >&2; fi ;;
"auth logout")
  echo "$*" >> "$HOME/gh.log"
  case "$*" in *--no-revoke*) if [ -f "$HOME/gh-old" ]; then echo "unknown flag: --no-revoke" >&2; exit 1; fi ;; esac
  rm "$global" ;;
"config set") ;;
*) exit 2 ;;
esac
"#;

const GLAB: &str = r#"
dir=${GLAB_CONFIG_DIR:-$HOME/glab-global}
case "$1 $2" in
"auth status")
  if [ -f "$dir/down" ]; then echo "x git.x: API call failed: 502"; echo "✓ Token found: ***"; exit 1; fi
  [ -f "$dir/token" ] || { echo "x No token found"; exit 1; }
  t=$(cat "$dir/token"); echo "Logged in to git.x as ${t#*_} (keyring)" ;;
"auth login") mkdir -p "$dir"; cat > "$dir/token" ;;
"auth logout") echo "$*" >> "$HOME/glab.log"; rm -f "$dir/token" "$dir/down" ;;
"config get") case "$3" in token) cat "$dir/token" ;; is_oauth2) [ ! -f "$dir/oauth" ] || echo true ;; esac ;;
*) exit 2 ;;
esac
"#;

/// The server: every token is valid and belongs to the account in its name.
const CURL: &str = r#"
IFS= read -r header
name=${header#*_}
printf '{"login":"%s","username":"%s"}\n\n200' "$name" "$name"
"#;

impl Tools {
    /// With the folders `a` and `b` on `server`.
    fn new(server: &[&str]) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let t = Tools(Home::new(&[]));
        for (name, script) in [("gh", GH), ("glab", GLAB), ("curl", CURL)] {
            t.write(&format!("bin/{name}"), &format!("#!/bin/sh{script}"));
            std::fs::set_permissions(t.0.path().join("bin").join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(t.0.run("/usr/bin/security", &["create-keychain", "-p", "test", &t.0.keychain().to_string_lossy()]).status.success());
        for name in ["a", "b"] {
            t.0.hanko(&[&["add", &format!("~/code/{name}"), "--email", "a@x"], server].concat()).unwrap();
        }
        t
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.0.path().join(file)).ok()
    }

    /// `hanko login <args>`, with `token` on stdin.
    fn login(&self, args: &[&str], token: &str) -> Result<String, String> {
        self.write("stdin", token);
        let home = self.0.path();
        let out = Command::new(env!("CARGO_BIN_EXE_hanko"))
            .arg("login")
            .args(args)
            .current_dir(&home)
            .env("HOME", &home)
            .env("HANKO_TEST_BIN", home.join("bin"))
            .env("HANKO_KEYCHAIN", self.0.keychain())
            .env_remove("HANKO_DATA_DIR")
            .stdin(std::fs::File::open(home.join("stdin")).unwrap())
            .output()
            .unwrap();
        if out.status.success() { Ok(String::from_utf8(out.stdout).unwrap()) } else { Err(String::from_utf8(out.stderr).unwrap()) }
    }

    /// The folder's token in hanko's own keychain entry.
    fn stored(&self, folder: &str) -> Option<String> {
        let list: serde_json::Value = serde_json::from_str(&self.0.hanko(&["list", "--json"]).unwrap()).unwrap();
        let id = list.as_array().unwrap().iter().find(|f| f["name"] == folder).unwrap()["id"].as_str().unwrap().to_string();
        let out = self.0.run("/usr/bin/security", &["find-generic-password", "-s", "hanko-gh", "-a", &id, "-w", &self.0.keychain().to_string_lossy()]);
        out.status.success().then(|| String::from_utf8(out.stdout).unwrap().trim().to_string())
    }
}

#[test]
fn reuses_a_github_login_and_keeps_the_source() {
    let t = Tools::new(&["--github"]);
    t.write("gh-global", "gho_max");
    // The token has to belong to the account that was asked for.
    let e = t.login(&["a", "--from", "global:work"], "").unwrap_err();
    assert!(e.contains("belongs to max, not to work"), "{e}");
    assert_eq!(t.stored("a"), None);

    assert!(t.login(&["a", "--from", "global"], "").unwrap().contains(" as max"));
    t.login(&["b", "--from", "a"], "").unwrap();
    assert_eq!((t.stored("a"), t.stored("b")), (Some("gho_max".into()), Some("gho_max".into())));
    assert_eq!((t.read("gh-global"), t.read("gh.log")), (Some("gho_max".into()), None));
}

/// Switching accounts needs no logout first, and a failed attempt leaves the old login alone.
#[test]
fn signed_in_folder_switches_accounts() {
    let t = Tools::new(&["--github"]);
    t.login(&["a", "--token-stdin"], "ghp_max").unwrap();
    t.login(&["b", "--token-stdin"], "ghp_work").unwrap();
    t.login(&["a", "--from", "global"], "").unwrap_err();
    assert_eq!(t.stored("a").as_deref(), Some("ghp_max"));
    assert!(t.login(&["a", "--from", "b"], "").unwrap().contains(" as work"));
    assert_eq!((t.stored("a"), t.stored("b")), (Some("ghp_work".into()), Some("ghp_work".into())));

    // GitLab: fine as long as no other folder on the server is signed in.
    let t = Tools::new(&["--gitlab", "git.x"]);
    t.login(&["a", "--token-stdin"], "glpat_max").unwrap();
    assert!(t.login(&["a", "--token-stdin"], "glpat_work").unwrap().contains(" as work"));
}

/// Signing in with a new token removes the global login. It is revoked, unless it is the same token.
#[test]
fn replacing_the_global_login_keeps_the_same_token_valid() {
    let logout = "auth logout --hostname github.com --user max";
    for (token, old_gh, log) in [
        ("gho_max", false, format!("{logout} --no-revoke\n")),
        ("ghp_max", false, format!("{logout}\n")),
        // An older gh does not know the flag (and never revokes).
        ("gho_max", true, format!("{logout} --no-revoke\n{logout}\n")),
    ] {
        let t = Tools::new(&["--github"]);
        t.write("gh-global", "gho_max");
        if old_gh {
            t.write("gh-old", "");
        }
        t.login(&["a", "--token-stdin"], token).unwrap();
        assert_eq!((t.read("gh.log"), t.read("gh-global")), (Some(log), None), "{token} {old_gh}");
        assert_eq!(t.stored("a").as_deref(), Some(token));
    }
}

#[test]
fn refuses_logins_that_are_renewed() {
    let t = Tools::new(&["--github"]);
    t.write("gh-global", "gho_max");
    t.write("gh-renews", "");
    assert!(t.login(&["a", "--from", "global"], "").unwrap_err().contains("gh keeps renewing its token"));
    assert_eq!(t.stored("a"), None);

    let t = Tools::new(&["--gitlab", "git.x"]);
    t.write("glab-global/token", "oauth_max");
    t.write("glab-global/oauth", "");
    assert!(t.login(&["a", "--from", "global"], "").unwrap_err().contains("glab keeps renewing its token"));
}

/// glab has one token per server, so a second account would switch the other folders.
#[test]
fn reuse_refuses_a_second_gitlab_account() {
    let t = Tools::new(&["--gitlab", "git.x"]);
    t.login(&["a", "--token-stdin"], "glpat_max").unwrap();
    t.write("glab-global/token", "glpat_work");
    let e = t.login(&["b", "--from", "global"], "").unwrap_err();
    assert!(e.contains("already signed in with another account"), "{e}");
    t.write("glab-global/token", "glpat_max");
    assert!(t.login(&["b", "--from", "global"], "").unwrap().contains(" as max"));
    assert!(t.read("glab-global/token").is_some());
}

/// A global login that glab could not check is still a login: it goes before the folder signs in.
#[test]
fn an_unchecked_global_login_is_removed_too() {
    let t = Tools::new(&["--gitlab", "git.x"]);
    t.write("glab-global/token", "glpat_old");
    t.write("glab-global/down", "");
    t.login(&["a", "--token-stdin"], "glpat_max").unwrap();
    assert_eq!(t.read("glab-global/token"), None);
    assert_eq!(t.read("glab.log").as_deref(), Some("auth logout --hostname git.x\n"));
}

/// hanko in a Homebrew of its own, with stand-ins for curl (serves the formula) and brew.
#[test]
fn upgrades_through_the_homebrew_it_came_from() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let h = Home::new(&[]);
    let p = |s: &str| h.path().join(s);
    let script = |path: &str, body: &str| {
        std::fs::create_dir_all(p(path).parent().unwrap()).unwrap();
        std::fs::write(p(path), format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(p(path), PermissionsExt::from_mode(0o755)).unwrap();
    };
    let run = |bin: PathBuf, args: &[&str]| {
        let out = Command::new(bin).args(args).current_dir(h.path()).env("HOME", h.path()).env("HANKO_TEST_BIN", p("bin")).env_remove("HANKO_DATA_DIR").output().unwrap();
        (out.status.success(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
    };
    let formula = |v: &str| script("bin/curl", &format!("echo '  version \"{v}\"'"));
    let exe = "brew/Cellar/hanko/0.0.1/bin/hanko";
    std::fs::create_dir_all(p(exe).parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_hanko"), p(exe)).unwrap();
    std::fs::create_dir_all(p("brew/opt")).unwrap();
    symlink(p("brew/Cellar/hanko/0.0.1"), p("brew/opt/hanko")).unwrap();
    let log = || std::fs::read_to_string(p("brew.log")).unwrap_or_default();
    let brew = |on_upgrade: &str| script("brew/bin/brew", &format!("echo brew says hi\necho \"$@\" >> '{}'\n[ \"$1\" != upgrade ] || {{ {on_upgrade}; }}", p("brew.log").display()));
    brew("true");

    // Up to date, and only looking: brew is not started.
    formula(env!("CARGO_PKG_VERSION"));
    assert!(run(p(exe), &["upgrade"]).1.contains("is up to date"));
    formula("99.0.0");
    let (ok, stdout, _) = run(p(exe), &["upgrade", "--check", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(ok && v["available"] == true && v["homebrew"] == true && v["upgraded"] == false && v["latest"] == "99.0.0", "{v}");
    assert_eq!(log(), "");

    // Not from Homebrew: says how, changes nothing.
    let (ok, _, stderr) = run(env!("CARGO_BIN_EXE_hanko").into(), &["upgrade"]);
    assert!(!ok && stderr.contains("was not installed with Homebrew") && stderr.contains("/releases/tag/v99.0.0"), "{stderr}");

    // brew ends well without installing anything (pinned), then it fails.
    let (ok, _, stderr) = run(p(exe), &["upgrade"]);
    assert!(!ok && stderr.contains("did not install"), "{stderr}");
    brew("exit 1");
    let (ok, _, stderr) = run(p(exe), &["upgrade"]);
    assert!(!ok && stderr.contains("` failed"), "{stderr}");

    // The new version renews the wrappers; brew's output stays out of the JSON.
    script("new/bin/hanko", &format!("[ \"$1\" = --version ] && echo hanko 99.0.0 || echo \"new hanko: $*\" >> '{}'", p("brew.log").display()));
    std::fs::remove_file(p("brew.log")).unwrap();
    brew(&format!("ln -sfn '{}' '{}'", p("new").display(), p("brew/opt/hanko").display()));
    let (ok, stdout, stderr) = run(p(exe), &["update", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert!(ok && v["upgraded"] == true && stderr.contains("brew says hi"), "{v} {stderr}");
    assert_eq!(log(), "update\nupgrade --formula timosg/tap/hanko\nnew hanko: shell refresh\n");

    // `brew update` fails because of some other tap: hanko still gets its new version.
    let install = format!("ln -sfn '{}' '{}'", p("new").display(), p("brew/opt/hanko").display());
    let reset = || {
        std::fs::remove_file(p("brew/opt/hanko")).unwrap();
        symlink(p("brew/Cellar/hanko/0.0.1"), p("brew/opt/hanko")).unwrap();
    };
    reset();
    script("brew/bin/brew", &format!("[ \"$1\" = upgrade ] || exit 1\n{install}"));
    let (ok, stdout, stderr) = run(p(exe), &["upgrade"]);
    assert!(ok && stdout.contains("99.0.0 is installed") && stderr.contains("anyway"), "{stdout} {stderr}");
    // If that was the reason nothing got installed, it says so.
    reset();
    script("brew/bin/brew", "[ \"$1\" = upgrade ]");
    let (ok, _, stderr) = run(p(exe), &["upgrade"]);
    assert!(!ok && stderr.contains("`brew update` had already failed before") && !stderr.contains("unpin"), "{stderr}");

    // A relative data folder is the same one for the new version, which runs elsewhere.
    script("new/bin/hanko", &format!("[ \"$1\" = --version ] && echo hanko 99.0.0 || echo \"$HANKO_DATA_DIR\" > '{}'", p("data.log").display()));
    brew(&install);
    let out = Command::new(p(exe)).arg("upgrade").current_dir(h.path()).env("HOME", h.path()).env("HANKO_TEST_BIN", p("bin")).env("HANKO_DATA_DIR", "data").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(std::fs::read_to_string(p("data.log")).unwrap().trim(), p("data").to_string_lossy());

    // What it remembered is hanko's own, so uninstalling still works.
    std::fs::create_dir_all(p("Library/Application Support/io.github.timosg.hanko")).unwrap();
    run(p(exe), &["upgrade", "--check"]);
    assert!(p("Library/Application Support/io.github.timosg.hanko/update.json").exists());
    assert!(run(p(exe), &["uninstall", "--yes"]).0);
    assert!(!p("Library/Application Support/io.github.timosg.hanko").exists());
}

/// A folder with spaces: git really applies the identity, and the folder can be adopted, linked and removed.
#[test]
fn folders_with_spaces() {
    let h = Home::new(&[("~/code/Own Rules/", "own")]);
    let git = |p: &str| assert!(h.run("/usr/bin/git", &["init", "-q", &h.path().join(p).to_string_lossy()]).status.success());
    for repo in ["code/My Projects/app", "code/Own Rules/app", "My Notes"] {
        git(repo);
    }

    let added: serde_json::Value = serde_json::from_str(&h.hanko(&["add", "~/code/My Projects", "--email", "my@x", "--json"]).unwrap()).unwrap();
    assert_eq!((added["folder"]["name"].as_str(), added["folder"]["applied"].as_bool()), (Some("My-Projects"), Some(true)), "{added}");
    assert_eq!(h.email("code/My Projects/app"), "my@x");

    h.hanko(&["adopt", "~/code/Own Rules"]).unwrap();
    h.hanko(&["edit", "~/code/Own Rules", "--email", "changed@x"]).unwrap();
    assert_eq!(h.email("code/Own Rules/app"), "changed@x");

    h.hanko(&["link", "My-Projects", "~/My Notes"]).unwrap();
    assert_eq!(h.email("My Notes"), "my@x");
    let map = std::fs::read_to_string(h.path().join("Library/Application Support/io.github.timosg.hanko/folders.tsv")).unwrap();
    assert!(map.contains(&format!("{}/\t", h.path().join("code/My Projects").display())), "{map}");
    h.hanko(&["unlink", "~/My Notes"]).unwrap();
    assert_eq!(h.email("My Notes"), "global@x");

    // The user's own rule comes back, and git still reads it.
    h.hanko(&["rm", "~/code/Own Rules", "--yes"]).unwrap();
    assert_eq!(h.email("code/Own Rules/app"), "changed@x");
    h.hanko(&["rm", "My-Projects", "--yes"]).unwrap();
    assert_eq!(h.email("code/My Projects/app"), "global@x");
}

/// With `--json` an error is one JSON line on stderr, stdout stays empty, and the exit code tells the kind.
#[test]
fn json_errors_are_json() {
    let h = Home::new(&[]);
    for (args, code) in [(&["check", "nope", "--json"][..], 1), (&["rm", "nope", "--json"], 1), (&["login", "--json"], 2), (&["--json", "--nonsense"], 2)] {
        let out = h.run(env!("CARGO_BIN_EXE_hanko"), args);
        let err = String::from_utf8(out.stderr).unwrap();
        assert_eq!((out.status.code(), out.stdout.is_empty()), (Some(code), true), "{args:?}");
        let v: serde_json::Value = serde_json::from_str(err.lines().last().unwrap()).unwrap();
        assert!(v["error"]["message"].as_str().is_some_and(|m| !m.is_empty()), "{err}");
        assert!(v["error"].get("hint").is_some() && v["error"].get("details").is_some(), "{err}");
    }
}

/// `profiles.json` of hanko 0.4 (a bare list) is read and gets its version with the next change; a newer one is left alone.
#[test]
fn profiles_file_has_a_version() {
    let h = Home::new(&[]);
    h.hanko(&["add", "~/code/kunde", "--email", "kunde@x"]).unwrap();
    let file = h.path().join("Library/Application Support/io.github.timosg.hanko/profiles.json");
    let read = || -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap() };
    let v = read();
    assert_eq!(v["version"], 2);

    std::fs::write(&file, v["folders"].to_string()).unwrap();
    assert!(h.hanko(&["list"]).unwrap().contains("kunde"));
    h.hanko(&["edit", "kunde", "--email", "new@x"]).unwrap();
    assert_eq!((read()["version"].as_u64(), h.email(KUNDE)), (Some(2), "new@x".into()));

    let newer = serde_json::json!({ "version": 99, "folders": [] }).to_string();
    std::fs::write(&file, &newer).unwrap();
    assert!(h.hanko(&["edit", "kunde", "--email", "x@x"]).unwrap_err().contains("newer hanko"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), newer);
}

/// Only a complete key pair is used again. A lone `.pub` is no key, and nothing is set up.
#[test]
fn new_key_needs_the_private_key_too() {
    let h = Home::new(&[]);
    let key = h.path().join(".ssh/id_ed25519_work");
    let public = h.path().join(".ssh/id_ed25519_work.pub");
    let add = || h.hanko(&["add", "~/work", "--email", "w@x", "--new-key"]);
    std::fs::create_dir(h.path().join(".ssh")).unwrap();
    std::fs::write(&public, "ssh-ed25519 AAAA x\n").unwrap();
    let e = add().unwrap_err();
    assert!(e.contains("private key ~/.ssh/id_ed25519_work is missing") && e.contains("not set up"), "{e}");
    assert!(!key.exists() && !h.hanko(&["list"]).unwrap().contains("work"));

    std::fs::remove_file(&public).unwrap();
    assert!(add().unwrap().contains("New SSH key"));
    let before = std::fs::read(&key).unwrap();
    h.hanko(&["rm", "work", "--yes"]).unwrap();
    assert!(add().unwrap().contains("Existing SSH key"));
    assert_eq!(std::fs::read(&key).unwrap(), before);
}

/// Two folders fit, one goes: the companion follows the other right away.
#[test]
fn removing_a_folder_checks_the_companions_again() {
    let h = Home::new(&[]);
    h.companions(&[("firma", "firma.de")]);
    h.add("a", &["--gitlab", "firma.de"]);
    h.add("b", &["--gitlab", "firma.de"]);
    assert_eq!(h.mail("c/firma"), "global@x");
    h.hanko(&["rm", "b", "--yes"]).unwrap();
    assert_eq!(h.mail("c/firma"), "a@x");
}

/// macOS finds `Büro` in either spelling, git only in the one on the disk.
#[test]
fn umlauts_work_in_either_spelling() {
    let (decomposed, composed) = ("Bu\u{308}ro", "B\u{fc}ro");
    for on_disk in [decomposed, composed] {
        for typed in [decomposed, composed] {
            let h = Home::new(&[]);
            let repo = format!("{on_disk}/repo");
            assert!(h.run("/usr/bin/git", &["init", "-q", &h.s(&repo)]).status.success());
            h.hanko(&["add", &format!("~/{typed}"), "--email", "b@x"]).unwrap();
            assert_eq!(h.email(&repo), "b@x", "{on_disk:?} typed as {typed:?}");
            assert!(h.hanko(&["list"]).unwrap().contains("Buero"));
            h.hanko(&["rm", &format!("~/{typed}"), "--yes"]).unwrap();
            assert_eq!(h.email(&repo), "global@x");
        }
    }
}

/// A private key without its `.pub` file is used all the same, as in the window.
#[test]
fn new_key_uses_a_private_key_without_a_pub_file() {
    let h = Home::new(&[]);
    std::fs::create_dir(h.path().join(".ssh")).unwrap();
    std::fs::write(h.path().join(".ssh/id_ed25519_work"), "own").unwrap();
    let r: serde_json::Value = serde_json::from_str(&h.hanko(&["add", "~/work", "--email", "w@x", "--new-key", "--json"]).unwrap()).unwrap();
    assert_eq!((&r["keyReused"], &r["publicKey"], &r["folder"]["sshKeyPath"]), (&true.into(), &serde_json::Value::Null, &"~/.ssh/id_ed25519_work".into()));
    assert_eq!(std::fs::read_to_string(h.path().join(".ssh/id_ed25519_work")).unwrap(), "own");
    h.hanko(&["rm", "work", "--yes"]).unwrap();
    assert!(h.hanko(&["add", "~/work", "--email", "w@x", "--new-key"]).unwrap().contains("without a .pub file"));
}

/// Activating fails after the key was made: no folder is left, and the next try uses the key.
#[test]
fn a_failed_setup_keeps_only_the_new_key() {
    let h = Home::new(&[]);
    let add = || h.hanko(&["add", "~/work", "--email", "w@x", "--new-key"]);
    std::fs::write(h.path().join(".gitconfig-work"), "[user]\n").unwrap();
    let e = add().unwrap_err();
    assert!(e.contains("The folder was not set up.") && e.contains("id_ed25519_work stays"), "{e}");
    assert!(h.path().join(".ssh/id_ed25519_work").exists());
    assert_eq!(h.hanko(&["list", "--json"]).unwrap().trim(), "[]");
    std::fs::remove_file(h.path().join(".gitconfig-work")).unwrap();
    assert!(add().unwrap().contains("Existing SSH key"));
}

/// The folder is active even if the sign-in fails, so its companions follow. With `--json`,
/// stderr is only the error.
#[test]
fn companions_follow_a_folder_whose_sign_in_failed() {
    for json in [false, true] {
        let h = Home::new(&[]);
        h.companions(&[("firma", "firma.de")]);
        h.add("idle", &["--gitlab", "firma.de", "--no-activate"]);
        let args = ["add", "~/work", "--email", "w@x", "--login-from", "idle", "--json"];
        let e = h.hanko(&args[..if json { 7 } else { 6 }]).unwrap_err();
        assert!(e.contains("set up, but not signed in yet"), "{e}");
        assert_eq!(e.lines().count() == 1, json, "{e}");
        assert_eq!(h.mail("c/firma"), "w@x");
    }
}
