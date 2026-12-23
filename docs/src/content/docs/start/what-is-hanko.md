---
title: What is hanko?
description: hanko gives every folder its own Git identity, from the terminal or in the app.
sidebar:
  order: 1
---

hanko decides per folder who you are. In `~/code/work` you commit as `you@work.example`, push with your work key, and `glab` is signed
in to your GitLab at work. In `~/code/oss`, your private address and your GitHub token apply. You just change folders, there is nothing
to switch.

A *hanko* (判子) is the Japanese name seal people use where others would sign.

## What hanko sets per folder

| | How | Where |
|---|---|---|
| **Name and email** | `includeIf "gitdir:<folder>/"` | `~/.gitconfig` → `~/.gitconfig-<short name>` |
| **SSH key** | `core.sshCommand = ssh -i <key> -o IdentitiesOnly=yes` | in the same identity file |
| **glab/gh sign-in** | its own config folder, token in the keychain | `~/Library/Application Support/io.github.timosg.hanko/cli/` |

This is standard Git and shell configuration. hanko does not run in the background.

## Terminal and app

You can do everything in the terminal with `hanko`. If you prefer clicking, `hanko app` opens the [app](../../app/using-the-app/) in a
window. Both always show the same state: what you set up in the terminal also appears in the app.

:::note
The app and the command output are currently in German. These pages give the German label with a translation wherever you need it.
:::

## What hanko does not do

- It changes `~/.gitconfig` only inside its own block. The exceptions are [two actions you start yourself](../../concepts/gitconfig/#outside-the-block).
- It never writes tokens to files, only to the macOS keychain.
- It never overwrites SSH keys, and it deletes neither keys nor backups.
