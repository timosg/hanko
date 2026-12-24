---
title: Remove hanko
description: Undo everything hanko changed.
sidebar:
  order: 2
---

```sh
hanko uninstall
```

In the app, open **Technische Details** (Technical details) and choose **hanko vollständig entfernen** (Remove hanko completely). Both ways
show you first what will happen.

Close the app before you run the command. If it is still open, the command stops without changing anything.

## What happens

1. **Adopted folders** get your original rule back.
2. The **hanko block** in `~/.gitconfig` and hanko's `~/.gitconfig-<short name>` files are removed, starting with the block and a backup.
   If that first step fails, nothing else happens.
3. hanko signs out of **glab and gh** in all folders.
4. The links in `~/.local/bin`, the wrappers and hanko's blocks in your shell files are removed.
5. Finally, `~/Library/Application Support/io.github.timosg.hanko/` is deleted.

hanko deletes that data folder only if it clearly belongs to hanko: it is not a symlink, not `$HOME` or a folder above it, and contains
only hanko's own entries (`profiles.json`, `folders.tsv`, `companions.json`, `update.json`, `known_hosts`, `.lock`, `app.lock`, `app.sock`, `bin/`,
`cli/`). Otherwise hanko stops before changing anything, for example if `HANKO_DATA_DIR` is set incorrectly.

## What stays

- **SSH keys**, because you may already have added them to GitLab or GitHub.
- **All backups** (`~/.gitconfig.bak-…`, `~/.zshrc.bak-…`).

Then delete the program itself, depending on how you installed it:

```sh
brew uninstall hanko              # Homebrew
rm ~/.local/bin/hanko             # from source
cargo uninstall hanko-cli         # command only, with cargo
```
