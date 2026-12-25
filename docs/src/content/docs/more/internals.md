---
title: Internals
description: What hanko writes, runs and stores, in detail.
sidebar:
  order: 4
---

This page is for anyone who works on the code or wants to know exactly what happens. You do not need it to use hanko.

In the code, a folder you set up is called a `Profile`. That is where names such as `profiles.json` and `<profile id>` come from.

## Files and what they do

| File | Contents |
|---|---|
| `crates/hanko-core/src/hanko.rs` | `Hanko`: every operation of the command and the app (save, activate, remove, adopt, sign in, check, wrappers, uninstall). Writes run under a lock on `<data folder>/.lock`, so the two never write at the same time. |
| `crates/hanko-core/src/profiles.rs` | Data model, validation, `profiles.json` |
| `crates/hanko-core/src/gitconfig.rs` | Identity file and marked block, adopting rules, default identity, backups |
| `crates/hanko-core/src/native.rs` | Reads `~/.gitconfig`: rules inside and outside the block, identities in the included files |
| `crates/hanko-core/src/forge.rs` | Shared model (`Forge`, `AuthStatus`, …), dispatch, token handling |
| `crates/hanko-core/src/glab.rs` | glab status, login and logout |
| `crates/hanko-core/src/reuse.rs` | Reusing the sign-in of another folder or the global one |
| `crates/hanko-core/src/setup.rs` | Setting up a new folder: order of the steps, reuse of the key, undoing. `hanko add` and the app both use it |
| `crates/hanko-core/src/gh.rs` | gh status (JSON), login, logout and switch |
| `crates/hanko-core/src/cliscope.rs` | glab/gh per folder: config folders, `folders.tsv`, wrappers, links in `~/.local/bin` |
| `crates/hanko-core/src/ssh.rs` | Lists and creates keys, copies the public key (`pbcopy`) |
| `crates/hanko-core/src/checks.rs` | `hanko check` |
| `crates/hanko-core/src/companions.rs` | `hanko link`/`unlink` and the automatic assignment of mate companions |
| `crates/hanko-core/src/instance.rs` | One window per data folder: the lock `app.lock`; a second start brings the window to the front through `app.sock` |
| `crates/hanko-core/src/uninstall.rs` | Preview and removal for `hanko uninstall` |
| `crates/hanko-core/src/update.rs` | Looks for a newer version (remembered in `update.json`) and upgrades through Homebrew |
| `crates/hanko-core/src/paths.rs` | `~` expansion, finding programs (`/opt/homebrew/bin`, …) |
| `crates/hanko-cli/src/lib.rs` | The `hanko` command (clap), with text or `--json` output |
| `src-tauri/src/main.rs` | The `hanko` that ships: the command, with the window behind `hanko app` |
| `src-tauri/src/lib.rs` | Tauri commands, each a call to `Hanko` (`list_profiles`, `save_profile`, `set_up_folder`, `delete_profile`, `apply_git_config`, `auth_status`, `auth_login`, `auth_logout`, `run_checks`, `git_overview`, `adopt_rule`, `set_global_identity`, `global_logins`, `global_logout`, `wrapper_*`, `uninstall_*`, `update_hint`, plus `list_ssh_keys`, `generate_ssh_key`, `copy_public_key`, `open_token_page`). For the `auth_*` commands, the folder's `forge` decides between GitLab and GitHub. |
| `src/` | React interface: shadcn/ui (Base UI, Nova preset), Tailwind v4, Geist and Geist Mono, motion for animations |
| `src/App.tsx` | Frame: fixed header, main screen, sheets |
| `src/NewFolder.tsx` | Guided setup of a new folder, with progress for each step |
| `src/FoundDetail.tsx` | A folder you set up yourself: its current state, and adopting it |
| `src/ProfileDetail.tsx` | A folder's details: status with actions, settings, technical details |
| `src/pages/` | Folders (main screen) and technical details (`~/.gitconfig` rules) |
| `src/components/wrapper-setup.tsx` | Sets up and removes the glab/gh wrappers |
| `src/components/token-form.tsx` | Token input: the value stays in the field and is cleared on submit |
| `src/dev-mock.ts` | Sample data for the browser preview, not in the production bundle |
| `scripts/` | `package.sh` builds and packs a release, `licenses.ts` collects the licenses of the bundled packages, `formula.sh` writes the Homebrew formula, `bump.sh` sets the version, `changelog.sh` prints the notes of a version, `try.sh` tries the current code |

## Data model

