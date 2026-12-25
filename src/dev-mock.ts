// Browser-only preview (`bun run dev` in a normal browser): fakes the Tauri
// backend with sample data. Never loaded inside the Tauri app or in builds.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { ApplyResult, AuthStatus, FolderLogin, GitOverview, ProfileView, Rule, SetUpError, SetUpResult, SetUpStep } from "@/api";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

let profiles: ProfileView[] = [
  {
    id: "1",
    name: "work",
    directory: "~/Documents/code/work/",
    gitUserName: "Mara Lind",
    gitUserEmail: "mara@example.org",
    sshKeyPath: "~/.ssh/id_ed25519_work",
    forge: "gitlab",
    forgeHost: "git.example.org",
    applied: true,
    profileFile: "~/.gitconfig-work",
  },
  {
    id: "2",
    name: "github",
    directory: "~/Documents/code/github/",
    gitUserName: "Mara Lind",
    gitUserEmail: "mara@users.noreply.github.com",
    sshKeyPath: "~/.ssh/id_ed25519_github",
    forge: "github",
    forgeHost: "github.com",
    applied: false,
    profileFile: "~/.gitconfig-github",
  },
  {
    id: "4",
    name: "corp",
    directory: "~/Documents/code/corp/",
    gitUserName: "Mara Lind",
    gitUserEmail: "M12345@corp.example",
    sshKeyPath: "~/.ssh/id_ed25519_corp",
    forge: "gitlab",
    forgeHost: "gitlab.com",
    configFile: "~/.config/git/corp",
    applied: true,
    profileFile: "~/.config/git/corp",
  },
];

const auth = (forge: "gitlab" | "github", host: string): AuthStatus =>
  forge === "github"
    ? {
        forge,
        host,
        authenticated: true,
        user: "maralind",
        accounts: [
          { login: "maralind", active: true, ok: true, shared: true },
          { login: "max-work", active: false, ok: true, shared: true },
        ],
        lines: ["✓ maralind (active, keyring, git: ssh, scopes: gist, read:org, repo)", "✓ max-work (keyring)"],
      }
    : { forge, host, authenticated: false, user: null, accounts: [], lines: [`x ${host} has not been authenticated with glab`] };

// Per-folder logins (profile id -> status) and what is left in the global config.
const folderAuth: Record<string, AuthStatus> = {};
let globalHosts: AuthStatus[] = [
  { forge: "github", host: "github.com", authenticated: true, user: "maralind", accounts: [{ login: "maralind", active: true, ok: true, shared: true }], lines: [] },
];
let wrapper = { installed: false, shell: false, shellFiles: [] as string[], linkDir: "~/.local/bin", binDir: "~/Library/Application Support/io.github.timosg.hanko/bin" };
const profileAuth = (id: string): AuthStatus => {
  const p = profiles.find((x) => x.id === id)!;
  if (folderAuth[id]) return folderAuth[id];
  // Sample: the GitHub folder is already logged in on its own.
  return p.forge === "github" ? auth("github", p.forgeHost!) : auth("gitlab", p.forgeHost!);
};

