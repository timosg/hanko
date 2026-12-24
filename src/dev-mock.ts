// Browser-only preview (`bun run dev` in a normal browser): fakes the Tauri
// backend with sample data. Never loaded inside the Tauri app or in builds.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { AuthStatus, GitOverview, ProfileView, Rule } from "@/api";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

let profiles: ProfileView[] = [
  {
    id: "1",
    name: "firma",
    directory: "~/Documents/code/firma/",
    gitUserName: "Max Muster",
    gitUserEmail: "max@example.org",
    sshKeyPath: "~/.ssh/id_ed25519_firma",
    forge: "gitlab",
    forgeHost: "git.example.org",
    applied: true,
    profileFile: "~/.gitconfig-firma",
  },
  {
    id: "2",
    name: "github",
    directory: "~/Documents/code/github/",
    gitUserName: "Max Muster",
    gitUserEmail: "max@users.noreply.github.com",
    sshKeyPath: "~/.ssh/id_ed25519_github",
    forge: "github",
    forgeHost: "github.com",
    applied: false,
    profileFile: "~/.gitconfig-github",
  },
  {
    id: "4",
    name: "konzern",
    directory: "~/Documents/code/konzern/",
    gitUserName: "Max Muster",
    gitUserEmail: "M12345@konzern.example",
    sshKeyPath: "~/.ssh/id_ed25519_konzern",
    forge: "gitlab",
    forgeHost: "gitlab.com",
    configFile: "~/.config/git/konzern",
    applied: true,
    profileFile: "~/.config/git/konzern",
  },
];

const auth = (forge: "gitlab" | "github", host: string): AuthStatus =>
  forge === "github"
    ? {
        forge,
        host,
        authenticated: true,
        user: "maxmuster",
        accounts: [
          { login: "maxmuster", active: true, ok: true, shared: true },
          { login: "max-work", active: false, ok: true, shared: true },
        ],
        lines: ["✓ maxmuster (aktiv, keyring, git: ssh, Scopes: gist, read:org, repo)", "✓ max-work (keyring)"],
      }
    : { forge, host, authenticated: false, user: null, accounts: [], lines: [`x ${host} has not been authenticated with glab`] };

