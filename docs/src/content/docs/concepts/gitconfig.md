---
title: What is in ~/.gitconfig
description: includeIf rules, identity files and backups.
sidebar:
  order: 1
---

hanko uses a feature that Git has had since version 2.13: **conditional includes**. A rule `includeIf "gitdir:<folder>/"` includes another
file only when the repo is inside that folder.

## The hanko block

```ini title="~/.gitconfig"
[user]
	name = Mara Lind
	email = mara@example.org
# >>> hanko >>>
[includeIf "gitdir:~/code/work/"]
    path = ~/.gitconfig-work
[includeIf "gitdir:~/code/oss/"]
    path = ~/.gitconfig-oss
# <<< hanko <<<
```

- hanko writes **only between** `# >>> hanko >>>` and `# <<< hanko <<<`. For the rest of the file there are just
  [two exceptions](#outside-the-block).
- If the block is missing, hanko adds it **at the end**, so that it takes precedence over earlier entries.
- For **nested folders**, the inner one comes later and wins. If that would override a rule outside the block,
  [hanko refuses](../existing-rules/#nested-folders).
- If one of the two markers is missing, hanko stops instead of guessing.
- If `~/.gitconfig` is a **symlink**, for example into your dotfiles, hanko writes to its target.

## The identity file

```ini title="~/.gitconfig-work"
# Managed by hanko (profile "work"). Changes here are overwritten.
[user]
	name = "Mara Lind"
	email = "mara@work.example"
[core]
	sshCommand = ssh -i ~/.ssh/id_ed25519_work -o IdentitiesOnly=yes
```

An existing `~/.gitconfig-<short name>` without this header is not hanko's file, and hanko never overwrites it.

## Backups

Before every change, hanko creates `~/.gitconfig.bak-<YYYYMMDD-HHMMSS>`. If nothing changes, it writes nothing and makes no backup.
hanko always writes a temporary file first and then renames it, so even a crash does not leave a half-written file.

## Outside the block

Only two actions change `~/.gitconfig` outside the block. You start both yourself, and both make a backup first:

1. **Setting the default identity** (`hanko global set`) writes `[user]` with `git config --file`.
2. **Adopting a rule of your own** (`hanko adopt`) removes the old section and moves it into the block.
