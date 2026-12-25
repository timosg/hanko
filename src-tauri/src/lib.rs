//! The window (`hanko app`): Tauri commands on top of [`hanko_core::Hanko`], the same core the
//! `hanko` CLI uses. Every command runs its work off the main thread.

use hanko_core::companions::CompanionSync;
use hanko_core::forge::{self, Forge};
use hanko_core::instance::Instance;
use hanko_core::setup::{NewLogin, SetUp, SetUpError, SetUpResult, Step};
use hanko_core::{checks, cliscope, native, paths, profiles::Profile, reuse, ssh, uninstall, update, AdoptResult, ApplyResult, DeleteResult, FolderLogin, Hanko, ProfileView, SaveResult};
use tauri::ipc::Channel;
use tauri::Manager;

/// Runs blocking work (processes, file IO) off the main thread, with the app's [`Hanko`].
async fn blocking<T: Send + 'static>(app: tauri::AppHandle, f: impl FnOnce(&Hanko) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<Hanko>())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_profiles(app: tauri::AppHandle) -> Result<Vec<ProfileView>, String> {
    blocking(app, |h| h.profiles()).await
}

#[tauri::command]
async fn save_profile(app: tauri::AppHandle, profile: Profile) -> Result<SaveResult, String> {
    blocking(app, move |h| h.save_profile(profile)).await
}

/// Sets up and activates a new folder. `on_step` tells the window which step is running. `token`
/// is wiped as in [`auth_login`]; `source` is an existing login to use instead.
#[tauri::command]
async fn set_up_folder(app: tauri::AppHandle, profile: Profile, new_key: bool, token: Option<String>, source: Option<reuse::LoginSource>, on_step: Channel<Step>) -> Result<SetUpResult, SetUpError> {
    blocking(app, move |h| {
        let mut token = token.unwrap_or_default();
        let login = match source {
            Some(s) => Some(NewLogin::From(s)),
            None => Some(token.trim()).filter(|t| !t.is_empty()).map(NewLogin::Token),
        };
        let result = h.set_up(profile, SetUp { new_key, no_activate: false, login }, |step| drop(on_step.send(step)));
        forge::wipe(&mut token);
        Ok(result)
    })
    .await
    .map_err(|message| SetUpError { step: Step::Save, message })?
}

#[tauri::command]
async fn delete_profile(app: tauri::AppHandle, profile_id: String) -> Result<DeleteResult, String> {
    blocking(app, move |h| h.delete_profile(&profile_id)).await
}

/// Brings mate companions to their folders. The window calls it once its data is there and
/// after every change to a folder, and shows what happened.
#[tauri::command]
async fn sync_companions(app: tauri::AppHandle) -> Result<CompanionSync, String> {
    blocking(app, |h| h.sync_companions()).await
}

#[tauri::command]
async fn apply_git_config(app: tauri::AppHandle, profile_id: String) -> Result<ApplyResult, String> {
    blocking(app, move |h| h.apply(&profile_id)).await
}

#[tauri::command]
async fn git_overview(app: tauri::AppHandle) -> Result<native::GitOverview, String> {
    blocking(app, |h| h.overview()).await
}

#[tauri::command]
async fn adopt_rule(app: tauri::AppHandle, condition: String) -> Result<AdoptResult, String> {
    blocking(app, move |h| h.adopt_rule(&condition)).await
}

#[tauri::command]
async fn set_global_identity(app: tauri::AppHandle, name: String, email: String) -> Result<Option<String>, String> {
    blocking(app, move |h| h.set_global_identity(&name, &email)).await
}

#[tauri::command]
async fn global_logins(app: tauri::AppHandle) -> Result<Vec<forge::ForgeAccounts>, String> {
    blocking(app, |_| Hanko::global_logins()).await
}

#[tauri::command]
async fn global_logout(app: tauri::AppHandle, forge: Forge, host: String) -> Result<(), String> {
    blocking(app, move |h| h.global_logout(forge, &host)).await
}

#[tauri::command]
async fn uninstall_plan(app: tauri::AppHandle) -> Result<uninstall::Plan, String> {
    blocking(app, |h| h.uninstall_plan()).await
}

#[tauri::command]
async fn uninstall_all(app: tauri::AppHandle) -> Result<uninstall::Report, String> {
    blocking(app, |h| h.uninstall_all()).await
}

/// Opens the system folder picker (Finder on macOS, Explorer on Windows) and returns the
/// chosen folder as `~/…` where possible. `start` is the folder it opens in; a path that
/// does not exist yet opens in its nearest existing parent. `None` if the user cancels.
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle, start: Option<String>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let home = paths::home_dir()?;
        let start = start
            .filter(|s| !s.trim().is_empty())
            .and_then(|s| paths::expand_tilde_with(s.trim(), &home).ok())
            .and_then(|p| p.ancestors().find(|a| a.is_dir()).map(|a| a.to_path_buf()))
            .unwrap_or_else(|| home.clone());
        let picked = app.dialog().file().set_title("Choose a folder").set_directory(start).blocking_pick_folder();
        let Some(picked) = picked else { return Ok(None) };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        Ok(Some(format!("{}/", paths::contract_tilde_with(&path.to_string_lossy(), &home))))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A newer hanko, if there is one. Asks at most once a day (see `update::hint`).
#[tauri::command]
async fn update_hint(app: tauri::AppHandle) -> Result<Option<update::Update>, String> {
    blocking(app, |h| Ok(update::hint(&h.data_dir))).await
}

/// Closes the window (after removing everything).
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

