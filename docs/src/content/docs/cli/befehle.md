---
title: Befehle
description: Alle hanko-Befehle mit Optionen.
sidebar:
  order: 1
---

Jeder Befehl versteht `--json` für maschinenlesbare Ausgabe und `--help` für die Hilfe. Wo ein `<ordner>` erwartet wird, geht der
Kurzname (`firma`) oder der Pfad.

```sh
hanko                                   # Überblick: alle Ordner mit Identität, SSH-Schlüssel, Anmeldung
hanko which                             # Welche Identität gilt im aktuellen Ordner?
hanko add ~/code/firma --email du@firma.de --new-key --gitlab git.firma.de
hanko login firma                       # Token für glab/gh dieses Ordners
hanko check firma                       # Commits, SSH und Anmeldung wirklich prüfen
hanko edit firma --email neu@firma.de   # ändern; ein aktiver Ordner bleibt aktiv
hanko rules                             # alle Regeln in ~/.gitconfig
hanko adopt ~/code/kunde                # eine von Hand eingerichtete Regel übernehmen
hanko link firma ~/.mate/companions/x   # weiterer Ordner mit derselben Identität und Anmeldung
hanko global set --name "Max Muster" --email max@privat.de
hanko shell install                     # glab/gh pro Ordner im Terminal
hanko app                               # die Oberfläche in einem Fenster öffnen
```

## Überblick

### `hanko` / `hanko status`

Alle Ordner mit Identität, SSH-Schlüssel und Anmeldung. Ohne Unterbefehl ist das der Standard.

| Option | |
|---|---|
| `--offline` | glab/gh nicht nach dem Anmeldestatus fragen (schneller) |

```txt
hanko  Git-Identität pro Ordner

  ● firma   ~/code/firma/
            Mara Lind <mara@firma.example>
            ● ~/.ssh/id_ed25519_firma
            ○ glab · git.firma.example

  Überall sonst: Mara Lind <mara@example.org>
```

### `hanko list` (`ls`)

Alle Ordner, die hanko verwaltet, kurz.

### `hanko which [pfad]`

Welche Identität gilt in diesem Ordner? Ohne Pfad: der aktuelle Ordner. Zeigt auch, ob sie aus einem hanko-Ordner, einer eigenen
Regel, dem Repo selbst oder der Standard-Identität kommt. In einem Repo antwortet Git selbst, sonst zählt die letzte passende Regel.

## Ordner verwalten

### `hanko add <ordner>`

Einen Ordner einrichten und gleich aktivieren.

| Option | |
|---|---|
| `--email <adresse>` | E-Mail in Commits (Pflicht) |
| `--name <name>` | Name in Commits. Standard: deine Standard-Identität |
| `--short <kurzname>` | Kurzname in hanko. Standard: Name des Ordners |
| `--ssh-key <pfad>` | Vorhandenen SSH-Schlüssel nutzen |
| `--new-key` | Neuen Schlüssel erzeugen: `~/.ssh/id_ed25519_<kurzname>` |
| `--gitlab [host]` | glab-Anmeldung für diesen Ordner. Standard: `gitlab.com` |
| `--github [host]` | gh-Anmeldung für diesen Ordner. Standard: `github.com` |
| `--no-activate` | Nur anlegen, die Regel noch nicht in `~/.gitconfig` schreiben |

Schlägt das Aktivieren fehl, entfernt hanko den Ordner wieder, damit du denselben Befehl erneut ausführen kannst. Ein neu erzeugter
Schlüssel bleibt und wird beim nächsten Versuch wiederverwendet.

### `hanko edit <ordner>`

Einen Ordner ändern. Ein aktiver Ordner bleibt aktiv; hanko schreibt Identitätsdatei und Regel neu. Schlägt das fehl, stellt hanko
`~/.gitconfig` und die Identitätsdateien wieder her.

| Option | |
|---|---|
| `--name`, `--email`, `--short` | wie bei `add` |
| `--dir <pfad>` | anderer Ordner |
| `--ssh-key <pfad>` / `--no-ssh-key` | anderer bzw. kein eigener Schlüssel mehr |
| `--gitlab [host]` / `--github [host]` / `--no-login` | Anmeldung ändern oder entfernen |

### `hanko activate <ordner>`

Die Regel eines Ordners in `~/.gitconfig` schreiben (für Ordner, die mit `--no-activate` angelegt wurden).

### `hanko remove <ordner>` (`rm`)

