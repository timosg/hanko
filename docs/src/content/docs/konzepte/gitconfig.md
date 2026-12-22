---
title: Was in ~/.gitconfig steht
description: includeIf-Regeln, Identitätsdateien, Backups.
sidebar:
  order: 1
---

hanko nutzt eine Git-Funktion, die es seit Git 2.13 gibt: **bedingte Includes**. Eine Regel `includeIf "gitdir:<ordner>/"` bindet
eine weitere Datei nur ein, wenn das Repo in diesem Ordner liegt.

## Der hanko-Block

```ini title="~/.gitconfig"
[user]
	name = Mara Lind
	email = mara@example.org
# >>> hanko >>>
[includeIf "gitdir:~/code/firma/"]
    path = ~/.gitconfig-firma
[includeIf "gitdir:~/code/oss/"]
    path = ~/.gitconfig-oss
# <<< hanko <<<
```

- hanko schreibt **nur zwischen** `# >>> hanko >>>` und `# <<< hanko <<<`. Den Rest der Datei fasst es nicht an.
- Fehlt der Block, hängt hanko ihn **ans Ende** an. So hat er Vorrang vor früheren Einträgen.
- Bei **verschachtelten Ordnern** steht der spezifischere später und gewinnt. Würde eine Regel außerhalb des
  Blocks dadurch überstimmt, [lehnt hanko ab](../bestehende-regeln/#verschachtelte-ordner).
- Fehlt eine Endmarkierung oder sind die Markierungen unausgeglichen, bricht hanko ab, statt zu raten.
- Ist `~/.gitconfig` ein **Symlink** (z. B. aus deinen Dotfiles), schreibt hanko ins Ziel.

## Die Identitätsdatei

```ini title="~/.gitconfig-firma"
# Managed by hanko (profile "firma"). Changes here are overwritten.
[user]
	name = "Mara Lind"
	email = "mara@firma.example"
[core]
	sshCommand = ssh -i ~/.ssh/id_ed25519_firma -o IdentitiesOnly=yes
```

Eine vorhandene `~/.gitconfig-<profil>` ohne diese Kopfzeile stammt nicht von hanko und wird nie überschrieben.

## Backups

Vor jeder Änderung legt hanko `~/.gitconfig.bak-<YYYYMMDD-HHMMSS>` an. Ändert sich nichts, schreibt es nichts und legt kein Backup an.
Alle Schreibvorgänge sind atomar (temporäre Datei, dann Umbenennen), damit ein Absturz keine halbe Datei hinterlässt.

## Außerhalb des Blocks

Nur zwei ausdrückliche Aktionen ändern `~/.gitconfig` außerhalb des Blocks, beide mit Backup:

1. **Standard-Identität setzen** (`hanko global set`): `[user]` per `git config --file`.
2. **Eine eigene Regel übernehmen** (`hanko adopt`): Die alte Sektion wird entfernt und in den Block verschoben.
