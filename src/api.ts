import { Channel, invoke } from "@tauri-apps/api/core";

export type Profile = {
  id: string;
  name: string;
  directory: string;
  gitUserName: string;
  gitUserEmail: string;
  sshKeyPath?: string;
  forge?: Forge;
  forgeHost?: string;
  /** Adopted native identity file; otherwise ~/.gitconfig-<name>. */
  configFile?: string;
  /** More folders with the same identity and login (`hanko link`, mate companions). Read-only here. */
  linked?: string[];
};

export type Forge = "gitlab" | "github";

export const forgeInfo: Record<Forge, { label: string; cli: string; hostPlaceholder: string; scopes: string[]; tokenHint: string }> = {
  gitlab: {
    label: "GitLab",
    cli: "glab",
    hostPlaceholder: "git.example.org",
    scopes: ["api", "write_repository"],
    tokenHint: "Personal Access Token (glpat-…)",
  },
  github: {
    label: "GitHub",
    cli: "gh",
    hostPlaceholder: "github.com",
    scopes: ["repo", "read:org", "gist"],
    tokenHint: "Personal Access Token classic (ghp_…)",
  },
};

export type ProfileView = Profile & { applied: boolean; profileFile: string };

/** `warning`: something on the side failed, e.g. the old login could not be removed. */
export type SaveResult = ProfileView & { warning: string | null };
/** `restored`: the folder went back to the user's own rule in ~/.gitconfig. */
export type DeleteResult = { restored: boolean; warning: string | null };
/** What hanko did with mate companions by itself (see `sync_companions`). */
export type CompanionSync = {
  assigned: { path: string; folder: string }[];
  released: { path: string; candidates: string[] }[];
  failed: { path: string; error: string }[];
};
export type ApplyResult = { profileFile: string; backup: string | null; fileBackup: string | null };
export type Identity = {
  name: string | null;
  email: string | null;
  sshKey: string | null;
  sshCommand: string | null;
  signingKey: string | null;
};
export type Rule = {
  condition: string;
  kind: "gitdir" | "gitdir/i" | "onbranch" | "hasconfig" | "include" | "other";
  directory: string | null;
  path: string;
  file: string;
  exists: boolean;
  managed: boolean;
  line: number;
  profileId: string | null;
  identity: Identity | null;
  adoptable: boolean;
  /** Folder of a later rule whose identity git uses here instead. */
  overriddenBy: string | null;
  notes: string[];
};
export type GitOverview = { gitconfig: string; global: Identity; rules: Rule[] };
export type AdoptResult = { profile: ProfileView; backup: string | null };
export type ForgeAccounts = { forge: Forge; cli: string; installed: boolean; error: string | null; hosts: AuthStatus[] };
export type SshKey = { path: string; comment: string | null };
/** `shared`: token in glab/gh's shared keychain entry; `false`: the folder's own token (GitHub). */
export type Account = { login: string; active: boolean; ok: boolean; shared: boolean };
export type AuthStatus = {
  forge: Forge;
  host: string;
  authenticated: boolean;
  user: string | null;
  accounts: Account[];
  lines: string[];
};
export type LoginResult = { status: AuthStatus; warning: string | null };
/** e.g. ["timosg@github.com"]: global logins removed before the folder login. */
export type FolderLogin = LoginResult & { removedGlobal: string[] };
/** Where a reused login comes from: a folder, or (`null`) glab/gh's global login. */
export type LoginSource = { profileId: string | null; user: string | null };
/** `expires`: glab/gh keep renewing it (browser login), so it cannot be reused. */
export type ReusableLogin = { forge: Forge; host: string; user: string; source: LoginSource; folder: string | null; expires: boolean };
/** glab/gh wrappers: `installed` = scripts exist, `shell` = links in `linkDir` lead to them, `shellFiles` = files with the fallback PATH line. */
export type WrapperStatus = { installed: boolean; shell: boolean; shellFiles: string[]; binDir: string; linkDir: string };
export type WrapperChange = { status: WrapperStatus; backups: string[]; /** Shells that find another gh first. */ missing: string[] };
export type UninstallPlan = {
  gitconfigBlock: boolean;
  /** [folder, file]: set up by hand before hanko, the rule goes back. */
  restoreRules: [string, string][];
  managedFiles: string[];
  shellBlock: boolean;
  wrapper: boolean;
  logins: { folder: string; cli: string; host: string }[];
  dataDir: string;
  sshKeys: string[];
};
export type UninstallReport = { done: string[]; backups: string[]; errors: string[]; keptSshKeys: string[] };

/** `homebrew`: installed with it, so `hanko upgrade` works. `url`: release page of `latest`. */
export type Update = { current: string; latest: string; available: boolean; homebrew: boolean; url: string };

