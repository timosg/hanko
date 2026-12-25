---
title: SSH keys
description: A separate key for each folder, created and checked by hanko.
sidebar:
  order: 2
---

Every folder can have its own SSH key. hanko adds it to the identity file:

```ini
[core]
	sshCommand = ssh -i ~/.ssh/id_ed25519_work -o IdentitiesOnly=yes
```

With `IdentitiesOnly=yes`, ssh offers only this key instead of trying every key in the agent. That way you do not end up on your work
server with your private account.

## New keys

- hanko creates **ed25519** keys in `~/.ssh/id_ed25519_<short name>`.
- **hanko never overwrites an existing key.**
- New keys have **no passphrase**, because hanko could not pass one to `ssh-keygen` safely. Anyone who copies the file can use it to
  sign in. The terminal and the app therefore show you how to set a passphrase and store it in the keychain:

```sh
ssh-keygen -p -f ~/.ssh/id_ed25519_work
ssh-add --apple-use-keychain ~/.ssh/id_ed25519_work
```

```ini title="~/.ssh/config"
Host *
  UseKeychain yes
  AddKeysToAgent yes
```

## Reuse a key

Use `--ssh-key <path>` with `hanko add`, or pick a key in the app. The app lists the keys in `~/.ssh` and those of your other folders, and
accepts any other path. On a Git server, a key belongs to exactly one account, so a second account on the same server needs its own key.

The path of a key cannot contain spaces, because Git passes it to a shell. The folder itself can.

## How hanko checks the connection

`hanko check` runs `ssh -T git@<host>` with the folder's key, using `BatchMode=yes` and `StrictHostKeyChecking=yes`:

- hanko **does not trust any server on first contact** and writes nothing to `~/.ssh/known_hosts`.
- For **github.com** and **gitlab.com**, hanko includes the published ed25519 host keys.
- Other servers must already be in `~/.ssh/known_hosts`. If one is missing, hanko explains how to verify and confirm its fingerprint.

## Adopted rules with their own sshCommand

If your own rule already has a `core.sshCommand` with extra options such as `-o ProxyJump=…`, changing the key replaces only the path and
keeps the other options. hanko cannot safely rewrite relative key paths or paths with quotes or variables such as `$HOME`. It shows such
rules with a note but does not adopt them.
