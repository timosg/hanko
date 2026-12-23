---
title: Was ist hanko?
description: hanko gibt jedem Ordner seine eigene Git-Identität, im Terminal oder in der App.
sidebar:
  order: 1
---

hanko legt pro Ordner fest, wer du dort bist. In `~/code/firma` committest du als `du@firma.de`, pushst mit dem Schlüssel der Firma,
und `glab` ist am GitLab der Firma angemeldet. In `~/code/oss` gelten deine private Adresse und dein GitHub-Token. Du wechselst nur den
Ordner, umschalten musst du nichts.

Der Name kommt vom *Hanko* (判子), dem japanischen Namensstempel, den man dort setzt, wo andere unterschreiben.

## Was hanko pro Ordner festlegt

| | Womit | Wo es steht |
|---|---|---|
| **Name und E-Mail** | `includeIf "gitdir:<ordner>/"` | `~/.gitconfig` → `~/.gitconfig-<kurzname>` |
| **SSH-Schlüssel** | `core.sshCommand = ssh -i <key> -o IdentitiesOnly=yes` | in derselben Identitätsdatei |
| **glab/gh-Anmeldung** | eigener Config-Ordner, Token im Schlüsselbund | `~/Library/Application Support/io.github.timosg.hanko/cli/` |

Das ist normale Git- und Shell-Konfiguration. hanko läuft nicht im Hintergrund.

## Terminal und App

Alles geht im Terminal mit `hanko`. Wenn du lieber klickst, öffnet `hanko app` die [App](../../app/oberflaeche/) in einem Fenster. Beide zeigen immer
denselben Stand: Was du im Terminal einrichtest, siehst du auch in der App.

## Was hanko nicht tut

- Es ändert `~/.gitconfig` nur in seinem eigenen Block. Ausnahmen sind [zwei Aktionen, die du selbst auslöst](../../konzepte/gitconfig/#außerhalb-des-blocks).
- Es schreibt keine Tokens in Dateien, nur in den macOS-Schlüsselbund.
- Es überschreibt keine SSH-Schlüssel und löscht weder Schlüssel noch Sicherungen.
