---
title: Adopt existing rules
description: What hanko does with includeIf rules you wrote yourself.
sidebar:
  order: 4
---

If you already have `includeIf` rules in `~/.gitconfig`, hanko shows them as normal folders. The app marks them *von dir eingerichtet*
(set up by you). hanko does not change them until you adopt them.

```sh
hanko rules                 # all rules, including your own
hanko adopt ~/code/client   # adopt a rule of your own
```

In the app, click **Bearbeiten** (Edit). The first time, the app asks before it adopts the rule.

## What happens when you adopt a rule

1. hanko makes a backup of `~/.gitconfig`.
2. It removes the section with `git config --remove-section` and writes the rule into the hanko block.
3. The included file (for example `~/.config/git/client`) **stays where it is** and becomes the folder's identity file.

If a step fails, hanko restores the backup.

## What hanko changes in the file afterwards

Only `user.name`, `user.email` and `core.sshCommand`, each with `git config --file`. Everything else stays, such as `signingkey` or a
`[gpg]` section. hanko creates `<file>.bak-<timestamp>` before every change.

If you later remove the folder from hanko, your own rule returns to your part of `~/.gitconfig`. The file stays.

## Nested folders

Git uses the **last** matching rule. If you have your own rules for `~/code/` and `~/code/client/`, adopt the inner folder first, then the
outer one. The other way round, the hanko block would override your rule for `~/code/client/`. hanko refuses to do that, changes nothing
and names the folder you need to adopt first. The same applies when you use `hanko add` for a folder that contains one of your own rules.

## What you can adopt

- Only `gitdir:` rules for a fixed folder, without wildcards such as `*` or `**`.
- A key in `core.sshCommand` must be an absolute path or start with `~/`, without quotes or variables.

hanko lists all other rules but leaves them unchanged. In the app, you find them under **Technische Details** (Technical details).
