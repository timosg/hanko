---
title: Using the app
description: Set up, check and change folders without terminal commands.
sidebar:
  order: 1
---

`hanko app` opens the app in its own window. Your folders are at the top, one row each. Below them is what applies everywhere else.

The app is currently in German, so this page shows its labels with a translation.

If a newer hanko is available, a note at the top says so. Run `hanko upgrade` in the terminal, then open the app again.

## One row per folder

**Git** on the left shows name, email and SSH key. **CLI** on the right shows the glab/gh sign-in. If something is missing, fix it right
in the row, for example with **Anmelden** (Sign in).

## Folder details

Click a folder to see everything about it:

- **Status**, with actions to activate the folder, create a key, copy the public key, sign in, switch the
  glab/gh account and run the checks.
- **Einstellungen** (Settings): name, email, folder, key, GitLab or GitHub. In an active folder, changes apply as soon as you save.
- **Technische Details** (Technical details), collapsed: the exact rule and the identity file.

## New folder

**Neuer Ordner** (New folder) takes you through four steps: folder, identity, SSH key and token. Type the folder's path or pick it in the
Finder with **Wählen…** (Choose…). For the key and the sign-in, you can reuse ones you already have.
Then one click sets everything up. If a step fails, you see which one.

## All other folders

**Alle anderen Ordner** (All other folders) shows what applies outside your folders:

- your **default identity** (`[user]` in `~/.gitconfig`), which you can change right there
- any remaining **global glab/gh sign-ins**, which you can remove so that nothing is signed in outside your folders

## Folders you set up yourself

Rules that were already in `~/.gitconfig` appear as normal rows marked *von dir eingerichtet* (set up by you). The first time you click
**Bearbeiten** (Edit), the app asks before it adopts the rule. See [Adopt existing rules](../../concepts/existing-rules/).

## Technical details

**Technische Details** lists every `include` and `includeIf` rule in `~/.gitconfig` and the state of the glab/gh wrappers. This is also
where you find **hanko vollständig entfernen** (Remove hanko completely).
