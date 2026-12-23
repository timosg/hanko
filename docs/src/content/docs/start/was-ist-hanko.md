---
title: Was ist hanko?
description: Git-Identität pro Ordner, als Befehl im Terminal, mit Oberfläche im eigenen Fenster.
sidebar:
  order: 1
---

Ein *Hanko* (判子) ist ein japanischer Namensstempel. **hanko** stempelt Git-Ordner: In `~/code/firma` committest du als
`du@firma.de`, pushst mit dem Firmen-Schlüssel und `glab` ist beim Firmen-GitLab angemeldet. In `~/code/oss` gilt deine private
Adresse mit deinem GitHub-Token. Umschalten musst du nichts.

## Was hanko pro Ordner festlegt

| | Wie | Wo |
|---|---|---|
| **Name und E-Mail** | `includeIf "gitdir:<ordner>/"` | `~/.gitconfig` → `~/.gitconfig-<profil>` |
| **SSH-Schlüssel** | `core.sshCommand = ssh -i <key> -o IdentitiesOnly=yes` | in derselben Identitätsdatei |
| **glab / gh-Anmeldung** | eigener Config-Ordner, Token im Schlüsselbund | `~/Library/Application Support/io.github.timosg.hanko/cli/` |

Das ist alles normale Git- und Shell-Konfiguration. hanko läuft nicht im Hintergrund.

## CLI und Oberfläche

`hanko` ist ein einzelnes Programm für das Terminal. `hanko app` öffnet dazu ein Fenster. Beide teilen sich dieselben Daten.

## Was hanko nicht tut

- Es ändert `~/.gitconfig` nur zwischen seinen Markierungen, bis auf [zwei ausdrückliche Aktionen](../../konzepte/gitconfig/#außerhalb-des-blocks).
- Es schreibt keine Tokens in Dateien, nur in den macOS-Schlüsselbund.
- Es überschreibt keine SSH-Schlüssel und löscht weder Schlüssel noch Sicherungen.
