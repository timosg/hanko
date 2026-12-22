---
title: SSH-Schlüssel
description: Ein Schlüssel pro Ordner, sicher erzeugt, ehrlich geprüft.
sidebar:
  order: 2
---

Jeder Ordner kann seinen eigenen SSH-Schlüssel haben. hanko trägt ihn in die Identitätsdatei ein:

```ini
[core]
	sshCommand = ssh -i ~/.ssh/id_ed25519_firma -o IdentitiesOnly=yes
```

`IdentitiesOnly=yes` sorgt dafür, dass ssh wirklich nur diesen Schlüssel anbietet und nicht der Reihe nach alle aus dem Agent.
So landest du beim Firmen-GitLab nicht versehentlich mit deinem privaten Konto.

## Neue Schlüssel

- Typ **ed25519**, abgelegt in `~/.ssh/id_ed25519_<kurzname>`.
- **Vorhandene Schlüssel überschreibt hanko nie.**
- Neue Schlüssel haben **keine Passphrase**, weil sich eine Passphrase nicht sicher nicht-interaktiv übergeben lässt. App und CLI zeigen
  danach, wie du eine setzt und im Schlüsselbund ablegst:

```sh
ssh-keygen -p -f ~/.ssh/id_ed25519_firma
ssh-add --apple-use-keychain ~/.ssh/id_ed25519_firma
```

```ini title="~/.ssh/config"
Host *
  UseKeychain yes
  AddKeysToAgent yes
```

## Der SSH-Check

`hanko check` ruft `ssh -T git@<host>` mit dem Schlüssel des Ordners auf, mit `BatchMode=yes` und `StrictHostKeyChecking=yes`:

- Der Check **vertraut keinem Server beim ersten Kontakt** und schreibt nichts in `~/.ssh/known_hosts`.
- Für **github.com** und **gitlab.com** bringt hanko die veröffentlichten ed25519-Host-Keys mit.
- Andere Server müssen schon in `~/.ssh/known_hosts` stehen. Sonst erklärt der Check, wie du den Fingerprint einmal selbst prüfst und bestätigst.

## Übernommene Regeln mit eigenem sshCommand

Hast du in einer eigenen Regel schon ein `core.sshCommand` mit weiteren Optionen (etwa `-o ProxyJump=…`), ersetzt hanko beim Schlüsselwechsel
nur den Pfad und lässt die übrigen Optionen stehen. Schlüsselpfade mit Anführungszeichen, Variablen wie `$HOME` oder relative Pfade kann
hanko nicht sicher umschreiben; solche Regeln zeigt es mit Hinweis an, übernimmt sie aber nicht.
