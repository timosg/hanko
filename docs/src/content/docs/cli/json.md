---
title: Scripts and JSON
description: Use hanko from scripts and other programs.
sidebar:
  order: 2
---

With `--json`, every command prints JSON, for example for shell prompts, scripts or editor extensions.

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

`hanko status --json` returns `folders` (each with `folder` and `auth`), `global` (the default identity), `handmade` (your own rules) and
`shell` (the state of the glab/gh wrappers).

`hanko global --json` returns `identity`, `logins` and `errors`. If `errors` is not empty, glab or gh could not be checked, and there may be
sign-ins that `logins` does not show.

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