// Per-folder logins (profile id -> status) and what is left in the global config.
const folderAuth: Record<string, AuthStatus> = {};
let globalHosts: AuthStatus[] = [
  { forge: "github", host: "github.com", authenticated: true, user: "maxmuster", accounts: [{ login: "maxmuster", active: true, ok: true, shared: true }], lines: [] },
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
  global: { name: "Max Muster", email: "max@privat.example", sshKey: null, sshCommand: null, signingKey: null },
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
      identity: { name: "Max Muster", email: "max@users.noreply.github.com", sshKey: null, sshCommand: null, signingKey: "~/.ssh/id_github.pub" },
      adoptable: false,
      overriddenBy: null,
      notes: ["Wird nur angezeigt: die App verwaltet nur gitdir-Regeln"],
    },
    ...(profiles.some((p) => p.id === "3") ? [] : [{
      condition: "gitdir:/Users/max/Documents/code/kunde/",
      kind: "gitdir",
      directory: "~/Documents/code/kunde/",
      path: "/Users/max/.config/git/kunde",
      file: "~/.config/git/kunde",
      exists: true,
      managed: false,
      line: 14,
      profileId: null,
      identity: { name: "Max Muster", email: "max@kunde.example", sshKey: "~/.ssh/id_kunde", sshCommand: "ssh -i ~/.ssh/id_kunde", signingKey: null },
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
      identity: { name: "Max Muster", email: "max@users.noreply.github.com", sshKey: null, sshCommand: null, signingKey: "~/.ssh/id_github.pub" },
      adoptable: false,
      overriddenBy: null,
      notes: ["Gleicher Ordner wie Profil „github“; der App-Block steht weiter unten und gewinnt", "~/.config/git/github wird auch von 1 weiteren Regel(n) eingebunden"],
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
  mockIPC(async (cmd, args) => {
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
      case "delete_profile": {
        const gone = profiles.find((p) => p.id === a.profileId);
        profiles = profiles.filter((p) => p.id !== a.profileId);
        return { restored: !!gone?.configFile && !!gone?.applied, warning: null };
      }
      case "apply_git_config":
        profiles = profiles.map((p) => (p.id === a.profileId ? { ...p, applied: true } : p));
        return { profileFile: "~/.gitconfig-x", backup: "~/.gitconfig.bak-20261217-101500" };
      case "sync_companions":
        return { assigned: [], released: [], failed: [] };
      case "list_ssh_keys":
        return [
          { path: "~/.ssh/id_ed25519_firma", comment: "max@example.org" },
          { path: "~/.ssh/id_rsa", comment: null },
        ];
      case "ssh_key_exists":
        return ["~/.ssh/id_ed25519_firma", "~/.ssh/id_rsa", "~/.ssh/id_ed25519_konzern"].includes(a.path);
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
          { forge: "github", host: "github.com", user: "maxmuster", source: { profileId: "2", user: "maxmuster" }, folder: "github", expires: false },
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
          restoreRules: [["~/Documents/code/konzern/", "~/.config/git/konzern"]],
          managedFiles: profiles.filter((p) => !p.configFile).map((p) => p.profileFile),
          shellBlock: wrapper.shellFiles.length > 0,
          wrapper: wrapper.installed,
          logins: profiles.filter((p) => p.forge).map((p) => ({ folder: p.name, cli: p.forge === "github" ? "gh" : "glab", host: p.forgeHost })),
          dataDir: "~/Library/Application Support/io.github.timosg.hanko",
          sshKeys: ["~/.ssh/id_ed25519_github", "~/.ssh/id_ed25519_firma"],
        };
      case "uninstall_all": {
        await sleep(800);
        const gone = profiles;
        profiles = [];
        wrapper = { ...wrapper, installed: false, shell: false };
        return {
          done: [
            "hanko-Block aus ~/.gitconfig entfernt",
            "~/Documents/code/konzern/ nutzt wieder deine eigene Regel mit ~/.config/git/konzern",
            ...gone.filter((p) => !p.configFile).map((p) => `${p.profileFile} gelöscht`),
            "Links in ~/.local/bin entfernt",
            "~/Library/Application Support/io.github.timosg.hanko gelöscht",
          ],
          backups: ["~/.gitconfig.bak-20261221-120000"],
          errors: [],
          keptSshKeys: ["~/.ssh/id_ed25519_github", "~/.ssh/id_ed25519_firma"],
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
        throw `${a.host} lehnt das Token ab: Berechtigung „User: Read“ fehlt
GitLab meldet, dass dieses Token „User: Read“ nicht hat. glab braucht die Berechtigung, um deinen Benutzernamen zu lesen. hanko hat das Token wieder aus dem Schlüsselbund entfernt.

Bitte auf ${a.host} unter Zugriffstokens prüfen:
• Ist „User: Read“ beim Token eingetragen, und zwar für dein Benutzerkonto, nicht nur für eine Gruppe oder ein Projekt?
• Ist es wirklich dieses Token? Berechtigungen lassen sich nach dem Erstellen nicht mehr ändern.
• Klappt es weiterhin nicht: ein klassisches Token (Legacy) mit api und write_repository verwenden.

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
          name: "kunde",
          directory: "~/Documents/code/kunde/",
          gitUserName: "Max Muster",
          gitUserEmail: "max@kunde.example",
          sshKeyPath: "~/.ssh/id_kunde",
          configFile: "~/.config/git/kunde",
          applied: true,
          profileFile: "~/.config/git/kunde",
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
          testRepo: "/Users/max/Documents/code/firma/beispiel-app",
          checks: [
            { id: "email", label: "Git-E-Mail", level: "ok", message: "max@example.org ✓" },
            { id: "ssh", label: "SSH-Verbindung", level: "ok", message: "Welcome to GitLab, @max!" },
            { id: "cli", label: "glab-Login", level: "fail", message: "x git.example.org has not been authenticated with glab" },
          ],
        };
    }
    throw `unmocked command ${cmd}`;
  });
}