Folders are stored in `~/Library/Application Support/io.github.timosg.hanko/profiles.json`, without tokens or other secrets.
The file has a version, so that a later hanko can change its format safely:

```json
{ "version": 2, "folders": [ … ] }
```

If the version is newer than hanko knows, hanko changes nothing and asks you to update. Up to 0.4, the file was a bare list. hanko still
reads that and writes the new format with the next change. hanko 0.4 and older cannot read the new format: they stop with an error.

```ts
// one entry of "folders"
type Profile = {
  id: string; name: string; directory: string;
  gitUserName: string; gitUserEmail: string;
  sshKeyPath?: string;
  forge?: "gitlab" | "github";
  forgeHost?: string;   // on GitHub, defaults to github.com
  configFile?: string;  // adopted file; otherwise ~/.gitconfig-<name>
  linked?: string[];    // more folders, through `hanko link` or automatic (mate companions)
};
```

Profiles in the old format with `gitlabHost` are converted when they are loaded (`forge: "gitlab"`).

hanko used to be called git-identity-manager. It still recognizes the marker `# >>> git-identity-manager >>>` and the header
`# Managed by git-identity-manager`, and replaces them the next time it writes the file. It does not write just to replace them.

## Writing to ~/.gitconfig

[What is in ~/.gitconfig](../../concepts/gitconfig/) and [Adopt existing rules](../../concepts/existing-rules/) cover the basics. In addition:

- When you save an active folder, hanko rewrites its identity file and the block. When you remove the folder, both entries go away.
- Every [additional folder](../../concepts/worktrees-companions/) gets its own rule in the block, with the same identity file.
  `companions.json` records which assignments hanko made itself. Only those are checked again when the active folders change.

## What `hanko check` tests

The test repo is the folder itself or its first subfolder with a `.git`, main repos before worktrees. These run there:

- `git config user.email`
- `ssh -T git@<host>` with the folder's key (`BatchMode`, `StrictHostKeyChecking=yes`)
- `glab auth status` or `gh auth status`

## glab (tested with 1.135)

- hanko runs `glab auth login --hostname <host> --git-protocol ssh --stdin`. glab uses the keychain by default and has no `--use-keyring`
  option. It would store plain text only with `--insecure-storage`.
- Given an invalid token, glab exits with code 0 and saves it anyway. hanko therefore [checks every token first](../security/#token-check).
  After signing in, it also makes sure that the token is not in the glab config as plain text.
- On the first sign-in, glab makes that server the default as long as nothing is stored for gitlab.com.

## gh (tested with 2.107)

- gh stores tokens in the keychain per server and account, plus the active account's token once more per server. All configurations read
  that second entry, so hanko does not use it for folders.
- Instead, every GitHub folder has its own entry (service `hanko-gh`, account = profile ID), written through `security -i`. The wrapper and
  the app pass it on as `GH_TOKEN`, or for GitHub Enterprise Server as `GH_ENTERPRISE_TOKEN` with `GH_HOST`.
- Only earlier versions used `gh auth login`. hanko cleans up those sign-ins when you sign in to the folder again.
- `gh auth logout` revokes the token of a browser sign-in on the server. If a folder uses the same token, hanko adds `--no-revoke`.
- Classic tokens need `repo` and `read:org`.
- hanko reads the status as JSON: `gh auth status --hostname <host> --json hosts`.
- For its own calls, hanko removes variables such as `GH_TOKEN` and `GITLAB_TOKEN` from your environment. They would distort the status.

## Wrappers and sign-ins

- A config folder is created only when you sign in. hanko does not ask glab or gh about folders without a sign-in.
- Outside your folders, the wrappers point to the empty config folder `cli/none`.
- In worktrees, they find the main repo with `git rev-parse --absolute-git-dir`. If it is not in any folder, the current path counts.
- After setup, hanko starts `zsh -lic`, `zsh -lc` and `bash -lc` and reports where another `gh` comes first.
- When you sign out, hanko deletes a keychain entry only if no other configuration uses it. Otherwise only this one configuration forgets the
  server. `cliscope::release` decides that.
- If a sign-in cannot be deleted when you remove or change a folder, hanko shows a warning. A GitHub folder whose token cannot be deleted
  keeps its server, because the keychain entry does not record which server the token is for.

## The app

- The webview can only call hanko's own commands and move the window (`core:window:allow-start-dragging`). This is set in `build.rs`
  (`AppManifest::commands`) and `capabilities/default.json`.
- The Content Security Policy allows `'unsafe-inline'` for `style-src`, because sonner, motion and Base UI insert `<style>` elements at
  runtime. The app loads no external content, and React escapes all values.
