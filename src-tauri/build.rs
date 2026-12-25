// Only the commands listed here get generated `allow-*` permissions. Together
// with the capability file this keeps the IPC surface explicit: the frontend
// can call exactly these commands and nothing else (no shell, no fs plugin).
const COMMANDS: &[&str] = &[
    "list_profiles",
    "save_profile",
    "set_up_folder",
    "delete_profile",
    "apply_git_config",
    "sync_companions",
    "list_ssh_keys",
    "ssh_key_exists",
    "generate_ssh_key",
    "copy_public_key",
    "auth_status",
    "auth_login",
    "auth_login_from",
    "reusable_logins",
    "auth_logout",
    "open_token_page",
    "run_checks",
    "git_overview",
    "adopt_rule",
    "set_global_identity",
    "global_logins",
    "global_logout",
    "wrapper_status",
    "wrapper_missing",
    "wrapper_install",
    "wrapper_remove",
    "uninstall_plan",
    "uninstall_all",
    "update_hint",
    "quit_app",
    "pick_folder",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
