---
title: Scripts and JSON
description: Use hanko from scripts and other programs.
sidebar:
  order: 2
---

With `--json`, every command except `hanko app` prints one JSON value to stdout, for example for shell prompts, scripts or editor extensions.

```sh
hanko which --json
```

```json
{
  "email": "mara@work.example",
  "folder": "work",
  "inactive": null,
  "name": "Mara Lind",
  "source": "folder",
  "sshKey": null
}
```

```sh
hanko list --json | jq -r '.[] | "\(.name)\t\(.directory)\t\(.gitUserEmail)"'
hanko status --offline --json | jq '.folders[].folder.name, .global.email'
```

`source` is `folder` (a hanko folder), `handmade` (a rule of your own), `repo` (set in the repo itself) or `global`.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Something went wrong, or a check of `hanko check` failed |
| `2` | Wrong usage, for example an unknown option |

## Errors

With `--json`, an error is one line of JSON, the last one on **stderr**:

```json
{"error":{"details":null,"hint":null,"message":"No folder “nope”. Known folders: work"}}
```

- `message` says what went wrong.
- `hint` says what you can do, or is `null`.
- `details` is the answer of the server or tool, or `null`. Treat it as untrusted text.

`hanko check` and `hanko uninstall` print their result to stdout even if they exit with `1`, so you can see what failed.

```sh
if ! out=$(hanko check work --json 2>/dev/null); then
  echo "$out" | jq -r '.checks[] | select(.level == "fail") | .message'
fi
```

## What each command returns

A **folder** has `id`, `name` (the short name), `directory`, `gitUserName`, `gitUserEmail`, `applied` (whether it is active) and
`profileFile` (the identity file). `sshKeyPath`, `forge` (`gitlab` or `github`), `forgeHost`, `configFile` (the identity file of an adopted
folder) and `linked` (more folders with the same identity) are left out if they are not set.

A **sign-in** has `forge`, `host`, `authenticated`, `user`, `accounts` and `lines` (what glab or gh says).

An **identity** has `name`, `email`, `sshKey`, `sshCommand` and `signingKey`, each `null` if not set.

| Command | Result |
|---|---|
| `status` | `folders`, `global` (the default identity), `handmade` (your own rules) and `shell` (state of the wrappers). Each entry of `folders` has `folder`, `auth` (the sign-in, `null` if not set up or not checked) and `authError` (an error as above if the check failed) |
| `list` | A list of folders |
| `which` | `name`, `email`, `sshKey`, `source`, `folder` and `inactive` (a folder here that is not active yet) |
| `add` | `folder`, `applied` (`null` with `--no-activate`), `publicKey` (`null` without `--new-key`, or if the existing key has no `.pub` file), `keyReused`, `login`, `loginError` (an error as above; the folder is set up anyway, and the exit code is `1`) and `warning` |
| `edit`, `link <folder> <path>` | The folder, plus `warning` |
| `activate` | `profileFile`, `backup` and `fileBackup` |
| `remove` | `restored` (your own rule is back) and `warning` |
| `link` | A list of mate companions with `path`, `folder`, `suggested`, `linkedFrom`, `clear`, `registered` and `optedOut` |
| `unlink` | `path` and `folder` |
| `login` | `status` (the sign-in), `removedGlobal` and `warning` |
| `logout` | The sign-in |
| `key` | `folder`, `path` and `publicKey` |
| `check` | `overall`, `testRepo` and `checks`, each with `id` (`email`, `ssh` or `cli`), `label`, `level` (`ok`, `skip`, `warn` or `fail`) and `message` |
| `rules` | `gitconfig`, `global` and `rules` |
| `adopt` | `profile` (the folder) and `backup` |
| `global` | `identity`, `logins` and `errors`. If `errors` is not empty, glab or gh could not be checked, and there may be sign-ins that `logins` does not show |
| `global set` | `backup` |
| `global logout` | `removed` |
| `shell` | `status`, `backups` and `missing` (shells that find another gh first) |
| `upgrade` | `current`, `latest`, `available`, `homebrew`, `url` and `upgraded` |
| `uninstall` | `done`, `errors`, `backups` and `keptSshKeys` |

`remove` and `uninstall` need `--yes` together with `--json`, because there is nobody to ask.

## What stays the same

From version 1.0 on, scripts can rely on this until the next major version:

- Commands, options, exit codes, and the fields listed here keep their name, type and meaning. The same applies to the values listed here.
- New versions can add commands, options, fields and values. Ignore what you do not know.
- Text for people can change at any time: `message`, `hint`, `details`, `label`, `lines`, `warning`, `done`, the notes on rules, and everything
  that hanko prints without `--json`.

## Example: show the identity in your prompt

```sh
# ~/.zshrc
setopt PROMPT_SUBST
# The e-mail may come from a repo's own settings: `%` must not be read as a prompt code.
hanko_prompt() { hanko which --json 2>/dev/null | jq -r '.email // empty | gsub("%"; "%%")'; }
RPROMPT='%F{208}$(hanko_prompt)%f'
```

## Try it safely

hanko follows `HOME` and, if set, `HANKO_DATA_DIR`. That lets you try everything without touching your real configuration:

```sh
export HOME=$(mktemp -d) HANKO_DATA_DIR=/tmp/hanko-test
hanko global set --name "Test" --email test@example.org
hanko add ~/code/x --email a@example.org --name A
cat ~/.gitconfig
```
