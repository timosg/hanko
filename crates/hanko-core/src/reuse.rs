//! Reusing a glab/gh login that exists already, in another folder or globally, instead of
//! creating a new token. The source keeps its login. The token goes from the keychain to the
//! server check and back into the keychain; the window only ever sees whose login it is.

use crate::forge::{self, Account, AuthStatus, Cfg, Forge};
use crate::hanko::folder_cli;
use crate::profiles::{self, Profile};
use crate::{glab, keychain, FolderLogin, Hanko};
use serde::{Deserialize, Serialize};

/// Where a login comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginSource {
    /// The folder; `None` for glab/gh's global login.
    pub profile_id: Option<String>,
    /// The account, for a global gh with several. `None`: the active one.
    pub user: Option<String>,
}

/// A working login that a folder on the same server can use too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReusableLogin {
    pub forge: Forge,
    pub host: String,
    pub user: String,
    pub source: LoginSource,
    /// Short name of the source folder, `None` for the global login.
    pub folder: Option<String>,
    /// Renewed by glab/gh (browser login): cannot be reused, only shown with the reason.
    pub expires: bool,
}

impl Hanko {
    /// Every working login, folders first. Asks the servers, so it takes a moment. A login that
    /// cannot be checked is left out.
    pub fn reusable_logins(&self) -> Result<Vec<ReusableLogin>, String> {
        let profiles = self.locked(|| self.store.load())?;
        let (folders, global) = std::thread::scope(|s| {
            let global = s.spawn(Hanko::global_logins);
            let jobs: Vec<_> = profiles.iter().filter(|p| p.forge.is_some()).map(|p| (p, s.spawn(|| self.scope.folder_status(p)))).collect();
            let folders: Vec<_> = jobs.into_iter().filter_map(|(p, j)| Some((p, j.join().ok()?.ok()?))).collect();
            (folders, global.join().ok().and_then(Result::ok).unwrap_or_default())
        });
        let global: Vec<AuthStatus> = global.into_iter().flat_map(|f| f.hosts).collect();
        let mut out = collect(&folders, &global);
        for l in out.iter_mut().filter(|l| l.forge == Forge::Gitlab) {
            let cfg = match &l.source.profile_id {
                Some(id) => self.scope.folder_cfg(id, Forge::Gitlab)?,
                None => Cfg::Global,
            };
            l.expires = glab::is_oauth(&cfg, &l.host).unwrap_or(false);
        }
        Ok(out)
    }

    /// Logs the folder in with the token of `source`. As in [`Hanko::login`], the server is asked
    /// first. A global login stays: other folders may want to reuse it as well.
    pub fn login_from(&self, profile_id: &str, source: &LoginSource) -> Result<FolderLogin, String> {
        self.locked(|| {
            let (p, forge, host) = folder_cli(&self.store, profile_id)?;
            let mut token = self.token_of(&p, forge, &host, source)?;
            let result = (|| {
                let login = forge::check_token(forge, &host, &token)?;
                if let Some(user) = source.user.as_ref().filter(|u| !u.eq_ignore_ascii_case(&login)) {
                    return Err(format!("Das Token gehört zu {login}, nicht zu {user}\nEs wurde nichts geändert."));
                }
                let profiles = self.store.load()?;
                self.check_account(&p, forge, &host, &login, &profiles)?;
                self.store_login(&p, forge, &host, &login, &token, &profiles)
            })();
            forge::wipe(&mut token);
            Ok(FolderLogin { result: result?, removed_global: vec![] })
        })
    }

    fn token_of(&self, p: &Profile, forge: Forge, host: &str, source: &LoginSource) -> Result<String, String> {
        let Some(id) = &source.profile_id else {
            return forge::stored_token(&Cfg::Global, forge, host, source.user.as_deref());
        };
        let from = self.store.get(id)?;
        if from.id == p.id {
            return Err(format!("„{}“ kann nicht die eigene Anmeldung übernehmen", p.name));
        }
        let from_host = from.forge_host.as_deref().map(profiles::validate_host).transpose()?;
        if from.forge != Some(forge) || from_host.as_deref() != Some(host) {
            return Err(format!("„{}“ ist nicht bei {host} angemeldet, sondern {}", from.name, from_host.map_or("nirgends".into(), |h| format!("bei {h}"))));
        }
        if forge == Forge::Github
            && let Some(token) = keychain::read(&from.id)?
        {
            return Ok(token);
        }
        if !self.scope.has_folder_cfg(&from.id, forge) {
            return Err(format!("„{}“ ist nicht bei {host} angemeldet", from.name));
        }
        forge::stored_token(&self.scope.folder_cfg(&from.id, forge)?, forge, host, source.user.as_deref())
    }
}

