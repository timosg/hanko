---
title: Using the app
description: Set up, check and change folders without terminal commands.
sidebar:
  order: 1
---

`hanko app` opens the app in its own window. Every folder has a card. Below the cards is what applies everywhere else.

If a newer hanko is available, a note at the top says so. Run `hanko upgrade` in the terminal, then open the app again.

## One card per folder

A card shows the name, email, SSH key and glab/gh sign-in of a folder. If the sign-in is missing, click **Sign in** right on the card.

## Folder details

Click a folder to see everything about it:

- **Status**, with actions to activate the folder, create a key, copy the public key, sign in, switch the
  glab/gh account and run the checks.
- **Settings**: name, email, folder, key, GitLab or GitHub. In an active folder, changes apply as soon as you save.
- **Technical details**, collapsed: the exact rule and the identity file.

## New folder

**New folder** takes you through four steps: folder, identity, SSH key and sign-in. Type the folder's path or pick it in the
Finder with **Choose…**. For the key and the sign-in, you can reuse ones you already have.
Then **Set up** does everything at once. If a step fails, you see which one. Nothing is left half-finished: you go back to the form and try
again. Only a failed sign-in keeps the folder, and you can repeat it there.

## Everywhere else

**Everywhere else** shows what applies outside your folders:

- your **default identity** (`[user]` in `~/.gitconfig`), which you can change right there
- any remaining **global glab/gh sign-ins**, which you can remove so that nothing is signed in outside your folders

## Folders you set up yourself

Rules that were already in `~/.gitconfig` appear as normal cards marked *set up by you*. The first time you click **Edit**, the app asks
before it adopts the rule. See [Adopt existing rules](../../concepts/existing-rules/).

## Technical details

**~/.gitconfig** at the top right opens the technical details: every `include` and `includeIf` rule in `~/.gitconfig` and the state of the
glab/gh wrappers. This is also where you find **Remove hanko completely**.
