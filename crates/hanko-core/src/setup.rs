//! Setting up a new folder in one go: save, SSH key, activate, sign in. The command and the window
//! only collect the answers and show the steps; what happens in which order, and what is undone
//! if a step fails, is decided here.

use crate::hanko::with_note;
use crate::profiles::Profile;
use crate::reuse::LoginSource;
use crate::{ssh, ApplyResult, FolderLogin, Hanko, ProfileView};
use serde::Serialize;

/// What to do besides saving the folder.
#[derive(Default)]
pub struct SetUp<'a> {
    /// Give the folder its own key, [`ssh::new_key_path`], and replace `ssh_key_path` by it.
    /// If that private key exists already, it is used as it is.
    pub new_key: bool,
    /// Save only, without a rule in `~/.gitconfig`.
    pub no_activate: bool,
    pub login: Option<NewLogin<'a>>,
}

/// How the folder gets its sign-in.
pub enum NewLogin<'a> {
    /// As for [`Hanko::login`]: the caller wipes it.
    Token(&'a str),
    /// See [`Hanko::login_from`].
    From(LoginSource),
}

/// The steps in their order. [`Step::Key`] only with a new key, also if it exists already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Save,
    Key,
    Activate,
    Login,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetUpResult {
    pub folder: ProfileView,
    /// `None` with `no_activate`.
    pub applied: Option<ApplyResult>,
    /// Of the new key. `None` without one, or if a key that existed has no `.pub` file.
    pub public_key: Option<String>,
    /// The new key existed already.
    pub key_reused: bool,
    pub login: Option<FolderLogin>,
    /// The sign-in failed. The folder is complete without it, and signing in can be repeated.
    pub login_error: Option<String>,
    pub warning: Option<String>,
}

/// The folder was not set up.
#[derive(Debug, Serialize)]
pub struct SetUpError {
    pub step: Step,
    pub message: String,
}

impl Hanko {
    /// Sets up a new folder. `on_step` hears about each step when it starts.
    ///
    /// If the key or activating fails, the folder goes away again, so the same request works once
    /// the cause is fixed. A key made on the way stays and is used on the next try. A failed
    /// sign-in is no error, see [`SetUpResult::login_error`].
    pub fn set_up(&self, mut profile: Profile, options: SetUp, mut on_step: impl FnMut(Step)) -> Result<SetUpResult, SetUpError> {
        let fail = |step| move |message| SetUpError { step, message };
        // Always a new one: undoing must never remove a folder that was there before.
        profile.id = String::new();
        if options.new_key {
            profile.ssh_key_path = Some(ssh::new_key_path(&profile.name));
        }
        on_step(Step::Save);
        let saved = self.save_profile(profile).map_err(fail(Step::Save))?;
        let (mut folder, warning) = (saved.profile, saved.warning);
        let id = folder.profile.id.clone();
        let undo = |step, message: &str, note: &str| {
            let note = match self.delete_profile(&id) {
                Ok(_) => format!("The folder was not set up.{note}"),
                Err(e) => format!("The folder is not complete and could not be removed again: {e}{note}"),
            };
            SetUpError { step, message: with_note(message, &note) }
        };

        let (mut public_key, mut key_reused) = (None, false);
        let key = folder.profile.ssh_key_path.clone().filter(|_| options.new_key);
        if let Some(key) = &key {
            on_step(Step::Key);
            key_reused = ssh::key_exists(key).unwrap_or(false);
            public_key = if key_reused {
                ssh::read_public_key(key).ok()
            } else {
                Some(self.generate_ssh_key(&id).map_err(|e| undo(Step::Key, &e, ""))?)
            };
        }

        let mut applied = None;
        if !options.no_activate {
            on_step(Step::Activate);
            let kept = match &key {
                Some(key) if !key_reused => format!("\nThe new SSH key {key} stays and will be used on the next try."),
                _ => String::new(),
            };
            applied = Some(self.apply(&id).map_err(|e| undo(Step::Activate, &e, &kept))?);
            folder.applied = true;
        }

        let login = options.login.map(|login| {
            on_step(Step::Login);
            match login {
                NewLogin::Token(token) => self.login(&id, token),
                NewLogin::From(source) => self.login_from(&id, &source),
            }
        });
        let (login, login_error) = match login {
            Some(Ok(r)) => (Some(r), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
        Ok(SetUpResult { folder, applied, public_key, key_reused, login, login_error, warning })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::Forge;
    use std::fs;
    use std::path::Path;

    fn hanko_in(home: &Path) -> Hanko {
        let mut h = Hanko::at(home.join("data")).unwrap();
        h.home = home.to_path_buf();
        h.scope.home = home.to_path_buf();
        h
    }

    fn draft() -> Profile {
        Profile {
            id: String::new(),
            name: "work".into(),
            directory: "~/work".into(),
            git_user_name: "W".into(),
            git_user_email: "w@x".into(),
            ssh_key_path: None,
            forge: Some(Forge::Gitlab),
            forge_host: Some("git.invalid".into()),
            config_file: None,
            linked: vec![],
        }
    }

    /// A failed sign-in keeps the folder, and says so without an error.
    #[test]
    fn steps_come_in_order_and_a_failed_sign_in_keeps_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        let mut steps = vec![];
        let nobody = LoginSource { profile_id: Some("nobody".into()), user: None };
        let r = h.set_up(draft(), SetUp { login: Some(NewLogin::From(nobody)), ..Default::default() }, |s| steps.push(s)).unwrap();
        assert_eq!(steps, [Step::Save, Step::Activate, Step::Login]);
        assert!(r.folder.applied && r.applied.is_some() && r.login.is_none() && r.login_error.is_some());
        assert!(h.profiles().unwrap()[0].applied);
    }

    #[test]
    fn a_folder_that_cannot_be_activated_leaves_nothing_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        // Someone else's file where the identity goes.
        fs::write(tmp.path().join(".gitconfig-work"), "[user]\n").unwrap();
        let mut steps = vec![];
        let nobody = LoginSource { profile_id: Some("nobody".into()), user: None };
        let e = h.set_up(draft(), SetUp { login: Some(NewLogin::From(nobody)), ..Default::default() }, |s| steps.push(s)).unwrap_err();
        assert_eq!((e.step, steps.last()), (Step::Activate, Some(&Step::Activate)));
        assert!(e.message.contains("The folder was not set up."), "{}", e.message);
        assert!(h.profiles().unwrap().is_empty());
        assert_eq!(fs::read_to_string(tmp.path().join(".gitconfig-work")).unwrap(), "[user]\n");
    }

    /// Undoing deletes the folder, so it must never be one that was there before.
    #[test]
    fn an_existing_folder_is_never_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let h = hanko_in(tmp.path());
        let there = h.set_up(draft(), SetUp { no_activate: true, ..Default::default() }, |_| {}).unwrap().folder;
        assert!(!there.applied);
        let same = Profile { git_user_email: "other@x".into(), ..there.profile.clone() };
        let e = h.set_up(same, SetUp::default(), |_| {}).unwrap_err();
        assert_eq!(e.step, Step::Save);
        let left = h.profiles().unwrap();
        assert_eq!((left.len(), left[0].profile.git_user_email.as_str()), (1, "w@x"));
    }
}