Einen Ordner aus hanko entfernen: Regel und Identitätsdatei verschwinden, glab/gh wird für den Ordner abgemeldet. SSH-Schlüssel bleiben.
Bei einem übernommenen Ordner kommt deine eigene Regel zurück.
`-y`/`--yes` fragt nicht nach.

### `hanko link [<ordner> <pfad>]`

Einem weiteren Ordner dieselbe Identität und Anmeldung geben, egal wo er liegt. Ohne Angaben zeigt der Befehl alle mate-Companions
und ihren Ordner und ändert nichts. Eindeutige Companions ordnet hanko von selbst zu. Gehört
`<pfad>` schon zu einem anderen Ordner, wechselt er. Siehe [Worktrees und Companions](../../konzepte/worktrees-companions/).

### `hanko unlink <pfad>`

Diese Zuordnung aufheben, auch eine automatische. Einen Companion ordnet hanko danach nicht mehr von selbst zu, auch wenn er noch keinen
Ordner hatte. Auf der Festplatte ändert sich nichts.

## Anmeldung und Schlüssel

### `hanko login <ordner>`

glab bzw. gh für genau diesen Ordner anmelden. Das Token wird verdeckt abgefragt. Bevor glab/gh es zu sehen bekommen, fragt hanko den
Server, wem es gehört ([Token-Prüfung](../../mehr/sicherheit/#token-prüfung)).

| Option | |
|---|---|
| `--token-stdin` | Token von stdin lesen, z. B. aus einem Passwortmanager |
| `--open` | vorher die Seite zum Erstellen eines Tokens öffnen |

```sh
op read "op://Firma/GitLab/token" | hanko login firma --token-stdin
```

### `hanko logout <ordner>`

glab/gh dieses Ordners abmelden. Ein Schlüsselbund-Eintrag wird nur gelöscht, wenn keine andere Konfiguration ihn nutzt.

### `hanko key <ordner>`

Public Key des Ordners zeigen. `--generate` erzeugt den Schlüssel am eingetragenen Pfad, `--copy` kopiert den Public Key in die Zwischenablage.

### `hanko check <ordner>` (`doctor`)

Prüft wirklich, statt zu raten:

- `git config user.email` im Ordner bzw. im ersten Repo darin
- `ssh -T git@<host>` mit dem Schlüssel des Ordners (`BatchMode`, `StrictHostKeyChecking=yes`)
- `glab auth status` bzw. `gh auth status`

## Bestehende Konfiguration

### `hanko rules`

Alle `includeIf`-Regeln in `~/.gitconfig`, auch die, die du von Hand eingerichtet hast.

```txt
~/.gitconfig
  hanko  gitdir:~/code/firma/ → ~/.gitconfig-firma
        Mara Lind · mara@firma.example
```

### `hanko adopt <ordner|bedingung>`

Eine von Hand eingerichtete Regel übernehmen. Siehe [Bestehende Regeln](../../konzepte/bestehende-regeln/).

### `hanko global`

Ohne Unterbefehl: Standard-Identität und globale glab/gh-Anmeldungen zeigen.

- `hanko global set --name <name> --email <adresse>`: Standard-Identität (`[user]` in `~/.gitconfig`) setzen, mit Backup.
- `hanko global logout <gitlab|github> <host>`: eine globale Anmeldung entfernen.

## Terminal und Rückbau

### `hanko shell [status|install|remove]`

glab und gh im Terminal pro Ordner: Startskripte plus Links in `~/.local/bin`. `status` prüft in echten Shells, ob sie gefunden werden;
`install --shell-files` schreibt zusätzlich eine `PATH`-Zeile in die Startdateien von zsh und bash. Siehe [glab und gh pro Ordner](../../konzepte/glab-gh/).

### `hanko uninstall`

Macht alles rückgängig, was hanko geändert hat. SSH-Schlüssel und Sicherungen bleiben. Zeigt vorher genau, was passiert;
`-y` fragt nicht nach. Siehe [hanko entfernen](../../mehr/entfernen/).

### `hanko app`

Öffnet die [Oberfläche](../../app/oberflaeche/) in einem eigenen Fenster. Das Terminal ist sofort wieder frei, und das Fenster bleibt
offen, wenn du es schließt. Ist schon ein Fenster offen, kommt es nach vorn.

| Option | |
|---|---|
| `--foreground` | Im Terminal laufen lassen, bis das Fenster geschlossen wird. Zeigt Fehlermeldungen |