export type Level = "ok" | "skip" | "warn" | "fail";
export type Check = { id: string; label: string; level: Level; message: string };
export type CheckReport = { overall: Level; testRepo: string | null; checks: Check[] };

/** The steps of `setUpFolder` in their order; `key` only with a new key. */
export type SetUpStep = "save" | "key" | "activate" | "login";
/** `publicKey`: of the new key; `null` if a key that existed has no `.pub` file. `loginError`: the folder is set up all the same. */
export type SetUpResult = {
  folder: ProfileView;
  applied: ApplyResult | null;
  publicKey: string | null;
  keyReused: boolean;
  login: FolderLogin | null;
  loginError: string | null;
  warning: string | null;
};
/** What `setUpFolder` rejects with: the folder was not set up. */
export type SetUpError = { step: SetUpStep; message: string };

export const api = {
  listProfiles: () => invoke<ProfileView[]>("list_profiles"),
  saveProfile: (profile: Profile) => invoke<SaveResult>("save_profile", { profile }),
  /**
   * Sets up and activates a new folder. `newKey` gives it its own key (`newKeyPath`), an existing one is used as it is.
   * Signs in with `source`, otherwise with `token`, otherwise not at all. `onStep` hears about each step when it starts.
   */
  setUpFolder: (args: { profile: Profile; newKey: boolean; token: string | null; source: LoginSource | null }, onStep: (step: SetUpStep) => void) => {
    const channel = new Channel<SetUpStep>();
    channel.onmessage = onStep;
    return invoke<SetUpResult>("set_up_folder", { ...args, onStep: channel });
  },
  deleteProfile: (profileId: string) => invoke<DeleteResult>("delete_profile", { profileId }),
  applyGitConfig: (profileId: string) => invoke<ApplyResult>("apply_git_config", { profileId }),
  syncCompanions: () => invoke<CompanionSync>("sync_companions"),
  listSshKeys: () => invoke<SshKey[]>("list_ssh_keys"),
  sshKeyExists: (path: string) => invoke<boolean>("ssh_key_exists", { path }),
  generateSshKey: (profileId: string) => invoke<string>("generate_ssh_key", { profileId }),
  copyPublicKey: (profileId: string) => invoke<string>("copy_public_key", { profileId }),
  /** glab/gh login of one folder (its own config, not the global one). */
  authStatus: (profileId: string) => invoke<AuthStatus>("auth_status", { profileId }),
  /** Checks the token with the server first; then removes a global login for it (see `removedGlobal`). */
  authLogin: (profileId: string, token: string) => invoke<FolderLogin>("auth_login", { profileId, token }),
  /** Working logins of other folders and the global ones. Asks the servers, so it takes a moment. */
  reusableLogins: () => invoke<ReusableLogin[]>("reusable_logins"),
  /** Like `authLogin` with the token of an existing login, which stays as it is. */
  authLoginFrom: (profileId: string, source: LoginSource) => invoke<FolderLogin>("auth_login_from", { profileId, source }),
  authLogout: (profileId: string) => invoke<AuthStatus>("auth_logout", { profileId }),
  openTokenPage: (forge: Forge, host: string) => invoke<void>("open_token_page", { forge, host }),
  runChecks: (profileId: string) => invoke<CheckReport>("run_checks", { profileId }),
  gitOverview: () => invoke<GitOverview>("git_overview"),
  adoptRule: (condition: string) => invoke<AdoptResult>("adopt_rule", { condition }),
  setGlobalIdentity: (name: string, email: string) => invoke<string | null>("set_global_identity", { name, email }),
  /** Logins in glab/gh's global config (should be none once everything is per folder). */
  globalLogins: () => invoke<ForgeAccounts[]>("global_logins"),
  globalLogout: (forge: Forge, host: string) => invoke<void>("global_logout", { forge, host }),
  wrapperStatus: () => invoke<WrapperStatus>("wrapper_status"),
  wrapperMissing: () => invoke<string[]>("wrapper_missing"),
  wrapperInstall: (shellFiles = false) => invoke<WrapperChange>("wrapper_install", { shellFiles }),
  wrapperRemove: () => invoke<WrapperChange>("wrapper_remove"),
  uninstallPlan: () => invoke<UninstallPlan>("uninstall_plan"),
  uninstallAll: () => invoke<UninstallReport>("uninstall_all"),
  /** A newer hanko, if there is one. Asks at most once a day. */
  updateHint: () => invoke<Update | null>("update_hint"),
  quitApp: () => invoke<void>("quit_app"),
  pickFolder: (start?: string) => invoke<string | null>("pick_folder", { start: start || null }),
};

export const errorText = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : String(e));