const overview = (): GitOverview => ({
  gitconfig: "~/.gitconfig",
  global: { name: "Mara Lind", email: "mara@home.example", sshKey: null, sshCommand: null, signingKey: null },
  rules: [
    {
      condition: "hasconfig:remote.*.url:git@github.com:*/**",
      kind: "hasconfig",
      directory: null,
      path: "~/.config/git/github",
      file: "~/.config/git/github",
      exists: true,
      managed: false,
      line: 8,
      profileId: null,
      identity: { name: "Mara Lind", email: "mara@users.noreply.github.com", sshKey: null, sshCommand: null, signingKey: "~/.ssh/id_github.pub" },
      adoptable: false,
      overriddenBy: null,
      notes: ["Shown only: hanko manages only gitdir rules"],
    },
    ...(profiles.some((p) => p.id === "3") ? [] : [{
      condition: "gitdir:/Users/max/Documents/code/client/",
      kind: "gitdir",
      directory: "~/Documents/code/client/",
      path: "/Users/max/.config/git/client",
      file: "~/.config/git/client",
      exists: true,
      managed: false,
      line: 14,
      profileId: null,
      identity: { name: "Mara Lind", email: "mara@client.example", sshKey: "~/.ssh/id_client", sshCommand: "ssh -i ~/.ssh/id_client", signingKey: null },
      adoptable: true,
      overriddenBy: null,
      notes: [],
    } satisfies Rule]),
    {
      condition: "gitdir:/Users/max/Documents/code/github/",
      kind: "gitdir",
      directory: "~/Documents/code/github/",
      path: "/Users/max/.config/git/github",
      file: "~/.config/git/github",
      exists: true,
      managed: false,
      line: 17,
      profileId: "2",
      identity: { name: "Mara Lind", email: "mara@users.noreply.github.com", sshKey: null, sshCommand: null, signingKey: "~/.ssh/id_github.pub" },
      adoptable: false,
      overriddenBy: null,
      notes: ["Same folder as “github” in hanko. The hanko block comes later and wins", "~/.config/git/github is also included by 1 other rule"],
    },
    ...profiles
      .filter((p) => p.applied)
      .map((p, i) => ({
        condition: `gitdir:${p.directory}`,
        kind: "gitdir" as const,
        directory: p.directory,
        path: p.profileFile,
        file: p.profileFile,
        exists: true,
        managed: true,
        line: 30 + i * 2,
        profileId: p.id,
        identity: { name: p.gitUserName, email: p.gitUserEmail, sshKey: p.sshKeyPath ?? null, sshCommand: null, signingKey: null },
        adoptable: false,
        overriddenBy: null,
        notes: [],
      })),
  ],
});