/// Folder logins, then global ones. glab has one token per server, so each server counts once;
/// GitHub folders can have different tokens for one account and are all listed.
fn collect(folders: &[(&Profile, AuthStatus)], global: &[AuthStatus]) -> Vec<ReusableLogin> {
    let entry = |st: &AuthStatus, a: &Account, p: Option<&Profile>| ReusableLogin {
        forge: st.forge,
        host: st.host.clone(),
        user: a.login.clone(),
        source: LoginSource { profile_id: p.map(|p| p.id.clone()), user: Some(a.login.clone()) },
        folder: p.map(|p| p.name.clone()),
        expires: a.expires,
    };
    let mut out: Vec<ReusableLogin> = vec![];
    let mine = folders.iter().flat_map(|(p, st)| st.accounts.iter().filter(|a| a.ok && a.active).map(move |a| (st, a, Some(*p))));
    let others = global.iter().flat_map(|st| st.accounts.iter().filter(|a| a.ok).map(move |a| (st, a, None)));
    for (st, a, p) in mine.chain(others) {
        if st.forge == Forge::Github || !out.iter().any(|o| o.forge == st.forge && o.host == st.host) {
            out.push(entry(st, a, p));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, forge: Forge, host: &str) -> Profile {
        Profile {
            id: String::new(),
            name: name.into(),
            directory: format!("~/code/{name}/"),
            git_user_name: "Max".into(),
            git_user_email: "max@x.example".into(),
            ssh_key_path: None,
            forge: Some(forge),
            forge_host: Some(host.into()),
            config_file: None,
            linked: vec![],
        }
    }

    /// `accounts`: (login, active, ok)
    fn status(forge: Forge, host: &str, accounts: &[(&str, bool, bool)]) -> AuthStatus {
        let accounts = accounts.iter().map(|(l, active, ok)| Account { login: (*l).into(), active: *active, ok: *ok, shared: true, expires: false }).collect();
        AuthStatus { accounts, ..AuthStatus::logged_out(forge, host) }
    }

    #[test]
    fn lists_working_logins_once() {
        let (a, b) = (profile("a", Forge::Gitlab, "git.x"), profile("b", Forge::Gitlab, "git.x"));
        let (org, out) = (profile("org", Forge::Github, "github.com"), profile("out", Forge::Github, "github.com"));
        let folders = [
            (&a, status(Forge::Gitlab, "git.x", &[("max", true, true)])),
            (&b, status(Forge::Gitlab, "git.x", &[("max", true, true)])),
            (&org, status(Forge::Github, "github.com", &[("max", true, true)])),
            (&out, status(Forge::Github, "github.com", &[])),
        ];
        let global = [
            status(Forge::Gitlab, "git.x", &[("max", true, true)]),
            status(Forge::Github, "github.com", &[("max", true, true), ("work", false, true), ("old", false, false)]),
        ];
        let found: Vec<_> = collect(&folders, &global).into_iter().map(|l| (l.user, l.host, l.folder)).collect();
        let e = |u: &str, h: &str, f: Option<&str>| (u.to_string(), h.to_string(), f.map(str::to_string));
        assert_eq!(found, [e("max", "git.x", Some("a")), e("max", "github.com", Some("org")), e("max", "github.com", None), e("work", "github.com", None)]);
    }

    /// Refused before any token is read.
    #[test]
    fn refuses_a_source_that_does_not_fit() {
        let tmp = tempfile::tempdir().unwrap();
        let h = Hanko::at(tmp.path().join("data")).unwrap();
        let add = |name: &str, host: &str| h.save_profile(profile(name, Forge::Gitlab, host)).unwrap().profile.profile.id;
        let (a, b, other) = (add("a", "git.x.example"), add("b", "git.x.example"), add("other", "git.y.example"));
        let from = |id: &str| h.login_from(&a, &LoginSource { profile_id: Some(id.into()), user: None }).unwrap_err();
        assert!(from(&a).contains("eigene Anmeldung"));
        assert!(from(&b).contains("„b“ ist nicht bei git.x.example angemeldet"));
        assert!(from(&other).contains("sondern bei git.y.example"));
    }
}