#[tauri::command]
async fn wrapper_status(app: tauri::AppHandle) -> Result<cliscope::WrapperStatus, String> {
    blocking(app, |h| Ok(h.wrapper_status())).await
}

#[tauri::command]
async fn wrapper_missing(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    blocking(app, |h| Ok(h.wrapper_missing())).await
}

#[tauri::command]
async fn wrapper_install(app: tauri::AppHandle, shell_files: bool) -> Result<cliscope::WrapperChange, String> {
    blocking(app, move |h| h.wrapper_install(shell_files)).await
}

#[tauri::command]
async fn wrapper_remove(app: tauri::AppHandle) -> Result<cliscope::WrapperChange, String> {
    blocking(app, |h| h.wrapper_remove()).await
}

#[tauri::command]
async fn list_ssh_keys(app: tauri::AppHandle) -> Result<Vec<ssh::SshKey>, String> {
    blocking(app, |_| ssh::list_keys()).await
}

#[tauri::command]
async fn ssh_key_exists(app: tauri::AppHandle, path: String) -> Result<bool, String> {
    blocking(app, move |_| ssh::key_exists(&path)).await
}

/// Generates a key at the profile's `sshKeyPath` (must be saved first).
#[tauri::command]
async fn generate_ssh_key(app: tauri::AppHandle, profile_id: String) -> Result<String, String> {
    blocking(app, move |h| h.generate_ssh_key(&profile_id)).await
}

#[tauri::command]
async fn copy_public_key(app: tauri::AppHandle, profile_id: String) -> Result<String, String> {
    blocking(app, move |h| h.copy_public_key(&profile_id)).await
}

#[tauri::command]
async fn auth_status(app: tauri::AppHandle, profile_id: String) -> Result<forge::AuthStatus, String> {
    blocking(app, move |h| h.auth_status(&profile_id)).await
}

/// Logs the folder in. The token only lives in memory: IPC -> this function
/// -> curl's and the CLI's stdin, and is wiped afterwards.
#[tauri::command]
async fn auth_login(app: tauri::AppHandle, profile_id: String, mut token: String) -> Result<FolderLogin, String> {
    blocking(app, move |h| {
        let result = h.login(&profile_id, token.trim());
        forge::wipe(&mut token);
        result
    })
    .await
}

/// Logins a new folder can use. Names and servers only, never a token.
#[tauri::command]
async fn reusable_logins(app: tauri::AppHandle) -> Result<Vec<reuse::ReusableLogin>, String> {
    blocking(app, |h| h.reusable_logins()).await
}

/// Logs the folder in with an existing login. The token stays on this side.
#[tauri::command]
async fn auth_login_from(app: tauri::AppHandle, profile_id: String, source: reuse::LoginSource) -> Result<FolderLogin, String> {
    blocking(app, move |h| h.login_from(&profile_id, &source)).await
}

#[tauri::command]
async fn auth_logout(app: tauri::AppHandle, profile_id: String) -> Result<forge::AuthStatus, String> {
    blocking(app, move |h| h.logout(&profile_id)).await
}

#[tauri::command]
async fn open_token_page(app: tauri::AppHandle, forge: Forge, host: String) -> Result<(), String> {
    blocking(app, move |_| {
        let host = hanko_core::profiles::validate_host(&host)?;
        forge::open_token_page(forge, &host)
    })
    .await
}

#[tauri::command]
async fn run_checks(app: tauri::AppHandle, profile_id: String) -> Result<checks::CheckReport, String> {
    blocking(app, move |h| h.run_checks(&profile_id)).await
}

/// The Dock icon. Without an `.app` around the binary, macOS would show a generic one.
fn set_dock_icon() {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;
    let Some(main) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(include_bytes!("../icons/icon.png"));
    let image = NSImage::initWithData(NSImage::alloc(), &data);
    // SAFETY: on the main thread, with a valid image (or nil, which means the default icon).
    unsafe { NSApplication::sharedApplication(main).setApplicationIconImage(image.as_deref()) };
}

fn to_front(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Opens the window and returns when it is closed. If one is open already, that one comes
/// to the front instead and this process ends.
pub fn run() -> Result<(), String> {
    // First, so a second start ends before it does anything else.
    let Some(instance) = Instance::claim(&paths::data_dir()?)? else { return Ok(()) };
    tauri::Builder::default()
        // Rust side only: the webview gets no `dialog:*` permission, just `pick_folder`.
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let hanko = Hanko::open()?;
            set_dock_icon();
            // Keep the wrappers' view of the folders, the real binaries and `bin/hanko` current.
            if let Err(e) = hanko.refresh() {
                eprintln!("hanko: {e}");
            }
            app.manage(hanko);
            // Started from a terminal, macOS leaves the terminal in front otherwise.
            to_front(app.handle());
            let handle = app.handle().clone();
            std::thread::spawn(move || instance.on_start(|| to_front(&handle)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_profiles,
            save_profile,
            set_up_folder,
            delete_profile,
            apply_git_config,
            sync_companions,
            list_ssh_keys,
            ssh_key_exists,
            generate_ssh_key,
            copy_public_key,
            auth_status,
            auth_login,
            auth_login_from,
            reusable_logins,
            auth_logout,
            open_token_page,
            run_checks,
            git_overview,
            adopt_rule,
            set_global_identity,
            global_logins,
            global_logout,
            wrapper_status,
            wrapper_missing,
            wrapper_install,
            wrapper_remove,
            uninstall_plan,
            uninstall_all,
            update_hint,
            quit_app,
            pick_folder,
        ])
        .run(tauri::generate_context!())
        .map_err(|e| format!("Could not open the window: {e}"))
}