export function installDevMock() {
  mockWindows("main");
  const call = async (cmd: string, args?: unknown): Promise<any> => {
    const a = (args ?? {}) as Record<string, any>;
    await sleep(250);
    switch (cmd) {
      case "list_profiles":
        return profiles;
      case "save_profile": {
        const p = { ...a.profile, id: a.profile.id || String(Date.now()), applied: false, profileFile: `~/.gitconfig-${a.profile.name}` };
        profiles = [...profiles.filter((x) => x.id !== p.id), p];
        return { ...p, warning: null };
      }
      case "set_up_folder": {
        const step = (s: SetUpStep) => a.onStep.onmessage(s);
        const keyPath = `~/.ssh/id_ed25519_${a.profile.name}`;
        const keyReused: boolean = a.newKey && (await call("ssh_key_exists", { path: keyPath }));
        step("save");
        const { warning, ...folder } = await call("save_profile", { profile: { ...a.profile, sshKeyPath: a.newKey ? keyPath : a.profile.sshKeyPath } });
        const profileId = folder.id;
        if (a.newKey) step("key");
        const publicKey: string | null = a.newKey ? await call("generate_ssh_key") : null;
        step("activate");
        // Test hook for the browser preview: this address cannot be activated.
        if (folder.gitUserEmail === "fail@example.org") {
          await call("delete_profile", { profileId });
          throw { step: "activate", message: `${folder.profileFile} already exists and is not managed by hanko\nPlease rename or delete it.\nThe folder was not set up.` } satisfies SetUpError;
        }
        const applied: ApplyResult = await call("apply_git_config", { profileId });
        let login: FolderLogin | null = null;
        let loginError: string | null = null;
        if (a.source || a.token) {
          step("login");
          try {
            login = await (a.source ? call("auth_login_from", { profileId, source: a.source }) : call("auth_login", { profileId, token: a.token }));
          } catch (e) {
            loginError = String(e);
          }
        }
        return { folder: { ...folder, applied: true }, applied, publicKey, keyReused, login, loginError, warning } satisfies SetUpResult;
      }
      case "delete_profile": {
        const gone = profiles.find((p) => p.id === a.profileId);
        profiles = profiles.filter((p) => p.id !== a.profileId);
        return { restored: !!gone?.configFile && !!gone?.applied, warning: null };
      }
      case "apply_git_config":
        profiles = profiles.map((p) => (p.id === a.profileId ? { ...p, applied: true } : p));
        return { profileFile: "~/.gitconfig-x", backup: "~/.gitconfig.bak-20261217-101500", fileBackup: null };
      case "sync_companions":
        return { assigned: [], released: [], failed: [] };
      case "list_ssh_keys":
        return [
          { path: "~/.ssh/id_ed25519_work", comment: "mara@example.org" },
          { path: "~/.ssh/id_rsa", comment: null },
        ];
      case "ssh_key_exists":
        return ["~/.ssh/id_ed25519_work", "~/.ssh/id_rsa", "~/.ssh/id_ed25519_corp"].includes(a.path);
      case "copy_public_key":
      case "generate_ssh_key":
        return "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExample max@example.org";
      case "auth_status":
        return profileAuth(a.profileId);
      case "auth_logout": {
        const p = profiles.find((x) => x.id === a.profileId)!;
        folderAuth[a.profileId] = { forge: p.forge!, host: p.forgeHost!, authenticated: false, user: null, accounts: [], lines: [] };
        return folderAuth[a.profileId];
      }
      case "reusable_logins":
        await sleep(900);
        return [
          { forge: "github", host: "github.com", user: "maralind", source: { profileId: "2", user: "maralind" }, folder: "github", expires: false },
          { forge: "github", host: "github.com", user: "max-work", source: { profileId: null, user: "max-work" }, folder: null, expires: false },
          { forge: "gitlab", host: "gitlab.com", user: "max", source: { profileId: null, user: "max" }, folder: null, expires: true },
        ];
      case "auth_login_from": {
        await sleep(600);
        const p = profiles.find((x) => x.id === a.profileId)!;
        folderAuth[p.id] = { ...auth(p.forge!, p.forgeHost!), authenticated: true, user: a.source.user, accounts: [{ login: a.source.user, active: true, ok: true, shared: p.forge === "gitlab" }] };
        return { status: folderAuth[p.id], warning: null, removedGlobal: [] };
      }
      case "global_logins":
        await sleep(300);
        return [
          { forge: "gitlab", cli: "glab", installed: true, error: null, hosts: globalHosts.filter((h) => h.forge === "gitlab") },
          { forge: "github", cli: "gh", installed: true, error: null, hosts: globalHosts.filter((h) => h.forge === "github") },
        ];
      case "global_logout":
        globalHosts = globalHosts.filter((h) => !(h.forge === a.forge && h.host === a.host));
        return null;
      case "uninstall_plan":
        await sleep(300);
        return {
          gitconfigBlock: true,
          restoreRules: [["~/Documents/code/corp/", "~/.config/git/corp"]],
          managedFiles: profiles.filter((p) => !p.configFile).map((p) => p.profileFile),
          shellBlock: wrapper.shellFiles.length > 0,
          wrapper: wrapper.installed,
          logins: profiles.filter((p) => p.forge).map((p) => ({ folder: p.name, cli: p.forge === "github" ? "gh" : "glab", host: p.forgeHost })),
          dataDir: "~/Library/Application Support/io.github.timosg.hanko",
          sshKeys: ["~/.ssh/id_ed25519_github", "~/.ssh/id_ed25519_work"],
        };
      case "uninstall_all": {
        await sleep(800);
        const gone = profiles;
        profiles = [];
        wrapper = { ...wrapper, installed: false, shell: false };
        return {
          done: [
            "Removed the hanko block from ~/.gitconfig",
            "~/Documents/code/corp/ uses your own rule with ~/.config/git/corp again",
            ...gone.filter((p) => !p.configFile).map((p) => `Deleted ${p.profileFile}`),
            "Removed the links in ~/.local/bin",
            "Deleted ~/Library/Application Support/io.github.timosg.hanko",
          ],
          backups: ["~/.gitconfig.bak-20261221-120000"],
          errors: [],
          keptSshKeys: ["~/.ssh/id_ed25519_github", "~/.ssh/id_ed25519_work"],
        };
      }
      case "update_hint":
        return { current: "0.2.0", latest: "0.3.0", available: true, homebrew: true, url: "https://github.com/timosg/hanko/releases/tag/v0.3.0" };
      case "quit_app":
        return null;
      case "wrapper_status":
        return wrapper;
      case "wrapper_missing":
        return [];
      case "wrapper_install":
        wrapper = { ...wrapper, installed: true, shell: true };
        return { status: wrapper, backups: [], missing: [] };
      case "wrapper_remove":
        wrapper = { ...wrapper, installed: false, shell: false };
        return { status: wrapper, backups: [], missing: [] };
      case "auth_login": {
        await sleep(600);
        const p = profiles.find((x) => x.id === a.profileId)!;
        // Test hook for the browser preview: this one token is accepted.
        if (a.token === "ok-token") {
          const removed = globalHosts.filter((h) => h.forge === p.forge && h.host === p.forgeHost);
          globalHosts = globalHosts.filter((h) => !removed.includes(h));
          folderAuth[p.id] = { ...auth(p.forge!, p.forgeHost!), authenticated: true, user: "max", accounts: [{ login: "max", active: true, ok: true, shared: p.forge === "gitlab" }] };
          return { status: folderAuth[p.id], warning: null, removedGlobal: removed.map((h) => `${h.user}@${h.host}`) };
        }
        a.host = p.forgeHost;
      }
        // Same shape as glab.rs rejection_message: title, explanation, details.
        throw `${a.host} refuses the token: the permission “User: Read” is missing
GitLab says that this token does not have “User: Read”. glab needs the permission to read your user name. Nothing was saved or changed.

Please check on ${a.host} under access tokens:
• Does the token list “User: Read”, for your user account and not only for a group or project?
• Is it really this token? Permissions cannot be changed after a token is created.
• If it still does not work, use a classic (legacy) token with api and write_repository.

--- Details ---
glab auth login:
WARNING: Could not look up the username for this token: GET https://${a.host}/api/v4/user: 403 {error: insufficient_granular_scope}, {error_description: Access denied: This operation requires a fine-grained personal access token with the following user permissions: [User: Read].}
✓ Stored your credentials in the operating system keyring.

glab auth status:
x ${a.host}: API call failed: 403`;
      case "git_overview":
        return overview();
      case "adopt_rule": {
        const p: ProfileView = {
          id: "3",
          name: "client",
          directory: "~/Documents/code/client/",
          gitUserName: "Mara Lind",
          gitUserEmail: "mara@client.example",
          sshKeyPath: "~/.ssh/id_client",
          configFile: "~/.config/git/client",
          applied: true,
          profileFile: "~/.config/git/client",
        };
        profiles = [...profiles, p];
        return { profile: p, backup: "~/.gitconfig.bak-20261217-101500" };
      }
      case "set_global_identity":
        return "~/.gitconfig.bak-20261217-101500";
      case "open_token_page":
        return null;
      case "run_checks":
        await sleep(900);
        return {
          overall: "fail",
          testRepo: "/Users/max/Documents/code/work/example-app",
          checks: [
            { id: "email", label: "Git email", level: "ok", message: "mara@example.org ✓" },
            { id: "ssh", label: "SSH connection", level: "ok", message: "Welcome to GitLab, @max!" },
            { id: "cli", label: "glab sign-in", level: "fail", message: "x git.example.org has not been authenticated with glab" },
          ],
        };
    }
    throw `unmocked command ${cmd}`;
  };
  mockIPC(call);
}
